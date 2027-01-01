//! Ten harnesses, made after the kinds that the public examples of WireViz show: a plain cable, a crossed one with a braid,
//! splices, a bus, single sockets, a network cable, a motor, lights in a row, many wires, and a star. What each joins and
//! how much wire it takes stands here as it was worked out by hand.

use ecad_product::cables::{Harness, orders, wires_csv};
use ecad_product::trial::{Point, Step, groups, passes, steps};
use ecad_product::{End, lay, table, wireviz, workshop};
use std::collections::BTreeSet;

struct Known {
    name: &'static str,
    file: &'static str,
    /// What is joined, each group by itself: `CTRL 1 = FAN 1`.
    nets: &'static str,
    /// Metres by copper and colour, as they are cut, and of cables with a skin. By hand.
    metres: &'static [(&'static str, f64)],
}

const ALL: [Known; 10] = [
    Known {
        name: "fan",
        file: include_str!("harnesses/01-fan.yml"),
        nets: "CTRL 1 = FAN 1, CTRL 2 = FAN 2, CTRL 3 = FAN 3, CTRL 4 = FAN 4",
        metres: &[("black", 0.25), ("red", 0.25), ("yellow", 0.25), ("blue", 0.25)],
    },
    Known { name: "serial", file: include_str!("harnesses/02-serial.yml"), nets: "PC 2 = CNC 3, PC 3 = CNC 2, PC 5 = CNC 5, PC 7 = CNC 8, PC 8 = CNC 7", metres: &[("cable 5 × 0.25", 1.5)] },
    Known {
        name: "supply",
        file: include_str!("harnesses/03-supply.yml"),
        nets: "PSU 1 = LAMP 1 = PUMP 1 = FAN 2, PSU 2 = LAMP 2 = PUMP 2 = FAN 1",
        metres: &[("1.5 mm² (AWG 16) red", 0.6), ("1.5 mm² (AWG 16) black", 0.6), ("0.5 mm² (AWG 20) red", 0.2), ("0.75 mm² (AWG 18) red", 0.35), ("0.25 mm² red", 0.15), ("red", 1.3), ("black", 1.3)],
    },
    Known {
        name: "bus",
        file: include_str!("harnesses/04-bus.yml"),
        nets: "HOST 1 = S1 1 = S2 1 = S3 1, HOST 2 = S1 2 = S2 2 = S3 2, HOST 3 = S1 3 = S2 3 = S3 3, HOST 4 = S1 4 = S2 4 = S3 4",
        metres: &[("black", 0.52), ("red", 0.52), ("green", 0.52), ("yellow", 0.52)],
    },
    Known {
        name: "adapter",
        file: include_str!("harnesses/05-adapter.yml"),
        nets: "TTL 1 = PIN_1 1, TTL 3 = PIN_2 1, TTL 4 = PIN_3 1, TTL 5 = PIN_4 1, TTL 6 = PIN_5 1",
        // Eight inches are 203.2 mm.
        metres: &[("black", 0.2032), ("red", 0.2032), ("orange", 0.2032), ("yellow", 0.2032), ("green", 0.2032)],
    },
    Known {
        name: "network",
        file: include_str!("harnesses/06-network.yml"),
        nets: "A 1 = B 1, A 2 = B 2, A 3 = B 3, A 4 = B 4, A 5 = B 5, A 6 = B 6, A 7 = B 7, A 8 = B 8",
        metres: &[("cable 8 × 0.22", 2.0)],
    },
    Known {
        name: "machine",
        file: include_str!("harnesses/07-machine.yml"),
        nets: "DRIVE 1 = M 1, DRIVE 2 = M 2, DRIVE 3 = M 3, DRIVE 4 = M 4, DRIVE 7 = E 1, DRIVE 8 = E 2, DRIVE 9 = E 3, DRIVE 10 = E 4, DRIVE 12 = E 5",
        metres: &[("cable 4 × 1 mm²", 0.8), ("cable 5 × 0.14", 0.85)],
    },
    Known {
        name: "lights",
        file: include_str!("harnesses/08-lights.yml"),
        nets: "IN 1 = L1 1 = L2 1 = L3 1, IN 2 = L1 2 = L2 2 = L3 2, IN 3 = L1 3 = L2 3 = L3 3",
        metres: &[("red", 1.5), ("green", 1.5), ("white", 1.5)],
    },
    Known {
        name: "panel",
        file: include_str!("harnesses/09-panel.yml"),
        nets: "X1 1 = X2 25, X1 2 = X2 24, X1 3 = X2 23, X1 4 = X2 22, X1 5 = X2 21, X1 6 = X2 20, X1 7 = X2 19, X1 8 = X2 18, X1 9 = X2 17, X1 10 = X2 16, X1 11 = X2 15, X1 12 = X2 14, X1 13 = X2 13, X1 14 = X2 12, X1 15 = X2 11, X1 16 = X2 10, X1 17 = X2 9, X1 18 = X2 8, X1 19 = X2 7, X1 20 = X2 6, X1 21 = X2 5, X1 22 = X2 4, X1 23 = X2 3, X1 24 = X2 2, X1 25 = X2 1",
        metres: &[("cable 25 × 0.14", 4.5)],
    },
    Known {
        name: "star",
        file: include_str!("harnesses/10-star.yml"),
        nets: "X1 1 = X2 2 = X3 3 = X4 4, X1 2 = X1 3 = X2 1, X1 6 = X3 1",
        metres: &[("2.5 mm² (AWG 14) black", 1.2), ("1.5 mm² (AWG 16) black", 0.4), ("1 mm² (AWG 17) black", 0.9), ("white with green", 1.5), ("white with red", 1.5), ("violet", 1.9)],
    },
];

