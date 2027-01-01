//! Different boards on one sheet, or one in several ways to lie: packs them close together and holds each of them.
//!
//! With bridges, the mill goes round each board, and what is left between the boards stays as a web that they hang on.

use ecad_say::{Said, say};
use crate::pack::{Item, Packed, pack};
use crate::piece::{Piece, Side};
use crate::plan::{
    Copy, DEEPEST, FROM_MILL, FROM_PART, GAP, LARGE, MANY, NARROW, Plan, RAIL, SCORED, SMALL, TAB, Tab, bridge, moved, no_score, rect, wanted,
};
use crate::{Cut, Design, MOST, Wish, short};
use ecad_geom::{MM, Nm, Pt, Rect, pt};
use ecad_poly::{Corners, PolySet, Polygon, Ring};

/// Bridges longer than this would swing.
const FAR: Nm = 8 * MM;
/// A web narrower than twice this would break in the machine.
const WEB: Nm = MM * 3 / 2;
/// Grooves closer together than this leave splinters.
const APART: Nm = 3 * MM;
/// How far curves around a board may be off.
const EXACT: Nm = 5_000;

/// A design with what it needs in the two ways it can lie.
pub(crate) struct Kind {
    pub name: String,
    pub pieces: [Piece; 2],
}

/// How the boards are to be held.
#[derive(Clone, Copy)]
struct Way {
    cut: Cut,
    rails: bool,
    /// With more room between them, for boards that can't be held at the places where their neighbours can.
    is_loose: bool,
}

/// The sheet before it is decided what is cut.
struct Laid<'a> {
    piece: &'a Piece,
    copy: Copy,
}

/// Between a side of a board and the middle of what is between it and the next one.
fn room(piece: &Piece, cut: Cut, is_loose: bool) -> [Nm; 4] {
    // With a web between them, each board can be held where it likes.
    let more = if is_loose { GAP / 2 + WEB + MM / 10 } else { 0 };
    match cut {
        Cut::Score => [0; 4],
        _ => piece.over.map(|over| more + if over > 0 { over + FROM_PART } else { GAP / 2 }),
    }
}

/// How large a sheet gets around what is packed.
fn sheet_size(inner: [i64; 2], cut: Cut, rails: bool) -> [i64; 2] {
    let [w, h] = inner;
    let (gap, rail) = (i64::from(GAP), 2 * i64::from(RAIL));
    match (cut, rails) {
        (Cut::Score, true) if h > w => [w + rail, h],
        (Cut::Score, true) => [w, h + rail],
        (Cut::Score, false) => inner,
        (_, true) => [w + gap + rail, h + gap + rail],
        // Only the gaps between the boards are wanted.
        (_, false) => [w - gap, h - gap],
    }
}

/// All grooves inside of the packed boards, if none goes through a board or beside another one.
fn grooves(p: &Packed) -> Option<[Vec<i64>; 2]> {
    let mut out = [Vec::new(), Vec::new()];
    for (k, lines) in out.iter_mut().enumerate() {
        lines.extend(p.spots.iter().flat_map(|s| [s.at[k], s.at[k] + s.size[k]]));
        lines.sort_unstable();
        lines.dedup();
        let is_cut = |s: &crate::pack::Spot| lines.iter().any(|&l| l > s.at[k] && l < s.at[k] + s.size[k]);
        if p.spots.iter().any(is_cut) || lines.windows(2).any(|w| w[1] - w[0] < i64::from(APART)) {
            return None;
        }
    }
    Some(out)
}

