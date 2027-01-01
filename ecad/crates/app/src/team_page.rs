//! The window about part libraries that a team shares: to take part in one, to see who changed which part and when, to say
//! that a part is good, and to give own parts to the others.

use ecad_say::{code, Said, Say, say, word};
use crate::app::{App, Request};
use crate::icons::Icon;
use crate::input::Key;
use crate::line::Line;
use crate::team::{Reply, Told, by, failed, large, with_team};
use crate::theme::{self, Color};
use crate::ui::{Area, Side, Ui, id, text};
use ecad_library::{Libraries, Places, Scope};
use ecad_team::{Change, PartNow, Put, Same, Team};
use std::collections::{BTreeSet, HashMap};
use std::path::Path;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};

const WIDE: f32 = 640.0;
const ROW: f32 = 46.0;
const LINE: f32 = 18.0;
const GAP: f32 = 8.0;
const NAMES: f32 = 110.0;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Field {
    Address,
    Name,
    Who,
    Find,
    Note,
}

impl Field {
    fn name(self) -> &'static str {
        match self {
            Field::Address => code("team address"),
            Field::Name => code("team name"),
            Field::Who => code("team who"),
            Field::Find => code("team find"),
            Field::Note => code("team note"),
        }
    }
}

/// What the window shows.
#[derive(Clone, PartialEq)]
enum At {
    /// All parts of the library that is chosen.
    Parts,
    Join,
    /// A part, by its file.
    Part(String),
    /// Own parts, to give them to the others.
    Give,
}

/// Something that is done with an open library.
type Act = Box<dyn FnOnce(&mut Team) -> Result<Told, ecad_team::Error> + Send>;

/// Parts of this person that others don't have yet.
struct Giving {
    all: Option<Vec<String>>,
    coming: Option<Receiver<Vec<String>>>,
    ticked: BTreeSet<String>,
    refused: Option<Put>,
}

pub(crate) struct Page {
    at: At,
    /// The name of the library that is shown.
    team: String,
    values: HashMap<Field, String>,
    typing: Option<(Field, Line)>,
    giving: Option<Giving>,
    /// Somebody waits for an answer.
    is_busy: bool,
    why: Option<Said>,
    /// To leave although others have not got everything.
    leaves: bool,
    tall: f32,
}

enum Pressed {
    Close,
    To(At),
    Team(String),
    Folder,
    Join,
    Sync,
    Leave,
    Approve(bool),
    Settle(bool),
    Take(String, String),
    Remove,
    Give(Same),
}

impl Page {
    fn new(team: String, is_first: bool) -> Page {
        let values = HashMap::from([(Field::Who, ecad_team::usual_name())]);
        let at = if is_first { At::Join } else { At::Parts };
        Page { at, team, values, typing: None, giving: None, is_busy: false, why: None, leaves: false, tall: 300.0 }
    }

    pub fn is_typing(&self) -> bool {
        self.typing.is_some()
    }

    pub fn line(&mut self) -> Option<&mut Line> {
        self.typing.as_mut().map(|t| &mut t.1)
    }

    /// Takes the answer to what was asked.
    pub fn hear(&mut self, reply: Reply) {
        self.is_busy = false;
        self.why = None;
        match reply {
            Reply::Joined(name) => (self.team, self.at) = (name, At::Parts),
            Reply::Failed(why) => self.why = Some(why),
            Reply::Put(team, put) => {
                let is_open = !put.refused.is_empty();
                self.why = put.notes.first().cloned().map(Said::from);
                if let Some(giving) = &mut self.giving {
                    giving.ticked.clear();
                    giving.refused = is_open.then_some(put);
                }
                if !is_open {
                    (self.at, self.giving, self.team) = (At::Parts, None, team);
                }
            }
            Reply::Done => {}
        }
    }

    fn value(&self, field: Field) -> &str {
        match &self.typing {
            Some((f, line)) if *f == field => line.text().trim(),
            _ => self.values.get(&field).map_or("", String::as_str),
        }
    }

    fn settle(&mut self) {
        if let Some((field, line)) = self.typing.take() {
            self.values.insert(field, line.text().trim().to_owned());
        }
    }

    fn begin(&mut self, field: Field) {
        self.settle();
        self.typing = Some((field, Line::new(self.value(field).to_owned())));
    }

    fn go(&mut self, at: At) {
        self.settle();
        self.values.remove(&Field::Note);
        (self.at, self.why, self.leaves, self.giving) = (at, None, false, None);
    }

