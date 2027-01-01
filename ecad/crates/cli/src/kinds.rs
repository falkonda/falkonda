use ecad_library::kinds::{Column, Kind, natural, path};
use ecad_library::{Libraries, SymbolInfo};
use std::path::Path;
use std::process::ExitCode;

/// How many parts are shown without `--table`.
const SHOWN: usize = 60;

/// `ecad parts kinds [KIND/KIND] [--table FILE.csv] [--project FOLDER]`
pub fn run(words: &[&str]) -> crate::Outcome {
    let (mut at, mut table, mut folder) = (Vec::new(), None, ".");
    let mut words = words.iter();
    while let Some(&word) = words.next() {
        match word {
            "--table" => table = Some(*words.next().ok_or("--table needs a file")?),
            "--project" => folder = words.next().ok_or("--project needs a folder")?,
            w if w.starts_with("--") => return Err(format!("unknown option {w}").into()),
            w => at.extend(w.split('/').filter(|w| !w.is_empty())),
        }
    }
    let libraries = Libraries::for_project(Path::new(folder));
    libraries.warnings.iter().for_each(|w| eprintln!("warning: {w}"));
    let mut all: Vec<(String, SymbolInfo)> = Vec::new();
    let mut paths = Vec::new();
    for l in libraries.symbols.iter().filter(|l| !l.disabled && !l.hidden) {
        match l.symbol_infos() {
            Ok(infos) => {
                paths.extend(infos.iter().map(|(_, info)| path(&l.name, info)));
                all.extend(infos.into_iter().map(|(name, info)| (format!("{}:{name}", l.name), info)));
            }
            Err(e) => eprintln!("warning: {e}"),
        }
    }
    let tree = Kind::tree(paths);
    let kind = tree.find(&at).ok_or_else(|| format!("there is no kind {}", at.join("/")))?;
    if at.is_empty() && table.is_none() {
        for k in &kind.finer {
            let finer: Vec<&str> = k.finer.iter().map(|f| f.name.as_str()).collect();
            println!("{} ({}){}{}", k.name, k.count(), if finer.is_empty() { "" } else { ": " }, finer.join(", "));
        }
        return Ok(ExitCode::SUCCESS);
    }
    let mut parts = kind.parts();
    parts.sort_by(|&a, &b| natural(&all[a].1.name, &all[b].1.name));
    let columns = Column::of(parts.iter().map(|&i| &all[i].1));
    let heads = ["Part", "Description", "Footprint"].map(str::to_owned).into_iter();
    let mut rows: Vec<Vec<String>> = vec![heads.chain(columns.iter().map(|c| c.name.clone())).collect()];
    for &i in &parts {
        let (id, info) = &all[i];
        let own = [id.clone(), info.description.clone(), info.footprint.clone()].into_iter();
        rows.push(own.chain(columns.iter().map(|c| c.of_part(info))).collect());
    }
    if let Some(file) = table {
        let text: String = rows.iter().map(|r| r.iter().map(|c| quoted(c)).collect::<Vec<_>>().join(",") + "\n").collect();
        ecad_save::write(file, text).map_err(|e| format!("{file}: {e}"))?;
        println!("{} parts, {} columns: {file}", parts.len(), rows[0].len());
        return Ok(ExitCode::SUCCESS);
    }
    for k in &kind.finer {
        println!("{}/{} ({})", at.join("/"), k.name, k.count());
    }
    for (&i, row) in parts.iter().zip(&rows[1..]).take(SHOWN) {
        let told = columns.iter().zip(&row[3..]).filter(|(_, v)| !v.is_empty());
        let told: Vec<String> = told.map(|(c, v)| format!("{}: {v}", c.name)).collect();
        println!("{}\t{}\t{}", row[0], all[i].1.description, told.join(", "));
    }
    if parts.len() > SHOWN {
        eprintln!("the first {SHOWN} of {}; --table FILE.csv writes all", parts.len());
    }
    Ok(ExitCode::SUCCESS)
}

fn quoted(text: &str) -> String {
    match text.contains([',', '"', '\n']) {
        true => format!("\"{}\"", text.replace('"', "\"\"")),
        false => text.to_owned(),
    }
}
