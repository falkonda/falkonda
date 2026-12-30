//! Fewer unknowns, separate parts, a narrow matrix: what makes solving fast.
//!
//! Linear equations go first: each writes one unknown as a multiple of another, or gives its value. What is left falls into
//! parts that do not touch, and in each the equations are ordered so that neighbours stand together. The matrix of
//! a part is then filled only near its diagonal.

use crate::equations::{Form, NONE, Owner, System, fill};

/// How heavy a radius is. Changing one counts as much as moving a point five times as far, so sizes rather stay.
pub const RADIUS: f64 = 25.0;

/// A group of equations that has nothing to do with the others: which rows, columns, unknowns and arcs belong to it.
#[derive(Clone, Copy, Debug, Default)]
pub struct Part {
    pub a: usize,
    pub b: usize,
    pub ca: usize,
    pub cb: usize,
    pub va: usize,
    pub vb: usize,
    pub sa: usize,
    pub sb: usize,
}

#[derive(Clone, Default)]
pub struct Reduced {
    /// The column of each unknown, [`NONE`] if it is known: `x = cs · y[col] + co`.
    pub col: Vec<u32>,
    pub cs: Vec<f64>,
    pub co: Vec<f64>,
    /// How many columns there are, and how many of them some equation needs. The others are simply free.
    pub nc: usize,
    pub tied: usize,
    /// How heavy each column is, the same as it was first, and one over it.
    pub w: Vec<f64>,
    pub w0: Vec<f64>,
    pub iw: Vec<f64>,
    /// The columns' values, and those they began with.
    pub y: Vec<f64>,
    pub y0: Vec<f64>,
    /// The unknowns that have a column, by column. Those from `lone` on are in no part.
    pub vars: Vec<u32>,
    pub lone: usize,
    pub parts: Vec<Part>,

    // ---- the rows, one for each equation that is left ----
    pub eq: Vec<u32>,
    /// Where the entries of each row begin, and their columns.
    pub rs: Vec<u32>,
    pub rcol: Vec<u32>,
    /// For each slot of an equation the entry it adds to, and by which factor: those of row `i` are `ps[i]..ps[i + 1]`.
    pub ps: Vec<u32>,
    pub pos: Vec<u32>,
    pub sg: Vec<f64>,
    /// The same entries column by column: where each column begins, the row and the entry.
    pub cp: Vec<u32>,
    pub crow: Vec<u32>,
    pub cent: Vec<u32>,
    /// The slopes by row, and once more by column.
    pub m: Vec<f64>,
    mc: Vec<f64>,

    // ---- the matrix M W⁻¹ Mᵀ and its factor, each row stored from its first entry `low` to the diagonal ----
    pub low: Vec<u32>,
    /// Where column 0 of each row would be.
    ptr: Vec<usize>,
    a: Vec<f64>,
    l: Vec<f64>,
    /// Scales each row to length one.
    pub sc: Vec<f64>,
    /// One over the diagonal, 0 for a row that says nothing new.
    pub inv: Vec<f64>,
    /// Rows that stay out.
    pub skip: Vec<bool>,
    /// The arcs each part can bend, and how far each went round when it was last looked at.
    pub arcs: Vec<u32>,
    pub sweeps: Vec<f64>,

    // ---- room to work in ----
    pub z: Vec<f64>,
    pub r: Vec<f64>,
    pub dy: Vec<f64>,
    pub keep: Vec<f64>,
    pub dv: Vec<f64>,
    tmp: Room,
}

/// Lists that are only needed while reducing.
#[derive(Clone, Default)]
struct Room {
    up: Vec<u32>,
    us: Vec<f64>,
    uo: Vec<f64>,
    count: Vec<u32>,
    known: Vec<bool>,
    value: Vec<f64>,
    todo: Vec<u32>,
    next: Vec<u32>,
    num: Vec<u32>,
    /// Where the slots of each equation begin in the lists `cols` and `slot`, and how many columns it has.
    from: Vec<u32>,
    cols: Vec<u32>,
    len: Vec<u32>,
    slot: Vec<u32>,
    start: Vec<u32>,
    rows: Vec<u32>,
    at: Vec<u32>,
    seen_row: Vec<u32>,
    seen_col: Vec<u32>,
    order: Vec<u32>,
    new_col: Vec<u32>,
    placed: Vec<bool>,
    low_col: Vec<u32>,
}

