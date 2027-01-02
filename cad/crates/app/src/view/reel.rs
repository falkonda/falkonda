//! What a video needs on the page for pictures: ready films, the scene that shows, and all scenes in a strip below the stage.
use ecad_say::{Said, say, word};
use super::V;
use crate::app::*;
use crate::kit::*;
use crate::num::{How, N};
use crate::reel::{FILMS, Grip, scene_name};
use crate::theme::*;
use app_doc::reel::{Come, Cut, Pace, Place, Scene};
use app_ui::el::{Cursor, Field, Phase, Put, col, draw, field, icon, row, stack, text};
use app_ui::geom::{Rect, rect};
use std::rc::Rc;

const HIGH: f32 = 96.0;
/// How high the strip is, 0 without a video.
pub fn high(a: &App) -> f32 { if a.page().is_some() && a.pic().is_some_and(|p| p.film > 0) { HIGH + (lanes(a) + voices(a)) as f32 * LANE } else { 0.0 } }
const LANE: f32 = 23.0;
/// Rows for parts that move. As many as the fullest scene has, so that the stage keeps its size from scene to scene.
fn lanes(a: &App) -> usize { a.page().and_then(|p| p.reel.plan.as_ref()).map_or(0, |p| p.scenes().iter().map(|s| s.moves.len()).max().unwrap_or(0).min(5)) }

/// A row for voices, if somebody speaks.
fn voices(a: &App) -> usize { usize::from(a.page().and_then(|p| p.reel.plan.as_ref()).is_some_and(|p| p.scenes().iter().any(|s| s.voice.is_some()))) }

/// Films that make themselves.
pub fn ready(v: &V<'_>) -> El {
    let (a, t) = (v.a, v.t);
    let now = a.pic().and_then(|p| p.reel.style.filter(|_| p.reel.scenes.is_empty()));
    let several = a.page().is_some_and(|p| p.several());
    let mut l = col().pad(8.0, 0.0).gap(1.0);
    for (s, name, say) in FILMS {
        if s == app_doc::reel::Style::Apart && !several && now != Some(s) { continue; }
        let on = now == Some(s);
        let e = row().id(("film", s)).min_h(48.0).pads(5.0, 8.0, 5.0, 8.0).gap(11.0).round(R2).cursor(Cursor::Hand).click(act(move |a| a.reel_style(s)))
            .kid(icon("play", 20.0).ink(if on { t.blue_ink } else { t.ink3 })).kid(col().grow(1.0).gap(1.0).kid(line(name, mid(), if on { t.blue_ink } else { t.ink })).kid(para(say, small(), t.ink2)));
        l = l.kid(if on { e.fill(t.blue_soft) } else { e.hover(t.hover).press(t.press) });
    }
    col().kid(row().min_h(40.0).pads(6.0, 16.0, 4.0, 16.0).kid(line(say!("Ready videos"), size(14.0).weight(600), t.ink2))).kid(l).kid(row().h(1.0).margin(12.0, 0.0, 0.0, 0.0).fill(t.line2))
}

fn choose<K: PartialEq + Copy + 'static>(t: T, id: &'static str, list: &[(K, ecad_say::Said)], now: Option<K>, set: impl Fn(&mut Scene, K) + Copy + 'static) -> El {
    seg_words(t, id, list.iter().map(|(k, n)| { let k = *k; (None, n.clone(), Some(k) == now, act(move |a| a.reel_set(|s| set(s, k)))) }).collect())
}
fn words(t: T, id: &'static str, now: &str, hint: impl Into<Said>, set: fn(&mut Scene, String)) -> El {
    let done = move |s: String| act(move |a: &mut App| { let s = s.clone(); if a.reel_now().is_some_and(|q| { let mut n = q.clone(); set(&mut n, s.clone()); n != *q }) { a.reel_say(|q| set(q, s)); } a.settle(); });
    let f = field(Field { text: now.into(), hint: hint.into(), ty: body(), color: t.ink, hint_color: t.ink3, mark: t.blue_soft, put: Put::Start, change: Some(Rc::new(move |s| act(move |a| { let s = s.clone(); a.reel_say(|q| set(q, s)); }))), enter: Some(Rc::new(done)), leave: Some(Rc::new(done)), cancel: Some(act(|a| { a.focus = None; a.settle(); })) }).h(32.0).grow(1.0);
    row().h(34.0).pad(9.0, 0.0).margin(0.0, 0.0, 6.0, 0.0).round(R2).fill(t.field).ring(0.5, t.line).kid(f.id(id))
}

