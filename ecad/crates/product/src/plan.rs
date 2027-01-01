//! The drawing of a cable for whoever makes it: its plugs with their pins at both sides, the way between them with each
//! length and branch, a table of all wires, what to order, and notes. It is not to scale: the lengths are written on it.

use crate::bundle::Node;
use crate::cables::{Foot, Harness, Plug, harnesses, orders};
use crate::file::End;
use crate::trial::{APART_MEGOHMS, Step, amount, steps};
use crate::whole::Whole;
use ecad_drawing::{About, Area, Drawing, Notes, P2, PAPERS, Pen, Scale, Sheet, SheetChange, Table, room};
use ecad_scene::Stand;

/// Where the nodes are, on a plane that is as wide as one: plugs of one side at 0, of the other at 1.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Plan {
    /// The plugs at the left and the right, from above to below.
    pub sides: [Vec<End>; 2],
    /// Each knot, with how far it is to the right.
    pub knots: Vec<(String, f64)>,
    /// How many steps there are from one side to the other.
    pub steps: usize,
}

const THIN: f64 = 0.25;
const LETTER: f64 = 2.5;
const SMALL: f64 = 2.0;
/// Between two plugs of one side.
const APART: f64 = 9.0;
/// At least so long is a piece of the cable on paper, or nobody could write on it.
const STEP: f64 = 38.0;
/// Between tables.
const GAP: f64 = 8.0;
/// Longer names are cut.
const LONG: usize = 26;

/// All of one side of a way, seen from there: the plugs, and how deep each knot is, which is how far it is from its
/// farthest plug.
fn side(h: &Harness, node: &Node, from: usize, plugs: &mut Vec<End>, knots: &mut Vec<(String, usize)>) -> usize {
    if let Node::Plug(e) = node {
        plugs.push(e.clone());
        return 0;
    }
    let mut next: Vec<usize> = h.tree.at(node).into_iter().filter(|w| *w != from).collect();
    // Pieces that end at once lie outside, so that the long ones don't cross them.
    next.sort_by_key(|w| h.tree.ways[*w].other(node).plug().is_none());
    let half = next.len().div_ceil(2);
    let mut deep = 0;
    // First half of the short ones, then the long, then the others.
    let (short, long): (Vec<usize>, Vec<usize>) = next.into_iter().partition(|w| h.tree.ways[*w].other(node).plug().is_some());
    let (above, below) = short.split_at(half.min(short.len()).min(short.len().div_ceil(2)));
    for w in above.iter().chain(&long).chain(below) {
        deep = deep.max(1 + side(h, h.tree.ways[*w].other(node), *w, plugs, knots));
    }
    if let Node::Knot(k) = node {
        knots.push((k.clone(), deep));
    }
    deep
}

impl Plan {
    /// The plugs of one board stand at the left, if a way parts them from all others.
    pub fn of(h: &Harness) -> Plan {
        let mut best: Option<((bool, usize, bool, usize), Plan)> = None;
        for (w, way) in h.tree.ways.iter().enumerate() {
            for k in 0..2 {
                let mut sides = [Vec::new(), Vec::new()];
                let mut knots = [Vec::new(), Vec::new()];
                let mut deep = [0; 2];
                for (s, node) in [&way.ends[k], &way.ends[1 - k]].into_iter().enumerate() {
                    deep[s] = side(h, node, w, &mut sides[s], &mut knots[s]);
                }
                let Some(first) = sides[0].first() else { continue };
                // Without boards each plug stands for itself.
                fn board(e: &End) -> &str {
                    if e.board.is_empty() { &e.plug } else { &e.board }
                }
                let is_one = sides[0].iter().all(|e| board(e) == board(first)) && sides[1].iter().all(|e| board(e) != board(first));
                let is_first = h.plugs.first().is_some_and(|p| board(&p.end) == board(first));
                let worth = (is_one, if is_one { sides[0].len() } else { 0 }, is_first, h.trunks[w].wires);
                if best.as_ref().is_some_and(|b| b.0 >= worth) {
                    continue;
                }
                let steps = deep[0] + deep[1] + 1;
                let at = |deep: usize| deep as f64 / steps as f64;
                let left = knots[0].iter().map(|(n, d)| (n.clone(), at(*d)));
                let right = knots[1].iter().map(|(n, d)| (n.clone(), 1.0 - at(*d)));
                best = Some((worth, Plan { knots: left.chain(right).collect(), steps, sides }));
            }
        }
        best.map(|b| b.1).unwrap_or_default()
    }

