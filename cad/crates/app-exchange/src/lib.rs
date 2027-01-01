//! Part files of other programs, without these programs: Fusion 360 (`.f3d`), SolidWorks (`.sldprt`) and FreeCAD (`.FCStd`). They are read
//! into parts with parameters, sketches, steps and exact solids. The first two are written again. IGES, Rhino, Parasolid and ACIS have only shapes,
//! see [`plain`].
//!
//! What is known about the formats is in `docs/EXCHANGE.md`. The records of a file are taken apart by the cadmpeg crates;
//! this crate turns them into parts and checks every step against the solid that the other program stored after it.
mod pace;
pub mod plain;
mod race;
pub mod damage;
pub mod dwg;
mod faces;
mod look;
mod mates;
mod meet;
mod mend;
mod slit;
mod spline;
mod tip;
mod turn;
mod mesh;
pub mod near;
pub mod objects;
pub mod join;
mod known;
mod untrimmed;
pub mod joints;
pub mod parts;
pub mod raw;
pub mod report;
pub mod sketch;
pub mod solid;
pub mod steps;
pub mod sums;
mod unread;
pub mod whole;
pub mod write;

use ecad_say::{code, say, word};
pub use report::{How, Report};
pub use write::{Saved, as_step_file, change, names, save};

use app_doc::Part;
use cadmpeg_core::decode::{DecodeDemand, Product};
use cadmpeg_ir::{CadIr, Codec, DecodeOptions, DecodeResult};
use std::collections::HashMap;
use std::fmt;
use std::sync::{Arc, Mutex};

/// Why a file cannot be read or written, in words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bad(pub String);
impl fmt::Display for Bad { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { f.write_str(&self.0) } }
impl std::error::Error for Bad {}
pub type Res<T> = Result<T, Bad>;
pub fn bad(m: impl Into<String>) -> Bad { Bad(m.into()) }

/// Every block of a new SolidWorks file starts with it.
const MARK: [u8; 6] = [0x14, 0, 6, 0, 8, 0];

/// The program a file belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind { Fusion, SolidWorks, FreeCad, Iges, Rhino, Parasolid, Acis }
impl Kind {
    /// Told by what is in the file, not by its name.
    pub fn of(bytes: &[u8]) -> Option<Self> {
        if bytes.starts_with(b"PK\x03\x04") { return Some(if raw::is_freecad(bytes) { Self::FreeCad } else { Self::Fusion }); }
        // Old SolidWorks files are archives of the kind Office used, new ones are blocks with this mark.
        let blocks = bytes.windows(MARK.len()).take(1 << 16).any(|w| w == MARK);
        if blocks || bytes.starts_with(&damage::OLD) { return Some(Self::SolidWorks); }
        plain::told(bytes)
    }
    /// All that can be opened.
    pub const ALL: [Self; 7] = [Self::Fusion, Self::SolidWorks, Self::FreeCad, Self::Iges, Self::Rhino, Self::Parasolid, Self::Acis];
    /// Those that can be written too.
    pub const WRITTEN: [Self; 2] = [Self::Fusion, Self::SolidWorks];
    pub fn name(self) -> &'static str { match self { Self::Fusion => code("Fusion 360"), Self::SolidWorks => code("SolidWorks"), Self::FreeCad => code("FreeCAD"), Self::Iges => "IGES", Self::Rhino => code("Rhino"), Self::Parasolid => code("Parasolid"), Self::Acis => "ACIS" } }
    /// What it is called when `cad-exchange` is started.
    pub fn word(self) -> &'static str { match self { Self::Fusion => "fusion", Self::SolidWorks => "solidworks", Self::FreeCad => "freecad", Self::Iges => "iges", Self::Rhino => "rhino", Self::Parasolid => "parasolid", Self::Acis => "acis" } }
    pub fn ending(self) -> &'static str { match self { Self::Fusion => "f3d", Self::SolidWorks => "sldprt", Self::FreeCad => code("FCStd"), Self::Iges => "igs", Self::Rhino => "3dm", Self::Parasolid => "x_t", Self::Acis => "sat" } }
}

/// A file that was read.
pub struct Opened {
    pub kind: Kind,
    pub part: Part,
    pub report: Report,
    /// The designs that an assembly is made of.
    pub parts: Vec<(Part, Report)>,
    /// How they stand in it.
    pub whole: Option<parts::Whole>,
}

