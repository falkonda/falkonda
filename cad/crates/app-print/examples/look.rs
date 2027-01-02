//! A picture of a printer's file, seen from the side and above: `look FILE.gcode OUT.png [turn] [tilt] [part: 0 to leave it out]`.
//! Support is orange, the part grey; red strands of support have nothing below them.
use app_print::{Corner, back::{read, Strand}};
fn png(w: usize, h: usize, px: &[[u8; 3]]) -> Vec<u8> {
    let crc = |b: &[u8]| !b.iter().fold(!0u32, |mut c, v| { c ^= *v as u32; for _ in 0..8 { c = if c & 1 == 1 { 0xedb88320 ^ (c >> 1) } else { c >> 1 }; } c });
    let mut raw = vec![];
    for r in px.chunks(w) { raw.push(0); raw.extend(r.iter().flatten()); }
    let (mut a, mut b) = (1u32, 0u32);
    for v in &raw { a = (a + *v as u32) % 65521; b = (b + a) % 65521; }
    let mut z = vec![0x78, 1];
    let m = raw.chunks(65535).count();
    for (i, c) in raw.chunks(65535).enumerate() { z.push(u8::from(i + 1 == m)); z.extend((c.len() as u16).to_le_bytes()); z.extend((!(c.len() as u16)).to_le_bytes()); z.extend(c); }
    z.extend((b << 16 | a).to_be_bytes());
    let mut o = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut put = |n: &[u8], d: &[u8]| { o.extend((d.len() as u32).to_be_bytes()); let q = [n, d].concat(); o.extend(&q); o.extend(crc(&q).to_be_bytes()); };
    put(b"IHDR", &[&(w as u32).to_be_bytes()[..], &(h as u32).to_be_bytes(), &[8, 2, 0, 0, 0]].concat());
    put(b"IDAT", &z);
    put(b"IEND", &[]);
    o
}
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let num = |i: usize, d: f64| a.get(i).and_then(|v| v.parse().ok()).unwrap_or(d);
    let r = read(&std::fs::read_to_string(&a[0]).expect("the file"), 5000.0, Corner::Jump(8.0), true);
    let (turn, tilt, part) = (num(2, 30.0).to_radians(), num(3, 20.0).to_radians(), num(4, 1.0) > 0.0);
    let to = |p: [f64; 2], z: f64| { let (x, y) = (p[0] * turn.cos() + p[1] * turn.sin(), -p[0] * turn.sin() + p[1] * turn.cos()); [x, z * tilt.cos() + y * tilt.sin(), y * tilt.cos() - z * tilt.sin()] };
    let is = |s: &Strand| r.kinds[s.kind].contains("Support");
    let l: Vec<&Strand> = r.strands.iter().filter(|s| part || is(s)).collect();
    let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
    for s in &l { for p in [s.a, s.b] { let q = to(p, s.z); for k in 0..2 { lo[k] = lo[k].min(q[k]); hi[k] = hi[k].max(q[k]); } } }
    let w = 1100usize;
    let f = (w as f64 - 20.0) / (hi[0] - lo[0]).max(hi[1] - lo[1]);
    let h = ((hi[1] - lo[1]) * f) as usize + 20;
    let (mut px, mut deep) = (vec![[250u8; 3]; w * h], vec![f64::MAX; w * h]);
    for s in &l {
        let (p, q) = (to(s.a, s.z), to(s.b, s.z));
        let d = [s.b[0] - s.a[0], s.b[1] - s.a[1]];
        let long = d[0].hypot(d[1]).max(1e-9);
        // light from the front left, on the side of the strand
        let side = ((d[0] * (turn - 0.6).cos() + d[1] * (turn - 0.6).sin()) / long).abs();
        let c = if is(s) { [245.0, 150.0, 40.0] } else { [150.0, 165.0, 185.0] };
        let (rx, ry) = (0.22 * f, s.h / 2.0 * f + 0.5);
        let n = (long * f / 1.0).ceil() as usize;
        for i in 0..=n { let t = i as f64 / n.max(1) as f64; let [x, y, z] = [0, 1, 2].map(|k| p[k] + (q[k] - p[k]) * t); let (cx, cy) = ((x - lo[0]) * f + 10.0, h as f64 - 10.0 - (y - lo[1]) * f);
            for v in (cy - ry).max(0.0) as usize..=((cy + ry) as usize).min(h - 1) { for u in (cx - rx).max(0.0) as usize..=((cx + rx) as usize).min(w - 1) { if z < deep[v * w + u] { deep[v * w + u] = z; let e = ((v as f64 - cy) / ry).clamp(-1.0, 1.0); let g = (0.5 + 0.4 * side) * (1.1 - 0.25 * e - 0.15 * e * e); px[v * w + u] = c.map(|c| (c * g).clamp(0.0, 255.0) as u8); } } } }
    }
    std::fs::write(&a[1], png(w, h, &px)).expect("the picture");
}
