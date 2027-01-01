//! Uses the program from outside, without a window: hands and keys from a line of text, with an empty home of its own.
use std::path::{Path, PathBuf};
use std::process::Command;

struct Home(PathBuf);
impl Drop for Home { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); } }
impl Home {
    fn new(name: &str) -> Self {
        let p = std::env::temp_dir().join(format!("falkonda-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        Home(p)
    }
    /// A small board that is finished.
    fn board(&self) -> PathBuf { self.copy("light", "Lamp") }
    fn copy(&self, from: &str, name: &str) -> PathBuf {
        let p = self.0.join(format!("{name}.kicad_pcb"));
        std::fs::copy(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/boards").join(from).with_extension("kicad_pcb"), &p).unwrap();
        p
    }
    fn call(&self, args: &[&str]) -> std::process::Output { self.command(args).output().unwrap() }
    fn command(&self, args: &[&str]) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_falkonda"));
        // APPDATA is where it is kept on Windows: tests that run at once would write into the same list
        c.args(args).env("APPDATA", self.0.join("appdata")).env("CAD_HOME", self.0.join("cad")).env("HOME", &self.0).env("XDG_STATE_HOME", self.0.join("state")).env("XDG_DATA_HOME", self.0.join("data")).env("XDG_CONFIG_HOME", self.0.join("config"));
        c
    }
    /// What the program prints on its way.
    fn go(&self, script: &str) -> String {
        let o = self.call(&["--do", script]);
        assert!(o.status.success(), "{script}: {}", String::from_utf8_lossy(&o.stderr));
        String::from_utf8_lossy(&o.stdout).into_owned()
    }
}
/// Whether these words stand on the screen, as `words` prints them.
fn says(out: &str, words: &str) -> bool { out.lines().any(|l| l.split_once("  ").is_some_and(|_| l.ends_with(words))) }

#[test]
fn a_board_opens_in_a_tab_and_is_kept_on_the_first_page() {
    let h = Home::new("tab");
    let b = h.board();
    let out = h.go(&format!("open {}; words", b.display()));
    assert!(says(&out, "Lamp") && says(&out, "Make a case"), "{out}");
    // the next start knows it
    let out = h.go("home; words");
    assert!(says(&out, "Lamp") && out.contains("Circuit board, changed") && says(&out, "New circuit board"), "{out}");
}

#[test]
fn a_case_grows_around_the_board_that_is_open() {
    let h = Home::new("case");
    let b = h.board();
    let out = h.go(&format!("open {}; click Make a case; words", b.display()));
    assert!(says(&out, "Lamp case"), "{out}");
    // both stand beside each other, and the button now leads to it
    let out = h.go(&format!("open {}; click Make a case; key Enter; click Lamp; words", b.display()));
    assert!(says(&out, "Its case") && says(&out, "Lamp case"), "{out}");
}

#[test]
fn a_board_follows_its_case_and_the_case_the_board() {
    let h = Home::new("circle");
    let b = h.copy("sensor", "Sensor");
    let lead = "click Make a case; wait 100; click Give it another size; click 66; key Ctrl A; type 80; key Tab; wait 100; click USB-C J1; click Move it along the wall; wait 100; click 30; key Ctrl A; type 50; key Tab; wait 100";
    let out = h.go(&format!("open {}; {lead}; words; click Change the board; wait 500; key Ctrl S; wait 500; click Its case; wait 3000; wait 3000; words", b.display()));
    assert!(says(&out, "The board becomes 74 × 40 mm. It is 60 × 40 mm.") || out.contains("74 × 40 mm"), "{out}");
    // the case took it over by itself
    assert!(out.contains("80 × 46 × "), "{out}");
    let s = std::fs::read_to_string(&b).unwrap();
    // from the middle at 130: the board is from 93 to 167, its holes are still 4 mm from the corners, the plug 10 mm right of the middle
    for at in ["(at 97 104)", "(at 163 104)", "(at 97 136)", "(at 163 136)", "(at 140 136.9)"] { assert!(s.contains(at), "no {at} in {s}"); }
}

#[test]
fn a_problem_with_a_board_is_told_on_the_same_page() {
    let h = Home::new("tell");
    let b = h.board();
    let out = h.go(&format!("open {}; key Ctrl K; type report; key Enter; wait 100; words", b.display()));
    assert!(says(&out, "Tell us") && says(&out, "Go on in the browser"), "{out}");
}

#[test]
fn the_first_page_leads_to_the_lessons_and_to_old_folders() {
    let h = Home::new("begin");
    let out = h.go("home; words; click Build your first board; words");
    assert!(says(&out, "Build your first board") && says(&out, "Bring over a folder"), "{out}");
    assert!(says(&out, "Circuit boards"), "{out}");
}

// Windows shows a box as well, which waits for a click.
#[test]
#[cfg_attr(windows, ignore)]
fn a_mistake_at_the_start_is_told() {
    let h = Home::new("wrong");
    let o = h.call(&["--size", "nonsense", "--do", "words"]);
    assert!(!o.status.success() && String::from_utf8_lossy(&o.stderr).contains("--size wants"), "{o:?}");
}

#[test]
fn every_guide_opens_and_leads_on() {
    let mut all = falkonda::board::guides();
    all.extend(app::manual::OWN);
    assert_eq!(app::manual::faults(&all), Vec::<String>::new());
    // all of them stand in the list, so a guide is found from there too
    let list = all.iter().find(|p| p.id == "README.md").unwrap().text;
    for p in &all { let name = p.id.rsplit('/').next().unwrap(); assert!(p.id == "README.md" || list.contains(&format!("/{name})")) || list.contains(&format!("({name})")), "{} is not in the list", p.id); }
    let h = Home::new("guides");
    let mut out = h.go("key F1; move 430 600; wheel 400; wait 200; click Files for the factory; words");
    // most stand further down in the list, which is longer than the window
    out += &h.go("key F1; move 430 600; wheel 1000; wait 200; click All tools for parts; words");
    assert!(says(&out, "Make the files") && says(&out, "Commands and scripts") && says(&out, "All tools for parts"), "{out}");
}

/// An AI program that was connected in the window starts this one with a single word, and speaks with it.
#[test]
fn an_ai_program_gets_an_answer() {
    use std::io::Write;
    let h = Home::new("serve");
    let mut p = h.command(&["serve"]).stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped()).spawn().unwrap();
    p.stdin.take().unwrap().write_all(b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\",\"params\":{\"protocolVersion\":\"2025-06-18\",\"capabilities\":{},\"clientInfo\":{\"name\":\"test\",\"version\":\"1\"}}}\n").unwrap();
    let o = p.wait_with_output().unwrap();
    assert!(String::from_utf8_lossy(&o.stdout).contains("serverInfo"), "{o:?}");
}
