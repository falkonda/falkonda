//! Brings pins of a chip out to plugs: each motor of a driver to one of its own, what steers it to another one, and
//! what is needed to put a program into a processor.

use ecad_say::word;
use crate::place::{At, Drawer, Plan, Thing, Tip, carry_out};
use crate::room::{Room, STEP};
use crate::rules::short;
use crate::view::Pin;
use ecad_edit::EditError;
use ecad_geom::{Pt, Rect, pt};
use ecad_roles::{driver, program, supply};
use ecad_schematic::{Design, Item, LabelKind, Nets, PinKind};

/// Pins of the longest plug that the library has.
const MOST: usize = 39;

/// What was drawn, each with what it is for.
#[derive(Clone, PartialEq, Default, Debug)]
pub struct Plugs {
    pub parts: Vec<String>,
    pub names: Vec<String>,
    /// There was no room for all.
    pub is_short: bool,
    pub sheet: usize,
}

/// One plug: what is on its pins from the top, and whether ground comes last.
struct Row {
    name: String,
    tips: Vec<Tip>,
    ground: bool,
}

/// Draws plugs for all pins of a chip that nothing is connected to. One step to undo.
pub fn bring_out(design: &mut Design, part: usize) -> Result<Plugs, EditError> {
    let nets = Nets::new(design);
    let mut drawer = Drawer::new(design, &nets);
    let Some(chip) = drawer.view.chips.iter().find(|c| c.units.contains(&part)).cloned() else {
        return Ok(Plugs::default());
    };
    let is_driver = driver::is_driver(&chip.library);
    let is_open = |p: &Pin| {
        let is_own = |(_, i): &(usize, Item)| matches!(i, Item::Pin { part, .. } if chip.units.contains(&(*part as usize)));
        let is_free = matches!(p.kind, PinKind::PowerIn | PinKind::NoConnect | PinKind::Free);
        let is_alone = p.net.and_then(|n| nets.all.get(n)).is_none_or(|net| net.items.iter().all(is_own));
        is_alone && !is_free && !p.crossed && !p.is_ground() && !supply::makes_itself(&p.name)
    };
    // Pins of one name are one line, as the wide outputs of a driver.
    let mut lines: Vec<(String, bool, Vec<At>)> = Vec::new();
    for p in chip.pins.iter().filter(|p| is_open(p)) {
        let Some(at) = drawer.pin_of(chip.part, &p.number) else { continue };
        let is_motor = is_driver && driver::is_output(&p.name, p.kind);
        if !is_motor && p.kind == PinKind::PowerOut {
            continue;
        }
        match lines.iter_mut().find(|l| l.0 == p.name && !p.name.is_empty()) {
            Some(l) => l.2.push(at),
            None => lines.push((p.name.clone(), is_motor, vec![at])),
        }
    }
    let sheet = design.parts[part].sheet;
    lines.retain(|l| l.2.iter().all(|p| design.parts[p.part].sheet == sheet));
    drawer.rooms.insert(sheet, Room::new(design, sheet));
    let (mut motors, others): (Vec<_>, Vec<_>) = lines.into_iter().partition(|l| l.1);
    motors.sort_by(|a, b| a.0.trim_start_matches("~{").cmp(b.0.trim_start_matches("~{")));
    let mut rows: Vec<Row> = Vec::new();
    // Three wires drive one motor without brushes, and two each any other.
    let each = if motors.len() == 3 { 3 } else { 2 };
    let many = motors.len() > each;
    for (i, pair) in motors.chunks(each).enumerate() {
        let name = if many { format!("Motor {}", i + 1) } else { "Motor".to_owned() };
        let tips = pair.iter().map(|l| drawer.name_line(&chip.reference, &l.0, &l.2)).collect();
        rows.push(Row { name, tips, ground: false });
    }
    for chunk in others.chunks(MOST) {
        let name = if is_driver { "Control" } else { "Pins" }.to_owned();
        let tips = chunk.iter().map(|l| drawer.name_line(&chip.reference, &l.0, &l.2)).collect();
        rows.push(Row { name, tips, ground: true });
    }
    let (mut out, plan) = lay(drawer, part, rows);
    if let Some(plan) = plan {
        out.parts = carry_out(design, word!("Bring pins out to plugs"), &nets, &[plan])?;
    }
    Ok(out)
}

