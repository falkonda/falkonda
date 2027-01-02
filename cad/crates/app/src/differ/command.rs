//! `diff` and `merge`, in the words of the same commands for circuit boards.
use super::find::{called, Found, Version, commits, earlier, find, of_git, open};
use crate::files::{END, ago};
use crate::set::Homes;
use app_differ::{Change, Did, Winner, merge, summary};
use app_doc::Project;
use app_engine::Engine;
use kern_script::kernel::Cancel;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const DIFF: &str = "What differs between two versions of a project, or between a part and a STEP file:
  cad-app diff OLD NEW                    .cad, .step, and the files of Fusion 360 and SolidWorks
  cad-app diff part.cad                   since the last commit, or since the earlier version the program kept
  cad-app diff part.cad --git v1.2        since a commit, a tag or a branch
  cad-app diff part.cad --back 3          since the third version back
  --all     also what only looks different: places of sizes in a drawing, the camera of a picture
  --json    for other programs
  --part NAME    which part is meant, where the other file is only a shape";
pub const MERGE: &str = "Puts the changes of two people together:
  cad-app merge BEFORE MINE THEIRS [-o FILE] [--theirs]
Where both changed the same, yours stays, or theirs with --theirs, and it is told. The result goes into MINE, or into FILE.
  cad-app merge --git    from now on git merges .cad files like this, in this repository";

