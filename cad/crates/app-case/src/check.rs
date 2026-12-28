//! What does not fit, where, and a number that works.
use crate::{Fit, LINE, Over, Set, THIN, WEB, flat_of, r3, say};
use app_doc::Key;
use app_doc::case::{Board, Hold, Kind, Look, Thing};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level { Bad, Warn, Ok }
/// Numbers to change, all with one click.
#[derive(Clone, Debug, PartialEq)]
pub struct Fix { pub say: String, pub to: Vec<(Key, f64)> }
#[derive(Clone, Debug, PartialEq)]
pub struct Check { pub level: Level, pub name: String, pub say: String, /** Where it shows. */ pub at: Option<[f64; 3]>, pub fix: Option<Fix> }

/// The next tenth of a millimetre above and below.
pub(crate) fn up(v: f64) -> f64 { r3((v * 10.0 - 1e-6).ceil() / 10.0) }
/// Between an edge of the board and its wall, where parts stand out so far over that edge.
pub(crate) fn gap(over: f64, usual: f64) -> f64 { if over > usual - 0.1 + 1e-6 { up(over + 0.2) } else { usual } }
fn down(v: f64) -> f64 { r3((v * 10.0 + 1e-6).floor() / 10.0) }
pub(crate) fn who(t: &Thing) -> String { format!("{} {}", t.name, t.id) }
fn fix(say: String, k: &'static str, v: f64) -> Option<Fix> { Some(Fix { say, to: vec![(Key(k, 0), v)] }) }
/// A place on the outside of a wall.
fn on_wall(m: &Fit, l: Look, s: f64, z: f64) -> [f64; 3] { let (u, n) = l.ways(); [u[0] * s + n[0] * m.xo, u[1] * s + n[1] * m.yo, z] }

pub fn all(b: &Board, c: &Set, m: &Fit) -> Vec<Check> {
    let mut v: Vec<Check> = vec![];
    let mut add = |level, name: String, say: String, at, fix| v.push(Check { level, name, say, at, fix });
    use Level::*;

    if b.live {
        let open: Vec<&str> = b.things.iter().filter(|t| t.live && m.cut_of(t.no).is_some()).map(|t| &t.id[..]).collect();
        let lid = m.lid.iter().any(|q| q.over != Over::Button);
        let where_ = match (open.is_empty(), lid) { (true, false) => String::new(), (false, false) => format!("The opening at {} lets a finger or a wire near live parts. ", list(&open)), (true, true) => "Holes in the lid let a wire near live parts. ".into(), (false, true) => format!("The opening at {} and holes in the lid let a finger or a wire near live parts. ", list(&open)) };
        add(Warn, "This board carries the mains".into(), format!("Touching it can kill. {where_}Usual printing plastic burns. Don't plug it in before someone qualified has checked the board and the case."), None, None);
    }
    // the board goes in from above, so what stands out over its edge has more room there
    for (i, o) in crate::over(b, m.off).into_iter().enumerate().filter(|(i, _)| m.gaps[*i] > c.gap + 1e-6) {
        let (l, far) = (Look::WALLS[i], |q: [f64; 5]| [m.off[1] - b.d / 2.0 - q[1], q[2] - m.off[0] - b.w / 2.0, q[3] - m.off[1] - b.d / 2.0, m.off[0] - b.w / 2.0 - q[0]][i]);
        let Some(t) = b.things.iter().find(|t| [t.above, t.below].into_iter().flatten().any(|q| (far(q) - o).abs() < 1e-6)) else { continue };
        let [x, y] = t.middle();
        add(Ok, format!("Room for {}", who(t)), format!("It stands out {} mm over the edge of the board, so the case is wider {}.", say(o), match l { Look::Front => "in front", Look::Right => "on the right", Look::Back => "at the back", _ => "on the left" }), Some([x, y, m.top + t.high()]), None);
    }
    // the corners of the board in the rounding of the walls
    let (hx, hy) = (b.w / 2.0 + m.off[0].abs(), b.d / 2.0 + m.off[1].abs());
    let (dx, dy) = (hx - b.r - (m.xi - m.ri), hy - b.r - (m.yi - m.ri));
    let left = if dx > 0.0 && dy > 0.0 { m.ri - dx.hypot(dy) - b.r } else { c.gap };
    if left < 0.3f64.min(c.gap - 1e-6) {
        let works = |ro: f64| { let ri = (ro - c.wall).max(0.5); let (x, y) = (hx - b.r - m.xi + ri, hy - b.r - m.yi + ri); !(x > 0.0 && y > 0.0) || ri - x.hypot(y) - b.r >= 0.4f64.min(c.gap - 1e-6) };
        let r = (5..=(c.corner * 10.0) as u32).rev().map(|i| f64::from(i) / 10.0).find(|r| works(*r)).unwrap_or(0.5);
        add(Bad, "The corners of the board hit the rounding".into(), if left < 0.0 { format!("{} mm are missing in every corner.", say(-left)) } else { format!("Only {} mm are left in every corner.", say(left)) }, Some([hx.copysign(m.off[0]), hy.copysign(m.off[1]), m.top]), fix(format!("Corners R{}", say(r)), "corner", r));
    }
    // pins and parts below
    let deep = b.things.iter().filter_map(|t| t.below.map(|q| (t, q[4]))).max_by(|a, b| a.1.total_cmp(&b.1));
    if let Some((t, h)) = deep && h > c.below - 0.3 + 1e-6 {
        let g = up(h + 0.5);
        let q = flat_of(t.below.unwrap_or_default()).mid();
        add(if h > c.below { Bad } else { Warn }, if h > c.below { "The board does not reach its posts".into() } else { "It nearly touches the floor".into() }, format!("{} stands out {} mm below the board. There is room for {} mm.", who(t), say(h), say(c.below)), Some([q[0], q[1], m.under - h]), fix(format!("Room below {} mm", say(g)), "below", g));
    }
    // posts between the parts below
    let mut near: Option<(f64, &Thing, &crate::Post)> = None;
    for p in m.posts.iter().filter(|p| p.bore > 0.0) { for t in &b.things { if let Some(q) = t.below { let e = flat_of(q).hit(p.x, p.y, p.r); if near.is_none_or(|n| e > n.0) { near = Some((e, t, p)); } } } }
    if let Some((e, t, p)) = near && e > -0.2 + 1e-6 {
        let d = down(2.0 * (p.r - e - 0.2));
        add(if e > 0.0 { Bad } else { Warn }, if e > 0.0 { format!("A post hits {}", t.id) } else { format!("A post nearly touches {}", t.id) }, format!("{} below the board. {}", if t.id == p.id { format!("Something is fitted in the hole {}", p.id) } else { format!("{} is beside the hole {}", who(t), p.id) }, if e > 0.0 { format!("{} mm are missing.", say(e)) } else { format!("Only {} mm are left.", say(-e)) }), Some([p.x, p.y, m.under]), if d >= p.bore + 1.2 - 1e-6 && d >= 3.0 { fix(format!("Posts ⌀{} mm", say(d)), "post", d) } else { None });
    }
    // the air under the lid
    let tall = b.things.iter().filter(|t| t.above.is_some()).max_by(|a, b| a.high().total_cmp(&b.high()));
    if let Some(t) = tall {
        let (air, [x, y]) = (m.rim - m.top - t.high(), t.middle());
        if air < 0.5 - 1e-6 { let a = up(c.above + 0.5 - air); add(Warn, format!("{} nearly touches the lid", who(t)), format!("Only {} mm of air are left.", say(air)), Some([x, y, m.rim]), fix(format!("Air {} mm", say(a)), "above", a)); }
        else { add(Ok, "The lid closes".into(), format!("{} is the tallest part. {} mm of air are left above it.", who(t), say(air)), Some([x, y, m.top + t.high()]), None); }
    }

    // openings
    let limits = |w: &crate::Want| { let k = m.cut_of(w.no); (if k.is_some_and(|k| k.depth > 0.0) { 1.0 } else { c.floor + 0.2 }, m.rim - WEB) };
    for w in &m.wants {
        let Some(t) = b.thing(w.no) else { continue };
        let (s, one) = (w.big.mid()[0], m.cut_of(w.no).is_some_and(|k| k.nos.len() > 1));
        let left = m.flat(w.look) - s.abs() - w.big.w() / 2.0;
        if left < 0.5 - 1e-6 {
            let r = down(c.corner - (0.6 - left));
            add(if left < 0.0 { Bad } else { Warn }, format!("{} is close to a corner", who(t)), if left < 0.0 { format!("Its opening runs {} mm into the rounding.", say(-left)) } else { format!("Only {} mm of flat wall are left beside its opening.", say(left)) }, Some(on_wall(m, w.look, s, w.big.mid()[1])), if r >= 0.5 { fix(format!("Corners R{}", say(r)), "corner", r) } else { let g = up(c.gap + 0.6 - left); fix(format!("Gap {} mm", say(g)), "gap", g) });
        }
        let (low, high) = limits(w);
        if w.big.y1 > high + 1e-6 { let a = up(c.above + (m.rim - m.top).max(4.0) - (m.rim - m.top) + w.big.y1 - high); add(Bad, format!("The opening of {} reaches the lid", who(t)), format!("It needs {} mm more wall above it.", say(w.big.y1 - high)), Some(on_wall(m, w.look, s, m.rim)), fix(format!("Air {} mm", say(a)), "above", a)); }
        if !one && w.big.y0 < low - 1e-6 { let g = up(c.below + low - w.big.y0); add(Bad, format!("The opening of {} reaches the floor", who(t)), format!("It needs {} mm more room below the board.", say(low - w.big.y0)), Some(on_wall(m, w.look, s, c.floor)), fix(format!("Room below {} mm", say(g)), "below", g)); }
        if c.room_of(w.no) < 0.2 - 1e-6 { let own = c.own.iter().any(|o| o.0 == w.no && o.2.is_some()); add(Warn, format!("Little room around the plug of {}", who(t)), "Printed openings come out up to 0.2 mm smaller than drawn.".into(), Some(on_wall(m, w.look, s, w.big.mid()[1])), Some(Fix { say: "Room 0.3 mm".into(), to: vec![(Key("room", if own { w.no } else { 0 }), 0.3)] })); }
        if m.cut_of(w.no).is_none() { add(Bad, format!("{} gets no opening", who(t)), "There is no flat wall in front of it.".into(), Some(on_wall(m, w.look, s, w.big.mid()[1])), None); }
    }
    for k in &m.cuts {
        if k.nos.len() > 1 { let l: Vec<String> = k.nos.iter().filter_map(|n| b.thing(*n)).map(|t| t.id.clone()).collect(); add(Ok, format!("{} share one opening", l.join(" and ")), "Almost no wall would be left between them.".into(), Some(on_wall(m, k.look, k.big.mid()[0], k.big.mid()[1])), None); }
        if let Some(q) = m.cuts.iter().filter(|q| q.look == k.look).find(|q| (0.0..THIN - 1e-6).contains(&(q.big.x0 - k.big.x1))) { let l = [k, q].map(|c| b.thing(c.nos[0]).map_or(String::new(), |t| t.id.clone())); add(Warn, format!("Thin wall between {} and {}", l[0], l[1]), format!("{} mm of wall are left between their openings.", say(q.big.x0 - k.big.x1)), Some(on_wall(m, k.look, k.big.x1, k.big.mid()[1])), None); }
    }
    // holes in the lid beside the screws
    for q in &m.lid {
        let Some(t) = b.thing(q.no) else { continue };
        if let Some(p) = m.posts.iter().find(|p| p.over.is_some_and(|r| q.at.hit(p.x, p.y, r) > 0.0)) { let what = match q.over { Over::Light => "The hole for the light", Over::Button => "The button", Over::Driver(_) => "The hole for the screwdriver", Over::Plug => "The opening" }; add(Bad, format!("{what} of {} cuts into the pillar at {}", t.id, p.id), "They are too close to each other.".into(), Some([q.at.mid()[0], q.at.mid()[1], m.out]), None); }
    }
    let side: Vec<&Thing> = b.things.iter().filter(|t| t.kind == Kind::Inner && !c.opens(t)).collect();
    if !side.is_empty() { let l: Vec<&str> = side.iter().map(|t| &t.id[..]).collect(); add(Ok, format!("No opening for {}", list(&l)), if l.len() == 1 { "Its cable stays inside.".into() } else { "Their cables stay inside.".to_string() }, None, None); }

    for t in b.things.iter().filter(|t| t.kind == Kind::Inner && t.mouth.is_none() && t.name == "Screw terminal") { let [x, y] = t.middle(); if (b.w / 2.0 - (x - m.off[0]).abs()).min(b.d / 2.0 - (y - m.off[1]).abs()) < 10.0 { add(Warn, format!("{} looks into the board", who(t)), "Its wires would come from the inside. Check on the board that it is the right way round.".into(), Some([x, y, m.top + t.high()]), None); } }

    // screws
    match &m.screw {
        Some(s) => {
            let what = match (&c.hold, s.screw.insert) { (Hold::Insert, Some(_)) => "in brass inserts", _ => "in the plastic" };
            if s.bite < s.least - 1e-6 { let g = up(c.below + s.least - s.bite); add(Warn, format!("The screws hold on {} mm only", say(s.bite.max(0.0))), format!("{} × {} is the longest that fits. {} mm are better.", s.screw.name, say(s.long), say(s.least)), m.posts.first().map(|p| [p.x, p.y, m.under]), if s.least - s.bite < 12.0 { fix(format!("Room below {} mm", say(g)), "below", g) } else { None }); }
            else { add(Ok, format!("Screws {} × {}", s.screw.name, say(s.long)), format!("{} with flat heads. They hold on {} mm {what}.", m.posts.iter().filter(|p| p.bore > 0.0).count(), say(s.bite)), m.posts.first().map(|p| [p.x, p.y, m.out]), None); }
        }
        None if !b.pegs.iter().any(|p| c.own(p.no).0 != app_doc::case::Way::Closed) => add(Warn, "The board has no holes for screws".into(), "It lies on its corners, and the lid is only pressed in. Tape or a drop of glue holds it.".into(), None, None),
        None => add(Warn, "The holes are too small for screws".into(), "The lid is only pressed in.".into(), None, None),
    }
    let bare: Vec<&str> = m.posts.iter().filter(|p| p.over.is_none() && p.bore > 0.0).map(|p| &p.id[..]).collect();
    if !bare.is_empty() { add(Warn, format!("The lid does not reach the board at {}", list(&bare)), "Parts stand too close to the hole.".into(), m.posts.iter().find(|p| p.over.is_none()).map(|p| [p.x, p.y, m.top]), None); }

    // the printer
    for (k, v, name) in [("wall", c.wall, "walls"), ("lid", c.lid, "lid"), ("floor", c.floor, "floor")] { let least = if k == "wall" { THIN } else { 0.8 }; if v < least - 1e-6 { add(if v < least * 0.6 { Bad } else { Warn }, format!("The {name} {} thin", if k == "wall" { "are too" } else { "is too" }), format!("{} mm is less than {}.", say(v), if k == "wall" { format!("three lines of a {} mm nozzle", say(LINE)) } else { "four layers".into() }), None, fix(format!("{} {} mm", if k == "wall" { "Walls" } else if k == "lid" { "Lid" } else { "Floor" }, say(least)), k, least)); } }
    // what is not known for sure
    let guess: Vec<&str> = b.things.iter().filter(|t| t.guess && t.above.is_some_and(|q| q[4] > 0.5 * (m.rim - m.top))).map(|t| &t.id[..]).collect();
    if !guess.is_empty() { add(Warn, format!("The height of {} is a guess", list(&guess)), "There is no 3D model. Measure it before you print.".into(), None, None); }
    if b.odd { add(Warn, "The board is not a plain rectangle".into(), "The case is a box around it.".into(), None, None); }
    v.sort_by_key(|k| k.level);
    v
}
/// `J1`, `J1 and J2`, `J1, J2 and 3 more`.
pub(crate) fn list(l: &[&str]) -> String { match l { [] => String::new(), [a] => (*a).into(), [a, b] => format!("{a} and {b}"), [a, b, c] => format!("{a}, {b} and {c}"), [a, b, r @ ..] => format!("{a}, {b} and {} more", r.len()) } }
