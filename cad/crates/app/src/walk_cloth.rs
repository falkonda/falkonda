//! "Flatten", at the desk: from a curved shape to pieces of fabric, with seams of one's own, onto paper and onto a roll.
use crate::cloth::{Done, Hand, Pick};
use crate::walk::Desk;
use app_doc::Part;
use app_doc::steps::{Does, Outline, Round3, Simple, Solid};
use kern_math::Vec3;
use std::sync::Arc;

fn ball(d: f64) -> Does { Does::Solid(Solid { shape: Round3::Ball, d: d.into(), ..Default::default() }) }
fn tube(d: f64, h: f64) -> Does { Does::Simple(Simple { shape: Outline::Circle, d: d.into(), h: h.into(), ..Default::default() }) }
impl Desk {
    /// The page is open for a part of these steps.
    fn covering(name: &str, f: impl FnOnce(&mut Part)) -> Self {
        let mut d = Self::new(name);
        d.go("click New project; key Enter");
        d.s.f.app.alter(f);
        d.go("wait 300; key Shift A; click Flatten; wait 100");
        assert!(d.app().cloths().is_some(), "{}", d.told());
        d
    }
    fn cloth(&self) -> Arc<Done> { self.app().cloths().expect("the page is closed").done.clone().expect("nothing lies flat") }
    fn pieces(&self) -> usize { self.cloth().laid.p.laid.len() }
    fn wanted(&self) -> &app_doc::Cloth { self.app().cloth_asked().unwrap() }
    fn poke(&mut self, p: Vec3) -> &mut Self { let q = self.on(p.x, p.y, p.z); self.go(&format!("click {} {}; wait 100", q.x, q.y)) }
    fn shot_cloth(&mut self, name: &str) { if std::env::var("SHOTS").is_ok() { self.go(&format!("shot /tmp/cloth-{name}.png")); } }
}

/// A ball in leather: the program cuts it open, every number stands there, and the files come out.
#[test]
fn a_ball_gets_its_cover() {
    let mut d = Desk::covering("cloth-ball", |p| { p.add(ball(120.0)); });
    let c = d.cloth();
    assert!((6..=12).contains(&d.pieces()) && c.laid.p.load() <= 1.02, "{} {}", d.pieces(), c.laid.p.load());
    assert!(c.sewn.uneven() < 0.2, "{}", c.sewn.uneven());
    d.shot_cloth("ball");
    for s in ["Leather goes around this", "Largest stretch", "Save PDF", "Piece 1"] { assert!(d.says(s), "{s}"); }
    assert_eq!(d.s.cut(), Vec::<String>::new());
    // flat, and a seam with both its sides
    d.go("key Space; wait 100; click Piece 2; wait 50");
    assert!(d.app().cloths().unwrap().flat);
    d.shot_cloth("ball-flat");
    d.go("click 1 to 2; wait 50");
    assert_eq!(d.app().cloths().unwrap().sel, Some(Pick::Seam(0)));
    d.shot_cloth("ball-seam");
    // one seam less is one piece less, and the seams are one's own now
    let n = d.pieces();
    d.go("key Del; wait 200");
    assert!(d.wanted().own && d.pieces() == n - 1, "{} of {n}", d.pieces());
    d.go("key Ctrl Z; wait 200");
    assert!(!d.wanted().own && d.pieces() == n);
    // another allowance does not lay it out again
    let was = d.cloth().laid.clone();
    d.s.f.app.cloth_number("cloth allow", 20.0);
    d.s.f.app.settle();
    d.go("wait 100");
    assert!(Arc::ptr_eq(&was, &d.cloth().laid), "only what is added changed");
    for end in ["pdf", "dxf", "svg"] { let f = d.app().cloth_file(end).unwrap(); assert!(f.len() > 2000, "{end}"); }
    let to = d.home.join("out");
    d.go(&format!("cloth {}", to.display()));
    assert_eq!(std::fs::read_dir(&to).unwrap().count(), 3);
    d.go("key Esc; wait 50; key Esc; wait 100");
    assert!(d.app().cloths().is_none() && d.app().work().unwrap().seams.is_empty() && d.app().work().unwrap().scene.items.iter().all(|i| i.mode == app_stage::Mode::Normal));
}

