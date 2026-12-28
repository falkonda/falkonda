//! A project and how it is written down: plain text, one line for each step, so that two versions can be compared
//! and kept in Git. A file is written next to the old one first and then takes its place, so a crash or a full disk
//! never leaves half a file.
use crate::part::{BodyLook, Param, Part, Variant};
use crate::names::Body;
use crate::pic::Pic;
use crate::steps::{Does, Step};
use crate::tree::{Node, Read, Save, bad, word};
use std::io::Write;
use std::path::Path;
use std::sync::Arc;

/// Rises when an older program could not read the file any more. A file says 1 as long as nothing newer is in it:
/// 2 came with the case around a board, 3 with pictures, 4 with smooth rounds, 5 with a case
/// that its board has to follow, 6 with a photo as light, 7 with the scenes of a film,
/// 9 with workshop drawings.
const VERSION: u32 = 9;
const HEAD: &str = "cad-project";

/// One thing in a project: what a tab shows.
#[derive(Clone, Debug, PartialEq)]
pub struct Item { pub id: u32, pub what: What }
#[derive(Clone, Debug, PartialEq)]
pub enum What { Part(Part) }
impl Item {
    pub fn name(&self) -> &str { match &self.what { What::Part(p) => &p.name } }
    pub fn part(&self) -> Option<&Part> { match &self.what { What::Part(p) => Some(p) } }
    pub fn part_mut(&mut self) -> Option<&mut Part> { match &mut self.what { What::Part(p) => Some(p) } }
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Project { pub name: String, pub items: Vec<Item>, pub last: u32 }

impl Project {
    pub fn new(name: &str) -> Self { Self { name: name.into(), ..Self::default() } }
    pub fn add(&mut self, what: What) -> u32 { self.last += 1; self.items.push(Item { id: self.last, what }); self.last }
    pub fn item(&self, id: u32) -> Option<&Item> { self.items.iter().find(|i| i.id == id) }
    pub fn item_mut(&mut self, id: u32) -> Option<&mut Item> { self.items.iter_mut().find(|i| i.id == id) }

    pub fn write(&self) -> String {
        // the oldest that can hold what is in it
        let part = |p: &Part| p.steps.iter().map(|s| match &s.does { Does::Round(r) if r.smooth => 4, Does::Case(c) if c.leads() => 5, Does::Case(_) => 2, _ => 1 }).max().unwrap_or(1).max(if p.pic.reel != crate::reel::Reel::default() || p.pic.newer() { 7 } else if p.pic.photo.is_some() { 6 } else if p.pic != Pic::default() { 3 } else { 1 }).max(if p.sheets.is_empty() { 1 } else { 9 });
        let version = self.items.iter().filter_map(Item::part).map(part).max().unwrap_or(1);
        let mut out = format!("({HEAD} {version} ");
        self.name.save().write(&mut out);
        out.push_str(")\n");
        let mut line = |deep: &str, w: &str, rest: Vec<Node>| {
            out.push_str(deep);
            Node::List(std::iter::once(word(w)).chain(rest).collect()).write(&mut out);
            out.push('\n');
        };
        for i in &self.items {
            let What::Part(p) = &i.what;
            line("\n", "part", vec![i.id.save(), p.name.save(), word("material"), p.material.save(), word("now"), p.now.save(), word("last"), p.last.save()]);
            for q in &p.params { line("  ", "param", vec![q.save()]); }
            for s in &p.steps { line("  ", "step", vec![s.save()]); }
            for (b, l) in &p.bodies { line("  ", "body", vec![b.save(), l.save()]); }
            for v in &p.variants { line("  ", "variant", vec![v.save()]); }
            if let Some(v) = p.variant { line("  ", "use", vec![v.save()]); }
            if p.pic != Pic::default() { line("  ", "picture", vec![p.pic.save()]); }
            for s in &p.sheets { for t in s.to_text().lines() { line("  ", "drawing", vec![t.to_string().save()]); } }
        }
        out
    }

    /// The error says which line it is about.
    pub fn read(text: &str) -> Result<Self, String> {
        let nodes = Node::read(text).map_err(|(l, e)| format!("Line {l}: {e}"))?;
        let mut it = nodes.iter();
        let mut p = match it.next().and_then(|(_, n)| n.list().ok()) {
            Some([h, v, n]) if h.str().is_ok_and(|h| h == HEAD) => {
                let v = u32::load(v).map_err(|e| format!("Line 1: {e}"))?;
                if v > VERSION { return Err("This file was made by a newer version of the program".into()); }
                Project::new(n.str().map_err(|e| format!("Line 1: {e}"))?)
            }
            _ => return Err("This is not a project of this program".into()),
        };
        let mut rows = String::new();
        for (l, n) in it { p.take(n, &mut rows).map_err(|e| format!("Line {l}: {e}"))?; }
        if !rows.is_empty() { return Err("The end of a drawing is missing".into()); }
        p.last = p.items.iter().map(|i| i.id).max().unwrap_or(0).max(p.last);
        Ok(p)
    }

