//! How many copper layers a new board gets. The best number is worked out from its parts and taken
//! at once. Above the cut through the board stands why, and what another number would cost; a
//! click takes it, whatever we think of it.

use ecad_say::{Said, say, word};
use crate::app::{App, Command};
use crate::document::{Document, Target};
use crate::lay::Origin;
use crate::theme;
use crate::ui::{Area, Side, TextStyle, Ui, id, text};
use crate::whole::Again;
use ecad_board::{Board, EditError, Layer, ViaKind};
use ecad_metal::Metal;
use ecad_roles::{Drawn, Roles};
use ecad_metal::{CONDUCTS, THICKNESSES};
use ecad_stackup::{Choice, MOST, Offer, offer, with_layers};
use std::cell::RefCell;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::sync::{Arc, Weak};

const HEAD: f32 = theme::HEAD_ROW + 8.0;
const NUMBERS: f32 = 28.0;
const STEP: f32 = 16.0;
const SMALL: TextStyle = text(theme::SMALL, theme::QUIET);
/// What the numbers for aluminium are, while one points at them.
const SAYS: [&str; 3] = [
    "How thick the whole board is. 1.6 mm is usual, and stays flat.",
    "How well the thin layer below the copper passes heat on. 1 is usual. More costs more, and not every factory has it.",
    "White throws the light back. Black hides the board behind a dark front.",
];
/// What one gets with the one layer.
const METAL: &str = "Takes the heat of lights and power parts away. All parts are on the front and lie flat: no vias, no legs, nothing on the back.";
/// The most lines of words.
const LINES: usize = 5;
/// Another sentence is only added if all fit in this.
const SHORT: usize = 3;

/// What counts for the choice. Where the parts are does not matter.
#[derive(Clone, Copy, PartialEq)]
struct About {
    parts: usize,
    nets: usize,
    thickness: i32,
}

impl About {
    fn of(board: &Board) -> About {
        About { parts: board.footprints.len(), nets: board.nets.len(), thickness: board.thickness }
    }
}

#[derive(Default)]
pub(crate) struct Layers {
    pub offer: Option<Arc<Offer>>,
    about: Option<About>,
    work: Option<Receiver<Offer>>,
    /// What is known about the boards asked about last.
    known: RefCell<Vec<(Weak<Board>, Known)>>,
    /// The new board that gets the best number as soon as it is known.
    new: Option<Weak<Board>>,
    /// More numbers were asked for than are worth a thought.
    most: usize,
    /// Lines that the longest words need. There is always room for them, so that nothing jumps
    /// while one points at numbers.
    lines: usize,
}

/// How the board got what is on it.
pub(crate) enum Made {
    /// There is no copper on it yet.
    Bare,
    /// We made all of it, from this.
    Whole(Again),
    /// We placed its parts, and nothing was changed since.
    Placed(Origin),
    /// Somebody worked on it.
    Own,
}

/// How many copper layers a board has. A board on aluminium has one, though KiCad always writes a second.
pub(crate) fn count(board: &Board) -> usize {
    if ecad_board::is_on_metal(&board.doc) {
        return 1;
    }
    board.layers.iter().filter(|l| l.layer.is_copper()).count()
}

fn has_stack(board: &Board) -> bool {
    ecad_board::has_chosen_stack(&board.doc)
}

/// What is asked about a board for each picture. To look it up means to go through all of its file.
#[derive(Clone, PartialEq)]
pub(crate) struct Known {
    pub layers: usize,
    metal: Option<(Metal, String)>,
    /// The material between two copper layers and its height, from the front to the back.
    pub between: Arc<Vec<(String, i32)>>,
}

impl Known {
    fn of(board: &Board) -> Known {
        let metal = Metal::of(board).map(|m| (m, ecad_metal::mask(board).unwrap_or_else(|| "White".to_owned())));
        Known { layers: count(board), metal, between: Arc::new(ecad_fab::between_copper(board)) }
    }
}

/// The number of layers that somebody chose for a board: for a plain one of two layers it is still
/// open.
pub(crate) fn chosen(board: &Board) -> Option<usize> {
    let count = count(board);
    (count != 2 || has_stack(board)).then_some(count)
}

