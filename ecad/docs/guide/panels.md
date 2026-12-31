# Several boards on one sheet

Small boards are often made as a **panel**: many of them on one sheet, which is broken apart at the end. This page shows how to make one, and when it pays.

![A sheet with more and more boards, held by bridges or grooves](../pictures/panel.webp)

**When you need it:** when a factory puts the parts on and your board is too small to hold for its machines, often below 50 mm. Or when you want many cheaply.
For five boards that you solder yourself, you don't need it: most board houses do it on their own.

## Make a panel

1. Click **Make** at the top, then **Panelize**.
2. Falkonda chooses how many boards fit well and what holds them together, shows the sheet, and says why. Change the numbers with **−** and **+**. **Choose the best again**
   goes back.
3. Choose what holds them, see below.
4. Keep **Strips for the machine that puts parts on** if a factory places the parts. They have three marks for its camera and four holes to hold the sheet.
5. Click **Make the files**. They are in the folder `fabrication-panel` beside your board, apart from those of the single board. Send only one of the two.

| What holds them | Good for |
| --- | --- |
| **Grooves** (V-cut) | rectangular boards with nothing close to the edge. Straight lines along which the sheet breaks, with a clean edge |
| **Bridges** | any other shape. Small pieces with a row of holes, which leave a rough spot |
| **Uncut** | sawing it yourself. Lines are printed around the boards, and for the board house it is one board. *Comes with the next version.* |

**Keep parts away from grooves.** The board bends a little when it breaks, and a ceramic capacitor close by cracks without anybody seeing it. 5 mm are safe.

## Different boards on it

*Comes with the next version.*

The main board, its display and three small sensors in one order.

1. Click **Add another board…**, and it lies on the same sheet. If your board belongs to a [product](several-boards.md), one click adds all of its boards.
2. Each has a line with its number, a button that turns it, and one that takes it off. Falkonda packs them close together: as many of each as fit on a small sheet, or
   one of each.

Good to know:

- All boards of a sheet get the same layers, thickness and colours. What a board loses by that is said beside the sheet.
- Grooves go from edge to edge of the sheet, so they work only if none would go through a board. Bridges always work.
- Most board houses charge extra for each design on a sheet. With **Uncut** some count it as one: ask them.
- What you chose lies beside the board in `my-board.ecad_panel`, and is there the next time.

## When you order

Say that you bring the panel yourself, and how many designs are in it. In the lists of parts, `3-R7` is R7 on the third board. What is printed on the boards stays `R7`.

## As a command

```sh
ecad panel board.kicad_pcb fabrication-panel                       # the best that it finds
ecad panel board.kicad_pcb fabrication-panel --across 3 --down 2 --tabs
ecad panel board.kicad_pcb fabrication-panel --with other.kicad_pcb --count 2
```

`--score`, `--tabs` or `--uncut` choose what holds them, and `--no-rails` leaves out the strips.
