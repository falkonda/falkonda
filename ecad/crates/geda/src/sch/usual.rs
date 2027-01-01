//! The symbols that most schematics use, for computers without gEDA. They are drawn anew here. Their
//! pins are where gEDA has them, or wires would not reach them.

use super::shelf::Drawing;
use super::file;
use std::fmt::Write;

/// Names, what the part is, the letters of its designator, pins as `number:label:x,y>x,y`, and lines
/// in the words of the file itself.
type Row = (&'static [&'static str], &'static str, &'static str, &'static str, &'static str);

const TWO: &str = "1::0,200>200,200 2::900,200>700,200";
const DIODE: &str = "L 200 200 400 200;L 600 200 700 200;L 400 50 400 350;L 400 350 600 200;L 600 200 400 50;L 600 50 600 350";
const CAPACITOR: &str = "L 200 200 500 200;L 600 200 700 200;L 500 0 500 400;L 600 0 600 400";
const PLUS: &str = "L 200 200 500 200;L 600 200 700 200;L 500 0 500 400;B 600 0 50 400;L 350 350 450 350;L 400 300 400 400";
const ROUND: &str = "V 450 200 250;L 200 200 700 200";
const FET: &str = "L 200 400 250 400;L 250 200 250 600;L 320 180 320 300;L 320 340 320 460;L 320 500 320 620;L 320 580 500 580;L 500 580 500 600;L 320 220 500 220;L 500 220 500 200";

