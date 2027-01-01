//! New joints: which part comes, how it turns, what else is possible, and which kind is probably meant.

mod common;
use app_joint::*;
use common::*;

fn turned(axis: Vec3, degrees: f64, x: f64, y: f64, z: f64) -> Place { Place { at: v(x, y, z), ..Place::turned(Vec3::ZERO, axis, degrees).unwrap() } }

#[test]
fn the_loose_part_comes_by_the_shortest_turn() {
    let mut a = Assembly::new();
    let (plate, block) = (a.part("Plate"), a.part("Block"));
    a.set_ground(plate, true).unwrap();
    a.set_world(block, turned(X, 20.0, 40.0, 50.0, 60.0)).unwrap();
    let ask = Kind::Turning.between(on(plate, 10.0, 0.0, 5.0), on(block, 0.0, 0.0, 0.0));
    let fits = a.fits(&ask);
    assert_eq!(fits.len(), 2, "both flips");
    assert_eq!((fits[0].flip, fits[0].comp), (false, block));
    near(fits[0].turn, 20.0, 1e-9, "tilted back upright");
    near(fits[1].turn, 160.0, 1e-9, "or over to the other side");
    near(fits[0].shift, v(30.0, 50.0, 55.0).norm(), 1e-9, "how far it comes");
    let r = a.add(ask).unwrap();
    assert_eq!((r.took, &r.fits), (5, &fits));
    close(a.world(block).at, v(10.0, 0.0, 5.0), 1e-12, "in place");
    assert_eq!(a.world(block), fits[0].place, "where it was foretold");
    holds(&a, 1e-12, 1e-12, "added");
    // the other way round
    let s = a.choose(r.id, &r.fits[1]).unwrap();
    assert!(s.ok && a.joint(r.id).unwrap().flip);
    close(a.world(block).dir(Z), -Z, 1e-12, "upside down");
    assert!(a.world(block).angle_to(&fits[1].place) < 1e-9);
    holds(&a, 1e-12, 1e-12, "flipped");
    a.choose(r.id, &r.fits[0]).unwrap();
    close(a.world(block).dir(Z), Z, 1e-12, "and back");
    // the grounded part never comes to the loose one, whichever is named first
    let nut = a.part("Nut");
    a.set_world(nut, turned(Y, 170.0, -9.0, 9.0, 9.0)).unwrap();
    let r = a.add(Kind::Turning.between(on(nut, 0.0, 0.0, 0.0), on(plate, -10.0, 0.0, 5.0))).unwrap();
    assert!(r.fits[0].flip && r.fits[0].comp == nut && a.world(plate) == Place::HOME);
    near(r.fits[0].turn, 10.0, 1e-9, "nearly upside down already, so it goes all the way");
    holds(&a, 1e-12, 1e-12, "the nut");
}

#[test]
fn what_hangs_on_it_comes_along() {
    let mut a = Assembly::new();
    let [p, q, r, s] = ["One", "Two", "Three", "Four"].map(|n| a.part(n));
    a.set_world(q, Place::shift(30.0, 0.0, 0.0)).unwrap();
    a.set_world(r, Place::shift(100.0, 0.0, 0.0)).unwrap();
    a.set_world(s, Place::shift(130.0, 0.0, 0.0)).unwrap();
    // two pairs, both loose
    a.add(Kind::Turning.between(on(p, 30.0, 0.0, 0.0), on(q, 0.0, 0.0, 0.0))).unwrap();
    a.add(Kind::Turning.between(on(r, 30.0, 0.0, 0.0), on(s, 0.0, 0.0, 0.0))).unwrap();
    let was = [p, q].map(|c| a.world(c));
    // the second side comes to the first with all its friends
    let added = a.add(Kind::Rigid.between(on(q, 20.0, 0.0, 0.0), on(r, 0.0, 0.0, 0.0))).unwrap();
    assert_eq!([p, q].map(|c| a.world(c)), was);
    assert_eq!((added.took, added.fits[0].comp), (6, r));
    close(a.world(r).at, v(50.0, 0.0, 0.0), 1e-12, "the third");
    close(a.world(s).at, v(80.0, 0.0, 0.0), 1e-12, "and the fourth with it");
    // four quarters for each flip, the one that turns least first
    assert_eq!(added.fits.len(), 8);
    assert_eq!((added.fits[0].flip, added.fits[0].start, added.fits[0].turn), (false, 0.0, 0.0));
    for w in added.fits.windows(2) { assert!(w[0].turn <= w[1].turn + 1e-6); }
    let turn = added.fits.iter().find(|f| !f.flip && f.start == 90.0).unwrap();
    a.choose(added.id, turn).unwrap();
    close(a.world(s).at, v(50.0, 30.0, 0.0), 1e-12, "a quarter turn takes both along");
    holds(&a, 1e-12, 1e-12, "a quarter turn");
    // now all four hang together, so a last joint only moves them on their joints
    let e = a.add(Kind::Turning.between(on(p, 0.0, 0.0, 0.0), on(s, 65.0, 0.0, 0.0)).name("Last")).unwrap();
    assert!(e.fits.is_empty() && e.took >= 1);
    holds(&a, 1e-9, 1e-9, "a loop");
}

