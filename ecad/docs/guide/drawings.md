# Drawings, prints and 3D files

A drawing says what a file can't: this hole matters, that edge has to be exact, no varnish on the plug. This page shows the drawings that Falkonda makes by itself, how
to add to them, and how to give your board to somebody who has another program, or none.

![A size is added to the drawing with three clicks](../pictures/add-a-size.webp)

## The drawing that is made for you

With the [files for the factory](make.md) comes `…-drawing.pdf`. Open it before you order:

- **Page 1, for the board house:** the outline with its size, where the mounting holes are, what each layer is made of, how many holes of each size, and notes on what
  is special about the board.
- **The pages after it, for assembly:** each part in its place with its name, one page for each side. A dot marks pin 1, a bar the first pad of diodes and capacitors
  that must not be turned round. Parts that are not fitted are crossed out.

Name, company, revision and date come from the title block of the board.

**Solder it yourself?** Print the assembly page and tick off each part as you put it on.

## Change the drawings

*Comes with the next version.*

1. Click **Make** at the top and then **Fabrication drawings**. All sheets are there already.
2. Add a size: click two corners, holes or pads, then where the line goes. Below or above them it is measured across, beside them upright, and else straight.
3. Drag what is in the way. The arrow keys move it by 1 mm, with `Shift` by 10. `Delete` takes it off, and the eye beside its name in the list brings it back.

| To add | Do this |
| --- | --- |
| **Diameter** | click a hole or a round edge |
| **Angle** | click three places |
| how far a size may be off | select it, and type at the right. A text around the number goes like this: `2 × <>` |
| **Note** | click what it is about, then where it goes, and type |
| **Detail** | drag a box around a part of the board. It is drawn larger beside it, with a letter that says where it is |
| more views and tables | at the right: the board, its parts, the board from its edge with how tall it is, a single layer, all parts, or the pins of a plug |
| **New sheet** | begins an empty one, for example for whoever makes the case |

**Everything follows the board.** Sizes and arrows hold on to a hole, a pad or a corner, not to a place on the paper. Move the plug, and its size says the new distance. If
the part is gone, the page tells you, and so does the page with the files for the board house.

Your changes lie beside the board in a small file, `my-board.ecad_drawing`. Give it along with the board. Where you changed nothing, the drawings stay as the program makes
them.

## Write sizes on the board itself

![The width and the height of the board are written beside it](../pictures/whole-size.webp)

`Shift S` measures and leaves the size on the board, with arrows:

1. Click two places, then where the line goes. Above or below them it says how far they are apart sideways, beside them how far up and down, and otherwise the straight way.
2. Click a circle or a hole for its radius.
3. `Enter` writes the size of the whole board, and where its screw holes are.

**Use it to place things exactly:** sizes follow the board. Drag a plug, and the size beside it shows the new number while you drag, until it says 12 mm. Give the board another
shape, and its sizes say the new ones.

**Leader** (under **Make**) points at a place and says something about it. Both go on the layer for drawings, which is not printed. Another layer, the units and the digits are at
the right when you select one, and KiCad can change them too.

## Print

`Ctrl P` prints, or makes a PDF. Boards are printed in their true size. Names and values can be searched and copied in the PDF.

**The cheapest test there is:** print the board, cut it out, and lay the real parts on it. Hold it into the case.

## For the case: STEP

Whoever draws the case needs the board as a body, with everything that stands on it.

1. Open the board, click **Make** at the top and then **Export STEP**.
2. The file lies next to your board and has its name. Falkonda names the parts whose height it had to guess: look those up in their data sheets before you make a lid that is
   only just high enough.
3. Open it in SolidWorks, Fusion, FreeCAD or any other mechanical program. Each part has its name from the board, such as `U1`, and can be hidden by itself.

Zero is the middle of the board, half way through it, or the drill and place origin if the board has one. After a change, do it again: Falkonda writes over its own file, and
never over one from another program.

Falkonda can make the case itself, too: [A board and its case](../../../docs/guide/board-and-case.md).

## To show it to somebody: 3D PDF

*Comes with the next version.*

People without a program for boards can turn it, come closer and hide parts.

1. Click **Make** at the top and then **Export 3D PDF**. The file `NAME 3D.pdf` lies next to your board.
2. Open it in Adobe Acrobat Reader on a computer, and click the picture. If Acrobat asks, allow 3D content for the file. Browsers, phones and other readers show a still picture
   of the board.
3. At the left of Acrobat is the list of parts, with their names from the board, and five ready views.

## As a command

```sh
ecad drawing board.kicad_pcb board.pdf                          # the drawings as they are made
ecad drawing board.kicad_pcb                                    # what is on each sheet
ecad drawing board.kicad_pcb add size "edge left bottom" H1 --level --tolerance 0.1
ecad drawing board.kicad_pcb add note "M3 screw" --to H1
ecad drawing board.kicad_pcb add sheet For the case
ecad drawing board.kicad_pcb add view side --sheet "For the case"
ecad measure my-board.kicad_pcb                                 # sizes on the board itself
ecad print my-board.kicad_sch out.pdf
ecad step board.kicad_pcb board.step                            # --no-parts: the bare board, --vias: with holes of vias
ecad pdf3d board.kicad_pcb board.pdf                            # --no-parts, or --fold 50 for a flexible one, half folded
```
