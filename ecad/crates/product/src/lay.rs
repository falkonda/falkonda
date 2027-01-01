//! The board that a harness is laid and tied on: every way as long as it really is, printed 1:1 over as many pages as it
//! takes. The pages overlap, have crosses to lay them on each other by, and a line to measure whether the printer kept the
//! size.

use crate::bundle::Node;
use crate::cables::Harness;
use crate::file::End;
use ecad_drawing::{About, Area, Drawing, Notes, P2, Pen, Scale, Sheet, SheetChange, room};
use ecad_scene::Stand;

/// Where everything lies, in millimetres, x to the right and y down.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Laid {
    /// For each way of the tree the line from its first end to its second.
    pub ways: Vec<Vec<P2>>,
    /// Each plug with where the wires go in, and which way it looks.
    pub plugs: Vec<(End, P2, P2)>,
    pub knots: Vec<(String, P2)>,
    /// Ways that had no free place, so that they cross others.
    pub crossed: usize,
}

/// So wide is a board if nobody says otherwise: as long as an arm reaches to both sides.
pub const WIDE: f64 = 1200.0;
/// Free paper at each edge. Printers leave at least 5 mm white.
const MARGIN: f64 = 12.0;
/// What is on both of two pages beside each other.
pub const OVERLAP: f64 = 10.0;
/// To measure with.
pub const RULER: f64 = 100.0;
/// More pages than this nobody glues together.
const MOST: usize = 400;
/// Nobody ties more than this on one board, in millimetres of all ways together.
const LONGEST: f64 = 60_000.0;

fn add(a: P2, d: P2, by: f64) -> P2 {
    [a[0] + d[0] * by, a[1] + d[1] * by]
}

fn turned([x, y]: P2, degrees: f64) -> P2 {
    let (sin, cos) = degrees.to_radians().sin_cos();
    [x * cos - y * sin, x * sin + y * cos]
}

fn far(a: P2, b: P2) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// How long a line is.
pub fn long(line: &[P2]) -> f64 {
    line.windows(2).map(|w| far(w[0], w[1])).sum()
}

/// The part of a line from so far to so far along it.
pub fn part(line: &[P2], from: f64, to: f64) -> Vec<P2> {
    let mut out: Vec<P2> = Vec::new();
    let mut gone = 0.0;
    for w in line.windows(2) {
        let own = far(w[0], w[1]);
        if own == 0.0 {
            continue;
        }
        let at = |s: f64| add(w[0], [(w[1][0] - w[0][0]) / own, (w[1][1] - w[0][1]) / own], s - gone);
        if gone + own >= from && gone <= to {
            for s in [from.max(gone), to.min(gone + own)] {
                let p = at(s);
                if out.last().is_none_or(|l| far(*l, p) > 1e-9) {
                    out.push(p);
                }
            }
        }
        gone += own;
    }
    if out.is_empty() {
        out.extend(line.first());
    }
    out
}

/// Which way a line goes at its end.
fn heading(line: &[P2]) -> P2 {
    let pair = line.windows(2).rev().find(|w| far(w[0], w[1]) > 1e-9);
    pair.map_or([1.0, 0.0], |w| {
        let own = far(w[0], w[1]);
        [(w[1][0] - w[0][0]) / own, (w[1][1] - w[0][1]) / own]
    })
}

/// The distance of two straight pieces.
fn apart(a: [P2; 2], b: [P2; 2]) -> f64 {
    let side = |p: P2, q: P2, r: P2| (q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0]);
    let crosses = side(a[0], a[1], b[0]) * side(a[0], a[1], b[1]) < 0.0 && side(b[0], b[1], a[0]) * side(b[0], b[1], a[1]) < 0.0;
    if crosses {
        return 0.0;
    }
    let to = |p: P2, [q, r]: [P2; 2]| {
        let d = [r[0] - q[0], r[1] - q[1]];
        let whole = d[0] * d[0] + d[1] * d[1];
        let t = if whole == 0.0 { 0.0 } else { (((p[0] - q[0]) * d[0] + (p[1] - q[1]) * d[1]) / whole).clamp(0.0, 1.0) };
        far(p, add(q, d, t))
    };
    to(a[0], b).min(to(a[1], b)).min(to(b[0], a)).min(to(b[1], a))
}

