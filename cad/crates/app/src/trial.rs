//! The page that asks what a part stands: what holds it, what pushes, pulls and warms it, and the answer. What is asked belongs to
//! the part, so it is saved and undone like everything else. A quick answer comes at once, the fine one right after it.
use ecad_say::{Said, say};
use crate::about::face_name;
use crate::cutting::Cutting;
use crate::stood::moves;
use crate::app::App;
use crate::kit::{fmt, wide};
use crate::num::{Info, N};
use crate::work::{Picked, Sel, Work, vec};
use app_doc::Face;
use app_doc::steps::Kind;
use app_doc::tables::{Care, MATERIALS, Material, material};
use app_doc::trial::{Asks, Comes, Grip, Hold, How, Load, Push, Trial, Warm, Warmth, Way};
use app_stage::{Mode, Ray};
use app_trial::{Answer, Ask, Body, Bolt, Drawn, Lack, Limit, Pair, Round, Seat, Trust, Why};
use app_ui::el::{Drag, Phase, Raw};
use app_ui::geom::{Color, Pt, pt};
use kern_math::Vec3;
use kern_occt::show::Sits;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

/// What can be added with a click on a face.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Add { Hold, Force, Pressure, Twist, Heats, Kept, Covered, In, Out, Fan }
/// What the next click on the part does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hand { Add(Add), /** Adds faces to this one, or takes them out. */ Faces(u32), /** Picks faces that stay when it is made lighter. */ Keep }

impl Add {
    /// Icon, name, key, and what to click.
    pub fn about(self) -> (&'static str, Said, &'static str, Said) {
        match self {
            Add::Hold => ("hold", say!("Hold"), "H", say!("every face that is screwed down, glued or sits in a bearing")),
            Add::Force => ("load", say!("Force"), "F", say!("the face it pulls or pushes on")),
            Add::Pressure => ("pressure", say!("Pressure"), "P", say!("the face it presses on")),
            Add::Twist => ("redo", say!("Twist"), "T", say!("the face it turns")),
            Add::Heats => ("sun", say!("Heat source"), "H", say!("the face that gets warm: under a chip, a motor, a heater")),
            Add::Kept => ("tag", say!("Kept at"), "K", say!("the face that is kept at a temperature")),
            Add::Covered => ("shield", say!("Covered"), "C", say!("the faces no air gets to")),
            Add::In => ("inlet", say!("Way in"), "I", say!("the hole it comes in through")),
            Add::Out => ("outlet", say!("Way out"), "O", say!("the hole it gets out through")),
            Add::Fan => ("fan", say!("Fan"), "F", say!("the hole the fan sits in")),
        }
    }
    pub const STRENGTH: [Add; 4] = [Add::Hold, Add::Force, Add::Pressure, Add::Twist];
    pub const HEAT: [Add; 3] = [Add::Heats, Add::Kept, Add::Covered];
    /// All that fits to what is asked.
    pub fn list(t: &Trial) -> &'static [Add] { match t.asks { Asks::Strength => &Self::STRENGTH, Asks::Swing => if t.pushed() { &Self::STRENGTH } else { &Self::STRENGTH[..1] }, Asks::Heat => &Self::HEAT, Asks::Flow => crate::air::adds(t.flow.place) } }
}
pub fn push_name(p: Push) -> Said { match p { Push::Force => say!("Force"), Push::Pressure => say!("Pressure"), Push::Twist => say!("Twist") } }
pub fn grip_name(g: Grip) -> (Said, Said) {
    match g {
        Grip::Fixed => (say!("Fixed"), say!("Cannot move at all: screwed tight, welded, glued")),
        Grip::Slides => (say!("Slides"), say!("Slides along the face but not into it: a bearing seat, a stop")),
        Grip::Turns => (say!("Turns"), say!("Turns around its axis and nothing else: a pin in a hole")),
    }
}
/// A number of the size that is known: not more digits than it is worth.
pub fn about3(v: f64) -> f64 { if v.abs() < 1e-12 { return 0.0; } let k = 10f64.powi(2 - v.abs().log10().floor() as i32); (v * k).round() / k }
pub fn about5(v: f64) -> f64 { if v.abs() < 1e-12 { return 0.0; } let k = 10f64.powi(4 - v.abs().log10().floor() as i32); (v * k).round() / k }
pub fn newton(v: f64) -> Said { say!("{} N", wide(about3(v))) }
pub fn sized(p: Push, v: f64) -> Said { let v = about3(v); match p { Push::Force => say!("{} N", wide(v)), Push::Pressure => say!("{} MPa", fmt(v, 3)), Push::Twist => say!("{} Nm", fmt(v, 3)) } }
pub fn mpa(v: f64) -> Said { say!("{} MPa", fmt(v, if v >= 99.95 { 0 } else { 1 })) }
pub fn mm(v: f64) -> Said { if v < 0.0005 { say!("under 0.001 mm") } else { say!("{} mm", fmt(v, if v < 0.1 { 3 } else if v < 10.0 { 2 } else { 1 })) } }
pub fn degrees(v: f64) -> Said { say!("{} °C", fmt(v, if v.abs() < 99.95 { 1 } else { 0 })) }
fn times(v: f64) -> Said { if v >= 1000.0 || !v.is_finite() { say!("over 1000") } else { Said::measure(fmt(v, if v < 2.0 { 2 } else if v < 100.0 { 1 } else { 0 })) } }
fn lasts(s: f64) -> Said { if s < 90.0 { say!("{} s", fmt(s, 0)) } else if s < 5400.0 { say!("{} min", fmt(s / 60.0, 0)) } else { say!("{} h", fmt(s / 3600.0, 1)) } }
/// The next round number above.
pub fn nice_up(v: f64) -> f64 { if v <= 0.0 { return 1.0; } let e = 10f64.powf(v.log10().floor()); [1.0, 1.5, 2.0, 2.5, 3.0, 4.0, 5.0, 6.0, 8.0, 10.0].into_iter().find(|x| *x >= v / e - 1e-6).unwrap_or(10.0) * e }
fn nice_near(v: f64) -> f64 { let e = 10f64.powf(v.log10().floor()); let q = v / e; [1.0, 1.5, 2.0, 3.0, 5.0, 7.0, 10.0].into_iter().min_by(|a: &f64, b: &f64| (a / q).ln().abs().total_cmp(&(b / q).ln().abs())).unwrap_or(1.0) * e }

