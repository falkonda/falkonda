use ecad_schematic::{NumberOrder, NumberRange, Renumber};
use std::process::ExitCode;

pub fn run(schematic: &str, options: &[&str]) -> crate::Outcome {
    let mut design = crate::convert::load_to_change(schematic.as_ref())?;
    let mut rules = design.number_rules();
    let (mut which, mut write) = (Renumber::New, true);
    let mut words = options.iter();
    while let Some(&word) = words.next() {
        match word {
            "--all" => which = Renumber::All,
            "--regroup" => which = Renumber::AllAndRegroup,
            "--by-rows" => rules.order = NumberOrder::TopToBottom,
            "--by-columns" => rules.order = NumberOrder::LeftToRight,
            "--hundreds" => rules.range = NumberRange::Hundreds,
            "--thousands" => rules.range = NumberRange::Thousands,
            "--dotted" => rules.range = NumberRange::Dotted,
            "--plain" => (rules.range, rules.digits) = (NumberRange::Whole, 0),
            "--digits" => {
                let number = words.next().and_then(|n| n.parse().ok()).filter(|n| (1..=6).contains(n));
                rules.digits = number.ok_or("--digits needs a number from 1 to 6")?;
            }
            "--after" => {
                let number = words.next().and_then(|n| n.parse().ok()).filter(|&n: &i32| n >= 0);
                rules.after = number.ok_or("--after needs a number")?;
            }
            "--try" => write = false,
            other => return Err(format!("unknown option {other}").into()),
        }
    }
    design.warnings.iter().for_each(|w| eprintln!("warning: {w}"));
    let parts = design.real_parts();
    let renamed = design.edit_all("Number parts", |all| all.number(&parts, which, &rules))?;
    for r in &renamed {
        println!("{} is now {}", r.from, r.to);
    }
    if write && let Some((pages, _)) = design.undo() {
        design.redo();
        crate::files::keep_pages(&design);
        let files = pages.into_iter().map(|p| &design.pages[p]);
        let files: Vec<_> = files.map(|(path, page)| (path, page.doc.write(Default::default()))).collect();
        ecad_save::write_all(&files)?;
    }
    let done = if write { "given" } else { "to give" };
    eprintln!("{} new references {done}", renamed.len());
    Ok(ExitCode::SUCCESS)
}