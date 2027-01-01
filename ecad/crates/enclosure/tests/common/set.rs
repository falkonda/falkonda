//! A product of up to three boards: a main board on posts, one on top of it in its plug, and one beside it with a cable.

use super::*;
use ecad_board::Board;
use ecad_product::{By, Cable, End, Link, Product, Shield};

pub const LOW: f64 = FLOOR + POST;
/// Between the main board and the one in its plug: the bodies of a usual header and its socket.
pub const GAP: f64 = 11.04;
pub const HIGH: f64 = LOW + 1.6 + GAP + 1.6 + 9.0;
/// Where the board at the side begins.
pub const SIDE: f64 = 66.0;

pub fn part(lib: &str, name: &str, at: P2, turn: f64, side: &str, body: [f64; 4], high: f64, pads: &str) -> String {
    format!(
        "(footprint \"{lib}\" (layer \"{side}.Cu\") (at {} {} {turn}) (property \"Reference\" \"{name}\" (at 0 0) (layer \"{side}.Fab\")) \
         (property \"Height\" \"{high} mm\" (at 0 0) (layer \"{side}.Fab\")) \
         (fp_rect (start {} {}) (end {} {}) (stroke (width 0.1) (type solid)) (fill no) (layer \"{side}.Fab\")) {pads})",
        at[0], at[1], body[0], body[1], body[2], body[3]
    )
}

pub fn hole(at: P2) -> String {
    format!(
        "(footprint \"MountingHole:MountingHole_3.2mm_M3\" (layer \"F.Cu\") (at {} {}) (property \"Reference\" \"H{}\" (at 0 0) (layer \"F.Fab\")) \
         (pad \"\" np_thru_hole circle (at 0 0) (size 3.2 3.2) (drill 3.2) (layers \"*.Cu\" \"*.Mask\")))",
        at[0],
        at[1],
        (at[0] * 100.0 + at[1]) as i32
    )
}

/// A header or its socket with two rows of three pins, as KiCad draws them.
pub fn stack(name: &str, kind: &str, at: P2) -> String {
    let across = if kind == "PinHeader" { 2.54 } else { -2.54 };
    let pads: String = (0..6).map(|i| format!("(pad \"{}\" thru_hole circle (at {} {}) (size 1.7 1.7) (drill 1) (layers \"*.Cu\") (net {} \"N{0}\"))", i + 1, across * f64::from(i % 2), 2.54 * f64::from(i / 2), i + 1)).collect();
    let (left, right) = (across.min(0.0) - 1.27, across.max(0.0) + 1.27);
    part(&format!("Connector_{kind}_2.54mm:{kind}_2x03_P2.54mm_Vertical"), name, at, 0.0, "F", [left, -1.27, right, 6.35], if kind == "PinHeader" { 8.54 } else { 8.5 }, &pads)
}

/// A plug for a cable with four pins that opens upwards.
pub fn cabled(name: &str, at: P2) -> String {
    let pads: String = (0..4).map(|i| format!("(pad \"{}\" thru_hole circle (at {} 0) (size 1.2 1.2) (drill 0.7) (layers \"*.Cu\") (net {} \"N{0}\"))", i + 1, 2 * i, i + 1)).collect();
    part("Connector_JST:JST_PH_B4B-PH-K_1x04_P2.00mm_Vertical", name, at, 0.0, "F", [-1.95, -1.7, 7.95, 2.8], 6.0, &pads)
}

/// A socket at the edge of its board, which it opens over.
pub fn edge(lib: &str, name: &str, at: P2, turn: f64, [wide, deep, high]: P3) -> String {
    let pads = format!("(pad \"1\" smd rect (at -1 {0} {turn}) (size 1 1) (layers \"F.Cu\") (net 1 \"N1\")) (pad \"2\" smd rect (at 1 {0} {turn}) (size 1 1) (layers \"F.Cu\") (net 2 \"N2\"))", 0.6 - deep);
    part(lib, name, at, turn, "F", [-wide / 2.0, -deep, wide / 2.0, 0.0], high, &pads)
}

