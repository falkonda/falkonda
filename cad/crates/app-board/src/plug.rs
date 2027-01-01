//! What a part means for a case: where its plug goes in and how large that is, or that it shines, or is pressed.
use crate::{Body, r3};
use app_doc::case::{Board, Kind, Look, Mouth, Thing};
use ecad_board::Footprint;
use ecad_say::word;

/// A plug as its maker draws it. `up` is its middle above the board, if not that of the socket: the housing of a round power socket goes
/// higher above its opening than below it.
struct Plug { words: &'static [&'static str], say: &'static str, nose: Option<[f64; 3]>, grip: Option<[f64; 3]>, reach: f64, up: Option<f64> }

/// USB-C, the round plug and the small ones are those of the approved concept. The grips of the others are what cables
/// usually have; nothing depends on them that cannot be changed for one opening.
const PLUGS: [Plug; 13] = [
    Plug { words: &["USB_C", "USB-C", "TYPE-C", "TYPEC", "USB3.1_C"], say: "USB-C", nose: Some([8.25, 2.4, 1.2]), grip: Some([12.35, 6.5, 2.6]), reach: 0.5, up: None },
    Plug { words: &["USB_MICRO", "MICRO-USB", "MICRO_USB", "USB_MICROB", "MICROUSB"], say: word!("Micro USB"), nose: Some([6.9, 1.9, 0.5]), grip: Some([10.6, 8.5, 1.5]), reach: 0.5, up: None },
    Plug { words: &["USB_MINI", "MINI-USB", "MINI_USB", "MINIUSB"], say: word!("Mini USB"), nose: Some([6.9, 3.1, 0.5]), grip: Some([11.0, 8.5, 1.5]), reach: 0.5, up: None },
    Plug { words: &["USB_A", "USB-A", "USB3_A"], say: "USB", nose: Some([12.1, 4.6, 0.3]), grip: Some([16.0, 8.0, 1.5]), reach: 0.8, up: None },
    Plug { words: &["USB_B", "USB-B"], say: "USB-B", nose: Some([8.5, 7.8, 1.0]), grip: Some([12.5, 11.0, 1.5]), reach: 0.8, up: None },
    Plug { words: &["HDMI"], say: "HDMI", nose: Some([14.0, 4.6, 1.0]), grip: Some([21.0, 12.0, 2.0]), reach: 0.8, up: None },
    Plug { words: &["BARREL"], say: word!("Power plug"), nose: Some([5.5, 5.5, 2.75]), grip: Some([10.0, 10.0, 5.0]), reach: 1.0, up: Some(6.5) },
    Plug { words: &["JACK_3.5", "JACK_2.5", "CONNECTOR_AUDIO"], say: word!("Audio plug"), nose: Some([3.6, 3.6, 1.8]), grip: Some([8.0, 8.0, 4.0]), reach: 0.5, up: None },
    Plug { words: &["RJ45", "RJ11", "RJ12", "MAGJACK"], say: word!("Network plug"), nose: None, grip: None, reach: 0.0, up: None },
    Plug { words: &["MICROSD", "MICRO_SD", "MICRO-SD", "SD_CARD", "CONNECTOR_CARD"], say: word!("Memory card"), nose: None, grip: None, reach: 0.0, up: None },
    Plug { words: &["TERMINALBLOCK", "TERMINAL_BLOCK"], say: word!("Screw terminal"), nose: None, grip: None, reach: 0.0, up: None },
    Plug { words: &["COAXIAL", "SMA_", "BNC"], say: word!("Antenna plug"), nose: None, grip: None, reach: 0.0, up: None },
    Plug { words: &["PINHEADER", "PINSOCKET"], say: word!("Pin row"), nose: None, grip: None, reach: 0.0, up: None },
];
/// Sockets with one of these in their name look to the side.
const SIDEWAYS: [&str; 10] = ["HORIZONTAL", "RIGHTANGLE", "RIGHT_ANGLE", "RIGHT-ANGLE", "ANGLED", "SIDE", "EDGE", "RECEPTACLE", "_RA", "BARREL"];
/// Not farther than this from the edge a plug still reaches a socket.
const NEAR: f64 = 4.0;

