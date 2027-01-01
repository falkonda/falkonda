//! The window and the command write the same file, as both stand on the same engine.

use crate::person::Person;
use ecad_app::app::Command;
use ecad_app::document::Document;
use ecad_app::input::Key;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// New things get an id by chance. Here they are counted instead.
fn without_chance(text: &str) -> String {
    let mut seen: Vec<&str> = Vec::new();
    let is_id = |w: &str| w.len() == 36 && w.bytes().enumerate().all(|(i, b)| if [8, 13, 18, 23].contains(&i) { b == b'-' } else { b.is_ascii_hexdigit() });
    let words = text.split('"').map(|w| {
        if !is_id(w) {
            return w.to_owned();
        }
        let n = seen.iter().position(|s| *s == w).unwrap_or_else(|| {
            seen.push(w);
            seen.len() - 1
        });
        format!("id {n}")
    });
    words.collect::<Vec<_>>().join("\"")
}

/// Goes on until nothing has changed for a while.
fn settles(p: &mut Person) {
    // A board that changes is another one. Writing a large one each time would hold up all else.
    let state = |p: &Person| match p.doc().is_schematic() {
        true => p.file(),
        false => format!("{:p}", std::sync::Arc::as_ptr(&p.doc().board)),
    };
    let (mut last, mut since) = (state(p), Instant::now());
    let begin = Instant::now();
    while since.elapsed() < Duration::from_millis(700) || p.app.work_note().is_some() || p.app.is_making_drops() {
        assert!(begin.elapsed() < Duration::from_secs(600), "{:?}", p.app.work_note());
        std::thread::sleep(Duration::from_millis(5));
        p.wait(0.01);
        let now = state(p);
        if now != last {
            (last, since) = (now, Instant::now());
        }
    }
}

fn in_the_window(file: &Path, job: impl FnOnce(&mut Person)) {
    let mut p = Person::at(Document::open(file).unwrap());
    settles(&mut p);
    job(&mut p);
    settles(&mut p);
    p.app.run(Command::Save);
    settles(&mut p);
    assert!(!p.app.is_unsaved(), "{}: {:?}", file.display(), p.app.notice.as_ref().map(|n| &n.text));
}

fn as_a_command(home: &Path, words: &[&str]) {
    let command = home.join("ecad");
    if !command.exists() {
        // The same program is the command under that name.
        std::fs::hard_link(env!("CARGO_BIN_EXE_ecad-app"), &command).or_else(|_| std::fs::copy(env!("CARGO_BIN_EXE_ecad-app"), &command).map(|_| ())).unwrap();
    }
    let mut call = std::process::Command::new(&command);
    for name in ["HOME", "XDG_STATE_HOME", "XDG_DATA_HOME", "XDG_CONFIG_HOME", "APPDATA"] {
        call.env(name, home);
    }
    let out = call.args(words).output().unwrap();
    let said = String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    assert!(out.status.code().is_some_and(|c| c < 2), "{words:?}: {said}");
}

