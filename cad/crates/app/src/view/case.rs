//! The card of a case: the board it is made for, what changed on it, the openings, and what holds it together.
use ecad_say::{Said, say};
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
fn who(t: &Thing) -> Said { Said::known(t.name.clone()).then(Said::name(t.id.clone()), " ") }
fn wall(l: Way) -> Said { match l { Way::Front => say!("in front"), Way::Right => say!("right"), Way::Back => say!("at the back"), Way::Left => say!("left"), Way::Up => say!("in the lid") } }

pub fn fields(v: &V<'_>, w: &Work, s: &Step, c: &Case) -> El {
    let (a, t, b) = (v.a, v.t, &c.board);
    let n = |k: &'static str| doc(s.id, Key::new(k));
    let small_say = |s: Said| para(s, small(), t.ink2);
    let fit = w.fit_of(s.id);
    let mut e = col();
    if let Some(q) = a.news_of(s.id) { e = e.kid(news(v, s.id, &q.what.board, &q.what.case)); }

    // the board, and the case as a whole
    let mut l = section(t, true).kid(row().gap(8.0).min_h(34.0).kid(col().grow(1.0).kid(line(b.name.clone(), mid(), t.ink)).kid(small_say(say!("{} × {} mm, {}", fmt(b.w, 1), fmt(b.d, 1), say!("{n} screw hole|{n} screw holes", n = b.pegs.len())))))
        .maybe(a.has_boards().then(|| { let p = std::path::PathBuf::from(&b.file); ib(t, "board", false, act(move |a| a.open_guest(Some(&p), false))).tip(say!("Open this board"), "", say!("In a tab beside this one")) }))
        .kid(ib(t, "import", false, { let id = s.id; act(move |a| a.swap_board(id)) }).tip(say!("Another board"), "", say!("The case stays as it is set and follows the other board"))));
    match a.lost_board(s.id) {
        Some(why) => { let id = s.id; l = l.kid(note(t, Mood::Warn, &match why { Some(e) if a.has_looks(s.id) => say!("The file changed, but it cannot be read: {e}. The case keeps the board from before."), Some(e) => say!("The board cannot be read: {e}. Boxes stand for its parts."), None => { let file = b.file.rsplit(['/', '\\']).next().unwrap_or(&b.file); if a.has_looks(s.id) { say!("{file} is not in its place any more. The case is complete.") } else { say!("{file} is not in its place any more. Boxes stand for its parts. The case is complete.") } } }, vec![chip(t, None, say!("Find it"), act(move |a| a.swap_board(id)))]).margin(6.0, 0.0, 0.0, 0.0).tip(say!("The file"), "", &b.file)); }
        None if a.set_aside(s.id) => { let id = s.id; l = l.kid(note(t, Mood::Plain, say!("A newer state of the board waits."), vec![chip(t, None, say!("Show what changed"), act(move |a| a.now_yes(id)))]).margin(6.0, 0.0, 0.0, 0.0)); }
        None => for q in a.board_notes(s.id) { l = l.kid(note(t, Mood::Plain, &q, vec![]).margin(6.0, 0.0, 0.0, 0.0)); },
    }
    if let Some((set, f)) = &fit { l = outside(v, s, c, set, f, l); }
    l = l.kid(row().margin(6.0, 0.0, 0.0, 0.0).kid(btn(t, None, if w.open { say!("Close the lid") } else { say!("Open the lid") }, Look::Plain, act(|a| a.open_lid())).grow(1.0)));
    e = e.kid(l);

    if let Some((set, f)) = &fit { e = e.kid(openings(v, w, s, c, set, f)).maybe(in_lid(v, s, c, set)).kid(air(v, s, c, f)); }

    e = e.kid(section(t, false).kid(big(v, say!("Walls"), n("wall"), None)).kid(small_num(v, say!("Corners"), n("corner"))).kid(small_num(v, say!("Floor"), n("floor"))).kid(small_num(v, say!("Lid"), n("lid"))))
        .kid(section(t, false).kid(head(t, say!("Room for the board"))).kid(small_num(v, say!("Around it"), n("gap"))).kid(small_num(v, say!("Below it"), n("below"))).kid(small_num(v, say!("Over the tallest part"), n("above"))));
    if let Some((_, f)) = &fit { e = e.kid(screws(v, s, c, f)).maybe(fits(t, f)); }
    e
}

