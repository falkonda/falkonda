# ESP32 that runs its program

Goal: a board with an ESP32 runs the program that would be flashed, unchanged, from the first instruction on. See [processors](processors.md) for what all processors share.

## State
- `Esp` in `crates/mcu/src/esp`: the first ESP32, the ESP32-C6, C3, H2 and S3, as bare chips or as WROOM or MINI modules, and ready boards with them (XIAO, SuperMini, Zero, DevKit, `ready.rs` of `ecad-bench`) with their colour lamps. RISC-V with compressed, multiplying and atomic instructions, interrupts by priority, memory guards (`core.rs`, `ops.rs`), the flash through its table (`space.rs`). The ESP32-S3 has two Xtensa processors (`xtensa/`), see below.
- It runs the program that is really burnt into the chip, then the bootloader, then the program. So start-up messages, checksums, `BOOT` and resets are the real ones, not made up.
- Parts (`parts/`): pins with their matrix, PWM (LEDC), both serial ports and USB serial, converter, I²C, SPI, RMT, pulse counters, motor outputs (MCPWM), DMA, timers, watchdogs, clocks, fuses, temperature, AES, SHA, RSA, elliptic curves.
- Programs: one whole `.bin`, the `.bin` of the program alone, or `.elf` (`image.rs`). What lies beside it is used: `flasher_args.json`, `bootloader.bin`, `partitions.bin`, file systems. What is missing is filled in with a usual bootloader and table.
- What a program turns on that isn't simulated is named (`missing.rs`), so nobody takes its silence for the real thing.
- MicroPython runs, see [python](python.md).
- Sleep (`sleep.rs`): in light sleep all stands still but the small part that stays on, and goes on as if nothing had been; from deep sleep the program begins anew with what was kept. Its clock, levels of pins, the first eight pins (EXT1) and the serial port wake it. The time asleep is counted apart (`Rest::slept`), so no other part has to know of it.
- Its current follows its work (`parts/hunger.rs`), by section 5.6 of the data sheet: 27 mA at work and 17 mA waiting at 160 MHz, up to 11 mA for the clocks of its parts by how many are on, 78 mA while the radio listens, 300 and 354 mA while it sends, 180 or 35 µA in light sleep, 7 µA in deep sleep. The ESP32-C3 by tables 5-7 to 5-9 of its sheet: 23 and 16 mA, 84 mA listening, 285 to 335 mA sending, 130 and 5 µA asleep; joined to a router and idle 20 mA. The ESP32-H2 by its sheet too: 10 and 6 mA at 96 MHz, 7 mA for its parts, 24 mA listening, 140 mA sending, 85 or 25 µA and 7 µA asleep. The ESP32-S3 by tables 5-7 to 5-10 of its sheet (version 2.2): 39 to 99 mA with Wi-Fi joined. The first ESP32 by table 4-2 of its sheet (version 5.3), which has only ranges, and 379 mA at the moment of sending by that of the module WROOM-32E. The library switches the radio on for about 4 ms at each notice of the router, 102 ms apart; that shows in a register that nobody describes (`RADIO_OFF`). On the C3 the library takes the clocks of the radio away instead (`C3_RADIO_CLOCKS`).
- Wi-Fi works, see [wifi](wifi.md). The radio (`parts/air.rs`) sends and hears frames with their WPA2 protection, its calibration ends without a mistake (`radio.rs`), and the clocks of its networks wake it (`beat.rs`).

## Five chips, one set of parts
- What differs is in `Model` (`model.rs`): maps of the memory, what is burnt in, names. The parts are written once, with the addresses of the ESP32-C6.
- The ESP32-C3 has the same parts at other places, some with other bits. `parts/c3.rs` is a table of what lies where (`Front`, `Row`): whole pieces, single registers, and bits that moved. What is really different is written out: clocks, sleep, fuses, pins of the matrix, the table of the flash. Its RISC-V has no atomic instructions.
- The part for Wi-Fi is not described anywhere. That of the C3 is the same with its registers closer together (`air()`), found by reading what Espressif's library writes on both chips, function by function. The head of a frame has another form (`Form` in `air.rs`).
- The ESP32-H2 (`parts/h2.rs`) is a C6 without Wi-Fi: whole pieces moved, other numbers for interrupts and clocks, a quartz of 32 MHz, at most 96 MHz, a second I²C (`WAYS` in `wires.rs`). Its second start program is the one that espflash 4.7.0 brings, built from ESP-IDF 6.1. There is no official MicroPython for it.
- The ESP32-S3 (`parts/s3.rs`): its registers are first led to where the ESP32-C3 has the same (`as_c3`), then on as those are. Its own are the lines of interrupts for two processors, the second start (`Second`), a table for the memory with 512 rows, the converter with two halves, pins up to GPIO48, the fuses, and the pins that stay on in sleep (`s3_low_pin`, EXT0, EXT1). Signals with numbers from 129 on are ours alone, for parts that the ESP32-C6 has only once. Number 128 says that the program drives a pin itself.
- The first ESP32 (`parts/first.rs`, `older.rs`, `first_ciphers.rs`) is ten years old, and half of its parts are of another kind: pins that stay on, converter, touch pads, sleep, SPI and serial memory of its own form, DMA in each part, AES, SHA and long numbers. `Front::first` leads what is alike to the places of the C6, `older.rs` does the rest. Its registers from 0x3FF0_0000 lie at 0x6000_0000 inside. Its processor is an LX6, for which the LX7 of the S3 has all instructions; the double ones (`f64iter` and so on) are in no program that was looked at, and stop one that uses them.
- GPIO25 and GPIO26 of the first ESP32 give any voltage (`Pin::Part`, `givers` in `live/brain.rs`). Their nets are always worked out by the circuit and never by the quick formula (`is_steady`).
- The PSRAM of a WROVER has 8 MB, of which a program sees 4, as on a real one. At half the pace of the flash its library sends the command as the upper part of a long address (`write_flash`).
- The memory beside the ESP32-S3 (PSRAM) comes from the name: `R2` has four lines, `R8` and `R16` eight. A program for the wrong one says that it finds none, as on a real chip.
- Its USB port for being plugged in is the one of the STM32F4 (`crates/mcu/src/otg.rs`), so MicroPython and TinyUSB talk over it.
- A next chip of this family needs a table like that, its files and its pins.