/// Lays so many of each design on the smallest sheet.
fn packed(kinds: &[Kind], turns: &[Option<bool>], counts: &[usize], way: Way, most: Nm) -> Option<(Packed, Vec<[bool; 2]>)> {
    let Way { cut, rails, is_loose } = way;
    let most = i64::from(most);
    // A single one of the ways, or both. The second number is which piece that is.
    let ways = |k: usize| match turns[k] {
        Some(t) => vec![t],
        None => vec![false, true],
    };
    let mut items = Vec::new();
    let mut which = Vec::new();
    for (k, kind) in kinds.iter().enumerate() {
        let ways = ways(k);
        let size = |t: &bool| {
            let piece = &kind.pieces[usize::from(*t)];
            let r = room(piece, cut, is_loose);
            [piece.size().x + r[0] + r[1], piece.size().y + r[2] + r[3]].map(i64::from)
        };
        let item = Item { ways: ways.iter().map(size).collect() };
        for _ in 0..counts[k] {
            items.push(item.clone());
            which.push([ways[0], *ways.last().unwrap_or(&false)]);
        }
    }
    let rank = |p: &Packed| {
        let size = sheet_size(p.size, cut, rails);
        let (small, large) = (size[0].min(size[1]), size[0].max(size[1]));
        if large > most {
            return None;
        }
        if cut == Cut::Score && (small < i64::from(SCORED[0]) || large > i64::from(SCORED[1]) || grooves(p).is_none()) {
            return None;
        }
        // Up to the usual small size all cost the same.
        let area = size[0] as f64 * size[1] as f64;
        let is_small = large <= i64::from(SMALL);
        Some((!is_small, area, large - small))
    };
    pack(&items, [most; 2], rank).map(|p| (p, which))
}

pub(crate) fn plan(kinds: &[Kind], designs: &[Design], wish: &Wish) -> Result<(Plan, Vec<Said>), Said> {
    let turns: Vec<Option<bool>> = designs.iter().map(|d| d.turned).collect();
    let is_asked = designs.iter().any(|d| d.count.is_some());
    let once: Vec<usize> = designs.iter().map(|d| d.count.unwrap_or(1)).collect();
    let all: usize = once.iter().fold(0, |a, b| a.saturating_add(*b));
    if all == 0 || all > MOST {
        return Err(say!("A panel holds 1 to {MOST} boards"));
    }
    let not_scored = kinds.iter().find_map(|k| {
        let why = no_score(&k.pieces[0])?;
        Some(if kinds.len() == 1 { why } else { say!("{} can't have grooves: {why}", k.name) })
    });
    let cuts = match wish.cut {
        Some(cut) => vec![cut],
        None if not_scored.is_none() => vec![Cut::Score, Cut::Tabs],
        None => vec![Cut::Tabs],
    };
    let rails = wish.rails.unwrap_or(wish.cut != Some(Cut::Uncut));

    // As many of all as fit on a small sheet, or else one of each.
    let mut found = None;
    let sets = if is_asked { 1 } else { (MANY as usize / kinds.len()).max(1) };
    'search: for most in [SMALL, LARGE, 1500 * MM] {
        for &cut in &cuts {
            for n in (1..=if most == SMALL { sets } else { 1 }).rev() {
                let counts: Vec<usize> = once.iter().map(|c| c * n).collect();
                if let Some((p, which)) = packed(kinds, &turns, &counts, Way { cut, rails, is_loose: false }, most) {
                    found = Some((p, which, counts, cut, most));
                    break 'search;
                }
            }
        }
    }
    let Some((p, which, counts, cut, most)) = found else {
        return Err(match (cuts.as_slice(), &not_scored) {
            (_, Some(why)) if cuts == [Cut::Score] => say!("Grooves don't work here, as {why}. Bridges hold any boards"),
            ([Cut::Score], None) => say!(
                "Grooves go from edge to edge of the sheet, and these boards can't be laid so that none goes through a board, on a sheet of {} to {} mm. Bridges hold any boards",
                short(SCORED[0]), short(SCORED[1])
            ),
            _ => say!("Such a panel is far too large"),
        });
    };

    let mut says = Vec::new();
    let mut plan = laid(kinds, &counts, &p, &which, Way { cut, rails, is_loose: false }, &mut says);
    if plan.is_err() && cut == Cut::Tabs && rails {
        let way = Way { cut, rails, is_loose: true };
        let sizes = [most, LARGE, 1500 * MM];
        if let Some((p, which)) = sizes.into_iter().find_map(|most| packed(kinds, &turns, &counts, way, most)) {
            says.clear();
            plan = laid(kinds, &counts, &p, &which, way, &mut says);
        }
    }
    let plan = plan?;
    let words = words(kinds, &counts, &plan, wish, not_scored, says);
    Ok((plan, words))
}

