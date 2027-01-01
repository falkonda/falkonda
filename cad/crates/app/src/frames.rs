//! What a company has on all of its drawings: its name, its sign, fields of its own and its own frames. It lies in each drawing, and the
//! one for new drawings in a folder of the program.
use ecad_say::{Said, say};
use crate::app::App;
use app_bring::{Drawing, Kind, Shape};
use app_paper::{Logo, Page, Paper, Template, Trace, Word};
use kern_math::Vec2;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// How far lines of a frame and of a sign may lie beside what was drawn, in mm.
const TOL: f64 = 0.02;
/// How thick a line is that does not say so.
const PEN: f64 = 0.35;
const END: &str = "template";

/// `CHECKED_BY` as people write it.
fn spoken(tag: &str) -> String {
    let t = tag.replace('_', " ");
    if t.chars().any(char::is_lowercase) { return t; }
    let mut c = t.chars();
    c.next().map_or(String::new(), |f| f.to_uppercase().chain(c.flat_map(char::to_lowercase)).collect())
}

fn points(s: &Shape, k: f64) -> Vec<Vec2> {
    let Some(p) = s.piece() else { return vec![] };
    let n = match s { Shape::Line { .. } => 1, _ => { let (a, b) = p.bounds(); (((b - a).norm() * k / TOL).sqrt() * 2.0).ceil().clamp(12.0, 400.0) as usize } };
    let l = p.length();
    (0..=n).map(|i| p.at(p.after(l * i as f64 / n as f64)).0 * k).map(|p| Vec2::new(p.x, -p.y)).collect()
}
/// A line of a file on the paper, where down is down.
fn trace(s: &Shape, k: f64) -> Trace {
    let at = |p: Vec2| Vec2::new(p.x, -p.y) * k;
    match s {
        Shape::Line { a, b } => Trace::line(at(*a), at(*b)),
        Shape::Circle { c, r } => Trace::circle(at(*c), r * k),
        s => Trace::Run(points(s, k)),
    }
}

/// A frame from a file, and what stood in fields nobody else knows.
pub fn frame(d: &Drawing) -> Result<(Page, Vec<(String, String)>), Said> {
    let mut more = vec![];
    let mut first = None;
    // a file that knows no thickness often has a layer for thin lines
    let thin = |i: usize| d.layers.get(i).is_some_and(|l| l.name.english().to_uppercase().contains("THIN"));
    let two = (0..d.layers.len()).any(thin);
    let pen = |l: &app_bring::Line| l.width.unwrap_or(if !two { PEN } else if thin(l.layer) { 0.25 } else { 0.5 });
    // the unit it says, and if that is no paper the others
    let units = d.unit.into_iter().chain(if d.inches { [25.4, 1.0, 10.0] } else { [1.0, 25.4, 10.0] });
    for k in units {
        let lines = d.lines.iter().map(|l| (trace(&l.shape, k), pen(l))).collect();
        more.clear();
        let words = d.words.iter().map(|w| {
            let text = match &w.tag {
                None => w.text.clone(),
                Some(t) if Template::knows(t) => format!("{{{t}}}"),
                Some(t) => { let n = spoken(t); if !more.iter().any(|m: &(String, String)| m.0 == n) { more.push((n.clone(), w.text.clone())); } format!("{{{n}}}") }
            };
            Word { at: Vec2::new(w.at.x, -w.at.y) * k, text, h: w.h * k, turn: w.turn, side: w.side, room: w.room * k }
        }).collect();
        match Page::of(lines, words) { Ok(p) => return Ok((p, more)), Err(e) => { first.get_or_insert(e); } }
    }
    Err(Said::from(first.unwrap_or_default()))
}

