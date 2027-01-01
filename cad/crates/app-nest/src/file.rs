//! Files for the machine, one for each sheet: DXF and SVG in millimetres, with every line in the order it is cut.
use crate::cut::{Job, Kind};
use crate::nest::{Ask, Nest};
use app_paper::{Bent, lines_dxf};
use kern_math::Vec2;
use std::fmt::Write;

/// Who does the rest.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum For { /** A cutting service or the program of a machine: the true outlines, it adds the rest itself. */ #[default] Shop, /** A machine that follows the lines as they are: with the width of the cut, ways in and bridges. */ Machine }

const LAYERS: [(&str, u32, &str); 4] = [("ENGRAVE", 3, "#00a000"), ("INNER", 5, "#0000ff"), ("OUTER", 1, "#ff0000"), ("TRIM", 6, "#ff00ff")];
fn on(k: Kind) -> usize { match k { Kind::Mark => 0, Kind::Inner => 1, Kind::Outer => 2, Kind::Trim => 3 } }

/// All lines of a sheet in their order, seen from its lower left corner.
pub fn lines(n: &Nest, a: &Ask, sheet: usize, j: &Job, whom: For) -> Vec<Bent> {
    let s = &n.sheets[sheet];
    let mut out: Vec<Bent> = vec![];
    match whom {
        For::Machine => for c in &j.cuts { for r in &c.runs { out.push(Bent { on: on(c.kind), at: r.whole().0, closed: false }); } },
        For::Shop => {
            // the same order, but what is cut stands there as it was drawn; holes that are too narrow as well, for they may not be for others
            for q in &s.spots { for w in &a.parts[q.part].marks { out.push(Bent { on: 0, at: w.put(&q.at).0, closed: false }); } }
            for q in s.spots.iter().filter(|q| q.inside.is_some()).chain(s.spots.iter().filter(|q| q.inside.is_none())) {
                let p = &a.parts[q.part];
                for h in &p.holes { out.push(Bent { on: 1, at: h.put(&q.at).0, closed: true }); }
                out.push(Bent { on: 2, at: p.outer.put(&q.at).0, closed: true });
            }
        }
    }
    out.retain(|l| l.at.len() > 1);
    out
}
pub fn dxf(n: &Nest, a: &Ask, sheet: usize, j: &Job, whom: For) -> String { lines_dxf(&LAYERS.map(|l| (l.0, l.1)), &lines(n, a, sheet, j, whom)) }

/// Up is up here too. Colours as laser programs tell their steps by: green is engraved, blue cut first, red cut last.
pub fn svg(n: &Nest, a: &Ask, sheet: usize, j: &Job, whom: For) -> String {
    let k = &a.stock[n.sheets[sheet].stock];
    let num = |v: f64| { let s = format!("{v:.4}"); let s = s.trim_end_matches('0').trim_end_matches('.'); if s == "-0" { "0".to_string() } else { s.to_string() } };
    let p = |v: Vec2| format!("{} {}", num(v.x), num(k.h - v.y));
    let mut s = format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}mm\" height=\"{h}mm\" viewBox=\"0 0 {w} {h}\">\n", w = num(k.w), h = num(k.h));
    let l = lines(n, a, sheet, j, whom);
    // neighbours in the order that are of one sort stand in one group, so that the order stays
    for g in l.chunk_by(|a, b| a.on == b.on) {
        let q = LAYERS[g[0].on];
        let _ = writeln!(s, "<g class=\"{}\" fill=\"none\" stroke=\"{}\" stroke-width=\"0.1\">", q.0.to_lowercase(), q.2);
        for l in g {
            let mut d = format!("M{}", p(l.at[0].0));
            let n = if l.closed { l.at.len() } else { l.at.len() - 1 };
            for i in 0..n {
                let ((a, k), b) = (l.at[i], l.at[(i + 1) % l.at.len()].0);
                if k == 0.0 { let _ = write!(d, "L{}", p(b)); } else { let r = a.dist(b) * (1.0 + k * k) / (4.0 * k.abs()); let _ = write!(d, "A{r} {r} 0 {} {} {}", u8::from(k.abs() > 1.0), u8::from(k < 0.0), p(b), r = num(r)); }
            }
            if l.closed { d.push('Z'); }
            let _ = writeln!(s, "<path d=\"{d}\"/>");
        }
        s.push_str("</g>\n");
    }
    s.push_str("</svg>\n");
    s
}
