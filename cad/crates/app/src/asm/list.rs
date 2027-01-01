//! The parts list: how many of each part there are, what they are made of and what they weigh.
use crate::app::App;
use crate::kit::*;
use crate::theme::*;
use crate::view::V;
use super::Asm;
use app_doc::app_joint::CompId;
use app_doc::assembly::{Line, Of, plain_name};
use app_doc::names::Body;
use app_doc::tables::material;
use app_ui::el::{Cursor, Put, col, icon, row, text};

/// A line of the list, in words and numbers.
#[derive(Clone, Debug, PartialEq)]
pub struct Told { pub of: u32, pub row: Option<usize>, pub only: Option<Body>, pub name: String, pub material: String, pub count: usize, /** Of one, in grams. */ pub grams: Option<f64>, /** Something of it has no material yet, so nobody knows what it weighs. */ pub open: bool }

/// One body of a part that stands in the assembly. Copies of a part have the same `of` and `row`.
pub struct Placed { pub comp: CompId, pub of: u32, pub row: Option<usize>, /** Its own among all, for other programs. */ pub name: String, pub material: String, pub color: Option<[u8; 3]>, /** Faces that look different, and how many there are. */ pub faces: Vec<(usize, [u8; 3])>, pub count: usize, pub place: kern_math::Transform, /** As its part has it, not yet moved to the place. */ pub body: kern_occt::Body }

impl Asm {
    pub fn placed(&self) -> Vec<Placed> {
        let mut names = std::collections::HashSet::new();
        self.pieces.iter().filter(|p| !p.is().hide && !self.doc.hidden(p.comp)).map(|p| {
            let (f, c) = (p.is(), self.doc.comp(p.comp));
            let color = self.worn(p).0.map(app_doc::Wear::rgb);
            let own = self.name(p.comp);
            let base = if p.form.len() == 1 || c.only.is_some() { own } else if f.name.is_empty() { format!("{own}, body {}", p.body + 1) } else { format!("{own}, {}", f.name) };
            // names that are alike would become one thing in other programs
            let name = (1..).map(|i| if i == 1 { base.clone() } else { format!("{base} {i}") }).find(|n| names.insert(n.clone())).unwrap_or_default();
            let (of, row) = match c.of { Of::Part(i) => (i, c.row), _ => (0, None) };
            Placed { comp: p.comp, of, row, name, material: f.material.clone(), color, faces: crate::export::painted(&f.faces), count: f.shown.solid.faces.len(), place: p.local.then(&self.doc.mech.world(p.comp).transform()), body: f.shown.solid.body.clone() }
        }).collect()
    }
}

impl App {
    /// Every part of the open assembly once, with how often it is in it.
    pub fn asm_lines(&self) -> Vec<Line> {
        let Some(a) = self.asm() else { return vec![] };
        // only assemblies are looked into, so nothing else has to be copied
        let nested: Vec<app_doc::file::Item> = self.works.iter().filter_map(|w| Some(app_doc::file::Item { id: w.id, what: app_doc::file::What::Assembly(w.asm.as_ref()?.doc.clone()) })).collect();
        a.doc.parts(&nested)
    }
    /// Every body of the open assembly where it stands, for files and drawings. What is hidden is left out.
    pub fn placed_parts(&self) -> Vec<Placed> { self.asm().map_or(vec![], Asm::placed) }
    pub fn parts_told(&self) -> Vec<Told> {
        let mut l: Vec<Told> = self.asm_lines().into_iter().filter_map(|l| {
            let w = self.works.iter().find(|w| w.id == l.of)?;
            let shape = self.shapes.done.get(&(l.of, l.row));
            let own: Vec<&super::Form> = shape.map_or(vec![], |s| s.forms.iter().filter(|f| l.only.is_none_or(|o| o == f.shown.solid.id)).collect());
            let open = own.iter().any(|f| f.open());
            let mut kinds: Vec<String> = own.iter().map(|f| material(&f.material).finished(f.wear)).collect();
            kinds.sort_unstable();
            kinds.dedup();
            let kind = match &kinds[..] { [] => material(&w.part.material).name.to_string(), [one] => one.clone(), _ => "Several".into() };
            let size = l.row.and_then(|r| w.part.variants.get(r)).map_or(String::new(), |v| format!(", {}", v.name));
            let name = l.only.map_or_else(|| w.part.name.clone(), |o| { let n = w.body_name(o); if l.count > 1 { app_film::same::one_of_many(&n).into() } else { plain_name(&n).to_string() } });
            Some(Told { of: l.of, row: l.row, only: l.only, name: format!("{name}{size}"), material: kind, count: l.count, grams: shape.map(|_| own.iter().map(|f| f.grams).sum()).filter(|_| !open), open })
        }).collect();
        l.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
        l
    }
    pub fn show_list(&mut self, on: bool) { self.close_howto(); self.asm_halt(); if let Some(a) = self.asm_mut() { a.list = on; a.joining = None; } self.dirty = true; }
    pub fn save_list(&mut self) {
        let text = csv(&self.parts_told());
        let name = format!("{} parts.csv", crate::files::safe(&self.work().map_or(String::new(), |w| w.part.name.clone())));
        crate::dialog::save(self, "Save the parts list", &name, ("Table", "csv"), move |a, p| match app_doc::file::replace(&p, text.as_bytes()) { Ok(()) => { let q = p.clone(); a.tell(&format!("Saved in {}", crate::files::short(&p)), Some(("Show it", act(move |a| a.show_file(&q))))); } Err(e) => a.tell(&format!("It could not be saved: {e}"), None) });
    }
}
/// The list as a table that every spreadsheet opens.
pub fn csv(l: &[Told]) -> String {
    let q = |s: &str| if s.contains([',', '"', '\n']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s.to_string() };
    let g = |g: Option<f64>| g.map_or(String::new(), |g| format!("{g:.2}"));
    let mut out = String::from("No,Part,Count,Material,Mass of one (g),Mass of all (g)\n");
    for (i, t) in l.iter().enumerate() { out += &format!("{},{},{},{},{},{}\n", i + 1, q(&t.name), t.count, q(&t.material), g(t.grams), g(t.grams.map(|g| g * t.count as f64))); }
    out
}

