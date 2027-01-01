# Boards from a list

State: 1 January 2027. `ecad_blocks::list` (crate `blocks`, folder `list`); window *New board from a list* (`crates/app/src/listed.rs`,
menu *File*, and a button on the first page); command `ecad new FOLDER/NAME --with "ESP32, battery, two buttons" [--make] [--cell MAH]
[--no-program]`, `ecad new --blocks` tells what there is. No language model: words are looked up in `choices.rs`.

**How it goes**
1. `read` takes the words apart into counts. Numbers and words for them, names in any order, a hint for what it doesn't know.
2. `complete` adds what has to be there (a processor, USB-C, the power input for motors) and says so.
3. `Planner::plan` gives each net a pin of the processor (`brain.rs`), by what the pin can do: analog, pulled at the start, held by
   the flash. If there are too few, it names the processor that has enough.
4. `draw` puts one sheet for each block on the first page and joins them by names of nets. `plate.rs` draws the blocks of `things.rs`,
   supplies come from the [designer](supplies.md).
5. `program` writes `main.py` for MicroPython. It tries all that is on the board, and `ecad live` runs it beside the board.
6. `ecad_finish::create_from` makes the project; the rest is the usual way ([whole-boards](whole-boards.md)).

**Where the blocks come from**

| Block | Source |
| --- | --- |
| ESP32-C3, C6, S3 | Espressif, hardware design guidelines and schematic checklists |
| RP2040 with its flash and crystal | Raspberry Pi, Hardware design with RP2040, pages 7 to 11 |
| Charger | Top Power TP4056X data sheet, pages 2 to 9 |
| Battery or cable, whichever is there | Adafruit HUZZAH32 Feather, its published circuit; onsemi NTR4101P Rev. 13, MBR1020VL Rev. 2 |
| Temperature, air pressure | Sensirion SHT4x V7.3; Bosch BME280 rev. 1.6, pages 38 and 39 |
| Colour lamps | Worldsemi WS2812B-V5; onsemi MC74VHC1GT125 Rev. 15 lifts the signal |
| Buzzer | Murata PKMCS0909E4000-R1, pages 1 and 10 |
| Switched outputs | onsemi NTR4170N Rev. 1 |
| USB-C | ST AN5225, table 6 |
| Buttons, knob, dial, lamps, light | common circuits: a contact, a divider, a filter of 10k and 10nF |

**Twenty mixes** (`crates/cli/tests/listed.rs` has them, from `ESP32-C3, temperature` to one with everything), on 4 cores:

| Mix | Parts | Tracks, vias | Seconds |
| --- | --- | --- | --- |
| ESP32, USB-C, battery with charger, temperature, small display, two buttons | 53 | 333, 57 | 80 |
| ESP32-C3, temperature | 30 | 184, 30 | 24 |
| ESP32-C6, battery, air pressure, display, 3 buttons, holes | 59 | 368, 86 | 83 |
| ESP32-S3, display, dial, 8 pixels, buzzer, qwiic | 60 | 431, 88 | 90 |
| RP2040, 4 buttons, 4 leds, free pins | 51 | 505, 109 | 99 |
| RP2040, battery, knob, display, buzzer | 65 | 495, 100 | 108 |
| ESP32-S3, 12 V, 4 fans, 2 buttons, display, holes | 71 | 347, 80 | 133 |
| ESP32-C6, power input, battery, light, 16 pixels | 98 | 479, 113 | 226 |
| RP2040, 3 servos, 4 buttons, holes | 74 | 503, 121 | 105 |
| ESP32, microSD, temperature, air pressure, battery | 59 | 491, 85 | 145 |
| ESP32-C3, 2 motors, temperature, button | 57 | 318, 66 | 108 |
| RP2040, sd card, dial, display, 2 lamps, battery | 79 | 652, 122 | 209 |
| ESP32-S3, battery, 6 buttons, 8 pixels, display, buzzer, free pins | 84 | 541, 107 | 166 |
| ESP32-C6, light, knob, lamp, qwiic | 36 | 249, 57 | 44 |
| RP2040, 24 v input, 4 valves, temperature | 78 | 562, 125 | 191 |
| ESP32-C3, battery, buzzer, button, lamp | 49 | 247, 47 | 56 |
| ESP32-S3, power input, battery, servo, light, knob, dial, sd card | 80 | 526, 102 | 127 |
| RP2040, 16 pixels, light, button, holes | 98 | 518, 121 | 122 |
| ESP32-C6, 6 lamps, 2 buttons, free pins, holes | 44 | 281, 71 | 38 |
| nearly everything at once, with 12 V, battery and six buttons | 138 | 940, 217 | 425 |

- **All 20** in the last round, 1 January 2027: no error in KiCad 11, nothing open, no error and no
  electrical mistake in our own checks, 8 files for the factory each. All on two layers. Half of them take less than 110 s; other
  work ran on the computer at the same time. KiCad has warnings: the footprints are not in its table of libraries (all boards), 10
  places of print at an edge or on copper, 3 ends of tracks, 2 slivers of copper.
- **All 20 start** in the simulation with their own `main.py` on the real MicroPython 1.29 (`ecad live`): it reads the sensors, draws on the
  display, and sees each button, knob and dial that is used. With a battery, the ten boards whose cable is pulled go on without a new start.
- **What failed before that**, 6 of 20, each repaired: 5 V for colour lamps from a battery had two sources for the electrical check, so there
  were no files; the ground pin of the temperature sensor hung on one spoke of copper (now pads of chips may be joined whole,
  `crates/finish/src/spokes.rs`, seen only after the autorouter changed); the program for a servo stopped at its first line; the knob turned
  the wrong way round on four. Before the first round of boards also: footprint of the USB connector, two pins of the buzzer, one of the BME280.
- The simulation itself stopped on 2 of 20 when a wait ended less than its shortest step away (`ecad_sim::NEAR`), and didn't know light
  sensors, dials that turn, and the level shifter.

**Traps**
- The VOUT pins of SGM66051 and SGM6603 are plain outputs in our library, not outputs of power. Beside them stands no sign for a source,
  and 5 V for colour lamps from a battery go over a link of 0 ohm, which has the sign.
- GCT USB4105 in KiCad's library: pads 0.194 mm from its own pegs. So the connector is HRO TYPE-C-31-M-12.
- `PWM(..., duty_ns=...)` fails in MicroPython 1.29 for the ESP32 ("PWM is inactive"). The program uses `duty_u16`.
- A dial read every few milliseconds loses steps while the display is drawn. The program counts it by an interrupt.
- A word such as `%RH` in a text of the library looked like KiCad's old `%R`. `crates/board/src/read.rs` leaves texts of fields alone.

**Left out or weak**
- Nothing was built or measured by us. Nobody who never drew a board has tried it. The five minutes of the task are a count: three clicks and the
  time of the computer, which is below five minutes for 19 of 20 and seven for the largest.
- No order numbers in the list of parts.
- All capacitors at 5 V of the cable are together more than the 10 uF that USB allows at plugging in. The 0.47 ohm in front
  lowers the jump.
- The charger doesn't feel how warm the battery is, and a battery the wrong way round is not stopped while a cable is in.
- 5 V give at most 2.8 A: at most 3 servos. Colour lamps from a battery stop at 16.
- RP2040 with Wi-Fi is refused and an ESP32 offered. A motion sensor is missing: no source that we may read fitted.
