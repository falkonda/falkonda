//! Shapes against each other: what a file of another program says must be the same as the part it came from, and what was
//! changed must be found and named.
mod common;
use app_differ::{Did, Shapes, Solid, shapes, sums, way_words};
use common::Dice;
use kern_occt::{Body, Occt};
use kern_script::kernel::{Ctx, Format, Kernel, Part};
use kern_script::{Options, Runner};

fn run(text: &str) -> Vec<Solid> {
    let r = Runner::new(Occt).run(text, &Options::default());
    assert!(r.ok(), "{text}\n{r}");
    r.bodies.iter().filter(|(n, _)| n == "b").flat_map(|(_, l)| l.iter()).map(|b| Solid { name: "b".into(), body: b.clone(), density: Some(2.7) }).collect()
}
fn step(l: &[Solid]) -> String {
    let parts: Vec<Part<'_, Body>> = l.iter().map(|s| Part { name: &s.name, bodies: std::slice::from_ref(&s.body) }).collect();
    String::from_utf8(Occt.write(&Ctx::new(0, Default::default()), Format::Step, &parts).unwrap()).unwrap()
}
fn read(text: &str) -> Vec<Solid> { kern_occt::file::bodies(&Ctx::new(0, Default::default()), text.as_bytes()).unwrap().into_iter().map(|body| Solid { name: "b".into(), body, density: Some(2.7) }).collect() }
fn say(s: &Shapes) -> String { let mut t: Vec<String> = s.spots.iter().map(|c| format!("{} {}: {}", match c.did { Did::Added => "+", Did::Removed => "-", Did::Changed => " " }, c.name.english(), c.words.english())).collect(); t.extend(sums(&s.before, &s.after).into_iter().map(|(n, a, b)| format!("{} {} → {}", n.english(), a.english(), b.english()))); t.extend(s.moved.iter().map(|m| String::from(way_words(m, kern_math::Vec3::ZERO)))); t.join("\n") }

/// As another program would write it: fewer digits.
fn rough(step: &str, digits: usize) -> String {
    let (mut out, mut num) = (String::new(), String::new());
    let done = |num: &mut String, out: &mut String| { if num.contains('.') && let Ok(v) = num.parse::<f64>() { let mut t = format!("{:.*E}", digits - 1, v); if !t.contains('.') { t = t.replace('E', ".E"); } out.push_str(&t); } else { out.push_str(num); } num.clear(); };
    let mut text = false;
    for c in step.chars() {
        if c == '\'' { text = !text; }
        if !text && (c.is_ascii_digit() || c == '.' && !num.is_empty() || (c == '-' || c == '+') && (num.is_empty() || num.ends_with('E')) || c == 'E' && num.contains('.')) && !out.ends_with('#') && !out.ends_with(|c: char| c.is_ascii_alphanumeric() || c == '_') { num.push(c); } else { done(&mut num, &mut out); out.push(c); }
    }
    out
}

/// On four threads of their own: a script runs on one more, which those of the pool must not wait for.
fn each(n: usize, f: impl Fn(usize) -> Vec<String> + Sync) -> Vec<String> {
    let next = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|s| { let l: Vec<_> = (0..4).map(|_| s.spawn(|| { let mut v = vec![]; loop { let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed); if i >= n { return v; } v.extend(f(i)); } })).collect(); l.into_iter().flat_map(|t| t.join().unwrap()).collect() })
}

const PARTS: [&str; 7] = [
    "b=box(80,60,10)\nb.fillet(5,Z)\nb.hole(6.6,at=grid(2,2,60,40),cbore=[11,6])\nboss=cylinder(12,20).at(z=10)\nb+=boss\nb.fillet(2,boss,concave)\nb.hole(14)\n",
    "b=box(66,86,24)\nb.fillet(5,Z)\nb.chamfer(1,bottom,outer)\nb.shell(2,top)\nposts=grid(2,2,56,76)\nb+=cylinder(4,22).at(posts,z=2)\nb.hole(2.6,at=posts,depth=12,on=top)\n",
    "b=cylinder(20,40)\nb.fillet(3,top)\nb.chamfer(2,bottom)\nb.hole(10)\n",
    "b=box(40,30,20)\nb.fillet(4)\n",
    "b=sphere(20)\nb-=cylinder(6,50).at(z=-25)\n",
    "b=box(50,50,8)+box(10,10,30).at(x=15)\nb.hole(5,at=[-15,-15])\nb.hole(5,at=[-15,15],csink=[10,90])\n",
    "b=loft(rect(40,20),circle(8).at(z=30))\n",
];

