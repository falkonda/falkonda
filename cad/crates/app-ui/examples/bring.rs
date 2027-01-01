//! Brings a branch over to `say!`. Run it in the folder of the repository.
//!
//!     cargo run -p app-ui --example bring -- settle        after a merge with conflicts: settles them word by word, not line by line
//!     cargo run -p app-ui --example bring -- lost          texts that nobody marked and that `languages/plain.txt` doesn't know
//!     cargo run -p app-ui --example bring -- wrap          puts `say!` around those (`word!` where a `&'static str` is wanted is yours)
use ecad_say::source;
use std::{collections::HashSet, fs, path::Path, process::Command};

fn git(words: &[&str]) -> String { String::from_utf8_lossy(&Command::new("git").args(words).output().expect("git").stdout).into_owned() }

fn main() {
    match std::env::args().nth(1).as_deref() {
        Some("settle") => {
            let files: Vec<String> = git(&["diff", "--name-only", "--diff-filter=U"]).lines().map(str::to_owned).collect();
            for f in &files { git(&["checkout", "--conflict=diff3", "--", f]); }
            let (list, code): (Vec<String>, Vec<String>) = files.into_iter().partition(|f| f == PLAIN);
            settle(&code);
            // the list of plain texts holds what either side put into it
            if !list.is_empty() {
                let (mut base, mut all) = (false, HashSet::new());
                for l in fs::read_to_string(PLAIN).unwrap().lines() {
                    if l.starts_with("|||||||") { base = true } else if l.starts_with("=======") { base = false } else if !base && !l.starts_with("<<<<<<<") && !l.starts_with(">>>>>>>") { all.insert(l.to_owned()); }
                }
                let mut all: Vec<_> = all.into_iter().filter(|l| !l.is_empty()).collect();
                all.sort_by_key(|l| (!l.starts_with('#'), l.clone()));
                fs::write(PLAIN, all.join("\n") + "\n").unwrap();
                println!("{PLAIN}: joined");
            }
        }
        Some("lost") => { let l = lost(); for (f, n, t) in &l { println!("{f}:{n}: {t}"); } println!("{} texts", l.len()); }
        Some("wrap") => wrap(),
        _ => println!("settle, lost or wrap"),
    }
}

const PLAIN: &str = "languages/plain.txt";

/// File, line and text, as the test `words` sees them.
fn lost() -> Vec<(String, usize, String)> {
    let plain = fs::read_to_string(PLAIN).expect("run it in the folder of the repository");
    let plain: HashSet<&str> = plain.lines().collect();
    let mut out = vec![];
    for path in source::files(Path::new("crates")) {
        let name = path.to_string_lossy().replace('\\', "/");
        let file = name.rsplit('/').next().unwrap_or_default();
        if !name.contains("/src/") || name.contains("/app-build/") || file.starts_with("walk") || ["shot.rs", "bench.rs", "lens.rs", "pace.rs", "main.rs", "tests.rs"].contains(&file) { continue; }
        match source::look(&fs::read_to_string(&path).unwrap()) {
            Ok(q) => for f in q.forgotten {
                let text = f.text.escape_debug().to_string();
                if !plain.contains(&*format!("{}: {text}", name.trim_start_matches("crates/"))) { out.push((name.clone(), f.line, text)); }
            },
            Err(e) => println!("{name}: {e}"),
        }
    }
    out
}
fn wrap() {
    let mut left = 0;
    for (f, n, t) in lost() {
        let mut l: Vec<String> = fs::read_to_string(&f).unwrap().split_inclusive('\n').map(str::to_owned).collect();
        let text = format!("\"{}\"", t.replace("\\'", "'"));
        let line = &mut l[n - 1];
        // not the ones that are marked already
        let at = line.match_indices(&text).map(|m| m.0).find(|i| !["say!(", "word!(", "plain!("].iter().any(|m| line[..*i].ends_with(m)));
        let Some(at) = at else { left += 1; println!("by hand: {f}:{n}: {t}"); continue };
        let (before, after) = (line[..at].to_owned(), line[at + text.len()..].to_owned());
        *line = match before.strip_suffix("format!(") {
            Some(b) => format!("{b}say!({text}{after}"),
            None => { let after = [".into()", ".to_string()", ".to_owned()"].iter().find_map(|w| after.strip_prefix(w)).unwrap_or(&after); format!("{before}say!({text}){after}") }
        };
        fs::write(&f, l.concat()).unwrap();
    }
    println!("{left} left");
}

