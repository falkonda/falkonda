mod common;

use common::*;
use ecad_team::{Same, Team, Way};
use std::path::Path;

const LM: &str = "Acme.kicad_symdir/LM358.kicad_sym";
const SOT: &str = "Acme.pretty/SOT.kicad_mod";

fn lm() -> String {
    symbol("LM358", "LM358", &[("1", "OUT", 5.08), ("2", "IN-", 2.54), ("3", "IN+", 0.0)])
}

/// Anna and Ben, who both have the same two parts from this place.
fn two(room: &Room, address: &str) -> (Team, Team) {
    let mut anna = room.join("Anna", address);
    write(anna.folder(), LM, &lm());
    write(anna.folder(), SOT, &footprint("SOT", &[("1", -1.0, 1.0), ("2", 1.0, 1.0)]));
    assert_eq!(sync(&mut anna).sent, 2);
    let ben = room.join("Ben", address);
    assert_eq!(ben.parts().len(), 2);
    let bare = |team: &Team| read(team.folder(), LM).split_whitespace().collect::<String>();
    assert!(bare(&ben) == bare(&anna));
    (anna, ben)
}

fn places(room: &Room) -> [String; 2] {
    [room.folder("shared").to_string_lossy().into_owned(), room.server()]
}

#[test]
fn two_changes_of_one_part_are_put_together() {
    let room = Room::new("together");
    for address in places(&room) {
        let (mut anna, mut ben) = two(&room, &address);
        change(&anna, LM, "\"IN-\"", "\"INVERTING\"");
        change(&ben, LM, "\"OUT\"", "\"OUTPUT\"");
        change(&ben, SOT, "size 1 1)", "size 1.2 1)");
        sync(&mut anna);
        let of_anna = sync(&mut ben).brought;
        assert_eq!((of_anna.len(), of_anna[0].who.as_str(), of_anna[0].id.as_str()), (1, "Anna", "Acme:LM358"));
        assert!(of_anna[0].what[0].contains("INVERTING"), "{:?}", of_anna[0].what);
        let of_ben = sync(&mut anna).brought;
        assert_eq!(of_ben.len(), 2);
        for team in [&anna, &ben] {
            let text = read(team.folder(), LM);
            assert!(text.contains("INVERTING") && text.contains("\"OUTPUT\""));
            assert!(team.part(LM).unwrap().clashes.is_empty());
            assert_eq!(team.waiting(), 0);
        }
        let history = anna.history(LM);
        let line: Vec<_> = history.iter().map(|c| (c.who.as_str(), c.way)).collect();
        assert_eq!(line.len(), 4, "{line:?}");
        assert!(line.contains(&("", Way::Together)) && line.contains(&("Ben", Way::Made)));
        std::fs::remove_dir_all(room.0.join("Anna")).unwrap();
        std::fs::remove_dir_all(room.0.join("Ben")).unwrap();
    }
}

#[test]
fn the_same_thing_changed_twice_is_told_and_can_be_decided() {
    let room = Room::new("clash");
    let (mut anna, mut ben) = two(&room, &places(&room)[0]);
    change(&anna, LM, "\"IN-\"", "\"NEG\"");
    sync(&mut anna);
    // Times are whole seconds, and a change is at least one later than what it follows.
    std::thread::sleep(std::time::Duration::from_millis(2100));
    change(&ben, LM, "\"IN-\"", "\"MINUS\"");

    let report = sync(&mut ben);
    assert_eq!(report.clashes.len(), 1);
    let clash = &report.clashes[0].clashes[0];
    assert!(clash.stays.contains("MINUS") && clash.other.contains("NEG"), "{clash:?}");
    assert_eq!(sync(&mut anna).clashes.len(), 1);
    assert!(read(anna.folder(), LM).contains("MINUS"));
    // Anna takes hers, and everybody has it then.
    anna.settle(LM, true).unwrap();
    sync(&mut anna);
    sync(&mut ben);
    for team in [&anna, &ben] {
        assert!(read(team.folder(), LM).contains("\"NEG\""));
        assert!(team.part(LM).unwrap().clashes.is_empty());
    }
    assert!(ben.settle(LM, false).is_err(), "nothing is open any more");
}

