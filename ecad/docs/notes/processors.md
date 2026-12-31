# Processors that run their program

Goal: the running board (F11, `ecad live`) runs the real, compiled program of its processors, as on the table. See [board-simulation](board-simulation.md) for the board around it.

## State
- Crate `ecad-mcu`: `Avr`, an ATmega328P, 168, 88 or 48. All instructions with their cycles, pins with weak resistors, timers 0 to 2 with their waves, serial port, SPI and I²C as the one that gives the clock, converter, EEPROM, watchdog, sleep, interrupts of pins. `load.rs` reads Intel HEX, ELF and plain bytes. Nothing in it knows of circuits.
- `Arm` in the same crate: an STM32F103, F101 or F102 up to 128 KB. Cortex-M3 with all instructions, interrupts by priority and faults (`arm/`), and around it (`arm/stm32/`) the clocks with quartz and PLL, ports with their remapping, timers 1 to 4 (waves, capture, encoders), serial ports, SPI, I²C as the one that gives the clock, converters, DMA, edges at pins, watchdog, checksum.
- The same `Arm` is an STM32F4 too, all of them from the F401 to the F479. Cortex-M4 with its instructions for signals and its unit for floating point (`float.rs`, `big.rs`), and around it (`arm/four/`) the clocks, ports with their functions, all timers, serial ports, SPI and I²C as the one that gives the clock, three converters with their groups, DMA with its buffers, edges, both watchdogs, checksum, random numbers, the clock with a battery and its words that stay, flash that programs write themselves, sleep, stop and standby, and the USB port at PA11 and PA12 as a device. Which pin can do what is in `data/stm32f4.pins`, written by the example `legs`.
- `host.rs` is the computer at the other end of a USB cable, for the RP2040, the STM32F4 and the nRF52: it finds a serial port (CDC) and speaks with it.
- Again the same `Arm` is an nRF52, see [nrf52](nrf52.md).
- `Esp`: an ESP32-S3, C6, C3 or H2, see [esp32](esp32.md). `Pico`: an RP2040, see [rp2040](rp2040.md).
- `chip.rs`: `Chip::of(name)` finds either, with its pins, `Facts` (resistances, thresholds) and `start(&firmware, quartz)`, which gives a `Core`. All times of a `Core` are in seconds, as an STM32 changes its clock while it runs. A new family is added there, and the board needs nothing new.
- `crates/bench/src/live/brain.rs` joins it to the circuit. `Live::processors()`, `.load(part, &firmware)`, `.said(part)`, `.say(part, bytes)`.
- Command: `ecad live BOARD [--program [U1=]FILE] say "text\n" ...`. Examples `avr` and `arm` of `ecad-mcu` run a program without a board.
- Window (`crates/app/src/live/programs.rs`): the newest `.hex`, `.elf`, `.bin` or `main.py` in the folder of the project is taken by itself (`programs_near`), any other is dropped on the window or chosen. The file is looked at each second, so a new build starts by itself. The list shows what the processor says and has a field to type to it.

