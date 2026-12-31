# Bigger schematics

A circuit with three parts fits on one page. One with two hundred needs order: blocks that you use again, tables instead of clicking, and a way
to find a signal over many sheets. This page shows the tools for that.

![A supply is made from its numbers and put on the page](../pictures/a-supply-by-its-numbers.webp)

## Use a circuit again

![A finished USB-C input is chosen and stands on the page](../pictures/a-finished-block.webp)

A supply, a USB-C input, a button with its resistor: you draw them once and need them in every project. A block keeps such a piece.

1. Press `Shift B`. **Design blocks** shows those that are ready-made, and yours.
2. Type what you need. For a supply, its numbers are enough: `12V to 3.3V 1A`. Falkonda works out the parts and their values. With the next version you can
   [compare several supplies](power-supply.md) first.
3. Press `Enter` and click where it goes.

**To make your own:** draw it once, select its parts, press `Shift B` and give it a name. You can keep it for all your projects, or turn the parts
into a sheet of their own that stands in this design as a box with pins. Use that box several times, and a change to one changes all. If it already has a finished layout on a board,
[that goes along](place-and-route.md#use-a-finished-layout-again), and comes back with the block.

**When it pays:** as soon as you draw something for the second time. A block that worked on the last board works on this one too.

## Follow a signal through all sheets

![One signal lights up, and its way through the sheets is listed](../pictures/follow-a-signal.webp)

1. Click a wire.
2. Press `S`. **Trace signal** shows its whole way: where it begins, through which sheets and parts it goes, and where it ends.
3. Click a stop to go there.

**When you need it:** a line doesn't do what it should, you took over a design from somebody else, or you want to know what hangs on a supply
before you change it.

You can also open the file of any sheet: the whole design opens, at that sheet. `Page Down` and `Page Up` go through the sheets, `Enter` goes
into one, and `Alt Up` leaves it.

## Change many parts at once

Two ways, for two kinds of work.

**Alike parts:** click one and press `Ctrl Shift A`. **Select similar** takes all with the same value. What you change at the right then changes
for all of them. On the board this works for tracks, vias and texts too.

**All parts, as a table:**

![Three values change at once in the table of all parts](../pictures/table-of-parts.webp)

1. Open **Symbol fields table** with `Ctrl K` and "table". It shows every part of every sheet with its value, footprint and all its fields.
2. Click a cell and type. `Enter` goes down, `Tab` to the right. Drag over several cells first, and all of them change.
3. **New column…** adds a field of your own, such as an order number. The tick under *Fitted* says whether a part is put on the board.
4. `Ctrl Z` takes a change back.

Parts that are alike share a line. Take the tick away at **One line for all that are alike** to see each part. A click on the name of a column
sorts by it, and the field at the top left shows only parts with these words.

**When you need it:** before you order. In the table you see at once that eleven of twelve capacitors have an order number, and that one
resistor is 0603 while all others are 0402.

Cells can be copied to a spreadsheet and back. For more work there, click **Save as CSV…**, change the file, and take it back with
**Open a CSV…**.

## Find and replace

![Every place with VPP is listed, and becomes VCCP](../pictures/find-and-replace.webp)

`Ctrl H` finds words on all sheets and on the board: names of nets, values, names of parts, footprints, and texts.

1. Type what you look for, press `Tab`, and type what to put there.
2. Each line shows a place, before and after. Take the tick away where it has to stay. **Show** goes there.
3. Click the button at the bottom right. It says how many places change.

A net is renamed on all sheets at once and stays one net. Where the new name is that of another net or part, the line says so and has no tick,
because the two nets would be joined. Afterwards `F8` brings the new names to the board.

## One board, several versions of it

![A second version is made, and one lamp is left out of it](../pictures/two-versions.webp)

You sell the same board with and without Wi-Fi, or with two sizes of memory. The copper is the same, only other parts are put on.

1. Press `Shift V`. **Assembly variants** begins with one, the normal board.
2. Add a variant and give it a name.
3. While it is chosen, take parts off or give them another value. Only this variant changes.

The parts list, the positions for the factory and the pictures go by the variant that is chosen.

**When not to use it:** if tracks would have to be different, it is a second board, not a variant.

## Order on the page

- **Tidy up page** (`Shift T`) puts parts and wires in good order. What is connected stays the same.
- **Align** parts: select two or more, and use the row of buttons at the right. Their wires go along.
- `Shift N` numbers the parts anew, without gaps.

## As a command

```sh
# shows it, and --write does it
ecad replace my-board.kicad_sch SDA I2C_SDA

# all parts for a spreadsheet
ecad table my-board.kicad_sch parts.csv

# shows what you changed there, and --write takes it over
ecad table my-board.kicad_sch --from parts.csv

# align parts
ecad line-up my-board.kicad_sch left R1 R2 R3
```