const ROWS: &[Row] = &[
    (&["resistor-1"], "RESISTOR", "R", "1::0,100>150,100 2::900,100>750,100", "L 150 100 200 200;L 200 200 300 0;L 300 0 400 200;L 400 200 500 0;L 500 0 600 200;L 600 200 700 0;L 700 0 750 100"),
    (&["resistor-2", "fuse-2"], "RESISTOR", "R", "1::0,100>150,100 2::900,100>750,100", "B 150 0 600 200"),
    (&["resistor-variable-1"], "VARIABLE_RESISTOR", "R", "1::0,100>150,100 2::900,100>750,100 3::500,600>500,450", "B 150 0 600 200;L 500 450 500 200;L 450 300 500 200;L 550 300 500 200"),
    (&["resistor-variable-2"], "VARIABLE_RESISTOR", "R", "1::0,100>200,100 2::900,100>700,100 3::500,600>500,400", "B 200 0 500 200;L 500 400 500 200;L 450 300 500 200;L 550 300 500 200"),
    (&["capacitor-1"], "CAPACITOR", "C", TWO, CAPACITOR),
    (&["capacitor-variable-1"], "VARIABLE_CAPACITOR", "C", TWO, "L 200 200 500 200;L 600 200 700 200;L 500 0 500 400;L 600 0 600 400;L 400 0 700 400;L 700 400 620 360;L 700 400 690 310"),
    (&["capacitor-2", "capacitor-4"], "POLARIZED_CAPACITOR", "C", "1:+:0,200>200,200 2:-:900,200>700,200", PLUS),
    (&["capacitor-3"], "POLARIZED_CAPACITOR", "C", "P:+:0,200>200,200 N:-:900,200>700,200", PLUS),
    (&["inductor-1"], "INDUCTOR", "L", "1::0,100>150,100 2::900,100>750,100", "A 225 100 75 0 180;A 375 100 75 0 180;A 525 100 75 0 180;A 675 100 75 0 180"),
    (&["coil-1"], "COIL", "L", "1::0,0>200,0 2::1000,0>800,0", "A 275 0 75 0 180;A 425 0 75 0 180;A 575 0 75 0 180;A 725 0 75 0 180"),
    (&["coil-2"], "COIL", "L", "1::0,100>200,100 2::1000,100>800,100", "A 275 100 75 0 180;A 425 100 75 0 180;A 575 100 75 0 180;A 725 100 75 0 180"),
    (&["diode-1", "diode-3"], "DIODE", "D", TWO, DIODE),
    (&["diode-2"], "DIODE", "D", "1::0,300>200,300 2::900,300>700,300", "L 200 300 400 300;L 600 300 700 300;L 400 150 400 450;L 400 450 600 300;L 600 300 400 150;L 600 150 600 450"),
    (&["zener-1"], "ZENER_DIODE", "Z", TWO, "L 200 200 400 200;L 600 200 700 200;L 400 50 400 350;L 400 350 600 200;L 600 200 400 50;L 600 50 600 350;L 600 350 650 400;L 600 50 550 0"),
    (&["zener-2", "zener-3"], "ZENER_DIODE", "Z", "1::0,100>200,100 2::800,100>600,100", "L 200 100 300 100;L 500 100 600 100;L 300 0 300 200;L 300 200 500 100;L 500 100 300 0;L 500 0 500 200;L 500 200 550 250;L 500 0 450 -50"),
    (&["schottky-1"], "DIODE", "D", "2:anode:0,200>200,200 1:cathode:900,200>700,200", "L 200 200 400 200;L 600 200 700 200;L 400 50 400 350;L 400 350 600 200;L 600 200 400 50;L 600 50 600 350;L 600 350 650 350;L 650 350 650 300;L 600 50 550 50;L 550 50 550 100"),
    (&["led-1"], "LED", "LED", "1:A:0,200>200,200 2:K:900,200>700,200", "L 200 200 400 200;L 600 200 700 200;L 400 50 400 350;L 400 350 600 200;L 600 200 400 50;L 600 50 600 350;L 450 400 550 500;L 550 500 540 440;L 550 500 490 490;L 550 380 650 480;L 650 480 640 420;L 650 480 590 470"),
    (&["led-2"], "LED", "D", "1::0,100>200,100 2::900,100>700,100", "L 200 100 400 100;L 600 100 700 100;L 400 -50 400 250;L 400 250 600 100;L 600 100 400 -50;L 600 -50 600 250;L 450 300 550 400;L 550 400 540 340;L 550 400 490 390"),
    (&["led-3"], "LED", "D", "1:CATHODE:0,200>200,200 2:ANODE:900,200>700,200", "L 200 200 400 200;L 600 200 700 200;L 600 50 600 350;L 600 350 400 200;L 400 200 600 50;L 400 50 400 350;L 450 400 550 500;L 550 500 540 440;L 550 500 490 490"),
    (&["npn-1", "npn-2"], "NPN_TRANSISTOR", "Q", "B:B:0,500>200,500 C:C:500,1000>500,800 E:E:500,0>500,200", "L 200 500 350 500;L 350 250 350 750;L 500 800 350 600;L 350 400 500 200;L 500 200 470 290;L 500 200 410 230"),
    (&["pnp-1", "pnp-2"], "PNP_TRANSISTOR", "Q", "B:B:0,500>200,500 C:C:500,1000>500,800 E:E:500,0>500,200", "L 200 500 350 500;L 350 250 350 750;L 500 800 350 600;L 350 400 500 200;L 350 400 380 310;L 350 400 440 370"),
    (&["npn-3"], "NPN_TRANSISTOR", "Q", "C:C:600,1000>600,800 E:E:600,0>600,200 B:B:0,500>200,500", "V 500 500 300;L 200 500 400 500;L 400 300 400 700;L 600 800 400 600;L 400 400 600 200;L 600 200 560 290;L 600 200 510 240"),
    (&["pnp-3"], "PNP_TRANSISTOR", "Q", "C:C:600,1000>600,800 E:E:600,0>600,200 B:B:0,500>200,500", "V 500 500 300;L 200 500 400 500;L 400 300 400 700;L 600 800 400 600;L 400 400 600 200;L 400 400 440 310;L 400 400 490 360"),
    (&["nmos-1", "nmos-2"], "NMOS_TRANSISTOR", "Q", "G:G:0,400>200,400 D:D:500,800>500,600 B:B:700,400>500,400 S:S:500,0>500,200", "+L 500 400 320 400;L 320 400 400 440;L 320 400 400 360"),
    (&["pmos-1", "pmos-2"], "PMOS_TRANSISTOR", "Q", "G:G:0,400>200,400 D:D:500,800>500,600 B:B:700,400>500,400 S:S:500,0>500,200", "+L 500 400 320 400;L 500 400 420 440;L 500 400 420 360"),
    (&["nmos-3"], "NMOS_TRANSISTOR", "Q", "G:G:0,200>200,200 D:D:500,800>500,600 S:S:500,0>500,200", "L 200 200 250 200;L 250 200 250 600;L 320 180 320 620;L 320 580 500 580;L 500 580 500 600;L 320 220 500 220;L 500 220 500 200;L 500 220 420 260;L 500 220 420 180"),
    (&["pmos-3"], "PMOS_TRANSISTOR", "Q", "G:G:0,200>200,200 D:D:500,800>500,600 S:S:500,0>500,200", "L 200 200 250 200;L 250 200 250 600;L 320 180 320 620;L 320 580 500 580;L 500 580 500 600;L 320 220 500 220;L 500 220 500 200;L 320 220 400 260;L 320 220 400 180"),
    (&["in-1"], "INPUT", "", "1::600,100>400,100", "L 0 0 0 200;L 0 200 300 200;L 300 200 400 100;L 400 100 300 0;L 300 0 0 0"),
    (&["input-1"], "INPUT", "", "1::800,100>600,100", "L 0 0 0 200;L 0 200 500 200;L 500 200 600 100;L 600 100 500 0;L 500 0 0 0"),
    (&["out-1", "output-1"], "OUTPUT", "", "1::0,100>200,100", "L 200 0 200 200;L 200 200 500 200;L 500 200 600 100;L 600 100 500 0;L 500 0 200 0"),
    (&["nc-left-1"], "DRC_Directive", "", "1::400,100>200,100", "L 200 0 200 200"),
    (&["nc-right-1"], "DRC_Directive", "", "1::0,100>200,100", "L 200 0 200 200"),
    (&["nc-top-1"], "DRC_Directive", "", "1::200,0>200,200", "L 100 200 300 200"),
    (&["nc-bottom-1"], "DRC_Directive", "", "1::200,400>200,200", "L 100 200 300 200"),
    (&["busripper-1"], "none", "", "1::0,0>100,100", "L 100 100 200 200"),
    (&["busripper-2"], "none", "", "1::0,0>0,100", "L 0 100 0 200"),
    (&["terminal-1"], "terminal", "T", "1::900,100>560,100", "V 480 100 80"),
    (&["testpt-1"], "TESTPOINT", "TP", "1::100,0>100,200", "V 100 280 80"),
    (&["crystal-1"], "CRYSTAL", "U", "1::0,100>200,100 2::700,100>500,100", "B 280 -50 140 300;L 200 -50 200 250;L 500 -50 500 250"),
    (&["fuse-1"], "FUSE", "F", "1::0,0>200,0 2::900,0>700,0", "A 325 0 125 0 180;A 575 0 125 180 180"),
    (&["battery-1"], "BATTERY", "B", "1:+:0,200>200,200 2:-:700,200>500,200", "L 200 200 300 200;L 300 0 300 400;L 400 100 400 300;L 400 200 500 200"),
    (&["battery-2"], "BATTERY", "B", "1:+:0,200>200,200 2:-:900,200>700,200", "L 200 200 300 200;L 300 0 300 400;L 400 100 400 300;L 500 0 500 400;L 600 100 600 300;L 600 200 700 200"),
    (&["battery-3"], "BATTERY", "B", "1:+:0,200>200,200 2:-:1100,200>900,200", "L 200 200 300 200;L 300 0 300 400;L 400 100 400 300;L 500 0 500 400;L 600 100 600 300;L 700 0 700 400;L 800 100 800 300;L 800 200 900 200"),
    (&["opamp-1"], "OPAMP", "U", "1:in+:0,600>200,600 2:in-:0,200>200,200 5:out:1000,400>800,400 3:V+:500,800>500,600 4:V-:500,0>500,200", "L 200 0 200 800;L 200 800 800 400;L 800 400 200 0;L 240 600 320 600;L 280 560 280 640;L 240 200 320 200"),
    (&["opamp-2"], "OPAMP", "U", "1:in+:0,800>200,800 2:in-:0,200>200,200 5:out:1100,500>900,500 3:V+:500,1000>500,800 4:V-:500,0>500,200", "L 200 0 200 1000;L 200 1000 900 500;L 900 500 200 0;L 240 800 320 800;L 280 760 280 840;L 240 200 320 200"),
    (&["jumper-1"], "JUMPER", "J", "1::100,0>100,200 2::100,1000>100,800", "B 0 200 200 600;V 100 300 50;V 100 700 50;L 100 350 100 650"),
    (&["hole-1"], "HOLE", "H", "1::200,0>200,100", "V 200 200 100;V 200 200 50"),
    (&["BNC-1"], "BNC", "CONN", "2::100,0>100,300 1::500,500>200,500", "V 100 500 200;V 100 500 50;L 150 500 200 500"),
    (&["voltage-1", "voltage-2", "voltage-3"], "VOLTAGE_SOURCE", "V", TWO, ROUND),
    (&["current-1"], "CURRENT_SOURCE", "I", TWO, "V 450 200 250;L 300 200 600 200;L 600 200 530 250;L 600 200 530 150"),
    (&["vdc-1"], "VOLTAGE_SOURCE", "V", "1:+:300,1200>300,900 2:-:300,0>300,300", "V 300 600 300;L 250 750 350 750;L 300 700 300 800;L 250 450 350 450"),
    (&["vac-1"], "vac", "V", "1:+:300,1200>300,900 2:-:300,0>300,300", "V 300 600 300;A 220 600 80 0 180;A 380 600 80 180 180"),
    (&["switch-spst-1"], "SPST", "S", "1::0,0>300,0 2::800,0>500,0", "V 320 0 20;V 480 0 20;L 335 15 500 150"),
    (&["switch-pushbutton-no-1"], "SWITCH_PUSHBUTTON_NO", "S", "1::0,0>150,0 2::1000,0>850,0", "L 150 0 350 0;L 650 0 850 0;V 370 0 20;V 630 0 20;L 340 80 660 80;L 500 80 500 200"),
    (&["switch-pushbutton-nc-1"], "SWITCH_PUSHBUTTON_NC", "S", "1::0,100>150,100 2::1000,100>850,100", "L 150 100 350 100;L 650 100 850 100;V 370 100 20;V 630 100 20;L 340 75 660 75;L 500 75 500 300"),
    (&["transformer-1"], "TRANSFORMER", "T", "1::0,1100>200,1100 2::0,100>200,100 3::1500,1100>1300,1100 4::1500,100>1300,100", "L 200 1100 500 1100;L 500 1100 500 900;A 500 800 100 270 180;A 500 600 100 270 180;A 500 400 100 270 180;L 500 300 500 100;L 500 100 200 100;L 1300 1100 1000 1100;L 1000 1100 1000 900;A 1000 800 100 90 180;A 1000 600 100 90 180;A 1000 400 100 90 180;L 1000 300 1000 100;L 1000 100 1300 100;L 720 200 720 1000;L 780 200 780 1000"),
    (&["lm7805-1"], "7805", "U", "1::0,600>300,600 2::800,0>800,300 3::1600,600>1300,600", "B 300 300 1000 600"),
];