    /// The places of all nodes, for plugs that are at these heights on either side. A knot is in the middle of what hangs
    /// on it.
    pub fn places(&self, h: &Harness, heights: &[Vec<f64>; 2]) -> Vec<(Node, P2)> {
        let mut out: Vec<(Node, P2)> = Vec::new();
        for s in 0..2 {
            out.extend(self.sides[s].iter().zip(&heights[s]).map(|(e, y)| (Node::Plug(e.clone()), [s as f64, *y])));
        }
        // From the outside to the middle, so that all that hang on a knot are known.
        let mut knots: Vec<&(String, f64)> = self.knots.iter().collect();
        let deep = |x: f64| x.min(1.0 - x);
        let is_left = |x: f64| x < 0.5;
        knots.sort_by(|a, b| deep(a.1).total_cmp(&deep(b.1)));
        for (name, x) in knots {
            let node = Node::Knot(name.clone());
            let around: Vec<(Node, P2)> = h.tree.at(&node).iter().filter_map(|w| out.iter().find(|p| p.0 == *h.tree.ways[*w].other(&node)).cloned()).collect();
            let outer: Vec<f64> = around.iter().filter(|p| if is_left(*x) { p.1[0] < *x } else { p.1[0] > *x }).map(|p| p.1[1]).collect();
            let all: Vec<f64> = if outer.is_empty() { around.iter().map(|p| p.1[1]).collect() } else { outer };
            let (low, high) = all.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |m, y| (m.0.min(*y), m.1.max(*y)));
            let y = if low.is_finite() { (low + high) / 2.0 } else { 0.5 };
            out.push((node, [*x, y]));
        }
        out
    }

    /// The line of a way: from its knot along the height of the outer end. With where its words go.
    pub fn line(h: &Harness, places: &[(Node, P2)], way: usize) -> Option<(Vec<P2>, [P2; 2])> {
        let at = |n: &Node| places.iter().find(|p| p.0 == *n).map(|p| p.1);
        let w = &h.tree.ways[way];
        let (a, b) = (at(&w.ends[0])?, at(&w.ends[1])?);
        let (a, b) = if a[0] <= b[0] { (a, b) } else { (b, a) };
        // The end that is nearer to its side of the drawing is the outer one.
        let is_left = a[0] < 1.0 - b[0];
        let y = if is_left { a[1] } else { b[1] };
        let mut line = if is_left { vec![a, [b[0], y], b] } else { vec![a, [a[0], y], b] };
        line.dedup();
        Some((line, [[a[0], y], [b[0], y]]))
    }
}

fn short(text: &str) -> String {
    if text.chars().count() <= LONG { text.to_owned() } else { text.chars().take(LONG - 1).chain(['…']).collect() }
}

fn number(v: f64) -> String {
    let text = format!("{v:.1}");
    text.strip_suffix(".0").map(str::to_owned).unwrap_or(text)
}

fn words(all: &[&str]) -> Vec<String> {
    all.iter().map(|w| (*w).to_owned()).collect()
}

/// The pins of one plug, with the wire in each and where it goes.
fn pins(h: &Harness, end: &End) -> Table {
    let rows = h.at(end).into_iter().map(|(pin, r, k)| {
        let to = match &r.feet[1 - k] {
            Foot::Pin(e, pin) => format!("{e} {pin}"),
            Foot::Splice(i) => h.splices[*i].name.clone(),
        };
        vec![pin.to_owned(), short(&r.nets[k]), r.color.code(), r.number.to_string(), short(&to)]
    });
    let plug = h.plug(end);
    let kind = plug.map(|p| p.order.as_ref().filter(|o| !o[0].is_empty()).map_or(p.kind.clone(), |o| format!("{}, {}", p.kind, o[0]))).unwrap_or_default();
    let title = if kind.is_empty() { end.to_string() } else { format!("{end}: {kind}") };
    Table { title, head: words(&["Pin", "Signal", "Colour", "Wire", "Goes to"]), rows: rows.collect() }
}

