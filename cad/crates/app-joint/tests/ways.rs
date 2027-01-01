//! What can still move, in words, and shown.

mod common;
use app_joint::*;
use common::made::*;
use common::*;

fn say(a: &Assembly) -> Vec<String> { a.ways().into_iter().map(|w| w.say.english().to_string()).collect() }

#[test]
fn in_words() {
    let (mut a, c, j) = arm();
    assert_eq!(say(&a), ["The turntable can turn 198° further and 142° back.", "The upper arm can turn 142° further and 86° back.", "The forearm can turn 229° further and 61° back.", "The gripper can turn 145° further and 57° back."]);
    a.drive(j[2], 145.0).unwrap();
    a.set_drive(j[2], None).unwrap();
    assert_eq!(say(&a)[2], "The forearm can turn 290° back.");
    a.set_limits(j[2], None, None).unwrap();
    assert_eq!(say(&a)[2], "The forearm can turn.");
    a.set_limits(j[2], Some(0.0), None).unwrap();
    assert_eq!(say(&a)[2], "The forearm can turn further, and 145° back.");
    for j in j { let now = a.joint(j).unwrap().now(); a.set_drive(j, Some(now)).unwrap(); }
    assert!(say(&a).is_empty(), "all held");
    let _ = c;
    // each kind by itself
    let mut a = Assembly::new();
    let (p, q) = (a.part("Plate"), a.part("Slide"));
    a.set_ground(p, true).unwrap();
    assert_eq!(say(&a), ["The slide is loose: it can move and turn every way."]);
    for (kind, text) in [
        (Kind::Rigid, None),
        (Kind::Turning, Some("The slide can turn.")),
        (Kind::Sliding, Some("The slide can move.")),
        (Kind::Cylinder, Some("The slide can slide and turn.")),
        (Kind::Flat, Some("The slide can slide every way and turn.")),
        (Kind::Ball, Some("The slide can turn every way.")),
        (Kind::Screw { pitch: 2.0 }, Some("The slide can turn, and goes 2 mm with each turn.")),
        (Kind::Slot, Some("The slide can slide and turn.")),
    ] {
        let k = a.add(kind.between(on(p, 0.0, 0.0, 0.0), on(q, 0.0, 0.0, 0.0))).unwrap().id;
        assert_eq!(say(&a), text.map(String::from).into_iter().collect::<Vec<_>>(), "{kind:?}");
        a.remove_joint(k);
    }
    let k = a.add(Kind::Sliding.between(on(p, 0.0, 0.0, 0.0), on(q, 0.0, 0.0, 0.0)).limits(0.0, 40.0)).unwrap().id;
    assert_eq!(say(&a), ["The slide can move 40 mm further."]);
    a.set_limits(k, Some(-2.5), Some(40.0)).unwrap();
    assert_eq!(say(&a), ["The slide can move 40 mm further and 2.5 mm back."]);
    a.set_limits(k, Some(0.0), Some(0.0)).unwrap();
    assert!(say(&a).is_empty(), "both limits at one number hold it");
    let r = a.part("Third");
    a.set_world(r, Place::shift(50.0, 0.0, 0.0)).unwrap();
    let s = a.part("Fourth");
    a.set_world(s, Place::shift(90.0, 0.0, 0.0)).unwrap();
    a.add(Kind::Rigid.between(on(r, 20.0, 0.0, 0.0), on(s, 0.0, 0.0, 0.0))).unwrap();
    assert_eq!(say(&a), ["The third and the fourth are loose: together they can move and turn every way."]);
}

