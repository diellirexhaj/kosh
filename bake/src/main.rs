//! bake <patenta folder> <plan.json> <out folder>
//! Turns PATENTA's 1:1 Prishtina and KRM Pastrimi's published plan into one file that the server and the map both read.
use patenta_core::{city::*, ground::Ground};
use serde_json::{json, Map, Value};
use std::{collections::{BTreeMap, HashMap}, fs, path::Path};

const STEP: usize = 4; // ground cells per map cell: 4 m * 4 = 16 m

#[derive(Default)]
struct Out { head: Map<String, Value>, body: Vec<u8> }
impl Out {
    fn put(&mut self, name: &str, kind: &str, n: usize, b: &[u8]) { while self.body.len() % 4 != 0 { self.body.push(0); } self.head.insert(name.into(), json!([kind, self.body.len(), n])); self.body.extend(b); }
    fn f32(&mut self, n: &str, v: &[f32]) { let b: Vec<u8> = v.iter().flat_map(|x| x.to_le_bytes()).collect(); self.put(n, "f32", v.len(), &b); }
    fn u32(&mut self, n: &str, v: &[u32]) { let b: Vec<u8> = v.iter().flat_map(|x| x.to_le_bytes()).collect(); self.put(n, "u32", v.len(), &b); }
    fn u8(&mut self, n: &str, v: &[u8]) { self.put(n, "u8", v.len(), v); }
}

