//! What the board has to do when the case leads: somebody said how large the case is on its outside, or where on a wall
//! a plug has to be. The case stays built around the board as it is; this says what is still different.
use crate::check::{list, who};
use crate::{Fit, Set, check, over, r3};
use app_doc::case::{Board, Look, Thing};
use ecad_say::{Said, say};

/// Less than this is no difference.
const SAME: f64 = 0.05;
/// What parts need at least above the board, or nothing can stand on it.
const LOW: f64 = 1.0;

/// A plug that has to go elsewhere on the board.
#[derive(Clone, Debug, PartialEq)]
pub struct Move {
    pub no: u32, pub id: String, pub to: Look,
    /// From the left end of the board, or from its rear one for the walls at the sides. Nothing means anywhere on that side.
    pub along: Option<f64>,
    /// How far it goes on the side where it is already: to the right or to the front, on the board.
    pub by: Option<f64>,
}
/// All of it, for the program that has the board.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Order {
    pub size: Option<[f64; 2]>,
    /// How high parts may stand on the upper side.
    pub tall: Option<f64>,
    pub plugs: Vec<Move>,
    /// The same in words, with the part it is about.
    pub says: Vec<(Option<u32>, Said)>,
}
impl Order { pub fn none(&self) -> bool { self.says.is_empty() } }

/// Where a wall is in lists that go around the case.
fn index(l: Look) -> usize { Look::WALLS.iter().position(|w| *w == l).unwrap_or(0) }

/// What the board has to change, or why no board could do that.
pub fn order(b: &Board, c: &Set, m: &Fit) -> Result<Order, Said> {
    let mut o = Order::default();
    let goes = |t: &Thing| -> Option<(Look, Look)> { let is = t.mouth.as_ref().map(|q| q.look).filter(|l| *l != Look::Up)?; Some((is, c.wall_of(t.no).unwrap_or(is))) };

    // a plug that stands out over the edge takes the wider gap along to its new wall
    let mut stay = b.clone();
    stay.things.retain(|t| goes(t).is_none_or(|(is, to)| is == to));
    let mut hang = over(&stay, [0.0; 2]);
    for t in &b.things {
        let Some((is, to)) = goes(t).filter(|(is, to)| is != to) else { continue };
        let one = Board { things: vec![t.clone()], ..b.clone() };
        hang[index(to)] = hang[index(to)].max(over(&one, [0.0; 2])[index(is)]);
    }
    let gaps = hang.map(|h| check::gap(h, c.gap));
    let off = [(gaps[3] - gaps[1]) / 2.0, (gaps[0] - gaps[2]) / 2.0];
    let round = [gaps[1] + gaps[3] + 2.0 * c.wall, gaps[0] + gaps[2] + 2.0 * c.wall];
    let out = [c.size[0].unwrap_or(2.0 * m.xo), c.size[1].unwrap_or(2.0 * m.yo)];
    let new = [r3(if c.size[0].is_some() { out[0] - round[0] } else { b.w }), r3(if c.size[1].is_some() { out[1] - round[1] } else { b.d })];
    for i in 0..2 {
        if new[i] >= 5.0 { continue; }
        let least = crate::say(round[i] + 5.0);
        return Err(if i == 0 { say!("The case has to be at least {least} mm wide, or no board fits in") } else { say!("The case has to be at least {least} mm deep, or no board fits in") });
    }
    if (new[0] - b.w).abs() > SAME || (new[1] - b.d).abs() > SAME {
        o.size = Some(new);
        o.says.push((None, say!("The board becomes {} × {} mm. It is {} × {} mm.", crate::say(new[0]), crate::say(new[1]), crate::say(b.w), crate::say(b.d))));
    }

    if let Some(h) = c.size[2] {
        let under = m.top + c.above + c.lid;
        let room = r3(h - under);
        // the walls stand at least that high over the board
        let least = r3(under + LOW).max(r3(m.top + crate::RISE + c.lid));
        if h < least - 1e-6 { return Err(say!("The case has to be at least {} mm high with this floor and lid", crate::say(least))); }
        let high: Vec<&Thing> = b.things.iter().filter(|t| t.high() > room + SAME).collect();
        if !high.is_empty() {
            o.tall = Some(room);
            let l: Vec<&str> = high.iter().map(|t| &t.id[..]).collect();
            o.says.push((high.iter().max_by(|a, z| a.high().total_cmp(&z.high())).map(|t| t.no), if l.len() == 1 { say!("Parts may be {} mm tall. {} is taller, so a lower part or the other side is needed.", crate::say(room), list(&l)) } else { say!("Parts may be {} mm tall. {} are taller, so a lower part or the other side is needed.", crate::say(room), list(&l)) }));
        }
    }

    for t in &b.things {
        let Some((is, to)) = goes(t) else { continue };
        let Some(q) = &t.mouth else { continue };
        let (u, _) = to.ways();
        let side = usize::from(u[0] == 0.0);
        let along = c.along_of(t.no).map(|a| {
            // from the left end of the wall, seen from outside, to the middle of the board
            let on_wall = a - out[side] / 2.0;
            on_wall * u[side] - off[side]
        });
        if is == to && along.is_none_or(|a| (a - q.at).abs() <= SAME) { continue; }
        if let Some(a) = along && a.abs() > new[side] / 2.0 - q.nose[0] / 2.0 + 0.5 {
            let (lo, hi) = (out[side] / 2.0 - new[side] / 2.0 + q.nose[0] / 2.0, out[side] / 2.0 + new[side] / 2.0 - q.nose[0] / 2.0);
            return Err(say!("{} would stand beside the board there. On this wall it can be from {} to {} mm", who(t), crate::say(lo), crate::say(hi)));
        }
        o.plugs.push(Move { no: t.no, id: t.id.clone(), to, along: along.map(|a| r3(if side == 0 { a + new[0] / 2.0 } else { new[1] / 2.0 - a })), by: along.filter(|_| is == to).map(|a| r3(if side == 0 { a - q.at } else { q.at - a })) });
        o.says.push((Some(t.no), match along {
            Some(_) if is == to => { let d = (along.unwrap_or(q.at) - q.at) * u[side]; let by = crate::say(d.abs()); if d > 0.0 { say!("{} moves {by} mm to the right, seen from outside.", who(t)) } else { say!("{} moves {by} mm to the left, seen from outside.", who(t)) } }
            _ => match to {
                Look::Front => say!("{} goes to the front side.", who(t)), Look::Right => say!("{} goes to the right side.", who(t)), Look::Back => say!("{} goes to the rear side.", who(t)),
                Look::Left => say!("{} goes to the left side.", who(t)), Look::Up => say!("{} goes to the upper side.", who(t)),
            },
        }));
    }
    Ok(o)
}
/// Where the middle of a plug is now, from the left end of its wall seen from outside, in a case of the size that is wanted.
pub fn along_now(c: &Set, m: &Fit, no: u32) -> Option<f64> {
    let w = m.wants.iter().find(|w| w.no == no)?;
    let half = if w.look.ways().0[0] == 0.0 { c.size[1].map_or(m.yo, |d| d / 2.0) } else { c.size[0].map_or(m.xo, |w| w / 2.0) };
    // the opening of a plug is around its middle
    Some(r3(w.big.mid()[0] + half))
}
