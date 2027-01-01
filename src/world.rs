//! The city: streets as a network a truck can drive, homes, and the collection points of the published plan.
use serde_json::Value;
use std::{cmp::Reverse, collections::{BinaryHeap, HashMap, HashSet}, path::Path};

/// A place on the street network: edge and metres along it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pos { pub e: u32, pub s: f32 }
pub struct Edge { pub a: u32, pub b: u32, pub p0: u32, pub p1: u32, pub len: f32, pub class: u8, pub f: u8, pub bk: u8, pub speed: u8, pub flag: u8, pub name: u32, pub up: [f32; 2] }
#[derive(Clone)]
pub struct Site { pub pos: Pos, pub xz: [f32; 2], /// how many containers of its kind
    pub big: u16, pub small: u16, pub door: bool, pub group: u32, pub kind: BinKind }
/// What stands there. The plan only says "1.1 m³": whether steel or plastic is a guess, one answer per street.
#[derive(Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, Debug)]
#[serde(rename_all = "lowercase")]
pub enum BinKind { Steel, Plastic, House, Underground, Skip }
impl BinKind { /// Needs a truck of its own.
    pub fn special(self) -> bool { matches!(self, BinKind::Underground | BinKind::Skip) }
    pub fn litres(self) -> f32 { match self { BinKind::House => 120.0, BinKind::Underground => 5000.0, BinKind::Skip => 7000.0, _ => 1100.0 } }
    pub fn usual(door: bool, group: u32) -> BinKind { if door { BinKind::House } else if group.wrapping_mul(2_654_435_761) >> 16 & 7 < 5 { BinKind::Steel } else { BinKind::Plastic } } }
pub struct Home { pub edge: u32, pub s: f32, pub off: f32, pub folk: f32, pub flat: bool, pub b: u32 }
pub struct Run { pub day: u8, pub hour: u8, pub round: String, pub groups: Vec<u32> }
#[derive(Clone, Copy, Default, Debug)]
pub struct Trip { pub secs: f32, pub m: f32, pub up: f32 }

pub struct World {
    pub origin: [f64; 2], pub pts: Vec<[f32; 3]>, pub edges: Vec<Edge>, pub nodes: Vec<[f32; 2]>, pub names: Vec<String>, pub node_edges: Vec<Vec<u32>>,
    next_at: Vec<u32>, next: Vec<(u32, f32)>, pub secs: Vec<f32>, pub drivable: Vec<bool>,
    pub sites: Vec<Site>, pub groups: Vec<(String, String, bool)>, pub runs: Vec<Run>, pub homes: Vec<Home>, pub buildings: usize, pub shops: Vec<Home>,
    pub landfill: Pos, pub depot: Pos, pub mirash: [f32; 2], pub grid: HashMap<(i32, i32), Vec<u32>>,
}

/// Truck speed by kind of street, km/h, when streets are empty. An assumption.
const KMH: [f32; 10] = [13.0, 14.0, 22.0, 26.0, 30.0, 34.0, 40.0, 58.0, 78.0, 42.0];
/// How much slower the streets are at each hour. An assumption: quiet at night, peaks at 8 and 17.
const JAM: [f32; 24] = [1.0, 1.0, 1.0, 1.0, 1.0, 1.03, 1.12, 1.38, 1.6, 1.42, 1.3, 1.3, 1.36, 1.38, 1.36, 1.44, 1.62, 1.68, 1.5, 1.32, 1.2, 1.12, 1.05, 1.0];
pub fn jam(t: f64) -> f32 { let h = (t / 3600.0).rem_euclid(24.0); let i = h as usize; let f = (h - i as f64) as f32; JAM[i] * (1.0 - f) + JAM[(i + 1) % 24] * f }

pub fn dist(a: [f32; 2], b: [f32; 2]) -> f32 { (a[0] - b[0]).hypot(a[1] - b[1]) }

#[derive(Default)]
pub struct Work { d: Vec<f32>, from: Vec<u32>, stamp: Vec<u32>, now: u32, heap: BinaryHeap<(Reverse<u32>, u32)> }
impl Work {
    fn start(&mut self, n: usize) { if self.d.len() != n { *self = Work { d: vec![0.0; n], from: vec![0; n], stamp: vec![0; n], now: 0, heap: BinaryHeap::new() }; } self.now += 1; self.heap.clear(); }
    fn get(&self, i: u32) -> f32 { if self.stamp[i as usize] == self.now { self.d[i as usize] } else { f32::INFINITY } }
    fn put(&mut self, i: u32, d: f32, from: u32) { if d < self.get(i) { let k = i as usize; self.d[k] = d; self.from[k] = from; self.stamp[k] = self.now; self.heap.push((Reverse((d * 100.0) as u32), i)); } }
}
thread_local! { pub static WORK: std::cell::RefCell<Work> = Default::default(); }