/// A sign from closed lines.
pub fn sign(d: &Drawing) -> Result<Logo, Said> {
    let (a, b) = d.lines.iter().map(|l| l.shape.bounds()).reduce(|a, b| (a.0.min(b.0), a.1.max(b.1))).ok_or(say!("There is nothing drawn in it"))?;
    // it stands about a centimetre high on the paper
    let k = 10.0 / (b.y - a.y).max(1e-9);
    let near = 0.02;
    let mut left: Vec<Vec<Vec2>> = d.lines.iter().filter(|l| !l.help).map(|l| points(&l.shape, k)).filter(|l| l.len() > 1).collect();
    let mut rings = vec![];
    while let Some(mut r) = left.pop() {
        loop {
            let end = r[r.len() - 1];
            if r.len() > 2 && r[0].dist(end) < near { rings.push(r); break; }
            let next = left.iter().position(|l| l[0].dist(end) < near || l[l.len() - 1].dist(end) < near);
            let Some(i) = next else { break };
            let mut l = left.swap_remove(i);
            if l[0].dist(end) >= near { l.reverse(); }
            r.extend(l.into_iter().skip(1));
        }
    }
    Logo::new(rings).ok_or_else(|| say!("It has no closed shape that could be filled. Words have to be turned into outlines first, in the program it comes from"))
}

fn read_sign(p: &Path) -> Result<Logo, Said> {
    let b = std::fs::read(p).map_err(|e| e.to_string())?;
    let end = p.extension().map_or(String::new(), |e| e.to_string_lossy().to_lowercase());
    match Kind::of(&end) {
        Some(k) => sign(&app_bring::sheet(k, &b)?),
        None => {
            let p = app_picture::base::points(&b)?;
            sign(&app_bring::outlines(&app_bring::Grey { w: p.w, h: p.h, v: p.greys() }, &app_bring::Dark::default())?)
        }
    }
}

/// Whether there is anything in it.
fn empty(t: &Template) -> bool { t.company.trim().is_empty() && t.logo.is_none() && t.more.is_empty() && t.pages.is_empty() }
/// What it is called: by its own name, or by that of the company.
pub fn called(t: &Template) -> Said { [&t.name, &t.company].into_iter().map(|n| n.trim()).find(|n| !n.is_empty()).map_or(say!("Template"), |n| Said::name(n.to_string())) }
/// Which paper it is for, in words.
pub fn paper_of(size: Vec2) -> Option<(Paper, bool)> { Paper::ISO.into_iter().chain(Paper::ANSI).flat_map(|p| [(p, false), (p, true)]).find(|(p, u)| p.size(*u).dist(size) < 0.5) }
pub fn paper_name(size: Vec2) -> Said { paper_of(size).map_or_else(|| say!("{:.0} × {:.0} mm", size.x, size.y), |(p, u)| if u { say!("{}, standing", p.name()) } else { say!("{}, lying", p.name()) }) }

