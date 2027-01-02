//! The guides for people, inside the window. Their words are the files in `docs/guide`, which GitHub shows as well, so they are
//! written once. The program around this one adds its own (`Maker::guides`).
use ecad_say::{Said, say, word};
use crate::app::{App, Sheet};
use crate::kit::*;
use crate::theme::*;
use crate::view::V;
use crate::view::sheets::over;
use app_ui::el::{Cursor, Put, col, key, rich, row, span};
use app_ui::font::Type;
use app_ui::geom::Color;

/// One guide. `id` is where it lies, such as `parts/first-part.md`; links between guides are told by it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Page { pub id: &'static str, pub group: &'static str, pub text: &'static str }
impl Page {
    pub fn title(&self) -> &'static str { self.text.lines().find_map(|l| l.strip_prefix("# ")).unwrap_or(self.id) }
    /// What stands in it, for the search.
    pub fn heads(&self) -> String { self.text.lines().filter_map(|l| l.strip_prefix("## ")).map(|h| h.replace('`', "")).collect::<Vec<_>>().join(", ") }
}
const START: &str = word!("Start");
const PARTS: &str = word!("3D parts");
const LOOK_UP: &str = word!("Look up");
/// In this order they stand in the list, each group under its name.
const GROUPS: [&str; 4] = [START, word!("Circuit boards"), PARTS, LOOK_UP];
macro_rules! page { ($name:literal, $group:expr) => { Page { id: concat!("parts/", $name), group: $group, text: include_str!(concat!("../../../docs/guide/", $name)) } } }
pub const OWN: &[Page] = &[
    page!("first-part.md", START), page!("workflow.md", START), page!("case.md", START),
    page!("sketches.md", PARTS), page!("tools.md", PARTS), page!("solids.md", PARTS), page!("edges.md", PARTS), page!("copies.md", PARTS), page!("curves.md", PARTS), page!("forms.md", PARTS), page!("surfaces.md", PARTS), page!("look-and-check.md", PARTS), page!("sheet-metal.md", PARTS), page!("plastic-parts.md", PARTS), page!("meshes.md", PARTS), page!("frames.md", PARTS), page!("wood.md", PARTS), page!("printing.md", PARTS), page!("milling.md", PARTS), page!("can-it-be-made.md", PARTS), page!("compare.md", PARTS), page!("cutting-sheets.md", PARTS), page!("patterns.md", PARTS), page!("moulds.md", PARTS), page!("assemblies.md", PARTS), page!("gears.md", PARTS), page!("robots.md", PARTS), page!("numbers-and-variants.md", PARTS), page!("partscript.md", PARTS), page!("strength-and-heat.md", PARTS), page!("air-and-water.md", PARTS), page!("machine-parts.md", PARTS), page!("drawings.md", PARTS), page!("pictures-and-videos.md", PARTS), page!("videos-from-a-script.md", PARTS), page!("files.md", PARTS), page!("showing.md", PARTS),
    page!("keys.md", LOOK_UP), page!("without-a-mouse.md", LOOK_UP), page!("settings.md", LOOK_UP), page!("3d-mouse-and-touch.md", LOOK_UP), page!("trouble.md", LOOK_UP),
];

/// Which one is open, and those before it.
#[derive(Default)]
pub struct Manual { now: &'static str, back: Vec<&'static str> }

#[derive(Clone, Debug, PartialEq)]
enum Block { Head(u8, String), Words(String), Item(Option<String>, String), Note(String), Code(String), Table(Vec<Vec<String>>) }

