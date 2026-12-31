use ecad_diptrace::binary::{board, bytes::Bytes};
fn main() {
    let all = std::env::args().any(|a| a == "-a");
    let quiet = std::env::args().any(|a| a == "-q" && a != "-a");
    for f in std::env::args().skip(1).filter(|a| a != "-q" && a != "-a") {
        let data = std::fs::read(&f).unwrap();
        let mut b = Bytes { data: &data, at: 1 + data[0] as usize, wide: true };
        let mut last = Vec::new();
        let mut log = |at, s| last.push(format!("{at}: {s}"));
        let done = if data.starts_with(b"\x06DTCLIB") && f.ends_with(".lib") { ecad_diptrace::binary::library::patterns(&mut b, &mut log) } else if data[0] == 6 { ecad_diptrace::binary::library::read(&mut b, &mut log) } else if data.starts_with(b"\x07DTSCHEM") { ecad_diptrace::binary::schematic::read(&mut b, &mut log) } else { board::read(&mut b, &mut log) };
        let name = f.rsplit('/').next().unwrap();
        let ver = last.first().map(|s| s.split(" ").nth(1).unwrap_or("").to_owned());
        println!("{name} {ver:?} {} at {} of {}", if done.is_some() { "OK" } else { "FAIL" }, b.at, data.len());
        if !quiet { for l in last.iter().rev().take(if all { 1 << 30 } else { 4 }).rev() { println!("   {}", l.chars().take(900).collect::<String>()); } }
        else if done.is_none() { println!("   {}", last.last().cloned().unwrap_or_default().chars().take(100).collect::<String>()); }
    }
}
