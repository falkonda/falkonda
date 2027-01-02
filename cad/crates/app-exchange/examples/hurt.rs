//! Damaged copies of files: cut off, with holes, with wrong bytes. Says what a person would read, and how long it took: hurt FILE...
fn main() {
    for f in std::env::args().skip(1) {
        let Ok(b) = std::fs::read(&f) else { continue };
        let name = f.rsplit('/').next().unwrap_or(&f).to_string();
        let mut all: Vec<(String, Vec<u8>)> = [0, 1, 5, 50, 90, 99].iter().map(|p| (format!("cut {p}"), b[..b.len() * p / 100].to_vec())).collect();
        for part in [3, 2] { let (mut h, at) = (b.clone(), b.len() / part); let to = (at + 300).min(h.len()); h[at..to].fill(0); all.push((format!("hole {part}"), h)); }
        // the same wrong bytes each time
        for round in 0..6_u64 {
            let (mut h, mut x) = (b.clone(), 0x9e37_79b9_7f4a_7c15_u64.wrapping_mul(round + 1));
            for _ in 0..(1 << round) { x ^= x << 13; x ^= x >> 7; x ^= x << 17; let i = (x % h.len().max(1) as u64) as usize; if let Some(c) = h.get_mut(i) { *c = (x >> 40) as u8; } }
            all.push((format!("bytes {}", 1 << round), h));
        }
        for (what, h) in all {
            println!("{name}\t{what}\t...");
            let t = std::time::Instant::now();
            let r = std::panic::catch_unwind(|| if app_exchange::dwg::is_one(&h) { app_exchange::dwg::open(&h, "x").map(|d| format!("{} {}", d.part.map_or(String::new(), |p| p.report.short()), d.notes.join(" "))) } else { app_exchange::open(&h, "x").map(|o| format!("{} {}", o.report.short(), o.report.notes.join(" "))) });
            let said = match r { Ok(Ok(s)) => format!("opens\t{s}"), Ok(Err(e)) => format!("no\t{e}"), Err(_) => "PANIC".into() };
            println!("{name}\t{what}\t{:.1}\t{said}", t.elapsed().as_secs_f64());
        }
    }
}
