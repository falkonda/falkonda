//! The part of the page about a cable: where it branches, what runs beside it in one bundle, how long each way is, the
//! colours of its wires, its picture, and its drawing for the workshop.

use super::{GAP, Joined, buttons, line, says, section, stepper};
use crate::app::{App, Request};
use crate::theme::{self, Color};
use crate::ui::{Area, Side, Ui, id, text};
use ecad_product::cables::{Foot, Harness, harnesses};
use ecad_product::plan::{self, Plan};
use crate::line::Line;
use crate::parts::{FAULT, answered};
use ecad_product::{By, Color as Dye, End, Made, Node, Shield, Warmth, Whole, branch, partners, warm, workshop};
use std::path::{Path, PathBuf};
use std::sync::mpsc::channel;

/// Room for the colour of a wire beside its pins.
pub(super) const SWATCH: f32 = 26.0;
/// More wires than these are drawn closer together.
const LOOSE: f32 = 2.6;

/// Something that was clicked.
pub(super) enum Do {
    /// Waits for the plug that a cable is to go to as well.
    Pick(End),
    Tie(Vec<usize>),
    Untie(usize),
    /// Out of its bundle.
    Loosen(usize),
    Way(usize, usize, f64),
    Sleeve(usize, bool),
    /// Shows the colours for a wire of the chosen cable, or puts them away.
    Colours(Option<usize>),
    Dye(usize, String, Option<Dye>),
    Draw(usize),
    /// Everything for whoever makes the cables.
    Sew,
    /// Asks for a file with cables.
    Take,
    Shield(usize, Shield),
    /// Which wires are twisted with each other, or the usual ones.
    Twist(usize, Option<Vec<[String; 2]>>),
    Warmth(Warmth),
    /// Types what to order for a plug, or not after all.
    Order(Option<(End, Piece)>),
    /// What is typed is right.
    Ordered,
}

/// What a plug is made of.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Piece {
    Housing,
    Contact,
    Seal,
    Blank,
}

const PIECES: [(Piece, &str); 4] = [(Piece::Housing, "Housing"), (Piece::Contact, "Contact"), (Piece::Seal, "Seal for a wire"), (Piece::Blank, "Seal for an empty place")];

impl Piece {
    fn of(self, made: &mut Made) -> &mut String {
        match self {
            Piece::Housing => &mut made.housing,
            Piece::Contact => &mut made.contact,
            Piece::Seal => &mut made.seal,
            Piece::Blank => &mut made.blank,
        }
    }
}

/// An order number that somebody types.
pub(super) struct Typed {
    end: End,
    piece: Piece,
    pub(super) line: Line,
}

/// The folder with all for the workshop, and what to know of it.
pub(super) type Sewn = Result<(PathBuf, usize, Vec<String>), String>;

fn paint([r, g, b]: [f32; 3]) -> Color {
    Color::of([r, g, b, 1.0])
}

/// A piece of wire in its colour, with its stripe.
fn swatch(ui: &mut Ui, at: Area, dye: Dye, is_lit: bool) {
    let (base, stripe) = dye.looks();
    ui.frame(at, theme::SMALL_RADIUS, paint(base), if is_lit { theme::TEXT } else { theme::CONTROL });
    if let Some(stripe) = stripe {
        ui.fill(at.inset(2.0, at.h * 0.36), 0.0, paint(stripe));
    }
}