/// Signs for supplies that look like a bar: the name of the net is before the last dash.
const BARS: &[(&str, &str)] = &[
    ("vcc-1", "Vcc"), ("vcc-2", "Vcc"), ("vdd-1", "Vdd"), ("vss-1", "Vss"), ("vee-1", "Vee"), ("generic-power", "Vcc"),
    ("5V-plus-1", "+5V"), ("5V-minus-1", "-5V"), ("12V-plus-1", "+12V"), ("12V-minus-1", "-12V"), ("3.3V-plus-1", "+3.3V"), ("9V-plus-1", "+9V"),
];

/// The name of its net if something is called like a sign for a supply.
pub fn sign(name: &str) -> Option<String> {
    if let Some((_, net)) = BARS.iter().find(|b| b.0 == name) {
        return Some((*net).to_owned());
    }
    let lower = name.to_ascii_lowercase();
    let stem = lower.trim_end_matches(|c: char| c.is_ascii_digit() || c == '-' || c == '_');
    if matches!(stem, "gnd" | "agnd" | "dgnd" | "pgnd" | "ground" | "earth" | "vcc" | "vdd" | "vss" | "vee") {
        let net = if matches!(stem, "ground" | "earth") { "GND".to_owned() } else { stem.to_ascii_uppercase() };
        return Some(net);
    }
    // `3.3V-plus-1`, `15V-minus-1`, `+5V`
    let (volts, rest) = lower.split_once("v-").or_else(|| lower.strip_suffix('v').map(|v| (v, "")))?;
    let is_number = |v: &str| !v.is_empty() && v.trim_start_matches(['+', '-']).chars().all(|c| c.is_ascii_digit() || c == '.');
    let way = match () {
        () if rest.starts_with("minus") => "-",
        () if rest.starts_with("plus") || volts.starts_with(['+', '-']) => if volts.starts_with(['+', '-']) { "" } else { "+" },
        () => return None,
    };
    is_number(volts).then(|| format!("{way}{volts}V"))
}

