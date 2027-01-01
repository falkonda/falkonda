//! Finds the model of ours whose pads are those of a footprint with a name of its own.
//!
//! Most boards of other people call their footprints as they like. What a part is shows in its pads all the same: where
//! they are, how large they are, and the letters before the part's number.

use crate::made::Plan;
use crate::parts::Source;
use ecad_board::Footprint;
use ecad_solid::Solid;
use std::sync::OnceLock;

type P2 = [f32; 2];

/// The pads of a footprint, in millimetres and seen from above it.
#[derive(Clone, PartialEq, Debug, Default)]
pub(crate) struct Lands {
    /// Around the body, if it is drawn.
    pub body: Option<[P2; 2]>,
    pub first: Option<P2>,
    pub pads: Vec<Pad>,
}

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub(crate) struct Pad {
    pub at: P2,
    pub half: P2,
    pub is_through: bool,
}

/// Of each model of ours, in the order of [`ecad_models::own`]. `xtask own-pads` writes it.
static PADS: &[u8] = include_bytes!("../data/pads.pack");
/// The numbers in it count hundredths of a millimetre.
const STEP: f32 = 0.01;

/// What `data/pads.pack` has of one footprint.
#[doc(hidden)]
pub fn written(footprint: Option<&Footprint>) -> Vec<u8> {
    let lands = footprint.and_then(|f| Plan::new(f, 1.6)).map(|p| p.lands()).unwrap_or_default();
    let mut out = Vec::new();
    let mut put = |n: f32| out.extend(((n / STEP).round() as i16).to_le_bytes());
    put(lands.pads.len() as f32 * STEP);
    put(if lands.body.is_some() { STEP } else { 0.0 });
    put(if lands.first.is_some() { STEP } else { 0.0 });
    lands.body.into_iter().flatten().flatten().for_each(&mut put);
    lands.first.into_iter().flatten().for_each(&mut put);
    // Only what changes from one pad to the next, as that is mostly the same.
    let mut before = [0.0; 5];
    for p in &lands.pads {
        let now = [p.at[0], p.at[1], p.half[0], p.half[1], if p.is_through { STEP } else { 0.0 }].map(|n| (n / STEP).round() * STEP);
        (0..5).for_each(|i| put(now[i] - before[i]));
        before = now;
    }
    out
}

fn all() -> &'static [Lands] {
    static ALL: OnceLock<Vec<Lands>> = OnceLock::new();
    ALL.get_or_init(|| read(&ecad_models::unpack(PADS).unwrap_or_default()).unwrap_or_default())
}

fn read(bytes: &[u8]) -> Option<Vec<Lands>> {
    let mut numbers = bytes.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]]));
    let mut out = Vec::new();
    while let Some(count) = numbers.next() {
        let (has_body, has_first) = (numbers.next()? != 0, numbers.next()? != 0);
        let mut next = || Some(f32::from(numbers.next()?) * STEP);
        let body = if has_body { Some([[next()?, next()?], [next()?, next()?]]) } else { None };
        let first = if has_first { Some([next()?, next()?]) } else { None };
        let mut now = [0.0; 5];
        let mut pads = Vec::new();
        for _ in 0..count {
            for n in &mut now {
                *n += next()?;
            }
            pads.push(Pad { at: [now[0], now[1]], half: [now[2], now[3]], is_through: now[4] > STEP / 2.0 });
        }
        out.push(Lands { body, first, pads });
    }
    Some(out)
}

impl Lands {
    /// Around the middles of the pads.
    fn around(&self) -> [P2; 2] {
        self.pads.iter().fold([[f32::MAX; 2], [f32::MIN; 2]], |[low, high], p| {
            [[low[0].min(p.at[0]), low[1].min(p.at[1])], [high[0].max(p.at[0]), high[1].max(p.at[1])]]
        })
    }

    fn middle(&self) -> P2 {
        let [low, high] = self.around();
        [(low[0] + high[0]) / 2.0, (low[1] + high[1]) / 2.0]
    }

    fn through(&self) -> usize {
        self.pads.iter().filter(|p| p.is_through).count()
    }
}

