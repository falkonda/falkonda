//! Documents of FreeCAD: many objects side by side, where the other programs have one timeline. Every object keeps its own shape and
//! none knows of a state of the whole design. That is made here: the order the objects need each other in, and which of them stand
//! there after every step. FreeCAD hides an object once another one was made from it, and that is how it is known to be used up.
use crate::solid::Shapes;
use cadmpeg_ir::CadIr;
use cadmpeg_ir::design::container::Container;
use cadmpeg_ir::design::evaluation::CurrentState;
use cadmpeg_ir::design::feature::{Feature, FeatureOperation as Op};
use cadmpeg_ir::design::ids::FeatureId;
use cadmpeg_ir::design::refs::{Member, Position};
use cadmpeg_ir::design::scope::DesignScope;
use cadmpeg_ir::ids::BodyId;
use cadmpeg_ir::queries::history::{DependencyEdgeKind as Edge, DependencyNode as Node};
use std::collections::{HashMap, HashSet};

/// The objects of a document in their order.
pub struct Objects {
    pub order: Vec<FeatureId>,
    /// Members of a body behind the one it ends with.
    pub behind: usize,
    /// Which objects are there after one was made, itself with them.
    there: HashMap<FeatureId, Vec<FeatureId>>,
    /// The bodies there are at the end.
    pub now: Vec<BodyId>,
    /// Hidden shapes that no step here makes or uses.
    pub hidden: usize,
    /// What each object was made from, by the names of its own properties.
    links: HashMap<FeatureId, Vec<(String, FeatureId)>>,
    names: HashMap<BodyId, String>,
}

fn after(c: &CurrentState) -> Option<&FeatureId> { if let Position::After(Member::Feature(f)) = &c.at { Some(f) } else { None } }
/// Whether this design is a document of FreeCAD.
pub fn is_one(scope: &DesignScope) -> bool { scope.definition.as_str().starts_with("fcstd:") }

/// Which objects each of them was made from, and what it calls them.
fn links(ir: &CadIr, wanted: &HashSet<&FeatureId>) -> HashMap<FeatureId, Vec<(String, FeatureId)>> {
    const FEATURE: &str = "fcstd:design:feature#";
    let wanted: HashMap<&str, &FeatureId> = wanted.iter().filter_map(|f| Some((f.as_str().strip_prefix(FEATURE)?, *f))).collect();
    // A body is its last step.
    let ends: HashMap<&str, &FeatureId> = ir.design.containers.iter().filter_map(|c| {
        let name = c.id().as_str().strip_prefix("fcstd:design:container#")?;
        Some((name, c.built()?.iter().rev().find_map(|m| if let Member::Feature(f) = m { Some(f) } else { None })?))
    }).collect();
    let mut of: HashMap<FeatureId, Vec<(String, FeatureId)>> = HashMap::new();
    let name = |v: &serde_json::Value| v.as_str().and_then(|s| s.strip_prefix("fcstd:native:object#")).map(str::to_string);
    for p in ir.native.namespace_any("fcstd").into_iter().flat_map(|n| n.arena_iter_as::<serde_json::Value>("properties")).flatten() {
        let (Some(l), Some(what)) = (p["links"].as_array().filter(|l| !l.is_empty()), p["name"].as_str()) else { continue };
        // These lead back to what it belongs to.
        if matches!(what, "_Body" | "Group" | "Origin" | "Tip") { continue; }
        let Some(owner) = name(&p["owner"]).and_then(|n| wanted.get(n.as_str()).copied()) else { continue };
        for o in l.iter().filter_map(|l| name(&l["object"])) {
            let Some(to) = wanted.get(o.as_str()).or_else(|| ends.get(o.as_str())).copied().filter(|t| *t != owner) else { continue };
            of.entry(owner.clone()).or_default().push((what.to_string(), to.clone()));
        }
    }
    of
}

