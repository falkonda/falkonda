# Surfaces

A surface has no thickness, so it weighs nothing and cannot be printed. It is the way to forms that no solid tool makes, such as the back of a mouse or
a fairing: build the skin first, then give it a thickness.

![A bent skin gets a thickness](images/tools/thicken.webp)

**When to take surfaces:** when the form bends in two directions at once, or when a part from another program has a hole in its skin. For everything with
flat sides and round holes the [solid tools](solids.md) are faster.

The tools come into the bar as soon as the part has a surface. Until then they stand under **All tools** and in the search.

## Begin a surface

**Extrude**, **Revolve**, **Sweep** and **Loft** have **Surface** beside **Solid** on their card. Their lines need not be closed then: a loft
runs through free lines, a sweep carries one line along another.

The tool **Surface** copies faces of a body, also at a distance, or fills a closed shape of a sketch.

## Thicken

Gives a surface a thickness, so that it becomes solid. Click it, type the number, and choose **Outside**, **Inside** or **Middle**. The result is
a body of its own or goes straight onto the part.

If it fails, the skin most often bends tighter than the wall is thick. Take a thinner wall, or the other side.

## Extend

Lets a surface go on beyond its open edges, or ends it earlier. It takes the open edges you click, or all of them when you click the
surface. Flat and round faces go on as they are, free ones as they bend at the edge. A distance below zero takes as much away.

## Cut with a surface

[Split](copies.md#split) cuts with a surface too: click it under **Cut with**. It cuts a solid into two bodies with a curved face between them, and
trims another surface when you keep only **One side**.

The surface itself stays; hide it with `V`. It has to reach through the whole body, so let it go on with **Extend** if it ends inside.

## Patch

![An opening is closed](images/tools/patch.webp)

Closes an opening with a surface. One click on its edge takes the whole opening, and a click on the surface takes every opening.

- **Tight** spans it like a skin of soap.
- **Smooth** runs on from the faces around it without a kink, and "Bulge" makes that higher or lower.

It is sewn in at once: when the last opening is closed, the body is solid. Edges of a solid work too, for example those of a bore.

## Ruled surface

Puts straight strips along edges: flanges, parting faces, walls that lean. Click an edge, a face for all edges around it, or a surface for all
of its open edges.

- **The face** goes by the face beside the edge: at 0° it goes on like that face, at 90° it stands upright on it. **Take the other face** counts from the
  other one.
- **A direction** goes, for example, the way a mould opens, and "Angle" makes it lean outward from there.

Corners are closed by themselves. On the open edges of a surface it is sewn on at once. If it would run into itself, it says which length works.

## Stitch

**Joins surfaces that meet at their edges.** What is closed all round becomes solid. It closes gaps up to its largest gap; take a small one first, because
a large one can join edges that should stay apart.

## Where surfaces go

A cut goes through surfaces as well. A STEP file keeps them; prints, SolidWorks and Fusion files leave them out, and say so.

Next: [Check it, choose the material](look-and-check.md).
