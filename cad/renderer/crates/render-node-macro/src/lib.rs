/* SPDX-License-Identifier: Apache-2.0 */

//! `node_define!` takes the place of the C++ macros `NODE_DEFINE`, `SOCKET_*` and `NODE_SOCKET_API` of the original
//! (`graph/node.h`, `graph/node_type.h`): from one list of sockets it makes the struct, its type description, its default
//! values, setters that mark what was changed, and access to the values by number for the XML reader and the shader graph.
//!
//! It is a procedural macro because `macro_rules!` cannot make names such as `set_fov`. For use inside `render-scene` only;
//! `render-scene/src/graph/mod.rs` describes how to write a node.

use proc_macro::{Delimiter, Group, Ident, Spacing, TokenStream, TokenTree};
use std::fmt::Write;

#[proc_macro]
pub fn node_define(input: TokenStream) -> TokenStream {
    let mut out = Out::default();
    match define(input, &mut out) {
        Ok(()) => out.finish(),
        Err((text, at)) => {
            let error: TokenStream = format!("::core::compile_error!{{ {text:?} }}").parse().unwrap();
            error
                .into_iter()
                .map(|mut t| {
                    t.set_span(at.clone().map_or_else(proc_macro::Span::call_site, |t| t.span()));
                    t
                })
                .collect()
        }
    }
}

type Error = (String, Option<TokenTree>);
type Result<T> = std::result::Result<T, Error>;

fn error<T>(text: impl Into<String>, at: Option<&TokenTree>) -> Result<T> {
    Err((text.into(), at.cloned()))
}

/// Code as text, in which `__K0`, `__K1` .. stand for tokens of the caller. So these keep their place in the source, and
/// the compiler's messages point there.
#[derive(Default)]
struct Out {
    text: String,
    kept: Vec<TokenStream>,
}

impl Out {
    fn keep(&mut self, tokens: TokenStream) -> String {
        self.kept.push(tokens);
        format!("__K{}", self.kept.len() - 1)
    }

    fn finish(self) -> TokenStream {
        let tokens: TokenStream = match self.text.parse() {
            Ok(tokens) => tokens,
            Err(e) => panic!("node_define made wrong code: {e}\n{}", self.text),
        };
        replace(tokens, &self.kept)
    }
}

fn replace(tokens: TokenStream, kept: &[TokenStream]) -> TokenStream {
    let mut out = TokenStream::new();
    for t in tokens {
        match t {
            TokenTree::Ident(ref i) => {
                match i.to_string().strip_prefix("__K").and_then(|n| n.parse::<usize>().ok()) {
                    Some(n) => out.extend(kept[n].clone()),
                    None => out.extend([t]),
                }
            }
            TokenTree::Group(g) => {
                let mut new = Group::new(g.delimiter(), replace(g.stream(), kept));
                new.set_span(g.span());
                out.extend([TokenTree::Group(new)]);
            }
            t => out.extend([t]),
        }
    }
    out
}

fn is_punct(t: Option<&TokenTree>, c: char) -> bool {
    matches!(t, Some(TokenTree::Punct(p)) if p.as_char() == c)
}

/// Splits at the commas that are not inside of brackets or `<>`.
fn split(tokens: TokenStream) -> Vec<Vec<TokenTree>> {
    let mut parts = vec![Vec::new()];
    let mut depth = 0;
    let mut before = ' ';
    for t in tokens {
        if let TokenTree::Punct(p) = &t {
            match p.as_char() {
                '<' if p.spacing() == Spacing::Alone || before == ':' => depth += 1,
                '>' if before != '-' && before != '=' && depth > 0 => depth -= 1,
                ',' if depth == 0 => {
                    parts.push(Vec::new());
                    before = ',';
                    continue;
                }
                _ => {}
            }
            before = p.as_char();
        } else {
            before = ' ';
        }
        parts.last_mut().unwrap().push(t);
    }
    if parts.last().unwrap().is_empty() {
        parts.pop();
    }
    parts
}

