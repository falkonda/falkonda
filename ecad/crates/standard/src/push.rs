//! Push buttons, by the sheets of C&K (PTS125, PTS645, PTS645V, KMR 2, KMS, KXT) and Omron (B3F, B3FS).

use crate::draw::{Point, mm};
use crate::plug::{Pad, Plug};

/// How the metal lies: how far apart it is across and along, with the hole or the size of the pads.
enum Metal {
    /// Four legs in holes.
    Legs { apart: Point, hole: f64, ring: Point },
    /// Four pads, from inside to outside across and along.
    Pads { across: Point, along: Point },
    /// Two pads, from inside to outside, and how wide.
    Two { across: Point, wide: f64 },
}

struct Button {
    name: String,
    about: String,
    metal: Metal,
    body: [Point; 2],
    /// The round top, nothing if it isn't round.
    knob: f64,
    /// What it has besides.
    more: Vec<Pad>,
}

fn four(name: &str, maker: &str, metal: Metal, wide: f64, knob: f64) -> Button {
    let body = [(-wide / 2.0, -wide / 2.0), (wide / 2.0, wide / 2.0)];
    let (name, about) = (name.to_owned(), format!("Push button {maker}, {wide} x {wide} mm"));
    Button { name, about, metal, body, knob, more: Vec::new() }
}

impl Button {
    fn file(self) -> (String, String) {
        let through = matches!(self.metal, Metal::Legs { .. });
        let mut pads: Vec<Pad> = Vec::new();
        let mut add = |number: &str, at: Point, size: Point, hole: Option<f64>| {
            pads.push(Pad { number: number.to_owned(), at, size, hole });
        };
        // The origin is contact 1 with legs, and the middle without.
        let mut origin = (0.0, 0.0);
        match self.metal {
            Metal::Legs { apart: (x, y), hole, ring } => {
                origin = (x / 2.0, y / 2.0);
                for (number, y) in [("1", 0.0), ("2", y)] {
                    add(number, (0.0, y), ring, Some(hole));
                    add(number, (x, y), ring, Some(hole));
                }
            }
            Metal::Pads { across, along } => {
                let size = (across.1 - across.0, along.1 - along.0);
                let (x, y) = ((across.0 + across.1) / 2.0, (along.0 + along.1) / 2.0);
                for (number, y) in [("1", -y), ("2", y)] {
                    add(number, (-x, y), size, None);
                    add(number, (x, y), size, None);
                }
            }
            Metal::Two { across, wide } => {
                let at = (across.0 + across.1) / 2.0;
                add("1", (-at, 0.0), (across.1 - across.0, wide), None);
                add("2", (at, 0.0), (across.1 - across.0, wide), None);
            }
        }
        pads.extend(self.more);
        let library = if through { "Button_Switch_THT" } else { "Button_Switch_SMD" };
        let plug = Plug {
            library,
            name: self.name,
            about: self.about,
            tags: "push button tactile switch",
            body: self.body.map(|p| (p.0 + origin.0, p.1 + origin.1)),
            pads,
            has_model: false,
            key: 0.0,
        };
        let (name, mut text) = plug.file();
        if self.knob > 0.0 {
            let end = text.rfind(')').expect("a file has an end");
            let (x, y) = (mm(origin.0), mm(origin.1));
            text.insert_str(
                end,
                &format!(
                    "\t(fp_circle\n\t\t(center {x} {y})\n\t\t(end {} {y})\n\t\t(stroke\n\t\t\t(width 0.1)\n\
                     \t\t\t(type solid)\n\t\t)\n\t\t(fill no)\n\t\t(layer \"F.Fab\")\n\t)\n",
                    mm(origin.0 + self.knob / 2.0)
                ),
            );
        }
        (name, text)
    }
}

/// With legs through the board.
pub(crate) fn legs() -> Vec<(String, String)> {
    let small = |ring: f64| Metal::Legs { apart: (6.5, 4.5), hole: 1.0, ring: (ring, ring) };
    let mut out = Vec::new();
    for high in ["", "4.3", "5", "7.3", "8", "8.5", "9.5", "13"] {
        let (end, how) = match high {
            "" => (String::new(), String::new()),
            high => (format!("_H{high}mm"), format!(", {high} mm high")),
        };
        let mut button =
            four(&format!("SW_PUSH_6mm{end}"), "of the common kind", small(2.0), 6.0, 3.5);
        button.about += &how;
        out.push(button);
    }
    for (kind, high) in [("100", "4.3"), ("102", "5"), ("106", "7"), ("107", "9.5")] {
        let name = format!("SW_TH_Tactile_Omron_B3F-{kind}x");
        let mut button = four(&name, &format!("Omron B3F-{kind}x"), small(1.7), 6.0, 3.5);
        button.about += &format!(", {high} mm high");
        out.push(button);
    }
    let large = Metal::Legs { apart: (12.5, 5.0), hole: 1.3, ring: (3.0, 2.0) };
    out.push(four("SW_PUSH-12mm", "of the common kind", large, 12.0, 7.0));
    out.into_iter().map(Button::file).chain(sideways()).collect()
}

