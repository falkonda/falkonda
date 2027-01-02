//! Short names of buses that KiCad can't read, such as `D[0..3]_P`, written out as ones that it can.

use crate::bus::{group, vector};

/// More nets than this are a typing mistake.
const MOST: usize = 4096;

/// A piece of a name.
enum Piece {
    Text(String),
    /// `[0..3]`
    Numbers(Vec<String>),
    /// `{+ -}`, each with everything it stands for.
    Choice(Vec<String>),
}

/// Writes a bus out: `D[0..1]_P` becomes `{D0_P D1_P}`, and `L[0..1]{+ -}` becomes `{L0+ L0- L1+ L1-}`. `None` if
/// it is no bus, or one that KiCad reads as it is.
pub fn spell_out(name: &str) -> Option<String> {
    let name = name.trim();
    if vector(name).is_some() || !name.contains(['[', '{']) {
        return None;
    }
    let is_plain = |m: &String| vector(m).is_some() || !(m.contains("..") && m.contains('['));
    if let Some((_, members)) = group(name)
        && members.iter().all(is_plain)
    {
        return None;
    }
    // The members of `USB{...}` are called `USB.` and more. That stays, and only what is inside gets longer.
    if let Some((prefix, inside)) = braces(name)
        && !prefix.contains(['[', '{'])
    {
        let members = split(inside)?.into_iter().map(|m| if vector(&m).is_some() { Some(vec![m]) } else { all(&m) });
        let members: Vec<String> = members.collect::<Option<Vec<_>>>()?.concat();
        return (!members.is_empty()).then(|| format!("{prefix}{{{}}}", members.join(" ")));
    }
    let members = all(name)?;
    (members.len() > 1).then(|| format!("{{{}}}", members.join(" ")))
}

/// What stands before the braces that end a name, and in them. Not for `~{CS}`, which only draws a line over it.
fn braces(name: &str) -> Option<(&str, &str)> {
    let inside = name.strip_suffix('}')?;
    let start = opening(inside)?;
    let prefix = &name[..start];
    (!prefix.ends_with(['~', '_', '^'])).then_some((prefix, &inside[start + 1..]))
}

/// The brace that the end of this text closes.
fn opening(inside: &str) -> Option<usize> {
    let mut depth = 0;
    inside.char_indices().rev().find_map(|(i, c)| {
        match c {
            '}' => depth += 1,
            '{' if depth == 0 => return Some(i),
            '{' => depth -= 1,
            _ => {}
        }
        None
    })
}

/// The members of a group, apart.
fn split(inside: &str) -> Option<Vec<String>> {
    let (mut out, mut depth) = (vec![String::new()], 0);
    for c in inside.chars() {
        match c {
            '{' => depth += 1,
            '}' => depth -= 1,
            ' ' | ',' if depth == 0 => {
                out.push(String::new());
                continue;
            }
            _ => {}
        }
        if depth < 0 {
            return None;
        }
        out.last_mut()?.push(c);
    }
    out.retain(|m| !m.is_empty());
    (depth == 0).then_some(out)
}

/// Every net that a name without a prefix for the whole of it stands for, in order.
fn all(name: &str) -> Option<Vec<String>> {
    let mut out = vec![String::new()];
    for piece in pieces(name)? {
        let ways = match piece {
            Piece::Text(t) => vec![t],
            Piece::Numbers(all) => all,
            Piece::Choice(all) => {
                // `SPI{CK D}` in a group is `SPI.CK`, but `L0{+ -}` is `L0+`.
                let is_number = out[0].ends_with(|c: char| c.is_ascii_digit());
                let dot = |m: String| if is_number || m.starts_with(['+', '-', '_', '~']) { m } else { format!(".{m}") };
                all.into_iter().map(dot).collect()
            }
        };
        if out.len() * ways.len() > MOST {
            return None;
        }
        out = out.iter().flat_map(|o| ways.iter().map(move |w| format!("{o}{w}"))).collect();
    }
    Some(out)
}

fn pieces(name: &str) -> Option<Vec<Piece>> {
    let mut out = Vec::new();
    let mut text = String::new();
    let mut rest = name;
    while let Some(c) = rest.chars().next() {
        let after = &rest[c.len_utf8()..];
        match c {
            '[' => {
                let (range, tail) = after.split_once(']')?;
                // KiCad's own rules say how such numbers count.
                let numbers = vector(&format!("[{range}]"))?;
                out.extend([Piece::Text(std::mem::take(&mut text)), Piece::Numbers(numbers)]);
                rest = tail;
            }
            '{' => {
                let mut depth = 0;
                let end = after.char_indices().find_map(|(i, c)| {
                    match c {
                        '{' => depth += 1,
                        '}' if depth == 0 => return Some(i),
                        '}' => depth -= 1,
                        _ => {}
                    }
                    None
                })?;
                if text.ends_with(['~', '_', '^']) && !after[..end].contains([' ', ',']) {
                    // A line over the name, or small letters. It goes around each net.
                    let mark = text.pop()?;
                    let inside = all(&after[..end])?.into_iter().map(|m| format!("{mark}{{{m}}}")).collect();
                    out.extend([Piece::Text(std::mem::take(&mut text)), Piece::Numbers(inside)]);
                } else {
                    let members = split(&after[..end])?.iter().map(|m| all(m)).collect::<Option<Vec<_>>>()?;
                    out.extend([Piece::Text(std::mem::take(&mut text)), Piece::Choice(members.concat())]);
                }
                rest = &after[end + 1..];
            }
            ']' | '}' | ' ' | '"' | '\\' => return None,
            _ => {
                text.push(c);
                rest = after;
            }
        }
    }
    out.push(Piece::Text(text));
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bus::is_bus;

    #[test]
    fn short_names_are_written_out_so_that_kicad_reads_them() {
        for (short, long) in [
            ("D[0..2]_P", "{D0_P D1_P D2_P}"),
            ("L[0..1]{+ -}", "{L0+ L0- L1+ L1-}"),
            ("M_[0..1]_[0..1]", "{M_0_0 M_0_1 M_1_0 M_1_1}"),
            ("{D[0..1]_P D[0..1]_N}", "{D0_P D1_P D0_N D1_N}"),
            ("SPI{MISO[0..1]_[0..1]{+ -} CS}", "SPI{MISO0_0+ MISO0_0- MISO0_1+ MISO0_1- MISO1_0+ MISO1_0- MISO1_1+ MISO1_1- CS}"),
            ("SYS{SPI{CK D} A[0..7]}", "SYS{SPI.CK SPI.D A[0..7]}"),
            ("~{CS[0..1]_A}", "{~{CS0_A} ~{CS1_A}}"),
        ] {
            assert_eq!(spell_out(short).as_deref(), Some(long), "{short}");
            assert!(is_bus(long), "{long}");
            assert_eq!(spell_out(long), None, "{long}");
        }
    }

    #[test]
    fn everything_else_stays() {
        for name in ["GND", "D[0..7]", "D[0..3]P", "USB{DP DM}", "MEM{A[1..0] ~{CS}, OE}", "~{RESET}", "A[", "A]b[", "x{", "[1]", "V_{DD}", "D[0..9999]_[0..9]", ""] {
            assert_eq!(spell_out(name), None, "{name}");
        }
    }
}
