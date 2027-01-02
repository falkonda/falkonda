//! The language that is spoken now. A view is made anew after each change, so its texts are looked up when it is made.
use ecad_say::{Language, Say};
use std::borrow::Cow;
use std::cell::RefCell;
use std::sync::Arc;

thread_local! { static NOW: RefCell<Arc<Language>> = RefCell::new(Arc::new(Language::english())); }

/// Every view of this thread speaks so from now on.
pub fn speak(l: Arc<Language>) { NOW.with(|n| *n.borrow_mut() = l); }
pub fn language() -> Arc<Language> { NOW.with(|n| n.borrow().clone()) }

/// A text as it is shown. A key in it is called as on this computer: Cmd on a Mac.
pub fn shown(s: &impl Say) -> String {
    let l = language();
    let t = s.shown(&l);
    match ecad_keys::here(&t) { Cow::Owned(s) => s, Cow::Borrowed(_) => t.into_owned() }
}
