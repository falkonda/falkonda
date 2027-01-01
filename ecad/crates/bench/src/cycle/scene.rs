//! Plays one scene, and reads what it asks for from the curves.

use super::{DIP, LEFT, Played, SLOW, Scene};
use crate::element::{Does, End};
use crate::time::{Feed, Made, Waits, solve};
use crate::view::is_supply_pin;
use crate::{Bench, State};
use ecad_board::NetId;
use ecad_copper::memory::Digest;
use ecad_roles::{NetKind, PadRef};
use ecad_schematic::PinKind;
use ecad_sim::Samples;
use std::collections::{BTreeSet, HashMap};

/// When the contact closes for the first time, in seconds.
const FIRST: f64 = 1e-5;
/// What three metres of cable add: two wires of 0.5 mm² beside each other have 0.5 µH and 0.07 Ω for each
/// metre, the thinner ones of USB more ohms.
const LONG: (f64, f64) = (0.15, 1.5e-6);
const LONG_USB: (f64, f64) = (0.35, 1e-6);
/// Steps of a scene, after which it is given up. The most that any of 90 public boards took was some 7,000.
const STEPS: usize = 30_000;
/// Points that are kept for a picture.
const KEPT: usize = 1500;

impl Bench<'_> {
    /// The nets that bring the supply of a part, without ground.
    pub(super) fn fed_by(&self, part: u32) -> Vec<NetId> {
        let view = self.view();
        let mut out: Vec<NetId> = Vec::new();
        let own = self.elements.iter().filter(|e| e.part == part);
        let loads = own.filter_map(|e| match e.does {
            Does::Load { .. } => e.ends[0].net(&view),
            _ => None,
        });
        out.extend(loads);
        let is_fed = |r: &PadRef| {
            (view.roles.pad(*r).pin == Some(PinKind::PowerIn) || is_supply_pin(&view.pin(*r))) && view.kind(*r) != NetKind::Ground
        };
        if out.is_empty() {
            out.extend(view.pads(part).filter(is_fed).map(|r| view.net(r)).filter(|n| *n != NetId::NONE));
        }
        out.sort();
        out.dedup();
        out
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn play(
        &self,
        scene: Scene,
        rest: &State,
        most: &State,
        waits: Waits,
        on: f64,
        gap: f64,
        plugs: &[usize],
        asked: &[super::look::Asked],
    ) -> Result<Played, String> {
        let view = self.view();
        let is_usb = plugs.iter().filter_map(|i| self.inputs[*i].part).any(|p| view.about(p).contains("USB"));
        let moves: Vec<f64> = match scene {
            Scene::Slow | Scene::Quick | Scene::Cable => vec![FIRST],
            Scene::Dip => vec![FIRST, on, on + DIP],
            Scene::Off => vec![FIRST, on],
            Scene::Back => vec![FIRST, on, on + gap],
        };
        let feed = Feed {
            moved: plugs.iter().map(|i| self.inputs[*i].element).collect(),
            gone: Default::default(),
            rise: if scene == Scene::Slow { SLOW } else { 0.0 },
            longer: match scene {
                Scene::Cable if is_usb => LONG_USB,
                Scene::Cable => LONG,
                _ => (0.0, 0.0),
            },
            until: match scene {
                Scene::Slow => SLOW + on,
                Scene::Quick | Scene::Cable => on,
                Scene::Dip | Scene::Back => moves[2] + on,
                Scene::Off => on + LEFT,
            },
            moves: moves.clone(),
        };
        let text = self.over_time(rest, most, waits, Made::Cycle(&feed));
        let mut nets: BTreeSet<NetId> = self.supplies(rest).iter().map(|s| s.net).collect();
        nets.extend(plugs.iter().map(|i| self.inputs[*i].net));
        nets.extend(asked.iter().flat_map(|a| a.nets()));
        let nets: Vec<NetId> = nets.into_iter().filter(|n| view.roles.kind(*n) != NetKind::Ground).collect();
        let nodes: Vec<String> = nets.iter().map(|n| End::Net(*n).node(&view, &HashMap::new())).collect();
        let sources: Vec<String> = plugs.iter().map(|i| format!("vs{}", self.inputs[*i].element)).collect();
        let key = Digest::new("cycle").all(&text).all(&nodes).all(&sources).done();
        let run = self.memory.or(key, || solve(&text, &nodes, &sources, STEPS));
        let (axis, samples) = run.as_ref().as_ref().map_err(|e: &String| e.clone())?;
        let of = |i: usize| match &samples[i] {
            Samples::Real(values) => values.clone(),
            Samples::Complex(_) => Vec::new(),
        };
        Ok(Played {
            scene,
            times: axis.iter().map(|t| t - FIRST).collect(),
            volts: nets.iter().enumerate().map(|(i, n)| (*n, of(i))).collect(),
            amps: plugs.iter().enumerate().map(|(k, i)| (*i, of(nets.len() + k).iter().map(|a| -a).collect())).collect(),
            moves: moves.iter().map(|t| t - FIRST).collect(),
        })
    }
}

