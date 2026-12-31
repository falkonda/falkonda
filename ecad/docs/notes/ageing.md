# What ages, and when

`ecad ages BOARD`, in the window *What ages, and when* (Alt A, in the list of *Simulate*, and in *Power and heat* below the
capacitors). It tells in years what wears out or gets empty first, and what would help: contacts of relays, bearings of fans,
motors, lamps, LEDs, batteries, memories, plugs, buttons, knobs, and the capacitors of `life.rs` beside them.

| File in `crates/bench/src/ages/` | |
| --- | --- |
| `rules.rs` | The formulas, each with its source and the data sheets that it is tried against |
| `ages.txt` | What data sheets promise, by names of parts, with the source of each line |
| `read.rs` | Reads `100000 at 10 A`, `57500 h at 40 °C`, `20/day` |
| `mod.rs` | Which parts wear out, what they bear in the simulation, and the list |

## How it works

- A number needs what the maker promises and what the part has to bear. The first comes from the field `Life` (and `Capacity`),
  else from `ages.txt`. The second comes from the simulation: warmth, volts of lamps, amperes of batteries.
- **What a relay switches is simulated.** Each contact is closed once and its current read, in normal use and with all chips at
  their most. Nothing there (below 1 mA)? Then the most that it is made for is taken, and the list says so. The field
  `Switches` (`3 A`, `2 A motor`, `0.5 A lamp`) counts more.
- **How often** something is used only a person knows: field `Used`, or `--often K1=20/day`. Without it the answer is a number
  of uses, and how often a day that would be for ten years. By the day, week or year it counts however long the board is on, by
  the hour or shorter only while it is on (`Often`).
- **The running board counts too** (`Live::worn`): switchings of relays, and writes to the same place of a memory, in chips on a
  bus and in the flash and EEPROM of processors. `--run 10` uses it, and the window offers it after F11.
- `Ages` holds what is known, `Habits` how the board is used. So other hours a day need no new simulation.
- In the window all but the hours goes into the fields of the part, on the board and in the schematic. It can be taken back.

## Never guessed in silence

A part without data stands under "Not known" with its name, the reason and what to write into which field. Memories and
processors whose makers don't let programs read their data sheets are named there too. `usual` in `ages.txt` marks what one part
says for all of its kind (USB sockets, jacks, small buttons), and the list calls it that.

## Never too long

Somebody trusts these numbers, so where one may be off, it is too short. A rule may only lose against a data sheet: its test uses
`below`, which fails as soon as a result is above the sheet. Keep that for each new rule.

| What | Rule | Against data sheets |
| --- | --- | --- |
| Contacts | MIL-HDBK-217F, 13.1: wear grows with exp((S/0.8)²), S/0.4 for coils, S/0.2 for lamps. Of what less current gains only 0.6 is counted (`GAIN`) | Panasonic JW from 30,000 at 10 A: 60,600 at 5 A, the sheet has at least 100,000. Curves of Hongfa HF46F and Finder 40.31, read by eye: 7 to 33 % below |
| Contacts above 30 V of direct current | no number, unless the sheet has one for as many volts: `100000 at 0.3 A 110 V DC` | |
| Fans | Booser: 1.5 times shorter for each 10 °C more, 1.25 times longer for less | ebm-papst 4414 H −7 %, Sanyo Denki 9GA0312P3K001 −11 % |
| Lamps | volts to the power of 12 below their own, of 16 above | only their own rule |
| LEDs | Arrhenius between two told temperatures (TM-21), nothing gained below | Cree XP-G4 lies between |
| Coin cells | what they give and 2 % a year, at most 10 years. The quicker they are emptied, the less is in them | Panasonic CR2032: −3 % at 15 kΩ, −23 % at 2 kΩ, even at 10 mA |
| Batteries that are charged | charges of the maker, and calendar ageing by Werner and others 2021, nothing gained below 40 °C, where it was measured | the paper's own cell at 60 °C |
| Memories | the number of their sheet, at 85 °C only 0.3 of it | ROHM BR24H64: at its own temperatures |
| Plugs, buttons | the number of their sheet. Jacks and buttons without a name get half of what a known one has | |

## Traps and what is missing

- Most relay sheets give one number without its current. Then the smaller one stands in the table.
- **What still can be too long:** a motor or lamp at a relay that no name of a net gives away. The list says that it counted for
  neither, and what to write into `Switches`. Taken as a motor, each unknown relay at its full current would last a hundredth.
- Motors, and what only has a field `Life`, are taken as told, whatever they have to bear.
- A battery that is charged is taken as full all the time, the worst for it.
- Fans, batteries and motors at a plug are taken at the air around the board.
- Wear levelling: the running board counts the place that is written most, so it is seen only if the board runs for long enough.
- Capacitors go by the rules of their makers (`life.rs`), not by this table.
- Nothing here was measured on a real board of ours.

Tests: `rules.rs`, `read.rs`, `crates/bench/tests/ages.rs`, `crates/app/tests/app/ages.rs`, `crates/cli/tests/ages.rs`.
