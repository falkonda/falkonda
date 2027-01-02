//! 3D mice: a cap that is pushed, lifted, tilted and twisted, and the view follows. The usual ones are the SpaceMouse
//! and its older relatives by 3Dconnexion. They are read directly, so no driver has to be installed; where the free
//! driver `spacenavd` runs on Linux it holds the device, and then this listens to it instead.
//!
//! `devices`, `hid`, `linux` and `spnav` are from the crate `anvil-3dmouse` of AnvilCAD by Jay Proctor, under the MIT licence
//! (`LICENCE-anvil-3dmouse.txt`), with changes. Nobody has tried any of this with a real device yet: what is known comes
//! from reports that others recorded, see `tests/recorded.rs`.
pub mod devices;
pub mod hid;
#[cfg(target_os = "linux")]
pub mod linux;
pub mod spnav;
#[cfg(any(windows, target_os = "macos"))]
mod desktop;
#[cfg(target_os = "linux")]
pub mod allow;

pub use devices::Layout;
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

/// The six ways of the cap, each from -1 to 1: moved right, lifted, pulled nearer, and turned right-handed about these three
/// (tilted nearer, twisted to the left as seen from above, leaned over to the left).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Axes(pub [f64; 6]);
impl Axes { pub fn rests(&self) -> bool { self.0 == [0.0; 6] } }

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// How far the cap is moved now. It stays there until the next one comes.
    Motion(Axes),
    /// Buttons count from 1.
    Button { number: u16, pressed: bool },
    /// One is read from now on: what it is called, and what stands on its buttons.
    Here(String, Layout),
    /// Unplugged, switched off, or the driver was stopped. Nothing is moved or held any more.
    Gone,
    /// One is there, but it cannot be read.
    Shut(String, Why),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why { /** Linux keeps it for the administrator. `allow` changes that. */ NotAllowed, /** Somebody else holds it. */ Taken }

/// So long after nobody was found it looks again.
const AGAIN: Duration = Duration::from_secs(2);
type Send<'a> = &'a mut dyn FnMut(Event) -> bool;

/// Looks for a 3D mouse from now on, on a thread of its own, and reads the first one it finds. `ring` is called after each event, from that
/// thread. It ends when nobody has the receiver any more.
pub fn listen(ring: impl Fn() + std::marker::Send + 'static) -> Receiver<Event> {
    let (to, from) = channel();
    let mut send = move |e| { let ok = to.send(e).is_ok(); if ok { ring(); } ok };
    // without a thread there is no 3D mouse, and everything else works
    std::thread::Builder::new().name("3D mouse".into()).spawn(move || {
        let mut shut = None;
        while watch(&mut send, &mut shut) { std::thread::sleep(AGAIN); }
    }).ok();
    from
}

/// Says why one cannot be read, but only once.
fn tell_shut(send: Send<'_>, last: &mut Option<String>, name: &str, why: Why) -> bool {
    if last.as_deref() == Some(name) { return true; }
    *last = Some(name.into());
    send(Event::Shut(name.into(), why))
}

/// One look: reads a 3D mouse until it goes. False once nobody listens.
#[cfg(target_os = "linux")]
fn watch(send: Send<'_>, shut: &mut Option<String>) -> bool {
    if let Some(s) = spnav::connect() {
        *shut = None;
        return send(Event::Here("3D mouse".into(), Layout::Spacenavd)) && spnav::run(s, send) && send(Event::Motion(Axes::default())) && send(Event::Gone);
    }
    let all = linux::find();
    for f in &all {
        match std::fs::File::open(&f.node) {
            Ok(file) => { *shut = None; return send(Event::Here(f.model.name.into(), f.model.layout)) && read(file, f.model.format, send) && send(Event::Gone); }
            Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => if !tell_shut(send, shut, f.model.name, Why::NotAllowed) { return false; },
            Err(_) => {}
        }
    }
    // it was pulled out while it could not be read
    if all.is_empty() && shut.take().is_some() { return send(Event::Gone); }
    true
}
#[cfg(any(windows, target_os = "macos"))]
use desktop::watch;
#[cfg(not(any(target_os = "linux", windows, target_os = "macos")))]
fn watch(_: Send<'_>, _: &mut Option<String>) -> bool { false }

/// Reads one report after the other, as Linux gives them, until there are no more. False once nobody listens.
pub fn read(mut from: impl std::io::Read, format: devices::Format, send: &mut dyn FnMut(Event) -> bool) -> bool {
    let (mut d, mut buf, mut out) = (hid::Decoder::new(format), [0u8; 64], vec![]);
    loop {
        match from.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => { d.feed(&buf[..n], &mut out); if !out.drain(..).all(&mut *send) { return false; } }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) => break,
        }
    }
    d.release_all(&mut out);
    out.drain(..).all(send)
}