/// The colour beside a wire, and below it all others once it was clicked.
pub(super) fn colour(ui: &mut Ui, at: Area, y: &mut f32, page: &Joined, link: usize, wire: usize, deeds: &mut Vec<super::Deed>) {
    let Some(dye) = page.now.colors.get(link).and_then(|c| *c.get(wire)?) else { return };
    let is_open = page.dyeing == Some(wire);
    let place = Area { x: at.x + at.w - 20.0, y: *y + 3.0, w: 20.0, h: 14.0 };
    let r = ui.sense(id(&*format!("colour of wire {link} {wire}")), place.inset(-3.0, -3.0));
    swatch(ui, place, dye, r.hovered || is_open);
    if r.clicked {
        deeds.push(super::Deed::Cable(Do::Colours(Some(wire).filter(|_| !is_open))));
    }
    if !is_open {
        return;
    }
    *y += 24.0;
    let pin = &page.now.links[link].wires[wire].numbers[0];
    says(ui, at, y, &format!("This wire is {} ({}). Choose another colour", dye.name(), dye.code()), theme::QUIET);
    let all: Vec<Dye> = Dye::all().collect();
    let wide = (at.w / all.len() as f32).min(28.0);
    for (i, d) in all.into_iter().enumerate() {
        let place = Area { x: at.x + i as f32 * wide, y: *y, w: wide - 5.0, h: 20.0 };
        let r = ui.sense(id(&*format!("colour {}", d.name())), place);
        swatch(ui, place, d, r.hovered || d == dye);
        if r.clicked {
            deeds.push(super::Deed::Cable(Do::Dye(link, pin.clone(), Some(d))));
        }
    }
    *y += 28.0;
    if page.product.links[link].colors.contains_key(pin) && buttons(ui, at, y, &[("usual colour".to_owned(), "Take the usual one".to_owned())]).is_some() {
        deeds.push(super::Deed::Cable(Do::Dye(link, pin.clone(), None)));
    }
    twisted(ui, at, y, page, link, pin, deeds);
    *y -= 20.0;
}

/// Which pairs of a cable are twisted, by their pins at its first plug.
fn pairs(page: &Joined, link: usize) -> Vec<[String; 2]> {
    if let Some(chosen) = &page.product.links[link].twists {
        return chosen.clone();
    }
    let Some(h) = page.now.cables.iter().find(|h| h.links.contains(&link)) else { return Vec::new() };
    let first = &page.product.links[link].ends[0];
    let pin = |r: &ecad_product::cables::Run| r.feet.iter().find_map(|f| if let Foot::Pin(e, pin) = f { (e == first).then(|| pin.clone()) } else { None });
    let own = h.runs.iter().filter(|r| r.links.contains(&link));
    own.filter(|r| r.twisted > Some(r.number)).filter_map(|r| Some([pin(r)?, pin(h.runs.iter().find(|o| Some(o.number) == r.twisted)?)?])).collect()
}

/// The wire that this one is twisted with, and others that it could be.
fn twisted(ui: &mut Ui, at: Area, y: &mut f32, page: &Joined, link: usize, pin: &str, deeds: &mut Vec<super::Deed>) {
    let all = pairs(page, link);
    let other = all.iter().find(|p| p.iter().any(|q| q == pin)).map(|p| if p[0] == pin { &p[1] } else { &p[0] });
    let without = || all.iter().filter(|p| p.iter().all(|q| q != pin)).cloned();
    let mut choices: Vec<(String, String, Option<Vec<[String; 2]>>)> = Vec::new();
    match other {
        Some(other) => {
            says(ui, at, y, &format!("It is twisted with the wire at pin {other}"), theme::QUIET);
            choices.push(("untwist".to_owned(), "Don’t twist it".to_owned(), Some(without().collect())));
        }
        None => {
            says(ui, at, y, "Twist it with the wire at pin", theme::QUIET);
            let free = page.now.links[link].wires.iter().map(|w| &w.numbers[0]).filter(|q| *q != pin && !all.iter().flatten().any(|p| p == *q));
            choices.extend(free.take(24).map(|q| (format!("twist with {q}"), q.clone(), Some(without().chain([[pin.to_owned(), q.clone()]]).collect()))));
        }
    }
    if page.product.links[link].twists.is_some() {
        choices.push(("usual twists".to_owned(), "Take the usual pairs".to_owned(), None));
    }
    let labels: Vec<(String, String)> = choices.iter().map(|c| (c.0.clone(), c.1.clone())).collect();
    if let Some(k) = buttons(ui, at, y, &labels) {
        deeds.push(super::Deed::Cable(Do::Twist(link, choices.swap_remove(k).2)));
    }
}