## How it works
- `Avr::run(until)` stops when a pin that is joined to something changes, or when it has to know a voltage (`Stop::Sample`, answered by `give`). So it runs ahead of the circuit, which then steps up to that moment. If an input crosses its threshold before that, the processor goes back to a copy of itself (3 KB, an STM32 about 25) and comes again up to the crossing.
- `changed()` is the exact cycle at which a pin changed, also if an instruction ran a little past it.
- Timers are not counted tick by tick: `Timer::tick` jumps from one value that matters to the next, and `look_ahead` only cares about timers that someone listens to.
- Pins on nets where nothing is simulated make no stops. A pin that drives sees its own level at once.
- Bytes that are typed come in as if over the wire, at the speed that the program has set, so the speed is always right.
- Pins: 24 Ω, weak resistor 36 kΩ, thresholds 0.52 and 0.43 of the supply, off below 2.7 V. After power or reset it waits 65 ms and 16 Ki cycles, as an Arduino is set. There is no bootloader, so it begins at once after that.
- All of that is for the AVR. An STM32: 25 Ω, weak resistors 40 kΩ to both sides, thresholds 0.48 and 0.42, off below 1.88 V, 2.5 ms after power. If `BOOT0` is high at the start, it runs what ST put in and not the program, and the list says so (`Doing::Other`).
- An STM32 begins at its own 8 MHz, and the program turns on the quartz. Without one it never gets ready, as in reality. A quartz of another frequency than the program was made for makes everything too fast or slow.
- An STM32F4 begins at its own 16 MHz. Off below 1.7 V, 1.5 ms after power. If a program uses USB and serial ports, what one types goes to USB, and only what comes from USB is shown, as on a board with one cable (boards that print to both would say all twice). A computer needs about 0.1 s to find the port.
- While a sector of its flash is cleared, the processor stands still: 2 s for 128 KB if written by bytes. What comes over a serial port meanwhile is lost, as in the chip.
- An STM32F4 in stop or standby is woken by its calendar, a pin or the watchdog. After stop it runs from its own 16 MHz until the program turns the quartz on again.
- What an STM32F4 has and the simulation hasn't is told in the list beside the board (`misses`), as soon as the program turns it on.
- A part of an STM32 whose clock is off reads as zero and takes nothing. A byte or half a word written to a part is repeated over the word. Both are as in the chip, and find mistakes in programs.
- Current: each chip counts its charge (`crates/mcu/src/meter.rs`) from what it does: working, waiting for an interrupt, asleep. `Stop::Power` stops it where the step is large (a milliampere, or sleep), so the supply feels each burst of a radio at its moment. Else the board asks for the mean every millisecond (`Brain::weigh`). If the part has a field `Load`, that holds instead. An STM32F103 is from DS5319, the STM32F411 and part of the F407 from the figures on ST's own pages, the other STM32F4 from memory of their sheets and so only roughly right (`TAKES` in `four/mod.rs`), an ATmega328P from memory (5.2 mA at 8 MHz and 5 V, 1.2 mA waiting, 26 µA powered down with its guard and watchdog, 0.25 mA for a converter that was left on).
- Loops that only wait (`delay`, an empty `loop`) come back to exactly how they were. `skip_waiting` finds that and skips whole rounds up to the next thing that happens, so not a cycle is lost.
- Wait states of the flash: each jump costs them and one more cycle, so `subs` and `bhi` take 3 cycles without and 6 with two of them. libmaple counts on that in `delay_us`, but says itself that its figure isn't exact. Not measured on a chip.
- The clock is the value of the quartz at its pins (16 MHz if it has none), 8 MHz without a quartz.
- Coils of cables may have 30 times the error of the rest as long as no supply has a probe (`UNSEEN` in `live/mod.rs`). They ring at each edge, and following that took five times as long.

## How it is checked
- Against simavr, with programs made by avr-gcc (not in the repository): 36 instructions with 3,000 random inputs each, all results and flags the same; 17 pieces of code that take the same number of cycles; floating point, `qsort`, `printf`, EEPROM the same. simavr was not used for the times of the converter, SPI, I²C, watchdog and sleep; those were held against the data sheet.
- STM32 against QEMU (`mps2-an385`), with programs made by arm-none-eabi-gcc: 25 kinds of instructions with random registers and flags, 3,000 inputs each, one in sixteen of the plain ones in an `IT` block; `qsort`, `printf`, `sin`, `pow`, 64-bit division, nested interrupts, `BASEPRI`, two stacks: all the same. QEMU doesn't count cycles, and has no STM32F103, so times and parts are held against the reference manual.
- STM32F4 against QEMU (`mps2-an386`): the example `against` of `ecad-mcu` puts random registers, flags and ways to round into 93 kinds of instructions, floating point among them. `against 60 100` makes 5,580 instructions with 100 states each: 0 differ. It needs only `qemu-system-arm`.
- `crates/mcu/tests/stm32f4.rs` with our own programs in Rust (`tests/programs/f4`, built on stm32f4xx-hal): one for a Black Pill (F411, 25 MHz, USB), one for a Nucleo (F446, 8 MHz, serial port). Lamp, waves, converter by DMA, I²C, SPI, button, floating point, flash, calendar over the end of the year, stop, watchdog, a write to nowhere. The same two run on whole boards in `crates/bench/tests/live.rs`.
- MicroPython 1.29 (not in the repository) runs unchanged on the F401, F411 and F446 Nucleo, the F411 Black Pill and the F405 Pyboard: prompt, files in flash, converter, timers, `lightsleep`. The Arduino core runs on seven kinds of STM32F4.
- stm32f4xx-hal 0.23 reads the warmth of an F411 at channel 16, where it gets nothing; ST has it at 18. The simulation shows that.
- Programs of the Arduino core for STM32 (2.10.1, not in the repository) run unchanged: `digitalWrite`, `analogWrite`, `analogRead`, `attachInterrupt`, `HardwareTimer`, `Serial`, `SPI`, `Wire`, `tone`.
- `crates/mcu/tests/stm32.rs`, with a program of 1.1 KB: waves exact to 1 in 10⁹, an I²C sensor that is read, a byte over SPI, DMA, the watchdog, a wrong quartz, a write to nowhere.
- `crates/bench/tests/live.rs`, with a program in 118 bytes (`tests/data/avr.hex`): waves at pins exact to 1 in 100,000, a lamp within 5 % of its current, the converter gives the voltage of a knob to the last of 8 bits, reset and supply.
- `crates/app/tests/app/live.rs`: found in the folder, dropped, built anew, typed to.
- Speed: alone about 14 times as fast as a real one that never sleeps, some more if it does. A board with six dimmed lights at 1 kHz runs twice as fast as real time without probes. An STM32F4 at 180 MHz that sleeps between its interrupts runs 14 times as fast as real time, a Black Pill that asks its USB port without a pause twice as fast: such a loop changes the stack, so it can't be skipped.

