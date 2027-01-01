//! Brings the board up to date with the schematic, after showing what that will change.

use ecad_say::{Said, say};
use crate::app::{App, Command};
use crate::change::Versions;
use crate::document::Document;
use crate::input::Key;
use crate::pages::Pages;
use crate::theme::{self, Color};
use crate::ui::{Area, Side, text};
pub use ecad_board::BLANK;
use ecad_blocks::{Layouts, Shelf};
use ecad_board::{Board, EditError};
use ecad_library::Libraries;
use ecad_schematic::{Audience, Component, Variant};
use ecad_update::{Change, Left, Note, NoteKind, Options, Report, What};
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;

const ROW: f32 = 24.0;

/// What an update would do, shown before it is done.
pub struct Review {
    pub report: Report,
    options: Options,
    components: Vec<Component>,
    variants: Vec<Variant>,
    libraries: Libraries,
    /// Finished circuits that new ones can be laid out like, and whether that is wanted.
    layouts: Layouts,
    lays_out: bool,
    rows: Vec<Row>,
    /// One wants to see it even if nothing gets lost, to leave something out.
    picks: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
enum Weight {
    Problem,
    Change,
    Aside,
}

struct Row {
    weight: Weight,
    text: Said,
    /// More about it, on a second line.
    detail: Said,
    /// The single changes in it: what each does, and its name for [`Left`].
    singles: Vec<(Said, String)>,
    /// They are seen one by one.
    open: bool,
}

impl Row {
    fn height(&self) -> f32 {
        self.head() + if self.open { ROW * self.singles.len() as f32 } else { 0.0 }
    }

    fn head(&self) -> f32 {
        if self.detail.is_empty() { ROW } else { ROW + 18.0 }
    }
}

impl Document {
    /// A new board for this schematic, with its title and revision. Its file is only written when it is saved.
    pub fn blank_board(schematic: &Document) -> Document {
        let path = schematic.path.with_extension("kicad_pcb");
        // With the rules of the project, which widths and clearances follow from the start.
        let board = Board::open_as(&path, BLANK).unwrap_or_else(|_| Board::blank());
        let board = match &schematic.pages {
            Some(pages) => ecad_finish::titled(board, &pages.design),
            None => board,
        };
        let mut doc = Document::new(path, board);
        doc.versions = Versions::unsaved();
        doc
    }

    /// Whether nothing was ever put on this new board.
    fn is_blank(&self) -> bool {
        !self.is_schematic() && !self.path.exists() && self.board.next_undo().is_none()
    }

    pub(crate) fn components(&self) -> Vec<Component> {
        let Some(pages) = &self.pages else { return Vec::new() };
        pages.design.components(&pages.nets, Audience::Board)
    }
}

impl Review {
    /// Whether all that can be done is done, with nothing to look at.
    fn is_plain(&self) -> bool {
        self.rows.iter().all(|r| r.weight == Weight::Change)
    }

    /// Whether nothing on the board is taken away or exchanged.
    fn keeps_all(&self) -> bool {
        let is_lost = |c: &Change| {
            matches!(c.what, What::Removed | What::RemovedVariant { .. } | What::Replaced { .. })
        };
        !self.report.changes.iter().any(is_lost)
    }

    /// Leaves footprints as they are, whatever the schematic says about them.
    pub(crate) fn only_nets(&mut self) {
        (self.options.replace_footprints, self.options.follow) = (false, false);
    }

    /// Whether nothing stands in the way.
    fn is_harmless(&self) -> bool {
        self.rows.iter().all(|r| r.weight != Weight::Problem)
    }

