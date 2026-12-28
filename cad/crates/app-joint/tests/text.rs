//! Written down and read back, whole and damaged.

mod common;
use app_joint::*;
use common::*;

/// One of everything, with awkward names and numbers.
fn all() -> Assembly {
    let mut a = Assembly::new();
    let g = a.part("Frame \"A\"\\\nsecond line");
    a.set_ground(g, true).unwrap();
    let box_ = a.part("");
    a.set_flexible(box_, true).unwrap();
    a.set_hollow(box_, true).unwrap();
    let mut rnd = Rnd(3);
    let mut last = g;
    let from = [Taken::Unknown, Taken::Hole { d: 6.0 }, Taken::Shaft { d: 5.8 }, Taken::Flat, Taken::Edge, Taken::Point, Taken::Ball { d: 10.0 }, Taken::Socket { d: 0.1 + 0.2 }, Taken::Slot { width: 6.0, length: 1.0 / 3.0 }, Taken::Thread { d: 8.0, pitch: 1.25, inner: false }, Taken::Thread { d: 8.0, pitch: 1.25, inner: true }, Taken::Bolts { circle: 40.0, n: 6 }];
    for (i, kind) in [Kind::Rigid, Kind::Turning, Kind::Sliding, Kind::Cylinder, Kind::Flat, Kind::Ball, Kind::Screw { pitch: -1.25 }, Kind::Slot, Kind::Turning].into_iter().enumerate() {
        let c = if i % 2 == 0 { a.part_in(box_, format!("Teil ü{i} → “x”")).unwrap() } else { a.part(format!("P{i}")) };
        a.set_world(c, rnd.place(50.0)).unwrap();
        let (p, q) = (rnd.vec(30.0), rnd.vec(30.0));
        let ask = kind.between(Connector::new(last, p, rnd.vec(1.0), rnd.vec(1.0)).from(from[i]), Connector::new(c, q, rnd.vec(1.0), rnd.vec(1.0)).from(from[i + 3])).name(["", "One", "Two \"2\""][i % 3]).offset(rnd.between(-3.0, 3.0)).flip(i % 2 == 0).start(rnd.between(-90.0, 90.0));
        let j = a.tie(ask).unwrap();
        if kind.free() > 1 { a.set_limits(j.val(1), Some(-400.0), None).unwrap(); a.set_rest(j.val(0), Some(0.1)).unwrap(); }
        last = c;
    }
    let j: Vec<JointId> = a.joints().iter().map(|j| j.id).collect();
    a.set_limits(j[1], Some(-1e3 / 3.0), Some(1e5 / 3.0)).unwrap();
    a.link(j[1], j[8], -0.3, None).unwrap();
    let l = a.link(j[2], j[3], 1.0 / 7.0, Some(2.0)).unwrap();
    a.name_link(l, "Belt \"b\"").unwrap();
    a.set_link_on(l, false).unwrap();
    a.set_on(j[4], false).unwrap();
    assert!(a.solve().ok);
    let now = a.joint(j[2]).unwrap().now();
    a.set_drive(j[2], Some(now + 1.0 / 3.0)).unwrap();
    assert!(a.solve().ok);
    a
}

#[test]
fn the_same_after_a_round_trip() {
    let mut a = all();
    for _ in 0..2 {
        let t = a.to_text();
        let b = Assembly::from_text(&t).unwrap();
        assert_eq!(b, a);
        assert_eq!(b.to_text(), t);
        // it is solved the same way afterwards, to the last bit
        let (mut p, mut q) = (a.clone(), b);
        let j = p.joints()[1].id;
        for x in [&mut p, &mut q] { x.set_drive(j, Some(12.0)).unwrap(); assert!(x.solve().ok); }
        assert_eq!(p.to_text(), q.to_text());
        let c = a.components()[1].id;
        a.open(Some(c)).unwrap();
    }
    for a in [Assembly::new(), common::made::arm().0, common::made::tower().0, common::made::stewart().0] { assert_eq!(Assembly::from_text(&a.to_text()).unwrap(), a); }
    // numbers of things that are gone are not given again
    let mut a = common::made::arm().0;
    let last = a.components()[4].id;
    a.remove(last);
    let mut b = Assembly::from_text(&a.to_text()).unwrap();
    assert_eq!(a.part("New"), b.part("New"));
    // other line ends and a mark at the beginning do no harm
    assert_eq!(Assembly::from_text(&format!("\u{feff}{}", a.to_text().replace('\n', "\r\n"))).unwrap().to_text(), a.to_text());
}

