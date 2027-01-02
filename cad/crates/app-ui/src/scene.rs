//! What is to be drawn, as one flat list from back to front, and the brush that fills it.
//!
//! Everything is a [`Quad`]: boxes, letters, icons, shadows, lines, arrow heads and the 3D stage. The graphics card
//! draws the whole window with one call, in the order of the list.
use crate::font::{Fonts, Line, Type};
use crate::geom::{Color, Pt, Rect, pt, rect};
use crate::raster::Mask;
use crate::vector::{Icon, Ink};
use std::collections::HashMap;

/// What the shader makes of a quad. The numbers are written into it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum Shape { Box = 0, Mask = 1, Shadow = 2, Line = 3, Stage = 4, Triangle = 5, Picture = 6, Slab = 7, Photo = 8 }

/// 28 numbers, all in screen pixels: 0-3 box, 4-7 clip, 8-11 colour, 12-15 colour of the rim,
/// 16 shape, 17 corner radius, 18 rim or line width, 19 blur, 20-25 points or place in the atlas,
/// 26 corner radius of the clip, 27 bits of the round corners.
pub type Quad = [f32; 28];

#[derive(Clone, Copy, Debug, PartialEq)]
struct Clip { r: Rect, radius: f32 }

/// Where a mask lies in the atlas, and how far its corner is from its origin.
#[derive(Clone, Copy, Debug)]
struct Spot { x: u16, y: u16, w: u16, h: u16, left: i32, top: i32 }

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Key { Letter(u16, u16, u32, u16, u8), Icon(usize, u8, u16, u8) }

/// How large the coloured pictures are, all of them.
pub const PIC: (usize, usize) = (960, 645);

/// So many pictures stay with the graphics card, each takes 3 MB there. More only if more of them are on the screen at once.
pub const ROOM: usize = 24;

/// A picture of the size [`PIC`] and its smaller ones, ready for the graphics card. It takes a moment, so it is made beside the window.
pub struct Pic(pub Vec<Vec<u8>>);
impl Pic {
    /// `px` has 4 bytes for each pixel.
    pub fn new(px: Vec<u8>) -> Option<Self> {
        let (mut w, mut h) = PIC;
        if px.len() != w * h * 4 { return None; }
        let mut all = vec![px];
        while all.len() < MIPS {
            let (a, b) = (w / 2, h / 2);
            let mut next = vec![0u8; a * b * 4];
            let px = &all[all.len() - 1];
            for (y, to) in next.chunks_exact_mut(a * 4).enumerate() {
                let (up, low) = (&px[2 * y * w * 4..][..a * 8], &px[(2 * y + 1) * w * 4..][..a * 8]);
                for ((to, u), l) in to.chunks_exact_mut(4).zip(up.chunks_exact(8)).zip(low.chunks_exact(8)) { for c in 0..4 { to[c] = ((u[c] as u32 + u[c + 4] as u32 + l[c] as u32 + l[c + 4] as u32 + 2) / 4) as u8; } }
            }
            all.push(next);
            (w, h) = (a, b);
        }
        Some(Self(all))
    }
}
/// How many sizes of a picture there are, each half of the one before.
pub const MIPS: usize = 4;

struct Lies { at: u32, /** The frame that showed it last. */ seen: u64, /** It stays, whether it is shown or not. */ stays: bool }