/// Puts the boards where they were packed, and cuts the sheet.
fn laid(kinds: &[Kind], counts: &[usize], p: &Packed, which: &[[bool; 2]], way: Way, says: &mut Vec<Said>) -> Result<Plan, Said> {
    let of: Vec<usize> = counts.iter().enumerate().flat_map(|(k, n)| std::iter::repeat_n(k, *n)).collect();
    let mut laid: Vec<Laid> = Vec::new();
    for ((spot, design), ways) in p.spots.iter().zip(of).zip(which) {
        let is_turned = ways[spot.way];
        let piece = &kinds[design].pieces[usize::from(is_turned)];
        let r = room(piece, way.cut, way.is_loose);
        let corner = pt(spot.at[0] as Nm + r[0], spot.at[1] as Nm + r[2]);
        let by = corner - piece.bounds.min;
        laid.push(Laid { piece, copy: Copy { design, is_turned, by, bounds: moved(piece.bounds, by) } });
    }
    let inner = pt(p.size[0] as Nm, p.size[1] as Nm);
    build(kinds, &laid, inner, way, grooves(p).unwrap_or_default(), says)
}

fn build(kinds: &[Kind], laid: &[Laid], inner: Pt, way: Way, grooves: [Vec<i64>; 2], says: &mut Vec<Said>) -> Result<Plan, Said> {
    let Way { cut, rails, .. } = way;
    let is_upright = inner.y > inner.x;
    let g = GAP / 2;
    let (hollow, bounds) = {
        let whole = Rect { min: Pt::default(), max: inner };
        match (cut, rails) {
            (Cut::Score, true) => {
                let r = if is_upright { pt(RAIL, 0) } else { pt(0, RAIL) };
                (whole, Rect { min: whole.min - r, max: whole.max + r })
            }
            (Cut::Score, false) => (whole, whole),
            (_, true) => (whole.grown(g), whole.grown(g + RAIL)),
            (_, false) => {
                let all = laid.iter().fold(Rect::EMPTY, |a, l| a.union(l.copy.bounds));
                (all, all)
            }
        }
    };
    let mut plan = Plan {
        across: 0,
        down: 0,
        cut,
        has_rails: rails,
        bounds,
        sheet: PolySet::new(),
        copies: laid.iter().map(|l| l.copy).collect(),
        lines: Vec::new(),
        scores: Vec::new(),
        tabs: Vec::new(),
        marks: Vec::new(),
        pins: Vec::new(),
    };
    let mut boards = PolySet::new();
    for l in laid {
        let mut one = l.piece.area.clone();
        one.shift(l.copy.by);
        boards.append(one);
    }
    // The boards with their holes closed.
    let filled = |l: &Laid| {
        let mut one = PolySet::new();
        l.piece.area.polygons.iter().for_each(|p| one.push(p.outline.clone()));
        one.shift(l.copy.by);
        one
    };
    match cut {
        Cut::Score | Cut::Uncut => {
            let mut open = PolySet::new();
            laid.iter().for_each(|l| open.append(filled(l)));
            if cut == Cut::Uncut {
                plan.lines = open.rings().cloned().collect();
            }
            open.simplify();
            boards.simplify();
            open.subtract(&boards);
            let mut sheet = PolySet::from(rect(bounds.min, bounds.max));
            sheet.subtract(&open);
            plan.sheet = sheet;
            let [xs, ys] = grooves;
            let inside = |v: Nm, low: Nm, high: Nm| v > low && v < high;
            if cut == Cut::Score {
                let xs = xs.into_iter().map(|x| x as Nm).filter(|&x| inside(x, bounds.min.x, bounds.max.x));
                let ys = ys.into_iter().map(|y| y as Nm).filter(|&y| inside(y, bounds.min.y, bounds.max.y));
                plan.scores.extend(xs.map(|x| [pt(x, bounds.min.y), pt(x, bounds.max.y)]));
                plan.scores.extend(ys.map(|y| [pt(bounds.min.x, y), pt(bounds.max.x, y)]));
            }
        }
        Cut::Tabs => {
            let web = if rails { web(laid, filled, hollow, bounds) } else { PolySet::new() };
            let mut best: Option<([usize; 2], Vec<Hold>, Nm, usize)> = None;
            // The deeper the holes, the smoother the edge that stays.
            for into in [300_000, 200_000, 100_000, 0, -100_000, -250_000] {
                let holds = bridges(laid, &web, into);
                let mut each = vec![0; laid.len()];
                holds.iter().flat_map(|h| &h.boards).for_each(|&b| each[b] += 1);
                let worst = (0..laid.len()).min_by_key(|&i| each[i]).unwrap_or(0);
                let rank = [each[worst].min(2), holds.len()];
                if best.as_ref().is_none_or(|b| rank > b.0) {
                    best = Some((rank, holds, into, laid[worst].copy.design));
                }
            }
            let ([least, _], holds, into, worst) = best.unwrap_or_default();
            let mut sheet = boards;
            sheet.append(web);
            holds.iter().for_each(|h| sheet.push(h.ring.clone()));
            sheet.simplify();
            if (least < 2 && (laid.len() > 2 || rails)) || sheet.polygons.len() != 1 {
                let no = say!(
                    "There is no place for bridges that would hold {}: parts, copper or curves are along its edges. Leave 5 mm free in two places of each side",
                    kinds[worst].name
                );
                return Err(if rails { no } else { say!("{no}. Strips around the boards help, as boards of different sizes can hang on them") });
            }
            plan.sheet = sheet;
            plan.tabs = holds.into_iter().map(|h| h.tab).collect();
            if into <= 0 {
                let rest = short(crate::plan::HOLE / 2 - into);
                says.push(say!("Copper lies close to the edge, so the holes sit {rest} mm further out than usual. File the edges smooth after breaking"));
            }
        }
    }
    if rails {
        plan.mark(cut == Cut::Score && is_upright);
    }
    Ok(plan)
}

