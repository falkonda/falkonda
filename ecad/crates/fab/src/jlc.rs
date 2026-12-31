//! The two lists that JLCPCB wants to put parts on: what to put on, and where. In its columns, with the angles as it
//! counts them.
//!
//! Its columns were read on 2026-12-31 at jlcpcb.com/help: "How to generate BOM and centroid files from KiCad 8", "Pick
//! & place file for PCB assembly" and "Advice for BOM and CPL files preparation".

use crate::place::{is_placed, name_of};
use crate::{File, Job, lines_of};
use ecad_board::{Footprint, Layer, Pad, PadKind};
use ecad_geom::{Angle, Pt, Vec2};
use std::fmt::Write;

/// JLCPCB takes no more names than this in one line.
const MOST: usize = 200;

/// Both lists, and what a person has to know about them.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Jlc {
    pub parts: File,
    pub places: File,
    /// Parts without a number of LCSC. JLCPCB asks for each of them.
    pub nameless: Vec<String>,
    /// Parts of which nobody knows how JLCPCB counts their angle, and with which it matters.
    pub unsure: Vec<String>,
}

/// How much further a part is turned at JLCPCB than here, in degrees against the clock.
#[derive(Clone, Copy, PartialEq, Debug)]
enum More {
    /// It is known, or a field of the part says it.
    Known(f64),
    /// It looks the same both ways, or nothing is known. The second only matters with parts that have a front.
    Same,
    Unknown,
}

/// A field without what people write differently: `JLCPCB Rotation Offset` is `jlcpcbrotationoffset`.
fn plain(field: &str) -> String {
    field.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase()
}