/// Coloured pictures by name, for a page that shows what is inside of files.
#[derive(Default)]
pub struct Pics {
    spots: HashMap<u64, Lies>, /** Not yet with the graphics card. */ pub fresh: Vec<(u32, Pic)>,
    frame: u64, /** Those that the last frame wanted to show and that are not there. */ missed: Vec<u64>,
    photo: Option<Photo>, /** The photo is not yet with the graphics card. */ pub new_photo: bool,
}
/// One picture of any size, for the stage. The colours are multiplied with alpha.
#[derive(Clone)]
pub struct Photo { pub w: u32, pub h: u32, pub px: std::sync::Arc<Vec<u8>> }
impl Pics {
    /// A picture that stays. One with the same name is replaced.
    pub fn put(&mut self, name: u64, p: Pic) { self.take(name, p, true); }
    /// A picture that may go again when others are shown. It is [`missed`](Self::missed) then.
    pub fn lend(&mut self, name: u64, p: Pic) { self.take(name, p, false); }
    fn take(&mut self, name: u64, p: Pic, stays: bool) {
        let at = match self.spots.get(&name) {
            Some(l) => l.at,
            None => {
                let lent = self.spots.values().filter(|l| !l.stays).count();
                let old = self.spots.iter().filter(|(_, l)| !l.stays && l.seen < self.frame).min_by_key(|(_, l)| l.seen).map(|(k, _)| *k);
                match old.filter(|_| !stays && lent >= ROOM).and_then(|k| self.spots.remove(&k)) { Some(l) => l.at, None => self.spots.len() as u32 }
            }
        };
        self.spots.insert(name, Lies { at, seen: self.frame, stays });
        self.fresh.retain(|f| f.0 != at);
        self.fresh.push((at, p));
    }
    pub(crate) fn begin(&mut self) { self.frame += 1; self.missed.clear(); }
    /// Where a picture lies that is shown now.
    fn show(&mut self, name: u64) -> Option<u32> {
        let frame = self.frame;
        if let Some(l) = self.spots.get_mut(&name) { l.seen = frame; return Some(l.at); }
        if !self.missed.contains(&name) { self.missed.push(name); }
        None
    }
    /// What the last frame wanted to show and could not, in the order of the page.
    pub fn missed(&self) -> &[u64] { &self.missed }
    pub fn set_photo(&mut self, p: Option<Photo>) { self.photo = p.filter(|p| p.w > 0 && p.h > 0 && p.px.len() == p.w as usize * p.h as usize * 4); self.new_photo = self.photo.is_some(); }
    pub fn photo(&self) -> Option<&Photo> { self.photo.as_ref() }
    pub fn has(&self, name: u64) -> bool { self.spots.contains_key(&name) }
    pub fn count(&self) -> u32 { self.spots.len() as u32 }
}

/// All masks in one picture. When it is full it starts again from empty.
pub struct Atlas { pub pics: Pics, pub px: Vec<u8>, pub size: usize, /** Rows that changed since the last look. */ pub changed: Option<(usize, usize)>, spots: HashMap<Key, Option<Spot>>, pen: (usize, usize, usize), full: bool }

impl Default for Atlas {
    fn default() -> Self { Self { pics: Pics::default(), px: vec![0; 2048 * 2048], size: 2048, changed: None, spots: HashMap::new(), pen: (1, 1, 0), full: false } }
}

impl Atlas {
    fn put(&mut self, m: &Mask) -> Option<(u16, u16)> {
        let (mut x, mut y, mut row) = self.pen;
        if x + m.w + 1 > self.size { (x, y, row) = (1, y + row + 1, 0); }
        if y + m.h + 1 > self.size || m.w + 2 > self.size { self.full = true; return None; }
        for (i, r) in m.px.chunks_exact(m.w.max(1)).enumerate() { let a = (y + i) * self.size + x; self.px[a..a + m.w].copy_from_slice(r); }
        self.pen = (x + m.w + 1, y, row.max(m.h));
        let (a, b) = self.changed.unwrap_or((y, y));
        self.changed = Some((a.min(y), b.max(y + m.h)));
        Some((x as u16, y as u16))
    }
    /// Nothing of it is on the graphics card any more.
    pub fn again(&mut self) { self.changed = Some((0, self.size)); let photo = self.pics.photo.take(); self.pics = Pics::default(); self.pics.set_photo(photo); }
    /// Empties it if something found no room. The picture then has to be made again.
    pub fn renew(&mut self) -> bool {
        if !std::mem::take(&mut self.full) { return false; }
        self.px.fill(0);
        self.spots.clear();
        self.pen = (1, 1, 0);
        self.changed = Some((0, self.size));
        true
    }
}

