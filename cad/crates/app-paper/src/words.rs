//! Numbers the way people write them.

/// A number with no more than `n` decimals and none that say nothing. What lies in the middle but for the last bits is rounded up.
pub(crate) fn num(v: f64, n: u32) -> String {
    if !v.is_finite() { return "?".into(); }
    // nobody reads three hundred figures
    if v.abs() >= 1e12 { return format!("{v:.3e}"); }
    let k = 10f64.powi(n as i32);
    let x = ((v * k).abs() + 1e-6).round() / k;
    if x == 0.0 { "0".into() } else { (x * v.signum()).to_string() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_short() {
        for (v, n, s) in [(5.0, 2, "5"), (5.004, 2, "5"), (5.005, 2, "5.01"), (-0.0004, 3, "0"), (2.675, 2, "2.68"), (-2.5, 0, "-3"), (12.499_999_999_9, 0, "13"), (1e6, 3, "1000000"), (0.1 + 0.2, 6, "0.3")] { assert_eq!(num(v, n), s); }
        assert_eq!((num(f64::NAN, 2), num(-1e300, 3)), ("?".into(), "-1.000e300".into()));
    }
}
