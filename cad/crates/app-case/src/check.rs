//! What does not fit, where, and a number that works.
use crate::{Fit, LINE, Over, Set, THIN, WEB, flat_of, r3};
use app_doc::Key;
use ecad_say::{Said, say};
use app_doc::case::{Board, Hold, Kind, Look, Thing};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level { Bad, Warn, Ok }
/// Numbers to change, all with one click.
#[derive(Clone, Debug, PartialEq)]
pub struct Fix { pub say: Said, pub to: Vec<(Key, f64)> }
#[derive(Clone, Debug, PartialEq)]
pub struct Check { pub level: Level, pub name: Said, pub say: Said, /** Where it shows. */ pub at: Option<[f64; 3]>, pub fix: Option<Fix> }

/// The next tenth of a millimetre above and below.
pub(crate) fn up(v: f64) -> f64 { r3((v * 10.0 - 1e-6).ceil() / 10.0) }
/// Between an edge of the board and its wall, where parts stand out so far over that edge.
pub(crate) fn gap(over: f64, usual: f64) -> f64 { if over > usual - 0.1 + 1e-6 { up(over + 0.2) } else { usual } }
fn down(v: f64) -> f64 { r3((v * 10.0 + 1e-6).floor() / 10.0) }
pub(crate) fn who(t: &Thing) -> Said { Said::known(t.name.clone()).then(Said::name(t.id.clone()), " ") }
fn fix(say: Said, k: &'static str, v: f64) -> Option<Fix> { Some(Fix { say, to: vec![(Key(k, 0), v)] }) }
/// A place on the outside of a wall.
fn on_wall(m: &Fit, l: Look, s: f64, z: f64) -> [f64; 3] { let (u, n) = l.ways(); [u[0] * s + n[0] * m.xo, u[1] * s + n[1] * m.yo, z] }

pub fn all(b: &Board, c: &Set, m: &Fit) -> Vec<Check> {
    let mut v: Vec<Check> = vec![];
    let mut add = |level, name: Said, say: Said, at, fix| v.push(Check { level, name, say, at, fix });
    use Level::*;

    if b.live {
        let open: Vec<&str> = b.things.iter().filter(|t| t.live && m.cut_of(t.no).is_some()).map(|t| &t.id[..]).collect();
        let lid = m.lid.iter().any(|q| q.over != Over::Button) || !m.slits.is_empty() || m.fan.is_some();
        let way_in = match (open.is_empty(), lid) {
            (true, false) => Said::default(), (false, false) => say!("The opening at {} lets a finger or a wire near live parts.", list(&open)),
            (true, true) => say!("Holes in the case let a wire near live parts."), (false, true) => say!("The opening at {} and holes in the case let a finger or a wire near live parts.", list(&open)),
        };
        add(Warn, say!("This board carries the mains"), Said::join([say!("Touching it can kill."), way_in, say!("Usual printing plastic burns. Don't plug it in before someone qualified has checked the board and the case.")], " "), None, None);
    }
    // the board goes in from above, so what stands out over its edge has more room there
    for (i, o) in crate::over(b, m.off).into_iter().enumerate().filter(|(i, _)| m.gaps[*i] > c.gap + 1e-6) {
        let (l, far) = (Look::WALLS[i], |q: [f64; 5]| [m.off[1] - b.d / 2.0 - q[1], q[2] - m.off[0] - b.w / 2.0, q[3] - m.off[1] - b.d / 2.0, m.off[0] - b.w / 2.0 - q[0]][i]);
        let Some(t) = b.things.iter().find(|t| [t.above, t.below].into_iter().flatten().any(|q| (far(q) - o).abs() < 1e-6)) else { continue };
        let [x, y] = t.middle();
        add(Ok, say!("Room for {}", who(t)), { let o = crate::say(o); match l { Look::Front => say!("It stands out {o} mm over the edge of the board, so the case is wider in front."), Look::Right => say!("It stands out {o} mm over the edge of the board, so the case is wider on the right."), Look::Back => say!("It stands out {o} mm over the edge of the board, so the case is wider at the back."), _ => say!("It stands out {o} mm over the edge of the board, so the case is wider on the left.") } }, Some([x, y, m.top + t.high()]), None);
    }
    // the corners of the board in the rounding of the walls
    let (hx, hy) = (b.w / 2.0 + m.off[0].abs(), b.d / 2.0 + m.off[1].abs());
    let (dx, dy) = (hx - b.r - (m.xi - m.ri), hy - b.r - (m.yi - m.ri));
    let left = if dx > 0.0 && dy > 0.0 { m.ri - dx.hypot(dy) - b.r } else { c.gap };
    if left < 0.3f64.min(c.gap - 1e-6) {
        let works = |ro: f64| { let ri = (ro - c.wall).max(0.5); let (x, y) = (hx - b.r - m.xi + ri, hy - b.r - m.yi + ri); !(x > 0.0 && y > 0.0) || ri - x.hypot(y) - b.r >= 0.4f64.min(c.gap - 1e-6) };
        let r = (5..=(c.corner * 10.0) as u32).rev().map(|i| f64::from(i) / 10.0).find(|r| works(*r)).unwrap_or(0.5);
        add(Bad, say!("The corners of the board hit the fillet"), if left < 0.0 { say!("{} mm are missing in every corner.", crate::say(-left)) } else { say!("Only {} mm are left in every corner.", crate::say(left)) }, Some([hx.copysign(m.off[0]), hy.copysign(m.off[1]), m.top]), fix(say!("Corners R{}", crate::say(r)), "corner", r));
    }
    // pins and parts below
    let deep = b.things.iter().filter_map(|t| t.below.map(|q| (t, q[4]))).max_by(|a, b| a.1.total_cmp(&b.1));
    if let Some((t, h)) = deep && h > c.below - 0.3 + 1e-6 {
        let g = up(h + 0.5);
        let q = flat_of(t.below.unwrap_or_default()).mid();
        add(if h > c.below { Bad } else { Warn }, if h > c.below { say!("The board does not reach its posts") } else { say!("It nearly touches the floor") }, say!("{} stands out {} mm below the board. There is room for {} mm.", who(t), crate::say(h), crate::say(c.below)), Some([q[0], q[1], m.under - h]), fix(say!("Room below {} mm", crate::say(g)), "below", g));
    }
    // posts between the parts below
    let mut near: Option<(f64, &Thing, &crate::Post)> = None;
    for p in m.posts.iter().filter(|p| p.bore > 0.0) { for t in &b.things { if let Some(q) = t.below { let e = flat_of(q).hit(p.x, p.y, p.r); if near.is_none_or(|n| e > n.0) { near = Some((e, t, p)); } } } }
    if let Some((e, t, p)) = near && e > -0.2 + 1e-6 {
        let d = down(2.0 * (p.r - e - 0.2));
        add(if e > 0.0 { Bad } else { Warn }, if e > 0.0 { say!("A post hits {}", t.id) } else { say!("A post nearly touches {}", t.id) }, if t.id == p.id { say!("Something is fitted in the hole {} below the board.", p.id) } else { say!("{} is beside the hole {} below the board.", who(t), p.id) }.then(if e > 0.0 { say!("{} mm are missing.", crate::say(e)) } else { say!("Only {} mm are left.", crate::say(-e)) }, " "), Some([p.x, p.y, m.under]), if d >= p.bore + 1.2 - 1e-6 && d >= 3.0 { fix(say!("Posts ⌀{} mm", crate::say(d)), "post", d) } else { None });
    }
    // the air under the lid
    let tall = b.things.iter().filter(|t| t.above.is_some()).max_by(|a, b| a.high().total_cmp(&b.high()));
    if let Some(t) = tall {
        let (air, [x, y]) = (m.rim - m.top - t.high(), t.middle());
        if air < 0.5 - 1e-6 { let a = up(c.above + 0.5 - air); add(Warn, say!("{} nearly touches the lid", who(t)), say!("Only {} mm of air are left.", crate::say(air)), Some([x, y, m.rim]), fix(say!("Air {} mm", crate::say(a)), "above", a)); }
        else { add(Ok, say!("The lid closes"), say!("{} is the tallest part. {} mm of air are left above it.", who(t), crate::say(air)), Some([x, y, m.top + t.high()]), None); }
    }

    // openings
    let limits = |w: &crate::Want| { let k = m.cut_of(w.no); (if k.is_some_and(|k| k.depth > 0.0) { 1.0 } else { c.floor + 0.2 }, m.rim - WEB) };
    for w in &m.wants {
        let Some(t) = b.thing(w.no) else { continue };
        let (s, one) = (w.big.mid()[0], m.cut_of(w.no).is_some_and(|k| k.nos.len() > 1));
        let left = m.flat(w.look) - s.abs() - w.big.w() / 2.0;
        if left < 0.5 - 1e-6 {
            let r = down(c.corner - (0.6 - left));
            add(if left < 0.0 { Bad } else { Warn }, say!("{} is close to a corner", who(t)), if left < 0.0 { say!("Its opening runs {} mm into the fillet.", crate::say(-left)) } else { say!("Only {} mm of flat wall are left beside its opening.", crate::say(left)) }, Some(on_wall(m, w.look, s, w.big.mid()[1])), if r >= 0.5 { fix(say!("Corners R{}", crate::say(r)), "corner", r) } else { let g = up(c.gap + 0.6 - left); fix(say!("Gap {} mm", crate::say(g)), "gap", g) });
        }
        let (low, high) = limits(w);
        if w.big.y1 > high + 1e-6 { let a = up(c.above + (m.rim - m.top).max(4.0) - (m.rim - m.top) + w.big.y1 - high); add(Bad, say!("The opening of {} reaches the lid", who(t)), say!("It needs {} mm more wall above it.", crate::say(w.big.y1 - high)), Some(on_wall(m, w.look, s, m.rim)), fix(say!("Air {} mm", crate::say(a)), "above", a)); }
        if !one && w.big.y0 < low - 1e-6 { let g = up(c.below + low - w.big.y0); add(Bad, say!("The opening of {} reaches the floor", who(t)), say!("It needs {} mm more room below the board.", crate::say(low - w.big.y0)), Some(on_wall(m, w.look, s, c.floor)), fix(say!("Room below {} mm", crate::say(g)), "below", g)); }
        if c.room_of(w.no) < 0.2 - 1e-6 { let own = c.own.iter().any(|o| o.0 == w.no && o.2.is_some()); add(Warn, say!("Little room around the plug of {}", who(t)), say!("Printed openings come out up to 0.2 mm smaller than drawn."), Some(on_wall(m, w.look, s, w.big.mid()[1])), Some(Fix { say: say!("Room 0.3 mm"), to: vec![(Key("room", if own { w.no } else { 0 }), 0.3)] })); }
        if m.cut_of(w.no).is_none() { add(Bad, say!("{} gets no opening", who(t)), say!("There is no flat wall in front of it."), Some(on_wall(m, w.look, s, w.big.mid()[1])), None); }
    }
    for k in &m.cuts {
        if k.nos.len() > 1 { let l = k.nos.iter().filter_map(|n| b.thing(*n)).map(|t| Said::name(t.id.clone())).reduce(|a, b| say!("{a} and {b}")).unwrap_or_default(); add(Ok, say!("{l} share one opening"), say!("Almost no wall would be left between them."), Some(on_wall(m, k.look, k.big.mid()[0], k.big.mid()[1])), None); }
        if let Some(q) = m.cuts.iter().filter(|q| q.look == k.look).find(|q| (0.0..THIN - 1e-6).contains(&(q.big.x0 - k.big.x1))) { let l = [k, q].map(|c| b.thing(c.nos[0]).map_or(String::new(), |t| t.id.clone())); add(Warn, say!("Thin wall between {} and {}", l[0], l[1]), say!("{} mm of wall are left between their openings.", crate::say(q.big.x0 - k.big.x1)), Some(on_wall(m, k.look, k.big.x1, k.big.mid()[1])), None); }
    }
    // holes in the lid beside the screws
    for q in &m.lid {
        let Some(t) = b.thing(q.no) else { continue };
        if let Some(p) = m.posts.iter().find(|p| p.over.is_some_and(|r| q.at.hit(p.x, p.y, r) > 0.0)) { let (of, pillar) = (&t.id, &p.id); add(Bad, match q.over { Over::Light => say!("The hole for the light of {of} cuts into the pillar at {pillar}"), Over::Button => say!("The button of {of} cuts into the pillar at {pillar}"), Over::Driver(_) => say!("The hole for the screwdriver of {of} cuts into the pillar at {pillar}"), Over::Plug => say!("The opening of {of} cuts into the pillar at {pillar}") }, say!("They are too close to each other."), Some([q.at.mid()[0], q.at.mid()[1], m.out]), None); }
    }
    airs(c, m, &mut add);
    let side: Vec<&Thing> = b.things.iter().filter(|t| t.kind == Kind::Inner && !c.opens(t)).collect();
    if !side.is_empty() { let l: Vec<&str> = side.iter().map(|t| &t.id[..]).collect(); add(Ok, say!("No opening for {}", list(&l)), if l.len() == 1 { say!("Its cable stays inside.") } else { say!("Their cables stay inside.") }, None, None); }

    for t in b.things.iter().filter(|t| t.kind == Kind::Inner && t.mouth.is_none() && t.name == "Screw terminal") { let [x, y] = t.middle(); if (b.w / 2.0 - (x - m.off[0]).abs()).min(b.d / 2.0 - (y - m.off[1]).abs()) < 10.0 { add(Warn, say!("{} looks into the board", who(t)), say!("Its wires would come from the inside. Check on the board that it is the right way round."), Some([x, y, m.top + t.high()]), None); } }

    // screws
    match &m.screw {
        Some(s) => {
            if s.bite < s.least - 1e-6 { let g = up(c.below + s.least - s.bite); add(Warn, say!("The screws hold on {} mm only", crate::say(s.bite.max(0.0))), say!("{} × {} is the longest that fits. {} mm are better.", s.screw.name, crate::say(s.long), crate::say(s.least)), m.posts.first().map(|p| [p.x, p.y, m.under]), if s.least - s.bite < 12.0 { fix(say!("Room below {} mm", crate::say(g)), "below", g) } else { None }); }
            else { add(Ok, say!("Screws {} × {}", s.screw.name, crate::say(s.long)), { let (n, bite) = (m.posts.iter().filter(|p| p.bore > 0.0).count(), crate::say(s.bite)); if c.hold == Hold::Insert && s.screw.insert.is_some() { say!("{n} with flat heads. They hold on {bite} mm in brass inserts.") } else { say!("{n} with flat heads. They hold on {bite} mm in the plastic.") } }, m.posts.first().map(|p| [p.x, p.y, m.out]), None); }
        }
        None if !b.pegs.iter().any(|p| c.own(p.no).0 != app_doc::case::Way::Closed) => add(Warn, say!("The board has no holes for screws"), say!("It lies on its corners, and the lid is only pressed in. Tape or a drop of glue holds it."), None, None),
        None => add(Warn, say!("The holes are too small for screws"), say!("The lid is only pressed in."), None, None),
    }
    let bare: Vec<Said> = m.posts.iter().filter(|p| p.over.is_none() && p.bore > 0.0).map(|p| p.id.clone()).collect();
    if !bare.is_empty() { add(Warn, say!("The lid does not reach the board at {}", lists(&bare)), say!("Parts stand too close to the hole."), m.posts.iter().find(|p| p.over.is_none()).map(|p| [p.x, p.y, m.top]), None); }

    // the printer
    for (k, v) in [("wall", c.wall), ("lid", c.lid), ("floor", c.floor)] {
        let least = if k == "wall" { THIN } else { 0.8 };
        if v >= least - 1e-6 { continue; }
        let (is, to) = (crate::say(v), crate::say(least));
        let (name, mend) = match k { "wall" => (say!("The walls are too thin"), say!("Walls {to} mm")), "lid" => (say!("The lid is too thin"), say!("Lid {to} mm")), _ => (say!("The floor is too thin"), say!("Floor {to} mm")) };
        let why = if k == "wall" { say!("{is} mm is less than three lines of a {} mm nozzle.", crate::say(LINE)) } else { say!("{is} mm is less than four layers.") };
        add(if v < least * 0.6 { Bad } else { Warn }, name, why, None, fix(mend, k, least));
    }
    // what is not known for sure
    let guess: Vec<&str> = b.things.iter().filter(|t| t.guess && t.above.is_some_and(|q| q[4] > 0.5 * (m.rim - m.top))).map(|t| &t.id[..]).collect();
    if !guess.is_empty() { add(Warn, say!("The height of {} is a guess", list(&guess)), say!("There is no 3D model. Measure it before you print."), None, None); }
    if b.odd { add(Warn, say!("The board is not a plain rectangle"), say!("The case is a box around it."), None, None); }
    v.sort_by_key(|k| k.level);
    v
}
fn place(l: Look) -> Said { match l { Look::Front => say!("in front"), Look::Right => say!("on the right"), Look::Back => say!("at the back"), Look::Left => say!("on the left"), Look::Up => say!("in the lid") } }
/// Ways for the air.
fn airs(c: &Set, m: &Fit, add: &mut impl FnMut(Level, Said, Said, Option<[f64; 3]>, Option<Fix>)) {
    use Level::*;
    let at = |l: Look, [x, y]: [f64; 2]| if l == Look::Up { [x, y, m.out] } else { on_wall(m, l, x, y) };
    for l in &c.slits { if !m.slits.iter().any(|s| s.look == *l) { add(Warn, say!("No room for slits {place}", place = place(*l)), if *l == Look::Up { say!("Holes and screws take up the lid.") } else { say!("Plugs take up the wall, or it is too low.") }, None, None); } }
    if let Some((l, size)) = c.fan {
        match m.fan {
            None => { let f = m.fan_for(l, c); add(Bad, say!("No room for a fan of {} mm {place}", crate::say(size), place = place(l)), match f { Some(_) => say!("Something else is in the way there."), None if l != Look::Up && m.fan_for(Look::Up, c).is_some() => say!("Not even for a small one. There is room in the lid."), None => say!("Not even for a small one.") }, None, f.and_then(|f| fix(say!("A fan of {} mm", crate::say(f)), "fan", f))); }
            Some(f) => {
                let [x, y] = f.at;
                let (open, hole) = (m.open_area(None), std::f64::consts::PI * (f.size / 2.0 - 1.0).powi(2) / 100.0);
                if open == 0.0 { add(Warn, say!("The fan has no second way for the air"), say!("What it blows has to get in or out somewhere else. Put slits on the side away from it."), Some(at(l, [x, y])), None); }
                else if open < 0.7 * hole { add(Warn, say!("Few slits for this fan"), say!("They are open {} cm², the fan {} cm². It blows less than it could.", say1(open), say1(hole)), Some(at(l, [x, y])), None); }
                else { add(Ok, say!("The fan fits {place}", place = place(l)), say!("It is screwed on from outside, with four holes of {} mm, {} mm apart.", crate::say(f.bore), crate::say(f.step)), Some(at(l, [x, y])), None); }
            }
        }
    }
    if let Some(s) = m.slits.first() { add(Ok, count(m.slits.len()), say!("Together they are open {} cm².", say1(m.open_area(None))), Some(at(s.look, s.at.mid())), None); }
}
fn say1(v: f64) -> String { format!("{:.1}", v) }
fn count(n: usize) -> Said { say!("One slit for air|{n} slits for air", n = n) }
/// `J1`, `J1 and J2`, `J1, J2 and 3 more`.
pub(crate) fn list(l: &[&str]) -> Said { lists(&l.iter().map(|a| Said::name((*a).to_owned())).collect::<Vec<_>>()) }
fn lists(l: &[Said]) -> Said { match l { [] => Said::default(), [a] => a.clone(), [a, b] => say!("{a} and {b}"), [a, b, c] => say!("{a}, {b} and {c}"), [a, b, r @ ..] => say!("{a}, {b} and {} more", r.len()) } }
