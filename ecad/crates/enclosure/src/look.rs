//! Everything that a look at a board in its case tells, in one list.

use ecad_say::{Said, say};
use crate::case::{Case, Piece};
use crate::clash::{Clash, clashes};
use crate::fitted::{Fitted, Seat};
use crate::inside::{Inside, Use};
use crate::matter::Matter;
use crate::meet::{Level, Meeting, meetings};
use crate::seat::{Found, How, seats};
use crate::setup::Setup;
use crate::tree::{P, add, dot, length, mul, sub};
use crate::want::{mm, wants};

/// What a finding is about.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum About {
    /// Where the board is, and what the case is made of.
    Place,
    /// A plug, a button, a lamp, a screen and its opening.
    Opening,
    /// Something is in the way of the case.
    Clash,
    /// A finger and the mains.
    Finger,
    /// Antennas in metal.
    Radio,
    Heat,
    /// Two boards and what is between them.
    Boards,
    /// A cable between two boards.
    Cable,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Finding {
    pub about: About,
    pub level: Level,
    /// One line that says it all.
    pub title: Said,
    /// What to do about it. Empty if there is nothing to do.
    pub help: Said,
    /// The part, by its number among the footprints.
    pub footprint: Option<usize>,
    /// Where it is, in the coordinates of the case.
    pub at: P,
    /// Its number among [`Look::meetings`].
    pub meeting: Option<usize>,
}

/// A board in its case, looked at from all sides.
#[derive(Clone, Debug)]
pub struct Look {
    /// All pieces of the file, also those that are the board: see [`Found::own`].
    pub case: Case,
    pub found: Found,
    /// Other places where the board would fit, for people to choose from.
    pub others: Vec<Found>,
    pub meetings: Vec<Meeting>,
    /// The worst first.
    pub findings: Vec<Finding>,
    /// Everything fits if the board is moved by this.
    pub shift: Option<P>,
}

impl Look {
    pub fn new(mut case: Case, fitted: &Fitted, setup: &Setup) -> Result<Look, Said> {
        let mut findings = Vec::new();
        materials(&mut case, setup)?;
        let wants = wants(fitted);
        let mut others = seats(&case, fitted, &wants);
        let found = match setup.seat {
            Some(seat) => {
                // The board that is drawn in the case is still no case.
                let own = others.iter().find(|f| matches!(f.how, How::Drawn(_))).map(|f| f.own.clone()).unwrap_or_default();
                Found { how: How::Told, own, is_sure: true, seat, ..others[0].clone() }
            }
            None => others.remove(0),
        };
        let seat = found.seat;
        let place = |level, title: Said, help: Said| Finding { about: About::Place, level, title, help, footprint: None, at: seat.origin, meeting: None };
        if found.how == How::Middle {
            findings.push(place(
                Level::Doubt,
                say!("Where the board belongs in the case is a guess"),
                say!("No posts of the case fit the screw holes of the board. Say where it is, or draw the board into the case and save both as STEP"),
            ));
        } else if !found.is_sure {
            findings.push(place(
                Level::Note,
                say!("The board also fits another way: this place was found {}", found.how.says(&case)),
                say!("Look whether it stands the right way round. If not, take the next place or turn it"),
            ));
        }
        let unknown = (0..case.pieces.len()).filter(|i| !found.own.contains(i)).any(|i| is_unknown(&case.pieces[i]));
        findings.extend(of_matter_if(unknown, seat.origin));
        findings.extend(bends(fitted, seat.origin));

        let meetings = meetings(&case, &seat, &wants, &found.own);
        let shift = shift(&meetings);
        if let Some(by) = shift {
            findings.push(place(
                Level::Doubt,
                say!("All openings are off the same way: the board may lie {} from where it was put here", mm(length(by))),
                say!("Move the board there, or look whether the case was drawn for an older version of it"),
            ));
        }
        findings.extend(meetings.iter().enumerate().map(|(i, m)| Finding {
            about: About::Opening,
            level: m.level,
            title: m.title.clone(),
            help: m.help.clone(),
            footprint: Some(m.footprint),
            at: m.at,
            meeting: Some(i),
        }));
        for c in clashes(&case, fitted, &seat, &found.own) {
            // One part, one line: that a button is under the lid says enough.
            match findings.iter_mut().find(|f| f.about == About::Opening && f.level == Level::Wrong && f.footprint == c.footprint) {
                Some(f) => f.help = and_deep(&f.help, c.deep),
                None => findings.push(of_clash(&case, c)),
            }
        }
        let bare = case.clone().without(&found.own);
        findings.extend(crate::risks::fingers(&bare, fitted, &seat));
        findings.extend(crate::risks::radios(&bare, fitted, &seat));
        findings.sort_by(|a, b| b.level.cmp(&a.level));
        Ok(Look { case, found, others, meetings, findings, shift })
    }

