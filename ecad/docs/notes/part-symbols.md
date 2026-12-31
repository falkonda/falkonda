# Symbols drawn by us

KiCad's symbols are replaced by ours, library by library, as its footprints are ([part-library](part-library.md)). Names, numbers, places
and kinds of the pins stay KiCad's, so schematics open as before. Drawing, texts and figures are ours.

## State (1 Jan 2027)
- Complete: `Connector_Generic`, `Connector_Generic_MountingPin`, `Connector_Generic_Shielded`, `Device`, `Jumper`, `LED` (still without figures), `Switch`, `power`: 1,796.
- In part: `Diode`. The test names what is still KiCad's. **Finish a library before `xtask pack`**: a part of KiCad's that `extends` one that is now ours would lose its parent.
- Next: transistors, bridge rectifiers, `Connector`, then gates.

## Where it is
Crate `ecad-standard`, folder `src/symbols`:
- `figures.txt`: small drawings that others use (`@zener`). `figures.rs` reads them.
- `device.txt`, `jumper.txt`, `switch.txt`: parts without an order number, one line each, read by `table.rs`. `generic.rs`, `power.rs`, `switch.rs` make theirs by rule.
- `diode.txt`, `led.txt`: parts with an order number, read by `named.rs`: `%` a design (pins and drawing), `@` what a group shares, then a line for each part with its figures.
- `sign.rs` writes the file and puts the texts where no pin is in the way.

## Simulation data
- Each part with an order number carries the figures of its data sheet in the hidden field `Figures`, in the form of `facts.txt` (sheet, page, least, usual, most, at what). Only parts of ours get them, never KiCad's.
- Keys of diodes: `vr if ifsm vf ir cj qc trr rja tj`, Zener diodes `vz zz pmax`, surge suppressors `vbr vc pulse` (10/1000 µs) and `p820` (8/20 µs). What the sheet does not say is left out. A family (`BZM55Cxx`) has only what all of it share.
- The names of pins tell the simulation which diode they belong to: `A1`, `K2`; `K1A2` is the cathode of the first and the anode of the second one; a letter alone belongs to all. KiCad names many of them only `K` or `A`, or `A1` and `A2` for a part that works one way.
- Used so far: the bench reads voltage, current and watts from the description, which is made from the figures. A curve fitted from the figures is not there yet.

## Checks
- `ECAD_KICAD_SYMBOLS=<kicad-symbols> cargo test -p ecad-standard --test symbols_against_kicad -- --ignored --nocapture`: every symbol of the same name has the same pins (number, place, length, direction, kind, hidden or not), units and footprint. Names of pins have to be the same too, but for those of `Diode` and `LED`, which are counted as better names.
- `tests/symbols.rs`: pins on the grid, each reaching the drawing, no text missing. `tests/figures.rs`: all figures can be read and fit together: more current needs more volts, a suppressor holds, starts and lets through in this order, volts times amperes are the watts it is sold with. That found a misprint in a sheet (SMAJ78A).
- Look at each new drawing once: a diode the wrong way round passes every test of places.

## Found on the way
- KiCad's `BAV99` and `BAV99S` have the names of two pins changed over; ours follow the data sheet of Nexperia.
- `SW_MEC_5G_LED`: the names of its pins contradict its drawing in KiCad. The sheet has the button between 1 and 4 and the light between 2 (−) and 3 (+).
- `CLS6B-FKW` and its two relatives: KiCad calls the cathode of the green light `KR`, as that of the red one.
- Data sheets of TI, ST, Microchip, Espressif, Analog Devices, Infineon and onsemi are not read by programs, as these makers forbid it. A part that several make takes the figures of another maker; others have none, and say so by lacking the field.
