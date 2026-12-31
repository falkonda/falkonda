//! Puts a drawing from a file into the open sketch: DXF and SVG. It lies there in blue until it is kept, can be pulled to its place, and its
//! size, turn and layers are chosen beside it. Reading and cleaning is done by the crate `app-bring`.
use super::Session;
use super::flat::Flat;
use super::panel::small_para;
use super::{Tool, alter::Job};
use crate::app::App;
use crate::kit::*;
use crate::num::{How, Info, N};
use crate::theme::*;
use crate::view::V;
use app_bring::{Corner, Dark, Drawing, Grey, Kind as File, Put, Way, outlines};
use app_doc::app_sketch::{Point2, Sketch};
use app_doc::steps::{Kind, On};
use app_ui::el::row;
use app_ui::geom::Pt;
use kern_math::Vec2;
use std::path::PathBuf;
use std::sync::Arc;

/// A drawing that was read and waits for its place. One that was traced in a picture has its place already.
pub struct Sheet { pub name: String, pub d: Arc<Drawing>, pub trace: Option<Trace> }

/// How the outlines in a picture are found, and where the picture lies.
#[derive(Clone)]
pub struct Trace { grey: Arc<Grey>, how: Dark, /** Small spots stay. */ spots: bool, /** What one point to the right and one up are in the sketch, and where the middle lies. */ way: [Vec2; 2], at: Vec2 }
impl Trace {
    pub fn new(grey: Grey, way: [Vec2; 2], at: Vec2) -> Self { let below = Some(grey.border()); let mut t = Self { grey: Arc::new(grey), how: Dark { below, ..Dark::default() }, spots: false, way, at }; t.sweep(); t }
    /// What is a spot depends on how many points the picture has.
    fn sweep(&mut self) { self.how.least = if self.spots { 6.0 } else { ((self.grey.w * self.grey.h) as f64 * 3e-5).max(20.0) }; }
    pub fn lines(&self) -> Result<Drawing, String> { outlines(&self.grey, &self.how) }
    /// Exactly over the picture.
    fn over(&self, d: &Drawing) -> Way {
        let ([x, y], m) = (self.way, Vec2::new(self.grey.w as f64, self.grey.h as f64) * 0.5);
        Way { scale: y.norm(), at: Corner::File, off: self.at - x * m.x - y * m.y, turn: (-y.x).atan2(y.y).to_degrees(), flip: x.cross(y) < 0.0, rules: true, ..Way::new(d) }
    }
}

#[derive(Default)]
pub struct Bring { sheet: Option<Sheet>, way: Option<Way>, /** What it looks like in the sketch. */ seen: Option<Sketch>, put: Put, /** Closed shapes in it, if it is not too much to count. */ shapes: Option<usize>, why: Option<String>, /** While it is pulled: what was taken hold of, and how far it went. */ hold: Option<(Point2, bool)>, by: Vec2 }

/// The numbers beside it.
const WIDE: &str = "sk bring wide";
const HIGH: &str = "sk bring high";
const TURN: &str = "sk bring turn";
const LEFT: &str = "sk bring x";
const UP: &str = "sk bring y";
const BORDER: &str = "sk bring border";
const UNITS: [(&str, f64); 4] = [("mm", 1.0), ("cm", 10.0), ("m", 1000.0), ("inch", 25.4)];
/// So many lines are still looked through for closed shapes with every change of the card.
const COUNTED: usize = 1500;

impl Session {
    pub fn bring(&self) -> Option<&Bring> { if let Some(Tool::Alter(c)) = &self.tool && let Job::Bring(b) = &c.job { Some(b) } else { None } }
    /// The drawing that waits, so that the view shows it too.
    pub fn coming(&self) -> Option<&Sketch> { self.bring()?.seen.as_ref() }
}

