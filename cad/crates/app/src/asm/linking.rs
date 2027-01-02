//! Motion links: click the part that drives, then the one it drives. Whether they are gears, a belt, a rack or a cam, and all numbers, are
//! read off their shapes by `app-gear`, said, and can be changed. The sums run beside the window, as counting teeth takes a moment.
use ecad_say::{Said, say};
use super::left::list_row;
use super::nums::{ANum, n};
use super::{Asm, Form, On};
use crate::app::*;
use crate::kit::*;
use crate::theme::*;
use crate::view::V;
use crate::view::right::title;
use app_doc::app_joint::{self as joint, CompId, How, JointId, Link, LinkId, Unit, Val};
use app_doc::assembly::{Assembly, Drive};
use app_gear::{Body, Offer, Sort};
use app_ui::el::{Put, Side, To, col, draw, row, text};
use app_ui::geom::{Pt, pt};
use kern_math::{Transform, Vec3};
use std::sync::Arc;

/// Two parts that are being tied.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Linking { pub first: Option<CompId>, pub hot: Option<CompId>, /** Both are known and their shapes are being looked at. */ pub busy: bool }

/// The bodies of a component, to be looked at away from the window.
type Bodies = Vec<(Arc<Vec<Form>>, usize, Transform)>;

pub fn sort_of(h: &How) -> Sort { match h { How::Plain => Sort::Ratio, How::Gears { .. } => Sort::Gears, How::Belt { .. } => Sort::Belt, How::Rack { .. } => Sort::Rack, How::Cam(_) => Sort::Cam } }
pub fn sort_name(s: Sort) -> Said { match s { Sort::Gears => say!("Gears"), Sort::Belt => say!("Belt or chain"), Sort::Rack => say!("Rack and pinion"), Sort::Cam => say!("Cam"), Sort::Ratio => say!("Any ratio") } }
fn sort_say(s: Sort) -> Said { match s { Sort::Gears => say!("Teeth in teeth, also a worm or bevel gears"), Sort::Belt => say!("Two wheels apart, both the same way round"), Sort::Rack => say!("Turning drives it along, like a pinion or a lead screw"), Sort::Cam => say!("The outline of one pushes the other"), Sort::Ratio => say!("You say how far one goes for the other") } }

/// Two of them that belong together, whichever comes first.
pub fn drives_each_other(d: &Assembly, a: CompId, b: CompId) -> bool { d.drives.iter().any(|(l, q)| d.mech.link_of(LinkId::new(*l)).is_some_and(|l| l.on) && ((q.a, q.b) == (a.number(), b.number()) || (q.b, q.a) == (a.number(), b.number()))) }