fn nearest(a: &[P2], b: &[P2]) -> f64 {
    let pairs = a.windows(2).flat_map(|v| b.windows(2).map(move |w| apart([v[0], v[1]], [w[0], w[1]])));
    pairs.fold(f64::INFINITY, f64::min)
}

/// A line along x that turns back where the board ends, as long as it has to be.
fn snake(length: f64, wide: f64, row: f64) -> Vec<P2> {
    if length <= wide {
        return vec![[0.0, 0.0], [length, 0.0]];
    }
    let straight = wide - row;
    let mut out = vec![[0.0, 0.0]];
    let (mut x, mut y, mut way) = (0.0, 0.0, 1.0);
    while long(&out) < length {
        // The first piece begins at the edge, where no bend is.
        x += way * if out.len() == 1 { straight + row / 2.0 } else { straight };
        out.push([x, y]);
        const STEPS: i32 = 90;
        for i in 1..=STEPS {
            let (sin, cos) = (std::f64::consts::PI * f64::from(i) / f64::from(STEPS)).sin_cos();
            out.push([x + way * sin * row / 2.0, y + (1.0 - cos) * row / 2.0]);
        }
        y += row;
        way = -way;
    }
    part(&out, 0.0, length)
}

/// Ways that go on from a node: for each the way, and its next node.
fn next<'h>(h: &'h Harness, node: &Node, from: Option<usize>) -> Vec<(usize, &'h Node)> {
    h.tree.at(node).into_iter().filter(|w| Some(*w) != from).map(|w| (w, h.tree.ways[w].other(node))).collect()
}

/// The longest way through the tree from a node on, as its pieces.
fn longest(h: &Harness, node: &Node, from: Option<usize>) -> (f64, Vec<usize>) {
    let all = next(h, node, from).into_iter().map(|(w, n)| {
        let (mm, mut ways) = longest(h, n, Some(w));
        ways.insert(0, w);
        (mm + h.tree.ways[w].length_mm, ways)
    });
    all.fold((0.0, Vec::new()), |a, b| if b.0 > a.0 { b } else { a })
}

struct Layer<'h> {
    h: &'h Harness,
    /// So far from each other are two ways at least.
    room: f64,
    lines: Vec<Option<Vec<P2>>>,
    crossed: usize,
}