#[test]
fn how_it_looks() {
    let mut a = Assembly::new();
    let (p, q) = (a.part("Plate"), a.part("Lid"));
    a.set_ground(p, true).unwrap();
    let j = a.tie(Kind::Turning.between(on(p, 0.0, 5.0, 0.0).from(Taken::Hole { d: 4.0 }), on(q, 0.0, 0.0, 2.5)).name("Hinge").limits(0.0, 110.0).rest(0.0)).unwrap();
    assert!(a.solve().ok);
    a.drive(j, 90.0).unwrap();
    let t = a.to_text();
    let want = "assembly 1 last 3\nc1 \"Plate\" ground\nc2 \"Lid\" at 0 5 -2.5 turn 0.7071067811865476 0 0 0.7071067811865475\nj3 turning \"Hinge\" on c1 0 5 0 z 0 0 1 x 1 0 0 hole 4 on c2 0 0 2.5 z 0 0 1 x 1 0 0 now 90 from 0 to 110 rest 0 held 90\nend\n";
    // the last digit of the rotation is up to the computer
    let same = |t: &str| t.split_whitespace().map(|w| w.parse::<f64>().map_or_else(|_| w.to_string(), |v| format!("{v:.12}"))).collect::<Vec<_>>();
    assert_eq!(same(&t), same(want), "{t}");
}

#[test]
fn damaged_text_is_told_and_never_breaks() {
    let whole = all().to_text();
    let why = |t: &str| Assembly::from_text(t).unwrap_err().why;
    assert_eq!(why(""), "This assembly is empty: not even its first line is there.");
    assert_eq!(why("solid 1\n"), "This is not the text of an assembly.");
    assert!(why("assembly 99 last 0\nend\n").contains("newer version"));
    assert_eq!(why("assembly 1 last 0\n"), "The end of this assembly is missing.");
    assert_eq!(why("assembly 1 last 1\nc1 \"A\" in c1\nend\n"), "In this assembly “A” is held by itself.");
    assert_eq!(why("assembly 1 last 2\nc1 \"A\" in c2\nc2 \"B\" in c1\nend\n"), "In this assembly “A” is held by itself.");
    assert_eq!(why("assembly 1 last 2\nc1 \"A\" in c7\nend\n"), "In this assembly “A” is held by a component that is not there.");
    assert_eq!(why("assembly 1 last 1\nc1 \"A\" at 1 2 x\nend\n"), "Line 2 of this assembly is damaged: “x” is no number.");
    assert_eq!(why("assembly 1 last 1\nc1 \"A\" at 1 2 inf\nend\n"), "Line 2 of this assembly is damaged: a number is much too large.");
    assert_eq!(why("assembly 1 last 1\nc1 \"A\" turn 1 1 0 0\nend\n"), "Line 2 of this assembly is damaged: This is no rotation: its four numbers do not have length one.");
    assert_eq!(why("assembly 1 last 1\nc1 \"A\nend\n"), "Line 2 of this assembly is damaged: a name in it does not end.");
    // a line is missing, or a word, or a letter is another one: never a panic, and what is read is whole
    let lines: Vec<&str> = whole.lines().collect();
    let mut rnd = Rnd(17);
    let mut read = 0;
    let mut check = |t: &str| if let Ok(mut a) = Assembly::from_text(t) { read += 1; assert_eq!(Assembly::from_text(&a.to_text()).unwrap(), a); if read % 7 == 0 { a.solve(); a.state(); } };
    for i in 0..lines.len() {
        let without: Vec<&str> = lines.iter().enumerate().filter(|(k, _)| *k != i).map(|(_, l)| *l).collect();
        check(&(without.join("\n") + "\n"));
        let words: Vec<&str> = lines[i].split(' ').collect();
        for k in 0..words.len() {
            let mut w = words.clone();
            w.remove(k);
            let l = w.join(" ");
            let mut all = lines.clone();
            all[i] = &l;
            check(&(all.join("\n") + "\n"));
        }
    }
    let letters: Vec<char> = whole.chars().collect();
    for _ in 0..3000 {
        let mut t = letters.clone();
        for _ in 0..1 + rnd.below(3) { let i = rnd.below(t.len()); t[i] = rnd.pick(&['0', '9', '-', '.', 'e', ' ', '"', '\\', '\n', 'c', 'j', 'ü']); }
        check(&t.into_iter().collect::<String>());
    }
    for i in (0..letters.len()).step_by(37) { check(&letters[..i].iter().collect::<String>()); }
    assert!(read > 100, "{read}");
}
