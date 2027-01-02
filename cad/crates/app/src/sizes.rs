//! `sizes`: all sizes of a part without a window. What each comes to, a table from a spreadsheet, and a file for each.
use crate::kit::{fmt, grams};
use crate::variants::{Size, results, size_from};
use app_doc::sizes::{csv, letters};
use app_doc::{Part, Project, What};
use app_engine::Engine;
use app_engine::family::family;
use kern_script::kernel::Cancel;
use std::path::PathBuf;

const HELP: &str = "All sizes of a part: what each comes to, and a file for each.

  sizes part.cad                     what every size weighs and measures, and why one gives no solid
  sizes part.cad --table sizes.csv   takes a table first: a row for each size, its columns numbers, steps or Material
  sizes part.cad --csv out.csv       writes the table with mass and size
  sizes part.cad --step folder       writes every size as STEP; also --stl and --3mf
  sizes part.cad --save new.cad      writes the part with its table; needs --table

  --part NAME    which part, if the file has several
  --fine N       triangles: 0 coarse, 1 fine, 2 finest";

/// The command speaks English, as all of them do.
fn count(n: usize, one: &str, many: &str) -> String { format!("{n} {}", if n == 1 { one } else { many }) }
pub fn command(words: &[String]) -> Result<(), String> {
    if words.is_empty() || words.iter().any(|w| w == "--help" || w == "-h") { println!("{HELP}"); return Ok(()); }
    let (mut file, mut name, mut table, mut out, mut save, mut ways, mut fine) = (None, None, None::<PathBuf>, None::<PathBuf>, None::<PathBuf>, vec![], 1);
    let mut it = words.iter();
    while let Some(w) = it.next() {
        let mut want = |what: &str| it.next().cloned().ok_or(format!("{w} wants {what} after it"));
        match w.as_str() {
            "--part" => name = Some(want("a name")?), "--table" => table = Some(want("a file")?.into()), "--csv" => out = Some(want("a file")?.into()), "--save" => save = Some(want("a file")?.into()),
            "--step" => ways.push(("step", "step", want("a folder")?)), "--stl" => ways.push(("stl", "stl", want("a folder")?)), "--3mf" => ways.push(("print", "3mf", want("a folder")?)),
            "--fine" => fine = want("a number")?.parse().ok().filter(|n| *n < 3).ok_or("--fine wants 0, 1 or 2")?,
            _ if file.is_none() && !w.starts_with("--") => file = Some(PathBuf::from(w)),
            _ => return Err(format!("{w} is not known here.\n\n{HELP}")),
        }
    }
    let file = file.ok_or(HELP)?;
    let text = std::fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
    let mut all = Project::read(&text)?;
    let many = all.items.iter().filter(|i| i.part().is_some()).count();
    // without a name it is the one part with sizes, or the only one
    let fits = |p: &Part| name.as_ref().map_or(many == 1 || !p.variants.is_empty(), |n| p.name == *n);
    let p = all.items.iter_mut().find_map(|i| if let What::Part(p) = &mut i.what && fits(p) { Some(p) } else { None }).ok_or_else(|| name.as_ref().map_or("No part in this file has a table of sizes. Say which one with --part".into(), |n| format!("There is no part called {n} in this file")))?;
    if let Some(t) = &table {
        let b = std::fs::read(t).map_err(|e| format!("{}: {e}", t.display()))?;
        let took = letters(&b).and_then(|s| p.take_sizes(&s)).map_err(|e| format!("{}: {}", t.display(), e.english()))?;
        println!("{}, {} changed", count(took.new, "new size", "new sizes"), took.changed);
        for (l, s) in [(&took.made, "New numbers that nothing uses yet"), (&took.left, "Left out")] { if !l.is_empty() { println!("{s}: {}", l.join(", ")); } }
    }
    if p.variants.is_empty() { return Err(format!("{} has only one size. Give it a table with --table", p.name)); }
    let rows: Vec<Part> = (0..p.variants.len()).filter_map(|i| p.row(i)).collect();
    let (engine, stop) = (Engine::default(), Cancel::default());
    let start = std::time::Instant::now();
    let made: Vec<Option<Size>> = family(&engine, &rows, &stop, |i, b| size_from(&engine, &rows[i], &b, 0, &stop)).into_iter().map(Option::flatten).collect();
    let ms = start.elapsed().as_secs_f64() * 1e3;
    let wide = p.variants.iter().map(|q| q.name.chars().count()).max().unwrap_or(0);
    let mut bad = vec![];
    for (q, s) in p.variants.iter().zip(&made) {
        let Some(s) = s else { println!("{:wide$}  could not be built", q.name); bad.push(format!("{}: it could not be built", q.name)); continue };
        let d = s.bounds.size();
        let what = if s.bounds.is_empty() { "nothing solid".into() } else { format!("{:>10}  {} × {} × {} mm", s.mass.map_or("–".into(), |g| String::from(grams(g))), fmt(d.x, 2), fmt(d.y, 2), fmt(d.z, 2)) };
        println!("{:wide$}  {what}{}", q.name, s.left.iter().map(|l| format!(", also without {}", l.0.english())).collect::<String>());
        if let Some((step, why)) = s.bad.as_ref().map(|b| (b.0.english(), b.1.english())) { println!("{:wide$}  {step}: {why}", ""); bad.push(format!("{}: {step}: {why}", q.name)); }
    }
    println!("{} in {ms:.0} ms", count(rows.len(), "size", "sizes"));
    if let Some(o) = out { let mut l = p.sizes_told(); results(&mut l, |i| made[i].as_ref()); app_doc::file::replace(&o, csv(&l).as_bytes())?; }
    for (way, end, dir) in ways {
        std::fs::create_dir_all(&dir).map_err(|e| format!("{dir}: {e}"))?;
        let (out, no) = crate::export::write_sizes(&engine, &rows, way, fine, false, &PathBuf::from(&dir).join(format!("{}.{end}", crate::files::safe(&p.name))));
        println!("{} in {dir}", count(out.len(), "file", "files"));
        bad.extend(no.into_iter().filter(|n| !bad.iter().any(|b| b.starts_with(&format!("{}: ", n.0)))).map(|n| format!("{}: {}", n.0, n.1.english())).collect::<Vec<_>>());
    }
    if let Some(s) = save { app_doc::file::replace(&s, all.write().as_bytes())?; }
    if bad.is_empty() { Ok(()) } else { Err(format!("{}\n{}", if bad.len() == 1 { "One size does not work:".into() } else { format!("{} sizes do not work:", bad.len()) }, bad.join("\n"))) }
}
