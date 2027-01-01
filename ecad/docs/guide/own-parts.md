# Make your own parts

Sooner or later you need a part that no library has. The quickest way is its data sheet: Falkonda reads the PDF and makes symbol, footprint and
3D body. This page shows that first, then how to draw both by hand, and how to share them.

![A part is made from the pins and sizes of its data sheet](../pictures/a-part-from-its-datasheet.webp)

## From its data sheet

1. Click **Schematic** at the top, then **Part from datasheet**.
2. Drop the PDF on the window. Falkonda finds the table of pins and the drawing with the sizes. Or type them, as in the film.
3. Compare: does each number in the list say what the data sheet says? The picture beside it changes while you type.
4. Save it. From now on it is in the search of `A`, in all your projects.

**Look closely at two things:** which corner pin 1 is in, and whether the drawing is seen from above or from below. Makers draw both.

As a command: `ecad parts read SHEET.pdf` makes the part, and `ecad parts read SHEET.pdf --look` lists what to look at.

## Draw a symbol

![The symbol editor with a chip of four parts](../pictures/a-symbol.webp)

Select a part in the schematic and press *Change its symbol*, or choose *Schematic → Symbol editor* to start with an empty box.

1. Choose *Pin* and click an edge of the box, then type its name. What it does (input, supply, ground) follows from the name, and you can change
   it on the right.
2. Drag pins and shapes to move them, or use the arrow keys. `R` turns, `Delete` removes, `Ctrl Z` brings back.
3. Press *Arrange the pins for me*. Supplies go to the top, grounds to the bottom, inputs left and outputs right.
4. Save it.

**Several units in one part**, such as the four amplifiers of an LM324? The arrow at the top right shows the next one. Drag its name and its value to
where they stand best on this unit, and the others stay as they are. That helps with large chips, where each unit has another shape. *After 0.8.0*

Drag a frame around several things, or hold `Shift` while you click, to change them together.

**Why the order matters:** pins in the order of the chip make crossing wires. Pins by what they do make a schematic that one can read.

Two pins can't have the same number, and what would not work is said in red below the drawing. All parts in the schematic that had the old symbol
get the new one, unless pins moved: then their wires would end in the open, so they keep the old symbol, and Falkonda tells you which.

## Draw a footprint

![The footprint editor with the pads of a chip](../pictures/a-footprint.webp)

Select a part on the board and press *Change its pads*, or choose *Schematic → Footprint editor* to start with an empty one. If your part comes in
a usual package, *Part from datasheet* is faster.

1. Draw one pad and type its size on the right.
2. Select it, say how many copies and how far apart, and press *Copy, and count on*. That makes a whole row.
3. Do the same for the other side.
4. Press *Draw the free room for me*. That is the line inside which no other part may stand.
5. Save it.

**How large is a pad?** The data sheet has a drawing for it, often called "recommended land pattern", on the last pages. Take that and not the size
of the leg itself: solder needs room to climb up.

More that you may need:

- **Several pads at once:** what you type goes to all pads that you selected. A single line has points at its ends to drag.
- **Numbers:** *As a chip* counts down the left side and up the right one, *Row by row* also takes `A1`. *As chosen* follows the order in which
  you selected the pads.
- **Pads of any form:** draw a *Shape* on *Copper* over a pad, select both and press *Join with the pad*.

Pads that would touch, or a hole that eats its pad, are said in red. All parts on the board that had the old footprint get the new one, in the
schematic too. Locked parts keep the old one.

**Check it with paper:** print the board in its true size (`Ctrl P`) and lay the real part on it.

## Share your parts

*Schematic → Part libraries* shows what you added. It loads packs of others and makes one of yours, such as for a team. Your projects keep a copy
of the parts they use, so they open anywhere, also in KiCad.

**Give one to everyone:** the [public collection](https://github.com/falkonda/parts) lives from this.

1. Choose *Schematic → Share a part*.
2. Say who makes it, where its data sheet is and what it is. Falkonda looks for mistakes, such as a pin without a pad.
3. **Give it** puts a small file among your downloads and opens a page. Drop the file there and press the button. You need a free account at
   GitHub, but no Git.
4. A program checks the part again, then a person looks at it.

Compare each pin with the data sheet before: no program can see that two names were swapped. Give only what you drew yourself or made with
Falkonda, since files of part sites and makers may not be handed on.

## One library for a team

Several people use the same parts, without a server and without an account. All it needs is a folder that all of you can open, or a git repository.

1. Click **Schematic** at the top, then **Team library**. Choose the folder or paste the address, and write your name. The first one gives the library a name, such as
   "Lab". The others choose the same place.
2. Click **Add your parts…** and tick what the others should have. They go along with their footprints and 3D bodies.
3. From now on these parts stand in the search of `A`, for all of you.

The list says who changed which part and when. **Approve it** tells the others that you checked one. If it is changed later, that mark is gone until somebody looks again.

| What happens | What Falkonda does |
| --- | --- |
| a part was changed | each design with the older one says so. **Take it in** changes all parts of that kind; places, order numbers and names stay |
| two people changed the same part | both changes are put together. If both changed the very same thing, the list says **Look at it**, and you choose |
| the network is gone | you go on working with your copy, and your changes go out later |

```sh
ecad parts team join /shared/parts --name Lab --as Anna
ecad parts team put My_Parts:XY1234
ecad parts team approve XY1234 --note "Pins checked"
ecad parts team newer board.kicad_pcb --write
```

## As a command

```sh
# make a part from a data sheet
ecad parts read SHEET.pdf
ecad parts edit AP2112K-3.3 --pin 3 --name ON --add-pin --name SENSE --kind input
ecad parts pads Package_SO:SOIC-8_3.9x4.9mm_P1.27mm --pad all --size 2.2 0.6 --rename SOIC-8-Hand
ecad parts pads Sensor --new --add-pad --size 1.5 0.6 --at -2.7 -1.9 --copies 3 0 1.27 --room

# check it and pack it for everyone
ecad parts give XY1234 --maker "Example Semiconductor"

# look for new parts of the collection
ecad parts follow
```