impl Room {
    /// The unknown that `v` hangs on, with `x[v] = s · x[r] + o`.
    #[inline]
    fn find(&self, v: usize) -> (usize, f64, f64) {
        let (mut r, mut s, mut o) = (v, 1.0, 0.0);
        while self.up[r] != NONE {
            o += s * self.uo[r];
            s *= self.us[r];
            r = self.up[r] as usize;
        }
        (r, s, o)
    }
}

impl System {
    /// Takes the linear equations out and gets everything ready to solve the rest.
    pub fn reduce(&mut self, heavy: Option<&[f64]>) {
        let (nv, r0, n0) = (self.x.len(), self.r0, self.n0);
        let (x, eqs, wide, red) = (&mut self.x, &self.eqs, &self.wide, &mut self.red);
        let slots = |i: u32| -> &[u32] { let e = &eqs[i as usize]; if e.form == Form::Curve { &wide[e.of[0] as usize].of } else { &e.of } };
        let t = &mut red.tmp;
        fill(&mut t.up, nv, NONE);
        fill(&mut t.us, nv, 0.0);
        fill(&mut t.uo, nv, 0.0);
        fill(&mut t.count, nv, 1);
        t.known.clone_from(&self.given);
        t.value.clone_from(x);
        t.todo.clear();
        t.todo.extend((0..n0 as u32).filter(|&i| eqs[i as usize].form == Form::Linear));
        let mut more = true;
        while more && !t.todo.is_empty() {
            more = false;
            t.next.clear();
            for q in 0..t.todo.len() {
                let i = t.todo[q];
                let e = &eqs[i as usize];
                // what is still open in it: up to three unknowns with their factors
                let (mut m, mut k, mut tr, mut tc) = (0, e.k[4], [0; 3], [0.0; 3]);
                for j in 0..3 {
                    if e.of[j] == NONE { continue; }
                    let (r, s, o) = t.find(e.of[j] as usize);
                    let f = e.k[j];
                    k -= f * o;
                    let f = f * s;
                    if t.known[r] { k -= f * t.value[r]; continue; }
                    match tr[..m].iter().position(|&q| q == r) { Some(u) => tc[u] += f, None => { (tr[m], tc[m]) = (r, f); m += 1; } }
                }
                let mut u = 0;
                while u < m { if tc[u].abs() < 1e-9 { m -= 1; (tr[u], tc[u]) = (tr[m], tc[m]); } else { u += 1; } }
                match m {
                    0 => {} // it is so already, or it cannot be: what is left over will tell
                    1 => { t.known[tr[0]] = true; t.value[tr[0]] = k / tc[0]; more = true; }
                    2 => {
                        let (a, b) = if t.count[tr[0]] < t.count[tr[1]] { (0, 1) } else { (1, 0) };
                        t.up[tr[a]] = tr[b] as u32;
                        (t.us[tr[a]], t.uo[tr[a]]) = (-tc[b] / tc[a], k / tc[a]);
                        t.count[tr[b]] += t.count[tr[a]];
                        more = true;
                    }
                    _ => t.next.push(i),
                }
            }
            std::mem::swap(&mut t.todo, &mut t.next);
        }

        // columns: what is still unknown
        fill(&mut red.col, nv, NONE);
        fill(&mut red.cs, nv, 0.0);
        fill(&mut red.co, nv, 0.0);
        fill(&mut t.num, nv, NONE);
        let mut nc = 0;
        for v in 0..nv {
            if self.given[v] { continue; }
            let (r, s, o) = t.find(v);
            (red.cs[v], red.co[v]) = (s, o);
            if t.known[r] { x[v] = s * t.value[r] + o; continue; }
            if t.num[r] == NONE { t.num[r] = nc; nc += 1; }
            red.col[v] = t.num[r];
        }
        let nc = nc as usize;
        t.todo.extend((0..eqs.len()).filter(|&i| eqs[i].form != Form::Linear || i >= n0).map(|i| i as u32));

        // which columns each remaining equation touches
        let m = t.todo.len();
        t.from.clear();
        t.from.push(0);
        for &i in &t.todo { t.from.push(t.from[t.from.len() - 1] + slots(i).len() as u32); }
        let all = t.from[m] as usize;
        fill(&mut t.cols, all, 0);
        fill(&mut t.len, m, 0);
        fill(&mut t.slot, all, NONE);
        fill(&mut t.start, nc + 1, 0);
        for i in 0..m {
            let (of, from, mut k) = (slots(t.todo[i]), t.from[i] as usize, 0);
            let cols = &mut t.cols[from..from + of.len()];
            for j in 0..of.len() {
                if of[j] == NONE || red.col[of[j] as usize] == NONE { continue; }
                let c = red.col[of[j] as usize];
                let u = cols[..k].iter().position(|&q| q == c).unwrap_or_else(|| { cols[k] = c; t.start[c as usize + 1] += 1; k += 1; k - 1 });
                t.slot[from + j] = u as u32;
            }
            t.len[i] = k as u32;
        }
        for c in 0..nc { t.start[c + 1] += t.start[c]; }
        fill(&mut t.rows, t.start[nc] as usize, 0);
        t.at.clone_from(&t.start);
        for i in 0..m { for &c in &t.cols[t.from[i] as usize..][..t.len[i] as usize] { let at = &mut t.at[c as usize]; t.rows[*at as usize] = i as u32; *at += 1; } }

        // walk from a far end through what hangs together: that order keeps the matrix narrow
        fill(&mut t.seen_row, m, 0);
        fill(&mut t.seen_col, nc, 0);
        fill(&mut t.order, m, 0);
        fill(&mut t.new_col, nc, NONE);
        fill(&mut t.placed, m, false);
        red.parts.clear();
        let (mut done, mut stamp, mut cc) = (0, 0, 0);
        for i in 0..m {
            if t.placed[i] || t.len[i] == 0 { continue; }
            let a = done;
            for from in [Some(i as u32), None] {
                let from = from.unwrap_or_else(|| t.order[done - 1]);
                stamp += 1;
                let (mut head, mut tail) = (a, a + 1);
                t.order[a] = from;
                t.seen_row[from as usize] = stamp;
                while head < tail {
                    let i = t.order[head] as usize;
                    head += 1;
                    for &c in &t.cols[t.from[i] as usize..][..t.len[i] as usize] {
                        let c = c as usize;
                        if std::mem::replace(&mut t.seen_col[c], stamp) == stamp { continue; }
                        for &j in &t.rows[t.start[c] as usize..t.start[c + 1] as usize] {
                            if std::mem::replace(&mut t.seen_row[j as usize], stamp) != stamp { t.order[tail] = j; tail += 1; }
                        }
                    }
                }
                done = tail;
            }
            t.order[a..done].reverse();
            let ca = cc;
            for &j in &t.order[a..done] {
                t.placed[j as usize] = true;
                for &c in &t.cols[t.from[j as usize] as usize..][..t.len[j as usize] as usize] { if t.new_col[c as usize] == NONE { t.new_col[c as usize] = cc; cc += 1; } }
            }
            red.parts.push(Part { a, b: done, ca: ca as usize, cb: cc as usize, ..Part::default() });
        }
        let (rows, tied) = (done, cc as usize);
        for c in &mut t.new_col { if *c == NONE { *c = cc; cc += 1; } }

        // the same again, sorted
        red.eq.clear();
        red.rs.clear();
        red.rs.push(0);
        for l in [&mut red.ps, &mut red.pos] { l.clear(); }
        red.ps.push(0);
        red.sg.clear();
        red.rcol.clear();
        red.low.clear();
        red.ptr.clear();
        fill(&mut red.cp, nc + 1, 0);
        fill(&mut t.low_col, nc, NONE);
        let mut room = 0;
        for i in 0..rows {
            let j = t.order[i] as usize;
            let (e, start) = (t.todo[j], red.rcol.len() as u32);
            red.eq.push(e);
            for (&v, &k) in slots(e).iter().zip(&t.slot[t.from[j] as usize..]) {
                if k == NONE { red.pos.push(NONE); red.sg.push(0.0); } else { red.pos.push(start + k); red.sg.push(red.cs[v as usize]); }
            }
            red.ps.push(red.pos.len() as u32);
            let mut low = i as u32;
            for &c in &t.cols[t.from[j] as usize..][..t.len[j] as usize] {
                let c = t.new_col[c as usize];
                red.rcol.push(c);
                red.cp[c as usize + 1] += 1;
                let first = &mut t.low_col[c as usize];
                if *first == NONE { *first = i as u32; }
                low = low.min(*first);
            }
            red.rs.push(red.rcol.len() as u32);
            red.low.push(low);
            red.ptr.push(room - low as usize);
            room += i - low as usize + 1;
        }
        for c in 0..nc { red.cp[c + 1] += red.cp[c]; }
        let entries = red.rcol.len();
        fill(&mut red.crow, entries, 0);
        fill(&mut red.cent, entries, 0);
        t.at.clone_from(&red.cp);
        for i in 0..rows {
            for e in red.rs[i]..red.rs[i + 1] {
                let k = &mut t.at[red.rcol[e as usize] as usize];
                (red.crow[*k as usize], red.cent[*k as usize]) = (i as u32, e);
                *k += 1;
            }
        }

        // which unknowns belong to which part, and how heavy each column is
        fill(&mut red.w, nc, 0.0);
        fill(&mut red.y, nc, 0.0);
        fill(&mut t.at, nc + 1, 0);
        for v in 0..nv {
            if red.col[v] == NONE { continue; }
            let c = t.new_col[red.col[v] as usize] as usize;
            red.col[v] = c as u32;
            let h = heavy.map_or(if v < r0 { 1.0 } else { RADIUS }, |h| h[v]);
            red.w[c] += h * red.cs[v] * red.cs[v];
            red.y[c] += h * red.cs[v] * (x[v] - red.co[v]);
            t.at[c + 1] += 1;
        }
        for c in 0..nc { t.at[c + 1] += t.at[c]; }
        for p in &mut red.parts { (p.va, p.vb) = (t.at[p.ca] as usize, t.at[p.cb] as usize); }
        red.lone = t.at[tied] as usize;
        fill(&mut red.vars, t.at[nc] as usize, 0);
        for v in 0..nv { if red.col[v] != NONE { let at = &mut t.at[red.col[v] as usize]; red.vars[*at as usize] = v as u32; *at += 1; } }
        for c in 0..nc { red.y[c] /= red.w[c]; }
        red.iw.clear();
        red.iw.extend(red.w.iter().map(|w| 1.0 / w));
        red.w0.clone_from(&red.w);
        red.y0.clone_from(&red.y);
        (red.nc, red.tied) = (nc, tied);
        red.arcs.clear();
        fill(&mut t.num, self.ne, NONE);
        for (k, p) in red.parts.iter_mut().enumerate() {
            p.sa = red.arcs.len();
            for &e in &red.eq[p.a..p.b] {
                if let Owner::Arc(i) = eqs[e as usize].owner && std::mem::replace(&mut t.num[i as usize], k as u32) != k as u32 { red.arcs.push(i); }
            }
            p.sb = red.arcs.len();
        }
        fill(&mut red.sweeps, red.arcs.len(), 0.0);
        fill(&mut red.dy, nc, 0.0);
        fill(&mut red.keep, nc, 0.0);
        fill(&mut red.dv, nv, 0.0);
        fill(&mut red.m, entries, 0.0);
        fill(&mut red.mc, entries, 0.0);
        fill(&mut red.a, room, 0.0);
        fill(&mut red.l, room, 0.0);
        for list in [&mut red.sc, &mut red.inv, &mut red.z, &mut red.r] { fill(list, rows, 0.0); }
        fill(&mut red.skip, rows, false);
        for i in 0..red.vars.len() { let v = red.vars[i] as usize; x[v] = red.cs[v] * red.y[red.col[v] as usize] + red.co[v]; }
    }

