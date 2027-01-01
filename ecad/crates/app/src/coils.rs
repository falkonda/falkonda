//! The coil designer: one says what a coil or a flat transformer must do, and sees two or three side by side, each drawn to
//! scale. A side can be pulled, and turns, track and gap stepped: the values follow at once. One click puts it on the board.

use crate::app::App;
use crate::around::first_large as capital;
use crate::document::{Document, Target};
use crate::input::Key;
use crate::line::Line;
use crate::theme::{self, Color};
use crate::tools::Command;
use crate::ui::{Area, Side, Ui, id, text};
use ecad_board::{Board, Layer};
use ecad_geom::Pt;
use ecad_say::{Said, say};
use ecad_scene::Surface;
use ecad_sexpr::NodeId;
use ecad_winding::{Coil, Found, KEPT, Offer, Place, Wound, answer, ask::HINT};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError, channel};

const WIDE: f32 = 760.0;
const FIELD: f32 = 34.0;
const ROW: f32 = 21.0;
/// For what the lines are called.
const NAMES: f32 = 122.0;
const HEAD: f32 = 40.0;
const LINE: f32 = 18.0;
/// The drawing of the chosen one.
const DRAWN: f32 = 210.0;
/// What stands there at first, so that one sees at once how to ask.
const EXAMPLE: &str = "10 uH, 1 A, at most 20 mm wide";
/// So near to a side it can be taken hold of.
const NEAR: f32 = 6.0;

pub(crate) struct Coils {
    asked: Line,
    place: Arc<Place>,
    found: Result<Found, String>,
    chosen: usize,
    /// Searches, and the words that it searches for.
    running: Option<(Receiver<Option<Result<Found, String>>>, String)>,
    searched: String,
    /// The coil that is there already, until its values are worked out, and its words.
    old: Option<(Arc<Board>, NodeId, String)>,
    /// The part whose place it takes, with its name.
    part: Option<(NodeId, String)>,
    /// Where the middle of the chosen one went while sides were pulled, and the coil before the pull that is going on.
    shift: [f64; 2],
    pull: Option<Pull>,
    /// Where the sides of the drawing are on the screen.
    sides: Option<[Area; 4]>,
}

struct Pull {
    side: usize,
    from: [f32; 2],
    scale: f64,
    coil: Coil,
    shift: [f64; 2],
}

#[derive(Clone, Copy)]
enum Step {
    Turns,
    Track,
    Gap,
}

impl Coils {
    pub fn line(&mut self) -> &mut Line {
        &mut self.asked
    }

    fn offer(&self) -> Option<&Offer> {
        match &self.found {
            Ok(Found::Coils(all)) => all.get(self.chosen),
            _ => None,
        }
    }

    /// Takes the place of the chosen one. Nothing happens if so many turns find no room.
    fn take(&mut self, new: Option<Offer>) {
        if let (Ok(Found::Coils(all)), Some(new)) = (&mut self.found, new)
            && let Some(old) = all.get_mut(self.chosen)
        {
            *old = new;
        }
    }

    fn step(&mut self, what: Step, up: bool) {
        let Some(offer) = self.offer() else { return };
        let mut coil = offer.coil.clone();
        let by = |v: f64, least: f64| (v + if up { 0.05 } else { -0.05 }).max(least);
        match what {
            Step::Turns => coil.turns = if up { coil.turns + 1 } else { coil.turns.saturating_sub(1).max(1) },
            Step::Track => coil.width = by(coil.width, self.place.track),
            Step::Gap => coil.gap = by(coil.gap, self.place.gap),
        }
        let new = offer.changed(coil, false);
        self.take(new);
    }
}

pub(crate) fn is_coil(doc: &Document, t: &Target) -> Option<(NodeId, String)> {
    let p = match *t {
        Target::Part(p) => p,
        Target::Item(i) => doc.part_of(i)?,
        _ => return None,
    };
    let f = doc.board.footprints.get(p as usize).filter(|_| !doc.is_schematic())?;
    let begins = f.reference().starts_with(['L', 'T']);
    (f.field(KEPT).is_some() || (begins && (2..=8).contains(&f.pads.len()))).then(|| (f.node, f.reference().to_owned()))
}

