//! What parts want of a case: an opening for a plug, a button that is pressed, a lamp that is seen.

use ecad_say::{Said, word};
use crate::fitted::{Fitted, PartBody};
use crate::tree::{NOWHERE, P, add, along, cross, dot, mul, sub};
use ecad_board::Footprint;
use ecad_roles::Kind;

/// The outline of something, by its width, its height and how round its corners are, in millimetres.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Outline {
    pub wide: f64,
    pub high: f64,
    pub round: f64,
}

impl Outline {
    pub const fn new(wide: f64, high: f64, round: f64) -> Outline {
        Outline { wide, high, round }
    }

    /// How far it reaches from its middle line, `off` beside its middle. Turned by a quarter if `is_up`.
    pub fn reach(&self, off: f64, is_up: bool) -> f64 {
        let (a, b) = if is_up { (self.high / 2.0, self.wide / 2.0) } else { (self.wide / 2.0, self.high / 2.0) };
        let r = self.round.min(a).min(b);
        let over = (off.abs() - (b - r)).clamp(0.0, r);
        a - r + (r * r - over * over).max(0.0).sqrt()
    }

    pub fn says(&self) -> Said {
        if (self.wide - self.high).abs() < 0.02 && self.round > 0.45 * self.wide {
            return Said::measure(format!("⌀ {} mm", number(self.wide)));
        }
        Said::measure(format!("{} × {} mm", number(self.wide), number(self.high)))
    }
}

/// `3.2 mm`, without zeros at the end.
pub fn mm(v: f64) -> Said {
    Said::measure(format!("{} mm", number(v)))
}

fn number(v: f64) -> String {
    let text = format!("{v:.2}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// A plug as people have it on their cables.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Plug {
    words: &'static [&'static str],
    pub name: &'static str,
    /// What goes into the socket.
    pub nose: Option<Outline>,
    /// What one holds, which stays outside.
    pub grip: Option<Outline>,
    /// How far the socket may lie behind the outside before the grip has to go into the opening.
    pub reach: f64,
    /// Somebody plugs it from outside for sure. Others may well stay inside.
    pub is_outer: bool,
    /// How high its middle is above the board, where the models of sockets don't show it.
    middle: Option<f64>,
}

const fn o(wide: f64, high: f64, round: f64) -> Option<Outline> {
    Some(Outline::new(wide, high, round))
}

