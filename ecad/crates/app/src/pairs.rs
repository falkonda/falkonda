//! Pairs of lines, side by side: where along its way one of them falls behind, what the glass in the board adds to
//! that, and buttons that put it right at that very place.

use ecad_say::{Said, Say, say, word};
use crate::app::{App, Command};
use crate::icons::Icon;
use crate::noise::{head, says, short};
use crate::plot::{self, Plot};
use crate::power::row;
use crate::theme::{self, Color};
use crate::ui::{Area, Side, Ui, text};
use crate::document::{Document, Target};
use ecad_advice::Advisor;
use ecad_board::{Board, NetId};
use ecad_geom::{MM, Pt, Rect};
use ecad_pairs::{ANGLE, Along, Behind, Glass, HARM, How, Known, Mended, RULED, Weave, behind, mend, nets_of, pairs, ps, weave};
use ecad_rules::Rules;
use ecad_scene::{Ink, Surface};
use ecad_shape::Places;
use ecad_signal::material::{Cloth, FOILS, Laminate};
use ecad_stackup::{Material, turn, turned, with_material};
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::sync::{Arc, Weak};

/// Rows of the list, as long as nobody asks for more.
const FEW: usize = 10;
/// Places on the way of a pair that are listed and marked.
const PLACES: usize = 6;
/// Speeds to choose from, in Gbit/s.
const SPEEDS: [f64; 5] = [5.0, 10.0, 16.0, 25.0, 32.0];
/// Makers tell the values of their materials at this frequency.
const HERTZ: f64 = 1e10;

/// A pair of the board.
struct One {
    net: String,
    /// All nets of both its lines.
    nets: Vec<String>,
    /// `None` if its lines don't lead to the same part.
    along: Option<Along>,
    from: String,
    to: String,
    weave: Option<Weave>,
}

/// What the board is made of, in words.
#[derive(Clone, Default)]
struct Made {
    laminate: Said,
    cloth: Said,
    foil: Said,
    is_guess: bool,
    turn: f64,
}

enum News {
    Lags(Vec<One>, Made),
    /// What the glass does to each of them.
    Glass(HashMap<String, Weave>, Made),
}

/// A change that takes a while.
struct Work {
    board: Weak<Board>,
    words: Said,
    done: Arc<AtomicUsize>,
    all: usize,
    /// The board, if anything was changed.
    result: Receiver<Result<(Option<Board>, Done), String>>,
}

struct Done {
    says: Said,
    /// The pairs as they are now, so that nobody waits for the copper to be filled to see them.
    now: Vec<(String, Along)>,
    has_changed: bool,
    /// A rule of the board keeps a pair from being mended.
    is_ruled: bool,
}

/// A list of materials that is open.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum List {
    Laminate,
    Cloth,
    Foil,
}

#[derive(Default)]
pub(crate) struct Pairs {
    pub open: bool,
    board: Weak<Board>,
    /// In bits per second, if somebody said it.
    speed: Option<f64>,
    net: Option<String>,
    all: Vec<One>,
    made: Made,
    has_glass: bool,
    running: Option<Receiver<News>>,
    work: Option<Work>,
    said: Option<(Said, bool)>,
    /// How the shown pair was before it was mended.
    before: Option<(String, Vec<[f64; 2]>)>,
    list: Option<List>,
    is_whole: bool,
    /// How far along the way the pointer is in the plot, in millimetres.
    pointed: Option<f64>,
}

enum Pressed {
    Close,
    Net(String),
    Place(Pt),
    Speed(Option<f64>),
    Mend { all: bool, is_free: bool },
    Zigzag,
    Turn,
    Made(Material),
}

fn advisor(board: &Board, older: Option<Arc<Advisor>>) -> Advisor {
    let rules = Rules::load(board, &Places::new(board));
    match older {
        Some(a) => a.again(board, &rules),
        None => Advisor::new(board, &rules),
    }
}

fn joined<'a>(all: impl Iterator<Item = &'a str>, none: Said) -> Said {
    let mut all: Vec<&str> = all.collect();
    all.sort_unstable();
    all.dedup();
    if all.is_empty() { none } else { Said::name(all.join(", ")) }
}

fn made(advisor: &Advisor, board: &Board, glass: Option<&Glass>) -> Made {
    let sheets = || advisor.lines.stack.between.iter().flat_map(|b| &b.sheets).map(|s| s.made);
    let used = glass.iter().flat_map(|g| board.layers.iter().flat_map(|l| g.cloths(l.layer)));
    Made {
        laminate: joined(sheets().filter_map(|m| m.laminate).map(|l| l.name), say!("FR4, as nothing else is said")),
        cloth: joined(used.map(|c| c.name), Said::default()).into(),
        foil: joined(sheets().filter_map(|m| m.foil).map(|f| f.words), say!("what is usual for it")),
        is_guess: glass.is_some_and(|g| g.known == Known::Guess),
        turn: turned(board).map_or(0.0, |t| t.0),
    }
}

