//! Looks whether a design is still sound.

use ecad_app::app::App;
use ecad_app::document::Document;
use ecad_board::Board;
use ecad_schematic::{Design, Page};
use ecad_sexpr::Style;
use std::collections::HashSet;
use std::fmt::Debug;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// What is wrong, and more about it.
pub type Wrong = (String, String);

pub struct Watch {
    /// The texts of the files as they were opened or saved.
    files: HashSet<u64>,
    board: Option<Arc<Board>>,
    pages: u64,
    /// Those that were there before.
    paths: HashSet<PathBuf>,
}

fn number(text: &str) -> u64 {
    let mut h = DefaultHasher::new();
    text.hash(&mut h);
    h.finish()
}

fn text(b: &Board) -> String {
    b.doc.write(Style::Normal)
}

pub fn texts(d: &Design) -> String {
    // A page that was added and taken back stays in memory, as it may come again.
    let mut used: Vec<_> = d.pages.iter().enumerate().filter(|(i, _)| d.is_used(*i)).collect();
    // New pages come last here, and where they stand in the file.
    used.sort_by_key(|(_, (p, _))| p);
    used.into_iter().map(|(_, (p, page))| format!("{}\n{}", p.display(), page.doc.write(Style::Normal))).collect()
}

pub fn halves(app: &App) -> impl Iterator<Item = &Document> {
    app.doc.iter().chain(app.other.iter().map(|o| &o.doc))
}

impl Watch {
    pub fn new(app: &App) -> Watch {
        let mut w = Watch { files: HashSet::new(), board: None, pages: 0, paths: HashSet::new() };
        w.knows(app);
        w
    }

    /// What is open for the first time is a start that taking back may lead to.
    fn knows(&mut self, app: &App) {
        for d in halves(app).filter(|d| !d.can_undo()) {
            // Or it was read again.
            let is_new = self.paths.insert(d.path.clone());
            if !is_new && !is_on_disk(d) {
                continue;
            }
            self.files.insert(match &d.pages {
                Some(p) => number(&texts(&p.design)),
                None => number(&text(&d.board)),
            });
        }
    }

    /// Looks at what has changed since the last look. `whole` also takes everything back.
    pub fn look(&mut self, app: &App, whole: bool) -> Option<Wrong> {
        self.knows(app);
        if whole {
            // A design that was opened again, and changed by the same step, was never seen without a change.
            let again = halves(app).filter(|d| d.pages.is_none()).filter_map(|d| Document::open(&d.path).ok());
            self.files.extend(again.map(|d| number(&text(&d.board))));
        }
        if app.faults > 0 {
            return Some(("work in the background crashed".to_owned(), said(app)));
        }
        for d in halves(app) {
            let wrong = match &d.pages {
                Some(p) => {
                    let now = texts(&p.design);
                    if number(&now) == self.pages && !whole {
                        continue;
                    }
                    self.pages = number(&now);
                    self.design(&p.design, &now, whole)
                }
                None => {
                    let is_same = self.board.as_ref().is_some_and(|b| Arc::ptr_eq(b, &d.board));
                    if is_same && !whole {
                        continue;
                    }
                    self.board = Some(d.board.clone());
                    self.board(&d.board, whole)
                }
            };
            if wrong.is_some() {
                return wrong;
            }
        }
        None
    }

    fn board(&self, b: &Board, whole: bool) -> Option<Wrong> {
        let now = text(b);
        let last = b.next_undo().unwrap_or("nothing").to_owned();
        if let Some(w) = same_board(b, &now) {
            return Some((format!("after “{last}” {}", w.0), w.1));
        }
        if !whole {
            return None;
        }
        let mut back = b.clone();
        let mut names = Vec::new();
        while let Some(name) = back.undo() {
            let then = text(&back);
            if let Some(w) = same_board(&back, &then) {
                return Some((format!("after taking back “{name}” {}", w.0), w.1));
            }
            names.push(name);
        }
        if !self.files.contains(&number(&text(&back))) {
            return Some(("taking all back does not give the board from before".to_owned(), names.join(", ")));
        }
        for _ in &names {
            back.redo();
        }
        (text(&back) != now)
            .then(|| ("doing all again does not give the same board".to_owned(), format!("{}\n{}", names.join(", "), differs(&now, &text(&back)))))
    }

    fn design(&self, d: &Design, now: &str, whole: bool) -> Option<Wrong> {
        let last = d.next_undo().unwrap_or("nothing").to_owned();
        if let Some(w) = same_design(d) {
            return Some((format!("after “{last}” {}", w.0), w.1));
        }
        if !whole {
            return None;
        }
        let mut back = d.clone();
        let mut names = Vec::new();
        while let Some((_, name)) = back.undo() {
            if let Some(w) = same_design(&back) {
                return Some((format!("after taking back “{name}” {}", w.0), w.1));
            }
            names.push(name);
        }
        if !self.files.contains(&number(&texts(&back))) {
            return Some(("taking all back does not give the schematic from before".to_owned(), names.join(", ")));
        }
        for _ in &names {
            back.redo();
        }
        let then = texts(&back);
        (then != now)
            .then(|| ("doing all again does not give the same schematic".to_owned(), format!("{}\n{}", names.join(", "), differs(now, &then))))
    }
}

