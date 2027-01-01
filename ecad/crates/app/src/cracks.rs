//! "Solder joint fatigue": which joints crack first where the board is used, from warm and cold, from shaking and in
//! a fall, and what helps. Where it is used is picked in words, and each of them already shows how long it goes well.

use crate::app::{App, Command, Request};
use crate::document::Target;
use crate::icons::Icon;
use crate::input::Key;
use crate::line::Line;
use crate::power::row;
use crate::theme::{self, Color};
use crate::ui::{Area, Side, Ui, id, text};
use crate::unread::unwritten;
use ecad_bench::Settings;
use ecad_bench::cracks::rules::{Solder, WITH_LEAD, WITHOUT_LEAD};
use ecad_bench::cracks::{Cause, Held, Help, Hung, Joints, MOST_FALLS, MOST_YEARS, Row, Use, Way, What, Why};
use ecad_board::Board;
use ecad_say::{Said, Say, say};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::sync::{Arc, Weak};

/// Between lines, and around what belongs together.
const STEP: f32 = 18.0;
const GAP: f32 = 8.0;
/// Rows of a list, as long as nobody asks for more.
const FEW: usize = 6;
/// Of the names in front of the fields.
const LABEL: f32 = 72.0;
/// Whoever uses a board should know what lasts less than this, in years and in falls.
const SOON: f64 = 3.0;
const FEW_FALLS: f64 = 10.0;

/// What can be shown whole.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum List {
    Bent,
    Years,
    Falls,
}

impl List {
    fn key(self) -> &'static str {
        match self {
            List::Bent => "bent",
            List::Years => "years",
            List::Falls => "falls",
        }
    }
}

/// What can be typed: one of the numbers of the own use.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Spot {
    Warm,
    Shaken,
    Falls,
}

impl Spot {
    fn key(self) -> &'static str {
        match self {
            Spot::Warm => "warm",
            Spot::Shaken => "shaken",
            Spot::Falls => "falls",
        }
    }
}

/// A joint and what it is asked about: in which use, by its name.
type Asked = (usize, List, String);

/// All uses with the joints in them, the own one last.
type Uses = Vec<(Use, Vec<Row>)>;

enum Found {
    Joints(Result<(Arc<Joints>, Uses), String>),
    Uses(Uses),
    Helps(Asked, Vec<Help>),
}

/// What the lists were worked out for, beside the board.
#[derive(Clone, PartialEq, Debug)]
struct Wish {
    own: Use,
    is_leaded: bool,
}

impl Default for Wish {
    fn default() -> Wish {
        Wish { own: Use::nothing(), is_leaded: false }
    }
}

impl Wish {
    fn solder(&self) -> Solder {
        if self.is_leaded { WITH_LEAD } else { WITHOUT_LEAD }
    }

    fn uses(&self, joints: &Joints) -> Uses {
        Use::all().into_iter().chain([self.own.clone()]).map(|how| {
            let rows = joints.under(&how, self.solder());
            (how, rows)
        }).collect()
    }
}

#[derive(Default)]
pub struct Page {
    pub open: bool,
    joints: Option<Arc<Joints>>,
    uses: Uses,
    trouble: Option<String>,
    /// The board that this is about.
    board: Weak<Board>,
    /// The voltages, the air and the case that it was worked out for.
    given: Option<Settings>,
    running: Option<Receiver<Found>>,
    wish: Wish,
    /// What the lists that are there were worked out for.
    done: Option<Wish>,
    /// The place of the use in `uses`.
    now: usize,
    picked: Option<(List, String)>,
    helps: Option<(Asked, Vec<Help>)>,
    whole: Vec<List>,
    typing: Option<(Spot, Line)>,
    /// What was typed last and can't be read.
    wrong: Option<(Spot, String)>,
    /// What was typed for the own use, as it was typed.
    told: [String; 3],
}

enum Pressed {
    Close,
    Save,
    /// By its name, as the list can be older than the board.
    Part(String),
}

impl Page {
    pub fn is_busy(&self) -> bool {
        self.running.is_some()
    }

    pub(crate) fn is_typing(&self) -> bool {
        self.open && self.typing.is_some()
    }

