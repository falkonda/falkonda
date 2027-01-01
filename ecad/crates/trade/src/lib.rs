//! Puts another part in the place of one that can't be had.
//!
//! `ecad-instead` finds on paper what could stand in. Here each one is judged on the board itself: the
//! board is powered up, and what each pin gets is held against what the new part needs and bears. Then it is
//! powered up once more with the new part on it. One that would not last, or would leave the board without a
//! supply, is refused with the reason. The one that is taken comes into the schematic and onto the board, its
//! tracks are laid anew where its pins are elsewhere, and all checks run again.

mod given;
mod harm;
mod judge;
mod sold;
mod take;

pub use given::{Divider, Given, Pad};
pub use harm::{Powered, harms};
pub use judge::{Change, Judged, Verdict, Weight, judge};
pub use sold::{is_there, said, sold};
pub use take::{LABEL, Laid};

use ecad_bench::{Memory, Report, Settings};
use ecad_board::Board;
use ecad_compute::{Compute, Watch};
use ecad_geom::{Rect, format_mm};
use ecad_instead::{Original, Shelf, StandIn, Unknown, Way};
use ecad_schematic::Design;
use rayon::prelude::*;
use std::collections::BTreeMap;
use std::sync::Arc;

/// One place on the board where the part is.
struct Seat {
    original: Original,
    /// What the part gets there, or why the board can't be powered up.
    given: Result<Given, String>,
}

/// A part of a design that something else is wanted for, with the board as it runs now.
pub struct Trade {
    shelf: Arc<Shelf>,
    design: Design,
    /// The board as the schematic wants it now. Without one of its own, all parts lie side by side on a plain one.
    base: Board,
    /// The own board as it is.
    own: Option<Board>,
    /// All that are to be exchanged.
    seats: Vec<Seat>,
    settings: Settings,
    memory: Arc<Memory>,
    before: Result<Report, String>,
}

/// A stand-in that does on this board, as far as anybody can tell.
#[derive(Clone, Debug)]
pub struct Offer {
    pub part: StandIn,
    /// The same for the other places, whose pins may be on other nets.
    others: Vec<StandIn>,
    pub verdicts: Vec<Verdict>,
    /// Resistors that change with it.
    pub changes: Vec<Change>,
    /// The board was powered up with it, and the simulation knows it.
    pub is_tried: bool,
}

impl Offer {
    /// One that was only compared by its figures, for no board.
    pub fn on_paper(part: StandIn) -> Offer {
        let weight = |is_less: bool| if is_less { Weight::Look } else { Weight::Fine };
        let verdicts = part.notes.iter().map(|n| Verdict { topic: n.topic, weight: weight(n.is_less), text: n.text.clone() }).collect();
        Offer { part, others: Vec::new(), verdicts, changes: Vec::new(), is_tried: false }
    }

    /// Whether nothing is left to look at.
    pub fn is_fine(&self) -> bool {
        self.is_tried && self.verdicts.iter().all(|v| v.weight == Weight::Fine)
    }
}

#[derive(Clone, Debug, Default)]
pub struct Offers {
    /// The best first: the same pins, then others, then another package.
    pub good: Vec<Offer>,
    /// What fits on paper but not on this board, with the reason.
    pub refused: Vec<(StandIn, String)>,
    /// How many fit on paper and were not looked at.
    pub more: usize,
}

/// A design and a board with the new part.
#[derive(Clone, Debug)]
pub struct Taken {
    pub design: Design,
    pub board: Option<Board>,
    pub laid: Laid,
    /// What is worse in the simulation with its tracks laid.
    pub harms: Vec<String>,
    /// Mistakes of the schematic that were not there before.
    pub mistakes: Vec<String>,
}

impl Trade {
    /// `references` are parts that are the same, and `board` is that of the design, if there is one yet.
    pub fn new(shelf: Arc<Shelf>, design: Design, board: Option<&Board>, references: &[String], settings: Settings) -> Result<Trade, Unknown> {
        let originals = references.iter().map(|r| shelf.original_of(&design, r)).collect::<Result<Vec<Original>, _>>()?;
        if originals.is_empty() {
            return Err(Unknown::Missing);
        }
        let own = board.filter(|b| references.iter().all(|r| b.footprint(r).is_some())).cloned();
        let mut base = own.clone().unwrap_or_else(|| Board::open_as(&design.pages[0].0.with_extension("kicad_pcb"), ecad_board::BLANK).unwrap_or_else(|_| Board::blank()));
        // What can't be brought over was wrong before, and stays so.
        let libraries = shelf.libraries();
        let _ = take::bring(&mut base, &design, libraries, false);
        outlined(&mut base);
        let memory = Arc::default();
        let (seats, before) = rayon::join(
            || originals.into_iter().map(|o| Seat { given: Given::of(&base, &design, &o.reference, &settings), original: o }).collect(),
            || Report::again(base.clone(), Some(&design), &settings, &memory),
        );
        Ok(Trade { shelf, design, base, own, seats, settings, memory, before })
    }