/// By quarters, to the left.
fn turned(p: P2, turns: u8) -> P2 {
    (0..turns % 4).fold(p, |[x, y], _| [-y, x])
}

/// How much of two pads is the same, of all that either covers.
fn common(a: &Pad, b: &Pad) -> f32 {
    let side = |i: usize| ((a.at[i] + a.half[i]).min(b.at[i] + b.half[i]) - (a.at[i] - a.half[i]).max(b.at[i] - b.half[i])).max(0.0);
    let area = |p: &Pad| 4.0 * p.half[0] * p.half[1];
    let both = side(0) * side(1);
    both / (area(a) + area(b) - both).max(1e-6)
}

/// How well a model with the pads `other` stands on `own`, turned by quarters: 1 is exact. Also where its origin comes to lie.
/// The bodies have to agree if `by_body`. Else they count little, as many people draw a line around the pads instead.
fn fits(own: &Lands, other: &Lands, turns: u8, by_body: bool) -> Option<(f32, P2)> {
    let ([a, b], [c, d]) = (own.around(), other.around());
    let size = turned([d[0] - c[0], d[1] - c[1]], turns).map(f32::abs);
    if (0..2).any(|i| (b[i] - a[i] - size[i]).abs() > 0.3 + 0.1 * size[i]) {
        return None;
    }
    let (middle, center) = (own.middle(), turned(other.middle(), turns));
    let shift = [middle[0] - center[0], middle[1] - center[1]];
    let put = |p: P2| {
        let p = turned(p, turns);
        [p[0] + shift[0], p[1] + shift[1]]
    };
    let theirs: Vec<Pad> = other.pads.iter().map(|p| Pad { at: put(p.at), half: turned(p.half, turns).map(f32::abs), ..*p }).collect();
    let mut is_taken = vec![false; theirs.len()];
    let mut sum = 0.0;
    for p in &own.pads {
        let open = theirs.iter().enumerate().filter(|(i, t)| !is_taken[*i] && t.is_through == p.is_through);
        let (i, best) = open.map(|(i, t)| (i, common(p, t))).max_by(|a, b| a.1.total_cmp(&b.1))?;
        let far = (0..2).map(|k| (p.at[k] - theirs[i].at[k]).abs()).fold(0.0, f32::max);
        // A pin stands in its hole. Pads may be longer or shorter.
        if best < 0.12 || p.is_through && far > 0.25 {
            return None;
        }
        is_taken[i] = true;
        sum += if p.is_through { 1.0 - far } else { best };
    }
    let mut score = sum / own.pads.len() as f32;
    if let (Some(a), Some(b)) = (own.first, other.first.map(put))
        && (a[0] - b[0]).abs().max((a[1] - b[1]).abs()) > 0.3
    {
        score -= 0.25;
    }
    if let (Some([a, b]), Some([c, d])) = (own.body, other.body) {
        let size = turned([d[0] - c[0], d[1] - c[1]], turns).map(f32::abs);
        let off = |i: usize| ((b[i] - a[i]).max(0.05) / size[i].max(0.05)).ln().abs();
        if by_body && off(0).max(off(1)) > 0.3 {
            return None;
        }
        score -= if by_body { 0.5 * (off(0) + off(1)) } else { (0.1 * (off(0) + off(1))).min(0.1) };
    }
    Some((score, shift))
}