    /// Columns back to unknowns, for one part.
    #[inline]
    pub fn spread(&mut self, p: Part) { self.spread_vars(p.va, p.vb); }
    pub fn spread_all(&mut self) { self.spread_vars(0, self.red.vars.len()); }
    /// The same for the free columns that no equation needs.
    pub fn spread_lone(&mut self) { self.spread_vars(self.red.lone, self.red.vars.len()); }
    fn spread_vars(&mut self, a: usize, b: usize) {
        let r = &self.red;
        for &v in &r.vars[a..b] { let v = v as usize; self.x[v] = r.cs[v] * r.y[r.col[v] as usize] + r.co[v]; }
    }

    /// Slopes to rows, and the matrix that says how much the rows have to do with each other.
    pub fn load(&mut self, p: Part) {
        let (plain, eqs, wide, r) = (&self.g, &self.eqs, &self.wide, &mut self.red);
        r.m[r.rs[p.a] as usize..r.rs[p.b] as usize].fill(0.0);
        for i in p.a..p.b {
            let (e, at) = (r.eq[i] as usize, r.ps[i] as usize..r.ps[i + 1] as usize);
            let g: &[f64] = if eqs[e].form == Form::Curve { &wide[eqs[e].of[0] as usize].g } else { &plain[e] };
            for ((&k, s), g) in r.pos[at.clone()].iter().zip(&r.sg[at]).zip(g) { if k != NONE { r.m[k as usize] += g * s; } }
        }
        r.a[r.ptr[p.a] + r.low[p.a] as usize..r.ptr[p.b - 1] + p.b].fill(0.0);
        for c in p.ca..p.cb {
            let (from, to, iw) = (r.cp[c] as usize, r.cp[c + 1] as usize, r.iw[c]);
            let (rows, mc) = (&r.crow[from..to], &mut r.mc[from..to]);
            for (m, &e) in mc.iter_mut().zip(&r.cent[from..to]) { *m = r.m[e as usize]; }
            for i in 0..rows.len() {
                let f = mc[i] * iw;
                if f == 0.0 { continue; }
                let line = &mut r.a[r.ptr[rows[i] as usize]..];
                for (&row, &m) in rows[..=i].iter().zip(&mc[..=i]) { line[row as usize] += f * m; }
            }
        }
    }

