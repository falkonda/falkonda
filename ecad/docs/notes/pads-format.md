# PADS: boards, schematics, libraries

Everything below comes from files that people published, from Mentor's own printed description of the
text of libraries (`Plib_ASCII.pdf`) and from comparing. **Write no code here by reading KiCad's source.**
Its finished program may be used for comparing. No files of others go into this repository: the tests
make their own.

| What | Read by |
| --- | --- |
| Board as text (`.asc`) | `src/text` |
| Board of PADS Layout itself (`.pcb`) | `src/binary` |
| Schematic as text (`.txt`) | `src/logic/text.rs` |
| Schematic of PADS Logic itself (`.sch`) | `src/logic/binary.rs` |
| Libraries as text (`.p .d .c .l`) | `src/library`, `src/text/library.rs`, `src/logic/library.rs` |
| Libraries of PADS itself (`.pt9 .pd9 .ld9 .ln9`) | `src/binary/library.rs` |

## Boards as text

What was measured on the test files of KiCad's source (`qa/data/pcbnew/plugins/pads`, 42 `.asc`,
nine of them with a `.pcb` twin). The reader for text files is `crates/pads/src/text`, the model
it fills `crates/pads/src/design.rs`, and `cargo run -p ecad-pads --example look -- [-l] [-p] FILE`
prints what is in a file.

### The file (`.asc`)

- Head: `!PADS-POWERPCB-V9.5-MILS! DESIGN DATABASE ASCII FILE 1.0`. Units: BASIC (1/38100 mil, or
  2/3 nm), MILS, METRIC, INCHES. `250L` after the version is the mode with 250 layers (EasyEDA
  writes it, with layers 121 to 134). Text is UTF-8 or Windows 1252.
- Libraries: `*PADS-LIBRARY-PCB-DECALS-V9*`, `-PART-TYPES-`, `-LINE-ITEMS-`, `-SCH-DECALS-`.
- Files of Pulsonix have `*SIG*`, no table of layers and no films. Their labels lie on layer 10
  (front) and 11 (back), and are given as they are seen on the board.
- Items: `NAME TYPE X Y PIECES [FLAGS] [TEXTS] [SIGNAL]`. Pieces have a line style from version
  9.4 on; the remark line above tells. The corner of an arc has 8 numbers: place, begin and sweep
  in tenths of a degree, box. It ends at the next corner.
- Pads: only the first row of a stack has the drill, then `P` or `N`, then a slot (`angle length
  offset`). Layers -2, -1 and 0 are the side of the part, all inside and the other side.
  Thermals: `RT angle outer spoke spokes` in decals, `RT outer angle spoke spokes` in vias.
- Labels of parts are in the frame of the part before it is turned over: on the back, the first
  and the last layer change places and `M` toggles. A label of a part replaces that of its decal
  for the same attribute; those missing come from the decal. `NONE` is not shown, `ORTHO` stays
  upright.
- `UP` hangs below its point, `DOWN` stands on it. The height of a text counts the room around
  the letters: KiCad measured 0.64 (width) and 0.69 (height) of it for the letters.
- Parts on the back are turned first and then mirrored left to right.
- Routes: layer and width of a point are those of the way to the next one, 0 is unrouted, 65 the
  last. A point with CW or CCW is the center of an arc from the point before to the one after.
  Trunks that ways share are there several times. `TEARDROP P w l` and `N w l` are hundredths of
  the pad, always 90 90 here.
- Poured copper: `HATOUT` minus `VOIDOUT`, then larger by half the width of its line, and the
  spokes `PADTHERM` and `VIATHERM` (those without a width are placeholders). `POUROUT` is the
  border. The lowest priority is the strongest. Some files have borders only.
- Rules: `LAYER DATA` and `RULES_SECTION PARENT` use the unit of the file, `MILS` and `METRIC`
  say their own. Values nobody set: MAX_LENGTH 50000 mil.
- Values of the stackup nobody set: 10 mil between layers, copper 51435 nm, 4.3.
- Films (`CAM`) say what the factory gets: which layers, pads, vias, texts, outlines of parts, and
  how much larger pads are (a quarter of a millimetre and so on; half of it on each side). Vias are
  almost never on the films of the solder mask, so they are tented.
- `Geometry.Height` is the height of a part: `0.5mm`, `50.00mil` or `900000dbunit` (2/3 nm).
- Test points: side 0 is the back, 1 the front.

## How a design becomes a board