## The Xtensa processor
- `xtensa/ops.rs` takes an instruction apart, `xtensa/core.rs` does it: 64 registers seen through a window of 16, loops without a jump, numbers with a point, multiplying and adding, atomic exchange, booleans, seven levels of interrupts, its own three clocks, and the eight pins that a processor reads and writes by instructions of its own.
- The two processors take turns in short pieces on one memory. A write that the other one waits for ends a piece.
- Instructions for many numbers at once (names with `ee.`) are not done. A program that uses one stops as at an unknown instruction, and the list says why.
- The test program for it is built with the usual stable compiler, no other one is needed: `RUSTC_BOOTSTRAP=1 cargo build --release --features s3 -Zbuild-std=core --target xtensa-esp32s3-none-elf`, with `-Ctarget-cpu=esp32s2 -Ctarget-feature=+loop,+bool,+mac16,+s32c1i,+coprocessor,+clamps,+minmax -Clink-arg=-nostartfiles` in `RUSTFLAGS` and the linker of `esp-x32`. With numbers with a point switched on, the compiler of today breaks off.

## How it works
- The processor runs ahead of the circuit and goes back if an input changed before. Memory is too big for copies, so `memory.rs` keeps a list of what was overwritten since a moment. Moments nest. `keep`, `go_back`, `forget`.
- The core stays outside the copies of the board: `World::keep` takes the processors out while it copies. Copying them made the board 14 times slower.
- Its pins 8 and 9 are looked at when the start program first asks, so that weak resistors have pulled by then. If GPIO9 is low, it waits for a download and the list says so (`Doing::Waits`).
- An instruction that asks a part can last longer than a bit of a fast bus. What the parts do beyond the end of a run waits for the next one (`Esp::run`), as the board may change a level before. Without that, a program that polled while it read a memory at 10 MHz got every bit one late.
- After a restart the board is told every pin again (`Stop::Pins`).
- A reset of a single part (its bit in the clock registers) gives its registers and wires their rest again (`renew`). Drivers count on that.
- Questions to registers of the radio that repeat are answered the other way round after six times (`Asked`), as they wait for something that always comes. That is a trick and not the radio.
- Values: thresholds 0.54 and 0.46 of the supply, pins 17 Ω, weak resistors 45 kΩ, off below about 2.5 V. From the data sheet, partly typical values.

## Traps
- The size of a page of the flash (16, 32 or 64 KB) is in the description of the program. With the wrong one the bootloader refuses it.
- Function 0 of pins 0 to 3 and 8 to 15 is the pin itself, as function 1. For the others it is something else.
- FreeRTOS waits with `wfi` between ticks, so waiting is no sleep.
- What the flash is told stands in its address register as it is, whatever length the address has: bits beyond 24 are its mode.
- What is burnt in writes to address 0 before light sleep, and real chips let that pass although the memory there is closed (`is_let_go`).

