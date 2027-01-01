//! Makes a board of a schematic, or brings one up to date, with all parts placed and connected.

use crate::doubts::{About, Doubt, count, doubts};
use crate::ground::{add_ground, add_ground_inside};
use crate::jumpers::bridge;
use crate::spread::add_heat_areas;
use crate::holes::widen_holes;
use crate::trim::trim_print;
use crate::ready::{marked, ready_with as prepared};
use crate::smaller::{Heat, Swap, shrink};
use ecad_arrange::title::print_title;
use ecad_arrange::{Form, Options, Trial, fit, names, signs, place_and_route_with, place_art, smallest};
use ecad_autoroute::wishes::Wishes;
use ecad_autoroute::{ground_vias, route_as_wished};
use ecad_blocks::Layouts;
use ecad_board::{Board, EditError, Footprint, NetId};
use ecad_classes::Plan;
use ecad_compute::{Compute, Watch};
use ecad_library::Libraries;
use ecad_repeat::Fresh;
use ecad_roles::{Drawn, Roles};
use ecad_rules::Rules;
use ecad_schematic::{Audience, Design, Nets};
use ecad_sexpr::NodeId;
use ecad_shape::Places;
use ecad_update::Report;
use std::borrow::Cow;
use std::collections::HashSet;

/// What came of it.
pub struct Built {
    pub board: Board,
    /// What the schematic changed on the board.
    pub update: Report,
    /// What is left to people. Nothing if the board can be made.
    pub doubts: Vec<Doubt>,
    /// How many copper layers a new board got and why.
    pub layers: Option<String>,
    /// How wide the tracks of its fast signals are and why, and which of them are equally long. The
    /// board goes by it already; [`ecad_classes::keep`] writes it to the project once it is saved.
    pub signals: Plan,
    /// What was done for the mains or an isolation, such as slots between pins, and what would be good besides.
    pub notes: Vec<String>,
    /// Parts that got a smaller package than the schematic says.
    pub swaps: Vec<Swap>,
}

/// How a board is made, for those who want something else than usual.
#[derive(Clone, Copy)]
pub struct Wish<'a> {
    pub update: &'a ecad_update::Options,
    /// Nobody placed the parts that are on the board yet, so all of them get a new place.
    pub anew: bool,
    /// How many copper layers a new board gets. `None` takes the best, see [`crate::stacks`].
    pub layers: Option<usize>,
    pub how: How<'a>,
    /// Finished layouts that are kept with pages of the schematic. Their footprints are among the libraries.
    pub layouts: &'a Layouts,
    /// Gets to see the board now and then on its way. May be called by several threads at once.
    pub show: &'a (dyn Fn(&Board) + Sync),
}

/// What a new board is like that nobody drew an edge for.
#[derive(Clone, Copy, Default)]
pub struct How<'a> {
    pub form: Form,
    /// As small as everything still fits and gets connected.
    pub small: bool,
    /// Only boards smaller than so many square millimetres are of use, if it is to be small.
    pub below: Option<f64>,
    /// Parts may go to both sides.
    pub both_sides: bool,
    /// The factory fills and caps vias, so they may be in the pads of parts.
    pub vias_in_pads: bool,
    /// The outer sheets are thin enough for a laser, so that vias may end inside the board.
    pub lasers: bool,
    /// The parts get more room and hot ones keep away from each other.
    pub cool: bool,
    /// Resistors and capacitors get the smallest package that does, by the heat they make.
    pub(crate) swaps: Option<&'a Heat>,
}

/// How much larger than its parts a board is that is to stay cool, and how much more warmth matters.
const COOL: (f64, f64) = (2.6, 5.0);
/// Where the search for the smallest board begins.
const SMALL: f64 = 1.5;

impl How<'_> {
    fn options(&self) -> Options {
        let usual = Options::default();
        let room = match (self.small, self.cool) {
            (true, _) => SMALL,
            (_, true) => COOL.0,
            _ => usual.room,
        };
        let warmth = if self.cool { COOL.1 } else { usual.warmth };
        Options { form: self.form, both_sides: self.both_sides, vias_in_pads: self.vias_in_pads, room, warmth, ..usual }
    }
}

