//! Which files of chip makers the chips with fast signals take, a part of the page about these signals: what a pin does
//! by its file, its other settings, and how to get a file.

use crate::app::{App, Request, Wake};
use crate::icons::Icon;
use crate::noise::{better, head, says};
use crate::power::row;
use crate::theme;
use crate::ui::{Area, Side, Ui, text};
use ecad_advice::Advisor;
use ecad_bench::three;
use ecad_board::Board;
use ecad_channel::{Because, Choices, Models, PinModel, Takes, Why, corner_of, word_of};
use ecad_ibis::Corner;
use ecad_parts::sheet::{self, Awaited};
use ecad_say::{Said, say};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

const LOOK: Duration = Duration::from_millis(500);
/// Rows of a list, as long as nobody asks for more.
const FEW: usize = 6;
const SPEEDS: [Corner; 3] = [Corner::Typical, Corner::Slow, Corner::Fast];

/// Pins that do the same.
struct Group {
    title: String,
    nets: Said,
    /// What it sends and listens as.
    says: Vec<Said>,
    now: Vec<String>,
    /// Such as `U1.A3`.
    pins: Vec<String>,
    choices: Vec<(String, String)>,
}

struct Chip {
    part: String,
    name: String,
    order: Option<String>,
    /// The chip in the file, and where it is from.
    file: Option<(String, Said)>,
    is_usual: bool,
    groups: Vec<Group>,
}

/// What was found for a board.
pub(crate) struct Found {
    chips: Vec<Chip>,
    corner: Corner,
    problems: Vec<String>,
}

/// A file that a person is about to save.
struct Coming {
    part: String,
    order: String,
    files: Receiver<PathBuf>,
}

#[derive(Default)]
pub(crate) struct Page {
    pub found: Option<Found>,
    open: Option<String>,
    /// The pins whose settings are shown, and whether all of these are.
    setting: Option<(String, usize, bool)>,
    is_whole: bool,
    coming: Option<Coming>,
    /// The part that the next file is for.
    asks: Option<String>,
}

pub(crate) enum Pressed {
    Get(String, String),
    Choose(String),
    Usual(String),
    Again(String),
    Set(Vec<String>, String),
    Speed(Corner),
}

/// Files that count for every board of this person.
fn shared() -> Vec<PathBuf> {
    ecad_cli::shared_models()
}

/// The files for a board that is on the disk.
pub(crate) fn models(advisor: &Advisor, board: &Board, path: &Path) -> Models {
    Models::find(advisor, board, path, &shared())
}

/// Who tells how both chips of a way behave.
pub(crate) fn who(models: &[Option<ecad_channel::Named>; 2]) -> Said {
    match models {
        [None, None] => say!("Usual values for both chips."),
        [Some(a), Some(b)] if a.file == b.file => say!("{} and {} of the maker, from {}.", a.model, b.model, a.file),
        [Some(a), Some(b)] => say!("{} from {}, and {} from {}.", a.model, a.file, b.model, b.file),
        [Some(a), None] => say!("The sender is {} from {}, the receiver usual values.", a.model, a.file),
        [None, Some(b)] => say!("The receiver is {} from {}, the sender usual values.", b.model, b.file),
    }
}

/// What is said, and why this setting was taken.
fn because(says: Said, m: &PinModel) -> Said {
    match m.because {
        Because::Nearest => says.then(say!("It is the nearest to what is usual."), " "),
        Because::First => says.then(say!("It is the first setting that the maker names."), " "),
        Because::Only | Because::Said => says,
    }
}

