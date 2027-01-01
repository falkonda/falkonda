# Damaged files and power cuts

- State 2027-01-01: the runner kept 68 files that broke a reader, some by the same fault. 66 are mended, and 2 come to an end but take 8 to 11 seconds with the slow build of
  the runner (an Eagle library, a KiCad board with one huge copper area). 4 more faults came from zip files made by hand. All files of a design are saved so that the power can go off at any point.
- **Nothing here is a proof.** The runner says how long it looked, not that nothing is left.

## The runner

`ecad-harm` (`crates/harm`) has 34 readers in `readers.rs`: KiCad new and old, its settings and parts, Altium, Eagle, EasyEDA, OrCAD,
Allegro, PADS, DipTrace, P-CAD, Gerber, DXF, SPICE, IBIS, networks (Touchstone), STEP, VRML, zip, data sheets, firmware and our own files. Whoever adds one to the program
adds a line there.

```sh
export CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16
export RUSTFLAGS="-Cpasses=sancov-module -Cllvm-args=-sanitizer-coverage-level=3 -Cllvm-args=-sanitizer-coverage-inline-8bit-counters"
cargo build --release --target x86_64-unknown-linux-gnu --target-dir target/harm -p ecad-harm   # the target keeps the flags from build scripts
ecad-harm run SEEDS WORK --minutes 10 --at-once 4 [READER...]   # SEEDS: a folder with real files, WORK keeps what it learns
ecad-harm try [--reader NAME] FILE...                          # fine, or what goes wrong
ecad-harm shrink [--reader NAME] FILE [OUT]                    # the same fault in a smaller file
```

- Without these flags it runs too, but sees no new places in the code and only damages blindly.
- Limits: 1.5 GB of memory, 1 MB of stack, 20 seconds (40 for `kicad-board-checks`; `HARM_SECONDS` changes it). Coverage makes all of it slower than the app.
- `WORK/<reader>/finds` holds a file for each fault with a `.why` beside it, `WORK/<reader>/quiet` the minutes since the last new one.
  A find ends the count, so mend it, move it away and run again.
- Real files as seeds stay outside of the repository: KiCad's own test files are GPL, others may not be passed on at all. What was found is in
  `crates/harm/tests/damaged.rs` as small files that the test makes itself.

## What was found

| Kind | Where |
| --- | --- |
| Lists in lists, down to the end of the stack | KiCad files, Eagle, SPICE (expressions, circuits in circuits), STEP, sheets of Altium and imported schematics |
| Time that grows with the square, or without end | marks in texts, names in groups, `.kicad_dru` conditions, tangled outlines, holes in many pads, wild numbers in STEP, corners of VRML, tracks, board edges and slots of PADS, remarks of Gerber, gates of Eagle, layers of P-CAD, pins and names in the schematic checks |
| Memory | pages and sheets that hold each other, units and aliases of old parts, drawings that share all corners, reports with millions of findings, networks with 2^63 ports, `${...}` that fills itself in, zips |
| Panics | compound files shorter than their header, lists in the place of a word, columns of data sheets that are no numbers, short records of PADS |

**Limits are far above real boards** and named constants beside the loop they guard (`MOST_...`, `DEEPEST`): 200 lists in lists, 5,000 sheets, 200,000 findings of the
board checks, 50,000 of the schematic checks, 256 MB out of an archive in all, 64 MB for one text of EasyEDA. Whoever meets one with a real design raises it.

Traps:
- A limit on each file in a zip is none: thousands of files can share one packed piece. Count all that came out, also of zips in zips.
- `serde_json::Value` takes up to sixteen times the room of the text (`[1,1,1`).
- A loop over all pairs is fine on every real board and takes hours on a damaged one. Give it a number of steps, and leave the thing as it was when they are used up.
- `i_overlay` with its usual precision takes half a minute for a hundred lines that cross a lot. Drawing uses a coarser start (64 nm), a thousand times faster.
- An import leaves copper areas empty, and says so, where thousands of them lie on each other (`is_heaped`).
- `PolySet::simplify` joins thousands of areas that lie on each other a few at a time (`is_heap`). On usual boards nothing changes.
- The PDF library can't be stopped either. `open` in `ecad-datasheet` waits 10 seconds for it and then says that the file is damaged; its thread runs on until it is done.
- STEP with numbers over 10^7 or lists deeper than 50 goes to the plain cutter (`is_wild`), as the kernel works on them for ever and can't be stopped.

## Saving

`ecad-save` (`crates/save`) is the only way designs, settings and notes are written; `fs::write` over a file of a person is a mistake.

- `write`: beside the file as `.name.PID-N.new`, synced, renamed, the folder synced. Links stay links, rights stay, `/dev/stdout` works. Where the folder can't be written
  the file itself is written over, which is the one case that a power cut can hurt. Leftovers go after an hour.
- `write_all`: several files that belong together, such as the pages of a schematic. All are written and synced before the first is renamed, so a full
  disk changes none of them. **A cut between two renames leaves some new and some old pages**, each whole. The rescue copy of the window holds the rest.
- `cut::everywhere` (feature `cut`, for tests) runs a piece of work again and again and ends all writing after 0, 1, 2, ... steps, with files that were not
  synced cut in half. Then the test looks at what is there. Used in `save/tests/cut.rs`, for the versions kept from before (`earlier/tests/keep.rs`), and for saving and
  coming back in the window (`app/tests/app/rescue.rs`).
- It plays a power cut; no real one was tried, and a disk that lies about syncing isn't covered.
- Updates of the app (`renew/place.rs`) sync too. Their xz is only unpacked after its check sum was right.