#[test]
fn what_cannot_hold_is_refused() {
    let mut a = Assembly::new();
    let [g, l, r] = ["Frame", "Left", "Right"].map(|n| a.part(n));
    a.set_ground(g, true).unwrap();
    let one = a.add(Kind::Turning.between(on(g, 0.0, 0.0, 0.0), on(l, 0.0, 0.0, 0.0)).name("One")).unwrap().id;
    let two = a.add(Kind::Turning.between(on(l, 50.0, 0.0, 0.0), on(r, 0.0, 0.0, 0.0)).name("Two")).unwrap().id;
    let before = a.clone();
    let e = a.add(Kind::Turning.between(on(g, 100.0, 0.0, 0.0), on(r, 40.0, 0.0, 0.0)).name("Three")).unwrap_err();
    assert_eq!((e.why.english(), &e.joints[..2]), ("“Three” cannot hold together with “One” and “Two”: they miss each other by 10 mm.", &[one, two][..]));
    assert_eq!(a, before, "nothing has changed");
    // what makes no sense at all
    let same = a.add(Kind::Turning.between(on(l, 0.0, 0.0, 0.0), on(l, 9.0, 0.0, 0.0))).unwrap_err();
    assert_eq!(same.why, "A joint needs two different components.");
    let gone = a.add(Kind::Turning.between(on(l, 0.0, 0.0, 0.0), on(CompId::new(99), 9.0, 0.0, 0.0))).unwrap_err();
    assert_eq!(gone.why, "That component is not there any more.");
    let flat = a.add(Kind::Turning.between(on(l, 0.0, 0.0, 0.0), Connector::new(r, Vec3::ZERO, Z, Z * 3.0))).unwrap_err();
    assert_eq!(flat.why, "This connector has no direction: its two axes run the same way.");
    let ends = a.add(Kind::Turning.between(on(g, 0.0, 9.0, 0.0), on(r, 0.0, 0.0, 0.0)).limits(5.0, -5.0)).unwrap_err();
    assert_eq!(ends.why, "The lower limit is above the upper one.");
    assert_eq!(a, before);
    // saying the same again is no contradiction and takes nothing away
    let again = a.add(Kind::Turning.between(on(l, 50.0, 0.0, 10.0), on(r, 0.0, 0.0, 10.0))).unwrap();
    assert_eq!((again.took, a.state().free), (0, 2));
    // a joint of the kind that the parts could only have the other way up finds that by itself
    a.set_world(r, Place { at: a.world(r).at, ..a.world(r) }).unwrap();
    let flip = a.add(Kind::Turning.between(on(l, 50.0, 0.0, -5.0), Connector::new(r, v(0.0, 0.0, -5.0), -Z, X))).unwrap();
    assert!(a.joint(flip.id).unwrap().flip);
    holds(&a, 1e-9, 1e-9, "flipped by itself");
}

#[test]
fn bolt_circles_and_given_angles() {
    let mut a = Assembly::new();
    let (hub, disc) = (a.part("Hub"), a.part("Disc"));
    a.set_ground(hub, true).unwrap();
    a.set_world(disc, turned(Z, 50.0, 3.0, 0.0, 9.0)).unwrap();
    let (p, q) = (on(hub, 0.0, 0.0, 0.0).from(Taken::Bolts { circle: 40.0, n: 6 }), on(disc, 0.0, 0.0, 0.0).from(Taken::Bolts { circle: 40.0, n: 6 }));
    let g = a.guess(&p, &q);
    assert_eq!((g[0].ask.kind, g[0].why.english()), (Kind::Rigid, "Both have 6 holes on a circle of 40 mm: they are bolted together."));
    let r = a.add(g[0].ask.clone()).unwrap();
    near(a.joint(r.id).unwrap().start, 60.0, 1e-9, "the next hole");
    near(r.fits[0].turn, 10.0, 1e-9, "only ten degrees");
    // what is asked for exactly is done exactly
    a.remove_joint(r.id);
    let r = a.add(Kind::Rigid.between(p, q).flip(true).start(15.0).offset(4.0)).unwrap();
    assert_eq!(r.fits.len(), 1);
    close(a.world(disc).at, v(0.0, 0.0, 4.0), 1e-12, "lifted");
    close(a.world(disc).dir(Z), -Z, 1e-12, "turned over");
    close(a.world(disc).dir(X), v(15f64.to_radians().cos(), 15f64.to_radians().sin(), 0.0), 1e-12, "by 15°");
    holds(&a, 1e-12, 1e-12, "asked for");
    // a driven angle and a rest value put it there at once
    a.remove_joint(r.id);
    let r = a.add(Kind::Turning.between(p, q).drive(33.0)).unwrap();
    near(a.joint(r.id).unwrap().now(), 33.0, 1e-12, "driven");
    a.remove_joint(r.id);
    let r = a.add(Kind::Cylinder.between(p, q).limits(10.0, 20.0)).unwrap();
    near(a.joint(r.id).unwrap().now(), 10.0, 1e-12, "as near as the limit lets it");
    holds(&a, 1e-12, 1e-12, "at a limit");
}

