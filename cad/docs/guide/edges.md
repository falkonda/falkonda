# Edges, walls and faces

The form stands. Now it gets its finish: round edges that feel good, thin walls that save weight, and faces that go where they are needed.

**Do this late.** Every step here holds on to edges and faces of the steps before. The fewer steps come after, the less can go wrong.

## Fillet

![Two corners get round](images/tools/fillet.webp)

**Rounds edges.** Outside it makes them pleasant to touch. Inside it makes the part stronger, because sharp inner corners are where parts break.

1. Press `F` and click the edges. A click on a face takes all edges around it.
2. Type the radius and press `Enter`.

- **Smooth** makes light run over the edge without a break, as on a phone.
- **Changing** gives it another size along the way.
- It goes on along edges that run into each other smoothly. With **Go on along smooth edges** off, only the edges you clicked are taken. The
  same switch is on the card of the chamfer.

**What works best:** the largest radius first, then the smaller ones. If it fails, try a smaller number, or round first and make holes afterwards.

Up to version 0.7.0 this tool is called "Round".

### A radius that changes

A fillet that is **Changing** has a radius **At the start** and one **At the end**. **One more radius** puts another one between, at a place that is told in
percent of the length. On the part each radius has its arrow, and the picked one can be pulled along the edge. **Soft changes** leave no kink in the
size, and **Other way** swaps the ends. It goes on over edges that run into each other without a corner. A rim has no end, so there only the radii
between count.

## Chamfer

![The top edges are cut off](images/tools/chamfer.webp)

Cuts edges off straight: by one size, by **Two** sizes, or by a size and an **Angle**.

1. Press `Shift F` and click edges or a face.
2. Type the size and press `Enter`.

**Fillet or chamfer?** A chamfer is cheaper on a milling machine and helps a screw or a pin find its hole. At the lower edge of a printed part it is
better too: a fillet there hangs in the air, a chamfer of 45° does not.

The angle lies between the cut and the face that its size is measured on: 45° cuts both sides alike, less cuts flatter. It also holds where the faces do
not meet squarely. **Swap sides** measures on the other face; if you picked a whole face, the size is measured on that one. Where the faces lean to
each other differently along the edge, an angle does not say enough: give it two sizes there.

## Shell

![A block becomes a box](images/tools/shell.webp)

Hollows the part and leaves a wall. That is the quickest way to a housing, a lid or a cup.

1. Click **Shell**, then the face that should be open.
2. Type the wall and press `Enter`.

**Round first, then shell.** Then the inside gets round as well, and the wall is equally thick everywhere. For printing take a wall of at least 1.2 mm, better 2 mm.

## Draft

![Two walls lean](images/tools/draft.webp)

Tilts walls so that the part leaves its mould. A cast or moulded part with upright walls sticks.

1. Click **Draft**, then the walls.
2. **Fixed at** is the plane where the size stays as it is.
3. Type the angle and press `Enter`. One to two degrees are usual.

For a printer or a milling machine you don't need it.

## Press pull

![A face is pulled up](images/tools/press-pull.webp)

Drags a face, and the step that made it changes with it. It is the quickest way to try sizes: press `Q`, click a face, pull it or type a number.

It changes the step behind the face, so no new step is made. Where there is none, as on a part from another program, it offers **Offset face**.

## Offset face

![A block gets longer at one end](images/tools/offset-face.webp)

Moves faces out or in by a distance, also on a part from another program. The faces around grow or shrink until they meet them, and
fillets beside them keep their radius.

1. Choose **Offset face** and click the faces.
2. Pull the arrow or type a number. Below zero they go inwards.

On the wall of a hole it makes the hole narrower, or wider below zero. If it goes too far, the card offers the largest distance that works.

## Delete face

![A hole is taken away](images/tools/delete-face.webp)

Takes faces away, and those around them grow until the gap is closed. So you take holes, fillets and bosses off a part, also off one that came
from another program. There `Del` on a face does the same.

A hole or a boss goes only as a whole: if some of its faces are missing, the card offers to take all of them.

**If you made the part yourself,** delete the step in the list instead. That is cleaner.

## Replace face

**Lets a face take the place of another one.** Take it when a side should follow a curved face, or end level with another body.

1. Choose **Replace face** and click the face that should give way.
2. Click what stands under **Replace with**. That may be curved, and may belong to another body.

The walls around grow or shrink until they meet it.

## Split face

![A circle becomes a face of its own](images/tools/split-face.webp)

Marks a part of a face so that it can be chosen by itself: to move it with **Offset face**, to colour it, to draw on it, or to press on it in
[Strength and heat](strength-and-heat.md). The shape stays as it is.

1. Draw the outline on the face.
2. Choose **Split face**. Or click the faces first, and then a line of a sketch, a plane, another face or a surface.

A line that ends inside the face goes on straight to the border or to the next line. From a sketch beside the part the lines go **Both ways**, or
**One way** if only the near side should be divided.

Next: [Repeat, mirror, split and move](copies.md).