    /// Takes the keys. Gives what they do.
    fn listen(&mut self, ui: &mut Ui) -> Option<Pressed> {
        let typed = std::mem::take(&mut ui.input.text);
        if let Some((_, line)) = self.typing.as_mut().filter(|_| !typed.is_empty()) {
            line.insert(&typed);
        }
        let mut pressed = None;
        for key in std::mem::take(&mut ui.input.keys) {
            let field = self.typing.as_ref().map(|t| t.0);
            match (key, field) {
                (Key::Escape, Some(_)) => self.typing = None,
                (Key::Escape, None) if self.at == At::Parts || self.team.is_empty() => pressed = Some(Pressed::Close),
                (Key::Escape, None) => pressed = Some(Pressed::To(At::Parts)),
                (Key::Tab, Some(Field::Address)) => self.begin(Field::Name),
                (Key::Tab, Some(Field::Name)) => self.begin(Field::Who),
                (Key::Enter, Some(Field::Address | Field::Name | Field::Who)) => {
                    self.settle();
                    pressed = Some(Pressed::Join);
                }
                (Key::Enter, Some(Field::Note)) => {
                    self.settle();
                    pressed = Some(Pressed::Approve(true));
                }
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
        pressed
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
            ui.typed(id(("team typed", field)), inner, line, 20.0, style);
            // A click elsewhere is an answer, too.
            if ui.input.pressed.is_some() && !r.hovered {
                self.settle();
            }
            return;
        }
        match self.value(field) {
            "" => ui.text(inner, Side::Left, hint, text(theme::BODY, theme::QUIET)),
            words => ui.text(inner, Side::Left, words, style),
        };
        if r.clicked {
            self.begin(field);
        }
    }

    fn join(&mut self, ui: &mut Ui, at: Area, pressed: &mut Option<Pressed>) -> f32 {
        let (body, small) = (text(theme::BODY, theme::TEXT), text(theme::SMALL, theme::QUIET));
        let mut rest = at;
        let words = say!("Everybody in it has the same parts, sees who changed what, and can say that a part is good. It needs no account and no server: only a folder that all of you can open, or a git repository.");
        let h = ui.paragraph(rest, words, LINE, small);
        rest.cut_top(h + 12.0);
        let mut line = rest.cut_top(theme::BUTTON);
        ui.text(line.cut_left(NAMES), Side::Left, say!("Where it is"), body);
        if ui.side_button("team folder", line.cut_right(120.0), say!("Choose folder…")) {
            *pressed = Some(Pressed::Folder);
        }
        line.cut_right(GAP);
        self.field(ui, line, Field::Address, say!("A folder, or the address of a repository"));
        for (field, name, hint) in [
            (Field::Name, say!("Its name"), say!("Such as Lab. Only for a new one")),
            (Field::Who, say!("Your name"), say!("The others read it beside your changes")),
        ] {
            rest.cut_top(GAP);
            let mut line = rest.cut_top(theme::BUTTON);
            ui.text(line.cut_left(NAMES), Side::Left, name, body);
            self.field(ui, line, field, hint);
        }
        rest.cut_top(12.0);
        let words = say!("If there are no shared parts at this place yet, a new library begins there. You get a copy of all of it, so you can go on while the place is away. KiCad 11 opens it, too.");
        let h = ui.paragraph(rest, words, LINE, small);
        rest.cut_top(h);
        rest.y - at.y
    }

    /// The library that is shown: how it is, and all of its parts.
    fn parts(&mut self, ui: &mut Ui, at: Area, team: &Team, notes: &[(String, Said)], pressed: &mut Option<Pressed>) -> f32 {
        let (body, small) = (text(theme::BODY, theme::TEXT), text(theme::SMALL, theme::QUIET));
        let warn = text(theme::SMALL, theme::WARNING);
        let mut rest = at;
        let all = team.parts();
        let mut line = rest.cut_top(theme::BUTTON + 4.0).inset(0.0, 2.0);
        if ui.side_button("team sync", line.cut_right(140.0), say!("Bring together")) {
            *pressed = Some(Pressed::Sync);
        }
        line.cut_right(GAP);
        if ui.side_button("team give", line.cut_right(130.0), say!("Add your parts…")) {
            *pressed = Some(Pressed::To(At::Give));
        }
        line.cut_right(12.0);
        ui.text(line, Side::Left, &team.address, body);
        let symbols = all.iter().filter(|p| p.is_symbol).count();
        let good = all.iter().filter(|p| p.approved.is_some()).count();
        let footprints = all.len() - symbols;
        let mut says = Said::join(
            [say!("{symbols} symbol|{symbols} symbols"), say!("{footprints} footprint|{footprints} footprints"), say!("{good} approved")],
            ", ",
        );
        if let Some(when) = team.synced {
            says += say!(". Brought together {}", by("", when));
        }
        if team.waiting() > 0 {
            says += say!(". {} change of yours not at the others yet|. {} changes of yours not at the others yet", team.waiting());
        }
        ui.text(rest.cut_top(LINE + 4.0), Side::Left, &says, small);
        let away = team.away.as_ref().map(|why| say!("Away just now, and your copy goes on working. {}", large(why.clone())));
        for why in away.iter().chain(notes.iter().filter(|n| n.0 == team.name).map(|n| &n.1)) {
            let h = ui.paragraph(rest, why, LINE, warn);
            rest.cut_top(h + 4.0);
        }
        rest.cut_top(6.0);
        if all.is_empty() && team.gone().is_empty() {
            let words = say!("No parts yet. Add some of yours, and the others have them a minute later.");
            let h = ui.paragraph(rest, words, LINE, body);
            rest.cut_top(h);
            return rest.y - at.y;
        }
        let field = rest.cut_top(theme::BUTTON);
        self.field(ui, field, Field::Find, say!("Find a part, or who changed it"));
        rest.cut_top(6.0);
        let sought = self.value(Field::Find).to_lowercase();
        let is_it = |p: &&PartNow| p.id.to_lowercase().contains(&sought) || p.change.who.to_lowercase().contains(&sought);
        let mut all: Vec<&PartNow> = all.iter().filter(is_it).collect();
        // What needs a person comes first, then what is new.
        all.sort_by(|a, b| (a.clashes.is_empty(), b.change.when, &a.id).cmp(&(b.clashes.is_empty(), a.change.when, &b.id)));
        let seen = |line: Area, ui: &Ui| ui.is_in_view(line);
        for p in &all {
            let line = rest.cut_top(ROW);
            if !seen(line, ui) {
                continue;
            }
            ui.fill(Area { h: 1.0, ..line }, 0.0, theme::PANEL_EDGE);
            let r = ui.sense(id(format!("team part {}", p.id)), line);
            if r.hovered {
                ui.fill(line.inset(0.0, 1.0), theme::SMALL_RADIUS, theme::HOVER);
            }
            if r.clicked {
                *pressed = Some(Pressed::To(At::Part(p.part.clone())));
            }
            let mut inner = line.inset(8.0, 5.0);
            let side = inner.cut_right(170.0);
            state(ui, side, p);
            let kind = if p.is_symbol { Said::default() } else { say!(", footprint") };
            ui.text(inner.cut_top(LINE), Side::Left, &say!("{}{kind}", p.id), body.medium());
            ui.text(inner.cut_top(LINE), Side::Left, &short(&p.change), small);
        }
        for old in team.gone().iter().filter(|c| c.part.to_lowercase().contains(&sought)) {
            let line = rest.cut_top(ROW);
            if !seen(line, ui) {
                continue;
            }
            ui.fill(Area { h: 1.0, ..line }, 0.0, theme::PANEL_EDGE);
            let mut inner = line.inset(8.0, 5.0);
            let name = ecad_team::name_of(&old.part);
            let back = inner.cut_right(110.0).inset(0.0, 5.0);
            if ui.side_button(&format!("bring back {name}"), back, say!("Bring it back")) {
                *pressed = Some(Pressed::Take(old.part.clone(), old.id.clone()));
            }
            ui.text(inner.cut_top(LINE), Side::Left, &name, text(theme::BODY, theme::QUIET));
            let out = team.history(&old.part).into_iter().next().map_or(Said::default(), |c| short(&c));
            ui.text(inner.cut_top(LINE), Side::Left, &out, small);
        }
        rest.y - at.y
    }

    /// One part: whether it is good, and all that was done to it.
    fn part(&mut self, ui: &mut Ui, at: Area, team: &Team, part: &str, pressed: &mut Option<Pressed>) -> f32 {
        let (body, small) = (text(theme::BODY, theme::TEXT), text(theme::SMALL, theme::QUIET));
        let mut rest = at;
        let Some(p) = team.part(part) else {
            let words = say!("It was taken out of the library in the meantime.");
            return ui.paragraph(rest, words, LINE, body);
        };
        if !p.clashes.is_empty() {
            ui.text(rest.cut_top(22.0), Side::Left, say!("Two people changed the same thing"), body.semibold());
            for c in &p.clashes {
                let words = say!("{}: it is {} now, and the other one made it {}", large(Said::known(c.what.clone())), Said::known(c.stays.clone()), Said::known(c.other.clone()));
                let h = ui.paragraph(rest, &words, LINE, body);
                rest.cut_top(h);
            }
            rest.cut_top(6.0);
            let mut line = rest.cut_top(theme::BUTTON);
            if ui.side_button("team keep", line.cut_left(150.0), say!("Keep it as it is")) {
                *pressed = Some(Pressed::Settle(false));
            }
            line.cut_left(GAP);
            if ui.side_button("team other", line.cut_left(150.0), say!("Take the other one")) {
                *pressed = Some(Pressed::Settle(true));
            }
            rest.cut_top(14.0);
        }
        let mut line = rest.cut_top(theme::BUTTON);
        match &p.approved {
            Some(m) => {
                if ui.side_button("team not good", line.cut_right(130.0), say!("Take that back")) {
                    *pressed = Some(Pressed::Approve(false));
                }
                line.cut_right(12.0);
                ui.icon(line.cut_left(22.0), Icon::Check, 14.0, theme::TEXT);
                let note = if m.note.is_empty() { String::new() } else { format!(": {}", m.note) };
                ui.text(line, Side::Left, &say!("Approved {}{note}", by(&m.who, m.when)), body);
            }
            None => {
                let label = if self.is_busy { say!("Saving…") } else { say!("Approve it") };
                if ui.main_button(label, line.cut_right(130.0)) {
                    self.settle();
                    *pressed = Some(Pressed::Approve(true));
                }
                line.cut_right(GAP);
                self.field(ui, line, Field::Note, say!("What you checked, such as: pins by the data sheet"));
            }
        }
        rest.cut_top(5.0);
        let words = match (&p.approved, p.was_approved) {
            (Some(_), _) => say!("This holds until somebody changes the part."),
            (None, true) => say!("It was approved, and changed since."),
            _ => say!("Then everybody sees that you looked at it. It holds until the part is changed."),
        };
        let style = if p.approved.is_none() && p.was_approved { text(theme::SMALL, theme::WARNING) } else { small };
        ui.text(rest.cut_top(LINE), Side::Left, words, style);
        rest.cut_top(14.0);
        ui.text(rest.cut_top(22.0), Side::Left, say!("What was done to it"), body.semibold());
        for (i, c) in team.history(part).iter().enumerate() {
            ui.fill(Area { h: 1.0, ..rest.cut_top(7.0) }, 0.0, theme::PANEL_EDGE);
            let mut line = rest.cut_top(theme::BUTTON);
            let is_other = c.version.is_some() && c.version != p.change.version;
            if is_other && ui.side_button(&format!("team again {i}"), line.cut_right(130.0), say!("Take this again")) {
                *pressed = Some(Pressed::Take(part.to_owned(), c.id.clone()));
            } else if c.version == p.change.version && c.id == p.change.id {
                ui.text(line.cut_right(130.0), Side::Right, say!("As it is now"), small);
            }
            if team.approval(c).is_some() {
                ui.icon(line.cut_left(20.0), Icon::Check, 13.0, theme::TEXT);
            }
            ui.text(line, Side::Left, &large(&say!("{} {}", Said::known(c.in_words()), by(&c.who, c.when))), body);
            for w in &c.what {
                let h = ui.paragraph(rest, &large(w.clone()), LINE, small);
                rest.cut_top(h);
            }
            for c in &c.clashes {
                let words = say!("{}: {} stayed, and not {}", large(Said::known(c.what.clone())), Said::known(c.stays.clone()), Said::known(c.other.clone()));
                let h = ui.paragraph(rest, &words, LINE, text(theme::SMALL, theme::WARNING));
                rest.cut_top(h);
            }
            rest.cut_top(5.0);
        }
        rest.y - at.y
    }

    /// Own parts to tick, or what the others have under the same name.
    fn give(&mut self, ui: &mut Ui, at: Area) -> f32 {
        let (body, small) = (text(theme::BODY, theme::TEXT), text(theme::SMALL, theme::QUIET));
        let mut rest = at;
        if let Some(put) = self.giving.as_ref().and_then(|g| g.refused.as_ref()) {
            if !put.done.is_empty() {
                let words = say!("{} went to the others. These are there already, and are not like yours:", put.done.len());
                let h = ui.paragraph(rest, &words, LINE, body);
                rest.cut_top(h + 8.0);
            }
            for r in &put.refused {
                ui.text(rest.cut_top(22.0), Side::Left, &say!("{}, changed {}", r.id, by(&r.who, r.when)), body.medium());
                ui.text(rest.cut_top(LINE), Side::Left, say!("With yours it would get:"), small);
                for w in &r.what {
                    let h = ui.paragraph(rest, &large(w.clone()), LINE, small);
                    rest.cut_top(h);
                }
                rest.cut_top(8.0);
            }
            return rest.y - at.y;
        }
        let words = say!("They go with their footprints and 3D bodies, and without any path of this computer. Yours stay where they are.");
        let h = ui.paragraph(rest, words, LINE, small);
        rest.cut_top(h + 8.0);
        let all = self.giving.as_ref().and_then(|g| g.all.clone());
        let Some(all) = all else {
            ui.text(rest.cut_top(LINE), Side::Left, say!("Reading your parts…"), small);
            return rest.y - at.y;
        };
        if all.is_empty() {
            let words = say!("You have no parts of your own yet. Make one from a data sheet, draw one, or add files.");
            let h = ui.paragraph(rest, words, LINE, body);
            rest.cut_top(h);
            return rest.y - at.y;
        }
        if all.len() > 10 {
            let field = rest.cut_top(theme::BUTTON);
            self.field(ui, field, Field::Find, say!("Find one of yours"));
            rest.cut_top(6.0);
        }
        let sought = if all.len() > 10 { self.value(Field::Find).to_lowercase() } else { String::new() };
        let Some(giving) = &mut self.giving else { return 0.0 };
        for part in all.iter().filter(|p| p.to_lowercase().contains(&sought)) {
            let line = rest.cut_top(26.0);
            if ui.is_in_view(line) && ui.check(&format!("team gives {part}"), line, part, giving.ticked.contains(part)) && !giving.ticked.remove(part) {
                giving.ticked.insert(part.clone());
            }
        }
        rest.y - at.y
    }
}

/// `Changed by Anna, 2 days ago: pin 3 is called IN+`
fn short(c: &Change) -> Said {
    let what = c.what.first().map_or(String::new(), |w| format!(": {w}"));
    let more = if c.what.len() > 1 { say!(", and {} more", c.what.len() - 1) } else { Said::default() };
    large(&say!("{} {}{what}{more}", Said::known(c.in_words()), by(&c.who, c.when)))
}

/// Whether a part is good, at the right of its row.
fn state(ui: &mut Ui, mut area: Area, p: &PartNow) {
    let (words, color) = match (&p.approved, p.was_approved) {
        _ if !p.clashes.is_empty() => (say!("Look at it"), theme::WARNING),
        (Some(m), _) if m.who.is_empty() => (say!("Approved"), theme::TEXT),
        (Some(m), _) => (say!("Approved by {}", m.who), theme::TEXT),
        (None, true) => (say!("Changed since approved"), theme::WARNING),
        (None, false) => return,
    };
    let used = ui.text(area, Side::Right, &words, text(theme::SMALL, color));
    if p.approved.is_some() && p.clashes.is_empty() {
        area.cut_right(used + 4.0);
        ui.icon(area.cut_right(16.0), Icon::Check, 13.0, theme::TEXT);
    }
}

/// The own parts and those of other libraries of this person, without the shared ones.
fn own_parts(own: &Path) -> Vec<String> {
    let all = Libraries::with(&Places { own: own.to_owned(), ..Places::of_user(Path::new("")) });
    let is_own = |l: &&ecad_library::Library| l.scope == Scope::User && !l.disabled;
    let mut out = Vec::new();
    for l in all.symbols.iter().filter(is_own) {
        let infos = l.symbol_infos().unwrap_or_default();
        out.extend(infos.into_iter().map(|(name, _)| format!("{}:{name}", l.name)));
    }
    for l in all.footprints.iter().filter(is_own) {
        out.extend(l.footprint_names().unwrap_or_default().into_iter().map(|name| format!("{}:{name}", l.name)));
    }
    // A symbol and a footprint of the same name are asked for once, and both go.
    let mut seen = BTreeSet::new();
    out.retain(|p| seen.insert(p.clone()));
    out
}

impl App {
    pub(crate) fn open_team(&mut self) {
        (self.palette, self.chooser, self.prefs_open, self.packs) = (None, None, false, None);
        let first = self.crew.teams.first().map(|t| t.name.clone());
        self.crew.page = Some(Page::new(first.clone().unwrap_or_default(), first.is_none()));
        // It may have been joined with the command, or in another window.
        self.ask_team(|_| Told::default());
    }