pub fn page(v: &mut V<'_>) -> El {
    let (a, t) = (v.a, v.t);
    let l = a.parts_told();
    // in a small window the material stands under the name
    let slim = a.stage().w < 640.0;
    let (all, sum) = (l.iter().map(|l| l.count).sum::<usize>(), l.iter().map(|l| l.grams.unwrap_or(0.0) * l.count as f64).sum::<f64>());
    let num = |s: String, w: f32, c| row().w(w).shrink(0.0).justify(Put::End).kid(text(s, body().even()).ink(c));
    let top = |s: &str, w: f32| row().w(w).shrink(0.0).justify(Put::End).kid(line(s, small(), t.ink3));
    let mut e = col().id("parts-list").cover().scroll().solid().fill(t.case).pads(14.0, 24.0, 30.0, 24.0)
        .kid(row().min_h(44.0).gap(8.0).kid(col().grow(1.0).kid(line("Parts list", size(20.0).weight(600), t.ink)).kid(para(format!("{}, {} different, {} together", count(all, "part", "parts"), l.len(), if l.iter().any(|q| q.open) { format!("{} without those that have no material", grams(sum)) } else { grams(sum) }), body(), t.ink2)))
            .kid(btn(t, Some("export"), "Save as a table", Look::Plain, act(|a| a.save_list())).tip("Save as a table", "", "A CSV file that every spreadsheet opens")).kid(ib(t, "close", false, act(|a| a.show_list(false))).tip("Close", "Esc", "")))
        .kid(row().min_h(30.0).margin(10.0, 0.0, 0.0, 0.0).pad(8.0, 0.0).gap(12.0).kid(top("", 24.0)).kid(line("Part", small(), t.ink3).grow(1.0)).maybe((!slim).then(|| row().w(140.0).shrink(1.0).kid(line("Material", small(), t.ink3)))).kid(top("Count", 52.0)).kid(top("One", 76.0)).kid(top("All", 76.0)));
    let cut = a.asm().and_then(|q| super::flat::list(v, q));
    for (i, q) in l.into_iter().enumerate() {
        let (of, only) = (q.of, q.only);
        let g = |k: f64| q.grams.map_or(if q.open { "–" } else { "…" }.to_string(), |g| grams(g * k));
        e = e.kid(row().id(("list", i)).min_h(38.0).pad(8.0, 0.0).gap(12.0).round(R2).line_top(t.line2).hover(t.hover).cursor(Cursor::Hand).click(act(move |a| a.pick_all(of, only))).double(act(move |a| a.go(Some(of))))
            .kid(num((i + 1).to_string(), 24.0, t.ink3)).kid(row().grow(1.0).gap(8.0).kid(icon(a.sign_of(q.of), 18.0).ink(t.ink2)).kid(if slim { col().grow(1.0).shrink(1.0).pad(0.0, 4.0).kid(para(q.name.clone(), mid(), t.ink)).kid(para(q.material.clone(), small(), t.ink2)) } else { line(q.name.clone(), mid(), t.ink) })).maybe((!slim).then(|| row().w(140.0).shrink(1.0).kid(line(q.material.clone(), body(), t.ink2))))
            .kid(num(q.count.to_string(), 52.0, t.ink)).kid(num(g(1.0), 76.0, t.ink2)).kid(num(g(q.count as f64), 76.0, t.ink)).tip("Click shows where they are", "", "Double-click opens the part"));
    }
    e.maybe(cut)
}
impl App {
    /// Picks every component that shows this part.
    pub fn pick_all(&mut self, of: u32, only: Option<Body>) {
        let t = self.t;
        let Some(w) = self.work_mut() else { return };
        if let Some(a) = &mut w.asm { a.list = false; a.sel = a.doc.mech.components().iter().filter(|c| { let c = a.doc.comp(c.id); c.of == Of::Part(of) && c.only == only }).map(|c| super::On::Comp(c.id)).collect(); }
        w.paint_asm(t, false);
        self.dirty = true;
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_table_for_spreadsheets() {
        let l = [Told { of: 1, row: None, only: None, name: "Arm, long".into(), material: "Steel".into(), count: 2, grams: Some(12.5), open: false }, Told { of: 2, row: None, only: None, name: "Pin".into(), material: "Steel".into(), count: 1, grams: None, open: false }];
        assert_eq!(csv(&l), "No,Part,Count,Material,Mass of one (g),Mass of all (g)\n1,\"Arm, long\",2,Steel,12.50,25.00\n2,Pin,1,Steel,,\n");
    }
}
