//! Single changes: one thing of a version as it is in another one, with everything it needs.
use crate::compare::{At, is_same_step, sheets_paired};
use crate::merge::align_steps;
use crate::words::cited;
use app_doc::names::Body;
use app_doc::sums::names_in;
use app_doc::{Item, Part, Project, What};
use ecad_say::{Said, say};
use std::collections::BTreeSet;
use std::sync::Arc;

/// What came along or went along with it, in words. Empty: nothing else changed.
pub type Also = Vec<Said>;

/// `mine` with one thing as `other` has it. Where `other` has none, it is taken out.
pub fn take(mine: &Project, other: &Project, item: u32, at: &At) -> Result<(Project, Also), Said> {
    let (mut out, mut also) = (mine.clone(), vec![]);
    if *at == At::Project { out.name = other.name.clone(); return Ok((out, also)); }
    if *at == At::Item && (mine.item(item).is_none() || other.item(item).is_none()) { whole(&mut out, other, item, &mut also)?; return Ok((out, also)); }
    let gone = || say!("This is not there any more");
    let (i, o) = (out.item_mut(item).ok_or_else(gone)?, other.item(item).ok_or_else(gone)?);
    match (&mut i.what, &o.what) {
        (What::Part(p), What::Part(o)) => part(p, o, at, &mut also)?,
        (What::Assembly(a), What::Assembly(o)) => { *a = assembly(a, o, at)?; for id in a.uses() { if out.item(id).is_none() && let Some(i) = other.item(id) { also.push(say!("{} came along", cited(i.name()))); out.items.push(i.clone()); } } if let At::Gears(k) = at { crate::gears::teeth(&mut out, other, item, *k); } }
        _ => return Err(say!("One of them is a part and the other one an assembly")),
    }
    Project::read(&out.write()).map_err(|e| say!("It does not fit in here: {e}"))?;
    Ok((out, also))
}

fn whole(out: &mut Project, other: &Project, item: u32, also: &mut Also) -> Result<(), Said> {
    match other.item(item) {
        Some(i) => {
            out.items.push(i.clone());
            out.last = out.last.max(item);
            let mut left: Vec<u32> = i.assembly().map(|a| a.uses().into_iter().collect()).unwrap_or_default();
            while let Some(n) = left.pop() { if out.item(n).is_none() && let Some(i) = other.item(n) { also.push(say!("{} came along", cited(i.name()))); left.extend(i.assembly().map(|a| a.uses()).unwrap_or_default()); out.items.push(i.clone()); } }
            out.items.sort_by_key(|i| other.items.iter().position(|o| o.id == i.id).unwrap_or(usize::MAX));
        }
        None => {
            if let Some(a) = out.items.iter().filter_map(Item::assembly).find(|a| a.uses().contains(&item)) { return Err(say!("{} still shows it", cited(&a.name))); }
            out.items.retain(|i| i.id != item);
        }
    }
    Ok(())
}

/// The parameters that something needs, as the other one has them.
fn names(p: &mut Part, o: &Part, need: BTreeSet<String>, also: &mut Also) {
    let mut left: Vec<String> = need.into_iter().collect();
    while let Some(n) = left.pop() {
        if p.values().get(&n).is_some() { continue; }
        let Some(q) = o.params.iter().find(|q| q.id == n).cloned().or_else(|| Some(app_doc::Param { id: n.clone(), v: o.values().get(&n)?.into(), ..Default::default() })) else { continue };
        left.extend(names_in(&q.v.0));
        also.push(say!("Parameter {n} came along"));
        p.params.push(q);
    }
}
fn names_of(s: &app_doc::Step) -> BTreeSet<String> {
    let mut n = s.sum_names();
    n.extend(s.texts().flat_map(app_doc::braces::names));
    if let Some(k) = s.sketch() { n.extend(k.constraints().iter().filter_map(|c| c.text.as_deref()).flat_map(names_in)); }
    n
}

