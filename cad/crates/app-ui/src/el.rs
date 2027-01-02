//! Elements: what a view is made of. A view builds a tree of them from the state each time something changed.
use crate::font::Type;
use crate::geom::{Color, Edges, Pt, Rect};
use crate::scene::{Brush, Inks};
pub use ecad_access::{Is, Loud, Number};
use crate::tongue::shown;
use ecad_say::{Said, Say};
use std::hash::{Hash, Hasher};
use std::rc::Rc;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Dir { #[default] Row, Col, /** One above the other, all filling the box. */ Stack }

/// Where things go across the direction, or along it when there is room left.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Put { #[default] Start, Center, End, /** As large as the box. */ Fill, /** The room between them is equal. */ Between }

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Cursor { #[default] Same, Arrow, Hand, Text, Slide, SlideUp, Grab, Grabbing, Move, Cross, No }

/// What a menu or a hint belongs to, and on which side of it it opens.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum To { Key(u64), Box(Rect) }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side { Below, BelowEnd, BelowMid, AboveMid, After, Before }
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hang { pub to: To, pub side: Side, pub gap: f32 }

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shadow { pub d: Pt, pub blur: f32, pub color: Color }

/// The look of a box in one state.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Paint { pub fill: Option<Color>, pub ring: Option<(f32, Color)>, pub ink: Option<Color> }

#[derive(Clone, Debug)]
pub struct Style {
    pub dir: Dir,
    pub w: Option<f32>,
    pub h: Option<f32>,
    pub min: [f32; 2],
    pub max: [f32; 2],
    pub pad: Edges,
    pub margin: Edges,
    pub gap: f32,
    /// Across the direction; `own` is what this element wants for itself.
    pub align: Put,
    pub own: Option<Put>,
    pub justify: Put,
    /// Share of the room that is left, and of what is missing.
    pub grow: f32,
    pub shrink: f32,
    /// Starts from nothing instead of its natural width when room is shared out.
    pub even: bool,
    /// Even, but with its whole words while there is room.
    pub whole: bool,
    pub wrap: bool,
    pub radius: f32,
    pub paint: Paint,
    pub hover: Paint,
    pub press: Paint,
    pub rim: Option<(f32, Color)>,
    pub line_top: Option<Color>,
    pub shadows: Vec<Shadow>,
    pub alpha: f32,
    pub clip: bool,
    pub scroll: bool,
    /// Taken out of the flow: distance from the left, top, right, bottom edge of the parent.
    pub abs: Option<[Option<f32>; 4]>,
    pub hang: Option<Hang>,
    pub cursor: Cursor,
}

impl Default for Style {
    fn default() -> Self {
        Self { dir: Dir::Row, w: None, h: None, min: [0.0; 2], max: [f32::MAX; 2], pad: Edges::default(), margin: Edges::default(), gap: 0.0, align: Put::Start, own: None, justify: Put::Start, grow: 0.0, shrink: 0.0, even: false, whole: false, wrap: false, radius: 0.0, paint: Paint::default(), hover: Paint::default(), press: Paint::default(), rim: None, line_top: None, shadows: vec![], alpha: 1.0, clip: false, scroll: false, abs: None, hang: None, cursor: Cursor::Same }
    }
}

/// A piece of text in one look. Without a colour it takes the one of the box around it.
#[derive(Clone, Debug)]
pub struct Span { pub text: String, /** The same in English, by which tests and scripts find it. */ pub english: String, /** Nobody said what it is, so it stays English. */ pub plain: bool, pub ty: Type, pub color: Option<Color>, pub under: Option<Color> }

#[derive(Clone, Debug)]
pub struct Text { pub spans: Vec<Span>, /** Breaks into lines; otherwise it is cut with dots when there is no room. */ pub wrap: bool, pub high: f32, pub put: Put, pub strike: bool }

/// A field one can type into.
#[derive(Clone)]
pub struct Field<M> { pub text: String, pub hint: Said, pub ty: Type, pub color: Color, pub hint_color: Color, pub mark: Color, pub put: Put, pub change: Option<Rc<dyn Fn(String) -> M>>, pub enter: Option<Rc<dyn Fn(String) -> M>>, pub leave: Option<Rc<dyn Fn(String) -> M>>, pub cancel: Option<M> }

/// What a drawing of the program gets to know: its box and the pointer.
#[derive(Clone, Copy, Debug)]
pub struct Now { pub r: Rect, pub hover: bool, pub press: bool, pub focus: bool, pub at: Pt }
pub type Draw = Rc<dyn Fn(&mut Brush<'_>, Now)>;

pub enum Kind<M> { Box, Text(Text), Icon { name: &'static str, size: f32, width: f32, inks: Option<Inks> }, Draw(Draw), Field(Box<Field<M>>) }

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mods { pub shift: bool, pub ctrl: bool, pub alt: bool }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase { Start, Move, End, /** Escape, or the window lost the pointer. */ Stop }

#[derive(Clone, Copy, Debug)]
pub struct Drag { pub phase: Phase, pub from: Pt, pub at: Pt, pub by: Pt, pub button: u8, pub mods: Mods, /** The box that is dragged. */ pub r: Rect, pub moved: bool, pub double: bool }

pub type OnDrag<M> = Rc<dyn Fn(Drag) -> Option<M>>;

/// Everything the pointer does over a box that wants to know it all, such as the 3D stage.
#[derive(Clone, Copy, Debug)]
pub enum Raw { Move(Pt, Mods), Leave, Down(Drag), Drag(Drag), Up(Drag), Wheel(Pt, f32, Mods) }
pub type OnStep<M> = Rc<dyn Fn(f64) -> Option<M>>;
pub type OnRaw<M> = Rc<dyn Fn(Raw, Rect) -> Option<M>>;

#[derive(Clone, Debug, PartialEq)]
pub struct Tip { /** In English, too, by which tests find it. */ pub english: String, pub title: String, pub key: String, pub text: String }

/// What an element is for somebody who does not see it. What is missing here is read off the element itself: its words, its hint, what it does.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct About {
    pub is: Option<Is>, pub name: Option<String>, pub value: String, pub more: String,
    pub on: Option<bool>, pub open: Option<bool>, pub off: bool, pub wrong: bool, pub loud: Option<Loud>, pub number: Option<Number>,
    /** Its words are the key of what is around it. */ pub key: bool,
    /** It is only an ornament, with all that is in it. */ pub mute: bool,
    /// Which of the areas of the window it lies in, in the order in which the keyboard goes through them. 0 is not said.
    pub area: u8,
}

pub struct On<M> { pub click: Option<M>, pub double: Option<M>, pub menu: Option<M>, pub drag: Option<OnDrag<M>>, pub raw: Option<OnRaw<M>>, pub enter: Option<M>, pub leave: Option<M>, pub tip: Option<Tip>, /** Clicks fall through to what lies behind. */ pub through: bool, pub focus: bool, /** Takes the pointer even without doing anything, so that nothing behind reacts. */ pub solid: bool, /** The menu comes with the press already, not when the button is let go. */ pub at_once: bool, /** Only the keyboard goes there, a click leaves it where it was. */ pub keys: bool, /** Something that is slid: the arrows move it by so many steps. */ pub step: Option<OnStep<M>>, pub about: Option<Box<About>> }

impl<M> Default for On<M> { fn default() -> Self { Self { click: None, double: None, menu: None, drag: None, raw: None, enter: None, leave: None, tip: None, through: false, focus: false, solid: false, at_once: false, keys: false, step: None, about: None } } }

pub struct El<M> { pub kind: Kind<M>, pub s: Style, pub kids: Vec<El<M>>, pub key: Option<u64>, pub on: On<M> }

/// A key out of any name. What is a key already stays the same one, so it does not matter whether
/// something is named by its name or by the key that was made of it.
pub fn key(k: impl Hash) -> u64 { let mut h = Names::default(); k.hash(&mut h); h.finish() }

#[derive(Default)]
struct Names { all: std::collections::hash_map::DefaultHasher, only: Option<u64>, more: bool }
impl Hasher for Names {
    fn write(&mut self, b: &[u8]) { self.more = true; self.all.write(b); }
    fn write_u64(&mut self, v: u64) { if self.only.is_none() && !self.more { self.only = Some(v); } else { self.more = true; } self.all.write_u64(v); }
    fn finish(&self) -> u64 { match self.only { Some(v) if !self.more => v, _ => self.all.finish() } }
}

fn make<M>(kind: Kind<M>, dir: Dir) -> El<M> { El { kind, s: Style { dir, ..Style::default() }, kids: vec![], key: None, on: On::default() } }

/// Side by side, in the middle of the height.
pub fn row<M>() -> El<M> { let mut e = make(Kind::Box, Dir::Row); e.s.align = Put::Center; e }
/// Below each other, each as wide as the box.
pub fn col<M>() -> El<M> { let mut e = make(Kind::Box, Dir::Col); e.s.align = Put::Fill; e }
pub fn stack<M>() -> El<M> { make(Kind::Box, Dir::Stack) }
pub fn space<M>() -> El<M> { row().grow(1.0) }
pub fn text<M>(t: impl Say, ty: Type) -> El<M> { rich(vec![span(t, ty)]) }
/// It comes in the language that is spoken now.
pub fn span(t: impl Say, ty: Type) -> Span { Span { text: shown(&t), english: t.english().into(), plain: t.is_plain(), ty, color: None, under: None } }
pub fn rich<M>(spans: Vec<Span>) -> El<M> { make(Kind::Text(Text { spans, wrap: false, high: 1.35, put: Put::Start, strike: false }), Dir::Row) }
pub fn icon<M>(name: &'static str, size: f32) -> El<M> { let mut e = make(Kind::Icon { name, size, width: 1.5, inks: None }, Dir::Row); (e.s.w, e.s.h) = (Some(size), Some(size)); e }
pub fn draw<M>(f: impl Fn(&mut Brush<'_>, Now) + 'static) -> El<M> { make(Kind::Draw(Rc::new(f)), Dir::Row) }
pub fn field<M>(f: Field<M>) -> El<M> { let mut e = make(Kind::Field(Box::new(f)), Dir::Row); e.on.focus = true; e.s.cursor = Cursor::Text; e }

impl Span {
    pub fn color(mut self, c: Color) -> Self { self.color = Some(c); self }
    pub fn under(mut self, c: Color) -> Self { self.under = Some(c); self }
}

impl<M> El<M> {
    pub fn kid(mut self, k: El<M>) -> Self { self.kids.push(k); self }
    pub fn kids(mut self, k: impl IntoIterator<Item = El<M>>) -> Self { self.kids.extend(k); self }
    pub fn maybe(self, k: Option<El<M>>) -> Self { match k { Some(k) => self.kid(k), None => self } }
    /// Changes it only when the condition holds.
    pub fn when(self, c: bool, f: impl FnOnce(Self) -> Self) -> Self { if c { f(self) } else { self } }
    /// Gives it a name of its own, so that focus, scroll place and drags stay with it when the list changes.
    pub fn id(mut self, k: impl Hash) -> Self { self.key = Some(key(k)); self }

    pub fn w(mut self, v: f32) -> Self { self.s.w = Some(v); self }
    pub fn h(mut self, v: f32) -> Self { self.s.h = Some(v); self }
    pub fn size(self, w: f32, h: f32) -> Self { self.w(w).h(h) }
    pub fn min_w(mut self, v: f32) -> Self { self.s.min[0] = v; self }
    pub fn min_h(mut self, v: f32) -> Self { self.s.min[1] = v; self }
    pub fn max_w(mut self, v: f32) -> Self { self.s.max[0] = v; self }
    pub fn max_h(mut self, v: f32) -> Self { self.s.max[1] = v; self }
    pub fn pad(mut self, x: f32, y: f32) -> Self { self.s.pad = Edges::xy(x, y); self }
    pub fn pads(mut self, top: f32, right: f32, bottom: f32, left: f32) -> Self { self.s.pad = Edges::of(top, right, bottom, left); self }
    pub fn margin(mut self, top: f32, right: f32, bottom: f32, left: f32) -> Self { self.s.margin = Edges::of(top, right, bottom, left); self }
    pub fn gap(mut self, v: f32) -> Self { self.s.gap = v; self }
    pub fn align(mut self, p: Put) -> Self { self.s.align = p; self }
    pub fn own(mut self, p: Put) -> Self { self.s.own = Some(p); self }
    pub fn justify(mut self, p: Put) -> Self { self.s.justify = p; self }
    /// Takes room that is left, and gives room back when there is too little.
    pub fn grow(mut self, v: f32) -> Self { self.s.grow = v; self.s.shrink = 1.0; self }
    pub fn shrink(mut self, v: f32) -> Self { self.s.shrink = v; self }
    /// As wide as its neighbours that say the same.
    pub fn even(mut self) -> Self { self.s.grow = 1.0; self.s.shrink = 1.0; self.s.even = true; self }
    pub fn wrap(mut self) -> Self { if let Kind::Text(t) = &mut self.kind { t.wrap = true; self.s.shrink = 1.0; } else { self.s.wrap = true; } self }
    pub fn abs(mut self, left: Option<f32>, top: Option<f32>, right: Option<f32>, bottom: Option<f32>) -> Self { self.s.abs = Some([left, top, right, bottom]); self }
    /// Opens beside something else, inside the window. Belongs at the end of the top layer.
    pub fn hang(mut self, to: To, side: Side, gap: f32) -> Self { self.s.abs = Some([None; 4]); self.s.hang = Some(Hang { to, side, gap }); self }
    pub fn cover(self) -> Self { let z = Some(0.0); self.abs(z, z, z, z) }

    pub fn round(mut self, r: f32) -> Self { self.s.radius = r; self }
    pub fn fill(mut self, c: Color) -> Self { self.s.paint.fill = Some(c); self }
    /// A line around the outside, as `box-shadow: 0 0 0 w c`.
    pub fn ring(mut self, w: f32, c: Color) -> Self { self.s.paint.ring = Some((w, c)); self }
    pub fn rim(mut self, w: f32, c: Color) -> Self { self.s.rim = Some((w, c)); self }
    pub fn line_top(mut self, c: Color) -> Self { self.s.line_top = Some(c); self }
    pub fn shadow(mut self, x: f32, y: f32, blur: f32, color: Color) -> Self { self.s.shadows.push(Shadow { d: Pt { x, y }, blur, color }); self }
    pub fn hover(mut self, c: Color) -> Self { self.s.hover.fill = Some(c); self }
    pub fn hover_ring(mut self, w: f32, c: Color) -> Self { self.s.hover.ring = Some((w, c)); self }
    pub fn hover_ink(mut self, c: Color) -> Self { self.s.hover.ink = Some(c); self }
    pub fn press(mut self, c: Color) -> Self { self.s.press.fill = Some(c); self }
    /// The colour of text and icons inside that have none of their own.
    pub fn ink(mut self, c: Color) -> Self {
        match &mut self.kind {
            Kind::Text(t) => for s in &mut t.spans { s.color.get_or_insert(c); },
            _ => self.s.paint.ink = Some(c),
        }
        self
    }
    pub fn alpha(mut self, v: f32) -> Self { self.s.alpha = v; self }
    pub fn clip(mut self) -> Self { self.s.clip = true; self }
    pub fn scroll(mut self) -> Self { self.s.scroll = true; self.s.clip = true; self.s.shrink = 1.0; self }
    pub fn cursor(mut self, c: Cursor) -> Self { self.s.cursor = c; self }

    pub fn put(mut self, p: Put) -> Self { if let Kind::Text(t) = &mut self.kind { t.put = p; } self }
    /// Line height as a multiple of the letter size.
    pub fn high(mut self, v: f32) -> Self { if let Kind::Text(t) = &mut self.kind { t.high = v; } self }
    pub fn strike(mut self) -> Self { if let Kind::Text(t) = &mut self.kind { t.strike = true; } self }
    /// How wide the lines of an icon are.
    pub fn thick(mut self, v: f32) -> Self { if let Kind::Icon { width, .. } = &mut self.kind { *width = v; } self }
    pub fn inks(mut self, i: Inks) -> Self { if let Kind::Icon { inks, .. } = &mut self.kind { *inks = Some(i); } self }

    pub fn click(mut self, m: M) -> Self { self.on.click = Some(m); self.on.focus = true; self }
    pub fn double(mut self, m: M) -> Self { self.on.double = Some(m); self }
    /// Equally wide, but nothing is shortened as long as there is room for all of them.
    pub fn even_whole(mut self) -> Self { self.s.whole = true; self.even() }
    pub fn menu(mut self, m: M) -> Self { self.on.menu = Some(m); self }
    /// A menu that comes while the right button is still down. The menu of a window belongs to the desktop, and it wants that.
    pub fn menu_at_once(mut self, m: M) -> Self { self.on.at_once = true; self.menu(m) }
    pub fn drag(mut self, f: impl Fn(Drag) -> Option<M> + 'static) -> Self { self.on.drag = Some(Rc::new(f)); self.on.keys = true; self }
    /// The keyboard can go there, though a click leaves it where it was.
    pub fn keys(mut self) -> Self { self.on.keys = true; self }
    /// What is slid with the mouse goes by steps with the arrows: how many, and down if negative.
    pub fn steps(mut self, f: impl Fn(f64) -> Option<M> + 'static) -> Self { self.on.step = Some(Rc::new(f)); self.on.keys = true; self }
    pub fn raw(mut self, f: impl Fn(Raw, Rect) -> Option<M> + 'static) -> Self { self.on.raw = Some(Rc::new(f)); self }
    pub fn enter(mut self, m: M) -> Self { self.on.enter = Some(m); self }
    pub fn leave(mut self, m: M) -> Self { self.on.leave = Some(m); self }
    pub fn tip(mut self, title: impl Say, key: impl Into<String>, text: impl Say) -> Self { self.on.tip = Some(Tip { english: title.english().into(), title: shown(&title), key: key.into(), text: shown(&text) }); self }
    pub fn through(mut self) -> Self { self.on.through = true; self }
    pub fn solid(mut self) -> Self { self.on.solid = true; self }
    /// A click leaves the keyboard where it was. What can be pressed is still reached by key.
    pub fn no_focus(mut self) -> Self { (self.on.focus, self.on.keys) = (false, self.on.click.is_some()); self }

    // for screen readers
    fn about(mut self, f: impl FnOnce(&mut About)) -> Self { f(self.on.about.get_or_insert_default()); self }
    pub fn is(self, is: Is) -> Self { self.about(|a| a.is = Some(is)) }
    /// How it is called where it has no words of its own, or where those say too little.
    pub fn named(self, name: impl Say) -> Self { let n = shown(&name); self.about(|a| a.name = Some(n)) }
    /// What it holds at the moment.
    pub fn holds(self, v: impl Say) -> Self { let v = shown(&v); self.about(|a| a.value = v) }
    /// What else there is to say about it.
    pub fn explained(self, v: impl Say) -> Self { let v = shown(&v); self.about(|a| a.more = v) }
    /// Turned on or off, chosen or not.
    pub fn state(self, on: bool) -> Self { self.about(|a| a.on = Some(on)) }
    /// A list hangs from it.
    pub fn opens(self, open: bool) -> Self { self.about(|a| a.open = Some(open)) }
    pub fn greyed(self) -> Self { self.about(|a| a.off = true) }
    pub fn wrong(self, c: bool) -> Self { self.about(|a| a.wrong = c) }
    /// Is read out when it comes, or when it changes.
    pub fn loud(self, l: Loud) -> Self { self.about(|a| a.loud = Some(l)) }
    pub fn number(self, n: Number) -> Self { self.about(|a| a.number = Some(n)) }
    pub fn key_words(self) -> Self { self.about(|a| a.key = true) }
    /// A part of the window that F10 goes to.
    pub fn area(self, nr: u8, name: impl Say) -> Self { let n = shown(&name); self.about(|a| (a.is, a.name, a.area) = (Some(Is::Region), Some(n), nr)) }
    /// Lies above an area and belongs to it.
    pub fn in_area(self, nr: u8) -> Self { self.about(|a| a.area = nr) }
    pub fn mute(self) -> Self { self.about(|a| a.mute = true) }
}
