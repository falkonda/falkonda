//! What copies of a document share until one of them changes it. A large board has millions of nodes, and
//! copies of it are made for each change and each check in the background.

use crate::Node;
use std::ops::{Index, IndexMut, Range};
use std::sync::Arc;

/// So many nodes are copied when one of them changes.
const PART: usize = 1 << BITS;
const BITS: usize = 11;

/// The source, which never changes, followed by what was added since.
#[derive(Clone, Debug)]
pub(crate) struct Text {
    source: Arc<str>,
    added: String,
}

impl Text {
    pub fn new(source: String) -> Text {
        Text { source: source.into(), added: String::new() }
    }

    pub fn len(&self) -> usize {
        self.source.len() + self.added.len()
    }

    pub fn push_str(&mut self, s: &str) {
        self.added.push_str(s);
    }

    /// A token, which is always whole in one of the two.
    pub fn get(&self, start: u32, end: u32) -> &str {
        let Range { start, end } = start as usize..end as usize;
        match start.checked_sub(self.source.len()) {
            None => &self.source[start..end],
            Some(start) => &self.added[start..end - self.source.len()],
        }
    }
}

/// All parts but the last one are full.
#[derive(Clone, Debug)]
pub(crate) struct Nodes(Vec<Arc<Vec<Node>>>);

impl Nodes {
    pub fn new(all: Vec<Node>) -> Nodes {
        Nodes(all.chunks(PART).map(|c| Arc::new(c.to_vec())).collect())
    }

    pub fn len(&self) -> usize {
        self.0.last().map_or(0, |last| (self.0.len() - 1) * PART + last.len())
    }

    pub fn push(&mut self, node: Node) {
        match self.0.last_mut().filter(|last| last.len() < PART) {
            Some(last) => Arc::make_mut(last).push(node),
            None => {
                let mut last = Vec::with_capacity(PART);
                last.push(node);
                self.0.push(Arc::new(last));
            }
        }
    }

    pub fn get(&self, i: usize) -> Option<&Node> {
        self.0.get(i >> BITS)?.get(i & (PART - 1))
    }
}

impl Index<usize> for Nodes {
    type Output = Node;

    #[inline]
    fn index(&self, i: usize) -> &Node {
        &self.0[i >> BITS][i & (PART - 1)]
    }
}

impl IndexMut<usize> for Nodes {
    fn index_mut(&mut self, i: usize) -> &mut Node {
        &mut Arc::make_mut(&mut self.0[i >> BITS])[i & (PART - 1)]
    }
}

#[cfg(test)]
mod tests {
    use crate::Doc;

    #[test]
    fn copies_do_not_see_each_others_changes() {
        let list = |n: usize| format!("(a {})", (0..n).map(|i| format!("(b {i} \"c d\")")).collect::<Vec<_>>().join(" "));
        for n in [0, 1, 511, 512, 513, 3000] {
            let mut doc = Doc::parse(list(n)).unwrap();
            let before = doc.write(Default::default());
            let kept = doc.clone();
            let root = doc.root();
            for i in 0..3 * n.max(1) {
                let new = doc.new_from_text(&format!("(new {i} \"x\")")).unwrap();
                doc.append(root, new);
            }
            let first = doc.children(root).nth(1).unwrap();
            doc.remove(root, first);
            assert_eq!(kept.write(Default::default()), before);
            let after = doc.write(Default::default());
            assert_eq!(after.matches("(new ").count(), 3 * n.max(1) - usize::from(n == 0));
            assert_eq!(after.matches("(b ").count(), n.saturating_sub(1));
            assert_eq!(Doc::parse(after.clone()).unwrap().write(Default::default()), after);
        }
    }
}
