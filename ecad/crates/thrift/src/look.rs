//! Looks at a board and says what of it costs more than it has to.

use crate::price::{Prices, What};
use ecad_stackup::offer;
use crate::values::{InPackages, Join, joins};
use ecad_board::{Board, Layer, NetId, PadKind, ViaKind};
use ecad_finish::{Factory, Film, Of, SPECIAL, Sort, Suits, suits};
use ecad_geom::{MM, Nm, Rect};
use ecad_outline::{Form, find};
use ecad_roles::{Kind as Part, Roles};
use ecad_schematic::Design;
use ecad_sexpr::NodeId;
use ecad_shape::closed::{board_area, courtyard};
use ecad_shape::item::pad_copper;
use ecad_say::{Said, say, word};
use ecad_table::short;

/// What a hint is about.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Kind {
    Holes,
    Vias,
    Size,
    Side,
    Names,
    Values,
    Packages,
    Fine,
    Layers,
    Legs,
    Panel,
}

impl Kind {
    pub const ALL: [Kind; 11] = [
        Kind::Holes,
        Kind::Vias,
        Kind::Size,
        Kind::Side,
        Kind::Names,
        Kind::Values,
        Kind::Packages,
        Kind::Fine,
        Kind::Layers,
        Kind::Legs,
        Kind::Panel,
    ];

    /// In a command.
    pub fn word(self) -> &'static str {
        match self {
            Kind::Holes => "holes",
            Kind::Vias => "vias",
            Kind::Size => "size",
            Kind::Side => "side",
            Kind::Names => "names",
            Kind::Values => "values",
            Kind::Packages => "packages",
            Kind::Fine => "fine",
            Kind::Layers => "layers",
            Kind::Legs => "legs",
            Kind::Panel => "panel",
        }
    }
}

/// How far from the usual something is.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Stage {
    Usual,
    OneUp,
    /// Less than the factory makes by its page.
    Special,
}

impl Stage {
    pub fn words(self) -> &'static str {
        match self {
            Stage::Usual => word!("usual"),
            Stage::OneUp => word!("one step up"),
            Stage::Special => word!("special"),
        }
    }
}

/// A size between the steps of a factory, in millimetres.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Step {
    pub is: f64,
    pub usual: f64,
    /// The end of the step above the usual.
    pub least: f64,
}

impl Step {
    pub fn stage(&self) -> Stage {
        // Rounding in files must not make a size too small.
        let is = self.is + 1e-4;
        match () {
            () if is >= self.usual => Stage::Usual,
            () if is >= self.least => Stage::OneUp,
            () => Stage::Special,
        }
    }

    /// All steps in one line, for whoever wants to know where the limits are.
    pub fn scale(&self) -> Said {
        let [usual, least] = [self.usual, self.least].map(|v| (v * 1e3).round() / 1e3);
        match least < usual {
            true => say!("{usual} mm and more is usual, down to {least} mm is one step up, less is special"),
            false => say!("{usual} mm and more is usual, less is special"),
        }
    }
}

/// What [`crate::prove`] can do about a hint.
#[derive(Clone, PartialEq, Debug)]
pub(crate) enum Todo {
    Nothing,
    /// Holes of this size, in vias that are at least this wide and have this much copper around the hole.
    Holes { hole: Nm, via: Nm, ring: Nm },
    Through,
    Values,
    /// The board gets these bounds.
    Size { to: Rect, radius: Nm },
}

/// Something that costs more than it has to.
#[derive(Clone, PartialEq, Debug)]
pub struct Hint {
    pub kind: Kind,
    /// What it is, in a few words.
    pub title: Said,
    /// Why it costs, and what to do. Whole sentences.
    pub text: Said,
    /// What it is about, on the board.
    pub nodes: Vec<NodeId>,
    /// Single things that it is about, one line for each.
    pub rows: Vec<Said>,
    pub step: Option<Step>,
    /// For one order, if anybody told a price.
    pub saves: Option<f64>,
    /// What a person could type in a price for.
    pub priced: Option<What>,
    /// Values that would become one. What is taken out of here stays as it is.
    pub joins: Vec<Join>,
    pub(crate) todo: Todo,
}

impl Hint {
    fn new(kind: Kind, title: Said, text: Said) -> Hint {
        let (nodes, joins, rows) = (Vec::new(), Vec::new(), Vec::new());
        Hint { kind, title, text, nodes, rows, step: None, saves: None, priced: None, joins, todo: Todo::Nothing }
    }

