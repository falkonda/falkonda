//! A picture of a board with a label at each pin of its plugs: what it is called, and which pin of the processor it
//! reaches. For the page of a board, so that nobody has to open its schematic to join a wire.
//!
//! Everything is made of lines with round ends: a box is a short thick one. So the picture file and the drawing that
//! stays sharp at any size hold exactly the same.

mod labels;
mod paint;
mod spread;

pub use labels::{Kind, Label, labels, plugs};
pub use paint::{png, svg};

/// What is in every such drawing, so that one of ours can be told from other files.
pub const MARK: &str = "<!-- Falkonda pinout -->";

use ecad_geom::Pt;
use ecad_text::{Align, Style};
use spread::spread;

/// The board as it is seen, straight from above.
pub struct Seen<'a> {
    /// Red, green, blue and opacity of each point.
    pub rgba: &'a [u8],
    pub size: [usize; 2],
    /// Where a place on the board lies in the picture.
    pub at: &'a dyn Fn(Pt) -> [f32; 2],
}

#[derive(Clone, PartialEq, Debug)]
pub struct Line {
    pub points: Vec<[f32; 2]>,
    pub width: f32,
    pub color: [u8; 3],
}

/// What lies over the picture of the board.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Drawing {
    pub size: [usize; 2],
    /// The left upper corner of the picture of the board.
    pub board: [f32; 2],
    pub lines: Vec<Line>,
    /// Each label in words, for whoever can't see the picture.
    pub words: Vec<String>,
}

const DARK: [u8; 3] = [0x1b, 0x1d, 0x20];
const WHITE: [u8; 3] = [255; 3];
const PALE: [u8; 3] = [0xe3, 0xe6, 0xea];

/// The sides of the board, in the order in which their labels are laid.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Side {
    Left,
    Right,
    Top,
    Bottom,
}

impl Side {
    const ALL: [Side; 4] = [Side::Left, Side::Right, Side::Top, Side::Bottom];

    fn is_upright(self) -> bool {
        matches!(self, Side::Top | Side::Bottom)
    }

    /// From along the side and outwards to across and down.
    fn place(self, edge: f32, along: f32, out: f32) -> [f32; 2] {
        match self {
            Side::Left => [edge - out, along],
            Side::Right => [edge + out, along],
            Side::Top => [along, edge - out],
            Side::Bottom => [along, edge + out],
        }
    }
}

/// One thing to lay beside the board: a label, or the name of a plug above its labels.
struct Piece<'a> {
    label: Option<&'a Label>,
    title: String,
    /// Where its pin is.
    pin: [f32; 2],
    /// Its place along the side that it wants.
    wants: f32,
}

