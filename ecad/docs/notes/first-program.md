# The first program of a board

Crate `ecad-starter`, command `ecad program`, tool "Generate code" (group Make, `crates/app/src/program.rs`). State 1 January 2027: done. Needed when
the schematic is finished and somebody wants to begin with the program, or to see whether the pins can do what the nets ask for.

- `brain.rs` says what the processor is and what each pin can do: STM32 from the functions in KiCad's symbols (the first ones have none there, so a table), the others from `ecad_helper`'s `mux`. `order()` makes a whole order number, as Arduino and embassy want one.
- `circuit.rs` and `plan.rs` read the schematic: what hangs on each pin (lamp, button, transistor, divider, colour lamps, line of a bus), its name from the net, the chips on the buses, what can't work (`Trouble`). A pin with a trouble is never written. Nothing is guessed silently: what nobody can tell is `Job::Free`, and its text says so.
- `address.rs`: the address on I²C from the datasheet's table in `parts.txt`, the address pins, the value (`ADS1115 0x49`), or a list of those that have only one.
- `parts.txt` (`known.rs`) says for about 160 sensors and displays how to start them, what to read and how to make numbers of it, in a small language (`formula.rs`) that becomes C++, Python and Rust. So a new part is a few lines there, and all three languages have it. `tried.rs` plays each against the model of the same chip in `ecad-bench`.
- `arduino.rs`, `python.rs`, `rust.rs`, `zephyr.rs` write. They say the same on the serial port, so one test fits all.
- `files.rs` decides whose a file is: the pins and README.md are always made anew, what lies around (`Cargo.toml`, `sketch.yaml`) only if nobody changed it, the program itself is written once. Each ends with a mark, a sum of its text. Pins changed by hand go to `pins.old.h` first.

## Traps
- Rust: `embassy-stm32` wants to know whether the memory is in two banks where a chip can be both (F42x to F47x, F76x, F77x, G0B, G0C, G47x, G48x, L4P to L4R, L55x, L56x). STM32L0 and a few others have their converter at other names.
- Rust for Xtensa (ESP32, S2, S3) needs the compiler of `espup`. With the usual compiler it is built here as in [esp32](esp32.md), only to check it.
- Arduino: names such as `A0`, `PA5`, `LOW` and `F` belong to Arduino, so such a net becomes `A0_PIN`. `sketch.yaml` may not have `default_profile`, or the board has to be loaded anew.
- Zephyr waits forever for a crystal that isn't there, so the overlay says what this board has: 32 kHz of the nRF52, the one of an STM32 and its PLL. H7 wants one source for all PLLs. STM32 can't have USB on all boards of Zephyr (`NO_USB`, `OWN_USB`). Displays with an ST7735 or ST7796 need colour lists that only the maker of the glass has: said in the overlay.
- The names of pins for the converter in Zephyr differ by family (`adc1_in1_pa0`, `adc_in0_pa0`, `adc12_…`). On the first STM32 the serial ports and SPI have `remap` in them.
- MicroPython has no ready build for STM32F103, G4, G0, L0, F0, U5 and H5. This is said, and the language can't be chosen.

## How it is checked
- Five boards with lamp, button, knob, sensor and display (`tests/boards`: Raspberry Pi Pico, STM32F411, nRF52840, ESP32-C3, ESP32-C6), by the real tools, on the simulated board (1 January 2027): Arduino, MicroPython 1.29 and Rust build and run on all five, and all five parts work. The overlay for Zephyr (main, `6ca1ee10`) runs on all five with a small program of ours. The builds are files of others, so they are not in the repository; `tests/five.rs` holds the plans and what is written.
- More processors, built only. Rust: 11 more. Arduino: 7 more, nRF52832 compiled but not packed. Zephyr: 14 more.
- 134 schematics of 100 public boards ([strangers-boards](strangers-boards.md)): 32 have a processor, no crash. Written for 22 different ones: Rust builds for all 21 that it fits (those with Xtensa checked only), Arduino for 21, for one it compiles but the packing tool was missing. Zephyr builds for the 12 that were tried, all ARM. 15 kinds of mistakes were found and repaired. Whether the pins there are what their makers meant was looked at by eye, not measured.
- No real board was ever programmed with it.
- `examples/plan` prints what was read, `examples/write` writes all languages.

## Open
- ESP32-C5, C61, P4, ATmega2560, 32U4, ATtiny, SAMD, STM32 beyond the families in `brain.rs`: nothing is written for them yet.
- CAN, I²S, SDIO, Ethernet, cameras and radio are named in the list of pins but not started.
- Two processors on one board get a folder each and know nothing of each other.
- For a chip that isn't in `parts.txt` only its address is checked.
- `ecad pins --code` writes two small files with pins for a chosen set of pins, older than this. They could become one.