    /// The use that is picked, and how long the joints last in it.
    pub fn now(&self) -> Option<(&Joints, &Use, &[Row])> {
        let (how, rows) = self.uses.get(self.now)?;
        Some((self.joints.as_ref()?, how, rows))
    }

    /// What helps the joint that is open.
    pub fn helps(&self) -> Option<&[Help]> {
        let (list, name) = self.picked.as_ref()?;
        self.helps.as_ref().filter(|h| h.0.0 == self.now && h.0.1 == *list && h.0.2 == *name).map(|h| &h.1[..])
    }

    fn take(&mut self, found: Found) {
        match found {
            Found::Joints(Ok((joints, uses))) => (self.joints, self.uses, self.trouble, self.helps) = (Some(joints), uses, None, None),
            Found::Joints(Err(trouble)) => (self.joints, self.uses, self.trouble) = (None, Vec::new(), Some(trouble)),
            Found::Uses(uses) => (self.uses, self.helps) = (uses, None),
            Found::Helps(asked, helps) => self.helps = Some((asked, helps)),
        }
    }

    fn row_of(&self, list: List, name: &str) -> Option<(Row, Cause)> {
        let (joints, _, rows) = self.now()?;
        let row = rows.iter().find(|r| joints.name(joints.all[r.joint].part) == name)?;
        let cause = match list {
            List::Bent => Cause::Bent,
            List::Years => row.cause,
            List::Falls => Cause::Fall,
        };
        Some((*row, cause))
    }

    /// Takes what was typed. `stays` if one may go on typing where it can't be read.
    fn settle(&mut self, stays: bool) {
        let Some((spot, line)) = self.typing.take() else { return };
        let said = line.text().trim().to_owned();
        self.wrong = None;
        let nothing = Use::nothing();
        let own = &mut self.wish.own;
        let read = match (spot, said.is_empty()) {
            (Spot::Warm, true) => Ok(own.warmth = nothing.warmth),
            (Spot::Shaken, true) => Ok(own.shake = None),
            (Spot::Falls, true) => Ok(own.fall = None),
            (Spot::Warm, _) => own.warm(&said.replace(',', ".").replace(". ", ", ")),
            (Spot::Shaken, _) => own.shaken(&said),
            (Spot::Falls, _) => own.falls(&said.replace(',', ".")),
        };
        if read.is_ok() {
            self.told[spot as usize] = said;
        } else {
            self.wrong = Some((spot, said));
            self.typing = stays.then_some((spot, line));
        }
    }

    fn keys(&mut self, ui: &mut Ui) {
        if self.typing.is_none() {
            return;
        }
        let typed = std::mem::take(&mut ui.input.text);
        if let Some((_, line)) = self.typing.as_mut().filter(|_| !typed.is_empty()) {
            line.insert(&typed);
        }
        for key in std::mem::take(&mut ui.input.keys) {
            match (key, &mut self.typing) {
                (Key::Escape, _) => (self.typing, self.wrong) = (None, None),
                (Key::Enter | Key::Tab, Some(_)) => self.settle(true),
                (key, Some((_, line))) => {
                    line.key(key, ui.input.mods);
                }
                _ => {}
            }
        }
    }
}

impl App {
    pub(crate) fn cracks_or_not(&mut self) {
        let was_whole = self.sees_all();
        self.cracks.open = !self.cracks.open;
        if self.cracks.open {
            self.close_beside(Command::Cracks);
        }
        (self.cracks.typing, self.cracks.wrong) = (None, None);
        if was_whole && !self.sees_all() {
            self.run(Command::Fit);
        }
    }

    pub(crate) fn shows_cracks(&self) -> bool {
        self.cracks.open && !self.is_at_start() && self.doc.is_some() && !self.on_schematic()
    }

    /// Lets go of another board, and keeps where it is used.
    pub(crate) fn forget_cracks(&mut self) {
        let old = std::mem::take(&mut self.cracks);
        self.cracks = Page { open: old.open, wish: old.wish, now: old.now, told: old.told, ..Page::default() };
    }

