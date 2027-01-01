//! An ESP32 of any kind over a serial port, its own or that of its board: with the loader that is burnt into it, and the
//! library `espflash`, which puts a faster one of Espressif into its memory first.

use super::trouble;
use crate::link::{Found, Link, Piece, Step, Tell, tell, trimmed};
use crate::load::Load;
use crate::trouble::{Done, Trouble};
use ecad_mcu::{Chip, EspModel};
use espflash::connection::{Connection, ResetAfterOperation, ResetBeforeOperation};
use espflash::Error;
use espflash::flasher::Flasher;
use espflash::image_format::Segment;
use espflash::target::{Chip as Kind, ProgressCallbacks};
use serialport::UsbPortInfo;
use std::time::Duration;

/// What is erased and written in one go, and what is asked for its sum.
const PIECE: u32 = 0x1_0000;
/// The speed after the first words. The USB plug of the chip itself doesn't care for it.
const BAUD: u32 = 460_800;

const LOOK: &str = "Hold the button BOOT, press RESET for a moment, let BOOT go, and click again. If that doesn't help, look at the \
                    cable: many only charge.";

/// What a port of the computer is for this library.
#[cfg(unix)]
pub type Native = serialport::TTYPort;
#[cfg(windows)]
pub type Native = serialport::COMPort;

pub struct Esp {
    flasher: Flasher,
    path: String,
    found: Found,
    /// A stand-in has no lines for a reset, and hears of it this way.
    pressed: Option<Box<dyn Fn() + Send>>,
}

fn kind(model: EspModel) -> Kind {
    match model {
        EspModel::First => Kind::Esp32,
        EspModel::C3 => Kind::Esp32c3,
        EspModel::C6 => Kind::Esp32c6,
        EspModel::H2 => Kind::Esp32h2,
        EspModel::S2 => Kind::Esp32s2,
        EspModel::S3 => Kind::Esp32s3,
    }
}

/// How Espressif writes it.
fn name(kind: Kind) -> String {
    let all = kind.to_string().to_uppercase();
    match all.strip_prefix("ESP32") {
        Some(rest) if !rest.is_empty() => format!("ESP32-{}", rest.trim_start_matches('-')),
        _ => all,
    }
}

impl Esp {
    /// Brings the chip on this port into its loader.
    pub fn open(path: &str, ids: Option<(u16, u16)>, chip: &Chip) -> Done<Esp> {
        let port = serialport::new(path, 115_200).timeout(Duration::from_secs(3)).open_native().map_err(|e| trouble(&e, path))?;
        Esp::with(port, path, ids, chip, None)
    }

    /// The same with a port that is open, and `pressed`, which does what the button for a reset does.
    pub fn with(port: Native, path: &str, ids: Option<(u16, u16)>, chip: &Chip, pressed: Option<Box<dyn Fn() + Send>>) -> Done<Esp> {
        let Chip::Esp(wanted) = chip else { return Err(Trouble::Said("this way is for an ESP32".to_owned())) };
        let (vid, pid) = ids.unwrap_or((0, 0));
        let usb = UsbPortInfo { vid, pid, serial_number: None, manufacturer: None, product: None, interface: None };
        let before = if pressed.is_some() { ResetBeforeOperation::NoReset } else { ResetBeforeOperation::DefaultReset };
        let connection = Connection::new(port, usb, ResetAfterOperation::NoResetNoStub, before, 115_200);
        // It reads back the sum of what it has written, and leaves out what is there already.
        let flasher = Flasher::connect(connection, true, true, true, None, Some(BAUD)).map_err(|e| wrong(&e, path))?;
        let mut esp = Esp { flasher, path: path.to_owned(), found: Found::default(), pressed };
        let there = esp.flasher.chip();
        esp.found.name = name(there);
        if there != kind(wanted.model) {
            let _ = esp.start();
            return Err(Trouble::Other { wanted: chip.name().to_owned(), found: format!("an {}", esp.found.name) });
        }
        if esp.flasher.secure_download_mode() {
            return Err(Trouble::Locked { chip: esp.found.name, opens: false });
        }
        let info = esp.flasher.device_info().map_err(|e| wrong(&e, path))?;
        esp.found.flash = Some(info.flash_size.size());
        esp.found.number = info.mac_address;
        Ok(esp)
    }

    /// What a whole piece of the flash holds, without moving it over the cable if it is empty.
    fn piece(&mut self, at: u32, size: u32, file: &std::path::Path) -> Done<Vec<u8>> {
        if self.flasher.checksum_md5(at, size).map_err(|e| wrong(&e, &self.path))? == empty(size) {
            return Ok(vec![0xFF; size as usize]);
        }
        self.flasher.read_flash(at, size, 0x1000, 0x1000, file.to_owned()).map_err(|e| wrong(&e, &self.path))?;
        std::fs::read(file).map_err(|e| Trouble::File { path: file.display().to_string(), why: e.to_string() })
    }
}