impl App {
    /// Opens the designer, with the chosen coil if there is one.
    pub(crate) fn open_coils(&mut self) {
        if self.refuses() {
            return;
        }
        let Some(doc) = self.doc.as_ref().filter(|d| !d.is_schematic()) else { return };
        let board = doc.board.clone();
        let place = Arc::new(Place::of(&board));
        let part = match &doc.selection[..] {
            [t] => is_coil(doc, t),
            _ => None,
        };
        let f = part.as_ref().and_then(|p| board.footprints.iter().find(|f| f.node == p.0));
        // One that is there already is shown as it is, to be changed.
        let old = f.and_then(|f| ecad_winding::kept(f, &place.stack).map(|_| (board.clone(), f.node, ecad_winding::asked(&board, f))));
        // What the schematic says about the part is asked for.
        let value = f.map(|f| format!("{}, 1 A", f.value())).filter(|v| matches!(ecad_winding::ask::read(v), Some(Ok(_))));
        let words = match &old {
            Some((.., words)) => words.clone(),
            None => value.clone().unwrap_or_else(|| EXAMPLE.to_owned()),
        };
        let mut asked = Line::default();
        asked.insert(&words);
        if old.is_none() {
            // The first letter takes the place of the example.
            asked.put(0, false);
            asked.put(words.len(), true);
        }
        self.palette = None;
        self.coils = Some(Coils { asked, place, found: Err(String::new()), chosen: 0, running: None, searched: String::new(), old, part, shift: [0.0; 2], pull: None, sides: None });
        self.look_for_coils();
        self.hover(None);
    }

    /// What is offered: what each is, and its table. Empty if nothing fits or the designer is closed.
    pub fn offered_coils(&self) -> Vec<String> {
        let all = self.coils.as_ref().and_then(|c| c.found.as_ref().ok());
        all.map_or(Vec::new(), |all| {
            let table = all.table();
            (0..all.len()).map(|i| table.iter().map(|(n, cells)| format!("{n} {}", cells[i])).fold(all.title(i).0, |a, b| a + "; " + &b)).collect()
        })
    }

    pub fn no_coil(&self) -> Option<&str> {
        self.coils.as_ref()?.found.as_ref().err().map(String::as_str)
    }

    /// Where a side of the drawn coil can be taken hold of: left, right, bottom, top.
    pub fn side_of_coil(&self, side: usize) -> Option<[f32; 2]> {
        let a = self.coils.as_ref()?.sides?[side];
        Some([a.x + 0.5 * a.w, a.y + 0.5 * a.h])
    }

    pub fn searches_coils(&self) -> bool {
        self.coils.as_ref().is_some_and(|c| c.running.is_some() || c.old.is_some() || c.searched != c.asked.text())
    }

    /// A search takes up to a second or two, so it runs in the background, for the words as they are once the one before is done.
    pub(crate) fn look_for_coils(&mut self) {
        let Some(c) = &mut self.coils else { return };
        if let Some((running, words)) = &c.running {
            match running.try_recv() {
                Err(TryRecvError::Empty) => return,
                answer => {
                    let answer = answer.unwrap_or_else(|_| Some(Err("The calculation stopped because of a fault in this program.".into())));
                    c.found = answer.unwrap_or_else(|| Err(HINT.to_owned()));
                    c.searched.clone_from(words);
                    (c.chosen, c.shift, c.pull, c.running) = (0, [0.0; 2], None, None);
                }
            }
        }
        let words = c.asked.text().to_owned();
        if words == c.searched && c.old.is_none() {
            return;
        }
        // The one of a designer that was closed goes on for a moment. Many of them would hold up all other work, such as
        // the copper that saving waits for.
        if self.coil_search.strong_count() > 0 {
            return;
        }
        let alive = Arc::new(());
        self.coil_search = Arc::downgrade(&alive);
        let (send, running) = channel();
        c.running = Some((running, words.clone()));
        let old = c.old.take().filter(|o| o.2 == words);
        let (place, wake) = (c.place.clone(), self.wake.clone());
        self.compute.pool.spawn(move || {
            let on = |(board, node, _): (Arc<Board>, NodeId, String)| Offer::on(&board, board.footprints.iter().find(|f| f.node == node)?, &place.stack);
            let found = old.and_then(on).map(|o| Ok(Found::Coils(vec![o]))).or_else(|| answer(&words, &place));
            drop(alive);
            let _ = send.send(found);
            wake();
        });
    }

