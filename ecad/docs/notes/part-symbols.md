# Symbols drawn by us

KiCad's symbols are replaced by ours, library by library, as its footprints are ([part-library](part-library.md)). Names, numbers, places
and kinds of the pins stay KiCad's, so schematics open as before. Drawing, texts and figures are ours.

## State (1 Jan 2027)
- All 223 libraries: 22,994 symbols. 22,943 have the pins of KiCad's of the same name, 51 are new. KiCad has 22,946. No symbol of KiCad's is in the program any more.
- Left out on purpose: `Q_PNP_ACAB`, `IF3602`, where KiCad uses pin 7 twice, and the 7439 of `74xx_IEEE`, for which nobody found a sheet. The test names them.
- Figures: most diodes, some transistors. All others have none yet. A diode or transistor without figures has its volts, amperes and ohms from `rated.txt` in its description; nobody compared these with sheets, and a part leaves the list when its figures come (a test sees to it).
- Next: figures for the parts that have none, most used ones first.

## Where it is
Crate `ecad-standard`, folder `src/symbols`:
- `figures.txt`: small drawings that others use (`@zener`). `figures.rs` reads them.
- `device.txt`, `jumper.txt`, `switch.txt`: parts without an order number, one line each, read by `table.rs`. `generic.rs`, `power.rs`, `switch.rs` make theirs by rule.
- `logic_7400.txt`, `logic_4000.txt`, `logic_single.txt`: as `device.txt`. Lines with a dollar sign name pins and drawings that many have. Gates can be drawn in two ways (De Morgan).
- `connector.rs`: connectors that are counted; `connector.txt`: all others.
- `diode.txt`, `led.txt`, `diode_bridge.txt`, `transistor_*.txt`: parts with an order number, read by `named.rs`: `%` a design (pins and drawing), `@` what a group shares, then a line for each part with its figures.
- All chips (`mcu_*.txt`, `driver_led.txt` and so on) are written as `device.txt`. A part has one line: units, pins, drawing, what it is, keywords, filters, footprint.
- What else a pin of a processor can be stands behind its name: `name::key@place`, and `$key = NAME,NAME:kind:look`.
- A pin without a place follows the one before it, 2.54 mm down, or to the right where pins stand upright: FPGAs with 2,000 pins stay readable.
- Words behind what a part shows: `!` not bought, `lock` parts of a case not alike, `apart` not on the board, `dead` not simulated, `power` a supply.
- `74xx_ieee.txt` and `4xxx_ieee.txt` draw logic by IEC 60617. Its pins were compared with the same chips in `74xx`, which found 20 mistakes of KiCad's.
- `simulation_spice.txt` has a last cell with the fields `Sim.*`. The models that KiCad's file `Simulation_SPICE.sp` has are written anew in `simulate/src/usual/built_in.sp`, and taken where that file isn't there.
- `sign.rs` writes the file and puts the texts where no pin is in the way.

## Simulation data
- Each part with an order number carries the figures of its data sheet in the hidden field `Figures`, in the form of `facts.txt` (sheet, page, least, usual, most, at what). Only parts of ours get them, never KiCad's.
- Keys of transistors: see the head of `transistor_bjt.txt`; for radio also `cib`, `cre`, `rbcc`.
- Keys of diodes: `vr if ifsm vf ir cj qc trr rja tj`, Zener diodes `vz zz pmax`, surge suppressors `vbr vc pulse` (10/1000 µs) and `p820` (8/20 µs). What the sheet does not say is left out. A family (`BZM55Cxx`) has only what all of it share.
- The names of pins tell the simulation which diode they belong to: `A1`, `K2`; `K1A2` is the cathode of the first and the anode of the second one; a letter alone belongs to all. KiCad names many of them only `K` or `A`, or `A1` and `A2` for a part that works one way.
- Used so far: the bench reads voltage, current and watts from the description, which is made from the figures. Transistors with `ft` and `cob` get a model fitted to them in circuits ([chip-makers-models](chip-makers-models.md)). A curve for diodes is not there yet.

## Checks
- `ECAD_KICAD_SYMBOLS=<kicad-symbols> cargo test -p ecad-standard --test symbols_against_kicad -- --ignored --nocapture`: every symbol of the same name has the same pins (number, place, length, direction, kind, hidden or not), units and footprint. Names of pins have to be the same too, but for those of `Diode`, `Diode_Bridge`, `LED` and the transistors, which are counted as better names.
- `tests/symbols.rs`: pins on the grid, each reaching the drawing, no text missing. `tests/figures.rs`: all figures can be read and fit together: more current needs more volts, a suppressor holds, starts and lets through in this order, volts times amperes are the watts it is sold with. That found a misprint in a sheet (SMAJ78A).
- `ECAD_KICAD_FOOTPRINTS=<kicad-footprints> cargo test -p ecad-standard --test pins_and_pads`: each pin has a pad in the footprint of its part, ours or KiCad's. `ECAD_SHOW_FREE=1` names pads without a pin. It found 60 parts of KiCad's that can't work; `OTHER_FOOTPRINT` and `renumbered` in `symbols_against_kicad.rs` say what ours have instead.
- The simulator and the other checks read descriptions (`bench/src/module.rs`, `made.rs`, `intent/src/amps.rs`, `isolation/src/circuits.rs`). When a library of ours has other words than KiCad's, see that they still find volts, amperes, modules, load switches and isolation: compare what they read from both for every part. Words that cost us: `SMPS` among the keywords means a supply from the mains to the simulator, so plain converters must not have it.
- On 1 Jan 2027 the usual models of the simulator were compared for every part, read from KiCad's symbol and from ours. All differences left are wanted. `symbols_against_kicad` also says when a transistor is NPN in one and PNP in the other: six were (BD135 to 139, BD233 to 237), and no other check saw it.
- Look at each new drawing once: a diode the wrong way round passes every test of places.

