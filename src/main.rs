//! Kosh: a live 3D map, route planner and decision lab for the city's waste.
mod gps; mod place; mod sim; mod solve; mod web; mod world;
use std::{collections::HashMap, path::PathBuf, sync::{atomic::AtomicU32, Arc, Mutex}};
use sim::*; use world::*;

const HELP: &str = "kosh [--open] [--port 4690] [--lan] [--gps-port 5027] [--city <folder>] [--state <folder>]\nkosh try   compares a few what-if cases in the terminal\n  --open  show the map in the browser\n  --lan   let phones and trackers on the same network connect. Everything that changes something then needs the key.";
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect(); if args.iter().any(|a| a == "-h" || a == "--help") { println!("{HELP}"); return; }
    let opt = |k: &str| args.iter().position(|a| a == k).and_then(|i| args.get(i + 1)).cloned(); let die = |s: String| -> ! { eprintln!("kosh: {s}"); std::process::exit(1) };
    let beside = std::env::current_exe().ok().and_then(|p| p.parent().map(|p| p.join("city"))).filter(|p| p.join("world.bin").exists()); let city = opt("--city").map(PathBuf::from).or(beside).unwrap_or_else(|| "city".into());
    let w = Arc::new(World::load(&city.join("world.bin")).unwrap_or_else(|e| die(format!("cannot read the city: {e}"))));
    if args.first().is_some_and(|a| a == "try") { return tries(&w); }
    let dir = opt("--state").map(PathBuf::from).unwrap_or_else(|| "state".into()); if let Err(e) = std::fs::create_dir_all(&dir) { die(format!("{}: {e}", dir.display())); }
    let key = std::fs::read_to_string(dir.join("key.txt")).ok().map(|s| s.trim().to_string()).filter(|s| s.len() >= 20).unwrap_or_else(|| { use std::hash::{BuildHasher, Hasher}; let k: String = (0..2).map(|_| format!("{:016x}", std::collections::hash_map::RandomState::new().build_hasher().finish())).collect(); let _ = std::fs::write(dir.join("key.txt"), &k); k });
    let saved: web::Saved = match std::fs::read(dir.join("state.json")) { Ok(b) => serde_json::from_slice(&b).unwrap_or_else(|e| die(format!("state.json is damaged ({e}). Move it away to start fresh."))), Err(_) => Default::default() };
    let n = w.edges.len() as u32; let sites = saved.layout.as_ref().map(|l| l.iter().enumerate().filter(|s| s.1.0 < n).map(|(i, s)| { let pos = Pos { e: s.0, s: s.1 }; let p = w.at(pos); Site { pos, xz: [p[0], p[2]], big: s.2, small: s.3, door: s.4, group: s.5, kind: saved.kinds.as_ref().and_then(|k| k.get(i)).copied().unwrap_or(BinKind::usual(s.4, s.5)) } }).collect()).unwrap_or_else(|| w.sites.clone());
    let mut s = web::warm(&w, saved.cfg.clone().unwrap_or_default(), sites, web::local(web::unix())); s.live = true; for i in 0..s.trucks.len() { s.draw(i); }
    let linked: HashMap<String, u32> = saved.trackers.iter().map(|(d, n)| (d.clone(), s.add_real(n.clone()))).collect();
    let inner = web::Inner { sim: s, speed: 1.0, offset: false, saved, strangers: HashMap::new(), linked, history: Default::default(), sent: HashMap::new(), version: 1, preview: None };
    let app = Arc::new(web::App { w, i: Mutex::new(inner), feed: tokio::sync::broadcast::channel(64).0, key, dir, city, labs: Default::default(), next: AtomicU32::new(1), hits: Default::default() });
    let a = app.clone(); std::thread::spawn(move || a.run()); let lan = args.iter().any(|a| a == "--lan"); let host = if lan { "0.0.0.0" } else { "127.0.0.1" }; let port = opt("--port").unwrap_or_else(|| "4690".into()); let gp = opt("--gps-port").unwrap_or_else(|| "5027".into());
    tokio::runtime::Runtime::new().unwrap().block_on(async move {
        let l = tokio::net::TcpListener::bind(format!("{host}:{port}")).await.unwrap_or_else(|e| die(format!("port {port} is in use ({e}). Kosh may already be running at http://localhost:{port}, or choose another one with --port"))); println!("Kosh is running: http://localhost:{port}\nClose this window to stop it."); if args.iter().any(|a| a == "--open") { #[cfg(windows)] let _ = std::process::Command::new("cmd").args(["/c", "start", "", &format!("http://localhost:{port}")]).spawn(); #[cfg(not(windows))] let _ = std::process::Command::new(if cfg!(target_os = "macos") { "open" } else { "xdg-open" }).arg(format!("http://localhost:{port}")).spawn(); } if lan { println!("Phones on this network can connect. Key: {}", app.key); }
        match tokio::net::TcpListener::bind(format!("{host}:{gp}")).await { Ok(t) => { tokio::spawn(web::trackers(app.clone(), t)); } Err(e) => eprintln!("fleet trackers are off, port {gp}: {e}") }
        axum::serve(l, web::routes(app).into_make_service_with_connect_info::<std::net::SocketAddr>()).await.unwrap();
    });
}
fn tries(w: &Arc<World>) {
    use rayon::prelude::*; let base = Cfg::default(); let smart = Cfg { policy: Policy::Smart, ..base.clone() }; let now = Sim::new(w.clone(), base.clone(), w.sites.clone(), 0.0); let lay = place::place(w, &now, 200.0);
    println!("walk today {:?}", place::score(w, &now, 200.0)); println!("walk new   {:?}", place::score(w, &Sim::new(w.clone(), base.clone(), lay.clone(), 0.0), 200.0));
    let v = [("2021 plan, 17 trucks", base.clone(), false), ("2021 plan, 17, always open", Cfg { open: 0.0, ..base.clone() }, false), ("2021 plan, 30 trucks", Cfg { trucks: 30, ..base.clone() }, false), ("2021 plan, 8 trucks", Cfg { trucks: 8, ..base.clone() }, false), ("rounds by need, 17", smart.clone(), false), ("by need and new places, 17", smart, true)];
    let o: Vec<Outcome> = v.par_iter().map(|x| try_out(w, &x.1, if x.2 { lay.clone() } else { w.sites.clone() }, 7000)).collect();
    for (o, n) in o.iter().zip(&v) { println!("{:28} overflowing {:4.1}% | piles {:5.1} t | {:4.0} km/day {:4.0} L | {:3.0} of {:3.0} t/day | crew {:3.0} h | missed {:3.0}/day | nights loaded {}", n.0, o.over * 100.0, o.pile_t, o.km_day, o.litres_day, o.tonnes_day, o.made_day, o.crew_day, o.missed_day, o.stats.late); }
}
