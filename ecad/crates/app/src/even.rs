//! Lines up what is selected and spreads it evenly. Tracks and wires go along.

use crate::app::{App, Command};
use crate::document::{Document, Target};
use crate::icons::Icon;
use crate::joins::Rewired;
use crate::pages::{Owner, PAGE_GRID, Pages, What};
use crate::trial::Attempt;
use ecad_arrange::Wish;
use ecad_board::Board;
use ecad_even::{Done, FINE, Move, Thing, Way, bumps, make_way, move_all, offsets, order, place_of, within};
use ecad_geom::{Nm, Pt, Rect};
use ecad_scene::Source;
use ecad_schematic::{Edit, EditError};
use ecad_sexpr::NodeId;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::Duration;

/// How long the router may look for each part.
const PATIENCE: Duration = Duration::from_millis(1500);
/// How far apart symbols stay at least.
const APART: Nm = 2_540_000;

/// The buttons under a selection of several things.
pub(crate) const TOOLS: [(Icon, Command); 9] = [
    (Icon::LineLeft, Command::LineLeft),
    (Icon::LineMiddle, Command::LineMiddle),
    (Icon::LineRight, Command::LineRight),
    (Icon::LineTop, Command::LineTop),
    (Icon::LineCentre, Command::LineCentre),
    (Icon::LineBottom, Command::LineBottom),
    (Icon::SpreadAcross, Command::SpreadAcross),
    (Icon::SpreadDown, Command::SpreadDown),
    (Icon::ToGrid, Command::ToGrid),
];

/// The router works on it.
pub(crate) struct Lining {
    from: Receiver<Result<Done, EditError>>,
    label: &'static str,
    /// If anything else was changed meanwhile, it counts no more.
    version: usize,
    nodes: Vec<NodeId>,
    held: Vec<(NodeId, Wish)>,
    /// These make way, all at once with the change before or as one of their own.
    pushed: Option<PushedAside>,
}

struct PushedAside {
    joins: bool,
    stuck: Vec<String>,
}

/// Symbols and labels that go different ways, with their wires.
struct Several {
    moves: Vec<Move>,
    follow: bool,
}

impl Attempt for Several {
    fn apply(&self, e: &mut Edit) -> Result<Vec<NodeId>, EditError> {
        for m in &self.moves {
            if self.follow { e.drag(&[m.node], m.by)? } else { e.translate(&[m.node], m.by)? }
        }
        e.tidy()?;
        Ok(Vec::new())
    }

    fn is_wired(&self) -> bool {
        true
    }

    fn judge(&self, mut r: Rewired) -> Rewired {
        if !self.follow {
            r.cut.clear();
        }
        r
    }
}

impl Document {
    /// What of the selection can be lined up, and where it is.
    pub(crate) fn in_line(&self) -> Vec<(NodeId, Thing)> {
        let found = self.editable(&self.selection, true).targets;
        match &self.pages {
            Some(pages) => {
                let points = pages.page().connection_points();
                let thing = |t: &Target| self.on_page(pages, *t, points.get(&self.node(*t)).map_or(&[], |p| p));
                found.iter().filter_map(|t| Some((self.node(*t), thing(t)?))).collect()
            }
            None => found.iter().filter_map(|t| Some((self.node(*t), self.on_board(*t)?))).collect(),
        }
    }

    fn on_board(&self, t: Target) -> Option<Thing> {
        match t {
            Target::Part(p) => Some(place_of(&self.board.footprints[p as usize])),
            Target::Item(i) => {
                let has_place =
                    matches!(self.item(i).source, Source::Via(_) | Source::Text(_) | Source::TextBox(_) | Source::Barcode(_));
                let face = self.bounds_of(&[t]);
                let anchor = match self.item(i).source {
                    Source::Via(v) => self.board.vias[v as usize].position,
                    _ => crate::change::middle(face),
                };
                has_place.then_some(Thing { face, room: face, sides: [true; 2], is_fixed: self.is_locked(t), anchor })
            }
            Target::Net(_) => None,
        }
    }

