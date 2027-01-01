//! `ecad frame`: a frame of needles to print at home that tests finished boards, with its wires and its program.

use crate::Outcome;
use ecad_board::{Board, Layer, NetId};
use ecad_compute::{Choice, Compute};
use ecad_jig::{Ask, Needles, Wants, make};
use std::io::IsTerminal;
use std::path::Path;
use std::process::ExitCode;

/// `ecad frame BOARD [FOLDER] [--front] [--needles short|long] [--wider MM] [--without NET,NET] ...`
pub fn run(file: &str, options: &[&str]) -> Outcome {
    let (variant, options) = crate::variants::taken(options)?;
    let board = crate::variants::board(Path::new(file), variant)?;
    let net = |name: &str| net_of(&board, name);
    let (mut ask, mut wants, mut know, mut folder) = (Ask::default(), Wants::default(), ecad_bench::Settings::default(), None);
    let mut is_all = false;
    let mut words = options.iter().copied();
    while let Some(word) = words.next() {
        let mut value = || words.next().ok_or(format!("expected something after {word}"));
        match word {
            "--front" => ask.side = Layer::F_CU,
            "--programmed" => wants.has_program = true,
            "--all" => is_all = true,
            "--needles" => {
                ask.needles = match value()? {
                    "short" => Needles::Short,
                    "long" => Needles::Long,
                    other => return Err(format!("the needles are short or long, not {other}").into()),
                }
            }
            "--wider" => {
                let w = value()?;
                ask.wider = w.parse().ok().filter(|w| (0.0..=1.0).contains(w)).ok_or(format!("{w} should be between 0 and 1 mm"))?;
            }
            "--settles" => {
                let w = value()?;
                let seconds = ecad_roles::value::number(w.trim_end_matches('s')).filter(|s| (0.0..=60.0).contains(s));
                wants.settles = Some((seconds.ok_or(format!("{w} should be up to 60 seconds"))? * 1000.0) as u32);
            }
            "--without" => {
                for name in value()?.split(',').map(str::trim).filter(|n| !n.is_empty()) {
                    wants.without.insert(net(name)?);
                }
            }
            "--supply" => {
                let (name, volts) = crate::bench::pair(value()?)?;
                know.volts.push((net(name)?, volts));
            }
            _ if !word.starts_with('-') && folder.is_none() => folder = Some(Path::new(word).to_owned()),
            _ => return Err(format!("unknown option {word} for `ecad frame`").into()),
        }
    }
    let path = Path::new(file);
    let folder = folder.unwrap_or_else(|| path.with_file_name(format!("{}-test-frame", path.file_stem().unwrap_or_default().to_string_lossy())));
    let design = ecad_bench::drawn_beside(&board, path);
    let is_watched = std::io::stderr().is_terminal();
    let goes_on = |now: usize, all: usize| {
        if is_watched && now.is_multiple_of(20) {
            eprint!("\r{now} of {all} faults");
        }
        true
    };
    let time = ecad_fab::Stamp::now().time;
    let made = make(board, design.as_ref(), &know, &ask, &wants, Compute::new(Choice::default()), &time, &goes_on);
    if is_watched {
        eprint!("\r{:30}\r", "");
    }
    let made = made?;
    let files = made.save(&folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    println!("{}", made.reach);
    for (why, nets) in &made.missed {
        println!("  {} not reached, {why}: {}", nets.len(), nets.join(", "));
    }
    if !made.missed.is_empty() {
        println!("  `ecad probes {file} --write` makes new spots for them");
    }
    let [w, h, _] = made.frame.base.size();
    let (found, all) = made.tester.found();
    println!("The frame: {w:.0} x {h:.0} mm, {} needles that press with {:.0} N, {} at a Raspberry Pi Pico", made.frame.needles.len(), made.frame.force, match made.tester.muxes() { 1 => "1 multiplexer".to_owned(), n => format!("{n} multiplexers") });
    println!("Its program finds {found} of the {all} faults that one broken part can make and that change something");
    for t in made.tester.missed().iter().take(if is_all { usize::MAX } else { 5 }) {
        println!("  not {} {}: {}", made.tester.trials.parts[t.part as usize], t.what, t.happens);
    }
    if !is_all && all - found > 5 {
        println!("  and {} more, see BUILD.md", all - found - 5);
    }
    made.cautions().for_each(|c| println!("  ! {c}"));
    println!("In {}: {}. Begin with BUILD.md", folder.display(), files.join(", "));
    Ok(ExitCode::SUCCESS)
}

fn net_of(board: &Board, name: &str) -> Result<NetId, String> {
    let is_it = |n: &String| !n.is_empty() && (n == name || n.rsplit('/').next() == Some(name));
    board.nets.iter().position(is_it).map(|i| NetId(i as u32)).ok_or_else(|| format!("there is no net {name}"))
}