fn lags(advisor: &Advisor, board: &Board, speed: Option<f64>) -> Vec<One> {
    let name = |n: NetId| board.nets[n.0 as usize].to_string();
    let part = |p: u32| board.footprints[p as usize].reference().to_owned();
    let all = pairs(advisor, board).into_iter().map(|net| {
        let along = Along::of(advisor, board, net, speed);
        let [from, to] = along.as_ref().map_or(Default::default(), |a| a.ends[0].map(|e| part(e.part)));
        let nets = nets_of(advisor, net).into_iter().flatten().flatten().map(name).collect();
        One { net: name(net), nets, along, from, to, weave: None }
    });
    all.collect()
}

const NO_GLASS: Weave = Weave { usual: 0.0, worst: 0.0, most: None };

impl One {
    /// From 1 on something should be done.
    fn worry(&self) -> f64 {
        self.along.as_ref().map_or(-1.0, |a| a.worry(self.weave.as_ref().unwrap_or(&NO_GLASS)))
    }

    fn is_good(&self) -> bool {
        let is_calm = |a: &Along| self.weave.as_ref().is_none_or(|w| w.is_good(a.needs.bit));
        self.along.as_ref().is_none_or(|a| a.is_good() && is_calm(a))
    }

    /// The largest places where a line falls behind, in the order of the way.
    fn places(&self) -> Vec<&ecad_pairs::Jump> {
        let Some(along) = &self.along else { return Vec::new() };
        let mut order: Vec<_> = along.jumps.iter().enumerate().collect();
        order.sort_by(|a, b| b.1.lag.abs().total_cmp(&a.1.lag.abs()));
        order.truncate(PLACES);
        order.sort_by_key(|j| j.0);
        order.into_iter().map(|j| j.1).collect()
    }
}

/// Where both lines are after so many millimetres.
fn places_at(along: &Along, way: f64) -> Option<[Pt; 2]> {
    let far = |m: &ecad_pairs::Mark| (m.from[0] - way).max(way - m.to[0]).max(0.0);
    let mark = along.marks.iter().min_by(|a, b| far(a).total_cmp(&far(b)))?;
    let part = ((way - mark.from[0]) / (mark.to[0] - mark.from[0]).max(1e-9)).clamp(0.0, 1.0);
    let on = |a: i32, b: i32| a + (f64::from(b - a) * part) as i32;
    Some(mark.points.map(|[a, b]| Pt { x: on(a.x, b.x), y: on(a.y, b.y) }))
}

fn sentence(words: &str) -> String {
    let mut letters = words.chars();
    letters.next().map_or(String::new(), |c| c.to_uppercase().chain(letters).collect())
}

/// What mending did, as a whole.
fn mended_says(nets: &[String], all: &[Option<Mended>]) -> (Said, bool) {
    let is_ruled = all.iter().flatten().any(|m| m.but == Some(RULED));
    if let ([net], [Some(m)]) = (nets, all) {
        let words = match (m.has_changed(), m.but) {
            (false, None) => say!("{} was good already", short(net)),
            (false, Some(but)) => say!("{} stays as it was, as {but}", short(net)),
            (true, but) => {
                let more = but.map_or(Said::default(), |b| say!(". Not all of it, as {b}"));
                say!("{}: {}. Before: {}{more}", short(net), m.after.head(), m.before.head())
            }
        };
        return (words, is_ruled);
    }
    let known = || all.iter().flatten().filter(|m| !m.before.is_good());
    let good = known().filter(|m| m.after.is_good()).count();
    let better = known().filter(|m| m.has_changed() && !m.after.is_good()).count();
    let left = known().count() - good - better;
    let mut words = say!("{good} of {} pairs are good now", known().count());
    if better > 0 {
        words += say!(", {better} are better");
    }
    if left > 0 {
        let why = known().filter(|m| !m.has_changed()).find_map(|m| m.but).map_or(say!("there was no room"), Said::known);
        words += say!(", {left} stay as they were. One of them because {why}");
    }
    (words, is_ruled)
}

impl App {
    pub(crate) fn pairs_or_not(&mut self) {
        let was_whole = self.sees_all();
        self.pairs.open = !self.pairs.open;
        if self.pairs.open {
            self.close_beside(Command::Pairs);
        } else {
            self.pairs.running = None;
            // What is only half done is begun anew.
            (self.pairs.board, self.pairs.has_glass) = (Weak::new(), false);
        }
        if was_whole && !self.sees_all() {
            self.run(Command::Fit);
        }
    }

    pub(crate) fn shows_pairs(&self) -> bool {
        self.pairs.open && !self.is_at_start() && self.doc.is_some() && !self.on_schematic()
    }

