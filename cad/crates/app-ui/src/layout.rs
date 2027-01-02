//! Works out where every element goes: rows and columns that share out room, text in lines, layers, scrolling.
use crate::el::{Dir, El, Hang, Kind, On, Put, Side, Style, Text, To};
use crate::font::{Fonts, Line, Type};
use crate::geom::{Color, Rect, rect};
use std::rc::Rc;

pub type Id = usize;
pub const NONE: Id = usize::MAX;

/// One piece of a text line: which span it belongs to and where it starts.
#[derive(Clone, Debug)]
pub struct Piece { pub line: Rc<Line>, pub ty: Type, pub color: Option<Color>, pub under: Option<Color>, pub x: f32 }
#[derive(Clone, Debug, Default)]
pub struct Set { pub lines: Vec<(Vec<Piece>, f32)>, pub width: f32, pub line_h: f32, pub cut: bool }

pub struct Node<M> {
    pub kind: Kind<M>, pub s: Style, pub on: On<M>, pub key: u64, pub named: bool, pub up: Id, pub first: Id, pub next: Id,
    pub r: Rect,
    /// The part of the window in which it can be seen.
    pub seen: Rect,
    /// Height of what is inside, for scrolling.
    pub inside: f32,
    pub set: Option<Rc<Set>>,
    pref: Option<f32>, least: Option<f32>, high: Option<(f32, f32)>,
}

/// The tree of a view, laid flat: a parent comes before its children.
pub struct Tree<M> { pub n: Vec<Node<M>> }

impl<M> Default for Tree<M> { fn default() -> Self { Self { n: vec![] } } }

/// Where scrolled boxes stand, by key.
pub type Scrolls = std::collections::HashMap<u64, f32>;

impl<M> Tree<M> {
    pub fn build(root: El<M>) -> Self { let mut t = Self { n: vec![] }; t.add(root, NONE, 0, 0); t }

    fn add(&mut self, e: El<M>, up: Id, base: u64, i: usize) -> Id {
        let id = self.n.len();
        let named = e.key.is_some();
        // a name counts everywhere, a place in the list only below its parent
        let key = e.key.unwrap_or_else(|| crate::el::key((base, i)));
        self.n.push(Node { kind: e.kind, s: e.s, on: e.on, key, named, up, first: NONE, next: NONE, r: Rect::default(), seen: Rect::default(), inside: 0.0, set: None, pref: None, least: None, high: None });
        let mut last = NONE;
        for (i, k) in e.kids.into_iter().enumerate() {
            let c = self.add(k, id, key, i);
            if last == NONE { self.n[id].first = c } else { self.n[last].next = c }
            last = c;
        }
        id
    }

    pub fn kids(&self, id: Id) -> impl Iterator<Item = Id> + '_ { let mut k = self.n[id].first; std::iter::from_fn(move || if k == NONE { None } else { let c = k; k = self.n[c].next; Some(c) }) }
    fn flow(&self, id: Id) -> Vec<Id> { self.kids(id).filter(|k| self.n[*k].s.abs.is_none()).collect() }
    pub fn find(&self, key: u64) -> Option<Id> { self.n.iter().position(|n| n.key == key) }

    pub fn layout(&mut self, r: Rect, fonts: &mut Fonts, scrolls: &mut Scrolls) { if !self.n.is_empty() { self.place(0, r, r, fonts, scrolls); } }

    fn bound(&self, id: Id, axis: usize, v: f32) -> f32 { let s = &self.n[id].s; v.min(s.max[axis]).max(s.min[axis]) }