    pub(crate) fn show_coils(&mut self, window: Area) {
        self.look_for_coils();
        let Some(mut c) = self.coils.take() else { return };
        self.ui.covered = true;
        self.ui.fill(window, 0.0, Color::hex(0).fade(0.35));
        let typed = std::mem::take(&mut self.ui.input.text);
        // Nothing typed would still take away what is marked.
        if !typed.is_empty() {
            c.asked.insert(&typed);
        }
        let (mut go, mut close) = (false, false);
        let count = c.found.as_ref().map_or(0, Found::len);
        let mods = self.ui.input.mods;
        let chosen = c.chosen;
        for key in std::mem::take(&mut self.ui.input.keys) {
            match key {
                Key::Escape => close = true,
                Key::Enter => go = true,
                Key::Down | Key::Tab if count > 0 => c.chosen = (c.chosen + 1) % count,
                Key::Up if count > 0 => c.chosen = (c.chosen + count - 1) % count,
                key => drop(c.asked.key(key, mods)),
            }
        }
        let is_busy = c.running.is_some() || c.old.is_some() || c.asked.text() != c.searched;
        let table = c.found.as_ref().map_or(Vec::new(), Found::table);
        let w = WIDE.min(window.w - 24.0);
        let fixed = 20.0 + 22.0 + 10.0 + FIELD + 12.0 + 12.0 + 30.0 + 18.0;
        let of_table = if table.is_empty() { 60.0 } else { HEAD + table.len() as f32 * ROW + 10.0 };
        let below = if table.is_empty() { 0.0 } else { (window.h - 24.0 - fixed - of_table).clamp(0.0, DRAWN) };
        let h = fixed + of_table + below;
        let area = Area::new((window.w - w) / 2.0, ((window.h - h) * 0.4).max(8.0), w, h);
        self.ui.panel(area);
        let mut rest = Area { y: area.y + 20.0, h: h - 38.0, ..area }.inset(22.0, 0.0);
        self.ui.text(rest.cut_top(22.0), Side::Left, say!("Coil designer"), text(theme::TITLE, theme::TEXT).semibold());
        rest.cut_top(10.0);
        let field = rest.cut_top(FIELD);
        self.ui.frame(field, theme::SMALL_RADIUS, theme::FIELD, theme::CONTROL);
        self.ui.typed(id("coil asked"), field.inset(10.0, 0.0), &mut c.asked, FIELD, text(theme::BODY, theme::TEXT));
        let under = rest.cut_top(12.0);
        if is_busy {
            self.ui.moving_line(Area { h: 2.0, y: under.y + 5.0, ..under }, self.now);
        }

        let mut foot = rest.cut_bottom(30.0);
        rest.cut_bottom(12.0);
        match &c.found {
            Err(why) => {
                let why = if why.is_empty() { Said::from(HINT.to_owned()) } else { Said::from(why.clone()) };
                let is_quiet = is_busy || c.asked.text().trim().is_empty();
                let style = text(theme::BODY, if is_quiet { theme::QUIET } else { theme::WARNING });
                for line in self.ui.wrapped(why, rest.w, 3, style) {
                    self.ui.text(rest.cut_top(20.0), Side::Left, &line, style);
                }
            }
            Ok(all) => {
                let mut top = rest.cut_top(HEAD + table.len() as f32 * ROW);
                let wide = ((top.w - NAMES) / all.len() as f32).min(250.0);
                let names = top.cut_left(NAMES);
                for (i, (name, _)) in table.iter().enumerate() {
                    let row = Area::new(names.x, names.y + HEAD + i as f32 * ROW, NAMES, ROW);
                    self.ui.text(row, Side::Left, *name, text(theme::SMALL, theme::QUIET));
                }
                for k in 0..all.len() {
                    let column = top.cut_left(wide);
                    let r = self.ui.sense(id(("coil", k)), column);
                    if k == c.chosen {
                        self.ui.fill(column, theme::SMALL_RADIUS, theme::PRESSED);
                    } else if r.hovered {
                        self.ui.fill(column, theme::SMALL_RADIUS, theme::HOVER);
                    }
                    if r.clicked {
                        c.chosen = k;
                    }
                    let mut inner = column.inset(10.0, 0.0);
                    let mut head = inner.cut_top(HEAD).inset(0.0, 3.0);
                    let (kind, best) = all.title(k);
                    self.ui.text(head.cut_top(18.0), Side::Left, capital(&best), text(theme::BODY, theme::TEXT).semibold());
                    self.ui.text(head, Side::Left, kind, text(theme::SMALL, theme::QUIET));
                    for (_, cells) in &table {
                        let style = text(theme::BODY, theme::TEXT);
                        self.ui.text(inner.cut_top(ROW), Side::Left, &cells[k], if k == c.chosen { style.medium() } else { style });
                    }
                }
                rest.cut_top(10.0);
            }
        }
        if c.chosen != chosen {
            (c.shift, c.pull) = ([0.0; 2], None);
        }
        if below > 5.0 * LINE {
            self.ui.fill(Area { h: 1.0, ..rest }, 0.0, theme::PANEL_EDGE);
            rest.cut_top(8.0);
            let drawn = rest.cut_left((0.46 * rest.w).min(300.0));
            c.draw(&mut self.ui, drawn);
            rest.cut_left(16.0);
            c.tell(&mut self.ui, rest, true);
        } else if below > LINE {
            // In a small window what one has to know counts more than the drawing.
            c.tell(&mut self.ui, rest, false);
        }
        if let (Ok(_), false) = (&c.found, is_busy) {
            let label = match &c.part {
                Some((_, name)) => say!("Put it at {name}"),
                None => say!("Put it on the board"),
            };
            go |= self.ui.main_button(label, foot.cut_right(160.0));
            foot.cut_right(8.0);
            close |= self.ui.side_button("Close coils", foot.cut_right(80.0), say!("Close"));
            foot.cut_right(12.0);
            self.ui.text(foot, Side::Left, say!("Worked out from the copper, not measured"), text(theme::SMALL, theme::QUIET));
            if go {
                return self.put_coil(c);
            }
        } else {
            close |= self.ui.side_button("Close coils", foot.cut_right(80.0), say!("Close"));
        }
        let outside = self.ui.input.pressed.is_some() && self.ui.input.pointer.is_some_and(|p| !area.has(p));
        if !close && !outside {
            self.coils = Some(c);
        }
    }

