//! Each open pin of the selected parts gets a label with its name.

use crate::app::App;
use crate::around::Outcome;
use crate::document::Target;
use crate::pages::Owner;
use ecad_helper::stubs::name_pins;
use ecad_say::{Said, say};

/// The first few of them, for a line of text.
fn few(names: &[String]) -> String {
    let mut all: Vec<&str> = names.iter().map(String::as_str).collect();
    all.dedup();
    match all.len() {
        0..=4 => all.join(", "),
        _ => format!("{}, …", all[..4].join(", ")),
    }
}

impl App {
    pub(crate) fn label_pins(&mut self) {
        if self.refuses() {
            return;
        }
        self.settle();
        let Some(doc) = &self.doc else { return };
        let Some(pages) = &doc.pages else { return };
        let first = pages.design.sheets[pages.sheet].parts.start;
        let symbol = |t: &Target| match *t {
            Target::Part(p) => match pages.owner(p) {
                Owner::Symbol(s) => Some(first + s as usize),
                _ => None,
            },
            _ => None,
        };
        let parts: Vec<usize> = doc.selection.iter().filter_map(symbol).collect();
        if parts.is_empty() {
            return self.tell(say!("Select a part first"), false);
        }
        let sheet = pages.sheet;
        self.draw_with(move |design| {
            let done = name_pins(design, sheet, &parts)?;
            let mut words = vec![match &done.labels[..] {
                [] if done.crowded.is_empty() => say!("No pin is open, other than those of supplies"),
                [] => say!("There is no room for labels here. Move the part away from the others"),
                [one] => say!("One pin is called {one} now"),
                all => say!("{} pins have labels now, such as {}", all.len(), all[0]),
            }];
            if !done.labels.is_empty() {
                let (crowded, supplies) = (few(&done.crowded), few(&done.supplies));
                words.extend((!done.crowded.is_empty()).then(|| say!("Something is in the way of {crowded}")));
                words.extend((!done.supplies.is_empty()).then(|| say!("{supplies} wait for their supply")));
                words.push(say!("Ctrl Z takes it back"));
            }
            let pages = if done.labels.is_empty() { Vec::new() } else { vec![design.sheets[sheet].page] };
            Ok(Outcome { pages, words: Said::join(words, ". "), parts: Vec::new() })
        });
    }
}