    pub fn original(&self) -> &Original {
        &self.seats[0].original
    }

    /// Why nothing is known of the voltages on this board, if it can't be powered up.
    pub fn is_blind(&self) -> Option<&str> {
        match (&self.seats[0].given, &self.before) {
            (Err(why), _) | (_, Err(why)) => Some(why),
            (Ok(given), _) if !given.is_powered() => Some("the simulation doesn't tell what this part gets"),
            _ => None,
        }
    }

    /// What the part gets and makes now, at the first place.
    pub fn given(&self) -> Option<&Given> {
        self.seats[0].given.as_ref().ok()
    }

    /// Parts of the board as it is now that get more than they bear, in words.
    pub fn strained(&self) -> Vec<String> {
        let Ok(now) = &self.before else { return Vec::new() };
        let all = now.strains.iter().filter(|s| s.share() > 1.0);
        all.map(|s| format!("{} gets {} {}", self.base.footprints[s.part as usize].reference(), s.shown(), s.about())).collect()
    }

    fn is_laid(&self) -> bool {
        self.own.as_ref().is_some_and(|b| !b.tracks.is_empty())
    }

    /// Judges one that fits on paper: on this board, and in the simulation.
    pub fn offer(&self, part: StandIn) -> Result<Offer, (StandIn, String)> {
        let blind = Given::default();
        let (mut verdicts, mut changes, mut others) = (Vec::<Verdict>::new(), Vec::<Change>::new(), Vec::new());
        for (i, seat) in self.seats.iter().enumerate() {
            let own = match i {
                0 => part.clone(),
                _ => match self.shelf.check(&seat.original, &part.id) {
                    Ok(Ok(own)) => own,
                    Ok(Err(no)) => return Err((part, format!("as {} {no}", seat.original.reference))),
                    Err(no) => return Err((part, no.to_string())),
                },
            };
            let judged = judge(seat.given.as_ref().unwrap_or(&blind), &seat.original, &own);
            for mut v in judged.verdicts {
                if self.seats.len() > 1 && v.weight > Weight::Fine {
                    v.text = format!("{}: {}", seat.original.reference, v.text);
                }
                if v.weight == Weight::Bad {
                    return Err((part, v.text));
                }
                // What is fine at one place may not be at another one.
                match verdicts.iter_mut().find(|o| o.topic == v.topic && o.weight == Weight::Fine) {
                    Some(known) if v.weight > known.weight => *known = v,
                    Some(_) if i > 0 => {}
                    _ => verdicts.push(v),
                }
            }
            if let Some(c) = judged.change {
                match changes.iter().find(|o| o.reference == c.reference) {
                    Some(other) if *other != c => return Err((part, format!("{} would need two values", c.reference))),
                    Some(_) => {}
                    None => changes.push(c),
                }
            }
            if i > 0 {
                others.push(own);
            }
        }
        let mut offer = Offer { part, others, verdicts, changes, is_tried: false };
        let Ok(before) = &self.before else { return Ok(offer) };
        match self.run(&offer, before) {
            Ok((harms, _)) if !harms.is_empty() => Err((offer.part, format!("in the simulation {}", harms.join(", and ")))),
            Ok((_, is_known)) => {
                offer.is_tried = is_known;
                if !is_known {
                    let text = "the simulation doesn't know this part, so it was only compared by its figures".to_owned();
                    offer.verdicts.insert(0, Verdict { topic: ecad_instead::Topic::Other, weight: Weight::Look, text });
                }
                Ok(offer)
            }
            Err(why) => Err((offer.part, why)),
        }
    }

    /// The first `count` of all that fit, each judged and powered up.
    pub fn offers(&self, count: usize) -> Result<Offers, Unknown> {
        let mut all = self.shelf.find(self.original())?;
        let mut out = Offers::default();
        // A few at a time, until there are enough good ones.
        while out.good.len() < count && !all.is_empty() {
            let some: Vec<StandIn> = all.drain(..all.len().min(count.max(4))).collect();
            for one in some.into_par_iter().map(|p| self.offer(p)).collect::<Vec<_>>() {
                match one {
                    Ok(o) => out.good.push(o),
                    Err(no) => out.refused.push(no),
                }
            }
        }
        out.more = all.len();
        // Within one way those with nothing to look at come first.
        out.good.sort_by_key(|o| (o.part.way, !o.is_fine(), o.part.named_by.is_none(), !o.is_tried));
        Ok(out)
    }

    /// The one with this name, judged, or why it does not do.
    pub fn named(&self, name: &str) -> Result<Offer, String> {
        let on_paper = self.shelf.check(self.original(), name).map_err(|e| e.to_string())?;
        self.offer(on_paper.map_err(|no| no.text)?).map_err(|(_, why)| why)
    }

    fn references(&self) -> impl Iterator<Item = &str> {
        self.seats.iter().map(|s| s.original.reference.as_str())
    }

