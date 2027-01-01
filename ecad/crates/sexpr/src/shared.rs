//! What copies of a document share until one of them changes it. A large board has millions of nodes, and
//! copies of it are made for each change and each check in the background.

use crate::Node;
use std::ops::{Index, IndexMut, Range};
use std::sync::Arc;

/// So many nodes are copied when one of them changes.
const PART: usize = 1 << BITS;
const BITS: usize = 11;

/// The source, which never changes, followed by what was added since.
///
/// What was added lies in pieces, so that a copy for the background copies none of them but the last. Each token
/// is whole in one piece. A piece takes `PIECE` places for itself, or as many times that as a very long token needs.
#[derive(Clone, Debug)]
pub(crate) struct Text {
    source: Arc<String>,
    /// For each `PIECE` places after the source: what lies there, and the place where that begins.
    added: Vec<(Arc<String>, usize)>,
}

const PIECE: usize = 1 << 14;

impl Text {
    pub fn new(source: String) -> Text {
        Text { source: Arc::new(source), added: Vec::new() }
    }

    /// Everything lies before this place.
    pub fn len(&self) -> usize {
        self.source.len() + self.added.len() * PIECE
    }

    /// Adds a token, and says where it lies now.
    pub fn push(&mut self, s: &str) -> Range<usize> {
        if let Some((piece, from)) = self.added.last_mut()
            && piece.len() + s.len() <= PIECE
        {
            let start = *from + piece.len();
            Arc::make_mut(piece).push_str(s);
            return start..start + s.len();
        }
        let start = self.len();
        let count = s.len().div_ceil(PIECE).max(1);
        let piece = Arc::new(s.to_owned());
        self.added.extend((0..count).map(|_| (piece.clone(), start)));
        start..start + s.len()
    }

    /// A token, which is always whole in one of them.
    pub fn get(&self, start: u32, end: u32) -> &str {
        let Range { start, end } = start as usize..end as usize;
        match start.checked_sub(self.source.len()) {
            None => &self.source[start..end],
            Some(_) if start == end => "",
            Some(place) => {
                let (piece, from) = &self.added[place / PIECE];
                &piece[start - from..end - from]
            }
        }
    }
}

/// The nodes as they were read, which stay as they are, and the parts that were changed or added since. So
/// reading a file copies nothing, and a copy of the document is a list of pointers.
#[derive(Clone, Debug)]
pub(crate) struct Nodes {
    read: Arc<Vec<Node>>,
    /// All but the last one are full. `None` is as it was read.
    parts: Vec<Option<Arc<Vec<Node>>>>,
    len: usize,
}

impl Nodes {
    pub fn new(all: Vec<Node>) -> Nodes {
        Nodes { len: all.len(), parts: vec![None; all.len().div_ceil(PART)], read: Arc::new(all) }
    }

    pub fn len(&self) -> usize {
        self.len
    }

    fn part_mut(&mut self, i: usize) -> &mut Vec<Node> {
        let from = i * PART;
        let read = || Arc::new(self.read[from..self.read.len().min(from + PART)].to_vec());
        Arc::make_mut(self.parts[i].get_or_insert_with(read))
    }

    pub fn push(&mut self, node: Node) {
        if self.len.is_multiple_of(PART) {
            self.parts.push(Some(Arc::new(Vec::with_capacity(PART))));
        }
        self.part_mut(self.len >> BITS).push(node);
        self.len += 1;
    }

    #[inline]
    pub fn get(&self, i: usize) -> Option<&Node> {
        match self.parts.get(i >> BITS)? {
            None => self.read.get(i),
            Some(part) => part.get(i & (PART - 1)),
        }
    }
}

impl Index<usize> for Nodes {
    type Output = Node;

    #[inline]
    fn index(&self, i: usize) -> &Node {
        match &self.parts[i >> BITS] {
            None => &self.read[i],
            Some(part) => &part[i & (PART - 1)],
        }
    }
}

impl IndexMut<usize> for Nodes {
    fn index_mut(&mut self, i: usize) -> &mut Node {
        &mut self.part_mut(i >> BITS)[i & (PART - 1)]
    }
}

#[cfg(test)]
mod tests {
    use super::{PIECE, Text};
    use crate::Doc;

    #[test]
    fn tokens_of_any_length_are_found_again() {
        let mut text = Text::new("source".to_owned());
        let lengths = [0, 1, PIECE - 1, 0, 1, 1, PIECE, 0, PIECE + 1, 3, 5 * PIECE, 2, 3 * PIECE - 7, PIECE / 2, PIECE / 2, 1];
        let token = |i: usize| char::from(b'a' + (i % 26) as u8).to_string().repeat(lengths[i % lengths.len()]);
        let all: Vec<_> = (0..100).map(|i| (text.push(&token(i)), text.clone())).collect();
        for (i, (at, copy)) in all.iter().enumerate() {
            for text in [&text, copy] {
                assert_eq!(text.get(at.start as u32, at.end as u32), token(i));
                assert!(at.end <= text.len() && text.get(0, 6) == "source");
            }
        }
    }

    #[test]
    fn copies_do_not_see_each_others_changes() {
        let list = |n: usize| format!("(a {})", (0..n).map(|i| format!("(b {i} \"c d\")")).collect::<Vec<_>>().join(" "));
        for n in [0, 1, 409, 410, 511, 512, 513, 3000] {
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
