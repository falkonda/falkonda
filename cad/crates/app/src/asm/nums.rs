//! The numbers of an assembly: where a joint stands, how far it may go, where a loose part is.
use super::joining::holds;
use super::running::Kinds;
use crate::app::App;
use crate::kit::*;
use crate::num::{How, Info, N};
use super::linking::rescale;
use app_doc::app_joint::{CompId, How as Way, JointId, Kind as Joins, LinkId, Place, Unit};
use app_doc::steps::Kind;
use app_ui::el::{Cursor, Drag, Phase, draw, row};
use app_ui::geom::rect;

/// Which number of an assembly, by the number of its joint, component or pose.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ANum { Now(u32, u8), Lo(u32, u8), Hi(u32, u8), Offset(u32), Start(u32), Pitch(u32), /** Of a motion link: teeth or diameters, or its way or ratio. */ LinkA(u32), LinkB(u32), LinkShift(u32), /** Along x, y or z. */ At(u32, u8), Secs(usize), /** One turn of a motor of the board, what brakes it, and where a servo stands at 0. */ RunPer(u16), RunRubs(u16), RunZero(u16), /** Between which places a joint presses something. */ RunFrom(u16), RunTill(u16), /** How well parts grip each other, and how they jump back. */ RunGrip, RunBounce, Cable(u32, CNum) }
/// Which number of a cable.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CNum { D, Wall, Bend, Gap, Long, Spare, /** Of a wire, by its place. */ Mm2(u16), /** Where a point is, seen from what it is on. */ X(u32), Y(u32), Z(u32) }

pub fn n(q: ANum) -> N { N::Asm(q) }

/// How far a slider goes: as far as the limits let it, or once around.
pub fn reach(a: &App, j: JointId, k: u8) -> Option<(f64, f64)> {
    let m = a.mech()?;
    let q = m.joint(j)?;
    let (v, unit) = (q.values().get(k as usize)?, q.kind.values().get(k as usize)?.0);
    let far = if unit == Unit::Degrees { 180.0 } else { (m.size() * 0.5).max(5.0) };
    let (lo, hi) = (v.lo.unwrap_or_else(|| (-far).min(v.hi.unwrap_or(0.0) - far)), v.hi.unwrap_or_else(|| far.max(v.lo.unwrap_or(0.0) + far)));
    Some((lo, hi))
}

