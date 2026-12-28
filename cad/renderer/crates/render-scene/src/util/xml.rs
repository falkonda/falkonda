/* SPDX-License-Identifier: Apache-2.0 */

//! A small XML reader and writer in place of pugixml, which the original uses. It reads what pugixml reads with its normal
//! settings: elements, attributes, the five named and all numbered characters, CDATA; comments, `<?..?>` and `<!DOCTYPE>`
//! are skipped. In attributes line ends and tabs become spaces.

use std::fmt;

/// An element. Text between elements is a child without a name, as in pugixml.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct XmlNode {
    pub name: String,
    pub attributes: Vec<(String, String)>,
    pub children: Vec<XmlNode>,
    /// Only for children without a name.
    pub text: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct XmlError {
    pub text: &'static str,
    pub line: usize,
}

impl fmt::Display for XmlError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{} in line {}", self.text, self.line)
    }
}

impl std::error::Error for XmlError {}

impl XmlNode {
    pub fn new(name: &str) -> Self {
        XmlNode { name: name.to_string(), ..Default::default() }
    }

    /// Value of an attribute.
    pub fn attribute(&self, name: &str) -> Option<&str> {
        self.attributes.iter().find(|a| a.0 == name).map(|a| a.1.as_str())
    }

    /// First child with this name.
    pub fn child(&self, name: &str) -> Option<&XmlNode> {
        self.children.iter().find(|c| c.name == name)
    }

    pub fn children_named<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a XmlNode> {
        self.children.iter().filter(move |c| c.name == name)
    }

    pub fn append_child(&mut self, name: &str) -> &mut XmlNode {
        self.children.push(XmlNode::new(name));
        self.children.last_mut().expect("one was added")
    }

    /// Reads a document. The result has no name, its children are the outermost elements.
    pub fn parse(text: &str) -> Result<XmlNode, XmlError> {
        let mut parser = Parser { text, at: 0 };
        parser.document().map_err(|text| XmlError {
            text,
            line: parser.text.as_bytes()[..parser.at.min(parser.text.len())].iter().filter(|b| **b == b'\n').count() + 1,
        })
    }

    fn write(&self, f: &mut fmt::Formatter, depth: usize) -> fmt::Result {
        if self.name.is_empty() {
            return writeln!(f, "{:depth$}{}", "", Escaped(&self.text, false));
        }
        write!(f, "{:depth$}<{}", "", self.name)?;
        for (name, value) in &self.attributes {
            write!(f, " {name}=\"{}\"", Escaped(value, true))?;
        }
        if self.children.is_empty() {
            return writeln!(f, " />");
        }
        writeln!(f, ">")?;
        for child in &self.children {
            child.write(f, depth + 2)?;
        }
        writeln!(f, "{:depth$}</{}>", "", self.name)
    }
}

/// The element as XML text.
impl fmt::Display for XmlNode {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        self.write(f, 0)
    }
}

struct Escaped<'a>(&'a str, bool);

impl fmt::Display for Escaped<'_> {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        for c in self.0.chars() {
            match c {
                '&' => f.write_str("&amp;")?,
                '<' => f.write_str("&lt;")?,
                '>' => f.write_str("&gt;")?,
                '"' if self.1 => f.write_str("&quot;")?,
                c if (c as u32) < 32 && (self.1 || !matches!(c, '\n' | '\t')) => write!(f, "&#{};", c as u32)?,
                c => write!(f, "{c}")?,
            }
        }
        Ok(())
    }
}

struct Parser<'a> {
    text: &'a str,
    at: usize,
}

type Parsed<T> = Result<T, &'static str>;

/// Deeper documents are refused, so that a strange file cannot use up the program's stack.
const MAX_DEPTH: usize = 100;

fn is_space(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\n' | b'\r')
}

fn is_name(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b >= 128 || matches!(b, b'_' | b':' | b'-' | b'.')
}

