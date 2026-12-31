# DipTrace: boards, schematics, libraries

Everything below comes from files that people published, from DipTrace's own printed description of its XML export
and from comparing. **Write no code here by reading KiCad's source.** Its finished program may be used for comparing.
No files of others go into this repository: the tests write their own (`src/tests.rs`, with a small writer of every table).

| What | Head | Read by |
| --- | --- | --- |
| Board (`.dip`) | `DTBOARD` | `src/binary/board.rs`, `src/board` |
| Schematic (`.dch`) | `DTSCHEM` | `src/binary/schematic.rs`, `src/schematic` |
| Library of parts (`.eli`) | `DTELIB` | `src/binary/library.rs`, `src/library.rs` |
| Library of footprints (`.lib`) | `DTCLIB` | the same |
| The XML of any of them | | not read: `trouble` says which file to take |

`src/rows.rs` holds what a pad, a hole and a shape mean, for all four. `.lib` is also what KiCad 5 and older call their
symbols; the head tells them apart.

## Values

- Head: a byte with the length, the word, the version. Then tables without names or lengths: a row can only be read if
  all before it was read right, so each reader has to end at the last byte of the file.
- Whole numbers have 3 bytes, less 1,000,000. Lengths and factors 4 bytes, less 1,000,000,000: 30,000 make a millimetre, factors
  are ten thousandths, angles ten thousandths of a radian (parts in schematics: of a degree). Flags have one byte, colours three.
  −10,000,000 and −10,000 mean "not set".
- Texts: a whole number and Windows-1252, or from board 39, schematic 33, `.eli` 21 and `.lib` 18 on a u16 and UTF-16.
- Lists have their count in front. y points down everywhere, angles go against the clock.
- **What was deleted stays in the file**, switched off: pads with an id of 0 or less, holes, pins and lines whose first flag is not set,
  shapes of kind −1 and 0. The first and last pad of each list are empty.
- Copper areas are rings, the way of the middle of the pen: copper, holes in it, copper in these. Holes nearly always run clockwise and can touch
  each other or reach over the edge, so how deep a ring lies does not always tell what it is.
- Shapes of parts are ten thousandths of the size of the part, but absolute in `.lib` from 21 on. Column 17 has the width of the line,
  15 the quarter turns of a text.
- Pads: `end` has the side and what mask and paste do (0 as usual, 1 open or paste, 2 covered or none, 3 as drawn, in pieces).
  Form 20 is a fiducial, whose hole is the room around it.

## What the checks showed

- **Boards:** 22 public ones of the versions 37 to 60. All have 0 shorts in KiCad 11 and 0 open connections, but for one that was
  never routed (87). They keep their own copper
  as it was poured. It is often nearer than the area asks for, such as 0.23 instead of 0.33 mm on z80_board, so design checks
  list that (up to 499 times) until the areas are filled again. Copper, mask and paste were laid over the Gerber files that one of them came with: the same.
- **Schematics:** 18 of the versions 31 to 38. All 702 nets are the same in the file, in our schematic and in KiCad 11's list of nets.
- **Pairs:** 11 designs have both. Neither file names the other, so `formats/partner.rs` goes by names of parts and nets.
- **Libraries:** 674 files with 141,055 parts and 61,037 footprints, all to the last byte. Where a part has pads, 128,999 of 140,420 have exactly
  their pins; 11,421 have pads that no pin names, 637 pins without a pad, as in the original.

Different here, and in the report: names of 3D models (the models are in DipTrace, not in the file), dimensions in footprints, open lines
as keep-outs, wire bridges, simulation models. Wires that touch something without being connected to it, which DipTrace allows and
KiCad takes as a connection, end earlier or lead around it (`import/src/apart.rs`).

Layers without copper that the owner made come after the settings, and the layers a class may use after its row: both lists are empty
in most files. The second one becomes rules here, as do widths and distances that differ by layer.

Not tried, as no sample had it: boards before version 37, schematics before 31, passwords, buses with names inside of blocks.