    /// Lets go of another board.
    pub(crate) fn forget_pairs(&mut self) {
        self.pairs = Pairs { open: self.pairs.open, ..Pairs::default() };
    }

    pub(crate) fn look_at_pairs(&mut self) {
        self.hear_mended();
        if !self.shows_pairs() || self.moving.is_some() {
            return;
        }
        let of = &mut self.pairs;
        while let Some(news) = of.running.as_ref().map(Receiver::try_recv) {
            match news {
                Ok(News::Lags(all, made)) => {
                    // What the glass does is still the same if only the speed is another.
                    let known = std::mem::take(&mut of.all);
                    let weave = |net: &str| known.iter().find(|k| k.net == net).and_then(|k| k.weave.clone());
                    of.all = all.into_iter().map(|a| One { weave: weave(&a.net), ..a }).collect();
                    let cloth = std::mem::take(&mut of.made.cloth);
                    of.made = Made { cloth, is_guess: of.made.is_guess, ..made };
                }
                Ok(News::Glass(all, made)) => {
                    of.all.iter_mut().for_each(|a| a.weave = all.get(&a.net).cloned());
                    (of.made, of.has_glass) = (made, true);
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => of.running = None,
            }
            of.all.sort_by(|a, b| b.worry().total_cmp(&a.worry()));
        }
        let picked = self.picked_signal();
        let Some(doc) = &self.doc else { return };
        if doc.filling.is_busy() || self.auto.is_busy() || self.pairs.work.is_some() {
            return;
        }
        let of = &mut self.pairs;
        if let Some(one) = picked.and_then(|p| of.all.iter().find(|a| a.nets.contains(&p))) {
            of.choose(one.net.clone());
        } else if of.net.is_none() {
            of.net = of.all.first().map(|a| a.net.clone());
        }
        if std::ptr::eq(of.board.as_ptr(), Arc::as_ptr(&doc.board)) {
            return;
        }
        let board = doc.board.clone();
        // The glass is worked out again only for tracks that are new.
        of.has_glass = false;
        of.board = Arc::downgrade(&board);
        self.work_out_pairs(board, true);
    }

    fn work_out_pairs(&mut self, board: Arc<Board>, with_glass: bool) {
        let (send, news) = channel();
        let (older, wake, speed) = (self.guide.advisor(), self.wake.clone(), self.pairs.speed);
        self.compute.pool.spawn(move || {
            let own = Board::clone(&board);
            // Whoever changes the board next need not copy it.
            drop(board);
            let advisor = advisor(&own, older);
            let all = lags(&advisor, &own, speed);
            let found: Vec<(String, Along)> = all.iter().filter_map(|a| Some((a.net.clone(), a.along.clone()?))).collect();
            if send.send(News::Lags(all, made(&advisor, &own, None))).is_err() {
                return;
            }
            wake();
            if !with_glass {
                return;
            }
            let known: Vec<Along> = found.iter().map(|f| f.1.clone()).collect();
            let glass = Glass::new(&advisor, None, &known);
            let made = made(&advisor, &own, Some(&glass));
            let weaves = found.into_iter().map(|(net, a)| (net, glass.weave(&a, made.turn))).collect();
            if send.send(News::Glass(weaves, made)).is_ok() {
                wake();
            }
        });
        self.pairs.running = Some(news);
    }

    /// Changes tracks on a copy of the board, as that takes a while.
    fn work_on_pairs(&mut self, words: Said, all: usize, work: impl FnOnce(&mut Board, &AtomicUsize) -> Result<Done, String> + Send + 'static) {
        if self.refuses() || self.pairs.work.is_some() {
            return;
        }
        let Some(doc) = &self.doc else { return };
        let (board, wake) = (doc.board.clone(), self.wake.clone());
        let (send, result) = channel();
        let done = Arc::new(AtomicUsize::new(0));
        self.pairs.work = Some(Work { board: Arc::downgrade(&board), words, done: done.clone(), all, result });
        self.pairs.said = None;
        self.compute.pool.spawn(move || {
            let mut own = Board::clone(&board);
            drop(board);
            let outcome = work(&mut own, &done).map(|d| (d.has_changed.then_some(own), d));
            if send.send(outcome).is_ok() {
                wake();
            }
        });
    }

    /// Takes a board with mended pairs, unless it was changed by hand meanwhile.
    fn hear_mended(&mut self) {
        let Some(work) = &self.pairs.work else { return };
        let is_same = self.doc.as_ref().is_some_and(|d| std::ptr::eq(work.board.as_ptr(), Arc::as_ptr(&d.board)));
        let outcome = match work.result.try_recv() {
            _ if !is_same => Err(say!("The board was changed meanwhile, so its pairs were left as they are")),
            Err(TryRecvError::Empty) => return,
            Ok(_) if self.has_hands_full() => Err(say!("You were moving something, so the pairs were left as they are")),
            Err(TryRecvError::Disconnected) => Err(say!("This program has a fault there, so nothing was changed")),
            Ok(done) => done.map_err(|e| say!("That did not work: {e}")),
        };
        self.pairs.work = None;
        let (words, is_ruled) = match outcome {
            Err(e) => return self.pairs.said = Some((e, false)),
            Ok((board, done)) => {
                if let (Some(board), Some(doc)) = (board, &mut self.doc) {
                    let shown = self.pairs.shown().and_then(|s| Some((s.net.clone(), s.along.as_ref()?.curve())));
                    self.pairs.before = shown;
                    for (net, along) in done.now {
                        if let Some(one) = self.pairs.all.iter_mut().find(|a| a.net == net) {
                            one.along = Some(along);
                        }
                    }
                    doc.take_board(board);
                    self.after_change();
                    self.copper_is_due();
                }
                (done.says, done.is_ruled)
            }
        };
        self.pairs.said = Some((words, is_ruled));
    }

    fn mend_pairs(&mut self, all: bool, is_free: bool) {
        let shown = self.pairs.net.clone();
        let wanted = |a: &&One| if all { !a.along.as_ref().is_none_or(Along::is_good) } else { Some(&a.net) == shown.as_ref() };
        let names: Vec<String> = self.pairs.all.iter().filter(wanted).map(|a| a.net.clone()).collect();
        let how = How { speed: self.pairs.speed, is_free };
        self.work_on_pairs(say!("Laying teeth where a line falls behind"), names.len(), move |board, done| {
            let nets = names.iter().filter_map(|n| board.nets.iter().position(|b| **b == **n)).map(|i| NetId(i as u32));
            let nets: Vec<NetId> = nets.collect();
            let all = mend(board, &nets, how, word!("Mend pairs"), false, |n| done.store(n, Relaxed)).map_err(|e| e.to_string())?;
            let (says, is_ruled) = mended_says(&names, &all);
            let now = names.into_iter().zip(&all).filter_map(|(n, m)| Some((n, m.as_ref()?.after.clone()))).collect();
            Ok(Done { says, now, is_ruled, has_changed: all.iter().flatten().any(Mended::has_changed) })
        });
    }

    fn zigzag_pair(&mut self) {
        let Some(net) = self.pairs.net.clone() else { return };
        self.work_on_pairs(say!("Leading it in a slight zigzag"), 1, move |board, _| {
            let id = board.nets.iter().position(|b| **b == *net).ok_or(say!("it is gone"))?;
            let done = weave(board, NetId(id as u32), None, word!("Zigzag over the glass"), false).map_err(|e| e.to_string())?;
            let name = short(&net);
            Ok(match done {
                None => Done { says: say!("{name} is not connected all the way yet"), now: Vec::new(), has_changed: false, is_ruled: false },
                Some(w) => {
                    let says = match w.but {
                        Some(but) => say!("{name} stays as it was, as {but}"),
                        None => say!(
                            "{name}: {:.0} mm go in a zigzag now. The glass adds {} instead of {}, and both lines are {:.2} mm longer",
                            w.length, ps(w.after.usual), ps(w.before.usual), w.longer
                        ),
                    };
                    Done { says, now: Vec::new(), has_changed: w.but.is_none(), is_ruled: false }
                }
            })
        });
    }

    fn make_board_of(&mut self, new: Material) {
        let Some(doc) = &self.doc else { return };
        let Some((stack, thickness)) = with_material(&doc.board, &new) else {
            self.pairs.said = Some((say!("Say first how the board is built, as no usual stack is known for so many layers"), false));
            return;
        };
        self.change(word!("Material of the board"), |e| e.set_stackup(&stack, thickness).map(|()| None));
        let words = say!("Set. Fast tracks may need another width now, which Signals and radio noise and the rules tell");
        self.pairs.said = Some((words, false));
    }

    /// The shown pair on the board: where one line is behind for too long, and where it falls behind.
    pub(crate) fn draw_pairs(&mut self, window: Area) {
        if !self.shows_pairs() || self.in_space() {
            return;
        }
        let Some(one) = self.pairs.shown() else { return };
        let Some(along) = &one.along else { return };
        let k = f64::from(self.ui.scale);
        let design = self.rooms(window).design;
        let camera = &self.camera;
        let at = |p: Pt| camera.to_screen([f64::from(p.x), f64::from(p.y)]).map(|v| (v / k) as f32);
        let point = camera.scale() / k;
        let is_late = |lag: f64| lag.abs() > along.needs.lag;
        let (places, pointed) = (one.places(), self.pairs.pointed.and_then(|w| places_at(along, w)));
        self.ui.clipped(design, |ui| {
            for m in &along.marks {
                for (i, [a, b]) in m.points.into_iter().enumerate() {
                    let wide = (f64::from(m.sizes[2 * i]) * point).max(2.0) as f32;
                    let is_behind = (m.lag > 0.0) == (i == 1);
                    let color = if is_late(m.lag) && is_behind { theme::WARNING } else { theme::TEXT };
                    ui.line(at(a), at(b), wide, color);
                }
            }
            for j in &places {
                let ([x, y], r) = (at(j.at), 7.0);
                ui.frame(Area::new(x - r - 1.5, y - r - 1.5, 2.0 * r + 3.0, 2.0 * r + 3.0), r + 1.5, Color::CLEAR, theme::GROUND);
                ui.frame(Area::new(x - r, y - r, 2.0 * r, 2.0 * r), r, Color::CLEAR, theme::TEXT);
            }
            for [x, y] in pointed.into_iter().flatten().map(at) {
                for (r, color) in [(5.5, theme::GROUND), (3.5, theme::TEXT)] {
                    ui.fill(Area::new(x - r, y - r, 2.0 * r, 2.0 * r), r, color);
                }
            }
        });
    }

    pub(crate) fn show_pairs(&mut self, area: Area) {
        if area.w <= 0.0 || !self.shows_pairs() {
            return;
        }
        self.dock(area);
        let mut of = std::mem::take(&mut self.pairs);
        let pressed = self.doc.as_ref().and_then(|doc| of.show(&mut self.ui, doc, area));
        self.ui.moving |= of.work.is_some();
        self.pairs = of;
        match pressed {
            None => {}
            Some(Pressed::Close) => self.pairs_or_not(),
            Some(Pressed::Net(name)) => {
                self.pairs.choose(name.clone());
                let net = self.doc.as_ref().and_then(|d| d.net_named(&name));
                self.select(net.map(Target::Net).into_iter().collect());
                self.zoom_to_selection();
            }
            Some(Pressed::Place(at)) => {
                let r = 3 * MM;
                self.zoom_to(Rect { min: Pt { x: at.x - r, y: at.y - r }, max: Pt { x: at.x + r, y: at.y + r } });
            }
            Some(Pressed::Speed(speed)) => {
                self.pairs.speed = speed;
                if let Some(board) = self.pairs.board.upgrade() {
                    let with_glass = !self.pairs.has_glass;
                    self.work_out_pairs(board, with_glass);
                }
            }
            Some(Pressed::Mend { all, is_free }) => self.mend_pairs(all, is_free),
            Some(Pressed::Zigzag) => self.zigzag_pair(),
            Some(Pressed::Turn) => {
                let angle = if self.pairs.made.turn > 0.0 { 0.0 } else { ANGLE };
                self.change(word!("Turn the board against the glass"), |e| turn(e, angle).map(|()| None));
                let words = match angle {
                    0.0 => say!("The board lies along the glass again"),
                    _ => say!("A remark beside the board and in the drawing asks for it. Say it in your order too, as some factories want more money for it"),
                };
                self.pairs.said = Some((words.to_owned(), false));
            }
            Some(Pressed::Made(new)) => self.make_board_of(new),
        }
    }

    /// The pair that is shown with how far one of its lines is behind at most and at the end, in picoseconds, and
    /// what the glass adds to that once it is known.
    pub fn pair_shown(&self) -> Option<(&str, f64, f64, Option<f64>)> {
        let is_idle = self.pairs.work.is_none() && (self.pairs.has_glass || self.pairs.running.is_none());
        // What stands there while the areas are still poured belongs to the board as it was.
        let is_now = self.doc.as_ref().is_some_and(|d| std::ptr::eq(self.pairs.board.as_ptr(), Arc::as_ptr(&d.board)));
        let one = self.pairs.shown().filter(|_| is_idle && is_now)?;
        let along = one.along.as_ref()?;
        Some((&one.net, along.worst().0, along.end, one.weave.as_ref().map(|w| w.usual)))
    }

    /// What was said about the last change of a pair.
    pub fn pairs_said(&self) -> Option<&str> {
        self.pairs.said.as_ref().map(|s| s.0.english())
    }
}

/// A row with a value that opens a list below it.
fn opens(ui: &mut Ui, at: Area, y: &mut f32, words: Said, value: impl Say, is_open: bool) -> bool {
    let (mut inner, clicked) = row(ui, at, y, theme::ROW, ("pair material", &words));
    let icon = if is_open { Icon::Below } else { Icon::After };
    ui.icon(inner.cut_left(16.0), icon, 14.0, theme::QUIET);
    let used = ui.text(inner, Side::Left, words, text(theme::BODY, theme::QUIET));
    inner.cut_left(used + 8.0);
    ui.text(inner, Side::Right, value, text(theme::BODY, theme::TEXT));
    clicked
}

/// A line of such a list.
fn choice(ui: &mut Ui, at: Area, y: &mut f32, name: &str, value: impl Say, is_now: bool) -> bool {
    let (mut inner, clicked) = row(ui, at, y, theme::ROW, ("pair choice", name));
    inner.cut_left(16.0);
    let used = ui.text(inner, Side::Right, value, text(theme::SMALL, theme::QUIET));
    inner.cut_right(used + 8.0);
    let style = text(theme::BODY, theme::TEXT);
    ui.text(inner, Side::Left, name, if is_now { style.semibold() } else { style });
    clicked
}

impl Pairs {
    fn choose(&mut self, net: String) {
        if self.net.as_ref() != Some(&net) {
            (self.net, self.said) = (Some(net), None);
        }
    }