    /// A folder was chosen for the field that asks for one.
    pub(crate) fn takes_shared_folder(&mut self, folder: &Path) -> bool {
        let Some(page) = self.crew.page.as_mut().filter(|p| p.at == At::Join) else { return false };
        page.settle();
        page.values.insert(Field::Address, folder.to_string_lossy().into_owned());
        true
    }

    /// The parts of the library that the window shows, each with who changed it last and whether it is approved.
    pub fn shared_parts(&self) -> Option<Vec<(String, String, bool)>> {
        let page = self.crew.page.as_ref()?;
        let team = self.crew.teams.iter().find(|t| t.name == page.team)?;
        Some(team.parts().into_iter().map(|p| (p.id, p.change.who, p.approved.is_some())).collect())
    }

    /// What the window says is wrong.
    pub fn wrong_with_team(&self) -> Option<&str> {
        self.crew.page.as_ref()?.why.as_ref().map(Said::english)
    }

    pub(crate) fn show_team(&mut self, window: Area) {
        let Some(mut page) = self.crew.page.take() else { return };
        let teams = self.crew.teams.clone();
        let is_shown = teams.iter().any(|t| t.name == page.team);
        if !is_shown && !page.is_busy {
            match teams.first() {
                Some(first) if page.at != At::Join => (page.team, page.at) = (first.name.clone(), At::Parts),
                Some(first) => page.team = first.name.clone(),
                None => (page.team, page.at) = (String::new(), At::Join),
            }
        }
        // It opened before anybody had looked.
        if page.at == At::Join && !page.team.is_empty() && !is_shown && page.value(Field::Address).is_empty() {
            page.at = At::Parts;
        }
        if let Some(giving) = &mut page.giving
            && let Some(all) = giving.coming.as_ref().and_then(|c| c.try_recv().ok())
        {
            (giving.all, giving.coming) = (Some(all), None);
        }
        let team = teams.iter().find(|t| t.name == page.team);
        self.ui.covered = true;
        self.ui.fill(window, 0.0, Color::hex(0).fade(0.45));
        let mut pressed = page.listen(&mut self.ui);

        let has_tabs = page.at == At::Parts && teams.len() > 1;
        let head = 38.0 + if has_tabs { 38.0 } else { 0.0 };
        let foot = 16.0 + 30.0;
        let w = WIDE.min(window.w - 24.0);
        let tall = page.tall.min(window.h - 16.0 - 36.0 - head - foot).max(60.0);
        let h = 36.0 + head + tall + foot;
        let area = Area::new((window.w - w) / 2.0, ((window.h - h) * 0.4).max(8.0), w, h);
        self.ui.panel(area);
        let mut rest = area.inset(24.0, 18.0);
        let title = match &page.at {
            At::Join => Said::known(crate::tools::Command::Team.name()),
            At::Parts if teams.len() > 1 => say!("Shared with your team"),
            At::Parts => say!("{}, shared with your team", page.team),
            At::Part(part) => say!("{}{}", ecad_team::name_of(part), if part.ends_with("kicad_mod") { say!(", footprint") } else { Said::default() }),
            At::Give => say!("Add your parts to {}", page.team),
        };
        self.ui.text(rest.cut_top(28.0), Side::Left, &title, text(theme::TITLE, theme::TEXT).semibold());
        rest.cut_top(10.0);
        if has_tabs {
            let all: Vec<(String, usize)> = teams.iter().enumerate().map(|(i, t)| (t.name.clone(), i)).collect();
            let now = teams.iter().position(|t| t.name == page.team).unwrap_or(0);
            if let Some(i) = self.ui.one_of("team", rest.cut_top(30.0), &all, now) {
                pressed = Some(Pressed::Team(teams[i].name.clone()));
            }
            rest.cut_top(8.0);
        }
        let place = rest.cut_top(tall);
        rest.cut_top(16.0);
        let mut foot = rest.cut_top(30.0);
        foot.cut_right(8.0);
        let mut now = 0.0;
        let list = match &page.at {
            At::Part(p) => format!("team {p}"),
            At::Parts => format!("team list {}", page.team),
            _ => "team form".to_owned(),
        };
        let at_now = page.at.clone();
        self.ui.scrolled(&list, place, |ui, at| {
            let at = Area { w: at.w - 8.0, h: 1e6, ..at };
            now = match (&at_now, team) {
                (At::Parts, Some(team)) => page.parts(ui, at, team, &self.crew.notes, &mut pressed),
                (At::Part(part), Some(team)) => page.part(ui, at, team, part, &mut pressed),
                (At::Give, Some(_)) => page.give(ui, at),
                (At::Join, _) => page.join(ui, at, &mut pressed),
                _ => ui.paragraph(at, say!("Reading…"), LINE, text(theme::BODY, theme::QUIET)),
            };
            now
        });
        if (now - page.tall).abs() > 0.5 {
            page.tall = now;
            self.ui.moving = true;
        }
        pressed = self.foot_of_team(&mut page, foot, pressed);
        self.crew.page = Some(page);
        if let Some(pressed) = pressed {
            self.press_in_team(pressed);
        }
    }

