//! Writes the page of a made-up machine: `cargo run -p app-page --example sample -- out.html [parts] [corners around what is round]`.
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let n = |i: usize, d: usize| a.get(i).and_then(|v| v.parse().ok()).unwrap_or(d);
    let m = app_page::sample::machine(n(1, 60), n(2, 64));
    let t: usize = m.stands.iter().map(|s| m.forms[s.form as usize].faces.iter().map(|f| f.tri.len()).sum::<usize>()).sum();
    let p = app_page::html::page(&m, Some(&app_page::poster::png(&m)));
    println!("{} parts, {t} triangles, {} bytes, the design {}", m.stands.len(), p.len(), m.write().len());
    if let Some(o) = a.first() { std::fs::write(o, p).unwrap(); }
}
