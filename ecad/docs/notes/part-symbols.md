# Symbols drawn by us

KiCad's symbols are replaced by ours, library by library, as its footprints are ([part-library](part-library.md)). Names, numbers, places
and kinds of the pins stay KiCad's, so schematics open as before. Drawing, texts and figures are ours.

## State (1 Jan 2027)
- 4,772 symbols. 4,738 have the pins of KiCad's of the same name, 34 are new. KiCad has 22,946.
- Complete: `4xxx`, `74xx`, `74xGxx`, `Connector`, the three `Connector_Generic`, `Device`, `Diode`, `Diode_Bridge`, `Jumper`, `LED`, `Switch`, `Transistor_Array`, `Transistor_BJT`, `Transistor_FET`, `Transistor_IGBT`, `Transistor_Power_Module`, `power`.
- Left out on purpose: `Q_PNP_ACAB`, and `IF3602`, where KiCad uses pin 7 twice. The test names them. **Before `xtask pack`** look at both: a part of KiCad's that `extends` one that is now ours would lose its parent.
- Figures: most diodes, some transistors. LEDs, connectors and logic chips have none yet.
- Next: voltage regulators, operational amplifiers, comparators, then other chips that are boxes with names.

## Where it is
Crate `ecad-standard`, folder `src/symbols`:
- `figures.txt`: small drawings that others use (`@zener`). `figures.rs` reads them.
- `device.txt`, `jumper.txt`, `switch.txt`: parts without an order number, one line each, read by `table.rs`. `generic.rs`, `power.rs`, `switch.rs` make theirs by rule.
- `logic_7400.txt`, `logic_4000.txt`, `logic_single.txt`: as `device.txt`. Lines with a dollar sign name pins and drawings that many have. Gates can be drawn in two ways (De Morgan).
- `connector.rs`: connectors that are counted; `connector.txt`: all others.
- `diode.txt`, `led.txt`, `diode_bridge.txt`, `transistor_*.txt`: parts with an order number, read by `named.rs`: `%` a design (pins and drawing), `@` what a group shares, then a line for each part with its figures.
- `sign.rs` writes the file and puts the texts where no pin is in the way.

## Simulation data
- Each part with an order number carries the figures of its data sheet in the hidden field `Figures`, in the form of `facts.txt` (sheet, page, least, usual, most, at what). Only parts of ours get them, never KiCad's.
- Keys of diodes: `vr if ifsm vf ir cj qc trr rja tj`, Zener diodes `vz zz pmax`, surge suppressors `vbr vc pulse` (10/1000 µs) and `p820` (8/20 µs). What the sheet does not say is left out. A family (`BZM55Cxx`) has only what all of it share.
- The names of pins tell the simulation which diode they belong to: `A1`, `K2`; `K1A2` is the cathode of the first and the anode of the second one; a letter alone belongs to all. KiCad names many of them only `K` or `A`, or `A1` and `A2` for a part that works one way.
- Used so far: the bench reads voltage, current and watts from the description, which is made from the figures. A curve fitted from the figures is not there yet.

## Checks
- `ECAD_KICAD_SYMBOLS=<kicad-symbols> cargo test -p ecad-standard --test symbols_against_kicad -- --ignored --nocapture`: every symbol of the same name has the same pins (number, place, length, direction, kind, hidden or not), units and footprint. Names of pins have to be the same too, but for those of `Diode`, `Diode_Bridge`, `LED` and the transistors, which are counted as better names.
- `tests/symbols.rs`: pins on the grid, each reaching the drawing, no text missing. `tests/figures.rs`: all figures can be read and fit together: more current needs more volts, a suppressor holds, starts and lets through in this order, volts times amperes are the watts it is sold with. That found a misprint in a sheet (SMAJ78A).
- Look at each new drawing once: a diode the wrong way round passes every test of places.

## Found on the way
- `ki_locked` says that the parts in one case are not alike. Ours have it where KiCad's have it, though KiCad is not even in this: a 74LS00 has it, a 74LVC2G00 not. The test compares it since the logic chips came; 250 of ours lacked it before.
- KiCad draws the output of a 74LS51 without the circle, though it inverts, and that of a 74LVC1GU04DRL with one of its own. Ours have the circle as part of the drawing, as the pins have to stay.
- The switches of 74LVC1G3157, 74LVC2G53 and 74CBTLV3257 are drawn as they stand with the select pin low.
- Jacks with transformers: how they are wired inside and which way round their lights are is as KiCad shows it. Nobody compared it with the data sheets yet.
- KiCad's `BAV99` and `BAV99S` have the names of two pins changed over; ours follow the data sheet of Nexperia.
- `SW_MEC_5G_LED`: the names of its pins contradict its drawing in KiCad. The sheet has the button between 1 and 4 and the light between 2 (−) and 3 (+).
- `CLS6B-FKW` and its two relatives: KiCad calls the cathode of the green light `KR`, as that of the red one.
- Data sheets of TI, ST, Microchip, Espressif, Analog Devices, Infineon and onsemi are not read by programs, as these makers forbid it. A part that several make takes the figures of another maker; others have none, and say so by lacking the field.
