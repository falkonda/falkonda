//! Workshop drawings: from solids to views, sections, sizes, and files as PDF, DXF and SVG.
//!
//! Three things work together. [`Solids`] makes bodies ready, once for as long as they stay as they are. A [`Sheet`] says what is to be on
//! the paper: views, sizes, the title block; it is what gets saved. [`Sheet::draw`] puts both together to a [`Drawing`]: lines, letters
//! and filled shapes in millimetres of the paper, each with a [`Tag`] that tells what it belongs to. A window paints that, and the same
//! drawing becomes a file.
//!
//! Lines are as exact as the shapes they come from. A circle seen from the front stays a circle and at an angle it is an ellipse; the
//! triangles only decide what hides what.
//!
//! ```
//! use app_paper::*;
//! use kern_math::{Vec2, Vec3};
//!
//! /// A block, the way a kernel would give it.
//! fn block(w: f64, d: f64, h: f64) -> Body {
//!     let p = |i: usize| Vec3::new([0.0, w][i & 1], [0.0, d][i >> 1 & 1], [0.0, h][i >> 2]);
//!     // the corners of every side, counter-clockwise from outside
//!     let sides = [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]];
//!     let mut b = Body { id: 1, name: "Block".into(), ..Body::default() };
//!     for (i, s) in sides.iter().enumerate() {
//!         let n = (p(s[1]) - p(s[0])).cross(p(s[2]) - p(s[0])).normalized().unwrap();
//!         b.faces.push(Face { id: 10 + i as u64, sits: Sits::Plane { o: p(s[0]), n }, thread: None });
//!         let k = b.at.len() as u32;
//!         for c in s { b.at.push(p(*c)); b.out.push(n); b.face.push(i as u32); }
//!         b.tri.extend([[k, k + 1, k + 2], [k, k + 2, k + 3]]);
//!     }
//!     // an edge wherever two sides share two corners
//!     for i in 0..6 { for j in i + 1..6 {
//!         let c: Vec<usize> = sides[i].iter().copied().filter(|c| sides[j].contains(c)).collect();
//!         if let [a, z] = c[..] { b.edges.push(Edge { id: 100 + b.edges.len() as u64, pts: vec![p(a), p(z)], curve: Curve::Line, faces: [i, j], bend: Bend::Sharp }); }
//!     } }
//!     b
//! }
//!
//! // a whole drawing by itself: views, sizes and title block
//! let all = Solids::new(&[block(60.0, 40.0, 10.0)]);
//! let mut sheet = Sheet::propose(&all, &Wish::default());
//! assert!(sheet.missing(&all).is_empty());
//!
//! // one more size by hand, from face to face, with a fit
//! let view = sheet.views[0].id;
//! let (left, right) = (all.face_ref(0, 4).unwrap(), all.face_ref(0, 5).unwrap());
//! let id = sheet.measure(view, Measure::Distance { a: left, b: right, along: Along::Across });
//! sheet.get_mut(id).unwrap().tolerance = Tolerance::Fit { code: "h7".into(), limits: true };
//! sheet.arrange(&all, Arrange::New);
//!
//! let drawing = sheet.draw(&all);
//! assert_eq!(drawing.sizes.iter().find(|s| s.size == id).unwrap().value, 60.0);
//! let (pdf, dxf) = (drawing.pdf(), drawing.dxf());
//! assert!(pdf.starts_with(b"%PDF") && dxf.contains("AC1009"));
//!
//! // the part grows: the sheet stays as it is, and its sizes follow
//! let all = Solids::new(&[block(75.0, 40.0, 10.0)]);
//! assert!(sheet.follow(&all).is_empty());
//! assert_eq!(sheet.draw(&all).sizes.iter().find(|s| s.size == id).unwrap().value, 75.0);
//! assert_eq!(Sheet::from_text(&sheet.to_text()), Ok(sheet));
//! ```
#![deny(unsafe_code)]
#![allow(clippy::neg_cmp_op_on_partial_ord)] // a number that is none has to fail these tests

/// The example in the README is compiled together with those here.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct Readme;

#[cfg(test)]
extern crate self as app_paper;
#[cfg(test)]
#[path = "../tests/common/mod.rs"]
mod common;

mod balloon;
mod free;
mod block;
mod carry;
mod cells;
mod draw;
mod drawing;
mod dxf;
mod features;
mod figure;
mod fits;
mod flat;
mod frame;
mod hand;
mod hatch;
mod known;
mod letters;
mod marks;
mod needs;
mod once;
mod outline;
mod pdf;
mod propose;
mod refs;
mod region;
mod room;
mod rules;
mod see;
mod shade;
mod sheet;
mod size;
mod slice;
mod solid;
mod solids;
mod space;
mod stand;
mod svg;
mod tables;
mod template;
mod text;
mod told;
mod tools;
mod trace;
mod unfold;
mod units;
mod views;
mod words;

pub use carry::{Is, Taken, Told, carried, take};
pub use draw::{Arrange, Measured, Shown};
pub use drawing::{Dash, Draw, Drawing, Item, Layer, Tag, Text};
pub use dxf::{Bent, arcs, Outline, lines_dxf, view_dxf};
pub use fits::{General, Limits, coarse_pitch, fit};
pub use frame::Cell;
pub use letters::{has_letter, strokes, text_width};
pub use needs::Lack;
pub use once::{Ink, Kind, Of};
pub use pdf::pdf;
pub use propose::Wish;
pub use refs::{Part, Ref};
pub use rules::{Breach, Coat, Fix, Hands, Need, On, Rules, Sort, Stroke};
pub use see::{Flat, Patch, Stays};
pub use sheet::{Break, Crop, Cutting, Half, Paper, Pass, SCALES, Sheet, SizeId, TableId, Title, View, ViewId, What, scale_name};
pub use size::{Along, Form, Machined, Measure, Size, Tolerance};
pub use solid::{Bend, Body, Curve, Edge, Face, Sits, Thread};
pub use solids::{Blank, Crease, Pressed, How, Lay, Slice, Solids};
pub use space::Look;
pub use stand::Trouble;
pub use template::{Logo, Page, Template, Word};
pub use tables::{Change, List, Lists, Placed, Table, Value};
pub use trace::{Put, Rect, Trace};
pub use units::Unit;
