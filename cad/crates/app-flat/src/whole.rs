//! From triangles to a finished pattern in one go, and what the program knows about stuffs.
use ecad_say::{Said, say};
use crate::cut::Cut;
use crate::lay::{Laid, Stuff, Thread, lay};
use crate::pattern::{Sewing, Sewn, sew};
use crate::propose::{Proposal, Wish, load, propose};
use crate::relax::Law;
use crate::skin::{Input, Is, Skin};
use kern_math::Vec3;

/// A stuff as it is bought. The numbers are where one begins: a trial piece of one's own roll knows better.
#[derive(Clone, Debug)]
pub struct Kind {
    pub id: &'static str, pub name: Said, pub law: Law,
    /// So much it stretches or shrinks without folds, a hundredth each. Of woven stuff along its threads.
    pub give: f64, /** So far threads that cross lean before it folds, degrees. */ pub lean: f64,
    /// mm
    pub thick: f64, pub allow: f64, pub hem: f64,
    /// It has a direction that matters.
    pub thread: bool, pub say: Said,
}
const WOVEN: Law = Law { even: false, along: 1.0, across: 1.0, slant: 0.05 };
pub static KINDS: [Kind; 10] = [
    Kind { id: "leather", name: say!("Leather"), law: Law::EVEN, give: 5.0, lean: 0.0, thick: 1.2, allow: 8.0, hem: 15.0, thread: false, say: say!("Real leather for seats, bags and covers. It is pulled over small curves and stays so.") },
    Kind { id: "vinyl", name: say!("Artificial leather"), law: Law::EVEN, give: 8.0, lean: 0.0, thick: 1.0, allow: 10.0, hem: 20.0, thread: false, say: say!("Vinyl or polyurethane on a knitted back. It stretches more than real leather.") },
    Kind { id: "woven", name: say!("Woven fabric"), law: WOVEN, give: 2.0, lean: 15.0, thick: 0.6, allow: 12.0, hem: 25.0, thread: true, say: say!("Canvas, upholstery fabric, cotton. Its threads hardly stretch, but they lean when it is pulled slanted.") },
    Kind { id: "knit", name: say!("Stretch fabric"), law: Law::EVEN, give: 20.0, lean: 0.0, thick: 0.8, allow: 8.0, hem: 20.0, thread: true, say: say!("Knitted fabric with elastic threads, neoprene.") },
    Kind { id: "felt", name: say!("Felt"), law: Law::EVEN, give: 6.0, lean: 0.0, thick: 3.0, allow: 0.0, hem: 0.0, thread: false, say: say!("Thick felt is often sewn edge to edge, without an allowance.") },
    Kind { id: "veneer", name: say!("Veneer"), law: Law { even: false, along: 1.0, across: 0.08, slant: 0.06 }, give: 0.5, lean: 0.6, thick: 0.6, allow: 0.0, hem: 10.0, thread: true, say: say!("Thin wood. It bends, but it hardly stretches, and splits along its grain first.") },
    Kind { id: "film", name: say!("Wrapping film"), law: Law::EVEN, give: 15.0, lean: 0.0, thick: 0.1, allow: 5.0, hem: 10.0, thread: false, say: say!("Film for cars and signs. Warmed up it goes around most curves.") },
    Kind { id: "foam", name: say!("Foam sheet"), law: Law::EVEN, give: 8.0, lean: 0.0, thick: 5.0, allow: 0.0, hem: 0.0, thread: false, say: say!("EVA foam and padding, glued edge to edge.") },
    Kind { id: "fibre", name: say!("Carbon or glass fabric"), law: Law { even: false, along: 1.0, across: 1.0, slant: 0.01 }, give: 0.5, lean: 35.0, thick: 0.3, allow: 15.0, hem: 15.0, thread: true, say: say!("Dry fabric that is laid into a mould. The allowance is where two pieces overlap.") },
    Kind { id: "paper", name: say!("Paper or card"), law: Law::EVEN, give: 0.5, lean: 0.0, thick: 0.2, allow: 8.0, hem: 0.0, thread: false, say: say!("For models: it bends and folds, but does not stretch. The allowance is the flap for the glue.") },
];
/// The stuff of this name, else the first one.
pub fn kind(id: &str) -> &'static Kind { KINDS.iter().find(|k| k.id == id).unwrap_or(&KINDS[0]) }

