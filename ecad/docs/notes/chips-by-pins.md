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
| Runs its program | 15 | 21 |
| Figures compared with a data sheet | 0 | 43 |
| Typical figures, compared in part or not at all | 258 | 389 |
| Simplified | 167 | 227 |
| Guessed | 29 | 30 |
| Does nothing but take its current | 687 | 249 |
| **Does its work** (the first four) | **38.1 %** | **70.9 %** |

- Part of that is only better counting: 219 of the 1,156 were no chips (filters, connectors, relays, vias, a stencil without nets). Of the 937 that both counts have, 47.0 % did their work before and 71.2 % after the first round of new models.
- KiCad's library, with `known all`: 7,205 of 20,072 before, 9,743 after. That many have a model, no more is said by it.
- What the names of 1,049 fixed regulators tell (`volts`): 573 right, 52 wrong, 424 silent before; 1,020 right, 3 silent after, and 26 where KiCad's own words don't fit the name.
- Still nothing: about 35 processors and FPGAs that we can't run, 50 chips for radio, memories with parallel lines, oscillators (each edge would be simulated), Ethernet, USB bridges, digital potentiometers.
- What they were compared with stands in the next part.

## What they were compared with
Task of 31 December 2026: chips from memory against something real, the most used first. 190 lines in `checked.txt`, most for a whole family: 21 against whole or nearly whole sheets of onsemi, 88 against drivers of Linux 7.4 or Arduino libraries (registers, addresses, commands, values after switch-on), the rest against the figures on the product pages of the shop LCSC, which copies them from the sheets, or the symbols of KiCad.

| | compared | were wrong |
| --- | --- | --- |
| Families whose registers or commands were compared | 88 | 24 |
| Chips and families whose volts, amperes and times were compared | 84 | 24 |

- **More than one in four was wrong**, so what isn't compared yet will have as many mistakes. Of the 710 chips on the 100 boards that do something, 50 were compared with a sheet, 420 in part with something else, and 240 with nothing.
- The worst: an LTC2991 taken for an LTC2990; a TMP75B with the resolution of a TMP75; clocks that didn't say that their time was lost; W25X, MX25U, AT25DF and other flash with wrong numbers; HDC1000 and SH1107 taken for their younger brothers; TS5A23157 with 1 Ω instead of 10; ADuM1201A with 12 ns instead of 50; SN74LV1T and LV4T, whose inputs are made for a lower level, with a limit at half the supply; 74AUP that did nothing below 1.4 V; optocouplers several times too fast at 100 Ω; the AH1902 at 3 mT instead of 4.8.
- Sources that may be read by programs: onsemi one by one with 10 s between two, kernel.org, downloads.arduino.cc, product pages of LCSC slowly and one by one (not the PDFs of TI, ADI, ST, Nexperia, Microchip and others there, whose makers forbid it). SPICE and IBIS models that may be used cover none of the frequent chips. Facts only were taken, no code.
- LCSC is a copy: it often doesn't say whether a figure is typical or the most. It never makes a chip count as compared with its sheet.
- The 75 that stand most often on the 100 boards. "In part" means that `checked.txt` also says what is open. Of the first 60 there are 53 compared, of all 75 there are 68. The other seven have no source that a program may read: LT6600-2.5, G3VM-61VR, MAX15053, DIO7527, LTC6241, MP8904 and MPM3840. Whoever has their PDFs can drop them in:

