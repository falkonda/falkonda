//! The test gun of the standard for static discharge, IEC 61000-4-2, as a circuit.
//!
//! The standard draws 150 pF behind 330 Ω, and then asks for a current that this alone can't make: a first
//! peak within a nanosecond, which comes from the metal of the gun itself, and a slower second one. So two
//! ways lead to the tip here, one for each. Their figures are fitted to the curve that the standard gives.

use std::fmt::Write;

/// The body: 150 pF, 330 Ω, and the coil of the way back.
const BODY: [f64; 3] = [150e-12, 330.0, 2.475e-6];
/// The tip.
const TIP: [f64; 3] = [9.02e-12, 211.0, 142e-9];
/// How long the switch in the gun takes to close, in seconds.
const CLOSES: f64 = 0.34e-9;
/// When it does.
pub(crate) const STARTS: f64 = 1e-9;

/// Writes the gun with its tip at a node, at so many volts. The current out of the tip is that through
/// `Vgun`.
pub(crate) fn write(at: &str, volts: f64, out: &mut String) {
    let _ = writeln!(out, "Vsw gsw 0 PWL(0 0 {STARTS:e} 0 {:e} {volts:e})", STARTS + CLOSES);
    for (i, [farads, ohms, henries]) in [BODY, TIP].into_iter().enumerate() {
        let _ = writeln!(
            out,
            "Cg{i} gsw ga{i} {farads:e}\nRg{i} ga{i} gb{i} {ohms}\nLg{i} gb{i} gtip {henries:e}"
        );
    }
    let _ = writeln!(out, "Vgun gtip {at} 0");
}

/// The current that the standard gives as a formula, for each kilovolt, so many seconds after its start.
pub fn standard(seconds: f64) -> f64 {
    let t = seconds * 1e9;
    if t <= 0.0 {
        return 0.0;
    }
    const N: f64 = 1.8;
    let hump = |amps: f64, rises: f64, falls: f64| {
        let k = (-rises / falls * (N * falls / rises).powf(1.0 / N)).exp();
        let part = (t / rises).powf(N);
        amps / k * part / (1.0 + part) * (-t / falls).exp()
    };
    // Given for 4 kV.
    (hump(16.6, 1.1, 2.0) + hump(9.3, 12.0, 37.0)) / 4.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shock::circuit::solve;

    /// Into the 2 Ω of the standard's target: peak, rise, and what is left after 30 and 60 ns, all
    /// within what a gun for the test must keep.
    #[test]
    fn makes_the_current_of_the_standard() {
        let mut text = "* gun\nRt t 0 2\n".to_owned();
        write("t", 4000.0, &mut text);
        let run = solve(&text, 150e-9, &[], &["vgun"]).unwrap();
        let amps = &run.amps[0];
        let at = |t: f64| {
            let i = run.times.partition_point(|x| *x < t);
            amps[i]
        };
        let top = (0..amps.len()).filter(|i| run.times[*i] < 10e-9).max_by(|a, b| amps[*a].total_cmp(&amps[*b])).unwrap();
        let peak = amps[top];
        let when = |part: f64| run.times[..top].iter().zip(amps).find(|(_, a)| **a > part * peak).unwrap().0;
        let (from, to) = (when(0.1), when(0.9));
        let is = [peak, (to - from) * 1e9, at(from + 30e-9), at(from + 60e-9)];
        println!("peak, rise, 30 ns, 60 ns: {is:.3?}");
        for (is, (wanted, allowed)) in is.iter().zip([(15.0, 0.15), (0.8, 0.25), (8.0, 0.3), (4.0, 0.3)]) {
            assert!((is / wanted - 1.0).abs() < allowed, "{is} instead of {wanted}");
        }
        // The whole curve, and the charge below it.
        let (mut ours, mut theirs, mut apart) = (0.0, 0.0, 0.0_f64);
        for i in 1..run.times.len() {
            let (t, step) = (run.times[i] - from + 0.25e-9, run.times[i] - run.times[i - 1]);
            let wanted = 4.0 * standard(t);
            ours += amps[i] * step;
            theirs += wanted * step;
            apart = apart.max((amps[i] - wanted).abs());
        }
        println!("charge {:.0} and {:.0} nC, at most {apart:.2} A apart", ours * 1e9, theirs * 1e9);
        assert!((ours / theirs - 1.0).abs() < 0.1 && apart < 2.5, "{ours} {theirs} {apart}");
    }
}
