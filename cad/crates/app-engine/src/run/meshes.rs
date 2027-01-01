//! Meshes: bodies that are only triangles. They come from a file or from a solid, are repaired, made lighter and smoothed, and can become a solid.
use super::*;
use ecad_say::{Said, say, word};
use app_doc::steps::{Netting, Meshed};
use kern_occt::kern_mesh::{Mesh, unpack};
use kern_script::kernel::MeshOp;

/// The bodies in a file that holds meshes, each on its own line after the first one.
pub(super) fn read(cx: &Ctx, data: &str) -> KResult<Vec<Body>> {
    let bad = || kern_script::KernelError::failed(word!("its triangles are damaged"));
    data.lines().skip(1).collect::<Vec<_>>().into_par_iter().map(|l| Body::of_mesh(unpack(l).ok_or_else(bad)?, cx.feature)).collect()
}

impl Run<'_> {
    /// Which bodies a step for meshes works on.
    fn meshes(&self, all: &[Name]) -> Do<Vec<usize>> {
        let v = self.named(all)?;
        if v.is_empty() { return no(if self.bodies.iter().any(|b| b.body.mesh().is_some()) { say!("Pick the mesh first") } else { say!("There is no mesh yet. Open a file such as STL, or make one of a solid with Convert to mesh") }); }
        if let Some(i) = v.iter().find(|i| self.bodies[**i].body.mesh().is_none()) { let n = self.part.look(self.bodies[*i].id).name; return no(say!("{} is no mesh: it has faces and edges. Convert to mesh makes one of it", if n.trim().is_empty() { say!("This body") } else { Said::name(n.clone()) })); }
        Ok(v)
    }

    pub(super) fn meshed(&mut self, s: &Step, q: &Meshed) -> Do<()> {
        let make = q.act == Netting::Make;
        let on = if make { self.named(&q.bodies)? } else { self.meshes(&q.bodies)? };
        if on.is_empty() { return no(say!("Pick a body first")); }
        if make && on.iter().all(|i| self.bodies[*i].body.mesh().is_some()) { return no(say!("This is a mesh already")); }
        let some = |k: &'static str, n: &Option<Num>, usual: f64| n.as_ref().map(|n| self.size(s.id, k, n, usual)).transpose();
        let op = match q.act {
            Netting::Make => MeshOp::Make { off: Some(self.size(s.id, "off", &q.off, 0.05)?) },
            Netting::Mend => MeshOp::Repair { holes: q.holes.as_ref().map(|n| self.num(n)).transpose()?.map(|v| v.max(0.0)), loose: !q.crumbs },
            Netting::Fewer if q.count => {
                let n = self.num(&q.n)?.round();
                if n < 4.0 { return Err(Fault::new(say!("A mesh needs at least 4 triangles")).fix(say!("Use 10000"), Mend::Set(at(s.id, "n"), 10000.0)).into()); }
                MeshOp::Reduce { count: Some(n.min(4e9) as usize), off: None }
            }
            Netting::Fewer => MeshOp::Reduce { count: None, off: Some(self.size(s.id, "off", &q.off, 0.05)?) },
            Netting::Calm => MeshOp::Calm { much: (self.num(&q.much)? / 100.0).clamp(0.0, 1.0), keep: self.num(&q.keep)?.clamp(0.0, 180.0).to_radians(), most: some("most", &q.most, 0.1)? },
            Netting::Solid => return self.mesh_solid(s, q, on),
        };
        self.did.on = on.iter().map(|i| (self.bodies[*i].id, vec![])).collect();
        let f = self.eng.own(s.id, 0);
        // one after the other: each of them uses all cores
        let made = on.iter().map(|i| {
            let b = &self.bodies[*i];
            let mix = Mix::new("net").key(b.key).int(f);
            let opt = |m: Mix, v: Option<f64>| m.int(u32::from(v.is_some())).num(v.unwrap_or(0.0));
            let key = match op {
                MeshOp::Make { off } => opt(mix.text("make"), off),
                MeshOp::Repair { holes, loose } => opt(mix.text("mend"), holes).int(u32::from(loose)),
                MeshOp::Reduce { count, off } => opt(mix.text("fewer").int(count.map_or(0, |n| n as u64)), off),
                MeshOp::Calm { much, keep, most } => opt(mix.text("calm").nums([much, keep]), most),
            };
            self.one(key.done(), f, |cx| Occt.mesh(cx, &b.body, &op))
        }).collect::<Do<Vec<_>>>()?;
        self.know_pieces(f, &made)?;
        self.tools.entry(s.id).or_default().extend(made.iter().map(|t| Tool { body: t.body.clone(), key: t.key, how: Blend::New }));
        self.settle(s.id, on.into_iter().zip(made).map(|(i, m)| (i, vec![m])).collect(), vec![])
    }

    /// Faces and edges for triangles, where the shape allows it.
    fn mesh_solid(&mut self, s: &Step, q: &Meshed, on: Vec<usize>) -> Do<()> {
        self.did.on = on.iter().map(|i| (self.bodies[*i].id, vec![])).collect();
        let f = self.eng.own(s.id, 0);
        let made = on.iter().map(|i| {
            let b = &self.bodies[*i];
            self.op(Mix::new("net solid").key(b.key).int(u32::from(q.round)).int(f).done(), f, |cx| {
                let m: &Mesh = b.body.mesh().ok_or_else(|| kern_script::KernelError::failed(word!("this is no mesh")))?;
                let of = app_mesh::Meshes { bodies: vec![app_mesh::Body { mesh: app_mesh::Mesh { corners: m.p.clone(), triangles: m.t.clone() }, ..Default::default() }], ..Default::default() };
                let d = app_mesh::open(&of, 1.0, q.round).ok_or_else(|| kern_script::KernelError::failed(word!("there is no shape in it")))?;
                if d.skin { cx.remark(say!("the mesh has no inside, so it becomes a surface"), say!("repair it first")); }
                if let Some(o) = d.off { cx.remark(say!("it had very many triangles, so it was made simpler, by up to {} mm", mm(o)), say!("make it lighter first")); }
                Ok(kern_occt::file::read(cx, d.text.as_bytes(), &|_, _| {})?.pieces.into_iter().map(|p| p.body).collect())
            })
        }).collect::<Do<Vec<_>>>()?;
        let all: Vec<Made> = made.iter().flatten().cloned().collect();
        self.know_pieces(f, &all)?;
        self.tools.entry(s.id).or_default().extend(all.iter().map(|t| Tool { body: t.body.clone(), key: t.key, how: Blend::New }));
        self.settle(s.id, on.into_iter().zip(made).collect(), vec![])
    }
}
/// The same as an OBJ file, for a script.
pub(super) fn text(data: &str) -> Option<String> {
    let all: Vec<Mesh> = data.lines().skip(1).map(unpack).collect::<Option<_>>()?;
    let names: Vec<String> = (1..=all.len()).map(|i| format!("mesh{i}")).collect();
    String::from_utf8(kern_occt::kern_mesh::obj(&names.iter().map(String::as_str).zip(&all).collect::<Vec<_>>())).ok()
}