    fn costs(mut self, prices: &Prices, what: What, count: usize) -> Hint {
        (self.saves, self.priced) = (prices.get(what).map(|p| p * count as f64), Some(what));
        self
    }

    /// Whether one click can change it.
    pub fn can_change(&self) -> bool {
        self.todo != Todo::Nothing && !(self.todo == Todo::Values && self.joins.is_empty())
    }
}

#[derive(Clone, Debug)]
pub struct Found {
    /// What saves most first, as far as that is known.
    pub hints: Vec<Hint>,
    /// How many kinds of parts a machine is loaded with.
    pub kinds: usize,
    /// What the factory can't make at all comes before what it costs.
    pub cannot: Vec<Said>,
}

fn mm(v: Nm) -> f64 {
    f64::from(v) / f64::from(MM)
}

fn nm(v: f64) -> Nm {
    (v * f64::from(MM)).round() as Nm
}

fn round(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}


/// So much copper stays around a hole that is made larger. Less is hard to hit for the drill.
const RING: f64 = 0.1;

/// What could be cheaper about a board at this factory. `design` is its schematic, if there is one. Fails with words if
/// the rules of the board can't be read.
pub fn look(board: &Board, design: Option<&Design>, factory: &Factory, prices: &Prices) -> Result<Found, Said> {
    let sort = Sort::of(board);
    let suited = suits(board)?.into_iter().find(|s| s.factory.name == factory.name);
    let roles = Roles::of(board);
    let joins = joins(board, design);
    let mut hints = Vec::new();
    hints.extend(holes(board, factory, sort, prices));
    hints.extend(vias(board, suited.as_ref(), prices));
    hints.extend(size(board, &roles, factory, sort, prices));
    hints.extend(side(board, prices));
    hints.extend(values(board, joins.same, Kind::Names, prices));
    hints.extend(values(board, joins.near, Kind::Values, prices));
    hints.extend(packages(board, &joins.packages, prices));
    hints.extend(fine(board, factory, sort, suited.as_ref(), prices));
    hints.extend(layers(board, &roles, sort, prices));
    hints.extend(legs(board, &roles, prices));
    hints.extend(panel(board));
    // Nobody told what these cost, but it is more than loading a kind of part.
    let weight = |h: &Hint| h.saves.unwrap_or(if h.kind == Kind::Panel { 0.0 } else { 20.0 });
    hints.sort_by(|a, b| weight(b).total_cmp(&weight(a)).then(a.kind.cmp(&b.kind)));
    let cannot = suited.map_or(Vec::new(), |s| s.no.into_iter().map(|p| p.text).collect());
    Ok(Found { hints, kinds: joins.kinds, cannot })
}

fn holes(board: &Board, factory: &Factory, sort: Sort, prices: &Prices) -> Option<Hint> {
    let steps = factory.steps(sort)?;
    let [usual, least] = steps.hole;
    let is_small = |v: Nm| v > 0 && mm(v) + 1e-4 < usual;
    let vias: Vec<_> = board.vias.iter().filter(|v| v.kind == ViaKind::Through && is_small(v.drill)).collect();
    let in_parts: Vec<(&str, &ecad_board::Pad, Nm)> = (board.footprints.iter())
        .flat_map(|f| f.pads.iter().map(move |p| (f, p)))
        .filter_map(|(f, p)| {
            let size = p.drill.as_ref()?.size;
            Some((f.reference(), p, size.x.min(size.y)))
        })
        .filter(|p| is_small(p.2))
        .collect();
    let smallest = vias.iter().map(|v| v.drill).chain(in_parts.iter().map(|p| p.2)).min()?;
    let all = board.vias.len() + board.footprints.iter().flat_map(|f| &f.pads).filter(|p| p.drill.is_some()).count();
    let few = vias.len() + in_parts.len();
    let title = match few {
        1 => say!("One hole of {} mm", mm(smallest)),
        _ => say!("{few} holes under {usual} mm, down to {} mm", mm(smallest)),
    };
    let mut names: Vec<String> = in_parts.iter().map(|p| p.0.to_owned()).collect();
    names.sort();
    names.dedup();
    names.retain(|n| !n.is_empty() && !n.ends_with('*') && !n.ends_with('?'));
    let of = if names.is_empty() { say!("parts without a name") } else { Said::name(short(&names)) };
    let help = match in_parts.len() {
        0 => say!(
            "Of {all} hole on the board. The price goes by the smallest, so it only helps if all become {usual} mm.|\
             Of {all} holes on the board. The price goes by the smallest, so it only helps if all become {usual} mm."
        ),
        n => say!(
            "{n} of them are in footprints of {of}, and the price goes by the smallest hole. So first take a footprint there with holes of {usual} mm."
        ),
    };
    let mut hint = Hint::new(Kind::Holes, title, help).costs(prices, What::SmallHoles, 1);
    hint.nodes = vias.iter().map(|v| v.node).chain(in_parts.iter().map(|p| p.1.node)).collect();
    hint.step = Some(Step { is: mm(smallest), usual, least });
    if in_parts.is_empty() {
        let ring = (steps.ring[0]).max(RING);
        hint.todo = Todo::Holes { hole: nm(usual), via: nm(steps.via), ring: nm(ring) };
    }
    Some(hint)
}