/// What the letters before a part's number leave open: the beginning of the library's name, and how sure that is.
fn libraries(reference: &str) -> &'static [(&'static str, f32)] {
    let letters = reference.trim_end_matches(|c: char| !c.is_ascii_alphabetic());
    let letters = letters.split(|c: char| !c.is_ascii_alphabetic()).next().unwrap_or("").to_uppercase();
    match letters.as_str() {
        "R" | "RN" | "RA" | "RP" | "RS" => &[("Resistor_", 0.0)],
        "C" | "CP" => &[("Capacitor_SMD", 0.0), ("Capacitor_THT", 0.0), ("Capacitor_Tantalum", -0.05)],
        "L" | "FB" | "FL" => &[("Inductor_", 0.0)],
        "D" | "LED" | "DS" | "CR" | "Z" | "TVS" => &[("Diode_", 0.0), ("LED_", 0.0), ("Package_", -0.05)],
        "Y" | "X" | "XTAL" | "OSC" => &[("Crystal", 0.0), ("Oscillator", 0.0)],
        "F" => &[("Fuse", 0.0)],
        "K" | "RL" => &[("Relay_", 0.0)],
        "SW" | "S" | "BTN" => &[("Button_Switch", 0.0)],
        "BT" | "BAT" => &[("Battery", 0.0)],
        "J" | "P" | "CN" | "CON" | "JP" | "USB" => &[("Connector_", 0.0), ("TerminalBlock", 0.0)],
        "U" | "IC" | "MCU" | "PMIC" | "SOC" | "DRAM" | "EMMC" | "Q" | "T" | "VT" | "VR" | "M" => &[("Package_", 0.0)],
        _ => &[],
    }
}

/// A chip or a transistor, by the letters before its number.
pub(crate) fn is_chip(reference: &str) -> bool {
    libraries(reference).first().is_some_and(|l| l.0 == "Package_")
}

/// Sizes of small parts as people write them, the leading zero often left out.
const SIZES: [&str; 12] = ["01005", "0201", "0402", "0603", "0805", "1206", "1210", "1806", "1812", "2010", "2512", "2920"];

/// Words that rule each other out: a part that is called one of a group is none of another.
const APART: [&[&str]; 3] = [&["QFN", "DFN", "SON", "MLF", "LFCSP"], &["QFP"], &["BGA", "CSP"]];
const MAKERS: [&str; 9] = ["JST", "MOLEX", "HIROSE", "PHOENIX", "SAMTEC", "AMPHENOL", "TE_", "WUERTH", "WAGO"];

/// What the names say for this model. `None` if it is another part for sure.
fn hint(text: &str, model: &str) -> Option<f32> {
    let (text, model) = (text.to_uppercase(), model.to_uppercase());
    let words = |t: &str| t.split(|c: char| !c.is_ascii_alphanumeric()).map(str::to_owned).collect::<Vec<_>>();
    let (own, theirs) = (words(&text), words(&model));
    // `C0402`, `0402` and `402`.
    let is_size = |w: &str, size: &str| {
        let digits = w.trim_start_matches(|c: char| c.is_ascii_alphabetic());
        digits == size || w == size.trim_start_matches('0') && size != "01005"
    };
    let size = |all: &[String]| SIZES.iter().find(|s| all.iter().any(|w| is_size(w, s)));
    let mut sum = match (size(&own), size(&theirs)) {
        (Some(a), Some(b)) => if a == b { 0.3 } else { -0.3 },
        _ => 0.0,
    };
    let plain = |t: &str| t.replace(|c: char| !c.is_ascii_alphanumeric(), "");
    let whole = plain(&text);
    // Such as `SOT-23-5` in `SOT23_5`, or only `SOT`.
    let kinds = || model.split('_').take(3);
    let is_code = |k: &str| k.len() > 4 && k.contains(|c: char| c.is_ascii_digit()) && k.starts_with(|c: char| c.is_ascii_alphabetic());
    let letters = |k: &str| k.split(|c: char| !c.is_ascii_alphabetic()).next().unwrap_or("").to_owned();
    if kinds().any(|k| is_code(k) && whole.contains(&plain(k))) {
        sum += 0.3;
    } else if kinds().map(letters).any(|k| k.len() > 2 && own.iter().any(|w| w.starts_with(&k))) {
        sum += 0.15;
    }
    let group = |t: &str| APART.iter().position(|g| g.iter().any(|w| t.contains(w)));
    if let (Some(a), Some(b)) = (group(&text), group(&model))
        && a != b
    {
        return None;
    }
    let maker = |t: &str| MAKERS.iter().position(|m| t.contains(m));
    if let (Some(a), Some(b)) = (maker(&text), maker(&model))
        && a != b
    {
        return None;
    }
    let is_led = |t: &str| t.contains("LED");
    if is_led(&text) != is_led(&model) {
        sum -= 0.1;
    }
    if text.contains("CRYSTAL") && model.contains("OSCILLATOR") {
        sum -= 0.3;
    }
    Some(sum)
}

