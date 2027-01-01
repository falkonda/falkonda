# A program onto the real board

The program that runs on the simulated board goes onto the real one: by SWD or JTAG, the serial port, or the USB plug of the chip. In the
window it is *Flash firmware* (list of *Make*, or **Put it on the real chip** in *Live simulation*). As a command: `ecad flash`.

**Nobody had a real board on the table.** Everything here was tried with stand-ins only, which were written by us after the same papers as the
side that talks to them. A misread paper would be wrong on both sides and no test would see it. App, command and guide say so. The first
person with a real board should try each way, `keep` first.

| Where | What |
| --- | --- |
| `crates/flash/src/ways.rs` | What is plugged in and leads to this chip (`ways`), what has to be wired, what it can do |
| `crates/flash/src/job.rs` | Connect, keep the old content, erase, write, compare, start (`write`, `read`, `unlock`); files of MicroPython (`teach`) |
| `crates/flash/src/probe/` | SWD and JTAG by `probe-rs`. Our own programming of the flash (`burn.rs`), none of its lists of chips |
| `crates/flash/src/serial/` | STK500 of Arduino loaders and of ArduinoISP, AN3155 of STM32, Espressif by `espflash` |
| `crates/flash/src/usb/` | PICOBOOT and the drive of an RP2040, DfuSe of an STM32F4, the JTAG inside an ESP32-C3, C6, H2 |
| `crates/flash/src/monitor.rs` | Text of the serial port, pins and memory again and again (`Watch`), what is plugged in (`Scan`) |
| `crates/flash/src/trouble.rs` | The sentence for each thing that goes wrong |
| `crates/flash/src/stand/` | The chip that isn't there: a probe, a port and a plug in front of the simulated chip of `ecad-mcu` |
| `crates/debug/src/variables.rs` | The variables of an `.elf` by name, kind and place, from its debug information |
| `crates/bench/src/real.rs` | Which processors a board has, and which connector each wire of a cable leads to |
| `crates/cli/src/flash.rs`, `crates/app/src/flash.rs` | The command and the window |

| Chip | Write | Look while it runs |
| --- | --- | --- |
| ATmega328P | loader of an Arduino, Arduino as programmer | no: a debugger needs debugWIRE |
| STM32F103 | SWD, JTAG, serial loader (BOOT0) | SWD, JTAG |
| STM32F4 | SWD, JTAG, serial loader, USB (BOOT0) | SWD, JTAG |
| nRF52 | SWD | SWD |
| RP2040 | USB (BOOTSEL), SWD | SWD |
| ESP32-C3, C6, H2 | USB, serial port | USB |
| ESP32, S2, S3 | serial port, USB of the S3 | no: Xtensa |

## Decisions

- **Nothing is written without a click that names file and chip.** The chip is asked who it is before, and another one ends in a sentence.
- What was on it is read first and kept as `.hex` in `kept-programs/` beside the board, unless somebody takes the tick away. `programs_near` skips that
  folder, or an old program would be taken for the newest.
- A locked chip is never opened along the way: that erases it, so it has a button of its own.
- Everything that is lost after the first byte was erased says "only a part is on the chip", everything before says "nothing was changed".
- Work that has begun goes on when the page is closed: half a program helps nobody.
- `probe-rs` without its `builtin-targets`: 5 MB of lists for chips that we don't simulate. The flash of the few that we do is written by hand.
- Looking reads only what the program uses anyway: the registers of ports and the named variables. No register whose reading changes something.

## Traps

- `probe-rs` and `espflash` are `MIT OR Apache-2.0`, `serialport` is `MPL-2.0`. The loaders that `espflash` brings for the chips are made from code of Espressif.
- A chip in its loader doesn't run its program. So the monitor and the watcher let go of the port before something is written, and come back after.
- The USB port of a program is another one than that of its loader, often with a new name. `talk_after` waits for it.
- Linux: probes need the rule that `ecad flash rules` prints. Windows: PICOBOOT and DfuSe need the driver WinUSB; an RP2040 then still goes by its drive.
- The stand-in goes by the clock on the wall (`Board::live`), since a real chip doesn't wait either.

## How it is checked

`cargo test -p ecad-flash`: `probe`, `serial` and `usb` break each step once (wrong chip, locked, cable lost in the middle, worn flash, no answer) and look for its
sentence; `whole` takes each kind of chip through every way and back to its old program, and reads its pins and its text. The window does it with an
STM32F103 in `crates/app/tests/app/flash.rs`.

## Next

- A real board of each kind. Then the sentence "only tried with simulated chips" goes, for the ways that were tried.
- ESP32, S2 and S3 by JTAG; RP2350, which isn't simulated yet.
- Stops at lines on the real chip, with the same debugger as on the simulated one.
