# Boards of strangers

A hundred public KiCad projects, run through everything the program does. All are on GitLab. Only the list of links and
versions is here, `crates/compare/strangers.tsv`; the boards belong to others and stay out of this repository.

They are of all kinds: 1 to 16 layers (48 have two, 34 have four), 5 to 2,525 parts, 32 from the time of KiCad 5 and
before, 22 from KiCad 6 and 7, 46 newer. 70 have a schematic that belongs to the board.

## How to do it again
- `ecad-compare --fetch LIST FOLDER` gets them (3.5 GB).
- `ecad-compare --whole [--only STEP,STEP] [--at-once N] [--limit SECONDS] LIST FOLDER OUT` runs 49 commands (repairs for a minute at most) on each and looks
  for crashes, steps that never end and files that change. What ended badly is told at once; `OUT/results.tsv` has all.
- `ecad-compare --touch LIST FOLDER` moves one part of each board and changes one value on each page. Nothing else in the
  file may change, and taking it back has to give the same bytes.
- Copper: `kicad-cli pcb drc --refill-zones --save-board` on copies, then `ecad-compare --teardrops --saved COPIES BOARDS`.
- A KiCad 11 with schematic checks and libraries: the packages of its public container image unpacked into a folder, then
  `chroot`. Give it only those libraries in its tables that a design uses, or each start takes a minute.

## What was wrong and is repaired (2026-12-31)
| Fault | Boards | Now |
| --- | --- | --- |
| Rules and net classes that KiCad 5 kept in the board file were not read, or lost with the first save | 32 | read, and moved to the project as KiCad does |
| Values and footprints of KiCad 6 schematics stand twice, in the symbol and in a list at the end; only the first was read and changed | 15 | the list counts, both are changed |
| Libraries in KiCad's own folders were "not found" | many | replaced by the built-in ones |
| 90 symbols "differ from the library" whose arcs only run the other way round, or are half circles, which KiCad reads as 179.5° in files before 2023 | 18 | 1 left |
| Pads of plated holes that name only the outer layers (`F&B.Cu`): inner layers had no ring in checks, copper and factory files | 10 | as in KiCad, up to 36 mm² of copper on one layer were wrong |
| Copper of zones without a net was never called isolated | 3 | 52 more findings, all as KiCad |
| Loose wire ends below a dot, nets that enter a bus without a name | 6 | 82 more findings, all as KiCad |
| `KIPRJMOD` was "unknown" in texts | 1 | known |
| `ecad rules X=…` and `ecad signals --set` did nothing on boards of KiCad 5 | 32 | saved |
| `ecad judge` crashed where channels of a panel are not all alike | 1 | judged |
| `ecad why BOARD` never ended on 24,000 tracks | 1 | 0.3 s |
| `ecad noise` took over 150 s beside other work | 5 | a third less work, the same numbers to the last digit |
| "What has changed" got stuck in the window if opened during a turn or move | any | waits for it |
| A short behind thin copper: `simulate` ended with an error (address links that are all fitted) or showed up to 2.7 million A | 1 and 4 | the copper decides how much a short draws; 94 boards show exactly what they did |

## Good
- Opening and saving: all 100 boards and their schematics come back byte for byte. Of 386 files with one changed thing, no other
  byte changed, and taking it back gave the old file.
- Connections: of 70 schematics 57 have exactly KiCad's nets. In 12 KiCad 11 rc1 leaves out shield pins (`S1`, `6`), which are
  joined on the boards themselves. In 1 it no longer joins a global label with the bus of the same name; the board fits ours (3
  pads differ, 55 with KiCad's).
- Design checks: for each kind and board the number of findings, 100 boards. Of 825 pairs 774 are the same. Schematic
  checks: 333 of 355.
- Copper: teardrops 3,623 of 3,623 and joined holes 3,733 of 3,733 are the same. Areas: 1,804 of 2,030 are the same to the
  last corner, most others differ by less than 0.1 mm², 8 layers by 1 to 7 mm² and one by 72 mm² (see below).

## The whole run (2026-12-31)
4,800 commands, three at a time on four cores. The first time 13 ended badly: 2 crashes, 10 took over 150 s, 1 false alarm of the comparison
itself. After the repairs 1 was left, `ecad live` on a board with flip-flops that lack the second output; it is gone since the next chips
of the simulation came in.

| Answer | Commands |
| --- | --- |
| No answer, and said why | `simulate`, `first`: no supply found (11 boards); `noise`: no filled ground (18) or no closed outline (3); `pins`: no known processor (80); `live`: an audio amplifier of 400 W, no solution after 11 µs (1) |
| Hardly right | `simulate`: over 80 A in supplies on 4 boards (a carrier for a switch 1,097 A, one for motors 203 A at most), more likely a part taken wrongly than a real short; not looked into |
| Slow | the board with 1,566 parts on 12 layers: `first` 211 s, `simulate` 100 s, 3 GB; `noise` 70 to 150 s on four large boards |
| Always | all else on all 100 boards |

## Bad, and why it stays
- KiCad 11 rc1 keeps necks of copper between two round holes that are up to 8 % narrower than the least width of the area, older
  versions of KiCad 11 and we cut them. That is nearly all that differs: at most 72 mm² on one board, else less than 7 mm².
  Ours keeps what the width promises.
- Findings that somebody accepted: KiCad 11 asks again for many (`clearance`, `courtyards_overlap`, `pin_to_pin`), we know them again.
- KiCad reports pads that share a number, and the field Description, as different from the schematic. We don't.
- 2 projects name files in other letters than they have (`Power.kicad_sch`, `power.kicad_sch`). KiCad on Linux does not
  find them, we do.
- Texts in fonts that the machine lacks are measured with another one.
- `ecad broken` tries each part and `ecad repair` each finding: minutes on large boards. `broken` takes over 10 minutes with 1,566 parts. `repair --seconds` ends it and keeps what is done.
- `isolated_pin_label`: 3 are missing on one board, where a bus group comes through the sheet above.
- 6 old areas lie 6 µm inside of forbidden places. We say so, KiCad does not.
