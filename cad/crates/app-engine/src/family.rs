//! One part in many sizes, built side by side. They share the store, so a step that is the same in several sizes is made once.
use ecad_say::{Said, say};
use crate::{Built, Engine, Is, Order};
use app_doc::Part;
use kern_script::kernel::Cancel;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

impl Built {
    /// The step that is switched off and that this one stands on, if that is why it is not there. Nothing is wrong then.
    pub fn left_out(&self, id: u32) -> Option<u32> {
        let mut at = id;
        // a step only waits for one before it, so this ends
        for _ in 0..self.steps.len() { match self.step(at)?.is { Is::Waits(w) => at = w, Is::Off if at != id => return Some(at), _ => return None } }
        None
    }
    /// What keeps it from being the part that was meant: the name of a step, and why.
    pub fn trouble(&self, part: &Part) -> Option<(Said, Said)> {
        let name = |id: u32| part.step(id).map_or_else(Said::default, |s| Said::name(s.name.clone()));
        if let Some(b) = self.values.bad.iter().next() { return Some((Said::name(b.0.clone()), b.1.clone())); }
        if let Some(b) = self.steps.iter().find_map(|s| if let Is::Fails(f) = &s.is { Some((name(s.id), f.why.clone())) } else { None }) { return Some(b); }
        if !self.bodies.is_empty() { return None; }
        let off: Vec<Said> = self.steps.iter().filter(|s| s.is == Is::Off).map(|s| name(s.id)).collect();
        Some((say!("No solid"), match &off[..] { [] => say!("no step of it makes a body"), [l @ .., last] if !l.is_empty() => say!("nothing is left without {} and {last}", Said::join(l.iter().cloned(), ", ")), [one, ..] => say!("nothing is left without {one}") }))
    }
}

/// Builds all rows, and hands each on as soon as it is there, on the thread that built it. `None` for a row that was stopped or ran into a
/// mistake of the kernel; the others go on.
pub fn family<R: Send>(engine: &Engine, rows: &[Part], stop: &Cancel, then: impl Fn(usize, Built) -> R + Sync) -> Vec<Option<R>> {
    let (next, out) = (AtomicUsize::new(1), Mutex::new((0..rows.len()).map(|_| None).collect::<Vec<Option<R>>>()));
    let one = |i: usize| {
        if stop.is_cancelled() { return; }
        let r = catch_unwind(AssertUnwindSafe(|| engine.build(&rows[i], &Order { cancel: stop.clone(), ..Order::default() }).map(|b| then(i, b)))).ok().flatten();
        if let Ok(mut o) = out.lock() { o[i] = r; }
    };
    let many = std::thread::available_parallelism().map_or(2, usize::from).min(rows.len());
    std::thread::scope(|s| {
        let run = || std::thread::Builder::new().name("size".into()).stack_size(64 << 20);
        // what all of them share is made once, by the first
        if !rows.is_empty() && let Ok(t) = run().spawn_scoped(s, || one(0)) { let _ = t.join(); }
        for _ in 0..many { let _ = run().spawn_scoped(s, || loop { let i = next.fetch_add(1, Ordering::Relaxed); if i >= rows.len() { break; } one(i); }); }
    });
    out.into_inner().unwrap_or_default()
}
