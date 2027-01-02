//! Proposals over the whole range of what somebody may ask: each one holds, turns, and has the ratio that was wanted.
use app_cog::plan::*;
use app_cog::stuff::find;
use app_cog::worm;
use std::time::Instant;

fn each(kind: Kind, asks: impl Iterator<Item = Ask>) {
    let (mut n, mut none, mut slow, mut bad) = (0, vec![], (0.0, String::new()), vec![]);
    for q in asks {
        let t = Instant::now();
        let name = format!("{} Nm {} /min i {} {} on {} {}°", q.torque, q.speed, q.ratio, q.of[0].key, q.of[1].key, q.lean);
        n += 1;
        match propose(&q) {
            Err(e) => none.push(format!("{name}: {}", e.english())),
            Ok((s, why)) => {
                let j = s.judge(&q).unwrap();
                if n % 9 == 1 { println!("{name}\n   {s:?}\n   {:?} gets {:.3} a {}\n   {:?}", j.least(), j.gets, j.apart, why); }
                let (r, f) = j.least();
                if !j.wrong.is_empty() || r < 1.0 || f < 1.0 || (j.ratio / q.ratio - 1.0).abs() > 0.031 || why.is_empty() { bad.push(format!("{name}: {s:?} {j:?}")); }
                if kind != Kind::Worm { for g in s.meshes().unwrap() { let c = g.clash(97); if c > 0.002 * s.m { bad.push(format!("{name}: {c} mm in each other {s:?}")); } if g.contact() < 1.1 { bad.push(format!("{name}: contact {} {s:?}", g.contact())); } } }
                if let Some(a) = q.apart && (j.apart - a).abs() > 1e-6 { bad.push(format!("{name}: {} mm apart", j.apart)); }
            }
        }
        let t = t.elapsed().as_secs_f64();
        if t > slow.0 { slow = (t, name); }
    }
    println!("{kind:?}: {n} asked, {} not possible, slowest {:.2} s {}", none.len(), slow.0, slow.1);
    for l in none.iter().take(8) { println!("  no: {l}"); }
    assert!(bad.is_empty(), "{} bad\n{}", bad.len(), bad.iter().take(6).cloned().collect::<Vec<_>>().join("\n"));
    assert!(none.len() * 5 < n, "too few possible");
}
const OF: [[&str; 2]; 5] = [["16MnCr5", "16MnCr5"], ["42CrMo4", "C45"], ["C45", "GJS-600"], ["PETG", "PETG"], ["POM", "POM"]];

#[test]
fn pairs() {
    let mut l = vec![];
    for of in OF { for (t, v) in [(0.2, 3000.0), (5.0, 1500.0), (300.0, 100.0)] { for u in [0.4, 1.0, 2.5, 5.0] { for lean in [0.0, 15.0] {
        let soft = find(of[0]).unwrap().kind.is_plastic();
        l.push(Ask { lean, ..Ask::new(Kind::Pair, if soft { t / 10.0 } else { t }, if soft { v / 10.0 } else { v }, u, 2000.0, of.map(|k| find(k).unwrap())) });
    } } } }
    l.push(Ask { apart: Some(80.0), ..Ask::new(Kind::Pair, 20.0, 1500.0, 3.0, 5000.0, [find("16MnCr5").unwrap(); 2]) });
    l.push(Ask { apart: Some(61.3), lean: 20.0, ..Ask::new(Kind::Pair, 20.0, 1500.0, 2.0, 5000.0, [find("16MnCr5").unwrap(); 2]) });
    each(Kind::Pair, l.into_iter());
}
#[test]
fn planetary() {
    let mut l = vec![];
    for of in OF { for (t, v) in [(0.5, 3000.0), (100.0, 300.0)] { for u in [3.2, 4.0, 6.0, 10.0] { for lean in [0.0, 20.0] {
        let soft = find(of[0]).unwrap().kind.is_plastic();
        l.push(Ask { lean, ..Ask::new(Kind::Planets, if soft { t / 10.0 } else { t }, if soft { v / 10.0 } else { v }, u, 2000.0, of.map(|k| find(k).unwrap())) });
    } } } }
    each(Kind::Planets, l.into_iter());
}
#[test]
fn worms() {
    let mut l = vec![];
    for of in [["16MnCr5", "CuSn12Ni"], ["C45", "CuSn12"], ["16MnCr5", "POM"]] { for (t, v) in [(0.1, 3000.0), (10.0, 1500.0)] { for u in [5.0, 10.0, 20.0, 40.0, 60.0] {
        l.push(Ask::new(Kind::Worm, if of[1] == "POM" { t / 10.0 } else { t }, v, u, 2000.0, of.map(|k| worm::find(k).unwrap())));
    } } }
    each(Kind::Worm, l.into_iter());
}
#[test]
fn the_axes_follow_the_numbers() {
    let q = Ask::new(Kind::Pair, 20.0, 1500.0, 3.0, 5000.0, [find("16MnCr5").unwrap(); 2]);
    let (mut s, _) = propose(&q).unwrap();
    let a = s.apart().unwrap();
    s.m *= 2.0;
    assert!((s.apart().unwrap() - 2.0 * a).abs() < 0.05, "{a} {}", s.apart().unwrap());
    s.z[1] += 4;
    assert!((s.apart().unwrap() - 2.0 * a - 4.0 * s.m / 2.0).abs() < 0.3);
    let b = s.apart().unwrap() + 0.7;
    s.bring(b).unwrap();
    assert!((s.apart().unwrap() - b).abs() < 1e-9);
    assert!(s.bring(b * 2.0).unwrap_err().contains("apart"));
}
