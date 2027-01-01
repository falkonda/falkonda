//! Puts symbols from a library on a page.

use crate::convert::{
    self, BODY_STYLES, DESCRIPTION, DNP, EXCLUDE_FROM_SIM, PLAIN_FLAGS, POSITION_FILES, TILDE_IS_TEXT,
};
use crate::edit::{Edit, field_name};
use crate::model::{LibPin, LibSymbol, PinKind};
use crate::read::read_lib_symbol;
use ecad_edit::values::{children, point, quoted, set_point, yes};
use ecad_edit::{EditError, new_id};
use ecad_geom::{Pt, format_mm, parse_mm, pt};
use ecad_sexpr::markup::unescape;
use ecad_sexpr::{Doc, Kind, NodeId};
use std::fmt::Write;

/// Before this version, pins on a page had no ids.
pub(crate) const PIN_IDS: u32 = 20210126;

impl Edit<'_> {
    /// Adds a symbol from a library to the page, not turned. `source` is a library with this one
    /// symbol, as `ecad_library::Symbol` has it, and `lib_id` is `Library:Name`.
    ///
    /// It has no number yet: its reference is `R?` on all sheets that show this page.
    pub fn add_symbol(
        &mut self,
        source: &Doc,
        lib_id: &str,
        at: Pt,
        unit: u32,
    ) -> Result<NodeId, EditError> {
        self.add_symbol_with_body(source, lib_id, at, unit, 1)
    }

    /// [`Edit::add_symbol`] for symbols that can be drawn in more than one way.
    pub fn add_symbol_with_body(
        &mut self,
        source: &Doc,
        lib_id: &str,
        at: Pt,
        unit: u32,
        body: u32,
    ) -> Result<NodeId, EditError> {
        let (definition, lib_name) = self.define(source, lib_id)?;
        let text = self.symbol_text(definition, lib_id, lib_name.as_deref(), at, (unit, body));
        let node = self.page.doc.new_from_text(&text)?;
        self.add_fields(definition, node, at);
        self.insert(node);
        Ok(node)
    }

    /// Gives a symbol of the page another one of a library as its origin. Only if all pins are at
    /// the same places in both, as wires end there: else nothing changes, and it gives `false`.
    /// The fields stay as they are.
    pub fn exchange_symbol(
        &mut self,
        node: NodeId,
        source: &Doc,
        lib_id: &str,
    ) -> Result<bool, EditError> {
        let pins = |s: &LibSymbol| {
            let one = |p: &LibPin| (p.number.clone(), p.unit, p.body, p.at.x, p.at.y);
            let mut all: Vec<_> = s.pins.iter().map(one).collect();
            all.sort();
            (s.units, all)
        };
        let known = self.page.symbols.iter().find(|s| s.node == node);
        let old = known.and_then(|s| self.page.lib(s)).map(pins);
        let Some((new, _)) = read_lib_symbol(source) else {
            return Err(EditError::NotAnItem(source.root()));
        };
        if old != Some(pins(&new)) {
            return Ok(false);
        }
        let (_, lib_name) = self.define(source, lib_id)?;
        self.lead_to(node, lib_id, lib_name.as_deref())?;
        Ok(true)
    }

    /// Gives a symbol of the page other pins, though its drawing and its wires stay: for another part that does the
    /// same with its pins in another order, or with more of them. The page gets a drawing of its own for it. Its
    /// fields stay as they are.
    pub fn exchange_pins(&mut self, node: NodeId, lib_id: &str, pins: &[NewPin]) -> Result<(), EditError> {
        let known = self.page.symbols.iter().find(|s| s.node == node);
        let old = known.and_then(|s| self.page.lib(s)).cloned().ok_or(EditError::NotAnItem(node))?;
        let mut source = Doc::parse(format!("(kicad_symbol_lib (version {}))", self.page.version))?;
        let root = source.root();
        let symbol = source.import(&self.page.doc, old.node);
        source.append(root, symbol);
        // All of them first, as a new pin can have the number of an old one.
        let found: Vec<_> = old.pins.iter().filter_map(|pin| Some((pin, find_pin(&source, symbol, pin)?))).collect();
        for (pin, (part, own)) in found {
            let numbers = crate::stacked_numbers(&pin.number);
            let here = pins.iter().filter(|p| p.at.as_ref().is_some_and(|at| numbers.contains(at)));
            let mut last = own;
            for (i, new) in here.enumerate() {
                let copy = source.copy(own);
                // What lies on top of another one is hidden, and then a supply pin would join a net by its name.
                write_pin(&mut source, copy, new, if i > 0 { PinKind::Passive } else { new.kind });
                if i > 0 && !pin.hidden {
                    let hide = if self.page.version >= PLAIN_FLAGS { source.new_from_text("(hide yes)")? } else { source.new_atom("hide") };
                    source.append(copy, hide);
                }
                source.insert_after(last, copy);
                last = copy;
            }
            source.remove(part, own);
        }
        let of_unit = |doc: &Doc, n: NodeId| doc.arg(n, 0).is_some_and(|a| part_end(&doc.text(a)).ends_with("_1") && !part_end(&doc.text(a)).starts_with("_0"));
        let part = source.find_all(symbol, "symbol").find(|n| of_unit(&source, *n)).or_else(|| source.find(symbol, "symbol"));
        let Some(part) = part else { return Err(EditError::NotAnItem(node)) };
        // Inside of the drawing, where no wire goes.
        let free = (0..).map(|i| pt(0, i * 1_270_000)).filter(|at| old.pins.iter().all(|p| p.at != *at));
        for (new, at) in pins.iter().filter(|p| p.at.is_none()).zip(free) {
            let size = "(effects (font (size 1.27 1.27)))";
            let text = format!(
                "(pin no_connect line (at 0 {} 0) (length 0) {} (name {} {size}) (number {} {size}))",
                format_mm(-at.y), hide(self.page.version), quoted(&new.name), quoted(&new.number),
            );
            let pin = source.new_from_text(&text)?;
            source.append(part, pin);
        }
        let Some((new, _)) = read_lib_symbol(&source) else { return Err(EditError::NotAnItem(node)) };
        let (_, lib_name) = self.define(&source, lib_id)?;
        self.lead_to(node, lib_id, lib_name.as_deref())?;
        if self.page.version >= PIN_IDS {
            self.match_pins(node, &new)?;
        }
        Ok(())
    }

    /// Gives symbols of the page a newer form of the one that they have, as the library `source` has it now. Pins may be
    /// new, gone or at another place: wires stay where they are. The fields stay as they are, too.
    ///
    /// Gives `false` and changes nothing if one of them is a unit that is not there any more.
    pub fn renew_symbols(&mut self, nodes: &[NodeId], source: &Doc, lib_id: &str) -> Result<bool, EditError> {
        let Some((new, _)) = read_lib_symbol(source) else {
            return Err(EditError::NotAnItem(source.root()));
        };
        let units = |s: &crate::Symbol| s.instances.iter().map(|i| i.unit).chain([s.unit]).max().unwrap_or(1);
        let (mine, others): (Vec<_>, Vec<_>) = self.page.symbols.iter().partition(|s| nodes.contains(&s.node));
        if mine.len() != nodes.len() {
            return Err(EditError::NotAnItem(nodes.iter().copied().next().unwrap_or(source.root())));
        }
        if mine.iter().any(|s| units(s) > new.units.max(1)) {
            return Ok(false);
        }
        // The old form goes if nobody has it any more, or the new one could not have its name.
        let is_free = |lib: &usize| others.iter().all(|s| s.lib != Some(*lib));
        let old: Vec<NodeId> = mine.iter().filter_map(|s| s.lib).filter(is_free).map(|l| self.page.library[l].node).collect();
        let library = self.library()?;
        self.page.doc.remove_where(library, |_, c| old.contains(&c));
        let (_, lib_name) = self.define(source, lib_id)?;
        for &node in nodes {
            self.lead_to(node, lib_id, lib_name.as_deref())?;
            if self.page.version >= PIN_IDS {
                self.match_pins(node, &new)?;
            }
        }
        Ok(true)
    }

    /// Each pin of a symbol on a page has an id of its own.
    fn match_pins(&mut self, node: NodeId, new: &LibSymbol) -> Result<(), EditError> {
        let doc = &mut self.page.doc;
        let number = |doc: &Doc, p: NodeId| doc.arg(p, 0).map_or(String::new(), |a| doc.text(a).into_owned());
        doc.remove_where(node, |doc, c| doc.head(c) == Some("pin") && !new.pins.iter().any(|p| p.number == number(doc, c)));
        let mut known: Vec<String> = doc.find_all(node, "pin").map(|p| number(doc, p)).collect();
        for pin in &new.pins {
            if known.contains(&pin.number) {
                continue;
            }
            known.push(pin.number.clone());
            let id = doc.new_from_text(&format!("(pin {} (uuid \"{}\"))", quoted(&pin.number), new_id()))?;
            let before = doc.find_all(node, "pin").last().or_else(|| doc.find_all(node, "property").last());
            match before {
                Some(before) => doc.insert_after(before, id),
                None => doc.append(node, id),
            }
        }
        Ok(())
    }

    fn lead_to(&mut self, node: NodeId, lib_id: &str, lib_name: Option<&str>) -> Result<(), EditError> {
        let doc = &mut self.page.doc;
        let Some(id) = doc.find(node, "lib_id") else { return Err(EditError::NotAnItem(node)) };
        let new_id = doc.new_from_text(&format!("(lib_id {})", quoted(lib_id)))?;
        doc.insert_after(id, new_id);
        doc.remove(node, id);
        doc.remove_where(node, |doc, c| doc.head(c) == Some("lib_name"));
        if let Some(name) = lib_name {
            let name = doc.new_from_text(&format!("(lib_name {})", quoted(name)))?;
            doc.insert_after(new_id, name);
        }
        Ok(())
    }

    /// Makes sure that the page's own library has this symbol. Gives the name it has there, if
    /// that is not the usual one because the page has another symbol under that.
    pub(crate) fn define(
        &mut self,
        source: &Doc,
        lib_id: &str,
    ) -> Result<(NodeId, Option<String>), EditError> {
        let version = |doc: &Doc| {
            let v = doc.find(doc.root(), "version").and_then(|v| doc.arg(v, 0));
            v.and_then(|a| doc.raw(a).parse().ok()).unwrap_or(0)
        };
        let (from, to) = (version(source), self.page.version);
        let library = self.library()?;
        let doc = &mut self.page.doc;
        let Some(symbol) = source.find(source.root(), "symbol") else {
            return Err(EditError::NotAnItem(source.root()));
        };
        let new = doc.import(source, symbol);
        convert::convert(doc, new, from, to);
        let item = lib_id.split_once(':').map_or(lib_id, |(_, item)| item);
        let form = shape(doc, new);
        let name_of =
            |doc: &Doc, n| doc.arg(n, 0).map_or(String::new(), |a| doc.text(a).into_owned());
        let known: Vec<(String, NodeId)> =
            doc.find_all(library, "symbol").map(|n| (name_of(doc, n), n)).collect();
        let same = known.iter().find(|(name, _)| name == lib_id);
        let Some((_, same)) = same else {
            rename(doc, new, lib_id, item);
            doc.append(library, new);
            return Ok((new, None));
        };
        if shape(doc, *same) == form {
            return Ok((*same, None));
        }
        let numbered = |name: &str| {
            name.strip_prefix(item)
                .and_then(|r| r.strip_prefix('_'))
                .is_some_and(|r| r.parse::<u32>().is_ok())
        };
        let others = known.iter().filter(|(name, _)| numbered(name));
        for (name, node) in others {
            if shape(doc, *node) == form {
                return Ok((*node, Some(name.clone())));
            }
        }
        let free = (1..).map(|i| format!("{item}_{i}")).find(|n| known.iter().all(|(k, _)| k != n));
        let name = free.unwrap_or_default();
        rename(doc, new, &name, &name);
        doc.append(library, new);
        Ok((new, Some(name)))
    }

    /// The list of the page with its own copies of symbols.
    fn library(&mut self) -> Result<NodeId, EditError> {
        let doc = &mut self.page.doc;
        let root = doc.root();
        if let Some(library) = doc.find(root, "lib_symbols") {
            return Ok(library);
        }
        let library = doc.new_from_text("(lib_symbols)")?;
        let before = |&n: &NodeId| {
            matches!(
                doc.head(n),
                Some(
                    "version"
                        | "generator"
                        | "generator_version"
                        | "uuid"
                        | "paper"
                        | "page"
                        | "title_block"
                )
            )
        };
        let last = doc.args(root).filter(before).last();
        match last {
            Some(last) => doc.insert_after(last, library),
            None => doc.append(root, library),
        }
        Ok(library)
    }

    fn symbol_text(
        &self,
        definition: NodeId,
        lib_id: &str,
        lib_name: Option<&str>,
        at: Pt,
        (unit, body): (u32, u32),
    ) -> String {
        let (doc, version) = (&self.page.doc, self.page.version);
        let mut s = String::from("(symbol ");
        if let Some(name) = lib_name {
            let _ = write!(s, "(lib_name {})", quoted(name));
        }
        let _ = write!(
            s,
            "(lib_id {}) (at {} {} 0) (unit {unit})",
            quoted(lib_id),
            format_mm(at.x),
            format_mm(at.y)
        );
        if version >= BODY_STYLES {
            let _ = write!(s, "(body_style {body})");
        } else if body != 1 {
            let _ = write!(s, "(convert {body})");
        }
        let says =
            |name| doc.find(definition, name).and_then(|n| doc.arg(n, 0)).map(|a| doc.raw(a));
        for (name, usual, since) in [
            ("exclude_from_sim", "no", EXCLUDE_FROM_SIM),
            ("in_bom", "yes", 0),
            ("on_board", "yes", 0),
            ("in_pos_files", "yes", POSITION_FILES),
            ("dnp", "no", DNP),
        ] {
            if version >= since {
                let _ = write!(s, "({name} {})", says(name).unwrap_or(usual));
            }
        }
        let _ = write!(s, "(uuid \"{}\")", new_id());

        if version >= PIN_IDS {
            let style = |part| {
                let name = doc.arg(part, 0).map_or(String::new(), |a| doc.text(a).into_owned());
                name.rsplit('_').next().and_then(|b| b.parse().ok()).unwrap_or(0)
            };
            let parts =
                doc.find_all(definition, "symbol").filter(|&p| [0, body].contains(&style(p)));
            for pin in std::iter::once(definition).chain(parts).flat_map(|p| doc.find_all(p, "pin"))
            {
                let number = doc.find(pin, "number").and_then(|n| doc.arg(n, 0));
                let number = number.map_or(String::new(), |a| doc.text(a).into_owned());
                let _ = write!(s, "(pin {} (uuid \"{}\"))", quoted(&number), new_id());
            }
        }

        if let Some(text) = self.instances_text(&self.first_reference(definition), unit) {
            s.push_str(&text);
        }
        s.push(')');
        s
    }

    /// `R?` for a symbol whose library has `R`.
    fn first_reference(&self, definition: NodeId) -> String {
        let doc = &self.page.doc;
        let field = doc.find_all(definition, "property").find_map(|p| {
            let (name, value) = name_and_value(doc, p)?;
            (doc.text(name) == "Reference").then(|| doc.text(value).into_owned())
        });
        let field = field.unwrap_or_default();
        let prefix = field.trim_end_matches(|c: char| c.is_ascii_digit() || c == '?' || c == '*');
        format!("{}?", if prefix.is_empty() { "U" } else { prefix })
    }

    /// Copies the fields of the definition, which are around the symbol's origin.
    fn add_fields(&mut self, definition: NodeId, symbol: NodeId, at: Pt) {
        let version = self.page.version;
        let reference = self.first_reference(definition);
        let doc = &mut self.page.doc;
        let mut last = doc.find(symbol, "uuid");
        let fields: Vec<NodeId> = doc.find_all(definition, "property").collect();
        for field in fields {
            let Some((name, _)) = name_and_value(doc, field) else { continue };
            let name = doc.text(name).into_owned();
            if name.starts_with("ki_") || (name == "Description" && version < DESCRIPTION) {
                continue;
            }
            let new = doc.copy(field);
            if let Some(place) = doc.find(new, "at") {
                let p = point(doc, place);
                set_point(doc, place, at + pt(p.x, p.y.saturating_neg()));
            }
            if let Some((_, value)) = name_and_value(doc, new) {
                match &*name {
                    "Reference" => doc.set_str(value, &reference),
                    "Value" => {
                        let plain = unescape(&doc.text(value));
                        doc.set_str(value, &plain);
                    }
                    "Datasheet" if version < TILDE_IS_TEXT && doc.text(value).is_empty() => {
                        doc.set_str(value, "~");
                    }
                    _ => {}
                }
            }
            if let Some(before) = last {
                doc.insert_after(before, new);
                last = Some(new);
            }
        }
    }
}

