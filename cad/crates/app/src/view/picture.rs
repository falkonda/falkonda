//! The page for pictures: ready looks and views on the left, light and surfaces on the right, the picture in the middle.
use super::V;
use super::right::{COLORS, frame, title};
use crate::app::*;
use crate::going::{Phase, bar, line_of, open_end, so_far, took};
use crate::kit::*;
use crate::num::{How, N};
use crate::picture::{ALL_CELL, BALLS, CELL, Hand, VIEW_CELLS, VIEWS, ball, cell, lasts, look_cell, sheet_of};
use crate::theme::*;
use crate::work::Work;
use app_doc::pic::{Coat, Ground, Ink, Light, Pic, Size, Skin, Tint, Wear};
use app_doc::tables::Material;
use app_picture::Activity;
use app_picture::looks::{GLOWS, KINDS, PAINTS};
use app_ui::el::{Cursor, Put, col, draw, icon, key, row, stack, text};
use app_ui::geom::{Color, Rect, rect, rgba};

fn small_picture(t: T, there: bool, i: usize) -> El {
    draw(move |b, n| { b.fill(n.r, 5.0, t.well); if there { b.cell(n.r, 5.0, sheet_of(i), cell(i)); } b.part(n.r, 5.0, 15, Color::NONE); }).round(5.0)
}

// ---- left ----
pub fn left(v: &mut V<'_>) -> El {
    let (a, t) = (v.a, v.t);
    let (Some(p), Some(pic)) = (a.page(), a.pic()) else { return row() };
    let wide = (LEFT - 16.0) / 2.0;
    let tall = (wide - 16.0) * CELL.1 as f32 / CELL.0 as f32;
    let tile = |id: u64, cell: usize, name: &str, on: bool, does: Act| {
        let e = col().id(id).w(wide).pad(8.0, 6.0).gap(4.0).round(R2).cursor(Cursor::Hand).click(does).kid(small_picture(t, p.has(cell), cell).h(tall)).kid(para(name, if on { mid() } else { body() }, if on { t.blue_ink } else { t.ink }));
        if on { e.fill(t.blue_soft) } else { e.hover(t.hover).press(t.press) }
    };
    let mut looks = row().wrap().align(Put::Start).pad(8.0, 0.0);
    let top = row().min_h(40.0).pads(6.0, 16.0, 4.0, 16.0).gap(8.0);
    let top = match p.kind {
        // what is it? With a picture of the part itself for each kind
        None => {
            for (k, kind) in KINDS.iter().enumerate() {
                let on = kind.looks.iter().any(|l| l.seen(pic));
                looks = looks.kid(tile(key(("kind", k)), look_cell(k, 0), kind.name, on, act(move |a| a.pic_kind_open(Some(k)))));
            }
            top.kid(line("Ready looks", size(14.0).weight(600), t.ink2))
        }
        Some(k) => {
            for (i, l) in KINDS[k].looks.iter().enumerate() {
                let n = look_cell(k, i);
                looks = looks.kid(tile(key(("ready", n)), n, l.name, l.seen(pic), act(move |a| a.pic_ready(n))).tip(l.name, "", l.say));
            }
            top.kid(line(KINDS[k].name, size(14.0).weight(600), t.ink2).grow(1.0)).kid(link(t, "All categories", act(|a| a.pic_kind_open(None))))
        }
    };
    let mut views = row().wrap().pad(8.0, 0.0);
    for i in 0..VIEWS.len() + pic.kept.len() {
        let own = i.checked_sub(VIEWS.len());
        let name = own.map_or_else(|| VIEWS[i].0.to_string(), |k| format!("Kept {}", k + 1));
        let e = col().id(("view", i)).w(wide).pad(8.0, 6.0).gap(4.0).round(R2).cursor(Cursor::Hand).hover(t.hover).press(t.press).click(act(move |a| a.pic_view(i)))
            .kid(small_picture(t, p.has(VIEW_CELLS + i), VIEW_CELLS + i).h(tall)).kid(line(name, body(), t.ink));
        views = views.kid(stack().w(wide).kid(e).maybe(own.map(|k| ib_of(t, "trash", 24.0, 15.0, false, act(move |a| a.pic_drop(k))).fill(t.float).abs(None, Some(10.0), Some(12.0), None).tip("Delete this view", "", ""))));
    }
    col().id("left").scroll().pads(0.0, 0.0, 16.0, 0.0)
        .maybe(p.guide.map(|i| crate::guide::beside(v, i)))
        .maybe((pic.film > 0).then(|| super::reel::ready(v)))
        .kid(top)
        .kid(looks)
        .kid(row().h(1.0).margin(12.0, 0.0, 0.0, 0.0).fill(t.line2))
        .kid(row().min_h(40.0).pads(8.0, 16.0, 4.0, 16.0).gap(8.0).kid(line("Views", size(14.0).weight(600), t.ink2).grow(1.0)).kid(link(t, "Keep this view", act(|a| a.pic_keep()))))
        .kid(views)
}

