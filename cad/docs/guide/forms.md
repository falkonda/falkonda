# Forms

A form is shaped like clay. You begin with a box or a ball, pull at its faces, and it stays smooth all the time. When it is done it becomes an exact
solid, which takes holes, fillets, a shell and a file for the workshop like any other.

![A game controller, pulled out of a box](images/forms.png)

**When to take a form:** for everything a hand holds or a head wears: a mouse, a handle, a controller, a helmet, the shell of a robot. For flat sides
and round holes the [solid tools](solids.md) are faster and exact to the number.

## Begin

Click **Form** in the bar of an empty part, or under **All tools**. If a flat face is picked, the form stands on it and grows into the part.

At the right you choose what comes closest: a box, a sphere, a cylinder, a torus or a flat piece. A closed shape of a sketch works too. Type its size.
**Take few faces.** Three by two is enough for a mouse; more can come later where they are needed.

## Pull

Click a face, an edge or a point. Three arrows appear in its middle.

| | |
| --- | --- |
| pull at an arrow | moves it that way, in steps; `Ctrl` goes without steps |
| pull at the dot | moves it freely, across what you see |
| pull at a bow | turns it, 5° at a time |
| pull at a small box | makes it longer or shorter; with `Shift` in all ways alike |
| hold `Alt` while you pull | new faces come out, for a grip or a neck |

`Shift` and a click picks more, and `Shift` with a drag beside the form picks with a frame. A double click on an edge takes all edges that follow it.
`G` takes everything around what is picked, `A` everything. At the right stand place and size as numbers, and **Takes along**: so far around it the
rest comes along, less and less.

## The tools

They stand in the bar while a form is open. One that has nothing to work on is grey and says what it waits for.

| | Key | What it does |
| --- | --- | --- |
| **Add shape** |  | one more box, ball or sketch in the same form |
| **Extrude** | `E` | pulls new faces out of the picked ones, or out of the edge of an opening |
| **Inset** | `I` | a smaller face inside each picked one, for a rim or the well of a stick |
| **Loop** | `L` | a new row of edges across the picked one |
| **Subdivide** |  | four faces for each one, and the shape stays as it is |
| **Bridge** | `B` | a tube between two places: through the form, or from one piece to the other |
| **Fill hole** | `F` | closes an opening, or all of them |
| **Weld** | `W` | makes one point of the picked ones |
| **Delete** | `Del` | faces leave an opening, edges and points melt into their neighbours |
| **Sharpen** | `C` | makes edges hard, and once more soft again |
| **Smooth** |  | lets dents and bumps relax |
| **Flatten** |  | puts the picked points into one plane |
| **Symmetry** | `Y` | what you do on one side happens on the other, until you switch it off |

After a tool its number stands at the right. Type another one, and it is done again with that.

**Edges** are soft until you sharpen them, and anything between: 0 % is round, 100 % is a hard edge. Two loops close to each other also make a tight bend.

## Finish

`Enter` or **Done** makes the solid. It is one step in the list; a double click on it opens the form again, and everything after it follows.

A form with an opening becomes a [surface](surfaces.md). Give it a wall with **Thicken**, as for a helmet or a hood.

With nothing picked, the right side tells what the solid will be like: the smallest radius outward and inward, and the largest step in curvature.
**A wall of a shell has to be thinner than the smallest radius outward.** If a red dot appears, the form runs through itself there: pull these faces apart.

## How exact it is

The solid is at most 0.005 mm beside the soft surface you see. Its direction is the same on both sides of every seam, so there is no kink except where
you sharpened an edge. Where three or five faces meet in a point, the curvature makes a small step; the right side says how large it is.

## As text

```
f=form(box(62,110,38),n=[2,4,2])
f.symmetric(X)
f.sharp(bottom)
f.at([0,0,-14],f.points(front and top))
mouse=f.solid()
```

All moves have the same names in [PartScript](partscript.md).

Next: [Surfaces](surfaces.md).
