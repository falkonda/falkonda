# Check it, choose the material

A mistake that is found on the screen costs a minute. Found on the finished part it costs the part. This page shows how to look inside, how to measure, and
how to say what the part is made of.

## Measure

![From one edge to the other](images/tools/measure.webp)

Press `I`, click one thing, then another. You get the distance, straight and along X, Y and Z, and the angle if there is one. Edges, faces, corners and
middles of holes all work.

For one thing alone you need no tool: click an edge or a face, and its length, radius or area stands at the right.

## Section

![The box is cut open](images/tools/section.webp)

Press `X` to cut the view open. The part stays whole. **Along**, **Across** and **Level** turn the cut, and the arrow moves it.

Take it to see whether walls are thick enough, whether a screw reaches its thread, and whether two parts touch inside.
**Look straight at it** turns the view square to the cut. **Keep open** lets you go on working with the open view.

The card also tells the area of the cut, its thinnest wall, and how stiff and strong a beam with this section is.

## Checks

With nothing chosen the right side shows weight, size and **Checks**. **Inertia** beside the weight opens the moments of inertia. The checks tell:

- whether every step works,
- whether the body is closed, without which it can't be printed or made,
- the thinnest wall. **Show** beside it points at it.

Look here before you print or export. **Can it be made?** beside it goes further: it judges printing, milling, sheet metal and moulding, and
mends much with one click: [Can it be made?](can-it-be-made.md). Whether the part holds a load says [Strength and heat](strength-and-heat.md).

## Are surfaces smooth?

![Lines of light run over the joins](images/tools/reflection.webp)

The button **How it looks** below the cube has four checks. They stand in **All tools** too, and `Esc` ends them.

- **Zebra stripes** break at a corner and have a kink where only the direction is equal.
- **Reflection lines** show the same, but they stay on the part while it turns. Choose the axis of the lamps and how many there are.
- **Curvature** colours how strongly the faces bend, with the radius at both ends of the scale. Blue is hollow, red bulges outwards, pale is flat.
- **Edge joins** measures every edge: the gap in millimetres, the angle, and the jump of the curvature in percent. Teal lines have the same bend,
  blue ones are smooth, orange ones are corners, and red ones have a gap. The worst places get a red dot.

Click an edge while **Edge joins** is on, and its numbers stand at the right. With **Measure** click two open edges of different surfaces. The numbers
come from the surfaces themselves, not from the triangles on the screen. An edge counts as continuous in **Curvature** below 0.001 mm, 0.05° and 1 %.

## What it is made of

![Aluminium becomes brass](images/tools/material.webp)

A material belongs to a body and brings its weight, strength and look. Press `A`, or open **Material** at the right.

1. Type what you look for, such as `304`, `nylon` or `teflon`, and press Enter. Or click one in the list.
2. For a surface that a workshop puts on it, click **Finish or colour**. What this material really gets comes first, such as anodising for aluminium or zinc for steel. It stands on the [drawing](drawings.md) and in the parts list, too.
3. Click **Done**.

- **Make your own** copies the material into one of yours. Change its name, its look and every number. It is in your list for the next part, and the file has it with it.
- **Take it off** removes an appearance that hides the look of the material.
- With several bodies, click one first to change only that one.
- Colours never change the weight or the strength.

**Choose it early.** Weight, strength and the look of every picture follow it.

## Colours and surfaces

Pick a face or a body and open **Appearance** at the right. Choose a plain **Colour**, or a surface such as brushed aluminium, glossy plastic or glass. The part shows it at once, and so does a [picture](pictures-and-videos.md) of it.

- A face goes before its body. **Like its body** takes the face's own away again.
- While the list is open, click other faces to go on with them. Hold `Shift` to pick several.
- **Clear** makes all faces look like their body.
- The weight stays that of the material.
