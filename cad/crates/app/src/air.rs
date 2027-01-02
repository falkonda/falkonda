//! Air and water on the page of `trial.rs`: around a part, through it, or through a case with a board inside. What is asked, what is
//! told about the answer, and the lines of the flow on the stage.
use crate::app::App;
use crate::kit::{fmt, wide};
use crate::num::Info;
use crate::trial::{Add, Mood, Page, Question, Verdict, about3, degrees, newton};
use crate::work::{Work, vec};
use app_doc::case::Board;
use app_doc::steps::Kind;
use app_doc::trial::{Chip, Does, Flow, Fluid, Mouth, Place, Trial, Warmth};
use app_stage::{Item, Mode};
use app_trial::{Answer, Ask, Drawn, Flowed, Lack, Stood};
use ecad_say::{Said, say};
use kern_math::Vec3;

/// What the colours stand for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Show { #[default] Speed, Pressure, Warmth }
/// What can be picked in the tools for each place.
pub fn adds(p: Place) -> &'static [Add] { match p { Place::Around => &[Add::Heats, Add::Kept], Place::Through => &[Add::In, Add::Out, Add::Heats, Add::Kept], Place::Case => &[Add::Fan, Add::Heats, Add::Kept] } }
pub fn mouth(id: u32, faces: Vec<app_doc::Face>, k: Add, fluid: Fluid) -> Mouth {
    let does = match k { Add::Fan => Does::Fan, Add::Out => Does::Out, _ => Does::In };
    Mouth { id, faces, does, size: match (does, fluid) { (Does::Fan, Fluid::Air) => FANS[2].1, (_, Fluid::Air) => 10.0, _ => 1.0 }, push: if does == Does::Fan { FANS[2].2 } else { 0.0 }, inward: false }
}
/// Usual fans at full speed: the name, m³/h with nothing in the way, the most Pa, how wide.
pub const FANS: [(&str, f64, f64, f64); 7] = [("25 mm", 4.0, 25.0, 25.0), ("30 mm", 7.0, 30.0, 30.0), ("40 mm", 12.0, 35.0, 40.0), ("50 mm", 20.0, 35.0, 50.0), ("60 mm", 30.0, 35.0, 60.0), ("80 mm", 55.0, 25.0, 80.0), ("120 mm", 95.0, 20.0, 120.0)];

/// The boards as they stand in the cases of a part.
pub fn boards(w: &Work) -> Vec<Stood> { w.cases().filter_map(|(step, c)| { let (_, f) = w.fit_of(step)?; Some(Stood { step, board: c.board.clone(), at: [f.off[0], f.off[1], f.top] }) }).collect() }
/// What a part of a board is called, and what it is.
pub fn chip_name(w: &Work, c: &Chip) -> Option<(Said, Said)> { let t = w.case_of(c.step)?.board.thing(c.no)?; Some((Said::name(t.id.clone()), Said::known(t.name.clone()))) }
/// The parts of a board, the largest first.
pub fn chips(b: &Board) -> Vec<&app_doc::case::Thing> {
    let size = |t: &app_doc::case::Thing| t.above.or(t.below).map_or(0.0, |r| (r[2] - r[0]) * (r[3] - r[1]));
    let first = |t: &app_doc::case::Thing| t.id.starts_with('U') || t.id.starts_with("IC") || t.id.starts_with('Q');
    let mut l: Vec<_> = b.things.iter().filter(|t| size(t) > 1.0).collect();
    l.sort_by(|a, b| first(b).cmp(&first(a)).then(size(b).total_cmp(&size(a))));
    l
}

// ---- words ----
pub fn speed(v: f64) -> Said { say!("{} m/s", fmt(about3(v), if v < 0.1 { 3 } else if v < 10.0 { 2 } else { 1 })) }
pub fn pascal(v: f64) -> Said { if v.abs() >= 1e5 { say!("{} bar", fmt(v / 1e5, 2)) } else if v.abs() >= 1000.0 { say!("{} mbar", fmt(v / 100.0, 1)) } else { say!("{} Pa", fmt(about3(v), if v.abs() < 1.0 { 3 } else if v.abs() < 100.0 { 2 } else { 0 })) } }
pub fn amount(v: f64, f: Fluid) -> Said { let v = fmt(about3(v), 2); match f { Fluid::Air => say!("{v} m³/h"), Fluid::Water => say!("{v} l/min") } }
fn force(v: f64) -> Said { if v < 0.001 { say!("{} mN", fmt(v * 1000.0, 3)) } else if v < 1.0 { say!("{} N", fmt(about3(v), 4)) } else { newton(v) } }
pub fn share(v: f64) -> Said { say!("{} %", fmt((v * 100.0).max(1.0), 0)) }
/// How the chips are called that the answer is about.
fn hottest<'a>(q: &'a Question, f: &Flowed) -> Option<(&'a str, f64)> {
    let (id, c) = *f.chips.iter().max_by(|a, b| a.1.total_cmp(&b.1))?;
    let x = q.ask.trial.chip(id)?;
    Some((&q.ask.boards.iter().find(|b| b.step == x.step)?.board.thing(x.no)?.id, c))
}