/// Kinds of sockets that have a value: name, type of the field (empty: given by the caller), variant of `Value`.
const KINDS: &[(&str, &str, &str)] = &[
    ("BOOLEAN", "bool", "Boolean"),
    ("FLOAT", "f32", "Float"),
    ("INT", "i32", "Int"),
    ("UINT", "u32", "Uint"),
    ("UINT64", "u64", "Uint64"),
    ("COLOR", "::render_math::Float3", "Float3"),
    ("VECTOR", "::render_math::Float3", "Float3"),
    ("POINT", "::render_math::Float3", "Float3"),
    ("NORMAL", "::render_math::Float3", "Float3"),
    ("POINT2", "::render_math::Float2", "Float2"),
    ("CLOSURE", "", "Closure"),
    ("STRING", "crate::graph::UString", "String"),
    ("ENUM", "", "Enum"),
    ("TRANSFORM", "::render_math::Transform", "Transform"),
    ("NODE", "", "Node"),
    ("BOOLEAN_ARRAY", "::std::vec::Vec<bool>", "BooleanArray"),
    ("FLOAT_ARRAY", "::std::vec::Vec<f32>", "FloatArray"),
    ("INT_ARRAY", "::std::vec::Vec<i32>", "IntArray"),
    ("COLOR_ARRAY", "::std::vec::Vec<::render_math::PackedFloat3>", "Float3Array"),
    ("VECTOR_ARRAY", "::std::vec::Vec<::render_math::PackedFloat3>", "Float3Array"),
    ("POINT_ARRAY", "::std::vec::Vec<::render_math::PackedFloat3>", "Float3Array"),
    ("NORMAL_ARRAY", "::std::vec::Vec<::render_math::PackedFloat3>", "Float3Array"),
    ("POINT2_ARRAY", "::std::vec::Vec<::render_math::Float2>", "Float2Array"),
    ("STRING_ARRAY", "::std::vec::Vec<crate::graph::UString>", "StringArray"),
    ("TRANSFORM_ARRAY", "::std::vec::Vec<::render_math::Transform>", "TransformArray"),
    ("NODE_ARRAY", "", "NodeArray"),
];

enum Item {
    /// A struct with sockets of its own as a field. `base`: the class this one is derived from.
    Struct { field: Ident, ty: String, base: bool, start: String },
    Socket(Socket),
}

struct Socket {
    field: Ident,
    kind: &'static str,
    variant: &'static str,
    ty: String,
    /// Every kind but CLOSURE has one.
    default: Option<String>,
    start: String,
}

fn name_of(field: &Ident) -> String {
    let name = field.to_string();
    name.strip_prefix("r#").unwrap_or(&name).to_string()
}

