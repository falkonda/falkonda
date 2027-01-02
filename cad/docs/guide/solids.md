# Make it solid

A drawing is flat. The tools on this page give it a body: pulled up, turned, led along a path, or blended into another shape. Which one to take shows
in the form itself, and that is explained with each of them.

![A shape is pulled up, then pushed in](images/tools/extrude.webp)

## Extrude

Takes a closed shape and pulls it straight up. It is the tool for everything that has the same outline all the way: plates, housings, profiles. Pushed
the other way it cuts a pocket.

1. Finish the drawing and press `E`. Or click a shape in the picture first.
2. Pull the arrow, or type the height. Below zero it goes into the part and cuts.
3. Press `Enter`.

What the card offers:

- **Both** pulls the same amount to each side. The middle stays where it is, and you can mirror around it later.
- **Up to** ends at a face that you click. It still ends there when that face moves.
- **Starts at** moves the beginning away from the sketch.
- **Draft** lets the walls lean, for parts that come out of a mould.
- **Join**, **Cut**, **Intersect** and **New body** say what happens with the part that is there already. Falkonda chooses by the direction; look at it before
  you press `Enter`.

**Good to know:** click single shapes of a drawing to pull only those. So one sketch can give a plate of 5 mm and a post of 20 mm.

### Thin walls

**Extrude** and **Revolve** fill a shape with **Solid**. With **Wall** only the lines get a **Thickness**, so they need not be closed:
click those that should have one. The wall stands in the **Middle** of its lines, or **Inside** or **Outside** of them. From an open sketch
**Make a wall** goes there in one step.

## Revolve

![Half an outline is turned into a knob](images/tools/revolve.webp)

**Turns a shape around a line.** Take it for everything that a lathe could make: knobs, wheels, bottles, shafts with steps.

1. Draw **half** of the outline, beside the line it should turn around. It may touch that line, but not cross it.
2. Click **Revolve**. If the line is not the right one, click another: a line of the sketch, an axis or an edge.
3. Type an angle if it should not go all the way round, and press `Enter`.

**Why not stack cylinders?** Here the whole profile lies in one drawing. All diameters stand side by side, and one change is enough.

## Sweep

![A pipe follows a bent line](images/tools/sweep.webp)

Pulls a shape along a path, for pipes, handles, cables, seals and frames.

1. Draw the path: a sketch of lines and arcs, or a [curve in space](curves.md). Round its corners.
2. Press `W`. **Wire** and **Tube** need only a diameter, and a tube also a wall. With **Sketch** your own shape goes along; draw it as a second sketch.
3. Press `Enter`.

If your sketch lies somewhere else, **Put it at the start of the path** moves it there and turns it square.

**If it fails,** the path most often bends tighter than the shape is wide. Give the corners a larger radius.

Along a helix, **In the plane of the axis** lets the shape stand upright beside the axis, not square to the path. The form of a thread and
the wire of a spring are often given like that. It switches on by itself when you draw your sketch on a plane through the axis.

## Loft

![A square becomes a circle](images/tools/loft.webp)

Blends from one shape to the next, for funnels, bottles, air ducts and wings.

