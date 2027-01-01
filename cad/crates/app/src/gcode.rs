//! The steps for the printer as text: written beside the window, looked at line by line, and saved.
use ecad_say::{Said, say};
use crate::app::App;
use crate::kit::act;
use crate::print::Done;
use app_print::{Print, Speaks};
use std::path::PathBuf;
use std::sync::Arc;

/// How high a line is on the screen.
pub const HIGH: f32 = 21.0;

/// The text with the place of every line in it.
pub struct Text { pub all: String, starts: Vec<u32>, /** The line where each layer begins. */ pub layers: Vec<u32> }
impl Text {
    pub fn new(all: String) -> Self {
        let (mut starts, mut layers) = (vec![], vec![]);
        let mut at = 0u32;
        for l in all.split_inclusive('\n') { if l.starts_with(";LAYER_CHANGE") { layers.push(starts.len() as u32); } starts.push(at); at += l.len() as u32; }
        Self { all, starts, layers }
    }
    pub fn len(&self) -> usize { self.starts.len() }
    pub fn line(&self, i: usize) -> &str { let Some(a) = self.starts.get(i) else { return "" }; let b = self.starts.get(i + 1).map_or(self.all.len(), |b| *b as usize); self.all[*a as usize..b].trim_end_matches(['\n', '\r']) }
    /// Whether this moves the nozzle, and how much filament it takes.
    fn feeds(s: &str) -> f64 { if !s.starts_with('G') { return 0.0; } s.split(' ').find_map(|w| w.strip_prefix('E')?.parse::<f64>().ok()).unwrap_or(0.0) }
    fn layer_of(&self, line: usize) -> Option<usize> { self.layers.partition_point(|l| *l as usize <= line).checked_sub(1) }
    /// The layer of this line, and which part of its time is over after it. The filament that has been laid tells it.
    pub fn place(&self, line: usize, p: &Print) -> Option<(usize, f64)> {
        let i = self.layer_of(line)?;
        let (from, l) = (self.layers[i] as usize, p.layers.get(i)?);
        // what is pulled back comes out again before the next strand
        let laid = |s: &str| { let e = Self::feeds(s); if s.contains('X') || s.contains('Y') { e.max(0.0) } else { 0.0 } };
        let end = self.layers.get(i + 1).map_or(self.len(), |l| *l as usize);
        let (mut done, mut all) = (0.0, 0.0);
        for k in from..end { let e = laid(self.line(k)); all += e; if k <= line { done += e; } }
        let of: f64 = l.steps.iter().map(|s| s.run.vol).sum();
        let mut left = if all > 0.0 { done / all * of } else { 0.0 };
        for (n, s) in l.steps.iter().enumerate() {
            if left > s.run.vol { left -= s.run.vol; continue; }
            let (a, b) = (l.begins(n), l.begins(n + 1));
            return Some((i, a + (b - a) * if s.run.vol > 0.0 { left / s.run.vol } else { 0.0 }));
        }
        Some((i, 1.0))
    }
}

/// The text beside the stage.
pub struct Code { of: usize, still: Option<Arc<()>>, pub text: Option<Arc<Text>>, /** The first line that shows, with a part of it. */ pub top: f64, pub at: Option<usize> }
impl Code { pub fn busy(&self) -> bool { self.still.is_some() } }