// ---- right ----
const LIGHTS: [(Light, &str, &str); 6] = [(Light::Box, "Box", "soft box light"), (Light::Studio, "Studio", "studio light"), (Light::Window, "Window", "light from a window"), (Light::Evening, "Sun", "low evening sun"), (Light::Own, "Own", "your own light"), (Light::Photo, "Photo", "the light of a photo")];
/// The lamps of [`Pic::SETUPS`].
const SETUPS: [(&str, &str); Pic::SETUPS.len()] = [("One", "One soft lamp from the front."), ("Three", "A main lamp, a weak one against the shadows, and one from behind."), ("Edges", "Two strips from behind draw the edges. Best on a dark ground."), ("Above", "A large lamp above and a weak one on each side, for flat things.")];
const GROUNDS: [(Ground, &str, &str); 5] = [(Ground::White, "White", "on white"), (Ground::Grey, "Grey", "on grey"), (Ground::Dark, "Dark", "on dark"), (Ground::Color, "Colour", "on a colour"), (Ground::None, "None", "without a ground")];
const GROUPS: [(&str, &[Skin]); 7] = [("Aluminium", &[Skin::Raw, Skin::Blasted, Skin::Brushed, Skin::Polished]), ("Anodised aluminium", &[Skin::Black, Skin::Blue, Skin::Orange, Skin::Natural]), ("Steel and iron", &[Skin::Steel, Skin::Oxide, Skin::Zinc, Skin::Iron]), ("Other metals", &[Skin::Brass, Skin::Copper, Skin::Bronze, Skin::Titanium, Skin::Gold, Skin::Chrome]), ("Plastic and paint", &[Skin::Matte, Skin::Glossy, Skin::Printed, Skin::Clear, Skin::Paint, Skin::Powder]), ("Rubber, glass, wood", &[Skin::Rubber, Skin::Glass, Skin::Frosted, Skin::Oak, Skin::Walnut]), ("Carbon, leather, fabric", &[Skin::Carbon, Skin::Leather, Skin::Fabric])];

/// Below its ball.
fn called(s: Skin) -> &'static str {
    match s {
        Skin::Raw => "Raw", Skin::Blasted => "Blasted", Skin::Brushed => "Brushed", Skin::Polished => "Polished", Skin::Black => "Black", Skin::Blue => "Blue", Skin::Orange => "Orange", Skin::Natural => "Natural",
        Skin::Steel => "Steel", Skin::Oxide => "Blackened", Skin::Brass => "Brass", Skin::Copper => "Copper", Skin::Matte => "Matte", Skin::Glossy => "Glossy", Skin::Printed => "Printed", Skin::Clear => "Clear",
        Skin::Bronze => "Bronze", Skin::Titanium => "Titanium", Skin::Gold => "Gold", Skin::Chrome => "Chrome", Skin::Zinc => "Zinc", Skin::Iron => "Cast iron", Skin::Rubber => "Rubber", Skin::Glass => "Glass", Skin::Frosted => "Frosted", Skin::Oak => "Oak", Skin::Walnut => "Walnut", Skin::Paint => "Paint", Skin::Powder => "Powder", Skin::Carbon => "Carbon", Skin::Leather => "Leather", Skin::Fabric => "Fabric",
    }
}
pub fn full_name(c: Coat) -> String { crate::about::up(&if c.skin.tinted() { format!("{} {}", c.tint.called(), c.skin.says()) } else { c.skin.says().into() }) }

fn choose<K: PartialEq + Copy + 'static>(t: T, id: &'static str, list: &[(K, &str)], now: K, set: impl Fn(&mut Pic, K) + Copy + 'static) -> El {
    seg_words(t, id, list.iter().map(|(k, n)| { let k = *k; (None, (*n).to_string(), k == now, act(move |a| a.pic_set(|p| set(p, k)))) }).collect())
}
/// Colours to choose from, as round dots.
fn dots(t: T, id: &'static str, list: &[(&'static str, u32)], now: Option<[f64; 3]>, set: impl Fn(&mut Pic, [f64; 3]) + Copy + 'static) -> El {
    let mut r = row().wrap().gap(8.0).margin(8.0, 0.0, 2.0, 0.0);
    for (name, n) in list {
        let Some(c) = app_picture::looks::color(name) else { continue };
        let b = row().id((id, *n)).size(26.0, 26.0).round(13.0).fill(Color([c[0] as f32, c[1] as f32, c[2] as f32, 1.0])).rim(1.0, t.edge()).cursor(Cursor::Hand).click(act(move |a| a.pic_set(|p| set(p, c)))).tip(&crate::about::up(name), "", "");
        r = r.kid(if now == Some(c) { b.ring(2.0, t.blue) } else { b.hover_ring(1.5, t.line) });
    }
    r
}
fn num(v: &V<'_>, name: &str, k: &'static str, unit: &str) -> El { row().min_h(34.0).gap(10.0).justify(Put::Between).kid(line(name, body(), v.t.ink2)).kid(row().gap(5.0).kid(v.a.num(N::Own(k), "panel", How::Plain)).maybe((!unit.is_empty()).then(|| text(unit, body()).ink(v.t.ink3)))) }

