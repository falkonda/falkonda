# Will it solder: small parts that would stand up in the oven

Crate `ecad-solder`, repairs in `ecad-mend` (`stand.rs`), `ecad solder BOARD [--ramp N] [--all] [--fix PART...|all] [-o FILE]`, and the list of mistakes (F7; `crates/app/src/oven.rs`). Since 2026-12-31. **It is never a promise**: how parts are put on, their age and the paste count, too.

## What is looked at
Chips with two pads from 01005 to 0805. Larger ones stay down by their weight. The size comes from the footprint's name, else from the distance of its pads. Parts that are not fitted are left out.

- **Stands**: solder melts at one end first and pulls the part upright. The board around each part (10 mm) is cut into cells on each copper layer and between them, small at the pads. Air brings heat to the board, and far more for each square millimetre to small parts; copper, vias and the part's own body spread it. The result is how far the two ends are apart when the board gets from soaking (175 °C) to where solder melts (217 °C).
- **Paste**: one pad gets much more paste than the other. Not for 0805, and not where openings are drawn by hand.
- **Hole**: an open via over 0.15 mm in one pad only. Said in one line as something to order and not as a mistake: 28 parts on good boards have one, and few files say that the factory fills it.

The oven warms up by 3 °C a second, the worst that a factory may do. The answer also has the fastest speed at which each part holds. For parts that hold it is a little too low, as a quicker oven gives the heat less time to get apart.

## Where the limits come from
2, 3, 5, 10 and 25 °C from 01005 to 0805, the lower ends of what [an assembly house tells](https://www.atlaspcb.com/blog/pcb-tombstoning-prevention-smt/), as also 15 % for paste. That page names no measurements, and we found no better public numbers. Sizes of bodies: Raravikar, Panat and Jadhav, IEEE Trans. CPMT 2 (2012) 1486. Ramp of 1 to 3 °C a second: [JLCPCB](https://jlcpcb.com/blog/pcb-tombstone).

## Repairs
All parts are tried at once, round by round, as filling the areas takes longest: bridges to the area, a narrower track at the slow pad, a wider one at the quick pad, longer or single bridges, and these together. Each round fills the areas anew. At the end all design checks run; whoever made something wrong goes on to the next way. What filling the areas alone would put right may not come back.
- Bridges alone help a 0402 by 0.3 to 1 °C only. A single one, or a wider track at the other pad, helps much more.
- A bridge says how much current it carries for 10 °C, reckoned as a long track, which is careful.
- A via in a pad or right beside it is not moved. The answer says that a person should.

## In the window
Warnings above those about print, with the preview and the one click of all repairs. "This is fine" and "Hide this kind" are kept in the project file under `ecad`, `checks`, as those about joined chips are (`decided.rs`). If all is well, one quiet line says up to which speed. Without filled areas nothing is said, as each pad would look bare.

## Checked
- **By hand** (`crates/solder/tests/solder.rs`): seven pads by the usual formulas for discs, fins, bridges and areas. The program is 9 to 20 % away from them: more for a track against an area, less for bare pads.
- Equal pads: under 0.3 °C apart. One step in time against 40: 0.14 °C at most. Coarse cells against fine ones: 0.16 as a mean, 1.5 at the worst; those near the limit are always looked at finely.
- An open trial: FCT Assembly and BlueRing (SMTAI 2021) put 0805 on 70 µm copper with one pad in the ground area, and none stood up. Nothing is said about that board. This is weak proof, as the limit for 0805 is high.
- **69 boards with 4,287 small parts.** All nine demo boards of KiCad that have such parts: no warning (vme-wren 1,074 parts, jetson 717). Boards for KiCad's tests: 40 parts on 5 boards. 38 of them are on three boards that say they are 4.5 to 4.7 mm thick, which looks like a slip in the file, and the text asks about it. Two are real: a 0402 in solid ground against a track of 0.2 mm. Uneven paste: 1.
- Repairs: 28 of the 40 at once, the others say why not. The repaired boards in KiCad 11 with areas filled anew: no new mistake on four of four.
- 0.1 to 5 s for a board, 0.4 at most when it is looked at again, as what is around most parts stays the same (`Memory`).

## How sure it is
With half as much heat from the air for each square millimetre of board the result about doubles, with twice as much it halves; wind from 0.5 to 5 m/s changes it by a quarter. So it says "can be off by half". Nobody has measured a board of ours.

## Next
Measured boards. Vias moved away from pads. A profile of the oven as a file. Parts with a pad on each side of a large one, such as LEDs with three pads.
