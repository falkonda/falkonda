# Curves in space

Some paths don't lie flat: the wire of a spring, a cable through a housing, a pipe around a corner. The tools here draw them, and
[Sweep](solids.md#sweep) makes them solid.

![A helix becomes a spring](images/tools/curve.webp)

## A spring

1. Press `Shift W`. **Helix** is chosen already.
2. Type the **Diameter** and the **Height**. It goes by its **Pitch**, which is how far one turn goes up, or by its **Turns**.
3. Press `Enter`, then `W`. Choose **Wire** and type how thick it is.

**Cone** gives the helix a second diameter. A **Spiral** lies flat, as in a clock.

## A pipe or a cable

With **Points** the curve goes where you click: on corners, on faces, or beside the part.

1. Press `Shift W` and choose **Points**.
2. Click from place to place. Drag a point to move it, and pull its arrows to lift it. Click the first point again to close the curve.
3. **Straight** makes a pipe route, and **Corners** rounds its bends.
4. Press `Enter`, then `W`, and choose **Tube**.

What helps while you draw:

- Close to an axis through the last point it goes straight along that axis, and the length stands beside the pointer. `Alt` leaves it free.
- On a corner of the part, or on the end of a line, the point holds on to it and goes with it. **Let go** makes it free again.
- Each point has its own **Smooth** or **Straight** for the piece that begins there. A smooth piece leaves a straight one without a kink.
- **Corners** rounds all corners between straight pieces. A point that is chosen can have **Its own corner**.

## A curve from a formula

With **Formula** the curve goes where your sums say: **X**, **Y** and **Z** for every `t`, which runs **t from** one number **t to** another.
`20*cos(t)` and `20*sin(t)` make a circle when t runs from 0 to 360, because angles are in degrees. Your parameters work in them too.

**Examples** has ready ones: a wave, a coil around a ring, the flank of a gear tooth. A curve that turns sharply in a point keeps that corner, but a
wire can only follow where the bend is wide enough for it.

## Where two things meet

**Intersection curve** gives the curve where two things meet. It needs a **First** and a **Second**, and each may be lines of a sketch,
faces, a surface or a plane:

- **Two sketches** are two views of one curve. Draw it from above on one plane and from the side on another, take the tool, and it is there. That is the
  easiest way to a curve that bends in two directions, such as a bicycle handle.
- A sketch and a face put the drawing onto the face.
- Two faces give the line where they go through each other, for example for a weld bead around a pipe. A **Wire** makes the bead.

Where they meet in several curves the card lets you choose one. The curve follows when a sketch or a face changes.

## Closing a gap

**Bridge curve** closes the gap between two curves. Click a line of a sketch, an edge or a curve near the end where the bridge begins, then
the second one near its end. For each end you choose how the bridge goes over:

- **Corner**: it only touches.
- **Smooth**: it goes on in the same direction.
- **Same bend**: it also bends as much as the curve does there, so that no eye finds the place where one ends.

More pull keeps it longer in the direction it begins with. With **One curve with both** the bridge and the two it joins become a single
curve, for example for a pipe or a wire along all of it. Both ends of the same curve close it.

Next: [Surfaces](surfaces.md).