impl Asm {
    pub fn link(&self) -> Option<LinkId> { if let [On::Link(l)] = self.sel[..] { Some(l) } else { None } }
    /// Links that a pattern made: they are its business, not that of the list.
    fn after_links(&self) -> std::collections::HashSet<u32> { self.doc.manys.iter().flat_map(|m| &m.made).flat_map(|k| k.links.values().chain(k.steps.values())).copied().collect() }
    pub fn link_name(&self, l: LinkId) -> Said { self.doc.mech.link_of(l).map_or_else(Said::default, |l| if l.name.is_empty() { sort_name(sort_of(&l.how)) } else { super::given(&l.name, usual()) }) }
    fn unit_of(&self, v: Val) -> Unit { self.doc.mech.joint(v.joint).and_then(|j| j.kind.values().get(v.k as usize)).map_or(Unit::Degrees, |u| u.0) }
    /// The two parts of a link: those that were clicked, or else the ones its joints move.
    pub fn linked(&self, l: LinkId) -> Option<(CompId, CompId)> {
        let q = self.doc.mech.link_of(l)?;
        if let Some(d) = self.doc.drives.get(&l.number()) { let (a, b) = (CompId::new(d.a), CompId::new(d.b)); if self.doc.mech.component(a).is_some() && self.doc.mech.component(b).is_some() { return Some((a, b)); } }
        let of = |v: Val| self.doc.mech.joint(v.joint).map(|j| if self.doc.mech.component(j.b.on).is_none_or(|c| c.ground) { j.a.on } else { j.b.on });
        Some((of(q.from)?, of(q.to)?))
    }
    /// What it does, in a few signs.
    pub fn link_short(&self, l: &Link) -> Said {
        Said::measure(match &l.how {
            How::Gears { a, b, .. } | How::Belt { a, b, .. } => if b >= a { format!("{} : 1", fmt(b / a, 2)) } else { format!("1 : {}", fmt(a / b, 2)) },
            How::Rack { turn } => ecad_say::plain!("{} mm", fmt(*turn, 2)),
            How::Cam(c) => { let (lo, hi) = c.reach(); format!("{}{}", fmt(hi - lo, 2), if self.unit_of(l.to) == Unit::Degrees { "°" } else { " mm" }) }
            How::Plain => format!("× {}", fmt(l.ratio, 3)),
        })
    }
    /// The same in a sentence.
    pub fn link_say(&self, l: &Link) -> Said {
        let (a, b) = self.linked(l.id).map_or((say!("The first"), say!("the second")), |(a, b)| (self.name(a), self.name(b)));
        // whether it turns slower, and how much
        let round = |a: f64, b: f64| if (a - b).abs() < 1e-9 * a { None } else { Some((b > a, fmt(if b > a { b / a } else { a / b }, 2))) };
        match &l.how {
            How::Gears { a: x, b: y, inside, .. } => match (round(*x, *y), *inside) {
                (None, false) => say!("{b} turns just as fast."), (None, true) => say!("{b} turns just as fast, the same way round."),
                (Some((true, k)), false) => say!("{b} turns {k} times slower."), (Some((true, k)), true) => say!("{b} turns {k} times slower, the same way round."),
                (Some((false, k)), false) => say!("{b} turns {k} times faster."), (Some((false, k)), true) => say!("{b} turns {k} times faster, the same way round."),
            },
            How::Belt { a: x, b: y, crossed, .. } => match (round(*x, *y), *crossed) {
                (None, false) => say!("{b} turns just as fast, the same way round."), (None, true) => say!("{b} turns just as fast, the other way round."),
                (Some((true, k)), false) => say!("{b} turns {k} times slower, the same way round."), (Some((true, k)), true) => say!("{b} turns {k} times slower, the other way round."),
                (Some((false, k)), false) => say!("{b} turns {k} times faster, the same way round."), (Some((false, k)), true) => say!("{b} turns {k} times faster, the other way round."),
            },
            How::Rack { turn } => say!("With each turn of {a}, {b} goes {} mm.", fmt(*turn, 2)),
            How::Cam(c) => { let (lo, hi) = c.reach(); if self.unit_of(l.to) == Unit::Degrees { say!("With each turn, {a} swings {b} by {}° and back.", fmt(hi - lo, 2)) } else { say!("With each turn, {a} lifts {b} by {} mm and lets it down again.", fmt(hi - lo, 2)) } }
            How::Plain => { let way = |v: Val, far: f64| Said::measure(format!("{}{}", fmt(far, 4), if self.unit_of(v) == Unit::Degrees { "°" } else { " mm" })); say!("When {a} goes {}, {b} goes {}.", way(l.from, 1.0), way(l.to, l.ratio)) }
        }
    }
    /// The middle of each of its two parts on its axis, with the axis.
    pub(super) fn link_axes(&self, l: LinkId) -> Option<[(Vec3, Vec3); 2]> {
        let q = self.doc.mech.link_of(l)?;
        let (a, b) = self.linked(l)?;
        let on = |v: Val, c: CompId| {
            let j = self.doc.mech.joint(v.joint)?;
            let f = self.doc.mech.connector_frame(&j.a)?;
            let m = self.bounds(Some(c));
            if m.is_empty() { return Some((f.origin(), f.z())); }
            let m = (m.min + m.max) * 0.5;
            Some((f.origin() + f.z() * (m - f.origin()).dot(f.z()), f.z()))
        };
        Some([on(q.from, a)?, on(q.to, b)?])
    }
    /// How long its belt is, on the diameters it runs on.
    pub fn belt(&self, l: LinkId) -> Option<f64> {
        let How::Belt { crossed, .. } = self.doc.mech.link_of(l)?.how else { return None };
        let d = self.doc.drives.get(&l.number())?;
        let [(p, z), (q, _)] = self.link_axes(l)?;
        let w = q - p;
        let far = (w - z * w.dot(z)).norm();
        let (r, s) = (d.da / 2.0, d.db / 2.0);
        let k = if crossed { r + s } else { (r - s).abs() };
        if !(r > 0.0 && s > 0.0 && far > k) { return None; }
        let lean = (k / far).asin();
        Some(2.0 * (far * far - k * k).sqrt() + if crossed { (r + s) * (std::f64::consts::PI + 2.0 * lean) } else { std::f64::consts::PI * (r + s) + 2.0 * lean * k })
    }
    fn bodies(&self, c: CompId) -> Bodies { self.pieces.iter().filter(|p| self.doc.mech.is_in(p.comp, c)).map(|p| (p.form.clone(), p.body, p.local.then(&self.doc.mech.world(p.comp).transform()))).collect() }
}