#[test]
fn the_same_part_from_a_file_differs_in_nothing() {
    let bad: Vec<String> = each(PARTS.len(), |i| {
        let t = PARTS[i];
        let a = run(t);
        let file = step(&a);
        let mut bad = vec![];
        for (how, b) in [("itself", a.clone()), ("STEP", read(&file)), ("STEP of 9 digits", read(&rough(&file, 9))), ("STEP of 7 digits", read(&rough(&file, 7)))] {
            for (x, y) in [(&a, &b), (&b, &a)] { let s = shapes(x, y).unwrap(); if !say(&s).is_empty() { bad.push(format!("part {i}, {how}:\n{}", say(&s))); } }
        }
        bad
    });
    assert!(bad.is_empty(), "{}", bad.join("\n\n"));
}

/// Files that programs of others have written from ours, or ours from theirs.
#[test]
fn a_file_of_another_program_differs_in_nothing() {
    let Ok(dir) = std::env::var("OTHERS") else { return };
    for f in std::fs::read_dir(dir).unwrap().flatten().map(|f| f.path()).filter(|p| p.to_string_lossy().ends_with(".a.step")) {
        let b = f.to_string_lossy().replace(".a.step", ".b.step");
        let (x, y) = (read(&std::fs::read_to_string(&f).unwrap()), read(&std::fs::read_to_string(&b).unwrap()));
        let s = shapes(&x, &y).unwrap();
        println!("{}: {}", f.display(), if say(&s).is_empty() { "the same".into() } else { say(&s) });
        assert!(say(&s).is_empty());
    }
}

#[test]
fn changes_of_a_shape_have_names() {
    let base = "b=box(80,60,10)\nb.fillet(5,Z)\nb.hole(6,at=[20,15])\nb.hole(6,at=[-20,15])\nb.hole(9,at=[0,-15])\n";
    let a = run(base);
    for (from, to, want) in [
        ("b.hole(9,", "b.hole(9.5,", "Hole: ⌀9 → ⌀9.5"),
        ("at=[20,15]", "at=[23,15]", "Hole ⌀6: Moved 3 mm in X"),
        ("b.hole(6,at=[20,15])\n", "", "- Hole ⌀6: 10 mm deep"),
        ("b.hole(9,", "b.hole(4,at=[0,5])\nb.hole(9,", "+ Hole ⌀4: 10 mm deep"),
        ("60,10)", "60,12)", "moved 2 mm out"),
        ("fillet(5", "fillet(6", "4 rounded edges: R5 → R6"),
        ("b.hole(9", "b-=box(10,8,3).at(z=7)\nb.hole(9", "+ Recess: 10 × 8 × 3 mm"),
        ("b.hole(9", "b+=box(10,8,3).at(z=9)\nb.hole(9", "+ Raised part: 10 × 8 × 2 mm"),
    ] {
        let s = shapes(&a, &run(&base.replace(from, to))).unwrap();
        println!("{from} → {to}\n{}\n", say(&s));
        assert!(say(&s).to_lowercase().contains(&want.to_lowercase()), "{from} → {to}: {}", say(&s));
        assert!(s.moved.is_none());
    }
    // a free surface
    let loft = "b=loft(rect(40,20),circle(8).at(z=30))\n";
    let s = shapes(&run(loft), &read(&step(&run(&loft.replace("(8)", "(8.03)"))))).unwrap();
    println!("{}\n", say(&s));
    assert!(!s.spots.is_empty() && say(&s).contains("free-form"), "{}", say(&s));
    // the same part somewhere else, and changed there
    for (to, n) in [("b=b.rotate(Z,90).at(x=100)\n", 0), ("b=b.rotate([1,2,3],33).at(x=7,y=3)\n", 0), ("b.hole(3)\nb=b.rotate(X,90).at(x=100)\n", 1)] {
        let s = shapes(&a, &run(&format!("{base}{to}"))).unwrap();
        println!("{to}{}\n", say(&s));
        assert!(s.moved.is_some() && s.spots.len() == n, "{to}{}", say(&s));
    }
}

