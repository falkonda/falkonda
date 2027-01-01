use crate::Outcome;
use ecad_photo::design::Found;
use ecad_photo::job::{self, FOLDER, Job};
use ecad_photo::names::Kind;
use ecad_photo::questions::{self, Ask, Question, What};
use ecad_photo::whole::SizeFrom;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

/// An answer as it was typed.
enum Said {
    Yes(usize, bool),
    Name(usize, String),
    Kind(usize, Kind),
    /// Two pins by their names.
    Joined([String; 2], bool),
}

/// Makes a board and its schematic from pictures of both sides, or takes answers for one that was made so.
pub fn run(words: &[&str]) -> Outcome {
    let (mut files, mut to, mut name, mut said) = (Vec::new(), None, None, Vec::new());
    let mut about = ecad_photo::whole::Said::default();
    let mut words = words.iter();
    while let Some(&word) = words.next() {
        if !word.starts_with("--") {
            files.push(Path::new(word));
            continue;
        }
        let next = *words.next().ok_or_else(|| format!("{word} needs something behind it"))?;
        let pair = || next.split_once('=').ok_or_else(|| format!("{word} needs two things with = between them, not {next}"));
        let number = |n: &str| n.parse::<usize>().map_err(|_| format!("{n} is not the number of a question"));
        match word {
            "--to" => to = Some(PathBuf::from(next)),
            "--called" => name = Some(next.to_owned()),
            "--width" => about.width = Some(next.parse().ok().filter(|w| (1.0..2000.0).contains(w)).ok_or_else(|| format!("{next} is not a width in millimetres"))?),
            "--front-corners" | "--back-corners" => {
                let c = job::corners(next).ok_or("corners are eight numbers: x,y of each, going round from the top left, in points of the picture")?;
                about.corners[usize::from(word == "--back-corners")] = Some(c);
            }
            "--yes" | "--no" => {
                for n in next.split(',') {
                    said.push(Said::Yes(number(n)?, word == "--yes"));
                }
            }
            "--name" => said.push(Said::Name(number(pair()?.0)?, pair()?.1.to_owned())),
            "--kind" => {
                let (n, kind) = pair()?;
                let kind = Kind::of_word(kind).ok_or_else(|| format!("{kind} is no kind of part we know: {}", questions::KINDS.map(|k| k.1).join(", ")))?;
                said.push(Said::Kind(number(n)?, kind));
            }
            "--joined" | "--apart" => said.push(Said::Joined([pair()?.0.to_owned(), pair()?.1.to_owned()], word == "--joined")),
            _ => return Err(format!("unknown option {word}").into()),
        }
    }
    let (mut job, folder) = match files[..] {
        [folder] if folder.is_dir() => (Job::open(folder)?, to.unwrap_or_else(|| folder.to_owned())),
        [front] | [front, _] => {
            let job = Job::new(front, files.get(1).copied())?;
            let place = || ecad_formats::free_folder(front.parent().unwrap_or(Path::new("")), name.as_deref().unwrap_or(&job.name));
            let folder = to.unwrap_or_else(place);
            (job, folder)
        }
        _ => return Err("which pictures? One of the front and one of the back".into()),
    };
    if let Some(name) = name {
        job.name = name;
    }
    job.said.width = about.width.or(job.said.width);
    for (old, new) in job.said.corners.iter_mut().zip(about.corners) {
        *old = new.or(*old);
    }
    let mut found = job.run()?;
    if !said.is_empty() {
        let open = questions::open(&found, &job.answers);
        for s in said {
            let answer = taken(s, &open, &found)?;
            questions::add(&mut job.answers, answer);
        }
        found = found.again(&job.answers);
    }
    let saved = job.save(&found, &folder)?;
    let open = questions::open(&found, &job.answers);
    let pictures = pictures(&saved.project.folder, &open, &found)?;
    tell(&found, &saved, &open, &pictures);
    Ok(ExitCode::SUCCESS)
}

fn taken(said: Said, open: &[Question], found: &Found) -> Result<questions::Answer, String> {
    let nth = |n: usize| n.checked_sub(1).and_then(|i| open.get(i)).ok_or_else(|| format!("there is no question {n}"));
    match said {
        Said::Yes(n, yes) => nth(n)?.say(yes).ok_or_else(|| format!("question {n} takes no yes or no: say --kind {n}=resistor")),
        Said::Name(n, name) => match nth(n)? {
            q if matches!(q.ask, Ask::Name { .. } | Ask::Kind { .. }) && name.split_whitespace().count() == 1 => Ok(q.answer(What::Name(name))),
            _ => Err(format!("question {n} does not ask for a name")),
        },
        Said::Kind(n, kind) => match nth(n)? {
            q if matches!(q.ask, Ask::Kind { .. }) => Ok(q.answer(What::Kind(kind))),
            _ => Err(format!("question {n} does not ask for the kind of a part")),
        },
        Said::Joined([a, b], is) => {
            let pin = |n: &str| job::pin(found, n).ok_or_else(|| format!("there is no pin {n}: say it like R1.2"));
            let (a, b) = (pin(&a)?, pin(&b)?);
            Ok(questions::Answer { back: a.0, at: a.1, what: What::Joined { to: b, is } })
        }
    }
}

/// A picture for each question, in place of those from before.
fn pictures(folder: &Path, open: &[Question], found: &Found) -> std::io::Result<PathBuf> {
    let place = folder.join(FOLDER).join("questions");
    std::fs::create_dir_all(&place)?;
    for old in place.read_dir()?.flatten() {
        let path = old.path();
        if path.extension().is_some_and(|e| e == "png") && path.file_stem().is_some_and(|s| s.to_string_lossy().chars().all(|c| c.is_ascii_digit())) {
            std::fs::remove_file(path)?;
        }
    }
    for (n, q) in open.iter().enumerate() {
        std::fs::write(place.join(format!("{}.png", n + 1)), job::look(q, found).drawn().png())?;
    }
    Ok(place)
}

fn tell(found: &Found, saved: &job::Saved, open: &[Question], pictures: &Path) {
    let w = &found.whole;
    let from = match w.size_from {
        SizeFrom::Said => "as you said".to_owned(),
        SizeFrom::Rows(_) => "going by rows of pins 2.54 mm apart. Measure it, and say --width if it is another".to_owned(),
        SizeFrom::Nothing => "which is a guess. Measure the board and say --width".to_owned(),
    };
    println!("{}", saved.project.folder.display());
    if saved.is_beside {
        println!("You worked on the project from before, so this is a new one beside it.");
    }
    println!("{:.1} x {:.1} mm, {from}", w.w as f64 / w.per_mm, w.h as f64 / w.per_mm);
    print!("{}", saved.project.report);
    if open.is_empty() {
        println!("\nNo questions are open.");
        return;
    }
    println!("\nQuestions, with a picture of each in {}:", pictures.display());
    for (n, q) in open.iter().enumerate() {
        println!("  {:>3}  {}", n + 1, job::words(q, found));
    }
    println!("\nAnswer them like this: ecad photo \"{}\" --yes 1,2 --no 3", saved.project.folder.display());
    println!("A multimeter that beeps tells whether two pads are connected.");
}