/// The part of Markdown that the guides use. Pictures are left out: what they show is right behind this window.
fn blocks(text: &str) -> Vec<Block> {
    let mut out: Vec<Block> = vec![];
    let mut open = false;
    let mut code: Option<String> = None;
    let mut away = false;
    for l in text.lines() {
        if let Some(c) = &mut code { if l.trim_start().starts_with("```") { out.push(Block::Code(c.trim_end().to_string())); code = None; } else { c.push_str(l); c.push('\n'); } continue; }
        let s = l.trim();
        if s.starts_with("```") { code = Some(String::new()); open = false; continue; }
        // what only makes sense on the web, such as how to open these guides in the window
        if s == "<!-- web -->" { away = true; }
        if s == "<!-- window -->" { away = false; }
        if away { open = false; continue; }
        if s.is_empty() || s.starts_with("![") || s.starts_with("<!--") { open = false; continue; }
        if let Some(h) = s.strip_prefix("### ") { out.push(Block::Head(3, h.into())); open = false; continue; }
        if let Some(h) = s.strip_prefix("## ") { out.push(Block::Head(2, h.into())); open = false; continue; }
        if s.starts_with("# ") { open = false; continue; }
        if s.starts_with('|') {
            let cells: Vec<String> = s.trim_matches('|').split('|').map(|c| c.trim().to_string()).collect();
            if cells.iter().all(|c| !c.is_empty() && c.chars().all(|c| matches!(c, '-' | ':' | ' '))) { continue; }
            if open && let Some(Block::Table(t)) = out.last_mut() { t.push(cells); } else { out.push(Block::Table(vec![cells])); open = true; }
            continue;
        }
        if let Some(q) = s.strip_prefix('>') {
            let q = q.trim();
            if q.starts_with("[!") { continue; }
            if open && let Some(Block::Note(n)) = out.last_mut() { n.push(' '); n.push_str(q); } else { out.push(Block::Note(q.into())); open = true; }
            continue;
        }
        if let Some(i) = s.strip_prefix("- ") { out.push(Block::Item(None, i.into())); open = true; continue; }
        if let Some((n, i)) = s.split_once(". ") && !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()) { out.push(Block::Item(Some(n.into()), i.into())); open = true; continue; }
        // what goes on in the next line of the file belongs to the same words
        match out.last_mut() { Some(Block::Words(w) | Block::Item(_, w)) if open => { w.push(' '); w.push_str(s); } _ => { out.push(Block::Words(s.into())); open = true; } }
    }
    out
}

#[derive(Clone, Debug, PartialEq)]
enum Bit { Plain(String), Strong(String), Key(String), Link(String, String) }
fn bits(s: &str) -> Vec<Bit> {
    let (mut out, mut plain, mut rest) = (vec![], String::new(), s);
    while !rest.is_empty() {
        let cut = |a: &str, b: &str| rest.strip_prefix(a).and_then(|r| r.split_once(b)).filter(|q| !q.0.is_empty());
        let (bit, more) = if let Some((w, r)) = cut("**", "**") {
            match bits(w).as_slice() { [Bit::Link(n, to)] => (Bit::Link(n.clone(), to.clone()), r), _ => (Bit::Strong(w.replace('`', "")), r) }
        } else if let Some((w, r)) = cut("`", "`") { (Bit::Key(w.into()), r) }
        else if let Some((w, r)) = cut("*", "*").filter(|q| !q.0.starts_with(' ')) { (Bit::Strong(w.into()), r) }
        else if let Some((w, r)) = cut("[", "](") && let Some((to, r)) = r.split_once(')') { (Bit::Link(w.replace("**", ""), to.into()), r) }
        else { let c = rest.chars().next().unwrap_or(' '); plain.push(c); rest = &rest[c.len_utf8()..]; continue; };
        if !plain.is_empty() { out.push(Bit::Plain(std::mem::take(&mut plain))); }
        out.push(bit);
        rest = more;
    }
    if !plain.is_empty() { out.push(Bit::Plain(plain)); }
    out
}

