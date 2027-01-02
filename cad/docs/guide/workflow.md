# How to build anything

Every part, from a hook to a gearbox, is built the same way: draw a flat shape, make it solid, build on it, finish the edges, check it. Here you
build a wall bracket and learn why each step comes where it does. It takes about fifteen minutes.

![The finished bracket](images/workflow/bracket.webp)

## Before you click: three questions

1. **From which side does it show its form best?** Draw that side. A bracket is an "L" from the side, and only a rectangle from the front.
2. **What is the same left and right?** Build one half and mirror it, or put the middle of the part on the origin.
3. **What may change later?** The width, the screw, the thickness: give those a number you can find again.

The **origin** is where the coloured lines cross. A part that begins there is easier to mirror, to measure and to put together with others.

## 1. Draw the main shape

![The bracket drawn from the side](images/workflow/draw.webp)

1. Click **Sketch** and the **Right plane**, because the "L" is seen from the side.
2. Press `L`. Begin at the origin and click the six corners. Roughly is enough.
3. Click the first point again. The shape turns blue: it is closed, so it can become solid.

Leave out holes and round corners. They come later as steps of their own, and then you can change each one alone.

## 2. Give it its sizes

![Every line gets its number](images/workflow/size.webp)

1. Press `D`, click a line, type its length and press `Enter`.
2. Go on until the right side says that nothing can move any more.

A sketch that is held everywhere never changes by surprise. One that is not held still works, and you can drag its corners to try things out.

**Use a rule where you can, and a number where you must.** Two lines that should be equally long get **Equal**, not the same number twice. Then
one change is enough. More about it: [Dimensions and constraints](sketches.md#dimensions-and-constraints).

## 3. Make it solid

![The shape is pulled out to both sides](images/workflow/extrude.webp)

1. Press `E` and type the width, `80`.
2. Click **Both**, and press `Enter`.

**Both** pulls the same amount to each side. So the middle of the bracket stays on the origin, and you can mirror around it.

## 4. Add the holes

![A screw hole, and its mirror image](images/workflow/holes.webp)

1. Press `H`, choose the screw, for example **M5**, and click the face where the hole goes.
2. Press `Shift M` and `Enter`. The second hole is the mirror image of the first one.

Take **Hole**, not a circle that you cut out. It knows how wide a hole for an M5 is, and how large and deep its head sits. Choose another screw later, and
all of that changes with it. The mirrored hole follows as well.

## 5. Make it strong

![A rib grows between the two sides](images/workflow/rib.webp)

1. Click **Sketch**, then the **Right plane**, and draw one slanted line between the two sides. Press `Enter`.
2. Choose **Rib**, type how thick it is and press `Enter`.

It grows from the line until it meets the part. A rib makes a bracket many times stiffer and weighs almost nothing. A thicker plate costs far more
plastic for the same.

## 6. Round the edges, last

![Edges get round](images/workflow/edges.webp)

1. Press `F`, click the edges, type `3` and press `Enter`.

Edges come at the end for a good reason: each one has to be found again when the part changes. The fewer steps come after them, the less
can go wrong. The inside corner is the one that breaks first, so round that one generously.

## 7. Change your mind

![One number, and everything follows](images/workflow/change.webp)

On the left stands every step, in the order it was made.

- Click a step and change its numbers on the right.
- Double-click a sketch to draw in it again.
- Drag a step up or down to do it earlier or later.
- Click beside **Parameters** to name a number that counts in several places, such as `wall`. Then [change it once](numbers-and-variants.md).

Everything after the step is built again by itself. That is why it pays off to draw the main shape well.

## 8. When a step fails

![A step that no longer fits is put right](images/workflow/repair.webp)

Sometimes a change takes away what a later step needs, such as an edge that was round. The step is marked, and nothing is lost.

1. Click the marked step. Its card says what is wrong.
2. Change its number, or choose its edges again.
3. Or press `Ctrl Z` and try another way.

Always put the **first** marked step right. The ones after it often work again by themselves.

## 9. Check it before you make it

![Measured, cut open and checked](images/workflow/check.webp)

- `I` measures: click one thing, then another.
- `X` cuts the view open, so that you see inside. The part stays whole.
- With nothing picked, the right side shows weight, size and **Checks**. **Show** goes to the thinnest wall.
- [Strength and heat](strength-and-heat.md) says whether it holds the load.
- [Air and water](air-and-water.md) says whether the board in its case stays cool, and how hard the wind pushes.

## Which tool for which form?

| It looks like | Take |
| --- | --- |
| the same outline all the way, such as a plate or a profile | [Extrude](solids.md#extrude) |
| round about a middle, such as a knob, a wheel or a bottle | [Revolve](solids.md#revolve) |
| a shape that follows a path, such as a pipe or a handle | [Sweep](solids.md#sweep) |
| one shape that turns into another one, such as a funnel | [Loft](solids.md#loft) |
| a box with thin walls | Extrude, then [Shell](edges.md#shell) |
| bent out of one sheet of metal | [Sheet metal](sheet-metal.md) |
| two halves that snap or screw together | [Plastic parts](plastic-parts.md) |
| made of bars, such as a table, a rack or a stand | [Frame](frames.md) |
| made of boards, such as a cabinet, a drawer or a laser cut box | [Wood](wood.md) |
| soft, like a mouse, a handle or a helmet | [Form](forms.md) |
| free, but through given lines, like a car body | [Surfaces](surfaces.md) |

## Habits that save hours

- Draw simple sketches and many of them. Three easy ones are better than one with everything in it.
- Large forms first, then holes, then edges.
- Put numbers on what matters, and let rules do the rest.
- Mirror and repeat instead of drawing the same thing twice.
- Give important steps a name: click the name twice and type.
- Turn the part around after each step. Most mistakes are seen at once.

Next: [Draw anything in a sketch](sketches.md), or go straight to [the tools](tools.md).