    fn shown(&self) -> Option<&One> {
        self.all.iter().find(|a| Some(&a.net) == self.net.as_ref())
    }

    fn show(&mut self, ui: &mut Ui, doc: &Document, area: Area) -> Option<Pressed> {
        let mut pressed = None;
        let mut rest = area;
        let is_busy = self.running.is_some() || self.work.is_some();
        if ui.closable(rest.cut_top(theme::HEAD_ROW), ecad_say::Word(crate::app::Command::Pairs.name()), if is_busy { say!("Working…") } else { Said::default() }, "close pairs") {
            pressed = Some(Pressed::Close);
        }
        rest.cut_top(8.0);
        ui.scrolled("pairs", rest, |ui, at| {
            let mut y = at.y;
            if self.all.is_empty() {
                let words = match self.running.is_some() || self.board.ptr_eq(&Weak::new()) {
                    true => say!("Following each pair from chip to chip…"),
                    false => say!("No pair on this board has tracks yet. Two nets are a pair if their names end in + and −, P and N or DP and DM."),
                };
                says(ui, at, &mut y, words, theme::QUIET);
                return y - at.y;
            }
            let mut pointed = None;
            if let Some(one) = self.shown() {
                pressed = self.show_one(ui, doc, at, &mut y, one, &mut pointed).or(pressed.take());
            }
            self.pointed = pointed;
            pressed = self.show_list(ui, at, &mut y).or(pressed.take());
            pressed = self.show_made(ui, at, &mut y).or(pressed.take());
            y + 10.0 - at.y
        });
        pressed
    }

