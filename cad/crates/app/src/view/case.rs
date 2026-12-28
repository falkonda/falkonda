//! The card of a case: the board it is made for, what changed on it, the openings, and what holds it together.
use super::V;
use super::tool::{big, set, small_num};
use crate::kit::*;
use crate::num::doc;
use crate::theme::*;
use crate::work::Work;
use app_case::{order, along_now, Change, Fit, Level, Over, Set};
use app_doc::Step;
use app_doc::case::{Case, Hold, Kind, Look as Way, Thing, Way as Open};
use app_doc::steps::{Does, Key, Num};
use app_ui::el::{Cursor, Put, col, icon, row, text};

/// Changes the case of the open card.
fn put(f: impl Fn(&mut Case) + 'static) -> Act { set(move |d| if let Does::Case(c) = d { f(c); }) }
fn who(t: &Thing) -> String { format!("{} {}", t.name, t.id) }
fn wall(l: Way) -> &'static str { match l { Way::Front => "in front", Way::Right => "right", Way::Back => "at the back", Way::Left => "left", Way::Up => "in the lid" } }

pub fn fields(v: &V<'_>, w: &Work, s: &Step, c: &Case) -> El {
    let (a, t, b) = (v.a, v.t, &c.board);
    let n = |k: &'static str| doc(s.id, Key::new(k));
    let small_say = |s: String| para(s, small(), t.ink2);
    let fit = w.fit_of(s.id);
    let mut e = col();
    if let Some(q) = a.news_of(s.id) { e = e.kid(news(v, s.id, &q.what.board, &q.what.case)); }

    // the board, and the case as a whole
    let mut l = section(t, true).kid(row().gap(8.0).min_h(34.0).kid(col().grow(1.0).kid(line(b.name.clone(), mid(), t.ink)).kid(small_say(format!("{} × {} mm, {}", fmt(b.w, 1), fmt(b.d, 1), count(b.pegs.len(), "screw hole", "screw holes")))))
        .maybe(a.guests.maker.is_some().then(|| { let p = std::path::PathBuf::from(&b.file); ib(t, "board", false, act(move |a| a.open_guest(Some(&p), false))).tip("Open this board", "", "In a tab beside this one") }))
        .kid(ib(t, "import", false, { let id = s.id; act(move |a| a.swap_board(id)) }).tip("Another board", "", "The case stays as it is set and follows the other board")));
    match a.lost_board(s.id) {
        Some(why) => { let id = s.id; l = l.kid(note(t, Mood::Warn, &match why { Some(e) if a.has_looks(s.id) => format!("The file changed, but it cannot be read: {e}. The case keeps the board from before."), Some(e) => format!("The board cannot be read: {e}. Boxes stand for its parts."), None => format!("{} is not in its place any more. {}The case is complete.", b.file.rsplit(['/', '\\']).next().unwrap_or(&b.file), if a.has_looks(s.id) { "" } else { "Boxes stand for its parts. " }) }, vec![chip(t, None, "Find it", act(move |a| a.swap_board(id)))]).margin(6.0, 0.0, 0.0, 0.0).tip("The file", "", &b.file)); }
        None if a.set_aside(s.id) => { let id = s.id; l = l.kid(note(t, Mood::Plain, "A newer state of the board waits.", vec![chip(t, None, "Show what changed", act(move |a| a.now_yes(id)))]).margin(6.0, 0.0, 0.0, 0.0)); }
        None => for q in a.board_notes(s.id) { l = l.kid(note(t, Mood::Plain, &q, vec![]).margin(6.0, 0.0, 0.0, 0.0)); },
    }
    if let Some((set, f)) = &fit { l = outside(v, s, c, set, f, l); }
    l = l.kid(row().margin(6.0, 0.0, 0.0, 0.0).kid(btn(t, None, if w.open { "Close the lid" } else { "Open the lid" }, Look::Plain, act(|a| a.open_lid())).grow(1.0)));
    e = e.kid(l);

    if let Some((set, f)) = &fit { e = e.kid(openings(v, w, s, c, set, f)).maybe(in_lid(v, s, c, set)); }

    e = e.kid(section(t, false).kid(big(v, "Walls", n("wall"), None)).kid(small_num(v, "Corners", n("corner"))).kid(small_num(v, "Floor", n("floor"))).kid(small_num(v, "Lid", n("lid"))))
        .kid(section(t, false).kid(head(t, "Room for the board")).kid(small_num(v, "Around it", n("gap"))).kid(small_num(v, "Below it", n("below"))).kid(small_num(v, "Over the tallest part", n("above"))));
    if let Some((_, f)) = &fit { e = e.kid(screws(v, s, c, f)).maybe(fits(t, f)); }
    e
}

/// How large it is outside. Somebody can say that too: then the board has to follow, and here stands what that means for it.
fn outside(v: &V<'_>, s: &Step, c: &Case, set: &Set, f: &Fit, l: El) -> El {
    let (a, t, id) = (v.a, v.t, s.id);
    let q = f.size();
    let mut l = l.kid(kv(t, "Outside", value(t, format!("{} × {} × {}", fmt(q[0], 1), fmt(q[1], 1), fmt(q[2], 1)))));
    if c.wide.is_none() && c.deep.is_none() && c.high.is_none() {
        let now = q.map(|v| Some(Num::from((v * 100.0).round() / 100.0)));
        l = l.kid(row().margin(0.0, 0.0, 4.0, 0.0).kid(link(t, "Give it another size", put(move |c| { let [w, d, h] = now.clone(); (c.wide, c.deep, c.high) = (w, d, h); })).tip("Say how large it is outside", "", "The board then follows the case")));
    } else {
        l = l.kid(label(t, "It has to be")).kids([("Width", "wide", c.wide.is_some()), ("Depth", "deep", c.deep.is_some()), ("Height", "high", c.high.is_some())].into_iter().filter(|n| n.2).map(|(name, k, _)| small_num(v, name, doc(id, Key::new(k)))));
    }
    if !c.leads() { return l; }
    let back = || link(t, "Let the board decide again", put(Case::follow));
    l.kid(match order(&c.board, set, f) {
        Err(why) => note(t, Mood::Warn, &format!("{why}."), vec![back()]).margin(6.0, 0.0, 0.0, 0.0),
        Ok(o) if o.none() => note(t, Mood::Good, "The board fits this case.", vec![back()]).margin(6.0, 0.0, 0.0, 0.0),
        Ok(o) => {
            let one = |(no, say): (Option<u32>, String)| { let r = para(say, size(14.0), t.ink); match no { Some(no) => r.enter(act(move |a| a.show_part(Some(no)))).leave(act(|a| a.show_part(None))), None => r } };
            let e = col().gap(7.0).pad(11.0, 9.0).round(R2).fill(t.blue_soft).margin(6.0, 0.0, 0.0, 0.0).kid(line("For that the board has to change", bold(), t.ink)).kids(o.says.into_iter().map(one));
            // without the other half somebody does it by hand
            if a.guests.maker.is_some() { e.kid(row().kid(btn(t, None, "Change the board", Look::Main, act(move |a| a.fit_board(id))).grow(1.0))) } else { e.kid(para("Change it in the program the board was made with. The case follows as soon as it is saved.", small(), t.ink2)) }.kid(row().kid(back()))
        }
    })
}

/// What is different on the newer board, and what becomes of the case.
fn news(v: &V<'_>, id: u32, board: &[Change], case: &[Change]) -> El {
    let (a, t) = (v.a, v.t);
    let one = |c: &Change| {
        let r = row().align(Put::Start).pads(3.0, 6.0, 3.0, 6.0).margin(0.0, -6.0, 0.0, -6.0).gap(8.0).round(R2).kid(row().size(6.0, 6.0).round(3.0).fill(t.blue).margin(7.0, 0.0, 0.0, 0.0).shrink(0.0)).kid(para(format!("{}: {}", c.name, c.say), body(), t.ink));
        // only what is there already can be shown
        match c.no.filter(|no| a.work().and_then(|w| w.case_of(id)).is_some_and(|c| c.board.thing(*no).is_some())) { Some(no) => r.hover(t.hover).enter(act(move |a| a.show_part(Some(no)))).leave(act(|a| a.show_part(None))), None => r }
    };
    let mut e = section(t, true).kid(row().gap(8.0).min_h(32.0).kid(icon("info", 18.0).ink(t.blue)).kid(line("The board file changed", bold(), t.ink))).kids(board.iter().take(12).map(one));
    if board.len() > 12 { e = e.kid(para(format!("and {} more", board.len() - 12), body(), t.ink2)); }
    e = if case.is_empty() { e.kid(para("The case stays as it is.", body(), t.ink2).margin(6.0, 0.0, 0.0, 0.0)) } else { e.kid(label(t, "What that does to the case")).kids(case.iter().map(one)) };
    e.kid(row().gap(8.0).margin(10.0, 0.0, 0.0, 0.0).kid(btn(t, None, "Take it over", Look::Main, act(move |a| if let Some(n) = a.news_of(id) { a.show_part(None); a.take_board(id, &n.read); })).grow(1.0)).kid(btn(t, None, "Not now", Look::Plain, act(move |a| { a.show_part(None); a.not_now(id); }))))
}

/// A line with a switch for a part of the board. Pointing at it shows where that is.
fn line_for(t: T, no: u32, name: &str, more: String, on: bool, does: Act, open: Option<Act>) -> El {
    let e = row().id(("case part", no)).min_h(34.0).pads(2.0, 6.0, 2.0, 6.0).margin(0.0, -6.0, 0.0, -6.0).gap(10.0).round(R2).cursor(Cursor::Hand).hover(t.hover)
        .enter(act(move |a| a.show_part(Some(no)))).leave(act(|a| a.show_part(None)))
        .kid(col().grow(1.0).kid(line(name, body(), t.ink)).maybe((!more.is_empty()).then(|| line(more, small(), t.ink3))));
    match open { Some(o) => e.click(o).kid(row().cursor(Cursor::Hand).click(does).kid(knob(t, on))), None => e.click(does).kid(knob(t, on)) }
}
fn turn(no: u32, on: bool) -> Act { put(move |c| { c.own_mut(no).way = if on { Open::Closed } else { Open::Open }; c.tidy(); }) }

fn openings(v: &V<'_>, w: &Work, s: &Step, c: &Case, q: &Set, f: &Fit) -> El {
    let t = v.t;
    let all: Vec<&Thing> = c.board.things.iter().filter(|t| matches!(t.kind, Kind::Plug | Kind::Inner)).collect();
    let mut e = section(t, false).kid(head(t, "Openings"));
    if all.is_empty() { return e.kid(para("No plug was found on this board.", body(), t.ink2)); }
    let now = w.tool.as_ref().and_then(|t| t.spot);
    for p in all {
        let (on, no) = (q.opens(p), p.no);
        let size = f.cut_of(no).map(|k| (k.look, k.big)).or_else(|| f.lid.iter().find(|l| l.no == no && l.over == Over::Plug).map(|l| (Way::Up, l.at)));
        let more = match (&size, &p.mouth) {
            (Some((l, b)), _) if on => format!("{} × {} mm, {}", fmt(b.w(), 1), fmt(b.h(), 1), wall(*l)),
            (_, None) => "Looks into the board".into(),
            _ if p.kind == Kind::Inner => "Its cable stays inside".into(), _ => "Closed".into(),
        };
        if p.mouth.is_none() { e = e.kid(off(line_for(t, no, &who(p), more, false, nothing(), None), true)); continue; }
        let picked = now == Some(no as usize);
        let open = on.then(|| act(move |a: &mut crate::app::App| if let Some(x) = a.work_mut().and_then(|w| w.tool.as_mut()) { x.spot = if picked { None } else { Some(no as usize) }; }));
        e = e.kid(line_for(t, no, &who(p), more, on, turn(no, on), open));
        if picked && on {
            // room of its own, until somebody wants the common one again
            let own = c.own(no).and_then(|o| o.room.as_ref()).is_some();
            e = e.kid(col().pads(0.0, 0.0, 6.0, 10.0).kid(if own { small_num(v, "Room around it", doc(s.id, Key("room", no))).kid(ib_small(t, "close", false, put(move |c| { c.own_mut(no).room = None; c.tidy(); })).tip("Like all others", "", "")) }
                else { let r = q.room; row().kid(link(t, "Give it its own room", put(move |c| c.own_mut(no).room = Some(Num::from(r))))) }));
            e = e.maybe(place_of(v, s, c, (q, f), p));
        }
    }
    e.kid(small_num(v, "Room around the plugs", doc(s.id, Key::new("room"))).margin(4.0, 0.0, 0.0, 0.0))
}

/// The wall a plug is on, and where on it. Another place is for the board to follow.
fn place_of(v: &V<'_>, s: &Step, c: &Case, (q, f): (&Set, &Fit), p: &Thing) -> Option<El> {
    let (t, no) = (v.t, p.no);
    let is = p.mouth.as_ref().map(|m| m.look).filter(|l| *l != Way::Up)?;
    let own = c.own(no);
    let on = own.and_then(|o| o.wall).unwrap_or(is);
    let b = |name: &str, l: Way| (None, name.to_string(), l == on, put(move |c| { c.own_mut(no).wall = (l != is).then_some(l); c.tidy(); }));
    let e = col().pads(0.0, 0.0, 10.0, 10.0).kid(label(t, "Its wall")).kid(seg(t, "its wall", true, vec![b("Front", Way::Front), b("Right", Way::Right), b("Back", Way::Back), b("Left", Way::Left)]));
    Some(if own.is_some_and(|o| o.along.is_some()) {
        e.kid(small_num(v, "From its left end", doc(s.id, Key("along", no))).kid(ib_small(t, "close", false, put(move |c| { c.own_mut(no).along = None; c.tidy(); })).tip("Wherever the board has it", "", "")))
    } else {
        let now = along_now(q, f, no).unwrap_or(0.0);
        e.kid(row().margin(6.0, 0.0, 0.0, 0.0).kid(link(t, "Move it along the wall", put(move |c| c.own_mut(no).along = Some(Num::from(now)))).tip("Say how far it is from the left end", "", "Seen from outside. The board then follows")))
    })
}

fn in_lid(v: &V<'_>, s: &Step, c: &Case, q: &Set) -> Option<El> {
    let t = v.t;
    let of = |k: Kind| c.board.things.iter().filter(|p| p.kind == k).collect::<Vec<_>>();
    let (lights, buttons, screws) = (of(Kind::Light), of(Kind::Button), c.board.things.iter().any(|p| !p.turn.is_empty() && p.mouth.is_some()));
    if lights.is_empty() && buttons.is_empty() && !screws { return None; }
    let mut e = section(t, false).kid(head(t, "In the lid"));
    let on = |k: &[&Thing]| k.iter().filter(|p| q.opens(p)).count();
    if !lights.is_empty() {
        let is = c.lights;
        e = e.kid(switch(t, "Holes over the lights", is, put(move |c| { c.lights = !is; for o in &mut c.own { if c.board.thing(o.no).is_some_and(|p| p.kind == Kind::Light) { o.way = Open::Usual; } } c.tidy(); })));
        if is { for p in &lights { let on = q.opens(p); e = e.kid(line_for(t, p.no, &who(p), String::new(), on, turn(p.no, on), None).pads(0.0, 6.0, 0.0, 18.0)); } }
        if on(&lights) > 0 { e = e.kid(small_num(v, "Diameter", doc(s.id, Key::new("light")))); }
    }
    if !buttons.is_empty() {
        let is = c.pins;
        e = e.kid(switch(t, "Printed buttons", is, put(move |c| { c.pins = !is; for o in &mut c.own { if c.board.thing(o.no).is_some_and(|p| p.kind == Kind::Button) { o.way = Open::Usual; } } c.tidy(); })));
        if is { for p in &buttons { let on = q.opens(p); e = e.kid(line_for(t, p.no, &who(p), String::new(), on, turn(p.no, on), None).pads(0.0, 6.0, 0.0, 18.0)); } }
    }
    if screws {
        let is = c.drive;
        e = e.kid(switch(t, "Holes for the screwdriver", is, put(move |c| c.drive = !is))).kid(para("Wires can be changed with the lid closed.", small(), t.ink3));
        let live: Vec<&str> = c.board.things.iter().filter(|p| p.live && !p.turn.is_empty()).map(|p| &p.id[..]).collect();
        if is && !live.is_empty() { e = e.kid(para(format!("None over {}, which carries the mains.", live.join(", ")), small(), t.ink3)); }
    }
    Some(e)
}

fn screws(v: &V<'_>, s: &Step, c: &Case, f: &Fit) -> El {
    let t = v.t;
    let mut e = section(t, false).kid(head(t, "Screws"));
    if c.board.pegs.is_empty() { return e.kid(para("The board has no holes for screws. It lies on its corners, and the lid is pressed in.", body(), t.ink2)); }
    if let Some(h) = &f.screw {
        let n = f.posts.iter().filter(|p| p.bore > 0.0).count();
        e = e.kid(kv(t, "To buy", value(t, format!("{n} × {} × {}, flat head", h.screw.name, fmt(h.long, 0)))));
        let b = |name: &str, q: Hold| { let on = c.hold == q; (None, name.to_string(), on, put(move |c| c.hold = q.clone())) };
        e = e.kid(label(t, "They hold")).kid(seg(t, "hold", true, vec![b("In the plastic", Hold::Plastic), b("In brass", Hold::Insert)]));
        if c.hold == Hold::Insert && h.screw.insert.is_some() { e = e.kid(para(format!("{n} inserts for {} are melted into the posts.", h.screw.name), small(), t.ink3).margin(4.0, 0.0, 0.0, 0.0)); }
        e = e.kid(small_num(v, "Posts", doc(s.id, Key::new("post"))).margin(4.0, 0.0, 0.0, 0.0));
    }
    e = e.kid(label(t, "Posts stand under"));
    let mut l = row().wrap().gap(5.0);
    for p in &c.board.pegs {
        let (no, on) = (p.no, c.own(p.no).is_none_or(|o| o.way != Open::Closed));
        let q = row().id(("peg", no)).h(28.0).pad(9.0, 0.0).round(R2).cursor(Cursor::Hand).kid(text(p.id.clone(), size(14.0).weight(500))).click(put(move |c| { c.own_mut(no).way = if on { Open::Closed } else { Open::Usual }; c.tidy(); })).tip(if on { "Leave this post out" } else { "Put a post here" }, "", "");
        l = l.kid(if on { q.fill(t.blue_soft).ink(t.blue_ink).ring(1.0, t.blue_line) } else { q.fill(t.field).ink(t.ink3) });
    }
    e.kid(l)
}

/// What was looked at and is right. What is not stands above, with a way out.
fn fits(t: T, f: &Fit) -> Option<El> {
    let l: Vec<_> = f.checks.iter().filter(|c| c.level == Level::Ok).collect();
    (!l.is_empty()).then(|| section(t, false).kid(head(t, "Looked at")).kids(l.into_iter().map(|c| check(t, Mood::Good, format!("{}. {}", c.name, c.say), None))))
}
