//! Frames at the desk: lines in space that are drawn by clicking or begin as a ready table, the profiles along them, the plates in their
//! corners and on their ends, and the list of what is cut.
use ecad_say::{code, Said, say, word};
use crate::app::App;
use crate::curve::Place;
use crate::kit::*;
use crate::num::{How, Info, N, doc};
use crate::theme::*;
use crate::tools::{Slot, Tool, whole};
use crate::view::V;
use crate::view::marks::{Ink, Plate};
use crate::view::tool::{big, set, small_num};
use crate::work::{Sel, Under, Work};
use app_doc::frames::{Cap, Frame as Bars, Gusset, Joint, Meet, Seat, Unlike, bar};
use app_doc::names::{Body, Edge, Face, Side};
use app_doc::norms::{FAMILIES, Family, Group, Make};
use app_doc::steps::{Bow, Curve, Does, Key, Kind, Num, On, Stop};
use app_doc::tables::material;
use app_doc::{At, Param, Step};
use app_engine::bars::Corner;
use app_engine::boards::Boards;
use app_engine::cuts::{self, List, mm};
use app_ui::el::{Cursor, Mods, Put, Side as Beside, To, col, draw, icon, row, text};
use app_ui::geom::{Pt, pt, rect};
use kern_math::Vec3;
use kern_occt::show::Sits;
use std::rc::Rc;

// ---- lines in space ----

