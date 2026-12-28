//! The page for pictures: ready looks and views on the left, light and surfaces on the right, the picture in the middle.
use super::V;
use super::right::{frame, title};
use crate::app::*;
use crate::going::{Phase, bar, line_of, open_end, so_far, took};
use crate::kit::*;
use crate::num::{How, N};
use crate::picture::{BALLS, CELL, Hand, READY, SMALL, VIEWS, ball, cell, lasts};
use crate::theme::*;
use crate::work::Work;
use app_doc::pic::{Coat, Ground, Light, Pic, Size, Skin, Tint};
use app_picture::Activity;
use app_ui::el::{Cursor, Put, col, draw, icon, row, stack, text};
use app_ui::geom::{Color, Rect, rect, rgba};

fn small_picture(t: T, there: bool, i: usize) -> El {
    draw(move |b, n| { b.fill(n.r, 5.0, t.well); if there { b.cell(n.r, 5.0, SMALL, cell(i)); } b.part(n.r, 5.0, 15, Color::NONE); }).round(5.0)
}

// ---- left ----
pub fn left(v: &mut V<'_>) -> El {
    let (a, t) = (v.a, v.t);
    let (Some(p), Some(pic)) = (a.page(), a.pic()) else { return row() };
    let mut looks = col().pad(8.0, 0.0).gap(1.0);
    for (i, r) in READY.iter().enumerate() {
        let on = r.is(pic);
        let e = row().id(("ready", i)).pads(6.0, 8.0, 6.0, 8.0).gap(11.0).round(R2).cursor(Cursor::Hand).click(act(move |a| a.pic_ready(i)))
            .kid(small_picture(t, p.has(i), i).size(72.0, 48.0).shrink(0.0)).kid(col().grow(1.0).gap(1.0).kid(line(r.name, mid(), if on { t.blue_ink } else { t.ink })).kid(para(r.say, small(), t.ink2)));
        looks = looks.kid(if on { e.fill(t.blue_soft) } else { e.hover(t.hover).press(t.press) });
    }
    let mut views = row().wrap().pad(8.0, 0.0);
    let wide = (LEFT - 16.0) / 2.0;
    for i in 0..VIEWS.len() + pic.kept.len() {
        let own = i.checked_sub(VIEWS.len());
        let name = own.map_or_else(|| VIEWS[i].0.to_string(), |k| format!("Kept {}", k + 1));
        let e = col().id(("view", i)).w(wide).pad(8.0, 6.0).gap(4.0).round(R2).cursor(Cursor::Hand).hover(t.hover).press(t.press).click(act(move |a| a.pic_view(i)))
            .kid(small_picture(t, p.has(READY.len() + i), READY.len() + i).h((wide - 16.0) * CELL.1 as f32 / CELL.0 as f32)).kid(line(name, body(), t.ink));
        views = views.kid(stack().w(wide).kid(e).maybe(own.map(|k| ib_of(t, "trash", 24.0, 15.0, false, act(move |a| a.pic_drop(k))).fill(t.float).abs(None, Some(10.0), Some(12.0), None).tip("Delete this view", "", ""))));
    }
    col().id("left").scroll().pads(0.0, 0.0, 16.0, 0.0)
        .maybe(p.guide.map(|i| crate::guide::beside(v, i)))
        .maybe((pic.film > 0).then(|| super::reel::ready(v)))
        .kid(row().min_h(40.0).pads(6.0, 16.0, 4.0, 16.0).kid(line("Ready looks", size(14.0).weight(600), t.ink2)))
        .kid(looks)
        .kid(row().h(1.0).margin(12.0, 0.0, 0.0, 0.0).fill(t.line2))
        .kid(row().min_h(40.0).pads(8.0, 16.0, 4.0, 16.0).gap(8.0).kid(line("Views", size(14.0).weight(600), t.ink2).grow(1.0)).kid(link(t, "Keep this view", act(|a| a.pic_keep()))))
        .kid(views)
}

// ---- right ----
const LIGHTS: [(Light, &str, &str); 6] = [(Light::Box, "Box", "soft box light"), (Light::Studio, "Studio", "studio light"), (Light::Window, "Window", "light from a window"), (Light::Evening, "Sun", "low evening sun"), (Light::Own, "Own", "your own light"), (Light::Photo, "Photo", "the light of a photo")];
const GROUNDS: [(Ground, &str, &str); 4] = [(Ground::White, "White", "on white"), (Ground::Grey, "Grey", "on grey"), (Ground::Dark, "Dark", "on dark"), (Ground::None, "None", "without a ground")];
const GROUPS: [(&str, &[Skin]); 6] = [("Aluminium", &[Skin::Raw, Skin::Blasted, Skin::Brushed, Skin::Polished]), ("Anodised aluminium", &[Skin::Black, Skin::Blue, Skin::Orange, Skin::Natural]), ("Steel and iron", &[Skin::Steel, Skin::Oxide, Skin::Zinc, Skin::Iron]), ("Other metals", &[Skin::Brass, Skin::Copper, Skin::Bronze, Skin::Titanium, Skin::Gold, Skin::Chrome]), ("Plastic and paint", &[Skin::Matte, Skin::Glossy, Skin::Printed, Skin::Clear, Skin::Paint, Skin::Powder]), ("Rubber, glass, wood", &[Skin::Rubber, Skin::Glass, Skin::Frosted, Skin::Oak, Skin::Walnut])];

