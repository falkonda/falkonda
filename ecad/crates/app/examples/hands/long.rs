//! A long day: all boards open at once, many changes in each, all of them taken back and done again.

use crate::Failure;
use crate::look::{halves, texts};
use crate::steps::{Click, Hand, Step, What};
use ecad_app::app::{App, Command};
use ecad_app::document::Document;
use ecad_app::input::{Key, Mods};
use ecad_sexpr::Style;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

/// Megabytes that are in use now, and the most there were.
fn memory() -> [u64; 2] {
    let text = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    ["VmRSS:", "VmHWM:"].map(|name| {
        let line = text.lines().find_map(|l| l.strip_prefix(name));
        line.and_then(|l| l.split_whitespace().next()?.parse::<u64>().ok()).unwrap_or(0) / 1024
    })
}

fn text(d: &Document) -> String {
    match &d.pages {
        Some(p) => texts(&p.design),
        None => d.board.doc.write(Style::Normal),
    }
}

fn all(app: &App) -> Vec<String> {
    halves(app).map(text).collect()
}

/// The middle one and the slowest.
fn times(what: &str, mut all: Vec<Duration>) {
    all.sort_unstable();
    let ms = |d: Option<&Duration>| d.map_or(0.0, |d| d.as_secs_f64() * 1e3);
    println!("  {what:<12}{:>9.1} ms, at most {:>9.1} ms", ms(all.get(all.len() / 2)), ms(all.last()));
}

pub fn run(changes: usize, boards: &[PathBuf]) -> Result<ExitCode, Failure> {
    let mut hands = Vec::new();
    for (i, board) in boards.iter().enumerate() {
        hands.push(Hand::new(board, i as u64)?);
        println!("{} is open: {} MB, at most {} MB", board.display(), memory()[0], memory()[1]);
    }
    let mut is_wrong = false;
    for (hand, board) in hands.iter_mut().zip(boards) {
        println!("{}", board.display());
        let (mut does, mut back, mut again) = (Vec::new(), Vec::new(), Vec::new());
        let before = all(&hand.app);
        let does_it = |hand: &mut Hand, what: What| {
            hand.does(&Step { what });
            hand.slowest
        };
        for i in 0..changes {
            // Evenly over the design, but not in rows.
            does_it(hand, What::Thing((i as f64 * 0.618_034).fract(), [0.5; 2], Click::Once));
            let kind = [Command::Turn, Command::Flip, Command::Duplicate, Command::Delete, Command::Turn, Command::Turn][i % 6];
            does.push(does_it(hand, What::Run(kind)));
            does_it(hand, What::Key(Key::Escape, Mods::default()));
            does_it(hand, What::Key(Key::Escape, Mods::default()));
        }
        does_it(hand, What::Wait(3.0));
        let after = all(&hand.app);
        println!("  {} MB with all changes, at most {} MB", memory()[0], memory()[1]);
        let can = |app: &App, back: bool| app.doc.as_ref().is_some_and(|d| if back { d.can_undo() } else { d.can_redo() });
        while can(&hand.app, true) {
            back.push(does_it(hand, What::Undo(1)));
        }
        does_it(hand, What::Wait(1.0));
        let is_back = all(&hand.app) == before;
        while can(&hand.app, false) {
            again.push(does_it(hand, What::Redo(1)));
        }
        does_it(hand, What::Wait(1.0));
        let is_again = all(&hand.app) == after;
        println!("  {} steps taken back: the file from before {}; done again: {}", back.len(), said(is_back), said(is_again));
        is_wrong |= !is_back || !is_again;
        times("a change", does);
        times("taking back", back);
        times("doing again", again);
    }
    println!("{} MB, at most {} MB", memory()[0], memory()[1]);
    std::thread::sleep(Duration::from_secs(20));
    for hand in &mut hands {
        hand.does(&Step { what: What::Wait(60.0) });
    }
    println!("{} MB after a while", memory()[0]);
    Ok(if is_wrong { ExitCode::FAILURE } else { ExitCode::SUCCESS })
}

fn said(is: bool) -> &'static str {
    if is { "byte by byte" } else { "IS NOT THERE" }
}
