//! The file: a head, then a line for each event. What belongs together stands together, sorted by random ids, so two
//! people rarely write at the same line. If they do, all lines of both are right.

use crate::place::{Half, On, Place, Where};
use crate::{Event, How, Remarks, What, path_for};
use ecad_geom::{Pt, pt};
use ecad_sexpr::{Doc, NodeId, escape};
use std::fmt;
use std::path::{Path, PathBuf};

const HEAD: &str = "(falkonda_remarks (version 1))";
/// What git writes where it leaves it to a person.
const CLASH: [&str; 4] = ["<<<<<<<", "|||||||", "=======", ">>>>>>>"];
/// How git puts both sides together by itself.
const RULE: &str = "*.remarks merge=union";

#[derive(Debug)]
pub enum Trouble {
    Read(PathBuf, std::io::Error),
    Write(PathBuf, std::io::Error),
    /// Another kind of file has this name.
    Other(PathBuf),
}

impl fmt::Display for Trouble {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Trouble::Read(p, e) => write!(f, "{} cannot be read: {e}", p.display()),
            Trouble::Write(p, e) => write!(f, "{} cannot be written: {e}", p.display()),
            Trouble::Other(p) => write!(f, "{} is not a file of remarks, so nothing is written to it", p.display()),
        }
    }
}

impl std::error::Error for Trouble {}

fn mm(nm: i32) -> String {
    let mut out = format!("{:.6}", f64::from(nm) / 1e6);
    out.truncate(out.trim_end_matches('0').trim_end_matches('.').len());
    if out == "-0" { "0".to_owned() } else { out }
}

fn quoted(text: &str) -> String {
    format!("\"{}\"", escape(text))
}

fn half(h: Half) -> &'static str {
    match h {
        Half::Schematic => "schematic",
        Half::Board => "board",
    }
}

fn line(e: &Event) -> String {
    let mut out = String::new();
    let (kind, own) = match &e.what {
        What::Remark { place, text } => {
            if let Some(p) = place {
                let on = match &p.on {
                    Where::Front => "front".to_owned(),
                    Where::Back => "back".to_owned(),
                    Where::Page(file) => format!("page {}", quoted(file)),
                };
                out += &format!(" (at {} {} {on})", mm(p.at.x), mm(p.at.y));
                if let Some(o) = &p.with {
                    out += &format!(" (with {} {} {} {})", quoted(&o.id), quoted(&o.name), mm(o.off.x), mm(o.off.y));
                }
            }
            ("remark", format!("{out} {}", quoted(text)))
        }
        What::Answer { to, text } => ("answer", format!(" (to {}) {}", quoted(to), quoted(text))),
        What::Done { to, is_done } => ("done", format!(" (to {}) {}", quoted(to), if *is_done { "yes" } else { "no" })),
        What::Away { to, is_away } => ("away", format!(" (to {}) {}", quoted(to), if *is_away { "yes" } else { "no" })),
        What::Point { half: h, text } => ("point", format!(" (for {}) {}", half(*h), quoted(text))),
        What::Tick { to, how, seen, text } => {
            ("tick", format!(" (to {}) (how {}) (seen {}) {}", quoted(to), how.word(), quoted(seen), quoted(text)))
        }
    };
    format!("({kind} {} (by {}) (time {}){own})", quoted(&e.id), quoted(&e.by), quoted(&e.time))
}

