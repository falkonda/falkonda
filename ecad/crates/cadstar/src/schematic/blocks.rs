//! Blocks: boxes on a sheet that stand for another sheet.

use super::nets::Nets;
use super::{Design, Drawer, space_of};
use crate::path::{Frame, Shape};
use crate::tree::Node;
use ecad_geom::{Pt, Rect, pt};
use ecad_import::apart::Segment;
use ecad_import::schematic::{Direction, Field, LabelKind, Page, Sheet, SheetPin, TextStyle, VAlign, Way};
use ecad_import::Port;
use std::collections::{BTreeMap, HashMap, HashSet};

/// Which sheet is inside of which.
pub struct Tree<'a> {
    /// The sheet above each, and the box for it there.
    above: Vec<Option<(usize, &'a Node)>>,
    /// What stands for the outside on each sheet.
    inner: Vec<Vec<&'a Node>>,
    ids: Vec<&'a str>,
}

impl<'a> Tree<'a> {
    pub fn new(d: &Design<'a>, ids: &[(&'a str, &'a str)]) -> Tree<'a> {
        let find = |id: &str| ids.iter().position(|i| i.0 == id);
        let mut out = Tree {
            above: vec![None; ids.len()],
            inner: vec![Vec::new(); ids.len()],
            ids: ids.iter().map(|i| i.0).collect(),
        };
        for b in d.every("BLOCK") {
            let Some(on) = find(b.text(1)) else { continue };
            let Some(child) = b.get("CHILD") else {
                out.inner[on].push(b);
                continue;
            };
            let Some(child) = find(child.text(0)) else { continue };
            // A sheet is in one place only, and never in itself.
            let mut up = Some(on);
            let mut is_in_itself = false;
            while let Some(i) = up {
                is_in_itself |= i == child;
                up = out.above[i].map(|a| a.0).filter(|_| !is_in_itself);
            }
            if out.above[child].is_none() && !is_in_itself {
                out.above[child] = Some((on, b));
            }
        }
        out
    }

    /// The sheets that are in no other.
    pub fn tops(&self) -> Vec<usize> {
        (0..self.above.len()).filter(|i| self.above[*i].is_none()).collect()
    }

    /// The ends of a net inside of a sheet that its box has as well.
    fn joints(&self, nets: &Nets<'a>, net: usize, page: usize) -> Vec<&'a Node> {
        let Some((up, block)) = self.above[page] else { return Vec::new() };
        if nets.used_ends(net, block.text(0), self.ids[up]).is_empty() {
            return Vec::new();
        }
        self.inner[page].iter().flat_map(|b| nets.used_ends(net, b.text(0), self.ids[page])).collect()
    }

    /// The names of nets that are on several sheets, and that no box connects.
    pub fn shared(&self, nets: &Nets<'a>, pages: &[Page]) -> HashSet<String> {
        let mut out = HashSet::new();
        for (i, name) in nets.names.iter().enumerate() {
            let on: Vec<usize> = nets.sheets_of(i).iter().filter_map(|s| self.ids.iter().position(|i| i == s)).collect();
            if on.len() < 2 {
                continue;
            }
            // Each sheet leads up as far as the net does.
            let top = |mut page: usize| {
                while !self.joints(nets, i, page).is_empty() {
                    let Some((up, _)) = self.above[page] else { break };
                    page = up;
                }
                page
            };
            let first = top(on[0]);
            if on.iter().any(|p| top(*p) != first) {
                out.insert(name.clone());
            }
        }
        // Names that are on several pages without being the same net there would be joined.
        let mut users: BTreeMap<&str, usize> = BTreeMap::new();
        for p in pages {
            let own: HashSet<&str> = p.labels.iter().map(|l| l.name.as_str()).collect();
            own.into_iter().for_each(|n| *users.entry(n).or_default() += 1);
        }
        out.retain(|n| users.contains_key(n.as_str()));
        out
    }
}

impl<'a> Drawer<'a, '_> {
    /// The boxes on this sheet.
    pub fn boxes(&mut self) {
        let d = self.d;
        for b in d.every("BLOCK").filter(|b| b.text(1) == self.id) {
            let shapes: Vec<Shape> = b.all("FIGURE").filter_map(|f| Shape::of(f, Frame::default())).collect();
            let child = self.tree.above.iter().position(|a| a.is_some_and(|(_, own)| own.text(0) == b.text(0)));
            let Some(child) = child else {
                for (s, f) in shapes.iter().zip(b.all("FIGURE")) {
                    self.to.page.figures.extend(super::figures(s, d.pen(f.text(1))));
                }
                continue;
            };
            let ends: Vec<Pt> = b.all("TERMINAL").map(|t| super::round(Frame::default().of(t))).collect();
            let mut space = Rect::of(ends.iter().copied());
            shapes.iter().for_each(|s| space = space.union(space_of(s)));
            if space.is_empty() {
                // Beside each other above the sheet, where no box was drawn.
                let i = self.to.page.sheets.len() as i32;
                space = Rect { min: pt(i * 30_480_000, 0), max: pt(i * 30_480_000 + 25_400_000, 12_700_000) };
            }
            let (min, max) = (super::round(space.min), super::round(space.max));
            let mut pins: Vec<SheetPin> = Vec::new();
            for (i, name) in self.nets.names.iter().enumerate() {
                for t in self.nets.used_ends(i, b.text(0), self.id) {
                    let Some(at) = self.nets.block_terminal(t) else { continue };
                    let at = self.to.pin(at);
                    let far = [at.x - min.x, max.y - at.y, max.x - at.x, at.y - min.y].map(i32::abs);
                    let near = (0..4).min_by_key(|i| far[*i]).unwrap_or(0);
                    let side = [Way::Left, Way::Down, Way::Right, Way::Up][near];
                    let style = super::label_style_of(d, t);
                    pins.push(SheetPin { name: name.clone(), at, side, direction: Direction::Bidirectional, style });
                }
            }
            let line = |name: &str, value: String, at: Pt, v_align: VAlign| Field {
                name: name.to_owned(),
                value,
                at,
                style: TextStyle { v_align, ..TextStyle::default() },
                ..Field::default()
            };
            self.to.page.sheets.push(Sheet {
                key: b.text(0).to_owned(),
                page: child,
                name: line("Sheetname", self.names[child].clone(), min - pt(0, 500_000), VAlign::Bottom),
                file: line("Sheetfile", String::new(), pt(min.x, max.y + 500_000), VAlign::Top),
                at: min,
                size: max - min,
                pen: b.get("FIGURE").map(|f| d.pen(f.text(1))).unwrap_or_default(),
                fill: None,
                pins,
            });
        }
    }

    /// Where the nets of this sheet leave it.
    pub fn inner_ends(&mut self, own: &mut [Segment]) {
        let page = self.index;
        for (i, segment) in own.iter_mut().enumerate() {
            let joints: HashMap<&str, &Node> =
                self.tree.joints(self.nets, i, page).into_iter().map(|t| (t.text(0), t)).collect();
            let mut joints: Vec<&Node> = joints.into_values().collect();
            joints.sort_by_key(|t| t.text(0));
            for t in joints {
                let Some(at) = self.nets.block_terminal(t) else { continue };
                let at = self.to.snap(at);
                segment.pins.push(at);
                // Away from the wire that leads there.
                let wire = segment.wires.iter().find(|w| w.from == at || w.to == at);
                let way = wire.map_or(Way::Right, |w| Way::of(if w.from == at { w.from - w.to } else { w.to - w.from }));
                self.to.port(&Port {
                    kind: LabelKind::Hierarchical,
                    name: self.nets.names[i].clone(),
                    at,
                    way,
                    direction: Direction::Bidirectional,
                    style: super::label_style_of(self.d, t),
                });
            }
        }
    }
}
