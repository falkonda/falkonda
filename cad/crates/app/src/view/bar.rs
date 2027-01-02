//! The top of the window: what is open, the search, the tools. And the line at its foot.
use ecad_say::{Said, say};
use super::V;
use crate::about;
use crate::app::*;
use crate::guest::Seat;
use crate::kit::*;
use crate::table;
use crate::theme::*;
use crate::work::{Sel, Work};
use app_ui::el::{Cursor, Phase, Put, Side, To, col, icon, key, row, text};

/// What the sign of a new version says.
fn words(version: &str) -> Said { say!("New version {version}") }

pub fn bar(v: &mut V<'_>) -> El {
    let (a, t) = (v.a, v.t);
    let home = a.at_home();
    let mark = row().id("home").size(32.0, 32.0).shrink(0.0).justify(Put::Center).round(R2).cursor(Cursor::Hand).click(act(|a| a.go(None))).kid(icon("mark", 22.0).ink(t.ink)).tip(say!("Home"), "", say!("All parts and files"));
    let mark = if home { mark.fill(t.field).ring(0.5, t.line) } else { mark.hover(t.hover).press(t.press) };
    let part = a.here.is_some();
    // the search stands in the middle for as long as the tabs leave it there
    let names: Vec<String> = a.tabs.iter().filter_map(|id| a.works.iter().find(|w| w.id == *id)).map(|w| w.part.name.clone()).chain(a.guests.seats.iter().map(|s| s.guest.name())).collect();
    let need = 76.0 + names.iter().map(|n| (v.wide(n, bold()) + 64.0).min(230.0) + 4.0).sum::<f32>();
    // It stands at the left end of the buttons, so that only the search gives room when it comes.
    let new = a.sign_of_new().map(|(n, small)| (n.to_string(), small || a.size.x < 1180.0));
    let sign = new.as_ref().map_or(0.0, |(n, small)| if *small { 38.0 } else { v.wide(words(n), mid()) + 60.0 });
    let new = new.map(|(n, small)| {
        let on = matches!(a.sheet, Some(Sheet::Ready));
        let e = row().id("new version").h(32.0).shrink(0.0).gap(7.0).round(R2).justify(Put::Center).ink(t.ink).cursor(Cursor::Hand).kid(icon("newer", 19.0)).click(act(|a| a.show_ready())).sits(t).hover_ring(1.0, t.line).press(t.hover);
        let e = if small { e.w(32.0).tip(say!("{} {n} is ready", crate::who().name), "", "") } else { e.pads(0.0, 13.0, 0.0, 10.0).kid(text(words(&n), mid())) };
        if on { e.fill(t.hover) } else { e }
    });
    // a Mac has its own buttons there
    let lights = if a.lights { LIGHTS / a.set.scale as f32 } else { 0.0 };
    let most = a.size.x - lights - 344.0 - if part || a.guests.here.is_some() { 274.0 } else { 174.0 } - sign;
    // Names are read more often than the words in the search. If that is not enough, all but the tab that is on lose their cross, then their names.
    let (tight, room) = (need > most, (need.min(most + if need > most { 150.0 } else { 0.0 })).max(0.0));
    let slim = tight && (room - 76.0) / (names.len().max(1) as f32) < 112.0;
    let mut left = row().even().min_w(room).gap(4.0).kid(mark);
    let mut tabs = row().gap(4.0).shrink(1.0).clip().pads(2.0, 1.0, 2.0, 1.0);
    for id in &a.tabs { if let Some(w) = a.works.iter().find(|w| w.id == *id) { tabs = tabs.kid(tab(v, w, slim)); } }
    for s in &a.guests.seats { tabs = tabs.kid(guest_tab(v, s, slim)); }
    left = left.kid(tabs).kid(ib(t, "plus", false, act(|a| a.new_menu())).id("new").tip(say!("New"), "", if a.has_parts() { say!("A part, or an assembly of parts") } else { say!("A circuit board") }));
    let find = row().id("find").w(300.0).h(32.0).shrink(1.0).pads(0.0, 9.0, 0.0, 10.0).gap(8.0).round(R2).fill(t.well).hover_ring(0.5, t.line).cursor(Cursor::Text).click(act(|a| a.find_here()))
        .kid(icon("search", 17.0).ink(t.ink3)).kid(line(if tight { say!("Find") } else { say!("Find or do anything") }, body(), t.ink3).grow(1.0)).kid(keys(t, "Ctrl K"));
    let mut right = row().even().gap(6.0).justify(Put::End).maybe(new);
    if part { right = right.kid(btn(t, Some("export"), say!("Export"), Look::Plain, act(|a| a.open_export())).tip(say!("Export"), "Ctrl E", say!("For a printer, a workshop or another program"))); }
    if let Some(p) = a.guests.here().and_then(|s| s.guest.board()).filter(|_| a.has_parts()) {
        let has = a.case_around(&p).is_some();
        right = right.kid(btn(t, Some("case"), if has { say!("Its case") } else { say!("Make a case") }, Look::Plain, act(move |a| a.go_case(&p))).id("its case").tip(if has { say!("The case around this board") } else { say!("Make a case for this board") }, "", say!("Openings for its plugs, posts for its screws, and a lid. It follows the board when that changes")));
    }
    right = right.kid(ib(t, "book", matches!(a.sheet, Some(Sheet::Guide)), act(|a| a.open_manual())).tip(say!("Guides"), "F1", say!("Every function, step by step")));
    right = right.kid(ib(t, "settings", matches!(a.sheet, Some(Sheet::Settings(_))), act(|a| a.sheet = Some(Sheet::Settings("look")))).tip(say!("Settings"), "Ctrl ,", ""));
    right = right.kid(window_buttons(v));
    carried(row().pads(0.0, 8.0, 0.0, 8.0 + lights).gap(14.0).kid(left).kid(find).kid(right))
}
/// How wide the buttons of a Mac's window are, with the room around them.
const LIGHTS: f32 = 72.0;
/// The window has no other frame, so its buttons are here. Only a Mac draws its own, and hides them in full screen.
pub fn window_buttons(v: &V<'_>) -> El {
    let (a, t) = (v.a, v.t);
    if a.lights || cfg!(target_os = "macos") && a.full { return row(); }
    let b = |ic: &'static str, name: Said, w: Want| ib_of(t, ic, 30.0, 17.0, false, act(move |a| a.wants.push(w.clone()))).tip(name, "", "");
    row().gap(1.0).shrink(0.0).margin(0.0, 0.0, 0.0, 4.0).kid(b("low", say!("Minimise"), Want::Small)).kid(b(if a.full { "unfull" } else { "full" }, if a.full { say!("Restore") } else { say!("Maximise") }, Want::Large)).kid(ib_of(t, "close", 30.0, 18.0, false, act(|a| a.close())).tip(say!("Close"), "Ctrl Q", ""))
}
/// Dragging it carries the window, two clicks let it fill the screen.
pub fn carried(e: El) -> El {
    e.solid().drag(|d| (d.phase == Phase::Start && d.button == 0).then(|| act(|a| { a.still = true; a.wants.push(Want::Carry); }))).double(act(|a| a.wants.push(Want::Large))).menu_at_once(act(|a| { a.still = true; a.wants.push(Want::Offer); })).no_focus()
}