impl<'a> Parser<'a> {
    fn rest(&self) -> &'a str {
        &self.text[self.at..]
    }

    fn peek(&self) -> Option<u8> {
        self.text.as_bytes().get(self.at).copied()
    }

    fn skip_space(&mut self) {
        while self.peek().is_some_and(is_space) {
            self.at += 1;
        }
    }

    fn eat(&mut self, s: &str) -> bool {
        let found = self.rest().starts_with(s);
        if found {
            self.at += s.len();
        }
        found
    }

    /// Everything up to `end`, which is skipped.
    fn until(&mut self, end: &str, error: &'static str) -> Parsed<&'a str> {
        let rest = self.rest();
        let length = rest.find(end).ok_or(error)?;
        self.at += length + end.len();
        Ok(&rest[..length])
    }

    fn name(&mut self) -> &'a str {
        let start = self.at;
        while self.peek().is_some_and(is_name) {
            self.at += 1;
        }
        &self.text[start..self.at]
    }

    fn document(&mut self) -> Parsed<XmlNode> {
        self.eat("\u{feff}");
        let mut document = XmlNode::default();
        self.children(&mut document, 0)?;
        if !document.children.iter().any(|c| !c.name.is_empty()) {
            return Err("No document element found");
        }
        Ok(document)
    }

    /// Reads up to the end of the parent (or of the file for the document) and skips the closing tag.
    fn children(&mut self, parent: &mut XmlNode, depth: usize) -> Parsed<()> {
        if depth > MAX_DEPTH {
            return Err("Elements are nested too deeply");
        }
        loop {
            let start = self.at;
            let length = self.rest().find('<').unwrap_or(self.rest().len());
            let text = &self.rest()[..length];
            self.at += length;
            if !text.bytes().all(is_space) {
                parent.children.push(XmlNode { text: unescape(text, false), ..Default::default() });
            }
            if self.at == self.text.len() {
                if depth == 0 {
                    return Ok(());
                }
                self.at = start;
                return Err("Start-end tags mismatch");
            }

            if self.eat("<!--") {
                self.until("-->", "Error parsing comment")?;
            } else if self.eat("<![CDATA[") {
                let text = self.until("]]>", "Error parsing CDATA section")?.to_string();
                parent.children.push(XmlNode { text, ..Default::default() });
            } else if self.eat("<?") {
                self.until("?>", "Error parsing document declaration/processing instruction")?;
            } else if self.eat("<!") {
                self.doctype()?;
            } else if self.eat("</") {
                let name = self.name();
                self.skip_space();
                if depth == 0 || name != parent.name {
                    return Err("Start-end tags mismatch");
                }
                if !self.eat(">") {
                    return Err("Error parsing end element tag");
                }
                return Ok(());
            } else {
                self.at += 1;
                parent.children.push(self.element(depth + 1)?);
            }
        }
    }

    fn doctype(&mut self) -> Parsed<()> {
        let mut depth = 1;
        while depth > 0 {
            match self.peek() {
                Some(b'<') => depth += 1,
                Some(b'>') => depth -= 1,
                Some(quote @ (b'"' | b'\'')) => {
                    self.at += 1;
                    self.until(if quote == b'"' { "\"" } else { "'" }, "Error parsing document type declaration")?;
                    continue;
                }
                Some(_) => {}
                None => return Err("Error parsing document type declaration"),
            }
            self.at += 1;
        }
        Ok(())
    }

    fn element(&mut self, depth: usize) -> Parsed<XmlNode> {
        let mut node = XmlNode::new(self.name());
        if node.name.is_empty() {
            return Err("Could not determine tag type");
        }
        loop {
            let space = self.peek().is_some_and(is_space);
            self.skip_space();
            if self.eat("/>") {
                return Ok(node);
            }
            if self.eat(">") {
                self.children(&mut node, depth)?;
                return Ok(node);
            }
            if !space {
                return Err("Error parsing start element tag");
            }
            let name = self.name();
            if name.is_empty() {
                return Err("Error parsing start element tag");
            }
            self.skip_space();
            if !self.eat("=") {
                return Err("Error parsing element attribute");
            }
            self.skip_space();
            let value = if self.eat("\"") {
                self.until("\"", "Error parsing element attribute")?
            } else if self.eat("'") {
                self.until("'", "Error parsing element attribute")?
            } else {
                return Err("Error parsing element attribute");
            };
            node.attributes.push((name.to_string(), unescape(value, true)));
        }
    }
}

