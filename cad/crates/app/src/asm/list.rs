//! The parts list: how many of each part there are, what they are made of and what they weigh.
use ecad_say::{Said, say};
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
pub struct Told { pub of: u32, pub row: Option<usize>, pub only: Option<Body>, /** The mirrored one. */ pub flip: bool, pub name: Said, pub material: Said, pub count: usize, /** Of one, in grams. */ pub grams: Option<f64>, /** Something of it has no material yet, so nobody knows what it weighs. */ pub open: bool }

/// One body of a part that stands in the assembly. Copies of a part have the same `of` and `row`.
pub struct Placed { pub comp: CompId, pub of: u32, pub row: Option<usize>, /** Its own among all, for other programs. */ pub name: String, pub material: String, pub color: Option<[u8; 3]>, /** Faces that look different, and how many there are. */ pub faces: Vec<(usize, [u8; 3])>, pub count: usize, /** The same with everything one sees of it. */ pub look: app_doc::Wear, pub skins: Vec<(usize, app_doc::Wear)>, pub place: kern_math::Transform, /** As its part has it, not yet moved to the place. */ pub body: kern_occt::Body }

impl Asm {
    pub fn placed(&self) -> Vec<Placed> {
        let mut names = std::collections::HashSet::new();
        self.pieces.iter().filter(|p| !p.is().hide && !self.doc.hidden(p.comp)).map(|p| {
            let (f, c) = (p.is(), self.doc.comp(p.comp));
            let color = self.worn(p).0.map(app_doc::Wear::rgb);
            let own = self.name(p.comp).english().to_string();
            let base = if p.form.len() == 1 || c.only.is_some() { own } else if f.name.is_empty() { ecad_say::plain!("{own}, body {}", p.body + 1) } else { ecad_say::plain!("{own}, {}", f.name.english()) };
            // names that are alike would become one thing in other programs
            let name = (1..).map(|i| if i == 1 { base.clone() } else { ecad_say::plain!("{base} {i}") }).find(|n| names.insert(n.clone())).unwrap_or_default();
            let (of, row) = match c.of { Of::Part(i) => (i, c.row), _ => (0, None) };
            Placed { comp: p.comp, of, row, name, material: f.material.clone(), color, faces: crate::export::painted(&f.faces), count: f.shown.solid.faces.len(), look: self.seen_as(p), skins: f.faces.iter().map(|(f, w)| (*f as usize, *w)).collect(), place: p.local.then(&self.doc.mech.world(p.comp).transform()), body: f.shown.solid.body.clone() }
        }).collect()
    }
}