    fn take(&mut self, n: &Node, rows: &mut String) -> Read<()> {
        let [w, rest @ ..] = n.list()? else { return bad("an empty line") };
        if !rows.is_empty() && w.str()? != "drawing" { return bad("the end of a drawing is missing before it"); }
        if w.str()? == "part" {
            let [id, name, more @ ..] = rest else { return bad("a part has a number and a name") };
            let mut p = Part::new(name.str()?);
            for (k, v) in Node::List(more.to_vec()).pairs()? {
                match k { "material" => p.material = String::load(v)?, "now" => p.now = usize::load(v)?, "last" => p.last = u32::load(v)?, _ => return bad(format!("\"{k}\" is not known here")) }
            }
            let id = u32::load(id)?;
            if self.item(id).is_some() { return bad("two parts have the same number"); }
            self.items.push(Item { id, what: What::Part(p) });
            return Ok(());
        }
        let Some(p) = self.items.last_mut().and_then(Item::part_mut) else { return bad("this belongs to a part, and there is none before it") };
        match (w.str()?, rest) {
            ("param", [q]) => p.params.push(Param::load(q)?),
            ("step", [s]) => {
                let s = Step::load(s)?;
                if s.id == 0 || p.step(s.id).is_some() { return bad("two steps have the same number"); }
                if let Some(u) = s.uses().iter().find(|u| p.step(**u).is_none()) { return bad(format!("{} needs step {u}, which does not come before it", s.name)); }
                p.last = p.last.max(s.id);
                p.steps.push(Arc::new(s));
            }
            ("body", [b, l]) => { p.bodies.insert(Body::load(b)?, BodyLook::load(l)?); }
            ("variant", [v]) => p.variants.push(Variant::load(v)?),
            // a sheet has many lines, and "end" is the last one of each
            ("drawing", [t]) => {
                let t = t.str()?;
                rows.push_str(t);
                rows.push('\n');
                if t == "end" { p.sheets.push(Arc::new(app_paper::Sheet::from_text(rows).or_else(bad)?)); rows.clear(); }
            }
            ("picture", [v]) => p.pic = Pic::load(v)?,
            ("use", [v]) => p.variant = Some(usize::load(v)?),
            (w, _) => return bad(format!("\"{w}\" is not known here")),
        }
        Ok(())
    }

    pub fn open(path: &Path) -> Result<Self, String> {
        let bytes = std::fs::read(path).map_err(|e| why(&e))?;
        let text = String::from_utf8(bytes).map_err(|_| "This is not a project of this program")?;
        let mut p = Self::read(&text)?;
        for i in &mut p.items { if let Some(q) = i.part_mut() { q.now = q.now.min(q.steps.len()); } }
        Ok(p)
    }

