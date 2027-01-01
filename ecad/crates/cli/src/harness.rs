use ecad_schematic::{Design, members_shown};
use std::path::Path;
use std::process::ExitCode;

/// `ecad harness SCHEMATIC [NAME MEMBER... | --remove NAME]`
pub fn run(file: &str, words: &[&str]) -> crate::Outcome {
    let mut design = Design::load(Path::new(file))?;
    let mut all = design.harnesses();
    match words {
        [] => {
            for a in &all {
                let lines = design.lines_of_harness(&a.name, &all);
                println!("{}: {} ({} lines)", a.name, members_shown(a), lines.len());
            }
            if all.is_empty() {
                println!("no harnesses; make one with: ecad harness SCHEMATIC MOTOR SCL SDA D[7..0]");
            }
            return Ok(ExitCode::SUCCESS);
        }
        ["--remove", name] => {
            let before = all.len();
            all.retain(|a| a.name != *name);
            if all.len() == before {
                return Err(format!("there is no harness {name}").into());
            }
            println!("removed {name}");
        }
        [name, members @ ..] => {
            let new = design.read_harness(name, &members.join(" "), &all)?;
            all.retain(|a| a.name != new.name);
            all.push(new);
            let lines = design.lines_of_harness(name, &all);
            println!("{name} has {} lines: {}", lines.len(), lines.join(" "));
            println!("write {{{name}}} on a bus or a sheet pin, or LEFT{{{name}}} for one more of it");
        }
    }
    design.set_harnesses(all);
    design.save_harnesses()?;
    Ok(ExitCode::SUCCESS)
}