/// Lays the labels round the board.
pub fn draw(all: &[Label], seen: &Seen) -> Drawing {
    let (wide, high) = (seen.size[0] as f32, seen.size[1] as f32);
    // So large that one reads them where the whole picture is as wide as a page.
    let tall = (wide.max(high) / 46.0).clamp(14.0, 48.0);
    let pitch = tall * 1.16;
    let corners = [all.iter().map(|l| (seen.at)(l.pin)).collect::<Vec<_>>()];
    let pins = &corners[0];
    let mut sides: [Vec<Piece>; 4] = Default::default();
    let mut from = 0;
    while from < all.len() {
        let end = all[from..].iter().position(|l| l.part != all[from].part).map_or(all.len(), |n| from + n);
        let (labels, places) = (&all[from..end], &pins[from..end]);
        for (side, which) in share(places, [wide, high]) {
            let along = |p: [f32; 2]| if side.is_upright() { p[0] } else { p[1] };
            let list = &mut sides[side as usize];
            let first = which.iter().map(|&i| along(places[i])).fold(f32::MAX, f32::min);
            let middle = which.iter().map(|&i| along(places[i])).sum::<f32>() / which.len() as f32;
            let title = labels[0].title.clone();
            // Beside an upright row its name stands above it, along a lying one in front of it.
            list.push(Piece { label: None, title, pin: [middle; 2], wants: first - pitch });
            list.extend(which.iter().map(|&i| Piece { label: Some(&labels[i]), title: String::new(), pin: places[i], wants: along(places[i]) }));
        }
        from = end;
    }
    let mut out = Drawing::default();
    let gap = tall * 1.6;
    let mut reach = [0.0, high];
    for side in Side::ALL {
        let list = &mut sides[side as usize];
        // The plugs one after another, and the pins of each as they lie.
        let order = plugs_in_order(list);
        let wants: Vec<f32> = order.iter().map(|&i| list[i].wants).collect();
        let places = spread(&wants, pitch);
        let edge = match side {
            Side::Left => -gap,
            Side::Right => wide + gap,
            Side::Top => reach[0] - gap,
            Side::Bottom => reach[1] + gap,
        };
        for (&i, along) in order.iter().zip(places) {
            piece(&mut out, &list[i], side, edge, along, tall);
            if !side.is_upright() {
                // Those above and below begin where these end, if these go beyond the board.
                reach = [reach[0].min(along - tall / 2.0), reach[1].max(along + tall / 2.0)];
            }
        }
    }
    // Everything moves so far that nothing is cut off.
    let (mut least, mut most) = ([0.0f32; 2], [wide, high]);
    for l in &out.lines {
        for p in &l.points {
            for k in 0..2 {
                least[k] = least[k].min(p[k] - l.width / 2.0);
                most[k] = most[k].max(p[k] + l.width / 2.0);
            }
        }
    }
    let margin = tall * 0.7;
    let by = least.map(|v| (margin - v).ceil());
    out.lines.iter_mut().flat_map(|l| &mut l.points).for_each(|p| *p = [p[0] + by[0], p[1] + by[1]]);
    out.board = by;
    out.size = [0, 1].map(|k| (most[k] + by[k] + margin).ceil() as usize);
    out
}

/// To which side the pins of one plug have their labels. A module whose two rows lie far apart gets them on both sides.
fn share(pins: &[[f32; 2]], [wide, high]: [f32; 2]) -> Vec<(Side, Vec<usize>)> {
    let span = |k: usize| pins.iter().fold([f32::MAX, f32::MIN], |r, p| [r[0].min(p[k]), r[1].max(p[k])]);
    let (x, y) = (span(0), span(1));
    let is_lying = x[1] - x[0] > y[1] - y[0];
    let (k, across, room) = if is_lying { (1, y, high) } else { (0, x, wide) };
    let [near, far] = if is_lying { [Side::Top, Side::Bottom] } else { [Side::Left, Side::Right] };
    let middle = (across[0] + across[1]) / 2.0;
    let halves = [near, far].map(|s| {
        let is_far = s == far;
        (s, (0..pins.len()).filter(|&i| (pins[i][k] > middle) == is_far).collect::<Vec<_>>())
    });
    // Rows that lie a fifth of the board apart belong to one module. Between them is no room for lines.
    let along = if is_lying { x } else { y };
    let in_rows = |h: &Vec<usize>| h.len() > 1 && h.iter().all(|&i| (pins[i][k] - across[0]).abs().min((pins[i][k] - across[1]).abs()) < (across[1] - across[0]) * 0.1);
    let is_module = across[1] - across[0] > (along[1] - along[0]) * 0.25 && across[1] - across[0] > room * 0.2;
    if is_module && halves.iter().all(|(_, h)| in_rows(h)) {
        return halves.into();
    }
    vec![(if middle > room / 2.0 { far } else { near }, (0..pins.len()).collect())]
}