fn wires(h: &Harness) -> Table {
    let is_twisted = h.runs.iter().any(|r| r.twisted.is_some());
    let mut head = words(&["Wire", "From", "To", "Signal", "Colour", "Copper", "Cut to"]);
    if is_twisted {
        head.push("Twist with".to_owned());
    }
    let (has_why, has_cable) = (h.runs.iter().any(|r| !r.why.is_empty()), !h.jackets.is_empty());
    if has_cable {
        head.push("In cable".to_owned());
    }
    if has_why {
        head.push("Carries, gets, loses".to_owned());
    }
    let rows = h.runs.iter().map(|r| {
        let net = r.nets.iter().find(|n| !n.is_empty()).map(|n| short(n)).unwrap_or_default();
        let copper = r.wire_mm2.map(|w| format!("{w} mm²")).unwrap_or_default();
        let mut row = vec![r.number.to_string(), h.foot(&r.feet[0]), h.foot(&r.feet[1]), net, r.color.code(), copper, format!("{} mm", number(r.cut_mm))];
        if is_twisted {
            row.push(r.twisted.map(|t| t.to_string()).unwrap_or_default());
        }
        if has_cable {
            row.push(h.jackets.iter().find(|j| j.runs.contains(&r.number)).map(|j| j.name.clone()).unwrap_or_default());
        }
        if has_why {
            row.push(r.why.clone());
        }
        row
    });
    Table { title: "Wires".to_owned(), head, rows: rows.collect() }
}

/// Cables with a skin of their own, and where their braid goes.
fn shields(h: &Harness) -> Option<Table> {
    let rows: Vec<Vec<String>> = h
        .jackets
        .iter()
        .map(|j| {
            let shield = match &j.shield {
                None => "none".to_owned(),
                Some(f) if f.is_empty() => "open at both ends".to_owned(),
                Some(f) => f.iter().map(|f| h.foot(f)).collect::<Vec<_>>().join(", "),
            };
            vec![j.name.clone(), j.runs.len().to_string(), format!("{} mm", number(j.length_mm)), shield]
        })
        .collect();
    (!rows.is_empty()).then(|| Table { title: "Cables with a skin".to_owned(), head: words(&["Cable", "Wires", "Length", "Shield goes to"]), rows })
}

/// What to measure once it is made, with room for a tick.
fn tests(h: &Harness) -> Table {
    let all = steps(h);
    let joined = all.iter().filter_map(|s| if let Step::Joined { from, to, most_ohms } = s { Some((from, to, most_ohms)) } else { None });
    let rows = joined.enumerate().map(|(i, (a, b, most))| vec![(i + 1).to_string(), format!("{} {}", a.0, a.1), format!("{} {}", b.0, b.1), amount(*most), String::new()]);
    Table { title: "Test: these are joined, and each against all others is open".to_owned(), head: words(&["Step", "From", "To", "At most", "Good"]), rows: rows.collect() }
}

fn parts(h: &Harness) -> Table {
    let rows = orders(std::slice::from_ref(h)).into_iter().map(|o| vec![o.what, o.number, format!("{} {}", o.count, o.unit), o.exact.map(|m| format!("{m:.2} m")).unwrap_or_default()]);
    Table { title: "What it is made of".to_owned(), head: words(&["Part", "Number", "Order", "In it"]), rows: rows.collect() }
}