/// Noses go by the standards of the plugs, and grips by the largest that these allow or, if they say nothing, by what
/// cables usually have.
const PLUGS: [Plug; 19] = [
    Plug { words: &["USB_C", "USB-C", "TYPE-C", "TYPEC", "USB3.1_C", "USB4"], name: word!("USB-C"), nose: o(8.25, 2.4, 1.2), grip: o(12.35, 6.5, 2.6), reach: 0.8, is_outer: true, middle: None },
    Plug { words: &["USB_MICRO", "MICRO-USB", "MICRO_USB", "USB_MICROB", "MICROUSB"], name: word!("Micro USB"), nose: o(6.9, 1.9, 0.5), grip: o(10.6, 8.5, 1.5), reach: 0.8, is_outer: true, middle: None },
    Plug { words: &["USB_MINI", "MINI-USB", "MINI_USB", "MINIUSB"], name: word!("Mini USB"), nose: o(6.9, 3.1, 0.5), grip: o(11.0, 8.5, 1.5), reach: 0.8, is_outer: true, middle: None },
    Plug { words: &["USB_A", "USB-A", "USB3_A"], name: word!("USB-A"), nose: o(12.1, 4.6, 0.3), grip: o(16.0, 8.0, 1.5), reach: 1.0, is_outer: true, middle: None },
    Plug { words: &["USB_B", "USB-B"], name: word!("USB-B"), nose: o(8.5, 7.8, 1.0), grip: o(12.5, 11.0, 1.5), reach: 1.0, is_outer: true, middle: None },
    Plug { words: &["HDMI_MICRO", "MICRO_HDMI", "HDMI_D"], name: word!("Micro HDMI"), nose: o(5.9, 2.4, 0.4), grip: o(11.0, 8.0, 1.5), reach: 0.8, is_outer: true, middle: None },
    Plug { words: &["HDMI_MINI", "MINI_HDMI", "HDMI_C"], name: word!("Mini HDMI"), nose: o(10.5, 2.5, 0.5), grip: o(16.0, 9.0, 1.5), reach: 0.8, is_outer: true, middle: None },
    Plug { words: &["HDMI"], name: word!("HDMI"), nose: o(14.0, 4.6, 1.0), grip: o(21.0, 12.0, 2.0), reach: 0.8, is_outer: true, middle: None },
    Plug { words: &["DISPLAYPORT"], name: word!("DisplayPort"), nose: o(16.1, 4.8, 0.5), grip: o(21.0, 12.0, 2.0), reach: 0.8, is_outer: true, middle: None },
    Plug { words: &["BARREL"], name: word!("round power plug"), nose: o(5.5, 5.5, 2.75), grip: o(10.0, 10.0, 5.0), reach: 1.0, is_outer: true, middle: Some(6.5) },
    Plug { words: &["JACK_6.35", "6.35MM"], name: word!("large audio plug"), nose: o(6.35, 6.35, 3.17), grip: o(14.0, 14.0, 7.0), reach: 1.0, is_outer: true, middle: None },
    Plug { words: &["JACK_3.5", "JACK_2.5", "CONNECTOR_AUDIO"], name: word!("audio plug"), nose: o(3.6, 3.6, 1.8), grip: o(8.0, 8.0, 4.0), reach: 0.8, is_outer: true, middle: None },
    Plug { words: &["RJ45", "RJ11", "RJ12", "RJ9", "MAGJACK"], name: word!("network plug"), nose: o(11.8, 8.3, 0.3), grip: o(14.0, 11.0, 1.0), reach: 6.0, is_outer: true, middle: None },
    Plug { words: &["MICROSD", "MICRO_SD", "MICRO-SD", "TF_CARD"], name: word!("memory card"), nose: o(11.0, 1.0, 0.1), grip: None, reach: 0.0, is_outer: true, middle: None },
    Plug { words: &["SD_CARD", "SDCARD", "SD_KYOCERA", "CONNECTOR_CARD:SD"], name: word!("memory card"), nose: o(24.0, 2.1, 0.1), grip: None, reach: 0.0, is_outer: true, middle: None },
    Plug { words: &["SMA_"], name: word!("antenna plug"), nose: o(6.4, 6.4, 3.2), grip: o(9.3, 9.3, 4.65), reach: 0.0, is_outer: true, middle: None },
    Plug { words: &["BNC"], name: word!("BNC plug"), nose: o(9.8, 9.8, 4.9), grip: o(14.6, 14.6, 7.3), reach: 0.0, is_outer: true, middle: None },
    Plug { words: &["DSUB", "D-SUB", "VGA"], name: word!("D-Sub plug"), nose: None, grip: None, reach: 0.0, is_outer: true, middle: None },
    Plug { words: &["TERMINALBLOCK", "TERMINAL_BLOCK", "TERMINAL-BLOCK"], name: word!("wires"), nose: None, grip: None, reach: 0.0, is_outer: false, middle: None },
];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum What {
    Plug(Plug),
    /// A finger presses it, or something of the case does.
    Button,
    /// It sticks out of the case, and is turned or pushed there.
    Knob,
    Lamp,
    Screen,
    /// Sound or air has to get through.
    Hears,
}

/// Something of a part that has to meet an opening, in the space of the board.
#[derive(Clone, PartialEq, Debug)]
pub struct Want {
    pub footprint: usize,
    pub name: String,
    pub what: What,
    /// The middle of its front.
    pub at: P,
    /// Out of the case.
    pub out: P,
    /// To the right and up, for one who looks at it from outside.
    pub across: P,
    pub up: P,
    /// Of the front of the part itself.
    pub front: Outline,
    /// How deep the part is behind its front.
    pub deep: f64,
    /// Its body is an estimate, so its middle may be off.
    pub is_guess: bool,
}