    fn show_one(&self, ui: &mut Ui, doc: &Document, at: Area, y: &mut f32, one: &One, pointed: &mut Option<f64>) -> Option<Pressed> {
        let mut pressed = None;
        let mut name = Area::new(at.x, *y, at.w, theme::ROW).inset(14.0, 0.0);
        *y += theme::ROW + 2.0;
        let far = one.along.as_ref().map_or(Said::default(), |a| say!("{} to {}, {:.0} mm", one.from, one.to, a.length[0]));
        let used = ui.text(name, Side::Right, &far, text(theme::SMALL, theme::QUIET));
        name.cut_right(used + 8.0);
        ui.text(name, Side::Left, short(&one.net), text(theme::TITLE, theme::TEXT).semibold());
        let Some(along) = &one.along else {
            says(ui, at, y, say!("Its lines don't lead from one part to the same other one yet. Connect both first."), theme::WARNING);
            return None;
        };
        let is_good = along.is_good();
        let color = if is_good { theme::TEXT } else { theme::WARNING };
        let place = Area::new(at.x + 14.0, *y, at.w - 28.0, 1e4);
        *y += ui.paragraph(place, along.head().large(), 20.0, text(theme::BODY, color).semibold()) + 6.0;
        *pointed = self.plot(ui, at, y, one, along);
        let why = if is_good { along.why() } else { along.why().then(Said::known(HARM), " ") };
        says(ui, at, y, &why, theme::QUIET);
        let place = Area::new(at.x, *y, at.w, theme::ROW).inset(14.0, 0.0);
        *y += theme::ROW;
        ui.text(place, Side::Left, say!("How fast it is, in Gbit/s"), text(theme::SMALL, theme::QUIET));
        let place = Area::new(at.x, *y, at.w, 28.0).inset(14.0, 0.0);
        *y += 38.0;
        let usual = [(say!("Usual"), None)].into_iter();
        let choices: Vec<_> = usual.chain(SPEEDS.map(|s| (Said::name(format!("{s:.0}")), Some(s * 1e9)))).collect();
        if let Some(speed) = ui.one_of("pair speed", place, &choices, self.speed) {
            pressed = Some(Pressed::Speed(speed));
        }

        let button = |y: &mut f32| {
            let place = Area::new(at.x, *y, at.w, 26.0).inset(14.0, 0.0);
            *y += 34.0;
            place
        };
        if let Some(work) = &self.work {
            let count = if work.all > 1 { say!(", {} of {}", work.done.load(Relaxed), work.all) } else { Said::default() };
            says(ui, at, y, &say!("{}{count}…", work.words), theme::TEXT);
        } else {
            if !is_good && ui.main_button(say!("Mend it where it happens"), button(y)) {
                pressed = Some(Pressed::Mend { all: false, is_free: false });
            }
            if let Some((words, is_ruled)) = &self.said {
                says(ui, at, y, &say!("{words}."), theme::TEXT);
                if *is_ruled && !is_good {
                    if ui.side_button("mend free", button(y), say!("Mend it against that rule")) {
                        pressed = Some(Pressed::Mend { all: false, is_free: true });
                    }
                    says(ui, at, y, say!("Being behind all the way mostly does more harm than teeth that are a little longer. The check will name the rule."), theme::QUIET);
                }
            }
        }

        let places = one.places();
        if !places.is_empty() {
            head(ui, at, y, say!("Where a line falls behind"), say!("click to look there"));
            for (i, j) in places.iter().enumerate() {
                let (inner, clicked) = row(ui, at, y, theme::ROW, ("pair place", i));
                let value = match behind(j.lag) {
                    Behind::Plus => say!("plus by {}", ps(j.lag)),
                    Behind::Minus => say!("minus by {}", ps(j.lag)),
                };
                let used = ui.text(inner, Side::Right, &value, text(theme::BODY, theme::TEXT));
                let name = Area { w: inner.w - used - 8.0, ..inner };
                ui.text(name, Side::Left, j.cause.words().large(), text(theme::BODY, theme::QUIET));
                if clicked {
                    pressed = Some(Pressed::Place(j.at));
                }
            }
        }

        let cloth = &self.made.cloth;
        head(ui, at, y, say!("The glass in the board"), cloth);
        match &one.weave {
            None => says(ui, at, y, say!("Laying it over 400 boards…"), theme::QUIET),
            Some(w) => {
                let color = if w.is_good(along.needs.bit) { theme::QUIET } else { theme::WARNING };
                says(ui, at, y, &w.words(along.needs.bit, |l| doc.layer_name(l)), color);
                if self.work.is_none() && ui.side_button("pair zigzag", button(y), say!("Lead it in a slight zigzag")) {
                    pressed = Some(Pressed::Zigzag);
                }
                let tick = Area::new(at.x, *y, at.w, theme::ROW).inset(14.0, 0.0);
                *y += theme::ROW + 4.0;
                let angle = if self.made.turn > 0.0 { self.made.turn } else { ANGLE };
                if ui.check("turn board", tick, &say!("The factory turns the board by {angle:.0}°"), self.made.turn > 0.0) {
                    pressed = Some(Pressed::Turn);
                }
            }
        }
        pressed
    }

