use ecad_diptrace::binary::{board, bytes::Bytes};
fn main() {
    let quiet = std::env::args().any(|a| a == "-q");
    for f in std::env::args().skip(1).filter(|a| a != "-q") {
        let data = std::fs::read(&f).unwrap();
        let mut b = Bytes { data: &data, at: 8, wide: true };
        let mut last = Vec::new();
        let done = board::read(&mut b, &mut |at, s| last.push(format!("{at}: {s}")));
        let name = f.rsplit('/').next().unwrap();
        let ver = last.first().map(|s| s.split(" ").nth(1).unwrap_or("").to_owned());
        println!("{name} {ver:?} {} at {} of {}", if done.is_some() { "OK" } else { "FAIL" }, b.at, data.len());
        if !quiet { for l in last.iter().rev().take(4).rev() { println!("   {}", l.chars().take(900).collect::<String>()); } }
        else if done.is_none() { println!("   {}", last.last().cloned().unwrap_or_default().chars().take(100).collect::<String>()); }
    }
}
