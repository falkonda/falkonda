# Designs by chance

Schematics that nobody drew, put together by chance from circuits that are right, go through `ecad make` to the factory files.
Whatever goes wrong on the way is a fault of ours. Code: `ecad_blocks::chance` draws, `crates/compare/src/chance.rs` runs and counts.

## How to do it again
- `ecad-compare --chance FOLDER [--from SEED] [--count N] [--at-once N] [--limit SECONDS] [--keep] [--draw]`, with `ECAD` for
  the program (else `ecad` beside it) and `KICAD_CLI` for KiCad 11. `--draw` stops at the schematic, `--sum` only tells what stands in `FOLDER/results.tsv`.
- A run that was stopped goes on where it was. Only designs with a fault keep their folder, named by the seed.
- The same seed gives the same schematic, and the same schematic the same board, on every machine. So "seed 11" is all one has to say.
- Three at once on four cores; each takes one to two cores and up to 1 GB.

## What is drawn
- **List** (3 of 10): what a person could ask for, by `crate::list`, with one of its processors.
- **Mix** (6 of 10): any of 36 circuits of `circuits.txt` side by side, sensible or not, with supplies that fit them.
- **Supplies** (1 of 10): nothing but power.
- One in ten asks for 2, 4 or 6 layers, one in twelve for a round or a fixed shape, one in sixteen has rules of its own (wide tracks, large vias).
- Every output goes to one net, every input is driven, what is left over goes to connectors, and grounds have their flag. So the electrical check has to
  be silent: it is on each of 318 in a row.

## What counts as a fault
A crash, no end within 15 minutes, a schematic error, an open connection, a broken rule here or in KiCad 11, a copper area without copper, circuits that
are too close to the mains, no factory files although all is well, more than 125 °C inside a chip (everything at its most at once, still air), more than 5 minutes.

## Found and mended
| Fault | Seen at | Now |
| --- | --- | --- |
| A supply laid out by itself (`ecad-repeat`) did not know the rules of the project, so its tracks were too thin there | 6 | it goes by the same files |
| The same schematic gave another board each time: pads were sorted by ids made by chance | 9 | the same board |
| The area without copper between isolated circuits cut a supply area in pieces | 11 | supply copper stays, but at the mains |
| The search for a smaller board went on for a quarter of an hour and won nothing after the second try | 12, 16, 20 | `SMALLER_STEPS` in `trial.rs`: a fixed amount of work, counted in steps and not in time |
| The pads of a chip were closer than the project allows; it said "5 places break the rules" | 16 | names the part, both numbers and what helps |
| The middle contact of a relay on the mains had no way out: the slots beside it were only as long as the pins ask for, and its terminal lay far away | 4 | the slots leave room for a track (`leads` in `pins.rs` of `ecad-isolation`), and wires that need wide gaps are kept short (`Apart::extra`) |
| The heat of a sound amplifier was all it takes, 4.6 W, though most of it goes to the loudspeaker | 12 | a fifth word in `chips.txt`, and a figure of its own for one channel |
| SOT-23-8 has 0.15 mm between its pads, and the usual gap is 0.2, so every check found errors | 16 | `fit_gaps` in `fine.rs` of `ecad-finish` takes the smaller gap if nobody chose one |
| Small regulators (SOT-563-6) were 222 °C warm: 150 K/W to the board were taken, the data sheet says 27.6 | 12 | its own line in `package.rs` of `ecad-heat` |
| Slots between the pins of a relay were taken for copper on inner layers, 0.1 mm from the mains | 16 | holes without copper are none |
| A box of the list found no room on A4 | 19 of 600 | the next larger paper |