/// The icons of a program by name.
#[derive(Default)]
pub struct Icons { list: Vec<Icon>, names: HashMap<String, usize> }

impl Icons {
    /// One icon in each line: its name, a space, its path. Empty lines and lines with `#` are skipped.
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut out = Self::default();
        for l in text.lines().filter(|l| !l.trim().is_empty() && !l.starts_with('#')) {
            let (name, spec) = l.split_once(' ').ok_or_else(|| format!("no path: {l}"))?;
            out.names.insert(name.into(), out.list.len());
            out.list.push(Icon::parse(spec).map_err(|e| format!("{name}: {e}"))?);
        }
        Ok(out)
    }
    pub fn has(&self, name: &str) -> bool { self.names.contains_key(name) }
    pub fn names(&self) -> impl Iterator<Item = &str> { self.names.keys().map(|s| s.as_str()) }
}

/// The stone in the logo of Falkonda. Nothing else has this colour.
const STONE: Color = crate::geom::rgb(0xf24a1d);

/// The colours an icon is drawn with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Inks { pub ink: Color, pub new: Color, pub gone: Color }

impl Inks { pub fn one(c: Color) -> Self { Self { ink: c, new: c, gone: c } } }

/// Everything needed to turn text and icons into quads. Lives as long as the window.
pub struct Studio { pub fonts: Fonts, pub icons: Icons, pub atlas: Atlas }

impl Studio {
    pub fn new(fonts: Fonts, icons: Icons) -> Self { Self { fonts, icons, atlas: Atlas::default() } }
}

/// The end of a line where nothing goes on: more than any angle.
const OPEN: f32 = 9.0;

/// Draws into a list. Lengths are logical pixels; the list holds screen pixels.
pub struct Brush<'a> { pub out: &'a mut Vec<Quad>, pub studio: &'a mut Studio, scale: f32, clip: Vec<Clip>, alpha: f32 }

impl<'a> Brush<'a> {
    pub fn new(out: &'a mut Vec<Quad>, studio: &'a mut Studio, scale: f32) -> Self {
        Self { out, studio, scale, clip: vec![Clip { r: Rect::ALL, radius: 0.0 }], alpha: 1.0 }
    }

    pub fn scale(&self) -> f32 { self.scale }
    fn here(&self) -> Clip { *self.clip.last().unwrap_or(&Clip { r: Rect::ALL, radius: 0.0 }) }
    /// The visible part, in logical pixels.
    pub fn seen(&self) -> Rect { let c = self.here().r; let k = 1.0 / self.scale; rect(c.x * k, c.y * k, c.w * k, c.h * k) }
    /// On whole screen pixels, so that edges are sharp.
    pub fn snap(&self, r: Rect) -> Rect {
        let k = self.scale;
        let (x, y) = ((r.x * k).round(), (r.y * k).round());
        rect(x, y, (r.right() * k).round() - x, (r.bottom() * k).round() - y)
    }

    /// Draws only inside `r` until [`Brush::back`].
    pub fn cut(&mut self, r: Rect, radius: f32) {
        let (now, new) = (self.here(), self.snap(r));
        let radius = radius * self.scale;
        // a round clip inside another one wins if it lies fully inside
        let c = if radius > 0.0 || now.radius <= 0.0 { Clip { r: now.r.meet(new), radius } } else { Clip { r: now.r.meet(new), radius: if new.grow(-0.5).meet(now.r.grow(-now.radius)) == new.grow(-0.5) { 0.0 } else { now.radius } } };
        self.clip.push(c);
    }
    pub fn back(&mut self) { if self.clip.len() > 1 { self.clip.pop(); } }
    /// Everything that follows is this much fainter. Gives the old value to be put back.
    pub fn fade(&mut self, k: f32) -> f32 { let old = self.alpha; self.alpha *= k; old }
    pub fn set_fade(&mut self, v: f32) { self.alpha = v; }

