//! What the skill for AIs says has to work: its commands are run here as they stand there.
use falkonda::skill::WHOLE as PAGE;
use std::path::{Path, PathBuf};
use std::process::Command;

struct Home(PathBuf);
impl Drop for Home { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); } }
impl Home {
    fn new(name: &str) -> Self {
        let p = std::env::temp_dir().join(format!("falkonda-skill-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        Home(p)
    }
    fn call(&self, args: &[&str]) -> (bool, String) {
        let o = Command::new(env!("CARGO_BIN_EXE_ecad")).args(args).current_dir(&self.0).env("CAD_HOME", self.0.join("cad")).env("HOME", &self.0).env("USERPROFILE", &self.0).env("XDG_STATE_HOME", self.0.join("state")).env("XDG_DATA_HOME", self.0.join("data")).env("XDG_CONFIG_HOME", self.0.join("config")).output().unwrap();
        (o.status.success(), String::from_utf8_lossy(&o.stdout).into_owned() + &String::from_utf8_lossy(&o.stderr))
    }
    #[track_caller]
    fn does(&self, args: &[&str]) -> String { let (well, said) = self.call(args); assert!(well, "{args:?}: {said}"); said }
}

const WHOLE: &str = PAGE.text;
fn blocks(kind: &str) -> Vec<&'static str> { WHOLE.split(&format!("```{kind}\n")).skip(1).map(|b| b.split("```").next().unwrap()).collect() }
/// The words of all `--do "..."`, without what draws a picture: not every computer that runs this has a card for that.
fn scripts() -> Vec<String> {
    let all = blocks("sh").into_iter().flat_map(str::lines).filter_map(|l| l.split_once("--do \"")?.1.strip_suffix('"'));
    all.map(|s| s.split(';').map(str::trim).filter(|c| !c.starts_with("shot ")).collect::<Vec<_>>().join("; ")).collect()
}

#[test]
fn a_case_as_the_skill_says_it() {
    let h = Home::new("case");
    std::fs::copy(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/boards/sensor.kicad_pcb"), h.0.join("board.kicad_pcb")).unwrap();
    let all: Vec<_> = scripts().into_iter().filter(|s| s.starts_with("open board")).collect();
    assert_eq!(all.len(), 2);
    let said = h.does(&["--size", "1600x2000", "--do", &all[0]]);
    // what the skill speaks of stands in the card
    for w in ["Walls", "Floor", "Lid", "USB-C J1", "Close the lid", "Give it another size", "To buy", "Looked at"] { assert!(WHOLE.contains(w) && said.lines().any(|l| l.ends_with(w)), "{w}: {said}"); }
    let said = h.does(&["--size", "1600x2000", "--do", &all[1]]);
    assert!(said.contains("67 × 47"), "{said}");
    for f in ["case.3mf", "case.step"] { assert!(std::fs::metadata(h.0.join(f)).unwrap().len() > 10_000, "{f}"); }
    h.does(&["--size", "1600x2000", "--do", "open board.kicad_pcb; click Make a case; wait 1500; beside USB-C J1; click Close the lid; wait 1500; click Give it another size; set Width = 80; click Change the board; wait 500; key Ctrl S"]);
    let board = std::fs::read_to_string(h.0.join("board.kicad_pcb")).unwrap();
    assert_ne!(board, include_str!("boards/sensor.kicad_pcb"), "the board did not change");
}

#[test]
fn a_part_as_the_skill_says_it() {
    let h = Home::new("part");
    std::fs::write(h.0.join("holder.kern"), blocks("kern")[0]).unwrap();
    let said = h.does(&["run", "holder.kern", "--out", "made"]);
    assert!(said.contains("valid") && said.contains("18 faces"), "{said}");
    for f in ["holder.step", "holder.3mf", "holder.png"] { assert!(h.0.join("made").join(f).is_file(), "{f}"); }
    // line by line, for a part that can be changed in the window
    let typed = scripts().into_iter().find(|s| s.contains("New project")).unwrap();
    let said = h.does(&["--do", &typed]);
    assert!(said.contains("4 edges rounded") && said.contains("4 holes"), "{said}");
    // a mistake is told as it is, and no other way to draw is tried
    std::fs::write(h.0.join("bad.kern"), "b=box(1,2,3)\nb.fillet(9)\n").unwrap();
    let (well, said) = h.call(&["run", "bad.kern"]);
    assert!(!well && said.contains("line 2") && !said.contains("window"), "{said}");
}

#[test]
fn ai_programs_get_to_know_it() {
    let h = Home::new("ai");
    let said = h.does(&["skill"]);
    assert_eq!(said, WHOLE);
    assert!(h.does(&["skill", "ecad"]).contains("name: ecad"));
    h.does(&["skill", "--install"]);
    for p in [".agents/skills/falkonda", ".agents/skills/ecad", ".claude/skills/falkonda", ".claude/skills/ecad"] { assert!(h.0.join(p).join("SKILL.md").is_file(), "{p}"); }
    h.does(&["skill", "--remove"]);
    assert!(!h.0.join(".claude/skills/falkonda").exists());
}
