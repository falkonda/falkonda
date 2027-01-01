//! The parts that a person added: their own ones, and packs from others. Packs can be loaded whole
//! for work without a network, and taken away. The own ones can be made into a pack for others.

use ecad_say::{Said, Say, say};
use crate::add_parts::is_address;
use crate::app::{App, Request};
use crate::give::{self, Given, Giving};
use crate::icons::Icon;
use crate::input::Key;
use crate::line::Line;
use crate::theme::{self, Color};
use crate::ui::{Area, Side, Ui, id, text};
use crate::unread::unwritten;
use ecad_library::outside::{Added, Outside};
use ecad_library::pack::{About, PackedLibrary};
use ecad_parts::Shared;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};

const WIDE: f32 = 600.0;
const ROW: f32 = 52.0;
const LINE: f32 = 18.0;
const GAP: f32 = 8.0;
/// The room for the names of fields.
const NAMES: f32 = 110.0;

/// What others may do with parts, in plain words.
const LICENCES: [(&str, Said); 3] = [
    ("CC0-1.0", say!("Anything. They need not even name me")),
    ("CC-BY-4.0", say!("Anything, as long as they name me")),
    ("CC-BY-SA-4.0", say!("The same, and what they change stays open for all")),
];

enum News {
    /// Symbols and footprints of one's own.
    Counted(Result<(usize, usize), Said>),
    /// All of the pack at this address is here, or why not.
    Loaded(String, Result<(), String>),
    Shared(Result<Shared, String>),
    /// A pack as libraries in this folder.
    Files(String, std::io::Result<PathBuf>),
    /// Some work ended without an answer. It could have been any.
    Lost,
    Given(Given),
}

struct Row {
    added: Added,
    says: Said,
    /// All bytes, and those that are on this computer.
    size: (usize, usize),
    is_loading: bool,
    /// It goes once the window closes. Until then it can be brought back.
    is_out: bool,
    why: Option<Said>,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Field {
    Address,
    Name,
    By,
    /// Who makes the part that is given to everyone, its data sheet and what it is.
    Maker,
    Sheet,
    What,
}

impl Field {
    fn name(self) -> Said {
        match self {
            Field::Address => say!("pack address"),
            Field::Name => say!("pack name"),
            Field::By => say!("pack by"),
            Field::Maker => say!("part maker"),
            Field::Sheet => say!("part sheet"),
            Field::What => say!("part is"),
        }
    }
}

/// A pack that a person makes of their own parts.
struct Sharing {
    /// The own libraries, and whether they go along.
    libraries: Vec<(String, bool)>,
    name: String,
    by: String,
    licence: Option<usize>,
    is_busy: bool,
    made: Option<Shared>,
    why: Option<Said>,
}

/// The window while it is open.
pub(crate) struct Packs {
    rows: Vec<Row>,
    wrong: Vec<String>,
    /// The libraries that are shared with others, in words.
    team: String,
    has_team: bool,
    own: Option<Result<(usize, usize), Said>>,
    address: String,
    typing: Option<(Field, Line)>,
    sharing: Option<Sharing>,
    giving: Option<Giving>,
    news: Receiver<News>,
    send: Sender<News>,
    /// How high its contents were.
    tall: f32,
}

enum Pressed {
    Add,
    Fetch,
    Load(usize),
    Files(usize),
    Out(usize, bool),
    Share,
    Give,
    Team,
    /// To write the zip and open the form.
    Form,
    Pack,
    Save,
    Back,
}

fn megabytes(bytes: usize) -> String {
    match bytes as f64 / 1e6 {
        v if v < 0.1 => format!("{:.0} kB", (bytes as f64 / 1e3).max(1.0)),
        v if v < 10.0 => format!("{v:.1} MB"),
        v => format!("{v:.0} MB"),
    }
}

fn row(added: Added) -> Row {
    let many = |all: &[PackedLibrary]| all.iter().map(|l| l.parts.len()).sum::<usize>();
    let about = &added.pack.about;
    let mut says = Vec::new();
    match many(&added.pack.symbols) {
        0 => {}
        n => says.push(say!("{n} part|{n} parts")),
    }
    match many(&added.pack.footprints) {
        0 => {}
        n => says.push(say!("{n} footprint|{n} footprints")),
    }
    says.push(if about.licence.is_empty() {
        say!("no licence is told")
    } else {
        Said::name(about.licence.clone())
    });
    if !about.credits.is_empty() {
        says.push(say!("by {}", about.credits));
    }
    let size = added.size();
    let says = Said::join(says, ", ");
    Row { added, says, size, is_loading: false, is_out: false, why: None }
}

impl Packs {
    pub(crate) fn is_typing(&self) -> bool {
        self.typing.is_some()
    }

