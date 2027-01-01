//! The part of the page about the case around all boards: which file it is, what does not fit, how warm it gets, and
//! where one board stands in it. See `cased.rs` for the work behind it.

use ecad_say::{Said, Say, Word, code, say};
use super::{Deed, GAP, Joined, STEP, buttons, line, says, section, stepper};
use crate::broken::names;
use crate::encased::color;
use crate::theme;
use crate::ui::{Area, Side, Ui, id, text};
use ecad_bench::{degrees, three};
use ecad_enclosure::{About, Finding, How, Level, Matter, P, Seat, Setup, mm, turned};
use ecad_product::{By, Cable};

/// Of what fits, so many are told at once.
const FEW: usize = 4;
/// Parts in the list of the warmth of a board.
const WARM: usize = 5;

/// Something that was clicked.
pub(super) enum Do {
    /// Shows the boards in 3D, where the case is.
    Open,
    Choose,
    /// This file, which one of the boards has as its case.
    Take(std::path::PathBuf),
    TakeAway,
    /// Other words about the case.
    Say(Setup),
    /// Goes to a finding, or back from it.
    Pick(Option<usize>),
    /// Shows all that fits, too.
    All(bool),
}

/// All about the case, or how to come to one.
pub(super) fn about_case(ui: &mut Ui, at: Area, y: &mut f32, page: &Joined, deeds: &mut Vec<Deed>) {
    let around = &page.case.around;
    let mut add = |what| deeds.push(Deed::Case(what));
    let Some(setup) = around.setup.as_ref().filter(|_| around.has_case()) else {
        section(ui, at, y, say!("Does it all fit into its case?"));
        says(ui, at, y, say!("Openings for plugs and lamps, parts in the way, room for the cables, and how warm all boards get together"), theme::QUIET);
        if let Some(why) = &around.trouble {
            says(ui, at, y, why, theme::ERROR);
        }
        let mut all: Vec<_> = around.offers.iter().take(2).map(|o| o.file_name().unwrap_or_default().to_string_lossy()).map(|o| (format!("take {o}"), say!("Take {o}"))).collect();
        all.push((code("choose the case").to_owned(), say!("Choose the case…")));
        match buttons(ui, at, y, &all) {
            Some(i) if i + 1 < all.len() => add(Do::Take(around.offers[i].clone())),
            Some(_) => add(Do::Choose),
            None => {}
        }
        says(ui, at, y, say!("A STEP file, which every mechanical program can save. No case yet? “Save as STEP” below gives you all boards to draw one around"), theme::FAINT);
        return;
    };
    section(ui, at, y, say!("In its case"));
    let mut row = Area { y: *y, h: theme::BUTTON, ..at };
    *y += theme::BUTTON + GAP;
    if ui.side_button("another case", row.cut_right(70.0), say!("Other…")) {
        add(Do::Choose);
    }
    row.cut_right(6.0);
    if ui.side_button("take the case away", row.cut_right(96.0), say!("Take it away")) {
        add(Do::TakeAway);
    }
    row.cut_right(GAP);
    ui.clipped(row, |ui| ui.text(row, Side::Left, around.name(), text(theme::BODY, theme::TEXT)));
    if let Some(why) = &around.trouble {
        return says(ui, at, y, why, theme::ERROR);
    }
    let Some(cased) = around.seen() else {
        return says(ui, at, y, say!("Reading the case, and looking for the place of each board…"), theme::QUIET);
    };
    let packed = &cased.packed;
    let hot = around.warm.iter().flatten().flat_map(|w| w.all_findings()).collect::<Vec<_>>();
    let bad = packed.count(Level::Wrong) + packed.count(Level::Doubt);
    if bad == 0 && hot.iter().all(|f| f.finding.level <= Level::Note) {
        says(ui, at, y, say!("Everything that was looked at fits."), theme::TEXT);
    }
    for f in &hot {
        found(ui, at, y, usize::MAX, &f.finding.title, &f.finding, true);
    }
    let (mut good, mut longer) = (0, None);
    for (i, f) in packed.findings.iter().enumerate() {
        good += usize::from(f.finding.level == Level::Good);
        let is_picked = around.picked == Some(i);
        if good > FEW && !page.is_long && !is_picked {
            continue;
        }
        let words = match f.board.map(|b| &packed.name[b]) {
            Some(name) if !f.finding.title.contains(name.as_str()) => Said::name(name.clone()).then(f.finding.title.clone().into(), ": "),
            _ => f.finding.title.clone().into(),
        };
        if found(ui, at, y, i, &words, &f.finding, is_picked) {
            add(Do::Pick(Some(i).filter(|_| !is_picked)));
        }
        // A cable that is too short is made longer right here.
        let run = cased.packed.runs.iter().find(|r| f.finding.about == About::Cable && r.wants.is_some() && f.finding.title.contains(&page.product.links[r.link].title()));
        if let Some((run, long)) = run.and_then(|r| Some((r, r.wants?))) {
            let place = Area { x: at.x + 20.0, w: at.w - 22.0, ..at };
            if buttons(ui, place, y, &[(format!("lengthen cable {}", run.link), say!("Make it {} long", mm(long)))]).is_some()
                && let By::Cable(cable) = &page.product.links[run.link].by
            {
                longer = Some(Deed::By(run.link, By::Cable(Cable { length_mm: long, ..cable.clone() })));
            }
        }
    }
    if good > FEW {
        let words = if page.is_long { say!("Show less") } else { say!("{} more that fit", good - FEW) };
        *y += 2.0;
        if buttons(ui, at, y, &[(code("all that fits").to_owned(), words)]).is_some() {
            add(Do::All(!page.is_long));
        }
    }

    deeds.extend(longer);
    section(ui, at, y, say!("Where each board is"));
    for (b, put) in packed.boards.iter().enumerate() {
        let note = match put {
            None => say!("not in it"),
            Some(p) => match p.how {
                How::Told => say!("where you put it"),
                How::Holes(..) => say!("over its posts"),
                How::Plugged => say!("in its plug"),
                How::Drawn(_) => say!("where it is drawn"),
                How::Middle => say!("a guess"),
                _ => say!("found"),
            },
        };
        if line(ui, at, y, code("board in case"), &packed.name[b], note, None) {
            deeds.push(Deed::ChooseBoard(Some(b)));
        }
    }
    warmth(ui, at, y, page);

    section(ui, at, y, say!("What the case is like"));
    let mut new = setup.clone();
    let own = packed.own();
    let mut pieces = packed.case.pieces.iter().enumerate().filter(|(i, _)| !own.contains(i)).map(|p| p.1);
    let first = pieces.next();
    let is_one = first.is_some_and(|f| pieces.all(|p| p.matter.name == f.matter.name));
    let all: Vec<(Word, &str)> = ecad_enclosure::MATTERS.iter().map(|m: &Matter| (Word(m.name), m.name)).collect();
    let now = first.filter(|_| is_one).and_then(|f| all.iter().position(|m| m.1 == f.matter.name));
    if let Some(matter) = names(ui, at, y, code("matter of the case"), &all, now) {
        new.say_made_of("", matter);
    }
    if !is_one {
        says(ui, at, y, say!("Its pieces are of several materials"), theme::QUIET);
    }
    let tick = Area { y: *y, h: theme::ROW, ..at };
    *y += theme::ROW + 4.0;
    if ui.check("the case on a table", tick, say!("It stands on a table"), setup.on_table) {
        new.on_table = !setup.on_table;
    }
    says(ui, at, y, say!("Which side is up, as it is in the picture"), theme::QUIET);
    let ways: [(Said, P); 6] =
        [(say!("Top"), [0.0, 0.0, 1.0]), (say!("Underside"), [0.0, 0.0, -1.0]), (say!("Left"), [-1.0, 0.0, 0.0]), (say!("Right"), [1.0, 0.0, 0.0]), (say!("Front"), [0.0, -1.0, 0.0]), (say!("Back"), [0.0, 1.0, 0.0])];
    let now = ways.iter().position(|w| (0..3).map(|k| w.1[k] * setup.up[k]).sum::<f64>() > 0.9);
    if let Some(up) = names(ui, at, y, code("side that is up"), &ways, now) {
        new.up = up;
    }
    says(ui, at, y, say!("A fan that blows through it, in m³ an hour"), theme::QUIET);
    let fans = [(say!("None"), 0.0), (Said::same("5"), 5.0), (Said::same("10"), 10.0), (Said::same("30"), 30.0)];
    if let Some(fan) = names(ui, at, y, code("fan of the case"), &fans, fans.iter().position(|f| f.1 == setup.fan)) {
        new.fan = fan;
    }
    says(
        ui,
        at,
        y,
        say!("How sure is this? Openings are measured in the file. How boards stand on their plugs, and how far the plug of a cable sticks out, is usual for their kinds. Warmth is a few degrees off, as real cases are. Click a board to say where it is"),
        theme::FAINT,
    );
    if new != *setup {
        deeds.push(Deed::Case(Do::Say(new)));
    }
}

