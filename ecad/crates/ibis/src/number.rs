//! Numbers as they stand in IBIS files: `50.0pF`, `-1.2mA`, `3.3V`, `1.0e-3`, `NA`.

/// The number at the start of a word. What comes after it can be a prefix, and then a unit that says nothing new.
/// `None` for `NA` and for all that is no number.
pub fn number(word: &str) -> Option<f64> {
    let bytes = word.as_bytes();
    let digits = |from: usize| bytes[from..].iter().take_while(|b| b.is_ascii_digit()).count();
    let mut end = usize::from(matches!(bytes.first(), Some(b'+' | b'-')));
    let whole = digits(end);
    end += whole;
    let mut part = 0;
    if bytes.get(end) == Some(&b'.') {
        part = digits(end + 1);
        end += 1 + part;
    }
    if whole + part == 0 {
        return None;
    }
    if matches!(bytes.get(end), Some(b'e' | b'E')) {
        let sign = usize::from(matches!(bytes.get(end + 1), Some(b'+' | b'-')));
        let count = digits(end + 1 + sign);
        if count > 0 {
            end += 1 + sign + count;
        }
    }
    let value: f64 = word[..end].parse().ok()?;
    let rest = &word[end..];
    // Large and small letters differ: `M` is a million, `m` a thousandth.
    let by = match rest.chars().next() {
        Some('T') => 1e12,
        Some('G') => 1e9,
        Some('M') => 1e6,
        Some('k' | 'K') => 1e3,
        Some('m') => 1e-3,
        Some('u' | 'U' | 'µ' | 'μ') => 1e-6,
        Some('n' | 'N') => 1e-9,
        Some('p' | 'P') => 1e-12,
        // `F` alone is the unit.
        Some('f') => 1e-15,
        _ => 1.0,
    };
    let value = value * by;
    value.is_finite().then_some(value)
}

#[cfg(test)]
mod tests {
    use super::number;

    #[test]
    fn numbers_with_all_they_carry() {
        let near = |word: &str, known: f64| {
            let got = number(word).unwrap();
            assert!((got - known).abs() <= 1e-12 * known.abs(), "{word} {got}");
        };
        near("50.0pF", 50e-12);
        near("-1.2mA", -1.2e-3);
        near("3.3V", 3.3);
        near(".5", 0.5);
        near("5.", 5.0);
        near("1.0E-3", 1e-3);
        near("+2e3Ohm", 2e3);
        near("1.5M", 1.5e6);
        near("4F", 4.0);
        near("10e", 10.0);
        near("0.35nH", 0.35e-9);
        for word in ["NA", "na", "", "-", ".", "V", "x1"] {
            assert_eq!(number(word), None, "{word}");
        }
    }
}