fn has(n: &str, words: &[&str]) -> bool { words.iter().any(|w| n.contains(w)) }
/// The letters a reference begins with.
fn letters(id: &str) -> &str { &id[..id.find(|c: char| !c.is_ascii_alphabetic()).unwrap_or(id.len())] }

fn usual_name(id: &str, lib: &str) -> &'static str {
    if lib.contains("MODULE") { return word!("Module"); }
    match letters(id) { "U" | "IC" => word!("Chip"), "C" => word!("Capacitor"), "R" | "RN" | "RV" => word!("Resistor"), "L" | "FB" => word!("Coil"), "D" => word!("Diode"), "Q" => word!("Transistor"), "Y" | "X" => word!("Crystal"), "F" => word!("Fuse"), "BT" | "BAT" => word!("Battery"), "K" => word!("Relay"), "T" => word!("Transformer"), "BZ" | "LS" => word!("Speaker"), "M" => word!("Motor"), "SW" => word!("Switch"), _ => word!("Part") }
}

pub fn look(t: &mut Thing, f: &Footprint, body: &Body, b: &Board, pads: &[[f64; 2]]) {
    let lib = f.lib_id.to_uppercase();
    let kind = letters(&t.id).to_uppercase();
    t.name = usual_name(&t.id, &lib).into();
    if lib.starts_with("LED_") || kind == "LED" { (t.name, t.kind) = (word!("Light").into(), Kind::Light); return; }
    let plug = PLUGS.iter().find(|p| has(&lib, p.words));
    let side = has(&lib, &SIDEWAYS) || jst_side(&lib);
    let presses = lib.contains("BUTTON_SWITCH") && has(&lib, &["SW_PUSH", "SW_SPST", "SW_TACT", "TACTILE", "PTS", "TL3"]) && !has(&lib, &["DIP", "SLIDE", "ROCKER"]);
    if presses { t.name = word!("Button").into(); if !side { if t.above.is_some() { t.kind = Kind::Button; } return; } }
    let socket = plug.is_some() || lib.starts_with("CONNECTOR") || matches!(&kind[..], "J" | "CN" | "CON" | "P" | "USB");
    if !socket && !presses { return; }
    if !presses { t.name = plug.map_or(word!("Plug"), |p| p.say).into(); }
    let high = |b: Option<[f64; 5]>| b.map_or(0.0, |b| b[4]);
    // sockets on the lower side open the wall as well, only lower
    let under = high(t.below) > high(t.above) && f.pads.iter().all(|p| p.drill.is_none() || high(t.above) < 1.0);
    let Some(a) = (if under { t.below } else { t.above }) else { return };
    // bare contacts to press or solder something on are no plug
    if a[4] < 1.5 && plug.is_none() { return; }
    t.kind = Kind::Inner;
    let mine = |p: &[f64; 3]| if under { p[2] < -b.t - 0.05 } else { p[2] > 0.05 };
    // how far the part stands out over each edge
    let out = |l: Look| match l { Look::Front => -b.d / 2.0 - a[1], Look::Back => a[3] - b.d / 2.0, Look::Left => -b.w / 2.0 - a[0], _ => a[2] - b.w / 2.0 };
    let upright = lib.contains("VERTICAL") || !side && plug.is_none_or(|p| p.nose.is_none()) && Look::WALLS.iter().all(|l| out(*l) < -1.0);
    // near a corner two edges are close: a socket looks away from its pins
    let pins = pads.iter().fold([0.0; 2], |s, p| [s[0] + p[0] / pads.len() as f64, s[1] + p[1] / pads.len() as f64]);
    let mid = [(a[0] + a[2]) / 2.0, (a[1] + a[3]) / 2.0];
    let away = |l: Look| { let n = l.ways().1; (mid[0] - pins[0]) * n[0] + (mid[1] - pins[1]) * n[1] };
    // the wires of a terminal go in on the side that is farther from its pins, whatever edge is near
    let faces = plug.filter(|p| p.say == "Screw terminal" && !upright && pads.len() > 1).and_then(|_| { let level = (pads[0][0] - pads[1][0]).abs() > (pads[0][1] - pads[1][1]).abs(); Look::WALLS.into_iter().find(|l| (l.ways().1[1] != 0.0) == level && away(*l) > 0.3) });
    let wall = Look::WALLS.into_iter().filter(|l| out(*l) > -NEAR && faces.is_none_or(|f| f == *l)).max_by(|p, q| (out(*p) + away(*p).clamp(-3.0, 3.0)).total_cmp(&(out(*q) + away(*q).clamp(-3.0, 3.0))));
    match wall {
        Some(l) if !upright => {
            let (u, n) = l.ways();
            let far = |p: &[f64; 3]| p[0] * n[0] + p[1] * n[1];
            let front = body.points.iter().filter(|p| mine(&p.0)).map(|p| far(&p.0)).fold(f64::MIN, f64::max);
            let Some(mut q) = body.around(|p| mine(p) && far(p) > front - 0.8) else { return };
            // a sharp front says nothing about how high the opening is
            if q[5] - q[2] < 1.0 { (q[2], q[5]) = if under { (-b.t - a[4], -b.t) } else { (0.0, a[4]) }; }
            let along = |x: f64, y: f64| x * u[0].abs() + y * u[1].abs();
            let (s0, s1, z0, z1) = (along(q[0], q[1]), along(q[3], q[4]), q[2], q[5]);
            let up = plug.and_then(|p| p.up).map_or((z0 + z1) / 2.0, |u| if under { -b.t - u } else { u });
            let nose = plug.and_then(|p| p.nose).unwrap_or([r3(s1 - s0), r3(z1 - z0), 0.5]);
            t.mouth = Some(Mouth { look: l, at: r3((s0 + s1) / 2.0), up: r3(up), over: r3(out(l)), nose, grip: plug.and_then(|p| p.grip), reach: plug.map_or(0.0, |p| p.reach) });
            t.kind = Kind::Plug;
        }
        // it lies in the middle of the board and looks at other parts: nobody plugs from outside
        _ if !upright || under => {}
        _ => {
            let nose = plug.and_then(|p| p.grip).unwrap_or([r3(a[2] - a[0]), r3(a[3] - a[1]), 0.5]);
            t.mouth = Some(Mouth { look: Look::Up, at: r3(mid[0]), up: r3(mid[1]), over: a[4], nose, ..Mouth::default() });
            // the small ones for wires inside a device stay inside, everything people know as a plug comes out
            if plug.is_some_and(|p| p.nose.is_some() || matches!(p.say, "Network plug" | "Antenna plug")) { t.kind = Kind::Plug; }
        }
    }
    if !under && plug.is_some_and(|p| p.say == "Screw terminal") { t.turn = screws(body, a, pads); }
}

