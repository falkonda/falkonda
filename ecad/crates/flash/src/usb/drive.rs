//! The drive that an RP2040 looks like while it waits for a program: whoever may not use its other interface can still
//! copy a file there. What was on it can't be read that way.

use crate::link::{Found, Link, Piece, Step, Tell, tell};
use crate::load::Load;
use crate::trouble::{Done, Trouble};
use ecad_mcu::Chip;
use std::path::{Path, PathBuf};

const FLASH: u32 = 0x1000_0000;
/// The file that says which one it is.
const INFO: &str = "INFO_UF2.TXT";

/// The drives of chips that wait for a program.
pub fn drives() -> Vec<PathBuf> {
    let inside = |path: &str| std::fs::read_dir(path).into_iter().flatten().flatten().map(|e| e.path()).collect::<Vec<_>>();
    let all: Vec<PathBuf> = if cfg!(windows) {
        ('D'..='Z').map(|c| PathBuf::from(format!("{c}:\\"))).collect()
    } else if cfg!(target_os = "macos") {
        inside("/Volumes")
    } else {
        // One folder for each user, and the drives in it.
        let users = [inside("/media"), inside("/run/media")].concat();
        users.iter().flat_map(|u| inside(&u.to_string_lossy())).chain(users.clone()).collect()
    };
    all.into_iter().filter(|d| d.join(INFO).is_file()).collect()
}

pub struct Drive {
    path: PathBuf,
    found: Found,
}

impl Drive {
    pub fn open(path: &Path, chip: &Chip) -> Done<Drive> {
        let wrong = |e: std::io::Error| crate::probe::from_io(&e, "drive of the chip");
        let info = std::fs::read_to_string(path.join(INFO)).map_err(wrong)?;
        let id = info.lines().find_map(|l| l.strip_prefix("Board-ID:")).unwrap_or("").trim().to_owned();
        if !matches!(chip, Chip::Pico) || id != "RPI-RP2" {
            let found = if id == "RPI-RP2" { "an RP2040".to_owned() } else { format!("a board called {id}") };
            return Err(Trouble::Other { wanted: chip.name().to_owned(), found });
        }
        Ok(Drive { path: path.to_owned(), found: Found { name: "RP2040".to_owned(), flash: None, number: None } })
    }
}

/// The file that such a drive takes: blocks of 512 bytes, each with its address and 256 bytes of the program.
pub fn uf2(load: &Load) -> Vec<u8> {
    let mut pages: Vec<(u32, Vec<u8>)> = Vec::new();
    for (at, bytes) in &load.pieces {
        // A whole sector is erased for the first of its pages.
        let (mut page, end) = (at & !0xFF, at + bytes.len() as u32);
        while page < end {
            if pages.last().is_none_or(|p| p.0 < page) {
                pages.extend(load.part(page, page + 256).map(|b| (page, b)));
            }
            page += 256;
        }
    }
    let count = pages.len() as u32;
    let mut out = Vec::with_capacity(pages.len() * 512);
    for (k, (at, bytes)) in pages.iter().enumerate() {
        for word in [0x0A32_4655, 0x9E5D_5157, 0x2000, *at, 256, k as u32, count, 0xE48B_FF56] {
            out.extend(word.to_le_bytes());
        }
        out.extend(bytes);
        out.resize(out.len() + 220, 0);
        out.extend(0x0AB1_6F30u32.to_le_bytes());
    }
    out
}

impl Link for Drive {
    fn found(&self) -> &Found {
        &self.found
    }

    fn read(&mut self, _: Tell) -> Done<Vec<Piece>> {
        Err(Trouble::CantRead("The chip only shows itself as a drive here. By its USB interface or by a probe it can be."))
    }

    fn write(&mut self, load: &Load, to: Tell) -> Done<()> {
        debug_assert!(load.pieces.iter().all(|p| p.0 >= FLASH));
        tell(to, Step::Write, 0, 1)?;
        let done = std::fs::write(self.path.join("PROGRAM.UF2"), uf2(load)).and_then(|()| {
            // Until nothing waits in the memory of the computer any more. The chip may already be gone by then.
            if let Ok(f) = std::fs::File::open(self.path.join("PROGRAM.UF2")) {
                let _ = f.sync_all();
            }
            Ok(())
        });
        done.map_err(|e| crate::probe::from_io(&e, "drive of the chip").amid())?;
        tell(to, Step::Check, 1, 1)
    }

    /// It does that by itself as soon as it has the last block.
    fn start(&mut self) -> Done<()> {
        Ok(())
    }
}
