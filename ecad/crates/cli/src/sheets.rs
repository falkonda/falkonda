//! `ecad sheets`: the pages of a schematic and their order.

use crate::around::{save, texts};
use ecad_schematic::Design;
use std::path::Path;
use std::process::ExitCode;

/// `ecad sheets SCHEMATIC [in-order | NAME PAGE]`
pub fn run(top: &str, words: &[&str]) -> crate::Outcome {
    let mut design = Design::load(Path::new(top)).map_err(|e| format!("{top}: {e}"))?;
    let order = match *words {
        [] => None,
        ["in-order"] => Some(design.sheets_by_depth()),
        [name, page] => {
            let page: usize = page.parse().ok().filter(|p| *p > 1).ok_or("a sheet can become page 2 or a later one")?;
            let is_it = |s: &ecad_schematic::Sheet| s.parent.is_some() && (s.own_name == name || s.name.trim_matches('/') == name.trim_matches('/'));
            let sheet = design.sheets.iter().position(is_it).ok_or(format!("there is no sheet {name} below the top one"))?;
            Some(design.sheets_with(sheet, page))
        }
        _ => return Err("write in-order, or the name of a sheet and the page that it becomes".into()),
    };
    if let Some(order) = order {
        let old = texts(&design);
        design.edit_all("Order of the pages", |all| all.order_sheets(&order))?;
        save(&design, &old)?;
    }
    for s in &design.sheets {
        println!("{}\t{}\t{}", s.number, s.name, design.pages[s.page].0.display());
    }
    Ok(ExitCode::SUCCESS)
}
