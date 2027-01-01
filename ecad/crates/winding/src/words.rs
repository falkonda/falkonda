//! A coil as a line of words, kept in its footprint, so that it can be changed again.

use crate::{Coil, Form, Stack};
use ecad_fields::Ferrite;
use std::fmt::Write;

fn short(v: f64) -> String {
    let text = format!("{v:.4}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

fn list(all: &[f64]) -> String {
    all.iter().map(|v| short(*v)).collect::<Vec<_>>().join(" ")
}

impl Coil {
    /// Such as `round 20; turns 15; width 0.36; gap 0.15; layers 0 1; hole 0.6 0.3`.
    pub fn words(&self) -> String {
        let mut out = match &self.form {
            Form::Round(wide) => format!("round {}", short(*wide)),
            Form::Sides(points) => format!("sides {}", list(&points.concat())),
        };
        let layers: Vec<String> = self.layers.iter().map(|on| on.iter().map(usize::to_string).collect::<Vec<_>>().join("+")).collect();
        let _ = write!(out, "; turns {}; width {}; gap {}; layers {}; hole {}", self.turns, short(self.width), short(self.gap), layers.join(" "), list(&self.hole));
        if let Some(bridge) = self.bridge {
            let _ = write!(out, "; bridge {bridge}");
        }
        if self.inside {
            out.push_str("; inside");
        }
        if self.reach > 0.0 {
            let _ = write!(out, "; reach {}", short(self.reach));
        }
        if self.turned {
            out.push_str("; turned");
        }
        if let Some(s) = self.sheet {
            let _ = write!(out, "; sheet {}", list(&[s.height, s.thickness, s.permeability]));
        }
        out
    }

    /// Reads [`Coil::words`] again. The layers are those of the board it lies on.
    pub fn of_words(words: &str, stack: &Stack) -> Option<Coil> {
        let mut coil = Coil {
            form: Form::Round(0.0),
            turns: 0,
            width: 0.0,
            gap: 0.0,
            layers: Vec::new(),
            bridge: None,
            inside: false,
            reach: 0.0,
            turned: false,
            hole: [0.6, 0.3],
            stack: stack.clone(),
            sheet: None,
        };
        for part in words.split(';') {
            let (name, rest) = part.trim().split_once(' ').unwrap_or((part.trim(), ""));
            let numbers = || rest.split_whitespace().map(|v| v.parse::<f64>().ok().filter(|v| v.is_finite())).collect::<Option<Vec<f64>>>();
            match name {
                "round" => coil.form = Form::Round(*numbers()?.first()?),
                "sides" => coil.form = Form::Sides(numbers()?.chunks_exact(2).map(|p| [p[0], p[1]]).collect()),
                "turns" => coil.turns = rest.parse().ok()?,
                "width" => coil.width = *numbers()?.first()?,
                "gap" => coil.gap = *numbers()?.first()?,
                "layers" => coil.layers = rest.split_whitespace().map(|on| on.split('+').map(|l| l.parse().ok()).collect()).collect::<Option<_>>()?,
                "hole" => coil.hole = numbers()?.try_into().ok()?,
                "bridge" => coil.bridge = Some(rest.parse().ok()?),
                "inside" => coil.inside = true,
                "reach" => coil.reach = *numbers()?.first()?,
                "turned" => coil.turned = true,
                "sheet" => {
                    let [height, thickness, permeability] = numbers()?.try_into().ok()?;
                    coil.sheet = Some(Ferrite { height, thickness, permeability });
                }
                _ => {}
            }
        }
        let fits = coil.layers.iter().flatten().chain(&coil.bridge).all(|l| *l < stack.layers());
        let sound = coil.turns > 0 && coil.turns <= 500 && coil.width > 0.0 && coil.gap > 0.0 && !coil.layers.is_empty() && coil.layers.iter().all(|l| !l.is_empty()) && coil.hole[0] > 0.0;
        let shape = match &coil.form {
            Form::Round(wide) => *wide > 0.0,
            Form::Sides(points) => points.len() >= 3,
        };
        (fits && sound && shape).then_some(coil)
    }
}
