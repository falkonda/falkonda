//! Parts with an order number: their symbol, footprint, data sheet, and what the sheet says in numbers.
//!
//! A table has three kinds of lines besides remarks:
//!
//! ```text
//! % DESIGN = numbers, names, all or nothing | PINS | DRAWING, as in `device.txt`
//! @ KIND DESIGN | WHAT | CASE | FOOTPRINT | FILTERS | DATA SHEET | figures of all below, as in `facts.txt`
//! NAME figures of its own
//! ```

use super::figures::draw;
use super::sign::Tell;
use super::table::{File, Kind, legs, sign};
use std::collections::HashMap;

struct Design {
    /// Its parts are not all alike.
    is_locked: bool,
    tell: Tell,
    pins: &'static str,
    drawing: &'static str,
}

/// The usual value of a figure, or else its limit.
fn figure(all: &str, key: &str) -> Option<f64> {
    let own = |word: &str| Some(word.split_once('=').filter(|w| w.0 == key)?.1.to_owned());
    let value = all.split(' ').find_map(own)?;
    let first = value.split([';', '@', '#']).next()?;
    let values: Vec<Option<f64>> = first.split('~').map(|v| v.parse().ok()).collect();
    match values[..] {
        [one] => one,
        [least, usual, most] => usual.or(most).or(least),
        _ => None,
    }
}

/// `100V` or `0.15A`.
fn with(value: Option<f64>, unit: &str) -> String {
    value.map(|v| format!("{v}{unit} ")).unwrap_or_default()
}

/// What to search for besides the name.
fn keywords(kind: &str) -> &'static str {
    match kind {
        "diode" => "diode rectifier",
        "schottky" => "diode Schottky",
        "zener" => "diode Zener voltage reference",
        "tvs" => "diode TVS transient suppressor ESD protection",
        "tvs2" => "diode TVS transient suppressor ESD protection both ways bidirectional",
        "diac" => "diode trigger both ways DIAC",
        "led" => "LED light diode",
        "ledir" => "LED infrared IR light diode remote control",
        "rgb" => "LED light diode RGB colour color",
        "smart" => "LED RGB NeoPixel addressable colour color light diode",
        "bar" => "LED bar graph display light diode",
        "ujt" => "transistor UJT unijunction oscillator",
        "bridge" => "diode bridge rectifier mains AC DC",
        "nigbt" => "transistor IGBT power switch",
        "drivers" => "driver array relay solenoid motor lamp",
        "module" => "IGBT inverter motor three-phase power module",
        _ if field_effect(kind).is_some() => match () {
            _ if kind.ends_with("jfet") => "transistor JFET",
            _ if kind.ends_with("gan") => "transistor FET GaN HEMT gallium nitride",
            _ if kind.ends_with("moson") => "transistor MOSFET FET depletion",
            _ => "transistor MOSFET FET switch",
        },
        _ if bipolar(kind).is_some() => match () {
            _ if kind.ends_with('d') => "transistor bipolar BJT Darlington",
            _ if kind.contains('r') => "transistor bipolar BJT digital prebiased resistor",
            _ => "transistor bipolar BJT",
        },
        _ => panic!("no kind {kind}"),
    }
}

/// The drawings of the first and the second one in a case of bipolar transistors: `npnpnpr` has one of each, both
/// with resistors.
fn bipolar(kind: &str) -> Option<[String; 2]> {
    let ends = kind.trim_end_matches(['d', 'r', '1', '2']);
    let (one, other) = match ends {
        "npn" | "pnp" => (ends, ends),
        "npnpnp" => ("npn", "pnp"),
        "pnpnpn" => ("pnp", "npn"),
        _ => return None,
    };
    Some([one, other].map(|one| format!("@{one}{}", &kind[ends.len()..])))
}

/// The same for field effect transistors: `nmospmos`.
fn field_effect(kind: &str) -> Option<[String; 2]> {
    let (one, other) = match kind {
        "nmos" | "pmos" | "nmoson" | "ngan" | "njfet" | "pjfet" => (kind, kind),
        "nmospmos" => ("nmos", "pmos"),
        "pmosnmos" => ("pmos", "nmos"),
        _ => return None,
    };
    Some([one, other].map(|one| format!("@{one}")))
}