/// Where a link of a guide leads: to another guide, or out to the web.
#[derive(Clone, Copy, Debug, PartialEq)]
enum To<'a> { Page(&'static str), Web(&'a str), /** Further down on the same page. */ Here }
fn leads<'a>(all: &[Page], from: &str, to: &'a str) -> Option<To<'a>> {
    let path = to.split('#').next().unwrap_or(to);
    if path.is_empty() { return Some(To::Here); }
    let name = path.rsplit('/').next().unwrap_or(path);
    let dir = if path.contains("ecad/docs/guide/") { "boards/" } else if path.contains("cad/docs/guide/") { "parts/" } else if path.contains("://") { return Some(To::Web(to)); } else { from.rsplit_once('/').map_or("", |d| &from[..=d.0.len()]) };
    let id = format!("{dir}{name}");
    all.iter().find(|p| p.id == id).map(|p| To::Page(p.id)).or(path.contains("://").then_some(To::Web(to)))
}

/// The page that explains this tool: where its row in the list of all tools leads.
fn page_of(tool: &str) -> &'static str {
    if crate::table::of_frames(tool) { return "parts/frames.md"; }
    if crate::table::of_wood(tool) { return "parts/wood.md"; }
    let Some(tool) = crate::table::TOOLS.iter().find(|q| q.id == tool).map(|q| q.name.clone()) else { return "parts/tools.md" };
    let Some(list) = OWN.iter().find(|p| p.id == "parts/tools.md") else { return "parts/tools.md" };
    let row = list.text.lines().find(|l| l.starts_with(&format!("| **{}** |", tool.english())));
    let to = row.and_then(|r| r.rsplit_once("](")).and_then(|r| r.1.split([')', '#']).next());
    to.and_then(|to| OWN.iter().find(|p| p.id.strip_prefix("parts/") == Some(to))).map_or("parts/tools.md", |p| p.id)
}

impl App {
    pub fn guides(&self) -> Vec<Page> {
        let mut l = self.guests.maker.as_ref().map_or_else(Vec::new, |m| m.guides());
        l.extend(OWN);
        GROUPS.iter().flat_map(|g| l.iter().filter(move |p| p.group == *g).copied()).collect()
    }
    /// Those of the half that shows, and what is about the window itself. A link in one of them may still lead to one of the other half.
    pub fn guides_here(&self) -> Vec<Page> { self.guides().into_iter().filter(|p| ["parts/settings.md", "parts/3d-mouse-and-touch.md", "parts/trouble.md"].contains(&p.id) || !(p.id.starts_with("parts/") && !self.has_parts() || p.id.starts_with("boards/") && !self.has_boards())).collect() }
    /// The guide for what is being done just now.
    pub fn open_manual(&mut self) {
        let id = if self.shaping().is_some() { "parts/forms.md" } else if self.laid().is_some() || self.tool().is_some_and(|t| t.id == "plate" || crate::table::of_metal(t.id)) { "parts/sheet-metal.md" } else if self.differs().is_some() { "parts/compare.md" } else if self.nests().is_some() { "parts/cutting-sheets.md" } else if self.cuts.is_some() || self.tool().is_some_and(|t| crate::table::of_frames(t.id)) { "parts/frames.md" } else if self.prints().is_some() { "parts/printing.md" } else if self.mills().is_some() { "parts/milling.md" } else if let Some(t) = self.trial_doc() { if t.asks == app_doc::trial::Asks::Flow { "parts/air-and-water.md" } else { "parts/strength-and-heat.md" } } else if self.cloths().is_some() { "parts/patterns.md" } else if self.makes().is_some() { "parts/can-it-be-made.md" } else if self.paper.is_some() { "parts/drawings.md" } else if self.page().is_some() { "parts/pictures-and-videos.md" } else if self.guests.here().is_some() { "boards/first-board.md" } else if self.session().is_some() { "parts/sketches.md" }
            else if self.tool().is_some_and(|t| t.id == "case") { "parts/case.md" } else if self.tool().is_some_and(|t| t.id == "mould") { "parts/moulds.md" } else if let Some(t) = self.tool() { page_of(t.id) } else if self.asm().is_some_and(|a| a.mach.page.is_some()) { "parts/machine-parts.md" } else if self.asm().is_some() { "parts/assemblies.md" } else if self.as_script() { "parts/partscript.md" } else if self.here.is_some() { "parts/first-part.md" } else { "README.md" };
        self.open_guide(id);
    }
    /// Without one of this name the first of the list opens.
    pub fn open_guide(&mut self, id: &str) {
        let all = self.guides();
        let Some(p) = all.iter().find(|p| p.id == id).or(all.first()) else { return };
        if matches!(self.sheet, Some(Sheet::Guide)) { if self.manual.now != p.id { self.manual.back.push(self.manual.now); } } else { self.manual.back.clear(); }
        self.manual.now = p.id;
        (self.menu, self.ring, self.sheet, self.dirty) = (None, None, Some(Sheet::Guide), true);
    }
    fn guide_back(&mut self) { if let Some(p) = self.manual.back.pop() { self.manual.now = p; self.dirty = true; } }
    #[cfg(test)]
    pub fn guide_now(&self) -> &'static str { self.manual.now }
}