/// Named and numbered characters, line ends as `\n`; in attributes every line end and tab is a space.
fn unescape(text: &str, attribute: bool) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(['&', '\r', '\n', '\t']) {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        match rest.as_bytes()[0] {
            b'&' => {
                let end = rest.find(';').filter(|e| *e <= 12);
                match end.and_then(|e| character(&rest[1..e]).map(|c| (e, c))) {
                    Some((e, c)) => {
                        out.push(c);
                        rest = &rest[e + 1..];
                    }
                    /* Unknown ones are left as they are. */
                    None => {
                        out.push('&');
                        rest = &rest[1..];
                    }
                }
            }
            b'\r' => {
                out.push(if attribute { ' ' } else { '\n' });
                rest = rest.strip_prefix("\r\n").unwrap_or(&rest[1..]);
            }
            c => {
                out.push(if attribute { ' ' } else { c as char });
                rest = &rest[1..];
            }
        }
    }
    out + rest
}

fn character(name: &str) -> Option<char> {
    match name {
        "lt" => Some('<'),
        "gt" => Some('>'),
        "amp" => Some('&'),
        "quot" => Some('"'),
        "apos" => Some('\''),
        _ => {
            let number = name.strip_prefix('#')?;
            let code = match number.strip_prefix('x') {
                Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                None => number.parse().ok()?,
            };
            char::from_u32(code)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_document() {
        let doc = XmlNode::parse(
            "<?xml version=\"1.0\"?>\n<!DOCTYPE a [<!ENTITY b \">\">]>\n<!-- <c> -->\n\
             <cycles>\n  <a x='1 \"2\"' y = \"1\n2\r\n3\t4\"/>\n  <b><c/>text &amp; more</b><![CDATA[<x>]]></cycles>\n",
        )
        .unwrap();
        let cycles = doc.child("cycles").unwrap();
        let a = cycles.child("a").unwrap();
        assert_eq!(a.attribute("x"), Some("1 \"2\""));
        assert_eq!(a.attribute("y"), Some("1 2 3 4"));
        assert_eq!(a.attribute("z"), None);
        let b = cycles.child("b").unwrap();
        assert_eq!(b.children[0].name, "c");
        assert_eq!((b.children[1].name.as_str(), b.children[1].text.as_str()), ("", "text & more"));
        assert_eq!(cycles.children[2].text, "<x>");
        assert_eq!(cycles.children.len(), 3);
    }

    #[test]
    fn characters() {
        let doc = XmlNode::parse("<a b=\"&lt;&gt;&amp;&quot;&apos;&#65;&#x42;&nope;&\u{e9};\"/>").unwrap();
        assert_eq!(doc.children[0].attribute("b"), Some("<>&\"'AB&nope;&\u{e9};"));
    }

    #[test]
    fn refuses_broken_documents() {
        for (text, line) in [
            ("", 1),
            ("just text", 1),
            ("<a>\n<b>\n</a>", 3),
            ("<a>\n<b x=1/></a>", 2),
            ("<a>\n<b x=\"1\"y=\"2\"/></a>", 2),
            ("<a x=\"1></a>", 1),
            ("<a><!-- </a>", 1),
            ("<a", 1),
            ("</a>", 1),
            ("<a></b>", 1),
            ("< a/>", 1),
        ] {
            assert_eq!(XmlNode::parse(text).expect_err(text).line, line, "{text}");
        }
        assert!(XmlNode::parse(&"<a>".repeat(100_000)).is_err());
    }

    #[test]
    fn writes_what_it_reads() {
        let mut node = XmlNode::new("a");
        node.attributes.push(("b".into(), "1 < 2 & \"3\"\n".into()));
        node.append_child("c").attributes.push(("d".into(), "\u{e9}".into()));
        let read = XmlNode::parse(&node.to_string()).unwrap();
        assert_eq!(read.children, [node]);
    }
}