/// Puts all parts of a schematic on a board and connects them. On a board that has parts already,
/// these and their tracks stay where they are, and only new ones get a place. If `watch` is
/// stopped, connections stay open.
pub fn build(
    design: &Design,
    board: Board,
    libraries: &Libraries,
    compute: &Compute,
    watch: &Watch,
) -> Result<Built, EditError> {
    let wish = Wish { update: &ecad_update::Options::default(), anew: false, layers: None, how: How::default(), layouts: &Layouts::default(), show: &|_| {} };
    build_with(design, board, libraries, wish, compute, watch)
}

/// The same with a wish.
pub fn build_with(
    design: &Design,
    mut board: Board,
    libraries: &Libraries,
    wish: Wish,
    compute: &Compute,
    watch: &Watch,
) -> Result<Built, EditError> {
    board = marked(board);
    // Parts that wait beside the board get their place too.
    let mut there = crate::ready::placed(&board);
    if wish.anew {
        there.clear();
    }
    if board.footprints.is_empty() {
        board = crate::ready::titled(board, design);
    }
    let mut components = design.components(&Nets::new(design), Audience::Board);
    let swaps = wish.how.swaps.map_or_else(Vec::new, |heat| shrink(&mut components, libraries, heat));
    let variants = design.variants();
    let update = ecad_update::apply(&mut board, &components, &variants, libraries, &wish.update.for_design(design))?;
    if !there.is_empty() {
        board.edit_along("Print names", ecad_arrange::names::obey)?;
    }

    let (mut layers, mut tight, mut signals, mut notes) = (None, None, Plan::default(), Vec::new());
    let nodes = board.footprints.iter().map(|f| f.node);
    let new: HashSet<NodeId> = nodes.filter(|n| !there.contains(n)).collect();
    let mut printed = new.clone();
    let mut before = board.clone();
    let (mut gets_ground, mut taken) = (false, HashSet::new());
    if !new.is_empty() {
        (wish.show)(&board);
        let is_new = there.is_empty();
        let drawn = Drawn::of(design);
        // Tracks of a finished layout may lie on inner layers.
        let most = if is_new && wish.layers.is_none() && !wish.how.small { wish.layouts.layers() } else { 0 };
        let first = (most > 2).then(|| board.clone());
        let mut ready = prepared(board, &drawn, is_new, wish.layers, wish.how.lasers)?;
        if let Some(board) = first.filter(|_| copper_layers(&ready.board) < most) {
            ready = prepared(board, &drawn, is_new, Some(most), wish.how.lasers)?;
        }
        let bare = ready.board.clone();
        before = bare.clone();
        if is_new {
            // With other layers it is a new file.
            printed = ready.board.footprints.iter().map(|f| f.node).collect();
        }
        // What is finished elsewhere comes with its tracks. On a new board it gets its place like a part does.
        let mut fresh = Vec::new();
        if !wish.how.small {
            let how = if is_new { ecad_repeat::Wish::Beside } else { ecad_repeat::Wish::Best };
            fresh = wish.layouts.lay_out(&mut ready.board, &printed, how)?;
        }
        let has_place = |f: &&Fresh| f.place != ecad_repeat::Place::Beside;
        let settled: HashSet<NodeId> = fresh.iter().filter(has_place).flat_map(|f| f.parts.iter().copied()).collect();
        let only = (!is_new).then(|| new.difference(&settled).copied().collect::<HashSet<_>>());
        let with_ground = |b: &mut Board| {
            ready.add_ground(b)?;
            (wish.show)(b);
            Ok(())
        };
        let mut options = Options { only, splits: wish.how.small, ..wish.how.options() };
        let mut found: Vec<Trial> = if wish.how.small && is_new {
            let below = wish.how.below;
            smallest(&ready.board, &ready.roles, &options, below, compute, watch, &with_ground)?.into_iter().collect()
        } else if options.only.as_ref().is_some_and(HashSet::is_empty) {
            Vec::new()
        } else {
            place_and_route_with(&ready.board, &ready.roles, &options, compute, watch, &with_ground)?
        };
        // Large pieces are harder to find room for than many small parts.
        let is_open = |f: &[Trial]| f.first().is_none_or(|t| t.left() > 0);
        if fresh.iter().any(|f| !has_place(&f)) && is_open(&found) && !watch.is_stopped() {
            let apart = Options { only: (!is_new).then(|| new.clone()), splits: true, ..options.clone() };
            let other = place_and_route_with(&bare, &ready.roles, &apart, compute, watch, &with_ground)?;
            let left = |f: &[Trial]| f.first().map_or(usize::MAX, Trial::left);
            if left(&other) < left(&found) {
                let names: Vec<String> = fresh.iter().map(|f| f.name.clone()).collect();
                notes.push(format!("{} could not keep the finished layout, as connections would stay open", ecad_repeat::listed(&names)));
                (found, options, ready.board) = (other, apart, bare);
                fresh.clear();
            }
        }
        if found.is_empty() && wish.how.small {
            let text = "No smaller board got a place for everything and all connections".to_owned();
            let doubts = vec![Doubt { about: About::Outline, text, nodes: Vec::new() }];
            return Ok(Built { board: ready.board, update, doubts, layers: ready.layers, signals: ready.signals, notes: ready.rooms, swaps });
        }
        board = match found.first() {
            Some(best) => best.finished()?,
            None => ready.board.clone(),
        };
        layers = ready.layers.clone();
        signals = ready.signals.clone();
        gets_ground = ready.gets_ground;
        taken = fresh.iter().flat_map(|f| f.others.iter().copied()).collect();
        // All of them are on the board now.
        fresh.iter_mut().filter(|f| f.place == ecad_repeat::Place::Beside).for_each(|f| f.place = ecad_repeat::Place::Free);
        notes.extend(Some(ecad_repeat::told(&fresh)).filter(|t| !t.is_empty()));
        notes.extend(ready.rooms.iter().cloned());
        if found.first().is_some_and(|f| !f.proposal.no_room.is_empty()) {
            watch.begin("finding out what would fit");
            let look = || fit(&ready.board, &ready.roles, &options, &|_| !watch.is_stopped());
            tight = compute.pool.install(look).filter(|f| !f.is_good());
        }
        (wish.show)(&board);
    }
    // These are new, so nobody left them without words on purpose.
    if !printed.is_empty() && !signs::labelled(&board).is_empty() {
        print_words(&mut board, &printed)?;
    }
    let (mut board, homeless) = complete(board, &before, &printed, gets_ground, compute, watch)?;
    let ends = ecad_repeat::loose_ends(&board, &taken);
    if !ends.is_empty() {
        board.edit("Leave out loose ends", |e| e.delete(&ends))?;
        let poured = ecad_fill::refill(board.clone());
        board.edit("Fill zones", |e| poured.store(e))?;
    }

    watch.begin("checking the board");
    let mut all: Vec<Doubt> = missing_doubt(&missing_parts(&update)).into_iter().collect();
    if let Some(fit) = tight {
        all.push(Doubt { about: About::Outline, text: fit.text(), nodes: Vec::new() });
    }
    all.extend(homeless);
    all.extend(doubts(&board, false));
    let roles = Roles::with_hints(&board, &Drawn::of(design));
    notes.extend(ecad_metal::warnings(&board));
    let is_open = all.iter().any(|d| matches!(d.about, About::Connections));
    notes.extend(crate::jumpers::told_of_jumpers(&board, is_open));
    notes.extend(ecad_isolation::hints(&board, &roles));
    notes.extend(crate::distances::told_of_distances(&board, &roles));
    notes.extend(ecad_autoroute::short::told_of(&board));
    notes.extend(told_of_names(&before, &board, &printed));
    Ok(Built { board, update, doubts: all, layers, signals, notes, swaps })
}