/// `4.7k` for 4700 ohms.
fn ohms(value: f64) -> String {
    match value {
        v if v < 1e3 => format!("{v}"),
        v => format!("{}k", v / 1e3),
    }
}

/// What it is in one line, with its main figures first. The checks of a board read them here too.
fn about(kind: &str, what: &str, case: &str, figures: &str, rated: Option<&str>) -> String {
    let main = match kind {
        "diode" | "schottky" | "bridge" => {
            with(figure(figures, "vr"), "V") + &with(figure(figures, "if"), "A")
        }
        "zener" => with(figure(figures, "vz"), "V"),
        "ujt" => String::new(),
        _ if field_effect(kind).is_some() => {
            with(figure(figures, "vds"), "V") + &with(figure(figures, "id"), "A")
        }
        _ if bipolar(kind).is_some() => {
            with(figure(figures, "vceo"), "V") + &with(figure(figures, "ic"), "A")
        }
        "tvs" | "tvs2" => with(figure(figures, "vr"), "V"),
        _ => String::new(),
    };
    let watts = match kind {
        "zener" => with(figure(figures, "pmax").map(|w| (w * 1e3).round()), "mW"),
        "tvs" | "tvs2" => with(figure(figures, "pulse"), "W"),
        _ => String::new(),
    };
    let (main, watts) = rated.map_or((main, watts), |r| (format!("{r} "), String::new()));
    // Both are named, also the one that is not there: the simulator reads them from here.
    let what = match ["r1", "r2"].map(|r| figure(figures, r).map(ohms)) {
        [None, None] => what.to_owned(),
        both => {
            let [one, two] = both.map(|r| r.unwrap_or("none".to_owned()));
            format!("{what}, R1 {one}, R2 {two}")
        }
    };
    let text = format!("{main}{watts}{what}, {case}");
    let mut letters = text.chars();
    letters.next().map_or(String::new(), |c| c.to_uppercase().chain(letters).collect())
}

/// What parts without the figures of a sheet are sold with: `60V 3A`.
fn rated() -> impl Iterator<Item = (&'static str, &'static str)> {
    let lines = include_str!("rated.txt").lines().filter(|l| !l.starts_with('#'));
    lines.filter_map(|l| l.split_once(' '))
}