    fn add(&mut self, shape: Shape, r: Rect, c: Color, rim: Color, a: [f32; 3], p: [f32; 6], corners: u32) {
        let clip = self.here();
        // what cannot be seen is not sent
        let reach = if shape == Shape::Shadow { a[2] * 3.0 } else { 2.0 };
        if r.grow(reach).meet(clip.r).is_empty() || self.alpha < 0.002 { return; }
        let (c, m) = (c.fade(self.alpha).0, rim.fade(self.alpha).0);
        self.out.push([r.x, r.y, r.w, r.h, clip.r.x, clip.r.y, clip.r.w, clip.r.h, c[0], c[1], c[2], c[3], m[0], m[1], m[2], m[3], shape as u32 as f32, a[0], a[1], a[2], p[0], p[1], p[2], p[3], p[4], p[5], clip.radius, corners as f32]);
    }

    pub fn fill(&mut self, r: Rect, radius: f32, c: Color) { self.panel(r, radius, c, 0.0, Color::NONE); }
    /// A box with a rim inside its edge. The rim is given in screen pixels when below 1, so a hair line stays one.
    pub fn panel(&mut self, r: Rect, radius: f32, c: Color, rim: f32, rc: Color) {
        if !c.seen() && !(rim > 0.0 && rc.seen()) { return; }
        let r = self.snap(r);
        if r.is_empty() { return; }
        let k = self.scale;
        self.add(Shape::Box, r, c, rc, [(radius * k).min(r.w.min(r.h) / 2.0), if rim > 0.0 { (rim * k).max(1.0).round() } else { 0.0 }, 0.0], [0.0; 6], 15);
    }
    /// A line around the outside of a box.
    pub fn ring(&mut self, r: Rect, radius: f32, width: f32, c: Color) {
        let k = self.scale;
        let w = (width * k).max(1.0);
        let r = self.snap(r).grow(w);
        self.add(Shape::Box, r, Color::NONE, c, [radius * k + w, w, 0.0], [0.0; 6], 15);
    }
    /// Only some corners are round: bit 0 top left, 1 top right, 2 bottom right, 3 bottom left.
    pub fn part(&mut self, r: Rect, radius: f32, corners: u32, c: Color) {
        let r = self.snap(r);
        if !r.is_empty() && c.seen() { self.add(Shape::Box, r, c, Color::NONE, [(radius * self.scale).min(r.w.min(r.h) / 2.0), 0.0, 0.0], [0.0; 6], corners); }
    }
    /// The shadow a box throws: moved by `d`, spread by `blur` as in CSS.
    pub fn shadow(&mut self, r: Rect, radius: f32, d: Pt, blur: f32, c: Color) {
        let k = self.scale;
        let r = self.snap(r).shift(d * k);
        self.add(Shape::Shadow, r, c, Color::NONE, [radius * k, 0.0, (blur * k / 2.0).max(0.4)], [0.0; 6], 15);
    }
    pub fn line(&mut self, a: Pt, b: Pt, width: f32, c: Color) { self.piece(a, b, width, c, OPEN, OPEN); }
    /// A piece of a longer line. At both ends it stops where the next one begins, given as the angle the line has there.
    fn piece(&mut self, a: Pt, b: Pt, width: f32, c: Color, from: f32, till: f32) {
        let (a, b, w) = (a * self.scale, b * self.scale, width * self.scale);
        if !(a.x + a.y + b.x + b.y).is_finite() { return; }
        self.add(Shape::Line, Rect::around([a, b]).grow(w / 2.0 + 1.0), c, Color::NONE, [0.0, w, 0.0], [a.x, a.y, b.x, b.y, from, till], 0);
    }
    /// A line through many points. A see-through one is equally strong everywhere, also where its pieces meet.
    pub fn lines(&mut self, p: &[Pt], width: f32, c: Color) {
        let n = p.len();
        if n < 2 { return; }
        let bend = |a: Pt, m: Pt, b: Pt| { let (d, e) = (m - a, b - m); if d.len() < 1e-4 || e.len() < 1e-4 { return OPEN; } let s = d.unit() + e.unit(); if s.len() < 0.05 { OPEN } else { s.y.atan2(s.x) } };
        let round = n > 3 && (p[0] - p[n - 1]).len() < 0.01;
        let first = if round { bend(p[n - 2], p[0], p[1]) } else { OPEN };
        let mut from = first;
        for i in 0..n - 1 {
            let till = if i + 2 < n { bend(p[i], p[i + 1], p[i + 2]) } else { first };
            self.piece(p[i], p[i + 1], width, c, from, till);
            from = till;
        }
    }
    pub fn dashes(&mut self, p: &[Pt], width: f32, dash: [f32; 2], c: Color) {
        if p.len() < 2 { return; }
        let l: Vec<[f32; 2]> = p.iter().map(|p| [p.x, p.y]).collect();
        for d in crate::vector::dashed(&l, dash) { let d: Vec<Pt> = d.iter().map(|p| pt(p[0], p[1])).collect(); self.lines(&d, width, c); }
    }
    pub fn triangle(&mut self, a: Pt, b: Pt, d: Pt, c: Color) {
        let k = self.scale;
        let (a, b, d) = (a * k, b * k, d * k);
        // one without an inside has no outside either: the card would fill the whole box around it
        if ((b.x - a.x) * (d.y - a.y) - (b.y - a.y) * (d.x - a.x)).abs() < 1e-3 { return; }
        self.add(Shape::Triangle, Rect::around([a, b, d]).grow(1.0), c, Color::NONE, [0.0; 3], [a.x, a.y, b.x, b.y, d.x, d.y], 0);
    }
    /// A box that lies askew: a corner and its two neighbours.
    pub fn slab(&mut self, a: Pt, b: Pt, d: Pt, c: Color) {
        let k = self.scale;
        let (a, b, d) = (a * k, b * k, d * k);
        self.add(Shape::Slab, Rect::around([a, b, d, b + d - a]).grow(1.0), c, Color::NONE, [0.0; 3], [a.x, a.y, b.x, b.y, d.x, d.y], 0);
    }
    pub fn disc(&mut self, m: Pt, r: f32, c: Color, rim: f32, rc: Color) {
        let k = self.scale;
        let q = rect((m.x - r) * k, (m.y - r) * k, 2.0 * r * k, 2.0 * r * k);
        self.add(Shape::Box, q, c, rc, [r * k, rim * k, 0.0], [0.0; 6], 15);
    }
    /// The 3D picture, or picture number `n` of the program, in a box with round corners.
    /// A coloured picture that fills `r`, cut to its shape. `zoom` above 1 shows less of it, larger. False if it is not there yet.
    pub fn picture(&mut self, r: Rect, radius: f32, corners: u32, name: u64, zoom: f32) -> bool {
        let r = self.snap(r);
        // what is not in sight is not wanted
        if r.meet(self.here().r).is_empty() { return true; }
        let Some(i) = self.studio.atlas.pics.show(name) else { return false };
        let radius = radius * self.scale;
        self.add(Shape::Picture, r, Color([1.0; 4]), Color::NONE, [radius, 0.0, 0.0], [i as f32, zoom.max(0.01), 0.0, 0.0, 0.0, 0.0], corners);
        true
    }
    /// A piece of a coloured picture: `cell` is where it lies there, in pixels. Its colours are multiplied with alpha.
    pub fn cell(&mut self, r: Rect, radius: f32, name: u64, cell: Rect) {
        let Some(i) = self.studio.atlas.pics.show(name) else { return };
        let r = self.snap(r);
        self.add(Shape::Picture, r, Color([1.0; 4]), Color::NONE, [radius * self.scale, 0.0, 0.0], [i as f32, 1.0, cell.x, cell.y, cell.w, cell.h], 15);
    }
    /// The photo, as large as `r`.
    pub fn photo(&mut self, r: Rect, radius: f32) { let r = self.snap(r); self.add(Shape::Photo, r, Color([1.0; 4]), Color::NONE, [radius * self.scale, 0.0, 0.0], [0.0; 6], 15); }
    pub fn stage(&mut self, r: Rect, radius: f32) { let r = self.snap(r); self.add(Shape::Stage, r, Color([1.0; 4]), Color::NONE, [radius * self.scale, 0.0, 0.0], [0.0; 6], 15); }