/// How large it is outside. Somebody can say that too: then the board has to follow, and here stands what that means for it.
fn outside(v: &V<'_>, s: &Step, c: &Case, set: &Set, f: &Fit, l: El) -> El {
    let (a, t, id) = (v.a, v.t, s.id);
    let q = f.size();
    let mut l = l.kid(kv(t, say!("Outside"), value(t, format!("{} × {} × {}", fmt(q[0], 1), fmt(q[1], 1), fmt(q[2], 1)))));
    if c.wide.is_none() && c.deep.is_none() && c.high.is_none() {
        let now = q.map(|v| Some(Num::from((v * 100.0).round() / 100.0)));
        l = l.kid(row().margin(0.0, 0.0, 4.0, 0.0).kid(link(t, say!("Give it another size"), put(move |c| { let [w, d, h] = now.clone(); (c.wide, c.deep, c.high) = (w, d, h); })).tip(say!("Say how large it is outside"), "", say!("The board then follows the case"))));
    } else {
        l = l.kid(label(t, say!("It has to be"))).kids([(say!("Width"), "wide", c.wide.is_some()), (say!("Depth"), "deep", c.deep.is_some()), (say!("Height"), "high", c.high.is_some())].into_iter().filter(|n| n.2).map(|(name, k, _)| small_num(v, name, doc(id, Key::new(k)))));
    }
    if !c.leads() { return l; }
    let back = || link(t, say!("Let the board decide again"), put(Case::follow));
    l.kid(match order(&c.board, set, f) {
        Err(why) => note(t, Mood::Warn, why.sentence(), vec![back()]).margin(6.0, 0.0, 0.0, 0.0),
        Ok(o) if o.none() => note(t, Mood::Good, say!("The board fits this case."), vec![back()]).margin(6.0, 0.0, 0.0, 0.0),
        Ok(o) => {
            let one = |(no, say): (Option<u32>, Said)| { let r = para(say, size(14.0), t.ink); match no { Some(no) => r.enter(act(move |a| a.show_part(Some(no)))).leave(act(|a| a.show_part(None))), None => r } };
            let e = col().gap(7.0).pad(11.0, 9.0).round(R2).fill(t.blue_soft).margin(6.0, 0.0, 0.0, 0.0).kid(line(say!("For that the board has to change"), bold(), t.ink)).kids(o.says.into_iter().map(one));
            // without the other half somebody does it by hand
            if a.has_boards() { e.kid(row().kid(btn(t, None, say!("Change the board"), Look::Main, act(move |a| a.fit_board(id))).grow(1.0))) } else { e.kid(para(say!("Change it in the program the board was made with. The case follows as soon as it is saved."), small(), t.ink2)) }.kid(row().kid(back()))
        }
    })
}

/// What is different on the newer board, and what becomes of the case.
fn news(v: &V<'_>, id: u32, board: &[Change], case: &[Change]) -> El {
    let (a, t) = (v.a, v.t);
    let one = |c: &Change| {
        let r = row().align(Put::Start).pads(3.0, 6.0, 3.0, 6.0).margin(0.0, -6.0, 0.0, -6.0).gap(8.0).round(R2).kid(row().size(6.0, 6.0).round(3.0).fill(t.blue).margin(7.0, 0.0, 0.0, 0.0).shrink(0.0)).kid(para(c.name.clone().then(c.say.clone(), ": "), body(), t.ink));
        // only what is there already can be shown
        match c.no.filter(|no| a.work().and_then(|w| w.case_of(id)).is_some_and(|c| c.board.thing(*no).is_some())) { Some(no) => r.hover(t.hover).enter(act(move |a| a.show_part(Some(no)))).leave(act(|a| a.show_part(None))), None => r }
    };
    let mut e = section(t, true).kid(row().gap(8.0).min_h(32.0).kid(icon("info", 18.0).ink(t.blue)).kid(line(say!("The board file changed"), bold(), t.ink))).kids(board.iter().take(12).map(one));
    if board.len() > 12 { e = e.kid(para(say!("and {} more", board.len() - 12), body(), t.ink2)); }
    e = if case.is_empty() { e.kid(para(say!("The case stays as it is."), body(), t.ink2).margin(6.0, 0.0, 0.0, 0.0)) } else { e.kid(label(t, say!("What that does to the case"))).kids(case.iter().map(one)) };
    e.kid(row().gap(8.0).margin(10.0, 0.0, 0.0, 0.0).kid(btn(t, None, say!("Take it over"), Look::Main, act(move |a| if let Some(n) = a.news_of(id) { a.show_part(None); a.take_board(id, &n.read); })).grow(1.0)).kid(btn(t, None, say!("Not now"), Look::Plain, act(move |a| { a.show_part(None); a.not_now(id); }))))
}

