//! Slots, square ends of tracks, and areas to keep free that are made out of drawings.

use crate::app::App;
use crate::document::{Document, Target};
use crate::drawing::Tool;
use crate::settings::NO_NET;
use ecad_board::EditError;
use ecad_draft::{Slot, areas_of, make_round, make_square, square_ends};
use ecad_geom::Nm;
use ecad_scene::Source;
use ecad_sexpr::NodeId;
use std::collections::HashSet;

/// The row at a track.
pub(crate) const ENDS: &str = "Square ends";
/// The row that opens the solder mask over a track.
pub(crate) const BARE: &str = "Bare copper";
/// The row at a slot that says to which net the metal inside belongs.
pub(crate) const PLATED: &str = "Metal inside";
/// Every selected track is asked by itself, and looks at all others.
const MANY: usize = 40;

impl Document {
    /// The slot that a part is.
    pub(crate) fn slot(&self, part: u32) -> Option<Slot> {
        Slot::of(&self.board, &self.board.footprints[part as usize])
    }

    /// Whether a track is square where it ends, or `None` if it ends nowhere.
    pub(crate) fn has_square_ends(&self, node: NodeId) -> Option<bool> {
        if self.selection.len() > MANY {
            return None;
        }
        let (done, could) = square_ends(&self.board, &HashSet::from([node]));
        (could > 0).then_some(done == could)
    }

    /// The selected tracks, or none.
    fn tracks_here(&self, targets: &[Target]) -> HashSet<NodeId> {
        let is_track = |t: &&Target| matches!(**t, Target::Item(i) if matches!(self.item(i).source, Source::Track(_)));
        targets.iter().filter(is_track).map(|t| self.node(*t)).collect()
    }

    pub(crate) fn set_ends(&mut self, targets: &[Target], is_square: bool, label: &str) -> Result<(), EditError> {
        let tracks = self.tracks_here(targets);
        let change = if is_square { make_square(&self.board, &tracks) } else { make_round(&self.board, &tracks) };
        self.change(label, |e| change.apply(e).map(|()| None))
    }

    /// Opens the solder mask over tracks, or closes it. Inside the board there is none.
    pub(crate) fn set_bare(&mut self, targets: &[Target], is_bare: bool, label: &str) -> Result<(), EditError> {
        let tracks = self.tracks_here(targets);
        let all: Vec<_> = self.board.tracks.iter().filter(|t| tracks.contains(&t.node) && t.layer.is_outer_copper()).map(|t| (t.node, t.layer)).collect();
        self.change(label, |e| all.iter().try_for_each(|(n, l)| e.set_track_layer(*n, *l, is_bare)).map(|()| None))
    }

    /// Another width, or another net for the metal inside. The slot stays selected.
    pub(crate) fn set_slot(
        &mut self,
        targets: &[Target],
        width: Option<Nm>,
        net: Option<&str>,
        label: &str,
    ) -> Result<(), EditError> {
        let mut all = Vec::new();
        for t in targets {
            let Target::Part(f) = *t else { continue };
            let Some(mut slot) = self.slot(f) else { continue };
            slot.width = width.unwrap_or(slot.width);
            if let Some(net) = net {
                slot.plated = (net != NO_NET).then(|| net.to_owned());
            }
            all.push((self.board.footprints[f as usize].node, slot));
        }
        self.change(label, |e| {
            let mut new = Vec::new();
            for (old, slot) in &all {
                e.delete(&[*old])?;
                new.push(slot.add(e)?);
            }
            Ok(Some(new))
        })
    }

    pub(crate) fn plated(&self, slot: &Slot) -> String {
        slot.plated.clone().unwrap_or_else(|| NO_NET.to_owned())
    }
}

impl App {
    /// Cuts the slot that was drawn.
    pub(crate) fn put_slot(&mut self) {
        let Some(s) = self.sketch() else { return };
        let &[a, b, ..] = s.corners.as_slice() else { return self.drop_begun() };
        let slot = Slot { ends: [a, b], width: self.habits.slot, plated: None };
        self.drop_begun();
        self.drop_tool();
        self.change(Tool::Slot.label(), |e| Ok(Some(vec![slot.add(e)?])));
    }

