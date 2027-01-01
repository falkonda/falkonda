//! Puts a design and the program that shows it into one file.
use crate::pack::Model;
use sha2::{Digest, Sha256};

/// The program, built for the browser and packed: `cargo run -p app-page --example build` makes it anew.
pub const PROGRAM: &[u8] = include_bytes!("../page.bin");
const SKELETON: &str = include_str!("page.html");
const CSS: &str = include_str!("page.css");
const JS: &str = include_str!("page.js");
/// The program inside is free, so whoever gets the page is told where its source is.
const LICENCE: &str = "The design in this file belongs to whoever made it. The program that shows it is part of Falkonda, free software under the GPL 3.0 or later: https://github.com/falkonda/falkonda. As an exception from it, this page may be copied, published and passed on under any terms, without the source (EXCEPTION.txt there, crates/app-page). Also in it: the standard library of Rust, MIT or Apache 2.0.";

/// A text that stays a text, in the page and in its attributes. What steers the direction of writing or is no sign at all goes away.
pub fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c { '&' => o.push_str("&amp;"), '<' => o.push_str("&lt;"), '>' => o.push_str("&gt;"), '"' => o.push_str("&quot;"), '\'' => o.push_str("&#39;"), '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' => {} c if c.is_control() => o.push(' '), c => o.push(c) }
    }
    o
}
pub fn base64(b: &[u8]) -> String {
    const S: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut o = String::with_capacity(b.len().div_ceil(3) * 4);
    for c in b.chunks(3) {
        let n = u32::from(c[0]) << 16 | u32::from(*c.get(1).unwrap_or(&0)) << 8 | u32::from(*c.get(2).unwrap_or(&0));
        for k in 0..4 { o.push(if k > c.len() { '=' } else { S[(n >> (18 - 6 * k) & 63) as usize] as char }); }
    }
    o
}
fn known(s: &str) -> String { format!("'sha256-{}'", base64(&Sha256::digest(s.as_bytes()))) }

/// The whole page. `poster` is a PNG that shows until the program runs, and where none may run.
pub fn page(m: &Model, poster: Option<&[u8]>) -> String { with(m, poster, PROGRAM) }
/// The same with another program.
pub fn with(m: &Model, poster: Option<&[u8]>, program: &[u8]) -> String {
    let title = if m.title.trim().is_empty() { "A design".to_string() } else { esc(m.title.trim()) };
    let poster = poster.map_or(String::new(), |p| format!("<img alt=\"\" src=\"data:image/png;base64,{}\">", base64(p)));
    let (program, design) = (base64(program), base64(&miniz_oxide::deflate::compress_to_vec_zlib(&m.write(), 9)));
    let (js, css) = (JS.trim_end(), CSS.trim_end());
    let (a, b) = (known(js), known(css));
    let all: [(&str, &str); 9] = [("script", &a), ("style", &b), ("title", &title), ("licence", LICENCE), ("css", css), ("js", js), ("poster", &poster), ("program", &program), ("design", &design)];
    // once from front to back, so that nothing in a name is ever taken for a place to fill
    let mut out = String::with_capacity(SKELETON.len() + all.iter().map(|a| a.1.len()).sum::<usize>() + 4096);
    for (i, p) in SKELETON.split("{{").enumerate() {
        if i == 0 { out.push_str(p); continue; }
        let (name, rest) = p.split_once("}}").unwrap_or((p, ""));
        out.push_str(all.iter().find(|a| a.0 == name).map_or("", |a| a.1));
        out.push_str(rest);
    }
    out
}

/// What the program was built from, as far as the page has to fit to it: if this changed, `page.bin` is old.
pub fn stamp(root: &std::path::Path) -> std::io::Result<String> {
    let mut h = Sha256::new();
    for f in ["app-page/src/lib.rs", "app-page/src/pack.rs", "app-page/src/run/mod.rs", "app-page/src/run/js.rs", "app-page/src/run/gl.rs", "app-page/src/run/stage.glsl", "app-joint/src/text.rs", "app-joint/src/law.rs"] { h.update(std::fs::read_to_string(root.join(f))?.replace('\r', "")); }
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}
