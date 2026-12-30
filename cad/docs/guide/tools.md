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
| **Loft** | | blends from one shape to the next |
| **Text** | | raised or engraved letters on any face |
| **Project** | `Shift P` | puts a sketch onto a face of any form: as lines, engraved, or raised |

With **Project** everything goes straight onto the part, seen from the sketch. It takes the first face it meets, or those you click.

## Ready shapes

**Block**, **Cylinder**, **Cone**, **Ball** and **Ring** need no sketch. **Case** makes [a case around a circuit board](case.md).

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
| **Move** | `M` | shifts or turns a body, or leaves a copy |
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
- `V` hides one of several bodies. With nothing chosen it shows or hides the planes. `N` brings what you picked close.
- `A` chooses the material, and with it weight and colour.
