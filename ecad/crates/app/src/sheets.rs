//! The page with the drawings of a board for paper, on which one moves things, adds sizes, notes, views and
//! tables. What it does is done by `ecad-drawing`, as in `ecad drawing`.

use ecad_say::{Said, code, say};
use crate::app::{App, Request};
use crate::beside::{Lane, News};
use crate::gpu;
use crate::icons::Icon;
use crate::input::{Button, Key, Mods};
use crate::line::Line;
use crate::parts::{FAULT, answered};
use crate::theme::{self, Color};
use crate::ui::{Area, Side, Ui, id, text};
use ecad_board::{Board, Geometry, Layer};
use ecad_drawing::{
    Anchor, Changes, Drawing, Facts, How, INKS, Kept, Outline, Own, P2, PAPERS, Piece, Scale, Shows, Sort, Thing, View,
    edit, placing,
};
use ecad_geom::pt;
use ecad_render::{Only, Paint};
use ecad_scene::Scene;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

const LIST: f32 = 232.0;
const FACTS: f32 = 280.0;
const NAMES: f32 = 78.0;
const GAP: f32 = 8.0;
const STEP: f32 = 6.0;
const LINE: f32 = 18.0;
/// How near the pointer has to be, in points.
const NEAR: f32 = 8.0;
/// Paper is white and print is dark, whatever the colours of the window are.
const PAPER: Color = Color::hex(0xFBFAF7);
const MARK: Color = Color::hex(0x141414);
/// Stands for the end of a line where one types.
const BREAK: char = '↵';

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Tool {
    Choose,
    Size,
    Round,
    Angle,
    Note,
    Detail,
}

impl Tool {
    const ALL: [(Tool, Said, f32); 6] = [
        (Tool::Choose, say!("Choose"), 62.0),
        (Tool::Size, say!("Size"), 44.0),
        (Tool::Round, say!("Diameter"), 72.0),
        (Tool::Angle, say!("Angle"), 52.0),
        (Tool::Note, say!("Note"), 46.0),
        (Tool::Detail, say!("Detail"), 52.0),
    ];