fn vias(board: &Board, suited: Option<&Suits>, prices: &Prices) -> Option<Hint> {
    let short: Vec<NodeId> = board.vias.iter().filter(|v| matches!(v.kind, ViaKind::Blind | ViaKind::Buried)).map(|v| v.node).collect();
    let micro = board.vias.iter().filter(|v| v.kind == ViaKind::Micro).count();
    if short.is_empty() && micro == 0 {
        return None;
    }
    let none = suited.is_some_and(|s| s.no.iter().any(|p| p.text.contains("inside the board")));
    let title = say!("{n} via ends inside the board|{n} vias end inside the board", n = short.len() + micro);
    let why = match none {
        true => say!("This factory makes only vias that go through."),
        false => say!("The board is pressed and drilled several times for them. Vias that go through cost nothing extra."),
    };
    let text = match micro {
        0 => why,
        n => why.then(
            say!("{n} is drilled by laser, which a usual hole can't replace.|{n} are drilled by laser, which a usual hole can't replace."),
            " ",
        ),
    };
    let mut hint = Hint::new(Kind::Vias, title, text).costs(prices, What::ShortVias, 1);
    if micro == 0 {
        hint.todo = Todo::Through;
    }
    hint.nodes = short;
    Some(hint)
}

/// From a part at the edge that people plug into or press, the edge can't go away.
const REACHED: Nm = 6 * MM;
/// What stays free between the edge and what is next to it.
const FREE: Nm = MM / 2;
/// A board that is over the cheap size by more than this is not meant to be small.
const OVER: f64 = 30.0;

fn size(board: &Board, roles: &Roles, factory: &Factory, sort: Sort, prices: &Prices) -> Option<Hint> {
    // Only one of them has a price for small boards. The others count the area.
    if factory.name != "JLCPCB" || sort.film != Film::None || sort.layers > 4 {
        return None;
    }
    let found = find(board)?;
    let (w, h) = found.bounds.size();
    let is = [w as f64, h as f64].map(|v| v / f64::from(MM));
    let over = is.map(|v| v - SPECIAL);
    if over.iter().all(|v| *v <= 1e-4) || over.iter().any(|v| *v > OVER) {
        return None;
    }
    let sides: Vec<f64> = over.iter().filter(|v| **v > 1e-4).map(|v| round(*v)).collect();
    let title = match sides[..] {
        [a, b] => say!("The board is {a} mm and {b} mm over the cheap size"),
        _ => say!("The board is {} mm over the cheap size", sides[0]),
    };
    let text = say!("It is {} × {} mm. Up to {SPECIAL} × {SPECIAL} mm there is a special price.", round(is[0]), round(is[1]));
    let mut hint = Hint::new(Kind::Size, title, text).costs(prices, What::Oversize, 1);
    hint.nodes.clone_from(&found.edge);
    let Some(Form::Rectangle { radius, .. }) = found.form else {
        hint.text = hint.text.then(say!("Its shape is not a plain rectangle, so change it by hand under Board shape."), " ");
        return Some(hint);
    };
    let more = match smaller(board, roles, found.bounds, over) {
        Ok(to) => {
            hint.todo = Todo::Size { to, radius };
            say!("The strip that would go is empty. If a case is made for this board, look whether it still fits.")
        }
        Err(why) => why,
    };
    hint.text = hint.text.then(more, " ");
    Some(hint)
}