fn notes(h: &Harness) -> Notes {
    let mut out = vec!["Not to scale. Lengths go from the end of a plug to the end of another, or to the middle of a branch.".to_owned()];
    let mut colors: Vec<_> = h.runs.iter().map(|r| r.color).collect();
    colors.sort_unstable();
    colors.dedup();
    let names: Vec<String> = colors.iter().map(|c| format!("{c} {}", c.name())).collect();
    out.push(format!("Colours: {}.", names.join(", ")));
    if h.runs.iter().any(|r| r.twisted.is_some()) {
        out.push("Twist the two wires of a pair with each other over their whole length.".to_owned());
    }
    match &h.splices[..] {
        [] => {}
        [one] => out.push(format!("{} is a splice: it joins wires at the branch where it stands. It needs a sleeve of its own.", one.name)),
        [first, ..] => out.push(format!("{} and so on are splices: they join wires at the branch where they stand. Each needs a sleeve of its own.", first.name)),
    }
    if h.trunks.iter().any(|t| t.sleeve.is_some()) {
        out.push("The thickness is worked out from usual wires with insulation for 300 V. Measure yours first.".to_owned());
    }
    if h.plugs.iter().any(|p| p.order.as_ref().is_none_or(|o| o[0].is_empty())) {
        out.push("Falkonda doesn’t know the housing of every plug here: choose it by its data sheet.".to_owned());
    }
    if h.runs.iter().any(|r| !r.why.is_empty()) {
        out.push(format!("How much a wire carries and how warm it gets: {}. Never more than about 10 A for each mm².", crate::warm::SOURCES));
    }
    if h.plugs.iter().any(|p| !p.face.is_sure) {
        out.push("Where the places of a plug are not known, they are drawn in their order. Look for the number 1 on the housing.".to_owned());
    }
    out.push(format!("Test it before it goes in: first each step of the list, then each group against all others, which takes more than {APART_MEGOHMS} MΩ."));
    out.extend(h.doubts.iter().cloned());
    Notes(out)
}

/// What is written at a way: its length, and what runs through it.
pub fn at_way(h: &Harness, way: usize) -> [String; 2] {
    let t = &h.trunks[way];
    let mut about = if t.wires == 1 { "1 wire".to_owned() } else { format!("{} wires, ⌀ {}", t.wires, number(t.thick)) };
    let is_braided = h.jackets.iter().any(|j| j.shield.is_some() && h.runs.iter().any(|r| r.ways.contains(&way) && j.runs.contains(&r.number)));
    if is_braided {
        about += ", shield";
    }
    if let Some(s) = t.sleeve {
        about += &format!(", sleeve {}", number(s));
    }
    [format!("{} mm", number(h.tree.ways[way].length_mm)), about]
}

/// A plug with its places as one sees them who pushes the wires in: number above, colour below.
struct Looks<'h> {
    h: &'h Harness,
    plug: &'h Plug,
}

/// A plug with more places than this has only its table, as nobody could read the picture.
const PLACES: usize = 80;

impl Looks<'_> {
    /// How much larger it is drawn than it is.
    fn grows(&self) -> f64 {
        let at: Vec<P2> = self.plug.face.holes.iter().map(|h| h.1).collect();
        let mut least = f64::INFINITY;
        for (i, a) in at.iter().enumerate() {
            at[..i].iter().for_each(|b| least = least.min((a[0] - b[0]).abs().max((a[1] - b[1]).abs())));
        }
        if least.is_finite() && least > 0.05 { PLACE / least } else { 1.0 }
    }

    fn is_shown(&self) -> bool {
        (1..=PLACES).contains(&self.plug.face.holes.len())
    }

    fn size(&self) -> P2 {
        if !self.is_shown() {
            return [0.0; 2];
        }
        let k = self.grows();
        let reach = [0, 1].map(|i| self.plug.face.holes.iter().map(|h| h.1[i]).fold(0.0, f64::max) * k);
        [(reach[0] + PLACE + 3.0).max(34.0), reach[1] + PLACE + 3.0 + 5.0]
    }

    fn draw(&self, c: &mut Pen, [x, y]: P2) {
        if !self.is_shown() {
            return;
        }
        let words = if self.plug.face.is_sure { "Seen from the wires" } else { "Places in their order only" };
        c.text(words, [x, y + 2.0], Stand::left(SMALL));
        let k = self.grows();
        let at = self.h.at(&self.plug.end);
        let reach = [0, 1].map(|i| self.plug.face.holes.iter().map(|h| h.1[i]).fold(0.0, f64::max) * k);
        let corner = [x, y + 4.5];
        let far = [corner[0] + reach[0] + PLACE + 3.0, corner[1] + reach[1] + PLACE + 3.0];
        c.ring(&[corner, [far[0], corner[1]], far, [corner[0], far[1]]], 0.5);
        for (i, (pin, p)) in self.plug.face.holes.iter().enumerate() {
            let middle = [corner[0] + 1.5 + PLACE / 2.0 + p[0] * k, corner[1] + 1.5 + PLACE / 2.0 + p[1] * k];
            let half = PLACE / 2.0 - 0.4;
            let square = |s: f64| [[middle[0] - s, middle[1] - s], [middle[0] + s, middle[1] - s], [middle[0] + s, middle[1] + s], [middle[0] - s, middle[1] + s]];
            // Two wires of one colour in a place are told by the table, two colours by both.
            let mut codes: Vec<String> = at.iter().filter(|a| a.0 == pin).map(|a| a.1.color.code()).collect();
            codes.dedup();
            let code = codes.join("+");
            c.ring(&square(half), if i == 0 { 0.5 } else { THIN });
            let fit = |t: &str, height: f64| height * ((2.0 * half - 0.6) / Pen::width(t, height)).min(1.0);
            c.text(pin, [middle[0], middle[1] - 1.3], Stand::middle(fit(pin, 1.9)).bold());
            if code.is_empty() {
                c.line(&[[middle[0] - 0.9, middle[1] + 1.4], [middle[0] + 0.9, middle[1] + 1.4]], HAIR);
            } else {
                c.text(&code, [middle[0], middle[1] + 1.4], Stand::middle(fit(&code, 1.7)));
            }
        }
    }
}