/// What two parts can be to each other. It takes a moment.
fn look(m: &joint::Assembly, a: CompId, b: CompId, sa: &Bodies, sb: &Bodies) -> Result<Vec<Offer>, Said> {
    fn see(l: &Bodies) -> Vec<Body<'_>> { l.iter().map(|(f, i, at)| Body { mesh: &f[*i].shown.seen.mesh, at: *at }).collect() }
    let mut l = app_gear::offers(m, a, b, &see(sa), &see(sb))?;
    // a thread that is only drawn has no shape, but its pitch is known
    if let Some(o) = l.iter_mut().find(|o| o.sort == Sort::Rack && !o.sure && o.couple.name == "Lead screw") && let Some(t) = sa.iter().chain(sb).find_map(|(f, i, _)| f[*i].threads.first()) {
        let was = o.couple.ratio;
        // a right-hand thread that turns ahead pulls its nut back
        o.couple.ratio = -was.signum() * (t.pitch / 360.0) * if t.left { -1.0 } else { 1.0 };
        (o.couple.how, o.sure) = (How::Rack { turn: t.pitch }, true);
        o.why = say!("A thread that goes {} mm with each turn.", fmt(t.pitch, 2));
        l.sort_by_key(|o| (!o.sure, o.sort));
    }
    Ok(l)
}

/// Ties them, or changes the link they have. The driven one comes along, up to half a tooth, so that the teeth fit.
fn put(d: &mut Assembly, id: Option<LinkId>, o: &Offer, a: CompId, b: CompId) -> Result<LinkId, Said> {
    let c = &o.couple;
    // the same two numbers tied twice would only fight
    let old = id.or_else(|| d.mech.links().iter().find(|l| l.with.is_empty() && c.with.is_empty() && ((l.from, l.to) == (c.from, c.to) || (l.to, l.from) == (c.from, c.to))).map(|l| l.id));
    let own = old.and_then(|l| d.mech.link_of(l)).map(|l| l.name.clone()).filter(|n| !given(n));
    let mut c = c.clone();
    c.name = own.unwrap_or_else(|| { let all: Vec<&str> = d.mech.links().iter().filter(|l| Some(l.id) != old).map(|l| l.name.as_str()).collect(); (1..).map(|i| if i == 1 { c.name.clone() } else { format!("{} {i}", c.name) }).find(|n| !all.contains(&n.as_str())).unwrap_or_default() });
    if c.name.is_empty() { c.name = sort_name(o.sort).english().into(); }
    let clean = d.mech.clone();
    let mut no = Said::default();
    for fit in [o.fit, 0.0] {
        d.mech = clean.clone();
        let l = match old { Some(l) => { let c = c.clone(); d.mech.edit_link(l, move |q| *q = c).map_err(|e| e.why)?; l } None => d.mech.couple(c.clone()).map_err(|e| e.why)? };
        if fit != 0.0 { d.mech.edit_link(l, |q| q.offset = q.offset.map(|w| w + fit)).map_err(|e| e.why)?; }
        if d.mech.follow(l).ok { d.drives.insert(l.number(), Drive { a: a.number(), b: b.number(), own: false, da: o.wheels.a, db: o.wheels.b }); return Ok(l); }
        no = d.mech.state().clash.map_or_else(|| say!("This cannot move together with the joints that are there."), |r| r.why);
        if fit == 0.0 { break; }
    }
    Err(no)
}
/// The names that links get by themselves.
fn usual() -> [Said; 7] { [say!("Gears"), say!("Belt or chain"), say!("Belt"), say!("Rack and pinion"), say!("Lead screw"), say!("Cam"), say!("Any ratio")] }
/// A name that nobody typed.
fn given(n: &str) -> bool { usual().iter().any(|k| n.strip_prefix(k.english()).is_some_and(|r| r.is_empty() || r.trim().parse::<u32>().is_ok())) }

/// Writes a number of a link. What it leads goes along.
pub(super) fn set(d: &mut Assembly, l: u32, f: impl FnOnce(&mut joint::Couple) -> Result<(), Said>) -> Result<(), Said> {
    let id = LinkId::new(l);
    let mut r = Ok(());
    d.mech.edit_link(id, |c| r = f(c)).map_err(|e| e.why)?;
    r?;
    if !d.mech.follow(id).ok { return Err(d.mech.state().clash.map_or_else(|| say!("This cannot move together with the other joints."), |r| r.why)); }
    if let Some(q) = d.drives.get_mut(&l) { q.own = true; }
    Ok(())
}
/// The driven one goes the other way.
fn turn(c: &mut joint::Couple) { c.ratio = -c.ratio; for w in &mut c.with { w.1 = -w.1; } c.offset = None; if let How::Belt { crossed, .. } = &mut c.how { *crossed = !*crossed; } }
/// The same link with another size of its numbers, its direction as it was.
pub(super) fn rescale(c: &mut joint::Couple, how: How) -> Result<(), Said> {
    let new = how.rate().filter(|r| *r > 0.0 && r.is_finite()).ok_or(say!("This needs a number above zero"))?;
    let k = new / c.ratio.abs();
    c.ratio *= k;
    for w in &mut c.with { w.1 *= k; }
    (c.how, c.offset) = (how, None);
    Ok(())
}

