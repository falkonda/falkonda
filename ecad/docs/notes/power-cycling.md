# Switched on, unplugged, plugged in again

`crates/bench/src/cycle/`, command `ecad cycle`, window `crates/app/src/cycling.rs` ("Power cycling", Alt O, in the list of
*Simulate*). Both show the same `Cycles`. What is plugged in the wrong way or with the wrong voltage is the task of `ecad misuse`,
not of this.

## How it works

- `scene.rs`: six scenes on the circuit of `time.rs` (`Made::Cycle`): the supply up within 100 ms, a live plug with 1 m of cable, the same
  with a long cable (1.5 µH and 0.15 Ω more, USB 1 µH and 0.35 Ω), gone for 10 ms, unplugged for 20 s, plugged in again. The
  last break lasts as long as most chips have too little to work and too much to start anew (`worst_gap`).
- Regulators stop below their least input, pass current back through their body diode, and have a divider of 1 MΩ. Chips take their
  usual current down to half of their voltage, and next to nothing below. That last part is a guess: nobody measures it for a board.
- `rules.txt`: what a chip asks of its supply, one kind on a line, each with its source. Only what somebody has read there. A chip that
  isn't in it is listed as not known, and never as fine.
- `look.rs`: what goes wrong. `feeds.rs`: chips without a supply that are fed through a pin, one plug in at a time, at rest.
  `program.rs`: the real program runs, the supply goes and comes, and what the board does is compared with before. `whole.rs`:
  all of it from a board alone, for the window.

## Known faults that it finds

Each is a board rebuilt in `crates/bench/tests/cycles.rs`, with the cure, which has to end the warning.

| Fault | Source |
| --- | --- |
| ESP32 let go before its supply is there | Espressif, hardware design guidelines, CHIP_PU; esp32.com, topics 134142 and 110560 (only their titles were read) |
| 12 V on a long lead and ceramic capacitors break a regulator | Pololu 0J16: almost 40 V measured with 36 inches and 10 µF. Here 29.2 V, a quarter too low |
| A character display shows nonsense after a short break | Hitachi HD44780U, figure 30 |
| ATmega328P hangs after a short break, without its brown-out reset | Microchip, ATmega328PB, VPOT and BODLEVEL |
| ATmega328P runs without a supply through its RX pin | Pololu forum, topic 3108; the same on the Arduino and All About Circuits forums |
| SD card that is switched off and on too quickly | Swissbit AN2111, 2.1 to 2.3 |
| VPP of a DDR4 memory after its VDD | Samsung, DDR4 device operations, 1.3.1 |

## Boards of strangers

The 100 public boards of [strangers-boards](strangers-boards.md): 90 give a result, 9 have no supply that is found, 1 takes more than a
minute. Most take 0.05 to 2 s. 6 boards have something to repair, 24 something to look at. All six and the main find of eight
others were checked by hand against the nets and the data sheets; the rest of what is only to look at was not, one by one:

| Board | What it says | By hand |
| --- | --- | --- |
| vulcan-pcb | VUSB jumps to 8.48 V, MIC5504 bears 5.5 V | right: 4.7 µF of ceramic at USB-C, nothing else |
| csa_read_out_board | VCC jumps to 30.5 V, ADP7118 bears 20 V | right if it is plugged in live; the 9 V of its supply are assumed |
| satnogs-comms-misc | 5V_FPGA jumps to 13.6 V, LD39100 bears 5.5 V | right if the cable is live |
| CYD_Marauder | VBUS jumps to 9.59 V, NCP115 bears 5.5 V | a close call: 2 x 1 µF, little energy |
| sarcat-escon-carrier | ESP32 let go 550 µs too early | right: 10 kΩ and 100 nF, Espressif asks for 1 µF |
| logamatic_2107_wifi_comm | ESP32 let go 267 µs too early | right, the same |
| esp-macro-pad | no clean start after a short break | right: 10 kΩ and 100 nF at EN |
| incode | ATtiny85 on USB, no clean start after a break | right unless its fuse is set |
| System_I_A_rebuild_card1 | ATtiny85, the same for 1.9 s | right unless its fuse is set. With a long cable +5V is still coming up at the end, so nothing is said |
| why-2025 badge | 22.7 µF at VBUS, USB allows 10 | right to the capacitor |
| rgb-lightnode | 33.6 µF behind a switch at VBUS | the capacitors are right. Its switch may open slowly enough, which isn't known here |
| liquid-level-sensor | 22.4 µF at VBUS | right, half of it behind an ideal diode |
| thermo-brain | 285 µF for a moment at the plug | right: 2 x 470 µF behind a resistance. The jump of 3V3_LOG to 5.84 V below it is doubtful: its regulator is known only roughly, and the find says so |
| lora-motion-sensor | ATmega328P fed through RX, 17 mA | right, as in the Pololu forum |

About twelve kinds of false alarms went away on the way: capacitors that aren't fitted, pins that are called RX but are Ethernet or
USB 3, sensing dividers, isolators, CAN transceivers, parts between boards, rails without a capacitor, jumps of less than 2 µJ.

## Traps

- A supply that is wrong at rest already (`ecad simulate`) says nothing about switching on: `comings` only speaks if it comes in some
  scenes and not in others. One that still rises at the end is no fault either.
- The current at a plug is counted as the test of USB does it: all of the charge until it first falls below 100 mA.
- `solve` gives up after `STEPS`. Boards whose supply goes on and off quickly (a CNC shield among the 100) miss those scenes, and say so.
- KiCad values such as `0.22` at a capacitor are microfarads (`ecad_roles::value::farads`).

## Known gaps

- The jump at a live plug comes out too low: 29 V where almost 40 V were measured. The contact and the loss of the capacitor are simple here.
- What chips leak below their least voltage is a guess, so the time until a supply is empty is only known roughly. One
  measured board would settle it.
- Few kinds of chips are in `rules.txt`. FPGAs and big processors with five supplies in order are not.
- Slow switches (a transistor with a capacitor at its gate) are taken as quick, so the current at the plug can be too high.
- A program is only tried on chips that run programs here, and only for a moment after each break.
- Nothing of it was measured on a board of our own.
