//! Takes away what has no effect: cells with a fixed output, cells that only hand on, and all that leads to no pin.

use crate::design::*;

/// What is left of a design. Its nets keep their numbers.
#[derive(Clone, Debug)]
pub struct Simple {
    pub design: Design,
    /// The net that each net is the same as.
    same: Vec<Net>,
}

impl Simple {
    /// The net that stands for this one.
    pub fn of(&self, mut net: Net) -> Net {
        while self.same[net as usize] != net {
            net = self.same[net as usize];
        }
        net
    }
}

/// Keeps what the table says while an input has one value.
fn fixed(table: u16, input: usize, is_high: bool) -> u16 {
    const ONES: [u16; 4] = [0xAAAA, 0xCCCC, 0xF0F0, 0xFF00];
    let by = 1 << input;
    if is_high {
        let own = table & ONES[input];
        own | own >> by
    } else {
        let own = table & !ONES[input];
        own | own << by
    }
}

/// The same table for inputs in another order: the input `k` of the new one was `order[k]`.
pub fn ordered(table: u16, order: [usize; 4]) -> u16 {
    (0..16usize).fold(0, |out, state| {
        let was: usize = (0..4).map(|k| (state >> k & 1) << order[k]).sum();
        out | (table >> was & 1) << state
    })
}

/// Turns the meaning of an input round.
fn turned(table: u16, input: usize) -> u16 {
    const ONES: [u16; 4] = [0xAAAA, 0xCCCC, 0xF0F0, 0xFF00];
    (table & ONES[input]) >> (1 << input) | (table & !ONES[input]) << (1 << input)
}

/// Drops inputs that are fixed, doubled or without effect, and moves the others to the front.
fn reduced(mut lut: Lut) -> (Lut, usize) {
    for k in 0..4 {
        match lut.from[k] {
            LOW => lut.table = fixed(lut.table, k, false),
            HIGH => lut.table = fixed(lut.table, k, true),
            net => {
                if let Some(first) = lut.from[..k].iter().position(|n| *n == net) {
                    // Both are the same, so states where they differ take those where they agree.
                    let (high, low) = (fixed(fixed(lut.table, k, true), first, true), fixed(fixed(lut.table, k, false), first, false));
                    const ONES: [u16; 4] = [0xAAAA, 0xCCCC, 0xF0F0, 0xFF00];
                    lut.table = high & ONES[first] | low & !ONES[first];
                }
            }
        }
    }
    let mut count = 0;
    let mut order = [0, 1, 2, 3];
    for k in 0..4 {
        if fixed(lut.table, k, true) != fixed(lut.table, k, false) {
            order.swap(count, k);
            count += 1;
        }
    }
    let from = order.map(|k| lut.from[k]);
    let mut out = Lut { from, table: ordered(lut.table, order), to: lut.to };
    out.from[count..].fill(LOW);
    (out, count)
}