/// What a list of appearances is for: what it is called to have none, whether plain colours are among them, and what a click does.
#[derive(Clone, Copy)]
pub struct Sheet<'a> { pub plain: &'a str, pub paints: bool, /** The material below: the finishes that it really gets stand first. */ pub fits: Option<&'static Material>, pub set: fn(&mut App, Option<Wear>) }
pub fn surfaces(v: &V<'_>, worn: Option<Wear>, s: &Sheet<'_>) -> El {
    let (t, set, plain) = (v.t, s.set, s.plain);
    let now = match worn { Some(Wear::Coat(c)) => Some(c), _ => None };
    let as_is = row().id("as-is").min_h(34.0).pad(9.0, 0.0).margin(0.0, -9.0, 0.0, -9.0).gap(9.0).round(R2).cursor(Cursor::Hand).click(act(move |a| set(a, None))).kid(icon("material", 19.0)).kid(text(plain, if worn.is_none() { bold() } else { body() }).grow(1.0)).maybe(worn.is_none().then(|| icon("check", 18.0)));
    let mut e = col().maybe((!plain.is_empty()).then(|| if worn.is_none() { as_is.fill(t.blue_soft).ink(t.blue_ink) } else { as_is.hover(t.hover).ink(t.ink) }));
    // the colours of the surface that is on, or plain ones
    let tints = |id: &'static str, c: Coat| {
        let mut r = row().wrap().gap(8.0).margin(4.0, 0.0, 4.0, 0.0);
        for q in Tint::ALL {
            let [x, y, z] = app_picture::skin::tint(q).map(|v| (if v <= 0.003_130_8 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 }) as f32);
            let b = row().id((id, q)).size(24.0, 24.0).round(12.0).fill(Color([x, y, z, 1.0])).rim(1.0, t.edge()).cursor(Cursor::Hand).click(act(move |a| set(a, Some(Wear::Coat(Coat { skin: c.skin, tint: q }))))).tip(&crate::about::up(q.called()), "", "");
            r = r.kid(if q == c.tint { b.ring(2.0, t.blue) } else { b.hover_ring(1.5, t.line) });
        }
        r
    };
    let tinted = now.filter(|c| c.skin.tinted());
    if let Some(c) = tinted.filter(|_| s.paints) { e = e.kid(label(t, "Colour")).kid(tints("tint-top", c)); }
    else if s.paints {
        // one that came with a file is not lost by looking at the others
        let other = worn.filter(|w| matches!(w, Wear::Paint(c) if !COLORS.iter().any(|k| k.1 == app_doc::pic::hex(*c))));
        let mut r = row().wrap().gap(8.0).margin(2.0, 0.0, 4.0, 0.0);
        for (i, w) in COLORS.iter().filter_map(|k| app_doc::pic::rgb(k.1).map(Wear::Paint)).chain(other).enumerate() {
            let b = row().id(("color", i)).size(24.0, 24.0).round(12.0).fill(crate::wear::dot(w)).rim(1.0, t.edge()).cursor(Cursor::Hand).click(act(move |a| set(a, Some(w)))).tip(&crate::wear::name(w), "", "");
            r = r.kid(if worn == Some(w) { b.ring(2.0, t.blue) } else { b.hover_ring(1.5, t.line) });
        }
        e = e.kid(label(t, "Colour")).kid(r);
    }
    let tint = now.map_or(Tint::Orange, |c| c.tint);
    let real: &[Skin] = s.fits.map_or(&[], Material::fits);
    let part = |yes: bool| GROUPS.iter().map(|(n, l)| (None, *n, l.iter().copied().filter(|s| real.contains(s) == yes).collect::<Vec<_>>())).filter(|g| !g.2.is_empty()).collect::<Vec<(Option<String>, &str, Vec<Skin>)>>();
    let mut groups = part(true);
    if let (Some(m), Some(g)) = (s.fits, groups.first_mut()) { g.0 = Some(format!("Finishes of {}", m.name)); }
    let n = groups.len();
    groups.extend(part(false));
    if s.fits.is_some() && let Some(g) = groups.get_mut(n) { g.0 = Some("Only for the look".into()); }
    for (over, name, list) in groups {
        if let Some(o) = over { e = e.kid(line(o, size(14.0).weight(600), t.ink).margin(14.0, 0.0, 0.0, 0.0)); }
        e = e.kid(label(t, name));
        let mut r = row().wrap().margin(0.0, -6.0, 0.0, -6.0);
        for s in list.iter().copied() {
            let (c, on) = (Coat { skin: s, tint }, now.is_some_and(|c| c.skin == s));
            let b = col().id(("skin", s)).w((RIGHT - 32.0 + 12.0) / 4.0 - 0.1).align(Put::Center).pads(6.0, 0.0, 4.0, 0.0).gap(4.0).round(R2).cursor(Cursor::Hand).click(act(move |a| set(a, Some(Wear::Coat(c)))))
                .kid(draw(move |b, n| { b.shadow(rect(n.r.x + 5.0, n.r.y + 28.0, 28.0, 10.0), 5.0, app_ui::geom::pt(0.0, 2.0), 5.0, rgba(0, 0, 0, if t.dark { 0.5 } else { 0.22 })); b.cell(n.r, 0.0, BALLS, ball(c)); }).size(38.0, 38.0)).kid(text(called(s), small()).ink(if on { t.blue_ink } else { t.ink2 }));
            r = r.kid(if on { b.fill(t.blue_soft) } else { b.hover(t.hover).press(t.press) });
        }
        e = e.kid(r).maybe(tinted.filter(|c| list.contains(&c.skin)).map(|c| tints("tint", c)));
    }
    e
}

