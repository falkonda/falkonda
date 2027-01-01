//! The real program of the board, before and after a break: does it go on as before?

use super::{About, Cycles, DIP, Find, Scene, Weight};
use crate::live::{Doing, Live, Touch};
use crate::Bench;
use super::look::time;
use ecad_board::NetId;
use ecad_roles::PadRef;

/// How long a program gets to start, and for how long it is then looked at, in seconds. Many blink once a second.
const STARTS: f64 = 1.5;
const LOOKS: f64 = 2.0;
/// A pin that moves so many times less often than before doesn't do what it did.
const LESS: f64 = 0.3;

/// What a program does for a while.
struct Seen {
    does: Vec<(u32, Doing)>,
    /// How often the net of each pin went up or down.
    moves: Vec<usize>,
    said: Vec<(u32, usize)>,
}

fn look(live: &mut Live, nets: &[NetId]) -> Result<Seen, String> {
    let parts: Vec<u32> = live.processors().iter().map(|p| p.part).collect();
    for part in &parts {
        live.said(*part);
    }
    live.watch(nets);
    live.run(LOOKS)?;
    let count = |volts: &Vec<f64>| {
        let (low, high) = volts.iter().fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(*v), b.max(*v)));
        if high - low < 0.5 {
            return 0;
        }
        let mut is_high = None;
        let mut moves = 0;
        for v in volts {
            let now = match (v - low) / (high - low) {
                x if x > 0.6 => Some(true),
                x if x < 0.4 => Some(false),
                _ => is_high,
            };
            moves += usize::from(now != is_high && is_high.is_some());
            is_high = now;
        }
        moves
    };
    let moves = live.seen().volts.iter().map(count).collect();
    let said = parts.iter().map(|p| (*p, live.said(*p).len())).collect();
    Ok(Seen { does: live.processors().into_iter().map(|p| (p.part, p.does)).collect(), moves, said })
}

impl Bench<'_> {
    /// Takes the plugs of a running board out for the two breaks, and looks whether its programs go on as before.
    /// The processors have their programs already.
    pub fn programs_after(&self, live: &mut Live, cycles: &mut Cycles) -> Result<(), String> {
        let view = self.view();
        let own: Vec<u32> = live.processors().iter().filter(|p| p.does != Doing::Nothing).map(|p| p.part).collect();
        if own.is_empty() {
            return Ok(());
        }
        let parts: Vec<Option<u32>> = cycles.plugs.iter().map(|(i, _)| self.inputs[*i].part).collect();
        let nets: Vec<Option<NetId>> = cycles.plugs.iter().map(|(i, _)| Some(self.inputs[*i].net)).collect();
        let hands = live.hands();
        let is_one = |h: &crate::Hand| matches!(h.touch, Touch::Plug) && (h.part.is_some() && parts.contains(&h.part) || h.part.is_none() && nets.contains(&h.net));
        let plugs: Vec<usize> = hands.iter().enumerate().filter(|(_, h)| is_one(h)).map(|(i, _)| i).collect();
        if plugs.is_empty() {
            return Ok(());
        }
        let pads: Vec<PadRef> = live.pins().iter().filter(|p| own.contains(&p.pad.part)).map(|p| p.pad).collect();
        let mut nets: Vec<NetId> = pads.iter().map(|p| view.net(*p)).filter(|n| *n != NetId::NONE).collect();
        nets.sort();
        nets.dedup();
        live.run(STARTS)?;
        let before = look(live, &nets)?;
        for (scene, gap) in [(Scene::Dip, DIP), (Scene::Back, cycles.gap)] {
            plugs.iter().for_each(|p| live.set(*p, 0.0));
            live.run(gap)?;
            plugs.iter().for_each(|p| live.set(*p, 1.0));
            live.run(STARTS)?;
            let after = look(live, &nets)?;
            let mut is_fine = true;
            for part in &own {
                let who = view.name(*part);
                let does = |s: &Seen| s.does.iter().find(|d| d.0 == *part).map(|d| d.1.clone());
                let said = |s: &Seen| s.said.iter().find(|d| d.0 == *part).map_or(0, |d| d.1);
                let gone: Vec<&str> = (0..nets.len())
                    .filter(|i| before.moves[*i] >= 2 && (after.moves[*i] as f64) < LESS * before.moves[*i] as f64)
                    .filter(|i| view.on(nets[*i]).iter().any(|r| r.part == *part))
                    .map(|i| view.net_name(nets[i]))
                    .collect();
                let what = match (does(&before), does(&after)) {
                    (Some(Doing::Runs | Doing::Sleeps), Some(Doing::Lost(why))) => format!("its program goes wrong ({why})"),
                    (Some(Doing::Runs | Doing::Sleeps), Some(Doing::Held)) => "it stays in reset".to_owned(),
                    (Some(Doing::Runs | Doing::Sleeps), Some(Doing::Waits(pin))) => format!("it waits for a new program, as {pin} was low"),
                    _ if !gone.is_empty() => format!("{} moved before, and hardly moves now", gone.join(", ")),
                    _ if said(&before) > 0 && said(&after) == 0 => "it says nothing any more at its serial port".to_owned(),
                    _ => continue,
                };
                is_fine = false;
                cycles.finds.push(Find {
                    weight: Weight::Bad,
                    about: About::Program,
                    scenes: vec![scene],
                    part: Some(*part),
                    net: None,
                    beside: None,
                    text: format!("{} after a break of {}, {who} doesn't do what it did before: {what}.", time(STARTS), time(gap)),
                    cure: "Look at what the program waits for at its start. A watchdog starts it again if it hangs.".into(),
                    source: "",
                });
            }
            if is_fine {
                cycles.fine.push(format!("The program does the same again {} after a break of {}.", time(STARTS), time(gap)));
            }
        }
        cycles.finds.sort_by_key(|f| (f.weight, f.about));
        Ok(())
    }
}