    /// Works the page out in the background: how the board swings after each change, then what was asked for.
    pub(crate) fn look_at_cracks(&mut self) {
        if !self.shows_cracks() {
            return;
        }
        let Some(doc) = &self.doc else { return };
        let of = &mut self.cracks;
        match of.running.as_ref().map(Receiver::try_recv) {
            Some(Err(TryRecvError::Empty)) => return,
            None => {}
            Some(answer) => {
                of.running = None;
                of.take(answer.unwrap_or_else(|_| Found::Joints(Err("this stopped because of a fault in this program".to_owned()))));
            }
        }
        let settings = self.power.settings(doc);
        let is_same = std::ptr::eq(of.board.as_ptr(), Arc::as_ptr(&doc.board)) && of.given.as_ref() == Some(&settings);
        let (send, running) = channel();
        let wake = self.wake.clone();
        let wish = of.wish.clone();
        if !is_same {
            if self.moving.is_some() || self.copper_is_coming() || self.auto.is_busy() || self.case_is_coming() {
                return;
            }
            let design = self.drawing();
            let Some(board) = self.doc.as_ref().map(|d| d.board.clone()) else { return };
            let of = &mut self.cracks;
            (of.board, of.given, of.done, of.running) = (Arc::downgrade(&board), Some(settings.clone()), Some(wish.clone()), Some(running));
            self.compute.pool.spawn(move || {
                let own = Board::clone(&board);
                // Whoever changes the board next need not copy it.
                drop(board);
                let found = Joints::of(own, design.as_ref(), &settings).map(|joints| {
                    let uses = wish.uses(&joints);
                    (Arc::new(joints), uses)
                });
                if send.send(Found::Joints(found)).is_ok() {
                    wake();
                }
            });
            return;
        }
        let Some(joints) = of.joints.clone() else { return };
        let found: Box<dyn FnOnce() -> Found + Send> = if of.done.as_ref() != Some(&wish) {
            of.done = Some(wish.clone());
            Box::new(move || Found::Uses(wish.uses(&joints)))
        } else if let (Some((list, name)), None) = (of.picked.clone(), of.helps()) {
            let Some(((row, cause), how)) = of.row_of(list, &name).zip(of.uses.get(of.now).map(|u| u.0.clone())) else { return };
            let asked = (of.now, list, name);
            Box::new(move || Found::Helps(asked, joints.helps(&row, cause, &how, wish.solder())))
        } else {
            return;
        };
        of.running = Some(running);
        self.compute.pool.spawn(move || {
            if send.send(found()).is_ok() {
                wake();
            }
        });
    }

    pub(crate) fn show_cracks(&mut self, area: Area) {
        if area.w <= 0.0 || !self.shows_cracks() {
            return;
        }
        self.dock(area);
        let mut own = std::mem::take(&mut self.cracks);
        let pressed = own.show(&mut self.ui, area);
        self.cracks = own;
        match pressed {
            None => {}
            Some(Pressed::Close) => self.cracks_or_not(),
            Some(Pressed::Part(name)) => {
                let part = self.doc.as_ref().and_then(|d| d.board.footprints.iter().position(|f| f.reference() == name));
                if let Some(part) = part {
                    self.go_to_warm(Target::Part(part as u32));
                }
            }
            Some(Pressed::Save) => {
                let name = self.doc.as_ref().and_then(|d| d.path.file_stem()).unwrap_or_default();
                let name = name.to_string_lossy().into_owned();
                self.requests.push(Request::NameCracks(name));
            }
        }
    }

    /// Writes the list for a spreadsheet into the file that was chosen.
    pub(crate) fn save_cracks(&mut self, mut file: PathBuf) {
        let Some((joints, _, rows)) = self.cracks.now().filter(|_| !self.cracks.is_busy()) else {
            return self.tell(say!("The list is being worked out. Save it in a moment"), true);
        };
        if !file.extension().is_some_and(|e| e.eq_ignore_ascii_case("csv")) {
            file.as_mut_os_string().push(".csv");
        }
        let name = file.file_name().unwrap_or_default().to_string_lossy().into_owned();
        match ecad_save::write(&file, joints.csv(rows)) {
            Ok(()) => self.tell(say!("{name} is written"), false),
            Err(e) => self.tell(say!("{name} could not be written: {why}", why = unwritten(&e)), true),
        }
    }
}

fn says(ui: &mut Ui, at: Area, y: &mut f32, words: impl Say, color: Color) {
    *y += ui.paragraph(Area::new(at.x, *y, at.w, 1e4), words, STEP, text(theme::BODY, color)) + GAP;
}

