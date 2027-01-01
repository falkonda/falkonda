# A board that doesn't work, and a multimeter

`ecad troubleshoot BOARD`, in the window **Troubleshoot** (*Make*). Engine: `crates/bench/src/hunt/`; command `crates/cli/src/troubleshoot.rs`;
window `crates/app/src/troubleshoot.rs`, which shares the marks of both tips with `switch_on.rs`.

Beside it stand `ecad first` (a new board is switched on step by step: every supply once, in order) and `ecad broken` (what each fault does to
the others). This one begins with a board that is known to be bad, and asks as little as it can.

## How it works
- `faults.rs`: every part missing or open, every joint of a chip or plug loose, neighbours joined by solder, parts turned round, two- and three-legged
  ones too, values from another reel, two parts swapped, chips and regulators dead. Each has a weight before anything is measured.
- Each of them is simulated with power (`trial.rs` settles the board again) and without (`cold.rs`, a net of resistors with its lowest and its
  highest value, solved once and then bent by Woodbury's formula for each fault; `clamps.rs`, the diodes inside of chips that the range for diodes
  shows).
- A place (`Place`) is volts on a net, ohms between two nets, the range for diodes, or ohms from a leg to its net. For each it is known what a good
  board shows and what each fault changes, as a range with a soft edge, and how much of it is unknown (`vague`: what programs drive, what floats).
- `judge.rs`: Bayes over all faults. Each reading may be a slip with 3 %, so one wrong reading never rules anything out for good; a second look at the same place
  is asked for when that tells more than a new place. Next comes the place that tells the most bits. A leg is harder to touch, and the power
  isn't switched for nothing, so these count a little less.
- `told.rs`: what somebody sees without a meter (nothing works, this lamp is dark) is worth as much as several measurements.
- What is looked at together is one line (`Line`): a part that is open, turned or wrong. Where no single joint of a chip is likely but the
  chip is, `Hunt::around` names the chip.

## How good it is
Measured with `crates/bench/examples/hunts.rs`: 20 faults hidden in each board by chance (`practice.rs`), told one thing that
fails, at most 8 measurements, every resistor, supply and load off by its tolerance, pins driven by programs at random, the meter 1 % off.

Boards are taken from `crates/compare/strangers.tsv` by a fixed rule: the first ten in the list that have a supply, no mains and 15 parts or more.

| | Boards 1 to 12 of the list, misses looked at after the first run | Boards 23 to 36, never looked at |
| --- | --- | --- |
| The real one among the first three | 164 of 200 (82 %) | 178 of 200 (89 %) |
| First | 145 | 166 |
| The part where most is, is the right one | 172 | 179 |
| One reading 5 % off | 327 of 400 | 357 of 400 |
| One reading simply wrong | 472 of 600 (79 %) | 520 of 600 (87 %) |
| One simply wrong, 4 more measurements | 484 of 600 | 530 of 600 |
| Told nothing about what fails | 78 of 200 | 101 of 200 |
| It says "found", and it is | 118 of 124 | 132 of 137 |

The goal was 90 %. By kind, both together: turned 85 of 88, dead 59 of 64, part open 24 of 27, another value 68 of 78, joined 64 of 85, loose joint 42 of 58.
The first run on boards 1 to 12 said 150: in the test the board was fed at another plug than the one that is told. That was the only change after it.
Boards with large chips are the hard ones (882 parts: 12 of 20). Time before the first question, on four cores: under 1 s for 50 parts, up to a minute for 400 to 900.

## What it doesn't know
- The hidden faults come from the same simulation that looks for them. Values, loads and readings differ, the kinds of faults don't. No
  real broken board was measured yet.
- Faults that nobody would notice, such as one of ten capacitors missing, are not hidden in the tests.
- One fault at a time. With two it finds the one that changes more, and then begins anew.
- A loose pin of a chip with many pins shows nothing but at the pin itself. Eight measurements can't tell 100 pins apart, so it names the chip.
- Two nets joined by solder show the same wherever they are joined. It names the closest pads first.
- Data lines, crystals and programs: a meter can't see them. It says so when all else is ruled out.
- Mains: nothing is measured with power, always.

## Traps
- The board has to be fed as the hunt says (`Hunt::unplugged`). Another choice of plugs once made every second fault of one board look like a dead supply.
- Nets that a program drives show anything between ground and their supply. Without `in_hands` a lamp that a program keeps dark is a fault.
- A reading above 2 MΩ is the same as OL. Meters differ there.
