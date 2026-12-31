//! Switches. Those with many equal lines are counted here, the others stand in `switch.txt`.

use super::figures::draw;
use super::sign::STEP;
use super::table::{File, Kind, legs, read, sign};

const REAL: &str = "https://www.nidec-copal-electronics.com/e/catalog/switch/sh-7000.pdf";
const LORLIN: &str = "http://cdn-reichelt.de/documents/datenblatt/C200/DS-Serie%23LOR.pdf";

/// Many small switches in one case, as a DIP.
fn dips(out: &mut Vec<File>) {
    for n in 1..=12 {
        let y = |i: usize| STEP * (n / 2) as f64 - STEP * i as f64;
        let mut pins = String::new();
        let mut drawing = format!("P -3.81,{} 3.81,{}", y(0) + STEP, y(n - 1) - STEP);
        for i in 0..n {
            let y = y(i);
            pins.push_str(&format!("{}@-7.62,{y}r5.08 {}@7.62,{y}l5.08 ", i + 1, 2 * n - i));
            drawing.push_str(&format!(
                "; @contacts 0,{y}; L -1.55,{} 1.143,{}",
                y + 0.254,
                y + 1.27
            ));
        }
        const FILTERS: [&str; 12] = [
            "SW?DIP?x1*",
            "SW?DIP?x2*",
            "SW?DIP?x3*",
            "SW?DIP?x4*",
            "SW?DIP?x5*",
            "SW?DIP?x6*",
            "SW?DIP?x7*",
            "SW?DIP?x8*",
            "SW?DIP?x9*",
            "SW?DIP?x10*",
            "SW?DIP?x11*",
            "SW?DIP?x12*",
        ];
        let about = match n {
            1 => "One small switch in a DIP".to_owned(),
            _ => format!("{n} small switches in a DIP"),
        };
        let kind = Kind::new("SW", about, "DIP switch SPST", FILTERS[n - 1]);
        out.push(sign(format!("SW_DIP_x{n:02}"), kind, draw(&drawing, false), legs(&pins), vec![]));
    }
}

/// Rotary switches that give their place as a number of four bits.
fn coded(out: &mut Vec<File>) {
    let pins = "1=1@10.16,2.54l2.54 2=2@10.16,0l2.54 4=4@10.16,-2.54l2.54 8=8@10.16,-5.08l2.54 C=C@10.16,5.08l2.54";
    for (name, places, code) in [
        ("7010", 10, "real"),
        ("7030", 10, "complementary"),
        ("7040", 10, "Gray"),
        ("7050", 16, "real"),
        ("7070", 16, "complementary"),
        ("7080", 16, "Gray"),
    ] {
        let is_gray = code == "Gray";
        let mut drawing = "P -7.62,7.62 7.62,-7.62; @dial -2.54,0".to_owned();
        for (text, y) in [("C", 5.08), ("1", 2.54), ("2", 0.0), ("4", -2.54), ("8", -5.08)] {
            drawing.push_str(&format!("; T {text} 6.35,{y} 1.27"));
        }
        let kind = Kind {
            footprint: if is_gray {
                "Button_Switch_SMD:Nidec_Copal_SH-7040B".to_owned()
            } else {
                String::new()
            },
            sheet: REAL,
            ..Kind::new(
                "SW",
                format!(
                    "Rotary switch SH-{name} of Nidec Copal, {places} places as four bits, {code} code"
                ),
                "hexadecimal BCD encoder",
                if is_gray { "Nidec*Copal*SH*7040*" } else { "Nidec*Copal*SH*7010*" },
            )
        };
        out.push(sign(
            format!("SW_Coded_SH-{name}"),
            kind,
            draw(&drawing, false),
            legs(pins),
            vec![],
        ));
    }
}