/// The lengths of a bundle, if the cable is in one. Gives whether it is.
pub(super) fn ways(ui: &mut Ui, at: Area, y: &mut f32, page: &Joined, link: usize, deeds: &mut Vec<super::Deed>) -> bool {
    let Some(b) = page.product.bundle_of(link) else { return false };
    let bundle = &page.product.bundles[b];
    let others: Vec<String> = page.product.cables_of(b).into_iter().filter(|l| *l != link).map(|l| page.product.links[l].title()).collect();
    let words = match &others[..] {
        [one] => format!("It is one cable with {one}, called {}", bundle.name),
        all => format!("It is one cable with {} others, called {}", all.len(), bundle.name),
    };
    says(ui, at, y, &words, theme::QUIET);
    for (i, w) in bundle.ways.iter().enumerate() {
        if let Some(way) = stepper(ui, at, y, &w.title(), &format!("{} mm", w.length_mm)) {
            let step = if ui.input.mods.shift { 1.0 } else { 10.0 };
            deeds.push(super::Deed::Cable(Do::Way(b, i, w.length_mm + way * step)));
        }
    }
    let long = page.product.links[link].cable().map_or(0.0, |c| c.length_mm);
    says(ui, at, y, &format!("Its own wires are {} long. With Shift the steps are small", super::length(long)), theme::FAINT);
    let row = Area { y: *y, h: theme::ROW, ..at };
    *y += theme::ROW + 4.0;
    if ui.check("a sleeve", row, "With a sleeve around the wires", !bundle.is_bare) {
        deeds.push(super::Deed::Cable(Do::Sleeve(b, bundle.is_bare)));
    }
    true
}

