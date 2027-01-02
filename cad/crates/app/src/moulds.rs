//! Moulds on the stage: what their pieces are called and look like, and how they come apart.
use crate::app::App;
use crate::work::Work;
use app_doc::Body;
use app_doc::mould::{Mould, Toward};
use app_doc::steps::Does;
use app_engine::Molded;
use kern_math::Vec3;
use std::sync::Arc;

impl Work {
    pub fn moulds(&self) -> impl Iterator<Item = (u32, &Mould)> { self.part.steps.iter().filter_map(|s| if let Does::Mould(q) = &s.does { Some((s.id, q)) } else { None }) }
    pub fn mould_of(&self, step: u32) -> Option<&Arc<Molded>> { self.built.as_ref()?.moulds.get(&step) }
    /// Where a piece stands while the mould is open. Slides leave before the halves do.
    pub fn mould_moves(&self, b: Body, open: f64) -> Option<Vec3> {
        let m = self.mould_of(b.step)?;
        let d = m.room() * if b.piece < 2 && !m.slides.is_empty() { (1.6 * open - 0.6).max(0.0) } else { (1.6 * open).min(1.0) };
        Some(m.moves(b.piece, d))
    }
    /// How far the pieces of open moulds reach.
    pub fn open_reach(&self) -> kern_math::Aabb3 {
        if !self.open { return kern_math::Aabb3::EMPTY; }
        self.shown.iter().filter_map(|s| { let d = self.mould_moves(s.solid.id, 1.0)?; let b = s.seen.mesh.bounds; Some(kern_math::Aabb3 { min: b.min + d, max: b.max + d }) }).fold(kern_math::Aabb3::EMPTY, |a, b| a.union(b))
    }
    /// The colours of a mould: its halves are told apart, and what moves from the side is seen at once.
    pub fn mould_color(&self, b: Body) -> Option<[f32; 3]> {
        let m = self.mould_of(b.step)?;
        Some(match b.piece { 0 => [0.47, 0.60, 0.76], 1 => [0.60, 0.63, 0.68], p if (p as usize) < 2 + m.slides.len() => [0.91, 0.62, 0.30], _ => [0.66, 0.76, 0.66] })
    }
}

impl App {
    /// From "Can it be made?": the mould of the body that is looked at, in the plastic and along the line chosen there.
    pub fn mould_it(&mut self) {
        let (of, resin) = (self.make_body(), self.make_resin().id);
        let open = self.makes().and_then(|p| p.pull).map_or(Toward::Best, |d| if d.z.abs() > 0.5 { Toward::Up } else if d.y.abs() > 0.5 { Toward::Back } else { Toward::Right });
        self.close_make();
        self.start_mould(Mould { of, resin: resin.into(), open, ..Mould::default() });
    }
    pub fn start_mould(&mut self, q: Mould) {
        if let Some(w) = self.work_mut() { w.open = true; w.lift = 0.0; }
        self.open_step("mould", Does::Mould(q), None);
    }
}

/// The moulds of a part in words, and their pieces as files if there is somewhere to put them.
pub fn report(w: &Work, dir: Option<&std::path::Path>) -> Result<String, String> {
    use crate::kit::fmt;
    use std::fmt::Write;
    let mut s = String::new();
    for (id, _) in w.moulds() {
        let Some(m) = w.mould_of(id) else { return Err(w.built.as_ref().and_then(|b| b.step(id)).and_then(|d| match &d.is { app_engine::Is::Fails(f) => Some(f.why.english().to_string()), _ => None }).unwrap_or("there is no mould".into())) };
        let n = |n: usize, one: &str, many: &str| format!("{n} {}", if n == 1 { one } else { many });
        let _ = writeln!(s, "Opens {}, {}{}", crate::view::mould::side(m.f.z()).english(), n(m.slides.len(), "slide", "slides"), if m.bent { ", the line between the halves goes up and down" } else { "" });
        let _ = writeln!(s, "{} × {} × {} mm, the cavity is {} % larger", fmt(m.size.x, 1), fmt(m.size.y, 1), fmt(m.size.z, 1), fmt(100.0 / (1.0 - m.shrink / 100.0) - 100.0, 2));
        let _ = writeln!(s, "{}, {}", n(m.added.pins.len(), "pin", "pins"), n(m.added.vents.len(), "vent", "vents"));
        let _ = writeln!(s, "{}. Part and pieces fill the block to {:.1e}", if m.hits == 0 { "Nothing touches when it opens".into() } else { format!("{} touch when it opens", n(m.hits, "piece", "pieces")) }, m.off.abs());
        if let Some(d) = dir {
            std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
            for end in ["step", "stl"] { for (p, b) in crate::export::mould_files(w, id, &d.join(format!("{} mould.{end}", crate::files::safe(&w.part.name)))).map_err(|e| e.english().to_string())? { app_doc::file::replace(&p, &b)?; let _ = writeln!(s, "{}", p.display()); } }
        }
    }
    Ok(s)
}
