//! What only Windows needs.

#![allow(unsafe_code)]

use std::os::windows::process::CommandExt;
use std::process::Command;
use windows_sys::Win32::Globalization::GetUserDefaultLocaleName;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    ASFW_ANY, AllowSetForegroundWindow, SPI_GETCLIENTAREAANIMATION, SystemParametersInfoW,
};

/// The number of the icon in the program, see `build.rs`.
pub(crate) const ICON: u16 = 1;

/// Lets the window of another process come to the front, as this one was started by the user.
pub(crate) fn let_come_forward() {
    // SAFETY: takes a plain number.
    unsafe { AllowSetForegroundWindow(ASFW_ANY) };
}

/// Whether the system was told that things should not move.
pub(crate) fn wants_calm() -> bool {
    let mut moves: i32 = 1;
    // SAFETY: this question writes one BOOL, for which there is room.
    let known = unsafe {
        SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, (&raw mut moves).cast(), 0)
    };
    known != 0 && moves == 0
}

/// What the person has chosen for windows and menus, such as `de-DE`.
pub(crate) fn language() -> Option<String> {
    let mut name = [0u16; 85];
    // SAFETY: it writes at most as many letters as there is room for.
    let long = unsafe { GetUserDefaultLocaleName(name.as_mut_ptr(), name.len() as i32) };
    usize::try_from(long).ok().filter(|n| *n > 1).map(|n| String::from_utf16_lossy(&name[..n - 1]))
}

/// Such as "Microsoft Windows [Version 10.0.26100.1]".
pub(crate) fn version() -> String {
    const NO_WINDOW: u32 = 0x0800_0000;
    let said = Command::new("cmd").args(["/c", "ver"]).creation_flags(NO_WINDOW).output();
    let said = said.map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned());
    said.ok().filter(|s| !s.is_empty()).unwrap_or_else(|| "Windows".to_owned())
}