    fn look(&mut self, board: &mut Document) -> Result<(), EditError> {
        // What is left out stays in the list, so that one can take it in again.
        let all = Options { left: Left::default(), ..self.options.clone() };
        let board = Arc::make_mut(&mut board.board);
        let mut look = |o: &Options| ecad_update::preview(board, &self.components, &self.variants, &self.libraries, o);
        let whole = look(&all)?;
        let mut rows = rows(&whole);
        for row in &mut rows {
            row.open = self.rows.iter().any(|o| o.open && o.text == row.text);
        }
        self.report = if self.options.left.is_empty() { whole } else { look(&self.options)? };
        self.rows = rows;
        Ok(())
    }
}

/// What to say about an update, the most important first. What happens to many parts alike is
/// said once.
fn rows(report: &Report) -> Vec<Row> {
    use What::*;
    let new: BTreeSet<&str> = report
        .changes
        .iter()
        .filter(|c| matches!(c.what, Added { .. }))
        .map(|c| c.reference.as_str())
        .collect();
    let is_other = |c: &&Change| matches!(c.what, Replaced { .. });
    let other: BTreeSet<&str> = report.changes.iter().filter(is_other).map(|c| c.reference.as_str()).collect();
    let mut folds = Folds::default();
    for change in &report.changes {
        let r = &change.reference;
        let is_new = new.contains(r.as_str());
        folds.single = Left::name_of(change).map(|name| (change.to_string().into(), name));
        let mut fold = |rank, one: String| {
            let key =
                Change { component: None, node: None, reference: PARTS.into(), ..change.clone() };
            folds.add(Weight::Change, rank, from_engine(key.to_string()), one);
        };
        match &change.what {
            Added { .. } => fold(0, r.clone()),
            Removed => fold(1, r.clone()),
            Replaced { from, to } => {
                // The library is only worth a word if it is the difference.
                let short = |s: &str| s.rsplit(':').next().unwrap_or(s).to_owned();
                let (old, new) = match (short(from), short(to)) {
                    (a, b) if a == b => (from.clone(), to.clone()),
                    both => both,
                };
                let what = move |parts| (say!("Another footprint for {parts}"), say!("{new} instead of {old}"));
                folds.add(Weight::Change, 2, what, r.clone());
            }
            // A value or a number of its own for each.
            Reference { .. } => folds.add(Weight::Change, 3, from_engine(change.to_string()), Said::default()),
            Value { .. } => fold(4, r.clone()),
            // That new parts get their nets goes without saying.
            _ if is_new => {}
            Attribute { name, on: false } => {
                let name = name.to_string();
                let what = move |parts| (say!("No longer {name}: {parts}"), Said::default());
                folds.add(Weight::Change, 5, what, r.clone());
            }
            Attribute { .. } => fold(5, r.clone()),
            Variant { .. } | VariantGone { .. } => fold(5, String::new()),
            RemovedVariant { .. } => fold(1, r.clone()),
            VariantAttribute { .. } | VariantField { .. } | VariantSame { .. } => {
                fold(5, r.clone());
            }
            Net { from, to, .. } if is_loose(from) && is_loose(to) => {
                let what = |parts| (say!("New names for unconnected pads of {parts}"), Said::default());
                folds.add(Weight::Change, 7, what, r.clone());
            }
            Net { pad, from, to } => {
                folds.add(Weight::Change, 6, rewired(from, to), say!("{r} pad {pad}"));
            }
            Rewired { from, to, .. } if is_loose(from) && is_loose(to) => {}
            Rewired { item, from, to } if *item == "track" || *item == "via" => {
                // These follow the pads.
                folds.add(Weight::Change, 6, rewired(from, to), Said::default());
            }
            Rewired { item, from, to } => {
                folds.add(Weight::Change, 6, rewired(from, to), say!("a {item}"));
            }
            // It has these from the schematic, as a new one has.
            _ if other.contains(r.as_str()) => {}
            _ => {
                let what = |parts| (say!("Bring fields and links to symbols up to date: {parts}"), Said::default());
                folds.add(Weight::Change, 8, what, r.clone());
            }
        }
    }
    folds.single = None;
    for note in &report.notes {
        let weight = if note.kind.is_error() { Weight::Problem } else { Weight::Aside };
        let one = note.reference.clone();
        match &note.kind {
            NoteKind::NoFootprint => folds.add(weight, 0, |parts| (say!("No footprint is chosen for {parts}"), Said::default()), one),
            NoteKind::FootprintNotFound { footprint, why } => {
                let detail = say!("{footprint}: {why}");
                folds.add(weight, 0, move |parts| (say!("No footprint for {parts}"), detail.clone()), one);
            }
            _ => folds.add(weight, 0, from_engine(Note { reference: PARTS.into(), ..note.clone() }.to_string()), one),
        }
    }
    folds.rows()
}

/// Stands for the names of the parts until all are known.
const PARTS: &str = "\u{1}";

/// A text of the engine, which has [`PARTS`] where the names of the parts go.
fn from_engine(text: String) -> impl Fn(Said) -> (Said, Said) + 'static {
    move |parts| match text.replace(PARTS, parts.english()).split_once('\n') {
        Some((text, detail)) => (text.to_owned().into(), detail.to_owned().into()),
        None => (text.replace(PARTS, parts.english()).into(), Said::default()),
    }
}

