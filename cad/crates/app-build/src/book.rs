//! The finished instructions: every step with its drawing, and the list of all parts. From here they go onto paper and into the browser.
use crate::art::{Picture, Rgb};
use crate::plan::Put;
use crate::show::{BIG, Page, Part, Row, Story};
use rayon::prelude::*;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

pub struct Line { pub row: Row, pub picture: Picture }
pub struct Leaf { pub page: Page, pub picture: Picture, pub small: Option<Picture>, pub rows: Vec<Line> }
pub struct Built { pub part: Part, pub whole: Picture, pub leaves: Vec<Leaf> }
pub struct Book { pub title: String, /** Such as "12 steps, 34 parts". */ pub says: String, pub cover: Picture, pub list: Vec<Line>, pub tools: Vec<String>, pub built: Vec<Built> }

const ICON: (usize, usize) = (360, 260);
/// Parts are drawn light where nothing is new.
const CALM: Rgb = [247, 248, 250];
pub fn count(n: usize, one: &str, many: &str) -> String { format!("{n} {}", if n == 1 { one } else { many }) }

impl Story<'_> {
    /// Draws everything. `done` counts the drawings, `stop` ends it early.
    pub fn book(&self, done: &AtomicUsize, stop: &AtomicBool) -> Option<Book> {
        let one = |f: &(dyn Fn() -> Picture + Sync)| -> Option<Picture> { if stop.load(Ordering::Relaxed) { return None; } let p = f(); done.fetch_add(1, Ordering::Relaxed); Some(p) };
        let parts = self.parts();
        let list = self.list();
        let n: usize = list.iter().map(|r| r.count).sum();
        let steps: usize = parts.iter().map(|p| p.pages.len()).sum();
        let list: Option<Vec<Line>> = list.into_par_iter().map(|row| Some(Line { picture: one(&|| self.alone(row.put, CALM, ICON))?, row })).collect();
        let built: Option<Vec<Built>> = parts.into_iter().map(|part| {
            let leaves: Option<Vec<Leaf>> = part.pages.par_iter().map(|p| Some(Leaf {
                picture: one(&|| self.picture(p, (BIG.0, p.high)))?,
                small: self.overview(p, (420, 320)),
                rows: p.rows.iter().map(|r| Some(Line { picture: one(&|| self.alone(r.put, r.colour, ICON))?, row: r.clone() })).collect::<Option<_>>()?,
                page: p.clone(),
            })).collect();
            Some(Built { whole: one(&|| self.whole(part.chapter, (1000, 760)))?, leaves: leaves?, part })
        }).collect();
        let last = Put::Chapter(self.chapters.len().checked_sub(1)?);
        Some(Book { title: self.title.clone(), says: format!("{}, {}", count(steps, "step", "steps"), count(n, "part", "parts")), cover: one(&|| self.alone(last, CALM, (1600, 1300)))?, list: list?, tools: self.tools(), built: built? })
    }
    /// How many drawings a book of it takes.
    pub fn drawings(&self, parts: &[Part]) -> usize { 1 + self.list().len() + parts.iter().map(|p| 1 + p.pages.iter().map(|q| 1 + q.rows.len()).sum::<usize>()).sum::<usize>() }
}

/// A picture as PNG. Drawings have few colours and long runs, so the plain way of the format is small enough.
pub fn png(p: &Picture) -> Vec<u8> {
    fn part(out: &mut Vec<u8>, name: &[u8; 4], data: &[u8]) {
        out.extend((data.len() as u32).to_be_bytes());
        let from = out.len();
        out.extend(name);
        out.extend(data);
        let mut c = u32::MAX;
        for b in &out[from..] { c ^= u32::from(*b); for _ in 0..8 { c = if c & 1 == 1 { (c >> 1) ^ 0xedb8_8320 } else { c >> 1 }; } }
        out.extend((!c).to_be_bytes());
    }
    let row = p.w * 3;
    let mut raw = Vec::with_capacity(p.h * (row + 1));
    for y in 0..p.h { let l = &p.rgb[y * row..(y + 1) * row]; if y == 0 { raw.push(0); raw.extend(l); } else { let up = &p.rgb[(y - 1) * row..y * row]; raw.push(2); raw.extend(l.iter().zip(up).map(|(a, b)| a.wrapping_sub(*b))); } }
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut head = vec![];
    head.extend((p.w as u32).to_be_bytes());
    head.extend((p.h as u32).to_be_bytes());
    head.extend([8, 2, 0, 0, 0]);
    part(&mut out, b"IHDR", &head);
    part(&mut out, b"IDAT", &miniz_oxide::deflate::compress_to_vec_zlib(&raw, 7));
    part(&mut out, b"IEND", &[]);
    out
}
