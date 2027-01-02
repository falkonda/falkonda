# Repeat, mirror, split, move and bend

Never build the same thing twice. A copy made here follows its original: change one, and all change.

## Pattern

![One hole becomes eight](images/tools/pattern-circle.webp)

**Repeats steps in a circle or in rows.** Make one hole, one tooth or one slot well, and let this tool do the others.

1. Press `P` and click what should repeat: a hole, a shape, or a body. Several steps go together.
2. **Circular** goes around an axis. Type how many there are.
3. Press `Enter`.

![One hole becomes a grid](images/tools/pattern-rows.webp)

**Rectangular** needs a distance and a count for each direction. Take it for holes in a plate, cooling fins and vents.

Give the count a name if it may change, such as `holes`. More about it: [Numbers and variants](numbers-and-variants.md).

**A sketch has a pattern too.** Take the one here for steps such as holes. It is faster with many copies, and the sketch stays simple.

### Single copies

In the card of a pattern every copy has a dot on the part. Click one:

- **Leave it out**, or press `Del`. The others stay where they are.
- **Move it** shifts this copy alone.
- **Its own size** lists the numbers of the steps that are repeated. Choose one and type what it should be here.
- **Like the others** takes that back, and **Make all alike again** does it for all of them.

A blue dot is a copy like the others, an orange one is different, a ring is left out.

## Mirror

![The other side gets the same post](images/tools/mirror.webp)

**Makes the other half.**

1. Press `Shift M` and click the steps or the body.
2. Click the plane between the halves. The **Right plane** is chosen already, which fits a part whose middle lies on the origin.
3. Press `Enter`.

**Plan it from the start:** if the part is the same left and right, put its middle on the origin. Then you draw half, and the other half never differs.

## Combine

![One body is cut out of another](images/tools/combine.webp)

Joins bodies, cuts one with another, or keeps only what they share. It comes into the bar with the second body.

1. Click **Combine**. **Body** is the one that stays, **Tool bodies** are those that work on it.
2. Choose **Join**, **Cut** or **Intersect**.
3. **Keep the tool bodies** leaves them there as well, for example to cut the seat of a motor out of a housing and keep the motor.

## Split

![A block is cut in two](images/tools/split.webp)

Cuts a body in two with a plane, a face or a surface. So a housing gets its lid, and a part that is too large for the printer goes into two pieces.

1. Click **Split**. With several bodies, click the one to cut.
2. Under **Cut with** click a plane or a face. The coloured line shows where it goes.
3. **Both** keeps both pieces as bodies. **One side** throws the other away.

For a cut that is not flat, take a [surface](surfaces.md).

## Move

![A body goes to a new place](images/tools/move.webp)

Shifts or turns a body, makes it larger or smaller, or leaves a copy.

1. Press `M` and click the body.
2. Pull an arrow, or type numbers beside **Along X**, **Along Y** and **Along Z**. **Turn** goes around the axis that is chosen.
3. **Size** scales it. **Each direction** has another size along X, Y and Z, for example to make up for plastic that shrinks.
4. **Leave a copy** keeps the first one where it is.

In an assembly take [joints](assemblies.md) instead. They hold parts together, while **Move** only puts them somewhere.

## Bend, twist, taper and stretch

![A bar is bent, and the planes are pulled](images/tools/flex.webp)

Changes the form of a finished body: a flat bar becomes a hook, a box a screw, a tube a cone. What lies outside of the two blue planes stays as it is and moves along.

1. Click **Bend or twist**. With several bodies, click the one you mean. It goes along its longest side; click an edge or an axis under **Along** for another way.
2. Choose **Bend**, **Twist**, **Taper** or **Stretch**, and pull the arrow in the middle or type the number.
3. Pull the two blue planes to where it begins and ends. **The whole body** puts them back to the ends.

- **Direction** is the side it bends to. **A quarter further** goes to the next side.
- **Keeps its length** says which layer of a bend is neither pulled nor pressed. With **Middle** a bar keeps its volume. **Inside** and **Outside** fit when the length of that side matters.
- **Stays in place** is the end that doesn't move.
- **All around** tapers width and height, **One direction** only one of them.

The card says how true the result is. **Exact** means that every face is precisely the form it should be: a flat bar bent around an axis gets real cylinders, which a mill and another program know as such.
**Smooth** means a free surface, and how far it is away from the true form at most.

If a body would run into itself, the step says from which angle on, and a button beside it takes the largest whole number that works.

For a part that is cut flat and then folded, take the [sheet tools](sheet-metal.md): they know how much material a bend needs. In a [script](partscript.md) the words are `b.bend(90)`, `b.twist(45)`, `b.taper(0.5)` and `b.stretch(1.5)`.

Next: [Curves in space](curves.md), or [Check it, choose the material](look-and-check.md).