impl Played {
    /// Until when the plug is in for the first time.
    pub(super) fn first_end(&self) -> f64 {
        self.moves.get(1).copied().unwrap_or(f64::INFINITY)
    }

    /// The times and voltages of a net from one time to another.
    pub(super) fn part(&self, net: NetId, from: f64, to: f64) -> impl Iterator<Item = (f64, f64)> + Clone + use<'_> {
        let volts = self.volts.get(&net).map_or(&[][..], |v| v);
        let (a, b) = (self.times.partition_point(|t| *t < from), self.times.partition_point(|t| *t <= to));
        let b = b.min(volts.len()).max(a.min(volts.len()));
        let a = a.min(b);
        self.times[a..b].iter().copied().zip(volts[a..b].iter().copied())
    }

    /// From when on a net has at least so much, and keeps it until the end of the span.
    pub(super) fn stays_above(&self, net: NetId, volts: f64, from: f64, to: f64) -> Option<f64> {
        let mut since = None;
        for (t, v) in self.part(net, from, to) {
            match v >= volts {
                true => since = since.or(Some(t)),
                false => since = None,
            }
        }
        since
    }

    /// When a net first gets above a voltage.
    pub(super) fn first_above(&self, net: NetId, volts: f64, from: f64, to: f64) -> Option<f64> {
        self.part(net, from, to).find(|p| p.1 > volts).map(|p| p.0)
    }

    /// When a net first is below a voltage, and stays there for so long.
    pub(super) fn first_below(&self, net: NetId, volts: f64, holds: f64, from: f64, to: f64) -> Option<f64> {
        let mut since: Option<f64> = None;
        for (t, v) in self.part(net, from, to) {
            match v < volts {
                true => {
                    let start = *since.get_or_insert(t);
                    if t - start >= holds {
                        return Some(t);
                    }
                }
                false => since = None,
            }
        }
        None
    }

    /// The same with fewer points, for a picture. Peaks stay.
    pub(super) fn thin(&self) -> Played {
        let count = self.times.len();
        if count <= KEPT {
            return self.clone();
        }
        // In each step the points where something is the highest or the lowest.
        let all: Vec<&Vec<f64>> = self.volts.values().chain(self.amps.values()).collect();
        let step = count.div_ceil(KEPT / 4);
        let mut keep: BTreeSet<usize> = [0, count - 1].into();
        for from in (0..count).step_by(step) {
            let to = (from + step).min(count);
            keep.insert(from);
            let moved = all.iter().max_by(|a, b| {
                let span = |v: &Vec<f64>| {
                    let own = &v[from..to];
                    own.iter().copied().fold(f64::MIN, f64::max) - own.iter().copied().fold(f64::MAX, f64::min)
                };
                span(a).total_cmp(&span(b))
            });
            if let Some(v) = moved {
                keep.extend((from..to).max_by(|a, b| v[*a].total_cmp(&v[*b])));
                keep.extend((from..to).min_by(|a, b| v[*a].total_cmp(&v[*b])));
            }
        }
        let of = |v: &Vec<f64>| -> Vec<f64> { keep.iter().map(|i| v[*i]).collect() };
        Played {
            scene: self.scene,
            times: of(&self.times),
            volts: self.volts.iter().map(|(n, v)| (*n, of(v))).collect(),
            amps: self.amps.iter().map(|(i, v)| (*i, of(v))).collect(),
            moves: self.moves.clone(),
        }
    }
}