/// Leads to it from the page with the plugs.
pub(super) fn leads_there(ui: &mut Ui, at: Area, y: &mut f32, page: &Joined, deeds: &mut Vec<Deed>) {
    let around = &page.case.around;
    section(ui, at, y, if around.has_case() { say!("In its case") } else { say!("Does it all fit into its case?") });
    let hot = around.warm.iter().flatten().flat_map(|w| w.all_findings()).filter(|f| f.finding.level > Level::Note).count();
    let words = match around.seen().map(|c| c.packed.count(Level::Wrong) + c.packed.count(Level::Doubt) + hot) {
        _ if !around.has_case() => say!("Openings, parts in the way, room for the cables, and how warm all boards get together"),
        None => say!("It is being looked at…"),
        Some(0) => say!("Everything that was looked at fits"),
        Some(1) => say!("One thing does not fit, gets too warm, or is not sure"),
        Some(n) => say!("{n} things do not fit, get too warm, or are not sure"),
    };
    says(ui, at, y, &words, theme::QUIET);
    if buttons(ui, at, y, &[(code("to the case").to_owned(), if around.has_case() { say!("See it") } else { say!("Check them in their case") })]).is_some() {
        deeds.push(Deed::Case(Do::Open));
    }
}

/// Lines that can be clicked, with a dot before them, and what helps below. Gives whether it was clicked.
fn found(ui: &mut Ui, at: Area, y: &mut f32, i: usize, words: impl Say, f: &Finding, is_open: bool) -> bool {
    let style = text(theme::BODY, if f.level > Level::Good { theme::TEXT } else { theme::QUIET });
    let style = if is_open && i != usize::MAX { style.medium() } else { style };
    let lines = ui.wrapped(words, at.w - 22.0, 6, style);
    let row = Area { y: *y, h: STEP * lines.len() as f32 + 6.0, ..at };
    *y += row.h;
    let r = ui.sense(id(("found in case", i)), row);
    let lit = ui.glide(id(("found lit", i)), r.hovered as u8 as f32);
    ui.fill(row, theme::SMALL_RADIUS, theme::HOVER.fade(lit));
    ui.fill(Area::new(row.x + 4.0, row.y + 3.0 + STEP / 2.0 - 4.0, 8.0, 8.0), 4.0, color(f.level));
    let mut inner = Area { x: row.x + 20.0, y: row.y + 3.0, w: row.w - 22.0, h: row.h - 6.0 };
    for line in &lines {
        ui.text(inner.cut_top(STEP), Side::Left, line, style);
    }
    // What is wrong tells at once what to do.
    if (is_open || f.level > Level::Note) && !f.help.is_empty() {
        says(ui, Area { x: at.x + 20.0, w: at.w - 22.0, ..at }, y, &f.help, theme::QUIET);
    }
    r.clicked
}

