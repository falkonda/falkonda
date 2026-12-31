// scratch: what tracks and vias of the classes need, and what the engineers' have
use ecad_autoroute::{strip, task::Task};
use ecad_board::Board;
use ecad_rules::Rules;
use ecad_shape::Places;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let board = Board::open(a[1].as_ref()).unwrap();
    let mut bare = board.clone();
    strip(&mut bare).unwrap();
    let places = Places::new(&bare);
    let rules = Rules::load(&bare, &places);
    let task = Task::new(&bare, &rules, &places);
    let mut n = vec![0; task.classes.len()];
    task.nets.iter().filter(|n| n.pins.len() > 1).for_each(|x| n[x.class] += x.pins.len() - 1);
    let mut order: Vec<usize> = (0..n.len()).filter(|&c| n[c] > 0).collect();
    order.sort_by_key(|&c| std::cmp::Reverse(n[c]));
    println!("step {:.4} areas {}", task.grid_step() / 1e6, task.areas.len());
    for &c in order.iter().take(16) {
        let k = &task.classes[c];
        let g = |l: usize| task.usual_gap(c, c, 1 << l);
        let mm = |v: f64| v / 1e6;
        println!("{:40} {:4} links | out {:.3} thin {:.3} gap {:.3} | in {:.3} thin {:.3} gap {:.3} | via {:.3}/{:.3} small {:?} gap track {:.3} vias {:.3}", k.name, n[c], mm(k.width[0]), mm(k.thinnest[0]), mm(g(0).track), mm(k.width[4]), mm(k.thinnest[4]), mm(g(4).track), mm(k.via.width), mm(k.via.drill), k.small_via.map(|v| (mm(v.width), mm(v.drill))), mm(g(4).via), mm(g(4).vias));
    }
    for z in &task.areas { let c = order[0]; println!("area both {:.3} {:.3} {:.3} one {:.3}", z.both[c][c].track / 1e6, z.both[c][c].via / 1e6, z.both[c][c].vias / 1e6, z.one[c][c].track / 1e6); }
    // Histogram of the gaps between parallel tracks of the same class, by class and layer.
    let class_of = |net: i32| task.nets[net as usize].class;
    let mut near: std::collections::BTreeMap<(usize, i64), f64> = Default::default();
    let ts: Vec<_> = board.tracks.iter().filter(|t| t.width > 0 && t.layer != task.layers[0]).collect();
    for (i, a) in ts.iter().enumerate() {
        let (ax, ay) = ((a.end.x - a.start.x) as f64, (a.end.y - a.start.y) as f64);
        let al = ax.hypot(ay);
        if al < 1e6 { continue }
        let mut best = (f64::INFINITY, 0);
        for (k, b) in ts.iter().enumerate() {
            if i == k || a.net == b.net || a.layer != b.layer { continue }
            let (bx, by) = ((b.end.x - b.start.x) as f64, (b.end.y - b.start.y) as f64);
            let bl = bx.hypot(by);
            if bl < 1e6 || (ax * by - ay * bx).abs() > 0.01 * al * bl { continue }
            let t = |x: i32, y: i32| ((x - a.start.x) as f64 * ax + (y - a.start.y) as f64 * ay) / al;
            let (t0, t1) = (t(b.start.x, b.start.y), t(b.end.x, b.end.y));
            if t0.max(t1).min(al) - t0.min(t1).max(0.0) < 0.5e6 { continue }
            let d = ((b.start.x - a.start.x) as f64 * ay - (b.start.y - a.start.y) as f64 * ax).abs() / al - (a.width + b.width) as f64 / 2.0;
            if d > 0.0 && d < best.0 { best = (d, b.net.0) }
        }
        if best.0 < 3e6 && class_of(a.net.0 as i32) == class_of(best.1 as i32) { *near.entry((class_of(a.net.0 as i32), (best.0 / 25_400.0).round() as i64)).or_default() += al / 1e6; }
    }
    for &c in order.iter().take(6) { println!("{}: {}", task.classes[c].name, near.iter().filter(|e| e.0.0 == c && *e.1 > 30.0).map(|(k, v)| format!("{:.3}:{v:.0}", k.1 as f64 * 0.0254)).collect::<Vec<_>>().join(" ")); }
}