/// What was asked, worked out for the part as it is now.
struct Asked { trial: Trial, of: Vec<(u64, &'static str, bool)>, cases: Vec<Question>, seats: Vec<(u32, Seat, Vec3, Vec<(Vec3, Vec3)>)> }
/// One load case, or the heat.
#[derive(Clone)]
pub struct Question { pub case: u32, pub ask: Arc<Ask>, pub key: String, pub lack: Option<Lack>, /** What the bodies are called. */ pub names: Arc<Vec<Said>> }
impl Question { pub fn name(&self, i: usize) -> Said { self.names.get(i).cloned().unwrap_or(say!("Body")) } }
/// Which bodies touch and which screws there are, for a state of the bodies.
pub struct Met { key: String, pub pairs: Vec<Pair>, pub bolts: Vec<Bolt> }
impl Asked {
    /// What the touching depends on: the bodies, what was said about them, and which screws they are.
    fn met_key(&self) -> String { let q = &self.cases[0].ask; format!("{:?} {:?} {:?} {} {:?}", self.of, self.trial.touches, self.trial.class, self.trial.tight, q.moves) }
}
struct Run { key: String, rough: bool, stop: Arc<AtomicBool>, share: Arc<AtomicU32> }

pub struct Page {
    pub work: u32,
    /// "Make it lighter", if it is open.
    pub light: Option<crate::lighter::Light>,
    /// What is looked at, and what the next click does.
    pub pick: Option<u32>, pub hand: Option<Hand>,
    /// How many times larger the bending is shown, if that was chosen; whether it swings.
    pub swell: Option<f64>, pub swing: bool,
    /// Which of the ways to swing shows, and whether it shows how something thin gives way instead of the stress.
    pub way: usize, pub gives: bool, /** All places where parts touch are listed. */ pub all: bool,
    /// What touches, and what that is being looked up for.
    pub met: Option<Met>, meeting: Option<String>,
    asked: Option<Asked>, kept: Vec<Arc<Answer>>, lacks: Vec<(String, Lack)>, run: Option<Run>,
    /// What the stage shows, how many times, and whether it answers the question as it is now.
    pub on: Option<(Arc<Answer>, f64, bool)>,
    /// Which bodies of the part the question is about.
    which: Vec<usize>,
    pub low: f64, pub top: f64, pub bend: f64, goal: f64,
    /// When the bending began to show.
    since: f64,
    /// The value under the pointer.
    pub read: Option<f64>,
    /// For air and water: what the colours are, the number of the lines on the stage, and whether one looks into the part.
    pub show: crate::air::Show, pub lines: Option<u64>, pub glass: bool,
    /// The hardest place lies where nobody can look, as in a hole under a screw; and the cut that was opened to show it.
    pub inside: bool, pub opened: Option<Cutting>,
}
/// Which bodies on the stage are in the way of somebody who looks at a place from there, or right beside it.
fn in_the_way(w: &Work, at: Vec3, out: Vec3, d: Vec3) -> Vec<usize> {
    let size = w.bounds().size().norm();
    let x = d.cross(if d.z.abs() < 0.9 { Vec3::Z } else { Vec3::X }).normalized().unwrap_or(Vec3::X) * (size * 0.02);
    let y = d.cross(x);
    let o = at + out * (size * 1e-4).max(0.01);
    w.shown.iter().enumerate().filter(|(_, s)| [o, o + x, o - x, o + y, o - y].iter().any(|o| s.seen.mesh.ray(Ray { o: *o, d }, None).is_some())).map(|(i, _)| i).collect()
}
/// The direction from which a place on the outside of a body can be looked at, the first choice first. None if something is always in the way,
/// or if the body itself is, when only that counts.
fn open_from(w: &Work, at: Vec3, out: Vec3, first: Vec3, only: Option<usize>) -> Option<Vec3> {
    let o = at + out * (w.bounds().size().norm() * 1e-4).max(0.01);
    let x = out.cross(if out.z.abs() < 0.9 { Vec3::Z } else { Vec3::X }).normalized()?;
    let y = out.cross(x);
    let fan = [0.35f64, 0.75, 1.1].into_iter().flat_map(|a| (0..8).map(move |i| (a, i as f64 * std::f64::consts::FRAC_PI_4))).map(|(a, b)| out * a.cos() + (x * b.cos() + y * b.sin()) * a.sin());
    let mut all: Vec<Vec3> = fan.chain([out]).collect();
    all.sort_by(|a, b| b.dot(first).total_cmp(&a.dot(first)));
    std::iter::once(first).chain(all).filter(|d| d.dot(out) > 0.2).find(|d| !w.shown.iter().zip(&w.scene.items).enumerate().any(|(k, (s, i))| only.map_or(i.visible && !i.veil, |o| o == k) && s.seen.mesh.ray(Ray { o, d: *d }, None).is_some()))
}
impl Page {
    /// How far the work for what shows is: 0 to 1, or nothing if it is done.
    pub fn share(&self) -> Option<f32> { let r = self.run.as_ref()?; let q = f32::from_bits(r.share.load(Ordering::Relaxed)); Some(if r.rough { q * 0.2 } else { 0.2 + 0.8 * q }) }
    /// Answers that somebody else has worked out already.
    pub fn know(&mut self, l: Vec<Arc<Answer>>) { for a in l { self.kept.retain(|k| k.key != a.key); self.kept.push(a); } }
    pub fn seat(&self, id: u32) -> Option<&Seat> { self.asked.as_ref()?.seats.iter().find(|s| s.0 == id).map(|s| &s.1) }
    /// Where a load goes, and some places on its faces with the way out of them.
    pub fn way(&self, id: u32) -> Option<(Vec3, &[(Vec3, Vec3)])> { self.asked.as_ref()?.seats.iter().find(|s| s.0 == id).map(|s| (s.2, &s.3[..])) }
    pub fn questions(&self) -> &[Question] { self.asked.as_ref().map_or(&[], |a| &a.cases) }
    pub fn question(&self) -> Option<&Question> { let a = self.asked.as_ref()?; let now = a.trial.case().map(|c| c.id); a.cases.iter().find(|q| a.trial.asks != Asks::Strength || Some(q.case) == now).or(a.cases.first()) }
    pub fn answer_to(&self, q: &Question) -> Option<&Arc<Answer>> { self.kept.iter().filter(|a| a.key == q.key).min_by_key(|a| a.rough) }
    pub fn lack_of(&self, q: &Question) -> Option<Lack> { q.lack.clone().or_else(|| self.lacks.iter().find(|l| l.0 == q.key).map(|l| l.1.clone())) }
    /// The body on the stage that some faces are on.
    pub fn which_of(&self, w: &Work, l: &[Face]) -> usize { l.iter().find_map(|f| w.find_face(f)).map_or(0, |b| b.0) }
    /// Which body on the stage a body of the answer is.
    pub fn body(&self, i: usize) -> usize { self.which.get(i).copied().unwrap_or(i) }
    /// The bodies as they show: with their stress or warmth, in one of the ways they swing, or as something thin gives way.
    pub fn shape<'a>(&self, a: &'a Answer) -> &'a [Option<Drawn>] { shape(a, self.way, self.gives) }
    /// What shows is a shape and has no size: the colours only say what moves more and what less.
    pub fn bare(&self, a: &Answer) -> bool { a.swung.is_some() || self.gives && !std::ptr::eq(self.shape(a).as_ptr(), a.drawn.as_ptr()) }
    /// How a place moves in the picture.
    pub fn moved(&self, body: usize, at: Vec3) -> Vec3 {
        let Some((a, k, _)) = &self.on else { return at };
        let Some(d) = self.which.iter().position(|w| *w == body).and_then(|i| self.shape(a).get(i)?.as_ref()) else { return at };
        let Some(i) = nearest(d, at, None) else { return at };
        let v = d.bent.v[i];
        at + Vec3::new(v[1] as f64, v[2] as f64, v[3] as f64) * (*k * self.bend)
    }
}
fn nearest(d: &Drawn, at: Vec3, face: Option<u32>) -> Option<usize> {
    let far = |c: &[f32; 7]| (c[0] as f64 - at.x).powi(2) + (c[1] as f64 - at.y).powi(2) + (c[2] as f64 - at.z).powi(2);
    d.mesh.v.iter().enumerate().filter(|(_, c)| face.is_none_or(|f| c[6].to_bits() == f)).min_by(|a, b| far(a.1).total_cmp(&far(b.1))).map(|a| a.0)
}

fn shape(a: &Answer, way: usize, gives: bool) -> &[Option<Drawn>] {
    if let Some(s) = &a.swung { return s.ways.get(way).or(s.ways.first()).map_or(&a.drawn, |w| &w.drawn); }
    if gives && let Some(g) = a.strain.as_ref().and_then(|s| s.gives.as_ref()) && !g.drawn.is_empty() { return &g.drawn; }
    &a.drawn
}

/// The bodies that count, as the question needs them.
pub struct Bodies { pub list: Vec<Body>, /** Which ones on the stage they are. */ pub which: Vec<usize>, pub names: Arc<Vec<Said>>, /** Those that a joint lets move. */ pub moves: Vec<(usize, usize)> }
pub fn bodies(w: &Work) -> Bodies {
    // a surface has nothing in it that could bend or get warm
    let which: Vec<usize> = (0..w.shown.len()).filter(|i| !w.idle(*i)).collect();
    let mut names: Vec<Said> = which.iter().map(|i| w.called(*i)).collect();
    let mut moves = w.asm.as_ref().map_or(vec![], |a| moves(a, &w.bench, &which));
    let mut list: Vec<Body> = which.iter().map(|i| (*i, &w.shown[*i])).map(|(i, s)| {
        let p = |v: Vec3| [v.x, v.y, v.z];
        let rounds = s.seen.faces.iter().map(|f| if let Sits::Cylinder { o, axis, r } = f.sits { Some(Round { o: p(o), axis: p(axis), r, hollow: f.hollow }) } else { None }).collect();
        let on = w.bench.get(i);
        Body { comp: on.map_or(0, |b| b.comp.number()), id: s.solid.id, stock: on.and_then(|b| b.stock), mesh: s.seen.mesh.clone(), faces: s.solid.faces.to_vec(), rounds, material: material(w.made_of(i)) }
    }).collect();
    // two parts with a hole each and nothing that goes through: the pin is only left out of the drawing
    let mut which = which;
    if let Some(a) = w.asm.as_ref().filter(|_| w.benched) {
        for (id, name, [x, y], o, z) in crate::stood::hinges(a, &w.bench, &which.clone()) {
            let Some(b) = app_trial::pin(&list, &x, &y, [o.x, o.y, o.z], [z.x, z.y, z.z], 1_000_000 + id) else { continue };
            let k = list.len();
            moves.extend(y.iter().map(|i| (*i, k)));
            list.push(b);
            which.push(usize::MAX);
            names.push(say!("The pin of {name}"));
        }
    }
    Bodies { list, which, names: Arc::new(names), moves }
}
/// All that a part is asked: one question for each load case, or the heat.
pub fn questions(part: &Trial, b: &Bodies, boards: &[app_trial::Stood]) -> Vec<Question> {
    let one = |case: u32, trial: Trial| { let ask = Arc::new(Ask { bodies: b.list.clone(), trial, moves: b.moves.clone(), boards: boards.to_vec() }); let (key, lack) = (ask.key(), ask.lacks()); Question { case, ask, key, lack, names: b.names.clone() } };
    if matches!(part.asks, Asks::Heat | Asks::Flow) || part.asks == Asks::Swing && !part.loaded || part.cases.is_empty() { return vec![one(0, part.clone())]; }
    part.cases.iter().map(|c| one(c.id, Trial { now: c.id, ..part.clone() })).collect()
}

// ---- words ----

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mood { None, Good, Warn, Bad }
/// The answer in two short sentences.
#[derive(Clone, Debug, PartialEq)]
pub struct Verdict { pub mood: Mood, pub head: Said, pub text: Said }

/// What gives way first, by its number in the answer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum End { /** The material is worked too hard. */ Stress, /** Something thin bends out of its way. */ Thin, /** A screw is pulled longer. */ Screw(usize), /** Two parts slide that a screw should hold. */ Slides(usize), /** A crack begins after a while. */ Tired }
/// All that can end it, and how many times this load that takes, the first one first.
pub fn ends(q: &Question, a: &Answer) -> Vec<(End, f64)> {
    let Some(s) = &a.strain else { return vec![] };
    let k = q.ask.times();
    let mut l = vec![(End::Stress, s.holds / k)];
    if let Some(g) = &s.gives { l.push((End::Thin, g.times / k)); }
    for (i, b) in a.bolts.iter().enumerate().filter(|b| b.1.held) { let more = b.pulls - b.tight; if more > 1e-6 * b.stands { l.push((End::Screw(i), (b.stands - b.tight).max(0.0) / more)); } }
    // where friction is all that keeps them in place
    for (i, p) in a.pairs.iter().enumerate().filter(|p| p.1.why == Why::Screwed && p.1.how == How::Rubs && p.1.presses > 0.0) { let r = p.could / p.holds.max(1e-9); l.push((End::Slides(i), if p.slips { r.min(0.99) } else { r })); }
    if let Some(f) = q.ask.life(a) { l.push((End::Tired, f.room)); }
    l.sort_by(|a, b| a.1.total_cmp(&b.1));
    l
}
/// Where parts press on each other, what happens under a load many times larger is no more than a guess: it touches elsewhere then, and a small
/// load is lost beside what the screws press. So no more than this is promised there; elsewhere the sum holds for any load.
pub fn most(q: &Question, a: &Answer) -> f64 { if a.pairs.iter().any(|p| p.how == How::Rubs) { q.ask.trial.want.max(10.0) } else { f64::INFINITY } }
/// So often in words.
pub fn often(v: f64) -> Said { if v >= 1e10 { say!("for ever") } else if v < 1.0 { say!("not once") } else { let k = 10f64.powi(1 - v.log10().floor() as i32); say!("{} times", wide(((v * k).round() / k).max(1.0))) } }
pub fn hertz(v: f64) -> Said { say!("{} Hz", if v.abs() >= 1000.0 { wide(v.round()) } else { fmt(v, if v < 10.0 { 2 } else if v < 100.0 { 1 } else { 0 }) }) }
/// Which of the ways to swing is too near to what shakes it, and how far away the nearest one is, as a share.
pub fn nearest_way(shakes: f64, a: &Answer) -> Option<(usize, f64)> { a.swung.as_ref()?.ways.iter().enumerate().map(|(i, w)| (i, w.hz / shakes - 1.0)).min_by(|a, b| a.1.abs().total_cmp(&b.1.abs())) }
/// As near as that a small push grows to a large one.
const CLOSE: f64 = 0.2;
/// Where something goes that swings.
pub fn swings_along(takes: [f64; 3]) -> Said {
    let (i, v) = takes.iter().copied().enumerate().max_by(|a, b| a.1.total_cmp(&b.1)).unwrap_or((0, 0.0));
    if v < 0.05 { say!("twists or bends in itself") } else { match i { 0 => say!("left and right"), 1 => say!("front and back"), _ => say!("up and down") } }
}

pub fn verdict(q: &Question, a: &Answer) -> Verdict {
    let t = &q.ask.trial;
    if let Some(f) = &a.flowed { return crate::air::verdict(q, a, f); }
    let ab = |s: Said| if a.rough { say!("about {s}") } else { s };
    if let (Asks::Heat, Some(h)) = (t.asks, &a.warmed) {
        let (most, weak) = (h.most.1, h.weak);
        let head = if a.rough { say!("Gets about {} warm.", degrees(most)) } else { say!("Gets {} warm.", degrees(most)) };
        if weak.1 > weak.2 { return Verdict { mood: Mood::Bad, head, text: q.ask.bodies.get(weak.0).map_or_else(|| say!("Too hot: it gets noticeably weaker from {} on.", degrees(weak.2)), |b| say!("Too hot: {} gets noticeably weaker from {} on.", crate::stock::called(b.material), degrees(weak.2))) }; }
        if most > 50.0 { return Verdict { mood: Mood::Warn, head, text: say!("The material stands it, but it is too hot to hold in the hand.") }; }
        return Verdict { mood: Mood::Good, head, text: say!("The material stands that easily.") };
    }
    if let Some(s) = &a.swung {
        let Some(first) = s.ways.first() else { return Verdict { mood: Mood::None, head: say!("No answer"), text: Said::default() } };
        if first.hz <= 0.0 { return Verdict { mood: Mood::Bad, head: say!("Gives way under its load."), text: say!("Something thin bends out of its way before it can swing at all. The page Strength shows it.") }; }
        let head = say!("Swings {} times a second.", ab(Said::measure(fmt(first.hz, if first.hz < 10.0 { 1 } else { 0 }))));
        if t.shakes <= 0.0 { return Verdict { mood: Mood::None, head, text: say!("That is the slowest of its ways. Say on the left what shakes it, to see whether they get on.") }; }
        let (i, far) = nearest_way(t.shakes, a).unwrap_or((0, f64::MAX));
        let near = s.ways.get(i).map_or(0.0, |w| w.hz);
        if far.abs() < CLOSE { return Verdict { mood: Mood::Bad, head: say!("Too close."), text: say!("It swings by itself at {}, and it is shaken at {}. Small pushes add up to large ones.", ab(hertz(near)), hertz(t.shakes)) }; }
        if s.ways.last().is_some_and(|w| t.shakes > w.hz * (1.0 + CLOSE)) { return Verdict { mood: Mood::Warn, head: say!("Shaken faster than was looked at."), text: say!("The {} slowest ways end at {}. There are more above, and one of them may fit {}.", s.ways.len(), hertz(near), hertz(t.shakes)) }; }
        return Verdict { mood: Mood::Good, head: say!("Far enough apart."), text: { let (near, far, above) = (ab(hertz(near)), fmt(far.abs() * 100.0, 0), far > 0.0); if above { say!("The nearest way to swing is at {near}, {far} % above what shakes it.") } else { say!("The nearest way to swing is at {near}, {far} % below what shakes it.") } } };
    }
    let Some(s) = &a.strain else { return Verdict { mood: Mood::None, head: say!("No answer"), text: Said::default() } };
    let (end, r) = ends(q, a).first().copied().unwrap_or((End::Stress, s.holds / q.ask.times()));
    let warm = t.both && !t.warms.is_empty();
    let one = t.case().and_then(|c| if let ([l], false, false) = (&c.loads[..], c.weight, t.both && !t.warms.is_empty()) { Some((l.push, l.size)) } else { None });
    // at what it happens, and behind that how large the load is
    let (at, load) = match one { Some((p, v)) => (ab(sized(p, v * r)), Some(sized(p, v))), None => (ab(say!("{} % of this load", fmt(r * 100.0, 0))), None) };
    // the screws alone are too much for what they press on
    if s.holds < 2e-3 && a.bolts.iter().any(|b| b.grips) { return Verdict { mood: Mood::Bad, head: say!("Does not stand its screws."), text: say!("{} gives way just from tightening them, without any load.", q.name(s.peak.place.body)) }; }
    if r < 1.0 {
        let (head, text) = match end {
            End::Stress if warm => (say!("Does not hold."), say!("The stress is {} times what the material stands.", ab(times(1.0 / r)))),
            End::Stress => (say!("Does not hold."), say!("It gives way at {at}.")),
            End::Thin => (say!("Buckles."), say!("Something thin bends out of its way at {at}.")),
            End::Screw(i) => (say!("A screw gives way."), say!("{} is pulled longer at {at}.", q.name(a.bolts[i].body))),
            End::Slides(i) => (say!("The parts slip."), say!("{} and {} slide on each other at {at}.", q.name(a.pairs[i].a), q.name(a.pairs[i].b))),
            End::Tired => (say!("Does not last."), match q.ask.life(a) { Some(f) if f.times >= 1.0 => say!("A crack begins after {}. You want {}.", ab(often(f.times)), often(t.case().map_or(1e6, |c| c.often))), _ => say!("A crack begins almost at once.") }),
        };
        let text = match load { Some(v) if matches!(end, End::Stress if !warm) || matches!(end, End::Thin | End::Screw(_) | End::Slides(_)) => text.then(say!("The load is {v}."), " "), _ => text };
        let text = if let End::Slides(_) = end { text.then(say!("Their screws do not press hard enough."), " ") } else { text };
        return Verdict { mood: Mood::Bad, head, text };
    }
    let far = most(q, a);
    let text = if r > far { say!("More than {} times stronger than needed.", times(far)) } else if r.is_finite() { if a.rough { say!("About {} times stronger than needed.", times(r)) } else { say!("{} times stronger than needed.", times(r)) } } else { say!("Nothing here is worked hard.") };
    let first: Option<Said> = match end {
        _ if r > far => None,
        End::Stress => None, End::Thin => Some(say!("With more load something thin would buckle first.")), End::Screw(i) => Some(say!("With more load {} would give way first.", q.name(a.bolts[i].body))),
        End::Slides(_) => Some(say!("With more load the parts would slip first.")), End::Tired => Some(say!("With more load a crack would come too early.")),
    };
    // a real wall is never quite straight, so it needs more than the sum says
    if let Some(g) = s.gives.as_ref().map(|g| g.times / q.ask.times()).filter(|g| r >= t.want && *g < t.want.max(3.0)) { return Verdict { mood: Mood::Warn, head: say!("Holds, but only just."), text: say!("Something thin buckles at {} times this load. Real walls are never quite straight, so keep at least {}.", ab(times(g)), fmt(t.want.max(3.0), 1)) }; }
    let enough = r >= t.want;
    let text = if enough { text } else { text.then(say!("You want {}.", fmt(t.want, 1)), " ") };
    let text = match first { Some(f) => text.then(f, " "), None => text };
    if enough { Verdict { mood: Mood::Good, head: say!("Holds."), text } } else { Verdict { mood: Mood::Warn, head: say!("Holds, but only just."), text } }
}

/// What is missing, why, and what to do about it.
pub fn missing(q: &Question, l: &Lack) -> (Said, Said, Option<(Said, Add)>) {
    match l {
        Lack::Empty => (say!("There is nothing solid yet"), say!("Build a part first, then come back."), None),
        Lack::Unmade => {
            let open: Vec<&Said> = q.ask.bodies.iter().zip(q.names.iter()).filter(|b| !b.0.material.known()).map(|b| b.1).collect();
            if q.ask.bodies.len() > 1 { return (if let [n] = open[..] { say!("{} has no material yet", n.clone()) } else { say!("{} bodies have no material yet", open.len()) }, say!("Their file does not say what they are made of, and strength and heat depend on that."), None); }
            (say!("It has no material yet"), say!("The file does not say what it is made of, and strength and heat depend on that."), None)
        }
        Lack::NoHold => (say!("Nothing holds it yet"), say!("Pick the faces that are screwed down or sit in a bearing. Without them any push would just move the part away."), Some((say!("Add a hold"), Add::Hold))),
        Lack::NoLoad => (say!("Nothing pulls on it yet"), say!("Add what the part has to carry: a force, a pressure or a twist."), Some((say!("Add a force"), Add::Force))),
        Lack::GoneHold => (say!("The held faces are gone"), say!("The part was changed and no longer has them. Pick the faces that hold it now."), Some((say!("Pick new faces"), Add::Hold))),
        Lack::GoneLoad => (say!("The loaded face is gone"), say!("The part was changed and no longer has it. Pick the face that is pulled now."), Some((say!("Pick a new face"), Add::Force))),
        Lack::Same => (say!("It pulls on a held face"), say!("That face cannot move, so the push goes straight into the hold and nothing bends. Pick another face for it."), Some((say!("Pick another face"), Add::Force))),
        Lack::Loose { body, slides, turns } if q.ask.bodies.len() > 1 => {
            if !q.ask.moves.is_empty() { return (say!("{} can still move", q.name(*body)), say!("A joint lets it, and nothing stops it under this load. Hold it, or count the joints as locked, as if a motor or a brake held them."), Some((say!("Hold one more face"), Add::Hold))); }
            let far = |v: &[f64; 3]| v.iter().map(|x| x * x).sum::<f64>().sqrt();
            let why = if far(turns) > far(slides) { say!("Nothing keeps it from starting to turn under this load. Hold it, screw it on, or say on the left that it is firm where it touches.") } else { say!("Nothing keeps it from starting to slide under this load. Hold it, screw it on, or say on the left that it is firm where it touches.") };
            return (say!("{} can still move", q.name(*body)), why, Some((say!("Hold one more face"), Add::Hold)));
        }
        Lack::Slips { a, b, could } => return (say!("The parts slip"), say!("{} and {} slide on each other under this load. Friction under their screws holds only about {}. More or stronger screws help, or a pin that takes the load.", q.name(*a), q.name(*b), newton(*could)), None),
        Lack::Loose { .. } => (say!("It can still move"), say!("The holds leave a way to slide or turn, or a body touches nothing that is held. It would drift away under the load."), Some((say!("Hold one more face"), Add::Hold))),
        Lack::NoHeat => (say!("Nothing warms it yet"), say!("Pick the face where the heat goes in, and say how many watts."), Some((say!("Add a heat source"), Add::Heats))),
        Lack::NoCool => (say!("The heat cannot get out"), say!("All faces are covered, so it would get warmer for ever. Leave some to the air, or keep one at a temperature."), Some((say!("Keep a face at a temperature"), Add::Kept))),
        Lack::Still | Lack::NoIn | Lack::NoOut | Lack::GoneMouth | Lack::NoHole(_) | Lack::Leaks(_) | Lack::Blocked | Lack::Sound(_) => return crate::air::missing(l, app_doc::trial::Place::Around).unwrap_or_default(),
        Lack::Stopped => (say!("It was stopped"), say!("Change anything and it begins again."), None),
        Lack::Unsure => (say!("No answer that can be trusted"), match q.ask.trial.asks { Asks::Heat => say!("The numbers did not settle. Try it finer, or check whether the part is one closed solid."), _ => say!("The numbers did not settle. Try it finer, or hold more of the part.") }, None),
    }
}
/// How far the number can be trusted, in words.
pub fn trust(q: &Question, a: &Answer) -> Vec<Said> {
    if let Some(f) = &a.flowed { return crate::air::trust(q, a, f); }
    let t = &q.ask.trial;
    let screwed = a.pairs.iter().any(|p| p.why == Why::Screwed);
    if a.rough { return vec![if a.pairs.iter().any(|p| p.how == How::Rubs) && t.asks != Asks::Heat { say!("A rough first answer: it takes parts that press on each other as one piece. The fine one is on its way.") } else { say!("A rough first answer. The fine one is on its way.") }]; }
    let mut l = vec![say!("An estimate, worked out on {} small cubes of {} mm.", wide(a.cells as f64), fmt(a.size, 2))];
    let mut lent: Vec<(&str, &str)> = q.ask.bodies.iter().filter_map(|b| Some((b.material.name, b.material.like?))).collect();
    lent.sort_unstable();
    lent.dedup();
    for (m, like) in lent { l.push(say!("The file does not say how strong its {m} is. It counts like {like}.", like = Said::known(like))); }
    let out = a.drawn.iter().zip(&q.ask.bodies).filter(|(d, b)| d.is_none() && b.stock != Some(app_trial::Stock::Pin) && !a.bolts.iter().any(|s| q.ask.bodies[s.body].id == b.id && q.ask.bodies[s.body].comp == b.comp)).count();
    let pins = q.ask.bodies.iter().filter(|b| b.stock == Some(app_trial::Stock::Pin)).count();
    if pins > 0 { l.push(say!("A joint has holes but no pin in the drawing. A steel one that fits is put there. Whether the pin itself holds is not looked at.|{n} joints have holes but no pin in the drawing. Steel ones that fit are put there. Whether the pins themselves hold is not looked at.", n = pins)); }
    if out > 0 { l.push(say!("One body was not looked at, because it touches nothing that is held or loaded.|{n} bodies were not looked at, because they touch nothing that is held or loaded.", n = out)); }
    if t.asks != Asks::Heat && q.ask.bodies.len() > 1 {
        if a.pairs.iter().any(|p| p.why == Why::Unknown && p.how == How::Glued) { l.push(say!("Parts that touch with nothing to say how count as one piece there. Change that on the left.")); }
        if a.bolts.iter().any(|b| b.held) { l.push(say!("A screw counts as a round shank as strong as its thread, tightened as a workshop does it. That can be off by a quarter in both directions, and right beside its head nothing else counts.")); }
        if q.ask.bodies.iter().any(|b| matches!(b.stock, Some(app_trial::Stock::Bearing { .. }))) { l.push(say!("A bearing counts as one solid ring. How long it runs is not looked at.")); }
    }
    if t.asks == Asks::Heat { l.push(say!("The air is the least certain part: expect the warmth above the air to be up to a fifth more or less.")); }
    let has = |c: Care| q.ask.bodies.iter().any(|b| b.material.care == c);
    if let Some(s) = &a.swung {
        if s.free > 0 { l.push(say!("Nothing holds it, so it swings as if it hung in the air. Add a hold if it stands on something.")); }
        if screwed || a.pairs.iter().any(|p| matches!(p.how, How::Rubs | How::Slides)) { l.push(say!("Where parts press on each other they stay together, and where they do not they are free. In reality they rattle a little, which makes it swing slower and less.")); }
        l.push(say!("How far it swings is not said: that depends on how much it rubs and dampens. Motors also shake with two and three times their speed."));
        if has(Care::Prints) || has(Care::Soft) { l.push(say!("Plastic gets softer when it is warm, and then swings slower.")); }
    }
    if let Some(s) = &a.strain {
        match s.peak.trust {
            Trust::Settled(g) if g < 0.02 => l.push(say!("Looking closer at the hardest place did not change it.")),
            Trust::Settled(g) => l.push(say!("Looking closer at the hardest place still changed it by {} %.", fmt(g * 100.0, 0))),
            Trust::Sharp => l.push(say!("The hardest place is a sharp inside corner. It was taken as rounded by {} mm; a larger round there helps most.", fmt(app_trial::ROUND, 1))),
            Trust::Pressed => l.push(say!("The hardest place is where two parts press on each other. The stress changes very quickly there, so it is the least certain number here.")),
            Trust::Rough => {}
        }
        if s.edge > 0.0 { l.insert(l.len().min(1), if a.bolts.is_empty() { say!("Right at the holds the picture shows more. Such numbers hang on how the edge there is drawn, so they do not count.") } else { say!("Right at the screws and holds the picture shows more. Such numbers hang on how the edge there is drawn, so they do not count.") }); }
        l.push(say!("Closer than {} mm to a held face nothing counts, look at your screws there yourself.", fmt(s.beside, 1)));
        match &s.gives { None => l.push(say!("Whether something thin buckles could not be said this time.")), Some(g) if g.times / q.ask.times() < 10.0 => l.push(say!("Real walls are never quite straight and buckle earlier. Keep at least 3 times in reserve there.")), Some(_) => {} }
        if t.case().is_some_and(|c| c.comes != Comes::Once) {
            l.push(match q.ask.life(a) {
                None => say!("Nobody can say in good faith how often this material stands a load. That was not looked at."),
                Some(f) => {
                    let mut s = say!("How long it lasts is the least certain number: real parts last from a third to three times as long. Rust and scratches make it shorter.");
                    if f.guess { s = s.then(say!("Its numbers were guessed from its strength."), " "); }
                    if !f.unknown.is_empty() { s = s.then(say!("For plastic, wood and prints nobody can say it, so they were left out."), " "); }
                    s
                }
            });
        } else { l.push(say!("The load counts as one that comes once. If it comes many times, say so on the left.")); }
        if has(Care::Prints) { l.push(say!("Prints give way earlier between their layers, so keep more in reserve.")); }
        if has(Care::Brittle) { l.push(say!("It breaks at once instead of bending first, and a scratch makes it weaker. Keep much more in reserve.")); }
        if has(Care::Grain) { l.push(say!("It is taken as equally strong in all directions. Across its fibres it is far weaker.")); }
        if has(Care::Soft) { l.push(say!("Rubber gets stiffer the further it is pulled, which is not looked at: only small bends come out right.")); }
        l.push(say!("Welds, glue, knocks, and plastic that slowly gives in are not looked at."));
    }
    l.push(say!("It is no promise that a part is safe. Where people depend on it, a real test has the last word."));
    l
}
/// Materials with which it would be as strong as asked, the lightest first: name, times, grams. Only where the stress does not depend on it.
pub fn stronger(q: &Question, a: &Answer) -> Vec<(&'static Material, f64, f64)> {
    let (Some(s), [b]) = (&a.strain, &q.ask.bodies[..]) else { return vec![] };
    let t = &q.ask.trial;
    if a.rough || b.comp != 0 || t.both && !t.warms.is_empty() || t.case().is_none_or(|c| c.weight || c.comes != Comes::Once) { return vec![]; }
    let stress = s.peak.stress * q.ask.times();
    // something thin that bends away is a matter of stiffness
    let thin = |m: &Material| s.gives.as_ref().is_none_or(|g| g.times / q.ask.times() * m.stiffness / b.material.stiffness >= t.want);
    // what breaks without warning or is only strong one way is nothing to propose
    let mut l: Vec<_> = MATERIALS.iter().filter(|m| m.id != b.material.id && !matches!(m.care, Care::Brittle | Care::Grain | Care::Soft) && m.yields / stress >= t.want && thin(m)).map(|m| (m, m.yields / stress, a.grams / b.material.density * m.density)).collect();
    l.sort_by(|a, b| a.2.total_cmp(&b.2));
    l.truncate(2);
    l
}
/// Everything the answer says, as rows of a name and a value.
pub fn rows(q: &Question, a: &Answer) -> Vec<(Said, Said)> {
    let (t, k) = (&q.ask.trial, q.ask.times());
    let mut l = vec![];
    if let Some(f) = &a.flowed { return crate::air::rows(q, f); }
    if let (Asks::Heat, Some(h)) = (t.asks, &a.warmed) {
        l.push((say!("Warmest"), degrees(h.most.1)));
        l.push((say!("Coolest"), degrees(h.least.1)));
        l.push((say!("Goes into the air"), say!("{} W", fmt(h.air, 2))));
        for (id, w) in &h.into { if t.warm(*id).is_some_and(|w| w.kind == Warmth::Kept) { l.push((if *w >= 0.0 { say!("The kept face gives") } else { say!("The kept face takes") }, say!("{} W", fmt(w.abs(), 2)))); } }
        if let Some(s) = h.until { l.push((say!("Warm after"), lasts(s))); }
        l.push((say!("Gets weaker from"), degrees(h.weak.2)));
        return l;
    }
    let Some(s) = &a.strain else { return l };
    l.push((say!("Highest stress"), mpa(s.peak.stress * k)));
    l.push((say!("Moves at most"), mm(s.far.1 * k)));
    if let Some(h) = &a.warmed { l.push((say!("Gets warm"), degrees(h.most.1))); }
    let all = ends(q, a);
    // how long it lasts is told by itself
    let r = all.iter().find(|e| e.0 != End::Tired).map_or(s.holds / k, |e| e.1);
    if let Some([l1]) = t.case().filter(|c| !c.weight).map(|c| &c.loads[..]) && (k == l1.size || !a.pairs.is_empty()) && r.is_finite() && a.warmed.is_none() {
        let over = r > most(q, a);
        let r = r.min(most(q, a));
        l.push((say!("Gives way at"), { let s = sized(l1.push, l1.size * r); if over { say!("more than {s}") } else { s } }));
        // what buckles wants more in reserve than what only bends
        let want = if all.first().is_some_and(|e| e.0 == End::Thin) { t.want.max(3.0) } else { t.want };
        l.push((say!("Good up to, with {} × in reserve", fmt(want, 1)), sized(l1.push, l1.size * r / want)));
    } else if a.warmed.is_some() { l.push((say!("Strength used"), say!("{} %", fmt(100.0 / r, 0)))); } else { let far = most(q, a); l.push((say!("Gives way at"), if r > far { say!("more than {} × this load", times(far)) } else { say!("{} × this load", times(r)) })); }
    if let Some(g) = s.gives.as_ref().filter(|g| g.times / k < 100.0) { l.push((say!("Something thin buckles at"), say!("{} × this load", times(g.times / k)))); }
    if let Some(f) = q.ask.life(a) { l.push((say!("The load can come"), often(f.times))); }
    l
}
/// The ways it swings, in words: how fast, and where to.
pub fn ways(a: &Answer) -> Vec<(Said, Said)> { a.swung.as_ref().map_or(vec![], |s| s.ways.iter().map(|w| (hertz(w.hz), swings_along(w.takes))).collect()) }
/// What a screw does, in words: how tight, what it pulls, and what is wrong with it.
pub fn screw_says(b: &Bolt) -> (Mood, Said) {
    if !b.held { return (Mood::Warn, say!("Finds no thread and no nut, so it holds nothing")); }
    if !b.grips { return (Mood::Warn, say!("Presses nothing together, so it counts as glued in")); }
    let rough = b.pulls <= 0.0;
    if rough { return (Mood::None, say!("Tightened in the fine answer")); }
    (if b.pulls > b.stands { Mood::Bad } else { Mood::Good }, {
        let (tight, pulls, stands) = (newton(b.tight), newton(b.pulls), newton(b.stands));
        match b.limit {
            Limit::Screw => say!("Tightened to {tight}. Pulls {pulls} of {stands}"),
            Limit::Head => say!("Tightened to {tight}, more would press its head into the part. Pulls {pulls} of {stands}"),
            Limit::Thread => say!("Tightened to {tight}, more would tear the thread out. Pulls {pulls} of {stands}"),
        }
    })
}
/// What two bodies do where they touch, in words.
pub fn pair_says(p: &Pair) -> Said {
    let base = match p.how { How::Glued => say!("One piece"), How::Rubs => say!("Press and rub"), How::Slides => say!("Slide freely"), How::Fit(_) => say!("Pressed in"), How::Apart => say!("Not touching") };
    let why = match p.why { Why::Said => say!("as you said"), Why::One => say!("one part"), Why::Screwed => say!("a screw presses them together"), Why::Moves => say!("a joint lets them move"), Why::Unknown => say!("nothing says otherwise") };
    say!("{base}: {why}")
}
/// What came of it, if anything did.
pub fn pair_did(p: &Pair) -> Option<Said> {
    if matches!(p.how, How::Glued | How::Apart) || p.before <= 0.0 && p.presses <= 0.0 { return None; }
    if p.presses <= 0.0 { return Some(say!("They come apart")); }
    let by = newton(p.presses);
    Some(if p.slips { say!("{by} press them together, and they slide") } else if p.could > 0.0 && p.holds > 0.01 * p.could { say!("{by} press them together, friction holds {} of {}", newton(p.holds), newton(p.could)) } else { say!("{by} press them together") })
}
/// Everything the page says, as text: for each load case, for vibration and for the warmth, whatever is asked. An assembly has to stand there already.
pub fn report(w: &Work, had: &[Arc<Answer>]) -> String {
    let b = bodies(w);
    let t = &w.part.trial;
    let mut out = vec![];
    let all = [Asks::Strength, Asks::Swing, Asks::Heat, Asks::Flow].into_iter().filter(|k| match k {
        Asks::Flow => t.asks == Asks::Flow || t.flow != app_doc::trial::Flow::default(),
        Asks::Heat => !t.warms.is_empty(), Asks::Swing => t.asks == Asks::Swing || t.shakes > 0.0,
        Asks::Strength => t.cases.iter().any(|c| c.weight || !c.loads.is_empty()) || !matches!(t.asks, Asks::Swing | Asks::Flow) && (!t.holds.is_empty() || t.warms.is_empty()),
    });
    for asks in all {
        for q in questions(&Trial { asks, ..t.clone() }, &b, &if asks == Asks::Flow { crate::air::boards(w) } else { vec![] }) {
            let case = t.cases.iter().find(|c| c.id == q.case).map(|c| c.name.clone()).filter(|n| !n.is_empty());
            let name = match asks { Asks::Heat => say!("Heat"), Asks::Flow => if t.flow.fluid == app_doc::trial::Fluid::Air { say!("Air") } else { say!("Water") }, Asks::Swing => case.map_or(say!("Vibration"), |n| say!("Vibration, {n}")), Asks::Strength => case.map_or(say!("Strength"), Said::name) };
            let (name, e) = (name.english(), Said::english);
            // what the page has worked out already is not worked out again
            let have = had.iter().find(|a| a.key == q.key && !a.rough).map(|a| (**a).clone());
            out.push(match have.map_or_else(|| q.ask.answer(false, &mut |_| true), Ok) {
                Err(l) => { let (head, say, _) = crate::air::missing(&l, t.flow.place).filter(|_| asks == Asks::Flow).unwrap_or_else(|| missing(&q, &l)); ecad_say::plain!("{name}: {}. {}", e(&head), e(&say)) }
                Ok(a) => {
                    let v = verdict(&q, &a);
                    let at = match asks { Asks::Flow => crate::air::peak(&a), Asks::Heat => a.warmed.as_ref().map(|h| h.most.0), Asks::Swing => None, Asks::Strength => a.strain.as_ref().map(|s| s.peak.place) };
                    let mut r = rows(&q, &a);
                    r.extend(ways(&a));
                    let many = q.names.len() > 1;
                    if let Some(p) = at { r.push((if matches!(asks, Asks::Heat | Asks::Flow) { say!("Warmest at") } else { say!("Weakest at") }, { let at = say!("{}, {}, {} mm", fmt(p.at[0], 1), fmt(p.at[1], 1), fmt(p.at[2], 1)); if many { say!("{at} on {}", q.name(p.body)) } else { at } })); }
                    if asks == Asks::Strength {
                        for b in &a.bolts { r.push((q.name(b.body), screw_says(b).1)); }
                        if w.asm.is_some() { for p in a.pairs.iter().filter(|p| p.why != Why::One) { r.push((say!("{} and {}", q.name(p.a), q.name(p.b)), pair_did(p).map_or_else(|| pair_says(p), |d| say!("{}. {d}", pair_says(p))))); } }
                    }
                    ecad_say::plain!("{name}: {} {}\n{}\n  {}", e(&v.head), e(&v.text), r.iter().map(|(k, s)| ecad_say::plain!("  {}: {}", e(k), e(s))).collect::<Vec<_>>().join("\n"), Said::join(trust(&q, &a), "\n  ").english())
                }
            });
        }
    }
    out.join("\n\n")
}
/// Inside a line: small, unless it begins with a name such as M4.
fn low(s: &Said) -> Said { if s.english().chars().nth(1).is_some_and(|c| c.is_ascii_digit()) { s.clone() } else { s.clone().inside() } }
/// What some faces are called together.
pub fn faces_name(w: &Work, l: &[Face]) -> Said {
    let there: Vec<Said> = l.iter().filter(|f| w.find_face(f).is_some()).map(|f| face_name(w, f).large()).collect();
    if l.is_empty() { return say!("No face yet"); }
    let Some(first) = there.first() else { return say!("A face that is gone") };
    // in an assembly the part says more than the kind of face
    let on: Vec<Said> = l.iter().filter_map(|f| w.find_face(f)).filter(|_| w.benched).map(|(b, _)| w.called(b)).collect();
    if let Some(p) = on.first().filter(|p| on.iter().all(|q| q == *p)) { return if there.len() == 1 { say!("{}, {}", p.clone(), low(first)) } else { say!("{}, {} faces", p.clone(), there.len()) }; }
    if there.len() == 1 { return first.clone(); }
    if there.iter().all(|n| n == first) { say!("{} × {}", there.len(), low(first)) } else { say!("{first} and {} more", there.len() - 1) }
}

impl App {
    /// The page, if it is open for the part that shows.
    pub fn test(&self) -> Option<&Page> { self.test.as_ref().filter(|p| self.here == Some(p.work)) }
    pub fn trial_doc(&self) -> Option<&Trial> { self.test()?; Some(&self.work()?.part.trial) }

