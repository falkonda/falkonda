//! The page with the switch for usage numbers. It starts off, and the page shows word for word what would be sent. Counting and
//! sending are the work of `ecad-count`.
use crate::app::App;
use crate::kit::*;
use crate::theme::*;
use app_ui::el::{col, row, text};
use ecad_say::{Said, say};

#[derive(Clone, Debug, Default)]
pub struct Page {
    /// None as long as there is nothing that could be switched on.
    pub of: Option<ecad_count::Counts>,
    /// The message as it was when it was opened.
    shown: Option<String>,
}

impl App {
    fn switch_counts(&mut self, on: bool) {
        let Some(c) = &self.counts.of else { return };
        if let Err(e) = c.switch(on) { self.tell(say!("This cannot be kept: {e}"), None); }
        self.counts.shown = None;
        self.dirty = true;
    }
    fn show_counts(&mut self) {
        self.counts.shown = match &self.counts.shown { None => self.counts.of.as_ref().map(|c| c.message()), Some(_) => None };
        self.dirty = true;
    }
}

pub fn page(a: &App, t: T) -> El {
    let on = a.counts.of.as_ref().is_some_and(|c| c.is_on());
    let head = |s: Said| text(s, bold()).ink(t.ink).margin(14.0, 0.0, 8.0, 0.0);
    let point = |s: Said| para(s, body(), t.ink2).margin(0.0, 0.0, 4.0, 0.0);
    let shown = a.counts.shown.as_ref().map(|m| col().id("message").margin(8.0, 0.0, 0.0, 0.0).pad(11.0, 9.0).round(R2).fill(t.well).kids(m.lines().map(|l| {
        let deep = l.len() - l.trim_start().len();
        row().pads(0.0, 0.0, 0.0, 8.0 * deep as f32).kid(para(Said::name(l.trim_start().to_string()), small(), t.ink))
    })));
    col().kid(head(say!("Help to make Falkonda better")))
        .kid(switch(t, say!("Send usage numbers"), on, act(move |a| a.switch_counts(!on))))
        .kid(para(say!("Off unless you switch it on. You can switch it off at any time, and what was not sent yet is deleted then."), small(), t.ink3))
        .kid(head(say!("What is sent")))
        .kids([say!("• One short message for each day on which you used it."), say!("• The version, your system, your graphics card, and how long the start took."), say!("• Which tools you used and how often, and how many faults there were.")].map(point))
        .kid(head(say!("What is never sent")))
        .kid(point(say!("Your designs, names of files, parts or people, texts you typed, or a number that stands for you or your computer.")))
        .kid(row().margin(12.0, 0.0, 0.0, 0.0).kid(btn(t, None, if a.counts.shown.is_some() { say!("Hide it") } else { say!("Show what is sent") }, Look::Plain, act(App::show_counts)))).maybe(shown)
}