/// `keep` are nets that matter also if they lead nowhere.
pub fn simplify(mut design: Design, keep: &[Net]) -> Simple {
    let count = design.nets as usize;
    // Without a driver a net is low.
    let mut same: Vec<Net> = vec![LOW; count];
    same[HIGH as usize] = HIGH;
    for net in driven(&design) {
        same[net as usize] = net;
    }
    // What an inverter turns round.
    let mut inverse: Vec<Option<Net>> = vec![None; count];
    loop {
        let mut changed = false;
        fn find(same: &mut [Net], mut net: Net) -> Net {
            while same[net as usize] != net {
                same[net as usize] = same[same[net as usize] as usize];
                net = same[net as usize];
            }
            net
        }
        let mut alias = |same: &mut Vec<Net>, net: Net, to: Net| {
            let to = find(same, to);
            // A cell that only hands on to itself holds what it had at the start.
            same[net as usize] = if to == net { LOW } else { to };
            changed = true;
        };
        design.luts.retain_mut(|lut| {
            lut.from = lut.from.map(|n| find(&mut same, n));
            for k in 0..4 {
                if let Some(other) = inverse[lut.from[k] as usize] {
                    let other = find(&mut same, other);
                    if other != lut.to {
                        lut.from[k] = other;
                        lut.table = turned(lut.table, k);
                    }
                }
            }
            let inputs;
            (*lut, inputs) = reduced(*lut);
            match (inputs, lut.table) {
                (0, table) => alias(&mut same, lut.to, if table & 1 != 0 { HIGH } else { LOW }),
                (1, 0xAAAA) => alias(&mut same, lut.to, lut.from[0]),
                (1, _) => {
                    inverse[lut.to as usize] = Some(lut.from[0]);
                    return true;
                }
                _ => return true,
            }
            false
        });
        design.carries.retain_mut(|carry| {
            let [a, b, c] = [carry.from[0], carry.from[1], carry.carry].map(|n| find(&mut same, n));
            (carry.from, carry.carry) = ([a, b], c);
            let is_fixed = |n: Net| n <= HIGH;
            if a == b || a == c {
                alias(&mut same, carry.to, a);
            } else if b == c {
                alias(&mut same, carry.to, b);
            } else if is_fixed(a) && is_fixed(b) {
                alias(&mut same, carry.to, c);
            } else if is_fixed(a) && is_fixed(c) {
                alias(&mut same, carry.to, b);
            } else if is_fixed(b) && is_fixed(c) {
                alias(&mut same, carry.to, a);
            } else {
                return true;
            }
            false
        });
        design.flips.retain_mut(|flip| {
            for net in [&mut flip.from, &mut flip.enable, &mut flip.reset, &mut flip.edge.clock] {
                *net = find(&mut same, *net);
            }
            let start = if flip.starts { HIGH } else { LOW };
            let never_clocked = flip.edge.clock <= HIGH || flip.enable == LOW && flip.how == Reset::Enabled;
            let never_reset = flip.reset == LOW || flip.sets == flip.starts;
            let holds = flip.from == start || flip.from == flip.to || flip.enable == LOW;
            let is_fixed = if flip.how == Reset::AtOnce { never_reset && (never_clocked || holds) } else { never_clocked || never_reset && holds };
            if is_fixed {
                alias(&mut same, flip.to, start);
            }
            !is_fixed
        });
        design.latches.retain_mut(|latch| {
            (latch.from, latch.open) = (find(&mut same, latch.from), find(&mut same, latch.open));
            if latch.open <= HIGH {
                let to = if latch.open == HIGH { latch.from } else { LOW };
                alias(&mut same, latch.to, to);
                return false;
            }
            true
        });
        design.products.retain_mut(|product| {
            product.a.iter_mut().chain(&mut product.b).for_each(|n| *n = find(&mut same, *n));
            let is_zero = [&product.a, &product.b].iter().any(|n| n.iter().all(|n| *n == LOW));
            if is_zero {
                product.to.iter().for_each(|n| alias(&mut same, *n, LOW));
            }
            !is_zero
        });
        design.sums.retain_mut(|sum| {
            sum.a.iter_mut().chain(&mut sum.b).for_each(|n| *n = find(&mut same, *n));
            sum.carry = find(&mut same, sum.carry);
            let is_low = |n: &[Net]| n.iter().all(|n| *n == LOW);
            let only = match (sum.carry == LOW, is_low(&sum.a), is_low(&sum.b)) {
                (true, true, _) => sum.b.clone(),
                (true, _, true) => sum.a.clone(),
                _ => return true,
            };
            for (k, to) in sum.to.iter().enumerate() {
                alias(&mut same, *to, only.get(k).copied().unwrap_or(LOW));
            }
            false
        });
        for memory in &mut design.memories {
            memory.ports.retain_mut(|port| {
                if let Some(edge) = &mut port.edge {
                    edge.clock = find(&mut same, edge.clock);
                }
                port.enable.iter_mut().chain(port.address.iter_mut().map(|a| &mut a.0)).for_each(|n| *n = find(&mut same, *n));
                port.enable.retain(|n| *n != HIGH);
                let is_off = port.enable.contains(&LOW) || port.edge.is_some_and(|e| e.clock <= HIGH);
                match &mut port.does {
                    Does::Reads { clear } => {
                        *clear = find(&mut same, *clear);
                        if is_off {
                            port.data.iter().for_each(|d| alias(&mut same, d.0, LOW));
                        }
                    }
                    Does::Writes { mask } => {
                        mask.iter_mut().chain(port.data.iter_mut().map(|d| &mut d.0)).for_each(|n| *n = find(&mut same, *n));
                    }
                }
                !is_off
            });
        }
        for clock in &mut design.clocks {
            match clock {
                Clock::Own { runs, .. } => *runs = find(&mut same, *runs),
                Clock::Loop(own) => [&mut own.reference, &mut own.runs, &mut own.bypass].into_iter().for_each(|n| *n = find(&mut same, *n)),
            }
        }
        for pad in &mut design.pads {
            (pad.out, pad.drives) = (find(&mut same, pad.out), find(&mut same, pad.drives));
        }
        if let Some((boot, which)) = &mut design.starts_again {
            which.iter_mut().chain([boot]).for_each(|n| *n = find(&mut same, *n));
        }
        if !changed {
            break;
        }
    }
    let mut simple = Simple { design, same };
    let keep: Vec<Net> = keep.iter().map(|n| simple.of(*n)).collect();
    let needed = needed(&simple.design, &keep);
    let is = |net: &Net| needed[*net as usize];
    let design = &mut simple.design;
    design.luts.retain(|l| is(&l.to));
    design.carries.retain(|c| is(&c.to));
    design.flips.retain(|f| is(&f.to));
    design.latches.retain(|l| is(&l.to));
    design.products.retain(|p| p.to.iter().any(is));
    design.sums.retain(|s| s.to.iter().any(is));
    design.memories.retain(|m| m.ports.iter().any(|p| matches!(p.does, Does::Reads { .. }) && p.data.iter().any(|d| is(&d.0))));
    design.pads.iter_mut().for_each(|p| p.level = p.level.filter(|n| is(n)));
    simple
}

