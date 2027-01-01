//! Ready blocks: circuits that nearly every board needs, with values that are calculated for it.
//!
//! [`usb_c`] and [`offers`] work out a [`Ready`] block, which says for each part why it has its
//! value and where that comes from, and what has to be checked by a person. [`add`] puts it on a
//! sheet. All numbers about chips are from their datasheets, in `chips.rs`.

mod calm;
mod chips;
mod control;
pub(crate) mod draw;
pub(crate) mod lay;
mod found;
mod offers;
mod pair;
mod power;
mod sketch;
mod supply;
mod usb;
mod values;

pub use offers::{HINT, Offer, Wish, offer_with, offers, read, table};
pub use calm::{CALM, Circuit, Curves, SWINGS, Steady};
pub use chips::Way;
pub use control::{Bank, Jump, Margin, Parts};
pub use found::{Change, Looked, Own, Told, look, make_calm};
pub use lay::AREA;
pub use supply::{Figures, HOTTEST, Supply};
pub use usb::{UsbC, usb_c};

use ecad_say::{Said, word};
use crate::put::Put;
use crate::{Refusal, file_name, put};
use draw::Drawing;
use ecad_geom::Pt;
use ecad_edit::EditError;
use ecad_helper::ports::join_supplies;
use ecad_schematic::{Design, Item, Nets, PinKind};
use std::path::Path;

/// A block that was worked out and is not on a sheet yet.
#[derive(Clone, Debug)]
pub struct Ready {
    pub title: Said,
    /// What it does, in one line.
    pub summary: Said,
    /// The same without its title.
    pub about: Said,
    /// The parts, without references as long as it is not on a sheet.
    pub notes: Vec<Note>,
    /// What cannot be known from the datasheets, or was not asked.
    pub check: Vec<Said>,
    /// What a supply does, by calculation.
    pub figures: Option<Figures>,
    /// The curves of its control loop, if they are known.
    pub curves: Option<Curves>,
    drawing: Drawing,
}

/// Why a part is there.
#[derive(Clone, Debug, PartialEq)]
pub struct Note {
    pub reference: String,
    pub role: &'static str,
    pub value: String,
    pub why: Said,
}

impl Ready {
    pub(crate) fn new(
        title: Said,
        summary: Said,
        check: Vec<Said>,
        mut drawing: Drawing,
        at: draw::At,
    ) -> Ready {
        let real = drawing.items.iter().filter(|i| !i.role.is_empty());
        let notes: Vec<Note> = real
            .map(|i| Note {
                reference: String::new(),
                role: i.role,
                value: i.value.clone(),
                why: i.why.clone(),
            })
            .collect();
        // The page explains itself, also to those who open it in another program. Files are in English.
        let mut words = summary.english().to_owned();
        for same in notes.chunk_by(|a, b| a == b) {
            let count = if same.len() > 1 { format!("{} x ", same.len()) } else { String::new() };
            let n = &same[0];
            words.push_str(&format!("\n- {}, {count}{}: {}", n.role, n.value, n.why.english()));
        }
        if !check.is_empty() {
            words.push_str("\n\nTo check:");
            check.iter().for_each(|c| words.push_str(&format!("\n- {}", c.english())));
        }
        drawing.words = (words, at);
        Ready { title, about: summary.clone(), summary, notes, check, figures: None, curves: None, drawing }
    }
}

/// Whether something on the net of this name says that it is a source.
fn has_source(design: &Design, name: &str) -> bool {
    let nets = Nets::new(design);
    let is_source = |item: &Item| match *item {
        Item::Pin { part, pin } => {
            let pin = design.pin(&design.parts[part as usize], pin as usize);
            pin.is_some_and(|p| p.kind == PinKind::PowerOut)
        }
        _ => false,
    };
    nets.all.iter().any(|n| n.name == name && n.items.iter().any(|(_, i)| is_source(i)))
}

/// Puts a ready block on a sheet, as a box with a page of its own, in one step to undo. Ground is
/// connected by its sign. What it makes gets the symbol of its voltage, and feeds what can run from it; other pins
/// are open. Gives the notes with the references.
pub fn add(
    design: &mut Design,
    sheet: usize,
    ready: &Ready,
    near: Option<Pt>,
) -> Result<(Put, Vec<Note>), Refusal> {
    let parent = design.sheets[sheet].page;
    let folder = design.pages[parent].0.parent().unwrap_or(Path::new("")).to_owned();
    let stem = ready.title.english().to_owned();
    let path = std::iter::once(stem.clone())
        .chain((2..).map(|k| format!("{stem} {k}")))
        .map(|name| folder.join(file_name(&name)))
        .find(|path| design.can_add_page(path) && !path.exists())
        .unwrap_or_default();
    let flag = !has_source(design, "GND");
    let (page, order) = ready.drawing.page(&design.pages[parent].1, &path, flag)?;
    let new = vec![(path.clone(), page)];
    let mut why = None;
    let done = design.as_one(word!("Add a block"), |design| {
        let refused = |e| {
            why = Some(e);
            EditError::Stopped
        };
        let mut put = put::add(design, sheet, &path, new, ready.title.english(), near).map_err(refused)?;
        // Without room for the symbols, its pins stay open.
        put.runs = join_supplies(design, sheet).unwrap_or_default();
        Ok(put)
    });
    let put = done.map_err(|e| why.unwrap_or(Refusal::Edit(e)))?;
    // Signs come after or between the parts, and have no note.
    let place =
        |item: usize| ready.drawing.items[..item].iter().filter(|i| !i.role.is_empty()).count();
    let mut notes = ready.notes.clone();
    for (reference, item) in put.parts.iter().zip(order) {
        if let Some(note) = notes.get_mut(place(item)) {
            note.reference = reference.clone();
        }
    }
    Ok((put, notes))
}
