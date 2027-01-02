//! Notes on a part or an assembly: a click pins words to a place. They go along with the component they are on, lie on the face again
//! after the shape has changed, and show on the page for the browser.
use ecad_say::{Said, say};
use crate::app::App;
use crate::kit::*;
use crate::theme::*;
use crate::view::right::{frame, title};
use crate::view::V;
use crate::view::marks::Plate;
use crate::work::Work;
use app_doc::remark::Remark;
use app_stage::Ray;
use app_ui::el::{Field, Put, col, field, icon, key, row, text};
use app_ui::geom::{Pt, pt};
use kern_math::{Transform, Vec3};
use std::rc::Rc;

/// The sheet while it is open.
pub struct Remarks { work: u32, /** Which one is picked. The one after the last is the new one. */ sel: Option<usize>, /** Pinned, but without words so far. */ fresh: Option<Remark>, hot: Option<usize> }

/// A note where it is now.
pub struct Found { pub at: Vec3, pub out: Vec3, /** Which body it lies on, in the order of the stage. */ pub body: usize }

impl Work {
    pub fn remarks(&self) -> &[Remark] { match &self.asm { Some(a) => &a.doc.remarks, None => &self.part.remarks } }
    /// Where the thing stands that the places of a body are counted in, and its number.
    fn holder(&self, i: usize) -> Option<(u32, Transform)> {
        let place = self.scene.items.get(i)?.place;
        Some(match &self.asm { Some(a) => { let p = a.pieces.get(i)?; (p.comp.number(), p.local.inverse().then(&place)) } None => { self.shown.get(i)?; (0, place) } })
    }
    /// Where a note is. Where its face has moved it goes along, up to a tenth of the whole. Nothing if what it is on is gone or hidden.
    pub fn remark_at(&self, r: &Remark) -> Option<Found> {
        let many = self.asm.as_ref().map_or(self.shown.len(), |a| a.pieces.len());
        let far = (self.bounds().size().norm() * 0.1).max(1.0);
        let mut best: Option<(f64, Found)> = None;
        for i in (0..many).filter(|i| self.scene.items[*i].visible) {
            let Some((_, t)) = self.holder(i).filter(|h| h.0 == r.on) else { continue };
            let (at, out) = (t.point(r.at()), t.direction(r.out()));
            let item = &self.scene.items[i];
            let back = item.place.inverse();
            // from a little way out, straight back to where the face was
            let hit = item.mesh.ray(Ray { o: back.point(at + out * far), d: back.direction(-out) }, None).map(|h| item.place.point(h.p)).filter(|p| p.dist(at) <= far);
            // behind a wall in front of it the first hit is another face, so the place itself counts if it still lies on the body
            let own = item.mesh.ray(Ray { o: back.point(at + out * 0.01), d: back.direction(-out) }, None).map(|h| item.place.point(h.p)).filter(|p| p.dist(at) < 0.05);
            let (off, p) = match (own, hit) { (Some(_), _) => (0.0, at), (None, Some(p)) => (p.dist(at), p), _ => (1e9 + item.mesh.bounds.center().dist(back.point(at)), at) };
            if best.as_ref().is_none_or(|b| off < b.0) { best = Some((off, Found { at: p, out, body: i })); }
        }
        best.map(|b| b.1)
    }
}