impl App {
    /// Every part of the open assembly once, with how often it is in it. `asm_lines` keeps it.
    pub(super) fn count_lines(&self) -> Vec<Line> {
        let Some(a) = self.asm() else { return vec![] };
        // only assemblies are looked into, so nothing else has to be copied
        let any = a.doc.comps.values().any(|c| matches!(c.of, Of::Assembly(_)));
        let nested: Vec<app_doc::file::Item> = self.works.iter().filter(|_| any).filter_map(|w| Some(app_doc::file::Item { id: w.id, what: app_doc::file::What::Assembly(w.asm.as_ref()?.doc.clone()) })).collect();
        let mut out: Vec<Line> = vec![];
        // the other hand of a part that is its own mirror image is the same part
        let mut all = a.doc.parts(&nested);
        if !all.iter().any(|l| l.flip) { return all; }
        for mut l in all.drain(..) {
            l.flip &= self.shapes.done.get(&(l.of, l.row, true)).is_none_or(|s| s.turn(l.only).is_none());
            match out.iter_mut().find(|o| (o.of, o.row, o.only, o.flip) == (l.of, l.row, l.only, l.flip)) { Some(o) => o.count += l.count, None => out.push(l) }
        }
        out
    }
    /// Every body of the open assembly where it stands, for files and drawings. What is hidden is left out.
    pub fn placed_parts(&self) -> Vec<Placed> { self.asm().map_or(vec![], Asm::placed) }
    pub fn parts_told(&self) -> Vec<Told> {
        let mut l: Vec<Told> = self.asm_lines().iter().cloned().filter_map(|l| {
            let w = self.works.iter().find(|w| w.id == l.of)?;
            let shape = self.shapes.done.get(&(l.of, l.row, false)).or_else(|| self.shapes.done.get(&(l.of, l.row, true)));
            let own: Vec<&super::Form> = shape.map_or(vec![], |s| s.forms.iter().filter(|f| l.only.is_none_or(|o| o == f.shown.solid.id)).collect());
            let open = own.iter().any(|f| f.open());
            let mut kinds: Vec<Said> = own.iter().map(|f| { let m = material(&f.material); Said::join([crate::stock::called(m), m.finish(f.wear).unwrap_or_default()], ", ") }).collect();
            kinds.sort_unstable();
            kinds.dedup();
            let kind = match &kinds[..] { [] => crate::stock::called(material(l.row.and_then(|r| w.part.place_of(r)).map_or(&w.part.material, |i| w.part.stuff_in(i)))), [one] => one.clone(), _ => say!("Several") };
            let size = l.row.and_then(|r| w.part.size_no(r)).map_or(Said::default(), |v| Said::name(v.name.clone()));
            let name = l.only.map_or_else(|| Said::name(w.part.name.clone()), |o| { let n = w.body_name(o); let one = if l.count > 1 { app_film::same::one_of_many(n.english()) } else { plain_name(n.english()) }; if n == *one { n } else { Said::name(one.to_string()) } });
            let hand = if l.flip { say!("mirrored") } else { Said::default() };
            Some(Told { of: l.of, row: l.row, only: l.only, flip: l.flip, name: Said::join([name, size, hand], ", "), material: kind, count: l.count, grams: shape.map(|_| own.iter().map(|f| f.grams).sum()).filter(|_| !open), open })
        }).collect();
        l.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.name.english().to_lowercase().cmp(&b.name.english().to_lowercase())));
        l
    }
    pub fn show_list(&mut self, on: bool) { self.close_howto(); self.close_stack(); self.close_trial(); self.asm_halt(); if let Some(a) = self.asm_mut() { a.list = on; a.joining = None; } self.dirty = true; }
    pub fn save_list(&mut self) {
        let text = csv(&self.parts_told());
        let name = ecad_say::plain!("{} parts.csv", crate::files::safe(self.work().map_or(String::new(), |w| w.part.name.clone())));
        crate::dialog::save(self, say!("Save the parts list"), Said::name(name), (say!("Table"), "csv"), move |a, p| match app_doc::file::replace(&p, text.as_bytes()) { Ok(()) => { let q = p.clone(); a.tell(&say!("Saved in {}", crate::files::short(&p)), Some((say!("Show it"), act(move |a| a.show_file(&q))))); } Err(e) => a.tell(&say!("It could not be saved: {e}"), None) });
    }
}
/// The list as a table that every spreadsheet opens.
pub fn csv(l: &[Told]) -> String {
    let q = |s: &str| if s.contains([',', '"', '\n']) { ecad_say::plain!("\"{}\"", s.replace('"', "\"\"")) } else { s.to_string() };
    let g = |g: Option<f64>| g.map_or(String::new(), |g| ecad_say::plain!("{g:.2}"));
    let mut out = String::from(ecad_say::code("No,Part,Count,Material,Mass of one (g),Mass of all (g)\n"));
    for (i, t) in l.iter().enumerate() { out += &ecad_say::plain!("{},{},{},{},{},{}\n", i + 1, q(t.name.english()), t.count, q(t.material.english()), g(t.grams), g(t.grams.map(|g| g * t.count as f64))); }
    out
}