/// Takes everything off that is on copper layers which a board with so many has not. Says how much
/// that is, in words.
fn clear_layers(board: &mut Board, count: usize) -> Result<Option<Said>, EditError> {
    let copper = board.layers.iter().filter(|l| l.layer.is_copper()).map(|l| l.layer);
    let inner = |l: &Layer| !l.is_outer_copper();
    let gone: Vec<Layer> = copper
        .filter(inner)
        .filter(|l| l.copper_depth().is_some_and(|d| d as usize > count - 2))
        .collect();
    if gone.is_empty() {
        return Ok(None);
    }
    let is_gone = |l: Layer| gone.contains(&l);
    let tracks: Vec<_> = board.tracks.iter().filter(|t| is_gone(t.layer)).map(|t| t.node).collect();
    let is_cut =
        |v: &&ecad_board::Via| v.kind != ViaKind::Through && (is_gone(v.top) || is_gone(v.bottom));
    let vias: Vec<_> = board.vias.iter().filter(is_cut).map(|v| v.node).collect();
    let (mut zones, mut parts) = (Vec::new(), Vec::new());
    for z in board.zones.iter().filter(|z| z.layers.iter().any(is_gone)) {
        let stays = z.layers.iter().any(|l| l.is_copper() && !is_gone(l));
        if stays { parts.push(z.node) } else { zones.push(z.node) }
    }
    let on = |all: ecad_board::LayerSet| !all.is_empty() && all.iter().all(is_gone);
    let shapes = board.shapes.iter().filter(|s| on(s.layers)).map(|s| s.node);
    let texts = board.texts.iter().filter(|t| is_gone(t.layer)).map(|t| t.node);
    let others: Vec<_> = shapes.chain(texts).collect();
    let all: Vec<_> = [&tracks[..], &vias, &zones, &others].concat();
    let names: Vec<String> = gone.iter().map(|l| l.name().to_string()).collect();
    board.edit(word!("Clear layers"), |e| {
        for node in parts {
            e.change(node, |doc| {
                let is_named =
                    |doc: &ecad_sexpr::Doc, n| names.iter().any(|name| doc.text(n) == *name);
                if let Some(list) = doc.find(node, "layers") {
                    doc.remove_where(list, is_named);
                }
                doc.remove_where(node, |doc, n| {
                    let layer = doc.find(n, "layer").and_then(|l| doc.arg(l, 0));
                    layer.is_some_and(|l| is_named(doc, l))
                });
            })?;
        }
        e.delete(&all)
    })?;
    let count = |n: usize, one: Said, many: Said| match n {
        0 => None,
        1 => Some(say!("1 {one}")),
        n => Some(say!("{n} {many}")),
    };
    let lost = [
        count(tracks.len(), say!("piece of track"), say!("pieces of track")),
        count(vias.len(), say!("via"), say!("vias")),
        count(zones.len(), say!("filled area"), say!("filled areas")),
        count(others.len(), say!("drawing"), say!("drawings")),
    ];
    let lost: Vec<Said> = lost.into_iter().flatten().collect();
    Ok((!lost.is_empty()).then(|| Said::join(lost, ", ")))
}

/// The same board with these layers, also if it was on aluminium before.
pub(crate) fn stacked(board: &Board, choice: &Choice) -> Board {
    match ecad_metal::Metal::of(board) {
        Some(_) => {
            let mut new = with_layers(&ecad_metal::unmake(board).unwrap_or_else(|_| board.clone()), choice);
            new.beside.clone_from(&board.beside);
            // Without the rules for the metal.
            ecad_metal::try_on(&mut new);
            new
        }
        None => with_layers(board, choice),
    }
}