/// What else can be done with a cable.
pub(super) fn more(ui: &mut Ui, at: Area, y: &mut f32, page: &Joined, link: usize, ordering: &mut Option<Typed>, deeds: &mut Vec<super::Deed>) {
    let product = &page.product;
    let own = &product.links[link];
    section(ui, at, y, "One cable for several boards");
    says(ui, at, y, "It can branch and go to one more board, or run in one bundle with other cables", theme::QUIET);
    let ends = own.ends.clone().map(|e| (format!("branch at {e}"), format!("Branch from {e}…")));
    if let Some(k) = buttons(ui, at, y, &ends) {
        deeds.push(super::Deed::Cable(Do::Pick(own.ends[k].clone())));
    }
    let bundle = product.bundle_of(link);
    let boards: Vec<&str> = match bundle {
        Some(b) => product.cables_of(b).into_iter().flat_map(|l| &product.links[l].ends).map(|e| &*e.board).collect(),
        None => own.ends.iter().map(|e| &*e.board).collect(),
    };
    let is_near = |l: &usize| *l != link && product.links[*l].cable().is_some() && (bundle.is_none() || product.bundle_of(*l) != bundle) && product.links[*l].ends.iter().any(|e| boards.contains(&&*e.board));
    let near: Vec<usize> = (0..product.links.len()).filter(is_near).collect();
    for l in &near {
        let title = product.links[*l].title();
        if line(ui, at, y, "tie", &format!("Tie together with {title}"), "", None) {
            deeds.push(super::Deed::Cable(Do::Tie(vec![link, *l])));
        }
    }
    let mut all = Vec::new();
    if near.len() > 1 {
        all.push(("tie all".to_owned(), "Tie all together".to_owned(), Do::Tie(near.iter().copied().chain([link]).collect())));
    }
    if let Some(b) = bundle {
        let is_shared = product.shared().values().any(|s| s.contains(&link));
        if !is_shared {
            all.push(("loosen".to_owned(), "Take it out of the bundle".to_owned(), Do::Loosen(link)));
        }
        if product.shared().is_empty() {
            all.push(("untie".to_owned(), "Untie all".to_owned(), Do::Untie(b)));
        }
    }
    if !all.is_empty() {
        *y += 4.0;
        let labels: Vec<(String, String)> = all.iter().map(|a| (a.0.clone(), a.1.clone())).collect();
        if let Some(k) = buttons(ui, at, y, &labels) {
            deeds.push(super::Deed::Cable(all.swap_remove(k).2));
        }
    }
    section(ui, at, y, "For the workshop");
    says(ui, at, y, "Plugs seen from their wires, colours, cut lengths and what to order", theme::QUIET);
    let all = [("draw the cable".to_owned(), "Save its drawing".to_owned()), ("sew all".to_owned(), "Save everything, for all cables".to_owned())];
    match buttons(ui, at, y, &all) {
        Some(0) => deeds.push(super::Deed::Cable(Do::Draw(link))),
        Some(_) => deeds.push(super::Deed::Cable(Do::Sew)),
        None => {}
    }
    section(ui, at, y, "Shield");
    says(ui, at, y, "A braid around the wires keeps noise in and out. Where does it go to the ground?", theme::QUIET);
    let now = own.cable().map(|c| c.shield).unwrap_or_default();
    let ends = own.ends.clone().map(|e| e.to_string());
    let [a, b] = ends;
    let choices = [("None".to_owned(), Shield::None), (a, Shield::First), (b, Shield::Second), ("Both".to_owned(), Shield::Both)];
    if let Some(to) = ui.one_of("shield", Area { y: *y, h: 30.0, ..at }, &choices, now) {
        deeds.push(super::Deed::Cable(Do::Shield(link, to)));
    }
    *y += 30.0 + GAP;
    section(ui, at, y, "How warm the cables get");
    let heat = product.warmth;
    for (name, value, change) in [("Around them", heat.around, 0), ("Their copper at most", heat.most, 1)] {
        if let Some(way) = stepper(ui, at, y, name, &format!("{value:.0} °C")) {
            let step = way * if ui.input.mods.shift { 1.0 } else { 5.0 };
            let next = if change == 0 { Warmth { around: heat.around + step, most: heat.most.max(heat.around + step + 5.0) } } else { Warmth { most: heat.most + step, ..heat } };
            deeds.push(super::Deed::Cable(Do::Warmth(next.tidy())));
        }
    }
    says(ui, at, y, &format!("This holds for all cables of the product, and the copper of the wires goes by it. Source: {}", warm::SOURCES), theme::FAINT);
    section(ui, at, y, "What to order for its plugs");
    for end in &own.ends {
        let plug = page.now.cables.iter().find_map(|h| h.plug(end));
        let Some(plug) = plug else { continue };
        says(ui, at, y, &end.to_string(), theme::TEXT);
        let [housing, contact] = plug.order.clone().unwrap_or_default();
        for ((piece, name), number) in PIECES.into_iter().zip([&housing, &contact, &plug.seal, &plug.blank]) {
            if let Some(typed) = ordering.as_mut().filter(|o| o.end == *end && o.piece == piece) {
                let mut row = Area { y: *y, h: 30.0, ..at };
                *y += 34.0;
                if ui.side_button("keep the order number", row.cut_right(64.0).inset(2.0, 2.0), "Keep") {
                    deeds.push(super::Deed::Cable(Do::Ordered));
                }
                let style = text(theme::BODY, theme::TEXT);
                ui.text(row.cut_left(150.0), Side::Left, name, style);
                ui.frame(row, theme::SMALL_RADIUS, theme::FIELD, ui.light);
                ui.typed(id("order number"), row.inset(8.0, 0.0), &mut typed.line, 20.0, style);
            } else if line(ui, at, y, &format!("order {end}"), name, if number.is_empty() { "–" } else { number }, None) {
                deeds.push(super::Deed::Cable(Do::Order(Some((end.clone(), piece)))));
            }
        }
    }
    says(ui, at, y, "Click one to type another order number. An empty one goes back to what is known", theme::FAINT);
}

/// What can be done with all cables at once.
pub(super) fn all_of_them(ui: &mut Ui, at: Area, y: &mut f32, page: &Joined, deeds: &mut Vec<super::Deed>) {
    section(ui, at, y, "Cables for the workshop");
    let mut all = Vec::new();
    if page.now.cables.is_empty() {
        says(ui, at, y, "Somebody has drawn your cables already? Take them from a table of wires (.csv) or a file of WireViz (.yml)", theme::QUIET);
    } else {
        says(ui, at, y, "Drawings, a table of every wire, what to order, a board to lay each cable on in its size, and what to test", theme::QUIET);
        all.push(("sew all".to_owned(), if page.sewing.is_some() { "Saving…" } else { "Save everything" }.to_owned(), Do::Sew));
    }
    all.push(("take cables".to_owned(), "Take cables from a file…".to_owned(), Do::Take));
    let labels: Vec<(String, String)> = all.iter().map(|a| (a.0.clone(), a.1.clone())).collect();
    if let Some(k) = buttons(ui, at, y, &labels) {
        deeds.push(super::Deed::Cable(all.swap_remove(k).2));
    }
}