/// The bounds without empty strips, so that nothing is over any more.
fn smaller(board: &Board, roles: &Roles, now: Rect, over: [f64; 2]) -> Result<Rect, Said> {
    let mut used = Rect::EMPTY;
    board.tracks.iter().for_each(|t| [t.start, t.end].iter().for_each(|p| used.add(*p)));
    board.vias.iter().for_each(|v| used.add(v.position));
    // How much can go at the left, top, right and bottom.
    let mut kept: Vec<(Rect, Option<&str>)> = vec![(used, None)];
    for (f, part) in board.footprints.iter().zip(&roles.parts) {
        let mut own = Rect::EMPTY;
        for p in &f.pads {
            let copper = p.stack.on(f.side);
            let hole = p.drill.as_ref().map_or(0, |d| d.size.x.max(d.size.y) / 2);
            let mut r = Rect::of([p.position]).grown(hole);
            r = pad_copper(p, copper, 5_000).iter().map(ecad_shape::Shape::bounds).fold(r, Rect::union);
            own.add(r.min);
            own.add(r.max);
        }
        for layer in [Layer::F_COURTYARD, Layer::B_COURTYARD] {
            let area = courtyard(f, layer).area;
            if !area.is_empty() {
                let r = area.bounds();
                own.add(r.min);
                own.add(r.max);
            }
        }
        let is_reached = matches!(part.kind, Part::Connector | Part::Switch | Part::MountingHole);
        kept.push((own, is_reached.then(|| f.reference())));
    }
    let mut to = now;
    for axis in 0..2 {
        let mut need = nm(over[axis].max(0.0));
        if need == 0 {
            continue;
        }
        let at = |p: ecad_geom::Pt| if axis == 0 { p.x } else { p.y };
        // First the far side, then the near one.
        for far in [true, false] {
            let room = kept.iter().filter(|k| k.0.min.x <= k.0.max.x).map(|(r, reached)| {
                let own = if far { at(now.max) - at(r.max) } else { at(r.min) - at(now.min) };
                if reached.is_some() && own < REACHED { 0 } else { own - FREE }
            });
            let cut = room.min().unwrap_or(0).clamp(0, need);
            need -= cut;
            match (axis, far) {
                (0, true) => to.max.x -= cut,
                (0, false) => to.min.x += cut,
                (_, true) => to.max.y -= cut,
                (_, false) => to.min.y += cut,
            }
        }
        if need > 0 {
            return Err(say!("{} mm more would have to be free at its edges. Move what is there, or place again with a smaller shape.", round(mm(need))));
        }
    }
    Ok(to)
}

fn side(board: &Board, prices: &Prices) -> Option<Hint> {
    let sides = [Layer::F_CU, Layer::B_CU].map(|side| {
        let all = board.footprints.iter().filter(|f| {
            f.side == side && !f.has_attribute("dnp") && !f.has_attribute("exclude_from_pos_files") && f.pads.iter().any(|p| p.kind == PadKind::Smd && p.layers.contains(if side == Layer::F_CU { Layer::F_PASTE } else { Layer::B_PASTE }))
        });
        all.collect::<Vec<_>>()
    });
    if sides.iter().any(Vec::is_empty) {
        return None;
    }
    let is_front = sides[0].len() < sides[1].len();
    let few = &sides[usize::from(!is_front)];
    let all = sides[0].len() + sides[1].len();
    let title = match (few.len(), is_front) {
        (1, true) => say!("One part on the front: {}", few[0].reference()),
        (1, false) => say!("One part on the back: {}", few[0].reference()),
        (n, true) => say!("{n} of {all} parts are on the front"),
        (n, false) => say!("{n} of {all} parts are on the back"),
    };
    let names: Vec<String> = few.iter().map(|f| f.reference().to_owned()).collect();
    let mut text = say!("The second side needs its own stencil and a second way through the oven.");
    if few.len() > 1 && few.len() <= 12 {
        text = text.then(say!("These are {}.", short(&names)), " ");
    }
    let help = match few.len() > 20 {
        true => say!("That is saved if all parts fit on one side, which needs a larger board."),
        false => say!("If they all fit on the other side, or you solder them yourself, that is saved."),
    };
    let text = text.then(help, " ");
    let mut hint = Hint::new(Kind::Side, title, text).costs(prices, What::SecondSide, 1);
    hint.nodes = few.iter().map(|f| f.node).collect();
    Some(hint)
}