pub fn diff(words: &[String]) -> Result<(), String> {
    let (mut files, mut commit, mut back, mut all, mut json, mut part) = (vec![], None, None, false, false, None);
    let mut it = words.iter();
    while let Some(w) = it.next() {
        match w.as_str() {
            "--help" | "-h" => { println!("{DIFF}"); return Ok(()); }
            "--all" => all = true,
            "--json" => json = true,
            "--part" => part = Some(it.next().ok_or("--part needs the name of a part")?.clone()),
            "--git" => commit = Some(it.next().ok_or("--git needs a commit, a tag or a branch")?.clone()),
            "--back" => back = Some(it.next().and_then(|n| n.parse::<usize>().ok()).filter(|n| *n > 0).ok_or("--back needs the number of a version, 1 is the last one")?),
            _ if w.starts_with("--") => return Err(format!("{w} is not known here.\n\n{DIFF}")),
            _ => files.push(PathBuf::from(w)),
        }
    }
    for f in &files { if !f.is_file() { return Err(format!("{}: there is no such file", f.display())); } }
    let (old, new, since) = match (&files[..], commit, back) {
        ([a, b], None, None) => (open(a)?, open(b)?, None),
        ([_, _], ..) => return Err("two files need neither --git nor --back".into()),
        ([_], Some(_), Some(_)) => return Err("take either --git or --back".into()),
        ([f], Some(c), None) => (of_git(f, &c)?, open(f)?, Some(c)),
        ([f], None, None) if !commits(f, 1).is_empty() => (of_git(f, "HEAD")?, open(f)?, Some("the last commit".into())),
        ([f], None, n) => {
            let p = std::path::absolute(f).unwrap_or_else(|_| f.clone());
            let (when, v) = earlier(&Homes::find(), &p).into_iter().nth(n.unwrap_or(1) - 1).ok_or("there is no such earlier version. Name two files, or a commit with --git")?;
            (open(&v)?, open(f)?, Some(ago(when).english().to_lowercase()))
        }
        _ => return Err(DIFF.into()),
    };
    let old = old.like(&new.project);
    let items = match &part {
        None => None,
        Some(n) => { let of = |v: &Version| v.project.items.iter().find(|i| i.name() == n).map(|i| i.id); let (a, b) = (of(&old), of(&new)); if a.is_none() && b.is_none() { return Err(format!("There is no part called {n}")); } Some((a.or(old.main()).ok_or("there is nothing in the first one")?, b.or(new.main()).ok_or("there is nothing in the second one")?)) }
    };
    let found = find(&Engine::default(), &old, &new, items, &Cancel::default(), &|_, _| {})?;
    let list: Vec<&Change> = found.changes.iter().filter(|c| all || !c.only_looks).collect();
    if json { println!("{}", as_json(&found, &list)); return Ok(()); }
    if let Some(s) = since { println!("since {s}:"); }
    print!("{}", words_of(&found, &list));
    Ok(())
}
fn sign(d: Did) -> char { match d { Did::Added => '+', Did::Removed => '-', Did::Changed => ' ' } }
/// The list as text, as the command shows it.
pub fn words_of(f: &Found, l: &[&Change]) -> String {
    let mut out = String::new();
    let several = f.old.project.items.len().max(f.new.project.items.len()) > 1;
    let mut items: Vec<u32> = vec![];
    for c in l { if !items.contains(&c.item) { items.push(c.item); } }
    // a part may weigh something else without a change that says so, as where its material was changed outside
    for k in &f.looks { if !items.contains(&k.item) && !k.sums().is_empty() { items.push(k.item); } }
    for id in items {
        let own: Vec<&&Change> = l.iter().filter(|c| c.item == id).collect();
        let look = f.look(id).filter(|_| id != 0);
        if several && id != 0 { out += &format!("{}\n", own.first().map(|c| c.of.clone()).or_else(|| look.map(|l| l.name.clone())).unwrap_or_default()); }
        if let Some(k) = look {
            for (n, a, b) in k.sums() { out += &format!("    {}: {} → {}\n", n.english(), a.english(), b.english()); }
            if let Some(t) = &k.trouble { out += &format!("    The shape could not be compared: {}\n", t.english()); }
        }
        let mut kind = None;
        for c in own {
            if kind != Some(c.kind) { out += &format!("{}\n", c.kind.name().english()); kind = Some(c.kind); }
            out += &format!("  {} {}{}\n", sign(c.did), c.name.english(), if c.words.is_empty() { String::new() } else { format!(": {}", c.words.english()) });
        }
    }
    let shown: Vec<Change> = l.iter().map(|c| (*c).clone()).collect();
    out += &format!("{}\n", summary(&shown).english());
    let more = f.changes.len() - l.len();
    if more > 0 { out += &format!("{more} more only look different: --all shows them\n"); }
    out
}
fn quoted(s: &str) -> String { let mut t = String::from("\""); for c in s.chars() { match c { '"' => t += "\\\"", '\\' => t += "\\\\", '\n' => t += "\\n", '\t' => t += "\\t", c if (c as u32) < 32 => t += &format!("\\u{:04x}", c as u32), c => t.push(c) } } t + "\"" }
fn as_json(f: &Found, l: &[&Change]) -> String {
    let changes: Vec<String> = l.iter().map(|c| format!("    {{\"kind\": {}, \"did\": \"{}\", \"of\": {}, \"name\": {}, \"words\": {}, \"only_looks\": {}}}", quoted(c.kind.name().english()), match c.did { Did::Added => "added", Did::Removed => "removed", Did::Changed => "changed" }, quoted(&c.of), quoted(c.name.english()), quoted(c.words.english()), c.only_looks)).collect();
    let sums: Vec<String> = f.looks.iter().flat_map(|k| k.sums().into_iter().map(|(n, a, b)| format!("    {{\"of\": {}, \"name\": {}, \"before\": {}, \"after\": {}}}", quoted(&k.name), quoted(n.english()), quoted(a.english()), quoted(b.english()))).collect::<Vec<_>>()).collect();
    let list = |l: Vec<String>| if l.is_empty() { "[]".to_string() } else { format!("[\n{}\n  ]", l.join(",\n")) };
    format!("{{\n  \"changes\": {},\n  \"sums\": {}\n}}", list(changes), list(sums))
}

