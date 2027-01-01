//! A report about a fault, made short enough for a form.

/// How the names of our own crates begin.
const OURS: [&str; 7] = ["app::", "app_", "ecad_", "falkonda::", "kern_", "occt", "render_"];
/// So many calls say where it happened.
const CALLS: usize = 30;

/// The text without what every fault has in it: calls inside of Rust and of other people's crates.
pub fn shorter(report: &str) -> String {
    let mut out: Vec<String> = Vec::new();
    let (mut is_ours, mut calls) = (true, 0);
    for line in report.lines() {
        if let Some(name) = call(line) {
            is_ours = is_our(name) && calls < CALLS;
            if is_ours {
                calls += 1;
                out.push(name.to_owned());
            }
        } else if let Some(place) = line.strip_prefix("  ").and_then(|l| l.trim_start().strip_prefix("at ")) {
            if let (true, Some(last)) = (is_ours && calls > 0, out.last_mut()) {
                last.push_str(&format!(" at {place}"));
            }
        } else if !line.trim().is_empty() && !line.contains("`RUST_BACKTRACE=") {
            out.push(line.trim_end().to_owned());
        }
    }
    out.dedup();
    out.join("\n")
}

/// `  12: ecad_drc::check::h0123456789abcdef` is a call of `ecad_drc::check`.
fn call(line: &str) -> Option<&str> {
    let (number, name) = line.strip_prefix(' ')?.trim_start().split_once(": ")?;
    if number.is_empty() || !number.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    // Some systems write the address before the name.
    let name = name.trim();
    let name = match name.split_once(" - ") {
        Some((address, name)) if address.starts_with("0x") => name,
        _ => name,
    };
    Some(match name.rsplit_once("::h") {
        Some((name, hash)) if hash.len() == 16 && hash.bytes().all(|b| b.is_ascii_hexdigit()) => name,
        _ => name,
    })
}

fn is_our(name: &str) -> bool {
    let name = name.trim_start_matches(|c: char| "<&(*[".contains(c)).trim_start_matches("dyn ");
    OURS.iter().any(|o| name.starts_with(o))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_our_own_calls_stay() {
        let report = "in the window\n\npanicked at crates/app/src/a.rs:3:1:\nthe list is empty\n\n   \
            0: std::backtrace::Backtrace::create\n   \
            1: app::fault::watch::{{closure}}::h0123456789abcdef\n             \
            at /home/x/crates/app/src/fault.rs:26:9\n   \
            2: core::panicking::panic\n             at /rustc/1/library/core/src/panicking.rs:1:2\n  \
            10: <ecad_drc::Live as core::ops::Drop>::drop\n  \
            11: 0x55d0 - winit::run\n  12: 0x55d1 - ecad_app::run\n";
        let short = "in the window\npanicked at crates/app/src/a.rs:3:1:\nthe list is empty\n\
            app::fault::watch::{{closure}} at /home/x/crates/app/src/fault.rs:26:9\n\
            <ecad_drc::Live as core::ops::Drop>::drop\necad_app::run";
        assert_eq!(shorter(report), short);
    }

    #[test]
    fn a_real_trace_is_understood() {
        let trace = std::backtrace::Backtrace::force_capture().to_string();
        assert!(shorter(&trace).contains("ecad_tell::trace::tests::a_real_trace_is_understood"));
        assert!(!shorter(&trace).contains("std::rt"));
    }

    #[test]
    fn deep_calls_end() {
        let deep: String = (0..500).map(|i| format!("{i:4}: app::a::f{i}\n")).collect();
        assert_eq!(shorter(&deep).lines().count(), CALLS);
    }

    #[test]
    fn other_texts_stay_as_they_are() {
        let text = "The usual way: ended by the system (signal 11)\nMESA: error: 12: no card";
        assert_eq!(shorter(text), text);
    }
}