pub fn verdict(q: &Question, a: &Answer, f: &Flowed) -> Verdict {
    let w = &q.ask.trial.flow;
    let gets = |c: f64| if a.rough { say!("Gets about {} warm.", degrees(c)) } else { say!("Gets {} warm.", degrees(c)) };
    if let Some((_, c, soft)) = f.weak && c > soft {
        let head = match (w.place == Place::Case, a.rough) { (true, true) => say!("The case gets about {} warm.", degrees(c)), (true, false) => say!("The case gets {} warm.", degrees(c)), _ => gets(c) };
        return Verdict { mood: Mood::Bad, head, text: say!("Too hot: its material gets noticeably weaker from {} on.", degrees(soft)) };
    }
    if let Some((name, c)) = hottest(q, f) {
        let head = if a.rough { say!("{name} gets about {} warm.", degrees(c)) } else { say!("{name} gets {} warm.", degrees(c)) };
        return if c > 125.0 { Verdict { mood: Mood::Bad, head, text: say!("Too hot for nearly every chip. It needs more air, or a cooler.") } }
            else if c > 85.0 { Verdict { mood: Mood::Warn, head, text: say!("Ordinary parts stand 85 °C, some stand 125 °C. Look into its data sheet.") } }
            else { Verdict { mood: Mood::Good, head, text: say!("Ordinary parts stand up to 85 °C.") } };
    }
    if w.place == Place::Case || w.place == Place::Around && f.drag.is_none() {
        if let Some((_, c)) = f.warmest { return Verdict { mood: if c > 60.0 { Mood::Warn } else { Mood::Good }, head: gets(c), text: if c > 60.0 { say!("The material stands it, but it is too hot to touch.") } else { say!("The material stands that easily.") } }; }
        let all = amount(f.mouths.iter().map(|m| m.1).sum(), w.fluid);
        let free: f64 = w.mouths.iter().filter(|m| f.mouths.iter().any(|q| q.0 == m.id)).map(|m| m.size).sum();
        return Verdict { mood: Mood::None, head: if a.rough { say!("About {all} go through.") } else { say!("{all} go through.") }, text: say!("With nothing in its way the fan would move {}.", amount(free, w.fluid)) };
    }
    if let Some(p) = f.fall { return Verdict { mood: Mood::None, head: if a.rough { say!("It takes about {}.", pascal(p)) } else { say!("It takes {}.", pascal(p)) }, text: say!("So much pressure pushes {} through.", amount(f.mouths.iter().filter(|m| w.mouths.iter().any(|q| q.id == m.0 && q.does == Does::In)).map(|m| m.1).sum(), w.fluid)) }; }
    let Some(d) = f.drag else { return Verdict { mood: Mood::None, head: say!("No answer"), text: Said::default() } };
    let warm = f.warmest.map(|w| if a.rough { say!("It gets about {} warm.", degrees(w.1)) } else { say!("It gets {} warm.", degrees(w.1)) });
    let like = d.along / 9.81 * 1000.0;
    Verdict { mood: Mood::None, head: if a.rough { say!("Pushed with about {}.", force(d.along)) } else { say!("Pushed with {}.", force(d.along)) }, text: say!("That is like the weight of {}.", if like < 1.0 { say!("{} g", fmt(like, 3)) } else { crate::kit::grams(like) }).then(warm.unwrap_or_default(), " ") }
}
pub fn rows(q: &Question, f: &Flowed) -> Vec<(Said, Said)> {
    let w = &q.ask.trial.flow;
    let mut l: Vec<(Said, Said)> = vec![];
    let mut put = |a: Said, b: Said| l.push((a, b));
    if let Some(d) = f.drag {
        put(say!("Pushes along the flow"), force(d.along));
        put(say!("Pushes to the side"), if d.across < 0.03 * d.along { say!("hardly") } else { force(d.across) });
        put(say!("Drag coefficient, cd"), Said::measure(fmt(d.cd, 2)));
        put(say!("Seen from the front"), say!("{} cm²", fmt(about3(d.front * 1e4), 2)));
    }
    for (id, c) in &f.chips { if let Some(x) = q.ask.trial.chip(*id) && let Some(t) = q.ask.boards.iter().find(|b| b.step == x.step).and_then(|b| b.board.thing(x.no)) { put(Said::name(t.id.clone()), degrees(*c)); } }
    if let Some(s) = f.skins { put(if f.chips.is_empty() { say!("Warmest") } else { say!("Case, warmest") }, degrees(s.1)); }
    if let Some(g) = f.gives { put(say!("Heat it gives away"), say!("{} W", fmt(g, 2))); }
    for (id, much, pa, c) in &f.mouths {
        let Some(m) = w.mouths.iter().find(|m| m.id == *id) else { continue };
        match m.does {
            Does::In => {}
            Does::Out => { if w.mouths.iter().filter(|m| m.does == Does::Out).count() > 1 { put(say!("Gets out"), amount(*much, w.fluid)); } if let Some(c) = c { put(say!("Comes out at"), degrees(*c)); } }
            Does::Fan => { put(say!("The fan moves"), amount(*much, w.fluid)); put(say!("The fan pushes against"), pascal(*pa)); if let Some(c) = c.filter(|_| !m.inward) { put(say!("The air leaves at"), degrees(c)); } }
        }
    }
    if let Some(p) = f.fall { put(say!("Pressure lost on the way"), pascal(p)); let all: f64 = f.mouths.iter().filter(|m| w.mouths.iter().any(|q| q.id == m.0 && q.does == Does::In)).map(|m| m.1).sum(); let m3 = all / if w.fluid == Fluid::Air { 3600.0 } else { 60_000.0 }; put(say!("A pump needs at least"), say!("{} W", fmt(about3(p * m3), 4))); }
    put(say!("Fastest"), speed(f.fastest));
    put(say!("Reynolds number"), Said::measure(wide(about3(f.re))));
    l
}
/// What is missing, why, and what to do about it.
pub fn missing(l: &Lack, place: Place) -> Option<(Said, Said, Option<(Said, Add)>)> {
    Some(match l {
        Lack::Still => match place { Place::Case => (say!("Nothing moves the air yet"), say!("Add a fan, or say which part gets warm. Warm air rises and leaves by itself."), Some((say!("Add a fan"), Add::Fan))), _ => (say!("Nothing moves yet"), say!("Say on the left how fast it comes."), None) },
        Lack::NoIn => (say!("Where does it come in?"), say!("Click the hole it comes in through, and say how much."), Some((say!("Pick the way in"), Add::In))),
        Lack::NoOut => (say!("Where does it get out?"), say!("Click the hole it leaves through."), Some((say!("Pick the way out"), Add::Out))),
        Lack::GoneMouth => (say!("An opening is gone"), say!("The part was changed and no longer has the hole. Take it away on the left and pick the new one."), None),
        Lack::NoHole(_) => (say!("There is no hole there"), say!("Click the inside of the hole itself, or the flat face that it is cut into. It has to go all the way through the wall."), None),
        Lack::Leaks(_) => (say!("It is not closed"), say!("There is one more way out, where the red dot is. Close it, or pick it as a way out, too."), None),
        Lack::Blocked => (say!("Nothing gets through"), say!("There is no way from one opening to the other. The hole may be thinner than the cells it is looked at with: try it finer."), None),
        Lack::Sound(_) => (say!("Too fast for this"), say!("Above a third of the speed of sound air gets squeezed together and shock waves begin. That is not worked out here. Up to about 100 m/s in air it is."), None),
        _ => return None,
    })
}
pub fn trust(q: &Question, a: &Answer, f: &Flowed) -> Vec<Said> {
    let w = &q.ask.trial.flow;
    if a.rough { return vec![say!("A rough first answer. The fine one is on its way.")]; }
    let mut l = vec![say!("An estimate: up to {} more or less.", share(f.unsure)), say!("Worked out in {} cells, the smallest {} mm. With a quarter of them it came out {} different.", wide(a.cells as f64), fmt(a.size, 2), share(f.coarse))];
    if f.whirls { l.push(say!("It whirls and never comes to rest. The numbers are the mean, the lines are the mean way.")); }
    if let Some(o) = f.out && !(0.9..1.1).contains(&o) { l.push(say!("{} of the heat had found its way out when it stopped counting, so it may still get a little warmer.", share(o))); }
    if !q.ask.boards.is_empty() { l.push(say!("The parts of the board count as plain blocks, and the board as one with copper on two sides. A cooler or vias under a part help more than it shows.")); }
    if q.ask.trial.warms.iter().any(|w| w.kind == Warmth::Kept) { l.push(say!("A body that is kept at a temperature has it everywhere.")); }
    if w.place == Place::Around { l.push(say!("It hangs free in the flow, with no ground and nothing beside it. It does not bend.")); } else if w.place == Place::Case { l.push(say!("Dust, a grille in front of the fan and cables are not in it. They take some of the air away.")); }
    l.push(say!("Sound, shock waves, bubbles and things that move in the flow are not looked at."));
    l.push(say!("It is no promise. Where it matters, measure it."));
    l
}
/// Where the most heat is, if it is warm at all.
pub fn peak(a: &Answer) -> Option<app_trial::Place> { a.flowed.as_ref()?.warmest.map(|w| w.0) }