    /// What to click next, after so many clicks.
    fn asks(self, done: usize) -> Said {
        match (self, done) {
            (Tool::Choose, _) => say!("Drag what lies on the sheet to move it. Click it to change it"),
            (Tool::Size, 0) => say!("Click a corner, a hole or a pad to measure from"),
            (Tool::Size, 1) => say!("Click the place to measure to"),
            (Tool::Round, 0) => say!("Click a hole, or a round piece of the edge"),
            (Tool::Round, _) => say!("Click where its diameter is written"),
            (Tool::Angle, 0) => say!("Click a place on the first side"),
            (Tool::Angle, 1) => say!("Click the corner between both sides"),
            (Tool::Angle, 2) => say!("Click a place on the other side"),
            (Tool::Size | Tool::Angle, _) => say!("Click where the size goes"),
            (Tool::Note, 0) => say!("Click what the note is about, or an empty place for one without an arrow"),
            (Tool::Note, _) => say!("Click where the note goes"),
            (Tool::Detail, _) => say!("Drag a box around what you want to see larger"),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Field {
    /// Of the sheet.
    Title,
    Words,
    More,
    Less,
    Scale,
    Pins,
}

impl Field {
    fn name(self) -> &'static str {
        match self {
            Field::Title => code("sheet title"),
            Field::Words => "words",
            Field::More => code("tolerance more"),
            Field::Less => code("tolerance less"),
            Field::Scale => "scale",
            Field::Pins => code("pins of"),
        }
    }
}

/// A place of the board that was clicked, and on which view.
#[derive(Clone)]
struct Place {
    anchor: Anchor,
    view: String,
    at: P2,
}

/// What is being moved, and how all was before.
struct Moving {
    before: Changes,
    on: Arc<Drawing>,
    by: P2,
}

enum Drag {
    View([f32; 2]),
    /// What is chosen, from here on the paper.
    Things(P2),
    /// A box on a view.
    Box(P2),
}

/// How the sheets look, and what they are about.
struct Drawn {
    outline: Arc<Outline>,
    all: Vec<Arc<Drawing>>,
}

/// The page.
pub(crate) struct Sheets {
    board: Arc<Board>,
    path: PathBuf,
    name: String,
    day: String,
    lane: Option<Lane<Arc<Changes>, Drawn, ()>>,
    outline: Option<Arc<Outline>>,
    all: Vec<Arc<Drawing>>,
    /// The sheet one sees.
    key: String,
    changes: Changes,
    /// As they are in the file.
    saved: Changes,
    past: Vec<Changes>,
    future: Vec<Changes>,
    chosen: Vec<String>,
    tool: Tool,
    places: Vec<Place>,
    drag: Option<Drag>,
    moving: Option<Moving>,
    /// Points for a millimetre of the paper, and what is in the middle. `None` shows all of it.
    view: Option<(f32, P2)>,
    area: Area,
    is_fresh: bool,
    typing: Option<(Field, Line)>,
    typed_in: Area,
    pins: String,
    shows_layers: bool,
    why: Option<Said>,
    writing: Option<Receiver<Result<PathBuf, ecad_say::Said>>>,
}

enum Pressed {
    Print,
    Close,
}

fn far([ax, ay]: [f32; 2], [bx, by]: [f32; 2]) -> f32 {
    (ax - bx).hypot(ay - by)
}

fn capital(words: &str) -> String {
    let mut all = words.chars();
    all.next().map_or(String::new(), |c| c.to_uppercase().chain(all).collect())
}

fn number(words: &str) -> Option<f64> {
    words.trim().trim_start_matches(['+', '-', '±']).replace(',', ".").parse().ok().filter(|v: &f64| v.is_finite())
}

impl Sheets {
    fn new(board: Arc<Board>, path: PathBuf, changes: Changes) -> Sheets {
        let time = ecad_fab::Stamp::now().time;
        Sheets {
            board,
            name: path.file_stem().unwrap_or_default().to_string_lossy().into_owned(),
            path,
            day: time.split('T').next().unwrap_or("").to_owned(),
            lane: None,
            outline: None,
            all: Vec::new(),
            key: "board".to_owned(),
            saved: changes.clone(),
            changes,
            past: Vec::new(),
            future: Vec::new(),
            chosen: Vec::new(),
            tool: Tool::Choose,
            places: Vec::new(),
            drag: None,
            moving: None,
            view: None,
            area: Area::default(),
            is_fresh: false,
            typing: None,
            typed_in: Area::default(),
            pins: String::new(),
            shows_layers: false,
            why: None,
            writing: None,
        }
    }

    pub fn line(&mut self) -> Option<&mut Line> {
        self.typing.as_mut().map(|t| &mut t.1)
    }

    pub fn is_typing(&self) -> bool {
        self.typing.is_some()
    }

    fn sheet(&self) -> Option<&Arc<Drawing>> {
        self.all.iter().find(|d| d.key == self.key).or(self.all.first())
    }

    /// The picture, if it is another one than before.
    pub fn new_scene(&mut self) -> Option<&Scene> {
        std::mem::take(&mut self.is_fresh).then_some(())?;
        self.sheet().map(|d| &d.scene)
    }

    /// How the picture is shown, with so many pixels for a point.
    pub fn sample(&self, scale: f32) -> Option<gpu::Sample> {
        let a = self.area;
        self.sheet().filter(|_| a.w >= 1.0)?;
        let corner = [(a.x * scale).round(), (a.y * scale).round()];
        let (k, m) = self.view();
        let (width, height) = ((a.w * scale) as u32, (a.h * scale) as u32);
        // Pixels for a nanometre.
        let k = f64::from(k * scale) / 1e6;
        // The corner lies on a whole pixel, which the middle has to follow.
        let off = |corner: f32, start: f32, size: f32, pixels: u32| {
            (f64::from(corner) + f64::from(pixels) / 2.0 - f64::from((start + size / 2.0) * scale)) / k
        };
        let center = pt(
            (m[0] * 1e6 + off(corner[0], a.x, a.w, width)).round() as i32,
            (m[1] * 1e6 + off(corner[1], a.y, a.h, height)).round() as i32,
        );
        let view = ecad_render::View { center, scale: k, flipped: false, turns: 0, width, height, thinnest: 1.0 };
        let paints = INKS.map(|(surface, color)| Paint { surface, color, only: Only::All }).to_vec();
        Some(gpu::Sample { view, corner, paints })
    }

    /// All of the paper with some room around it, unless a person chose another view.
    fn view(&self) -> (f32, P2) {
        self.view.unwrap_or_else(|| {
            let [w, h] = self.sheet().map_or([420.0, 297.0], |d| d.size);
            let k = ((self.area.w - 24.0) / w as f32).min((self.area.h - 24.0) / h as f32);
            (k.max(0.01), [w / 2.0, h / 2.0])
        })
    }

    fn to_screen(&self, [x, y]: P2) -> [f32; 2] {
        let ((k, m), a) = (self.view(), self.area);
        [(x - m[0]) as f32 * k + a.x + a.w / 2.0, (y - m[1]) as f32 * k + a.y + a.h / 2.0]
    }

    fn on_paper(&self, [x, y]: [f32; 2]) -> P2 {
        let ((k, m), a) = (self.view(), self.area);
        [f64::from((x - a.x - a.w / 2.0) / k) + m[0], f64::from((y - a.y - a.h / 2.0) / k) + m[1]]
    }

    fn box_on_screen(&self, b: &ecad_drawing::Area) -> Area {
        let (p, q) = (self.to_screen(b.min), self.to_screen(b.max));
        Area::new(p[0], p[1], q[0] - p[0], q[1] - p[1])
    }

    /// So many millimetres of the paper are near the pointer.
    fn near(&self) -> f64 {
        f64::from(NEAR / self.view().0)
    }

    /// Of all that lies here the smallest, and what lies on a view before the view.
    fn under(&self, at: P2) -> Option<&Piece> {
        let on = self.sheet()?;
        let reach = self.near() / 2.0;
        let cost = |p: &&Piece| {
            let [w, h] = p.area.size();
            (p.sort == Sort::View, w * h)
        };
        let here = on.pieces.iter().filter(|p| p.area.grown(reach).has(at));
        here.min_by(|a, b| cost(a).0.cmp(&cost(b).0).then(cost(a).1.total_cmp(&cost(b).1)))
    }

    /// The one thing that is chosen.
    fn only(&self) -> Option<&Piece> {
        let [id] = &self.chosen[..] else { return None };
        self.sheet()?.piece(id)
    }

    /// Asks for the sheets as they are now.
    fn renew(&mut self, wake: &crate::app::Wake) {
        let (board, name, day) = (self.board.clone(), self.name.clone(), self.day.clone());
        let lane = self.lane.get_or_insert_with(|| {
            Lane::new(wake.clone(), move |asked: &Receiver<Arc<Changes>>, tell| {
                let facts = Facts::new(&board, &name, &day);
                let (mut kept, mut count) = (Kept::default(), 0);
                while let Ok(mut now) = asked.recv() {
                    count += 1;
                    // Only the last one counts.
                    while let Ok(next) = asked.try_recv() {
                        (now, count) = (next, count + 1);
                    }
                    let all = kept.drawings(&facts, &now);
                    if !tell(Drawn { outline: facts.outline().clone(), all }, count) {
                        break;
                    }
                }
                None
            })
        });
        lane.ask(Arc::new(self.changes.clone()));
    }

    /// Takes what was drawn by then.
    fn hear(&mut self, until: Instant) {
        while let Some(lane) = &mut self.lane {
            match lane.hear(until) {
                Ok(News::Now(drawn, _)) => {
                    (self.outline, self.all, self.is_fresh) = (Some(drawn.outline), drawn.all, true);
                    self.key = self.sheet().map_or(String::new(), |d| d.key.clone());
                    let on = self.sheet().cloned();
                    self.chosen.retain(|id| on.as_ref().is_some_and(|d| d.piece(id).is_some()));
                }
                Ok(News::Done(..)) => {}
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => return,
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                    (self.lane, self.why) = (None, Some(Said::known(FAULT)));
                }
            }
        }
    }

    fn is_waiting(&self) -> bool {
        self.lane.as_ref().is_some_and(|l| !l.waiting().is_empty())
    }

    /// Changes something, on the sheet as it is after all that was done before.
    fn change<T>(&mut self, wake: &crate::app::Wake, work: impl FnOnce(&mut Changes, &Drawing) -> T) -> Option<T> {
        self.moving = None;
        self.hear(Instant::now() + Duration::from_secs(5));
        let on = self.sheet()?.clone();
        let before = self.changes.clone();
        let done = work(&mut self.changes, &on);
        self.settled(before, wake);
        Some(done)
    }

    /// One more thing can be taken back, and the file has it.
    fn settled(&mut self, before: Changes, wake: &crate::app::Wake) {
        self.why = None;
        if self.changes != before {
            self.past.push(before);
            self.future.clear();
            self.keep(wake);
        }
    }

    fn keep(&mut self, wake: &crate::app::Wake) {
        self.renew(wake);
        match Changes::beside(&self.path) {
            // Nothing of it is lost: it is one step back.
            Ok(theirs) if theirs != self.saved && theirs != self.changes => {
                self.why = Some(say!("Another program changed the drawings meanwhile. Undo shows what it did"));
                self.past.push(theirs);
            }
            _ => {}
        }
        match self.changes.save(&self.path) {
            Ok(()) => self.saved = self.changes.clone(),
            Err(e) => self.why = Some(say!("The drawings could not be saved: {}", crate::unread::unwritten(&e))),
        }
    }

    fn step_back(&mut self, is_undo: bool, wake: &crate::app::Wake) {
        (self.moving, self.why) = (None, None);
        let (from, to) = if is_undo { (&mut self.past, &mut self.future) } else { (&mut self.future, &mut self.past) };
        if let Some(other) = from.pop() {
            to.push(std::mem::replace(&mut self.changes, other));
            self.keep(wake);
        }
    }

    /// Moves what is chosen. The sheets follow at once, and all of it is one step.
    fn move_by(&mut self, by: P2, wake: &crate::app::Wake) {
        if self.moving.is_none() {
            self.hear(Instant::now() + Duration::from_secs(5));
            let Some(on) = self.sheet().cloned() else { return };
            self.moving = Some(Moving { before: self.changes.clone(), on, by: [0.0; 2] });
        }
        let Some(moving) = self.moving.as_mut().filter(|m| m.by != by) else { return };
        moving.by = by;
        self.changes = moving.before.clone();
        if by != [0.0; 2] {
            for id in &self.chosen {
                edit::shift(&mut self.changes, &moving.on, id, by);
            }
        }
        self.renew(wake);
    }

    fn nudge(&mut self, by: P2, wake: &crate::app::Wake) {
        if self.chosen.is_empty() {
            return;
        }
        // Several in a row are one step.
        let (was, is_new) = self.moving.as_ref().map_or(([0.0; 2], true), |m| (m.by, false));
        let before = self.changes.clone();
        self.move_by([was[0] + by[0], was[1] + by[1]], wake);
        if is_new {
            self.past.push(before);
        }
        self.future.clear();
        self.keep(wake);
    }

    fn take(&mut self, tool: Tool) {
        (self.tool, self.moving, self.why) = (tool, None, None);
        self.places.clear();
        if tool != Tool::Choose {
            self.chosen.clear();
        }
    }

    fn go_to(&mut self, key: &str) {
        if self.key != key {
            self.take(Tool::Choose);
            self.chosen.clear();
            (self.key, self.view, self.is_fresh) = (key.to_owned(), None, true);
        }
    }

    /// The view here, of which places of the board can be told.
    fn view_at(&self, at: P2, only: Option<&str>) -> Option<(String, View)> {
        let here = self.sheet()?.pieces.iter().filter(|p| p.area.grown(self.near()).has(at));
        let here = here.filter(|p| only.is_none_or(|o| p.id == o));
        let size = |p: &Piece| p.area.size()[0] * p.area.size()[1];
        let all = here.filter_map(|p| Some((size(p), p.id.clone(), p.view?)));
        all.min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, id, v)| (id, v))
    }

    /// What a click here would take, with the tool one has.
    fn snapped(&self, facts: &Facts, at: P2) -> Option<Place> {
        let (view, v) = self.view_at(at, self.places.first().map(|p| &*p.view))?;
        let (p, reach) = (v.back(at), self.near() / v.scale * 1e6);
        if self.tool == Tool::Round {
            let anchor = ecad_drawing::near_round(facts, p, reach)?;
            let at = v.at(anchor.round(facts)?.0.vec());
            return Some(Place { anchor, view, at });
        }
        if let Some((anchor, p)) = Anchor::near(facts, p, reach) {
            return Some(Place { anchor, view, at: v.at(p.vec()) });
        }
        // An arrow can point anywhere, but what is measured has to be something.
        let on = v.at(p.vec());
        let is_on_board = facts.bounds.contains(p);
        let spot = Anchor::Spot([p.x, p.y].map(|v| (f64::from(v) / 1e4).round() / 1e2));
        (self.tool == Tool::Note && is_on_board).then_some(Place { anchor: spot, view, at: on })
    }

    /// A size as it would be with a click here.
    fn sized(&self, facts: &Facts, at: P2) -> Option<(Thing, P2)> {
        let places = &self.places;
        let of: Vec<String> = places.iter().map(|p| p.anchor.to_string()).collect();
        let (how, off) = match (self.tool, &places[..]) {
            (Tool::Size, [a, b]) => {
                let (how, off) = placing(a.at, b.at, at);
                (how, [off, 0.0])
            }
            (Tool::Round, [a]) => (kind_of_round(facts, &a.anchor), [at[0] - a.at[0], at[1] - a.at[1]]),
            (Tool::Angle, [_, m, _]) => (How::Angle, [(at[0] - m.at[0]).hypot(at[1] - m.at[1]), 0.0]),
            _ => return None,
        };
        let view = places[0].view.clone();
        Some((Thing::Size { how, of, view, words: None, tolerance: None }, off))
    }

    /// A click with a tool that adds something.
    fn click(&mut self, facts: &Facts, at: P2, wake: &crate::app::Wake) {
        self.why = None;
        if let Some((thing, off)) = self.sized(facts, at) {
            self.add(thing, off, wake);
            // The next one is most likely of the same kind.
            self.places.clear();
            return;
        }
        if self.tool == Tool::Note && (!self.places.is_empty() || self.snapped(facts, at).is_none()) {
            let (to, view) = self.places.first().map(|p| (p.anchor.to_string(), p.view.clone())).unzip();
            let id = self.add(Thing::Note { words: code("Note").to_owned(), to, view, height: None }, at, wake);
            self.take(Tool::Choose);
            self.chosen.extend(id);
            self.begin(Field::Words);
            return;
        }
        let Some(place) = self.snapped(facts, at) else {
            let what = match self.tool {
                Tool::Round => say!("There is no hole and no round edge here"),
                _ if self.places.is_empty() => say!("There is no corner, hole or pad here to measure from"),
                _ => say!("There is no corner, hole or pad of the same view here"),
            };
            self.why = Some(what.to_owned());
            return;
        };
        let is_same = |p: &Place| (p.at[0] - place.at[0]).hypot(p.at[1] - place.at[1]) < 1e-3;
        if self.places.iter().any(is_same) {
            self.why = Some(say!("This is the same place again"));
            return;
        }
        self.places.push(place);
    }

    fn add(&mut self, thing: Thing, at: P2, wake: &crate::app::Wake) -> Option<String> {
        self.change(wake, |c, on| edit::add(c, on, thing, at))
    }

    /// Adds something that finds its own place, and chooses it.
    fn add_free(&mut self, made: Result<(Thing, P2), String>, wake: &crate::app::Wake) {
        match made {
            Ok((thing, at)) => {
                let id = self.add(thing, at, wake);
                self.take(Tool::Choose);
                self.chosen = id.into_iter().collect();
            }
            Err(e) => self.why = Some(Said::known(capital(&e))),
        }
    }

    fn add_detail(&mut self, facts: &Facts, from: P2, to: P2, wake: &crate::app::Wake) {
        let Some((id, v)) = self.view_at(from, None) else {
            self.why = Some(say!("Begin the box on a view of the board"));
            return;
        };
        let (a, b) = (v.back(from), v.back(to));
        let mm = |v: i32| (f64::from(v) / 1e4).round() / 1e2;
        let area = [a.x.min(b.x), a.y.min(b.y), a.x.max(b.x), a.y.max(b.y)].map(mm);
        if area[2] - area[0] < 0.2 || area[3] - area[1] < 0.2 {
            self.why = Some(say!("Drag a box around what you want to see larger"));
            return;
        }
        let Some(on) = self.sheet().cloned() else { return };
        let of = self.shows(&id);
        self.add_free(ecad_drawing::new_view(facts, &on, &of, Some(area), None, Some(&id)), wake);
    }

    /// What a view shows.
    fn shows(&self, id: &str) -> String {
        let added = self.changes.sheet(&self.key).and_then(|s| s.added.iter().find(|a| a.id == id));
        match added.map(|a| &a.what) {
            Some(Thing::View { of, .. }) => of.clone(),
            _ if matches!(&*self.key, "front" | "back") => self.key.clone(),
            _ => "board".to_owned(),
        }
    }

    fn take_off(&mut self, ids: &[String], wake: &crate::app::Wake) {
        self.change(wake, |c, on| ids.iter().for_each(|id| edit::take_off(c, on, id)));
        self.chosen.retain(|c| !ids.contains(c));
    }

    /// What something that is there by itself was changed to.
    fn own(&self, id: &str) -> Option<&Own> {
        self.changes.sheet(&self.key)?.items.get(id)
    }

    fn thing(&self, id: &str) -> Option<&Thing> {
        self.changes.sheet(&self.key)?.added.iter().find(|a| a.id == id).map(|a| &a.what)
    }

    fn tolerance(&self, id: &str) -> Option<[f64; 2]> {
        match self.thing(id) {
            Some(Thing::Size { tolerance, .. }) => *tolerance,
            _ => self.own(id)?.tolerance,
        }
    }

    fn kept(&self, field: Field) -> String {
        let only = self.only();
        let limit = |i: usize| only.and_then(|p| self.tolerance(&p.id)).map(|t| t[i].to_string()).unwrap_or_default();
        match field {
            Field::Title => self.sheet().map(|d| d.title.clone()).unwrap_or_default(),
            Field::Pins => self.pins.clone(),
            Field::More => limit(0),
            Field::Less => limit(1),
            Field::Scale => only.map(|p| self.scale_of(p).text()).unwrap_or_default(),
            Field::Words => {
                let Some(p) = only else { return String::new() };
                let words = match self.thing(&p.id) {
                    Some(Thing::Note { words, .. }) => Some(words.clone()),
                    Some(Thing::View { title: t, .. } | Thing::Table { title: t, .. } | Thing::Size { words: t, .. }) => t.clone(),
                    None => self.own(&p.id).and_then(|o| o.words.clone()),
                };
                words.unwrap_or_default().replace('\n', &BREAK.to_string())
            }
        }
    }

    fn scale_of(&self, p: &Piece) -> Scale {
        let own = match self.thing(&p.id) {
            Some(Thing::View { scale, .. }) => *scale,
            _ => self.own(&p.id).and_then(|o| o.scale),
        };
        own.or(self.sheet().map(|d| d.scale)).unwrap_or(Scale::ONE)
    }

    fn begin(&mut self, field: Field) {
        let mut line = Line::new(self.kept(field));
        line.key(Key::Letter('a'), Mods { command: true, ..Mods::default() });
        (self.typing, self.typed_in) = (Some((field, line)), Area::default());
    }

    /// Takes what was typed.
    fn settle(&mut self, facts: Option<&Facts>, wake: &crate::app::Wake) {
        let Some((field, line)) = self.typing.take() else { return };
        let words = line.text().trim().to_owned();
        if words == self.kept(field) && field != Field::Pins {
            return;
        }
        let only = self.only().map(|p| p.id.clone());
        match (field, only) {
            (Field::Title, _) => drop(self.change(wake, |c, on| edit::set_title(c, on, &words))),
            (Field::Pins, _) => {
                self.pins = words;
                if let (Some(facts), false) = (facts, self.pins.is_empty()) {
                    self.add_table(facts, &format!("pins {}", self.pins), wake);
                }
            }
            (Field::Words, Some(id)) => {
                let words = words.replace(BREAK, "\n");
                self.change(wake, |c, on| edit::set_words(c, on, &id, Some(&words)));
            }
            (Field::Scale, Some(id)) => match Scale::parse(&words) {
                Some(s) => drop(self.change(wake, |c, on| edit::set_scale(c, on, &id, s))),
                None => self.why = Some(say!("{words} is no scale. Write 2:1 or 1:5")),
            },
            (Field::More | Field::Less, Some(id)) => {
                let Some(v) = number(if words.is_empty() { "0" } else { &words }) else {
                    self.why = Some(say!("{words} is no number"));
                    return;
                };
                let i = usize::from(field == Field::Less);
                // As much to both sides, until one says something else.
                let mut both = self.tolerance(&id).unwrap_or([v; 2]);
                both[i] = v;
                self.change(wake, |c, on| edit::set_tolerance(c, on, &id, Some(both)));
            }
            _ => {}
        }
    }

    fn add_table(&mut self, facts: &Facts, of: &str, wake: &crate::app::Wake) {
        let Some(on) = self.sheet().cloned() else { return };
        self.add_free(ecad_drawing::new_table(facts, &on, of), wake);
    }

    fn field(&mut self, ui: &mut Ui, area: Area, field: Field, hint: Said) {
        let r = ui.sense(id(field.name()), area);
        let is_now = self.typing.as_ref().is_some_and(|t| t.0 == field);
        ui.frame(area, theme::SMALL_RADIUS, theme::FIELD, if is_now { ui.light } else { theme::CONTROL });
        let inner = area.inset(8.0, 0.0);
        let style = text(theme::BODY, theme::TEXT);
        if let Some((_, line)) = self.typing.as_mut().filter(|_| is_now) {
            ui.typed(id(("sheet typed", field)), inner, line, 20.0, style);
            self.typed_in = area;
            return;
        }
        let kept = self.kept(field);
        let (words, style) = if kept.is_empty() { (hint, text(theme::BODY, theme::QUIET)) } else { (Said::name(kept), style) };
        ui.clipped(inner, |ui| ui.text(inner, Side::Left, words, style));
        if r.clicked {
            self.begin(field);
        }
    }

    fn ask(&mut self, ui: &mut Ui, rest: &mut Area, name: Said, fields: &[(Field, Said)]) {
        let mut row = rest.cut_top(theme::BUTTON);
        rest.cut_top(STEP);
        ui.text(row.cut_left(NAMES), Side::Left, name, text(theme::BODY, theme::QUIET));
        let w = (row.w - STEP * (fields.len() as f32 - 1.0)) / fields.len() as f32;
        for (field, hint) in fields {
            self.field(ui, row.cut_left(w), *field, hint.clone());
            row.cut_left(STEP);
        }
    }

    /// Takes the keys.
    fn keys(&mut self, ui: &mut Ui, facts: Option<&Facts>, wake: &crate::app::Wake) -> Option<Pressed> {
        let typed = std::mem::take(&mut ui.input.text);
        if let Some((_, line)) = self.typing.as_mut().filter(|_| !typed.is_empty()) {
            line.insert(&typed);
        }
        let mods = ui.input.mods;
        for key in std::mem::take(&mut ui.input.keys) {
            if let Some((field, line)) = &mut self.typing {
                match key {
                    Key::Escape => self.typing = None,
                    Key::Enter if mods.shift && *field == Field::Words => line.insert(&BREAK.to_string()),
                    Key::Enter | Key::Tab => {
                        let next = (*field == Field::More && key == Key::Tab).then_some(Field::Less);
                        self.settle(facts, wake);
                        if let Some(next) = next {
                            self.begin(next);
                        }
                    }
                    key => drop(line.key(key, mods)),
                }
                continue;
            }
            let step = if mods.shift { 10.0 } else { 1.0 };
            match key {
                Key::Escape if self.places.pop().is_some() => {}
                Key::Escape if self.tool != Tool::Choose => self.take(Tool::Choose),
                Key::Escape if !self.chosen.is_empty() => self.chosen.clear(),
                Key::Escape => return Some(Pressed::Close),
                Key::Letter('z') if mods.command && mods.shift => self.step_back(false, wake),
                Key::Letter('y') if mods.command => self.step_back(false, wake),
                Key::Letter('z') if mods.command => self.step_back(true, wake),
                Key::Letter('a') if mods.command => {
                    self.chosen = self.sheet().iter().flat_map(|d| &d.pieces).map(|p| p.id.clone()).collect();
                    self.moving = None;
                }
                Key::Delete | Key::Backspace if !self.chosen.is_empty() => self.take_off(&self.chosen.clone(), wake),
                Key::Enter if self.only().is_some() => self.begin(Field::Words),
                Key::Up => self.nudge([0.0, -step], wake),
                Key::Down => self.nudge([0.0, step], wake),
                Key::Left => self.nudge([-step, 0.0], wake),
                Key::Right => self.nudge([step, 0.0], wake),
                _ => {}
            }
        }
        None
    }

    /// Does what the pointer does on the paper.
    fn point(&mut self, ui: &mut Ui, facts: Option<&Facts>, wake: &crate::app::Wake) {
        ui.feel(id("drawing canvas"), self.area);
        let Some(at) = ui.input.pointer else { return };
        let is_over = ui.hovers(self.area);
        if is_over && ui.input.scroll != 0.0 {
            let (k, m) = self.view();
            let to = (k * (ui.input.scroll / 240.0).exp()).clamp(0.05, 200.0);
            // What is under the pointer stays there.
            let p = self.on_paper(at);
            self.view = Some((to, [0, 1].map(|i| p[i] - (p[i] - m[i]) * f64::from(k / to))));
        }
        if is_over && ui.input.pressed == Some(Button::Middle) {
            self.drag = Some(Drag::View(at));
        }
        if let Some(Drag::View(from)) = &mut self.drag {
            let by = [at[0] - from[0], at[1] - from[1]];
            *from = at;
            if by != [0.0; 2] {
                let (k, m) = self.view();
                self.view = Some((k, [0, 1].map(|i| m[i] - f64::from(by[i] / k))));
            }
        }
        let p = self.on_paper(at);
        if is_over && ui.input.pressed == Some(Button::Left) {
            self.why = None;
            match (self.tool, facts) {
                (Tool::Choose, _) => self.press(p, ui.input.mods, at),
                (Tool::Detail, _) => self.drag = Some(Drag::Box(p)),
                (_, Some(facts)) => self.click(facts, p, wake),
                _ => {}
            }
        }
        if let Some(Drag::Things(from)) = self.drag {
            // A click is not a move, even if the hand shakes a little.
            let is_far = far(self.to_screen(from), at) > 3.0;
            if self.moving.is_some() || is_far {
                let round = |v: f64| (v * 2.0).round() / 2.0;
                self.move_by([round(p[0] - from[0]), round(p[1] - from[1])], wake);
            }
        }
        if ui.input.released.is_some() {
            match self.drag.take() {
                Some(Drag::Things(_)) => {
                    if let Some(m) = self.moving.take() {
                        self.settled(m.before, wake);
                    }
                }
                Some(Drag::Box(from)) => {
                    if let Some(facts) = facts {
                        self.add_detail(facts, from, p, wake);
                    }
                }
                _ => {}
            }
        }
    }

    /// Chooses what is here and takes hold of it. Beside everything it is the paper that one moves.
    fn press(&mut self, p: P2, mods: Mods, at: [f32; 2]) {
        self.moving = None;
        let adds = mods.shift || mods.command;
        match self.under(p).map(|p| p.id.clone()) {
            Some(id) => {
                let is_in = self.chosen.contains(&id);
                if adds && is_in {
                    self.chosen.retain(|c| *c != id);
                } else if !is_in {
                    if !adds {
                        self.chosen.clear();
                    }
                    self.chosen.push(id);
                }
                self.drag = Some(Drag::Things(p));
            }
            None => {
                if !adds {
                    self.chosen.clear();
                }
                self.drag = Some(Drag::View(at));
            }
        }
    }

    /// What lies on the picture: marks of what is chosen, and what a tool would do here.
    fn draw(&self, ui: &mut Ui, facts: Option<&Facts>) {
        let Some(on) = self.sheet() else { return };
        for p in on.pieces.iter().filter(|p| self.chosen.contains(&p.id)) {
            let area = self.box_on_screen(&p.area.grown(1.0));
            ui.frame(area, 2.0, MARK.fade(0.07), MARK);
        }
        let Some(at) = ui.input.pointer.filter(|_| ui.hovers(self.area)) else { return };
        let p = self.on_paper(at);
        if self.tool == Tool::Choose {
            if self.drag.is_none()
                && let Some(under) = self.under(p).filter(|u| !self.chosen.contains(&u.id))
            {
                ui.frame(self.box_on_screen(&under.area.grown(1.0)), 2.0, MARK.fade(0.04), MARK.fade(0.45));
            }
            return;
        }
        if let Some(Drag::Box(from)) = self.drag {
            let b = ecad_drawing::Area { min: [0, 1].map(|i| from[i].min(p[i])), max: [0, 1].map(|i| from[i].max(p[i])) };
            ui.frame(self.box_on_screen(&b), 0.0, MARK.fade(0.1), MARK);
            return;
        }
        let Some(facts) = facts else { return };
        let ring = |ui: &mut Ui, at: P2, is_set: bool| {
            let [x, y] = self.to_screen(at);
            let fill = if is_set { MARK } else { PAPER.fade(0.6) };
            ui.frame(Area::new(x - 5.0, y - 5.0, 10.0, 10.0), 5.0, fill, MARK);
        };
        for place in &self.places {
            ring(ui, place.at, true);
        }
        match self.sized(facts, p) {
            Some((thing, off)) => self.draw_size(ui, facts, &thing, off, at),
            None if self.tool == Tool::Note && !self.places.is_empty() => {
                ui.line(self.to_screen(self.places[0].at), at, 1.0, MARK);
            }
            None => {
                if let Some(place) = self.snapped(facts, p) {
                    ring(ui, place.at, false);
                    if let Some(last) = self.places.last() {
                        ui.line(self.to_screen(last.at), self.to_screen(place.at), 1.0, MARK.fade(0.5));
                    }
                }
            }
        }
    }

    /// A size on its way, simpler than it will be.
    fn draw_size(&self, ui: &mut Ui, facts: &Facts, thing: &Thing, off: P2, pointer: [f32; 2]) {
        let Thing::Size { how, of, .. } = thing else { return };
        let line = |ui: &mut Ui, a: P2, b: P2| ui.line(self.to_screen(a), self.to_screen(b), 1.2, MARK);
        match (&self.places[..], how) {
            ([a, b], How::Level) => {
                let y = if off[0] >= 0.0 { a.at[1].max(b.at[1]) } else { a.at[1].min(b.at[1]) } + off[0];
                line(ui, a.at, [a.at[0], y]);
                line(ui, b.at, [b.at[0], y]);
                line(ui, [a.at[0], y], [b.at[0], y]);
            }
            ([a, b], How::Upright) => {
                let x = if off[0] >= 0.0 { a.at[0].min(b.at[0]) } else { a.at[0].max(b.at[0]) } - off[0];
                line(ui, a.at, [x, a.at[1]]);
                line(ui, b.at, [x, b.at[1]]);
                line(ui, [x, a.at[1]], [x, b.at[1]]);
            }
            ([a, b], _) => {
                // Both ends go as far as the line does, which goes through the pointer.
                let p = self.on_paper(pointer);
                let d = [b.at[0] - a.at[0], b.at[1] - a.at[1]];
                let t = ((p[0] - a.at[0]) * d[0] + (p[1] - a.at[1]) * d[1]) / (d[0] * d[0] + d[1] * d[1]);
                let n = [p[0] - a.at[0] - t * d[0], p[1] - a.at[1] - t * d[1]];
                let to = |q: P2| [q[0] + n[0], q[1] + n[1]];
                line(ui, a.at, to(a.at));
                line(ui, b.at, to(b.at));
                line(ui, to(a.at), to(b.at));
            }
            ([a], _) => line(ui, a.at, self.on_paper(pointer)),
            ([a, m, b], _) => {
                line(ui, m.at, a.at);
                line(ui, m.at, b.at);
            }
            _ => {}
        }
        let value = ecad_drawing::measured(facts, *how, of).ok().and_then(|m| ecad_drawing::value(*how, &m));
        if let Some(value) = value {
            let style = text(theme::BODY, MARK).semibold();
            let w = ui.width(&value, style) + 12.0;
            let place = Area::new(pointer[0] + 12.0, pointer[1] - 28.0, w, 20.0);
            ui.frame(place, theme::SMALL_RADIUS, PAPER, MARK);
            ui.text(place, Side::Center, &value, style);
        }
    }

    fn tools(&mut self, ui: &mut Ui, mut row: Area, wake: &crate::app::Wake) {
        for (tool, name, w) in Tool::ALL {
            if ui.button(&format!("drawing {}", name.english()), row.cut_left(w), name, self.tool == tool) {
                self.take(tool);
            }
            row.cut_left(1.0);
        }
        let place = row.cut_right(28.0);
        if !self.future.is_empty() && ui.icon_button("redo drawing", place, Icon::Redo, false) {
            self.step_back(false, wake);
        }
        let place = row.cut_right(28.0);
        if !self.past.is_empty() && ui.icon_button("undo drawing", place, Icon::Undo, false) {
            self.step_back(true, wake);
        }
        if ui.icon_button("fit drawing", row.cut_right(28.0), Icon::Fit, false) {
            self.view = None;
        }
    }

    /// The sheets, and below them what lies on the one that is open.
    fn list(&mut self, ui: &mut Ui, area: Area, wake: &crate::app::Wake) {
        let left_out: Vec<(&str, &str)> = ecad_drawing::usual_sheets(&self.board);
        let left_out: Vec<_> = left_out.into_iter().filter(|s| !self.all.iter().any(|d| d.key == s.0)).collect();
        let all = self.all.clone();
        let (mut go, mut back, mut new) = (None, None, false);
        let (mut chosen, mut off, mut on) = (None, None, None);
        ui.scrolled("drawing sheets", area, |ui, at| {
            let mut rest = Area { h: 1e6, ..at };
            let small = text(theme::SMALL, theme::QUIET);
            ui.head(rest.cut_top(theme::HEAD_ROW), say!("Sheets"), "");
            for d in &all {
                let row = rest.cut_top(theme::ROW);
                let is_now = d.key == self.key;
                let r = ui.sense(id(("drawing sheet", &d.key)), row);
                if is_now || r.hovered {
                    ui.fill(row, 0.0, if is_now { theme::PRESSED } else { theme::HOVER });
                }
                let mut cells = row.inset(theme::PADDING, 0.0);
                ui.text(cells.cut_right(26.0), Side::Right, d.paper, small);
                let style = text(theme::BODY, theme::TEXT);
                let style = if is_now { style.semibold() } else { style };
                ui.clipped(cells, |ui| ui.text(cells, Side::Left, &d.title, style));
                if r.clicked {
                    go = Some(d.key.clone());
                }
            }
            for (key, name) in &left_out {
                let mut row = rest.cut_top(theme::ROW).inset(theme::PADDING, 0.0);
                if ui.button(&format!("bring back {name}"), row.cut_right(76.0), say!("Bring back"), false) {
                    back = Some((*key).to_owned());
                }
                ui.text(row, Side::Left, name, text(theme::BODY, theme::FAINT));
            }
            rest.cut_top(4.0);
            let row = rest.cut_top(theme::BUTTON).inset(theme::PADDING, 0.0);
            new = ui.side_button("new sheet", row, say!("New sheet"));
            rest.cut_top(10.0);
            ui.head(rest.cut_top(theme::HEAD_ROW), say!("On this sheet"), "");
            let Some(sheet) = all.iter().find(|d| d.key == self.key) else { return rest.y - at.y };
            if sheet.pieces.is_empty() {
                let row = rest.cut_top(theme::ROW).inset(theme::PADDING, 0.0);
                ui.text(row, Side::Left, say!("Nothing yet. Add a view on the right"), text(theme::BODY, theme::QUIET));
            }
            for p in &sheet.pieces {
                let mut row = rest.cut_top(theme::ROW);
                let is_chosen = self.chosen.contains(&p.id);
                let whole = row;
                let end = row.cut_right(30.0);
                let r = ui.sense(id(("drawing piece", &p.id)), row);
                if is_chosen || r.hovered {
                    ui.fill(whole, 0.0, if is_chosen { theme::PRESSED } else { theme::HOVER });
                }
                let cells = row.inset(theme::PADDING, 0.0);
                let style = text(theme::BODY, theme::TEXT);
                let style = if is_chosen { style.semibold() } else { style };
                ui.clipped(cells, |ui| ui.text(cells, Side::Left, &p.name, style));
                let icon = if p.is_added { Icon::Delete } else { Icon::Eye };
                if ui.icon_button(&format!("take off {}", p.id), end, icon, false) {
                    off = Some(p.id.clone());
                }
                if r.clicked {
                    chosen = Some(p.id.clone());
                }
            }
            for (key, name) in &sheet.hidden {
                let mut row = rest.cut_top(theme::ROW);
                let end = row.cut_right(30.0);
                let cells = row.inset(theme::PADDING, 0.0);
                ui.clipped(cells, |ui| ui.text(cells, Side::Left, name, text(theme::BODY, theme::FAINT)));
                if ui.icon_button(&format!("bring back {key}"), end, Icon::EyeOff, false) {
                    on = Some(key.clone());
                }
            }
            rest.y - at.y
        });
        let adds = ui.input.mods.shift || ui.input.mods.command;
        if let Some(key) = go {
            self.go_to(&key);
        }
        if let Some(key) = back {
            self.change(wake, |c, _| edit::bring_sheet_back(c, &key));
            self.go_to(&key);
        }
        if new && let Some(key) = self.change(wake, |c, _| edit::new_sheet(c, "")) {
            self.hear(Instant::now() + Duration::from_secs(5));
            self.go_to(&key);
        }
        if let Some(id) = chosen {
            self.take(Tool::Choose);
            if !adds {
                self.chosen.clear();
            }
            self.chosen.retain(|c| *c != id);
            self.chosen.push(id);
        }
        if let Some(id) = off {
            self.take_off(&[id], wake);
        }
        if let Some(id) = on {
            self.change(wake, |c, on| edit::bring_back(c, on, &id));
        }
    }

    /// What is chosen, or the sheet and what one can put on it.
    fn facts(&mut self, ui: &mut Ui, area: Area, facts: Option<&Facts>, wake: &crate::app::Wake) {
        ui.scrolled("drawing facts", area, |ui, at| {
            let mut rest = Area { h: 1e6, ..at };
            match self.only().cloned() {
                Some(p) => self.about(ui, &mut rest, &p, wake),
                None if self.chosen.len() > 1 => {
                    let words = say!("{} things", self.chosen.len());
                    ui.text(rest.cut_top(24.0), Side::Left, &words, text(theme::BODY, theme::TEXT).semibold());
                    if ui.side_button("take off", rest.cut_top(theme::BUTTON), say!("Take them off")) {
                        self.take_off(&self.chosen.clone(), wake);
                    }
                }
                None => self.about_sheet(ui, &mut rest, facts, wake),
            }
            rest.y - at.y
        });
    }

    fn about(&mut self, ui: &mut Ui, rest: &mut Area, p: &Piece, wake: &crate::app::Wake) {
        let quiet = text(theme::BODY, theme::QUIET);
        let row = rest.cut_top(24.0);
        let name = if p.sort == Sort::Note && p.is_added { say!("Note") } else { Said::known(p.name.clone()) };
        ui.clipped(row, |ui| ui.text(row, Side::Left, name, text(theme::BODY, theme::TEXT).semibold()));
        rest.cut_top(4.0);
        if p.sort == Sort::View {
            let mut row = rest.cut_top(theme::BUTTON);
            rest.cut_top(STEP);
            ui.text(row.cut_left(NAMES), Side::Left, say!("Scale"), quiet);
            let mut to = None;
            if ui.side_button("smaller view", row.cut_left(30.0), "−") {
                to = Some(false);
            }
            row.cut_left(STEP);
            if ui.side_button("larger view", row.cut_right(30.0), "+") {
                to = Some(true);
            }
            row.cut_right(STEP);
            self.field(ui, row, Field::Scale, Said::same("2:1"));
            if let Some(is_larger) = to {
                let next = self.scale_of(p).next(is_larger);
                self.change(wake, |c, on| edit::set_scale(c, on, &p.id, next));
            }
        }
        let has_words = p.is_added || p.sort == Sort::Size;
        if has_words {
            let (name, hint) = match p.sort {
                Sort::Size => (say!("Text"), say!("<> is what is measured")),
                Sort::Note => (say!("Text"), say!("What one has to know")),
                _ => (say!("Title"), say!("As it is now")),
            };
            self.ask(ui, rest, name, &[(Field::Words, hint)]);
            let words = match p.sort {
                Sort::Size => say!("Write 2 × <> for “2 × 5”. Without a text it is the number alone"),
                Sort::Note => say!("Shift Enter begins a new line"),
                _ => Said::default(),
            };
            if !words.is_empty() {
                let h = ui.paragraph(*rest, words, LINE, text(theme::SMALL, theme::QUIET));
                rest.cut_top(h + STEP);
            }
        }
        if p.sort == Sort::Size {
            self.ask(ui, rest, say!("May be off"), &[(Field::More, say!("+ more")), (Field::Less, say!("− less"))]);
            if let Some(Thing::Size { how, .. }) = self.thing(&p.id) {
                let (how, two) = (*how, how.places() == 2);
                let kinds: Vec<(Said, How)> = match how {
                    How::Diameter | How::Radius => vec![(say!("Diameter"), How::Diameter), (say!("Radius"), How::Radius)],
                    _ if two => vec![(say!("Straight"), How::Straight), (say!("Across"), How::Level), (say!("Upright"), How::Upright)],
                    _ => Vec::new(),
                };
                if !kinds.is_empty() {
                    let new = ui.one_of("measured", rest.cut_top(32.0), &kinds, how);
                    rest.cut_top(STEP);
                    if let Some(new) = new {
                        self.change(wake, |c, on| edit::set_how(c, on, &p.id, new));
                    }
                }
            }
        }
        rest.cut_top(STEP);
        let is_changed = !p.is_added && self.own(&p.id).is_some_and(|o| *o != Own::default());
        if is_changed && ui.side_button("usual again", rest.cut_top(theme::BUTTON), say!("As it was by itself")) {
            self.change(wake, |c, on| edit::usual_again(c, on, &p.id));
        }
        if is_changed {
            rest.cut_top(STEP);
        }
        let word = if p.is_added { say!("Delete") } else { say!("Take it off the sheet") };
        if ui.side_button("take off", rest.cut_top(theme::BUTTON), word) {
            self.take_off(&[p.id.clone()], wake);
        }
        rest.cut_top(10.0);
        let words = match p.sort {
            Sort::Size => say!("It measures again whenever the board changes."),
            Sort::Table | Sort::View => say!("It follows the board."),
            Sort::Note => return,
        };
        let h = ui.paragraph(*rest, words, LINE, quiet);
        rest.cut_top(h);
    }

    fn about_sheet(&mut self, ui: &mut Ui, rest: &mut Area, facts: Option<&Facts>, wake: &crate::app::Wake) {
        let Some(on) = self.sheet().cloned() else { return };
        let bold = text(theme::BODY, theme::TEXT).semibold();
        ui.text(rest.cut_top(24.0), Side::Left, say!("The sheet"), bold);
        self.ask(ui, rest, say!("Title"), &[(Field::Title, say!("What it shows"))]);
        let papers = PAPERS.map(|p| (p.0.to_owned(), p.0));
        let paper = ui.one_of("paper", rest.cut_top(32.0), &papers, on.paper);
        rest.cut_top(STEP);
        if let Some(paper) = paper.filter(|p| *p != on.paper) {
            self.change(wake, |c, on| edit::set_paper(c, on, paper));
            self.view = None;
        }
        for why in &on.doubts {
            let mut row = *rest;
            ui.text(row.cut_left(14.0).cut_top(LINE), Side::Left, "!", text(theme::BODY, theme::WARNING).semibold());
            let h = ui.paragraph(row, &capital(why), LINE, text(theme::BODY, theme::TEXT));
            rest.cut_top(h + STEP);
        }
        let mut row = rest.cut_top(theme::BUTTON);
        rest.cut_top(14.0);
        let change = self.changes.sheet(&on.key);
        let (is_own, is_changed) = (change.is_some_and(|c| c.is_own()), change.is_some());
        let w = (row.w - STEP) / 2.0;
        if ui.side_button("drop sheet", row.cut_right(w), if is_own { say!("Delete the sheet") } else { say!("Leave it out") }) {
            self.change(wake, |c, on| edit::drop_sheet(c, &on.key));
            self.view = None;
        }
        row.cut_right(STEP);
        if !is_own && is_changed && ui.side_button("usual sheet", row, say!("As by itself")) {
            self.change(wake, |c, on| edit::as_usual(c, &on.key));
        }

        let Some(facts) = facts else { return };
        ui.text(rest.cut_top(24.0), Side::Left, say!("Add a view"), bold);
        let parts = |l: Layer| facts.board.footprints.iter().any(|f| f.side == l);
        let mut views = vec![(say!("The board"), "board")];
        views.extend(parts(Layer::F_CU).then_some((say!("Parts on the front"), "front")));
        views.extend(parts(Layer::B_CU).then_some((say!("Parts on the back"), "back")));
        views.extend([(say!("The board from its lower edge"), "side"), (say!("The board from its right edge"), code("right side"))]);
        let mut wanted = None;
        for (name, of) in views {
            if add_row(ui, rest, name, "+", false) {
                wanted = Some(of.to_owned());
            }
        }
        let sign = if self.shows_layers { "−" } else { "+" };
        if add_row(ui, rest, say!("One layer…"), sign, false) {
            self.shows_layers = !self.shows_layers;
        }
        for def in facts.board.layers.iter().filter(|_| self.shows_layers) {
            let name = def.user_name.clone().unwrap_or_else(|| def.layer.name());
            if add_row(ui, rest, Said::known(name.clone()), "+", true) {
                wanted = Some(name);
            }
        }
        if let Some(of) = wanted.filter(|of| Shows::parse(facts.board, of).is_some()) {
            self.add_free(ecad_drawing::new_view(facts, &on, &of, None, None, None), wake);
        }
        rest.cut_top(10.0);
        ui.text(rest.cut_top(24.0), Side::Left, say!("Add a table"), bold);
        for (name, of) in [(say!("Layers"), "layers"), (say!("Holes"), "holes"), (say!("Holes for screws, with their places"), "screws"), (say!("All parts"), "parts")] {
            if add_row(ui, rest, name, "+", false) {
                self.add_table(facts, of, wake);
            }
        }
        let mut row = rest.cut_top(theme::BUTTON + 4.0).inset(0.0, 2.0);
        ui.text(row.cut_left(NAMES), Side::Left, say!("Pins of"), text(theme::BODY, theme::TEXT));
        self.field(ui, row, Field::Pins, say!("Such as J1, then Enter"));
    }
}