    pub(crate) fn line(&mut self) -> Option<&mut Line> {
        self.typing.as_mut().map(|t| &mut t.1)
    }

    fn is_loading(&self) -> bool {
        self.rows.iter().any(|r| r.is_loading)
    }

    /// The text of a field, where it is kept.
    fn kept(&mut self, field: Field) -> Option<&mut String> {
        if let Some(giving) = &mut self.giving {
            return match field {
                Field::Maker => Some(&mut giving.gift.maker),
                Field::Sheet => Some(&mut giving.gift.sheet),
                Field::What => Some(&mut giving.gift.description),
                _ => None,
            };
        }
        match (field, &mut self.sharing) {
            (Field::Address, _) => Some(&mut self.address),
            (Field::Name, Some(s)) => Some(&mut s.name),
            (Field::By, Some(s)) => Some(&mut s.by),
            _ => None,
        }
    }

    fn settle(&mut self) {
        if let Some((field, line)) = self.typing.take()
            && let Some(kept) = self.kept(field)
        {
            line.text().trim().clone_into(kept);
        }
    }

    fn begin(&mut self, field: Field) {
        self.settle();
        let now = self.kept(field).map(|k| k.clone()).unwrap_or_default();
        self.typing = Some((field, Line::new(now)));
    }

    /// Takes the keys. Gives whether the window closes, and what Enter in a field does.
    fn hear(&mut self, ui: &mut Ui) -> (bool, Option<Pressed>) {
        let typed = std::mem::take(&mut ui.input.text);
        if let Some((_, line)) = self.typing.as_mut().filter(|_| !typed.is_empty()) {
            line.insert(&typed);
        }
        let (mut close, mut pressed) = (false, None);
        for key in std::mem::take(&mut ui.input.keys) {
            let field = self.typing.as_ref().map(|t| t.0);
            match (key, field) {
                (Key::Escape, Some(_)) => self.typing = None,
                (Key::Escape, None) if self.sharing.is_some() || self.giving.is_some() => pressed = Some(Pressed::Back),
                (Key::Escape | Key::Enter, None) => close = true,
                (Key::Enter, Some(Field::Address)) => {
                    self.settle();
                    pressed = Some(Pressed::Fetch);
                }
                (Key::Tab, Some(Field::Name)) => self.begin(Field::By),
                (Key::Tab, Some(Field::Maker)) => self.begin(Field::Sheet),
                (Key::Tab, Some(Field::Sheet)) => self.begin(Field::What),
                (Key::Enter | Key::Tab, Some(_)) => self.settle(),
                (key, Some(_)) => {
                    let mods = ui.input.mods;
                    if let Some(line) = self.line() {
                        line.key(key, mods);
                    }
                }
                _ => {}
            }
        }
        (close, pressed)
    }

    /// A field to type in. `hint` stands there while it is empty.
    fn field(&mut self, ui: &mut Ui, area: Area, field: Field, hint: impl Say) {
        let r = ui.sense(id(field.name()), area);
        let is_now = self.typing.as_ref().is_some_and(|t| t.0 == field);
        let edge = if is_now { ui.light } else { theme::CONTROL };
        ui.frame(area, theme::SMALL_RADIUS, theme::FIELD, edge);
        let inner = area.inset(10.0, 0.0);
        let style = text(theme::BODY, theme::TEXT);
        if let Some((_, line)) = self.typing.as_mut().filter(|_| is_now) {
            ui.typed(id(("pack typed", field)), inner, line, 20.0, style);
            // A click elsewhere is an answer, too.
            if ui.input.pressed.is_some() && !r.hovered {
                self.settle();
            }
            return;
        }
        let kept = self.kept(field).map(|k| k.clone()).unwrap_or_default();
        match kept.is_empty() {
            true => ui.text(inner, Side::Left, hint, text(theme::BODY, theme::QUIET)),
            false => ui.text(inner, Side::Left, &kept, style),
        };
        if r.clicked {
            self.begin(field);
        }
    }