fn words(s: &str) -> Vec<String> {
    let c: Vec<char> = s.chars().collect();
    let (mut out, mut i) = (vec![], 0);
    while i < c.len() {
        let from = i;
        if c[i] == '"' { i += 1; while i < c.len() && c[i] != '"' { if c[i] == '\\' { i += 1 } i += 1 } i += 1 }
        else if c[i].is_alphanumeric() || c[i] == '_' { while i < c.len() && (c[i].is_alphanumeric() || c[i] == '_') { i += 1 } }
        else if c[i] == ' ' { while i < c.len() && c[i] == ' ' { i += 1 } }
        else { i += 1 }
        i = i.min(c.len());
        out.push(c[from..i].iter().collect());
    }
    out
}
/// For each word of a the place in b it stands for, by the longest common row.
fn pairs(a: &[String], b: &[String]) -> Vec<Option<usize>> {
    let mut of = vec![None; a.len()];
    let pre = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    let suf = a[pre..].iter().rev().zip(b[pre..].iter().rev()).take_while(|(x, y)| x == y).count();
    for i in 0..pre { of[i] = Some(i) }
    for i in 0..suf { of[a.len() - 1 - i] = Some(b.len() - 1 - i) }
    let (x, y) = (&a[pre..a.len() - suf], &b[pre..b.len() - suf]);
    let w = y.len() + 1;
    if x.len() * w > 400_000_000 { return of }
    let mut t = vec![0u32; (x.len() + 1) * w];
    let weight = |s: &String| if s.trim().is_empty() { 1 } else if s.len() < 2 { 2 } else { 3 + s.len().min(30) as u32 };
    for i in (0..x.len()).rev() { for j in (0..y.len()).rev() { t[i * w + j] = if x[i] == y[j] { t[(i + 1) * w + j + 1] + weight(&x[i]) } else { t[(i + 1) * w + j].max(t[i * w + j + 1]) } } }
    let (mut i, mut j) = (0, 0);
    while i < x.len() && j < y.len() { if x[i] == y[j] && t[i * w + j] == t[(i + 1) * w + j + 1] + weight(&x[i]) { of[pre + i] = Some(pre + j); i += 1; j += 1 } else if t[(i + 1) * w + j] >= t[i * w + j + 1] { i += 1 } else { j += 1 } }
    of
}
fn bare(s: &str) -> String { let mut s = s.to_owned(); for w in ["ecad_say::", "say!", "Said::from", ".into", "(", ")", "&"] { s = s.replace(w, "") } s }
/// Three ways, or what could not be settled.
fn merge(base: &str, ours: &str, theirs: &str) -> Result<String, String> {
    if base == ours { return Ok(theirs.into()) }
    if base == theirs || ours == theirs { return Ok(ours.into()) }
    let (o, a, b) = (words(base), words(ours), words(theirs));
    let (pa, pb) = (pairs(&o, &a), pairs(&o, &b));
    let (mut i, mut ia, mut ib) = (0, 0, 0);
    let mut out = String::new();
    loop {
        // both still go with the old text
        while i < o.len() && pa[i] == Some(ia) && pb[i] == Some(ib) { out += &o[i]; i += 1; ia += 1; ib += 1 }
        if i == o.len() && ia == a.len() && ib == b.len() { return Ok(out) }
        let mut k = i;
        while k < o.len() && !(pa[k].is_some() && pb[k].is_some()) { k += 1 }
        let (ea, eb) = (if k < o.len() { pa[k].unwrap() } else { a.len() }, if k < o.len() { pb[k].unwrap() } else { b.len() });
        let (x, y, z) = (o[i..k].concat(), a[ia..ea].concat(), b[ib..eb].concat());
        if x == y { out += &z } else if x == z || y == z { out += &y }
        // a wrapping that came to the same place as something new
        else if x.is_empty() && y.ends_with('(') && y.trim_end_matches('(').chars().all(|c| c.is_alphanumeric() || "!:_&".contains(c)) { out += &z; out += &y }
        else if x.is_empty() && y.trim_matches(')').is_empty() { out += &y; out += &z }
        // ours is only the old words with say! around: the new words win, and say! comes around them later
        else if bare(&x) == bare(&y) { out += &z }
        else { return Err(format!("old «{x}» ours «{y}» theirs «{z}»")) }
        (i, ia, ib) = (k, ea, eb);
    }
}
fn settle(files: &[String]) {
    for f in files {
        let t = fs::read_to_string(f).unwrap();
        let mut out = String::new();
        let mut l = t.split_inclusive('\n');
        let (mut good, mut bad) = (0, 0);
        while let Some(s) = l.next() {
            if !s.starts_with("<<<<<<< ") { out += s; continue }
            let (mut p, mut k, mut raw) = ([String::new(), String::new(), String::new()], 0, s.to_owned());
            for s in l.by_ref() {
                raw += s;
                if s.starts_with("||||||| ") || s.starts_with("=======\n") { k = if s.starts_with('|') { 1 } else { 2 }; continue }
                if s.starts_with(">>>>>>> ") { break }
                p[k] += s;
            }
            match merge(&p[1], &p[0], &p[2]) { Ok(s) => { good += 1; out += &s } Err(e) => { bad += 1; println!("{f}: {}", e.chars().take(700).collect::<String>()); out += &raw } }
        }
        fs::write(f, out).unwrap();
        println!("{f}: {good} settled, {bad} left");
    }
}
