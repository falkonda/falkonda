# How long a battery lasts

`ecad battery BOARD`, in the window *Battery life* (Alt B, in the list of *Simulate*). The board runs from its battery with its real
program. It says how many days that gives, what the board takes awake, asleep and while it sends, which part takes the most, and what
would help most. When one needs it: before the first board is made, and when a battery is empty sooner than thought.

| File in `crates/bench/src/` | |
| --- | --- |
| `drain/asks.rs` | The whole way from a board to the answer, for the command and the window alike (`Drain::of`, `Bench::lasts`) |
| `live/watch.rs` | Lets the board run until it has slept and woken a few times, and sees in what rhythm (`Rhythm`) |
| `live/tally.rs` | Counts the charge through each element, apart for awake, light sleep and deep sleep |
| `drain/flows.rs` | Follows each current back to the battery |
| `drain/mod.rs` | Who takes how much, days, and what would help |
| `drain/drain.txt`, `read.rs` | What chips, regulators and lamps take at rest, each line with its source |

## How it works

- **All that a battery gives goes to ground in the end.** So whatever leads a current to ground is what takes it. Behind a linear
  regulator one ampere is one of the battery, behind a switching one less or more, by what goes in and comes out there (`Gains`). All of them
  together are what the battery gives; a test holds that.
- **Processors** tell what they take by what they are at (`Phase`): computing, waiting, light sleep, deep sleep, radio listening, radio
  sending. The figures are those of their data sheets, see [processors](processors.md) and [esp32](esp32.md).
- **Other chips** go by `drain.txt`. A chip that is not there counts as if it always worked, is named under "Not known", and takes its field
  `Load` (`5 uA`). A regulator without a line counts nothing for itself, and that is said too.
- The time until the first sleep is the start and is told apart. Then rounds count, from falling asleep to falling asleep the same way.
  Three rounds and ten seconds are enough. A long sleep in which nothing changes is leapt over (`Host::leap`), so an hour asleep takes no hour.
- **Nothing small is left out here.** The running board of F11 leaves out resistors at quiet pins, as nobody sees them. `Bench::is_exact`
  keeps them, as a divider of 400 kΩ is a tenth of what a sleeping board takes.
- Days: the charge of the battery (`ages::empties`, with what it loses by itself; a coin cell gives less to a large current), without the part that is
  left when the first supply gets too low with all chips at their most (`Bench::fade`).
- The battery: a holder, a plug for a cell, or a net by `--from`. What it is stands in its field `Battery` (`LiPo 1200 mAh`, `CR2032`, `3xAA`),
  in its value, or behind `--battery`.
- A program that goes wrong, never starts, or uses something that isn't simulated is named under "Not known", since that current is missing.

## Against boards that others measured

Three boards of Adafruit, built from their public files, each with Adafruit's own test program (`ESP32_sleeptest`, compiled with version 4.0.0 of
the Arduino core), and an ATmega328P with nothing but its quartz (Nick Gammon, gammon.com.au/power). Nothing was set to fit but where it says so.

| Board | | Measured | Here | |
| --- | --- | --- | --- | --- |
| Feather ESP32-C6 | awake | 33.4 mA | 25.0 mA | −25 % |
| | light sleep | 353 µA | 283 µA | −20 % |
| | deep sleep | 72 µA | 86 µA | +20 % |
| Feather ESP32 V2 | awake | 40 mA | 34.7 mA | −13 % |
| | light sleep | 1.1 mA | 866 µA | −21 % |
| | deep sleep | 70 µA | 75.5 µA | +8 % |
| QT Py ESP32-C3 | awake | 20 mA | 20.9 mA | +5 % |
| | light sleep | 500 µA | 485 µA | −3 % |
| | deep sleep | 290 µA | 360 µA | +24 % |
| ESP32 joined to Wi-Fi and idle | on average | 31.1 mA | 34.9 mA | +12 % |
| ATmega328P, 5 V, 16 MHz | computing | 15.2 to 16.1 mA | 15.1 mA | set to fit |
| | deep sleep with watchdog | 6.54 µA | 6.1 µA | −7 % |

Sources: learn.adafruit.com, "Low Power Use" of the ESP32-C6 Feather, "Power Management" of the ESP32 Feather V2, "Low Power Usage" of the QT Py ESP32-C3. Wi-Fi:
Espressif, ESP-IDF 5.5, "Low Power Mode in Wi-Fi Scenarios" (modem sleep, 160 MHz, DTIM 1, the chip alone); here the chip on the Feather V2 with a program of the Arduino core.

**Where a current comes out too small, the days come out too long.** That is so for seven of these twelve, by a quarter at most, and the page says it.
What is known of the differences:

- C6 awake: what was measured fits the line of the data sheet with the clocks of all parts on (28 mA). The program made today switches most of them
  off. Which version of the core was measured isn't told, so this wasn't changed.
- C6 asleep: the board carries an AP2112 or an RT9080, by what could be bought. 55 µA of the 86 are the AP2112; an RT9080 takes 2 µA.
- C3 asleep: 300 µA are the colour lamp, by the sheet of an SK6805. Lamps of one name differ.
- ATmega328P: its data sheet is for a clock from outside. At 16 MHz real ones take half as much again, so 0.55 mA more for each MHz above 8 was
  added. SparkFun's 14 mA and the 3.7 mA of two others at 8 MHz and 3.3 V, which weren't used for it, fit within a tenth. While it only waits (idle)
  Gammon measured 15 mA, and here it is 7: too little by half, and nobody knows why.

These boards found four mistakes that are repaired: pins that ESP-IDF lets go of in light sleep still led a current (`pins.rs`, the bit `SLP_SEL`),
a second sleep of the first ESP32 ended at once, the radio of the C3 counted while it was off, and the bare ESP32-C3 was taken for a converter because of
its coil at VDD3P3.

## Weak

- **Sending over Wi-Fi was not compared**, only being joined. Sending goes by the figures of the data sheets, and a router that is far away costs more.
- Figures of chips at rest are few. AHT20 was written down from memory and is told as such (`, by heart` in `drain.txt`).
- What a chip takes depends on what its program told it. A sensor counts as resting only if it does so by itself; one that must be told to sleep
  counts as working ("works until its program tells it to sleep").
- Age and cold of a battery are not in it, and a lithium cell is taken as emptied to the end that its supply allows.
- One processor rules the rhythm. With several, the board is asleep when all of them are.
- MicroPython has to be loaded once by F11 or `ecad live` first.

## Checked by

`crates/bench/tests/drain.rs` (a program of 29 instructions that sleeps by its watchdog, a divider, a chip that nobody knows), `crates/cli/tests/battery.rs`,
`crates/app/tests/app/battery.rs`. The measured boards are not in the repository, as their programs are built from libraries of others.
