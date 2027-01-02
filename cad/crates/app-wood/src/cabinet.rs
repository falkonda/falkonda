//! A cabinet out of a few numbers. It stands on the ground, its front looks along -Y, its left lower corner lies in the beginning.
//!
//! The rules are those of the trade: the first row of holes 37 mm behind the front and the holes 32 mm from each other (System 32), cups of 35 mm
//! for the hinges, slides of 12.7 mm beside each drawer.
use crate::join::along;
use crate::{free, Board, How, Op, Plan, Stuff, Tool, Use, num};
use ecad_say::{Said, say};
use kern_math::Vec3;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Doors { #[default] None, One, Two }
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Rear { None, /** In grooves all around. */ #[default] Groove, /** Screwed on from behind. */ On }

/// What a cabinet should be.
#[derive(Clone, Debug, PartialEq)]
pub struct Ask {
    /// Outside, without doors and fronts.
    pub w: f64,
    pub d: f64,
    pub h: f64,
    /// The sheet, the thin one for the back and the bottoms of drawers, and the one for the sides of drawers.
    pub t: f64,
    pub thin: f64,
    pub side: f64,
    pub how: How,
    pub rear: Rear,
    /// How high it stands over the ground.
    pub plinth: f64,
    /// So many compartments side by side.
    pub cols: usize,
    /// In each of them: shelves, whether they can be moved, and drawers.
    pub shelves: usize,
    pub loose: bool,
    /// A whole row of holes, not only those around each shelf.
    pub rows: bool,
    pub doors: Doors,
    pub drawers: usize,
    /// How high the front of a drawer is when there are doors below.
    pub front: f64,
    /// Between the two screws of a handle; 0 for none.
    pub handle: f64,
    /// How thick the band on the edges is.
    pub band: f64,
    /// Newtons on a square millimetre, for the note about shelves that sag.
    pub stiff: f64,
}
impl Default for Ask {
    fn default() -> Self { Self { w: 800.0, d: 400.0, h: 900.0, t: 18.0, thin: 8.0, side: 12.0, how: How::default(), rear: Rear::Groove, plinth: 80.0, cols: 1, shelves: 2, loose: true, rows: false, doors: Doors::Two, drawers: 0, front: 160.0, handle: 128.0, band: 1.0, stiff: 8500.0 } }
}

/// Between two holes of a row, and from the front to the row.
const HOLE: f64 = 32.0;
const FROM: f64 = 37.0;
/// The gap around each front, all of it, and behind it.
const GAP: f64 = 3.0;
const AIR: f64 = 2.0;
/// A slide beside a drawer, with a hair of room.
const SLIDE: f64 = 13.0;
/// How far the back stands in from behind.
const INSET: f64 = 10.0;

/// How many hinges a door needs, by its height and its weight in kg.
pub fn hinges(h: f64, kg: f64) -> usize { let a = if h <= 900.0 { 2 } else if h <= 1600.0 { 3 } else if h <= 2000.0 { 4 } else { 5 }; let b = if kg <= 6.0 { 2 } else if kg <= 12.0 { 3 } else if kg <= 17.0 { 4 } else { 5 }; a.max(b) }
/// For a door that covers a side by so much: how far from its edge the cup begins, and the plate (0, 3, 6 or 9 mm) that goes with it. `half` is a
/// cranked hinge, for two doors on one upright. None where no usual one reaches.
pub fn hole_side(cover: f64, half: bool) -> Option<(f64, f64)> {
    let base = if half { 1.5 } else { 11.0 };
    [0.0, 3.0, 6.0, 9.0].iter().map(|h| (cover - base + h, *h)).filter(|k| (3.0 - 1e-9..=7.0 + 1e-9).contains(&k.0)).min_by(|a, b| (a.0 - 5.0).abs().total_cmp(&(b.0 - 5.0).abs()))
}
/// How far a shelf between two supports sags under `load` kg on a metre, in mm. `e` is its stiffness in N/mm².
pub fn sag(span: f64, deep: f64, t: f64, load: f64, e: f64) -> f64 { let q = load * 9.81 / 1000.0; 5.0 * q * span.powi(4) / (384.0 * e * deep * t.powi(3) / 12.0) }

/// Between what heights and what widths something may stand.
struct Room { x0: f64, x1: f64, z0: f64, z1: f64 }

#[allow(clippy::too_many_lines)]
pub fn cabinet(a: &Ask) -> Result<Plan, Said> {
    let (w, d, h, t) = (a.w, a.d, a.h, a.t);
    let cols = a.cols.max(1);
    let clear = (w - (cols + 1) as f64 * t) / cols as f64;
    if clear < 60.0 { return Err(if cols > 1 { say!("{cols} compartments do not fit into {} mm. Take fewer or a wider cabinet", num(w)) } else { say!("With sides of {} mm nothing is left between them. Make it wider", num(t)) }); }
    if h - a.plinth < 2.0 * t + 50.0 { return Err(say!("It is too low for what stands in it. Make it higher")); }
    if d < 100.0 { return Err(say!("It is too shallow. Make it at least 100 mm deep")); }
    let mut p = Plan::default();
    let (x, y, z) = (Vec3::X, Vec3::Y, Vec3::Z);
    let v = Vec3::new;
    let band = a.band;
    let (low, top) = (a.plinth + t, h - t);
    // how deep it is inside
    let deep = if a.rear == Rear::Groove { d - INSET - a.thin } else { d };

    let mut ups = vec![];
    ups.push(p.board(Board::between(say!("Left side"), Stuff::Sheet, v(0.0, 0.0, 0.0), v(t, d, h), z, -x).banded(-y, band)));
    ups.push(p.board(Board::between(say!("Right side"), Stuff::Sheet, v(w - t, 0.0, 0.0), v(w, d, h), z, x).banded(-y, band)));
    let bottom = p.board(Board::between(say!("Bottom"), Stuff::Sheet, v(t, 0.0, a.plinth), v(w - t, d, low), x, z).banded(-y, band));
    let lid = p.board(Board::between(say!("Top"), Stuff::Sheet, v(t, 0.0, top), v(w - t, d, h), x, z).banded(-y, band));
    let mut body = vec![ups[0], ups[1], bottom, lid];
    for i in 1..cols {
        let x0 = t + (clear + t) * i as f64 - t;
        let n = if cols == 2 { say!("Partition") } else { say!("Partition {i}") };
        let b = p.board(Board::between(n, Stuff::Sheet, v(x0, 0.0, low), v(x0 + t, deep, top), z, x).banded(-y, band));
        ups.insert(i, b);
        body.push(b);
    }
    if a.plinth > 1.0 {
        if a.plinth < 30.0 { p.note(say!("A base lower than 30 mm is hard to screw. Take 80 mm, or none")); }
        let back = 50.0_f64.min(d / 4.0);
        body.push(p.board(Board::between(say!("Base"), Stuff::Sheet, v(t, back, 0.0), v(w - t, back + t, a.plinth), x, -y)));
    }
    let col = |i: usize| (t + (clear + t) * i as f64, t + (clear + t) * i as f64 + clear);

    // what stands in front: doors below, drawers above, or only drawers
    let doors = match a.doors { Doors::None => 0, Doors::One => 1, Doors::Two => 2 };
    let (f0, f1) = (a.plinth, h);
    let split = if doors > 0 && a.drawers > 0 { f1 - a.front * a.drawers as f64 } else if a.drawers > 0 { f0 } else { f1 };
    if doors > 0 && a.drawers > 0 && split - f0 < 150.0 { return Err(say!("The drawers leave no room for doors. Make their fronts lower or take fewer")); }
    // room for hinges, slides and for a hand
    if doors > 0 {
        let wide = if cols == 1 { w / doors as f64 } else { clear + t };
        if wide < 150.0 { return Err(say!("Its doors would be only {} mm wide. Take one door, fewer compartments or none", num(wide.floor()))); }
        if split - f0 < 220.0 { return Err(say!("Its doors would be only {} mm high, too low for two hinges. Make it higher, or leave the doors away", num((split - f0).floor()))); }
    }
    if a.drawers > 0 && clear < 210.0 { return Err(say!("A compartment is {} mm wide. Drawers need 210 mm", num(clear.floor()))); }
    let mut shelf_top = top;
    if doors > 0 && a.drawers > 0 {
        for i in 0..cols { let (x0, x1) = col(i); body.push(p.board(one(Board::between(say!("Rail"), Stuff::Sheet, v(x0, 0.0, split - t / 2.0), v(x1, deep, split + t / 2.0), x, z).banded(-y, band), i, cols))); }
        shelf_top = split - t / 2.0;
    }

    // ---- shelves ----
    // the holes of all rows lie on one grid, so those of hinges and shelves are the same
    let grid = |q: f64| low + 48.0 + ((q - low - 48.0) / HOLE).round() * HOLE;
    let only_drawers = a.drawers > 0 && doors == 0;
    let many = if only_drawers { 0 } else { a.shelves };
    if only_drawers && a.shelves > 0 { p.note(say!("Drawers fill it from top to bottom, so there are no shelves. With doors it gets both")); }
    let bay = (shelf_top - low - many as f64 * t) / (many + 1) as f64;
    if many > 0 && bay < 60.0 { return Err(say!("{many} shelves do not fit into {} mm. Take fewer", num(shelf_top - low))); }
    let pin = 5.0;
    let setback = if doors > 0 { 20.0 } else { 0.0 };
    let mut shelves: Vec<(f64, f64)> = vec![];
    let mut pins = vec![];
    for k in 0..many {
        let mut z0 = low + (bay + t) * k as f64 + bay;
        if a.loose { let g = grid(z0 - pin / 2.0); z0 = g + pin / 2.0; pins.push(g); }
        shelves.push((z0, z0 + t));
        for i in 0..cols {
            let (x0, x1) = col(i);
            let n = if many == 1 { say!("Shelf") } else { say!("Shelf {}", k + 1) };
            let q = if a.loose { Board::between(n, Stuff::Sheet, v(x0 + 1.0, setback, z0), v(x1 - 1.0, deep - 2.0, z0 + t), x, z) } else { Board::between(n, Stuff::Sheet, v(x0, setback, z0), v(x1, deep, z0 + t), x, z) };
            let b = p.board(one(q.banded(-y, band), i, cols));
            if !a.loose { body.push(b); }
        }
    }
    if many > 0 {
        // books weigh about 100 kg on a square metre of shelf; wood goes on giving way, half as much again
        let s = 1.5 * sag(clear, deep - setback, t, 100.0 * deep / 1000.0, a.stiff);
        if s > clear / 200.0 { p.note(say!("Full of books a shelf of {} mm sags by about {} mm. Take thicker sheet or one more compartment", num(clear.round()), num(s.round().max(1.0)))); }
    }

    p.hold(&body, &a.how);

    // ---- holes for shelves ----
    let faces = |i: usize| [(ups[i], x, col(i).0), (ups[i + 1], -x, col(i).1)];
    // both sides of an upright between two compartments are drilled at the same places
    let blind = |b: usize, most: f64, p: &Plan| if b == ups[0] || b == ups[cols] { most.min(t - 3.0) } else { most.min((p.boards[b].t - 1.0) / 2.0) };
    if a.loose && many > 0 {
        let mut at: Vec<f64> = if a.rows { let mut v = vec![]; let mut q = grid(low + 100.0); while q < shelf_top - 80.0 { v.push(q); q += HOLE; } v } else { pins.iter().flat_map(|g| [g - HOLE, *g, g + HOLE]).collect() };
        at.extend(&pins);
        at.retain(|q| *q > low + 20.0 && *q < shelf_top - 20.0);
        at.sort_by(f64::total_cmp);
        at.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
        for i in 0..cols { for (b, n, x0) in faces(i) { let deep_ = blind(b, 10.0, &p); for g in &at { for q in [FROM, (deep - FROM).max(FROM + HOLE)] { if pins.contains(g) || free(&p.ops, b, v(x0, q, *g), -n, pin, deep_) { p.drill(b, v(x0, q, *g), -n, pin, deep_, Use::Shelf); } } } } }
        p.fit(say!("Shelf pin 5"), 4 * many * cols);
    }

    // ---- the back ----
    match a.rear {
        Rear::None => {}
        Rear::Groove => {
            let g = (t * 0.45).round().min(8.0);
            let y0 = d - INSET - a.thin;
            if y0 < 60.0 { return Err(say!("It is too shallow for a back in a groove. Screw it on")); }
            // a hair shorter than its grooves, so that it goes in
            let r = g - 1.0;
            let b = p.board(Board::between(say!("Back"), Stuff::Thin, v(t - r, y0, low - r), v(w - t + r, y0 + a.thin, top + r), if w > h { x } else { z }, -y));
            let play = a.how.play.max(0.2);
            for o in [ups[0], ups[cols], bottom, lid] { slot(&mut p, b, o, play, 1.0 + a.how.mill / 2.0); }
        }
        Rear::On => {
            let b = p.board(Board::between(say!("Back"), Stuff::Thin, v(1.0, d, a.plinth + 1.0), v(w - 1.0, d + a.thin, h - 1.0), if w > h { x } else { z }, y));
            let mut n = 0;
            let mut put = |p: &mut Plan, into: usize, at: Vec3| { p.ops.push(Op { board: b, add: false, tool: Tool::Drill { at: at + y * a.thin, dir: -y, d: 3.5, deep: a.thin, sink: None, what: Use::Screw } }); p.drill(into, at, -y, 2.0, 15.0, Use::Pilot); n += 1; };
            // in the uprights between their dowels, in the others away from the corners
            for q in along(h - a.plinth, 60.0, 200.0) { put(&mut p, ups[0], v(t / 2.0, d, a.plinth + q)); put(&mut p, ups[cols], v(w - t / 2.0, d, a.plinth + q)); }
            for q in along(w, 100.0, 200.0) { put(&mut p, bottom, v(q, d, a.plinth + t / 2.0)); put(&mut p, lid, v(q, d, h - t / 2.0)); }
            p.fit(say!("Chipboard screw 3 × 20"), n);
        }
    }

    // ---- doors ----
    if doors > 0 {
        let (z0, z1) = (f0 + GAP / 2.0, split - GAP / 2.0);
        let high = z1 - z0;
        // which edges the doors share: a door over each half, or over each compartment
        let list: Vec<(f64, f64, bool, usize)> = if cols == 1 {
            if doors == 1 { vec![(GAP / 2.0, w - GAP / 2.0, true, 0)] } else { vec![(GAP / 2.0, w / 2.0 - GAP / 2.0, true, 0), (w / 2.0 + GAP / 2.0, w - GAP / 2.0, false, 0)] }
        } else {
            (0..cols).map(|i| { let edge = |k: usize| if k == 0 { 0.0 } else if k == cols { w } else { t + (clear + t) * k as f64 - t / 2.0 }; (edge(i) + GAP / 2.0, edge(i + 1) - GAP / 2.0, i + 1 < cols, i) }).collect()
        };
        let mut heads = vec![];
        for (k, (x0, x1, left, c)) in list.iter().enumerate() {
            let name = if list.len() == 1 { say!("Door") } else if list.len() == 2 { if *left { say!("Left door") } else { say!("Right door") } } else { say!("Door {}", k + 1) };
            let mut q = Board::between(name, Stuff::Sheet, v(*x0, -AIR - t, z0), v(*x1, -AIR, z1), z, -y);
            q.band = [band; 4];
            let wide = x1 - x0;
            let kg = wide * high * t * 0.7e-6;
            if wide > 600.0 { p.note(say!("A door of {} mm is wide and heavy. Take two doors or more compartments", num(wide))); }
            let b = p.board(q);
            let (up, inner) = if *left { (ups[*c], col(*c).0) } else { (ups[*c + 1], col(*c).1) };
            let half = up != ups[0] && up != ups[cols];
            let cover = if *left { inner - x0 } else { x1 - inner };
            let Some((rim, plate)) = hole_side(cover, half) else { p.note(say!("No usual hinge lets a door cover a side of {} mm. Take sheet of 16 to 19 mm, or drill for your own hinge", num(t))); continue };
            if t < 15.0 { p.note(say!("The cup of a hinge is 13 mm deep. In a door of {} mm it comes out in front", num(t))); continue; }
            let n = hinges(high, kg);
            let s = if *left { 1.0 } else { -1.0 };
            let depth = blind(up, 12.0, &p);
            let fits = |q: f64| [-HOLE / 2.0, HOLE / 2.0].iter().all(|dz| free(&p.ops, up, v(inner, FROM, q + dz), if *left { -x } else { x }, 5.0, depth));
            let places = hinge_places(z0, z1, n, &shelves, &grid, &fits);
            if places.len() < n { p.note(say!("There is room for only {} of {n} hinges on a door. Make it higher or take a shelf out", places.len())); }
            let n = places.len();
            for at in places {
                let c0 = v(if *left { x0 + rim + 17.5 } else { x1 - rim - 17.5 }, -AIR, at);
                p.drill(b, c0, -y, 35.0, 13.0, Use::Cup);
                for dz in [-22.5, 22.5] { p.drill(b, c0 + v(s * 9.5, 0.0, dz), -y, 2.5, 10.0, Use::Hinge); }
                let n = if *left { -x } else { x };
                for dz in [-HOLE / 2.0, HOLE / 2.0] { p.drill(up, v(inner, FROM, at + dz), n, 5.0, depth, Use::Plate); }
            }
            heads.push((n, half, plate));
            if a.handle > 1.0 {
                let hx = if *left { x1 - 40.0 } else { x0 + 40.0 };
                let knob = high < a.handle + 120.0;
                let half = if knob { 0.0 } else { a.handle / 2.0 };
                // at the upper end of a low one, in the middle of a tall one
                let hz = if z0 > 1000.0 { z0 + 60.0 + half } else if z1 < 1100.0 { z1 - 60.0 - half } else { 1000.0_f64.max(z0 + 60.0 + half) };
                for dz in if knob { &[0.0][..] } else { &[-0.5, 0.5] } { p.ops.push(Op { board: b, add: false, tool: Tool::Drill { at: v(hx, -AIR, hz + dz * a.handle), dir: -y, d: 5.0, deep: t, sink: None, what: Use::Handle } }); }
                p.fit(grip(a.handle, knob), 1);
            }
        }
        for (n, half, plate) in heads { p.fit(if half { say!("Hinge 35 mm, for two doors on one side (half overlay)") } else { say!("Hinge 35 mm, full overlay") }, n); p.fit(say!("Plate for the hinge, {} mm high", num(plate)), n); }
    }

    // ---- drawers ----
    if a.drawers > 0 {
        let (z0, z1) = if doors > 0 { (split, f1) } else { (f0, f1) };
        let each = (z1 - z0) / a.drawers as f64;
        let long = (((deep - 6.0) / 50.0).floor() * 50.0).min(700.0);
        if long < 250.0 { return Err(say!("Drawer slides begin at 250 mm, and inside it is only {} mm deep", num(deep))); }
        let under = if doors > 0 { split + t / 2.0 } else { low };
        for i in 0..cols {
            let (x0, x1) = col(i);
            let edge = |k: usize| if k == 0 { 0.0 } else if k == cols { w } else { t + (clear + t) * k as f64 - t / 2.0 };
            for k in 0..a.drawers {
                // counted from the top
                let (b0, b1) = (z1 - each * (k + 1) as f64, z1 - each * k as f64);
                let name = |s: Said| { let n = if a.drawers * cols == 1 { say!("Drawer") } else { say!("Drawer {}", i * a.drawers + k + 1) }; say!("{}, {}", n, s.inside()) };
                let (s0, s1) = (b0.max(under) + 15.0, b1.min(top) - 20.0);
                if s1 - s0 < 50.0 { return Err(say!("{} drawers are too many for this height. Their boxes would be lower than 50 mm", a.drawers)); }
                let room = Room { x0: x0 + SLIDE, x1: x1 - SLIDE, z0: s0, z1: s1 };
                let [l, r, f] = drawer(&mut p, a, &room, long, &name);
                let mut q = Board::between(name(say!("Panel")), Stuff::Sheet, v(edge(i) + GAP / 2.0, -AIR - t, b0 + GAP / 2.0), v(edge(i + 1) - GAP / 2.0, -AIR, b1 - GAP / 2.0), x, -y);
                q.band = [band; 4];
                let front = p.board(q);
                // the panel is screwed on from inside
                let mid = (edge(i) + edge(i + 1)) / 2.0;
                let inside = room.x1 - room.x0;
                // a long handle needs a wide front
                let knob = inside < a.handle + 90.0 + t;
                if a.handle > 1.0 {
                    // its screws go through the box as well
                    let hz = ((b0 + b1) / 2.0).clamp(s0 + 15.0, s1 - 15.0);
                    for dx in if knob { &[0.0][..] } else { &[-0.5, 0.5] } { for (b, at, deep) in [(front, -AIR, t), (f, a.side - AIR, a.side)] {
                        p.ops.push(Op { board: b, add: false, tool: Tool::Drill { at: v(mid + dx * a.handle, at, hz), dir: -y, d: 5.0, deep, sink: None, what: Use::Handle } });
                    } }
                    p.fit(grip(a.handle, knob), 1);
                }
                // its corners, as near to them as the other holes let it
                let (mx, mz) = ((inside / 4.0).clamp(46.0, 60.0), (s1 - s0) / 4.0);
                for (x0, sx) in [(room.x0 + mx, 1.0), (room.x1 - mx, -1.0)] { for (z0, sz) in [(s0 + 1.6 * mz, 1.0), (s1 - mz, -1.0)] {
                    let places = (0..8).flat_map(|i| (0..6).flat_map(move |j| [1.0, -1.0].map(|k| (x0 + sx * 4.0 * f64::from(i), z0 + sz * k * 4.0 * f64::from(j)))));
                    let found = places.into_iter().find(|(cx, cz)| *cz > s0 + 10.0 && *cz < s1 - 10.0 && free(&p.ops, f, v(*cx, a.side - AIR, *cz), -y, 9.0, a.side) && free(&p.ops, front, v(*cx, -AIR, *cz), -y, 2.5, t));
                    let Some((cx, cz)) = found else { p.note(say!("One of the screws behind a drawer's panel has no room. Three hold it as well")); continue };
                    p.ops.push(Op { board: f, add: false, tool: Tool::Drill { at: v(cx, a.side - AIR, cz), dir: -y, d: 4.5, deep: a.side, sink: None, what: Use::Screw } });
                    p.drill(front, v(cx, -AIR, cz), -y, 2.5, (t - 4.0).min(12.0), Use::Pilot);
                    p.fit(say!("Chipboard screw 4 × {}", num((a.side + t - 4.0).floor().min(30.0))), 1);
                } }
                // the slides
                let sz = if s1 - s0 > 80.0 { s0 + 38.0 } else { (s0 + s1) / 2.0 };
                let n = ((long - FROM - 20.0) / HOLE).floor();
                for q in [0.0, (n / 2.0).floor(), n] {
                    let sy = FROM + q * HOLE;
                    for (b, n, fx) in faces(i) { let deep_ = blind(b, 12.0, &p); p.drill(b, v(fx, sy, sz), -n, 5.0, deep_, Use::Slide); }
                    for (b, n, fx) in [(l, x, room.x0), (r, -x, room.x1)] { p.drill(b, v(fx, sy - AIR, sz), n, 2.5, (a.side - 3.0).min(10.0), Use::Slide); }
                }
                p.fit(say!("Pair of ball bearing slides, {} mm long, 12.7 mm wide", num(long)), 1);
            }
        }
    }
    Ok(p)
}
fn grip(h: f64, knob: bool) -> Said { if knob { say!("Knob") } else { say!("Handle {} mm", num(h)) } }
fn one(b: Board, i: usize, cols: usize) -> Board { if cols == 1 { b } else { Board { name: say!("{}, compartment {}", b.name, i + 1), ..b } } }

/// Where the hinges of a door sit: near its ends, on the grid of holes, and not where a shelf ends.
fn hinge_places(z0: f64, z1: f64, n: usize, shelves: &[(f64, f64)], grid: &dyn Fn(f64) -> f64, fits: &dyn Fn(f64) -> bool) -> Vec<f64> {
    let clear = |q: f64| shelves.iter().all(|(a, b)| q + 30.0 < *a || q - 30.0 > *b);
    let end = 100.0_f64.min((z1 - z0) / 4.0);
    let mut out: Vec<f64> = vec![];
    for s in along(z1 - z0, end, (z1 - z0 - 2.0 * end) / (n.max(2) - 1) as f64) {
        // in the middle between two holes
        let g = grid(z0 + s - HOLE / 2.0) + HOLE / 2.0;
        let spots: Vec<f64> = (0..16).map(|i| g + HOLE / 2.0 * if i % 2 == 0 { f64::from(i / 2) } else { -f64::from(i / 2 + 1) }).filter(|q| *q > z0 + 45.0 && *q < z1 - 45.0 && out.iter().all(|l| (*q - l).abs() > 60.0)).collect();
        // on the grid and away from shelves where that is possible
        let on = |q: &f64| ((*q - g) / HOLE).fract().abs() < 1e-6;
        let Some(q) = spots.iter().find(|q| on(q) && clear(**q) && fits(**q)).or_else(|| spots.iter().find(|q| clear(**q) && fits(**q))).or_else(|| spots.iter().find(|q| fits(**q))).copied() else { continue };
        out.push(q);
    }
    out
}

/// A groove for a thin board, longer by `more` where it ends inside of the other one.
pub(crate) fn slot(p: &mut Plan, thin: usize, into: usize, play: f64, more: f64) {
    let (b, o) = (&p.boards[thin], &p.boards[into]);
    let g = play / 2.0;
    // along both sides of the thin one: on as far as needed, and out where the other one ends, through its tongues as well
    let reach = |d: Vec3| -> (f64, f64) {
        let ((b0, b1), (o0, o1)) = (b.span(d), o.span(d));
        let cross = o.frame.z().dot(d).abs() > 0.9;
        if cross { return (b0 - g, b1 + g); }
        (if b0 - more < o0 + 1e-6 { (b0 - more).min(o0 - 1.0) } else { b0 - more }, if b1 + more > o1 - 1e-6 { (b1 + more).max(o1 + 1.0) } else { b1 + more })
    };
    // its floor a hair deeper than the board goes in
    let f = &b.frame;
    let ((x0, x1), (y0, y1)) = (reach(f.x()), reach(f.y()));
    let (ox, oy) = (f.origin().dot(f.x()), f.origin().dot(f.y()));
    let frame = f.with_origin(b.at(x0 - ox, y0 - oy, -g));
    let (l, w) = (x1 - x0, y1 - y0);
    let at = [(0.0, 0.0), (l, 0.0), (l, w), (0.0, w)].map(|q| kern_math::Vec2::new(q.0, q.1)).to_vec();
    let h = b.t + play;
    p.ops.push(Op { board: into, add: false, tool: Tool::Prism { frame, at, h } });
}

/// The box of a drawer behind its panel: its two sides and its front.
fn drawer(p: &mut Plan, a: &Ask, r: &Room, long: f64, name: &dyn Fn(Said) -> Said) -> [usize; 3] {
    let q = crate::Chest { w: r.x1 - r.x0, d: long, h: r.z1 - r.z0, t: a.side, thin: a.thin.min(a.side * 0.7), how: a.how, floor: crate::Floor::Groove, ..crate::Chest::default() };
    let made = crate::chest(&q).unwrap_or_default();
    let by = Vec3::new(r.x0, -AIR, r.z0);
    let from = p.boards.len();
    for mut b in made.boards { b.frame = b.frame.with_origin(b.frame.origin() + by); b.name = name(b.name); b.stuff = if b.stuff == Stuff::Thin { Stuff::Thin } else { Stuff::Box }; p.boards.push(b); }
    for mut o in made.ops { o.board += from; match &mut o.tool { Tool::Prism { frame, .. } => *frame = frame.with_origin(frame.origin() + by), Tool::Drill { at, .. } => *at = *at + by } p.ops.push(o); }
    for f in made.fits { p.fit(f.name, f.n); }
    for n in made.notes { p.note(n); }
    [from + crate::chest::LEFT, from + crate::chest::RIGHT, from + crate::chest::FRONT]
}

