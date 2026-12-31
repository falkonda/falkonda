# CADSTAR: boards, schematics, libraries

Everything below comes from files that people published and from comparing. **Write no code here by reading KiCad's source.** Its
finished program and its test data may be used for comparing. No files of others go into this repository: the tests write their own
(`src/tests.rs`).

| What | Head | Read by |
| --- | --- | --- |
| Board (`.cpa`) | `(CADSTARPCB`, `FORMAT LAYOUT` | `src/board` |
| Schematic (`.csa`) | `(CADSTARSCM`, `FORMAT DESIGN` | `src/schematic` |
| Footprints (`.cpa`) | `FORMAT LIBRARY` | `src/library.rs`, `board/parts.rs` |
| Symbols (`.csa`) | `FORMAT SYMBOL` | `src/library.rs`, `schematic/shelf.rs` |
| List of parts (`.lib`) | `# FORMAT 32`, or a part at once | `src/library.rs` |
| What CADSTAR itself saves (`.pcb`, `.scm`) | | not read: it has to be exported as an archive |

## Values

- Archives are lists in brackets, Windows-1252. The unit is 10 nm, y points up. Angles are thousandths of a degree, before version 13
  tenths (the last number of `FORMAT`).
- **Which pin is which pad** (all 2,373 pins of two designs that have both files): `PIN Pn COMP n` of a net on a board is the
  n-th pad of the footprint. Pin k of the part belongs to the pad whose number is its `PINIDENTIFIER`, and to pad k if it has none (older
  files). The name of the pad is `PINNAME`, or an identifier that is no number. In the schematic `SYMPINNAME` says which pin a terminal is
  after pins or gates were swapped. Counting pins alone gives shorts that no check inside one file sees.
- Pins of symbols are drawn as loose lines. The line that ends at a terminal becomes the pin with its length.
- Symbols are mirrored left to right before they are turned.
- `'NAME'` is NAME with a bar over it, in all texts.
- What nobody sees has the colour `INVISIBLE` in `DISPLAY`.
- The name of a footprint is `(PartDefinitionReferenceName)` and, in brackets, `(PartDefinitionAlternateName)`.
- A net without a name is called by its number, `$12`, on the board as in the schematic.
- Connections without a `PATH` are straight. Those of a net need not all be there: nets are the same by name on all sheets, so the
  import checks every net against the file and says so ("Checked: all N nets").
- Schematics drawn on another grid than 1.27 mm get that grid as the grid of the project (`Schematic::settle_grid`).
- `.lib`: `.Name (number) :version ;description`, the footprint, lines with `*` (`STM` letters of the designator, `PNM` names of pins, `PLB`
  labels), attributes (`$` schematic, `%` board, `~` part, `@` both, `!` read only), then for each gate its symbol and its
  pins as `pin.kind!type`. `/GND 4.0` is a pin that no symbol shows. A line that ends in `&` goes on in the next.
- A list of parts names symbols and footprints of other files. All in its folder are looked at; a part whose symbol is not there gets a box.

## What the checks showed

- **Boards:** 18 public ones, up to 423 parts. 0 shorts and 0 open connections in KiCad 11 on the four that are finished. Parts, pads,
  vias and tracks are as many as KiCad 11's own import has. KiCad makes 41 areas on CI883A out of 1,298 zones; here a piece of copper that
  is drawn once is one shape. Design checks still list what the originals have closer than their own rules: 499 (where KiCad stops counting) on
  CI883A, 80, 19 and 12 distances on the others.
- **Schematics:** 24 public ones. All nets are the same as in the file in all of them, the largest with 347 nets and 1,575 pins. Four are drawn on no
  regular grid, which KiCad lists (up to 324 times).
- **Pairs:** 5 designs have both files. KiCad 11 finds 0 differences between schematic and board, but for pins that have no pad in the
  original.
- **Libraries:** few people publish them. One set of three files from a site for parts, one footprint with a pad for heat, and two lists of 100
  parts each: all come in.

Different here, and in the report: parts that a variant leaves out if only the board is there, values for signal calculations, sets of
rules for areas, height limits of areas (parts are kept out altogether), the table of drills.

Not tried, as no sample had it: boards with blind vias, blocks with several copies, archives before version 11.
