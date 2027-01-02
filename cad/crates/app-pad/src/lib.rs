//! Trackpads. The library that opens the window says how far something was scrolled, but on Linux and Windows neither whether two fingers or a
//! wheel did it, nor that two fingers were spread. This finds out both, each system in its own way:
//!
//! - Wayland says it in words, to whoever asks for a pointer of their own.
//! - X11 tells of spread fingers since X.Org 21.1; a wheel is known by its steps, which fingers do not have.
//! - Windows sends spread fingers as a wheel with Ctrl held down, while nobody holds that key; the device is named beside each message.
//! - A Mac needs none of it.
#[cfg(target_os = "linux")]
mod wayland;
#[cfg(target_os = "linux")]
mod x11;
#[cfg(windows)]
pub mod windows;

/// Scrolled steps that follow each other so closely come from the same hand, in milliseconds.
const SAME: f64 = 400.0;

/// Tells a wheel from two fingers by how far things go.
#[derive(Default)]
pub struct Guess { when: Option<f64>, fingers: bool }
impl Guess {
    /// `x` and `y` in notches of a wheel, at a time in milliseconds. `fine` is the smallest part of a notch that wheels know.
    pub fn is_fingers(&mut self, x: f64, y: f64, now: f64, fine: f64) -> bool {
        let steps = |v: f64| { let n = v * fine; (n - n.round()).abs() < 0.02 };
        let sure = x != 0.0 && y != 0.0 || !steps(x) || !steps(y);
        let same = self.when.is_some_and(|t| now - t < SAME);
        // fingers go a whole notch now and then, and a wheel never goes a strange part of one
        self.fingers = sure || same && self.fingers;
        self.when = Some(now);
        self.fingers
    }
}

/// What is known about the trackpad of one window.
#[derive(Default)]
pub struct Pad {
    guess: Guess,
    #[cfg(target_os = "linux")] way: Option<wayland::Way>,
    #[cfg(target_os = "linux")] x: Option<std::sync::mpsc::Receiver<f64>>,
}
impl Pad {
    /// For a window on Wayland.
    ///
    /// # Safety
    /// `display` has to be the `wl_display` of the window, and to outlive this.
    #[cfg(target_os = "linux")]
    #[allow(unsafe_code)]
    pub unsafe fn wayland(display: *mut std::ffi::c_void) -> Self { Self { way: unsafe { wayland::Way::new(display) }, ..Self::default() } }
    /// For a window on X11. `ring` is called from another thread whenever there is something to look at.
    #[cfg(target_os = "linux")]
    pub fn x11(window: u32, ring: impl Fn() + Send + 'static) -> Self { Self { x: x11::listen(window, ring), ..Self::default() } }

    /// How much fingers were spread since the last look, as a factor. 1 if they were not.
    pub fn spread(&mut self) -> f64 {
        #[cfg(target_os = "linux")]
        {
            let mut by = 1.0;
            if let Some(w) = &mut self.way { by *= w.spread(); }
            if let Some(x) = &self.x { by *= x.try_iter().product::<f64>(); }
            by
        }
        #[cfg(windows)]
        { windows::spread() }
        #[cfg(not(any(target_os = "linux", windows)))]
        { 1.0 }
    }
    /// Whether two fingers scrolled and not a wheel. `notches` says how they are counted: in notches, or already in pixels.
    pub fn is_fingers(&mut self, x: f64, y: f64, notches: bool, now: f64) -> bool {
        #[cfg(target_os = "linux")]
        if let Some(w) = &mut self.way && let Some(f) = w.fingers() { return f; }
        #[cfg(windows)]
        if windows::names_trackpad() { return true; }
        // only trackpads count in pixels, as far as is known here
        !notches || self.guess.is_fingers(x, y, now, if cfg!(windows) { 8.0 } else { 120.0 })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn wheels_and_fingers() {
        let mut g = Guess::default();
        // a wheel with clicks, and a fine one
        for (i, v) in [1.0, -1.0, 2.0, -3.0, 0.125, 0.25, 0.1, -0.066_666_67, 1.0].iter().enumerate() { assert!(!g.is_fingers(0.0, *v, i as f64 * 20.0, 120.0), "{v}"); }
        // one that is tilted to the side
        assert!(!g.is_fingers(1.0, 0.0, 300.0, 120.0));
        // fingers, also when they happen to go a whole notch
        assert!(g.is_fingers(0.0, 0.337_1, 1000.0, 120.0) && g.is_fingers(0.0, 1.0, 1016.0, 120.0) && g.is_fingers(0.0, 1.0, 1032.0, 120.0) && g.is_fingers(0.25, 0.5, 1050.0, 120.0));
        // a hand that changes to the wheel
        assert!(!g.is_fingers(0.0, 1.0, 1600.0, 120.0));
        // Windows counts 120 for a notch: fingers go by any number, fine wheels by eighths
        assert!(!g.is_fingers(0.0, 15.0 / 120.0, 3000.0, 8.0) && g.is_fingers(0.0, 7.0 / 120.0, 3600.0, 8.0));
    }
}
