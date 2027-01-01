//! What is done with a chip at one click, from the cable to the running program.

use crate::link::{Found, Step, Tell};
use crate::load::{Load, save};
use crate::trouble::{Done, Trouble};
use crate::serial::Line;
use crate::ways::{How, Talk, Way, talks};
use ecad_bench::{Script, Teacher};
use ecad_mcu::Chip;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// What came of it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Told {
    pub found: Found,
    /// Bytes that were written or read.
    pub bytes: usize,
    /// The file with what was on the chip before. None if nobody asked for it, or if the chip was empty.
    pub kept: Option<PathBuf>,
}

/// Writes a program, checks it, and lets it run. With `keep` what is on the chip goes into that file before, and if that
/// fails nothing is written.
pub fn write(way: &Way, load: &Load, keep: Option<&Path>, tell: Tell) -> Done<Told> {
    begin(tell)?;
    if keep.is_some() && !way.can_read() {
        return Err(Trouble::CantRead("Write without keeping it, or take another way."));
    }
    let mut link = way.open(&load.chip)?;
    let mut kept = None;
    if let Some(to) = keep {
        let old = link.read(tell)?;
        if old.iter().any(|p| !p.1.is_empty()) {
            save(to, &old)?;
            kept = Some(to.to_owned());
        }
    }
    link.write(load, tell)?;
    tell(Step::Start, 0.0);
    link.start()?;
    Ok(Told { found: link.found().clone(), bytes: load.len(), kept })
}

/// Reads what is on the chip into a file. The chip stays as it is, and its program begins anew.
pub fn read(way: &Way, chip: &Chip, to: &Path, tell: Tell) -> Done<Told> {
    begin(tell)?;
    if !way.can_read() {
        return Err(Trouble::CantRead("Take another way."));
    }
    let mut link = way.open(chip)?;
    let old = link.read(tell)?;
    let bytes = old.iter().map(|p| p.1.len()).sum();
    if bytes > 0 {
        save(to, &old)?;
    }
    link.start()?;
    Ok(Told { found: link.found().clone(), bytes, kept: (bytes > 0).then(|| to.to_owned()) })
}

/// Opens a locked chip. Everything on it is gone after that.
pub fn unlock(way: &Way, chip: &Chip, tell: Tell) -> Done<Found> {
    begin(tell)?;
    let mut link = way.open(chip)?;
    match link.unlock(tell) {
        // It is open, and only has to be found again.
        Ok(()) | Err(Trouble::Again) => Ok(link.found().clone()),
        Err(e) => Err(e),
    }
}

fn begin(tell: Tell) -> Done<()> {
    if tell(Step::Connect, 0.0) { Ok(()) } else { Err(Trouble::Stopped { is_half: false }) }
}

/// The folder beside the project where old programs are kept.
pub const FOLDER: &str = "kept-programs";

/// A file that isn't there yet for what was on a chip. `day` is the date as it shall stand in the name.
pub fn place(project: &Path, part: &str, chip: &Chip, day: &str) -> PathBuf {
    let plain = |s: &str| s.chars().map(|c| if c.is_alphanumeric() || matches!(c, '-' | '.') { c } else { '-' }).collect::<String>();
    let name = format!("{}-{}-{}", plain(part), plain(chip.name()), plain(day));
    let folder = project.join(FOLDER);
    let all = std::iter::once(folder.join(format!("{name}.hex"))).chain((2..).map(|k| folder.join(format!("{name}-{k}.hex"))));
    all.into_iter().find(|p| !p.exists()).unwrap_or_default()
}

/// The programs that were kept for a part, the newest first.
pub fn kept_for(project: &Path, part: &str) -> Vec<PathBuf> {
    let Ok(all) = std::fs::read_dir(project.join(FOLDER)) else { return Vec::new() };
    let start = format!("{part}-");
    let mut own: Vec<_> = all
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with(&start) && e.path().extension().is_some_and(|x| x == "hex"))
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .collect();
    own.sort_by(|a, b| b.cmp(a));
    own.into_iter().map(|e| e.1).collect()
}

