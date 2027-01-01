//! Pictures, what people said about them, and the project that is made of both. The pictures and all answers stay in the
//! project, so that questions can be answered on another day.

use crate::design::{Found, design};
use crate::pic::Pic;
use crate::pieces::P;
use crate::plane::Spot;
use crate::questions::{self, Answer, Ask, Question};
use crate::whole::Said;
use ecad_formats::Imported;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

/// In the folder of the project.
pub const FOLDER: &str = "pictures";
pub const SAID: &str = "said.txt";

const HEAD: &str = "What was said about the pictures of this board. Falkonda reads it when it makes the board again: ecad photo FOLDER";

#[derive(Clone, Default)]
pub struct Job {
    pub name: String,
    /// Front and back: the name of the file, and what is in it.
    pub pictures: [Option<(String, Vec<u8>)>; 2],
    pub said: Said,
    pub answers: Vec<Answer>,
    /// The files that were made of them, to know later if somebody worked on them.
    made: Vec<(String, u64)>,
}

/// Where the project went.
pub struct Saved {
    pub project: Imported,
    /// Somebody worked on the project from before. So it was left as it is, and this is a new one beside it.
    pub is_beside: bool,
}

/// FNV-1a, which is the same in every version of the program.
fn sum(data: &[u8]) -> u64 {
    data.iter().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3))
}

/// What a file name says about the side: true for the back.
pub fn side_of(path: &Path) -> Option<bool> {
    let name = path.file_stem()?.to_string_lossy().to_lowercase();
    let has = |words: &[&str]| name.split(|c: char| !c.is_alphabetic()).any(|w| words.contains(&w));
    match (has(&["back", "bottom", "rear", "solder", "bot", "b"]), has(&["front", "top", "f"])) {
        (true, false) => Some(true),
        (false, true) => Some(false),
        _ => None,
    }
}

/// A name for the project: that of the picture without its side.
pub fn name_of(path: &Path) -> String {
    let stem = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let is_side = |w: &str| ["front", "top", "back", "bottom", "rear", "photo", "scan"].contains(&w.to_lowercase().as_str());
    let words: Vec<&str> = stem.split(['-', '_', ' ', '.']).filter(|w| !w.is_empty() && !is_side(w)).collect();
    if words.is_empty() { "board from pictures".to_owned() } else { words.join("-") }
}

/// Whether a file is a picture we can read.
pub fn is_picture(path: &Path) -> bool {
    let ending = path.extension().unwrap_or_default().to_string_lossy().to_lowercase();
    ["jpg", "jpeg", "png", "bmp", "webp", "gif"].contains(&ending.as_str())
}

impl Job {
    pub fn new(front: &Path, back: Option<&Path>) -> io::Result<Job> {
        let mut job = Job { name: name_of(front), ..Job::default() };
        for (slot, path) in job.pictures.iter_mut().zip([Some(front), back]) {
            if let Some(path) = path {
                let data = std::fs::read(path).map_err(|e| io::Error::new(e.kind(), format!("{}: {e}", path.display())))?;
                *slot = Some((path.file_name().unwrap_or_default().to_string_lossy().into_owned(), data));
            }
        }
        Ok(job)
    }

    /// Whether a project was made of pictures.
    pub fn is_in(folder: &Path) -> bool {
        folder.join(FOLDER).join(SAID).is_file()
    }

    /// The pictures and answers of a project.
    pub fn open(folder: &Path) -> Result<Job, String> {
        let place = folder.join(FOLDER);
        let text = std::fs::read_to_string(place.join(SAID)).map_err(|e| format!("{} was not made of pictures: {e}", folder.display()))?;
        let mut job = Job::default();
        let mut rest = String::new();
        for line in text.lines().filter(|l| !l.starts_with('#')) {
            let (word, what) = line.split_once(' ').unwrap_or((line, ""));
            match word {
                "name" => what.clone_into(&mut job.name),
                "picture" => {
                    let (side, file) = what.split_once(' ').ok_or_else(|| format!("{SAID}: {line}"))?;
                    // Only what lies beside it.
                    let name = Path::new(file).file_name().ok_or_else(|| format!("{SAID}: {line}"))?;
                    let data = std::fs::read(place.join(name)).map_err(|e| format!("{file}: {e}"))?;
                    job.pictures[usize::from(side == "back")] = Some((file.to_owned(), data));
                }
                "width" => job.said.width = what.parse().ok().filter(|w| *w > 0.0),
                "corners" => {
                    let (side, all) = what.split_once(' ').ok_or_else(|| format!("{SAID}: {line}"))?;
                    job.said.corners[usize::from(side == "back")] = corners(all);
                }
                "made" => job.made.extend(what.split_once(' ').and_then(|(h, file)| Some((file.to_owned(), u64::from_str_radix(h, 16).ok()?)))),
                _ => rest += &format!("{line}\n"),
            }
        }
        let (answers, wrong) = questions::parsed(&rest);
        if let Some(line) = wrong.first() {
            return Err(format!("{SAID} has a line nobody understands: {line}"));
        }
        job.answers = answers;
        Ok(job)
    }