/// Only the wall of a tube, by clicks: it is closed in itself until a seam is drawn along it, and unrolls exactly then.
#[test]
fn a_wall_unrolls_along_a_drawn_seam() {
    let mut d = Desk::covering("cloth-tube", |p| { p.add(tube(60.0, 80.0)); });
    let (r, c) = (30.0, std::f64::consts::FRAC_1_SQRT_2);
    d.go("wait 500");
    let eye = { let w = d.app().work().unwrap(); w.scene.cam.eye(1.0, 1.0, w.bounds()).z };
    // the side that looks this way
    let front = { let n = Vec3::new(eye.x, eye.y, 0.0).normalized().unwrap_or(Vec3::new(c, -c, 0.0)); n * r };
    d.poke(front + Vec3::new(0.0, 0.0, 40.0));
    assert_eq!(d.wanted().faces.len(), 1, "{}", d.told());
    assert!(d.says("Cover") || d.says("1 face"));
    d.shot_cloth("tube");
    let c = d.cloth();
    assert_eq!((c.laid.p.stuck(), d.pieces()), (0, 1));
    let b = c.sewn.cloths[0].sewn[0].bounds().size();
    assert!((b.x.max(b.y) - 61.2 * std::f64::consts::PI).abs() < 0.01 && (b.x.min(b.y) - 80.0).abs() < 0.01, "{b:?}");
    assert!(d.says("It unrolls without any stretch"));
    // the seam is taken away by a click on it or in the list: now it cannot lie flat
    d.go("click in piece 1; wait 50; click Take it away; wait 200");
    assert!(d.cloth().laid.p.load() > 1.5 && d.says("Too much for leather"), "{}", d.told());
    d.shot_cloth("tube-stuck");
    d.go("key D");
    assert_eq!(d.app().cloths().unwrap().hand, Hand::Draw);
    d.poke(front + Vec3::new(0.0, 0.0, 79.0));
    assert!(d.app().cloths().unwrap().from.is_some(), "{}", d.told());
    d.shot_cloth("tube-draw");
    d.poke(front + Vec3::new(0.0, 0.0, 1.0));
    d.go("wait 200");
    assert!(d.cloth().laid.p.load() < 0.01);
    assert!(d.app().cloths().unwrap().read.as_ref().is_none_or(|r| r.starts_with("Lies as it is")), "the pointer still reads the result before: {:?}", d.app().cloths().unwrap().read);
    d.shot_cloth("tube-drawn");
    assert_eq!(d.wanted().cuts.len(), 1, "{}", d.told());
    assert!(d.cloth().laid.p.load() < 0.01, "a seam that all but reaches the border ends there");
    d.go("key P; wait 300");
    assert!(!d.wanted().own && d.wanted().cuts.is_empty() && d.cloth().laid.p.load() < 0.01);
}

/// Seams on the edges of a box, by clicks; and its pieces on a roll.
#[test]
fn a_box_and_a_roll_of_fabric() {
    let mut d = Desk::covering("cloth-box", |p| { p.add(Does::Simple(Simple { w: 60.0.into(), l: 40.0.into(), h: 30.0.into(), ..Default::default() })); });
    assert_eq!(d.pieces(), 1, "folded over its edges it is one piece");
    d.shot_cloth("box");
    d.go("click Every sharp edge is a seam; wait 300");
    assert_eq!((d.pieces(), d.cloth().sewn.seams.len()), (6, 12), "{}", d.told());
    d.s.f.app.cloth_stuff("woven");
    d.go("wait 300");
    assert!(d.says("Woven fabric") && d.cloth().laid.p.load() <= 1.0);
    d.shot_cloth("woven");
    d.go("click Lay on sheets; wait 2500");
    assert!(d.app().nests().is_some() && d.says("Woven fabric, 0.6 mm"), "{}", d.told());
    d.shot_cloth("nest");
    assert!(d.says("6 parts, Woven fabric, 0.6 mm") && !d.says("Nobody has said"), "{}", d.told());
    d.go("key Esc; wait 100");
    assert!(d.app().nests().is_none());
}

