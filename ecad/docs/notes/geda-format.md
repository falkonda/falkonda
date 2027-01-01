# gEDA and Lepton EDA: boards, schematics, symbols, footprints

Everything below comes from the printed manuals of both programs, from public files, and from comparing with the finished programs
(`lepton-netlist`, `lepton-cli`, `pcb-rnd`, KiCad 11). **Write no code here by reading KiCad's source.** No files of others go into this
repository: the tests write their own. The symbols of gEDA aren't here either: `src/sch/usual.rs` draws our own with the pins in
the same places.

| What | Read by |
| --- | --- |
| Board (`.pcb`, begins with `FileVersion` or `PCB`) and footprint (`.fp`, `Element`) | `src/pcb/` |
| Schematic (`.sch`) and symbol (`.sym`), begin with `v` and a date | `src/sch/file.rs` |
| Settings (`gafrc`, `gnetlistrc`, `lepton.conf`, project file of `gsch2pcb`), other pages, symbols on this computer | `src/sch/home.rs` |
| Symbols: units, pins, missing ones | `src/sch/shelf.rs` |
| What is connected, pages below | `src/sch/nets.rs`, `src/sch/sheet.rs` |

`.sch` and `.pcb` are also endings of Eagle, P-CAD, PADS and old KiCad. `ecad_geda::is_one` tells them apart. Files of pcb-rnd in its own
form (`ha:pcb-rnd`) are not read: `trouble` says to save them in the form of gEDA PCB.

## Boards

- `Thing[...]` counts in 1/100 mil, `Thing(...)` in mil, and newer files write units (`1.5mm`). Flags are numbers or words (`"square,thermal(0S)"`).
- Groups say which layers are one copper layer, and which ones are on top and below. A layer named `outline` or `route` is the edge. Without one
  the edge is the size of the drawing.
- Clearance is twice the distance, mask is the whole opening. Polygons are poured here with our own fill.
- Letters are those of the font in the file. Below they are turned over from top to bottom.
- The list of nets says only which pins belong together. Everything else gets its net from the copper. Without a list, nets are what
  copper joins.
- Rules that the board doesn't keep itself are lowered to what is there, which the notes say.

## Schematics

- Whole mil, y up. Alignment of texts from 0 to 8: left, middle, right in threes, and bottom, middle, top in each.
- **A text of size 10 has capitals of about 3 mm**, as measured in the pictures of `lepton-cli`.
- `show`: 0 name and value, 1 value, 2 name. What a symbol says and the part doesn't is not drawn.
- Embedded symbols (`EMBEDDEDname.sym` and `[ ... ]`) are in the coordinates of the page, already turned.
- Slots (`slotdef=2:4,5,6`, by `pinseq`) become units. Several drawings with one `refdes` are one part. The same slot twice under one
  name are two parts: the second gets a name of its own.
- `net=GND:7` on a part connects pins that no drawing has. They get a unit of their own below the page. On a symbol with one pin it
  makes a power symbol.
- `source=` makes a box with pages below. Names of parts below are `S1/R1` unless the settings say no, so pages used twice work.
- **Buses connect nothing.** Where a wire ends on one without an entry, a bus of ours would connect it, so they are thick lines then.
- Old forms: `uref`, `label`, `pin3=5`, `slot2=4,5,6`, files before 2000 with shorter lines.

## Symbols that nobody has

Designs rarely come with their symbols. First those beside the file count, then those of a gEDA or Lepton EDA on this computer, then our
own. What is left is a box with a pin at each wire that ends in the open near it. Symbols that stand often show their pins best: a place
where most of them have a wire. The pins are counted through, so a board beside it calls them differently, which the notes say.

## Numbers (1 Jan 2027)

- **Boards: 32 public files, all read.** KiCad 11 reads 31 of them, with the same number of pads, tracks and vias in each, but leaves out the
  polygons. Against the Gerber files of pcb-rnd, copper, mask, paste and print are the same but for the shapes of letters, rounded
  corners of gaps around square pads, and the ends of thermal spokes.
- KiCad's design check: no error on 28. The other 4 have 7 shorts, 2 gaps, 4 holes and 2 open ends, all in the original too.
- **Schematics: 17 public files of 13 designs. All 725 pins that `lepton-netlist` knows are in the same nets**, with its symbols on the
  computer and without. 6 of the files use symbols that nobody has (22 kinds).
- **Symbols: 1,490, no pin missing. Footprints: 1,171 from the boards, no pad missing.**
- 2,664 damaged files: no crash. Files that end too early say how many lines are missing; such boards are refused with the reason.

## Left over

- Patterns inside shapes, Lepton's `pcb` settings beyond those above, and pin numbers of missing symbols from the board.
- Footprints that a program makes when asked (M4, pcb-rnd's generators).