## How it is checked
- Instructions against QEMU (`qemu-system-riscv32`): the example `against_rv` puts random registers into random instructions, `against_rv c3|c6|h2 60 100`: 3,960 (C3) and 4,680 (C6, H2) instructions with 100 states each, 0 differ.
- Those of the Xtensa against QEMU (`qemu-system-xtensa`, core `de233_fpu`), example `against_xt 200 100`: 142 kinds, 28,400 instructions with 100 states each, 0 differ. `muluh` and `mulsh` are not in that core and were looked at by hand only. At some places of a long program QEMU refuses sound instructions for booleans; alone it takes them. Which instruction a word is was compared with the disassembler of Espressif for 3 x 2^20 words: the same, but for words that mean nothing.
- The S3 with the Arduino core 4.0 and MicroPython 1.29, not in the repository: starts, blinks, prints, 499 mV of 500 mV, I²S with 512 kHz, 8 MB of memory written and read without a mistake, sleep and waking by pins, Wi-Fi with a password. The Arduino program runs about 14 times as fast as real, MicroPython 2 to 3 times.
- A program of its own kind, not in the repository: a synthesizer in Rust with `esp-hal` 1.3 on an ESP32-C6, with I²S and SPI by DMA at once, colour lamps and eight keys. It found two faults: a chain that runs has to say that something waits to go out (`OUTFIFO_STATUS`), and the bits that begin the sound anew go away by themselves. Tests in `carrier.rs` and `sound.rs` keep both.
- `crates/mcu/tests/esp.rs`, one program in Rust built with `esp-hal` 1.3 for each chip (`tests/programs/esp`): serial port, a wave of 1 kHz, millivolts within 12 mV with the corrections that are burnt in, I²C, SPI, 24 bits for a colour lamp right to 1 %, AES, SHA, button, 10 ms of light sleep, deep sleep. It found three mistakes that ESP-IDF doesn't notice. `crates/bench/tests/esp.rs`: the same on a XIAO and a Zero, and on DevKits with an H2 and an S3. The clock of the H2 has steps of 31 ns, so the bits for its lamp are only right to 8 %.
- The first ESP32 with the Arduino core 4.0, not in the repository: timers, 24 bits of RMT, 50 of 50 pulses counted, 1.5 ms servo pulses, I²S, light and deep sleep, Wi-Fi with a password at -40 dBm, a web page, its own network, 4 MB of memory without a mistake. QEMU has no LX6, so its processor is only checked as the LX7.
- MicroPython 1.29 and programs of the Arduino core 4.0 (not in the repository) on the ESP32-C3: blink, dim, `analogRead`, scan, join, time from the internet, a page of 30 kB in the browser in 43 ms, a set-up network that a phone joins, sleep. 10 to 25 times as fast as real. On the ESP32-H2 only one that blinks, dims, prints and reads: 15 times as fast.
- Programs built with ESP-IDF 5.4.1, not in the repository: AES, SHA and curve results against their published values, SPI, RMT and UART joined to themselves, PWM that fades, pulses counted, a converter row by DMA.
- Tasmota 16.1.0 for the ESP32-C6, as it is downloaded: starts, mounts its files, and opens its set-up. After that it polls all the time and is slower than real. Why isn't known.
- A board with an ESP32-C6-MINI-1, an SHT31, an SSD1306, four WS2812B, a lamp, a knob and a button: the program shows 25.0 °C, 45 % and the voltage of the knob. It runs at 1.2 times real time (example `pace` of `ecad-bench`).
- `crates/mcu/tests/esp32.rs`, with a program of 100 bytes: starts from the flash, waves right to 2 µs, going back in nested steps changes nothing. Another one sleeps lightly for 20 ms and deeply for 50 ms, right to 20 µs. `crates/bench/tests/live.rs`: the same on a board, with its button.
- Doom (the engine GBADoom, built with ESP-IDF for a C6 with 8 MB of flash, not in the repository) on a board with an ILI9341 and ten buttons: title, menu, first level, walking and shooting by clicking the buttons, 35 pictures a second as it is made for, 1.7 times as fast as real.
- Cycles of the core are not measured on a chip. Loops that wait by the clock are right, code from the flash can be some percent off.

## Known gaps
- Bluetooth, 802.15.4; microphones over I2S, CAN, PARLIO, sleep in step with the router, the small processor, SPI and I²C as the one that is asked, sigma-delta, glitch filters, events between parts, HMAC and signatures.
- Its current: the power at which a program lets the radio send is not read, so it is always the full one. Answers that the radio gives by itself (ACK), writing to the flash and the 40 MHz clock alone are not in it.
- ESP32-H2: its radio is named as missing as soon as a program uses it, and a program for Bluetooth restarts over and over. Its current and converter are typical figures from the sheet. The lamp of the Glyph H2 is left out, as which way round it is isn't known.
- ESP32-C3: its second converter (GPIO5), of which Espressif itself says that it doesn't work well; its current is by the sheet and not measured. The pins of the LOLIN C3 mini that its maker names only in a picture lead nowhere.
- ESP32-S3: Bluetooth, touch pads, the ports for cameras and for displays with many wires, cards over SDMMC, USB as the one that others are plugged into, the small processors, flash with eight lines (WROOM-2), instructions for many numbers. All but the flash are named when a program uses them. Its DevKitC-1 has its colour lamp at GPIO48 (version 1.0) unless the name ends with V1.1 (GPIO38). The cycles of its processor are by the book of the maker and not measured.
- The first ESP32: Bluetooth, touch pads (they read as untouched), Ethernet, cards, the magnet sensor, sound by DMA to the voltage pins, readings by DMA, the small processor, CAN. All are named when a program uses them. What its voltage pins resist is in no sheet, so they are taken as strong as usual pins. The camera and the bright lamp of the ESP32-CAM do nothing.
- Never held against a real chip.

## Next
The S2, which has the processor of the S3, then Bluetooth and the gaps.