/// What stays between the boards when the mill went round each of them, together with the strips.
fn web(laid: &[Laid], filled: impl Fn(&Laid) -> PolySet, hollow: Rect, bounds: Rect) -> PolySet {
    let mut milled = PolySet::new();
    for l in laid {
        let mut one = filled(l);
        one.inflate(GAP, Corners::RoundAll, EXACT);
        milled.append(one);
        let b = l.copy.bounds;
        for (side, over) in Side::ALL.into_iter().zip(l.piece.over).filter(|(_, over)| *over > 0) {
            let far = over + FROM_PART;
            let (a, c) = match side {
                Side::Left => (b.min - pt(far, 0), pt(b.min.x, b.max.y)),
                Side::Right => (pt(b.max.x, b.min.y), b.max + pt(far, 0)),
                Side::Top => (b.min - pt(0, far), pt(b.max.x, b.min.y)),
                Side::Bottom => (pt(b.min.x, b.max.y), b.max + pt(0, far)),
            };
            milled.push(rect(a, c));
        }
    }
    milled.simplify();
    let whole = PolySet::from(rect(bounds.min, bounds.max));
    let mut frame = whole.clone();
    frame.subtract(&PolySet::from(rect(hollow.min, hollow.max)));
    let mut web = whole;
    web.subtract(&milled);
    // What is thin goes.
    web.inflate(-WEB, Corners::RoundAll, EXACT);
    web.inflate(WEB, Corners::RoundAll, EXACT);
    web.intersect(&PolySet::from(rect(bounds.min, bounds.max)));
    web.union(&frame);
    web.simplify();
    // And so does what would lie loose.
    let corner = bounds.min + pt(RAIL / 2, RAIL / 2);
    web.polygons.retain(|p: &Polygon| p.contains(corner));
    web
}

/// A bridge with its outline, and the boards that it holds.
#[derive(Clone)]
struct Hold {
    tab: Tab,
    ring: Ring,
    boards: Vec<usize>,
    /// The sides of the boards, and how far along the sheet.
    sides: Vec<(usize, Side)>,
    along: Nm,
}

fn opposite(side: Side) -> Side {
    match side {
        Side::Left => Side::Right,
        Side::Right => Side::Left,
        Side::Top => Side::Bottom,
        Side::Bottom => Side::Top,
    }
}

