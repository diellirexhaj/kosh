//! Trucks, bins and the landfill, moving through time. The same engine drives the live map and the what-if runs.
use crate::{solve::{solve, Task}, world::*};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::{collections::{HashSet, VecDeque}, sync::Arc};

pub const DAY: f64 = 86400.0;
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Policy { /// the rounds printed in the 2021 plan
    Plan, /// rounds worked out every shift from how full the bins are
    Smart }
#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(default)]
pub struct Cfg { pub trucks: usize, pub policy: Policy, /// landfill hours, 0 to 24 means always open
    pub open: f64, pub close: f64, /// crews that start at 06, 14 and 21 when rounds are worked out
    pub crews: [usize; 3], pub people: f32, pub kg_day: f32, /// what a large truck carries
    pub cap_kg: f32, pub bin_kg: f32, pub diesel: f32, pub wage: f32, /// how many of the trucks are the medium kind
    pub medium: usize, /// mini tippers, crane trucks, skip loaders on call
    pub service: [usize; 3] }
impl Default for Cfg { fn default() -> Self { Cfg { trucks: 17, policy: Policy::Plan, open: 6.0, close: 24.0, crews: [17, 3, 10], people: 190_000.0, kg_day: 0.805, cap_kg: 8000.0, bin_kg: 110.0, diesel: 1.35, wage: 3.6, medium: 5, service: [1, 1, 1] } } }

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug)]
#[serde(rename_all = "lowercase")]
pub enum St { Depot, Driving, Collecting, Landfill, Waiting, Tipping, Home, Broken, Offline }
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug)]
#[serde(rename_all = "lowercase")]
pub enum TruckKind { Large, Medium, Mini, Crane, Skip }
impl TruckKind {
    /// Payload as a share of a large truck. Usual sizes of such vehicles, not those of the company.
    pub fn share(self) -> f32 { match self { TruckKind::Large => 1.0, TruckKind::Medium => 0.6, TruckKind::Mini => 0.2, TruckKind::Crane => 0.8, TruckKind::Skip => 0.35 } }
    /// 0 drives rounds, 1 empties underground containers, 2 swaps skips, 3 only goes where it is sent.
    pub fn class(self) -> u8 { match self { TruckKind::Large | TruckKind::Medium => 0, TruckKind::Crane => 1, TruckKind::Skip => 2, TruckKind::Mini => 3 } }
    pub fn suits(self, b: BinKind) -> bool { match b { BinKind::Underground => self == TruckKind::Crane, BinKind::Skip => self == TruckKind::Skip, _ => matches!(self.class(), 0 | 3) } } }
#[derive(Clone)]
pub struct Bin { pub site: Site, pub kg: f32, pub t: f64, pub rate: f32, pub cap: f32, pub folk: f32, pub homes: u32, pub emptied: f64, pub id: u32 }
#[derive(Clone)]
pub struct Job { pub name: String, pub stops: VecDeque<u32>, pub due: f64, pub secs: f32, pub weight: f32, pub class: u8, pub kg: f32 }
#[derive(Clone)]
pub struct Truck {
    pub id: u32, pub name: String, pub st: St, pub since: f64, pub until: f64, pub pos: Pos, pub to: Option<u32>, pub job: String, pub stops: VecDeque<u32>, pub done: u32,
    pub kg: f32, pub shift: f64, pub m: f32, pub litres: f32, pub lifts: u32, pub loads: u32, pub line: Vec<[f32; 4]>, pub pace: f32, pub real: bool, pub fix: Option<Fix>, pub kind: TruckKind, /// what it did in the last day: when, what, at which stop
    pub acts: VecDeque<(f64, St, u32)>,
}
#[derive(Clone, Copy, Debug, Default)]
pub struct Fix { pub x: f32, pub y: f32, pub z: f32, pub heading: f32, pub kmh: f32, pub at: f64, pub still: f64 }
#[derive(Clone, Default, Serialize, Debug)]
pub struct Stats { pub km: f32, pub litres: f32, pub tonnes: f32, pub lifts: u32, pub loads: u32, pub missed: u32, pub crew_h: f32, pub wait_h: f32, /// hourly samples of container points
    pub samples: u32, pub over: u64, pub points: u64, pub pile_kg: f64, pub late: u32, pub home_over: f64, pub home_all: f64 }