/// A frame to begin with: its name, its icon, how large it is, its points as parts of that, and which of them are joined.
pub struct Ready { pub name: &'static str, pub say: &'static str, size: [f64; 3], more: Option<(&'static str, f64)>, at: &'static [[&'static str; 3]], rods: &'static [(usize, usize)] }
const LOW: [[&str; 3]; 8] = [["", "", ""], ["w", "", ""], ["w", "d", ""], ["", "d", ""], ["", "", "h"], ["w", "", "h"], ["w", "d", "h"], ["", "d", "h"]];
const TWICE: [[&str; 3]; 12] = [["", "", ""], ["w", "", ""], ["w", "d", ""], ["", "d", ""], ["", "", "h"], ["w", "", "h"], ["w", "d", "h"], ["", "d", "h"], ["", "", "m"], ["w", "", "m"], ["w", "d", "m"], ["", "d", "m"]];
pub const READY: [Ready; 4] = [
    Ready { name: word!("Table"), say: word!("four legs and four rails"), size: [1200.0, 700.0, 720.0], more: None, at: &LOW, rods: &[(4, 5), (5, 6), (6, 7), (4, 7), (0, 4), (1, 5), (2, 6), (3, 7)] },
    Ready { name: word!("Workbench"), say: word!("a table with a second ring of rails"), size: [1500.0, 700.0, 850.0], more: Some(("low", 250.0)), at: &TWICE, rods: &[(4, 5), (5, 6), (6, 7), (4, 7), (0, 4), (1, 5), (2, 6), (3, 7), (8, 9), (9, 10), (10, 11), (8, 11)] },
    Ready { name: word!("Box"), say: word!("all twelve edges"), size: [800.0, 600.0, 600.0], more: None, at: &LOW, rods: &[(0, 1), (1, 2), (2, 3), (0, 3), (4, 5), (5, 6), (6, 7), (4, 7), (0, 4), (1, 5), (2, 6), (3, 7)] },
    Ready { name: word!("Gate"), say: word!("flat, with a brace across"), size: [1500.0, 0.0, 1100.0], more: None, at: &[["", "", ""], ["w", "", ""], ["w", "", "h"], ["", "", "h"]], rods: &[(0, 1), (1, 2), (2, 3), (0, 3), (0, 2)] },
];

/// Lines between points in space, for a frame.
pub fn is_net(d: &Does) -> bool { matches!(d, Does::Curve(c) if c.how == Bow::Net) }
/// A tool that puts points into space.
pub fn draws(id: &str) -> bool { matches!(id, "curve" | "net") }

impl Work {
    /// The place on one of the lines of a net that the pointer is on, in whole steps from its beginning.
    pub fn on_rod(&self, p: Pt, c: &Curve, free: bool) -> Option<Vec3> {
        let all = self.stops(c);
        c.rods.iter().filter_map(|r| { let (a, b) = (*all.get(r.a as usize)?, *all.get(r.b as usize)?); let (off, q) = self.near_line(p, &[a, b])?; (off < 6.0).then_some((off, a, b, q)) }).min_by(|x, y| x.0.total_cmp(&y.0)).map(|(_, a, b, q)| {
            let (long, d) = (a.dist(b), (b - a).normalized().unwrap_or(Vec3::X));
            let s = a.dist(q);
            // its middle is what one mostly wants
            let half = self.eye().pixel(q) * 8.0;
            let s = if free { s } else if (s - long / 2.0).abs() < half { long / 2.0 } else { s.round().min(long) };
            a + d * s
        })
    }
    /// The point that the next line of a net begins at.
    pub fn pen(&self) -> Option<usize> { self.tool.as_ref().filter(|t| t.id == "net")?.spot }
    /// The line of a net under the pointer.
    pub fn rod_at(&self, p: Pt) -> Option<u32> {
        let t = self.tool.as_ref().filter(|t| t.id == "net")?;
        let Does::Curve(c) = &self.part.step(t.step?)?.does else { return None };
        let all = self.stops(c);
        c.rods.iter().filter_map(|r| Some((self.near_line(p, &[*all.get(r.a as usize)?, *all.get(r.b as usize)?])?.0, r.id))).filter(|x| x.0 < 6.0).min_by(|a, b| a.0.total_cmp(&b.0)).map(|x| x.1)
    }

    // ---- frames ----
    /// The lines that bars can lie on: of drawings, and in space. With the number of the line, 0 where only all of it counts.
    fn ways(&self, now: Option<u32>) -> Vec<(u32, u32, Vec<Vec3>)> {
        let Some(b) = &self.built else { return vec![] };
        let earlier = |id: u32| now.is_none_or(|n| self.part.index(id) < self.part.index(n));
        let free = |id: u32| earlier(id) && (self.unused(id) || now.and_then(|n| self.part.step(n)).is_some_and(|s| matches!(&s.does, Does::Frame(f) if f.of.contains(&id))));
        let mut out = vec![];
        for (id, f) in b.flats.iter().filter(|f| free(*f.0)) { for (n, l) in f.plan.lines.iter() { if !app_engine::lettering::is_letter(*n) { out.push((*id, *n, l.trace(0.0, 1.0).iter().map(|q| f.frame.to_world(Vec3::new(q.x, q.y, 0.0))).collect())); } } }
        for (id, l) in b.trails.iter().filter(|t| free(*t.0)) {
            let Some(d) = self.part.step(*id).map(|s| &s.does).filter(|d| crate::curve::is_curve(d)) else { continue };
            for (n, p) in l.iter() { out.push((*id, if is_net(d) { *n } else { 0 }, p.clone())); }
        }
        out
    }
    /// What a new frame goes along: what is picked, or else the newest lines that nothing was made of yet.
    pub fn frame_of(&self) -> Vec<u32> {
        let all = self.ways(None);
        let has = |k: u32| all.iter().any(|w| w.0 == k);
        let mut v: Vec<u32> = self.sel.iter().filter_map(|p| match p.what { Sel::Step(k) | Sel::Line(k, _) | Sel::Shape(k, _) if has(k) => Some(k), _ => None }).collect();
        v.dedup();
        if v.is_empty() { v = all.iter().map(|w| w.0).max_by_key(|k| (self.part.step(*k).is_some_and(|s| is_net(&s.does)), self.part.index(*k))).into_iter().collect(); }
        v
    }
    /// Lines of a drawing that have no bar in this frame.
    fn bare(&self, id: u32, f: &Bars) -> Vec<(u32, u32, Vec<Vec3>)> { self.ways(Some(id)).into_iter().filter(|(k, n, _)| !f.of.contains(k) || f.skip.contains(&(*k, *n))).collect() }
    fn bare_at(&self, p: Pt) -> Option<(u32, u32, Vec<Vec3>)> {
        let (id, f) = self.framing()?;
        self.bare(id, f).into_iter().filter_map(|w| Some((self.near_line(p, &w.2)?.0, w))).filter(|x| x.0 < 8.0).min_by(|a, b| a.0.total_cmp(&b.0)).map(|x| x.1)
    }
    /// The frame in hand.
    fn framing(&self) -> Option<(u32, &Bars)> { let id = self.tool.as_ref()?.step?; if let Does::Frame(f) = &self.part.step(id)?.does { Some((id, f)) } else { None } }
    /// Where its bars meet.
    fn corners(&self) -> &[Corner] { self.framing().and_then(|(id, _)| self.built.as_ref()?.step(id)).map_or(&[], |d| &d.did.corners) }
    fn corner_at(&self, p: Pt) -> Option<usize> { self.corners().iter().enumerate().map(|(i, c)| ((self.seen_at(c.at) - p).len(), i)).filter(|x| x.0 < 10.0).min_by(|a, b| a.0.total_cmp(&b.0)).map(|x| x.1) }
    /// The bar of a frame that something belongs to.
    pub fn bar_of(&self, s: &Sel) -> Option<Body> { let b = self.body_of(s)?; self.built.as_ref()?.bars.contains_key(&b).then_some(b) }
    /// The names of bars and plates, as they are ordered.
    pub fn bar_name(&self, b: Body) -> Option<Said> {
        let q = self.built.as_ref()?;
        if let Some(b) = q.bars.get(&b) { return Some(say!("{}, {} mm", b.section.name.strip_suffix(&b.section.size).filter(|s| !s.trim().is_empty()).unwrap_or(&b.section.name).trim(), mm(b.cut().len))); }
        q.plates.get(&b).map(|p| Said::known(p.name.clone()))
    }

    /// The ends of a bar that can be closed: the face of each, where it is, and whether nothing is there.
    fn ends_of(&self, b: Body) -> Vec<(Face, Vec3, bool)> {
        let (Some(bar), Some(s)) = (self.built.as_ref().and_then(|q| q.bars.get(&b)), self.shown.iter().find(|s| s.solid.id == b)) else { return vec![] };
        let Some(ends) = &bar.ends else { return vec![] };
        s.solid.faces.iter().filter(|f| f.step == b.step && f.copy == bar.key).filter_map(|f| { let i = match f.side { Side::Start(_) => 0, Side::End(_) => 1, _ => return None }; Some((*f, ends[i].at, ends[i].free)) }).collect()
    }
    /// All ends where nothing is.
    fn open_ends(&self) -> Vec<Face> { self.built.iter().flat_map(|q| q.bars.keys()).flat_map(|b| self.ends_of(*b)).filter(|e| e.2).map(|e| e.0).collect() }

    /// What a new cap goes on: the open ends of the bars that are picked, or of all.
    pub fn ends_to_close(&self) -> Vec<Face> {
        let (all, of) = (self.open_ends(), self.sel.iter().filter_map(|p| self.bar_of(&p.what)).collect::<Vec<_>>());
        let near: Vec<Face> = all.iter().filter(|f| of.iter().any(|b| b.step == f.step && self.built.as_ref().and_then(|q| q.bars.get(b)).is_some_and(|q| q.key == f.copy))).copied().collect();
        if near.is_empty() { all } else { near }
    }

    /// The inner corners of all frames that a plate fits into: its two faces, and where they meet.
    pub fn inner(&self) -> Vec<((Face, Face), Vec3)> {
        let Some(q) = &self.built else { return vec![] };
        let mut out: Vec<((Face, Face), Vec3)> = vec![];
        for d in &q.steps {
            for c in &d.did.corners {
                // each bar here with the ways it goes
                let mut arms: Vec<(Body, Vec3)> = vec![];
                for (k, last) in &c.ends { let b = Body { step: d.id, piece: *k }; if let Some(e) = q.bars.get(&b).filter(|b| b.is_straight()).and_then(|b| b.ends.as_ref()) { arms.push((b, e[usize::from(*last)].into)); } }
                for k in &c.past { let b = Body { step: d.id, piece: *k }; if let Some(e) = q.bars.get(&b).filter(|b| b.is_straight()).and_then(|b| b.ends.as_ref()) { arms.push((b, e[0].into)); arms.push((b, -e[0].into)); } }
                for i in 0..arms.len() { for j in i + 1..arms.len() {
                    let ((a, u), (b, v)) = (arms[i], arms[j]);
                    if a == b || u.dot(v).abs() > 0.95 { continue; }
                    // the outermost flat side of one that looks where the other goes
                    let side = |of: Body, along: Vec3, to: Vec3| -> Option<(Face, Vec3, f64)> {
                        let n = (to - along * to.dot(along)).normalized()?;
                        let s = self.shown.iter().find(|s| s.solid.id == of)?;
                        s.seen.faces.iter().zip(s.solid.faces.iter()).filter_map(|(f, name)| if let Sits::Plane { o, n: m } = f.sits && m.dot(n) > 1.0 - 1e-6 && name.step == of.step { Some((*name, m, o.dot(m))) } else { None }).max_by(|a, b| a.2.total_cmp(&b.2))
                    };
                    let (Some((fa, na, da)), Some((fb, nb, db))) = (side(a, u, v), side(b, v, u)) else { continue };
                    let c2 = na.dot(nb);
                    let w = na.cross(nb);
                    let Some(e) = w.normalized() else { continue };
                    let p = na * ((da - c2 * db) / (1.0 - c2 * c2)) + nb * ((db - c2 * da) / (1.0 - c2 * c2));
                    let p = p + e * (c.at - p).dot(e);
                    if out.iter().all(|o| o.1.dist(p) > 1e-3) { out.push(((fa, fb), p)); }
                } }
            }
        }
        out
    }
    fn inner_at(&self, p: Pt) -> Option<(Face, Face)> { self.inner().into_iter().map(|(f, q)| ((self.seen_at(q) - p).len(), f)).filter(|x| x.0 < 12.0).min_by(|a, b| a.0.total_cmp(&b.0)).map(|x| x.1) }

    /// What lies under the pointer for the tools of frames.
    pub fn under_frame(&self, p: Pt, t: &Tool) -> Option<Under> {
        if t.id == "frame" && (self.corner_at(p).is_some() || self.bare_at(p).is_some()) { return None; }
        if t.id == "gusset" && self.inner_at(p).is_some() { return None; }
        let own = t.step;
        let mut u = self.under(p, t.id != "endcap", false)?;
        match (t.id, &u.what) {
            // the whole bar is what one picks
            ("frame", s) => if let Some(b) = self.body_of(s).filter(|b| Some(b.step) == own) { u.what = Sel::Body(b); (u.face, u.edge) = (None, None); } else if !matches!(s, Sel::Edge(_)) { return None; },
            ("gusset", s) => if !matches!(s, Sel::Edge(_)) { return None; },
            _ => {}
        }
        Some(u)
    }
    /// Puts something into a field of these tools.
    pub fn put_frame(&self, own: u32, d: &mut Does, s: &Sel) -> Option<()> {
        match d {
            Does::Frame(f) => match s {
                Sel::Line(k, _) | Sel::Shape(k, _) | Sel::Step(k) => { if !self.ways(Some(own)).iter().any(|w| w.0 == *k) { return None; } if let Some(i) = f.of.iter().position(|q| q == k) { f.of.remove(i); f.skip.retain(|q| q.0 != *k); } else { f.of.push(*k); } }
                Sel::Edge(e) => { let (b, i) = self.find_edge(e)?; if !matches!(self.shown[b].solid.body.edges().ok()?.get(i)?.kind, kern_script::kernel::EdgeKind::Line { .. }) { return None; } if let Some(i) = f.edges.iter().position(|q| q == e) { f.edges.remove(i); } else { f.edges.push(*e); } }
                _ => return None,
            },
            Does::Cap(c) => {
                // a click on a cap takes it out
                if let Sel::Face(f) = s && f.step == own { let (b, _) = self.find_face(f)?; let n = self.shown[b].solid.id.piece as usize; if self.shown[b].solid.id.step != own || n >= c.ends.len() { return None; } c.ends.remove(n); return Some(()); }
                let at = self.tool.as_ref()?.hit;
                let l = self.ends_of(self.bar_of(s)?);
                let exact = if let Sel::Face(f) = s { l.iter().find(|e| e.0 == *f) } else { None };
                let e = exact.or_else(|| { let at = at?; l.iter().min_by(|a, b| a.1.dist(at).total_cmp(&b.1.dist(at))) })?.0;
                if let Some(i) = c.ends.iter().position(|q| *q == e) { c.ends.remove(i); } else { c.ends.push(e); }
            }
            Does::Gusset(g) => {
                let pair = match s { Sel::Edge(Edge { a, b, .. }) => (*a, *b), _ => return None };
                if let Some(i) = g.at.iter().position(|q| *q == pair) { g.at.remove(i); } else { g.at.push(pair); }
            }
            _ => return None,
        }
        Some(())
    }
    /// How a field of these tools is filled, in words.
    pub fn holds_frame(&self, d: &Does) -> Option<Said> {
        match d {
            Does::Frame(f) => {
                let mut l: Vec<Said> = f.of.iter().filter_map(|k| self.part.step(*k)).map(|s| Said::name(s.name.clone())).collect();
                if !f.edges.is_empty() { l.push(say!("{n} edge|{n} edges", n = f.edges.len())); }
                (!l.is_empty()).then(|| if f.skip.is_empty() { Said::join(l, ", ") } else { say!("{}, {} left out", Said::join(l, ", "), f.skip.len()) })
            }
            Does::Cap(c) => (!c.ends.is_empty()).then(|| say!("{n} end|{n} ends", n = c.ends.len())),
            Does::Gusset(g) => (!g.at.is_empty()).then(|| say!("{n} corner|{n} corners", n = g.at.len())),
            _ => None,
        }
    }
}

impl App {
    /// The first step of a frame, or the lines for one if there are none yet.
    pub fn begin_frame(&mut self) {
        let Some(w) = self.work() else { return };
        let of = w.frame_of();
        let edges: Vec<Edge> = w.sel.iter().filter_map(|p| if let Sel::Edge(e) = p.what { Some(e) } else { None }).collect();
        if of.is_empty() && edges.is_empty() {
            self.begin_net(true);
            self.tell(say!("A frame needs lines first. Take a ready one, or click your own"), None);
            return;
        }
        let of = if edges.is_empty() { of } else { vec![] };
        self.open_step("frame", Does::Frame(Bars { of, edges, ..self.last.frame.clone() }), Some(Slot::Drawing));
    }
    pub fn begin_net(&mut self, then: bool) {
        let on = self.work().and_then(|w| w.sel.first().and_then(|p| w.on_of(&p.what))).unwrap_or(On::Top);
        self.open_step("net", Does::Curve(Curve { how: Bow::Net, on, ..Default::default() }), Some(Slot::Stops));
        if then && let Some(t) = self.work_mut().and_then(|w| w.tool.as_mut()) { t.then = Some("frame"); }
    }
    /// The open tool is done, and what it was opened for goes on.
    pub fn tool_done(&mut self) {
        let next = self.tool().filter(|t| t.id == "net").and_then(|t| t.then.zip(t.step));
        self.leave_tool(true);
        if let Some((id, of)) = next && self.work().is_some_and(|w| w.part.step(of).is_some()) {
            self.open_step(id, Does::Frame(Bars { of: vec![of], ..self.last.frame.clone() }), Some(Slot::Drawing));
        }
    }
    /// Takes a ready frame. How wide, deep and high it is become parameters, so that one number changes all points that go by it.
    pub fn net_ready(&mut self, i: usize) {
        let Some(id) = self.tool().and_then(|t| t.step) else { return };
        let q = &READY[i];
        self.change(false, move |p| {
            let mut own = |name: &str, v: f64| {
                let id = std::iter::once(name.to_string()).chain((2..).map(|i| format!("{name}{i}"))).find(|n| !p.params.iter().any(|q| q.id == *n)).unwrap_or_default();
                p.params.push(Param { id: id.clone(), v: Num::from(v), note: format!("{}, {name}", q.name) });
                id
            };
            let w = own("width", q.size[0]);
            let d = if q.size[1] > 0.0 { own("depth", q.size[1]) } else { String::new() };
            let h = own("height", q.size[2]);
            let m = q.more.map_or(String::new(), |(n, v)| own(n, v));
            let of = |s: &str| Num(match s { "w" => w.clone(), "d" => d.clone(), "h" => h.clone(), "m" => m.clone(), _ => "0".into() });
            if let Some(s) = p.step_mut(id) && let Does::Curve(c) = &mut s.does {
                let from = c.stops.len();
                c.stops.extend(q.at.iter().map(|a| Stop { x: of(a[0]), y: of(a[1]), z: of(a[2]), ..Default::default() }));
                for (a, b) in q.rods { c.rod(from + a, from + b); }
            }
            Ok(())
        }).ok();
        if let Some(t) = self.work_mut().and_then(|w| w.tool.as_mut()) { t.spot = None; t.next = None; }
        self.show_all_soon();
    }
    fn show_all_soon(&mut self) { self.dirty = true; if let Some(w) = self.work_mut() { w.own_view = true; } }
    /// A click with lines in space in hand. A point goes there, joined with the one before. A click on a point joins it too, or takes it.
    pub fn net_click(&mut self, p: Pt, m: Mods) {
        let Some(w) = self.work() else { return };
        let Some(t) = w.tool.as_ref() else { return };
        let near = w.stop_near(p, t.step);
        // a press on a point has put it into the hand already
        let pen = if near.is_some() { t.was } else { t.spot };
        let spot = match near {
            Some(i) if pen == Some(i) => None,
            Some(i) => { if let Some(j) = pen { self.alter_tool(|d| if let Does::Curve(c) = d { c.rod(j, i); }); } Some(i) }
            None => {
                let Some(q) = w.stop_at(p, m.alt, None) else { return };
                let mut n = 0;
                self.alter_tool(|d| if let Does::Curve(c) = d { let mut s = Stop::default(); q.put(&mut s); c.stops.push(s); n = c.stops.len() - 1; if let Some(j) = pen { c.rod(j, n); } });
                Some(n)
            }
        };
        // the view stands still under the hand
        if let Some(w) = self.work_mut() { w.own_view = false; if let Some(t) = &mut w.tool { (t.spot, t.was, t.next, t.hit) = (spot, None, None, None); t.guides.clear(); } }
        self.dirty = true;
    }
    /// A point that is dragged. A place that goes by a parameter takes the parameter along, and what does not change keeps its words.
    pub fn net_drag(&mut self, id: u32, i: usize, q: Place) {
        if let Some(w) = self.work_mut() { w.own_view = false; }
        let tied = q.tie.is_some() || self.work().and_then(|w| w.part.step(id)).is_some_and(|s| matches!(&s.does, Does::Curve(c) if c.stops.get(i).is_some_and(|s| s.tie.is_some())));
        self.change(true, |p| {
            if tied { if let Some(Does::Curve(c)) = p.step_mut(id).map(|s| &mut s.does) && let Some(s) = c.stops.get_mut(i) { q.put(s); } return Ok(()); }
            for (k, v) in [("x", q.at.x), ("y", q.at.y), ("z", q.at.z)] {
                let at = At::Step(id, Key(k, i as u32));
                let now = p.text(&at).and_then(|t| p.values_at(&at).of(&t).ok());
                if now.is_none_or(|n| (n - v).abs() > 1e-6) { p.set_value(&at, app_doc::sums::round4(v))?; }
            }
            Ok(())
        }).ok();
    }
    /// The pen is lifted. True if there was one.
    pub fn net_lift(&mut self) -> bool {
        let Some(t) = self.work_mut().and_then(|w| w.tool.as_mut()).filter(|t| t.id == "net" && t.spot.is_some()) else { return false };
        (t.spot, t.was, t.next) = (None, None, None);
        t.guides.clear();
        self.dirty = true;
        true
    }
    /// Takes out the point in hand, or the line that is pointed at.
    pub fn net_drop(&mut self) {
        let (spot, rod) = (self.work().and_then(Work::pen), self.at.and_then(|p| self.work()?.rod_at(p)));
        self.alter_tool(|d| if let Does::Curve(c) = d { if let Some(i) = spot { c.drop_stop(i); } else if let Some(r) = rod { c.rods.retain(|q| q.id != r); } });
        if let Some(t) = self.work_mut().and_then(|w| w.tool.as_mut()) { t.spot = None; }
    }

    /// A click with a frame in hand: a corner goes on to the next way to be cut, a line without a bar gets one, a bar is taken into the hand.
    pub fn frame_click(&mut self, p: Pt) -> bool {
        let Some(w) = self.work() else { return false };
        if let Some(i) = w.corner_at(p) { let q = w.seen_at(w.corners()[i].at); self.corner_menu(i, q); return true; }
        if let Some((k, n, _)) = w.bare_at(p) {
            self.alter_tool(|d| if let Does::Frame(f) = d { if f.of.contains(&k) { f.skip.retain(|s| *s != (k, n)); } else { f.of.push(k); } });
            return true;
        }
        let Some((id, _)) = w.framing() else { return false };
        let Some(t) = &w.tool else { return false };
        match w.under_frame(p, t).map(|u| u.what) {
            Some(Sel::Body(b)) if b.step == id => { let k = b.piece as usize; if let Some(t) = self.work_mut().and_then(|w| w.tool.as_mut()) { t.spot = if t.spot == Some(k) { None } else { Some(k) }; } self.dirty = true; true }
            Some(Sel::Edge(e)) => { self.give(&Sel::Edge(e)); true }
            _ => { if let Some(t) = self.work_mut().and_then(|w| w.tool.as_mut()) { t.spot = None; } self.dirty = true; true }
        }
    }
    pub fn gusset_click(&mut self, p: Pt) -> bool {
        let Some(q) = self.work().and_then(|w| w.inner_at(p)) else { return false };
        self.alter_tool(|d| if let Does::Gusset(g) = d { if let Some(i) = g.at.iter().position(|x| *x == q) { g.at.remove(i); } else { g.at.push(q); } });
        true
    }
    /// How the bars of one corner are cut.
    fn corner_menu(&mut self, i: usize, at: Pt) {
        let Some(w) = self.work() else { return };
        let (Some(c), Some((id, f))) = (w.corners().get(i), w.framing()) else { return };
        let _ = id;
        let own = f.joints.iter().any(|j| c.ends.contains(&(j.bar, j.last)));
        let ends = c.ends.clone();
        let Some(first) = ends.first().copied() else { return };
        let put = |how: Meet, lead: u32| { let ends = ends.clone(); set(move |d| if let Does::Frame(f) = d { f.joints.retain(|j| !ends.contains(&(j.bar, j.last))); f.joints.push(Joint { bar: first.0, last: first.1, how: how.clone(), first: lead }); }) };
        let mut l = vec![];
        if c.past.is_empty() && ends.len() > 1 {
            l.push(entry(None, say!("Mitred"), put(Meet::Mitre, 0)).on(c.how == Meet::Mitre).value(say!("all cut slanted")));
            for (k, _) in &ends { let k = *k; let n = self.bar_told(id, k); l.push(entry(None, say!("{n} runs through"), put(Meet::Butt, k)).on(c.how == Meet::Butt && c.first == k)); }
        } else { l.push(entry(None, say!("Cut to fit"), put(Meet::Butt, 0)).on(c.how != Meet::Square)); }
        l.push(entry(None, say!("Square"), put(Meet::Square, 0)).on(c.how == Meet::Square).value(say!("each ends where its line ends")));
        if own { let ends = ends.clone(); l.push(divider()); l.push(entry(None, say!("Like the other corners"), set(move |d| if let Does::Frame(f) = d { f.joints.retain(|j| !ends.contains(&(j.bar, j.last))); }))); }
        self.open_menu(To::Box(rect(at.x, at.y, 1.0, 1.0)), Beside::Below, l);
    }
    /// A bar in a few words, for a menu: how long it is and which way it goes.
    fn bar_told(&self, step: u32, k: u32) -> Said {
        let Some(b) = self.work().and_then(|w| w.built.as_ref()).and_then(|q| q.bars.get(&Body { step, piece: k })) else { return say!("This bar") };
        let d = b.ends.as_ref().map_or(Vec3::Z, |e| e[0].into);
        let way = if d.z.abs() > 0.99 { say!("The upright") } else if d.z.abs() > 0.01 { say!("The slanted") } else if d.x.abs() > 0.99 { say!("The one along X") } else if d.y.abs() > 0.99 { say!("The one along Y") } else { say!("The level") };
        if way.contains("along") { way.into() } else { say!("{way} one") }
    }

    // ---- the cut list ----
    pub fn open_cuts(&mut self) {
        self.leave_open();
        if self.tool().is_some() { self.leave_tool(true); }
        let Some(w) = self.work() else { return };
        let id = w.id;
        if w.built.as_ref().is_none_or(|b| b.bars.is_empty() && b.plates.is_empty()) && w.planks().is_empty() { self.tell(say!("There are no bars and no boards yet, so there is nothing to cut"), Some((say!("Make a cabinet"), act(|a| a.start("cabinet"))))); return; }
        self.close_picture();
        self.close_paper();
        self.close_trial();
        self.close_make();
        self.close_flat();
        self.close_print();
        self.close_mill();
        self.close_nest();
        self.close_norms();
        self.close_wear();
        self.close_stock();
        self.cuts = Some(Cuts { work: id, made: None, open: None });
        self.dirty = true;
    }
    pub fn close_cuts(&mut self) -> bool { self.dirty = true; self.cuts.take().is_some() }
    /// The list that is open, worked out once for every state of the part.
    pub fn cuts_tick(&mut self) {
        let Some(c) = &self.cuts else { return };
        let (id, had) = (c.work, c.made.as_ref().map(|m| m.0));
        let ok = self.here == Some(id) && self.work().is_some_and(|w| w.tool.is_none() && !w.drawing()) && self.page().is_none() && self.paper().is_none() && self.test().is_none() && self.laid().is_none() && self.prints().is_none() && self.mills().is_none() && self.makes().is_none() && self.cloths().is_none() && self.nests().is_none();
        if !ok { self.cuts = None; self.dirty = true; return; }
        let Some(w) = self.work() else { return };
        if had == Some(w.have) { return; }
        let made = w.built.as_ref().map(|b| (w.have, Rc::new(cuts::list(&w.part, b)), w.sawn()));
        if let Some(c) = &mut self.cuts { c.made = made; }
        self.dirty = true;
    }
    pub fn cuts_info(&self, k: &str) -> Option<Info> {
        let (value, min, max, name) = match k { "cut stock" => (self.last.stock, 100.0, 24000.0, say!("Bars are sold in")), "cut saw" => (self.last.saw, 0.0, 20.0, say!("The saw takes")), _ => return None };
        Some(Info { value, sign: "", kind: Kind::Length, min, max, sum: None, drives: None, name: name.into() })
    }
    pub fn cuts_number(&mut self, k: &str, v: f64) { match k { "cut stock" => self.last.stock = v, "cut saw" => self.last.saw = v, _ => {} } self.dirty = true; }
    pub fn cut_list(&self) -> List { self.work().and_then(|w| Some(cuts::list(&w.part, w.built.as_ref()?))).unwrap_or_default() }
    pub fn save_cuts(&mut self) {
        let name = say!("{} cut list.csv", crate::files::safe(&self.work().map_or(String::new(), |w| w.part.name.clone())));
        crate::dialog::save(self, say!("Save the cut list"), name.clone(), (say!("Table"), "csv"), move |a, p| match a.write_cuts(&p) { Ok(()) => { let q = p.clone(); a.tell(&say!("Saved in {}", crate::files::short(&p)), Some((say!("Show it"), act(move |a| a.show_file(&q))))); } Err(e) => a.tell(&say!("It could not be saved: {e}"), None) });
    }
    pub fn write_cuts(&self, p: &std::path::Path) -> Result<(), Said> { 
        if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("dxf")) { return self.write_boards(p).map(|_| ()); }
        let (l, b) = (self.cut_list(), self.board_list());
        let mut s = if l.is_empty() { String::new() } else { l.csv(self.last.stock, self.last.saw) };
        if !b.is_empty() { if !s.is_empty() { s.push('\n'); } s += &b.csv(l.rows.len() + l.plates.len() + 1); }
        app_doc::file::replace(p, s.as_bytes())
    }
    pub fn board_list(&self) -> Rc<Boards> { self.work().map(Work::sawn).unwrap_or_default() }
    pub fn cuts_open(&mut self, i: usize) { if let Some(c) = &mut self.cuts { c.open = (c.open != Some(i)).then_some(i); } self.dirty = true; }
    /// One file for each kind of board, for the drill, the mill or the laser.
    pub fn save_boards(&mut self) {
        let name = format!("{}.dxf", crate::files::safe(&self.work().map_or(String::new(), |w| w.part.name.clone())));
        crate::dialog::save(self, say!("Save the boards, one file for each kind"), Said::name(name), (say!("DXF drawing"), "dxf"), move |a, p| match a.write_boards(&p) { Ok(n) => { let q = p.parent().map_or(p.clone(), std::path::Path::to_path_buf); a.tell(say!("{n} file is in {}|{n} files are in {}", crate::files::short(&q), n = n), Some((say!("Show them"), act(move |a| a.show_file(&q))))); } Err(e) => a.tell(say!("They could not be saved: {e}"), None) });
    }
    pub fn write_boards(&self, p: &std::path::Path) -> Result<usize, Said> {
        let first = { let l = self.cut_list(); l.rows.len() + l.plates.len() + 1 };
        let l = crate::wood::files(&self.board_list(), first, p);
        for (to, s) in &l { app_doc::file::replace(to, s.as_bytes())?; }
        Ok(l.len())
    }
    pub fn cuts_show(&mut self, l: &[Body]) {
        self.cuts = None;
        self.pick_at(None, false);
        for b in l { self.pick_at(Some(crate::work::Picked { what: Sel::Body(*b), at: None }), true); }
        self.dirty = true;
    }
}

/// The cut list in words, for a command.
pub fn report(a: &App) -> Result<String, String> {
    let (l, b) = (a.cut_list(), a.board_list());
    if l.is_empty() && b.is_empty() { return Err("There are no bars and no boards in this part".into()); }
    let mut out = crate::wood::told(&b, l.rows.len() + l.plates.len() + 1);
    for (i, r) in l.rows.iter().enumerate() {
        let more = Said::join([r.ends(), r.note()], ", ").english().to_string();
        out.push(format!("{}. {} × {}, {} mm, {more}", i + 1, r.count(), r.name, mm(r.cut.len)));
    }
    for (i, p) in l.plates.iter().enumerate() { out.push(format!("{}. {} × {}", l.rows.len() + i + 1, p.bodies.len(), p.name)); }
    for b in l.buy(a.last.stock, a.last.saw) {
        out.push(format!("To buy: {} × {} mm {}", b.bars.len(), fmt(a.last.stock, 1), b.name));
        if !b.long.is_empty() { out.push(format!("Longer than a bar: {}", b.long.iter().map(|i| (i + 1).to_string()).collect::<Vec<_>>().join(", "))); }
    }
    out.push(format!("Together {}", grams(l.grams() + b.grams()).english()));
    Ok(out.join("\n"))
}

/// The cut list while it is open.
pub struct Cuts { work: u32, made: Option<(u64, Rc<List>, Rc<Boards>)>, /** The board whose holes show. */ open: Option<usize> }

// ---- on the stage ----

pub fn overlay(v: &mut V<'_>, plate: &mut Plate, w: &Work, tool: &Tool) {
    let (a, t) = (v.a, v.t);
    let dot = |plate: &mut Plate, p: Vec3, r: f32, c: app_ui::geom::Color| { let p = w.seen_at(p); plate.inks.push(Ink::Dot(p, r + 1.5, t.halo)); plate.inks.push(Ink::Dot(p, r, c)); };
    match (tool.id, a.tool_step().map(|s| &s.does)) {
        ("net", Some(Does::Curve(c))) => {
            let all = w.stops(c);
            // the lines show also while they are still worked out
            for r in &c.rods { if let (Some(p), Some(q)) = (all.get(r.a as usize), all.get(r.b as usize)) { plate.line(vec![w.seen_at(*p), w.seen_at(*q)], 2.0, t.blue, false); } }
            if tool.spot.is_none() && tool.next.is_none() && let Some(p) = a.at && w.stop_near(p, tool.step).is_none() && let Some(r) = w.rod_at(p).and_then(|k| c.rods.iter().find(|r| r.id == k)) && let (Some(p), Some(q)) = (all.get(r.a as usize), all.get(r.b as usize)) { plate.line(vec![w.seen_at(*p), w.seen_at(*q)], 3.5, t.orange, false); }
            let f = w.frame(&c.on);
            if let (Some(q), Some(l), Some(f)) = (tool.next, tool.spot.and_then(|i| all.get(i)), &f) { plate.line(vec![w.seen_at(*l), w.seen_at(f.to_world(q))], 1.25, t.blue, true); }
            for (i, p) in all.iter().enumerate() { let on = tool.spot == Some(i); dot(plate, *p, if on { 5.0 } else { 3.5 }, if on { t.orange } else if c.stops[i].tie.is_some() { t.teal } else { t.blue }); }
            if let (Some(q), Some(f)) = (tool.next, &f) {
                let at = f.to_world(q);
                plate.inks.push(Ink::Dot(w.seen_at(at), 3.0, t.orange));
                let words = match tool.spot.and_then(|i| all.get(i)) { Some(o) => say!("{} mm", fmt(at.dist(*o), 2)), _ => Said::name(format!("{}, {}, {}", fmt(q.x, 2), fmt(q.y, 2), fmt(q.z, 2))) };
                crate::view::stage::tag(v, plate, w.seen_at(at) + pt(20.0, 24.0), words.clone());
            }
        }
        ("frame", Some(Does::Frame(f))) => {
            let Some(id) = tool.step else { return };
            let hot = a.at.and_then(|p| w.bare_at(p));
            for (k, n, l) in w.bare(id, f) { let on = hot.as_ref().is_some_and(|h| (h.0, h.1) == (k, n)); plate.line(l.iter().map(|q| w.seen_at(*q)).collect(), if on { 3.0 } else { 1.75 }, if on { t.orange } else { t.blue.fade(0.7) }, !on); }
            let hot = a.at.and_then(|p| w.corner_at(p));
            for (i, c) in w.corners().iter().enumerate() {
                let own = f.joints.iter().any(|j| c.ends.contains(&(j.bar, j.last)));
                dot(plate, c.at, if hot == Some(i) { 6.0 } else { 4.0 }, if own { t.orange } else { t.blue });
            }
            if let Some(b) = tool.spot.and_then(|k| w.built.as_ref()?.bars.get(&Body { step: id, piece: k as u32 })) && let Some(e) = &b.ends { plate.line(vec![w.seen_at(e[0].at), w.seen_at(e[1].at)], 2.5, t.orange, false); }
            if hot.is_some() && let Some(p) = a.at { crate::view::stage::tag(v, plate, p + pt(20.0, 24.0), say!("How this corner is cut")); }
        }
        ("gusset", Some(Does::Gusset(g))) => {
            let hot = a.at.and_then(|p| w.inner_at(p));
            for (f, p) in w.inner() { let on = g.at.contains(&f); dot(plate, p, if hot == Some(f) { 6.5 } else { 4.5 }, if on { t.orange } else { t.blue }); }
        }
        ("endcap", Some(Does::Cap(c))) => for b in w.built.iter().flat_map(|q| q.bars.keys()) { for (f, p, free) in w.ends_of(*b) { if free && !c.ends.contains(&f) { dot(plate, p, 4.0, t.blue); } } },
        _ => {}
    }
}

/// What the bar at the bottom says.
pub fn hint(a: &App, id: &str) -> Option<Said> {
    let w = a.work()?;
    Some(match id {
        "net" if w.pen().is_some() => say!("**Click** where the line goes on, or a point to join it, **drag** a point to move it, **Esc** lifts the pen, **Del** takes the point out"),
        "net" => say!("**Click** where a line begins, on a point or on a line, **Del** over a line takes it out, **Enter** when done"),
        "frame" => say!("**Click** a bar to change it alone, a dot to choose how the corner is cut, a line to give it a bar, **Enter** when done"),
        "endcap" => say!("**Click** a bar near the end that gets a cap, **Enter** when done"),
        "gusset" => say!("**Click** the dots in the corners that get a plate, **Enter** when done"),
        _ => return None,
    })
}

// ---- the cards ----

fn small_words(t: T, s: &str) -> El { para(s, size(14.0), t.ink3).margin(6.0, 0.0, 0.0, 0.0) }

pub fn net(v: &V<'_>, w: &Work, s: &Step, c: &Curve, on: El, long: Option<El>) -> El {
    let (a, t) = (v.a, v.t);
    let mut e = section(t, true);
    if c.stops.is_empty() {
        e = e.kid(label(t, say!("Begin with a ready one")));
        for (i, q) in READY.iter().enumerate() { e = e.kid(row().id(("ready", i)).min_h(42.0).pad(9.0, 3.0).margin(0.0, -9.0, 0.0, -9.0).gap(11.0).round(R2).cursor(Cursor::Hand).hover(t.hover).press(t.press).click(act(move |a| a.net_ready(i))).kid(sketched(t, q)).kid(col().grow(1.0).kid(line(q.name, body(), t.ink)).kid(line(q.say, small(), t.ink3)))); }
        return e.kid(small_words(t, word!("Or click your own points: in the empty space, on the part, or on a corner. Each one is joined with the one before. Close to an axis the line goes straight along it."))).kid(on);
    }
    // the parameters that its points go by
    let used: Vec<&Param> = w.part.params.iter().filter(|p| c.stops.iter().any(|s| [&s.x, &s.y, &s.z].into_iter().any(|n| n.0 == p.id))).collect();
    for p in &used { let mut name = p.id.clone(); if let Some(c) = name.get_mut(0..1) { c.make_ascii_uppercase(); } e = e.kid(big(v, &name, N::Doc(At::Param(p.id.clone())), None)); }
    if !used.is_empty() { e = e.kid(small_words(t, word!("Every point that goes by one of these follows it"))); }
    e = e.kid(on).kid(label(t, say!("Points: X, Y, Z")));
    let now = w.tool.as_ref().and_then(|t| t.spot);
    let count_of = |i: usize| c.rods.iter().filter(|r| r.a as usize == i || r.b as usize == i).count();
    for i in 0..c.stops.len() {
        let k = |x: &'static str| doc(s.id, Key(x, i as u32));
        let r = row().id(("stop", i)).min_h(32.0).pads(0.0, 0.0, 0.0, 6.0).margin(0.0, -6.0, 0.0, -6.0).gap(4.0).round(R2).cursor(Cursor::Hand).click(act(move |a| if let Some(t) = a.work_mut().and_then(|w| w.tool.as_mut()) { t.spot = Some(i); }))
            .kid(if c.stops[i].tie.is_some() { icon("link", 16.0).ink(t.teal) } else { text((i + 1).to_string(), small().even()).ink(if count_of(i) == 0 { t.orange } else { t.ink3 }).w(20.0) }).kids(["x", "y", "z"].map(|x| a.num(k(x), "tool", How::Plain).grow(1.0)))
            .kid(ib_small(t, "close", false, act(move |a| { a.alter_tool(|d| if let Does::Curve(c) = d { c.drop_stop(i); }); if let Some(t) = a.work_mut().and_then(|w| w.tool.as_mut()) { t.spot = None; } })).tip(say!("Take it out"), "Del", ""));
        e = e.kid(if now == Some(i) { r.fill(t.blue_soft) } else { r.hover(t.hover) });
        if now == Some(i) && c.stops[i].tie.is_some() { e = e.kid(row().margin(6.0, 0.0, 6.0, 20.0).kid(chip(t, Some("link"), say!("Let go"), act(move |a: &mut App| a.stop_free(i))))); }
    }
    let lone = (0..c.stops.len()).filter(|i| count_of(*i) == 0).count();
    if lone > 0 && c.stops.len() > 1 { e = e.kid(small_words(t, if lone == 1 { word!("One point has no line. Click it, then another one.") } else { word!("Some points have no line. Click one, then another one.") })); }
    e.maybe(long)
}
/// A small picture of a ready frame.
fn sketched(t: T, q: &'static Ready) -> El {
    draw(move |b, n| {
        let at = |s: &[&str; 3]| { let g = |i: usize, k: &str| if s[i] == k { 1.0f32 } else if s[i] == "m" { 0.35 } else { 0.0 }; let (x, y, z) = (g(0, "w"), g(1, "d"), g(2, "h")); pt(n.r.x + 3.0 + x * 17.0 + y * 8.0, n.r.y + n.r.h - 4.0 - z * 15.0 - y * 6.0) };
        for (i, j) in q.rods { b.line(at(&q.at[*i]), at(&q.at[*j]), 1.5, t.ink2); }
    }).size(32.0, 28.0)
}

fn families() -> impl Iterator<Item = &'static Family> { FAMILIES.iter().filter(|f| f.group == Group::Profiles) }
/// A frame gets another profile, in the size that is nearest to what it had.
fn take_family(f: &mut Bars, q: &'static Family) {
    let wide = |f: &Family, s: &str| f.make(s).map_or(0.0, |m| outer(&m));
    let had = f.family().map_or(40.0, |o| wide(o, &f.size));
    f.size = if q.sizes().contains(&f.size.as_str()) { f.size.clone() } else { q.sizes().into_iter().min_by(|a, b| (wide(q, a) - had).abs().total_cmp(&(wide(q, b) - had).abs())).unwrap_or(q.usual).to_string() };
    f.kind = q.id.into();
    f.own = 0;
    for u in &mut f.unlike { u.size.clear(); }
}
/// How large a profile is.
fn outer(m: &Make) -> f64 {
    match *m { Make::Box { w, h, .. } => w.max(h), Make::Round { d, .. } => d, Make::Flat { w, .. } => w, Make::Angle { a, .. } => a, Make::Beam { h, .. } => h, Make::Slots { m, .. } => m, _ => 40.0 }
}
fn size_menu(a: &mut App, k: u64, f: &'static Family, now: String, write: impl Fn(&mut Bars, &str) + 'static) {
    let write = Rc::new(write);
    let l = f.sizes().into_iter().map(|s| { let w = write.clone(); entry(None, s, set(move |d| if let Does::Frame(q) = d { w(q, s); })).on(s == now) }).collect();
    a.open_menu(To::Key(k), Beside::BelowEnd, l);
}
fn one<'a>(f: &'a mut Bars, k: u32) -> &'a mut Unlike { let i = f.unlike.iter().position(|u| u.bar == k).unwrap_or_else(|| { f.unlike.push(Unlike { bar: k, ..Default::default() }); f.unlike.len() - 1 }); &mut f.unlike[i] }

pub fn frame(v: &V<'_>, w: &Work, s: &Step, f: &Bars, lines: El) -> El {
    let t = v.t;
    let id = s.id;
    let n = |k: &'static str| doc(id, Key::new(k));
    let pair = |name: Said, e: El| row().min_h(38.0).gap(8.0).justify(Put::Between).kid(line(name, body(), t.ink2)).kid(e);
    let own_step = w.part.step(f.own).map(|s| s.name.clone());
    let kind = f.family().map_or(own_step.map_or_else(|| say!("Own drawing"), Said::name), |f| Said::known(f.name));
    let mut e = section(t, true).kid(lines).kid(pair(say!("Profile"), select(t, "frame kind", None, &kind, 30.0, |a, k| a.kinds_menu(k)).max_w(196.0)));
    if let Some(q) = f.family() { let now = f.size.clone(); e = e.kid(pair(say!("Size"), select(t, "frame size", None, &f.size, 30.0, move |a, k| size_menu(a, k, q, now.clone(), |f, s| f.size = s.into())).max_w(196.0))); }
    let b = |name: Said, m: Meet| { let on = f.meet == m; (None, name, on, set(move |d| if let Does::Frame(f) = d { f.meet = m.clone(); })) };
    e = e.kid(label(t, say!("Corners"))).kid(seg(t, "meet", true, vec![b(say!("Mitred"), Meet::Mitre), b(say!("Butted"), Meet::Butt), b(say!("Square"), Meet::Square)]));
    e = e.kid(small_words(t, match f.meet { Meet::Mitre => word!("Both bars are cut slanted, so no open end shows. A third one ends at them."), Meet::Butt => word!("The upright or longest bar runs through, the others end at it."), Meet::Square => word!("Every bar is cut square where its line ends. In the corners they overlap.") }));
    let own = f.joints.len();
    if own > 0 { e = e.kid(row().margin(6.0, 0.0, 0.0, 0.0).kid(link(t, &say!("{} of its own. Make them alike", say!("{n} corner|{n} corners", n = own)), set(|d| if let Does::Frame(f) = d { f.joints.clear(); })))); }

    // where the line runs through the profile
    let spot = f.spot;
    let mut grid = col().gap(3.0).pad(4.0, 4.0).round(R2).fill(t.well);
    for r in (0..3u32).rev() { let mut l = row().gap(3.0); for c in 0..3u32 { let k = r * 3 + c; l = l.kid(row().id(("spot", k as usize)).size(24.0, 24.0).round(4.0).justify(Put::Center).align(Put::Center).cursor(Cursor::Hand).hover(t.hover).click(set(move |d| if let Does::Frame(f) = d { f.spot = k; })).kid(draw(move |b, n| b.disc(n.r.mid(), if spot == k { 5.0 } else { 3.0 }, if spot == k { t.blue } else { t.ink3 }, 0.0, app_ui::geom::Color::NONE)).size(12.0, 12.0)).tip(SPOTS[k as usize], "", "")); } grid = grid.kid(l); }
    let mut e2 = section(t, false).kid(row().gap(12.0).justify(Put::Between).align(Put::Center).kid(col().grow(1.0).kid(line(say!("The line runs"), body(), t.ink2)).kid(para(SPOTS[(spot as usize).min(8)], small(), t.ink3))).kid(grid));
    let quarter = ib(t, "turn", false, set(|d| if let Does::Frame(f) = d { let v = f.turn.0.parse::<f64>().unwrap_or(0.0); f.turn = whole((v + 90.0) % 360.0); })).tip(say!("A quarter turn"), "", "");
    e2 = e2.kid(row().gap(6.0).kid(small_num(v, say!("Turn the profile"), n("turn")).grow(1.0)).kid(quarter)).kid(small_num(v, say!("Gap for the weld"), n("gap")));
    let rounds = w.built.as_ref().is_some_and(|q| q.bars.iter().any(|b| b.0.step == id && b.1.section.round.is_some()));
    let (cope, whole_) = (f.cope, f.whole);
    if rounds { e2 = e2.kid(switch(t, say!("Cut to the round shape"), cope, set(move |d| if let Does::Frame(f) = d { f.cope = !cope; })).tip(say!("Cut to the round shape"), "", say!("A tube that ends at a round one gets the curved cut that lies on it"))); }
    e2 = e2.kid(switch(t, say!("Lines in a row are one bar"), whole_, set(move |d| if let Does::Frame(f) = d { f.whole = !whole_; })));
    // how large it is over all, as the lines run through the middle of the bars
    let mut all = kern_math::Aabb3::EMPTY;
    for b in w.shown.iter().filter(|b| b.solid.id.step == id) { all = all.union(b.seen.mesh.bounds); }
    if !all.is_empty() { let d = all.max - all.min; e2 = e2.kid(kv(t, say!("Outside"), value(t, format!("{} × {} × {}", mm(d.x), mm(d.y), mm(d.z))))); }

    // the bar in hand
    let hand = w.tool.as_ref().and_then(|t| t.spot).map(|k| k as u32).and_then(|k| Some((k, w.built.as_ref()?.bars.get(&Body { step: id, piece: k })?.clone())));
    let e3 = hand.map(|(k, b)| {
        let c = b.cut();
        let mut e = section(t, false).kid(head(t, say!("This bar"))).kid(kv(t, say!("Length"), value(t, say!("{} mm", mm(c.len)))));
        if let Some(q) = f.family() { let now = f.size_of(k).to_string(); e = e.kid(pair(say!("Size"), select(t, "bar size", None, f.size_of(k), 30.0, move |a, m| size_menu(a, m, q, now.clone(), move |f, s| { let all = f.size == s; one(f, k).size = if all { String::new() } else { s.into() }; })).max_w(196.0))); }
        let alone = f.unlike(k).is_some();
        if alone { e = e.kid(small_num(v, say!("Turn this bar"), doc(id, Key("turn", k)))); }
        let line = f.of.iter().any(|s| (0..4096).any(|l| bar(*s, l) == k));
        let mut r = row().wrap().gap(6.0).margin(6.0, 0.0, 2.0, 0.0);
        if !alone { r = r.kid(chip(t, Some("turn"), say!("Turn it"), set(move |d| if let Does::Frame(f) = d { one(f, k).turn = Num::from(90.0); }))); }
        if line { r = r.kid(chip(t, Some("eyeoff"), say!("Leave it out"), act(move |a: &mut App| a.bar_out(k)))); }
        if alone { r = r.kid(chip(t, None, say!("Like the others"), set(move |d| if let Does::Frame(f) = d { f.unlike.retain(|u| u.bar != k); }))); }
        e.kid(r)
    });
    col().kid(e).maybe(e3).kid(e2)
}
const SPOTS: [&str; 9] = [word!("along its outer lower corner"), word!("along the middle below"), word!("along its inner lower corner"), word!("along its outer side"), word!("through its middle"), word!("along its inner side"), word!("along its outer upper corner"), word!("along the middle above"), word!("along its inner upper corner")];

impl App {
    fn kinds_menu(&mut self, k: u64) {
        let Some(w) = self.work() else { return };
        let Some((id, f)) = w.framing() else { return };
        let (now, own) = (f.kind.clone(), f.own);
        let mut l: Vec<_> = families().map(|q| entry(Some(crate::norms::sign(q)), q.name, set(move |d| if let Does::Frame(f) = d { take_family(f, q); })).on(own == 0 && q.id == now)).collect();
        let drawn: Vec<(u32, String)> = w.free_sketches(true).into_iter().chain((own != 0).then_some(own)).filter(|s| w.part.index(*s) < w.part.index(id) && !f.of.contains(s)).filter_map(|s| Some((s, w.part.step(s)?.name.clone()))).collect();
        l.push(divider());
        if drawn.is_empty() { l.push(entry(Some("sketch"), say!("Your own"), act(|a: &mut App| a.tell(say!("Draw the profile first, as a closed shape in a sketch. Then it stands here."), None)))); }
        for (s, n) in drawn { l.push(entry(Some("sketch"), n, set(move |d| if let Does::Frame(f) = d { f.own = s; f.of.retain(|k| *k != s); })).on(own == s)); }
        self.open_menu(To::Key(k), Beside::BelowEnd, l);
    }
}

pub fn cap(v: &V<'_>, w: &Work, s: &Step, c: &Cap, ends: El) -> El {
    let t = v.t;
    let n = |k: &'static str| doc(s.id, Key::new(k));
    let b = |name: Said, m: Seat| { let on = c.seat == m; (None, name, on, set(move |d| if let Does::Cap(c) = d { if c.seat != m { c.back = Num::from(if m == Seat::In { 2.0 } else { 0.0 }); } c.seat = m.clone(); })) };
    let open = w.open_ends().into_iter().filter(|f| !c.ends.contains(f)).count();
    let all = act(|a: &mut App| { let l = a.work().map_or(vec![], Work::open_ends); a.alter_tool(|d| if let Does::Cap(c) = d { for f in l { if !c.ends.contains(&f) { c.ends.push(f); } } }); });
    section(t, true).kid(ends).maybe((open > 0).then(|| row().margin(6.0, 0.0, 2.0, 0.0).kid(chip(t, None, say!("The open end|All {n} open ends", n = open), all)))).kid(big(v, say!("Thickness"), n("t"), None))
        .kid(label(t, say!("Sits"))).kid(seg(t, "seat", true, vec![b(say!("Flush"), Seat::Flush), b(say!("On the end"), Seat::On), b(say!("Inside"), Seat::In)]))
        .kid(small_words(t, match c.seat { Seat::Flush => word!("The bar gets shorter by the cap, so nothing gets longer."), Seat::On => word!("The bar stays as it is and gets longer by the cap."), Seat::In => word!("The cap lies in the tube, so the weld lies in there too.") }))
        .kid(small_num(v, s.about(Key::new("back")).0, n("back")).margin(4.0, 0.0, 0.0, 0.0))
}
pub fn gusset(v: &V<'_>, w: &Work, s: &Step, g: &Gusset, at: El) -> El {
    let t = v.t;
    let n = |k: &'static str| doc(s.id, Key::new(k));
    let num = |k: &'static str| small_num(v, s.about(Key::new(k)).0, n(k));
    let rest = w.inner().into_iter().filter(|q| !g.at.contains(&q.0)).count();
    let all = act(|a: &mut App| { let l = a.work().map_or(vec![], Work::inner); a.alter_tool(|d| if let Does::Gusset(g) = d { for (f, _) in l { if !g.at.contains(&f) { g.at.push(f); } } }); });
    section(t, true).kid(at).maybe((rest > 0).then(|| row().margin(6.0, 0.0, 2.0, 0.0).kid(chip(t, None, &say!("All {}", say!("{n} corner|{n} corners", n = rest)), all))))
        .kid(big(v, s.about(Key::new("w")).0, n("w"), None)).kid(num("h")).kid(num("t")).kid(num("tip")).kid(num("nick")).kid(num("off"))
}

// ---- the page with the cut list ----

/// A bar as it is cut, seen from the side: long, with its two ends slanted as they are.
fn shape_of(t: T, c: &app_engine::bars::Cut) -> El {
    let lean = |i: usize| c.ends[i].angle.min(75.0).to_radians().tan() as f32;
    let (a, b, same) = (lean(0), lean(1), c.twist.is_none_or(|t| t < 90.0));
    let round = [c.ends[0].coped, c.ends[1].coped];
    draw(move |br, n| {
        let (x0, x1, y0, y1) = (n.r.x + 1.0, n.r.x + n.r.w - 1.0, n.r.mid().y - 5.0, n.r.mid().y + 5.0);
        let (da, db) = ((10.0 * a).min(24.0), (10.0 * b).min(24.0));
        // the longest side lies below
        let p = [pt(x0, y1), pt(x0 + da, y0), pt(if same { x1 - db } else { x1 }, y0), pt(if same { x1 } else { x1 - db }, y1)];
        br.lines(&[p[0], p[1], p[2], p[3], p[0]], 1.5, t.ink2);
        for (i, x) in [(0, x0), (1, x1)] { if round[i] { br.disc(pt(x, n.r.mid().y), 4.0, t.case, 1.5, t.ink2); } }
    }).size(84.0, 24.0)
}
/// A bar of the shop with what is cut from it.
fn stock_of(t: T, s: &cuts::Stock, stock: f64, saw: f64) -> El {
    let cuts = s.cuts.clone();
    let mut e = row().h(26.0).grow(1.0).round(4.0).fill(t.well);
    let share = |l: f64| (l / stock) as f32;
    for (i, l) in cuts { e = e.kid(row().w(0.0).grow(share(l).max(0.004)).h(26.0).round(3.0).fill(t.blue_soft).ring(0.5, t.blue_line).justify(Put::Center).kid(line(format!("{}", i + 1), small(), t.ink).shrink(1.0)).tip(say!("No {}, {} mm", i + 1, mm(l)), "", "")).kid(row().w(0.0).grow(share(saw).max(0.0005))); }
    e.kid(row().w(0.0).grow(share(s.rest).max(0.0)))
}

pub fn page(v: &mut V<'_>) -> Option<El> {
    let (a, t) = (v.a, v.t);
    let q = a.cuts.as_ref()?;
    let (l, b, open) = { let m = q.made.as_ref()?; (m.1.clone(), m.2.clone(), q.open) };
    let (stock, saw) = (a.last.stock, a.last.saw);
    let num = |s: Said, w: f32, c| row().w(w).shrink(0.0).justify(Put::End).kid(text(s, body().even()).ink(c));
    let top = |s: &str, w: f32| row().w(w).shrink(0.0).justify(Put::End).kid(line(s, small(), t.ink3));
    // in a narrow window the ends stand below the name
    let wide = a.work().map_or(1000.0, |w| w.room.w);
    let (roomy, tight) = (wide > 860.0, wide < 640.0);
    let n = l.bars();
    let plates: usize = l.plates.iter().map(|p| p.bodies.len()).sum();
    let mut say: Vec<Said> = vec![];
    if n > 0 { say.push(say!("{}, {} different", say!("{n} bar|{n} bars", n = n), l.rows.len())); }
    if plates > 0 { say.push(say!("{n} plate|{n} plates", n = plates)); }
    if !b.is_empty() { say.push(say!("{}, {} different", say!("{n} board|{n} boards", n = b.count()), b.rows.len())); }
    say.push(say!("{} together", grams(l.grams() + b.grams())));
    let say = Said::join(say, ", ");
    let mut e = col().id("cut-list").cover().scroll().solid().fill(t.case).pads(14.0, 24.0, 30.0, 24.0)
        .kid(row().min_h(44.0).gap(8.0).kid(col().grow(1.0).kid(line(say!("Cut list"), size(20.0).weight(600), t.ink)).kid(para(say, body(), t.ink2)))
            .maybe((!b.is_empty()).then(|| btn(t, Some("export"), say!("Save the boards"), Look::Plain, act(|a| a.save_boards())).id("save-boards").tip(say!("Save the boards"), "", say!("A DXF file for each kind of board, with every hole and groove on a layer of its own depth"))))
            .kid(btn(t, Some("export"), say!("Save as a table"), Look::Plain, act(|a| a.save_cuts())).tip(say!("Save as a table"), "", say!("A CSV file that every spreadsheet opens"))).kid(ib(t, "close", false, act(|a| { a.close_cuts(); })).tip(say!("Close"), "Esc", "")))
        .kids(crate::wood::page(t, &b, l.rows.len() + l.plates.len() + 1, open, wide));
    if l.is_empty() { return Some(e); }
    e = e.kid(row().min_h(30.0).margin(10.0, 0.0, 0.0, 0.0).pad(8.0, 0.0).gap(12.0).kid(top("", 20.0)).kid(line(say!("Part"), small(), t.ink3).grow(1.0)).maybe((!tight).then(|| row().w(84.0).shrink(0.0))).kid(top(word!("Length"), 56.0)).maybe((!tight).then(|| row().w(104.0).shrink(0.0).kid(line(say!("Ends"), small(), t.ink3)))).kid(top(word!("Count"), 46.0)).maybe(roomy.then(|| top(word!("One"), 70.0))).kid(top(word!("All"), 64.0)));
    let g = |q: Option<f64>, k: usize| q.map_or(Said::same("–"), |g| grams(g * k as f64));
    for (i, q) in l.rows.iter().enumerate() {
        let of = q.bodies.clone();
        let note = q.note();
        let (sure, dim) = if q.doubt { (t.amber, t.amber) } else { (t.ink, t.ink3) };
        let ends = q.ends();
        let under = Said::join([if tight { ends.clone() } else { Said::default() }, Said::known(material(&q.material).name), note.clone()].into_iter().filter(|s| !s.is_empty()), ", ");
        e = e.kid(row().id(("cut", i)).min_h(48.0).pad(8.0, 3.0).gap(12.0).round(R2).line_top(t.line2).hover(t.hover).cursor(Cursor::Hand).click(act(move |a| a.cuts_show(&of)))
            .kid(num(Said::measure((i + 1).to_string()), 20.0, t.ink3)).kid(col().grow(1.0).kid(para(q.name.clone(), mid(), t.ink)).kid(para(under, small(), dim))).maybe((!tight).then(|| shape_of(t, &q.cut)))
            .kid(num(Said::measure(if q.doubt { format!("≈ {}", mm(q.cut.len)) } else { mm(q.cut.len) }), 56.0, sure)).maybe((!tight).then(|| row().w(104.0).shrink(0.0).kid(line(ends.clone(), body(), t.ink2))))
            .kid(num(Said::measure(q.count().to_string()), 46.0, t.ink)).maybe(roomy.then(|| num(g(q.grams, 1), 70.0, t.ink2))).kid(num(g(q.grams, q.count()), 64.0, t.ink)).tip(say!("Click shows where they are"), "", ""));
    }
    for (i, q) in l.plates.iter().enumerate() {
        let of = q.bodies.clone();
        e = e.kid(row().id(("plate", i)).min_h(48.0).pad(8.0, 3.0).gap(12.0).round(R2).line_top(t.line2).hover(t.hover).cursor(Cursor::Hand).click(act(move |a| a.cuts_show(&of)))
            .kid(num(Said::measure((l.rows.len() + i + 1).to_string()), 20.0, t.ink3)).kid(col().grow(1.0).kid(para(q.name.clone(), mid(), t.ink)).kid(line(material(&q.material).name, small(), t.ink3)))
            .kid(num(Said::measure(q.bodies.len().to_string()), 46.0, t.ink)).maybe(roomy.then(|| num(g(q.grams, 1), 70.0, t.ink2))).kid(num(g(q.grams, q.bodies.len()), 64.0, t.ink)));
    }
    e = e.kid(para(say!("The length is that of the longest side. An angle is how far the cut leans from square, as a mitre saw shows it."), small(), t.ink3).margin(8.0, 8.0, 0.0, 8.0));
    if l.rows.iter().any(|q| q.doubt) { e = e.kid(note(t, Mood::Warn, say!("A bar with ≈ ends at a corner that cannot be solved. The step says what is wrong there. Measure the bar before you saw it, or join that corner in another way."), vec![]).margin(6.0, 0.0, 0.0, 0.0)); }
    if l.rows.is_empty() { return Some(e); }
    e = e.kid(row().margin(22.0, 0.0, 0.0, 0.0).pad(8.0, 0.0).gap(18.0).wrap().kid(line(say!("To buy"), size(18.0).weight(600), t.ink).grow(1.0))
        .kid(row().gap(8.0).kid(line(say!("Bars are sold in"), body(), t.ink2)).kid(a.num(N::Own(code("cut stock")), "cuts", How::Plain))).kid(row().gap(8.0).kid(line(say!("The saw takes"), body(), t.ink2)).kid(a.num(N::Own(code("cut saw")), "cuts", How::Plain))));
    for b in l.buy(stock, saw) {
        let rest: f64 = b.bars.iter().map(|s| s.rest).sum();
        let used = 100.0 * (1.0 - rest / (stock * b.bars.len().max(1) as f64));
        e = e.kid(row().min_h(34.0).margin(10.0, 0.0, 0.0, 0.0).pad(8.0, 0.0).gap(12.0).line_top(t.line2).kid(para(say!("{} × {} mm {}", b.bars.len(), fmt(stock, 1), b.name), mid(), t.ink).grow(1.0)).maybe((!b.bars.is_empty()).then(|| line(say!("{} % used", fmt(used, 0)), body(), t.ink2))));
        for (k, s) in b.alike() { e = e.kid(row().min_h(34.0).pad(8.0, 0.0).gap(12.0).kid(num(if k > 1 { Said::name(format!("{k} ×")) } else { Said::default() }, 32.0, t.ink2)).kid(stock_of(t, s, stock, saw)).kid(num(say!("{} left", mm(s.rest)), 90.0, t.ink3))); }
        if !b.long.is_empty() { e = e.kid(note(t, Mood::Warn, &say!("No {} is longer than a bar. Buy longer ones, or weld it from two.", b.long.iter().map(|i| (i + 1).to_string()).collect::<Vec<_>>().join(", ")), vec![]).margin(6.0, 0.0, 0.0, 0.0)); }
    }
    Some(e)
}

/// What the next frame begins with: the profile and how it is cut, but not where.
pub fn kept(f: &Bars) -> Bars { Bars { kind: f.kind.clone(), size: f.size.clone(), meet: f.meet.clone(), gap: if f.gap.0.parse::<f64>().is_ok() { f.gap.clone() } else { Num::from(0.0) }, cope: f.cope, whole: f.whole, ..Default::default() } }
/// What the field of a tool for frames asks for.
pub fn asks(id: &str, s: Option<Slot>) -> Option<&'static str> {
    Some(match (id, s) {
        ("net", Some(Slot::Stops)) => word!("Click where the lines go"), ("frame", _) => word!("Click lines in space, a sketch or straight edges"),
        ("endcap", _) => word!("Click bars near their open ends"), ("gusset", _) => word!("Click the dots in the corners"), _ => return None,
    })
}
impl App {
    /// The line of a bar gets none.
    pub fn bar_out(&mut self, k: u32) {
        self.alter_tool(|d| if let Does::Frame(f) = d && let Some(l) = f.of.iter().find_map(|s| (0..4096u32).find(|l| bar(*s, *l) == k).map(|l| (*s, l))) { f.skip.push(l); f.unlike.retain(|u| u.bar != k); });
        if let Some(t) = self.work_mut().and_then(|w| w.tool.as_mut()) { t.spot = None; }
    }
}