/// So large is a place of a plug on paper.
const PLACE: f64 = 6.0;
const HAIR: f64 = 0.13;

/// What stands at one plug: its table, and below it the plug itself.
struct Stack<'h> {
    table: Table,
    looks: Option<Looks<'h>>,
}

impl Stack<'_> {
    fn size(&self) -> P2 {
        let ([w, h], [v, k]) = (self.table.size(), self.looks.as_ref().map_or([0.0; 2], Looks::size));
        [w.max(v), h + if k > 0.0 { k + 2.0 } else { 0.0 }]
    }
}

/// Draws the plugs and the way between them into a room that is large enough.
fn picture(sheet: &mut Sheet, h: &Harness, plan: &Plan, stacks: &[Vec<Stack>; 2], at: Area) {
    let wide = |s: usize| stacks[s].iter().map(|t| t.size()[0]).fold(0.0, f64::max);
    let high = |s: usize| stacks[s].iter().map(|t| t.size()[1] + APART).sum::<f64>() - APART;
    let body = 7.0;
    let mut heights = [Vec::new(), Vec::new()];
    for s in 0..2 {
        let mut y = at.min[1] + (at.size()[1] - high(s)) / 2.0;
        for t in &stacks[s] {
            let ([w, tall], whole) = (t.table.size(), t.size()[1]);
            let x = if s == 0 { at.min[0] + wide(0) - w } else { at.max[0] - wide(1) };
            t.table.draw(sheet, [x, y]);
            if let Some(l) = &t.looks {
                let x = if s == 0 { x + w - l.size()[0] } else { x };
                l.draw(&mut sheet.canvas, [x, y + tall + 2.0]);
            }
            // Where the cable goes into the plug, beside the rows of its pins.
            let row = 5.5;
            let middle = y + (tall + row) / 2.0;
            let half = ((tall - 2.0 * row) / 2.0).clamp(3.0, 9.0);
            let x = if s == 0 { x + w } else { x - body };
            sheet.canvas.pale(true);
            sheet.canvas.area(&[[x, middle - half], [x + body, middle - half], [x + body, middle + half], [x, middle + half]]);
            sheet.canvas.pale(false);
            sheet.canvas.ring(&[[x, middle - half], [x + body, middle - half], [x + body, middle + half], [x, middle + half]], THIN);
            heights[s].push(middle);
            y += whole + APART;
        }
    }
    let (left, right) = (at.min[0] + wide(0) + body, at.max[0] - wide(1) - body);
    let on = |[x, y]: P2| [left + (right - left) * x, y];
    let places = plan.places(h, &heights);
    for w in 0..h.tree.ways.len() {
        let Some((line, [a, b])) = Plan::line(h, &places, w) else { continue };
        let line: Vec<P2> = line.into_iter().map(on).collect();
        sheet.canvas.line(&line, (h.trunks[w].thick * 0.2).clamp(0.5, 2.5));
        let (a, b) = (on(a), on(b));
        let middle = (a[0] + b[0]) / 2.0;
        let [long, about] = at_way(h, w);
        sheet.canvas.text(&long, [middle, a[1] - 3.2], Stand::middle(LETTER).bold());
        let fits = (b[0] - a[0] - 4.0) / Pen::width(&about, SMALL);
        sheet.canvas.text(&about, [middle, a[1] + 3.2], Stand::middle(SMALL * fits.clamp(0.6, 1.0)));
    }
    for (node, p) in &places {
        let Node::Knot(name) = node else { continue };
        let p = on(*p);
        sheet.canvas.area(&ecad_drawing::around(p, 1.6, 24));
        sheet.canvas.text(name, [p[0] + 3.0, p[1] - 4.2], Stand::left(3.5).bold());
        // In a file that was read, the place has the name of its first splice.
        let own: Vec<usize> = (0..h.splices.len()).filter(|s| h.splices[*s].at == *node).collect();
        if !own.is_empty() && !(own.len() == 1 && h.splices[own[0]].name == *name) {
            let names = in_a_row(h, &own);
            sheet.canvas.text(&names, [p[0] - 3.0 - Pen::width(&names, LETTER), p[1] - 4.2], Stand::left(LETTER));
        }
    }
}

