# Surfaces

A surface has no thickness, so it weighs nothing and cannot be printed. It is the way to shapes that no solid tool makes, such as a
fairing: build the skin first, then give it a thickness. For something soft without given lines, such as a mouse, take a [form](forms.md).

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

**Trim surface** is the short way for that: click what should be cut, then a sketch, a surface or a plane. **The other side** keeps the other piece.
A sketch works in **Split** too, under **Cut with**.

The surface itself stays; hide it with `V`. It has to reach through the whole body, so let it go on with **Extend** if it ends inside.

## Patch

![An opening is closed](images/tools/patch.webp)

Closes an opening with a surface. One click on its edge takes the whole opening, and a click on the surface takes every opening.

- **Position** spans it like a skin of soap.
- **Tangent** runs on from the faces around it without a kink, and "Bulge" makes that higher or lower.
- **Curvature** also bends like the faces around it.
- **Each edge its own way** gives every edge its own choice.
- **Runs through** takes sketches and curves that it has to touch.

It is sewn in at once: when the last opening is closed, the body is solid. Edges of a solid work too, for example those of a bore.

## Smooth joins for product shapes

A car body or a mouse shows every mistake in its reflections. What counts there is how two surfaces go over into each other. Wherever a new surface
meets an edge you choose it:

| On the card | Short | What it means |
| --- | --- | --- |
| **Position** | G0 | they only touch |
| **Tangent** | G1 | no kink, but reflections break there |
| **Curvature** | G2 | also equally bent: reflections run across |

[Check the joins](look-and-check.md#are-surfaces-smooth) when you are done.

## Blend surface

![A smooth skin from tube to tube](images/tools/blendsurface.webp)

Makes a smooth surface from one edge to another. Click the edge where it begins, then the one where it ends. Both ends begin with **Curvature**.

- **Strength** says how far it keeps the direction it starts with.
- **Lines along it** takes sketches or curves that lead it.
- An end can be a sketch too, and **Loft** can begin and end at edges with the same choice.

## Boundary surface

Makes a surface through lines that cross each other like a net. Draw the lines around the shape, and through it if you like, each in its own sketch
or curve. Then click them in any order: the tool sorts them into both directions by itself.

Lines have to meet. Where an outer line is an edge of another surface, you choose how it goes over there. Lines that all go the same way are
enough too.

## Match edge

Moves the edge of a surface onto another edge. Click the open edge that should move, then the one it should meet. The surface bends along, as far
back as **Reach** says.

## Untrim

Brings back what was cut away, also on surfaces from another program. Click the edge of a hole, or the surface for all of its holes, notches and borders.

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
