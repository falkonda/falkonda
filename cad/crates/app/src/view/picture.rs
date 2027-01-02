//! The page for pictures: ready looks and views on the left, light and surfaces on the right, the picture in the middle.
use ecad_say::{Name, Said, Word, say};
use super::V;
use super::right::{COLORS, frame, title};
use crate::app::*;
use crate::going::{Phase, bar, line_of, open_end, took};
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
    let tile = |id: u64, cell: usize, name: Said, on: bool, does: Act| {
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
                looks = looks.kid(tile(key(("kind", k)), look_cell(k, 0), Said::known(kind.name), on, act(move |a| a.pic_kind_open(Some(k)))));
            }
            top.kid(line(say!("Ready looks"), size(14.0).weight(600), t.ink2))
        }
        Some(k) => {
            for (i, l) in KINDS[k].looks.iter().enumerate() {
                let n = look_cell(k, i);
                looks = looks.kid(tile(key(("ready", n)), n, Said::known(l.name), l.seen(pic), act(move |a| a.pic_ready(n))).tip(Word(l.name), "", Word(l.say)));
            }
            top.kid(line(Word(KINDS[k].name), size(14.0).weight(600), t.ink2).grow(1.0)).kid(link(t, say!("All categories"), act(|a| a.pic_kind_open(None))))
        }
    };
    let mut views = row().wrap().pad(8.0, 0.0);
    for i in 0..VIEWS.len() + pic.kept.len() {
        let own = i.checked_sub(VIEWS.len());
        let name = own.map_or_else(|| VIEWS[i].0.clone(), |k| say!("Kept {}", k + 1));
        let e = col().id(("view", i)).w(wide).pad(8.0, 6.0).gap(4.0).round(R2).cursor(Cursor::Hand).hover(t.hover).press(t.press).click(act(move |a| a.pic_view(i)))
            .kid(small_picture(t, p.has(VIEW_CELLS + i), VIEW_CELLS + i).h(tall)).kid(line(name, body(), t.ink));
        views = views.kid(stack().w(wide).kid(e).maybe(own.map(|k| ib_of(t, "trash", 24.0, 15.0, false, act(move |a| a.pic_drop(k))).fill(t.float).abs(None, Some(10.0), Some(12.0), None).tip(say!("Delete this view"), "", ""))));
    }
    col().id("left").scroll().pads(0.0, 0.0, 16.0, 0.0)
        .maybe(p.guide.map(|i| crate::guide::beside(v, i)))
        .maybe((pic.film > 0).then(|| super::reel::ready(v)))
        .kid(top)
        .kid(looks)
        .kid(row().h(1.0).margin(12.0, 0.0, 0.0, 0.0).fill(t.line2))
        .kid(row().min_h(40.0).pads(8.0, 16.0, 4.0, 16.0).gap(8.0).kid(line(say!("Views"), size(14.0).weight(600), t.ink2).grow(1.0)).kid(link(t, say!("Keep this view"), act(|a| a.pic_keep()))))
        .kid(views)
}

// ---- right ----
const LIGHTS: [(Light, Said, Said); 6] = [(Light::Box, say!("Box", as "light"), say!("soft box light")), (Light::Studio, say!("Studio"), say!("studio light")), (Light::Window, say!("Window"), say!("light from a window")), (Light::Evening, say!("Sun"), say!("low evening sun")), (Light::Own, say!("Own"), say!("your own light")), (Light::Photo, say!("Photo"), say!("the light of a photo"))];
/// The lamps of [`Pic::SETUPS`].
const SETUPS: [(Said, Said); Pic::SETUPS.len()] = [(say!("One"), say!("One soft lamp from the front.")), (say!("Three"), say!("A main lamp, a weak one against the shadows, and one from behind.")), (say!("Edges"), say!("Two strips from behind draw the edges. Best on a dark ground.")), (say!("Above"), say!("A large lamp above and a weak one on each side, for flat things."))];
const GROUNDS: [(Ground, Said, Said); 5] = [(Ground::White, say!("White"), say!("on white")), (Ground::Grey, say!("Grey"), say!("on grey")), (Ground::Dark, say!("Dark"), say!("on dark")), (Ground::Color, say!("Colour"), say!("on a colour")), (Ground::None, say!("None"), say!("without a ground"))];
const GROUPS: [(Said, &[Skin]); 7] = [(say!("Aluminium"), &[Skin::Raw, Skin::Blasted, Skin::Brushed, Skin::Polished]), (say!("Anodised aluminium"), &[Skin::Black, Skin::Blue, Skin::Orange, Skin::Natural]), (say!("Steel and iron"), &[Skin::Steel, Skin::Oxide, Skin::Zinc, Skin::Iron]), (say!("Other metals"), &[Skin::Brass, Skin::Copper, Skin::Bronze, Skin::Titanium, Skin::Gold, Skin::Chrome]), (say!("Plastic and paint"), &[Skin::Matte, Skin::Glossy, Skin::Printed, Skin::Clear, Skin::Paint, Skin::Powder]), (say!("Rubber, glass, wood"), &[Skin::Rubber, Skin::Glass, Skin::Frosted, Skin::Oak, Skin::Walnut]), (say!("Carbon, leather, fabric"), &[Skin::Carbon, Skin::Leather, Skin::Fabric])];

