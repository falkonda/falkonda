# Cut parts out of sheets

Falkonda finds everything flat in a part or an assembly, lays it onto sheets with little waste, and writes the files for a laser, a plasma
torch or a water jet. Bent sheet metal is laid flat first.

## Your first sheet

![18 brackets are laid onto one sheet, then the cutter shows its way](images/sheet-metal/nest.webp)

1. Open an assembly or a flat part, and click **Nest** in the bar at the top, or **Cut from sheets** at the right.
2. Choose **Laser**, **Plasma** or **Water**, and the size of your **Sheets**.
3. Press **Save the file**, and give it to a cutting service or to your machine.

![An assembly on its sheet](images/cutting-sheets.png)

Parts of another material or thickness get sheets of their own. The list on the left shows them all. Take the tick away from what you do
not want to cut, and type how many you need. **Make all of it** counts for everything at once.

What cannot be cut stands under **Not on a sheet**, with the reason. Screws and pins are left out by themselves. Tick them if you do want
to cut them.

## Less waste

- **Small parts in holes** puts small parts into the holes of large ones. They are cut before the hole is.
- **Parts may be turned** any way at first. Choose **Half a turn, along the grain** for brushed metal and plywood.
- **Parts may be turned over** only helps for sheets that look the same on both sides.
- **Keep improving** looks longer. The better result stays.
- **Keep it** beside **Left over** notes what stays of the last sheet. The next time it is used up first.

## Look before you cut

- `Space` shows the way of the cutter: what is engraved first, then the holes, and each part last. A part never moves before its holes are cut.
- `T` shows where the cutter goes without cutting.
- `Left` and `Right` go from sheet to sheet. Click a part for its size and what has to be done to it afterwards.
- Yellow notes say what your machine cannot do, such as a hole smaller than the cut. **Show it** goes there.

## Service or your own machine?

| | What is in the file |
| --- | --- |
| **Cutting service** | the true outlines. The service adds the width of the cut and the ways in |
| **My own machine** | the lines exactly as the cutter goes: beside the edge by half the width of the cut, with lead-ins and tabs |

Each file has the layers `ENGRAVE`, `INNER`, `OUTER` and `TRIM`, each with its own colour. Cut them in this order.

## The cut

Falkonda fills in usual numbers for each material and thickness. Type yours, they are kept.

| | What it is |
| --- | --- |
| **Between two parts** | the metal that stays between them. Too little of it warps |
| **Width of the cut** | what the beam or jet takes away, also called kerf. Cut a small square and measure it |
| **Way in** | the cutter gets through beside the part, not on its edge |
| **Tabs** | thin links that hold small parts, so that they do not tip up. Break them off and file them flat |
| **Cut off what is left** | one straight cut, so that the rest can be used again |

## What it costs

Type what a sheet and an hour of the machine cost. Then the price stands at the top, and what the rest of the sheet is worth.

## Good to know

- Times come from usual speeds of common machines. Yours is a little different: type its speed.
- **Never cut PVC with a laser.** It gives off chlorine, which is poisonous. Falkonda warns you if the material says so.
- Only writing up to 0.5 mm deep is engraved. Pockets, sinks and threads are made afterwards, and the part says so.
- Check the first file in the program of your machine before you cut.

Without a window: `cad-app rack.cad --nest folder` writes a DXF for each sheet and says how much of it is used.