/// A model of ours for a footprint that has none. What the board says of the part counts more, so there is none for a part of another height.
pub(crate) fn find(f: &Footprint, plan: &Plan) -> Option<Source> {
    let own = plan.lands();
    let kinds = libraries(f.reference());
    let is_connector = kinds.first().is_some_and(|k| k.0 == "Connector_");
    let through = own.through();
    // Two holes say nothing without the size of the part.
    if kinds.is_empty() || own.pads.len() < 2 || through > 0 && own.pads.len() < 4 && own.body.is_none() {
        return None;
    }
    // Many plugs have the same pads, so their bodies have to agree as well.
    if is_connector && (own.body.is_none() || own.pads.len() < 3) {
        return None;
    }
    // That each of many pads meets another says much already.
    let least = match own.pads.len() {
        _ if is_connector => 0.7,
        3..6 => 0.45,
        _ => 0.35,
    };
    let text = format!("{} {}", f.lib_id.rsplit(':').next().unwrap_or("").split("_v").next().unwrap_or(""), f.field("Value").unwrap_or(""));
    let same = ecad_models::own().names().zip(all()).enumerate();
    let same = same.filter(|(_, (_, l))| l.pads.len() == own.pads.len() && l.through() == through);
    let mut best: Option<(f32, Source, usize)> = None;
    for (i, (name, lands)) in same {
        let Some((_, sure)) = kinds.iter().find(|(k, _)| name.starts_with(k)) else { continue };
        let name = name.rsplit('/').next().unwrap_or(name);
        let Some(hint) = hint(&text, name).map(|h| h + sure) else { continue };
        for turns in 0..4 {
            let Some((fit, shift)) = fits(&own, lands, turns, is_connector || through > 0) else { continue };
            let score = fit + hint;
            // The first of equal ones, and one that isn't turned if it makes no difference.
            if fit.min(score) >= least - 0.1 && score >= least && best.as_ref().is_none_or(|b| score > b.0 + 0.01) {
                best = Some((score, Source::Fits(i, turns, shift.map(|s| (s * 1000.0).round() as i32)), i));
            }
        }
    }
    let (_, source, i) = best?;
    if let Some(height) = plan.height() {
        let own = ecad_models::own().read(i).ok()?.bounds()?[1][2];
        if (own / height).ln().abs() > 0.25 {
            return None;
        }
    }
    Some(source)
}