fn has(text: &str, words: &[&str]) -> bool {
    words.iter().any(|w| text.contains(w))
}

/// Parts with one of these in their name look to the side.
const SIDEWAYS: [&str; 12] =
    ["HORIZONTAL", "RIGHTANGLE", "RIGHT_ANGLE", "RIGHT-ANGLE", "ANGLED", "SIDEENTRY", "SIDE_ENTRY", "SIDEVIEW", "SIDE_VIEW", "EDGE", "RECEPTACLE", "BARREL"];
const SCREENS: [&str; 10] = ["OLED", "DISPLAY", "LCD", "TFT", "SSD1306", "EPAPER", "E-PAPER", "EINK", "7SEGMENT", "7-SEGMENT"];
/// Further than this from the edge of the board no plug reaches a socket, in millimetres.
const NEAR: f64 = 4.0;

/// Everything on a board that wants something of its case.
pub fn wants(fitted: &Fitted) -> Vec<Want> {
    fitted.parts.iter().filter_map(|p| want(fitted, p)).collect()
}

fn want(fitted: &Fitted, part: &PartBody) -> Option<Want> {
    let f = &fitted.board.footprints[part.footprint];
    let lib = f.lib_id.to_uppercase();
    let value = f.value().to_uppercase();
    let plug = PLUGS.iter().find(|p| has(&lib, p.words)).copied();
    let is_side = has(&lib, &SIDEWAYS) || jst_side(&lib) || lib.contains("_RA");
    let upright = has(&lib, &["VERTICAL", "STRAIGHT"]);
    let is_screen = has(&lib, &SCREENS) || part.kind != Kind::Connector && has(&value, &SCREENS);
    let what = match part.kind {
        Kind::MountingHole | Kind::Fiducial | Kind::Graphic | Kind::TestPoint | Kind::Jumper | Kind::NetTie => return None,
        _ if plug.is_some() && part.kind != Kind::Switch => What::Plug(plug?),
        _ if is_screen => What::Screen,
        Kind::Led => What::Lamp,
        Kind::Switch if has(&lib, &["DIP", "SLIDE", "ROCKER", "TOGGLE", "ROTARY", "ENCODER"]) => match has(&lib, &["SW_DIP"]) {
            true => return None,
            false => What::Knob,
        },
        Kind::Switch => What::Button,
        _ if has(&lib, &["POTENTIOMETER", "ROTARYENCODER", "ROTARY_ENCODER"]) && !lib.contains("TRIMMER") => What::Knob,
        _ if has(&lib, &["MICROPHONE", "BUZZER", "SPEAKER", "SENSOR_HUMIDITY", "SENSOR_AUDIO"]) => What::Hears,
        _ => return None,
    };
    let up_side = if Fitted::is_behind(f) { -1.0 } else { 1.0 };
    let above: P = [0.0, 0.0, up_side];
    let out = match what {
        What::Plug(p) if !upright => sideways(fitted, part, f, is_side, p.nose.is_some())?,
        What::Button | What::Knob | What::Lamp if is_side => sideways(fitted, part, f, true, false)?,
        _ => above,
    };
    let is_level = out[2].abs() < 0.5;
    // Seen from outside: up is away from the front of the board, or its upper edge.
    let up: P = if is_level { [0.0, 0.0, 1.0] } else { [0.0, 1.0, 0.0] };
    let across = cross(up, out);
    let far = |p: P| dot(p, out);
    let corners = || part.tree.triangles.iter().flat_map(|t| t.corners);
    let most = corners().map(far).fold(f64::NEG_INFINITY, f64::max);
    let least = corners().map(far).fold(f64::INFINITY, f64::min);
    // Buttons and lamps end in something small, sockets in their whole front.
    let slab = if matches!(what, What::Button | What::Knob) { 0.15 } else { 0.8 };
    let around = |slab: f64| {
        let own = corners().filter(|p| far(*p) > most - slab);
        own.fold([f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY], |b, p| {
            let (u, v) = (dot(p, across), dot(p, up));
            [b[0].min(u), b[1].min(v), b[2].max(u), b[3].max(v)]
        })
    };
    let mut b = around(slab);
    if matches!(what, What::Plug(_)) && b[3] - b[1] < 1.0 {
        b = around(most - least);
        // The pins under the board say nothing about the opening.
        if is_level && up_side > 0.0 {
            b[1] = b[1].max(fitted.half);
        } else if is_level {
            b[3] = b[3].min(-fitted.half);
        }
    }
    let mut middle = [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0];
    let front = Outline::new(b[2] - b[0], b[3] - b[1], 0.0);
    let front = if is_round(part, out, across, up, most, middle, &front) { Outline { round: front.wide / 2.0, ..front } } else { front };
    if let What::Plug(plug) = what {
        if let Some(own) = plug.nose.and_then(|n| hollow(part, out, across, up, most, b, &n)) {
            middle = own;
        } else if let Some(high) = plug.middle.filter(|_| is_level) {
            middle[1] = up_side * (fitted.half + high);
        }
    }
    let at = add(add(mul(across, middle[0]), mul(up, middle[1])), mul(out, most));
    Some(Want { footprint: part.footprint, name: part.name.clone(), what, at, out, across, up, front, deep: most - least, is_guess: part.is_guess })
}

