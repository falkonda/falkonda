//! How often can the load come? Worked out from what the strength answer kept, so another number of times is no new question for it.
use crate::{Answer, Ask, Place};
use app_doc::tired::{LARGER, SURE, surface, thread_lasts};
use app_doc::trial::Comes;

/// Where a body gets tired first: N/mm² by which the load changes the stress there, what pulls there before it comes and while it is
/// there, less than nothing if it presses.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tire { pub place: Place, pub moves: f64, pub before: f64, pub during: f64 }
pub type Tires = Vec<Tire>;

/// What gives way first when the load comes again and again.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Weak { Place(Place), /** By its number in the answer. */ Screw(usize) }
#[derive(Clone, Debug, PartialEq)]
pub struct Life {
    pub weak: Weak,
    /// How often the load comes until a crack begins; without end if it never does.
    pub times: f64,
    /// How many times larger the load may be so that it can come as often as asked.
    pub room: f64,
    /// The numbers of a material were guessed from its strength.
    pub guess: bool,
    /// N/mm² to and fro there, and what pulls all the time.
    pub sways: f64, pub steady: f64,
    /// Bodies about which nobody can say it.
    pub unknown: Vec<usize>,
}

impl Ask {
    /// None: the load comes only once, or nothing here has numbers for it.
    pub fn life(&self, a: &Answer) -> Option<Life> {
        let c = self.trial.case()?;
        let s = a.strain.as_ref()?;
        if c.comes == Comes::Once { return None; }
        let k = self.times();
        let half = c.comes == Comes::Pulses;
        let mut unknown = vec![];
        let mut worst: Option<Life> = None;
        let mut put = |l: Life| if worst.as_ref().is_none_or(|w| (l.times, l.room) < (w.times, w.room)) { worst = Some(l); };
        for t in &s.tires {
            let Some(m) = self.bodies[t.place.body].material.tires() else { unknown.push(t.place.body); continue };
            let (sways, steady) = if half { (t.moves / 2.0, (t.before + t.during) / 2.0) } else { (t.moves, t.before) };
            let left = surface(self.trial.skin, m.breaks) * LARGER * SURE;
            // the pull of the screws does not grow with the load
            let own = (steady - t.before) * k;
            let at = |f: f64| m.lasts(sways * k * f, t.before + own * f, left);
            put(Life { weak: Weak::Place(t.place), times: at(1.0), room: room(&at, c.often.min(if m.ever { f64::INFINITY } else { m.often })), guess: m.guess, sways: sways * k, steady: t.before + own, unknown: vec![] });
        }
        for (i, b) in a.bolts.iter().enumerate().filter(|b| b.1.grips && b.1.sways > 0.0) {
            let sways = if half { b.sways / 2.0 } else { b.sways };
            let at = |f: f64| thread_lasts(b.d, sways * f);
            put(Life { weak: Weak::Screw(i), times: at(1.0), room: room(&at, c.often), guess: false, sways, steady: b.tight / b.area, unknown: vec![] });
        }
        worst.map(|w| Life { unknown, ..w })
    }
}
/// The largest factor with which it still comes `often`.
fn room(at: &dyn Fn(f64) -> f64, often: f64) -> f64 {
    let (mut lo, mut hi) = (1e-6, 1e6);
    if at(lo) < often { return 0.0; }
    if at(hi) >= often { return f64::INFINITY; }
    for _ in 0..80 { let m = f64::sqrt(lo * hi); if at(m) >= often { lo = m; } else { hi = m; } }
    lo
}
