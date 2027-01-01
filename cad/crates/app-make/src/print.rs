//! 3D printing: the part is really sliced, and what the slicer finds counts.
use crate::{About, Fix, Grade, Look, Point, Verdict, Way};
use app_print::{Also, Filament, Printer, Settings, Shape, Watch, around, checks, laid, slice};
use app_stage::Mesh;
use ecad_say::{Said, say};
use kern_math::Vec3;
use std::collections::HashMap;

/// The triangles as the slicer takes them: corners in one place are one.
pub fn shape(m: &Mesh) -> (Vec<[f32; 3]>, Vec<[u32; 3]>) {
    let mut at: HashMap<[i64; 3], u32> = HashMap::new();
    let mut points = vec![];
    let id: Vec<u32> = m.v.iter().map(|c| { let p = [c[0], c[1], c[2]]; *at.entry(p.map(|v| (f64::from(v) * 2e4).round() as i64)).or_insert_with(|| { points.push(p); points.len() as u32 - 1 }) }).collect();
    let tri = m.tri.iter().map(|t| t.map(|i| id[i as usize])).filter(|t| t[0] != t[1] && t[1] != t[2] && t[2] != t[0]).collect();
    (points, tri)
}

/// On this printer with this filament, on the side that can be told to be good without trying all. None when it was stopped.
pub fn print(l: &Look, whole: &Mesh, on: &'static Printer, of: &'static Filament, set: &Settings, watch: &Watch) -> Option<Verdict> {
    let (points, tri) = shape(whole);
    let s = Shape { points: &points, tri: &tri };
    // stays within the flat sides, as the page for printing does until all sides were tried
    let turn = app_print::guess(s, set, of.z);
    let place = laid(s, &turn, 0.0, set);
    let mut v = Verdict::new(Way::Print, l);
    // much too large: there is no need to slice it
    let (lo, hi) = around(s, &place);
    let size = [hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]];
    let most = on.plate.iter().map(|v| v * v).sum::<f64>().sqrt();
    if size.iter().any(|s| *s > most) || size.iter().map(|s| s * s).sum::<f64>().sqrt() > 1.5 * most {
        let big = size.iter().copied().fold(0.0, f64::max);
        let other = app_print::roomier(s, &turn, on, set);
        v.points.push(Point::new(Grade::Bad, About::Print, say!("It does not fit: {} long, the plate is {}", crate::mm(big), crate::mm(on.plate[0])), say!("Cut it into pieces that are glued or screwed together.")).fix(other.map(|(id, a)| Fix::Print(app_print::Fix::Printer(id, a)))));
        return Some(v.close(l));
    }
    let p = slice(s, Some(&place), set, watch)?;
    let up = Vec3::new(turn[8], turn[9], turn[10]);
    v.from = vec![up];
    v.facts.push((say!("Printer"), Said::same(on.short)));
    v.facts.push((say!("Filament"), Said::known(of.name)));
    v.facts.push((say!("Time and weight"), Said::join([app_print::hours(p.time), app_print::grams(p.grams())], ", ")));
    v.facts.push((say!("Height on the plate"), Said::measure(crate::mm(hi[2] - lo[2]))));
    // from the plate back to the part: the turn is its own way back when it is read the other way round
    let back = |q: [f64; 3]| { let d = [0, 1, 2].map(|k| q[k] - place[4 * k + 3]); Vec3::new(place[0] * d[0] + place[4] * d[1] + place[8] * d[2], place[1] * d[0] + place[5] * d[1] + place[9] * d[2], place[2] * d[0] + place[6] * d[1] + place[10] * d[2]) };
    for c in checks(&p, on, of, &Also { round: false, roomier: app_print::roomier(s, &turn, on, set) }) {
        let grade = match c.grade { app_print::Grade::Bad => Grade::Bad, app_print::Grade::Warn => Grade::Warn, app_print::Grade::Good => Grade::Good };
        let mut q = Point::new(grade, About::Print, c.say, Said::default());
        q.at = c.at.first().map(|p| back(*p));
        q.fix = c.fix.map(Fix::Print);
        // the face that is closest to the place
        if grade != Grade::Good && let Some(p) = q.at && let Some(t) = (0..l.mid.len()).min_by(|a, b| l.mid[*a].dist(p).total_cmp(&l.mid[*b].dist(p))) && l.mid[t].dist(p) < 0.1 * l.long() { q.faces = vec![l.face(t)]; }
        v.points.push(q);
    }
    Some(v.close(l))
}
