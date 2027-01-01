//! Finds out what kind of file it is, and reads it.

use ecad_say::{Said, say};
use crate::curve::{Channel, Measured};
use crate::{sigrok, sound, table, vcd};
use std::fs;
use std::path::{Path, PathBuf};

/// How files of instruments end.
pub const ENDINGS: [&str; 6] = ["csv", "txt", "tsv", "vcd", "sr", "wav"];
/// No instrument writes a file that is larger and that anybody could look at.
const LARGEST: u64 = 2 << 30;
const HEAD: usize = 1 << 14;

/// What a file may not say.
#[derive(Clone, Default, Debug)]
pub struct Settings {
    /// Seconds from one value to the next.
    pub step: Option<f64>,
}

/// Gives the texts of files that may hold the head of another one.
pub(crate) type Beside<'a> = &'a dyn Fn(&Path) -> Vec<String>;

/// Reads a file of an oscilloscope or a logic analyser. If it can't, it says why in a sentence.
pub fn open(path: &Path, settings: &Settings) -> Result<Measured, Said> {
    let name = path.file_name().unwrap_or(path.as_os_str()).to_string_lossy();
    let size = fs::metadata(path).map_err(|e| say!("{name} can't be opened: {e}."))?.len();
    if size > LARGEST {
        return Err(say!("{name} is larger than 2 GB. Save a shorter part of the measurement."));
    }
    let data = fs::read(path).map_err(|e| say!("{name} can't be read: {e}."))?;
    // R&S writes `NAME.csv` with the head and `NAME.Wfm.csv` with the numbers.
    let beside = |path: &Path| {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let bare = ["Wfm.", "wfm."].iter().find(|w| name.contains(**w)).map(|w| path.with_file_name(name.replacen(w, "", 1)));
        let text = |p: PathBuf| fs::read(p).ok().map(|d| decoded(&d));
        bare.into_iter().filter_map(text).collect()
    };
    read(&data, path, &beside, settings).map_err(|why| say!("{name}: {why}"))
}

/// Reads the content of such a file.
pub fn read(data: &[u8], path: &Path, beside: &dyn Fn(&Path) -> Vec<String>, settings: &Settings) -> Result<Measured, Said> {
    if data.is_empty() {
        return Err(say!("This file is empty."));
    }
    let mut out = match () {
        () if data.starts_with(b"PK\x03\x04") => sigrok::read(data)?,
        () if data.starts_with(b"RIFF") => sound::read(data)?,
        () => {
            let is_text = data.starts_with(&[0xff, 0xfe]) || data.starts_with(&[0xfe, 0xff]) || !data[..data.len().min(HEAD)].contains(&0);
            if !is_text {
                return Err(say!("This is no text and none of the files that can be read here. Save the measurement as CSV, please."));
            }
            let text = decoded(data);
            if vcd::is_one(&text) { vcd::read(&text)? } else { table::read(&text, path, beside, settings)? }
        }
    };
    if out.channels.iter().all(|c| c.curve.len() < 2) {
        return Err(say!("There are no measured values in this file."));
    }
    unique(&mut out.channels);
    Ok(out)
}

/// Whether a file is of an instrument, from its name and its first bytes.
pub fn is_one(path: &Path, head: &[u8]) -> bool {
    let ending = path.extension().unwrap_or_default().to_string_lossy().to_lowercase();
    if !ENDINGS.contains(&ending.as_str()) {
        return false;
    }
    match ending.as_str() {
        "sr" => head.starts_with(b"PK"),
        "wav" => head.starts_with(b"RIFF"),
        _ => {
            let text = decoded(head);
            vcd::is_one(&text) || table::is_one(&text)
        }
    }
}

/// Text in the usual ways to write it.
fn decoded(data: &[u8]) -> String {
    let wide = |of: fn([u8; 2]) -> u16| String::from_utf16_lossy(&data[2..].as_chunks::<2>().0.iter().map(|c| of(*c)).collect::<Vec<_>>());
    match data {
        [0xff, 0xfe, ..] => wide(u16::from_le_bytes),
        [0xfe, 0xff, ..] => wide(u16::from_be_bytes),
        _ => {
            let data = data.strip_prefix(b"\xef\xbb\xbf").unwrap_or(data);
            match std::str::from_utf8(data) {
                Ok(text) => text.to_owned(),
                // Older ones of Windows, where each byte is a letter.
                Err(_) => data.iter().map(|b| char::from(*b)).collect(),
            }
        }
    }
}

/// No two channels have the same name.
fn unique(channels: &mut [Channel]) {
    for i in 1..channels.len() {
        let is_taken = |name: &str| channels[..i].iter().any(|c| c.name.eq_ignore_ascii_case(name));
        let own = channels[i].name.clone();
        if is_taken(&own)
            && let Some(free) = (2..).map(|n| format!("{own} ({n})")).find(|n| !is_taken(n))
        {
            channels[i].name = free;
        }
    }
}