/// Every way of an assembly: as many as there are, each shown without taking anything apart, softly, and back to where it began.
fn shown(what: &str, a: &Assembly) {
    let ways = a.ways();
    assert_eq!(ways.iter().map(|w| w.n).sum::<usize>(), a.state().free, "{what}: {:?}", ways.iter().map(|w| &w.say).collect::<Vec<_>>());
    let mut leads: Vec<Val> = ways.iter().flat_map(|w| w.vals.clone()).collect();
    let n = leads.len();
    leads.sort_unstable_by_key(|v| (v.joint, v.k));
    leads.dedup();
    assert_eq!(leads.len(), n, "{what}: each has its own numbers");
    for w in &ways {
        assert!(w.say.ends_with(".") && !w.comps.is_empty() && w.swing.len() == w.vals.len().max(if w.vals.is_empty() { 2 } else { 0 }), "{what}: {w:?}");
        let mut f = Follow::new(a, w);
        let start = f.at(0.0).clone();
        for c in a.components() { assert!(start.world(c.id).at.dist(a.world(c.id).at) < 1e-9, "{what}: {} begins where everything is", w.say.english()); }
        let (mut last, mut far, mut step, mut before) = (start.clone(), 0.0f64, 0.0f64, 0.0f64);
        let frames = 240;
        for i in 1..=frames {
            let b = f.at(f64::from(i) / f64::from(frames)).clone();
            holds(&b, 1e-7, 1e-7, &format!("{what}: {}", w.say.english()));
            let go = w.comps.iter().map(|c| { let (p, q) = (b.world(*c), last.world(*c)); p.at.dist(q.at).max(p.angle_to(&q)) }).fold(0.0, f64::max);
            // everything that is not told about stays
            for c in a.components().iter().filter(|c| !w.comps.contains(&c.id)) { assert!(b.world(c.id).at.dist(a.world(c.id).at) < 1e-6, "{what}: {} also moves {}", w.say.english(), c.name); }
            far = far.max(w.comps.iter().map(|c| { let (p, q) = (b.world(*c), start.world(*c)); p.at.dist(q.at).max(p.angle_to(&q)) }).fold(0.0, f64::max));
            step = step.max((go - before).abs());
            (before, last) = (go, b);
        }
        assert!(far > 0.5, "{what}: {} shows nothing: {far}", w.say.english());
        assert!(step < 0.12 * far, "{what}: {} jerks: {step} of {far}", w.say.english());
        for c in a.components() { assert!(last.world(c.id).at.dist(a.world(c.id).at) < 1e-6, "{what}: {} does not come back", w.say.english()); }
    }
}

#[test]
fn shown_on_many() {
    shown("an arm", &arm().0);
    shown("a scissor lift", &scissor(3).0);
    shown("six legs", &stewart().0);
    shown("a tower", &tower().0);
    shown("plates", &squares(3, 3).0);
    // two cranks in one loop with two ways: each is shown while the other one stays
    let mut a = Assembly::new();
    let [g, l, m, r] = ["Frame", "Left", "Middle", "Right"].map(|n| a.part(n));
    a.set_ground(g, true).unwrap();
    let mut at = |c, x: f64, y: f64, t: f64| a.set_world(c, Place { at: v(x, y, 0.0), ..Place::turned(Vec3::ZERO, Z, t).unwrap() }).unwrap();
    at(l, 0.0, 0.0, 90.0);
    at(m, 0.0, 50.0, 0.0);
    at(r, 100.0, 0.0, 90.0);
    a.tie(Kind::Turning.between(on(g, 0.0, 0.0, 0.0), on(l, 0.0, 0.0, 0.0)).name("Left motor")).unwrap();
    a.tie(Kind::Turning.between(on(g, 100.0, 0.0, 0.0), on(r, 0.0, 0.0, 0.0)).name("Right motor")).unwrap();
    a.tie(Kind::Turning.between(on(l, 50.0, 0.0, 0.0), on(m, 0.0, 0.0, 0.0))).unwrap();
    a.tie(Kind::Slot.between(on(m, 100.0, 0.0, 0.0), on(r, 50.0, 0.0, 0.0)).limits(-60.0, 60.0)).unwrap();
    assert!(a.solve().ok);
    assert_eq!(a.state().free, 2);
    let w = a.ways();
    assert_eq!(w.len(), 2);
    assert!(w[0].say.starts_with("The left can turn ") && w[1].say.starts_with("The right can turn ") && w.iter().all(|w| w.say.ends_with(", and the rest follows.")), "{w:?}");
    shown("five bars", &a);
}