/// Below its ball.
fn called(s: Skin) -> Said {
    match s {
        Skin::Raw => say!("Raw"), Skin::Blasted => say!("Blasted"), Skin::Brushed => say!("Brushed"), Skin::Polished => say!("Polished"), Skin::Black => say!("Black"), Skin::Blue => say!("Blue"), Skin::Orange => say!("Orange"), Skin::Natural => say!("Natural"),
        Skin::Steel => say!("Steel"), Skin::Oxide => say!("Blackened"), Skin::Brass => say!("Brass"), Skin::Copper => say!("Copper"), Skin::Matte => say!("Matte"), Skin::Glossy => say!("Glossy"), Skin::Printed => say!("Printed"), Skin::Clear => say!("Clear"),
        Skin::Bronze => say!("Bronze"), Skin::Titanium => say!("Titanium"), Skin::Gold => say!("Gold"), Skin::Chrome => say!("Chrome"), Skin::Zinc => say!("Zinc"), Skin::Iron => say!("Cast iron"), Skin::Rubber => say!("Rubber"), Skin::Glass => say!("Glass"), Skin::Frosted => say!("Frosted"), Skin::Oak => say!("Oak"), Skin::Walnut => say!("Walnut"), Skin::Paint => say!("Paint"), Skin::Powder => say!("Powder"), Skin::Carbon => say!("Carbon"), Skin::Leather => say!("Leather"), Skin::Fabric => say!("Fabric"),
    }
}
pub fn full_name(c: Coat) -> Said { let skin = Said::known(c.skin.says()); if c.skin.tinted() { say!("{} {skin}", Said::known(c.tint.called())) } else { skin }.large() }

fn choose<K: PartialEq + Copy + 'static>(t: T, id: &'static str, list: &[(K, ecad_say::Said)], now: K, set: impl Fn(&mut Pic, K) + Copy + 'static) -> El {
    seg_words(t, id, list.iter().map(|(k, n)| { let k = *k; (None, n.clone(), k == now, act(move |a| a.pic_set(|p| set(p, k)))) }).collect())
}
/// Colours to choose from, as round dots.
fn dots(t: T, id: &'static str, list: &[(&'static str, u32)], now: Option<[f64; 3]>, set: impl Fn(&mut Pic, [f64; 3]) + Copy + 'static) -> El {
    let mut r = row().wrap().gap(8.0).margin(8.0, 0.0, 2.0, 0.0);
    for (name, n) in list {
        let Some(c) = app_picture::looks::color(name) else { continue };
        let b = row().id((id, *n)).size(26.0, 26.0).round(13.0).fill(Color([c[0] as f32, c[1] as f32, c[2] as f32, 1.0])).rim(1.0, t.edge()).cursor(Cursor::Hand).click(act(move |a| a.pic_set(|p| set(p, c)))).tip(Said::known(*name).large(), "", "");
        r = r.kid(if now == Some(c) { b.ring(2.0, t.blue) } else { b.hover_ring(1.5, t.line) });
    }
    r
}
fn num(v: &V<'_>, name: impl ecad_say::Say, k: &'static str, unit: impl ecad_say::Say) -> El { row().min_h(34.0).gap(10.0).justify(Put::Between).kid(line(name, body(), v.t.ink2)).kid(row().gap(5.0).kid(v.a.num(N::Own(k), "panel", How::Plain)).maybe((!unit.english().is_empty()).then(|| text(unit, body()).ink(v.t.ink3)))) }