fn head(ui: &mut Ui, at: Area, y: &mut f32, words: Said, count: usize) {
    *y += GAP;
    let row = Area::new(at.x, *y, at.w, theme::ROW).inset(14.0, 0.0);
    *y += theme::ROW;
    ui.text(row, Side::Left, words, text(theme::SMALL, theme::QUIET).medium());
    if count > 0 {
        ui.text(row, Side::Right, &count.to_string(), text(theme::SMALL, theme::FAINT));
    }
}

/// Where a board is used.
fn place(how: &Use) -> Said {
    match how.key {
        "desk" => say!("At home on a desk"),
        "pocket" => say!("In a pocket"),
        "outside" => say!("Outside in a box"),
        "machine" => say!("On a machine"),
        "truck" => say!("In a truck or van"),
        "car" => say!("In a car, with the people"),
        "bonnet" => say!("In a car, under the bonnet"),
        "engine" => say!("On the engine of a car"),
        _ => say!("With your own numbers"),
    }
}

fn years(y: f64) -> Said {
    match y {
        y if y >= MOST_YEARS => say!("over {most:.0} years", most = MOST_YEARS),
        y if y >= 9.5 => say!("{y:.0} years"),
        y if y >= 1.0 => say!("{y:.1} years"),
        y if y * 12.0 >= 1.5 => say!("{months:.0} months", months = y * 12.0),
        _ => say!("under 2 months"),
    }
}

fn falls(n: f64) -> Said {
    match n {
        n if n >= MOST_FALLS => say!("over {most:.0} falls", most = MOST_FALLS),
        n if n < 1.5 => say!("the first fall"),
        n => say!("{n:.0} falls"),
    }
}

fn hung(h: Hung) -> Said {
    match h {
        Hung::Chip => say!("Soldered at both ends"),
        Hung::Case => say!("Ceramic without leads"),
        Hung::Balls(_) => say!("On balls"),
        Hung::Bare(_) => say!("Bare chip on balls"),
        Hung::Flat => say!("Without leads"),
        Hung::Leads | Hung::Thin => say!("On leads"),
    }
}

fn why(w: Why, names: &str) -> Said {
    match w {
        Why::Holes => say!("{names}: in holes that are filled with solder, which outlasts all joints on the surface. Glue what is heavy and stands on thin wires."),
        Why::Hands => say!("{names}: what hands, plugs and cables do to them isn’t worked out."),
        Why::Module => say!("{names}: a board on the board. No test of these was found."),
        Why::Large => say!("{names}: much larger than anything that was tested."),
    }
}

fn what(w: What) -> Said {
    match w {
        What::Turn => say!("Turn it by 90°"),
        What::Move(far, Way::Right) => say!("Move it {far:.0} mm to the right, if there is room"),
        What::Move(far, Way::Left) => say!("Move it {far:.0} mm to the left, if there is room"),
        What::Move(far, Way::Up) => say!("Move it {far:.0} mm up, if there is room"),
        What::Move(far, Way::Down) => say!("Move it {far:.0} mm down, if there is room"),
        What::Screw([x, y]) => say!("One more screw beside it, at {x:.0}, {y:.0} mm"),
        What::Corners => say!("Screws at the corners of the board"),
        What::Thicker(from, to) => say!("A board of {to} mm instead of {from:.1} mm"),
        What::Smaller(name) => say!("A smaller one, {name}, or several of them"),
        What::Cooler(from, to) => say!("Keep it cooler: {to:.0} °C warmer than the air instead of {from:.0} °C"),
        What::Leads => say!("The same in a package with leads, which give a little"),
        What::Fr4 => say!("A board out of FR4 instead of aluminium, if it stays as cool"),
        What::Soft => say!("One with ends that give (“soft termination”). In tests they hardly ever broke"),
        What::Glue => say!("Glue below it (underfill) or at its corners. By how much it helps depends on the glue"),
    }
}