fn define(input: TokenStream, out: &mut Out) -> Result<()> {
    let mut tokens = input.into_iter().peekable();

    /* Documentation and attributes, visibility, `struct`, name. */
    let mut head = TokenStream::new();
    let name = loop {
        match tokens.next() {
            Some(TokenTree::Ident(i)) if i.to_string() == "struct" => match tokens.next() {
                Some(TokenTree::Ident(name)) => break name,
                t => return error("the name of the struct is missing", t.as_ref()),
            },
            Some(t) => head.extend([t]),
            None => return error("expected `pub struct Name: \"name\" { .. }`", None),
        }
    };

    /* `: "xml_name", SHADER` for a node; nothing for a struct with sockets that is part of a node. */
    let mut xml_name = None;
    let mut kind = "NONE";
    if is_punct(tokens.peek(), ':') {
        tokens.next();
        match tokens.next() {
            Some(TokenTree::Literal(l)) => xml_name = Some(l),
            t => return error("expected the name of the node in quotes", t.as_ref()),
        }
        if is_punct(tokens.peek(), ',') {
            tokens.next();
            match tokens.next() {
                Some(TokenTree::Ident(i)) if i.to_string() == "SHADER" => kind = "SHADER",
                t => return error("expected SHADER", t.as_ref()),
            }
        }
    }

    let body = match tokens.next() {
        Some(TokenTree::Group(g)) if g.delimiter() == Delimiter::Brace => g.stream(),
        t => return error("expected { sockets }", t.as_ref()),
    };
    let mut fields = Vec::new();
    match tokens.next() {
        None => {}
        Some(TokenTree::Ident(i)) if i.to_string() == "fields" => match tokens.next() {
            Some(TokenTree::Group(g)) if g.delimiter() == Delimiter::Brace => fields = split(g.stream()),
            t => return error("expected { fields }", t.as_ref()),
        },
        Some(t) => return error("expected `fields { .. }` or the end", Some(&t)),
    }

    let mut register = String::new();
    let mut items = Vec::new();
    let mut count = "0".to_string();
    let mut body = body.into_iter().peekable();
    while let Some(t) = body.next() {
        if is_punct(Some(&t), ';') {
            continue;
        }
        /* Comments that start with three strokes come as `#[doc = ..]`. */
        if is_punct(Some(&t), '#') && matches!(body.peek(), Some(TokenTree::Group(_))) {
            body.next();
            continue;
        }
        let TokenTree::Ident(kind) = &t else { return error("expected SOCKET_..(..);", Some(&t)) };
        let args = match body.next() {
            Some(TokenTree::Group(g)) if g.delimiter() == Delimiter::Parenthesis => split(g.stream()),
            u => return error("expected ( .. )", u.as_ref().or(Some(&t))),
        };
        item(&kind.to_string(), args, &t, xml_name.is_some(), &mut register, &mut items, &mut count, out)?;
    }

    write_struct(head, &name, xml_name.is_some(), &fields, &items, out)?;
    write_sockets(&name, &register, &items, &count, out);
    if let Some(xml_name) = xml_name {
        let xml_name = out.keep([TokenTree::Literal(xml_name)].into_iter().collect());
        write_node(&name, &xml_name, kind, &items, out);
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn item(
    macro_name: &str,
    args: Vec<Vec<TokenTree>>,
    at: &TokenTree,
    is_node: bool,
    register: &mut String,
    items: &mut Vec<Item>,
    count: &mut String,
    out: &mut Out,
) -> Result<()> {
    let Some(first) = args.first() else { return error("the name is missing", Some(at)) };
    let Some(TokenTree::Ident(field)) = first.first() else { return error("expected a name", Some(at)) };
    let field = field.clone();
    let name = name_of(&field);
    let given_type: Option<TokenStream> =
        is_punct(first.get(1), ':').then(|| first[2..].iter().cloned().collect());
    if first.len() > 1 && given_type.is_none() {
        return error("expected `name` or `name: Type`", first.get(1));
    }
    let mut arg = |n: usize| args.get(n).map(|a| out.keep(a.iter().cloned().collect()));

    if macro_name == "BASE" || macro_name == "GROUP" {
        let base = macro_name == "BASE";
        if base && (!items.is_empty() || !is_node) {
            return error("BASE stands first, and only in a node", Some(at));
        }
        let Some(ty) = given_type else { return error("expected `name: Type`", Some(at)) };
        let ty = out.keep(ty);
        let prefix = if base { "prefix.to_string()".to_string() } else { format!("format!(\"{{prefix}}{name}.\")") };
        writeln!(register, "<{ty} as crate::graph::Sockets>::register_sockets(node_type, &{prefix});").unwrap();
        items.push(Item::Struct { field, ty: ty.clone(), base, start: count.clone() });
        write!(count, " + <{ty} as crate::graph::Sockets>::COUNT").unwrap();
        return Ok(());
    }

    let Some(rest) = macro_name.strip_prefix("SOCKET_") else {
        return error("expected BASE, GROUP or SOCKET_..", Some(at));
    };
    let Some(ui_name) = arg(1) else { return error("the name for people is missing", Some(at)) };

    if let Some(kind) = rest.strip_prefix("OUT_") {
        if !KINDS.iter().any(|k| k.0 == kind) {
            return error("unknown kind of output", Some(at));
        }
        writeln!(register, "node_type.register_output(\"{name}\", {ui_name}, crate::graph::SocketType::{kind});").unwrap();
        return Ok(());
    }

    let (kind, linkable) = match rest.strip_prefix("IN_") {
        Some(kind) => (kind, "crate::graph::SocketType::LINKABLE"),
        None => (rest, "0"),
    };
    let Some(&(kind, ty, variant)) = KINDS.iter().find(|k| k.0 == kind) else {
        return error("unknown kind of socket", Some(at));
    };

    /* Arguments after the name for people: values (ENUM), default value (not CLOSURE and NODE), flags. */
    let mut n = 2;
    let mut enum_values = "None".to_string();
    if kind == "ENUM" {
        let Some(values) = arg(n) else { return error("the names of the values are missing", Some(at)) };
        enum_values = format!("Some(&{values})");
        n += 1;
    }
    let mut node_type = "None".to_string();
    let mut default = None;
    let ty = match kind {
        "CLOSURE" => String::new(),
        "NODE" | "NODE_ARRAY" => {
            let Some(id) = given_type.clone() else { return error("expected `name: NodeId<Type>`", Some(at)) };
            let id = out.keep(id);
            node_type = format!("Some(<{id} as crate::graph::NodeReference>::target_type)");
            default = Some("::core::default::Default::default()".to_string());
            if kind == "NODE" {
                format!("::core::option::Option<{id}>")
            } else {
                format!("::std::vec::Vec<{id}>")
            }
        }
        "ENUM" => match given_type.clone() {
            Some(ty) => out.keep(ty),
            None => "i32".to_string(),
        },
        _ => match given_type.clone() {
            Some(_) => return error("this kind of socket has a fixed type", Some(at)),
            None => ty.to_string(),
        },
    };
    let mut arg = |n: usize| args.get(n).map(|a| out.keep(a.iter().cloned().collect()));
    if kind != "CLOSURE" && default.is_none() {
        default = arg(n);
        if default.is_none() {
            return error("the default value is missing", Some(at));
        }
        n += 1;
    }
    let flags = arg(n).unwrap_or("0".to_string());
    if args.len() > n + 1 {
        return error("too many arguments", Some(at));
    }

    let value = match (kind, &default) {
        ("CLOSURE", _) => "crate::graph::Value::Closure".to_string(),
        ("NODE", _) => "crate::graph::Value::Node(None)".to_string(),
        ("ENUM", Some(d)) => format!("crate::graph::Value::Enum({{ let value: {ty} = {d}; value as i32 }})"),
        (_, Some(_)) if kind.ends_with("_ARRAY") => {
            /* An array that is not empty as default value would have to be stored twice; nobody has one. */
            format!("crate::graph::Value::{variant}(::std::vec::Vec::new())")
        }
        (_, Some(d)) => format!("crate::graph::Value::{variant}({d})"),
        _ => unreachable!(),
    };
    writeln!(
        register,
        "node_type.register_input(&format!(\"{{prefix}}{name}\"), {ui_name}, crate::graph::SocketType::{kind}, \
         {value}, {enum_values}, {node_type}, {linkable} | ({flags}));"
    )
    .unwrap();

    let start = count.clone();
    write!(count, " + 1").unwrap();
    items.push(Item::Socket(Socket {
        field: field.clone(),
        kind,
        variant,
        ty,
        default,
        start,
    }));
    Ok(())
}

fn write_struct(
    head: TokenStream,
    name: &Ident,
    is_node: bool,
    fields: &[Vec<TokenTree>],
    items: &[Item],
    out: &mut Out,
) -> Result<()> {
    let head = out.keep(head);
    let ident = out.keep([TokenTree::Ident(name.clone())].into_iter().collect());
    let has_base = items.iter().any(|i| matches!(i, Item::Struct { base: true, .. }));

    let mut members = String::new();
    let mut values = String::new();
    if is_node && !has_base {
        members += "/// Name, and which sockets were changed.\npub node: crate::graph::NodeBase,\n";
        writeln!(values, "node: crate::graph::NodeBase::new({ident}::get_node_type()),").unwrap();
    }
    for item in items {
        match item {
            Item::Struct { field, ty, base, .. } => {
                let f = out.keep([TokenTree::Ident(field.clone())].into_iter().collect());
                writeln!(members, "pub {f}: {ty},").unwrap();
                if *base {
                    writeln!(
                        values,
                        "{f}: {{ let mut base = <{ty} as ::core::default::Default>::default(); \
                         *crate::graph::Node::base_mut(&mut base) = \
                         crate::graph::NodeBase::new({ident}::get_node_type()); base }},"
                    )
                    .unwrap();
                } else {
                    writeln!(values, "{f}: <{ty} as ::core::default::Default>::default(),").unwrap();
                }
            }
            Item::Socket(s) if s.kind == "CLOSURE" => {}
            Item::Socket(s) => {
                let f = out.keep([TokenTree::Ident(s.field.clone())].into_iter().collect());
                let default = s.default.as_ref().expect("every field has one");
                writeln!(members, "pub {f}: {},", s.ty).unwrap();
                writeln!(values, "{f}: {default},").unwrap();
            }
        }
    }
    for field in fields {
        /* `name: Type = value` */
        let Some(equal) = field.iter().position(|t| is_punct(Some(t), '=')) else {
            return error("expected `name: Type = value`", field.first());
        };
        let mut start = 0;
        while is_punct(field.get(start), '#') {
            start += 2;
        }
        let member = out.keep(field[..start].iter().cloned().collect());
        let declaration = out.keep(field[start..equal].iter().cloned().collect());
        let Some(f) = field.get(start) else { return error("the name is missing", field.first()) };
        let f = out.keep([f.clone()].into_iter().collect());
        let value = out.keep(field[equal + 1..].iter().cloned().collect());
        writeln!(members, "{member} pub {declaration},").unwrap();
        writeln!(values, "{f}: {value},").unwrap();
    }
    writeln!(
        out.text,
        "#[derive(Clone)] {head} struct {ident} {{ {members} }}
        impl ::core::default::Default for {ident} {{
            fn default() -> Self {{ {ident} {{ {values} }} }}
        }}"
    )
    .unwrap();
    Ok(())
}

fn write_sockets(name: &Ident, register: &str, items: &[Item], count: &str, out: &mut Out) {
    let ident = out.keep([TokenTree::Ident(name.clone())].into_iter().collect());
    let mut get = String::new();
    let mut set = String::new();
    for item in items {
        match item {
            Item::Struct { field, ty, start, .. } => {
                let f = out.keep([TokenTree::Ident(field.clone())].into_iter().collect());
                let range = format!(
                    "if index >= {start} && index < {start} + <{ty} as crate::graph::Sockets>::COUNT"
                );
                writeln!(get, "{range} {{ return crate::graph::Sockets::socket_value(&self.{f}, index - ({start})); }}")
                    .unwrap();
                writeln!(
                    set,
                    "{range} {{ return crate::graph::Sockets::set_socket_value(&mut self.{f}, index - ({start}), value); }}"
                )
                .unwrap();
            }
            Item::Socket(s) => {
                let start = &s.start;
                if s.kind == "CLOSURE" {
                    writeln!(get, "if index == {start} {{ return crate::graph::ValueRef::Closure; }}").unwrap();
                    writeln!(set, "if index == {start} {{ return; }}").unwrap();
                    continue;
                }
                let f = out.keep([TokenTree::Ident(s.field.clone())].into_iter().collect());
                let variant = s.variant;
                let read = match s.kind {
                    "ENUM" => format!("self.{f} as i32"),
                    "STRING" => format!("&self.{f}"),
                    "NODE" => format!("self.{f}.map(crate::graph::NodeReference::to_ref)"),
                    "NODE_ARRAY" => {
                        format!("self.{f}.iter().map(|id| crate::graph::NodeReference::to_ref(*id)).collect()")
                    }
                    k if k.ends_with("_ARRAY") => format!("&self.{f}[..]"),
                    _ => format!("self.{f}"),
                };
                let write = match s.kind {
                    "ENUM" => "value as _",
                    "NODE" => "value.map(crate::graph::NodeReference::from_ref)",
                    "NODE_ARRAY" => "value.into_iter().map(crate::graph::NodeReference::from_ref).collect()",
                    _ => "value",
                };
                writeln!(get, "if index == {start} {{ return crate::graph::ValueRef::{variant}({read}); }}").unwrap();
                writeln!(
                    set,
                    "if index == {start} {{
                        let crate::graph::Value::{variant}(value) = value else {{
                            panic!(\"wrong type of value for a socket: {{value:?}}\")
                        }};
                        self.{f} = {write};
                        return;
                    }}"
                )
                .unwrap();
            }
        }
    }
    writeln!(
        out.text,
        "impl crate::graph::Sockets for {ident} {{
            const COUNT: usize = {count};
            #[allow(unused_variables, clippy::all)]
            fn register_sockets(node_type: &mut crate::graph::NodeType, prefix: &str) {{ {register} }}
            #[allow(clippy::all, unused_comparisons)]
            fn socket_value(&self, index: usize) -> crate::graph::ValueRef<'_> {{
                {get} panic!(\"no socket {{index}}\")
            }}
            #[allow(clippy::all, unused_comparisons, unused_variables)]
            fn set_socket_value(&mut self, index: usize, value: crate::graph::Value) {{
                {set} panic!(\"no socket {{index}}\")
            }}
        }}"
    )
    .unwrap();
}

