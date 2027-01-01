//! Tracks that are laid anew where a board bends.
//! `ECAD_KEEP=FOLDER cargo test -p ecad-flex --test tracks` keeps the boards, to look at them.

use ecad_board::{Board, Layer};
use ecad_drc::{Kind as Rule, Severity};
use ecad_flex::{Flex, Kind, Way, across, add_area, add_bend, check, lay_tracks, usual_layers};
use ecad_geom::{Pt, Vec2, pt};

/// Two rigid ends of 20 × 20 mm with 20 mm between that is only 10 mm wide.
const BONE: &str = "(gr_poly (pts (xy 0 0) (xy 20 0) (xy 20 5) (xy 40 5) (xy 40 0) (xy 60 0) (xy 60 20) (xy 40 20) (xy 40 15) (xy 20 15) (xy 20 20) (xy 0 20)) (stroke (width 0.1) (type solid)) (fill no) (layer \"Edge.Cuts\"))";

fn at(x: f64, y: f64) -> Pt {
    pt((x * 1e6).round() as i32, (y * 1e6).round() as i32)
}

/// A track through some points, with a via at both ends if there is room for it.
struct Line(&'static str, u32, Vec<[f64; 2]>);

/// The neck with these tracks, bent in its middle.
fn board(lines: &[Line], way: Way) -> Board {
    bent(plain(lines), way, None)
}

fn bent(mut b: Board, way: Way, slant: Option<Vec2>) -> Board {
    let line = across(&Flex::of(&b), at(30.0, 10.0), slant, &way).unwrap();
    let plan = add_bend(&b, line, way).unwrap();
    b.edit(plan.label, |e| plan.apply(e)).unwrap();
    b
}

fn plain(lines: &[Line]) -> Board {
    let mut text = "(kicad_pcb (version 20241229) (generator \"pcbnew\") (generator_version \"9.0\") (general (thickness 1.6)) (paper \"A4\") \
         (layers (0 \"F.Cu\" signal) (4 \"In1.Cu\" signal) (6 \"In2.Cu\" signal) (2 \"B.Cu\" signal) (5 \"F.SilkS\" user) (1 \"F.Mask\" user) (3 \"B.Mask\" user) (25 \"Edge.Cuts\" user)) \
         (setup (pad_to_mask_clearance 0)) (net 0 \"\") "
        .to_owned();
    let most = lines.iter().map(|l| l.1).max().unwrap_or(0);
    let name = |n| match n {
        98 => "D_P".to_owned(),
        99 => "D_N".to_owned(),
        n => format!("N{n}"),
    };
    (1..=most).for_each(|n| text += &format!("(net {n} \"{}\") ", name(n)));
    text += BONE;
    for Line(layer, net, points) in lines {
        for w in points.windows(2) {
            text += &format!("(segment (start {} {}) (end {} {}) (width 0.2) (layer \"{layer}\") (net {net}))", w[0][0], w[0][1], w[1][0], w[1][1]);
        }
        for p in [points.first(), points.last()].into_iter().flatten().filter(|p| p[0].fract() != 0.0) {
            text += &format!("(via (at {} {}) (size 0.5) (drill 0.3) (layers \"F.Cu\" \"B.Cu\") (net {net}))", p[0], p[1]);
        }
    }
    text += ")";
    let mut b = Board::parse(text).unwrap();
    let plan = add_area(&b, &[at(20.0, 0.0), at(40.0, 20.0)], &usual_layers(&b)).unwrap();
    b.edit(plan.label, |e| plan.apply(e)).unwrap();
    b
}

fn keep(b: &Board, name: &str) {
    if let Some(folder) = std::env::var_os("ECAD_KEEP") {
        std::fs::write(std::path::Path::new(&folder).join(format!("{name}.kicad_pcb")), b.doc.write(ecad_sexpr::Style::Normal)).unwrap();
    }
}

/// What the design rule check says, without tracks that end nowhere, as nothing is on these boards.
fn wrong(b: &Board) -> Vec<(Rule, String)> {
    let found = ecad_drc::check(b.clone(), true).findings;
    found.into_iter().filter(|f| f.severity == Severity::Error).map(|f| (f.kind, f.message.english().to_owned())).collect()
}

fn laid(b: &mut Board, name: &str) -> Vec<String> {
    keep(b, &format!("{name}-before"));
    let before = wrong(b);
    let plan = lay_tracks(b, &[0], &[0]).unwrap();
    b.edit(plan.label, |e| plan.apply(e)).unwrap();
    keep(b, name);
    assert_eq!(wrong(b), before);
    plan.notes.into_iter().map(String::from).collect()
}

fn kinds(b: &Board) -> Vec<Kind> {
    check(b).into_iter().map(|f| f.kind).collect()
}

const MOVES: Way = Way { angle: 90.0, radius: Some(1_500_000), moves: true, is_hatched: false };

#[test]
fn a_bus_that_turns_in_the_bend_turns_beside_it() {
    // Five at the least distance, which go down by 2 mm right in the bend.
    let line = |n: u32| {
        let y = 6.5 + 0.4 * f64::from(n);
        let x = 29.0 - 0.1657 * f64::from(n);
        Line("In1.Cu", n, vec![[15.0, y], [x, y], [x + 2.0, y + 2.0], [45.0, y + 2.0]])
    };
    let mut b = board(&(1..=5).map(line).collect::<Vec<_>>(), Way { moves: false, ..MOVES });
    assert_eq!(kinds(&b), [Kind::Slant]);
    assert_eq!(laid(&mut b, "bus"), [""; 0]);
    assert_eq!(kinds(&b), []);
    assert_eq!(b.tracks.iter().filter(|t| t.mid.is_some()).count(), 10, "two round corners each");
}

#[test]
fn tracks_at_a_slant_from_end_to_end() {
    let line = |n: u32| Line("In1.Cu", n, vec![[15.5, 5.2 + 0.8 * f64::from(n)], [44.5, 8.6 + 0.8 * f64::from(n)]]);
    let mut b = board(&(1..=6).map(line).collect::<Vec<_>>(), Way { angle: 30.0, ..MOVES });
    laid(&mut b, "slant");
    assert!(!kinds(&b).contains(&Kind::Slant));
}

#[test]
fn layers_go_beside_each_other() {
    let line = |layer, n: u32, y: f64| Line(layer, n, vec![[15.0, y], [45.0, y]]);
    let mut all: Vec<Line> = (1..=5).map(|n| line("In1.Cu", n, 7.0 + f64::from(n))).collect();
    all.extend((6..=10).map(|n| {
        let y = 2.0 + f64::from(n);
        Line("In2.Cu", n, vec![[14.0, y], [46.0, y]])
    }));
    let mut b = board(&all, MOVES);
    assert!(kinds(&b).contains(&Kind::Stacked));
    assert_eq!(laid(&mut b, "stack"), [""; 0]);
    assert!(!kinds(&b).contains(&Kind::Stacked));
}

#[test]
fn a_pair_stays_together() {
    // One of another layer lies right between the two, where it would fit.
    let line = |layer, n: u32, y: f64| Line(layer, n, vec![[15.0, y], [28.0, y], [32.0, y + 1.0], [45.0, y + 1.0]]);
    let mut b = board(&[line("In1.Cu", 98, 8.0), line("In1.Cu", 99, 8.8), line("In2.Cu", 1, 8.4)], MOVES);
    assert_eq!(laid(&mut b, "pair"), [""; 0]);
    assert!(!kinds(&b).iter().any(|k| matches!(k, Kind::Slant | Kind::Stacked)));
    let over = |net: u32| b.tracks.iter().find(|t| t.net.0 == net && (t.start.x < 30_000_000) != (t.end.x < 30_000_000)).unwrap().start.y;
    // As far apart as they were at a slant, 0.8 mm times the cosine.
    assert!((f64::from(over(99) - over(98)) - 0.8e6 * 4.0 / 17.0_f64.sqrt()).abs() < 2e3);
    assert!(!(over(98)..over(99)).contains(&over(1)));
}

#[test]
fn what_finds_no_room_is_told() {
    // A locked track among them.
    let mut all = vec![Line("In1.Cu", 1, vec![[15.0, 8.0], [29.0, 8.0], [31.0, 10.0], [45.0, 10.0]])];
    all.push(Line("In1.Cu", 2, vec![[15.0, 9.0], [29.0, 9.0], [31.0, 11.0], [45.0, 11.0]]));
    let mut b = board(&all, MOVES);
    let node = b.tracks.iter().find(|t| t.net.0 == 2 && t.start.x == 29_000_000).unwrap().node;
    b.edit("lock", |e| e.set_locked(node, true)).unwrap();
    let before = b.tracks.iter().filter(|t| t.net.0 == 2).cloned().collect::<Vec<_>>();
    let plan = lay_tracks(&b, &[0], &[]);
    let says = match &plan {
        Ok(p) => p.notes.iter().map(|n| n.english()).collect::<Vec<_>>().join(". "),
        Err(says) => says.clone().into(),
    };
    assert!(says.contains("The tracks of N2 are locked, or part of a group"), "{says}");
    if let Ok(plan) = plan {
        b.edit(plan.label, |e| plan.apply(e)).unwrap();
    }
    assert_eq!(b.tracks.iter().filter(|t| t.net.0 == 2).cloned().collect::<Vec<_>>(), before);
    assert_eq!(wrong(&b), []);
    assert!(b.tracks.iter().all(|t| t.layer == Layer::inner(1).unwrap()));
}

/// Numbers that look random and are the same each time.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: u32) -> u32 {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) as u32 % sides
    }

    fn length(&mut self, low: f64, high: f64) -> f64 {
        low + (high - low) * f64::from(self.roll(1000)) / 1000.0
    }
}