#[derive(Clone, Serialize)]
pub struct Event { pub t: f64, pub kind: &'static str, pub text: String, pub x: f32, pub z: f32, pub truck: Option<u32>, pub site: Option<u32> }

#[derive(Clone)]
pub struct Sim {
    pub w: Arc<World>, pub cfg: Cfg, pub t: f64, pub bins: Vec<Bin>, pub trucks: Vec<Truck>, pub queue: VecDeque<Job>, pub stats: Stats, pub yesterday: Stats, pub live: bool,
    pub events: VecDeque<Event>, bays: [f64; 2], door_days: Vec<u8>, by_group: Vec<Vec<u32>>, planned_h: i64, next_id: u32, pub budget: usize, pub over_now: HashSet<u32>, /// every full hour: time, points overflowing, tonnes on the street, tonnes, km, lifts, missed, trucks out
    pub hours: VecDeque<[f64; 8]>,
}

/// Share of a day's waste that has been thrown away by each hour. An assumption: little at night, most in the evening.
fn thrown(t: f64) -> f64 { const H: [f64; 25] = [0.0, 0.01, 0.015, 0.02, 0.025, 0.03, 0.045, 0.085, 0.14, 0.19, 0.235, 0.28, 0.325, 0.375, 0.425, 0.475, 0.525, 0.58, 0.64, 0.71, 0.79, 0.87, 0.93, 0.97, 1.0]; let d = (t / DAY).floor(); let h = (t / 3600.0).rem_euclid(24.0); let i = h as usize; d + H[i] + (H[i + 1] - H[i]) * (h - i as f64) }
pub fn hour(t: f64) -> f64 { (t / 3600.0).rem_euclid(24.0) }
fn shift_of(t: f64) -> usize { match hour(t) { h if (6.0..14.0).contains(&h) => 0, h if (14.0..21.0).contains(&h) => 1, _ => 2 } }
const SHIFT: f64 = 8.0 * 3600.0;

/// No two days are alike: each bin gets between 50 and 150 percent of its usual waste. Planners do not know this number.
fn luck(id: u32, day: i64) -> f64 { let mut h = (id as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (day as u64).wrapping_mul(0xD1B5_4A32_D192_ED03); h ^= h >> 31; h = h.wrapping_mul(0x94D0_49BB_1331_11EB); h ^= h >> 29; 0.5 + (h % 1000) as f64 / 999.0 }
impl Bin {
    /// What is really in it.
    pub fn at(&self, t: f64) -> f32 { let (a, b) = ((self.t / DAY).floor() as i64, (t / DAY).floor() as i64); let mut sum = 0.0; for d in a..=b { let lo = self.t.max(d as f64 * DAY); let hi = t.min((d + 1) as f64 * DAY); if hi > lo { sum += (thrown(hi) - thrown(lo)) * luck(self.id, d); } } self.kg + self.rate * sum as f32 }
    /// What a planner would expect, from the usual amount and the time since the last visit.
    pub fn guess(&self, t: f64) -> f32 { self.kg + self.rate * (thrown(t) - thrown(self.t)).max(0.0) as f32 }
    pub fn full(&self, t: f64) -> f32 { self.at(t) / self.cap.max(1.0) }
    pub fn work(&self) -> f32 { if self.site.door { 25.0 + 12.0 * self.homes.min(40) as f32 } else if self.site.kind == BinKind::Underground { 90.0 + 150.0 * self.site.big as f32 } else if self.site.kind == BinKind::Skip { 420.0 } else { 70.0 + 50.0 * self.site.big as f32 + 12.0 * self.site.small as f32 } } }

impl Sim {
    pub fn new(w: Arc<World>, cfg: Cfg, sites: Vec<Site>, t: f64) -> Sim {
        let mut s = Sim { cfg, t, bins: vec![], trucks: vec![], queue: VecDeque::new(), stats: Stats::default(), yesterday: Stats::default(), live: false, events: VecDeque::new(), bays: [0.0; 2], door_days: vec![], by_group: vec![], planned_h: (t / 3600.0).floor() as i64 - 1, next_id: 1, budget: 30_000, over_now: HashSet::new(), hours: VecDeque::new(), w };
        s.set_sites(sites); s.set_trucks(); s
    }
    pub fn set_sites(&mut self, sites: Vec<Site>) {
        let old: std::collections::HashMap<(u32, u32, bool), (f32, f64)> = self.bins.iter().map(|b| ((b.site.pos.e, b.site.pos.s as u32, b.site.door), (b.at(self.t), b.emptied))).collect(); let t = self.t;
        self.bins = sites.into_iter().enumerate().map(|(i, s)| { let o = old.get(&(s.pos.e, s.pos.s as u32, s.door)); Bin { kg: o.map_or(0.0, |o| o.0), t, rate: 0.0, cap: 1.0, folk: 0.0, homes: 0, emptied: o.map_or(t - DAY, |o| o.1), id: i as u32, site: s } }).collect();
        for k in &mut self.trucks { if !k.real { k.stops.clear(); k.to = None; if matches!(k.st, St::Driving | St::Collecting) { k.until = t; } } } self.queue.clear(); 
        self.by_group = vec![vec![]; self.w.groups.len()]; for b in self.bins.iter().filter(|b| !b.site.kind.special()) { if let Some(v) = self.by_group.get_mut(b.site.group as usize) { v.push(b.id); } }
        self.door_days = vec![0; self.bins.len()]; for r in &self.w.runs { for g in &r.groups { for b in &self.by_group[*g as usize] { self.door_days[*b as usize] |= 1 << r.day; } } }
        self.assign(); self.over_now = self.bins.iter().filter(|b| !b.site.door && b.at(t) > b.cap).map(|b| b.id).collect();
    }
    /// Who uses which bin: everyone walks to the nearest one. House bins are for houses, flats use containers.
    pub fn assign(&mut self) {
        let now = self.t; for b in &mut self.bins { b.kg = b.at(now); b.t = now; }
        let (big, door): (Vec<_>, Vec<_>) = self.bins.iter().map(|b| (b.id, b.site.pos, b.site.door)).partition(|b| !b.2); let cut = |v: Vec<(u32, Pos, bool)>| v.into_iter().map(|b| (b.0, b.1)).collect::<Vec<_>>();
        let (big, door) = (self.w.walk(&cut(big), 700.0), self.w.walk(&cut(door), 120.0));
        let pick: Vec<(u32, f32, f32)> = self.w.homes.par_iter().map(|h| { let a = self.w.walk_from(h, &big); if !h.flat { let d = self.w.walk_from(h, &door); if d.0 < 110.0 { return (d.1, d.0, h.folk); } } if a.0 < 600.0 { (a.1, a.0, h.folk) } else { (u32::MAX, a.0, h.folk) } }).collect();
        for b in &mut self.bins { b.folk = 0.0; b.homes = 0; b.rate = 0.0; }
        let all: f32 = pick.iter().filter(|p| p.0 != u32::MAX).map(|p| p.2).sum(); let k = self.cfg.people / all.max(1.0);
        for p in &pick { if p.0 != u32::MAX { let b = &mut self.bins[p.0 as usize]; b.folk += p.2 * k; b.homes += 1; } }
        for s in &self.w.shops { let a = self.w.walk_from(s, &big); if a.0 < 500.0 && a.1 != u32::MAX { self.bins[a.1 as usize].rate += s.folk; } }
        for b in &mut self.bins { b.rate += b.folk * self.cfg.kg_day; b.cap = if b.site.door { 30.0 * b.homes.max(1) as f32 } else if b.site.kind.special() { b.site.big as f32 * self.cfg.bin_kg * b.site.kind.litres() / 1100.0 } else { b.site.big as f32 * self.cfg.bin_kg + b.site.small as f32 * 20.0 }.max(10.0); }
    }
    pub fn set_trucks(&mut self) {
        let n = self.cfg.trucks.clamp(1, 120); let of = |s: &Sim, class: u8| -> Vec<usize> { (0..s.trucks.len()).filter(|i| !s.trucks[*i].real && s.trucks[*i].kind.class() == class).collect() }; let sim = of(self, 0);
        for i in sim.iter().skip(n).rev() { let k = self.trucks.remove(*i); self.hand_back(k.stops, k.job, 0); }
        for i in sim.len()..n { let id = self.next_id; self.next_id += 1; self.trucks.push(Truck::new(id, format!("K-{:02}", i + 1), self.w.depot, self.t)); }
        let med = self.cfg.medium.min(n); for (i, k) in of(self, 0).into_iter().enumerate() { self.trucks[k].kind = if (i + 1) * med / n > i * med / n { TruckKind::Medium } else { TruckKind::Large }; }
        for (n, kind, c) in [(self.cfg.service[0], TruckKind::Mini, 'M'), (self.cfg.service[1], TruckKind::Crane, 'C'), (self.cfg.service[2], TruckKind::Skip, 'S')] { let v = of(self, kind.class());
            for i in v.iter().skip(n).rev() { let k = self.trucks.remove(*i); self.hand_back(k.stops, k.job, kind.class()); }
            for i in v.len()..n { let id = self.next_id; self.next_id += 1; let mut k = Truck::new(id, format!("{c}-{}", i + 1), self.w.depot, self.t); k.kind = kind; self.trucks.push(k); } }
    }
    pub fn room(&self, k: &Truck) -> f32 { self.cfg.cap_kg * k.kind.share() }
    fn hand_back(&mut self, stops: VecDeque<u32>, name: String, class: u8) { if !stops.is_empty() { self.queue.push_front(Job { name, stops, due: self.t, secs: 7200.0, weight: 1e9, class, kg: 0.0 }); for k in &mut self.trucks { if k.st == St::Depot { k.until = k.until.min(self.t); } } } }
    pub fn say(&mut self, kind: &'static str, text: String, at: [f32; 2], truck: Option<u32>, site: Option<u32>) { if !self.live { return; } self.events.push_front(Event { t: self.t, kind, text, x: at[0], z: at[1], truck, site }); self.events.truncate(80); }
    pub fn open_at(&self, t: f64) -> bool { let h = hour(t); self.cfg.close - self.cfg.open >= 23.99 || (h >= self.cfg.open && h < self.cfg.close) }
    fn opens(&self, t: f64) -> f64 { if self.open_at(t) { return t; } let d = (t / DAY).floor() * DAY + self.cfg.open * 3600.0; if d >= t { d } else { d + DAY } }

    /// Move the whole city forward to time `t`.
    pub fn run_to(&mut self, t: f64) {
        while self.t < t {
            let h = (self.t / 3600.0).floor() as i64; let stop = ((h + 1) as f64 * 3600.0).min(t);
            if h > self.planned_h { self.planned_h = h; self.on_hour(h); }
            self.events_until(stop); self.t = stop;
        }
    }
    fn events_until(&mut self, stop: f64) { loop { let Some(i) = (0..self.trucks.len()).filter(|i| self.trucks[*i].until <= stop && !self.trucks[*i].real).min_by(|a, b| self.trucks[*a].until.total_cmp(&self.trucks[*b].until)) else { return }; let at = self.trucks[i].until.max(self.t); self.t = at; self.turn(i); } }
    fn on_hour(&mut self, h: i64) {
        let t = self.t; let clock = h.rem_euclid(24) as u8; let day = h.div_euclid(24).rem_euclid(7) as u8;
        // How are the container points doing?
        let mut fresh = vec![]; self.stats.samples += 1;
        for b in self.bins.iter().filter(|b| !b.site.door) { self.stats.points += 1; let kg = b.at(t); self.stats.home_all += b.folk as f64; if kg > b.cap { self.stats.over += 1; self.stats.pile_kg += (kg - b.cap) as f64; self.stats.home_over += b.folk as f64; if self.over_now.insert(b.id) { fresh.push((b.id, kg / b.cap)); } } else { self.over_now.remove(&b.id); } }
        if self.live { fresh.sort_by(|a, b| b.1.total_cmp(&a.1)); for (b, _) in fresh.into_iter().take(3) { let s = &self.bins[b as usize].site; let (n, p) = (self.w.street(s.pos).to_string(), s.xz); self.say("over", n, p, None, Some(b)); }
            if self.cfg.close < 24.0 && clock as f64 == self.cfg.close.floor() || self.cfg.close == 24.0 && self.cfg.open > 0.0 && clock == 0 { self.say("closed", String::new(), self.w.mirash, None, None); }
            if self.cfg.open > 0.0 && clock as f64 == self.cfg.open.floor() { self.say("opened", String::new(), self.w.mirash, None, None); } }
        let s = &self.stats; let over = self.bins.iter().filter(|b| !b.site.door).map(|b| (b.at(t) - b.cap).max(0.0)).sum::<f32>() / 1000.0; self.hours.push_back([t, self.over_now.len() as f64, over as f64, s.tonnes as f64, s.km as f64, s.lifts as f64, s.missed as f64, self.trucks.iter().filter(|k| !matches!(k.st, St::Depot | St::Offline | St::Broken)).count() as f64]); if self.hours.len() > 169 { self.hours.pop_front(); }
        if clock == 0 { self.yesterday = std::mem::take(&mut self.stats); for k in &mut self.trucks { k.m = 0.0; k.litres = 0.0; k.loads = 0; k.lifts = 0; } }
        match self.cfg.policy {
            Policy::Plan => { let w = self.w.clone(); for r in w.runs.iter().filter(|r| r.day == day && r.hour == clock) {
                let mut stops = VecDeque::new(); for g in &r.groups { let mut v = self.by_group[*g as usize].clone(); if let (Some(l), true) = (stops.back(), v.len() > 1) { let l: u32 = *l; let p = self.bins[l as usize].site.xz; if dist(p, self.bins[v[0] as usize].site.xz) > dist(p, self.bins[v[v.len() - 1] as usize].site.xz) { v.reverse(); } } stops.extend(v); }
                if !stops.is_empty() { self.queue.push_back(Job { name: format!("{:02}:00 K-{}", r.hour, if r.round.is_empty() { "?" } else { &r.round }), stops, due: t, secs: 0.0, weight: 0.0, class: 0, kg: 0.0 }); } } }
            Policy::Smart => if matches!(clock, 6 | 14 | 21) { self.plan_shift(); } }
        if (6..20).contains(&clock) { self.plan_special(); }
        // Rounds nobody had a truck for within eight hours are lost.
        let mut lost = 0; self.queue.retain(|j| { let keep = t - j.due < SHIFT; if !keep { lost += j.stops.len() as u32; } keep }); self.stats.missed += lost;
        for k in &mut self.trucks { if k.st == St::Depot && !k.real { k.until = k.until.min(t); } }
    }
    /// Underground containers and skips: as soon as one is going to be full, the truck that can handle it gets the job.
    fn plan_special(&mut self) {
        let t = self.t; let held: HashSet<u32> = self.trucks.iter().flat_map(|k| k.stops.iter().copied()).chain(self.queue.iter().filter(|j| j.class > 0).flat_map(|j| j.stops.iter().copied())).collect();
        for (bin, truck) in [(BinKind::Underground, TruckKind::Crane), (BinKind::Skip, TruckKind::Skip)] {
            if !self.trucks.iter().any(|k| k.kind == truck && !k.real) { continue; } let most = self.cfg.cap_kg * truck.share() * 0.95;
            let mut left: Vec<(u32, [f32; 2], f32)> = self.bins.iter().filter(|b| b.site.kind == bin && !held.contains(&b.id) && b.guess(t + 6.0 * 3600.0) > b.cap * 0.65).map(|b| (b.id, b.site.xz, b.guess(t + 3600.0))).collect();
            while let Some(first) = left.pop() { let (mut stops, mut kg, mut at) = (VecDeque::from([first.0]), first.2, first.1);
                while truck == TruckKind::Crane { let Some(i) = (0..left.len()).filter(|i| kg + left[*i].2 < most).min_by(|a, b| dist(left[*a].1, at).total_cmp(&dist(left[*b].1, at))) else { break }; let n = left.swap_remove(i); stops.push_back(n.0); kg += n.2; at = n.1; }
                let secs = 3600.0 + 480.0 * stops.len() as f32; self.queue.push_back(Job { name: format!("{:02}:00 {}", hour(t) as u32, if truck == TruckKind::Crane { "C" } else { "S" }), stops, due: t, secs, weight: kg, class: truck.class(), kg }); } }
    }
    /// What should be picked up this shift, and in which rounds.
    pub fn plan_shift(&mut self) {
        let (t, now) = (self.t, hour(self.t)); let morning = (5.0..13.0).contains(&now); let next = if morning { 8.0 } else if now < 20.0 { 7.0 } else { 9.0 } * 3600.0;
        let day = (t / DAY).floor() as i64; let held: HashSet<u32> = self.trucks.iter().filter(|k| !k.real).flat_map(|k| k.stops.iter().copied()).collect();
        let (mut who, mut kg, mut work, mut skip) = (vec![u32::MAX], vec![0.0f32], vec![0.0f32], vec![0.0f32]);
        for b in &self.bins { if held.contains(&b.id) || b.site.kind.special() { continue; }
            if b.site.door { let due = self.door_days[b.id as usize] >> day.rem_euclid(7) & 1 == 1 && morning; let waited = t - b.emptied > 7.3 * DAY; if (due || waited) && b.guess(t) > 3.0 { who.push(b.id); kg.push(b.guess(t + 7200.0)); work.push(b.work()); skip.push(2600.0 + b.guess(t) * 6.0); } }
            else { let then = b.guess(t + next + 5.0 * 3600.0) / b.cap; if then > 0.72 { who.push(b.id); kg.push(b.guess(t + 9000.0).min(self.cfg.cap_kg * 0.9)); work.push(b.work()); skip.push(700.0 + (then - 0.72) * 9000.0 + b.rate * 1.5); } } }
        let n = who.len(); self.queue.retain(|j| j.class > 0); if n < 2 { return; }
        let pos: Vec<Pos> = who.iter().map(|i| if *i == u32::MAX { self.w.landfill } else { self.bins[*i as usize].site.pos }).collect(); let mut m = vec![0.0f32; n * n]; let w = &self.w;
        m.par_chunks_mut(n).enumerate().for_each(|(i, r)| WORK.with_borrow_mut(|k| w.row(k, pos[i], &pos, r)));
        let j = jam(t + 3.0 * 3600.0); for x in &mut m { *x *= j; }
        let (rounds, _) = solve(&Task { n, t: &m, kg: &kg, work: &work, skip: &skip, cap: self.cfg.cap_kg * 0.96, longest: 6.5 * 3600.0, fixed: 1500.0 }, self.budget, t as u64 | 1);
        let mut jobs: Vec<Job> = rounds.iter().map(|r| Job { name: String::new(), stops: r.stops.iter().map(|s| who[*s as usize]).collect(), due: t, secs: r.secs, weight: r.stops.iter().map(|s| skip[*s as usize]).sum::<f32>() / r.secs, class: 0, kg: r.stops.iter().map(|s| kg[*s as usize]).sum() }).collect();
        jobs.sort_by(|a, b| b.weight.total_cmp(&a.weight)); for (i, j) in jobs.iter_mut().enumerate() { j.name = format!("{:02}:00 R-{}", now as u32, i + 1); } self.queue.extend(jobs);
    }
    fn go(&mut self, i: usize, to: Pos, st: St) {
        let (t, w) = (self.t, self.w.clone()); let k = &mut self.trucks[i]; let j = jam(t);
        let d = if self.live { let (d, l) = w.line(k.pos, to); k.line = l; d } else { w.drive(k.pos, to, None) };
        k.pace = j; let secs = (d.secs * j) as f64; let fuel = d.m * 0.00038 + d.up * (12_000.0 + k.kg) * 9.81 / (0.33 * 35.8e6) + secs as f32 / 3600.0 * 1.5;
        k.m += d.m; k.litres += fuel; self.stats.km += d.m / 1000.0; self.stats.litres += fuel; self.stats.crew_h += secs as f32 / 3600.0;
        k.pos = to; k.st = st; k.since = t; k.until = t + secs.max(1.0); k.note();
    }
    fn stay(&mut self, i: usize, st: St, until: f64) { let t = self.t; let k = &mut self.trucks[i]; k.st = st; k.since = t; k.until = until; k.line.clear(); k.note(); }
    /// A truck has finished what it was doing. What next?
    fn turn(&mut self, i: usize) {
        let t = self.t;
        match self.trucks[i].st {
            St::Driving => { if let Some(b) = self.trucks[i].to { let secs = self.bins[b as usize].work() as f64; self.stats.crew_h += secs as f32 / 3600.0; self.stats.litres += secs as f32 / 3600.0 * 3.2; self.trucks[i].litres += secs as f32 / 3600.0 * 3.2; self.stay(i, St::Collecting, t + secs); return; } }
            St::Collecting => { if let Some(b) = self.trucks[i].to.take() { let room = self.room(&self.trucks[i]) - self.trucks[i].kg; let have = self.bins[b as usize].at(t); let take = have.min(room.max(0.0)); self.empty(b, have - take, t); let big = self.bins[b as usize].site.big as u32; let k = &mut self.trucks[i]; k.kg += take; k.lifts += big; k.done += 1; if have - take < 5.0 { k.stops.pop_front(); } self.stats.lifts += big; self.stats.tonnes += take / 1000.0; } }
            St::Landfill => { if !self.open_at(t) { let o = self.opens(t); self.stats.wait_h += ((o - t) / 3600.0) as f32; self.stay(i, St::Waiting, o); return; } return self.tip(i); }
            St::Waiting => return self.tip(i),
            St::Tipping => { let k = &mut self.trucks[i]; k.kg = 0.0; k.loads += 1; self.stats.loads += 1; }
            St::Home => { let over = self.trucks[i].kg > 200.0; self.trucks[i].stops.clear(); self.trucks[i].job.clear(); let until = if over { self.opens(t) } else { f64::INFINITY }; self.stay(i, St::Depot, until.max(t + 600.0)); if !self.queue.is_empty() && !over { self.trucks[i].until = t + 600.0; } return; }
            St::Broken | St::Offline => { self.trucks[i].until = f64::INFINITY; return; }
            St::Depot => {}
        }
        self.decide(i);
    }
    fn empty(&mut self, b: u32, left: f32, t: f64) { let q = &mut self.bins[b as usize]; if t - q.emptied > 0.0 { q.emptied = t; } q.kg = left; q.t = t; self.over_now.remove(&b); }
    fn tip(&mut self, i: usize) { let t = self.t; let b = if self.bays[0] <= self.bays[1] { 0 } else { 1 }; let start = self.bays[b].max(t); let end = start + 540.0; self.bays[b] = end; self.stats.crew_h += ((end - t) / 3600.0) as f32; self.stay(i, St::Tipping, end); }
    fn decide(&mut self, i: usize) {
        let t = self.t; let cap = self.room(&self.trucks[i]); let k = &self.trucks[i];
        if k.st == St::Depot {
            if k.kg > 200.0 { let (until, l) = (self.opens(t), self.w.landfill); if self.open_at(t + 900.0) && self.open_at(t) { self.trucks[i].shift = t; return self.go(i, l, St::Landfill); } self.trucks[i].until = until.max(t + 60.0); return; }
            if !self.take(i, true) { self.trucks[i].until = f64::INFINITY; return; } self.trucks[i].shift = t;
        }
        let tired = t - self.trucks[i].shift > SHIFT;
        if tired && !self.trucks[i].stops.is_empty() { let n = self.trucks[i].stops.len() as u32; self.stats.missed += n; self.trucks[i].stops.clear(); }
        let full = |k: &Truck, s: &Sim| k.kg > cap * 0.96 || k.kind == TruckKind::Skip && k.kg > 1.0 || k.stops.front().is_some_and(|b| k.kg > cap * 0.5 && k.kg + s.bins[*b as usize].at(t) > cap * 1.02);
        if self.trucks[i].stops.is_empty() { let k = &self.trucks[i]; if !tired && (k.kg < cap * 0.35 || self.cfg.policy == Policy::Smart && k.kg < 1.0) && k.st != St::Depot { self.take(i, false); } }
        let k = &self.trucks[i];
        if k.stops.is_empty() || full(k, self) {
            if k.kg > 200.0 { let l = self.w.landfill; let eta = t + (self.w.drive(k.pos, l, None).secs * jam(t)) as f64; if self.open_at(eta) || self.opens(eta) - eta < 1500.0 { return self.go(i, l, St::Landfill); }
                // The landfill is shut: the load spends the night in the truck, and the truck in the yard.
                let n = self.trucks[i].stops.len() as u32; self.stats.missed += n; self.stats.late += 1; self.trucks[i].stops.clear(); let name = self.trucks[i].name.clone(); let id = self.trucks[i].id; let p = self.w.at(self.trucks[i].pos); self.say("stuck", name, [p[0], p[2]], Some(id), None); }
            let d = self.w.depot; return self.go(i, d, St::Home);
        }
        let b = *k.stops.front().unwrap(); self.trucks[i].to = Some(b); let p = self.bins[b as usize].site.pos; self.go(i, p, St::Driving);
    }
    fn take(&mut self, i: usize, fresh: bool) -> bool {
        let t = self.t; let smart = self.cfg.policy == Policy::Smart; let spent = if fresh { 0.0 } else { t - self.trucks[i].shift };
        let (class, room) = (self.trucks[i].kind.class(), self.room(&self.trucks[i])); if class == 3 { return false; }
        if fresh && smart && class == 0 { let out = self.trucks.iter().filter(|k| !k.real && k.kind.class() == 0 && !matches!(k.st, St::Depot | St::Broken | St::Offline)).count(); if out >= self.cfg.crews[shift_of(t)] { return false; } }
        let here = self.w.at(self.trucks[i].pos);
        let pick = self.queue.iter().enumerate().filter(|(_, j)| j.class == class && j.due <= t && (fresh || spent + (j.secs as f64).max(3600.0) < SHIFT * 1.06)).min_by(|a, b| { let key = |j: &Job| if smart && class == 0 { (if j.kg > room * 1.03 { 1e6 } else { 0.0 }) - j.weight * 1000.0 + dist(self.bins[j.stops[0] as usize].site.xz, [here[0], here[2]]) * 0.05 } else { (j.due - t) as f32 }; key(a.1).total_cmp(&key(b.1)) }).map(|x| x.0);
        let Some(q) = pick else { return false }; let j = self.queue.remove(q).unwrap(); let k = &mut self.trucks[i]; k.stops = j.stops; k.job = j.name; k.done = 0; true
    }

    // ---- what people can do from the map ----
    /// Where a truck is right now: x, y, z, heading, km/h.
    pub fn place(&self, k: &Truck) -> [f32; 5] {
        if let (true, Some(f)) = (k.real, k.fix) { return [f.x, f.y, f.z, f.heading, f.kmh]; }
        if k.line.len() < 2 { let p = self.w.at(k.pos); let q = self.w.at(Pos { e: k.pos.e, s: k.pos.s + 2.0 }); let r = self.w.at(Pos { e: k.pos.e, s: k.pos.s - 2.0 }); return [p[0], p[1], p[2], (q[2] - r[2]).atan2(q[0] - r[0]), 0.0]; }
        let s = ((self.t - k.since) as f32 / k.pace.max(0.1)).clamp(0.0, k.line[k.line.len() - 1][3]); let j = k.line.partition_point(|p| p[3] <= s).clamp(1, k.line.len() - 1); let (a, b) = (k.line[j - 1], k.line[j]); let u = ((s - a[3]) / (b[3] - a[3]).max(1e-3)).clamp(0.0, 1.0);
        [a[0] + (b[0] - a[0]) * u, a[1] + (b[1] - a[1]) * u, a[2] + (b[2] - a[2]) * u, (b[2] - a[2]).atan2(b[0] - a[0]), dist([a[0], a[2]], [b[0], b[2]]) / (b[3] - a[3]).max(0.05) / k.pace * 3.6]
    }
    fn halt(&mut self, i: usize) { let p = self.place(&self.trucks[i]); if let Some((q, _)) = self.w.snap([p[0], p[2]], 120.0, true) { self.trucks[i].pos = q; } self.trucks[i].line.clear(); self.trucks[i].to = None; }
    /// After a silent jump in time: work out the line a driving truck is on, so that it can be drawn.
    pub fn draw(&mut self, i: usize) { let k = &self.trucks[i]; if !matches!(k.st, St::Driving | St::Landfill | St::Home) || k.until <= self.t { return; } let start = k.pos; let (_, mut l) = self.w.line(if k.st == St::Home { self.w.landfill } else { self.w.depot }, start); let left = ((k.until - self.t) / k.pace.max(0.1) as f64) as f32; let end = l[l.len() - 1][3]; l.retain(|p| p[3] >= end - left); if l.len() < 2 { return; } let z = l[0][3]; for p in &mut l { p[3] -= z; } let (t, k) = (self.t, &mut self.trucks[i]); k.line = l; k.since = t; }
    /// A driver says a stop is done, or cannot be done.
    pub fn finish(&mut self, id: u32, b: u32, done: bool) { let Some(i) = self.trucks.iter().position(|k| k.id == id) else { return }; let t = self.t; if done { let (kg, big) = (self.bins[b as usize].at(t), self.bins[b as usize].site.big as u32); self.empty(b, 0.0, t); let k = &mut self.trucks[i]; k.kg += kg; k.lifts += big; k.done += 1; self.stats.lifts += big; self.stats.tonnes += kg / 1000.0; } else { self.stats.missed += 1; }
        self.trucks[i].stops.retain(|s| *s != b); if self.trucks[i].to == Some(b) && !self.trucks[i].real { self.halt(i); self.trucks[i].st = St::Collecting; self.trucks[i].until = t; } }
    pub fn break_down(&mut self, id: u32, broken: bool) -> bool {
        let Some(i) = self.trucks.iter().position(|k| k.id == id && !k.real) else { return false };
        if broken && self.trucks[i].st != St::Broken { self.halt(i); let stops = std::mem::take(&mut self.trucks[i].stops); let job = self.trucks[i].job.clone(); self.stay(i, St::Broken, f64::INFINITY); let p = self.place(&self.trucks[i]); let n = self.trucks[i].name.clone(); self.say("broken", n, [p[0], p[2]], Some(id), None); let class = self.trucks[i].kind.class(); self.hand_back(stops, job, class); if self.cfg.policy == Policy::Smart { self.plan_shift(); } }
        else if !broken && self.trucks[i].st == St::Broken { self.trucks[i].shift = self.t; let d = self.w.depot; self.go(i, d, St::Home); }
        true
    }
    /// Which trucks could fit one more stop in, and how many seconds it costs each.
    pub fn who_can(&self, p: Pos, bin: BinKind) -> Vec<(u32, f32, f32)> {
        let mut v: Vec<_> = self.trucks.iter().filter(|k| !k.real && k.kind.suits(bin) && !matches!(k.st, St::Broken | St::Offline) && k.kg < self.room(k) * 0.9 && !(k.st == St::Depot && k.kg > 200.0)).filter_map(|k| { let q = self.place(k); let a = self.w.snap([q[0], q[2]], 150.0, true)?.0; let go = self.w.drive(a, p, None).secs; let next = k.to.map(|b| self.bins[b as usize].site.pos).unwrap_or(if k.st == St::Depot { self.w.depot } else { self.w.landfill }); let extra = go + self.w.drive(p, next, None).secs - self.w.drive(a, next, None).secs; let j = jam(self.t); Some((k.id, go * j + if k.st == St::Depot { 300.0 } else { 0.0 }, extra.max(0.0) * j)) }).collect();
        v.sort_by(|a, b| (a.1 + a.2).total_cmp(&(b.1 + b.2))); v
    }
    pub fn send(&mut self, id: u32, bin: u32) -> bool {
        if bin as usize >= self.bins.len() || !self.trucks.iter().any(|k| k.id == id && !k.real && k.st != St::Broken && k.kind.suits(self.bins[bin as usize].site.kind)) { return false; } for k in &mut self.trucks { if k.to != Some(bin) { k.stops.retain(|s| *s != bin); } }
        let Some(i) = self.trucks.iter().position(|k| k.id == id && !k.real && k.st != St::Broken && k.kind.suits(self.bins[bin as usize].site.kind)) else { return false }; let at_work = matches!(self.trucks[i].st, St::Driving | St::Home | St::Landfill);
        if self.trucks[i].st == St::Depot { self.trucks[i].shift = self.t; self.trucks[i].job = "!".into(); } if at_work { self.halt(i); }
        self.trucks[i].stops.push_front(bin);
        if at_work || self.trucks[i].st == St::Depot { self.trucks[i].to = Some(bin); let p = self.bins[bin as usize].site.pos; self.go(i, p, St::Driving); }
        else if self.trucks[i].st == St::Collecting && self.trucks[i].stops.len() > 1 { self.trucks[i].stops.swap(0, 1); } true
    }
    /// The road still ahead of a truck.
    pub fn ahead(&self, id: u32) -> Option<(Vec<[f32; 3]>, Vec<u32>, f32, f32, Vec<f32>)> {
        let k = self.trucks.iter().find(|k| k.id == id)?; let mut pts: Vec<[f32; 3]> = vec![]; let (mut secs, mut m) = (0.0, 0.0);
        if k.line.len() > 1 { let p = self.place(k); pts.push([p[0], p[1], p[2]]); let s = (self.t - k.since) as f32 / k.pace.max(0.1); pts.extend(k.line.iter().filter(|q| q[3] > s).map(|q| [q[0], q[1], q[2]])); secs += (k.until - self.t) as f32; }
        let mut at = k.pos; let stops: Vec<u32> = k.stops.iter().copied().collect(); let mut eta = Vec::with_capacity(stops.len());
        for b in &stops { let q = self.bins[*b as usize].site.pos; if q != at { let (d, l) = self.w.line(at, q); pts.extend(l.iter().map(|q| [q[0], q[1], q[2]])); secs += d.secs * jam(self.t); m += d.m; } eta.push(secs); secs += self.bins[*b as usize].work(); at = q; }
        Some((pts, stops, secs, m, eta))
    }
    // ---- real trackers ----
    pub fn track(&mut self, id: u32, lat: f64, lon: f64, kmh: Option<f32>, heading: Option<f32>, clock: f64) -> Option<u32> {
        let p = self.w.from_ll(lat, lon); let i = self.trucks.iter().position(|k| k.id == id && k.real)?; let old = self.trucks[i].fix;
        let near = self.w.snap(p, 35.0, true); let q = near.map(|n| self.w.at(n.0)); let y = q.map(|q| q[1]).or(old.map(|o| o.y)).unwrap_or(570.0); let (x, z) = q.map_or((p[0], p[1]), |q| (q[0], q[2]));
        let moved = old.map_or(0.0, |o| dist([o.x, o.z], [x, z])); let gap = old.map_or(1.0, |o| (clock - o.at).max(0.5)); let speed = kmh.unwrap_or(moved / gap as f32 * 3.6);
        let head = heading.map(|h| (h - 90.0).to_radians()).or(old.filter(|_| moved > 3.0).map(|o| (z - o.z).atan2(x - o.x))).or(old.map(|o| o.heading)).unwrap_or(0.0);
        let still = if speed < 3.0 && moved < 15.0 { old.map_or(0.0, |o| o.still + gap) } else { 0.0 }; let was = old.map_or(0.0, |o| o.still);
        let k = &mut self.trucks[i]; if let Some(n) = near { k.pos = n.0; } k.fix = Some(Fix { x, y, z, heading: head, kmh: speed, at: clock, still }); if moved < 2000.0 { k.m += moved; } k.since = self.t;
        k.st = if dist([x, z], self.w.mirash) < 500.0 { if still > 60.0 { St::Tipping } else { St::Landfill } } else if still >= 20.0 { St::Collecting } else { St::Driving };
        if k.st == St::Tipping && k.kg > 0.0 { k.kg = 0.0; k.loads += 1; }
        // Standing next to a container for 20 seconds counts as emptying it.
        if was < 20.0 && still >= 20.0 { let b = self.bins.iter().filter(|b| dist(b.site.xz, [x, z]) < 28.0).min_by(|a, b| dist(a.site.xz, [x, z]).total_cmp(&dist(b.site.xz, [x, z]))).map(|b| b.id); if let Some(b) = b { let kg = self.bins[b as usize].at(self.t); let t = self.t; self.empty(b, 0.0, t); let big = self.bins[b as usize].site.big as u32; let k = &mut self.trucks[i]; k.kg += kg; k.done += 1; k.lifts += big; k.stops.retain(|s| *s != b); let (n, p) = (format!("{} · {}", k.name, self.w.street(self.bins[b as usize].site.pos)), self.bins[b as usize].site.xz); self.say("gps", n, p, Some(id), Some(b)); return Some(b); } }
        None
    }
    pub fn add_real(&mut self, name: String) -> u32 { let id = self.next_id; self.next_id += 1; let mut k = Truck::new(id, name, self.w.depot, self.t); k.real = true; k.st = St::Offline; self.trucks.push(k); id }
}
impl Truck { pub fn new(id: u32, name: String, pos: Pos, t: f64) -> Truck { Truck { id, name, st: St::Depot, since: t, until: t, pos, to: None, job: String::new(), stops: VecDeque::new(), done: 0, kg: 0.0, shift: t, m: 0.0, litres: 0.0, lifts: 0, loads: 0, line: vec![], pace: 1.0, real: false, fix: None, kind: TruckKind::Large, acts: VecDeque::new() } }
    fn note(&mut self) { let old = self.since - DAY; while self.acts.len() > 1 && self.acts[1].0 < old { self.acts.pop_front(); } self.acts.push_back((self.since, self.st, self.to.unwrap_or(u32::MAX))); } }

// ---- what if ----
#[derive(Clone, Serialize)]
pub struct Outcome { pub stats: Stats, pub over: f32, pub pile_t: f32, pub home_over: f32, pub km_day: f32, pub litres_day: f32, pub tonnes_day: f32, pub crew_day: f32, pub co2_day: f32, pub cost_day: f32, pub missed_day: f32, pub made_day: f32, pub left_t: f32 }
/// One settling week, then one measured week.
pub fn try_out(w: &Arc<World>, cfg: &Cfg, sites: Vec<Site>, budget: usize) -> Outcome {
    let mut s = Sim::new(w.clone(), cfg.clone(), sites, 0.0); s.budget = budget; for b in &mut s.bins { b.kg = b.cap * 0.3; } s.run_to(7.0 * DAY);
    let mut a = Stats::default(); let mut add = |x: &Stats| { a.km += x.km; a.litres += x.litres; a.tonnes += x.tonnes; a.lifts += x.lifts; a.loads += x.loads; a.missed += x.missed; a.crew_h += x.crew_h; a.wait_h += x.wait_h; a.samples += x.samples; a.over += x.over; a.points += x.points; a.pile_kg += x.pile_kg; a.late += x.late; a.home_over += x.home_over; a.home_all += x.home_all; };
    s.stats = Stats::default(); for d in 8..=14 { s.run_to(d as f64 * DAY); add(&std::mem::take(&mut s.stats)); }
    let left = s.bins.iter().map(|b| b.at(s.t)).sum::<f32>() / 1000.0; let made = s.bins.iter().map(|b| b.rate).sum::<f32>() / 1000.0;
    Outcome { over: a.over as f32 / a.points.max(1) as f32, pile_t: (a.pile_kg / a.samples.max(1) as f64 / 1000.0) as f32, home_over: (a.home_over / a.home_all.max(1.0)) as f32, km_day: a.km / 7.0, litres_day: a.litres / 7.0, tonnes_day: a.tonnes / 7.0, crew_day: a.crew_h / 7.0, co2_day: a.litres / 7.0 * 2.64, cost_day: a.litres / 7.0 * cfg.diesel + a.crew_h / 7.0 * 3.0 * cfg.wage, missed_day: a.missed as f32 / 7.0, made_day: made, left_t: left, stats: a }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Underground containers and skips are emptied, and only by the truck that can do it.
    #[test]
    fn every_container_gets_its_own_truck() {
        let w = Arc::new(World::load(std::path::Path::new("city/world.bin")).unwrap()); let mut sites = w.sites.clone(); let mut by: Vec<usize> = (0..sites.len()).filter(|i| !sites[*i].door).collect(); by.truncate(16);
        for (n, i) in by.iter().enumerate() { let s = &mut sites[*i]; if n % 2 == 0 { s.kind = BinKind::Underground; s.big = 2; } else { s.kind = BinKind::Skip; s.big = 1; } }
        for policy in [Policy::Plan, Policy::Smart] {
            let mut s = Sim::new(w.clone(), Cfg { policy, ..Cfg::default() }, sites.clone(), 0.0); s.budget = 1500; let mut seen = [0, 0];
            for m in 0..4 * 24 * 6 { s.run_to(m as f64 * 600.0); for k in &s.trucks { assert!(k.kg <= s.room(k) + 1.0, "{} is overloaded", k.name); if k.st == St::Collecting { let b = s.bins[k.to.unwrap() as usize].site.kind; assert!(k.kind.suits(b), "{} at {b:?}", k.name); match b { BinKind::Underground => seen[0] += 1, BinKind::Skip => seen[1] += 1, _ => {} } } } }
            assert!(seen[0] > 0 && seen[1] > 0, "{seen:?}"); assert_eq!(s.trucks.iter().filter(|k| k.kind == TruckKind::Medium).count(), 5); assert!(s.hours.len() > 90 && s.trucks.iter().all(|k| k.acts.len() < 3000));
        }
    }
}
