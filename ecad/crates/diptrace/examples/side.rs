use ecad_diptrace::binary::{board, bytes::Bytes};
use std::collections::BTreeMap;
fn main() {
    let mut seen: BTreeMap<(String, String), [usize; 2]> = BTreeMap::new();
    for f in std::env::args().skip(1) {
        let data = std::fs::read(&f).unwrap();
        let mut b = Bytes { data: &data, at: 1 + data[0] as usize, wide: true };
        let Some(d) = board::read(&mut b) else { println!("{f} FAIL"); continue };
        let last = d.layers.len() as i64 - 1;
        let mut side: BTreeMap<i64, [usize; 2]> = BTreeMap::new();
        for n in &d.nets { for (t, p) in &n.traces { if p.len() < 2 { continue }
            for e in 0..2 { if t.int(6 + e) != 0 { continue }
                let l = if e == 0 { p[1].int(2) } else { p[p.len() - 1].int(2) };
                let Some(c) = d.parts.get(t.int(3 * e) as usize) else { continue };
                if c.pads.get(t.int(3 * e + 1) as usize).is_some_and(|p| p.row.flag(12)) && (l == 0 || l == last) { side.entry(t.int(3 * e)).or_default()[usize::from(l == last)] += 1; }
        } } }
        for (c, s) in side { if s[0] > 0 && s[1] > 0 { continue } let c = &d.parts[c as usize]; let k = usize::from(s[1] > 0);
            let mut add = |n: String, v: String| seen.entry((n, v)).or_default()[k] += 1;
            for (n, r) in [("row", &c.row), ("source", &c.source), ("place", &c.place), ("pad", &c.pads[1].row), ("padend", &c.pads[1].end)] { for (i, v) in r.0.iter().enumerate() { if !matches!(v, ecad_diptrace::binary::bytes::Value::Text(_)) { add(format!("{n}[{i:2}]"), format!("{v:?}")); } } }
        }
    }
    for ((n, v), s) in &seen { if s[0] + s[1] > 6 { println!("{n} {v} top {} bottom {}", s[0], s[1]); } }
}