#[test]
fn what_stays_can_be_right() {
    let room = Room::new("right");
    let (mut anna, mut ben) = two(&room, &places(&room)[0]);
    change(&anna, LM, "\"IN-\"", "\"NEG\"");
    change(&ben, LM, "\"IN-\"", "\"MINUS\"");
    sync(&mut anna);
    sync(&mut ben);
    let before = ben.part(LM).unwrap().change.version;
    ben.settle(LM, false).unwrap();
    sync(&mut ben);
    sync(&mut anna);
    let now = anna.part(LM).unwrap();
    assert!(now.clashes.is_empty() && now.change.version == before);
}

#[test]
fn a_part_that_one_takes_out_and_the_other_changes_stays() {
    let room = Room::new("gone");
    let (mut anna, mut ben) = two(&room, &places(&room)[0]);
    anna.remove(LM).unwrap();
    change(&ben, LM, "\"OUT\"", "\"OUTPUT\"");
    sync(&mut anna);
    assert!(!anna.folder().join(LM).exists());
    assert_eq!(sync(&mut ben).clashes.len(), 1);
    sync(&mut anna);
    assert!(read(anna.folder(), LM).contains("OUTPUT"));
    anna.settle(LM, true).unwrap();
    sync(&mut anna);
    let news = sync(&mut ben).brought;
    assert!(news[0].is_gone && !ben.folder().join(LM).exists() && ben.part(LM).is_none());
    // Nothing is ever lost: it can come back.
    let old = ben.history(LM).into_iter().find(|c| c.version.is_some()).unwrap();
    ben.take(LM, &old.id).unwrap();
    assert!(ben.folder().join(LM).exists());
}

#[test]
fn a_folder_that_is_away_changes_nothing() {
    let room = Room::new("away");
    let shared = room.folder("shared");
    let (mut anna, mut ben) = two(&room, &shared.to_string_lossy());
    let hidden = room.0.join("unplugged");
    std::fs::rename(&shared, &hidden).unwrap();
    change(&anna, LM, "\"IN-\"", "\"NEG\"");
    // Not there, then there but empty, as the place of a drive that is not plugged in.
    for is_empty in [false, true] {
        if is_empty {
            std::fs::create_dir(&shared).unwrap();
        }
        let report = anna.sync().unwrap();
        assert!(report.away.is_some() && report.sent == 0);
        assert_eq!((anna.waiting(), anna.parts().len()), (1, 2));
        assert!(read(anna.folder(), LM).contains("NEG"));
    }
    assert_eq!(std::fs::read_dir(&shared).unwrap().count(), 0, "nothing is written there");
    drop(anna);
    let mut anna = Team::named(&room.0.join("Anna"), "acme").unwrap();
    assert!(anna.away.is_some() && anna.waiting() == 1, "it is still known the next day");
    std::fs::remove_dir(&shared).unwrap();
    std::fs::rename(&hidden, &shared).unwrap();
    assert_eq!(sync(&mut anna).sent, 1);
    assert_eq!(sync(&mut ben).brought.len(), 1);
    // Another library in its place is not touched either.
    std::fs::rename(&shared, &hidden).unwrap();
    std::fs::create_dir(&shared).unwrap();
    let other = room.join("Carl", &shared.to_string_lossy());
    assert!(ben.sync().unwrap_err().to_string().contains("another library"));
    assert_eq!(other.parts().len(), 0);
}

#[test]
fn a_server_that_is_away_changes_nothing() {
    let room = Room::new("server");
    let server = room.server();
    let (mut anna, mut ben) = two(&room, &server);
    let hidden = room.0.join("off");
    std::fs::rename(&server, &hidden).unwrap();
    change(&anna, LM, "\"IN-\"", "\"NEG\"");
    assert!(anna.sync().unwrap().away.is_some());
    assert_eq!(anna.waiting(), 1);
    std::fs::rename(&hidden, &server).unwrap();
    assert_eq!(sync(&mut anna).sent, 1);
    sync(&mut ben);
    assert!(read(ben.folder(), LM).contains("NEG"));
}

