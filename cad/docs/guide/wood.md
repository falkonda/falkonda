# Furniture and boxes of wood

Type three sizes, and Falkonda makes every board: with its dowels, screws or fingers, with the holes for hinges, slides and shelves, and
with a list of what to cut. Change a size later, and everything follows.

**When?** For cabinets, shelves, drawers, and boxes for a laser cutter or a mill. For frames of wooden beams take [Frames](frames.md).

> [!NOTE]
> The places of the holes follow the usual rules of the trade, and a check by computer finds no hole that meets another. Nobody has built a
> piece with these numbers yet. Cut and drill one trial corner first, and look at the sheet of your hinge and your slide.

## A cabinet in one minute

![Three sizes, a cabinet, and its cut list](images/wood/cabinet.webp)
1. On an empty part click **A cabinet**. Type **Width**, **Height** and **Depth**.
2. Choose how many **Shelves**, **Drawers** and **Compartments** it has, and its **Doors**. Press `Enter`.
3. Click **Cut list**. Every board stands there with its sizes and its holes, and below it the sheets, the band, and the dowels, screws, hinges and slides to buy.
4. **Save the boards** writes a drawing for the machine for each kind of board. **Save as a table** writes the list with every hole. **Lay them on sheets** says how many sheets it takes.

## A box for the laser

![A laser cut box, a drawer and a box with dovetails](images/wood/box.webp)
1. Click **A wooden box**, then **Laser cut**. Type the three sizes, outside or as **Room inside**.
2. Type how thick your **Sheet** really is: measure it, as a sheet of 3 mm often has 2.8 mm. The fingers follow.
3. Press `Enter`, then **Lay them on sheets** for the file of the laser. The width of the cut is taken into account there.

**Play** is how much room the fingers have. If they are loose, make it smaller; below 0 is not possible. **Drawer** and **Dovetailed** are two other boxes to begin with.

## The tools

They stand under **All tools**, in the group **Wood**. Once there is something of wood, they stand in the bar too.

| | What it does |
| --- | --- |
| **Cabinet** | sides, shelves, doors, drawers and back out of a few numbers |
| **Box or drawer** | a box with a bottom, a lid and compartments |
| **Wood joint** | finds where boards of your own meet, and joins them |
| **Edge band** | a band on edges, which the cut list takes off the size |
| **Cut list** | every board and every bar, with holes, files and what to buy |

## The joints

| | How it holds | Good for |
| --- | --- | --- |
| **Dowels** | round pegs, glued in | furniture on which nothing shows |
| **Screws** | through one board into the edge of the other | chipboard, and what is taken apart again |
| **Fingers** | square tabs that go through | boxes from a laser or a mill |
| **Dovetails** | slanted tabs | drawers that are pulled |
| **Groove** | one board sits in a slot of the other | shelves and backs |
| **Only glued** | nothing is cut | |

- The numbers say **as usual** while they follow the thickness of the board. Click one to type your own. The arrow beside it goes back.
- **Mill that cuts it:** a mill can't cut a sharp inner corner. Type its diameter, and the corners get a small notch so that the other board goes in. 0 is for a laser or a saw.
- If a board is too thin for dowels or screws, none are drilled and a note says so. Nothing is left out in silence.

## Boards of your own

1. Draw the boards as bodies of their own, each one ending at the face of the next.
2. Click **Wood joint**. It takes all boards of wood, and marks each place where two meet with a dot.
3. Click a dot to choose another joint there.

Give the part a material of wood first: then Falkonda knows its boards.

**Edge band:** click the narrow sides that get a band, or take **All around this board** or **All that look this way**. The finished size stays. The board is cut smaller by the band, and the list says both sizes.

## Inside of a cabinet

- **Shelves can be moved** lays them on pins in rows of holes: 37 mm behind the front, 32 mm from hole to hole, 5 mm wide. Switched off, they are joined to the sides.
- **Holes all the way up** drills the whole row, so that a shelf fits anywhere.
- **Doors** lie in front of the sides, on hinges with a cup of 35 mm. A higher or heavier door gets more hinges. **Auto** makes one door up to 600 mm, and two above.
- **Drawers** run on ball bearing slides of 12.7 mm. With doors they stand above them, and **Height of a drawer** says how high a front is.
- **Screws of a handle** is how far its two holes are apart. 0 drills none. Where there is no room for a handle, one hole for a knob is drilled.
- **Base** is how high the bottom stands over the ground.

## The cut list

- **Along × across** are the sizes of the finished board. Along is the way of the grain.
- Click a board to see its holes and grooves. Blue is drilled from above, a ring from below, an orange line goes into an edge.
- Boards that are made alike share a row, also if one of them lies the other way around.
- The sizes, holes and grooves are read from the finished bodies. So the list is right as well if you change a board afterwards.
- To turn the grain, click the board and choose **Along**, **Across** or **Any way** under **Grain**.
- A drawing has the same list: **Tables**, then **Boards**.

## The files for the machine

**Save the boards** writes one DXF for each kind of board, in millimetres, with its number, its name and how many are cut. If something is done to the
underside too, there is a second file, seen from below, with the board turned over its long edge.

| Layer | What is done |
| --- | --- |
| `CUT_OUTSIDE`, `CUT_INSIDE` | cut through, the outline last |
| `DRILL_D5_Z12` | a hole of 5 mm, 12 mm deep |
| `DRILL_D7_THROUGH` | a hole of 7 mm all the way through |
| `SINK_D10` | a cone for the head of a screw, 10 mm wide |
| `GROOVE_Z6` | a groove, 6 mm deep |

A `-` in a number stands for its point: `D4-5` is 4.5 mm. All sizes are those before the band is on. Holes in the edges are in the table, as a flat drawing can't show them.

## What is not there yet

- Cam locks that are turned with a screwdriver, slides under a drawer, doors that lie between the sides, and lids that slide.
- Boards that meet at an angle other than a right one, and mitred corners.
- What a board carries. A note only says when a shelf would sag too much under books, as an estimate. For more see [Strength and heat](strength-and-heat.md).
