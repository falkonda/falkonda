//! Files that are cut off, have wrong bytes or make no sense must end in a sentence, and soon.
//! `DAMAGED=FOLDER cargo test ... -- --nocapture` tries others, and `TIMES` says how often.

use ecad_board::Board;
use ecad_fab::{ExcellonOptions, GerberOptions, Job, Stamp};
use ecad_gerber::{build, open, pack, sets};
use std::time::{Duration, Instant};

type Files = Vec<(String, Vec<u8>)>;

/// Numbers without a pattern, the same each time.
struct Dice(u64);

impl Dice {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n.max(1) as u64) as usize
    }
}

/// Damages one file in one of the ways that happen, and says how.
fn hurt(data: &mut Vec<u8>, dice: &mut Dice) -> String {
    let at = dice.below(data.len());
    match dice.below(6) {
        0 => {
            data.truncate(at);
            format!("cut off at {at}")
        }
        1 => {
            for _ in 0..8 {
                let i = dice.below(data.len());
                if let Some(b) = data.get_mut(i) {
                    *b = dice.0 as u8;
                }
            }
            "eight wrong bytes".to_owned()
        }
        2 => {
            // A digit more or less makes large numbers and others.
            for _ in 0..4 {
                let from = dice.below(data.len());
                if let Some(i) = data[from.min(data.len())..].iter().position(u8::is_ascii_digit) {
                    data.splice(from + i..from + i, *b"99999999");
                }
            }
            "large numbers".to_owned()
        }
        3 => {
            let len = dice.below(200);
            data.drain(at..(at + len).min(data.len()));
            format!("{len} bytes missing at {at}")
        }
        4 => {
            let len = dice.below(400);
            let own = data[at..(at + len).min(data.len())].to_vec();
            let to = dice.below(data.len());
            data.splice(to..to, own);
            format!("{len} bytes twice")
        }
        _ => {
            if let Some(b) = data.get_mut(at) {
                *b = b"%*DMXYGR0123456789-+.,$()"[dice.below(25)];
            }
            format!("one wrong letter at {at}")
        }
    }
}

fn own() -> Vec<(&'static str, Files)> {
    let board = Board::open(concat!(env!("CARGO_MANIFEST_DIR"), "/../app/courses/blinker.kicad_pcb").as_ref()).unwrap();
    let stamp = Stamp::at(0);
    let job = Job { board: &board, name: "x", stamp: &stamp };
    let texts = ecad_fab::gerbers(&job, &GerberOptions::to_make()).into_iter().chain(ecad_fab::excellon(&job, &ExcellonOptions::default()));
    let gerbers: Files = texts.map(|f| (f.name, f.text.into_bytes())).collect();
    let packed = ecad_exchange::odb(&job);
    let odb = pack::unpack(&packed.0, packed.1.clone()).unwrap();
    vec![("Gerber", gerbers), ("ODB++", odb), ("packed", vec![packed])]
}

#[test]
fn damaged_files_end_in_a_sentence() {
    let times: usize = std::env::var("TIMES").ok().and_then(|t| t.parse().ok()).unwrap_or(150);
    let mut all: Vec<(String, Files)> = own().into_iter().map(|(n, f)| (n.to_owned(), f)).collect();
    if let Ok(folder) = std::env::var("DAMAGED") {
        all.clear();
        for f in std::fs::read_dir(folder).unwrap().flatten().filter(|f| f.path().is_file()) {
            all.push((f.file_name().to_string_lossy().into_owned(), vec![(f.file_name().to_string_lossy().into_owned(), std::fs::read(f.path()).unwrap())]));
        }
    }
    let mut dice = Dice(0x9e37_79b9_7f4a_7c15);
    let mut bad = Vec::new();
    for (name, files) in &all {
        for _ in 0..times {
            let mut files = files.clone();
            let i = dice.below(files.len());
            let how = hurt(&mut files[i].1, &mut dice);
            let how = format!("{name}, {}: {how}", files[i].0);
            let start = Instant::now();
            let done = std::panic::catch_unwind(|| {
                let files: Files = files.into_iter().flat_map(|(n, d)| if pack::is_one(&d) { pack::unpack(&n, d).unwrap_or_default() } else { vec![(n, d)] }).collect();
                sets("x", &files).iter().map(|s| build::import(s).write()).count()
            });
            if done.is_err() || start.elapsed() > Duration::from_secs(10) {
                println!("BAD {how}, {:?}", start.elapsed());
                bad.push(format!("{how}, {:?}", start.elapsed()));
            }
        }
    }
    assert!(bad.is_empty(), "{} of them: {:#?}", bad.len(), &bad[..bad.len().min(20)]);
}

#[test]
fn what_is_wrong_is_said() {
    let folder = std::env::temp_dir().join(format!("ecad-damaged-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let says = |name: &str, data: &[u8]| {
        let path = folder.join(name);
        std::fs::write(&path, data).unwrap();
        match open::open(&path) {
            Ok(None) => "nothing".to_owned(),
            Ok(Some(all)) => format!("{:?}", all.iter().flat_map(|s| &s.remarks).map(|r| &r.1).collect::<Vec<_>>()),
            Err(e) => e.to_string(),
        }
    };
    assert_eq!(says("a.txt", b"Dear factory, please make ten boards."), "nothing");
    assert_eq!(says("b.zip", b"PK\x03\x04 and then nothing of use"), "nothing");
    println!("{}", says("empty.gtl", b"%FSLAX46Y46*%\n%MOMM*%\nM02*\n"));
    println!("{}", says("half.gtl", b"%FSLAX46Y46*%\n%MOMM*%\n%ADD10C,1*%\nD10*\nX1000000Y1000000D03*\nX20"));
    std::fs::remove_dir_all(&folder).unwrap();
}