    /// The width it likes to have, with its own margin left out.
    fn pref(&mut self, id: Id, f: &mut Fonts) -> f32 {
        if let Some(v) = self.n[id].pref { return v; }
        let s = &self.n[id].s;
        let v = if let Some(w) = s.w { w } else {
            let (pad, gap, dir) = (s.pad.wide(), s.gap, s.dir);
            let kids = self.flow(id);
            let inner = match &self.n[id].kind {
                Kind::Text(t) => widest(t, f),
                Kind::Icon { size, .. } => *size,
                Kind::Field(q) => f.line(&if q.text.is_empty() { crate::tongue::shown(&q.hint) } else { q.text.clone() }, q.ty).width + 2.0,
                _ => 0.0,
            };
            let wide: Vec<f32> = kids.iter().map(|k| self.pref(*k, f) + self.n[*k].s.margin.wide()).collect();
            let sum = if dir == Dir::Row { wide.iter().sum::<f32>() + gap * wide.len().saturating_sub(1) as f32 } else { wide.iter().copied().fold(0.0, f32::max) };
            inner.max(sum) + pad
        };
        let v = self.bound(id, 0, v);
        self.n[id].pref = Some(v);
        v
    }

    /// The least width it can live with.
    fn least(&mut self, id: Id, f: &mut Fonts) -> f32 {
        if let Some(v) = self.n[id].least { return v; }
        let s = &self.n[id].s;
        let v = if let Some(w) = s.w { if s.shrink > 0.0 { s.min[0] } else { w } } else if s.min[0] > 0.0 || s.clip { s.min[0] } else {
            let (pad, gap, dir, wrap) = (s.pad.wide(), s.gap, s.dir, s.wrap);
            let kids = self.flow(id);
            let inner = match &self.n[id].kind { Kind::Text(t) => if t.wrap { longest_word(t, f) } else if self.n[id].s.shrink > 0.0 { 12.0f32.min(widest(t, f)) } else { widest(t, f) }, Kind::Icon { size, .. } => *size, _ => 0.0 };
            let l: Vec<f32> = kids.iter().map(|k| (if self.n[*k].s.shrink > 0.0 || dir != Dir::Row { self.least(*k, f) } else { self.pref(*k, f) }) + self.n[*k].s.margin.wide()).collect();
            let sum = if dir == Dir::Row && !wrap { l.iter().sum::<f32>() + gap * l.len().saturating_sub(1) as f32 } else { l.iter().copied().fold(0.0, f32::max) };
            inner.max(sum) + pad
        };
        self.n[id].least = Some(v);
        v
    }

    /// Shares out the width of a row. Gives the widths, margins left out.
    fn widths(&mut self, kids: &[Id], room: f32, gap: f32, f: &mut Fonts) -> Vec<f32> {
        let mut w: Vec<f32> = kids.iter().map(|k| if self.n[*k].s.even { self.least(*k, f) } else { self.pref(*k, f) }).collect();
        let fixed = kids.iter().map(|k| self.n[*k].s.margin.wide()).sum::<f32>() + gap * kids.len().saturating_sub(1) as f32;
        // even ones are all equally wide, but for those that need more than their share
        let mut same: Vec<usize> = (0..kids.len()).filter(|i| self.n[kids[*i]].s.even).collect();
        if !same.is_empty() {
            let mut rest = room - fixed - (0..kids.len()).filter(|i| !same.contains(i)).map(|i| w[i]).sum::<f32>();
            if same.iter().all(|i| self.n[kids[*i]].s.whole) {
                let need: Vec<f32> = same.iter().map(|i| self.pref(kids[*i], f)).collect();
                if need.iter().sum::<f32>() <= rest { for (i, n) in same.iter().zip(need) { w[*i] = n; } }
            }
            while !same.is_empty() {
                let each = rest / same.len() as f32;
                let Some(at) = same.iter().position(|i| w[*i] > each + 0.01) else { for i in &same { w[*i] = each.min(self.n[kids[*i]].s.max[0]); } break };
                rest -= w[same.remove(at)];
            }
        }
        let mut left = room - fixed - w.iter().sum::<f32>();
        let mut open: Vec<usize> = (0..kids.len()).filter(|i| if left > 0.0 { self.n[kids[*i]].s.grow > 0.0 } else { self.n[kids[*i]].s.shrink > 0.0 }).collect();
        // whoever meets a limit is out, the others share the rest
        for _ in 0..8 {
            if left.abs() < 0.01 || open.is_empty() { break; }
            let part = |i: &usize| { let s = &self.n[kids[*i]].s; if left > 0.0 { s.grow } else { s.shrink * w[*i].max(1.0) } };
            let sum: f32 = open.iter().map(part).sum();
            let give: Vec<(usize, f32)> = open.iter().map(|i| (*i, left * part(i) / sum)).collect();
            let mut done = vec![];
            for (i, g) in give {
                let k = kids[i];
                let floor = if g < 0.0 { self.least(k, f).max(self.n[k].s.min[0]) } else { 0.0 };
                let new = (w[i] + g).min(self.n[k].s.max[0]).max(floor.min(w[i]));
                left -= new - w[i];
                if (new - w[i] - g).abs() > 0.01 { done.push(i); }
                w[i] = new;
            }
            if done.is_empty() { break; }
            open.retain(|i| !done.contains(i));
        }
        w
    }

