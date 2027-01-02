//! Spread fingers on X11, through a connection of its own. The window library asks for no such thing, so the two do not disturb each other.
use std::sync::mpsc::{Receiver, channel};
use x11rb::connection::Connection;
use x11rb::protocol::Event;
use x11rb::protocol::xinput::{ConnectionExt, EventMask, XIEventMask};
use x11rb::rust_connection::RustConnection;

const MASTERS: u16 = 1;

pub fn listen(window: u32, ring: impl Fn() + Send + 'static) -> Option<Receiver<f64>> {
    let (c, _) = RustConnection::connect(None).ok()?;
    let v = c.xinput_xi_query_version(2, 4).ok()?.reply().ok()?;
    if (v.major_version, v.minor_version) < (2, 4) { return None; }
    let mask = XIEventMask::from((1u32 << 27) | (1 << 28) | (1 << 29));
    c.xinput_xi_select_events(window, &[EventMask { deviceid: MASTERS, mask: vec![mask] }]).ok()?.check().ok()?;
    let (to, from) = channel();
    std::thread::Builder::new().name("trackpad".into()).spawn(move || {
        // the size they have reached since they came down
        let mut was = 1.0;
        while let Ok(e) = c.wait_for_event() {
            let now = match e { Event::XinputGesturePinchBegin(_) => { was = 1.0; continue } Event::XinputGesturePinchUpdate(e) => f64::from(e.scale) / 65536.0, _ => continue };
            if now <= 0.0 { continue; }
            if to.send(now / was).is_err() { break; }
            was = now;
            ring();
        }
    }).ok()?;
    Some(from)
}