fn values(board: &Board, joins: Vec<Join>, kind: Kind, prices: &Prices) -> Option<Hint> {
    if joins.is_empty() {
        return None;
    }
    let n = joins.len();
    let (title, text) = match kind {
        Kind::Names => (
            say!("{n} value is on two lines of the parts list|{n} values are on two lines of the parts list"),
            say!("For the factory each line is a part of its own. Written the same, with the same fields, they are one."),
        ),
        _ => (
            say!("{n} resistor value could go|{n} resistor values could go"),
            say!("These hold a pin high or low, or limit the current of a light, so a value that is on the board already does it as well. A smaller one takes a little more current while its pin is pulled the other way."),
        ),
    };
    let mut hint = Hint::new(kind, title, text).costs(prices, What::PartKind, n);
    hint.nodes = joins.iter().flat_map(|j| &j.parts).map(|&p| board.footprints[p].node).collect();
    (hint.joins, hint.todo) = (joins, Todo::Values);
    Some(hint)
}

fn packages(board: &Board, all: &[InPackages], prices: &Prices) -> Option<Hint> {
    let more: usize = all.iter().map(|v| v.each.len() - 1).sum();
    if more == 0 {
        return None;
    }
    let title = say!("{n} value is in several packages|{n} values are in several packages", n = all.len());
    let text = say!("With one package for all it is one kind of part. Keep the larger one where its voltage or its heat asks for it. Tracks have to move for a change, so choose it by hand under Footprint.");
    let mut hint = Hint::new(Kind::Packages, title, text).costs(prices, What::PartKind, more);
    for v in all {
        let each = v.each.iter().map(|e| say!("{} as {}", brief(&e.names), e.package));
        hint.rows.push(Said::name(v.value.clone()).then(Said::join(each, "; "), ": "));
        // The fewest are those to change.
        let most = v.each.iter().map(|e| e.parts.len()).max();
        let stays = v.each.iter().position(|e| Some(e.parts.len()) == most);
        let others = v.each.iter().enumerate().filter(|(i, _)| Some(*i) != stays);
        hint.nodes.extend(others.flat_map(|(_, e)| &e.parts).map(|&p| board.footprints[p].node));
    }
    Some(hint)
}

/// Names of parts, or how many there are if nobody would read them all.
fn brief(names: &[String]) -> Said {
    let all = short(names);
    if all.len() <= 40 { Said::name(all) } else { say!("{} parts", names.len()) }
}

fn fine(board: &Board, factory: &Factory, sort: Sort, suited: Option<&Suits>, prices: &Prices) -> Option<Hint> {
    let steps = factory.steps(sort)?;
    let points: Vec<_> = suited?.dearer.iter().filter(|p| matches!(p.of, Of::Track | Of::Gap | Of::Ring)).collect();
    if points.is_empty() {
        return None;
    }
    let text = Said::join(points.iter().map(|p| p.text.clone()), ". ").sentence();
    let mut hint = Hint::new(Kind::Fine, say!("Copper finer than usual"), text).costs(prices, What::FineCopper, 1);
    hint.nodes = points.iter().flat_map(|p| p.nodes.iter().copied()).collect();
    let narrowest = board.tracks.iter().map(|t| t.width).min();
    let [usual, least] = steps.track;
    hint.step = narrowest.map(|t| Step { is: mm(t), usual, least }).filter(|s| s.stage() != Stage::Usual);
    Some(hint)
}

fn layers(board: &Board, roles: &Roles, sort: Sort, prices: &Prices) -> Option<Hint> {
    if sort.layers < 4 || sort.film != Film::None {
        return None;
    }
    let inner = |l: Layer| l.is_copper() && l != Layer::F_CU && l != Layer::B_CU;
    let tracks = board.tracks.iter().filter(|t| inner(t.layer)).count();
    let zones: Vec<_> = board.zones.iter().filter(|z| z.keepout.is_none() && z.net != NetId::NONE && z.layers.iter().any(inner)).collect();
    if sort.layers > 4 || tracks > 0 || !zones.is_empty() {
        let offer = offer(board, roles);
        let best = offer.best();
        if best.layers() >= sort.layers || !offer.missing.is_empty() {
            return None;
        }
        let title = say!("{} layers, and {} could do", sort.layers, best.layers());
        let text = say!(
            "By its connections and signals, {} are enough: {}. Nobody has routed it like that yet, so try it on a copy, with {} under Layers and the autorouter.",
            best.layers(),
            best.why,
            best.layers()
        );
        return Some(Hint::new(Kind::Layers, title, text).costs(prices, What::InnerLayers, (sort.layers - best.layers()) / 2));
    }
    let text = say!("Nothing is on the two layers inside, so the board works the same with two. Choose 2 under Layers.");
    Some(Hint::new(Kind::Layers, say!("Two layers are empty"), text).costs(prices, What::InnerLayers, 1))
}