    /// Breaks the children of a wrapping row into lines.
    fn rows(&mut self, kids: &[Id], room: f32, gap: f32, f: &mut Fonts) -> Vec<Vec<Id>> {
        let (mut out, mut x) = (vec![vec![]], 0.0);
        for k in kids {
            let w = self.pref(*k, f).min(room) + self.n[*k].s.margin.wide();
            if x > 0.0 && x + gap + w > room + 0.5 { out.push(vec![]); x = 0.0; }
            x += if x > 0.0 { gap + w } else { w };
            if let Some(l) = out.last_mut() { l.push(*k); }
        }
        out
    }

    fn lay_text(&mut self, id: Id, w: f32, f: &mut Fonts) -> Rc<Set> {
        if let Some(s) = &self.n[id].set && (s.width == w || (!s.cut && s.lines.len() == 1 && s.lines[0].1 <= w + 0.05)) { return s.clone(); }
        let s = Rc::new(if let Kind::Text(t) = &self.n[id].kind { set(t, w, f) } else { Set::default() });
        self.n[id].set = Some(s.clone());
        s
    }

    /// The height it needs at this width.
    fn high(&mut self, id: Id, w: f32, f: &mut Fonts) -> f32 {
        if let Some((a, h)) = self.n[id].high && a == w { return h; }
        let s = &self.n[id].s;
        let v = if let Some(h) = s.h { h } else {
            let (pad, gap, dir, wrap) = (s.pad, s.gap, s.dir, s.wrap);
            let room = (w - pad.wide()).max(0.0);
            let own = match &self.n[id].kind {
                Kind::Text(_) => { let s = self.lay_text(id, room, f); s.line_h * s.lines.len() as f32 }
                Kind::Icon { size, .. } => *size,
                Kind::Field(q) => (q.ty.size * 1.35).round(),
                _ => 0.0,
            };
            let kids = self.flow(id);
            let all = match dir {
                Dir::Row if wrap => {
                    let rows = self.rows(&kids, room, gap, f);
                    let n = rows.len();
                    rows.into_iter().map(|r| self.row_high(&r, room, gap, f)).sum::<f32>() + gap * n.saturating_sub(1) as f32
                }
                Dir::Row => self.row_high(&kids, room, gap, f),
                Dir::Col => kids.iter().map(|k| { let m = self.n[*k].s.margin; let w = self.across(*k, id, room - m.wide(), f); self.high(*k, w, f) + m.high() }).sum::<f32>() + gap * kids.len().saturating_sub(1) as f32,
                Dir::Stack => kids.iter().map(|k| { let m = self.n[*k].s.margin; self.high(*k, room - m.wide(), f) + m.high() }).fold(0.0, f32::max),
            };
            own.max(all) + pad.high()
        };
        let v = self.bound(id, 1, v);
        self.n[id].high = Some((w, v));
        v
    }
    fn row_high(&mut self, kids: &[Id], room: f32, gap: f32, f: &mut Fonts) -> f32 {
        let w = self.widths(kids, room, gap, f);
        kids.iter().zip(w).map(|(k, w)| self.high(*k, w, f) + self.n[*k].s.margin.high()).fold(0.0, f32::max)
    }
    /// The width of a child in a column.
    fn across(&mut self, k: Id, up: Id, room: f32, f: &mut Fonts) -> f32 {
        let put = self.n[k].s.own.unwrap_or(self.n[up].s.align);
        if put == Put::Fill && self.n[k].s.w.is_none() { self.bound(k, 0, room) } else { self.pref(k, f).min(room.max(self.n[k].s.min[0])) }
    }