    fn drawn(&self, offer: &Offer) -> Result<Design, String> {
        let mut design = self.design.clone();
        let symbol = self.shelf.symbol(&offer.part.id).map_err(|e| e.to_string())?;
        let parts = std::iter::once(&offer.part).chain(&offer.others);
        let seats: Vec<(&str, &StandIn)> = self.references().zip(parts).collect();
        take::draw(&mut design, &seats, &symbol, &offer.changes).map_err(|e| e.to_string())?;
        Ok(design)
    }

    /// What is worse with it, and whether the simulation knows it.
    fn run(&self, offer: &Offer, before: &Report) -> Result<(Vec<String>, bool), String> {
        let design = self.drawn(offer)?;
        let mut board = self.base.clone();
        take::bring(&mut board, &design, self.shelf.libraries(), offer.part.way == Way::Package)?;
        if let Some(own) = self.own.as_ref().filter(|_| offer.part.way == Way::Package && self.is_laid()) {
            let mut real = board.clone();
            self.references().try_for_each(|r| take::settle(&mut real, own, r).map(|_| ()))?;
        }
        let after = Report::again(board.clone(), Some(&design), &self.settings, &self.memory)?;
        let is_out = |b: &Board, r: &Report| r.left_out.iter().any(|&p| self.references().any(|own| own == b.footprints[p as usize].reference()));
        let is_known = !is_out(&board, &after);
        if !is_known && !is_out(&self.base, before) {
            // Nothing that follows from a part that is missing says anything of it.
            return Ok((Vec::new(), false));
        }
        let is_laid = self.is_laid() && offer.part.way == Way::Same;
        let harms = harms(&Powered { board: &self.base, report: before }, &Powered { board: &board, report: &after }, is_laid);
        Ok((harms, is_known))
    }

    /// Puts it into the schematic and onto the board, lays its tracks, and runs all checks and the simulation again.
    pub fn take(&self, offer: &Offer, compute: &Compute, watch: &Watch) -> Result<Taken, String> {
        let design = self.drawn(offer)?;
        let mistakes = new_mistakes(&self.design, &design);
        let Some(own) = &self.own else {
            return Ok(Taken { design, board: None, laid: Laid::default(), harms: Vec::new(), mistakes });
        };
        if is_behind(own, &self.base) {
            return Err("the board is behind its schematic: bring it up to date first".into());
        }
        let mut board = own.clone();
        take::bring(&mut board, &design, self.shelf.libraries(), offer.part.way == Way::Package)?;
        let references: Vec<&str> = self.references().collect();
        let laid = take::lay(&mut board, own, &references, offer.part.way, compute, watch)?;
        let harms = match &self.before {
            Ok(before) => {
                let after = Report::again(board.clone(), Some(&design), &self.settings, &self.memory)?;
                harms(&Powered { board: &self.base, report: before }, &Powered { board: &board, report: &after }, self.is_laid())
            }
            Err(_) => Vec::new(),
        };
        Ok(Taken { design, board: Some(board), laid, harms, mistakes })
    }
}

/// Whether the schematic has parts or nets that the board lacks.
fn is_behind(board: &Board, wanted: &Board) -> bool {
    let nets = |b: &Board| -> BTreeMap<(String, String), String> {
        let pads = b.footprints.iter().flat_map(|f| f.pads.iter().map(move |p| (f, p)));
        pads.filter(|(_, p)| !p.number.is_empty()).map(|(f, p)| ((f.reference().to_owned(), p.number.clone()), b.nets[p.net.0 as usize].clone())).collect()
    };
    nets(board) != nets(wanted)
}

/// Without an outline no board is simulated.
fn outlined(board: &mut Board) {
    if !ecad_shape::closed::board_area(board, 5_000).area.polygons.is_empty() {
        return;
    }
    let all = board.footprints.iter().map(ecad_update::extent).fold(Rect::EMPTY, Rect::union);
    if all.is_empty() {
        return;
    }
    let all = all.grown(3_000_000);
    let [a, b, c, d] = [all.min.x, all.min.y, all.max.x, all.max.y].map(format_mm);
    let text = format!("(gr_rect (start {a} {b}) (end {c} {d}) (stroke (width 0.05) (type default)) (fill no) (layer \"Edge.Cuts\"))");
    // An old file may not know this shape. Then there is no simulation, and that is told.
    let _ = board.edit("Outline", |e| e.add(&text).map(|_| ()));
}

fn new_mistakes(before: &Design, after: &Design) -> Vec<String> {
    let all = |d: &Design| -> Vec<String> {
        let found = ecad_erc::check(d, &ecad_erc::Settings::of(d), None);
        let found = found.into_iter().filter(|f| f.excluded.is_none() && f.severity != ecad_erc::Severity::Ignore);
        found.map(|f| {
            let about: Vec<&str> = f.items.iter().map(|i| i.name.as_str()).collect();
            if about.is_empty() { f.message } else { format!("{}: {}", f.message, about.join(", ")) }
        }).collect()
    };
    let mut known = all(before);
    let is_new = |m: &String| known.iter().position(|k| k == m).map(|i| known.swap_remove(i)).is_none();
    all(after).into_iter().filter(is_new).collect()
}