    /// All that is there, in a list. Gives its height.
    fn list(&mut self, ui: &mut Ui, at: Area, pressed: &mut Option<Pressed>) -> f32 {
        let (body, small) = (text(theme::BODY, theme::TEXT), text(theme::SMALL, theme::QUIET));
        let mut rest = Area { h: 1e6, ..at };
        ui.text(rest.cut_top(22.0), Side::Left, say!("Your own"), body.semibold());
        let mut line = rest.cut_top(theme::BUTTON + 4.0).inset(0.0, 2.0);
        let has_own = matches!(self.own, Some(Ok((s, f))) if s + f > 0);
        if has_own {
            if ui.side_button("share parts", line.cut_right(118.0), say!("Share them…")) {
                *pressed = Some(Pressed::Share);
            }
            line.cut_right(GAP);
            if ui.side_button("give a part", line.cut_right(150.0), say!("Give to everyone…")) {
                *pressed = Some(Pressed::Give);
            }
            line.cut_right(GAP);
        }
        if ui.side_button("add parts", line.cut_right(100.0), say!("Add files…")) {
            *pressed = Some(Pressed::Add);
        }
        line.cut_right(GAP);
        let words = match &self.own {
            None => say!("Counting them"),
            Some(Err(why)) => why.clone().into(),
            Some(Ok((0, 0))) => say!("None yet. Take files from a maker, or drop them here"),
            Some(Ok((s, f))) => say!("{} and {}", say!("{} part|{} parts", *s), say!("{} footprint|{} footprints", *f)),
        };
        ui.text(line, Side::Left, &words, text(theme::BODY, theme::QUIET));

        rest.cut_top(14.0);
        ui.text(rest.cut_top(22.0), Side::Left, say!("Shared with your team"), body.semibold());
        let mut line = rest.cut_top(theme::BUTTON + 4.0).inset(0.0, 2.0);
        let label = if self.has_team { say!("Open…") } else { say!("Share with a team…") };
        if ui.side_button("open team", line.cut_right(150.0), label) {
            *pressed = Some(Pressed::Team);
        }
        line.cut_right(GAP);
        ui.text(line, Side::Left, &self.team, text(theme::BODY, theme::QUIET));

        rest.cut_top(14.0);
        ui.text(rest.cut_top(22.0), Side::Left, say!("Packs from others"), body.semibold());
        if self.rows.is_empty() {
            let words =
                say!("None yet. A pack brings many parts at once, from a friend, a team or a website.");
            let h = ui.paragraph(rest, words, LINE, small);
            rest.cut_top(h + GAP);
        }
        for (i, r) in self.rows.iter().enumerate() {
            let mut line = rest.cut_top(ROW).inset(0.0, 6.0);
            ui.fill(Area { h: 1.0, y: line.y - 6.0, ..line }, 0.0, theme::PANEL_EDGE);
            let about = &r.added.pack.about;
            let (all, here) = r.size;
            if r.is_out {
                let back = line.cut_right(110.0).inset(0.0, 5.0);
                if ui.side_button(&format!("bring pack back {i}"), back, say!("Bring it back")) {
                    *pressed = Some(Pressed::Out(i, false));
                }
                line.cut_right(GAP);
                let quiet = text(theme::BODY, theme::QUIET);
                ui.text(line.cut_top(20.0), Side::Left, &about.name, quiet);
                ui.text(line, Side::Left, say!("Goes when this window closes"), small);
                continue;
            }
            let bin = line.cut_right(30.0).inset(0.0, 5.0);
            if ui.icon_button(&format!("remove pack {i}"), bin, Icon::Delete, false) {
                *pressed = Some(Pressed::Out(i, true));
            }
            line.cut_right(GAP);
            if !r.is_loading && ui.side_button(&format!("unpack {i}"), line.cut_right(84.0).inset(0.0, 5.0), say!("As files")) {
                *pressed = Some(Pressed::Files(i));
            }
            line.cut_right(GAP);
            let side = line.cut_right(130.0);
            if r.is_loading {
                let words = say!("{} of {}", megabytes(here), megabytes(all));
                ui.text(side, Side::Right, &words, small);
            } else if here < all {
                let label = say!("Load all, {}", megabytes(all - here));
                if ui.side_button(&format!("load pack {i}"), side.inset(0.0, 5.0), &label) {
                    *pressed = Some(Pressed::Load(i));
                }
            } else {
                ui.text(side, Side::Right, say!("Works offline"), small);
            }
            line.cut_right(12.0);
            ui.text(line.cut_top(20.0), Side::Left, &about.name, body.medium());
            match &r.why {
                Some(why) => ui.text(line, Side::Left, why, text(theme::SMALL, theme::WARNING)),
                None => ui.text(line, Side::Left, &r.says, small),
            };
        }
        for why in &self.wrong {
            let h = ui.paragraph(rest, why, LINE, text(theme::SMALL, theme::WARNING));
            rest.cut_top(h + GAP);
        }
        let mut line = rest.cut_top(theme::BUTTON + 6.0).inset(0.0, 3.0);
        let button = line.cut_right(100.0);
        line.cut_right(GAP);
        self.field(ui, line, Field::Address, "Address of a pack: https://…");
        if ui.side_button("fetch pack", button, say!("Add")) {
            self.settle();
            *pressed = Some(Pressed::Fetch);
        }
        rest.cut_top(4.0);
        let words = say!("A pack that came as a file is dropped here. Of one with an address, a part is loaded when you take it. Load all of it to work without a network.");
        let h = ui.paragraph(rest, words, LINE, small);
        rest.cut_top(h);
        rest.y - at.y
    }