/// The chosen cable from plug to plug, each wire in its colour.
pub(super) fn picture(ui: &mut Ui, area: Area, h: &Harness) {
    let plan = Plan::of(h);
    let style = text(theme::SMALL, theme::TEXT);
    let widest = |ui: &mut Ui, s: usize| plan.sides[s].iter().map(|e| ui.width(&e.to_string(), style)).fold(0.0, f32::max) + 22.0;
    let (left, right) = (area.x + widest(ui, 0), area.right() - widest(ui, 1));
    // The plugs of one side share its height.
    let heights = [0, 1].map(|s| (0..plan.sides[s].len()).map(|i| (i as f64 + 0.5) / plan.sides[s].len() as f64).collect::<Vec<f64>>());
    let places = plan.places(h, &heights);
    let on = |[x, y]: [f64; 2]| [left + (right - left) * x as f32, area.y + area.h * y as f32];
    for w in 0..h.tree.ways.len() {
        let Some((line, [a, b])) = Plan::line(h, &places, w) else { continue };
        let runs: Vec<Dye> = h.runs.iter().filter(|r| r.ways.contains(&w)).map(|r| r.color).collect();
        let step = LOOSE.min(18.0 / runs.len().max(1) as f32);
        for (i, dye) in runs.iter().enumerate() {
            let aside = (i as f32 - (runs.len() - 1) as f32 / 2.0) * step;
            let points: Vec<[f32; 2]> = line.iter().map(|p| on(*p)).map(|[x, y]| [x + aside, y + aside]).collect();
            for p in points.windows(2) {
                // Black would be lost on the dark ground, and yellow on the light one.
                let color = paint(dye.looks().0);
                let color = if color.contrast(theme::GROUND) < 1.6 { color.mix(theme::QUIET, 0.45) } else { color };
                ui.line(p[0], p[1], (step * 0.72).max(1.0), color);
            }
        }
        let (a, b) = (on(a), on(b));
        let words = super::length(h.tree.ways[w].length_mm);
        let wide = ui.width(&words, style) + 10.0;
        let place = Area::new((a[0] + b[0] - wide) / 2.0, a[1] - 9.0, wide, 18.0);
        ui.frame(place, 9.0, theme::PANEL, theme::PANEL_EDGE);
        ui.text(place, Side::Center, &words, style);
    }
    for (node, p) in &places {
        let at = on(*p);
        match node {
            Node::Knot(name) => {
                let place = Area::new(at[0] - 9.0, at[1] - 9.0, 18.0, 18.0);
                ui.frame(place, theme::SMALL_RADIUS, theme::PANEL, theme::CONTROL);
                ui.text(place, Side::Center, name, style);
            }
            Node::Plug(end) => {
                let is_left = p[0] < 0.5;
                let wide = ui.width(&end.to_string(), style) + 12.0;
                let place = Area::new(if is_left { at[0] - wide } else { at[0] }, at[1] - 9.0, wide, 18.0);
                ui.frame(place, theme::SMALL_RADIUS, theme::PANEL, theme::TEXT);
                ui.text(place, Side::Center, &end.to_string(), style);
            }
        }
    }
}

/// The room below the boards for the picture of the chosen cable, if one is chosen.
pub(super) fn below(ui: &mut Ui, rest: &mut Area, page: &Joined) {
    let Some(link) = page.chosen.filter(|_| !page.case.is_open) else { return };
    let Some(h) = page.now.cables.iter().find(|h| h.links.contains(&link)) else { return };
    let plugs = Plan::of(h).sides.iter().map(Vec::len).max().unwrap_or(1);
    let high = (46.0 + 30.0 * plugs as f32).clamp(84.0, rest.h * 0.4);
    let place = rest.cut_bottom(high);
    rest.cut_bottom(GAP);
    ui.frame(place, theme::SMALL_RADIUS, theme::GROUND, theme::PANEL_EDGE);
    ui.clipped(place, |ui| {
        let mut inner = place.inset(14.0, 8.0);
        let about = format!("Cable {}, {} wires", h.name, h.runs.len());
        ui.text(inner.cut_top(18.0), Side::Left, &about, text(theme::SMALL, theme::QUIET));
        picture(ui, inner, h);
    });
}