/// Somebody who tries everything in any order: nothing breaks, and whatever lies flat can be sewn together.
#[test]
fn whatever_is_clicked_it_stays_whole() {
    use app_doc::steps::{Blend, Round, Shell};
    use app_doc::cloth::Thread;
    let mut seed = std::env::var("SEED").ok().and_then(|t| t.parse().ok()).unwrap_or(0x9e37_79b9_7f4a_7c15u64);
    let mut dice = move |n: usize| { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; (seed >> 11) as usize % n.max(1) };
    let shapes: [(&str, fn(&mut Part)); 3] = [
        ("cushion", |p| { p.add(Does::Simple(Simple { w: 120.0.into(), l: 80.0.into(), h: 40.0.into(), ..Default::default() })); }),
        ("bead", |p| { p.add(ball(70.0)); p.add(Does::Simple(Simple { shape: Outline::Circle, d: 30.0.into(), h: 80.0.into(), result: Blend::Cut, flip: true, ..Default::default() })); }),
        ("cup", |p| { p.add(tube(60.0, 70.0)); }),
    ];
    for (name, f) in shapes.into_iter().filter(|s| std::env::var("SHAPE").is_ok_and(|n| n == s.0) || std::env::var("SHAPE").is_err()) {
        let mut d = Desk::covering(&format!("cloth-wild-{name}"), f);
        if name == "cup" || name == "cushion" {
            // round and hollow
            d.go("key Esc; wait 50");
            let (edges, top) = { let w = d.app().work().unwrap(); let s = &w.shown[0]; ((0..s.seen.mesh.edges.len()).filter(|e| s.seen.mesh.edges[*e].sharp).filter_map(|e| w.edge_name(0, e)).collect::<Vec<_>>(), *s.solid.faces.iter().max_by(|a, b| a.near[2].total_cmp(&b.near[2])).unwrap()) };
            d.s.f.app.alter(|p| { if name == "cushion" { p.add(Does::Round(Round { at: edges.into_iter().map(app_doc::steps::Pick::Edge).collect(), r: 12.0.into(), ..Default::default() })); } else { p.add(Does::Shell(Shell { open: vec![top], t: 3.0.into() })); } });
            d.go("wait 500; key Shift A; click Flatten; wait 100");
            assert!(d.app().cloths().is_some() && !d.app().stuck(), "{name}: {}", d.told());
        }
        for turn in 0..std::env::var("TURNS").ok().and_then(|t| t.parse().ok()).unwrap_or(7) {
            let (n, m) = { let s = &d.app().work().unwrap().shown[0]; (s.seen.mesh.edges.len(), s.solid.faces.len()) };
            let what = dice(13);
            let a = &mut d.s.f.app;
            match what {
                0 | 1 => { let e = dice(n); a.cloth_edge(0, e, Vec3::ZERO); }
                2 => { let f = dice(m); a.cloth_face(0, f); }
                3 | 4 => { let c = a.cloths().unwrap().done.clone().unwrap(); let at = &c.laid.p.skin.at; let (p, q) = (at[dice(at.len())], at[dice(at.len())]); a.cloth_hand(Hand::Draw); a.cloth_spot(p); a.cloth_spot(q); }
                5 => { let up = [Vec3::X, Vec3::Y, Vec3::Z][dice(3)]; a.cloth_slice(up); }
                6 => { let s = a.cloths().unwrap().done.as_ref().unwrap().sewn.seams.len(); if s > 0 { let i = dice(s); a.cloth_drop(i); } }
                7 => a.cloth_propose(),
                8 => { let k = app_flat::KINDS[dice(app_flat::KINDS.len())].id; a.cloth_stuff(k); }
                9 => a.cloth_all(),
                10 => a.cloth_smooth(),
                11 => { let t = [Thread::Long, Thread::X, Thread::Z][dice(3)]; a.cloth_put(|q| q.thread = t); }
                _ => { a.undo(); }
            }
            d.go("wait 30");
            let (p, c) = (d.app().cloths().expect("the page is closed"), d.cloth());
            assert!(p.fault().is_none(), "{name} {turn} {what}: {:?}", p.fault());
            assert_eq!(c.sewn.cloths.len() + c.laid.p.stuck(), d.pieces(), "{name} {turn} {what}");
            for l in c.laid.p.laid.iter().filter(|l| l.lies()) { assert!(l.at.iter().all(|q| q.x.is_finite() && q.y.is_finite()), "{name} {turn} {what}"); }
            // what is sewn together is equally long, unless it is far too much for any stuff
            if c.laid.p.load() < 1.5 { let long = c.sewn.seams.iter().filter(|s| s.long[0] > 0.0 && s.long[1] > 0.0).map(|s| (s.long[0] - s.long[1]).abs() / s.long[0].max(20.0)).fold(0.0, f64::max); assert!(long < 0.005, "{name} {turn} {what}: {long}\n{}", crate::cloth::report(d.app(), None).unwrap()); }
            if !c.sewn.cloths.is_empty() { assert!(d.app().cloth_file("dxf").unwrap().len() > 500); d.app().cloth_file("pdf").map(|f| assert!(f.len() > 500)).unwrap_or_else(|e| assert!(e.contains("400 pages"), "{}", e.english())); }
        }
        d.go("key Space; wait 50; key Esc; key Esc; key Esc; wait 50");
        assert!(d.app().cloths().is_none());
    }
}