| Chip | On the boards | Compared with | |
| --- | --- | --- | --- |
| LTV-817S | 25 | LCSC C62715 | in part |
| TS321AILT | 17 | LCSC C38380 | in part |
| SN74LVC1G14DCK | 12 | LCSC C7835, onsemi NC7SZ14/D, Rev. 7, August 2024, its twin | in part |
| 74HC4051 | 10 | onsemi MC74HC4051A/D, Rev. 17, July 2026 | whole |
| LT3045xMSE | 10 | LCSC C514420 | in part |
| TLV62569DRL | 10 | LCSC C141836 | in part |
| LT1012ACS8 | 8 | LCSC C661954 | in part |
| LT1360CS8 | 8 | LCSC C663509 | in part |
| LT6600CS8-2.5 | 8 | **not checked** |  |
| LTC2054HVCS5 | 8 | LCSC C580502 | in part |
| LTC6655BHMS8-1.25 | 8 | LCSC C107984 | in part |
| TL072 | 7 | LCSC C67473 | in part |
| TPS7A4700 | 7 | LCSC C114839 | in part |
| G3VM-61VR | 6 | **not checked** |  |
| NL27WZ17DFT2G | 6 | onsemi NL27WZ17/D, Rev. 16, August 2023 | whole |
| PCF8575DWR | 6 | Linux `drivers/gpio/gpio-pcf857x.c` | in part |
| SN74ABT541BDW | 6 | LCSC C131956 | in part |
| 74LVC594ABQ | 5 | LCSC C458228 (74LVC595A), onsemi MC74HC595A/D, Rev. 27, February 2025, for the pins | in part |
| LMP7732 | 5 | LCSC C202252, the LMP7731, which is one of its two halves | in part |
| MAX15053 | 5 | **not checked** |  |
| SN74LVC165ABQB | 5 | onsemi MC74HC165A/D, Rev. 13, April 2025 | in part |
| SN74LVC1T45 | 5 | LCSC C7843 | in part |
| 74AUP2G14 | 4 | LCSC C546083 | in part |
| 74LVC1G17DBVR | 4 | LCSC C426705 | in part |
| ADS1115 | 4 | Linux `drivers/iio/adc/ti-ads1015.c` | in part |
| DIO7527AST6 | 4 | **not checked** |  |
| FXLA108BQX | 4 | onsemi FXLA108/D, Rev. 2, July 2022 | whole |
| LTC6241HVCS8 | 4 | **not checked** |  |
| MCP9808T-E_MS | 4 | Linux `drivers/hwmon/jc42.c` | in part |
| MP8904DD | 4 | **not checked** |  |
| NCP161ASN330T1G | 4 | onsemi NCP161/D, Rev. 20, May 2024 | whole |
| SI8621AB-B-IS | 4 | LCSC C461874 | in part |
| SN74AVC2T245RSWR | 4 | LCSC C128418 | in part |
| SN74LV1T125DCKR | 4 | LCSC C473338 | in part |
| SN74LV4T125PWR | 4 | LCSC C90755 | in part |
| SN74LVC1G123DCT | 4 | KiCad 11, 74xGxx:74LVC1G123 | in part |
| TCAN337GD | 4 | LCSC C191004 | in part |
| TLC555QDR | 4 | LCSC C6986 | in part |
| UCC27517ADBV | 4 | LCSC C2653784 | in part |
| 74AHC1G04GW | 3 | LCSC C7465, onsemi MC74VHC1G04/D, Rev. 25, January 2026, its twin | in part |
| AH1902 | 3 | LCSC C239188 | in part |
| ISO1641BDR | 3 | LCSC C5216235 | in part |
| L6498D | 3 | LCSC C2970059 | in part |
| L7980A | 3 | LCSC C222241 | in part |
| LD39100PUxxR | 3 | LCSC C155664 | in part |
| LM334Z | 3 | LCSC C36892 | in part |
| LM358 | 3 | onsemi LM358/D, Rev. 36, September 2024 | whole |
| LT3040EDD | 3 | LCSC C666555 | in part |
| MC100EPT21DR2G | 3 | onsemi MC100EPT21/D, Rev. 23, June 2024 | whole |
| MCP23017 | 3 | Linux `drivers/pinctrl/pinctrl-mcp23s08.c` | in part |
| MPM3840GQV-Z | 3 | **not checked** |  |
| NB4L52MNG | 3 | onsemi NB4L52/D, Rev. 4, January 2024 | in part |
| NC7WZ07P6X | 3 | onsemi NC7WZ07/D, Rev. 7, August 2024 | whole |
| OPA192IDBV | 3 | LCSC C110074 | in part |
| OPA2192IDGK | 3 | LCSC C110074 | in part |
| Pololu_Breakout_A4988 | 3 | LCSC C38437 | in part |
| RS2228 | 3 | LCSC C783420 | in part |
| SN74AXC8T245PWR | 3 | LCSC C882718 | in part |
| TCA9535DBT | 3 | Linux `drivers/gpio/gpio-pca953x.c` | in part |
| TCN75A | 3 | Linux `drivers/hwmon/lm75.c` | in part |
| TLV2254AIDR | 3 | LCSC C353016, the TLV2252, which has two of its four | in part |
| TMP421 | 3 | Linux `drivers/hwmon/tmp421.c` | in part |
| TPS54531 | 3 | LCSC C50605 | in part |
| TPS62913 | 3 | LCSC C5189914 | in part |
| TPS7A4901DGNT | 3 | LCSC C16430 | in part |
| TS3A27518E-Q1 | 3 | LCSC C443721 | in part |
| ULN2803 | 3 | LCSC C9683 | in part |
| 7445 | 2 | KiCad 11, 74xx_IEEE:7445 | in part |
| 74AHC1G09GV | 2 | onsemi MC74VHC1G09/D, Rev. 26, December 2026, its twin | in part |
| 74AHC1G14SE-7 | 2 | onsemi MC74VHC1G14/D, Rev. 30, January 2026, its twin | in part |
| 74AHCT541 | 2 | LCSC C50989 | in part |
| 74HC08 | 2 | onsemi MC74HC08A/D, Rev. 17, September 2026 | in part |
| 93LCxxBxxOT | 2 | Linux `drivers/nvmem/eeprom_93xx46.c` | in part |
| ADA4817-1 | 2 | LCSC C208248 | in part |
| ADA4932-1 | 2 | LCSC C206666 | in part |

