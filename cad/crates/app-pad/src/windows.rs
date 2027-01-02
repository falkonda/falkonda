//! Trackpads on Windows: what is read off each message before the window library gets it.
#![allow(unsafe_code)]
use std::cell::Cell;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_CONTROL};
use windows_sys::Win32::UI::WindowsAndMessaging::{MSG, WM_MOUSEHWHEEL, WM_MOUSEWHEEL};

#[repr(C)]
#[derive(Default)]
struct Source { device: u32, origin: u32 }
#[link(name = "user32")]
unsafe extern "system" { fn GetCurrentInputMessageSource(s: *mut Source) -> i32; }
const TRACKPAD: u32 = 16;
const WITH_CTRL: usize = 8;
/// So many units of a wheel make things e times larger, as browsers have it.
const E: f64 = 120.0;

thread_local! { static BY: Cell<f64> = const { Cell::new(1.0) }; static NAMED: Cell<bool> = const { Cell::new(false) }; }

/// To be called with every message of the window. True if it was fingers being spread, which nobody else should see.
///
/// # Safety
/// `msg` has to be a `MSG`.
pub unsafe fn heed(msg: *const std::ffi::c_void) -> bool {
    let m = unsafe { &*msg.cast::<MSG>() };
    if m.message != WM_MOUSEWHEEL && m.message != WM_MOUSEHWHEEL { return false; }
    let mut s = Source::default();
    let named = unsafe { GetCurrentInputMessageSource(&mut s) } != 0 && s.device == TRACKPAD;
    NAMED.set(named);
    let held = unsafe { GetAsyncKeyState(i32::from(VK_CONTROL)) } < 0;
    let Some(by) = spreads(m.message, m.wParam, held) else { return false };
    BY.set(BY.get() * by);
    true
}
/// A wheel with Ctrl that nobody holds is two fingers being spread.
pub fn spreads(message: u32, w: usize, held: bool) -> Option<f64> {
    (message == WM_MOUSEWHEEL && w & WITH_CTRL != 0 && !held).then(|| (f64::from((w >> 16) as u16 as i16) / E).exp())
}
pub fn spread() -> f64 { BY.replace(1.0) }
pub fn names_trackpad() -> bool { NAMED.get() }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn spread_fingers_are_a_wheel_with_ctrl() {
        let w = |by: i16, keys: usize| (usize::from(by as u16) << 16) | keys;
        assert!(spreads(WM_MOUSEWHEEL, w(12, WITH_CTRL), false).is_some_and(|k| (k - 1.105).abs() < 1e-3));
        assert!(spreads(WM_MOUSEWHEEL, w(-12, WITH_CTRL), false).is_some_and(|k| (k - 0.905).abs() < 1e-3));
        // somebody really holds the key, or nobody does and it is only a wheel
        assert_eq!((spreads(WM_MOUSEWHEEL, w(120, WITH_CTRL), true), spreads(WM_MOUSEWHEEL, w(120, 0), false), spreads(WM_MOUSEHWHEEL, w(120, WITH_CTRL), false)), (None, None, None));
        let m = MSG { message: WM_MOUSEWHEEL, wParam: w(60, WITH_CTRL), ..Default::default() };
        assert!(unsafe { heed((&raw const m).cast()) });
        assert!((spread() - 0.5f64.exp()).abs() < 1e-9 && spread() == 1.0);
    }
}