In `crates/pads/src/board`, along `crates/cadence/src/allegro/board`; `import` in `lib.rs` does the last
steps. All 42 text files of KiCad 11.0.0 (`qa/data/pcbnew/plugins/pads`) become projects.

- `layers.rs`: the films say which of our layers something is on. What no film shows goes to a user
  layer. `turned` is the layer that takes the place of another when a part is turned over.
- `pads.rs`: pads, vias, solder mask and paste, also from the films. For parts on the back, the
  settings of the film are those of the back and the layers of the padstack those of the front.
- `mod.rs`: nets, routes without what is there twice, vias, items, texts, test points, groups.
- `parts.rs`: a footprint is built as on the front, then `flip`; its angle is then 180 minus that in
  the file. Pins that a net has and the footprint does not are in the report.
- `zones.rs`: one zone for each border with the copper as it was poured, cut-outs, planes, teardrops.
- `dims.rs`, `stackup.rs`, `rules.rs`: dimensions, layers and every distance by kind of thing, class,
  pair of classes and layer. The weakest rule comes first, as the last one that fits wins in KiCad.

## What the checks showed

Checked with KiCad 11.0.0: its own import of the same files, its design check, and pictures of both on
top of each other. `cargo run -p ecad-pads --example against -- OURS KICADS` compares two boards. Places
and sizes of pads, vias and tracks are the same but for what follows, where the design check and the
copper in the files say that KiCad's import is wrong:

