//! The living side of a view: what the pointer is over, what is pressed, focused, typed and scrolled, and the painting.
use crate::el::{Cursor, Drag, El, Kind, Mods, Now, Phase, Put, Raw, Tip};
use crate::font::Type;
use crate::geom::{Color, Pt, Rect, pt, rect};
use crate::layout::{Id, NONE, Scrolls, Tree};
use crate::scene::{Brush, Inks, Quad, Studio};
use std::cell::RefCell;
use std::time::{Duration, Instant};
use unicode_segmentation::UnicodeSegmentation;

/// Colours the library needs by itself.
#[derive(Clone, Copy, Debug)]
pub struct Look { pub ink: Color, pub new: Color, pub gone: Color, pub focus: Color, pub thumb: Color, /** What lies behind a thing that is chosen. Screen readers are told of it. */ pub chosen: Color }

/// Cut, copy and paste, given by the program.
pub trait Clipboard { fn get(&mut self) -> Option<String>; fn set(&mut self, t: String); }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key { Enter, Escape, Tab, Left, Right, Up, Down, Home, End, PageUp, PageDown, Backspace, Delete, Space, Char(char) }

struct Press { key: u64, from: Pt, last: Pt, button: u8, moved: bool, double: bool, drag: bool }
struct Edit { key: u64, text: String, caret: usize, other: usize, left: f32, since: Instant, /** What stood there before each change, and what was taken back. */ back: Vec<Was>, forth: Vec<Was>, /** The last change, and where it left the caret. */ last: Option<(By, usize)> }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum By { Typing, Deleting, Other }
/// The text of a field with its caret, to go back to.
struct Was { text: String, caret: usize, other: usize }
impl Edit {
    fn new(key: u64, text: String) -> Self { Self { key, caret: text.len(), other: 0, text, left: 0.0, since: Instant::now(), back: vec![], forth: vec![], last: None } }
    /// Puts something in the place of `a..b`. Letters typed one after the other, or deleted, come back together: word by word.
    fn put(&mut self, a: usize, b: usize, t: &str, by: By) {
        let word = by == By::Typing && self.text[..a].ends_with(' ') && !t.starts_with(' ');
        let goes_on = by != By::Other && self.caret == self.other && self.last == Some((by, self.caret)) && !word;
        if !goes_on { self.back.push(Was { text: self.text.clone(), caret: self.caret, other: self.other }); }
        self.forth.clear();
        self.text.replace_range(a..b, t);
        (self.caret, self.other) = (a + t.len(), a + t.len());
        self.last = Some((by, self.caret));
    }
    fn go(&mut self, back: bool) -> bool {
        let Some(w) = (if back { &mut self.back } else { &mut self.forth }).pop() else { return false };
        let now = Was { text: std::mem::replace(&mut self.text, w.text), caret: std::mem::replace(&mut self.caret, w.caret), other: std::mem::replace(&mut self.other, w.other) };
        (if back { &mut self.forth } else { &mut self.back }).push(now);
        self.last = None;
        true
    }
}
enum TipState { None, Waits(u64, Instant), Shown(u64) }

pub struct Ui<M> {
    pub tree: Tree<M>,
    pub studio: Studio,
    pub scrolls: Scrolls,
    pub size: (f32, f32),
    pub scale: f32,
    pub look: Look,
    pub at: Pt,
    pub mods: Mods,
    here: bool,
    hot: Vec<u64>,
    press: Option<Press>,
    focus: Option<u64>,
    /// The ring around the focused thing shows only after a key was used.
    by_key: bool,
    /// What had the keyboard when something opened above everything. It gets it back when that is gone.
    under: Option<Option<u64>>,
    edit: Option<Edit>,
    /// The field that was left last, as it was then.
    left_at: Option<Edit>,
    tip: TipState,
    last_tip: Option<Instant>,
    click: Option<(Instant, Pt, u64)>,
    /// Two clicks within this time are a double click.
    pub twice: Duration,
    moving: Option<(u64, Instant)>,
    bar: Option<(u64, f32)>,
    clip: Box<dyn Clipboard>,
    /// Shown as if the pointer were over it: what an open menu belongs to.
    pub lit: Option<u64>,
    /// Has to be painted again.
    pub dirty: bool,
    /// The letters of the field with the keyboard, for screen readers.
    pub(crate) letters: Vec<ecad_access::Letter>,
    /// Nothing moves by itself, not even the caret.
    pub calm: bool,
}

impl<M: Clone> Ui<M> {
    pub fn new(studio: Studio, look: Look, clip: Box<dyn Clipboard>) -> Self {
        Self { tree: Tree::default(), studio, scrolls: Scrolls::new(), size: (0.0, 0.0), scale: 1.0, look, at: pt(-1.0, -1.0), mods: Mods::default(), here: false, hot: vec![], press: None, focus: None, by_key: false, under: None, edit: None, left_at: None, twice: Duration::from_millis(400), tip: TipState::None, last_tip: None, click: None, moving: None, bar: None, clip, lit: None, dirty: true, letters: vec![], calm: false }
    }

    /// Takes a new view. What is focused, pressed or scrolled stays if it is still there.
    pub fn show(&mut self, root: El<M>) -> Vec<M> {
        self.tree = Tree::build(root);
        self.tree.layout(rect(0.0, 0.0, self.size.0, self.size.1), &mut self.studio.fonts, &mut self.scrolls);
        self.dirty = true;
        let mut out = vec![];
        if self.focus.is_some_and(|k| self.tree.find(k).is_none()) { self.focus = None; self.edit = None; }
        if self.above() > 0 { self.under.get_or_insert(self.focus); }
        else if let Some(k) = self.under.take() && self.focus.is_none() && self.by_key { self.focus = k.filter(|k| self.tree.find(*k).is_some_and(|i| self.reach(i) && !matches!(self.tree.n[i].kind, Kind::Field(_)))); }
        if self.press.as_ref().is_some_and(|p| self.tree.find(p.key).is_none()) { self.press = None; }
        if self.press.is_none() { self.point(&mut out); }
        // a hint never comes because something new appeared under a resting pointer
        out
    }

