//! Plans truck rounds: every round starts and ends at the landfill, never carries more than a truck can, and the sum
//! of driving time is as small as we can make it. Method: take strings of neighbouring stops out and put them back
//! better (slack induction by string removals, Christiaens and Vanden Berghe 2020), with slowly falling tolerance.
pub struct Task<'a> { pub n: usize, /// seconds, row = from; place 0 is the landfill
    pub t: &'a [f32], pub kg: &'a [f32], pub work: &'a [f32], /// cost in seconds of leaving a stop out today
    pub skip: &'a [f32], pub cap: f32, pub longest: f32, pub fixed: f32 }
#[derive(Clone, Default, Debug)]
pub struct Round { pub stops: Vec<u32>, pub kg: f32, pub secs: f32 }

pub struct Rng(pub u64);
impl Rng { pub fn next(&mut self) -> u64 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; self.0 } pub fn f(&mut self) -> f32 { (self.next() >> 40) as f32 / (1u64 << 24) as f32 } pub fn below(&mut self, n: usize) -> usize { (self.next() % n.max(1) as u64) as usize } }

pub fn solve(k: &Task, iterations: usize, seed: u64) -> (Vec<Round>, Vec<u32>) {
    let n = k.n; if n < 2 { return (vec![], vec![]); }
    let t = |a: u32, b: u32| k.t[a as usize * n + b as usize];
    let mut r = Rng(seed | 1);
    const NEAR: usize = 48;
    let near: Vec<Vec<u32>> = (0..n as u32).map(|i| { let mut v: Vec<u32> = (1..n as u32).filter(|j| *j != i).collect(); let key = |j: &u32| t(i, *j) + t(*j, i); if v.len() > NEAR { v.select_nth_unstable_by(NEAR, |a, b| key(a).total_cmp(&key(b))); v.truncate(NEAR); } v.sort_by(|a, b| key(a).total_cmp(&key(b))); v }).collect();
    let mut rounds: Vec<Round> = vec![]; let (mut of, mut at) = (vec![u32::MAX; n], vec![0u32; n]);
    let mut out: Vec<u32> = (1..n as u32).collect();
    let (hot, cold) = (400.0f32, 1.5f32); let cool = (cold / hot).powf(1.0 / iterations.max(1) as f32); let mut temp = hot;
    let secs = |s: &[u32]| { let mut p = 0; let mut c = 0.0; for &q in s { c += t(p, q) + k.work[q as usize]; p = q; } c + t(p, 0) };
    let mut cost: f32 = out.iter().map(|i| k.skip[*i as usize]).sum(); let mut best = (cost, rounds.clone(), out.clone());
    let mut kept: Vec<(usize, Round)> = vec![];
    for it in 0..iterations + 1 {
        kept.clear(); let count = rounds.len(); let out_before = out.clone(); let cost_before = cost;
        // Take out.
        if it > 0 {
            let seed = 1 + r.below(n - 1) as u32; let mean = (n as f32 / rounds.len().max(1) as f32).max(1.0); let long = mean.min(10.0); let want = ((4.0 * 10.0 / (1.0 + long) - 1.0) * r.f() + 1.0) as usize;
            let mut ruined = 0;
            for &c in std::iter::once(&seed).chain(near[seed as usize].iter()) {
                if ruined >= want { break; } let q = of[c as usize]; if q == u32::MAX || kept.iter().any(|x| x.0 == q as usize) { continue; } let q = q as usize;
                kept.push((q, rounds[q].clone())); ruined += 1;
                let m = rounds[q].stops.len(); let l = ((long.min(m as f32)) * r.f() + 1.0).min(m as f32) as usize; let p = at[c as usize] as usize; let lo = p.saturating_sub(l - 1); let hi = p.min(m - l); let s = lo + r.below(hi - lo + 1);
                for x in rounds[q].stops.drain(s..s + l) { of[x as usize] = u32::MAX; out.push(x); cost += k.skip[x as usize]; }
                let u = &mut rounds[q]; u.kg = u.stops.iter().map(|x| k.kg[*x as usize]).sum(); let was = u.secs; u.secs = if u.stops.is_empty() { 0.0 } else { secs(&u.stops) }; cost += u.secs - was; if u.stops.is_empty() { cost -= k.fixed; }
                for (i, x) in u.stops.iter().enumerate() { at[*x as usize] = i as u32; }
            }
        }
        // Put back.
        match r.below(11) { 0..=3 => for i in (1..out.len()).rev() { let j = r.below(i + 1); out.swap(i, j); }, 4..=7 => out.sort_by(|a, b| k.kg[*b as usize].total_cmp(&k.kg[*a as usize])), 8..=9 => out.sort_by(|a, b| t(0, *b).total_cmp(&t(0, *a))), _ => out.sort_by(|a, b| t(0, *a).total_cmp(&t(0, *b))) }
        let mut left = vec![];
        for c in std::mem::take(&mut out) {
            let (kg, work) = (k.kg[c as usize], k.work[c as usize]); let mut b = (k.skip[c as usize], usize::MAX, 0usize);
            for &v in &near[c as usize] { let q = of[v as usize]; if q == u32::MAX { continue; } let u = &rounds[q as usize]; if u.kg + kg > k.cap { continue; } let p = at[v as usize] as usize;
                for s in [p, p + 1] { if r.f() < 0.01 { continue; } let (x, y) = (if s == 0 { 0 } else { u.stops[s - 1] }, if s == u.stops.len() { 0 } else { u.stops[s] }); let d = t(x, c) + t(c, y) - t(x, y) + work; if d < b.0 && u.secs + d <= k.longest { b = (d, q as usize, s); } } }
            let alone = t(0, c) + t(c, 0) + work; if alone + k.fixed < b.0 && kg <= k.cap { b = (alone + k.fixed, rounds.iter().position(|u| u.stops.is_empty()).unwrap_or(rounds.len()), 0); }
            if b.1 == usize::MAX { left.push(c); continue; }
            if b.1 == rounds.len() { rounds.push(Round::default()); }
            if b.1 < count && !kept.iter().any(|x| x.0 == b.1) { kept.push((b.1, rounds[b.1].clone())); }
            let u = &mut rounds[b.1]; let new = u.stops.is_empty(); u.stops.insert(b.2, c); u.kg += kg; u.secs += if new { b.0 - k.fixed } else { b.0 }; of[c as usize] = b.1 as u32;
            for i in b.2..u.stops.len() { at[u.stops[i] as usize] = i as u32; } cost += b.0 - k.skip[c as usize];
        }
        out = left;
        if it == 0 || cost < cost_before - temp * r.f().max(1e-9).ln() {
            if cost < best.0 - 0.01 { best = (cost, rounds.clone(), out.clone()); }
        } else {
            for q in count..rounds.len() { for x in &rounds[q].stops { of[*x as usize] = u32::MAX; } } rounds.truncate(count);
            for (q, _) in &kept { for x in &rounds[*q].stops { of[*x as usize] = u32::MAX; } }
            for (q, old) in kept.drain(..) { for (i, x) in old.stops.iter().enumerate() { of[*x as usize] = q as u32; at[*x as usize] = i as u32; } rounds[q] = old; }
            out = out_before; cost = cost_before;
        }
        temp *= cool;
    }
    let (_, mut a, b) = best; a.retain(|u| !u.stops.is_empty()); for u in &mut a { u.secs = secs(&u.stops); u.kg = u.stops.iter().map(|x| k.kg[*x as usize]).sum(); } (a, b)
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Best possible plan for a handful of stops, by trying everything.
    fn exact(k: &Task) -> f32 {
        let m = k.n - 1; let full = 1usize << m; let t = |a: usize, b: usize| k.t[a * k.n + b];
        let mut d = vec![f32::INFINITY; full * m]; for i in 0..m { d[(1 << i) * m + i] = t(0, i + 1) + k.work[i + 1]; }
        for s in 1..full { for i in 0..m { let v = d[s * m + i]; if v.is_finite() { for j in 0..m { if s >> j & 1 == 0 { let c = v + t(i + 1, j + 1) + k.work[j + 1]; let o = &mut d[(s | 1 << j) * m + j]; if c < *o { *o = c; } } } } } }
        let tour: Vec<f32> = (0..full).map(|s| { if s == 0 { return 0.0; } let kg: f32 = (0..m).filter(|i| s >> i & 1 == 1).map(|i| k.kg[i + 1]).sum(); if kg > k.cap { return f32::INFINITY; } let c = (0..m).map(|i| d[s * m + i] + t(i + 1, 0)).fold(f32::INFINITY, f32::min); if c > k.longest { f32::INFINITY } else { c + k.fixed } }).collect();
        let mut b = vec![f32::INFINITY; full]; b[0] = 0.0;
        for s in 1..full { let low = s & s.wrapping_neg(); let i = low.trailing_zeros() as usize; b[s] = b[s ^ low] + k.skip[i + 1]; let mut q = s; while q > 0 { if q & low != 0 { b[s] = b[s].min(b[s ^ q] + tour[q]); } q = (q - 1) & s; } }
        b[full - 1]
    }
    #[test]
    fn small_plans_are_optimal() {
        let (mut hit, mut worst) = (0, 0.0f32);
        for seed in 1..=60u64 {
            let mut r = Rng(seed * 7919); let n = 11; let p: Vec<[f32; 2]> = (0..n).map(|_| [r.f() * 3000.0, r.f() * 3000.0]).collect();
            // Uneven both ways, like one-way streets.
            let t: Vec<f32> = (0..n * n).map(|i| { let (a, b) = (p[i / n], p[i % n]); if i / n == i % n { 0.0 } else { (a[0] - b[0]).hypot(a[1] - b[1]) * (1.0 + 0.3 * r.f()) } }).collect();
            let kg: Vec<f32> = (0..n).map(|_| 1000.0 + 2500.0 * r.f()).collect(); let work = vec![60.0; n]; let skip: Vec<f32> = (0..n).map(|_| 1500.0 + 9000.0 * r.f()).collect();
            let k = Task { n, t: &t, kg: &kg, work: &work, skip: &skip, cap: 8000.0, longest: 20000.0, fixed: 600.0 };
            let (a, left) = solve(&k, 20000, seed); let mut seen = vec![0; n];
            let mut c: f32 = left.iter().map(|i| { seen[*i as usize] += 1; skip[*i as usize] }).sum(); for u in &a { assert!(u.kg <= 8000.0 && u.secs <= 20000.0); c += u.secs + 600.0; for s in &u.stops { seen[*s as usize] += 1; } }
            assert!(seen[1..].iter().all(|s| *s == 1)); let e = exact(&k); assert!(c > e - 1.0, "better than possible: {c} {e}"); worst = worst.max(c / e - 1.0); if c < e * 1.0001 { hit += 1; }
        }
        println!("{hit} of 60 optimal, worst {:.2}% above", worst * 100.0); assert!(hit >= 55 && worst < 0.02);
    }
}