// ---- numbers ----
pub fn info(t: &Trial, id: u32, k: &str) -> Option<Info> {
    let i = |value: f64, kind, min, max, name: Said| Some(Info { value, sign: "", kind, min, max, sum: None, drives: None, name });
    match k {
        "size" => if let Some(m) = t.mouth(id) { if m.does == Does::Out { None } else { i(m.size, Kind::Length, 0.0, 1e6, if m.does == Does::Fan { say!("Fan") } else { say!("Comes in") }) } } else { i(t.chip(id)?.size, Kind::Length, 0.0, 1e4, say!("Heat")) },
        "push" => i(t.mouth(id)?.push, Kind::Length, 0.0, 1e5, say!("Most pressure")),
        "flow speed" => i(t.flow.speed, Kind::Length, 0.0, 1000.0, say!("Speed")),
        "flow turn" => i(t.flow.way[0], Kind::Angle, -180.0, 180.0, say!("Turned")), "flow tilt" => i(t.flow.way[1], Kind::Angle, -90.0, 90.0, say!("Tilted up")),
        _ => None,
    }
}
/// One division of the scale.
pub fn step(t: &Trial, id: u32, k: &str, v: f64) -> Option<f64> { match k { "size" if t.mouth(id).is_some() || t.chip(id).is_some() => Some(if v < 5.0 { 0.1 } else if v < 50.0 { 0.5 } else { 5.0 }), "push" => Some(1.0), "flow speed" => Some(if v < 5.0 { 0.1 } else if v < 30.0 { 0.5 } else { 1.0 }), _ => None } }
pub fn put(t: &mut Trial, id: u32, k: &str, v: f64) -> bool {
    match k {
        "size" => if let Some(m) = t.mouth_mut(id) { m.size = v; } else if let Some(c) = t.chip_mut(id) { c.size = v; } else { return false },
        "push" => if let Some(m) = t.mouth_mut(id) { m.push = v; },
        "flow speed" => t.flow.speed = v, "flow turn" => t.flow.way[0] = v, "flow tilt" => t.flow.way[1] = v,
        _ => return false,
    }
    true
}