/// Logos and labels, and what can be said about the one that is open.
fn labels(v: &V<'_>, pic: &Pic) -> El {
    let (a, t) = (v.a, v.t);
    let open = a.pic_label();
    let mut e = section(t, false).kid(row().min_h(32.0).gap(8.0).justify(Put::Between).kid(line("Logos and labels", size(14.0).weight(600), t.ink2)).kid(link(t, "Add a logo", act(App::pic_label_dialog))));
    if pic.labels.is_empty() { return e.kid(para("A PNG or JPG of yours, printed on the part. White paper around it goes away.", size(14.0), t.ink3)); }
    for (i, l) in pic.labels.iter().enumerate() {
        let on = open == Some(i);
        let r = row().id(("label", i)).min_h(32.0).pad(9.0, 0.0).margin(0.0, -9.0, 0.0, -9.0).gap(9.0).round(R2).cursor(Cursor::Hand).click(act(move |a| a.pic_label_open((!on).then_some(i)))).kid(icon("image", 18.0)).kid(line(l.art.name.clone(), if on { bold() } else { body() }, if on { t.blue_ink } else { t.ink }).grow(1.0));
        e = e.kid(if on { r.fill(t.blue_soft).ink(t.blue_ink) } else { r.hover(t.hover).ink(t.ink) });
        if !on { continue; }
        let places = a.page().is_some_and(|p| p.hand == Some(Hand::Label));
        e = e.kid(btn(t, None, if places { "Click the part now" } else { "Put it elsewhere" }, Look::Plain, act(|a| a.pic_hand(Hand::Label))).margin(6.0, 0.0, 4.0, 0.0))
            .kid(num(v, "Width", "pic label wide", "mm")).kid(num(v, "Turned by", "pic label turn", ""))
            .kid(choose(t, "ink", &[(Ink::Print, "Print"), (Ink::Gloss, "Glossy"), (Ink::Foil, "Metal foil")], l.ink, move |p, k| if let Some(l) = p.labels.get_mut(i) { l.ink = k; }).margin(4.0, 0.0, 0.0, 0.0))
            .kid(row().min_h(34.0).kid(link(t, "Delete this logo", act(App::pic_label_drop))));
    }
    e
}

fn music(v: &V<'_>, pic: &Pic) -> El {
    let t = v.t;
    let own = pic.music.is_some();
    let e = section(t, false).kid(row().min_h(32.0).gap(8.0).justify(Put::Between).kid(line("Music", size(14.0).weight(600), t.ink2)).kid(link(t, if own { "Take another" } else { "Add your music" }, act(App::pic_music_dialog))));
    let Some(m) = &pic.music else { return e.kid(para("Your own music plays under the video. It steps back while somebody speaks.", size(14.0), t.ink3)) };
    e.kid(kv(t, &m.name, value(t, format!("{}:{:02}", m.ms / 60_000, m.ms / 1000 % 60)))).kid(num(v, "Loudness", "pic loud", "%"))
        .kid(para("It fades out at the end, and begins again if it is shorter.", size(14.0), t.ink3).margin(4.0, 0.0, 0.0, 0.0))
        .kid(row().min_h(34.0).kid(link(t, "Take the music out", act(|a| a.pic_set(|p| p.music = None)))))
}