/// Whether this is the name of a net made up for a single pad.
fn is_loose(net: &str) -> bool {
    net.is_empty() || net.starts_with("unconnected-(")
}

fn rewired(from: &str, to: &str) -> impl Fn(Said) -> (Said, Said) + 'static {
    let shown = |net| ecad_sexpr::markup::unescape(&crate::facts::connected(net));
    let text = match (is_loose(from), is_loose(to)) {
        (true, _) => say!("Connect to {}", shown(to)),
        (_, true) => say!("Disconnect from {}", shown(from)),
        _ => say!("Move from {} to {}", shown(from), shown(to)),
    };
    move |parts| (text.clone(), parts)
}

/// Such a text and more about it, for the names of the parts.
type Text = Box<dyn Fn(Said) -> (Said, Said)>;

/// Changes or notes that say the same of different parts.
#[derive(Default)]
struct Folds {
    places: HashMap<(Weight, String), usize>,
    all: Vec<(Weight, u8, Text, Vec<Said>, Vec<(Said, String)>)>,
    /// The change that is added next.
    single: Option<(Said, String)>,
}

impl Folds {
    fn add(&mut self, weight: Weight, rank: u8, what: impl Fn(Said) -> (Said, Said) + 'static, one: impl Into<Said>) {
        let one = one.into();
        let (text, detail) = what(Said::default());
        let key = format!("{}\n{}", text.english(), detail.english());
        let place = *self.places.entry((weight, key)).or_insert(self.all.len());
        if place == self.all.len() {
            self.all.push((weight, rank, Box::new(what), Vec::new(), Vec::new()));
        }
        let single = self.single.clone().filter(|s| self.all[place].4.iter().all(|o| o.1 != s.1));
        self.all[place].4.extend(single);
        let ones = &mut self.all[place].3;
        if !one.is_empty() && !ones.contains(&one) {
            ones.push(one);
        }
    }

    fn rows(mut self) -> Vec<Row> {
        self.all.sort_by_key(|f| (f.0, f.1));
        type Fold = (Weight, u8, Text, Vec<Said>, Vec<(Said, String)>);
        let row = |(weight, _, what, mut ones, mut singles): Fold| {
            ones.sort_by(|a, b| ecad_schematic::natural_order(a.english(), b.english()));
            singles.sort_by(|a, b| ecad_schematic::natural_order(&a.1, &b.1));
            let (text, detail) = what(named(&ones));
            Row { weight, text, detail, singles, open: false }
        };
        self.all.into_iter().map(row).collect()
    }
}

/// "R1, R2, R3 and 12 more".
fn named(ones: &[Said]) -> Said {
    const SHOWN: usize = 4;
    match ones {
        [] => Said::default(),
        [one] => one.clone(),
        [most @ .., last] if ones.len() <= SHOWN + 1 => say!("{} and {last}", Said::join(most.iter().cloned(), ", ")),
        _ => say!("{} and {} more", Said::join(ones[..SHOWN].iter().cloned(), ", "), ones.len() - SHOWN),
    }
}

