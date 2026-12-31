//! The part of the file that is a tree of words.

use super::Reader;
use super::lines::section;
use crate::tree::{Node, Tree};

/// Deeper than any file goes.
const DEEPEST: usize = 40;

impl Reader {
    pub fn misc(&mut self) {
        let nodes = self.nodes(0);
        let unit = self.lines.unit;
        Tree { design: &mut self.design, unit }.read(&nodes);
    }

    fn nodes(&mut self, depth: usize) -> Vec<Node> {
        let mut out: Vec<Node> = Vec::new();
        while let Some(line) = self.lines.peek().filter(|l| section(l).is_none()) {
            let line = line.to_owned();
            self.lines.next();
            match line.as_str() {
                "{" if depth < DEEPEST => {
                    let children = self.nodes(depth + 1);
                    if let Some(last) = out.last_mut() {
                        last.children.extend(children);
                    }
                }
                "{" => {}
                "}" if depth > 0 => break,
                "}" => {}
                _ => {
                    let quoted = line.strip_prefix('"').and_then(|l| l.split_once('"'));
                    let (key, value) = quoted
                        .or_else(|| line.split_once(char::is_whitespace))
                        .unwrap_or((&line, ""));
                    let (key, value) = (key.to_owned(), value.trim().to_owned());
                    out.push(Node { key, value, children: Vec::new() });
                }
            }
        }
        out
    }
}
