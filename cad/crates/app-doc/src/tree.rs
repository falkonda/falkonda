//! The text the document is written in: nested lists of words, numbers and quoted text, as in
//! `(round on ((edge ...)) r 3)`. One step stands on one line, so that two versions can be compared.
use ecad_say::{Said, say};
use std::collections::BTreeMap;
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq)]
pub enum Node { Word(String), Text(String), List(Vec<Node>) }

/// Why a file cannot be read. The place is added on the way up.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bad(pub Said);
pub type Read<T> = Result<T, Bad>;
pub fn bad<T>(m: impl Into<Said>) -> Read<T> { Err(Bad(m.into())) }
impl Bad {
    /// The same inside of something with this name.
    pub fn within(self, name: &str) -> Bad { Bad(say!("{name}: {e}", e = self.0)) }
    pub fn unknown(name: &str) -> Bad { Bad(say!("\"{name}\" is not known here")) }
    pub fn empty(name: &str) -> Bad { Bad(say!("{name} says nothing")) }
}

/// Something that can be written down and read again.
pub trait Save: Sized {
    fn save(&self) -> Node;
    fn load(n: &Node) -> Read<Self>;
    /// All of it, also what is as usual, and each list says at its start what it is: what two versions are compared by.
    /// A mark is the only word that begins with `#`, which no word of a file does. [`Node::bare`] takes the marks away again.
    fn whole(&self) -> Node { self.save() }
}
/// The same for a list that is there already.
pub(crate) fn named(mark: &str, n: Node) -> Node { match n { Node::List(l) => marked(mark, l), n => n } }
/// A list with its mark before it.
pub fn marked(mark: &str, rest: impl IntoIterator<Item = Node>) -> Node { Node::List(std::iter::once(word(mark)).chain(rest).collect()) }

pub fn word(w: &str) -> Node { Node::Word(w.into()) }
/// Whether it is read again as the one word that it was written as.
pub const fn is_word(w: &str) -> bool {
    let (w, mut i) = (w.as_bytes(), 0);
    while i < w.len() { if w[i].is_ascii_whitespace() || matches!(w[i], b'(' | b')' | b'"') { return false; } i += 1; }
    i > 0 && w[0] != b'#'
}

impl Node {
    pub fn list(&self) -> Read<&[Node]> { if let Node::List(l) = self { Ok(l) } else { bad(say!("a list was expected")) } }
    /// A word or a text.
    pub fn str(&self) -> Read<&str> { match self { Node::Word(s) | Node::Text(s) => Ok(s), Node::List(_) => bad(say!("a word was expected")) } }
    /// `name value name value ...`
    pub fn pairs(&self) -> Read<Vec<(&str, &Node)>> {
        let l = self.list()?;
        if l.len() % 2 != 0 { return bad(say!("a name has no value")); }
        l.chunks_exact(2).map(|p| Ok((p[0].str()?, &p[1]))).collect()
    }

    /// What [`Save::whole`] gave, without its marks: to be loaded.
    pub fn bare(&self) -> Node {
        match self {
            Node::List(l) => { let from = usize::from(matches!(l.first(), Some(Node::Word(w)) if w.starts_with('#'))); Node::List(l[from..].iter().map(Node::bare).collect()) }
            n => n.clone(),
        }
    }

    pub fn write(&self, out: &mut String) {
        match self {
            Node::Word(w) => out.push_str(w),
            Node::Text(t) => {
                out.push('"');
                for c in t.chars() { match c { '"' => out.push_str("\\\""), '\\' => out.push_str("\\\\"), '\r' => out.push_str("\\r"), '\t' => out.push_str("\\t"), c => out.push(c) } }
                out.push('"');
            }
            Node::List(l) => { out.push('('); for (i, n) in l.iter().enumerate() { if i > 0 { out.push(' '); } n.write(out); } out.push(')'); }
        }
    }