impl App {
    /// How many joints there are that move something: two of them can be tied.
    pub fn can_link(&self) -> bool { self.mech().is_some_and(|m| m.joints().iter().filter(|j| j.on && j.kind.free() > 0).count() > 1) }
    /// Begins a motion link, or ends it when one is being made. Two parts that are picked are taken at once.
    pub fn link_start(&mut self) {
        self.close_howto();
        self.close_stack();
        self.close_trial();
        self.asm_halt();
        let Some(a) = self.asm() else { return };
        if a.joining.as_ref().is_some_and(|j| j.link.is_some()) { self.asm_escape(); return; }
        if !self.can_link() { self.tell(say!("A motion link ties two joints that move. Give both parts their axles first: press J, then click a hole and its axle."), None); return; }
        let Some(a) = self.asm() else { return };
        let picked = a.comps();
        let first = if let [c] = picked[..] { Some(c) } else { None };
        let t = self.t;
        if let Some(w) = self.work_mut() {
            if let Some(a) = &mut w.asm { a.sel = first.map(On::Comp).into_iter().collect(); a.hot = None; a.list = false; (a.apart, a.apart_to, a.explode) = (0.0, 0.0, false); (a.want, a.swap, a.cables.making) = (None, None, None); a.joining = Some(super::joining::Joining { link: Some(Linking { first, ..Linking::default() }), ..Default::default() }); }
            w.stand();
            w.paint_asm(t, false);
        }
        self.dirty = true;
        if let [a, b] = picked[..] { self.link_two(a, b, None, None); }
    }
    fn linking(&self) -> Option<Linking> { self.asm()?.joining.as_ref()?.link }
    pub(super) fn linking_hover(&mut self, p: Pt) -> bool {
        let Some(q) = self.linking() else { return false };
        let t = self.t;
        let Some(w) = self.work_mut() else { return true };
        let hot = w.comp_under(p).map(|u| u.0);
        if q.hot == hot { return true; }
        if let Some(a) = &mut w.asm { a.hot = hot.map(On::Comp); if let Some(l) = a.joining.as_mut().and_then(|j| j.link.as_mut()) { l.hot = hot; } }
        w.paint_asm(t, false);
        self.dirty = true;
        true
    }
    pub(super) fn linking_click(&mut self, p: Pt) -> bool {
        let Some(q) = self.linking() else { return false };
        if q.busy { return true; }
        let Some(c) = self.work().and_then(|w| w.comp_under(p)).map(|u| u.0) else { return true };
        match q.first {
            Some(f) if f != c => self.link_two(f, c, None, None),
            _ => {
                let t = self.t;
                if let Some(w) = self.work_mut() { if let Some(a) = &mut w.asm { a.sel = vec![On::Comp(c)]; if let Some(l) = a.joining.as_mut().and_then(|j| j.link.as_mut()) { l.first = Some(c); } } w.paint_asm(t, false); }
                self.dirty = true;
            }
        }
        true
    }
    /// Looks at two parts and ties them the way their shapes say, or as `want` says. `id`: the link that becomes this.
    pub fn link_two(&mut self, a: CompId, b: CompId, want: Option<Sort>, id: Option<LinkId>) {
        self.asm_halt();
        let Some(w) = self.work_mut() else { return };
        let work = w.id;
        let Some(q) = &mut w.asm else { return };
        if let Some(l) = q.joining.as_mut().and_then(|j| j.link.as_mut()) { l.busy = true; }
        // where everything belongs, not where it glides just now
        let (m, sa, sb) = (q.doc.mech.clone(), q.bodies(a), q.bodies(b));
        self.dirty = true;
        self.worker.later(move |_| { let r = look(&m, a, b, &sa, &sb); move |app: &mut App| app.link_found(work, (a, b), r, want, id) });
    }
    fn link_found(&mut self, work: u32, (a, b): (CompId, CompId), r: Result<Vec<Offer>, Said>, want: Option<Sort>, id: Option<LinkId>) {
        if self.here != Some(work) || self.asm().is_none() { return; }
        let making = self.linking().is_some_and(|l| l.busy);
        // it was left while the shapes were looked at
        if id.is_none() && !making { return; }
        if let Some(l) = self.asm_mut().and_then(|a| a.joining.as_mut()).and_then(|j| j.link.as_mut()) { l.busy = false; }
        let r = r.and_then(|l| match want { None => l.into_iter().next().ok_or_else(|| say!("These two cannot be tied.")), Some(s) => l.into_iter().find(|o| o.sort == s).ok_or_else(|| say!("{} does not fit the shapes and the joints of these two", sort_name(s))) });
        let o = match r { Ok(o) => o, Err(e) => { self.tell(&e, None); return; } };
        let Some(l) = self.asm_glide(|d| put(d, id, &o, a, b)) else { return };
        if let Some(a) = self.asm_mut() { a.joining = None; }
        self.right = true;
        self.sized();
        self.asm_pick(Some(On::Link(l)), false);
        if !o.sure && want.is_none() { self.tell(say!("Their shapes do not say how they drive each other. Choose the kind and the numbers at the right."), None); }
        else if let Some(e) = &o.warn { self.tell(e, None); }
    }
    /// Parts have changed: their teeth are counted again, unless somebody typed the numbers.
    pub(super) fn link_again(&mut self) {
        let Some(w) = self.work_mut() else { return };
        let work = w.id;
        let Some(a) = &mut w.asm else { return };
        if !std::mem::take(&mut a.recount) { return; }
        let all: Vec<(LinkId, CompId, CompId, Bodies, Bodies)> = a.doc.drives.iter().filter(|d| !d.1.own).map(|(l, d)| { let (x, y) = (CompId::new(d.a), CompId::new(d.b)); (LinkId::new(*l), x, y, a.bodies(x), a.bodies(y)) }).filter(|l| a.doc.mech.link_of(l.0).is_some_and(|q| q.how != How::Plain)).collect();
        if all.is_empty() { return; }
        // asked as if they were not tied, or they would be found where the old link put them
        let m = a.doc.mech.clone();
        self.worker.later(move |_| {
            let found: Vec<(LinkId, CompId, CompId, Vec<Offer>)> = all.into_iter().filter_map(|(l, x, y, sa, sb)| Some((l, x, y, look(&m, x, y, &sa, &sb).ok()?))).collect();
            move |app: &mut App| app.link_recounted(work, found)
        });
    }
    fn link_recounted(&mut self, work: u32, found: Vec<(LinkId, CompId, CompId, Vec<Offer>)>) {
        let Some(a) = self.works.iter_mut().find(|w| w.id == work).and_then(|w| w.asm.as_mut()) else { return };
        if a.play.is_some() || a.runs() { a.recount = true; return; }
        let mut news = false;
        for (id, x, y, l) in found {
            let Some(q) = a.doc.mech.link_of(id) else { continue };
            let Some(mut o) = l.into_iter().find(|o| o.sort == sort_of(&q.how)) else { continue };
            if sort_of(&q.how) != Sort::Cam && q.ratio * o.couple.ratio < 0.0 { turn(&mut o.couple); o.fit = 0.0; }
            let same = match (&q.how, &o.couple.how) { (How::Cam(a), How::Cam(b)) => a.values().len() == b.values().len() && a.values().iter().zip(b.values()).all(|(a, b)| (a - b).abs() < 1e-4), (How::Rack { turn: a }, How::Rack { turn: b }) => (a - b).abs() < 1e-3, (How::Gears { a, b, teeth: false, .. }, How::Gears { a: c, b: d, teeth: false, .. }) | (How::Belt { a, b, teeth: false, .. }, How::Belt { a: c, b: d, teeth: false, .. }) => (a - c).abs() < 1e-3 && (b - d).abs() < 1e-3, (a, b) => a == b };
            if same { if let Some(d) = a.doc.drives.get_mut(&id.number()) { (d.da, d.db) = (o.wheels.a, o.wheels.b); } continue; }
            let was = a.doc.clone();
            if put(&mut a.doc, Some(id), &o, x, y).is_ok() { news = true; } else { a.doc = was; }
        }
        // the links of copies are as those of their originals
        if news && a.doc.follow() { a.doc.mech.solve(); }
        if news && self.here == Some(work) { self.asm_again(false); }
    }

