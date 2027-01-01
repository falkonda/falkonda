//! Reads the list of places for the electrical test, IPC-D-356. It knows the nets and the pins of
//! the parts, which plain Gerber files don't.

use ecad_geom::{Pt, pt, round};
use std::collections::HashMap;

#[derive(Clone, PartialEq, Debug)]
pub struct Point {
    /// `None` if it is on none.
    pub net: Option<String>,
    /// Part and number of the pad. `None` for a via.
    pub pad: Option<(String, String)>,
    pub at: Pt,
    /// Counted from 1 at the front. 0 is both sides.
    pub layer: u32,
    pub has_hole: bool,
}

pub fn is_one(head: &[u8]) -> bool {
    let text = String::from_utf8_lossy(&head[..head.len().min(1 << 14)]);
    let record = |l: &str| {
        let b = l.as_bytes();
        b.len() > 42 && matches!(b[0], b'3') && b[1].is_ascii_digit() && b[2] == b'7' && b[33..].contains(&b'X')
    };
    text.lines().take(400).filter(|l| record(l)).take(2).count() > 0
        && text.lines().next().is_some_and(|l| l.starts_with(['C', 'P', '3']))
}

/// The number that begins here, with spaces in front of it.
fn number(text: &str) -> Option<(f64, &str)> {
    let end = text.find(|c: char| !matches!(c, '0'..='9' | '+' | '-' | ' ')).unwrap_or(text.len());
    // Eight columns: a sign and up to seven digits.
    let end = end.min(8);
    let digits: String = text[..end].chars().filter(|c| *c != ' ').collect();
    Some((digits.parse().ok()?, &text[end..]))
}

/// All places, or `None` if none was found.
pub fn read(data: &[u8]) -> Option<Vec<Point>> {
    let text = String::from_utf8_lossy(data);
    let mut unit = 2540.0;
    let mut names: HashMap<&str, &str> = HashMap::new();
    let mut out: Vec<Point> = Vec::new();
    for line in text.lines().filter(|l| l.is_ascii()) {
        if let Some(rest) = line.strip_prefix('P') {
            let rest = rest.trim();
            if let Some(u) = rest.strip_prefix("UNITS") {
                unit = match u.trim() {
                    "CUST 1" | "SI" => 1000.0,
                    _ => 2540.0,
                };
            } else if let Some(name) = rest.strip_prefix("NNAME") {
                // `NNAME1 LONG_NAME` stands for all that is called NNAME1.
                let cut = name.find(' ').unwrap_or(name.len());
                names.insert(&rest[..5 + cut], name[cut..].trim());
            }
            continue;
        }
        let b = line.as_bytes();
        if b.len() < 42 || b[0] != b'3' || b[2] != b'7' {
            continue;
        }
        let net = line[3..17].trim();
        let net = names.get(net).copied().unwrap_or(net);
        let (part, pin) = (line[20..26].trim(), line[27..31].trim());
        let has_hole = b[32] == b'D' || matches!(b[1], b'1' | b'6');
        let rest = &line[32..];
        let layer = rest.find('A').and_then(|a| rest.get(a + 1..a + 3)?.trim().parse().ok()).unwrap_or(0);
        let Some(x) = rest.find('X') else { continue };
        let Some((x, rest)) = number(&rest[x + 1..]) else { continue };
        let Some((y, _)) = rest.strip_prefix('Y').and_then(number) else { continue };
        let is_via = part.eq_ignore_ascii_case("VIA") || part.is_empty();
        out.push(Point {
            net: (!matches!(net, "" | "N/C" | "NC" | "NONE")).then(|| net.to_owned()),
            pad: (!is_via).then(|| (part.to_owned(), pin.to_owned())),
            at: pt(round(x * unit), round(-y * unit)),
            layer,
            has_hole,
        });
    }
    (!out.is_empty()).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records() {
        let text = "C  a remark\nP  UNITS CUST 0\nP  NNAME1 A_REALLY_LONG_NET_NAME\n\
            317GND              VIA         D  24PA00X  14900Y   1450X 396Y 396\n\
            327NNAME1           C1    -+          A01X   9700Y  10402X1575Y 630R270\n\
            327N/C              J1    -12   D0120PA02X+009700Y-010402X1575Y0630R270 S0\n999\n";
        assert!(is_one(text.as_bytes()));
        let all = read(text.as_bytes()).unwrap();
        assert_eq!((all[0].net.as_deref(), &all[0].pad, all[0].layer), (Some("GND"), &None, 0));
        assert_eq!(all[0].at, pt(37_846_000, -3_683_000));
        assert_eq!(all[1].net.as_deref(), Some("A_REALLY_LONG_NET_NAME"));
        assert_eq!(all[1].pad, Some(("C1".to_owned(), "+".to_owned())));
        assert_eq!((all[2].net.as_deref(), all[2].layer, all[2].at.y), (None, 2, 26_421_080));
        for n in 0..text.len() {
            let _ = read(&text.as_bytes()[..n]);
        }
    }
}
