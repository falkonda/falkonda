//! Says what a board means for a case: `cargo run -p app-board --example facts -- board.kicad_pcb`
use app_doc::tree::Save;
fn main() {
    for p in std::env::args().skip(1) {
        let t = std::time::Instant::now();
        match app_board::read(std::path::Path::new(&p), None) {
            Ok(r) => {
                let b = &r.board;
                println!("{}: {} x {} x {}, corners {}, odd {}, {} meshes, {:.0} ms", b.name, b.w, b.d, b.t, b.r, b.odd, r.looks.len(), t.elapsed().as_secs_f64() * 1e3);
                for n in &r.notes { println!("  {}", n.english()); }
                for h in &b.pegs { println!("  {} {} {} d{}", h.id, h.x, h.y, h.d); }
                for t in &b.things { let mut s = String::new(); t.save().write(&mut s); if t.kind != app_doc::case::Kind::Part || std::env::var_os("ALL").is_some() { println!("  {s}"); } }
            }
            Err(e) => println!("{p}: {}", e.english()),
        }
    }
}