/// A line with a switch for a part of the board. Pointing at it shows where that is.
fn line_for(t: T, no: u32, name: impl ecad_say::Say, more: Said, on: bool, does: Act, open: Option<Act>) -> El {
    let e = row().id(("case part", no)).min_h(34.0).pads(2.0, 6.0, 2.0, 6.0).margin(0.0, -6.0, 0.0, -6.0).gap(10.0).round(R2).cursor(Cursor::Hand).hover(t.hover)
        .enter(act(move |a| a.show_part(Some(no)))).leave(act(|a| a.show_part(None)))
        .kid(col().grow(1.0).kid(line(name, body(), t.ink)).maybe((!more.is_empty()).then(|| line(more, small(), t.ink3))));
    match open { Some(o) => e.click(o).kid(row().cursor(Cursor::Hand).click(does).kid(knob(t, on))), None => e.click(does).kid(knob(t, on)) }
}
fn turn(no: u32, on: bool) -> Act { put(move |c| { c.own_mut(no).way = if on { Open::Closed } else { Open::Open }; c.tidy(); }) }

fn openings(v: &V<'_>, w: &Work, s: &Step, c: &Case, q: &Set, f: &Fit) -> El {
    let t = v.t;
    let all: Vec<&Thing> = c.board.things.iter().filter(|t| matches!(t.kind, Kind::Plug | Kind::Inner)).collect();
    let mut e = section(t, false).kid(head(t, say!("Openings")));
    if all.is_empty() { return e.kid(para(say!("No plug was found on this board."), body(), t.ink2)); }
    let now = w.tool.as_ref().and_then(|t| t.spot);
    for p in all {
        let (on, no) = (q.opens(p), p.no);
        let size = f.cut_of(no).map(|k| (k.look, k.big)).or_else(|| f.lid.iter().find(|l| l.no == no && l.over == Over::Plug).map(|l| (Way::Up, l.at)));
        let more = match (&size, &p.mouth) {
            (Some((l, b)), _) if on => say!("{} × {} mm, {}", fmt(b.w(), 1), fmt(b.h(), 1), wall(*l)),
            (_, None) => say!("Looks into the board"),
            _ if p.kind == Kind::Inner => say!("Its cable stays inside"), _ => say!("Closed"),
        };
        if p.mouth.is_none() { e = e.kid(off(line_for(t, no, &who(p), more, false, nothing(), None), true)); continue; }
        let picked = now == Some(no as usize);
        let open = on.then(|| act(move |a: &mut crate::app::App| if let Some(x) = a.work_mut().and_then(|w| w.tool.as_mut()) { x.spot = if picked { None } else { Some(no as usize) }; }));
        e = e.kid(line_for(t, no, &who(p), more, on, turn(no, on), open));
        if picked && on {
            // room of its own, until somebody wants the common one again
            let own = c.own(no).and_then(|o| o.room.as_ref()).is_some();
            e = e.kid(col().pads(0.0, 0.0, 6.0, 10.0).kid(if own { small_num(v, say!("Room around it"), doc(s.id, Key("room", no))).kid(ib_small(t, "close", false, put(move |c| { c.own_mut(no).room = None; c.tidy(); })).tip(say!("Like all others"), "", "")) }
                else { let r = q.room; row().kid(link(t, say!("Give it its own room"), put(move |c| c.own_mut(no).room = Some(Num::from(r))))) }));
            e = e.maybe(place_of(v, s, c, (q, f), p));
        }
    }
    e.kid(small_num(v, say!("Room around the plugs"), doc(s.id, Key::new("room"))).margin(4.0, 0.0, 0.0, 0.0))
}

/// The wall a plug is on, and where on it. Another place is for the board to follow.
fn place_of(v: &V<'_>, s: &Step, c: &Case, (q, f): (&Set, &Fit), p: &Thing) -> Option<El> {
    let (t, no) = (v.t, p.no);
    let is = p.mouth.as_ref().map(|m| m.look).filter(|l| *l != Way::Up)?;
    let own = c.own(no);
    let on = own.and_then(|o| o.wall).unwrap_or(is);
    let b = |name: Said, l: Way| (None, name, l == on, put(move |c| { c.own_mut(no).wall = (l != is).then_some(l); c.tidy(); }));
    let e = col().pads(0.0, 0.0, 10.0, 10.0).kid(label(t, say!("Its wall"))).kid(seg(t, "its wall", true, vec![b(say!("Front"), Way::Front), b(say!("Right"), Way::Right), b(say!("Back"), Way::Back), b(say!("Left"), Way::Left)]));
    Some(if own.is_some_and(|o| o.along.is_some()) {
        e.kid(small_num(v, say!("From its left end"), doc(s.id, Key("along", no))).kid(ib_small(t, "close", false, put(move |c| { c.own_mut(no).along = None; c.tidy(); })).tip(say!("Wherever the board has it"), "", "")))
    } else {
        let now = along_now(q, f, no).unwrap_or(0.0);
        e.kid(row().margin(6.0, 0.0, 0.0, 0.0).kid(link(t, say!("Move it along the wall"), put(move |c| c.own_mut(no).along = Some(Num::from(now)))).tip(say!("Say how far it is from the left end"), "", say!("Seen from outside. The board then follows"))))
    })
}