fn part(p: &mut Part, o: &Part, at: &At, also: &mut Also) -> Result<(), Said> {
    match at {
        At::Item => { if p.name != o.name { p.name = o.name.clone(); } else { let n = |i: &str| o.params.iter().position(|q| q.id == i).unwrap_or(usize::MAX); p.params.sort_by_key(|q| n(&q.id)); } }
        At::Material => p.material = o.material.clone(),
        At::Param(id) => match o.params.iter().find(|q| q.id == *id) {
            Some(q) => { names(p, o, names_in(&q.v.0), also); match p.params.iter_mut().find(|x| x.id == *id) { Some(x) => *x = q.clone(), None => p.params.push(q.clone()) } for v in &o.variants { if let (Some(n), Some(m)) = (v.v.get(id), p.variants.iter_mut().find(|m| m.name == v.name)) { m.v.insert(id.clone(), n.clone()); } } }
            None => match crate::compare::renames(o, p).into_iter().find(|r| r.1 == *id) { Some((was, _)) => p.rename_param(id, &was)?, None => p.remove_param(id)? },
        },
        At::Variant(n) => { match (p.variants.iter().position(|v| v.name == *n), o.variants.iter().find(|v| v.name == *n)) {
            (_, Some(_)) => if let Some(k) = o.variants.iter().position(|v| v.name == *n) { crate::team::take_row(p, o, k); },
            (Some(i), None) => p.remove_variant(i),
            _ => {}
        } if let Some(v) = o.variants.iter().find(|v| v.name == *n) { let need = v.v.iter().flat_map(|(k, n)| { let mut s = names_in(&n.0); s.insert(k.clone()); s }).collect(); names(p, o, need, also); } }
        At::Shown => { let want = o.variant.and_then(|i| o.variants.get(i)).map(|v| v.name.clone()); if let Some(i) = want.and_then(|w| p.variants.iter().position(|v| v.name == w)) { p.set_variant(i); } }
        At::Step(id) => step(p, o, *id, also)?,
        At::Body(b) => if p.step(b.step).is_some() { p.set_look(*b, o.look(*b)); },
        At::Face(f) => if p.step(f.step).is_some() { p.set_face(*f, o.faces.get(f).copied()); },
        At::Trial => p.trial = o.trial.clone(), At::Print => p.print = o.print.clone(), At::Mill => p.mill = o.mill.clone(), At::Brake => p.brake = o.brake.clone(), At::Cloth => p.cloth = o.cloth.clone(), At::Picture => p.pic = o.pic.clone(),
        At::Chart(k) => match (p.charts.iter().position(|c| c.key() == *k), o.charts.iter().position(|c| c.key() == *k)) {
            (Some(i), Some(n)) => p.charts[i] = o.charts[n].clone(),
            // behind the one it follows there
            (None, Some(n)) => { let i = (0..n).rev().find_map(|n| p.charts.iter().position(|c| c.key() == o.charts[n].key())).map_or(0, |i| i + 1); p.charts.insert(i, o.charts[n].clone()); }
            (Some(i), None) => { p.charts.remove(i); }
            _ => {}
        },
        At::Note(k) => crate::team::take_note(&mut p.remarks, &o.remarks, k),
        At::Sheet(k) => sheet(&mut p.sheets, &o.sheets, *k),
        _ => return Err(say!("This is not part of a part")),
    }
    Ok(())
}
/// `k` counts in the newer one of the two, where the sheet is, or in the other one if it is gone there.
fn sheet(p: &mut Vec<Arc<app_paper::Sheet>>, o: &[Arc<app_paper::Sheet>], k: usize) {
    let pairs = sheets_paired(p, o);
    match pairs.get(k) { Some(Some(i)) if p[k] != o[*i] => p[k] = o[*i].clone(), Some(None) => { p.remove(k); } _ => if let Some(s) = o.get(k) && !pairs.contains(&Some(k)) { p.insert(k.min(p.len()), s.clone()); } }
}