/// What a list of appearances is for: what it is called to have none, whether plain colours are among them, and what a click does.
#[derive(Clone)]
pub struct Sheet { pub plain: Said, pub paints: bool, /** The material below: the finishes that it really gets stand first. */ pub fits: Option<&'static Material>, pub set: fn(&mut App, Option<Wear>) }
pub fn surfaces(v: &V<'_>, worn: Option<Wear>, s: &Sheet) -> El {
    let (t, set, plain) = (v.t, s.set, &s.plain);
    let now = match worn { Some(Wear::Coat(c)) => Some(c), _ => None };
    let as_is = row().id("as-is").min_h(34.0).pad(9.0, 0.0).margin(0.0, -9.0, 0.0, -9.0).gap(9.0).round(R2).cursor(Cursor::Hand).click(act(move |a| set(a, None))).kid(icon("material", 19.0)).kid(text(plain, if worn.is_none() { bold() } else { body() }).grow(1.0)).maybe(worn.is_none().then(|| icon("check", 18.0)));
    let mut e = col().maybe((!plain.is_empty()).then(|| if worn.is_none() { as_is.fill(t.blue_soft).ink(t.blue_ink) } else { as_is.hover(t.hover).ink(t.ink) }));
    // the colours of the surface that is on, or plain ones
    let tints = |id: &'static str, c: Coat| {
        let mut r = row().wrap().gap(8.0).margin(4.0, 0.0, 4.0, 0.0);
        for q in Tint::ALL {
            let [x, y, z] = app_picture::skin::tint(q).map(|v| (if v <= 0.003_130_8 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 }) as f32);
            let b = row().id((id, q)).size(24.0, 24.0).round(12.0).fill(Color([x, y, z, 1.0])).rim(1.0, t.edge()).cursor(Cursor::Hand).click(act(move |a| set(a, Some(Wear::Coat(Coat { skin: c.skin, tint: q }))))).tip(Said::known(q.called()).large(), "", "");
            r = r.kid(if q == c.tint { b.ring(2.0, t.blue) } else { b.hover_ring(1.5, t.line) });
        }
        r
    };
    let tinted = now.filter(|c| c.skin.tinted());
    if let Some(c) = tinted.filter(|_| s.paints) { e = e.kid(label(t, say!("Colour"))).kid(tints("tint-top", c)); }
    else if s.paints {
        // one that came with a file is not lost by looking at the others
        let other = worn.filter(|w| matches!(w, Wear::Paint(c) if !COLORS.iter().any(|k| k.1 == app_doc::pic::hex(*c))));
        let mut r = row().wrap().gap(8.0).margin(2.0, 0.0, 4.0, 0.0);
        for (i, w) in COLORS.iter().filter_map(|k| app_doc::pic::rgb(k.1).map(Wear::Paint)).chain(other).enumerate() {
            let b = row().id(("color", i)).size(24.0, 24.0).round(12.0).fill(crate::wear::dot(w)).rim(1.0, t.edge()).cursor(Cursor::Hand).click(act(move |a| set(a, Some(w)))).tip(&crate::wear::name(w), "", "");
            r = r.kid(if worn == Some(w) { b.ring(2.0, t.blue) } else { b.hover_ring(1.5, t.line) });
        }
        e = e.kid(label(t, say!("Colour"))).kid(r);
    }
    let tint = now.map_or(Tint::Orange, |c| c.tint);
    let real: &[Skin] = s.fits.map_or(&[], Material::fits);
    let part = |yes: bool| GROUPS.iter().map(|(n, l)| (None, n.clone(), l.iter().copied().filter(|s| real.contains(s) == yes).collect::<Vec<_>>())).filter(|g| !g.2.is_empty()).collect::<Vec<(Option<Said>, Said, Vec<Skin>)>>();
    let mut groups = part(true);
    if let (Some(m), Some(g)) = (s.fits, groups.first_mut()) { g.0 = Some(say!("Finishes of {}", m.name)); }
    let n = groups.len();
    groups.extend(part(false));
    if s.fits.is_some() && let Some(g) = groups.get_mut(n) { g.0 = Some(say!("Only for the look")); }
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
    let mut e = section(t, false).kid(row().min_h(32.0).gap(8.0).justify(Put::Between).kid(line(say!("Logos and labels"), size(14.0).weight(600), t.ink2)).kid(link(t, say!("Add a logo"), act(App::pic_label_dialog))));
    if pic.labels.is_empty() { return e.kid(para(say!("A PNG or JPG of yours, printed on the part. White paper around it goes away."), size(14.0), t.ink3)); }
    for (i, l) in pic.labels.iter().enumerate() {
        let on = open == Some(i);
        let r = row().id(("label", i)).min_h(32.0).pad(9.0, 0.0).margin(0.0, -9.0, 0.0, -9.0).gap(9.0).round(R2).cursor(Cursor::Hand).click(act(move |a| a.pic_label_open((!on).then_some(i)))).kid(icon("image", 18.0)).kid(line(Name(&l.art.name), if on { bold() } else { body() }, if on { t.blue_ink } else { t.ink }).grow(1.0));
        e = e.kid(if on { r.fill(t.blue_soft).ink(t.blue_ink) } else { r.hover(t.hover).ink(t.ink) });
        if !on { continue; }
        let places = a.page().is_some_and(|p| p.hand == Some(Hand::Label));
        e = e.kid(btn(t, None, if places { say!("Click the part now") } else { say!("Put it elsewhere") }, Look::Plain, act(|a| a.pic_hand(Hand::Label))).margin(6.0, 0.0, 4.0, 0.0))
            .kid(num(v, say!("Width"), "pic label wide", "mm")).kid(num(v, say!("Turned by"), "pic label turn", ""))
            .kid(choose(t, "ink", &[(Ink::Print, say!("Print")), (Ink::Gloss, say!("Glossy")), (Ink::Foil, say!("Metal foil"))], l.ink, move |p, k| if let Some(l) = p.labels.get_mut(i) { l.ink = k; }).margin(4.0, 0.0, 0.0, 0.0))
            .kid(row().min_h(34.0).kid(link(t, say!("Delete this logo"), act(App::pic_label_drop))));
    }
    e
}

