// scratch: how much of the engineers' track runs two abreast between vias below the chip
use ecad_autoroute::{strip, task::Task};
use ecad_board::Board;
use ecad_rules::Rules;
use ecad_geom::Vec2;
use ecad_shape::Places;
use std::collections::BTreeMap;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let b: Vec<f64> = a[2..6].iter().map(|v| v.parse().unwrap()).collect();
    let board = Board::open(a[1].as_ref()).unwrap();
    let mut bare = board.clone();
    strip(&mut bare).unwrap();
    let places = Places::new(&bare);
    let rules = Rules::load(&bare, &places);
    let task = Task::new(&bare, &rules, &places);
    let mut chips: BTreeMap<String, usize> = BTreeMap::new();
    task.sites.iter().for_each(|s| *chips.entry(format!("pitch {:.3} balls {:b}", s.pitch / 1e6, s.balls)).or_default() += 1);
    println!("{chips:?}");
    println!("step {:.4} mm, area {:?} layers {}", task.grid_step() / 1e6, task.bounds, task.layers.len());
    let is_in = |x: f64, y: f64| x > b[0] && x < b[2] && y > b[1] && y < b[3];
    let mut by: BTreeMap<usize, [f64; 4]> = BTreeMap::new();
    let mut gaps: BTreeMap<i64, f64> = BTreeMap::new();
    let mut widths: BTreeMap<i32, f64> = BTreeMap::new();
    let tracks: Vec<_> = board.tracks.iter().filter(|t| t.mid.is_none() && is_in(t.start.x as f64 / 1e6, t.start.y as f64 / 1e6) && is_in(t.end.x as f64 / 1e6, t.end.y as f64 / 1e6)).collect();
    let partner = |n: u32| task.nets[n as usize].partner.as_ref().map(|p| p.net);
    for t in &tracks {
        let Some(l) = task.layers.iter().position(|l| *l == t.layer) else { continue };
        let (s, e) = (t.start.vec(), t.end.vec());
        let long = (e - s).length();
        if long < 1.0 { continue }
        *widths.entry(t.width / 1000).or_default() += long / 1e6;
        let d = Vec2::new((e - s).x / long, (e - s).y / long);
        let is_pair = partner(t.net.0).is_some();
        // each 0.1 mm of it: closest foreign parallel track
        let steps = (long / 1e5).ceil() as usize;
        for i in 0..steps {
            let w = long * (i as f64 + 0.5) / steps as f64; let p = Vec2::new(s.x + d.x * w, s.y + d.y * w);
            let near = tracks.iter().filter(|o| o.layer == t.layer && o.net != t.net && Some(o.net.0) != partner(t.net.0)).map(|o| {
                let (a, c) = (o.start.vec(), o.end.vec());
                let v = c - a; let len = v.length().max(1.0); let u = Vec2::new(v.x / len, v.y / len);
                let k = ((p - a).x * u.x + (p - a).y * u.y).clamp(0.0, len);
                (p - Vec2::new(a.x + u.x * k, a.y + u.y * k)).length() - f64::from(o.width + t.width) / 2.0
            }).fold(f64::INFINITY, f64::min);
            let row = by.entry(l).or_default();
            let k = usize::from(is_pair) * 2 + usize::from(near < 170_000.0);
            row[k] += long / steps as f64 / 1e6;
            if !is_pair && near < 400_000.0 { *gaps.entry((near / 10_000.0) as i64 * 10).or_default() += long / steps as f64 / 1e6; }
        }
    }
    println!("layer: singles alone, singles two abreast, pairs alone, pairs abreast (mm)");
    by.iter().for_each(|(l, r)| println!("{l}: {:.0} {:.0} {:.0} {:.0}", r[0], r[1], r[2], r[3]));
    println!("gaps um: {:?}", gaps.iter().map(|(g, l)| format!("{g}:{l:.0}")).collect::<Vec<_>>().join(" "));
    println!("widths um: {:?}", widths.iter().filter(|w| *w.1 > 20.0).map(|(g, l)| format!("{g}:{l:.0}")).collect::<Vec<_>>().join(" "));
}