    /// Text with its base line at `at`. It moves in quarters of a pixel sideways and stands on whole pixels.
    pub fn text(&mut self, at: Pt, l: &Line, t: Type, c: Color) {
        let k = self.scale;
        let px = t.size * k;
        let (x0, y) = (at.x * k, (at.y * k).round());
        let seen = self.here().r;
        for g in &l.glyphs {
            let x = x0 + g.x * k;
            if x > seen.right() || x < seen.x - px * 3.0 { continue; }
            let four = (x * 4.0).round();
            let (whole, sub) = ((four / 4.0).floor(), (four as i64).rem_euclid(4) as u8);
            let key = Key::Letter(g.font, g.id, px.to_bits(), t.weight, sub);
            let spot = match self.studio.atlas.spots.get(&key) {
                Some(s) => *s,
                None => {
                    let s = self.studio.fonts.picture(g.font, g.id, px, t.weight, sub as f32 / 4.0).filter(|p| !p.0.px.is_empty()).and_then(|(m, left, top)| self.studio.atlas.put(&m).map(|(x, y)| Spot { x, y, w: m.w as u16, h: m.h as u16, left, top }));
                    self.studio.atlas.spots.insert(key, s);
                    s
                }
            };
            if let Some(s) = spot { self.mask(s, whole + s.left as f32, y + (g.y * k).round() + s.top as f32, c); }
        }
    }