fn step(p: &mut Part, o: &Part, id: u32, also: &mut Also) -> Result<(), Said> {
    let all_shown = p.now >= p.steps.len();
    let Some(s) = o.step(id).filter(|s| p.step(id).is_none_or(|q| is_same_step(q, s)) || !p.steps.iter().any(|q| q.id == id)) else {
        // the other one does not have it
        let gone = p.remove(&[id]);
        if gone.more > 0 { also.push(say!("{n} step went along that builds on it|{n} steps went along that build on it", n = gone.more)); }
        return Ok(());
    };
    // numbers that stand for something else here
    let mut o2 = o.clone();
    let mine: Vec<(u32, std::mem::Discriminant<app_doc::Does>)> = p.steps.iter().map(|s| (s.id, std::mem::discriminant(&s.does))).collect();
    let clash = o.steps.iter().any(|s| mine.iter().any(|m| m.0 == s.id && m.1 != std::mem::discriminant(&s.does)));
    if clash { let q = p.clone(); align_steps(&|s| mine.contains(&(s.id, std::mem::discriminant(&s.does))), &q, &mut o2, &q.steps.iter().map(|s| s.id).collect()); }
    let o = &o2;
    let mut need = vec![o.step(id).unwrap_or(s).clone()];
    // what it stands on, as far as it is missing
    let mut i = 0;
    while i < need.len() { for u in need[i].uses() { if p.step(u).is_none() && !need.iter().any(|n| n.id == u) && let Some(s) = o.step(u) { need.push(s.clone()); } } i += 1; }
    need.sort_by_key(|s| o.index(s.id));
    for s in need {
        if s.id != id { also.push(say!("{} came along", cited(&s.name))); }
        names(p, o, names_of(&s), also);
        let order: Vec<u32> = o.steps.iter().map(|s| s.id).collect();
        let here: Vec<u32> = p.steps.iter().map(|s| s.id).collect();
        let k = o.index(s.id).unwrap_or(0);
        let was = p.index(s.id);
        // it stays where it is unless it stands elsewhere in the other one
        let common = |l: &[u32], m: &[u32]| l.iter().copied().filter(|i| m.contains(i)).collect::<Vec<_>>();
        let (x, y) = (common(&here, &order), common(&order, &here));
        let stays = was.is_some() && !crate::compare::out_of_order(&x, &y).contains(&s.id) && !crate::compare::out_of_order(&y, &x).contains(&s.id);
        let fresh = was.is_none();
        if stays { if let Some(i) = was { p.steps[i] = s.clone(); } } else {
            p.steps.retain(|q| q.id != s.id);
            let after = order[..k].iter().rev().find_map(|i| p.index(*i)).map_or(0, |i| i + 1);
            let least = s.uses().iter().filter_map(|u| p.index(*u)).max().map_or(0, |i| i + 1);
            p.steps.insert(after.max(least).min(p.steps.len()), s.clone());
        }
        p.last = p.last.max(s.id);
        if fresh { for (b, l) in &o.bodies { if b.step == s.id { p.bodies.insert(Body { ..*b }, l.clone()); } } for (f, w) in &o.faces { if f.step == s.id { p.faces.insert(*f, *w); } } }
    }
    // nothing may stand before what it needs
    let ids: Vec<u32> = p.steps.iter().map(|s| s.id).collect();
    if p.steps.iter().enumerate().any(|(i, s)| s.uses().iter().any(|u| !ids[..i].contains(u))) { return Err(say!("Steps that are here now need it the way it is")); }
    if all_shown { p.now = p.steps.len(); }
    Ok(())
}