/// A pin of a part that takes the place of another one.
#[derive(Clone, PartialEq, Debug)]
pub struct NewPin {
    pub number: String,
    pub name: String,
    pub kind: PinKind,
    /// The number of the old pin whose place and wires it takes, or nothing if it stays open.
    pub at: Option<String>,
}

/// The pin of a definition in another document, with the part of the symbol that it is in.
fn find_pin(doc: &Doc, symbol: NodeId, pin: &LibPin) -> Option<(NodeId, NodeId)> {
    let end = format!("_{}_{}", pin.unit, pin.body);
    let text = |n: NodeId| doc.find(n, "number").and_then(|n| doc.arg(n, 0)).map(|a| doc.text(a));
    let parts = doc.find_all(symbol, "symbol").filter(|p| doc.arg(*p, 0).is_some_and(|a| part_end(&doc.text(a)) == end));
    parts.flat_map(|part| doc.find_all(part, "pin").map(move |p| (part, p))).find(|(_, p)| text(*p).is_some_and(|t| t == pin.number))
}

/// How a page of this version says that something is hidden.
fn hide(version: u32) -> &'static str {
    if version >= PLAIN_FLAGS { "(hide yes)" } else { "hide" }
}

fn write_pin(doc: &mut Doc, pin: NodeId, new: &NewPin, kind: PinKind) {
    for (list, value) in [("name", &new.name), ("number", &new.number)] {
        if let Some(a) = doc.find(pin, list).and_then(|n| doc.arg(n, 0)) {
            doc.set_str(a, value);
        }
    }
    if let Some(own) = doc.arg(pin, 0) {
        doc.set_atom(own, kind.name());
    }
    doc.remove_where(pin, |doc, c| doc.head(c) == Some("alternate"));
}