## Ready modules
`crates/bench/src/ready.rs`: Pi Pico, XIAO RP2040, Arduino Nano, Uno and Pro Mini, Blue Pill, Black Pill (F401 and F411), Nucleo-64 (F401, F410, F411, F446, F103), Arduino Nano 33 BLE, XIAO and Feather nRF52840, nice!nano, and with an ESP32-S3, C3, C6 or H2 XIAO, SuperMini, Zero, DevKit, Glyph H2, LOLIN C3 mini, S3 and S3 mini, Arduino Nano ESP32, Feather and QT Py ESP32-S3. A colour lamp on one (`glows`) is a WS2812 at the pin inside; on the Zeros and the LOLIN S3 mini it is told red first (`is_red_first`). A table says by which names they are known, the chip and its quartz, how power goes from the USB socket to the pins, their lamps, and which pad leads to which pin of the chip, by name or else by number.
- The parts inside hang on nodes of their own (`End::Inside`). Regulators, diodes and lamps are real elements, so the +5V of a Nano has the 0.3 V less that its Schottky diode takes.
- Without another supply, the module's own USB cable feeds the board. If something else feeds it, the cable is left out.
- The surge at plugging in is not told for them: what is inside is only roughly known, and their makers took care of it.
- The serial port that a Nucleo leads to its debugger is the one one types to. What hangs on a pin inside (`holds`), such as the button of a Nucleo with its resistor, holds that pin. The buttons on the boards can't be pressed yet.
- `tests/live.rs`: a Nano by USB and by 9 V, and a Blue Pill with the names printed on it, run a program and light their lamps.

## Known gaps
- Of the ATmega: comparator, SPI and I²C where another one gives the clock, asynchronous timer 2, programs that write to their own flash, fuses (from the file or otherwise), the bits that switch parts of it off, less current while it sleeps. The clock divider works.
- Of the STM32F1: USB (so `Serial` over USB says nothing), CAN, the clock with a battery, the window watchdog, dead time and brake of timer 1, timers that drive each other, SPI and I²C where another one gives the clock, both converters together, a program that writes to its own flash, deep sleep (is taken as light sleep), bigger chips than 128 KB.
- Of the STM32F4: CAN, DAC, SDIO, I²S and SAI, camera, display controller, FMC and QUADSPI, Ethernet, the second USB port, USB as the host or as anything but a serial port, SPI and I²C where another one gives the clock, the fast I²C, converters that work together, timers that drive each other. None was ever held against a real board.

## Next
More chips around them, see [devices](devices.md). Then other families: more ESP32 (in work), STM32G0, ATtiny, ATmega2560 and 32U4. More ready modules: Mega, Pico W. For the STM32F4: `main.py` beside the board (MicroPython runs, `python.rs` doesn't know the chip yet), buttons on the modules, then DAC, I²S and CAN.
