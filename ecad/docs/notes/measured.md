# Measured beside simulated

Crate `ecad-measured` (reading, lining up, reasons, buses), `crates/bench/src/measured.rs` (the running board recorded for it), window
`crates/app/src/measured.rs` ("Compare with a measurement", list of *Simulate*, or a dropped file), commands `ecad measured FILE` and
`--measured FILE` of `live`, `simulate` and `first`. What is said comes from the crate, for both.

## How it works

- `table.rs`: no list of formats. The table is found from the middle of the file, what stands above it is searched for names, units,
  steps and factors. `maker()` only gives the name that is shown. `words.rs` numbers, `sigrok.rs`, `vcd.rs`, `sound.rs`.
- `curve.rs`: even steps or own times; linear between samples, or holding (logic).
- `line_up.rs`: normalised correlation by FFT over all channels at once, then exact shift and pace. A channel with the name of a net
  has no choice. Pace is only told if it clearly helps.
- `why.rs`: what the shape says (slower, lower, a probe at 10x, ringing). At a pull-up resistor the rise gives picofarads.
- `cause.rs`, in crate `simulate`: circuits only. Simulates again with other values of each part and more capacitance at the nets that were measured, until
  the rest is least; the shift is found anew each time, as a slower edge looks like a later one. A wrong part can make a net look like
  the next one, so similar nets are tried too (`explained`). Steady supplies only: compared with switching on (`switched_on`, `uic`).
- `bus.rs`: UART, I²C and SPI without settings. I²C data may change up to 5 % of a clock turn too early, as both can fall within one sample.
- The board is recorded from plugging in. If nothing fits well (less than 90 % alike) it goes on for up to 3 s of its time.

## Checked

| What | Result |
| --- | --- |
| Made-up shift, scale, noise and pace (`tests/line_up.rs`) | found within 1 % |
| A changed capacitor in a filter (`crates/simulate/tests/cause.rs`, `crates/cli/tests/measured.rs`) | named, its value within 1 % |
| Heads of 13 makers with the same curve (`tests/files.rs`) | same curve from all |
| 60 damaged variants of each of 23 files | all end in a curve or a sentence |
| 31 real CSV files, 29 of Rigol and 2 of Rohde & Schwarz (from RigolWFM, BSD-3, not in the repository) | all of Rigol open, 0.7 s at most, one with 700,000 noisy values 2.9 s. The 2 of Rohde & Schwarz came without the file with their times (`NAME.csv` beside `NAME.Wfm.csv`), and that is said |
| I²C, SPI mode 3, UART 19200 with even parity against sigrok-cli 0.7.2 | same bytes |
| The demo board with an STM32, 60,000 samples of each of 3 channels, made from its own simulation with slower edges | both bus lines found without names; 1 s for the command |

Only the files of Rigol, one of Rohde & Schwarz and those of sigrok were really written by such programs. The heads of the other makers
in the tests are made after manuals and what is known of them. **No real board was measured for this yet.**

## Known gaps

- Files that only the maker's program reads (`.wfm`, `.isf`, `.trc`, `.sal`, `.psdata`) aren't read.
- On a running board no other values are tried, only the shape is judged: each run takes seconds.
- A steady voltage can't be found by itself; somebody has to say where it was.
- What was measured after a button was pressed fits only if the button is set the same on the simulated board.
- The capacitance of the tip isn't taken off.
- CAN, 1-Wire, I²S and USB aren't read out.