fn legs(board: &Board, roles: &Roles, prices: &Prices) -> Option<Hint> {
    let is_fitted = |f: &&ecad_board::Footprint| !["dnp", "exclude_from_bom", "virtual"].iter().any(|a| f.has_attribute(a));
    let is_flat = |f: &ecad_board::Footprint| f.pads.iter().any(|p| p.kind == PadKind::Smd);
    let has_legs = |f: &ecad_board::Footprint| !is_flat(f) && f.pads.iter().any(|p| p.kind == PadKind::ThroughHole);
    let flat = board.footprints.iter().filter(is_fitted).filter(|f| is_flat(f)).count();
    let part = board.footprints.iter().zip(&roles.parts).filter(|(f, _)| is_fitted(f) && has_legs(f));
    let parts: Vec<_> = part.filter(|(_, p)| !matches!(p.kind, Part::MountingHole | Part::TestPoint | Part::Fiducial | Part::Jumper)).collect();
    // A board that is soldered by hand anyway has nothing to save here.
    if parts.is_empty() || flat < 5 || parts.len() > flat {
        return None;
    }
    let joints = parts.iter().flat_map(|(f, _)| &f.pads).filter(|p| p.kind == PadKind::ThroughHole).count();
    let names: Vec<String> = parts.iter().map(|(f, _)| f.reference().to_owned()).collect();
    let title = say!("{n} part with legs|{n} parts with legs", n = parts.len());
    let text = say!(
        "{joints} joint is soldered by hand after the oven. Flat ones cost nothing extra, and you can solder these yourself.|\
         {joints} joints are soldered by hand after the oven. Flat ones cost nothing extra, and you can solder these yourself."
    );
    let text = if names.len() <= 12 { Said::name(short(&names)).then(text, ": ") } else { text };
    let mut hint = Hint::new(Kind::Legs, title, text);
    hint.priced = Some(What::ByHand);
    hint.saves = prices.get(What::ByHand).map(|p| p + joints as f64 * prices.get(What::Joint).unwrap_or(0.0));
    hint.nodes = parts.iter().map(|(f, _)| f.node).collect();
    Some(hint)
}

/// Boards with a side up to this length are usually ordered as a panel, in millimetres.
const SMALL: f64 = 50.0;
/// More of a panel than this is not board, and that is much.
const WASTE: f64 = 0.35;

fn panel(board: &Board) -> Option<Hint> {
    let found = find(board)?;
    let (w, h) = found.bounds.size();
    let [w, h] = [w, h].map(|v| v as f64 / f64::from(MM));
    if w.max(h) > SMALL || w.min(h) < 2.0 {
        return None;
    }
    let plan = ecad_panel::panel(board, &ecad_panel::Wish::default()).ok()?.plan;
    let size = plan.size();
    let whole = mm(size.x) * mm(size.y);
    let own = board_area(board, 5_000).area.area().abs() / f64::from(MM).powi(2) * plan.count() as f64;
    let waste = 1.0 - own / whole;
    if waste < WASTE || own <= 0.0 {
        return None;
    }
    let boxed = 1.0 - w * h * plan.count() as f64 / whole;
    let why = match boxed < waste - 0.1 {
        true => say!("Most of it is because of the shape: as a plain rectangle of {} × {} mm it would be {:.0} %.", round(w), round(h), 100.0 * boxed),
        false => say!("Most of it are the gaps and the strips at the edges. Without strips, or with grooves instead of gaps, it is less."),
    };
    let title = say!("{:.0} % of a panel is waste", 100.0 * waste);
    let text = say!("{} boards on {} × {} mm. {why} Try other numbers under Panelization.", plan.count(), round(mm(size.x)), round(mm(size.y)));
    Some(Hint::new(Kind::Panel, title, text))
}
