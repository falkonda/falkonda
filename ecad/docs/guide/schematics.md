# Schematics

| To | Press |
| --- | --- |
| place a part | `A`, then search for a name, a value or what it does |
| draw a wire | `W`, then click one pin and the other; it keeps off other parts and wires |
| place ground or a supply | `P` |
| name a net | `L`; wires with the same name belong together |
| set a value | `V`; a resistor without one is asked for before the board is made |
| mark a pin as unused | `X` |
| number all parts | `Shift N` |

## Let Falkonda draw the boring parts

**Application circuit** (`Shift A`) adds the capacitors and resistors that belong around a chip, already
wired. It says why, and how sure it is:

```text
$ ecad around weather-station.kicad_sch
U5 pin 2 VCC: capacitor 100nF to ground
  feeds the short bursts of current that the chip takes; put it right at the pin
  72% sure: 51 of 75 open designs with a pin of this name have it
```

`ecad around FILE --add` draws them.

**Connect the power** is offered when a chip takes power but nothing feeds it. It draws one connector for all
such supplies, the ground symbols and all wires. `ecad feed FILE --add` does the same.

**A regulator feeds what fits.** Put an AMS1117-3.3 and an ATtiny85 on a page and draw what each of them needs:
the chip gets +3V3 from the regulator, and a line says so: "U2 runs from U1 (3.3 V)". An ESP32 beside a 5 V
regulator is not joined, as it takes 3 to 3.6 V, and Falkonda says that too. It knows the common chips from
their datasheets. For others it asks you to look, and never guesses.

**Add its memory** is offered for an RP2040 or RP2350, which starts from a flash chip beside it. One click draws
that chip with all its lines and parts.

**Mark all** says of all other open pins of a chip that they stay unused.

## Power supply designer

*Schematic → Power supply designer* works out a supply from what you type:

1. Type what goes in and what shall come out: `12 V battery, 5 V at 3 A, quiet`, `usb to 3.3V 500mA` or
   `9-15V to 1.8V 1A small`. Words that count: quiet, cool, small, cheap.
2. Two or three finished supplies stand side by side, with their efficiency, heat, ripple, size and price class. Click one, or
   go through them with the arrow keys. Below is why each part has its value, and what you have to check.
3. **Put it on the page** adds it as a block with a page of its own. Connect its pins VIN and VOUT.

When you update the board (`F8`), its parts come with a finished layout: the capacitor at the switch and the chip
closest to each other, wide copper where much current flows, and vias down to the ground.
This comes with the version after 0.7.0.

All numbers are worked out from the makers' data sheets. The coil is taken as a usual one of its size, so compare the
one you buy with the two limits that stand there. What can't be done says why, and never offers a chip whose data
sheet was not read.

The next version brings more kinds: up and down in one (`3-5.3 V to 3.3 V 0.8 A`, from a lithium cell), up to 6 A, and with the
word `quiet` a linear one behind a switched one, which leaves about a tenth of the ripple or less.

```text
ecad block my-board.kicad_sch ready supply "12 V battery, 5 V at 3 A, quiet" --try
```

## Loop stability

*Simulate → Loop stability* looks at each switched supply in your schematic, also at those you drew yourself. It comes with the
next version.

- A **tick** is calm. A **!** can swing when the load jumps. A **?** means that the chip's data sheet doesn't say enough. Falkonda
  then says that the margin is not known, and compares coil and capacitors with those in the data sheet.
- Three curves show the gain, how many degrees are left until it swings, and the output while more current is drawn.
- **Change these parts** puts in the values that calm it. In green you see what they do, before you click. `Ctrl Z` takes it back.
- It counts with the whole input range and the highest current of the chip, until you type yours. For a chip it doesn't know,
  type five numbers of its data sheet.

Against seven loops that others measured it was off by 15 % in frequency and 6° on average. Before you build many, measure one.

```text
ecad supply my-board.kicad_sch --in 9-15 --current 2
```

shows the same table, and without `--try` it puts the first one on the page (`--chip NAME` takes another).

## Order

- **Tidy up page** (`Shift T`) puts parts and wires in good order. What is connected stays the same.
- **Blocks** (`Shift B`) are circuits to use again, also in other projects and
  [with their finished layout](place-and-route.md#use-a-finished-layout-again). A USB-C input and [supplies](#power-supply-designer) are ready-made.
- **Trace signal** (`S`) shows its way through all sheets.
- **Open the file of any sheet** and the whole design opens, at that sheet.
- **Variants** (`Shift V`) are the same board with other parts on it.

## Find and replace

`Ctrl H` finds words on all sheets and on the board: names of nets, values, names of parts, footprints, and texts.

1. Type what you look for, press `Tab`, and type what to put there.
2. Each line shows a place, before and after. Take the tick away where it has to stay. **Show** goes there.
3. Click the button at the bottom right. It says how many places change.

A net is renamed on all sheets at once and stays one net. Where the new name is that of another net or part, the line
says so and has no tick, because the two nets would be joined. Afterwards `F8` brings the new names to the board.

As a command: `ecad replace my-board.kicad_sch SDA I2C_SDA` shows it, and `--write` does it.

## Change many parts at once

Select a part and click **Select similar** (`Ctrl Shift A`), for example all with the same value. What you change at the right then
changes for all of them. On the board this works for tracks, vias and texts too.

## All parts in a table

**Symbol fields table** in the list of all commands shows every part of every sheet, with its value, footprint and all its fields.

1. Parts that are alike share a line. Take the tick away at **One line for all that are alike** to see each part.
2. Click a cell and type. `Enter` goes down, `Tab` to the right. Drag over several cells first, and all of them change.
3. **New column…** adds a field of your own, such as an order number. The tick under *Fitted* says whether a part is put on the board.
4. `Ctrl Z` takes a change back.

A click on the name of a column sorts by it, and the field at the top left shows only parts with these words. Cells can be copied
to a spreadsheet and back. For more work there, click **Save as CSV…**, change the file, and take it back with **Open a CSV…**.

As commands: `ecad table my-board.kicad_sch parts.csv` writes the table. After you changed it,
`ecad table my-board.kicad_sch --from parts.csv` shows what is new, and `--write` puts it into the schematic.

## Mistakes

```sh
ecad erc my-board.kicad_sch        # electrical check
ecad mistakes my-board.kicad_sch   # swapped lines, missing pull-ups, levels that are too high, battery plugs that can be swapped
```