    pub fn rect(&self, key: u64) -> Option<Rect> { self.tree.find(key).map(|i| self.tree.n[i].r) }
    pub fn typing(&self) -> bool { self.edit.is_some() }
    pub fn focused(&self) -> Option<u64> { self.focus }
    /// Whether it got there with the Tab key. A click leaves the keyboard on things, too, but without a ring around them.
    pub fn walked(&self) -> bool { self.by_key && self.focus.is_some() }
    pub fn pressed(&self) -> bool { self.press.is_some() }
    pub fn is_hot(&self, key: u64) -> bool { self.hot.contains(&key) }
    /// The hint to be shown now, and the key of the thing it belongs to.
    pub fn tip(&self) -> Option<(Tip, u64)> { if let TipState::Shown(k) = self.tip { self.tree.find(k).and_then(|i| self.tree.n[i].on.tip.clone()).map(|t| (t, k)) } else { None } }

    pub fn set_focus(&mut self, key: Option<u64>) {
        if self.focus == key && self.edit.is_some() == key.and_then(|k| self.tree.find(k)).is_some_and(|i| matches!(self.tree.n[i].kind, Kind::Field(_))) { return; }
        self.focus = key;
        self.edit = key.and_then(|k| self.tree.find(k)).and_then(|i| if let Kind::Field(f) = &self.tree.n[i].kind { Some(Edit::new(self.tree.n[i].key, f.text.clone())) } else { None });
        self.dirty = true;
    }

    /// Gives the keyboard to something, as if it had been reached with the Tab key.
    pub fn walk_to(&mut self, key: u64) { self.by_key = true; self.set_focus(Some(key)); }

    // ---- the pointer ----

    /// The topmost thing at a point; things that let clicks through are skipped.
    fn under(&self, id: Id, p: Pt) -> Option<Id> {
        let n = &self.tree.n[id];
        if n.s.clip && !(n.r.has(p) && n.seen.has(p)) { return None; }
        let kids: Vec<Id> = self.tree.kids(id).collect();
        for lifted in [true, false] {
            for k in kids.iter().rev().filter(|k| self.tree.n[**k].s.abs.is_some() == lifted) {
                let Some(h) = self.under(*k, p) else { continue };
                // the words and signs on something that lets clicks through do so too
                if !n.on.through || self.up(h).take_while(|i| *i != id).any(|i| self.takes(i)) { return Some(h); }
            }
        }
        (!n.on.through && n.r.has(p) && n.seen.has(p)).then_some(id)
    }
    /// It does something with the pointer, or keeps it from what lies behind.
    fn takes(&self, id: Id) -> bool {
        let (n, o) = (&self.tree.n[id], &self.tree.n[id].on);
        !o.through && (n.s.scroll || matches!(n.kind, Kind::Field(_)) || o.solid || o.focus || o.click.is_some() || o.double.is_some() || o.menu.is_some() || o.drag.is_some() || o.raw.is_some() || o.enter.is_some() || o.leave.is_some() || o.tip.is_some())
    }
    fn hit(&self, p: Pt) -> Option<Id> { if self.tree.n.is_empty() { None } else { self.under(0, p) } }
    /// Whether the pointer finds this element at its middle, and nothing that lies over it.
    pub fn in_front(&self, id: Id) -> bool { self.hit(self.tree.n[id].r.meet(self.tree.n[id].seen).mid()).is_some_and(|h| self.up(id).any(|i| i == h)) }
    pub(crate) fn up(&self, from: Id) -> impl Iterator<Item = Id> + '_ { let mut i = from; std::iter::from_fn(move || if i == NONE { None } else { let c = i; i = self.tree.n[c].up; Some(c) }) }

    /// Looks what the pointer is over, and tells those it came to and left.
    fn point(&mut self, out: &mut Vec<M>) {
        let hit = if self.here { self.hit(self.at) } else { None };
        let hot: Vec<u64> = hit.map(|h| self.up(h).map(|i| self.tree.n[i].key).collect()).unwrap_or_default();
        if hot == self.hot { return; }
        for k in &self.hot { if !hot.contains(k) && let Some(i) = self.tree.find(*k) { if let Some(m) = &self.tree.n[i].on.leave { out.push(m.clone()); } if let Some(r) = &self.tree.n[i].on.raw && let Some(m) = r(Raw::Leave, self.tree.n[i].r) { out.push(m); } } }
        for k in hot.iter().rev() { if !self.hot.contains(k) && let Some(i) = self.tree.find(*k) && let Some(m) = &self.tree.n[i].on.enter { out.push(m.clone()); } }
        self.hot = hot;
        self.dirty = true;
    }

    pub fn cursor(&self) -> Cursor {
        let from = match &self.press { Some(p) => self.tree.find(p.key), None => self.hot.first().and_then(|k| self.tree.find(*k)) };
        from.and_then(|h| self.up(h).map(|i| self.tree.n[i].s.cursor).find(|c| *c != Cursor::Same)).unwrap_or(Cursor::Arrow)
    }

    fn drag(&self, phase: Phase, p: &Press, at: Pt, r: Rect) -> Drag { Drag { phase, from: p.from, at, by: at - p.last, button: p.button, mods: self.mods, r, moved: p.moved, double: p.double } }