/// What can be said about the scene that shows.
#[derive(Clone, Copy, PartialEq)]
enum Does { Stands, Apart, Back, Turns }
pub fn scene(v: &V<'_>) -> Option<El> {
    let (a, t) = (v.a, v.t);
    let p = a.page()?;
    let (s, i, n) = (a.reel_now()?, p.scene()?, p.reel.plan.as_ref()?.scenes().len());
    let does = if s.apart[1] > s.apart[0] { Some(Does::Apart) } else if s.apart[1] < s.apart[0] { Some(Does::Back) } else if s.turn != 0.0 { Some(Does::Turns) } else { Some(Does::Stands) };
    let mut list = vec![(Does::Stands, say!("Stands")), (Does::Turns, say!("Turns"))];
    if p.several() { list.extend([(Does::Apart, say!("Opens")), (Does::Back, say!("Closes"))]); }
    let mut e = section(t, true)
        .kid(row().min_h(32.0).pads(8.0, 0.0, 4.0, 0.0).gap(2.0).kid(line(say!("Scene {} of {n}", i + 1), size(14.0).weight(600), t.ink2).grow(1.0))
            .kid(off(ib_small(t, "left", false, act(|a| a.reel_move(false))).tip(say!("Earlier"), "", ""), i == 0)).kid(off(ib_small(t, "right", false, act(|a| a.reel_move(true))).tip(say!("Later"), "", ""), i + 1 == n))
            .kid(off(ib_small(t, "trash", false, act(|a| a.reel_drop())).tip(say!("Delete this scene"), "", ""), n == 1)))
        .kid(row().min_h(34.0).gap(10.0).justify(Put::Between).kid(line(say!("Takes"), body(), t.ink2)).kid(row().gap(5.0).kid(a.num(N::Own("pic scene long"), "panel", How::Plain)).kid(text("s", body()).ink(t.ink3))))
;
    if s.show.is_some() { return Some(saying(v, clip(v, e, s), s, i)); }
    e = e.kid(label(t, say!("The part")))
        .kid(choose(t, "does", &list, does, |s, k| { s.turn = if k == Does::Turns { 360.0 } else { 0.0 }; s.apart = match k { Does::Apart => [0.0, 1.0], Does::Back => [1.0, 0.0], _ => if s.apart[0] == s.apart[1] { s.apart } else { [0.0; 2] } }; }));
    if let Some(j) = crate::asm::film::joints(v, s, i) { e = e.kid(j); }
    if does == Some(Does::Turns) { e = e.kid(row().min_h(34.0).gap(10.0).justify(Put::Between).margin(4.0, 0.0, 0.0, 0.0).kid(line(say!("Turns by"), body(), t.ink2)).kid(a.num(N::Own("pic scene turn"), "panel", How::Plain))); }
    e = e.kid(parts(v, s)).kid(label(t, say!("The camera")))
        .kid(row().gap(8.0).kid(btn(t, None, say!("Begin here"), Look::Plain, act(|a| a.reel_here(false))).even().tip(say!("Begin here"), "", say!("Turn the part and zoom, then this scene begins with what you see"))).kid(btn(t, None, say!("End here"), Look::Plain, act(|a| a.reel_here(true))).even().tip(say!("End here"), "", say!("Turn the part and zoom, then this scene ends with what you see"))))
        .kid(choose(t, "pace", &[(Pace::Soft, say!("Starts gently")), (Pace::Even, say!("Evenly"))], Some(s.pace), |s, k| s.pace = k).margin(8.0, 0.0, 0.0, 0.0))
        .kid(label(t, say!("Blur behind"))).kid(choose(t, "scene-blur", &[(0u8, say!("Off")), (1, say!("Little")), (2, say!("Strong"))], Some(if s.to.blur == 0.0 { 0 } else if s.to.blur < 0.6 { 1 } else { 2 }), |s, k| { let b = [0.0, 0.4, 0.8][usize::from(k)]; (s.from.blur, s.to.blur) = (b, b); }));
    Some(saying(v, e, s, i))
}
/// What every scene has: words, a voice, and how it begins.
fn saying(v: &V<'_>, e: El, s: &Scene, i: usize) -> El {
    let t = v.t;
    let mut e = e.kid(label(t, say!("Words"))).kid(words(t, "scene-title", &s.title, say!("Title"), |s, w| s.title = w)).kid(words(t, "scene-say", &s.say, say!("A line below it"), |s, w| s.say = w));
    if !s.title.is_empty() || !s.say.is_empty() {
        e = e.kid(choose(t, "come", &[(Come::Rise, say!("Fade")), (Come::Each, say!("By word")), (Come::Type, say!("Typed")), (Come::Slide, say!("Slide")), (Come::Grow, say!("Grow"))], Some(s.come), |s, k| s.come = k))
            .kid(choose(t, "place", &[(Place::Low, say!("Below")), (Place::Middle, say!("Middle")), (Place::High, say!("Above")), (Place::Under, say!("Subtitle"))], Some(s.place), |s, k| s.place = k).margin(6.0, 0.0, 0.0, 0.0));
    }
    let mut starts = vec![(Cut::Hard, say!("At once")), (Cut::Mix, say!("Melts")), (Cut::Fade, say!("Fades in"))];
    if i > 0 { if s.show.is_none() { starts.push((Cut::On, say!("Goes on"))); } } else { starts.remove(1); }
    e.kid(voice(v, s)).kid(label(t, say!("Begins"))).kid(choose(t, "starts", &starts, Some(s.cut), |s, k| s.cut = k))
}
fn number(a: &App, t: T, n: &str, k: &'static str, unit: &str) -> El { row().min_h(34.0).gap(10.0).justify(Put::Between).kid(line(n, body(), t.ink2)).kid(row().gap(5.0).kid(a.num(N::Own(k), "panel", How::Plain)).kid(text(unit, body()).ink(t.ink3))) }

/// A film or a picture of one's own instead of the part.
fn clip(v: &V<'_>, e: El, s: &Scene) -> El {
    let (a, t) = (v.a, v.t);
    let Some(q) = &s.show else { return e };
    let long = a.clip_long();
    let c = a.pic().and_then(|p| p.reel.clip(&q.clip));
    let mut e = e.kid(label(t, if long.is_some() { say!("The video") } else { say!("The picture") }))
        .kid(row().min_h(32.0).gap(8.0).kid(icon(if long.is_some() { "film" } else { "image" }, 18.0).ink(t.ink2)).kid(line(&q.clip, body(), t.ink).grow(1.0)).kid(link(t, say!("Another"), act(App::clip_dialog_for))));
    let Some(c) = c else { return e.kid(para(say!("It is not in the project any more. Take another one."), body(), t.ink2)) };
    e = e.kid(choose(t, "fits", &[(false, say!("Fills the picture")), (true, say!("All of it"))], Some(q.whole), |s, k| if let Some(q) = &mut s.show { q.whole = k; }).margin(4.0, 0.0, 0.0, 0.0));
    let way = |n: [f64; 2]| if n[1] > n[0] { 1u8 } else if n[1] < n[0] { 2 } else { 0 };
    e = e.kid(choose(t, "nears", &[(0u8, say!("Stands")), (1, say!("Goes nearer")), (2, say!("Goes away"))], Some(way(q.near)), |s, k| if let Some(q) = &mut s.show { q.near = [[1.0, 1.0], [1.0, 1.15], [1.15, 1.0]][usize::from(k)]; }).margin(6.0, 0.0, 0.0, 0.0));
    let Some(long) = long else { return e };
    e = e.kid(number(a, t, word!("Begins at"), "pic clip from", "s")).kid(label(t, say!("How fast")))
        .kid(seg_words(t, "clip-speed", [(0.5, say!("Half")), (1.0, say!("As it is")), (2.0, say!("Twice")), (4.0, say!("4 times"))].into_iter().map(|(k, n)| (None, n, q.speed == k, act(move |a| a.clip_speed(k)))).collect()));
    if c.heard { e = if q.speed == 1.0 { e.kid(number(a, t, word!("Its sound"), "pic clip loud", "%")) } else { e.kid(para(say!("It is silent unless it runs as it is."), size(14.0), t.ink3).margin(4.0, 0.0, 0.0, 0.0)) }; }
    let need = (long - q.from) / q.speed;
    if (s.long() - need) > 0.05 { e = e.kid(para(say!("The video ends before the scene. Its last picture stays."), size(14.0), t.ink3).margin(4.0, 0.0, 0.0, 0.0)); }
    e.maybe(a.clip_rest().filter(|r| (r - s.long()).abs() > 0.05).map(|r| row().min_h(34.0).kid(link(t, &say!("Show it to its end: {}", App::long_words(r)), act(move |a| a.reel_set(|s| s.long = r.min(120.0)))))))
}

/// Somebody speaks: how loud and how long, and how to end it. It stands still while the scenes go by.
fn speaking(a: &App, t: T, wide: f32) -> Option<El> {
    let k = a.page()?.reel.stage.speaks.as_ref()?;
    let (loud, long, on) = (k.loud.sqrt().clamp(0.0, 1.0), k.long(), k.on());
    let bar = draw(move |b, n| { b.fill(n.r, 3.0, t.well); b.fill(rect(n.r.x, n.r.y, n.r.w * loud, n.r.h), 3.0, t.red); }).size(120.0, 6.0).shrink(1.0);
    Some(row().h(34.0).gap(12.0).kid(icon("mic", 20.0).ink(t.red)).kid(line(match (on, wide < 480.0) { (true, false) => say!("Speak now: {}", App::long_words(long)), (true, true) => Said::measure(App::long_words(long)), (_, false) => say!("The microphone is getting ready"), _ => say!("Getting ready") }, bold().even(), t.ink).shrink(if wide < 480.0 { 0.0 } else { 1.0 })).kid(bar).kid(gap())
        .kid(btn(t, None, say!("Throw it away"), Look::Plain, act(App::voice_forget))).kid(btn(t, None, say!("Done"), Look::Main, act(App::voice_speak))))
}
/// What is spoken in a scene, and how to get it there.
fn voice(v: &V<'_>, s: &Scene) -> El {
    let (a, t) = (v.a, v.t);
    let e = col().kid(label(t, say!("Voice")));
    if a.page().is_some_and(|p| p.reel.stage.speaks.is_some()) { return e.kid(para(say!("The video runs along while you speak. Below it is the button to end."), body(), t.ink2)); }
    let get = row().gap(8.0).kid(btn(t, Some("mic"), say!("Speak it"), Look::Plain, act(App::voice_speak)).even().tip(say!("Speak it"), "", say!("The video runs along while you speak into the microphone"))).kid(btn(t, None, say!("Take a file"), Look::Plain, act(App::voice_dialog)).even().tip(say!("Take a file"), "", say!("A recording of yours: MP3, WAV, M4A, or a video with sound")));
    let Some(q) = &s.voice else { return e.kid(get) };
    let ends = a.voice_ends(s).unwrap_or(0.0);
    let mut e = e.kid(kv(t, &q.sound, value(t, App::long_words(ends - q.at)))).kid(number(a, t, word!("Begins after"), "pic voice at", "s")).kid(number(a, t, word!("Loudness"), "pic voice loud", "%"));
    if ends > s.long() + 0.05 { e = e.kid(para(say!("It is longer than the scene and goes on over the next one."), size(14.0), t.ink3).margin(2.0, 0.0, 0.0, 0.0)).kid(row().min_h(34.0).kid(link(t, say!("Make the scene as long as the voice"), act(App::voice_fits)))); }
    e.kid(get.margin(4.0, 0.0, 0.0, 0.0)).kid(row().min_h(34.0).kid(link(t, say!("Take the voice out"), act(App::voice_drop))))
}

/// The parts that move in a scene, and the numbers of the one that is open.
fn parts(v: &V<'_>, s: &Scene) -> El {
    let (a, t) = (v.a, v.t);
    let (names, open) = (a.reel_bodies(), a.reel_part());
    let adds = a.page().is_some_and(|p| p.reel.adds);
    let name = |b: app_doc::Body| names.iter().find(|n| n.0 == b).map_or(say!("A part that is gone"), |n| Said::name(n.1.clone()));
    let line_of = |id: (&'static str, usize), n: Said, on: bool, does: Act| {
        let e = row().id(id).min_h(32.0).pad(9.0, 0.0).margin(0.0, -9.0, 0.0, -9.0).gap(9.0).round(R2).cursor(Cursor::Hand).click(does).kid(icon("part", 18.0)).kid(line(n, if on { bold() } else { body() }, if on { t.blue_ink } else { t.ink }).grow(1.0));
        if on { e.fill(t.blue_soft).ink(t.blue_ink) } else { e.hover(t.hover).ink(t.ink) }
    };
    let mut e = col().maybe((!names.is_empty()).then(|| row().min_h(30.0).gap(8.0).justify(Put::Between).margin(8.0, 0.0, 0.0, 0.0).kid(line(say!("Parts that move"), size(14.0), t.ink2))
        .kid(link(t, if adds { say!("Cancel") } else { say!("Add a movement") }, act(move |a| { if let Some(p) = &mut a.page { p.reel.adds = !adds; } a.dirty = true; })))));
    if adds {
        e = e.kid(para(say!("Which part moves?"), body(), t.ink2).margin(2.0, 0.0, 4.0, 0.0));
        return e.kids(names.iter().enumerate().map(|(i, (b, n))| { let b = *b; line_of(("moves", i), Said::name(n.clone()), false, act(move |a| a.reel_part_new(b))) }));
    }
    for (k, m) in s.moves.iter().enumerate() {
        let on = open == Some(k);
        e = e.kid(line_of(("moved", k), name(m.body), on, act(move |a| a.reel_part_open((!on).then_some(k)))));
        if !on { continue; }
        let num = |n: Said, k: &'static str, unit: &str| row().min_h(34.0).gap(10.0).justify(Put::Between).kid(line(n, body(), t.ink2)).kid(row().gap(5.0).kid(a.num(N::Own(k), "panel", How::Plain)).maybe((!unit.is_empty()).then(|| text(unit, body()).ink(t.ink3))));
        e = e.kid(num(say!("Along X"), "pic part x", "mm")).kid(num(say!("Along Y"), "pic part y", "mm")).kid(num(say!("Along Z"), "pic part z", "mm")).kid(num(say!("Turns by"), "pic part turn", ""));
        if m.turn != 0.0 { e = e.kid(seg_words(t, "part-axis", ["X", "Y", "Z"].iter().enumerate().map(|(q, n)| { let mut x = [0.0; 3]; x[q] = 1.0; (None, say!("Around {n}"), m.axis == x, act(move |a| a.reel_part_set(|m| m.axis = x))) }).collect()).margin(2.0, 0.0, 4.0, 0.0)); }
        e = e.kid(num(say!("Begins after"), "pic part from", "s")).kid(num(say!("Is there after"), "pic part to", "s"))
            .kid(row().min_h(34.0).gap(8.0).justify(Put::Between).kid(link(t, say!("And back again"), act(App::reel_part_back))).kid(link(t, say!("Delete it"), act(App::reel_part_drop))));
    }
    e
}

/// All scenes, as wide as they are long, and where the film stands.
pub fn strip(v: &V<'_>, room: Rect) -> El {
    let (a, t) = (v.a, v.t);
    let Some((p, plan)) = a.page().and_then(|p| Some((p, p.reel.plan.as_ref()?))) else { return row() };
    let (all, now, at) = (plan.long(), p.scene().unwrap_or(0), p.reel.at);
    let time = |s: f64| format!("{}:{:04.1}", (s / 60.0) as u32, s % 60.0);
    // with less room the buttons lose their words, the first two first, and only the time of now is told
    let more = if p.reel.on { 0.0 } else { 290.0 } + 230.0 * p.reel.stage.loads.len() as f32;
    let tight = if room.w > 560.0 + more { 0 } else if room.w > 400.0 + more { 1 } else { 2 };
    let adds = |ic: &'static str, name: &str, short: bool, does: Act| if short { ib(t, ic, false, does) } else { btn(t, Some(ic), name, Look::Plain, does).shrink(0.0) };
    let head = row().h(34.0).gap(8.0).kid(ib(t, if p.plays() { "pause" } else { "play" }, false, act(|a| a.reel_play())).tip(if p.plays() { say!("Pause the video") } else { say!("Play the video") }, "Space", ""))
        .kid(text(if tight < 2 { format!("{} / {}", time(at), time(all)) } else { time(at) }, mid().even()).ink(t.ink))
        .maybe((!p.reel.on).then(|| row().gap(8.0).maybe((tight < 2).then(|| line(say!("This is your own view."), body(), t.ink3))).kid(link(t, say!("Back to the video"), act(|a| a.reel_back())))))
        .maybe(a.film_has_sound().then(|| ib(t, if a.set.film_quiet { "mute" } else { "sound" }, false, act(|a| { a.set.film_quiet = !a.set.film_quiet; a.keep_settings(); a.dirty = true; })).tip(if a.set.film_quiet { say!("Play with sound") } else { say!("Play without sound") }, "", say!("The saved video always has its sound"))))
        .kid(gap()).kids(p.reel.stage.loads.iter().enumerate().map(|(k, l)| { let far = l.far.load(std::sync::atomic::Ordering::Relaxed); row().gap(8.0).shrink(1.0).kid(line(if far == 0 { say!("Reading {}", l.name) } else { say!("Packing {}: {} %", l.name, far / 10) }, body(), t.ink2)).kid(link(t, say!("Stop"), act(move |a| a.clip_stop(k)))) }))
        .kid(adds("film", word!("Add a clip"), tight > 0, act(App::clip_dialog)).tip(say!("Add a clip"), "", say!("A video or a picture of yours becomes a scene after this one"))).kid(adds("record", word!("Record"), tight > 0, act(App::rec_open)).tip(say!("Record the window"), "", say!("A film of your work in this window, for the video or a guide"))).kid(adds("plus", word!("Add a scene"), tight > 1 && !p.reel.on, act(|a| a.reel_add())).tip(say!("Add a scene"), "", say!("One more after this one. It begins with the view that this one ends with")));
    let head = speaking(a, t, room.w).unwrap_or(head);
    let wide = room.w - 24.0;
    let mut x = 0.0f32;
    let mut l = stack().h(44.0 + (lanes(a) + voices(a)) as f32 * LANE);
    let below = 48.0 + voices(a) as f32 * LANE;
    let (names, per, open) = (a.reel_bodies(), wide / all.max(1e-6) as f32, a.reel_part());
    for (i, s) in plan.scenes().iter().enumerate() {
        let w = (s.long() / all) as f32 * wide;
        let (on, name) = (i == now, scene_name(s));
        let more = if s.title.is_empty() { String::new() } else { format!(", {}", s.title) };
        let e = col().id(("scene", i)).cover().pad(9.0, 5.0).round(R2).clip().cursor(Cursor::Hand).click(act(move |a| a.reel_scene(i))).tip(&name, "", "")
            .kid(line(name, if on { bold() } else { body() }, if on { t.blue_ink } else { t.ink })).kid(line(format!("{} s{more}", fmt(s.long(), 1)), small().even(), if on { t.blue_ink } else { t.ink3 }));
        l = l.kid(stack().abs(Some(x), Some(0.0), None, None).size((w - 3.0).max(3.0), 44.0).kid(if on { e.fill(t.blue_soft) } else { e.fill(t.well).hover(t.hover) }));
        // who speaks, over as many scenes as it takes
        if let Some((q, ends)) = s.voice.as_ref().zip(a.voice_ends(s)) {
            let (n, from) = (q.sound.clone(), q.at);
            let w = (((ends - from) as f32) * per - 3.0).min(wide - x - from as f32 * per).max(14.0);
            let pull = move |d: app_ui::el::Drag| { let by = f64::from((d.at.x - d.from.x) / per); Some(act(move |a: &mut App| a.voice_pull(i, d.phase, by))) };
            l = l.kid(row().id(("voice", i)).size(w, LANE - 4.0).pad(6.0, 0.0).gap(5.0).round(4.0).clip().fill(if on { t.blue_soft } else { t.well }).cursor(Cursor::Hand).drag(pull).tip(&n, "", say!("Pull it to another time")).kid(icon("mic", 14.0).ink(t.ink2)).kid(line(n, small(), if on { t.blue_ink } else { t.ink2 })).abs(Some(x + from as f32 * per), Some(48.0), None, None));
        }
        // below it, when which part moves: to be pulled along, and longer or shorter at its ends
        for (k, m) in s.moves.iter().enumerate().take(5) {
            let (from, to) = if m.to > m.from { (m.from, m.to.min(s.long())) } else { (0.0, s.long()) };
            let (on, w) = (on && open == Some(k), (((to - from) as f32) * per - 3.0).max(14.0));
            let n = names.iter().find(|n| n.0 == m.body).map_or("", |n| &n.1).to_string();
            let pull = move |g: Grip| move |d: app_ui::el::Drag| { let by = f64::from((d.at.x - d.from.x) / per); Some(act(move |a: &mut App| a.reel_pull((i, k), g, d.phase, by))) };
            let end = |g: Grip| row().id(("end", i, k, g)).size(6.0, LANE - 4.0).shrink(0.0).round(2.0).hover(t.blue).cursor(Cursor::Slide).drag(pull(g));
            let bar = row().id(("part", i, k)).size(w, LANE - 4.0).round(4.0).clip().fill(if on { t.blue_soft } else { t.well }).kid(end(Grip::From))
                .kid(row().id(("hold", i, k)).grow(1.0).h(LANE - 4.0).pad(3.0, 0.0).clip().cursor(Cursor::Hand).drag(pull(Grip::All)).tip(&n, "", say!("Pull it along, or pull at its ends")).kid(line(n, small(), if on { t.blue_ink } else { t.ink2 }))).kid(end(Grip::To));
            l = l.kid(bar.abs(Some(x + from as f32 * per), Some(below + k as f32 * LANE), None, None));
        }
        x += w;
    }
    // the time can be pulled along above the scenes
    let k = (at / all.max(1e-6)) as f32;
    let line_at = draw(move |b, n| { let x = n.r.x + n.r.w * k; b.fill(rect(n.r.x, n.r.y + 5.0, n.r.w, 3.0), 1.5, t.well); b.fill(rect(n.r.x, n.r.y + 5.0, n.r.w * k, 3.0), 1.5, t.blue); b.fill(rect(x - 6.0, n.r.y + 0.5, 12.0, 12.0), 6.0, t.blue); }).h(14.0).id("film-time").cursor(Cursor::Hand)
        .drag(move |d| (d.phase != Phase::Stop).then(|| act(move |a| { let k = f64::from(((d.at.x - d.r.x) / d.r.w.max(1.0)).clamp(0.0, 1.0)); a.reel_to(k * all); }))).steps(move |n| Some(act(move |a| a.reel_to((at + n * 0.5).clamp(0.0, all))))).named(say!("Time of the film")).holds(say!("{} of {} seconds", fmt(at, 1), fmt(all, 1)));
    col().pads(2.0, 12.0, 0.0, 12.0).kid(head).kid(line_at).kid(l)
}