/// A line that puts something on the sheet.
fn add_row(ui: &mut Ui, rest: &mut Area, name: Said, sign: &str, is_inner: bool) -> bool {
    let mut row = rest.cut_top(theme::ROW);
    let r = ui.sense(id(format!("put on sheet {}", name.english())), row);
    if r.hovered {
        ui.fill(row, 0.0, theme::HOVER);
    }
    if is_inner {
        row.cut_left(16.0);
    }
    let mark = row.cut_right(20.0);
    ui.text(mark, Side::Center, sign, text(theme::BODY, theme::QUIET));
    ui.text(row, Side::Left, name, text(theme::BODY, theme::TEXT));
    r.clicked
}

/// A whole circle has a diameter, and a round corner a radius.
fn kind_of_round(facts: &Facts, at: &Anchor) -> How {
    let Some((middle, _)) = at.round(facts).filter(|_| matches!(at, Anchor::Edge(_) | Anchor::Spot(_))) else {
        return How::Diameter;
    };
    let shapes = facts.board.shapes.iter().chain(facts.board.footprints.iter().flat_map(|f| &f.shapes));
    let mut round = shapes.filter(|s| s.layers.contains(Layer::EDGE));
    let is_whole = round.any(|s| matches!(&s.geometry, Geometry::Circle { center, .. } if *center == middle));
    if is_whole { How::Diameter } else { How::Radius }
}