/// So many bytes of solids are read with those after every step.
const LARGE: u64 = 24 << 20;
/// A file to make a part of: what is known about it, with the bodies in it that are only triangles.
pub struct Taken { pub kind: Kind, ir: CadIr, /** What was made of its solids already: the first look and the steps need the same ones. */ solids: solid::Solids, /** The largest gap between surfaces that were joined, in millimetres. */ gap: f64 }
impl Taken {
    fn new(bytes: &[u8]) -> Res<Self> { Self::read(bytes).map_err(|e| damage::told(bytes, e)) }
    fn read(bytes: &[u8]) -> Res<Self> {
        if Kind::of(bytes) != Some(Kind::SolidWorks) {
            let (kind, d) = decode(bytes)?;
            let mut ir = d.into_parts().0;
            let gap = if plain::is_one(&ir) { join::join(&mut ir) } else { 0.0 };
            return Ok(Self { kind, ir, solids: Default::default(), gap });
        }
        let (kind, d) = decode(&unread::known(bytes))?;
        let mut ir = d.into_parts().0;
        look::of_part(bytes, &mut ir);
        ir.model.tessellations.extend(mesh::all(bytes).iter().enumerate().filter_map(|(i, m)| mesh::kept(i, m)));
        Ok(Self { kind, ir, solids: Default::default(), gap: 0.0 })
    }
    pub fn ir(&self) -> &CadIr { &self.ir }
}
/// All that is known about a file, before anything is made of it.
pub fn decode(bytes: &[u8]) -> Res<(Kind, DecodeResult)> {
    let kind = Kind::of(bytes).ok_or_else(|| bad(word!("This is no file of a CAD program that is known here.")))?;
    Ok((kind, decode_as(kind, bytes)?))
}
fn decode_as(kind: Kind, bytes: &[u8]) -> Res<DecodeResult> {
    let mut r = std::io::Cursor::new(bytes);
    // Every step keeps the solids it led to. In a large design that takes many gigabytes, and the last ones have to do.
    let (all, large) = (DecodeDemand::everything(), kind == Kind::Fusion && raw::solid_bytes(bytes) > LARGE);
    let o = DecodeOptions { demand: if large { all.without(Product::StoredStates) } else { all }, ..DecodeOptions::default() };
    let d = match kind {
        Kind::Fusion => { if !raw::is_linked(bytes) { raw::Archive::open(bytes)?; } cadmpeg_codec_f3d::F3dCodec.decode(&mut r, &o).map_err(|e| e.to_string()) }
        Kind::SolidWorks => cadmpeg_codec_sldprt::SldprtCodec.decode(&mut r, &o).map_err(|e| e.to_string()),
        Kind::FreeCad => cadmpeg_codec_freecad::FcstdCodec.decode(&mut r, &o).map_err(|e| e.to_string()),
        Kind::Iges => cadmpeg_codec_iges::IgesCodec.decode(&mut r, &o).map_err(|e| e.to_string()),
        Kind::Rhino => cadmpeg_codec_rhino::RhinoCodec.decode(&mut r, &o).map_err(|e| e.to_string()),
        Kind::Parasolid => cadmpeg_codec_xt::XtCodec.decode(&mut r, &o).map_err(|e| e.to_string()),
        Kind::Acis => cadmpeg_codec_sat::SatCodec.decode(&mut r, &o).map_err(|e| e.to_string()),
    };
    // its cards do not fit together
    if let Err(e) = &d && kind == Kind::Iges && e.contains("malformed container") { return Err(Bad(format!("{} ({})", damage::SAYS, e.trim_start_matches(code("malformed container: "))))); }
    d.map_err(|e| Bad(String::from(say!("This {} file cannot be read: {e}", kind.name()))))
}

/// Files that were taken apart already, by name. The one that is opened has none. The first look and the steps need the same ones.
#[derive(Default)]
pub struct Apart(Mutex<HashMap<String, Arc<Taken>>>);
impl Apart {
    fn get(&self, name: &str, bytes: impl FnOnce() -> Res<Vec<u8>>) -> Res<Arc<Taken>> { self.of(name, || Taken::new(&bytes()?)) }
    fn of(&self, name: &str, make: impl FnOnce() -> Res<Taken>) -> Res<Arc<Taken>> {
        let known = |l: &Self| l.0.lock().ok().and_then(|l| l.get(name).cloned());
        if let Some(d) = known(self) { return Ok(d); }
        let d = Arc::new(make()?);
        if let Ok(mut l) = self.0.lock() { l.insert(name.into(), d.clone()); }
        Ok(d)
    }
}

