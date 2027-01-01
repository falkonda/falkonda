//! What can stand in for a part on this board, on the page with the parts to buy. Each one is judged on the board
//! and powered up with it before it is shown.

use crate::theme;
use crate::ui::{Area, Side, Ui, text};
use ecad_bench::Settings;
use ecad_board::Board;
use ecad_compute::{Compute, Watch};
use ecad_instead::{Shelf, Unknown, Way};
use ecad_library::Libraries;
use ecad_say::{Said, say};
use ecad_schematic::Design;
use ecad_shops::Memory;
use ecad_trade::{Offer, Taken, Trade, Weight, said, sold};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError, channel};

const LINE: f32 = 18.0;
const SMALL: f32 = 16.0;
/// So many are tried on the board. More than that nobody reads.
const MOST: usize = 24;

/// What is looked for, and in which state of the schematic and the board.
#[derive(Clone, PartialEq, Debug)]
pub struct Wanted {
    pub references: Vec<String>,
    pub value: String,
    pub package: String,
    pub state: Vec<usize>,
}

/// The design that a part is exchanged in.
pub struct Project {
    pub design: Design,
    pub board: Option<Arc<Board>>,
    pub settings: Settings,
}

struct Found {
    /// Without a schematic there is none, and nothing can be taken.
    trade: Option<Arc<Trade>>,
    all: Vec<Offer>,
    refused: Vec<(String, String)>,
    /// What only the data sheets tell.
    compare: &'static str,
    /// Why the board is not powered up.
    blind: Option<String>,
}

type News = (Arc<Shelf>, Wanted, Result<Found, Said>);

/// A part that was taken: the design with it, and what the checks say.
pub struct Done {
    pub offer: Offer,
    pub taken: Taken,
    pub of: Wanted,
}

/// The list while the page is open.
#[derive(Default)]
pub struct Stands {
    pub is_open: bool,
    /// Those that do not do on this board are shown, with the reasons.
    shows_refused: bool,
    shelf: Option<Arc<Shelf>>,
    of: Option<Wanted>,
    found: Option<Result<Found, Said>>,
    news: Option<Receiver<News>>,
    taking: Option<Receiver<Result<Done, String>>>,
    /// What came of the part that was taken last, for which references, and whether it needs a look. The page covers
    /// what the app tells otherwise.
    came: Option<(Vec<String>, Said, bool)>,
}

pub enum Go {
    Take(Offer),
    Sheet(String),
    Refused(bool),
}

/// On its board if there is a schematic, or else by its name.
fn look(shelf: &Arc<Shelf>, project: Option<Project>, of: &Wanted) -> Result<Found, Unknown> {
    let Some(p) = project else {
        let original = shelf.original(&of.value)?.in_package(&of.package);
        let all = shelf.find(&original)?.into_iter().take(MOST).map(Offer::on_paper).collect();
        return Ok(Found { trade: None, all, refused: Vec::new(), compare: original.to_compare(), blind: None });
    };
    let trade = Trade::new(shelf.clone(), p.design, p.board.as_deref(), &of.references, p.settings)?;
    let offers = trade.offers(MOST)?;
    Ok(Found {
        all: offers.good,
        refused: offers.refused.into_iter().map(|(part, why)| (part.name, why)).collect(),
        compare: trade.original().to_compare(),
        blind: trade.is_blind().map(str::to_owned),
        trade: Some(Arc::new(trade)),
    })
}

/// As a person reads it who sees nothing but this.
fn says(why: Unknown) -> Said {
    match why {
        Unknown::Plain => say!("Any part with the same value and size will do, if it bears the voltage and power."),
        Unknown::Missing => say!("The libraries don’t know this part, so nothing can be compared."),
        Unknown::NoWords => say!("No library says what this part does, so nothing can be compared."),
        Unknown::NoFigure => say!("No library says its voltage or size, so nothing can be compared."),
        Unknown::NoPackage => say!("Give this part a footprint first. Only parts of the same size fit."),
    }
}