/// Lower case, no accents, no "Rruga", so that two spellings of one street meet.
fn plain(s: &str) -> String {
    let s: String = s.to_lowercase().chars().filter_map(|c| match c { 'ë' | 'é' | 'è' => Some('e'), 'ç' | 'ć' | 'č' => Some('c'), 'š' => Some('s'), 'ž' => Some('z'), 'ö' => Some('o'), 'ü' => Some('u'), 'â' | 'à' => Some('a'), c if c.is_ascii_alphanumeric() => Some(c), ' ' | '-' | '/' => Some(' '), _ => None }).collect();
    let mut w: Vec<&str> = s.split_whitespace().collect();
    if w.len() > 1 && (w[0] == "rruga" || w[0] == "rr") && w[1].len() > 1 { w.remove(0); }
    w.join(" ")
}
fn alike(a: &str, b: &str) -> f32 {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for i in 0..a.len() { let mut last = row[0]; row[0] = i + 1; for j in 0..b.len() { let d = last + (a[i] != b[j]) as usize; last = row[j + 1]; row[j + 1] = d.min(last + 1).min(row[j] + 1); } }
    1.0 - row[b.len()] as f32 / a.len().max(b.len()).max(1) as f32
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (src, plan, out) = (Path::new(&a[1]), &a[2], Path::new(&a[3]));
    let c = City::from_bytes(&fs::read(src.join("game/city/city.bin")).unwrap()).unwrap();
    let g = &c.ground;
    let (nx, nz) = (g.nx / STEP + 1, g.nz / STEP + 1);
    let low = Ground { x0: g.x0, z0: g.z0, cell: g.cell * STEP as f32, nx, nz, h: (0..nx * nz).map(|k| g.at((k % nx * STEP) as i32, (k / nx * STEP) as i32)).collect() };
    let [lat0, lon0] = c.origin;
    let to = |lat: f64, lon: f64| [((lon - lon0) * lat0.to_radians().cos() * 111_320.0) as f32, (-(lat - lat0) * 110_574.0 * 1.0067) as f32];
    let mut o = Out::default();
    o.f32("ground", &low.h);

    // Streets.
    let (mut pts, mut at, mut ends, mut info, mut wide, mut climb) = (vec![], vec![0u32], vec![], vec![], vec![], vec![]);
    for e in &c.edges {
        let mut acc = 0.0; let total = e.len(); let m = (total / 9.0).ceil().max(1.0) as usize;
        let (mut i, mut seg) = (0, dist(e.pts[0], e.pts[1])); let mut up = [0.0f32; 2]; let mut last = None;
        for k in 0..=m {
            let s = total * k as f32 / m as f32;
            while s > acc + seg + 1e-3 && i + 2 < e.pts.len() { acc += seg; i += 1; seg = dist(e.pts[i], e.pts[i + 1]); }
            let t = ((s - acc) / seg.max(1e-3)).clamp(0.0, 1.0);
            let p = [0, 1].map(|q| e.pts[i][q] + (e.pts[i + 1][q] - e.pts[i][q]) * t);
            let h = if e.h.len() == e.pts.len() { e.h[i] + (e.h[i + 1] - e.h[i]) * t } else { g.flat(p[0], p[1]) };
            if let Some(l) = last { let d: f32 = h - l; if d > 0.0 { up[0] += d } else { up[1] -= d } } last = Some(h);
            pts.extend([p[0], if e.bridge || e.tunnel { h } else { h.max(low.flat(p[0], p[1])) + 0.12 }, p[1]]);
        }
        at.push((pts.len() / 3) as u32); ends.extend([e.a, e.b]); wide.push(e.width); climb.extend(up);
        let flag = e.bridge as u8 | (e.tunnel as u8) << 1 | (e.roundabout as u8) << 2 | (e.parking_aisle as u8) << 3 | (!e.paved as u8) << 4 | (e.link as u8) << 5 | (e.passage as u8) << 6;
        info.extend([e.class as u8, e.lanes_f, e.lanes_b, e.speed, flag]);
    }
    o.f32("node", &c.nodes.iter().flat_map(|n| n.p).collect::<Vec<_>>());
    o.f32("road_pts", &pts); o.u32("road_at", &at); o.u32("road_ends", &ends); o.u8("road_info", &info); o.f32("road_wide", &wide); o.f32("road_climb", &climb);
    o.u32("road_name", &c.edges.iter().map(|e| e.name).collect::<Vec<_>>());
    o.u32("ban", &c.bans.iter().flat_map(|b| [b.from, b.node, b.to, b.only as u32]).collect::<Vec<_>>());

    // Buildings. People are spread over floor area: an estimate, the census is only known for the whole city.
    let (mut ring, mut rat, mut form, mut kinds, mut cols, mut folk) = (vec![], vec![0u32], vec![], vec![], vec![], vec![]);
    for b in &c.buildings {
        let mut r = b.ring.clone(); if r.len() > 1 && dist(r[0], r[r.len() - 1]) < 0.01 { r.pop(); }
        let area: f32 = (0..r.len()).map(|i| { let (p, q) = (r[i], r[(i + 1) % r.len()]); p[0] * q[1] - q[0] * p[1] }).sum::<f32>() / 2.0;
        if area < 0.0 { r.reverse(); }
        let hs: Vec<f32> = r.iter().map(|p| low.flat(p[0], p[1])).collect();
        let (lo, mid) = (hs.iter().cloned().fold(f32::MAX, f32::min), hs.iter().sum::<f32>() / hs.len() as f32);
        ring.extend(r.iter().flatten()); rat.push((ring.len() / 2) as u32); form.extend([lo - 0.6, mid + b.height]);
        let look = c.looks.get(b.look as usize).cloned().unwrap_or_default();
        kinds.extend([b.kind as u8, b.roof.kind, b.floors, b.bespoke as u8 | (look.sure >> 1) << 1]);
        let roof = b.roof.colour.unwrap_or(if matches!(b.kind, Kind::House) { [176, 92, 66] } else { [168, 164, 158] });
        cols.extend([look.wall, roof].concat());
        let floor = area.abs() * b.floors.max(1) as f32;
        folk.push(match b.kind { Kind::Apartment => floor / 42.0, Kind::House => (floor / 48.0).min(9.0), _ => 0.0 });
    }
    println!("people before scaling {:.0}", folk.iter().sum::<f32>());
    o.f32("ring", &ring); o.u32("ring_at", &rat); o.f32("form", &form); o.u8("kind", &kinds); o.u8("tint", &cols); o.f32("folk", &folk);
    o.f32("shop", &c.places.iter().filter(|p| matches!(p.kind.as_str(), "restaurant" | "cafe" | "fast_food" | "bar" | "supermarket" | "marketplace" | "hotel" | "bakery" | "hospital" | "mall" | "school" | "greengrocer" | "pub")).flat_map(|p| [p.p[0], p.p[1], match p.kind.as_str() { "restaurant" | "fast_food" => 28.0, "supermarket" | "hotel" => 60.0, "marketplace" => 300.0, "hospital" | "mall" => 220.0, "school" => 45.0, _ => 14.0 }]).collect::<Vec<_>>());

    // What covers the ground, as a picture: red = green space, green = water, blue = built up or paved.
    let areas: Value = serde_json::from_slice(&fs::read(src.join("mapdata/raw/areas.json")).unwrap()).unwrap();
    const N: usize = 4096; let span = [(nx - 1) as f32 * low.cell, (nz - 1) as f32 * low.cell];
    let mut pic = vec![0u8; N * N * 4]; let mut parks: Vec<(Vec<[f32; 2]>, bool)> = vec![];
    let mut list: Vec<(f32, [u8; 3], Vec<Vec<[f32; 2]>>)> = vec![];
    for e in areas["elements"].as_array().unwrap() {
        let t = |k: &str| e["tags"][k].as_str().unwrap_or("");
        let col = match (t("landuse"), t("leisure"), t("natural"), t("amenity")) {
            (_, _, "water", _) | (_, "swimming_pool", ..) => [0, 255, 0],
            ("forest", ..) | (_, _, "wood", _) | (_, "nature_reserve", ..) => [255, 0, 0],
            ("grass" | "cemetery" | "meadow" | "orchard" | "village_green" | "allotments" | "recreation_ground", ..) | (_, "park" | "garden" | "golf_course", ..) | (_, _, "grassland" | "scrub", _) => [205, 0, 0],
            (_, "pitch" | "track" | "stadium" | "playground" | "sports_centre", ..) => [150, 0, 40],
            ("farmland", ..) => [96, 0, 0], ("residential", ..) => [0, 0, 70], ("commercial" | "retail", ..) => [0, 0, 130], ("industrial" | "construction" | "brownfield" | "military" | "landfill", ..) => [0, 0, 180], (.., "parking" | "marketplace") => [0, 0, 220], _ => continue };
        let line = |v: &Value| v.as_array().map(|v| v.iter().filter_map(|p| Some(to(p["lat"].as_f64()?, p["lon"].as_f64()?))).collect::<Vec<_>>()).unwrap_or_default();
        let rings: Vec<_> = if e["type"] == "way" { vec![line(&e["geometry"])] } else { e["members"].as_array().unwrap().iter().filter(|m| m["role"] == "outer").map(|m| line(&m["geometry"])).collect() };
        for r in rings { if r.len() < 4 || dist(r[0], r[r.len() - 1]) > 1.0 { continue; } let s: f32 = r.windows(2).map(|w| w[0][0] * w[1][1] - w[1][0] * w[0][1]).sum::<f32>().abs() / 2.0; if col[0] > 200 { parks.push((r.clone(), col[0] == 255)); } list.push((s, col, vec![r])); }
    }
    list.sort_by(|a, b| b.0.total_cmp(&a.0));
    for (_, col, rings) in &list { for r in rings {
        let q: Vec<[f32; 2]> = r.iter().map(|p| [(p[0] - low.x0) / span[0] * N as f32, (p[1] - low.z0) / span[1] * N as f32]).collect();
        let (y0, y1) = q.iter().fold((f32::MAX, f32::MIN), |m, p| (m.0.min(p[1]), m.1.max(p[1])));
        for y in y0.max(0.0) as usize..=(y1.max(0.0) as usize).min(N - 1) {
            let cy = y as f32 + 0.5; let mut xs: Vec<f32> = q.windows(2).filter(|w| (w[0][1] <= cy) != (w[1][1] <= cy)).map(|w| w[0][0] + (cy - w[0][1]) / (w[1][1] - w[0][1]) * (w[1][0] - w[0][0])).collect(); xs.sort_by(f32::total_cmp);
            for s in xs.chunks_exact(2) { for x in s[0].round().max(0.0) as usize..(s[1].round().max(0.0) as usize).min(N) { let k = (y * N + x) * 4; pic[k..k + 3].copy_from_slice(col); pic[k + 3] = 255; } }
        }
    } }
    fs::write(out.join("land.rgba"), &pic).unwrap();
    // Mapped trees, and woods and parks filled with scattered ones.
    let mut tree: Vec<f32> = c.trees.iter().flat_map(|p| [p[0], low.flat(p[0], p[1]), p[1]]).collect(); let real = tree.len() / 3;
    let mut seed = 7u64; let mut rnd = || { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; (seed % 10_000) as f32 / 10_000.0 };
    for (r, wood) in &parks {
        let (x0, x1, z0, z1) = r.iter().fold((f32::MAX, f32::MIN, f32::MAX, f32::MIN), |m, p| (m.0.min(p[0]), m.1.max(p[0]), m.2.min(p[1]), m.3.max(p[1])));
        let gap = if *wood { 13.0 } else { 24.0 }; let mut z = z0; while z < z1 { let mut x = x0; while x < x1 {
            let p = [x + rnd() * gap, z + rnd() * gap];
            if r.windows(2).filter(|w| (w[0][1] <= p[1]) != (w[1][1] <= p[1]) && p[0] < w[0][0] + (p[1] - w[0][1]) / (w[1][1] - w[0][1]) * (w[1][0] - w[0][0])).count() % 2 == 1 && p[0] > low.x0 && p[1] > low.z0 && p[0] < low.x0 + span[0] && p[1] < low.z0 + span[1] { tree.extend([p[0], low.flat(p[0], p[1]), p[1]]); } x += gap; } z += gap; }
    }
    println!("{} trees, {} mapped", tree.len() / 3, real);
    o.f32("tree", &tree);

    // The published plan: find each street, then put its containers along it.
    let plan: Value = serde_json::from_slice(&fs::read(plan).unwrap()).unwrap();
    let mut street: BTreeMap<String, Vec<u32>> = BTreeMap::new();
    for (i, e) in c.edges.iter().enumerate() { let n = plain(&c.names[e.name as usize]); if !n.is_empty() && !e.tunnel { street.entry(n).or_default().push(i as u32); } }
    // Places the plan names instead of a street. Coordinates: OpenStreetMap buildings of that name, or the city's own list.
    let named = |w: &str| c.buildings.iter().find(|b| plain(&c.names[b.name as usize]).contains(w)).map(|b| b.ring[0]).or_else(|| c.places.iter().find(|p| plain(&c.names[p.name as usize]).contains(w)).map(|p| p.p));
    let spots: Vec<(&str, Option<[f32; 2]>)> = vec![("qkuk", Some(to(42.6445, 21.1625))), ("konvikt", Some(to(42.6462, 21.1665))), ("te komuna", named("komuna e prishtines").or(Some(to(42.6627, 21.1636)))), ("komuna e re", Some(to(42.6535, 21.1745))), ("stacioni i autobus", Some(to(42.6499, 21.1467))), ("lakrisht", Some(to(42.658636, 21.151458))), ("katedralja", Some(to(42.6564, 21.1594))), ("rojal mall", named("royal mall").or(Some(to(42.6505, 21.1785)))), ("1 tetori", named("1 tetori")), ("posta e madhe", named("posta")), ("filozofik", named("filozofik")), ("biologji", named("biologji")), ("arteve", named("arteve")), ("bujqes", named("bujq")), ("presidentja", Some(to(42.6528, 21.1772))), ("sami frasheri", named("sami frasheri")), ("flamurtarit", named("flamurtari")), ("dardani", Some(to(42.650040, 21.151373))), ("rezidenca gjermane", named("rezidenca gjermane"))];
    for (n, p) in &spots { if p.is_none() { println!("  place not found: {n}"); } }
    let mut nearest_street: HashMap<String, Option<String>> = HashMap::new();
    let mut find = |base: &str| -> Option<String> { nearest_street.entry(base.to_string()).or_insert_with(|| {
        if street.contains_key(base) { return Some(base.into()); }
        let best = street.keys().map(|k| (alike(k, base), k)).max_by(|a, b| a.0.total_cmp(&b.0))?; if best.0 >= 0.78 && base.len() > 4 { return Some(best.1.clone()); }
        street.keys().filter(|k| k.len() >= 6 && base.contains(k.as_str())).max_by_key(|k| k.len()).cloned() }).clone() };
    struct Group { label: String, road: String, spot: Option<[f32; 2]>, big: Vec<u32>, small: u32, door: bool }
    let mut groups: Vec<Group> = vec![]; let mut runs = vec![]; let (mut ok, mut lost, mut missing) = (0u64, 0u64, BTreeMap::new());
    for r in plan["runs"].as_array().unwrap() {
        let mut stops = vec![];
        for s in r["stops"].as_array().unwrap() {
            let label = s["street"].as_str().unwrap(); let cut = label.find('(').unwrap_or(label.len());
            let (base, hint) = (plain(&label[..cut]), plain(&label[cut..]).replace("te ", ""));
            let big: Vec<u32> = s["big"].as_array().unwrap().iter().map(|v| v.as_u64().unwrap() as u32).collect(); let lifts: u32 = big.iter().sum();
            let whole = plain(label); let spot = spots.iter().find(|q| whole.contains(q.0)).and_then(|q| q.1);
            let road = find(&base).unwrap_or_default();
            if road.is_empty() && spot.is_none() { lost += lifts as u64; *missing.entry(base).or_insert(0) += lifts; continue; }
            ok += lifts as u64;
            let door = s["door"].as_bool().unwrap() || big.is_empty();
            let key = if road.is_empty() { base.clone() } else { road.clone() };
            let k = groups.iter().position(|q| q.road == key && q.door == door && (door || alike(&q.label, &hint) > 0.7 || q.label == hint)).unwrap_or_else(|| { groups.push(Group { label: hint.clone(), road: key.clone(), spot, big: vec![], small: 0, door }); groups.len() - 1 });
            let q = &mut groups[k]; if big.len() > q.big.len() || (big.len() == q.big.len() && lifts > q.big.iter().sum()) { q.big = big; } q.small = q.small.max(s["small"].as_u64().unwrap() as u32);
            if stops.last() != Some(&k) { stops.push(k); }
        }
        runs.push(json!({"day": r["day"], "hour": r["hour"], "round": r["round"], "truck": r["truck"], "groups": stops}));
    }
    let mut miss: Vec<_> = missing.into_iter().filter(|m| m.1 > 0).collect(); miss.sort_by_key(|m| -(m.1 as i64));
    println!("plan: {} groups, {:.1}% of container lifts placed; missing {:?}", groups.len(), ok as f64 / (ok + lost) as f64 * 100.0, &miss[..miss.len().min(12)]);
    // A place on the street network: edge and metres along it.
    let near = |p: [f32; 2]| -> (u32, f32) { let mut b = (0, 0.0, f32::MAX); for (i, e) in c.edges.iter().enumerate() { if e.tunnel || e.bridge || e.class >= Class::Trunk || e.parking_aisle { continue; } let (d, s, ..) = { let (a, s, _, _) = (project(&e.pts, p).0, project(&e.pts, p).1, 0, 0); (a, s) }; if d < b.2 { b = (i as u32, s, d); } } (b.0, b.1) };
    let along = |e: &Edge, s: f32| { let mut r = s; for w in e.pts.windows(2) { let d = dist(w[0], w[1]); if r <= d { let t = r / d.max(1e-3); return [w[0][0] + (w[1][0] - w[0][0]) * t, w[0][1] + (w[1][1] - w[0][1]) * t]; } r -= d; } *e.pts.last().unwrap() };
    let mut sites = vec![]; let mut used: HashMap<String, f32> = HashMap::new();
    for (gi, q) in groups.iter().enumerate() {
        let edges = street.get(&q.road).cloned().unwrap_or_default(); let total: f32 = edges.iter().map(|e| c.edges[*e as usize].len()).sum();
        let mut put = |p: (u32, f32), big: u32, small: u32, door: bool| { let w = along(&c.edges[p.0 as usize], p.1); sites.push(json!([gi, p.0, (p.1 * 10.0).round() / 10.0, big, small, door as u8, (w[0] * 10.0).round() / 10.0, (w[1] * 10.0).round() / 10.0])); };
        let locate = |mut s: f32| { for e in &edges { let l = c.edges[*e as usize].len(); if s <= l { return (*e, s); } s -= l; } (edges[0], 0.0) };
        if q.door && total > 0.0 {
            let m = (total / 55.0).ceil().min(60.0) as usize;
            for i in 0..m { put(locate(total * (i as f32 + 0.5) / m as f32), 0, 1, true); }
        }
        let parts: Vec<u32> = q.big.iter().cloned().filter(|n| *n > 0).collect();
        // Spread the points over the street; later groups on the same street start in the gaps.
        let shift = { let u = used.entry(q.road.clone()).or_insert(0.5); let v = *u; *u = (*u + 0.382) % 1.0; v };
        for (i, n) in parts.iter().enumerate() {
            let p = match q.spot { Some(s) => near([s[0] + (i as f32 * 2.4).cos() * 45.0 * (i > 0) as u8 as f32, s[1] + (i as f32 * 2.4).sin() * 45.0 * (i > 0) as u8 as f32]), None => locate(total * ((i as f32 + shift) / parts.len() as f32)) };
            put(p, *n, 0, false);
        }
        if q.small > 0 && !q.door && total > 0.0 { put(locate(total * 0.5), 0, q.small, false); }
    }
    println!("{} sites, {} container points with {} containers", sites.len(), sites.iter().filter(|s| s[3].as_u64() > Some(0)).count(), sites.iter().map(|s| s[3].as_u64().unwrap()).sum::<u64>());
    // Where a building is on the street network, for walking.
    let mut grid: HashMap<(i32, i32), Vec<u32>> = HashMap::new();
    for (i, e) in c.edges.iter().enumerate() { if e.tunnel || e.class >= Class::Trunk { continue; } let mut s = 0.0; let l = e.len(); while s <= l { let p = along(e, s); let k = ((p[0] / 60.0).floor() as i32, (p[1] / 60.0).floor() as i32); let v = grid.entry(k).or_default(); if v.last() != Some(&(i as u32)) { v.push(i as u32); } s += 20.0; } }
    let (mut door_e, mut door_s) = (vec![], vec![]);
    for b in &c.buildings {
        let n = b.ring.len() as f32; let m = b.ring.iter().fold([0.0, 0.0], |m, p| [m[0] + p[0] / n, m[1] + p[1] / n]); let k = ((m[0] / 60.0).floor() as i32, (m[1] / 60.0).floor() as i32); let mut best = (u32::MAX, 0.0, f32::MAX);
        for r in 1..6 { for dx in -r..=r { for dz in -r..=r { for e in grid.get(&(k.0 + dx, k.1 + dz)).into_iter().flatten() { let q = project(&c.edges[*e as usize].pts, m); if q.0 < best.2 { best = (*e, q.1, q.0); } } } } if best.2 < r as f32 * 50.0 { break; } }
        door_e.push(best.0); door_s.extend([best.1, best.2.min(900.0)]);
    }
    o.u32("home_edge", &door_e); o.f32("home_at", &door_s);

    let spot = |n: &str, la, lo| { let p = to(la, lo); json!([n, p[0].round(), p[1].round()]) };
    let quarters = json!([spot("Qendra", 42.6625, 21.1625), spot("Ulpiana", 42.6492, 21.1600), spot("Dardania", 42.6515, 21.1520), spot("Bregu i Diellit", 42.6535, 21.1740), spot("Lakrishtë", 42.6590, 21.1505), spot("Arbëria", 42.6680, 21.1495), spot("Velania", 42.6615, 21.1800), spot("Sofalia", 42.6654, 21.1850), spot("Kolovica", 42.6828, 21.1750), spot("Mati 1", 42.6395, 21.1755), spot("Kalabria", 42.6375, 21.1545), spot("Pejton", 42.6575, 21.1570), spot("Tophane", 42.6695, 21.1625), spot("Kodra e Trimave", 42.6790, 21.1650), spot("Veternik", 42.6275, 21.1500), spot("Hajvalia", 42.6255, 21.1880), spot("Fushë Kosova", 42.6400, 21.1130)]);
    let bulky = json!([spot("Dardania", 42.650040, 21.151373), spot("Bregu i Diellit", 42.652974, 21.174619), spot("Sofalia", 42.665391, 21.185025), spot("Kolovica", 42.682759, 21.174995), spot("Lakrishtë", 42.658636, 21.151458)]);
    let mirash = to(42.66390519, 21.06681019);
    let head = json!({"format": 1, "origin": c.origin, "x0": low.x0, "z0": low.z0, "cell": low.cell, "nx": nx, "nz": nz, "names": c.names, "quarters": quarters, "bulky": bulky, "mirash": mirash,
        "groups": groups.iter().map(|q| json!([street.get(&q.road).map(|e| c.names[c.edges[e[0] as usize].name as usize].clone()).unwrap_or(q.road.clone()), q.label, q.door as u8])).collect::<Vec<_>>(), "runs": runs, "sites": sites, "plan_lifts_placed": ok as f64 / (ok + lost) as f64,
        "credit": "© OpenStreetMap contributors (ODbL) · Terrain Tiles · Copernicus Urban Atlas · PATENTA · KRM Pastrimi, Plani operativ 2021", "sections": o.head});
    let h = serde_json::to_vec(&head).unwrap(); let mut f = (h.len() as u32).to_le_bytes().to_vec(); f.extend(&h); while f.len() % 4 != 0 { f.push(b' '); }
    f.extend(&o.body); fs::write(out.join("world.bin"), &f).unwrap(); println!("world.bin {} KB", f.len() / 1024);
}