    // ---- changing one ----
    pub fn link_sort(&mut self, id: LinkId, s: Sort) {
        let Some((a, b)) = self.asm().and_then(|a| a.linked(id)) else { return };
        if s != Sort::Ratio { self.link_two(a, b, Some(s), Some(id)); return; }
        // the ratio it has, freely to be changed
        self.asm_glide(|d| { d.mech.edit_link(id, |c| { if let How::Cam(_) = c.how { (c.ratio, c.offset) = (1.0, None); } if given(&c.name) { c.name = sort_name(s).english().into(); } c.how = How::Plain; }).map_err(|e| e.why)?; if let Some(q) = d.drives.get_mut(&id.number()) { q.own = true; } if d.mech.follow(id).ok { Ok(()) } else { Err(say!("This cannot move together with the other joints.")) } });
    }
    /// The other way round. The teeth stay counted by themselves.
    pub fn link_turn(&mut self, id: LinkId) { self.asm_glide(|d| { let own = d.drives.get(&id.number()).is_some_and(|q| q.own); set(d, id.number(), |c| { turn(c); Ok(()) })?; if let Some(q) = d.drives.get_mut(&id.number()) { q.own = own; } Ok(()) }); }
    pub fn link_on(&mut self, id: LinkId) { self.asm_glide(|d| { let on = d.mech.link_of(id).is_some_and(|l| l.on); d.mech.set_link_on(id, !on).map_err(|e| e.why)?; if on || d.mech.follow(id).ok { Ok(()) } else { Err(say!("This cannot move together with the other joints.")) } }); }
    /// Lets the one that drives go once around, or there and back.
    pub fn show_link(&mut self, id: LinkId) { if let Some(j) = self.mech().and_then(|m| m.link_of(id)).map(|l| l.from.joint) { self.show_joint(j); } }
    pub fn link_menu(&mut self, id: LinkId) {
        self.asm_pick(Some(On::Link(id)), false);
        let Some(l) = self.mech().and_then(|m| m.link_of(id)) else { return };
        let (on, cam) = (l.on, matches!(l.how, How::Cam(_)));
        let mut m = vec![entry(Some("play"), say!("Show how it moves"), act(move |a| a.show_link(id))).key(ecad_say::code("Enter"))];
        if !cam { m.push(entry(Some("flip"), say!("The other way round"), act(move |a| a.link_turn(id)))); }
        m.extend([divider(), entry(Some("text"), say!("Rename"), act(move |a| a.rename(Named::Link(id.number())))).key("F2"), entry(Some(if on { "pause" } else { "play" }), if on { say!("Switch it off") } else { say!("Switch it on") }, act(move |a| a.link_on(id))), entry(Some("trash"), say!("Delete"), act(|a| a.asm_delete())).key(ecad_say::code("Del"))]);
        let at = self.pointer;
        self.menu_at(at, m);
    }
}

