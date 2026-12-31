//! Places for test probes: which nets needles reach on the finished board, why not the others, new spots for them,
//! and the list for whoever builds the frame.

use ecad_say::{Said, say, word};
use crate::app::App;
use crate::input::Key;
use crate::mini::Mini;
use crate::pins::{STROKES, over};
use crate::theme::{self, Color};
use crate::ui::{Area, Side, Ui, text};
use ecad_board::{Board, NetId};
use ecad_geom::{Nm, Pt, Rect, format_mm};
use ecad_probes::{Machine, On, Plan, Sides, Wish, list, plan, put};
use std::collections::BTreeSet;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::sync::{Arc, Weak};

const LIST: f32 = 400.0;

struct Found {
    plan: Plan,
    mini: Option<Mini>,
    /// The part of the board that has pads.
    seen: Rect,
    /// A pad of each net that is not reached, in the order of `Plan::missed`.
    missed: Vec<Pt>,
    names: Vec<String>,
}

/// The page.
pub struct Probes {
    wish: Wish,
    /// The board it is about. A changed one is looked at again.
    of: Weak<Board>,
    /// Nets that were selected on the board, and whether they are left out.
    selected: Option<(BTreeSet<String>, bool)>,
    found: Option<Box<Found>>,
    looking: Option<Receiver<Box<Found>>>,
    /// The distances are shown.
    exact: bool,
    /// What was done, or what went wrong with it.
    said: Option<(Said, bool)>,
}

