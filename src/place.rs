//! Where should the containers stand? Nobody walks further than the limit, no point holds more than a truck stop can
//! handle, and as few points as possible, because every stop costs the trucks time.
use crate::{sim::*, world::*};
use rayon::prelude::*;
use serde::Serialize;
use std::{cmp::Reverse, collections::{BinaryHeap, HashMap}, sync::Arc};

#[derive(Serialize, Clone, Debug, Default)]
pub struct Score { pub points: usize, pub containers: u32, pub walk: f32, pub far: f32, pub within: f32, pub people: f32, pub short: f32 }

/// How well a set of containers serves the people who depend on containers.
pub fn score(w: &World, s: &Sim, limit: f32) -> Score {
    let (homes, net) = users(w, s); let _ = &homes; let mut d: Vec<(f32, f32)> = homes.iter().map(|h| (w.walk_from(&w.homes[*h as usize], &net).0.min(900.0), w.homes[*h as usize].folk)).collect(); d.sort_by(|a, b| a.0.total_cmp(&b.0));
    let all: f32 = d.iter().map(|x| x.1).sum::<f32>().max(1.0); let mut c = 0.0; let far = d.iter().find(|x| { c += x.1; c > all * 0.95 }).map_or(0.0, |x| x.0); let big: Vec<&Bin> = s.bins.iter().filter(|b| !b.site.door).collect(); let served: f32 = big.iter().map(|b| b.folk).sum::<f32>().max(1.0);
    Score { points: big.len(), containers: big.iter().map(|b| b.site.big as u32).sum(), walk: d.iter().map(|x| x.0 * x.1).sum::<f32>() / all, far, within: d.iter().filter(|x| x.0 <= limit).map(|x| x.1).sum::<f32>() / all, people: served, short: big.iter().filter(|b| b.rate > b.cap).map(|b| b.folk).sum::<f32>() / served }
}
type Net = (Vec<f32>, Vec<u32>, HashMap<u32, Vec<(f32, u32)>>);
/// Homes that have no house bin at the door. Always measured against the published plan, so that both layouts serve the same people.
fn users(w: &World, s: &Sim) -> (Vec<u32>, Net) {
    let cut = |v: &[Bin], door: bool| v.iter().filter(|b| b.site.door == door).map(|b| (b.id, b.site.pos)).collect::<Vec<_>>(); let net = w.walk(&cut(&s.bins, false), 900.0); let door = w.walk(&cut(&s.bins, true), 120.0);
    let plan: Vec<_> = w.sites.iter().enumerate().filter(|b| !b.1.door).map(|(i, b)| (i as u32, b.pos)).collect(); let first = w.walk(&plan, 700.0);
    ((0..w.homes.len() as u32).into_par_iter().filter(|i| { let h = &w.homes[*i as usize]; w.walk_from(h, &first).0 < 600.0 && (h.flat || w.walk_from(h, &door).0 >= 110.0) }).collect(), net)
}