    /// All nodes of a text, each with the line it begins in. `#` begins a comment.
    pub fn read(text: &str) -> Result<Vec<(usize, Node)>, (usize, Bad)> {
        let (mut line, mut out, mut open): (usize, Vec<(usize, Node)>, Vec<(usize, Vec<Node>)>) = (1, vec![], vec![]);
        let mut c = text.chars().peekable();
        while let Some(ch) = c.next() {
            let node = match ch {
                '\n' => { line += 1; continue; }
                c if c.is_whitespace() => continue,
                '#' => { while c.peek().is_some_and(|c| *c != '\n') { c.next(); } continue; }
                '(' => { if open.len() > 200 { return Err((line, Bad(say!("too many brackets")))); } open.push((line, vec![])); continue; }
                ')' => match open.pop() { Some((l, v)) => { if open.is_empty() { out.push((l, Node::List(v))); continue; } Node::List(v) } None => return Err((line, Bad(say!("a bracket too many")))) },
                '"' => {
                    let mut t = String::new();
                    loop {
                        match c.next() {
                            Some('"') => break,
                            Some('\\') => t.push(match c.next() { Some('n') => '\n', Some('r') => '\r', Some('t') => '\t', Some(c @ ('"' | '\\')) => c, _ => return Err((line, Bad(say!("a \\ stands alone")))) }),
                            Some(c) => { if c == '\n' { line += 1; } t.push(c); }
                            None => return Err((line, Bad(say!("a text has no end")))),
                        }
                    }
                    Node::Text(t)
                }
                ch => { let mut w = String::from(ch); while let Some(n) = c.peek() { if n.is_whitespace() || matches!(n, '(' | ')' | '"') { break; } w.push(*n); c.next(); } Node::Word(w) }
            };
            match open.last_mut() { Some((_, v)) => v.push(node), None => out.push((line, node)) }
        }
        match open.first() { Some((l, _)) => Err((*l, Bad(say!("a bracket is still open")))), None => Ok(out) }
    }
}

impl Save for String {
    fn save(&self) -> Node { Node::Text(self.clone()) }
    fn load(n: &Node) -> Read<Self> { n.str().map(Into::into) }
}
/// A number without an end cannot be read again, and one of them would take the whole file with it.
impl Save for f64 {
    fn save(&self) -> Node { Node::Word(format!("{}", if self.is_finite() { self + 0.0 } else { 0.0 })) }
    fn load(n: &Node) -> Read<Self> { let s = n.str()?; match s.parse::<f64>() { Ok(v) if v.is_finite() => Ok(v), _ => bad(say!("{s} is not a number")) } }
}
impl Save for bool {
    fn save(&self) -> Node { word(if *self { "yes" } else { "no" }) }
    fn load(n: &Node) -> Read<Self> { match n.str()? { "yes" => Ok(true), "no" => Ok(false), s => bad(say!("{s} is neither yes nor no")) } }
}
macro_rules! whole { ($($t:ty),*) => { $(impl Save for $t { fn save(&self) -> Node { Node::Word(self.to_string()) } fn load(n: &Node) -> Read<Self> { let s = n.str()?; s.parse().or_else(|_| bad(say!("{s} is not a whole number"))) } })* } }
whole!(u16, u32, u64, usize);
impl<T: Save> Save for Vec<T> {
    fn whole(&self) -> Node { marked("#list", self.iter().map(Save::whole)) }
    fn save(&self) -> Node { Node::List(self.iter().map(Save::save).collect()) }
    fn load(n: &Node) -> Read<Self> { n.list()?.iter().map(Save::load).collect() }
}
impl<T: Save> Save for Option<T> {
    fn whole(&self) -> Node { marked("#one", self.iter().map(Save::whole)) }
    fn save(&self) -> Node { match self { Some(v) => Node::List(vec![v.save()]), None => Node::List(vec![]) } }
    fn load(n: &Node) -> Read<Self> { match n.list()? { [] => Ok(None), [v] => Ok(Some(T::load(v)?)), _ => bad(say!("one or none was expected")) } }
}
impl<T: Save, const N: usize> Save for [T; N] {
    fn whole(&self) -> Node { marked("#row", self.iter().map(Save::whole)) }
    fn save(&self) -> Node { Node::List(self.iter().map(Save::save).collect()) }
    fn load(n: &Node) -> Read<Self> { let v: Vec<T> = Save::load(n)?; let l = v.len(); v.try_into().or_else(|_| bad(say!("{N} were expected, not {l}"))) }
}
impl<A: Save, B: Save> Save for (A, B) {
    fn whole(&self) -> Node { marked("#row", [self.0.whole(), self.1.whole()]) }
    fn save(&self) -> Node { Node::List(vec![self.0.save(), self.1.save()]) }
    fn load(n: &Node) -> Read<Self> { match n.list()? { [a, b] => Ok((A::load(a)?, B::load(b)?)), _ => bad(say!("two were expected")) } }
}
impl<T: Save> Save for Arc<T> { fn whole(&self) -> Node { (**self).whole() } fn save(&self) -> Node { (**self).save() } fn load(n: &Node) -> Read<Self> { T::load(n).map(Arc::new) } }
impl<T: Save> Save for Box<T> { fn whole(&self) -> Node { (**self).whole() } fn save(&self) -> Node { (**self).save() } fn load(n: &Node) -> Read<Self> { T::load(n).map(Box::new) } }
impl<K: Save + Ord, V: Save> Save for BTreeMap<K, V> {
    fn whole(&self) -> Node { marked("#map", self.iter().flat_map(|(k, v)| [k.whole(), v.whole()])) }
    fn save(&self) -> Node { Node::List(self.iter().flat_map(|(k, v)| [k.save(), v.save()]).collect()) }
    fn load(n: &Node) -> Read<Self> { let l = n.list()?; if l.len() % 2 != 0 { return bad(say!("a name has no value")); } l.chunks_exact(2).map(|p| Ok((K::load(&p[0])?, V::load(&p[1])?))).collect() }
}