fn name_and_value(doc: &Doc, field: NodeId) -> Option<(NodeId, NodeId)> {
    let name = field_name(doc, field)?;
    Some((name, doc.args(field).skip_while(|&a| a != name).nth(1)?))
}

/// The parts of a symbol are named after the symbol, followed by their unit and body style.
fn rename(doc: &mut Doc, symbol: NodeId, name: &str, part_name: &str) {
    if let Some(a) = doc.arg(symbol, 0) {
        doc.set_str(a, name);
    }
    let parts: Vec<NodeId> = doc.find_all(symbol, "symbol").collect();
    for part in parts {
        if let Some(a) = doc.arg(part, 0) {
            let new = format!("{part_name}{}", part_end(&doc.text(a)));
            doc.set_str(a, &new);
        }
    }
}

/// `_1_1` of `LM358_1_1`.
fn part_end(name: &str) -> &str {
    let start = name.rmatch_indices('_').nth(1).map_or(0, |(i, _)| i);
    &name[start..]
}

/// Everything about a definition except its name, in a form that is the same for all ways to write
/// the same thing.
fn shape(doc: &Doc, symbol: NodeId) -> String {
    let mut out = String::new();
    let name = doc.arg(symbol, 0);
    write_shape(doc, symbol, name, &mut out);
    out
}

