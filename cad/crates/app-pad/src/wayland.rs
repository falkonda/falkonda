//! Spread fingers and the kind of a scroll on Wayland. It asks for a pointer of its own on the connection of the window, and reads
//! what came for it whenever the window asks; the window library has fetched it by then.
use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::{wl_pointer, wl_registry, wl_seat};
use wayland_client::{Connection, Dispatch, EventQueue, Proxy, QueueHandle, WEnum, delegate_noop};
use wayland_protocols::wp::pointer_gestures::zv1::client::{zwp_pointer_gesture_pinch_v1 as pinch, zwp_pointer_gestures_v1 as gestures};

pub struct Way { queue: EventQueue<State>, state: State }
#[derive(Default)]
struct State { all: Option<gestures::ZwpPointerGesturesV1>, hand: Option<wl_pointer::WlPointer>, pinch: Option<pinch::ZwpPointerGesturePinchV1>, was: f64, by: f64, fingers: Option<bool> }

impl Way {
    /// # Safety
    /// `display` has to be a living `wl_display`, and to outlive this.
    #[allow(unsafe_code)]
    pub unsafe fn new(display: *mut std::ffi::c_void) -> Option<Self> {
        let c = Connection::from_backend(unsafe { wayland_backend::client::Backend::from_foreign_display(display.cast()) });
        Self::of(&c)
    }
    pub fn of(c: &Connection) -> Option<Self> {
        let (g, mut queue) = registry_queue_init::<State>(c).ok()?;
        let q = queue.handle();
        let mut state = State { by: 1.0, was: 1.0, all: g.bind(&q, 1..=3, ()).ok(), ..State::default() };
        // the kind of a scroll is told from the fifth version on
        let _seat: wl_seat::WlSeat = g.bind(&q, 5..=7, ()).ok()?;
        queue.roundtrip(&mut state).ok()?;
        Some(Self { queue, state })
    }
    fn look(&mut self) { let _ = self.queue.dispatch_pending(&mut self.state); let _ = self.queue.flush(); }
    pub fn spread(&mut self) -> f64 { self.look(); std::mem::replace(&mut self.state.by, 1.0) }
    /// Whether fingers scrolled last. `None` if nobody said so.
    pub fn fingers(&mut self) -> Option<bool> { self.look(); self.state.fingers }
}

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for State { fn event(_: &mut Self, _: &wl_registry::WlRegistry, _: wl_registry::Event, _: &GlobalListContents, _: &Connection, _: &QueueHandle<Self>) {} }
delegate_noop!(State: ignore gestures::ZwpPointerGesturesV1);
impl Dispatch<wl_seat::WlSeat, ()> for State {
    fn event(s: &mut Self, seat: &wl_seat::WlSeat, e: wl_seat::Event, _: &(), _: &Connection, q: &QueueHandle<Self>) {
        let wl_seat::Event::Capabilities { capabilities: WEnum::Value(c) } = e else { return };
        let has = c.contains(wl_seat::Capability::Pointer);
        // a mouse or trackpad came or went
        if has && s.hand.is_none() {
            let p = seat.get_pointer(q, ());
            s.pinch = s.all.as_ref().map(|a| a.get_pinch_gesture(&p, q, ()));
            s.hand = Some(p);
        } else if !has {
            if let Some(p) = s.pinch.take() { p.destroy(); }
            if let Some(p) = s.hand.take() && p.version() >= 3 { p.release(); }
        }
    }
}
impl Dispatch<wl_pointer::WlPointer, ()> for State {
    fn event(s: &mut Self, _: &wl_pointer::WlPointer, e: wl_pointer::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        if let wl_pointer::Event::AxisSource { axis_source: WEnum::Value(k) } = e { s.fingers = Some(k == wl_pointer::AxisSource::Finger); }
    }
}
impl Dispatch<pinch::ZwpPointerGesturePinchV1, ()> for State {
    fn event(s: &mut Self, _: &pinch::ZwpPointerGesturePinchV1, e: pinch::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        match e { pinch::Event::Begin { .. } => s.was = 1.0, pinch::Event::Update { scale, .. } if scale > 0.0 => { s.by *= scale / s.was; s.was = scale; } pinch::Event::End { .. } => s.was = 1.0, _ => {} }
    }
}