pub fn right(v: &mut V<'_>, w: &Work) -> El {
    let (a, t) = (v.a, v.t);
    let (Some(p), Some(pic)) = (a.page(), a.pic()) else { return row() };
    let now = a.pic_wear_now();
    let sheet = |plain| Sheet { plain, paints: a.pic_paints(), fits: None, set: App::pic_wear };
    if let Some((f, b)) = a.pic_face() {
        let several = w.shown.len() > 1;
        let say = if p.whole { "The surface goes on the whole body" } else if pic.faces.contains_key(&f) || !pic.covers() && w.part.faces.contains_key(&f) { "Has a surface of its own" } else { "The same surface as the rest" };
        let name = if p.whole { w.body_name(b) } else { crate::about::up(&crate::about::face_name(w, &f)) };
        let mut e = section(t, true);
        if several { let whole = p.whole; e = e.kid(seg(t, "whole", true, [("This face", false), ("Whole body", true)].into_iter().map(|(n, k)| (None, n.to_string(), whole == k, act(move |a| if let Some(p) = &mut a.page { p.whole = k; }))).collect()).margin(0.0, 0.0, 10.0, 0.0)); }
        let e = e.kid(surfaces(v, now, &sheet(if p.whole { "As the material" } else { "Like its body" })));
        return frame(t, "pic-face", vec![title(t, None, &name, Some(para(say, body(), t.ink2))), e], Some(row().kid(btn(t, None, "Done", Look::Main, act(|a| a.pick_at(None, false))).grow(1.0))));
    }
    if let Some((name, say, pick)) = crate::asm::film::body(v) {
        let e = section(t, true).maybe(pick).kid(surfaces(v, now, &sheet("As its part")).margin(8.0, 0.0, 0.0, 0.0));
        return frame(t, "pic-face", vec![title(t, None, &name, Some(para(say, body(), t.ink2))), e], Some(row().kid(btn(t, None, "Done", Look::Main, act(|a| { a.pic_let_go(); })).grow(1.0))));
    }
    let light = LIGHTS.iter().find(|l| l.0 == pic.light).map_or("", |l| l.2);
    let ground = GROUNDS.iter().find(|l| l.0 == pic.ground).map_or("", |l| l.2);
    let mut l = vec![title(t, None, &now.map_or("As the part is".into(), crate::wear::name), Some(para(format!("{} in {light}, {ground}", w.part.name), body(), t.ink2)))];
    if pic.film > 0 { l.extend(super::reel::scene(v)); l.push(music(v, pic)); }
    let mut e = section(t, pic.film == 0).kid(head(t, "Light"))
        // a photo has to be there first
        .kids(LIGHTS.chunks(3).enumerate().map(|(i, c)| seg_words(t, ["light", "light-more"][i], c.iter().map(|l| { let k = l.0; (None, l.1.to_string(), k == pic.light, act(move |a| if k == Light::Photo && a.pic().is_some_and(|p| p.photo.is_none()) { a.pic_photo_dialog(); } else { a.pic_set(|p| p.light = k); })) }).collect()).margin(if i > 0 { 4.0 } else { 0.0 }, 0.0, 0.0, 0.0))).kid(num(v, "Brightness", "pic power", "%").margin(6.0, 0.0, 0.0, 0.0));
    if pic.light == Light::Own {
        let (i, n, now) = (a.pic_lamp(), pic.lamp_count(), pic.setup());
        let l = pic.lamp(i);
        e = e.kid(label(t, "Lamps to begin with")).kid(seg_words(t, "lamps", SETUPS.iter().enumerate().map(|(k, s)| (None, s.0.to_string(), now == Some(k), act(move |a| a.pic_lamps(k)))).collect()))
            .maybe(now.map(|k| para(SETUPS[k].1, size(14.0), t.ink3).margin(5.0, 0.0, 0.0, 0.0)))
            .kid(row().min_h(30.0).gap(8.0).justify(Put::Between).margin(8.0, 0.0, 0.0, 0.0).kid(line(if n > 1 { "Your lamps" } else { "Your lamp" }, small(), t.ink2)).maybe((n < Pic::LAMPS).then(|| link(t, "Add a lamp", act(App::pic_lamp_new)))));
        if n > 1 { e = e.kid(seg_words(t, "lamp", (0..n).map(|k| (None, if n > 4 { format!("{}", k + 1) } else { format!("Lamp {}", k + 1) }, k == i, act(move |a| { if let Some(p) = &mut a.page { p.lamp = k; } a.dirty = true; }))).collect()).margin(0.0, 0.0, 4.0, 0.0)); }
        e = e.kid(num(v, "Around the part", "pic turn", "")).kid(num(v, "Height", "pic up", ""));
        if i > 0 { e = e.kid(num(v, "Strength", "pic strong", "%").tip("Strength", "", "Against lamp 1. Brightness above changes all of them")); }
        e = e.kid(label(t, "Shadows")).kid(choose(t, "wide", &[(0.3, "Hard"), (1.0, "Soft"), (2.4, "Very soft")], l.wide, move |p, k| p.alter_lamp(i, |l| l.wide = k)))
            .kid(label(t, "Shape of the lamp")).kid(choose(t, "tall", &[(1.0, "Square"), (4.8, "Upright"), (0.2, "Lying")], l.tall, move |p, k| p.alter_lamp(i, |l| l.tall = k)))
            .kid(label(t, "Colour of the light")).kid(choose(t, "warm", &[(3400.0, "Warm"), (5600.0, "White"), (8500.0, "Cool")], if l.tone.is_some() { 0.0 } else { l.warm }, move |p, k| p.alter_lamp(i, |l| (l.warm, l.tone) = (k, None))))
            .kid(dots(t, "glow", &GLOWS, l.tone, move |p, c| p.alter_lamp(i, |l| l.tone = Some(c))));
        if i > 0 { e = e.kid(row().min_h(34.0).kid(link(t, "Delete this lamp", act(App::pic_lamp_drop)))); }
        e = e.kid(label(t, "Light from everywhere")).kid(choose(t, "fill", &[(0.0, "None"), (6.0, "Little"), (20.0, "Normal")], pic.fill, |p, k| p.fill = k));
    }
    if pic.light == Light::Studio { e = e.kid(row().min_h(34.0).kid(link(t, "Place the lamps yourself", act(|a| a.pic_lamps(2))))); }
    if let Some(f) = pic.photo.as_ref().filter(|_| pic.light == Light::Photo) {
        e = e.kid(num(v, "Around the part", "pic turn", ""))
            .kid(row().min_h(34.0).gap(10.0).kid(line(f.name.clone(), body(), t.ink2).grow(1.0).tip(&f.name, "", "")).kid(link(t, "Choose another", act(|a| a.pic_photo_dialog()))))
            .kid(para("Any photo works. One of all directions (360°) gives the truest light and reflections.", size(14.0), t.ink3).margin(4.0, 0.0, 0.0, 0.0));
    }
    l.push(e);
    let mut e = section(t, false).kid(head(t, "Surface"));
    // what is there keeps its colour; to cover it is a choice of its own, and one sees before what it does
    if a.pic_mixed() {
        let n = a.pic_keepers();
        if n > 0 { e = e.kid(para(format!("{} own colour or material.", count(n, "body keeps its", "bodies keep their")), size(14.0), t.ink3).margin(0.0, 0.0, 2.0, 0.0)); }
        let (w, h) = (96.0, 96.0 * CELL.1 as f32 / CELL.0 as f32);
        e = e.kid(row().id("replace-all").pad(8.0, 6.0).margin(0.0, -8.0, 6.0, -8.0).gap(12.0).round(R2).cursor(Cursor::Hand).hover(t.hover).press(t.press).click(act(App::pic_replace)).kid(small_picture(t, p.has(ALL_CELL), ALL_CELL).size(w, h)).kid(para("Replace all colours", body(), t.ink).grow(1.0)).tip("Replace all colours", "", "The surface goes on everything, as the small picture shows. Undo brings the colours back"));
    } else if a.pic_covers() { e = e.kid(row().min_h(34.0).kid(link(t, "Bring their own colours back", act(App::pic_give_back)))); }
    e = e.kid(surfaces(v, now, &sheet("As the part is")));
    if pic.coat.is_some_and(|c| c.skin.bath()) || pic.bodies.values().any(|c| c.skin.bath()) { let on = pic.bare; e = e.kid(switch(t, "Keep the bores bare", on, act(move |a| a.pic_set(|p| p.bare = !on))).margin(6.0, 0.0, 0.0, 0.0).tip("Keep the bores bare", "", "Bearings and screws need the exact size, so a workshop covers these places before the bath")); }
    if !pic.faces.is_empty() || !pic.bodies.is_empty() { let n = pic.faces.len() + pic.bodies.len(); e = e.kid(row().min_h(30.0).gap(8.0).justify(Put::Between).margin(4.0, 0.0, 0.0, 0.0).kid(line(count(n, "place has its own", "places have their own"), size(14.0), t.ink3)).kid(link(t, "Clear", act(|a| a.pic_set(|p| { p.faces.clear(); p.bodies.clear(); }))))); }
    l.push(e.kid(para(if w.asm.is_some() { "Click a part to give it its own." } else { "Click a face to give it its own." }, size(14.0), t.ink3).margin(5.0, 0.0, 0.0, 0.0)));
    l.push(labels(v, pic));
    let mut e = section(t, false).kid(head(t, "Ground")).kid(choose(t, "ground", &GROUNDS.map(|l| (l.0, l.1)), pic.ground, |p, k| p.ground = k));
    if pic.ground == Ground::Color { e = e.kid(dots(t, "paint", &PAINTS, Some(pic.paint), |p, c| p.paint = c)); }
    // white paper and nothing at all have no surface
    if !pic.see_through() && !pic.paper() { e = e.kid(label(t, "It mirrors")).kid(choose(t, "shine", &[(None, "As usual"), (Some(0.0), "Not"), (Some(60.0), "A little"), (Some(95.0), "Clearly")], pic.shine, |p, k| p.shine = k)); }
    l.push(e);
    let near = |k: f64| { let v = p.size * k; if v < 10.0 { v.round().max(1.0) } else { (v / 5.0).round() * 5.0 } };
    let (little, strong) = (near(0.36), near(0.11));
    let mut e = section(t, false).kid(head(t, "Lens")).kid(choose(t, "lens", &[(28.0, "Wide"), (50.0, "Normal"), (100.0, "Long")], pic.lens, |p, k| p.lens = k)).kid(num(v, "Focal length", "pic lens", "mm").margin(6.0, 0.0, 0.0, 0.0))
        .kid(label(t, "Blur behind and in front")).kid(choose(t, "blur", &[(0.0, "Off"), (little, "Little"), (strong, "Strong")], pic.deep, |p, k| p.deep = k));
    if pic.deep > 0.0 { e = e.kid(num(v, "Stays sharp", "pic deep", "mm").margin(6.0, 0.0, 0.0, 0.0)).kid(row().min_h(30.0).gap(8.0).justify(Put::Between).kid(line(if pic.sharp.is_some() { "Around your point" } else { "Around the middle" }, size(14.0), t.ink3)).kid(link(t, "Choose the point", act(|a| if a.page().is_some_and(|p| p.hand != Some(Hand::Sharp)) { a.pic_hand(Hand::Sharp); })))); }
    l.push(e);
    let mut e = section(t, false).kid(head(t, "Size")).kid(seg(t, "size", true, [(Size::Screen, "Screen"), (Size::Square, "Square"), (Size::A4, "A4"), (Size::Own, "Own")].into_iter().map(|(k, n)| (None, n.to_string(), k == pic.size, act(move |a| a.pic_set(|p| { if k == Size::Own { (p.w, p.h) = p.points(); p.upright = false; } p.size = k; })))).collect()));
    let film = (pic.film > 0).then(|| app_picture::film::size(pic).0);
    let (pw, ph) = film.unwrap_or_else(|| pic.points());
    e = match pic.size { Size::Own => e.kid(num(v, "Width", "pic w", "points").margin(6.0, 0.0, 0.0, 0.0)).kid(num(v, "Height", "pic h", "points")), _ => e.kid(kv(t, if film.is_some() { "Points of the video" } else if pic.size == Size::A4 { "Points, 300 per inch" } else { "Points" }, value(t, format!("{pw} × {ph}"))).margin(4.0, 0.0, 0.0, 0.0)) };
    if matches!(pic.size, Size::Screen | Size::A4) { let on = pic.upright; e = e.kid(switch(t, "Upright", on, act(move |a| a.pic_set(|p| p.upright = !on)))); }
    l.push(e);
    let (clean, clear, film) = (pic.clean, pic.clear, pic.film);
    let mut e = section(t, false).kid(head(t, "File"))
        .maybe((film > 0 && pic.reel.style == Some(app_doc::reel::Style::Turntable)).then(|| col().kid(label(t, "One turn takes")).kid(choose(t, "turn", &[(4, "4 s"), (6, "6 s"), (10, "10 s")], film, |p, k| p.film = k))))
        .kid(label(t, "Quality")).kid(choose(t, "samples", &[(64, "Draft"), (256, "Good"), (1024, "Best")], pic.samples, |p, k| p.samples = k))
        .kid(switch(t, "Remove noise", clean, act(move |a| a.pic_set(|p| p.clean = !clean))).margin(6.0, 0.0, 0.0, 0.0));
    if film > 0 && pic.size == Size::Own { let ((w, h), _) = app_picture::film::size(pic); e = e.kid(kv(t, "Points of the video", value(t, format!("{w} × {h}")))); }
    if pic.ground != Ground::None && film == 0 { e = e.kid(switch(t, "Nothing behind it", clear, act(move |a| a.pic_set(|p| p.clear = !clear))).tip("Nothing behind it", "", "The file is see-through beside the part, to lay it on a page of any colour")); }
    if let Some(s) = about(a, pic).filter(|_| film == 0) { e = e.kid(para(s, size(14.0), t.ink3).margin(4.0, 0.0, 0.0, 0.0)); }
    l.push(e);
    let foot = match &a.saving {
        Some(s) => {
            let phase = s.phase();
            let share = (phase == Phase::Light).then(|| s.far.map_or_else(|| s.progress.as_ref().map_or(0.0, |g| g.samples as f32 / g.of.max(1) as f32), |f| f.share));
            let left = s.far.map_or_else(|| s.progress.as_ref().and_then(|g| g.left), |f| f.left);
            let say = match phase {
                Phase::Ready => "Getting ready",
                Phase::Light => "Saving",
                Phase::Noise => "Taking the noise out",
                Phase::Film => "Putting the film together",
                Phase::Write => "Writing the file",
            };
            // below the line and always there, so that nothing jumps
            let time = if phase == Phase::Light { left.map(|d| format!("{} left", lasts(d))) } else { took(a.been("save")) };
            // what is written already cannot be stopped any more
            let stop = (phase != Phase::Write).then(|| btn(t, None, "Stop", Look::Plain, act(|a| a.pic_stop_saving())));
            col().kid(row().gap(10.0).kid(col().grow(1.0).gap(6.0).kid(line(say, mid(), t.ink)).kid(line_of(a, t, share, share.is_none())).kid(line(time.unwrap_or_else(|| " ".into()), small(), t.ink2))).maybe(stop))
        }
        None => col().gap(10.0).kid(seg_words(t, "file", [(false, "Picture"), (true, "Video")].into_iter().map(|(k, n)| (None, n.to_string(), k == (film > 0), act(move |a| if a.pic().is_some_and(|p| (p.film > 0) != k) { a.reel_kind(k); }))).collect()))
            .maybe(a.reel_long().filter(|_| film > 0).map(|s| kv(t, "The video", value(t, s))))
            .maybe(about(a, pic).filter(|_| film > 0).map(|s| para(s, size(14.0), t.ink3))).kid(row().kid(btn(t, Some("image"), if film > 0 { "Save video" } else { "Save picture" }, Look::Main, act(|a| a.pic_save())).grow(1.0))),
    };
    frame(t, "pic", l, Some(foot))
}
/// How long a file will take, in words.
fn about(a: &App, pic: &Pic) -> Option<String> {
    let s = a.pic_takes()?;
    // empty places get less work, and how much less is known for the usual quality only
    let word = if pic.film == 0 && pic.samples != 256 { "at most" } else { "about" };
    let by = if matches!(app_picture::card_state(), app_picture::CardState::Ready(_)) { "your graphics card" } else { "this computer" };
    let also = if pic.film == 0 { "" } else if s > 3600.0 && pic.samples > 64 { " You can go on working meanwhile. With the quality Draft it is much quicker." } else { " You can go on working meanwhile." };
    Some(format!("Takes {word} {} on {by}.{also}", lasts(std::time::Duration::from_secs_f64(s.clamp(1.0, 1e6)))))
}