fn write_node(name: &Ident, xml_name: &str, kind: &str, items: &[Item], out: &mut Out) {
    let ident = out.keep([TokenTree::Ident(name.clone())].into_iter().collect());
    let mut methods = String::new();
    let mut base_type = "None".to_string();
    let mut base = "&self.node".to_string();
    let mut base_mut = "&mut self.node".to_string();
    for item in items {
        match item {
            Item::Struct { field, ty, base: true, .. } => {
                let f = out.keep([TokenTree::Ident(field.clone())].into_iter().collect());
                base_type = format!("Some({ty}::get_node_type())");
                base = format!("crate::graph::Node::base(&self.{f})");
                base_mut = format!("crate::graph::Node::base_mut(&mut self.{f})");
            }
            Item::Struct { .. } => {}
            Item::Socket(s) if s.kind == "CLOSURE" => {}
            Item::Socket(s) => {
                let (plain, start, ty) = (name_of(&s.field), &s.start, &s.ty);
                let f = out.keep([TokenTree::Ident(s.field.clone())].into_iter().collect());
                let same = if s.kind == "NODE_ARRAY" {
                    format!("!self.{plain}_is_modified() && self.{f} == value")
                } else if s.kind.ends_with("_ARRAY") {
                    /* As in the original: a changed array is taken without comparing, and otherwise the bits count. */
                    format!("!self.{plain}_is_modified() && crate::graph::same_array(&self.{f}, &value)")
                } else {
                    format!("self.{f} == value")
                };
                writeln!(
                    methods,
                    "/// Sets the value and marks the socket as changed if the value is another one.
                    pub fn set_{plain}(&mut self, value: {ty}) {{
                        if {same} {{ return; }}
                        self.{f} = value;
                        self.tag_{plain}_modified();
                    }}
                    pub fn {plain}_is_modified(&self) -> bool {{
                        crate::graph::Node::base(self).socket_is_modified({start})
                    }}
                    pub fn tag_{plain}_modified(&mut self) {{
                        crate::graph::Node::base_mut(self).tag_socket_modified({start})
                    }}"
                )
                .unwrap();
            }
        }
    }
    writeln!(
        out.text,
        "#[allow(dead_code, clippy::all)]
        impl {ident} {{
            pub fn get_node_type() -> &'static crate::graph::NodeType {{
                static NODE_TYPE: ::std::sync::OnceLock<crate::graph::NodeType> = ::std::sync::OnceLock::new();
                NODE_TYPE.get_or_init(|| {{
                    let mut node_type = crate::graph::NodeType::new(
                        {xml_name}, crate::graph::NodeKind::{kind}, {base_type});
                    <{ident} as crate::graph::Sockets>::register_sockets(&mut node_type, \"\");
                    node_type
                }})
            }}
            {methods}
        }}
        impl crate::graph::Node for {ident} {{
            fn base(&self) -> &crate::graph::NodeBase {{ {base} }}
            fn base_mut(&mut self) -> &mut crate::graph::NodeBase {{ {base_mut} }}
        }}"
    )
    .unwrap();
}