fn read(k: &Known) -> Harness {
    let mut all = wireviz::read(k.file, k.name).unwrap_or_else(|e| panic!("{}: {e}", k.name));
    assert_eq!(all.len(), 1, "{}", k.name);
    all.remove(0)
}

fn by_hand(nets: &str) -> BTreeSet<BTreeSet<Point>> {
    let point = |t: &str| t.trim().rsplit_once(' ').map(|(e, p)| (End::new("", e), p.to_owned())).unwrap();
    nets.split(", ").map(|g| g.split(" = ").map(point).collect()).collect()
}

/// What is joined, without places where there is no wire.
fn joined(h: &Harness) -> BTreeSet<BTreeSet<Point>> {
    groups(h).into_iter().filter(|g| g.len() > 1).map(|g| g.into_iter().map(|p| p.0).collect()).collect()
}

fn metres(h: &Harness, part: &str) -> f64 {
    let all = orders(std::slice::from_ref(h));
    let all = all.iter().filter(|o| o.unit == "m" && (o.what.ends_with(&format!(" {part}")) || o.what.starts_with(part)));
    all.map(|o| o.exact.unwrap()).sum()
}

#[test]
fn ten_harnesses_join_what_they_should() {
    for k in &ALL {
        assert_eq!(joined(&read(k)), by_hand(k.nets), "{}", k.name);
    }
}

#[test]
fn the_sums_of_wire_are_those_by_hand() {
    for k in &ALL {
        let h = read(k);
        assert!(h.doubts.is_empty(), "{}: {:?}", k.name, h.doubts);
        for (part, by_hand) in k.metres {
            let sum = metres(&h, part);
            assert!((sum - by_hand).abs() < 1e-6, "{}: {part} {sum} m instead of {by_hand} m\n{:#?}", k.name, orders(&[h]));
        }
        // And nothing beside them, in the lines that are cut: the sum of all colours is that of all wires.
        let cut: f64 = h.runs.iter().filter(|r| !h.jackets.iter().any(|j| j.runs.contains(&r.number))).map(|r| r.cut_mm).sum::<f64>() + h.jackets.iter().map(|j| j.length_mm).sum::<f64>();
        let ordered: f64 = orders(std::slice::from_ref(&h)).iter().filter(|o| o.what.starts_with("wire") || o.what.starts_with("cable")).filter_map(|o| o.exact).sum();
        assert!((cut / 1000.0 - ordered).abs() < 1e-6, "{}", k.name);
    }
}

/// Everything of a wire but its place in the drawing.
fn wires(h: &Harness) -> BTreeSet<String> {
    let inside = |n: usize| h.jackets.iter().find(|j| j.runs.contains(&n)).map(|j| j.name.clone());
    let one = |r: &ecad_product::cables::Run| {
        let mut feet = r.feet.clone().map(|f| h.foot(&f));
        feet.sort();
        let other = r.twisted.and_then(|t| h.runs.iter().find(|o| o.number == t)).map(|o| o.color.code());
        format!("{feet:?} {} {:?} {} {} {other:?} {:?}", r.color, r.wire_mm2, r.length_mm, r.cut_mm, inside(r.number))
    };
    h.runs.iter().map(one).collect()
}

