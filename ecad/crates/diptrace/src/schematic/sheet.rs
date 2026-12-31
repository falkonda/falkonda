//! The paper: its size, its edge and the tables with the title and so on.

use super::drawing::{here, raws, step};
use super::paper;
use crate::binary::board::Block;
use crate::binary::bytes::Row;
use crate::binary::schematic::Schematic as File;
use crate::design::nm;
use crate::pattern::Letters;
use ecad_geom::{HAlign, Nm, Pt, Rect, VAlign, pt};
use ecad_import::letters::plain;
use ecad_import::schematic::{Figure, Page, Paint, Pen, Shape, Symbol, Text, TextStyle};

/// Wires stay on this grid.
const GRID: Nm = 2_540_000;

/// Gives the page its paper.
pub fn settle(page: &mut Page, row: Option<&Row>, symbols: &[Symbol]) {
    let space = page.bounds(symbols);
    let Some(row) = row else { return page.fit(space, true) };
    let paper = paper(row);
    let (w, h) = paper.size();
    // Texts are never measured quite as the other program does.
    let edge = paper.grown(3_000_000);
    if space.is_empty() || (edge.contains(space.min) && edge.contains(space.max)) {
        let up = |v: i64| (v as Nm).div_euclid(GRID) * GRID + if v as Nm % GRID > GRID / 2 { GRID } else { 0 };
        page.shift(pt(up(-i64::from(paper.min.x)), up(-i64::from(paper.min.y))));
        page.size = pt(step(w as Nm), step(h as Nm));
    } else {
        page.fit(space, true);
    }
}

fn line(a: Pt, b: Pt) -> Figure {
    let round = |p: Pt| pt(step(p.x), step(p.y));
    let shape = Shape::Lines(vec![round(a), round(b)]);
    Figure { shape, pen: Pen { width: 150_000, ..Pen::default() }, paint: Paint::None }
}

fn frame(r: Rect) -> [Figure; 4] {
    let [a, b, c, d] = [r.min, pt(r.max.x, r.min.y), r.max, pt(r.min.x, r.max.y)];
    [line(a, b), line(b, c), line(c, d), line(d, a)]
}

/// Text in the cell of a table. The box is that of the cell and not that of the letters.
fn in_cell(text: &str, cell: Rect, size: i64, align: i64) -> Option<Text> {
    if text.trim().is_empty() {
        return None;
    }
    let l = Letters::new(size as f64);
    let gap = l.high / 3;
    let middle = (cell.min.y + cell.max.y) / 2;
    let (x, h_align) = match align {
        0 => (cell.min.x + gap, HAlign::Left),
        2 => (cell.max.x - gap, HAlign::Right),
        _ => ((cell.min.x + cell.max.x) / 2, HAlign::Center),
    };
    let size = pt(step(l.high), step(l.high));
    let style = TextStyle { size, h_align, v_align: VAlign::Center, ..TextStyle::default() };
    Some(Text { text: plain(text.trim_end()), at: pt(step(x), step(middle)), vertical: false, style })
}

/// The edge, the tables in the corners and those that stand somewhere.
pub fn draw(page: &mut Page, file: &File, sheet: i64) {
    let own = usize::try_from(sheet).ok().and_then(|i| file.pages.get(i));
    if let Some(p) = own {
        let paper = paper(&p.row);
        // Left, top, right, bottom.
        let m = [2, 3, 4, 5].map(|i| nm(p.row.int(i)).clamp(0, 100_000_000));
        let mut inside = Rect { min: paper.min + pt(m[0], m[1]), max: paper.max - pt(m[2], m[3]) };
        let shows = |i: usize| file.shown.flag(i);
        if shows(EDGE) {
            page.figures.extend(frame(inside));
        }
        if shows(ZONES) && p.zones.flag(0) {
            inside = zones(page, inside, &p.zones);
        }
        if shows(TITLES) {
            for (i, b) in p.blocks.iter().enumerate().filter(|b| !b.1.row.text(0).trim().is_empty()) {
                block(page, b, i, inside);
            }
        }
    }
    for t in file.tables.iter().filter(|t| t.row.int(5) == sheet) {
        for c in &t.cells {
            let [a, b] = [7, 9].map(|i| here(raws(&[Row(c.0[i..i + 2].to_vec())])[0]));
            let cell = Rect::of([a, b]);
            if !t.row.flag(1) {
                page.figures.extend(frame(cell));
            }
            page.texts.extend(in_cell(c.text(5), cell, c.int(1), c.int(3)));
        }
    }
}

