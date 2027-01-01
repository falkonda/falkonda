//! By how much the supply of a chip gives way when its lines begin to work.
//!
//! Above 20 MHz the chip has to help itself: data sheets count the noise of their supply only up to there. Below about
//! 1 MHz the regulator follows. Between them the current comes from the capacitors on the board, each through the
//! inductance of its own loop.

use ecad_advice::Advisor;
use ecad_board::{Board, NetId};
use ecad_intent::Memory;
use ecad_roles::{Kind, NetKind, value};
use std::collections::BTreeMap;
use std::f64::consts::TAU;

/// Between these the capacitors have to do it, in hertz.
const RANGE: [f64; 2] = [1e6, 20e6];
/// What the inside of a memory with 16 lines takes more when it goes from rest to work in all banks at once, in
/// amperes: Micron, 4Gb DDR3L SDRAM, Rev. H 4/13, table 5, IDD7 less IDD2P0. Its DDR4 takes no more.
const INSIDE: f64 = 0.3;
/// A driver and the resistor at the other end, in ohms: 34 and 40, the strongest usual ones.
const OHMS: f64 = 74.0;

/// How a chip is fed.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Feed {
    /// By how much its supply gives way, in volts.
    pub dip: f64,
    /// Capacitors that hold it.
    pub capacitors: usize,
}

/// The supply of the lines of a memory: where most of its pins for that are.
pub fn supply(advisor: &Advisor, memory: &Memory) -> Option<NetId> {
    let pads = &advisor.roles.parts[memory.part as usize].pads;
    let of = |is_right: &dyn Fn(&str) -> bool| {
        let mut count: BTreeMap<NetId, usize> = BTreeMap::new();
        let fits = pads.iter().filter(|p| advisor.roles.kind(p.net) == NetKind::Supply && is_right(&p.function.to_uppercase()));
        fits.for_each(|p| *count.entry(p.net).or_default() += 1);
        count.into_iter().max_by_key(|&(_, n)| n).map(|(net, _)| net)
    };
    of(&|f| f.starts_with("VDDQ")).or_else(|| of(&|f| !f.contains("REF") && !f.contains("VPP") && !f.contains("VTT")))
}

/// What holds the supply of a chip that drives so many lines with so many volts.
pub fn feed(advisor: &Advisor, board: &Board, part: u32, net: NetId, lines: usize, volts: f64, is_memory: bool) -> Option<Feed> {
    let each = advisor.feeds(board, part, net).into_iter().filter_map(|(pad, nano)| {
        let farads = value::of(Kind::Capacitor, board.footprints[pad.part as usize].value())?;
        // Small ones have more of it.
        let ohms = (0.008 / (farads * 1e6).sqrt()).clamp(0.003, 0.1);
        (farads > 1e-9).then_some((ohms, nano * 1e-9, farads))
    });
    let each: Vec<(f64, f64, f64)> = each.collect();
    let step = lines as f64 * volts / 2.0 / OHMS + if is_memory { INSIDE } else { 0.0 };
    let dip = step * worst(&each)?;
    Some(Feed { dip, capacitors: each.len() })
}

/// The highest impedance of capacitors side by side, in ohms. Each has a resistance, an inductance and a value.
fn worst(all: &[(f64, f64, f64)]) -> Option<f64> {
    const STEPS: i32 = 60;
    let at = |i: i32| RANGE[0] * (RANGE[1] / RANGE[0]).powf(f64::from(i) / f64::from(STEPS));
    let ohms = |hertz: f64| {
        let w = TAU * hertz;
        let (re, im) = all.iter().fold((0.0, 0.0), |(re, im), &(r, l, c)| {
            let x = w * l - 1.0 / (w * c);
            let square = r * r + x * x;
            (re + r / square, im - x / square)
        });
        1.0 / f64::hypot(re, im)
    };
    (!all.is_empty()).then(|| (0..=STEPS).map(|i| ohms(at(i))).fold(0.0, f64::max))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn more_capacitors_hold_it_better() {
        // At 1 MHz 1 uF has 0.159 ohms, and 1 nH takes 0.006 of it back.
        let one = worst(&[(0.008, 1e-9, 1e-6)]).unwrap();
        assert!((one - 0.153).abs() < 0.001, "{one}");
        // Of 10 uF the inductance counts: 0.126 ohms at 20 MHz, less 0.001.
        let large = worst(&[(0.003, 1e-9, 1e-5)]).unwrap();
        assert!((large - 0.125).abs() < 0.001, "{large}");
        let ten = worst(&[(0.008, 1e-9, 1e-6); 10]).unwrap();
        assert!((ten * 10.0 - one).abs() < 1e-9);
        assert_eq!(worst(&[]), None);
    }
}