    /// Splits the matrix into `L Lᵀ`, each row scaled to length one and `damp` added on the diagonal. A row that says nothing
    /// new gets `inv` = 0 and stays out, and so do those in `skip`.
    pub fn factor(&mut self, p: Part, damp: f64) {
        let r = &mut self.red;
        for i in p.a..p.b { let d = r.a[r.ptr[i] + i]; r.sc[i] = if d > 1e-20 { 1.0 / d.sqrt() } else { 0.0 }; }
        for i in p.a..p.b {
            let (li, si) = (r.low[i] as usize, r.sc[i]);
            let start = r.ptr[i] + li;
            let (before, rest) = r.l.split_at_mut(start);
            let (row, a) = (&mut rest[..i - li], &r.a[start..start + i - li]);
            let mut d = 1.0 + damp;
            for j in li..i {
                let lj = r.low[j] as usize;
                let k0 = li.max(lj);
                let (oj, at) = (r.ptr[j], j - li);
                let mut s = a[at] * si * r.sc[j];
                for (u, v) in row[k0 - li..at].iter().zip(&before[oj + k0..oj + j]) { s -= u * v; }
                s *= r.inv[j];
                row[at] = s;
                d -= s * s;
            }
            r.inv[i] = if si > 0.0 && d > 1e-11 && !r.skip[i] { 1.0 / d.sqrt() } else { 0.0 };
        }
    }