/// Assemblies come together by the same way as the changes of two people: everything but this one thing is as it was.
fn assembly(a: &app_doc::Assembly, o: &app_doc::Assembly, at: &At) -> Result<app_doc::Assembly, Said> {
    use crate::team::settled;
    let had = a.setups.len();
    use crate::rows::{JOINTS, Rows, three};
    let (a, o) = { let many = !a.setups.is_empty() || !o.setups.is_empty(); let (x, mut y) = (if many { settled(a) } else { a.clone() }, if many { settled(o) } else { o.clone() }); if *at != At::Shown && let Some(s) = x.setup && y.setups.iter().any(|q| q.id == s) { y.use_setup(s); } (x, y) };
    let (plain, a, o) = (had == 0, &a, &o);
    let mut out = a.clone();
    let lines = |kind: usize, n: u32| -> Result<app_joint::Assembly, Said> {
        let (x, y) = (Rows::read(&a.mech.to_text(), &JOINTS), Rows::read(&o.mech.to_text(), &JOINTS));
        let mut z = x.clone();
        z.last = x.last.max(y.last);
        match y.of.get(&(kind, n)) { Some(l) => { z.of.insert((kind, n), l.clone()); } None => { z.of.remove(&(kind, n)); if kind == 0 { let gone: Vec<(usize, u32)> = a.mech.joints().iter().filter(|j| j.a.on.number() == n || j.b.on.number() == n).map(|j| (1, j.id.number())).collect(); for g in gone { z.of.remove(&g); } } } }
        // what it holds on to comes along
        let mut with = z.clone();
        loop { let (text, hits) = three(&x, &with, &y, &JOINTS, false); let need: Vec<_> = hits.iter().filter(|h| h.needed).filter_map(|h| h.thing).collect(); let _ = text; if need.is_empty() { break; } let mut more = false; for (c, n) in need { let k = (JOINTS.letters.find(c).unwrap_or(0), n); if let Some(l) = y.of.get(&k) && !with.of.contains_key(&k) { with.of.insert(k, l.clone()); more = true; } } if !more { break; } }
        app_joint::Assembly::from_text(&three(&with, &with, &with, &JOINTS, false).0).map_err(|e| e.why)
    };
    macro_rules! one { ($f:ident, $k:expr) => { match o.$f.get(&$k) { Some(v) => { out.$f.insert($k, v.clone()); } None => { out.$f.remove(&$k); } } } }
    match at {
        At::Item => { if a.name != o.name { out.name = o.name.clone(); } else { let n = |x: &str| o.poses.iter().position(|p| p.name == x).unwrap_or(usize::MAX); out.poses.sort_by_key(|p| n(&p.name)); } }
        At::Comp(n) => { out.mech = lines(0, *n)?; one!(comps, *n); }
        At::Joint(n) => { out.mech = lines(1, *n)?; one!(grips, *n); }
        At::Link(n) => { out.mech = lines(2, *n)?; one!(drives, *n); }
        At::Gears(n) => out = crate::gears::take(&out, o, *n, &|a, at| assembly(a, o, at))?,
        At::Duty(n) => out = crate::duties::take(&out, o, *n, &|a, at| assembly(a, o, at))?,
        At::Cable(n) => one!(cables, *n),
        At::Pose(n) => match (out.poses.iter().position(|p| p.name == *n), o.poses.iter().find(|p| p.name == *n)) { (Some(i), Some(p)) => out.poses[i] = p.clone(), (None, Some(p)) => out.poses.push(p.clone()), (Some(i), None) => { out.poses.remove(i); } _ => {} },
        At::Meant => out.meant = o.meant.clone(), At::Runs => out.runs = o.runs.clone(), At::Robot => out.robot = o.robot.clone(), At::Stacks => out.stacks = o.stacks.clone(), At::Trial => out.trial = o.trial.clone(), At::HowTo => out.howto = o.howto.clone(), At::Picture => out.pic = o.pic.clone(),
        At::Note(k) => crate::team::take_note(&mut out.remarks, &o.remarks, k),
        At::Shown => if let Some(s) = o.setup { out.use_setup(s); },
        At::Setup(n) => {
            match o.setups.iter().find(|s| s.id == *n) {
                Some(s) => {
                    let mut s = s.clone();
                    // what the other one does not have is in it as it is here
                    for (c, q) in out.comps.iter().filter(|c| !o.comps.contains_key(c.0)) { if q.out { s.out.push(*c); } if let Some(r) = q.row { s.rows.insert(*c, r); } if let Some(v) = q.setup { s.of.insert(*c, v); } }
                    s.out.retain(|c| out.comps.contains_key(c)); s.out.sort_unstable();
                    s.rows.retain(|c, _| out.comps.contains_key(c));
                    s.of.retain(|c, _| out.comps.contains_key(c));
                    s.last = out.comps.keys().next_back().copied().unwrap_or(0);
                    match out.setups.iter().position(|q| q.id == *n) { Some(i) => out.setups[i] = s, None => out.setups.push(s) }
                    if out.setup == Some(*n) { out.use_setup(*n); }
                }
                None => out.remove_setup(*n),
            }
        }
        At::Many(n) => {
            let was = out.many(*n).cloned();
            match o.many(*n) {
                Some(q) => {
                    // what it repeats and its copies come along, with what they hold on to
                    let need: Vec<At> = q.of.iter().chain(q.made.iter().flat_map(|k| k.comps.values())).filter(|c| **c > 0).map(|c| At::Comp(*c)).chain(q.made.iter().flat_map(|k| k.joints.values().chain(k.holds.values())).filter(|j| **j > 0).map(|j| At::Joint(*j))).chain(q.made.iter().flat_map(|k| k.links.values().chain(k.steps.values())).filter(|l| **l > 0).map(|l| At::Link(*l))).collect();
                    for at in need {
                        let there = match at { At::Comp(c) => out.mech.component(app_joint::CompId::new(c)).is_some(), At::Joint(j) => out.mech.joint(app_joint::JointId::new(j)).is_some(), At::Link(l) => out.mech.link_of(app_joint::LinkId::new(l)).is_some(), _ => true };
                        if !there { out = assembly(&out, o, &at)?; }
                    }
                    if let Some(w) = &was { for (_, c) in w.copies() { if !o.comps.contains_key(&c.number()) { out.mech.remove(c); } } }
                    match out.manys.iter().position(|m| m.id == *n) { Some(i) => out.manys[i] = q.clone(), None => out.manys.push(q.clone()) }
                }
                None => { let keep = was.is_some_and(|w| w.copies().any(|c| o.comps.contains_key(&c.1.number()))); out.end_many(*n, keep); }
            }
        }
        At::Sheet(k) => sheet(&mut out.sheets, &o.sheets, *k),
        _ => return Err(say!("This is not part of an assembly")),
    }
    for c in out.mech.components() { let k = c.id.number(); if !out.comps.contains_key(&k) && let Some(v) = o.comps.get(&k) { out.comps.insert(k, v.clone()); } }
    for q in out.mech.joints() { let k = q.id.number(); if !out.grips.contains_key(&k) && let Some(v) = o.grips.get(&k) { out.grips.insert(k, v.clone()); } }
    out.sweep();
    if out.follow() { out.mech.solve(); }
    if !out.setups.is_empty() { out.keep_setup(); if plain && out.setups.len() == 1 { (out.setups, out.setup) = (vec![], None); } }
    Ok(out)
}
