//! Equal parts in rings, a grid, a row or along the edge. The picture on the board follows the hand and the numbers
//! at the side; nothing changes before one takes it, and then it is one step. The places are worked out by
//! [`ecad_arrange::spread_anew`], as for `ecad pattern`.

use crate::app::{App, Command, Wake};
use crate::beside::{self, News};
use crate::camera::Point;
use crate::document::{Document, Target};
use crate::drawing::Drawing;
use crate::facts::Unit;
use crate::input::Key;
use crate::line::Line;
use crate::routing::Ghost;
use crate::theme;
use crate::ui::{Area, Side, Ui, id, text};
use ecad_arrange::{Proposal, Spread, Spreading, as_it_is, make_way, spread_anew};
use ecad_board::Board;
use ecad_draft::board_edge;
use ecad_geom::{MM, Vec2};
use ecad_pattern::{Beam, Kind, Pattern};
use ecad_roles::Roles;
use ecad_scene::Scene;
use ecad_sexpr::NodeId;
use std::collections::HashSet;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

const LABEL: &str = "Pattern";
/// How long a frame waits, so that the picture keeps up with the hand.
const WAIT: Duration = Duration::from_millis(8);
/// Less than that, one can still say what one is moving, in points on the screen.
const NEAR: f64 = 18.0;
/// A wall as far as a cover over the lamp usually is, in millimetres.
const WALL: f64 = 20.0;

/// The numbers at the side.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Field {
    Rings,
    /// How many are in this one, the outer one first.
    Ring(usize),
    Across,
    First,
    Columns,
    Rows,
    Apart,
    Inset,
    Wall,
}

#[derive(Clone)]
enum Asked {
    Show(Pattern),
    /// It is to be put on the board, and whatever is in its way needs another place.
    Put(Box<Spreading>),
}

enum Told {
    Shown(Result<Box<Found>, String>),
    Way(Box<Spreading>, Option<Box<Proposal>>),
}

/// What came out for one wish.
struct Found {
    spreading: Spreading,
    head: Scene,
    /// Tracks and copper that go.
    old: Vec<NodeId>,
    is_change: bool,
}

/// Where the hand took hold of the pattern.
struct Hold {
    from: Vec2,
    /// The part under it, and the ring it is in.
    at: Vec2,
    ring: usize,
    before: Shape,
}

/// The sizes of a pattern as it is shown, in millimetres.
#[derive(Clone, Copy, Debug)]
struct Shape {
    middle: Vec2,
    across: f64,
    /// Degrees counterclockwise from the right.
    first: f64,
    apart: f64,
}

/// The tool in use.
pub(crate) struct Patterning {
    /// Empty until somebody says which ones.
    parts: HashSet<NodeId>,
    wish: Pattern,
    lane: Option<beside::Lane<Asked, Told, ()>>,
    found: Option<Box<Found>>,
    /// Items of the board that are not shown meanwhile: the parts themselves, and what hangs on them.
    hidden: Vec<u32>,
    problem: Option<String>,
    hold: Option<Hold>,
    is_light: bool,
    wall: f64,
    typing: Option<(Field, Line)>,
}

fn work(board: &Board, parts: &HashSet<NodeId>, asked: &Receiver<Asked>, tell: &mut dyn FnMut(Told, usize) -> bool) {
    let mut count = 0;
    while let Ok(first) = asked.recv() {
        let all = std::iter::once(first).chain(asked.try_iter());
        let Some(ask) = all.inspect(|_| count += 1).last() else { return };
        let told = match ask {
            Asked::Show(pattern) => Told::Shown(show(board, parts, &pattern).map(Box::new)),
            Asked::Put(found) => {
                let found = Spreading::clone(&found).with_drivers(board).map_or(found, Box::new);
                let mut new = board.clone();
                let is_put = found.in_way.is_empty() || new.edit(LABEL, |e| found.apply(e)).is_ok();
                let way = if found.in_way.is_empty() || !is_put { None } else { make_way(&new, &found.in_way) };
                Told::Way(found, way.map(Box::new))
            }
        };
        if !tell(told, count) {
            return;
        }
    }
}

fn show(board: &Board, parts: &HashSet<NodeId>, pattern: &Pattern) -> Result<Found, String> {
    let spreading = spread_anew(board, Some(parts), Some(pattern))?;
    let (old, is_change) = (spreading.old_tracks(board), spreading.is_change(board));
    let mut new = board.clone();
    new.edit(LABEL, |e| spreading.apply(e)).map_err(|e| e.to_string())?;
    // Only what moves is drawn.
    new.footprints.retain(|f| parts.contains(&f.node));
    (new.tracks, new.vias, new.zones) = (Vec::new(), Vec::new(), Vec::new());
    (new.shapes, new.texts, new.dimensions) = (Vec::new(), Vec::new(), Vec::new());
    Ok(Found { spreading, head: ecad_scene::build(&new), old, is_change })
}

impl Patterning {
    fn new() -> Patterning {
        Patterning {
            parts: HashSet::new(),
            wish: Pattern::default(),
            lane: None,
            found: None,
            hidden: Vec::new(),
            problem: None,
            hold: None,
            is_light: false,
            wall: WALL,
            typing: None,
        }
    }