    pub fn open_trial(&mut self, asks: Option<Asks>) {
        if self.test().is_none() {
            self.leave_open();
            if self.tool().is_some() { self.leave_tool(true); }
            (self.menu, self.ring, self.find, self.sheet, self.export) = (None, None, None, None, None);
            self.dirty = true;
            if self.work().is_none() { self.tell(say!("Open a part first"), None); return; }
            if self.asm().is_some_and(|a| a.pieces.is_empty()) { self.tell(say!("Put parts into it first"), None); return; }
            self.asm_rests();
            self.show_table(false);
            self.close_picture();
            self.close_paper();
            self.close_flat();
            self.close_print();
            self.close_mill();
            self.close_nest();
            self.close_differ();
            self.close_trial();
            self.close_make();
            self.close_howto();
            self.close_stack();
            let clock = self.clock;
            let t = self.t;
            let Some(w) = self.work_mut() else { return };
            if w.asm.is_none() && w.shown.iter().all(|s| w.part.look(s.solid.id).hide) { self.tell(say!("There is nothing solid to test yet"), None); return; }
            let swing = w.part.trial.asks == Asks::Swing;
            w.film = None;
            w.sel.clear();
            w.scene.mode = Mode::Normal;
            w.paint(t, true);
            self.test = Some(Page { work: w.id, light: None, pick: None, hand: None, swell: None, swing, way: 0, gives: false, all: false, met: None, meeting: None, asked: None, kept: vec![], lacks: vec![], run: None, on: None, which: vec![], low: 0.0, top: 1.0, bend: 0.0, goal: 0.0, since: clock, read: None, inside: false, opened: None, show: Default::default(), lines: None, glass: false });
            (self.left, self.right) = (true, true);
            self.sized();
            self.bench_tick();
        }
        if let Some(k) = asks && self.trial_doc().is_some_and(|t| t.asks != k) { self.trial_asks(k); }
    }
    pub fn close_trial(&mut self) {
        let Some(p) = self.test.take() else { return };
        if let Some(r) = &p.run { r.stop.store(true, Ordering::Relaxed); }
        self.dirty = true;
        let t = self.t;
        if let Some(w) = self.works.iter_mut().find(|w| w.id == p.work) { if p.opened == Some(w.cut) { w.cut.open = false; w.show_cut(); } w.put_aside(vec![]); w.leave_bench(); w.sel.clear(); w.marks.clear(); w.dress(t); w.paint(t, true); w.moved = true; }
    }

