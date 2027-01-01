//! Which switch belongs to which key, and where everything goes.

use crate::layout::{Key, Layout};
use ecad_board::{Board, EditError, Footprint, Layer, NetId};
use ecad_even::{Move, place_of};
use ecad_geom::{Angle, Nm, Pt, pt, round};
use ecad_sexpr::NodeId;
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct How {
    /// From one key to the next, to the right and down.
    pub pitch: [Nm; 2],
    /// Diodes go along with their switches.
    pub diodes: bool,
}

/// What is to be done, and what is left open.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Plan {
    pub moves: Vec<Move>,
    /// Switches that got a key.
    pub switches: usize,
    pub diodes: usize,
    /// The matrix in the layout told which is which. Else it goes by the numbers of the switches.
    pub by_matrix: bool,
    /// Keys without a switch, by what is written on them.
    pub open: Vec<String>,
    /// Switches without a key.
    pub over: Vec<String>,
    /// From the left edge of the first key to the right edge of the last one, and the same downwards.
    pub size: [Nm; 2],
}

/// A stem needs a hole at least this wide. Nothing else that is soldered has one.
const STEM: Nm = 3_000_000;
/// From the middle of a key to its diode if nobody showed another place. There lies neither a pin nor a socket.
const BELOW: Nm = 7_700_000;

/// The usual distance of keys with these switches.
pub fn usual_pitch(board: &Board) -> [Nm; 2] {
    let is_low = |f: &&&Footprint| ["choc", "pg1350"].iter().any(|w| f.lib_id.to_lowercase().contains(w));
    let all = switches(board);
    if !all.is_empty() && all.iter().filter(is_low).count() * 2 > all.len() { [18_000_000, 17_000_000] } else { [19_050_000; 2] }
}

fn stem(f: &Footprint) -> Option<Pt> {
    let holes = f.pads.iter().filter_map(|p| Some((p, p.drill.as_ref()?.size)));
    let round_ones = holes.filter(|(p, s)| s.x.min(s.y) >= STEM && p.net == NetId::NONE);
    round_ones.max_by_key(|(_, s)| s.x.min(s.y)).map(|(p, _)| p.position)
}

/// In the order of their numbers.
fn switches(board: &Board) -> Vec<&Footprint> {
    let joined = |f: &Footprint| f.pads.iter().filter(|p| p.net != NetId::NONE).map(|p| p.net).collect::<HashSet<_>>().len();
    let named = |f: &&Footprint| ["SW", "K", "KEY", "MX", "S"].contains(&f.reference().trim_end_matches(|c: char| c.is_ascii_digit()).to_uppercase().as_str());
    let mut all: Vec<&Footprint> = board.footprints.iter().filter(|f| stem(f).is_some() && (joined(f) > 0 || named(f))).collect();
    if all.is_empty() {
        all = board.footprints.iter().filter(named).collect();
    }
    all.sort_by(|a, b| number(a.reference()).cmp(&number(b.reference())));
    all
}

fn number(name: &str) -> (String, u64) {
    let at = name.trim_end_matches(|c: char| c.is_ascii_digit()).len();
    (name[..at].to_owned(), name[at..].parse().unwrap_or(0))
}

/// A name such as `ROW3` or `/col_12`: which of both it is, and its number.
fn line_of(net: &str) -> Option<(bool, u32)> {
    let last = net.rsplit('/').next()?.to_lowercase();
    let at = last.trim_end_matches(|c: char| c.is_ascii_digit()).len();
    let (word, digits) = last.split_at(at);
    let is_row = match word.trim_end_matches(['_', ' ', '-', '.']) {
        "row" | "r" | "rows" => true,
        "col" | "c" | "column" | "cols" => false,
        _ => return None,
    };
    Some((is_row, digits.parse().ok()?))
}

fn is_on_back(f: &Footprint) -> bool {
    f.side == Layer::B_CU
}

struct Joins<'a> {
    board: &'a Board,
    of: HashMap<NetId, Vec<usize>>,
}

impl Joins<'_> {
    fn nets(f: &Footprint) -> Vec<NetId> {
        let mut all: Vec<NetId> = f.pads.iter().map(|p| p.net).filter(|n| *n != NetId::NONE).collect();
        all.sort();
        all.dedup();
        all
    }

    /// The part with two pins that this switch is joined to and nothing else is.
    fn diode(&self, switch: &Footprint) -> Option<&Footprint> {
        let of = |n: NetId| self.of.get(&n).map_or(&[][..], Vec::as_slice);
        let beside = Self::nets(switch).into_iter().filter(|n| of(*n).len() == 2).flat_map(of);
        let mut parts = beside.map(|i| &self.board.footprints[*i]).filter(|f| f.node != switch.node);
        parts.find(|f| Self::nets(f).len() == 2 && f.reference().to_uppercase().starts_with('D'))
    }

    /// Row and column of a switch, one of them perhaps behind its diode.
    fn matrix(&self, switch: &Footprint) -> Option<[u32; 2]> {
        let mut nets = Self::nets(switch);
        nets.extend(self.diode(switch).iter().flat_map(|d| Self::nets(d)));
        let lines: Vec<(bool, u32)> = nets.iter().filter_map(|n| line_of(&self.board.nets[n.0 as usize])).collect();
        let one = |is_row: bool| lines.iter().find(|l| l.0 == is_row).map(|l| l.1);
        Some([one(true)?, one(false)?])
    }
}