impl App {
    fn templates_dir(&self) -> PathBuf { self.homes.data.join("templates") }
    fn template_file(&self, name: &str) -> PathBuf { self.templates_dir().join(format!("{}.{END}", crate::files::safe(name.to_string()))) }
    /// All that are kept on this computer, by name.
    pub fn templates(&self) -> Vec<String> {
        let mut l: Vec<String> = std::fs::read_dir(self.templates_dir()).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == END)).filter_map(|p| Some(p.file_stem()?.to_string_lossy().into_owned())).collect();
        l.sort_by_key(|n| n.to_lowercase());
        l
    }
    fn template_read(&self, name: &str) -> Result<Template, Said> { std::fs::read_to_string(self.template_file(name)).map_err(|e| Said::from(e.to_string())).and_then(|t| Template::from_text(&t)) }
    /// What new drawings begin with.
    pub fn template_new(&self) -> Option<Arc<Template>> { if self.set.template.is_empty() { None } else { self.template_read(&self.set.template).ok().map(Arc::new) } }
    pub fn template_now(&self) -> Option<&Arc<Template>> { self.sheet_now()?.template.as_ref() }
    /// Whether the one of this drawing is the one for new drawings.
    pub fn template_kept(&self) -> bool { self.template_now().is_some_and(|t| !self.set.template.is_empty() && crate::files::safe(Said::from(&called(t))) == self.set.template) }

    /// Gives every sheet of the drawing this template.
    pub fn template_put(&mut self, t: Option<Arc<Template>>) {
        if let Some(p) = &mut self.paper { p.eye = None; }
        self.paper_all(move |l, _, all| { for s in l.iter_mut() { Arc::make_mut(s).set_template(all, t.clone()); } Ok(Default::default()) });
    }
    /// Changes the one of this drawing. The one for new drawings changes with it, if it is the same.
    pub fn template_set(&mut self, f: impl FnOnce(&mut Template)) {
        let kept = self.template_kept();
        let mut t = self.template_now().map_or_else(Template::default, |t| (**t).clone());
        f(&mut t);
        if kept { self.template_keep(&t); }
        self.template_put((!empty(&t)).then(|| Arc::new(t)));
    }
    fn template_keep(&mut self, t: &Template) {
        let (was, now) = (self.set.template.clone(), crate::files::safe(Said::from(&called(t))));
        let write = || -> std::io::Result<()> { std::fs::create_dir_all(self.templates_dir())?; let p = self.template_file(&now); let q = p.with_extension("new"); std::fs::write(&q, t.to_text())?; std::fs::rename(&q, &p) };
        if let Err(e) = write() { self.tell(&say!("The template cannot be kept: {e}"), None); return; }
        // it got another name: the file goes with it
        if !was.is_empty() && was != now { let _ = std::fs::remove_file(self.template_file(&was)); }
        self.set.template = now;
        self.keep_settings();
    }
    /// The switch "Use it for new drawings".
    pub fn template_always(&mut self) {
        if self.template_kept() { self.set.template.clear(); self.keep_settings(); return; }
        let Some(t) = self.template_now().cloned() else { return };
        // others that are kept stay
        self.set.template.clear();
        self.template_keep(&t);
    }
    /// One of those that are kept, or none.
    pub fn template_take(&mut self, name: Option<&str>) {
        match name.map(|n| self.template_read(n)) { None => self.template_put(None), Some(Ok(t)) => self.template_put(Some(Arc::new(t))), Some(Err(e)) => self.tell(&say!("The template cannot be read: {e}"), None) }
    }

    /// Reads a frame that was drawn in another program.
    pub fn template_frame(&mut self, p: PathBuf) {
        let name = p.file_name().map_or(String::new(), |s| s.to_string_lossy().into_owned());
        let Some(kind) = p.extension().and_then(|e| Kind::of(&e.to_string_lossy())) else { self.tell(say!("A frame comes from a DXF or an SVG file"), None); return };
        let hold = self.long(say!("Reading {name}"));
        self.worker.later(move |_| {
            let r = std::fs::read(&p).map_err(|e| Said::from(e.to_string())).and_then(|b| app_bring::sheet(kind, &b)).and_then(|d| frame(&d));
            move |a: &mut App| {
                drop(hold);
                match r {
                    Err(e) => a.tell(&say!("{name} cannot be used as a frame: {e}"), None),
                    Ok((page, more)) => {
                        let (size, n) = (page.size, page.fields());
                        a.template_set(|t| {
                            t.pages.retain(|p| p.size.dist(size) > 0.5);
                            t.pages.push(page);
                            for m in more { if !t.more.iter().any(|x| x.0 == m.0) { t.more.push(m); } }
                        });
                        // the sheet shows it at once
                        if let Some((p, u)) = paper_of(size) && a.sheet_now().is_some_and(|s| s.size().dist(size) > 0.5) { a.paper_shape(Some(p), Some(u), None, None); }
                        let on = paper_name(size);
                        a.tell(&if n == 0 { say!("The frame for {on} is there, but has no field to fill in. Write names like {{title}} into it, or save the example to see how") } else { say!("The frame for {on} is there, with {}", say!("{n} field|{n} fields")) }, None);
                    }
                }
            }
        });
    }
    /// Reads the sign of a company from a picture or a drawing.
    pub fn template_logo(&mut self, p: PathBuf) {
        let name = p.file_name().map_or(String::new(), |s| s.to_string_lossy().into_owned());
        let hold = self.long(say!("Reading {name}"));
        self.worker.later(move |_| {
            let r = read_sign(&p);
            move |a: &mut App| { drop(hold); match r { Ok(g) => a.template_set(|t| t.logo = Some(g)), Err(e) => a.tell(&say!("{name} cannot be used as a logo: {e}"), None) } }
        });
    }
    /// The usual frame with the names of its fields, to be changed in another program.
    pub fn template_example(&mut self, p: PathBuf) {
        let Some(s) = self.sheet_now() else { return };
        let t = s.example().dxf();
        match std::fs::write(&p, t) { Ok(()) => self.tell(say!("Change it in any CAD program and open it here again. Words like {{title}} are filled in by themselves"), None), Err(e) => self.tell(&say!("It cannot be saved: {e}"), None) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_of_other_programs_read_like_words() { for (a, b) in [("CHECKED_BY", "Checked by"), ("Order no", "Order no"), ("CUSTOMER", "Customer")] { assert_eq!(spoken(a), b); } }

    /// The frame goes out as DXF, comes back, and is the same one with all its fields.
    #[test]
    fn the_example_comes_back_as_a_frame() {
        for (p, u) in [(Paper::A3, false), (Paper::A4, true), (Paper::B, false)] {
            let mut s = app_paper::Sheet::new(p, u);
            s.template = Some(Arc::new(Template { more: vec![("Customer".into(), String::new())], ..Template::default() }));
            let d = app_bring::sheet(Kind::Dxf, s.example().dxf().as_bytes()).unwrap();
            let (page, _) = frame(&d).unwrap();
            assert!(page.size.dist(p.size(u)) < 1e-6, "{:?}", page.size);
            assert!(page.fields() >= 13, "{}", page.fields());
            assert!(page.words.iter().any(|w| w.text == "{Customer}"));
            // thick and thin lines stay different
            let pens: Vec<f64> = page.lines.iter().map(|l| l.1).collect();
            assert!(pens.iter().any(|w| *w > 0.4) && pens.iter().any(|w| *w < 0.3), "{pens:?}");
        }
    }

    #[test]
    fn a_sign_comes_from_lines_and_from_a_picture() {
        let d = app_bring::sheet(Kind::Svg, b"<svg width='40' height='20' viewBox='0 0 40 20'><path d='M0 0h40v20h-40z M10 5v10h10v-10z'/><circle cx='30' cy='10' r='4'/></svg>").unwrap();
        let g = sign(&d).unwrap();
        assert!((g.wide - 2.0).abs() < 1e-3, "{}", g.wide);
        let area = |g: &Logo| g.edges.iter().map(|l| (0..l.len()).map(|i| l[i].cross(l[(i + 1) % l.len()])).sum::<f64>().abs() / 2.0).sum::<f64>();
        let want = (800.0 - 100.0 - std::f64::consts::PI * 16.0) / 400.0;
        assert!((area(&g) - want).abs() < 0.01, "{} {want}", area(&g));
        let v = (0..40 * 80).map(|i| { let (x, y) = (i % 80, i / 80); if (10..70).contains(&x) && (5..35).contains(&y) { 10 } else { 250 } }).collect();
        let g = sign(&app_bring::outlines(&app_bring::Grey { w: 80, h: 40, v }, &app_bring::Dark::default()).unwrap()).unwrap();
        assert!((g.wide - 2.0).abs() < 0.05 && (area(&g) - 2.0).abs() < 0.1, "{} {}", g.wide, area(&g));
        assert!(sign(&app_bring::sheet(Kind::Svg, b"<svg><line x1='0' y1='0' x2='9' y2='9' stroke='#000'/></svg>").unwrap()).is_err());
    }
}
