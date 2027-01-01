//! `say!`, the macro of `ecad-say`. See there.

mod pattern;

use pattern::{Piece, forms, key, pieces};
use proc_macro::{Delimiter, Group, Ident, Literal, Punct, Spacing, Span, TokenStream, TokenTree};

/// Words for the window. Written like `format!`:
///
/// ```ignore
/// say!("Make the files")
/// say!("Track {net} is {gap:.2} mm too close")
/// say!("{n} part|{n} parts", n = parts.len())
/// say!("Route", as "job")
/// ```
#[proc_macro]
pub fn say(input: TokenStream) -> TokenStream {
    match read(input) {
        Ok(out) => out,
        Err((at, what)) => {
            let words = TokenTree::Literal(Literal::string(&what));
            let mut out: TokenStream = "::core::compile_error!".parse().expect("is Rust");
            out.extend([TokenTree::Group(Group::new(Delimiter::Brace, words.into()))]);
            out.into_iter().map(|mut t| { t.set_span(at); t }).collect()
        }
    }
}

type Fault = (Span, String);

fn read(input: TokenStream) -> Result<TokenStream, Fault> {
    let mut rest = input.into_iter().peekable();
    let first = rest.next().ok_or((Span::call_site(), "say! wants a text".to_owned()))?;
    let at = first.span();
    let text = literal(&first).ok_or((at, "say! wants a text in quotes".to_owned()))?;
    let fault = |what: String| (at, what);

    // The values: `as "sense"`, `name = value` or a value alone.
    let mut sense = String::new();
    let mut named: Vec<(String, TokenStream)> = Vec::new();
    let mut unnamed: Vec<TokenStream> = Vec::new();
    while let Some(comma) = rest.next() {
        if !is(&comma, ',') {
            return Err((comma.span(), "a comma is missing here".to_owned()));
        }
        let mut arg = Vec::new();
        while let Some(t) = rest.next_if(|t| !is(t, ',')) {
            arg.push(t);
        }
        match arg.as_slice() {
            [] => {}
            [TokenTree::Ident(a), word] if a.to_string() == "as" => {
                sense = literal(word).ok_or((word.span(), "as wants a word in quotes".to_owned()))?;
                if sense.contains(char::is_whitespace) {
                    return Err((word.span(), "as wants a single word, as the files of languages end a key with it".to_owned()));
                }
            }
            [TokenTree::Ident(name), equals, value @ ..]
                if is(equals, '=') && !matches!(value.first(), Some(t) if is(t, '=')) =>
            {
                named.push((name.to_string(), value.iter().cloned().collect()));
            }
            _ => unnamed.push(arg.into_iter().collect()),
        }
    }

    let forms: Vec<Vec<Piece>> = forms(&text).iter().map(|f| pieces(f)).collect::<Result<_, _>>().map_err(fault)?;
    let key = key(&text).map_err(fault)?;
    let mut values: Vec<(String, String)> = Vec::new();
    for piece in forms.iter().flatten() {
        if let Piece::Value(name, form) = piece {
            match values.iter().find(|v| v.0 == *name) {
                Some(v) if v.1 != *form => return Err((at, format!("{{{name}}} is written in two ways"))),
                Some(_) => {}
                None => values.push((name.clone(), form.clone())),
            }
        }
    }
    for (name, _) in &named {
        if !values.iter().any(|v| v.0 == *name) {
            return Err((at, format!("{name} is not in the text")));
        }
    }
    if forms.len() > 1 && values.is_empty() {
        return Err((at, "a text for one and for several needs the number in it".to_owned()));
    }
    if unnamed.len() != values.iter().filter(|v| v.0.parse::<usize>().is_ok()).count() {
        return Err((at, "as many {} as values without a name are needed".to_owned()));
    }

    let path = |name: &str| -> TokenStream { format!("::ecad_say::{name}").parse().expect("is Rust") };
    let quoted = |s: &str| TokenTree::Literal(Literal::string(s));
    let comma = || TokenTree::Punct(Punct::new(',', Spacing::Alone));
    let mut args = TokenStream::new();
    args.extend([quoted(&key), comma(), quoted(&sense)]);
    let mut out;
    if values.is_empty() {
        // Nothing in it to replace, so `{{` is all that can differ from what is shown.
        let shown: String = forms[0].iter().map(|p| if let Piece::Words(w) = p { w.as_str() } else { "" }).collect();
        args.extend([comma(), quoted(&shown)]);
        out = path("Said::words");
    } else {
        let mut list = TokenStream::new();
        for (name, form) in &values {
            let value = match name.parse::<usize>() {
                Ok(n) => unnamed[n - 1].clone(),
                Err(_) => match named.iter().find(|v| v.0 == *name) {
                    Some((_, value)) => value.clone(),
                    None => TokenTree::Ident(Ident::new(name, at)).into(),
                },
            };
            // `value!(name, "{:.2}", value)`
            let mut inside = TokenStream::new();
            inside.extend([quoted(name), comma(), quoted(&if form.is_empty() { "{}".to_owned() } else { format!("{{:{form}}}") }), comma()]);
            inside.extend(value);
            list.extend(path("value!"));
            list.extend([TokenTree::Group(Group::new(Delimiter::Parenthesis, inside)), comma()]);
        }
        args.extend([comma()]);
        args.extend("::std::vec!".parse::<TokenStream>().expect("is Rust"));
        args.extend([TokenTree::Group(Group::new(Delimiter::Bracket, list))]);
        out = path("Said::with");
    }
    out.extend([TokenTree::Group(Group::new(Delimiter::Parenthesis, args))]);
    Ok(out)
}

fn is(t: &TokenTree, c: char) -> bool {
    matches!(t, TokenTree::Punct(p) if p.as_char() == c)
}

/// What stands in a text in quotes, also in `r"…"`. A text handed through another macro comes in a group without brackets.
fn literal(t: &TokenTree) -> Option<String> {
    match t {
        TokenTree::Group(g) if g.delimiter() == Delimiter::None => {
            let mut inside = g.stream().into_iter();
            literal(&inside.next()?).filter(|_| inside.next().is_none())
        }
        TokenTree::Literal(l) => pattern_text(&l.to_string()),
        _ => None,
    }
}

include!("quoted.rs");
