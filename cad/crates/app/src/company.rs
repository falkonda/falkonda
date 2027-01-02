//! The rules of a company for its drawings: they lie in each drawing, and those for new drawings in a folder of the program.
use crate::app::App;
use crate::paper::{On, today};
use app_paper::{Breach, Coat, Fix, Hands, Rules};
use ecad_say::{Said, say};
use std::path::PathBuf;
use std::sync::Arc;

const END: &str = "rules";

/// What they are called.
pub fn called(r: &Rules) -> Said { let n = r.name.trim(); if n.is_empty() { say!("Rules of the company") } else { Said::name(n.to_string()) } }
fn file_name(r: &Rules) -> String { crate::files::safe(called(r)) }
/// Whether all sheets of a drawing have to follow when this is mended, or only the one that shows.
fn whole(f: &Fix) -> bool { matches!(f, Fix::Unit(_) | Fix::Third(_) | Fix::Pen(_) | Fix::General(_) | Fix::Cell(..)) }

impl App {
    fn rules_dir(&self) -> PathBuf { self.homes.data.join("rules") }
    fn rules_file(&self, name: &str) -> PathBuf { self.rules_dir().join(format!("{}.{END}", crate::files::safe(name.to_string()))) }
    /// All that are kept on this computer, by name.
    pub fn rules_all(&self) -> Vec<String> {
        let mut l: Vec<String> = std::fs::read_dir(self.rules_dir()).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == END)).filter_map(|p| Some(p.file_stem()?.to_string_lossy().into_owned())).collect();
        l.sort_by_key(|n| n.to_lowercase());
        l
    }
    fn rules_read(p: &std::path::Path) -> Result<Rules, Said> { std::fs::read_to_string(p).map_err(|e| Said::from(e.to_string())).and_then(|t| Rules::from_text(&t)) }
    /// What new drawings have to keep to.
    pub fn rules_new(&self) -> Option<Arc<Rules>> { if self.set.rules.is_empty() { None } else { Self::rules_read(&self.rules_file(&self.set.rules)).ok().map(Arc::new) } }
    pub fn rules_now(&self) -> Option<&Arc<Rules>> { self.sheet_now()?.rules.as_ref() }
    /// Whether those of this drawing are those for new drawings.
    pub fn rules_kept(&self) -> bool { self.rules_now().is_some_and(|r| !self.set.rules.is_empty() && file_name(r) == self.set.rules) }
    /// What a sheet can not know by itself.
    pub fn hands(&self) -> Hands { Hands { by: self.set.drawn_by.clone(), date: today() } }
    /// How the layers of a DXF are called: as the drawing of this part says it, else as for new drawings.
    pub fn coats(&self) -> Vec<Coat> { let own = self.work().and_then(|w| w.sheets().first().and_then(|s| s.rules.clone())); own.or_else(|| self.rules_new()).map_or(vec![], |r| r.coats.clone()) }

    /// Gives every sheet of the drawing these rules.
    pub fn rules_put(&mut self, r: Option<Arc<Rules>>) { self.paper_all(move |l, _, all| { for s in l.iter_mut() { Arc::make_mut(s).set_rules(all, r.clone()); } Ok(Default::default()) }); }
    /// Changes those of this drawing. Those for new drawings change with them, if they are the same.
    pub fn rules_set(&mut self, f: impl FnOnce(&mut Rules)) {
        let kept = self.rules_kept();
        let mut r = self.rules_now().map_or_else(Rules::default, |r| (**r).clone());
        f(&mut r);
        if kept { self.rules_keep(&r); }
        self.rules_put(Some(Arc::new(r)));
    }
    fn rules_keep(&mut self, r: &Rules) {
        let (was, now) = (self.set.rules.clone(), file_name(r));
        let write = || -> std::io::Result<()> { std::fs::create_dir_all(self.rules_dir())?; let p = self.rules_file(&now); let q = p.with_extension("new"); std::fs::write(&q, r.to_text())?; std::fs::rename(&q, &p) };
        if let Err(e) = write() { self.tell(&say!("The rules cannot be kept: {e}"), None); return; }
        if !was.is_empty() && was != now { let _ = std::fs::remove_file(self.rules_file(&was)); }
        self.set.rules = now;
        self.keep_settings();
    }
    /// The switch "Use them for new drawings".
    pub fn rules_always(&mut self) {
        if self.rules_kept() { self.set.rules.clear(); self.keep_settings(); return; }
        let Some(r) = self.rules_now().cloned() else { return };
        // others that are kept stay
        self.set.rules.clear();
        self.rules_keep(&r);
    }
    /// Some of those that are kept, or none.
    pub fn rules_take(&mut self, name: Option<&str>) {
        match name.map(|n| Self::rules_read(&self.rules_file(n))) { None => self.rules_put(None), Some(Ok(r)) => self.rules_put(Some(Arc::new(r))), Some(Err(e)) => self.tell(&say!("The rules cannot be read: {e}"), None) }
    }
    /// What this drawing does already becomes the rules.
    pub fn rules_begin(&mut self) {
        let Some((s, all)) = self.sheet_now().cloned().zip(self.paper().and_then(|p| p.solids.clone())) else { return };
        let mut r = Rules::of(&s, &all);
        r.name = s.template.as_ref().map_or(String::new(), |t| t.company.trim().to_string());
        self.rules_put(Some(Arc::new(r)));
    }
    pub fn rules_open(&mut self, p: PathBuf) {
        let name = p.file_name().map_or(String::new(), |s| s.to_string_lossy().into_owned());
        match Self::rules_read(&p) {
            Ok(mut r) => { if r.name.trim().is_empty() { r.name = p.file_stem().map_or(String::new(), |s| s.to_string_lossy().into_owned()); } self.rules_put(Some(Arc::new(r))); self.paper_select(Some(On::Rules)); }
            Err(e) => self.tell(&say!("{name} cannot be used: {e}"), None),
        }
    }
    pub fn rules_write(&mut self, p: PathBuf) { let Some(r) = self.rules_now() else { return }; let r = app_doc::file::replace(&p, r.to_text().as_bytes()); self.exported(&p, r.map_err(Said::from)); }

    /// Mends one fault of the sheet that shows, or all that can be mended on all sheets.
    pub fn paper_mend(&mut self, one: Option<Breach>) {
        let hands = self.hands();
        self.paper_all(move |l, at, all| {
            match &one {
                Some(b) => { let Some(f) = &b.fix else { return Ok(Default::default()) }; for (i, s) in l.iter_mut().enumerate() { if i == *at || whole(f) { Arc::make_mut(s).mend(all, f); } } }
                None => {
                    let n: usize = l.iter_mut().map(|s| Arc::make_mut(s).mend_all(all, &hands)).sum();
                    let left: usize = l.iter().map(|s| s.breaches(all, &hands).len()).sum();
                    let say = if left == 0 { say!("The drawing keeps all rules now") } else { say!("{n} mended, {left} left that only you can decide") };
                    return Ok(crate::paper::Done { pick: None, say: Some(say) });
                }
            }
            Ok(Default::default())
        });
        if let Some(p) = &mut self.paper { p.eye = None; }
    }
}