/// `slim`: only the one that is on can be closed, so that the others have room for their names.
fn tab(v: &V<'_>, w: &Work, slim: bool) -> El {
    let (a, t) = (v.a, v.t);
    let on = a.here == Some(w.id);
    let id = w.id;
    let ink = if on { t.ink } else { t.ink2 };
    let bare = slim && !on;
    let e = row().id(("tab", id)).h(32.0).min_w(if slim && on { 128.0 } else { 36.0 }).max_w(230.0).shrink(1.0).pads(0.0, if bare { 5.0 } else { 30.0 }, 0.0, if bare { 5.0 } else { 9.0 }).gap(7.0).round(R2).cursor(Cursor::Hand).ink(ink).click(act(move |a| a.go(Some(id))))
        .kid(icon(w.sign(), 18.0)).kid(text(w.part.name.clone(), if on { bold() } else { body() }).shrink(1.0))
        .maybe((!bare).then(|| ib_of(t, "close", 24.0, 14.0, false, act(move |a| a.close_tab(Some(id)))).abs(None, Some(4.0), Some(3.0), None).tip(say!("Close"), if on { "Ctrl W" } else { "" }, say!("It stays in the project"))));
    let e = if slim { e.tip(w.part.name.clone(), "", "") } else { e };
    if on { e.fill(t.field).ring(0.5, t.line) } else { e.hover(t.hover).press(t.press) }
}

