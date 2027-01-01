//! A step that has no match here, as the exact piece that it added or took away. The steps before it stay alive, which they do
//! not when the whole solid takes their place.
use ecad_say::{plain, word};
use super::*;
use kern_script::kernel::{BoolOp, Ctx};

/// So much of a body has to be left. Otherwise the steps before it have nothing to do with it any more.
const REST: f64 = 1e-3;
/// So many pieces are no use to anyone.
const PIECES: usize = 100;
/// So many bodies in one step are held against each other.
const BODIES: usize = 24;
/// So much time is given to pieces of one part that come to nothing, and never more than two fifths of what the whole part has:
/// in an assembly there are many. After that the solids of the file have to do.
const LOST: Duration = Duration::from_secs(12);
/// With so many steps before it, all of which are lost with the piece, twice that. Then few are left, so it happens only once.
const MANY: usize = 12;
pub(super) const NOTE: &str = word!("What this step changed, as an exact piece from the file. It stays where it is when the steps before it change.");

type Shape = kern_occt::Body;
fn loud(s: impl FnOnce() -> String) { if std::env::var_os("EXCHANGE_LOUD").is_some() { eprintln!("{}", s()); } }
struct Change { part: Part, own: Vec<(Name, Shape)>, want: Vec<Shape>, name: String }
/// How two solids are compared, the best way first.
#[derive(Clone, Copy, Debug)]
enum By { Whole, /** Only where they differ. */ Places, /** Not compared: all goes where they differ, and what the file has there comes. */ Blocks }
/// What is done to bodies that belong together, one after the other.
enum Act { /** Several bodies become one. */ Merge, Cut(Vec<Shape>), Join(Vec<Shape>), /** Bodies of their own come out of it. */ Split(Vec<Shape>), /** Bodies that touch nothing that was there. */ New(Vec<Shape>), /** Bodies that are not there any more. */ Gone }

fn size(l: &[Shape]) -> f64 { l.iter().filter_map(|b| b.mass().ok()).map(|m| m.volume).sum() }
/// What `a` has and `b` has not.
fn beyond(cx: &Ctx, a: &[Shape], b: &[Shape]) -> Option<Vec<Shape>> {
    let tools: Vec<&Shape> = b.iter().collect();
    let mut out = vec![];
    for x in a { out.extend(kern_occt::Occt.boolean(cx, BoolOp::Difference, &[x], &tools).ok()?); }
    out.retain(|p| p.mass().is_ok_and(|m| m.volume > 1e-7));
    Some(out)
}
/// What goes and what comes. The volumes have to agree with that, because a cut can fail without a word.
fn differ(cx: &Ctx, own: &[Shape], want: &[Shape]) -> Option<(Vec<Shape>, Vec<Shape>)> {
    let (less, more) = beyond(cx, own, want).zip(beyond(cx, want, own))?;
    let (a, b) = (size(own), size(want));
    ((a - size(&less) + size(&more) - b).abs() <= 1e-4 * a.max(b)).then_some((less, more))
}
/// Whether two bodies have room in common.
fn meet(cx: &Ctx, a: &Shape, b: &Shape) -> bool {
    let (Ok(x), Ok(y)) = (a.bounds(), b.bounds()) else { return false };
    x.intersects(&y) && kern_occt::Occt.boolean(cx, BoolOp::Intersection, &[a], &[b]).is_ok_and(|c| size(&c) > 1e-6 * size(std::slice::from_ref(a)).min(size(std::slice::from_ref(b))))
}