/// Which way a socket looks. `None` if it lies in the middle of the board and looks at other parts.
fn sideways(fitted: &Fitted, part: &PartBody, f: &Footprint, is_side: bool, is_usual: bool) -> Option<P> {
    let above: P = [0.0, 0.0, if Fitted::is_behind(f) { -1.0 } else { 1.0 }];
    let turn = f.transform.rotate.0.to_radians();
    let (sin, cos) = turn.sin_cos();
    let ways: [P; 4] = [[cos, sin, 0.0], [-sin, cos, 0.0], [-cos, -sin, 0.0], [sin, -cos, 0.0]];
    let middle = crate::tree::middle(part.room);
    let count = f.pads.len().max(1) as f64;
    let pads = f.pads.iter().map(|p| fitted.space.at(p.position).map(f64::from)).fold([0.0; 2], |s, p| [s[0] + p[0] / count, s[1] + p[1] / count]);
    let away: P = [middle[0] - pads[0], middle[1] - pads[1], 0.0];
    let over = |way: P| {
        let front = part.tree.triangles.iter().flat_map(|t| t.corners).map(|p| dot(p, way)).fold(f64::NEG_INFINITY, f64::max);
        // Where the board ends on the way out from the middle of the part.
        let (mut far, mut last) = (0.0, -1e3);
        while far < 400.0 {
            let p = along(middle, way, far);
            if fitted.is_board([p[0], p[1]]) {
                last = far;
            } else if far > 60.0 && far - last > 60.0 {
                break;
            }
            far += 0.25;
        }
        front - dot(along(middle, way, last), way)
    };
    let points = |way: P| over(way) + dot(away, way).clamp(-3.0, 3.0);
    let best = ways.into_iter().filter(|w| over(*w) > -NEAR).max_by(|a, b| points(*a).total_cmp(&points(*b)));
    match best {
        Some(way) if is_side || is_usual || over(way) > -1.0 => Some(way),
        _ if is_side || is_usual => None,
        _ => Some(above),
    }
}

/// JST names its sockets `B2B` when the plug comes from above and `S2B` when it comes from the side.
fn jst_side(lib: &str) -> bool {
    let is_side = |w: &str| {
        let Some((pins, _)) = w.strip_prefix('S').and_then(|r| r.split_once('B')) else { return false };
        !pins.is_empty() && pins.bytes().all(|c| c.is_ascii_digit())
    };
    lib.contains("JST") && lib.split(['_', '-', ':']).any(is_side)
}

