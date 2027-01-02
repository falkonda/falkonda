//! Two hundred random changes, each found and named; nothing found where nothing is; and the changes of two people put together.
mod common;
use app_differ::{At, Kind, Winner, compare, merge, summary};
use app_doc::Project;
use common::{Dice, Edit, KINDS, change, project};

#[test]
fn what_is_the_same_differs_in_nothing() {
    let p = project();
    assert_eq!(Project::read(&p.write()).unwrap(), p, "the example can be saved");
    assert_eq!(compare(&p, &p.clone()), []);
    assert_eq!(compare(&p, &Project::read(&p.write()).unwrap()), []);
    assert_eq!(summary(&[]), "No difference");
}

#[test]
fn every_change_is_found_and_named() {
    let base = project();
    let (mut n, mut d, mut met, mut bad) = (0, Dice(7), vec![0; KINDS], vec![]);
    for round in 0..400 {
        let which = round % KINDS;
        let mut p = base.clone();
        let Some(e) = change(&mut p, which, &format!("t{round}"), &mut d) else { continue };
        if p == base { continue; }
        n += 1;
        met[which] += 1;
        let p = Project::read(&p.write()).unwrap_or_else(|w| panic!("{}: {}", e.what, w.english()));
        let l = compare(&base, &p);
        let hit = l.iter().find(|c| c.kind == e.kind && e.at.as_ref().is_none_or(|a| *a == c.at) && c.words.english().contains(&e.words));
        // a set of gears is parts, places and links as well
        if hit.is_none() || l.len() > (if e.kind == Kind::Gear { 24 } else { 2 }) || l.iter().any(|c| c.name.is_empty()) { bad.push(format!("{}: {l:?}", e.what)); }
        // the other way around as many things differ
        let back = compare(&p, &base);
        if back.len() != l.len() { bad.push(format!("{}, back: {back:?} instead of {l:?}", e.what)); }
    }
    assert!(bad.is_empty(), "{} of {n}:\n{}", bad.len(), bad.join("\n"));
    assert!(n >= 200 && met.iter().all(|m| *m > 0), "{n} changes, {met:?}");
    println!("{n} changes, all found");
}

/// `few`: of a few kinds only, so that two people often change the same.
fn some(base: &Project, who: &str, d: &mut Dice, few: Option<usize>) -> (Project, Vec<Edit>) {
    let (mut p, mut l) = (base.clone(), vec![]);
    for i in 0..1 + d.below(4) { let w = if let Some(f) = few { (f + d.below(4)) % KINDS } else { d.below(KINDS) }; let before = p.clone(); match change(&mut p, w, &format!("{who}{i}"), d) { Some(e) => l.push(e), None => p = before } }
    // what was undone by a later one of the same person is no change
    let (part, robot) = (p.items[0].part().unwrap(), p.items.iter().find_map(|i| i.assembly()).unwrap());
    l.retain(|e| (e.holds)(&p) && !(e.holds)(base) && e.about.0.iter().all(|s| part.step(*s).is_some()) && e.about.1.iter().all(|c| robot.comps.contains_key(c)));
    (p, l)
}

/// Somebody changed a thing and then took it out; the other one kept it, and that is said.
fn gone(l: &[Edit], r: &app_differ::Merged) -> bool { l.iter().any(|e| e.what.contains("taken out")) && r.clashes.iter().any(|c| c.mine.english() == "taken out" || c.theirs.english() == "taken out") }