/// The pieces of a side as they come along it: whole plugs, by where they lie, each with its name first.
fn plugs_in_order(list: &[Piece]) -> Vec<usize> {
    let starts: Vec<usize> = (0..list.len()).filter(|&i| list[i].label.is_none()).collect();
    let mut plugs: Vec<Vec<usize>> = starts
        .iter()
        .enumerate()
        .map(|(n, &s)| {
            let mut own: Vec<usize> = (s + 1..starts.get(n + 1).copied().unwrap_or(list.len())).collect();
            own.sort_by(|&a, &b| list[a].wants.total_cmp(&list[b].wants).then(list[a].pin[0].total_cmp(&list[b].pin[0])));
            own.insert(0, s);
            own
        })
        .collect();
    plugs.sort_by(|a, b| list[a[0]].pin[0].total_cmp(&list[b[0]].pin[0]));
    plugs.concat()
}

fn piece(out: &mut Drawing, p: &Piece, side: Side, edge: f32, along: f32, tall: f32) {
    let mut from = 0.0;
    let Some(l) = p.label else {
        chip(out, &p.title, side, edge, along, &mut from, tall, None, DARK);
        out.words.push(p.title.clone());
        return;
    };
    let anchor = side.place(edge, along, 0.0);
    // Light around dark shows on every ground.
    for (width, color) in [(tall * 0.2, WHITE), (tall * 0.1, DARK)] {
        out.lines.push(Line { points: vec![p.pin, anchor], width, color });
    }
    out.lines.push(Line { points: vec![p.pin; 2], width: tall * 0.42, color: WHITE });
    out.lines.push(Line { points: vec![p.pin; 2], width: tall * 0.3, color: l.kind.color() });
    chip(out, &l.number, side, edge, along, &mut from, tall, Some(DARK), WHITE);
    chip(out, &l.name, side, edge, along, &mut from, tall, Some(l.kind.color()), WHITE);
    if let Some(also) = &l.also {
        chip(out, also, side, edge, along, &mut from, tall, Some(PALE), DARK);
    }
    out.words.push(l.in_words());
}

/// A word in a box, or without one. `from` is how far out it begins, and then where the next one does.
#[allow(clippy::too_many_arguments)]
fn chip(out: &mut Drawing, word: &str, side: Side, edge: f32, along: f32, from: &mut f32, tall: f32, ground: Option<[u8; 3]>, color: [u8; 3]) {
    const FINE: f32 = 1000.0;
    let size = ecad_geom::pt((tall * 0.5 * FINE) as i32, (tall * 0.54 * FINE) as i32);
    let long = ecad_text::advance(word, size) as f32 / FINE - tall * 0.1;
    let whole = (long + tall * 0.66).max(tall);
    let [a, b] = [*from + tall / 2.0, *from + whole - tall / 2.0].map(|o| side.place(edge, along, o));
    if let Some(ground) = ground {
        // A thin light edge, so that a dark box shows on a dark page.
        out.lines.push(Line { points: vec![a, b], width: tall, color: WHITE });
        out.lines.push(Line { points: vec![a, b], width: tall * 0.92, color: ground });
    } else {
        out.lines.push(Line { points: vec![a, b], width: tall, color: PALE });
    }
    let middle = side.place(edge, along, *from + whole / 2.0);
    let angle = if side.is_upright() { 90.0 } else { 0.0 };
    let style = Style {
        size,
        pen: (tall * 0.085 * FINE) as i32,
        angle: ecad_geom::Angle(angle),
        mirror: false,
        italic: false,
        h_align: Align::Center,
        v_align: Align::Center,
        line_spacing: 1.0,
    };
    ecad_text::layout(word, Pt::default(), &style, |points| {
        let points: Vec<[f32; 2]> = points.iter().map(|p| [middle[0] + p.x as f32 / FINE, middle[1] + p.y as f32 / FINE]).collect();
        out.lines.push(Line { points: if points.len() == 1 { vec![points[0]; 2] } else { points }, width: tall * 0.085, color });
    });
    *from += whole + tall * 0.12;
}
