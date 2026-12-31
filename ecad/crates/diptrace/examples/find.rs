// find FILE RADIUS value...: places where the whole or real value stands
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let d = std::fs::read(&a[1]).unwrap();
    for v in &a[2..] { let v: i64 = v.parse().unwrap();
        let r = ((v + 1_000_000_000) as u32).to_be_bytes();
        let at: Vec<usize> = d.windows(4).enumerate().filter(|w| w.1 == r).map(|w| w.0).collect();
        println!("{v}: {at:?}");
    }
}