/// The same board on aluminium, with nothing on inner layers any more. `two` is the choice of two layers.
fn on_metal(board: &Board, two: &Choice, metal: &Metal, mask: Option<&str>) -> Result<Board, String> {
    let board = if board.layers.iter().filter(|l| l.layer.is_copper()).count() > 2 { with_layers(board, two) } else { board.clone() };
    let beside = board.beside.clone();
    let mut board = ecad_metal::make(&board, metal, mask)?;
    // The area over the back belongs to the same step.
    let mut new = board.clone();
    if new.edit("Keep off the metal", |e| ecad_metal::settle(e).map(drop)).is_ok() {
        board = Board::open_as(&new.path, new.doc.write(Default::default())).map_err(|e| e.to_string())?;
    }
    board.beside.clone_from(&beside);
    ecad_metal::try_on(&mut board);
    Ok(board)
}

fn is_bare(board: &Board) -> bool {
    let is_area =
        |z: &ecad_board::Zone| z.keepout.is_none() && z.layers.iter().any(Layer::is_copper);
    board.tracks.is_empty() && board.vias.is_empty() && !board.zones.iter().any(is_area)
}

/// Whether the number of layers of a board is open, as nothing was ever put on it.
pub(crate) fn is_open(board: &Board) -> bool {
    let has_edge = board.shapes.iter().any(|s| s.layers.contains(Layer::EDGE));
    board.footprints.is_empty() && is_bare(board) && !has_edge && chosen(board).is_none()
}

/// What there is to say about a number of layers, the most important first.
fn says(offer: &Offer, choice: &Choice) -> Vec<Said> {
    let n = choice.layers();
    if n == offer.best().layers() {
        return vec![say!("{n} layers are best: {}.", choice.why)];
    }
    let mut loses = choice.loses.iter();
    let Some(first) = loses.next() else {
        return vec![match choice.why.strip_prefix("costs more") {
            Some(why) => say!("{n} layers cost more{why}."),
            None => say!("{n} layers: {}.", choice.why),
        }];
    };
    let but = if n < offer.best().layers() { say!("cost less") } else { say!("cost more") };
    let mut rest = first.chars();
    let start = rest.next().map(|c| c.to_ascii_lowercase()).into_iter();
    let first = say!("{n} layers {but}, but {}{}.", start.collect::<String>(), rest.as_str());
    std::iter::once(first).chain(loses.map(|l| say!("{l}."))).collect()
}

impl Document {
    /// Takes the same board with other layers. The parts are still there, in the same order, so
    /// they stay selected.
    fn take_layers(&mut self, board: Board, label: impl Into<Said>) {
        let mut selection = std::mem::take(&mut self.selection);
        selection.retain(|t| matches!(t, Target::Part(_)));
        let old = Board::clone(&self.board);
        let rules = board.beside.rules.clone();
        self.take_board(board.in_place_of(old, label.into()));
        if rules.is_some() {
            Arc::make_mut(&mut self.board).beside.rules = rules;
        }
        self.selection = selection;
    }
}

impl App {
    /// How the board that is shown got what is on it, or will have it once what works now is done.
    pub(crate) fn made(&self) -> Option<Made> {
        let doc = self.doc.as_ref().filter(|d| !d.is_schematic())?;
        if self.looks_only() {
            return None;
        }
        if let Some(again) = self.making() {
            return Some(Made::Whole(again.clone()));
        }
        if doc.board.footprints.is_empty() {
            return None;
        }
        Some(if let Some(origin) = self.layouts.origin().or(self.placed()) {
            Made::Placed(origin.clone())
        } else if let Some(again) = self.whole.again(doc.versions.now()) {
            Made::Whole(again.clone())
        } else if is_bare(&doc.board) {
            Made::Bare
        } else {
            Made::Own
        })
    }

    fn offers_layers(&self) -> bool {
        self.layers.offer.is_some() && self.made().is_some()
    }

    /// What is known about a board, looked up once. Another state of it is another board.
    pub(crate) fn layers_of(&self, board: &Arc<Board>) -> Known {
        let mut all = self.layers.known.borrow_mut();
        if let Some((_, known)) = all.iter().find(|(b, _)| std::ptr::eq(b.as_ptr(), Arc::as_ptr(board))) {
            return known.clone();
        }
        let known = Known::of(board);
        all.retain(|(b, _)| b.strong_count() > 0);
        all.push((Arc::downgrade(board), known.clone()));
        known
    }

