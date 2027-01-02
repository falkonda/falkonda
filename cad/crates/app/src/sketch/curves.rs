//! What can be changed about a free curve after it was drawn: its points, the way it runs at each of them, and how full a conic is.
use ecad_say::{Said, say};
use super::Thing;
use super::alter::half_axes;
use super::draw::{FULL, FULL_FROM, FULL_TO};
use super::hand::centre;
use crate::app::App;
use crate::num::Info;
use app_doc::app_sketch::{ConKind, Entity, EntityId, PointId, Refusal, Sketch, Spline};
use app_doc::steps::Kind;
use std::sync::Arc;

pub const HALF: [&str; 2] = [ecad_say::code("sk half a"), ecad_say::code("sk half b")];
pub const FULLNESS: &str = "sk full";

pub fn spline(sk: &Sketch, id: EntityId) -> Option<Arc<Spline>> { if let Some(Entity::Spline(s)) = sk.entity(id) { Some(s) } else { None } }
/// The curve that this point makes, and whether the curve runs through it. A tip of a handle is not such a point.
pub fn curve_of(sk: &Sketch, p: PointId) -> Option<(EntityId, bool)> {
    sk.entities().iter().find_map(|e| { let Entity::Spline(s) = &e.what else { return None }; s.pts[..s.count()].contains(&p).then(|| (e.id, s.is_through())) })
}
/// The curve and its point that this one gives the direction or the bend for.
pub fn handle_of(sk: &Sketch, tip: PointId) -> Option<(EntityId, PointId)> {
    sk.entities().iter().find_map(|e| { let Entity::Spline(s) = &e.what else { return None }; s.handles().find(|h| h[1] == tip).map(|h| (e.id, h[0])) }).or_else(|| bend_of(sk, tip))
}
/// The curve and its end that this one says for how much it bends.
pub fn bend_of(sk: &Sketch, tip: PointId) -> Option<(EntityId, PointId)> {
    sk.entities().iter().find_map(|e| { let Entity::Spline(s) = &e.what else { return None }; s.bends().find(|h| h[2] == tip).map(|h| (e.id, h[0])) })
}
/// How a curve is called on its card.
pub fn sort(sk: &Sketch, id: EntityId) -> Said {
    if let Some(b) = sk.entity(id).as_ref().and_then(Entity::beside) { return if b.of.is_some() { say!("A copy at a distance. It follows the first one.") } else { say!("A copy at a distance. What it was copied from is gone.") }; }
    match (spline(sk, id), sk.rho(id)) {
        (Some(_), Some(r)) => if (r - 0.5).abs() < 1e-9 { say!("A parabola.") } else if r < 0.5 { say!("A part of an ellipse.") } else { say!("A hyperbola.") },
        (Some(s), None) => if s.is_through() { say!("It runs through its points.") } else { say!("Its points pull it.") },
        _ => Said::default(),
    }
}

impl App {
    fn picked_curve(&self) -> Option<EntityId> { let s = self.session()?; if let [Thing::Ent(e)] = s.sel[..] { s.sk.entity(e).is_some_and(|e| e.is_curve()).then_some(e) } else { None } }
    fn picked_point(&self) -> Option<PointId> { if let [Thing::Point(p)] = self.session()?.sel[..] { Some(p) } else { None } }
    /// The length of a half axis of the picked ellipse.
    pub fn half_kind(&self, k: &str) -> Option<ConKind> { let i = HALF.iter().position(|h| *h == k)?; Some(ConKind::Len(half_axes(&self.session()?.sk, self.picked_curve()?)?[i])) }
    pub fn full_info(&self) -> Option<Info> { let v = self.session()?.sk.rho(self.picked_curve()?)?; Some(Info { value: v, sign: "", kind: Kind::Length, min: FULL_FROM, max: FULL_TO, sum: None, drives: None, name: FULL.into() }) }
    pub fn full_set(&mut self, v: f64, done: bool) -> Result<(), Said> {
        let (Some(id), Some(s)) = (self.picked_curve(), self.session()) else { return Err(say!("This is not there any more")) };
        let mut t = s.sk.clone();
        t.set_rho(id, v).map_err(|r| r.why)?;
        self.commit(t, done);
        Ok(())
    }
    /// Changes the drawing, or says why it cannot be.
    fn alter_curve<R>(&mut self, f: impl FnOnce(&mut Sketch) -> Result<R, Refusal>) -> Option<R> {
        let mut t = self.session()?.sk.clone();
        match f(&mut t) { Ok(r) => { t.solve(); self.commit(t, true); Some(r) } Err(r) => { self.tell(&r.why, None); None } }
    }
    /// One more point on the picked curve, where it was clicked.
    pub fn add_curve_point(&mut self) {
        let Some(id) = self.picked_curve() else { return };
        let Some(at) = self.session().and_then(|s| s.at.or_else(|| centre(s, &Thing::Ent(id)))) else { return };
        if let Some(p) = self.alter_curve(|t| t.insert_point(id, at)) { self.pick_thing(Some(Thing::Point(p)), false, Some(at)); }
    }
    /// Gives the picked point of a curve a handle for its direction, or takes it away.
    pub fn flip_direction(&mut self) {
        let Some((p, s)) = self.picked_point().zip(self.session()) else { return };
        let Some((id, _)) = curve_of(&s.sk, p) else { return };
        let on = spline(&s.sk, id).is_some_and(|s| s.handle(p).is_none());
        if let Some(Some(line)) = self.alter_curve(|t| t.set_handle(id, p, on)) { self.pick_thing(Some(Thing::Ent(line)), false, None); }
    }
    /// Gives the picked end of a curve a point that says how much it bends there, or takes it away.
    pub fn flip_bend(&mut self) {
        let Some((p, s)) = self.picked_point().zip(self.session()) else { return };
        let Some((id, _)) = curve_of(&s.sk, p) else { return };
        let on = spline(&s.sk, id).is_some_and(|s| s.bend(p).is_none());
        if self.alter_curve(|t| t.set_bend(id, p, on)).is_some() && on && let Some(b) = self.session().and_then(|s| spline(&s.sk, id)?.bend(p)) {
            // its effect is seen best on the comb
            if let Some(s) = self.session_mut() { s.comb = true; }
            self.pick_thing(Some(Thing::Point(b)), false, None);
        }
    }
    /// Takes picked points off their curves. False if one of them is no such point.
    pub fn drop_curve_points(&mut self) -> bool {
        let Some(s) = self.session() else { return false };
        let l: Vec<PointId> = s.sel.iter().filter_map(|q| if let Thing::Point(p) = q { Some(*p) } else { None }).collect();
        if l.is_empty() || l.iter().any(|p| curve_of(&s.sk, *p).is_none() && handle_of(&s.sk, *p).is_none()) { return false; }
        let done = self.alter_curve(|t| {
            for p in l { if let Some((id, of)) = bend_of(t, p) { t.set_bend(id, of, false)?; } else if let Some((id, of)) = handle_of(t, p) { t.set_handle(id, of, false)?; } else if let Some((id, _)) = curve_of(t, p) { t.drop_point(id, p)?; } }
            Ok(())
        });
        if done.is_some() { self.pick_thing(None, false, None); }
        true
    }
}