    // ---- changing ----
    /// A change that belongs to the gesture that goes on, until `settle`. The shape of the part stays, so nothing is built.
    pub fn trial_change<R>(&mut self, f: impl FnOnce(&mut Trial) -> R) -> Option<R> { let w = self.work_mut()?; w.past.begin(&w.mark()); let r = f(&mut w.part.trial); self.dirty = true; Some(r) }
    pub fn trial_set<R>(&mut self, f: impl FnOnce(&mut Trial) -> R) -> Option<R> { let r = self.trial_change(f); self.settle(); r }
    pub fn trial_asks(&mut self, k: Asks) { if k == Asks::Flow { self.flow_first(); } if let Some(p) = &mut self.test { (p.pick, p.hand, p.gives, p.swing, p.way, p.swell) = (None, None, false, k == Asks::Swing, 0, None); } self.trial_set(|t| t.asks = k); }
    /// Shows one of the ways it swings.
    pub fn trial_way(&mut self, i: usize) { let c = self.clock; if let Some(p) = &mut self.test { (p.way, p.swing, p.since, p.read) = (i, true, c, None); } self.dirty = true; }
    /// Shows how something thin gives way, or the stress again.
    pub fn trial_gives(&mut self, on: bool) { let c = self.clock; if let Some(p) = &mut self.test { (p.gives, p.swing, p.since, p.swell, p.read) = (on, on, c, None, None); } self.dirty = true; }
    /// Everything that a joint lets move counts as one piece: it is asked as it stands.
    pub fn trial_lock(&mut self) {
        let Some(l) = self.test().and_then(|p| p.met.as_ref()).map(|m| m.pairs.clone()) else { return };
        let Some(ask) = self.test().and_then(Page::question).map(|q| q.ask.clone()) else { return };
        let who = |i: usize| (ask.bodies[i].comp, ask.bodies[i].id);
        let n = self.trial_set(|t| { let mut n = 0; for p in l.iter().filter(|p| p.why == Why::Moves) { t.set_touch(who(p.a), who(p.b), Some(How::Glued)); n += 1; } n }).unwrap_or(0);
        if n > 0 { self.tell_done(say!("The joints count as locked")); }
    }
    /// What two bodies do where they touch. None: as it comes by itself.
    pub fn trial_touch(&mut self, a: usize, b: usize, how: Option<How>) {
        let Some(ask) = self.test().and_then(Page::question).map(|q| q.ask.clone()) else { return };
        let (Some(a), Some(b)) = (ask.bodies.get(a), ask.bodies.get(b)) else { return };
        let (a, b) = ((a.comp, a.id), (b.comp, b.id));
        self.trial_set(|t| t.set_touch(a, b, how));
    }
    pub fn trial_look(&mut self, id: Option<u32>) { let t = self.t; if let Some(p) = &mut self.test { (p.pick, p.hand) = (id, None); } if let Some(w) = self.work_mut() { w.sel.clear(); w.paint(t, false); } self.right = true; self.sized(); self.dirty = true; }
    /// The next click on a face adds this. With a face picked it goes there at once.
    pub fn trial_add(&mut self, k: Add) {
        let t = self.t;
        let picked: Vec<Face> = self.work().map_or(vec![], |w| w.sel.iter().filter_map(|p| if let Sel::Face(f) = p.what { Some(f) } else { None }).collect());
        let Some(p) = &mut self.test else { return };
        if p.hand == Some(Hand::Add(k)) { p.hand = None; self.dirty = true; return; }
        (p.pick, p.hand) = (None, Some(Hand::Add(k)));
        if let Some(w) = self.work_mut() { w.sel.clear(); w.paint(t, false); }
        self.right = true;
        self.sized();
        if !picked.is_empty() { self.trial_put(k, picked); }
        // a case with an opening for it says where
        else if k == Add::Fan && let Some((f, size, push)) = self.case_fan() {
            self.trial_put(k, vec![f]);
            if let Some(id) = self.test.as_ref().and_then(|p| p.pick) { self.trial_set(|t| if let Some(m) = t.mouth_mut(id) { (m.size, m.push) = (size, push); }); }
        }
        self.dirty = true;
    }
    fn trial_put(&mut self, k: Add, faces: Vec<Face>) {
        let gone: Vec<u32> = { let Some(w) = self.work() else { return }; let t = &w.part.trial; let lost = |f: &Vec<Face>| f.iter().all(|f| w.find_face(f).is_none()); t.holds.iter().filter(|h| k == Add::Hold && lost(&h.faces)).map(|h| h.id).chain(t.case().into_iter().flat_map(|c| &c.loads).filter(|l| k != Add::Hold && lost(&l.faces)).map(|l| l.id)).collect() };
        let id = self.trial_set(|t| {
            for g in gone { t.remove(g); }
            let id = t.id();
            let load = |push, size| Load { id, faces: faces.clone(), push, size, way: Way::Into, even: false };
            let warm = |kind, size| Warm { id, faces: faces.clone(), kind, size };
            match k {
                Add::Hold => t.holds.push(Hold { id, faces: faces.clone(), grip: Grip::Fixed }),
                Add::Force => t.case_mut().loads.push(load(Push::Force, 100.0)), Add::Pressure => t.case_mut().loads.push(load(Push::Pressure, 0.5)), Add::Twist => t.case_mut().loads.push(load(Push::Twist, 10.0)),
                Add::Heats => t.warms.push(warm(Warmth::Heats, 5.0)), Add::Kept => t.warms.push(warm(Warmth::Kept, 60.0)), Add::Covered => t.warms.push(warm(Warmth::Covered, 0.0)),
                Add::In | Add::Out | Add::Fan => t.flow.mouths.push(crate::air::mouth(id, faces.clone(), k, t.flow.fluid)),
            }
            id
        });
        // what holds a part is seldom one face alone
        if let Some(p) = &mut self.test { p.pick = id; p.hand = id.filter(|_| matches!(k, Add::Hold | Add::Covered)).map(Hand::Faces); }
        self.dirty = true;
    }
    pub fn trial_remove(&mut self, id: u32) { self.trial_look(None); self.trial_set(|t| t.remove(id)); self.tell_done(say!("Taken away")); }
    /// The faces that are like it: made by the same step, such as all holes of a ring, or as wide and as long, such as a hole and its
    /// mirror image, or two holes of the same size.
    pub fn trial_alike(&self, id: u32) -> Vec<Face> {
        let Some(w) = self.work() else { return vec![] };
        let Some(l) = w.part.trial.faces_of(id) else { return vec![] };
        let [f] = &l[..] else { return vec![] };
        // a fan sits in one hole
        if w.part.trial.mouth(id).is_some_and(|m| m.does == app_doc::trial::Does::Fan) { return vec![]; }
        // the walls, slits and bores of a case come from one step and are not alike for that
        let case = w.case_of(f.step).is_some();
        // how wide a bore or a pin is, whether it is a bore, which way it points, and how large its face is
        let round = |g: &Face| {
            let (b, i) = w.find_face(g)?;
            let seen = &w.shown[b].seen;
            let q = seen.faces.get(i)?;
            let Sits::Cylinder { axis, r, .. } = q.sits else { return None };
            let area: f64 = seen.mesh.triangles_of(i as u32).map(|[a, b, c]| (b - a).cross(c - a).norm() / 2.0).sum();
            Some((r, q.hollow, axis, area))
        };
        let own = round(f);
        let like = |g: &Face| own.zip(round(g)).is_some_and(|(a, b)| (a.0 - b.0).abs() < 1e-4 && a.1 == b.1 && a.2.cross(b.2).norm() < 1e-6 && (a.3 - b.3).abs() < 0.02 * a.3);
        w.shown.iter().flat_map(|s| s.solid.faces.iter()).filter(|g| *g != f && g.comp == f.comp && (!case && g.step == f.step && g.side == f.side || like(g))).copied().collect()
    }