    /// The buttons below, and what is wrong.
    fn foot_of_team(&mut self, page: &mut Page, mut foot: Area, mut pressed: Option<Pressed>) -> Option<Pressed> {
        let ui = &mut self.ui;
        let quiet = text(theme::BODY, theme::QUIET);
        let has_team = !self.crew.teams.is_empty();
        match &page.at {
            At::Join => {
                let is_ready = !page.value(Field::Address).is_empty();
                let place = foot.cut_right(100.0);
                if page.is_busy {
                    ui.text(place, Side::Right, say!("Fetching…"), quiet);
                } else if is_ready && ui.main_button(say!("Take part"), place) {
                    page.settle();
                    pressed = Some(Pressed::Join);
                } else if !is_ready {
                    ui.text(place, Side::Right, say!("Say where it is"), quiet);
                }
                foot.cut_right(GAP);
                let label = if has_team { say!("Back") } else { say!("Close") };
                if ui.side_button("team back", foot.cut_left(80.0), label) {
                    pressed = Some(if has_team { Pressed::To(At::Parts) } else { Pressed::Close });
                }
            }
            At::Parts => {
                if ui.main_button(say!("Done"), foot.cut_right(80.0)) {
                    pressed = Some(Pressed::Close);
                }
                foot.cut_right(GAP);
                if ui.side_button("team more", foot.cut_left(120.0), say!("Share another…")) {
                    pressed = Some(Pressed::To(At::Join));
                }
                foot.cut_left(GAP);
                let label = if page.leaves { say!("Leave all the same") } else { say!("Leave it") };
                if ui.side_button("team leave", foot.cut_left(if page.leaves { 150.0 } else { 80.0 }), label) {
                    pressed = Some(Pressed::Leave);
                }
            }
            At::Part(part) => {
                let is_there = self.crew.teams.iter().any(|t| t.name == page.team && t.part(part).is_some());
                if is_there && ui.side_button("team remove", foot.cut_right(130.0), say!("Take it out")) {
                    pressed = Some(Pressed::Remove);
                }
                if ui.side_button("team back", foot.cut_left(80.0), say!("Back")) {
                    pressed = Some(Pressed::To(At::Parts));
                }
            }
            At::Give => {
                let ticked = page.giving.as_ref().map_or(0, |g| g.ticked.len());
                let is_refused = page.giving.as_ref().is_some_and(|g| g.refused.is_some());
                if page.is_busy {
                    ui.text(foot.cut_right(130.0), Side::Right, say!("Saving…"), quiet);
                } else if is_refused {
                    if ui.side_button("team replace", foot.cut_right(150.0), say!("Mine for everybody")) {
                        pressed = Some(Pressed::Give(Same::Replace));
                    }
                    foot.cut_right(GAP);
                    if ui.main_button(say!("Keep both"), foot.cut_right(110.0)) {
                        pressed = Some(Pressed::Give(Same::Both));
                    }
                } else if ticked > 0 {
                    let label = if ticked == 1 { say!("Add 1 part") } else { say!("Add {ticked} parts") };
                    if ui.main_button(&label, foot.cut_right(130.0)) {
                        pressed = Some(Pressed::Give(Same::Ask));
                    }
                }
                if ui.side_button("team back", foot.cut_left(80.0), say!("Back")) {
                    pressed = Some(Pressed::To(At::Parts));
                }
            }
        }
        if let Some(why) = &page.why {
            foot.cut_left(12.0);
            foot.cut_right(12.0);
            // Two lines have room between the buttons.
            let area = Area { y: foot.y - 4.0, h: 38.0, ..foot };
            ui.paragraph(area, why, LINE, text(theme::SMALL, theme::WARNING));
        }
        pressed
    }

