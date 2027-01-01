use crate::Outcome;
use ecad_neat::FaultKind;
use ecad_schematic::Design;
use std::collections::BTreeSet;
use std::path::Path;
use std::process::ExitCode;

/// `ecad tidy FILE [--try]`
pub fn run(top: &str, options: &[&str]) -> Outcome {
    let only_try = match options {
        [] => false,
        ["--try"] => true,
        [other, ..] => return Err(format!("unknown option '{other}'").into()),
    };
    let mut design = crate::convert::load_to_change(Path::new(top)).map_err(|e| format!("{top}: {e}"))?;
    if !only_try {
        crate::files::keep_pages(&design);
    }
    let all = match ecad_neat::tidy_all(&design) {
        Some(all) => all,
        None => one_by_one(&mut design),
    };
    for (page, done) in all {
        let (done, new) = done?;
        let path = &design.pages[page].0;
        if done.is_nothing() {
            println!("{}: nothing to tidy", path.display());
            continue;
        }
        println!(
            "{}: moved {}, new wires for {} nets, new places for {} texts",
            path.display(),
            done.moved.len(),
            done.wires,
            done.texts
        );
        for kind in FaultKind::ALL {
            let (old, new) = (done.before.count(kind), done.after.count(kind));
            if old != new {
                println!("  {}: {old}, now {new}", kind.words());
            }
        }
        if let Some(new) = new.filter(|_| !only_try) {
            ecad_save::write(path, new.doc.write(Default::default()))?;
            eprintln!("saved {}", path.display());
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn one_by_one(design: &mut Design) -> Vec<ecad_neat::Neat> {
    let (mut seen, mut out) = (BTreeSet::new(), Vec::new());
    for sheet in 0..design.sheets.len() {
        let page = design.sheets[sheet].page;
        // Several sheets can show the same page.
        if seen.insert(page) {
            let done = ecad_neat::tidy(design, sheet);
            let new = |done: ecad_neat::Tidied| (!done.is_nothing()).then(|| design.pages[page].1.clone());
            out.push((page, done.map(|done| (done.clone(), new(done)))));
        }
    }
    out
}