/// Draws the plug through which a processor gets its program. One step to undo.
pub fn program_plug(design: &mut Design, part: usize) -> Result<Plugs, EditError> {
    let nets = Nets::new(design);
    let mut drawer = Drawer::new(design, &nets);
    let Some(chip) = drawer.view.chips.iter().find(|c| c.units.contains(&part)).cloned() else {
        return Ok(Plugs::default());
    };
    let Some(family) = program::family(&chip.name) else { return Ok(Plugs::default()) };
    let sheet = design.parts[part].sheet;
    drawer.rooms.insert(sheet, Room::new(design, sheet));
    let mut tips: Vec<Tip> = Vec::new();
    for word in family.plug {
        let Some(p) = chip.pins.iter().find(|p| program::is_called(&p.name, word)) else { continue };
        let Some(at) = drawer.pin_of(chip.part, &p.number).filter(|at| design.parts[at.part].sheet == sheet) else {
            continue;
        };
        if p.crossed {
            let page = design.page(sheet);
            let marks = page.no_connects.iter().filter(|m| m.at == at.tip);
            drawer.things.extend(marks.map(|m| Thing::Erase(m.node)));
        }
        let items = |n: usize| nets.all.get(n).map_or(0, |net| net.items.len());
        let is_alone = at.net.is_none_or(|n| items(n) <= 1) && p.kind != PinKind::PowerIn;
        tips.push(if is_alone || p.crossed { drawer.name_line(&chip.reference, family.calls(word).unwrap_or(&p.name), &[at]) } else { drawer.tip(at) });
    }
    // Symbols of supplies stand above, labels below them.
    tips.sort_by_key(|t| matches!(t, Tip::Label(..)));
    let rows = vec![Row { name: "Program".to_owned(), tips, ground: true }];
    let (mut out, plan) = lay(drawer, part, rows);
    if let Some(plan) = plan {
        out.parts = carry_out(design, word!("Draw the plug for the program"), &nets, &[plan])?;
    }
    Ok(out)
}

/// Finds a place for each plug.
fn lay(mut drawer: Drawer, part: usize, rows: Vec<Row>) -> (Plugs, Option<Plan>) {
    let sheet = drawer.design.parts[part].sheet;
    let ends: Vec<Pt> = drawer.design.pins(&drawer.design.parts[part]).map(|p| p.at).collect();
    let grid = drawer.design.symbol(&drawer.design.parts[part]).at;
    let grid = ends.first().copied().unwrap_or(grid);
    let body = Rect::of(ends);
    let ground = Tip::Power(drawer.ground.clone());
    let mut out = Plugs { sheet, ..Plugs::default() };
    for row in rows.into_iter().filter(|r| !r.tips.is_empty()) {
        // Out of a board at the right, as current comes in at the left.
        let near = |size: Pt| pt(body.max.x + size.x / 2 + 16 * STEP, body.min.y / 2 + body.max.y / 2);
        let ground = row.ground.then(|| ground.clone());
        if drawer.draw_plug(sheet, &row.name, row.tips, ground, near, grid) {
            out.names.push(row.name);
        } else {
            out.is_short = true;
        }
    }
    if out.names.is_empty() {
        return (out, None);
    }
    let plan = Plan { sheet, things: drawer.things, joins: drawer.joins, names: drawer.names, splits: Vec::new() };
    (out, Some(plan))
}

impl Drawer<'_> {
    /// The name of a pin as a label at all pins of this line, and at the plug.
    fn name_line(&mut self, reference: &str, pin: &str, places: &[At]) -> Tip {
        let plain: String = short(pin).chars().map(|c| if c.is_ascii_alphanumeric() || "+-/".contains(c) { c } else { '_' }).collect();
        // The first of several names says most: `TXD0/IO1`.
        let plain = plain.split('/').find(|t| !t.is_empty()).unwrap_or("PIN").to_owned();
        let own = format!("{}_{plain}", reference.trim_end_matches('?'));
        let all = [plain, own.clone()].into_iter().chain((2..).map(|k| format!("{own}_{k}")));
        let name = all.into_iter().find(|n| !self.is_taken(n)).unwrap_or(own);
        let tip = Tip::Label(LabelKind::Local, name);
        if let Some(first) = places.first() {
            self.made.insert((usize::MAX, first.part, first.index), tip.clone());
        }
        self.joins.push(places.iter().map(|p| (p.part, p.index)).collect());
        self.name_pins(places, &tip);
        tip
    }
}
