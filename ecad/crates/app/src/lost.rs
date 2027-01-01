//! The voltage that a supply loses on its way through the copper, drawn in colours on that copper. It is one
//! of the two pictures beside the list of "Power and heat".

use crate::app::App;
use crate::document::Document;
use crate::plot::volts;
use crate::power::{Goal, GAP, Here, Power, STEP, View, head, row};
use crate::theme::{self, Color};
use crate::ui::{Area, Side, Ui, text};
use ecad_bench::{Lost, Mostly, Report, amps, color_of_loss, marks, three};
use ecad_board::{Layer, NetId};
use ecad_geom::{Rect, pt};

/// The most dots along the longer side of the picture of a whole net.
const DOTS: usize = 1600;
/// A dot may be so many pixels wide before what is in view is painted anew.
const COARSE: f64 = 1.6;
/// So many buttons for layers stand side by side.
const ABREAST: usize = 4;
/// What is lost is worth a word from this part of the supply on.
const MUCH: f64 = 0.03;

/// What of the copper is painted.
#[derive(Clone, PartialEq, Debug)]
pub(crate) struct Painted {
    net: NetId,
    layer: Option<Layer>,
    is_back: bool,
    /// The part that is painted finer, as the board is seen from near.
    near: Option<(Rect, f64)>,
}

fn on_scale(lost: f64, most: f64) -> Color {
    let [r, g, b] = color_of_loss(lost / most.max(1e-12)).map(|v| v as f32);
    Color::of([r, g, b, 1.0])
}

/// The net that is shown: the one that was picked, or the one that loses the most.
pub(crate) fn picked<'r>(report: &'r Report, doc: &Document, name: Option<&str>) -> Option<&'r Lost> {
    let own = |l: &&Lost| doc.board.nets.get(l.net.0 as usize).is_some_and(|n| Some(n.as_str()) == name);
    report.lost.iter().find(own).or_else(|| report.lost.first())
}

impl App {
    /// The net whose losses are drawn on the board.
    pub(crate) fn shown_loss(&self) -> Option<&Lost> {
        let doc = self.doc.as_ref().filter(|_| self.shows_power() && self.power.view == View::Lost)?;
        picked(self.power.report()?, doc, self.power.lost.as_deref())
    }

    /// The layers whose copper is seen, the nearest first.
    pub(crate) fn layers_of_loss(&self, lost: &Lost, is_back: bool) -> Vec<Layer> {
        let own = self.power.layer.filter(|l| lost.along(*l).is_some());
        let mut all: Vec<Layer> = lost.layers.iter().map(|l| l.layer).collect();
        if is_back {
            all.reverse();
        }
        own.map_or(all, |l| vec![l])
    }

    /// The volts that are lost up to what is under the pointer. `Some(None)` over copper that nothing
    /// joins to the supply.
    pub fn loss_here(&self) -> Option<Option<f64>> {
        let p = self.pointer.filter(|_| !self.in_space() && !self.over_ui())?;
        let lost = self.shown_loss()?;
        let [x, y] = self.camera.to_board(p);
        lost.at(pt(x as i32, y as i32), &self.layers_of_loss(lost, self.camera.flipped()))
    }

    /// The part of the board in view, if the picture of a whole net is too coarse for it.
    fn near(&self, area: Rect) -> Option<(Rect, f64)> {
        let length = |a: i32, b: i32| f64::from(b) - f64::from(a);
        let dot = length(area.min.x, area.max.x).max(length(area.min.y, area.max.y)) / DOTS as f64;
        let scale = self.camera.scale();
        if dot * scale < COARSE {
            return None;
        }
        let [w, h] = self.camera.size();
        let corners = [[0.0, 0.0], [w, h]].map(|p| self.camera.to_board(p));
        let (x, y) = ([corners[0][0], corners[1][0]], [corners[0][1], corners[1][1]]);
        let of = |v: [f64; 2]| (v[0].min(v[1]) as i32, v[0].max(v[1]) as i32);
        let ((left, right), (top, bottom)) = (of(x), of(y));
        Some((Rect { min: pt(left, top), max: pt(right, bottom) }, scale))
    }

