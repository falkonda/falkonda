use ecad_board::Board;
use ecad_quality::{Fault, Quality};
use std::path::Path;
use std::process::ExitCode;

/// Faults of one kind that are written out without `--all`.
const FEW: usize = 3;

/// `ecad quality BOARD [OTHER...] [--all] [--json]`: how good the tracks are for currents and signals.
pub fn run(words: &[&str]) -> crate::Outcome {
    let (options, paths): (Vec<&str>, Vec<&str>) = words.iter().partition(|o| o.starts_with("--"));
    if let Some(o) = options.iter().find(|o| !["--all", "--json"].contains(o)) {
        return Err(format!("unknown option {o}").into());
    }
    if paths.is_empty() {
        return Err("expected a board".into());
    }
    let mut all: Vec<Quality> = Vec::new();
    for path in &paths {
        let mut board = Board::open(Path::new(path))?;
        ecad_fill::refill(board.clone()).show(&mut board);
        all.push(Quality::of(&board));
    }
    if options.contains(&"--json") {
        let one = |(path, q): (&&str, &Quality)| {
            let numbers: serde_json::Map<String, serde_json::Value> = q.numbers().into_iter().map(|(n, v)| (n.to_owned(), v.into())).collect();
            let faults: Vec<_> = q.faults.iter().map(|(f, says)| serde_json::json!({ "kind": format!("{f:?}"), "basis": f.basis().name(), "says": says })).collect();
            serde_json::json!({ "board": path, "numbers": numbers, "faults": faults })
        };
        println!("{}", serde_json::to_string_pretty(&paths.iter().zip(&all).map(one).collect::<Vec<_>>())?);
        return Ok(ExitCode::SUCCESS);
    }
    for (row, (name, _)) in all[0].numbers().iter().enumerate() {
        let values: Vec<String> = all.iter().map(|q| format!("{:>10}", (q.numbers()[row].1 * 100.0).round() / 100.0)).collect();
        println!("{name:<34}{}", values.join(""));
    }
    for (path, q) in paths.iter().zip(&all) {
        println!("\n{path}: {} faults", q.faults.len());
        tell(q, options.contains(&"--all"));
    }
    Ok(ExitCode::SUCCESS)
}

/// The faults of a board, those of each kind together.
pub fn tell(quality: &Quality, all: bool) {
    for kind in Fault::ALL {
        let own: Vec<&String> = quality.faults.iter().filter(|f| f.0 == kind).map(|f| &f.1).collect();
        own.iter().take(if all { usize::MAX } else { FEW }).for_each(|says| println!("  {says} [{}]", kind.basis().name()));
        if !all && own.len() > FEW {
            println!("  and {} more of that kind", own.len() - FEW);
        }
    }
}