fn guest_tab(v: &V<'_>, s: &Seat, slim: bool) -> El {
    let (a, t) = (v.a, v.t);
    let on = a.guests.here == Some(s.id);
    let id = s.id;
    let sign = a.guests.maker.as_ref().map_or("board", |m| m.icon());
    let bare = slim && !on;
    let name = s.guest.name();
    let e = row().id(("guest", id)).h(32.0).min_w(if slim && on { 128.0 } else { 36.0 }).max_w(230.0).shrink(1.0).pads(0.0, if bare { 5.0 } else { 30.0 }, 0.0, if bare { 5.0 } else { 9.0 }).gap(7.0).round(R2).cursor(Cursor::Hand).ink(if on { t.ink } else { t.ink2 }).click(act(move |a| a.go_guest(id)))
        .kid(icon(sign, 18.0)).kid(text(name.clone(), if on { bold() } else { body() }).shrink(1.0)).maybe(s.guest.unsaved().then(|| row().size(7.0, 7.0).shrink(0.0).round(3.5).fill(t.orange).tip(say!("Not saved yet"), "Ctrl S", "")))
        .maybe((!bare).then(|| ib_of(t, "close", 24.0, 14.0, false, act(move |a| a.close_guest(id))).abs(None, Some(4.0), Some(3.0), None).tip(say!("Close"), if on { "Ctrl W" } else { "" }, "")));
    let e = if slim { e.tip(name, "", "") } else { e };
    if on { e.fill(t.field).ring(0.5, t.line) } else { e.hover(t.hover).press(t.press) }
}

/// Tools that step aside first when there is little room. They are still in "All tools".
pub const ASIDE: &[&str] = &["differ", "livinghinge", "feet", "unmesh", "calm", "fewer", "mend", "untrim", "flatten", "remark", "ruled", "matchedge", "boundary", "trim", "blendsurface", "patch", "extend", "sew", "thicken", "sheet", "edgeband", "joinery", "chest", "cabinet", "vent", "endcap", "gusset", "net", "cutlist", "frame", "split", "combine", "loft", "draft", "flex", "move", "sweep", "mirror", "mould", "make", "boss", "section", "shell", "measure", "revolve", "pattern", "chamfer", "thread", "round", "hole", "plate", "nest", "flat", "stamp", "lip", "snapfit", "hem", "fold", "flange", "extrude"];

