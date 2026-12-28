/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of what the scene needs of `util/string.cpp`, and the number reading and writing of the C library that it uses.

/// Splits at spaces and tabs and leaves out empty parts.
pub fn string_split(str: &str) -> impl Iterator<Item = &str> {
    str.split(['\t', ' ']).filter(|t| !t.is_empty())
}

pub fn string_iequals(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
}

fn skip_space(s: &str) -> &str {
    s.trim_start_matches([' ', '\t', '\n', '\x0b', '\x0c', '\r'])
}

/// `atof` of the C library in the "C" locale: reads as far as it is a number, 0 if there is none.
pub fn atof(s: &str) -> f64 {
    let s = skip_space(s);
    let bytes = s.as_bytes();
    let digits = |mut i: usize| {
        while bytes.get(i).is_some_and(u8::is_ascii_digit) {
            i += 1;
        }
        i
    };
    let start = usize::from(matches!(bytes.first(), Some(b'+' | b'-')));
    let sign = if bytes.first() == Some(&b'-') { -1.0 } else { 1.0 };

    let word = |w: &str| s[start..].get(..w.len()).is_some_and(|t| t.eq_ignore_ascii_case(w));
    if word("inf") {
        return sign * f64::INFINITY;
    }
    if word("nan") {
        return sign * f64::NAN;
    }
    if word("0x") {
        if let Some(value) = hex_float(&bytes[start + 2..]) {
            return sign * value;
        }
    }

    let whole = digits(start);
    let mut end = whole;
    if bytes.get(end) == Some(&b'.') {
        end = digits(end + 1);
        if end == start + 1 {
            return 0.0; /* Only a point. */
        }
    }
    if end == start {
        return 0.0;
    }
    if matches!(bytes.get(end), Some(b'e' | b'E')) {
        let first = end + 1 + usize::from(matches!(bytes.get(end + 1), Some(b'+' | b'-')));
        let last = digits(first);
        if last > first {
            end = last;
        }
    }
    s[..end].parse().unwrap_or(0.0)
}

/// `0x1.8p3`, after the `0x`. Up to 53 bits, which is all that is written by `%a`; more are cut off.
fn hex_float(bytes: &[u8]) -> Option<f64> {
    let mut value = 0u64;
    let mut exponent = 0i32;
    let mut point = false;
    let mut any = false;
    let mut i = 0;
    while let Some(&b) = bytes.get(i) {
        if b == b'.' && !point {
            point = true;
        } else if let Some(digit) = (b as char).to_digit(16) {
            any = true;
            if value >> 49 == 0 {
                value = value << 4 | digit as u64;
                exponent -= 4 * i32::from(point);
            } else {
                exponent += 4 * i32::from(!point);
            }
        } else {
            break;
        }
        i += 1;
    }
    if !any {
        return None;
    }
    if matches!(bytes.get(i), Some(b'p' | b'P')) {
        let text = std::str::from_utf8(&bytes[i + 1..]).unwrap_or("");
        exponent = exponent.saturating_add(atoi(text));
    }
    /* In two steps, so that a result near the smallest numbers does not vanish on the way. */
    let half = exponent.clamp(-2200, 2200) / 2;
    Some(value as f64 * 2f64.powi(half) * 2f64.powi(exponent.clamp(-2200, 2200) - half))
}

/// `strtol(.., 10)`: reads as far as it is a whole number, 0 if there is none, and stops at the largest and smallest.
fn strtol(s: &str) -> i64 {
    let s = skip_space(s);
    let (negative, s) = match s.as_bytes().first() {
        Some(b'-') => (true, &s[1..]),
        Some(b'+') => (false, &s[1..]),
        _ => (false, s),
    };
    let mut value = 0i64;
    for b in s.bytes().take_while(u8::is_ascii_digit) {
        let digit = (b - b'0') as i64;
        value = value.saturating_mul(10);
        value = if negative { value.saturating_sub(digit) } else { value.saturating_add(digit) };
    }
    value
}

/// `atoi` of glibc: the lower 32 bits of `strtol`.
pub fn atoi(s: &str) -> i32 {
    strtol(s) as i32
}

/// `strtoull(.., 10)`. A minus sign turns the number around in 64 bits.
pub fn strtoull(s: &str) -> u64 {
    let s = skip_space(s);
    let (negative, s) = match s.as_bytes().first() {
        Some(b'-') => (true, &s[1..]),
        Some(b'+') => (false, &s[1..]),
        _ => (false, s),
    };
    let mut value = 0u64;
    for b in s.bytes().take_while(u8::is_ascii_digit) {
        match value.checked_mul(10).and_then(|v| v.checked_add((b - b'0') as u64)) {
            Some(v) => value = v,
            None => return u64::MAX,
        }
    }
    if negative { value.wrapping_neg() } else { value }
}

/// `printf("%.{precision}g")`
pub fn format_g(value: f64, precision: usize) -> String {
    if value.is_nan() {
        return if value.is_sign_negative() { "-nan" } else { "nan" }.to_string();
    }
    if value.is_infinite() {
        return if value < 0.0 { "-inf" } else { "inf" }.to_string();
    }
    let precision = precision.max(1);
    let text = format!("{:.*e}", precision - 1, value);
    let (digits, exponent) = text.split_once('e').expect("written with e");
    let exponent: i32 = exponent.parse().expect("a whole number");
    let trim = |s: &str| {
        if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s.to_string() }
    };
    if exponent < -4 || exponent >= precision as i32 {
        let sign = if exponent < 0 { '-' } else { '+' };
        format!("{}e{sign}{:02}", trim(digits), exponent.abs())
    } else {
        trim(&format!("{:.*}", (precision as i32 - 1 - exponent) as usize, value))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_numbers_like_c() {
        /* Checked with printf("%.17g", atof(..)) of glibc. */
        for (text, value) in [
            ("1", 1.0),
            (" \t+2.5e-3xyz", 0.0025),
            ("-.5", -0.5),
            ("5.", 5.0),
            (".", 0.0),
            ("-", 0.0),
            ("", 0.0),
            ("1e", 1.0),
            ("1e+", 1.0),
            ("1e5e5", 100000.0),
            ("0x10", 16.0),
            ("0x1.8p3", 12.0),
            ("0xg", 0.0),
            ("1,5", 1.0),
            ("-inf", f64::NEG_INFINITY),
            ("1e400", f64::INFINITY),
        ] {
            assert_eq!(atof(text), value, "{text}");
        }
        assert!(atof("nan").is_nan());
        assert_eq!(atof("-0").to_bits(), (-0f64).to_bits());
        assert_eq!(atoi("  -12abc"), -12);
        assert_eq!(atoi("4294967297"), 1);
        assert_eq!(atoi("99999999999999999999"), -1);
        assert_eq!(atoi("true"), 0);
        assert_eq!(strtoull("18446744073709551615"), u64::MAX);
        assert_eq!(strtoull("-1"), u64::MAX);
    }

    #[test]
    fn writes_numbers_like_c() {
        for (value, precision, text) in [
            (0.0, 6, "0"),
            (1.0, 6, "1"),
            (0.1, 6, "0.1"),
            (0.1f32 as f64, 17, "0.10000000149011612"),
            (1234567.0, 6, "1.23457e+06"),
            (0.0001, 6, "0.0001"),
            (0.00001234, 6, "1.234e-05"),
            (999999.5, 6, "1e+06"),
            (-2.5, 6, "-2.5"),
        ] {
            assert_eq!(format_g(value, precision), text);
        }
    }
}