    fn take_up(&mut self, board: &Arc<Board>, parts: HashSet<NodeId>, wish: Pattern, wake: Wake) {
        let (own, all) = (board.clone(), parts.clone());
        self.lane = Some(beside::Lane::new(wake, move |asked, tell| {
            work(&own, &all, asked, tell);
            None
        }));
        let roles = Roles::of(board);
        let light = board.footprints.iter().position(|f| parts.contains(&f.node));
        self.is_light = light.is_some_and(|i| roles.parts[i].kind == ecad_roles::Kind::Led);
        self.parts = parts;
        self.wish_for(wish);
    }

    fn wish_for(&mut self, wish: Pattern) {
        self.wish = wish;
        if let Some(lane) = &mut self.lane {
            lane.ask(Asked::Show(self.wish.clone()));
        }
    }

    pub fn is_due(&self) -> bool {
        self.lane.as_ref().is_some_and(|l| !l.waiting().is_empty())
    }

    pub fn ghost(&self) -> Ghost<'_> {
        let head = self.found.as_ref().map(|f| &f.head);
        Ghost { head, pushed: None, hidden: if head.is_some() { &self.hidden } else { &[] }, is_ok: true, is_on: head.is_some() }
    }

    fn spread(&self) -> Option<&Spread> {
        self.found.as_ref()?.spreading.spreads.first()
    }

    /// How many are in each ring now.
    fn rings(&self) -> Option<&[usize]> {
        match &self.spread()?.pattern.kind {
            Kind::Rings(counts) => Some(counts),
            _ => None,
        }
    }

    fn shape(&self) -> Option<Shape> {
        let s = self.spread()?;
        let outer = self.rings().map_or(s.spots.len(), |r| r[0]).min(s.spots.len());
        let all = &s.spots[..outer];
        let sum = all.iter().fold(Vec2::new(0.0, 0.0), |sum, s| sum + s.at);
        let middle = sum.scaled(1.0 / outer.max(1) as f64);
        let first = all.first()?.at - middle;
        Some(Shape { middle, across: 2.0 * first.length(), first: angle(first), apart: s.even.next[0] })
    }

    /// The number in a field, as it is now.
    fn number(&self, field: Field) -> Option<f64> {
        let shape = self.shape()?;
        let grid = |k: usize| match &self.spread()?.pattern.kind {
            Kind::Grid { size: Some(size), .. } => Some(size[k] as f64),
            _ => None,
        };
        match field {
            Field::Rings => self.rings().map(|r| r.len() as f64),
            Field::Ring(i) => self.rings()?.get(i).map(|n| *n as f64),
            Field::Across => Some(shape.across),
            Field::First => Some(self.wish.starts.unwrap_or(shape.first)),
            Field::Columns => grid(0),
            Field::Rows => grid(1),
            Field::Apart => Some(self.wish.pitch.unwrap_or(shape.apart)),
            Field::Inset => match (&self.wish.kind, &self.spread()?.pattern.kind) {
                (Kind::Edge(Some(v)), _) | (_, Kind::Edge(Some(v))) => Some(*v),
                _ => None,
            },
            Field::Wall => Some(self.wall),
        }
    }

    /// Whether a person said it.
    fn is_said(&self, field: Field) -> bool {
        match field {
            Field::Rings => matches!(&self.wish.kind, Kind::Rings(n) if !n.is_empty()),
            Field::Across => self.wish.across.is_some(),
            Field::First => self.wish.starts.is_some(),
            Field::Columns => matches!(self.wish.kind, Kind::Grid { size: Some(_), .. }),
            Field::Apart => self.wish.pitch.is_some(),
            Field::Inset => matches!(self.wish.kind, Kind::Edge(Some(_))),
            Field::Ring(_) | Field::Rows | Field::Wall => false,
        }
    }

    /// The wish with another number, or with none for what the program is to choose.
    fn with(&self, field: Field, to: Option<f64>) -> Option<Pattern> {
        let mut new = self.wish.clone();
        let n = self.parts.len();
        let count = to.map(|v| v.round().clamp(1.0, n as f64) as usize);
        let size = |v: f64| (0.1..=2000.0).contains(&v).then_some(v);
        match field {
            Field::Rings => new.kind = count.map_or(Kind::Rings(Vec::new()), |k| Pattern::in_rings(n, k)),
            Field::Ring(i) => {
                let (mut counts, to) = (self.rings()?.to_vec(), count?);
                // The next one inside gives or takes them, and for the last one the outer one.
                let other = if i + 1 < counts.len() { i + 1 } else { 0 };
                if other == i {
                    return None;
                }
                let both = counts[i] + counts[other];
                counts[i] = to.min(both - 1);
                counts[other] = both - counts[i];
                new.kind = Kind::Rings(counts);
            }
            // One of the two follows from the other.
            Field::Across => (new.across, new.pitch) = (to.map(size).unwrap_or(None), None),
            Field::Apart => (new.pitch, new.across) = (to.map(size).unwrap_or(None), None),
            Field::First => new.starts = to.map(|v| v.rem_euclid(360.0)),
            Field::Columns | Field::Rows => {
                let Kind::Grid { size, .. } = &mut new.kind else { return None };
                *size = count.map(|k| if field == Field::Columns { [k, n.div_ceil(k)] } else { [n.div_ceil(k), k] });
            }
            Field::Inset => new.kind = Kind::Edge(to.map(size).unwrap_or(None)),
            Field::Wall => return None,
        }
        Some(new)
    }

    /// A step up or down, to an even number.
    fn stepped(&self, field: Field, up: bool) -> Option<f64> {
        let now = self.number(field)?;
        let by = match field {
            Field::First => 15.0,
            Field::Apart | Field::Inset => 0.5,
            Field::Wall => 5.0,
            Field::Rings | Field::Ring(_) | Field::Across | Field::Columns | Field::Rows => 1.0,
        };
        let steps = now / by;
        let to = if up { (steps + 0.01).floor() + 1.0 } else { (steps - 0.01).ceil() - 1.0 };
        let is_good = field == Field::First || to * by > 0.0;
        is_good.then_some(to * by)
    }

    /// The pattern when the hand has pulled what it holds to this place.
    fn pulled(&self, h: &Hold, to: Vec2, steps: bool) -> Option<Pattern> {
        let snap = |v: f64, by: f64| if steps { (v / by).round() * by } else { (v * 100.0).round() / 100.0 };
        let mut new = self.wish.clone();
        let (was, is) = (h.from - h.before.middle, to - h.before.middle);
        // What it holds stays under the hand.
        let by = is.length() / was.length().max(0.1);
        match &self.spread()?.pattern.kind {
            Kind::Rings(counts) => {
                let turn = angle(is) - angle(was);
                new.kind = Kind::Rings(counts.clone());
                (new.across, new.pitch) = (Some(snap(h.before.across * by, 1.0).max(1.0)), None);
                let per = 360.0 / counts.get(h.ring).copied().unwrap_or(1).max(1) as f64;
                // A small turn is a slip of the hand.
                let turn = (turn + 180.0).rem_euclid(360.0) - 180.0;
                if turn.abs() > per * 0.2 || self.wish.starts.is_some() {
                    new.starts = Some(snap(h.before.first + turn, 5.0).rem_euclid(360.0));
                }
            }
            Kind::Grid { .. } | Kind::Row => {
                (new.pitch, new.across) = (Some(snap(h.before.apart * by, 0.5).max(0.5)), None);
            }
            Kind::Edge(Some(_)) => {
                // Towards the middle is further from the edge.
                let inwards = was.length() - is.length();
                new.kind = Kind::Edge(Some(snap(h.at.length() + inwards, 0.5).max(0.5)));
            }
            _ => return None,
        }
        Some(new)
    }
}