impl App {
    pub(super) fn do_with_cable(&mut self, page: &mut Joined, what: Do) {
        match what {
            Do::Pick(end) => {
                (page.picked, page.branching, page.chosen) = (Some(end.clone()), Some(end), None);
                page.follow();
                self.ui.scroll_by("product side", -1e9);
            }
            Do::Tie(all) => {
                let mut why = None;
                page.change(|p| why = p.tie(&all).err());
                page.trouble = why.or(page.trouble.take());
            }
            Do::Untie(b) => page.change(|p| p.untie(b)),
            Do::Loosen(link) => page.change(|p| _ = p.take_out(link)),
            Do::Way(b, way, mm) => page.change(|p| p.set_way(b, way, mm)),
            Do::Sleeve(b, is_on) => page.change(|p| p.bundles[b].is_bare = !is_on),
            Do::Colours(wire) => page.dyeing = wire,
            Do::Dye(link, pin, dye) => {
                page.dyeing = None;
                page.change(|p| match dye {
                    Some(d) => _ = p.links[link].colors.insert(pin, d),
                    None => _ = p.links[link].colors.remove(&pin),
                });
            }
            Do::Shield(link, to) => page.change(|p| {
                if let By::Cable(c) = &mut p.links[link].by {
                    c.shield = to;
                }
            }),
            Do::Twist(link, pairs) => page.change(|p| p.links[link].twists = pairs),
            Do::Warmth(heat) => page.change(|p| p.warmth = heat),
            Do::Order(what) => {
                page.ordering = what.map(|(end, piece)| {
                    let now = page.product.plugs.get(&end).cloned().unwrap_or_default();
                    let mut now = now;
                    Typed { line: Line::new(piece.of(&mut now).clone()), end, piece }
                });
            }
            Do::Ordered => {
                let Some(typed) = page.ordering.take() else { return };
                page.change(|p| {
                    let own = p.plugs.entry(typed.end).or_default();
                    typed.line.text().trim().clone_into(typed.piece.of(own));
                    p.plugs.retain(|_, m| !m.is_empty());
                });
            }
            Do::Take => self.requests.push(Request::ChooseCables(page.file.parent().map(Path::to_owned))),
            Do::Sew if page.sewing.is_some() => {}
            Do::Sew => {
                let whole = Whole::new(&page.product, page.members());
                let (made, name) = (harnesses(&whole), page.product.name.clone());
                let stem = page.file.file_stem().unwrap_or_default().to_string_lossy().into_owned();
                let folder = page.file.with_file_name(format!("{stem} cables"));
                let (send, sewing) = channel();
                let wake = self.wake.clone();
                self.compute.pool.spawn(move || {
                    let files = workshop::files(&name, &made, &plan::today());
                    let write = || {
                        std::fs::create_dir_all(&folder)?;
                        files.all.iter().try_for_each(|(name, bytes)| ecad_save::write(&folder.join(name), bytes))
                    };
                    let done = write().map_err(|e| crate::unread::unwritten(&e)).map(|()| (folder.clone(), files.all.len(), files.doubts));
                    if send.send(done).is_ok() {
                        wake();
                    }
                });
                page.sewing = Some(sewing);
            }
            Do::Draw(link) => {
                let whole = Whole::new(&page.product, page.members());
                let Some(h) = harnesses(&whole).into_iter().find(|h| h.links.contains(&link)) else { return };
                let stem = page.file.file_stem().unwrap_or_default().to_string_lossy().into_owned();
                let file = page.file.with_file_name(format!("{stem} cable {}.pdf", h.name));
                match ecad_save::write(&file, ecad_drawing::as_pdf(&plan::sheets(&page.product.name, &h, &plan::today()))) {
                    Ok(()) => {
                        self.tell(format!("The drawing of {} is written next to the product", h.name), false);
                        self.requests.push(Request::Show(file));
                    }
                    Err(e) => page.trouble = Some(format!("The drawing could not be written: {}", crate::unread::unwritten(&e))),
                }
            }
        }
    }