fn copper_layers(board: &Board) -> usize {
    board.layers.iter().filter(|l| l.layer.is_copper()).count()
}

/// Does what a board needs once its parts have their places and most of its tracks: lays what is open, gives
/// ground to inner layers if `gets_ground`, fills the areas, and prints words at the connectors and the logos
/// among the parts that were `placed` where there is room. Of their names it prints those that help, but none that
/// was hidden `before`. Says if there is no room for a logo.
pub fn complete(
    mut board: Board, before: &Board, placed: &HashSet<NodeId>, gets_ground: bool, compute: &Compute, watch: &Watch,
) -> Result<(Board, Option<Doubt>), EditError> {
    let mut placed = Cow::Borrowed(placed);
    if board.footprints.iter().any(|f| !f.pads.is_empty()) {
        // Nothing happens here if the search for places has laid them already.
        let roles = Roles::of(&board);
        ecad_lamp::lay_lights(&mut board, &roles)?;
        // What people laid stays as it is, and so do the lights in their pattern.
        let fixed: HashSet<NodeId> = board.tracks.iter().map(|t| t.node).chain(board.vias.iter().map(|v| v.node)).collect();
        watch.begin("laying what is still open");
        let mut has_areas = board.zones.iter().any(|z| z.keepout.is_none());
        let rules = Rules::load(&board, &Places::new(&board));
        ecad_intent::join_strong_pads(&mut board, &rules)?;
        // Tracks of the mains need room on the other layers, too. That takes copper of areas away that other
        // pads hang on, which get tracks then.
        const ROUNDS: usize = 3;
        let mut laid = HashSet::new();
        let mut was_open = false;
        let mut open = Vec::new();
        for _ in 0..ROUNDS {
            let is_isolated = has_areas && ecad_isolation::free_areas(&mut board)?;
            let rules = Rules::load(&board, &Places::new(&board));
            // Vias between ground areas come at the end, where these are for good, and equal tracks once there are all.
            let wishes = Wishes { no_ground_vias: true, no_alike: true, ..Wishes::of(&board).0 };
            let routed = route_as_wished(&board, &rules, &wishes, compute, watch);
            was_open |= !routed.open.is_empty() || !routed.copper.tracks.is_empty();
            let copper = routed.copper;
            open = routed.open;
            let is_done = copper.tracks.is_empty() && copper.vias.is_empty();
            copper.add_to(&mut board)?;
            laid.extend(copper.nets());
            if is_done || !is_isolated {
                break;
            }
        }
        if ecad_board::is_on_metal(&board.doc) && !open.is_empty() {
            watch.begin("putting bridges where one layer is not enough");
            let fixed = before.tracks.iter().map(|t| t.node).collect();
            let there: HashSet<NodeId> = board.footprints.iter().map(|f| f.node).collect();
            bridge(&mut board, &open, &fixed, compute, watch)?;
            placed.to_mut().extend(board.footprints.iter().map(|f| f.node).filter(|n| !there.contains(n)));
        }
        if !watch.is_stopped() {
            watch.begin("routing equal circuits alike");
            ecad_autoroute::alike::of_routed(&mut board, &fixed, compute, watch)?;
        }
        ecad_flex::lay_new(&mut board, &laid)?;
        // While something was open, no track got its length yet. That is worth a little more than the time there was.
        if was_open {
            laid.extend(new_tracks(&board, before));
        }
        if !laid.is_empty() && !watch.is_given_up() && !Wishes::of(&board).0.no_lengths {
            watch.begin("matching the lengths");
            ecad_tune::tune_new(&mut board, laid)?;
        }
        if gets_ground {
            let roles = Roles::of(&board);
            if ecad_board::is_on_metal(&board.doc) {
                has_areas |= add_ground(&mut board, &roles)?;
            }
            add_ground_inside(&mut board, &roles)?;
            has_areas |= add_heat_areas(&mut board, &roles)? > 0;
        }
        if has_areas {
            ecad_isolation::free_areas(&mut board)?;
        }
        let rules = Rules::load(&board, &Places::new(&board));
        ground_vias(&board, &rules, compute, watch).add_to(&mut board)?;
    }
    let placed = &*placed;
    watch.begin("filling the copper areas");
    let poured = ecad_fill::refill(board.clone());
    board.edit("Fill zones", |e| poured.store(e))?;
    let is_mended = !watch.is_stopped() && !Wishes::of(&board).0.no_supply_areas && {
        let rules = Rules::load(&board, &Places::new(&board));
        !crate::pools::add_supply_areas(&mut board, &rules, None)?.is_empty()
    };
    if !is_mended && !board.zones.is_empty() {
        crate::spokes::mend(&mut board)?;
    }
    // Where somebody printed such words, the rest is left blank on purpose.
    if signs::labelled(&board).is_empty() {
        print_words(&mut board, placed)?;
    }
    let homeless = place_art(&mut board, placed)?;
    let which = names::wanted(before);
    let shown: HashSet<NodeId> = before.footprints.iter().filter(|f| names::is_named(f)).map(|f| f.node).collect();
    board.edit("Choose the printed names", |e| names::print_names(e, placed, which, Some(&shown)).map(|_| ()))?;
    if gets_ground && which != names::Which::None {
        print_title(&mut board)?;
    }
    widen_holes(&mut board, placed)?;
    trim_print(&mut board, placed)?;
    let of = |n: &NodeId| board.footprints.iter().find(|f| f.node == *n).map(|f| f.reference().to_owned());
    let names: Vec<String> = homeless.iter().filter_map(of).collect();
    let text = format!("There is no free place to print {}, so it lies where the schematic left it", names.join(", "));
    let doubt = (!homeless.is_empty()).then_some(Doubt { about: About::Outline, text, nodes: homeless });
    Ok((board, doubt))
}

