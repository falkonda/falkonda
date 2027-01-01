//! Dots of copper where it is missing: how many, how close, and how they get on the board.

use ecad_say::word;
use crate::raster::Bits;
use crate::room::away;
use crate::{GOAL, LOTS, Look, Pictures, Sheet, TILE};
use ecad_board::{Board, Edit, EditError, Layer, NetId, Zone};
use ecad_edit::values::set_value;
use ecad_geom::{Nm, Pt, format_mm, pt};
use ecad_poly::PolySet;
use ecad_route::{Router, Settings};
use ecad_rules::Rules;
use ecad_shape::Places;
use rayon::prelude::*;
use std::fmt::Write;

/// What the undo list calls it.
pub const LABEL: &str = word!("Spread the copper evenly");
/// The name of the areas, by which they are found again.
pub const NAME: &str = "Even copper";
/// The name of a footprint with drawn dots.
const DRAWN: &str = "EvenCopper";
/// KiCad 11 writes this version or a later one, and knows areas made of dots. KiCad 10 does not open them.
const DOT_AREAS: u32 = 20_260_616;
/// Between two dots: the closest, the farthest, and how it is searched.
const GAP: [Nm; 2] = [500_000, 3_000_000];
const FINE: usize = 100_000;
/// From the edge of the board.
const EDGE: Nm = 1_000_000;
/// Fewer dots than this in one place don't count.
const FEW: usize = 6;

/// How dots are written into the file.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Way {
    /// As areas, which go around tracks when something changes. For KiCad 11 and newer.
    Areas,
    /// Each drawn. They stay where they are, so they come last. Any KiCad reads them.
    Drawn,
}

impl Way {
    pub fn of(board: &Board) -> Way {
        if board.version >= DOT_AREAS { Way::Areas } else { Way::Drawn }
    }
}

/// What a person may want.
#[derive(Clone, PartialEq, Debug)]
pub struct Wish {
    /// Those that need some if nothing is told.
    pub layers: Option<Vec<Layer>>,
    /// What part of a layer should be covered.
    pub goal: Option<f64>,
    /// From a dot to everything else.
    pub apart: Nm,
    /// How wide a dot is.
    pub size: Nm,
    pub way: Option<Way>,
}

impl Default for Wish {
    fn default() -> Wish {
        Wish { layers: None, goal: None, apart: 500_000, size: 1_000_000, way: None }
    }
}