    fn place(&mut self, id: Id, r: Rect, seen: Rect, f: &mut Fonts, sc: &mut Scrolls) {
        self.n[id].r = r;
        self.n[id].seen = seen;
        if matches!(self.n[id].kind, Kind::Text(_)) { let w = (r.w - self.n[id].s.pad.wide()).max(0.0); self.lay_text(id, w, f); }
        if self.n[id].first == NONE { return; }
        let s = &self.n[id].s;
        let (dir, gap, align, justify, wrap, scroll, clip) = (s.dir, s.gap, s.align, s.justify, s.wrap, s.scroll, s.clip);
        let mut q = r.inset(s.pad);
        let pad = s.pad;
        let inner = if clip { seen.meet(r) } else { seen };
        let kids = self.flow(id);
        if scroll {
            let need = self.high_inside(id, &kids, q.w, gap, dir, f) + pad.high();
            self.n[id].inside = need;
            let at = sc.entry(self.n[id].key).or_insert(0.0);
            *at = at.clamp(0.0, (need - r.h).max(0.0));
            q.y -= at.round();
            q.h = q.h.max(need - pad.high());
        }
        match dir {
            Dir::Stack => for k in kids { let m = self.n[k].s.margin; self.place(k, q.inset(m), inner, f, sc); },
            Dir::Row => {
                let rows = if wrap { self.rows(&kids, q.w, gap, f) } else { vec![kids] };
                let one = rows.len() == 1;
                let mut y = q.y;
                for r in rows {
                    let w = self.widths(&r, q.w, gap, f);
                    let high = if one { q.h } else { self.row_high(&r, q.w, gap, f) };
                    let sum = w.iter().sum::<f32>() + r.iter().map(|k| self.n[*k].s.margin.wide()).sum::<f32>() + gap * r.len().saturating_sub(1) as f32;
                    let (mut x, step) = share(justify, q.x, q.w - sum, r.len(), gap);
                    for (k, w) in r.iter().zip(w) {
                        let (m, own) = (self.n[*k].s.margin, self.n[*k].s.own.unwrap_or(align));
                        let room = high - m.high();
                        let h = if own == Put::Fill && self.n[*k].s.h.is_none() { self.bound(*k, 1, room) } else { self.high(*k, w, f) };
                        let dy = match own { Put::Center => (room - h) / 2.0, Put::End => room - h, _ => 0.0 };
                        self.place(*k, rect(x + m.left, y + m.top + dy, w, h), inner, f, sc);
                        x += m.wide() + w + step;
                    }
                    y += high + gap;
                }
            }
            Dir::Col => {
                let mut h: Vec<(f32, f32)> = kids.iter().map(|k| { let m = self.n[*k].s.margin; let w = self.across(*k, id, q.w - m.wide(), f); (w, self.high(*k, w, f)) }).collect();
                let fixed = kids.iter().map(|k| self.n[*k].s.margin.high()).sum::<f32>() + gap * kids.len().saturating_sub(1) as f32;
                let mut left = q.h - fixed - h.iter().map(|v| v.1).sum::<f32>();
                let part = |t: &Self, i: usize| if left > 0.0 { t.n[kids[i]].s.grow } else { t.n[kids[i]].s.shrink * h[i].1 };
                let parts: Vec<f32> = (0..kids.len()).map(|i| part(self, i)).collect();
                let sum: f32 = parts.iter().sum();
                if sum > 0.0 { for (i, p) in parts.iter().enumerate() { if *p > 0.0 { h[i].1 = self.bound(kids[i], 1, h[i].1 + left * p / sum).max(0.0); } } left = 0.0; }
                let (mut y, step) = share(justify, q.y, left, kids.len(), gap);
                for (k, (w, h)) in kids.iter().zip(h) {
                    let (m, own) = (self.n[*k].s.margin, self.n[*k].s.own.unwrap_or(align));
                    let room = q.w - m.wide();
                    let dx = match own { Put::Center => (room - w) / 2.0, Put::End => room - w, _ => 0.0 };
                    self.place(*k, rect(q.x + m.left + dx, y + m.top, w, h), inner, f, sc);
                    y += m.high() + h + step;
                }
            }
        }
        // things with a place of their own
        let off: Vec<Id> = self.kids(id).filter(|k| self.n[*k].s.abs.is_some()).collect();
        for k in off {
            // it hangs in the window, however small the thing it belongs to
            if let Some(a) = self.n[k].s.hang { let all = self.n[0].r; self.hang(k, a, all, f, sc); continue; }
            let [l, t, rt, b] = self.n[k].s.abs.unwrap_or_default();
            let w = match (self.n[k].s.w, l, rt) { (Some(w), _, _) => w, (None, Some(l), Some(x)) => r.w - l - x, _ => self.pref(k, f).min(r.w - l.or(rt).unwrap_or(0.0)) };
            let w = self.bound(k, 0, w);
            let h = match (self.n[k].s.h, t, b) { (Some(h), _, _) => h, (None, Some(t), Some(x)) => r.h - t - x, _ => { let h = self.high(k, w, f); if self.n[k].s.shrink > 0.0 { h.min(r.h - t.or(b).unwrap_or(0.0)) } else { h } } };
            let h = self.bound(k, 1, h);
            let x = match (l, rt) { (Some(l), _) => r.x + l, (None, Some(x)) => r.right() - x - w, _ => r.x + (r.w - w) / 2.0 };
            let y = match (t, b) { (Some(t), _) => r.y + t, (None, Some(x)) => r.bottom() - x - h, _ => r.y + (r.h - h) / 2.0 };
            self.place(k, rect(x, y, w, h), inner, f, sc);
        }
    }

