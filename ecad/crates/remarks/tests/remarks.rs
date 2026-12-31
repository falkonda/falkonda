use ecad_board::Board;
use ecad_geom::pt;
use ecad_remarks::{Event, Half, How, Place, Remarks, Seen, What, Where, on_board, path_for, stands};
use std::path::{Path, PathBuf};
use std::process::Command;

const BLINKER: &str = include_str!("../../app/courses/blinker.kicad_pcb");

fn board() -> Board {
    Board::parse(BLINKER.to_owned()).unwrap()
}

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ecad-remarks-{name}-{}", std::process::id()));
    _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn say(text: &str, place: Option<Place>) -> What {
    What::Remark { place, text: text.to_owned() }
}

fn at(mut e: Event, minute: u32) -> Event {
    e.time = format!("2026-12-31T10:{minute:02}:00Z");
    e
}

#[test]
fn a_remark_with_answers_comes_back_from_the_file() {
    let dir = folder("back");
    let design = dir.join("a.kicad_pcb");
    let board = board();
    let words = "Why \"10 kΩ\"?\nSee (the) data sheet \\ page 3";
    let place = on_board(&board, pt(12_345_678, -9_000_000), true, None);
    let mut all = Remarks::default();
    let first = at(Event::new("Ann", say(words, Some(place.clone()))), 1);
    let id = first.id.clone();
    all.add(&design, first).unwrap();
    all.add(&design, at(Event::new("Ben", What::Answer { to: id.clone(), text: "It is a pull-up".into() }), 2)).unwrap();
    all.add(&design, at(Event::new("Ben", say("About it all", None)), 3)).unwrap();
    all.add(&design, at(Event::new("Ann", What::Done { to: id.clone(), is_done: true }), 4)).unwrap();
    let read = Remarks::load(&design).unwrap();
    assert_eq!(read, all);
    let got = read.all();
    assert_eq!((got.len(), read.open()), (2, 1));
    assert_eq!((got[0].text.as_str(), got[0].place.as_ref(), got[0].by.as_str()), (words, Some(&place), "Ann"));
    assert_eq!(got[0].answers[0].text, "It is a pull-up");
    assert_eq!(got[0].done.as_ref().unwrap().0, "Ann");
    // Open again, and the other one away.
    all.add(&design, at(Event::new("Ben", What::Done { to: id, is_done: false }), 5)).unwrap();
    all.add(&design, at(Event::new("Ben", What::Away { to: got[1].id.clone(), is_away: true }), 6)).unwrap();
    let got = all.all();
    assert_eq!((got.len(), got[0].done.is_none()), (1, true));
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1, "nothing else is left there");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn what_is_newer_or_foreign_is_kept() {
    let new = "(falkonda_remarks (version 1))\n(drawing \"x\" (by \"Z\") 1 2 3)\n";
    assert!(Remarks::parse(new).write().contains("(drawing \"x\" (by \"Z\") 1 2 3)"));
    let dir = folder("foreign");
    let design = dir.join("a.kicad_pcb");
    std::fs::write(path_for(&design), "my own notes").unwrap();
    let mut all = Remarks::default();
    assert!(all.add(&design, Event::new("Ann", say("x", None))).is_err());
    assert_eq!(std::fs::read_to_string(path_for(&design)).unwrap(), "my own notes");
    std::fs::remove_dir_all(dir).unwrap();
}

fn git(dir: &Path, words: &[&str]) -> bool {
    let own = ["-c", "user.name=T", "-c", "user.email=t@example.com", "-c", "init.defaultBranch=main", "-c", "commit.gpgsign=false"];
    Command::new("git").arg("-C").arg(dir).args(own).args(words).output().unwrap().status.success()
}

#[test]
fn git_puts_together_what_two_people_wrote() {
    for is_taught in [true, false] {
        let dir = folder(if is_taught { "git" } else { "git-untaught" });
        let design = dir.join("a.kicad_pcb");
        assert!(git(&dir, &["init"]));
        let mut all = Remarks::default();
        let first = at(Event::new("Ann", say("first", None)), 0);
        let id = first.id.clone();
        all.add(&design, first).unwrap();
        assert_eq!(std::fs::read_to_string(dir.join(".gitattributes")).unwrap(), "*.remarks merge=union\n");
        if !is_taught {
            std::fs::remove_file(dir.join(".gitattributes")).unwrap();
        }
        assert!(git(&dir, &["add", "."]) && git(&dir, &["commit", "-m", "1"]));
        // Both answer the same remark, and both write one of their own.
        for (name, minute) in [("Ben", 10), ("Cleo", 20)] {
            assert!(git(&dir, &["checkout", "-b", name, "main"]));
            let mut own = Remarks::default();
            for i in 0..5 {
                own.add(&design, at(Event::new(name, What::Answer { to: id.clone(), text: format!("{name} {i}") }), minute + i)).unwrap();
            }
            own.add(&design, at(Event::new(name, say(name, None)), minute)).unwrap();
            assert!(git(&dir, &["commit", "-am", name]));
        }
        assert_eq!(git(&dir, &["merge", "Ben", "-m", "both"]), is_taught);
        let got = Remarks::load(&design).unwrap().all();
        assert_eq!(got.iter().map(|r| r.text.as_str()).collect::<Vec<_>>(), ["first", "Ben", "Cleo"]);
        assert_eq!(got[0].answers.len(), 10);
        std::fs::remove_dir_all(dir).unwrap();
    }
}