fn bridges(laid: &[Laid], web: &PolySet, into: Nm) -> Vec<Hold> {
    let mut out: Vec<Hold> = Vec::new();
    for (i, l) in laid.iter().enumerate() {
        for side in Side::ALL {
            let length = l.piece.length(side);
            let n = wanted(length) as i32;
            let low = if side.is_upright() { l.copy.bounds.min.y } else { l.copy.bounds.min.x };
            let mut spread = |n: i32| {
                let mut got = 0;
                let part = length / n.max(1);
                for k in 0..n {
                    let from = part * k;
                    let mine = |h: &&Hold| h.sides.contains(&(i, side)) && (from..from + part).contains(&(h.along - low));
                    if out.iter().find(mine).is_some() {
                        got += 1;
                        continue;
                    }
                    let middle = from + part / 2;
                    let steps = ((part - TAB) / 2 / (MM / 4)).max(0);
                    let near = (0..=steps).flat_map(|s| [middle + s * MM / 4, middle - s * MM / 4]);
                    if let Some(hold) = near.into_iter().find_map(|at| hold(laid, web, i, side, at, into)) {
                        out.push(hold);
                        got += 1;
                    }
                }
                got
            };
            // Something round can be held only in the middle.
            if spread(n) == 0 && n > 1 {
                spread(1);
            }
        }
    }
    out
}

/// A bridge from a place along a side of a board to what is next to it.
fn hold(laid: &[Laid], web: &PolySet, i: usize, side: Side, at: Nm, into: Nm) -> Option<Hold> {
    let l = &laid[i];
    let deep = l.piece.holds(side, at, TAB, into, DEEPEST)?;
    let b = l.copy.bounds;
    let is_upright = side.is_upright();
    // From here on, `x` goes across the gap and `y` along it.
    let read = |p: Pt| if is_upright { p } else { pt(p.y, p.x) };
    let (min, max) = (read(b.min), read(b.max));
    let sign = if matches!(side, Side::Right | Side::Bottom) { 1 } else { -1 };
    let edge = if sign > 0 { max.x - deep } else { min.x + deep };
    let along = min.y + at;
    let strip = |from: Nm, to: Nm| rect(read(pt(edge + sign * from, along - TAB / 2)), read(pt(edge + sign * to, along + TAB / 2)));

    let mut near = PolySet::from(strip(0, FAR));
    near.intersect(web);
    let mut to = None;
    if !near.is_empty() {
        let n = near.bounds();
        let (a, z) = (read(n.min).x, read(n.max).x);
        let first = if sign > 0 { a - edge } else { edge - z };
        // It has to be whole where the bridge ends, or the bridge would hang on a corner.
        let solid = (0..=4).map(|k| first + k * MM / 4).find(|&d| {
            let mut end = PolySet::from(strip(d, d + MM / 2));
            end.subtract(web);
            end.area() < 1e9
        });
        to = Some((solid?, None));
    }
    for (j, other) in laid.iter().enumerate().filter(|(j, _)| *j != i) {
        let o = other.copy.bounds;
        let (low, high) = (read(o.min), read(o.max));
        let gap = if sign > 0 { low.x - max.x } else { min.x - high.x };
        let is_beside = low.y < along + TAB / 2 && high.y > along - TAB / 2;
        if !is_beside || !(0..=FAR).contains(&gap) || to.is_some_and(|(d, _)| d < gap) {
            continue;
        }
        let theirs = other.piece.holds(opposite(side), along - low.y, TAB, into, DEEPEST)?;
        to = Some((gap + deep + theirs, Some(j)));
    }
    let (far, other) = to.filter(|t| t.0 <= FAR + 2 * DEEPEST)?;
    let (from, to) = ((edge, true), (edge + sign * far, other.is_some()));
    let (from, to) = if sign > 0 { (from, to) } else { (to, from) };
    let (tab, ring) = bridge(is_upright, along, from, to, into);
    let boards = std::iter::once(i).chain(other).collect();
    let sides = std::iter::once((i, side)).chain(other.map(|j| (j, opposite(side)))).collect();
    Some(Hold { tab, ring, boards, sides, along })
}