// ---- the stage ----
/// Openings as they show: the middle of each hole, and the way the fluid goes there.
pub fn ways(ask: &Ask, m: &Mouth) -> Vec<(Vec3, Vec3)> {
    let inn = match m.does { Does::In => true, Does::Out => false, Does::Fan => m.inward };
    ask.rims(m).into_iter().map(|(l, out)| { let n = l.len().max(1) as f64; let c = l.iter().fold(Vec3::ZERO, |a, p| a + vec(*p)) * (1.0 / n); (c, if inn { -vec(out) } else { vec(out) }) }).collect()
}
/// Lines of slow air begin in a lighter blue, or nobody sees them on a dark ground: so far below nothing the colours begin.
pub const PALE: f32 = 0.16;
impl Page {
    /// The bodies as they show now.
    pub fn seen<'a>(&self, a: &'a Answer, i: usize) -> Option<&'a Drawn> { match &a.flowed { Some(f) if self.show == Show::Pressure || self.show == Show::Warmth && f.skins.is_none() => f.pressed.get(i)?.as_ref(), _ => a.drawn.get(i)?.as_ref() } }
    /// Where the colours begin and end.
    pub fn flow_span(&self, f: &Flowed) -> (f64, f64) {
        match self.show {
            Show::Speed => (0.0, f.fastest.max(1e-6)),
            Show::Warmth if let Some((a, b)) = f.skins => (a, b.max(a + 2.0)),
            _ => { let (a, b) = f.press; (a, b.max(a + 1e-6)) }
        }
    }
    pub fn flow_says(&self, f: &Flowed, v: f64) -> Said { match self.show { Show::Speed => speed(v), Show::Warmth if f.skins.is_some() => degrees(v), _ => pascal(v) } }
}
/// Puts the lines of the flow on the stage and lets one look into what it goes through. True if something changed.
pub fn show(w: &mut Work, p: &mut Page, t: crate::theme::T) -> bool {
    let f = p.on.as_ref().and_then(|o| o.0.flowed.as_ref());
    let lines = f.and_then(|f| f.lines.as_ref());
    let glass = p.show == Show::Speed && w.part.trial.asks == app_doc::trial::Asks::Flow && w.part.trial.flow.place != Place::Around;
    let mut new = false;
    if p.glass && !glass { w.dress(t); w.paint(t, true); new = true; }
    // it is worked out with the lid on
    if glass && !p.glass && w.open { w.open = false; new = true; }
    p.glass = glass;
    let n = w.shown.len();
    if glass { for i in w.scene.items.iter_mut().take(n) { if i.alpha_goal > 0.25 { (i.alpha, i.alpha_goal) = (0.16, 0.16); new = true; } } }
    let had = w.scene.items.iter().skip(n).position(|i| Some(i.mesh.id) == p.lines).map(|i| i + n);
    if p.lines != lines.map(|l| l.mesh.id) || had.is_none() {
        if let Some(i) = had { w.scene.items.remove(i); new = true; }
        p.lines = lines.map(|l| l.mesh.id);
        if let Some(l) = lines { w.scene.items.push(Item { ghost: true, show_edges: false, cap: false, shadow: false, bent: Some(l.bent.clone()), ..Item::new(l.mesh.clone()) }); new = true; }
    }
    if let (Some(f), Some(i)) = (f, w.scene.items.iter_mut().skip(n).find(|i| Some(i.mesh.id) == p.lines)) {
        // on the coloured part they would only be in the way
        let to = (Mode::Values, -PALE * f.fastest as f32, f.fastest as f32, p.show == Show::Speed);
        if (i.mode, i.low, i.top, i.visible) != to { (i.mode, i.low, i.top, i.visible) = to; new = true; }
    }
    new
}