    /// A part for everyone: which one, what has to be known about it, and what is wrong with it.
    fn give(&mut self, ui: &mut Ui, at: Area) -> (f32, Option<String>) {
        let (body, small) = (text(theme::BODY, theme::TEXT), text(theme::SMALL, theme::QUIET));
        let mut rest = Area { h: 1e6, ..at };
        let is_empty = self.giving.as_ref().is_none_or(|g| g.parts.is_empty());
        let words = match is_empty {
            true => say!("You have no parts of your own yet. Make one from a data sheet, or add files. Then it can go to everyone."),
            false => say!("Everybody who uses Falkonda can find your part then. A program and a person look at it first. You need a free account at GitHub."),
        };
        let h = ui.paragraph(rest, words, LINE, small);
        rest.cut_top(h + 10.0);
        if is_empty {
            return (rest.y - at.y, None);
        }
        let go = self.giving.as_ref().and_then(|g| g.list(ui, &mut rest));
        rest.cut_top(10.0);
        for (field, name, hint) in [
            (Field::Maker, say!("Maker"), say!("Such as Texas Instruments")),
            (Field::Sheet, say!("Data sheet"), say!("Its address: https://…")),
            (Field::What, say!("What it is"), say!("Such as Step-down converter, 3 A, SOT-23-6")),
        ] {
            let mut line = rest.cut_top(theme::BUTTON);
            rest.cut_top(GAP);
            ui.text(line.cut_left(NAMES), Side::Left, name, body);
            self.field(ui, line, field, hint);
        }
        rest.cut_top(4.0);
        if let Some(giving) = &self.giving {
            giving.findings(ui, &mut rest);
        }
        let words = say!("Give only what you drew yourself, or made with Falkonda. Files from part sites and makers may not be handed on.");
        let h = ui.paragraph(rest, words, LINE, small);
        rest.cut_top(h);
        (rest.y - at.y, go)
    }

    /// The questions before a pack is made, and then what is in it. Gives the height.
    fn share(&mut self, ui: &mut Ui, at: Area) -> f32 {
        let (body, small) = (text(theme::BODY, theme::TEXT), text(theme::SMALL, theme::QUIET));
        let mut rest = Area { h: 1e6, ..at };
        let Some(sharing) = &mut self.sharing else { return 0.0 };
        if let Some(made) = &sharing.made {
            let mut all = vec![say!("{} part|{} parts", made.symbols), say!("{} footprint|{} footprints", made.footprints)];
            if made.models > 0 {
                all.push(say!("{} 3D model|{} 3D models", made.models));
            }
            all.push(megabytes(made.bytes.len()).into());
            let words = say!("{}: {}", sharing.name, Said::join(all, ", "));
            let h = ui.paragraph(rest, &words, 20.0, body.medium());
            rest.cut_top(h + 10.0);
            if made.notes.is_empty() {
                ui.text(rest.cut_top(20.0), Side::Left, say!("Everything is in it."), small);
            } else {
                ui.text(
                    rest.cut_top(22.0),
                    Side::Left,
                    say!("What others get in another way"),
                    body.semibold(),
                );
            }
            for note in &made.notes {
                let h = ui.paragraph(rest, note, LINE, small);
                rest.cut_top(h + 5.0);
            }
            rest.cut_top(6.0);
            let words = say!("Send the file to others: they drop it on this program. Or put it on a website: then they only need its address.");
            let h = ui.paragraph(rest, words, LINE, small);
            rest.cut_top(h);
            return rest.y - at.y;
        }
        let words =
            say!("Your parts become one file, with their 3D models inside and no path of this computer.");
        let h = ui.paragraph(rest, words, LINE, small);
        rest.cut_top(h + 12.0);
        if sharing.libraries.len() > 1 {
            for (name, is_in) in &mut sharing.libraries {
                let line = rest.cut_top(26.0);
                if ui.check(&format!("share {name}"), line, &name.replace('_', " "), *is_in) {
                    *is_in = !*is_in;
                }
            }
            rest.cut_top(10.0);
        }
        for (field, name, hint) in [
            (Field::Name, say!("Name"), say!("How others find it in their list")),
            (Field::By, say!("Made by"), say!("Who others thank for it")),
        ] {
            let mut line = rest.cut_top(theme::BUTTON);
            rest.cut_top(GAP);
            ui.text(line.cut_left(NAMES), Side::Left, name, body);
            self.field(ui, line, field, hint);
        }
        rest.cut_top(6.0);
        ui.text(rest.cut_top(24.0), Side::Left, say!("What others may do with them"), body.semibold());
        let Some(sharing) = &mut self.sharing else { return 0.0 };
        for (i, (name, says)) in LICENCES.iter().enumerate() {
            let mut line = rest.cut_top(28.0);
            ui.text(line.cut_right(110.0), Side::Right, name, small);
            if ui.check(&format!("licence {name}"), line, says, sharing.licence == Some(i)) {
                sharing.licence = Some(i);
            }
        }
        rest.cut_top(6.0);
        let words = say!("Share only what is yours to give. Files that you took from a maker or a website often have rules of their own.");
        let h = ui.paragraph(rest, words, LINE, small);
        rest.cut_top(h);
        if let Some(why) = &sharing.why {
            rest.cut_top(GAP);
            let h = ui.paragraph(rest, why, LINE, text(theme::SMALL, theme::ERROR));
            rest.cut_top(h);
        }
        rest.y - at.y
    }