#[test]
fn approval_is_for_what_was_seen() {
    let room = Room::new("approved");
    let (mut anna, mut ben) = two(&room, &places(&room)[0]);
    let seen = anna.part(LM).unwrap().change.version.unwrap();
    assert_eq!(anna.approve(LM, Some(&seen), true, "checked with the data sheet").unwrap(), ["Acme:LM358"]);
    sync(&mut anna);
    sync(&mut ben);
    let mark = ben.part(LM).unwrap().approved.unwrap();
    assert_eq!((mark.who.as_str(), mark.note.as_str()), ("Anna", "checked with the data sheet"));
    change(&ben, LM, "\"OUT\"", "\"OUTPUT\"");
    sync(&mut ben);
    sync(&mut anna);
    let now = anna.part(LM).unwrap();
    assert!(now.approved.is_none() && now.was_approved);
    assert!(anna.approve(LM, Some(&seen), true, "").is_err(), "she has not seen the new one");
    // The older version is still a good one.
    let first = anna.history(LM).pop().unwrap();
    assert!(anna.approval(&first).is_some());
    anna.take(LM, &first.id).unwrap();
    assert!(anna.part(LM).unwrap().approved.is_some());
    anna.approve(LM, None, false, "").unwrap();
    assert!(anna.part(LM).unwrap().approved.is_none());
}

#[test]
fn other_programs_may_change_the_shared_folder() {
    let room = Room::new("outside");
    let shared = room.folder("shared");
    let (mut anna, _) = two(&room, &shared.to_string_lossy());
    change(&anna, LM, "\"OUT\"", "\"OUTPUT\"");
    let text = read(&shared, LM).replacen("\"IN-\"", "\"NEG\"", 1);
    write(&shared, LM, &text);
    write(&shared, "Acme.pretty/New.kicad_mod", &footprint("New", &[("1", 0.0, 1.0)]));
    write(&shared, "Acme.pretty/Half.kicad_mod", "(footprint \"Half\" (layer");
    let report = sync(&mut anna);
    assert_eq!(report.brought.len(), 2);
    assert!(report.notes.iter().any(|n| n.contains("Half")), "{:?}", report.notes);
    for folder in [anna.folder(), &shared] {
        let text = read(folder, LM);
        assert!(text.contains("\"NEG\"") && text.contains("\"OUTPUT\""));
    }
    assert_eq!(anna.history("Acme.pretty/New.kicad_mod")[0].way, Way::Outside);
    assert_eq!(read(&shared, "Acme.pretty/Half.kicad_mod"), "(footprint \"Half\" (layer");
}

#[test]
fn nothing_is_said_twice() {
    let room = Room::new("quiet");
    for address in places(&room) {
        let (mut anna, mut ben) = two(&room, &address);
        for turn in 0..4 {
            let report = sync(if turn % 2 == 0 { &mut ben } else { &mut anna });
            assert_eq!((report.brought.len(), report.sent, report.notes.len()), (0, 0, 0), "{report:?}");
        }
        assert_eq!(anna.history(LM).len(), 1);
        std::fs::remove_dir_all(room.0.join("Anna")).unwrap();
        std::fs::remove_dir_all(room.0.join("Ben")).unwrap();
    }
}

#[test]
fn parts_are_put_in_with_their_footprints() {
    let room = Room::new("put");
    let (mut anna, _) = two(&room, &places(&room)[0]);
    let own = room.0.join("Anna");
    let text = symbol("NE555", "NE555", &[("1", "GND", 0.0)]).replace("\"Footprint\" \"\"", "\"Footprint\" \"My_Parts:SOT\"");
    write(&own, "My_Parts.kicad_symdir/NE555.kicad_sym", &text);
    let other = footprint("SOT", &[("1", -1.0, 1.5), ("2", 1.0, 1.5)]);
    let body = own.join("body.step");
    std::fs::write(&body, "ISO-10303-21;").unwrap();
    let model = format!("(model \"{}\" (offset (xyz 0 0 0)) (scale (xyz 1 1 1)) (rotate (xyz 0 0 0))))", body.display().to_string().replace('\\', "\\\\"));
    write(&own, "My_Parts.pretty/SOT.kicad_mod", &format!("{}{model}", other.strip_suffix(')').unwrap()));
    let places = ecad_library::Places { own: own.clone(), built_in: false, ..ecad_library::Places::of_user(&room.0) };
    let libraries = ecad_library::Libraries::with(&places);
    let ids = ["My_Parts:NE555".to_owned()];
    // The team has another footprint of this name, so nothing happens without a word.
    let put = anna.put(&libraries, &ids, None, Same::Ask, None).unwrap();
    assert!(put.done.is_empty() && put.refused[0].id == "Acme:SOT" && !put.refused[0].what.is_empty());
    assert_eq!(anna.parts().len(), 2);
    let put = anna.put(&libraries, &ids, None, Same::Both, None).unwrap();
    assert_eq!(put.done.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), ["Acme:SOT_2", "Acme:NE555"]);
    assert!(read(anna.folder(), "Acme.kicad_symdir/NE555.kicad_sym").contains("Acme:SOT_2"));
    let stored = read(anna.folder(), "Acme.pretty/SOT_2.kicad_mod");
    assert!(stored.contains("kicad-embed://body.step") && !stored.contains("Anna"), "{stored}");
    let found = ecad_library::Libraries::with(&places);
    let row = found.symbols.iter().find(|l| l.name == "Acme").unwrap();
    assert_eq!((row.scope, row.description.as_str()), (ecad_library::Scope::Team, "Shared with Acme"));
    found.footprint("Acme:SOT_2").unwrap();
    // Approving a symbol means its footprint, too.
    assert_eq!(anna.approve("Acme.kicad_symdir/NE555.kicad_sym", None, true, "").unwrap(), ["Acme:NE555", "Acme:SOT_2"]);
}

