//! `ecad pair`: two nets become a differential pair by their names.

use crate::around::{save, texts};
use ecad_helper::pair::pair;
use ecad_schematic::{Design, Nets, unescape};
use std::path::Path;
use std::process::ExitCode;

/// `ecad pair SCHEMATIC POSITIVE NEGATIVE [NAME]`
pub fn run(top: &str, plus: &str, minus: &str, name: Option<&str>) -> crate::Outcome {
    let mut design = Design::load(Path::new(top)).map_err(|e| format!("{top}: {e}"))?;
    let nets = Nets::new(&design);
    // A net may be called without the sheets before it, if only one is called so.
    let full = |net: &str| -> Result<String, String> {
        if nets.all.iter().any(|n| unescape(&n.name) == net) {
            return Ok(net.to_owned());
        }
        let all: Vec<_> = nets.all.iter().filter(|n| unescape(&n.name).rsplit('/').next() == Some(net)).collect();
        match all.as_slice() {
            [one] => Ok(one.name.clone()),
            [] => Err(format!("there is no net {net}")),
            _ => Err(format!("several sheets have a net {net}. Write its name with the sheet, such as {}", unescape(&all[0].name))),
        }
    };
    let (plus, minus) = (full(plus)?, full(minus)?);
    let old = texts(&design);
    let done = pair(&mut design, 0, [&plus, &minus], name, true)?.map_err(String::from)?;
    let [p, n] = &done.names;
    if done.pages.is_empty() {
        println!("{p} and {n} are a pair already");
        return Ok(ExitCode::SUCCESS);
    }
    save(&design, &old)?;
    println!("{} is {p} now and {} is {n}: a differential pair", unescape(&plus), unescape(&minus));
    Ok(ExitCode::SUCCESS)
}
