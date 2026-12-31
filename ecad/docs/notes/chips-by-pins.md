# Drivers, lines, amplifiers and sensors by their pins

Goal: any chip does its work on the running board, not only those with a program. Chips that only move levels or make a voltage in proportion are lines in tables, read by their pin names. See [board-simulation](board-simulation.md) and, for chips that speak by I²C and SPI, [devices](devices.md).

## State
- `cargo run --release -p ecad-bench --example known [LIBRARY]` counts how many chips of KiCad's library have a model (`all`: also those of our own): 9,743 of 20,072. With a library it lists those that don't. Regulators 3,232, by tables 1,994, logic 1,580, power modules 1,407, amplifiers and comparators 531, chips on buses 517, with programs 362.
- `crates/bench/src/live/wired.txt`: what moves levels. Drivers of motors and coils, RS-232, RS-485, CAN, LVDS, isolators, optocouplers, level converters, analog switches. `gains.txt`: what gives a voltage or current by a formula. Current meters and sensors, instrumentation amplifiers, thermometers, magnetometers, pressure sensors, reset chips. The heads of both files explain their words. `wired.rs` reads both, `formula.rs` the formulas, `build.rs` puts them into the circuit (`wire`, `formulas`).
- `crates/bench/src/triangle.rs`: operational amplifiers and comparators by the names of their pins, so also those that no table knows. `crates/roles/src/amps.txt` has the speed and limits of about 170 types; others get usual ones, and that is said.
- `live/logic.txt` with `live/rule.rs` (its formulas are `crates/spice/src/rule.rs`, which circuits use, too): logic chips, also as formulas over the numbers of their pins (`rule`), for all that is more than gates and counters.
- `Acts::Shot` in `live/ports.rs`: makers of single pulses (74LVC1G123, 74HC4538), their time by the resistor and the capacitor at their pins.
- `regulators.txt` has about 600 families more, `crates/roles/src/volts.txt` how their names tell the voltage.
- Pin names that a board doesn't have: from the schematic beside it, also one of KiCad 5 or older (`drawn_beside`), then `legs.txt` (name, number of pins, their names), then the symbol of KiCad's library.
- `references.txt`: references of two and three pins, also the TL431.
- `relays.txt` and `relay.rs`: which numbers are the coil and the contacts, what the coil takes, and whether the relay stays (one coil that turns, or two). The voltage comes from the name (`SRD-12VDC`, `JQC-3FF-005`, `RT314012`), else from the net at the coil, and then it is called a guess.

## How many chips do their work on real boards
Counted on 100 open boards of other people from GitLab, 31 December 2026: `cargo run --release -p ecad-bench --example marks -- [--each] LIST` takes a list of board files and says for each chip how near it is.

| | before | after |
| --- | --- | --- |
| Boards that could be counted | 99 | 100 |
| What was taken for a chip | 1,156 | 959 |
| Runs its program | 15 | 15 |
| Figures compared with a data sheet | 0 | 43 |
| Typical figures, not compared | 258 | 356 |
| Simplified | 167 | 256 |
| Guessed | 29 | 34 |
| Does nothing but take its current | 687 | 255 |
| **Does its work** (the first four) | **38.1 %** | **69.9 %** |

- Part of that is only better counting: 219 of the 1,156 were no chips (filters, connectors, relays, vias, a stencil without nets). Of the 937 that both counts have, 47.0 % did their work before and 71.2 % do now.
- KiCad's library, with `known all`: 7,205 of 20,072 before, 9,743 after. That many have a model, no more is said by it.
- What the names of 1,049 fixed regulators tell (`volts`): 573 right, 52 wrong, 424 silent before; 1,020 right, 3 silent after, and 26 where KiCad's own words don't fit the name.
- Still nothing: about 35 processors and FPGAs that we can't run, 50 chips for radio, memories with parallel lines, oscillators (each edge would be simulated), Ethernet, USB bridges, digital potentiometers.
- **Data sheets:** 18 families were compared, all with sheets of onsemi, and `checked.txt` and `facts.txt` name the sheet, its revision and the pages. Two were wrong until then: the MOCD223M is a pair of Darlington couplers and no trigger, and 74LVC outputs were stronger than they are. Most other new chips are by TI, Analog Devices, ST and Microchip, who don't let programs read their sheets. Their figures and registers are from memory: the app marks them as typical and not compared, never as checked. A person who drops in the PDF can have them compared.

