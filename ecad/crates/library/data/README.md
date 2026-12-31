# The libraries that are part of the program

`parts.pack` has the symbols and footprints of the KiCad libraries, by the KiCad library team and its
contributors, but for those that `standard.pack` replaces:

| | Source | Commit |
| --- | --- | --- |
| Symbols | <https://gitlab.com/kicad/libraries/kicad-symbols> | `376356ea02d4656444ba9ed294ebfa28556195c9` (2026-12-25) |
| Footprints | <https://gitlab.com/kicad/libraries/kicad-footprints> | `a2aff252521d9e11c0b157b3d99c910e47f3ccfc` (2026-12-23) |

They are licensed under [CC-BY-SA 4.0 with an exception for designs](LICENSE.md): what you design with
them is yours, without conditions. The file here is only packed differently. Left out are the
identifiers inside footprints, which are new on every board anyway, and space.

To make it again from newer checkouts of both:

```sh
cargo run --release -p xtask --features pack -- pack ../kicad-symbols ../kicad-footprints
```

## Parts that follow from standards

`standard.pack` has footprints that are our own work and take the place of KiCad's under the same names:
screw holes, tooling holes, fiducials, net ties, test points, pin headers and sockets, chip resistors and capacitors, resistor arrays, shunts, tantalum and electrolytic capacitors, resistors, capacitors and diodes with wires, TO-220, TO-247, TO-126, TO-92 and metal cans, crystals, inductors, fuses, LEDs with and without legs, diodes, bridge rectifiers, DIP, SO, SOJ, SOT, QFP, QFN, DFN, SON, BGA, CSP, PLCC and their sockets, headers of JST, Molex and Phoenix Contact, resettable fuses, connectors of Samtec and Hirose from board to board, connectors of TE for flat cables, D-sub connectors, push buttons, USB sockets, buzzers, relays, DC/DC converters, clock oscillators, trimmers, slide potentiometers, holders for button cells, steel spacers of Würth, DIP switches, varistors, terminal blocks with screws and with springs, box headers, places to solder wires to, solder jumpers, chokes and ring cores, holes to break boards apart. Crate `ecad-standard`
draws them from the sizes in standards (ISO 273, ISO 7380, DIN 965, ISO 14580, ISO 7089) and data sheets,
nothing is taken from KiCad's files. They have the licence of this program.

```sh
cargo run --release -p xtask --features pack -- standard
```

## Parts made from data sheets

`sheets.pack` has parts that are our own work. The program read their pins and sizes in the data sheets
of the makers (crate `ecad-datasheet`) and drew symbols, footprints and 3D bodies by itself. No symbol
or footprint of a maker or of another library is in it, and no text of a data sheet. They have the
licence of this program, and what you design with them is yours, without conditions.

A part is only in it when every pin was read twice and both times gave the same, and when its package
has all sizes. How that is checked is told in [datasheets](../../../docs/notes/datasheets.md).

```sh
cargo run --release -p ecad-datasheet --example library -- FOLDER LIST.tsv SHEET.pdf...
cargo run --release -p xtask --features pack -- sheets FOLDER
```
