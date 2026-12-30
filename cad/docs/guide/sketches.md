# Sketches

A sketch is a flat drawing. Pull it up and it becomes solid, or push it in and it cuts.

## From a drawing to a part

1. Click **Sketch**, or press `Shift S`.
2. Click what to draw on: any flat face of the part, or one of the three planes. With an empty project the **Top plane** is a good start.
3. Choose **Rectangle**, click one corner, and move the pointer.
4. Type `60`, press `Tab`, type `30`, press `Enter`. Typed numbers stay as sizes.
5. Press `E`. The sketch is done and becomes the shape to pull.
6. Type how high, for example `12`, and press `Enter`.

To change it later, double-click the sketch in the list of steps.

## What you can draw with

| | Key | |
| --- | --- | --- |
| **Line** | `L` | lines in a row; `A` makes the next one a smooth arc |
| **Arc** | `A` | two ends, then how far it bulges |
| **Circle** | `C` | centre and size |
| **Rectangle** | `R` | corner to corner, or from the middle |
| **Slot** | | a long hole: its two ends, then its width |
| **Polygon** | | equal sides, for nuts and knobs |
| **Ellipse** | | centre, half its length, half its width; all of it or a part |
| **Spline** | `B` | a smooth curve through points, or pulled by them |
| **Conic** | | leans into a corner: part of an ellipse, parabola or hyperbola |
| **Round** | `F` | rounds corners |
| **Trim** | `T` | cuts a line off where it crosses others |
| **Offset** | `O` | a copy at the same distance all around |
| **Mirror** | | a copy that follows the original |
| **Project** | `P` | brings edges, whole faces, round outlines and other sketches into the drawing, and follows them |
| **Size** | `D` | lengths, distances, diameters and angles |
| **Helper line** | `X` | dashed lines that guide others and never become part of a shape |

In a small window the bar shows the pictures alone. Point at one to read its name.

## Free curves

- **Spline:** click point after point. `Enter` or a double-click ends the curve, a click on the first point closes it. On the right you
  choose whether the curve **Runs through** the points or **Is pulled** by them.
- Drag any point to bend the curve. Click the curve, then **Add a point here**. Click a point and press `Delete` to take it off again.
- **Set the direction here** gives a point a handle: turn it for the direction, pull it for how straight the curve leaves. A handle is a
  helper line, so rules and sizes hold it too.
- **Ellipse:** its two dashed half axes carry the sizes. For an arc of an ellipse choose **A part**, then click both ends.
- **Conic:** click both ends, then the corner it leans to, then how full it is. A **Fullness** of 0.5 is a parabola, less is a part of an
  ellipse, more is a hyperbola.
- Curves stay exact in the solid, in STEP and in scripts. They are not cut into little lines.

## Sizes and rules

- **Sizes:** press `D` and click a line, a circle or two things. Click any number to change it.
- **Rules** say that lines are level, upright, equal, side by side and so on. They come by themselves while you draw. You can also pick
  two things and choose a rule on the right.
- Hold `Alt` to place a point freely, without a rule.
- Falkonda says how many things **can still move**. Put the tool down and drag them to see how. A shape that cannot move any more never
  changes by surprise, but it is not needed to go on.

## It does not become solid

Only closed shapes do. If a corner is open, Falkonda says so and offers **Join the ends** or **Close with a line**.