pub fn is_ground(net: &str) -> bool {
    let name = net.to_ascii_uppercase();
    name == "0" || name.ends_with("GND") || name.starts_with("GND") || name == "VSS"
}

/// Whether something is the frame of a page.
pub fn is_title(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    ["title", "cvstitleblock", "frame-", "border-", "titleblock"].iter().any(|t| name.starts_with(t))
}

/// `connector4-2` and `header20-1`: many pins in a row.
fn row(name: &str) -> Option<String> {
    let of = |word: &str| {
        let (count, form) = name.strip_prefix(word)?.split_once('-')?;
        Some((count.parse::<i32>().ok().filter(|c| (1..=200).contains(c))?, form.parse::<u32>().ok().filter(|f| (1..=2).contains(f))?))
    };
    let mut out = String::from("v 20110115 2\n");
    let mut pin = |number: i32, x: i32, end: i32, y: i32| {
        let (at, align) = if end > x { (end - 50, 6) } else { (end + 50, 0) };
        _ = write!(out, "P {x} {y} {end} {y} 1 0 0\n{{\nT {at} {} 5 8 1 1 0 {align} 1\npinnumber={number}\nT {x} {y} 5 8 0 0 0 0 1\npinseq={number}\nT {x} {y} 5 8 0 0 0 0 1\npintype=pas\n}}\n", y + 50);
    };
    let (device, prefix, frame, high) = if let Some((count, form)) = of("connector") {
        for i in 1..=count {
            match form {
                1 => pin(i, 1700, 1400, (count - i) * 300 + 200),
                _ => pin(i, 0, 200, (count - i + 1) * 400),
            }
        }
        match form {
            1 => (format!("CONNECTOR_{count}"), "CONN", (0, 0, 1400, count * 300 + 100), count * 300 + 100),
            _ => (format!("CONNECTOR_{count}"), "CONN", (200, 0, 500, count * 400 + 400), count * 400 + 400),
        }
    } else {
        let (count, form) = of("header").filter(|h| h.0 % 2 == 0)?;
        let rows = count / 2;
        for i in 1..=count {
            // The first counts around like a chip, the second from side to side.
            let (is_left, line) = match form {
                1 if i <= rows => (true, i - 1),
                1 => (false, count - i),
                _ => (i % 2 == 1, (i - 1) / 2),
            };
            let y = (rows - 1 - line) * 400 + 200;
            if is_left { pin(i, 0, 300, y) } else { pin(i, 1400, 1100, y) }
        }
        (format!("HEADER{count}"), "J", (300, 0, 800, rows * 400), rows * 400)
    };
    let (x, y, w, h) = frame;
    _ = write!(out, "B {x} {y} {w} {h} 3 10 0 0 -1 -1 0 -1 -1 -1 -1 -1\nT {x} {} 5 10 0 1 0 0 1\ndevice={device}\nT {x} {} 8 10 1 1 0 0 1\nrefdes={prefix}?\n", high + 250, high + 50);
    Some(out)
}

