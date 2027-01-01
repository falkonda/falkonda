//! Takes out of a report what is nobody's business: places on the disk, names of files, whatever
//! stands in quotation marks, and the name of the person.

/// Folders of the system, the same on every computer.
const SYSTEM: [&str; 8] =
    ["/dev/", "/etc/", "/lib/", "/lib64/", "/proc/", "/sys/", "/usr/", "C:\\Windows\\"];
/// Slashes that belong to no path.
const WORDS: [&str; 4] = ["I/O", "n/a", "and/or", "read/write"];
/// The files that people work with here.
const ENDINGS: [&str; 34] = [
    "3mf", "asc", "brd", "cad", "csv", "dxf", "elf", "f3d", "f3z", "gbr", "hex", "jpeg", "jpg",
    "json", "kicad_dru", "kicad_mod", "kicad_pcb", "kicad_pro", "kicad_sch", "kicad_sym", "obj",
    "pcbdoc", "pdf", "ply", "png", "sch", "schdoc", "sldasm", "sldprt", "step", "stl", "stp",
    "svg", "zip",
];
const LEFT_OUT: &str = "(left out: a name of a file or folder)";

/// The report without private things, for this computer.
pub fn clean(report: &str) -> String {
    let var = |name| std::env::var(name).unwrap_or_default();
    without(report, &[var("USER"), var("USERNAME"), var("LOGNAME"), var("HOSTNAME"), var("COMPUTERNAME")])
}

/// The report without private things, these words among them.
pub fn without(report: &str, private: &[String]) -> String {
    let lines: Vec<String> = report.lines().map(|line| clean_line(line, private)).collect();
    lines.join("\n")
}

fn clean_line(line: &str, private: &[String]) -> String {
    let line = no_quotes(line);
    let mut out = String::with_capacity(line.len());
    for (i, word) in line.split(' ').enumerate() {
        let kept = match what(word) {
            Is::Harmless => word.to_owned(),
            Is::Source(place) => place,
            // Such a name can go on after a space, so the rest of the line goes. Where it
            // began is only known for whole paths; else what stands before it goes too.
            Is::Path => return join(&out, LEFT_OUT),
            Is::Name => return LEFT_OUT.to_owned(),
        };
        if i > 0 {
            out.push(' ');
        }
        out.push_str(&kept);
    }
    for name in private.iter().filter(|n| n.chars().count() > 2) {
        out = no_word(&out, name);
    }
    out
}

fn join(start: &str, end: &str) -> String {
    if start.trim().is_empty() { end.to_owned() } else { format!("{start} {end}") }
}

enum Is {
    Harmless,
    /// A place in the source of a program, without the folders of whoever built it.
    Source(String),
    /// From the root of the disk on.
    Path,
    /// Of a file or a folder, or the end of such a name.
    Name,
}

fn what(word: &str) -> Is {
    let bare = word.trim_matches(|c: char| "()[]<>,;:'`".contains(c));
    if let Some(at) = bare.find(".rs:")
        && bare[at + 4..].starts_with(|c: char| c.is_ascii_digit())
    {
        return Is::Source(word.replace(bare, &in_source(bare)));
    }
    if bare.contains(['/', '\\']) {
        let is_known = WORDS.contains(&bare) || SYSTEM.iter().any(|s| bare.starts_with(s));
        let is_whole = bare.starts_with(['/', '\\']) || bare.get(1..3).is_some_and(|c| c == ":\\" || c == ":/");
        return match (is_known && !bare.contains(".."), is_whole) {
            (true, _) => Is::Harmless,
            (false, true) => Is::Path,
            (false, false) => Is::Name,
        };
    }
    let is_file = bare.rsplit_once('.').is_some_and(|(name, end)| {
        !name.is_empty() && ENDINGS.contains(&end.to_lowercase().as_str())
    });
    if is_file { Is::Name } else { Is::Harmless }
}

