//! What the desktop asks of every program, also when that changes, and what is said to it.

use app_ui::tongue::shown;
use ecad_say::Said;
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Asks {
    pub dark: bool,
    /// Things jump instead of gliding.
    pub calm: bool,
    /// Darker words and lines that stand out.
    pub clear: bool,
    /// Letters are this much larger than usual.
    pub text: f64,
}
impl Default for Asks { fn default() -> Self { Self { dark: false, calm: false, clear: false, text: 1.0 } } }

/// Everything that can be asked for. Less motion and stronger contrast have two places each, a common one and one of GNOME alone.
#[cfg(any(target_os = "linux", test))]
const KEYS: [(&str, &str); 6] = [
    ("org.freedesktop.appearance", "color-scheme"), ("org.freedesktop.appearance", "reduced-motion"), ("org.freedesktop.appearance", "contrast"),
    ("org.gnome.desktop.interface", "enable-animations"), ("org.gnome.desktop.a11y.interface", "high-contrast"), ("org.gnome.desktop.interface", "text-scaling-factor"),
];
/// What the answers mean. Nothing is asked for where there is no answer.
#[cfg(any(target_os = "linux", test))]
fn meaning(a: &[Option<f64>; 6]) -> Asks {
    Asks { dark: a[0] == Some(1.0), calm: a[1] == Some(1.0) || a[3] == Some(0.0), clear: a[2] == Some(1.0) || a[4] == Some(1.0), text: a[5].filter(|x| (0.5..=4.0).contains(x)).unwrap_or(1.0) }
}

/// Calls `on` once at the start and after every change, from a thread of its own.
#[cfg(target_os = "linux")]
pub fn listen(on: impl Fn(Asks) + Send + 'static) {
    use zbus::blocking::{Connection, Proxy};
    use zbus::zvariant::{OwnedValue, Value};
    // older desktops wrap the value once more
    fn number(v: &Value<'_>) -> Option<f64> { match v { Value::U32(n) => Some(f64::from(*n)), Value::Bool(b) => Some(f64::from(u8::from(*b))), Value::F64(x) => Some(*x), Value::Value(v) => number(v), _ => None } }
    let run = move || -> zbus::Result<()> {
        let c = Connection::session()?;
        let p = Proxy::new(&c, "org.freedesktop.portal.Desktop", "/org/freedesktop/portal/desktop", "org.freedesktop.portal.Settings")?;
        let news = p.receive_signal("SettingChanged")?;
        // a desktop that does not know one of them still answers the others
        let mut a = KEYS.map(|k| p.call::<_, _, OwnedValue>("Read", &k).ok().and_then(|v| number(&v)));
        if a.iter().all(Option::is_none) { return Ok(()); }
        let mut last = meaning(&a);
        on(last);
        for m in news {
            let b = m.body();
            let Ok((space, name, v)) = b.deserialize::<(String, String, Value<'_>)>() else { continue };
            let Some(i) = KEYS.iter().position(|k| *k == (space.as_str(), name.as_str())) else { continue };
            a[i] = number(&v);
            let now = meaning(&a);
            if now != last { last = now; on(now); }
        }
        Ok(())
    };
    let _ = std::thread::Builder::new().name("desktop".into()).spawn(run);
}
#[cfg(target_os = "macos")]
pub fn listen(on: impl Fn(Asks) + Send + 'static) { on(crate::mac::asks()); }
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
pub fn listen(_: impl Fn(Asks) + Send + 'static) {}

/// A message of the desktop, for when there is no window that could say it.
#[cfg(target_os = "linux")]
pub fn message(title: Said, text: Said) {
    use std::collections::HashMap;
    use zbus::zvariant::Value;
    let _ = zbus::blocking::Connection::session().and_then(|c| c.call_method(Some("org.freedesktop.Notifications"), "/org/freedesktop/Notifications", Some("org.freedesktop.Notifications"), "Notify", &(crate::who().name, 0u32, crate::who().id, shown(&title), shown(&text), Vec::<&str>::new(), HashMap::<&str, Value<'_>>::new(), -1i32)).map(|_| ()));
}
#[cfg(any(windows, target_os = "macos"))]
pub fn message(title: Said, text: Said) { rfd::MessageDialog::new().set_level(rfd::MessageLevel::Error).set_title(shown(&title)).set_description(shown(&text)).show(); }
#[cfg(not(any(target_os = "linux", windows, target_os = "macos")))]
pub fn message(_: Said, _: Said) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_desktop_that_says_nothing_asks_for_nothing() {
        assert_eq!(meaning(&[None; 6]), Asks::default());
        // what GNOME answers when nothing was changed: 0 is "as you like", and animations are on
        assert_eq!(meaning(&[Some(0.0), Some(0.0), Some(0.0), Some(1.0), Some(0.0), Some(1.0)]), Asks::default());
        assert_eq!(KEYS.len(), 6);
    }

    #[test]
    fn both_ways_to_ask_count() {
        let with = |i: usize, x: f64| { let mut a = [Some(0.0), Some(0.0), Some(0.0), Some(1.0), Some(0.0), Some(1.0)]; a[i] = Some(x); meaning(&a) };
        assert!(with(0, 1.0).dark && !with(0, 2.0).dark);
        assert!(with(1, 1.0).calm && with(3, 0.0).calm && !with(3, 0.0).clear);
        assert!(with(2, 1.0).clear && with(4, 1.0).clear && !with(4, 1.0).calm);
        assert_eq!((with(5, 1.25).text, with(5, 0.0).text, with(5, 900.0).text), (1.25, 1.0, 1.0));
    }
}