#[test]
fn whatever_the_tracks_are_nothing_new_is_wrong() {
    let count = std::env::var("ECAD_TRIES").ok().and_then(|n| n.parse().ok()).unwrap_or(40);
    let (mut good, mut told) = (0, 0);
    for seed in 0..count {
        let mut dice = Dice(seed * 7919 + 1);
        let mut lines = Vec::new();
        let mut net = 0;
        let mut vias = Vec::new();
        for layer in ["In1.Cu", "In2.Cu"].into_iter().take(1 + usize::from(seed % 3 != 0)) {
            // Each track follows the one before it, with a gap that is sometimes the least there is.
            let many = 1 + dice.roll(8);
            let xs = [dice.length(21.0, 26.0), dice.length(27.0, 30.0), dice.length(30.5, 33.0), dice.length(34.0, 39.0)];
            let mut ys = [0; 6].map(|_| dice.length(5.6, 7.5));
            for _ in 0..many {
                net += 1;
                let first = [16.0, ys[0]];
                let between = xs.iter().zip(&ys[1..5]).map(|(x, y)| [*x, *y]);
                let points: Vec<[f64; 2]> = [first].into_iter().chain(between).chain([[44.0, ys[5]]]).collect();
                if seed % 3 == 0 && dice.roll(3) == 0 {
                    vias.push((net, points[1 + dice.roll(4) as usize]));
                }
                lines.push(Line(layer, net, points));
                let gap = if dice.roll(2) == 0 { 0.62 } else { dice.length(0.62, 1.4) };
                ys.iter_mut().for_each(|y| *y += gap);
            }
            lines.retain(|l| l.2.iter().all(|p| p[1] < 14.4));
        }
        let mut b = plain(&lines);
        // Something is joined to some of them.
        b.edit("vias", |e| {
            for (net, [x, y]) in vias.iter().filter(|(net, _)| lines.iter().any(|l| l.1 == *net)) {
                e.add(&format!("(via (at {x} {y}) (size 0.5) (drill 0.3) (layers \"F.Cu\" \"B.Cu\") (net {net}))"))?;
            }
            Ok::<_, ecad_board::EditError>(())
        })
        .unwrap();
        // And some bends are at a slant.
        let slant = (seed % 4 == 1).then(|| Vec2::new(dice.length(-0.4, 0.4), 1.0));
        let mut b = bent(b, Way { moves: seed % 2 == 0, ..MOVES }, slant);
        keep(&b, &format!("dice{seed}-before"));
        let (before, open) = (wrong(&b), pieces(&b));
        let plan = match lay_tracks(&b, &[0], &[0]) {
            Ok(plan) => plan,
            Err(says) => {
                println!("{seed}: {}", says.english());
                continue;
            }
        };
        b.edit(plan.label, |e| plan.apply(e)).unwrap();
        keep(&b, &format!("dice{seed}"));
        let after = wrong(&b);
        assert!(after.len() <= before.len(), "{seed}: {after:?}\nbefore: {before:?}");
        assert_eq!(pieces(&b), open, "{seed}");
        if plan.notes.is_empty() {
            assert!(!kinds(&b).iter().any(|k| matches!(k, Kind::Slant | Kind::Stacked)), "{seed} {:?}", check(&b));
            good += 1;
        } else {
            println!("{seed}: {}", plan.notes.iter().map(|n| n.english()).collect::<Vec<_>>().join(". "));
            told += 1;
        }
    }
    println!("{good} good, {told} told");
    assert!(good > 5 * told, "{good} {told}");
}

/// How many ends of tracks meet no other one, for each net.
fn pieces(b: &Board) -> Vec<usize> {
    let mut out = vec![0; b.nets.len()];
    for t in &b.tracks {
        for p in [t.start, t.end] {
            let is_met = b.tracks.iter().any(|o| o.node != t.node && o.net == t.net && o.layer == t.layer && (o.start == p || o.end == p));
            out[t.net.0 as usize] += usize::from(!is_met);
        }
    }
    out
}
