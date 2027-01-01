# 3D printing

Falkonda turns your part into a file that a printer can print. It finds the best side, puts support where it is needed, and tells you
beforehand what would go wrong. You need no other program, unless your printer is from Bambu Lab.

**When?** To hold a part in your hand today. Print it once before you order it in metal: a wrong size costs an hour then, and not a week.

## Your first print

1. Open a part and click the printer beside the part, or **Print it** at the right.
2. Choose your **Printer** and your **Filament** at the left.
3. Look at **Will it work?** at the right. A button beside a warning repairs it.
4. Press **Send to the printer**, or save the G-code on a card or a stick.

## Look before you print

![The part grows layer by layer](images/printing/layers.webp)

- Drag the scale at the right edge to travel through the layers. `Up` and `Down` go one layer, with `Shift` ten.
- `Space` builds the part up as the printer will.
- Click a strand to see how wide, how long and how fast it is.
- Point at **Walls** or **Support** under **Where the time goes** to light them up.
- `L` shows the plain part.

## Which side down?

![All sides next to each other, with time and support](images/printing/side.webp)

Falkonda slices all sides that make sense and compares time, support, strength and grip on the plate. Press **Compare** or `O` to see
them next to each other, click one, and press `Enter`.

A print breaks most easily between two layers. Each side says where that is: do not pull there.

**Turn** (`R`) turns the part on the plate. Drag the ring.

## The settings

| | What to choose |
| --- | --- |
| **Quality** | **Normal** for most parts, **Fine** for small ones, **Draft** to try something out |
| **Walls** | 3 for most parts. More walls help more than more filling |
| **Filling** | 15 to 20 % for most parts |
| **Support** | leave it on: it only comes where it is needed |
| **Brim** | 5 mm for tall or narrow parts, and against corners that lift |
| **Correct holes** | for screws and shafts: printed holes come out too tight |

They are saved with the part, and `Ctrl Z` takes a change back.

## Send it

**PrusaLink, Klipper and OctoPrint:** press **Send to the printer** and type the address that its display shows. **Send and print**
begins at once, so clear the plate first. **Send only** just puts the file there. It stays in your own network.

**Bambu Lab:** these printers take jobs only from their own program. Falkonda opens the part there as it lies here. Slice it there once
more and send it.

**Any other printer:** **Save the G-code**, and put the file on its card or stick.

## Good to know

- Times and weights are worked out strand by strand, but every printer is a little different. Measure the first part before you print ten.
- Stay near a new printer or filament for the first layers.
- Falkonda does not know whether a printed part is strong enough for what you do with it. Never trust your health to one.
- The price of a kilogram is a guess until you type yours.

## Without the window

```
cad-app part.cad --printer mk4s --filament petg --print --gcode part.gcode
```

This says how long it takes, which side is down and what would go wrong, and writes the file.