impl App {
    pub fn asm_info(&self, q: ANum) -> Option<Info> {
        let d = &self.asm()?.doc;
        let one = |value: f64, kind: Kind, min: f64, max: f64, name: &str| Some(Info { value: app_doc::sums::round4(value), sign: "", kind, min, max, sum: None, drives: None, name: name.into() });
        let val = |j: u32, k: u8| { let j = d.mech.joint(JointId::new(j))?; let (u, name) = *j.kind.values().get(k as usize)?; Some((j.values().get(k as usize)?.clone(), if u == Unit::Degrees { Kind::Angle } else { Kind::Length }, name)) };
        const FAR: f64 = 100_000.0;
        match q {
            ANum::Now(j, k) => { let (v, u, name) = val(j, k)?; one(v.now, u, v.lo.unwrap_or(-FAR), v.hi.unwrap_or(FAR), &crate::about::up(name)) }
            ANum::Lo(j, k) => { let (v, u, _) = val(j, k)?; one(v.lo?, u, -FAR, v.hi.unwrap_or(FAR), "Goes down to") }
            ANum::Hi(j, k) => { let (v, u, _) = val(j, k)?; one(v.hi?, u, v.lo.unwrap_or(-FAR), FAR, "Goes up to") }
            ANum::Offset(j) => one(d.mech.joint(JointId::new(j))?.offset, Kind::Length, -FAR, FAR, "Distance"),
            ANum::Start(j) => one(d.mech.joint(JointId::new(j))?.start, Kind::Angle, -360.0, 360.0, "Turned by"),
            ANum::Pitch(j) => if let Joins::Screw { pitch } = d.mech.joint(JointId::new(j))?.kind { one(pitch, Kind::Length, -1000.0, 1000.0, "Rise of one turn") } else { None },
            ANum::LinkA(l) => { let q = d.mech.link_of(LinkId::new(l))?; match q.how { Way::Gears { a, teeth, .. } | Way::Belt { a, teeth, .. } => one(a, if teeth { Kind::Plain } else { Kind::Length }, 0.0, FAR, if teeth { "Teeth" } else { "Diameter" }), Way::Rack { turn } => one(turn, Kind::Length, 0.0, FAR, "Way for one turn"), Way::Plain => one(q.ratio, Kind::Plain, -FAR, FAR, "Ratio"), Way::Cam(_) => None } }
            ANum::LinkB(l) => match d.mech.link_of(LinkId::new(l))?.how { Way::Gears { b, teeth, .. } | Way::Belt { b, teeth, .. } => one(b, if teeth { Kind::Plain } else { Kind::Length }, 0.0, FAR, if teeth { "Teeth" } else { "Diameter" }), _ => None },
            ANum::LinkShift(l) => { let q = d.mech.link_of(LinkId::new(l))?; one(q.offset, d.kind_of((q.to.joint.number(), q.to.k.into())), -FAR, FAR, "Shift") }
            ANum::At(c, i) => { let p = d.mech.component(CompId::new(c))?.place.at; one([p.x, p.y, p.z][i as usize % 3], Kind::Length, -FAR, FAR, ["X", "Y", "Z"][i as usize % 3]) }
            ANum::Secs(i) => one(d.poses.get(i)?.secs, Kind::Length, 0.05, 600.0, "Seconds to get there"),
            ANum::RunPer(i) => one(d.runs.leads.get(i as usize)?.per, d.kind_of(d.runs.leads[i as usize].joint), -FAR, FAR, "One turn moves it"),
            ANum::RunRubs(i) => one(d.runs.leads.get(i as usize)?.rubs, Kind::Plain, 0.0, FAR, "Friction"),
            ANum::RunZero(i) => one(d.runs.leads.get(i as usize)?.zero?, d.kind_of(d.runs.leads[i as usize].joint), -FAR, FAR, "Where it stands at 0"),
            ANum::RunFrom(i) => one(d.runs.feels.get(i as usize)?.from, d.kind_of(d.runs.feels[i as usize].joint), -FAR, FAR, "From"),
            ANum::Cable(k, q) => {
                let c = d.cables.get(&k)?;
                let len = |v: f64, lo: f64, name: &str| one(v, Kind::Length, lo, FAR, name);
                match q {
                    CNum::D => len(app_cable::plan::across(c), 0.1, "Thickness"),
                    CNum::Wall => len(c.wall, 0.01, "Wall"),
                    CNum::Bend => len(c.bend.unwrap_or_default(), 0.0, "Smallest bend"),
                    CNum::Gap => len(c.gap, 0.0, "Distance to parts"),
                    CNum::Long => len(c.long?, 1.0, "Length"),
                    CNum::Spare => len(c.spare, 0.0, "More for the plugs"),
                    CNum::Mm2(i) => one(c.wires.get(i as usize)?.mm2, Kind::Plain, 0.005, 400.0, "Copper in mm²"),
                    CNum::X(s) => len(c.stop(s)?.at[0], -FAR, "X"),
                    CNum::Y(s) => len(c.stop(s)?.at[1], -FAR, "Y"),
                    CNum::Z(s) => len(c.stop(s)?.at[2], -FAR, "Z"),
                }
            }
            ANum::RunGrip => one(d.runs.grip, Kind::Plain, 0.0, 10.0, "Friction coefficient"),
            ANum::RunBounce => one(d.runs.bounce, Kind::Plain, 0.0, 1.0, "Bounce"),
            ANum::RunTill(i) => one(d.runs.feels.get(i as usize)?.till, d.kind_of(d.runs.feels[i as usize].joint), -FAR, FAR, "To"),
        }
    }
    /// Writes a number. It belongs to the gesture that goes on until `settle`.
    pub fn asm_set(&mut self, q: ANum, v: f64) -> Result<(), String> {
        let r = self.asm_change(|d| {
            let why = |e: app_doc::app_joint::Refusal| e.why;
            match q {
                ANum::Now(j, k) => { let id = JointId::new(j).val(k); if d.mech.joint(id.joint).is_some_and(|q| q.values().get(k as usize).is_some_and(|v| v.drive.is_some())) { d.mech.set_drive(id, Some(v)).map_err(why)?; return holds(d); } d.mech.go(id, v).map(|_| ()).map_err(why) }
                ANum::Lo(j, k) | ANum::Hi(j, k) => {
                    let id = JointId::new(j).val(k);
                    let old = d.mech.joint(id.joint).and_then(|q| q.values().get(k as usize).cloned()).ok_or("This joint is not there any more")?;
                    let (lo, hi) = if matches!(q, ANum::Lo(..)) { (Some(v), old.hi) } else { (old.lo, Some(v)) };
                    d.mech.set_limits(id, lo, hi).map_err(why)?;
                    holds(d)
                }
                ANum::Offset(j) => { d.mech.edit(JointId::new(j), |q| q.offset = v).map_err(why)?; holds(d) }
                ANum::Start(j) => { d.mech.edit(JointId::new(j), |q| q.start = v).map_err(why)?; holds(d) }
                ANum::Pitch(j) => { d.mech.edit(JointId::new(j), |q| q.kind = Joins::Screw { pitch: v }).map_err(why)?; holds(d) }
                ANum::LinkA(l) => super::linking::set(d, l, |c| match c.how.clone() { Way::Gears { b, teeth, inside, .. } => rescale(c, Way::Gears { a: v, b, teeth, inside }), Way::Belt { b, teeth, crossed, .. } => rescale(c, Way::Belt { a: v, b, teeth, crossed }), Way::Rack { .. } => rescale(c, Way::Rack { turn: v }), _ => { let k = v / c.ratio; (c.ratio, c.offset) = (v, None); for w in &mut c.with { w.1 *= k; } Ok(()) } }),
                ANum::LinkB(l) => super::linking::set(d, l, |c| match c.how.clone() { Way::Gears { a, teeth, inside, .. } => rescale(c, Way::Gears { a, b: v, teeth, inside }), Way::Belt { a, teeth, crossed, .. } => rescale(c, Way::Belt { a, b: v, teeth, crossed }), _ => Ok(()) }),
                ANum::LinkShift(l) => { let own = d.drives.get(&l).is_some_and(|q| q.own); let r = super::linking::set(d, l, |c| { c.offset = Some(v); Ok(()) }); if let Some(q) = d.drives.get_mut(&l) { q.own = own; } r }
                ANum::At(c, i) => {
                    let id = CompId::new(c);
                    let mut p = d.mech.component(id).ok_or("This part is not there any more")?.place;
                    match i { 0 => p.at.x = v, 1 => p.at.y = v, _ => p.at.z = v }
                    d.mech.set_place(id, Place { ..p }).map_err(why)?;
                    if d.mech.joints_of(id).next().is_some() { holds(d)?; }
                    Ok(())
                }
                ANum::Secs(i) => { if let Some(p) = d.poses.get_mut(i) { p.secs = v; } Ok(()) }
                ANum::RunPer(i) => { if v == 0.0 { return Err("One turn has to move it, so not 0".into()); } if let Some(l) = d.runs.leads.get_mut(i as usize) { l.per = v; } Ok(()) }
                ANum::RunRubs(i) => { if let Some(l) = d.runs.leads.get_mut(i as usize) { l.rubs = v; } Ok(()) }
                ANum::RunZero(i) => { if let Some(l) = d.runs.leads.get_mut(i as usize) { l.zero = Some(v); } Ok(()) }
                ANum::RunFrom(i) => { if let Some(f) = d.runs.feels.get_mut(i as usize) { f.from = v; } Ok(()) }
                ANum::Cable(k, q) => {
                    let c = d.cables.get_mut(&k).ok_or("This cable is not there any more")?;
                    // a place that is typed holds there, on no face
                    let mut to = |s: u32, i: usize| { if let Some(s) = c.stop_mut(s) { s.at[i] = v; s.grip = Default::default(); } };
                    match q {
                        CNum::D => c.d = Some(v),
                        CNum::Wall => { if v * 2.0 >= app_cable::plan::across(c) { return Err("The wall is thicker than there is room for".into()); } c.wall = v; }
                        CNum::Bend => c.bend = Some(v),
                        CNum::Gap => c.gap = v,
                        CNum::Long => c.long = Some(v),
                        CNum::Spare => c.spare = v,
                        CNum::Mm2(i) => { if let Some(w) = c.wires.get_mut(i as usize) { w.mm2 = v; } }
                        CNum::X(s) => to(s, 0),
                        CNum::Y(s) => to(s, 1),
                        CNum::Z(s) => to(s, 2),
                    }
                    Ok(())
                }
                ANum::RunGrip => { d.runs.grip = v; Ok(()) }
                ANum::RunBounce => { d.runs.bounce = v; Ok(()) }
                ANum::RunTill(i) => { if let Some(f) = d.runs.feels.get_mut(i as usize) { f.till = v; } Ok(()) }
            }
        });
        if matches!(r, Ok(())) { self.dirty = true; if let ANum::Cable(k, CNum::D) = q { self.cable_thick(k); } }
        r
    }
    /// A line to pull a joint along, as far as it may go.
    pub fn joint_slider(&self, j: JointId, k: u8) -> El {
        let t = self.t;
        let Some((lo, hi)) = reach(self, j, k) else { return row() };
        let Some(v) = self.mech().and_then(|m| m.joint(j)).and_then(|q| q.values().get(k as usize).cloned()) else { return row() };
        let turns = v.lo.is_none() && v.hi.is_none() && self.mech().and_then(|m| m.joint(j)).is_some_and(|q| q.kind.values()[k as usize].0 == Unit::Degrees);
        let at = if turns { (v.now + 180.0).rem_euclid(360.0) - 180.0 } else { v.now };
        let f = (((at - lo) / (hi - lo).max(1e-9)).clamp(0.0, 1.0)) as f32;
        let zero = ((-lo / (hi - lo).max(1e-9)) as f32).clamp(0.0, 1.0);
        let firm = v.drive.is_some();
        let e = draw(move |b, w| {
            let (x0, x1, y) = (w.r.x + 7.0, w.r.right() - 7.0, w.r.mid().y);
            let x = x0 + (x1 - x0) * f;
            let z = x0 + (x1 - x0) * zero;
            b.fill(rect(x0, y - 1.5, x1 - x0, 3.0), 1.5, t.line);
            b.fill(rect(x.min(z), y - 1.5, (x - z).abs(), 3.0), 1.5, if firm { t.ink3 } else { t.blue });
            b.fill(rect(z - 0.5, y - 4.0, 1.0, 8.0), 0.0, t.ink3);
            let r = if w.hover { 7.0 } else { 6.0 };
            b.panel(rect(x - r, y - r, 2.0 * r, 2.0 * r), r, t.field, 1.5, if firm { t.ink3 } else { t.blue });
        }).id(("joint-slider", j.number(), k)).h(24.0).grow(1.0);
        if self.asm().is_some_and(|a| a.runs()) { e } else if firm { e.tip("It is held here", "", "Let go of it on the right to move it") } else { e.cursor(Cursor::Slide).drag(move |d| Some(act(move |a| a.joint_slide(j, k, d)))) }
    }
    fn joint_slide(&mut self, j: JointId, k: u8, d: Drag) {
        match d.phase {
            Phase::Start => { self.stop_typing(); self.asm_halt(); self.live = None; }
            Phase::Move => {
                let Some((lo, hi)) = reach(self, j, k) else { return };
                let f = f64::from((d.at.x - d.r.x - 7.0) / (d.r.w - 14.0).max(1.0)).clamp(0.0, 1.0);
                let Some(v) = self.mech().and_then(|m| m.joint(j)).and_then(|q| q.values().get(k as usize).cloned()) else { return };
                let mut to = lo + (hi - lo) * f;
                let unit = self.mech().and_then(|m| m.joint(j)).map(|q| q.kind.values()[k as usize].0);
                let step = if unit == Some(Unit::Degrees) { 1.0 } else if hi - lo > 40.0 { 0.5 } else { 0.1 };
                if f > 0.0 && f < 1.0 { to = (to / step).round() * step; }
                // a wheel that has gone round stays in the turn it is in
                if v.lo.is_none() && v.hi.is_none() && unit == Some(Unit::Degrees) { to += ((v.now + 180.0) / 360.0).floor() * 360.0; }
                // it goes as far as other joints let it
                self.asm_toward(ANum::Now(j.number(), k), v.now, to);
            }
            Phase::End => self.settle(),
            Phase::Stop => self.asm_back(),
        }
    }
    /// Sets a number, or as much of the way there as there is.
    pub fn asm_toward(&mut self, q: ANum, from: f64, to: f64) {
        if self.asm_set(q, to).is_ok() { return; }
        let ANum::Now(j, k) = q else { return };
        let Some(r) = self.mech().and_then(|m| m.range(JointId::new(j).val(k)).ok()) else { return };
        let to = to.clamp(r.lo.unwrap_or(f64::NEG_INFINITY), r.hi.unwrap_or(f64::INFINITY));
        if (to - from).abs() > 1e-9 { self.asm_set(q, to).ok(); }
    }
    pub fn anum(&self, q: ANum, at: &'static str) -> El { self.num(n(q), at, How::Plain) }
}
