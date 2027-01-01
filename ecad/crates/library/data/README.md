# The libraries that are part of the program

`parts.pack` has the footprints of the KiCad libraries that `standard.pack` doesn't replace, by the KiCad library team
and its contributors. Until January 2027 it had their symbols too; the names of pins counted from them are still used:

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

`standard.pack` has footprints and symbols that are our own work and take the place of KiCad's under the same names:
screw holes, packages of chips, resistors, capacitors, connectors and more. Crate `ecad-standard`
draws the footprints from the sizes in standards (ISO 273, ISO 7380, DIN 965, ISO 14580, ISO 7089) and data
sheets, nothing in them is taken from KiCad's files. They have the licence of this program.

```sh
cargo run --release -p xtask --features pack -- standard
```

It has symbols too, drawn by us, with our own texts and figures from data sheets. Names, numbers, places and kinds of
their pins, and the volts and amperes of parts whose sheet nobody read yet, follow KiCad's symbols, so that every
schematic opens as before.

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