#[test]
fn the_table_gives_the_same_again() {
    for k in &ALL {
        let h = read(k);
        let text = wires_csv(std::slice::from_ref(&h));
        // As it comes, and as spreadsheets in other countries write it.
        let other = text.replace(';', "").replace(',', ";");
        for text in [&text, &other] {
            let again = table::read(text, "x").unwrap_or_else(|e| panic!("{}: {e}", k.name));
            assert_eq!(again.len(), 1, "{}", k.name);
            assert_eq!(joined(&again[0]), by_hand(k.nets), "{}", k.name);
            assert_eq!(wires(&again[0]), wires(&h), "{}", k.name);
            assert_eq!(wires_csv(&again), wires_csv(std::slice::from_ref(&h)), "{}", k.name);
        }
    }
}

#[test]
fn wireviz_gives_the_same_again() {
    for k in &ALL {
        let h = read(k);
        let text = wireviz::write(std::slice::from_ref(&h));
        let again = wireviz::read(&text, k.name).unwrap_or_else(|e| panic!("{}: {e}\n{text}", k.name));
        assert_eq!(joined(&again[0]), by_hand(k.nets), "{}\n{text}", k.name);
        assert_eq!(wires(&again[0]), wires(&h), "{}\n{text}", k.name);
        let plugs = |h: &Harness| h.plugs.iter().map(|p| (p.end.clone(), p.kind.clone(), p.order.clone(), p.seal.clone(), p.blank.clone(), p.face.holes.len())).collect::<BTreeSet<_>>();
        assert_eq!(plugs(&again[0]), plugs(&h), "{}\n{text}", k.name);
    }
}

#[test]
fn the_test_finds_every_single_fault() {
    for k in &ALL {
        let h = read(k);
        let steps = steps(&h);
        let really = |h: &Harness| groups(h).into_iter().map(|g| g.into_iter().map(|p| p.0).collect()).collect::<Vec<Vec<Point>>>();
        let good = really(&h);
        assert!(passes(&steps, &good), "{}", k.name);
        // Each wire torn.
        for i in 0..h.runs.len() {
            let mut bad = h.clone();
            bad.runs.remove(i);
            // A braid that leads the same way hides it.
            let is_hidden = joined(&bad) == joined(&h);
            assert_eq!(passes(&steps, &really(&bad)), is_hidden, "{}: wire {i} torn", k.name);
            assert!(!is_hidden || k.name == "network", "{}: wire {i}", k.name);
        }
        // Every two that touch.
        for i in 0..good.len() {
            for j in 0..i {
                let mut bad = good.clone();
                let more = bad[i].clone();
                bad[j].extend(more);
                bad.remove(i);
                assert!(!passes(&steps, &bad), "{}: {i} touches {j}", k.name);
            }
        }
        // Every two wires with their ends in each other's place, unless that is the same.
        for i in 0..h.runs.len() {
            for j in 0..i {
                let mut bad = h.clone();
                let other = bad.runs[i].feet[1].clone();
                bad.runs[i].feet[1] = std::mem::replace(&mut bad.runs[j].feet[1], other);
                let is_same = joined(&bad) == joined(&h);
                assert_eq!(passes(&steps, &really(&bad)), is_same, "{}: {i} and {j} swapped", k.name);
            }
        }
        // So many joints as there are contacts beyond the first of each group.
        let joints = steps.iter().filter(|s| matches!(s, Step::Joined { .. })).count();
        assert_eq!(joints, good.iter().map(|g| g.len() - 1).sum::<usize>());
    }
}

/// Papers as ISO 216 has them, in millimetres.
const PAPERS: [(&str, [f64; 2]); 2] = [("A4", [210.0, 297.0]), ("A3", [420.0, 297.0])];