pub(crate) fn found(models: &Models, advisor: &Advisor, board: &Board) -> Found {
    let one = |c: ecad_channel::Chip| {
        let part = advisor.roles.parts[c.part as usize].reference.clone();
        let group = |g: &ecad_channel::Group| {
            let name = |net: ecad_board::NetId| crate::noise::short(&board.nets[net.0 as usize]).to_owned();
            let mut nets: Vec<Said> = g.pins.iter().take(3).map(|p| Said::name(name(p.0))).collect();
            if g.pins.len() > 3 {
                nets.push(say!("{} more", g.pins.len() - 3));
            }
            let mut says = Vec::new();
            says.extend(g.sends.as_ref().map(|m| {
                let edge = three(m.edge * 1e9);
                because(say!("Sends as {}: {} ohms, {} V, {edge} ns steep.", m.model, three(m.ohms), three(m.volts)), m)
            }));
            says.extend(g.hears.as_ref().map(|m| {
                let holds = three(m.holds * 1e12);
                let says = match m.end {
                    None => say!("Listens as {}: ends nothing, holds {holds} pF.", m.model),
                    Some(e) => say!("Listens as {}: ends the line with {} ohms, holds {holds} pF.", m.model, three(e)),
                };
                because(says, m)
            }));
            Group {
                title: g.bus.needs().name.to_owned(),
                nets: Said::join(nets, ", "),
                says,
                now: [&g.sends, &g.hears].into_iter().flatten().map(|m| m.model.clone()).collect(),
                pins: g.pins.iter().map(|p| format!("{part}.{}", advisor.roles.pad(p.1).number)).collect(),
                choices: g.choices.clone(),
            }
        };
        let file = models.file_of(c.part).map(|(found, component, fit)| {
                        let file = found.path.file_name().unwrap_or_default().to_string_lossy();
            let chip = component.name.clone();
            let says = match fit.why {
                Why::Said => say!("{chip} in {file}, as you said."),
                Why::Name => say!("{chip} in {file}, found by its name."),
                Why::Pins => say!("{chip} in {file}, found by its pins."),
            };
            (chip, says)

        });
        Chip {
            name: c.names.first().cloned().unwrap_or_default(),
            order: c.names.iter().rev().filter_map(|n| n.split_whitespace().next()).find(|n| sheet::is_order(n)).map(str::to_owned),
            is_usual: models.choices.parts.get(&part) == Some(&Takes::Usual),
            groups: c.groups.iter().map(group).collect(),
            part,
            file,
        }
    };
    let chips = models.chips(advisor, board).into_iter().map(one).collect();
    Found { chips, corner: models.choices.corner, problems: models.problems.clone() }
}

/// Whether this is a file with signal models, which only a look into an archive tells.
pub(crate) fn is_model(path: &Path) -> bool {
    match path.extension().map(|e| e.to_ascii_lowercase()) {
        Some(e) if e == "ibs" => true,
        Some(e) if e == "zip" => ecad_ibis::is_inside(path),
        _ => false,
    }
}