/// What a click on a link does. None for what leads nowhere.
fn go(all: &[Page], from: &str, to: &str) -> Option<Act> {
    match leads(all, from, to)? {
        To::Page(id) => Some(act(move |a| a.open_guide(id))),
        To::Web(w) => { let w = w.to_string(); Some(act(move |a| a.open_page(&w))) }
        To::Here => None,
    }
}

pub fn sheet(v: &V<'_>) -> Vec<El> {
    let (a, t) = (v.a, v.t);
    let all = a.guides();
    let Some(now) = all.iter().find(|p| p.id == a.manual.now) else { return vec![] };
    let narrow = a.size.x < 760.0;
    let here = a.guides_here();
    let mut nav = col().id("guides").scroll().w(232.0).shrink(0.0).pads(0.0, 8.0, 14.0, 14.0).gap(1.0);
    for g in GROUPS {
        let mut l = here.iter().filter(|p| p.group == g).peekable();
        if l.peek().is_none() { continue; }
        nav = nav.kid(row().h(30.0).shrink(0.0).pad(10.0, 0.0).margin(4.0, 0.0, 0.0, 0.0).kid(line(Said::known(g), size(14.0).weight(600), t.ink2)));
        for p in l {
            let (on, id) = (p.id == now.id, p.id);
            let e = row().id(("guide", id)).min_h(31.0).shrink(0.0).pad(10.0, 3.0).round(R2).cursor(Cursor::Hand).click(act(move |a| a.open_guide(id))).kid(para(p.title(), if on { mid() } else { body() }, t.ink).grow(1.0));
            nav = nav.kid(if on { e.sits(t) } else { e.hover(t.hover).press(t.press) });
        }
    }
    let words = |s: &str, ty: Type, ink: Color| -> El {
        let l = bits(s);
        let one = l.iter().filter(|b| matches!(b, Bit::Link(..))).count() < 2;
        let says = rich(l.iter().map(|b| match b { Bit::Plain(s) => span(s.as_str(), ty).color(ink), Bit::Strong(s) => span(s.as_str(), ty.weight(600)).color(t.ink), Bit::Key(s) => span(s.as_str(), Type::code(ty.size - 0.5)).color(t.ink), Bit::Link(s, _) if one => span(s.as_str(), ty.weight(500)).color(t.blue_ink).under(t.blue_line), Bit::Link(s, _) => span(s.as_str(), ty.weight(500)).color(t.ink) }).collect()).wrap();
        let ways: Vec<(&String, Act)> = l.iter().filter_map(|b| match b { Bit::Link(s, to) => Some((s, go(&all, now.id, to)?)), _ => None }).collect();
        match &ways[..] {
            [] => says,
            // one link: all of the words take the click
            [(_, does)] => says.cursor(Cursor::Hand).round(3.0).click(does.clone()),
            _ => col().gap(6.0).kid(says).kid(row().wrap().gap(5.0).kids(ways.iter().map(|(s, does)| chip(t, None, s, does.clone())))),
        }
    };
    let mut e = col().id(("guide-text", now.id)).scroll().grow(1.0).pads(2.0, 28.0, 28.0, if narrow { 24.0 } else { 14.0 }).gap(8.0);
    for b in blocks(now.text) {
        e = e.kid(match b {
            Block::Head(2, s) => text_of(&s, size(17.0).weight(600), t.ink).margin(12.0, 0.0, 0.0, 0.0),
            Block::Head(_, s) => text_of(&s, bold(), t.ink).margin(6.0, 0.0, 0.0, 0.0),
            Block::Words(s) => words(&s, body(), t.ink2),
            Block::Item(n, s) => row().align(Put::Start).gap(8.0).pads(0.0, 0.0, 0.0, 4.0).kid(line(n.clone().unwrap_or_else(|| "•".into()), mid().even(), if n.is_some() { t.blue_ink } else { t.ink3 }).w(if n.is_some() { 18.0 } else { 10.0 }).shrink(0.0)).kid(words(&s, body(), t.ink2).grow(1.0)),
            Block::Note(s) => col().pad(12.0, 9.0).round(R2).fill(t.amber_soft).kid(words(&s, size(14.0), t.ink)),
            Block::Code(s) => { let c = s.clone(); row().align(Put::Start).pad(12.0, 9.0).round(R2).fill(t.well).kid(col().grow(1.0).kids(s.lines().map(|l| para(if l.is_empty() { " " } else { l }, Type::code(13.0), t.ink)))).kid(ib_small(t, "copy", false, act(move |a| { a.clip = Some(c.clone()); a.tell(say!("Copied"), None); })).tip(say!("Copy"), "", "")) }
            Block::Table(l) => table(t, l, &words),
        });
    }
    let back = (!a.manual.back.is_empty()).then(|| row().pads(0.0, 24.0, 8.0, if narrow { 20.0 } else { 10.0 }).kid(btn(t, Some("left"), say!("Back"), Look::Quiet, act(App::guide_back))));
    let side = col().grow(1.0).maybe(back).kid(e);
    let high = (a.size.y - 150.0).clamp(240.0, 720.0);
    over(v, 980.0, now.title(), if narrow { side.h(high) } else { row().h(high).align(Put::Fill).kid(nav).kid(side) })
}
fn text_of(s: &str, ty: Type, c: Color) -> El { para(s.replace(['`', '*'], ""), ty, c) }