/// A distance that a person can change, how it is called, and how far it goes with one click.
type Exact = (&'static str, fn(&mut Wish) -> &mut Nm, Nm);

const EXACT: [Exact; 6] = [
    (word!("A spot is at least so wide"), |w| &mut w.smallest, 50_000),
    (word!("A new spot is so wide"), |w| &mut w.new, 50_000),
    (word!("From needle to needle"), |w| &mut w.apart, 10_000),
    (word!("From a needle to a part"), |w| &mut w.to_part, 10_000),
    (word!("From a needle to the edge"), |w| &mut w.to_edge, 100_000),
    (word!("Longest new track"), |w| w.add.get_or_insert(5_000_000), 1_000_000),
];

impl App {
    pub(crate) fn open_probes(&mut self) {
        let Some(doc) = self.halves().find(|d| !d.is_schematic()) else {
            return self.tell(say!("This needs a board"), false);
        };
        if doc.board.tracks.is_empty() {
            let words = say!("Finish the tracks first. Where needles can touch depends on them");
            return self.tell(words, false);
        }
        let nets = doc.selection.iter().map(|t| doc.net_of(*t)).filter(|n| *n != NetId::NONE);
        let nets: BTreeSet<String> = nets.map(|n| doc.board.nets[n.0 as usize].clone()).collect();
        self.palette = None;
        self.probes = Some(Probes {
            wish: Wish::new(Machine::Bed),
            of: Weak::new(),
            selected: Some((nets, false)).filter(|n| !n.0.is_empty()),
            found: None,
            looking: None,
            exact: false,
            said: None,
        });
    }

    /// What the page shows, once it is there.
    pub fn probes(&self) -> Option<&Plan> {
        let page = self.probes.as_ref().filter(|p| p.looking.is_none())?;
        page.found.as_ref().map(|f| &f.plan)
    }

    fn look_for_probes(&self, page: &mut Probes, board: Arc<Board>) {
        page.of = Arc::downgrade(&board);
        let (send, looking) = channel();
        let (wake, mut wish) = (self.wake.clone(), page.wish.clone());
        if let Some((nets, true)) = &page.selected {
            wish.without.extend(nets.iter().cloned());
        }
        self.compute.pool.spawn(move || {
            let plan = plan(&board, &wish);
            let pads = || board.footprints.iter().flat_map(|f| &f.pads).map(|p| (p.net, p.position));
            let place = |net: NetId| pads().find(|p| p.0 == net).map_or(Pt::default(), |p| p.1);
            let found = Found {
                mini: Mini::detailed(&board, STROKES),
                seen: Rect::of(pads().map(|p| p.1)),
                missed: plan.missed.iter().map(|m| place(m.0)).collect(),
                names: board.nets.clone(),
                plan,
            };
            if send.send(Box::new(found)).is_ok() {
                wake();
            }
        });
        page.looking = Some(looking);
    }

    pub(crate) fn show_probes(&mut self, window: Area) {
        let Some(mut page) = self.probes.take() else { return };
        // It was closed meanwhile.
        let Some(board) = self.halves().find(|d| !d.is_schematic()).map(|d| d.board.clone()) else { return };
        match page.looking.as_ref().map(Receiver::try_recv) {
            Some(Ok(found)) => (page.found, page.looking) = (Some(found), None),
            Some(Err(TryRecvError::Disconnected)) => {
                return self.tell(say!("The places could not be found"), true);
            }
            _ => {}
        }
        // The copper of the areas follows by itself soon after new spots.
        if !std::ptr::eq(page.of.as_ptr(), Arc::as_ptr(&board)) {
            self.look_for_probes(&mut page, board);
        }
        self.ui.covered = true;
        self.ui.fill(window, 0.0, Color::hex(0).fade(0.45));
        let (mut go, mut close) = (false, false);
        for key in std::mem::take(&mut self.ui.input.keys) {
            match key {
                Key::Enter => go = true,
                Key::Escape => close = true,
                _ => {}
            }
        }
        let (w, h) = (1080.0f32.min(window.w - 24.0), 680.0f32.min(window.h - 16.0));
        let area = Area::new((window.w - w) / 2.0, ((window.h - h) * 0.4).max(8.0), w, h);
        self.ui.panel(area);
        let mut rest = area.inset(24.0, 18.0);
        let head = text(theme::TITLE, theme::TEXT).semibold();
        let quiet = text(theme::BODY, theme::QUIET);
        self.ui.text(rest.cut_top(22.0), Side::Left, ecad_say::Word(crate::app::Command::Probes.name()), head);
        let words = say!("A factory tests finished boards with needles. Each net that one can touch can be tested");
        self.ui.text(rest.cut_top(22.0), Side::Left, words, quiet);
        rest.cut_top(12.0);
        let mut foot = rest.cut_bottom(34.0);
        rest.cut_bottom(14.0);
        let mut side = rest.cut_right(LIST.min(rest.w * 0.6));
        rest.cut_right(24.0);
        self.ui.frame(rest, theme::SMALL_RADIUS, theme::GROUND, theme::PANEL_EDGE);

        let old = (page.wish.clone(), page.selected.clone());
        choices(&mut self.ui, &mut side, &mut page);
        side.cut_top(10.0);
        let is_busy = page.looking.is_some();
        match &page.found {
            Some(found) => {
                picture(&mut self.ui, rest.inset(12.0, 12.0), found);
                told(&mut self.ui, side, found, page.wish.machine);
            }
            None => _ = self.ui.text(rest, Side::Center, say!("Looking where needles can touch…"), quiet),
        }
        let again = old != (page.wish.clone(), page.selected.clone());
        if again {
            // The next look is about these.
            (page.of, page.said) = (Weak::new(), None);
        }

        if let Some(found) = page.found.take_if(|_| !is_busy && !again) {
            let count = found.plan.new_spots();
            let mut done = false;
            if count > 0 {
                let label = say!("Add {count} new spot|Add {count} new spots");
                if self.ui.main_button(&label, foot.cut_right(170.0)) || go {
                    page.said = Some(match self.add_probes(&found.plan) {
                        Ok(()) => (say!("Added, with their tracks and vias. Undo takes them back"), false),
                        Err(e) => (e, true),
                    });
                    done = true;
                }
            } else {
                close |= self.ui.main_button(say!("Done"), foot.cut_right(90.0)) || go;
            }
            foot.cut_right(8.0);
            if !done && !found.plan.probes.is_empty() && self.ui.side_button("list", foot.cut_right(110.0), say!("Save the list")) {
                page.said = Some(self.save_probes(&found.plan));
            }
            foot.cut_right(8.0);
            page.found = Some(found);
        }
        if page.found.as_ref().is_none_or(|f| f.plan.new_spots() > 0) || is_busy {
            close |= self.ui.side_button("Cancel", foot.cut_right(90.0), say!("Close"));
        }
        let small = text(theme::SMALL, theme::QUIET);
        match &page.said {
            _ if (is_busy || again) && page.found.is_some() => _ = self.ui.text(foot, Side::Left, say!("Looking again…"), small),
            Some((words, is_bad)) => {
                let color = if *is_bad { theme::ERROR } else { theme::TEXT };
                self.ui.text(foot, Side::Left, words, text(theme::SMALL, color));
            }
            None if page.found.as_ref().is_some_and(|f| f.plan.new_spots() > 0) => {
                let words = say!("New spots are bare copper, with a track or via where one is needed");
                self.ui.text(foot, Side::Left, words, small);
            }
            None => {}
        }
        if !close {
            self.probes = Some(page);
        }
    }

    fn add_probes(&mut self, plan: &Plan) -> Result<(), Said> {
        let shown = self.doc.as_ref().is_some_and(|d| !d.is_schematic());
        let doc = if shown { self.doc.as_mut() } else { self.other.as_mut().map(|o| &mut o.doc) };
        let doc = doc.ok_or(say!("The board was closed meanwhile"))?;
        let done = doc.change(ecad_probes::LABEL, |e| put(e, plan).map(|_| None));
        done.map_err(|e| say!("The spots could not be added: {e}"))?;
        self.after_change();
        Ok(())
    }

    /// Writes the list beside the board.
    fn save_probes(&self, plan: &Plan) -> (Said, bool) {
        let Some(doc) = self.halves().find(|d| !d.is_schematic()) else { return Default::default() };
        let name = doc.path.file_stem().unwrap_or_default().to_string_lossy();
        let name = format!("{name}-probes.csv");
        let table = list(&doc.board, plan, ecad_fab::origin(&doc.board));
        match ecad_save::write(doc.path.with_file_name(&name), table) {
            Ok(()) => (say!("The list is in {name}, beside the board"), false),
            Err(e) => (crate::unread::unwritten(&e), true),
        }
    }
}

/// What the person decides.
fn choices(ui: &mut Ui, side: &mut Area, page: &mut Probes) {
    let label = text(theme::BODY, theme::QUIET);
    let row = |ui: &mut Ui, side: &mut Area, words: Said| {
        let mut row = side.cut_top(30.0);
        side.cut_top(6.0);
        ui.text(row.cut_left(90.0), Side::Left, words, label);
        row
    };
    let place = row(ui, side, say!("Tested by"));
    let ways = [(say!("A frame of needles"), Machine::Bed), (say!("Flying needles"), Machine::Flying)];
    if let Some(machine) = ui.one_of("machine", place, &ways, page.wish.machine) {
        let without = std::mem::take(&mut page.wish.without);
        page.wish = Wish { without, add: page.wish.add, ..Wish::new(machine) };
    }
    let words = match page.wish.machine {
        Machine::Bed => say!("Touches all at once. Takes seconds, but the frame is made for this board"),
        Machine::Flying => say!("Touch a few at a time. Takes minutes for each board, and needs no frame"),
    };
    ui.text(side.cut_top(16.0), Side::Left, words, text(theme::SMALL, theme::QUIET));
    side.cut_top(8.0);
    let place = row(ui, side, say!("From"));
    let sides = [(say!("The back"), Sides::Back), (say!("The front"), Sides::Front), (say!("Both"), Sides::Both)];
        if let Some(sides) = ui.one_of("side", place, &sides, page.wish.sides) {
        page.wish.sides = sides;
    }
    if ui.check("new spots", side.cut_top(24.0), say!("Make new spots for nets that nothing reaches"), page.wish.add.is_some()) {
        page.wish.add = if page.wish.add.is_some() { None } else { Wish::new(page.wish.machine).add };
    }
    if let Some((nets, on)) = &mut page.selected {
        let words = match nets.first().filter(|_| nets.len() == 1) {
            Some(one) => say!("Leave out {}, which you selected", crate::facts::net_words(one)),
            None => say!("Leave out the {} nets you selected", nets.len()),
        };
        if ui.check("leave out", side.cut_top(24.0), &words, *on) {
            *on = !*on;
        }
    }
    if ui.check("distances", side.cut_top(24.0), say!("Distances as my test house wants them"), page.exact) {
        page.exact = !page.exact;
    }
    if !page.exact {
        return;
    }
    for (i, (words, value, step)) in EXACT.into_iter().enumerate() {
        if i == 5 && page.wish.add.is_none() {
            continue;
        }
        let mut row = side.cut_top(26.0);
        row.cut_left(26.0);
        let more = ui.side_button(&format!("more {i}"), row.cut_right(26.0).inset(0.0, 1.0), "+");
        let place = row.cut_right(74.0);
        let less = ui.side_button(&format!("less {i}"), row.cut_right(26.0).inset(0.0, 1.0), "–");
        let value = value(&mut page.wish);
        ui.text(place, Side::Center, &say!("{} mm", format_mm(*value)), text(theme::BODY, theme::TEXT));
        ui.text(row, Side::Left, ecad_say::Word(words), label);
        match (more, less) {
            (true, _) => *value += step,
            (_, true) => *value = (*value - step).max(step),
            _ => {}
        }
    }
}

/// The board from the front, with all needles on it and what they don't reach.
fn picture(ui: &mut Ui, mut area: Area, found: &Found) {
    let small = text(theme::SMALL, theme::QUIET);
    let mut key = area.cut_bottom(20.0);
    area.cut_bottom(6.0);
    let signs = [(true, true, say!("touches what is there")), (true, false, say!("new spot")), (false, false, say!("not reached"))];
    for (is_reached, is_old, words) in signs {
        let at = key.cut_left(14.0);
        sign(ui, [at.x + 6.0, at.y + at.h / 2.0], 4.5, is_reached, is_old);
        let wide = ui.width(&words, small);
        ui.text(key.cut_left(wide + 18.0), Side::Left, words, small);
    }
    over(ui, area, found.seen, found.mini.as_ref(), |ui, at, k| {
        ui.fill(area, 0.0, theme::GROUND.fade(0.55));
        for p in &found.missed {
            sign(ui, at(*p), 3.0, false, false);
        }
        for p in &found.plan.probes {
            let size = (f64::from(p.wide) * k) as f32 / 2.0;
            sign(ui, at(p.at), size.clamp(2.0, 6.0), true, !matches!(p.on, On::New(_)));
        }
    });
}

/// Full for what is there already, a ring with a dot for a new spot, a cross for what no needle reaches.
fn sign(ui: &mut Ui, [x, y]: [f32; 2], r: f32, is_reached: bool, is_old: bool) {
    let disc = |r: f32| Area::new(x - r, y - r, 2.0 * r, 2.0 * r);
    match (is_reached, is_old) {
        (true, true) => ui.fill(disc(r), r, theme::TEXT),
        (true, false) => {
            ui.frame(disc(r), r, theme::GROUND, theme::TEXT);
            ui.fill(disc(r * 0.4), r * 0.4, theme::TEXT);
        }
        _ => {
            ui.line([x - r, y - r], [x + r, y + r], 1.5, theme::WARNING);
            ui.line([x - r, y + r], [x + r, y - r], 1.5, theme::WARNING);
        }
    }
}

/// How much they reach, and why not the rest.
fn told(ui: &mut Ui, mut area: Area, found: &Found, machine: Machine) {
    let plan = &found.plan;
    let body = text(theme::BODY, theme::TEXT);
    let small = text(theme::SMALL, theme::QUIET);
    ui.text(area.cut_top(24.0), Side::Left, Said::known(plan.says()), body.semibold());
    let new = plan.new_spots();
    let old = say!("{} touches what is there|{} touch what is there", plan.probes.len() - new);
    let new = say!("{new} needs a new spot|{new} need a new spot");
    ui.text(area.cut_top(18.0), Side::Left, old.then(new, ", "), body);
    area.cut_top(8.0);
    let name = |n: NetId| crate::facts::net_words(&found.names[n.0 as usize]);
    let mut all: Vec<(Said, Said)> = Vec::new();
    for (why, nets) in plan.missed_by_reason() {
        let names: Vec<Said> = nets.iter().map(|n| name(*n)).collect();
        all.push((say!("{} not reached: {}", nets.len(), Said::known(why.words())), Said::join(names, ", ")));
    }
    if !plan.few.is_empty() {
        let names: Vec<Said> = plan.few.iter().map(|(n, has, wants)| say!("{} ({has} of {wants})", name(*n))).collect();
        all.push((say!("Too few needles for the current they carry"), Said::join(names, ", ")));
    }
    if machine == Machine::Bed {
        let sizes = plan.sizes();
        if !sizes.is_empty() {
            let why = say!("Thick ones last longer and cost less. They need more room between them");
            all.push((say!("Needles: {}", Said::join(sizes.into_iter().map(Said::known), ", ")), why));
        }
        if !plan.tall.is_empty() {
            let parts: Vec<Said> = plan.tall.iter().map(|(p, mm)| say!("{p} ({mm:.1} mm)")).collect();
            all.push((say!("Tall parts, for which the frame is milled out"), Said::join(parts, ", ")));
        }
        if plan.holes < 2 {
            let why = say!("The frame holds the board by two holes of 3 mm without copper, in opposite corners");
            let has = match plan.holes {
                0 => say!("The board has no hole for the frame"),
                _ => say!("The board has only one hole for the frame"),
            };
            all.push((has, why));
        }
    }
    ui.scrolled("probes", area, |ui, mut inside| {
        let top = inside.y;
        inside.w -= 10.0;
        for (head, below) in &all {
            for line in ui.wrapped(head, inside.w, 2, body) {
                ui.text(inside.cut_top(19.0), Side::Left, &line, body);
            }
            for line in ui.wrapped(below, inside.w, 6, small) {
                ui.text(inside.cut_top(16.0), Side::Left, &line, small);
            }
            inside.cut_top(8.0);
        }
        inside.y - top
    });
}