impl Page {
    pub fn show(&mut self, ui: &mut Ui, at: Area, y: &mut f32) -> Option<Pressed> {
        let mut pressed = None;
        let Some(found) = self.found.take() else {
            head(ui, at, y, say!("Chips, by their makers"), say!("Working…"));
            return None;
        };
        let known = found.chips.iter().filter(|c| c.file.is_some()).count();
        let count = match found.chips.len() {
            0 => say!("none"),
            all => say!("{known} of {all}"),
        };
        head(ui, at, y, say!("Chips, by their makers"), &count);
        if known < found.chips.len() {
            let words = say!("Many makers give out a signal model (IBIS) of a chip. With it, edges and eyes are those of the real chip and not only usual ones.");
            says(ui, at, y, &words, theme::QUIET);
        }
        for words in &found.problems {
            says(ui, at, y, words, theme::WARNING);
        }
        let all = found.chips.len();
        let shown = if all <= FEW + 1 || self.is_whole { all } else { FEW };
        for c in &found.chips[..shown] {
            let is_open = self.open.as_ref() == Some(&c.part);
            let (mut inner, clicked) = row(ui, at, y, theme::ROW, ("chip model", &c.part));
            ui.icon(inner.cut_left(16.0), if is_open { Icon::Below } else { Icon::After }, 14.0, theme::QUIET);
            let (value, color) = if c.file.is_some() { (say!("From its maker"), theme::TEXT) } else { (say!("Usual values"), theme::QUIET) };
            let used = ui.text(inner, Side::Right, value, text(theme::BODY, color));
            inner.cut_right(used + 8.0);
            ui.text(inner, Side::Left, &format!("{}  {}", c.part, c.name), text(theme::BODY, theme::TEXT));
            if clicked {
                self.open = (!is_open).then(|| c.part.clone());
                self.setting = None;
            }
            if is_open {
                pressed = self.chip(ui, at, y, c).or(pressed);
            }
        }
        if shown < all {
            let (inner, clicked) = row(ui, at, y, theme::ROW, "more chip models");
            ui.text(inner, Side::Left, say!("{} more", all - shown), text(theme::SMALL, theme::QUIET));
            self.is_whole |= clicked;
        }
        if known > 0 {
            // Makers measure a slow and hot chip, a usual one, and a fast and cold one.
            let mut place = Area::new(at.x, *y, at.w, theme::BUTTON).inset(14.0, 0.0);
            *y += theme::BUTTON + 7.0;
            ui.text(place.cut_left(80.0), Side::Left, say!("Take chips as"), text(theme::BODY, theme::TEXT));
            let all = SPEEDS.map(|c| (match c {
                Corner::Typical => say!("Usual"),
                Corner::Slow => say!("Slow"),
                Corner::Fast => say!("Fast"),
            }, c));
            pressed = ui.one_of("chips are", place, &all, found.corner).filter(|c| *c != found.corner).map(Pressed::Speed).or(pressed);
        }
        self.found = Some(found);
        pressed
    }

    fn chip(&mut self, ui: &mut Ui, at: Area, y: &mut f32, c: &Chip) -> Option<Pressed> {
        let mut pressed = None;
        let mut buttons = |ui: &mut Ui, y: &mut f32, all: Vec<(Said, Pressed)>| {
            let mut place = Area::new(at.x, *y, at.w, theme::BUTTON).inset(14.0, 0.0);
            *y += theme::BUTTON + 7.0;
            let w = (place.w - 4.0 * (all.len() - 1) as f32) / all.len() as f32;
            for (label, then) in all {
                if ui.side_button(&format!("model {} {}", label.english(), c.part), place.cut_left(w), label) {
                    pressed = Some(then);
                }
                place.cut_left(4.0);
            }
        };
        let part = || c.part.clone();
        let Some((_, file)) = &c.file else {
            let awaited = self.coming.as_ref().filter(|w| w.part == c.part);
            let words = match (awaited, c.is_usual) {
                (Some(w), _) => say!("Save the model of {}, and it is taken by itself.", w.order),
                (None, true) => say!("You said that usual values do for it."),
                (None, false) => say!("No file for it lies beside the board. How strong and steep it is, is only what is usual."),
            };
            says(ui, at, y, &words, theme::TEXT);
            let mut all = Vec::new();
            if c.is_usual {
                all.push((say!("Look for files again"), Pressed::Again(part())));
            } else if let Some(order) = &c.order {
                all.push((say!("Find it at its maker"), Pressed::Get(part(), order.clone())));
            }
            all.push((say!("Take a file…"), Pressed::Choose(part())));
            buttons(ui, y, all);
            return pressed;
        };
        says(ui, at, y, file, better());
        buttons(ui, y, vec![(say!("Take a file…"), Pressed::Choose(part())), (say!("Usual values"), Pressed::Usual(part()))]);
        for (i, g) in c.groups.iter().enumerate() {
            let is_set = self.setting.as_ref().is_some_and(|s| s.0 == c.part && s.1 == i);
            let has_choice = g.choices.len() > 1;
            let (mut inner, clicked) = row(ui, at, y, theme::ROW, ("chip pins", &c.part, i));
            let used = ui.text(inner, Side::Left, &g.title, text(theme::BODY, theme::TEXT).medium());
            inner.cut_left(used + 8.0);
            if has_choice {
                let icon = if is_set { Icon::Below } else { Icon::After };
                ui.icon(inner.cut_right(16.0), icon, 14.0, theme::QUIET);
            }
            ui.text(inner, Side::Left, &g.nets, text(theme::SMALL, theme::QUIET));
            if g.says.is_empty() {
                says(ui, at, y, say!("Nothing in the file is like this line, so usual values."), theme::QUIET);
            }
            for words in &g.says {
                says(ui, at, y, words, theme::TEXT);
            }
            if clicked && has_choice {
                self.setting = (!is_set).then(|| (part(), i, false));
            }
            if !is_set {
                continue;
            }
            says(ui, at, y, say!("What these pins are set to in your program or by their mode registers:"), theme::QUIET);
            let all = g.choices.len();
            let is_whole = self.setting.as_ref().is_some_and(|s| s.2);
            let shown = if all <= 2 * FEW || is_whole { all } else { 2 * FEW };
            for (model, words) in &g.choices[..shown] {
                let is_now = g.now.contains(model);
                let words = if words.is_empty() { model.clone() } else { format!("{model}  {words}") };
                let (inner, clicked) = row(ui, at, y, theme::ROW, ("pin model", &c.part, i, model));
                let style = text(theme::BODY, if is_now { theme::TEXT } else { theme::QUIET });
                ui.text(inner, Side::Left, &words, if is_now { style.medium() } else { style });
                if clicked {
                    pressed = Some(Pressed::Set(g.pins.clone(), model.clone()));
                }
            }
            if shown < all {
                let (inner, clicked) = row(ui, at, y, theme::ROW, ("more pin models", &c.part, i));
                ui.text(inner, Side::Left, say!("{} more", all - shown), text(theme::SMALL, theme::QUIET));
                if clicked && let Some(s) = &mut self.setting {
                    s.2 = true;
                }
            }
        }
        pressed
    }