    fn press_in_team(&mut self, pressed: Pressed) {
        let teams = self.crew.teams.clone();
        let own = self.own_folder();
        let Some(page) = &mut self.crew.page else { return };
        page.settle();
        let folder = teams.iter().find(|t| t.name == page.team).map(|t| t.folder().to_owned());
        let part = match &page.at {
            At::Part(p) => p.clone(),
            _ => String::new(),
        };
        let done = || Ok(Told { notice: None, reply: Some(Reply::Done) });
        // What is asked of the library that is shown.
        let act: Act = match pressed {
            Pressed::Close => return self.crew.page = None,
            Pressed::To(at) => {
                let gives = at == At::Give;
                page.go(at);
                if let Some(own) = own.filter(|_| gives) {
                    let (send, coming) = channel();
                    page.values.remove(&Field::Find);
                    page.giving = Some(Giving { all: None, coming: Some(coming), ticked: BTreeSet::new(), refused: None });
                    let wake = self.wake.clone();
                    self.compute.pool.spawn(move || {
                        if send.send(own_parts(&own)).is_ok() {
                            wake();
                        }
                    });
                }
                return;
            }
            Pressed::Team(name) => {
                page.go(At::Parts);
                return page.team = name;
            }
            Pressed::Folder => {
                return self.requests.push(Request::ChooseFolder(word!("The folder where your team has its parts")));
            }
            Pressed::Join => {
                let of = |f: Field| page.value(f).to_owned();
                let (address, name, who) = (of(Field::Address), of(Field::Name), of(Field::Who));
                if address.is_empty() || page.is_busy {
                    return;
                }
                (page.is_busy, page.why) = (true, None);
                return self.ask_team(move |own| match Team::join(own, &address, &name, &who) {
                    Ok((team, report)) => {
                        let notes = report.notes.first().cloned().map(|n| (Said::from(n), true));
                        let words = say!("You take part in {} now", team.name);
                        Told { notice: notes.or(Some((words, false))), reply: Some(Reply::Joined(team.name.clone())) }
                    }
                    Err(e) => failed(e.said()),
                });
            }
            Pressed::Sync => {
                if let Some(folder) = folder {
                    page.is_busy = true;
                    self.sync_team(folder);
                }
                return;
            }
            Pressed::Leave => {
                let (Some(folder), leaves) = (folder, page.leaves) else { return };
                let team = teams.iter().find(|t| t.name == page.team);
                if !leaves && let Some(n) = team.map(|t| t.waiting()).filter(|n| *n > 0) {
                    page.leaves = true;
                    return page.why = Some(say!("{n} change of yours is not at the others yet, and would be lost|{n} changes of yours are not at the others yet, and would be lost"));
                }
                (page.is_busy, page.leaves) = (true, false);
                return self.ask_team(move |_| {
                    let done = Team::open(&folder).and_then(|t| {
                        let words = say!("You left {}. Its parts stay at {}", t.name, t.address);
                        t.leave(leaves).map(|()| words)
                    });
                    done.map_or_else(|e| failed(e.said()), |words| Told { notice: Some((words, false)), reply: Some(Reply::Done) })
                });
            }
            Pressed::Approve(yes) => {
                let note = page.values.remove(&Field::Note).unwrap_or_default();
                // What stands on the screen is what this person has seen.
                let seen = teams.iter().find(|t| t.name == page.team).and_then(|t| t.part(&part)?.change.version);
                Box::new(move |t| t.approve(&part, seen.as_deref(), yes, &note).and_then(|_| done()))
            }
            Pressed::Settle(other) => Box::new(move |t| t.settle(&part, other).and_then(|()| done())),
            Pressed::Take(part, change) => Box::new(move |t| t.take(&part, &change).and_then(|()| done())),
            Pressed::Remove => {
                page.at = At::Parts;
                Box::new(move |t| t.remove(&part).and_then(|()| done()))
            }
            Pressed::Give(same) => {
                let Some(giving) = &mut page.giving else { return };
                let refused = giving.refused.take().map(|p| p.refused.into_iter().map(|r| r.from).collect());
                let ids: Vec<String> = refused.unwrap_or_else(|| giving.ticked.iter().cloned().collect());
                let Some(own) = own else { return };
                Box::new(move |t| {
                    let libraries = Libraries::with(&Places { own, ..Places::of_user(Path::new("")) });
                    let put = t.put(&libraries, &ids, None, same, None)?;
                    let n = put.done.len();
                    let words = say!("{n} part is in {} now|{n} parts are in {} now", t.name);
                    let notice = put.refused.is_empty().then_some((words, false));
                    Ok(Told { notice, reply: Some(Reply::Put(t.name.clone(), put)) })
                })
            }
        };
        let Some(folder) = folder else { return };
        (page.is_busy, page.why) = (true, None);
        self.ask_team(move |_| with_team(&folder, act));
    }

    /// For the list of libraries in "Your parts": how many are shared, in words.
    pub(crate) fn shared_in_words(teams: &Arc<Vec<Team>>) -> Said {
        match &teams[..] {
            [] => say!("None yet. Several people can use the same parts, through a folder or git"),
            all => {
                Said::join(all.iter().map(|t| say!("{}, {} part|{}, {} parts", t.name, t.parts().len())), "; ")
            }
        }
    }
}