    pub fn run(&self) -> Result<Found, String> {
        let read = |n: usize| self.pictures[n].as_ref().map(|(name, data)| Pic::read(data).map_err(|e| format!("{name}: {e}"))).transpose();
        let (front, back) = rayon::join(|| read(0), || read(1));
        let front = front?.ok_or("a picture of the front is needed")?;
        design(&self.name, &front, back?.as_ref(), &self.said, &self.answers)
    }

    fn text(&self) -> String {
        let mut out = format!("# {HEAD}\nname {}\n", self.name);
        for (side, p) in ["front", "back"].iter().zip(&self.pictures) {
            if let Some((name, _)) = p {
                out += &format!("picture {side} {name}\n");
            }
        }
        if let Some(w) = self.said.width {
            out += &format!("width {w}\n");
        }
        for (side, c) in ["front", "back"].iter().zip(&self.said.corners) {
            if let Some(c) = c {
                let c: Vec<String> = c.iter().map(|p| format!("{:.1} {:.1}", p.0, p.1)).collect();
                out += &format!("corners {side} {}\n", c.join(" "));
            }
        }
        for (file, sum) in &self.made {
            out += &format!("made {sum:016x} {file}\n");
        }
        out + &questions::written(&self.answers)
    }

    /// Whether the files of the project are as we wrote them.
    fn is_untouched(&self, folder: &Path) -> bool {
        !self.made.is_empty() && self.made.iter().all(|(file, was)| std::fs::read(folder.join(file)).is_ok_and(|d| sum(&d) == *was))
    }

    /// Writes the project, with the pictures and the answers in it. Work of people on one from before is never written over.
    pub fn save(&mut self, found: &Found, folder: &Path) -> io::Result<Saved> {
        let is_there = folder.read_dir().is_ok_and(|mut all| all.next().is_some());
        let before = Job::is_in(folder).then(|| Job::open(folder).ok()).flatten();
        let is_beside = before.as_ref().is_some_and(|b| !b.is_untouched(folder));
        if is_there && before.is_none() {
            return Err(io::Error::new(ErrorKind::AlreadyExists, format!("{} is not empty", folder.display())));
        }
        let folder = match is_beside {
            true => ecad_formats::free_folder(folder.parent().unwrap_or(Path::new("")), &folder.file_name().unwrap_or_default().to_string_lossy()),
            false => folder.to_owned(),
        };
        let project = ecad_formats::keep(found.import.clone(), &folder)?;
        let stem = project.project.with_extension("");
        self.made.clear();
        for ending in ["kicad_sch", "kicad_pcb"] {
            let file = stem.with_extension(ending);
            let name = file.file_name().unwrap_or_default().to_string_lossy().into_owned();
            self.made.push((name, sum(&std::fs::read(file)?)));
        }
        let place = folder.join(FOLDER);
        std::fs::create_dir_all(&place)?;
        // Two pictures can have one name in different folders.
        if let [Some(a), Some(b)] = &mut self.pictures && a.0 == b.0 {
            (a.0, b.0) = (format!("front-{}", a.0), format!("back-{}", b.0));
        }
        let mut files: Vec<(PathBuf, &[u8])> = self.pictures.iter().flatten().map(|(name, data)| (place.join(name), data.as_slice())).collect();
        let text = self.text();
        files.push((place.join(SAID), text.as_bytes()));
        ecad_save::write_all(&files)?;
        Ok(Saved { project, is_beside })
    }
}

/// Where a pin such as U1.7 is.
pub fn pin(f: &Found, name: &str) -> Option<(bool, P)> {
    let (part, number) = name.rsplit_once('.')?;
    let k = f.names.parts.iter().position(|p| p.reference.eq_ignore_ascii_case(part))?;
    let p = &f.parts[k];
    let (i, _) = p.pads.iter().find(|(_, n)| n == number)?;
    Some((p.back, f.pieces.pads[*i].at))
}

/// Four corners from eight numbers.
pub fn corners(text: &str) -> Option<[Spot; 4]> {
    let n: Vec<f64> = text.split([' ', ',']).filter(|w| !w.is_empty()).map(str::parse).collect::<Result<_, _>>().ok()?;
    (n.len() == 8).then(|| [(n[0], n[1]), (n[2], n[3]), (n[4], n[5]), (n[6], n[7])])
}

/// A question in words.
pub fn words(q: &Question, f: &Found) -> String {
    let name = |k: usize| &f.names.parts[k].reference;
    match &q.ask {
        Ask::Joined { taken, names: [a, b], .. } => format!("Is {a} connected to {b}? It looks like {}", if *taken { "yes" } else { "no" }),
        Ask::Name { read, .. } => format!("Is this part {read}?"),
        Ask::Kind { part } => format!("What kind of part is {}?", name(*part)),
        Ask::Turn { part } => format!("Is pin 1 of {} at the white dot?", name(*part)),
    }
}