pub fn two(lib: &str, name: &str, at: P2, side: &str, [wide, deep, high]: P3) -> String {
    let pads = format!("(pad \"1\" smd rect (at -1 0) (size 1 1) (layers \"{side}.Cu\") (net 1 \"N1\")) (pad \"2\" smd rect (at 1 0) (size 1 1) (layers \"{side}.Cu\") (net 2 \"N2\"))");
    part(lib, name, at, 0.0, side, [-wide / 2.0, -deep / 2.0, wide / 2.0, deep / 2.0], high, &pads)
}

pub fn text_of([w, h]: P2, parts: &[String]) -> String {
    let nets: String = (1..=6).map(|i| format!("(net {i} \"N{i}\")")).collect();
    format!(
        "(kicad_pcb (version 20240108) (general (thickness 1.6)) (layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal) (25 \"Edge.Cuts\" user)) (net 0 \"\") {nets} {} \
         (gr_rect (start 0 0) (end {w} {h}) (stroke (width 0.1) (type solid)) (fill no) (layer \"Edge.Cuts\")))",
        parts.concat()
    )
}

pub fn board_of(size: P2, parts: &[String]) -> Board {
    Board::parse(text_of(size, parts)).unwrap()
}

/// `y` runs down on boards and up in the case, so 40 - y is where something is in the case.
pub fn main_parts() -> Vec<String> {
    let holes = [[3.5, 3.5], [56.5, 3.5], [56.5, 36.5], [6.5, 36.5]].map(hole);
    let mut all = holes.to_vec();
    all.extend([
        edge("Own:USB_C_Receptacle_Horizontal", "J1", [0.0, 20.0], -90.0, [8.94, 7.3, 3.2]),
        stack("J2", "PinHeader", [30.0, 12.0]),
        cabled("J3", [44.0, 30.0]),
        two("LED_SMD:LED_Own", "D1", [14.0, 32.0], "F", [2.0, 1.25, 0.8]),
    ]);
    all
}

pub fn main_board() -> Board {
    board_of([60.0, 40.0], &main_parts())
}

pub fn top_parts() -> Vec<String> {
    vec![stack("J1", "PinSocket", [12.0, 7.0]), two("LED_SMD:LED_Own", "D1", [4.0, 4.0], "B", [2.0, 1.25, 0.8])]
}

pub fn top_board() -> Board {
    board_of([24.0, 20.0], &top_parts())
}

pub fn side_parts() -> Vec<String> {
    let holes = [[3.5, 3.5], [21.5, 3.5], [21.5, 36.5]].map(hole);
    let mut all = holes.to_vec();
    all.extend([cabled("J1", [9.0, 30.0]), edge("Own:USB_A_Horizontal", "J2", [25.0, 20.0], 90.0, [13.1, 14.0, 5.7])]);
    all
}

pub fn side_board() -> Board {
    board_of([25.0, 40.0], &side_parts())
}

/// Whether there is room for the board at the side, whether something shuts the way to it, and how much larger the
/// openings are than what goes through.
#[derive(Clone, Copy)]
pub struct Box_ {
    pub is_wide: bool,
    pub wall: bool,
    pub room: f64,
}