    fn on_page(&self, pages: &Pages, t: Target, points: &[Pt]) -> Option<Thing> {
        let body = match t {
            Target::Part(p) => {
                let (body, owner) = (self.body(p), pages.owner(p));
                if matches!(owner, Owner::Directive(_)) {
                    return None;
                }
                body
            }
            Target::Item(i) => {
                let Source::Node(n) = self.item(i).source else { return None };
                let is_note = matches!(pages.what(n), Some(What::Drawing(_))) && pages.is_text(self.item(i).source);
                is_note.then(|| self.bounds_of(&[t]))?
            }
            Target::Net(_) => return None,
        };
        // By the pins, which are on the grid. So wires between them get straight.
        let is_sheet = matches!(t, Target::Part(p) if matches!(pages.owner(p), Owner::Sheet(_)));
        let face = if points.is_empty() || is_sheet { body } else { Rect::of(points.iter().copied()) };
        let room = body.union(face).grown(APART / 2);
        let anchor = points.first().copied().unwrap_or(body.min);
        Some(Thing { face, room, sides: [true, false], is_fixed: false, anchor })
    }

    /// Whether there is something to line up.
    pub(crate) fn can_line_up(&self) -> bool {
        let is_one = |t: &&Target| match (**t, &self.pages) {
            (Target::Part(_), _) => true,
            (Target::Item(i), None) => matches!(self.item(i).source, Source::Via(_) | Source::Text(_)),
            _ => false,
        };
        self.selection.iter().filter(is_one).nth(1).is_some()
    }
}

impl App {
    pub(crate) fn line_up(&mut self, way: Way) {
        if self.refuses() || self.lining.is_some() {
            return;
        }
        self.settle();
        let way = self.seen_way(way);
        let Some(doc) = &self.doc else { return };
        let (nodes, things): (Vec<NodeId>, Vec<Thing>) = doc.in_line().into_iter().unzip();
        if things.len() < way.least() {
            let least = match way.least() {
                1 => "one part or text",
                2 => "two parts or texts",
                _ => "three parts or texts",
            };
            return self.tell(format!("Select at least {least} for this"), false);
        }
        let grid = match way {
            _ if doc.is_schematic() => PAGE_GRID as Nm,
            Way::Grid => self.snap_step().round() as Nm,
            _ => FINE,
        };
        let by = match offsets(&things, way, grid) {
            Ok(by) => by,
            Err(why) => {
                let why = why.to_string();
                let words = why[..1].to_uppercase() + &why[1..];
                return self.tell(format!("{words}. Unlock them, or select others"), true);
            }
        };
        let moves: Vec<Move> = order(&things, &by).into_iter().map(|i| Move::to(nodes[i], by[i])).collect();
        if moves.is_empty() {
            let words = match way {
                Way::Grid => format!("All of it is on the grid of {} already", self.unit.length(f64::from(grid))),
                _ if way.is_spread() => "The gaps are the same already".to_owned(),
                _ => "They are in line already".to_owned(),
            };
            return self.tell(words, false);
        }
        let label = way.label();
        if doc.is_schematic() {
            let what = Several { moves, follow: self.take_tracks };
            return self.commit(label, &what, |_| None);
        }
        self.send_moves(moves, label);
    }

    /// Lets the router move them, with their tracks if that is wanted.
    pub(crate) fn send_moves(&mut self, moves: Vec<Move>, label: &'static str) {
        let Some(doc) = &self.doc else { return };
        let (board, version) = (doc.board.clone(), doc.versions.now());
        let moved: Vec<NodeId> = moves.iter().map(|m| m.node).collect();
        let held = self.held(&moved);
        let settings = self.take_tracks.then(|| self.habits.ways.settings());
        let (send, from) = channel();
        let wake = self.wake.clone();
        std::thread::spawn(move || {
            let done = move_all(&board, &moves, label, settings.as_ref(), PATIENCE, false);
            drop(board);
            if send.send(done).is_ok() {
                wake();
            }
        });
        self.lining = Some(Lining { from, label, version, nodes: moved, held, pushed: None });
    }

    /// What lies on the selected parts goes aside.
    pub(crate) fn push_selected(&mut self) {
        if self.refuses() || self.lining.is_some() {
            return;
        }
        self.settle();
        self.push(None);
    }

    /// The same after parts were put down, if that is wanted. What lay on each other before may do so.
    pub(crate) fn push_after(&mut self, before: Option<Arc<Board>>) {
        if self.prefs.catch.pushes && !self.on_schematic() && self.lining.is_none() && before.is_some() {
            self.push(before);
        }
    }