    /// Looks in a folder until the file is there, or another one is wanted.
    fn wait_for(&mut self, part: String, order: String, folder: PathBuf, wake: &Wake) {
        let (send, files) = channel();
        let (wake, mut wait) = (wake.clone(), Awaited::of(&order, folder, &["ibs", "zip"]));
        self.coming = Some(Coming { part, order, files });
        std::thread::spawn(move || {
            // An empty path only asks whether somebody still waits.
            while send.send(PathBuf::new()).is_ok() {
                for file in wait.look() {
                    // Other archives that somebody saves are none of our business.
                    if is_model(&file) && send.send(file).is_ok() {
                        wake();
                    }
                }
                std::thread::sleep(LOOK);
            }
        });
    }
}

impl App {
    /// The board that is open, if it lies on the disk.
    fn board_file(&self) -> Option<PathBuf> {
        let doc = self.doc.as_ref().filter(|d| !d.is_schematic())?;
        Some(doc.path.clone()).filter(|p| p.is_file())
    }

    pub(crate) fn model_pressed(&mut self, pressed: Pressed) {
        let Some(board) = self.board_file() else {
            return self.tell(say!("Save the board first: what you choose is kept beside it"), true);
        };
        match pressed {
            Pressed::Get(part, order) => {
                self.requests.push(Request::Show(sheet::model_page(&order).into()));
                match self.downloads.clone().or_else(sheet::downloads) {
                    Some(folder) => self.signals.models.wait_for(part, order, folder, &self.wake),
                    None => self.tell(say!("Save the model of {order} and drop it here"), false),
                }
            }
            Pressed::Choose(part) => {
                self.signals.models.asks = Some(part);
                self.requests.push(Request::ChooseSignalModel(board.parent().map(Path::to_owned)));
            }
            Pressed::Usual(part) => self.choose_models(|c| {
                c.forget(&part);
                c.parts.insert(part, Takes::Usual);
                Ok(())
            }),
            Pressed::Again(part) => self.choose_models(|c| {
                c.forget(&part);
                Ok(())
            }),
            Pressed::Set(pins, model) => self.choose_models(|c| {
                c.pins.extend(pins.into_iter().map(|p| (p, model.clone())));
                Ok(())
            }),
            Pressed::Speed(corner) => self.choose_models(|c| {
                c.corner = corner;
                Ok(())
            }),
        }
    }