## Rules for names and drawings
- A name of a pin that KiCad hides is hidden in ours too, but not where the box would then say nothing. Pins without any name get one (`A K C E B`; relays as in EN 50005).
- Names that would touch get smaller, from 1.27 to 0.635 mm at the least (`fit` in `table.rs`).
- Boxes show what is inside where it is simple: switches as they rest, diodes of protections, chokes, the LED of a light coupler, the digits of a display with the letters of their segments, the dots of a screen, adjustable resistors.
- Two relays of `crates/bench/src/relays.txt` were wrong and are right now (FTR-F1, RT31/RT42). Open: `AZ850P2`, whose coils are at 1–5 and 10–6 in KiCad's drawing and at 1–10 and 5–6 in our table.
- Where changeover switches rest, and the names we gave to pins without one, come from memory and not from a sheet.

## KiCad's mistakes, right in ours
- Logic by IEC: the pins of the 7401, the supply pins of the 74LS290, pin 5 of the 4002, 4012 and 4072, pin 3 of the 74LS49, kinds of outputs of many. XC9536XL has 36 macrocells, not 72. LBB110, AQH0223A, MC3486N, TDA7260, pin 4 of the Z0103. The symbols for IBIS name types that KiCad itself doesn't know.
- No pad for a pin, or the wrong footprint: MC9S08A…xFGE, MC9S08QG4 and QG8, MSP430F5217/19/27/29, MSP430G2210, PIC18(L)F2450-ISO, NCP107xP, LNK302D to 306D, LT3430, BCP53, BCP56, PBSS301PZ, PZT3904, PZT3906, IRF6802SD, IRL6297SD, STTH2002D, AUIPS6044G, MCP3427-xMF, CH236D, CH246D, DRV8461SPWP, TSC2007xYZG.
- Volts and amperes: AZ1084, L79L08, L79L12, LD3985M29R, TPS76329, NCP163BFCT180, TC2185-3.0, TEC2-1215WI, CRE1S0515SC, NMA1515, NXE2S1212MC and 1215MC, TMLM04253, IR2112S, ACS770 for 150 and 200 A, 2N7000 (200 V), 2N2219 (50 V), MB6S (1000 V), B700C2300, JFETs with milliohms instead of ohms (BSR56 to 58, MMBF4391 to 4393, MMBFJ111 to 113). Bridges say the volts of the mains there, ours the peak they stand.
- Size of the memory: PIC16F874A, 877A, 886, 677, 1509, 1513, 1518, 15323, 1786, PIC18F2450, 4450, 4480, PIC10F222, PIC12CE673 and 674, PIC32MX575, ATSAME70J19A and J20A, ATSAME53J19 and J20, ATSAML21J17B and J18B, MC9S08AW16.
- BF244 and BF245 are JFETs; KiCad says only FET. DS1621 talks by two wires, not by one. MAN3440A, MAN3640A, MAN3840A and MAN74A have a common cathode. 23 parts had a number in their reference (`U6`).
- LD1117V is the one with a voltage that is set: its pin 1 is ADJ, not GND.

## Found on the way
- `ki_locked` says that the parts in one case are not alike. Ours have it where KiCad's have it, though KiCad is not even in this: a 74LS00 has it, a 74LVC2G00 not. The test compares it since the logic chips came; 250 of ours lacked it before.
- KiCad draws the output of a 74LS51 without the circle, though it inverts, and that of a 74LVC1GU04DRL with one of its own. Ours have the circle as part of the drawing, as the pins have to stay.
- The switches of 74LVC1G3157, 74LVC2G53 and 74CBTLV3257 are drawn as they stand with the select pin low.
- Jacks with transformers: how they are wired inside and which way round their lights are is as KiCad shows it. Nobody compared it with the data sheets yet.
- KiCad's `BAV99` and `BAV99S` have the names of two pins changed over; ours follow the data sheet of Nexperia.
- `SW_MEC_5G_LED`: the names of its pins contradict its drawing in KiCad. The sheet has the button between 1 and 4 and the light between 2 (−) and 3 (+).
- `CLS6B-FKW` and its two relatives: KiCad calls the cathode of the green light `KR`, as that of the red one.
- Data sheets of TI, ST, Microchip, Espressif, Analog Devices, Infineon and onsemi are not read by programs, as these makers forbid it. A part that several make takes the figures of another maker; others have none, and say so by lacking the field.