fn music(v: &V<'_>, pic: &Pic) -> El {
    let t = v.t;
    let own = pic.music.is_some();
    let e = section(t, false).kid(row().min_h(32.0).gap(8.0).justify(Put::Between).kid(line(say!("Music"), size(14.0).weight(600), t.ink2)).kid(link(t, if own { say!("Take another") } else { say!("Add your music") }, act(App::pic_music_dialog))));
    let Some(m) = &pic.music else { return e.kid(para(say!("Your own music plays under the video. It steps back while somebody speaks."), size(14.0), t.ink3)) };
    e.kid(kv(t, Name(&m.name), value(t, Said::name(format!("{}:{:02}", m.ms / 60_000, m.ms / 1000 % 60))))).kid(num(v, say!("Loudness"), "pic loud", "%"))
        .kid(para(say!("It fades out at the end, and begins again if it is shorter."), size(14.0), t.ink3).margin(4.0, 0.0, 0.0, 0.0))
        .kid(row().min_h(34.0).kid(link(t, say!("Take the music out"), act(|a| a.pic_set(|p| p.music = None)))))
}

pub fn right(v: &mut V<'_>, w: &Work) -> El {
    let (a, t) = (v.a, v.t);
    let (Some(p), Some(pic)) = (a.page(), a.pic()) else { return row() };
    let now = a.pic_wear_now();
    let sheet = |plain| Sheet { plain, paints: a.pic_paints(), fits: None, set: App::pic_wear };
    if let Some((f, b)) = a.pic_face() {
        let several = w.shown.len() > 1;
        let say = if p.whole { say!("The surface goes on the whole body") } else if pic.faces.contains_key(&f) || !pic.covers() && w.part.faces.contains_key(&f) { say!("Has a surface of its own") } else { say!("The same surface as the rest") };
        let name = if p.whole { w.body_name(b) } else { crate::about::face_name(w, &f).large() };
        let mut e = section(t, true);
        if several { let whole = p.whole; e = e.kid(seg(t, "whole", true, [(say!("This face"), false), (say!("Whole body"), true)].into_iter().map(|(n, k)| (None, n, whole == k, act(move |a| if let Some(p) = &mut a.page { p.whole = k; }))).collect()).margin(0.0, 0.0, 10.0, 0.0)); }
        let e = e.kid(surfaces(v, now, &sheet(if p.whole { say!("As the material") } else { say!("Like its body") })));
        return frame(t, "pic-face", vec![title(t, None, &name, Some(para(say, body(), t.ink2))), e], Some(row().kid(btn(t, None, say!("Done"), Look::Main, act(|a| a.pick_at(None, false))).grow(1.0))));
    }
    if let Some((name, say, pick)) = crate::asm::film::body(v) {
        let e = section(t, true).maybe(pick).kid(surfaces(v, now, &sheet(say!("As its part"))).margin(8.0, 0.0, 0.0, 0.0));
        return frame(t, "pic-face", vec![title(t, None, &name, Some(para(say, body(), t.ink2))), e], Some(row().kid(btn(t, None, say!("Done"), Look::Main, act(|a| { a.pic_let_go(); })).grow(1.0))));
    }
    let light = LIGHTS.iter().find(|l| l.0 == pic.light).map_or(Said::default(), |l| l.2.clone());
    let ground = GROUNDS.iter().find(|l| l.0 == pic.ground).map_or(Said::default(), |l| l.2.clone());
    let mut l = vec![title(t, None, now.map_or(say!("As the part is"), crate::wear::name), Some(para(say!("{} in {light}, {ground}", w.part.name), body(), t.ink2)))];
    if pic.film > 0 { l.extend(super::reel::scene(v)); l.push(music(v, pic)); }
    let mut e = section(t, pic.film == 0).kid(head(t, say!("Light")))
        // a photo has to be there first
        .kids(LIGHTS.chunks(3).enumerate().map(|(i, c)| seg_words(t, ["light", "light-more"][i], c.iter().map(|l| { let k = l.0; (None, l.1.clone(), k == pic.light, act(move |a| if k == Light::Photo && a.pic().is_some_and(|p| p.photo.is_none()) { a.pic_photo_dialog(); } else { a.pic_set(|p| p.light = k); })) }).collect()).margin(if i > 0 { 4.0 } else { 0.0 }, 0.0, 0.0, 0.0))).kid(num(v, say!("Brightness"), "pic power", "%").margin(6.0, 0.0, 0.0, 0.0));
    if pic.light == Light::Own {
        let (i, n, now) = (a.pic_lamp(), pic.lamp_count(), pic.setup());
        let l = pic.lamp(i);
        e = e.kid(label(t, say!("Lamps to begin with"))).kid(seg_words(t, "lamps", SETUPS.iter().enumerate().map(|(k, s)| (None, s.0.clone(), now == Some(k), act(move |a| a.pic_lamps(k)))).collect()))
            .maybe(now.map(|k| para(&SETUPS[k].1, size(14.0), t.ink3).margin(5.0, 0.0, 0.0, 0.0)))
            .kid(row().min_h(30.0).gap(8.0).justify(Put::Between).margin(8.0, 0.0, 0.0, 0.0).kid(line(if n > 1 { say!("Your lamps") } else { say!("Your lamp") }, small(), t.ink2)).maybe((n < Pic::LAMPS).then(|| link(t, say!("Add a lamp"), act(App::pic_lamp_new)))));
        if n > 1 { e = e.kid(seg_words(t, "lamp", (0..n).map(|k| (None, if n > 4 { Said::name((k + 1).to_string()) } else { say!("Lamp {}", k + 1) }, k == i, act(move |a| { if let Some(p) = &mut a.page { p.lamp = k; } a.dirty = true; }))).collect()).margin(0.0, 0.0, 4.0, 0.0)); }
        e = e.kid(num(v, say!("Around the part"), "pic turn", "")).kid(num(v, say!("Height"), "pic up", ""));
        if i > 0 { e = e.kid(num(v, say!("Strength"), "pic strong", "%").tip(say!("Strength"), "", say!("Against lamp 1. Brightness above changes all of them"))); }
        e = e.kid(label(t, say!("Shadows"))).kid(choose(t, "wide", &[(0.3, say!("Hard")), (1.0, say!("Soft")), (2.4, say!("Very soft"))], l.wide, move |p, k| p.alter_lamp(i, |l| l.wide = k)))
            .kid(label(t, say!("Shape of the lamp"))).kid(choose(t, "tall", &[(1.0, say!("Square")), (4.8, say!("Upright")), (0.2, say!("Lying"))], l.tall, move |p, k| p.alter_lamp(i, |l| l.tall = k)))
            .kid(label(t, say!("Colour of the light"))).kid(choose(t, "warm", &[(3400.0, say!("Warm")), (5600.0, say!("White")), (8500.0, say!("Cool"))], if l.tone.is_some() { 0.0 } else { l.warm }, move |p, k| p.alter_lamp(i, |l| (l.warm, l.tone) = (k, None))))
            .kid(dots(t, "glow", &GLOWS, l.tone, move |p, c| p.alter_lamp(i, |l| l.tone = Some(c))));
        if i > 0 { e = e.kid(row().min_h(34.0).kid(link(t, say!("Delete this lamp"), act(App::pic_lamp_drop)))); }
        e = e.kid(label(t, say!("Light from everywhere"))).kid(choose(t, "fill", &[(0.0, say!("None")), (6.0, say!("Little")), (20.0, say!("Normal"))], pic.fill, |p, k| p.fill = k));
    }
    if pic.light == Light::Studio { e = e.kid(row().min_h(34.0).kid(link(t, say!("Place the lamps yourself"), act(|a| a.pic_lamps(2))))); }
    if let Some(f) = pic.photo.as_ref().filter(|_| pic.light == Light::Photo) {
        e = e.kid(num(v, say!("Around the part"), "pic turn", ""))
            .kid(row().min_h(34.0).gap(10.0).kid(line(Name(&f.name), body(), t.ink2).grow(1.0).tip(Name(&f.name), "", "")).kid(link(t, say!("Choose another"), act(|a| a.pic_photo_dialog()))))
            .kid(para(say!("Any photo works. One of all directions (360°) gives the truest light and reflections."), size(14.0), t.ink3).margin(4.0, 0.0, 0.0, 0.0));
    }
    l.push(e);
    let mut e = section(t, false).kid(head(t, say!("Surface")));
    // what is there keeps its colour; to cover it is a choice of its own, and one sees before what it does
    if a.pic_mixed() {
        let n = a.pic_keepers();
        if n > 0 { e = e.kid(para(say!("{n} body keeps its own colour or material.|{n} bodies keep their own colour or material."), size(14.0), t.ink3).margin(0.0, 0.0, 2.0, 0.0)); }
        let (w, h) = (96.0, 96.0 * CELL.1 as f32 / CELL.0 as f32);
        e = e.kid(row().id("replace-all").pad(8.0, 6.0).margin(0.0, -8.0, 6.0, -8.0).gap(12.0).round(R2).cursor(Cursor::Hand).hover(t.hover).press(t.press).click(act(App::pic_replace)).kid(small_picture(t, p.has(ALL_CELL), ALL_CELL).size(w, h)).kid(para(say!("Replace all colours"), body(), t.ink).grow(1.0)).tip(say!("Replace all colours"), "", say!("The surface goes on everything, as the small picture shows. Undo brings the colours back")));
    } else if a.pic_covers() { e = e.kid(row().min_h(34.0).kid(link(t, say!("Bring their own colours back"), act(App::pic_give_back)))); }
    e = e.kid(surfaces(v, now, &sheet(say!("As the part is"))));
    if pic.coat.is_some_and(|c| c.skin.bath()) || pic.bodies.values().any(|c| c.skin.bath()) { let on = pic.bare; e = e.kid(switch(t, say!("Keep the bores bare"), on, act(move |a| a.pic_set(|p| p.bare = !on))).margin(6.0, 0.0, 0.0, 0.0).tip(say!("Keep the bores bare"), "", say!("Bearings and screws need the exact size, so a workshop covers these places before the bath"))); }
    if !pic.faces.is_empty() || !pic.bodies.is_empty() { let n = pic.faces.len() + pic.bodies.len(); e = e.kid(row().min_h(30.0).gap(8.0).justify(Put::Between).margin(4.0, 0.0, 0.0, 0.0).kid(line(say!("{n} place has its own|{n} places have their own"), size(14.0), t.ink3)).kid(link(t, say!("Clear"), act(|a| a.pic_set(|p| { p.faces.clear(); p.bodies.clear(); }))))); }
    l.push(e.kid(para(if w.asm.is_some() { say!("Click a part to give it its own.") } else { say!("Click a face to give it its own.") }, size(14.0), t.ink3).margin(5.0, 0.0, 0.0, 0.0)));
    l.push(labels(v, pic));
    let mut e = section(t, false).kid(head(t, say!("Ground"))).kid(choose(t, "ground", &GROUNDS.map(|l| (l.0, l.1)), pic.ground, |p, k| p.ground = k));
    if pic.ground == Ground::Color { e = e.kid(dots(t, "paint", &PAINTS, Some(pic.paint), |p, c| p.paint = c)); }
    // white paper and nothing at all have no surface
    if !pic.see_through() && !pic.paper() { e = e.kid(label(t, say!("It mirrors"))).kid(choose(t, "shine", &[(None, say!("As usual")), (Some(0.0), say!("Not")), (Some(60.0), say!("A little")), (Some(95.0), say!("Clearly"))], pic.shine, |p, k| p.shine = k)); }
    l.push(e);
    let near = |k: f64| { let v = p.size * k; if v < 10.0 { v.round().max(1.0) } else { (v / 5.0).round() * 5.0 } };
    let (little, strong) = (near(0.36), near(0.11));
    let mut e = section(t, false).kid(head(t, say!("Lens"))).kid(choose(t, "lens", &[(28.0, say!("Wide")), (50.0, say!("Normal")), (100.0, say!("Long"))], pic.lens, |p, k| p.lens = k)).kid(num(v, say!("Focal length"), "pic lens", "mm").margin(6.0, 0.0, 0.0, 0.0))
        .kid(label(t, say!("Blur behind and in front"))).kid(choose(t, "blur", &[(0.0, say!("Off")), (little, say!("Little")), (strong, say!("Strong"))], pic.deep, |p, k| p.deep = k));
    if pic.deep > 0.0 { e = e.kid(num(v, say!("Stays sharp"), "pic deep", "mm").margin(6.0, 0.0, 0.0, 0.0)).kid(row().min_h(30.0).gap(8.0).justify(Put::Between).kid(line(if pic.sharp.is_some() { say!("Around your point") } else { say!("Around the middle") }, size(14.0), t.ink3)).kid(link(t, say!("Choose the point"), act(|a| if a.page().is_some_and(|p| p.hand != Some(Hand::Sharp)) { a.pic_hand(Hand::Sharp); })))); }
    l.push(e);
    let mut e = section(t, false).kid(head(t, say!("Size"))).kid(seg(t, "size", true, [(Size::Screen, say!("Screen")), (Size::Square, say!("Square")), (Size::A4, say!("A4")), (Size::Own, say!("Own"))].into_iter().map(|(k, n)| (None, n, k == pic.size, act(move |a| a.pic_set(|p| { if k == Size::Own { (p.w, p.h) = p.points(); p.upright = false; } p.size = k; })))).collect()));
    let film = (pic.film > 0).then(|| app_picture::film::size(pic).0);
    let (pw, ph) = film.unwrap_or_else(|| pic.points());
    e = match pic.size { Size::Own => e.kid(num(v, say!("Width"), "pic w", say!("points")).margin(6.0, 0.0, 0.0, 0.0)).kid(num(v, say!("Height"), "pic h", say!("points"))), _ => e.kid(kv(t, if film.is_some() { say!("Points of the video") } else if pic.size == Size::A4 { say!("Points, 300 per inch") } else { say!("Points") }, value(t, Said::measure(format!("{pw} × {ph}")))).margin(4.0, 0.0, 0.0, 0.0)) };
    if matches!(pic.size, Size::Screen | Size::A4) { let on = pic.upright; e = e.kid(switch(t, say!("Upright"), on, act(move |a| a.pic_set(|p| p.upright = !on)))); }
    l.push(e);
    let (clean, clear, film) = (pic.clean, pic.clear, pic.film);
    let mut e = section(t, false).kid(head(t, say!("File")))
        .maybe((film > 0 && pic.reel.style == Some(app_doc::reel::Style::Turntable)).then(|| col().kid(label(t, say!("One turn takes"))).kid(choose(t, "turn", &[(4, say!("4 s")), (6, say!("6 s")), (10, say!("10 s"))], film, |p, k| p.film = k))))
        .kid(label(t, say!("Quality"))).kid(choose(t, "samples", &[(64, say!("Draft", as "quality")), (256, say!("Good")), (1024, say!("Best"))], pic.samples, |p, k| p.samples = k))
        .kid(switch(t, say!("Remove noise"), clean, act(move |a| a.pic_set(|p| p.clean = !clean))).margin(6.0, 0.0, 0.0, 0.0));
    if film > 0 && pic.size == Size::Own { let ((w, h), _) = app_picture::film::size(pic); e = e.kid(kv(t, say!("Points of the video"), value(t, Said::measure(format!("{w} × {h}"))))); }
    if pic.ground != Ground::None && film == 0 { e = e.kid(switch(t, say!("Nothing behind it"), clear, act(move |a| a.pic_set(|p| p.clear = !clear))).tip(say!("Nothing behind it"), "", say!("The file is see-through beside the part, to lay it on a page of any colour"))); }
    if let Some(s) = about(a, pic).filter(|_| film == 0) { e = e.kid(para(s, size(14.0), t.ink3).margin(4.0, 0.0, 0.0, 0.0)); }
    l.push(e);
    let foot = match &a.saving {
        Some(s) => {
            let phase = s.phase();
            let share = (phase == Phase::Light).then(|| s.far.map_or_else(|| s.progress.as_ref().map_or(0.0, |g| g.samples as f32 / g.of.max(1) as f32), |f| f.share));
            let left = s.far.map_or_else(|| s.progress.as_ref().and_then(|g| g.left), |f| f.left);
            let say = match phase {
                Phase::Ready => say!("Getting ready"),
                Phase::Light => say!("Saving", as "going on"),
                Phase::Noise => say!("Taking the noise out"),
                Phase::Film => say!("Putting the film together"),
                Phase::Write => say!("Writing the file"),
            };
            // below the line and always there, so that nothing jumps
            let time = if phase == Phase::Light { left.map(|d| say!("{} left", lasts(d))) } else { took(a.been("save")) };
            // what is written already cannot be stopped any more
            let stop = (phase != Phase::Write).then(|| btn(t, None, say!("Stop"), Look::Plain, act(|a| a.pic_stop_saving())));
            col().kid(row().gap(10.0).kid(col().grow(1.0).gap(6.0).kid(line(say, mid(), t.ink)).kid(line_of(a, t, share, share.is_none())).kid(line(time.unwrap_or_else(|| " ".into()), small(), t.ink2))).maybe(stop))
        }
        None => col().gap(10.0).kid(seg_words(t, "file", [(false, say!("Picture")), (true, say!("Video"))].into_iter().map(|(k, n)| (None, n, k == (film > 0), act(move |a| if a.pic().is_some_and(|p| (p.film > 0) != k) { a.reel_kind(k); }))).collect()))
            .maybe(a.reel_long().filter(|_| film > 0).map(|s| kv(t, say!("The video"), value(t, s))))
            .maybe(about(a, pic).filter(|_| film > 0).map(|s| para(s, size(14.0), t.ink3))).kid(row().kid(btn(t, Some("image"), if film > 0 { say!("Save video") } else { say!("Save picture") }, Look::Main, act(|a| a.pic_save())).grow(1.0))),
    };
    frame(t, "pic", l, Some(foot))
}
/// How long a file will take, in words.
fn about(a: &App, pic: &Pic) -> Option<Said> {
    let s = a.pic_takes()?;
    // empty places get less work, and how much less is known for the usual quality only
    let most = pic.film == 0 && pic.samples != 256;
    let card = matches!(app_picture::card_state(), app_picture::CardState::Ready(_));
    let also = if pic.film == 0 { Said::default() } else if s > 3600.0 && pic.samples > 64 { say!("You can go on working meanwhile. With the quality Draft it is much quicker.") } else { say!("You can go on working meanwhile.") };
    let time = lasts(std::time::Duration::from_secs_f64(s.clamp(1.0, 1e6)));
    Some(match (most, card) { (true, true) => say!("Takes at most {time} on your graphics card."), (true, false) => say!("Takes at most {time} on this computer."), (false, true) => say!("Takes about {time} on your graphics card."), (false, false) => say!("Takes about {time} on this computer.") }.then(also, " "))
}

