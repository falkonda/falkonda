use super::*;
use ecad_geom::{MM, Vec2, pt};
use ecad_poly::{PolySet, Ring};

fn disc(across: f64) -> PolySet {
    circle(Vec2::new(100.0, 100.0), across / 2.0).into()
}

fn plate(w: i32, h: i32) -> PolySet {
    let ring: Ring = vec![pt(0, 0), pt(w * MM, 0), pt(w * MM, h * MM), pt(0, h * MM)];
    ring.into()
}

fn ask<'a>(area: &'a PolySet, strings: &'a [usize], others: f64) -> Ask<'a> {
    Ask { area, strings, size: [3.0, 2.0], margin: 1.0, others, longest: 8.0, corner: 0.0, round: 0 }
}

fn read(text: &str) -> Pattern {
    text.parse().unwrap()
}

/// How far the most distant pair of neighbours is apart, compared with the nearest.
fn ratio(l: &Laid) -> f64 {
    l.even.next[1] / l.even.next[0]
}

#[test]
fn each_string_of_a_bulb_gets_the_same_sector_of_all_rings() {
    let area = disc(60.0);
    let laid = lay(&read(""), &ask(&area, &[6, 6, 6], 130.0)).unwrap();
    assert_eq!(laid.pattern.to_string(), "rings 12 6");
    assert_eq!(crossings(&laid.spots, &[6, 6, 6]), 0);
    assert!(laid.even.next[0] > 10.0 && ratio(&laid) < 1.15, "{:?}", laid.even);
    // A third of a turn makes one string of the other.
    let middle = Vec2::new(100.0, 100.0);
    for (a, b) in laid.spots[..6].iter().zip(&laid.spots[6..]) {
        let turned = middle + (a.at - middle).rotated(ecad_geom::Angle(120.0));
        assert!((turned - b.at).length() < 1e-6 && (b.way - a.way - 120.0).to_radians().cos() > 1.0 - 1e-9, "{a:?} {b:?}");
    }
    // Strings of seven can't have that on rings of 14 and 7.
    let seven = lay(&read(""), &ask(&area, &[7; 3], 130.0)).unwrap();
    assert!(["rings 15 6", "rings 12 9"].contains(&seven.pattern.to_string().as_str()), "{}", seven.pattern);
    // They run through the parts, so each step on a ring goes the way that its part lies.
    for w in laid.spots[..4].windows(2) {
        let step = w[1].at - w[0].at;
        let along = Vec2::new(1.0, 0.0).rotated(ecad_geom::Angle(w[0].way));
        assert!(step.dot(along) > 0.9 * step.length(), "{w:?}");
    }
}

#[test]
fn other_numbers_need_no_new_words() {
    let area = disc(80.0);
    for n in [12, 13, 16, 17, 24, 36, 61] {
        let strings = [n];
        let laid = lay(&read(""), &ask(&area, &strings, 0.0)).unwrap();
        assert_eq!(laid.spots.len(), n);
        assert_eq!(crossings(&laid.spots, &strings), 0, "{n}");
        // A perfect honeycomb would be this far apart.
        let ideal = (2.0 * std::f64::consts::PI * 1600.0 / 3f64.sqrt() / n as f64).sqrt();
        assert!(laid.even.next[0] > 0.6 * ideal, "{n}: {:?} of {ideal:.1}, {}", laid.even, laid.pattern);
    }
    // Rings that somebody numbered go on for more parts.
    let more = lay(&read("rings 12 6"), &ask(&area, &[24], 0.0)).unwrap();
    assert_eq!(more.pattern.to_string(), "rings 16 8");
}