impl World {
    pub fn load(path: &Path) -> Result<World, String> {
        let b = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let n = u32::from_le_bytes(b.get(..4).ok_or("empty city file")?.try_into().unwrap()) as usize;
        let h: Value = serde_json::from_slice(b.get(4..4 + n).ok_or("city file is cut off")?).map_err(|e| e.to_string())?;
        let base = (4 + n).next_multiple_of(4);
        let raw = |k: &str, size: usize| { let v = &h["sections"][k]; let (o, n) = (v[1].as_u64().unwrap() as usize + base, v[2].as_u64().unwrap() as usize); &b[o..o + n * size] };
        let f = |k: &str| -> Vec<f32> { raw(k, 4).chunks_exact(4).map(|c| f32::from_le_bytes(c.try_into().unwrap())).collect() };
        let u = |k: &str| -> Vec<u32> { raw(k, 4).chunks_exact(4).map(|c| u32::from_le_bytes(c.try_into().unwrap())).collect() };
        let strs = |v: &Value| -> Vec<String> { v.as_array().unwrap().iter().map(|s| s.as_str().unwrap().into()).collect() };
        let (at, ends, info, climb, name) = (u("road_at"), u("road_ends"), raw("road_info", 1), f("road_climb"), u("road_name"));
        let mut pts: Vec<[f32; 3]> = f("road_pts").chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect();
        let mut nodes: Vec<[f32; 2]> = f("node").chunks_exact(2).map(|c| [c[0], c[1]]).collect();
        let mut edges: Vec<Edge> = (0..name.len()).map(|i| { let (p0, p1) = (at[i], at[i + 1]); let k = &info[i * 5..i * 5 + 5];
            let len = (p0 + 1..p1).map(|p| dist([pts[p as usize][0], pts[p as usize][2]], [pts[p as usize - 1][0], pts[p as usize - 1][2]])).sum();
            Edge { a: ends[i * 2], b: ends[i * 2 + 1], p0, p1, len, class: k[0], f: k[1], bk: k[2], speed: k[3], flag: k[4], name: name[i], up: [climb[i * 2], climb[i * 2 + 1]] } }).collect();
        // The landfill lies about 3 km west of the map. One assumed road joins it to the nearest main road at the edge.
        let mirash = [h["mirash"][0].as_f64().unwrap() as f32, h["mirash"][1].as_f64().unwrap() as f32];
        let mut deg = vec![0; nodes.len()]; for e in &edges { if e.f > 0 && e.bk > 0 && (4..=7).contains(&e.class) { deg[e.a as usize] += 1; deg[e.b as usize] += 1; } }
        let gate = (0..nodes.len()).filter(|i| deg[*i] > 0).min_by(|a, b| dist(nodes[*a], mirash).total_cmp(&dist(nodes[*b], mirash))).ok_or("no main road")?;
        let g = nodes[gate]; let gh = edges.iter().find_map(|e| (e.a as usize == gate).then(|| pts[e.p0 as usize][1]).or((e.b as usize == gate).then(|| pts[e.p1 as usize - 1][1]))).unwrap();
        let p0 = pts.len() as u32; let m = 60; let bend = 420.0;
        for k in 0..=m { let t = k as f32 / m as f32; let w = (t * std::f32::consts::PI).sin() * bend; let d = [mirash[0] - g[0], mirash[1] - g[1]]; let l = d[0].hypot(d[1]); pts.push([g[0] + d[0] * t - d[1] / l * w, gh + 0.5 - 8.0 * t, g[1] + d[1] * t + d[0] / l * w]); }
        nodes.push(mirash); let len = (p0 as usize + 1..pts.len()).map(|p| dist([pts[p][0], pts[p][2]], [pts[p - 1][0], pts[p - 1][2]])).sum::<f32>();
        edges.push(Edge { a: gate as u32, b: nodes.len() as u32 - 1, p0, p1: pts.len() as u32, len, class: 9, f: 1, bk: 1, speed: 60, flag: 0, name: 0, up: [0.0, 8.0] });
        let landfill = Pos { e: edges.len() as u32 - 1, s: len - 5.0 };

        let mut node_edges = vec![vec![]; nodes.len()];
        for (i, e) in edges.iter().enumerate() { node_edges[e.a as usize].push(i as u32); if e.a != e.b { node_edges[e.b as usize].push(i as u32); } }
        let secs: Vec<f32> = edges.iter().map(|e| { let k = KMH[e.class as usize].min(e.speed.max(10) as f32); e.len / (k / 3.6) * if e.flag & 16 != 0 { 2.5 } else { 1.0 } }).collect();
        // Turns, with the mapped bans. Going round on the spot is slow and only allowed in dead ends.
        let (mut no, mut only) = (HashSet::new(), HashMap::new());
        for b in u("ban").chunks_exact(4) { if b[3] == 1 { only.insert((b[0], b[1]), b[2]); } else { no.insert((b[0], b[1], b[2])); } }
        let can = |arc: u32| { let e = &edges[(arc / 2) as usize]; e.flag & 64 == 0 && if arc % 2 == 0 { e.f > 0 } else { e.bk > 0 } };
        let dir = |arc: u32, end: bool| { let e = &edges[(arc / 2) as usize]; let (p, q) = match (arc % 2 == 0, end) { (true, true) => (e.p1 - 2, e.p1 - 1), (true, false) => (e.p0, e.p0 + 1), (false, true) => (e.p0 + 1, e.p0), (false, false) => (e.p1 - 1, e.p1 - 2) }; let (a, b) = (pts[p as usize], pts[q as usize]); (b[2] - a[2]).atan2(b[0] - a[0]) };
        let (mut next_at, mut next) = (vec![0u32], vec![]);
        for arc in 0..edges.len() as u32 * 2 {
            let i = arc / 2; let e = &edges[i as usize]; let node = if arc % 2 == 0 { e.b } else { e.a };
            if can(arc) { let heading = dir(arc, true); let dead = node_edges[node as usize].len() < 2;
                for &j in &node_edges[node as usize] { for d in 0..2 {
                    let to = j * 2 + d; let t = &edges[j as usize]; let starts = if d == 0 { t.a } else { t.b };
                    if starts != node || !can(to) { continue; }
                    let back = j == i && to != arc;
                    if back && !dead { if !(class_small(e.class)) { continue; } }
                    if !back && (no.contains(&(i, node, j)) || only.get(&(i, node)).is_some_and(|o| *o != j)) { continue; }
                    let turn = (dir(to, false) - heading + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
                    let wait = if back { if dead { 35.0 } else { 90.0 } } else if turn < -0.7 { 7.0 } else if turn > 0.7 { 4.0 } else { 1.0 };
                    next.push((to, wait + secs[i as usize])); } } }
            next_at.push(next.len() as u32);
        }
        // Keep only what a truck can reach from the landfill and come back from.
        let n_arc = edges.len() * 2; let reach = |back: bool| { let mut adj = vec![vec![]; if back { n_arc } else { 0 }]; if back { for a in 0..n_arc { for x in &next[next_at[a] as usize..next_at[a + 1] as usize] { adj[x.0 as usize].push(a as u32); } } }
            let mut ok = vec![false; n_arc]; let mut st = vec![landfill.e * 2, landfill.e * 2 + 1]; while let Some(a) = st.pop() { if ok[a as usize] { continue; } ok[a as usize] = true; if back { st.extend(&adj[a as usize]); } else { st.extend(next[next_at[a as usize] as usize..next_at[a as usize + 1] as usize].iter().map(|x| x.0)); } } ok };
        let (r, q) = (reach(false), reach(true)); let drivable: Vec<bool> = (0..edges.len()).map(|i| (0..2).any(|d| r[i * 2 + d] && q[i * 2 + d])).collect();

        let mut grid: HashMap<(i32, i32), Vec<u32>> = HashMap::new();
        for (i, e) in edges.iter().enumerate() { for p in e.p0..e.p1 { let p = pts[p as usize]; let v = grid.entry(((p[0] / 50.0).floor() as i32, (p[2] / 50.0).floor() as i32)).or_default(); if v.last() != Some(&(i as u32)) { v.push(i as u32); } } }
        let groups = h["groups"].as_array().unwrap().iter().map(|g| (g[0].as_str().unwrap().into(), g[1].as_str().unwrap().into(), g[2] == 1)).collect();
        let runs = h["runs"].as_array().unwrap().iter().map(|r| Run { day: r["day"].as_u64().unwrap() as u8, hour: r["hour"].as_u64().unwrap() as u8, round: r["round"].as_str().unwrap().into(), groups: r["groups"].as_array().unwrap().iter().map(|g| g.as_u64().unwrap() as u32).collect() }).collect();
        let (he, hs, folk, kind) = (u("home_edge"), f("home_at"), f("folk"), raw("kind", 1));
        let homes = (0..folk.len()).filter(|i| folk[*i] > 0.0 && he[*i] != u32::MAX).map(|i| { Home { edge: he[i], s: hs[i * 2], off: hs[i * 2 + 1], folk: folk[i], flat: kind[i * 4] == 1, b: i as u32 } }).collect();
        let mut w = World { origin: [h["origin"][0].as_f64().unwrap(), h["origin"][1].as_f64().unwrap()], pts, nodes, names: strs(&h["names"]), node_edges, next_at, next, secs, drivable, sites: vec![], groups, runs, buildings: folk.len(), homes, shops: vec![], landfill, depot: landfill, mirash, grid, edges };
        w.shops = f("shop").chunks_exact(3).filter_map(|s| { let (p, off) = w.snap([s[0], s[1]], 150.0, false)?; Some(Home { edge: p.e, s: p.s, off, folk: s[2], flat: true, b: u32::MAX }) }).collect();
        for s in h["sites"].as_array().unwrap() {
            let n = |i: usize| s[i].as_f64().unwrap(); let mut pos = Pos { e: n(1) as u32, s: n(2) as f32 }; let mut xz = [n(6) as f32, n(7) as f32];
            if !w.drivable[pos.e as usize] { let Some((p, _)) = w.snap(xz, 120.0, true) else { continue }; pos = p; let q = w.at(pos); xz = [q[0], q[2]]; }
            w.sites.push(Site { pos, xz, big: n(3) as u16, small: n(4) as u16, door: n(5) == 1.0, group: n(0) as u32, kind: BinKind::usual(n(5) == 1.0, n(0) as u32) });
        }
        // Where the trucks sleep is not published: a yard by the railway in the west is assumed.
        w.depot = w.snap(w.from_ll(42.6475, 21.1395), 400.0, true).ok_or("no depot")?.0;
        Ok(w)
    }
    pub fn from_ll(&self, lat: f64, lon: f64) -> [f32; 2] { [((lon - self.origin[1]) * self.origin[0].to_radians().cos() * 111_320.0) as f32, (-(lat - self.origin[0]) * 110_574.0 * 1.0067) as f32] }
    pub fn to_ll(&self, p: [f32; 2]) -> [f64; 2] { [self.origin[0] - p[1] as f64 / (110_574.0 * 1.0067), self.origin[1] + p[0] as f64 / (self.origin[0].to_radians().cos() * 111_320.0)] }
    pub fn street(&self, p: Pos) -> &str { let e = &self.edges[p.e as usize]; if e.class == 9 { "Mirash" } else { &self.names[e.name as usize] } }
    /// Point on the road, with height.
    pub fn at(&self, p: Pos) -> [f32; 3] {
        let e = &self.edges[p.e as usize]; let mut s = p.s.clamp(0.0, e.len);
        for k in e.p0 as usize..e.p1 as usize - 1 { let (a, b) = (self.pts[k], self.pts[k + 1]); let d = dist([a[0], a[2]], [b[0], b[2]]); if s <= d || k + 2 == e.p1 as usize { let t = (s / d.max(1e-3)).min(1.0); return [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t); } s -= d; }
        self.pts[e.p0 as usize]
    }
    /// Nearest street within `reach` metres.
    pub fn snap(&self, p: [f32; 2], reach: f32, truck: bool) -> Option<(Pos, f32)> {
        let c = ((p[0] / 50.0).floor() as i32, (p[1] / 50.0).floor() as i32); let r = (reach / 50.0).ceil() as i32; let mut best: Option<(Pos, f32)> = None;
        for dx in -r..=r { for dz in -r..=r { for &i in self.grid.get(&(c.0 + dx, c.1 + dz)).into_iter().flatten() {
            let e = &self.edges[i as usize]; if truck && (!self.drivable[i as usize] || e.flag & 2 != 0) { continue; } let mut s = 0.0;
            for k in e.p0 as usize..e.p1 as usize - 1 { let (a, b) = (self.pts[k], self.pts[k + 1]); let (ux, uz) = (b[0] - a[0], b[2] - a[2]); let l = ux.hypot(uz); let t = (((p[0] - a[0]) * ux + (p[1] - a[2]) * uz) / (l * l).max(1e-6)).clamp(0.0, 1.0); let d = dist(p, [a[0] + ux * t, a[2] + uz * t]); if d < best.map_or(reach, |b| b.1) { best = Some((Pos { e: i, s: s + l * t }, d)); } s += l; }
        } } }
        best
    }
    fn ways(&self, p: Pos) -> [(u32, f32, bool); 2] { let e = &self.edges[p.e as usize]; let t = self.secs[p.e as usize] / e.len.max(0.1); [(p.e * 2, p.s * t, e.f > 0), (p.e * 2 + 1, (e.len - p.s) * t, e.bk > 0)] }
    fn seed(&self, k: &mut Work, from: Pos) { k.start(self.edges.len() * 2); for (arc, into, ok) in self.ways(from) { if ok { for &(n, c) in &self.next[self.next_at[arc as usize] as usize..self.next_at[arc as usize + 1] as usize] { k.put(n, c - into, u32::MAX - (arc % 2)); } } } }
    fn direct(&self, a: Pos, b: Pos) -> Option<f32> { if a.e != b.e { return None; } let e = &self.edges[a.e as usize]; (if b.s >= a.s { e.f > 0 } else { e.bk > 0 }).then(|| (b.s - a.s).abs() * self.secs[a.e as usize] / e.len.max(0.1)) }
    /// Free-flow seconds from one place to many.
    pub fn row(&self, k: &mut Work, from: Pos, to: &[Pos], out: &mut [f32]) {
        self.seed(k, from);
        while let Some((Reverse(d), a)) = k.heap.pop() { let d = d as f32 / 100.0; if d > k.get(a) + 0.02 { continue; } let d = k.get(a); for &(n, c) in &self.next[self.next_at[a as usize] as usize..self.next_at[a as usize + 1] as usize] { k.put(n, d + c, a); } }
        for (o, t) in out.iter_mut().zip(to) { let mut b = self.direct(from, *t).unwrap_or(f32::INFINITY); for (arc, into, ok) in self.ways(*t) { if ok { b = b.min(k.get(arc) + into); } } *o = b.min(1e6); }
    }
    /// Quickest drive between two places: what it takes, and optionally the streets used.
    pub fn drive(&self, from: Pos, to: Pos, mut arcs: Option<&mut Vec<u32>>) -> Trip {
        WORK.with_borrow_mut(|k| {
            let direct = self.direct(from, to); let goal = self.ways(to); let mut best = (direct.unwrap_or(f32::INFINITY), u32::MAX);
            self.seed(k, from);
            while let Some((Reverse(d), a)) = k.heap.pop() { if d as f32 / 100.0 >= best.0 { break; } if d as f32 / 100.0 > k.get(a) + 0.02 { continue; } let d = k.get(a);
                for g in goal { if g.2 && g.0 == a && d + g.1 < best.0 { best = (d + g.1, a); } }
                for &(n, c) in &self.next[self.next_at[a as usize] as usize..self.next_at[a as usize + 1] as usize] { k.put(n, d + c, a); } }
            if best.0.is_infinite() { return Trip { secs: 1e6, m: 0.0, up: 0.0 }; }
            let up = |arc: u32, share: f32| self.edges[(arc / 2) as usize].up[(arc % 2) as usize] * share;
            let mut t = Trip { secs: best.0, ..Default::default() };
            if best.1 == u32::MAX { let d = (to.s - from.s).abs(); let arc = from.e * 2 + (to.s < from.s) as u32; t.m = d; t.up = up(arc, d / self.edges[from.e as usize].len.max(0.1)); if let Some(v) = &mut arcs { v.push(arc); } return t; }
            let e = &self.edges[to.e as usize]; let last = if best.1 % 2 == 0 { to.s } else { e.len - to.s }; t.m += last; t.up += up(best.1, last / e.len.max(0.1));
            let mut a = best.1; let mut list = vec![a];
            loop { let f = k.from[a as usize]; if f >= u32::MAX - 1 { let arc = from.e * 2 + (u32::MAX - f); let e = &self.edges[from.e as usize]; let d = if arc % 2 == 0 { e.len - from.s } else { from.s }; t.m += d; t.up += up(arc, d / e.len.max(0.1)); list.push(arc); break; } a = f; t.m += self.edges[(a / 2) as usize].len; t.up += up(a, 1.0); list.push(a); }
            if let Some(v) = arcs { list.reverse(); *v = list; }
            t
        })
    }
    /// The driven line with seconds at every point, for drawing and for the truck on screen.
    pub fn line(&self, from: Pos, to: Pos) -> (Trip, Vec<[f32; 4]>) {
        let mut arcs = vec![]; let t = self.drive(from, to, Some(&mut arcs)); let mut out: Vec<[f32; 4]> = vec![]; if arcs.is_empty() { let p = self.at(from); return (t, vec![[p[0], p[1], p[2], 0.0]]); }
        let n = arcs.len(); let mut secs = 0.0f32;
        for (i, arc) in arcs.iter().enumerate() {
            let e = &self.edges[(arc / 2) as usize]; let pace = self.secs[(arc / 2) as usize] / e.len.max(0.1); let fwd = arc % 2 == 0;
            let (s0, s1) = (if i == 0 { from.s } else if fwd { 0.0 } else { e.len }, if i + 1 == n { to.s } else if fwd { e.len } else { 0.0 });
            let (lo, hi) = (s0.min(s1), s0.max(s1)); let mut mid = vec![]; let mut s = 0.0;
            for k in e.p0..e.p1 { if k > e.p0 { let (a, b) = (self.pts[k as usize - 1], self.pts[k as usize]); s += dist([a[0], a[2]], [b[0], b[2]]); } if s > lo + 0.5 && s < hi - 0.5 { mid.push((s, self.pts[k as usize])); } }
            if !fwd { mid.reverse(); }
            let id = (arc / 2) as u32; let mut row = vec![(s0, self.at(Pos { e: id, s: s0 }))]; row.extend(mid); row.push((s1, self.at(Pos { e: id, s: s1 })));
            // Keep to the right half of two-way streets.
            let side = if e.f > 0 && e.bk > 0 && e.class != 9 { 1.9 } else { 0.0 };
            for j in 0..row.len() { let (a, b) = (row[j.saturating_sub(1)].1, row[(j + 1).min(row.len() - 1)].1); let (dx, dz) = (b[0] - a[0], b[2] - a[2]); let l = dx.hypot(dz).max(0.01); if j > 0 { secs += (row[j].0 - row[j - 1].0).abs() * pace; } else if i > 0 { secs += 1.0; } let p = row[j].1; out.push([p[0] - dz / l * side, p[1], p[2] + dx / l * side, secs]); }
        }
        // The turn waits are spread over the whole drive, so both ways of counting agree.
        let k = t.secs / secs.max(0.1); for p in &mut out { p[3] *= k; } (t, out)
    }
    /// Walking metres to the nearest of some places, for every node, and which place it is.
    pub fn walk(&self, sites: &[(u32, Pos)], limit: f32) -> (Vec<f32>, Vec<u32>, HashMap<u32, Vec<(f32, u32)>>) {
        let (mut d, mut who) = (vec![f32::INFINITY; self.nodes.len()], vec![u32::MAX; self.nodes.len()]); let mut h = BinaryHeap::new(); let mut on: HashMap<u32, Vec<(f32, u32)>> = HashMap::new();
        for &(i, p) in sites { let e = &self.edges[p.e as usize]; on.entry(p.e).or_default().push((p.s, i)); for (n, x) in [(e.a, p.s), (e.b, e.len - p.s)] { if x < d[n as usize] { d[n as usize] = x; who[n as usize] = i; h.push((Reverse((x * 10.0) as u32), n)); } } }
        while let Some((Reverse(k), n)) = h.pop() { let x = d[n as usize]; if k as f32 / 10.0 > x + 0.2 || x > limit { continue; } for &e in &self.node_edges[n as usize] { let g = &self.edges[e as usize]; if g.class >= 7 { continue; } let m = if g.a == n { g.b } else { g.a }; if x + g.len < d[m as usize] { d[m as usize] = x + g.len; who[m as usize] = who[n as usize]; h.push((Reverse(((x + g.len) * 10.0) as u32), m)); } } }
        (d, who, on)
    }
    pub fn walk_from(&self, h: &Home, w: &(Vec<f32>, Vec<u32>, HashMap<u32, Vec<(f32, u32)>>)) -> (f32, u32) {
        let e = &self.edges[h.edge as usize]; let mut b = (f32::INFINITY, u32::MAX);
        for (n, x) in [(e.a, h.s), (e.b, e.len - h.s)] { let d = w.0[n as usize] + x; if d < b.0 { b = (d, w.1[n as usize]); } }
        for &(s, i) in w.2.get(&h.edge).into_iter().flatten() { let d = (s - h.s).abs(); if d < b.0 { b = (d, i); } }
        (b.0 + h.off, b.1)
    }
}
fn class_small(c: u8) -> bool { c <= 3 }