    /// The number of layers of the board, or of the one that is on its way.
    pub fn layers_now(&self) -> Option<usize> {
        let placing = self.layouts.origin().map(|o| self.layers_of(&o.base).layers);
        placing.or(self.layers_making()).or(self.doc.as_ref().map(|d| self.layers_of(&d.board).layers))
    }

    /// The number of layers that somebody took instead of the best one.
    pub(crate) fn own_layers(&self) -> Option<usize> {
        let now = self.layers_of(&self.doc.as_ref()?.board).layers;
        let best = self.layers.offer.as_ref()?.best().layers();
        (now != best).then_some(now)
    }

    /// The height of the numbers of layers above the cut through the board, if they are there.
    pub(crate) fn layers_height(&self) -> Option<f32> {
        let lines = if self.layers.lines == 0 { LINES } else { self.layers.lines };
        let metal = if self.metal_now().is_some() { 3.0 * (theme::BUTTON + 4.0) } else { 0.0 };
        self.offers_layers().then_some(HEAD + NUMBERS + 22.0 + theme::ROW + metal + lines as f32 * STEP)
    }

    /// The board that is not shown now, or is, just got its first parts: it gets its layers too.
    pub(crate) fn choose_layers_for_new(&mut self) {
        let board = self.halves().find(|d| !d.is_schematic()).map(|d| Arc::downgrade(&d.board));
        self.layers = Layers { new: board, ..Layers::default() };
    }

    /// Works out in the background which numbers of layers there are for the board.
    pub(crate) fn look_at_layers(&mut self) {
        if let Some(work) = &self.layers.work {
            match work.try_recv() {
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => self.layers.work = None,
                Ok(offer) => {
                    self.layers.work = None;
                    self.layers.offer = Some(Arc::new(offer));
                    self.layers.lines = 0;
                    self.give_new_layers();
                }
            }
        }
        if self.made().is_none() {
            return;
        }
        let Some(doc) = &self.doc else { return };
        // The parts of a board that is being made are not in the document yet.
        let board = self.board_so_far().map_or(&doc.board, |s| &s.board).clone();
        let about = Some(About::of(&board));
        if self.layers.about == about {
            return;
        }
        self.layers.about = about;
        let design = self.halves().find_map(|d| d.pages.as_ref()).map(|p| p.design.clone());
        let wake = self.wake.clone();
        let (send, work) = channel();
        // Its own thread: it takes a moment, and in the pool it would wait for a board that is being made.
        std::thread::spawn(move || {
            let drawn = design.map_or_else(Drawn::default, |d| Drawn::of(&d));
            let offer = offer(&board, &Roles::with_hints(&board, &drawn));
            drop(board);
            if send.send(offer).is_ok() {
                wake();
            }
        });
        self.layers.work = Some(work);
    }

    /// Gives the best number of layers to a new board, as a part of the change that brought its
    /// parts.
    fn give_new_layers(&mut self) {
        let Some(new) = self.layers.new.take() else { return };
        let Some(offer) = self.layers.offer.clone().filter(|o| o.best().layers() > 2) else {
            return;
        };
        let Some(doc) = self.doc.as_mut().filter(|d| new.ptr_eq(&Arc::downgrade(&d.board))) else {
            return;
        };
        let with_layers = with_layers(&doc.board, offer.best());
        let selection = std::mem::take(&mut doc.selection);
        if let Some(label) = doc.undo() {
            doc.take_layers(with_layers, label);
        }
        doc.selection = selection;
        let notice = self.notice.take();
        self.after_change();
        self.notice = notice;
    }

    /// Takes another number of copper layers. A board that we made is made again with it, also while
    /// it is still being made. On any other all stays that can.
    pub fn take_layers(&mut self, n: usize) {
        if self.refuses() {
            return;
        }
        let Some(choice) = self.layers.offer.as_ref().map(|o| o.with(n)) else { return };
        match self.made() {
            None => {}
            Some(Made::Whole(again)) => self.make_again(again, &choice),
            Some(Made::Placed(origin)) => {
                self.place_on(stacked(&origin.base, &choice), origin);
            }
            Some(Made::Bare | Made::Own) => self.lay_layers(&choice),
        }
    }

