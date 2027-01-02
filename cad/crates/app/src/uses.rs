//! Which half of the program somebody wants to see: 3D parts, circuit boards, or both. All of it is always installed, so the other half
//! comes with one click and without a download. What is not wanted is only not shown, and nothing of it is taken away.
//! Without a `Maker` there are no circuit boards at all, and nothing of this shows.
use ecad_say::{Said, say};
use crate::app::*;
use crate::guest::Maker;
use crate::kit::*;
use crate::set::Uses;
use crate::theme::*;
use app_ui::el::{Cursor, Put, col, icon, row, text};
use std::path::{Path, PathBuf};

/// The words for the three answers, the same wherever it is asked.
const WAYS: [(Uses, &str, Said, Said); 3] = [
    (Uses::Parts, "part", say!("3D parts (CAD)"), say!("Models, assemblies, drawings, 3D prints and pictures")),
    (Uses::Boards, "board", say!("Circuit boards (ECAD)"), say!("Schematics, layouts and files for the factory")),
    (Uses::Both, "case", say!("Both"), say!("A board and the case that fits around it")),
];

/// The three answers as cards. `now` is the one that is taken, if there is one.
pub fn cards(t: T, now: Option<Uses>, does: fn(&mut App, Uses)) -> El {
    col().gap(8.0).kids(WAYS.map(|(u, ic, name, say)| {
        let on = now == Some(u);
        let e = row().id(("uses", name.english().to_string())).round(R3).pad(14.0, 13.0).gap(14.0).fill(t.field).cursor(Cursor::Hand).click(act(move |a| does(a, u)))
            .kid(icon(ic, 30.0).ink(t.ink2)).kid(col().grow(1.0).gap(1.0).kid(line(name, bold(), t.ink)).kid(para(say, small(), t.ink2)));
        if on { e.ring(2.0, t.blue) } else { e.ring(0.5, t.line).hover_ring(1.0, t.blue_line) }
    }))
}

/// The page of the settings.
pub fn page(a: &App, t: T) -> El {
    let say = say!("Nothing is deleted when you leave one out. What you made with it stays on this computer, and is back here as soon as you show it again.");
    col().kid(text(say!("What {} shows", crate::who().name), bold()).ink(t.ink).margin(14.0, 0.0, 8.0, 0.0)).kid(cards(t, Some(a.uses()), |a, u| a.use_it(u)))
        .kid(para(say, small(), t.ink3).margin(10.0, 0.0, 0.0, 0.0))
}

/// The way to the other half, on the page with all projects.
pub fn entry(a: &App, t: T) -> Option<El> {
    let (ic, name, say) = match (a.has_parts(), a.has_boards()) {
        (true, false) if a.guests.maker.is_some() => ("board", say!("Add circuit boards"), say!("Schematics, layouts and files for the factory")),
        (false, true) => ("part", say!("Add 3D parts"), say!("Models, assemblies, and cases for your boards")),
        _ => return None,
    };
    Some(col().line_top(t.line2).pads(6.0, 6.0, 14.0, 6.0).kid(row().id("other half").h(34.0).pad(10.0, 0.0).gap(10.0).round(R2).cursor(Cursor::Hand).hover(t.hover).press(t.press).click(act(|a| a.use_it(Uses::Both)))
        .kid(icon(ic, 20.0).ink(t.ink2)).kid(line(&name, body(), t.ink2).grow(1.0)).tip(name, "", say.sentence().then(say!("It is installed already."), " "))))
}

/// The question at the first start. It stands where the other choices come afterwards.
pub fn ask(a: &App, t: T) -> El {
    let next = off(btn(t, None, say!("Next"), Look::Main, act(|a| a.uses_said())).id("start").h(36.0).min_w(128.0), a.asks.flatten().is_none());
    let list = col().id("first").grow(1.0).scroll().pads(16.0, 22.0, 14.0, 22.0)
        .kid(text(say!("What do you want to make?"), size(28.0).weight(600)).ink(t.ink)).kid(para(say!("{} then shows only what you need for that. You can add the other one at any time.", crate::who().name), body(), t.ink2).margin(3.0, 0.0, 22.0, 0.0))
        .kid(cards(t, a.asks.flatten(), |a, u| { a.asks = Some(Some(u)); a.dirty = true; }));
    let foot = row().line_top(t.line2).pads(12.0, 22.0, 16.0, 22.0).gap(14.0).shrink(0.0).kid(next).kid(line(say!("No account. Nothing is sent anywhere."), small(), t.ink3));
    col().grow(1.0).align(Put::Fill).kid(list).kid(foot)
}

