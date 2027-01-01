//! Some lines of a bus go their own way. In a schematic two buses that touch are one, so a branch with fewer lines
//! begins beside the bus: it has its own name, by which its lines are the same nets. A drawn line closes the gap for
//! the eye.

use crate::connection::{ConnId, Connections};
use crate::design::Design;
use crate::edit::Edit;
use crate::model::{Label, LabelKind, Line, Page};
use crate::motion::set_ends;
use ecad_edit::values::quoted;
use ecad_edit::EditError;
use ecad_geom::{Pt, format_mm, pt};
use ecad_sexpr::NodeId;
use std::collections::BTreeSet;

/// So far beside the bus does a branch begin, one step of the grid.
const GAP: i32 = 1_270_000;

/// A line of a bus that begins on a larger bus with a name.
#[derive(Debug, Clone, PartialEq)]
pub struct Branch {
    pub line: NodeId,
    /// Where it touches the bus.
    pub at: Pt,
    /// The name of the bus, as the file has it.
    pub bus: String,
    /// What gives the bus its name: a label of this kind, or only the pin of a sheet.
    kind: Option<LabelKind>,
}

/// Whether a point is on a line.
fn is_on(l: &Line, p: Pt) -> bool {
    let (a, b) = (l.to - l.from, p - l.from);
    let cross = i128::from(a.x) * i128::from(b.y) - i128::from(a.y) * i128::from(b.x);
    let (x, y) = ([l.from.x, l.to.x], [l.from.y, l.to.y]);
    let within = |v: i32, [m, n]: [i32; 2]| (m.min(n)..=m.max(n)).contains(&v);
    cross == 0 && within(p.x, x) && within(p.y, y)
}

fn touch(a: &Line, b: &Line) -> bool {
    [a.from, a.to].iter().any(|p| is_on(b, *p)) || [b.from, b.to].iter().any(|p| is_on(a, *p))
}

impl Page {
    /// Whether this line of a bus begins on another bus, so that it could take only some of its lines.
    pub fn branch_of(&self, line: NodeId) -> Option<Branch> {
        let own = self.lines.iter().find(|l| l.node == line && l.is_bus && l.from != l.to)?;
        [own.from, own.to].into_iter().find_map(|at| {
            let far = if at == own.from { own.to } else { own.from };
            let others: Vec<&Line> = self.lines.iter().filter(|l| l.is_bus && l.node != line).collect();
            let (mut bus, mut open): (Vec<&Line>, Vec<&Line>) = (Vec::new(), others.iter().copied().filter(|l| is_on(l, at)).collect());
            // A bus that only goes on around a corner is no branch.
            let goes_on = open.len() == 1 && (open[0].from == at || open[0].to == at);
            if goes_on {
                return None;
            }
            while let Some(l) = open.pop() {
                if bus.iter().any(|b| b.node == l.node) {
                    continue;
                }
                open.extend(others.iter().copied().filter(|o| touch(l, o)));
                bus.push(l);
            }
            // Around a ring it comes back to itself.
            if bus.iter().any(|l| is_on(l, far)) {
                return None;
            }
            let on_bus = |p: Pt| bus.iter().any(|l| is_on(l, p));
            let is_bus = |text: &str| ecad_project::bus::is_bus(text);
            let strength = |l: &&Label| (l.kind == LabelKind::Global, l.kind == LabelKind::Local);
            let label = self.labels.iter().filter(|l| is_bus(&l.text) && on_bus(l.at)).max_by_key(strength);
            let pin = || self.sheets.iter().flat_map(|s| &s.pins).find(|p| is_bus(&p.name) && on_bus(p.at));
            let (bus, kind) = match label {
                Some(l) => (l.text.clone(), Some(l.kind)),
                None => (pin()?.name.clone(), None),
            };
            Some(Branch { line, at, bus, kind })
        })
    }
}

fn members(all: &mut Connections, bus: ConnId, out: &mut BTreeSet<String>) {
    for m in all[bus].members.clone() {
        match all[m].is_bus() {
            true => members(all, m, out),
            false => _ = out.insert(all[m].full_local_name()),
        }
    }
}

