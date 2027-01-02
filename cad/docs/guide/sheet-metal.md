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

## A block becomes a sheet

![A block opens up into a box, one corner is changed with a click, and it lies down flat](images/sheet-metal/convert.webp)

You have a solid block, drawn here or from a STEP file, and want the cover around it:

1. Click the face that should stay where it is, then **Convert to sheet** at the right. It opens into a box at once.
2. **Blue edges are bent, orange ones are torn open.** Click an edge to change it. A face that no bend leads to stays open.
3. Type the **Thickness** and press `Enter`.

- **The metal lies** says where: **Inside** keeps the outer sizes of the block, **Around it** keeps the room inside.
- **Torn edges** can **Overlap**, meet **Mitred** in the middle, or stay **Open**.
- Edges of the block that are round already become bends with that radius.

## The tools

| | What it does |
| --- | --- |
| **Base flange** | the first sheet: a **Rectangle**, a **Sketch**, or a **Bent line** |
| **Flange** | folds a side up from an edge |
| **Hem** | folds an edge over, so that it is stiff and cuts nobody |
| **Bend** | bends a sheet along a line you drew on it, or gives it a **Jog**, a step to another level |
| **Convert to sheet** | makes a sheet out of a solid block |
| **Lofted bend** | goes from one open line to another one, as from a square duct to a round one |
| **Forming tool** | presses a form into the sheet |
| **Flat pattern** | shows the flat sheet |

- **Bent line** is the quickest way to a bracket: draw it from the side as an open line. Every corner becomes a bend.

![A bent line becomes a clip](images/sheet-metal/bent.webp)

- **Lofted bend:** draw two open lines on two planes that are parallel, round corners included, then click the tool. It is bent in many small steps; **Bends in a quarter turn** says how many.
- **Sizes:** all are outside sizes, as on a workshop drawing.
- Click the narrow side of a sheet or its edge. Click a side again to let it go.
- **Bend position** says where a side goes: **Inside** keeps the part as long as it is, **Outside** puts the inner face where the edge was, and with **Adjacent** the bend begins at the edge.
- Holes and cuts are made as in any other part, also across a bend.

## Louvers, beads and other forms

![Two louvers and an emboss are pressed into a sheet, which lies down flat](images/sheet-metal/forms.webp)

Click a flat face, then **Forming tool**, and click where the forms go. Or take all **Points of a sketch** at once.

| | What for |
| --- | --- |
| **Louver** | lets air out and keeps rain and fingers out |
| **Bridge** | a strip that stands off, for a cable tie or as a stop |
| **Emboss** | a raised or sunken area, for a label or to stand off |
| **Bead** | a long bulge that stiffens a large thin face |
| **Dimple** | a sunken place for the head of a screw |
| **Extruded hole** | a hole with a collar, deep enough for a thread in thin sheet |

- The arrow beside the first number presses to the other side. Forms can be patterned and mirrored like holes.
- Each needs a tool at the shop. Ask which sizes they have before you choose.
- A form can't reach into a bend. Keep it a few times the thickness away.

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
- **Save the list of bends** writes them as a table (CSV) for the press, in their order.
- **Drawing** puts the flat sheet and its list of bends on paper, on a second sheet: see [Workshop drawings](drawings.md).

The file has a layer for each: `OUTSIDE`, `HOLES`, `BEND_UP`, `BEND_DOWN`, and one for each kind of form, such as `LOUVER_UP`. Tell the shop that the lines of bends
and forms are not cut.

## In what order is it bent?

![The box goes through the press, bend after bend](images/sheet-metal/press.webp)

A side that is already up can hit the machine when the next one is bent. Click **In the press**: Falkonda tries the orders, takes the one without a hit and
with the least turning, and shows each stroke with its tools.

- Click a stroke to see it. **Earlier** and **Later** change the order, **Bend it step by step** plays it.
- **Upper tool** is by itself the first one that fits. A goose neck is tried where a straight one would hit.
- What is in the way turns red and says so. If no order works, make that side shorter, or ask the shop.

This is worked out with usual shapes of tools. The shop has its own, and decides.

## Exactly right

Every press and every metal stretches a little differently. For tight fits:

1. Cut a strip of the same sheet and measure its length.
2. Bend it once by 90° and measure both sides from the outside.
3. In **Flat pattern**, press **Find it with a test strip**, type the three lengths and press **Use it**.

Does your shop have a **bend table**? Press **Bend table** there and type it in, or **Load** it from a spreadsheet (CSV): a row for each radius and
angle, with its **Deduction**, **Allowance** or **K** factor. It holds for one thickness and material, and from then on counts more than the K factor. Your tables are kept
for other parts, too.

## Good to know

- **A part from another program:** it can be unfolded, too, if it is equally thick everywhere and bent in straight lines. Screws and nuts pressed into it are left out.
- **"Fails" on a side:** two sides want the same place. Pick both edges in one **Flange**, or give one some room with **Free at the start** or **Free at the end**.

Many parts at once, or more than one of them? [Cut parts out of sheets](cutting-sheets.md) lays them all onto sheets with little waste.
