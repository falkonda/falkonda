//! Between a window of winit and the screen reader. Nothing is made and nothing is sent until one asks.
//!
//! The window has to be made unseen (`with_visible(false)`), then comes the [`Voice`], and only then it is shown:
//! Windows asks for the things of a window when it appears. Each event of the window goes to [`Voice::event`] first.
//! What the computer sends comes as [`Heard`] through the event loop and goes to [`Voice::heard`].
use crate::tree::Trees;
use crate::{Ask, Thing};
use accesskit_winit::{Adapter, WindowEvent as Came};
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, EventLoopProxy};
use winit::window::Window;

pub use accesskit_winit::Event as Heard;

/// What was told last.
#[derive(PartialEq)]
struct Told {
    title: String,
    things: Vec<Thing>,
    focus: Option<u64>,
    scale: f32,
}

pub struct Voice {
    adapter: Adapter,
    trees: Trees,
    listens: bool,
    told: Option<Told>,
}

impl Voice {
    /// For a window that is not shown yet.
    pub fn new<T: From<Heard> + Send + 'static>(l: &ActiveEventLoop, window: &Window, mail: EventLoopProxy<T>) -> Self {
        Self { adapter: Adapter::with_event_loop_proxy(l, window, mail), trees: Trees::default(), listens: false, told: None }
    }

    /// Something that wants to know the things of the window is running, such as a screen reader.
    pub fn listens(&self) -> bool {
        self.listens
    }

    pub fn event(&mut self, window: &Window, e: &WindowEvent) {
        self.adapter.process_event(window, e);
    }

    /// What somebody asks for, if it was that. After this the window should be told again.
    pub fn heard(&mut self, h: &Heard) -> Option<Ask> {
        match &h.window_event {
            Came::InitialTreeRequested => {
                (self.listens, self.told) = (true, None);
                None
            }
            Came::AccessibilityDeactivated => {
                self.listens = false;
                None
            }
            Came::ActionRequested(r) => self.trees.ask(r),
        }
    }

    /// Tells what the window shows now. `look` is only called if somebody listens, and nothing is sent if it is as before.
    pub fn tell(&mut self, title: &str, scale: f32, look: impl FnOnce() -> (Vec<Thing>, Option<u64>)) {
        if !self.listens {
            return;
        }
        let (things, focus) = look();
        let now = Told { title: title.into(), things, focus, scale };
        if self.told.as_ref() == Some(&now) {
            return;
        }
        let Self { adapter, trees, .. } = self;
        adapter.update_if_active(|| trees.make(&now.title, &now.things, now.focus, now.scale));
        self.told = Some(now);
    }
}
