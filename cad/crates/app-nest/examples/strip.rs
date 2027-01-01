//! Compares the search with published numbers: the test sets of the nesting community as one strip, as long as needed.
//! `cargo run --release -p app-nest --example strip -- folder-of-json seconds [names]`
use app_nest::*;
use kern_math::Vec2;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (dir, secs) = (&a[0], a[1].parse::<f64>().unwrap());
    for name in &a[2..] {
        let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(format!("{dir}/{name}.json")).unwrap()).unwrap();
        let h = v["strip_height"].as_f64().unwrap();
        // the sets have units of their own: made as large as a real sheet. A ten thousandth more height, as in the paper of sparrow
        let k = 1000.0 / h;
        let parts: Vec<Part> = v["items"].as_array().unwrap().iter().map(|i| {
            let l: Vec<Vec2> = i["shape"]["data"].as_array().unwrap().iter().map(|p| Vec2::new(p[0].as_f64().unwrap() * k, p[1].as_f64().unwrap() * k)).collect();
            let l = if l[0].dist(l[l.len() - 1]) < 1e-9 { l[1..].to_vec() } else { l };
            let r = &i["orientation"]["rotation"];
            let turn = match (r["mode"].as_str().unwrap(), r["angles"].as_array().map_or(0, |a| a.len())) { ("continuous", _) => Turn::Any, (_, 4) => Turn::Quarter, (_, 2) => Turn::Half, _ => Turn::Fixed };
            // `ANY=1`: every part may be turned as one likes
            let turn = if std::env::var("ANY").is_ok() { Turn::Any } else { turn };
            Part { name: String::new(), outer: Ring::corners(&l), count: i["demand"].as_u64().unwrap() as usize, turn, ..Default::default() }
        }).collect();
        let area: f64 = parts.iter().map(|p| p.area() * p.count as f64).sum();
        let n: usize = parts.iter().map(|p| p.count).sum();
        let ask = Ask { parts, stock: vec![Stock { name: "strip".into(), w: 5.0 * area / 1000.0 + 2000.0, h: 1000.1, count: Some(1), price: 1.0, rest: false }], gap: 0.0, edge: 0.0, inside: false, seed: 1 };
        let began = std::time::Instant::now();
        let say = |m: &Nest| if std::env::var("SAY").is_ok() { eprintln!("{:7.2} s {:.2} %", began.elapsed().as_secs_f64(), 100.0 * m.share(&ask)); };
        let m = nest(&ask, &Watch { stop: &AtomicBool::new(false), time: Duration::from_secs_f64(secs), better: &say, hands: std::thread::available_parallelism().map_or(3, |n| n.get()) });
        let bad = wrong(&m, &ask);
        println!("{name}: {n} parts, {:.2} % in {:.0} s, length {:.3}, {} left, {} wrong", 100.0 * m.share(&ask), began.elapsed().as_secs_f64(), m.sheets[0].used / k, m.left.len(), bad.len());
    }
}