/// Turned by quarters and shifted, in thousandths of a millimetre.
pub(crate) fn place(mut solid: Solid, turns: u8, shift: [i32; 2]) -> Solid {
    let shift = shift.map(|s| s as f32 / 1000.0);
    for piece in &mut solid.pieces {
        for p in &mut piece.points {
            let [x, y] = turned([p[0], p[1]], turns);
            (p[0], p[1]) = (x + shift[0], y + shift[1]);
        }
        for n in &mut piece.normals {
            [n[0], n[1]] = turned([n[0], n[1]], turns);
        }
    }
    solid
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Finder, Space};
    use ecad_board::Board;

    /// Which model a footprint of somebody else gets, and by how many quarters it is turned.
    fn model(name: &str, reference: &str, pads: &str) -> Option<(String, u8)> {
        let board = Board::parse(format!(
            "(kicad_pcb (version 20240108) (general (thickness 1.6)) (layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal)) (footprint \"mine:{name}\" \
             (layer \"F.Cu\") (at 10 10) (property \"Reference\" \"{reference}\" (at 0 0) (layer \"F.SilkS\")) {pads}))"
        ))
        .unwrap();
        let space = Space::new(&board, &mut Finder::default());
        space.parts.iter().find_map(|p| match p.source {
            Some(Source::Fits(i, turns, _)) => Some((ecad_models::own().names().nth(i)?.rsplit('/').next()?.to_owned(), turns)),
            _ => None,
        })
    }

    fn pad(number: &str, [x, y]: P2, [w, h]: P2) -> String {
        format!("(pad \"{number}\" smd rect (at {x} {y}) (size {w} {h}) (layers \"F.Cu\" \"F.Mask\" \"F.Paste\"))")
    }

    fn two(first: &str, second: &str) -> String {
        pad(first, [-0.5, 0.0], [0.6, 0.6]) + &pad(second, [0.5, 0.0], [0.6, 0.6])
    }

    #[test]
    fn the_letters_and_the_pads_tell_the_part() {
        let found = |name: &str, reference: &str| model(name, reference, &two("1", "2")).map(|m| m.0);
        assert_eq!(found("402", "R7").as_deref(), Some("R_0402_1005Metric"));
        assert_eq!(found("CHIP", "C7").as_deref(), Some("C_0402_1005Metric"));
        assert_eq!(found("402", "L7").as_deref(), Some("L_0402_1005Metric"));
        // Nobody knows what this is.
        assert_eq!(found("402", "ZZ7"), None);
        assert_eq!(found("402", "J7"), None);
    }

    #[test]
    fn the_ring_of_a_diode_is_at_its_pad() {
        let wide = |a, b| pad(a, [-1.1, 0.0], [0.6, 0.5]) + &pad(b, [1.1, 0.0], [0.6, 0.5]);
        assert_eq!(model("SOD323", "D1", &wide("1", "2")), Some(("D_SOD-323".into(), 0)));
        assert_eq!(model("SOD323", "D1", &wide("A", "K")), Some(("D_SOD-323".into(), 2)));
    }

    #[test]
    fn a_turned_chip_is_found() {
        // SOIC-8 with its rows above and below, as many draw it.
        let row = |i: usize| -1.905 + 1.27 * i as f32;
        let pads: String = (0..8).map(|i| {
            let at = if i < 4 { [row(i), 2.7] } else { [row(7 - i), -2.7] };
            pad(&(i + 1).to_string(), at, [0.6, 1.6])
        }).collect();
        let (name, turns) = model("SO8_MINE", "U3", &pads).unwrap();
        assert!(name.starts_with("SO") && name.contains("-8_3.9x4.9mm_P1.27mm"), "{name}");
        // The first pin of ours is at the upper left, and here it is at the lower left.
        assert_eq!(turns, 1);
    }

    #[test]
    fn names_rule_out() {
        assert!(hint("QFN48_7X7", "LQFP-48_7x7mm_P0.5mm").is_none());
        assert!(hint("JST_SH_SM04B", "Molex_Pico-Clasp_202396-0407_1x04").is_none());
        assert!(hint("C0201_H030", "C_0201_0603Metric") > hint("C0201_H030", "C_01005_0402Metric"));
        assert!(hint("DIODE2_SOD523", "D_SOD-523") > hint("DIODE2_SOD523", "LED_0603_1608Metric"));
    }

    #[test]
    fn every_model_has_its_pads() {
        assert_eq!(all().len(), ecad_models::own().names().len());
        // Wires, holes and test points aside, which nobody takes for a part.
        let none = ecad_models::own().names().zip(all()).filter(|(n, l)| l.pads.is_empty() && !["Connector_Wire", "MountingHole", "TestPoint"].iter().any(|k| n.starts_with(k)));
        let none: Vec<&str> = none.map(|(n, _)| n).collect();
        assert!(none.len() < 20, "{} {none:?}", none.len());
    }

    #[test]
    fn placing_turns_points_and_normals() {
        let piece = ecad_solid::Piece { points: vec![[1.0, 0.0, 2.0]], normals: vec![[1.0, 0.0, 0.0]], ..Default::default() };
        let s = place(Solid { pieces: vec![piece], ..Solid::default() }, 1, [500, -250]);
        assert_eq!((s.pieces[0].points[0], s.pieces[0].normals[0]), ([0.5, 0.75, 2.0], [0.0, 1.0, 0.0]));
    }
}