// ---- what of it is on the screen ----

/// The two steps while one is being made.
pub fn steps(v: &V<'_>, a: &Asm, q: Linking) -> El {
    let t = v.t;
    let step = |n: usize, now: bool, done: bool, name: Said, say: Said| row().align(Put::Start).gap(11.0).pad(0.0, 8.0).kid(row().size(24.0, 24.0).round(12.0).justify(Put::Center).fill(if now { t.blue } else { t.well }).kid(if done { app_ui::el::icon("check", 16.0).ink(t.green) } else { text(n.to_string(), mid()).ink(if now { t.main_ink } else { t.ink3 }) })).kid(col().grow(1.0).kid(line(name, if now { bold() } else { body() }, if now { t.ink } else { t.ink2 })).kid(para(say, small(), t.ink3)));
    let l = vec![title(t, Some("drive"), say!("Motion link"), Some(para(say!("Gears, belts, chains, racks and cams: one part drives another"), body(), t.ink2))),
        section(t, true).kid(step(1, q.first.is_none(), q.first.is_some(), say!("The part that drives"), q.first.map_or_else(|| say!("A gear, a pulley, a pinion or a cam"), |c| a.name(c))))
            .kid(step(2, q.first.is_some(), false, say!("The part it drives"), if q.busy { say!("Looking at their shapes…") } else if q.first.is_some() { say!("Teeth are counted and outlines read by themselves") } else { say!("It then goes along, in every movement") }))];
    crate::view::right::frame(t, "linking", l, Some(row().kid(btn(t, None, say!("Cancel"), Look::Plain, act(|a| { a.asm_escape(); })).even())))
}

/// The list of all of them, under the joints.
pub fn section_of(v: &mut V<'_>, a: &Asm) -> El {
    let t = v.t;
    let busy = a.joining.as_ref().is_some_and(|j| j.link.is_some());
    let mut e = section(t, false).pads(4.0, 8.0, 12.0, 8.0).kid(row().min_h(32.0).pads(8.0, 0.0, 4.0, 8.0).kid(line(say!("Motion links"), size(14.0).weight(600), t.ink2).grow(1.0)).kid(ib_small(t, "plus", busy, act(|a| a.link_start())).id("add-link").tip(say!("Motion link"), "L", say!("Gears, belts, racks and cams: click the part that drives, then the one it drives"))));
    // those of copies go with their pattern
    let after = a.after_links();
    if a.doc.mech.links().iter().all(|l| after.contains(&l.id.number())) { return e.kid(para(say!("Let one part drive another: gears, a belt, a rack or a cam."), size(14.0), t.ink3).margin(0.0, 8.0, 0.0, 8.0)); }
    for l in a.doc.mech.links().iter().filter(|l| !after.contains(&l.id.number())) {
        let id = l.id;
        let on = a.sel.contains(&On::Link(id));
        let ink = if !l.on { t.ink3 } else if on { t.blue_ink } else { t.ink };
        let naming = matches!(v.a.naming.as_ref().map(|n| &n.what), Some(Named::Link(k)) if *k == id.number());
        let name = if naming { crate::view::left::naming(v) } else { let e = text(a.link_name(id), if on { bold() } else { body() }).ink(ink).grow(1.0); if l.on { e } else { e.strike() } };
        let r = list_row(t, ("link", id.number()), "drive", l.on, on, name).kid(text(a.link_short(l), small().even()).ink(t.ink3))
            .click(act(move |a| a.asm_pick(Some(On::Link(id)), false))).double(act(move |a| a.show_link(id))).menu(act(move |a| a.link_menu(id)))
            .enter(act(move |a| a.asm_point(Some(On::Link(id))))).leave(act(|a| a.asm_point(None)));
        e = e.kid(r);
    }
    e
}