pub fn page(v: &mut V<'_>) -> El {
    let (a, t) = (v.a, v.t);
    let l = a.parts_told();
    // in a small window the material stands under the name
    let slim = a.stage().w < 640.0;
    let (all, sum) = (l.iter().map(|l| l.count).sum::<usize>(), l.iter().map(|l| l.grams.unwrap_or(0.0) * l.count as f64).sum::<f64>());
    let num = |s: Said, w: f32, c| row().w(w).shrink(0.0).justify(Put::End).kid(text(s, body().even()).ink(c));
    let top = |s: Said, w: f32| row().w(w).shrink(0.0).justify(Put::End).kid(line(s, small(), t.ink3));
    let mut e = col().id("parts-list").cover().scroll().solid().fill(t.case).pads(14.0, 24.0, 30.0, 24.0)
        .kid(row().min_h(44.0).gap(8.0).kid(col().grow(1.0).kid(line(say!("Parts list"), size(20.0).weight(600), t.ink)).kid(para(if l.iter().any(|q| q.open) { say!("{n} part, {} different, {} together without those that have no material|{n} parts, {} different, {} together without those that have no material", l.len(), grams(sum), n = all) } else { say!("{n} part, {} different, {} together|{n} parts, {} different, {} together", l.len(), grams(sum), n = all) }, body(), t.ink2)))
            .kid(btn(t, Some("export"), say!("Save as a table"), Look::Plain, act(|a| a.save_list())).tip(say!("Save as a table"), "", say!("A CSV file that every spreadsheet opens"))).kid(ib(t, "close", false, act(|a| a.show_list(false))).tip(say!("Close"), "Esc", "")))
        .kid(row().min_h(30.0).margin(10.0, 0.0, 0.0, 0.0).pad(8.0, 0.0).gap(12.0).kid(top(Said::default(), 24.0)).kid(line(say!("Part"), small(), t.ink3).grow(1.0)).maybe((!slim).then(|| row().w(140.0).shrink(1.0).kid(line(say!("Material"), small(), t.ink3)))).kid(top(say!("Count"), 52.0)).kid(top(say!("One"), 76.0)).kid(top(say!("All"), 76.0)));
    let cut = a.asm().and_then(|q| super::flat::list(v, q));
    for (i, q) in l.into_iter().enumerate() {
        let (of, only, flip) = (q.of, q.only, q.flip);
        let g = |k: f64| q.grams.map_or(Said::same(if q.open { "–" } else { "…" }), |g| grams(g * k));
        e = e.kid(row().id(("list", i)).min_h(38.0).pad(8.0, 0.0).gap(12.0).round(R2).line_top(t.line2).hover(t.hover).cursor(Cursor::Hand).click(act(move |a| a.pick_all(of, only, flip))).double(act(move |a| a.go(Some(of))))
            .kid(num(Said::measure((i + 1).to_string()), 24.0, t.ink3)).kid(row().grow(1.0).gap(8.0).kid(icon(a.sign_of(q.of), 18.0).ink(t.ink2)).kid(if slim { col().grow(1.0).shrink(1.0).pad(0.0, 4.0).kid(para(q.name.clone(), mid(), t.ink)).kid(para(q.material.clone(), small(), t.ink2)) } else { line(q.name.clone(), mid(), t.ink) })).maybe((!slim).then(|| row().w(140.0).shrink(1.0).kid(line(q.material.clone(), body(), t.ink2))))
            .kid(num(Said::measure(q.count.to_string()), 52.0, t.ink)).kid(num(g(1.0), 76.0, t.ink2)).kid(num(g(q.count as f64), 76.0, t.ink)).tip(say!("Click shows where they are"), "", say!("Double-click opens the part")));
    }
    e.maybe(cut)
}
impl App {
    /// Picks every component that shows this part.
    pub fn pick_all(&mut self, of: u32, only: Option<Body>, flip: bool) {
        let hand = |a: &Self, c: &app_doc::assembly::Comp| c.flip && a.shapes.done.get(&(of, c.row, true)).is_none_or(|s| s.turn(only).is_none());
        let all: Vec<super::On> = self.asm().map_or(vec![], |a| a.doc.mech.components().iter().filter(|c| { let c = a.doc.comp(c.id); c.of == Of::Part(of) && c.only == only && hand(self, &c) == flip }).map(|c| super::On::Comp(c.id)).collect());
        let t = self.t;
        let Some(w) = self.work_mut() else { return };
        if let Some(a) = &mut w.asm { a.list = false; a.sel = all; }
        w.paint_asm(t, false);
        self.dirty = true;
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_table_for_spreadsheets() {
        let l = [Told { of: 1, row: None, only: None, flip: false, name: "Arm, long".into(), material: "Steel".into(), count: 2, grams: Some(12.5), open: false }, Told { of: 2, row: None, only: None, flip: false, name: "Pin".into(), material: "Steel".into(), count: 1, grams: None, open: false }];
        assert_eq!(csv(&l), "No,Part,Count,Material,Mass of one (g),Mass of all (g)\n1,\"Arm, long\",2,Steel,12.50,25.00\n2,Pin,1,Steel,,\n");
    }
}