impl App {
    pub(crate) fn open_sheets(&mut self) {
        self.settle();
        self.cancel_move();
        let Some(doc) = self.doc.as_ref().filter(|d| !d.is_schematic()) else { return };
        let (board, path) = (doc.board.clone(), doc.path.clone());
        match Changes::beside(&path) {
            Ok(changes) => {
                self.palette = None;
                let mut sheets = Sheets::new(board, path, changes);
                sheets.renew(&self.wake);
                self.sheets = Some(sheets);
                self.hover(None);
            }
            Err(e) => self.tell(say!("The drawings can't be read: {e}"), true),
        }
    }

    /// The sheets that the page shows, once they are drawn.
    pub fn drawn_sheets(&self) -> Option<&[Arc<Drawing>]> {
        self.sheets.as_ref().filter(|s| !s.is_waiting() && s.writing.is_none()).map(|s| &s.all[..])
    }

    /// The sheet that is open, by its name.
    pub fn open_sheet(&self) -> Option<&str> {
        self.sheets.as_ref().map(|s| &*s.key)
    }

    /// Where a place of the paper is on screen, in pixels.
    pub fn place_on_sheet(&self, x: f64, y: f64) -> Option<[f64; 2]> {
        let sheets = self.sheets.as_ref()?;
        Some(sheets.to_screen([x, y]).map(|v| f64::from(v * self.ui.scale)))
    }

