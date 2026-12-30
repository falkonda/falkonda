//! Undo by keeping whole states. Steps are shared between them, so a state costs next to nothing.

/// How many states are kept.
const DEEP: usize = 200;

#[derive(Clone, Debug)]
pub struct History<T> {
    past: Vec<T>,
    future: Vec<T>,
    /// The state before a change that is still going on: a drag, or an open tool.
    open: Option<T>,
    /// How many of the oldest states were dropped.
    gone: usize,
}
impl<T> Default for History<T> { fn default() -> Self { Self { past: vec![], future: vec![], open: None, gone: 0 } } }

impl<T: Clone + PartialEq> History<T> {
    /// Call before the first change of a gesture. Later calls are ignored until `end` or `cancel`.
    pub fn begin(&mut self, now: &T) { if self.open.is_none() { self.open = Some(now.clone()); } }
    /// The gesture is over: all of it becomes one step back. `false` if nothing changed.
    pub fn end(&mut self, now: &T) -> bool {
        let Some(old) = self.open.take() else { return false };
        if old == *now { return false; }
        self.past.push(old);
        if self.past.len() > DEEP { self.past.remove(0); self.gone += 1; }
        self.future.clear();
        true
    }
    /// The state from before the gesture.
    pub fn cancel(&mut self) -> Option<T> { self.open.take() }
    pub fn is_open(&self) -> bool { self.open.is_some() }
    /// The state the open gesture began with.
    pub fn before(&self) -> Option<&T> { self.open.as_ref() }

    pub fn undo(&mut self, now: &T) -> Option<T> { let old = self.past.pop()?; self.future.push(now.clone()); self.open = None; Some(old) }
    pub fn redo(&mut self, now: &T) -> Option<T> { let new = self.future.pop()?; self.past.push(now.clone()); self.open = None; Some(new) }
    /// Every state that is kept, for what is only found out later and belongs to all of them.
    pub fn each(&mut self, f: impl FnMut(&mut T)) { self.past.iter_mut().chain(&mut self.future).chain(&mut self.open).for_each(f); }
    pub fn can_undo(&self) -> bool { !self.past.is_empty() }
    pub fn can_redo(&self) -> bool { !self.future.is_empty() }
    /// How many steps were taken in all. Whoever remembers the number knows later how far back it may go.
    pub fn depth(&self) -> usize { self.gone + self.past.len() }
    /// Goes one step back as if the last step had never been taken.
    pub fn forget(&mut self) -> Option<T> { self.future.clear(); self.open = None; self.past.pop() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_gesture_is_one_step() {
        let (mut h, mut now) = (History::default(), 1);
        for v in 2..9 { h.begin(&now); now = v; }
        assert!(h.end(&now));
        h.begin(&now);
        assert!(!h.end(&now));
        now = h.undo(&now).unwrap();
        assert_eq!(now, 1);
        assert!(h.undo(&now).is_none() && h.can_redo());
        now = h.redo(&now).unwrap();
        assert_eq!(now, 8);
        h.begin(&now);
        now = 20;
        assert_eq!(h.cancel(), Some(8));
        assert_ne!(now, 8);
    }

    #[test]
    fn a_step_can_be_forgotten() {
        let mut h = History::default();
        for v in 0..3 { h.begin(&v); h.end(&(v + 1)); }
        assert_eq!(h.depth(), 3);
        let now = h.undo(&3).unwrap();
        assert_eq!((now, h.depth()), (2, 2));
        // the last step goes, and with it the way forward
        assert_eq!(h.forget(), Some(1));
        assert!(!h.can_redo() && h.depth() == 1);
        // the number goes on when old states are dropped
        for v in 10..300 { h.begin(&v); h.end(&(v + 1)); }
        assert_eq!(h.depth(), 291);
    }

    #[test]
    fn a_change_forgets_what_was_undone() {
        let mut h = History::default();
        for v in 0..300 { h.begin(&v); h.end(&(v + 1)); }
        assert_eq!(h.past.len(), DEEP);
        let old = h.undo(&300).unwrap();
        h.begin(&old);
        h.end(&-1);
        assert!(!h.can_redo());
    }
}
