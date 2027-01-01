//! MicroPython for processors that can run it: loaded once from its own site, and kept. It isn't part of
//! this program, as nobody needs all of its builds.

use crate::{outside, own_folder};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::{Error, ErrorKind, Result};
use std::path::PathBuf;

/// A build that was tried on simulated boards.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Python {
    /// The processor that it is for, as [`crate::facts`] and others call it.
    pub chip: &'static str,
    pub version: &'static str,
    /// Where it lies, and how many bytes it has.
    pub address: &'static str,
    pub size: usize,
    sha256: &'static str,
}

const ALL: [Python; 12] = [
    Python {
        chip: "ESP32-C6",
        version: "1.29.0",
        address: "https://micropython.org/resources/firmware/ESP32_GENERIC_C6-20260824-v1.29.0.bin",
        size: 1_967_664,
        sha256: "3688ba4e2c3949e639f5772e99fdb0efa1258b162a496133f78c108434195c89",
    },
    Python {
        chip: "ESP32-C3",
        version: "1.29.0",
        address: "https://micropython.org/resources/firmware/ESP32_GENERIC_C3-20260824-v1.29.0.bin",
        size: 1_754_736,
        sha256: "bf72ed9eb88ad3a8f49d02c3d371f9ea34c90a8a303aeb9e324d8efd4a2a655a",
    },
    Python {
        chip: "ESP32-S3",
        version: "1.29.0",
        address: "https://micropython.org/resources/firmware/ESP32_GENERIC_S3-20260824-v1.29.0.bin",
        size: 1_783_296,
        sha256: "1dd9dcd27ba2d6a1cb7f7b49a063f46d3d807d68b0151161233920228285e300",
    },
    // For the memory with eight lines.
    Python {
        chip: "ESP32-S3R8",
        version: "1.29.0",
        address: "https://micropython.org/resources/firmware/ESP32_GENERIC_S3-SPIRAM_OCT-20260824-v1.29.0.bin",
        size: 1_786_704,
        sha256: "ab24eadfe3ef0e6ee38834d730e648def7cd82f3fa51ee0bbc59c29a6e1bd176",
    },
    Python {
        chip: "ESP32",
        version: "1.29.0",
        address: "https://micropython.org/resources/firmware/ESP32_GENERIC-20260824-v1.29.0.bin",
        size: 1_790_544,
        sha256: "e67ad6015a0a504c1fec9aa9bbf589d0432ed28e62546f4f8dd8a147f8bd95f6",
    },
    Python {
        chip: "ESP32-S2",
        version: "1.29.0",
        address: "https://micropython.org/resources/firmware/ESP32_GENERIC_S2-20260824-v1.29.0.bin",
        size: 1_535_312,
        sha256: "c7e30ea6978437432cbb6233886a8037db766e84d6ae844acb6ed20d00cf5873",
    },
    // For memory beside the chip, and for the one with a single processor.
    Python {
        chip: "ESP32-WROVER",
        version: "1.29.0",
        address: "https://micropython.org/resources/firmware/ESP32_GENERIC-SPIRAM-20260824-v1.29.0.bin",
        size: 1_612_336,
        sha256: "a8dc95b75cbbda9e5702a37166f94d08469f5b9046262be7187b1911ac07a358",
    },
    Python {
        chip: "ESP32-S0WD",
        version: "1.29.0",
        address: "https://micropython.org/resources/firmware/ESP32_GENERIC-UNICORE-20260824-v1.29.0.bin",
        size: 1_781_136,
        sha256: "464bb3226879a5a37dcf450c867e55682db79dfeff8d7d229cf4eb017896b703",
    },
    Python {
        chip: "RP2040",
        version: "1.29.0",
        address: "https://micropython.org/resources/firmware/RPI_PICO-20260824-v1.29.0.uf2",
        size: 680_960,
        sha256: "e1160e602e277d85920adb5fe741435edccba9ba6ecadc85fdab75252eeff4e9",
    },
    // For a crystal of 25 MHz, as on the Black Pill.
    Python {
        chip: "STM32F411",
        version: "1.29.0",
        address: "https://micropython.org/resources/firmware/WEACT_F411_BLACKPILL-20260824-v1.29.0.hex",
        size: 936_170,
        sha256: "041c182622f89408dbe133302dfe9c092e1133f40274f56b862fae2404fba5d4",
    },
    Python {
        chip: "nRF52840",
        version: "1.29.0",
        address: "https://micropython.org/resources/firmware/PCA10056-20260824-v1.29.0.hex",
        size: 725_723,
        sha256: "8067ac11b3a8a6aace7ca66b72a3cac27dff6a1255f0f22e8234908f6f69be2f",
    },
    Python {
        chip: "nRF52832",
        version: "1.29.0",
        address: "https://micropython.org/resources/firmware/PCA10040-20260824-v1.29.0.hex",
        size: 548_263,
        sha256: "d4338097c0dff153dd6650b1f08df6bef343fa05e4576e87bc6b9bd2b54ab3aa",
    },
];

impl Python {
    pub fn of(chip: &str) -> Option<&'static Python> {
        let chip = match chip {
            "ESP32-S3R2" => "ESP32-S3",
            "ESP32-S2R2" => "ESP32-S2",
            "ESP32-D0WDR2" => "ESP32-WROVER",
            "ESP32-S3R16" => "ESP32-S3R8",
            _ => chip,
        };
        ALL.iter().find(|p| p.chip == chip)
    }

    /// The file on this computer, whether it is there or not.
    pub fn file(&self) -> Option<PathBuf> {
        let end = self.address.rsplit('.').next().unwrap_or("bin");
        let name = format!("MicroPython-{}-{}.{end}", self.version, self.chip);
        Some(own_folder()?.parent()?.join("python").join(name))
    }

    /// Whether it was loaded before. Quick, without a look into the file.
    pub fn kept_here(&self) -> bool {
        self.file().is_some_and(|f| f.metadata().is_ok_and(|m| m.len() == self.size as u64))
    }

    fn is_right(&self, bytes: &[u8]) -> bool {
        let sum: String = Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect();
        sum == self.sha256
    }

    /// The build, if it was loaded before.
    pub fn kept(&self) -> Option<Vec<u8>> {
        fs::read(self.file()?).ok().filter(|b| self.is_right(b))
    }

    /// Loads it from its site unless it was loaded before. It is only taken if it is the one that was tried.
    pub fn fetch(&self) -> Result<Vec<u8>> {
        if let Some(bytes) = self.kept() {
            return Ok(bytes);
        }
        let bytes = outside::read(self.address, 0, self.size + 1)?;
        if !self.is_right(&bytes) {
            let why = "MicroPython didn't arrive as it should. Try again.";
            return Err(Error::new(ErrorKind::InvalidData, why));
        }
        if let Some(file) = self.file() {
            // Without a place to keep it, it is loaded again next time.
            let folder = file.parent().map_or(Ok(()), fs::create_dir_all);
            drop(folder.and_then(|()| outside::keep(&file, &bytes)));
        }
        Ok(bytes)
    }
}
