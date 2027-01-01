//! The guide for people, beside what it is about. Its words are those of `docs/guide`, so they are written once.
use ecad_say::{Said, say};
use crate::kit::*;
use crate::theme::*;
use crate::view::V;
use app_ui::el::{Put, col, row};

const PICTURES: &str = include_str!("../../../docs/guide/pictures-and-videos.md");
/// The headings in the file, and what stands on the switch.
const CHAPTERS: [(Said, Said); 3] = [(say!("Make a picture"), say!("Picture")), (say!("Make a product video"), say!("Product video")), (say!("Add your own clips, a voice and moving words"), say!("Clips, voice"))];
const MORE: &str = "Good to know";

#[derive(Clone, Copy, Debug, PartialEq)]
enum Line<'a> { Step(&'a str, &'a str), Point(&'a str), Words(&'a str) }

/// The names of buttons in the guide, for a test that looks for them.
#[cfg(test)]
pub fn names() -> Vec<&'static str> { PICTURES.lines().filter(|l| l.starts_with(|c: char| c.is_ascii_digit())).flat_map(|l| l.split("**").skip(1).step_by(2)).collect() }

/// What stands under a heading. Pictures are left out: the page itself is beside it.
fn chapter<'a>(text: &'a str, name: &str) -> Vec<Line<'a>> {
    text.lines().skip_while(|l| l.strip_prefix("## ") != Some(name)).skip(1).take_while(|l| !l.starts_with("## ")).filter(|l| !l.is_empty() && !l.starts_with("![")).map(|l| {
        if let Some(l) = l.strip_prefix("- ") { return Line::Point(l); }
        match l.split_once(". ") { Some((n, l)) if n.bytes().all(|b| b.is_ascii_digit()) => Line::Step(n, l), _ => Line::Words(l) }
    }).collect()
}

/// At the top of the column on the left: one chapter and what is good to know.
pub fn beside(v: &V<'_>, now: usize) -> El {
    let t = v.t;
    let say = |l: Line<'_>| match l {
        Line::Step(n, s) => row().align(Put::Start).gap(8.0).kid(text_of(n, t)).kid(marked(s, body(), t.ink2, t.ink).wrap().grow(1.0)),
        Line::Point(s) | Line::Words(s) => marked(s, size(14.0), t.ink2, t.ink).wrap(),
    };
    let list = |name: &str| chapter(PICTURES, name).into_iter().map(say).collect::<Vec<_>>();
    let ways = CHAPTERS.iter().enumerate().map(|(i, c)| (None, c.1.clone(), i == now, act(move |a| a.pic_guide(Some(i))))).collect();
    col().id("guide").pads(0.0, 16.0, 14.0, 16.0)
        .kid(row().min_h(40.0).pads(6.0, 0.0, 4.0, 0.0).kid(line(say!("Step by step"), size(14.0).weight(600), t.ink2).grow(1.0)).kid(ib_small(t, "close", false, act(|a| a.pic_guide(None))).tip(say!("Close the guide"), "", "")))
        .kid(seg_words(t, "guide", ways))
        .kid(col().gap(9.0).pads(12.0, 0.0, 6.0, 0.0).kids(list(CHAPTERS[now.min(CHAPTERS.len() - 1)].0.english())))
        .kid(label(t, MORE)).kid(col().gap(7.0).kids(list(MORE)))
}
fn text_of(n: &str, t: T) -> El { line(n, mid().even(), t.blue_ink).w(12.0).shrink(0.0) }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_chapter_has_its_steps() {
        for c in CHAPTERS {
            let l = chapter(PICTURES, c.0.english());
            assert_eq!(l.len(), 6, "{l:?}");
            for (i, l) in l.iter().enumerate() { assert!(matches!(l, Line::Step(n, _) if *n == (i + 1).to_string()), "{l:?}"); }
        }
        let l = chapter(PICTURES, MORE);
        assert!(l.len() > 4 && l.iter().all(|l| matches!(l, Line::Point(_))), "{l:?}");
    }
}