impl Stands {
    /// Starts to look, if this was not looked for yet.
    pub fn want(
        &mut self,
        of: Wanted,
        project: impl FnOnce() -> Option<Project>,
        libraries: impl FnOnce() -> Libraries + Send + 'static,
        run: impl FnOnce(Box<dyn FnOnce() + Send>),
        wake: impl Fn() + Send + 'static,
    ) {
        if self.of.as_ref() == Some(&of) || self.news.is_some() || self.taking.is_some() {
            return;
        }
        let (send, news) = channel();
        (self.news, self.found, self.of, self.shows_refused) = (Some(news), None, Some(of.clone()), false);
        let (project, shelf) = (project(), self.shelf.clone());
        run(Box::new(move || {
            let shelf = shelf.unwrap_or_else(|| {
                let mut libraries = libraries();
                // A part that only the board has is there to be put back.
                if let Some(board) = project.as_ref().and_then(|p| p.board.as_ref()) {
                    ecad_update::lend(&mut libraries, board);
                }
                Arc::new(Shelf::new(libraries))
            });
            let found = look(&shelf, project, &of).map_err(says);
            if send.send((shelf, of, found)).is_ok() {
                wake();
            }
        }));
    }

    /// Changes the design and the board with it, apart from what is shown.
    pub fn take(&mut self, offer: Offer, compute: &Compute, wake: impl Fn() + Send + 'static) {
        let trade = self.found.as_ref().and_then(|f| f.as_ref().ok()).and_then(|f| f.trade.clone());
        let (Some(trade), Some(of), None) = (trade, self.of.clone(), &self.taking) else { return };
        let (send, taking) = channel();
        self.taking = Some(taking);
        let own = compute.clone();
        compute.pool.spawn(move || {
            let taken = trade.take(&offer, &own, &Watch::default());
            if send.send(taken.map(|taken| Done { offer, taken, of })).is_ok() {
                wake();
            }
        });
    }

    /// What was found meanwhile. Gives the design once a part was taken.
    pub fn hear(&mut self) -> Option<Result<Done, String>> {
        match self.news.as_ref().map(Receiver::try_recv) {
            Some(Ok((shelf, of, found))) => {
                (self.shelf, self.of, self.found, self.news) = (Some(shelf), Some(of), Some(found), None);
            }
            Some(Err(TryRecvError::Disconnected)) => {
                self.news = None;
                self.found = Some(Err(say!("The search stopped. Try it with another part.")));
            }
            _ => {}
        }
        let answer = match self.taking.as_ref()?.try_recv() {
            Ok(answer) => answer,
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => Err("the work on it stopped because of a fault in this program".to_owned()),
        };
        self.taking = None;
        Some(answer)
    }

    /// Keeps what came of a part that was taken, to read it on the page.
    pub fn tell(&mut self, of: &Wanted, words: Said, is_open: bool) {
        self.came = Some((of.references.clone(), words, is_open));
    }

    pub fn is_looking(&self) -> bool {
        self.news.is_some() || self.taking.is_some()
    }

    /// The names that are listed, with whether nothing speaks against them.
    pub fn names(&self) -> Vec<(String, bool)> {
        let all = self.found.iter().flatten().flat_map(|f| &f.all);
        all.map(|o| (o.part.name.clone(), o.is_fine())).collect()
    }

