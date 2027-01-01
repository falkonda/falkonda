//! Whether the system shows its windows dark or light, for who wants the colours to go with it.

use crate::app::Wake;
use crate::theme::Shade;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};

/// So many seconds an answer counts. People change this rarely, and some systems do it at sunset.
pub(crate) const LASTS: f64 = 20.0;

/// What the system said last, for all threads.
#[derive(Clone, Default)]
pub struct Said(Arc<AtomicU8>);

impl Said {
    pub fn shade(&self) -> Option<Shade> {
        match self.0.load(Ordering::Relaxed) {
            1 => Some(Shade::Light),
            2 => Some(Shade::Dark),
            _ => None,
        }
    }

    pub fn set(&self, is_dark: bool) {
        self.0.store(1 + u8::from(is_dark), Ordering::Relaxed);
    }

    /// Asks in the background, and wakes the window if the answer is another one.
    pub(crate) fn ask(&self, wake: Wake) {
        let said = self.clone();
        std::thread::spawn(move || {
            let before = said.shade();
            if let Some(is_dark) = is_dark() {
                said.set(is_dark);
            }
            if said.shade() != before {
                wake();
            }
        });
    }
}

/// What a program answers. `None` if there is none, or it says no.
fn answer(program: &str, words: &[&str]) -> Option<String> {
    let mut command = Command::new(program);
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut command, 0x0800_0000);
    let out = command.args(words).stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

fn is_dark() -> Option<bool> {
    if cfg!(windows) {
        let key = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";
        return of_windows(&answer("reg", &["query", key, "/v", "AppsUseLightTheme"])?);
    }
    if cfg!(target_os = "macos") {
        // There is only something to read when it is dark.
        return Some(answer("defaults", &["read", "-g", "AppleInterfaceStyle"]).is_some_and(|a| a.contains("Dark")));
    }
    // GNOME, KDE and the others all answer here.
    let door = ["call", "--session", "--timeout", "2", "--dest", "org.freedesktop.portal.Desktop"];
    let at = ["--object-path", "/org/freedesktop/portal/desktop", "--method", "org.freedesktop.portal.Settings.Read"];
    let what = ["org.freedesktop.appearance", "color-scheme"];
    let portal = answer("gdbus", &[&door[..], &at, &what].concat()).and_then(|a| of_portal(&a));
    portal.or_else(|| of_gnome(&answer("gsettings", &["get", "org.gnome.desktop.interface", "color-scheme"])?))
}

/// Such as `(<<uint32 1>>,)`: 1 is dark, 2 is light, and 0 is no wish, which is light everywhere.
fn of_portal(said: &str) -> Option<bool> {
    let number = said.split("uint32 ").nth(1)?.trim_start().chars().next()?;
    matches!(number, '0'..='2').then_some(number == '1')
}

fn of_gnome(said: &str) -> Option<bool> {
    match said.trim().trim_matches('\'') {
        "prefer-dark" => Some(true),
        "prefer-light" | "default" => Some(false),
        _ => None,
    }
}

/// Such as `    AppsUseLightTheme    REG_DWORD    0x0`.
fn of_windows(said: &str) -> Option<bool> {
    let value = said.lines().find(|l| l.contains("AppsUseLightTheme"))?.split_whitespace().last()?;
    Some(value == "0x0")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_answers_of_each_system_are_understood() {
        assert_eq!(of_portal("(<<uint32 1>>,)\n"), Some(true));
        assert_eq!(of_portal("(<<uint32 2>>,)"), Some(false));
        assert_eq!(of_portal("Error: nobody there"), None);
        assert_eq!(of_gnome("'prefer-dark'\n"), Some(true));
        assert_eq!(of_gnome("'default'"), Some(false));
        let windows = "\r\nHKEY_CURRENT_USER\\Software\\Personalize\r\n    AppsUseLightTheme    REG_DWORD    0x0\r\n\r\n";
        assert_eq!(of_windows(windows), Some(true));
        assert_eq!(of_windows(&windows.replace("0x0", "0x1")), Some(false));
    }
}