#[test]
fn a_remark_goes_along_with_its_part() {
    let mut board = board();
    let f = board.footprint("U1").unwrap();
    let (node, was) = (f.node, f.transform.translate);
    let place = on_board(&board, was + pt(1_000_000, 0), false, Some(f));
    assert_eq!(stands(&place, Some(&board), None).unwrap().at, was + pt(1_000_000, 0));
    board.edit("Move", |e| {
        e.rotate(&[node], was, ecad_geom::Angle(90.0))?;
        e.translate(&[node], pt(50_000_000, 60_000_000) - was)
    }).unwrap();
    let now = stands(&place, Some(&board), None).unwrap();
    // A quarter turn against the clock takes what was right of the middle to above it.
    assert_eq!((now.at, now.part.as_deref(), now.is_gone), (pt(50_000_000, 59_000_000), Some("U1"), false));
    board.edit("Delete", |e| e.delete(&[node])).unwrap();
    let now = stands(&place, Some(&board), None).unwrap();
    assert_eq!((now.at, now.is_gone), (was + pt(1_000_000, 0), true));
    // The schematic is not there.
    let page = Place { on: Where::Page("a.kicad_sch".into()), at: was, with: None };
    assert!(stands(&page, Some(&board), None).is_none());
}

#[test]
fn a_tick_gets_old_when_what_it_is_about_changes() {
    let mut board = board();
    let mut all = Remarks::default();
    let dir = folder("review");
    let design = dir.join("a.kicad_pcb");
    let seen = Seen::of(Some(&board), None);
    let ready = all.review(&seen);
    assert!(!ready.is_begun() && ready.points.len() >= 18);
    all.add(&design, Event::new("Ann", What::Point { half: Half::Board, text: "The logo is on it".into() })).unwrap();
    for p in all.review(&seen).points {
        let how = if p.half == Half::Schematic { How::Skip } else { How::Good };
        let seen = seen.on(p.half, p.only_places).unwrap_or_default();
        all.add(&design, Event::new("Ann", What::Tick { to: p.id, how, seen, text: String::new() })).unwrap();
    }
    let done = all.review(&seen);
    assert_eq!(done.settled(), done.points.len());
    // A track is wider: that has nothing to do with where parts are.
    let track = board.tracks[0].node;
    board.edit("Width", |e| e.set_width(track, 400_000)).unwrap();
    let now = all.review(&Seen::of(Some(&board), None));
    let old = |id: &str| now.points.iter().find(|p| p.id == id).unwrap().tick.as_ref().unwrap().is_old;
    assert!(old("board-wide") && !old("board-size") && !old("schematic-buy"));
    assert!(now.points.iter().any(|p| p.is_own && p.tick.as_ref().unwrap().is_old));
    // The same board, written and read again, is the same.
    let again = Board::parse(board.doc.write(Default::default())).unwrap();
    assert_eq!(Seen::of(Some(&again), None), Seen::of(Some(&board), None));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn what_is_said_last_counts_also_within_one_moment() {
    let dir = folder("moment");
    let design = dir.join("a.kicad_pcb");
    let mut all = Remarks::default();
    let now = Event::new("Ann", say("0", None)).time;
    let mut write = |what, time: &str| {
        let event = Event { time: time.to_owned(), ..Event::new("Ann", what) };
        all.add(&design, event).unwrap();
    };
    for i in 0..20 {
        write(say(&i.to_string(), None), &now);
    }
    let tick = |how| What::Tick { to: "board-mains".into(), how, seen: String::new(), text: String::new() };
    for how in [How::Wrong, How::Good].repeat(10) {
        write(tick(how), &now);
    }
    // The clock of this one is an hour behind.
    write(tick(How::Skip), "2026-01-01T00:00:00.000000Z");
    let read = Remarks::load(&design).unwrap();
    let said: Vec<String> = read.all().into_iter().map(|r| r.text).collect();
    assert_eq!(said, (0..20).map(|i| i.to_string()).collect::<Vec<_>>());
    let review = read.review(&Seen::default());
    let point = review.points.iter().find(|p| p.id == "board-mains").unwrap();
    assert_eq!(point.tick.as_ref().unwrap().how, How::Skip);
    std::fs::remove_dir_all(dir).unwrap();
}
