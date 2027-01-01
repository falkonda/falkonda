//! Tries the microphone: `hear SECONDS [OUT.raw]` says how long and how loud it was. OUT holds the samples as 32 bit numbers.
fn main() -> Result<(), String> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let mut r = app_sound::Recorder::start();
    let from = std::time::Instant::now();
    while !r.ready()? { std::thread::sleep(std::time::Duration::from_millis(2)); }
    println!("ready after {:.0} ms", from.elapsed().as_secs_f64() * 1e3);
    std::thread::sleep(std::time::Duration::from_secs_f64(a.first().and_then(|s| s.parse().ok()).unwrap_or(2.0)));
    let (rate, l) = r.take();
    println!("{:.3} s at {rate} Hz, at most {:.3}", l.len() as f64 / f64::from(rate), l.iter().fold(0f32, |a, v| a.max(v.abs())));
    if let Some(o) = a.get(1) { std::fs::write(o, l.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<_>>()).map_err(|e| e.to_string())?; }
    Ok(())
}