impl Bring {
    #[cfg(test)]
    pub fn put(&self) -> Option<&Way> { self.way.as_ref() }
    pub fn seen(&self) -> Option<(&Sketch, Vec2)> { Some((self.seen.as_ref()?, self.by)) }
    pub fn how(&self) -> &'static str { if self.sheet.is_none() { "**Choose** a DXF or SVG file, or drop one on the window" } else if self.seen.is_none() { "**Choose** another unit or another layer" } else { "**Pull** the drawing to its place, **Enter** puts it in" } }
    pub fn begin(&mut self, a: &mut App) {
        match a.sheet_in.take() { Some(s) => { self.take(s); a.sketch_wants_fit(); } None => if self.sheet.is_none() { a.drawing_dialog(); } }
    }
    fn take(&mut self, s: Sheet) { self.way = Some(s.trace.as_ref().map_or_else(|| Way { rules: true, ..Way::new(&s.d) }, |t| t.over(&s.d))); self.sheet = Some(s); self.renew(); }
    /// What it looks like now.
    fn renew(&mut self) {
        let (Some(s), Some(w)) = (&self.sheet, &self.way) else { return };
        let mut t = Sketch::default();
        (self.by, self.hold) = (Vec2::ZERO, None);
        // the rules come when it is kept: they change nothing that can be seen
        match s.d.put(&mut t, &Way { rules: false, ..w.clone() }) {
            Ok(p) => { self.shapes = (p.ents.len() <= COUNTED).then(|| t.regions().list.len()); (self.put, self.seen, self.why) = (p, Some(t), None); }
            Err(e) => (self.seen, self.shapes, self.why) = (None, None, Some(e)),
        }
    }
    fn size(&self) -> Option<Vec2> { let (a, b) = self.sheet.as_ref()?.d.bounds(&self.way.as_ref()?.on)?; Some(b - a) }

    // ---- the pointer ----
    pub fn down(&mut self, f: &Flat, p: Pt) {
        let (Some(q), at) = (&self.seen, f.mm(p)) else { return };
        // an end that is taken hold of can be put exactly on something
        let end = q.points().iter().copied().map(|e| (e, (f.px(e) - p).len())).filter(|e| e.1 < 12.0).min_by(|a, b| a.1.total_cmp(&b.1));
        self.hold = Some(end.map_or((at, false), |e| (e.0, true)));
    }
    pub fn drag(&mut self, a: &App, f: &Flat, p: Pt) {
        let (Some((from, end)), Some(s)) = (self.hold, a.session()) else { return };
        let there = std::iter::once(Point2::ZERO).chain(s.base().points().iter().copied()).filter(|_| end).map(|e| (e, (f.px(e) - p).len())).filter(|e| e.1 < 12.0).min_by(|a, b| a.1.total_cmp(&b.1));
        self.by = match there { Some(e) => e.0 - from, None => { let (d, k) = (f.mm(p) - from, super::draw::fine(f.u)); Vec2::new(super::draw::evenly(d.x, k), super::draw::evenly(d.y, k)) } };
    }
    pub fn up(&mut self) { let by = self.by; if self.hold.take().is_some() && by != Vec2::ZERO && let Some(w) = &mut self.way { w.off = w.off + by; self.renew(); } }
    /// Esc while it is pulled: it goes back. Else the tool itself may go.
    pub fn escape(&mut self, _: &mut App) -> bool { let on = self.hold.take().is_some(); self.by = Vec2::ZERO; on }
    /// Puts it into the sketch. True if that is done.
    pub fn enter(&mut self, a: &mut App) -> bool {
        let (Some(s), Some(w)) = (&self.sheet, &self.way) else { a.drawing_dialog(); return false };
        let Some(q) = a.session() else { return false };
        let mut t = q.base().clone();
        match s.d.put(&mut t, w) {
            Err(e) => { a.tell(&e, None); false }
            Ok(p) => {
                self.seen = None;
                a.commit(t, true);
                let n = a.session().map_or(0, |s| s.know.regions.list.len());
                a.tell(&format!("{} put in. {}", count(p.ents.len(), "line", "lines"), match n { 0 => "Nothing in it is closed yet.".to_string(), 1 => "One closed shape can be pulled up.".into(), n => format!("{n} closed shapes can be pulled up.") }), App::undo_act());
                true
            }
        }
    }
}

