//! The loudspeakers and the microphone of this computer, for films.
//!
//! On Linux it talks to PulseAudio or PipeWire by itself, as `ecad-player` does, so that nothing has to be installed to build it.

mod mic;
pub use mic::Recorder;

use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::time::{Duration, Instant};

/// Samples in a second.
pub const RATE: u32 = ecad_player::RATE;
/// So much later than it is given something is heard: what lies ready here and at the sound server. Measured.
const LATE: f64 = 0.09;

/// Sound that is heard from a moment on. It ends when this is dropped.
pub struct Playing { _keeps: Sender<()>, news: Receiver<String> }
impl Playing {
    /// `at` seconds of it are over at the moment `since`.
    pub fn start(sound: Arc<Vec<[f32; 2]>>, at: f64, since: Instant) -> Self {
        let ((keeps, ends), (tell, news)) = (channel::<()>(), channel());
        std::thread::spawn(move || {
            let _ = cookie();
            let mut out = ecad_player::Player::new(1.0);
            let place = || (((at + since.elapsed().as_secs_f64() + LATE) * f64::from(RATE)) as usize).min(sound.len());
            let mut from = place();
            loop {
                match ends.try_recv() { Err(TryRecvError::Empty) => {} _ => return }
                if let Some(e) = out.trouble() { let _ = tell.send(e.to_string()); return; }
                let to = place();
                if to > from { out.push(&sound[from..to], 1.0); from = to; }
                if from >= sound.len() { std::thread::sleep(Duration::from_millis(200)); return; }
                std::thread::sleep(Duration::from_millis(8));
            }
        });
        Self { _keeps: keeps, news }
    }
    /// Why nothing can be heard, once.
    pub fn trouble(&self) -> Option<String> { self.news.try_recv().ok() }
}

/// Sound servers want 256 bytes from a file of this user, and refuse who sends none. Where no program has made that file yet, it is made here,
/// in the place and with the rights that the usual library for sound gives it.
#[cfg(all(unix, not(target_os = "macos")))]
fn cookie() -> Vec<u8> {
    use std::io::{Read, Write};
    use std::os::unix::fs::OpenOptionsExt;
    let of = |p: std::path::PathBuf| std::fs::read(p).ok().filter(|b| b.len() == 256);
    let folder = std::env::var_os("XDG_CONFIG_HOME").and_then(|d| of(std::path::PathBuf::from(d).join("pulse/cookie")));
    let seen = pulseaudio::cookie_path_from_env().and_then(of);
    // `ecad-player` looks only in the usual folder
    if seen.is_some() { return folder.or(seen).unwrap_or_default(); }
    let mut b = folder.unwrap_or_default();
    if b.is_empty() { b = vec![0; 256]; let _ = std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut b)); }
    let Some(d) = std::env::home_dir().map(|h| h.join(".config/pulse")) else { return b };
    if std::fs::create_dir_all(&d).is_ok() && let Ok(mut f) = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(d.join("cookie")) { let _ = f.write_all(&b); }
    b
}
#[cfg(any(windows, target_os = "macos"))]
fn cookie() {}