impl Layer<'_> {
    /// Lays ways one behind the other on a line, and then what goes off from them.
    fn along(&mut self, start: &Node, ways: &[usize], line: &[P2]) {
        let mut gone = 0.0;
        let mut node = start.clone();
        let mut off: Vec<(Node, usize, P2, P2)> = Vec::new();
        for (i, w) in ways.iter().enumerate() {
            let way = &self.h.tree.ways[*w];
            let mut own = part(line, gone, gone + way.length_mm);
            gone += way.length_mm;
            let (end, along) = (own[own.len() - 1], heading(&own));
            node = way.other(&node).clone();
            if way.ends[0] == node {
                own.reverse();
            }
            self.lines[*w] = Some(own);
            let on = ways.get(i + 1);
            off.extend(next(self.h, &node, Some(*w)).into_iter().filter(|n| Some(&n.0) != on).map(|n| (node.clone(), n.0, end, along)));
        }
        // The long ones first, as they have fewer places.
        off.sort_by(|a, b| {
            let of = |x: &(Node, usize, P2, P2)| self.h.tree.ways[x.1].length_mm + longest(self.h, self.h.tree.ways[x.1].other(&x.0), Some(x.1)).0;
            of(b).total_cmp(&of(a))
        });
        for (node, way, at, along) in off {
            self.branch(&node, way, at, along);
        }
    }

    fn branch(&mut self, node: &Node, way: usize, at: P2, along: P2) {
        let (more, mut ways) = longest(self.h, self.h.tree.ways[way].other(node), Some(way));
        ways.insert(0, way);
        let length = more + self.h.tree.ways[way].length_mm;
        let mut best: Option<(f64, Vec<P2>)> = None;
        // Long ones go off and then beside the others, so that the board stays small. Short ones go straight.
        let aside = self.room * 1.25;
        let bent = (1..=6).flat_map(|k| [(1.0, 1.0), (-1.0, 1.0), (1.0, -1.0), (-1.0, -1.0)].map(|(up, on)| (f64::from(k) * aside, up, on))).filter(|b| length > 2.0 * b.0).map(|(off, up, on)| {
            let corner = add(at, turned(along, up * (90.0 - on * 30.0)), off / 30f64.to_radians().cos());
            vec![at, corner, add(corner, along, on * (length - far(at, corner)))]
        });
        let straight = [60.0, 45.0, 75.0, 90.0, 30.0, 105.0, 120.0, 135.0, 150.0, 20.0, 160.0].into_iter().flat_map(|a| [a, -a]).map(|a| vec![at, add(at, turned(along, a), length)]);
        for line in bent.chain(straight) {
            // At the knot itself they have to touch.
            let own = part(&line, self.room.min(length * 0.5), length);
            let free = self.lines.iter().flatten().map(|l| nearest(&own, l)).fold(f64::INFINITY, f64::min);
            // Near the knot two that part narrowly are close to each other, which is fine.
            let is_free = free >= self.room * 0.45 && {
                let end = part(&line, (self.room * 2.5).min(length * 0.9), length);
                self.lines.iter().flatten().map(|l| nearest(&end, l)).fold(f64::INFINITY, f64::min) >= self.room
            };
            if is_free {
                best = Some((free, line));
                break;
            }
            if best.as_ref().is_none_or(|b| free > b.0) {
                best = Some((free, line));
            }
        }
        let Some((free, line)) = best else { return };
        self.crossed += usize::from(free < 1.0);
        self.along(node, &ways, &line);
    }
}

/// Lays a harness on a board that is at most so wide.
pub fn lay(h: &Harness, wide: f64) -> Result<Laid, String> {
    if h.tree.ways.is_empty() {
        return Err(format!("{} has no way from one plug to another", h.name));
    }
    if let Some(w) = h.tree.ways.iter().find(|w| !(w.length_mm > 0.0 && w.length_mm.is_finite())) {
        return Err(format!("Nobody has said how long {} is, so it can't be laid in its size", w.title()));
    }
    let all: f64 = h.tree.ways.iter().map(|w| w.length_mm).sum();
    if all > LONGEST {
        return Err(format!("{} is {:.0} m long with all its branches. That is too much for a board in its size: make it in pieces", h.name, all / 1000.0));
    }
    // From one end of the longest way through the tree to the other.
    let nodes = h.tree.nodes();
    let first = longest(h, nodes[0], None).1;
    let mut start = nodes[0].clone();
    first.iter().for_each(|w| start = h.tree.ways[*w].other(&start).clone());
    let (length, ways) = longest(h, &start, None);
    let size = h.plugs.iter().map(|p| housing(p.face.holes.len(), &reach(p))[1]).fold(0.0, f64::max);
    let gap = size.clamp(30.0, 90.0);
    let wide = wide.max(4.0 * gap);
    let mut best: Option<Layer> = None;
    // Rows closer together make a smaller board, as long as the branches have room between them.
    for rows in [2.0, 3.0, 4.0, 6.0] {
        let row = (gap * rows).min(wide / 2.0);
        let mut layer = Layer { h, room: gap, lines: vec![None; h.tree.ways.len()], crossed: 0 };
        layer.along(&start, &ways, &snake(length, wide, row));
        let crossed = layer.crossed;
        if best.as_ref().is_none_or(|b| crossed < b.crossed) {
            best = Some(layer);
        }
        if crossed == 0 || length <= wide {
            break;
        }
    }
    let Some(layer) = best else { return Err(format!("{} can't be laid", h.name)) };
    let mut out = Laid { ways: layer.lines.into_iter().map(Option::unwrap_or_default).collect(), crossed: layer.crossed, ..Laid::default() };
    for (w, line) in h.tree.ways.iter().zip(&out.ways) {
        for k in 0..2 {
            let mut own = line.clone();
            if k == 0 {
                own.reverse();
            }
            let at = own[own.len() - 1];
            match &w.ends[k] {
                Node::Plug(e) => out.plugs.push((e.clone(), at, heading(&own))),
                Node::Knot(n) if !out.knots.iter().any(|k| k.0 == *n) => out.knots.push((n.clone(), at)),
                Node::Knot(_) => {}
            }
        }
    }
    Ok(out)
}