// ---- the strip and the stage ----
pub fn strip(v: &V<'_>, r: El, tool: &dyn Fn(&'static str, Said, bool, Act) -> El, rule: &dyn Fn() -> El) -> El {
    let Some(p) = v.a.page() else { return r };
    r.kid(tool("left", if v.a.asm().is_some() { say!("Back to the assembly") } else { say!("Back to the part") }, false, act(|a| a.close_picture())).id("pic-back").tip(say!("Back"), "Esc", say!("Everything stays as you chose it"))).kid(rule())
        .kid(tool(if p.paused { "play" } else { "pause" }, if p.paused { say!("Go on") } else { say!("Pause") }, p.paused, act(|a| a.pic_pause())).tip(if p.paused { say!("Go on") } else { say!("Pause") }, "P", say!("The picture gets finer by itself for as long as nothing changes"))).kid(rule())
        .kid(tool("sun", say!("Place the shine"), p.hand == Some(Hand::Shine), act(|a| a.pic_hand(Hand::Shine))).tip(say!("Place the shine"), "L", say!("Click where the light should shine on the part, the chosen lamp goes to the right place")))
        .kid(tool("concentric", say!("Sharp point"), p.hand == Some(Hand::Sharp), act(|a| a.pic_hand(Hand::Sharp))).tip(say!("Sharp point"), "B", say!("Click what should be sharp, the rest gets softer"))).kid(rule())
        .maybe(v.a.asm().is_none().then(|| tool("script", say!("Script"), p.script, act(|a| { let on = a.as_script(); a.show_script(!on); })).tip(say!("Script"), "", say!("What you chose here as text. A line typed there changes it, too."))))
        .kid(tool("info", say!("How to"), p.guide.is_some(), act(|a| a.pic_guide(None))).tip(say!("How to"), "", say!("Make a picture or a product video, step by step")))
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
    e = e.kid(text(Said::measure(format!("{pw} × {ph}")), body().even()).ink(t.ink2).abs(Some(f.x - room.x + 1.0), Some(f.y - room.y - 25.0), None, None).through());
    // below it: how far it is
    let (share, left, right) = far(a);
    let open = p.why.is_none() && !a.stuck() && !p.paused && a.saving.is_none() && open_end(p.progress.as_ref()).is_some();
    let y = f.bottom() - room.y;
    let run = if open { bar(a, None, true, rgba(0, 0, 0, 0.0), t.blue) } else { draw(move |b, k| { b.fill(rect(k.r.x, k.r.y, k.r.w * share, 3.0), 0.0, t.blue); }) };
    e.kid(run.abs(Some(f.x - room.x), Some(y), None, None).size(f.w, 3.0).through())
        .kid(row().abs(Some(f.x - room.x + 1.0), Some(y + 8.0), None, None).w(f.w - 2.0).gap(12.0).through().kid(text(left, small().even()).ink(t.ink2)).kid(gap()).kid(text(right, small().even()).ink(t.ink2)))
        .maybe(p.why.as_ref().map(|s| col().abs(Some(f.x - room.x + 16.0), Some(f.y - room.y + 16.0), None, None).w((f.w - 32.0).min(360.0)).round(R2).floats(t).kid(note(t, Mood::Bad, say!("The picture cannot be made: {}", Word(s)), vec![]))))
}
/// How much is done, what is there, and what comes.
fn far(a: &App) -> (f32, Said, Said) {
    let Some(p) = a.page() else { return (0.0, Said::default(), Said::default()) };
    // nothing is made for a clip
    if p.reel.on && p.reel.frame.as_ref().is_some_and(|f| f.show.is_some()) { return (0.0, Said::default(), Said::default()); }
    if a.stuck() { return (0.0, say!("The part has no finished shape yet"), Said::default()); }
    let been = took(a.been("page"));
    let Some(g) = p.progress.as_ref().filter(|g| g.samples > 0) else { return (0.0, been.map_or(say!("Getting ready"), |b| say!("Getting ready, {b}")), Said::default()) };
    let done = g.activity == Activity::Finished;
    let share = if done { 1.0 } else { ((1.0 + g.samples as f32).ln() / (1.0 + g.of.max(1) as f32).ln()).min(0.97) };
    let said = if done { say!("Finished") } else if a.saving.is_some() { say!("Waits for the file") } else if p.paused { say!("Paused") } else if g.activity == Activity::Cleaning { been.map_or(say!("Taking the noise out"), |b| say!("Taking the noise out, {b}")) } else { g.left.map_or(Said::default(), |d| say!("finished in about {}", lasts(d))) };
    (share, say!("{n} pass, {time}|{n} passes, {time}", n = g.samples as usize, time = lasts(g.elapsed)), said)
}
pub fn hint(a: &App) -> Said {
    match a.page().and_then(|p| p.hand) {
        Some(Hand::Label) => say!("**Click** where the logo belongs, or **drag** it over the part. **Esc** leaves it"),
        Some(Hand::Shine) => say!("**Click** where the light should shine, or **drag** it over the part. **Esc** leaves it"),
        Some(Hand::Sharp) => say!("**Click** what should be sharp. **Esc** leaves it"),
        None if a.pic_face().is_some() => say!("**Click** a surface on the right, **click** another face to go on there"),
        None if a.asm().is_some() => say!("**Drag** to turn, **wheel** to zoom, **click** a part to give it its own surface"),
        None => say!("**Drag** to turn, **wheel** to zoom, **click** a face to give it its own surface"),
    }
}