    /// The picture of what is lost, if another one than before is asked for.
    pub(crate) fn new_loss(&mut self) -> bool {
        let is_back = self.camera.flipped();
        let Some(lost) = self.shown_loss() else { return false };
        let (area, net) = (lost.area(), lost.net);
        let now = self.near(area);
        let is_fine = |before: &Painted| match (&before.near, &now) {
            (None, None) => true,
            (Some((was, scale)), Some((is, now))) => {
                let holds = was.contains(is.min) && was.contains(is.max);
                holds && (0.5..2.0).contains(&(now / scale))
            }
            _ => false,
        };
        let layer = self.power.layer;
        let is_same = |p: &Painted| (p.net, p.layer, p.is_back) == (net, layer, is_back) && is_fine(p);
        if self.power.painted.as_ref().is_some_and(is_same) {
            return false;
        }
        // More than what is in view, so that not every step to the side needs a new one.
        let near = now.map(|(r, scale)| {
            let (w, h) = ((r.max.x - r.min.x) / 2, (r.max.y - r.min.y) / 2);
            (Rect { min: pt(r.min.x - w, r.min.y - h), max: pt(r.max.x + w, r.max.y + h) }, scale)
        });
        let layers = self.layers_of_loss(lost, is_back);
        let seen = near.map_or(Some(area), |(r, _)| overlap(r, area));
        let scene = seen.map(|seen| {
            let (area, picture) = lost.paint(&layers, seen, if near.is_some() { 2 * DOTS } else { DOTS });
            crate::power::scene_of(area, picture)
        });
        self.power.loss = scene.or_else(|| self.power.loss.take());
        self.power.painted = Some(Painted { net, layer, is_back, near });
        true
    }

    /// Marks the part that loses the most.
    pub(crate) fn mark_loss(&mut self) {
        let Some(lost) = self.shown_loss().filter(|_| !self.in_space()) else { return };
        let (Some(worst), Some(doc)) = (lost.to.first().copied(), self.doc.as_ref()) else { return };
        let Some(f) = doc.board.footprints.get(worst.part as usize) else { return };
        let on = f.pads.iter().find(|p| p.net == lost.net);
        let at = on.map_or(f.transform.translate, |p| p.position);
        let words = format!("{} less at {}", volts(worst.volts.abs()), f.reference());
        let words = if lost.volts == 0.0 { words.replace("less", "more") } else { words };
        self.ring(at, &words);
    }
}

/// What of a net is lost up to a place, on the scale and in words.
pub(crate) fn said(lost: &Lost, here: Option<f64>) -> (Option<f64>, String) {
    match here {
        None => (None, "Nothing joins this copper to it".to_owned()),
        Some(v) if lost.volts == 0.0 => (here, format!("{} more here", volts(v))),
        Some(v) => (here, format!("{} lost here", volts(v))),
    }
}

/// Where most of it is lost, in words.
fn mostly(mostly: Mostly, doc: &Document) -> String {
    match mostly {
        Mostly::Tracks { layer, width } => {
            format!("tracks of {} mm on {}", three(width), doc.layer_in_words(layer))
        }
        Mostly::Vias => "vias".to_owned(),
        Mostly::Areas => "copper areas".to_owned(),
    }
}

impl Power {
    /// The colours with their volts, and a mark at those under the pointer.
    pub(crate) fn scale_of_loss(ui: &mut Ui, area: Area, lost: &Lost, here: Here) {
        let most = lost.most.max(1e-9);
        let marks = marks(most).into_iter().map(|v| (v, volts(v))).collect();
        crate::power::bar(ui, area, &|part| on_scale(part, 1.0), &|v| v / most, here, marks);
    }

