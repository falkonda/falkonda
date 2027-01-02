//! Windows inside the window: settings, all tools, the keyboard, and questions.
use ecad_say::{Name, Said, Word, say};
use super::V;
use crate::app::*;
use crate::going::{here, line_of, took};
use crate::keys::shown;
use crate::kit::*;
use crate::pace::{Pace, SHOWN};
use crate::set::{Card, Shade, Steer};
use crate::table::{GROUPS, TOOLS};
use crate::theme::*;
use app_picture::CardState;
use app_ui::el::{Cursor, Field, Is, Put, Raw, Side, To, col, draw, field, icon, key, row, stack, text};

use app_ui::geom::{Color, Edges, Rect, pt, rect, rgb, rgba};
use app_ui::scene::{Brush, Inks};
use std::rc::Rc;

pub fn sheet(v: &mut V<'_>) -> Vec<El> {
    match &v.a.sheet {
        None => vec![],
        Some(Sheet::Settings(p)) => settings(v, p),
        Some(Sheet::Keys) => keyboard(v),
        Some(Sheet::Guide) => crate::manual::sheet(v),
        Some(Sheet::Tools) => all_tools(v),
        Some(Sheet::Ready) => ready(v),
        Some(Sheet::Export) => crate::export::sheet(v),
        Some(Sheet::Coming) => crate::foreign::coming(v),
        Some(Sheet::Came) => crate::foreign::came(v),
        Some(Sheet::Tells) => crate::tells::sheet(v),
        Some(Sheet::Ask(q)) => ask(v, q),
    }
}
/// The box in the middle, with the rest of the window dimmed behind it.
pub fn over(v: &V<'_>, w: f32, name: impl ecad_say::Say, body: El) -> Vec<El> {
    let (a, t) = (v.a, v.t);
    let close = || act(|a| { a.sheet = None; a.dirty = true; });
    let c = close();
    let cover = row().cover().round(if a.framed { super::CORNER } else { 0.0 }).fill(rgba(14, 18, 22, 0.26)).solid().raw(move |r, _| matches!(r, Raw::Down(_)).then(|| c.clone()));
    let head = row().pads(17.0, 16.0, 10.0, 24.0).kid(line(name, size(21.0).weight(600), t.ink).grow(1.0)).kid(ib(t, "close", false, close()).tip(say!("Close"), "Esc", ""));
    let e = col().w(w.min(a.size.x - 32.0)).max_h(a.size.y - 48.0).round(14.0).floats(t).fill(t.case).solid().clip().kid(head).kid(body);
    vec![cover, row().cover().align(Put::Center).justify(Put::Center).through().kid(e)]
}

fn ask(v: &V<'_>, q: &Ask) -> Vec<El> {
    let t = v.t;
    let n = q.ways.len();
    let ways = q.ways.iter().map(|(name, look, does)| { let d = does.clone(); btn(t, None, name, *look, act(move |a| { a.sheet = None; (d.0)(a); })).when(*look == Look::Main && n > 0, |e| e.min_w(96.0)) });
    over(v, 440.0, &q.title, col().pads(0.0, 24.0, 20.0, 24.0).gap(20.0).kid(para(q.text.clone(), body(), t.ink2)).kid(row().justify(Put::End).gap(8.0).kids(ways)))
}

// ---- settings ----

const PAGES: [(&str, Said, &str); 10] = [("look", say!("Look"), "sun"), ("access", say!("Accessibility"), "person"), ("uses", say!("Parts and boards"), "case"), ("mouse", say!("Mouse and keys"), "mouse"), ("hands", say!("3D mouse, touch"), "puck"), ("speed", say!("Speed"), "cpu"), ("files", say!("Files"), "folder"), ("new", say!("New versions"), "history"), ("counts", say!("Usage numbers"), "shield"), ("about", say!("About"), "info")];