    pub fn moved(&mut self, at: Pt) -> Vec<M> {
        let mut out = vec![];
        (self.at, self.here) = (at, true);
        if let Some((k, grab)) = self.bar { self.pull_bar(k, grab); return out; }
        if let Some(mut p) = self.press.take() {
            // a small tremble is not a drag
            if !p.moved && (at - p.from).len() < 4.0 { self.press = Some(p); return out; }
            let first = !std::mem::replace(&mut p.moved, true);
            if let Some(i) = self.tree.find(p.key) {
                let r = self.tree.n[i].r;
                if let Some(f) = &self.tree.n[i].on.raw { out.extend(f(Raw::Drag(self.drag(if first { Phase::Start } else { Phase::Move }, &p, at, r)), r)); }
                else if p.drag && let Some(f) = &self.tree.n[i].on.drag {
                    if first { let mut d = self.drag(Phase::Start, &p, at, r); d.by = pt(0.0, 0.0); out.extend(f(d)); }
                    out.extend(f(self.drag(Phase::Move, &p, at, r)));
                }
                else if self.edit.as_ref().is_some_and(|e| e.key == p.key) { let c = self.caret_at(i, at); if let Some(e) = &mut self.edit { e.caret = c; } self.dirty = true; }
            }
            p.last = at;
            if self.press.is_none() { self.press = Some(p); }
            return out;
        }
        self.point(&mut out);
        if let Some(h) = self.hot.first().and_then(|k| self.tree.find(*k)) {
            if let Some(i) = self.up(h).find(|i| self.tree.n[*i].on.raw.is_some()) && i == h && let Some(f) = &self.tree.n[i].on.raw { out.extend(f(Raw::Move(at, self.mods), self.tree.n[i].r)); }
            let tip = self.up(h).find(|i| self.tree.n[*i].on.tip.is_some()).map(|i| self.tree.n[i].key);
            let now = Instant::now();
            match (&self.tip, tip) {
                (TipState::Shown(k) | TipState::Waits(k, _), Some(t)) if *k == t => {}
                (_, Some(t)) => {
                    let soon = matches!(self.tip, TipState::Shown(_)) || self.last_tip.is_some_and(|l| now - l < Duration::from_millis(350));
                    if let TipState::Shown(_) = self.tip { self.last_tip = Some(now); }
                    self.tip = TipState::Waits(t, now + Duration::from_millis(if soon { 60 } else { 480 }));
                    self.dirty = true;
                }
                (_, None) => self.no_tip(),
            }
        }
        if let Some(k) = self.hot.iter().find(|k| self.tree.find(**k).is_some_and(|i| self.tree.n[i].s.scroll)) { self.moving = Some((*k, Instant::now() + Duration::from_millis(900))); self.dirty = true; }
        out
    }

    fn no_tip(&mut self) { if let TipState::Shown(_) = self.tip { self.last_tip = Some(Instant::now()); self.dirty = true; } self.tip = TipState::None; }

    pub fn left(&mut self) -> Vec<M> { let mut out = vec![]; self.here = false; if self.press.is_none() { self.point(&mut out); } self.no_tip(); out }

    pub fn down(&mut self, button: u8) -> Vec<M> {
        // one button at a time: what the one before holds is let go, also when its release never came
        let mut out = match self.press.as_ref().map(|p| p.button) { Some(b) => self.release(b), None => vec![] };
        self.no_tip();
        self.by_key = false;
        self.point(&mut out);
        if button == 0 && let Some((k, grab)) = self.bar_at(self.at) { self.bar = Some((k, grab)); self.pull_bar(k, grab); return out; }
        let hit = self.hot.first().and_then(|k| self.tree.find(*k));
        // whoever was typed into is done when something else is pressed
        let to = hit.and_then(|h| self.up(h).find(|i| self.tree.n[*i].on.focus)).map(|i| self.tree.n[i].key);
        let first = button == 0 && self.focus != to;
        if first { out.extend(self.finish()); self.set_focus(to); }
        let Some(h) = hit else { return out };
        let now = Instant::now();
        let takes = |i: &Id| { let o = &self.tree.n[*i].on; o.raw.is_some() || o.solid || match button { 0 => o.click.is_some() || o.drag.is_some() || o.double.is_some() || matches!(self.tree.n[*i].kind, Kind::Field(_)), 2 => o.menu.is_some(), _ => false } };
        let Some(i) = self.up(h).find(takes) else { return out };
        if button == 2 && self.tree.n[i].on.at_once { out.extend(self.tree.n[i].on.menu.clone()); return out; }
        let key = self.tree.n[i].key;
        let double = button == 0 && self.click.take().is_some_and(|(t, p, k)| k == key && now - t < self.twice && (p - self.at).len() < 5.0);
        if button == 0 && !double { self.click = Some((now, self.at, key)); }
        let p = Press { key, from: self.at, last: self.at, button, moved: false, double, drag: button == 0 && self.tree.n[i].on.drag.is_some() };
        if let Some(f) = &self.tree.n[i].on.raw { let r = self.tree.n[i].r; out.extend(f(Raw::Down(self.drag(Phase::Start, &p, self.at, r)), r)); }
        if let Kind::Field(_) = &self.tree.n[i].kind {
            let c = self.caret_at(i, self.at);
            // the click that opens a field picks everything in it, the next one sets the caret
            if let Some(e) = &mut self.edit { if double { (e.caret, e.other) = (e.text.len(), 0); } else if !first { e.caret = c; if !self.mods.shift { e.other = c; } } e.since = now; }
        }
        self.press = Some(p);
        self.dirty = true;
        out
    }

