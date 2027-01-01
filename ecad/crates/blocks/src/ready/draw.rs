//! Draws a ready block on a page of its own.

use ecad_say::{Said, word};
use crate::Refusal;
use crate::draw::label;
use ecad_edit::values::quoted;
use ecad_edit::{EditError, new_id};
use ecad_geom::{Pt, format_mm, pt};
use ecad_library::{Libraries, Places};
use ecad_schematic::{Design, EditAll, Page, Renumber, Shape};
use ecad_sexpr::{Doc, NodeId};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Steps of 1.27 mm, from the frame at the upper left corner of the page.
pub type At = (i32, i32);

fn place((x, y): At) -> Pt {
    pt((x + 6) * 1_270_000, y * 1_270_000)
}

/// A part, and what the person is told about it.
#[derive(Clone, Debug)]
pub struct Item {
    pub symbol: &'static str,
    pub at: At,
    /// Quarters of a turn against the clock. After one, what stood lies with pin 1 on the left.
    pub turns: u8,
    pub value: String,
    pub footprint: String,
    /// What it is for. Empty for signs of the supply.
    pub role: &'static str,
    pub why: Said,
}

#[derive(Clone, Debug, Default)]
pub struct Drawing {
    pub items: Vec<Item>,
    pub wires: Vec<Vec<At>>,
    /// Name, shape, place and whether the words go to the right.
    pub ports: Vec<(String, Shape, At, bool)>,
    /// Names of nets, and the direction in which their words lead away.
    pub labels: Vec<(String, At, At)>,
    pub crosses: Vec<At>,
    /// Where the page says that ground has a source. Left out if the design says so already.
    pub ground_flag: Vec<At>,
    /// Short words above a group of parts.
    pub heads: Vec<(String, At)>,
    /// A symbol, and the numbers of pins that bring a supply although it calls them plain outputs.
    pub brings: Vec<(&'static str, &'static [&'static str])>,
    pub words: (String, At),
}

/// Makes plain outputs of a symbol to sources. Chips that run from them would else have none, and the sign for a source
/// is no way out: two outputs on one net are a mistake too.
fn bring(doc: &mut Doc, numbers: &[&str]) {
    let mut open = vec![doc.root()];
    while let Some(node) = open.pop() {
        open.extend(doc.args(node).filter(|n| doc.head(*n).is_some()));
        if doc.head(node) != Some("pin") {
            continue;
        }
        let number = doc.find(node, "number").and_then(|n| doc.arg(n, 0)).map(|n| doc.text(n).into_owned());
        let kind = doc.arg(node, 0).filter(|k| doc.raw(*k) == "output");
        if let (Some(kind), true) = (kind, number.is_some_and(|n| numbers.contains(&&*n))) {
            doc.set_atom(kind, "power_out");
        }
    }
}

/// Lines that fit on the page.
fn wrapped(words: &str) -> String {
    const LONG: usize = 180;
    let mut out: Vec<String> = Vec::new();
    for line in words.lines() {
        let mut now = String::new();
        for word in line.split(' ') {
            if !now.is_empty() && now.chars().count() + word.chars().count() >= LONG {
                out.push(std::mem::replace(&mut now, " ".into()));
            }
            if !now.is_empty() {
                now.push(' ');
            }
            now.push_str(word);
        }
        out.push(now);
    }
    out.join("\n")
}

impl Drawing {
    pub fn part(
        &mut self,
        symbol: &'static str,
        at: At,
        value: String,
        footprint: &str,
        role: &'static str,
        why: Said,
    ) -> &mut Item {
        self.items.push(Item { symbol, at, turns: 0, value, footprint: footprint.to_owned(), role, why });
        self.items.last_mut().expect("one was just added")
    }

    /// The sign of a supply or of ground, turned so many quarters against the clock.
    pub fn sign_turned(&mut self, symbol: &'static str, at: At, turns: u8) {
        self.part(symbol, at, String::new(), "", "", Said::default()).turns = turns;
    }

    fn sign(&mut self, symbol: &'static str, at: At) {
        self.sign_turned(symbol, at, 0);
    }

    pub fn ground(&mut self, at: At) {
        self.sign("power:GND", at);
    }

    /// Says that a net has a source, which the electrical check cannot know by itself.
    pub fn flag(&mut self, at: At) {
        self.sign("power:PWR_FLAG", at);
    }

    pub fn wire(&mut self, points: &[At]) {
        self.wires.push(points.to_vec());
    }

    pub fn label(&mut self, name: &str, at: At, out: At) {
        self.labels.push((name.to_owned(), at, out));
    }

    /// An upright part with two pins from `at` to the ground below it.
    pub fn grounded(
        &mut self,
        symbol: &'static str,
        (x, y): At,
        value: String,
        footprint: &str,
        role: &'static str,
        why: Said,
    ) {
        self.part(symbol, (x, y + 3), value, footprint, role, why);
        self.wire(&[(x, y + 6), (x, y + 8)]);
        self.ground((x, y + 8));
    }

    /// The page, for a design whose top page is `like`, and which of `items` its parts are, in
    /// the order in which a design has them.
    pub fn page(
        &self,
        like: &Page,
        path: &Path,
        flag: bool,
    ) -> Result<(Page, Vec<usize>), Refusal> {
        let read = |e: String| Refusal::Read(path.to_owned(), e);
        let mut head = format!("(kicad_sch (version {})", like.version);
        for name in ["generator", "generator_version"] {
            let node = like.doc.find(like.doc.root(), name).and_then(|n| like.doc.arg(n, 0));
            if let Some(value) = node {
                head.push_str(&format!("({name} {})", quoted(&like.doc.text(value))));
            }
        }
        let far = self.ports.iter().map(|p| p.2.0).chain(self.items.iter().map(|i| i.at.0 + 8)).max().unwrap_or(0);
        let low = self.items.iter().map(|i| i.at.1).max().unwrap_or(0);
        // Lines of words are 2.06 mm high, and longer ones than the page is wide go on in the next line.
        let words = wrapped(&self.words.0);
        let end = self.words.1.1 + words.lines().count() as i32 * 165 / 100;
        let paper = if far > 214 || low > 125 || end > 150 { "A3" } else { "A4" };
        head.push_str(&format!("(uuid \"{}\")(paper \"{paper}\")(lib_symbols))", new_id()));
        let page = Page::parse(head).map_err(|e| read(e.to_string()))?;
        let mut items = self.items.clone();
        let mut wires = self.wires.clone();
        if let (Some(last), true) = (self.ground_flag.last(), flag) {
            wires.push(self.ground_flag.clone());
            let mut more = Drawing::default();
            more.flag(*last);
            items.append(&mut more.items);
        }
        let libraries = Libraries::with(&Places { built_in: true, ..Default::default() });
        let mut symbols: HashMap<&str, Doc> = HashMap::new();
        for item in &items {
            if !symbols.contains_key(item.symbol) {
                let found = libraries.symbol(item.symbol).map_err(|e| read(e.to_string()))?;
                let mut doc = found.doc;
                for (_, numbers) in self.brings.iter().filter(|b| b.0 == item.symbol) {
                    bring(&mut doc, numbers);
                }
                symbols.insert(item.symbol, doc);
            }
        }
        // Not next to the design: nothing there has a say in it.
        let mut design = Design::new(&PathBuf::from("ready.kicad_sch"), page);
        let nodes = design.edit_all(word!("Draw"), |all| self.draw(all, &items, &wires, &symbols))?;
        let real = (0..design.parts.len()).filter(|i| !design.is_virtual(*i));
        let parts = real.filter_map(|i| {
            let node = design.symbol(&design.parts[i]).node;
            nodes.iter().position(|n| *n == node)
        });
        let parts = parts.collect();
        let text = design.pages[0].1.doc.write(Default::default()).to_string();
        Ok((Page::parse(text).map_err(|e| read(e.to_string()))?, parts))
    }

    fn draw(
        &self,
        all: &mut EditAll,
        items: &[Item],
        wires: &[Vec<At>],
        symbols: &HashMap<&str, Doc>,
    ) -> Result<Vec<NodeId>, EditError> {
        let mut e = all.page(0);
        let mut nodes = Vec::new();
        for item in items {
            let at = place(item.at);
            let node = e.add_symbol(&symbols[item.symbol], item.symbol, at, 1)?;
            for _ in 0..item.turns {
                e.rotate(&[node], at, true)?;
            }
            if !item.value.is_empty() {
                e.set_field(node, "Value", &item.value)?;
            }
            if !item.footprint.is_empty() {
                e.set_field(node, "Footprint", &item.footprint)?;
            }
            nodes.push(node);
        }
        for wire in wires {
            let points: Vec<Pt> = wire.iter().map(|p| place(*p)).collect();
            e.add_wire(&points, false)?;
        }
        for (name, shape, at, right) in &self.ports {
            let out = pt(if *right { 1 } else { -1 }, 0);
            e.add(&label("hierarchical_label", name, Some(*shape), place(*at), out))?;
        }
        for (name, at, out) in &self.labels {
            e.add(&label("label", name, None, place(*at), pt(out.0.into(), out.1.into())))?;
        }
        for at in &self.crosses {
            let at = place(*at);
            e.add(&format!("(no_connect (at {} {}))", format_mm(at.x), format_mm(at.y)))?;
        }
        for (head, at) in &self.heads {
            let at = place(*at);
            let (x, y) = (format_mm(at.x), format_mm(at.y));
            let look = "(effects (font (size 1.5 1.5) (bold yes)) (justify left bottom))";
            e.add(&format!("(text {} (at {x} {y} 0) {look})", quoted(head)))?;
        }
        let at = place(self.words.1);
        e.add(&format!(
            "(text {} (at {} {} 0) (effects (font (size 1.27 1.27)) (justify left top)))",
            quoted(&wrapped(&self.words.0)),
            format_mm(at.x),
            format_mm(at.y)
        ))?;
        for at in all.refresh().pages[0].1.missing_junctions() {
            let at = format!("(at {} {})", format_mm(at.x), format_mm(at.y));
            all.page(0).add(&format!("(junction {at} (diameter 0) (color 0 0 0 0))"))?;
        }
        all.number_symbols(0, &nodes, Renumber::New)?;
        let drawn: Vec<NodeId> =
            nodes.iter().zip(items).filter(|(_, i)| !i.role.is_empty()).map(|(n, _)| *n).collect();
        ecad_scene::place_fields(all, 0, &drawn, false)?;
        Ok(nodes)
    }
}