#[test]
fn guesses_go_by_what_was_picked() {
    use Taken::*;
    let mut a = Assembly::new();
    let (p, q) = (a.part("Plate"), a.part("Part"));
    let guess = |a: &Assembly, x: Taken, y: Taken| a.guess(&on(p, 0.0, 0.0, 0.0).from(x), &on(q, 0.0, 0.0, 0.0).from(y));
    let all = [Unknown, Hole { d: 6.0 }, Shaft { d: 5.9 }, Flat, Edge, Point, Ball { d: 10.0 }, Socket { d: 10.2 }, Slot { width: 6.0, length: 30.0 }, Thread { d: 8.0, pitch: 1.25, inner: false }, Thread { d: 8.0, pitch: 1.25, inner: true }, Bolts { circle: 40.0, n: 4 }];
    for (x, y, kind) in [
        (Hole { d: 6.0 }, Shaft { d: 5.9 }, Kind::Turning),
        (Shaft { d: 5.9 }, Hole { d: 6.0 }, Kind::Turning),
        (Hole { d: 6.0 }, Shaft { d: 6.02 }, Kind::Rigid),
        (Hole { d: 6.0 }, Hole { d: 6.0 }, Kind::Turning),
        (Flat, Flat, Kind::Rigid),
        (Bolts { circle: 40.0, n: 4 }, Bolts { circle: 40.0, n: 4 }, Kind::Rigid),
        (Ball { d: 10.0 }, Socket { d: 10.2 }, Kind::Ball),
        (Slot { width: 6.0, length: 30.0 }, Shaft { d: 6.0 }, Kind::Slot),
        (Thread { d: 8.0, pitch: 1.25, inner: false }, Thread { d: 8.0, pitch: 1.25, inner: true }, Kind::Screw { pitch: 1.25 }),
        (Edge, Edge, Kind::Turning),
    ] {
        let g = guess(&a, x, y);
        assert_eq!(g[0].ask.kind, kind, "{x:?} on {y:?}: {}", g[0].why.english());
    }
    assert!(guess(&a, Flat, Flat).iter().any(|g| g.ask.kind == Kind::Flat));
    // the slot stands and the pin moves in it, whichever was picked first
    let g = guess(&a, Shaft { d: 6.0 }, Slot { width: 6.0, length: 30.0 });
    assert_eq!((g[0].ask.a.on, g[0].ask.values[0].lo, g[0].ask.values[0].hi), (q, Some(-12.0), Some(12.0)));
    assert_eq!(g[0].why, "A pin of 6 mm in a slot of 6 mm slides 24 mm along it and turns.");
    // there is always one, the best first, each kind once, and every one of them can be added
    for x in all { for y in all {
        let g = guess(&a, x, y);
        assert!(!g.is_empty() && g.windows(2).all(|w| w[0].sure >= w[1].sure) && g.iter().all(|g| g.why.ends_with(".") && (0.0..=1.0).contains(&g.sure)));
        for (i, one) in g.iter().enumerate() {
            assert!(g[..i].iter().all(|o| std::mem::discriminant(&o.ask.kind) != std::mem::discriminant(&one.ask.kind)));
            let mut b = a.clone();
            b.add(one.ask.clone()).unwrap();
            holds(&b, 1e-9, 1e-9, "a guess");
        }
    } }
    // a second hinge on the line of the first
    a.add(Kind::Turning.between(on(p, 0.0, 0.0, 0.0), on(q, 0.0, 0.0, 0.0)).name("Upper hinge")).unwrap();
    let g = a.guess(&on(p, 0.0, 0.0, 80.0).from(Flat), &on(q, 0.0, 0.0, 80.0).from(Flat));
    assert_eq!((g[0].ask.kind, g[0].why.english()), (Kind::Turning, "It is on one line with “Upper hinge”, which already joins these two."));
}