    // ---- the pointer and the keys ----
    /// Clicks on the part. True if nothing else may happen with it.
    pub fn trial_on_stage(&mut self, r: &Raw) -> bool {
        if self.test().is_none() || self.tool().is_some() { return false; }
        match r {
            Raw::Move(p, _) => { self.trial_hover(*p); true }
            Raw::Up(d) if d.phase != Phase::Stop && self.grab.is_some_and(|g| !g.moved && !g.tool) => {
                self.grab = None;
                if d.button != 0 { self.still = true; return true; }
                self.trial_click(d.at, d.mods.shift || d.mods.ctrl);
                true
            }
            _ => false,
        }
    }
    fn trial_hover(&mut self, p: Pt) {
        self.at = Some(p);
        self.still = true;
        let t = self.t;
        let Some(w) = self.work_mut() else { return };
        if w.flight.is_some() { return; }
        let now = w.under(p, false, false);
        let key = |u: &Option<crate::work::Under>| u.as_ref().map(|u| (u.body, u.face));
        let other = key(&w.hot) != key(&now);
        let spot = now.as_ref().and_then(|u| Some((u.body, u.at, u.face? as u32)));
        w.hot = now;
        if other { w.paint(t, false); }
        let Some(g) = &mut self.test else { return };
        let read = spot.and_then(|(b, at, f)| { let (a, k, _) = g.on.as_ref()?; if g.bare(a) { return None; } let d = g.seen(a, g.which.iter().position(|w| *w == b)?)?; Some(d.bent.v[nearest(d, at, Some(f))?][0] as f64 * k) });
        if other || read != g.read { g.read = read; self.still = false; }
    }
    fn trial_click(&mut self, at: Pt, more: bool) {
        let t = self.t;
        let Some(p) = self.test() else { return };
        let (hand, pick) = (p.hand, p.pick);
        let Some(w) = self.work() else { return };
        let on = w.under(at, false, false);
        let face = on.as_ref().and_then(|u| if let Sel::Face(f) = u.what { Some(f) } else { None });
        match (hand, face) {
            (Some(Hand::Add(k)), Some(f)) => self.trial_put(k, vec![f]),
            (Some(Hand::Faces(id)), Some(f)) => self.trial_face(id, f),
            (Some(Hand::Keep), Some(f)) => self.light_keep(f),
            (Some(_), None) => {}
            (None, Some(f)) => {
                if let Some(id) = pick.filter(|_| more) { self.trial_face(id, f); return; }
                // a click on what has something on it shows that
                let of = |l: &Vec<Face>| l.iter().any(|g| w.same(&Sel::Face(*g), &Sel::Face(f)));
                let t2 = &w.part.trial;
                let id = if t2.asks == Asks::Flow { t2.flow.mouths.iter().find(|h| of(&h.faces)).map(|h| h.id).or_else(|| t2.warms.iter().find(|h| of(&h.faces)).map(|h| h.id)) } else if t2.asks == Asks::Heat { t2.warms.iter().find(|h| of(&h.faces)).map(|h| h.id) } else { t2.case().and_then(|c| c.loads.iter().find(|l| of(&l.faces)).map(|l| l.id)).or_else(|| t2.holds.iter().find(|h| of(&h.faces)).map(|h| h.id)) };
                if id.is_some() && !more { let id = id.filter(|_| pick != id); self.trial_look(id); return; }
                let new = Picked { what: Sel::Face(f), at: on.map(|u| u.at) };
                if let Some(p) = &mut self.test { p.pick = None; }
                if let Some(w) = self.work_mut() { let new = if !more && w.one().is_some_and(|o| w.same(&o.what, &new.what)) { None } else { Some(new) }; w.pick(new, more); w.paint(t, true); }
                self.right = true;
                self.sized();
            }
            (None, None) => self.trial_look(None),
        }
        self.dirty = true;
    }
    fn trial_face(&mut self, id: u32, f: Face) {
        let Some(w) = self.work() else { return };
        let had = w.part.trial.faces_of(id).and_then(|l| l.iter().position(|g| w.same(&Sel::Face(*g), &Sel::Face(f))));
        self.trial_set(|t| if let Some(l) = t.faces_mut(id) { match had { Some(i) => if l.len() > 1 { l.remove(i); }, None => l.push(f) } });
    }
    /// Keys on this page. `None`: it is a key as everywhere.
    pub fn trial_key(&mut self, k: &str) -> Option<bool> {
        let (pick, hand, list) = { let p = self.test()?; (p.pick, p.hand, Add::list(self.trial_doc()?)) };
        if self.tool().is_some() { return None; }
        if let Some(a) = list.iter().find(|a| a.about().2 == k) { self.trial_add(*a); return Some(true); }
        Some(match k {
            "W" => { self.trial_weakest(); true }
            "L" if self.trial_doc().is_some_and(|t| t.asks == Asks::Strength) => { self.open_lighter(); true }
            "X" => { self.start("section"); true }
            "Enter" if hand.is_some() => { if let Some(p) = &mut self.test { p.hand = None; } self.dirty = true; true }
            "Del" | "Backspace" => { if let Some(id) = pick { self.trial_remove(id); } pick.is_some() }
            "F6" | "Home" | "0" | "?" | "F1" | "Tab" | "N" => return None,
            _ => {
                if k.len() == 1 && k.chars().all(|c| c.is_ascii_digit()) && let Some(id) = pick.filter(|id| self.info(&N::Trial(*id, "size")).is_some()) { let n = N::Trial(id, "size"); let at = crate::num::place("panel", &n); self.type_into(n, at, Some(k.into())); return Some(true); }
                false
            }
        })
    }
    /// Lets go of one thing after another, at last of the page.
    pub fn trial_escape(&mut self) -> bool {
        if self.test().is_none() || self.tool().is_some() { return false; }
        if self.test.as_mut().is_some_and(|p| p.hand.take().is_some()) { self.dirty = true; return true; }
        if self.test().is_some_and(|p| p.pick.is_some()) || self.work().is_some_and(|w| !w.sel.is_empty()) { self.trial_look(None); return true; }
        if self.light().is_some_and(|l| l.going().is_none()) { self.close_lighter(); return true; }
        self.close_trial();
        true
    }
    /// Flies to the hardest or the warmest place.
    pub fn trial_weakest(&mut self) {
        let Some((at, out, body)) = self.trial_peak().and_then(|p| Some((vec(p.at), vec(p.out), self.test()?.body(p.body)))) else { self.tell(say!("The answer is not here yet"), None); return };
        let (now, ms) = (self.clock, self.flight());
        self.dirty = true;
        // a second time brings back what the first one took away
        let was = self.test.as_mut().and_then(|p| p.opened.take());
        let Some(w) = self.work_mut() else { return };
        if was == Some(w.cut) { w.cut.open = false; w.show_cut(); return; }
        if !w.aside.is_empty() { w.put_aside(vec![]); return; }
        // from where it can be seen, a little from the side
        let c = w.scene.cam;
        let e = c.eye(1.0, 1.0, w.bounds()).z;
        let first = (out + e * 0.6 + Vec3::Z * 0.15).normalized().unwrap_or(out);
        let mut opened = None;
        let d = open_from(w, at, out, first, None).or_else(|| {
            // another part covers it: that one steps aside
            let d = open_from(w, at, out, first, Some(body))?;
            let l = in_the_way(w, at, out, d).into_iter().filter(|b| *b != body).collect();
            w.put_aside(l);
            Some(d)
        }).unwrap_or_else(|| {
            // nothing leads there: cut open right through it, along the way out of it, and look at the cut
            let dirs = [Vec3::X, Vec3::Y, Vec3::Z];
            let axis = (0..3).min_by(|a, b| (dirs[*a].dot(out).abs() - 0.1 * dirs[*a].dot(e).abs()).total_cmp(&(dirs[*b].dot(out).abs() - 0.1 * dirs[*b].dot(e).abs()))).unwrap_or(1);
            let n = if dirs[axis].dot(e) < 0.0 { -dirs[axis] } else { dirs[axis] };
            w.cut = Cutting { open: true, axis, at: app_doc::sums::round4(at.dot(dirs[axis])), flip: n.dot(dirs[axis]) > 0.0 };
            w.show_cut();
            opened = Some(w.cut);
            (n + (out - n * out.dot(n)) * 0.25 + Vec3::Z * 0.2).normalized().unwrap_or(n)
        });
        let (yaw, pitch) = c.facing(d);
        let mut to = w.best(yaw, pitch, c.fov);
        (to.t, to.h) = (at, to.h * 0.3);
        w.fly(to, now, ms);
        w.own_view = false;
        if let Some(p) = &mut self.test { (p.read, p.opened) = (None, opened); }
    }
    pub fn trial_peak(&self) -> Option<app_trial::Place> { let p = self.test()?; let (a, _, _) = p.on.as_ref()?; if p.bare(a) { return None; } Some(if let Some(w) = a.flowed.as_ref() { w.warmest?.0 } else if self.trial_doc()?.asks == Asks::Heat { a.warmed.as_ref()?.most.0 } else { a.strain.as_ref()?.peak.place }) }
    /// The knob at the end of an arrow turns the load. It catches on the face and on the axes; with Alt it goes anywhere.
    pub fn trial_turn(&mut self, id: u32, base: Vec3, flip: bool, long: f64, d: Drag) {
        match d.phase {
            Phase::Start => {}
            Phase::Move => {
                let Some(w) = self.work() else { return };
                let Some((was, out)) = self.test().and_then(|p| Some((p.way(id)?.0, vec(p.seat(id)?.out)))) else { return };
                let (e, p) = (w.eye(), w.seen_at(base));
                let q = (d.at - p) * (1.0 / long as f32);
                let (mut x, mut y) = (q.x as f64, -q.y as f64);
                let r = x.hypot(y);
                if r > 1.0 { (x, y) = (x / r, y / r); }
                let was = if flip { -was } else { was };
                let deep = (1.0 - (x * x + y * y).min(1.0)).sqrt() * if was.dot(e.z) < 0.0 { -1.0 } else { 1.0 };
                let mut v = e.x * x + e.y * y + e.z * deep;
                if !d.mods.alt && let Some(c) = [out, -out, Vec3::X, -Vec3::X, Vec3::Y, -Vec3::Y, Vec3::Z, -Vec3::Z].into_iter().find(|c| c.dot(v) > 0.992) { v = c; }
                if flip { v = -v; }
                self.trial_change(|t| if let Some(l) = t.push_mut(id) { l.way = Way::of([v.x, v.y, v.z]); });
            }
            Phase::End => self.settle(),
            Phase::Stop => { if let Some(w) = self.work_mut() && let Some(s) = w.past.cancel() { (w.part, w.sel) = (s.part, s.sel); } self.dirty = true; }
        }
    }

