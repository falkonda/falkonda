//! What a video needs on the page for pictures: ready films, the scene that shows, and all scenes in a strip below the stage.
use super::V;
use crate::app::*;
use crate::kit::*;
use crate::num::{How, N};
use crate::reel::{FILMS, scene_name};
use crate::theme::*;
use app_doc::reel::{Cut, Pace, Scene};
use app_ui::el::{Cursor, Field, Phase, Put, col, draw, field, icon, row, stack, text};
use app_ui::geom::{Rect, rect};
use std::rc::Rc;

const HIGH: f32 = 96.0;
/// How high the strip is, 0 without a video.
pub fn high(a: &App) -> f32 { if a.page().is_some() && a.pic().is_some_and(|p| p.film > 0) { HIGH } else { 0.0 } }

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
    col().kid(row().min_h(40.0).pads(6.0, 16.0, 4.0, 16.0).kid(line("Ready videos", size(14.0).weight(600), t.ink2))).kid(l).kid(row().h(1.0).margin(12.0, 0.0, 0.0, 0.0).fill(t.line2))
}

fn choose<K: PartialEq + Copy + 'static>(t: T, id: &'static str, list: &[(K, &str)], now: Option<K>, set: impl Fn(&mut Scene, K) + Copy + 'static) -> El {
    seg_words(t, id, list.iter().map(|(k, n)| { let k = *k; (None, (*n).to_string(), Some(k) == now, act(move |a| a.reel_set(|s| set(s, k)))) }).collect())
}
fn words(t: T, id: &'static str, now: &str, hint: &str, set: fn(&mut Scene, String)) -> El {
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
    let mut list = vec![(Does::Stands, "Stands"), (Does::Turns, "Turns")];
    if p.several() { list.extend([(Does::Apart, "Opens"), (Does::Back, "Closes")]); }
    let mut e = section(t, true)
        .kid(row().min_h(32.0).pads(8.0, 0.0, 4.0, 0.0).gap(2.0).kid(line(format!("Scene {} of {n}", i + 1), size(14.0).weight(600), t.ink2).grow(1.0))
            .kid(off(ib_small(t, "left", false, act(|a| a.reel_move(false))).tip("Earlier", "", ""), i == 0)).kid(off(ib_small(t, "right", false, act(|a| a.reel_move(true))).tip("Later", "", ""), i + 1 == n))
            .kid(off(ib_small(t, "trash", false, act(|a| a.reel_drop())).tip("Delete this scene", "", ""), n == 1)))
        .kid(row().min_h(34.0).gap(10.0).justify(Put::Between).kid(line("Takes", body(), t.ink2)).kid(row().gap(5.0).kid(a.num(N::Own("pic scene long"), "panel", How::Plain)).kid(text("s", body()).ink(t.ink3))))
        .kid(label(t, "The part"))
        .kid(choose(t, "does", &list, does, |s, k| { s.turn = if k == Does::Turns { 360.0 } else { 0.0 }; s.apart = match k { Does::Apart => [0.0, 1.0], Does::Back => [1.0, 0.0], _ => if s.apart[0] == s.apart[1] { s.apart } else { [0.0; 2] } }; }));
    if let Some(j) = crate::asm::film::joints(v, s, i) { e = e.kid(j); }
    if does == Some(Does::Turns) { e = e.kid(row().min_h(34.0).gap(10.0).justify(Put::Between).margin(4.0, 0.0, 0.0, 0.0).kid(line("Turns by", body(), t.ink2)).kid(a.num(N::Own("pic scene turn"), "panel", How::Plain))); }
    e = e.kid(label(t, "The camera"))
        .kid(row().gap(8.0).kid(btn(t, None, "Begin here", Look::Plain, act(|a| a.reel_here(false))).even().tip("Begin here", "", "Turn the part and zoom, then this scene begins with what you see")).kid(btn(t, None, "End here", Look::Plain, act(|a| a.reel_here(true))).even().tip("End here", "", "Turn the part and zoom, then this scene ends with what you see")))
        .kid(choose(t, "pace", &[(Pace::Soft, "Starts gently"), (Pace::Even, "Evenly")], Some(s.pace), |s, k| s.pace = k).margin(8.0, 0.0, 0.0, 0.0))
        .kid(label(t, "Blur behind")).kid(choose(t, "scene-blur", &[(0u8, "Off"), (1, "Little"), (2, "Strong")], Some(if s.to.blur == 0.0 { 0 } else if s.to.blur < 0.6 { 1 } else { 2 }), |s, k| { let b = [0.0, 0.4, 0.8][usize::from(k)]; (s.from.blur, s.to.blur) = (b, b); }))
        .kid(label(t, "Words")).kid(words(t, "scene-title", &s.title, "Title", |s, w| s.title = w)).kid(words(t, "scene-say", &s.say, "A line below it", |s, w| s.say = w))
        .kid(label(t, "Begins"));
    let mut starts = vec![(Cut::Hard, "At once"), (Cut::Mix, "Melts"), (Cut::Fade, "Fades in")];
    if i > 0 { starts.push((Cut::On, "Goes on")); } else { starts.remove(1); }
    Some(e.kid(choose(t, "starts", &starts, Some(s.cut), |s, k| s.cut = k)))
}