/// How far the places of a plug reach, to the right and down.
fn reach(p: &crate::cables::Plug) -> P2 {
    [0, 1].map(|i| p.face.holes.iter().map(|h| h.1[i]).fold(0.0, f64::max))
}

/// How large a plug is drawn: along its wires, and across them. About, as nobody knows the housing.
fn housing(pins: usize, reach: &P2) -> P2 {
    let across = if pins > 1 { reach[0] + 5.0 } else { 6.0 };
    [12.0, across]
}

/// Everything in its size, on a sheet without an end.
fn draw(pen: &mut Pen, h: &Harness, laid: &Laid, shift: P2) {
    let on = |p: P2| [p[0] + shift[0], p[1] + shift[1]];
    for (w, line) in laid.ways.iter().enumerate() {
        let line: Vec<P2> = line.iter().map(|p| on(*p)).collect();
        pen.pale(true);
        pen.line(&line, h.trunks[w].thick.max(1.0));
        pen.pale(false);
        pen.line(&line, 0.25);
        let whole = long(&line);
        let [mm, about] = crate::plan::at_way(h, w);
        // So often that every page has it.
        let times = (whole / 150.0).ceil().max(1.0) as usize;
        for i in 0..times {
            let s = whole * (i as f64 + 0.5) / times as f64;
            let here = part(&line, 0.0, s);
            let (at, d) = (here[here.len() - 1], heading(&here));
            // So that it can be read from below.
            let d = if d[0] < -1e-6 || d[0].abs() <= 1e-6 && d[1] > 0.0 { [-d[0], -d[1]] } else { d };
            let angle = -d[1].atan2(d[0]).to_degrees();
            let above = [d[1], -d[0]];
            let side = h.trunks[w].thick / 2.0 + 3.0;
            let own = |height: f64| Stand { angle, ..Stand::middle(height) };
            let fit = |t: &str, height: f64| height * (whole * 0.9 / Pen::width(t, height)).min(1.0);
            pen.text(&mm, add(at, above, side), own(fit(&mm, 3.5)).bold());
            pen.text(&about, add(at, above, -side), own(fit(&about, 2.5)));
        }
    }
    // Nails on both sides of each way, a little before a branch and before a plug.
    for (w, line) in laid.ways.iter().enumerate() {
        let whole = long(line);
        for end in 0..2 {
            let back = (if h.tree.ways[w].ends[end].plug().is_some() { 15.0f64 } else { 12.0 }).min(whole * 0.4);
            let here = part(line, 0.0, if end == 0 { back } else { whole - back });
            let (at, d) = (here[here.len() - 1], heading(&here));
            for side in [1.0, -1.0] {
                pen.circle(on(add(at, [-d[1], d[0]], side * (h.trunks[w].thick / 2.0 + 1.5))), 1.0, 0.25);
            }
        }
        // And inside of each bend, and along it every 200 mm.
        for i in 1..(whole / 200.0) as usize {
            let here = part(line, 0.0, 200.0 * i as f64);
            let (at, d) = (here[here.len() - 1], heading(&here));
            for side in [1.0, -1.0] {
                pen.circle(on(add(at, [-d[1], d[0]], side * (h.trunks[w].thick / 2.0 + 1.5))), 1.0, 0.25);
            }
        }
    }
    for (name, at) in &laid.knots {
        let at = on(*at);
        pen.line(&[[at[0] - 5.0, at[1]], [at[0] + 5.0, at[1]]], 0.35);
        pen.line(&[[at[0], at[1] - 5.0], [at[0], at[1] + 5.0]], 0.35);
        pen.text(name, [at[0] + 5.0, at[1] - 7.0], Stand::left(5.0).bold());
        let own: Vec<&str> = h.splices.iter().filter(|s| s.at == Node::Knot(name.clone()) && s.name != *name).map(|s| &*s.name).collect();
        if !own.is_empty() {
            pen.text(&own.join(", "), [at[0] + 5.0, at[1] + 7.0], Stand::left(2.5));
        }
    }
    for (end, at, d) in &laid.plugs {
        let Some(p) = h.plug(end) else { continue };
        let [deep, across] = housing(p.face.holes.len(), &reach(p));
        let side = [-d[1], d[0]];
        let corner = |x: f64, y: f64| on(add(add(*at, *d, x), side, y * across / 2.0));
        pen.ring(&[corner(0.0, -1.0), corner(deep, -1.0), corner(deep, 1.0), corner(0.0, 1.0)], 0.5);
        // Here the wires end: the line to cut and measure at.
        pen.line(&[on(add(*at, side, -across / 2.0 - 4.0)), on(add(*at, side, across / 2.0 + 4.0))], 0.25);
        let wires = h.at(end);
        let mut lines = vec![end.to_string()];
        let kind = p.order.as_ref().filter(|o| !o[0].is_empty()).map_or(&p.kind, |o| &o[0]);
        lines.extend(Some(kind.clone()).filter(|k| !k.is_empty()));
        let pins: Vec<String> = wires.iter().map(|(pin, r, _)| format!("{pin} {}", r.color.code()).trim().to_owned()).collect();
        lines.extend(pins.chunks(6).take(6).map(|c| c.join("  ")));
        if pins.len() > 36 {
            lines.push("… all of them are in the drawing".to_owned());
        }
        // Beyond the plug, on the side it looks to.
        let widest = lines.iter().map(|l| Pen::width(l, 2.5)).fold(Pen::width(&lines[0], 4.0), f64::max);
        let high = 5.0 * lines.len() as f64;
        let middle = add(*at, *d, deep + 4.0 + (widest / 2.0 * d[0].abs()).hypot(high / 2.0 * d[1].abs()));
        let corner = on([middle[0] - widest / 2.0, middle[1] - high / 2.0 + 2.5]);
        for (i, l) in lines.iter().enumerate() {
            let stand = if i == 0 { Stand::left(4.0).bold() } else { Stand::left(2.5) };
            pen.text(l, [corner[0], corner[1] + 5.0 * i as f64], stand);
        }
    }
}