    // ---- numbers ----
    pub fn trial_info(&self, id: u32, k: &str) -> Option<Info> {
        if k.starts_with("lighter ") { return self.light_info(k); }
        let t = &self.work()?.part.trial;
        if let Some(i) = crate::air::info(t, id, k) { return Some(i); }
        let i = |value: f64, kind, min, max, name: Said| Some(Info { value, sign: "", kind, min, max, sum: None, drives: None, name: name.into() });
        match k {
            "size" => if let Some(l) = t.push(id) { match l.push { Push::Force => i(l.size, Kind::Length, 0.0, 1e7, say!("Force")), Push::Pressure => i(l.size, Kind::Length, 0.0, 1e4, say!("Pressure")), Push::Twist => i(l.size, Kind::Length, 0.0, 1e6, say!("Twist")) } }
                else { let w = t.warm(id)?; match w.kind { Warmth::Heats => i(w.size, Kind::Length, -1e5, 1e5, say!("Heat")), Warmth::Kept => i(w.size, Kind::Length, -200.0, 2000.0, say!("Temperature")), Warmth::Covered => None } },
            "turn" | "tilt" => { let d = self.test()?.way(id)?.0; let Way::To([a, b]) = Way::of([d.x, d.y, d.z]) else { return None }; if k == "turn" { i(a, Kind::Angle, -180.0, 180.0, say!("Turned")) } else { i(b, Kind::Angle, -90.0, 90.0, say!("Tilted up")) } }
            "air" => i(t.air, Kind::Length, -100.0, 500.0, say!("Air")), "wind" => i(t.wind, Kind::Length, 0.0, 60.0, say!("Wind")),
            "want" => i(t.want, Kind::Length, 1.0, 50.0, say!("Stronger than needed")),
            "swell" => i(self.test()?.goal, Kind::Length, 0.0, 1e5, say!("Bending shown")),
            "often" => i(t.case()?.often, Kind::Length, 1.0, 1e12, say!("How often")), "shakes" => i(t.shakes, Kind::Length, 0.0, 1e6, say!("Shaken at")),
            "grip" => i(t.grip, Kind::Length, 0.0, 2.0, say!("Friction")), "tight" => i(t.tight, Kind::Length, 1.0, 130.0, say!("Tightened to")),
            "fit" => i(if let How::Fit(m) = t.touches.get(id as usize)?.how { m } else { return None }, Kind::Length, 0.0, 5.0, say!("Too large by")),
            _ => None,
        }
    }
    /// One division of the scale for such a number.
    pub fn trial_step(&self, id: u32, k: &str, v: f64) -> Option<f64> {
        let v = v.abs();
        let t = &self.work()?.part.trial;
        if let Some(s) = crate::air::step(t, id, k, v) { return Some(s); }
        match k {
            "size" => Some(match t.push(id).map(|l| l.push) { Some(Push::Force) => if v < 50.0 { 1.0 } else if v < 500.0 { 5.0 } else if v < 5000.0 { 50.0 } else { 500.0 }, Some(Push::Pressure) => if v < 1.0 { 0.02 } else if v < 10.0 { 0.1 } else { 1.0 }, Some(Push::Twist) => if v < 5.0 { 0.1 } else if v < 100.0 { 0.5 } else { 5.0 }, None => if t.warm(id).is_some_and(|w| w.kind == Warmth::Kept) || v >= 50.0 { 1.0 } else if v < 5.0 { 0.1 } else { 0.5 } }),
            "often" => Some((v * 0.05).max(1.0)), "shakes" => Some(if v < 100.0 { 1.0 } else { 10.0 }), "grip" => Some(0.01), "tight" => Some(1.0), "fit" => Some(0.001),
            "air" => Some(1.0), "wind" | "want" => Some(0.1), "swell" => Some(if v < 10.0 { 0.5 } else if v < 100.0 { 5.0 } else { 50.0 }),
            _ => None,
        }
    }
    pub fn trial_number(&mut self, id: u32, k: &str, v: f64) {
        if k.starts_with("lighter ") { self.light_number(k, v); return; }
        if k == "swell" { if let Some(p) = &mut self.test { p.swell = Some(v); } self.dirty = true; return; }
        let now = self.test().and_then(|p| p.way(id)).map(|w| w.0);
        self.trial_change(|t| if !crate::air::put(t, id, k, v) { match k {
            "size" => { if let Some(l) = t.push_mut(id) { l.size = v; } else if let Some(w) = t.warm_mut(id) { w.size = v; } }
            "turn" | "tilt" => if let (Some(l), Some(d)) = (t.push_mut(id), now) { let Way::To(mut q) = Way::of([d.x, d.y, d.z]) else { return }; q[(k == "tilt") as usize] = v; l.way = Way::To(q); },
            "air" => t.air = v, "wind" => t.wind = v, "want" => t.want = v,
            "often" => t.case_mut().often = v.round().max(1.0), "shakes" => t.shakes = v, "grip" => t.grip = v, "tight" => t.tight = v,
            "fit" => if let Some(q) = t.touches.get_mut(id as usize) { q.how = How::Fit(v); },
            _ => {}
        } });
    }