    fn put_coil(&mut self, c: Coils) {
        let Ok(found) = &c.found else { return };
        let Some(wound) = found.wound(c.chosen) else { return };
        let Some(doc) = &mut self.doc else { return };
        let board = doc.board.clone();
        let own = match &wound {
            Wound::Coil(coil) => ecad_winding::own_place(&board, coil),
            Wound::Transformer(_) => None,
        };
        let words = c.asked.text();
        let moved = Pt { x: (c.shift[0] * 1e6) as i32, y: (-c.shift[1] * 1e6) as i32 };
        let old = c.part.as_ref().and_then(|p| board.footprints.iter().find(|f| f.node == p.0));
        let is_wound = old.is_some_and(|f| f.field(KEPT).is_some());
        let letter = if matches!(wound, Wound::Coil(_)) { "L" } else { "T" };
        let name = c.part.as_ref().map_or_else(|| ecad_winding::free_name(&board, letter), |p| p.1.clone());
        let mut new = None;
        let done = doc.change("Coil", |e| {
            let node = match old {
                // A coil that was changed keeps its place, and the sides that nobody pulled.
                Some(f) => ecad_winding::put_for(e, f.node, &wound, words, own.or(is_wound.then(|| f.transform.translate + moved)))?,
                None => ecad_winding::put(e, &wound, words, &name, own.unwrap_or_else(|| ecad_winding::middle(&board)), &[])?,
            };
            new = Some(node);
            Ok(Some(vec![node]))
        });
        if let Err(why) = done {
            return self.tell(say!("The coil was not put there: {why}", why = why.to_string()), true);
        }
        // The schematic hears of it, or the next update would bring the old part back.
        if c.part.is_some()
            && let Some(node) = new
            && let Some(f) = self.doc.as_ref().and_then(|d| d.board.footprints.iter().find(|f| f.node == node))
        {
            let all = [(node, f.lib_id.clone())];
            self.tell_schematic("Coil", &crate::keep::Told::Field("Footprint"), &all);
        }
        self.after_change();
        let hangs = c.part.is_none() && own.is_none();
        if hangs {
            self.run(Command::Move);
        }
        self.tell(if hangs { say!("{name} hangs on the pointer. Click where it goes") } else { say!("{name} is a coil of tracks now. Nothing else of copper goes there") }, false);
    }
}