/// A line that a knob joins to one of several.
fn rotary(out: &mut Vec<File>) {
    // With a pin for the case, that has the number of places to choose between.
    for n in 3..=9 {
        let y = |i: usize| STEP * (n / 2) as f64 - STEP * i as f64;
        let left = if n < 8 { -7.62 } else { -10.16 };
        let half = -left - STEP;
        let low = y(n - 1);
        let mut pins = String::new();
        let mut drawing = format!(
            "P {},{} 5.08,{}; C {},0 0.508; l {},0 {},0",
            -half,
            y(0) + STEP,
            low - STEP,
            -half + 1.778,
            -half,
            -half + 1.27
        );
        for i in 0..n {
            pins.push_str(&format!("{}@7.62,{}l2.54 ", i + 1, y(i)));
            drawing.push_str(&format!("; C 3.302,{y} 0.508; l 3.81,{y} 5.08,{y}", y = y(i)));
        }
        pins.push_str(&format!("{}@{left},0r2.54 MP@{left},{low}r2.54", n + 1));
        drawing.push_str(&format!("; L {},0.381 2.921,{}", -half + 2.159, y(0) - 0.381));
        let kind = Kind::new(
            "SW",
            format!("Rotary switch, one line to {n}, with nails that can be connected"),
            "rotary selector",
            "",
        );
        out.push(sign(
            format!("SW_Rotary_1x{n}_MP"),
            kind,
            draw(&drawing, false),
            legs(&pins),
            vec![],
        ));
    }
    // The same switch with twelve contacts, for one to four lines. Between the lines is a row without one.
    for (lines, places) in [(1, 12), (2, 6), (3, 4), (4, 3)] {
        let (reach, left) = if lines == 1 { (15.24, -15.24) } else { (12.7, -12.7) };
        let edge = reach - 3.81;
        // KiCad's leave the middle row free, and start half a row higher where that fits the grid.
        let top = match lines {
            1 | 2 => 15.24,
            _ => 17.78,
        };
        let gap = match lines {
            1 => 6,
            _ => places,
        };
        let y = |i: usize| top - STEP * (i + i / gap) as f64;
        let commons: &[f64] = match lines {
            1 => &[0.0],
            2 => &[7.62, -10.16],
            3 => &[12.7, 0.0, -12.7],
            _ => &[15.24, 5.08, -5.08, -15.24],
        };
        let mut pins = String::new();
        let mut drawing = format!("P {},{} {edge},{}", -edge, top + STEP, y(11) - STEP);
        for i in 0..12 {
            pins.push_str(&format!("{n}={n}@{reach},{}l3.81 ", y(i), n = i + 1));
            drawing.push_str(&format!(
                "; C {},{y} 0.508; l {},{y} {edge},{y}",
                edge - 3.048,
                edge - 2.54,
                y = y(i)
            ));
        }
        for (k, &at) in commons.iter().enumerate() {
            pins.push_str(&format!("{n}={n}@{left},{at}r3.81 ", n = 13 + k));
            drawing.push_str(&format!(
                "; C {},{at} 0.508; l {},{at} {},{at}; L {},{} {},{}",
                -edge + 3.048,
                -edge,
                -edge + 2.54,
                -edge + 3.429,
                at + 0.381,
                edge - 3.429,
                y(k * places) - 0.381
            ));
        }
        if lines > 1 {
            // One knob moves all.
            drawing.push_str(&format!(
                "; l 0,{} 0,{}",
                (commons[0] + y(0)) / 2.0,
                (commons[lines - 1] + y(12 - places)) / 2.0
            ));
        }
        let what = if lines == 1 { "one line".to_owned() } else { format!("{lines} lines") };
        let kind = Kind {
            sheet: LORLIN,
            ..Kind::new(
                "SW",
                format!("Rotary switch, {what} to {places} each"),
                "rotary selector",
                "",
            )
        };
        out.push(sign(
            format!("SW_Rotary_{lines}x{places}"),
            kind,
            draw(&drawing, false),
            legs(&pins),
            vec![],
        ));
    }
}

pub(crate) fn all() -> Vec<File> {
    let mut out = read(include_str!("switch.txt"));
    dips(&mut out);
    coded(&mut out);
    rotary(&mut out);
    out
}