    /// What has to be answered before a pack can be made.
    fn lacks(&self) -> Option<Said> {
        let s = self.sharing.as_ref()?;
        let now = |field, kept| match &self.typing {
            Some((f, line)) if *f == field => line.text().trim(),
            _ => kept,
        };
        let name = now(Field::Name, s.name.as_str());
        if name.is_empty() {
            return Some(say!("Give it a name"));
        }
        if !s.libraries.iter().any(|l| l.1) {
            return Some(say!("Tick what goes along"));
        }
        match s.licence {
            None => Some(say!("Say what others may do")),
            // All but the first one ask for a name.
            Some(i) if i > 0 && now(Field::By, s.by.as_str()).is_empty() => {
                Some(say!("Say who made them"))
            }
            Some(_) => None,
        }
    }
}

impl App {
    fn packs_folder(&self) -> Option<Outside> {
        self.own_parts().map(|s| Outside::in_own(s.folder()))
    }

    /// Opens the list of all that was added.
    pub(crate) fn open_packs(&mut self) {
        self.palette = None;
        self.chooser = None;
        self.prefs_open = false;
        let (send, news) = channel();
        self.packs = Some(Packs {
            rows: Vec::new(),
            wrong: Vec::new(),
            team: App::shared_in_words(&self.crew.teams).into(),
            has_team: !self.crew.teams.is_empty(),
            own: None,
            address: String::new(),
            typing: None,
            sharing: None,
            giving: None,
            news,
            send,
            tall: 300.0,
        });
        self.read_packs();
    }

    /// Reads what there is, at first and after a change.
    pub(crate) fn read_packs(&mut self) {
        let (folder, store) = (self.packs_folder(), self.own_parts());
        let Some(packs) = &mut self.packs else { return };
        let (all, wrong) = folder.map(|f| f.all()).unwrap_or_default();
        let old = std::mem::take(&mut packs.rows);
        packs.rows = all.into_iter().map(row).collect();
        for r in &mut packs.rows {
            if let Some(o) = old.iter().find(|o| o.added.address == r.added.address) {
                (r.is_loading, r.is_out) = (o.is_loading, o.is_out);
            }
        }
        packs.wrong = wrong;
        let Some(store) = store else {
            packs.own = Some(Err(say!("No folder for your own parts was found")));
            return;
        };
        self.in_background(move || News::Counted(store.count_parts().map_err(|e| e.to_string()).map_err(Said::from)));
    }

    fn in_background(&self, work: impl FnOnce() -> News + Send + 'static) {
        let Some(packs) = &self.packs else { return };
        let (send, wake) = (packs.send.clone(), self.wake.clone());
        self.compute.pool.spawn(move || {
            // This page holds an end of the channel itself, so it would not notice.
            let done = std::panic::catch_unwind(std::panic::AssertUnwindSafe(work));
            if send.send(done.unwrap_or(News::Lost)).is_ok() {
                wake();
            }
        });
    }

    pub(crate) fn time_to_read_packs(&self) -> Option<f64> {
        self.packs.as_ref().filter(|p| p.is_loading()).map(|_| 0.3)
    }

    /// The parts that a person added, as this window tells them: each pack with what is in it.
    pub fn shown_packs(&self) -> Option<Vec<(&str, &str)>> {
        let rows = self.packs.as_ref()?.rows.iter().filter(|r| !r.is_out);
        Some(rows.map(|r| (&*r.added.pack.about.name, r.says.english())).collect())
    }

    /// Where a button of a window is, by its name, in pixels.
    pub fn place_of_button(&self, name: &str) -> Option<[f64; 2]> {
        let all = [id(name), id(("main", name)), id(("check", name)), id(("start line", name))];
        let area = all.into_iter().find_map(|i| self.ui.place(i))?;
        let middle = [area.x + area.w / 2.0, area.y + area.h / 2.0];
        Some(middle.map(|v| f64::from(v * self.ui.scale)))
    }

