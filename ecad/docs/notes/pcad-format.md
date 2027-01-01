# P-CAD: boards, schematics, libraries

Everything below comes from files that people published, from the printed manual of the format, and from comparing. **Write no code
here by reading KiCad's source.** Its finished program and its test data may be used for comparing. No files of others go into this
repository: the tests write their own (`src/tests.rs`).

Only the text form ("ASCII") is read. What P-CAD saves by itself is not: `.sch` and `.pcb` begin with `II` and `;P-CAD 2006`, `.lib`
with a table of offsets. `trouble` says how to save them as text.

| What | Has | Read by |
| --- | --- | --- |
| Board (`.pcb`) | `pcbDesign` | `src/board` |
| Schematic (`.sch`) | `schematicDesign` | `src/schematic` |
| Library (`.lia`) | only `library` | `src/library.rs` |

## Values

- Words in brackets, `(name value (inner ...))`. How large the letters are does not matter. The first line `ACCEL_ASCII "..."` is
  missing in some files. Texts are Windows-1252 or 1251, which the letters themselves have to tell.
- Lengths have their unit in the number (`0.17mm`), behind it (`12.0 mil`), or are in `fileUnits`. y points up. Angles are degrees.
- **What is flipped is turned first and then mirrored from left to right**, on boards and in schematics. The other order gives shorts
  at 90 and 270 degrees.
- The third value of `polyPoint` is the angle of an arc in tenths of a degree, to the left if positive. `triplePointArc` is the middle,
  the start and the end against the clock.
- A `~` starts and ends a bar over the letters.
- `NET00012` is a name that nobody gave.
- Lines without a width are 10 mil wide. Letters made of lines are 0.66 of their height.

## Boards

- A pad or via is under solder mask if its style says `NoConnect` for the mask layer (4 or 5). `pasteSwell` makes it smaller.
- The outline of an `island` of poured copper is where the middle of the pen goes: half of `width` comes on top.
- Texts of a part (`patternGraphicsRef`) count from the part, but are turned as on the board.
- Pads are called like the pins of the component: `padPinMap`.
- Some boards have no nets at all, or copper without one. Copper that touches is a net then (`ecad_import::Board::find_nets`).

## Schematics

- `pt` of a pin is where it meets the drawing. Wires connect `pinLength` away (300 mil if it is not said) in the direction of `rotation`.
- Which pin that is: `compPin` with the same `symPinNum` and `partNum`. Pins with `symPinNum 0` are in no drawing, though they are at a
  net. They become a unit "Supply" below the sheet.
- Wires name their nets, and nets of the same name are one on all sheets. Every pin is compared with the `netlist` after the import.
- `compType Power` is a sign that names its net.

## Numbers (31 Dec 2026)

- 24 public boards come in. KiCad 11 reads 23 of them, and has as many footprints, pads, vias and tracks as we do, except that we leave
  out things that are there twice, keep arcs as arcs and keep the poured copper.
- KiCad 11's design check of them: no error on 8. No closed outline on 6, in the original too. The others have distances below their
  own rules in the original (234 on the worst, 0.175 mm where the rule says 0.18), 5 have open connections (1 to 9).
- 2 public schematics (one circuit of KiCad's test data, saved twice): all 5 nets with 11 pins as in the original. **No other public
  schematic as text was found**, 5 in the binary form.
- 1 library, also of KiCad's test data. No real one was found.

## Not read

- The binary files, tables and pictures, rooms, net classes of schematics, simulation data.
- Never seen in a real file: buses, frames (`titleSheet`), signs of the norm (`ieeeSymbol`) and De Morgan drawings. They are read as the
  manual describes them. Of De Morgan drawings only the one that stands on the sheet comes along.