    pub fn save_to(&self, path: &Path) -> Result<(), String> { replace(path, self.write().as_bytes()) }
}

/// Writes a file so that at every moment either the old or the new one is complete.
pub fn replace(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let dir = path.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let name = path.file_name().ok_or("The file needs a name")?.to_string_lossy().into_owned();
    // A link stays a link: what it points to is replaced.
    let path = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let new = dir.join(format!(".{name}.{}.new", std::process::id()));
    let work = || -> std::io::Result<()> {
        let mut f = std::fs::File::create(&new)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        if let Ok(old) = std::fs::metadata(&path) { let _ = std::fs::set_permissions(&new, old.permissions()); }
        std::fs::rename(&new, &path)
    };
    work().map_err(|e| { let _ = std::fs::remove_file(&new); why(&e) })
}

fn why(e: &std::io::Error) -> String {
    use std::io::ErrorKind as K;
    match e.kind() {
        K::NotFound => "The file or its folder is not there".into(),
        K::PermissionDenied => "This place does not allow it".into(),
        K::StorageFull => "The disk is full".into(),
        K::ReadOnlyFilesystem => "This disk can only be read".into(),
        _ => format!("The disk says: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::names::{Face, Side};
    use crate::steps::*;

    fn project() -> Project {
        let mut p = Part::new("Upper \"link\"");
        p.params.push(Param { id: "reach".into(), v: "150".into(), note: "Shoulder to elbow".into() });
        let a = p.add(Does::Simple(Simple { w: "reach".into(), ..Default::default() }));
        let b = p.add(Does::Round(Round { at: vec![Pick::Face(Face { step: a, side: Side::End(0), copy: 0, near: [1.0, 2.0, 3.0] })], r: "reach / 50".into(), ..Default::default() }));
        p.set_look(Body { step: a, piece: 0 }, BodyLook { name: "Arm".into(), ..Default::default() });
        p.variants.push(Variant { name: "Long".into(), v: [("reach".to_string(), Num::from(180.0))].into() });
        p.variant = Some(0);
        p.now = 1;
        assert_eq!(b, 2);
        let mut q = Project::new("Robot arm");
        q.add(What::Part(p));
        q.add(What::Part(Part::new("Empty")));
        q
    }

    #[test]
    fn a_project_comes_back_as_it_was() {
        let p = project();
        let t = p.write();
        assert_eq!(Project::read(&t).unwrap(), p, "{t}");
        assert_eq!(t.lines().filter(|l| l.trim_start().starts_with("(step")).count(), 2);
        assert!(t.starts_with("(cad-project 1 "), "older programs could read this one");
        let (mut p, What::Part(q)) = (p.clone(), p.items[1].what.clone());
        p.items[1].what = What::Part({ let mut q = q; q.add(Does::Case(crate::case::tests::case())); q });
        let t = p.write();
        assert!(t.starts_with("(cad-project 2 "));
        assert_eq!(Project::read(&t).unwrap(), p, "{t}");
        let face = Face { step: 1, side: Side::Bore, copy: 2, near: [1.0, 2.5, -3.0] };
        let pic = &mut p.items[1].part_mut().unwrap().pic;
        *pic = Pic { light: crate::pic::Light::Own, coat: Some(crate::pic::Skin::Blue.into()), lens: 100.0, view: Some(Default::default()), ..Pic::default() };
        pic.faces.insert(face, crate::pic::Skin::Glossy.into());
        pic.bodies.insert(Body { step: 1, piece: 0 }, crate::pic::Skin::Brass.into());
        let t = p.write();
        assert!(t.starts_with("(cad-project 3 "));
        assert_eq!(Project::read(&t).unwrap(), p, "{t}");
        let What::Part(q) = &mut p.items[1].what;
        q.add(Does::Round(Round { smooth: true, ..Default::default() }));
        let t = p.write();
        assert!(t.starts_with("(cad-project 4 "));
        assert_eq!(Project::read(&t).unwrap(), p, "{t}");
        let What::Part(q) = &mut p.items[1].what;
        let mut c = crate::case::tests::case();
        c.wide = Some(90.0.into());
        (c.own_mut(5).wall, c.own_mut(5).along) = (Some(crate::case::Look::Back), Some("wide / 2".into()));
        q.add(Does::Case(c.clone()));
        let t = p.write();
        assert!(t.starts_with("(cad-project 5 "));
        assert_eq!(Project::read(&t).unwrap(), p, "{t}");
        c.follow();
        assert!(!c.leads() && c.own(5).is_some_and(|o| o.room.is_some()), "only what the board follows goes");
        let What::Part(q) = &mut p.items[1].what;
        let mut s = app_paper::Sheet::new(app_paper::Paper::A4, true);
        let v = s.add(app_paper::What::From(app_paper::Look::ABOVE), kern_math::Vec2::new(100.0, 90.5));
        s.measure(v, app_paper::Measure::Note { of: Some(app_paper::Ref { body: 1 << 32, part: app_paper::Part::Face, id: face.number(), near: kern_math::Vec3::X }), text: "Say \"when\" (or 30°)".into() });
        s.title.title = "Gehäuse \\ \"links\"".into();
        q.sheets = vec![Arc::new(s), Arc::default()];
        let t = p.write();
        assert!(t.starts_with("(cad-project 9 "));
        assert_eq!(Project::read(&t).unwrap(), p, "{t}");
        let cut = t.lines().filter(|l| !l.contains("\"end\"") && !l.contains("drawing end")).collect::<Vec<_>>().join("\n");
        assert!(Project::read(&cut).unwrap_err().contains("end of"), "{cut}");
    }

    #[test]
    fn a_broken_file_is_explained() {
        let t = project().write();
        assert_eq!(Project::read("hello").unwrap_err(), "This is not a project of this program");
        assert_eq!(Project::read(&t.replacen("cad-project 1", "cad-project 99", 1)).unwrap_err(), "This file was made by a newer version of the program");
        assert!(Project::read(&t[..t.len() / 2]).unwrap_err().starts_with("Line "));
        assert!(Project::read(&t.replacen("(step (id 1", "(step (id 7", 1)).unwrap_err().contains("needs step 1"));
        // Whatever is cut or damaged gives a sentence, never a crash.
        for i in 0..t.len() { if t.is_char_boundary(i) { let _ = Project::read(&t[..i]); let mut u = t.clone().into_bytes(); u[i] = b'('; if let Ok(u) = String::from_utf8(u) { let _ = Project::read(&u); } } }
    }

    #[test]
    fn saving_replaces_the_file_in_one_go() {
        let dir = std::env::temp_dir().join(format!("app-doc-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("a b.cad");
        let p = project();
        p.save_to(&f).unwrap();
        p.save_to(&f).unwrap();
        assert_eq!(Project::open(&f).unwrap(), p);
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        assert_eq!(p.save_to(&dir.join("no/such/a.cad")).unwrap_err(), "The file or its folder is not there");
        std::fs::remove_file(&f).unwrap();
        std::fs::remove_dir(&dir).unwrap();
    }
}
