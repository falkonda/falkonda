# Models of chip makers

SPICE models as makers give them out, unchanged, in the dialects of PSpice and LTspice. The files themselves are not in
this repository: each maker gives out its own, under its own terms.

## How it was tried, 31 December 2026

69 circuits around 69 models. `crates/sim/examples/makers.txt` has the circuits, and names the files. The same netlist runs
here and in ngspice 42. "Difference" is the largest one of any saved signal at any time or frequency, by its own range.

```sh
cargo run --release -p ecad-sim --example against_ngspice -- --makers FOLDER [WORD]
```

| Kind | Tried | Run here | Run in ngspice | Within 0.1 % | 1 % | 5 % | Furthest |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Amplifiers (Apex 15, MicroSim 2, FUNET 1) | 18 | 18 | 17 | 15 | 17 | 17 | 0.26 % |
| Pulse amplifiers and bridges (Apex) | 8 | 8 | 7 | 1 | 3 | 6 | 5.2 % |
| References (Apex) | 4 | 4 | 4 | 4 | 4 | 4 | 0.001 % |
| Audio chips (THAT) | 15 | 15 | 15 | 15 | 15 | 15 | 0.08 % |
| Transistors (MicroSim 5, FUNET 1) | 6 | 6 | 5 | 5 | 5 | 5 | 0.007 % |
| Diodes, thyristor, optocoupler (MicroSim) | 4 | 4 | 4 | 4 | 4 | 4 | 0.03 % |
| Comparators (MicroSim, Georgia Tech) | 2 | 2 | 2 | 2 | 2 | 2 | under 0.001 % |
| Switched converters (Georgia Tech) | 2 | 2 | 2 | 2 | 2 | 2 | under 0.001 % |
| Digital chips (MicroSim) | 7 | 7 | 7 | | | | the same edges |
| Logic from switches (Georgia Tech) | 1 | 1 | 1 | 0 | 0 | 0 | 13 % |
| Core of a coil (MicroSim) | 1 | 1 | 0 | | | | |
| Controller SG3525A | 1 | 1 | 0 | | | | |
| **All** | **69** | **69** | **64** | **48** | **52** | **55** | |

- **Pulse amplifiers** switch in a few nanoseconds, at 5 ns a step. Most of the difference is one edge that comes a step earlier
  or later. With finer steps it shrinks: SA160 from 3.7 to 2.0 %.
- **SR latch**: 13 % beside ngspice, but 0.02 % beside a calculation by hand. There ngspice is the one that is off, by 0.9 %.
- **Order matters to ngspice**: with the sources behind the chip it finds another state at rest for the PA340 (supply current 7 % off, and it
  corrects itself over time). With the sources first, as in the list, both agree within 0.001 %.
- **Digital** parts have edges, not curves: the same ones in all 7, at most 47 ns apart (a 7414 on a slow ramp).
- **Only here**: IRF430 and the SG3525A (words of PSpice that ngspice doesn't know), the core K502T300_3C8 (PSpice's `CORE`), and
  the bridge MSA240 and the amplifier PA99, which ngspice reads and then finds no result for. The core was compared with the
  equations of Jiles and Atherton solved apart from it: within 0.2 %. The others are only known to run and to do what
  they should, not how exact they are.

Also compared, without a maker: BSIM3 (levels 7, 8 and 49), at rest within 2e-8, over time within 2.2e-5. ngspice's own ten
digital examples: six have all their edges, the others 99 % (458 of 462, 137 of 138, 468 of 476), 88 % (950 of 1080) and 75 %
(210 of 280, a circuit that oscillates by its own delays).

## What was not tried, and why

**The large makers are missing.** Their terms forbid downloads by programs or any use that isn't private, so no file of theirs was
touched, and nothing here says how many of them run: TI, Analog Devices with LTC and Maxim, ST, onsemi, Infineon with IR,
Nexperia, Diodes, Vishay, NXP, Microchip, Renesas, ROHM, Toshiba, Wolfspeed, MPS, Littelfuse, Nisshinbo, Shindengen, Semikron
Danfoss, Sanken, InterFET, Central. EPC, Würth, TDK, Bourns, Coilcraft, Kyocera AVX and Qorvo keep programs out of their pages.
Linear Systems, Polyfet, ALD and Diotec had no page with models that could be reached.
A person may download a model for their own design, and Falkonda reads that file. If one fails, the words of the error are what is needed.

Used: Apex Microtechnology, THAT Corporation, the evaluation library of MicroSim and files made with its tools (FUNET, free by
their README), the SG3525A of the project pspice-models on SourceForge, circuits of G. Rincón-Mora at Georgia Tech.

