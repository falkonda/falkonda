//! A coil or transformer as a footprint file of KiCad.
//!
//! Its copper is drawn as lines and arcs, the joints between layers are pads with a letter, and all pads are named as one net
//! tie: a coil joins two nets, and that is meant. An area keeps other copper away on all layers.

use crate::{Coil, Form, Piece, Transformer, draw};
use std::fmt::Write;

/// Six digits are nanometres. KiCad counts downwards.
fn at([x, y]: [f64; 2]) -> String {
    format!("{} {}", mm(x), mm(-y))
}

fn mm(v: f64) -> String {
    let text = format!("{v:.6}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" { "0".to_owned() } else { text.to_owned() }
}

fn layer(i: usize, count: usize) -> String {
    match i {
        0 => "F.Cu".into(),
        i if i + 1 == count => "B.Cu".into(),
        i => format!("In{i}.Cu"),
    }
}

/// Around everything, for parts.
const ROOM: f64 = 0.25;
/// What [`Coil::words`] of a coil is kept under in its footprint.
pub const KEPT: &str = "Coil";

struct Page {
    text: String,
    bounds: [[f64; 2]; 2],
    /// Around its copper, if other parts may stand in its middle.
    ring: Option<[Vec<[f64; 2]>; 2]>,
}

impl Page {
    fn new(name: &str, about: &str, ties: &str, bounds: [[f64; 2]; 2], kept: &str, inside: bool) -> Page {
        let [low, high] = bounds;
        let middle = 0.5 * (low[0] + high[0]);
        let mut text = format!(
            "(footprint \"{name}\" (version 20240108) (generator \"ecad\") (generator_version \"8.0\") (layer \"F.Cu\")\n\
             (descr \"{about}\") (tags \"coil inductor winding\")\n"
        );
        for (what, y, size, layer) in [("\"Reference\" \"L**\"", if inside { 0.5 * (low[1] + high[1]) } else { high[1] + 1.0 }, 1.0, "F.SilkS"), (&format!("\"Value\" \"{name}\""), low[1] - 1.0, 1.0, "F.Fab")] {
            let _ = writeln!(text, "(property {what} (at {} 0) (layer \"{layer}\") (effects (font (size {size} {size}) (thickness 0.15))))", at([middle, y]));
        }
        if !kept.is_empty() {
            let _ = writeln!(text, "(property \"{KEPT}\" \"{kept}\" (at 0 0 0) (layer \"F.Fab\") (hide yes) (effects (font (size 1 1) (thickness 0.15))))");
        }
        let _ = writeln!(text, "(attr exclude_from_pos_files exclude_from_bom)\n(net_tie_pad_groups {ties})");
        Page { text, bounds, ring: None }
    }

    fn rectangle(&mut self, [low, high]: [[f64; 2]; 2], width: f64, layer: &str) {
        let _ = writeln!(self.text, "(fp_rect (start {}) (end {}) (stroke (width {width}) (type solid)) (fill none) (layer \"{layer}\"))", at(low), at(high));
    }

    /// The copper of one winding, with the names of its pads and of what joins its layers. Without a name there, KiCad finds
    /// the joints shorted to the tracks that they belong to.
    fn winding(&mut self, coil: &Coil, names: [&str; 3]) -> Option<()> {
        let drawing = draw(coil)?;
        let count = coil.stack.layers();
        for p in &drawing.pieces {
            let (shape, width) = (layer(p.layer(), count), mm(p.width()));
            let end = format!("(stroke (width {width}) (type solid)) (layer \"{shape}\"))");
            let _ = match *p {
                Piece::Line { ends: [a, b], .. } => writeln!(self.text, "(fp_line (start {}) (end {}) {end}", at(a), at(b)),
                Piece::Arc { points: [a, m, b], .. } => writeln!(self.text, "(fp_arc (start {}) (mid {}) (end {}) {end}", at(a), at(m), at(b)),
            };
        }
        for h in &drawing.holes {
            let number = names[h.pad.map_or(2, |p| usize::from(p - 1))];
            // Solder mask covers the joints, and leaves the pads free for a probe or a wire.
            let mask = if h.pad.is_some() { " \"*.Mask\"" } else { "" };
            let _ = writeln!(
                self.text,
                "(pad \"{number}\" thru_hole circle (at {}) (size {size} {size}) (drill {}) (layers \"*.Cu\"{mask}) (remove_unused_layers no))",
                at(h.at),
                mm(h.drill),
                size = mm(h.size)
            );
        }
        Some(())
    }

    /// Nothing else of copper belongs within these points.
    fn keep_out(&mut self, points: &[[f64; 2]]) {
        let all: Vec<String> = points.iter().map(|p| format!("(xy {})", at(*p))).collect();
        let _ = writeln!(
            self.text,
            "(zone (net 0) (net_name \"\") (layers \"*.Cu\") (name \"coil\") (hatch edge 0.5) (connect_pads (clearance 0)) (min_thickness 0.25) (filled_areas_thickness no)\n\
             (keepout (tracks not_allowed) (vias not_allowed) (pads allowed) (copperpour not_allowed) (footprints allowed))\n\
             (fill (thermal_gap 0.5) (thermal_bridge_width 0.5))\n(polygon (pts {})))",
            all.join(" ")
        );
    }

    fn polygon(&mut self, points: &[[f64; 2]], width: f64, layer: &str) {
        let all: Vec<String> = points.iter().map(|p| format!("(xy {})", at(*p))).collect();
        let _ = writeln!(self.text, "(fp_poly (pts {}) (stroke (width {width}) (type solid)) (fill none) (layer \"{layer}\"))", all.join(" "));
    }

    fn write(mut self) -> String {
        let [low, high] = self.bounds;
        let around = [[low[0] - ROOM, low[1] - ROOM], [high[0] + ROOM, high[1] + ROOM]];
        for layer in ["F.CrtYd", "B.CrtYd"] {
            match self.ring.take() {
                Some([outer, inner]) => {
                    self.polygon(&outer, 0.05, layer);
                    self.polygon(&inner, 0.05, layer);
                    self.ring = Some([outer, inner]);
                }
                None => self.rectangle(around, 0.05, layer),
            }
        }
        self.rectangle(self.bounds, 0.1, "F.Fab");
        self.text.push_str(")\n");
        self.text
    }
}

impl Coil {
    /// A name for its file, such as `Coil_Round_20x20mm_2x15`.
    pub fn name(&self) -> String {
        let [a, b] = self.form.size();
        let kind = match &self.form {
            Form::Round(_) => "Round",
            Form::Sides(p) if p.len() == 4 => "Square",
            Form::Sides(_) => "Edge",
        };
        let short = |v: f64| mm((v * 100.0).round() / 100.0);
        format!("Coil_{kind}_{}x{}mm_{}x{}_W{}mm", short(a), short(b), self.on_layers(), self.turns, short(self.width))
    }

    /// The footprint as a file. `about` describes it in a sentence.
    pub fn footprint(&self, name: &str, about: &str) -> Option<String> {
        let drawing = draw(self)?;
        let mut page = Page::new(name, about, "\"1, 2, J\"", drawing.bounds(), &self.words(), self.inside);
        page.winding(self, ["1", "2", "J"])?;
        page.keep_out(&self.kept_free()?);
        page.ring = self.taken();
        Some(page.write())
    }

    /// The room it takes from other parts, where they may stand in its middle.
    fn taken(&self) -> Option<[Vec<[f64; 2]>; 2]> {
        let deep = self.turns as f64 * self.pitch() + self.hole[0].max(self.beyond() + self.hole[0]) + ROOM;
        let turned = |all: Vec<[f64; 2]>| if self.turned { all.iter().map(|p| [-p[0], -p[1]]).collect() } else { all };
        match &self.form {
            Form::Sides(points) if self.inside => {
                let inner = crate::draw::Sides::new(points, deep, 0.0).turn(0.0)?;
                (crate::draw::area(&inner) > 4.0).then(|| [turned(points.clone()), turned(inner)])
            }
            _ => None,
        }
    }

    /// The area of the turns, without the strip where the pads are. Around an open middle, if the pads are there.
    fn kept_free(&self) -> Option<Vec<[f64; 2]>> {
        let strip = self.hole[0] + self.gap + self.reach;
        let deep = self.turns as f64 * self.pitch() - self.gap;
        let (mut outer, inner) = match &self.form {
            Form::Round(wide) => {
                let ring = |r: f64, cut: f64| -> Vec<[f64; 2]> {
                    let all = (0..72).map(|i| f64::from(i) * std::f64::consts::TAU / 72.0).map(|a| [r * a.cos(), r * a.sin()]);
                    // The pads stand in the lower left corner.
                    let way = -std::f64::consts::FRAC_1_SQRT_2;
                    all.map(|p| {
                        let over = ((p[0] + p[1]) * way - (r - cut)).max(0.0);
                        [p[0] - over * way, p[1] - over * way]
                    })
                    .collect()
                };
                (ring(0.5 * wide, if self.inside { 0.0 } else { strip }), ring((0.5 * wide - deep - self.gap).max(0.1), 0.0))
            }
            Form::Sides(points) => {
                let whole = |inset: f64, more: f64| crate::draw::Sides::new(points, inset, more).turn(0.0);
                let first = if self.inside { 0.0 } else { strip };
                (whole(0.0, first)?, whole(deep + self.gap, (self.beyond() + 0.5 * (self.hole[0] - self.width)).max(0.0))?)
            }
        };
        if self.inside {
            // Around the outside, then back around the inside, joined by a line without width.
            let (a, b) = (outer[0], inner[0]);
            outer.push(a);
            outer.push(b);
            outer.extend(inner[1..].iter().rev());
            outer.push(b);
        }
        if self.turned {
            outer.iter_mut().for_each(|p| *p = [-p[0], -p[1]]);
        }
        Some(outer)
    }
}

impl Transformer {
    pub fn name(&self) -> String {
        let [a, b] = self.turns();
        format!("Transformer_{}_{a}to{b}", self.core.half.name.replace('/', "-"))
    }

    /// Pads 1 and 2 are the ends of the first winding, 3 and 4 those of the second. The slots are part of the edge of the board.
    pub fn footprint(&self, name: &str, about: &str) -> Option<String> {
        let drawings = [draw(&self.windings[0])?, draw(&self.windings[1])?];
        let half = [0.5 * self.core.half.a, 0.5 * self.core.half.c];
        let bounds = drawings.iter().map(crate::Drawing::bounds).fold([half.map(|v| -v), half], |[low, high], [l, h]| {
            [[low[0].min(l[0]), low[1].min(l[1])], [high[0].max(h[0]), high[1].max(h[1])]]
        });
        let mut page = Page::new(name, about, "\"1, 2, J\" \"3, 4, K\"", bounds, "", false);
        page.winding(&self.windings[0], ["1", "2", "J"])?;
        page.winding(&self.windings[1], ["3", "4", "K"])?;
        for slot in self.slots() {
            page.rectangle(slot, 0.05, "Edge.Cuts");
        }
        page.rectangle([half.map(|v| -v), half], 0.1, "F.Fab");
        // Everything between the two rows of pads.
        let strip = [0, 1].map(|i| self.windings[i].hole[0] + self.windings[i].gap);
        let (low, high) = (bounds[0][1] + strip[0], bounds[1][1] - strip[1]);
        let x = half[0];
        page.keep_out(&[[-x, low], [x, low], [x, high], [-x, high]]);
        Some(page.write())
    }
}
