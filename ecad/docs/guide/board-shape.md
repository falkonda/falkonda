# Shape, size and fixed places

A board often has to fit something: a case that you have already, a panel with a hole for the plug, a rail. Say so before you place the parts, and
everything goes by it. If nothing is given, skip this page: Falkonda finds a good size by itself.

![The board becomes a circle, and grows until all parts have room](../pictures/board-shape.webp)

## Give the board a shape

1. Open the board and press `O`. **Board outline** opens at the right.
2. Click a shape: rectangle, round corners, circle, ring, or an L.
3. Click a number and type the size that you want.
4. Read the line below: "The parts need about …". If it is yellow, the board is too small. **Make room for the parts** makes it just large enough.
5. Click the black button. **Make the board again** places the parts anew for this shape, **Draw it** only draws the edge.

**From the drawing of your case:** click the last sign in the row and choose the DXF file. Every mechanical program can save one. Falkonda takes the
outline and the holes from it.

**By hand:** `D`, `S`, `C` and `Shift D` draw lines, rectangles, circles and arcs. On the layer *Edge.Cuts* they are the edge of the board. The
edge has to be closed, and `F7` says where it isn't.

**What shape is cheapest?** A rectangle below 100 x 100 mm. Many board houses have a special price up to that size, and none for 101 mm.

## Low parts only

Under a lid or a display only low parts have room.

1. Press `O`.
2. Type the room under **Height on the front** and **Height on the back**, for example 5 mm.

Placing keeps to it from now on, and parts that are too tall are named.

## Keep a part where it is

![A chip gets a pin, and stays where it is](../pictures/fix-its-place.webp)

The plug has to be at the left edge, the button where the case has its hole, the lamp in the middle of the front.

1. Drag the part there, or move it with `M` and click.
2. Press `Shift K`. A pin shows that it stays.
3. Press `Shift M`. All other parts go around it.

Under **Place** at the right you can type it, too: an edge ("left edge"), a corner, the middle, or exact numbers. Falkonda writes it into the
schematic, so that a new layout keeps it as well.

`Shift K` again lets it go. `Shift L` is something else: it locks a part against slips of the mouse.

**How many should you fix?** As few as you can: what the case needs, and nothing else. Each fixed part takes away good places for others.

## A module on two rows of pins

An ESP32 board, a Pico or a Nano often sits on two headers. Falkonda sees that from their names, such as `U1A` and `U1B`, or from the nets at their
pins. It puts them as far apart as the module needs, and keeps plugs, buttons and tall parts out from under it. If a module doesn't fit, that
counts as a mistake.

Boards called only "ESP32" are sold in several widths. Then the list of mistakes (`F7`) says *Size of a module is a guess* and draws a line where to
measure. Measure your module from the middle of one row of pins to that of the other:

- **It is right** if the number is the same.
- **Other size** takes yours, such as `22.86 from U1A`. If tracks are there already, it looks for new layouts at once.
- **No module** if the two headers have nothing to do with each other.

## A screw, a display or a finger: 3D models without a part

*Comes after 0.8.1.*

Some things are no part of the circuit, but they need room: a screw with its head, a display on a cable, the finger that presses a button.

1. Choose **Insert 3D model** in the search (`Ctrl K`) and pick a STEP or VRML file.
2. Drag it to its place. At the right you set how far it is over the board and how it is turned.
3. Look at it in 3D (`Alt 3`). Does anything touch?

The file stays inside of the board, so nobody misses it, and KiCad shows it too. Neither the parts list nor the machine that puts the parts on sees it.


## What is printed on it

![The names on the board, all of them and then only some](../pictures/names-on-the-board.webp)

A new board says what to connect where: + and - at a battery, TX and RX at a header, RESET at a button. The words come from the names in your
schematic, so name the nets at your connectors.

Not every part needs its name. Plugs, switches, test points and chips get one. Small resistors and capacitors get theirs too, but if they stand too
close together for that, all small parts on that side go without. The drawing for assembly has all names in any case.

You decide:

| You want | In the window | As a command |
| --- | --- | --- |
| all names, none, or none of small parts | *Make → Silkscreen names* | `ecad names board.kicad_pcb print all` |
| the name of one part, or not | select it, *Printed name* | `ecad names board.kicad_pcb R5 always` |

`auto` instead of `all` or `always` leaves it to Falkonda again.

**Will you solder it yourself?** Then print all names. You will be glad about them when the tenth resistor is in your tweezers.

## As a command

```sh
# a shape and its size
ecad shape board.kicad_pcb "circle 30"

# from a drawing
ecad shape board.kicad_pcb case.dxf

# nothing taller than 5 mm on the front
ecad heights my-board.kicad_sch front 5

# a screw that is 1.6 mm over the board and lies on its side
ecad body board.kicad_pcb screw.step 110,130 --rise 1.6 --turn 90,0

# where a part has to be
ecad fix my-board.kicad_sch J1 left edge

# how far apart two rows of pins are
ecad fix my-board.kicad_sch U1B 25.4 from U1A

# adds and moves printed names on a board that you have
ecad names board.kicad_pcb --fix
```