    pub fn release(&mut self, button: u8) -> Vec<M> {
        let mut out = vec![];
        if self.bar.take().is_some() { self.dirty = true; return out; }
        let Some(p) = self.press.take_if(|p| p.button == button) else { return out };
        if let Some(i) = self.tree.find(p.key) {
            let n = &self.tree.n[i];
            let over = n.r.has(self.at);
            if let Some(f) = &n.on.raw { out.extend(f(Raw::Up(self.drag(Phase::End, &p, self.at, n.r)), n.r)); }
            else if p.moved && p.drag && let Some(f) = &n.on.drag { out.extend(f(self.drag(Phase::End, &p, self.at, n.r))); }
            else if button == 2 && over { out.extend(n.on.menu.clone()); }
            else if button == 0 && over && (!p.moved || n.on.drag.is_none()) { if p.double && let Some(m) = &n.on.double { out.push(m.clone()); } else { out.extend(n.on.click.clone()); } }
        }
        self.dirty = true;
        self.point(&mut out);
        out
    }

    /// Ends a drag without its result.
    pub fn stop(&mut self) -> Vec<M> {
        let Some(p) = self.press.take() else { return vec![] };
        self.dirty = true;
        let Some(i) = self.tree.find(p.key) else { return vec![] };
        let n = &self.tree.n[i];
        let d = self.drag(Phase::Stop, &p, self.at, n.r);
        if let Some(f) = &n.on.raw { f(Raw::Up(d), n.r).into_iter().collect() } else if p.moved && let Some(f) = &n.on.drag { f(d).into_iter().collect() } else { vec![] }
    }

    /// The first thing below the pointer that wants the wheel: its key, and whether it is a list. `None` if nothing does.
    pub fn over(&self) -> Option<(u64, bool)> {
        let h = self.hit(self.at)?;
        self.up(h).find_map(|i| { let n = &self.tree.n[i]; if n.on.raw.is_some() { Some((n.key, false)) } else { (n.s.scroll && n.inside > n.r.h + 0.5).then_some((n.key, true)) } })
    }

    pub fn wheel(&mut self, by: f32) -> Vec<M> {
        self.no_tip();
        let Some(h) = self.hit(self.at) else { return vec![] };
        let path: Vec<Id> = self.up(h).collect();
        for i in path {
            let n = &self.tree.n[i];
            if let Some(f) = &n.on.raw { return f(Raw::Wheel(self.at, by, self.mods), n.r).into_iter().collect(); }
            if n.s.scroll && n.inside > n.r.h + 0.5 {
                let (k, most) = (n.key, n.inside - n.r.h);
                let s = self.scrolls.entry(k).or_insert(0.0);
                *s = (*s + by).clamp(0.0, most);
                self.moving = Some((k, Instant::now() + Duration::from_millis(900)));
                self.again();
                let mut out = vec![];
                self.point(&mut out);
                return out;
            }
        }
        vec![]
    }

    /// Places everything again without a new view, for example after scrolling.
    fn again(&mut self) { self.tree.layout(rect(0.0, 0.0, self.size.0, self.size.1), &mut self.studio.fonts, &mut self.scrolls); self.dirty = true; }

    /// Brings a thing into view inside the box that scrolls it.
    pub fn reveal(&mut self, key: u64) {
        if let Some(i) = self.tree.find(key) { self.reveal_at(i); }
    }
    /// The same for something without a name of its own, by its place in the tree.
    pub fn reveal_at(&mut self, i: Id) {
        let r = self.tree.n[i].r;
        let Some(s) = self.up(i).find(|s| self.tree.n[*s].s.scroll) else { return };
        let (b, k) = (self.tree.n[s].r, self.tree.n[s].key);
        let by = if r.y < b.y + 4.0 { r.y - b.y - 8.0 } else if r.bottom() > b.bottom() - 4.0 { r.bottom() - b.bottom() + 8.0 } else { return };
        *self.scrolls.entry(k).or_insert(0.0) += by;
        self.again();
    }

    // ---- slim scroll bars above the content ----

    fn thumb(&self, i: Id) -> Option<Rect> {
        let n = &self.tree.n[i];
        if !n.s.scroll || n.inside <= n.r.h + 0.5 { return None; }
        let (track, at) = (n.r.h - 6.0, self.scrolls.get(&n.key).copied().unwrap_or(0.0));
        let h = (track * n.r.h / n.inside).max(28.0);
        Some(rect(n.r.right() - 8.0, n.r.y + 3.0 + (track - h) * at / (n.inside - n.r.h), 5.0, h))
    }
    fn bar_at(&self, p: Pt) -> Option<(u64, f32)> { (0..self.tree.n.len()).find_map(|i| self.thumb(i).filter(|t| rect(t.x - 5.0, t.y, 14.0, t.h).has(p) && self.tree.n[i].seen.has(p)).map(|t| (self.tree.n[i].key, p.y - t.y))) }
    fn pull_bar(&mut self, key: u64, grab: f32) {
        let Some(i) = self.tree.find(key) else { return };
        let Some(t) = self.thumb(i) else { return };
        let n = &self.tree.n[i];
        let track = n.r.h - 6.0 - t.h;
        let v = ((self.at.y - grab - n.r.y - 3.0) / track.max(1.0)).clamp(0.0, 1.0) * (n.inside - n.r.h);
        self.scrolls.insert(key, v);
        self.again();
    }

    pub fn copy(&mut self, t: String) { self.clip.set(t); }
    pub fn pasted(&mut self) -> Option<String> { self.clip.get().filter(|t| !t.trim().is_empty()) }

    // ---- keys ----