## Principles
- An entry is found by the longest start of a name that fits, and it only counts if its pins are found. `NAME$` doesn't go on with a digit (`LM35$` is not the LM358).
- `by` reads a figure from the end of a name (the gain of an INA180A2). If the name hides it, the usual one is taken and the mark says that it is a guess. With `must by` the chip isn't taken then. Two letters such as `HO` always need `must by`: a "Horizontal" power jack was once a current sensor.
- What a sensor feels is a slider (`feel`).
- The path of a current sensor is a resistor of the board (`Fit::meters`, added in `stand.rs`), so the supply behind it is the same supply. Without that, someone was thought to plug in another one there.
- Drivers lose voltage as in their data sheets: a bipolar L298 2.1 V at 0.8 A, a DRV8833 0.35 V.
- What KiCad's symbols or data sheets don't say isn't made up silently: `lacks` tells it.

- All figures here are typical ones from memory until somebody compares them. `crates/bench/src/checked.txt` lists the chips that were compared, with whose sheet. Only those are `Likeness::Sheet`; the rest are `Typical`, which the window, `ecad live` and `ecad simulate` call values that nobody has checked. Add a line only after comparing each figure that the model uses.

## How it is checked
- `crates/bench/tests/wired.rs`, `gains.rs`, `relays.rs`: small boards against figures of the data sheets, such as the gain of an INA180 by its name, 1 % for an LT6106, 10 mV for an AD8221, 5 mV for an ACS712, the 200 ms of a MAX809, 2.0 V between the lines of CAN.
- Compared with a sheet so far: what `checked.txt` and the top of `facts.txt` list, and the efficiency of the NCP1597A. The pins of the relays were compared with the drawing of each symbol. Unsure: an L9110 with both inputs high.
- A whole board, made with `ecad make` from a schematic and run with a program: L298N with a load, ACS712, LM35 behind an MCP6001, LM4040 as reference, MAX811 at the reset, PC817, ULN2003A with a relay, MAX485, A1101. The program reads 25.0 °C for 25 and 59.8 for 60, and 0.41 A through 22 Ω at 90 % of 12 V less the loss of the L298. It runs 1.25 times faster than real time.

## Known gaps
- Few of these yet: chips for batteries, character displays, audio amplifiers, light sensors, USB to serial.
- 74LVC of all makers have the outputs and thresholds of onsemi's NL27WZ17. The ways of a 74HC4051 have 60 Ω at any supply; at 3 V its sheet shows 60 to 130 Ω.
- Relays have no kick of the coil and contacts that don't bounce. The filter pin of an ACS712 does nothing.
- 3.3 V at an input that asks for more is only told by not working.

## Ready power modules
- `module.rs`: isolated DC/DC modules and those for the mains, 1,407 of the 1,416 in KiCad. Voltages, current and power come from the description that KiCad writes into the board, or else from the name (`B0505S-1W`, `HLK-PM03`), which is then marked as a guess. Traco counts its voltages (`-2411` is 5 V), so its names alone tell nothing.
- Usual for their size, not from sheets: efficiency 74 to 90 %, a quarter of the loss without a load, coming up in 2 to 30 ms, a limit of 1.5 times the current. Those without regulation make a tenth more without a load and follow their input.
- What is isolated has its own ground, mostly without a name. `View::is_low` knows it, and it is joined to ground for the calculation, where no current flows. Pins that turn a module on or trim it are not followed.
- The mains are 230 V that stay, as an average: power is right, but the real current is higher (its peaks aren't shown). `--supply` or the field in the window makes it 120 V.
- `mains_note` warns when other copper is nearer than 5 mm to nets at the mains (IEC 62368-1, 250 V). `ecad_bench::sides` gives the pads on both sides of the isolation of a module or relay.

## Next
One model for each kind of chip, filled from its data sheet: amplifiers, resets, drivers, switches, converters and logic still use the tables here.
Then seven-segment digits; the libraries above, the largest first.

## Figures from data sheets
- The part library writes the figures, `crates/library/data/facts.txt` (see [part-library](part-library.md)); `crates/bench/src/figures.rs` decides what a kind of chip does with them. No figure goes into the tables here by hand where a sheet gives it. Only sheets that programs may read, or that a person drops in.
- A part on a board can carry its own figures in a field `Figures`, in the form of such a line. They count before those of the library.
- Regulators are done: drop by current, limit, start, undervoltage, enable with its hysteresis, own current, losses of the switches. `untold` names what a sheet doesn't say and usual values stand in for; the chip is then marked as typical.
- How long a switch takes to turn is in no sheet. `TURNS` is fitted to one chip, the NCP1597A: its efficiency at 1 A and 2 A and three voltages comes out within 2.5 points. Other chips can be further off.
