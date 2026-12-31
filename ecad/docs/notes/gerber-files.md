---
name: gerber-files
description: Gerber, drill files and ODB++ read again, made into boards and compared
---
# Files for a factory, read again

Crate `gerber` (2026-12-31). `ecad import`, `info` and `diff` take a file, a folder or a packed one, and so does the window: dropped files
become a project, and *Compare versions* takes them as the other side. Written from the public descriptions (Ucamco's for Gerber, Siemens' v7
and v8.1 for ODB++), without looking at another viewer's source.

## The way
`open.rs` finds what belongs together (a folder; a folder for the drills beside it; zip, tar, gz, `.Z`) → `plot.rs`, `macros.rs`, `drill.rs`, `points.rs`
(IPC-D-356), `job.rs`, or `odb.rs` → `Set` (`set.rs`: layers named by X2, job file, or name; drills aligned to the pads) → `build.rs` (nets, parts,
pads, vias, outline) → `ecad_import::Import`. `compare.rs` compares two sets as areas; `of_board` makes a set of a board through our own files, so a
board and files go the same way. `ecad-diff`'s `factory.rs` turns that into changes for the window.

## Decisions
- What a file says in X2 wins, then the job file, then the name. A guess is always said.
- Drill files often don't say their digits, or say them wrong. All forms are tried, and the one whose holes hit pads wins.
- Without nets in the files, copper that touches gets a net of its own. Pads that stand together become a part only if the files or IPC-D-356 name it.
- KiCad gives a plated hole copper on each layer, whatever the file says. Layers without a pad get one as large as the hole ("only the wall").
- `same_pad` in `import/src/motion.rs` compares copper on every layer. Before, all importers merged pads that differ only inside.
- Nothing further than 0.9 m from the zero is kept, as numbers have no room beyond; the notes say so.
- Files beside the design they were made of are not brought over with a folder (`of_factories` in `migrate`), only named.

## Checked (31 December 2026)
- Our own output read again: every object, corner, net and pin the same on five boards (`tests/round.rs`). Made into a board and written once more,
  the files are the same. ODB++ of the same boards gives the same layers.
- 673 layers of 67 sets by about 20 programs (test files of gerbonara and tracespace, 17 projects on GitLab), our picture against others:
  554 within 0.5 % of the area in KiCad 11 rc1's viewer (`kicad-cli gerber diff`), 110 more the same as gerbv to a few pixels. The other 9: five
  printings within 1.5 % of KiCad where gerbv draws cleared macros dark; two with lines of no width; two assembly drawings where KiCad gave no answer in 40 s.
- Where KiCad and gerbv disagree, it is mostly macros: rc1's command line draws them upside down (Flashpads test, up to 22 % off). We do as gerbv and the description.
- Files → board → files: 35 of 41 sets without a difference above 0.005 mm. Left: via rings inside the 14-layer LimeSDR (up to 2.7 mm² a layer), a
  missing mask file in two of DipTrace (ours opens the mask), rounded mask corners in P-CAD, below 0.1 mm² in OrCAD and Siemens.
- Damaged: 1,800 own and thousands of foreign files cut, shifted and with wrong bytes: no crash (`tests/damaged.rs`; `DAMAGED=FOLDER TIMES=40` for others).
- Largest: LimeSDR, 14 layers, in 7.7 s; most in well below 0.1 s.

## Weak
- **No ODB++ of another program was found to try.** It is tested against the description and our own files only. Butterflies, half ovals and the
  direction of home plates are read as understood; dogbones, crosses and D-shapes are not read, and the notes say so.
- X3 parts are read (place, turn, value), but no public sample had them filled.
- To repeat the comparison: example `flat` writes each layer as it is and as we read it, for `kicad-cli gerber diff --no-align`. Example `again` does the way
  to a board and back. The test files stay out of this repository.