/// The sum (MD5) of so many empty bytes, asked for so often that it is worth to keep it.
fn empty(size: u32) -> u128 {
    static WHOLE: std::sync::OnceLock<u128> = std::sync::OnceLock::new();
    let sum = |n: u32| {
        use md5::{Digest, Md5};
        u128::from_be_bytes(Md5::digest(vec![0xFF; n as usize]).into())
    };
    if size == PIECE { *WHOLE.get_or_init(|| sum(PIECE)) } else { sum(size) }
}

fn wrong(error: &Error, path: &str) -> Trouble {
    let mut next: Option<&(dyn std::error::Error + 'static)> = Some(error);
    while let Some(e) = next {
        if let Some(e) = e.downcast_ref::<serialport::Error>() {
            return trouble(e, path);
        }
        next = e.source();
    }
    match error {
        // The library keeps the kinds of these to itself.
        Error::Connection(e) => match e.to_string() {
            s if s.contains("not found") => Trouble::Gone(format!("port {path}")),
            s if s.contains("Failed to connect") || s.contains("sync") || s.contains("boot mode") => Trouble::Silent(LOOK),
            s if s.contains("Timeout") => Trouble::Slow("The chip"),
            s => Trouble::Said(s),
        },
        Error::VerifyFailed => Trouble::Said("what was read back from the flash is something else. Use a shorter cable".to_owned()),
        Error::FlashConnect => Trouble::Said("the chip doesn't reach its flash".to_owned()),
        other => Trouble::Said(other.to_string()),
    }
}

/// Goes on from block to block. Espressif's library can't be stopped within a piece.
struct Progress<'a, 'b> {
    to: &'a mut Tell<'b>,
    done: usize,
    here: usize,
    all: usize,
    blocks: usize,
}

impl ProgressCallbacks for Progress<'_, '_> {
    fn init(&mut self, _: u32, total: usize) {
        self.blocks = total.max(1);
    }

    fn update(&mut self, current: usize) {
        let _ = tell(*self.to, Step::Write, self.done + self.here * current / self.blocks, self.all);
    }

    fn verifying(&mut self) {}

    fn finish(&mut self, _: bool) {}
}

impl Link for Esp {
    fn found(&self) -> &Found {
        &self.found
    }

    fn read(&mut self, to: Tell) -> Done<Vec<Piece>> {
        let size = self.found.flash.unwrap_or(4 << 20);
        static COUNT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let k = COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let file = std::env::temp_dir().join(format!("falkonda-read-{}-{k}", std::process::id()));
        let mut out: Vec<Piece> = Vec::new();
        let mut at = 0;
        let done = loop {
            if at == size {
                break Ok(());
            }
            if let Err(e) = tell(to, Step::Read, at as usize, size as usize) {
                break Err(e);
            }
            let bytes = match self.piece(at, PIECE.min(size - at), &file) {
                Ok(bytes) => trimmed(bytes),
                Err(e) => break Err(e),
            };
            if !bytes.is_empty() {
                match out.last_mut() {
                    Some((from, last)) if *from + last.len() as u32 == at => last.extend(bytes),
                    _ => out.push((at, bytes)),
                }
            }
            at += PIECE;
        };
        let _ = std::fs::remove_file(file);
        done.map(|()| out)
    }

    fn write(&mut self, load: &Load, mut to: Tell) -> Done<()> {
        let size = self.found.flash.unwrap_or(4 << 20);
        let end = load.pieces.last().map_or(0, |p| p.0 + p.1.len() as u32);
        if end > size {
            return Err(Trouble::TooLarge { bytes: end as usize, room: size as usize });
        }
        let (mut done, all) = (0, load.len());
        for (at, bytes) in &load.pieces {
            let mut k = 0;
            while k < bytes.len() {
                let here = at + k as u32;
                let count = ((PIECE - here % PIECE) as usize).min(bytes.len() - k);
                tell(to, Step::Write, done, all).map_err(|e| if done > 0 { e.amid() } else { e })?;
                let segment = Segment { addr: here, data: bytes[k..k + count].into() };
                let mut progress = Progress { to: &mut to, done, here: count, all, blocks: 1 };
                self.flasher.write_bins_to_flash(&[segment], &mut progress).map_err(|e| wrong(&e, &self.path).amid())?;
                k += count;
                done += count;
            }
        }
        tell(to, Step::Check, 1, 1).map_err(Trouble::amid)
    }

    fn start(&mut self) -> Done<()> {
        match &self.pressed {
            Some(press) => press(),
            None => self.flasher.connection().reset().map_err(|e| wrong(&e, &self.path))?,
        }
        Ok(())
    }
}
