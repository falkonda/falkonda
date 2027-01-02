//! The controls everything is made of. Sizes and colours as in the concept's `app.css`.
use crate::app::App;
use crate::theme::*;
use app_ui::el::{self, Cursor, Is, Put, col, draw, icon, rich, row, space, span, stack, text};
use app_ui::font::Type;
use app_ui::geom::{Color, pt, rect, rgba};
use app_ui::scene::Inks;
use app_ui::tongue;
use ecad_say::{Name, Said, Say, say};
use std::rc::Rc;

/// What a click, a drag or a key does. It is only ever run by `App::run`.
#[derive(Clone)]
pub struct Act(pub Rc<dyn Fn(&mut App)>);
pub fn act(f: impl Fn(&mut App) + 'static) -> Act { Act(Rc::new(f)) }
pub fn nothing() -> Act { act(|_| ()) }

pub type El = el::El<Act>;

/// One line of text that ends with dots when there is no room.
/// A name that gets bolder when it is chosen. It takes the same room both ways, so nothing beside it moves.
pub fn steady(s: impl Say, fs: f32, on: bool) -> El {
    let bold = size(fs).weight(600);
    if on { text(s, bold) } else { stack().shrink(0.0).kid(text(&s, bold).alpha(0.0)).kid(row().cover().justify(Put::Center).kid(text(&s, size(fs)))) }
}
pub fn line(s: impl Say, ty: Type, c: Color) -> El { text(s, ty).ink(c).shrink(1.0) }
/// Text that breaks into lines.
pub fn para(s: impl Say, ty: Type, c: Color) -> El { text(s, ty).ink(c).wrap() }
/// Text with `**strong**` parts.
pub fn marked(s: impl Say, ty: Type, c: Color, strong: Color) -> El {
    let part = |i: usize, p: &str| if i % 2 == 1 { span(Name(p), ty.weight(600)).color(strong) } else { span(Name(p), ty).color(c) };
    let mut l: Vec<_> = tongue::shown(&s).split("**").enumerate().filter(|(_, p)| !p.is_empty()).map(|(i, p)| part(i, p)).collect();
    for q in &mut l { (q.english, q.plain) = (String::new(), s.is_plain()); }
    if let Some(q) = l.first_mut() { q.english = s.english().replace("**", ""); }
    rich(l)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Look { Plain, Main, Quiet }

/// A button with a word on it.
pub fn btn(t: T, ic: Option<&'static str>, name: impl Say, look: Look, does: Act) -> El {
    let (ink, ty) = match look { Look::Main => (t.main_ink, bold()), Look::Quiet => (t.ink2, mid()), Look::Plain => (t.ink, mid()) };
    let i = ic.map(|n| { let i = icon(n, 18.0).margin(0.0, 0.0, 0.0, -3.0); if look == Look::Main { i.inks(Inks::one(t.main_ink)) } else { i } });
    let e = row().h(32.0).pad(if look == Look::Quiet { 10.0 } else { 13.0 }, 0.0).gap(7.0).round(R2).justify(Put::Center).ink(ink).maybe(i).kid(text(name, ty).shrink(1.0)).cursor(Cursor::Hand).click(does);
    match look {
        Look::Plain => e.sits(t).hover_ring(1.0, t.line).press(t.hover),
        Look::Main => e.fill(t.main).hover(if t.dark { rgba(0, 0, 0, 0.1) } else { rgba(255, 255, 255, 0.13) }),
        Look::Quiet => e.hover(t.hover).hover_ink(t.ink).press(t.press),
    }
}
/// The main one with its key beside the word.
pub fn btn_key(t: T, name: impl Say, key: &str, does: Act) -> El {
    let e = btn(t, None, name, Look::Main, does);
    e.kid(text(Name(&crate::keys::shown(key)), size(13.0).weight(500)).ink(t.main_ink.fade(0.62)).key_words())
}
/// The smaller one, for answers to a problem and for chips.
pub fn chip(t: T, ic: Option<&'static str>, name: impl Say, does: Act) -> El {
    row().h(28.0).pad(10.0, 0.0).gap(6.0).round(R2).justify(Put::Center).maybe(ic.map(|n| icon(n, 16.0).margin(0.0, 0.0, 0.0, -2.0))).kid(text(name, size(14.0).weight(500)).shrink(1.0)).cursor(Cursor::Hand).click(does).sits(t).hover_ring(1.0, t.line).press(t.hover)
}
pub fn off(e: El, c: bool) -> El { if c { let mut e = e.alpha(0.42).cursor(Cursor::Arrow).no_focus().greyed(); (e.on.click, e.on.drag, e.on.keys) = (None, None, false); (e.s.hover, e.s.press) = Default::default(); e } else { e } }

pub fn ib(t: T, ic: &'static str, on: bool, does: Act) -> El { ib_of(t, ic, 32.0, 20.0, on, does) }
pub fn ib_small(t: T, ic: &'static str, on: bool, does: Act) -> El { ib_of(t, ic, 26.0, 17.0, on, does) }
pub fn ib_of(t: T, ic: &'static str, side: f32, pic: f32, on: bool, does: Act) -> El {
    let e = row().size(side, side).shrink(0.0).justify(Put::Center).round(R2).ink(if on { t.blue_ink } else { t.ink2 }).cursor(Cursor::Hand).click(does).kid(icon(ic, pic));
    if on { e.fill(t.blue_soft).state(true) } else { e.hover(t.hover).hover_ink(t.ink).press(t.press) }
}

/// One of a few: the choices stand beside each other.
pub fn seg(t: T, key: &'static str, full: bool, list: Vec<(Option<&'static str>, Said, bool, Act)>) -> El {
    let e = row().is(Is::Group).pad(2.0, 2.0).gap(2.0).round(R2).fill(t.well).kids(list.into_iter().enumerate().map(|(i, (ic, name, on, does))| {
        let b = row().id((key, i)).is(Is::Choice).state(on).h(26.0).pad(if full { 6.0 } else { 10.0 }, 0.0).gap(5.0).round(R1).justify(Put::Center).cursor(Cursor::Hand).click(does).maybe(ic.map(|n| icon(n, 18.0))).maybe((!name.is_empty()).then(|| text(&name, if on { bold() } else { body() }).shrink(1.0)));
        let b = if full { b.even_whole() } else { b };
        if on { b.sits(t).ink(t.ink) } else { b.ink(t.ink2).hover_ink(t.ink) }
    }));
    if full { e } else { e.own(Put::Center) }
}
/// Words for choices that are only signs.
pub fn signs_named<const N: usize>(names: [Said; N], mut e: El) -> El { e.kids = e.kids.into_iter().zip(names).map(|(k, n)| k.named(n.clone()).tip(n, "", "")).collect(); e }
/// As wide as there is room, with more of it for longer words.
pub fn seg_words(t: T, key: &'static str, list: Vec<(Option<&'static str>, Said, bool, Act)>) -> El { let mut e = seg(t, key, false, list).own(Put::Fill); for k in &mut e.kids { k.s.grow = 1.0; k.s.pad = app_ui::geom::Edges::xy(4.0, 0.0); } e }

/// The words and the switch: a click anywhere on the row turns it.
pub fn switch(t: T, name: impl Say, on: bool, does: Act) -> El { row().is(Is::Switch).state(on).min_h(34.0).gap(12.0).justify(Put::Between).cursor(Cursor::Hand).click(does).kid(line(name, body(), t.ink)).kid(knob(t, on)) }
/// The picture of a switch, for a row that takes the click itself.
pub fn knob(t: T, on: bool) -> El {
    draw(move |b, n| {
        let (bg, x) = if on { (t.blue, 16.0) } else { (t.ink3.fade(0.8), 2.0) };
        b.fill(n.r, 10.0, bg);
        b.disc(pt(n.r.x + x + 8.0, n.r.y + 10.0), 8.0, app_ui::geom::rgb(0xffffff), 0.0, Color::NONE);
    }).size(34.0, 20.0).round(10.0).state(on)
}

/// Opens a list to choose from. `sw` is the colour of a material.
pub fn select(t: T, key: &'static str, sw: Option<Color>, name: impl Say, high: f32, open: impl Fn(&mut App, u64) + 'static) -> El {
    let k = el::key(key);
    row().id(key).is(Is::Chooser).opens(false).h(high).shrink(1.0).pads(0.0, 6.0, 0.0, 10.0).gap(6.0).round(R2).fill(t.field).ring(0.5, t.line).hover_ring(1.0, t.blue_line).cursor(Cursor::Hand).click(act(move |a| open(a, k)))
        .maybe(sw.map(|c| row().size(13.0, 13.0).round(6.5).fill(c).rim(1.0, t.edge())))
        .kid(text(name, mid()).grow(1.0)).kid(icon("down", 16.0).ink(t.ink3))
}

/// A name on the left, its value on the right.
/// Where both have no room in one line, the value stands below.
pub fn kv(t: T, name: impl Say, v: El) -> El { row().min_h(30.0).gap(10.0).wrap().justify(Put::Between).kid(line(name, body(), t.ink2)).kid(v) }
pub fn value(t: T, s: impl Say) -> El { text(s, mid()).ink(t.ink) }

pub fn section(t: T, first: bool) -> El { let e = col().pads(if first { 2.0 } else { 4.0 }, 16.0, 14.0, 16.0); if first { e } else { e.line_top(t.line2) } }
pub fn head(t: T, name: impl Say) -> El { row().is(Is::Heading).min_h(32.0).pads(8.0, 0.0, 4.0, 0.0).kid(line(name, size(14.0).weight(600), t.ink2).grow(1.0)) }
pub fn label(t: T, name: impl Say) -> El { text(name, size(14.0)).ink(t.ink2).margin(10.0, 0.0, 5.0, 0.0) }
/// Sits in every line of the action list: a picture, a word, its key.
pub fn action(t: T, ic: &'static str, name: impl Say, key: impl Into<String>, does: Act) -> El {
    let k: String = key.into();
    row().min_h(33.0).pad(9.0, 4.0).gap(9.0).round(R2).cursor(Cursor::Hand).click(does).hover(t.hover).press(t.press).kid(icon(ic, 20.0)).kid(text(name, body()).grow(1.0)).maybe((!k.is_empty()).then(|| keys(t, &k)))
}
pub fn keys(t: T, k: &str) -> El { text(Name(&crate::keys::shown(k)), size(13.0).weight(500)).ink(t.ink3).key_words() }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mood { Plain, Bad, Warn, Good }
pub fn sign(t: T, m: Mood) -> El { match m { Mood::Plain => icon("info", 18.0).ink(t.ink3), Mood::Bad => icon("stop", 18.0).ink(t.red).named(say!("Mistake")), Mood::Warn => icon("warn", 18.0).ink(t.amber).named(say!("Careful")), Mood::Good => icon("check", 18.0).ink(t.green).named(say!("Good")) } }
pub fn note(t: T, m: Mood, words: impl Say, more: Vec<El>) -> El {
    let (bg, ink) = match m { Mood::Bad => (t.red_soft, t.ink), Mood::Warn => (t.amber_soft, t.ink), _ => (t.well, t.ink2) };
    row().align(Put::Start).gap(9.0).pad(11.0, 9.0).round(R2).fill(bg).kid(sign(t, m).margin(1.0, 0.0, 0.0, 0.0)).kid(col().grow(1.0).gap(7.0).kid(para(words, size(14.0), ink)).maybe((!more.is_empty()).then(|| row().wrap().gap(5.0).kids(more))))
}
/// One thing that was looked at, good or not.
pub fn check(t: T, m: Mood, words: impl Say, more: Option<El>) -> El {
    row().align(Put::Start).pad(0.0, 4.0).gap(8.0).kid(sign(t, m).margin(1.0, 0.0, 0.0, 0.0)).kid(para(words, body(), if m == Mood::Bad { t.ink } else { t.ink2 }).grow(if more.is_some() { 0.0 } else { 1.0 })).maybe(more)
}
pub fn link(t: T, name: impl Say, does: Act) -> El { rich(vec![span(name, mid()).color(t.blue_ink).under(t.blue_line)]).cursor(Cursor::Hand).click(does).round(3.0) }

/// Where a tool wants something picked.
pub fn pick_field(t: T, key: impl std::hash::Hash, dot: Color, words: impl Say, empty: bool, on: bool, does: Act, clear: Option<Act>) -> El {
    let dot_el = draw(move |b, n| { let m = n.r.mid(); if empty { b.disc(m, 4.5, Color::NONE, 1.5, dot); } else { b.disc(m, 4.5, dot, 0.0, Color::NONE); } }).size(9.0, 9.0);
    let e = row().id(key).is(Is::Chooser).state(on).min_h(34.0).pads(4.0, 8.0, 4.0, 10.0).gap(8.0).round(R2).fill(t.field).cursor(Cursor::Hand).click(does).kid(dot_el).kid(para(words, body(), if empty { t.ink3 } else { t.ink }).grow(1.0)).maybe(clear.map(|c| ib_of(t, "close", 24.0, 14.0, false, c).tip(say!("Let go of it"), "", "")));
    if on { e.ring(1.5, dot) } else { e.ring(0.5, t.line).hover_ring(1.0, t.blue_line) }
}

/// One entry of a menu.
pub struct Entry { pub icon: Option<&'static str>, pub swatch: Option<Color>, pub name: Said, pub hint: Said, pub value: Said, pub key: String, pub on: Option<bool>, pub off: bool, pub line: bool, pub does: Act }
pub fn entry(ic: Option<&'static str>, name: impl Into<Said>, does: Act) -> Entry { Entry { icon: ic, swatch: None, name: name.into(), hint: Said::default(), value: Said::default(), key: String::new(), on: None, off: false, line: false, does } }
pub fn divider() -> Entry { Entry { line: true, ..entry(None, "", nothing()) } }
impl Entry {
    pub fn key(self, k: impl Into<String>) -> Self { Self { key: k.into(), ..self } }
    pub fn hint(self, k: impl Into<Said>) -> Self { Self { hint: k.into(), ..self } }
    /// A short word at the right end, on the same line as the name.
    pub fn value(self, k: impl Into<Said>) -> Self { Self { value: k.into(), ..self } }
    pub fn on(self, on: bool) -> Self { Self { on: Some(on), ..self } }
    pub fn swatch(self, c: Color) -> Self { Self { swatch: Some(c), ..self } }
    pub fn off(self, off: bool) -> Self { Self { off, ..self } }

}
/// A list that floats above everything. A click in it closes it first.
pub fn menu_list(t: T, list: &[Entry]) -> El {
    col().is(Is::Menu).pad(5.0, 5.0).min_w(200.0).max_w(360.0).round(R3).floats(t).solid().kids(list.iter().enumerate().map(|(i, e)| {
        if e.line { return row().h(1.0).margin(5.0, 6.0, 5.0, 6.0).fill(t.line2); }

        let does = e.does.clone();
        let r = row().id(("entry", i)).is(Is::Entry).min_h(32.0).pad(9.0, 4.0).gap(9.0).round(R2).cursor(Cursor::Hand).hover(t.hover).press(t.press).click(act(move |a| { a.menu = None; (does.0)(a); }))
            .maybe(e.icon.map(|n| icon(n, 20.0))).maybe(e.swatch.map(|c| row().size(13.0, 13.0).round(6.5).fill(c).rim(1.0, t.edge())))
            .kid(col().grow(1.0).kid(text(&e.name, body())).maybe((!e.hint.is_empty()).then(|| text(&e.hint, small()).ink(t.ink3))))
            .maybe((!e.value.is_empty()).then(|| text(&e.value, small()).ink(t.ink3).shrink(0.0)))
            .maybe((!e.key.is_empty()).then(|| keys(t, &e.key).margin(0.0, 0.0, 0.0, 14.0)))
            .maybe(e.on.map(|on| if on { icon("check", 18.0).ink(t.blue_ink) } else { row().size(18.0, 18.0) }));
        off(match e.on { Some(on) => r.state(on), None => r }, e.off)
    }))
}

/// The dark box with a hint.
pub fn hint(t: T, tip: &el::Tip) -> El {
    col().pad(10.0, 7.0).max_w(270.0).round(R2).fill(t.main).ink(t.main_ink).through()
        .kid(row().align(Put::Center).gap(12.0).justify(Put::Between).kid(text(Name(&tip.title), size(14.0)).shrink(1.0)).maybe((!tip.key.is_empty()).then(|| text(Name(&crate::keys::shown(&tip.key)), size(13.0).weight(500)).ink(t.main_ink.fade(0.7)))))
        .kids(tip.text.split('\n').filter(|l| !l.is_empty()).enumerate().map(|(i, l)| para(Name(l), if i == 0 { size(14.0) } else { small() }, t.main_ink.fade(if i == 0 { 0.86 } else { 0.66 })).margin(2.0, 0.0, 0.0, 0.0)))
}

/// Keeps what follows at the far end.
pub fn gap() -> El { space() }

/// Fine marks at the foot of a number, as on a ruler.
pub fn marks(b: &mut app_ui::scene::Brush<'_>, r: app_ui::geom::Rect, c: Color) { let mut x = r.x + 5.0; while x < r.right() - 5.0 { b.fill(rect(x, r.bottom() - 4.5, 1.0, 3.0), 0.0, c); x += 4.0; } }

/// A number as people write it: no zeros at the end, a real minus.
pub fn fmt(v: f64, digits: usize) -> String {
    if !v.is_finite() { return "–".into(); }
    let s = format!("{:.*}", digits, v.abs());
    let s = if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s };
    if v < 0.0 && s != "0" { format!("−{s}") } else { s }
}
/// Large numbers with a gap between the thousands.
pub fn wide(v: f64) -> String {
    let s = fmt(v, if v.abs() >= 1000.0 { 0 } else if v.abs() >= 100.0 { 1 } else { 2 });
    let (whole, rest) = s.split_once('.').map_or((s.as_str(), None), |(a, b)| (a, Some(b)));
    let (sign, n) = whole.strip_prefix('−').map_or(("", whole), |n| ("−", n));
    let mut out = String::new();
    for (i, c) in n.chars().enumerate() { if i > 0 && (n.len() - i) % 3 == 0 && n.len() > 3 { out.push('\u{202f}'); } out.push(c); }
    format!("{sign}{out}{}", rest.map_or(String::new(), |r| format!(".{r}")))
}
pub fn grams(g: f64) -> Said { if g >= 1000.0 { say!("{} kg", fmt(g / 1000.0, 2)) } else { say!("{} g", fmt(g, if g < 10.0 { 1 } else { 0 })) } }


#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn numbers_read_well() {
        assert_eq!((fmt(12.50, 2), fmt(-3.0, 2), fmt(0.0, 2), fmt(-0.001, 2)), ("12.5".into(), "−3".into(), "0".into(), "0".into()));
        assert_eq!(wide(139226.8), "139\u{202f}227");
        assert_eq!((wide(1234.0), wide(139.4), wide(59.123)), ("1\u{202f}234".into(), "139.4".into(), "59.12".into()));
        assert_eq!((grams(375.9), grams(1234.0), grams(3.21)), ("376 g".into(), "1.23 kg".into(), "3.2 g".into()));
    }
}
