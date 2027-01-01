//! Usage numbers: off at first, and shown word for word. Nothing is sent here.
use crate::walk::Desk;

fn desk(name: &str) -> Desk {
    let mut d = Desk::new(name);
    let about = ecad_count::About { version: "0.9.0".into(), system: "Ubuntu 24.04".into() };
    d.s.f.app.counts.of = Some(ecad_count::Counts::new(d.home.join("counts"), about));
    d
}

#[test]
fn nobody_is_asked_while_there_is_no_server() {
    let mut d = Desk::new("counts-none");
    d.go("key Ctrl ,");
    assert!(!d.says("Usage numbers"));
}

#[test]
fn it_starts_off_and_a_no_deletes_it() {
    let mut d = desk("counts-switch");
    let on = |d: &Desk| d.s.f.app.counts.of.as_ref().unwrap().is_on();
    d.go("click Find or do anything; type telemetry; key Enter");
    assert!(d.says("What is never sent") && !on(&d));
    d.go("click Show what is sent");
    assert!(d.says("\"system\": \"Ubuntu 24.04\",") && d.says("\"tools\": {},") && !on(&d));
    d.go("click Send usage numbers");
    assert!(on(&d));
    d.go("click Send usage numbers");
    assert!(!on(&d) && !d.home.join("counts/days.json").exists());
}

/// The server refuses a message with any other letters in it.
#[test]
fn names_of_tools_can_be_sent() {
    for t in crate::table::TOOLS { assert!(t.name.english().len() <= 80 && t.name.english().bytes().all(|b| (b' '..=b'~').contains(&b) && !b"<>\"\\{}".contains(&b)), "{}", t.name.english()); }
}

/// Run with `SHOTS=folder` to look at it.
#[test]
#[ignore]
fn pictures() {
    let to = std::env::var("SHOTS").unwrap();
    let mut d = desk("counts-pictures");
    d.go(&format!("key Ctrl ,; click Usage numbers; wait 50; shot {to}/counts-1.png; click Send usage numbers; click Show what is sent; wait 300; shot {to}/counts-2.png"));
}
