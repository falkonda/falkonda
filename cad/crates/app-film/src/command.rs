//! `film part.kern`: runs a script and makes its pictures and films.
use crate::{run_beside, sheet};
use kern_script::{Cancel, Limits, Options, Runner};
use std::collections::BTreeMap;
use std::io::{IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub const HELP: &str = "film part.kern [options]: runs a PartScript and makes the pictures and films in it.
  --out folder   where the files go; without it, beside the script
  --look         only small pictures from each film on one sheet, to see it before it is made
  --at 1.5,3     with --look: these seconds of the film
  --processor    leaves the graphics card alone
A script without film(...) and picture(...) gets a film of everything in it.";

/// `true` if everything was made.
pub fn command(args: impl Iterator<Item = String>) -> Result<bool, String> {
    let (mut file, mut out, mut look, mut at, mut card, mut most, mut samples) = (None, None, false, vec![], true, usize::MAX, u32::MAX);
    let mut args = args;
    while let Some(a) = args.next() {
        let mut want = || args.next().ok_or(format!("{a} wants something behind it"));
        match a.as_str() {
            "--help" | "-h" => { println!("{HELP}"); return Ok(true); }
            "--out" => out = Some(PathBuf::from(want()?)),
            "--look" => look = true,
            "--at" => at = want()?.split(',').map(|s| s.trim().parse::<f64>().map_err(|_| "--at wants seconds, such as 1.5,3".to_string())).collect::<Result<_, _>>()?,
            "--processor" => card = false,
            // for trying it out
            "--pictures" => most = want()?.parse().map_err(|_| "--pictures wants a number")?,
            "--samples" => samples = want()?.parse().map_err(|_| "--samples wants a number")?,
            _ if a.starts_with("--") => return Err(format!("{a} is not known.\n{HELP}")),
            _ if file.is_none() => file = Some(PathBuf::from(a)),
            _ => return Err(format!("one script at a time.\n{HELP}")),
        }
    }
    let file = file.ok_or(HELP)?;
    let src = std::fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
    let beside = file.parent().map_or(PathBuf::from("."), |p| if p.as_os_str().is_empty() { ".".into() } else { p.to_path_buf() });
    let out = out.unwrap_or_else(|| beside.clone());
    // the kernel goes deep
    let made = std::thread::Builder::new().stack_size(64 << 20).spawn(move || {
        let opt = Options { limits: Limits::default(), cancel: Cancel::new(), export_dir: Some(out.clone()), inputs: inputs(&beside, &src), ..Options::default() };
        let mut runner = Runner::new(kern_occt::Occt);
        let mut ran = run_beside(&mut runner, &src, &opt, Some(&beside));
        if ran.report.ok() && ran.jobs.is_empty() && ran.saves.is_empty() && ran.robots.is_empty() && !ran.checked {
            let all: Vec<&str> = ran.report.bodies.iter().map(|b| b.0.as_str()).collect();
            if all.is_empty() { print!("{}", ran.report); return Err("there is no body in the script to film".into()); }
            let stem = file.file_stem().map_or("part".into(), |s| s.to_string_lossy().into_owned());
            let more = format!("{}\nfilm([{}],\"{stem}.mp4\")\n", src.trim_end(), all.join(","));
            println!("There is no film(...) in it, so this one is made: film([{}],\"{stem}.mp4\")", all.join(","));
            ran = run_beside(&mut runner, &more, &Options { export_dir: None, ..opt.clone() }, Some(&beside));
        }
        let text = ran.report.to_string();
        if text != "ok\n" { print!("{text}"); }
        if !ran.report.ok() { return Ok(false); }
        std::fs::create_dir_all(&out).map_err(|e| format!("{}: {e}", out.display()))?;
        for (f, p) in &ran.saves { let to = out.join(f); keep(&to, p.write().as_bytes())?; println!("{}", to.display()); }
        for (f, form, r) in &ran.robots {
            let (main, k) = app_robot::pack::beside(r, *form, &out.join(f))?;
            println!("{}", main.display());
            for n in r.notes.iter().chain(&k.notes) { println!("{f}: {}", n.english()); }
        }
        // it gets ready while the first picture is made
        app_picture::use_card(card && !look);
        for j in &ran.jobs {
            let begin = Instant::now();
            if look && j.view.is_none() {
                let (w, h) = j.size().0;
                let k = 480.0 / f64::from(w.max(h));
                let size = [w, h].map(|v| ((f64::from(v) * k / 2.0).round() as u32 * 2).max(16));
                let mut all = vec![];
                j.moments(&ran.report.given, &at, (size[0], size[1]), samples.min(24), |t, px| { println!("{t:.1} s"); all.push(px); })?;
                let to = out.join(Path::new(&j.file).with_extension("look.png"));
                keep(&to, &sheet(&all, (size[0], size[1]), if h > w { 6 } else { 4 })?)?;
                println!("{} ({})", to.display(), lasts(begin.elapsed()));
                continue;
            }
            let m = j.begin(&ran.report.given, most, if look { samples.min(24) } else { samples })?;
            let live = std::io::stderr().is_terminal();
            let mut told = Instant::now();
            let b = loop {
                if let Some(b) = m.file() { break b?; }
                std::thread::sleep(Duration::from_millis(50));
                if told.elapsed() < Duration::from_secs(if live { 1 } else { 30 }) { continue; }
                told = Instant::now();
                let (share, left) = m.far();
                let line = format!("{}: {:.0} %{}", j.file, share * 100.0, left.map_or(String::new(), |l| format!(", {} left", lasts(l))));
                if live { eprint!("\r{line}          "); let _ = std::io::stderr().flush(); } else { eprintln!("{line}"); }
            };
            if live { eprint!("\r"); }
            let to = out.join(&j.file);
            keep(&to, &b)?;
            println!("{} ({})                    ", to.display(), lasts(begin.elapsed()));
        }
        Ok(true)
    }).map_err(|e| e.to_string())?;
    made.join().map_err(|_| "it broke off".to_string())?
}
fn keep(to: &Path, b: &[u8]) -> Result<(), String> { app_doc::file::replace(to, b).map_err(|e| format!("{}: {}", to.display(), e.english())) }
fn lasts(d: Duration) -> String { let s = d.as_secs_f64(); if s < 90.0 { format!("{} s", s.round().max(1.0)) } else if s < 5400.0 { format!("{} min", (s / 60.0).round()) } else { format!("{:.1} h", s / 3600.0) } }

/// The files beside the script that it names, and those that these name.
fn inputs(dir: &Path, src: &str) -> BTreeMap<String, Arc<[u8]>> {
    let mut found: BTreeMap<String, Arc<[u8]>> = BTreeMap::new();
    let all: Vec<(String, PathBuf)> = std::fs::read_dir(dir).into_iter().flatten().flatten().filter_map(|f| Some((f.file_name().into_string().ok()?, f.path()))).collect();
    let mut open = vec![src.to_string()];
    while let Some(src) = open.pop() {
        let scripts = kern_script::imports(&src);
        for (name, path) in &all {
            let script = scripts.contains(name);
            let data = name.rsplit_once('.').is_some_and(|(_, e)| matches!(&*e.to_ascii_lowercase(), "step" | "stp" | "csv" | "tsv" | "txt" | "ttf" | "dxf" | "svg")) && src.contains(&**name);
            if found.contains_key(name) || !script && !data { continue; }
            let Ok(b) = std::fs::read(path) else { continue };
            if script { open.push(String::from_utf8_lossy(&b).into_owned()); }
            found.insert(name.clone(), b.into());
        }
    }
    found
}
