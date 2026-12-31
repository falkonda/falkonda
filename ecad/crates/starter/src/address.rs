//! The addresses of chips on I²C. The models of the simulation are asked for them, with their pins held as on the
//! board, so that both always agree.

use crate::circuit::Circuit;
use ecad_chips::{Act, Model};

/// A chip that the simulation knows, and the nets of its pins in the order of the model.
pub struct Known {
    pub model: &'static Model,
    pub nets: Vec<Option<usize>>,
}

/// The model of a part, if the simulation has one. Its pins are known by their names, those of a plug for a small
/// board by the names of its nets or by their order.
pub fn known(c: &Circuit, reference: &str) -> Option<Known> {
    let pins = c.of(reference);
    ecad_chips::all_of(&c.names(reference)).into_iter().find_map(|model| {
        let of_net = |net: usize| model.pin(c.name(net));
        let has_names = pins.iter().any(|(_, p)| model.pin(&p.name).is_some());
        let has_lines = (0..model.needs).all(|k| pins.iter().any(|(n, _)| of_net(*n) == Some(k)));
        let mut nets = vec![None; model.pins.len()];
        for (net, p) in pins {
            let number = p.pin.parse().ok();
            let by_number = || (0..nets.len()).find(|k| number.is_some() && model.number(*k, pins.len()) == number);
            let by_net = || of_net(*net).filter(|k| *k < model.needs && has_lines);
            let pin = if has_names { model.pin(&p.name) } else { by_net().or_else(by_number) };
            if let Some(k) = pin {
                nets[k] = nets[k].or(Some(*net));
            }
        }
        nets[..model.needs].iter().all(Option::is_some).then_some(Known { model, nets })
    })
}

impl Known {
    /// The model with power and with its pins as they are on the board.
    pub fn wake(&self, c: &Circuit, reference: &str) -> Box<dyn Act> {
        let mut act = (self.model.make)(&c.names(reference));
        let mut out = Vec::new();
        let is_used = |n: usize| c.nets.all[n].nodes.len() > 1 || c.level(n).is_some();
        let nets: Vec<Option<usize>> = self.nets.iter().map(|n| n.filter(|n| is_used(*n))).collect();
        act.wires(&nets.iter().map(Option::is_some).collect::<Vec<_>>());
        act.power(0.0, true, &mut out);
        for (k, net) in nets.iter().enumerate() {
            let tie = self.model.ties.iter().find(|t| t.pin == k).map(|t| t.up < t.down);
            // What the program drives rests as it will: no reset, nobody selected, and buses let go.
            let is_high = k < 2 || ["RES", "RST", "CS"].iter().any(|w| self.model.pins[k].contains(w));
            match (net, tie) {
                (Some(net), _) => act.edge(0.0, k, c.level(*net).or(tie).unwrap_or(is_high), &mut out),
                (None, Some(tie)) => act.edge(0.0, k, tie, &mut out),
                (None, None) => {}
            }
        }
        for _ in 0..100 {
            let due = act.due();
            if due > 1.0 {
                break;
            }
            act.wake(due, &mut out);
        }
        act
    }

    /// Its data and its clock if it is on I²C, and its address.
    pub fn on_i2c(&self, c: &Circuit, reference: &str) -> Option<(usize, usize, u8)> {
        let is = |k: usize, word: &str| self.model.pins.get(k).is_some_and(|p| p.split('|').any(|w| w.starts_with(word)));
        if !is(0, "SDA") || !is(1, "SCL") {
            return None;
        }
        let address = self.wake(c, reference).addresses().first().copied()?;
        Some((self.nets[0]?, self.nets[1]?, address))
    }
}
