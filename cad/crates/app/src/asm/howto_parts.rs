//! What a hand has to know about screws, nuts and washers: that they hold other parts, which way they go in, and which tool turns them. Our own
//! standard parts say it. Those out of other programs are known by their shape, because their names are often only an order number.
use app_build::block::Body;
use app_doc::norms::{Make, Norm};
use app_doc::tables::{SCREWS, Screw};
use app_stage::touch::Under;
use kern_math::Vec3;
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Held { pub fix: bool, pub tool: Option<String>, /** It goes on a screw. */ pub nut: bool, /** Where its head looks. */ pub out: Option<Vec3>, /** The line it goes along: a point of it, and its way. */ pub line: Option<(Vec3, Vec3)>, /** Radius of its thread, and how deep that goes into the other part. */ pub bite: Option<(f64, f64)> }

fn hex(s: f64) -> Option<String> { (s > 0.0).then(|| format!("Hex key {} mm", app_doc::sums::number(s))) }
fn spanner(s: f64) -> Option<String> { (s > 0.0).then(|| format!("Spanner {} mm", app_doc::sums::number(s))) }
/// How deep the flanks of a thread are in the other part, if that has a plain hole.
fn flanks(q: &Screw) -> Option<(f64, f64)> { Some((q.d / 2.0, 0.68 * q.pitch)) }

/// A standard part of the program stands with its head towards Z.
pub fn of_norm(n: &Norm) -> Held {
    let Some(m) = n.make() else { return Held::default() };
    let line = Some((Vec3::ZERO, Vec3::Z));
    let screw = |q: &Screw, tool| Held { fix: true, tool, out: Some(Vec3::Z), line, bite: flanks(q), nut: false };
    let nut = |q: &Screw, tool| Held { out: None, nut: true, ..screw(q, tool) };
    match m {
        Make::Cap { q, .. } => screw(q, hex(q.key)),
        Make::Button { q, s, .. } | Make::Sunk { q, s, .. } | Make::Set { q, s, .. } => screw(q, hex(s)),
        Make::Hex { q, s, .. } => screw(q, spanner(s)),
        Make::Rod { q } => Held { nut: false, ..nut(q, None) },
        Make::Nut { q, s, .. } | Make::Lock { q, s, .. } | Make::Square { q, s, .. } => nut(q, spanner(s)),
        Make::Spacer { q, s } => Held { fix: false, nut: false, ..nut(q, spanner(s)) },
        Make::Insert { q, .. } => Held { nut: false, ..nut(q, Some("Soldering iron".into())) },
        Make::Washer { .. } => Held { fix: true, line, ..Held::default() },
        // the pliers open it, and it springs over the edge of its groove
        Make::Ring { inner, g, b, .. } => Held { fix: true, tool: Some(if inner { "Pliers for rings in a bore" } else { "Pliers for rings on a shaft" }.into()), line, bite: Some((g / 2.0, b + g * 0.06 + 0.2)), ..Held::default() },
        Make::Pin { .. } => Held { fix: true, tool: Some("Hammer".into()), line, ..Held::default() },
        Make::Key { .. } => Held { fix: true, ..Held::default() },
        Make::Ball { .. } | Make::Linear { .. } => Held { line, ..Held::default() },
        _ => Held::default(),
    }
}

