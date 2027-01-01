//! One search for everything: parts, nets, layers and commands.

use ecad_say::{Language, Said, Say, say};
use crate::app::{App, Command};
use crate::document::{Document, Goal, Target};
use crate::origin::{Origin, Word};
use crate::pages::Pages;
use ecad_board::NetId;
use ecad_guide::lessons;
use ecad_scene::Surface;
use ecad_schematic::{Item, unescape};
use std::sync::Arc;

const MOST: usize = 60;
/// What is offered first while nothing is typed: the way from the first part to the files.
const FIRST: [Command; 11] = [
    Command::Part,
    Command::Wire,
    Command::Arrange,
    Command::Route,
    Command::Track,
    Command::Whole,
    Command::Check,
    Command::Live,
    Command::Space,
    Command::Make,
    Command::Print,
];

#[derive(Clone, PartialEq, Debug)]
pub enum Action {
    Run(Command),
    Select(Goal),
    Layer(Surface),
    /// For the other half of the project: goes there first.
    There(Command),
    /// A sheet of the schematic, also from the board.
    Sheet(usize),
    /// Opens a lesson.
    Read(&'static str),
}

#[derive(Clone, PartialEq, Debug)]
pub struct Entry {
    pub kind: Said,
    pub title: Said,
    /// What another tool calls it, or its English name, if that was searched for.
    pub also: Said,
    pub note: Said,
    pub action: Action,
}

/// How the commands are called and which keys they have for the one who searches.
pub struct Names {
    pub origin: Origin,
    pub keys: Vec<(Command, &'static str)>,
    /// Tools are found by their name in it, and by the English one too, as guides and forums use that.
    pub language: Arc<Language>,
}

impl Names {
    /// Fills in the keys of commands, which stand in a text of a lesson as `{Wire}`, and says it in the language of the window.
    pub fn with_keys(&self, said: &str) -> String {
        let of = |name: &str| {
            let all = self.keys.iter();
            all.filter(|(c, _)| format!("{c:?}") == name).map(|k| k.1).find(|k| !k.is_empty())
        };
        let mut whole = String::new();
        let said = ecad_say::Word(said);
        let said = said.shown(&self.language);
        let mut rest = &*said;
        while let Some((before, after)) = rest.split_once('{') {
            let Some((name, after)) = after.split_once('}') else { break };
            whole += before;
            // Everything can be found by its name.
            whole += of(name).or(of("Search")).unwrap_or_default();
            rest = after;
        }
        whole + rest
    }
}

impl App {
    pub fn names(&self) -> Names {
        let keys = Command::ALL.iter().map(|&c| (c, self.keys_for(c))).collect();
        Names { origin: self.origin(), keys, language: self.ui.language.clone() }
    }
}

/// The entries that fit `query`, the best first. `other` is the other half of the project.
pub fn find(
    doc: Option<&Document>,
    other: Option<&Document>,
    names: &Names,
    query: &str,
) -> Vec<Entry> {
    let query = query.trim().to_lowercase();
    let mut found: Vec<(i32, Entry)> = Vec::new();
    let is_command = |e: &Entry| matches!(e.action, Action::Run(_) | Action::There(_));
    // Whole sentences, such as "make this track wider".
    let mut by_words = Vec::new();
    for &(c, keys) in &names.keys {
        let is_here = c.fits(doc);
        let place = match doc.map(Document::is_schematic) {
            _ if is_here => Said::default(),
            Some(true) if c.is_for_board() => say!("On the board"),
            Some(false) if c.is_for_schematic() => say!("In the schematic"),
            _ => continue,
        };
        if query.is_empty() && (!is_here || c == Command::Search) {
            continue;
        }
        let title = Said::known(c.title(doc));
        let own = if query.is_empty() { Some(0) } else { score(&query, title.english()).max(score(&query, &title.shown(&names.language))) };
        let usual = names.language.usual(c.name()).iter().filter(|_| !query.is_empty());
        let usual = usual.filter_map(|w| Some((score(&query, w)? - 60, w.clone()))).max_by_key(|w| w.0);
        let word = other_word(&query, c, names.origin).into_iter().chain(usual).max_by_key(|w| w.0);
        let word = word.filter(|(s, _)| own.is_none_or(|o| o < *s));
        let score = word.as_ref().map(|w| w.0).or(own);
        let word = word.map_or(Said::default(), |w| Said::name(w.1));
        let also = Said::join([word, place], "  ");
        let action = if is_here { Action::Run(c) } else { Action::There(c) };
        let entry = Entry { kind: say!("Command"), title, also, note: Said::name(keys), action };
        match score {
            // Its whole name was typed, so it is meant, wherever it works.
            Some(score) if !is_here && own == Some(1000) => found.push((score - 30, entry)),
            Some(score) => found.push((if is_here { score } else { score - 200 }, entry)),
            None => by_words.push((c, is_here, entry)),
        }
    }
    // Several words can mean another tool too, not only the one that has them in this order. It comes after.
    if query.contains(char::is_whitespace) || !query.is_empty() && !found.iter().any(|f| is_command(&f.1)) {
        let fits = sentence(&query, &by_words.iter().map(|w| w.0).collect::<Vec<_>>(), &names.language);
        for ((_, is_here, entry), fit) in by_words.into_iter().zip(fits) {
            if fit > 0 {
                found.push((fit - if is_here { 1000 } else { 1010 }, entry));
            }
        }
    }
    for lesson in lessons().iter().filter(|_| doc.is_some() && !query.is_empty()) {
        let title = Said::known(lesson.title.clone());
        let in_its_words = score(&query, &title.shown(&names.language).to_lowercase());
        if let Some(score) = score(&query, &lesson.title).max(score(&query, lesson.id)).max(in_its_words) {
            found.push((
                // Whoever types what they want to do gets that first, and then what there is to read.
                score - 450,
                Entry {
                    kind: say!("Learn"),
                    title,
                    also: Said::default(),
                    note: Said::default(),
                    action: Action::Read(lesson.id),
                },
            ));
        }
    }
    if let Some(doc) = doc.filter(|_| !query.is_empty()) {
        if let Some(pages) = &doc.pages {
            on_pages(doc, pages, &query, &mut found);
        }
        // From the board one gets to a sheet too.
        if let Some(pages) = doc.pages.as_ref().or(other.and_then(|o| o.pages.as_ref())) {
            sheets(pages, &query, &mut found);
        }
        for (i, f) in doc.board.footprints.iter().enumerate() {
            let own = score(&query, f.reference());
            let value = score(&query, f.value()).map(|s| s - 400);
            let name = score(&query, &f.lib_id).map(|s| s - 600);
            if let Some(score) = own.max(value).max(name).filter(|_| !f.reference().is_empty()) {
                let entry = Entry {
                    kind: say!("Part"),
                    title: Said::name(f.reference().to_owned()),
                    also: Said::default(),
                    note: Said::name(f.value().to_owned()),
                    action: Action::Select(Goal::Here(Target::Part(i as u32))),
                };
                found.push((score, entry));
            }
        }
        for i in 1..doc.board.nets.len() as u32 {
            let net = NetId(i);
            let name = doc.net_name(net);
            // Such a pad is found by its part.
            if name.starts_with("unconnected-(") {
                continue;
            }
            if let Some(score) = net_score(&query, name).filter(|_| !doc.net_items(net).is_empty())
            {
                let pads = doc
                    .net_items(net)
                    .iter()
                    .filter(|&&i| matches!(doc.item(i).source, ecad_scene::Source::Pad { .. }));
                let entry = Entry {
                    kind: say!("Net"),
                    title: doc.net_shown(net),
                    also: Said::default(),
                    note: match pads.count() {
                        1 => say!("1 pad"),
                        n => say!("{n} pads"),
                    },
                    action: Action::Select(Goal::Here(Target::Net(net))),
                };
                found.push((score, entry));
            }
        }
        for r in &doc.layers {
            // Under both names, as in the list of layers.
            let title = r.title();
            if let Some(score) = score(&query, title.english()).max(score(&query, &r.name)) {
                let also = if title == r.name { Said::default() } else { Said::name(r.name.clone()) };
                let (note, action) = (Said::default(), Action::Layer(r.surface));
                found.push((score, Entry { kind: say!("Layer"), title, also, note, action }));
            }
        }
    }
    if !query.is_empty() {
        found.sort_by(|(a, x), (b, y)| {
            b.cmp(a)
                .then_with(|| x.title.english().len().cmp(&y.title.english().len()))
                .then_with(|| x.title.cmp(&y.title))
        });
    }
    if query.is_empty() {
        // What most people come for, then what else works on the design, then files and settings.
        found.sort_by_key(|(_, e)| match e.action {
            Action::Run(c) if FIRST.contains(&c) => FIRST.iter().position(|f| *f == c),
            Action::Run(c) if c.is_for_board() || c.is_for_schematic() => Some(FIRST.len()),
            _ => Some(FIRST.len() + 1),
        });
    }
    found.truncate(MOST);
    found.into_iter().map(|(_, e)| e).collect()
}

/// Words that say nothing about what somebody wants.
const EMPTY: &str = " a an the this that these those it its is are be am do does did i me my we our you to of in on at for \
    from with and or by as so than then there here how what which where can could will would should want need please get \
    got have has some any all let make put give go one ";

/// The start of a word that its other forms share: track, tracks, tracking.
fn stem(word: &str) -> &str {
    let ends = ["ing", "ed", "er", "es", "s", "e"];
    let cut = ends.iter().find_map(|e| word.strip_suffix(e)).filter(|w| w.chars().count() >= 3);
    cut.unwrap_or(word)
}

/// How well each command fits the words of a sentence, when it fits none as a whole. A word that few commands
/// have says more, and so does one in a name than one in its line of help.
fn sentence(query: &str, commands: &[Command], language: &Language) -> Vec<i32> {
    let split = |t: &str| -> Vec<String> {
        let words = t.split(|c: char| !c.is_alphanumeric() && c != '+' && c != '-').filter(|w| !w.is_empty());
        words.map(|w| stem(&w.to_lowercase()).to_owned()).collect()
    };
    let asked = query.split(|c: char| !c.is_alphanumeric() && c != '+' && c != '-');
    let asked: Vec<&str> = asked.filter(|w| w.chars().count() > 1 && !EMPTY.contains(&format!(" {w} "))).map(stem).collect();
    let bags: Vec<[Vec<String>; 3]> = commands
        .iter()
        .map(|c| {
            let words = Word::all().filter(|w| w.command == *c && w.is_common());
            let usual = language.usual(c.name()).iter().flat_map(|w| split(w));
            let both = |t: &'static str| {
                let own = if language.is_english() { Vec::new() } else { split(&Said::known(t).shown(language)) };
                [split(t), own].concat()
            };
            [both(c.name()), words.flat_map(|w| split(w.word)).chain(usual).collect(), both(c.says())]
        })
        .collect();
    let mut fits = vec![0; commands.len()];
    for word in asked {
        let worth = |bag: &[Vec<String>; 3]| match bag.each_ref().map(|b| b.iter().any(|w| w == word)) {
            [true, ..] => 4,
            [_, true, _] => 3,
            [_, _, true] => 1,
            _ => 0,
        };
        let each: Vec<i32> = bags.iter().map(worth).collect();
        let having = each.iter().filter(|w| **w > 0).count() as i32;
        for (fit, w) in fits.iter_mut().zip(each) {
            *fit += w * 60 / (having + 3);
        }
    }
    fits
}

/// What people or another tool call a command, if it fits the query. The words of the tool that
/// one comes from count more.
fn other_word(query: &str, command: Command, origin: Origin) -> Option<(i32, String)> {
    if query.is_empty() {
        return None;
    }
    let words = Word::all().filter(|w| w.command == command);
    let scored = words.filter_map(|w| {
        let less = match w.is_from(origin) {
            // Their word for it, also where something else has that name here.
            true => -10,
            false if w.is_common() => 60,
            false => 250,
        };
        Some((score(query, w.word)? - less, w))
    });
    scored.max_by_key(|s| s.0).map(|(score, w)| (score, w.told(origin)))
}

/// Parts and nets of a whole schematic.
fn on_pages(doc: &Document, pages: &Pages, query: &str, found: &mut Vec<(i32, Entry)>) {
    let design = &pages.design;
    let several = design.sheets.len() > 1;
    let sheet = |i: usize| if several { pages.sheet_name(i) } else { "" };
    for p in &design.parts {
        // Power symbols have a reference that nobody sees.
        if p.reference.starts_with('#') {
            continue;
        }
        let symbol = design.symbol(p);
        let title = design.reference_with_unit(p);
        let value = unescape(&p.value);
        let other = score(query, &value).map(|s| s - 400);
        let name = score(query, &symbol.lib_id).map(|s| s - 600);
        if let Some(score) = score(query, &title).max(other).max(name) {
            let note = format!("{value}  {}", sheet(p.sheet)).trim().to_owned();
            let action = Action::Select(pages.part_goal(p));
            let also = Said::default();
            found.push((score, Entry { kind: say!("Part"), title: Said::name(title), also, note: Said::name(note), action }));
        }
    }
    for (i, net) in (1..).zip(&pages.nets.all) {
        let name = doc.net_name(NetId(i));
        if name.starts_with("unconnected-(") {
            continue;
        }
        if let Some(score) = net_score(query, name) {
            let pins = net.items.iter().filter(|(_, i)| {
                matches!(*i, Item::Pin { part, .. }
                    if !design.parts[part as usize].reference.starts_with('#'))
            });
            let entry = Entry {
                kind: if net.members.is_empty() { say!("Net") } else { say!("Bus") },
                title: doc.net_shown(NetId(i)),
                also: Said::default(),
                note: match (pins.count(), net.members.len()) {
                    (_, n) if n > 0 => say!("{n} nets"),
                    (1, _) => say!("1 pin"),
                    (n, _) => say!("{n} pins"),
                },
                action: Action::Select(Goal::Here(Target::Net(NetId(i)))),
            };
            found.push((score, entry));
        }
    }
}

fn sheets(pages: &Pages, query: &str, found: &mut Vec<(i32, Entry)>) {
    let design = &pages.design;
    let several = design.sheets.len() > 1;
    for (i, s) in design.sheets.iter().enumerate().filter(|_| several) {
        let name = crate::pages::sheet_name(design, i);
        // KiCad calls the first one "Root".
        if let Some(score) = score(query, name).max(score(query, &s.own_name)) {
            let entry = Entry {
                kind: say!("Sheet"),
                title: Said::name(name.to_owned()),
                also: Said::default(),
                note: say!("page {}", s.number),
                action: Action::Sheet(i),
            };
            found.push((score, entry));
        }
    }
}

/// The last part of a net's path is what people call it.
fn net_score(query: &str, name: &str) -> Option<i32> {
    let short = name.rsplit('/').next().unwrap_or(name);
    let score = score(query, short).max(score(query, name).map(|s| s - 50));
    // Names that nobody gave come after all others.
    score.map(|s| if short.starts_with("Net-(") { s - 600 } else { s })
}

/// How well `text` fits a query in lower case. Higher is better.
fn score(query: &str, text: &str) -> Option<i32> {
    let text = text.to_lowercase();
    let at = text.find(query)?;
    let rest = (text.len() - query.len()).min(90) as i32;
    let starts_word = text[..at].chars().next_back().is_none_or(|c| !c.is_alphanumeric());
    Some(match (at, rest) {
        (0, 0) => 1000,
        (0, _) => 800 - rest,
        _ if starts_word => 600 - rest,
        _ => 300 - rest,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn better_matches_score_higher() {
        let s = |t| score("r1", t);
        assert!(s("R1") > s("R10") && s("R10") > s("R100"));
        assert!(s("R100") > s("NET R1") && s("NET R1") > s("AR1"));
        assert_eq!(s("C1"), None);
    }
}
