//! Many people change the same parts at once, in any order, and nothing of it may be lost.

mod common;

use common::*;
use ecad_team::Team;
use std::collections::HashSet;

/// Always the same numbers, so that a failure can be looked at.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % sides as u64) as usize
    }
}

const PARTS: [&str; 3] = ["Acme.kicad_symdir/A.kicad_sym", "Acme.kicad_symdir/B.kicad_sym", "Acme.pretty/C.kicad_mod"];

/// Adds something that only this change has.
fn add(team: &Team, part: &str, number: usize) {
    let text = read(team.folder(), part);
    let word = format!("\"N{number}\"");
    let text = match part.ends_with("mod") {
        true => format!("{} (pad {word} smd rect (at {number} 5) (size 1 1) (layers \"F.Cu\")))", text.trim_end().strip_suffix(')').unwrap()),
        false => {
            let pin = format!("(pin input line (at 7.62 {number} 180) (length 2.54) (name \"X\") (number {word}))");
            let at = text.find("(pin ").unwrap();
            format!("{}{pin}{}", &text[..at], &text[at..])
        }
    };
    write(team.folder(), part, &text);
}

/// Gives the number of changes and of those that were put together.
fn crowd(room: &Room, address: &str, people: usize, rounds: usize, seed: u64) -> (usize, usize) {
    let mut dice = Dice(seed);
    let mut all: Vec<Team> = (0..people).map(|i| room.join(&format!("P{i}"), address)).collect();
    write(all[0].folder(), PARTS[0], &symbol("A", "A", &[("1", "OUT", 0.0)]));
    write(all[0].folder(), PARTS[1], &symbol("B", "B", &[("1", "OUT", 0.0)]));
    write(all[0].folder(), PARTS[2], &footprint("C", &[("1", 0.0, 1.0)]));
    all.iter_mut().for_each(|t| drop(sync(t)));
    let mut added: Vec<HashSet<usize>> = vec![HashSet::new(); PARTS.len()];
    for number in 0..rounds {
        let who = dice.roll(people);
        match dice.roll(5) {
            0..3 => {
                let part = dice.roll(PARTS.len());
                add(&all[who], PARTS[part], number + 100);
                added[part].insert(number + 100);
                if dice.roll(2) == 0 {
                    all[who].look().unwrap();
                }
            }
            _ => drop(sync(&mut all[who])),
        }
    }
    for _ in 0..3 {
        all.iter_mut().for_each(|t| drop(sync(t)));
    }
    let quiet = all.iter_mut().map(sync).all(|r| r.sent == 0 && r.brought.is_empty());
    assert!(quiet, "it comes to rest");
    for (part, numbers) in PARTS.iter().zip(&added) {
        let version = |t: &Team| t.part(part).unwrap().change.version;
        assert!(all.iter().all(|t| version(t) == version(&all[0])), "all have the same {part}");
        for team in &all {
            let text = read(team.folder(), part);
            for n in numbers {
                assert_eq!(text.matches(&format!("\"N{n}\"")).count(), 1, "{n} of {part} at {}", team.who);
            }
        }
    }
    let together = PARTS.iter().flat_map(|p| all[0].history(p)).filter(|c| c.way == ecad_team::Way::Together).count();
    (added.iter().map(HashSet::len).sum(), together)
}

#[test]
fn nothing_is_lost_in_a_folder() {
    let mut sum = (0, 0);
    for seed in 1..=std::env::var("ECAD_SEEDS").map_or(6, |n| n.parse().unwrap()) {
        let room = Room::new(&format!("crowd-{seed}"));
        let shared = room.folder("shared").to_string_lossy().into_owned();
        let (changes, together) = crowd(&room, &shared, 4, 60, seed * 7919);
        sum = (sum.0 + changes, sum.1 + together);
    }
    println!("folder: {} changes by 4 people, {} times put together", sum.0, sum.1);
    assert!(sum.1 > 20);
}

#[test]
fn nothing_is_lost_in_git() {
    let room = Room::new("crowd-git");
    let server = room.server();
    let (changes, together) = crowd(&room, &server, 3, 50, 104_729);
    println!("git: {changes} changes by 3 people, {together} times put together");
    assert!(together > 3);
}

/// Everybody syncs at the same moment, which is what a server in an office sees at nine.
#[test]
fn all_at_the_same_time() {
    for is_git in [false, true] {
        let room = Room::new(&format!("rush-{is_git}"));
        let address = if is_git { room.server() } else { room.folder("shared").to_string_lossy().into_owned() };
        let mut all: Vec<Team> = (0..4).map(|i| room.join(&format!("P{i}"), &address)).collect();
        write(all[0].folder(), PARTS[0], &symbol("A", "A", &[("1", "OUT", 0.0)]));
        all.iter_mut().for_each(|t| drop(sync(t)));
        for round in 0..3 {
            all.iter().enumerate().for_each(|(i, t)| add(t, PARTS[0], 100 + round * 10 + i));
            std::thread::scope(|s| all.iter_mut().for_each(|t| drop(s.spawn(|| drop(t.sync().unwrap())))));
        }
        for _ in 0..3 {
            all.iter_mut().for_each(|t| drop(sync(t)));
        }
        for team in &all {
            let text = read(team.folder(), PARTS[0]);
            let count = (0..3).flat_map(|r| (0..4).map(move |i| 100 + r * 10 + i)).filter(|n| text.contains(&format!("\"N{n}\""))).count();
            assert_eq!(count, 12, "git: {is_git}");
        }
    }
}