- Rows of padstacks: -1 is for the layers inside, 0 for the other side. With both exchanged (as in
  KiCad's import), square first pins short tracks inside, and poured copper is too near.
- Part types can give pins other names (`K A` after the gates, by the order of the footprint). KiCad
  loses the nets of such pins. Pulsonix writes joined pins there (`1,2,3`); nets have the numbers.
- Filled copper (`COPCLS`, `COPCIR`) ends at its outline; the pen stays inside. With half the pen
  around it, two boards get shorts. Poured copper (`HATOUT`) does get half the pen around it.
- `UP` and `DOWN`: KiCad has them the other way round. On every larger board fewer labels lie on pads
  as we have them, such as 46 instead of 294 on MC4_PLUS_CSHAPE.
- KiCad 11 drops the drill of pads whose copper differs by layer.
- Planes can be saved as outlines only (`PLANEFLAGS OUTLINE`). If nothing on a layer is poured, its areas are poured by us and the report says so.
- Poured copper keeps the distances of the rules to a few thousandths of a millimetre, so the zones are
  right as they come, without a refill. Exceptions are in the files: parts moved after pouring
  (Pulsonix), a rule for a net that came later (Dexter), teardrops, which PADS pours around as if they
  were not there.

Not sure: how long teardrops are (nothing here shows it; hundredths of the pad, from its middle), and
how far labels start from their point (KiCad moves them by 0.35 mm; that would fit a little better).
`COPPER` with a 2 in the place of the flags (two boards, never with a net) lies on several nets; it is
kept as it is.

Left over in text files: wire bridges, which the report names as lost.

## Boards of PADS Layout itself (`.pcb`)

All twelve files at hand open. Against their export as text (nine have one): pads and vias all the same,
4,999 of 5,003 tracks. **Not read:** attributes of parts, and which nets a class has. The report says so and names
the way round, File > Export. Both are in the tail of the file, in serialised objects.

A file without its export is checked by what `ecad drc` finds unconnected: 2FOC_5 0 (347 vias), LCORE_2, LCORE_4, MAIS_FC and
Ems4 0, MC2_PLUS 6, Dexter 131, nearly all on the ground area of its back, which has no net in the file. MC4_PLUS_CSHAPE and the
TMS boards are not routed. This found what the text could not, as all boards with vias of the kind 0x22 have none that matches.

- Head `00 FF`, u16 version 0x2021 to 0x2027. From byte 6 a table of 16 bytes for each list: u32 0, count,
  bytes, 0. The lists follow each other without a gap. List 1 is the table itself. The lists 41, 42, 45, 46 and 48 have
  no count and lie between 40 and 49; the classes (280 bytes each, name at 8) lie before 67.
- Lengths are BASIC (2/3 nm), moved by the origin in words 12 and 13 of list 3. A reference has the list in its
  high byte and the index in the low 24 bits.
- List 3 is the setup ([1] layers), 4 and 5 pad stacks (0 oval finger, 1 rectangular finger, 2 round, 3 square, 6 and 7
  thermal, 8 anti pad), 8 texts, 10 drawings (upper half of word 10: how many
  texts, the first in word 18, where copper without texts has its net), 11 their pieces, 13 arcs, 14 footprints ([23] bit 0: a via), 17 types
  (footprints in [14..45], each twice), 22 parts (word 16: cluster), 52 to 55 poured copper, 56 and 57 films, 27, 29, 60, 61, 62 and 64 tracks
  (60 joints: the byte 32 has the kind in its lowest bits, 1 pin, 2 via; 0x20 can be set too),
  68 clusters, 69 layers (31 records: [0] flags, [2] kind, name at 12, [11] direction, [12] to [15] silk, paste, mask,
  assembly, [16] thickness, [17] copper, [18] epsilon as f32).
- Rules lie in 26 pages of {start, end, count}; the index of one is (pointer − start − 8) / size, with the sizes 41: 188, 42: 84, 45: 124,
  46: 40, 48: 864. List 41 has 29 distances, 4 of the same net, three widths; 48 the pairs (longest at word 5, gap 7, number
  144, width 145 as f64); 67 says what a rule is for (3 all, 22 a part, 23 a net, 24 a connection, 66 a class).

## Schematics

Compared were what the text says, what the file of PADS says, and the nets that our own schematic has at the end. All 23
files of PADS Logic give the same design as their export as text, and three larger texts have the 51, 28
and 65 nets of the original with the same pins.

- Text: `*PADS-LOGIC-V9.0*` and `*PADS-POWERLOGIC-…`, from version 5.2 on. Parts are called `U1-A` (gate) or `P1-3`
  (pin of a connector).
- File: head `00 FE`, version 0x0D. Tables of 28 bytes for each list: 21 lists for the design, then 24 for each sheet. The unit is
  2 mil. The byte 22 of a pin has its angle (bit 0) and mirror (1 and 2), 23 and 24 how number and name stand
  (bit 0 upright, 16 middle, 32 right). Arcs of mirrored drawings can be out of date.
- Pictures (OLE) lie behind the last sheet: count, class, size, a compound file. The sections 13 and 23 were empty everywhere.
- `partner.rs` in `ecad-formats` finds the board of a schematic by the names of parts and nets, as neither names the
  other, and `copies` knows a file and its export as text for the same design.

## Libraries

Several files make up one: `.p` types of parts, `.d` footprints, `.c` drawings of symbols, `.l` lines. `library::import` joins those of
the same name and takes what they need from others in the folder. The `.c`, `.d` and `.p` of programs in C are told apart by
their content.

- `.d`: `NAME I|M x y attributes labels pieces texts pins stacks maxlayers`; `I` are mils, `M` millimetres. Pieces are `KIND corners width layer last`
  (`last` is the line style, the pin of copper, or the bits of a keepout: 1 parts, 2 tracks and copper, 4 poured, 8
  vias, 16 test points). Rows of a stack: `RF corner angle length offset` has the corner **first**, other than in `.asc`.
- `.p`: `NAME footprints(with :) I|M family attributes gates signals pinmap flag`. The footprints can be missing.
- `.c`: as in the text of a schematic, but mirrored pins have 2 and 4 in place of 1 and 2 (all 131 files at hand; 1,197 of 1,197 pins
  then lead to their symbol). `PIN`, `PINSHORT`, `PINB`, `PINORB` and `PINVRTS` come with PADS and are drawn by us; `PINIEB` is not.
- The files of PADS itself: 24 bytes of head (u16 6, u32 room, u32 count at 8), a directory of 64 bytes for each room (u32,
  offset, length, number, time, name), then the records. Deleted records stay without an entry.
  `.pd9`: name[41], unit, u16 pins, stacks, attributes, labels; then pins 32, stacks 20, rows 24, attributes (`name\x01value\0`), labels 36
  bytes, then the drawing. `.pt9`: name[41], gates at 48, footprints 52, family 54, prefix 58, from 186 the pins of each gate, then
  the names of the footprints, 41 bytes each.
- Measured: all 56 footprints of one `.pd9` to the last byte, 35 types; 446 text files of six public designs. One footprint is there in both forms and
  differs by 1 nm.
- **Not read:** the contents of `.ld9` and `.ln9`, as every sample was empty, and names of pins in `.pt9`, never seen filled. Such parts get a plain box as
  symbol, and the report says to export the library as `.c`.