/// Names of splices as somebody would write them: `S1 to S4, S7`.
fn in_a_row(h: &Harness, all: &[usize]) -> String {
    let rows = all.chunk_by(|a, b| a + 1 == *b).map(|row| match row {
        [a, b] => format!("{}, {}", h.splices[*a].name, h.splices[*b].name),
        [first, .., last] => format!("{} to {}", h.splices[*first].name, h.splices[*last].name),
        _ => h.splices[row[0]].name.clone(),
    });
    rows.collect::<Vec<String>>().join(", ")
}

/// Something that goes below the picture, or on a sheet of its own.
enum Block {
    Table(Table),
    Notes(Notes, f64),
}

impl Block {
    fn size(&self) -> P2 {
        match self {
            Block::Table(t) => t.size(),
            Block::Notes(n, width) => [*width, n.height(*width)],
        }
    }

    fn draw(&self, sheet: &mut Sheet, at: P2) {
        match self {
            Block::Table(t) => t.draw(sheet, at),
            Block::Notes(n, width) => n.draw(sheet, at, *width),
        }
    }
}

/// Lays blocks into columns from the left. Gives how many of them had room, with their places.
fn columns(blocks: &[Block], room: Area) -> Vec<P2> {
    let mut out: Vec<P2> = Vec::new();
    let (mut x, mut y, mut wide) = (room.min[0], room.min[1], 0.0f64);
    for b in blocks {
        let [w, h] = b.size();
        if y > room.min[1] && y + h > room.max[1] {
            (x, y, wide) = (x + wide + GAP, room.min[1], 0.0);
        }
        // The first one is laid in any case, so that this ends.
        if !out.is_empty() && x + w > room.max[0] || h > room.size()[1] + 0.01 && !out.is_empty() {
            break;
        }
        out.push([x, y]);
        y += h + GAP;
        wide = wide.max(w);
    }
    out
}

