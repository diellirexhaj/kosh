//! The server: the map, the live feed, trackers, reports, and everything an operator can do.
use crate::{gps, place, sim::*, world::*};
use axum::{body::Bytes, extract::{ws::{Message, WebSocket}, ConnectInfo, DefaultBodyLimit, Path, Query, Request, State, WebSocketUpgrade}, http::{header, StatusCode}, middleware::{self, Next}, response::{IntoResponse, Response}, routing::{get, post}, Json, Router};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{collections::{HashMap, VecDeque}, net::SocketAddr, path::PathBuf, sync::{atomic::{AtomicU32, Ordering}, Arc, Mutex}, time::{Duration, Instant, SystemTime, UNIX_EPOCH}};
use tokio::sync::broadcast;

include!(concat!(env!("OUT_DIR"), "/files.rs"));

#[derive(Clone, Serialize, Deserialize)]
pub struct Report { pub id: u32, pub t: f64, pub kind: String, pub text: String, pub x: f32, pub z: f32, pub street: String, pub status: String, pub photo: bool, #[serde(default)] pub truck: Option<u32> }
#[derive(Clone, Serialize, Deserialize, Default)]
pub struct Saved { pub reports: Vec<Report>, /// tracker id to truck name
    pub trackers: HashMap<String, String>, pub layout: Option<Vec<(u32, f32, u16, u16, bool, u32)>>, #[serde(default)] pub kinds: Option<Vec<BinKind>>, pub cfg: Option<Cfg> }
pub struct Inner { pub sim: Sim, pub speed: f64, pub offset: bool, pub saved: Saved, pub strangers: HashMap<String, (f64, f64, f64)>, pub linked: HashMap<String, u32>, pub history: VecDeque<(f64, Vec<[f32; 7]>)>, pub sent: HashMap<u32, f64>, pub version: u32, pub preview: Option<Vec<Site>> }
pub struct App { pub w: Arc<World>, pub i: Mutex<Inner>, pub feed: broadcast::Sender<Message>, pub key: String, pub dir: PathBuf, pub city: PathBuf, pub labs: Mutex<HashMap<u32, Value>>, pub next: AtomicU32, pub hits: Mutex<HashMap<std::net::IpAddr, VecDeque<Instant>>> }
type A = State<Arc<App>>;
type Bad = (StatusCode, String);
fn bad(s: impl Into<String>) -> Bad { (StatusCode::BAD_REQUEST, s.into()) }

pub fn unix() -> f64 { SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs_f64() }
/// Seconds since a Monday midnight in Prishtina: UTC+1, and UTC+2 between the last Sundays of March and October, 01:00 UTC.
pub fn local(u: f64) -> f64 {
    let days = (u / DAY).floor() as i64; let z = days + 719_468; let era = z.div_euclid(146_097); let doe = z.rem_euclid(146_097); let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365; let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); let mp = (5 * doy + 2) / 153; let m = if mp < 10 { mp + 3 } else { mp - 9 }; let y = yoe + era * 400 + (m <= 2) as i64;
    let last_sunday = |m: i64| { let (yy, mm) = if m <= 2 { (y - 1, m + 9) } else { (y, m - 3) }; let era = yy.div_euclid(400); let yoe = yy.rem_euclid(400); let d = era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + (153 * mm + 2) / 5 + 30 - 719_468; (d - (d + 4).rem_euclid(7)) as f64 * DAY + 3600.0 };
    u + if u >= last_sunday(3) && u < last_sunday(10) { 7200.0 } else { 3600.0 } - 4.0 * DAY
}

impl App {
    pub fn save(&self, i: &Inner) { let p = self.dir.join("state.json"); let q = self.dir.join("state.json.new"); if std::fs::write(&q, serde_json::to_vec(&i.saved).unwrap()).and_then(|_| std::fs::rename(&q, &p)).is_err() { eprintln!("could not save {}", p.display()); } }
    fn sites(i: &Inner) -> Value { json!({"kind": "sites", "version": i.version, "sites": i.sim.bins.iter().map(|b| json!([b.site.pos.e, r1(b.site.pos.s), r1(b.site.xz[0]), r1(b.site.xz[1]), b.site.big, b.site.small, b.site.door as u8, b.folk.round(), b.rate.round(), b.cap.round(), b.homes, b.site.group, b.site.kind as u8])).collect::<Vec<_>>()}) }
    fn frame(i: &mut Inner, all: bool) -> Value {
        let s = &i.sim; let mut list = vec![];
        for k in &s.trucks {
            let fresh = all || i.sent.get(&k.id) != Some(&k.since) || k.real; let mut v = json!({"id": k.id, "name": k.name, "st": k.st, "since": k.since, "until": if k.until.is_finite() { json!(k.until) } else { Value::Null }, "kg": k.kg.round(), "left": k.stops.len(), "done": k.done, "to": k.to, "job": k.job, "m": k.m.round(), "l": r1(k.litres), "lifts": k.lifts, "loads": k.loads, "real": k.real, "kind": k.kind, "cap": s.room(k)});
            if fresh { let p = s.place(k); v["at"] = json!([r1(p[0]), r1(p[1]), r1(p[2]), r2(p[3]), r1(p[4])]); if !k.real { v["pace"] = json!(k.pace); v["line"] = json!(k.line.iter().map(|p| [r1(p[0]), r1(p[1]), r1(p[2]), r1(p[3])]).collect::<Vec<_>>()); } else if let Some(f) = k.fix { v["age"] = json!((unix() - f.at).round()); } if !all { i.sent.insert(k.id, k.since); } }
            list.push(v);
        }
        json!({"kind": "frame", "t": s.t, "speed": i.speed, "offset": i.offset, "trucks": list, "queue": s.queue.iter().map(|j| j.stops.len()).sum::<usize>(), "rounds": s.queue.len(), "open": s.open_at(s.t)})
    }
    fn news(i: &Inner) -> Value { json!({"kind": "news", "version": i.version, "cfg": i.sim.cfg, "stats": i.sim.stats, "yesterday": i.sim.yesterday, "over": i.sim.over_now.len(), "events": i.sim.events.iter().take(40).collect::<Vec<_>>(), "reports": i.saved.reports, "strangers": i.strangers, "trackers": i.saved.trackers, "layout": i.saved.layout.is_some()}) }
    fn fills(i: &Inner) -> Message { let mut b = vec![1u8, 0, 0, 0]; b.extend(i.version.to_le_bytes()); b.extend(i.sim.bins.iter().map(|b| (b.full(i.sim.t) * 100.0).min(250.0) as u8)); Message::Binary(b.into()) }
    fn tell(&self, v: Value) { let _ = self.feed.send(Message::Text(v.to_string().into())); }
    /// The clock of the whole thing. Runs on its own thread.
    pub fn run(self: Arc<App>) {
        let mut last = Instant::now(); let mut n = 0u64;
        loop {
            std::thread::sleep(Duration::from_millis(50)); let dt = last.elapsed().as_secs_f64().min(0.5); last = Instant::now(); n += 1; let mut g = self.i.lock().unwrap(); let i = &mut *g;
            if !i.offset && i.speed == 1.0 { let t = local(unix()); if t > i.sim.t { i.sim.run_to(t); } } else if i.speed > 0.0 { let t = i.sim.t + dt * i.speed; i.sim.run_to(t); }
            let now = unix(); for k in &mut i.sim.trucks { if k.real && k.fix.is_some_and(|f| now - f.at > 180.0) { k.st = St::Offline; } }
            if i.history.back().is_none_or(|h| i.sim.t - h.0 >= 20.0) { let row = i.sim.trucks.iter().map(|k| { let p = i.sim.place(k); [k.id as f32, p[0], p[1], p[2], p[3], k.st as u8 as f32, k.kg] }).collect(); i.history.push_back((i.sim.t, row)); if i.history.len() > 2160 { i.history.pop_front(); } }
            if self.feed.receiver_count() == 0 { continue; }
            if n % 4 == 0 { let v = App::frame(i, false); self.tell(v); } if n % 20 == 0 { self.tell(App::news(i)); let _ = self.feed.send(App::fills(i)); }
        }
    }
    fn point(&self, device: &str, p: gps::Point) {
        if !(-90.0..=90.0).contains(&p.lat) || !(-180.0..=180.0).contains(&p.lon) { return; } let mut g = self.i.lock().unwrap(); let i = &mut *g;
        let now = unix(); let at = if p.at > 1.5e9 && p.at < now + 300.0 { p.at } else { now };
        if let Some(id) = i.linked.get(device) { let d = self.w.from_ll(p.lat, p.lon); if d[0].abs() > 60_000.0 || d[1].abs() > 60_000.0 { return; } i.sim.track(*id, p.lat, p.lon, Some(p.kmh).filter(|k| *k >= 0.0), Some(p.heading).filter(|h| *h >= 0.0), at); }
        else if i.strangers.len() < 200 || i.strangers.contains_key(device) { i.strangers.insert(device.into(), (p.lat, p.lon, now)); }
    }
}
fn r1(x: f32) -> f32 { (x * 10.0).round() / 10.0 }
fn r2(x: f32) -> f32 { (x * 1000.0).round() / 1000.0 }

/// Who may do what. On this computer: everything. From elsewhere: reading the public page, reporting, trackers; the rest needs the key.
async fn guard(State(a): A, ConnectInfo(c): ConnectInfo<SocketAddr>, r: Request, next: Next) -> Response {
    let h = r.headers(); let host = h.get(header::HOST).and_then(|v| v.to_str().ok()).unwrap_or(""); let name = host.rsplit_once(':').map_or(host, |x| x.0); let home = c.ip().is_loopback() && matches!(name, "localhost" | "127.0.0.1" | "[::1]");
    if let Some(o) = h.get(header::ORIGIN).and_then(|v| v.to_str().ok()) { if o.split_once("://").map_or("", |x| x.1) != host { return (StatusCode::FORBIDDEN, "other site").into_response(); } }
    let path = r.uri().path(); let given = h.get("x-kosh-key").and_then(|v| v.to_str().ok()).or_else(|| r.uri().query().and_then(|q| q.split('&').find_map(|p| p.strip_prefix("key=")))).unwrap_or("");
    let same = given.len() == a.key.len() && given.bytes().zip(a.key.bytes()).fold(0, |x, (p, q)| x | (p ^ q)) == 0;
    let open = path == "/gps" || path == "/api/report" || !path.starts_with("/api/") && path != "/ws" || matches!(path, "/api/world" | "/api/land" | "/api/where");
    if (path == "/gps" || path == "/api/report") && !home { let mut m = a.hits.lock().unwrap(); if m.len() > 5000 { m.clear(); } let q = m.entry(c.ip()).or_default(); while q.front().is_some_and(|t| t.elapsed() > Duration::from_secs(60)) { q.pop_front(); } if q.len() >= if path == "/gps" { 600 } else { 8 } { return (StatusCode::TOO_MANY_REQUESTS, "slow down").into_response(); } q.push_back(Instant::now()); }
    if !(home || same || open) { return (StatusCode::UNAUTHORIZED, "key needed").into_response(); }
    let mut r = next.run(r).await; let h = r.headers_mut(); h.insert("x-content-type-options", "nosniff".parse().unwrap()); h.insert("referrer-policy", "no-referrer".parse().unwrap()); h.insert("x-frame-options", "SAMEORIGIN".parse().unwrap()); r
}
fn kind(p: &str) -> &'static str { match p.rsplit('.').next().unwrap_or("") { "html" => "text/html; charset=utf-8", "js" => "text/javascript", "css" => "text/css", "glb" => "model/gltf-binary", "woff2" => "font/woff2", "png" => "image/png", "jpg" => "image/jpeg", "webp" => "image/webp", "svg" => "image/svg+xml", "json" | "webmanifest" => "application/json", _ => "application/octet-stream" } }
async fn file(r: Request) -> Response {
    let p = match r.uri().path().trim_start_matches('/') { "" => "index.html", "report" => "report.html", "driver" => "driver.html", p => p }.to_string(); if p.contains("..") || p.contains('\\') || p.contains(':') { return StatusCode::NOT_FOUND.into_response(); }
    let dev = std::env::var_os("KOSH_WEB").map(PathBuf::from).and_then(|d| std::fs::read(d.join(&p)).ok());
    match dev.or_else(|| FILES.iter().find(|f| f.0 == p).map(|f| f.1.to_vec())) { Some(b) => ([(header::CONTENT_TYPE, kind(&p)), (header::CACHE_CONTROL, "no-cache")], b).into_response(), None => StatusCode::NOT_FOUND.into_response() }
}
async fn big(path: PathBuf, kind: &'static str) -> Response { match std::fs::read(&path) { Ok(b) => ([(header::CONTENT_TYPE, kind), (header::CACHE_CONTROL, "no-cache")], b).into_response(), Err(_) => StatusCode::NOT_FOUND.into_response() } }
async fn ws(State(a): A, u: WebSocketUpgrade) -> Response { u.on_upgrade(move |s| feed(a, s)) }
async fn feed(a: Arc<App>, mut s: WebSocket) {
    let mut rx = a.feed.subscribe(); let (x, y, z, f) = { let mut i = a.i.lock().unwrap(); (App::sites(&i), App::frame(&mut i, true), App::news(&i), App::fills(&i)) };
    for v in [x, y, z] { if s.send(Message::Text(v.to_string().into())).await.is_err() { return; } } if s.send(f).await.is_err() { return; }
    loop { tokio::select! { m = rx.recv() => match m { Ok(m) => if s.send(m).await.is_err() { return }, Err(broadcast::error::RecvError::Lagged(_)) => { let v = App::frame(&mut a.i.lock().unwrap(), true); if s.send(Message::Text(v.to_string().into())).await.is_err() { return; } }, Err(_) => return }, m = s.recv() => if !matches!(m, Some(Ok(_))) { return } } }
}

#[derive(Deserialize)] struct Clock { speed: Option<f64>, t: Option<f64>, now: Option<bool> }
async fn clock(State(a): A, Json(c): Json<Clock>) -> Result<(), Bad> {
    let mut g = a.i.lock().unwrap(); let i = &mut *g; if let Some(s) = c.speed { if !(0.0..=1200.0).contains(&s) { return Err(bad("speed")); } i.speed = s; if s != 1.0 { i.offset = true; } }
    if c.now == Some(true) || c.t.is_some() { let t = c.t.unwrap_or_else(|| local(unix())); i.offset = c.t.is_some(); if i.offset { if (t - i.sim.t).abs() > 15.0 * DAY { return Err(bad("too far")); } } else { i.speed = 1.0; } warp(i, t); drop(g); let v = App::frame(&mut a.i.lock().unwrap(), true); a.tell(v); } Ok(())
}
/// Jump to another moment. Going back means living through the week before it again.
fn warp(i: &mut Inner, t: f64) {
    i.history.clear(); i.sent.clear(); if t >= i.sim.t && t - i.sim.t < 9.0 * DAY { i.sim.live = false; i.sim.run_to(t); } else { let real: Vec<Truck> = i.sim.trucks.iter().filter(|k| k.real).cloned().collect(); let sites = i.sim.bins.iter().map(|b| b.site.clone()).collect(); let mut s = warm(&i.sim.w, i.sim.cfg.clone(), sites, t); s.trucks.extend(real); i.sim = s; }
    i.sim.live = true; let w = i.sim.w.clone(); let _ = w; let ids: Vec<usize> = (0..i.sim.trucks.len()).collect(); for k in ids { if !i.sim.trucks[k].real && i.sim.trucks[k].line.is_empty() { i.sim.draw(k); } }
}
pub fn warm(w: &Arc<World>, cfg: Cfg, sites: Vec<Site>, t: f64) -> Sim { let mut s = Sim::new(w.clone(), cfg, sites, t - 7.0 * DAY); s.budget = 5000; for b in &mut s.bins { b.kg = b.cap * 0.3; } s.run_to(t); s.budget = 25_000; s }

async fn config(State(a): A, Json(v): Json<Value>) -> Result<(), Bad> {
    let mut g = a.i.lock().unwrap(); let i = &mut *g; let mut c = serde_json::to_value(&i.sim.cfg).unwrap(); for (k, x) in v.as_object().ok_or_else(|| bad("object"))? { if c.get(k).is_none() { return Err(bad(format!("unknown setting {k}"))); } c[k] = x.clone(); }
    let c: Cfg = serde_json::from_value(c).map_err(|e| bad(e.to_string()))?; if !(1..=60).contains(&c.trucks) || !(0.0..=24.0).contains(&c.open) || !(0.0..=24.0).contains(&c.close) || c.close <= c.open || !(1000.0..=2e6).contains(&c.people) || !(0.1..=5.0).contains(&c.kg_day) || !(1000.0..=20000.0).contains(&c.cap_kg) || !(20.0..=400.0).contains(&c.bin_kg) || c.medium > c.trucks || c.service.iter().any(|x| *x > 6) || c.crews.iter().any(|x| *x > 120) { return Err(bad("out of range")); }
    let (policy, people) = (i.sim.cfg.policy != c.policy, i.sim.cfg.people != c.people || i.sim.cfg.kg_day != c.kg_day || i.sim.cfg.bin_kg != c.bin_kg); i.sim.cfg = c.clone(); i.sim.set_trucks(); if people { i.sim.assign(); } if policy { i.sim.queue.clear(); if c.policy == Policy::Smart { i.sim.plan_shift(); for k in &mut i.sim.trucks { if k.st == St::Depot && !k.real { k.until = i.sim.t; } } } }
    i.saved.cfg = Some(c); i.version += people as u32; a.save(i); if people { let v = App::sites(i); a.tell(v); } Ok(())
}
#[derive(Deserialize)] struct TruckAct { broken: Option<bool> }
async fn truck(State(a): A, Path(id): Path<u32>, Json(t): Json<TruckAct>) -> Result<(), Bad> { let mut i = a.i.lock().unwrap(); if let Some(b) = t.broken { if !i.sim.break_down(id, b) { return Err(bad("no such simulated truck")); } } Ok(()) }
async fn ahead(State(a): A, Path(id): Path<u32>) -> Result<Json<Value>, Bad> {
    let i = a.i.lock().unwrap(); let (p, s, secs, m, eta) = i.sim.ahead(id).ok_or_else(|| bad("no such truck"))?;
    Ok(Json(json!({"line": p.iter().map(|p| [r1(p[0]), r1(p[1]), r1(p[2])]).collect::<Vec<_>>(), "secs": secs, "m": m, "stops": s.iter().zip(&eta).map(|(b, e)| { let b = &i.sim.bins[*b as usize]; json!({"id": b.id, "in": e.round(), "street": i.sim.w.street(b.site.pos), "x": b.site.xz[0], "z": b.site.xz[1], "ll": i.sim.w.to_ll(b.site.xz), "big": b.site.big, "homes": b.homes, "door": b.site.door, "kind": b.site.kind, "fill": b.full(i.sim.t)}) }).collect::<Vec<_>>()})))
}
/// Everything the charts need: the last week by the hour, and what every truck did in the last hours.
#[derive(Deserialize)] struct Span { h: Option<f64> }
async fn board(State(a): A, Query(q): Query<Span>) -> Json<Value> { let i = a.i.lock().unwrap(); let t = i.sim.t; let from = t - q.h.unwrap_or(12.0).clamp(1.0, 24.0) * 3600.0;
    Json(json!({"t": t, "hours": i.sim.hours.iter().map(|h| h.iter().map(|x| (x * 100.0).round() / 100.0).collect::<Vec<_>>()).collect::<Vec<_>>(), "trucks": i.sim.trucks.iter().map(|k| { let n = k.acts.iter().take_while(|x| x.0 <= from).count().saturating_sub(1); json!({"id": k.id, "acts": k.acts.iter().skip(n).map(|x| json!([x.0.round(), x.1 as u8, x.2])).collect::<Vec<_>>()}) }).collect::<Vec<_>>()})) }
async fn past(State(a): A) -> Json<Value> { let i = a.i.lock().unwrap(); let step = (i.history.len() / 1100).max(1); Json(json!(i.history.iter().step_by(step).map(|(t, r)| json!([t, r.iter().map(|q| [q[0], r1(q[1]), r1(q[2]), r1(q[3]), r2(q[4]), q[5], q[6].round()]).collect::<Vec<_>>()])).collect::<Vec<_>>())) }
#[derive(Deserialize)] struct Xz { x: f32, z: f32, site: Option<usize> }
async fn help(State(a): A, Query(q): Query<Xz>) -> Result<Json<Value>, Bad> { let i = a.i.lock().unwrap(); let p = a.w.snap([q.x, q.z], 250.0, true).ok_or_else(|| bad("no street a truck can use near there"))?.0; Ok(Json(json!(i.sim.who_can(p, q.site.and_then(|s| i.sim.bins.get(s)).map_or(BinKind::Steel, |b| b.site.kind)).into_iter().take(4).collect::<Vec<_>>()))) }
#[derive(Deserialize)] struct Send { truck: u32, site: Option<u32>, report: Option<u32> }
async fn send(State(a): A, Json(q): Json<Send>) -> Result<(), Bad> {
    let mut g = a.i.lock().unwrap(); let i = &mut *g;
    let site = match (q.site, q.report) { (Some(s), _) => s, (_, Some(r)) => { let r = i.saved.reports.iter_mut().find(|x| x.id == r).ok_or_else(|| bad("no such report"))?; let b = i.sim.bins.iter().min_by(|p, q| dist(p.site.xz, [r.x, r.z]).total_cmp(&dist(q.site.xz, [r.x, r.z]))).ok_or_else(|| bad("no bins"))?.id; r.status = "sent".into(); r.truck = Some(q.truck); b } _ => return Err(bad("site or report")) };
    if !i.sim.send(q.truck, site) { return Err(bad("that truck cannot go")); } a.save(i); Ok(())
}
#[derive(Deserialize)] struct Edit { add: Option<[f32; 2]>, big: Option<u16>, id: Option<u32>, to: Option<[f32; 2]>, remove: Option<bool>, kind: Option<BinKind>, /// turn the busiest points into this kind, and how many
    trial: Option<(BinKind, usize)> }
/// Another kind of container with at least the same room.
fn turn(s: &mut Site, k: BinKind, c: &Cfg, rate: f32) { if s.door || k == BinKind::House || s.kind == k { return; } let unit = |k: BinKind| c.bin_kg * k.litres() / 1100.0; let need = (s.big as f32 * unit(s.kind)).max(rate); s.kind = k; s.big = if k == BinKind::Skip { 1 } else { (need / unit(k) - 0.01).ceil().clamp(1.0, 20.0) as u16 }; }
fn keep(i: &mut Inner, a: &App, sites: Vec<Site>) { i.saved.layout = Some(sites.iter().map(|s| (s.pos.e, s.pos.s, s.big, s.small, s.door, s.group)).collect()); i.saved.kinds = Some(sites.iter().map(|s| s.kind).collect()); i.sim.set_sites(sites); i.version += 1; a.save(i); let v = App::sites(i); a.tell(v); let _ = a.feed.send(App::fills(i)); }
async fn bins(State(a): A, Json(e): Json<Edit>) -> Result<Json<Value>, Bad> {
    let mut g = a.i.lock().unwrap(); let i = &mut *g; let before = place::score(&a.w, &i.sim, 150.0); let mut s: Vec<Site> = i.sim.bins.iter().map(|b| b.site.clone()).collect();
    let snap = |p: [f32; 2]| a.w.snap(p, 120.0, true).map(|q| { let x = a.w.at(q.0); (q.0, [x[0], x[2]]) }).ok_or_else(|| bad("no street a truck can use near there"));
    if let Some(p) = e.add { let (pos, xz) = snap(p)?; s.push(Site { pos, xz, big: e.big.unwrap_or(4).clamp(1, 20), small: 0, door: false, group: u32::MAX, kind: BinKind::Plastic }); if let Some(k) = e.kind { let n = s.len() - 1; turn(&mut s[n], k, &i.sim.cfg, 0.0); } }
    else if let Some((k, n)) = e.trial { if !k.special() || !(1..=60).contains(&n) { return Err(bad("1 to 60 underground or skip")); } let skip = k == BinKind::Skip; let mut v: Vec<&Bin> = i.sim.bins.iter().filter(|b| !b.site.door && !b.site.kind.special() && (!skip || b.rate < 7.0 * i.sim.cfg.bin_kg)).collect(); v.sort_by(|a, b| b.rate.total_cmp(&a.rate)); for (id, rate) in v.iter().take(n).map(|b| (b.id, b.rate)).collect::<Vec<_>>() { turn(&mut s[id as usize], k, &i.sim.cfg, rate); } }
    else { let k = e.id.filter(|k| (*k as usize) < s.len()).ok_or_else(|| bad("no such point"))? as usize; if e.remove == Some(true) { s.remove(k); } else { if let Some(b) = e.big { if b > 20 { return Err(bad("too many")); } s[k].big = b.max(1); } if let Some(q) = e.kind { let rate = i.sim.bins[k].rate; turn(&mut s[k], q, &i.sim.cfg, rate); } if s[k].kind == BinKind::Skip { s[k].big = 1; } if let Some(p) = e.to { let (pos, xz) = snap(p)?; s[k].pos = pos; s[k].xz = xz; } } }
    keep(i, &a, s); let after = place::score(&a.w, &i.sim, 150.0); Ok(Json(json!({"before": before, "after": after})))
}
#[derive(Deserialize)] struct Place { limit: Option<f32>, apply: Option<bool>, reset: Option<bool> }
async fn placing(State(a): A, Json(q): Json<Place>) -> Result<Json<Value>, Bad> {
    if q.reset == Some(true) { let mut i = a.i.lock().unwrap(); keep(&mut i, &a, a.w.sites.clone()); i.saved.layout = None; i.saved.kinds = None; a.save(&i); return Ok(Json(json!({}))); }
    if q.apply == Some(true) { let mut i = a.i.lock().unwrap(); let s = i.preview.take().ok_or_else(|| bad("nothing to apply"))?; keep(&mut i, &a, s); return Ok(Json(json!({}))); }
    let l = q.limit.unwrap_or(150.0); if !(60.0..=500.0).contains(&l) { return Err(bad("60 to 500 m")); } let s = { let mut s = a.i.lock().unwrap().sim.clone(); s.live = false; s }; let b = a.clone();
    let (v, old, new) = tokio::task::spawn_blocking(move || { let v = place::place(&b.w, &s, l); let old = place::score(&b.w, &s, l); let mut t = s.clone(); t.set_sites(v.clone()); let new = place::score(&b.w, &t, l); (v, old, new) }).await.map_err(|e| bad(e.to_string()))?;
    let out = json!({"before": old, "after": new, "sites": v.iter().filter(|s| !s.door).map(|s| [r1(s.xz[0]), r1(s.xz[1]), s.big as f32]).collect::<Vec<_>>()}); a.i.lock().unwrap().preview = Some(v); Ok(Json(out))
}
#[derive(Deserialize)] struct Lab { cases: Vec<Case> }
#[derive(Deserialize, Clone)] struct Case { name: String, trucks: usize, policy: Policy, always: bool, limit: Option<f32> }
async fn lab(State(a): A, Json(l): Json<Lab>) -> Result<Json<Value>, Bad> {
    if l.cases.is_empty() || l.cases.len() > 6 || l.cases.iter().any(|c| !(1..=60).contains(&c.trucks) || c.limit.is_some_and(|l| !(60.0..=500.0).contains(&l))) { return Err(bad("1 to 6 cases")); } if a.labs.lock().unwrap().values().any(|v| v["done"] == false) { return Err((StatusCode::CONFLICT, "still working on the last one".into())); }
    let id = a.next.fetch_add(1, Ordering::Relaxed); a.labs.lock().unwrap().retain(|k, _| id - k < 20); a.labs.lock().unwrap().insert(id, json!({"done": false, "cases": vec![Value::Null; l.cases.len()]})); let s = { let mut s = a.i.lock().unwrap().sim.clone(); s.live = false; s };
    std::thread::spawn(move || { use rayon::prelude::*; l.cases.par_iter().enumerate().for_each(|(n, c)| { let sites = match c.limit { Some(m) => place::place(&a.w, &s, m), None => a.w.sites.clone() }; let mut g = Cfg { trucks: c.trucks, policy: if c.limit.is_some() { Policy::Smart } else { c.policy }, ..s.cfg.clone() }; if c.always { g.open = 0.0; g.close = 24.0; } else { g.open = 6.0; g.close = 24.0; } g.medium = (s.cfg.medium as f32 * c.trucks as f32 / s.cfg.trucks.max(1) as f32).round() as usize; g.crews = [c.trucks, 3.min(c.trucks), 10.min(c.trucks)]; let o = try_out(&a.w, &g, sites, 7000); a.labs.lock().unwrap().get_mut(&id).unwrap()["cases"][n] = json!({"name": c.name, "out": o}); }); a.labs.lock().unwrap().get_mut(&id).unwrap()["done"] = json!(true); });
    Ok(Json(json!({"id": id})))
}
async fn lab_get(State(a): A, Path(id): Path<u32>) -> Result<Json<Value>, Bad> { a.labs.lock().unwrap().get(&id).cloned().map(Json).ok_or_else(|| bad("no such run")) }
#[derive(Deserialize)] struct NewReport { kind: String, text: Option<String>, lat: Option<f64>, lon: Option<f64>, x: Option<f32>, z: Option<f32>, photo: Option<String> }
async fn report(State(a): A, Json(r): Json<NewReport>) -> Result<Json<Value>, Bad> {
    if !matches!(r.kind.as_str(), "overflow" | "dump" | "bulky" | "broken" | "missed" | "blocked") { return Err(bad("kind")); } let p = match (r.lat, r.lon, r.x, r.z) { (Some(a1), Some(b), ..) if a1.is_finite() && b.is_finite() => a.w.from_ll(a1, b), (_, _, Some(x), Some(z)) if x.is_finite() && z.is_finite() => [x, z], _ => return Err(bad("place")) };
    let near = a.w.snap(p, 400.0, false).ok_or_else(|| bad("outside Prishtina"))?; let photo = match &r.photo { Some(s) => { let b = base64(s.rsplit(',').next().unwrap_or("")).ok_or_else(|| bad("photo"))?; if !b.starts_with(&[0xFF, 0xD8, 0xFF]) { return Err(bad("photo must be JPEG")); } Some(b) } None => None };
    let mut g = a.i.lock().unwrap(); let i = &mut *g; if i.saved.reports.len() > 5000 { return Err((StatusCode::INSUFFICIENT_STORAGE, "too many reports".into())); } let id = i.saved.reports.iter().map(|r| r.id).max().unwrap_or(0) + 1;
    if let Some(b) = &photo { let d = a.dir.join("photos"); std::fs::create_dir_all(&d).and_then(|_| std::fs::write(d.join(format!("{id}.jpg")), b)).map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?; }
    let text: String = r.text.unwrap_or_default().chars().filter(|c| !c.is_control()).take(400).collect(); let street = a.w.street(near.0).to_string(); let t = i.sim.t; i.sim.say("report", street.clone(), p, None, None);
    i.saved.reports.push(Report { id, t, kind: r.kind, text, x: p[0], z: p[1], street, status: "new".into(), photo: photo.is_some(), truck: None }); a.save(i); Ok(Json(json!({"id": id})))
}
#[derive(Deserialize)] struct Mark { status: String }
async fn mark(State(a): A, Path(id): Path<u32>, Json(m): Json<Mark>) -> Result<(), Bad> { if !matches!(m.status.as_str(), "new" | "sent" | "done") { return Err(bad("status")); } let mut i = a.i.lock().unwrap(); i.saved.reports.iter_mut().find(|r| r.id == id).ok_or_else(|| bad("no such report"))?.status = m.status; a.save(&i); Ok(()) }
async fn photo(State(a): A, Path(id): Path<u32>) -> Response { big(a.dir.join("photos").join(format!("{id}.jpg")), "image/jpeg").await }
fn base64(s: &str) -> Option<Vec<u8>> { let mut o = vec![]; let (mut b, mut n) = (0u32, 0); for c in s.bytes() { let v = match c { b'A'..=b'Z' => c - b'A', b'a'..=b'z' => c - b'a' + 26, b'0'..=b'9' => c - b'0' + 52, b'+' => 62, b'/' => 63, b'=' => break, b'\r' | b'\n' => continue, _ => return None }; b = b << 6 | v as u32; n += 6; if n >= 8 { n -= 8; o.push((b >> n) as u8); } } Some(o) }

async fn osmand(State(a): A, Query(q): Query<HashMap<String, String>>, body: Bytes) -> StatusCode {
    let mut q = q; if let Ok(s) = std::str::from_utf8(&body) { for p in s.split('&') { if let Some((k, v)) = p.split_once('=') { q.entry(k.into()).or_insert_with(|| v.into()); } } }
    // Newer versions of the phone app send JSON instead.
    if let Ok(v) = serde_json::from_slice::<Value>(&body) { let l = &v["location"]["coords"]; for (k, x) in [("id", &v["device_id"]), ("lat", &l["latitude"]), ("lon", &l["longitude"]), ("bearing", &l["heading"])] { if let Some(s) = x.as_str().map(String::from).or(x.as_f64().map(|f| f.to_string())) { q.insert(k.into(), s); } } if let Some(s) = l["speed"].as_f64() { q.insert("speed".into(), (s * 1.943_84).to_string()); } }
    let f = |k: &str| q.get(k).and_then(|v| v.parse::<f64>().ok()); let id: String = q.get("id").or(q.get("deviceid")).map(|s| s.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_').take(40).collect()).unwrap_or_default();
    let (Some(lat), Some(lon)) = (f("lat"), f("lon")) else { return StatusCode::BAD_REQUEST }; if id.is_empty() { return StatusCode::BAD_REQUEST; }
    a.point(&id, gps::Point { lat, lon, kmh: f("speed").map_or(-1.0, |s| (s * 1.852) as f32), heading: f("bearing").or(f("heading")).map_or(-1.0, |h| h as f32), at: f("timestamp").map_or(0.0, |t| if t > 1e11 { t / 1000.0 } else { t }) }); StatusCode::OK
}
#[derive(Deserialize)] struct Link { device: String, name: Option<String>, drop: Option<bool> }
async fn link(State(a): A, Json(l): Json<Link>) -> Result<(), Bad> {
    let mut g = a.i.lock().unwrap(); let i = &mut *g; if l.drop == Some(true) { i.saved.trackers.remove(&l.device); if let Some(id) = i.linked.remove(&l.device) { i.sim.trucks.retain(|k| k.id != id); } a.save(i); return Ok(()); }
    let name: String = l.name.unwrap_or_default().trim().chars().take(24).collect(); if name.is_empty() || l.device.is_empty() || l.device.len() > 40 || i.linked.len() >= 200 { return Err(bad("name the truck")); } if i.linked.contains_key(&l.device) { return Err(bad("already linked")); }
    let id = i.sim.add_real(name.clone()); i.linked.insert(l.device.clone(), id); i.saved.trackers.insert(l.device.clone(), name); if let Some(s) = i.strangers.remove(&l.device) { i.sim.track(id, s.0, s.1, None, None, unix()); } a.save(i); Ok(())
}
/// Fleet trackers that speak Teltonika.
pub async fn trackers(a: Arc<App>, l: tokio::net::TcpListener) {
    use tokio::io::{AsyncReadExt, AsyncWriteExt}; let many = Arc::new(tokio::sync::Semaphore::new(500));
    loop { let Ok((mut s, _)) = l.accept().await else { continue }; let Ok(p) = many.clone().try_acquire_owned() else { continue }; let a = a.clone(); tokio::spawn(async move { let _p = p; let wait = Duration::from_secs(900);
        let go = async { let n = tokio::time::timeout(Duration::from_secs(20), s.read_u16()).await.ok()?.ok()? as usize; if !(8..=20).contains(&n) { return None; } let mut b = vec![0; n]; s.read_exact(&mut b).await.ok()?; let imei = String::from_utf8(b).ok()?; if !imei.bytes().all(|c| c.is_ascii_digit()) { let _ = s.write_all(&[0]).await; return None; } s.write_all(&[1]).await.ok()?;
            loop { let mut h = [0u8; 8]; tokio::time::timeout(wait, s.read_exact(&mut h)).await.ok()?.ok()?; let n = u32::from_be_bytes(h[4..].try_into().unwrap()) as usize; if n > 4096 { return None; } let mut p = h.to_vec(); p.resize(12 + n, 0); tokio::time::timeout(Duration::from_secs(30), s.read_exact(&mut p[8..])).await.ok()?.ok()?;
                match gps::teltonika(&p) { Ok((v, n)) => { for q in v { a.point(&imei, q); } s.write_all(&n.to_be_bytes()).await.ok()?; } Err(_) => s.write_all(&0u32.to_be_bytes()).await.ok()? } } }; let _: Option<()> = go.await; }); }
}
async fn driver(State(a): A, Json(v): Json<Value>) -> Result<(), Bad> {
    let (id, site, act) = (v["truck"].as_u64().unwrap_or(0) as u32, v["site"].as_u64().unwrap_or(u64::MAX) as usize, v["act"].as_str().unwrap_or("")); let mut g = a.i.lock().unwrap(); let i = &mut *g; if site >= i.sim.bins.len() { return Err(bad("no such stop")); }
    if !i.sim.trucks.iter().any(|k| k.id == id) { return Err(bad("no such truck")); } let (xz, street) = { let b = &i.sim.bins[site]; (b.site.xz, a.w.street(b.site.pos).to_string()) };
    match act { "done" => i.sim.finish(id, site as u32, true), "skip" => i.sim.finish(id, site as u32, false), "blocked" => { i.sim.finish(id, site as u32, false); let t = i.sim.t; let n = i.saved.reports.iter().map(|r| r.id).max().unwrap_or(0) + 1; i.sim.say("report", street.clone(), xz, Some(id), None); i.saved.reports.push(Report { id: n, t, kind: "blocked".into(), text: String::new(), x: xz[0], z: xz[1], street, status: "new".into(), photo: false, truck: Some(id) }); a.save(i); } _ => return Err(bad("act")) } Ok(())
}
async fn export(State(a): A, Path(f): Path<String>) -> Response {
    let i = a.i.lock().unwrap(); let give = |t: &'static str, s: String| ([(header::CONTENT_TYPE, t.to_string()), (header::CONTENT_DISPOSITION, format!("attachment; filename=\"kosh-{f}\""))], s).into_response(); let cell = |s: &str| format!("\"{}\"", s.replace('"', "\"\""));
    match f.as_str() {
        "bins.csv" => give("text/csv; charset=utf-8", std::iter::once("\u{feff}id,street,lat,lon,type,containers,door_to_door,homes,people_estimate,kg_per_day_estimate\n".to_string()).chain(i.sim.bins.iter().map(|b| { let p = a.w.to_ll(b.site.xz); format!("{},{},{:.6},{:.6},{},{},{},{},{:.0},{:.0}\n", b.id, cell(a.w.street(b.site.pos)), p[0], p[1], serde_json::to_value(b.site.kind).unwrap().as_str().unwrap_or(""), b.site.big, b.site.door, b.homes, b.folk, b.rate) })).collect()),
        "bins.geojson" => give("application/geo+json", json!({"type": "FeatureCollection", "attribution": "© OpenStreetMap contributors, ODbL", "features": i.sim.bins.iter().map(|b| { let p = a.w.to_ll(b.site.xz); json!({"type": "Feature", "geometry": {"type": "Point", "coordinates": [p[1], p[0]]}, "properties": {"id": b.id, "street": a.w.street(b.site.pos), "type": b.site.kind, "containers": b.site.big, "door": b.site.door, "people": b.folk.round()}}) }).collect::<Vec<_>>()}).to_string()),
        g if g.starts_with("truck-") && g.ends_with(".gpx") => { let Some((l, ..)) = g[6..g.len() - 4].parse().ok().and_then(|id| i.sim.ahead(id)) else { return StatusCode::NOT_FOUND.into_response() }; give("application/gpx+xml", format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<gpx version=\"1.1\" creator=\"Kosh\" xmlns=\"http://www.topografix.com/GPX/1/1\"><trk><trkseg>{}</trkseg></trk></gpx>", l.iter().map(|p| { let q = a.w.to_ll([p[0], p[2]]); format!("<trkpt lat=\"{:.6}\" lon=\"{:.6}\"><ele>{:.0}</ele></trkpt>", q[0], q[1], p[1]) }).collect::<String>())) }
        _ => StatusCode::NOT_FOUND.into_response() }
}
async fn place_name(State(a): A, Query(q): Query<HashMap<String, f64>>) -> Json<Value> { let p = match (q.get("lat"), q.get("lon")) { (Some(a1), Some(b)) => a.w.from_ll(*a1, *b), _ => [q.get("x").copied().unwrap_or(0.0) as f32, q.get("z").copied().unwrap_or(0.0) as f32] }; let s = a.w.snap(p, 200.0, false); Json(json!({"x": p[0], "z": p[1], "ll": a.w.to_ll(p), "street": s.map(|s| a.w.street(s.0).to_string())})) }
async fn walks(State(a): A, Query(q): Query<HashMap<String, String>>) -> Vec<u8> { let s: Vec<Site> = { let i = a.i.lock().unwrap(); match (&i.preview, q.contains_key("preview")) { (Some(p), true) => p.clone(), _ => i.sim.bins.iter().map(|b| b.site.clone()).collect() } }; place::walks(&a.w, &s).iter().flat_map(|v| v.to_le_bytes()).collect() }
async fn lan_info(State(a): A) -> Json<Value> { let ip = std::net::UdpSocket::bind("0.0.0.0:0").and_then(|s| { s.connect("192.0.2.1:9")?; s.local_addr() }).map(|a| a.ip().to_string()).unwrap_or_default(); Json(json!({"ip": ip, "key": a.key, "lan": std::env::args().any(|a| a == "--lan")})) }