    fn push(&mut self, before: Option<Arc<Board>>) {
        let Some(doc) = self.doc.as_ref().filter(|d| !d.is_schematic()) else { return };
        let parts = doc.selection.iter().filter(|t| matches!(t, Target::Part(_)));
        let chosen: Vec<NodeId> = parts.map(|t| doc.node(*t)).collect();
        let joins = before.is_some();
        if chosen.is_empty() {
            if !joins {
                self.tell("Select the parts that stay. All that lies on them makes way".to_owned(), false);
            }
            return;
        }
        let pushed = make_way(before.as_deref(), &doc.board, &chosen, within(&doc.board));
        if pushed.moves.is_empty() {
            match pushed.stuck.as_slice() {
                [] if joins => {}
                [] => self.tell("Nothing lies on it".to_owned(), false),
                stuck => self.tell(stuck_words(stuck), true),
            }
            return;
        }
        let label = "Push aside";
        let (board, version) = (doc.board.clone(), doc.versions.now());
        let moved: Vec<NodeId> = pushed.moves.iter().map(|m| m.node).collect();
        let held = self.held(&moved);
        let settings = self.take_tracks.then(|| self.habits.ways.settings());
        let (send, from) = channel();
        let wake = self.wake.clone();
        let moves = pushed.moves;
        std::thread::spawn(move || {
            let done = move_all(&board, &moves, label, settings.as_ref(), PATIENCE, joins);
            drop(board);
            if send.send(done).is_ok() {
                wake();
            }
        });
        let pushed = Some(PushedAside { joins, stuck: pushed.stuck });
        self.lining = Some(Lining { from, label, version, nodes: moved, held, pushed });
    }

    /// As one sees it. From the back left is right, and in a turned view up is not up.
    fn seen_way(&self, way: Way) -> Way {
        let to = |x: f64, y: f64| match self.camera.way_on_board([x, y]).map(|v| v.round() as i32) {
            [-1, _] => Way::Left,
            [1, _] => Way::Right,
            [_, -1] => Way::Top,
            _ => Way::Bottom,
        };
        let is_aside = self.camera.turns() % 2 == 1;
        match way {
            Way::Left => to(-1.0, 0.0),
            Way::Right => to(1.0, 0.0),
            Way::Top => to(0.0, -1.0),
            Way::Bottom => to(0.0, 1.0),
            Way::Middle if is_aside => Way::Centre,
            Way::Centre if is_aside => Way::Middle,
            Way::Across if is_aside => Way::Down,
            Way::Down if is_aside => Way::Across,
            way => way,
        }
    }

    /// Takes over what the router made of it.
    pub(crate) fn finish_line(&mut self) {
        let done = match self.lining.as_ref().map(|l| l.from.try_recv()) {
            None | Some(Err(TryRecvError::Empty)) => return,
            Some(done) => done,
        };
        let Some(lining) = self.lining.take() else { return };
        let is_same = |d: &&mut Document| !d.is_schematic() && d.versions.now() == lining.version;
        let Some(doc) = self.doc.as_mut().filter(is_same) else { return };
        let done = match done {
            Ok(Ok(done)) => done,
            Ok(Err(e)) => return self.tell(format!("{} did not work: {e}", lining.label), true),
            Err(_) => return self.tell("The router stopped, so nothing was moved".to_owned(), true),
        };
        let old: Arc<Board> = doc.board.clone();
        let before = doc.board_to_join();
        let bumps = bumps(&old, &done.board, &lining.nodes);
        match &lining.pushed {
            Some(p) if p.joins => doc.take_pushed(done.board, lining.label),
            _ => doc.take_moved(done.board, lining.label),
        }
        doc.join_again_later(before);
        self.after_change();
        self.keep_up(lining.label, lining.held);
        if let Some(p) = &lining.pushed {
            let count = match lining.nodes.len() {
                1 => "1 part made way".to_owned(),
                n => format!("{n} parts made way"),
            };
            let trouble = if p.stuck.is_empty() { self.open_words(&done.open) } else { Some(stuck_words(&p.stuck)) };
            let words = trouble.as_ref().map_or(count.clone(), |t| format!("{count}. {t}"));
            return self.tell(format!("{words}. Ctrl Z takes it back"), trouble.is_some());
        }
        let words = match (bumps.as_slice(), self.open_words(&done.open)) {
            ([], None) => return,
            ([], Some(words)) => words,
            ([(a, b)], _) => format!("{a} lies on {b} now"),
            ([(a, b), more @ ..], _) => format!("{a} lies on {b} now, and {} more on others", more.len()),
        };
        self.tell(format!("{words}. Ctrl Z takes it back"), true);
    }

    /// Whether parts are on their way to one line.
    pub fn is_lining_up(&self) -> bool {
        self.lining.is_some()
    }
}

fn stuck_words(stuck: &[String]) -> String {
    match stuck {
        [one] => format!("{one} is locked or has no free place near it"),
        all => format!("{} are locked or have no free place near them", all.join(", ")),
    }
}