    /// Puts a menu or a hint beside the thing it belongs to, on the other side if there is no room.
    fn hang(&mut self, k: Id, a: Hang, all: Rect, f: &mut Fonts, sc: &mut Scrolls) {
        let t = match a.to { To::Key(q) => match self.find(q) { Some(n) => self.n[n].r, None => return }, To::Box(r) => r };
        let edge = 8.0;
        let w = self.pref(k, f).min(all.w - 2.0 * edge);
        let w = self.bound(k, 0, w);
        let h = self.high(k, w, f).min(all.h - 2.0 * edge);
        let (below, above) = (t.bottom() + a.gap, t.y - a.gap - h);
        let (after, before) = (t.right() + a.gap, t.x - a.gap - w);
        let (x, y) = match a.side {
            Side::Below => (t.x, if below + h > all.h - edge && above >= edge { above } else { below }),
            Side::BelowEnd => (t.right() - w, if below + h > all.h - edge && above >= edge { above } else { below }),
            Side::BelowMid => (t.mid().x - w / 2.0, if below + h > all.h - edge && above >= edge { above } else { below }),
            Side::AboveMid => (t.mid().x - w / 2.0, if above < edge { below } else { above }),
            Side::After => (if after + w > all.w - edge && before >= edge { before } else { after }, t.y),
            Side::Before => (if before < edge { after } else { before }, t.y),
        };
        let r = rect(x.min(all.right() - edge - w).max(all.x + edge), y.min(all.bottom() - edge - h).max(all.y + edge), w, h);
        self.place(k, r, all, f, sc);
    }