impl App {
    pub fn open_remarks(&mut self) {
        self.close_howto();
        self.close_stack();
        (self.menu, self.ring, self.find, self.sheet) = (None, None, None, None);
        if self.work().is_none_or(|w| w.shown.is_empty() && w.asm.as_ref().is_none_or(|a| a.pieces.is_empty())) { self.tell(say!("There is nothing yet that a note could be about"), None); return; }
        self.close_picture();
        self.close_paper();
        self.close_trial();
        self.close_make();
        self.close_flat();
        self.close_print();
        self.close_mill();
        self.close_nest();
        self.close_wear();
        self.close_stock();
        self.close_norms();
        self.close_fasten();
        if self.work().is_some_and(|w| w.sketch.is_some()) { self.leave_sketch(true); }
        if self.tool().is_some() { self.leave_tool(true); }
        self.shut_lid();
        self.asm_halt();
        if self.asm().is_some() { self.asm_pick(None, false); } else { self.pick_at(None, false); }
        if let Some(a) = self.asm_mut() { (a.joining, a.cables.making, a.list, a.apart, a.apart_to, a.explode) = (None, None, false, 0.0, 0.0, false); }
        if let Some(w) = self.work_mut() && w.asm.is_some() { w.stand(); }
        self.note_used("remark");
        let Some(work) = self.here else { return };
        self.remarks = Some(Remarks { work, sel: None, fresh: None, hot: None });
        self.right = true;
        self.sized();
        self.dirty = true;
    }
    pub fn close_remarks(&mut self) -> bool { let on = self.remarks.take().is_some(); self.dirty |= on; on }
    pub fn remarks_on(&self) -> bool { self.remarks.is_some() }
    /// Lets go of the picked one first.
    pub fn remarks_escape(&mut self) -> bool {
        match &mut self.remarks { Some(r) if r.sel.is_some() => { (r.sel, r.fresh) = (None, None); self.focus = None; self.dirty = true; true } _ => self.close_remarks() }
    }
    pub fn remarks_tick(&mut self) {
        let Some(r) = &self.remarks else { return };
        let gone = self.work().is_none_or(|w| w.id != r.work || w.sketch.is_some() || w.tool.as_ref().is_some_and(|t| t.id != "section") || w.asm.as_ref().is_some_and(|a| a.joining.is_some() || a.list || a.cables.making.is_some() || a.howto.is_some() || a.stack.is_some() || a.run.is_some()));
        if gone || self.differs().is_some() || self.norms.is_some() || self.fasten.is_some() || self.stock.is_some() || self.wearing.is_some() || self.test().is_some() || self.page().is_some() || self.paper().is_some() || self.nests().is_some() || self.laid().is_some() || self.prints().is_some() || self.mills().is_some() || self.makes().is_some() || self.cloths().is_some() { self.close_remarks(); }
    }
    fn remark_edit(&mut self, f: impl FnOnce(&mut Vec<Remark>)) {
        if self.asm().is_some() { self.asm_edit(|a| { f(&mut a.remarks); Ok(()) }); } else { self.alter(|p| f(&mut p.remarks)); }
    }
    /// The one under the pointer.
    fn remark_near(&self, p: Pt) -> Option<usize> {
        let w = self.work()?;
        let l = w.remarks().iter().enumerate().filter_map(|(i, r)| Some((i, w.seen_at(w.remark_at(r)?.at)))).map(|(i, q)| (i, (q.x - p.x).hypot(q.y - p.y))).filter(|q| q.1 < 15.0);
        l.min_by(|a, b| a.1.total_cmp(&b.1)).map(|q| q.0)
    }
    pub fn remark_hover(&mut self, p: Pt) -> bool {
        if self.remarks.is_none() { return false; }
        let hot = self.remark_near(p);
        if let Some(r) = &mut self.remarks && r.hot != hot { r.hot = hot; self.dirty = true; }
        false
    }
    /// A note that is there is picked, any other place gets a new one.
    pub fn remark_click(&mut self, p: Pt) -> bool {
        if self.remarks.is_none() { return false; }
        if let Some(i) = self.remark_near(p) { self.remark_pick(i, false); return true; }
        let Some(w) = self.work() else { return true };
        let (x, y) = w.local(p);
        let many = w.asm.as_ref().map_or(w.shown.len(), |a| a.pieces.len());
        let hit = w.scene.face(&w.eye(), x, y).filter(|h| h.item < many).and_then(|h| {
            let (on, t) = w.holder(h.item)?;
            let back = t.inverse();
            // towards whoever looks, as the face can be seen from behind
            let item = &w.scene.items[h.item];
            let r = w.eye().ray(x, y);
            let n = { let b = item.place.inverse(); item.mesh.ray(Ray { o: b.point(r.o), d: b.direction(r.d) }, w.scene.cut.map(|c| { let n = b.direction(c.n); app_stage::Cut { n, d: c.d - c.n.dot(item.place.point(Vec3::ZERO)) } })).map_or(-r.d, |h| item.place.direction(h.normal)) };
            let n = if n.dot(r.d) > 0.0 { -n } else { n };
            Some(Remark::new(on, back.point(h.p), back.direction(n), ""))
        });
        let Some(new) = hit else { self.tell(say!("Click a place on the part"), None); return true };
        let n = w.remarks().len();
        if let Some(r) = &mut self.remarks { (r.fresh, r.sel) = (Some(new), Some(n)); }
        self.focus = Some(key(("remark", n)));
        self.dirty = true;
        true
    }
    fn remark_pick(&mut self, i: usize, turn: bool) {
        if let Some(r) = &mut self.remarks { (r.sel, r.fresh) = (Some(i), None); }
        self.reveal = Some(key(("remark-row", i)));
        // one that lies behind something is turned to the front
        let out = self.work().and_then(|w| { let f = w.remark_at(w.remarks().get(i)?)?; (turn || w.behind(&f)).then_some(f.out) });
        if let Some(d) = out { let d = (d + Vec3::new(0.35, -0.5, 0.45)).normalized().unwrap_or(d); self.look_along(d); }
        self.dirty = true;
    }
    fn remark_say(&mut self, i: usize, words: &str) {
        let words = words.trim();
        let fresh = self.remarks.as_mut().filter(|r| r.sel == Some(i)).and_then(|r| r.fresh.take());
        if let Some(f) = fresh {
            if words.is_empty() { if let Some(r) = &mut self.remarks { r.sel = None; } self.dirty = true; return; }
            let new = Remark { words: Remark::new(0, Vec3::ZERO, Vec3::Z, words).words, ..f };
            self.remark_edit(|l| l.push(new));
            return;
        }
        let Some(was) = self.work().and_then(|w| w.remarks().get(i)).map(|r| r.words.clone()) else { return };
        if words.is_empty() { self.remark_drop(i); } else if was != words { let new = Remark::new(0, Vec3::ZERO, Vec3::Z, words).words; self.remark_edit(|l| if let Some(r) = l.get_mut(i) { r.words = new; }); }
    }
    fn remark_drop(&mut self, i: usize) {
        if let Some(r) = &mut self.remarks { (r.sel, r.fresh, r.hot) = (None, None, None); }
        self.focus = None;
        if self.work().is_some_and(|w| i < w.remarks().len()) { self.remark_edit(|l| { l.remove(i); }); }
        self.dirty = true;
    }
}
impl Work {
    /// Something stands in front of it.
    fn behind(&self, f: &Found) -> bool {
        let e = self.eye();
        let (x, y, _) = e.project(f.at);
        let r = e.ray(x, y);
        self.scene.face(&e, x, y).is_some_and(|h| (h.p - r.o).dot(r.d) < (f.at - r.o).dot(r.d) - self.bounds().size().norm() * 0.004)
    }
}

