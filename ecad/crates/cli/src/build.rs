//! The page for whoever solders the board by hand: `ecad build`.

use crate::Outcome;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

/// `ecad build BOARD [OUT.html] [--variant NAME]`
pub fn run(file: &str, words: &[&str]) -> Outcome {
    let (variant, words) = crate::variants::taken(words)?;
    let path = Path::new(file);
    let name = path.file_stem().unwrap_or_default().to_string_lossy();
    let out = match words[..] {
        [] => PathBuf::from(path).with_file_name(format!("{name} soldering.html")),
        [out] if out.to_lowercase().ends_with(".html") => PathBuf::from(out),
        [option, ..] if option.starts_with("--") => return Err(format!("unknown option {option}").into()),
        _ => return Err("the file to write has to end in .html".into()),
    };
    let is_other = |text: String| !text.contains(ecad_hand::MARK);
    if out.exists() && std::fs::read_to_string(&out).map_or(true, is_other) {
        return Err(format!("{} is from somebody else, so it stays. Say another name", out.display()).into());
    }
    let mut board = crate::variants::board(path, variant)?;
    ecad_connect::settle_nets(&mut board);
    let plan = ecad_hand::Plan::new(&board, &name, &ecad_fab::Stamp::now().time[..10]);
    let page = ecad_hand::write(&plan);
    ecad_save::write(&out, &page)?;
    let [put_on, left_out] = plan.count();
    let parts = |n: usize| if n == 1 { "1 part".to_owned() } else { format!("{n} parts") };
    println!("wrote {}: {} to put on, {:.1} MB", out.display(), parts(put_on), page.len() as f64 / 1e6);
    if left_out > 0 {
        println!("  {} stay off", parts(left_out));
    }
    let more: Vec<&str> = plan.variants.iter().skip(1).map(|v| v.name.as_str()).collect();
    if !more.is_empty() {
        println!("  The page also has the variants {}", more.join(", "));
    }
    println!("  Open it in any browser. It needs no network, and it keeps what you tick");
    Ok(ExitCode::SUCCESS)
}
