//! A mistake in the program itself must not cost any work. It is caught where it happens and written down, so that it can
//! be repaired, and the program goes on.
use crate::who;
use crate::app::App;
use crate::kit::act;
use crate::send::percent;
use std::backtrace::Backtrace;
use std::cell::RefCell;
use std::panic::{AssertUnwindSafe, catch_unwind, set_hook, take_hook};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

thread_local! { static SAID: RefCell<Option<String>> = const { RefCell::new(None) }; }
static DIR: OnceLock<PathBuf> = OnceLock::new();
/// So many reports are kept.
const KEPT: usize = 20;
/// Left behind when the program had to end by itself.
const ENDED: &str = "ended";

/// From now on mistakes are written down, each in a file in this folder.
pub fn watch(dir: PathBuf) {
    if DIR.set(dir).is_err() { return; }
    let old = take_hook();
    set_hook(Box::new(move |p| {
        SAID.with(|s| *s.borrow_mut() = Some(format!("{p}\n\n{}", Backtrace::force_capture())));
        old(p);
    }));
}

/// Runs something. If it goes wrong, the report about it comes back, where one could be written.
pub fn guard<R>(what: &str, f: impl FnOnce() -> R) -> Result<R, Option<PathBuf>> {
    catch_unwind(AssertUnwindSafe(f)).map_err(|_| {
        let said = SAID.with(|s| s.borrow_mut().take()).unwrap_or_default();
        DIR.get().and_then(|d| write(d, what, &said))
    })
}

/// Seconds since 1970 as a date and a time, in Greenwich.
pub fn stamp(s: u64) -> String {
    let (d, s) = ((s / 86400) as i64 + 719468, s % 86400);
    let era = d / 146097;
    let e = d - era * 146097;
    let y = (e - e / 1460 + e / 36524 - e / 146096) / 365;
    let n = e - (365 * y + y / 4 - y / 100);
    let m = (5 * n + 2) / 153;
    let (day, month) = (n - (153 * m + 2) / 5 + 1, if m < 10 { m + 3 } else { m - 9 });
    format!("{}-{month:02}-{day:02} {:02}.{:02}.{:02}", y + era * 400 + (month <= 2) as i64, s / 3600, s / 60 % 60, s % 60)
}
fn write(dir: &Path, what: &str, said: &str) -> Option<PathBuf> {
    std::fs::create_dir_all(dir).ok()?;
    let mut old: Vec<PathBuf> = std::fs::read_dir(dir).ok()?.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "txt")).collect();
    old.sort();
    for p in old.iter().take((old.len() + 1).saturating_sub(KEPT)) { let _ = std::fs::remove_file(p); }
    let now = stamp(SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs()));
    let p = (1..).map(|i| dir.join(if i == 1 { format!("{now}.txt") } else { format!("{now} ({i}).txt") })).find(|p| !p.exists())?;
    std::fs::write(&p, format!("{} {} on {} {}\n{what}\n\n{said}\n", who().name, who().version, std::env::consts::OS, std::env::consts::ARCH)).ok()?;
    Some(p)
}

/// The program ends by itself. The next start says so.
pub fn ends() { if let Some(d) = DIR.get() { let _ = std::fs::write(d.join(ENDED), ""); } }
/// Whether that is what happened last time. Asked once, it is forgotten.
pub fn ended() -> bool { DIR.get().is_some_and(|d| std::fs::remove_file(d.join(ENDED)).is_ok()) }

/// Where everybody can tell us about a mistake, with what we would ask for first filled in already. Nothing is sent by that.
pub fn form() -> String {
    let system = match std::env::consts::OS { "windows" => "Windows", "macos" => "macOS", _ => "Linux" };
    format!("https://github.com/falkonda/falkonda/issues/new?template=1-problem.yml&version={}&system={system}", percent(&format!("{} {}", who().name, who().version)))
}

impl App {
    /// Something went wrong in the program. What was under way is put down, and what was made is saved.
    pub fn stumbled(&mut self, report: Option<PathBuf>) {
        (self.grab, self.live, self.typing, self.menu, self.ring) = (None, None, None, None, None);
        self.file.busy = false;
        if !self.works.is_empty() && !self.first { self.file.touch(self.clock); }
        self.tell("Something went wrong inside the program. Your work is still here.", report.map(|p| ("Show the report", act(move |a| a.show_file(&p)))));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_form_knows_the_version() {
        let f = form();
        assert!(f.starts_with("https://github.com/falkonda/falkonda/issues/new?template=1-problem.yml&version=Falkonda%20CAD%20") && f.contains(&percent(who().version)) && !f.contains(' '), "{f}");
    }

    #[test]
    fn dates_are_right() {
        for (s, t) in [(0, "1970-01-01 00.00.00"), (951_782_399, "2000-02-28 23.59.59"), (951_782_400, "2000-02-29 00.00.00"), (1_798_112_530, "2026-12-24 11.42.10"), (4_107_542_400, "2100-03-01 00.00.00")] { assert_eq!(stamp(s), t); }
    }

    #[test]
    fn a_report_is_written_and_old_ones_go() {
        let dir = std::env::temp_dir().join(format!("cad-fault-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let l: Vec<PathBuf> = (0..KEPT + 5).map(|i| write(&dir, "while testing", &format!("mistake {i}")).unwrap()).collect();
        assert!(std::fs::read_to_string(l.last().unwrap()).unwrap().contains(&format!("while testing\n\nmistake {}", KEPT + 4)));
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), KEPT);
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(guard("adding", || 2 + 2).is_ok_and(|n| n == 4));
        assert!(guard("falling", || panic!("made for this test")).is_err());
    }
}