#[test]
fn no_change_of_two_people_is_lost() {
    let base = project();
    let (mut d, mut bad, mut told, mut kept, mut mixed) = (Dice(std::env::var("DICE").ok().and_then(|d| d.parse().ok()).unwrap_or(11)), vec![], 0, 0, 0);
    const PAIRS: usize = 1200;
    for round in 0..PAIRS {
        let few = (round % 2 == 1).then_some(round / 2 % KINDS);
        let ((m, a), (t, b)) = (some(&base, "m", &mut d, few), some(&base, "t", &mut d, few));
        for winner in [Winner::Mine, Winner::Theirs] {
            let r = merge(&base, &m, &t, winner);
            if let Err(w) = Project::read(&r.project.write()) { bad.push(format!("{round}: cannot be read, {}", w.english())); continue; }
            mixed += usize::from(r.mixed);
            for (e, mine) in a.iter().map(|e| (e, true)).chain(b.iter().map(|e| (e, false))) {
                if (e.holds)(&r.project) { kept += 1; } else if r.clashes.iter().any(|c| match (&e.at, &c.at) { (Some(At::Param(a)), At::Param(_)) => c.say().english().contains(a.as_str()) || e.words.len() > 1 && c.say().english().contains(&e.words), // a copy that is only there with the longer one of two patterns
                    (Some(At::Comp(_)), At::Many(_)) => c.what.english().contains(", N") || c.what.english().contains("Count"),
                    (Some(At::Comp(_)), At::Setup(_)) => e.what.starts_with("size shown"), (None, At::Note(_)) => e.what.starts_with("new note"), (None, At::Cable(_)) => e.what.starts_with("new cable"), (None, At::Duty(_)) => e.what.starts_with("new shaft"), (None, At::Many(_)) => e.what.starts_with("new pattern"), (None, At::Step(_)) => e.what.starts_with("step moved") && c.what.english().starts_with("Place of"), (a, c) => a.as_ref() == Some(c) }) { told += 1; } else { bad.push(format!("{round} {winner:?}: lost “{}” of {}\n  mine {:?}\n  theirs {:?}", e.what, if mine { "mine" } else { "theirs" }, a.iter().map(|e| &e.what).collect::<Vec<_>>(), b.iter().map(|e| &e.what).collect::<Vec<_>>()) + &format!("\n  told {:?}", r.clashes.iter().map(app_differ::Clash::say).collect::<Vec<_>>())); }
            }
        }
        // alone it stays as it is
        let r = merge(&base, &m, &base, Winner::Mine);
        if !compare(&m, &r.project).is_empty() || !r.clashes.is_empty() { bad.push(format!("{round}: mine alone changed: {:?} {:?} {:?}", compare(&m, &r.project), r.clashes, a.iter().map(|e| &e.what).collect::<Vec<_>>())); }
        let r = merge(&base, &base, &t, Winner::Mine);
        if !compare(&t, &r.project).is_empty() || !r.clashes.is_empty() { bad.push(format!("{round}: theirs alone came otherwise: {:?} {:?} {:?}", compare(&t, &r.project), r.clashes, b.iter().map(|e| &e.what).collect::<Vec<_>>())); }
        let r = merge(&base, &m, &m, Winner::Mine);
        if !compare(&m, &r.project).is_empty() || !r.clashes.is_empty() { bad.push(format!("{round}: twice the same: {:?} {:?}", compare(&m, &r.project), r.clashes)); }
    }
    println!("{PAIRS} pairs: {kept} changes kept, {told} told, {mixed} results of both");
    assert!(bad.is_empty(), "{} wrong:\n{}", bad.len(), bad[..bad.len().min(12)].join("\n"));
}

/// Each change brought back alone; and all of them one after the other, which ends where it began.
#[test]
fn every_change_can_be_brought_back() {
    let base = project();
    let (mut d, mut bad, mut n, mut refused) = (Dice(5), vec![], 0, 0);
    for round in 0..300 {
        let (new, l) = some(&base, "x", &mut d, None);
        let mut p = new.clone();
        for c in compare(&base, &new) {
            n += 1;
            match app_differ::take(&new, &base, c.item, &c.at) {
                Ok((q, _)) => if compare(&base, &q).contains(&c) { bad.push(format!("{round}: {c:?} is still there")); },
                Err(w) => { refused += 1; if w.english().contains("does not fit") { bad.push(format!("{round}: {c:?}: {}", w.english())); } }
            }
        }
        // in any order, as often as it takes
        for _ in 0..4 { for c in compare(&base, &p) { if let Ok((q, _)) = app_differ::take(&p, &base, c.item, &c.at) { p = q; } } }
        let left = compare(&base, &p);
        if !left.is_empty() { bad.push(format!("{round}: {left:?} is left of {:?}", l.iter().map(|e| &e.what).collect::<Vec<_>>())); }
        // and the same forward
        let mut p = base.clone();
        for _ in 0..4 { for c in compare(&p, &new) { if let Ok((q, _)) = app_differ::take(&p, &new, c.item, &c.at) { p = q; } } }
        let left = compare(&p, &new);
        if !left.is_empty() { bad.push(format!("{round}, forward: {left:?} is left of {:?}", l.iter().map(|e| &e.what).collect::<Vec<_>>())); }
    }
    println!("{n} single changes brought back, {refused} refused as others still need them");
    assert!(bad.is_empty(), "{} wrong:\n{}", bad.len(), bad[..bad.len().min(12)].join("\n"));
}