#[test]
fn saving_what_somebody_else_changed_meanwhile() {
    let room = Room::new("save");
    let (mut anna, mut ben) = two(&room, &places(&room)[0]);
    let begun = anna.text_of(LM).unwrap();
    change(&ben, LM, "\"OUT\"", "\"OUTPUT\"");
    sync(&mut ben);
    sync(&mut anna);
    anna.save(LM, &begun, &begun.replace("\"IN-\"", "\"NEG\"")).unwrap();
    let text = read(anna.folder(), LM);
    assert!(text.contains("\"OUTPUT\"") && text.contains("\"NEG\""));
}

#[test]
fn leaving_and_joining_again() {
    let room = Room::new("leave");
    let shared = room.folder("shared");
    let (mut anna, ben) = two(&room, &shared.to_string_lossy());
    assert!(Team::join(&room.0.join("Anna"), &shared.to_string_lossy(), "", "Anna").is_err(), "she is in it");
    change(&anna, LM, "\"OUT\"", "\"OUTPUT\"");
    anna.look().unwrap();
    let folder = anna.folder().to_owned();
    assert!(anna.leave(false).is_err() && folder.exists());
    Team::open(&folder).unwrap().leave(true).unwrap();
    assert!(!folder.exists() && shared.join(LM).exists());
    assert_eq!(room.join("Anna", &shared.to_string_lossy()).parts().len(), 2);
    drop(ben);
    // Not between the files of others.
    let desk = room.folder("desk");
    std::fs::write(desk.join("letter.txt"), "").unwrap();
    let team = room.join("Dora", &desk.to_string_lossy());
    assert_eq!(Path::new(&team.address), desk.join("Acme"));
    assert!(Team::join(&room.folder("Eva"), "/no/such/place", "", "").is_err());
}

#[test]
fn a_place_that_can_only_be_read() {
    let room = Room::new("read");
    let shared = room.folder("shared");
    let (mut anna, mut ben) = two(&room, &shared.to_string_lossy());
    let set = |mode: u32| {
        let mut open = vec![shared.clone()];
        while let Some(path) = open.pop() {
            if path.is_dir() {
                open.extend(std::fs::read_dir(&path).unwrap().map(|e| e.unwrap().path()));
                #[cfg(unix)]
                std::fs::set_permissions(&path, std::os::unix::fs::PermissionsExt::from_mode(mode)).unwrap();
            }
        }
    };
    set(0o555);
    // Whoever runs everything as root, or on Windows, cannot try this.
    if std::fs::write(shared.join("try"), "").is_ok() {
        return;
    }
    change(&anna, LM, "\"OUT\"", "\"OUTPUT\"");
    let report = sync(&mut anna);
    assert!(report.sent == 0 && report.notes[0].contains("not change it"), "{report:?}");
    assert_eq!(anna.waiting(), 1);
    set(0o755);
    assert_eq!(sync(&mut anna).sent, 1);
    assert_eq!(sync(&mut ben).brought.len(), 1);
}