    /// Changes what is written beside the board, and looks at the signals again.
    fn choose_models(&mut self, change: impl FnOnce(&mut Choices) -> Result<(), String>) {
        let Some(board) = self.board_file() else { return };
        let done = Choices::load(&board).and_then(|mut c| {
            change(&mut c)?;
            c.save(&board)
        });
        match done {
            Ok(()) => self.signals.again(),
            Err(e) => self.tell(e, true),
        }
    }

    /// Takes a file that was saved while somebody waited for it.
    pub(crate) fn look_for_models(&mut self) {
        let Some(coming) = &self.signals.models.coming else { return };
        let Some(file) = coming.files.try_iter().find(|f| !f.as_os_str().is_empty()) else { return };
        self.signals.models.asks = Some(coming.part.clone());
        self.signals.models.coming = None;
        self.take_signal_model(&file);
    }

    /// Takes a file of a chip maker: into the folder `ibis` beside the board, and for the chip that it was chosen for.
    pub fn take_signal_model(&mut self, file: &Path) {
        let part = self.signals.models.asks.take();
        let name = file.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let Some(board) = self.board_file() else {
            return self.tell(say!("Open a saved board first: signal models are kept beside it"), true);
        };
        match ecad_ibis::open(file) {
            Err(e) => return self.tell(say!("{name} cannot be read: {e}"), true),
            Ok(o) if o.files.is_empty() => return self.tell(say!("{name} has no signal model in it"), true),
            Ok(_) => {}
        }
        let folder = board.parent().unwrap_or(Path::new("."));
        let mut own = file.to_owned();
        let is_inside = file.canonicalize().ok().zip(folder.canonicalize().ok()).is_some_and(|(f, d)| f.starts_with(d));
        if !is_inside {
            let to = folder.join("ibis");
            own = to.join(&name);
            // One that has the same name and says something else stays, and the new one gets a number.
            let is_same = |a: &Path| std::fs::read(a).ok().zip(std::fs::read(file).ok()).is_some_and(|(a, b)| a == b);
            for n in 2.. {
                if !own.exists() || is_same(&own) {
                    break;
                }
                own = to.join(format!("{n}-{name}"));
            }
            if let Err(e) = std::fs::create_dir_all(&to).and_then(|()| std::fs::copy(file, &own)) {
                return self.tell(say!("{name} cannot be kept beside the board: {e}"), true);
            }
        }
        if !self.signals.open {
            self.signals_or_not();
        }
        self.signals.models.open.clone_from(&part);
        match part {
            Some(part) => self.choose_models(|c| c.take(&board, &part, &own.to_string_lossy(), "")),
            None => self.signals.again(),
        }
        self.tell(say!("{name} is kept beside the board"), false);
    }

    /// Which chips have a file of their maker, once that is known: the reference, and the chip in the file.
    pub fn models_found(&self) -> Option<Vec<(&str, Option<&str>)>> {
        let found = self.signals.models.found.as_ref()?;
        Some(found.chips.iter().map(|c| (&*c.part, c.file.as_ref().map(|f| &*f.0))).collect())
    }

    /// Sets chips to `usual`, `slow` or `fast`, as the page does.
    pub fn take_chips_as(&mut self, word: &str) {
        if let Some(corner) = corner_of(word) {
            self.model_pressed(Pressed::Speed(corner));
        }
    }

    pub fn chips_are(&self) -> Option<&'static str> {
        self.signals.models.found.as_ref().map(|f| word_of(f.corner))
    }
}