impl Coils {
    /// The chosen one, to scale, with sides that can be pulled.
    fn draw(&mut self, ui: &mut Ui, area: Area) {
        let Ok(found) = &self.found else { return };
        let Some(wound) = found.wound(self.chosen) else { return };
        let coils: Vec<&Coil> = match &wound {
            Wound::Coil(c) => vec![c],
            Wound::Transformer(t) => t.windings.iter().collect(),
        };
        let size = match &wound {
            Wound::Coil(c) => c.form.size(),
            Wound::Transformer(t) => t.size(),
        };
        ui.fill(area, theme::SMALL_RADIUS, theme::BOARD);
        let inner = area.inset(14.0, 14.0);
        // While one side is pulled the scale stays, or the side would run away from under the pointer.
        let scale = self.pull.as_ref().map_or_else(|| f64::min(f64::from(inner.w) / size[0], f64::from(inner.h) / size[1]), |p| p.scale);
        let middle = [area.x + 0.5 * area.w, area.y + 0.5 * area.h];
        let moved = self.pull.as_ref().map_or([0.0; 2], |p| [0, 1].map(|d| self.shift[d] - p.shift[d]));
        let at = |p: [f64; 2]| [middle[0] + ((p[0] + moved[0]) * scale) as f32, middle[1] - ((p[1] + moved[1]) * scale) as f32];
        ui.clipped(area, |ui| {
            theme::over(Some(theme::Over::Board));
            if let Wound::Transformer(t) = &wound {
                for [a, b] in t.slots() {
                    let (a, b) = (at(a), at(b));
                    ui.frame(Area::new(a[0], b[1], b[0] - a[0], a[1] - b[1]), 0.0, theme::GROUND, theme::CONTROL);
                }
            }
            let last = coils.iter().map(|c| c.stack.layers()).max().unwrap_or(1) - 1;
            let drawings: Vec<_> = coils.iter().filter_map(|c| ecad_winding::draw(c)).collect();
            // The back first, so that the front lies over it.
            for layer in (0..=last).rev() {
                let on = if layer == 0 { Layer::F_CU } else if layer == last { Layer::B_CU } else { Layer::inner(layer as u32).unwrap_or(Layer::B_CU) };
                let color = theme::surface(Surface::Layer(on)).fade(if layer == 0 { 1.0 } else { 0.45 });
                for p in drawings.iter().flat_map(|d| &d.pieces).filter(|p| p.layer() == layer) {
                    let wide = ((p.width() * scale) as f32).max(1.0);
                    for s in p.points().windows(2) {
                        ui.line(at(s[0]), at(s[1]), wide, color);
                    }
                }
            }
            for h in drawings.iter().flat_map(|d| &d.holes) {
                let (p, r, hole) = (at(h.at), (0.5 * h.size * scale) as f32, (0.5 * h.drill * scale) as f32);
                ui.fill(Area::new(p[0] - r, p[1] - r, 2.0 * r, 2.0 * r), r, theme::TEXT.fade(0.8));
                ui.fill(Area::new(p[0] - hole, p[1] - hole, 2.0 * hole, 2.0 * hole), hole, theme::GROUND);
            }
            theme::over(None);
        });
        let Wound::Coil(_) = &wound else { return };
        let (low, high) = (at([-0.5 * size[0], -0.5 * size[1]]), at([0.5 * size[0], 0.5 * size[1]]));
        let (w, h) = (high[0] - low[0], low[1] - high[1]);
        let sides = [
            Area::new(low[0] - NEAR, high[1], 2.0 * NEAR, h),
            Area::new(high[0] - NEAR, high[1], 2.0 * NEAR, h),
            Area::new(low[0], low[1] - NEAR, w, 2.0 * NEAR),
            Area::new(low[0], high[1] - NEAR, w, 2.0 * NEAR),
        ];
        self.sides = Some(sides);
        let mut held = None;
        for (side, grip) in sides.into_iter().enumerate() {
            let r = ui.sense(id(("coil side", side)), grip);
            let is_held = r.held;
            if is_held {
                held = Some(side);
            }
            let line = if side < 2 { Area::new(grip.x + NEAR - 0.5, grip.y, 1.0, grip.h) } else { Area::new(grip.x, grip.y + NEAR - 0.5, grip.w, 1.0) };
            ui.fill(line, 0.0, if is_held || r.hovered { ui.light } else { theme::CONTROL });
        }
        let Some(offer) = self.offer().cloned() else { return };
        match (held, ui.input.pointer) {
            (Some(side), Some(p)) => {
                let pull = self.pull.get_or_insert_with(|| Pull { side, from: p, scale, coil: offer.coil.clone(), shift: self.shift });
                let axis = pull.side / 2;
                let sign = if matches!(pull.side, 0 | 3) { -1.0 } else { 1.0 };
                let by = sign * f64::from(p[axis] - pull.from[axis]) / pull.scale;
                // In steps of a tenth of a millimetre.
                let (coil, shift) = pull.coil.pulled(pull.side, (by * 10.0).round() / 10.0);
                if coil.form != offer.coil.form
                    && let Some(new) = offer.changed(coil, true)
                {
                    self.shift = [0, 1].map(|d| pull.shift[d] + shift[d]);
                    self.take(Some(new));
                }
            }
            _ if self.pull.is_some() => {
                // Let go: now as exactly as it can be.
                self.pull = None;
                let new = offer.changed(offer.coil.clone(), false);
                self.take(new);
            }
            _ => {}
        }
    }