pub fn strip(v: &mut V<'_>) -> El {
    let (a, t) = (v.a, v.t);
    let Some(w) = a.work() else { return row() };
    let tool = |ic: &'static str, name: Said, on: bool, does: Act| {
        let e = col().h(50.0).min_w(52.0).pads(2.0, 6.0, 0.0, 6.0).round(R2).shrink(0.0).align(Put::Center).justify(Put::Center).cursor(Cursor::Hand).click(does).kid(icon(ic, 23.0)).kid(steady(name, 13.0, on));
        if on { e.fill(t.blue_soft).ink(t.blue_ink) } else { e.ink(t.ink2).hover(t.hover).hover_ink(t.ink).press(t.press) }
    };
    let rule = || row().size(1.0, 34.0).shrink(0.0).margin(0.0, 5.0, 0.0, 6.0).fill(t.line2);
    let mut r = row().pad(8.0, 0.0).gap(1.0).kid(name_block(v, w));
    if let Some(s) = &w.sketch { return crate::sketch::view::strip(v, s, r, &tool, &rule); }
    if let Some(s) = &w.form { return crate::form::view::strip(v, s, r, &tool, &rule); }
    if a.page().is_some() { return super::picture::strip(v, r, &tool, &rule); }
    if a.paper().is_some() { return super::paper::strip(v, r, &tool, &rule); }
    if a.test().is_some() { return super::trial::strip(v, r, &tool, &rule); }
    if a.cloths().is_some() { return super::cloth::strip(v, r, &tool, &rule); }
    if a.makes().is_some() { return super::make::strip(v, r, &tool, &rule); }
    if a.laid().is_some() { return super::metal::strip(v, r, &tool, &rule); }
    if a.prints().is_some() { return super::print::strip(v, r, &tool, &rule); }
    if a.mills().is_some() { return super::mill::strip(v, r, &tool, &rule); }
    if a.nests().is_some() { return super::nest::strip(v, r, &tool, &rule); }
    if a.differs().is_some() { return super::differ::strip(v, r, &tool, &rule); }
    if w.asm.is_some() { return crate::asm::stage::strip(v, r, &tool, &rule); }
    let open = w.tool.as_ref().map(|t| t.id);
    // what fits, from the most used tool to the least used
    let wide = |v: &mut V<'_>, id: &str| (v.wide(&table::tool(id).name, size(13.0)) + 12.0).max(52.0) + 1.0;
    let mut all = table::strip(&w.has);
    let mut need: f32 = all.iter().flatten().copied().collect::<Vec<_>>().iter().map(|id| wide(v, id)).sum::<f32>() + all.len() as f32 * 13.0 + 74.0;
    let room = a.size.x - LEFT - 16.0;
    for id in ASIDE { if need <= room { break; } if Some(*id) == open { continue; } for g in &mut all { if let Some(i) = g.iter().position(|x| x == id) { g.remove(i); need -= wide(v, id) + if g.is_empty() { 13.0 } else { 0.0 }; } } }
    for (i, g) in all.iter().filter(|g| !g.is_empty()).enumerate() {
        if i > 0 { r = r.kid(rule()); }
        for id in g { let q = table::tool(id); let id = q.id; r = r.kid(tool(q.icon, q.name.clone(), open == Some(id), act(move |a| a.start(id))).id(("tool", id)).tip(&q.name, q.key(), if id == "sketch" { say!("{}\n{}, {} and {} begin one with a line, a circle or a rectangle", q.say, crate::keys::shown("L"), crate::keys::shown("C"), crate::keys::shown("R")) } else if q.also.is_empty() { q.say.clone() } else { say!("{}\nAlso known as {}", q.say, q.also) })); }
    }
    r.kid(rule()).kid(tool("all", say!("All tools"), matches!(a.sheet, Some(Sheet::Tools)), act(|a| a.open_tools())).id(("tool", "all")).tip(say!("All tools"), "Shift A", say!("The rest too: curves, ribs, surfaces, sheet metal. Those for surfaces, sheets and several bodies come into the bar once you have them")))
}

/// The name of the part and what is saved, with undo and redo beside it.
pub fn name_block(v: &V<'_>, w: &Work) -> El {
    let (a, t) = (v.a, v.t);
    let state = if a.file.failed.is_some() { (say!("Not saved"), t.red) } else if a.file.at.is_some() || a.file.busy { (say!("Saving", as "going on"), t.ink3) } else if a.file.path.is_some() { (say!("Saved"), t.ink3) } else { (say!("Nothing to save yet"), t.ink3) };
    let name = if matches!(a.naming.as_ref().map(|n| &n.what), Some(Named::Part)) { super::left::naming(v).w(170.0) } else {
        col().id("doc").shrink(1.0).pads(4.0, 8.0, 4.0, 8.0).round(R2).hover(t.hover).press(t.press).cursor(Cursor::Hand).click(act(|a| a.part_menu(key("doc")))).kid(row().gap(4.0).kid(text(w.part.name.clone(), size(16.5).weight(600)).high(1.2).shrink(1.0)).kid(icon("down", 15.0).ink(t.ink3))).kid(line(state.0, size(13.0), state.1))
    };
    // the same word in the same place as beside a circuit board
    let file = row().id("file").h(32.0).shrink(0.0).pad(8.0, 0.0).round(R2).ink(t.ink2).hover(t.hover).hover_ink(t.ink).press(t.press).cursor(Cursor::Hand).click(act(|a| a.file_menu(key("file")))).kid(text(say!("File"), body())).tip(say!("File"), "", say!("New, open, save, export, settings and help"));
    let holds = w.holds();
    // a sketch goes back step by step, but never past the point where it was opened
    let (back, on) = if let Some(p) = a.differs() { (p.can_undo(), false) } else if w.sketch.is_some() { (a.sketch_can_undo(), a.sketch_can_redo()) } else if w.form.is_some() { (a.form_can_undo(), a.form_can_redo()) } else { (holds || w.past.can_undo(), !holds && w.past.can_redo()) };
    row().w(LEFT - 16.0).shrink(0.0).gap(2.0).kid(file).kid(row().grow(1.0).shrink(1.0).kid(name))
        .kid(off(ib(t, "undo", false, act(|a| a.undo())), !back).tip(if holds { say!("Leave the tool") } else { say!("Undo") }, "Ctrl Z", "")).kid(off(ib(t, "redo", false, act(|a| a.redo())), !on).tip(say!("Redo"), "Ctrl Y", ""))
}