    fn focused_node(&self) -> Option<Id> { self.focus.and_then(|f| self.tree.find(f)).filter(|i| *i >= self.above()) }
    /// Whether the thing with the keyboard can be pulled, and where its middle is.
    pub fn can_pull(&self) -> Option<Pt> { self.focused_node().filter(|i| { let o = &self.tree.n[*i].on; o.drag.is_some() || o.raw.is_some() }).map(|i| { let n = &self.tree.n[i]; n.r.meet(n.seen).mid() }) }
    /// What the thing with the keyboard does on the right button, and its middle.
    pub fn menu_here(&mut self) -> Option<(M, Pt)> { let i = self.focused_node()?; let m = self.up(i).find_map(|i| self.tree.n[i].on.menu.clone().filter(|_| !self.tree.n[i].on.at_once))?; let n = &self.tree.n[i]; Some((m, n.r.meet(n.seen).mid())) }

    /// What was typed last goes to its field, as when Enter is pressed or something else is clicked.
    pub fn finish(&mut self) -> Option<M> {
        let e = self.edit.take()?;
        self.dirty = true;
        let m = self.tree.find(e.key).and_then(|i| if let Kind::Field(f) = &self.tree.n[i].kind { f.leave.as_ref().map(|f| f(e.text.clone())) } else { None });
        self.left_at = Some(e);
        m
    }

    /// Writes something into a field as if it had been typed there: where the caret is, or was when a click elsewhere
    /// ended the typing, else at the end.
    pub fn insert(&mut self, key: u64, t: &str) -> Vec<M> {
        let mut out = vec![];
        if self.edit.as_ref().is_none_or(|e| e.key != key) {
            let was = self.left_at.take().filter(|l| l.key == key);
            out.extend(self.finish());
            self.set_focus(Some(key));
            if let Some(e) = &mut self.edit { match was.filter(|w| w.text == e.text) { Some(w) => *e = w, None => e.other = e.caret } }
        }
        self.write(t, By::Other, &mut out);
        out
    }

    /// A key. Gives back whether it was used here.
    pub fn key(&mut self, k: Key, out: &mut Vec<M>) -> bool {
        self.no_tip();
        if k == Key::Escape && self.press.is_some() { out.extend(self.stop()); return true; }
        if self.edit.is_some() && k != Key::Tab { return self.edit_key(k, out); }
        match k {
            Key::Tab => { out.extend(self.finish()); self.by_key = true; self.next_focus(self.mods.shift); true }
            Key::Enter | Key::Space if self.by_key => { let m = self.focus.and_then(|f| self.tree.find(f)).filter(|i| *i >= self.above()).and_then(|i| { let o = &self.tree.n[i].on; o.click.clone().or(o.double.clone()) }); let used = m.is_some(); out.extend(m); used }
            Key::Left | Key::Right | Key::Up | Key::Down | Key::PageUp | Key::PageDown if self.by_key && let Some(f) = self.focused_node().and_then(|i| self.tree.n[i].on.step.clone()) => {
                let big = if self.mods.shift { 10.0 } else if self.mods.alt { 0.1 } else { 1.0 };
                out.extend(f(match k { Key::Left | Key::Down => -big, Key::PageDown => -10.0, Key::PageUp => 10.0, _ => big }));
                self.dirty = true;
                true
            }
            Key::Left | Key::Right | Key::Up | Key::Down if self.by_key && self.focus.is_some() => { self.step_focus(k); true }
            // what is open above everything closes at once
            Key::Escape if self.by_key && self.focus.is_some() && self.above() == 0 => { self.set_focus(None); self.by_key = false; true }
            _ => false,
        }
    }

    /// Where the things begin that nothing lies over. A sheet or a list that is open covers the whole window, and the keyboard stays in it.
    pub(crate) fn above(&self) -> Id { let (w, h) = self.size; self.tree.n.iter().rposition(|n| n.on.solid && n.r.x <= 0.5 && n.r.y <= 0.5 && n.r.right() >= w - 0.5 && n.r.bottom() >= h - 0.5).unwrap_or(0) }
    /// Goes on to the next thing that can be pressed or typed into, as the Tab key does, or to the one before it.
    pub fn walk(&mut self, back: bool) -> Vec<M> { let v = self.finish().into_iter().collect(); self.by_key = true; self.next_focus(back); v }
    /// The keyboard can stand on it.
    pub(crate) fn reach(&self, i: Id) -> bool { self.tree.n[i].on.focus || self.tree.n[i].on.keys }
    /// Everything in front that the keyboard can reach, area by area.
    fn in_order(&self) -> Vec<Id> {
        let mut l: Vec<(u8, Id)> = (self.above()..self.tree.n.len()).filter(|i| self.reach(*i) && !self.tree.n[*i].r.meet(self.tree.n[*i].seen).is_empty()).map(|i| (self.area_of(i), i)).collect();
        l.sort();
        l.into_iter().map(|q| q.1).collect()
    }
    fn area_of(&self, i: Id) -> u8 { self.up(i).find_map(|i| self.tree.n[i].on.about.as_ref().map(|a| a.area).filter(|a| *a > 0)).unwrap_or(u8::MAX) }
    /// Goes on to the next area of the window, or to the one before it.
    pub fn walk_area(&mut self, back: bool) -> Vec<M> {
        let out = self.finish().into_iter().collect();
        self.by_key = true;
        let mut first: Vec<(u8, Id)> = self.in_order().into_iter().map(|i| (self.area_of(i), i)).collect();
        first.dedup_by_key(|q| q.0);
        let now = self.focus.and_then(|k| self.tree.find(k)).map(|i| self.area_of(i));
        let to = if back { first.iter().rev().find(|q| now.is_some_and(|n| q.0 < n)).or(first.last()) } else { first.iter().find(|q| now.is_none_or(|n| q.0 > n)).or(first.first()) };
        if let Some(k) = to.map(|q| self.tree.n[q.1].key) { self.set_focus(Some(k)); self.reveal(k); }
        out
    }
    fn next_focus(&mut self, back: bool) {
        let list = self.in_order();
        if list.is_empty() { return; }
        let now = self.focus.and_then(|k| list.iter().position(|i| self.tree.n[*i].key == k));
        let n = match now { None => if back { list.len() - 1 } else { 0 }, Some(i) => (i + if back { list.len() - 1 } else { 1 }) % list.len() };
        let k = self.tree.n[list[n]].key;
        self.set_focus(Some(k));
        self.reveal(k);
    }
    /// The nearest thing in the direction of the arrow.
    fn step_focus(&mut self, k: Key) {
        let Some(from) = self.focus.and_then(|k| self.rect(k)) else { return };
        let (a, d) = (from.mid(), match k { Key::Left => pt(-1.0, 0.0), Key::Right => pt(1.0, 0.0), Key::Up => pt(0.0, -1.0), _ => pt(0.0, 1.0) });
        let best = (self.above()..self.tree.n.len()).filter(|i| self.reach(*i)).filter_map(|i| { let v = self.tree.n[i].r.mid() - a; let along = v.dot(d); (along > 2.0).then(|| (along + 2.5 * v.dot(d.side()).abs(), self.tree.n[i].key)) }).min_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((_, k)) = best { self.set_focus(Some(k)); self.reveal(k); }
    }