impl Design {
    /// The name of a branch with these lines of its bus. They may be told as `3..0`, `7 5 1`, `SCL SDA`, or as a whole
    /// name such as `D[3..0]`.
    pub fn name_of_branch(&self, page: usize, branch: &Branch, wanted: &str) -> Result<String, String> {
        let aliases = match &self.project.bus_aliases {
            Some(a) => a.iter().collect(),
            None => self.pages[page].1.bus_aliases.iter().collect(),
        };
        let mut all = Connections::new(vec![""], aliases);
        let mut lines = |name: &str| {
            let id = all.named(name, 0, false);
            let mut out = BTreeSet::new();
            members(&mut all, id, &mut out);
            out
        };
        let there = lines(&branch.bus);
        let wanted = wanted.trim();
        let bare = wanted.trim_matches(['[', ']', '{', '}']).trim();
        let from = branch.bus.find(['[', '{']).unwrap_or(0);
        let (prefix, is_vector) = (&branch.bus[..from], branch.bus[from..].starts_with('['));
        let words = bare.split([' ', ',', ';']).filter(|w| !w.is_empty());
        let words: Vec<String> = words
            .map(|w| if w.starts_with(|c: char| c.is_ascii_digit()) && is_vector { format!("{prefix}{w}") } else { w.to_owned() })
            .collect();
        let group = words.join(" ");
        let mut names = vec![wanted.to_owned()];
        if is_vector && bare.contains("..") {
            names.push(format!("{prefix}[{bare}]"));
        }
        names.extend([format!("{prefix}{{{group}}}"), format!("{{{group}}}")]);
        for name in names.iter().filter(|n| !n.contains("{}")) {
            let own = lines(name);
            if !own.is_empty() && own.is_subset(&there) {
                return Ok(name.clone());
            }
        }
        let shown: Vec<&str> = there.iter().map(String::as_str).take(12).collect();
        let more = if there.len() > 12 { ", …" } else { "" };
        let such = if is_vector { "3..0" } else { "two of them with a space between" };
        Err(format!("The bus has {}{more}. Say which of them, such as {such}", shown.join(", ")))
    }
}

impl Edit<'_> {
    /// Lets a line of a bus go its own way with the lines that `name` has, which comes from
    /// [`Design::name_of_branch`]. Gives its new label.
    pub fn branch_off(&mut self, b: &Branch, name: &str) -> Result<NodeId, EditError> {
        let lost = EditError::Unsupported(b.line, "this is no line of a bus");
        let own = self.page.lines.iter().find(|l| l.node == b.line).ok_or(lost)?;
        let (from, to) = (own.from, own.to);
        let far = if b.at == from { to } else { from };
        let step = pt((far.x - b.at.x).signum() * GAP, (far.y - b.at.y).signum() * GAP);
        if (far - b.at).x.abs().max((far - b.at).y.abs()) <= 2 * GAP {
            return Err(EditError::Unsupported(b.line, "this line is too short for a name. Draw it longer first"));
        }
        let begin = b.at + step;
        let meets = |l: &&Line| l.node != b.line && l.is_bus && is_on(l, b.at);
        let others: Vec<Line> = self.page.lines.iter().filter(meets).cloned().collect();
        let needs_dot = others.iter().map(|l| if b.at == l.from || b.at == l.to { 1 } else { 2 }).sum::<i32>() > 2;
        let dot = self.page.junctions.iter().find(|j| j.at == b.at).map(|j| j.node);

        let (new_from, new_to) = if b.at == from { (begin, to) } else { (from, begin) };
        set_ends(&mut self.page.doc, b.line, new_from, new_to);
        if let Some(dot) = dot.filter(|_| !needs_dot) {
            self.delete(&[dot])?;
        }
        let xy = |p: Pt| format!("{} {}", format_mm(p.x), format_mm(p.y));
        self.add(&format!(
            "(polyline (pts (xy {}) (xy {})) (stroke (width 0.3048) (type solid) (color 0 0 132 1)) (fill (type none)))",
            xy(b.at),
            xy(begin)
        ))?;
        // The text runs along the line, away from the bus.
        let (angle, side) = match (step.x.signum(), step.y.signum()) {
            (0, 1) => (270, "right"),
            (0, _) => (90, "left"),
            (-1, _) => (180, "right"),
            _ => (0, "left"),
        };
        let mut label = |kind: Option<LabelKind>, text: &str, at: Pt, angle: i32, side: &str| {
            let (head, shape) = match kind {
                Some(LabelKind::Global) => ("global_label", " (shape bidirectional)"),
                _ => ("label", ""),
            };
            self.add(&format!(
                "({head} {}{shape} (at {} {angle}) (effects (font (size 1.27 1.27)) (justify {side}{})))",
                quoted(text),
                xy(at),
                if shape.is_empty() { " bottom" } else { "" }
            ))
        };
        // The lines are the same by their names on this sheet. The pin of a sheet gives its names only to what touches it.
        if b.kind.is_none()
            && let Some(l) = others.first()
        {
            label(None, &b.bus, l.from, 0, "left")?;
        }
        // A global one stands at the end, as its frame would cover the line.
        label(b.kind, name, begin + step, angle, side)
    }
}