/// `/home/me/.cargo/registry/src/index-1/wgpu-31.0/src/lib.rs:5` is `wgpu-31.0/src/lib.rs:5`.
fn in_source(place: &str) -> String {
    let place = place.replace('\\', "/");
    if let Some((_, own)) = place.rsplit_once("crates/") {
        return format!("crates/{own}");
    }
    if let Some((before, after)) = place.rsplit_once("/src/") {
        let package = before.rsplit('/').next().unwrap_or_default();
        return format!("{package}/src/{after}");
    }
    place.rsplit('/').next().unwrap_or_default().to_owned()
}

/// Words in quotation marks are often names of nets, parts or files.
fn no_quotes(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut parts = line.split('"');
    out.push_str(parts.next().unwrap_or_default());
    let mut inside = true;
    for part in parts {
        out.push('"');
        out.push_str(if inside { "…" } else { part });
        inside = !inside;
    }
    out
}

fn no_word(text: &str, name: &str) -> String {
    let is_part = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(name) {
        let end = at + name.len();
        let is_whole = !is_part(rest[..at].chars().next_back().or(out.chars().next_back()))
            && !is_part(rest[end..].chars().next());
        out.push_str(&rest[..at]);
        out.push_str(if is_whole { "…" } else { name });
        rest = &rest[end..];
    }
    out + rest
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cleaned(text: &str) -> String {
        without(text, &["mara".to_owned(), "me".to_owned()])
    }

    #[test]
    fn nothing_private_is_left() {
        for text in [
            "cannot read /home/mara/Secret Motor/main board.kicad_pcb: no such file",
            "cannot read C:\\Users\\mara\\Secret Motor\\board.kicad_pcb: gone",
            "Secret Motor.kicad_pcb: line 7 is broken",
            "the net \"Secret Motor\" has no pads",
            "the net \"Secret Motor",
            "Err(Error { path: \"/x/Secret Motor/a\", code: 2 })",
            "opened file:///x/Secret%20Motor/Motor",
            "Secret/Motor.step",
            "Secret Motor/a b.step",
            "reading (Secret Motor.STEP)",
            "/usr/../home/x/Secret Motor",
            "mara: the computer of mara",
        ] {
            let left = cleaned(text);
            for word in ["Secret", "Motor", "mara"] {
                assert!(!left.contains(word), "{text}\n{left}");
            }
        }
    }

    #[test]
    fn what_helps_stays() {
        for text in [
            "thread 'main' panicked at crates/app/src/window.rs:12:4:",
            "index out of bounds: the len is 3 but the index is 7",
            "called `Option::unwrap()` on a `None` value",
            "  12: core::ops::function::FnOnce::call_once{{vtable.shim}}",
            "MESA: error: cannot open /dev/dri/card0",
            "I/O error 5",
            "The usual way: ended by the system (signal 11)",
            "Version: 0.9.0",
            "summary of something",
        ] {
            assert_eq!(cleaned(text), text);
        }
    }

    #[test]
    fn source_loses_only_the_folders_before_it() {
        let paths = [
            ("at /home/mara/falkonda/ecad/crates/drc/src/lib.rs:7:1", "at crates/drc/src/lib.rs:7:1"),
            ("at C:\\Users\\mara\\cad\\crates\\app\\src\\app.rs:9:2", "at crates/app/src/app.rs:9:2"),
            ("at /home/mara/.cargo/registry/src/index-1/wgpu-31.0.1/src/a/b.rs:5:9", "at wgpu-31.0.1/src/a/b.rs:5:9"),
            ("at /home/mara/x.rs:5", "at x.rs:5"),
        ];
        for (from, to) in paths {
            assert_eq!(cleaned(from), to);
        }
    }

    #[test]
    fn lines_stay_lines() {
        assert_eq!(cleaned("a\n\n/x/y z\nb"), format!("a\n\n{LEFT_OUT}\nb"));
    }
}