/// What a question is about: from the picture of its side, as one sees it with that side up.
pub struct Look {
    pub pic: Pic,
    /// What to mark, in points of the picture.
    pub marks: Vec<(P, Mark)>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mark {
    /// What is asked about.
    End,
    /// Where it can't be seen well.
    Doubt,
    Pin1,
}

/// So much around what is asked about, in millimetres.
const AROUND: f64 = 3.0;
const LEAST: f64 = 12.0;

pub fn look(q: &Question, f: &Found) -> Look {
    let w = &f.whole;
    let layer = usize::from(q.back).min(w.sides.len() - 1);
    let mut marks = Vec::new();
    match &q.ask {
        Ask::Joined { pads, .. } => marks.extend([(pads[0].1, Mark::End), (pads[1].1, Mark::End), (q.at, Mark::Doubt)]),
        Ask::Turn { part } => {
            let p = &f.parts[*part];
            marks.extend(p.pads.iter().map(|(i, n)| (f.pieces.pads[*i].at, if n == "1" { Mark::Pin1 } else { Mark::End })));
        }
        Ask::Name { part, .. } | Ask::Kind { part } => marks.extend(f.parts[*part].pads.iter().map(|(i, _)| (f.pieces.pads[*i].at, Mark::End))),
    }
    let span = |of: fn(P) -> f64, all: f64| {
        let (a, b) = marks.iter().map(|m| of(m.0)).fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(v), b.max(v)));
        let half = ((b - a) / 2.0 + AROUND).max(LEAST / 2.0);
        let middle = (a + b) / 2.0;
        (((middle - half) * w.per_mm).clamp(0.0, all) as usize, ((middle + half) * w.per_mm).clamp(0.0, all) as usize)
    };
    let (x0, x1) = span(|p| p.0, w.w as f64);
    let (y0, y1) = span(|p| p.1, w.h as f64);
    let from = &w.sides[layer].pic;
    let mut pic = Pic::new(x1 - x0, y1 - y0);
    for y in y0..y1 {
        for x in x0..x1 {
            let to = if q.back { x1 - 1 - x } else { x - x0 };
            pic.px[(y - y0) * (x1 - x0) + to] = from.px[y * w.w + x];
        }
    }
    for m in &mut marks {
        let x = m.0.0 * w.per_mm - x0 as f64;
        m.0 = (if q.back { (x1 - x0) as f64 - x } else { x }, m.0.1 * w.per_mm - y0 as f64);
    }
    Look { pic, marks }
}

impl Look {
    /// The picture with rings drawn into it: yellow for what is asked about, blue for where it can't be seen well, and a white dot at
    /// pin 1.
    pub fn drawn(mut self) -> Pic {
        let unit = (self.pic.w.max(self.pic.h) as f64 / 60.0).max(3.0);
        for (at, mark) in &self.marks {
            let (from, to, color) = match mark {
                Mark::End => (unit * 1.2, unit * 1.6, [1.0, 0.7, 0.0]),
                Mark::Doubt => (unit * 2.0, unit * 2.4, [0.0, 0.5, 1.0]),
                Mark::Pin1 => (0.0, unit * 0.8, [1.0, 1.0, 1.0]),
            };
            for y in (at.1 - to - 2.0).max(0.0) as usize..((at.1 + to + 2.0) as usize).min(self.pic.h) {
                for x in (at.0 - to - 2.0).max(0.0) as usize..((at.0 + to + 2.0) as usize).min(self.pic.w) {
                    let r = (x as f64 + 0.5 - at.0).hypot(y as f64 + 0.5 - at.1);
                    let i = y * self.pic.w + x;
                    if r >= from && r <= to {
                        self.pic.px[i] = color;
                    } else if r >= from - 2.0 && r <= to + 2.0 && r > 0.5 {
                        self.pic.px[i] = [0.0; 3];
                    }
                }
            }
        }
        self.pic
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_say_side_and_board() {
        assert_eq!(side_of(Path::new("a/Radio-Front.jpg")), Some(false));
        assert_eq!(side_of(Path::new("radio_bottom.png")), Some(true));
        assert_eq!(side_of(Path::new("IMG_2231.jpg")), None);
        assert_eq!(name_of(Path::new("old radio front.jpg")), "old-radio");
        assert_eq!(name_of(Path::new("front.jpg")), "board from pictures");
    }

    #[test]
    fn what_was_said_comes_back() {
        let dir = std::env::temp_dir().join(format!("ecad-photo-job-{}", std::process::id()));
        std::fs::create_dir_all(dir.join(FOLDER)).unwrap();
        let mut job = Job { name: "old radio".to_owned(), ..Job::default() };
        job.pictures[1] = Some(("my back.jpg".to_owned(), vec![1, 2, 3]));
        job.said.width = Some(61.5);
        job.said.corners[0] = corners("1,2 30,2 30,40 1,40");
        job.answers = questions::parsed("front 1.25 30.50 name R12\n").0;
        std::fs::write(dir.join(FOLDER).join("my back.jpg"), [1, 2, 3]).unwrap();
        std::fs::write(dir.join(FOLDER).join(SAID), job.text()).unwrap();
        let again = Job::open(&dir).unwrap();
        assert_eq!(again.text(), job.text());
        assert_eq!(again.pictures, job.pictures);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
