//! The panel with the rules of a company, and what of them a drawing breaks.
use super::V;
use super::paper::{choices, write_in};
use super::right::title;
use crate::app::*;
use crate::company::called;
use crate::kit::*;
use crate::paper::On;
use crate::theme::*;
use app_paper::{Breach, Cell, Coat, General, Need, On as Where, Paper, Rules, Sheet, Sort, Stroke, Unit, scale_name};
use app_ui::el::{Put, Side, To, col, key, row, text};
use ecad_say::{Said, say};

/// `2:1, 1:5` and `0.5` as numbers.
fn scales(t: &str) -> Vec<f64> {
    let num = |t: &str| t.trim().replace(',', ".").parse::<f64>().ok().filter(|v| *v > 0.0 && v.is_finite());
    t.split([',', ';', ' ']).filter(|w| !w.is_empty()).filter_map(|w| match w.split_once([':', '/']) { Some((a, b)) => Some(num(a)? / num(b)?), None => num(w) }).collect()
}
fn words(t: &str) -> Vec<String> { t.split([',', ';']).map(str::trim).filter(|w| !w.is_empty()).map(String::from).collect() }
/// A switch for one of several things that may be used.
fn pick(t: T, name: impl ecad_say::Say, on: bool, does: Act) -> El { let e = chip(t, None, name, does); if on { e.fill(t.blue_soft).ink(t.blue_ink) } else { e } }
fn turn<K: PartialEq>(l: &mut Vec<K>, k: K) { if let Some(i) = l.iter().position(|x| *x == k) { l.remove(i); } else { l.push(k); } }

/// What breaks a rule, for the list of checks.
pub fn breaches(v: &V<'_>, s: &Sheet) -> El {
    let (a, t) = (v.a, v.t);
    let (Some(p), Some(r)) = (a.paper(), s.rules.as_ref()) else { return row() };
    let Some(l) = &p.breaches else { return row() };
    let mut e = col().id("breaches");
    for (i, b) in l.iter().enumerate().take(8) {
        let show = |on: On| link(t, say!("Show"), act(move |a| a.paper_select(Some(on))));
        let more = if b.fix.is_some() { let b: Breach = b.clone(); Some(link(t, say!("Mend"), act(move |a| a.paper_mend(Some(b.clone())))).id(("mend", i))) } else { match b.on { Where::Size(q) => Some(show(On::Size(q))), Where::View(q) => Some(show(On::View(q))), Where::Field(f) => Some(show(On::Cell(f))), Where::Sheet => None } };
        let why = match &b.fix { Some(f) => b.why.clone().then(say!("Mend: {}.", f.name()), " "), None => b.why.clone() };
        e = e.kid(check(t, Mood::Warn, b.what.clone(), more)).kid(para(why, small(), t.ink3).margin(0.0, 0.0, 6.0, 26.0));
    }
    if l.len() > 8 { e = e.kid(para(say!("And {} more", l.len() - 8), small(), t.ink3).margin(0.0, 0.0, 6.0, 26.0)); }
    for (i, n) in &p.broken { let i = *i; e = e.kid(check(t, Mood::Warn, say!("Sheet {} breaks {}", i + 1, say!("{n} rule|{n} rules", n = *n)), Some(link(t, say!("Show"), act(move |a| a.paper_go(i)))))); }
    if l.iter().filter(|b| b.fix.is_some()).count() + p.broken.len() > 1 { e = e.kid(btn(t, Some("check"), say!("Mend all of them"), Look::Plain, act(|a| a.paper_mend(None))).id("mend-all").margin(4.0, 0.0, 4.0, 0.0)); }
    if l.is_empty() && p.broken.is_empty() { e = e.kid(check(t, Mood::Good, say!("It keeps the rules of the company"), Some(link(t, say!("Show"), act(|a| a.paper_select(Some(On::Rules))))))); }
    let _ = r;
    e
}