/// Whether all of it is as its files are.
fn is_on_disk(d: &Document) -> bool {
    // Another program lays its lines out in its own way.
    let same = |a: &str, b: &str| a.split_whitespace().flat_map(str::chars).eq(b.split_whitespace().flat_map(str::chars));
    let is = |path: &Path, text: String| std::fs::read_to_string(path).is_ok_and(|t| same(&t, &text));
    match &d.pages {
        Some(p) => p.design.pages.iter().all(|(path, page)| is(path, page.doc.write(Style::Normal))),
        None => is(&d.path, text(&d.board)),
    }
}

fn said(app: &App) -> String {
    app.notice.as_ref().map_or(String::new(), |n| n.text.clone())
}

/// The first line that is not the same.
pub fn differs(a: &str, b: &str) -> String {
    let at = a.lines().zip(b.lines()).position(|(a, b)| a != b);
    let line = at.unwrap_or(a.lines().count().min(b.lines().count()));
    let of = |t: &str| t.lines().skip(line.saturating_sub(2)).take(5).collect::<Vec<_>>().join("\n");
    format!("line {}:\n{}\n--- is not\n{}", line + 1, of(a), of(b))
}

fn same_board(b: &Board, text: &str) -> Option<Wrong> {
    let read = match Board::parse(text) {
        Ok(read) => read,
        Err(e) => return Some(("the board cannot be read any more".to_owned(), e.to_string())),
    };
    let nets = |b: &Board| b.nets.clone();
    let (own, new) = (nets(b), nets(&read));
    macro_rules! compare {
        ($($what:ident)*) => {$(
            if let Some(w) = compare(stringify!($what), facts(&b.$what, &own), facts(&read.$what, &new)) {
                return Some(w);
            }
        )*};
    }
    compare!(layers footprints tracks vias zones shapes texts text_boxes tables dimensions barcodes targets title title_block properties);
    None
}

fn same_design(d: &Design) -> Option<Wrong> {
    for (path, page) in &d.pages {
        let read = match Page::parse(page.doc.write(Style::Normal)) {
            Ok(read) => read,
            Err(e) => return Some(("a page cannot be read any more".to_owned(), format!("{}: {e}", path.display()))),
        };
        macro_rules! compare {
            ($($what:ident)*) => {$(
                if let Some(w) = compare(stringify!($what), facts(&page.$what, &[]), facts(&read.$what, &[])) {
                    return Some(w);
                }
            )*};
        }
        compare!(library symbols lines bus_entries junctions no_connects labels directives sheets drawings bus_aliases symbol_instances title_block);
    }
    let known = d.pages.iter().map(|(p, page)| (p.clone(), Page::parse(page.doc.write(Style::Normal)).unwrap())).collect();
    let mut read = match Design::assemble(d.project.clone(), &d.pages[0].0, known) {
        Ok(read) => read,
        Err(e) => return Some(("the design cannot be put together any more".to_owned(), e.to_string())),
    };
    if read.variant() != d.variant() {
        read.choose_variant(d.variant());
    }
    let parts = |d: &Design| -> Vec<String> {
        d.parts.iter().map(|p| format!("{} {} unit {}", d.sheets[p.sheet].path, d.reference_with_unit(p), p.value)).collect()
    };
    compare("parts", parts(d), parts(&read))
}

fn compare(what: &str, mut own: Vec<String>, mut read: Vec<String>) -> Option<Wrong> {
    if own == read {
        return None;
    }
    let ordered = (own.len(), read.len());
    own.sort();
    read.sort();
    if own == read {
        // Another order in memory than in the file changes nothing.
        return None;
    }
    let only = |a: &[String], b: &[String]| {
        a.iter().find(|x| b.binary_search(x).is_err()).cloned().unwrap_or_default()
    };
    let (a, b) = (only(&own, &read), only(&read, &own));
    let from = a.bytes().zip(b.bytes()).position(|(x, y)| x != y).unwrap_or(0).saturating_sub(150);
    let cut = |t: &str| t.chars().skip(from).take(500).collect::<String>();
    Some((
        format!("the {what} in memory are not those of the file"),
        format!("{} in memory, {} in the file\nmemory: …{}\nfile:   …{}", ordered.0, ordered.1, cut(&a), cut(&b)),
    ))
}

/// Everything about these things, without the places in memory. Nets by their names.
fn facts<T: Debug + ?Sized>(of: &T, nets: &[String]) -> Vec<String>
where
    for<'a> &'a T: Listed,
{
    of.listed().into_iter().map(|t| plain(&t, nets)).collect()
}

trait Listed {
    fn listed(self) -> Vec<String>;
}

impl<T: Debug> Listed for &Vec<T> {
    fn listed(self) -> Vec<String> {
        self.iter().map(|t| format!("{t:?}")).collect()
    }
}

impl Listed for &String {
    fn listed(self) -> Vec<String> {
        vec![self.clone()]
    }
}

fn plain(text: &str, nets: &[String]) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find("NodeId(").into_iter().chain(rest.find("NetId(")).min() {
        out.push_str(&rest[..at]);
        let is_net = rest[at..].starts_with("NetId(");
        let open = at + if is_net { 6 } else { 7 };
        let close = rest[open..].find(')').map_or(rest.len(), |c| open + c);
        if is_net {
            let name = rest[open..close].parse::<usize>().ok().and_then(|n| nets.get(n));
            out.push_str(name.map_or("?", String::as_str));
        }
        rest = rest.get(close + 1..).unwrap_or("");
    }
    out.push_str(rest);
    out
}