fn warmth(ui: &mut Ui, at: Area, y: &mut f32, page: &Joined) {
    let around = &page.case.around;
    section(ui, at, y, say!("How warm it gets"));
    let w = match &around.warm {
        None => return says(ui, at, y, if around.is_busy() { say!("Working it out…") } else { say!("It is not known yet") }, theme::QUIET),
        Some(Err(why)) => return says(ui, at, y, &say!("It can’t be told: {why}. Click a part to say how much heat it makes"), theme::QUIET),
        Some(Ok(w)) => w,
    };
    let short = |c: f64| degrees(c).replace("about ", "");
    let mut row = |ui: &mut Ui, words: Said, open: Said, inside: Said, is_head: bool| {
        let mut row = Area { y: *y, h: theme::ROW, ..at };
        *y += theme::ROW;
        let quiet = text(if is_head { theme::SMALL } else { theme::BODY }, theme::QUIET);
        let (second, first) = (row.cut_right(76.0), row.cut_right(76.0));
        ui.text(first, Side::Right, open, quiet);
        ui.text(second, Side::Right, inside, if is_head { quiet } else { text(theme::BODY, theme::TEXT).medium() });
        ui.clipped(row, |ui| ui.text(row, Side::Left, words, text(theme::BODY, theme::TEXT)));
    };
    row(ui, Said::default(), say!("In the open"), say!("In the case"), true);
    let name = |b: usize| page.product.boards.get(b).map_or("", |b| &*b.name);
    for (b, own) in w.boards.iter().enumerate().filter_map(|(b, w)| Some((b, w.as_ref()?))) {
        row(ui, Said::name(name(b).to_owned()), short(own.board[0]).into(), short(own.board[1]).into(), false);
    }
    row(ui, say!("The air inside"), Said::default(), short(w.air).into(), false);
    row(ui, say!("The case outside"), Said::default(), short(w.touch().around.touch).into(), false);
    *y += 4.0;
    says(ui, at, y, &say!("With {} W from all boards at most, and {:.0} °C around it. {}", three(w.watts), w.touch().outside, w.says()), theme::QUIET);
    for f in &w.feeds {
        says(ui, at, y, &say!("{} gives {} {} V and {} on {}", name(f.from), name(f.to), three(f.volts), ecad_bench::amps(f.amps), f.name), theme::QUIET);
    }
    for &b in &w.idle {
        says(ui, at, y, &say!("Nothing feeds {}, as far as is known, so it only takes on the warmth of the others", name(b)), theme::WARNING);
    }
}

