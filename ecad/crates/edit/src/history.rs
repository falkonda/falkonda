use ecad_sexpr::{Changes, Doc, NodeId};
use std::collections::HashSet;
use std::sync::Arc;

/// The changes made to a file, so that they can be taken back exactly.
///
/// A copy of a board is made for each change and each look from the background. All of them share the changes
/// here, or each new one would cost as much as all before it.
#[derive(Clone, Debug, Default)]
pub struct History {
    undo: Vec<Arc<Change>>,
    redo: Vec<Arc<Change>>,
}

/// The name of a change and the items it touched.
pub type Step<'a> = (String, &'a HashSet<NodeId>);

#[derive(Clone, Debug)]
struct Change {
    label: String,
    nodes: Changes,
    items: HashSet<NodeId>,
    /// Things beside the file that changed with it, by numbers that only their owner knows.
    beside: Vec<usize>,
}

impl History {
    /// Adds a change that was just made. `items` are the items it touched.
    pub fn push(&mut self, label: String, nodes: Changes, items: HashSet<NodeId>) {
        self.undo.push(Arc::new(Change { label, nodes, items, beside: Vec::new() }));
        self.redo.clear();
    }

    /// Adds a change of something beside the file, which its owner knows by `number`.
    pub fn push_beside(&mut self, label: String, number: usize) {
        self.push(label, Changes::default(), HashSet::new());
        Arc::make_mut(self.undo.last_mut().expect("just added")).beside.push(number);
    }

    /// What changed beside the file with the change that is taken back next, in the order to go through.
    pub fn beside_undo(&self) -> Vec<usize> {
        self.undo.last().map_or(Vec::new(), |c| c.beside.iter().rev().copied().collect())
    }

    /// The same for the change that is made again next.
    pub fn beside_redo(&self) -> Vec<usize> {
        self.redo.last().map_or(Vec::new(), |c| c.beside.clone())
    }

    /// Makes a change that was just made a part of the one before it, so that both are taken back
    /// together. If there is none, or if something was undone since, it stands for itself.
    pub fn extend(&mut self, label: String, nodes: Changes, items: HashSet<NodeId>) {
        match self.undo.last_mut().filter(|_| self.redo.is_empty()) {
            Some(last) => {
                let last = Arc::make_mut(last);
                last.nodes.then(nodes);
                last.items.extend(items);
            }
            None => self.push(label, nodes, items),
        }
    }

    /// Makes one change with this name out of the last `count` ones.
    pub fn join(&mut self, count: usize, label: &str) {
        let from = self.undo.len().saturating_sub(count);
        let mut last = self.undo.split_off(from).into_iter().map(Arc::unwrap_or_clone);
        let Some(mut all) = last.next() else { return };
        for change in last {
            all.nodes.then(change.nodes);
            all.items.extend(change.items);
            all.beside.extend(change.beside);
        }
        all.label = label.to_owned();
        self.undo.push(Arc::new(all));
    }

    /// Takes the last change back. Gives its name and the items it touched.
    pub fn undo(&mut self, doc: &mut Doc) -> Option<Step<'_>> {
        step(&mut self.undo, &mut self.redo, doc)
    }

    /// Makes the last undone change again. Gives its name and the items it touched.
    pub fn redo(&mut self, doc: &mut Doc) -> Option<Step<'_>> {
        step(&mut self.redo, &mut self.undo, doc)
    }

    /// How many changes can be taken back.
    pub fn len(&self) -> usize {
        self.undo.len()
    }

    pub fn is_empty(&self) -> bool {
        self.undo.is_empty()
    }

    /// Nothing that was undone can be made again.
    pub fn forget_undone(&mut self) {
        self.redo.clear();
    }

    /// The names of the changes that can be taken back, the last one first.
    pub fn labels(&self) -> impl Iterator<Item = &str> {
        self.undo.iter().rev().map(|c| c.label.as_str())
    }

    pub fn next_undo(&self) -> Option<&str> {
        self.undo.last().map(|c| c.label.as_str())
    }

    pub fn next_redo(&self) -> Option<&str> {
        self.redo.last().map(|c| c.label.as_str())
    }
}

fn step<'a>(from: &mut Vec<Arc<Change>>, to: &'a mut Vec<Arc<Change>>, doc: &mut Doc) -> Option<Step<'a>> {
    let mut change = from.pop()?;
    doc.exchange(&mut Arc::make_mut(&mut change).nodes);
    to.push(change);
    let change = to.last()?;
    Some((change.label.clone(), &change.items))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copies_share_the_changes() {
        let mut doc = Doc::parse("(a b)").unwrap();
        let mut history = History::default();
        let atom = doc.children(doc.root()).nth(1).unwrap();
        for i in 0..100 {
            doc.record_changes();
            doc.set_atom(atom, &i.to_string());
            history.push(format!("{i}"), doc.take_changes(), HashSet::from([atom]));
        }
        let mut copy = history.clone();
        assert!(history.undo.iter().zip(&copy.undo).all(|(a, b)| Arc::ptr_eq(a, b)));
        // Each of them goes its own way from here.
        let mut other = doc.clone();
        copy.undo(&mut other);
        copy.join(50, "many");
        assert_eq!((copy.len(), history.len()), (50, 100));
        assert_eq!((other.text(atom), doc.text(atom)), ("98".into(), "99".into()));
        history.undo(&mut doc);
        history.redo(&mut doc);
        assert_eq!(doc.text(atom), "99");
    }
}