/// Places of the switches in `File::shown`.
const TITLES: usize = 6;
const EDGE: usize = 7;
const ZONES: usize = 8;

/// The band with letters and numbers around a sheet. Gives back what is inside of it.
fn zones(page: &mut Page, outer: Rect, row: &Row) -> Rect {
    let band = pt(nm(row.int(8)).clamp(0, 50_000_000), nm(row.int(7)).clamp(0, 50_000_000));
    let inner = Rect { min: outer.min + band, max: outer.max - band };
    if inner.max.x <= inner.min.x || inner.max.y <= inner.min.y {
        return outer;
    }
    page.figures.extend(frame(inner));
    let count = |i: usize| row.int(i).clamp(1, 26) as Nm;
    let (across, down) = (count(1), count(2));
    let share = |a: Nm, b: Nm, i: Nm, n: Nm| a + (i64::from(b - a) * i64::from(i) / i64::from(n)) as Nm;
    let size = row.int(5);
    for i in 0..across {
        let (a, b) = (share(outer.min.x, outer.max.x, i, across), share(outer.min.x, outer.max.x, i + 1, across));
        for (y, z) in [(outer.min.y, inner.min.y), (inner.max.y, outer.max.y)] {
            page.texts.extend(in_cell(&(i + 1).to_string(), Rect::of([pt(a, y), pt(b, z)]), size, 1));
            if i > 0 {
                page.figures.push(line(pt(a, y), pt(a, z)));
            }
        }
    }
    for i in 0..down {
        let (a, b) = (share(outer.min.y, outer.max.y, i, down), share(outer.min.y, outer.max.y, i + 1, down));
        let letter = char::from(b'A' + i as u8).to_string();
        for (x, z) in [(outer.min.x, inner.min.x), (inner.max.x, outer.max.x)] {
            page.texts.extend(in_cell(&letter, Rect::of([pt(x, a), pt(z, b)]), size, 1));
            if i > 0 {
                page.figures.push(line(pt(x, a), pt(z, a)));
            }
        }
    }
    inner
}

/// A table in a corner of the sheet.
fn block(page: &mut Page, b: &Block, corner: usize, inside: Rect) {
    let (w, h) = (nm(b.row.int(1)), nm(b.row.int(2)));
    let (columns, rows) = (b.row.int(3).max(0) as usize, b.row.int(4).max(0) as usize);
    // The two outside of the edge stand upright, to the left of it.
    let is_outside = corner >= 4;
    let at = match corner {
        0 => pt(inside.max.x - w, inside.max.y - h),
        1 => pt(inside.min.x, inside.max.y - h),
        2 => pt(inside.max.x - w, inside.min.y),
        3 => inside.min,
        4 => pt(inside.min.x - h, inside.min.y + w),
        _ => pt(inside.min.x - h, inside.max.y),
    };
    let to = |p: Pt| at + if is_outside { pt(p.y, -p.x) } else { p };
    let edges = |sizes: &[Row]| {
        let mut all = vec![0];
        for s in sizes {
            all.push(all.last().copied().unwrap_or(0) + nm(s.int(0)));
        }
        all
    };
    let Some((across, down)) = b.sizes.split_at_checked(columns) else { return };
    let (x, y) = (edges(across), edges(down));
    for (i, c) in b.cells.iter().enumerate().filter(|_| rows > 0) {
        let (column, row) = (i / rows, i % rows);
        let (Some(&[l, r]), Some(&[t, u])) = (x.get(column..column + 2), y.get(row..row + 2)) else { continue };
        let sides = [(pt(l, t), pt(r, t)), (pt(l, u), pt(r, u)), (pt(l, t), pt(l, u)), (pt(r, t), pt(r, u))];
        for (side, (a, z)) in sides.into_iter().enumerate() {
            let line = line(to(a), to(z));
            if c.flag(1 + side) && !page.figures.contains(&line) {
                page.figures.push(line);
            }
        }
    }
    for t in &b.texts {
        let [a, z] = [9, 11].map(|i| pt(nm(t.int(i)), nm(t.int(i + 1))));
        let Some(mut text) = in_cell(t.text(7), Rect::of([a, z]), t.int(1), t.int(3)) else { continue };
        text.at = to(text.at);
        text.vertical = is_outside;
        page.texts.push(text);
    }
}