    /// Puts the board on a sheet of aluminium, or makes another one of it. What we made ourselves is made again.
    pub fn take_metal(&mut self, metal: Metal, mask: &str) {
        if self.refuses() {
            return;
        }
        let Some(doc) = self.doc.as_ref().filter(|d| !d.is_schematic()) else { return };
        let board = doc.board.clone();
        let two = match &self.layers.offer {
            Some(all) => all.with(2),
            None => offer(&board, &Roles::of(&board)).with(2),
        };
        // Another thickness or colour moves no part.
        let only_changes = Metal::of(&board).is_some();
        let put = |b: &Board| on_metal(b, &two, &metal, Some(mask));
        let done = match self.made() {
            None => return,
            Some(Made::Whole(again)) if !only_changes => put(&again.board).map(|b| self.make_from(again, b, 1)),
            Some(Made::Placed(origin)) if !only_changes => put(&origin.base).map(|b| self.place_on(b, origin)),
            Some(_) => {
                let mut own = Board::clone(&board);
                let lost = clear_layers(&mut own, 2).unwrap_or(None);
                put(&own).map(|b| self.lay_metal(b, lost, only_changes))
            }
        };
        if let Err(why) = done {
            self.tell(why, true);
        }
    }

    fn lay_metal(&mut self, board: Board, lost: Option<Said>, only_changes: bool) {
        self.cancel_move();
        self.drop_tool();
        let faults = ecad_metal::check(&board);
        let Some(doc) = &mut self.doc else { return };
        doc.take_layers(board, "Put it on aluminium".to_owned());
        self.after_change();
        let mut words = vec![if only_changes { say!("The aluminium has changed") } else { say!("On aluminium now, with one copper layer") }];
        if let Some(lost) = lost {
            words.push(say!("Gone with the inner layers: {lost}"));
        }
        if !faults.is_empty() {
            words.push(say!("What does not work on it is in the list of mistakes, {}. {}", self.keys_for(Command::Check), faults[0].text));
        }
        self.tell(Said::join(words, ". "), !faults.is_empty());
    }

    /// What the board is made of, if it is on aluminium, or the one that is on its way.
    pub fn metal_now(&self) -> Option<(Metal, String)> {
        let so_far = self.board_so_far().map(|s| &s.board);
        let base = self.layouts.origin().map(|o| &o.base);
        let board = base.or(so_far).or(self.doc.as_ref().map(|d| &d.board))?;
        self.layers_of(board).metal
    }

    /// Gives a board so many copper layers at once, for a tool that needs them.
    pub(crate) fn give_layers(&mut self, n: usize) {
        if self.refuses() {
            return;
        }
        let Some(board) = self.doc.as_ref().map(|d| d.board.clone()) else { return };
        let choice = match &self.layers.offer {
            Some(all) => all.with(n),
            None => offer(&board, &Roles::of(&board)).with(n),
        };
        self.lay_layers(&choice);
    }

    fn lay_layers(&mut self, choice: &Choice) {
        self.cancel_move();
        self.drop_tool();
        let Some(doc) = &mut self.doc else { return };
        let n = choice.layers();
        let (before, is_bare) = (count(&doc.board), is_bare(&doc.board));
        let mut board = Board::clone(&doc.board);
        let lost = match clear_layers(&mut board, n) {
            Ok(lost) => lost,
            Err(e) => return self.tell(say!("The board keeps its layers: {e}"), true),
        };
        doc.take_layers(stacked(&board, choice), say!("Take {n} copper layers"));
        self.after_change();
        let place = self.keys_for(Command::Arrange);
        let route = self.keys_for(Command::Route);
        let back = self.keys_for(Command::Undo);
        let words = match lost {
            Some(lost) => say!(
                "{n} copper layers now. Gone with the others: {lost}. {back} brings them back"
            ),
            None if is_bare => say!("{n} copper layers now. {place} places the parts anew"),
            None if n > before => say!(
                "{n} copper layers now. The new ones are empty, and {route} makes use of them"
            ),
            None => say!("{n} copper layers now"),
        };
        self.tell(words, false);
    }

