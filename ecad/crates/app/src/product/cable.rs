//! The part of the page about a cable: where it branches, what runs beside it in one bundle, how long each way is, the
//! colours of its wires, its picture, and its drawing for the workshop.

use ecad_say::{Said, Word, Name, code, say};
use super::{GAP, Joined, buttons, line, says, section, stepper};
use crate::app::{App, Request};
use crate::theme::{self, Color};
use crate::ui::{Area, Side, Ui, id, text};
use ecad_product::cables::{Harness, harnesses};
use ecad_product::plan::{self, Plan};
use ecad_product::{Color as Dye, End, Node, Whole, branch, partners};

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
}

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
    says(ui, at, y, &say!("This wire is {} ({}). Choose another colour", Word(&dye.name()), dye.code()), theme::QUIET);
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
    if page.product.links[link].colors.contains_key(pin) && buttons(ui, at, y, &[(code("usual colour").to_owned(), say!("Take the usual one"))]).is_some() {
        deeds.push(super::Deed::Cable(Do::Dye(link, pin.clone(), None)));
    }
    *y -= 20.0;
}

/// The lengths of a bundle, if the cable is in one. Gives whether it is.
pub(super) fn ways(ui: &mut Ui, at: Area, y: &mut f32, page: &Joined, link: usize, deeds: &mut Vec<super::Deed>) -> bool {
    let Some(b) = page.product.bundle_of(link) else { return false };
    let bundle = &page.product.bundles[b];
    let others: Vec<String> = page.product.cables_of(b).into_iter().filter(|l| *l != link).map(|l| page.product.links[l].title()).collect();
    let words = match &others[..] {
        [one] => say!("It is one cable with {one}, called {}", bundle.name),
        all => say!("It is one cable with {} others, called {}", all.len(), bundle.name),
    };
    says(ui, at, y, &words, theme::QUIET);
    for (i, w) in bundle.ways.iter().enumerate() {
        if let Some(way) = stepper(ui, at, y, Name(&w.title()), say!("{} mm", w.length_mm)) {
            let step = if ui.input.mods.shift { 1.0 } else { 10.0 };
            deeds.push(super::Deed::Cable(Do::Way(b, i, w.length_mm + way * step)));
        }
    }
    let long = page.product.links[link].cable().map_or(0.0, |c| c.length_mm);
    says(ui, at, y, &say!("Its own wires are {} long. With Shift the steps are small", super::length(long)), theme::FAINT);
    let row = Area { y: *y, h: theme::ROW, ..at };
    *y += theme::ROW + 4.0;
    if ui.check("a sleeve", row, say!("With a sleeve around the wires"), !bundle.is_bare) {
        deeds.push(super::Deed::Cable(Do::Sleeve(b, bundle.is_bare)));
    }
    true
}

/// What else can be done with a cable.
pub(super) fn more(ui: &mut Ui, at: Area, y: &mut f32, page: &Joined, link: usize, deeds: &mut Vec<super::Deed>) {
    let product = &page.product;
    let own = &product.links[link];
    section(ui, at, y, say!("One cable for several boards"));
    says(ui, at, y, say!("It can branch and go to one more board, or run in one bundle with other cables"), theme::QUIET);
    let ends = own.ends.clone().map(|e| (format!("branch at {e}"), say!("Branch from {e}…")));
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
        if line(ui, at, y, "tie", &say!("Tie together with {title}"), "", None) {
            deeds.push(super::Deed::Cable(Do::Tie(vec![link, *l])));
        }
    }
    let mut all = Vec::new();
    if near.len() > 1 {
        all.push((code("tie all").to_owned(), say!("Tie all together"), Do::Tie(near.iter().copied().chain([link]).collect())));
    }
    if let Some(b) = bundle {
        let is_shared = product.shared().values().any(|s| s.contains(&link));
        if !is_shared {
            all.push(("loosen".to_owned(), say!("Take it out of the bundle"), Do::Loosen(link)));
        }
        if product.shared().is_empty() {
            all.push(("untie".to_owned(), say!("Untie all"), Do::Untie(b)));
        }
    }
    if !all.is_empty() {
        *y += 4.0;
        let labels: Vec<(String, Said)> = all.iter().map(|a| (a.0.clone(), a.1.clone())).collect();
        if let Some(k) = buttons(ui, at, y, &labels) {
            deeds.push(super::Deed::Cable(all.swap_remove(k).2));
        }
    }
    section(ui, at, y, say!("For the workshop"));
    says(ui, at, y, say!("One sheet with pins, colours, cut lengths and what to order. All files have it, too"), theme::QUIET);
    if buttons(ui, at, y, &[(code("draw the cable").to_owned(), say!("Save its drawing"))]).is_some() {
        deeds.push(super::Deed::Cable(Do::Draw(link)));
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
        let about = say!("Cable {}, {} wires", h.name, h.runs.len());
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
                page.trouble = why.map(Said::from).or(page.trouble.take());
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
            Do::Draw(link) => {
                let whole = Whole::new(&page.product, page.members());
                let Some(h) = harnesses(&whole).into_iter().find(|h| h.links.contains(&link)) else { return };
                let stem = page.file.file_stem().unwrap_or_default().to_string_lossy().into_owned();
                let file = page.file.with_file_name(format!("{stem} cable {}.pdf", h.name));
                match ecad_save::write(&file, ecad_drawing::as_pdf(&plan::sheets(&whole, &h, &plan::today()))) {
                    Ok(()) => {
                        self.tell(say!("The drawing of {} is written next to the product", h.name), false);
                        self.requests.push(Request::Show(file));
                    }
                    Err(e) => page.trouble = Some(say!("The drawing could not be written: {}", crate::unread::unwritten(&e).english())),
                }
            }
        }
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
            Err(why) => page.trouble = Some(why.into()),
        }
    }
}

/// The plugs that a cable could go to as well.
pub(super) fn goes_too(ui: &mut Ui, at: Area, y: &mut f32, page: &Joined, end: &End, deeds: &mut Vec<super::Deed>) {
    section(ui, at, y, &say!("Where else does the cable at {end} go?"));
    says(ui, at, y, say!("Each pin goes where the net has the same name. A supply, its ground and a bus go to both"), theme::QUIET);
    let whole = Whole::new(&page.product, page.members());
    let all = partners(&whole, end);
    if all.is_empty() {
        says(ui, at, y, say!("The other boards have no free plug"), theme::TEXT);
    }
    for o in all.iter().take(super::BEST) {
        let other = if o.link.ends[0] == *end { &o.link.ends[1] } else { &o.link.ends[0] };
        let note = if o.named > 0 { say!("{} of {} named pins agree", o.agree, o.named) } else { Said::default() };
        if line(ui, at, y, code("branch to"), Name(&other.to_string()), &note, None) {
            deeds.push(super::Deed::Join(vec![o.link.clone()]));
        }
    }
    *y += 4.0;
    if buttons(ui, at, y, &[(code("pick none").to_owned(), say!("Cancel"))]).is_some() {
        deeds.push(super::Deed::Pick(None));
    }
}
