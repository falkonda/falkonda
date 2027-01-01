//! Files that belong into the flash behind a design, such as the program of a processor in it. The command that writes
//! them to the real board stands in the Makefile beside the design: `iceprog -o 1M firmware.bin`. It is only read,
//! nothing in it is run. A file called `firmware@0x50000.bin` goes to that place as well.

use std::collections::HashMap;
use std::path::Path;

/// Where the boards of TinyFPGA keep what belongs to the person.
const TINY: u32 = 0x50000;
/// No flash at an FPGA is larger.
const MOST: u64 = 1 << 25;

/// `0x100000`, `1M`, `128k`, `65536`.
fn place(text: &str) -> Option<u32> {
    let lower = text.to_lowercase();
    let (digits, by) = match lower.strip_suffix(['k', 'm']) {
        Some(rest) if !lower.starts_with("0x") => (rest, if lower.ends_with('k') { 1 << 10 } else { 1 << 20 }),
        _ => (&*lower, 1),
    };
    let number = digits.strip_prefix("0x").map_or_else(|| digits.parse::<u64>().ok(), |h| u64::from_str_radix(h, 16).ok())?;
    number.checked_mul(by).filter(|n| *n < MOST).map(|n| n as u32)
}

/// A rule: what it makes and needs, and its commands.
#[derive(Default)]
struct Rule {
    head: String,
    first: String,
    commands: Vec<String>,
}

/// Puts the values of variables into a line. What isn't known stays as it is.
fn filled(line: &str, known: &HashMap<String, String>) -> String {
    let mut out = line.to_owned();
    for _ in 0..8 {
        let mut next = out.clone();
        for (name, value) in known {
            next = next.replace(&format!("$({name})"), value).replace(&format!("${{{name}}}"), value);
        }
        if next == out || next.len() > 1 << 12 {
            break;
        }
        out = next;
    }
    out
}

fn rules(text: &str) -> Vec<Rule> {
    let text = text.replace("\\\r\n", " ").replace("\\\n", " ");
    let mut known = HashMap::new();
    let mut out: Vec<Rule> = Vec::new();
    for line in text.lines() {
        if line.starts_with('\t') {
            if let Some(rule) = out.last_mut() {
                rule.commands.push(filled(line.trim(), &known).replace("$<", &rule.first));
            }
            continue;
        }
        let line = line.split('#').next().unwrap_or("").trim();
        let is_name = |n: &str| !n.is_empty() && n.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '-');
        if let Some((name, value)) = line.split_once('=') {
            let name = name.trim_end_matches([':', '?', '+', ' ', '\t']);
            if is_name(name) {
                known.insert(name.to_owned(), filled(value.trim(), &known));
                continue;
            }
        }
        if let Some((_, needs)) = line.split_once(':') {
            let head = filled(line, &known);
            let first = filled(needs, &known).split_whitespace().next().unwrap_or("").to_owned();
            out.push(Rule { head, first, commands: Vec::new() });
        }
    }
    out
}

/// Where a command writes a file to, if it isn't the design itself.
fn written(command: &str) -> Option<(u32, String)> {
    let words: Vec<&str> = command.split_whitespace().collect();
    let tool = words.iter().position(|w| {
        let name = w.rsplit(['/', '@']).next().unwrap_or(w);
        ["iceprog", "ecpprog", "openFPGALoader", "tinyprog"].contains(&name.trim_end_matches(".exe"))
    })?;
    let after = |option: &str| words[tool..].windows(2).find(|w| w[0] == option).map(|w| w[1]);
    if words[tool].ends_with("tinyprog") {
        return Some((TINY, after("-u")?.to_owned()));
    }
    let at = after("-o").and_then(place).filter(|at| *at > 0)?;
    words.last().map(|w| (at, (*w).to_owned()))
}

/// What goes into the flash beside a design, by its place there.
pub fn beside(path: &Path) -> Vec<(u32, Vec<u8>)> {
    let (Some(folder), Some(own), Some(stem)) =
        (path.parent(), path.file_name().and_then(|n| n.to_str()), path.file_stem().and_then(|n| n.to_str()))
    else {
        return Vec::new();
    };
    let mut names: Vec<(u32, String)> = Vec::new();
    for make in ["Makefile", "makefile", "GNUmakefile"] {
        let Ok(text) = std::fs::read_to_string(folder.join(make)) else { continue };
        for rule in rules(&text) {
            let is_ours = |line: &String| line.split_whitespace().any(|w| w == own);
            let is_own_rule = is_ours(&rule.head) || rule.commands.iter().any(is_ours);
            let all = rule.commands.iter().filter_map(|c| written(c));
            names.extend(all.filter(|(_, name)| name != own && (is_own_rule || name.starts_with(stem))));
        }
        break;
    }
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else { continue };
        let at = name.rsplit_once('@').and_then(|(_, rest)| place(rest.split('.').next()?));
        names.extend(at.map(|at| (at, name)));
    }
    names.sort();
    names.dedup_by_key(|n| n.0);
    let read = |(at, name): (u32, String)| {
        let is_here = !name.contains("..") && !name.starts_with('/') && !name.contains('$');
        let file = folder.join(&name);
        let is_small = std::fs::metadata(&file).is_ok_and(|m| m.is_file() && u64::from(at) + m.len() <= MOST);
        Some((at, std::fs::read(file).ok().filter(|_| is_here && is_small)?))
    };
    names.into_iter().filter_map(read).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_as_the_tools_take_them() {
        assert_eq!(["0x50000", "1M", "128k", "65536", "x", "99M"].map(place), [Some(0x50000), Some(1 << 20), Some(1 << 17), Some(65536), None, None]);
    }

    #[test]
    fn the_makefile_says_where_a_program_goes() {
        let folder = std::env::temp_dir().join(format!("ecad-beside-{}", std::process::id()));
        std::fs::create_dir_all(&folder).expect("a folder");
        let write = |name: &str, text: &str| std::fs::write(folder.join(name), text).expect("a file");
        let make = "P = board\nprog: $(P).bin $(P)_fw.bin\n\ticeprog $(P).bin\n\ticeprog -o 1M \\\n\t  $(P)_fw.bin\n\
                    other: big.bin big_fw.bin\n\ticeprog big.bin\n\ticeprog -o 2M big_fw.bin\n\
                    upload: tiny.bin words.bin\n\ttinyprog -p tiny.bin -u words.bin\nalso: boards.bin\n\ticeprog -o 0x8000 $<\n";
        write("Makefile", make);
        for name in ["board_fw.bin", "big_fw.bin", "words.bin", "boards.bin", "more@0x20000.bin"] {
            write(name, name);
        }
        let all = |own: &str| beside(&folder.join(own)).into_iter().map(|(at, b)| (at, String::from_utf8_lossy(&b).into_owned())).collect::<Vec<_>>();
        let more = (0x20000, "more@0x20000.bin".to_owned());
        assert_eq!(all("board.bin"), [(0x8000, "boards.bin".to_owned()), more.clone(), (1 << 20, "board_fw.bin".to_owned())]);
        assert_eq!(all("tiny.bin"), [more.clone(), (TINY, "words.bin".to_owned())]);
        assert_eq!(all("big.bin"), [more, (2 << 20, "big_fw.bin".to_owned())]);
        std::fs::remove_dir_all(&folder).expect("it goes away");
    }
}