/// New copper on a layer.
#[derive(Clone, PartialEq, Debug)]
pub struct Added {
    pub layer: Layer,
    /// What part of the board is covered without the dots, and with them.
    pub before: f64,
    pub after: f64,
    /// From dot to dot.
    pub gap: Nm,
    pub is_square: bool,
    pub size: Nm,
    pub dots: Vec<Pt>,
    /// Where they are, each with its holes.
    pub areas: PolySet,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Plan {
    pub way: Way,
    /// The board without earlier dots.
    pub look: Look,
    /// With them, if there are any.
    pub now: Option<Look>,
    pub added: Vec<Added>,
    /// Layers that need more, but have no room for a single dot.
    pub full: Vec<Layer>,
    apart: Nm,
}

impl Plan {
    pub fn dots(&self) -> usize {
        self.added.iter().map(|a| a.dots.len()).sum()
    }
}

fn is_own(z: &Zone) -> bool {
    z.name == NAME && z.net == NetId::NONE && z.keepout.is_none()
}

/// Takes earlier dots away, as a part of a step. Says whether there were any.
pub fn clear(e: &mut Edit) -> Result<bool, EditError> {
    let board = e.board();
    let mut old: Vec<_> = board.zones.iter().filter(|z| is_own(z)).map(|z| z.node).collect();
    old.extend(board.footprints.iter().filter(|f| f.lib_id == DRAWN).map(|f| f.node));
    e.delete(&old)?;
    Ok(!old.is_empty())
}

/// Finds places for dots. Earlier ones are replaced. `None` if the board has no outline.
pub fn plan(board: &Board, wish: &Wish) -> Option<Plan> {
    let mut bare = board.clone();
    // A copy that can't be changed is looked at as it is.
    let had = bare.edit(LABEL, clear).unwrap_or_default();
    let now = had.then(|| crate::look(board));
    let board = &bare;
    let pictures = Pictures::new(board)?;
    let look = pictures.look();
    let way = wish.way.unwrap_or_else(|| Way::of(board));
    let wanted = |s: &&Sheet| match &wish.layers {
        Some(l) => l.contains(&s.layer),
        None => s.need.is_some(),
    };
    let sheets: Vec<&Sheet> = look.sheets.iter().filter(wanted).collect();
    let mut plan = Plan { way, look: look.clone(), now, added: Vec::new(), full: Vec::new(), apart: wish.apart };
    if sheets.is_empty() {
        return Some(plan);
    }
    let away = away(board, &pictures);
    let places = Places::new(board);
    let rules = Rules::load(board, &places);
    let places = Places::with_rules(board, &rules);
    let router = Router::new(rules.on(board, &places), Settings::default());
    // Dots stand on the points of the picture.
    let edge = pictures.board.turned().grown(EDGE + wish.size / 2);
    let found: Vec<(Layer, Option<Added>)> = sheets
        .into_par_iter()
        .map(|s| {
            let i = pictures.layers.iter().position(|l| *l == s.layer).unwrap_or_default();
            let twin = s.other.and_then(|o| look.sheet(o)).map_or(0.0, |o| o.share);
            let goal = wish.goal.unwrap_or(twin.clamp(GOAL, 0.5)).min(LOTS);
            (s.layer, Layout { pictures: &pictures, i, away: &away[i], edge: &edge, wish }.find(s, goal))
        })
        .collect();
    for (layer, found) in found {
        match found {
            Some(mut a) => {
                if way == Way::Drawn {
                    // The rules of the board may ask for more than the usual distance.
                    let all = a.dots.len();
                    a.dots.retain(|p| router.has_room_for_spot(NetId::NONE, layer, *p, a.size));
                    a.after = a.before + (a.after - a.before) * a.dots.len() as f64 / all as f64;
                }
                plan.added.push(a);
            }
            None => plan.full.push(layer),
        }
    }
    Some(plan)
}

/// The search on one layer.
struct Layout<'a> {
    pictures: &'a Pictures,
    i: usize,
    away: &'a Bits,
    edge: &'a Bits,
    wish: &'a Wish,
}