    /// Opens the solder mask over the selected tracks, or closes it if it is open over all of them.
    pub(crate) fn open_track_mask(&mut self) {
        let Some(doc) = self.doc.as_mut().filter(|d| !d.is_schematic()) else { return };
        let tracks = doc.tracks_here(&doc.selection);
        let outside: Vec<_> = doc.board.tracks.iter().filter(|t| tracks.contains(&t.node) && t.layer.is_outer_copper()).collect();
        if outside.is_empty() {
            let why = if tracks.is_empty() { "Select tracks first. The solder mask over them goes away" } else { "These tracks lie inside the board, where there is no solder mask" };
            return self.tell(why.to_owned(), false);
        }
        let (count, is_bare) = (outside.len(), !outside.iter().all(|t| t.mask_opening));
        let (targets, label) = (doc.selection.clone(), if is_bare { "Open solder mask over tracks" } else { "Close solder mask over tracks" });
        if let Err(e) = doc.set_bare(&targets, is_bare, label) {
            return self.tell(e.to_string(), true);
        }
        let tracks = if count == 1 { "1 track is".to_owned() } else { format!("{count} tracks are") };
        self.tell(format!("{tracks} {}", if is_bare { "bare copper now. Solder sticks to it, and makes it carry more" } else { "covered again" }), false);
    }

    /// Makes the ends of the selected tracks square, or round if they are square already.
    pub(crate) fn square_track_ends(&mut self) {
        let Some(doc) = self.doc.as_ref().filter(|d| !d.is_schematic()) else { return };
        let tracks = doc.tracks_here(&doc.selection);
        if tracks.is_empty() {
            return self.tell("Select a track first. Its ends get square where nothing goes on".to_owned(), false);
        }
        let square = make_square(&doc.board, &tracks);
        let is_square = !square.is_empty();
        let change = if is_square { square } else { make_round(&doc.board, &tracks) };
        let count = change.len();
        if count == 0 {
            let why = "These tracks go on at both ends: into another track, a via or a wider pad";
            return self.tell(why.to_owned(), false);
        }
        self.change(if is_square { "Square track ends" } else { "Round track ends" }, |e| change.apply(e).map(|()| None));
        let ends = if count == 1 { "1 end is".to_owned() } else { format!("{count} ends are") };
        self.tell(format!("{ends} {} now", if is_square { "square" } else { "round again" }), false);
    }

    /// Makes areas to keep free out of the selected drawings.
    pub(crate) fn keep_drawings_free(&mut self) {
        let Some(doc) = self.doc.as_ref().filter(|d| !d.is_schematic()) else { return };
        let is_drawing = |t: &&Target| matches!(**t, Target::Item(i) if matches!(doc.item(i).source, Source::Shape(_)));
        let is_edge = |t: &Target| {
            let node = doc.node(*t);
            let on_edge = |s: &ecad_board::Shape| s.layers.contains(ecad_board::Layer::EDGE);
            doc.board.shapes.iter().any(|s| s.node == node && on_edge(s))
        };
        let drawings: Vec<Target> = doc.selection.iter().filter(is_drawing).copied().collect();
        if drawings.is_empty() {
            let how = "Select lines or shapes first, on any layer. They become areas without tracks, vias and copper";
            return self.tell(how.to_owned(), false);
        }
        if drawings.iter().any(is_edge) {
            return self.tell("The edge of the board stays what it is. Copper keeps away from it already".to_owned(), true);
        }
        let nodes: Vec<NodeId> = drawings.iter().map(|t| doc.node(*t)).collect();
        let areas = areas_of(&doc.board, &nodes, 0);
        let count = areas.len();
        self.change("Keep-out from drawings", |e| {
            let mut new = Vec::new();
            for area in &areas {
                let text = area.text(|l| e.layer_name(l));
                new.push(e.add(&text)?);
            }
            e.delete(&nodes)?;
            Ok(Some(new))
        });
        let areas = if count == 1 { "1 area is".to_owned() } else { format!("{count} areas are") };
        self.tell(format!("{areas} kept free now. At the right you choose what they forbid"), false);
    }

    /// The width of the slot that was changed last is that of the next one.
    pub(crate) fn remember_slot(&mut self) {
        let Some(doc) = self.doc.as_ref().filter(|d| !d.is_schematic()) else { return };
        if let [Target::Part(f)] = doc.selection[..]
            && doc.board.footprints[f as usize].pads.len() == 1
            && let Some(slot) = doc.slot(f)
        {
            self.habits.slot = slot.width;
        }
    }
}
