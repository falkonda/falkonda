//! Two selected nets become a differential pair by their names.

use ecad_say::say;
use crate::app::App;
use crate::around::Outcome;
use ecad_board::NetId;
use ecad_helper::pair::pair;

impl App {
    /// The nets of what is selected, in the order it was selected.
    pub(crate) fn chosen_nets(&self) -> Vec<NetId> {
        let Some(doc) = &self.doc else { return Vec::new() };
        let mut nets: Vec<NetId> = Vec::new();
        for t in &doc.selection {
            let net = doc.net_of(*t);
            if net != NetId::NONE && !nets.contains(&net) {
                nets.push(net);
            }
        }
        nets
    }

    pub(crate) fn define_pair(&mut self) {
        if self.refuses() {
            return;
        }
        let nets = self.chosen_nets();
        let [a, b] = nets.as_slice() else {
            return self.tell(say!("Select a wire of each of the two nets first, the second one with Shift"), false);
        };
        self.settle();
        let Some(doc) = &self.doc else { return };
        let Some(pages) = &doc.pages else { return };
        let (sheet, of) = (pages.sheet, [*a, *b].map(|n| doc.net_name(n).to_owned()));
        self.draw_with(move |design| {
            let (pages, words) = match pair(design, sheet, [&of[0], &of[1]], None, false)? {
                Err(why) => (Vec::new(), why.into()),
                Ok(done) => {
                    let [p, n] = &done.names;
                    let words = match done.pages.is_empty() {
                        true => say!("{p} and {n} are a pair already"),
                        false => say!("{p} and {n} are a pair now, and get routed side by side. Ctrl Z takes it back"),
                    };
                    (done.pages, words)
                }
            };
            Ok(Outcome { pages, words, parts: Vec::new() })
        });
    }
}