/// Counterclockwise from the right, in degrees.
fn angle(v: Vec2) -> f64 {
    (-v.y).atan2(v.x).to_degrees()
}

fn mm(v: Vec2) -> Vec2 {
    v.scaled(1.0 / f64::from(MM))
}

/// Without digits that say nothing.
fn short(v: f64) -> String {
    let text = format!("{v:.2}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// The parts that are meant by what is selected: these if there are several, or all that are like the only one.
fn meant(board: &Board, chosen: &[NodeId]) -> HashSet<NodeId> {
    let part = |n: &NodeId| board.footprints.iter().find(|f| f.node == *n);
    let Some(first) = chosen.first().and_then(part) else { return HashSet::new() };
    if chosen.len() > 1 {
        return chosen.iter().copied().collect();
    }
    if let Some(s) = as_it_is(board).into_iter().find(|s| s.parts.contains(&first.node)) {
        return s.parts.into_iter().collect();
    }
    let is_alike = |f: &&ecad_board::Footprint| f.lib_id == first.lib_id && f.side == first.side && f.value() == first.value();
    board.footprints.iter().filter(is_alike).map(|f| f.node).collect()
}

impl App {
    pub(crate) fn patterning(&self) -> Option<&Patterning> {
        self.drawing.as_ref()?.pattern.as_ref()
    }

    fn patterning_mut(&mut self) -> Option<&mut Patterning> {
        self.drawing.as_mut()?.pattern.as_mut()
    }

    /// Shows where parts that have just come from the schematic belong, if they are like those of a pattern that is there:
    /// all of them move closer together then. The new ones are selected. Says how many there are and will be.
    pub fn join_pattern(&mut self) -> Option<(usize, usize)> {
        let doc = self.doc.as_ref().filter(|d| !d.is_schematic() && !board_edge(&d.board).is_empty())?;
        let board = doc.board.clone();
        let part = |t: &Target| match *t {
            Target::Part(i) => board.footprints.get(i as usize).map(|f| f.node),
            _ => None,
        };
        let new = doc.selection.iter().filter_map(part).collect();
        let (all, count) = ecad_arrange::joins(&board, &new)?;
        let total = all.len();
        let places = (0..).zip(&board.footprints).filter(|(_, f)| all.contains(&f.node));
        self.select(places.map(|(i, _)| Target::Part(i)).collect());
        self.take_pattern();
        self.patterning().map(|_| (count, total))
    }

    /// Takes up the tool for the selected parts or for the lights of a lamp, or puts it away.
    pub(crate) fn take_pattern(&mut self) {
        if self.patterning().is_some() {
            self.drop_tool();
            return;
        }
        if self.refuses() {
            return;
        }
        let Some(doc) = self.doc.as_ref().filter(|d| !d.is_schematic()) else { return };
        if board_edge(&doc.board).is_empty() {
            return self.tell("Draw the board's outline first, with O, as the pattern goes by it".to_owned(), false);
        }
        let node = |t: &Target| match *t {
            Target::Part(i) => Some(i),
            Target::Item(i) => doc.part_of(i),
            Target::Net(_) => None,
        }
        .and_then(|i| doc.board.footprints.get(i as usize)).map(|f| f.node);
        let chosen: Vec<NodeId> = doc.selection.iter().filter_map(node).collect();
        let board = doc.board.clone();
        let own = || as_it_is(&board).into_iter().max_by_key(|s| s.parts.len());
        let parts = match &chosen[..] {
            [] => own().map(|s| s.parts.into_iter().collect()).unwrap_or_default(),
            some => meant(&board, some),
        };
        self.select(Vec::new());
        self.hover(None);
        self.drag = None;
        self.panels = true;
        self.drawing = Some(Drawing::patterning(Patterning::new()));
        self.changed.all();
        self.spread_parts(&board, parts);
    }

    fn spread_parts(&mut self, board: &Arc<Board>, parts: HashSet<NodeId>) {
        if parts.is_empty() {
            return;
        }
        let first = board.footprints.iter().find(|f| parts.contains(&f.node));
        let name = first.map_or("It", |f| f.reference()).to_owned();
        if parts.len() < 2 {
            return self.tell(format!("{name} is the only one of its kind. A pattern needs several equal parts"), false);
        }
        let own = board.footprints.iter().filter(|f| parts.contains(&f.node));
        let said = own.filter_map(|f| f.field(ecad_pattern::FIELD)).find_map(|t| t.parse::<Pattern>().ok());
        // Whoever comes here wants a pattern, also if these parts were free before.
        let wish = said.filter(|p| p.kind != Kind::Free).unwrap_or_default();
        let wake = self.wake.clone();
        if let Some(p) = self.patterning_mut() {
            p.take_up(board, parts, wish, wake);
        }
    }

    fn at_mm(&self, p: Point) -> Vec2 {
        mm(self.board_point(p).vec())
    }

    /// The part of the pattern that is so near that one means it.
    fn spot_at(&self, p: Point) -> Option<usize> {
        let spread = self.patterning()?.spread()?;
        let to = self.at_mm(p);
        let far = |i: usize| (spread.spots[i].at - to).length();
        let near = (0..spread.spots.len()).min_by(|a, b| far(*a).total_cmp(&far(*b)))?;
        let on = self.camera.to_screen([spread.spots[near].at.x * 1e6, spread.spots[near].at.y * 1e6]);
        let k = f64::from(self.ui.scale);
        let reach = (NEAR * k).max(spread.even.next[0] * 0.5 * (self.camera.to_screen([1e6, 0.0])[0] - self.camera.to_screen([0.0, 0.0])[0]).abs());
        ((on[0] - p[0]).hypot(on[1] - p[1]) <= reach).then_some(near)
    }

    /// The part under the pointer, while nobody has said which ones are meant.
    fn one_at(&self, p: Point) -> Option<u32> {
        self.pick(p).into_iter().find_map(|t| match t {
            Target::Part(i) => Some(i),
            Target::Item(i) => self.doc.as_ref()?.part_of(i),
            Target::Net(_) => None,
        })
    }

    pub(crate) fn pattern_to(&mut self, p: Point) {
        let Some(own) = self.patterning() else { return };
        if own.parts.is_empty() {
            let under = self.one_at(p);
            return self.hover(under.map(Target::Part));
        }
        let (to, steps) = (self.at_mm(p), !self.ui.input.mods.alt);
        let new = own.hold.as_ref().filter(|h| (h.from - to).length() > 0.05).and_then(|h| own.pulled(h, to, steps));
        if let Some(own) = self.patterning_mut()
            && let Some(new) = new.filter(|n| *n != own.wish)
        {
            own.wish_for(new);
        }
    }

    pub(crate) fn pattern_down(&mut self, p: Point) {
        let Some(own) = self.patterning() else { return };
        if own.parts.is_empty() {
            let Some(doc) = &self.doc else { return };
            let board = doc.board.clone();
            let node = self.one_at(p).and_then(|i| board.footprints.get(i as usize)).map(|f| f.node);
            self.hover(None);
            if let Some(node) = node {
                self.spread_parts(&board, meant(&board, &[node]));
            }
            return;
        }
        let Some((i, before)) = self.spot_at(p).zip(own.shape()) else { return };
        let from = self.at_mm(p);
        let inset = match own.spread().map(|s| &s.pattern.kind) {
            Some(Kind::Edge(Some(v))) => *v,
            _ => 0.0,
        };
        let mut ring = 0;
        let mut left = i;
        for n in own.rings().unwrap_or(&[]) {
            if left < *n {
                break;
            }
            (left, ring) = (left - n, ring + 1);
        }
        if let Some(own) = self.patterning_mut() {
            own.hold = Some(Hold { from, at: Vec2::new(inset, 0.0), ring, before });
        }
    }

    pub(crate) fn pattern_up(&mut self) {
        if let Some(own) = self.patterning_mut() {
            own.hold = None;
        }
    }

    /// Gives `false` for keys that mean nothing here.
    pub(crate) fn pattern_key(&mut self, key: Key) -> bool {
        match key {
            Key::Escape => drop(self.drop_tool()),
            Key::Enter => self.put_pattern(),
            _ => return false,
        }
        true
    }

    /// Takes over what was found.
    pub(crate) fn hear_pattern(&mut self) {
        let until = Instant::now() + WAIT;
        let (mut heard, mut done) = (false, None);
        while let Some(p) = self.patterning_mut() {
            let Some(lane) = &mut p.lane else { break };
            match lane.hear(until) {
                Ok(News::Now(Told::Shown(Ok(found)), _)) => (p.found, p.problem) = (Some(found), None),
                Ok(News::Now(Told::Shown(Err(why)), _)) => p.problem = Some(why),
                Ok(News::Now(Told::Way(found, way), _)) => done = Some((found, way)),
                Ok(News::Done(..)) | Err(RecvTimeoutError::Timeout) => break,
                Err(RecvTimeoutError::Disconnected) => {
                    self.drop_tool();
                    self.tell("The pattern stopped unexpectedly".to_owned(), true);
                }
            }
            heard = true;
        }
        if let Some((found, way)) = done {
            self.lay_pattern(&found, way.as_deref());
        }
        if heard {
            let nodes: Option<Vec<NodeId>> = self.patterning().and_then(|p| Some(p.parts.iter().chain(&p.found.as_ref()?.old).copied().collect()));
            let hidden = nodes.zip(self.doc.as_ref()).map(|(nodes, d)| d.items_of(&d.with_nodes(&nodes)));
            if let Some((p, hidden)) = self.patterning_mut().zip(hidden) {
                p.hidden = hidden;
            }
            self.changed.all();
            self.pass(0.0);
        }
    }

    fn put_pattern(&mut self) {
        let Some(p) = self.patterning_mut() else { return };
        if p.is_due() {
            return self.tell("Still working out the places".to_owned(), false);
        }
        if let Some(why) = p.problem.clone() {
            return self.tell(why, true);
        }
        if p.found.as_ref().is_some_and(|f| !f.is_change && f.spreading.in_way.is_empty()) {
            self.drop_tool();
            return self.tell("They stand like this already".to_owned(), false);
        }
        if let (Some(found), Some(lane)) = (&p.found, &mut p.lane) {
            lane.ask(Asked::Put(Box::new(found.spreading.clone())));
        }
    }

    /// Puts it on the board, as one step.
    fn lay_pattern(&mut self, found: &Spreading, way: Option<&Proposal>) {
        self.drop_tool();
        let Some(doc) = &self.doc else { return };
        let gone = found.old_tracks(&doc.board).len();
        let names = |nodes: &[NodeId]| -> String {
            let mut all: Vec<&str> = doc.board.footprints.iter().filter(|f| nodes.contains(&f.node)).map(|f| f.reference()).collect();
            all.sort_by(|a, b| ecad_schematic::natural_order(a, b));
            all.join(", ")
        };
        let in_way = names(&found.in_way);
        let drivers = names(&found.drivers.iter().map(|d| d.0).collect::<Vec<_>>());
        let mut words = format!("{} parts in place: {}", found.moves.len(), found.spreads[0].pattern);
        let nodes: Vec<NodeId> = found.moves.iter().map(|m| m.0).collect();
        let mut is_done = false;
        self.change(LABEL, |e| {
            found.apply(e)?;
            if let Some(way) = way {
                let old = ecad_arrange::old_tracks(e.refresh(), way);
                e.delete(&old)?;
                way.apply(e)?;
            }
            is_done = true;
            Ok(Some(nodes))
        });
        if !is_done {
            return;
        }
        if way.is_some() {
            words += &format!(". {in_way} made way");
        } else if !in_way.is_empty() {
            words += &format!(". No other place was found for {in_way}, which lie under it now");
        }
        if !drivers.is_empty() {
            words += &format!(". {drivers} moved along with them");
        }
        if gone > 0 {
            words += &format!(". Their old tracks are gone, {} lays new ones", self.keys_for(Command::Route));
        }
        self.tell(words, way.is_none() && !in_way.is_empty());
    }

    /// What the foot says about the tool.
    pub(crate) fn pattern_note(&self) -> String {
        let Some(p) = self.patterning() else { return String::new() };
        if p.parts.is_empty() {
            return "Pattern   Click one of the parts. All that are like it go along".to_owned();
        }
        if p.problem.is_some() && p.found.is_none() {
            return "Pattern   Esc puts it away".to_owned();
        }
        let (Some(shape), Some(spread)) = (p.shape(), p.spread()) else { return "Pattern   Working out the places".to_owned() };
        if p.hold.is_some() {
            return match &spread.pattern.kind {
                Kind::Rings(_) => format!("{} mm across, the first at {}°   Alt lets go of even numbers", short(shape.across), short(shape.first.rem_euclid(360.0))),
                Kind::Edge(Some(v)) => format!("{} mm from the edge   Alt lets go of even numbers", short(*v)),
                _ => format!("{} mm apart   Alt lets go of even numbers", short(shape.apart)),
            };
        }
        match &spread.pattern.kind {
            Kind::Rings(_) => "Pull at a part: the ring gets larger, smaller or turns",
            Kind::Edge(_) => "Pull at a part: all go nearer to the edge or away from it",
            Kind::Even => "Each has the same share of the board",
            _ => "Pull at a part: the steps get larger or smaller",
        }
        .to_owned()
            + "   Enter puts them there   Esc leaves it as it was"
    }

    /// The way that each string takes through its parts.
    pub(crate) fn pattern_mark(&mut self) {
        let Some(spread) = self.patterning().and_then(|p| p.spread()) else { return };
        let k = f64::from(self.ui.scale);
        let on = |p: Vec2| self.camera.to_screen([p.x * 1e6, p.y * 1e6]).map(|v| (v / k) as f32);
        let mut at = 0;
        let mut lines = Vec::new();
        for n in &spread.strings {
            let string = &spread.spots[at..(at + n).min(spread.spots.len())];
            lines.extend(string.windows(2).map(|w| (on(w[0].at), on(w[1].at))));
            at += n;
        }
        let light = self.ui.light.fade(0.6);
        for (a, b) in lines {
            self.ui.line(a, b, 1.0, light);
        }
    }

    pub(crate) fn types_pattern(&self) -> bool {
        self.patterning().is_some_and(|p| p.typing.is_some())
    }

    fn pattern_typed(&mut self) {
        if !self.types_pattern() || self.ui.blocked {
            return;
        }
        let typed = std::mem::take(&mut self.ui.input.text);
        let keys = std::mem::take(&mut self.ui.input.keys);
        let mods = self.ui.input.mods;
        if let Some((_, line)) = self.patterning_mut().and_then(|p| p.typing.as_mut()).filter(|_| !typed.is_empty()) {
            line.insert(&typed);
        }
        for key in keys {
            let Some(p) = self.patterning_mut() else { return };
            match key {
                Key::Escape => p.typing = None,
                Key::Enter | Key::Tab => self.settle_pattern(),
                key => {
                    if let Some((_, line)) = &mut p.typing {
                        line.key(key, mods);
                    }
                }
            }
        }
    }

    /// Takes the number that was typed. Nothing means that the program chooses.
    fn settle_pattern(&mut self) {
        let unit = self.unit;
        let Some((field, line)) = self.patterning_mut().and_then(|p| p.typing.take()) else { return };
        let words = line.text().trim().to_owned();
        let to = match field {
            _ if words.is_empty() => None,
            Field::Across | Field::Apart | Field::Inset | Field::Wall => match crate::measure::length(&words, unit) {
                Some(v) if v > 0 => Some(f64::from(v) / f64::from(MM)),
                _ => return self.tell(format!("\u{201c}{words}\u{201d} is not a length, such as 25.4 mm"), true),
            },
            _ => match words.trim_end_matches('°').trim().parse::<f64>() {
                Ok(v) if v.is_finite() && (field == Field::First || v >= 1.0) => Some(v),
                _ => return self.tell(format!("\u{201c}{words}\u{201d} is not a number that fits here"), true),
            },
        };
        self.set_pattern(field, to);
    }

    fn set_pattern(&mut self, field: Field, to: Option<f64>) {
        let Some(p) = self.patterning_mut() else { return };
        if field == Field::Wall {
            p.wall = to.unwrap_or(WALL).clamp(1.0, 5000.0);
        } else if let Some(new) = p.with(field, to).filter(|n| *n != p.wish) {
            p.wish_for(new);
        }
    }

    pub(crate) fn pattern_panel(&mut self, area: Area) {
        self.pattern_typed();
        let (looks_only, unit) = (self.looks_only(), self.unit);
        let (Some(p), Some(doc)) = (self.drawing.as_mut().and_then(|d| d.pattern.as_mut()), &self.doc) else { return };
        let mut typing = p.typing.take();
        let was_typing = typing.is_some();
        let mut rest = area;
        let mut pressed = None;
        if self.ui.closable(rest.cut_top(theme::HEAD_ROW), LABEL, "", "no pattern") {
            pressed = Some(Pressed::Close);
        }
        let title = rest.cut_top(theme::TOOL_TITLE).inset(theme::PADDING, 0.0);
        let name = match p.parts.len() {
            0 => "Which parts?".to_owned(),
            n => {
                let first = doc.board.footprints.iter().filter(|f| p.parts.contains(&f.node)).map(|f| f.reference());
                let mut all: Vec<&str> = first.collect();
                all.sort_by(|a, b| ecad_schematic::natural_order(a, b));
                format!("{n} parts, {} to {}", all[0], all[n.min(all.len()) - 1])
            }
        };
        self.ui.text(title, Side::Left, &name, text(theme::TITLE, theme::TEXT).semibold());
        self.ui.scrolled("pattern", rest, |ui, at| {
            let mut view = View { ui, unit, p, doc, rest: Area { h: f32::MAX, ..at }, pressed: None };
            view.kinds();
            view.numbers(&mut typing);
            view.facts();
            view.end(looks_only);
            view.rest.cut_top(8.0);
            let bottom = view.rest.y - at.y;
            pressed = view.pressed.take().or(pressed.take());
            bottom
        });
        p.typing = typing;
        let has_settled = was_typing && p.typing.is_some() && self.ui.input.pressed.is_some();
        if has_settled && !self.ui.hovers(area) {
            self.settle_pattern();
        }
        match pressed {
            None => {}
            Some(Pressed::Close) => drop(self.drop_tool()),
            Some(Pressed::Put) => self.put_pattern(),
            Some(Pressed::Type(field)) => {
                if let Some(p) = self.patterning_mut() {
                    let now = p.number(field).unwrap_or(0.0);
                    let words = if is_length(field) { unit.length(now * f64::from(MM)) } else { short(now) };
                    p.typing = Some((field, Line::new(words.split(' ').next().unwrap_or("").to_owned())));
                }
            }
            Some(Pressed::Set(field, to)) => self.set_pattern(field, to),
            Some(Pressed::Wish(new)) => {
                if let Some(p) = self.patterning_mut() {
                    p.wish_for(new);
                }
            }
        }
    }
}

fn is_length(field: Field) -> bool {
    matches!(field, Field::Across | Field::Apart | Field::Inset | Field::Wall)
}

enum Pressed {
    Close,
    Put,
    Type(Field),
    Set(Field, Option<f64>),
    Wish(Pattern),
}

/// What the panel shows, from top to bottom.
struct View<'a> {
    ui: &'a mut Ui,
    unit: Unit,
    p: &'a Patterning,
    doc: &'a Document,
    rest: Area,
    pressed: Option<Pressed>,
}

/// The kinds of patterns, as one chooses them.
#[derive(Clone, Copy, PartialEq)]
enum Choice {
    Rings,
    Grid,
    Row,
    Edge,
    Even,
    Auto,
}

impl View<'_> {
    fn words(&mut self, words: &str, color: theme::Color) {
        let place = Area { h: 400.0, ..self.rest.inset(theme::PADDING, 0.0) };
        let used = self.ui.paragraph(place, words, 18.0, text(theme::SMALL, color));
        self.rest.cut_top(used + 6.0);
    }

    fn kinds(&mut self) {
        if self.p.parts.is_empty() {
            self.words(
                "Click one of several equal parts, such as an LED or a key. All that are like it are spread evenly: in rings, in a grid, in a row or along the edge.",
                theme::QUIET,
            );
            return;
        }
        let now = match &self.p.wish.kind {
            Kind::Rings(_) => Choice::Rings,
            Kind::Grid { .. } => Choice::Grid,
            Kind::Row => Choice::Row,
            Kind::Edge(_) => Choice::Edge,
            Kind::Even => Choice::Even,
            Kind::Auto | Kind::Free => Choice::Auto,
        };
        let rows = [
            [("Best", Choice::Auto), ("Rings", Choice::Rings), ("Grid", Choice::Grid)],
            [("Row", Choice::Row), ("Edge", Choice::Edge), ("Even", Choice::Even)],
        ];
        for (i, row) in rows.iter().enumerate() {
            let place = self.rest.cut_top(theme::BUTTON + 4.0).inset(theme::PADDING, 0.0);
            let place = Area { h: theme::BUTTON, ..place };
            let all = row.map(|(name, c)| (name.to_owned(), c));
            if let Some(to) = self.ui.one_of(&format!("pattern {i}"), place, &all, now) {
                let kind = match to {
                    Choice::Rings => Kind::Rings(Vec::new()),
                    Choice::Grid => Kind::Grid { size: None, is_staggered: false },
                    Choice::Row => Kind::Row,
                    Choice::Edge => Kind::Edge(None),
                    Choice::Even => Kind::Even,
                    Choice::Auto => Kind::Auto,
                };
                // The sizes were for the pattern before.
                let is_upright = self.p.wish.is_upright;
                self.pressed = Some(Pressed::Wish(Pattern { kind, is_upright, ..Pattern::default() }));
            }
        }
        self.rest.cut_top(4.0);
    }

    fn numbers(&mut self, typing: &mut Option<(Field, Line)>) {
        let Some(shown) = self.p.spread().map(|s| s.pattern.kind.clone()) else { return };
        match &shown {
            Kind::Rings(counts) => {
                self.number("Rings", Field::Rings, typing);
                if counts.len() > 1 {
                    for i in 0..counts.len() {
                        let name = match i {
                            0 => "In the outer ring".to_owned(),
                            i if i + 1 == counts.len() => "In the inner ring".to_owned(),
                            i => format!("In ring {}", i + 1),
                        };
                        self.number(&name, Field::Ring(i), typing);
                    }
                }
                self.number("Across", Field::Across, typing);
                self.number("First at", Field::First, typing);
            }
            Kind::Grid { size: Some([_, 1] | [1, _]), .. } if self.p.wish.kind == Kind::Row => self.number("Apart", Field::Apart, typing),
            Kind::Grid { is_staggered, .. } => {
                if matches!(self.p.wish.kind, Kind::Grid { .. }) {
                    self.number("Columns", Field::Columns, typing);
                    self.number("Rows", Field::Rows, typing);
                }
                self.number("Apart", Field::Apart, typing);
                let row = self.rest.cut_top(theme::ROW).inset(theme::PADDING, 0.0);
                if self.ui.check("staggered", row, "Every second row half a step further", *is_staggered) {
                    let mut new = self.p.wish.clone();
                    let size = if let Kind::Grid { size, .. } = new.kind { size } else { None };
                    new.kind = Kind::Grid { size, is_staggered: !is_staggered };
                    self.pressed = Some(Pressed::Wish(new));
                }
            }
            Kind::Row => self.number("Apart", Field::Apart, typing),
            Kind::Edge(_) => self.number("From the edge", Field::Inset, typing),
            _ => {}
        }
        let row = self.rest.cut_top(theme::ROW).inset(theme::PADDING, 0.0);
        if self.ui.check("upright", row, "All lie the same way", self.p.wish.is_upright) {
            let new = Pattern { is_upright: !self.p.wish.is_upright, ..self.p.wish.clone() };
            self.pressed = Some(Pressed::Wish(new));
        }
        self.rest.cut_top(6.0);
        if self.p.is_light {
            self.number("A wall at", Field::Wall, typing);
        }
    }

    /// A number with buttons beside it. A click on it lets one type.
    fn number(&mut self, label: &str, field: Field, typing: &mut Option<(Field, Line)>) {
        let Some(now) = self.p.number(field) else { return };
        let mut row = self.rest.cut_top(theme::BUTTON + 2.0).inset(theme::PADDING, 1.0);
        let style = text(theme::BODY, theme::TEXT);
        let more = row.cut_right(24.0);
        let place = row.cut_right(78.0);
        let less = row.cut_right(24.0);
        if self.p.is_said(field) {
            let auto = row.cut_right(40.0);
            if self.ui.button(&format!("{label} auto"), auto, "Auto", false) {
                self.pressed = Some(Pressed::Set(field, None));
            }
        }
        self.ui.text(row, Side::Left, label, text(theme::BODY, theme::QUIET));
        for (sign, name, at, up) in [("−", "less", less, false), ("+", "more", more, true)] {
            if self.ui.button(&format!("{label} {name}"), at, sign, false)
                && let Some(to) = self.p.stepped(field, up)
            {
                self.pressed = Some(Pressed::Set(field, Some(to)));
            }
        }
        let is_typing = typing.as_ref().is_some_and(|t| t.0 == field);
        let r = self.ui.sense(id(("pattern number", label)), place);
        let edge = if is_typing { self.ui.light } else { theme::CONTROL };
        self.ui.frame(place, theme::SMALL_RADIUS, theme::FIELD, edge);
        let inner = place.inset(6.0, 0.0);
        if let Some((_, line)) = typing.as_mut().filter(|_| is_typing) {
            self.ui.typed(id("pattern typed"), inner, line, 20.0, style);
            return;
        }
        let words = match field {
            Field::First => format!("{}°", short(now.rem_euclid(360.0))),
            _ if is_length(field) => self.unit.length((now * 100.0).round() / 100.0 * f64::from(MM)),
            _ => short(now),
        };
        self.ui.text(inner, Side::Center, &words, style);
        if r.clicked {
            self.pressed = Some(Pressed::Type(field));
        }
    }

    /// How even it is, and what it means for the other parts.
    fn facts(&mut self) {
        if let Some(why) = &self.p.problem {
            self.words(&format!("{why}."), theme::WARNING);
        }
        let (Some(found), Some(s)) = (&self.p.found, self.p.spread()) else { return };
        let say = |v: f64| self.unit.length((v * 100.0).round() / 100.0 * f64::from(MM));
        let [near, far] = s.even.next;
        let mut all = Vec::new();
        if self.p.is_light {
            let at: Vec<Vec2> = s.spots.iter().map(|s| s.at).collect();
            let dark = (Beam::default().dots(&at, self.p.wall) * 100.0).round();
            all.push(match dark {
                d if d < 10.0 => "No single lights can be seen there.".to_owned(),
                d => format!("There it is {d} % darker between the lights than in front of them. That can be seen."),
            });
        }
        all.push(match far - near < 0.05 {
            true => format!("Each is {} from the next.", say(near)),
            false => format!("Each is {} to {} from the next.", say(near), say(far)),
        });
        let strings = s.strings.iter().filter(|n| **n > 1).count();
        let crossings = ecad_pattern::crossings(&s.spots, &s.strings);
        if strings > 0 {
            all.push(match crossings {
                0 => format!("{strings} {}, and none crosses another.", if strings == 1 { "string" } else { "strings" }),
                n => format!("{strings} strings that cross {n} times: they need another layer or jumpers."),
            });
        }
        let is_bad = crossings > 0;
        self.words(&all.join(" "), if is_bad { theme::WARNING } else { theme::QUIET });
        if !found.spreading.in_way.is_empty() {
            let is_one = |f: &&ecad_board::Footprint| found.spreading.in_way.contains(&f.node);
            let mut names: Vec<&str> = self.doc.board.footprints.iter().filter(is_one).map(|f| f.reference()).collect();
            names.sort_by(|a, b| ecad_schematic::natural_order(a, b));
            let more = names.len().saturating_sub(6);
            names.truncate(6);
            let rest = if more > 0 { format!(" and {more} more") } else { String::new() };
            self.words(&format!("In the way, and gets another place: {}{rest}.", names.join(", ")), theme::QUIET);
        }
    }

    fn end(&mut self, looks_only: bool) {
        let Some(found) = &self.p.found else { return };
        if looks_only || self.p.problem.is_some() {
            return;
        }
        let row = self.rest.cut_top(theme::BUTTON).inset(theme::PADDING, 0.0);
        if !found.is_change {
            return self.words("They stand like this already.", theme::QUIET);
        }
        if self.ui.main_button("Put them there", row) {
            self.pressed = Some(Pressed::Put);
        }
        self.rest.cut_top(8.0);
        if !found.old.is_empty() {
            self.words("Their tracks go, as they no longer fit. One step back brings everything back.", theme::QUIET);
        }
    }
}

/// For those who test it.
impl App {
    /// The places that are shown and not on the board yet.
    pub fn pattern_shown(&self) -> Option<&Spreading> {
        Some(&self.patterning()?.found.as_ref()?.spreading)
    }

    /// The words of the pattern that is wished for.
    pub fn pattern_wish(&self) -> Option<String> {
        self.patterning().map(|p| p.wish.to_string())
    }
}
