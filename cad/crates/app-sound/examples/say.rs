//! Tries the loudspeakers: a tone for a fifth of a second at the beginning of each of five seconds. If the microphone hears it (or is the
//! monitor of the loudspeakers), it says how late each tone came, in milliseconds.
use std::time::{Duration, Instant};
fn main() -> Result<(), String> {
    let l = (0..app_sound::RATE as usize * 5).map(|i| { let t = i as f64 / f64::from(app_sound::RATE); [if t % 1.0 < 0.2 { (t * 1000.0 * std::f64::consts::TAU).sin() as f32 * 0.6 } else { 0.0 }; 2] }).collect();
    let mut r = app_sound::Recorder::start();
    while !r.ready()? { std::thread::sleep(Duration::from_millis(1)); }
    // the first samples were taken a little before they came
    while r.long() == 0.0 { std::thread::sleep(Duration::from_millis(1)); }
    let begun = Instant::now() - Duration::from_secs_f64(r.long());
    std::thread::sleep(Duration::from_millis(500));
    let since = Instant::now();
    let p = app_sound::Playing::start(std::sync::Arc::new(l), 0.0, since);
    std::thread::sleep(Duration::from_millis(5500));
    if let Some(e) = p.trouble() { println!("{e}"); }
    let (rate, l) = r.take();
    let (top, mut quiet) = (l.iter().fold(0f32, |a, v| a.max(v.abs())), usize::MAX / 2);
    for (i, v) in l.iter().enumerate() { if v.abs() > top * 0.3 && top > 0.01 { if quiet > rate as usize / 20 { let t = i as f64 / f64::from(rate) - (since - begun).as_secs_f64(); println!("heard at {t:.3} s, {:.0} ms late", (t - t.round()) * 1e3); } quiet = 0; } else { quiet += 1; } }
    println!("{:.2} s heard", l.len() as f64 / f64::from(rate));
    Ok(())
}