/// What can be done with a board in the case.
#[derive(Clone, Copy)]
enum To {
    Turned,
    Over,
    Next,
    Found,
    Outside,
}

/// One board in the case: where it stands, how it goes elsewhere, and how warm its parts get.
pub(super) fn about_board(ui: &mut Ui, at: Area, y: &mut f32, page: &Joined, board: usize, deeds: &mut Vec<Deed>) {
    let around = &page.case.around;
    let (Some(cased), Some(setup), Some(shown)) = (around.seen(), &around.setup, &page.case.shown) else {
        return says(ui, at, y, say!("Reading the case, and looking for the place of each board…"), theme::QUIET);
    };
    let packed = &cased.packed;
    let own = &packed.name[board];
    let mut new = setup.clone();
    let Some(put) = &packed.boards[board] else {
        let is_said = setup.outside.contains(own);
        says(ui, at, y, if is_said { say!("It is not in this case, as you said") } else { say!("It has no board yet, so it is not in the check") }, theme::QUIET);
        if is_said && buttons(ui, at, y, &[(code("into the case").to_owned(), say!("It is in this case"))]).is_some() {
            new.outside.retain(|o| o != own);
            deeds.push(Deed::Case(Do::Say(new)));
        }
        return;
    };
    let mates: Vec<&str> = packed.boards.iter().enumerate().filter(|(b, p)| *b != board && p.as_ref().is_some_and(|p| p.group == put.group)).map(|(b, _)| &*packed.name[b]).collect();
    if !mates.is_empty() {
        says(ui, at, y, &say!("Plugged to {}, so they move together", mates.join(" and ")), theme::QUIET);
    }
    let how = put.how.says(&packed.case);
    let words = match put.how {
        How::Told => say!("It is where you put it"),
        How::Middle => say!("Its place is {how}. Drag the board to where it belongs"),
        _ => say!("Its place was found {how}. Drag the board to put it elsewhere"),
    };
    says(ui, at, y, &words, if put.how == How::Middle { theme::WARNING } else { theme::QUIET });
    *y += 4.0;
    let seat = put.seat;
    let mut to: Option<Seat> = None;
    let step = if ui.input.mods.shift { 0.1 } else { 1.0 };
    for (k, name) in [say!("To the right"), say!("To the back"), say!("Height")].into_iter().enumerate() {
        if let Some(way) = stepper(ui, at, y, name, say!("{:.1} mm", seat.origin[k] + 0.0)) {
            to = Some(seat.moved(std::array::from_fn(|i| if i == k { way * step } else { 0.0 })));
        }
    }
    says(ui, at, y, say!("With Shift the steps are small"), theme::FAINT);
    let first = packed.boards.iter().position(|p| p.as_ref().is_some_and(|p| p.group == put.group)).unwrap_or(board);
    let others = packed.others.iter().find(|o| o.0 == first).map_or(&[][..], |o| &o.1);
    let mut all = vec![(To::Turned, say!("Turn it")), (To::Over, say!("Turn it over"))];
    if !others.is_empty() {
        all.push((To::Next, say!("Next place")));
    }
    if setup.boards.iter().any(|b| packed.name.iter().position(|n| *n == b.0).is_some_and(|b| packed.boards[b].as_ref().is_some_and(|p| p.group == put.group))) {
        all.push((To::Found, say!("Find its place again")));
    }
    all.push((To::Outside, say!("It is not in this case")));
    let labels: Vec<(String, Said)> = all.iter().map(|a| (format!("{} here", a.1.english()), a.1.clone())).collect();
    let bounds = shown.bodies[board].as_ref().map_or([[0.0; 2]; 2], |b| b.space.body.bounds);
    let middle = [f64::from(bounds[0][0] + bounds[1][0]) / 2.0, f64::from(bounds[0][1] + bounds[1][1]) / 2.0, 0.0];
    match buttons(ui, at, y, &labels).map(|i| all[i].0) {
        Some(To::Turned) => to = Some(turned(&seat, middle, 90.0, false)),
        Some(To::Over) => to = Some(turned(&seat, middle, 0.0, true)),
        Some(To::Next) => {
            // The one after this in the list of all places, which starts again at its end.
            let was = packed.boards[first].as_ref().map_or(seat, |p| p.seat);
            let now = others.iter().position(|o| o.is_like(&was));
            to = Some(others[now.map_or(0, |n| (n + 1) % others.len())].after(&was.inverse().after(&seat)));
        }
        Some(To::Found) => {
            let is_with = |n: &String| packed.name.iter().position(|o| o == n).and_then(|b| packed.boards[b].as_ref()).is_some_and(|p| p.group == put.group);
            new.boards.retain(|b| !is_with(&b.0));
        }
        Some(To::Outside) => new.outside.push(own.clone()),
        None => {}
    }
    if let Some(to) = to.filter(|_| !around.is_looking()) {
        packed.say_seat(&mut new, board, to);
    }

    let part = page.part.filter(|p| p.0 == board).map(|p| p.1 as usize);
    let name = |i: usize| shown.bodies[board].as_ref().ok().and_then(|b| b.board.footprints.get(i)).map_or("", |f| f.reference());
    section(ui, at, y, say!("How warm it gets here"));
    match around.warm.as_ref().map(|w| w.as_ref().map(|w| w.boards.get(board).and_then(Option::as_ref))) {
        None => says(ui, at, y, say!("Working it out…"), theme::QUIET),
        Some(Err(why)) => says(ui, at, y, &say!("It can’t be told: {why}"), theme::QUIET),
        Some(Ok(None)) => {}
        Some(Ok(Some(w))) => {
            let short = |c: f64| degrees(c).replace("about ", "");
            for &(p, open, inside) in w.parts.iter().take(WARM) {
                line(ui, at, y, code("warm part"), name(p as usize), &say!("{} in the open, {} in the case", short(open), short(inside)), None);
            }
            line(ui, at, y, code("warm part"), say!("The board itself"), &say!("{} in the open, {} in the case", short(w.board[0]), short(w.board[1])), None);
            for pad in setup.pads.iter().filter_map(|p| p.strip_prefix(own.as_str())?.strip_prefix('.')) {
                let thick = (0..).map_while(|i| shown.bodies[board].as_ref().ok()?.board.footprints.get(i)).position(|f| f.reference() == pad).and_then(|i| w.about.pad_thick(i));
                match thick {
                    Some(t) => says(ui, at, y, &say!("The pad on {pad} has to be {} thick", mm(t)), theme::TEXT),
                    None => says(ui, at, y, &say!("A pad on {pad} reaches nothing: no case is within 12 mm over it"), theme::WARNING),
                }
            }
        }
    }
    match part.map(name).filter(|n| !n.is_empty()) {
        None => says(ui, at, y, say!("Click a part of the board to lead its heat to the case with a pad, or to say how much it makes"), theme::FAINT),
        Some(part) => {
            let full = format!("{own}.{part}");
            let tick = Area { y: *y, h: theme::ROW, ..at };
            *y += theme::ROW + 4.0;
            let is_on = setup.pads.contains(&full);
            if ui.check("pad to the case", tick, &say!("A pad leads heat from {part} to the case"), is_on) {
                match is_on {
                    true => new.pads.retain(|p| *p != full),
                    false => new.pads.push(full.clone()),
                }
            }
            says(ui, at, y, &say!("Heat of {part}"), theme::QUIET);
            let all = [(say!("Known"), None), (Said::from("0.5 W"), Some(0.5)), (Said::same("1 W"), Some(1.0)), (Said::same("2 W"), Some(2.0)), (Said::same("5 W"), Some(5.0))];
            let is = setup.heat.iter().find(|h| h.0 == full).map(|h| h.1);
            if let Some(heat) = names(ui, at, y, code("heat of a part"), &all, all.iter().position(|a| a.1 == is)) {
                new.heat.retain(|h| h.0 != full);
                new.heat.extend(heat.map(|h| (full, h)));
            }
        }
    }
    let all: Vec<_> = packed.findings.iter().enumerate().filter(|(_, f)| f.board == Some(board) && f.finding.level > Level::Good).collect();
    if !all.is_empty() {
        section(ui, at, y, say!("What was found on it"));
    }
    for (i, f) in all {
        let is_picked = around.picked == Some(i);
        if found(ui, at, y, i, &f.finding.title, &f.finding, is_picked) {
            deeds.push(Deed::Case(Do::Pick(Some(i).filter(|_| !is_picked))));
        }
    }
    if new != *setup {
        deeds.push(Deed::Case(Do::Say(new)));
    }
}