impl App {
    /// The board and the schematic of the project, whichever is shown.
    pub(crate) fn board_and_schematic(&mut self) -> Option<(&mut Document, &mut Document)> {
        let (shown, other) = (self.doc.as_mut()?, &mut self.other.as_mut()?.doc);
        match (shown.is_schematic(), other.is_schematic()) {
            (false, true) => Some((shown, other)),
            (true, false) => Some((other, shown)),
            _ => None,
        }
    }

    /// Shows what an update of the board from the schematic would do, if there is something to ask.
    pub(crate) fn review_update(&mut self) {
        self.review_changes(false);
    }

    /// The same. With `picks` every change is shown, to leave some of them out.
    pub(crate) fn review_changes(&mut self, picks: bool) {
        if let Some(loading) = &mut self.loading_other {
            loading.then = Some(if picks { Command::UpdateSome } else { Command::Update });
            return;
        }
        let Some(doc) = &self.doc else { return };
        if self.other.is_none() {
            if !doc.is_schematic() {
                let why = say!("There is no schematic next to this board");
                return self.tell(why.to_owned(), false);
            }
            self.meet(Document::blank_board(doc));
        }
        self.number_for_board();
        let own = self.own_parts.clone();
        let Some((board, schematic)) = self.board_and_schematic() else { return };
        let options = schematic.pages.as_ref().map(|p| Options::default().for_design(&p.design)).unwrap_or_default();
        let folder: PathBuf = board.path.parent().map(Path::to_owned).unwrap_or_default();
        let is_new = board.board.footprints.is_empty();
        let components = schematic.components();
        let variants = schematic.pages.as_ref().map_or(Vec::new(), |p| p.design.variants());
        let layouts = schematic.pages.as_ref().map(|p| Layouts::of(&p.design, &board.path, Shelf::usual().as_ref()));
        let layouts = layouts.unwrap_or_default();
        let mut libraries = crate::shelf::libraries(&folder, own.as_deref());
        layouts.lend(&mut libraries);
        let footprints: Vec<String> = components.iter().map(|c| c.footprint.clone()).collect();
        if self.has_to_fetch(&libraries, &footprints) {
            return;
        }
        let Some((board, _)) = self.board_and_schematic() else { return };
        let report = Report::default();
        let rows = Vec::new();
        let mut review = Review { report, options, components, variants, libraries, layouts, lays_out: true, rows, picks };
        match review.look(board) {
            Err(e) => self.tell(say!("The board cannot be updated: {e}"), true),
            // Only what is wrong with a part is worth asking about.
            Ok(())
                if self.whole.wanted
                    && review.is_harmless()
                    && (is_new || review.report.is_empty()) =>
            {
                self.review = Some(review);
                self.update_board();
            }
            Ok(()) if review.report.is_empty() && review.rows.is_empty() => {
                self.behind = false;
                let words = match review.components.is_empty() {
                    true => say!("Place parts in the schematic first"),
                    false => say!("The board matches the schematic"),
                };
                self.tell(words.to_owned(), false);
            }
            // Where nothing gets lost there is nothing to ask. One undo takes it back.
            Ok(()) if !self.whole.wanted && !picks && review.is_plain() && review.keeps_all() => {
                self.review = Some(review);
                self.update_board();
            }
            Ok(()) => self.review = Some(review),
        }
    }

    /// Parts without a number cannot be told apart on the board, so they get one first.
    fn number_for_board(&mut self) {
        let pages = self.halves().find_map(|d| d.pages.as_ref());
        let lacks = |p: &Pages| {
            let all = p.design.components(&p.nets, Audience::Board);
            all.iter().any(|c| c.reference.ends_with('?'))
        };
        if !pages.is_some_and(lacks) {
            return;
        }
        if !self.on_schematic() {
            self.select(Vec::new());
            self.switch();
        }
        self.number_new_parts();
    }