    fn edit_key(&mut self, k: Key, out: &mut Vec<M>) -> bool {
        let Mods { shift, ctrl, .. } = self.mods;
        let Some(e) = &mut self.edit else { return false };
        e.since = Instant::now();
        self.dirty = true;
        let (a, b) = (e.caret.min(e.other), e.caret.max(e.other));
        let before = |t: &str, i: usize| if ctrl { t[..i].trim_end().rfind(' ').map_or(0, |p| p + 1) } else { t[..i].grapheme_indices(true).next_back().map_or(0, |g| g.0) };
        let after = |t: &str, i: usize| if ctrl { t[i..].find(' ').map_or(t.len(), |p| i + p + 1) } else { t[i..].graphemes(true).next().map_or(i, |g| i + g.len()) };
        let mut changed = false;
        match k {
            Key::Left => { e.caret = if a != b && !shift { a } else { before(&e.text, e.caret) }; if !shift { e.other = e.caret; } }
            Key::Right => { e.caret = if a != b && !shift { b } else { after(&e.text, e.caret) }; if !shift { e.other = e.caret; } }
            Key::Home => { e.caret = 0; if !shift { e.other = 0; } }
            Key::End => { e.caret = e.text.len(); if !shift { e.other = e.caret; } }
            Key::Backspace | Key::Delete => {
                let (a, b) = if a != b { (a, b) } else if k == Key::Backspace { (before(&e.text, a), a) } else { (a, after(&e.text, a)) };
                if a != b { e.put(a, b, "", By::Deleting); changed = true; }
            }
            Key::Char(c) if ctrl => match c.to_ascii_lowercase() {
                'a' => (e.other, e.caret) = (0, e.text.len()),
                'c' | 'x' => if a != b { self.clip.set(e.text[a..b].into()); if c.eq_ignore_ascii_case(&'x') { e.put(a, b, "", By::Other); changed = true; } },
                'v' => if let Some(t) = self.clip.get() { let t: String = t.chars().filter(|c| !c.is_control()).collect(); e.put(a, b, &t, By::Other); changed = true; },
                _ => return false,
            },
            Key::Char(_) | Key::Space => return false,
            Key::Enter | Key::Escape => {
                let text = std::mem::take(&mut e.text);
                let i = self.tree.find(e.key);
                self.edit = None;
                self.focus = None;
                if let Some(Kind::Field(f)) = i.map(|i| &self.tree.n[i].kind) { out.extend(if k == Key::Enter { f.enter.as_ref().or(f.leave.as_ref()).map(|f| f(text)) } else { f.cancel.clone() }); }
                return true;
            }
            _ => return false,
        }
        if changed { self.changed(out); }
        true
    }
    fn changed(&mut self, out: &mut Vec<M>) { if let Some(e) = &self.edit && let Some(i) = self.tree.find(e.key) && let Kind::Field(f) = &self.tree.n[i].kind { out.extend(f.change.as_ref().map(|f| f(e.text.clone()))); } }

    /// Letters from the keyboard, already put together by the system.
    pub fn typed(&mut self, t: &str, out: &mut Vec<M>) -> bool {
        !self.mods.ctrl && self.write(t, By::Typing, out)
    }
    fn write(&mut self, t: &str, by: By, out: &mut Vec<M>) -> bool {
        let Some(e) = &mut self.edit else { return false };
        let t: String = t.chars().filter(|c| !c.is_control()).collect();
        if t.is_empty() { return false; }
        e.put(e.caret.min(e.other), e.caret.max(e.other), &t, by);
        e.since = Instant::now();
        self.dirty = true;
        self.changed(out);
        true
    }
    /// Takes back what was typed last into the field with the keyboard, or brings it again. False if there is nothing left of it.
    pub fn retype(&mut self, back: bool, out: &mut Vec<M>) -> bool {
        let Some(e) = &mut self.edit else { return false };
        if !e.go(back) { return false; }
        e.since = Instant::now();
        self.dirty = true;
        self.changed(out);
        true
    }
    /// The field with the keyboard: its text, the caret and the other end of what is picked.
    pub(crate) fn edited(&self, key: u64) -> Option<(&str, usize, usize)> { self.edit.as_ref().filter(|e| e.key == key).map(|e| (e.text.as_str(), e.caret, e.other)) }
    /// Puts the caret there and picks what lies between, in bytes.
    pub fn pick_text(&mut self, other: usize, caret: usize) { if let Some(e) = &mut self.edit { let at = |v: usize| { let mut v = v.min(e.text.len()); while !e.text.is_char_boundary(v) { v -= 1; } v }; (e.other, e.caret) = (at(other), at(caret)); e.since = Instant::now(); self.dirty = true; } }
    /// Puts other text into the field that is being typed into.
    pub fn set_text(&mut self, t: String) { if let Some(e) = &mut self.edit { e.put(0, e.text.len(), &t, By::Other); self.dirty = true; } }
    pub fn text(&self) -> Option<&str> { self.edit.as_ref().map(|e| e.text.as_str()) }

