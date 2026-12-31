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
sheet was not read. Input voltages that can be above and below the output are not possible yet.

```text
ecad block my-board.kicad_sch ready supply "12 V battery, 5 V at 3 A, quiet" --try
```

shows the same table, and without `--try` it puts the first one on the page (`--chip NAME` takes another).

## Order

- **Tidy up page** (`Shift T`) puts parts and wires in good order. What is connected stays the same.
- **Blocks** (`Shift B`) are circuits to use again, also in other projects and
  [with their finished layout](place-and-route.md#use-a-finished-layout-again). A USB-C input and [supplies](#power-supply-designer) are ready-made.
- **Trace signal** (`S`) shows its way through all sheets.
- **Open the file of any sheet** and the whole design opens, at that sheet.
- **Variants** (`Shift V`) are the same board with other parts on it.

## Numbers of parts and order of pages

*Comes with the version after 0.7.0.*

**Annotate** (`Shift N`) also writes the numbers your way: `R001` with leading zeros, `R201` or `R2.1` for the first
one on sheet 2. New parts go on in the style that a design has. As a command: `ecad number FILE --digits 3`, `--dotted`.

Drag a sheet up or down in the list on the left to change the order of pages. Click a sheet and type under **Page** to
give one page any name. **Renumber sheets** makes them 1, 2, 3 again. As a
command: `ecad sheets FILE`, `ecad sheets FILE in-order`, `ecad sheets FILE Power 2`.

## Where else is this net?

*Comes with the version after 0.8.0.*

Click a wire or a label. Thin lines lead to all other places on the sheet that belong to it by name alone. **Ratsnest** (`K`)
shows these lines for every signal, and hides them again. Supplies such as ground show theirs only while they are selected.

## Two nets as a pair

*Comes with the version after 0.7.0.*

USB, CAN, Ethernet and other fast signals run over two lines that belong together. Click a wire of the first net, click
one of the second while you hold Shift, then choose **Define differential pair** in the list of **Schematic** or with
a right click. Falkonda names them alike, such as `USB_P` and `USB_N`, and changes every label that has the old name. By these names the
autorouter lays them side by side, and KiCad knows the pair too. As a command, the positive one first:
`ecad pair my-board.kicad_sch CANH CANL CAN`.

## Grounds that meet at one place

*Comes with the version after 0.7.0.*

Choose **Net tie** in the list of **Schematic**. Tick the nets, such as `GND`, `AGND` and the shield, and press **Draw it**.
Falkonda draws a small part made of copper. The nets touch in it and nowhere else, and the check of the board
finds every other place where they would. For currents of several amperes choose **For amperes**. As a command:
`ecad tie my-board.kicad_sch GND AGND PGND`.

## Names of buses

*Comes with the version after 0.7.0.*

`D[0..7]` stands for eight nets. Falkonda knows shorter names than KiCad: `D[0..3]_P`, `L[0..3]{+ -}` for four pairs, or
`M[0..1]_[0..3]`. While you type you see which nets they are, and in the file they are written out, so KiCad reads them.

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