    /// The case as warmth sees it.
    pub fn inside(&self, fitted: &Fitted, setup: &Setup) -> Result<Inside, Said> {
        let number = |name: &String| {
            let of = fitted.board.footprints.iter().position(|f| f.reference() == name);
            of.ok_or_else(|| say!("There is no part {name} for a pad to the case"))
        };
        let pads = setup.pads.iter().map(number).collect::<Result<Vec<_>, _>>()?;
        let used = Use { up: setup.up, on_table: setup.on_table, fan: setup.fan, screws: setup.screws, pads };
        Ok(Inside::new(self.case.clone().without(&self.found.own), fitted, self.found.seat, used))
    }

    /// How many findings are as bad as this.
    pub fn count(&self, level: Level) -> usize {
        self.findings.iter().filter(|f| f.level == level).count()
    }
}

/// Says what the case is made of, by the words of a person.
pub(crate) fn materials(case: &mut Case, setup: &Setup) -> Result<(), Said> {
    for (piece, name) in setup.made_of.iter().filter(|m| !m.0.is_empty()).chain(setup.made_of.iter().filter(|m| m.0.is_empty())) {
        let matter = Matter::named(name).ok_or_else(|| say!("\"{name}\" is no material that is known here. There are: {}", Matter::names()))?;
        if !case.made_of((!piece.is_empty()).then_some(piece), matter) && !piece.is_empty() {
            return Err(say!("No piece of the case has \"{piece}\" in its name. There are: {}", names(case)));
        }
    }
    Ok(())
}

fn of_place(level: Level, title: Said, help: Said, at: P) -> Finding {
    Finding { about: About::Place, level, title, help, footprint: None, at, meeting: None }
}

fn is_unknown(piece: &Piece) -> bool {
    piece.is_guess && !piece.is_clear
}

/// Tells if nothing says what the case is made of. The case has no boards in it here.
pub(crate) fn of_matter(case: &Case, at: P) -> Option<Finding> {
    of_matter_if(case.pieces.iter().any(is_unknown), at)
}

fn of_matter_if(is_unknown: bool, at: P) -> Option<Finding> {
    let help = say!("Choose the material if it is another. Metal leads warmth away, best if it is painted, and keeps radio in");
    is_unknown.then(|| of_place(Level::Note, say!("The file doesn't say what the case is made of: taken as plastic"), help, at))
}

/// Tells that bends of a board are not in the check.
pub(crate) fn bends(fitted: &Fitted, at: P) -> Option<Finding> {
    let is_flat = ecad_flex::Flex::of(fitted.board).bends.is_empty();
    let help = say!("What lies beyond a bend is somewhere else in the real case");
    (!is_flat).then(|| of_place(Level::Doubt, say!("The bends of this board are not in the check: it is taken as flat"), help, at))
}

fn names(case: &Case) -> Said {
    Said::join(case.pieces.iter().map(Piece::title), ", ")
}

/// One part, one line: what was said of it already, and that it is in the case.
pub(crate) fn and_deep(help: &Said, deep: f64) -> Said {
    help.clone().then(say!("It is {} deep in the case", mm(deep)), if help.ends_with(".") { " " } else { ". " })
}

pub(crate) fn of_clash(case: &Case, c: Clash) -> Finding {
    let piece = case.pieces.get(c.piece).map_or_else(|| say!("the case"), Piece::title);
    let title = match c.footprint {
        Some(_) => say!("{} is {} deep in the case ({piece})", c.name, mm(c.deep)),
        None => say!("The board is {} deep in the case ({piece})", mm(c.deep)),
    };
    let (level, help) = match c.is_guess {
        true => (Level::Doubt, say!("Its size is a guess, as it has no 3D model: look at it")),
        false if c.footprint.is_none() => (Level::Wrong, say!("Make more room for the board, or cut it out there")),
        false => (Level::Wrong, say!("Move the part, take a lower one, or make room in the case")),
    };
    Finding { about: About::Clash, level, title, help, footprint: c.footprint, at: c.at, meeting: None }
}

