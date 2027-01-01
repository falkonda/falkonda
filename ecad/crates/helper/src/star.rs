//! Net ties: nets that meet at just one place, such as the grounds of a converter. Each is a part of its own, so
//! that the board knows where the place is and the nets stay apart everywhere else.

use ecad_say::{Said, say, word};
use crate::place::{Drawer, LEFT, Plan, RIGHT, Thing, Tip, UP, DOWN, carry_out, power_name, steps, symbol, width_of};
use crate::room::{Room, STEP};
use ecad_edit::EditError;
use ecad_geom::{Nm, Pt, parse_mm, pt};
use ecad_roles::NetKind;
use ecad_schematic::{Design, LabelKind, Nets, unescape};

/// Net ties of the libraries join up to so many. More nets take several, all with the first net.
const MOST: usize = 4;

/// How the copper of the place looks.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Bridge {
    /// Pads of 0.5 mm in one piece, for signals and quiet grounds.
    #[default]
    Small,
    /// Pads of 2 mm, for currents of several amperes.
    Wide,
    /// Holes of 0.3 mm, which join the nets on both sides of the board.
    Through,
}

impl Bridge {
    pub const ALL: [Bridge; 3] = [Bridge::Small, Bridge::Wide, Bridge::Through];

    fn footprint(self, count: usize) -> String {
        let kind = match self {
            Bridge::Small => "SMD_Pad0.5mm",
            Bridge::Wide => "SMD_Pad2.0mm",
            Bridge::Through => "THT_Pad0.3mm",
        };
        format!("NetTie:NetTie-{count}_{kind}")
    }
}

/// A net that can go to a tie, by its name.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Joinable {
    pub name: String,
    pub is_ground: bool,
    /// How many pins are on it.
    pub pins: usize,
}

/// The nets of a page that have a name, grounds first and the larger ones before the others. Supplies and signals
/// come after them.
pub fn joinable(design: &Design, nets: &Nets, sheet: usize) -> Vec<Joinable> {
    let kinds = Drawer::new(design, nets).view.kinds;
    let mut out = Vec::new();
    for (n, net) in nets.all.iter().enumerate() {
        if net.members.is_empty() && tip_of(design, nets, sheet, n).is_some() {
            let is_ground = kinds.get(n) == Some(&NetKind::Ground);
            out.push(Joinable { name: net.name.clone(), is_ground, pins: net.nodes.len() });
        }
    }
    out.sort_by_key(|j| (!j.is_ground, std::cmp::Reverse(j.pins), j.name.clone()));
    out
}

/// How a net is called on a page. `None` if it can't be reached there by a name.
fn tip_of(design: &Design, nets: &Nets, sheet: usize, net: usize) -> Option<Tip> {
    if let Some(name) = power_name(design, nets, net) {
        return Some(Tip::Power(name));
    }
    let name = unescape(&nets.all[net].name);
    if name.starts_with("Net-(") || name.starts_with("unconnected-(") {
        return None;
    }
    match name.strip_prefix(&design.sheets[sheet].name) {
        Some(own) if !own.is_empty() && !own.contains('/') => Some(Tip::Label(LabelKind::Local, own.to_owned())),
        _ if name.contains('/') => None,
        _ => Some(Tip::Label(LabelKind::Global, name)),
    }
}

/// The ends of the pins from the middle of a symbol, and the way that leads out of it.
fn pins(name: &str) -> Option<Vec<(Pt, Pt)>> {
    let doc = symbol("Device", name)?;
    let mut all = Vec::new();
    let mut open = vec![doc.root()];
    while let Some(node) = open.pop() {
        if doc.head(node) != Some("pin") {
            open.extend(doc.args(node).filter(|n| doc.head(*n).is_some()));
            continue;
        }
        let at = doc.find(node, "at")?;
        let number = |i| doc.arg(at, i).map(|a| doc.text(a).into_owned());
        let (x, y) = (parse_mm(&number(0)?)?, parse_mm(&number(1)?)?);
        let out = match number(2)?.as_str() {
            "0" => LEFT,
            "90" => DOWN,
            "180" => RIGHT,
            _ => UP,
        };
        let named = doc.arg(doc.find(node, "number")?, 0)?;
        all.push((doc.text(named).parse::<u32>().ok()?, pt(x, -y), out));
    }
    all.sort_by_key(|p| p.0);
    Some(all.into_iter().map(|p| (p.1, p.2)).collect())
}

