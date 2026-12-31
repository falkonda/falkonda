# nRF52 runs its program

Goal: a board with an nRF52 runs the file that you would flash, as [the other processors](processors.md) do. The core is the Cortex-M4 of the STM32F4; what stands around it is in `crates/mcu/src/arm/nrf/`.

## State
- Kinds: nRF52805, 52810, 52811, 52820, 52832, 52833 and 52840, also inside of modules (MDBT50Q, E73, BL65x, NINA, BMD, ISP, RAK and more, `kinds.rs`).
- Parts: both clocks, pins with their two strengths and the sensing that wakes, GPIOTE, PPI with its groups and forks, timers 0 to 4, all three RTC, UART and UARTE, SPI, SPIM up to 32 MHz, I²C as the one that gives the clock, SAADC with its lists, limits and the supply itself, PWM with its sequences, random numbers, warmth, AES (ECB), software interrupts, watchdog, flash that programs write themselves, UICR, System OFF, and USB as a serial port.
- On a board: a bare chip by the names of its pins (the nRF52832 with 48 pins also by their numbers), and the ready boards Arduino Nano 33 BLE, XIAO nRF52840, Adafruit Feather nRF52840 and nice!nano with its many copies.
- `main.py` beside the board runs on the nRF52840 and nRF52832. MicroPython 1.29 is loaded once from its own site.
- Command `ecad live`, window F11. Example `nrf52` of `ecad-mcu` runs a program without a board; `AT=` stops at places in it.

## Where the figures are from
Nordic forbids programs to fetch its data sheets, so none was read. Registers are from the files that the makers of `nrf52840-pac` publish, and from how the libraries use them. **From memory**: currents, resistances (200 Ω for a pin, 13 kΩ for its weak resistor), thresholds, 0.6 V inside, and how long a clock takes to start. A guess: 0.1 ms until the supply of the USB port stands. The current of a program is only roughly right.

What is on the ready boards is from the files of their Arduino cores. What their regulators can give is from forums and memory, on the careful side: 100 mA for the XIAO and nice!nano.

## Traps
- **Where a program begins.** Those for Arduino start behind a bootloader or behind Nordic's library (0x1000, 0x10000, 0x26000, 0x27000). A `.hex`, `.elf` or `.uf2` says so. For a plain `.bin` it is guessed from where its table of interrupts points (`place` in `kinds.rs`).
- **Nordic's library for the radio (SoftDevice)** isn't ours to give away, and isn't there. Calls to it are answered as if it is off: the flash can be written, nothing is ever new, and all else gives an error. If a file brings the library with it, that is left as it is.
- The UICR of a new chip is empty. Programs set it at their first start and begin again by themselves (reset at P0.18 or P0.21, 3.3 V from the high supply), so a program may start twice.
- Most programs wait for the quartz of 32 MHz. A bare chip without one on its board waits for ever, as in reality.
- The Nano 33 BLE calls D0 what sends, unlike the older Nano.
- Its Arduino core stops a receiver that never listened and waits for an answer, so `STOPRX` always answers.
- The supply of the USB port is there only while the program has the port on, or the bootloader of the Nano 33 BLE leaves it silent.
- A USB port that leads nowhere on the board has no computer. That of a ready board has one, also on a battery.
- MicroPython says each word over USB and over its pins. `twins.rs` shows it once, and shows both as soon as they differ.
- A start behind a byte that was refused is allowed on I²C. Libraries count on that when they look for who is there.

## How it is checked
- The instructions against QEMU (`mps2-an386`), as told in [processors](processors.md): 5,580 of them with 100 random states each, 0 differ. QEMU has no nRF52, so its parts are held against what three independent libraries expect: embassy-nrf, the Arduino cores and MicroPython.
- `crates/mcu/tests/nrf52.rs` with our own program in Rust (`tests/programs/nrf52`, built on embassy-nrf): waves of 1 kHz exact, converter to its last bit, 1,000 measurements a second without the processor, an I²C sensor at 400 kHz, SPI at 4 and 32 MHz, AES as in FIPS 197, watchdog, System OFF, flash, USB, going back in time.
- `crates/bench/tests/nrf52.rs`: the same program on boards with a bare chip, with a USB socket, and on a Nano 33 BLE. It lights a lamp, answers, and measures a knob to 2 mV.
- By hand, files not in the repository: MicroPython 1.29 for the PCA10056 and PCA10040, sketches for the Feather and the Nano 33 BLE (`digitalWrite`, `analogRead`, `Serial`, `Serial1`), each as `.hex` and what else their cores make.
- Two seconds of such a program take 0.02 s where it sleeps between.
- **Never held against a real chip.**

## Known gaps
- The radio, so no Bluetooth, Thread or Zigbee. MicroPython for boards that need Nordic's library (XIAO, Nano 33 BLE Sense, Feather nRF52832) turns it on at its start and stops there; the one for the PCA10056 runs on these boards too.
- NFC, QSPI, I²S, PDM, comparators, the decoder for encoders, CryptoCell, SPI and I²C where another one gives the clock, USB as anything but a serial port. The list beside the board names each as soon as a program uses it.
- A pin set to its high strength is as weak as another one on the board: its lamp gets a little less than it should.
- The sensors, second flash and colour lamps on the ready boards, and the switch for the supply of a nice!nano at P0.13.
- The number of a pad says nothing yet about a chip with 73 balls. It needs the names of its pins, which each library has.
