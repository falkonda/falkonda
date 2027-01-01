//! From two pictures to a design.

use crate::board;
use crate::letters::{self, Word};
use crate::names::{self, Kind, Label};
use crate::parts::{self, Part, Shape};
use crate::pic::Pic;
use crate::pieces::{self, Pieces};
use crate::questions::{self, Answer, What};
use crate::whole::{Said, Whole, read};
use crate::sheet;
use ecad_import::{Import, Level, Report, Severity, join};
use std::collections::HashMap;
use std::sync::OnceLock;

/// All that was found.
pub struct Found {
    pub whole: Whole,
    pub pieces: Pieces,
    pub parts: Vec<Part>,
    pub kinds: Vec<Kind>,
    pub words: Vec<Word>,
    /// What is printed beside which part.
    pub labels: HashMap<usize, Label>,
    pub names: board::Names,
    pub import: Import,
}

/// The footprints of the program's own libraries, which take some seconds to read.
pub fn library() -> &'static [Shape] {
    static ALL: OnceLock<Vec<Shape>> = OnceLock::new();
    ALL.get_or_init(parts::shapes)
}

/// What is written on the page.
const NOTE: &str = "Read from pictures of the board. Look at everything with a question mark, and compare it with the board before you rely on it.";

/// Reads the pictures and makes a board of them.
pub fn design(name: &str, front: &Pic, back: Option<&Pic>, said: &Said, answers: &[Answer]) -> Result<Found, String> {
    Ok(made(name, read(front, back, said)?, answers))
}

impl Found {
    /// The same with more answers, without looking at the pictures again.
    pub fn again(self, answers: &[Answer]) -> Found {
        let name = self.import.name;
        made(&name, self.whole, answers)
    }
}

pub fn made(name: &str, mut whole: Whole, answers: &[Answer]) -> Found {
    whole.answer(answers);
    let pieces = pieces::find(&whole);
    let mut parts = parts::find(&pieces, library());
    let said: Vec<Vec<What>> = parts.iter().map(|p| questions::about(answers, &pieces, p).cloned().collect()).collect();
    for (p, _) in parts.iter_mut().zip(&said).filter(|(_, s)| s.contains(&What::Turn(true))) {
        p.turn(&pieces);
    }
    let words: Vec<Word> = whole.sides.iter().enumerate().flat_map(|(n, s)| {
        let ink = letters::sharp(&s.pic, &s.seen.print, &s.seen.lacquer, whole.per_mm);
        letters::read(&ink, &s.seen.metal, n == 1, whole.per_mm)
    }).collect();
    let mut labels = names::labels(&pieces, &parts, &words);
    for (k, s) in said.iter().enumerate() {
        if let Some(text) = s.iter().find_map(|w| if let What::Name(n) = w { Some(n) } else { None }) {
            // Who had it by mistake loses it.
            labels.retain(|_, l| l.text != *text);
            labels.remove(&k);
            if text.is_empty() {
                continue;
            }
            labels.insert(k, Label { text: text.clone(), is_sure: true, word: None });
        }
    }
    let fixed: HashMap<usize, Kind> = said.iter().enumerate().filter_map(|(k, s)| Some((k, s.iter().find_map(|w| if let What::Kind(n) = w { Some(*n) } else { None })?))).collect();
    let (names, kinds, ground) = names::give(&pieces, &parts, &labels, &fixed);
    let mut board = board::make(&whole, &pieces, &parts, &names);
    let mut report = Report::default();
    let known = parts.iter().filter(|p| !p.id.is_empty() && !p.loose).count();
    report.add(Level::Info, format!("{} parts were found by their pads, {known} of them fit a footprint of the libraries", parts.len()));
    let sure = labels.values().filter(|l| l.is_sure).count();
    report.add(Level::Info, format!("{} names of parts were read, {sure} of them for sure", labels.len()));
    if ground.is_some() {
        report.add(Level::Info, "The net with the largest copper area was named GND. That is a guess: check it");
    }
    board.name_parts(&mut report);
    board.footprints.iter_mut().filter(|f| f.library.is_empty()).for_each(|f| f.library = name.to_owned());
    board.name_variants();
    board.allow_mask_bridges();
    board.center_on_page();
    let mut import = Import { name: name.to_owned(), source: "pictures".to_owned(), ..Import::default() };
    import.rules.minimum.allow_present(&board);
    import.severities.extend(board::QUIET.map(|(kind, how)| (kind.to_owned(), how)));
    let ground = ground.and_then(|g| names.nets.get(&g)).cloned();
    let schematic = sheet::draw(name, &board.footprints, &board.nets, &kinds, ground.as_deref(), NOTE, &mut report);
    import.schematic_severities.extend([("power_pin_not_driven".to_owned(), Severity::Ignore), ("lib_symbol_issues".to_owned(), Severity::Ignore)]);
    import.schematic = Some(schematic);
    match (import.circuit(), &import.schematic) {
        (Ok(circuit), Some(s)) => {
            let places = s.places(board.footprints.iter().map(|f| f.reference()));
            join(&circuit, s, &mut board, &places, &mut report);
        }
        (Err(e), _) => report.item(Level::Lost, "The board and the schematic could not be tied together", e),
        _ => {}
    }
    import.board = Some(board);
    import.report = report;
    Found { whole, pieces, parts, kinds, words, labels, names, import }
}