/// Everything that is known about the use that is picked, in a few sentences.
fn sums_up(joints: &Joints, how: &Use, rows: &[Row]) -> Said {
    let name = |r: &Row| joints.name(joints.all[r.joint].part).to_owned();
    let mut out = Vec::new();
    if let Some((first, [early, half])) = rows.iter().find_map(|r| Some((r, r.years?))) {
        let full = |y: f64| if y >= MOST_YEARS { say!("more than {most:.0} years", most = MOST_YEARS) } else { years(y) };
        let (name, early_says, half) = (name(first), full(early), full(half));
        out.push(match first.cause {
            _ if early >= MOST_YEARS => say!("No joint is known to crack within {most:.0} years.", most = MOST_YEARS),
            Cause::Shaking => say!("{name} cracks first, from shaking: on 1 of 100 boards after {early_says}, on half of them after {half}."),
            _ => say!("{name} cracks first, from warm and cold in turn: on 1 of 100 boards after {early_says}, on half of them after {half}."),
        });
    }
    if let (Some(first), Some(metres)) = (Joints::by_falls(rows).first(), how.fall)
        && let Some([early, half]) = first.falls
    {
        let full = |n: f64| if n >= MOST_FALLS { say!("more than {most:.0} falls", most = MOST_FALLS) } else { falls(n) };
        let (name, early_says, half) = (name(first), full(early), full(half));
        out.push(match early >= MOST_FALLS {
            true => say!("Falls from {metres} m crack nothing."),
            false => say!("When it falls flat on a hard floor from {metres} m, {name} cracks first: on 1 of 100 boards after {early_says}, on half of them after {half}."),
        });
    }
    if out.is_empty() {
        return match joints.all.is_empty() {
            true => say!("Nothing on this board has a joint of a kind that is known here."),
            false => say!("Say below what it has to bear: how much warmer and colder it gets, how it is shaken, or from where it falls."),
        };
    }
    Said::join(out, " ")
}

impl Page {
    fn show(&mut self, ui: &mut Ui, area: Area) -> Option<Pressed> {
        self.keys(ui);
        let mut pressed = None;
        let mut rest = area;
        let note = if self.is_busy() { say!("Working…") } else { Said::default() };
        if ui.closable(rest.cut_top(theme::HEAD_ROW), Said::known(Command::Cracks.name()), note, "close cracks") {
            pressed = Some(Pressed::Close);
        }
        let joints = self.joints.clone();
        if joints.as_ref().is_some_and(|j| !j.all.is_empty()) {
            let foot = rest.cut_bottom(theme::BUTTON + 2.0 * GAP).inset(14.0, GAP);
            if ui.side_button("save cracks", foot, say!("Save as a table")) {
                pressed = Some(Pressed::Save);
            }
        }
        let uses = std::mem::take(&mut self.uses);
        ui.scrolled("cracks", rest, |ui, at| {
            let inner = at.inset(14.0, 0.0);
            let mut y = at.y + GAP;
            let Some(joints) = &joints else {
                let words = match &self.trouble {
                    Some(trouble) => Said::known(trouble.clone()).sentence(),
                    None => say!("Solder cracks from warm and cold in turn, from shaking and from falls. The board is worked out as it is screwed down, with the weight and the warmth of its parts."),
                };
                says(ui, inner, &mut y, words, theme::QUIET);
                return y - at.y;
            };
            self.places(ui, at, &mut y, &uses);
            let Some((how, rows)) = uses.get(self.now) else { return y - at.y };
            if how.key == "own" {
                y += GAP;
                self.field(ui, inner, &mut y, (say!("Warmth"), say!("60 °C, 2 a day")), Spot::Warm);
                self.field(ui, inner, &mut y, (say!("Shaking"), say!("3 g, 120 Hz, 20 hours")), Spot::Shaken);
                self.field(ui, inner, &mut y, (say!("Falls from"), say!("1.5 m")), Spot::Falls);
            }
            y += GAP;
            if ui.check("leaded", Area::new(inner.x, y, inner.w, theme::BUTTON), say!("Soldered with lead"), self.wish.is_leaded) {
                self.wish.is_leaded = !self.wish.is_leaded;
            }
            y += theme::BUTTON + GAP;
            says(ui, inner, &mut y, sums_up(joints, how, rows), theme::TEXT);
            if let Some(why) = &joints.is_cold {
                says(ui, inner, &mut y, say!("The warmth that parts make by themselves is left out: {why}.", why = Said::known(why.clone())), theme::WARNING);
            }
            self.list(ui, at, &mut y, joints, List::Bent, say!("May break when the board is bent"), &Joints::broken(rows), &mut pressed);
            let timed: Vec<Row> = rows.iter().filter(|r| r.years.is_some()).copied().collect();
            let over_years = (List::Years, say!("What cracks first over the years"), timed);
            let in_falls = (List::Falls, say!("When it falls from {metres} m", metres = how.fall.unwrap_or_default()), Joints::by_falls(rows));
            // What goes wrong stands above what lasts.
            let lasts = over_years.2.first().and_then(|r| r.years).is_none_or(|y| y[0] >= MOST_YEARS);
            for (list, title, rows) in if lasts { [in_falls, over_years] } else { [over_years, in_falls] } {
                self.list(ui, at, &mut y, joints, list, title, &rows, &mut pressed);
            }
            self.about(ui, inner, at, &mut y, joints, how);
            y - at.y
        });
        self.uses = uses;
        pressed
    }