    /// How far a line is behind, all along the way. Gives the place under the pointer.
    fn plot(&self, ui: &mut Ui, at: Area, y: &mut f32, one: &One, along: &Along) -> Option<f64> {
        let trace = along.curve();
        let before = self.before.iter().find(|b| b.0 == one.net && b.1 != trace).map(|b| &b.1);
        let allowed = along.needs.lag;
        let all = || trace.iter().chain(before.into_iter().flatten()).map(|p| p[1]);
        // Both limits are seen, and as much more as the lines need.
        let room = 1.3 * allowed;
        let (low, high) = (1.06 * all().fold(-room, f64::min), 1.06 * all().fold(room, f64::max));
        let long = along.length[0].max(0.1);
        let each = plot::step(long, 4.5);
        let mut ticks: Vec<(f64, String)> = (0..).map(|i| f64::from(i) * each).take_while(|t| *t < long).map(|t| (t, ecad_bench::three(t))).collect();
        if let Some(last) = ticks.last_mut() {
            last.1 += " mm";
        }
        let limit = if along.is_good() { theme::CONTROL } else { theme::ERROR };
        let plot = Plot {
            words: if before.is_some() { say!("Minus line behind, green before") } else { say!("How far the minus line is behind") },
            trace,
            more: before.map(|b| (b.clone(), theme::surface(Surface::Ink(Ink::Wire, None)).on_panel())).into_iter().collect(),
            band: None,
            along: [0.0, long],
            up: [low, high],
            ticks,
            levels: vec![
                (allowed, ps(allowed).into(), limit),
                (-allowed, format!("−{}", ps(allowed).english()), limit),
                (0.0, "0".to_owned(), theme::PANEL_EDGE),
            ],
            limit: None,
            dot: None,
        };
        plot.show(ui, at.inset(14.0, 0.0), y, |t, v| match v.abs() < ecad_pairs::EXACT {
            true => say!("{t:.0} mm: together"),
            false => match behind(v) {
                Behind::Plus => say!("{t:.0} mm: plus {}", ps(v)),
                Behind::Minus => say!("{t:.0} mm: minus {}", ps(v)),
            },
        })
    }