/// Draws what joins these nets at one place of the board, and gives the new parts. The first net is the one all
/// others meet.
pub fn tie(design: &mut Design, sheet: usize, names: &[String], bridge: Bridge) -> Result<Result<Vec<String>, Said>, EditError> {
    let nets = Nets::new(design);
    let mut tips = Vec::new();
    for name in names {
        let Some(net) = nets.all.iter().position(|n| n.name == *name || unescape(&n.name) == *name) else {
            return Ok(Err(say!("There is no net {name}")));
        };
        let Some(tip) = tip_of(design, &nets, sheet, net) else {
            return Ok(Err(say!("{name} needs a name on this page first: put a label on it")));
        };
        if tips.contains(&tip) {
            return Ok(Err(say!("{name} is there twice")));
        }
        tips.push(tip);
    }
    let [first, others @ ..] = tips.as_slice() else { return Ok(Err(say!("Name two nets at least"))) };
    if others.is_empty() {
        return Ok(Err(say!("Name two nets at least")));
    }
    let mut room = Room::new(design, sheet);
    let mut things = Vec::new();
    let paper = design.page(sheet).paper.size;
    let size = [paper.x, paper.y].map(|v| (v * 1e6) as Nm);
    for some in others.chunks(MOST - 1) {
        let count = some.len() + 1;
        let Some(ends) = pins(&format!("NetTie_{count}")).filter(|p| p.len() == count) else {
            return Ok(Err(say!("The library has no net ties")));
        };
        let own: Vec<&Tip> = std::iter::once(first).chain(some).collect();
        // A symbol of a supply hangs on a short wire, a label is at the pin.
        let reach = |t: &Tip, out: Pt| match t {
            Tip::Power(_) if out.y == 0 => 2 * STEP + width_of(t) / 2,
            Tip::Power(_) => 6 * STEP,
            Tip::Label(..) => width_of(t) + STEP,
        };
        let far = |way: Pt| -> Nm {
            let all = ends.iter().zip(&own).filter(|(e, _)| e.1 == way);
            all.map(|((at, _), t)| at.x.abs().max(at.y.abs()) + reach(t, way)).max().unwrap_or(4 * STEP)
        };
        let even = |v: Nm| (v + 2 * STEP - 1) / (2 * STEP) * 2 * STEP;
        let [left, right, up, down] = [LEFT, RIGHT, UP, DOWN].map(|w| even(far(w).max(8 * STEP)));
        let near = pt(size[0] / 2, size[1] / 2);
        let Some(corner) = room.place(pt(left + right, up + down), near, pt(0, 0)) else {
            return Ok(Err(say!("There is no room on this page")));
        };
        let middle = corner + pt(left, up);
        things.push(Thing::Part {
            lib: format!("Device:NetTie_{count}"),
            at: middle,
            quarters: 0,
            value: "Net tie".to_owned(),
            footprint: bridge.footprint(count),
        });
        for ((at, out), tip) in ends.iter().zip(own) {
            let at = middle + *at;
            let is_ground = matches!(tip, Tip::Power(n) if NetKind::of_name(n) == Some(NetKind::Ground));
            let Tip::Power(_) = tip else {
                things.push(Thing::Tip { tip: tip.clone(), at, out: *out, ground: false });
                continue;
            };
            let way = if is_ground { DOWN } else { UP };
            let end = if out.y == 0 { at + steps(*out, 2) } else { at };
            if end != at {
                things.push(Thing::Wire(vec![at, end]));
            }
            things.push(Thing::Tip { tip: tip.clone(), at: end, out: way, ground: is_ground });
        }
        let shape = crate::room::Shape {
            boxes: vec![ecad_geom::Rect { min: corner, max: corner + pt(left + right, up + down) }],
            ..Default::default()
        };
        room.take(&shape);
    }
    let plan = Plan { sheet, things, joins: Vec::new(), splits: Vec::new(), names: Default::default() };
    match carry_out(design, word!("Net tie"), &nets, &[plan]) {
        Err(EditError::Unsupported(_, _)) => Ok(Err(say!("There is no room to draw it here without touching other wires"))),
        all => all.map(Ok),
    }
}