// ---- how it looks ----

pub fn overlay(v: &mut V<'_>, w: &Work, plate: &mut Plate) {
    let (a, t) = (v.a, v.t);
    let Some(s) = &a.remarks else { return };
    let all: Vec<Remark> = w.remarks().iter().chain(s.fresh.as_ref()).cloned().collect();
    for (i, r) in all.iter().enumerate() {
        let Some(f) = w.remark_at(r) else { continue };
        let (p, on, far) = (w.seen_at(f.at), s.sel == Some(i), w.behind(&f));
        if !plate.room.has(p) { continue; }
        plate.spare(p, 12.0);
        let n = (i + 1).to_string();
        let side = if n.len() > 2 { 30.0 } else { 24.0 };
        let dot = row().size(side, 24.0).round(12.0).justify(Put::Center).through().ring(1.5, t.field).fill(if on { t.orange } else { t.blue }).alpha(if far && !on { 0.45 } else { 1.0 }).kid(text(n, small().weight(600).even()).ink(t.main_ink));
        plate.els.push(dot.abs(Some(p.x - side / 2.0 - plate.room.x), Some(p.y - 12.0 - plate.room.y), None, None));
        if (on || s.hot == Some(i)) && !r.words.is_empty() { crate::view::stage::tag(v, plate, pt(p.x + 20.0, p.y - 13.0), Said::name(short(&r.words))); }
    }
}
/// The first words, for one line.
fn short(s: &str) -> String { let mut l: String = s.chars().take(60).collect(); if l.len() < s.len() { l = format!("{}…", l.trim_end()); } l }