/// Slits in the sides somebody picks, and a place for a fan. Where exactly is found by itself.
fn air(v: &V<'_>, s: &Step, c: &Case, f: &Fit) -> El {
    let t = v.t;
    const SIDES: [(Said, Way); 5] = [(say!("Front"), Way::Front), (say!("Right"), Way::Right), (say!("Back"), Way::Back), (say!("Left"), Way::Left), (say!("Lid"), Way::Up)];
    let pill = |key: (&'static str, u32), name: Said, on: bool, tip: Said, does: Act| { let q = row().id(key).h(28.0).pad(8.0, 0.0).round(R2).cursor(Cursor::Hand).kid(text(name, size(14.0).weight(500))).click(does).tip(tip, "", ""); if on { q.fill(t.blue_soft).ink(t.blue_ink).ring(1.0, t.blue_line) } else { q.fill(t.field).ink(t.ink2) } };
    let sides = |key: &'static str, is: &dyn Fn(Way) -> bool, tip: &dyn Fn(bool) -> Said, turn: fn(&mut Case, Way, bool)| SIDES.iter().enumerate().fold(row().wrap().gap(4.0), |l, (i, (name, w))| { let (w, on) = (*w, is(*w)); l.kid(pill((key, i as u32), name.clone(), on, tip(on), put(move |c| turn(c, w, !on)))) });
    let mut e = section(t, false).kid(head(t, say!("Air"))).kid(label(t, say!("Slits")))
        .kid(sides("slits", &|w| c.slits.contains(&w), &|on| if on { say!("Close this side again") } else { say!("Cut slits in this side") }, |c, w, on| { c.slits.retain(|l| *l != w); if on { c.slits.push(w); } }));
    if !f.slits.is_empty() { e = e.kid(para(say!("{n} slit, open {} cm²|{n} slits, open {} cm² together", fmt(f.open_area(None), 1), n = f.slits.len()), small(), t.ink3).margin(4.0, 0.0, 0.0, 0.0)); }
    e = e.kid(label(t, say!("Opening for a fan"))).kid(sides("fan", &|w| c.fan == Some(w), &|on| if on { say!("No fan") } else { say!("Cut a hole for a fan here, with its four screws") }, |c, w, on| c.fan = on.then_some(w)));
    if c.fan.is_some() {
        let now = f.fan.map(|f| f.size);
        e = e.kid(label(t, say!("Its size, mm"))).kid([25.0, 30.0, 40.0, 50.0, 60.0, 80.0].into_iter().enumerate().fold(row().wrap().gap(5.0), |l, (i, d)| l.kid(pill(("fan size", i as u32), Said::measure(fmt(d, 0)), now == Some(d), Said::default(), put(move |c| c.fan_size = Num::from(d))))))
            .kid(small_num(v, say!("Another size"), doc(s.id, Key::new("fan"))).margin(4.0, 0.0, 0.0, 0.0));
    }
    // whether that is enough is another page
    if c.fan.is_some() || !c.slits.is_empty() { e = e.kid(row().margin(4.0, 0.0, 0.0, 0.0).kid(link(t, say!("Does it stay cool?"), act(|a| a.case_air())).tip(say!("See the air and how warm the parts get"), "", say!("On the page Strength and heat")))); }
    e
}

fn in_lid(v: &V<'_>, s: &Step, c: &Case, q: &Set) -> Option<El> {
    let t = v.t;
    let of = |k: Kind| c.board.things.iter().filter(|p| p.kind == k).collect::<Vec<_>>();
    let (lights, buttons, screws) = (of(Kind::Light), of(Kind::Button), c.board.things.iter().any(|p| !p.turn.is_empty() && p.mouth.is_some()));
    if lights.is_empty() && buttons.is_empty() && !screws { return None; }
    let mut e = section(t, false).kid(head(t, say!("In the lid")));
    let on = |k: &[&Thing]| k.iter().filter(|p| q.opens(p)).count();
    if !lights.is_empty() {
        let is = c.lights;
        e = e.kid(switch(t, say!("Holes over the lights"), is, put(move |c| { c.lights = !is; for o in &mut c.own { if c.board.thing(o.no).is_some_and(|p| p.kind == Kind::Light) { o.way = Open::Usual; } } c.tidy(); })));
        if is { for p in &lights { let on = q.opens(p); e = e.kid(line_for(t, p.no, &who(p), Said::default(), on, turn(p.no, on), None).pads(0.0, 6.0, 0.0, 18.0)); } }
        if on(&lights) > 0 { e = e.kid(small_num(v, say!("Diameter"), doc(s.id, Key::new("light")))); }
    }
    if !buttons.is_empty() {
        let is = c.pins;
        e = e.kid(switch(t, say!("Printed buttons"), is, put(move |c| { c.pins = !is; for o in &mut c.own { if c.board.thing(o.no).is_some_and(|p| p.kind == Kind::Button) { o.way = Open::Usual; } } c.tidy(); })));
        if is { for p in &buttons { let on = q.opens(p); e = e.kid(line_for(t, p.no, &who(p), Said::default(), on, turn(p.no, on), None).pads(0.0, 6.0, 0.0, 18.0)); } }
    }
    if screws {
        let is = c.drive;
        e = e.kid(switch(t, say!("Holes for the screwdriver"), is, put(move |c| c.drive = !is))).kid(para(say!("Wires can be changed with the lid closed."), small(), t.ink3));
        let live: Vec<&str> = c.board.things.iter().filter(|p| p.live && !p.turn.is_empty()).map(|p| &p.id[..]).collect();
        if is && !live.is_empty() { e = e.kid(para(say!("None over {}, which carries the mains.", live.join(", ")), small(), t.ink3)); }
    }
    Some(e)
}

fn screws(v: &V<'_>, s: &Step, c: &Case, f: &Fit) -> El {
    let t = v.t;
    let mut e = section(t, false).kid(head(t, say!("Screws")));
    if c.board.pegs.is_empty() { return e.kid(para(say!("The board has no holes for screws. It lies on its corners, and the lid is pressed in."), body(), t.ink2)); }
    if let Some(h) = &f.screw {
        let n = f.posts.iter().filter(|p| p.bore > 0.0).count();
        e = e.kid(kv(t, say!("To buy"), value(t, say!("{n} × {} × {}, flat head", h.screw.name, fmt(h.long, 0)))));
        let b = |name: Said, q: Hold| { let on = c.hold == q; (None, name, on, put(move |c| c.hold = q.clone())) };
        e = e.kid(label(t, say!("They hold"))).kid(seg(t, "hold", true, vec![b(say!("In the plastic"), Hold::Plastic), b(say!("In brass"), Hold::Insert)]));
        if c.hold == Hold::Insert && h.screw.insert.is_some() { e = e.kid(para(say!("{n} inserts for {} are melted into the posts.", h.screw.name), small(), t.ink3).margin(4.0, 0.0, 0.0, 0.0)); }
        e = e.kid(small_num(v, say!("Posts"), doc(s.id, Key::new("post"))).margin(4.0, 0.0, 0.0, 0.0));
    }
    e = e.kid(label(t, say!("Posts stand under")));
    let mut l = row().wrap().gap(5.0);
    for p in &c.board.pegs {
        let (no, on) = (p.no, c.own(p.no).is_none_or(|o| o.way != Open::Closed));
        let q = row().id(("peg", no)).h(28.0).pad(9.0, 0.0).round(R2).cursor(Cursor::Hand).kid(text(p.id.clone(), size(14.0).weight(500))).click(put(move |c| { c.own_mut(no).way = if on { Open::Closed } else { Open::Usual }; c.tidy(); })).tip(if on { say!("Leave this post out") } else { say!("Put a post here") }, "", "");
        l = l.kid(if on { q.fill(t.blue_soft).ink(t.blue_ink).ring(1.0, t.blue_line) } else { q.fill(t.field).ink(t.ink3) });
    }
    e.kid(l)
}

/// What was looked at and is right. What is not stands above, with a way out.
fn fits(t: T, f: &Fit) -> Option<El> {
    let l: Vec<_> = f.checks.iter().filter(|c| c.level == Level::Ok).collect();
    (!l.is_empty()).then(|| section(t, false).kid(head(t, say!("Looked at"))).kids(l.into_iter().map(|c| check(t, Mood::Good, c.name.clone().then(c.say.clone(), ". "), None))))
}