    /// Whether this window still counts, loads or packs something.
    pub fn is_busy_with_packs(&self) -> bool {
        let is_busy = |p: &Packs| {
            let gives = p.giving.as_ref().is_some_and(Giving::is_looking);
            gives || p.own.is_none() || p.is_loading() || p.sharing.as_ref().is_some_and(|s| s.is_busy)
        };
        self.packs.as_ref().is_some_and(is_busy)
    }

    /// What others would get of the parts that were just packed, and what is told about it.
    pub fn packed(&self) -> Option<(usize, &[String])> {
        let made = self.packs.as_ref()?.sharing.as_ref()?.made.as_ref()?;
        Some((made.symbols, &made.notes))
    }

    /// Takes what has become of the work.
    fn hear_packs(&mut self) {
        let Some(packs) = &mut self.packs else { return };
        let (mut said, mut form) = (None, None);
        for news in packs.news.try_iter() {
            match news {
                News::Given(Given::Checked(gift, found)) => {
                    if let Some(g) = &mut packs.giving {
                        g.take(gift, found.map_err(Said::from));
                    }
                }
                News::Given(Given::Ready(result)) => {
                    let Some(g) = &mut packs.giving else { continue };
                    g.is_busy = false;
                    match result {
                        Ok(ready) => form = Some(ready),
                        Err(why) => g.why = Some(say!("The file could not be made: {why}")),
                    }
                }
                News::Counted(all) => packs.own = Some(all),
                News::Loaded(address, result) => {
                    let row = packs.rows.iter_mut().find(|r| r.added.address == address);
                    let Some(row) = row else { continue };
                    row.is_loading = false;
                    row.why = result.err().map(Said::from);
                    if row.why.is_none() {
                        let name = &row.added.pack.about.name;
                        said = Some(say!("{name} works without a network now"));
                    }
                }
                News::Lost => {
                    let fault = || say!("This stopped: {}", crate::parts::FAULT);
                    packs.own.get_or_insert_with(|| Err(fault()));
                    for row in packs.rows.iter_mut().filter(|r| r.is_loading) {
                        (row.is_loading, row.why) = (false, Some(fault()));
                    }
                    if let Some(g) = &mut packs.giving {
                        g.lose(fault());
                    }
                    if let Some(s) = packs.sharing.as_mut().filter(|s| s.is_busy) {
                        (s.is_busy, s.why) = (false, Some(fault()));
                    }
                }
                News::Files(address, result) => {
                    let Some(row) = packs.rows.iter_mut().find(|r| r.added.address == address) else { continue };
                    row.is_loading = false;
                    match result {
                        Ok(folder) => {
                            said = Some(say!("{} lies there as libraries of KiCad, a file for each footprint", folder.display()));
                            self.requests.push(Request::Show(folder));
                        }
                        Err(e) => row.why = Some(unwritten(&e)),
                    }
                }
                News::Shared(result) => {
                    let Some(s) = &mut packs.sharing else { continue };
                    s.is_busy = false;
                    match result {
                        Ok(made) if made.symbols + made.footprints == 0 => {
                            s.why = Some(say!("There are no parts in it"));
                        }
                        Ok(made) => s.made = Some(made),
                        Err(why) => s.why = Some(why.into()),
                    }
                }
            }
        }
        for row in packs.rows.iter_mut().filter(|r| r.is_loading || r.size.1 < r.size.0) {
            row.size = row.added.size();
        }
        if let Some(words) = said {
            self.tell(words, false);
        }
        if let Some((zip, page)) = form {
            self.shelves.forget();
            self.open_form(&zip, page);
        }
        // What was typed is checked once it stands.
        let store = self.own_parts();
        let asks = self.packs.as_mut().filter(|p| p.typing.is_none()).and_then(|p| p.giving.as_mut());
        if let (Some(gift), Some(store)) = (asks.and_then(Giving::asks), store) {
            self.in_background(move || News::Given(give::check(&store, gift)));
        }
    }

    /// Opens the page to give an own part to everyone.
    pub(crate) fn open_giving(&mut self) {
        self.open_packs();
        self.press_in_packs(Pressed::Give);
    }

    /// Whether the part that is chosen can go to everyone, and what was found.
    pub fn can_give(&self) -> Option<bool> {
        Some(self.packs.as_ref()?.giving.as_ref()?.is_good())
    }

    /// What was found about the part to give.
    pub fn wrong_with_gift(&self) -> Vec<Said> {
        self.packs.as_ref().and_then(|p| p.giving.as_ref()).map(Giving::wrong).unwrap_or_default()
    }