/// Where the pages lie.
#[derive(Clone, PartialEq, Debug)]
pub struct Tiles {
    /// The paper as it is turned.
    pub size: P2,
    /// Upper left corner of what the first page shows, in the plane of [`Laid`].
    pub from: P2,
    pub columns: usize,
    pub rows: usize,
}

impl Tiles {
    /// What one page shows.
    fn inner(&self) -> P2 {
        self.size.map(|s| s - 2.0 * MARGIN)
    }

    pub fn count(&self) -> usize {
        self.columns * self.rows
    }

    /// Where a place of the board is on a page, which may be beside the paper.
    pub fn on_page(&self, p: P2, column: usize, row: usize) -> P2 {
        let step = self.inner().map(|s| s - OVERLAP);
        [p[0] - self.from[0] - column as f64 * step[0] + MARGIN, p[1] - self.from[1] - row as f64 * step[1] + MARGIN]
    }

    /// `B3`: the row as a letter, and the column.
    pub fn name(column: usize, row: usize) -> String {
        format!("{}{}", crate::bundle::letters(row), column + 1)
    }

    /// As few pages as possible, with the paper upright or lying.
    fn over(all: Area, paper: P2) -> Tiles {
        let one = |size: P2| {
            let mut t = Tiles { size, from: all.min, columns: 1, rows: 1 };
            let inner = t.inner();
            let need = |i: usize| (((all.size()[i] - OVERLAP) / (inner[i] - OVERLAP)).ceil() as usize).max(1);
            (t.columns, t.rows) = (need(0), need(1));
            // In the middle of them.
            let count = [t.columns, t.rows];
            t.from = [0, 1].map(|i| all.min[i] - (count[i] as f64 * (inner[i] - OVERLAP) + OVERLAP - all.size()[i]) / 2.0);
            t
        };
        let (small, large) = (paper[0].min(paper[1]), paper[0].max(paper[1]));
        let (lying, upright) = (one([large, small]), one([small, large]));
        if upright.count() < lying.count() { upright } else { lying }
    }
}