impl Layout<'_> {
    fn find(&self, sheet: &Sheet, goal: f64) -> Option<Added> {
        let field = self.pictures.field;
        let across = field.w / TILE;
        // Tiles with too little copper around them where nothing has to stay free.
        let away = self.away.count(TILE);
        let on = self.pictures.board.count(TILE);
        let is_wanted = |t: usize| on[t] as usize == TILE * TILE && away[t] == 0 && f64::from(sheet.tiles[t]) < goal;
        let mut pieces = Pieces::new((0..on.len()).map(is_wanted).collect(), across);

        let copper = &self.pictures.copper[self.i];
        let taken = |half: Nm| {
            let mut out = self.pictures.taken[self.i].grown(self.wish.apart + half + field.step);
            out.add(self.edge);
            // A dot at the edge of its tile reaches out of it.
            out.add(&self.away.grown(half));
            out
        };
        // Squares reach further into the corners.
        let (round, square) = (taken(self.wish.size / 2), taken((f64::from(self.wish.size) * 0.708) as Nm));
        let dots = |gap: Nm, pieces: &Pieces, is_square: bool| -> Vec<Pt> {
            let taken = if is_square { &square } else { &round };
            let step = ((self.wish.size + gap) / field.step).max(1) as usize;
            let rows = (0..field.h).step_by(step).flat_map(|y| (0..field.w).step_by(step).map(move |x| (x, y)));
            let is_free = |&(x, y): &(usize, usize)| pieces.of[y / TILE * across + x / TILE] > 0 && !taken.has(x, y);
            rows.filter(is_free).map(|(x, y)| field.at(x, y)).collect()
        };
        // Corners with hardly any room are left out.
        let mut count = vec![0; pieces.count + 1];
        for p in dots(GAP[0], &pieces, false) {
            if let Some((x, y)) = field.point(p) {
                count[pieces.of[y / TILE * across + x / TILE]] += 1;
            }
        }
        pieces.of.iter_mut().filter(|p| count[**p] < FEW).for_each(|p| *p = 0);

        // What is missing there, in square millimetres.
        let point = (f64::from(field.step) / 1e6).powi(2);
        let has = copper.count(TILE);
        let missing = |t: usize| goal * f64::from(on[t]) - f64::from(has[t]);
        let missing: f64 = (0..on.len()).filter(|t| pieces.of[*t] > 0).map(missing).sum::<f64>() * point;
        let size = f64::from(self.wish.size) / 1e6;
        let disc = size * size * std::f64::consts::FRAC_PI_4;
        let mut is_square = false;
        let mut gap = GAP[0];
        let mut best = dots(gap, &pieces, false);
        if best.is_empty() || missing <= 0.0 {
            return None;
        }
        if best.len() as f64 * disc < missing {
            // Squares cover more, if about as many have room.
            let squares = dots(gap, &pieces, true);
            if squares.len() as f64 * size * size > best.len() as f64 * disc {
                (is_square, best) = (true, squares);
            }
        } else {
            for g in (GAP[0]..=GAP[1]).step_by(FINE).skip(1) {
                let all = dots(g, &pieces, false);
                if (all.len() as f64) * disc < missing {
                    break;
                }
                (gap, best) = (g, all);
            }
        }
        let each = if is_square { size * size } else { disc };
        let whole = self.pictures.board.total() as f64 * point;
        Some(Added {
            layer: sheet.layer,
            before: sheet.share,
            after: sheet.share + best.len() as f64 * each / whole,
            gap,
            is_square,
            size: self.wish.size,
            dots: best,
            areas: pieces.areas(|t| self.place(t, across)),
        })
    }

    fn place(&self, tile: usize, across: usize) -> [Pt; 2] {
        let f = self.pictures.field;
        let side = f.step * TILE as Nm;
        let min = f.origin + pt((tile % across) as Nm * side, (tile / across) as Nm * side);
        [min, min + pt(side, side)]
    }
}

/// Tiles that hang together have the same number, and all others none.
struct Pieces {
    of: Vec<usize>,
    across: usize,
    count: usize,
}

impl Pieces {
    fn new(wanted: Vec<bool>, across: usize) -> Pieces {
        let mut of = vec![0; wanted.len()];
        let mut count = 0;
        for start in 0..wanted.len() {
            if !wanted[start] || of[start] > 0 {
                continue;
            }
            count += 1;
            of[start] = count;
            let mut open = vec![start];
            while let Some(t) = open.pop() {
                let x = t % across;
                let sides = [(x > 0).then(|| t - 1), (x + 1 < across).then(|| t + 1), t.checked_sub(across), Some(t + across)];
                for n in sides.into_iter().flatten().filter(|n| *n < wanted.len()) {
                    if wanted[n] && of[n] == 0 {
                        of[n] = count;
                        open.push(n);
                    }
                }
            }
        }
        Pieces { of, across, count }
    }