impl App {
    /// The first time: a case with a board inside is asked about its inside, everything else stands in the wind.
    pub fn flow_first(&mut self) {
        let Some(w) = self.work() else { return };
        if w.part.trial.flow != Flow::default() || w.cases().next().is_none() { return; }
        self.trial_change(|t| t.flow.place = Place::Case);
    }
    /// The next opening for a fan that the case itself has and nobody uses yet: its face, and the usual fan of that size.
    pub fn case_fan(&self) -> Option<(app_doc::Face, f64, f64)> {
        let w = self.work()?;
        let used = |f: &app_doc::Face| w.part.trial.flow.mouths.iter().any(|m| m.faces.contains(f));
        w.cases().filter_map(|(step, _)| Some((step, w.fit_of(step)?.1.fan?))).find_map(|(step, b)| {
            let f = w.shown.iter().flat_map(|s| s.solid.faces.iter()).find(|f| f.step == step && f.copy == app_case::FAN && matches!(f.side, app_doc::names::Side::Wall(_)) && !used(f))?;
            let (_, q, p, _) = FANS.iter().min_by(|x, y| (x.3 - b.size).abs().total_cmp(&(y.3 - b.size).abs()))?;
            Some((*f, *q, *p))
        })
    }
    /// From the card of a case: what the air in it does.
    pub fn case_air(&mut self) { self.open_trial(Some(app_doc::trial::Asks::Flow)); if self.test().is_some() { self.trial_set(|t| t.flow.place = Place::Case); } }
    pub fn flow_chip(&mut self, step: u32, no: u32) {
        let id = self.trial_set(|t| if let Some(c) = t.flow.chips.iter().find(|c| c.step == step && c.no == no) { c.id } else { let id = t.id(); t.flow.chips.push(Chip { id, step, no, size: 1.0 }); id });
        self.trial_look(id);
    }
    pub fn flow_show(&mut self, s: Show) { if let Some(p) = &mut self.test { (p.show, p.read) = (s, None); } self.dirty = true; }
}