    /// The numbers of layers to choose from, and what there is to say about one of them.
    pub(crate) fn layer_numbers(&mut self, area: Area) {
        let (Some(offer), Some(made), Some(now)) =
            (&self.layers.offer, self.made(), self.layers_now())
        else {
            return;
        };
        let offer = offer.clone();
        // What is best was worked out for a rigid board.
        let zones = self.doc.as_ref().map_or(&[][..], |d| &d.board.zones);
        let has_film = zones.iter().any(|z| z.keepout.is_some() && ecad_flex::is_area(&z.name));
        let best = if has_film { 0 } else { offer.best().layers() };
        let last = offer.choices.last().map_or(2, Choice::layers);
        let most = last.max(self.layers.most).max(now);
        self.ui.head(Area { h: theme::HEAD_ROW, ..area }, say!("Copper layers"), "");
        let mut rest = area.inset(theme::PADDING, 0.0);
        rest.cut_top(HEAD);
        let again = match made {
            Made::Whole(_) => say!("Makes the board again."),
            Made::Placed(ref o) if o.routed => say!("Places and routes again."),
            Made::Placed(_) => say!("Places the parts again."),
            Made::Bare | Made::Own => Said::default(),
        };
        let words = |n: usize| {
            if n == 1 {
                return vec![METAL.into()];
            }
            if n > MOST {
                return vec![SAYS[n - MOST - 1].into()];
            }
            let again = (n != now && !again.is_empty()).then(|| again.to_owned());
            let says = match has_film {
                true if n < 3 => vec![say!("Too few for a flexible part in a rigid board.")],
                true => vec![say!("{n} layers. The flexible part has those of them that you choose on its page.")],
                false => says(&offer, &offer.with(n)),
            };
            again.into_iter().chain(says).collect::<Vec<_>>()
        };
        if self.layers.lines == 0 {
            let all = (2..=most).step_by(2);
            let lines = std::iter::once(1).chain(all).map(|n| lines(&mut self.ui, rest.w, &words(n)).len()).max();
            self.layers.lines = lines.unwrap_or(1);
        }
        let mut row = rest.cut_top(NUMBERS);
        let mut hovered = None;
        let mut taken = None;
        // One control with a field for each, as only one of them can be true.
        let label = |n: usize| if n == best { say!("{n}  best") } else { n.to_string().into() };
        let style = text(theme::BODY, theme::TEXT).semibold();
        let all = (2..=most).step_by(2).map(|n| (n, self.ui.width(&label(n), style) + 20.0));
        let mut shown: Vec<(usize, f32)> = all.collect();
        while shown.iter().map(|s| s.1).sum::<f32>() > row.w - 26.0 {
            // What the board has and what is best stay, and the rest goes from the far end.
            let others = shown.iter().map(|s| s.0).filter(|&n| n != now && n != best);
            // Who asked for more wants to see the largest.
            let wants_more = self.layers.most > last;
            let far = |n: &usize| if wants_more { most - n } else { n.abs_diff(now) };
            let Some(far) = others.max_by_key(far) else { break };
            shown.retain(|s| s.0 != far);
        }
        let mut fields = Vec::new();
        for (n, w) in shown {
            fields.push((n, label(n), row.cut_left(w)));
        }
        let end = fields.last().map_or(0.0, |f| f.2.right());
        if let Some((_, _, first)) = fields.first().cloned() {
            let whole = Area { w: end - first.x, ..first };
            self.ui.frame(whole, theme::SMALL_RADIUS, theme::FIELD, theme::CONTROL);
        }
        for (i, (n, label, place)) in fields.into_iter().enumerate() {
            let r = self.ui.sense(id(&*format!("layers {n}")), place);
            let is_now = n == now;
            let lit = self.ui.glide(id(("layers lit", n)), r.hovered as u8 as f32);
            let style = text(theme::BODY, theme::QUIET.mix(theme::TEXT, lit)).medium();
            let mut style = style;
            if is_now {
                self.ui.fill(place, theme::SMALL_RADIUS, theme::TEXT);
                style = text(theme::BODY, theme::INK).semibold();
            } else {
                self.ui.fill(place.inset(1.0, 1.0), 2.0, theme::PRESSED.fade(lit));
                if i > 0 {
                    self.ui.fill(Area { w: 1.0, ..place }.inset(0.0, 1.0), 0.0, theme::PANEL_EDGE);
                }
            }
            self.ui.text(place, Side::Center, &label, style);
            if r.clicked && !is_now {
                taken = Some(n);
            }
            if r.hovered {
                hovered = Some(n);
            }
        }
        row.cut_left(4.0);
        if most < MOST
            && row.w > 30.0
            && self.ui.button("more layers", row.cut_left(28.0), "+", false)
        {
            (self.layers.most, self.layers.lines) = (most + 2, 0);
        }
        rest.cut_top(2.0);
        let is_metal = self.metal_now();
        let row = rest.cut_top(theme::ROW);
        let mut metal = None;
        if self.ui.hovers(row) {
            hovered = Some(1);
        }
        if self.ui.check("on aluminium", row, "One layer on aluminium", is_metal.is_some()) {
            match is_metal {
                Some(_) => taken = Some(if best > 0 { best } else { 2 }),
                None => metal = Some((Metal::default(), "White".to_owned())),
            }
        }
        if let Some((now, mask)) = &is_metal {
            let say = |v: f64, unit: &str| (format!("{v}{unit}"), v);
            let near = |all: &[f64], v: f64| all.iter().copied().find(|t| (t - v).abs() < 1e-6).unwrap_or(v);
            let mut line = || Area { h: theme::BUTTON, ..rest.cut_top(theme::BUTTON + 4.0) };
            let own = [line(), line(), line()];
            // The words below tell about the line one points at.
            hovered = (0..3).find(|i| self.ui.hovers(own[*i])).map(|i| MOST + 1 + i).or(hovered);
            let thick = THICKNESSES.map(|v| say(v, if v == THICKNESSES[3] { " mm" } else { "" }));
            if let Some(thickness) = self.ui.one_of("metal thick", own[0], &thick, near(&THICKNESSES, now.thickness)) {
                metal = Some((Metal { thickness, ..*now }, mask.clone()));
            }
            let conducts = CONDUCTS.map(|v| say(v, if v == CONDUCTS[3] { " W/mK" } else { "" }));
            if let Some(conducts) = self.ui.one_of("metal conducts", own[1], &conducts, near(&CONDUCTS, now.conducts)) {
                metal = Some((Metal { conducts, ..*now }, mask.clone()));
            }
            let colors = ["White", "Black"].map(|c| (c.to_owned(), c));
            let color = colors.iter().find(|c| c.1 == mask).map_or("", |c| c.1);
            if let Some(mask) = self.ui.one_of("metal colour", own[2], &colors, color) {
                metal = Some((*now, mask.to_owned()));
            }
        }
        rest.cut_top(4.0);
        for line in lines(&mut self.ui, rest.w, &words(hovered.unwrap_or(now))) {
            self.ui.text(rest.cut_top(STEP), Side::Left, &line, SMALL);
        }
        if let Some((metal, mask)) = metal {
            self.take_metal(metal, &mask);
        } else if let Some(n) = taken {
            self.take_layers(n);
        }
    }

    /// What is offered: the numbers of layers, and the best of them.
    pub fn layers_offered(&self) -> Option<(Vec<usize>, usize)> {
        let offer = self.layers.offer.as_ref().filter(|_| self.offers_layers())?;
        Some((offer.choices.iter().map(Choice::layers).collect(), offer.best().layers()))
    }

    /// Whether that is still being worked out.
    pub fn is_choosing_layers(&self) -> bool {
        self.layers.work.is_some()
    }
}

/// As many whole sentences as there is room for.
fn lines(ui: &mut Ui, w: f32, words: &[Said]) -> Vec<Said> {
    let mut lines = Vec::new();
    for n in 1..=words.len() {
        let longer = ui.wrapped(&Said::join(words[..n].iter().cloned(), " "), w, LINES + 1, SMALL);
        if n > 1 && longer.len() > SHORT {
            break;
        }
        lines = longer;
    }
    lines.truncate(LINES);
    lines
}
