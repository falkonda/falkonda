use ecad_board::Board;
use ecad_finish::{Distance, distances};
use ecad_roles::Roles;
use std::path::Path;
use std::process::ExitCode;

/// `ecad distances BOARD [--json]`: what has to stand away from what, how far, why, and what it costs if it doesn't.
pub fn run(path: &str, options: &[&str]) -> crate::Outcome {
    let is_json = match options {
        [] => false,
        ["--json"] => true,
        [o, ..] => return Err(format!("unknown option {o}").into()),
    };
    let board = Board::open(Path::new(path))?;
    let all = distances(&board, &Roles::with_hints(&board, &crate::roles::drawn(path, None)?));
    if is_json {
        println!("{}", serde_json::to_string_pretty(&all.iter().map(as_json).collect::<Vec<_>>())?);
        return Ok(ExitCode::SUCCESS);
    }
    let (near, good): (Vec<_>, Vec<_>) = all.iter().partition(|d| d.loses.is_some());
    if all.is_empty() {
        println!("Nothing on this board disturbs anything else enough to need a distance");
    }
    for (title, list) in [("Too near", near), ("Far enough", good)].iter().filter(|t| !t.1.is_empty()) {
        println!("{title}");
        for d in list {
            println!("  {}", d.says.english());
            if d.loses.is_some() {
                println!("      because {}", d.reason.english());
            }
            println!("      {:.1} mm: {}", d.needs, d.source.english());
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn as_json(d: &Distance) -> serde_json::Value {
    serde_json::json!({
        "disturbed": d.names[0], "disturbs": d.names[1], "needs_mm": d.needs, "is_mm": d.is, "reason": d.reason.english(), "source": d.source.english(), "costs": d.loses.as_ref().map(|l| l.english()),
    })
}