/// Which switch is at which key.
fn pairs<'a>(layout: &'a Layout, all: &[&'a Footprint], joins: &Joins) -> (Vec<(&'a Key, &'a Footprint)>, bool) {
    let by = |find: &dyn Fn(&Key) -> Option<usize>| {
        let mut taken = HashSet::new();
        layout.keys.iter().filter_map(|k| find(k).filter(|i| taken.insert(*i)).map(|i| (k, all[i]))).collect::<Vec<_>>()
    };
    let places: HashMap<[u32; 2], usize> = all.iter().enumerate().filter_map(|(i, f)| Some((joins.matrix(f)?, i))).collect();
    let enough = layout.keys.len().min(all.len()).div_ceil(2);
    let by_matrix = by(&|k| places.get(&k.matrix?).copied());
    if by_matrix.len() >= enough {
        return (by_matrix, true);
    }
    let by_name = by(&|k| all.iter().position(|f| f.reference().eq_ignore_ascii_case(&k.label)));
    if by_name.len() >= enough {
        return (by_name, false);
    }
    (layout.keys.iter().zip(all.iter().copied()).collect(), false)
}

/// A part on this side with this angle and its middle at `to`, as one move from where it is.
fn go(board: &Board, f: &Footprint, to: Pt, angle: Angle, is_back: bool, middle: impl Fn(&Footprint) -> Pt) -> Result<Move, EditError> {
    let flips = is_on_back(f) != is_back;
    let about = f.transform.translate;
    let turned;
    let f = if flips {
        // How it lies then is read from it and not worked out here.
        let mut other = board.clone();
        other.edit("Flip", |e| e.flip(&[f.node], about))?;
        turned = other.footprints.iter().find(|o| o.node == f.node).cloned();
        turned.as_ref().unwrap_or(f)
    } else {
        f
    };
    let turn = Angle(angle.0 - f.transform.rotate.0).normalized();
    let off = (middle(f) - f.transform.translate).rotated(turn);
    Ok(Move { node: f.node, by: to - off - about, turn, flips })
}

/// Everything goes by the first key, whose switch stays where it is, and by the way that switch is turned. If its diode
/// lies beside it, the others lie the same way.
pub fn plan(board: &Board, layout: &Layout, how: &How) -> Result<Plan, EditError> {
    let mut of: HashMap<NetId, Vec<usize>> = HashMap::new();
    for (i, f) in board.footprints.iter().enumerate() {
        Joins::nets(f).into_iter().for_each(|n| of.entry(n).or_default().push(i));
    }
    let (all, joins) = (switches(board), Joins { board, of });
    let (pairs, by_matrix) = pairs(layout, &all, &joins);
    let mut out = Plan { by_matrix, switches: pairs.len(), ..Plan::default() };
    let with_key: HashSet<NodeId> = pairs.iter().map(|p| p.1.node).collect();
    out.over = all.iter().filter(|f| !with_key.contains(&f.node)).map(|f| f.reference().to_owned()).collect();
    let is_open = |k: &&Key| !pairs.iter().any(|p| std::ptr::eq(p.0, *k));
    out.open = layout.keys.iter().filter(is_open).map(|k| if k.label.is_empty() { "a key".to_owned() } else { k.label.clone() }).collect();
    let Some((first_key, first)) = pairs.first() else { return Ok(out) };
    let face = |f: &Footprint| {
        let r = place_of(f).face;
        pt(r.min.x / 2 + r.max.x / 2, r.min.y / 2 + r.max.y / 2)
    };
    let middle = |f: &Footprint| stem(f).unwrap_or_else(|| face(f));
    let mm = |units: [f64; 2]| pt(round(units[0] * f64::from(how.pitch[0])), round(units[1] * f64::from(how.pitch[1])));
    let start = middle(first) - mm(first_key.place());
    let base = first.transform.rotate.0 + first_key.turn;

    // The diode as it lies at the first key, seen along that key.
    let straight = Angle(-first_key.turn);
    let shown = joins.diode(first).map(|d| (face(d) - middle(first), d)).filter(|(by, _)| {
        let far = f64::from(by.x).hypot(f64::from(by.y));
        far < f64::from(how.pitch[0].max(how.pitch[1])) * 0.9
    });
    let (diode_by, diode_angle, diode_back) = match shown {
        Some((by, d)) => (by.rotated(Angle(-straight.0)), d.transform.rotate.0 + first_key.turn, is_on_back(d)),
        None => (pt(0, BELOW), 0.0, !is_on_back(first)),
    };
    let mut ends = [[f64::MAX; 2], [f64::MIN; 2]];
    for (key, f) in &pairs {
        let (to, turn) = (start + mm(key.place()), Angle(-key.turn));
        let reach = key.size[0].max(key.size[1]) / 2.0;
        for i in 0..2 {
            // Turned keys reach as far as their longer side at most.
            let half = if key.turn == 0.0 { key.size[i] / 2.0 } else { reach };
            ends[0][i] = ends[0][i].min(key.place()[i] - half);
            ends[1][i] = ends[1][i].max(key.place()[i] + half);
        }
        if !f.locked {
            out.moves.push(go(board, f, to, Angle(base + turn.0), is_on_back(first), middle)?);
        }
        if let Some(d) = joins.diode(f).filter(|d| how.diodes && !d.locked) {
            out.moves.push(go(board, d, to + diode_by.rotated(turn), Angle(diode_angle + turn.0), diode_back, face)?);
            out.diodes += 1;
        }
    }
    let size = mm([ends[1][0] - ends[0][0], ends[1][1] - ends[0][1]]);
    out.size = [size.x, size.y];
    out.moves.retain(|m| !m.is_none());
    Ok(out)
}
