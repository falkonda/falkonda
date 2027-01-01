use crate::Outcome;
use crate::around::{save, texts};
use ecad_schematic::{Design, EditError};
use ecad_simulate::{Offer, bring, give, library_of, no_model, offers};
use std::path::Path;
use std::process::ExitCode;

/// `ecad model SCHEMATIC PART [FILE [NAME]] [--pins 3=inp,2=inn] [--try] [--usual]`
pub fn run(top: &str, part: &str, words: &[&str]) -> Outcome {
    let (mut plain, mut pins, mut is_try, mut is_usual) = (Vec::new(), None, false, false);
    let mut words = words.iter();
    while let Some(&word) = words.next() {
        match word {
            "--pins" => pins = Some(*words.next().ok_or("--pins needs pairs such as 3=inp,2=inn")?),
            "--try" => is_try = true,
            "--usual" => is_usual = true,
            _ if word.starts_with("--") => return Err(format!("unknown option '{word}'").into()),
            _ => plain.push(word),
        }
    }
    let mut design = Design::load(Path::new(top)).map_err(|e| format!("{top}: {e}"))?;
    let at = design.parts.iter().position(|p| p.reference == part).ok_or_else(|| format!("there is no part '{part}'"))?;
    let old = texts(&design);
    let ([file, name @ ..], false) = (&plain[..], is_usual) else {
        let own = library_of(&design, at);
        if !is_usual {
            println!("{part}: {}", own.map_or("no model of its own".to_owned(), |f| format!("its model is in {f}")));
            return Ok(ExitCode::SUCCESS);
        }
        put(&mut design, at, |_| no_model())?;
        save(&design, &old)?;
        println!("{part} has the usual model for its kind again");
        return Ok(ExitCode::SUCCESS);
    };
    let all = offers(Path::new(file), &design, at).map_err(String::from)?;
    let mut offer = match name {
        [] => all[0].clone(),
        [name, ..] => {
            let named = all.iter().find(|o| o.name.eq_ignore_ascii_case(name));
            named.cloned().ok_or_else(|| format!("no model is called '{name}'. There are {}", names(&all)))?
        }
    };
    for pair in pins.iter().flat_map(|p| p.split([',', ' '])).filter(|p| !p.is_empty()) {
        let (number, joint) = pair.split_once('=').ok_or_else(|| format!("'{pair}' is no pair such as 3=inp"))?;
        offer.join(joint, number).map_err(String::from)?;
    }
    if name.is_empty() && all.len() > 1 {
        println!("{} of {} models: {}", offer.name, all.len(), names(&all));
    }
    for j in &offer.joints {
        let to = j.socket.map_or(if j.is_open { "stays open" } else { "nothing yet" }.to_owned(), |i| offer.sockets[i].words());
        let says = if j.says.is_empty() { String::new() } else { format!(" ({})", j.says) };
        println!("  {}{says}: {to}", j.name);
    }
    if offer.repeats {
        println!("  once for each unit of the package");
    }
    if is_try {
        return Ok(ExitCode::SUCCESS);
    }
    if !offer.is_whole() {
        println!("say with --pins where the open ones go, such as --pins 3={0} or, if the part has no such pin, -={0}", offer.joints.iter().find(|j| j.socket.is_none() && !j.is_open).map_or("", |j| &j.name));
        return Ok(ExitCode::FAILURE);
    }
    let folder = Path::new(top).parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let library = bring(Path::new(file), folder)?;
    put(&mut design, at, |unit| offer.fields(&library, unit))?;
    save(&design, &old)?;
    println!("{part} has the model {} of {library}", offer.name);
    Ok(ExitCode::SUCCESS)
}

fn put(design: &mut Design, part: usize, with: impl Fn(u32) -> Vec<(&'static str, String)>) -> Result<(), EditError> {
    let all = give::fields(design, part, with);
    design.edit_all(give::LABEL, |edit| give::write(edit, all))
}

fn names(all: &[Offer]) -> String {
    let mut names: Vec<&str> = all.iter().take(12).map(|o| &*o.name).collect();
    if all.len() > names.len() {
        names.push("…");
    }
    names.join(", ")
}