/// Below its ball.
fn called(s: Skin) -> &'static str {
    match s {
        Skin::Raw => "Raw", Skin::Blasted => "Blasted", Skin::Brushed => "Brushed", Skin::Polished => "Polished", Skin::Black => "Black", Skin::Blue => "Blue", Skin::Orange => "Orange", Skin::Natural => "Natural",
        Skin::Steel => "Steel", Skin::Oxide => "Blackened", Skin::Brass => "Brass", Skin::Copper => "Copper", Skin::Matte => "Matte", Skin::Glossy => "Glossy", Skin::Printed => "Printed", Skin::Clear => "Clear",
        Skin::Bronze => "Bronze", Skin::Titanium => "Titanium", Skin::Gold => "Gold", Skin::Chrome => "Chrome", Skin::Zinc => "Zinc", Skin::Iron => "Cast iron", Skin::Rubber => "Rubber", Skin::Glass => "Glass", Skin::Frosted => "Frosted", Skin::Oak => "Oak", Skin::Walnut => "Walnut", Skin::Paint => "Paint", Skin::Powder => "Powder",
    }
}
fn full_name(c: Coat) -> String { crate::about::up(&if c.skin.tinted() { format!("{} {}", c.tint.called(), c.skin.says()) } else { c.skin.says().into() }) }

fn choose<K: PartialEq + Copy + 'static>(t: T, id: &'static str, list: &[(K, &str)], now: K, set: impl Fn(&mut Pic, K) + Copy + 'static) -> El {
    seg_words(t, id, list.iter().map(|(k, n)| { let k = *k; (None, (*n).to_string(), k == now, act(move |a| a.pic_set(|p| set(p, k)))) }).collect())
}
fn num(v: &V<'_>, name: &str, k: &'static str, unit: &str) -> El { row().min_h(34.0).gap(10.0).justify(Put::Between).kid(line(name, body(), v.t.ink2)).kid(row().gap(5.0).kid(v.a.num(N::Own(k), "panel", How::Plain)).maybe((!unit.is_empty()).then(|| text(unit, body()).ink(v.t.ink3)))) }

fn surfaces(v: &V<'_>, now: Option<Coat>, plain: &str) -> El {
    let t = v.t;
    let as_is = row().id("as-is").min_h(34.0).pad(9.0, 0.0).margin(0.0, -9.0, 0.0, -9.0).gap(9.0).round(R2).cursor(Cursor::Hand).click(act(|a| a.pic_coat(None))).kid(icon("material", 19.0)).kid(text(plain, if now.is_none() { bold() } else { body() }).grow(1.0)).maybe(now.is_none().then(|| icon("check", 18.0)));
    let mut e = col().kid(if now.is_none() { as_is.fill(t.blue_soft).ink(t.blue_ink) } else { as_is.hover(t.hover).ink(t.ink) });
    let tint = now.map_or(Tint::Orange, |c| c.tint);
    for (name, list) in GROUPS {
        e = e.kid(label(t, name));
        let mut r = row().wrap().margin(0.0, -6.0, 0.0, -6.0);
        for s in list.iter().copied() {
            let (c, on) = (Coat { skin: s, tint }, now.is_some_and(|c| c.skin == s));
            let b = col().id(("skin", s)).w((RIGHT - 32.0 + 12.0) / 4.0 - 0.1).align(Put::Center).pads(6.0, 0.0, 4.0, 0.0).gap(4.0).round(R2).cursor(Cursor::Hand).click(act(move |a| a.pic_coat(Some(c))))
                .kid(draw(move |b, n| { b.shadow(rect(n.r.x + 5.0, n.r.y + 28.0, 28.0, 10.0), 5.0, app_ui::geom::pt(0.0, 2.0), 5.0, rgba(0, 0, 0, if t.dark { 0.5 } else { 0.22 })); b.cell(n.r, 0.0, BALLS, ball(c)); }).size(38.0, 38.0)).kid(text(called(s), small()).ink(if on { t.blue_ink } else { t.ink2 }));
            r = r.kid(if on { b.fill(t.blue_soft) } else { b.hover(t.hover).press(t.press) });
        }
        e = e.kid(r);
    }
    if let Some(c) = now.filter(|c| c.skin.tinted()) {
        let mut r = row().justify(Put::Between).margin(8.0, 0.0, 2.0, 0.0);
        for q in Tint::ALL {
            let on = q == c.tint;
            let [x, y, z] = app_picture::skin::tint(q).map(|v| (if v <= 0.003_130_8 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 }) as f32);
            let b = row().id(("tint", q)).size(24.0, 24.0).round(12.0).fill(Color([x, y, z, 1.0])).rim(1.0, rgba(0, 0, 0, 0.2)).cursor(Cursor::Hand).click(act(move |a| a.pic_coat(Some(Coat { skin: c.skin, tint: q })))).tip(&crate::about::up(q.called()), "", "");
            r = r.kid(if on { b.ring(2.0, t.blue) } else { b.hover_ring(1.5, t.line) });
        }
        e = e.kid(r);
    }
    e
}