pub struct Order<'a> {
    pub how: Stuff, pub sewing: Sewing,
    /// Edges and cuts that were chosen. None: the program proposes them.
    pub own: Option<(Vec<u32>, Vec<Cut>)>,
    /// Sharp edges between faces may be folded instead of cut.
    pub folds: bool,
    /// Edges that are seams also where the program proposes the rest.
    pub fixed: Vec<u32>,
    pub stop: &'a (dyn Fn() -> bool + Sync),
}
pub struct Pattern {
    pub skin: Skin, /** Which lines of the skin are cut open. */ pub open: Vec<bool>,
    pub laid: Vec<Laid>, pub sewn: Sewn, pub seams: Proposal, pub how: Stuff,
    /// Cuts that lie where nothing is, by their place in the list.
    pub lost: Vec<usize>,
}
impl Pattern {
    /// The largest stretch and the largest shrink, along the threads if it has such.
    pub fn strain(&self) -> (f64, f64) { let l = self.laid.iter().flat_map(|l| &l.strain).map(|s| s.worst(&self.how)); l.fold((0.0, 0.0), |a, s| (s.max(a.0), s.min(a.1))) }
    /// How far crossing threads lean at most.
    pub fn slant(&self) -> f64 { self.laid.iter().flat_map(|l| &l.strain).map(|s| s.slant).fold(0.0, f64::max) }
    pub fn load(&self) -> f64 { load(&self.laid, &self.how) }
    /// Pieces that cannot lie flat as they are cut, for they are closed or wrap around something.
    pub fn stuck(&self) -> usize { self.laid.iter().filter(|l| !l.lies()).count() }
    pub fn over(&self) -> usize { self.laid.iter().filter(|l| l.over).count() }
}

/// Opens all lines that were asked for. Says which cuts met nothing.
fn opened(skin: &Skin, p: &Proposal, h: f64) -> (Skin, Vec<bool>, Vec<usize>) {
    let mut s = skin.clone();
    let mut open: Vec<bool> = s.lines.iter().map(|l| matches!(l.is, Is::Edge(n) if p.edges.contains(&n))).collect();
    let (mut lost, mut made) = (vec![], vec![]);
    for (k, c) in p.cuts.iter().enumerate() {
        let o = open.clone();
        match s.slice(c, Is::Cut(k as u32), &|l| o.get(l as usize).copied().unwrap_or(false)) { Some(no) => { open.resize(no as usize + 1, false); open[no as usize] = true; made.push((no, c.shut)); } None => lost.push(k) }
    }
    for (no, shut) in made { if shut { open[no as usize] = false; } }
    s.even(h);
    open.resize(s.lines.len(), false);
    (s, open, lost)
}
/// The distance between places for so many triangles.
fn step(area: f64, many: f64) -> f64 { (area / (0.43 * many)).sqrt() }

/// None if it was stopped.
pub fn pattern(i: &Input, o: &Order<'_>) -> Option<Pattern> {
    let raw = Skin::new(i);
    let area = raw.area();
    let fine = step(area, 7000.0);
    let lay_out = |p: Proposal| -> Option<Pattern> {
        let (skin, open, lost) = opened(&raw, &p, fine);
        let laid = lay(&skin, &open, &o.how, o.stop);
        if (o.stop)() { return None; }
        Some(Pattern { sewn: Sewn::default(), laid, skin, open, seams: p, how: o.how, lost })
    };
    let mut best = match &o.own {
        Some((edges, cuts)) => lay_out(Proposal { edges: edges.clone(), cuts: cuts.clone() })?,
        None => {
            let h = step(area, 800.0);
            let mut rough = raw.clone();
            rough.even(h);
            let (mut how, mut best) = (o.how, None::<Pattern>);
            for _ in 0..3 {
                let p = propose(&rough, &Wish { h, how: &how, folds: o.folds, fixed: &o.fixed, most: 40, stop: o.stop });
                if (o.stop)() { return None; }
                let p = lay_out(p)?;
                let now = p.load();
                if best.as_ref().is_none_or(|b| now < b.load() - 0.01) { best = Some(p); }
                // looked at closely it may be a little more than it seemed
                if now <= 1.02 || now > 4.0 || !now.is_finite() { break; }
                let k = (0.97 / now).clamp(0.6, 0.97);
                (how.give, how.lean) = (how.give * k, how.lean * k);
            }
            best?
        }
    };
    best.sewn = sew(&best.skin, &best.laid, &o.sewing);
    Some(best)
}
/// How a stuff lies on the shape.
pub fn stuff(k: &Kind, thick: f64, inside: bool, give: f64, lean: f64, thread: Option<Vec3>, turn: f64) -> Stuff {
    Stuff { law: k.law, give: give / 100.0, lean: lean.to_radians(), off: if inside { -0.5 * thick } else { 0.5 * thick }, thread: thread.map_or(Thread::Long, Thread::Way), turn }
}