#[test]
fn a_panel_gets_rows_that_all_begin_at_one_side() {
    let area = plate(80, 80);
    let laid = lay(&read(""), &ask(&area, &[4; 4], 0.0)).unwrap();
    assert_eq!(laid.pattern.to_string(), "grid 4 x 4");
    assert_eq!(laid.even.next, [20.0, 20.0]);
    assert!((0..4).all(|s| laid.spots[4 * s].at.x == 10.0 && laid.spots[4 * s].way == 0.0));
    // Strings of 8 take two rows each, and come back to where they began.
    let long = lay(&read(""), &ask(&area, &[8, 8], 0.0)).unwrap();
    assert!((0..2).all(|s| long.spots[8 * s].at.x == 10.0 && long.spots[8 * s + 7].at.x == 10.0));
    assert_eq!(crossings(&long.spots, &[8, 8]), 0);
    // What drives the strings stands where they end, and there is no less room between the rows for that.
    let driven = lay(&read(""), &ask(&area, &[7; 4], 100.0)).unwrap();
    assert_eq!(driven.pattern.to_string(), "grid 7 x 4");
    let last = driven.spots.iter().map(|s| s.at.x).fold(0.0, f64::max);
    assert!(80.0 - last - 1.5 >= 9.0 - 1e-6 && (driven.spots[7].at.y - driven.spots[0].at.y - 20.0).abs() < 1e-6, "{last}");
    // Strings of two rows end where they began, and so the others stand there.
    let back = lay(&read(""), &ask(&area, &[8, 8], 100.0)).unwrap();
    assert!(back.spots.iter().all(|s| s.at.x >= 10.5 - 1e-6), "{:?}", back.spots[0]);
    // Screws in the corners have room.
    let screwed = lay(&read(""), &Ask { corner: 8.0, ..ask(&area, &[8; 8], 0.0) }).unwrap();
    assert!(screwed.spots.iter().all(|s| s.at.x.min(80.0 - s.at.x) - 1.5 >= 8.0 - 1e-6 || s.at.y.min(80.0 - s.at.y) - 1.0 >= 8.0 - 1e-6));
    let staggered = lay(&read("staggered grid 4 x 4"), &ask(&area, &[4; 4], 0.0)).unwrap();
    assert!(staggered.even.next[0] >= 20.0);
}

#[test]
fn a_strip_gets_one_row_that_goes_on_on_the_next_strip() {
    let area = plate(200, 12);
    let laid = lay(&read(""), &ask(&area, &[12], 0.0)).unwrap();
    let step = 200.0 / 12.0;
    assert!((laid.spots[0].at.x - step / 2.0).abs() < 1e-6 && laid.spots.iter().all(|s| (s.at.y - 6.0).abs() < 1e-6));
    assert!((laid.even.next[1] - step).abs() < 1e-6);
}

#[test]
fn any_shape_and_any_number_gets_even_shares() {
    // An L.
    let ring: Ring = [(0, 0), (80, 0), (80, 30), (30, 30), (30, 80), (0, 80)].map(|(x, y)| pt(x * MM, y * MM)).to_vec();
    let area: PolySet = ring.into();
    let strings = [5, 5, 5];
    let laid = lay(&read(""), &ask(&area, &strings, 0.0)).unwrap();
    assert_eq!(laid.pattern.to_string(), "even");
    assert_eq!(crossings(&laid.spots, &strings), 0);
    assert!(laid.even.next[0] > 11.0 && ratio(&laid) < 1.6, "{:?}", laid.even);
    // A prime number on a square plate.
    let laid = lay(&read(""), &ask(&plate(60, 60), &[17], 0.0)).unwrap();
    assert!(laid.even.next[0] > 11.0, "{:?} {}", laid.even, laid.pattern);
    assert_eq!(crossings(&laid.spots, &[17]), 0);
}

#[test]
fn along_the_edge_all_steps_are_equal() {
    let area = plate(100, 60);
    let laid = lay(&read("along the edge 5"), &ask(&area, &[20], 0.0)).unwrap();
    let on_edge = |p: &Spot| (p.at.x - 5.0).abs().min((95.0 - p.at.x).abs()).min((p.at.y - 5.0).abs()).min((55.0 - p.at.y).abs()) < 0.01;
    assert!(laid.spots.iter().all(on_edge), "{:?}", laid.spots);
    assert!(laid.even.next[0] > 9.0, "{:?}", laid.even);
}

#[test]
fn a_new_board_is_as_large_as_the_pattern_needs() {
    let none = PolySet::new();
    let ask = ask(&none, &[6, 6, 6], 130.0);
    let [round, _] = size(&read("rings"), &ask, true, 12.0);
    assert!((50.0..70.0).contains(&round), "{round}");
    assert_eq!(size(&read("grid 6 x 3 pitch 10"), &ask, false, 12.0), [60.0, 30.0]);
    let [w, h] = size(&read("row pitch 15"), &ask, false, 12.0);
    assert!(w == 270.0 && h < 25.0, "{w} {h}");
}

#[test]
fn what_has_no_room_says_so() {
    let area = plate(10, 10);
    assert!(lay(&read("grid"), &ask(&area, &[100], 0.0)).is_none());
}