impl App {
    /// What was chosen. Whoever was never asked has everything, as before there was a choice.
    pub fn uses(&self) -> Uses { if self.set.uses == Uses::Unsaid { Uses::Both } else { self.set.uses } }
    pub fn has_parts(&self) -> bool { self.guests.maker.is_none() || self.uses() != Uses::Boards }
    pub fn has_boards(&self) -> bool { self.maker().is_some() }
    /// Who makes circuit boards, if they are wanted.
    pub fn maker(&self) -> Option<&dyn Maker> { self.guests.maker.as_deref().filter(|_| self.uses() != Uses::Parts) }

    /// At the start: what the installer was told counts, and only somebody who is new and was never asked is asked now.
    /// `first` says whether nothing was ever set up here. Gives back whether the other choices of the first start come.
    pub fn uses_told(&mut self, first: bool) -> bool {
        let Some(told) = self.guests.maker.as_mut().map(|m| m.told()) else { return first };
        match told {
            Some(Uses::Unsaid) => if self.set.uses == Uses::Unsaid { self.set.uses = Uses::Both; },
            Some(u) => { self.set.uses = u; self.keep_settings(); }
            None if first && self.set.uses == Uses::Unsaid => self.asks = Some(None),
            None => {}
        }
        // they are about 3D parts, and are tried on one
        first && self.has_parts()
    }
    /// The question of the first start is answered.
    pub fn uses_said(&mut self) {
        let Some(Some(u)) = self.asks else { return };
        (self.asks, self.set.uses, self.dirty) = (None, u, true);
        self.keep_settings();
        if !self.has_parts() { self.begun(); }
    }
    /// Shows one half or both from now on.
    pub fn use_it(&mut self, u: Uses) {
        let was = self.uses();
        if was == u { return; }
        self.set.uses = u;
        self.keep_settings();
        self.shelf.bin = false;
        self.look_at_shelf();
        let more = match (was, u) { (Uses::Boards, _) => say!("3D parts are here now"), (_, Uses::Boards) => say!("Only circuit boards show from now on"), (Uses::Parts, _) => say!("Circuit boards are here now"), _ => say!("Only 3D parts show from now on") };
        self.tell(more, Some((say!("Undo"), act(move |a| a.use_it(was)))));
    }
    /// A file of the half that does not show was opened. Shows that half and opens it, if somebody wants that. False if it can be opened as it is.
    pub fn asks_for(&mut self, p: &Path) -> bool {
        let end = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        let part = self.own_file(p) || app_bring::Kind::of(&end).is_some() || crate::files::PHOTOS.contains(&&end[..]);
        let board = !part && self.guests.takes(p);
        // a board that comes to an open part gets its case there, as always
        let (missing_part, missing_board) = (part && !self.has_parts(), board && !self.has_boards() && self.here.is_none());
        if !missing_part && !missing_board { return false; }
        let me = crate::who().name;
        let name = p.file_name().map_or(String::new(), |n| n.to_string_lossy().into_owned());
        let also = |p: &Path| { let p: PathBuf = p.into(); act(move |a: &mut App| { a.use_it(Uses::Both); a.say = None; a.open_path(p.clone()); }) };
        let (title, text, main) = if board { (say!("This is a circuit board"), say!("{me} shows only 3D parts so far. {name} opens as soon as circuit boards show too. They are installed already."), say!("Show circuit boards")) } else { (say!("This is a 3D part"), say!("{me} shows only circuit boards so far. {name} opens as soon as 3D parts show too. They are installed already."), say!("Show 3D parts")) };
        let mut ways = vec![(say!("Cancel"), Look::Plain, act(|_| ()))];
        if board && end == app_board::END { let p = p.to_path_buf(); ways.push((say!("Make a case for it"), Look::Plain, act(move |a| a.bring_board_to(p.clone(), true)))); }
        ways.push((main.into(), Look::Main, also(p)));
        self.sheet = Some(Sheet::Ask(Ask { title: title.into(), text, ways }));
        self.dirty = true;
        true
    }
}
