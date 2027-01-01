//! The instructions for the browser: one file that needs nothing else, on a phone at the bench as well as on a large screen.
use crate::art::{Picture, Rgb};
use crate::book::{Book, Leaf, count, png};
use std::fmt::Write;

pub fn esc(s: &str) -> String { s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;") }
fn base64(d: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(d.len() / 3 * 4 + 4);
    for c in d.chunks(3) { let n = u32::from(c[0]) << 16 | u32::from(*c.get(1).unwrap_or(&0)) << 8 | u32::from(*c.get(2).unwrap_or(&0)); for i in 0..4 { out.push(if i <= c.len() { A[(n >> (18 - 6 * i)) as usize & 63] as char } else { '=' }); } }
    out
}
fn img(p: &Picture, alt: &str, class: &str) -> String { format!("<img class=\"{class}\" width=\"{}\" height=\"{}\" alt=\"{}\" src=\"data:image/png;base64,{}\">", p.w, p.h, esc(alt), base64(&png(p))) }
fn hex(c: Rgb) -> String { format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2]) }

const STYLE: &str = include_str!("page.css");
const SCRIPT: &str = include_str!("page.js");

/// A film that shows the steps one after the other, and when each of them begins and ends.
pub struct Film<'a> { pub mp4: &'a [u8], pub times: &'a [(f64, f64)] }

pub fn html(b: &Book, film: Option<&Film<'_>>) -> String {
    let mut o = String::new();
    let t = esc(&b.title);
    let total: usize = b.built.iter().map(|p| p.leaves.len()).sum();
    let _ = write!(o, "<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<title>{t}, how it goes together</title>\n<style>{STYLE}</style>\n</head>\n<body>\n");
    let _ = write!(o, "<nav aria-label=\"Steps\"><a href=\"#top\">{t}</a><span id=\"far\">0 of {total} done</span><div id=\"bar\"><i></i></div></nav>\n<header id=\"top\"><h1>{t}</h1><p>How it goes together. {}.</p>{}</header>\n", esc(&b.says), img(&b.cover, &format!("{} when it is finished", b.title), "cover"));
    let _ = write!(o, "<section class=\"list\"><h2>What you need</h2>\n");
    if !b.tools.is_empty() { let _ = write!(o, "<p class=\"tools\"><strong>Tools</strong> {}</p>\n", b.tools.iter().map(|t| format!("<span>{}</span>", esc(t))).collect::<Vec<_>>().join(" ")); }
    o.push_str("<ul class=\"parts\">\n");
    for l in &b.list { let r = &l.row; let _ = write!(o, "<li>{}<span class=\"no\">{}</span><b>{} ×</b> <span class=\"name\">{}</span>{}</li>\n", img(&l.picture, &r.name, ""), r.no, r.count, esc(&r.name), if r.material.is_empty() { String::new() } else { format!("<small>{}</small>", esc(&r.material)) }); }
    o.push_str("</ul></section>\n");
    let many = b.built.len() > 1;
    for p in &b.built {
        if many {
            let last = std::ptr::eq(p, &b.built[b.built.len() - 1]);
            let _ = write!(o, "<section class=\"chapter\"><h2>{}</h2>{}{}</section>\n", if last { format!("Put it all together: {}", esc(&p.part.name)) } else { format!("Build first: {}", esc(&p.part.name)) }, if p.part.times > 1 { format!("<p class=\"times\">Make {} of these. Do the next {} {} times.</p>", p.part.times, count(p.leaves.len(), "step", "steps"), p.part.times) } else { String::new() }, img(&p.whole, &p.part.name, "whole"));
        }
        for l in &p.leaves { step(&mut o, l, total, film); }
    }
    let _ = write!(o, "<footer><h2>Done</h2>{}<p>Made with Falkonda.</p></footer>\n", img(&b.cover, &b.title, "cover"));
    if let Some(f) = film { let _ = write!(o, "<dialog id=\"show\"><video id=\"film\" muted playsinline controls src=\"data:video/mp4;base64,{}\"></video><button type=\"button\" id=\"shut\">Close</button></dialog>\n", base64(f.mp4)); }
    let _ = write!(o, "<script>{SCRIPT}</script>\n</body>\n</html>\n");
    o
}
fn step(o: &mut String, l: &Leaf, total: usize, film: Option<&Film<'_>>) {
    let p = &l.page;
    let _ = write!(o, "<section class=\"step\" id=\"step-{0}\" aria-labelledby=\"title-{0}\"><div class=\"head\"><span class=\"big\">{0}</span><h3 id=\"title-{0}\">{1}</h3>{2}</div>\n<ul class=\"parts\">\n", p.no, esc(&p.title), if p.turn { "<span class=\"turn\">↻ Turn it over</span>" } else { "" });
    for q in &l.rows { let r = &q.row; let _ = write!(o, "<li style=\"--c:{}\">{}{}<b>{} ×</b> <span class=\"name\">{}</span>{}</li>\n", hex(r.colour), img(&q.picture, &r.name, ""), if r.no > 0 { format!("<span class=\"no\">{}</span>", r.no) } else { String::new() }, r.count, esc(&r.name), r.tool.as_ref().map_or(String::new(), |t| format!("<small class=\"tool\">{}</small>", esc(t)))); }
    let _ = write!(o, "</ul>\n<div class=\"picture\">{}{}</div>\n<div class=\"say\">{}</div>\n", img(&l.picture, &format!("Step {}: {}", p.no, p.words.join(" ")), "drawing"), l.small.as_ref().map_or(String::new(), |s| img(s, "Where that is", "where")), p.words.iter().map(|w| format!("<p{}>{}</p>", if w.starts_with("Careful") { " class=\"careful\"" } else { "" }, esc(w))).collect::<String>());
    let play = film.and_then(|f| f.times.get(p.no - 1)).map_or(String::new(), |t| format!("<button type=\"button\" class=\"play\" data-from=\"{:.2}\" data-to=\"{:.2}\">▶ Watch this step</button>", t.0, t.1));
    let _ = write!(o, "<div class=\"foot\"><label><input type=\"checkbox\" data-step=\"{0}\"> Done</label>{play}<span class=\"of\">Step {0} of {total}</span></div></section>\n", p.no);
}