/// A struct with named fields. What has its usual value is not written, and may be missing when read.
#[macro_export]
macro_rules! record {
    ($(#[$m:meta])* pub struct $T:ident { $($(#[$fm:meta])* pub $f:ident : $t:ty = $d:expr),* $(,)? }) => {
        $(#[$m])* #[derive(Clone, Debug, PartialEq)] pub struct $T { $($(#[$fm])* pub $f: $t),* }
        impl Default for $T { fn default() -> Self { Self { $($f: $d),* } } }
        impl $crate::tree::Save for $T {
            fn save(&self) -> $crate::tree::Node {
                let mut l = vec![];
                $({ let usual: $t = $d; if self.$f != usual { l.push($crate::tree::word(stringify!($f))); l.push($crate::tree::Save::save(&self.$f)); } })*
                $crate::tree::Node::List(l)
            }
            fn whole(&self) -> $crate::tree::Node { $crate::tree::marked("#record", [$($crate::tree::word(stringify!($f)), $crate::tree::Save::whole(&self.$f)),*]) }
            fn load(n: &$crate::tree::Node) -> $crate::tree::Read<Self> {
                let mut v = Self::default();
                for (k, x) in n.pairs()? {
                    match k {
                        $(stringify!($f) => v.$f = $crate::tree::Save::load(x).map_err(|e| e.within(k))?,)*
                        _ => return Err($crate::tree::Bad::unknown(k)),
                    }
                }
                Ok(v)
            }
        }
    };
}

/// One of several things, each with or without something inside.
#[macro_export]
macro_rules! choice {
    ($(#[$m:meta])* pub enum $T:ident { $($(#[$vm:meta])* $V:ident $(($t:ty))? = $w:literal),* $(,)? }) => {
        $(#[$m])* #[derive(Clone, Debug, PartialEq)] pub enum $T { $($(#[$vm])* $V $(($t))?),* }
        impl $crate::tree::Save for $T {
            fn save(&self) -> $crate::tree::Node { $(const { assert!($crate::tree::is_word($w), "it has to be one word, or nothing can be read again") };)* $($crate::choice!(@save self $T $V $w $(($t))?);)* unreachable!() }
            fn whole(&self) -> $crate::tree::Node { $($crate::choice!(@whole self $T $V $w $(($t))?);)* unreachable!() }
            fn load(n: &$crate::tree::Node) -> $crate::tree::Read<Self> {
                #[allow(unused_variables)]
                let (w, inside) = match n { $crate::tree::Node::List(l) if l.len() == 2 => (l[0].str()?, Some(&l[1])), _ => (n.str()?, None) };
                match w {
                    $($w => $crate::choice!(@load inside $T $V $w $(($t))?),)*
                    _ => Err($crate::tree::Bad::unknown(w)),
                }
            }
        }
    };
    (@save $s:ident $T:ident $V:ident $w:literal) => { if matches!($s, $T::$V) { return $crate::tree::word($w); } };
    (@save $s:ident $T:ident $V:ident $w:literal ($t:ty)) => { if let $T::$V(x) = $s { return $crate::tree::Node::List(vec![$crate::tree::word($w), $crate::tree::Save::save(x)]); } };
    (@whole $s:ident $T:ident $V:ident $w:literal) => { if matches!($s, $T::$V) { return $crate::tree::word($w); } };
    (@whole $s:ident $T:ident $V:ident $w:literal ($t:ty)) => { if let $T::$V(x) = $s { return $crate::tree::marked("#kind", [$crate::tree::word($w), $crate::tree::Save::whole(x)]); } };
    (@load $i:ident $T:ident $V:ident $w:literal) => { Ok($T::$V) };
    (@load $i:ident $T:ident $V:ident $w:literal ($t:ty)) => { match $i { Some(x) => Ok($T::$V($crate::tree::Save::load(x).map_err(|e| e.within($w))?)), None => Err($crate::tree::Bad::empty($w)) } };
}

#[cfg(test)]
mod tests {
    use super::*;
    record! { pub struct Leaf { pub a: f64 = 1.0, pub name: String = String::new(), pub l: Vec<u32> = vec![] } }
    choice! { pub enum Pick { None = "none", One(f64) = "one", Leaf(Leaf) = "leaf" } }

    #[test]
    fn a_number_without_an_end_does_not_cost_the_file() {
        for a in [f64::INFINITY, f64::NEG_INFINITY, f64::NAN] {
            let mut t = String::new();
            vec![Pick::Leaf(Leaf { a, ..Leaf::default() })].save().write(&mut t);
            let n = Node::read(&t).unwrap();
            assert_eq!(Vec::<Pick>::load(&n[0].1).unwrap(), vec![Pick::Leaf(Leaf { a: 0.0, ..Leaf::default() })]);
        }
    }

    #[test]
    fn what_is_written_can_be_read() {
        let v = vec![Pick::None, Pick::One(-2.5e-7), Pick::Leaf(Leaf { a: 0.1 + 0.2, name: "a \"b\"\\\n(c) #ß".into(), l: vec![3, 4] }), Pick::Leaf(Leaf::default())];
        let mut t = String::new();
        v.save().write(&mut t);
        let n = Node::read(&t).unwrap();
        assert_eq!(n.len(), 1);
        assert_eq!(Vec::<Pick>::load(&n[0].1).unwrap(), v, "{t}");
        assert!(t.starts_with("(none (one -0.00000025) (leaf (a 0.30000000000000004 name \"a"), "{t}");
    }

    #[test]
    fn mistakes_name_their_place() {
        assert_eq!(Node::read("(a\n(b)").unwrap_err().0, 1);
        assert_eq!(Node::read("\n\n)").unwrap_err().0, 3);
        assert!(Node::read(&"(".repeat(100_000)).is_err());
        let n = Node::read("(leaf (a x))").unwrap();
        assert_eq!(Pick::load(&n[0].1).unwrap_err().0, "leaf: a: x is not a number");
        assert_eq!(Pick::load(&word("two")).unwrap_err().0, "\"two\" is not known here");
    }
}