/// Plates with everything on them at random, and one thing changed: always found, always one place, and nothing else named.
#[test]
fn random_changes_of_a_shape_are_found() {
    let n: u64 = std::env::var("ROUNDS").ok().and_then(|n| n.parse().ok()).unwrap_or(120);
    let bad: Vec<String> = each(n as usize, |seed| {
        let seed = seed as u64;
        let mut d = Dice(seed * 7919 + 3);
        let f = |d: &mut Dice, lo: f64, hi: f64| (lo + (hi - lo) * d.below(1000) as f64 / 1000.0).mul_add(100.0, 0.0).round() / 100.0;
        // places on a raster, so that nothing meets
        let mut spots: Vec<(i32, i32)> = (-2..=2).flat_map(|x| (-1..=1).map(move |y| (x, y))).collect();
        let mut v: Vec<(String, f64, f64, f64, String)> = vec![];
        for _ in 0..3 + d.below(6) {
            let (x, y) = spots.remove(d.below(spots.len()));
            let (r, k) = (f(&mut d, 3.0, 9.0), d.below(5));
            let s = match k { 0 => "b.hole(R,at=[X,Y])", 1 => "b.hole(R,at=[X,Y],depth=5,on=top)", 2 => "b.hole(R,at=[X,Y],csink=[R+4,90],on=top)", 3 => "b+=cylinder(R/2,6).at(x=X,y=Y,z=5)", _ => "b-=box(R,R+2,4).at(x=X,y=Y,z=4)" };
            v.push((s.into(), r, x as f64 * 18.0, y as f64 * 18.0, String::new()));
        }
        let write = |v: &[(String, f64, f64, f64, String)], h: f64| { let mut t = format!("b=box(100,64,{h})\nb.fillet(4,Z)\n"); for (s, r, x, y, _) in v { t += &(s.replace("X", &x.to_string()).replace("Y", &y.to_string()).replace('R', &r.to_string()) + "\n"); } t };
        let (mut w, mut h) = (v.clone(), 10.0);
        let i = d.below(w.len());
        let what = match d.below(5) { 0 => { w.remove(i); "gone" } 1 => { let (x, y) = spots[0]; w.push(("b.hole(R,at=[X,Y])".into(), 5.0, x as f64 * 18.0, y as f64 * 18.0, String::new())); "new" } 2 => { w[i].1 += f(&mut d, 0.05, 1.5); "size" } 3 => { w[i].2 += f(&mut d, 0.05, 2.0); "moved" } _ => { h += f(&mut d, 0.1, 3.0); "thicker" } };
        let (p, q) = (write(&v, 10.0), write(&w, h));
        let (a, b) = (run(&p), read(&rough(&step(&run(&q)), 9)));
        let s = shapes(&a, &b).unwrap();
        // a plate that grows over something low on it takes it away
        if what == "thicker" && h > 11.0 && v.iter().any(|v| v.0.starts_with("b+=")) { return if s.spots.is_empty() { vec![format!("seed {seed}: nothing found")] } else { vec![] }; }
        let did = match what { "gone" => Did::Removed, "new" => Did::Added, _ => Did::Changed };
        (s.spots.len() != 1 || s.spots[0].did != did || s.moved.is_some()).then(|| format!("seed {seed}, {what}: {} → {}\n{}\n{p}", if i < v.len() { format!("{:?}", v[i]) } else { String::new() }, w.get(i).map_or(String::new(), |w| format!("{w:?}")), say(&s))).into_iter().collect()
    });
    println!("{} of {n} found as one place with the right word", n as usize - bad.len());
    assert!(bad.is_empty(), "{}", bad.join("\n\n"));
}

/// Writes the parts of these tests for another program to read and write again.
#[test]
#[ignore = "writes files for `OTHERS`"]
fn files_for_others() { let dir = std::env::var("OTHERS").unwrap(); for (i, t) in PARTS.iter().enumerate() { std::fs::write(format!("{dir}/part{i}.a.step"), step(&run(t))).unwrap(); } }

/// A bolt circle that became larger is one change, and what moved together is told once.
#[test]
fn a_ring_of_holes_is_one_change() {
    let ring = |r: f64, n: usize| { let at: Vec<String> = (0..n).map(|i| { let w = std::f64::consts::TAU * i as f64 / n as f64; format!("[{},{}]", 5.0 + r * w.cos(), r * w.sin()) }).collect(); run(&format!("b=box(90,80,10)\nb.hole(4.5,at=[{}])\n", at.join(","))) };
    for (n, from, to) in [(6, 27.0, 28.0), (5, 30.0, 26.0), (3, 20.0, 21.5)] {
        let s = shapes(&ring(from, n), &ring(to, n)).unwrap();
        assert!(s.spots.len() == 1 && s.spots[0].name == format!("{n} holes ⌀4.5") && s.spots[0].words == format!("On a circle ⌀{} → ⌀{}", 2.0 * from, 2.0 * to), "{}", say(&s));
        assert_eq!((s.spots[0].old.len(), s.spots[0].new.len()), (n, n));
    }
    let step = |x: f64| run(&format!("b=box(90,80,10)\nb.hole(4.5,at=[{x},0])\nc=cylinder(8,4).at({x},0,8)\nb-=c\n"));
    let s = shapes(&step(0.0), &step(-2.0)).unwrap();
    assert!(s.spots.len() == 1 && s.spots[0].words.english().starts_with("Moved −2 mm in X, with "), "{}", say(&s));
}
