use ecad_diptrace::binary::{board, bytes::Bytes};
use std::collections::BTreeMap;
fn main() {
    let mut hits: BTreeMap<String, usize> = BTreeMap::new();
    for f in std::env::args().skip(1) {
        let data = std::fs::read(&f).unwrap();
        let mut b = Bytes { data: &data, at: 1 + data[0] as usize, wide: true };
        let Some(d) = board::read(&mut b) else { println!("{f} FAIL"); continue };
        // position of object: by index or id

        for n in &d.nets { for (t, p) in &n.traces { if p.len() < 2 { continue }
            for e in 0..2 {
                if t.int(6 + e) != 0 { *hits.entry(format!("kind {}", t.int(6+e))).or_default() += 1; continue }
                let o = t.int(3 * e); let s = t.int(3 * e + 1);
                let q = if e == 0 { &p[0] } else { &p[p.len() - 1] };
                let lay = if e == 0 { p[1].int(3) } else { q.int(3) }; let lay0 = if e == 0 { p[1].int(2) } else { q.int(2) };
                for by in ["index"] {
                    let c = if by == "index" { d.parts.get(o as usize) } else { d.parts.iter().find(|c| c.row.int(8) == o) };
                    let Some(c) = c else { continue };
                    let Some(pad) = c.pads.get(s as usize) else { *hits.entry(format!("{by} nopad")).or_default() += 1; continue };
                    let (x, y) = (pad.row.int(3), pad.row.int(4));
                    for flip in [false, true] { let x = if flip { -x } else { x };
                    for k in 0..4 {
                        let (a, bb) = match k { 0 => (x, y), 1 => (-y, x), 2 => (-x, -y), _ => (y, -x) };
                        let (dx, dy) = (q.int(0) - c.place.int(4) - a, q.int(1) - c.place.int(5) - bb);
                        if dx.abs() + dy.abs() < 60 && (x.abs() != y.abs()) {
                            let ang = if x == 0 || y == 0 { continue } else { "" };
                            *hits.entry(format!("{by} orient {} -> k{k} flip{flip}{ang} smd{} b{} o1 {} | {} {}", c.row.int(5), pad.row.flag(12), c.row.flag(18), "", if pad.row.flag(12) { {let _=(lay,lay0); String::new()} } else { String::new() }, "")).or_default() += 1;
                        }
                    } }
                }
            } } }
    } let mut h: Vec<_> = hits.into_iter().filter(|h| h.1 > 3).collect(); h.sort_by_key(|h| std::cmp::Reverse(h.1)); for (k, v) in h.iter().take(24) { println!("{v:5} {k}"); }
    }