/// All nets that something drives.
fn driven(design: &Design) -> Vec<Net> {
    let mut all: Vec<Net> = design.luts.iter().map(|l| l.to).collect();
    all.extend(design.carries.iter().map(|c| c.to));
    all.extend(design.flips.iter().map(|f| f.to));
    all.extend(design.latches.iter().map(|l| l.to));
    all.extend(design.products.iter().flat_map(|p| &p.to));
    all.extend(design.sums.iter().flat_map(|s| &s.to));
    let reads = design.memories.iter().flat_map(|m| &m.ports).filter(|p| matches!(p.does, Does::Reads { .. }));
    all.extend(reads.flat_map(|p| p.data.iter().map(|d| d.0)));
    for clock in &design.clocks {
        match clock {
            Clock::Own { to, .. } => all.push(*to),
            Clock::Loop(own) => {
                all.extend(own.to.iter().map(|t| t.0));
                all.extend(own.locked);
            }
        }
    }
    all.extend(design.pads.iter().filter_map(|p| p.level));
    all
}

/// Which nets lead to a pin, or to one that is kept.
fn needed(design: &Design, keep: &[Net]) -> Vec<bool> {
    // Of each net, those that it is made from.
    let mut from: Vec<Vec<Net>> = vec![Vec::new(); design.nets as usize];
    let mut put = |to: Net, nets: &[Net]| from[to as usize].extend(nets);
    design.luts.iter().for_each(|l| put(l.to, &l.from));
    design.carries.iter().for_each(|c| put(c.to, &[c.from[0], c.from[1], c.carry]));
    design.flips.iter().for_each(|f| put(f.to, &[f.from, f.enable, f.reset, f.edge.clock]));
    design.latches.iter().for_each(|l| put(l.to, &[l.from, l.open]));
    for product in &design.products {
        product.to.iter().for_each(|t| [&product.a, &product.b].into_iter().for_each(|n| put(*t, n)));
    }
    for sum in &design.sums {
        for to in &sum.to {
            put(*to, &sum.a);
            put(*to, &sum.b);
            put(*to, &[sum.carry]);
        }
    }
    for memory in &design.memories {
        let mut written = Vec::new();
        let mut read = Vec::new();
        for port in &memory.ports {
            let mut own: Vec<Net> = port.enable.iter().copied().chain(port.address.iter().map(|a| a.0)).chain(port.edge.map(|e| e.clock)).collect();
            match &port.does {
                Does::Writes { mask } => {
                    written.extend(own);
                    written.extend(mask.iter().copied().chain(port.data.iter().map(|d| d.0)));
                }
                Does::Reads { clear } => {
                    own.push(*clear);
                    read.push((port, own));
                }
            }
        }
        for (port, own) in read {
            // One of its lines takes all of them along, so that the long list stands there once.
            for (k, (to, _)) in port.data.iter().enumerate() {
                if k == 0 {
                    put(*to, &own);
                    put(*to, &written);
                } else {
                    put(*to, &[port.data[0].0]);
                }
            }
        }
    }
    for clock in &design.clocks {
        match clock {
            Clock::Own { runs, to, .. } => put(*to, &[*runs]),
            Clock::Loop(own) => own.to.iter().map(|t| t.0).chain(own.locked).for_each(|t| put(t, &[own.reference, own.runs, own.bypass])),
        }
    }
    let mut is_needed = vec![false; design.nets as usize];
    let mut next: Vec<Net> = keep.to_vec();
    next.extend(design.pads.iter().flat_map(|p| [p.out, p.drives]));
    next.extend(design.starts_again.iter().flat_map(|(b, w)| w.iter().chain([b])));
    while let Some(net) = next.pop() {
        if !std::mem::replace(&mut is_needed[net as usize], true) {
            next.extend(&from[net as usize]);
        }
    }
    is_needed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tables_with_fixed_and_doubled_inputs() {
        // Of four inputs, two are the same and one is high: a and b or c.
        let table = |f: &dyn Fn([bool; 4]) -> bool| (0..16u16).fold(0, |t, k| t | u16::from(f([0, 1, 2, 3].map(|b| k >> b & 1 != 0))) << k);
        let lut = Lut { from: [5, HIGH, 7, 5], table: table(&|v| v[0] && v[3] && v[1] || v[2]), to: 9 };
        let (out, count) = reduced(lut);
        assert_eq!(count, 2);
        assert_eq!((out.from, out.table), ([5, 7, LOW, LOW], table(&|v| v[0] || v[1])));
        // An exclusive or of a net with itself is low.
        assert_eq!(reduced(Lut { from: [5, 5, LOW, LOW], table: 0x6666, to: 9 }), (Lut { from: [LOW; 4], table: 0, to: 9 }, 0));
    }

    #[test]
    fn what_leads_nowhere_goes() {
        let mut design = Design::new();
        let input = design.net();
        let twice = design.not(input);
        let back = design.not(twice);
        let lost = design.not(back);
        let pad = |pad, level, out, drives| Pad { pad, level, against: None, out, drives, pulls_up: None, pulls_down: None, is_open: false, sinks: None };
        design.pads = vec![pad(0, Some(input), LOW, LOW), pad(1, None, back, HIGH)];
        let simple = simplify(design, &[]);
        assert!(simple.design.luts.is_empty());
        assert_eq!(simple.design.pads[1].out, input);
        assert_ne!(simple.of(lost), input);
    }
}
