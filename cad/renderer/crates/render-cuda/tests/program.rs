/* SPDX-License-Identifier: Apache-2.0 */

//! The program for the card lies here ready made, so it can be older than the source.

use std::path::{Path, PathBuf};

fn files(folder: &Path, all: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            files(&path, all);
        } else {
            all.push(path);
        }
    }
}

/// FNV-1a of all sources. The end of lines does not count, for git may change it.
fn sources() -> String {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut all = Vec::new();
    for name in ["render-math", "render-kernel", "render-cuda-kernel"] {
        files(&crates.join(name).join("src"), &mut all);
    }
    all.sort();
    let mut state = 0xcbf2_9ce4_8422_2325_u64;
    for path in all {
        let name = path.strip_prefix(crates).unwrap().to_string_lossy().replace('\\', "/");
        for byte in name.bytes().chain(std::fs::read(&path).unwrap()).filter(|b| *b != b'\r') {
            state = (state ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3);
        }
    }
    format!("{state:016x}\n")
}

#[test]
fn the_program_is_made_from_this_source() {
    let stamp = Path::new(env!("CARGO_MANIFEST_DIR")).join("program/sources");
    if std::env::var_os("STAMP_CARD_PROGRAM").is_some() {
        std::fs::write(&stamp, sources()).unwrap();
    }
    assert!(
        std::fs::read_to_string(stamp).unwrap_or_default() == sources(),
        "the kernel has changed: run tools/cuda.sh, which makes the program for the card anew"
    );
}