    fn high_inside(&mut self, id: Id, kids: &[Id], room: f32, gap: f32, dir: Dir, f: &mut Fonts) -> f32 {
        match dir {
            Dir::Col => kids.iter().map(|k| { let m = self.n[*k].s.margin; let w = self.across(*k, id, room - m.wide(), f); self.high(*k, w, f) + m.high() }).sum::<f32>() + gap * kids.len().saturating_sub(1) as f32,
            _ => self.row_high(kids, room, gap, f),
        }
    }
}

/// How large a thing gets when it may be `wide` at most.
pub fn measure<M>(e: El<M>, wide: f32, f: &mut Fonts) -> (f32, f32) {
    let mut t = Tree::build(e);
    let w = t.pref(0, f).min(wide);
    let w = t.bound(0, 0, w);
    (w, t.high(0, w, f))
}

fn share(p: Put, at: f32, left: f32, n: usize, gap: f32) -> (f32, f32) {
    let left = left.max(0.0);
    match p { Put::Center => (at + left / 2.0, gap), Put::End => (at + left, gap), Put::Between if n > 1 => (at, gap + left / (n - 1) as f32), _ => (at, gap) }
}

fn widest(t: &Text, f: &mut Fonts) -> f32 {
    let (mut most, mut now) = (0.0f32, 0.0);
    for s in &t.spans { for (i, l) in s.text.split('\n').enumerate() { if i > 0 { most = most.max(now); now = 0.0; } now += f.line(l, s.ty).width; } }
    most.max(now).ceil()
}
fn longest_word(t: &Text, f: &mut Fonts) -> f32 { t.spans.iter().flat_map(|s| s.text.split_whitespace().map(move |w| (w, s.ty))).map(|(w, ty)| f.line(w, ty).width).fold(0.0, f32::max).ceil() }

/// Puts the pieces of a text into lines no wider than `w`.
fn set(t: &Text, w: f32, f: &mut Fonts) -> Set {
    let line_h = (t.spans.iter().map(|s| s.ty.size).fold(0.0, f32::max) * t.high).round();
    let mut out = Set { lines: vec![], width: w, line_h, cut: false };
    let (mut cur, mut x): (Vec<Piece>, f32) = (vec![], 0.0);
    for s in &t.spans {
        for (i, par) in s.text.split('\n').enumerate() {
            if i > 0 { out.lines.push((std::mem::take(&mut cur), x)); x = 0.0; }
            let mut rest = par;
            while !rest.is_empty() {
                let whole = f.line(rest, s.ty);
                let room = w - x;
                if !t.wrap || whole.width <= room + 0.6 { cur.push(Piece { line: whole.clone(), ty: s.ty, color: s.color, under: s.under, x }); x += whole.width; break; }
                // the last gap before which everything fits
                let mut cut = 0;
                for (i, c) in rest.char_indices() { if c == ' ' || c == '-' || c == '/' { let end = if c == ' ' { i } else { i + c.len_utf8() }; if whole.caret(end) <= room + 0.6 { cut = end } else { break; } } }
                if cut == 0 && x > 0.0 { out.lines.push((std::mem::take(&mut cur), x)); x = 0.0; rest = rest.trim_start(); continue; }
                if cut == 0 { cut = rest.char_indices().map(|c| c.0).take_while(|i| *i == 0 || whole.caret(*i) <= room).last().unwrap_or(0).max(rest.chars().next().map_or(1, char::len_utf8)); }
                let l = f.line(&rest[..cut], s.ty);
                x += l.width;
                cur.push(Piece { line: l.clone(), ty: s.ty, color: s.color, under: s.under, x: x - l.width });
                out.lines.push((std::mem::take(&mut cur), x));
                x = 0.0;
                rest = rest[cut..].trim_start();
            }
        }
    }
    out.lines.push((cur, x));
    if !t.wrap { for (l, width) in &mut out.lines { if *width > w + 0.6 { shorten(l, w, t, f); *width = l.last().map_or(0.0, |p| p.x + p.line.width); out.cut = true; } } }
    out
}

