//! Real trackers. Two ways in: the OsmAnd web format, which the free Traccar Client app on any phone speaks, and
//! Teltonika's Codec 8 and 8 Extended over TCP, which most fleet trackers in the region speak.
pub struct Point { pub lat: f64, pub lon: f64, pub kmh: f32, pub heading: f32, pub at: f64 }

fn crc(b: &[u8]) -> u16 { b.iter().fold(0u16, |mut c, x| { c ^= *x as u16; for _ in 0..8 { c = if c & 1 == 1 { c >> 1 ^ 0xA001 } else { c >> 1 }; } c }) }
/// One data packet: preamble, length, records, checksum. Gives the points and the count the tracker wants to hear back.
pub fn teltonika(p: &[u8]) -> Result<(Vec<Point>, u32), &'static str> {
    let u32_at = |i: usize| p.get(i..i + 4).map(|b| u32::from_be_bytes(b.try_into().unwrap())).ok_or("too short");
    if u32_at(0)? != 0 { return Err("no preamble"); } let n = u32_at(4)? as usize; let d = p.get(8..8 + n).ok_or("too short")?; if u32_at(8 + n)? != crc(d) as u32 { return Err("checksum"); }
    let wide = match d.first() { Some(8) => false, Some(0x8E) => true, _ => return Err("unknown codec") }; let count = *d.get(1).ok_or("empty")? as u32; let (mut i, mut out) = (2, vec![]);
    for _ in 0..count {
        let r = d.get(i..i + 24).ok_or("cut off")?; let s = |k: usize| i32::from_be_bytes(r[k..k + 4].try_into().unwrap()) as f64 / 1e7; let h = |k: usize| u16::from_be_bytes([r[k], r[k + 1]]) as f32;
        let (lon, lat, sats) = (s(9), s(13), r[21]); if sats > 0 && (lat != 0.0 || lon != 0.0) { out.push(Point { lat, lon, kmh: h(21 + 1), heading: h(19), at: u64::from_be_bytes(r[..8].try_into().unwrap()) as f64 / 1000.0 }); }
        i += 24; let w = if wide { 2 } else { 1 }; let num = |i: usize| -> Result<usize, &'static str> { let b = d.get(i..i + w).ok_or("cut off")?; Ok(b.iter().fold(0, |a, x| a << 8 | *x as usize)) };
        i += 2 * w; for size in [1, 2, 4, 8] { i += w + num(i)? * (w + size); }
        if wide { let k = num(i)?; i += 2; for _ in 0..k { i += 4 + num(i + 2)?; } }
    }
    if d.get(i).copied() != Some(count as u8) { return Err("count"); } Ok((out, count))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn hex(s: &str) -> Vec<u8> { (0..s.len() / 2).map(|i| u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).unwrap()).collect() }
    #[test] fn reads_the_makers_own_example() { let (_, n) = teltonika(&hex("000000000000003608010000016B40D8EA30010000000000000000000000000000000105021503010101425E0F01F10000601A014E0000000000000000010000C7CF")).unwrap(); assert_eq!(n, 1); }
    /// Builds a packet the way a tracker would.
    pub fn packet(lat: f64, lon: f64, kmh: u16, wide: bool) -> Vec<u8> {
        let mut d = vec![if wide { 0x8E } else { 8 }, 1]; d.extend(1_798_800_000_000u64.to_be_bytes()); d.push(0); d.extend(((lon * 1e7) as i32).to_be_bytes()); d.extend(((lat * 1e7) as i32).to_be_bytes()); d.extend(600u16.to_be_bytes()); d.extend(90u16.to_be_bytes()); d.push(9); d.extend(kmh.to_be_bytes());
        if wide { d.extend([0, 0, 0, 1, 0, 1, 0, 239, 1, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 0, 3, 7, 7, 7]); } else { d.extend([0, 1, 1, 239, 1, 0, 0, 0]); } d.push(1);
        let mut p = vec![0, 0, 0, 0]; p.extend((d.len() as u32).to_be_bytes()); let c = crc(&d) as u32; p.extend(d); p.extend(c.to_be_bytes()); p
    }
    #[test] fn place_and_speed_survive() { for wide in [false, true] { let (v, n) = teltonika(&packet(42.6629, 21.1655, 27, wide)).unwrap(); assert_eq!((n, v.len()), (1, 1)); let q = &v[0]; assert!((q.lat - 42.6629).abs() < 1e-6 && (q.lon - 21.1655).abs() < 1e-6 && q.kmh == 27.0 && q.heading == 90.0); } }
    #[test] fn broken_packets_are_refused() { let mut p = packet(42.6, 21.1, 5, false); for cut in 0..p.len() { assert!(teltonika(&p[..cut]).is_err()); } p[20] ^= 1; assert!(teltonika(&p).is_err()); }
}