/// A desktop of a few lines on the other end, which says what a real one would.
#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::net::UnixStream;
    use std::sync::Arc;
    use std::sync::mpsc::{Receiver, Sender, channel};
    use wayland_protocols::wp::pointer_gestures::zv1::server::{zwp_pointer_gesture_hold_v1 as s_hold, zwp_pointer_gesture_pinch_v1 as s_pinch, zwp_pointer_gesture_swipe_v1 as s_swipe, zwp_pointer_gestures_v1 as s_gestures};
    use wayland_server::protocol::{wl_keyboard, wl_pointer as s_pointer, wl_seat as s_seat, wl_surface, wl_touch};
    use wayland_server::{Client, DataInit, Display, DisplayHandle, GlobalDispatch, New, Resource};
    macro_rules! noop { ($d:ty: ignore $t:ty) => { impl wayland_server::Dispatch<$t, ()> for $d { fn request(_: &mut Self, _: &Client, _: &$t, _: <$t as Resource>::Request, _: &(), _: &DisplayHandle, _: &mut DataInit<'_, Self>) {} } } }

    #[derive(Default)]
    struct Desktop { pointer: Option<s_pointer::WlPointer>, pinch: Option<s_pinch::ZwpPointerGesturePinchV1>, seat: Option<s_seat::WlSeat> }
    impl GlobalDispatch<s_seat::WlSeat, ()> for Desktop { fn bind(s: &mut Self, _: &DisplayHandle, _: &Client, r: New<s_seat::WlSeat>, _: &(), d: &mut DataInit<'_, Self>) { let q = d.init(r, ()); q.capabilities(s_seat::Capability::Pointer); s.seat = Some(q); } }
    impl GlobalDispatch<s_gestures::ZwpPointerGesturesV1, ()> for Desktop { fn bind(_: &mut Self, _: &DisplayHandle, _: &Client, r: New<s_gestures::ZwpPointerGesturesV1>, _: &(), d: &mut DataInit<'_, Self>) { d.init(r, ()); } }
    impl wayland_server::Dispatch<s_seat::WlSeat, ()> for Desktop {
        fn request(s: &mut Self, _: &Client, _: &s_seat::WlSeat, r: s_seat::Request, _: &(), _: &DisplayHandle, d: &mut DataInit<'_, Self>) { if let s_seat::Request::GetPointer { id } = r { s.pointer = Some(d.init(id, ())); } }
    }
    impl wayland_server::Dispatch<s_gestures::ZwpPointerGesturesV1, ()> for Desktop {
        fn request(s: &mut Self, _: &Client, _: &s_gestures::ZwpPointerGesturesV1, r: s_gestures::Request, _: &(), _: &DisplayHandle, d: &mut DataInit<'_, Self>) { if let s_gestures::Request::GetPinchGesture { id, .. } = r { s.pinch = Some(d.init(id, ())); } }
    }
    noop!(Desktop: ignore s_pointer::WlPointer);
    noop!(Desktop: ignore s_pinch::ZwpPointerGesturePinchV1);
    noop!(Desktop: ignore s_swipe::ZwpPointerGestureSwipeV1);
    noop!(Desktop: ignore s_hold::ZwpPointerGestureHoldV1);
    noop!(Desktop: ignore wl_keyboard::WlKeyboard);
    noop!(Desktop: ignore wl_touch::WlTouch);
    noop!(Desktop: ignore wl_surface::WlSurface);

    type Does = Box<dyn FnOnce(&mut Desktop) + Send>;
    fn desktop(gestures: bool) -> (UnixStream, Sender<Does>, Receiver<()>) {
        let (ours, theirs) = UnixStream::pair().unwrap();
        let ((to, orders), (did, done)) = (channel::<Does>(), channel());
        std::thread::spawn(move || {
            let mut d = Display::<Desktop>::new().unwrap();
            let mut h = d.handle();
            h.create_global::<Desktop, s_seat::WlSeat, ()>(7, ());
            if gestures { h.create_global::<Desktop, s_gestures::ZwpPointerGesturesV1, ()>(3, ()); }
            h.insert_client(theirs, Arc::new(())).unwrap();
            let mut s = Desktop::default();
            loop {
                if d.dispatch_clients(&mut s).is_err() { break; }
                match orders.try_recv() { Ok(f) => { f(&mut s); d.flush_clients().unwrap(); did.send(()).ok(); } Err(std::sync::mpsc::TryRecvError::Disconnected) => break, _ => {} }
                if d.flush_clients().is_err() { break; }
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
        });
        (ours, to, done)
    }

    #[test]
    fn it_hears_of_spread_fingers_and_of_wheels() {
        // the library of the system is not on every computer that builds this
        if !wayland_sys_is_here() { return; }
        let (s, to, done) = desktop(true);
        let c = Connection::from_socket(s).unwrap();
        let mut w = Way::of(&c).unwrap();
        // the window library is the one that reads the connection; here nobody else does
        let mut other = c.new_event_queue::<State>();
        let mut ask = |f: Does, w: &mut Way| { to.send(f).unwrap(); done.recv().unwrap(); other.roundtrip(&mut State::default()).unwrap(); w.look(); };
        ask(Box::new(|_| ()), &mut w);
        assert_eq!((w.fingers(), w.spread()), (None, 1.0));
        ask(Box::new(|d| { let p = d.pointer.as_ref().unwrap(); p.axis_source(s_pointer::AxisSource::Finger); p.axis(1, s_pointer::Axis::VerticalScroll, 3.5); p.frame(); }), &mut w);
        assert_eq!(w.fingers(), Some(true));
        ask(Box::new(|d| { let p = d.pointer.as_ref().unwrap(); p.axis_source(s_pointer::AxisSource::Wheel); p.axis(2, s_pointer::Axis::VerticalScroll, 3.75); p.frame(); }), &mut w);
        assert_eq!(w.fingers(), Some(false));
        // spread to one and a half, then twice the size they began with; and once more from the beginning
        ask(Box::new(|d| { let p = d.pinch.as_ref().unwrap(); assert!(p.is_alive()); for v in [1.2, 1.5, 2.0] { p.update(3, 0.0, 0.0, v, 0.0); } p.end(4, 5, 0); }), &mut w);
        assert!((w.spread() - 2.0).abs() < 1e-3 && w.spread() == 1.0);
        ask(Box::new(|d| { let p = d.pinch.as_ref().unwrap(); p.update(3, 0.0, 0.0, 0.5, 0.0); p.end(4, 5, 1); }), &mut w);
        assert!((w.spread() - 0.5).abs() < 1e-3);
        // the trackpad is switched off and on again
        ask(Box::new(|d| d.seat.as_ref().unwrap().capabilities(s_seat::Capability::empty())), &mut w);
        ask(Box::new(|d| d.seat.as_ref().unwrap().capabilities(s_seat::Capability::Pointer)), &mut w);
        ask(Box::new(|d| { let p = d.pointer.as_ref().unwrap(); p.axis_source(s_pointer::AxisSource::Finger); p.frame(); }), &mut w);
        assert_eq!(w.fingers(), Some(true));
        // and the desktop goes away
        drop(to);
        std::thread::sleep(std::time::Duration::from_millis(30));
        assert_eq!(w.spread(), 1.0);
    }
    #[test]
    fn a_desktop_without_gestures() {
        if !wayland_sys_is_here() { return; }
        let (s, _to, _done) = desktop(false);
        let mut w = Way::of(&Connection::from_socket(s).unwrap()).unwrap();
        assert_eq!((w.fingers(), w.spread()), (None, 1.0));
    }
    fn wayland_sys_is_here() -> bool { ["/usr/lib/x86_64-linux-gnu", "/usr/lib64", "/usr/lib", "/lib/x86_64-linux-gnu"].iter().any(|d| std::path::Path::new(d).join("libwayland-client.so.0").exists()) }
}