1. Draw the first shape. Then choose [Plane](#a-place-to-draw-on), type how far away the next one lies, and draw the second shape there.
2. Click **Loft**, then the shapes in their order.
3. Press `Enter`.

Three shapes give more control than two. Shapes with the same number of corners blend most cleanly.

## Rib

![A thin wall grows from one line](images/tools/rib.webp)

Grows a thin wall from a line until the part stops it. It makes corners and lids stiff with very little material.

1. Draw a line where the rib should end, on a plane through the part. It need not touch the part.
2. Choose **Rib** from **All tools** or the search, and type how thick it is.
3. Press `Enter`.

It runs on to the part at both ends and fills the room behind the line. With **In the sketch** it grows sideways, as under a shelf. With **Away from it** it
grows down from the sketch: several lines make a grid in a box. If it finds no hold, the card says so and offers the other way.

**For 3D printing and moulds:** a rib of about half the thickness of the wall leaves no dent on the other side.

## Hole

![Holes for screws, clicked onto the face](images/tools/hole.webp)

Makes a hole for a screw, without a sketch. It knows how wide a hole for an M4 is, how large its head, and how deep a thread.

1. Press `H` and click where the holes go. Close to the middle of a face or in line with another hole the pointer holds on.
2. Choose the screw. All sizes follow it.
3. Choose what the hole is for: **Clearance** lets the screw pass, **Threaded** holds it, **Insert** takes a brass insert for plastic parts.
4. Choose the hole type: **Simple**, **Counterbore** (the head sinks into a step) or **Countersink** (a cone for a flat head). Then **Through**, or a depth with **Stops at**.
5. Type exact numbers under **Places**, or drag a hole. Press `Enter`.

**On a circle** in the card spreads the holes evenly, for example six around a flange.

**Many holes at once.** Draw a sketch with points or circles where the holes should be, take **Hole** and choose **Points of a sketch**.
Every point and the middle of every circle gets one. Click a dot on the part to leave that hole out, click it again to have it back.
When the sketch changes, the holes go along. **The other way** drills to the other side of the sketch.

**Metric**, **Inch** and **Pipe** in the card say which sizes you want.

- **Inch** has the screws from #2-56 to 1 inch, coarse (UNC) and fine (UNF).
- **Pipe** has **G** (also called BSPP, as wide everywhere, sealed with a ring), **Rc** (BSPT) and **NPT** (the American one). The last two
  get narrower and seal in the thread itself. The size of a pipe thread is that of the pipe inside, so G 1/4 is 13.16 mm wide, and the card says so.
- You can type it into the search too: `1/4-20`, `G1/4`, `1/2 NPT`.

**Own size** is a hole by numbers. Switch **Tapered** on for one that gets narrower on its way in, for a taper pin (1:50) or a cone.
You say how wide it is at the wide end or at the narrow one.

**Why not cut a circle?** You can, but then you look up every size yourself, and the [drawing](drawings.md) does not know that it is an M4.

## Thread

![A thread on a round bar](images/tools/thread.webp)

Puts a thread into a bore or onto a shaft.

1. Press `T` and click the round face. The size that fits is chosen already.
2. Choose the length and the hand, and press `Enter`.

A thread is only drawn at first, which is all a machine shop needs, and the file stays small. For a 3D printer switch on **Cut the real thread**.
Printed threads work well from about M6; for smaller ones a brass insert holds better.

## Ready shapes

![A cylinder without a sketch](images/tools/shapes.webp)

**Box**, **Cylinder**, **Cone**, **Sphere** and **Torus** need no sketch. Choose one, click a face or a plane, and type its sizes. They are quick for a
first idea, a boss or a block to cut away. When the outline becomes more than that, draw it.

**Case** makes [a case around a circuit board](case.md).

## Standard part

![A screw finds its hole](images/tools/standard-part.webp)

**Standard part** puts a screw, nut, bearing or profile in, in the sizes of the shop.

1. Choose the part from the list.
2. Click a flat face and it stands there. Click a hole and it takes its middle and its size.

Don't draw screws yourself. More about them: [Screws, bearings and profiles](assemblies.md#screws-bearings-and-profiles).

## Text

![Letters stand on the face](images/tools/text.webp)

**Text** puts raised or engraved letters on any face, also on a round one.

1. Choose **Text** and click the face.
2. Type the words, the height of the letters and the depth.
3. **Engrave** cuts them in, **Emboss** lets them stand out, **New body** makes them a part of their own, for a second colour.

For a printer take letters of at least 5 mm with **Bold** strokes. The card says how wide the thinnest line gets; it should be wider than the nozzle, often 0.4 mm.

## Project

![A name goes onto a round can](images/tools/project.webp)

**Project** (`Shift P`) puts a sketch onto a face of any form: as lines, engraved, or raised. Take it for a logo on a round housing or a line that
should [divide a face](edges.md#split-face).

Everything goes straight onto the part, seen from the sketch. It takes the first face it meets, or those you click.

## A place to draw on

![A plane above the part](images/tools/plane.webp)

A sketch needs something flat. Most often a face of the part is there. If not, **Plane** makes one anywhere.

1. Choose **Plane** and click what it goes by: a face, or one of the three planes.
2. Type the distance, and an angle if it should lean.
3. Press `Enter`. Then press `Shift S` and click the new plane to draw on it.

A plane that goes by a face moves with it.

**Canvas** puts a photo or a scan there in its true size, to [draw over or to trace](sketches.md).

### Planes, axes and points

They change nothing of the part. They are there so that other things can go by them, and they follow when the part changes.

| | |
| --- | --- |
| **Plane** | **Offset**: at a distance from a face, or tilted around an axis. **3 points**: through three corners, middles or points. **Tangent**: touches a round face. **Midplane**: halfway between two faces. **Across a line**: square to an edge or a curve, at a point of it. |
| **Axis** | **Along** a round face, an edge or a line, through **2 points**, where **2 planes** meet, or **Square to a face** through a point. |
| **Point** | **At a place** by numbers, or so far from another point, **Between** two or more, or at the **Crossing** of a line with a plane. |

Take the tool and click on the part: corners, the middles of edges and of circles light up under the pointer. With a round face picked, a right click
offers **Axis through its middle** and **Plane that touches it**. A click on the name of an axis or a point on the stage picks it.

Next: [Edges, walls and faces](edges.md).