pub fn panel(v: &mut V<'_>, a: &Asm, id: LinkId) -> (Vec<El>, Option<El>) {
    let (t, app) = (v.t, v.a);
    let Some(l) = a.doc.mech.link_of(id) else { return (vec![], None) };
    let no = id.number();
    let (first, second) = a.linked(id).map_or_else(Default::default, |(x, y)| (a.name(x), a.name(y)));
    let mut out = vec![title(t, Some("drive"), &a.link_name(id), Some(para(say!("{first} drives {second}"), body(), t.ink2)))];
    if let Some((m, of)) = a.doc.link_from(id) {
        let (what, says) = (a.link_name(of), a.link_say(l));
        out.push(section(t, true).kid(para(says, body(), t.ink2)).kid(row().wrap().gap(5.0).margin(6.0, 0.0, 0.0, 0.0).kid(text(say!("It follows"), body()).ink(t.ink2)).kid(link(t, &what, act(move |a| a.asm_pick(Some(On::Link(of)), false)))).kid(text(say!("in", as "a row of copies"), body()).ink(t.ink2)).kid(link(t, &a.doc.many(m).map_or(String::new(), |m| m.name.clone()), act(move |a| a.asm_pick(Some(On::Many(m)), false))))));
        return (out, None);
    }
    let sort = sort_of(&l.how);
    let units = (a.unit_of(l.from), a.unit_of(l.to));
    let mut e = section(t, true).kid(row().min_h(36.0).gap(8.0).justify(Put::Between).kid(line(say!("Kind"), body(), t.ink2)).kid(select(t, "link-kind", None, sort_name(sort), 30.0, move |a, k| {
        let all: &[Sort] = match units { (Unit::Degrees, Unit::Degrees) => &[Sort::Gears, Sort::Belt, Sort::Cam, Sort::Ratio], (Unit::Degrees, _) => &[Sort::Rack, Sort::Cam, Sort::Ratio], _ => &[Sort::Ratio] };
        let l = all.iter().map(|s| { let s = *s; entry(Some("drive"), sort_name(s), act(move |a| a.link_sort(id, s))).hint(sort_say(s)).on(s == sort) }).collect();
        a.open_menu(To::Key(k), Side::BelowEnd, l);
    }).max_w(196.0))).kid(para(a.link_say(l), small(), t.ink3).margin(0.0, 0.0, 6.0, 0.0));
    let num = |q: ANum| app.anum(q, "panel");
    match &l.how {
        How::Gears { teeth, .. } | How::Belt { teeth, .. } => { let say = |n: &Said| if *teeth { say!("Teeth of {n}") } else { say!("Diameter of {n}") }; e = e.kid(kv(t, say(&first), num(ANum::LinkA(no)))).kid(kv(t, say(&second), num(ANum::LinkB(no)))); }
        How::Rack { .. } => e = e.kid(kv(t, say!("Way for one turn"), num(ANum::LinkA(no)))),
        How::Plain => e = e.kid(kv(t, say!("Ratio"), num(ANum::LinkA(no)))),
        How::Cam(c) => {
            let (lo, hi) = c.reach();
            let n = 90;
            let pts: Vec<f32> = (0..=n).map(|i| ((c.look(f64::from(i) * 360.0 / f64::from(n)).0 - lo) / (hi - lo).max(1e-9)) as f32).collect();
            let at = (a.doc.mech.joint(l.from.joint).map_or(0.0, joint::Joint::now).rem_euclid(360.0) / 360.0) as f32;
            e = e.kid(draw(move |b, w| {
                let r = w.r;
                let p = |x: f32, y: f32| pt(r.x + 4.0 + (r.w - 8.0) * x, r.bottom() - 7.0 - (r.h - 14.0) * y);
                b.fill(r, R2, t.well);
                b.lines(&pts.iter().enumerate().map(|(i, y)| p(i as f32 / n as f32, *y)).collect::<Vec<_>>(), 1.75, t.blue);
                let y = pts[((at * n as f32) as usize).min(pts.len() - 1)];
                b.line(p(at, 0.0), p(at, 1.0), 1.0, t.ink3);
                b.disc(p(at, y), 4.0, t.blue, 0.0, t.blue);
            }).h(86.0).tip(say!("One turn of the cam"), "", say!("How high it stands at each angle, and where it is now")));
            e = e.kid(kv(t, say!("Lowest"), value(t, format!("{}{}", fmt(lo, 2), if units.1 == Unit::Degrees { "°" } else { " mm" })))).kid(kv(t, say!("Highest"), value(t, format!("{}{}", fmt(hi, 2), if units.1 == Unit::Degrees { "°" } else { " mm" }))));
        }
    }
    if let Some(mm) = a.belt(id) { e = e.kid(kv(t, say!("Length of the belt"), value(t, say!("{} mm", fmt(mm, 1))))); }
    if a.doc.drives.get(&no).is_some_and(|d| d.own) && sort != Sort::Ratio { e = e.kid(row().kid(link(t, if sort == Sort::Cam { say!("Read it off the shapes again") } else { say!("Count them on the parts again") }, act(move |a| a.link_sort(id, sort))))); }
    out.push(e);
    // where the one that drives stands, to be pulled along
    let j = l.from.joint;
    let firm = a.doc.mech.joint(j).is_some_and(|j| j.values().get(l.from.k as usize).is_some_and(|v| v.drive.is_some()));
    out.push(section(t, false).kid(row().min_h(38.0).gap(10.0).justify(Put::Between).kid(line(first.clone(), mid(), t.ink)).kid(app.num(n(ANum::Now(j.number(), l.from.k)), "big", crate::num::How::Big))).kid(row().kid(app.joint_slider(j, l.from.k)))
        .maybe(firm.then(|| para(say!("Its joint is held where it is. Let go of it in the panel of the joint."), small(), t.ink3)))
        .kid(kv(t, if sort == Sort::Cam { say!("Gap between them") } else { say!("Shift of the second one") }, num(ANum::LinkShift(no))).tip(say!("Shift"), "", say!("Where the driven one stands when the other one is at 0"))));
    let runs = a.play.is_some();
    let mut m = col().pads(6.0, 7.0, 10.0, 7.0).line_top(t.line2).kid(action(t, if runs { "halt" } else { "play" }, if runs { say!("Stop") } else { say!("Show how it moves") }, ecad_say::code("Enter"), act(move |a| a.show_link(id))));
    if sort != Sort::Cam { m = m.kid(action(t, "flip", say!("The other way round"), "", act(move |a| a.link_turn(id)))); }
    out.push(m);
    let on = l.on;
    let foot = row().gap(8.0).kid(btn(t, Some(if on { "eyeoff" } else { "eye" }), if on { say!("Switch off") } else { say!("Switch on") }, Look::Plain, act(move |a| a.link_on(id))).even()).kid(btn(t, Some("trash"), say!("Delete"), Look::Plain, act(|a| a.asm_delete())).even());
    (out, Some(foot))
}
/// Chips for all links that a joint or a component takes part in.
pub fn chips(t: T, a: &Asm, of: impl Fn(&Link) -> bool) -> Vec<El> { let after = a.after_links(); a.doc.mech.links().iter().filter(|l| of(l) && (!after.contains(&l.id.number()) || a.doc.link_from(l.id).is_some())).map(|l| { let id = l.id; chip(t, Some("drive"), &a.link_name(id), act(move |a| a.asm_pick(Some(On::Link(id)), false))) }).collect() }
/// Whether a joint takes part in a link.
pub fn has(l: &Link, j: JointId) -> bool { l.vals().any(|v| v.joint == j) }