impl App {
    /// Something about the drawing that waits was changed on the card.
    fn bring_do(&mut self, f: impl FnOnce(&mut Way, &Drawing)) {
        if let Some(Tool::Alter(c)) = self.session_mut().and_then(|s| s.tool.as_mut()) && let Job::Bring(b) = &mut c.job && let (Some(w), Some(s)) = (&mut b.way, &b.sheet) { f(w, &s.d); b.renew(); }
        self.dirty = true;
    }
    /// Another way to find the outlines in a picture.
    fn trace_do(&mut self, f: impl FnOnce(&mut Trace)) {
        if let Some(Tool::Alter(c)) = self.session_mut().and_then(|s| s.tool.as_mut()) && let Job::Bring(b) = &mut c.job && let Some(s) = &mut b.sheet && let Some(t) = &mut s.trace {
            f(t);
            t.sweep();
            match t.lines() { Ok(d) => { s.d = Arc::new(d); b.renew(); } Err(e) => (b.seen, b.shapes, b.why) = (None, None, Some(e)) }
        }
        self.dirty = true;
    }
    /// The same, and all of it comes into view again.
    fn bring_fit(&mut self, f: impl FnOnce(&mut Way, &Drawing)) { self.bring_do(f); self.sketch_wants_fit(); }
    fn sketch_wants_fit(&mut self) { if self.session().is_some() { self.fit_soon = true; self.dirty = true; } }

    pub fn bring_info(&self, k: &str) -> Option<Info> {
        let b = self.session()?.bring()?;
        let (w, s) = (b.way.as_ref()?, b.size()?);
        let i = |value: f64, kind, min, max, name: &str| Some(Info { value, sign: "", kind, min, max, sum: None, drives: None, name: name.into() });
        let far = app_doc::app_sketch::FAR;
        match k {
            WIDE => i(s.x * w.scale, Kind::Length, 1e-3, far, "Width"),
            HIGH => i(s.y * w.scale, Kind::Length, 1e-3, far, "Height"),
            TURN => i(w.turn, Kind::Angle, -360.0, 360.0, "Turned by"),
            LEFT => i(w.off.x + b.by.x, Kind::Length, -far, far, "To the right"),
            UP => i(w.off.y + b.by.y, Kind::Length, -far, far, "Up"),
            BORDER => i((f64::from(b.sheet.as_ref()?.trace.as_ref()?.how.below?) / 2.55).round(), Kind::Count, 1.0, 100.0, "Border"),
            _ => None,
        }
    }
    pub fn bring_set(&mut self, k: &str, v: f64) -> bool {
        let Some(s) = self.session().and_then(|s| s.bring()).and_then(Bring::size) else { return false };
        match k {
            WIDE => if v > 0.0 && s.x > 0.0 { self.bring_fit(|w, _| w.scale = v / s.x); },
            HIGH => if v > 0.0 && s.y > 0.0 { self.bring_fit(|w, _| w.scale = v / s.y); },
            TURN => self.bring_do(|w, _| w.turn = v),
            LEFT => self.bring_do(|w, _| w.off.x = v),
            UP => self.bring_do(|w, _| w.off.y = v),
            BORDER => self.trace_do(|t| t.how.below = Some((v * 2.55).round().clamp(1.0, 255.0) as u8)),
            _ => return false,
        }
        true
    }

    /// Asks for a drawing to put into the open sketch.
    pub fn drawing_dialog(&mut self) { crate::dialog::drawing(self, |a, p| a.open_path(p)); }
    /// Reads a drawing beside the window and puts it into the open sketch, or into a new one.
    pub fn bring_drawing(&mut self, p: PathBuf) {
        let name = p.file_name().map_or(String::new(), |s| s.to_string_lossy().into_owned());
        let Some(kind) = p.extension().and_then(|e| File::of(&e.to_string_lossy())) else { return };
        let hold = self.long(format!("Reading {name}"));
        self.worker.later(move |_| {
            let r = std::fs::read(&p).map_err(|e| e.to_string()).and_then(|b| app_bring::read(kind, &b));
            move |a: &mut App| { drop(hold); match r { Ok(d) => a.take_sheet(Sheet { name, d: Arc::new(d), trace: None }), Err(e) => a.tell(&format!("{name} cannot be used: {e}"), None) } }
        });
    }
    pub fn take_sheet(&mut self, s: Sheet) {
        self.sheet_in = Some(s);
        if self.session().is_none() {
            if self.work().is_none_or(|w| w.asm.is_some()) { self.new_part(); }
            // an empty part has nothing to choose from: the drawing lies flat on the ground
            if self.work().is_some_and(|w| w.part.steps.is_empty() && w.sel.is_empty()) { self.new_sketch(On::Top); }
        }
        self.draw_with("bring");
        if self.session().is_none() && self.sheet_in.is_some() { self.tell("Click the face or the plane that the drawing should lie on", None); }
    }
}

// ---- beside it ----