    /// Makes the changes that were shown, and goes to the board.
    pub(crate) fn update_board(&mut self) {
        let Some(review) = self.review.take() else { return };
        let places = self.whole.wanted && self.whole.only_places;
        if self.whole.wanted && !places {
            let layouts = if review.lays_out { review.layouts } else { Layouts::default() };
            return self.begin_whole(review.options, review.libraries, layouts);
        }
        self.whole.wanted = false;
        let leaves = !review.options.left.is_empty();
        let Some((board, _)) = self.board_and_schematic() else { return };
        let Review { components, variants, libraries, options, .. } = &review;
        let layouts = Some(&review.layouts).filter(|_| review.lays_out);
        let is_new = crate::layers::is_open(&board.board);
        let done = board.update(components, variants, libraries, options, layouts);
        let (report, fresh) = match done {
            Ok(done) => done,
            Err(e) => return self.tell(say!("The board was not updated: {e}"), true),
        };
        self.agree_on_variant();
        if self.on_schematic() {
            // What is new on the board is selected there, not what was selected here.
            let new = self.other.as_mut().map(|o| std::mem::take(&mut o.doc.selection));
            if let Some(doc) = &mut self.doc {
                doc.selection.clear();
            }
            self.switch();
            self.select(new.unwrap_or_default());
        }
        self.after_change();
        self.behind = leaves;
        if places {
            // That chooses the layers as well.
            self.select(Vec::new());
            return self.place_all();
        }
        if is_new {
            self.choose_layers_for_new();
        }
        if let Some(doc) = self.doc.as_ref().filter(|d| !d.selection.is_empty()) {
            // With the board beside them, which is where they have to go.
            self.zoom_to(doc.outline().union(doc.bounds_of(&doc.selection)));
        }
        let undo = self.keys_for(Command::Undo);
        let arrange = self.keys_for(Command::Arrange);
        let words = match report.added.len() {
            0 => match &rows(&report)[..] {
                [] => say!("The board is up to date"),
                // Where it needs a second line, the first one alone says too little.
                [one] if one.detail.is_empty() => say!("{}. {undo} takes it back", one.text),
                [_] => say!("1 change came over. {undo} takes it back"),
                all => say!("{} changes came over. {undo} takes them back", all.len()),
            },
            n => match n - fresh.iter().map(|f| f.parts.len()).sum::<usize>() {
                0 => say!("{}. {undo} takes it back", ecad_repeat::told(&fresh)),
                left => {
                    let laid = ecad_repeat::told(&fresh);
                    let first = if laid.is_empty() { laid } else { laid + ". " };
                    let new = if fresh.is_empty() { Said::from("new") } else { say!("other new") };
                    match left {
                        1 => say!("{first}The {new} part is selected. {arrange} finds a place for it, M picks it up"),
                        n if fresh.is_empty() => say!("The {n} new parts are selected. {arrange} finds places for them"),
                        n => say!("{first}The other {n} new parts are selected. {arrange} finds places for them"),
                    }
                }
            },
        };
        self.tell(words, false);
    }