/// All parts of a table.
pub(crate) fn read(table: &'static str) -> Vec<File> {
    let mut designs: HashMap<&str, Design> = HashMap::new();
    let mut head: Option<[&'static str; 8]> = None;
    let mut out = Vec::new();
    let rated: HashMap<&str, &str> = rated().collect();
    let by_kind = |kind: &str| match kind {
        "schottky" => "@schottky",
        "zener" | "tvs" => "@zener",
        "tvs2" => "@tvs",
        "diac" => "@diac",
        "ujt" => "@nujt",
        "nigbt" => "@nigbt",
        _ => "@diode",
    };
    for line in table.lines().filter(|l| !l.starts_with('#') && !l.is_empty()) {
        let cells = |text: &'static str| text.split('|').map(str::trim).collect::<Vec<_>>();
        if let Some(design) = line.strip_prefix("% ") {
            let (name, rest) = design.split_once(" = ").expect("a design has a name");
            let cells = cells(rest);
            let (tell, lock) = cells[0].split_once(' ').unwrap_or((cells[0], ""));
            let tell = match tell {
                "all" => Tell::All,
                "names" => Tell::Names,
                "numbers" => Tell::Numbers,
                "nothing" => Tell::Nothing,
                _ => panic!("{line:?} says not what its pins say"),
            };
            designs.insert(
                name.trim(),
                Design { tell, is_locked: lock == "lock", pins: cells[1], drawing: cells[2] },
            );
            continue;
        }
        if let Some(rest) = line.strip_prefix("@ ") {
            let cells = cells(rest);
            let (kind, design) = cells[0].split_once(' ').expect("a kind and a design");
            let [_, what, case, footprint, filters, sheet, figures] = cells[..] else {
                panic!("{line:?} has {} cells", cells.len());
            };
            head = Some([kind, design, what, case, footprint, filters, sheet, figures]);
            continue;
        }
        let [kind, design, what, case, footprint, filters, sheet, shared] =
            head.expect("a line with @ stands first");
        let (name, own) = line.split_once(' ').unwrap_or((line, ""));
        // Its own figures count before those of all.
        let key = |word: &str| word.split('=').next().unwrap_or("").to_owned();
        let is_own = |word: &str| own.split(' ').any(|o| key(o) == key(word));
        let words = shared.split(' ').filter(|w| !w.is_empty() && !is_own(w));
        let figures =
            words.chain(own.split(' ').filter(|w| !w.is_empty())).collect::<Vec<_>>().join(" ");
        let design = &designs[design];
        let two = bipolar(kind).or_else(|| field_effect(kind));
        let is_transistor = two.is_some() || ["ujt", "nigbt"].contains(&kind);
        let [first, second] = two.unwrap_or([by_kind(kind).to_owned(), String::new()]);
        let values = |one: &str, two: &str, size: f64| {
            let text = |r, at| figure(&figures, r).map(|v| format!("; T {} {at} {size}", ohms(v)));
            [text("r1", one), text("r2", two)].into_iter().flatten().collect::<String>()
        };
        let small = format!("{first}s 0,0{}", values("-2.667,0.889", "-2.286,-1.27", 0.635));
        let large = format!(" 0,0{}", values("-4.318,1.143", "-3.429,-1.27", 0.762));
        let picture = |text: &str| {
            let text = text.replace("$s 0,0", &small);
            let text = text.replace("$ 0,0", &format!("{first}{large}"));
            let text = text.replace("& 0,0", &format!("{second}{large}"));
            text.replace('$', &first)
        };
        let mut units = design.drawing.split(" / ").zip(design.pins.split(" / "));
        let mut one = || units.next().map(|(d, p)| (draw(&picture(d), false), legs(p)));
        let (shape, pins) = one().expect("splitting gives one at least");
        let others = std::iter::from_fn(one).collect();
        let kind = Kind {
            tell: design.tell,
            is_locked: design.is_locked,
            footprint: footprint.to_owned(),
            sheet,
            figures: match figures.is_empty() {
                true => String::new(),
                false => format!("way={kind} {figures}"),
            },
            ..Kind::new(
                match kind {
                    "bar" => "BAR",
                    "drivers" | "module" => "U",
                    _ if is_transistor => "Q",
                    _ => "D",
                },
                about(kind, what, case, &figures, rated.get(name).copied()),
                keywords(kind),
                filters,
            )
        };
        out.push(sign(name.to_owned(), kind, shape, pins, others));
    }
    out
}

#[test]
fn finds_figures() {
    let all = "vr=-~-~50#2 vf=-~0.93~1.1@1;-~-~1@0.1#2 if=1#1";
    assert_eq!(
        [figure(all, "vr"), figure(all, "vf"), figure(all, "if")],
        [Some(50.0), Some(0.93), Some(1.0)]
    );
    assert_eq!(
        about("diode", "rectifier diode", "DO-41", all, None),
        "50V 1A rectifier diode, DO-41"
    );
}

/// What is known from a sheet has no place in the list of the others.
#[test]
fn only_parts_without_figures_are_rated() {
    let tables = [
        include_str!("diode.txt"),
        include_str!("diode_bridge.txt"),
        include_str!("transistor_array.txt"),
        include_str!("transistor_bjt.txt"),
        include_str!("transistor_fet.txt"),
        include_str!("transistor_igbt.txt"),
        include_str!("transistor_power_module.txt"),
    ];
    let own = |text: &str| {
        let figures = text.split_once("\"Figures\" \"").and_then(|t| t.1.split_once('"'));
        figures.map_or(String::new(), |f| f.0.to_owned())
    };
    let parts: HashMap<String, String> =
        tables.into_iter().flat_map(read).map(|(name, text)| (name, own(&text))).collect();
    for (name, _) in rated() {
        let figures = parts.get(name).unwrap_or_else(|| panic!("no part {name}"));
        let has = |keys: [&str; 2]| keys.iter().all(|k| figure(figures, k).is_some());
        let is_known =
            [["vr", "if"], ["vz", "pmax"], ["vr", "pulse"], ["vds", "id"], ["vceo", "ic"]]
                .into_iter()
                .any(has);
        assert!(!is_known, "{name} has figures");
    }
}