## What doesn't run, and what is said

| What | Words |
| --- | --- |
| A locked file (`$CDNENCSTART`, LTspice's encryption) | it is locked by its maker, so that only one program can read it |
| IBIS (`.ibs`) given to a whole part | it describes the pins of a chip for fast signals, not what the chip does. Parts of type IBIS do run: [chip-signal-models](chip-signal-models.md) |
| `FREQ`, `CHEBYSHEV` in a source | named, with what can be used instead |
| LTspice's cores (`Hc=`, `Br=`, `Bs=`) | named |
| VBIC, HICUM, BSIM4, PSP, EKV transistors | the level is named as not known |

## A maker's file for a part

- Window: *Assign SPICE model…* in the right click on a part, the button beside the plots (`Shift F11`), or drop the file on the plots
  (`crates/app/src/maker.rs`). Command: `ecad model SCHEMATIC U1 FILE`.
- `crates/simulate/src/give.rs`. The file is copied into `models/` beside the schematic with the files that it includes, and the
  fields are those of KiCad (`Sim.Library`, `Sim.Name`, `Sim.Pins`), so KiCad simulates the same.
- Pins are found by name, then by meaning (`role`): `IN+`, `non-inverting input` and `+IN` are one. Most makers number the nodes and say in a comment
  what they are. Five ways of writing are read (`labels`): steps with bars, a line of names above a line of numbers, `PINOUT ORDER`,
  a line of names right above the model, and a line for each node.
- A file often has helpers in it. First comes what no other model there is made of, then what is called like the file.
- Tried with all 167 files of Apex and THAT: the first model is the right one in each. 148 say in a comment what their pins are; in the
  others the pins have names. On a symbol of an amplifier with five pins, all five are found for 74 of the 76 amplifiers called PA…; the other two are buffers with four.
- A pin that the part doesn't have (compensation, trim) has to be left open by hand, `-=trim` in the command.
- Numbers that nobody explains count as those of the package only if all of them exist there. Else the pin stays open and a
  person has to choose: a wrong pin gives a result that looks right.
- A package with two or four equal units gets the model once for each (`Sim.Decomposition`), but only if the model has fewer pins.

## Usual models, for parts without one

By kind and by the names of the pins, never by a table of parts. Counted over KiCad's own symbols with the example `usual` of
`ecad-simulate`:

| Kind of part | Get a model | Before (31 December) |
| --- | --- | --- |
| Diodes, bridges | 749 of 977 | 451 and 214 |
| Bipolar, MOS and IGBT transistors | 991 of 1,001 | 776 |
| Several transistors in one package | 26 of 26 | 0 |
| LEDs | 30 of 64 | |
| Resistors, coils, batteries, switches (`Device`) | 218 of 537 | |
| Amplifiers | 432 of 436 | |
| Comparators | 54 of 61 | |
| Logic (`74xx`, `4xxx`) | 291 of 329 | 0 |
| Linear regulators | 1,525 of 1,639 | 408 |
| Switching regulators | 525 of 1,074 | 0 |
| Converter modules | 1,307 of 1,355 | 47 |
| References | 341 of 355 | 51 |
| All of KiCad's symbols, with the many that a circuit has no model for (plugs, processors) | 7,990 of 25,932 | |

Without one, and said so: charge pumps, buck-boost, flyback and controllers with outside switches.
Converters are averaged, but with the ripple that their coil and capacitors give.

### Transistors by their figures

Without figures an NPN or PNP is a common one, which has no capacitances and no limit to its speed. If the data sheet's `ft` and `cob`
(or `cre`) are known, from the field `Figures` of the symbol or by its number from `data/facts.txt` of `ecad-library`, `usual/fitted.rs`
makes a Gummel-Poon model out of them, with the gain, the volts when it is on, `cib` and `rbcc` where they are told. A generic symbol
with the number as its value is enough. No model of a maker is copied.

- Where a sheet tells only the least speed, 1.3 times that is taken; of a capacitance only the most, 0.8 of it. So is a typical one.
- Checked in our simulator as a sheet measures it: 17 transistors for radio within 7 % of the speed told, 42 rows of our library within
  12 %, all with a gain as told.
- A transmitter for FM with the MMBTH10: 115.7 MHz, with the model that Fairchild prints 116.1 MHz; its swing within 2 %.
- Not in it: the wires of the package, noise, the falling speed at high currents. At 1 GHz the 2SC3356 amplifies up to 3 dB more than
  its sheet says. Above some 500 MHz take the maker's file.
- Simulated boards (`ecad-bench`) don't use it: their steps are too long for radio.