impl Change {
    /// The bodies that hang together before and after the step, by their places in the two lists.
    fn groups(&self, cx: &Ctx) -> Vec<(Vec<usize>, Vec<usize>)> {
        if self.own.len() == 1 && self.want.len() == 1 { return vec![(vec![0], vec![0])]; }
        let mut out: Vec<(Vec<usize>, Vec<usize>)> = (0..self.own.len()).map(|i| (vec![i], vec![])).collect();
        for (j, w) in self.want.iter().enumerate() {
            let (hit, mut rest): (Vec<_>, Vec<_>) = out.into_iter().partition(|g| g.0.iter().any(|i| meet(cx, &self.own[*i].1, w)));
            let mut one = hit.into_iter().fold((vec![], vec![]), |mut a, g| { a.0.extend(g.0); a.1.extend(g.1); a });
            one.1.push(j);
            rest.push(one);
            out = rest;
        }
        // A body that is gone and had room in common with one that stays was used up by it.
        while let Some(g) = out.iter().position(|g| g.1.is_empty() && out.iter().any(|o| !o.1.is_empty() && self.touch(cx, &g.0, &o.0))) {
            let g = out.remove(g);
            if let Some(o) = out.iter_mut().find(|o| !o.1.is_empty() && self.touch(cx, &g.0, &o.0)) { o.0.extend(g.0); }
        }
        out
    }
    fn touch(&self, cx: &Ctx, a: &[usize], b: &[usize]) -> bool { a.iter().any(|a| b.iter().any(|b| meet(cx, &self.own[*a].1, &self.own[*b].1))) }
    /// Every order in which the pieces can be put in, and the part that comes of it. They come one after the other, as `fits` may be
    /// content with the first.
    fn made(&self, engine: &Engine, how: &Order, by: By, mut fits: impl FnMut(&Built) -> bool) -> Option<Try> {
        self.orders(how, by).into_iter().filter(|w| !w.is_empty()).filter_map(|w| self.put(engine, how, w)).find(|t| fits(&t.2))
    }
    fn orders(&self, how: &Order, by: By) -> Vec<Vec<(Vec<Name>, Act)>> {
        if self.own.len().max(self.want.len()) > BODIES { return vec![]; }
        let mut ways: Vec<Vec<(Vec<Name>, Act)>> = vec![vec![]];
        let cx = &Ctx::new(0, how.cancel.clone());
        let groups = self.groups(cx);
        // A body that went somewhere else has nothing to do with the steps before it any more.
        if groups.iter().any(|g| g.0.is_empty()) && groups.iter().any(|g| g.1.is_empty()) { loud(|| plain!("piece of {}: bodies went elsewhere", self.name)); return vec![]; }
        for (own, want) in groups {
            let names: Vec<Name> = own.iter().map(|i| self.own[*i].0).collect();
            let own: Vec<Shape> = own.iter().map(|i| self.own[*i].1.clone()).collect();
            let mut want: Vec<Shape> = want.iter().map(|j| self.want[*j].clone()).collect();
            let each: Vec<Vec<Act>> = if own.is_empty() { vec![vec![Act::New(want)]] } else if want.is_empty() { vec![vec![Act::Gone]] } else {
                let Some((less, more)) = (match by { By::Whole => differ(cx, &own, &want), By::Places => apart::differ(cx, &own, &want, false), By::Blocks => apart::differ(cx, &own, &want, true) }) else { loud(|| plain!("piece of {}: the solids could not be compared, {by:?}", self.name)); return vec![] };
                loud(|| plain!("piece of {}: {} taken {:.6}, {} added {:.6}, of {:.3}, {} to {}", self.name, less.len(), size(&less), more.len(), size(&more), size(&want), own.len(), want.len()));
                if less.len() + more.len() > PIECES || size(&want) - size(&more) < REST * size(&want) { return vec![]; }
                let some = |a: Act| match &a { Act::Cut(l) | Act::Join(l) | Act::Split(l) if l.is_empty() => vec![], _ => vec![a] };
                let first = |rest: Vec<Vec<Act>>| -> Vec<Act> { (own.len() > 1).then_some(Act::Merge).into_iter().chain(rest.into_iter().flatten()).collect() };
                let mut l = vec![];
                if !(less.is_empty() && more.is_empty()) || own.len() > want.len() {
                    l.push(first(vec![some(Act::Cut(less.clone())), some(Act::Join(more.clone()))]));
                    if !less.is_empty() && !more.is_empty() { l.push(first(vec![some(Act::Join(more)), some(Act::Cut(less.clone()))])); }
                }
                if want.len() > 1 {
                    // The largest body goes on, the others come out of it.
                    want.sort_by(|a, b| size(std::slice::from_ref(b)).total_cmp(&size(std::slice::from_ref(a))));
                    let others = want.split_off(1);
                    if let Some(more) = beyond(cx, &want, &own) { l.push(first(vec![some(Act::Cut(less)), some(Act::Split(others)), some(Act::Join(more))])); }
                }
                l
            };
            if each.is_empty() { return vec![]; }
            // All groups are done in the same manner.
            let n = ways.len().max(each.len());
            let mut each: Vec<Option<Vec<Act>>> = each.into_iter().map(Some).collect();
            let was = ways;
            ways = (0..n).filter_map(|i| {
                let mut w: Vec<(Vec<Name>, Act)> = was.get(i).or(was.last())?.iter().map(|(n, a)| (n.clone(), a.again())).collect();
                let own = if i + 1 < each.len() { each.get_mut(i)?.take()? } else { each.last()?.as_ref()?.iter().map(Act::again).collect() };
                w.extend(own.into_iter().map(|a| (names.clone(), a)));
                Some(w)
            }).collect();
        }
        ways
    }
    fn put(&self, engine: &Engine, how: &Order, l: Vec<(Vec<Name>, Act)>) -> Option<(Part, Vec<u32>, Arc<Built>)> {
        let mut p = self.part.clone();
        let mut ids = vec![];
        let there = |p: &Part| -> Option<BTreeSet<Name>> { Some(engine.build(p, how)?.bodies.iter().map(|b| b.id).collect()) };
        let mut now = there(&p)?;
        // What became of the bodies that a step began with.
        let mut became: HashMap<Name, Vec<Name>> = HashMap::new();
        let mut last = None;
        for (names, act) in l {
            let mut to: Vec<Name> = names.iter().flat_map(|n| became.get(n).cloned().unwrap_or_else(|| vec![*n])).filter(|n| now.contains(n)).collect();
            to.dedup();
            let (pieces, result, word) = match &act { Act::Cut(l) => (&l[..], Blend::Cut, word!("Taken by")), Act::Join(l) => (&l[..], Blend::Join, word!("Added by")), Act::Split(l) => (&l[..], Blend::Cut, word!("Split off by")), Act::New(l) => (&l[..], Blend::New, word!("Made by")), Act::Merge => (&[][..], Blend::Join, ""), Act::Gone => (&[][..], Blend::Cut, "") };
            let mut with: Vec<Name> = vec![];
            if !pieces.is_empty() {
                let called: Vec<String> = (1..=pieces.len()).map(|i| plain!("Piece {i}")).collect();
                let data = crate::solid::written(&called.iter().map(String::as_str).zip(pieces).collect::<Vec<_>>()).ok()?;
                let file = p.add(Does::File(st::File { name: format!("{}.step", self.name), data: Arc::new(data), seen: true }));
                let label = p.free_name(&if result == Blend::New { self.name.clone() } else { format!("{word} {}", self.name) });
                if let Some(s) = p.step_mut(file) { s.name = label; s.note = NOTE.into(); }
                let after = there(&p)?;
                with = after.difference(&now).copied().collect();
                now = after;
                if result == Blend::New { ids.push(file); }
            }
            match &act { Act::Merge => { with = to.split_off(1); } Act::Gone => { with = std::mem::take(&mut to); to.extend(now.iter().find(|n| !with.contains(n))); } _ => {} }
            if result != Blend::New {
                if to.is_empty() || with.is_empty() { return None; }
                let id = p.add(Does::Combine(st::Combine { to: to.clone(), with: with.clone(), result, keep: matches!(act, Act::Split(_)) }));
                let label = p.free_name(&self.name);
                if let Some(s) = p.step_mut(id) { s.name = label; }
                ids.push(id);
            }
            let begun = std::time::Instant::now();
            let b = Arc::new(engine.build(&p, how)?);
            loud(|| format!("piece of {}: {word} {} pieces in {:.1} s", self.name, pieces.len(), begun.elapsed().as_secs_f64()));
            if let Some(f) = b.steps.iter().find_map(|s| if let Is::Fails(f) = &s.is { Some(f) } else { None }) { loud(|| plain!("piece of {}: {}", self.name, f.why.english())); return None; }
            let after: BTreeSet<Name> = b.bodies.iter().map(|b| b.id).collect();
            if !matches!(act, Act::New(_) | Act::Gone) {
                let new: Vec<Name> = to.iter().filter(|n| after.contains(n)).chain(after.difference(&now)).copied().collect();
                for n in &names { became.insert(*n, new.clone()); }
            }
            now = after;
            last = Some(b);
        }
        let b = last?;
        for s in &b.bodies { let _ = Measure::of(&s.body); }
        Some((p, ids, b))
    }
}
impl Act {
    fn again(&self) -> Self { match self { Act::Merge => Act::Merge, Act::Gone => Act::Gone, Act::Cut(l) => Act::Cut(l.clone()), Act::Join(l) => Act::Join(l.clone()), Act::Split(l) => Act::Split(l.clone()), Act::New(l) => Act::New(l.clone()) } }
}