/// Whether the front is round: nothing of the part is in the corners of the box around it.
fn is_round(part: &PartBody, out: P, across: P, up: P, most: f64, middle: [f64; 2], front: &Outline) -> bool {
    if (front.wide - front.high).abs() > 0.05 * front.wide {
        return false;
    }
    let r = front.wide / 2.0;
    let is_there = |u: f64, v: f64| {
        let on = add(mul(across, middle[0] + u), mul(up, middle[1] + v));
        part.tree.first(add(on, mul(out, most + 1.0)), mul(out, -1.0), 1.2).is_some()
    };
    [(1.0, 1.0), (1.0, -1.0), (-1.0, 1.0), (-1.0, -1.0)].iter().all(|(a, b)| !is_there(a * r * 0.85, b * r * 0.85))
}

/// The middle of the hollow that a plug goes into, if the model of the socket has one of about its size.
fn hollow(part: &PartBody, out: P, across: P, up: P, most: f64, b: [f64; 4], nose: &Outline) -> Option<[f64; 2]> {
    const STEP: f64 = 0.15;
    const DEEP: f64 = 1.5;
    let count = [((b[2] - b[0]) / STEP) as usize, ((b[3] - b[1]) / STEP) as usize];
    if count.iter().any(|c| !(4..=400).contains(c)) {
        return None;
    }
    let at = |i: usize, j: usize| [b[0] + (i as f64 + 0.47) * STEP, b[1] + (j as f64 + 0.47) * STEP];
    let is_deep = |i: usize, j: usize| {
        let [u, v] = at(i, j);
        let from = add(add(mul(across, u), mul(up, v)), mul(out, most + 0.5));
        part.tree.first(from, mul(out, -1.0), DEEP + 0.5).is_none()
    };
    // Open to a side of the front is not the inside of a socket, but what is beside it.
    let deep: Vec<bool> = (0..count[0] * count[1]).map(|n| is_deep(n % count[0], n / count[0])).collect();
    let mut seen = vec![false; deep.len()];
    let mut best: Option<(usize, [f64; 2])> = None;
    for start in 0..deep.len() {
        if !deep[start] || seen[start] {
            continue;
        }
        let (mut open, mut size, mut leaves) = (vec![start], 0, false);
        let mut own = NOWHERE;
        seen[start] = true;
        while let Some(n) = open.pop() {
            let (i, j) = (n % count[0], n / count[0]);
            let [u, v] = at(i, j);
            own = crate::tree::with(own, [u, v, 0.0]);
            size += 1;
            leaves |= i == 0 || j == 0 || i + 1 == count[0] || j + 1 == count[1];
            let next = [(i > 0).then(|| n - 1), (i + 1 < count[0]).then(|| n + 1), (j > 0).then(|| n - count[0]), (j + 1 < count[1]).then(|| n + count[0])];
            for m in next.into_iter().flatten().filter(|&m| deep[m]) {
                if !std::mem::replace(&mut seen[m], true) {
                    open.push(m);
                }
            }
        }
        let [wide, high, _] = sub(own[1], own[0]);
        let fits = |a: f64, b: f64| a > b - 0.6 && a < b + 3.0;
        if !leaves && fits(wide, nose.wide) && fits(high, nose.high) && best.is_none_or(|b| size > b.0) {
            best = Some((size, [(own[0][0] + own[1][0]) / 2.0, (own[0][1] + own[1][1]) / 2.0]));
        }
    }
    best.map(|b| b.1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn outlines_have_round_corners() {
        let round = Outline::new(4.0, 4.0, 2.0);
        assert_eq!(round.reach(0.0, false), 2.0);
        assert!((round.reach(1.0, false) - 3f64.sqrt()).abs() < 1e-9);
        let plug = Outline::new(8.0, 2.0, 1.0);
        assert_eq!((plug.reach(0.0, false), plug.reach(0.0, true), plug.reach(2.9, true)), (4.0, 1.0, 1.0));
        assert_eq!((round.says().english(), plug.says().english()), ("⌀ 4 mm", "8 × 2 mm"));
        assert!(jst_side("CONNECTOR_JST:JST_PH_S2B-PH-K_1X02") && !jst_side("CONNECTOR_JST:JST_PH_B2B-PH-K_1X02"));
    }
}