fn of_row(row: &Row, name: &str) -> String {
    let (_, device, prefix, pins, lines) = row;
    let (device, prefix) = if name.starts_with("fuse") { ("FUSE", "F") } else { (*device, *prefix) };
    let mut out = String::from("v 20110115 2\n");
    for (i, p) in pins.split(' ').enumerate() {
        let (words, places) = p.rsplit_once(':').unwrap_or_default();
        let (number, label) = words.split_once(':').unwrap_or((words, ""));
        let places = places.replace([',', '>'], " ");
        let word = label;
        _ = write!(out, "P {places} 1 0 0\n{{\nT 0 0 5 8 0 0 0 0 1\npinnumber={number}\nT 0 0 5 8 0 0 0 0 1\npinseq={}\nT 0 0 5 8 0 0 0 0 1\npintype=pas\n", i + 1);
        if !word.is_empty() {
            _ = write!(out, "T 0 0 9 8 0 0 0 0 1\npinlabel={word}\n");
        }
        out += "}\n";
    }
    let more = lines.strip_prefix('+');
    for l in more.map_or(String::new(), |_| format!("{FET};")).split(';').chain(more.unwrap_or(lines).split(';')).filter(|l| !l.is_empty()) {
        let style = if l.starts_with(['B', 'V']) { "3 10 0 0 -1 -1 0 -1 -1 -1 -1 -1" } else { "3 10 0 0 -1 -1" };
        _ = writeln!(out, "{l} {style}");
    }
    _ = write!(out, "T 200 600 5 10 0 0 0 0 1\ndevice={device}\n");
    match prefix {
        "" if device == "none" || device == "DRC_Directive" => out += "T 0 0 5 10 0 0 0 0 1\ngraphical=1\n",
        "" => {}
        p => _ = write!(out, "T 200 500 8 10 1 1 0 0 1\nrefdes={p}?\n"),
    }
    if device == "DRC_Directive" {
        out += "T 0 0 5 10 0 0 0 0 1\nvalue=NoConnection\n";
    }
    if device == "7805" {
        out += "T 0 0 5 10 0 0 0 0 1\nnet=GND:2\n";
    }
    out
}

