# Debuggers on the running board

gdb, VS Code and others join a program on the running board as they join a real board with a probe. While the program stands, the time of
the board stands. The board can also stand still by itself: at a voltage, an edge, a line, a function. In the window it is in
*Live simulation* (F11): "Stand still when", "Let a debugger join". As a command: `ecad live BOARD stop "LED falls"`, `--gdb [PORT]`.

| Where | What |
| --- | --- |
| `crates/mcu/src/probe.rs` | What a probe does in a processor: places to stop, steps, memory that is watched |
| `crates/bench/src/live/stand.rs` | The board stands still (`Live::stands`, `go_on`), waits for voltages (`look_for`), tells what ran (`ran`) |
| `crates/debug/src/session.rs`, `server.rs` | gdb's remote protocol, a port for each processor |
| `crates/debug/src/lines.rs`, `inlined.rs` | Which line an instruction is from, by the DWARF data of the program |
| `crates/debug/src/stops.rs`, `eyes.rs` | What somebody waits for in words, the next line, why it stands. Window and command both use it |
| `crates/cli/src/stops.rs`, `crates/app/src/live/stand.rs` | The command and the window |

## Decisions

- **Nothing changes by standing still.** A run with stops ends as one without, to the last bit: registers, memory, voltages, curves. The
  processors run ahead of the circuit here. So when something stops them, a copy of the circuit goes the same way first and tells whether
  it has a say before; the real one then takes the same steps (`Host::known` in `world.rs`). After a stop the next `Live::run` only goes to where the
  one before would have ended. Go by `live.time()`.
- **No package for the protocol.** `gdbstub` would have brought packages into three `Cargo.lock` files. The protocol is written after gdb's
  manual, and tested with the real gdb.
- **It listens on 127.0.0.1 alone**, after somebody has switched it on, and until they switch it off or close the board. If 3333 is taken
  it takes the next one and says so.
- Two lists of places in each probe: that of the debugger and that of window and command. When a debugger leaves, the second stays.
- While a debugger holds the board, only the debugger lets it go on. With several, all have to.
- Interrupts run through during a step. A `bkpt` or `ebreak` of the program stops only if somebody is there to see it.
- A voltage that somebody waits for has to go back by 10 mV, or a hundredth of the supply, before it counts again. Without that a wire with a
  pull-up, let go just at the level, was over and below it forever at one moment.
- A net that somebody waits for gets its real edges, as one with a probe does, in place of whole bytes. That is slower, never different.
- `monitor` has words for the board: `reset`, `halt`, `time`, `stop TEXT`, `stops`, `stop off`, `help`.

## What doesn't work

- The first ESP32, the S2 and the S3 (Xtensa): no stops at lines and no debugger. Voltages work.
- `load` in gdb writes the flash of ARM chips and the ATmega328P. On an ESP32-C3, C6 and H2 it fails, as it does with a real one: the addresses in the `.elf` are
  those of the cache. In the window a newly built program is loaded by itself.
- MicroPython: a debugger sees the interpreter, not the lines of `main.py`.
- Parts of a chip (registers of the timers and so on) are read as memory; there is no list with names (SVD) in the window. Cortex-Debug can, by its documentation, if it is given the file.
- A voltage at nets of the circuit makes the run about twice as slow, as the way is gone twice.

## How it is checked

- `crates/debug/tests/gdb.rs` drives the real `gdb-multiarch`: stop, step, break points, watch points, registers, memory on an STM32F103 and an
  ESP32-C3; 100 stops against none; the next line of ours against gdb's `next`, 14 lines on each. Without gdb on the computer these tests say so and pass;
  `NEEDS_GDB=1` makes that a mistake.
  The RP2040 shows both of its processors as threads.
- `crates/bench/tests/stand.rs` does the same without gdb, `live.rs` the edges of a bus with pull-ups, `crates/app/tests/app/stands.rs` the window.
- Tried by hand on 1 January 2027: VS Code for Linux with the extension C/C++ 1.35.6 of Microsoft (break point, step over, variables, calls on the STM32F103;
  joining and going on on an ESP32-C6) and Cortex-Debug 1.12.1 (the same on the STM32F103), `avr-gdb` on an ATmega328P. Not tried: Windows, macOS, CLion, Zed, a real board beside it.
- The program of the tests is `crates/mcu/tests/programs/debug`.

## Next

Names of a chip's registers, stops in MicroPython, Xtensa.
