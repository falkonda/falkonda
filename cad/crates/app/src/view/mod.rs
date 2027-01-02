//! The window as a picture of the state. Nothing in here changes anything: what a click does is an act that runs later.
pub mod bar;
mod case; pub mod checks; pub mod mould;
mod company;
pub mod first;
mod helper;
pub mod home;
pub mod left;
mod cloth;
mod make;
pub mod marks;
pub mod menus;
pub mod layers;
mod lighter;
mod metal;
pub mod paper;
pub mod picture;
pub mod reel;
mod air;
pub mod trial;
pub mod mill;
pub mod nest;
pub mod differ;
pub mod print;
pub mod spools;
pub mod right;
pub mod script;
pub mod hands;
pub mod sheets;
pub mod stage;
pub mod tool;
pub mod plastic;
pub mod variants;

use ecad_say::{Said, say};
use crate::app::*;
use crate::kit::*;
use crate::reach::{self, area};
use crate::theme::*;
use app_ui::el::{draw, row, stack};
use app_ui::font::{Fonts, Type};
use app_ui::scene::Brush;

pub struct V<'a> { pub a: &'a App, pub t: T, pub f: &'a mut Fonts }
impl V<'_> { pub fn wide(&mut self, s: impl ecad_say::Say, ty: Type) -> f32 { self.f.line(&app_ui::el::span(s, ty).text, ty).width } }

/// How round the window is while it does not fill the screen.
pub const CORNER: f32 = 12.0;

pub fn root(v: &mut V<'_>) -> El {
    let (a, t) = (v.a, v.t);
    crate::keys::show_for(a.moved());
    let (w, h) = (a.size.x, a.size.y);
    // a part of the window that F10 goes to
    let part = |e: El, nr: u8, id: &'static str, name: Said, x: f32, y: f32, w: f32, h: f32| area(e.abs(Some(0.0), Some(0.0), None, None).size(w, h), nr, id, name).abs(Some(x), Some(y), None, None).size(w, h);
    let at = |e: El, x: f32, y: f32, w: f32, h: f32| e.abs(Some(x), Some(y), None, None).size(w, h);
    let mut e = stack().cover().fill(t.case).clip();
    if a.framed { e = e.round(CORNER); }
    if a.first {
        let r = a.stage();
        let (stage, _) = stage::stage(v);
        e = e.kid(part(stage, reach::STAGE, "stage", say!("Part"), r.x, r.y, r.w, r.h)).kid(part(first::panel(v), reach::BAR, "bar", say!("First steps"), w - first::WIDE, 0.0, first::WIDE, h)).kid(part(bar::foot(v), reach::FOOT, "foot", say!("What can be done here"), 0.0, h - FOOT, w - first::WIDE, FOOT));
    } else if a.here.is_some() {
        let r = a.stage();
        let (stage, over) = stage::stage(v);
        e = e.kid(part(stage, reach::STAGE, "stage", say!("Your part"), r.x, r.y, r.w, r.h));
        // the panels go down beside the table, or end above it where the window is narrow
        let table = a.table_room();
        let film = reel::high(a);
        let high = film + table.map_or(r.h, |q| if q.w > r.w { r.h } else { r.h + q.h });
        if a.left { e = e.kid(part(left::panel(v), reach::LEFT, "left", say!("How it is made"), 0.0, r.y, a.left_wide(), high)); }
        if a.right { e = e.kid(part(right::panel(v), reach::RIGHT, "right", say!("What can be changed"), w - RIGHT, r.y, RIGHT, high)); }
        if let Some(q) = table { e = e.kid(part(variants::table(v, q), reach::TABLE, "table", say!("Sizes"), q.x, q.y, q.w, q.h)); }
        if film > 0.0 { let q = app_ui::geom::rect(r.x, r.bottom(), r.w, film); e = e.kid(part(reel::strip(v, q), reach::FILM, "film", say!("Film"), q.x, q.y, q.w, q.h)); }
        e = e.kid(part(bar::strip(v), reach::TOOLS, "tools", say!("Tools"), 0.0, BAR, w, STRIP)).kid(part(bar::foot(v), reach::FOOT, "foot", say!("What can be done here"), 0.0, h - FOOT, w, FOOT)).kids(over.into_iter().map(|e| e.in_area(reach::STAGE)));
    } else if a.guests.here.is_some() {
        let r = a.guest_room();
        e = e.kid(at(draw(|b: &mut Brush<'_>, w| b.stage(w.r, 0.0)).solid(), r.x, r.y, r.w, r.h));
    } else {
        e = e.kid(part(home::page(v), reach::LEFT, "left", say!("Projects"), 0.0, BAR, w, h - BAR));
    }
    if !a.first { e = e.kid(part(bar::bar(v), reach::BAR, "bar", say!("Window"), 0.0, 0.0, w, BAR)); }
    // what lies above everything
    e = e.maybe(a.caliper()).maybe(menus::ring(v)).maybe(menus::say(v)).kids(sheets::sheet(v)).maybe(crate::rec::mark(v)).kids(crate::find::panel(v)).kids(menus::menu(v)).maybe(menus::tip(v));
    if a.framed { e = e.kid(row().cover().round(CORNER).rim(1.0, t.line).through()); }
    e
}