/// The nets that have tracks now and had none `before`.
fn new_tracks(board: &Board, before: &Board) -> HashSet<NetId> {
    let name = |b: &Board, n: NetId| b.nets[n.0 as usize].clone();
    let old: HashSet<String> = before.tracks.iter().map(|t| name(before, t.net)).collect();
    board.tracks.iter().map(|t| t.net).filter(|&n| !old.contains(&name(board, n))).collect()
}

/// What became of the names of small parts, if they had to go.
fn told_of_names(before: &Board, board: &Board, placed: &HashSet<NodeId>) -> Option<String> {
    if names::wanted(before) != names::Which::Auto {
        return None;
    }
    let had: HashSet<NodeId> = before.footprints.iter().filter(|f| names::is_named(f)).map(|f| f.node).collect();
    let is_gone = |f: &&Footprint| placed.contains(&f.node) && had.contains(&f.node) && !names::is_named(f) && names::Need::of(f) == names::Need::Small;
    let n = board.footprints.iter().filter(is_gone).count();
    (n >= names::HABIT).then(|| format!("The names of {n} small parts are not printed, as they stand too close together. The drawing for assembly has them all"))
}

/// Prints at some parts what to plug in where.
fn print_words(board: &mut Board, placed: &HashSet<NodeId>) -> Result<(), EditError> {
    let roles = Roles::of(board);
    let words: Vec<signs::Sign> = signs::signs(board, &roles).into_iter().filter(|s| placed.contains(&s.part)).collect();
    if words.is_empty() {
        return Ok(());
    }
    board.edit("Print words at connectors", |e| signs::print(e, &roles, &words).map(|_| ()))
}

impl Built {
    /// The names of the parts of the schematic that are not on the board, as they have no footprint.
    pub fn missing(&self) -> Vec<&str> {
        missing_parts(&self.update)
    }
}

pub(crate) fn missing_doubt(missing: &[&str]) -> Option<Doubt> {
    let n = count(missing.len(), "part of the schematic is", "parts of the schematic are");
    let text = format!("{n} not on the board: {}", missing.join(", "));
    (!missing.is_empty()).then_some(Doubt { about: About::Schematic, text, nodes: Vec::new() })
}

/// Parts for which there was no footprint.
pub(crate) fn missing_parts(update: &Report) -> Vec<&str> {
    use ecad_update::NoteKind::{FootprintNotFound, NoFootprint};
    let notes = update.notes.iter();
    let missing = notes.filter(|n| matches!(n.kind, NoFootprint | FootprintNotFound { .. }));
    missing.map(|n| n.reference.as_str()).collect()
}