fn event(text: &str) -> Option<Event> {
    let doc = Doc::parse(text).ok()?;
    let root = doc.root();
    let words = |n: NodeId| doc.args(n).map(|a| doc.text(a).into_owned()).collect::<Vec<_>>();
    let field = |name: &str| words(doc.find(root, name)?).into_iter().next();
    let kind = doc.head(root)?;
    let id = doc.text(doc.arg(root, 0)?).into_owned();
    let last = || Some(doc.text(doc.args(root).last()?).into_owned());
    let nm = |w: &String| Some((w.parse::<f64>().ok().filter(|v| v.abs() < 2147.0)? * 1e6).round() as i32);
    let what = match kind {
        "remark" => {
            let with = || {
                let [id, name, x, y] = <[String; 4]>::try_from(words(doc.find(root, "with")?)).ok()?;
                Some(On { id, name, off: pt(nm(&x)?, nm(&y)?) })
            };
            let place = match doc.find(root, "at").map(words) {
                None => None,
                Some(w) => {
                    let at: Pt = pt(nm(w.first()?)?, nm(w.get(1)?)?);
                    let on = match w.get(2)?.as_str() {
                        "front" => Where::Front,
                        "back" => Where::Back,
                        "page" => Where::Page(w.get(3)?.clone()),
                        _ => return None,
                    };
                    Some(Place { on, at, with: with() })
                }
            };
            What::Remark { place, text: last()? }
        }
        "answer" => What::Answer { to: field("to")?, text: last()? },
        "done" => What::Done { to: field("to")?, is_done: last()? == "yes" },
        "away" => What::Away { to: field("to")?, is_away: last()? == "yes" },
        "point" => {
            let half = if field("for")? == "schematic" { Half::Schematic } else { Half::Board };
            What::Point { half, text: last()? }
        }
        "tick" => {
            let how = How::ALL.into_iter().find(|h| Some(h.word()) == field("how").as_deref())?;
            What::Tick { to: field("to")?, how, seen: field("seen")?, text: last()? }
        }
        _ => return None,
    };
    Some(Event { id, by: field("by")?, time: field("time")?, what })
}

impl Remarks {
    /// Reads what [`Remarks::write`] wrote. If git left both sides in it, both count.
    pub fn parse(text: &str) -> Remarks {
        let mut out = Remarks::default();
        for own in text.lines().map(str::trim_end) {
            if own.is_empty() || own.starts_with("(falkonda_remarks") || CLASH.iter().any(|c| own.starts_with(c)) {
                continue;
            }
            match event(own) {
                Some(e) => out.put(e),
                None if !out.others.iter().any(|o| o == own) => out.others.push(own.to_owned()),
                None => {}
            }
        }
        out
    }

    pub fn write(&self) -> String {
        let mut events: Vec<&Event> = self.events.iter().collect();
        events.sort_by_key(|e| (e.about(), &e.time, &e.id));
        let lines = events.into_iter().map(line).chain(self.others.iter().cloned());
        std::iter::once(HEAD.to_owned()).chain(lines).map(|l| l + "\n").collect()
    }

    /// Reads those of a design. There are none if there is no file.
    pub fn load(design: &Path) -> Result<Remarks, Trouble> {
        let path = path_for(design);
        match std::fs::read_to_string(&path) {
            Ok(text) if text.trim().is_empty() => Ok(Remarks::default()),
            Ok(text) if text.contains("(falkonda_remarks") => Ok(Remarks::parse(&text)),
            Ok(_) => Err(Trouble::Other(path)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Remarks::default()),
            Err(e) => Err(Trouble::Read(path, e)),
        }
    }

    /// Adds something to the file at once, together with what others may have written there since.
    pub fn add(&mut self, design: &Path, event: Event) -> Result<(), Trouble> {
        let mut now = Remarks::load(design)?;
        now.put_last(event);
        let path = path_for(design);
        let unwritten = |e| Trouble::Write(path.clone(), e);
        if !path.exists() {
            // It works without, but then a person has to say that both sides are right.
            _ = teach_git(&path);
        }
        // Never half a file, whatever happens.
        let part = path.with_extension(format!("remarks-{}", std::process::id()));
        std::fs::write(&part, now.write()).map_err(unwritten)?;
        if let Err(e) = std::fs::rename(&part, &path) {
            _ = std::fs::remove_file(&part);
            return Err(unwritten(e));
        }
        *self = now;
        Ok(())
    }
}

/// Tells git to keep the lines of both sides, if this is in a repository. Says which file was written for that.
pub fn teach_git(within: &Path) -> std::io::Result<Option<PathBuf>> {
    let within = std::path::absolute(within)?;
    let Some(top) = within.ancestors().skip(1).find(|p| p.join(".git").exists()) else { return Ok(None) };
    let file = top.join(".gitattributes");
    let mut text = match std::fs::read_to_string(&file) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e),
    };
    if text.lines().any(|l| l.trim_start().starts_with("*.remarks ")) {
        return Ok(None);
    }
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    std::fs::write(&file, text + RULE + "\n")?;
    Ok(Some(file))
}