    // ---- the work ----
    /// Asks what is not known yet and puts what is known on the stage. True while something moves.
    pub fn trial_tick(&mut self) -> bool {
        if self.test().is_none() { return false; }
        self.bench_tick();
        let (t, clock, calm) = (self.t, self.clock, self.calm());
        let hand = self.live.as_ref().is_some_and(|l| l.moving) || self.work().is_some_and(|w| w.past.is_open());
        let ready = self.work().is_some_and(|w| w.have == w.no && !w.quick && !w.pale && (w.asm.is_none() || w.benched)) && !self.worker.building() && (self.asm().is_none() || self.shapes_ready());
        let (Some(w), Some(p)) = (self.here.and_then(|id| self.works.iter_mut().find(|w| w.id == id)), self.test.as_mut()) else { return false };
        if ready {
            let of: Vec<(u64, &'static str, bool)> = w.shown.iter().enumerate().map(|(i, s)| (s.seen.mesh.id, material(w.made_of(i)).id, w.idle(i))).collect();
            if p.asked.as_ref().is_none_or(|a| a.of != of || a.trial != w.part.trial) {
                let l = bodies(w);
                let cases = questions(&w.part.trial, &l, &if w.part.trial.asks == Asks::Flow { crate::air::boards(w) } else { vec![] });
                let tr = &w.part.trial;
                let ask = &cases[0].ask;
                let mut seats = vec![];
                for (id, f) in tr.holds.iter().map(|h| (h.id, &h.faces)).chain(tr.warms.iter().map(|h| (h.id, &h.faces))) { if let Some(s) = ask.seat(f) { seats.push((id, s, vec(s.out), vec![])); } }
                if tr.asks == Asks::Flow { for m in &tr.flow.mouths { if let Some(s) = ask.seat(&m.faces) { let l = crate::air::ways(ask, m); let (on, d) = l.first().copied().unwrap_or((vec(s.on), vec(s.out))); seats.push((m.id, Seat { on: [on.x, on.y, on.z], ..s }, d, l)); } } }
                for l in tr.cases.iter().flat_map(|c| &c.loads) { if let Some(s) = ask.seat(&l.faces) { let d = vec(ask.way(l)); let spots = if l.push == Push::Pressure { spots(w, &l.faces, s.area) } else { vec![] }; seats.push((l.id, s, d, spots)); } }
                p.which = l.which;
                p.asked = Some(Asked { trial: tr.clone(), of, cases, seats });
                w.marks = marks(tr, t);
                w.paint(t, true);
                self.dirty = true;
            }
            // which bodies touch is known before any answer
            if let Some(a) = p.asked.as_ref().filter(|a| !matches!(a.trial.asks, Asks::Heat | Asks::Flow) && a.cases[0].ask.bodies.len() > 1) {
                let key = a.met_key();
                if p.met.as_ref().is_none_or(|m| m.key != key) && p.meeting.as_ref() != Some(&key) {
                    p.meeting = Some(key.clone());
                    let (ask, work) = (a.cases[0].ask.clone(), p.work);
                    self.worker.quiet(move || { let (pairs, bolts) = ask.touching(); move |a: &mut App| if let Some(p) = a.test.as_mut().filter(|p| p.work == work && p.meeting.as_ref() == Some(&key)) { (p.met, p.meeting) = (Some(Met { key, pairs, bolts }), None); a.dirty = true; } });
                }
            } else { p.met = None; }
            // what is missing: for the case that shows first a quick answer, then the fine one, then the others
            let a = p.asked.as_ref();
            let now = p.question().map(|q| q.key.clone());
            let mut want: Vec<(String, bool, Arc<Ask>)> = vec![];
            if let (Some(a), Some(now)) = (a, &now) {
                let open = |q: &&Question| p.lack_of(q).is_none();
                let has = |q: &Question, rough: bool| p.kept.iter().any(|a| a.key == q.key && (rough || !a.rough));
                for mine in [true, false] { if hand && !mine { continue; } for rough in [true, false] { if hand && !rough { continue; } for q in a.cases.iter().filter(open).filter(|q| (q.key == *now) == mine) { if !has(q, rough) { want.push((q.key.clone(), rough, q.ask.clone())); } } } }
            }
            if let Some(r) = &p.run && want.first().is_none_or(|f| (&f.0, f.1) != (&r.key, r.rough)) { r.stop.store(true, Ordering::Relaxed); p.run = None; }
            if p.run.is_none() && let Some((key, rough, ask)) = want.into_iter().next() {
                let (stop, share) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicU32::new(0)));
                p.run = Some(Run { key: key.clone(), rough, stop: stop.clone(), share: share.clone() });
                let work = p.work;
                self.worker.quiet(move || {
                    let r = ask.answer(rough, &mut |s| { share.store((s as f32).to_bits(), Ordering::Relaxed); !stop.load(Ordering::Relaxed) });
                    move |a: &mut App| a.trial_got(work, key, rough, &stop, r)
                });
            }
        } else if let Some(r) = p.run.take() { r.stop.store(true, Ordering::Relaxed); }
        self.trial_show(hand, clock, calm)
    }
    fn trial_got(&mut self, work: u32, key: String, rough: bool, stop: &Arc<AtomicBool>, r: Result<Answer, Lack>) {
        let Some(p) = self.test.as_mut().filter(|p| p.work == work) else { return };
        if p.run.as_ref().is_some_and(|q| Arc::ptr_eq(&q.stop, stop)) { p.run = None; }
        self.dirty = true;
        match r {
            Ok(a) => {
                if !rough { p.kept.retain(|a| a.key != key); }
                p.kept.push(Arc::new(a));
                // answers for directions passed on the way are let go again
                let used: Vec<String> = p.questions().iter().map(|q| q.key.clone()).collect();
                while p.kept.len() > 24 { let i = p.kept.iter().position(|a| !used.contains(&a.key)).unwrap_or(0); p.kept.remove(i); }
            }
            Err(Lack::Stopped) => {}
            Err(l) => { p.lacks.retain(|q| q.0 != key); p.lacks.push((key, l)); if p.lacks.len() > 24 { p.lacks.remove(0); } }
        }
    }
    /// Colours and bending for the answer that shows. While a new one is worked out, the one before stays.
    fn trial_show(&mut self, hand: bool, clock: f64, calm: bool) -> bool {
        let t = self.t;
        let (Some(w), Some(p)) = (self.here.and_then(|id| self.works.iter_mut().find(|w| w.id == id)), self.test.as_mut()) else { return false };
        let found = p.question().and_then(|q| if p.lack_of(q).is_some() { None } else { Some((p.answer_to(q).cloned(), q.ask.times())) });
        // it can only be shown on the shape it was worked out for
        let (way, gives) = (p.way, p.gives);
        let fits = |a: &Answer, which: &[usize]| shape(a, way, gives).iter().enumerate().all(|(i, d)| d.as_ref().is_none_or(|d| which.get(i).and_then(|b| w.shown.get(*b)).is_some_and(|s| { let (a, b) = (&s.seen.mesh, &d.mesh); a.faces == b.faces && a.edges.len() == b.edges.len() && a.bounds.min.dist(b.bounds.min) + a.bounds.max.dist(b.bounds.max) < 1e-3 })));
        let on = match found { None => None, Some((Some(a), k)) => Some((a, k, true)), Some((None, _)) => p.on.take().map(|o| (o.0, o.1, false)) }.filter(|o| fits(&o.0, &p.which));
        let new = match (&p.on, &on) { (Some(a), Some(b)) => !Arc::ptr_eq(&a.0, &b.0), (a, b) => a.is_some() != b.is_some() };
        if p.on.is_none() && on.is_some() && new { p.since = clock; }
        p.on = on;
        if new { p.inside = p.on.as_ref().and_then(|(a, _, _)| a.strain.as_ref().filter(|_| !p.bare(a))).is_some_and(|s| { let (at, out) = (vec(s.peak.place.at), vec(s.peak.place.out)); open_from(w, at, out, out, None).is_none() }); }
        if let Some((a, k, _)) = &p.on {
            if let Some(f) = &a.flowed { let (l, t) = p.flow_span(f); (p.low, p.top, p.bend) = (l, t, 0.0); }
            else if let (Asks::Heat, Some(h)) = (w.part.trial.asks, &a.warmed) { (p.low, p.top, p.bend) = (h.least.1, h.most.1.max(h.least.1 + 2.0), 0.0); }
            else if p.bare(a) {
                // a shape without a size: its largest movement is 1 mm there
                let goal = p.swell.unwrap_or_else(|| nice_near(0.06 * w.bounds().size().norm()));
                let sway = if p.swing && !calm { ((clock - p.since) / 900.0 * std::f64::consts::PI).sin() } else { 1.0 };
                (p.low, p.top, p.goal) = (0.0, *k, goal);
                p.bend = if w.cut.open { 0.0 } else { goal * sway / k };
            }
            else if let Some(s) = &a.strain {
                let (most, far) = (s.peak.stress * k, s.far.1 * k);
                // under the hand the colours keep still
                let top = if hand && most <= p.top && most > p.top * 0.5 { p.top } else { let n = nice_up(most); if n > s.limit * 0.7 && most < s.limit * 1.6 { s.limit.max(1e-9) } else { n } };
                let size = w.bounds().size().norm();
                let goal = p.swell.unwrap_or_else(|| if far > 0.0 { nice_near(0.07 * size / far).clamp(1.0, 5000.0) } else { 0.0 });
                let grow = if calm { 1.0 } else { let q = ((clock - p.since) / 500.0).clamp(0.0, 1.0); q * q * (3.0 - 2.0 * q) };
                let sway = if p.swing && !calm { 0.5 - 0.5 * ((clock - p.since) / 1400.0 * std::f64::consts::PI).cos() } else { grow };
                (p.low, p.top, p.goal) = (0.0, top, goal);
                p.bend = if w.cut.open { 0.0 } else { goal * sway };
            }
        }
        if crate::air::show(w, p, t) { w.moved = true; self.dirty = true; }
        let mut again = false;
        for b in 0..w.shown.len().min(w.scene.items.len()) {
            let d = p.on.as_ref().and_then(|o| p.seen(&o.0, p.which.iter().position(|w| *w == b)?));
            let plain = p.show == crate::air::Show::Speed && p.on.as_ref().is_some_and(|o| o.0.flowed.is_some());
            let mesh = d.map_or(&w.shown[b].seen.mesh, |d| &d.mesh).clone();
            let i = &mut w.scene.items[b];
            if i.mesh.id != mesh.id { i.set_mesh(mesh); again = true; }
            let k = p.on.as_ref().map_or(1.0, |o| o.1);
            let to = d.map_or((Mode::Normal, 0.0, 0.0, 1.0), |_| if plain { (Mode::Normal, 0.0, 0.0, 1.0) } else { (Mode::Values, (p.bend * k) as f32, (p.low / k) as f32, (p.top / k) as f32) });
            if i.bent.as_ref().map(|b| b.id) != d.map(|d| d.bent.id) || (i.mode, i.swell, i.low, i.top) != to { i.bent = d.map(|d| d.bent.clone()); (i.mode, i.swell, i.low, i.top) = to; w.moved = true; self.dirty = true; }
        }
        if again { w.paint(t, true); }
        let moves = p.on.is_some() && !matches!(w.part.trial.asks, Asks::Heat | Asks::Flow) && !calm && (p.swing && !w.cut.open || clock - p.since < 500.0);
        if p.run.is_some() { self.dirty = true; }
        moves
    }
    /// What the command `--test` prints for what is open, a part or an assembly.
    pub fn trial_report(&mut self) -> Result<String, String> {
        let t = self.t;
        let bench = match self.asm() { Some(a) if self.test().is_none() => Some(self.bench_of(a, (&[], &[]))), _ => None };
        let had = self.test().map_or(vec![], |p| p.kept.clone());
        let w = self.work_mut().ok_or(say!("no part is open"))?;
        let Some((shown, bench)) = bench else { return Ok(report(w, &had)) };
        (w.shown, w.bench, w.benched) = (shown, bench, true);
        let s = report(w, &had);
        w.leave_bench();
        w.dress(t);
        w.paint(t, true);
        Ok(s)
    }
    /// The next look while something is worked out: the bar goes on.
    pub fn trial_wake(&self) -> Option<f64> { self.test()?.run.as_ref().map(|_| self.clock + 60.0).or_else(|| self.light_wake()) }
    /// Whether the last answer is still to come.
    pub fn trial_busy(&self) -> bool { !self.stuck() && self.test().is_some_and(|p| p.run.is_some() || p.meeting.is_some() || p.asked.as_ref().is_none_or(|a| self.work().is_some_and(|w| a.trial != w.part.trial))) }
}
/// Some places all over faces, for the arrows of a pressure.
fn spots(w: &Work, l: &[Face], area: f64) -> Vec<(Vec3, Vec3)> {
    let mut out: Vec<(Vec3, Vec3)> = vec![];
    let apart = (area / 8.0).sqrt();
    for (b, f) in l.iter().filter_map(|f| w.find_face(f)) {
        let m = &w.shown[b].seen.mesh;
        for t in (0..m.tri.len()).filter(|t| m.face_of(*t) as usize == f) {
            let c = m.tri[t].map(|i| { let v = m.v[i as usize]; (Vec3::new(v[0] as f64, v[1] as f64, v[2] as f64), Vec3::new(v[3] as f64, v[4] as f64, v[5] as f64)) });
            for (x, y) in [(1.0 / 3.0, 1.0 / 3.0), (0.6, 0.2), (0.2, 0.6), (0.2, 0.2)] { let mix = |g: fn(&(Vec3, Vec3)) -> Vec3| g(&c[0]) * (1.0 - x - y) + g(&c[1]) * x + g(&c[2]) * y; let q = mix(|c| c.0); if out.len() < 14 && out.iter().all(|o| o.0.dist(q) > apart) { out.push((q, mix(|c| c.1).normalized().unwrap_or(Vec3::Z))); } }
        }
    }
    out
}
/// Teal is what holds, orange is where something pushes or warms.
fn marks(tr: &Trial, t: crate::theme::T) -> Vec<(Sel, Color, f32, f32)> {
    let mut l = vec![];
    if tr.asks == Asks::Flow { for m in &tr.flow.mouths { for f in &m.faces { l.push((Sel::Face(*f), t.blue, 0.0, 1.0)); } } }
    if tr.asks == Asks::Swing && !tr.loaded { for h in &tr.holds { for f in &h.faces { l.push((Sel::Face(*f), t.teal, 0.9, 1.0)); } } return l; }
    if matches!(tr.asks, Asks::Heat | Asks::Flow) { for h in &tr.warms { for f in &h.faces { l.push((Sel::Face(*f), if h.kind == Warmth::Covered { t.ink3 } else { t.orange }, if h.kind == Warmth::Covered { 0.6 } else { 0.0 }, 1.0)); } } return l; }
    for h in &tr.holds { for f in &h.faces { l.push((Sel::Face(*f), t.teal, 0.9, 1.0)); } }
    for h in tr.case().into_iter().flat_map(|c| &c.loads) { for f in &h.faces { l.push((Sel::Face(*f), t.orange, 0.0, 1.0)); } }
    l
}
/// Where the words beside an arrow stand.
pub fn beside(d: Pt) -> Pt { pt(if d.x < 0.0 { -26.0 } else { 26.0 }, if d.y > 0.0 { 22.0 } else { -22.0 }) }