    /// Once everything for the workshop is written.
    pub(super) fn take_sewn(&mut self, page: &mut Joined) {
        let Some(done) = page.sewing.as_ref().and_then(answered) else { return };
        page.sewing = None;
        match done.unwrap_or_else(|| Err(FAULT.to_owned())) {
            Ok((folder, files, doubts)) => {
                let name = folder.file_name().unwrap_or_default().to_string_lossy().into_owned();
                self.tell(format!("{files} files for the workshop are in “{name}”, next to the product"), false);
                page.trouble = doubts.first().map(|d| if doubts.len() > 1 { format!("{d} And {} more", doubts.len() - 1) } else { d.clone() });
                self.requests.push(Request::Show(folder));
            }
            Err(why) => page.trouble = Some(format!("The files for the workshop could not be written: {why}")),
        }
    }

    /// Takes cables out of a table or a file of WireViz into the product that is shown. Tells whether one is.
    pub(crate) fn take_cables(&mut self, file: &Path) -> bool {
        let Some(mut page) = self.joined.take_if(|p| workshop::is_cables(file) && p.product.boards.len() > 1) else { return false };
        let members = page.members();
        let mut done = workshop::open(file);
        let mut taken = (Vec::new(), Vec::new());
        if let Ok(made) = &done {
            let mut why = None;
            page.change(|p| match p.take(&members, made) {
                Ok(t) => taken = t,
                Err(e) => why = Some(e),
            });
            if let Some(why) = why {
                done = Err(why);
            }
        }
        (page.picked, page.chosen, page.ordering) = (None, None, None);
        match done {
            Ok(_) => {
                let name = file.file_name().unwrap_or_default().to_string_lossy();
                let wires: usize = taken.0.iter().filter_map(|l| page.now.links.get(*l)).map(|l| l.wires.len()).sum();
                self.tell(format!("{} cables with {wires} wires are taken from “{name}”", taken.0.len()), false);
                if let Some(first) = taken.1.first() {
                    page.trouble = Some(first.clone());
                }
            }
            Err(why) => page.trouble = Some(format!("No cable was taken: {why}")),
        }
        self.joined = Some(page);
        true
    }

    /// Leads the cable of a plug to one more plug.
    pub(super) fn branch_to(&mut self, page: &mut Joined, from: &End, to: End) {
        let members = page.members();
        let near = page.product.links.iter().filter(|l| l.has(from)).find_map(|l| Some(l.cable()?.length_mm));
        let mut done = Err(String::new());
        page.change(|p| done = branch(p, &members, [from.clone(), to], near.unwrap_or(ecad_product::USUAL_LENGTH), None));
        (page.picked, page.branching, page.now.partners) = (None, None, Vec::new());
        match done {
            Ok(at) => page.chosen = Some(at),
            Err(why) => page.trouble = Some(why),
        }
    }
}

/// The plugs that a cable could go to as well.
pub(super) fn goes_too(ui: &mut Ui, at: Area, y: &mut f32, page: &Joined, end: &End, deeds: &mut Vec<super::Deed>) {
    section(ui, at, y, &format!("Where else does the cable at {end} go?"));
    says(ui, at, y, "Each pin goes where the net has the same name. A supply, its ground and a bus go to both", theme::QUIET);
    let whole = Whole::new(&page.product, page.members());
    let all = partners(&whole, end);
    if all.is_empty() {
        says(ui, at, y, "The other boards have no free plug", theme::TEXT);
    }
    for o in all.iter().take(super::BEST) {
        let other = if o.link.ends[0] == *end { &o.link.ends[1] } else { &o.link.ends[0] };
        let note = if o.named > 0 { format!("{} of {} named pins agree", o.agree, o.named) } else { String::new() };
        if line(ui, at, y, "branch to", &other.to_string(), &note, None) {
            deeds.push(super::Deed::Join(vec![o.link.clone()]));
        }
    }
    *y += 4.0;
    if buttons(ui, at, y, &[("pick none".to_owned(), "Cancel".to_owned())]).is_some() {
        deeds.push(super::Deed::Pick(None));
    }
}