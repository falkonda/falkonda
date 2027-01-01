//! What a person tells us: a problem, an idea, a question. It becomes a form on GitHub that is filled in already. This page shows
//! word for word what goes along, and the program itself sends nothing.
use ecad_say::{Said, say};
use crate::app::{App, Sheet, Want};
use crate::kit::*;
use crate::theme::*;
use crate::view::V;
use crate::who;
use app_ui::el::{Field, Put, col, field, key, row, text};
use ecad_tell::{Kind, Letter};
use std::path::Path;
use std::rc::Rc;

#[derive(Clone, Debug, Default)]
pub struct Tells {
    kind: Kind, says: String,
    /// What was written down when something went wrong, without anything private, and whether it goes along.
    report: Option<String>, along: bool,
    /// A picture of the window goes into a file, for the person to put into the form.
    picture: bool,
}

/// The name of the system, as it stands on the computer.
pub fn system() -> String {
    match std::env::consts::OS {
        "windows" => "Windows".into(), "macos" => "macOS".into(),
        _ => std::fs::read_to_string("/etc/os-release").ok().and_then(|t| t.lines().find_map(|l| l.strip_prefix("PRETTY_NAME=")).map(|n| n.trim_matches('"').to_string())).unwrap_or_else(|| "Linux".into()),
    }
}

impl App {
    /// Opens the page, with this report if something went wrong.
    pub fn open_tells(&mut self, report: Option<&Path>) {
        let report = report.and_then(|p| std::fs::read_to_string(p).ok()).map(|r| {
            // the first line says the version, which has a place of its own
            ecad_tell::clean(&ecad_tell::shorter(r.split_once('\n').map_or("", |r| r.1)))
        }).filter(|r| !r.is_empty());
        // what was typed and not sent is still there
        let says = std::mem::take(&mut self.tells.says);
        self.tells = Tells { says, along: report.is_some(), report, ..Tells::default() };
        (self.menu, self.ring, self.find, self.sheet) = (None, None, None, Some(Sheet::Tells));
        self.focus = Some(key("tells"));
        self.dirty = true;
    }
    /// The form as it would open now.
    pub fn letter(&self) -> Letter {
        let q = &self.tells;
        Letter { kind: q.kind, says: q.says.clone(), version: format!("{} {}", who().name, who().version), system: if self.card.is_empty() { system() } else { format!("{}, {}", system(), self.card) }, report: q.report.clone().filter(|_| q.along) }
    }
    pub fn send_tells(&mut self) {
        let link = self.letter().link();
        self.sheet = None;
        if self.tells.picture {
            let d = self.homes.data.join("pictures");
            match std::fs::create_dir_all(&d) { Ok(()) => self.wants.push(Want::Snap(d.join("Picture for the form.png"))), Err(e) => self.tell(&say!("The picture cannot be saved: {e}"), None) }
        }
        self.open_page(&link);
        self.tells = Tells::default();
        self.dirty = true;
    }
    /// The picture of the window is there, and its folder opens beside the form.
    pub fn snapped(&mut self, p: &Path, r: Result<(), Said>) {
        match r { Ok(()) => { self.tell(say!("Look at the picture, then drag it into the form"), None); self.show_file(p); } Err(e) => self.tell(&say!("There is no picture: {e}"), None) }
    }
}

pub fn sheet(v: &V<'_>) -> Vec<El> {
    let (a, t) = (v.a, v.t);
    let q = &a.tells;
    let kind = |name: Said, k: Kind| (None, name, q.kind == k, act(move |a| { a.tells.kind = k; a.dirty = true; }));
    let ask = match q.kind { Kind::Problem => say!("What happened?"), Kind::Idea => say!("What should it do?"), Kind::Question => say!("What would you like to know?") };
    let set = |go: bool| Rc::new(move |s: String| act(move |a: &mut App| { a.tells.says.clone_from(&s); if go { a.send_tells(); } a.dirty = true; }));
    let input = field(Field { text: q.says.clone(), hint: say!("In a few words. There is room for more in the form"), ty: body(), color: t.ink, hint_color: t.ink3, mark: t.blue_soft, put: Put::Start, change: Some(set(false)), enter: Some(set(true)), leave: Some(set(false)), cancel: Some(act(|a| { a.sheet = None; a.dirty = true; })) });
    let input = input.id("tells").h(36.0).pad(10.0, 0.0).round(R2).fill(t.field).ring(0.5, t.line);
    let goes = a.letter().along();
    let goes = (!goes.is_empty()).then(|| {
        let one = |(name, says): (&str, String)| col().kid(text(name, small()).ink(t.ink3)).kids(says.lines().map(|l| para(l, small(), t.ink)));
        col().kid(label(t, say!("This goes along"))).kid(col().id("goes along").max_h(170.0).scroll().pad(11.0, 9.0).gap(8.0).round(R2).fill(t.well).kids(goes.into_iter().map(one)))
    });
    let flip = |f: fn(&mut Tells)| act(move |a| { f(&mut a.tells); a.dirty = true; });
    let report = (q.kind == Kind::Problem && q.report.is_some()).then(|| switch(t, say!("The report about what went wrong"), q.along, flip(|q| q.along = !q.along)));
    let picture = switch(t, say!("A picture of this window"), q.picture, flip(|q| q.picture = !q.picture));
    let shows = q.picture.then(|| note(t, Mood::Warn, say!("Your work is on it, and everybody can see it. The picture stays on this computer until you drag it into the form yourself."), vec![]));
    let foot = say!("A form on GitHub opens in the browser. Nothing is sent before you press the button there. Everybody can read it, and you need an account there, which is free.");
    let page = col().pads(2.0, 24.0, 20.0, 24.0)
        .kid(seg(t, "tells kind", true, vec![kind(say!("A problem"), Kind::Problem), kind(say!("An idea"), Kind::Idea), kind(say!("A question"), Kind::Question)]))
        .kid(label(t, ask)).kid(input).maybe(goes)
        .kid(col().margin(8.0, 0.0, 0.0, 0.0).maybe(report).kid(picture).maybe(shows))
        .kid(para(foot, small(), t.ink2).margin(10.0, 0.0, 14.0, 0.0))
        .kid(row().justify(Put::End).gap(8.0).kid(btn(t, None, say!("Cancel"), Look::Plain, act(|a| { a.sheet = None; a.dirty = true; }))).kid(btn(t, None, say!("Go on in the browser"), Look::Main, act(App::send_tells))));
    crate::view::sheets::over(v, 520.0, say!("Tell us"), col().id("tells page").scroll().kid(page))
}