impl App {
    /// Everything about whole files, and what one looks for there: settings and help.
    pub fn file_menu(&mut self, k: u64) {
        let Some(w) = self.work() else { return };
        let asm = w.asm.is_some();
        let mut l = vec![entry(Some("part"), say!("New part"), act(|a| a.new_part())).key("Ctrl N"), entry(Some("asm"), say!("New assembly"), act(|a| a.new_assembly(None))),
            entry(Some("import"), if asm { say!("Import as a part") } else { say!("Import into this part") }, act(|a| a.open_dialog())).key("Ctrl O"), divider(),
            entry(Some("folder"), say!("Save as"), act(|a| a.save_as())).key("Ctrl Shift S"), entry(Some("export"), say!("Export"), act(|a| a.open_export())).key("Ctrl E")];
        l.extend([self.versions_entry(k), entry(Some("differ"), say!("Compare versions"), act(|a| a.start("differ"))), divider()]);
        l.push(entry(Some("settings"), say!("Settings"), act(|a| a.sheet = Some(Sheet::Settings("look")))).key("Ctrl ,"));
        l.push(entry(Some("record"), say!("Record the window"), act(App::rec_open)));
        l.push(entry(Some("book"), say!("Guides"), act(|a| a.open_manual())).key("F1"));
        l.push(entry(Some("mark"), say!("All projects"), act(|a| a.go(None))));
        self.open_menu(To::Key(k), Side::Below, l);
    }
    fn versions_entry(&self, k: u64) -> Entry { let none = self.versions().is_empty(); entry(Some("history"), say!("Versions"), act(move |a| a.versions_menu(k))).off(none).hint(if none { say!("None yet") } else { Said::default() }) }
    /// What can be done with the open part itself.
    pub fn part_menu(&mut self, k: u64) {
        let Some(w) = self.work() else { return };
        let id = w.id;
        let mut l = vec![entry(Some("text"), say!("Rename"), act(|a| a.rename(Named::Part))).key("F2"), entry(Some("copy"), say!("Make a copy"), act(|a| a.copy_part())), self.versions_entry(k), entry(Some("differ"), say!("Compare versions"), act(|a| a.start("differ")))];
        if self.works.len() > 1 { l.push(divider()); l.push(entry(Some("trash"), if w.asm.is_some() { say!("Delete this assembly") } else { say!("Delete this part") }, act(move |a| a.delete_part(id)))); }
        self.open_menu(To::Key(k), Side::Below, l);
    }
    pub fn versions_menu(&mut self, k: u64) {
        let mut l: Vec<Entry> = self.versions().into_iter().take(12).map(|o| { let q = o.clone(); entry(Some("history"), crate::files::ago(o.when), act(move |a| a.open_version(&q))) }).collect();
        if self.work().is_some() { l.push(divider()); l.push(entry(Some("differ"), say!("Compare versions"), act(|a| a.open_differ())).hint(say!("What changed since then, in red and green"))); }
        self.open_menu(To::Key(k), Side::Below, l);
    }
}

