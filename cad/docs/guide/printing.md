# 3D printing

Falkonda turns your part into a file that a printer can print. It finds the best side, puts support where it is needed, and tells you
beforehand what would go wrong. You need no other program, unless your printer is from Bambu Lab.

> **Nobody has printed a file from Falkonda yet.** Every file is read back and checked strand by strand, and compared with PrusaSlicer on 30
> models, but no real printer has run one. Stay beside your printer for the first print.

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
| **Walls** | 3 for most parts. More walls help more than more infill |
| **Infill** | 15 to 20 % for most parts |
| **Thinner where it leans** | for rounded parts: thin layers on slopes, thick ones where it is upright |
| **Support** | leave it on: it only comes where it is needed. **Best** chooses between **Trees** and **Pillars** |
| **Brim** | 5 mm for tall or narrow parts, and against corners that lift |
| **Seam** | every loop begins somewhere and leaves a small mark. **Hidden** puts it into corners |
| **Smooth the tops** | the hot nozzle goes over flat tops once more, for a part that is looked at from above |
| **Correct holes** | for screws and shafts: printed holes come out too tight |

![Trees under a table, as the printer lays them](images/printing/trees.webp)

They are saved with the part, and `Ctrl Z` takes a change back.

**Other layers at some heights** gives a stretch of the part its own layer height, for example fine layers only for the writing on top.

## Different at one place

Under **Only at one place** choose what should be different, then click that place on the part:

- **Infill** makes the inside denser there, for a screw or a load.
- **Support** holds what hangs there from below. **No support** leaves it out.
- **Seam** makes the loops begin there.

A ball shows how far it reaches. Change its radius at **R**.

## Several parts and colours

![Letters in blue on a white sign](images/printing/colours.webp)

Under **On the plate** you choose which bodies are printed. **Side by side** puts each on a place of its own, **As in the part** leaves them
together, for writing in another colour for example. The letters of a name are switched on and coloured together. Click the number beside
them, such as "4 bodies", for each on its own. **Copies** prints all of it several times. If not all fit, Falkonda says how many do.

The dot beside a body is the colour of its filament. For a colour that changes with the height, drag the scale at the right edge to that
layer and press **Another colour from here up**.

The printer stops and waits for you at each change. If yours has several filaments loaded, turn on **Printer changes it itself**: a small
tower beside the part then cleans the nozzle. Two colours in the same layer mean two changes in every layer, so look at the number under
**Will it work?** first.

## Set up your filament

![A small tower finds the best temperature, one floor for each](images/printing/test.webp)

Every filament is a little different, also two reels of the same kind. **Test prints** has five small ones:

| | What it finds | Takes about |
| --- | --- | --- |
| **Nozzle temperature** | how hot it should be | 45 min |
| **Amount of plastic** | whether too much or too little comes out | 12 min |
| **Pull back** | how to get rid of strings | 34 min |
| **Pressure in corners** | how to get sharp corners | 34 min |
| **Size of holes** | how much wider holes have to be | 12 min |

Print one, look at it or measure it, type what you see, and press **Use it from now on**. It is kept for this filament on this printer.
With a printer from Bambu Lab only the holes are tested here. Bambu Studio has tests for the rest, under Calibration.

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