    pub(crate) fn show_packs(&mut self, window: Area) {
        self.hear_packs();
        let Some(mut packs) = self.packs.take() else { return };
        self.ui.covered = true;
        self.ui.fill(window, 0.0, Color::hex(0).fade(0.45));
        let (mut close, mut pressed) = packs.hear(&mut self.ui);
        let w = WIDE.min(window.w - 24.0);
        let (head, foot) = (18.0 + 28.0 + 10.0, 16.0 + 30.0 + 18.0);
        let tall = packs.tall.min(window.h - 32.0 - head - foot);
        let h = head + tall + foot;
        let area = Area::new((window.w - w) / 2.0, ((window.h - h) * 0.4).max(8.0), w, h);
        self.ui.panel(area);
        let mut rest = area.inset(24.0, 18.0);
        let title = match &packs.sharing {
            None if packs.giving.is_some() => say!("Give a part to everyone"),
            None => say!("Your parts"),
            Some(s) if s.made.is_some() => say!("Your pack is ready"),
            Some(_) => say!("Share your parts"),
        };
        let style = text(theme::TITLE, theme::TEXT).semibold();
        self.ui.text(rest.cut_top(28.0), Side::Left, title, style);
        rest.cut_top(10.0);
        let place = rest.cut_top(tall);
        rest.cut_top(16.0);
        let mut foot = rest.cut_top(30.0);
        // In line with the buttons above.
        foot.cut_right(8.0);
        let (mut now, mut chosen) = (0.0, None);
        self.ui.scrolled("packs", place, |ui, at| {
            let at = Area { w: at.w - 8.0, ..at };
            now = match packs.sharing.is_some() {
                true => packs.share(ui, at),
                false if packs.giving.is_some() => {
                    let (h, go) = packs.give(ui, at);
                    chosen = go;
                    h
                }
                false => packs.list(ui, at, &mut pressed),
            };
            now
        });
        if (now - packs.tall).abs() > 0.5 {
            packs.tall = now;
            self.ui.moving = true;
        }
        if let (Some(part), Some(store)) = (chosen, self.own_parts()) {
            packs.typing = None;
            if let Some(g) = &mut packs.giving {
                (g.gift, g.why) = (ecad_collection::Gift::of(&store, &part), None);
            }
        }
        match &packs.sharing {
            None if packs.giving.is_some() => {
                let button = foot.cut_right(170.0);
                let giving = packs.giving.as_ref();
                if giving.is_some_and(|g| g.is_busy) {
                    self.ui.text(button, Side::Right, say!("Packing…"), text(theme::BODY, theme::QUIET));
                } else if giving.is_some_and(Giving::is_good) && packs.typing.is_none() {
                    if self.ui.main_button(say!("Give it"), button) {
                        pressed = Some(Pressed::Form);
                    }
                }
                if self.ui.side_button("back to packs", foot.cut_left(80.0), say!("Back")) {
                    pressed = Some(Pressed::Back);
                }
            }
            None => close |= self.ui.main_button(say!("Done"), foot.cut_right(80.0)),
            Some(s) => {
                let is_made = s.made.is_some();
                let lacks = packs.lacks();
                let button = foot.cut_right(140.0);
                if s.is_busy {
                    self.ui.text(button, Side::Right, say!("Packing…"), text(theme::BODY, theme::QUIET));
                } else if is_made {
                    if self.ui.main_button(say!("Save the file…"), button) {
                        pressed = Some(Pressed::Save);
                    }
                } else if let Some(words) = lacks {
                    self.ui.text(button, Side::Right, words, text(theme::BODY, theme::QUIET));
                } else if self.ui.main_button(say!("Make the pack"), button) {
                    packs.settle();
                    pressed = Some(Pressed::Pack);
                }
                if self.ui.side_button("back to packs", foot.cut_left(80.0), say!("Back")) {
                    pressed = Some(Pressed::Back);
                }
            }
        }
        self.packs = Some(packs);
        if let Some(pressed) = pressed {
            self.press_in_packs(pressed);
        }
        if close {
            self.close_packs();
        }
    }