/// The lines that show a picked link on the stage: the circles that roll on each other, or the belt around both.
pub fn lines(a: &Asm, id: LinkId) -> Vec<(Vec<Vec3>, bool)> {
    let Some(l) = a.doc.mech.link_of(id) else { return vec![] };
    let Some([(p, z), (q, w)]) = a.link_axes(id) else { return vec![] };
    let d = a.doc.drives.get(&id.number()).cloned().unwrap_or_default();
    let ring = |o: Vec3, z: Vec3, r: f64| { let x = z.any_perp().unwrap_or(Vec3::X); let y = z.cross(x); (0..=72).map(|i| { let a = f64::from(i) / 72.0 * std::f64::consts::TAU; o + x * (r * a.cos()) + y * (r * a.sin()) }).collect::<Vec<_>>() };
    let far = q - p;
    let far = far - z * far.dot(z);
    let (r, s) = (d.da / 2.0, d.db / 2.0);
    if let How::Belt { crossed, .. } = l.how && r > 0.0 && s > 0.0 && let Some(x) = far.normalized() {
        // both circles in the plane of the first one, and the straight sides that touch them
        let (y, c) = (z.cross(x), far.norm());
        let k = (if crossed { r + s } else { r - s }) / c;
        if k.abs() < 1.0 {
            let lean = k.acos();
            let on = |o: Vec3, r: f64, a: f64| o + x * (r * a.cos()) + y * (r * a.sin());
            let (o, tau) = (p + far, std::f64::consts::TAU);
            let mut out: Vec<Vec3> = (0..=48).map(|i| on(p, r, lean + (tau - 2.0 * lean) * f64::from(i) / 48.0)).collect();
            if crossed { out.extend((0..=48).map(|i| on(o, s, std::f64::consts::PI - lean - (tau - 2.0 * lean) * f64::from(i) / 48.0 + 0.0))); }
            else { out.extend((0..=48).map(|i| on(o, s, -lean + 2.0 * lean * f64::from(i) / 48.0))); }
            out.push(out[0]);
            return vec![(out, false)];
        }
    }
    let mut out = vec![];
    if r > 0.0 { out.push((ring(p, z, r), false)); }
    if s > 0.0 { out.push((ring(q, w, s), false)); }
    out.push((vec![p, q], true));
    out
}
