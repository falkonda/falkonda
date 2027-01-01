//! A keyboard's switches go where its layout says, each with its diode.
//!
//! Layouts are read as keyboard-layout-editor.com gives them, as raw data or as a download, and as the files of VIA and QMK.

mod loose;
mod layout;
mod place;

pub use layout::{Key, Layout, Unread, read};
pub use place::{How, Plan, plan, usual_pitch};