/// Reads a file into a part.
pub fn open(bytes: &[u8], name: &str) -> Res<Opened> { open_with(bytes, name, &|_| None, &|_, _, _| ()) }
/// The same. `find` gives the files that an assembly of SolidWorks names, and `tell` hears before every step which one it is, of
/// how many, and its name. With an assembly it counts the designs.
pub fn open_with(bytes: &[u8], name: &str, find: whole::Find<'_>, tell: whole::Tell<'_>) -> Res<Opened> { open_after(bytes, name, find, tell, &Apart::default()) }
/// The same after a [`glance`], which left what it took apart.
pub fn open_after(bytes: &[u8], name: &str, find: whole::Find<'_>, tell: whole::Tell<'_>, apart: &Apart) -> Res<Opened> {
    let mut o = steps_of(bytes, name, find, tell, apart).map_err(|e| damage::told(bytes, e))?;
    if let Some(w) = damage::of(bytes) {
        o.report.exact &= o.report.solids > 0;
        o.report.notes.insert(0, String::from(say!("{} What could be read is here, but something may be missing. ({w})", damage::SAYS)));
    }
    Ok(o)
}
fn steps_of(bytes: &[u8], name: &str, find: whole::Find<'_>, tell: whole::Tell<'_>, apart: &Apart) -> Res<Opened> {
    let d = apart.of("", || Taken::new(bytes))?;
    let (kind, ir) = (d.kind, d.ir());
    if if kind == Kind::Fusion { raw::is_linked(bytes) } else { whole::is_one(ir) } { return whole::open(bytes, &d, name, find, tell, apart, false); }
    if plain::is_one(ir) { return plain::open(&d, name, find, tell, apart); }
    let scope = main_scope(ir)?;
    let (part, mut report) = steps::part(ir, scope, &d.solids, name, steps::ALONE, tell);
    for n in whole::elsewhere(ir) { report.notes.push(String::from(say!("{n} lies in a file of its own and is missing. Export the design from Fusion 360 as an archive (F3Z) to have it all."))); }
    if kind == Kind::FreeCad && report.steps.is_empty() && report.solids == 0 { return Err(bad(say!("There is no shape in this file that can be shown here."))); }
    let whole = parts::inside(ir, scope, &part);
    Ok(Opened { kind, part, report, parts: vec![], whole })
}
/// What there is to see of a file, without its steps: the solids that are stored in it, each in its place. It takes a fraction of
/// the time of [`open_with`], where every step is built and compared.
pub fn glance(bytes: &[u8], name: &str, find: whole::Find<'_>, apart: &Apart) -> Res<Opened> { look_at(bytes, name, find, apart).map_err(|e| damage::told(bytes, e)) }
fn look_at(bytes: &[u8], name: &str, find: whole::Find<'_>, apart: &Apart) -> Res<Opened> {
    let d = apart.of("", || Taken::new(bytes))?;
    let (kind, ir) = (d.kind, d.ir());
    // here the shapes are all there is
    if plain::is_one(ir) { return Err(bad(say!("There are no steps in this file."))); }
    if if kind == Kind::Fusion { raw::is_linked(bytes) } else { whole::is_one(ir) } {
        let o = whole::open(bytes, &d, name, find, &|_, _, _| (), apart, true)?;
        return if o.whole.as_ref().is_some_and(|w| w.designs.iter().any(|d| !d.solids.is_empty())) { Ok(o) } else { Err(bad(word!("There is no solid in this assembly."))) };
    }
    let solids = whole::solids_of(&d)?.0.map_err(Bad)?.0;
    if solids.is_empty() { return Err(bad(word!("There is no solid in this file."))); }
    // the bodies of components, each copy in its place
    let spots = solid::places(ir, &main_scope(ir)?.definition);
    let mut stood = vec![];
    for (s, look) in solids {
        let own: Vec<_> = spots.iter().filter(|p| p.0 == s.id).collect();
        if own.is_empty() { stood.push((s, look)); continue; }
        for p in own {
            let Some(body) = solid::placed(&s.body, &p.1) else { continue };
            let name = match (p.2.last(), &s.name) { (Some(c), Some(n)) => Some(format!("{c} {n}")), (Some(c), None) => Some(c.clone()), (None, n) => n.clone() };
            stood.push((solid::Solid { body, name, hidden: s.hidden || p.3, ..s.clone() }, look.clone()));
        }
    }
    let solids = stood;
    let part = parts::solid_part(&parts::Design { name: name.into(), part: None, solids }, &mut vec![])?;
    Ok(Opened { kind, part, report: Report::default(), parts: vec![], whole: None })
}
/// The design with the most bodies.
/// For somebody who looks for the reason of something: with `EXCHANGE_LOUD` set it is told on the other output.
fn loud(what: impl FnOnce() -> String) { if std::env::var_os("EXCHANGE_LOUD").is_some() { eprintln!("{}", what()); } }

fn main_scope(ir: &CadIr) -> Res<&cadmpeg_ir::design::scope::DesignScope> {
    ir.design.scopes.iter().max_by_key(|s| s.current.iter().map(|c| c.bodies.len()).sum::<usize>()).ok_or_else(|| bad(word!("There is no design in this file.")))
}