// ---- the strip and the stage ----
pub fn strip(v: &V<'_>, r: El, tool: &dyn Fn(&'static str, String, bool, Act) -> El, rule: &dyn Fn() -> El) -> El {
    let Some(p) = v.a.page() else { return r };
    r.kid(tool("left", (if v.a.asm().is_some() { "Back to the assembly" } else { "Back to the part" }).into(), false, act(|a| a.close_picture())).id("pic-back").tip("Back", "Esc", "Everything stays as you chose it")).kid(rule())
        .kid(tool(if p.paused { "play" } else { "pause" }, if p.paused { "Go on" } else { "Pause" }.into(), p.paused, act(|a| a.pic_pause())).tip(if p.paused { "Go on" } else { "Pause" }, "P", "The picture gets finer by itself for as long as nothing changes")).kid(rule())
        .kid(tool("sun", "Place the shine".into(), p.hand == Some(Hand::Shine), act(|a| a.pic_hand(Hand::Shine))).tip("Place the shine", "L", "Click where the light should shine on the part, the chosen lamp goes to the right place"))
        .kid(tool("concentric", "Sharp point".into(), p.hand == Some(Hand::Sharp), act(|a| a.pic_hand(Hand::Sharp))).tip("Sharp point", "B", "Click what should be sharp, the rest gets softer")).kid(rule())
        .maybe(v.a.asm().is_none().then(|| tool("script", "Script".into(), p.script, act(|a| { let on = a.as_script(); a.show_script(!on); })).tip("Script", "", "What you chose here as text. A line typed there changes it, too.")))
        .kid(tool("info", "How to".into(), p.guide.is_some(), act(|a| a.pic_guide(None))).tip("How to", "", "Make a picture or a product video, step by step"))
}