    /// The nets with what each of them loses, and all about the one that is picked.
    pub(crate) fn losses(&mut self, ui: &mut Ui, at: Area, y: &mut f32, doc: &Document, report: &Report) -> Option<Goal> {
        let mut goal = None;
        let (body, small) = (text(theme::BODY, theme::TEXT), text(theme::SMALL, theme::QUIET));
        let is_there = |part: u32| (part as usize) < doc.board.footprints.len();
        let has_net = |net: NetId| (net.0 as usize) < doc.board.nets.len();
        let name = |part: u32| doc.board.footprints[part as usize].reference();
        let says = |ui: &mut Ui, y: &mut f32, words: &str| {
            let place = Area::new(at.x + 14.0, *y, at.w - 28.0, 1e4);
            *y += ui.paragraph(place, words, STEP, small) + GAP;
        };
        let all: Vec<&Lost> = report.lost.iter().filter(|l| has_net(l.net) && l.to.first().is_some_and(|r| is_there(r.part))).collect();
        if all.is_empty() {
            says(ui, y, "No supply carries enough current for its copper to matter, or no copper joins its parts yet.");
        }
        let now = picked(report, doc, self.lost.as_deref()).map(|l| l.net);
        if !all.is_empty() {
            head(ui, at, y, "Lost on the way, all at their most", Some(all.len()));
        }
        self.losing.clear();
        for lost in &all {
            let worst = lost.to[0];
            let is_now = now == Some(lost.net);
            let (mut inner, clicked) = row(ui, at, y, theme::ROW, ("loss", lost.net.0));
            if is_now {
                ui.fill(Area { x: at.x, w: at.w, ..inner }, 0.0, theme::PRESSED);
            }
            let middle = [inner.x + inner.w / 2.0, inner.y + inner.h / 2.0];
            self.losing.push((doc.net_name(lost.net).to_owned(), middle.map(|v| f64::from(v * ui.scale))));
            if clicked {
                self.lost = Some(doc.net_name(lost.net).to_owned());
                self.layer = None;
            }
            let part = worst.volts.abs() / lost.volts.abs();
            let share = if lost.volts == 0.0 { String::new() } else { format!("{} %", three(100.0 * part)) };
            let color = if part.is_finite() && part > MUCH { theme::WARNING } else { theme::QUIET };
            ui.text(inner.cut_right(54.0), Side::Right, &share, text(theme::SMALL, color));
            ui.text(inner.cut_right(118.0), Side::Right, &format!("{} at {}", volts(worst.volts.abs()), name(worst.part)), small);
            inner.cut_right(4.0);
            ui.text(inner, Side::Left, &doc.net_shown(lost.net), if is_now { body.medium() } else { body });
        }
        if let Some(lost) = all.iter().find(|l| Some(l.net) == now).filter(|l| is_there(l.from)) {
            let (shown, worst) = (doc.net_shown(lost.net), lost.to[0]);
            head(ui, at, y, &shown, None);
            let place = mostly(lost.mostly, doc);
            let words = if lost.volts == 0.0 {
                format!(
                    "At {} the ground is {} above that of {}, where its current goes back to. Mostly by {place}.",
                    name(worst.part), volts(worst.volts.abs()), name(lost.from)
                )
            } else {
                let left = three(lost.volts + worst.volts);
                let short = volts(worst.volts.abs());
                let arrive = match left == three(lost.volts) {
                    true => format!("{short} less arrive at {}", name(worst.part)),
                    false => format!("{left} V arrive at {}, {short} less", name(worst.part)),
                };
                format!(
                    "{} gives {} V, and {arrive}. Most of it is lost in {place}. The copper gets {} of heat from it.",
                    name(lost.from), three(lost.volts), amps(lost.watts).replace('A', "W")
                )
            };
            says(ui, y, &words);
            let mut choices: Vec<(String, Option<Layer>)> = vec![("All".to_owned(), None)];
            choices.extend(lost.layers.iter().map(|l| (doc.layer_name(l.layer), Some(l.layer))));
            if choices.len() > 2 {
                for (i, own) in choices.chunks(ABREAST).enumerate() {
                    // All buttons have the same width.
                    let w = (at.w - 28.0) * own.len() as f32 / ABREAST.min(choices.len()) as f32;
                    let place = Area::new(at.x + 14.0, *y, w, theme::BUTTON);
                    *y += theme::BUTTON + 4.0;
                    if let Some(layer) = ui.one_of(&format!("layer of loss {i}"), place, own, self.layer) {
                        self.layer = layer;
                    }
                }
                *y += GAP;
            }
            head(ui, at, y, "What each part is short of", Some(lost.to.len()));
            for r in lost.to.iter().filter(|r| is_there(r.part)) {
                let (mut inner, clicked) = row(ui, at, y, theme::ROW, ("short", r.part));
                if clicked {
                    goal = Some(Goal::Part(r.part));
                }
                let sign = inner.cut_left(18.0);
                let dot = Area::new(sign.x, sign.y + sign.h / 2.0 - 5.0, 10.0, 10.0);
                ui.frame(dot, 2.0, on_scale(r.volts.abs(), lost.most), theme::CONTROL);
                ui.text(inner.cut_right(66.0), Side::Right, &volts(r.volts.abs()), body);
                ui.text(inner.cut_right(70.0), Side::Right, &amps(r.amps.abs()), small);
                ui.text(inner.cut_left(50.0), Side::Left, name(r.part), body);
                inner.cut_right(4.0);
                ui.text(inner, Side::Left, doc.board.footprints[r.part as usize].value(), small);
            }
            let apart: Vec<&str> = lost.apart.iter().filter(|p| is_there(**p)).map(|p| name(*p)).collect();
            if !apart.is_empty() {
                says(ui, y, &format!("No copper reaches {}, so nothing is known about what is lost there.", apart.join(", ")));
            }
            crate::sure::show(ui, at.inset(14.0, 0.0), y, ecad_bench::trust::Kind::Lost);
        }
        goal
    }
}

/// What two boxes share.
fn overlap(a: Rect, b: Rect) -> Option<Rect> {
    let min = pt(a.min.x.max(b.min.x), a.min.y.max(b.min.y));
    let max = pt(a.max.x.min(b.max.x), a.max.y.min(b.max.y));
    (min.x < max.x && min.y < max.y).then_some(Rect { min, max })
}