pub fn foot(v: &mut V<'_>) -> El {
    let (a, t) = (v.a, v.t);
    let Some(w) = a.work() else { return row() };
    let hint = if a.first { super::first::hint(a) } else { hint_line(a, w) };
    // what the pointer is over, or how long the last build took
    let over = w.hot.as_ref().map(|h| { let n = about::name(w, &h.what); match w.made_by(&h.what).and_then(|id| w.part.step(id)) { Some(s) if !matches!(h.what, Sel::Step(_) | Sel::Shape(..) | Sel::Line(..)) && s.name != n => say!("{n}, from {}", s.name), _ => n } });
    let over = over.or_else(|| crate::sketch::view::hovered(w.sketch.as_ref()?).map(Said::from)).or_else(|| crate::form::view::hovered(w.form.as_ref()?));
    let bad = w.failed();
    let state = if let Some(o) = over { crate::reach::aloud(a, text(o, small()).ink(t.ink2)) }
        else if bad > 0 && w.have == w.no { row().gap(5.0).kid(icon("warn", 16.0).ink(t.red)).kid(text(if bad == 1 { say!("One step does not fit") } else { say!("{n} step does not fit|{n} steps do not fit", n = bad) }, small()).ink(t.red)).cursor(Cursor::Hand).click(act(|a| a.show_trouble())) }
        else if a.worker.building() && a.clock - w.touched > 250.0 { text(say!("Building"), small()).ink(t.ink3) }
        else if let Some(s) = super::mill::foot(a) { text(s, small().even()).ink(t.ink3) }
        else if let Some(s) = super::print::foot(a).or_else(|| super::nest::foot(a)) { text(s, small().even()).ink(t.ink3) }
        else if let Some(b) = &w.built { text(if w.part.steps.is_empty() { Said::default() } else { say!("Rebuilt in {} ms", fmt(b.ms, if b.ms < 100.0 { 1 } else { 0 })) }, small().even()).ink(t.ink3) } else { row() };
    let e = row().pad(14.0, 0.0).gap(16.0).kid(marked(&crate::keys::said(&hint), small(), t.ink3, t.ink2).shrink(1.0));
    // the first page is only about trying the mouse
    if a.first { e } else { e.kid(gap()).kid(state).maybe(super::paper::foot(a).filter(|_| a.paper().is_some()).map(|s| text(s, small()).ink(t.ink3))).kid(text("mm", small()).ink(t.ink3)) }
}
fn hint_line(a: &App, w: &Work) -> Said {
    use crate::set::Steer;
    if let Some(s) = w.film.as_ref().and_then(|f| f.step()).and_then(|id| w.part.step(id)) { return say!("**{}**. Click or press a key to stop", s.name); }
    if let Some(s) = &w.sketch { return Said::from(crate::sketch::view::hint(a, w, s)); }
    if let Some(s) = &w.form { return crate::form::view::hint(a, s); }
    if a.page().is_some() && a.live.is_none() { return super::picture::hint(a); }
    if a.paper().is_some() && a.live.is_none() { return super::paper::hint(a); }
    if a.test().is_some() && a.live.is_none() && w.tool.is_none() { return super::trial::hint(a); }
    if a.cloths().is_some() && a.live.is_none() && w.tool.is_none() { return super::cloth::hint(a); }
    if a.makes().is_some() && a.live.is_none() && w.tool.is_none() { return super::make::hint(a); }
    if a.laid().is_some() && a.live.is_none() { return super::metal::hint(a); }
    if a.cuts.is_some() && a.live.is_none() { return if a.board_list().rows.is_empty() { say!("**Click** a line to see where its bars are, **Esc** closes the list") } else { say!("**Click** a line to see its holes and where it is, **Esc** closes the list") }; }
    if let Some(s) = w.tool.as_ref().filter(|_| a.live.is_none()).and_then(|t| crate::bars::hint(a, t.id).or_else(|| crate::wood::hint(t.id))) { return s; }
    if a.prints().is_some() && a.live.is_none() { return super::print::hint(a); }
    if a.mills().is_some() && a.live.is_none() { return super::mill::hint(a); }
    if a.nests().is_some() && a.live.is_none() { return super::nest::hint(a); }
    if a.differs().is_some() && a.live.is_none() { return super::differ::hint(a); }
    if w.asm.is_some() && w.tool.is_none() && a.live.is_none() { return crate::asm::stage::hint(a); }
    if let Some(l) = &a.live { return if l.moving { say!("**Pull away** for finer steps, **Esc** puts it back") } else { say!("**Up and down** one step, **Shift** ten, **Alt** a tenth") }; }
    if a.held.is_some() { return say!("**Move away** from the line for finer steps, **Esc** puts it back"); }
    if a.remarks_on() { return crate::asm::stage::HINT.into(); }
    if let Some(t) = &w.tool { return match t.id { "case" => say!("**Point** at a line in the card to see where it is, **click** an opening to give it its own room, **Enter** when done"), "gear" => say!("**Click** a face to put it there, **Enter** when done"), "norm" => say!("**Click** a face to put it there, or a hole to put it in, **Alt** for free places, **Enter** when done"), "stamp" if t.slot != Some(crate::tools::Slot::Drawing) => say!("**Click** the sheet where it should be, **drag** one to move it, **Alt** for free places, **Enter** when done"), "hole" if t.slot != Some(crate::tools::Slot::Drawing) => say!("**Click** where the hole should be, **drag** one to move it, **Alt** for free places, **Enter** when done"), "measure" => say!("**Point** at one thing, then another"), "section" => say!("**Drag the arrow** to move the cut. You can pick, measure and edit inside it"), "image" if t.slot.is_none() => if t.base.setting { say!("**Click** two points whose distance you know, or **drag** from one to the other, **wheel** to zoom") } else { say!("**Drag** the picture to move it, a corner to change its size, **Enter** when done") }, "extrude" if t.step.is_none() => say!("**Click** a drawn shape, or **press and drag** on a flat face"), "sketch" => say!("**Click** a plane or a flat face, or press **1**, **2**, **3**"), "pattern" if !w.copies().is_empty() => say!("**Click** a dot to change that copy, or a step to repeat it too, **Enter** when done"), _ => say!("{}, **Enter** when done, **Esc** to leave", crate::tools::waits(w, t)) }; }
    match w.one().map(|p| &p.what) {
        Some(Sel::Face(_) | Sel::Edge(_)) => if a.big().is_some() { say!("**Drag the arrow** to change it, **Shift + click** to pick more, **right-click** for tools") } else { say!("**Shift + click** to pick more, **right-click** for tools") },
        Some(Sel::Body(_)) => say!("**V** hides it, **F2** renames it"), Some(Sel::Plane(_)) => say!("**Shift S** draws on it, **N** looks at it, **V** hides it"),
        Some(Sel::Step(id)) if w.part.beside(*id).is_some() => say!("**Enter** edits it in place, **Del** follows it no more, and the lines stay"),
        Some(Sel::Step(_)) => say!("**Enter** opens it, **F2** renames it, **Del** deletes it, **V** switches it off"),
        _ if w.part.steps.is_empty() && w.near_items().next().is_some() => say!("**Shift S** begins a sketch, **click** a flat face of another part to draw on it"),
        _ if w.part.steps.is_empty() => say!("**Shift S** begins a sketch, **click** a plane to draw on it"),
        _ => match a.set.steer { Steer::Own => say!("**Click** a face or an edge, **drag** to turn, **right** to move, **wheel** to zoom"), s => { let (turn, go) = s.says(); say!("**Click** a face or an edge, **drag** or **{}** to turn, **{}** to move, **wheel** to zoom", turn.inside(), go.inside()) } },
    }
}

impl App {
    /// Picks the first step that does not work.
    /// The part on the screen has no shape of now, see `Work::stuck`.
    pub fn stuck(&self) -> bool { self.work().is_some_and(crate::work::Work::stuck) }
    pub fn show_trouble(&mut self) {
        let id = self.work().and_then(|w| w.built.as_ref()?.steps.iter().find(|s| matches!(s.is, app_engine::Is::Fails(_))).map(|s| s.id));
        if let Some(id) = id { self.left = true; self.sized(); self.pick(Sel::Step(id), false); }
    }
}