    fn press_in_packs(&mut self, pressed: Pressed) {
        let store = self.own_parts();
        let Some(packs) = &mut self.packs else { return };
        match pressed {
            Pressed::Add => self.requests.push(Request::ChooseParts),
            Pressed::Fetch if is_address(&packs.address) => {
                self.adding.fetch(&std::mem::take(&mut packs.address));
            }
            Pressed::Fetch => {
                let words = "Type the address of the pack first. It begins with https://";
                self.tell(words.to_owned(), true);
            }
            Pressed::Load(i) => {
                let row = &mut packs.rows[i];
                (row.is_loading, row.why) = (true, None);
                let added = row.added.clone();
                self.in_background(move || {
                    let result = added.load_all().map_err(|e| e.to_string());
                    News::Loaded(added.address, result)
                });
            }
            Pressed::Files(i) => {
                let Some(downloads) = self.downloads.clone().or_else(ecad_parts::sheet::downloads) else { return };
                let row = &mut packs.rows[i];
                (row.is_loading, row.why) = (true, None);
                let added = row.added.clone();
                self.in_background(move || {
                    let name = ecad_parts::file_name(&added.pack.about.name);
                    let mut names = std::iter::once(name.clone()).chain((2..).map(|i| format!("{name} {i}")));
                    let free = names.find_map(|n| Some(downloads.join(n)).filter(|p| !p.exists()));
                    let folder = free.expect("one of them is free");
                    let result = ecad_parts::unpack(&added.pack, &folder).map(|_| folder);
                    News::Files(added.address, result)
                });
            }
            Pressed::Out(i, is_out) => packs.rows[i].is_out = is_out,
            Pressed::Team => {
                self.close_packs();
                self.open_team();
            }

            Pressed::Share => {
                let all = store.and_then(|s| s.libraries().ok()).unwrap_or_default();
                packs.typing = None;
                packs.sharing = Some(Sharing {
                    libraries: all.into_iter().map(|l| (l, true)).collect(),
                    name: String::new(),
                    by: String::new(),
                    licence: None,
                    is_busy: false,
                    made: None,
                    why: None,
                });
                packs.begin(Field::Name);
            }
            Pressed::Give => {
                packs.typing = None;
                packs.giving = store.map(|s| Giving::new(&s));
            }
            Pressed::Form => {
                let (Some(g), Some(store)) = (&mut packs.giving, store) else { return };
                (g.is_busy, g.why) = (true, None);
                let gift = g.gift.clone();
                let folder = self.downloads.clone().or_else(ecad_parts::sheet::downloads);
                self.in_background(move || News::Given(give::ready(&store, &gift, folder)));
            }
            Pressed::Pack => {
                let (Some(s), Some(store)) = (&mut packs.sharing, store) else { return };
                let Some(licence) = s.licence else { return };
                (s.is_busy, s.why) = (true, None);
                let about = About {
                    name: s.name.clone(),
                    licence: LICENCES[licence].0.to_owned(),
                    credits: s.by.clone(),
                };
                let chosen = s.libraries.iter().filter(|l| l.1).map(|l| l.0.clone());
                let chosen: Vec<String> = chosen.collect();
                self.in_background(move || {
                    News::Shared(store.share(&chosen, about).map_err(|e| e.to_string()))
                });
            }
            Pressed::Save => {
                let name = packs.sharing.as_ref().map(|s| s.name.clone()).unwrap_or_default();
                let bad = |c: char| "/\\:*?\"<>|".contains(c) || c.is_control();
                self.requests.push(Request::NamePack(name.replace(bad, " ")));
            }
            Pressed::Back => {
                packs.typing = None;
                packs.giving = None;
                // From what was made back to the questions, then to the list.
                match &mut packs.sharing {
                    Some(s) if s.made.is_some() => s.made = None,
                    _ => packs.sharing = None,
                }
            }
        }
    }

    /// Writes the pack to the file that was chosen.
    pub(crate) fn save_pack(&mut self, mut file: PathBuf) {
        let sharing = self.packs.as_ref().and_then(|p| p.sharing.as_ref());
        let Some(made) = sharing.and_then(|s| s.made.as_ref()) else { return };
        if !file.extension().is_some_and(|e| e.eq_ignore_ascii_case("pack")) {
            file.as_mut_os_string().push(".pack");
        }
        let name = file.file_name().unwrap_or_default().to_string_lossy().into_owned();
        match ecad_save::write(&file, &made.bytes) {
            Ok(()) => {
                if let Some(packs) = &mut self.packs {
                    packs.sharing = None;
                }
                self.tell(say!("{name} is ready to be sent"), false);
            }
            Err(e) => self.tell(say!("{name} could not be written: {}", unwritten(&e)), true),
        }
    }

    /// Closes the window. Only now what was taken out goes for good.
    fn close_packs(&mut self) {
        let Some(packs) = self.packs.take() else { return };
        let out: Vec<Row> = packs.rows.into_iter().filter(|r| r.is_out).collect();
        let Some(folder) = self.packs_folder().filter(|_| !out.is_empty()) else { return };
        let followed = self.collection.as_ref().and_then(|c| folder.collection(c)).map(|a| a.address);
        for r in out {
            if followed.as_ref() == Some(&r.added.address) && self.leave_collection(&folder) {
                continue;
            }
            if let Err(e) = folder.remove(&r.added.address) {
                let name = &r.added.pack.about.name;
                self.tell(say!("{name} could not be removed: {e}"), true);
            }
        }
        self.shelves.forget();
    }
}