/// All scenes, as wide as they are long, and where the film stands.
pub fn strip(v: &V<'_>, room: Rect) -> El {
    let (a, t) = (v.a, v.t);
    let Some((p, plan)) = a.page().and_then(|p| Some((p, p.reel.plan.as_ref()?))) else { return row() };
    let (all, now, at) = (plan.long(), p.scene().unwrap_or(0), p.reel.at);
    let time = |s: f64| format!("{}:{:04.1}", (s / 60.0) as u32, s % 60.0);
    let head = row().h(34.0).gap(8.0).kid(ib(t, if p.plays() { "pause" } else { "play" }, false, act(|a| a.reel_play())).tip(if p.plays() { "Pause the video" } else { "Play the video" }, "Space", ""))
        .kid(text(format!("{} / {}", time(at), time(all)), mid().even()).ink(t.ink))
        .maybe((!p.reel.on).then(|| row().gap(8.0).kid(line("This is your own view.", body(), t.ink3)).kid(link(t, "Back to the video", act(|a| a.reel_back())))))
        .kid(gap()).kid(btn(t, Some("plus"), "Add a scene", Look::Plain, act(|a| a.reel_add())));
    let wide = room.w - 24.0;
    let mut x = 0.0f32;
    let mut l = stack().h(44.0);
    for (i, s) in plan.scenes().iter().enumerate() {
        let w = (s.long() / all) as f32 * wide;
        let (on, name) = (i == now, scene_name(s));
        let more = if s.title.is_empty() { String::new() } else { format!(", {}", s.title) };
        let e = col().id(("scene", i)).cover().pad(9.0, 5.0).round(R2).clip().cursor(Cursor::Hand).click(act(move |a| a.reel_scene(i))).tip(&name, "", "")
            .kid(line(name, if on { bold() } else { body() }, if on { t.blue_ink } else { t.ink })).kid(line(format!("{} s{more}", fmt(s.long(), 1)), small().even(), if on { t.blue_ink } else { t.ink3 }));
        l = l.kid(stack().abs(Some(x), Some(0.0), None, None).size((w - 3.0).max(3.0), 44.0).kid(if on { e.fill(t.blue_soft) } else { e.fill(t.well).hover(t.hover) }));
        x += w;
    }
    // the time can be pulled along above the scenes
    let k = (at / all.max(1e-6)) as f32;
    let line_at = draw(move |b, n| { let x = n.r.x + n.r.w * k; b.fill(rect(n.r.x, n.r.y + 5.0, n.r.w, 3.0), 1.5, t.well); b.fill(rect(n.r.x, n.r.y + 5.0, n.r.w * k, 3.0), 1.5, t.blue); b.fill(rect(x - 6.0, n.r.y + 0.5, 12.0, 12.0), 6.0, t.blue); }).h(14.0).id("film-time").cursor(Cursor::Hand)
        .drag(move |d| (d.phase != Phase::Stop).then(|| act(move |a| { let k = f64::from(((d.at.x - d.r.x) / d.r.w.max(1.0)).clamp(0.0, 1.0)); a.reel_to(k * all); })));
    col().pads(2.0, 12.0, 0.0, 12.0).kid(head).kid(line_at).kid(l)
}
