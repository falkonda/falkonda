# LTspice: schematics, symbols, and what the simulation needs

Everything below comes from files that people published, from LTspice's printed help, and from comparing. **Write no code here by
reading KiCad's source.** Its finished program may be used for comparing. No files of others go into this repository: the tests
write their own (`src/tests.rs`). LTspice's own symbols and models belong to its maker, so none of them are here either:
`src/usual.txt` has drawings of our own with the pins in the same places.

| What | Read by |
| --- | --- |
| Schematic (`.asc`, begins with `Version`, then `SHEET`) | `src/asc.rs`, `src/sheet.rs` |
| Symbol (`.asy`, `SymbolType`) | `src/asy.rs`; as a library `src/parts.rs` |
| Models | `src/library.rs` (files), `src/model.rs` (what a part is), `src/made.rs` (models of our own) |
| Commands | `src/commands.rs` |

`.asc` is also an ending of PADS. `ecad_ltspice::is_one` tells them apart.

## Values

- Lines of words. 16 units are 1.27 mm, y points down. Letters are UTF-8, UTF-16 or Windows-1252.
- **What is mirrored is turned first (with the clock) and then mirrored from left to right.** All eight ways were checked: pins meet wires.
- Wires connect where an end of one lies on another, also in the middle. Two that only cross do not.
- `WINDOW` says where a text of a part stands: 0 name, 3 value, 38 `SpiceModel`, 39 `SpiceLine`, 40 `SpiceLine2`, 123 `Value2`.
- `M` is a thousandth, `Meg` a million, and `1F` is a femto. Plain values are written as they are here (`10M`), all others as they are.
- A symbol without a letter for SPICE (`Prefix`) that has a page of its own name beside it is a box with that page below.
- The order of the nodes is `SpiceOrder`. It is the number of the pin here.

## How it simulates

- Fields as KiCad has them: `Sim.Device=SPICE`, `Sim.Params=type="V" model="..."`. Both programs run them.
- Nets with a name are global labels on the first page, so that `V(out)` in a command still finds them.
- Models: a command in the file, a file beside it (copied into the project), an LTspice on this computer (named by its path), else the
  usual models of `ecad-simulate`. Its amplifiers without a maker, gates, flip-flops and the 555 have models of our own in
  `NAME-models.lib`. Encrypted models can't be read by anybody else, and the report says so.
- What LTspice writes on a real coil or capacitor (`Rser`, `Lser`, `Rpar`, `Cpar`, `RLshunt`) is understood by `ecad-spice`
  (`Flattener::real`). KiCad's simulator does not know it.
- LTspice gives each coil a milliohm. Here only coils in a loop of nothing but coils and voltages get it, because they need it.
- A net between nothing but sources gets a name (`N001`): KiCad gives no net to parts that are not on the board.
- `ecad-spice` also learned `.dc dec V1 1m 10 5`, `mc`, `flat` and `gauss` with one value. Measurements that are not known are told and no longer stop a run.

## Numbers (31 Dec 2026)

- All 249 public schematics that were found come in. In each, the nets are compared with those of the original: no difference.
- **KiCad 11 has the same nets in all 249**, by the pins that both have. It had no LTspice, so it got our drawings as symbols. 7 of the files
  use LT1010 or LTC1043, which neither has: they are boxes with pins where wires end here, and have no pins there.
- Of 243 results, `ecad simulate` runs 198 without a word, each with 12 seconds. 24 lack a parameter or a source that is in no file, 6 take longer (oscillators),
  6 have measurements or signals that are not known, 2 have a formula of Laplace, 3 find no solution. The numbers were not compared with LTspice itself,
  because there was none to run.
- 65 symbols of people come in as parts.
- KiCad's check of the wiring finds nothing in most; in the others wires that end nowhere, in the original too.

## Next

- `.step` as several runs: now the first value counts and the report says so.
- `Laplace=` of E and G sources, `.measure ... param`, varistors, `MODULATE`, `SAMPLEHOLD`, thyristors and triacs, coils with a core (`Hc=`), sound files.
- `startup` and `steady` of `.tran`.
- Symbols of whole chips (`PowerProducts` and others) without LTspice are boxes. More drawings in `usual.txt` help.