/// The sheets for one cable. Most need only one.
pub fn sheets(name: &str, h: &Harness, date: &str) -> Vec<Drawing> {
    let plan = Plan::of(h);
    let tables = [0, 1].map(|s| plan.sides[s].iter().map(|e| Stack { table: pins(h, e), looks: h.plug(e).map(|plug| Looks { h, plug }) }).collect::<Vec<Stack>>());
    let wide = |s: usize| tables[s].iter().map(|t| t.size()[0]).fold(0.0, f64::max);
    let high = |s: usize| tables[s].iter().map(|t| t.size()[1] + APART).sum::<f64>() - APART;
    let needed = [wide(0) + wide(1) + 14.0 + STEP * plan.steps as f64, high(0).max(high(1)).max(14.0)];
    // The first two are A4 and A3. A drawing that lies is easier to read here, so it begins with A3.
    let paper = PAPERS[1..].iter().find(|p| {
        let r = room(p.1).size();
        needed[0] <= r[0] && needed[1] <= r[1]
    });
    let paper = *paper.unwrap_or(&PAPERS[4]);
    let first = room(paper.1);
    let high_most = room(PAPERS[1].1).size()[1];
    let mut blocks: Vec<Block> = Vec::new();
    blocks.extend(wires(h).parts(high_most).into_iter().map(Block::Table));
    blocks.extend(parts(h).parts(high_most).into_iter().map(Block::Table));
    blocks.extend(shields(h).iter().flat_map(|t| t.parts(high_most)).map(Block::Table));
    blocks.extend(tests(h).parts(high_most).into_iter().map(Block::Table));
    // Beside the title block there is room for the notes, which are read first.
    let corner = Area { min: [first.min[0], first.max[1] + 1.0], max: [paper.1[0] - 10.0 - 180.0 - GAP, paper.1[1] - 10.0] };
    let words = notes(h);
    let is_in_corner = words.height(corner.size()[0]) <= corner.size()[1];
    if !is_in_corner {
        blocks.push(Block::Notes(notes(h), 120.0));
    }
    // Below the picture, if all of it has room there.
    let below = Area { min: [first.min[0], first.min[1] + needed[1] + 2.0 * GAP], max: first.max };
    let is_together = below.size()[1] > 0.0 && blocks.iter().all(|b| b.size()[1] <= below.size()[1]) && columns(&blocks, below).len() == blocks.len();
    let mut laid: Vec<Vec<(P2, Block)>> = vec![Vec::new()];
    if is_together {
        let at = columns(&blocks, below);
        laid[0] = at.into_iter().zip(blocks).collect();
    } else {
        while !blocks.is_empty() {
            let at = columns(&blocks, room(PAPERS[1].1));
            let rest = blocks.split_off(at.len());
            laid.push(at.into_iter().zip(std::mem::replace(&mut blocks, rest)).collect());
        }
    }
    let count = laid.len();
    let copper: Vec<f64> = h.runs.iter().filter_map(|r| r.wire_mm2).collect();
    let (thin, thick) = copper.iter().fold((f64::INFINITY, 0.0f64), |m, w| (m.0.min(*w), m.1.max(*w)));
    let made_of = match () {
        () if copper.is_empty() => format!("{} wires", h.runs.len()),
        () if thin == thick => format!("{} wires, {thin} mm²", h.runs.len()),
        () => format!("{} wires, {thin} to {thick} mm²", h.runs.len()),
    };
    let about = About { name: name.to_owned(), date: date.to_owned(), made_of, what: "Cable", is_to_scale: false, ..About::default() };
    let title = format!("Cable {}", h.name);
    let page = |(i, blocks): (usize, Vec<(P2, Block)>)| {
        let paper = if i == 0 { paper } else { PAPERS[1] };
        let key = if i == 0 { h.name.clone() } else { format!("{} {}", h.name, i + 1) };
        let mut sheet = Sheet::new(paper, &title, &about, Scale::ONE, [i + 1, count], &SheetChange { key, ..SheetChange::default() });
        if i == 0 {
            let at = if is_together { Area { min: first.min, max: [first.max[0], first.min[1] + needed[1]] } } else { first };
            picture(&mut sheet, h, &plan, &tables, at);
            if is_in_corner {
                words.draw(&mut sheet, corner.min, corner.size()[0]);
            }
        }
        blocks.iter().for_each(|(at, b)| b.draw(&mut sheet, *at));
        sheet.finish()
    };
    laid.into_iter().enumerate().map(page).collect()
}

/// The day for the title block, as `2026-12-31`.
pub fn today() -> String {
    ecad_fab::Stamp::now().time.split('T').next().unwrap_or_default().to_owned()
}

/// The sheets of all cables of a product.
pub fn drawings(whole: &Whole, date: &str) -> Vec<Drawing> {
    harnesses(whole).iter().flat_map(|h| sheets(&whole.product.name, h, date)).collect()
}