impl Objects {
    /// The objects that one calls by this name.
    pub fn called<'a>(&'a self, f: &FeatureId, what: &'a str) -> impl Iterator<Item = &'a FeatureId> { self.links.get(f).into_iter().flatten().filter(move |l| l.0 == what).map(|l| &l.1) }
    pub fn new(ir: &CadIr, scope: &DesignScope) -> Option<Self> {
        if !is_one(scope) { return None; }
        let reads = ir.design_dependencies().ok()?;
        let all: HashMap<&FeatureId, &Feature> = ir.design.features.iter().map(|f| (&f.id, f)).collect();
        let tips: HashMap<&FeatureId, &CurrentState> = scope.current.iter().filter_map(|c| Some((after(c)?, c))).collect();
        // The members of a body follow each other, up to its last. All others only have to come after what they are made of.
        let (mut base, mut before, mut row, mut names, mut behind) = (vec![], HashMap::new(), HashMap::new(), HashMap::new(), 0);
        for c in &ir.design.containers {
            let Container::Ordered { members, name, .. } = c else { continue };
            let own: Vec<&FeatureId> = members.iter().filter_map(|m| if let Member::Feature(f) = m { Some(f) } else { None }).collect();
            let end = c.built().map_or(own.len(), |b| b.len()).min(own.len());
            behind += own.len() - end;
            for (i, f) in own[..end].iter().enumerate() {
                if i > 0 { before.insert(*f, own[i - 1]); }
                row.insert(*f, c.id());
                if let (Some(s), Some(n)) = (tips.get(*f), name) { for b in &s.bodies { names.insert(b.clone(), n.to_string()); } }
            }
            base.extend(&own[..end]);
        }
        let held: HashSet<&FeatureId> = base.iter().copied().collect();
        for c in &ir.design.containers {
            if let Container::Unordered { members, .. } | Container::Unstated { members, .. } = c { base.extend(members.iter().filter_map(|m| if let Member::Feature(f) = m { Some(f) } else { None }).filter(|f| !held.contains(f))); }
        }
        let wanted: HashSet<&FeatureId> = base.iter().copied().collect();
        // What an object names in its own properties is what it was made from. The states that `cadmpeg` derives from that are more: an object
        // that names a whole body, or nothing it could read, counts as reading everything there is.
        let links = links(ir, &wanted);
        let read: HashMap<&FeatureId, Vec<FeatureId>> = base.iter().map(|f| (*f, reads.direct_edges(&Node::Feature((*f).clone())).into_iter().filter(|e| matches!(e.kind, Edge::FeatureRef | Edge::StateRead)).filter_map(|e| if let Node::Feature(g) = e.to { Some(g) } else { None }).collect())).collect();
        let of: HashMap<&FeatureId, Vec<FeatureId>> = base.iter().map(|f| (*f, if links.is_empty() { read.get(f).cloned().unwrap_or_default() } else { links.get(*f).into_iter().flatten().map(|l| l.1.clone()).collect() })).collect();
        // First what something is made of, then the thing itself. (With a stack of its own: a chain can be long.)
        let (mut order, mut seen): (Vec<&FeatureId>, HashSet<&FeatureId>) = (vec![], HashSet::new());
        for f in &base {
            let mut stack = vec![(*f, false)];
            while let Some((f, ready)) = stack.pop() {
                if ready { order.push(f); continue; }
                if !seen.insert(f) { continue; }
                stack.push((f, true));
                let needs = of.get(f).into_iter().flatten().filter_map(|g| wanted.get(g).copied()).chain(before.get(f).copied());
                stack.extend(needs.filter(|g| !seen.contains(g)).map(|g| (g, false)));
            }
        }
        let stored: HashSet<&FeatureId> = ir.design.evaluations.iter().filter(|e| e.scope == scope.definition && e.content.is_some()).filter_map(|e| if let cadmpeg_ir::design::refs::Evaluated::State(Position::After(Member::Feature(f))) = &e.of { Some(f) } else { None }).collect();
        let shaped = |f: &FeatureId| (tips.contains_key(f) || stored.contains(f)) && !all.get(f).is_some_and(|f| matches!(f.definition.operation, Op::Sketch(_) | Op::SpatialSketch(_) | Op::Datum(_) | Op::Place(_) | Op::PlaceSet(_)));
        let shown: HashMap<&BodyId, bool> = ir.geometry.bodies.iter().map(|b| (&b.id, b.visible != Some(false))).collect();
        let is_shown = |b: &BodyId| shown.get(b) == Some(&true);
        // Who used a hidden object last. Drawings on its faces lead to it too.
        let mut user: HashMap<&FeatureId, &FeatureId> = HashMap::new();
        for f in order.iter().filter(|f| shaped(f)) {
            let (mut stack, mut seen) = (vec![*f], HashSet::from([*f]));
            while let Some(g) = stack.pop() {
                for n in of.get(g).into_iter().flatten().filter_map(|n| wanted.get(n).copied()) {
                    if !seen.insert(n) { continue; }
                    if !shaped(n) { stack.push(n); } else if tips.get(n).is_some_and(|c| !c.bodies.iter().any(is_shown)) { user.insert(n, f); }
                }
            }
        }
        let mut used: HashMap<&FeatureId, Vec<&FeatureId>> = HashMap::new();
        for (g, f) in user { used.entry(f).or_default().push(g); }
        let (mut now, mut there): (Vec<&FeatureId>, HashMap<FeatureId, Vec<FeatureId>>) = (vec![], HashMap::new());
        for f in &order {
            if shaped(f) {
                now.retain(|g| !(row.contains_key(f) && row.get(f) == row.get(g)) && !used.get(f).is_some_and(|u| u.contains(g)));
                now.push(f);
            }
            there.insert((*f).clone(), now.iter().map(|g| (*g).clone()).collect());
        }
        for f in &now { if let (Some(c), Some(n)) = (tips.get(*f), all.get(*f).and_then(|f| f.name.as_ref())) { for b in &c.bodies { names.entry(b.clone()).or_insert_with(|| n.to_string()); } } }
        let mut bodies: Vec<BodyId> = now.iter().filter_map(|f| tips.get(*f)).flat_map(|c| c.bodies.iter().cloned()).collect();
        // Shapes of tools that are not known here.
        bodies.extend(scope.current.iter().filter(|c| after(c).is_none()).flat_map(|c| c.bodies.iter()).chain(&scope.unproduced).filter(|b| is_shown(b)).cloned());
        let solid = |b: &&BodyId| ir.geometry.bodies.iter().any(|x| x.id == **b && matches!(x.kind, cadmpeg_ir::topology::BodyKind::Solid | cadmpeg_ir::topology::BodyKind::General));
        let hidden = scope.unproduced.iter().filter(|b| !is_shown(b)).filter(solid).count();
        Some(Self { links, order: order.into_iter().cloned().collect(), behind, there, now: bodies, hidden, names })
    }
    /// All shapes there are after a step. `own` reads the shapes of one object.
    pub fn after(&self, f: &FeatureId, own: &dyn Fn(&FeatureId) -> Option<std::sync::Arc<Shapes>>) -> Option<Shapes> {
        let l = self.there.get(f).filter(|l| l.last() == Some(f))?;
        let (mut good, mut lost, mut sheets) = (vec![], vec![], 0);
        for g in l { let o = own(g)?; good.extend(o.0.iter().cloned()); lost.extend(o.1.iter().cloned()); sheets += o.2; }
        Some((good, lost, sheets))
    }
    /// What the file calls the object that a body belongs to.
    pub fn name(&self, b: &BodyId) -> Option<&String> { self.names.get(b) }
}