impl App {
    /// Opens the text, or closes it.
    pub fn print_code(&mut self) {
        self.dirty = true;
        self.print_compare(false);
        let Some(p) = &mut self.print else { return };
        if p.code.take().is_some() { return; }
        p.code = Some(Code { of: 0, still: None, text: None, top: 0.0, at: None });
        self.left = true;
        self.sized();
        self.print_write();
    }
    /// What the text is called in the file.
    fn print_text(&self, d: &Arc<Done>) -> impl FnOnce() -> String + Send + use<> {
        let (d, p, f, name) = (d.clone(), self.printer(), self.filament(), self.work().map_or(String::new(), |w| w.part.name.clone()));
        move || app_print::gcode(&d.print, p, f, &name, &format!("{} {}", crate::who().name, crate::who().version))
    }
    pub fn print_write(&mut self) {
        let Some(d) = self.prints().and_then(|p| p.done.clone()).filter(|d| !d.print.layers.is_empty()) else { return };
        let of = Arc::as_ptr(&d) as usize;
        let make = self.print_text(&d);
        let Some(c) = self.print.as_mut().and_then(|p| p.code.as_mut()) else { return };
        if c.of == of { return; }
        let still = Arc::new(());
        (c.of, c.still, c.at) = (of, Some(still.clone()), None);
        self.worker.quiet(move || {
            let t = Arc::new(Text::new(make()));
            move |a: &mut App| {
                if let Some(c) = a.print.as_mut().and_then(|p| p.code.as_mut()) && c.still.as_ref().is_some_and(|s| Arc::ptr_eq(s, &still)) {
                    c.top = c.top.min(t.len().saturating_sub(1) as f64);
                    (c.text, c.still) = (Some(t), None);
                    a.print_code_here();
                    a.dirty = true;
                }
            }
        });
    }
    /// Lines that fit beside the stage.
    pub fn code_rows(&self) -> f64 { f64::from((self.stage().h - 112.0).max(HIGH) / HIGH) }
    pub fn code_scroll(&mut self, by: f64) {
        let rows = self.code_rows();
        if let Some(c) = self.print.as_mut().and_then(|p| p.code.as_mut()) && let Some(t) = &c.text { c.top = (c.top + by).clamp(0.0, (t.len() as f64 - rows).max(0.0)); self.dirty = true; }
    }
    /// The beginning of the layer that shows comes into view, unless one of its lines was clicked.
    pub fn print_code_here(&mut self) {
        let rows = self.code_rows();
        let Some(p) = &mut self.print else { return };
        let (at, all) = (p.at, p.all);
        let Some(c) = &mut p.code else { return };
        let Some(t) = &c.text else { return };
        if c.at.is_some_and(|l| t.layer_of(l) == Some(at)) { return; }
        c.at = None;
        // the whole print shows its text from the top
        let to = if all { 0.0 } else { t.layers.get(at).map_or(0.0, |l| f64::from(*l) - 2.0) };
        c.top = to.clamp(0.0, (t.len() as f64 - rows).max(0.0));
    }
    /// The nozzle goes to where this line leaves it.
    pub fn code_go(&mut self, line: usize) {
        let Some(p) = self.prints() else { return };
        let (Some(c), Some(d)) = (&p.code, &p.done) else { return };
        let Some((layer, part)) = c.text.as_ref().and_then(|t| t.place(line, &d.print)) else { return };
        if let Some(c) = self.print.as_mut().and_then(|p| p.code.as_mut()) { c.at = Some(line); }
        self.print_go(layer as f64, part);
    }
    /// The name of a file with this print.
    pub fn print_name(&self, end: &str) -> String {
        let s = format!("{} {} {}", self.work().map_or("part", |w| &w.part.name), self.printer().short, self.filament().name);
        let mut o = String::new();
        for c in s.chars() { if c.is_alphanumeric() { o.extend(c.to_lowercase()); } else if !o.ends_with('-') && !o.is_empty() { o.push('-'); } }
        format!("{}.{end}", o.trim_end_matches('-'))
    }
    /// Asks where the file goes: the steps for the printer, or the part as it lies here for those that want to slice it themselves.
    pub fn print_save(&mut self, steps: bool) {
        let Some(p) = self.prints() else { return };
        if !p.exact() || p.layers() == 0 { self.tell(say!("Wait until it is sliced"), None); return; }
        if steps {
            let name = self.print_name("gcode");
            crate::dialog::save(self, say!("Save the G-code"), Said::from(&name), (say!("G-code"), "gcode"), |a, p| a.print_save_to(p, true));
        } else {
            let name = self.print_name("3mf");
            crate::dialog::save(self, say!("Save as it lies here"), Said::from(&name), ("3MF", "3mf"), |a, p| a.print_save_to(p, false));
        }
    }
    /// The bytes of either file.
    pub fn print_bytes(&self, steps: bool) -> Option<impl FnOnce() -> Vec<u8> + Send + use<>> {
        let d = self.prints()?.done.clone()?;
        let (f, w) = (self.prints()?.form.clone()?, self.work()?);
        let (text, name, m, color) = (self.print_text(&d), w.part.name.clone(), w.part.material_of(f.key.0).to_string(), w.part.look(f.key.0).rgb());
        Some(move || if steps { text().into_bytes() } else { crate::export::placed(&name, &m, color, f.shape(), &d.print.place) })
    }
    pub fn print_save_to(&mut self, p: PathBuf, steps: bool) {
        let p = if p.extension().is_some() { p } else { p.with_extension(if steps { "gcode" } else { "3mf" }) };
        let Some(make) = self.print_bytes(steps) else { return };
        let hold = self.long(say!("Writing {}", p.file_name().map_or(String::new(), |s| s.to_string_lossy().into_owned())));
        self.dirty = true;
        self.worker.later(move |_| { let r = app_doc::file::replace(&p, &make()); move |a: &mut App| { drop(hold); a.exported(&p, r) } });
    }
    /// Whether this printer takes G-code from a file. Those that do not have a program of their own for it.
    pub fn takes_gcode(&self) -> bool { self.printer().speaks != Speaks::Bambu }
    pub fn print_main(&mut self) { if self.takes_gcode() { self.print_send(); } else { self.print_studio(); } }
    pub fn print_reset(&mut self) { self.print_put(|p| { let (a, b, l, d) = (std::mem::take(&mut p.printer), std::mem::take(&mut p.filament), std::mem::take(&mut p.lay), p.body); *p = app_doc::print::Print { printer: a, filament: b, lay: l, body: d, ..Default::default() }; }); self.tell(say!("The settings are as at the start"), Some((say!("Undo"), act(|a| a.undo())))); }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lines_and_layers() {
        let t = Text::new("; one\nG28\n;LAYER_CHANGE\nG1 X1 Y2 E0.5\n;LAYER_CHANGE\nG1 X2 E.5".into());
        assert_eq!((t.len(), t.layers.clone(), t.line(3), t.line(5), t.line(9)), (6, vec![2, 4], "G1 X1 Y2 E0.5", "G1 X2 E.5", ""));
        assert_eq!([0, 1, 2, 3, 4, 5].map(|i| t.layer_of(i)), [None, None, Some(0), Some(0), Some(1), Some(1)]);
    }
}