    fn areas(&self, place: impl Fn(usize) -> [Pt; 2]) -> PolySet {
        let mut out = PolySet::new();
        for piece in 1..=self.count {
            let mut own = PolySet::new();
            for (y, row) in self.of.chunks_exact(self.across).enumerate() {
                let mut x = 0;
                while x < row.len() {
                    let from = x;
                    while x < row.len() && row[x] == piece {
                        x += 1;
                    }
                    if x > from {
                        let [[a, _], [_, b]] = [from, x - 1].map(|x| place(y * self.across + x));
                        own.push(vec![a, pt(b.x, a.y), b, pt(a.x, b.y)]);
                    }
                    x = x.max(from + 1);
                }
            }
            own.simplify();
            out.append(own);
        }
        out
    }
}

/// Puts the dots of a plan on the board, as one step that can be undone. Areas have to be poured then.
pub fn put(e: &mut Edit, plan: &Plan) -> Result<(), EditError> {
    clear(e)?;
    if plan.dots() == 0 {
        return Ok(());
    }
    if plan.way == Way::Areas {
        // Dots give way to all other areas.
        let others = e.board().zones.iter().filter(|z| z.keepout.is_none() && z.teardrop.is_none());
        let others: Vec<_> = others.map(|z| (z.node, z.priority)).collect();
        if others.iter().any(|z| z.1 == 0) {
            for (zone, priority) in others {
                e.change(zone, |doc| set_value(doc, zone, "priority", &(priority + 1).to_string()))??;
            }
        }
    }
    for (i, a) in plan.added.iter().enumerate().filter(|a| !a.1.dots.is_empty()) {
        let layer = e.layer_name(a.layer);
        let [size, gap, apart] = [a.size, a.gap, plan.apart].map(format_mm);
        let kind = if a.is_square { "squares" } else { "dots" };
        if plan.way == Way::Areas {
            for p in &a.areas.polygons {
                let rings: String = p.rings().map(|r| format!(" (polygon (pts{}))", points(r))).collect();
                e.add(&format!(
                    "(zone (net 0) (net_name \"\") (layer \"{layer}\") (name \"{NAME}\") (hatch edge 0.5) \
                     (connect_pads no (clearance {apart})) (min_thickness 0.25) \
                     (fill yes (mode thieving) (thermal_gap 0.5) (thermal_bridge_width 0.5) \
                     (thieving (type {kind}) (size {size}) (gap {gap}) (width 0.3) (stagger no) (orientation 0))){rings})"
                ))?;
            }
            continue;
        }
        let origin = a.dots[0];
        let mut text = format!(
            "(footprint \"{DRAWN}\" (layer \"{}\") (at {} {}) \
             (attr board_only exclude_from_pos_files exclude_from_bom allow_missing_courtyard) \
             (property \"Reference\" \"EVEN{}\" (at 0 0 0) (layer \"{}\") (hide yes) (effects (font (size 1 1) (thickness 0.15)))) \
             (property \"Value\" \"{NAME}\" (at 0 0 0) (layer \"{}\") (hide yes) (effects (font (size 1 1) (thickness 0.15))))",
            e.layer_name(Layer::F_CU),
            format_mm(origin.x),
            format_mm(origin.y),
            i + 1,
            e.layer_name(Layer::F_FAB),
            e.layer_name(Layer::F_FAB),
        );
        for d in &a.dots {
            let r = a.size / 2;
            let [x, y] = [d.x - origin.x, d.y - origin.y];
            let shape = if a.is_square { "rect (start" } else { "circle (center" };
            let from = if a.is_square { [x - r, y - r] } else { [x, y] };
            let to = if a.is_square { [x + r, y + r] } else { [x + r, y] };
            let [ax, ay, bx, by] = [from[0], from[1], to[0], to[1]].map(format_mm);
            let _ = write!(
                text,
                " (fp_{shape} {ax} {ay}) (end {bx} {by}) (stroke (width 0) (type solid)) (fill yes) (layer \"{layer}\"))"
            );
        }
        text.push(')');
        e.add(&text)?;
    }
    Ok(())
}

fn points(ring: &[Pt]) -> String {
    ring.iter().map(|p| format!(" (xy {} {})", format_mm(p.x), format_mm(p.y))).collect()
}