fn table(t: T, l: Vec<Vec<String>>, words: &dyn Fn(&str, Type, Color) -> El) -> El {
    let mut e = col();
    // a first line without words only makes the table one for GitHub
    let named = l.first().is_some_and(|h| h.iter().any(|c| !c.is_empty()));
    let n = l.iter().map(Vec::len).max().unwrap_or(1);
    // the first column is as wide as its words need, at most two fifths
    let wide = l.iter().filter_map(|r| r.first()).map(|c| c.chars().filter(|c| !matches!(c, '*' | '`')).count()).max().unwrap_or(0);
    let first = (wide as f32 * 7.6 + 14.0).clamp(90.0, if n > 2 { 190.0 } else { 260.0 });
    for (i, r) in l.into_iter().enumerate() {
        if i == 0 && !named { continue; }
        let head = i == 0;
        e = e.kid(row().align(Put::Start).gap(14.0).pads(7.0, 0.0, 7.0, 0.0).line_top(if i <= !named as usize { Color::NONE } else { t.line2 }).kids(r.iter().enumerate().map(|(k, c)| {
            let w = if head { text_of(c, size(14.0).weight(600), t.ink2) } else { words(c, body(), if k == 0 { t.ink } else { t.ink2 }) };
            if k == 0 { w.w(first).shrink(0.0) } else { w.even() }
        })));
    }
    e
}