/// Ends a line that is too long with dots.
fn shorten(l: &mut Vec<Piece>, w: f32, t: &Text, f: &mut Fonts) {
    let mut n = 0;
    for s in &t.spans {
        let Some(p) = l.get(n) else { break };
        if p.x + p.line.width <= w - 9.0 { n += 1; continue; }
        let dots = f.line("…", s.ty).width;
        let end = s.text.char_indices().map(|c| c.0).take_while(|i| p.x + p.line.caret(*i) + dots <= w).last().unwrap_or(0);
        l[n].line = f.line(&format!("{}…", s.text[..end].trim_end()), s.ty);
        l.truncate(n + 1);
        break;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::el::{col, row, space, stack, text};

    fn lay(e: El<()>, w: f32, h: f32) -> Tree<()> {
        let mut f = Fonts::new(&[], &["Lato", "Noto Sans", "Segoe UI", "DejaVu Sans"], &[]);
        let mut t = Tree::build(e);
        t.layout(rect(0.0, 0.0, w, h), &mut f, &mut Scrolls::new());
        t
    }
    const T: Type = Type::new(15.0);

    #[test]
    fn a_row_shares_the_room() {
        let t = lay(row().gap(10.0).kid(row().w(50.0)).kid(row().grow(1.0)).kid(row().w(40.0)), 200.0, 30.0);
        assert_eq!(t.n[2].r, rect(60.0, 15.0, 90.0, 0.0));
        assert_eq!(t.n[3].r.x, 160.0);
        let t = lay(row().kid(row().even()).kid(row().even()).kid(row().even()), 300.0, 30.0);
        assert!(t.n[1..].iter().all(|n| (n.r.w - 100.0).abs() < 0.01));
    }

    #[test]
    fn text_is_cut_when_there_is_no_room() {
        let t = lay(row().kid(text("A very long name of a step", T).shrink(1.0)).kid(row().size(60.0, 20.0)), 140.0, 30.0);
        assert!(t.n[1].r.w <= 80.1 && t.n[2].r.right() <= 140.1, "{:?} {:?}", t.n[1].r, t.n[2].r);
        assert!(t.n[1].set.as_ref().unwrap().cut);
    }

    #[test]
    fn text_breaks_into_lines_and_the_box_grows() {
        let t = lay(col().kid(text("The corner needs room for the round, so the size stops at nine.", T).wrap()).kid(row().h(10.0)), 160.0, 400.0);
        let s = t.n[1].set.clone().unwrap();
        assert!(s.lines.len() >= 3 && s.lines.iter().all(|l| l.1 <= 161.0), "{}", s.lines.len());
        assert_eq!(t.n[2].r.y, s.line_h * s.lines.len() as f32);
    }

    #[test]
    fn a_column_fills_and_scrolls() {
        let t = lay(col().kid(row().h(40.0)).kid(col().grow(1.0).scroll().kids((0..20).map(|_| row().h(30.0)))).kid(row().h(20.0)), 100.0, 200.0);
        assert_eq!(t.n[2].r, rect(0.0, 40.0, 100.0, 140.0));
        assert_eq!(t.n[2].inside, 600.0);
        assert_eq!(t.n.last().unwrap().r.y, 180.0);
    }

    #[test]
    fn layers_and_fixed_places() {
        let t = lay(stack().kid(row()).kid(row().size(30.0, 20.0).abs(None, Some(5.0), Some(10.0), None)).kid(col().w(40.0).abs(None, None, None, Some(8.0)).kid(row().h(12.0))), 200.0, 100.0);
        assert_eq!(t.n[1].r, rect(0.0, 0.0, 200.0, 100.0));
        assert_eq!(t.n[2].r, rect(160.0, 5.0, 30.0, 20.0));
        assert_eq!(t.n[3].r, rect(80.0, 80.0, 40.0, 12.0));
    }

    #[test]
    fn a_row_wraps_when_told() {
        let t = lay(col().kid(row().wrap().gap(5.0).kids((0..5).map(|_| row().size(60.0, 20.0)))).kid(space()), 200.0, 300.0);
        assert_eq!(t.n[1].r.h, 45.0);
        assert_eq!(t.n[5].r.y, 25.0);
    }
}