/// The sizes of the frames for pages.
fn frame(name: &str) -> Option<(i32, i32)> {
    let size = name.strip_prefix("title-bordered-").or_else(|| name.strip_prefix("title-"))?;
    Some(match size {
        "A" => (11_000, 8_500),
        "B" => (17_000, 11_000),
        "C" => (22_000, 17_000),
        "D" => (34_000, 22_000),
        "E" => (44_000, 34_000),
        "A4" => (11_600, 8_200),
        "A3" => (16_500, 11_600),
        "A2" => (23_300, 16_500),
        "A1" => (33_100, 23_300),
        "A0" => (46_800, 33_100),
        _ => return None,
    })
}

pub fn find(name: &str) -> Option<Drawing> {
    let text = if let Some(r) = ROWS.iter().find(|r| r.0.contains(&name)) {
        of_row(r, name)
    } else if let Some((_, net)) = BARS.iter().find(|b| b.0 == name) {
        let end = if name == "vcc-2" { 300 } else { 200 };
        format!("v 20110115 2\nP 200 0 200 {end} 1 0 0\n{{\nT 0 0 5 8 0 0 0 0 1\npinnumber=1\n}}\nL 50 {end} 350 {end} 3 10 0 0 -1 -1\nT 0 0 5 8 0 0 0 0 1\nnet={net}:1\n")
    } else if let Some(net) = ["gnd-1", "gnd-2"].iter().position(|n| *n == name).map(|i| ["GND", "PGND"][i]) {
        format!("v 20110115 2\nP 100 300 100 100 1 0 0\n{{\nT 0 0 5 8 0 0 0 0 1\npinnumber=1\n}}\nL 0 100 200 100 3 10 0 0 -1 -1\nL 50 50 150 50 3 10 0 0 -1 -1\nL 80 0 120 0 3 10 0 0 -1 -1\nT 0 0 5 8 0 0 0 0 1\nnet={net}:1\n")
    } else if let Some((w, h)) = frame(name) {
        format!("v 20110115 2\nB 0 0 {w} {h} 3 10 0 0 -1 -1 0 -1 -1 -1 -1 -1\nT 0 0 5 8 0 0 0 0 1\ngraphical=1\n")
    } else {
        row(name)?
    };
    Some(Drawing::new(file::read(text.as_bytes()).objects))
}