## Principles
- An entry is found by the longest start of a name that fits, and it only counts if its pins are found. `NAME$` doesn't go on with a digit (`LM35$` is not the LM358).
- `like NAME` in `wired.txt` and `gains.txt` takes over the lines of another entry; what follows takes the place of the lines with the same first word. For a chip that is stronger or slower than its family.
- `by` reads a figure from the end of a name (the gain of an INA180A2). If the name hides it, the usual one is taken and the mark says that it is a guess. With `must by` the chip isn't taken then. Two letters such as `HO` always need `must by`: a "Horizontal" power jack was once a current sensor.
- What a sensor feels is a slider (`feel`).
- The path of a current sensor is a resistor of the board (`Fit::meters`, added in `stand.rs`), so the supply behind it is the same supply. Without that, someone was thought to plug in another one there.
- Drivers lose voltage as in their data sheets: a bipolar L298 2.1 V at 0.8 A, a DRV8833 0.35 V.
- What KiCad's symbols or data sheets don't say isn't made up silently: `lacks` tells it.

- All figures here are typical ones from memory until somebody compares them. `crates/bench/src/checked.txt` says for each chip with what it was compared, what of it, and in a fourth place what wasn't. Without a fourth place it is `Likeness::Sheet`: add such a line only after comparing each figure that the model uses with its sheet. With one it stays `Typical`, and `Mark::partly` tells the window and `ecad live` both halves. A chip without a line is called not checked. The longest name counts, `*` goes on with anything.

## How it is checked
- `crates/bench/tests/wired.rs`, `gains.rs`, `relays.rs`: small boards against figures of the data sheets, such as the gain of an INA180 by its name, 1 % for an LT6106, 10 mV for an AD8221, 5 mV for an ACS712, the 200 ms of a MAX809, 2.0 V between the lines of CAN.
- Compared so far: what `checked.txt` and the top of `facts.txt` list, and the efficiency of the NCP1597A. The pins of the relays were compared with the drawing of each symbol. Unsure: an L9110 with both inputs high.
- A whole board, made with `ecad make` from a schematic and run with a program: L298N with a load, ACS712, LM35 behind an MCP6001, LM4040 as reference, MAX811 at the reset, PC817, ULN2003A with a relay, MAX485, A1101. The program reads 25.0 °C for 25 and 59.8 for 60, and 0.41 A through 22 Ω at 90 % of 12 V less the loss of the L298. It runs 1.25 times faster than real time.

## Known gaps
- Few of these yet: chips for batteries, character displays, audio amplifiers, light sensors, USB to serial.
- 74LVC of all makers have the outputs of onsemi's NL27WZ17 and thresholds between that and the NC7SZ14; 74AHC with hysteresis those of the MC74VHC1G14. A 74ABT pulls up as a bipolar one does, from memory. The outputs of an NB4L52 go from the ground to the supply, by its sheet they stay 1 and 1.8 V below it. The ways of a 74HC4051 have 60 Ω at any supply; at 3 V its sheet shows 60 to 130 Ω.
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
