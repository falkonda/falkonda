//! Supplies and grounds. Each names the net at its only pin. An open arrow is a positive supply, a filled one a
//! negative one, and the signs for grounds are those of IEC 60617.

use super::sign::{Fill, Leg, Shape, Sign, Tell, USUAL};

const UP: &str = "+10V +12C +12L +12LF +12P +12V +12VA +15V +1V0 +1V1 +1V2 +1V35 +1V5 +1V8 +24V +28V +2V5 +2V8 +3.3V \
    +3.3VA +3.3VADC +3.3VDAC +3.3VP +36V +3V0 +3V3 +3V8 +48V +4V +5C +5F +5P +5V +5VA +5VD +5VL +5VP +6V +7.5V +8V +9V \
    +9VA +BATT +VSW LINE NEUT PRI_HI PRI_MID VAA VBUS VCC VCCQ VD VDC VDD VDDA VDDF VINT VMEM VPP Vdrive";
const NEGATIVE: &str = "-10V -12V -12VA -15V -24V -2V5 -36V -3V3 -48V -5V -5VA -6V -8V -9V -9VA -BATT -VSW PRI_LO VCOM \
    VEE VS VSS VSSA";
/// With what they are for.
const GROUNDS: [(&str, &str); 6] = [
    ("GND", "ground"),
    ("GND1", "ground 1"),
    ("GND2", "ground 2"),
    ("GND3", "ground 3"),
    ("GNDA", "ground of the analog part"),
    ("GNDS", "ground of signals"),
];

fn power(
    name: &str,
    what: &str,
    keywords: &'static str,
    up: bool,
    value: f64,
    shape: Shape,
) -> (String, String) {
    let is_flag = name == "PWR_FLAG";
    Sign {
        name: name.to_owned(),
        reference: if is_flag { "#FLG" } else { "#PWR" },
        about: what.to_owned(),
        keywords,
        filters: "",
        tell: Tell::Nothing,
        is_power: true,
        texts: [None, Some(((0.0, value), ""))],
        is_locked: false,
        is_drawn: false,
        is_apart: false,
        is_dead: false,
        simulated: "",
        footprint: String::new(),
        sheet: "",
        figures: String::new(),
        others: Vec::new(),
        shape,
        legs: vec![Leg {
            kind: if is_flag { "power_out" } else { "power_in" },
            look: "line",
            at: (0.0, 0.0),
            turn: if up { 90 } else { 270 },
            length: 0.0,
            // KiCad's has a name, and lists of nets show it.
            name: if name == "VINT" { name.to_owned() } else { String::new() },
            number: "1".to_owned(),
            size: 1.27,
            is_hidden: false,
            others: Vec::new(),
        }],
    }
    .file()
}