    fn caret_at(&mut self, i: Id, p: Pt) -> usize {
        let n = &self.tree.n[i];
        let Kind::Field(f) = &n.kind else { return 0 };
        let Some(e) = self.edit.as_ref().filter(|e| e.key == n.key) else { return 0 };
        let l = self.studio.fonts.line(&e.text, f.ty);
        let x = p.x - n.r.x - n.s.pad.left - field_shift(f.put, n.r.w - n.s.pad.wide(), l.width) + e.left;
        e.text.grapheme_indices(true).map(|g| g.0).chain([e.text.len()]).min_by(|a, b| (l.caret(*a) - x).abs().total_cmp(&(l.caret(*b) - x).abs())).unwrap_or(0)
    }

    // ---- time ----

    /// When something has to be drawn again although nothing happened.
    pub fn wake(&self) -> Option<Instant> {
        let tip = if let TipState::Waits(_, t) = self.tip { Some(t) } else { None };
        let blink = self.edit.as_ref().map(|e| { let n = e.since.elapsed().as_millis() / 530 + 1; e.since + Duration::from_millis(530 * n as u64) });
        [tip, blink.filter(|_| !self.calm), self.moving.map(|m| m.1)].into_iter().flatten().min()
    }
    /// Time has passed. True if a hint appeared, so that the view has to be made again.
    pub fn tick(&mut self) -> bool {
        let now = Instant::now();
        if self.edit.is_some() && !self.calm { self.dirty = true; }
        if self.moving.is_some_and(|m| m.1 <= now) { self.moving = None; self.dirty = true; }
        if let TipState::Waits(k, t) = self.tip && t <= now { self.tip = TipState::Shown(k); self.dirty = true; return true; }
        false
    }

    // ---- painting ----

    pub fn paint(&mut self, out: &mut Vec<Quad>) {
        for _ in 0..2 {
            out.clear();
            self.studio.atlas.pics.begin();
            let mut b = Brush::new(out, &mut self.studio, self.scale);
            let p = Painter { tree: &self.tree, scrolls: &self.scrolls, hot: if self.here || self.press.is_some() { &self.hot } else { &[] }, lit: self.lit, press: self.press.as_ref().map(|p| p.key), focus: self.focus.filter(|_| self.by_key), edit: self.edit.as_ref(), look: self.look, at: self.at, moving: self.moving.map(|m| m.0).or(self.bar.map(|b| b.0)), calm: self.calm, late: RefCell::default() };
            if !self.tree.n.is_empty() { p.node(0, self.look.ink, &mut b); }
            if !self.studio.atlas.renew() { break; }
        }
        // the field follows its caret
        if let Some(e) = &mut self.edit && let Some(i) = self.tree.find(e.key) && let Kind::Field(f) = &self.tree.n[i].kind {
            let n = &self.tree.n[i];
            let l = self.studio.fonts.line(&e.text, f.ty);
            let (room, x) = (n.r.w - n.s.pad.wide(), l.caret(e.caret));
            let left = if l.width <= room { 0.0 } else { e.left.clamp(x - room + 2.0, x.max(0.0)) };
            if (left - e.left).abs() > 0.5 { e.left = left; self.dirty = true; return; }
        }
        self.dirty = false;
    }
}

fn field_shift(p: Put, room: f32, w: f32) -> f32 { match p { Put::End => (room - w).max(0.0), Put::Center => ((room - w) / 2.0).max(0.0), _ => 0.0 } }

struct Painter<'a, M> { tree: &'a Tree<M>, scrolls: &'a Scrolls, hot: &'a [u64], lit: Option<u64>, press: Option<u64>, focus: Option<u64>, edit: Option<&'a Edit>, look: Look, at: Pt, moving: Option<u64>, calm: bool, /** What hangs somewhere waits here until everything around it is painted. */ late: RefCell<Vec<(Id, Color)>> }