    /// What can be stepped, and what one has to know.
    fn tell(&mut self, ui: &mut Ui, mut area: Area, has_steps: bool) {
        if let Some(offer) = self.offer().filter(|_| has_steps) {
            let c = &offer.coil;
            let steps = [(Step::Turns, say!("Turns"), c.turns.to_string()), (Step::Track, say!("Track"), format!("{:.2} mm", c.width)), (Step::Gap, say!("Gap"), format!("{:.2} mm", c.gap))];
            let mut row = area.cut_top(26.0);
            let wide = [0.28, 0.38, 0.34].map(|part| part * row.w);
            let mut asked = None;
            for ((what, name, value), wide) in steps.into_iter().zip(wide) {
                let mut cell = row.cut_left(wide);
                let label = ui.width(&name, text(theme::SMALL, theme::QUIET)) + 6.0;
                ui.text(cell.cut_left(label), Side::Left, &name, text(theme::SMALL, theme::QUIET));
                if ui.button(say!("{name}: less", name = name.clone()), cell.cut_left(22.0), "\u{2212}", false) {
                    asked = Some((what, false));
                }
                let across = ui.width(&value, text(theme::BODY, theme::TEXT)) + 8.0;
                ui.text(cell.cut_left(across), Side::Center, &value, text(theme::BODY, theme::TEXT));
                if ui.button(say!("{name}: more", name = name.clone()), cell.cut_left(22.0), "+", false) {
                    asked = Some((what, true));
                }
            }
            if let Some((what, up)) = asked {
                self.step(what, up);
            }
            let style = text(theme::SMALL, theme::QUIET);
            ui.text(area.cut_top(LINE + 4.0), Side::Left, say!("Pull a side of the drawing: the values follow"), style);
        }
        let Ok(found) = &self.found else { return };
        for note in found.notes(self.chosen) {
            for line in ui.wrapped(Said::from(note), area.w, 3, text(theme::SMALL, theme::TEXT)) {
                if area.h >= LINE {
                    ui.text(area.cut_top(LINE), Side::Left, &line, text(theme::SMALL, theme::TEXT));
                }
            }
            area.cut_top(3.0);
        }
    }
}