    fn show_list(&mut self, ui: &mut Ui, at: Area, y: &mut f32) -> Option<Pressed> {
        let mut pressed = None;
        let bad = self.all.iter().filter(|a| !a.is_good()).count();
        let count = if bad == 0 { say!("all {} fine", self.all.len()) } else { say!("{bad} of {} not fine", self.all.len()) };
        head(ui, at, y, say!("All pairs, the worst first"), &count);
        let late = self.all.iter().filter(|a| a.along.as_ref().is_some_and(|a| !a.is_good())).count();
        if late > 1 && self.work.is_none() {
            let place = Area::new(at.x, *y, at.w, 26.0).inset(14.0, 0.0);
            *y += 34.0;
            if ui.side_button("mend all pairs", place, &say!("Mend all {late} that are behind")) {
                pressed = Some(Pressed::Mend { all: true, is_free: false });
            }
        }
        let few = if self.is_whole || self.all.len() <= FEW + 1 { self.all.len() } else { FEW };
        for a in &self.all[..few] {
            let is_now = self.net.as_ref() == Some(&a.net);
            let (inner, clicked) = row(ui, at, y, theme::ROW, ("pair", &a.net));
            let (value, color) = match (&a.along, &a.weave) {
                (None, _) => (say!("not connected"), theme::QUIET),
                (Some(l), _) if !l.is_even() => (say!("{} at the end", ps(l.end)), theme::WARNING),
                (Some(l), _) if !l.is_good() => (say!("{} on the way", ps(l.worst().0)), theme::WARNING),
                (_, Some(w)) if !a.is_good() => (say!("{} by glass", ps(w.usual)), theme::WARNING),
                _ => (say!("fine"), theme::QUIET),
            };
            let style = text(theme::BODY, theme::TEXT);
            let used = ui.text(inner, Side::Right, &value, text(theme::BODY, color));
            let name = Area { w: inner.w - used - 8.0, ..inner };
            ui.text(name, Side::Left, short(&a.net), if is_now { style.semibold() } else { style });
            if clicked {
                pressed = Some(Pressed::Net(a.net.clone()));
            }
        }
        if few < self.all.len() {
            let (inner, clicked) = row(ui, at, y, theme::ROW, "more pairs");
            ui.text(inner, Side::Left, &say!("{} more", self.all.len() - few), text(theme::SMALL, theme::QUIET));
            self.is_whole |= clicked;
        }
        pressed
    }