/// All straight strokes of a page in millimetres from its upper left corner.
fn strokes(page: &ecad_drawing::Drawing) -> (f64, f64, Vec<[[f64; 2]; 2]>) {
    let sheets = &page.scene.sheets;
    let mut out = Vec::new();
    for b in sheets.iter().flat_map(|s| &s.bars) {
        let (c, a) = (b.center.map(|v| f64::from(v) / 1e6), b.along.map(|v| f64::from(v) / 1e6));
        // The pen reaches beyond the ends by half of its width.
        let (long, pen) = (a[0].hypot(a[1]), f64::from(b.across) / 1e6);
        let a = a.map(|v| if long > pen { v * (1.0 - pen / long) } else { 0.0 });
        out.push([[c[0] - a[0], c[1] - a[1]], [c[0] + a[0], c[1] + a[1]]]);
    }
    (page.size[0], page.size[1], out)
}

#[test]
fn a_board_is_as_large_as_the_cable() {
    for k in &ALL {
        let h = read(k);
        for paper in PAPERS {
            let laid = lay::lay(&h, lay::WIDE).unwrap();
            assert_eq!(laid.crossed, 0, "{}", k.name);
            for (w, line) in h.tree.ways.iter().zip(&laid.ways) {
                assert!((lay::long(line) - w.length_mm).abs() < 0.05, "{}: {} is {} mm on the board", k.name, w.title(), lay::long(line));
            }
            // The ways hang together there as in the cable.
            for (w, line) in h.tree.ways.iter().zip(&laid.ways) {
                for (node, at) in w.ends.iter().zip([line[0], line[line.len() - 1]]) {
                    for o in h.tree.at(node) {
                        let k = usize::from(h.tree.ways[o].ends[1] == *node);
                        let other = &laid.ways[o];
                        let there = if k == 0 { other[0] } else { other[other.len() - 1] };
                        assert!((at[0] - there[0]).hypot(at[1] - there[1]) < 1e-6);
                    }
                }
            }
            let t = lay::tiles(&h, &laid, paper.1);
            let pages = lay::pages("test", &h, paper, lay::WIDE, "2027-01-01").unwrap();
            assert_eq!(pages.len(), t.count() + 1);
            let mut sides = t.size;
            sides.sort_by(f64::total_cmp);
            assert_eq!(sides, [paper.1[0].min(paper.1[1]), paper.1[0].max(paper.1[1])]);
            // Each page shows the same place of the board where it says, and no place is on none.
            let mut drawn = 0.0;
            for line in &laid.ways {
                let whole = lay::long(line);
                for s in 0..=(whole / 5.0) as usize {
                    let p = lay::part(line, 0.0, 5.0 * s as f64);
                    let p = p[p.len() - 1];
                    let mut is_there = false;
                    for row in 0..t.rows {
                        for column in 0..t.columns {
                            let on = t.on_page(p, column, row);
                            if (0..2).any(|i| on[i] < 12.0 || on[i] > t.size[i] - 12.0) {
                                continue;
                            }
                            let (.., all) = strokes(&pages[1 + row * t.columns + column]);
                            let near = all.iter().map(|[a, b]| to_line(on, *a, *b)).fold(f64::INFINITY, f64::min);
                            assert!(near < 0.1, "{} on {}: {near} mm beside it", k.name, paper.0);
                            is_there = true;
                        }
                    }
                    assert!(is_there, "{} on {}: {p:?} is on no page", k.name, paper.0);
                    drawn += 1.0;
                }
            }
            assert!(drawn > 10.0);
            // The lines to measure the printer with.
            for page in &pages[1..] {
                let (wide, high, all) = strokes(page);
                assert_eq!([wide, high], t.size);
                for way in 0..2 {
                    let is_ruler = |[a, b]: &[[f64; 2]; 2]| (a[1 - way] - b[1 - way]).abs() < 1e-6 && ((a[way] - b[way]).abs() - lay::RULER).abs() < 0.01;
                    assert!(all.iter().any(is_ruler), "{} on {}: {way} {:?}", k.name, paper.0, all.iter().filter(|[a, b]| (a[way] - b[way]).abs() > 90.0).collect::<Vec<_>>());
                }
            }
        }
    }
}

fn to_line(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let d = [b[0] - a[0], b[1] - a[1]];
    let whole = d[0] * d[0] + d[1] * d[1];
    let t = if whole == 0.0 { 0.0 } else { (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / whole).clamp(0.0, 1.0) };
    (p[0] - a[0] - d[0] * t).hypot(p[1] - a[1] - d[1] * t)
}