impl<M: Clone> Painter<'_, M> {
    fn node(&self, id: Id, ink: Color, b: &mut Brush<'_>) {
        let n = &self.tree.n[id];
        if n.s.alpha <= 0.001 || (n.s.clip && n.r.meet(n.seen).is_empty()) { return; }
        let hot = self.hot.contains(&n.key) && self.press.is_none_or(|p| p == n.key) || self.lit == Some(n.key);
        let press = hot && self.press == Some(n.key);
        let old = b.fade(n.s.alpha);
        let s = &n.s;
        for d in s.shadows.iter().rev() { b.shadow(n.r, s.radius, d.d, d.blur, d.color); }
        let ring = if hot { s.hover.ring.or(s.paint.ring) } else { s.paint.ring };
        if let Some((w, c)) = ring { b.ring(n.r, s.radius, w, c); }
        let (rw, rc) = s.rim.unwrap_or((0.0, Color::NONE));
        b.panel(n.r, s.radius, s.paint.fill.unwrap_or(Color::NONE), rw, rc);
        if let Some(c) = if press { s.press.fill.or(s.hover.fill) } else if hot { s.hover.fill } else { None } { b.fill(n.r, s.radius, c); }
        if let Some(c) = s.line_top { b.fill(rect(n.r.x, n.r.y, n.r.w, 1.0 / b.scale().max(1.0)), 0.0, c); }
        let ink = if hot { s.hover.ink.or(s.paint.ink) } else { s.paint.ink }.unwrap_or(ink);
        let q = n.r.inset(s.pad);
        if s.clip { b.cut(n.r, s.radius); }
        match &n.kind {
            Kind::Box => {}
            Kind::Text(t) => self.text(n, t.put, t.strike, q, ink, b),
            Kind::Icon { name, size, width, inks } => b.icon(name, pt(q.x + (q.w - size) / 2.0, q.y + (q.h - size) / 2.0), *size, *width, inks.unwrap_or(Inks { ink, new: self.look.new, gone: self.look.gone })),
            Kind::Draw(f) => f(b, Now { r: n.r, hover: hot, press, focus: self.focus == Some(n.key), at: self.at }),
            Kind::Field(f) => {
                let e = self.edit.filter(|e| e.key == n.key);
                let t = e.map_or(f.text.as_str(), |e| &e.text);
                let l = b.studio.fonts.line(&if t.is_empty() { crate::tongue::shown(&f.hint) } else { t.to_string() }, f.ty);
                let x = q.x + field_shift(f.put, q.w, if t.is_empty() { 0.0 } else { l.width }) - e.map_or(0.0, |e| e.left);
                let y = q.y + (q.h - l.up - l.down) / 2.0 + l.up;
                b.cut(q.grow(1.0), 0.0);
                if let Some(e) = e.filter(|e| e.caret != e.other) { let (a, z) = (l.caret(e.caret.min(e.other)), l.caret(e.caret.max(e.other))); b.fill(rect(x + a, y - l.up, z - a, l.up + l.down), 2.0, f.mark); }
                let hint_x = if t.is_empty() && f.put == Put::End { q.right() - l.width - 3.0 } else { x };
                b.text(pt(hint_x, y), &l, Type { ..f.ty }, if t.is_empty() { f.hint_color } else { f.color });
                if let Some(e) = e.filter(|e| self.calm || (e.since.elapsed().as_millis() / 530).is_multiple_of(2)) { let c = if t.is_empty() { 0.0 } else { l.caret(e.caret) }; b.fill(rect((x + c).min(q.right() - 1.0), y - l.up, 1.5, l.up + l.down), 0.0, f.color); }
                b.back();
            }
        }
        for lifted in [false, true] {
            for k in self.tree.kids(id) {
                let s = &self.tree.n[k].s;
                if s.abs.is_some() != lifted { continue; }
                // a menu of the window lies where it stands in the list; a note inside a panel lies above that whole panel
                if s.hang.is_some() && id != 0 { self.late.borrow_mut().push((k, ink)); continue; }
                self.node(k, ink, b);
                if id == 0 && lifted { self.rest(b); }
            }
            if id == 0 { self.rest(b); }
        }
        if s.clip { b.back(); }
        if s.scroll && n.inside > n.r.h + 0.5 {
            // pale until the pointer comes, so that it can be seen that there is more
            let (track, at) = (n.r.h - 6.0, self.scrolls.get(&n.key).copied().unwrap_or(0.0));
            let h = (track * n.r.h / n.inside).max(28.0);
            let wide = if self.moving == Some(n.key) && self.at.x > n.r.right() - 14.0 { 7.0 } else { 5.0 };
            b.fill(rect(n.r.right() - 3.0 - wide, n.r.y + 3.0 + (track - h) * at / (n.inside - n.r.h), wide, h), wide / 2.0, if hot || self.moving == Some(n.key) { self.look.thumb } else { self.look.thumb.fade(0.5) });
        }
        if self.focus == Some(n.key) { self.ring(n, b); }
        b.set_fade(old);
    }

    /// Where the keyboard is. In a large picture that one works in, a cross shows where its pointer stands.
    fn ring(&self, n: &crate::layout::Node<M>, b: &mut Brush<'_>) {
        let c = self.look.focus;
        if !(n.on.keys && n.on.raw.is_some() && n.on.step.is_none()) { b.ring(n.r.grow(1.0), n.s.radius + 1.0, 2.0, c); return; }
        b.ring(n.r, n.s.radius, 2.0, c);
        if !n.r.has(self.at) { return; }
        let p = self.at;
        for d in [pt(1.0, 0.0), pt(-1.0, 0.0), pt(0.0, 1.0), pt(0.0, -1.0)] { for (w, c) in [(5.0, crate::geom::rgb(0xffffff)), (2.0, c)] { b.line(p + d * 5.0, p + d * 17.0, w, c); } }
    }
    fn rest(&self, b: &mut Brush<'_>) { while let Some((k, ink)) = { let l = self.late.borrow_mut().pop(); l } { self.node(k, ink, b); } }

    fn text(&self, n: &crate::layout::Node<M>, put: Put, strike: bool, q: Rect, ink: Color, b: &mut Brush<'_>) {
        let Some(set) = &n.set else { return };
        let high = set.line_h * set.lines.len() as f32;
        let mut y = q.y + (q.h - high).max(0.0) / 2.0;
        for (l, w) in &set.lines {
            let x = q.x + match put { Put::Center => (q.w - w) / 2.0, Put::End => q.w - w, _ => 0.0 };
            // one base line for all looks in a line, set for the largest
            let (up, down) = l.iter().fold((0.0f32, 0.0f32), |a, p| (a.0.max(p.line.up), a.1.max(p.line.down)));
            let base = y + (set.line_h - up - down) / 2.0 + up;
            for p in l {
                let c = p.color.unwrap_or(ink);
                b.text(pt(x + p.x, base), &p.line, p.ty, c);
                if let Some(u) = p.under { let t = 1.0f32.max(b.scale().floor()) / b.scale(); b.fill(rect(x + p.x, base + 2.5, p.line.width, t), 0.0, u); }
            }
            if strike { b.fill(rect(x, base - up * 0.3, *w, 1.0), 0.0, ink); }
            y += set.line_h;
        }
    }
}