pub fn sheet(v: &V<'_>) -> Option<El> {
    let (a, t) = (v.a, v.t);
    let s = a.remarks.as_ref()?;
    let w = a.work()?;
    let mut e = col().pads(4.0, 8.0, 12.0, 8.0);
    let all: Vec<Remark> = w.remarks().iter().chain(s.fresh.as_ref()).cloned().collect();
    if all.is_empty() { e = e.kid(para(say!("Click a place on the model and type what there is to say about it: how something is fitted, what is still open, what somebody should look at."), body(), t.ink2).margin(6.0, 8.0, 0.0, 8.0)); }
    for (i, r) in all.iter().enumerate() {
        let on = s.sel == Some(i);
        let found = i >= w.remarks().len() || w.remark_at(r).is_some();
        let done = move |x: String| act(move |a: &mut App| a.remark_say(i, &x));
        let f = field(Field { text: r.words.clone(), hint: say!("What is there to say?"), ty: body(), color: t.ink, hint_color: t.ink3, mark: t.blue_soft, put: Put::Start, change: None, enter: Some(Rc::new(done)), leave: Some(Rc::new(done)), cancel: Some(act(|a| { a.remarks_escape(); })) }).h(32.0).grow(1.0);
        let n = (i + 1).to_string();
        let badge = row().size(24.0, 24.0).shrink(0.0).round(12.0).justify(Put::Center).fill(if on { t.orange } else { t.blue }).cursor(app_ui::el::Cursor::Hand).click(act(move |a| a.remark_pick(i, true))).kid(text(n, small().weight(600).even()).ink(t.main_ink)).tip(say!("Show it"), "", say!("Turns the view to this place"));
        let mut line_ = col().id(("remark-row", i)).pads(3.0, 2.0, 3.0, 8.0).round(R2).kid(row().gap(8.0).kid(badge).kid(row().h(34.0).pad(9.0, 0.0).grow(1.0).round(R2).fill(t.field).ring(0.5, if on { t.blue } else { t.line }).kid(f.id(("remark", i)))).kid(ib_small(t, "trash", false, act(move |a| a.remark_drop(i))).id(("remark-drop", i)).tip(say!("Delete this note"), "", "")));
        if !found { line_ = line_.kid(row().gap(6.0).pads(2.0, 0.0, 2.0, 32.0).kid(icon("eyeoff", 15.0).ink(t.ink3)).kid(text(say!("What it is on is hidden or gone"), small()).ink(t.ink3))); }
        e = e.kid(line_);
    }
    let mut l = vec![title(t, Some("note"), say!("Notes"), Some(para(say!("Click a place to pin words to it"), body(), t.ink2))), e];
    l.push(section(t, false).kid(para(say!("Notes show on the page for the browser, for somebody who doesn't have this program."), small(), t.ink3).margin(8.0, 0.0, 4.0, 0.0)).kid(row().kid(link(t, say!("Make that page"), act(|a| { a.close_remarks(); a.export_page(); })))));
    Some(frame(t, ("remarks", true), l, Some(row().kid(btn(t, None, say!("Done"), Look::Main, act(|a| { a.close_remarks(); })).grow(1.0)))))
}
