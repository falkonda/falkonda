//! Thin lines on a page between places that belong to one net without a wire, such as two labels with the same name.

use crate::app::App;
use crate::document::Target;
use crate::pages::Pages;
use crate::theme;
use ecad_board::NetId;
use ecad_geom::Pt;
use ecad_say::say;
use ecad_schematic::{Item, Nets, Strength, islands_on};
use std::collections::HashMap;
use std::sync::{Arc, Weak};

/// A net that is in more places of a page than this is one that everything has, such as ground.
const MOST: usize = 24;

struct Link {
    net: NetId,
    ends: [Pt; 2],
    /// Supplies are everywhere, so their lines show only while they are selected.
    is_supply: bool,
}

/// All of them on one page.
#[derive(Default)]
pub(crate) struct Links {
    nets: Weak<Nets>,
    sheet: usize,
    all: Vec<Link>,
    /// Those of all signals are shown, not only those of what is selected.
    are_shown: bool,
}

impl Links {
    fn find(pages: &Pages) -> Vec<Link> {
        let net_of: HashMap<Item, usize> = (pages.nets.all.iter().enumerate())
            .flat_map(|(n, net)| net.items.iter().filter(|i| i.0 == pages.sheet).map(move |i| (i.1, n)))
            .collect();
        let mut places: HashMap<usize, (Vec<Vec<Pt>>, bool)> = HashMap::new();
        for island in islands_on(&pages.design, pages.sheet) {
            let Some(&net) = island.items.iter().find_map(|i| net_of.get(i)) else { continue };
            // Buses have lines of their own.
            if island.has_bus || !pages.nets.all[net].members.is_empty() {
                continue;
            }
            let points: Vec<Pt> = island.items.iter().flat_map(|i| points_of(pages, *i)).collect();
            if !points.is_empty() {
                let of = places.entry(net).or_default();
                of.0.push(points);
                of.1 |= island.drivers.iter().any(|d| matches!(d.strength, Strength::LocalPower | Strength::GlobalPower));
            }
        }
        let mut out = Vec::new();
        for (net, (islands, is_supply)) in places {
            if islands.len() <= MOST {
                let of = |ends| Link { net: NetId(net as u32 + 1), ends, is_supply };
                out.extend(shortest(&islands).into_iter().map(of));
            }
        }
        out.sort_by_key(|l| (l.net.0, l.ends.map(|p| (p.x, p.y))));
        out
    }
}

/// Where a line may end: at pins, at labels and at the ends of wires.
fn points_of(pages: &Pages, item: Item) -> Vec<Pt> {
    let page = pages.page();
    match item {
        Item::Pin { part, pin } => {
            let pin = pages.design.pin(&pages.design.parts[part as usize], pin as usize);
            pin.map(|p| p.at).into_iter().collect()
        }
        Item::SheetPin { sheet, pin } => vec![page.sheets[sheet as usize].pins[pin as usize].at],
        Item::Label(i) => vec![page.labels[i as usize].at],
        Item::Line(i) => vec![page.lines[i as usize].from, page.lines[i as usize].to],
        _ => Vec::new(),
    }
}

/// The shortest lines that join all of these.
fn shortest(islands: &[Vec<Pt>]) -> Vec<[Pt; 2]> {
    let far = |a: Pt, b: Pt| (f64::from(a.x) - f64::from(b.x)).hypot(f64::from(a.y) - f64::from(b.y));
    let between = |a: usize, b: usize| {
        let all = islands[a].iter().flat_map(|p| islands[b].iter().map(move |q| [*p, *q]));
        all.map(|e| (far(e[0], e[1]), e)).min_by(|a, b| a.0.total_cmp(&b.0))
    };
    let mut open: Vec<(usize, (f64, [Pt; 2]))> = (1..islands.len()).filter_map(|i| Some((i, between(0, i)?))).collect();
    let mut out = Vec::new();
    while let Some(next) = (0..open.len()).min_by(|a, b| open[*a].1.0.total_cmp(&open[*b].1.0)) {
        let (island, (_, ends)) = open.swap_remove(next);
        out.push(ends);
        for (i, best) in &mut open {
            if let Some(new) = between(island, *i).filter(|n| n.0 < best.0) {
                *best = new;
            }
        }
    }
    out
}

impl App {
    /// The lines that are drawn on the page now.
    pub fn thin_lines(&self) -> Vec<(NetId, [Pt; 2])> {
        let Some(doc) = self.doc.as_ref().filter(|d| d.is_schematic()) else { return Vec::new() };
        // Only what stands still has its place.
        if self.moving.is_some() {
            return Vec::new();
        }
        let chosen: Vec<NetId> = doc.selection.iter().filter(|t| !matches!(t, Target::Part(_)) || doc.selection.len() == 1).map(|t| doc.net_of(*t)).collect();
        let is_shown = |l: &&Link| chosen.contains(&l.net) || self.page_links.are_shown && !l.is_supply;
        self.page_links.all.iter().filter(is_shown).map(|l| (l.net, l.ends)).collect()
    }

    pub(crate) fn draw_links(&mut self) {
        let Some(pages) = self.doc.as_ref().and_then(|d| d.pages.as_ref()) else { return };
        let is_old = Weak::as_ptr(&self.page_links.nets) != Arc::as_ptr(&pages.nets) || self.page_links.sheet != pages.sheet;
        if is_old {
            let all = Links::find(pages);
            self.page_links = Links { nets: Arc::downgrade(&pages.nets), sheet: pages.sheet, all, ..self.page_links };
        }
        let chosen: Vec<NetId> = self.doc.iter().flat_map(|d| d.selection.iter().map(|t| d.net_of(*t))).collect();
        let light = self.ui.light;
        let lines = self.thin_lines().into_iter().map(|(net, ends)| match chosen.contains(&net) {
            true => (ends, 1.5, light.fade(0.8)),
            false => (ends, 1.0, theme::QUIET.fade(0.6)),
        });
        let lines: Vec<_> = lines.collect();
        self.draw_lines(lines);
    }

    /// Shows the lines of all signals, or only those of what is selected.
    pub(crate) fn links_or_not(&mut self) {
        self.page_links.are_shown ^= true;
        let words = match self.page_links.are_shown {
            true => say!("Thin lines show which places are joined by their names. Supplies have theirs while they are selected"),
            false => say!("Only what is selected shows where else its net is"),
        };
        self.tell(words, false);
    }
}