    /// What the board is made of.
    fn show_made(&mut self, ui: &mut Ui, at: Area, y: &mut f32) -> Option<Pressed> {
        let mut pressed = None;
        head(ui, at, y, say!("What the board is made of"), "");
        let cloth = if self.made.is_guess { say!("{}, a guess", self.made.cloth) } else { self.made.cloth.clone().into() };
        let rows = [
            (List::Laminate, say!("Material"), self.made.laminate.clone()),
            (List::Cloth, say!("Glass"), cloth),
            (List::Foil, say!("Copper"), self.made.foil.clone()),
        ];
        for (list, words, value) in rows {
            let is_open = self.list == Some(list);
            if opens(ui, at, y, words, &value, is_open) {
                self.list = (!is_open).then_some(list);
            }
            if !is_open {
                continue;
            }
            let made = &self.made;
            match list {
                List::Laminate => {
                    for l in Laminate::all() {
                        let p = l.at(HERTZ);
                        let value = say!("loss {:.4}, εr {:.2}", p.loss, p.permittivity);
                        if choice(ui, at, y, l.name, &value, made.laminate == l.name) {
                            pressed = Some(Pressed::Made(Material { laminate: Some(l), ..Material::default() }));
                        }
                    }
                }
                List::Cloth => {
                    for c in Cloth::all() {
                        let value = say!("threads {:.2} mm apart", c.warp.pitch.max(c.fill.pitch));
                        if choice(ui, at, y, c.name, &value, !made.is_guess && made.cloth == c.name) {
                            pressed = Some(Pressed::Made(Material { cloth: Some(c), ..Material::default() }));
                        }
                    }
                }
                List::Foil => {
                    for f in &FOILS {
                        let value = say!("{} µm rough", f.roughness);
                        if choice(ui, at, y, f.words, &value, made.foil == f.words) {
                            pressed = Some(Pressed::Made(Material { foil: Some(f), ..Material::default() }));
                        }
                    }
                }
            }
        }
        if self.list.is_some() {
            says(ui, at, y, say!("A choice is written into the board, for the factory too. Undo takes it back. Loss and εr are for 10 GHz."), theme::QUIET);
        }
        pressed
    }
}