/// How much paper the whole takes.
fn bounds(h: &Harness, laid: &Laid) -> Area {
    let mut pen = Pen::default();
    draw(&mut pen, h, laid, [0.0; 2]);
    pen.used.unwrap_or_default().grown(5.0)
}

pub fn tiles(h: &Harness, laid: &Laid, paper: P2) -> Tiles {
    Tiles::over(bounds(h, laid), paper)
}

/// The pages: first one that shows how the others lie, then each of them in 1:1. `paper` is its name and size.
pub fn pages(name: &str, h: &Harness, paper: (&'static str, P2), wide: f64, date: &str) -> Result<Vec<Drawing>, String> {
    let laid = lay(h, wide)?;
    let t = tiles(h, &laid, paper.1);
    if t.count() > MOST {
        return Err(format!("{} would take {} pages of {}. Take larger paper or make the harness in pieces", h.name, t.count(), paper.0));
    }
    let count = t.count() + 1;
    let about = About { name: name.to_owned(), date: date.to_owned(), made_of: format!("{} × {} pages", t.columns, t.rows), what: "Board", ..About::default() };
    let mut out = vec![overview(h, &laid, &t, paper, &about, count)];
    for row in 0..t.rows {
        for column in 0..t.columns {
            out.push(tile(h, &laid, &t, paper.0, [column, row], count));
        }
    }
    Ok(out)
}

fn overview(h: &Harness, laid: &Laid, t: &Tiles, paper: (&'static str, P2), about: &About, count: usize) -> Drawing {
    let inner = t.inner();
    let whole = [0, 1].map(|i| [t.columns, t.rows][i] as f64 * (inner[i] - OVERLAP) + OVERLAP);
    let space = room(paper.1);
    let words = Notes(vec![
        format!("Print the pages in 1:1, without “fit to page”. On each of them the two lines at the edge are {RULER} mm long: measure them before you go on."),
        format!("Lay the pages over each other by {OVERLAP} mm so that the crosses meet, and glue them onto a board."),
        "Put a nail into each small circle, and lay the wires between them. A plug begins at its thin line, and there its wires are measured from.".to_owned(),
        "Cut each wire as long as the table says, and some millimetres more for what you strip.".to_owned(),
    ]);
    let high = words.height(space.size()[0]) + 8.0;
    let view = [space.size()[0], space.size()[1] - high];
    let scale = (view[0] / whole[0]).min(view[1] / whole[1]).min(1.0);
    let mut sheet = Sheet::new(paper, &format!("Board for {}", h.name), &About { is_to_scale: false, name: about.name.clone(), date: about.date.clone(), made_of: about.made_of.clone(), what: about.what, ..About::default() }, Scale::ONE, [1, count], &SheetChange { key: format!("{} board", h.name), ..SheetChange::default() });
    let corner = [space.min[0] + (view[0] - whole[0] * scale) / 2.0, space.min[1] + 4.0];
    let on = |p: P2| [corner[0] + (p[0] - t.from[0]) * scale, corner[1] + (p[1] - t.from[1]) * scale];
    for row in 0..t.rows {
        for column in 0..t.columns {
            let a = [column as f64 * (inner[0] - OVERLAP) * scale + corner[0], row as f64 * (inner[1] - OVERLAP) * scale + corner[1]];
            let b = [a[0] + inner[0] * scale, a[1] + inner[1] * scale];
            sheet.canvas.ring(&[a, [b[0], a[1]], b, [a[0], b[1]]], 0.13);
            let size = (inner[1] * scale * 0.2).clamp(1.8, 6.0);
            sheet.canvas.pale(true);
            sheet.canvas.text(&Tiles::name(column, row), [a[0] + size * 0.6, a[1] + size], Stand::left(size));
            sheet.canvas.pale(false);
        }
    }
    for (w, line) in laid.ways.iter().enumerate() {
        let line: Vec<P2> = line.iter().map(|p| on(*p)).collect();
        sheet.canvas.line(&line, (h.trunks[w].thick * scale).clamp(0.35, 2.0));
    }
    for (end, at, d) in &laid.plugs {
        let p = on(*at);
        sheet.canvas.area(&ecad_drawing::around(p, 1.2, 16));
        let words = end.to_string();
        let side = if d[0].abs() > 0.3 { d[0].signum() } else { 0.0 };
        let stand = if side < 0.0 { [p[0] - 2.5 - Pen::width(&words, 2.5), p[1] - 3.0] } else { [p[0] + 2.5, p[1] + if d[1] < -0.3 { -3.0 } else { 3.0 }] };
        let stand = [stand[0].max(space.min[0]).min(space.max[0] - Pen::width(&words, 2.5)), stand[1]];
        sheet.canvas.text(&words, stand, Stand::left(2.5).bold());
    }
    words.draw(&mut sheet, [space.min[0], space.max[1] - high + 6.0], space.size()[0]);
    sheet.finish()
}

fn tile(h: &Harness, laid: &Laid, t: &Tiles, paper: &'static str, [column, row]: [usize; 2], count: usize) -> Drawing {
    let inner = t.inner();
    let window = Area { min: [MARGIN; 2], max: [MARGIN + inner[0], MARGIN + inner[1]] };
    let mut pen = Pen::default();
    pen.window = Some(window);
    draw(&mut pen, h, laid, t.on_page([0.0; 2], column, row));
    pen.window = None;
    // Crosses in the middle of what two pages share.
    let half = OVERLAP / 2.0;
    for x in [window.min[0] + half, window.max[0] - half] {
        for y in [window.min[1] + half, window.max[1] - half] {
            pen.line(&[[x - half, y], [x + half, y]], 0.13);
            pen.line(&[[x, y - half], [x, y + half]], 0.13);
        }
    }
    let line = |pen: &mut Pen, a: P2, b: P2| {
        pen.line(&[a, b], 0.25);
        let d = if a[1] == b[1] { [0.0, 1.5] } else { [1.5, 0.0] };
        for p in [a, b] {
            pen.line(&[[p[0] - d[0], p[1] - d[1]], [p[0] + d[0], p[1] + d[1]]], 0.25);
        }
    };
    let (left, bottom) = (MARGIN - 4.5, t.size[1] - MARGIN + 3.0);
    line(&mut pen, [MARGIN, bottom], [MARGIN + RULER, bottom]);
    line(&mut pen, [left, MARGIN], [left, MARGIN + RULER]);
    let name = Tiles::name(column, row);
    pen.text(&format!("{RULER} mm, and so is the line at the left. {}, page {name}", h.name), [MARGIN + RULER + 4.0, bottom], Stand::left(2.5));
    pen.text(&name, [t.size[0] - MARGIN - 12.0, bottom - 0.5], Stand::left(4.5).bold());
    let number = 2 + row * t.columns + column;
    let sheet = Sheet {
        key: format!("{} board {name}", h.name),
        canvas: pen,
        title: format!("{} {name}, {number} / {count}", h.name),
        paper,
        size: t.size,
        scale: Scale::ONE,
        pieces: Vec::new(),
        hidden: Vec::new(),
        doubts: Vec::new(),
        change: SheetChange::default(),
    };
    sheet.finish()
}