#[test]
fn what_cant_be_laid_says_why() {
    let text = "From,Pin,To,Pin\nJ1,1,J2,1\n";
    let h = &table::read(text, "x").unwrap()[0];
    assert!(lay::lay(h, lay::WIDE).unwrap_err().contains("how long"));
    let made = workshop::files("test", std::slice::from_ref(h), "2027-01-01");
    assert!(made.all.iter().any(|f| f.0 == "cables.pdf") && !made.all.iter().any(|f| f.0.contains("board")));
    assert_eq!(made.doubts.len(), 1, "{:?}", made.doubts);
}

/// To look at them: `HARNESS_TO=folder cargo test -p ecad-product --test harness all_files`.
#[test]
fn all_files_are_made() {
    for k in &ALL {
        let made = workshop::files(k.name, &[read(k)], "2027-01-01");
        assert_eq!((made.all.len(), made.doubts.len()), (7, 0), "{}: {:?}", k.name, made.doubts);
        let Some(folder) = std::env::var_os("HARNESS_TO") else { continue };
        let folder = std::path::Path::new(&folder).join(k.name);
        std::fs::create_dir_all(&folder).unwrap();
        made.all.iter().for_each(|(name, bytes)| std::fs::write(folder.join(name), bytes).unwrap());
    }
}

/// Files that somebody damaged: an answer or a remark, but never a crash, and never a harness that takes forever.
/// `HARNESS_OFTEN=1000` does more of them, and `HARNESS_LAST=folder` keeps those it is at.
#[test]
fn damaged_files_break_nothing() {
    let often: usize = std::env::var("HARNESS_OFTEN").ok().and_then(|n| n.parse().ok()).unwrap_or(40);
    const ODD: [&str; 14] = ["-1", "0", "1e308", "NaN", "99999999999", "", "[", "1-999999999", "9-1", "~", "-->", "\u{1F600}", "\"", "-0.5 m"];
    let damaged = move |k: &Known, mut seed: u64| {
        let mut read_well = 0;
        let mut dice = |n: usize| {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (seed >> 33) as usize % n.max(1)
        };
        let csv = wires_csv(&[read(k)]);
        for (text, is_table) in [(k.file, false), (&*csv, true)] {
            for round in 0..often {
                let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
                for _ in 0..1 + dice(3) {
                    let (at, other) = (dice(lines.len()), dice(lines.len()));
                    match dice(6) {
                        0 => drop(lines.remove(at)),
                        1 => lines.swap(at, other),
                        2 => lines.insert(other, lines[at].clone()),
                        3 => lines[at] = lines[at].chars().skip(dice(6)).collect(),
                        // One word becomes another one, or nonsense.
                        _ => {
                            let apart = |c: char| " ,:[]{}".contains(c);
                            let words: Vec<&str> = lines[at].split(apart).filter(|w| !w.is_empty()).collect();
                            let all: Vec<&str> = text.split(|c: char| apart(c) || c == '\n').filter(|w| !w.is_empty()).collect();
                            let Some(word) = words.get(dice(words.len())).copied() else { continue };
                            let new = if dice(2) == 0 { ODD[dice(ODD.len())] } else { all[dice(all.len())] };
                            lines[at] = lines[at].replacen(word, new, 1);
                        }
                    }
                    if lines.is_empty() {
                        break;
                    }
                }
                let text = lines.join("\n");
                if let Some(to) = std::env::var_os("HARNESS_LAST") {
                    std::fs::write(std::path::Path::new(&to).join(k.name), &text).unwrap();
                }
                let begin = std::time::Instant::now();
                let what = std::panic::catch_unwind(|| {
                    let made = if is_table { table::read(&text, "x") } else { wireviz::read(&text, "x") }?;
                    Ok::<usize, String>(workshop::files("x", &made, "2027-01-01").all.len())
                });
                let Ok(what) = what else { panic!("{} {round} breaks it:\n{text}", k.name) };
                read_well += usize::from(what.is_ok());
                assert!(begin.elapsed().as_secs() < 10, "{} {round} takes {:?}:\n{text}", k.name, begin.elapsed());
            }
        }
        read_well
    };
    let read_well: usize = std::thread::scope(|s| {
        let all: Vec<_> = ALL.iter().zip(1..).map(|(k, seed)| s.spawn(move || damaged(k, seed * 77))).collect();
        all.into_iter().map(|t| t.join().expect("it broke")).sum()
    });
    println!("{read_well} of {} were read", 20 * often);
}