    /// An icon in a square with its corner at `at`.
    pub fn icon(&mut self, name: &str, at: Pt, size: f32, width: f32, c: Inks) {
        let k = self.scale;
        let Some(&n) = self.studio.icons.names.get(name) else { debug_assert!(false, "no icon {name}"); return };
        let px = (size * k).round().max(1.0);
        let (x, y) = ((at.x * k).round(), (at.y * k).round());
        for i in 0..self.studio.icons.list[n].layers.len() {
            let key = Key::Icon(n, i as u8, px as u16, (width * 16.0) as u8);
            let spot = match self.studio.atlas.spots.get(&key) {
                Some(s) => *s,
                None => {
                    let m = self.studio.icons.list[n].layers[i].mask(px as usize, width * px / 24.0);
                    let s = self.studio.atlas.put(&m).map(|(x, y)| Spot { x, y, w: m.w as u16, h: m.h as u16, left: 0, top: 0 });
                    self.studio.atlas.spots.insert(key, s);
                    s
                }
            };
            let col = match self.studio.icons.list[n].layers[i].ink { Ink::Ink => c.ink, Ink::New => c.new, Ink::Gone => c.gone, Ink::Faint => c.ink.fade(0.62), Ink::Stone => STONE.fade(c.ink.0[3]) };
            if let Some(s) = spot { self.mask(s, x, y, col); }
        }
    }

    fn mask(&mut self, s: Spot, x: f32, y: f32, c: Color) {
        let (w, h) = (s.w as f32, s.h as f32);
        self.add(Shape::Mask, rect(x, y, w, h), c, Color::NONE, [0.0; 3], [s.x as f32, s.y as f32, w, h, 0.0, 0.0], 0);
    }
}