fn settings(v: &V<'_>, page: &'static str) -> Vec<El> {
    let t = v.t;
    let pages = PAGES.into_iter().filter(|p| match p.0 { "new" => v.a.renews.from.is_some(), "uses" => v.a.guests.maker.is_some(), "counts" => v.a.counts.of.is_some(), "mouse" => v.a.has_parts(), _ => true });
    let nav = col().w(186.0).shrink(0.0).pads(4.0, 8.0, 14.0, 14.0).gap(1.0).kids(pages.map(|(id, name, ic)| {
        let on = page == id;
        let e = row().id(("page", id)).h(34.0).is(Is::Tab).state(on).pad(10.0, 0.0).gap(9.0).round(R2).cursor(Cursor::Hand).click(act(move |a| a.sheet = Some(Sheet::Settings(id)))).kid(icon(ic, 19.0)).kid(line(name, if on { mid() } else { body() }, t.ink));
        if on { e.sits(t).ink(t.ink2) } else { e.ink(t.ink2).hover(t.hover).press(t.press) }
    }));
    let body = match page { "uses" => crate::uses::page(v.a, t), "access" => access(v), "mouse" => mouse(v), "hands" => super::hands::page(v), "speed" => speed(v), "files" => files(v), "new" => new(v), "counts" => crate::counts::page(v.a, t), "about" => about(v), _ => look(v) };
    over(v, 768.0, say!("Settings"), row().h(500.0).align(Put::Fill).kid(nav).kid(col().id(("settings", page)).grow(1.0).scroll().pads(2.0, 24.0, 20.0, 14.0).kid(body)))
}
pub fn group(t: T, name: impl ecad_say::Say) -> El { text(name, bold()).ink(t.ink).margin(14.0, 0.0, 8.0, 0.0) }
pub fn change(f: impl Fn(&mut App) + 'static) -> Act { act(move |a| { f(a); a.keep_settings(); }) }
pub fn setting(t: T, name: impl ecad_say::Say, say: impl ecad_say::Say, e: El) -> El { row().min_h(44.0).gap(18.0).justify(Put::Between).kid(col().grow(1.0).kid(line(name, body(), t.ink)).maybe((!say.english().is_empty()).then(|| para(say, small(), t.ink3)))).kid(e) }

/// A small window in the colours of a look. With `slant` only what lies to the right of a leaning line is drawn.
fn mini(b: &mut Brush<'_>, r: Rect, dark: bool, slant: bool) {
    let (case, side, mid, rim) = if dark { (rgb(0x27292c), rgb(0x45494e), rgb(0x5b6067), rgb(0x303438)) } else { (rgb(0xe4e5e5), rgb(0xffffff), rgb(0xf7f7f6), rgb(0xcfd2d4)) };
    let q = r.inset(Edges::all(5.0));
    let low = rect(q.x + 29.0, q.y + 16.0, q.w - 60.0, q.h - 16.0);
    let cells = [(r, R2, case), (rect(q.x, q.y, q.w, 13.0), 3.0, side.mix(case, 0.3)), (rect(q.x, low.y, 26.0, low.h), 3.0, side), (low, 3.0, mid.mix(rim, 0.45)), (rect(q.right() - 28.0, low.y, 28.0, low.h), 3.0, side.mix(case, 0.3))];
    if !slant {
        for (r, k, c) in cells { b.fill(r, k, c); }
        // light falls on the middle of the stage
        b.cut(low, 3.0);
        for i in 0..7 { b.disc(low.mid(), low.w * (0.62 - 0.08 * i as f32), mid.fade(0.16), 0.0, Color::NONE); }
        b.back();
        return;
    }
    let one = 1.0 / b.scale();
    let edge = |y: f32| r.mid().x + (r.mid().y - y) * 0.268;
    b.cut(r, R2);
    for (c, _, ink) in cells {
        let (mut y, end) = ((c.y / one).round() * one, c.bottom() - one * 0.5);
        while y < end { let x = edge(y + one / 2.0).max(c.x); let whole = (x / one - 0.001).ceil() * one;
            // the pixel that the slanted edge goes through is painted by as much as lies behind it
            if whole > x && whole <= c.right() { b.fill(rect(whole - one, y, one, one), 0.0, ink.fade((whole - x) / one)); }
            if whole < c.right() { b.fill(rect(whole, y, c.right() - whole, one), 0.0, ink); }
            y += one; }
    }
    b.back();
}
pub fn look_cards(v: &V<'_>) -> El {
    let (a, t) = (v.a, v.t);
    let card = |name: Said, s: Shade| {
        let on = a.set.shade == s;
        let pic = draw(move |b, n| { mini(b, n.r, s == Shade::Dark, false); if s == Shade::Auto { mini(b, n.r, true, true); } b.ring(n.r, R2, if on { 2.0 } else if n.hover { 1.0 } else { 0.5 }, if on { t.blue } else { t.line }); }).h(84.0);
        col().id(("shade", name.clone())).is(Is::Choice).state(on).even().max_w(142.0).cursor(Cursor::Hand).click(change(move |a| { a.set.shade = s; a.shade(); })).kid(pic).kid(line(name, body(), t.ink).margin(7.0, 0.0, 0.0, 0.0))
    };
    row().gap(12.0).kid(card(say!("Light", as "colours"), Shade::Light)).kid(card(say!("Dark", as "colours"), Shade::Dark)).kid(card(say!("Like the computer"), Shade::Auto))
}
/// How large everything is.
fn how_large(v: &V<'_>) -> El {
    let (a, t) = (v.a, v.t);
    let sizes = [(0.9, "90 %"), (1.0, "100 %"), (1.15, "115 %"), (1.3, "130 %"), (1.5, "150 %"), (1.75, "175 %"), (2.0, "200 %")];
    let room = a.room.max(1.0);
    col().kid(seg(t, "scale", true, sizes.into_iter().map(|(k, name)| (None, Said::measure(name), (a.set.scale - k).abs() < 0.01, change(move |a| { a.set.scale = k; a.wants.push(Want::Again); }))).collect()).named(say!("Size of everything")))
        .maybe((a.set.scale > room + 0.005).then(|| para(say!("This window has room for {} %. A larger one shows {} %.", (room * 100.0).floor(), (a.set.scale * 100.0).round()), small(), t.ink2).margin(7.0, 0.0, 0.0, 0.0)))
}
/// What helps to see it.
fn to_see(v: &V<'_>) -> [El; 2] {
    let (a, t) = (v.a, v.t);
    // what the desktop asks for holds here, too, and there is nothing to switch then
    let both = |name: Said, say: Said, asked: bool, on: bool, set: fn(&mut App)| {
        let e = setting(t, name, if asked { say!("This computer is set that way") } else { say }, off(knob(t, on || asked), asked));
        if asked { e } else { e.cursor(Cursor::Hand).click(change(move |a| set(a))) }
    };
    [both(say!("More contrast"), say!("Darker words, and lines that stand out"), a.desk.clear, a.set.clear, |a| { a.set.clear = !a.set.clear; a.shade(); }), both(say!("Less motion"), say!("The view jumps instead of gliding"), a.desk.calm, a.set.calm, |a| a.set.calm = !a.set.calm)]
}
fn look(v: &V<'_>) -> El {
    let (a, t) = (v.a, v.t);
    let hints = a.set.hints;
    col().kid(group(t, say!("Colours"))).kid(look_cards(v))
        .kid(group(t, say!("Size of everything"))).kid(how_large(v))
        .kid(col().h(10.0)).kid(setting(t, say!("Names of the buttons"), say!("Shown when the pointer rests on one"), knob(t, hints)).cursor(Cursor::Hand).click(change(move |a| a.set.hints = !hints)))
        .kids(to_see(v))
}
/// Seeing it, hearing it, and working without a mouse.
fn access(v: &V<'_>) -> El {
    let (a, t) = (v.a, v.t);
    let walk = a.set.walk;
    let keys = [(say!("F10"), say!("On to the next part of the window")), (say!("Tab"), say!("On to the next thing in it")), (say!("Space"), say!("Press it. In the picture: click")), (say!("Arrows"), say!("In the picture: move the pointer")), (say!("Page Down"), say!("In the picture: on to the next thing there")), (say!("Ctrl + arrows"), say!("Turn the part")), (say!("Shift F10"), say!("What the right mouse button does")), (say!("Ctrl Space"), say!("Hold something and let it go, as with a mouse"))];
    col().kid(group(t, say!("To see it better"))).kid(how_large(v)).kid(col().h(8.0)).kids(to_see(v))
        .kid(group(t, say!("Without a mouse")))
        .kid(if a.listens { setting(t, say!("Tab goes through the whole window"), say!("So it is while a screen reader runs"), off(knob(t, true), true)) } else { setting(t, say!("Tab goes through the whole window"), say!("Otherwise it hides the panels beside a part"), knob(t, walk)).cursor(Cursor::Hand).click(change(move |a| a.set.walk = !walk)) })
        .kid(col().margin(6.0, 0.0, 0.0, 0.0).kids(keys.map(|(k, s)| row().min_h(27.0).gap(10.0).kid(text(k, size(14.0).weight(600)).ink(t.ink).w(118.0).shrink(0.0)).kid(para(s, body(), t.ink2).grow(1.0)))))
        .kid(para(say!("Screen readers need no setting. NVDA, Narrator and Orca find Falkonda by themselves."), body(), t.ink2).margin(10.0, 0.0, 0.0, 0.0))
}

/// Every program as a card: which button turns, and which one moves.
pub fn steer_cards(v: &V<'_>, tall: bool) -> El {
    let (a, t) = (v.a, v.t);
    let card = |s: Steer| {
        let on = a.set.steer == s;
        let (turn, go) = s.says();
        let one = |says: Said, what: Said| {
            let w = says.english().to_lowercase();
            let ic = if w.contains("middle") && !w.contains("left") { "mousem" } else if w.contains("right") { "mouser" } else { "mousel" };
            let held = says.english().split_once(" + ").map_or(Said::default(), |(k, _)| Said::name(k.to_string()));
            let what = Said::join([held, what], " + ");
            row().gap(if tall { 7.0 } else { 8.0 }).kid(icon(ic, 32.0).thick(1.0).inks(Inks { ink: t.ink3, new: t.blue, gone: t.ink3 }).margin(0.0, -4.5, 0.0, -4.5)).kid(if tall { line(what, size(13.0), t.ink2) } else { para(what, size(13.0), t.ink2).high(1.2).max_w(48.0) })
        };
        let e = col().id(("steer", s.name())).is(Is::Choice).state(on).even().round(R3).pads(11.0, if tall { 8.0 } else { 10.0 }, 10.0, if tall { 12.0 } else { 11.0 }).gap(7.0).fill(t.field).cursor(Cursor::Hand).click(change(move |a| a.set.steer = s)).kid(line(s.name(), bold(), t.ink)).kid(if tall { col().gap(5.0) } else { row().gap(8.0) }.kid(one(turn, say!("turn"))).kid(one(go, say!("move"))));
        if on { e.ring(2.0, t.blue) } else { e.ring(0.5, t.line).hover_ring(1.0, t.blue_line) }
    };
    let all = Steer::ALL;
    col().gap(8.0).kid(row().gap(8.0).align(Put::Fill).kids(all[..3].iter().map(|s| card(*s)))).kid(row().gap(8.0).align(Put::Fill).kids(all[3..].iter().map(|s| card(*s))))
}
fn mouse(v: &V<'_>) -> El {
    let (a, t) = (v.a, v.t);
    col().kid(group(t, say!("Steer like"))).kid(steer_cards(v, false))
        .kid(para(say!("Dragging with the left button on the empty stage always turns the view, and the wheel zooms."), small(), t.ink3).margin(10.0, 0.0, 4.0, 0.0))
        .kid(group(t, say!("Keys"))).kid(setting(t, if a.set.keys.is_empty() { say!("Letters as in Fusion 360") } else { say!("Letters as in Fusion 360, some moved") }, &say!("{} extrudes, {} makes a hole, {} makes a fillet", shown("E"), shown("H"), shown("F")), btn(t, Some("keyboard"), say!("See them all"), Look::Plain, act(|a| a.open_keys()))))
}

/// What renders the realistic pictures just now.
fn rendered_by(card: bool) -> Said {
    match app_picture::card_state() {
        CardState::Off if !card => say!("The processor renders them alone."),
        CardState::Off => say!("Nothing is rendered now, so the graphics card rests. It starts by itself when you open Picture. It takes a card from NVIDIA, from 2018 or later."),
        CardState::Preparing => say!("The graphics card is getting ready, which takes up to a few minutes the first time. Until then the processor renders."),
        CardState::Ready(name) => say!("Now rendered by {name}, together with the processor."),
        CardState::Missing => say!("The processor renders them: this computer has no card for it. It takes one from NVIDIA, from 2018 or later."),
        CardState::Failed(why) => say!("The processor renders them, because the graphics card failed: {}.", Word(&why)),
    }
}

fn speed(v: &V<'_>) -> El {
    let (a, t) = (v.a, v.t);
    let card = a.set.card;
    col().kid(group(t, say!("Drawing this window"))).kid(seg(t, "card", true, vec![(None, say!("Automatic"), card == Card::Auto, change(|a| { a.set.card = Card::Auto; a.wants.push(Want::Again); })), (None, say!("The fast card"), card == Card::Fast, change(|a| { a.set.card = Card::Fast; a.wants.push(Want::Again); })), (None, say!("The one that saves power"), card == Card::Thrifty, change(|a| { a.set.card = Card::Thrifty; a.wants.push(Want::Again); }))]))
        .kid(para(match a.card.strip_prefix(crate::window::PROCESSOR) { Some(c) => say!("Now drawn by the processor{c}."), None => say!("Now drawn by {}.", a.card) }.then(if a.card.starts_with(crate::window::PROCESSOR) { say!("No graphics card can be used here, so large parts move slowly. Often only its driver is missing.") } else if a.card_sleeps && !a.card_waits { say!("The fast card was asleep when the program began, and Automatic does not wake it. Choose \"The fast card\" to wake it now.") } else { say!("Automatic takes the fast card, but does not wake it when it sleeps, since that takes two seconds.") }, " "), small(), t.ink3).margin(7.0, 0.0, 0.0, 0.0))
        .maybe(a.card_waits.then(|| setting(t, say!("The fast card needs a restart"), say!("Your project opens again afterwards"), btn(t, None, say!("Restart now"), Look::Main, act(|a| a.restart_same())))))
        .maybe(a.has_parts().then(|| building(v)))
        .maybe(a.pace.as_ref().map(|p| pace(t, p)))
}
/// What renders the pictures of parts, and what builds them.
fn building(v: &V<'_>) -> El {
    let (a, t) = (v.a, v.t);
    let all = std::thread::available_parallelism().map_or(4, |n| n.get());
    let n = a.set.threads();
    let mut cells = row().gap(4.0);
    for i in 1..=all { let on = i <= n; let e = row().id(("core", i)).even().h(24.0).round(4.0).cursor(Cursor::Hand).tip(if i == all { say!("All of them") } else { say!("{n} core|{n} cores", n = i) }, "", "").click(change(move |a| { a.set.cores = if i == all { 0 } else { i as u32 }; kern_occt::set_threads(i); })); cells = cells.kid(if on { e.fill(t.blue) } else { e.fill(t.well).hover(t.hover) }); }
    let last = a.work().and_then(|w| w.built.as_ref().map(|b| b.ms));
    col().kid(group(t, say!("Realistic pictures"))).kid(switch(t, say!("Render on the graphics card"), a.set.shiny, change(|a| { a.set.shiny = !a.set.shiny; a.pic_card(); })))
        .kid(para(rendered_by(a.set.shiny), small(), t.ink3).margin(7.0, 0.0, 0.0, 0.0))
        .kid(group(t, say!("Building shapes"))).kid(row().min_h(30.0).justify(Put::Between).kid(line(say!("Processor cores"), body(), t.ink)).kid(text(say!("{n} of {all}"), mid().even()).ink(t.ink))).kid(cells)
        .kid(para(say!("The screen always comes first, so it stays smooth while the cores work."), small(), t.ink3).margin(7.0, 0.0, 0.0, 0.0))
        .maybe(last.map(|ms| row().margin(16.0, 0.0, 0.0, 0.0).min_h(36.0).justify(Put::Between).kid(line(say!("The part was last built in {} ms", fmt(ms, if ms < 100.0 { 1 } else { 0 })), body(), t.ink2)).kid(btn(t, None, say!("Build it anew"), Look::Plain, act(|a| a.build_anew())))))
}

/// The time each of the last pictures took, beside the time the screen gives them.
fn pace(t: T, p: &Pace) -> El {
    let (every, list): (f64, Vec<f64>) = (p.every, p.took().collect());
    let bars = draw(move |b, n| {
        let (r, one) = (n.r, n.r.w / SHOWN as f32);
        let k = r.h * 0.5 / every as f32;
        for (i, ms) in list.iter().enumerate() { let h = (*ms as f32 * k).clamp(1.0, r.h); b.fill(rect(r.x + i as f32 * one, r.bottom() - h, one - 2.4, h), 1.0, t.ink3.fade(0.75)); }
        let y = r.bottom() - r.h * 0.5;
        b.line(pt(r.x, y), pt(r.right(), y), 1.5, t.blue);
    }).h(76.0).margin(4.0, 0.0, 0.0, 0.0);
    col().kid(group(t, say!("This window, right now")))
        .kid(row().min_h(30.0).justify(Put::Between).kid(line(say!("Pictures per second"), body(), t.ink)).kid(text(p.rate().map_or("–".into(), |r| fmt(r, 0)), mid().even()).ink(t.ink)))
        .kid(bars)
        .kid(para(say!("Each bar is the work for one picture. As long as it stays below the blue line, {} ms, this screen shows all of its {} pictures per second.", fmt(every, 1), fmt(1e3 / every, 0)), small(), t.ink3).margin(7.0, 0.0, 0.0, 0.0))
}

fn files(v: &V<'_>) -> El {
    let (a, t) = (v.a, v.t);
    let place = a.homes.projects();
    let shown = crate::files::short(&place);
    let now = a.file.path.as_ref().map(|p| crate::files::short(p));
    col().kid(group(t, say!("Where projects are kept"))).kid(setting(t, Name(&shown), say!("Everything stays on this computer"), btn(t, Some("folder"), say!("Open the folder"), Look::Plain, act(move |a| a.open_folder(&place)))))
        .maybe(now.map(|p| setting(t, say!("This project"), Name(&p), btn(t, None, say!("Save as"), Look::Plain, act(|a| { a.sheet = None; a.save_as(); })))))
        .kid(group(t, say!("Saving"))).kid(para(say!("Every change is saved a moment after you make it. The last 30 versions of a project are kept beside it, so you can always go back."), body(), t.ink2))
}

/// A new version is ready: what it brings in a few words, and when to restart. It hangs from its sign in the bar.
fn ready(v: &V<'_>) -> Vec<El> {
    let (a, t) = (v.a, v.t);
    let Some((new, _)) = a.sign_of_new() else { return vec![] };
    let cover = row().cover().solid().raw(|r, _| matches!(r, Raw::Down(_)).then(|| act(|a| { a.sheet = None; a.dirty = true; })));
    let news = a.renews.now.notes.as_ref().map(|n| crate::renew::points(&n.1)).unwrap_or_default();
    let all = if news.is_empty() { say!("What is new") } else { say!("All that is new") };
    let list = (!news.is_empty()).then(|| col().gap(5.0).margin(10.0, 0.0, 0.0, 0.0).kids(news.into_iter().map(|l| row().align(Put::Start).gap(9.0).kid(text("•", body()).ink(t.ink3)).kid(para(l, body(), t.ink).grow(1.0)))));
    let busy = a.at_work();
    let fate = match &busy { Some(w) => para(w.clone(), small(), t.amber), None => para(say!("Your project opens again. You are asked first about a board that is not saved."), small(), t.ink2) };
    let e = col().w(360.0_f32.min(a.size.x - 16.0)).pads(16.0, 18.0, 16.0, 18.0).round(R3).floats(t).solid()
        .kid(text(say!("{} {new} is ready", crate::who().name), size(17.0).weight(600)).ink(t.ink)).maybe(list)
        .kid(row().margin(12.0, 0.0, 0.0, 0.0).kid(link(t, all, act(|a| a.show_new())))).kid(fate.margin(14.0, 0.0, 0.0, 0.0))
        .kid(row().margin(16.0, 0.0, 0.0, 0.0).gap(8.0).justify(Put::End).kid(btn(t, None, say!("Later"), Look::Plain, act(|a| a.restart_later()))).kid(btn(t, None, say!("Restart and update"), Look::Main, act(|a| a.restart(false)))));
    vec![cover, e.hang(To::Key(key("new version")), Side::Below, 6.0)]
}

/// New versions of the program: what there is, what is new in it, and how to go back.
fn new(v: &V<'_>) -> El {
    use crate::renew::{Step, ago};
    let (a, t) = (v.a, v.t);
    let (me, own, n) = (crate::who().name, crate::who().version, &a.renews.now);
    let looked = |never: Said| n.looked.map_or(never, |s| say!("Looked for a new one {}.", ago(s)));
    let look = |name: Said| Some(btn(t, None, name, Look::Main, act(|a| a.renew(|r| r.look()))));
    let page = a.renews.from.as_ref().map(|r| r.page());
    let (says, more, main) = match &n.step {
        Step::Quiet => (say!("This is {me} {own}"), n.left.as_ref().map_or_else(|| looked(say!("Nobody has looked for a new one yet.")), |v| say!("You are back from {v}, so that one only comes when you look for it.")), look(say!("Look now"))),
        Step::Looking => (say!("This is {me} {own}"), say!("Looking for a new one…"), None),
        Step::Newest => (say!("{me} {own} is the newest version"), looked(Said::default()), look(say!("Look again"))),
        Step::Found(new) => (say!("{me} {new} is out"), say!("You have {own}. The new one is {} MB.", n.size), Some(btn(t, None, say!("Get it"), Look::Main, act(|a| a.renew(|r| r.fetch()))))),
        Step::Coming(new, share) if here(*share) => (say!("{me} {new} is on its way"), took(a.been("renew")).map_or(say!("All of it is here. Checking and unpacking it. You can go on with your work."), |t| say!("All of it is here. Checking and unpacking it, {t}. You can go on with your work.")), None),
        Step::Coming(new, share) => (say!("{me} {new} is on its way"), say!("{:.0} % of {} MB is here. You can go on with your work.", (share * 100.0).floor(), n.size), None),
        Step::Ready(new) => (say!("{me} {new} is ready"), say!("You have {own}. Restarting takes a moment, and your project opens again."), Some(btn(t, None, &say!("Restart into {new}"), Look::Main, act(|a| a.restart(false))))),
        Step::Failed(why) => (say!("This is {me} {own}"), Said::known(why.clone()).sentence(), look(say!("Try again"))),
    };
    let bad = matches!(n.step, Step::Failed(_));
    let bar = match n.step { Step::Looking => Some(None), Step::Coming(_, s) => Some(Some(s).filter(|s| !here(*s))), _ => None }.map(|s| line_of(a, t, s, s.is_none()).margin(8.0, 0.0, 0.0, 0.0));
    // what is new in the one that waits, or else in the one of now. Without that, what will happen
    let (head, lines) = n.notes.clone().filter(|l| !l.1.is_empty()).map_or_else(|| (say!("When there is a new one"), HOW.to_vec()), |(v, l)| (say!("What is new in {v}"), l.into_iter().map(Said::name).collect()));
    let on = a.set.renew;
    col().kid(group(t, &says)).kid(if bad { note(t, Mood::Warn, &more, vec![]) } else { para(more, body(), t.ink2) }).maybe(bar)
        .kid(row().margin(12.0, 0.0, 0.0, 0.0).gap(8.0).wrap().maybe(main).maybe(n.before.as_ref().map(|b| btn(t, None, &say!("Go back to {b}"), Look::Plain, act(|a| a.restart(true))))).maybe(page.filter(|_| bad).map(|p| btn(t, None, say!("Get it by hand"), Look::Plain, act(move |a| a.open_folder(std::path::Path::new(p)))))))
        .kid(group(t, &head)).kids(lines.iter().filter(|l| !l.is_empty()).map(|l| para(l.clone(), body(), t.ink2).margin(0.0, 0.0, 4.0, 0.0)))
        .kid(group(t, say!("By itself"))).kid(switch(t, say!("Get new versions automatically"), on, change(move |a| { a.set.renew = !on; a.renew(|r| r.alone(!on)); })))
        .kid(para(say!("Every few hours it asks GitHub for the newest version, and tells nothing about you or your projects. You decide when to restart."), small(), t.ink3).margin(7.0, 0.0, 0.0, 0.0))
}
const HOW: [Said; 3] = [say!("• It is fetched while you work, and nothing changes until you restart."), say!("• Your projects and settings stay. You are asked about a board that is not saved."), say!("• This version is kept. If the new one does not open, this one comes back.")];

fn about(v: &V<'_>) -> El {
    let t = v.t;
    let row_of = |name: Said, law: Said, say: Said| col().pad(0.0, 8.0).line_top(t.line2).kid(row().gap(10.0).justify(Put::Between).kid(line(name, bold(), t.ink)).kid(text(law, small()).ink(t.ink3))).kid(para(say, size(14.0), t.ink2));
    // no logo here: the one in the bar stays in sight, and one is enough
    col().kid(row().margin(8.0, 0.0, 14.0, 0.0).kid(col().kid(text(crate::who().name, size(20.0).weight(600)).ink(t.ink)).kid(text(say!("Version {}", crate::who().version), body()).ink(t.ink2))))
        .kid(row().margin(0.0, 0.0, 14.0, 0.0).kid(link(t, say!("Report a problem"), act(|a| a.open_tells(None)))))
        .kid(group(t, say!("What it is made of")))
        .kid(row_of(Said::same("OCCT-Rust"), say!("LGPL 2.1 with exception"), say!("The kernel. It builds the exact shapes and reads and writes STEP. A project of its own, by Thrivima-Labs: any program can use it.")))
        .kid(row_of(say!("Everything around it"), say!("GPL 3 or later"), say!("The window, the drawing of parts, the sketches and the steps.")))
        .kid(row_of(Said::same("Falkonda eCAD"), say!("GPL 3 or later"), say!("Reads circuit boards for the case around them. It began as a port of KiCad.")))
        .kid(row_of(Said::same("Falkonda-render"), Said::same("Apache 2.0"), say!("Makes the realistic pictures. A port of Blender's Cycles, with the networks of Intel's Open Image Denoise against noise.")))
        .kid(row_of(Said::same("cadmpeg"), Said::same("Apache 2.0"), say!("Takes the files of Fusion 360, SolidWorks, FreeCAD, IGES, Rhino, Parasolid and ACIS apart, and puts new ones together. It runs beside this program.")))
        .kid(row_of(Said::same("acadrust"), Said::same("MPL 2.0"), say!("Reads the drawings of AutoCAD. Its source is at crates.io.")))
        .kid(row_of(Said::same("winit, wgpu, harfrust, skrifa"), Said::same("MIT, Apache 2.0"), say!("Open the window, speak to the graphics card, and set the type.")))
        .kid(row_of(Said::same("anvil-3dmouse, async-hid"), Said::same("MIT"), say!("Understand what 3D mice say, and listen to them without a driver.")))
        .kid(row_of(Said::same("Ubuntu Sans"), Said::same("Ubuntu Font Licence 1.0"), say!("The letters, by Canonical and Dalton Maag.")))
}

/// Every tool on one sheet, right below the button that opens it. The part stays in sight.
fn all_tools(v: &V<'_>) -> Vec<El> {
    let (a, t) = (v.a, v.t);
    let close = act(|a| { a.sheet = None; a.dirty = true; });
    let cover = row().cover().solid().raw({ let c = close.clone(); move |r, _| matches!(r, Raw::Down(_)).then(|| c.clone()) });
    let find = field(Field { text: a.filter.clone(), hint: say!("Filter, or a word from another program"), ty: body(), color: t.ink, hint_color: t.ink3, mark: t.blue_soft, put: Put::Start, change: Some(Rc::new(|s| act(move |a| { a.filter = s.clone(); a.dirty = true; }))), enter: Some(Rc::new(|_| act(|a| if let Some(q) = meant(&a.filter) { a.start(q.id); }))), leave: None, cancel: Some(close) })
        .id("filter").h(46.0).grow(1.0);
    let head = row().h(46.0).shrink(0.0).pad(18.0, 0.0).gap(12.0).kid(icon("search", 20.0).ink(t.ink2)).kid(find);
    let list: Vec<_> = GROUPS.iter().map(|g| (g, of_group(g, &a.filter))).filter(|g| !g.1.is_empty()).collect();
    // as many columns as all tools need to be in sight, whatever is typed, so that the sheet keeps its width
    let n = columns(&GROUPS.iter().map(|g| of_group(g, "").len() + 2).collect::<Vec<_>>(), a.size);
    let put = spread(&list.iter().map(|g| g.1.len() + 2).collect::<Vec<_>>(), n);
    let first = meant(&a.filter).map(|q| q.id);
    let cols = (0..n).map(|c| col().even().kids(list.iter().zip(&put).filter(|x| *x.1 == c).map(|((name, l), _)| {
        col().pad(0.0, 6.0).kid(text(name, size(13.5).weight(500)).ink(t.ink3).margin(2.0, 0.0, 4.0, 8.0)).kids(l.iter().map(|q| {
            let id = q.id;
            let e = row().id(("all", id)).h(34.0).pad(8.0, 0.0).gap(9.0).round(R2).cursor(Cursor::Hand).press(t.press);
            // what Enter takes
            let e = if first == Some(id) { e.fill(t.blue_soft) } else { e.hover(t.hover) };
            // one that has nothing to work on yet stands back, and says what it waits for
            let waits = a.lacks(id);
            let (sign, name) = if waits.is_some() { (t.ink3.fade(0.7), t.ink3) } else { (t.ink2, t.ink) };
            let also = if q.also.is_empty() { Said::default() } else { say!("Also known as {}", q.also) };
            e.click(act(move |a| a.start(id))).kid(icon(q.icon, 22.0).ink(sign)).kid(line(&q.name, body(), name).grow(1.0)).kid(keys(t, &q.key()))
                .tip(&q.say, "", match waits { Some(w) => w.then(also, "\n"), None => also })
        }))
    })));
    let inside = if list.is_empty() { row().h(90.0).justify(Put::Center).kid(text(say!("No tool matches"), body()).ink(t.ink3)) } else { row().align(Put::Start).gap(8.0).kids(cols) };
    let e = col().w(16.0 + COLUMN * n as f32).round(R3).floats(t).solid().clip().kid(head).kid(col().id("tools").scroll().shrink(1.0).line_top(t.line2).pads(8.0, 10.0, 14.0, 10.0).kid(inside));
    vec![cover, e.hang(To::Key(key(("tool", "all"))), Side::BelowEnd, 4.0)]
}
fn of_group(g: &Said, filter: &str) -> Vec<&'static crate::table::Tool> { TOOLS.iter().filter(|q| q.group == *g && fits(q, filter)).collect() }
fn fits(q: &crate::table::Tool, s: &str) -> bool { s.trim().is_empty() || crate::find::of_tool(s, q) > 0.0 }
/// The tool that fits best to what is typed.
fn meant(s: &str) -> Option<&'static crate::table::Tool> { if s.trim().is_empty() { return None; } TOOLS.iter().map(|q| (crate::find::of_tool(s, q), q)).filter(|x| x.0 > 0.0).reduce(|a, b| if b.0 > a.0 { b } else { a }).map(|x| x.1) }
/// How wide a column of tools is, with the gap beside it.
const COLUMN: f32 = 186.0;
/// How many columns it takes until the longest one is in sight: four to seven, and no more than the window has room for.
fn columns(high: &[usize], window: app_ui::geom::Pt) -> usize {
    let room = (((window.x - 40.0) / COLUMN) as usize).clamp(4, 7);
    let tall = |n: usize| { let mut s = vec![0usize; n]; for (c, h) in spread(high, n).into_iter().zip(high) { s[c] += h; } s.into_iter().max().unwrap_or(0) as f32 * 34.0 };
    (4..room).find(|n| tall(*n) + 92.0 <= window.y).unwrap_or(room)
}
/// Which of so many columns each group stands in: in their order, and the longest column as short as it can be.
fn spread(high: &[usize], columns: usize) -> Vec<usize> {
    let mut best = ((usize::MAX, usize::MAX), vec![]);
    // every way to go on to the next column before some of the groups
    for steps in 0u32..1 << high.len().saturating_sub(1).min(16) {
        if steps.count_ones() as usize >= columns { continue; }
        let (mut at, mut sum, mut c) = (vec![], vec![0usize; columns], 0);
        for (i, h) in high.iter().enumerate() {
            if i > 0 && steps >> (i - 1) & 1 == 1 { c += 1; }
            at.push(c);
            sum[c] += h;
        }
        let k = (sum.iter().copied().max().unwrap_or(0), sum.iter().map(|s| s * s).sum());
        if k < best.0 { best = (k, at); }
    }
    best.1
}

// ---- the keyboard ----

/// Every key on one page. The real keyboard drives the drawn one, and every letter can be moved to another tool.
fn keyboard(v: &V<'_>) -> Vec<El> {
    let (a, t) = (v.a, v.t);
    let p = &a.keys;
    let shift = p.shift || a.mods.shift;
    let (now, moving) = (&a.moved[p.sketch as usize], p.moving.is_some());
    // while a tool looks for a key, all of them offer themselves
    let near = if moving { (2.0, t.blue) } else { (1.5, t.blue_line) };
    let look = |e: El, has: bool, on: bool| if on { e.fill(t.blue_soft).ring(2.0, t.blue) } else if has { e.sits(t).hover_ring(near.0, near.1) } else { if moving { e.ring(1.5, t.blue_line) } else { e.ring(1.0, t.line) }.hover_ring(near.0, near.1) };
    let hand = |e: El, k: String| {
        let (k1, k2) = (k.clone(), k.clone());
        e.id(("cap", k.clone())).round(8.0).cursor(Cursor::Hand).click(act(move |a| { a.key_hit(k.clone()); })).enter(act(move |a| a.keys.over = Some(k1.clone()))).leave(act(move |a| if a.keys.over.as_ref() == Some(&k2) { a.keys.over = None; }))
    };
    let cap = |c: char| {
        let k = if shift { ecad_say::plain!("Shift {c}") } else { c.to_string() };
        let has = now.on(p.sketch, &k);
        let on = match &p.moving { Some(m) => m.1 == k, None => p.cur.as_ref() == Some(&k) };
        let e = stack().size(75.0, 62.0).kid(text(c.to_string(), size(14.0).weight(600)).ink(if has.is_some() { t.ink } else { t.ink3 }).abs(Some(8.0), Some(4.0), None, None))
            .maybe(has.as_ref().map(|h| icon(h.1, 22.0).ink(t.ink2).abs(None, Some(6.0), Some(7.0), None))).maybe(has.as_ref().map(|h| para(&h.2, size(13.0), t.ink2).high(1.05).abs(Some(8.0), None, Some(4.0), Some(6.0))));
        look(hand(e, k), has.is_some(), on)
    };
    let flip = { let e = row().id("cap-shift").size(64.0, 62.0).align(Put::Start).pads(4.0, 0.0, 0.0, 8.0).round(8.0).cursor(Cursor::Hand).kid(text("Shift", size(13.0).weight(600)).ink(if shift { t.ink } else { t.ink3 })).click(act(|a| { a.keys.shift = !a.keys.shift; (a.keys.cur, a.keys.news) = (None, None); })); if shift { e.fill(t.blue_soft).ring(2.0, t.blue) } else { e.ring(1.0, t.line).hover_ring(1.5, t.blue_line) } };
    let space = { let e = row().size(380.0, 44.0).margin(0.0, 0.0, 0.0, 130.0).own(Put::Start).pad(8.0, 0.0).gap(12.0).kid(text("Space", size(14.0).weight(600)).ink(t.ink)).kid(line(say!("Ring of tools"), size(13.0), t.ink2)); look(hand(e, "Space".into()), true, !moving && p.cur.as_deref() == Some("Space")) };
    let board = col().gap(6.0).kid(row().gap(6.0).kids("QWERTYUIOP".chars().map(cap))).kid(row().gap(6.0).pads(0.0, 0.0, 0.0, 26.0).kids("ASDFGHJKL".chars().map(cap))).kid(row().gap(6.0).kid(flip).kids("ZXCVBNM".chars().map(cap))).kid(space);
    // the key under the pointer, or the one that was pressed
    let says = |ic: Option<&'static str>, s: Said| row().grow(1.0).gap(13.0).maybe(ic.map(|i| icon(i, 26.0).ink(t.ink))).kid(marked(s, body(), t.ink2, t.ink).wrap().grow(1.0));
    let tell = match (p.over.as_ref().or(p.cur.as_ref()), &p.moving, &p.news) {
        (_, Some((name, from)), _) => says(now.on(p.sketch, from).map(|q| q.1), say!("Press the key you want for **{}**. If it is taken, the two trade places.", Word(name))).kid(btn(t, None, say!("Cancel"), Look::Plain, act(|a| a.keys.moving = None))),
        (_, None, Some(n)) if p.over.is_none() => says(Some("check"), Said::from(n)).maybe((!a.set.keys.is_empty()).then(|| btn(t, None, say!("Undo"), Look::Plain, act(|a| a.old_keys(false))))),
        (None, ..) => says(None, say!("Press a key, or point at one, to see what it does.")),
        (Some(k), ..) if k == "Space" => says(None, say!("**Space**   Common tools in a ring around the pointer. The right button opens it too.")),
        (Some(k), ..) => {
            let (held, bare) = (p.cur.as_ref() == Some(k), now.bare(p.sketch));
            let k1 = k.clone();
            match now.on(p.sketch, k) {
                Some(h) => says(Some(h.1), say!("**{k}   {}**   {}", h.2, h.3)).maybe(held.then(|| btn(t, None, say!("Use another key"), Look::Plain, act(move |a| a.keys.moving = Some((h.2.english().into(), k1.clone())))))),
                None => says(None, say!("**{k}**   Free here")).maybe((held && !bare.is_empty()).then(|| btn(t, None, say!("Give it to a tool"), Look::Plain, act(move |a| {
                    // a long list is read by its first letters
                    let mut bare = bare.clone();
                    bare.sort_by_key(|q| app_ui::tongue::shown(&q.2).to_string());
                    let l = bare.iter().map(|q| { let (name, k) = (q.2.clone(), k1.clone()); entry(Some(q.1), name.clone(), act(move |a| a.new_rule(name.english(), &k, None))) }).collect();
                    a.open_menu(To::Key(key("give")), Side::BelowEnd, l);
                })).id("give"))),
            }
        }
    };
    let place = |s: bool| act(move |a| a.keys = KeyPage { sketch: s, ..Default::default() });
    let list = |wide: f32, l: &[(Said, Said)]| col().gap(0.0).kids(l.iter().map(|(k, s)| row().min_h(28.0).gap(10.0).kid(text(k, size(14.0).weight(600)).ink(t.ink).w(wide)).kid(line(s, body(), t.ink2))).collect::<Vec<_>>());
    let more = row().align(Put::Start).gap(22.0).line_top(t.line2).pads(12.0, 24.0, 20.0, 24.0)
        .kid(list(50.0, &[(Said::same("Enter"), say!("Accept")), (Said::same("Esc"), say!("Back out, step by step")), (Said::same("Ctrl Z"), say!("Undo")), (Said::same("Ctrl Y"), say!("Redo")), (Said::same("Del"), say!("Delete what is picked"))]).even())
        .kid(list(112.0, &[(say!("Shift + click"), say!("Pick more")), (say!("Digits"), say!("Change the main number")), (say!("Up, Down"), say!("Change a number by one")), (Said::same("Tab"), say!("Next number, or hide panels")), (Said::same("F6"), say!("Fit to window"))]).w(326.0))
        .kid(list(50.0, &[(Said::same("Ctrl K"), say!("Find or do anything")), (Said::same("Ctrl E"), say!("Export")), (Said::same("Ctrl H"), say!("Versions")), (Said::same("Ctrl O"), say!("Open a file")), (Said::same("?"), say!("This page"))]).even());
    let e = col().pads(0.0, 24.0, 0.0, 24.0).kid(para(say!("Where Fusion 360 has a letter for a tool, it is the same one here."), body(), t.ink2).margin(0.0, 0.0, 14.0, 0.0))
        .kid(row().margin(0.0, 0.0, 14.0, 0.0).justify(Put::Between).kid(seg(t, "keys-of", false, vec![(None, say!("Part"), !p.sketch, place(false)), (None, say!("Sketch"), p.sketch, place(true))])).maybe((!a.set.keys.is_empty()).then(|| link(t, say!("Back to the Fusion keys"), act(|a| a.old_keys(true)))))).kid(board).kid(row().min_h(64.0).kid(tell));
    over(v, 860.0, say!("Shortcuts"), col().id("keys").scroll().shrink(1.0).kid(e).kid(more))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_groups_fill_the_columns_in_their_order() {
        // shape, ready shapes | holes, edges | copies, bodies | direct edits, helpers, look and check
        assert_eq!(spread(&[7, 7, 3, 6, 4, 5, 3, 3, 4], 4), [0, 0, 1, 1, 2, 2, 3, 3, 3]);
        assert_eq!(spread(&[3, 4], 4), [0, 1]);
        assert!(spread(&[], 4).is_empty());
        let now: Vec<usize> = GROUPS.iter().map(|g| of_group(g, "").len() + 2).collect();
        for n in 4..8 {
            let put = spread(&now, n);
            assert!(put.windows(2).all(|w| w[1] == w[0] || w[1] == w[0] + 1) && put[0] == 0 && put.last() == Some(&(n - 1)), "{put:?}");
        }
        // a wide window shows all at once, a small one keeps four and scrolls
        assert!(columns(&now, app_ui::geom::pt(1600.0, 940.0)) > 4);
        assert_eq!((columns(&now, app_ui::geom::pt(800.0, 940.0)), columns(&[5, 5, 5, 5], app_ui::geom::pt(1600.0, 940.0))), (4, 4));
        // a word another program uses finds the tool
        assert!(GROUPS.iter().flat_map(|g| of_group(g, "fillet")).any(|q| q.id == "round"));
    }

}