/// The port at which the program can be talked to after it was started. One that the chip makes itself comes back after
/// a moment, perhaps under another name.
pub fn talk_after(way: &Way, chosen: Option<&Talk>) -> Option<Talk> {
    let until = Instant::now() + Duration::from_secs(5);
    let own = way.port();
    if way.is_stand_in() {
        return own;
    }
    loop {
        let all = talks(None);
        let is_there = |t: &&Talk| all.iter().any(|a| a.key() == t.key());
        if let Some(talk) = chosen.or(own.as_ref()).filter(is_there) {
            return Some(talk.clone());
        }
        // After its own loader a chip gets a new port. One alone can only be that.
        if let ([one], How::Usb, true) = (&all[..], way.how, chosen.is_none()) {
            return Some(one.clone());
        }
        if Instant::now() > until {
            return None;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

/// Puts the files of a program in Python onto a chip that runs MicroPython, as its own tool does it, and starts them.
pub fn teach(talk: &Talk, scripts: &[Script], tell: Tell) -> Done<()> {
    let mut line = talk.open(115_200)?;
    teach_by(&mut *line, scripts, tell)
}

fn teach_by(line: &mut dyn Line, scripts: &[Script], tell: Tell) -> Done<()> {
    let begun = Instant::now();
    let mut teacher = Teacher::new(0, scripts, 0.0);
    // Whatever runs there stops and listens.
    let mut says = b"\x02\r\x03\x03".to_vec();
    loop {
        if !says.is_empty() {
            line.send(&says).map_err(Trouble::amid)?;
        }
        let said = line.get(4096, Duration::from_millis(20)).map_err(Trouble::amid)?;
        let (next, end) = teacher.go_on(begun.elapsed().as_secs_f64(), &said, false);
        says = next;
        if let Some(rest) = end {
            let rest = String::from_utf8_lossy(&rest).into_owned();
            return match rest.split_once("couldn't be put on it: ") {
                Some((_, why)) => Err(Trouble::Files(why.trim().to_owned())),
                None => Ok(()),
            };
        }
        if !tell(Step::Files, teacher.done() as f32) {
            return Err(Trouble::Stopped { is_half: true });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A port at which MicroPython listens, as far as it matters here.
    #[derive(Default)]
    struct Python {
        out: Vec<u8>,
        files: Vec<String>,
        is_full: bool,
    }

    impl Line for Python {
        fn send(&mut self, bytes: &[u8]) -> Done<()> {
            let answer: &[u8] = match bytes {
                [2, b'\r', 3, 3] | [2] => b"\r\n>>> ",
                [1] => b"raw REPL; CTRL-B to exit\r\n>",
                [4] => b"\r\nMPY: soft reboot\r\nhello",
                _ if self.is_full && bytes.starts_with(b"f.write") => b"OK\x04OSError: 28\r\n\x04>",
                _ => b"OK\x04\x04>",
            };
            if bytes.starts_with(b"f=open") {
                self.files.push(String::from_utf8_lossy(bytes).into_owned());
            }
            self.out.extend(answer);
            Ok(())
        }

        fn get(&mut self, _: usize, _: Duration) -> Done<Vec<u8>> {
            Ok(std::mem::take(&mut self.out))
        }

        fn pull(&mut self, _: bool, _: bool) -> Done<()> {
            Ok(())
        }

        fn set(&mut self, _: u32, _: bool) -> Done<()> {
            Ok(())
        }

        fn clear(&mut self) -> Done<()> {
            Ok(())
        }

        fn pause(&mut self, _: Duration) {}
    }

    #[test]
    fn python_files_go_over_the_port() {
        let scripts = [("lib/a.py".to_owned(), vec![b'x'; 600]), ("main.py".to_owned(), b"import a".to_vec())];
        let mut line = Python::default();
        teach_by(&mut line, &scripts, &mut |step, _| step == Step::Files).unwrap();
        assert_eq!(line.files.len(), 2);
        let mut line = Python { is_full: true, ..Python::default() };
        let why = teach_by(&mut line, &scripts, &mut |_, _| true).unwrap_err().to_string();
        assert!(why.contains("didn't take the files: OSError: 28."), "{why}");
    }

    #[test]
    fn old_programs_get_names_of_their_own() {
        let folder = std::env::temp_dir().join(format!("falkonda-names-{}", std::process::id()));
        let chip = Chip::of("STM32F103C8T6").unwrap();
        let first = place(&folder, "U1", &chip, "2027-01-01 10:30");
        assert!(first.ends_with(format!("{FOLDER}/U1-{}-2027-01-01-10-30.hex", chip.name())), "{first:?}");
        save(&first, &[(0x0800_0000, vec![1])]).unwrap();
        let second = place(&folder, "U1", &chip, "2027-01-01 10:30");
        assert!(second.to_string_lossy().ends_with("10-30-2.hex"));
        assert_eq!(kept_for(&folder, "U1"), [first]);
        std::fs::remove_dir_all(folder).unwrap();
    }
}