pub(crate) fn all() -> Vec<(String, String)> {
    let stem = |to: f64| Shape::new().line(&[(0.0, 0.0), (0.0, to)], USUAL);
    let supply = |name: &str| format!("Supply, joins all nets that are called {name}");
    let mut out = Vec::new();
    for name in UP.split_whitespace() {
        let shape = stem(2.54).line(&[(-0.762, 1.27), (0.0, 2.54), (0.762, 1.27)], USUAL);
        out.push(power(name, &supply(name), "power supply rail", true, 3.556, shape));
    }
    for name in NEGATIVE.split_whitespace() {
        let tip = [(-0.762, 1.27), (0.0, 2.54), (0.762, 1.27), (-0.762, 1.27)];
        let shape = stem(1.27).area(&tip, USUAL, Fill::Full);
        out.push(power(name, &supply(name), "power supply rail negative", true, 3.556, shape));
    }
    // A circle with the kind of the voltage in it.
    let round = |inside: &str| {
        let ring = stem(2.54).circle((0.0, 3.81), 1.27, BOLD, Fill::None);
        let level = [(-0.762, 3.81), (0.762, 3.81)];
        match inside {
            "+" => ring.line(&level, BOLD).line(&[(0.0, 3.048), (0.0, 4.572)], BOLD),
            "-" => ring.line(&level, BOLD),
            _ => ring
                .arc([(-0.762, 3.81), (-0.381, 4.191), (0.0, 3.81)], BOLD)
                .arc([(0.0, 3.81), (0.381, 3.429), (0.762, 3.81)], BOLD),
        }
    };
    for (name, inside) in [("+VDC", "+"), ("-VDC", "-"), ("AC", "~"), ("VAC", "~")] {
        out.push(power(name, &supply(name), "power supply rail", true, 6.35, round(inside)));
    }
    let bolt = [(0.254, 1.905), (-0.381, 1.27), (0.381, 1.27), (-0.254, 0.635)];
    let shape =
        Shape::new().line(&[(0.0, 2.54), bolt[0], bolt[1], bolt[2], bolt[3], (0.0, 0.0)], USUAL);
    out.push(power("HT", &supply("HT"), "power supply high tension", true, 3.048, shape));
    for (name, what) in GROUNDS {
        let tip = [(-1.27, -1.27), (1.27, -1.27), (0.0, -2.54), (-1.27, -1.27)];
        let shape = stem(-1.27).line(&tip, USUAL);
        out.push(power(
            name,
            &format!("{}, joins all nets that are called {name}", first_large(what)),
            "power ground",
            false,
            -3.81,
            shape,
        ));
    }
    let what = |text: &str, name: &str| format!("{text}, joins all nets that are called {name}");
    let shape = stem(-1.524).rect((-1.27, -1.524), (1.27, -2.032), BOLD, Fill::Full);
    out.push(power(
        "GNDD",
        &what("Ground of the digital part", "GNDD"),
        "power ground digital",
        false,
        -3.175,
        shape,
    ));
    let mut shape = stem(-1.27).line(&[(-1.27, -1.27), (1.27, -1.27)], BOLD);
    for x in [-1.016, -0.381, 0.254, 0.889] {
        shape = shape.line(&[(x, -1.27), (x - 0.381, -2.032)], BOLD);
    }
    out.push(power(
        "GNDPWR",
        &what("Ground of the power part", "GNDPWR"),
        "power ground chassis",
        false,
        -3.302,
        shape,
    ));
    // Lines that become shorter.
    let bars = |from: f64| {
        let line = |s: Shape, (half, down): (f64, f64)| {
            s.line(&[(-half, from - down), (half, from - down)], USUAL)
        };
        [(1.27, 0.0), (0.762, 0.635), (0.254, 1.27)].into_iter().fold(stem(from), line)
    };
    out.push(power(
        "GNDREF",
        &what("Ground of the reference", "GNDREF"),
        "power ground reference",
        false,
        -3.81,
        bars(-1.27),
    ));
    out.push(power("Earth", &what("Earth", "Earth"), "ground earth", false, -3.81, bars(-1.27)));
    let bow = [(-1.905, -3.048), (0.0, -0.508), (1.905, -3.048)];
    let shape = bars(-1.27).arc(bow, USUAL);
    out.push(power(
        "Earth_Clean",
        &what("Earth without noise", "Earth_Clean"),
        "ground earth clean signal",
        false,
        -5.08,
        shape,
    ));
    let shape = bars(-2.921).circle((0.0, -3.429), 1.905, USUAL, Fill::None);
    out.push(power(
        "Earth_Protective",
        &what("Protective earth", "Earth_Protective"),
        "ground earth protective PE",
        false,
        -7.62,
        shape,
    ));
    let flag = [(0.0, 1.27), (-1.016, 1.905), (0.0, 2.54), (1.016, 1.905), (0.0, 1.27)];
    let about = "Tells the electrical checks that a net has a supply, as from a connector";
    out.push(power("PWR_FLAG", about, "power flag ERC", true, 3.81, stem(1.27).line(&flag, USUAL)));
    out
}

const BOLD: f64 = 0.2032;

fn first_large(text: &str) -> String {
    let mut letters = text.chars();
    letters.next().into_iter().flat_map(char::to_uppercase).chain(letters).collect()
}