    /// Where it can be used, and how long it goes well there.
    fn places(&mut self, ui: &mut Ui, at: Area, y: &mut f32, uses: &Uses) {
        head(ui, at, y, say!("Where is it used?"), 0);
        for (i, (how, rows)) in uses.iter().enumerate() {
            let is_now = self.now == i;
            if is_now {
                ui.fill(Area::new(at.x, *y, at.w, theme::ROW), 0.0, theme::PRESSED);
            }
            let (mut inner, clicked) = row(ui, at, y, theme::ROW, ("use", how.key));
            if clicked && !is_now {
                self.now = i;
                (self.picked, self.typing, self.wrong) = (None, None, None);
            }
            let early = rows.iter().find_map(|r| r.years).map(|y| y[0]);
            let fall = Joints::by_falls(rows).first().and_then(|r| r.falls).map(|f| f[0]);
            let says = match (early.map(years), fall) {
                (Some(years), Some(n)) if n < 1.5 => say!("{years}, 1 fall"),
                (Some(years), Some(n)) if n < MOST_FALLS => say!("{years}, {n:.0} falls"),
                (None, Some(n)) => falls(n),
                (years, _) => years.unwrap_or_default(),
            };
            let is_soon = early.is_some_and(|y| y < SOON) || fall.is_some_and(|n| n < FEW_FALLS);
            let used = ui.text(inner, Side::Right, says, text(theme::SMALL, if is_soon { theme::WARNING } else { theme::QUIET }));
            inner.cut_right(used + GAP);
            let style = text(theme::BODY, if is_now { theme::TEXT } else { theme::QUIET });
            ui.text(inner, Side::Left, place(how), if is_now { style.medium() } else { style });
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn list(&mut self, ui: &mut Ui, at: Area, y: &mut f32, joints: &Joints, list: List, title: Said, rows: &[Row], pressed: &mut Option<Pressed>) {
        if rows.is_empty() {
            return;
        }
        head(ui, at, y, title, rows.len());
        // What lasts longer than anybody asks for is only there for whoever wants to see all.
        let lasts = |r: &&Row| match list {
            List::Bent => false,
            List::Years => r.years.is_none_or(|y| y[0] >= MOST_YEARS),
            List::Falls => r.falls.is_none_or(|f| f[0] >= MOST_FALLS),
        };
        let few = rows.iter().filter(|r| !lasts(r)).count().clamp(1, FEW);
        let shown = if self.whole.contains(&list) || rows.len() <= few + 1 { rows.len() } else { few };
        for r in &rows[..shown] {
            self.joint(ui, at, y, joints, list, r, pressed);
        }
        if shown < rows.len() {
            let (inner, clicked) = row(ui, at, y, theme::ROW, ("more cracks", list));
            ui.text(inner, Side::Left, say!("{left} more", left = rows.len() - shown), text(theme::SMALL, theme::QUIET));
            if clicked {
                self.whole.push(list);
            }
        }
    }

    /// Two lines for a joint, and below them what helps if it is open.
    #[allow(clippy::too_many_arguments)]
    fn joint(&mut self, ui: &mut Ui, at: Area, y: &mut f32, joints: &Joints, list: List, r: &Row, pressed: &mut Option<Pressed>) {
        const HIGH: f32 = 42.0;
        let part = joints.all[r.joint].part;
        let name = joints.name(part).to_owned();
        let (right, color, left, half) = match list {
            List::Bent => {
                let [flat, fall] = r.bent.unwrap_or_default();
                let times = flat.max(fall);
                let left = if flat >= fall { say!("When a bent board is screwed flat") } else { say!("In a fall") };
                (say!("{times:.1} × too much"), theme::ERROR, left, Said::default())
            }
            List::Years => {
                let [early, half] = r.years.unwrap_or_default();
                let left = if r.cause == Cause::Shaking { say!("From shaking") } else { say!("Warm and cold") };
                let half = if early >= MOST_YEARS { Said::default() } else { say!("half: {time}", time = years(half)) };
                (years(early), if early < SOON { theme::WARNING } else { theme::TEXT }, left, half)
            }
            List::Falls => {
                let [early, half] = r.falls.unwrap_or_default();
                let half = if early >= MOST_FALLS { Said::default() } else { say!("half: {time}", time = falls(half)) };
                (falls(early), if early < FEW_FALLS { theme::WARNING } else { theme::TEXT }, hung(joints.all[r.joint].hung), half)
            }
        };
        let (inner, clicked) = row(ui, at, y, HIGH, ("crack", list.key(), name.as_str()));
        let mut is_open = self.picked.as_ref().is_some_and(|p| p.0 == list && p.1 == name);
        if clicked {
            is_open = !is_open;
            self.picked = is_open.then(|| (list, name.clone()));
            if is_open {
                *pressed = Some(Pressed::Part(name.clone()));
            }
        }
        let mut lines = inner.inset(0.0, 3.0);
        let mut top = lines.cut_top(STEP);
        ui.icon(top.cut_left(16.0), if is_open { Icon::Below } else { Icon::After }, 14.0, theme::QUIET);
        lines.cut_left(16.0);
        let used = ui.text(top, Side::Right, right, text(theme::BODY, color));
        top.cut_right(used + GAP);
        let used = ui.text(top, Side::Left, &name, text(theme::BODY, theme::TEXT).medium());
        top.cut_left(used + GAP);
        ui.text(top, Side::Left, joints.value(part), text(theme::SMALL, theme::QUIET));
        let used = ui.text(lines, Side::Right, half, text(theme::SMALL, theme::QUIET));
        lines.cut_right(used + GAP);
        ui.text(lines, Side::Left, left, text(theme::SMALL, theme::QUIET));
        if is_open {
            *y += 4.0;
            self.help(ui, Area { x: at.x + 30.0, w: at.w - 44.0, ..at }, y, joints, list, r);
        }
    }

    fn help(&mut self, ui: &mut Ui, inner: Area, y: &mut f32, joints: &Joints, list: List, r: &Row) {
        let size = joints.all[r.joint].size[0];
        if list == List::Years {
            says(ui, inner, y, say!("It is {size:.1} mm long and gets {swing:.0} °C warmer and colder.", swing = r.swing), theme::QUIET);
        }
        let Some(helps) = self.helps() else {
            return says(ui, inner, y, say!("Trying what helps…"), theme::QUIET);
        };
        if helps.is_empty() {
            return says(ui, inner, y, say!("Another place, another size, a thicker board and one more screw were tried. None of them helps much."), theme::QUIET);
        }
        ui.text(Area::new(inner.x, *y, inner.w, STEP), Side::Left, say!("What helps"), text(theme::SMALL, theme::QUIET).medium());
        let lasts = if list == List::Bent { say!("safer") } else { say!("longer") };
        ui.text(Area::new(inner.x, *y, inner.w, STEP), Side::Right, lasts, text(theme::SMALL, theme::QUIET));
        *y += STEP + 2.0;
        for h in helps {
            let gain = h.gain.map(|g| if g > 20.0 { say!("over 20 ×") } else { say!("{g:.1} ×") });
            if let Some(gain) = gain {
                ui.text(Area::new(inner.x, *y, inner.w, STEP), Side::Right, gain, text(theme::BODY, theme::TEXT));
            }
            let words = Area { w: inner.w - if h.gain.is_some() { 62.0 } else { 0.0 }, ..inner };
            says(ui, words, y, what(h.what), theme::TEXT);
            *y -= 4.0;
        }
        *y += GAP;
    }

    /// What was taken, what is left out, and how sure it is.
    fn about(&self, ui: &mut Ui, inner: Area, at: Area, y: &mut f32, joints: &Joints, how: &Use) {
        let names = |parts: &[u32]| {
            let all: Vec<&str> = parts.iter().map(|p| joints.name(*p)).collect();
            all.join(", ")
        };
        if !joints.unknown.is_empty() {
            head(ui, at, y, say!("Without a number"), joints.unknown.iter().map(|u| u.1.len()).sum());
            for (w, parts) in &joints.unknown {
                says(ui, inner, y, why(*w, &names(parts)), theme::QUIET);
            }
        }
        head(ui, at, y, say!("What this is based on"), 0);
        let hertz = joints.plate.modes.first().map_or(0.0, |m| m.hertz);
        let grams = joints.plate.grams;
        says(ui, inner, y, match joints.held {
            Held::Screws(n) => say!("The board is held by its {n} screw holes, weighs {grams:.0} g with its parts and swings at {hertz:.0} Hz."),
            Held::Sides => say!("The board has no two screw holes, so it is taken as held at its shorter sides. It weighs {grams:.0} g with its parts and swings at {hertz:.0} Hz."),
        }, theme::QUIET);
        let (degrees, a_year) = (how.warmth.whole.max(how.warmth.air), how.warmth.a_year);
        if degrees > 0.0 {
            says(ui, inner, y, say!("It gets {degrees:.0} °C warmer and colder {a_year:.0} times a year, and parts that make warmth more than that."), theme::QUIET);
        }
        if how.fall.is_some() {
            says(ui, inner, y, say!("A fall is taken as the hardest one: flat on a hard floor, held stiffly at its screws, with nothing soft around it. In a case it bears more."), theme::QUIET);
        }
        let beyond = joints.beyond();
        if !beyond.is_empty() {
            says(ui, inner, y, say!("{names}: larger than any that was tested, so less sure.", names = names(&beyond)), theme::QUIET);
        }
        says(ui, inner, y, say!("The rules were held against 66 published tests: 51 come out within a factor of two, 11 too short and 4 too long. Good for finding the weak spot, but no promise."), theme::QUIET);
    }

    /// A line with a name and something that can be typed over. An example stands in it while it is empty.
    fn field(&mut self, ui: &mut Ui, at: Area, y: &mut f32, (label, example): (Said, Said), spot: Spot) {
        let mut line = Area::new(at.x, *y, at.w, theme::BUTTON);
        *y += theme::BUTTON + 4.0;
        ui.text(line.cut_left(LABEL), Side::Left, label, text(theme::BODY, theme::TEXT));
        let r = ui.sense(id(("crack field", spot.key())), line);
        let is_now = self.typing.as_ref().is_some_and(|t| t.0 == spot);
        let wrong = self.wrong.as_ref().filter(|w| w.0 == spot).map(|w| w.1.clone());
        let edge = match (is_now, &wrong) {
            (_, Some(_)) => theme::WARNING,
            (true, _) => ui.light,
            _ => theme::CONTROL,
        };
        ui.frame(line, theme::SMALL_RADIUS, theme::FIELD, edge);
        let inner = line.inset(8.0, 0.0);
        let style = text(theme::BODY, theme::TEXT);
        let such = say!("such as {example}", example = example);
        if let Some((_, line)) = self.typing.as_mut().filter(|_| is_now) {
            if line.text().is_empty() {
                ui.text(inner, Side::Left, such.clone(), text(theme::BODY, theme::FAINT));
            }
            ui.typed(id(("crack typed", spot)), inner, line, 20.0, style);
            // A click elsewhere is an answer, too.
            if ui.input.pressed.is_some() && !r.hovered {
                self.settle(false);
            }
        } else {
            let shown = wrong.clone().unwrap_or_else(|| self.told[spot as usize].clone());
            match shown.is_empty() {
                true => ui.text(inner, Side::Left, such.clone(), text(theme::BODY, theme::FAINT)),
                false => ui.text(inner, Side::Left, &shown, style),
            };
            if r.clicked {
                self.settle(false);
                self.typing = Some((spot, Line::new(shown)));
            }
        }
        if wrong.is_some() {
            says(ui, Area { x: line.x, w: line.w, ..at }, y, say!("This can’t be read. Write it like {example}.", example = example), theme::WARNING);
        }
    }
}