pub fn right(v: &mut V<'_>, w: &Work) -> El {
    let (a, t) = (v.a, v.t);
    let (Some(p), Some(pic)) = (a.page(), a.pic()) else { return row() };
    let now = a.pic_coat_now();
    if let Some((f, b)) = a.pic_face() {
        let several = w.shown.len() > 1;
        let say = if p.whole { "The surface goes on the whole body" } else if pic.faces.contains_key(&f) { "Has a surface of its own" } else { "The same surface as the rest" };
        let name = if p.whole { w.body_name(b) } else { crate::about::up(&crate::about::face_name(w, &f)) };
        let mut e = section(t, true);
        if several { let whole = p.whole; e = e.kid(seg(t, "whole", true, [("This face", false), ("Whole body", true)].into_iter().map(|(n, k)| (None, n.to_string(), whole == k, act(move |a| if let Some(p) = &mut a.page { p.whole = k; }))).collect()).margin(0.0, 0.0, 10.0, 0.0)); }
        let e = e.kid(surfaces(v, now, if p.whole { "As its material" } else { "Like the rest" }));
        return frame(t, "pic-face", vec![title(t, None, &name, Some(para(say, body(), t.ink2))), e], Some(row().kid(btn(t, None, "Done", Look::Main, act(|a| a.pick_at(None, false))).grow(1.0))));
    }
    if let Some((name, say, pick)) = crate::asm::film::body(v) {
        let e = section(t, true).maybe(pick).kid(surfaces(v, now, "As its material").margin(8.0, 0.0, 0.0, 0.0));
        return frame(t, "pic-face", vec![title(t, None, &name, Some(para(say, body(), t.ink2))), e], Some(row().kid(btn(t, None, "Done", Look::Main, act(|a| { a.pic_let_go(); })).grow(1.0))));
    }
    let light = LIGHTS.iter().find(|l| l.0 == pic.light).map_or("", |l| l.2);
    let ground = GROUNDS.iter().find(|l| l.0 == pic.ground).map_or("", |l| l.2);
    let mut l = vec![title(t, None, &pic.coat.map_or("As the part is".into(), full_name), Some(para(format!("{} in {light}, {ground}", w.part.name), body(), t.ink2)))];
    if pic.film > 0 { l.extend(super::reel::scene(v)); }
    let mut e = section(t, true).kid(head(t, "Light"))
        // a photo has to be there first
        .kids(LIGHTS.chunks(3).enumerate().map(|(i, c)| seg_words(t, ["light", "light-more"][i], c.iter().map(|l| { let k = l.0; (None, l.1.to_string(), k == pic.light, act(move |a| if k == Light::Photo && a.pic().is_some_and(|p| p.photo.is_none()) { a.pic_photo_dialog(); } else { a.pic_set(|p| p.light = k); })) }).collect()).margin(if i > 0 { 4.0 } else { 0.0 }, 0.0, 0.0, 0.0))).kid(num(v, "Brightness", "pic power", "%").margin(6.0, 0.0, 0.0, 0.0));
    if pic.light == Light::Own {
        e = e.kid(num(v, "Around the part", "pic turn", "")).kid(num(v, "Height", "pic up", ""))
            .kid(label(t, "Shadows")).kid(choose(t, "wide", &[(0.3, "Hard"), (1.0, "Soft"), (2.4, "Very soft")], pic.wide, |p, k| p.wide = k))
            .kid(label(t, "Colour of the light")).kid(choose(t, "warm", &[(3400.0, "Warm"), (5600.0, "White"), (8500.0, "Cool")], pic.warm, |p, k| p.warm = k));
    }
    if let Some(f) = pic.photo.as_ref().filter(|_| pic.light == Light::Photo) {
        e = e.kid(num(v, "Around the part", "pic turn", ""))
            .kid(row().min_h(34.0).gap(10.0).kid(line(f.name.clone(), body(), t.ink2).grow(1.0).tip(&f.name, "", "")).kid(link(t, "Choose another", act(|a| a.pic_photo_dialog()))))
            .kid(para("Any photo works. One of all directions (360°) gives the truest light and reflections.", size(14.0), t.ink3).margin(4.0, 0.0, 0.0, 0.0));
    }
    l.push(e);
    let mut e = section(t, false).kid(head(t, "Surface")).kid(surfaces(v, now, "As the part is"));
    if pic.coat.is_some_and(|c| c.skin.bath()) || pic.bodies.values().any(|c| c.skin.bath()) { let on = pic.bare; e = e.kid(switch(t, "Keep the bores bare", on, act(move |a| a.pic_set(|p| p.bare = !on))).margin(6.0, 0.0, 0.0, 0.0).tip("Keep the bores bare", "", "Bearings and screws need the exact size, so a workshop covers these places before the bath")); }
    if !pic.faces.is_empty() || !pic.bodies.is_empty() { let n = pic.faces.len() + pic.bodies.len(); e = e.kid(row().min_h(30.0).gap(8.0).justify(Put::Between).margin(4.0, 0.0, 0.0, 0.0).kid(line(count(n, "place has its own", "places have their own"), size(14.0), t.ink3)).kid(link(t, "Clear", act(|a| a.pic_set(|p| { p.faces.clear(); p.bodies.clear(); }))))); }
    l.push(e.kid(para(if w.asm.is_some() { "Click a part to give it its own." } else { "Click a face to give it its own." }, size(14.0), t.ink3).margin(5.0, 0.0, 0.0, 0.0)));
    l.push(section(t, false).kid(head(t, "Ground")).kid(choose(t, "ground", &GROUNDS.map(|l| (l.0, l.1)), pic.ground, |p, k| p.ground = k)));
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
        .kid(tool("sun", "Place the shine".into(), p.hand == Some(Hand::Shine), act(|a| a.pic_hand(Hand::Shine))).tip("Place the shine", "L", "Click where the light should shine on the part, the lamp goes to the right place"))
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
    let open = p.why.is_none() && !p.paused && a.saving.is_none() && open_end(p.progress.as_ref()).is_some();
    let y = f.bottom() - room.y;
    let run = if open { bar(a, None, true, rgba(0, 0, 0, 0.0), t.blue) } else { draw(move |b, k| { b.fill(rect(k.r.x, k.r.y, k.r.w * share, 3.0), 0.0, t.blue); }) };
    e.kid(run.abs(Some(f.x - room.x), Some(y), None, None).size(f.w, 3.0).through())
        .kid(row().abs(Some(f.x - room.x + 1.0), Some(y + 8.0), None, None).w(f.w - 2.0).gap(12.0).through().kid(text(left, small().even()).ink(t.ink2)).kid(gap()).kid(text(right, small().even()).ink(t.ink2)))
        .maybe(p.why.as_ref().map(|s| col().abs(Some(f.x - room.x + 16.0), Some(f.y - room.y + 16.0), None, None).w((f.w - 32.0).min(360.0)).round(R2).floats(t).kid(note(t, Mood::Bad, &format!("The picture cannot be made: {s}"), vec![]))))
}
/// How much is done, what is there, and what comes.
fn far(a: &App) -> (f32, String, String) {
    let Some(p) = a.page() else { return (0.0, String::new(), String::new()) };
    let been = so_far(a.been("page"));
    let Some(g) = p.progress.as_ref().filter(|g| g.samples > 0) else { return (0.0, format!("Getting ready{been}"), String::new()) };
    let done = g.activity == Activity::Finished;
    let share = if done { 1.0 } else { ((1.0 + g.samples as f32).ln() / (1.0 + g.of.max(1) as f32).ln()).min(0.97) };
    let said = if done { "Finished".into() } else if a.saving.is_some() { "Waits for the file".into() } else if p.paused { "Paused".into() } else if g.activity == Activity::Cleaning { format!("Taking the noise out{been}") } else { g.left.map_or(String::new(), |d| format!("finished in about {}", lasts(d))) };
    (share, format!("{}, {}", count(g.samples as usize, "pass", "passes"), lasts(g.elapsed)), said)
}
pub fn hint(a: &App) -> String {
    match a.page().and_then(|p| p.hand) {
        Some(Hand::Shine) => "**Click** where the light should shine, or **drag** it over the part. **Esc** leaves it".into(),
        Some(Hand::Sharp) => "**Click** what should be sharp. **Esc** leaves it".into(),
        None if a.pic_face().is_some() => "**Click** a surface on the right, **click** another face to go on there".into(),
        None if a.asm().is_some() => "**Drag** to turn, **wheel** to zoom, **click** a part to give it its own surface".into(),
        None => "**Drag** to turn, **wheel** to zoom, **click** a face to give it its own surface".into(),
    }
}