    /// What the page says is wrong.
    pub fn wrong_with_sheets(&self) -> Option<&str> {
        self.sheets.as_ref()?.why.as_ref().map(Said::english)
    }

    pub(crate) fn show_sheets(&mut self, window: Area) {
        let Some(mut sheets) = self.sheets.take() else { return };
        let wake = self.wake.clone();
        let Some(doc) = self.doc.as_ref().filter(|d| !d.is_schematic()) else { return };
        if !Arc::ptr_eq(&doc.board, &sheets.board) {
            // Somebody else changed the board, such as an AI.
            (sheets.board, sheets.lane, sheets.moving, sheets.outline) = (doc.board.clone(), None, None, None);
            sheets.renew(&wake);
        }
        sheets.hear(Instant::now());
        if let Some(done) = sheets.writing.as_ref().and_then(answered) {
            sheets.writing = None;
            match done.unwrap_or_else(|| Err(FAULT.into())) {
                Ok(file) => {
                    let name = file.file_name().unwrap_or_default().to_string_lossy().into_owned();
                    self.tell(say!("“{name}” is written next to the board"), false);
                    self.requests.push(Request::Show(file));
                }
                Err(e) => sheets.why = Some(say!("The PDF could not be written: {}", e.english())),
            }
        }
        let board = sheets.board.clone();
        let facts = sheets.outline.clone().map(|o| Facts::with(&board, o, &sheets.name, &sheets.day));
        let facts = facts.as_ref();

        let ui = &mut self.ui;
        ui.covered = true;
        ui.fill(window, 0.0, Color::hex(0).fade(0.45));
        // First of all: what was typed belongs to what is still chosen.
        let is_outside = ui.input.pointer.is_some_and(|p| !sheets.typed_in.has(p));
        if ui.input.pressed.is_some() && is_outside {
            sheets.settle(facts, &wake);
        }
        let mut pressed = sheets.keys(ui, facts, &wake);
        let area = window.inset(12.0, 12.0);
        ui.panel(area);
        let mut rest = area.inset(20.0, 14.0);
        let mut row = rest.cut_top(28.0);
        let used = ui.text(row, Side::Left, say!("Drawings"), text(theme::TITLE, theme::TEXT).semibold());
        row.cut_left(used + 14.0);
        let quiet = text(theme::BODY, theme::QUIET);
        ui.text(row, Side::Left, say!("On paper, for the board house, for assembly and for the case. What you change is kept, and follows the board"), quiet);
        rest.cut_top(8.0);
        let mut foot = rest.cut_bottom(30.0);
        rest.cut_bottom(10.0);

        let list = rest.cut_left(LIST);
        rest.cut_left(12.0);
        let side = rest.cut_right(FACTS);
        rest.cut_right(12.0);
        sheets.tools(ui, rest.cut_top(theme::BUTTON), &wake);
        rest.cut_top(GAP);
        let hint = rest.cut_bottom(22.0);
        ui.frame(rest, theme::SMALL_RADIUS, theme::GROUND, theme::PANEL_EDGE);
        sheets.area = rest.inset(1.0, 1.0);
        sheets.point(ui, facts, &wake);
        match sheets.sheet() {
            Some(on) => {
                let paper = sheets.box_on_screen(&ecad_drawing::Area { min: [0.0; 2], max: on.size });
                ui.clipped(sheets.area, |ui| ui.fill(paper, 0.0, PAPER));
                // The picture lies between.
                ui.picture_at = Some(ui.quads.len());
                ui.clipped(sheets.area, |ui| sheets.draw(ui, facts));
            }
            None => drop(ui.text(rest, Side::Center, say!("Drawing the sheets…"), quiet)),
        }
        ui.text(hint, Side::Left, sheets.tool.asks(sheets.places.len()), text(theme::SMALL, theme::QUIET));
        ui.frame(list, theme::SMALL_RADIUS, theme::FIELD, theme::PANEL_EDGE);
        sheets.list(ui, list.inset(1.0, 1.0), &wake);
        sheets.facts(ui, side, facts, &wake);

        let is_ready = !sheets.all.is_empty() && !sheets.is_waiting();
        let place = foot.cut_right(140.0);
        if sheets.writing.is_none() && is_ready && ui.main_button(say!("Make the PDF"), place) {
            pressed = Some(Pressed::Print);
        }
        foot.cut_right(8.0);
        if ui.side_button("close drawings", foot.cut_right(80.0), say!("Close")) {
            pressed = Some(Pressed::Close);
        }
        foot.cut_right(14.0);
        let (words, color) = match sheets.why.clone() {
            Some(why) => (why, theme::ERROR),
            None if sheets.writing.is_some() => (say!("Writing the PDF…"), theme::QUIET),
            None => (say!("Kept as you go. The files for the board house have these drawings too"), theme::QUIET),
        };
        ui.text(foot, Side::Left, words, text(theme::BODY, color));
        match pressed {
            Some(Pressed::Close) => return,
            Some(Pressed::Print) => {
                let file = sheets.path.with_file_name(format!("{} drawings.pdf", sheets.name));
                let all = sheets.all.clone();
                let (send, writing) = channel();
                self.compute.pool.spawn(move || {
                    let all: Vec<Drawing> = all.into_iter().map(Arc::unwrap_or_clone).collect();
                    let done = ecad_save::write(&file, ecad_drawing::as_pdf(&all)).map(|()| file);
                    if send.send(done.map_err(|e| crate::unread::unwritten(&e))).is_ok() {
                        wake();
                    }
                });
                sheets.writing = Some(writing);
            }
            None => {}
        }
        self.sheets = Some(sheets);
    }
}
