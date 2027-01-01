# Our numbers against real boards

State: one table holds what others measured on real boards and published, beside what we say of the same board. Every page that shows such a
number takes its sentence "usually … off, at worst …" from this table, so nothing has to be written twice.

| File | |
| --- | --- |
| `crates/bench/src/measured.tsv` | The table: 45 boards with the address of their files, each value with its source |
| `crates/bench/src/trust.rs` | Reads it. `usual(kind)`, and `says(kind)` for the command |
| `crates/app/src/sure.rs` | The same sentence in the window |
| `crates/compare/src/measured.rs` | Gets the boards, imports them, and works ours out anew |
| `crates/bench/src/asleep.rs`, `asleep.txt` | What a board takes asleep, before there is a program for it |

    ecad-compare --measured FOLDER [--only asleep,buck] [--write crates/bench/src/measured.tsv] [--note docs/notes/measured-boards.md]

`ECAD` names the command `ecad`, which reads the Eagle and Allegro files. Without `--write` it only prints. Lines with `by` are worked out by the test
or note that is named there. Build again after `--write`, as the table is in the program, and only then use `--note`. Whoever changes a
model of a chip, a regulator or the air should run it once: it takes half a minute.

The boards aren't in the repository. They belong to others; the links are all it needs.

## What is weak

- **Asleep.** Where nobody wrote a current down we guess 3 µA for a chip. XIAO ESP32S3 Plus and RA4M1 take four to five times what we say, and the files don't
  tell why: the data sheets of their chips give our number. So a time that a battery lasts can come out several times too long. The command and the page mark each guess.
- **Lamps with a chip inside.** SparkFun tells 65 mA for ten APA102 at full white and 3.3 V, and allows 40 mA for each on the same page. We say 610 mA. Both can't be true; we stay with the data sheet, as a supply
  has to bear it. At 3.3 V the blue and green ones surely get less than at 5 V, which we don't calculate.
- **Ripple at outputs** comes out at a quarter to a half of what was measured. An oscilloscope sees the spikes of each switching too, and we only have the slow part.
- **Warmth**: on small boards right within a fifth mostly. The two with the AP3429A come out twice as warm as their picture shows at small currents. Losses of that chip are a guess by its family.
- "Not fitted" that only the schematic says isn't known if the board doesn't say it as well (XIAO ESP32C6, R22 and R23: 200 µA more).

## What nobody published

Looked for and not found with files that one may use: how long supplies take to start, how steep edges are, how loud a buzzer is, how fast a motor turns, and how much voltage is lost in
copper. Those pages say that they were never compared. Left out: reports of Richtek, whose terms forbid programs to fetch anything; the 5 V board with the AP63357, which was measured under a heat
sink, and we have none; currents with the radio off, as our "awake" has it on.

## Mended by it

- Small radio boards had currents through turned diodes, closed jumpers that counted as open, and charger chips that fed backwards.
- A converter whose voltage nobody knew was fed 5 V from its own output plug, and its board came out at 1,000 °C.
- A plug called `CON_PICO` counted as the Pico that goes into it, and switched the regulator of the real one off.
- Chips with Wi-Fi counted less than they take just for listening (100 mA for the ESP32, 80 mA for the C family).
- A small servo that moves nothing took 250 mA, now 110 (FS90 by its data sheet; 70 measured). Coils of usual buzzers go by the names of their makers.
- Converters lose by their input voltage, and wires at the plug and the air around small boards cool them.

## All of it

<!-- from here on by `ecad-compare --measured` -->
<!-- to here -->