/// A closed box with posts for the boards and openings for their plugs.
pub fn case(b: Box_) -> Vec<(&'static str, ecad_solid::Solid)> {
    let wide = if b.is_wide { SIDE + 25.0 } else { 60.0 };
    let (low, x, y) = (-AIR - WALL, wide + AIR + WALL, 40.0 + AIR + WALL);
    let grey = [0.3; 3];
    let flat = |p: P2, z: f64| [p[0], p[1], z];
    let top = LOW + 1.6;
    let opening = |at: P2, size: P2, round: f64| Hole { at, size: size.map(|v| v + 2.0 * b.room), round: round + b.room };
    let usb = opening([20.0, top + 1.6], [12.35, 6.5], 2.6);
    let other = opening([20.0, top + 2.85], [16.0, 8.0], 1.5);
    let right: Vec<Hole> = if b.is_wide { vec![other] } else { vec![] };
    let mut out = vec![
        ("floor", plate(&slab([low, low], [x, y]), &[], 0.0, FLOOR, flat, grey)),
        ("lid", plate(&slab([low, low], [x, y]), &[], HIGH, HIGH + WALL, flat, grey)),
        ("left wall", plate(&slab([low, FLOOR], [y, HIGH]), &[usb], low, -AIR, |p, x| [x, p[0], p[1]], grey)),
        ("right wall", plate(&slab([low, FLOOR], [y, HIGH]), &right, wide + AIR, x, |p, x| [x, p[0], p[1]], grey)),
        ("front wall", plate(&slab([-AIR, FLOOR], [wide + AIR, HIGH]), &[], low, -AIR, |p, y| [p[0], y, p[1]], grey)),
        ("back wall", plate(&slab([-AIR, FLOOR], [wide + AIR, HIGH]), &[], y - WALL, y, |p, y| [p[0], y, p[1]], grey)),
    ];
    let mut posts: Vec<P2> = [[3.5, 36.5], [56.5, 36.5], [56.5, 3.5], [6.5, 3.5]].to_vec();
    if b.is_wide {
        posts.extend([[3.5, 36.5], [21.5, 36.5], [21.5, 3.5]].map(|p| [p[0] + SIDE, p[1]]));
    }
    out.extend(posts.into_iter().map(|p| ("post", plate(&circle(p, 6.0), &[circle(p, 2.6)], FLOOR - 0.01, LOW, flat, grey))));
    if b.wall {
        out.push(("wall between", block([62.0, -AIR, FLOOR], [64.0, 40.0 + AIR, HIGH])));
    }
    out
}

pub fn link(a: &str, b: &str, by: By) -> Link {
    Link::new(End::parse(a).unwrap(), End::parse(b).unwrap(), by)
}

pub fn cable(length_mm: f64) -> By {
    By::Cable(Cable { length_mm, wire_mm2: Some(0.14), shield: Shield::None })
}

pub fn links(length_mm: f64) -> Vec<Link> {
    vec![link("main.J2", "top.J1", By::Plugged), link("main.J3", "side.J1", cable(length_mm))]
}

/// A resistor over the supply of its board.
pub fn resistor(name: &str, value: &str, at: P2) -> String {
    let pad = |n: usize, x: f64| format!("(pad \"{n}\" smd rect (at {x} 0) (size 1.2 2.5) (layers \"F.Cu\") (net {n} \"N{n}\") (pintype \"passive\"))");
    part("Resistor_SMD:R_2512_6332Metric", name, at, 0.0, "F", [-3.2, -1.6, 3.2, 1.6], 0.6, &format!("{}{} (property \"Value\" \"{value}\" (at 0 0) (layer \"F.Fab\"))", pad(1, -3.0), pad(2, 3.0)))
}

/// With the first two nets as the supply and the ground.
pub fn fed(text: &str) -> String {
    text.replace("\"N1\"", "\"+5V\"").replace("\"N2\"", "\"GND\"")
}

/// Writes all three into a folder, as `set.ecad_product` with `case.step`. The board on top gets warm.
pub fn write_set(folder: &std::path::Path, length_mm: f64, b: Box_) -> std::io::Result<()> {
    std::fs::create_dir_all(folder)?;
    let top = [top_parts(), vec![resistor("R1", "47", [12.0, 16.5])]].concat();
    for (name, text) in [("main", text_of([60.0, 40.0], &main_parts())), ("top", text_of([24.0, 20.0], &top)), ("side", text_of([25.0, 40.0], &side_parts()))] {
        std::fs::write(folder.join(format!("{name}.kicad_pcb")), fed(&text))?;
        std::fs::write(folder.join(format!("{name}.kicad_pro")), "{}")?;
    }
    let file = folder.join("set.ecad_product");
    let mut product = Product::new("set");
    for name in ["main", "top", "side"] {
        product.add(&file, &folder.join(format!("{name}.kicad_pro")), None);
    }
    product.links = links(length_mm);
    product.save(&file)?;
    let case: Vec<(String, Solid)> = turned(case(b), [12.0, 3.0, 0.0]).into_iter().map(|(n, s)| (n.to_owned(), s)).collect();
    std::fs::write(folder.join("case.step"), step(&case))
}

pub const RIGHT: Box_ = Box_ { is_wide: true, wall: false, room: 0.4 };