pub fn stage(v: &mut V<'_>, w: &Work) -> El {
    let (a, t) = (v.a, v.t);
    let room = a.stage();
    let (Some(p), Some(pic), Some(f)) = (a.page(), a.pic(), a.pic_frame()) else { return stack() };
    let (has, clear) = (p.photo.is_some(), pic.see_through());
    let at = |e: El, r: Rect| e.abs(Some(r.x - room.x), Some(r.y - room.y), None, None).size(r.w, r.h);
    let picture = draw(move |b, n| {
        if !has { b.fill(n.r, 0.0, t.well); return; }
        if clear { let (light, dark) = if t.dark { (rgba(70, 72, 76, 1.0), rgba(56, 58, 62, 1.0)) } else { (rgba(255, 255, 255, 1.0), rgba(228, 230, 233, 1.0)) }; b.fill(n.r, 0.0, light); let k = 12.0; let (nx, ny) = ((n.r.w / k).ceil() as i32, (n.r.h / k).ceil() as i32); for y in 0..ny { for x in (y % 2..nx).step_by(2) { b.fill(rect(n.r.x + x as f32 * k, n.r.y + y as f32 * k, k, k).meet(n.r), 0.0, dark); } } }
        b.photo(n.r, 0.0);
    });
    let mut e = stack().kid(row().cover().fill(t.stage)).kid(at(picture, f).through()).kid(at(row().rim(1.0, t.ink3.fade(0.75)), f).through());
    // the face under the pointer and the one that is picked
    let line_of = |body: usize, face: usize| -> Vec<Vec<app_ui::geom::Pt>> { w.shown.get(body).map_or(vec![], |s| s.seen.mesh.edges.iter().filter(|e| e.faces.contains(&(face as u32))).map(|e| e.pts.iter().map(|q| { let q = w.seen_at(*q); app_ui::geom::pt(q.x - f.x, q.y - f.y) }).collect()).collect()) };
    let parted = p.parted();
    let hot = if parted || w.flight.is_some() || a.grab.is_some_and(|g| g.moved) { vec![] } else { w.hot.as_ref().and_then(|h| Some(line_of(h.body, h.face?))).unwrap_or_default() };
    let around = || if parted { vec![] } else { crate::asm::film::rim(w).into_iter().map(|l| l.into_iter().map(|q| app_ui::geom::pt(q.x - f.x, q.y - f.y)).collect()).collect() };
    let on = a.pic_face().and_then(|(q, _)| w.find_face(&q)).map_or_else(around, |(b, i)| line_of(b, i));
    e = e.kid(at(stack().clip().kid(draw(move |b, n| { for (l, k, c) in [(&hot, 1.5, t.blue.fade(0.55)), (&on, 2.0, t.blue)] { for q in l { let q: Vec<_> = q.iter().map(|p| *p + app_ui::geom::pt(n.r.x, n.r.y)).collect(); b.lines(&q, k, c); } } }).cover()), f).through());
    let (pw, ph) = if pic.film > 0 { app_picture::film::size(pic).0 } else { pic.points() };
    e = e.kid(text(format!("{pw} × {ph}"), body().even()).ink(t.ink2).abs(Some(f.x - room.x + 1.0), Some(f.y - room.y - 25.0), None, None).through());
    // below it: how far it is
    let (share, left, right) = far(a);
    let open = p.why.is_none() && !a.stuck() && !p.paused && a.saving.is_none() && open_end(p.progress.as_ref()).is_some();
    let y = f.bottom() - room.y;
    let run = if open { bar(a, None, true, rgba(0, 0, 0, 0.0), t.blue) } else { draw(move |b, k| { b.fill(rect(k.r.x, k.r.y, k.r.w * share, 3.0), 0.0, t.blue); }) };
    e.kid(run.abs(Some(f.x - room.x), Some(y), None, None).size(f.w, 3.0).through())
        .kid(row().abs(Some(f.x - room.x + 1.0), Some(y + 8.0), None, None).w(f.w - 2.0).gap(12.0).through().kid(text(left, small().even()).ink(t.ink2)).kid(gap()).kid(text(right, small().even()).ink(t.ink2)))
        .maybe(p.why.as_ref().map(|s| col().abs(Some(f.x - room.x + 16.0), Some(f.y - room.y + 16.0), None, None).w((f.w - 32.0).min(360.0)).round(R2).floats(t).kid(note(t, Mood::Bad, &format!("The picture cannot be made: {s}"), vec![]))))
}
/// How much is done, what is there, and what comes.
fn far(a: &App) -> (f32, String, String) {
    let Some(p) = a.page() else { return (0.0, String::new(), String::new()) };
    // nothing is made for a clip
    if p.reel.on && p.reel.frame.as_ref().is_some_and(|f| f.show.is_some()) { return (0.0, String::new(), String::new()); }
    if a.stuck() { return (0.0, "The part has no finished shape yet".into(), String::new()); }
    let been = so_far(a.been("page"));
    let Some(g) = p.progress.as_ref().filter(|g| g.samples > 0) else { return (0.0, format!("Getting ready{been}"), String::new()) };
    let done = g.activity == Activity::Finished;
    let share = if done { 1.0 } else { ((1.0 + g.samples as f32).ln() / (1.0 + g.of.max(1) as f32).ln()).min(0.97) };
    let said = if done { "Finished".into() } else if a.saving.is_some() { "Waits for the file".into() } else if p.paused { "Paused".into() } else if g.activity == Activity::Cleaning { format!("Taking the noise out{been}") } else { g.left.map_or(String::new(), |d| format!("finished in about {}", lasts(d))) };
    (share, format!("{}, {}", count(g.samples as usize, "pass", "passes"), lasts(g.elapsed)), said)
}
pub fn hint(a: &App) -> String {
    match a.page().and_then(|p| p.hand) {
        Some(Hand::Label) => "**Click** where the logo belongs, or **drag** it over the part. **Esc** leaves it".into(),
        Some(Hand::Shine) => "**Click** where the light should shine, or **drag** it over the part. **Esc** leaves it".into(),
        Some(Hand::Sharp) => "**Click** what should be sharp. **Esc** leaves it".into(),
        None if a.pic_face().is_some() => "**Click** a surface on the right, **click** another face to go on there".into(),
        None if a.asm().is_some() => "**Drag** to turn, **wheel** to zoom, **click** a part to give it its own surface".into(),
        None => "**Drag** to turn, **wheel** to zoom, **click** a face to give it its own surface".into(),
    }
}
