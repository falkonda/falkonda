# Sheet metal

Brackets, boxes and covers are cut flat and then bent. Draw the finished part here, and Falkonda gives you the flat sheet for the laser,
with every bend line in its place.

**When?** For anything a laser cuts and a press bends: covers, brackets, boxes for electronics. It is cheap in small numbers, light and
strong. For thick or solid parts, use the [tools for solids](solids.md).

**How it is thought.** The whole part has one thickness, and every bend one radius. So you never draw the bends: you say which side goes
up and how high, and Falkonda works out how long the flat sheet has to be.

## A box in one minute

![From nothing to an open box](images/sheet-metal/box.webp)

1. Click **All tools** at the top, then **Base flange**. Type how thick it is, then how wide and how long. Press `Enter`.
2. Click **Flange**, then **All sides**. Type how high the sides are and press `Enter`. The corners come out right by themselves.
3. Click **Flat pattern**. The sheet lies down flat.
4. Press **Save for the laser**. The file (DXF) goes to the shop as it is.

![The box lies down flat, folds up, and lies down again](images/sheet-metal/flat.webp)

## The tools

| | What it does |
| --- | --- |
| **Base flange** | the first sheet: a **Rectangle**, a **Sketch**, or a **Bent line** |
| **Flange** | folds a side up from an edge |
| **Hem** | folds an edge over, so that it is stiff and cuts nobody |
| **Bend** | bends a sheet along a line you drew on it, or gives it a **Jog**, a step to another level |
| **Flat pattern** | shows the flat sheet |

- **Bent line** is the quickest way to a bracket: draw it from the side as an open line. Every corner becomes a bend.

![A bent line becomes a clip](images/sheet-metal/bent.webp)

- **Sizes:** all are outside sizes, as on a workshop drawing.
- Click the narrow side of a sheet or its edge. Click a side again to let it go.
- **Bend position** says where a side goes: **Inside** keeps the part as long as it is, **Outside** puts the inner face where the edge was, and with **Adjacent** the bend begins at the edge.
- Holes and cuts are made as in any other part, also across a bend.

## For all bends

These stand in the card of the first sheet, so one change counts everywhere.

- **Bend radius inside:** as large as the sheet is thick is a good start.
- **K factor:** how the metal stretches in a bend. 0.44 fits most steel and aluminium.
- **Relief beside a bend:** a small cut where a bend ends within the sheet, so that it does not tear.
- **Gap in corners:** how far two sides stay apart.

## The flat sheet

- `Space` bends it and lays it flat again. The slider below stops halfway.
- Click a bend to see its numbers. **Up** bends towards you, **Down** away from you.
- **Turn over** shows the other side, **Face that stays** lets you choose what the rest is laid down around.
- **Can it be made?** warns of what a press or a laser trips over: a bend that is too tight, a hole too close to it, a side too short to hold. Often a button beside it repairs it. These are rules of thumb: ask your shop for its own.
- **Save the bend table** writes the bends as a table (CSV) for the press.
- **Drawing** puts the flat sheet and its bend table on paper, on a second sheet: see [Workshop drawings](drawings.md).

The file has a layer for each: `OUTSIDE`, `HOLES`, `BEND_UP` and `BEND_DOWN`. Tell the shop that bend lines are not cut.

## Exactly right

Every press and every metal stretches a little differently. For tight fits:

1. Cut a strip of the same sheet and measure its length.
2. Bend it once by 90° and measure both sides from the outside.
3. In **Flat pattern**, press **Find it with a test strip**, type the three lengths and press **Use it**.

## Good to know

- **A part from another program:** it can be unfolded, too, if it is equally thick everywhere and bent in straight lines.
- **"Fails" on a side:** two sides want the same place. Pick both edges in one **Flange**, or give one some room with **Free at the start** or **Free at the end**.

Many parts at once, or more than one of them? [Cut parts out of sheets](cutting-sheets.md) lays them all onto sheets with little waste.