pub fn place(w: &Arc<World>, now: &Sim, limit: f32) -> Vec<Site> {
    let (homes, _) = users(w, now); let mut on: HashMap<u32, Vec<u32>> = HashMap::new(); for h in &homes { on.entry(w.homes[*h as usize].edge).or_default().push(*h); }
    // Every 30 m along every street a truck can drive is a possible place.
    let mut spots: Vec<Pos> = vec![]; for (i, e) in w.edges.iter().enumerate() { if !w.drivable[i] || e.class > 5 || e.flag & 0b1011 != 0 || e.len < 12.0 { continue; } let n = (e.len / 30.0).ceil() as usize; for k in 0..n { spots.push(Pos { e: i as u32, s: e.len * (k as f32 + 0.5) / n as f32 }); } }
    let reach: Vec<Vec<(u32, f32)>> = spots.par_iter().map(|p| {
        let e = &w.edges[p.e as usize]; let mut d: HashMap<u32, f32> = HashMap::new(); let mut h = BinaryHeap::new(); let mut out: HashMap<u32, f32> = HashMap::new();
        let mut see = |h: u32, x: f32| { let x = x + w.homes[h as usize].off; if x <= limit { let o = out.entry(h).or_insert(x); if x < *o { *o = x; } } };
        for &q in on.get(&p.e).into_iter().flatten() { see(q, (w.homes[q as usize].s - p.s).abs()); }
        for (n, x) in [(e.a, p.s), (e.b, e.len - p.s)] { h.push((Reverse((x * 10.0) as u32), n)); d.insert(n, x); }
        while let Some((Reverse(k), n)) = h.pop() { let x = d[&n]; if k as f32 / 10.0 > x + 0.2 || x > limit { continue; } for &i in &w.node_edges[n as usize] { let g = &w.edges[i as usize]; if g.class >= 7 { continue; } for &q in on.get(&i).into_iter().flatten() { let s = w.homes[q as usize].s; see(q, x + if g.a == n { s } else { g.len - s }); } let m = if g.a == n { g.b } else { g.a }; let y = x + g.len; if y < limit && y < *d.get(&m).unwrap_or(&f32::INFINITY) { d.insert(m, y); h.push((Reverse((y * 10.0) as u32), m)); } } }
        let mut v: Vec<_> = out.into_iter().collect(); v.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0))); v }).collect();
    let c = &now.cfg; let all: f32 = homes.iter().map(|h| w.homes[*h as usize].folk).sum(); let served: f32 = now.bins.iter().filter(|b| !b.site.door).map(|b| b.folk).sum(); let k = served / all.max(1.0);
    let most = 7.0 * c.bin_kg / (c.kg_day * 1.35); // people one point can take with seven containers and a day between visits
    let gain = |v: &[(u32, f32)], open: &[bool]| { let mut g = 0.0; for (h, _) in v { if !open[*h as usize] { g += w.homes[*h as usize].folk * k; if g >= most { return most; } } } g };
    let held = w.walk(&now.bins.iter().filter(|b| b.site.kind.special()).map(|b| (b.id, b.site.pos)).collect::<Vec<_>>(), limit); // underground containers and skips stay where they are
    let mut done: Vec<bool> = w.homes.iter().map(|h| w.walk_from(h, &held).0 <= limit).collect(); let mut heap: BinaryHeap<(u32, u32)> = reach.iter().enumerate().map(|(i, v)| (gain(v, &done) as u32 * 64 + (i % 64) as u32, i as u32)).collect(); let mut picked: Vec<u32> = vec![];
    while let Some((g, i)) = heap.pop() { let real = gain(&reach[i as usize], &done) as u32 * 64 + i % 64; if real + 64 < g { heap.push((real, i)); continue; } if real < 9 * 64 { break; } picked.push(i); let mut f = 0.0; for (h, _) in &reach[i as usize] { if !done[*h as usize] { f += w.homes[*h as usize].folk * k; done[*h as usize] = true; if f >= most { break; } } } }
    // Move each point to the middle of the people who really use it.
    for _ in 0..6 {
        let net = w.walk(&picked.iter().enumerate().map(|(i, p)| (i as u32, spots[*p as usize])).collect::<Vec<_>>(), limit * 1.6); let mut mine: Vec<Vec<u32>> = vec![vec![]; picked.len()];
        for h in &homes { let a = w.walk_from(&w.homes[*h as usize], &net); if a.1 != u32::MAX { mine[a.1 as usize].push(*h); } }
        let mut near: HashMap<(i32, i32), Vec<u32>> = HashMap::new(); for (i, p) in spots.iter().enumerate() { let q = w.at(*p); near.entry(((q[0] / 90.0).floor() as i32, (q[2] / 90.0).floor() as i32)).or_default().push(i as u32); }
        let next: Vec<Option<u32>> = picked.par_iter().zip(&mine).map(|(p, m)| { if m.is_empty() { return None; } let q = w.at(spots[*p as usize]); let cell = ((q[0] / 90.0).floor() as i32, (q[2] / 90.0).floor() as i32); let cost = |i: u32| { let v: HashMap<u32, f32> = reach[i as usize].iter().copied().collect(); m.iter().map(|h| { let x = v.get(h).copied().unwrap_or(limit * 2.2); w.homes[*h as usize].folk * x * (1.0 + x / limit) }).sum::<f32>() }; let mut b = (cost(*p), *p); for dx in -1..=1 { for dz in -1..=1 { for &i in near.get(&(cell.0 + dx, cell.1 + dz)).into_iter().flatten() { let c = cost(i); if c < b.0 - 0.1 { b = (c, i); } } } } Some(b.1) }).collect();
        let mut new: Vec<u32> = next.into_iter().flatten().collect(); new.sort(); new.dedup(); if new == picked { break; } picked = new;
    }
    let mut out: Vec<Site> = now.bins.iter().filter(|b| b.site.door || b.site.kind.special()).map(|b| b.site.clone()).collect();
    out.extend(picked.iter().map(|i| { let p = spots[*i as usize]; let q = w.at(p); Site { pos: p, xz: [q[0], q[2]], big: 1, small: 0, door: false, group: u32::MAX, kind: BinKind::Plastic } }));
    // How many containers each point needs, from the people and shops that end up using it.
    let mut t = now.clone(); t.live = false; t.set_sites(out); t.bins.iter().map(|b| { let mut s = b.site.clone(); if !s.door && !s.kind.special() { s.big = (b.rate * 1.35 / c.bin_kg).ceil().clamp(1.0, 14.0) as u16; } s }).collect()
}
/// Walking metres from every building to its nearest bin: 65535 where nobody lives, 60000 for houses with their own bin.
pub fn walks(w: &World, sites: &[Site]) -> Vec<u16> {
    let cut = |door: bool| sites.iter().enumerate().filter(|b| b.1.door == door).map(|(i, b)| (i as u32, b.pos)).collect::<Vec<_>>(); let (net, door) = (w.walk(&cut(false), 1500.0), w.walk(&cut(true), 120.0)); let mut o = vec![65535u16; w.buildings];
    for h in &w.homes { o[h.b as usize] = if !h.flat && w.walk_from(h, &door).0 < 110.0 { 60000 } else { w.walk_from(h, &net).0.min(3000.0) as u16 }; } o
}