/// The entry on the page with all projects.
pub fn entry(t: T) -> El { row().id(key("guides-open")).h(34.0).pad(10.0, 0.0).gap(10.0).round(R2).cursor(Cursor::Hand).hover(t.hover).press(t.press).click(act(|a| a.open_guide("README.md"))).kid(app_ui::el::icon("book", 20.0).ink(t.ink2)).kid(line(say!("Guides"), body(), t.ink).grow(1.0)).tip(say!("Guides"), "F1", say!("Every function, step by step")) }

/// Whether all links of these guides lead somewhere, for tests: what is wrong with them.
pub fn faults(all: &[Page]) -> Vec<Said> {
    let mut out = vec![];
    for p in all {
        if p.title() == p.id { out.push(say!("{} has no title", p.id)); }
        if !GROUPS.contains(&p.group) { out.push(say!("{} stands in no group", p.id)); }
        let mut look = |s: &str| for b in bits(s) { if let Bit::Link(_, to) = b && leads(all, p.id, &to).is_none() { out.push(Said::from(format!("{}: {to}", p.id))); } };
        for b in blocks(p.text) { match b { Block::Table(l) => l.iter().flatten().for_each(|c| look(c)), Block::Words(s) | Block::Item(_, s) | Block::Note(s) => look(&s), Block::Head(..) | Block::Code(_) => {} } }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_link_of_the_guides_leads_somewhere() { assert_eq!(faults(OWN), Vec::<String>::new()); }
    #[test]
    fn the_words_are_taken_apart() {
        let l = blocks("# T\n\n1. Click **Save**\n   and wait.\n2. Done\n\nOne\ntwo.\n\n| | |\n| --- | --- |\n| `A` | [b](c.md) |\n\n> Take care\n\n```sh\na\n\nb\n```\n![x](y.png)\n<!-- web -->\nOnly there.\n<!-- window -->\n");
        assert_eq!(l, vec![Block::Item(Some("1".into()), "Click **Save** and wait.".into()), Block::Item(Some("2".into()), "Done".into()), Block::Words("One two.".into()), Block::Table(vec![vec!["".into(), "".into()], vec!["`A`".into(), "[b](c.md)".into()]]), Block::Note("Take care".into()), Block::Code("a\n\nb".into())]);
        assert_eq!(bits("a **b** `c` [d](e) 2 * 3"), vec![Bit::Plain("a ".into()), Bit::Strong("b".into()), Bit::Plain(" ".into()), Bit::Key("c".into()), Bit::Plain(" ".into()), Bit::Link("d".into(), "e".into()), Bit::Plain(" 2 * 3".into())]);
    }
    /// What stands in bold is the name of a button, unless it ends like a sentence. All of them have to be in the program.
    #[test]
    fn every_button_of_the_guides_is_there() {
        fn read(d: &std::path::Path, all: &mut String) {
            for f in std::fs::read_dir(d).unwrap().map(|f| f.unwrap().path()) {
                if f.is_dir() { read(&f, all); } else if f.extension().is_some_and(|e| e == "rs") && !f.ends_with("manual.rs") { all.push_str(&std::fs::read_to_string(&f).unwrap()); }
            }
        }
        let mut code = String::new();
        read(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut code);
        // the names of numbers stand with the steps
        read(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../app-doc/src"), &mut code);
        // what a hook does is worked out and named by the engine, and the test prints by what makes them
        for c in ["app-engine", "app-print"] { read(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join(c).join("src"), &mut code); }
        let own = |s: &str| code.contains(&format!("\"{s}")) || code.contains(&format!("{s}\"")) || app_picture::looks::KINDS.iter().any(|k| k.name == s);
        let mut lost = vec![];
        for p in OWN {
            let mut look = |s: &str| for b in bits(s) { if let Bit::Strong(w) = b && !["</>", "How long it takes"].contains(&w.as_str()) && !w.ends_with(['.', ':', '?', ',']) && !own(&w) { lost.push(format!("{}: {w}", p.id)); } };
            for b in blocks(p.text) { match b { Block::Table(l) => l.iter().flatten().for_each(|c| look(c)), Block::Words(s) | Block::Item(_, s) | Block::Note(s) => look(&s), Block::Head(..) | Block::Code(_) => {} } }
        }
        assert_eq!(lost, Vec::<String>::new());
    }
    /// Every tool stands in its guide, with the key that it has.
    #[test]
    fn every_tool_has_its_place_and_its_key() {
        let of = |file: &str| OWN.iter().find(|p| p.id == file).unwrap().text;
        let tools = crate::table::TOOLS.iter().map(|q| ("parts/tools.md", q.name.clone(), q.key));
        let draws = crate::sketch::DRAW.iter().map(|p| ("parts/sketches.md", p.name.clone(), p.key));
        let forms = crate::form::tools::FORM.iter().map(|q| ("parts/forms.md", q.name.clone(), q.key));
        let mut lost = vec![];
        for (file, name, key) in tools.chain(draws).chain(forms) {
            let name = format!("**{}**", name.english());
            let row = of(file).lines().find(|l| l.starts_with(&format!("| {name} |")));
            let is_right = match row {
                Some(r) => { let said = r.split('|').nth(2).unwrap_or("").trim().trim_matches('`'); said == key }
                // Those without a key may stand in a sentence.
                None => key.is_empty() && of(file).contains(&name),
            };
            if !is_right { lost.push(format!("{file}: {name} {key}")); }
        }
        assert_eq!(lost, Vec::<String>::new());
    }
    #[test]
    fn a_guide_opens_from_everywhere() {
        let mut d = crate::walk::Desk::new("guides");
        d.go("key F1");
        assert!(d.says("Your first part") && d.says("How to build anything"), "F1 shows no guides");
        d.go("click Draw anything in a sketch; click All tools for parts");
        assert_eq!(d.app().guide_now(), "parts/tools.md");
        d.go("click Back");
        assert_eq!(d.app().guide_now(), "parts/sketches.md");
        d.go("key F1");
        assert!(!d.says("How to build anything"), "F1 does not put them away");
        // the one that fits what is being done
        let mut d = crate::walk::Desk::sketch("guides2");
        d.go("key F1");
        assert_eq!(d.app().guide_now(), "parts/sketches.md");
        d.go("key Esc; key Ctrl K; type user guide sketches; key Enter");
        assert_eq!(d.app().guide_now(), "parts/sketches.md");
        // nothing is cut off in any of them
        for p in OWN { d.s.f.app.open_guide(p.id); d.go("wait 100"); assert_eq!(d.s.cut(), Vec::<String>::new(), "{}", p.id); }
    }
    #[test]
    fn links_lead_from_one_program_to_the_other() {
        let all = [Page { id: "boards/keys.md", group: START, text: "# K" }, Page { id: "parts/case.md", group: START, text: "# C" }, Page { id: "install.md", group: START, text: "# I" }];
        assert_eq!(leads(&all, "parts/case.md", "https://github.com/falkonda/falkonda/blob/main/ecad/docs/guide/keys.md"), Some(To::Page("boards/keys.md")));
        assert_eq!(leads(&all, "README.md", "../../cad/docs/guide/case.md#lid"), Some(To::Page("parts/case.md")));
        assert_eq!((leads(&all, "README.md", "install.md"), leads(&all, "boards/keys.md", "install.md"), leads(&all, "install.md", "#a")), (Some(To::Page("install.md")), None, Some(To::Here)));
        assert_eq!(leads(&all, "install.md", "https://rustup.rs"), Some(To::Web("https://rustup.rs")));
    }
}