/// Why it is as it is, for people.
fn words(kinds: &[Kind], counts: &[usize], plan: &Plan, wish: &Wish, not_scored: Option<Said>, mut says: Vec<Said>) -> Vec<Said> {
    let size = plan.size();
    let mut all = vec![say!("{} board on one sheet of {} × {} mm|{} boards on one sheet of {} × {} mm", plan.count(), short(size.x), short(size.y))];
    if kinds.len() > 1 {
        let each: Vec<String> = kinds.iter().zip(counts).map(|(k, n)| format!("{n} × {}", k.name)).collect();
        all.push(Said::name(each.join(", ")));
    }
    let is_chosen = wish.cut.is_none();
    all.push(match (plan.cut, not_scored) {
        (Cut::Score, None) => say!("They break apart along straight grooves (V-cut), which go from edge to edge of the sheet"),
        (Cut::Score, Some(why)) => say!("Careful with the grooves (V-cut): {why}"),
        (Cut::Tabs, Some(why)) if is_chosen => say!("Small bridges with holes hold them, as {why}"),
        (Cut::Tabs, None) if is_chosen => {
            say!("Small bridges with holes hold them: grooves go from edge to edge, and would go through some of the boards or leave the sheet too small")
        }
        (Cut::Tabs, _) => say!("Small bridges with holes hold them"),
        (Cut::Uncut, _) => Said::known(crate::plan::SAW),
    });
    all.append(&mut says);
    if plan.has_rails {
        all.push(say!("The strips of {} mm at the edges are for the machine that puts the parts on, with three marks and four holes", short(RAIL)));
    }
    let names = |which: &dyn Fn(&Piece) -> bool| -> Option<String> {
        let all: Vec<&str> = kinds.iter().filter(|k| which(&k.pieces[0])).map(|k| k.name.as_str()).collect();
        (!all.is_empty()).then(|| all.join(", "))
    };
    if plan.cut != Cut::Score
        && let Some(names) = names(&|p| Side::ALL.iter().any(|&s| p.copper_to(s) < FROM_MILL))
    {
        all.push(say!("Careful: copper lies less than {} mm from the edge of {names}, too near for the mill", short(FROM_MILL)));
    }
    if plan.cut == Cut::Score && names(&|p| p.size().x.min(p.size().y) < NARROW).is_some() {
        all.push(say!("Grooves cost extra at JLCPCB for boards narrower than {} mm", short(NARROW)));
    }
    if size.x.max(size.y) > LARGE {
        all.push(say!("Careful: sheets over {} mm are too large for some machines that put parts on", short(LARGE)));
    }
    if kinds.len() > 1 && plan.cut != Cut::Uncut {
        let n = kinds.len();
        all.push(say!("When you order, say that you bring the panel yourself, with {n} designs in it. Board houses charge extra for each. Uncut, with printed lines to saw along, some count it as one"));
    } else if plan.cut != Cut::Uncut {
        all.push(say!("When you order, say that you bring the panel yourself, with one design in it. The number to order is then that of the sheets"));
    }
    all
}

/// Whether two boards could be made in one go. Says what gets lost where they differ.
pub(crate) fn differences(designs: &[Design], base: usize) -> Vec<Said> {
    use ecad_board::{Layer, stack_word};
    let mut out = Vec::new();
    let copper = |d: &Design| d.board.layers.iter().filter(|l| l.layer.is_copper()).count();
    let main = &designs[base];
    for (_, d) in designs.iter().enumerate().filter(|(i, _)| *i != base) {
        let (here, there) = (copper(d), copper(main));
        if here != there {
            out.push(say!("Careful: {} has {here} copper layers and is made with {there} here, as {} needs them", d.name, main.name));
        }
        let [a, b] = [d.board.thickness, main.board.thickness].map(short);
        if a != b {
            out.push(say!("Careful: {} is {a} mm thick by itself, and {b} mm on this sheet. A sheet has one thickness", d.name));
        }
        let told = [(Some(Layer::F_MASK), "color"), (Some(Layer::F_SILK), "color"), (None, "copper_finish")];
        for (layer, name) in told {
            let [a, b] = [d.board, main.board].map(|b| stack_word(&b.doc, layer, name).filter(|w| w != "None"));
            if let (Some(a), Some(b)) = (a, b)
                && a != b
            {
                out.push(match layer {
                    Some(Layer::F_MASK) => say!("Careful: the solder mask of {} is {a} by itself, and {b} on this sheet", d.name),
                    Some(_) => say!("Careful: the print of {} is {a} by itself, and {b} on this sheet", d.name),
                    None => say!("Careful: the surface of {} is {a} by itself, and {b} on this sheet", d.name),
                });
            }
        }
    }
    out
}