pub fn card(v: &mut V<'_>, b: &Bring) -> Vec<El> {
    let (a, t) = (v.a, v.t);
    let top = row().min_h(44.0).pads(6.0, 10.0, 4.0, 16.0).kid(line("Import", size(20.0).weight(600), t.ink).grow(1.0)).kid(ib(t, "close", false, act(|a| a.pencil(None))).id("sk close").tip("Leave it out", "Esc", ""));
    let choose = |name: &str, look| btn(t, Some("import"), name, look, act(|a| a.drawing_dialog())).id("bring choose");
    let (Some(s), Some(w)) = (&b.sheet, &b.way) else {
        // pictures on this plane can be traced right here
        let near: Vec<El> = v.a.work().and_then(|w| Some(w.images_on(&w.sketch.as_ref()?.frame).into_iter().filter_map(|(id, _)| Some((id, w.part.step(id)?.name.clone()))).collect::<Vec<_>>())).unwrap_or_default().into_iter().map(|(id, n)| row().kid(btn(t, Some("image"), &format!("Trace {n}"), Look::Plain, act(move |a| a.trace_image(id))).id(("bring trace", id)))).collect();
        return vec![top, section(t, true).gap(10.0).kid(para("A drawing from a DXF or SVG file becomes part of this sketch, with exact lines, arcs and curves.", body(), t.ink2)).kid(row().kid(choose("Choose a file", Look::Main))).kid(small_para(t, "Or drop the file on the window.")).kids(near)];
    };
    let mut out = vec![top];
    let mut e = vec![row().gap(8.0).kid(line(s.name.clone(), mid(), t.ink).grow(1.0)).kid(choose("Another", Look::Plain))];
    if let Some(y) = &b.why { e.push(note(t, Mood::Bad, y, vec![]).margin(8.0, 0.0, 0.0, 0.0)); }
    else { let mut l = count(b.put.ents.len(), "line", "lines"); if let Some(n) = b.shapes { l += &format!(", {}", count(n, "closed shape", "closed shapes")); } e.push(small_para(t, l)); }
    if let Some(q) = &s.trace { out.push(section(t, true).kids(e)); out.push(traced(v, q, w)); return out; }
    // how large
    let own = UNITS.iter().position(|u| (u.1 / w.scale - 1.0).abs() < 1e-9);
    e.push(label(t, "One unit of the file is"));
    e.push(seg(t, "bring unit", true, UNITS.iter().enumerate().map(|(i, u)| { let k = u.1; (None, u.0.to_string(), own == Some(i), act(move |a: &mut App| a.bring_fit(|w, _| w.scale = k))) }).collect()));
    let from = match (s.d.unit, own) { (Some(u), _) if (u / w.scale - 1.0).abs() < 1e-9 => "As the file says.", (Some(_), _) => "The file says something else.", (None, _) if s.d.inches => "The file does not say it, but it was probably drawn in inches.", _ => "The file does not say it. Look at the width." };
    e.push(small_para(t, from).margin(4.0, 0.0, 4.0, 0.0));
    let num = |n: &str, k: &'static str| kv(t, n, a.num(N::Own(k), "right", How::Plain));
    e.push(num("Width", WIDE));
    e.push(num("Height", HIGH));
    out.push(section(t, true).kids(e));
    // where
    let mut e = vec![label(t, "At the origin lies").margin(4.0, 0.0, 5.0, 0.0)];
    let at = |c: Corner| act(move |a: &mut App| a.bring_fit(|w, _| { w.at = c; w.off = Vec2::ZERO; }));
    e.push(seg_words(t, "bring at", vec![(None, "Its middle".into(), w.at == Corner::Middle, at(Corner::Middle)), (None, "Its corner".into(), w.at == Corner::Low, at(Corner::Low)), (None, "As in the file".into(), w.at == Corner::File, at(Corner::File))]));
    e.push(num("To the right", LEFT).margin(6.0, 0.0, 0.0, 0.0));
    e.push(num("Up", UP));
    e.push(num("Turned by", TURN));
    e.push(switch(t, "Mirrored", w.flip, act(|a| a.bring_do(|w, _| w.flip = !w.flip))));
    out.push(section(t, false).kids(e));
    // layers
    if s.d.layers.len() > 1 {
        let any = w.on.iter().any(|o| *o);
        let all = link(t, if any { "None" } else { "All" }, act(move |a| a.bring_do(|w, _| w.on.fill(!any))));
        out.push(section(t, false).kid(head(t, "Layers").kid(all)).kids(s.d.layers.iter().enumerate().map(|(i, l)| {
            let on = w.on.get(i).copied().unwrap_or(true);
            row().id(("bring layer", i)).min_h(30.0).gap(10.0).cursor(app_ui::el::Cursor::Hand).click(act(move |a: &mut App| a.bring_do(|w, _| if let Some(o) = w.on.get_mut(i) { *o = !*o; })))
                .kid(line(l.name.clone(), body(), if on { t.ink } else { t.ink3 }).grow(1.0)).kid(text_small(t, l.count)).kid(knob(t, on))
        })));
    }
    // how it is taken over
    let mut e = vec![switch(t, "Keep level, upright and smooth", w.rules, act(|a| a.bring_do(|w, _| w.rules = !w.rules)))];
    if s.d.has_rows() { e.push(switch(t, "Curves from short lines", w.smooth, act(|a| a.bring_do(|w, _| w.smooth = !w.smooth)))); }
    if s.d.lines.iter().any(|l| l.help) { e.push(switch(t, "Dashed lines only guide", w.help, act(|a| a.bring_do(|w, _| w.help = !w.help)))); }
    let mut said = vec![];
    if b.put.doubles > 0 { said.push(if b.put.doubles == 1 { "One line lay there twice and comes once.".to_string() } else { format!("{} lines lay there twice and come once.", b.put.doubles) }); }
    if b.put.tiny > 0 { said.push(if b.put.tiny == 1 { "One line was too short to see.".to_string() } else { format!("{} lines were too short to see.", b.put.tiny) }); }
    if b.put.lost > 0 { said.push(format!("{} could not be taken over.", count(b.put.lost, "line", "lines"))); }
    said.extend(s.d.notes.iter().cloned());
    if !said.is_empty() { e.push(small_para(t, said.join(" ")).margin(6.0, 0.0, 0.0, 0.0)); }
    out.push(section(t, false).kids(e));
    out
}
/// What is chosen for outlines in a picture. Where they lie is not: that is where the picture lies.
fn traced(v: &V<'_>, q: &Trace, w: &Way) -> El {
    let t = v.t;
    let kind = |n: &str, on: bool, f: fn(&mut Trace)| (None, n.to_string(), on, act(move |a: &mut App| a.trace_do(f)));
    section(t, false).kid(label(t, "The shape is what is"))
        .kid(seg(t, "trace bright", true, vec![kind("Dark", !q.how.bright, |t| t.how.bright = false), kind("Bright", q.how.bright, |t| t.how.bright = true)]))
        .kid(kv(t, "Border between them, %", v.a.num(N::Own(BORDER), "right", How::Plain)).margin(6.0, 0.0, 0.0, 0.0))
        .kid(label(t, "The lines are"))
        .kid(seg(t, "trace calm", true, vec![kind("Exact", q.how.calm < 0.8, |t| t.how.calm = 0.6), kind("Usual", (0.8..1.5).contains(&q.how.calm), |t| t.how.calm = 1.0), kind("Calm", q.how.calm >= 1.5, |t| t.how.calm = 2.0)]))
        .kid(switch(t, "Small spots too", q.spots, act(|a| a.trace_do(|t| t.spots = !t.spots))).margin(6.0, 0.0, 0.0, 0.0))
        .kid(switch(t, "Keep level, upright and smooth", w.rules, act(|a| a.bring_do(|w, _| w.rules = !w.rules))))
        .kid(small_para(t, "Pictures bend at their edges, so check the sizes that count.").margin(6.0, 0.0, 0.0, 0.0))
}
fn text_small(t: T, n: usize) -> El { app_ui::el::text(n.to_string(), small()).ink(t.ink3) }

pub fn foot(t: T, s: &Session) -> Option<El> {
    let b = s.bring()?;
    b.sheet.as_ref()?;
    Some(row().kid(off(btn(t, None, "Put it in", Look::Main, act(|a| a.tool_enter())).id("bring keep").tip("Put it in", "Enter", ""), b.seen.is_none()).grow(1.0)).kid(btn(t, None, "Cancel", Look::Plain, act(|a| a.pencil(None))).id("bring leave").tip("Leave it out", "Esc", "")))
}