    /// Solves `L z' = z`, and with [`Reduced::backward`] after it `Lᵀ z'' = z'`.
    pub fn solve_rows(&mut self, p: Part) {
        let mut z = std::mem::take(&mut self.red.z);
        self.red.forward(p, &mut z);
        self.red.backward(p, &mut z);
        self.red.z = z;
    }

    /// How far the worst equation of a part is off. A NaN is worse than anything.
    pub fn worst(&self, p: Part) -> f64 { worst(self.red.eq[p.a..p.b].iter().map(|&e| self.c[e as usize])) }
}

/// The largest without its sign, or NaN if there is one.
pub fn worst(list: impl Iterator<Item = f64>) -> f64 {
    let mut m = 0.0;
    for e in list { let e = e.abs(); if e > m { m = e; } else if e.is_nan() { return e; } }
    m
}

impl Reduced {
    /// Some more room, because with fewer rows there can be more parts, an arc can be in two of them, and the matrix can be wider.
    pub fn spare(&mut self, arcs: usize) {
        for v in [&mut self.a, &mut self.l] { v.reserve(v.len() / 2); }
        self.parts.reserve(self.eq.len());
        self.arcs.reserve(2 * arcs);
        self.sweeps.reserve(2 * arcs);
    }
    #[inline]
    pub fn forward(&self, p: Part, z: &mut [f64]) {
        for i in p.a..p.b {
            let (low, o) = (self.low[i] as usize, self.ptr[i]);
            let mut s = z[i];
            for (l, z) in self.l[o + low..o + i].iter().zip(&z[low..i]) { s -= l * z; }
            z[i] = s * self.inv[i];
        }
    }
    #[inline]
    pub fn backward(&self, p: Part, z: &mut [f64]) {
        for i in (p.a..p.b).rev() {
            let t = z[i] * self.inv[i];
            z[i] = t;
            if t == 0.0 { continue; }
            let (low, o) = (self.low[i] as usize, self.ptr[i]);
            for (l, z) in self.l[o + low..o + i].iter().zip(&mut z[low..i]) { *z -= l * t; }
        }
    }
    /// The step in the columns of a part that the rows `z` ask for.
    #[inline]
    pub fn push(&self, p: Part, z: &[f64], out: &mut [f64]) {
        out[p.ca..p.cb].fill(0.0);
        for i in p.a..p.b {
            let t = z[i] * self.sc[i];
            if t == 0.0 { continue; }
            let (from, to) = (self.rs[i] as usize, self.rs[i + 1] as usize);
            for (&c, m) in self.rcol[from..to].iter().zip(&self.m[from..to]) { out[c as usize] += m * t; }
        }
        for (o, w) in out[p.ca..p.cb].iter_mut().zip(&self.iw[p.ca..p.cb]) { *o *= w; }
    }
    /// The part an unknown belongs to.
    pub fn part_of(&self, v: usize) -> Option<Part> {
        let c = self.col[v] as usize;
        if self.col[v] == NONE || c >= self.tied { return None; }
        let i = self.parts.partition_point(|p| p.cb <= c);
        self.parts.get(i).copied()
    }
    /// Makes one unknown `f` times as heavy as it was.
    pub fn weigh(&mut self, v: usize, f: f64) {
        if self.col[v] == NONE { return; }
        let c = self.col[v] as usize;
        self.w[c] = self.w0[c] * f;
        self.iw[c] = 1.0 / self.w[c];
    }
}