/// The size of a thread in a name: `M3` in "ISO 4762 M3x8".
fn thread_in(n: &str) -> Option<&'static Screw> {
    let b = n.as_bytes();
    (0..b.len()).filter(|i| (b[*i] == b'M' || b[*i] == b'm') && (*i == 0 || !b[*i - 1].is_ascii_alphanumeric())).find_map(|i| { let s: String = n[i + 1..].chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect(); let d: f64 = s.trim_end_matches('.').parse().ok()?; SCREWS.iter().find(|q| (q.d - d).abs() < 1e-6) })
}
#[derive(Clone, Copy, Debug, PartialEq)]
enum Says { Screw, Nut, Washer, Ring, Pin, Nothing }
/// What a name says it is.
fn named(n: &str) -> Says {
    let l = n.to_lowercase();
    let has = |w: &[&str]| w.iter().any(|w| l.contains(w));
    // a word of its own: "nut" is not in "minute"
    let word = |w: &[&str]| l.split(|c: char| !c.is_alphabetic()).any(|q| w.contains(&q));
    // the thing a screw drives is no screw
    if word(&["nut", "nuts", "mutter", "locknut", "hexnut"]) && !word(&["lead", "ball", "housing", "holder", "bracket", "trap", "mount", "block"]) || has(&["iso 4032", "iso4032", "din 934", "din934", "din 985", "din985", "iso 7040"]) { return Says::Nut; }
    if word(&["washer", "washers", "scheibe", "unterlegscheibe"]) || has(&["iso 7089", "iso7089", "din 125", "din125", "iso 7090"]) { return Says::Washer; }
    if has(&["circlip", "retaining ring", "snap ring", "rring", "e-ring", "din 471", "din471", "din 472", "din472"]) { return Says::Ring; }
    if word(&["screw", "screws", "bolt", "bolts", "schraube", "shcs", "bhcs", "fhcs", "setscrew", "capscrew"]) && !word(&["lead", "ball", "driver", "plate", "holder", "bracket", "mount", "block"]) || has(&["iso 4762", "iso4762", "din 912", "din912", "iso 7380", "iso7380", "iso 10642", "iso10642", "din 7991", "din7991", "iso 4014", "iso 4017", "iso4017", "din 933", "din933", "din 931"]) { return Says::Screw; }
    if word(&["dowel"]) || has(&["iso 2338", "iso 8734", "din 6325"]) { return Says::Pin; }
    Says::Nothing
}