pub fn routes(a: Arc<App>) -> Router {
    let (c, d) = (a.city.clone(), a.city.clone());
    Router::new().route("/ws", get(ws)).route("/gps", get(osmand).post(osmand)).route("/api/world", get(move || big(c.join("world.bin"), "application/octet-stream"))).route("/api/land", get(move || big(d.join("land.png"), "image/png")))
        .route("/api/clock", post(clock)).route("/api/config", post(config)).route("/api/truck/{id}", post(truck)).route("/api/ahead/{id}", get(ahead)).route("/api/past", get(past)).route("/api/board", get(board)).route("/api/help", get(help)).route("/api/send", post(send)).route("/api/bins", post(bins)).route("/api/place", post(placing)).route("/api/lab", post(lab)).route("/api/lab/{id}", get(lab_get))
        .route("/api/report", post(report)).route("/api/report/{id}", post(mark)).route("/api/photo/{id}", get(photo)).route("/api/link", post(link)).route("/api/driver", post(driver)).route("/api/export/{f}", get(export)).route("/api/where", get(place_name)).route("/api/lan", get(lan_info)).route("/api/walk", get(walks)).fallback(get(file))
        .layer(middleware::from_fn_with_state(a.clone(), guard)).layer(DefaultBodyLimit::max(4 << 20)).with_state(a)
}
#[cfg(test)] mod tests { use super::*; #[test] fn prishtina_time() { let h = |u: f64| hour(local(u)); assert_eq!(h(1_798_718_400.0) as i32, 13); /* 31 Dec 2026 12:00 UTC */ assert_eq!(h(1_782_907_200.0) as i32, 14); /* 1 July 2026 12:00 UTC */ assert_eq!((local(1_798_718_400.0) / DAY).floor() as i64 % 7, 3); } #[test] fn base64_works() { assert_eq!(base64("S29zaA==").unwrap(), b"Kosh"); assert!(base64("*").is_none()); } }