    pub(crate) fn show_review(&mut self, window: Area) {
        let Some(mut review) = self.review.take() else { return };
        self.ui.covered = true;
        self.ui.fill(window, 0.0, Color::hex(0).fade(0.45));
        let (mut go, mut close) = (false, false);
        for key in std::mem::take(&mut self.ui.input.keys) {
            match key {
                Key::Enter => go = true,
                Key::Escape => close = true,
                _ => {}
            }
        }
        let w = 640.0f32.min(window.w - 24.0);
        let tall: f32 = review.rows.iter().map(Row::height).sum();
        let list = tall.max(ROW).min((window.h - 374.0).max(ROW));
        let h = 72.0 + list + 14.0 + 6.0 * 28.0 + 70.0;
        let area = Area::new((window.w - w) / 2.0, ((window.h - h) * 0.4).max(8.0), w, h);
        self.ui.panel(area);
        let mut rest = area.inset(24.0, 18.0);
        let head = text(theme::TITLE, theme::TEXT).semibold();
        self.ui.text(rest.cut_top(22.0), Side::Left, ecad_say::Word(crate::app::Command::Update.name()), head);
        let problems = review.rows.iter().filter(|r| r.weight == Weight::Problem).count();
        let changes = review.rows.iter().filter(|r| r.weight == Weight::Change).count();
        let singles = review.rows.iter().flat_map(|r| &r.singles);
        let out = singles.filter(|s| review.options.left.0.contains(&s.1)).count();
        let count = |n: usize, one: &str| format!("{n} {one}{}", if n == 1 { "" } else { "s" });
        let note = match (changes, problems) {
            (0, 0) => say!("Nothing to change"),
            (c, _) if out > 0 => say!("{}, {out} left out. They are offered again the next time", count(c, "change")),
            (c, 0) if review.picks => say!("{}. Without its tick, one is left out", count(c, "change")),
            (c, 0) => count(c, "change").into(),
            (c, p) => say!("{}, {} to look at", count(c, "change"), count(p, "problem")),
        };
        let quiet = text(theme::BODY, theme::QUIET);
        self.ui.text(rest.cut_top(22.0), Side::Left, &note, quiet);
        rest.cut_top(8.0);

        let place = rest.cut_top(list);
        let mut again = false;
        let (rows, left) = (&mut review.rows, &mut review.options.left.0);
        self.ui.scrolled("review", place, |ui, at| {
            let mut y = at.y;
            for (i, row) in rows.iter_mut().enumerate() {
                let line = Area::new(at.x, y, at.w - 8.0, row.height());
                y = line.bottom();
                if line.bottom() < place.y || line.y > place.bottom() {
                    continue;
                }
                let names = || row.singles.iter().map(|s| &s.1);
                if !row.singles.is_empty() {
                    let mut rest = line;
                    let mut first = rest.cut_top(ROW);
                    let on = names().any(|n| !left.contains(n));
                    if row.singles.len() > 1 {
                        let label = if row.open { say!("Together") } else { say!("One by one") };
                        let button = first.cut_right(ui.width(&label, text(theme::SMALL, theme::QUIET)) + 20.0);
                        if ui.button(&format!("open change {i}"), button, &label, false) {
                            row.open = !row.open;
                        }
                    }
                    if ui.check(&format!("change {i}"), first, &row.text, on) {
                        for s in &row.singles {
                            if on { left.insert(s.1.clone()) } else { left.remove(&s.1) };
                        }
                        again = true;
                    }
                    rest.cut_left(26.0);
                    if !row.detail.is_empty() {
                        let quiet = text(theme::SMALL, theme::QUIET);
                        ui.text(rest.cut_top(18.0), Side::Left, &row.detail, quiet);
                    }
                    for (says, name) in row.singles.iter().filter(|_| row.open) {
                        let on = !left.contains(name);
                        if ui.check(&format!("change {name}"), rest.cut_top(ROW), says, on) {
                            if on { left.insert(name.clone()) } else { left.remove(name) };
                            again = true;
                        }
                    }
                    continue;
                }
                let (dot, color) = match row.weight {
                    Weight::Problem => (theme::WARNING, theme::TEXT),
                    Weight::Change => (ui.light, theme::TEXT),
                    Weight::Aside => (theme::FAINT, theme::QUIET),
                };
                ui.fill(Area::new(line.x + 1.0, line.y + 9.0, 6.0, 6.0), 3.0, dot);
                let mut words = line;
                words.cut_left(18.0);
                let first = words.cut_top(ROW);
                ui.text(first, Side::Left, &row.text, text(theme::BODY, color));
                if !row.detail.is_empty() {
                    let quiet = text(theme::SMALL, theme::QUIET);
                    ui.text(words.cut_top(14.0), Side::Left, &row.detail, quiet);
                }
            }
            tall
        });
        rest.cut_top(14.0);

        let o = &mut review.options;
        for (label, on) in [
            (say!("Change footprints where the schematic names another one"), &mut o.replace_footprints),
            (say!("Remove parts that were deleted from the schematic"), &mut o.follow),
            (say!("Also remove parts that were never in the schematic"), &mut o.delete_extra),
            (say!("Also change locked parts"), &mut o.override_locks),
            (say!("Lay new circuits out like finished ones"), &mut review.lays_out),
        ] {
            if self.ui.check(&label, rest.cut_top(28.0), &label, *on) {
                *on = !*on;
                again = true;
            }
        }
        let places = self.whole.only_places;
        let label = match places {
            true => say!("Then place the parts"),
            false => say!("Then place the new parts and lay all tracks"),
        };
        if self.ui.check(&label, rest.cut_top(28.0), &label, self.whole.wanted) {
            self.whole.wanted = !self.whole.wanted;
        }
        rest.cut_top(18.0);
        let mut row = rest.cut_top(34.0);
        let mut tracks = false;
        // What stops most first boards is one click away.
        let lacks = review.report.notes.iter().any(|n| matches!(n.kind, NoteKind::NoFootprint));
        let mut gives = false;
        if lacks {
            let (label, w) = (say!("Choose footprints for me"), 200.0);
            if review.report.is_empty() {
                gives = self.ui.main_button(label, row.cut_right(w)) || go;
                go = false;
                row.cut_right(8.0);
            } else {
                let place = row.cut_left(w);
                self.ui.frame(place, theme::SMALL_RADIUS, Color::CLEAR, theme::PANEL_EDGE);
                gives = self.ui.button(&label, place, &label, false);
            }
        }
        if review.report.is_empty() && out == 0 {
            if self.whole.wanted && !lacks {
                let label = if places { say!("Place the parts") } else { say!("Lay the tracks") };
                tracks = self.ui.main_button(label, row.cut_right(150.0)) || go;
                go = false;
                row.cut_right(8.0);
            }
            let place = row.cut_right(90.0);
            self.ui.frame(place, theme::SMALL_RADIUS, Color::CLEAR, theme::PANEL_EDGE);
            close |= self.ui.button("Close", place, say!("Close"), false) || go;
            go = false;
        } else {
            let label = match (self.whole.wanted, places) {
                (true, true) => say!("Place the parts"),
                (true, false) => say!("Place and route"),
                _ => say!("Update the board"),
            };
            go |= self.ui.main_button(label, row.cut_right(150.0));
            row.cut_right(8.0);
            let place = row.cut_right(90.0);
            self.ui.frame(place, theme::SMALL_RADIUS, Color::CLEAR, theme::PANEL_EDGE);
            close |= self.ui.button("Cancel", place, say!("Cancel"), false);
        }
        if gives {
            return self.give_footprints_for_update();
        }
        if tracks {
            self.review = Some(review);
            return self.update_board();
        }
        if close {
            self.whole.wanted = false;
            // A board that was only made for this goes again.
            if self.other.as_ref().is_some_and(|o| o.doc.is_blank()) {
                self.other = None;
            }
            return;
        }
        if again && let Some((board, _)) = self.board_and_schematic() {
            let looked = review.look(board);
            if let Err(e) = looked {
                return self.tell(say!("The board cannot be updated: {e}"), true);
            }
        }
        self.review = Some(review);
        if go {
            self.update_board();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nets_that_nobody_named_are_told_in_plain_words() {
        let words = |from, to| String::from(rewired(from, to)(Said::default()).0);
        assert_eq!(words("Net-(D1-A)", "unconnected-(D1-A-Pad2)"), "Disconnect from D1 pin A");
        assert_eq!(words("unconnected-(D1-A-Pad2)", "/OUT"), "Connect to OUT");
        assert_eq!(words("Net-(D1-A)", "Net-(J1-Pin_1)"), "Move from D1 pin A to J1 pin 1");
    }
}
