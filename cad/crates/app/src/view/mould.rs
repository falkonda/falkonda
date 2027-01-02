//! The card of a mould: what is known of it, which way it opens, how it is filled, and what was chosen for it.
use super::V;
use super::tool::{set, small_num};
use crate::app::App;
use crate::kit::*;
use crate::num::doc;
use crate::theme::*;
use crate::work::Work;
use app_doc::Step;
use app_doc::mould::{Cast, Mould, Toward, plastic};
use app_doc::steps::{Does, Key, Num};
use app_engine::Molded;
use app_make::{RESINS, resin};
use app_ui::el::{Side, To, col, row};
use ecad_say::{Said, say};
use kern_math::Vec3;

fn put(f: impl Fn(&mut Mould) + 'static) -> Act { set(move |d| if let Does::Mould(q) = d { f(q); }) }
/// A direction in words, as it is seen from the front.
pub fn side(d: Vec3) -> Said {
    let near = Toward::SIDES.iter().map(|t| (t, t.way().unwrap_or_default())).max_by(|a, b| { let k = |w: [f64; 3]| d.dot(Vec3::new(w[0], w[1], w[2])); k(a.1).total_cmp(&k(b.1)) });
    near.filter(|(_, w)| d.dot(Vec3::new(w[0], w[1], w[2])) > 0.999).map_or(say!("at an angle"), |n| match n.0 { Toward::Up => say!("up", as "where a piece goes"), Toward::Down => say!("down", as "where a piece goes"), Toward::Front => say!("to the front"), Toward::Back => say!("to the back"), Toward::Left => say!("to the left"), _ => say!("to the right") })
}
fn toward(t: T, key: &'static str, now: &Toward, f: impl Fn(&mut Mould, Toward) + Clone + 'static) -> El {
    let one = |w: Toward| { let (f, on) = (f.clone(), *now == w); let to = w.clone(); let e = chip(t, None, w.name(), put(move |q| f(q, to.clone()))).id((key, String::from(w.name().english()))); if on { e.fill(t.blue_soft).ink(t.blue_ink) } else { e } };
    row().wrap().gap(5.0).kid(one(Toward::Best)).kids(Toward::SIDES.map(one))
}

pub fn fields(v: &V<'_>, w: &Work, s: &Step, q: &Mould, of: El) -> El {
    let t = v.t;
    let n = |k: &'static str| doc(s.id, Key::new(k));
    let small_say = |s: Said| para(s, size(13.0), t.ink3).margin(6.0, 0.0, 0.0, 0.0);
    let info = w.mould_of(s.id);
    let kind = |name: Said, c: Cast| { let on = q.cast == c; (None, name, on, put(move |q| q.cast = c.clone())) };
    let mut l = section(t, true).kid(of).kid(seg(t, "cast", true, vec![kind(say!("Injection"), Cast::Inject), kind(say!("Silicone"), Cast::Silicone), kind(say!("Printed"), Cast::Print)]).margin(8.0, 0.0, 0.0, 0.0))
        .kid(small_say(match q.cast { Cast::Inject => say!("Hot plastic under pressure, in metal halves."), Cast::Silicone => say!("Print the trays, cast the halves in them, then pour resin in."), Cast::Print => say!("Print the halves, then pour resin in. Use a release agent.") }));
    if let Some(m) = info {
        l = l.kid(row().margin(10.0, 0.0, 0.0, 0.0).kid(btn(t, None, if w.open { say!("Close the mould") } else { say!("Open the mould") }, Look::Main, act(|a| a.open_lid())).id("mould open").grow(1.0)));
        l = l.kid(note(t, if m.hits == 0 { Mood::Good } else { Mood::Warn }, if m.hits == 0 { say!("All pieces come apart without touching the part. This was tried out.") } else { say!("{} piece touches something on its way out.|{} pieces touch something on their way out.", m.hits) }, vec![]).margin(10.0, 0.0, 0.0, 0.0));
    }
    let mut e = col().kid(l);

    let mut l = section(t, false).kid(head(t, say!("How it opens"))).kid(toward(t, "mould way", &q.open, |q, w| q.open = w));
    if let Some(m) = info {
        let n = m.slides.len();
        let way = side(m.f.z());
        let leaves = match n { 0 => say!("The upper half leaves {way}, and nothing has to come from the side."), 1 => say!("The upper half leaves {way}, after one slide was pulled {side}.", side = side(m.slides[0])), _ => say!("The upper half leaves {way}, after {n} slides were pulled out at the sides.") };
        l = l.kid(small_say(if m.bent { leaves.then(say!("The line between the halves goes up and down, as the edge of the part does."), " ") } else { leaves }));
    }
    e = e.kid(l.kid(small_num(v, say!("Slides at most"), n("slides")).margin(4.0, 0.0, 0.0, 0.0)));

    let mut l = section(t, false).kid(head(t, say!("Size of the cavity")));
    if q.cast == Cast::Inject { l = l.kid(select(t, "mould-resin", None, Said::known(resin(&q.resin).name), 32.0, |a, k| a.mould_resin_menu(k))); }
    let usual = q.usual_shrink();
    l = match q.shrink {
        Some(_) => l.kid(small_num(v, say!("Shrinkage"), n("shrink"))).kid(link(t, say!("Take what is usual"), put(|q| q.shrink = None)).margin(4.0, 0.0, 0.0, 0.0)),
        None => l.kid(kv(t, say!("Shrinkage"), value(t, say!("{} %", fmt(usual, 2))))).kid(small_say(say!("The part gets that much smaller as it cools or hardens, so its cavity is larger. Your supplier knows the exact number."))).kid(link(t, say!("Another number"), put(move |q| q.shrink = Some(Num::from(usual)))).margin(6.0, 0.0, 0.0, 0.0)),
    };
    e = e.kid(l);

    let (pins, feed, vents, trays) = (q.pins, q.feed, q.vents, q.trays);
    let pour = q.cast != Cast::Inject;
    let mut l = section(t, false).kid(head(t, if pour { say!("Pouring") } else { say!("Filling") })).kid(switch(t, if pour { say!("Funnel to pour into") } else { say!("Sprue and gate") }, feed, put(move |q| q.feed = !feed)))
        .kid(switch(t, say!("Vents for the air"), vents, put(move |q| q.vents = !vents)));
    if feed || vents { l = l.kid(label(t, if pour { say!("This side is up when it is filled") } else { say!("From the side") })).kid(toward(t, "mould fill", &q.fill, |q, w| q.fill = w)); }
    if let Some(m) = info { if let Some(s) = told(m, q) { l = l.kid(small_say(s)); } }
    e = e.kid(l);

    let mut l = section(t, false).kid(head(t, say!("The block"))).kid(switch(t, if q.cast == Cast::Silicone { say!("Bumps that line the halves up") } else { say!("Pins that line the halves up") }, pins, put(move |q| q.pins = !pins)));
    if q.cast == Cast::Silicone { l = l.kid(switch(t, say!("Trays to cast the halves in"), trays, put(move |q| q.trays = !trays))); }
    if q.wall.is_some() || q.over.is_some() {
        if q.wall.is_some() { l = l.kid(small_num(v, say!("At the sides"), n("wall"))); }
        if q.over.is_some() { l = l.kid(small_num(v, say!("Above and below"), n("over"))); }
        l = l.kid(link(t, say!("Take what is usual"), put(|q| { q.wall = None; q.over = None; })).margin(4.0, 0.0, 0.0, 0.0));
    } else if let Some(m) = info {
        let (a, b) = ((m.wall * 10.0).round() / 10.0, (m.over * 10.0).round() / 10.0);
        l = l.kid(kv(t, say!("Around the part"), value(t, say!("{} mm", fmt(a, 1))))).kid(link(t, say!("Make it thicker or thinner"), put(move |q| { q.wall = Some(a.into()); q.over = Some(b.into()); })).margin(4.0, 0.0, 0.0, 0.0));
    }
    if let Some(m) = info { l = l.kid(kv(t, say!("Outside"), value(t, say!("{} × {} × {}", fmt(m.size.x, 0), fmt(m.size.y, 0), fmt(m.size.z, 0))))); }
    e.kid(l).kid(section(t, false).kid(btn(t, None, say!("Save each piece"), Look::Plain, act(|a| a.save_mould())).id("mould save")).kid(para(say!("A mould maker still has to look at cooling, ejectors and the steel."), size(13.0), t.ink3).margin(8.0, 0.0, 0.0, 0.0)))
}
fn out_up(p: Vec3, out: Vec3) -> bool { (out - p).normalized().is_some_and(|d| d.z > 0.999) }
/// What was worked out for filling it, and why there.
fn told(m: &Molded, q: &Mould) -> Option<Said> {
    let mut l = vec![];
    if let Some((p, out)) = m.added.gate.filter(|_| q.feed) {
        l.push(if q.cast == Cast::Inject { say!("The plastic comes in where its way to the farthest corner is shortest.") } else if out_up(p, out) { say!("Stand it with the funnel up, as it is. There the part has the fewest places that hold air.") } else { say!("Stand it with the funnel up. There the part has the fewest places that hold air.") });
    }
    if q.vents { match m.added.vents.len() { 0 if q.cast != Cast::Inject => l.push(say!("The air leaves through the funnel, so pour slowly along one side.")), 0 => {} n => l.push(if q.cast == Cast::Inject { say!("{n} vent, {} mm deep: air gets out, {plastic} does not.|{n} vents, {} mm deep: air gets out, {plastic} does not.", fmt(plastic(&q.resin).vent, 3), plastic = Said::known(resin(&q.resin).name)) } else { say!("{n} vent where air would stay.|{n} vents where air would stay.") }) } }
    (!l.is_empty()).then(|| Said::join(l, " "))

}

impl App {
    pub fn mould_resin_menu(&mut self, k: u64) {
        let Some(Does::Mould(q)) = self.tool_step().map(|s| &s.does) else { return };
        let now = q.resin.clone();
        let l = RESINS.iter().map(|r| { let id = r.id; entry(None, Said::known(r.name), put(move |q| { q.resin = id.into(); q.shrink = None; })).hint(say!("Shrinks about {} %", fmt(plastic(id).shrink, 1))).on(id == now) }).collect();
        self.open_menu(To::Key(k), Side::Below, l);
    }
}
