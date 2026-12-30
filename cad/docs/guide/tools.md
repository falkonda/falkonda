# Tools for parts

Click a tool, click where it should work, type its number, press `Enter`. Every tool becomes a step on the left, which you can change or
delete later.

Tools without a place in the bar are under **All tools** (`Shift A`). Point at a tool to see what it does.

## Shape

| | Key | What it does |
| --- | --- | --- |
| **Sketch** | `Shift S` | [draws](sketches.md) on a flat face or a plane |
| **Extrude** | `E` | pulls a shape up, or pushes it in to cut |
| **Revolve** | | turns a shape around a line, for knobs and wheels |
| **Sweep** | `W` | pulls a shape along a path, for pipes and grips |
| **Curve** | `Shift W` | a helix, a spiral, or a line through points in space, for a sweep to follow |
| **Loft** | | blends from one shape to the next |
| **Text** | | raised or engraved letters on any face |
| **Project** | `Shift P` | puts a sketch onto a face of any form: as lines, engraved, or raised |

With **Project** everything goes straight onto the part, seen from the sketch. It takes the first face it meets, or those you click.

### Springs and pipes

1. **Curve** makes the path. A **Helix** goes by its **Pitch** or its **Turns**, and **Cone** gives it a second diameter. A **Spiral** lies flat.
2. **Sweep** then follows it. **Wire** and **Tube** need only a diameter; with **Sketch** your own shape goes along.

With **Points** the curve goes where you click: on corners, on faces, or beside the part. Drag a point to move it, and pull its arrows to
lift it. Click the first point again to close the curve. **Straight** makes a pipe route, and **Corners** rounds its bends.

If your sketch lies somewhere else, **Put it at the start of the path** moves it there and turns it square.

## Ready shapes

**Block**, **Cylinder**, **Cone**, **Ball** and **Ring** need no sketch. **Case** makes [a case around a circuit board](case.md).

**Standard part** puts a screw, nut, bearing or profile in, in the sizes of the shop. Click a flat face and it stands there. Click a hole and it takes its middle and its size. More about them: [Screws, bearings and profiles](assemblies.md#screws-bearings-and-profiles).

## Holes

| | Key | What it does |
| --- | --- | --- |
| **Hole** | `H` | for a screw to pass, to be threaded, or for a brass insert; the sizes follow the screw you choose |
| **Thread** | `T` | in a bore or on a shaft |

A thread is only drawn at first, which is all a machine shop needs. For a 3D printer switch on **Cut the real thread**.

**On a circle** in the card of a hole spreads holes evenly.

## Edges

| | Key | What it does |
| --- | --- | --- |
| **Round** | `F` | rounds off edges, or all edges of a face; **Smooth** makes light run over them without a break |
| **Chamfer** | `Shift F` | cuts edges at an angle |
| **Shell** | | hollows the part and leaves a wall |
| **Draft** | | tilts walls so that the part leaves its mould |

If a round fails, try a smaller number, or round first and make holes afterwards.

## Copies and bodies

| | Key | What it does |
| --- | --- | --- |
| **Pattern** | `P` | repeats steps in rows or in a circle |
| **Mirror** | `Shift M` | makes the other half |
| **Combine** | | joins bodies, cuts one with another, or keeps the overlap |
| **Split** | | cuts a body in two |
| **Move** | `M` | shifts or turns a body, makes it larger or smaller, or leaves a copy |
| **Pull** | `Q` | drags a face; the step that made it changes with it |
| **Plane** | | a flat place to draw on, anywhere |

## Look and check

| | Key | What it does |
| --- | --- | --- |
| **Measure** | `I` | click one thing, then another |
| **Section** | `X` | cuts the view open; the part stays whole |

With nothing chosen the right side shows weight, size and **Checks**. **Show** beside the thinnest wall points at it.

## Quick ways

- `S` opens a small search at the pointer, `Space` a ring of common tools.
- Click a face or an edge and type a number to change it.
- Click the right button on anything to see what fits it.
- Click a body in the list at the left and the view goes to it. `Esc`, or the arrow beside **Fit to window**, goes back.
- `V` hides one of several bodies. With nothing chosen it shows or hides the planes. `N` brings what you picked close.
- `A` opens the materials.

## What it is made of

A material belongs to a body and brings its weight, strength and look. Press `A`, or open **Material** at the right.

1. Type what you look for, such as `304`, `nylon` or `teflon`, and press Enter. Or click one in the list.
2. For a surface that a workshop puts on it, click **Finish or colour**. What this material really gets comes first, such as anodising for aluminium or zinc for steel. It stands on the [drawing](drawings.md) and in the parts list, too.
3. Click **Done**.

- **Make your own** copies the material into one of yours. Change its name, its look and every number. It is in your list for the next part, and the file has it with it.
- **Take it off** removes an appearance that hides the look of the material.
- With several bodies, click one first to change only that one.
- Colours never change the weight or the strength.

## Colours and surfaces

Pick a face or a body and open **Appearance** at the right. Choose a plain **Colour**, or a surface such as brushed aluminium, glossy plastic or glass. The part shows it at once, and so does a [picture](pictures-and-videos.md) of it.

- A face goes before its body. **Like its body** takes the face's own away again.
- While the list is open, click other faces to go on with them. Hold `Shift` to pick several.
- **Clear** makes all faces look like their body.
- The weight stays that of the material.
