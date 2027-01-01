use crate::around::{save, texts};
use crate::track::{place, point};
use ecad_schematic::Design;
use std::path::Path;
use std::process::ExitCode;

/// `ecad branch SCHEMATIC X,Y LINES [--to X,Y] [--sheet NAME]`: some lines of the bus at this place go their own way.
pub fn run(file: &str, words: &[&str]) -> crate::Outcome {
    let (mut plain, mut to, mut sheet) = (Vec::new(), None, None);
    let mut words = words.iter();
    while let Some(&word) = words.next() {
        match word {
            "--to" => to = Some(*words.next().ok_or("--to needs a point, such as 76.2,101.6")?),
            "--sheet" => sheet = Some(*words.next().ok_or("--sheet needs the name of a sheet")?),
            w if w.starts_with("--") => return Err(format!("unknown option {w}").into()),
            w => plain.push(w),
        }
    }
    let [at, lines] = plain[..] else {
        return Err("say: ecad branch SCHEMATIC X,Y LINES, as in 76.2,50.8 3..0".into());
    };
    let read = |w: &str| place(w).ok_or(format!("expected a point such as 76.2,50.8, not {w}"));
    let at = read(at)?;
    let mut design = Design::load(Path::new(file))?;
    let old = texts(&design);
    let sheet = match sheet {
        Some(name) => design.sheets.iter().position(|s| s.name == name || s.own_name == name),
        None => Some(0),
    };
    let page = design.sheets[sheet.ok_or("there is no such sheet")?].page;
    if let Some(to) = to.map(read).transpose()? {
        design.edit(page, "Draw a bus", |e| e.add_wire(&[at, to], true))?;
    }
    let all = &design.pages[page].1;
    let ends = all.lines.iter().filter(|l| l.is_bus && (l.from == at || l.to == at));
    let branch = ends.filter_map(|l| all.branch_of(l.node)).find(|b| b.at == at);
    let branch = branch.ok_or("no line of a bus begins there on another bus that has a name. --to draws one")?;
    let name = design.name_of_branch(page, &branch, lines)?;
    design.edit(page, "Branch off a bus", |e| e.branch_off(&branch, &name))?;
    save(&design, &old)?;
    println!("{name} branches off {} at {}", branch.bus, point(at));
    Ok(ExitCode::SUCCESS)
}
