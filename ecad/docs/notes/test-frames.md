# A frame to print that tests boards

Crate `ecad-jig`, command `ecad frame`, button **Make a test frame** on the page Test points (`crates/app/src/probes.rs`).
No frame was printed or wired yet. All numbers below are from calculation and simulation.

- `whole.rs`: `make` does all from a board to the folder (`BUILD.md`, four STL, `frame.step`, `wires.csv`, `wires.svg`, `tester.uf2`).
- `frame.rs`: where the needles stand, the plate, base, lid and gauge. `bumps.rs`: what sticks out of the board on each side. Heights count from the lower side of the pressed board.
- `stack.rs`: each part is a pile of slabs with one area each, and the skin is made from that. So it is closed by construction, and `hangs` says what a printer could not lay down.
  Areas in a pile are nested or 50 µm apart, as the writer for STEP needs it.
- `tester.rs`: dividers, channels, ranges, table, wiring list, what is found. `judge.rs`: the layout of the table and the rule for good or bad, **the same file for the Pico and for us**.
- `firmware/`: the program of the Pico, a build of its own (`no_std`). It never changes for a board: the table lies in flash at 0x40000, and the UF2 holds both.

## Building the program of the Pico
```sh
cd crates/jig/firmware && cargo build --release     # needs the target thumbv6m-none-eabi
rust-objcopy -O binary target/thumbv6m-none-eabi/release/test-frame ../data/tester.bin
```
`rust-objcopy` comes with the toolchain and may want its `lib` folder in `LD_LIBRARY_PATH`. A change of `judge.rs` needs a new `tester.bin`; the test
`the_real_program_says_good_or_bad` runs it in our simulated RP2040 and notices an old one. New packages go into `data/LICENSE.md`.

## How it measures
- Each net has 100 kΩ to one input of a CD74HC4067, all outputs of those to one pin of the Pico. One resistor to ground for all nets of a frame, by its highest voltage: 100 kΩ up to 6.6 V,
  33 kΩ to 13 V, 12 kΩ to 30 V, 5.6 kΩ to 60 V. With voltages below zero a second one to 3.3 V. More than 60 V and boards for the mains are refused.
- Channel 0 is a reference of 2.5 V and channel 1 ground, so the Pico's own supply doesn't count. Without the reference it says so and tests nothing.
- Before the power comes, a little current goes into the supplies through a diode. Zero volts mean a short, and the board gets no power. Then 60 ms with power: if the supply falls below half, it is switched off.
- Ranges are those of `ecad broken` (parts with their tolerances, `Trials::good`), **with the load of the dividers**, widened by 2.5 % and 4 mV at the pin. Nets that nothing holds still are told and not judged.
- 31 rounds over all channels, and the one in the middle counts.

## Numbers (2027-01-01)
Five demo boards (50 x 36 mm and alike), each with new spots from `ecad probes --write`:

| Board | Needles | Nets | Faults that change something | Found |
| --- | --- | --- | --- | --- |
| weather station | 28 | 23 of 23 | 50 | 27 |
| ATmega board | 30 | 25 of 26 | 46 | 33 |
| motors | 28 | 23 of 23 | 38 | 23 |
| colour display | 26 | 21 of 21 | 37 | 26 |
| sensors | 44 | 40 of 40 | 84 | 54 |

- All 344 faults of `ecad broken` on these boards also went through the real program in the simulated Pico (example `faults`). It said the same as `Tester::sees` each time.
- **So 163 of 255, 64 %.** Missed are: a chip that is dead while nothing else changes, clocks, lamps that stay dark, a capacitor the wrong way round, and values that leave all voltages at rest as they are.
  `BUILD.md` lists them for each board. Measuring while the program runs would find most of those.
- All 20 printed parts are closed, one piece, without overhangs, and 0.2 mm or more away from all parts of the board. The middle of each hole is exactly on its spot.
- **The needle itself may be 0.25 mm off:** 0.1 mm by the hole and 0.15 mm by the board in its rim, less with pins in two holes. Spots are 0.9 mm wide or more, so it still lands on them. The printer adds its own error.
- Time: 1 to 7 s for a board.

## Traps
- Parts without a 3D model have a guessed height. The frame says which.
- Solder pins are as long as in the 3D model. Real ones differ, so `BUILD.md` says to cut them alike.
- The divider for voltages below zero is only approximately a load to ground in the simulation.
- The simulated faults know nothing of the program of a chip. `--programmed` tells its pins instead of judging them. Best is to test before the program is in.
- Our simulated Pico had two mistakes that this found: what the ROM copied into the memory of the USB port was lost, and the computer at the other end asked again at once after giving an address. Programs in Rust had no USB then.

## Where the sizes are from
Read on 2026-12-31.
- Needles P50, P75 and P100, and holes for printing: dev.to/open-madscience/pogo-pins-scad-1lgh
- Holes, ways and forces of test needles and sleeves: the data sheets of Everett Charles for 50, 75 and 100 mil at mouser.com, and of POGO-1 at farnell.com (704643)
- CD74HC4067, 2 to 6 V and 70 Ω: ti.com/product/CD74HC4067
Cheap needles differ from maker to maker, so the guide says to try one sleeve first, and `--wider` changes the holes.

## Not done
- Nobody has printed one. Strength of the lid and bending of large boards are not calculated, the lid only has fingers near the needles.
- Needles on both sides, several boards at once, serial lines to put the program in, and measuring while it runs.
- Two nets that are shorted to each other are seen only if that changes a voltage.
