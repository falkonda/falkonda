//! Laptops often have a second, faster graphics card that sleeps. Merely asking the computer which cards there are wakes it, and
//! the start then takes two seconds more. So while it sleeps, its driver is hidden from this program, on Linux.
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

/// Tells the loader of Vulkan which drivers to leave alone. Programs started from here must not get it.
pub const HIDE: &str = "VK_LOADER_DRIVERS_DISABLE";
static SLEEPS: AtomicBool = AtomicBool::new(false);

/// Whether a card was left asleep, and still is as far as this program goes.
pub fn sleeps() -> bool { SLEEPS.load(Relaxed) }
/// It draws now.
pub fn woke() { SLEEPS.store(false, Relaxed); }

/// Whoever looks for graphics cards after this finds all of them again. Looking wakes the card.
#[allow(unsafe_code)]
pub fn show_all() {
    if !sleeps() { return; }
    // Other threads run by now. Those written in Rust read the surroundings under the same lock. A library that reads them in
    // this very moment could at worst miss one of them: taking one away moves the others up and frees nothing.
    unsafe { std::env::remove_var(HIDE) };
}

/// Has to come before anything asks for a graphics card, and before there is a second thread.
#[allow(unsafe_code)]
pub fn let_sleep() {
    if !cfg!(target_os = "linux") || std::env::var_os(HIDE).is_some() || !asleep(&cards(std::path::Path::new("/sys/bus/pci/devices"))) { return; }
    // nobody else reads the surroundings yet: this is the only thread
    unsafe { std::env::set_var(HIDE, "*nvidia*,*nouveau*") };
    SLEEPS.store(true, Relaxed);
}

/// Who made each graphics card, and whether it sleeps. Reading this wakes nobody.
fn cards(at: &std::path::Path) -> Vec<(String, bool)> {
    let Ok(l) = std::fs::read_dir(at) else { return vec![] };
    l.flatten().filter_map(|d| {
        let read = |f: &str| std::fs::read_to_string(d.path().join(f)).ok().map(|s| s.trim().to_string());
        read("class")?.starts_with("0x03").then_some(())?;
        Some((read("vendor")?, read("power/runtime_status").as_deref() == Some("suspended")))
    }).collect()
}
/// Only cards of NVIDIA, which have a driver of their own, and only if another one is awake.
fn asleep(l: &[(String, bool)]) -> bool {
    let own = |c: &&(String, bool)| c.0 == "0x10de";
    l.iter().any(|c| own(&c)) && l.iter().filter(own).all(|c| c.1) && l.iter().any(|c| !own(&c) && !c.1)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_a_sleeping_second_card_is_left_alone() {
        let c = |v: &str, s| (v.to_string(), s);
        assert!(asleep(&[c("0x8086", false), c("0x10de", true)]) && asleep(&[c("0x1002", false), c("0x10de", true)]));
        for l in [vec![], vec![c("0x10de", true)], vec![c("0x8086", false), c("0x10de", false)], vec![c("0x8086", false)], vec![c("0x8086", true), c("0x10de", true)], vec![c("0x8086", false), c("0x10de", false), c("0x10de", true)]] { assert!(!asleep(&l), "{l:?}"); }
    }
    #[test]
    fn cards_are_read_from_the_system() {
        let d = std::env::temp_dir().join(format!("cad-cards-{}", std::process::id()));
        for (n, class, vendor, state) in [("a", "0x030000", "0x8086", "active"), ("b", "0x030200", "0x10de", "suspended"), ("c", "0x020000", "0x10ec", "suspended")] {
            let p = d.join(n);
            std::fs::create_dir_all(p.join("power")).unwrap();
            for (f, t) in [("class", class), ("vendor", vendor), ("power/runtime_status", state)] { std::fs::write(p.join(f), format!("{t}\n")).unwrap(); }
        }
        let l = cards(&d);
        std::fs::remove_dir_all(&d).unwrap();
        assert!(l.len() == 2 && asleep(&l), "{l:?}");
    }
}