    pub fn show(&self, ui: &mut Ui, mut area: Area, of: &Wanted, can_change: bool, memory: &Memory) -> Option<Go> {
        let quiet = text(theme::SMALL, theme::QUIET);
        if self.taking.is_some() {
            ui.text(area.cut_top(LINE), Side::Left, say!("Putting it in, laying its tracks and checking all again…"), quiet);
            return None;
        }
        if let Some((_, words, is_open)) = self.came.as_ref().filter(|c| c.0 == of.references) {
            let color = if *is_open { theme::WARNING } else { theme::TEXT };
            let h = ui.paragraph(area, words, LINE, text(theme::SMALL, color).medium());
            area.cut_top(h + 6.0);
        }
        let found = match &self.found {
            Some(found) if self.of.as_ref() == Some(of) => found,
            _ => {
                ui.text(area.cut_top(LINE), Side::Left, say!("Looking through the libraries, and trying each part on your board…"), quiet);
                return None;
            }
        };
        let found = match found {
            Err(why) => {
                ui.paragraph(area, why, LINE, quiet);
                return None;
            }
            Ok(found) => found,
        };
        let mut lines = Vec::new();
        if found.all.is_empty() {
            lines.push(say!("The libraries have no other part that does the same on this board."));
        } else {
            lines.push(say!("Compare in the data sheets: {}.", found.compare));
        }
        if let Some(why) = &found.blind {
            lines.push(say!("The board could not be powered up, so only figures are compared: {why}"));
        }
        for words in lines {
            let h = ui.paragraph(area, words, LINE, quiet);
            area.cut_top(h + 4.0);
        }
        let mut go = None;
        if !found.refused.is_empty() {
            let n = found.refused.len();
            let words = say!("{n} fits on paper, but not on this board|{n} fit on paper, but not on this board");
            let mut row = area.cut_bottom(theme::ROW);
            let label = if self.shows_refused { say!("Show what fits") } else { say!("Show why") };
            let w = ui.width(&label, text(theme::BODY, theme::TEXT).medium()) + 20.0;
            if ui.button("refused parts", row.cut_right(w), label, self.shows_refused) {
                go = Some(Go::Refused(!self.shows_refused));
            }
            ui.text(row, Side::Left, words, quiet);
            area.cut_bottom(4.0);
        }
        ui.scrolled("stand-ins", area, |ui, at| {
            let mut rest = Area { h: 1e6, w: at.w - 8.0, ..at };
            if self.shows_refused {
                for (name, why) in &found.refused {
                    let words = format!("{name}: {why}");
                    let h = ui.paragraph(Area { h: 90.0, ..rest }.inset(6.0, 0.0), words, SMALL, quiet);
                    rest.cut_top(h + 6.0);
                }
                return rest.y - at.y;
            }
            let mut way = None;
            for (i, offer) in found.all.iter().enumerate() {
                if way != Some(offer.part.way) {
                    way = Some(offer.part.way);
                    let head = match offer.part.way {
                        Way::Same => say!("The same pins and the same land"),
                        Way::Pins => say!("The same land, with other pins"),
                        Way::Package => say!("Another package, its tracks are laid anew"),
                    };
                    ui.text(rest.cut_top(24.0).inset(6.0, 0.0), Side::Left, head, text(theme::SMALL, theme::TEXT).semibold());
                }
                let can_take = can_change && found.trade.is_some();
                if let Some(pressed) = show_one(ui, &mut rest, i, offer, can_take, memory) {
                    go = Some(pressed);
                }
            }
            rest.y - at.y
        });
        go
    }

    pub fn show_refused(&mut self, on: bool) {
        self.shows_refused = on;
    }
}

fn show_one(ui: &mut Ui, rest: &mut Area, i: usize, offer: &Offer, can_take: bool, memory: &Memory) -> Option<Go> {
    let body = text(theme::BODY, theme::TEXT);
    let quiet = text(theme::SMALL, theme::QUIET);
    let (mut go, new) = (None, &offer.part);
    let mut row = rest.cut_top(theme::ROW + 4.0).inset(6.0, 1.0);
    if can_take && ui.button(&format!("take part {i}"), row.cut_right(48.0), say!("Take"), false) {
        go = Some(Go::Take(offer.clone()));
    }
    if new.datasheet.starts_with("http") && ui.button(&format!("sheet of part {i}"), row.cut_right(84.0), say!("Data sheet"), false) {
        go = Some(Go::Sheet(new.datasheet.clone()));
    }
    row.cut_right(8.0);
    let used = ui.text(row, Side::Left, &new.name, body.medium());
    row.cut_left(used + 10.0);
    if row.w > 40.0 {
        ui.text(row, Side::Left, &new.description, quiet);
    }
    let mut lines: Vec<(Said, bool)> = Vec::new();
    if let Some(offer) = sold(memory, &new.name) {
        lines.push((Said::from(said(offer)), false));
    }
    if let Some(named) = new.named_by {
        lines.push((say!("{} names it as a replacement", named.maker), false));
    }
    if new.way == Way::Package {
        let package = new.footprint.split_once(':').map_or(&*new.footprint, |(_, p)| p);
        lines.push((say!("In {package}"), false));
    }
    lines.extend(offer.verdicts.iter().map(|v| (Said::from(v.text.clone()), v.weight > Weight::Fine)));
    if offer.is_fine() && offer.verdicts.is_empty() {
        lines.push((say!("Nothing differs that matters on this board"), false));
    }
    for (words, is_open) in lines {
        let color = if is_open { theme::WARNING } else { theme::QUIET };
        let words = if is_open { say!("Look: {words}") } else { words };
        let h = ui.paragraph(Area { h: 3.0 * SMALL, ..*rest }.inset(16.0, 0.0), words, SMALL, text(theme::SMALL, color));
        rest.cut_top(h);
    }
    rest.cut_top(6.0);
    go
}