/// If openings are off, and one movement of the board puts all of them right: that one.
fn shift(meetings: &[Meeting]) -> Option<P> {
    let known: Vec<(&Meeting, [f64; 2])> = meetings.iter().filter_map(|m| Some((m, m.off?))).collect();
    if known.iter().filter(|m| m.0.level > Level::Note).count() < 2 {
        return None;
    }
    // The least squares of: by · across = off to the right, by · up = off upwards.
    let mut sums = [[0.0; 4]; 3];
    for (m, off) in &known {
        for (way, off) in [(m.across, off[0]), (m.up, off[1])] {
            for i in 0..3 {
                (0..3).for_each(|j| sums[i][j] += way[i] * way[j]);
                sums[i][3] += way[i] * off;
            }
        }
    }
    // A direction that no opening tells anything about stays as it is.
    (0..3).for_each(|i| sums[i][i] += 1e-6);
    for i in 0..3 {
        let own = sums[i];
        for (j, row) in sums.iter_mut().enumerate().filter(|(j, _)| *j != i) {
            let _ = j;
            let k = row[i] / own[i];
            (0..4).for_each(|c| row[c] -= k * own[c]);
        }
    }
    let by: P = std::array::from_fn(|i| sums[i][3] / sums[i][i]);
    let fits = |(m, off): &(&Meeting, [f64; 2])| (dot(by, m.across) - off[0]).abs() < 0.12 && (dot(by, m.up) - off[1]).abs() < 0.12;
    // Two openings on different sides of the case, or three: less can be chance.
    let first = known[0].0.out;
    let is_enough = known.len() >= 3 || known.iter().any(|m| dot(m.0.out, first) < 0.9);
    (length(by) > 0.25 && is_enough && known.iter().all(fits)).then_some(by)
}

/// How warm people may touch things of metal and of plastic: for longer, for ten seconds, and for less than one second.
/// (IEC 62368-1, touch temperatures of class 1.)
const HELD: f64 = 48.0;
const TOUCHED: [f64; 2] = [60.0, 77.0];
const BRUSHED: [f64; 2] = [70.0, 94.0];

/// What the warmth of the case tells.
pub fn of_heat(inside: &Inside, around: &ecad_heat::Around, outside: f64) -> Vec<Finding> {
    let mut out = Vec::new();
    if around.touch_lump == ecad_heat::shell::NONE {
        return out;
    }
    let at = inside.lump_middle(around.touch_lump);
    let piece = inside.case.pieces.iter().filter(|p| (0..3).all(|k| at[k] >= p.room[0][k] - 1.0 && at[k] <= p.room[1][k] + 1.0));
    let is_metal = piece.clone().any(|p| p.matter.is_metal);
    let k = usize::from(!is_metal);
    let level = match around.touch {
        t if t > BRUSHED[k] => Level::Wrong,
        t if t > TOUCHED[k] => Level::Doubt,
        t if t > HELD => Level::Note,
        _ => return out,
    };
    let words = match level {
        Level::Wrong => say!("it burns whoever touches it"),
        Level::Doubt => say!("too warm to touch for some seconds"),
        _ => say!("too warm to hold in the hand for long"),
    };
    // On a table the warmth stays under the case, where nobody holds it.
    let up = inside.used.up;
    let deep = |p: P| dot(p, up);
    let lowest = deep(inside.case.room[0]).min(deep(inside.case.room[1]));
    let is_under = inside.used.on_table && deep(at) - lowest < 2.0;
    out.push(Finding {
        about: About::Heat,
        level,
        title: match is_under {
            true => say!("The underside of the case gets {:.0} °C at its warmest place, {words}", around.touch),
            false => say!("The outside of the case gets {:.0} °C at its warmest place, {words}", around.touch),
        },
        help: say!("At {outside:.0} °C around it. Openings below and above, more distance to the warm part, or a case of metal spread the warmth"),
        footprint: None,
        at,
        meeting: None,
    });
    out
}

/// Turns a board where it lies: `turn` in degrees around its own upright, to the left seen from its front, and `flip` to
/// lie on its other side. Its middle stays where it is.
pub fn turned(seat: &Seat, middle: P, turn: f64, flip: bool) -> Seat {
    let (sin, cos) = turn.to_radians().sin_cos();
    let [x, y, z] = seat.axes;
    let (nx, ny) = (add(mul(x, cos), mul(y, sin)), add(mul(y, cos), mul(x, -sin)));
    let axes = if flip { [nx, mul(ny, -1.0), mul(z, -1.0)] } else { [nx, ny, z] };
    let new = Seat { axes, origin: [0.0; 3] };
    Seat { origin: sub(seat.point(middle), new.direction(middle)), ..new }
}
