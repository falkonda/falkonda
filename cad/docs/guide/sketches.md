# Draw anything in a sketch

Almost every part begins with a sketch: a flat drawing that is pulled up into something solid, or pushed in to cut. This chapter shows every drawing
tool, one film each: how it goes, when it is the right one, and what to look out for.

![A rectangle with two typed numbers](images/sketches/rectangle.webp)

## From a drawing to a part

1. Click **Sketch**, or press `Shift S`. `L`, `C` and `R` do the same and put the line, the circle or the rectangle into your hand.
2. Click what to draw on: any flat face of the part, or one of the three planes. With an empty project the **Top plane** is a good start.
3. Choose **Rectangle**, click one corner, and move the pointer.
4. Type `60`, press `Tab`, type `30`, press `Enter`. Typed numbers stay as dimensions.
5. Press `E`. The sketch is done and becomes the shape to pull.
6. Type how high, for example `12`, and press `Enter`.

To change it later, double-click the sketch in the list of steps.

**The order that works best:** draw it roughly, say what belongs together with [constraints](#dimensions-and-constraints), then type the numbers. The other way round every
number pulls the drawing out of shape.

## All tools of a sketch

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
| **Text** | | words on a point, or along a line, a circle or a curve |
| **Fillet** | `F` | rounds corners |
| **Chamfer** | | cuts corners off straight |
| **Trim** | `T` | cuts a line off where it crosses others |
| **Extend** | | lets a line go on to the next one, or two lines meet in a corner |
| **Split** | | cuts a line in two without a gap |
| **Offset** | `O` | a copy at the same distance all around |
| **Move** | `M` | moves, turns or scales what you pick, or a copy of it |
| **Pattern** | | repeats what you pick in rows or in a ring; the copies follow the original |
| **Mirror** | | a copy that follows the original |
| **Project** | `P` | brings edges, whole faces, round outlines and other sketches into the drawing, and follows them |
| **Import** | | puts a DXF or SVG file into the drawing |
| **Dimension** | `D` | lengths, distances, diameters and angles |
| **Construction line** | `X` | dashed lines that guide others and never become part of a shape |

In a small window some or all tools show only their picture. Point at one to read its name.

## Lines and arcs

![Lines, then a smooth arc, then closed](images/sketches/line.webp)

1. Press `L` and click corner after corner. Each line begins where the last one ended.
2. Press `A` for a round piece. It leaves the last line without a kink. The next one is straight again.
3. Click the first point to close the shape, or press `Esc` to leave it open.

**Use it for:** every outline that is not simply a rectangle or a circle. While you draw, type a length at any time and press `Enter`.
Lines that are almost level or upright become exactly so. Hold `Alt` if you don't want that.

![An arc through three points](images/sketches/arc.webp)

**Arc** (`A`) makes a single arc: click its two ends, then how far it bulges. Take it for a bow between two things that are there already.

## Rectangles

You saw it at the top: `R`, one corner, two numbers with `Tab` between them.

**From the middle:** on the right, under **Start from**, choose **The middle**. Click the origin, and the rectangle lies evenly around it. That is the best start for
most parts, because you can mirror them and turn them around their middle.

## Circles

![Two circles around one middle](images/sketches/circle.webp)

1. Press `C`, click the middle and type the diameter.
2. Click the same middle again for a second circle. Together they make a ring.

**A shape inside a shape is a hole.** Pull up the ring, and the inner circle stays open. For a screw hole take the tool
[Hole](solids.md#hole) on the finished part instead: it knows the sizes of screws.

## Slots

![A slot with length and width](images/sketches/slot.webp)

Click the two ends, or type how far they are apart, then the width.

**Use it** where a screw should be able to move a little, so that you can adjust the part when you put it together.

## Polygons

![A hexagon](images/sketches/polygon.webp)

Click the middle, then a corner. On the right choose how many **Sides** it has.

**Use it for:** nuts, knobs and pockets in which a nut must not turn.

## Ellipses and conics

![An ellipse](images/sketches/ellipse.webp)

- **Ellipse:** click the middle, then half its length and half its width. Its two dashed half axes carry the dimensions. For an arc of an ellipse choose
  **A part**, then click both ends.
- **Conic:** click both ends, then the corner it leans to, then how full it is. A **Fullness** of 0.5 is a parabola, less is a part of an
  ellipse, more is a hyperbola.

**Use them for:** soft forms that a circle can't make: a handle, a lampshade, the front of a case.

## Round and cut corners

![Two corners get round, one is cut off](images/sketches/fillet.webp)

- **Fillet** (`F`): click a corner and type the radius, then click the others.
- **Chamfer:** click a corner and type its size. The others you click keep the same size. **Two** gives each line its own size,
  **Angle** a size and an angle. The first number belongs to the line you point at. What was measured to the sharp corner stays.

**Here or on the solid?** Corners that belong to the form, such as those of a plate, may be round in the sketch. Edges that are only
there to feel good or to be strong are better made [on the solid](edges.md#fillet) at the end.

## Trim, extend and split

![Lines are cut off where they cross](images/sketches/trim.webp)

- **Trim** (`T`): click the piece that should go. It is cut off where it crosses other lines. Draw lines across each other without care, then trim
  what is too much: that is often the quickest way.
- **Extend:** click a line, an arc or a curve near the end that should go on. It runs to the next line and stays on it.
  Drag from one line to another, and both end in one corner, made longer or cut off as needed.
- **Split:** click a line where it should be cut in two. Near a crossing or the middle it takes exactly that place. The new point can be
  dragged along the line, and a size of the whole line stays.

## The same outline, a little smaller

![An outline inside the outline](images/sketches/offset.webp)

**Offset** (`O`): click an outline, move to the inside or the outside and type the distance.

**Use it** for walls, rims and lids that must fit: draw the outside once, and offset it by the thickness of the wall. The copy follows when you change the original, so the
wall stays equally thick.

## The other half for free

![Half a shape becomes a whole one](images/sketches/mirror.webp)

1. Draw one half, and a line in the middle. Press `X` to make that line a construction line.
2. Pick the half, take **Mirror** and click the middle line.

The other half follows every change. **Use it** wherever left and right are the same: half the work, and it can never get crooked.

## Construction lines

A **Construction line** (`X`) is dashed. It guides others and never becomes part of the shape. **Use it** for middles, for the circle on which holes lie, and
to measure from. Pick any line and press `X` to change it into one, and back.

## Repeat things in rows and rings

![Six holes from one](images/sketches/pattern.webp)

- Pick what should be repeated and take **Pattern**, or take it first, click the things and press `Enter`.
- On the right choose **Rectangular** or **Circular**, and type **How many** and the **Distance**. With **First to last** you give the whole
  length instead. More **Rows** make a grid. **Direction** turns a row, and **Along** makes it follow a line you click.
- A ring goes around the origin. Click the name beside **Around**, then a circle or a point, to choose another middle.
- The copies follow the original: change a size or a line of it, and all of them change. Constraints and dimensions belong to the original only.
- **Drag** a copy to change the distance. Double click a copy to leave it out, and again to bring it back.
- `E` pulls all of them up. Pick the plate around them instead, and they become holes. More copies later on belong to it as well.
- **Turn into lines** makes ordinary lines of the copies. Texts are not repeated.

## Move, turn, scale and copy

![A circle is moved](images/sketches/move.webp)

- Take **Move** and click what should move. **The whole outline** or **One line** says what a click takes.
- **Pull** it to its place. Take it by one of its points, and that point goes exactly onto another one.
- The knob turns it about the round mark. Pull the mark first to turn about another place.
- The exact numbers stand on the right: **To the right**, **Up**, **Turned by** and **Times as large**. `Enter` keeps it, `Esc` brings it back.
- **Leave a copy** keeps the original. The sizes of the copy follow those of the original, unless it is larger or smaller.
- Constraints, dimensions and texts go along. A level line that is turned gets an angle instead. A size to something that stays takes the new number.

## Use lines of the part

![An edge of the part comes into the sketch](images/sketches/project.webp)

- **Project** (`P`) with **Seen from above** takes edges, faces, lines of other sketches and curves in space as they lie under the sketch.
- In a part that stands in an assembly, **Project** takes edges of the parts beside it too. See [Put parts together](assemblies.md#change-a-part-between-the-others).
- **Cut through** takes the lines where the sketch itself cuts through the part, for example a hole that is cut lengthwise.
- Everything keeps its exact form. A circle seen at an angle becomes one ellipse, and a curve stays one curve that you can offset, trim or
  extrude. So a curve from a formula can shape a plate, a cam or a wave.
- Both follow when the part or the curve changes. Pick such a line and choose **Let go of the original** to move it by hand.

## Free curves

![A smooth curve, then one point is dragged](images/sketches/spline.webp)

**Use them for:** forms that should look good more than they must fit: handles, bodies, logos. Take as few points as you can. A curve through three
points is smoother than one through ten.

- **Spline:** click point after point. `Enter` or a double-click ends the curve, a click on the first point closes it. On the right you
  choose whether the curve **Runs through** the points or **Is pulled** by them.
- Drag any point to bend the curve. Click the curve, then **Add a point here**. Click a point and press `Delete` to take it off again.
- **Set the direction here** gives a point a handle: turn it for the direction, pull it for how straight the curve leaves. A handle is a
  construction line, so constraints and dimensions hold it too.
- **Equal curvature** joins two curves that meet at an end so that light runs over the joint without a break. Pick both, one of them a
  free curve, then the button. Lines, arcs, ellipses and copies work as the other one. Tangent only makes the direction the same.
- **Set the bend here** at the end of a spline gives it one more point: pull it to say how much the curve bends there. **Let the bend go**
  takes it away.
- **Show the curvature comb** on the card of a curve draws teeth that are as long as the curve bends. A step between two teeth at a joint is
  a visible edge on the part. The card also shows the **Tightest radius**.
- **Offset** (`O`) works on curves too, alone or in a row with lines and arcs. The copy follows its curve, and one size drives it. Where the
  curve would get too tight for that distance, the program says how far it can go.
- Curves stay exact in the solid, in STEP and in scripts. They are not cut into little lines.

## Words in a sketch

![A word in a sketch](images/sketches/text.webp)

- Take **Text** and click an empty place, then type. The words stand on a point that you can drag or hold with sizes.
- Click a line, a circle or a curve instead, and the text follows it, also when the line changes. Round a circle it stands outside
  or inside, where you point.
- **Drag** a text along its line or away from it. The card on the right has the height, the strokes, **Above the line**, **Along the line**,
  **Room between letters**, **On the other side** and **Mirrored**.
- `{width}` in the words shows the value of the parameter `width`.
- Letters are closed shapes. Pick the text and press `E` to raise it, or pull up a plate around it to get the letters as holes.
- **Turn into lines** makes ordinary lines of the letters. After that the words cannot be typed again.

## Start from a drawing or a picture

- **A DXF, DWG or SVG file:** open it, drop it on the window, or choose **Import** in a sketch. Lines, arcs and curves stay exact. Choose
  its layers, its unit and where it goes, then **Put it in**. After that it is a drawing like any other one.
- **A photo or a scan:** open it, or choose **Canvas** under **All tools**. Click two points whose distance you know and type
  that distance: now it has its true size. Draw over it with **Draw over it**, or click **Trace it** to get its outlines as lines and arcs.
- For a good trace use a picture with clear edges, taken straight from the front or made on a scanner.

## Dimensions and constraints

This is what makes a drawing on a computer better than one on paper. A **dimension** is a number that holds. A **constraint** is a rule that holds.

![A length is typed, and the line follows](images/sketches/dimension.webp)

**Dimensions:** press `D` and click

- a line for its length, or a circle for its diameter,
- two lines or two points for the distance between them,
- two lines that lean to each other for the angle.

Type the number. Click any number later to change it, and the drawing follows.

![Crooked lines get level and upright](images/sketches/constraint.webp)

**Constraints** say that lines are horizontal, vertical, equal, parallel and so on. They come by themselves while you draw. You can also pick one or
two things and choose a constraint on the right. Hold `Shift` to pick the second one. Hold `Alt` while drawing to place a point freely, without a constraint.

| You want | Pick | Choose |
| --- | --- | --- |
| a straight, level edge | a line | **Horizontal** or **Vertical** |
| two holes of the same size | two circles | **Equal** |
| a hole exactly in the middle | the point and the line | **Midpoint** |
| an arc that runs into a line without a kink | the arc and the line | **Tangent** |
| two circles around one middle | two circles | **Concentric** |
| sides that never lean to each other | two lines | **Parallel** or **Perpendicular** |

### Is it held?

![A corner is dragged, then held](images/sketches/still-move.webp)

Falkonda says how many things **can still move**. Put the tool down and drag them to see how. **Hold both here** pins them where they are.

- **Everything is held** means that nothing can change by surprise. That is the goal for parts you want to keep.
- A sketch that can still move works too. It is not needed to go on.
- If two rules fight each other, Falkonda says which ones, and lets you take one of them out.

## It does not become solid

Only closed shapes do. If a corner is open, Falkonda says so and offers **Join the ends** or **Close with a line**.