/// The number of a part at LCSC, `C` and digits, from a field with whatever name.
pub fn lcsc_number(f: &Footprint) -> Option<&str> {
    let is_number = |v: &str| v.strip_prefix(['C', 'c']).is_some_and(|n| n.len() < 12 && !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
    let fields = || f.texts.iter().filter_map(|t| t.field.as_deref());
    let named = fields().filter(|n| ["lcsc", "jlc"].iter().any(|w| plain(n).contains(w)));
    // Other shops have numbers like that too, but nobody else calls a capacitor `C1525` in a field for orders.
    let other = fields().filter(|n| ["supplierpart", "supplierpartnumber", "orderingnumber"].contains(&&*plain(n)));
    named.chain(other).filter_map(|n| f.field(n)).map(str::trim).find(|v| is_number(v))
}

/// What a field of the part says, as other tools for JLCPCB read it.
fn asked(f: &Footprint) -> Option<f64> {
    let mut fields = f.texts.iter().filter_map(|t| t.field.as_deref());
    let name = fields.find(|n| ["rotationoffset", "rotoffset"].iter().any(|w| plain(n).ends_with(w)))?;
    f.field(name)?.trim().trim_end_matches('°').parse().ok().filter(|a: &f64| a.is_finite())
}

/// Pads that hold a part and lead current, with their names.
fn pads(f: &Footprint) -> impl Iterator<Item = &Pad> {
    f.pads.iter().filter(|p| !p.number.is_empty() && !matches!(p.kind, PadKind::Mechanical))
}

/// The part's name in the library, without its folder.
fn package(f: &Footprint) -> &str {
    f.lib_id.split_once(':').map_or(&*f.lib_id, |(_, name)| name)
}

/// How a chip lies in its footprint, against how KiCad's library draws it: the first pin at the top left, and the
/// numbers down from there. None if its pins do not go around it like that.
fn lies(f: &Footprint) -> Option<f64> {
    // A footprint on the back stands in the file upside down.
    let up = if f.side == Layer::B_CU { -1.0 } else { 1.0 };
    let place = |p: &Pad| {
        let at = f.transform.invert(p.position).vec();
        Vec2 { x: at.x, y: at.y * up }
    };
    let of = |n: &str| pads(f).find(|p| p.number == n).map(place);
    let (one, two) = (of("1")?, of("2")?);
    let all: Vec<Vec2> = pads(f).map(place).collect();
    let n = all.len() as f64;
    let middle = all.iter().fold((0.0, 0.0), |m, p| (m.0 + p.x / n, m.1 + p.y / n));
    let way = (two.x - one.x, two.y - one.y);
    let to_middle = (middle.0 - one.x, middle.1 - one.y);
    // Down the left side the middle is on the right of the page. On a page y grows downwards.
    let cross = way.0 * to_middle.1 - way.1 * to_middle.0;
    if cross >= -1.0 {
        return None;
    }
    let along = |a: f64, b: f64| a.abs() > 10.0 * b.abs();
    match way {
        (x, y) if along(y, x) => Some(if y > 0.0 { 0.0 } else { 180.0 }),
        (x, y) if along(x, y) => Some(if x > 0.0 { 90.0 } else { 270.0 }),
        _ => None,
    }
}

/// How JLCPCB turns a kind of package against KiCad's library. These angles are what people found who had boards made
/// there; the documentation of KiBot collects them (kibot.readthedocs.io, "Notes about the position file", read on
/// 2026-12-31).
fn kind(name: &str) -> Option<f64> {
    let name = name.to_uppercase().replace('_', "-");
    let is = |stems: &[&str]| stems.iter().any(|s| name.starts_with(s) || name.contains(&format!("-{s}")));
    let begins = |stems: &[&str]| stems.iter().any(|s| name.starts_with(s));
    if is(&["SOT-23", "TSOT-23", "SOT-223", "SOT-89", "SOT-143", "SOT-353", "SOT-363"]) {
        return Some(180.0);
    }
    if begins(&["SOP-4-", "SOP-18-"]) {
        return None;
    }
    let rows = [
        "SOIC", "SO-", "SOP-", "SSOP", "TSSOP", "VSSOP", "HTSSOP", "HSOP", "HSOIC", "MSOP", "QFN", "VQFN", "WQFN", "UQFN", "HVQFN", "DFN", "TDFN",
        "WDFN", "UDFN", "QFP", "LQFP", "TQFP", "HTQFP",
        "ESP32-W",
    ];
    is(&rows).then_some(270.0)
}

fn more(f: &Footprint) -> More {
    if let Some(angle) = asked(f) {
        return More::Known(angle);
    }
    let name = package(f);
    // Footprints of EasyEDA lie as JLCPCB counts them, and their names tell their length and width.
    if name.split_once("_L").is_some_and(|(_, size)| size.starts_with(|c: char| c.is_ascii_digit()) && size.contains("-W")) {
        return More::Known(0.0);
    }
    if name.starts_with("Bosch_LGA-") {
        return More::Known(90.0);
    }
    // The plus of capacitors is on the other side there.
    if ["CP_Elec", "CP_EIA", "CP_Tantalum"].iter().any(|s| name.starts_with(s)) {
        return More::Known(180.0);
    }
    if let (Some(angle), Some(lies)) = (kind(name), lies(f)) {
        return More::Known((angle + lies) % 360.0);
    }
    let first = f.reference().trim_start_matches(|c: char| !c.is_ascii_alphabetic());
    let stem: String = first.chars().take_while(char::is_ascii_alphabetic).collect();
    let count = pads(f).count();
    // Turned half round they are the same. A quarter is the same everywhere for parts with two ends.
    let is_plain = ["R", "C", "L", "FB", "F", "Y", "X"].contains(&&*stem) && count == 2;
    // The library draws the cathode at the left, and so does JLCPCB.
    let is_diode = name.starts_with("D_") && count == 2 || name.starts_with("LED_") && count == 2;
    if is_plain || is_diode { More::Same } else { More::Unknown }
}

/// The middle of what is soldered. There JLCPCB has the middle of a part, while a footprint may be drawn from its first pin.
fn middle(f: &Footprint) -> Pt {
    let mut bounds: Option<[f64; 4]> = None;
    for p in pads(f) {
        let copper = p.stack.on(f.side);
        // The angle of a pad is that on the board, so its part's is taken off.
        let turned = (p.angle.0 - f.transform.rotate.0).to_radians();
        let (sin, cos) = (turned.sin().abs(), turned.cos().abs());
        let (w, h) = (f64::from(copper.size.x) / 2.0, f64::from(copper.size.y) / 2.0);
        let (w, h) = (w * cos + h * sin, w * sin + h * cos);
        let at = f.transform.invert(p.position).vec();
        let b = bounds.get_or_insert([at.x, at.y, at.x, at.y]);
        *b = [b[0].min(at.x - w), b[1].min(at.y - h), b[2].max(at.x + w), b[3].max(at.y + h)];
    }
    let Some([a, b, c, d]) = bounds else { return f.transform.translate };
    f.transform.apply(Pt { x: ecad_geom::round((a + c) / 2.0), y: ecad_geom::round((b + d) / 2.0) })
}

/// The angle that JLCPCB wants. Of a part on the back it is the one seen from the back.
fn turned(f: &Footprint, more: More) -> f64 {
    let more = if let More::Known(a) = more { a } else { 0.0 };
    let own = f.transform.rotate.0;
    let angle = if f.side == Layer::B_CU { 180.0 - own + more } else { own + more };
    let angle = Angle(angle).0.rem_euclid(360.0);
    if angle > 359.9999 { 0.0 } else { angle }
}

/// The lists for JLCPCB, of all parts that somebody buys and a machine or a hand puts on. None if there are none.
pub fn jlcpcb(job: &Job, origin: Pt) -> Option<Jlc> {
    let board = job.board;
    // Both have to name the same parts.
    let wanted = |f: &Footprint| is_placed(f) && !f.pads.is_empty() && !["exclude_from_bom", "virtual", "dnp"].iter().any(|a| f.has_attribute(a));
    let (_, lines) = lines_of(board, wanted);
    if lines.is_empty() {
        return None;
    }
    let quoted = |s: &str| format!("\"{}\"", s.replace('"', "\"\""));
    let mut parts = "Comment,Designator,Footprint,JLCPCB Part #\n".to_owned();
    let mut places = "Designator,Mid X,Mid Y,Layer,Rotation\n".to_owned();
    let (mut nameless, mut unsure) = (Vec::new(), Vec::new());
    let mut rows: Vec<(String, &str, String, Vec<usize>)> = Vec::new();
    for l in &lines {
        let number = lcsc_number(&board.footprints[l.of[0]]).unwrap_or("").to_uppercase();
        // Fields that say nothing here do not make two lines of one.
        match rows.iter_mut().find(|r| (&r.0, r.1, &r.2) == (&l.value, l.package, &number)) {
            Some(r) => r.3.extend(&l.of),
            None => rows.push((l.value.clone(), l.package, number, l.of.clone())),
        }
    }
    for (value, package, number, of) in &mut rows {
        let mut named: Vec<(String, usize)> = of.iter().map(|&i| (name_of(board, &board.footprints[i]), i)).collect();
        named.sort_by(|a, b| crate::by_number(&a.0, &b.0));
        for some in named.chunks(MOST) {
            let names = some.iter().map(|n| n.0.as_str()).collect::<Vec<_>>().join(",");
            _ = writeln!(parts, "{},{},{},{}", quoted(value), quoted(&names), quoted(package), quoted(number));
        }
        for (name, i) in named {
            let f = &board.footprints[i];
            let more = more(f);
            let at = middle(f) - origin;
            let side = if f.side == Layer::B_CU { "Bottom" } else { "Top" };
            let (x, y) = (f64::from(at.x) / 1e6, -f64::from(at.y) / 1e6);
            // No minus before a zero.
            _ = writeln!(places, "{},{:.4},{:.4},{side},{:.2}", quoted(&name), x + 0.0, y + 0.0, turned(f, more) + 0.0);
            if more == More::Unknown {
                unsure.push(name.clone());
            }
            if number.is_empty() {
                nameless.push(name);
            }
        }
    }
    nameless.sort_by(|a, b| crate::by_number(a, b));
    unsure.sort_by(|a, b| crate::by_number(a, b));
    let file = |what: &str, text| File { name: format!("{}-jlcpcb-{what}.csv", job.name), text };
    Some(Jlc { parts: file("bom", parts), places: file("cpl", places), nameless, unsure })
}
