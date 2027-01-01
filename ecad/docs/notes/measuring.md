# How exactly a board measures

`crates/bench/src/exact/`, command `ecad exact` (`crates/cli/src/exact.rs`), window `crates/app/src/exact.rs` ("Measurement accuracy",
Alt M, in the list of *Simulate*), lesson `accuracy`. `ecad measure` is something else: distances on a board.

## How it works

- `converter.rs` with `converters.txt`: which chips make numbers, at which pins, and what they measure against. Both: converters and processors.
- `path.rs`: from the pin of the converter back through resistors, amplifiers and chips by formulas (`Fit` of the running board) until something
  holds a voltage, or something comes in (`Start`): a sensor, a resistor that changes, a shunt, a pad of a plug, last a pin of a chip or
  transistor that isn't followed.
- `meter.rs`: which of these starts is measured, and where the number is no longer true (range). Guesses go by the circuit and are
  overruled by the field `Sensor` or `--sensor`.
- `mesh.rs`: a small circuit of its own, solved exactly. One solution backwards (`Reach`) gives the effect of every error at once.
- `errors.rs`: each error times its effect, divided by the slope, is the error in °C, A or kg. Fresh, left after the program was set right at two
  points, by warmth, by age. Together: √3 times the root of the squares, never more than the plain sum. That is 997 of 1,000 if errors are spread
  evenly inside their limits.
- Noise: each source over all frequencies to the converter, with its rate and the mean of samples. The ripple of supplies is that of `noise.md`, also of the supply
  that is measured itself.
- A pin that sees half of the supply that the converter goes by always reads the same. Then the reference in the chip counts, if there is one
  (`inner`, `tells`, `buffer` in `exact.txt`), or it is said (`goes_by_itself`).

## Figures

`exact.txt`, one line for each family, `LEAST~USUAL~MOST`. A figure of `ecad-library` or of the field `Figures` counts before it. `sheet=by_heart`
means that nobody compared it with the data sheet; the command and the window say so for each such chip. **Most limits of processors are by heart**, as
their makers forbid programs to read their sheets. The ESP32 family and the RP2040 are from their sheets. Resistors that say nothing get 1 % and 100 ppm/K, those with wires 5 %.
Ageing is an assumption: resistors move by 0.05 % in their first 1,000 hours (a tenth of their tolerance if that is less), and by the root of the time after that; see `AGES`.

## Compared with published measurements

`crates/bench/tests/exact.rs`. Nothing was fitted to them.

| Circuit | What | Off |
| --- | --- | --- |
| OPA1612, 250 Ω, engrXiv 3552 | noise, 10 Hz to 250 kHz, less that of the instrument | +21 % |
| AD743, 10 MΩ, arXiv 1204.2239 | current noise at 1 kHz | -10 % |
| ADA4898-2, arXiv 2205.06609 | voltage noise at 5 kHz | -29 % |
| OpenPicoAmp-100k, bioRxiv 781260 | noise with 100 pF | +27 % |
| Thermistor and OPA277, doi 10.3390/s18103445 | mean error 5 to 45 °C | -12 %, its largest -17 % |
| Arduino Uno, three boards, Arduino forum | largest error, and after setting right | -18 %, +15 % |
| SenseTemp, MAX31865 with Pt1000, its maker | one step, and the spread of 16 channels | -1 %, +1 % |

Weak in it: the text about the ADA4898-2 can be read as counting both sides of the spectrum, and that reading is used, so it is the weakest. OpenPicoAmp with its input open
is 23 % too low (only printed), and the supply of the thermistor's amplifier isn't named in its article. For the Uno its 5 V are taken as exact. The load of the Pico's own reference (3 % off)
is a calculation of its maker and no measurement.

## Tried on 100 boards of others

The list of `strangers-boards.md`, 1 January 2027: no crash, the slowest took 6 seconds. On 11 of them something is measured, 59 inputs in all. 4 more are not understood, one always
reads the same number. Nobody measured these boards, so that only shows that the answers make sense.

## Traps

- An amplifier at the same wire whose output nobody reads must not limit the range: `only_what_counts`.
- A net behind a resistor at a supply is a supply for the roles, and yet what is measured. `held` in `path.rs` decides.
- Names of nets count: PWM, EN, SEL, ALT, FAULT are never measured, ADC, SENSE, TEMP are even without a divider.
- ADS1115 and its like can measure two pins against each other or each alone. `is_one` decides by whether both lead to one thing.
- A reading of a resistance has no end, so values for it are looked at in the middle of the reading (`where_reads`).

## Open

- Noise from tracks and clocks beside the way isn't in it. It is said in the window.
- Transistors on the way end it, so a current source with one is seen from its collector on.
- Errors of a capacitive or touch input, of I²S and of sensors with a number of their own (a BME280) are not listed.
- Compare the lines by heart with their sheets.
