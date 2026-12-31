//! Nets that meet at one place.

use crate::person::Person;
use ecad_app::app::Command;
use ecad_schematic::Nets;

#[test]
fn ticked_nets_meet_in_a_new_part() {
    let (mut p, dir) = Person::with_schematic("tie");
    p.app.run(Command::NetTie);
    p.wait(0.2);
    let tied = p.app.tied().expect("the page is open").len();
    assert_eq!(tied, 0, "there is only one ground");
    let names: Vec<String> = {
        let pages = p.doc().pages.as_ref().unwrap();
        let all = ecad_helper::star::joinable(&pages.design, &pages.nets, pages.sheet);
        all.into_iter().take(2).map(|j| j.name).collect()
    };
    for name in &names {
        p.clicks_button(&format!("tie {name}"));
    }
    p.wait(0.1);
    assert_eq!(p.app.tied().unwrap(), names);
    p.clicks_button("Draw it");
    p.waits_until("the net tie", |p| p.app.notice.as_ref().is_some_and(|n| n.text.contains("Drew NT1")));
    let design = &p.doc().pages.as_ref().unwrap().design;
    let nets = Nets::new(design);
    for name in &names {
        let net = nets.all.iter().find(|n| n.name == *name).unwrap();
        assert!(net.nodes.iter().any(|n| n.reference == "NT1"), "{name}");
    }
    std::fs::remove_dir_all(dir).unwrap();
}