impl Maker<'_> {
    /// Puts what a step changed in as a piece. `false` if this does not lead to the solids of the file.
    pub(super) fn piece(&mut self, name: &str, want: &[Solid]) -> bool { self.piece_by(name, want, false) }
    /// With `blocks` whole blocks around the places come first. They are larger than what changed there, but quick and firm.
    pub(super) fn piece_by(&mut self, name: &str, want: &[Solid], blocks: bool) -> bool {
        let begun = self.pace.now();
        // The more steps are lost without it, the longer it is worth to wait. Sketches, planes and solids of the file stay in any case.
        let live = self.part.steps.iter().filter(|s| !matches!(s.does, Does::Sketch(_) | Does::Plane(_) | Does::File(_))).count();
        let lost = if live < MANY { LOST } else { LOST * 2 };
        let most = (match live { 0..=3 => EACH / 2, 4..=7 => EACH * 4 / 3, _ => lost }).min(lost.min(self.most * 2 / 5).saturating_sub(self.lost));
        if self.missing > 0 || most.is_zero() { return false; }
        let made = self.pieces(name, want, most, blocks);
        loud(|| plain!("piece of {name}: {made} after {:.1} of {:.1} s, lost {:.1}", self.pace.since(begun).as_secs_f64(), most.as_secs_f64(), self.lost.as_secs_f64()));
        if !made { self.lost += self.pace.since(begun); }
        made
    }
    fn pieces(&mut self, name: &str, want: &[Solid], most: Duration, blocks: bool) -> bool {
        let mut left: Vec<Solid> = want.to_vec();
        let mut own = vec![];
        for b in self.built.bodies.clone() {
            let Some(m) = self.measure(&b) else { return false };
            match left.iter().position(|s| Measure::of(&s.body).is_ok_and(|n| n.same(&m))) { Some(i) => { left.remove(i); } None => own.push((b.id, b.body.clone())) }
        }
        if own.is_empty() && left.is_empty() || self.built.bodies.is_empty() { return false; }
        let change = Change { part: self.part.clone(), own, want: left.into_iter().map(|s| s.body).collect(), name: name.into() };
        let (engine, how) = (self.engine.clone(), Order::default());
        let stop = how.cancel.clone();
        let (say, hear) = std::sync::mpsc::channel();
        let begun = self.pace.now();
        let (ask, asked) = std::sync::mpsc::channel();
        // A large solid takes long as a whole.
        let faces: usize = change.own.iter().map(|b| b.1.parts.faces.len()).sum();
        let order = if blocks { [By::Blocks, By::Places, By::Whole] } else if faces > 60 { [By::Places, By::Blocks, By::Whole] } else { [By::Whole, By::Places, By::Blocks] };
        let sums: Vec<Measure> = change.want.iter().filter_map(|w| Measure::of(w).ok()).collect();
        // Whether the bodies that had to change are there now. All of them are looked at once more in the end.
        let fits = move |b: &Built| { let there: Vec<Measure> = b.bodies.iter().filter_map(|b| Measure::of(&b.body).ok()).collect(); sums.iter().all(|w| there.iter().any(|m| m.same(w))) };
        let run = std::thread::Builder::new().stack_size(16 << 20).spawn(move || { while let Ok(by) = asked.recv() { if how.cancel.is_cancelled() || say.send(change.made(&engine, &how, by, &fits)).is_err() { break; } } });
        if run.is_err() { return false; }
        for by in order {
            if ask.send(by).is_err() { break; }
            let made = match self.pace.hear(&hear, most.saturating_sub(self.pace.since(begun))) { Ok(m) => m, Err(e) => { stop.cancel(); if let std::sync::mpsc::RecvTimeoutError::Timeout = e { loud(|| plain!("piece of {name}: takes too long")); } break } };
                for (p, _, b) in made { if self.same(&b, want) { stop.cancel(); self.take(p, b); return true; }
                loud(|| plain!("piece of {name}: another solid: {:?}\n   not {:?}", b.bodies.iter().map(|b| Measure::of(&b.body).ok()).collect::<Vec<_>>(), want.iter().map(|b| Measure::of(&b.body).ok()).collect::<Vec<_>>())); }
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kern_math::Frame;
    fn cx() -> Ctx { Ctx::new(0, Default::default()) }
    fn bar(low: f64, high: f64) -> Shape { kern_occt::Occt.cuboid(&cx(), &Frame::WORLD.with_origin(Vec3::new(low, 0.0, 0.0)), Vec3::new(high - low, 20.0, 5.0)).unwrap() }
    /// The bodies that come out when `own` has to become `want`, by every way of comparing.
    fn becomes(own: &[Shape], want: &[Shape]) {
        let (engine, how) = (Engine::default(), Order::default());
        let mut part = Part::new("Bars");
        for (i, b) in own.iter().enumerate() { part.add(Does::File(st::File { name: format!("{i}.step"), data: Arc::new(crate::solid::written(&[("Bar", b)]).unwrap()), seen: true })); }
        // Bodies that stay as they are take no part in it.
        let m = |b: &Shape| Measure::of(b).unwrap();
        let mut own: Vec<(Name, Shape)> = engine.build(&part, &how).unwrap().bodies.iter().map(|b| (b.id, b.body.clone())).collect();
        let new = want.iter().filter(|w| !own.iter().any(|o| m(&o.1).same(&m(w)))).cloned().collect();
        own.retain(|o| !want.iter().any(|w| m(&o.1).same(&m(w))));
        let change = Change { part, own, want: new, name: "Step".into() };
        let of = |l: &[Shape]| -> Vec<Measure> { l.iter().map(|b| Measure::of(b).unwrap()).collect() };
        let want = of(want);
        assert!(change.made(&engine, &how, By::Whole, |b| { let l = of(&b.bodies.iter().map(|b| b.body.clone()).collect::<Vec<_>>()); l.len() == want.len() && want.iter().all(|w| l.iter().any(|b| b.same(w))) }).is_some(), "no way is right");
    }
    #[test]
    fn a_body_is_cut_and_grows() { becomes(&[bar(0.0, 50.0)], &[bar(0.0, 40.0)]); becomes(&[bar(0.0, 50.0)], &[bar(10.0, 60.0)]); }
    #[test]
    fn a_body_falls_apart() { becomes(&[bar(0.0, 50.0)], &[bar(0.0, 20.0), bar(20.0, 50.0)]); }
    #[test]
    fn a_new_body_stands_beside() { becomes(&[bar(0.0, 50.0)], &[bar(0.0, 50.0), bar(60.0, 70.0)]); }
    #[test]
    fn bodies_become_one_and_go() { becomes(&[bar(0.0, 50.0), bar(50.0, 60.0)], &[bar(0.0, 60.0)]); becomes(&[bar(0.0, 50.0), bar(60.0, 70.0)], &[bar(0.0, 50.0)]); }
}