/// What there is to see of a round thing.
struct Shape { o: Vec3, d: Vec3, /** From where to where it reaches along its line. */ lo: f64, hi: f64, /** Round faces about the line: radius, whether hollow, from and to. */ round: Vec<(f64, bool, f64, f64)>, /** A hexagon: across its flats, whether it is a hollow for a key, from and to. */ six: Option<(f64, bool, f64, f64)>, /** Share of the surface that is neither round about the line nor flat across or along it. */ odd: f64, far: Vec<(f64, f64)> }
impl Shape {
    fn of(bodies: &[Body]) -> Option<Self> {
        struct Face { area: f64, under: Under, hollow: bool, n: Vec3, p: Vec<Vec3> }
        let mut faces: Vec<Face> = vec![];
        for b in bodies {
            let m = &b.skin.mesh;
            if m.tri.len() > 60_000 { return None; }
            let mut own: BTreeMap<usize, Face> = BTreeMap::new();
            for t in &m.tri {
                let f = m.v[t[0] as usize][6].to_bits() as usize;
                let Some((under, hollow)) = b.skin.under.get(f) else { continue };
                let [p, q, r] = t.map(|i| b.place.point(m.at(i)));
                let n = (q - p).cross(r - p);
                let e = own.entry(f).or_insert_with(|| Face { area: 0.0, under: match *under { Under::Cylinder { o, axis, r } => Under::Cylinder { o: b.place.point(o), axis: b.place.direction(axis), r }, Under::Cone { tip, axis, half } => Under::Cone { tip: b.place.point(tip), axis: b.place.direction(axis), half }, Under::Ring { o, axis, major, minor } => Under::Ring { o: b.place.point(o), axis: b.place.direction(axis), major, minor }, u => u }, hollow: *hollow, n: Vec3::ZERO, p: vec![] });
                e.area += n.norm() / 2.0;
                e.n += n;
                e.p.extend([p, q, r]);
            }
            faces.extend(own.into_values());
        }
        let same = |o: Vec3, d: Vec3, p: Vec3, q: Vec3| { let v = p - o; d.cross(q).norm() < 2e-3 && (v - d * v.dot(d)).norm() < 0.03 };
        let line = |u: &Under| match *u { Under::Cylinder { o, axis, .. } | Under::Cone { tip: o, axis, .. } | Under::Ring { o, axis, .. } => Some((o, axis)), _ => None };
        let mut lines: Vec<(f64, Vec3, Vec3)> = vec![];
        for f in &faces { if let Some((o, d)) = line(&f.under) { match lines.iter_mut().find(|l| same(l.1, l.2, o, d)) { Some(l) => l.0 += f.area, None => lines.push((f.area, o, d)) } } }
        let (_, o, d) = lines.into_iter().max_by(|a, b| a.0.total_cmp(&b.0))?;
        let along = |f: &Face| f.p.iter().map(|p| (*p - o).dot(d)).fold((f64::INFINITY, f64::NEG_INFINITY), |r, h| (r.0.min(h), r.1.max(h)));
        let (mut round, mut sides, mut odd, mut all) = (vec![], vec![], 0.0, 0.0);
        for f in &faces {
            all += f.area;
            let (a, b) = along(f);
            match f.under {
                Under::Cylinder { o: p, axis, r } if same(o, d, p, axis) => round.push((r, f.hollow, a, b)),
                Under::Flat => { let Some(n) = f.n.normalized() else { continue }; if n.dot(d).abs() < 5e-3 { sides.push((n, (f.p[0] - o).dot(n), a, b)); } else if n.dot(d).abs() < 0.995 { odd += f.area; } }
                ref u if line(u).is_some_and(|l| same(o, d, l.0, l.1)) => {}
                _ => odd += f.area,
            }
        }
        // six flats, as far from the line and a sixth of a turn apart
        let six = sides.iter().find_map(|s| {
            let l: Vec<_> = sides.iter().filter(|q| (q.1 - s.1).abs() < 0.02 * s.1.abs() + 0.01 && { let c = q.0.dot(s.0).clamp(-1.0, 1.0).acos().to_degrees() / 60.0; (c - c.round()).abs() < 0.02 }).collect();
            let turns: std::collections::BTreeSet<i32> = l.iter().map(|q| (d.dot(s.0.cross(q.0)).atan2(s.0.dot(q.0)).to_degrees() / 60.0).round().rem_euclid(6.0) as i32).collect();
            (turns.len() == 6 && s.1.abs() > 0.3).then(|| (2.0 * s.1.abs(), s.1 < 0.0, l.iter().map(|q| q.2).fold(f64::INFINITY, f64::min), l.iter().map(|q| q.3).fold(f64::NEG_INFINITY, f64::max)))
        });
        let far: Vec<(f64, f64)> = faces.iter().flat_map(|f| &f.p).map(|p| { let v = *p - o; let h = v.dot(d); (h, (v - d * h).norm()) }).collect();
        let (lo, hi) = far.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |r, p| (r.0.min(p.0), r.1.max(p.0)));
        Some(Self { o, d, lo, hi, round, six, odd: odd / all.max(1e-12), far })
    }
    fn wide(&self, from: f64, to: f64) -> f64 { self.far.iter().filter(|p| (from - 1e-6..=to + 1e-6).contains(&p.0)).map(|p| p.1).fold(0.0, f64::max) }
    /// Which end is the wider one: 1 or -1 along the line, 0 if they are alike.
    fn head(&self) -> f64 { let part = (self.hi - self.lo) * 0.12; let (a, b) = (self.wide(self.lo, self.lo + part), self.wide(self.hi - part, self.hi)); if (a - b).abs() < 0.08 * a.max(b) { 0.0 } else if b > a { 1.0 } else { -1.0 } }
    fn high(&self) -> f64 { self.hi - self.lo }
    /// The thread that something so thick may have.
    fn thread(d: f64) -> Option<&'static Screw> { SCREWS.iter().find(|q| (q.d - 1.35 * q.pitch..=q.d * 1.025).contains(&d)) }
    fn shank(&self) -> Option<(f64, f64)> { self.round.iter().filter(|r| !r.1).map(|r| (r.3 - r.2, r.0)).fold(BTreeMap::<i64, f64>::new(), |mut m, (l, r)| { *m.entry((r * 1e3) as i64).or_insert(0.0) += l; m }).into_iter().max_by(|a, b| a.1.total_cmp(&b.1)).map(|(r, l)| (r as f64 / 1e3, l)) }
}
/// What something out of another program is, by its shape first and its name second.
pub fn of_shape(name: &str, bodies: &[Body]) -> Held {
    let says = named(name);
    // no face of it is known to be round: only its name is left
    let Some(s) = Shape::of(bodies) else { return Held { fix: says != Says::Nothing, nut: says == Says::Nut, ..Held::default() } };
    let line = Some((s.o, s.d));
    let hollow = s.round.iter().filter(|r| r.1).map(|r| r.0).fold(f64::INFINITY, f64::min);
    let (long, plain) = (s.high(), s.odd < 0.2);
    let six = |x: f64| (x * 20.0).round() / 20.0;
    // a nut: a hexagon with a hole for a thread through it
    let nut = s.six.filter(|q| !q.1).and_then(|q| Shape::thread(2.0 * hollow).filter(|t| plain && long < 1.6 * t.d && q.0 < 2.3 * t.d).map(|t| (t, q.0)));
    if says == Says::Nut || (says == Says::Nothing && nut.is_some()) { let q = nut.map(|n| n.0).or_else(|| thread_in(name)); return Held { fix: true, nut: true, tool: s.six.filter(|q| !q.1).and_then(|q| spanner(six(q.0))).or_else(|| q.and_then(|q| spanner(q.nut.0))), line, bite: q.and_then(flanks), ..Held::default() }; }
    let shank = s.shank();
    let screw = shank.and_then(|(r, l)| { let t = Shape::thread(2.0 * r)?; let key = s.six?; (plain && hollow > r && l > 0.4 * t.d && s.wide(s.lo, s.hi) < 1.4 * t.d && key.0 < 2.2 * t.d).then_some(t) });
    if says == Says::Screw || (says == Says::Nothing && screw.is_some()) {
        let q = screw.or_else(|| thread_in(name)).or_else(|| Shape::thread(2.0 * shank?.0));
        // the head is where it is wide. One without a head shows its key
        let up = match (s.head(), s.six) { (h, _) if h != 0.0 => h, (_, Some(k)) => if k.3 > s.hi - 1e-3 { 1.0 } else if k.2 < s.lo + 1e-3 { -1.0 } else { 0.0 }, _ => 0.0 };
        let l = name.to_lowercase();
        let tool = match s.six { Some((a, true, ..)) => hex(six(a)), Some((a, false, ..)) => spanner(six(a)), None => q.and_then(|q| if ["4762", "912", "socket", "shcs", "cap"].iter().any(|w| l.contains(w)) { hex(q.key) } else { None }) };
        return Held { fix: true, tool, out: (up != 0.0).then(|| s.d * up), line, bite: q.and_then(flanks), nut: false };
    }
    // a washer: a thin ring that a screw fits through
    let ring = plain && s.six.is_none() && hollow.is_finite() && { let w = s.wide(s.lo, s.hi); long < 0.42 * hollow * 2.0 && w < 3.2 * hollow && w > 1.35 * hollow && SCREWS.iter().any(|q| (q.d * 1.01..=q.d * 1.16 + 0.1).contains(&(2.0 * hollow))) && s.round.len() <= 6 };
    match says {
        Says::Washer => Held { fix: true, line, ..Held::default() },
        Says::Ring => Held { fix: true, tool: Some("Pliers for rings".into()), line, bite: Some((hollow.min(s.wide(s.lo, s.hi)), 0.25 * hollow.min(40.0) + 0.3)), ..Held::default() },
        Says::Pin => Held { fix: true, tool: Some("Hammer".into()), line, ..Held::default() },
        _ if ring => Held { fix: true, line, ..Held::default() },
        _ => Held::default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names_out_of_other_programs() {
        for (n, s) in [("ISO 4762 M3x8", Says::Screw), ("M4 bolt v2", Says::Screw), ("M6 Nut", Says::Nut), ("m8 nut", Says::Nut), ("Washer 5", Says::Washer), ("Minute wheel", Says::Nothing), ("Lead screw nut block", Says::Nothing), ("Ball screw", Says::Nothing), ("DIN 471 - 10", Says::Ring), ("Screwdriver", Says::Nothing), ("Bolt holder", Says::Nothing)] { assert_eq!(named(n), s, "{n}"); }
        assert_eq!(thread_in("ISO 4762 M2.5x8").map(|q| q.name), Some("M2.5"));
        assert_eq!(thread_in("DIN912-M12").map(|q| q.name), Some("M12"));
        assert_eq!(thread_in("BM3 7").map(|q| q.name), None);
    }
}
