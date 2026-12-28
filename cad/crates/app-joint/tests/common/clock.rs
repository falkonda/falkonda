//! A clock that only runs while this thread does.

/// The time this thread has had on the processor, in ms: what other programs take in between does not count.
/// Where the system does not tell, the time that has gone by.
pub fn now() -> f64 {
    let had = std::fs::read_to_string("/proc/thread-self/schedstat").ok().and_then(|s| s.split(' ').next()?.parse::<f64>().ok());
    if let Some(ns) = had { return ns * 1e-6; }
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    START.get_or_init(std::time::Instant::now).elapsed().as_secs_f64() * 1e3
}