/// Does a job both ways with a file, and gives what is different.
fn differs(from: &str, change: [&str; 2], name: &'static str, words: &[&str], job: impl FnOnce(&mut Person), done: &mut HashSet<&'static str>) -> Option<String> {
    let home = std::env::temp_dir().join(format!("ecad-same-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    let [window, command]: [PathBuf; 2] = ["window", "command"].map(|n| home.join(n).join(Path::new(from).file_name().unwrap()));
    for file in [&window, &command] {
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        let text = std::fs::read_to_string(from).unwrap();
        std::fs::write(file, if change[0].is_empty() { text } else { text.replace(change[0], change[1]) }).unwrap();
    }
    let first = without_chance(&Person::at(Document::open(&window).unwrap()).file());
    in_the_window(&window, job);
    let file = command.to_str().unwrap();
    as_a_command(&home, &words.iter().map(|w| if *w == "FILE" { file } else { w }).collect::<Vec<_>>());
    let [one, two] = [&window, &command].map(|f| without_chance(&Person::at(Document::open(f).unwrap()).file()));
    std::fs::remove_dir_all(home).unwrap();
    if two != first {
        done.insert(name);
    }
    let (at, (a, b)) = one.lines().zip(two.lines()).enumerate().find(|(_, (a, b))| a != b)?;
    Some(format!("{name} {from}: line {} of {} and {} is {a:?} in the window, {b:?} by the command", at + 1, one.lines().count(), two.lines().count()))
}

/// Other designs to try it with, from `ECAD_SAME=FILE,FILE...`.
fn others(ending: &str) -> Option<Vec<String>> {
    let all = std::env::var("ECAD_SAME").ok()?;
    Some(all.split(',').filter(|f| f.ends_with(ending)).map(str::to_owned).collect())
}

#[test]
fn a_job_on_a_board_ends_alike_in_the_window_and_as_a_command() {
    let (mut wrong, mut done) = (Vec::new(), HashSet::new());
    // With more air around the copper, so that it has to be filled anew.
    let air = ["(connect_pads\n\t\t\t(clearance 0.25)", "(connect_pads\n\t\t\t(clearance 0.35)"];
    let own = ["courses/blinker.kicad_pcb", "courses/light.kicad_pcb", "../probes/tests/small/small.kicad_pcb"];
    for board in &others("kicad_pcb").unwrap_or(own.map(str::to_owned).to_vec()) {
        wrong.extend(differs(board, air, "fill", &["fill", "FILE"], |p| p.app.run(Command::Fill), &mut done));
        let on = |p: &mut Person| {
            p.app.run(Command::Teardrops);
            p.wait(0.1);
            p.clicks_button("Switch on");
        };
        wrong.extend(differs(board, [""; 2], "teardrops", &["teardrops", "FILE", "on"], on, &mut done));
        let none = |p: &mut Person| {
            p.app.run(Command::Names);
            p.wait(0.1);
            p.clicks_button("printed names None");
            settles(p);
            p.presses(Key::Enter);
        };
        wrong.extend(differs(board, [""; 2], "names", &["names", "FILE", "print", "none"], none, &mut done));
        let dots = |p: &mut Person| {
            p.app.run(Command::Balance);
            settles(p);
            p.presses(Key::Enter);
        };
        wrong.extend(differs(board, [""; 2], "balance", &["balance", "FILE", "--write"], dots, &mut done));
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    assert!(done.len() == 4 || std::env::var("ECAD_SAME").is_ok(), "some had nothing to do: {done:?}");
}

#[test]
fn a_job_on_a_page_ends_alike_in_the_window_and_as_a_command() {
    let (mut wrong, mut done) = (Vec::new(), HashSet::new());
    let own = ["../pins/tests/lamp/lamp.kicad_sch", "../swap/tests/mix/mix.kicad_sch"];
    for page in &others("kicad_sch").unwrap_or(own.map(str::to_owned).to_vec()) {
        wrong.extend(differs(page, [""; 2], "tidy", &["tidy", "FILE"], |p| p.app.run(Command::Tidy), &mut done));
        let anew = |p: &mut Person| {
            p.app.run(Command::Number);
            p.wait(0.1);
            // Parts without a number get one at once. Only the second time it asks about all.
            if p.app.place_of_button("which All").is_none() {
                p.app.run(Command::Number);
                p.wait(0.1);
            }
            if p.app.place_of_button("which All").is_some() {
                p.clicks_button("which All");
            }
            p.wait(0.1);
            p.presses(Key::Enter);
        };
        wrong.extend(differs(page, ["\"U1\"", "\"U17\""], "number", &["number", "FILE", "--all"], anew, &mut done));
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    assert!(done.len() == 2 || std::env::var("ECAD_SAME").is_ok(), "some had nothing to do: {done:?}");
}