/// JST names its sockets `B2B` when the plug comes from above and `S2B` when it comes from the side.
fn jst_side(lib: &str) -> bool { lib.contains("JST") && lib.split(['_', '-', ':']).any(|w| w.strip_prefix('S').and_then(|r| r.strip_suffix('B').or_else(|| r.split_once('B').map(|x| x.0))).is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))) }

/// Where the screws of a terminal are: the highest metal nearest to each pin.
fn screws(body: &Body, a: [f64; 5], pads: &[[f64; 2]]) -> Vec<[f64; 2]> {
    let wide = a[2] - a[0] > a[3] - a[1];
    let pitch = (a[2] - a[0]).max(a[3] - a[1]) / pads.len().max(1) as f64;
    let metal: Vec<[f64; 3]> = body.points.iter().filter(|p| p.1 && p.0[2] > 0.45 * a[4]).map(|p| p.0).collect();
    pads.iter().map(|q| {
        let k = usize::from(!wide);
        let near: Vec<&[f64; 3]> = metal.iter().filter(|p| (p[k] - q[k]).abs() < pitch * 0.45).collect();
        let Some(top) = near.iter().map(|p| p[2]).reduce(f64::max) else { return *q };
        let b = near.iter().filter(|p| p[2] > top - 0.6).fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, p| [b[0].min(p[0]), b[1].min(p[1]), b[2].max(p[0]), b[3].max(p[1])]);
        [r3((b[0] + b[2]) / 2.0), r3((b[1] + b[3]) / 2.0)]
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn jst_says_where_its_plug_comes_from() {
        assert!(jst_side("CONNECTOR_JST:JST_PH_S2B-PH-K_1X02_P2.00MM_HORIZONTAL") && !jst_side("CONNECTOR_JST:JST_PH_B2B-PH-K_1X02"));
        assert_eq!((letters("USB1"), letters("R12"), letters("7")), ("USB", "R", ""));
    }
}
