# Tools for parts

Click a tool, click where it should work, type its number, press `Enter`. Every tool becomes a step on the left, which you can change or
delete later.

The bar holds what you can use right now. In a sketch these are the tools for [drawing](sketches.md). On the part they are **Sketch** and the tools for solids:
**Revolve**, **Sweep** and **Loft** come once something is drawn, **Combine** with a second body, and the tools for surfaces and sheet metal once the
part has a surface or a sheet.

Everything else, such as **Project**, **Curve** and **Rib**, is under **All tools** (`Shift A`), in the search (`Ctrl K`) and on its key, if it has one, at any time.
Pick a sketch in the list of steps, and the right side shows what can be made of it. Point at a tool to see what it does.

## Shape

| | Key | What it does |
| --- | --- | --- |
| **Sketch** | `Shift S` | [draws](sketches.md) on a flat face or a plane |
| **Extrude** | `E` | pulls a shape up, or pushes it in to cut |
| **Revolve** | | turns a shape around a line, for knobs and wheels |
| **Sweep** | `W` | pulls a shape along a path, for pipes and grips |
| **Curve** | `Shift W` | a helix, a spiral, a line through points in space, or one from a formula, for a sweep to follow |
| **Loft** | | blends from one shape to the next |
| **Rib** | | grows thin walls from lines until the part stops them |
| **Text** | | raised or engraved letters on any face |
| **Project** | `Shift P` | puts a sketch onto a face of any form: as lines, engraved, or raised |

With **Project** everything goes straight onto the part, seen from the sketch. It takes the first face it meets, or those you click.

### Walls

**Extrude** and **Revolve** fill a shape with **Solid**. With **Wall** only the lines get a **Thickness**, so they need not be closed:
click those that should have one. The wall stands in the **Middle** of its lines, or **Inside** or **Outside** of them. From an open sketch
**Make a wall** goes there in one step.

"Starts at" moves the beginning of an extrude away from its sketch.

### Ribs

Draw a line where the rib should end, on a plane through the part. **Rib** lets it run on to the part at both ends and fills the room behind it.
With **In the sketch** it grows sideways, as under a shelf. With **Away from it** it grows down from the sketch: several lines make a grid in a
box. If it finds no hold, the card says so and offers the other way.

### Springs and pipes

1. **Curve** makes the path. A **Helix** goes by its **Pitch** or its **Turns**, and **Cone** gives it a second diameter. A **Spiral** lies flat.
2. **Sweep** then follows it. **Wire** and **Tube** need only a diameter; with **Sketch** your own shape goes along.

With **Points** the curve goes where you click: on corners, on faces, or beside the part. Drag a point to move it, and pull its arrows to
lift it. Click the first point again to close the curve. **Straight** makes a pipe route, and **Corners** rounds its bends.

With **Formula** the curve goes where your sums say: **X**, **Y** and **Z** for every `t`, which runs **t from** one number **t to** another.
`20*cos(t)` and `20*sin(t)` make a circle when t runs from 0 to 360, because angles are in degrees. Your parameters work in them too.
**Examples** has ready ones: a wave, a coil around a ring, the flank of a gear tooth. A curve that turns sharply in a point keeps that corner, but a
wire can only follow where the bend is wide enough for it.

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

## Sheet metal

**Sheet**, **Flange**, **Hem**, **Bend** and **Unfold** make parts that are cut flat and then bent: [Sheet metal](sheet-metal.md).

## Print it

**3D print** lays the part on its best side, puts support where it is needed and shows every layer: [3D printing](printing.md).

## Edges

| | Key | What it does |
| --- | --- | --- |
| **Round** | `F` | rounds off edges, or all edges of a face; **Smooth** makes light run over them without a break, **Changing** gives them another size along the way |
| **Chamfer** | `Shift F` | cuts edges off straight: by one size, by **Two** sizes, or by a size and an **Angle** |
| **Shell** | | hollows the part and leaves a wall |
| **Draft** | | tilts walls so that the part leaves its mould |

A round that is **Changing** has a radius **At the start** and one **At the end**. **One more radius** puts another one between, at a place that is told in percent of the length. On the part each radius has its arrow, and the picked one can be pulled along the edge. **Soft changes** leave no kink in the size, and **Other way** swaps the ends. It goes on over edges that run into each other without a corner. A rim has no end, so there only the radii between count.