/// What a company wants to see on all of its drawings.
pub fn rules_panel(v: &V<'_>, s: &Sheet) -> Vec<El> {
    let (a, t) = (v.a, v.t);
    let head_of = |l: Vec<El>| { let mut o = vec![title(t, None, say!("Company rules"), Some(para(say!("What every drawing of your company has to keep to"), body(), t.ink2)))]; o.extend(l); o };
    let kept = a.rules_all();
    let take = (!kept.is_empty()).then(|| { let name = s.rules.as_ref().map_or_else(|| say!("None"), |r| called(r)); col().kid(label(t, say!("Rules"))).kid(select(t, "rules-pick", None, &name, 32.0, |a, k| a.rules_menu(k))) });
    let open = || btn(t, Some("import"), say!("Open a file"), Look::Plain, act(|a| crate::dialog::rules(a, |a, p| a.rules_open(p)))).id("rules-open").tip(say!("Open a file"), "", say!("Rules that somebody saved here, or wrote by hand"));
    let Some(r) = s.rules.as_deref() else {
        return head_of(vec![section(t, true).maybe(take)
            .kid(para(say!("Say once which paper, scales, tolerances and materials are used, which fields have to be filled in, and how the layers of a DXF are called. Each drawing then tells what breaks a rule, and mends what it can with one click."), body(), t.ink2).margin(6.0, 0.0, 10.0, 0.0))
            .kid(btn(t, Some("plus"), say!("Begin with this drawing"), Look::Main, act(|a| a.rules_begin())).id("rules-begin")).kid(para(say!("What this drawing does already becomes the rules. You change them after that."), small(), t.ink3).margin(6.0, 0.0, 10.0, 0.0)).kid(open())]);
    };
    let mut e = section(t, true).maybe(take).kid(label(t, say!("Name"))).kid(write_in(t, "rules-name", &r.name, say!("The name of your company"), Put::Start, |a, x| a.rules_set(|r| r.name = x.trim().into())));
    e = e.kid(switch(t, say!("Use them for new drawings"), a.rules_kept(), act(|a| a.rules_always())).id("rules-always"))
        .kid(para(if a.rules_kept() { say!("New drawings begin with them and keep them from the start. Older drawings keep their own.") } else { say!("They belong to this drawing alone so far, and go with its file.") }, small(), t.ink3));
    for f in r.faults() { e = e.kid(note(t, Mood::Warn, f, vec![]).margin(8.0, 0.0, 0.0, 0.0)); }
    let any = say!("Any");
    let papers = |l: [Paper; 5]| row().wrap().gap(5.0).margin(0.0, 0.0, 5.0, 0.0).kids(l.into_iter().map(|p| pick(t, Said::same(p.name()), r.papers.contains(&p), act(move |a| a.rules_set(|r| turn(&mut r.papers, p)))).id(("rules-paper", p.name()))));
    let free = |on: bool| if on { say!("Nothing chosen: everything is allowed.") } else { Said::default() };
    let hint = |on: bool| on.then(|| para(free(true), small(), t.ink3).margin(0.0, 0.0, 4.0, 0.0));
    let shape = section(t, false).kid(head(t, say!("Sheet")))
        .kid(label(t, say!("Paper"))).kid(papers(Paper::ISO)).kid(papers(Paper::ANSI)).maybe(hint(r.papers.is_empty()))
        .kid(label(t, say!("Scales"))).kid(write_in(t, "rules-scales", &r.scales.iter().map(|s| scale_name(*s)).collect::<Vec<_>>().join(", "), &any, Put::Start, |a, x| a.rules_set(|r| r.scales = scales(&x))))
        .kid(label(t, say!("Sizes"))).kid(choices(t, "rules-unit", &[(None, any.clone()), (Some(Unit::Mm), say!("Millimetres")), (Some(Unit::Inch), say!("Inches"))], r.unit, |a, u| a.rules_set(|r| r.unit = u)))
        .kid(label(t, say!("Projection"))).kid(choices(t, "rules-angle", &[(None, any.clone()), (Some(false), say!("First angle")), (Some(true), say!("Third angle"))], r.third, |a, u| a.rules_set(|r| r.third = u)));
    // in hundredths, so that they can be compared
    let hundred = |v: Option<f64>| v.map(|v| (v * 100.0).round() as u32);
    let ink = section(t, false).kid(head(t, say!("Lines and letters")))
        .kid(label(t, say!("Visible lines, mm"))).kid(choices(t, "rules-pen", &[(None, any.clone()), (Some(25), Said::same("0.25")), (Some(35), Said::same("0.35")), (Some(50), Said::same("0.5")), (Some(70), Said::same("0.7"))], hundred(r.pen), |a, u: Option<u32>| a.rules_set(|r| r.pen = u.map(|u| f64::from(u) / 100.0))))
        .kid(label(t, say!("Letters at least, mm"))).kid(choices(t, "rules-letters", &[(None, any.clone()), (Some(250), Said::same("2.5")), (Some(350), Said::same("3.5")), (Some(500), Said::same("5"))], hundred(r.letters), |a, u: Option<u32>| a.rules_set(|r| r.letters = u.map(|u| f64::from(u) / 100.0))))
        .kid(para(say!("Letters of sizes are seven times as high as visible lines are thick, as ISO 3098 has it."), small(), t.ink3).margin(6.0, 0.0, 0.0, 0.0));
    let exact = section(t, false).kid(head(t, say!("Tolerances")))
        .kid(label(t, say!("General tolerances"))).kid(row().wrap().gap(5.0).kids(General::ALL.into_iter().map(|g| pick(t, Said::name(format!("ISO 2768-{}", g.letter())), r.general.contains(&g), act(move |a| a.rules_set(|r| turn(&mut r.general, g)))).id(("rules-general", g.letter()))))).maybe(hint(r.general.is_empty()))
        .kid(label(t, say!("Never closer than, mm"))).kid(write_in(t, "rules-finest", &r.finest.map_or(String::new(), |f| fmt(f, 4)), &any, Put::Start, |a, x| a.rules_set(|r| r.finest = x.trim().replace(',', ".").parse().ok().filter(|v: &f64| *v > 0.0 && v.is_finite()))))
        .kid(label(t, say!("Fits"))).kid(write_in(t, "rules-fits", &r.fits.join(", "), "H7, g6", Put::Start, |a, x| a.rules_set(|r| r.fits = words(&x)))).kid(para(say!("With commas between them. Empty: all are allowed."), small(), t.ink3).margin(6.0, 0.0, 0.0, 0.0));
    let text_or = |x: String| Some(x.trim().to_string()).filter(|x| !x.is_empty());
    let own: Vec<String> = r.need.iter().filter_map(|n| if let Need::Own(n) = n { Some(n.clone()) } else { None }).collect();
    let block = section(t, false).kid(head(t, say!("Title block")))
        .kid(label(t, say!("Has to be filled in"))).kid(row().wrap().gap(5.0).kids(Need::CELLS.into_iter().map(|c: Cell| pick(t, Said::known(c.label(false)), r.need.contains(&Need::Cell(c)), act(move |a| a.rules_set(|r| turn(&mut r.need, Need::Cell(c))))).id(("rules-need", c.label(false))))))
        .kid(label(t, say!("Fields of your own"))).kid(write_in(t, "rules-own", &own.join(", "), say!("Checked by, Customer"), Put::Start, |a, x| a.rules_set(|r| { r.need.retain(|n| matches!(n, Need::Cell(_))); r.need.extend(words(&x).into_iter().map(Need::Own)); }))).kid(para(say!("They get a place in the title block and have to be filled in."), small(), t.ink3).margin(6.0, 0.0, 0.0, 0.0))
        .kid(label(t, say!("Drawing number"))).kid(write_in(t, "rules-number", r.number.as_deref().unwrap_or(""), "AB-####", Put::Start, move |a, x| a.rules_set(|r| r.number = text_or(x)))).kid(para(say!("# is a figure, @ a letter, * anything. All else stands for itself."), small(), t.ink3).margin(6.0, 0.0, 0.0, 0.0))
        .kid(label(t, say!("Surfaces"))).kid(write_in(t, "rules-surfaces", r.surfaces.as_deref().unwrap_or(""), &any, Put::Start, move |a, x| a.rules_set(|r| r.surfaces = text_or(x))))
        .kid(label(t, say!("Edges"))).kid(write_in(t, "rules-edges", r.edges.as_deref().unwrap_or(""), &any, Put::Start, move |a, x| a.rules_set(|r| r.edges = text_or(x))));
    let mut stuff = section(t, false).kid(head(t, say!("Materials that may be used")));
    for (i, m) in r.materials.iter().enumerate() { stuff = stuff.kid(row().min_h(30.0).gap(8.0).kid(text(Said::name(m.clone()), body()).shrink(1.0).grow(1.0)).kid(ib_small(t, "trash", false, act(move |a| a.rules_set(|r| if i < r.materials.len() { r.materials.remove(i); }))).id(("rules-less", i)).tip(say!("Take it off the list"), "", ""))); }
    let now = a.paper().and_then(|p| p.solids.as_ref()).map_or(String::new(), |all| s.cell(Cell::Material, all)).trim().to_string();
    let lacks = !now.is_empty() && !now.starts_with("See ") && !r.materials.contains(&now);
    stuff = stuff.maybe(hint(r.materials.is_empty())).kid(write_in(t, ("rules-more", r.materials.len()), "", say!("Write one more"), Put::Start, |a, x| a.rules_set(|r| for m in words(&x) { if !r.materials.contains(&m) { r.materials.push(m); } })))
        .maybe(lacks.then(|| { let m = now.clone(); btn(t, Some("plus"), say!("Allow {now}"), Look::Plain, act(move |a| a.rules_set(|r| r.materials.push(m.clone())))).id("rules-this").margin(6.0, 0.0, 0.0, 0.0) }));
    let mut layers = section(t, false).kid(head(t, say!("Layers of a DXF"))).kid(para(say!("The name, and the number of the colour in AutoCAD."), small(), t.ink3).margin(0.0, 0.0, 4.0, 0.0));
    for of in Sort::ALL {
        let c = r.coats.iter().find(|c| c.of == of).cloned().unwrap_or_else(|| r.coat(of));
        let set = move |a: &mut App, f: &dyn Fn(&mut Coat)| a.rules_set(|r| {
            let mut c = r.coats.iter().find(|c| c.of == of).cloned().unwrap_or_else(|| r.coat(of));
            f(&mut c);
            r.coats.retain(|c| c.of != of);
            // what is as usual need not be said
            if c != Rules::default().coat(of) { r.coats.push(c); r.coats.sort_by_key(|c| c.of); }
        });
        layers = layers.kid(label(t, Said::known(of.name()))).kid(row().gap(5.0)
            .kid(write_in(t, ("layer", of.plain()), &c.name, of.plain(), Put::Start, move |a, x| { let x = if x.trim().is_empty() { of.plain().to_string() } else { x.trim().to_string() }; set(a, &|c| c.name.clone_from(&x)); }).grow(1.0))
            .kid(write_in(t, ("layer-color", of.plain()), &c.color.to_string(), "7", Put::Center, move |a, x| if let Some(n) = x.trim().parse::<u8>().ok().filter(|n| *n > 0) { set(a, &|c| c.color = n); } else { a.tell(say!("Colours go from 1 to 255"), None); }).w(46.0).shrink(0.0))
            .kid(chip(t, None, Said::known(c.line.name()), act(move |a| a.open_menu(To::Key(key(("layer-line", of.plain()))), Side::Below, Stroke::ALL.into_iter().map(|l| entry(None, Said::known(l.name()), act(move |a| set(a, &|c| c.line = l))).on(l == c.line)).collect()))).id(("layer-line", of.plain())).w(74.0).shrink(0.0)));
    }
    let end = section(t, false).kid(row().gap(6.0).margin(8.0, 0.0, 0.0, 0.0).kid(open().even()).kid(btn(t, Some("export"), say!("Save a file"), Look::Plain, act(|a| { let n = a.rules_now().map(|r| ecad_say::plain!("{}.rules", crate::files::safe(called(r)))).unwrap_or_default(); crate::dialog::save(a, say!("Save the rules"), Said::name(n), (say!("Rules of a company"), "rules"), |a, p| a.rules_write(p)); })).id("rules-save").even().tip(say!("Save as a file"), "", say!("For your colleagues: they open it here"))))
        .kid(btn(t, Some("trash"), say!("Without rules"), Look::Plain, act(|a| a.rules_take(None))).id("rules-none").margin(8.0, 0.0, 0.0, 0.0));
    head_of(vec![e, shape, ink, exact, block, stuff, layers, end])
}

impl App {
    fn rules_menu(&mut self, k: u64) {
        let now = self.rules_now().map(|r| crate::files::safe(called(r)));
        let mut l = vec![entry(None, say!("None"), act(|a| a.rules_take(None))).on(now.is_none()), divider()];
        for n in self.rules_all() { let on = now.as_deref() == Some(&n[..]); let m = n.clone(); let e = entry(Some("check"), n.clone(), act(move |a| a.rules_take(Some(&m)))).on(on); l.push(if n == self.set.rules { e.hint(say!("New drawings begin with it")) } else { e }); }
        self.open_menu(To::Key(k), Side::Below, l);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scales_as_people_write_them() { assert_eq!(scales("2:1, 1:5;1:2.5 1:1"), [2.0, 0.2, 0.4, 1.0]); assert_eq!(scales("x, 1:0, 0:1, 5"), [5.0]); assert_eq!(words(" H7, g6 ;; "), ["H7", "g6"]); }
}
