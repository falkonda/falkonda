//! The command `ecad` of this program: what the window's half knows, and what the board app's own knows.

use std::process::Command;

fn ecad(words: &[&str]) -> String {
    let done = Command::new(env!("CARGO_BIN_EXE_ecad")).args(words).output().unwrap();
    assert!(done.status.success(), "{words:?}: {}", String::from_utf8_lossy(&done.stderr));
    String::from_utf8(done.stdout).unwrap()
}

#[test]
fn speed_and_the_other_commands_reach_the_right_place() {
    let board = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/boards/light.kicad_pcb");
    let speed = ecad(&["speed", board, "--no-card", "--only", "look"]);
    assert!(speed.contains("Open the board") && speed.contains("longest"), "{speed}");
    assert!(ecad(&["help"]).contains("ecad speed BOARD"));
}
