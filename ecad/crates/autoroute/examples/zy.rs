// scratch: pads and the engineers' copper as text
use ecad_autoroute::{strip, task::Task};
use ecad_board::Board;
use ecad_rules::Rules;
use ecad_shape::Places;
use std::io::Write;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let board = Board::open(a[1].as_ref()).unwrap();
    let mut bare = board.clone();
    strip(&mut bare).unwrap();
    let places = Places::new(&bare);
    let rules = Rules::load(&bare, &places);
    let task = Task::new(&bare, &rules, &places);
    let mut out = std::io::BufWriter::new(std::fs::File::create("/tmp/pins.txt").unwrap());
    for p in &task.pins {
        let layers = p.copper.iter().fold(0, |all, c| all | c.0);
        let b = p.copper.first().map(|c| c.1.bounds).unwrap();
        writeln!(out, "{} {} {:.4} {:.4} {:.4} {:.4} {}", p.net, layers, b.min.x as f64 / 1e6, b.min.y as f64 / 1e6, b.max.x as f64 / 1e6, b.max.y as f64 / 1e6, board.nets[p.net as usize].replace(' ', "_")).unwrap();
    }
    let mut out = std::io::BufWriter::new(std::fs::File::create("/tmp/human.txt").unwrap());
    let number = |l: ecad_board::Layer| task.layers.iter().position(|&o| o == l);
    let mm = |v: i32| v as f64 / 1e6;
    for t in &board.tracks {
        let Some(l) = number(t.layer) else { continue };
        writeln!(out, "{} {l} {l} {:.4} {:.4} {:.4} {:.4} {:.4} 0 0", t.net.0, mm(t.start.x), mm(t.start.y), mm(t.end.x), mm(t.end.y), mm(t.width)).unwrap();
    }
    for v in &board.vias {
        let (Some(t), Some(b)) = (number(v.top), number(v.bottom)) else { continue };
        writeln!(out, "{} {t} {b} {:.4} {:.4} {:.4} {:.4} {:.4} 0 0", v.net.0, mm(v.position.x), mm(v.position.y), mm(v.position.x), mm(v.position.y), mm(v.largest_size())).unwrap();
    }
}