/// Pushed from the side, C&K PTS645V. How far the button stands out of the front legs is in its name.
fn sideways() -> Vec<(String, String)> {
    let kinds = [("31", 3.15), ("39", 3.85), ("58", 5.85), ("83", 8.35)];
    let draw = |(kind, long): (&str, f64)| {
        let leg = |number: &str, x: f64| Pad {
            number: number.to_owned(),
            at: (x, 0.0),
            size: (1.7, 1.7),
            hole: Some(1.0),
        };
        // The two feet are 7 mm apart, 2.55 mm behind the legs.
        let foot = |x: f64| Pad {
            number: String::new(),
            at: (x, 2.55),
            size: (2.1, 2.1),
            hole: Some(1.3),
        };
        Plug {
            library: "Button_Switch_THT",
            name: format!("SW_Tactile_SPST_Angled_PTS645Vx{kind}-2LFS"),
            about: format!(
                "Push button from the side, C&K PTS645V, {long} mm from the legs to its front"
            ),
            tags: "push button tactile switch angled",
            body: [(-1.5, -long), (6.0, 4.05)],
            pads: vec![leg("1", 0.0), leg("2", 4.5), foot(-1.25), foot(5.75)],
            has_model: false,
            key: 0.0,
        }
        .file()
    };
    // Soldered from below, so no paste on the feet.
    let dry = |(name, text): (String, String)| (name, text.replace(" \"F.Paste\"", ""));
    kinds.into_iter().map(draw).map(dry).collect()
}

/// With pads on the board.
pub(crate) fn pads() -> Vec<(String, String)> {
    let mut out = Vec::new();
    for (kind, high) in [("43", 4.3), ("73", 7.3), ("85", 8.5)] {
        for has_pegs in [false, true] {
            // The middles are 14.3 and 5 mm apart, each pad 2 by 1.5 mm.
            let metal = half([12.3, 16.3], [3.5, 6.5]);
            let pegs = if has_pegs { "P" } else { "" };
            let name = format!("SW_Push_1P1T_NO_CK_PTS125Sx{kind}{pegs}SMTR");
            let mut button = four(&name, "C&K PTS125", metal, 12.0, 7.0);
            button.about += &format!(", {high} mm high");
            if has_pegs {
                button.about += ", with pegs";
                button.more = [-4.5, 4.5].map(|y| Pad::boss((0.0, y), 2.0)).into();
            }
            out.push(button);
        }
    }
    let name = "SW_SPST_PTS645Sx43SMTR92";
    out.push(four(name, "C&K PTS645", half([6.4, 9.5], [3.2, 5.8]), 6.0, 3.5));
    for (kind, high) in [("100", 3.1), ("101", 4.3), ("105", 7.3)] {
        let name = format!("SW_SPST_Omron_B3FS-{kind}xP");
        let metal = half([6.4, 9.6], [3.1, 5.9]);
        let mut button = four(&name, &format!("Omron B3FS-{kind}x"), metal, 6.0, 3.0);
        button.about += &format!(", {high} mm high");
        out.push(button);
    }
    // KMR 2, from above, and KMS, from the side. The shield begins 2.45 mm from the far end of the pads.
    let shield = || Pad {
        number: "SH".to_owned(),
        at: (0.0, 1.3 - 2.45 - 0.275),
        size: (1.7, 0.55),
        hole: None,
    };
    let pegs = [-0.975, 0.975].map(|x| Pad::boss((x, 0.75), 0.9));
    let mut tiny = |name: &str, kind: &str, front: f64, more: Vec<Pad>| {
        out.push(Button {
            name: name.to_owned(),
            about: format!("Push button C&K {kind}, 4.2 x {} mm", mm(1.4 + front)),
            metal: half([3.2, 5.0], [0.6, 2.6]),
            body: [(-2.1, -1.4), (2.1, front)],
            knob: 0.0,
            more,
        });
    };
    tiny("SW_Push_1P1T_NO_CK_KMR2", "KMR 2", 1.4, Vec::new());
    tiny("SW_Push_1P1T-SH_NO_CK_KMR2xxG", "KMR 2 with shield", 1.4, vec![shield()]);
    tiny("SW_SPST_CK_KMS2xxG", "KMS from the side, with shield", 2.15, vec![shield()]);
    let [a, b] = pegs;
    tiny("SW_SPST_CK_KMS2xxGP", "KMS from the side, with pegs", 2.15, vec![shield(), a, b]);
    out.push(Button {
        name: "SW_SPST_CK_KXT3".to_owned(),
        about: "Push button C&K KXT 3, 3 x 2 mm, 0.6 mm high".to_owned(),
        metal: Metal::Two { across: (1.3, 1.9), wide: 1.5 },
        body: [(-1.5, -1.0), (1.5, 1.0)],
        knob: 0.0,
        more: Vec::new(),
    });
    out.into_iter().map(Button::file).collect()
}

/// Pads by how far apart they are inside and outside.
fn half(across: [f64; 2], along: [f64; 2]) -> Metal {
    let [across, along] = [across, along].map(|v| (v[0] / 2.0, v[1] / 2.0));
    Metal::Pads { across, along }
}