fn write_shape(doc: &Doc, n: NodeId, name: Option<NodeId>, out: &mut String) {
    let head = doc.head(n).unwrap_or("");
    // The order of points says something, that of properties, pins and drawings does not.
    let any_order =
        matches!(head, "symbol" | "property" | "pin" | "effects" | "font" | "stroke" | "fill");
    let hides = |list: NodeId| {
        yes(doc, list, "hide")
            || doc.args(list).any(|a| doc.kind(a) == Kind::Atom && doc.raw(a) == "hide")
    };
    let mut lists = Vec::new();
    out.push('(');
    out.push_str(head);
    let hidden = match head {
        "effects" => false,
        "property" => hides(n) || doc.find(n, "effects").is_some_and(hides),
        _ => hides(n),
    };
    if hidden {
        out.push_str(" hide");
    }
    for c in children(doc, n) {
        if doc.kind(c) != Kind::List {
            let word = doc.text(c);
            if Some(c) == name {
                continue;
            }
            if doc.kind(c) == Kind::Atom && (word == "hide" || word == "global") {
                continue;
            }
            out.push(' ');
            match parse_mm(&word).filter(|_| doc.kind(c) == Kind::Atom) {
                Some(number) => _ = write!(out, "{number}"),
                None => _ = write!(out, "{word:?}"),
            }
            continue;
        }
        let head = doc.head(c).unwrap_or("");
        let word = doc.arg(c, 0).map_or("", |a| doc.raw(a));
        let usual = match head {
            "in_bom" | "on_board" | "in_pos_files" => word == "yes",
            "hide" | "uuid" | "id" => true,
            _ => word == "no",
        };
        if usual {
            continue;
        }
        let mut text = String::new();
        if head == "symbol" {
            text.push_str(part_end(
                &doc.arg(c, 0).map_or(String::new(), |a| doc.text(a).into_owned()),
            ));
            write_shape(doc, c, doc.arg(c, 0), &mut text);
        } else {
            write_shape(doc, c, None, &mut text);
        }
        lists.push(text);
    }
    if any_order {
        lists.sort();
    }
    out.extend(lists);
    out.push(')');
}