The angle of a chamfer lies between the cut and the face that its size is measured on: 45° cuts both sides alike, less cuts flatter. It also holds where the faces do not meet squarely. **Swap sides** measures on the other face; if you picked a whole face, the size is measured on that one. Where the faces lean to each other differently along the edge, an angle does not say enough: give it two sizes there.

If a round fails, try a smaller number, or round first and make holes afterwards.

## Surfaces

A surface has no thickness, so it weighs nothing and cannot be printed. It is the way to forms that no solid tool makes: build the skin first,
then give it a thickness.

| | Key | What it does |
| --- | --- | --- |
| **Surface** | | copies faces of a body, also at a distance, or fills a closed shape of a sketch |
| **Thicken** | | gives a surface a thickness, so that it becomes solid |
| **Sew** | | joins surfaces that meet at their edges; what is closed all round becomes solid |
| **Extend** | | lets a surface go on beyond its open edges, or ends it earlier |
| **Patch** | | closes an opening with a surface, flat or curved as its edges ask for |
| **Strip** | | straight strips along edges: flanges, parting faces, walls that lean |

1. **Extrude**, **Revolve**, **Sweep** and **Loft** have **Surface** beside **Solid** on their card. Their lines need not be closed then: a loft
   runs through free lines, a sweep carries one line along another.
2. **Thicken** puts the material **Outside**, **Inside** or in the **Middle**, as a body of its own or straight onto the part.
3. **Extend** takes the open edges you click, or all of them when you click the surface. Flat and round faces go on as they are, free ones as
   they bend at the edge. A distance below zero takes as much away.
4. **Split** cuts with a surface too: click it under "Cut with". It cuts a solid into two bodies with a curved face between them, and trims
   another surface when you keep only **One side**. The surface itself stays; hide it with `V`. It has to reach through the whole body, so
   let it go on with **Extend** if it ends inside.
5. **Patch** takes the whole opening with one click on its edge, or every opening with a click on the surface. **Tight** spans it like a skin of
   soap, **Smooth** runs on from the faces around it without a kink, and "Bulge" makes that higher or lower. It is sewn in at once: when the
   last opening is closed, the body is solid. Edges of a solid work too, for example those of a bore.
6. **Strip** puts a flange on edges. Click an edge, a face for all edges around it, or a surface for all of its open edges. It goes by
   **The face** beside the edge: at 0° it goes on like that face, at 90° it stands upright on it, and **Take the other face** counts from the
   other one. Or it goes along **A direction**, such as the way a mould opens, and "Angle" makes it lean outward from there. Corners are
   closed by themselves. On the open edges of a surface it is sewn on at once. If it would run into itself, it says which length works.

**Sew** closes gaps up to its largest gap. A cut goes through surfaces as well. A STEP file keeps them; prints, SolidWorks and Fusion files
leave them out, and say so.

## Copies and bodies

| | Key | What it does |
| --- | --- | --- |
| **Pattern** | `P` | repeats steps in rows or in a circle |
| **Mirror** | `Shift M` | makes the other half |
| **Combine** | | joins bodies, cuts one with another, or keeps the overlap |
| **Split** | | cuts a body in two with a plane, a face or a surface |
| **Move** | `M` | shifts or turns a body, makes it larger or smaller, or leaves a copy |
| **Pull** | `Q` | drags a face; the step that made it changes with it |
| **Offset face** | | moves faces out or in by a distance, also on a part from another program |
| **Delete face** | | takes faces away, and those around them grow until the gap is closed |
| **Replace face** | | a plane or another face takes the place of a face |
| **Plane** | | a flat place to draw on, anywhere |
| **Base picture** | | a photo or a scan in its true size, to [draw over or to trace](sketches.md) |

**Offset face** moves the faces that you click along their own direction, by a number or by the arrow; below zero they go inwards. The faces around grow
or shrink until they meet them, and rounds beside them keep their radius. On the wall of a hole it makes the hole narrower, or wider below zero. If it goes too far, the card offers
the largest distance that works. **Pull** changes the step behind a face instead, and offers **Offset face** where there is none.

**Delete face** takes holes, rounds and bosses off a part, also off one that came from another program, where `Del` on a face does the same.
A hole or a boss goes only as a whole: if some of its faces are missing, the card offers to take all of them.

With **Replace face** click the face that should give way, then what stands under "Replace with". That may be curved, and may belong to
another body. The walls around grow or shrink until they meet it.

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