/// True if nothing was left to decide.
pub fn together(words: &[String]) -> Result<bool, String> {
    if words == ["--git"] { teach_git()?; return Ok(true); }
    let (mut files, mut out, mut name, mut winner) = (vec![], None, None, Winner::Mine);
    let mut it = words.iter();
    while let Some(w) = it.next() {
        match w.as_str() {
            "--help" | "-h" => { println!("{MERGE}"); return Ok(true); }
            "--theirs" => winner = Winner::Theirs,
            "-o" => out = Some(PathBuf::from(it.next().ok_or("-o needs a file")?)),
            // git gives files without their own names
            "--name" => name = Some(it.next().ok_or("--name needs the name of the file")?.clone()),
            _ if w.starts_with('-') => return Err(format!("{w} is not known here.\n\n{MERGE}")),
            _ => files.push(PathBuf::from(w)),
        }
    }
    let [before, mine, theirs] = &files[..] else { return Err(MERGE.into()) };
    let read = |p: &Path| -> Result<Project, String> {
        let t = std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))?;
        // both may have added the file: then there is nothing before
        if t.trim().is_empty() { return Ok(Project::default()); }
        Project::read(&t).map_err(|e| format!("{}: {}", p.display(), e.english()))
    };
    let by_git = name.is_some();
    let name = name.unwrap_or_else(|| mine.display().to_string());
    let my = read(mine)?;
    let like = |p: &Path| read(p).map(|q| if q.items.is_empty() { q } else { called(&q, &my.name) });
    let done = merge(&like(before)?, &my, &like(theirs)?, winner);
    let out = out.unwrap_or_else(|| mine.clone());
    // git keeps its own versions, and gives a file that it throws away
    if by_git { app_doc::file::replace(&out, done.project.write().as_bytes()).map_err(|e| format!("{}: {}", out.display(), e.english()))?; } else { let p = std::path::absolute(&out).unwrap_or_else(|_| out.clone()); crate::files::write_kept(&p, &done.project, &Homes::find())?; }
    for c in &done.clashes { eprintln!("{name}: {}", c.say().english()); }
    if done.mixed { eprintln!("{name}: both sides are in it. Nobody has seen them together yet, so check it once"); }
    Ok(done.clashes.is_empty())
}
/// Tells the repository around this folder to merge projects with this program.
fn teach_git() -> Result<(), String> {
    let git = |words: &[&str]| -> Result<String, String> {
        let o = Command::new("git").args(words).output().map_err(|e| format!("git cannot be started: {e}"))?;
        if o.status.success() { Ok(String::from_utf8_lossy(&o.stdout).trim().to_owned()) } else { Err(format!("git says: {}", String::from_utf8_lossy(&o.stderr).lines().next().unwrap_or("no"))) }
    };
    let top = git(&["rev-parse", "--show-toplevel"])?;
    let own = std::env::current_exe().map_err(|e| e.to_string())?;
    // git runs this in a shell, on Windows too
    let own = own.to_string_lossy().replace('\\', "/").replace('\'', "'\\''");
    git(&["config", "merge.falkonda-cad.name", "Falkonda, by steps and parts"])?;
    git(&["config", "merge.falkonda-cad.driver", &format!("'{own}' merge %O %A %B --name %P")])?;
    let file = Path::new(&top).join(".gitattributes");
    let mut text = std::fs::read_to_string(&file).unwrap_or_default();
    let line = format!("*.{END} merge=falkonda-cad");
    if !text.lines().any(|l| l.trim() == line) {
        if !text.is_empty() && !text.ends_with('\n') { text.push('\n'); }
        text += &line;
        text.push('\n');
        app_doc::file::replace(&file, text.as_bytes()).map_err(|e| format!("{}: {}", file.display(), e.english()))?;
        println!("wrote {}. Commit it, so that it is there for everybody", file.display());
    }
    println!("git merges projects with {} here now. Each person runs this once in their own copy", crate::who().name);
    Ok(())
}
