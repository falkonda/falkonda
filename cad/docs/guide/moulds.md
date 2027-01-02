# Make a mould

Falkonda puts a block around your part and cuts it into halves that come apart. It works for three ways of making many of a part:

| | How it is used |
| --- | --- |
| **Injection** | hot plastic is pressed into metal halves. For hundreds and more |
| **Silicone** | you print two trays, cast the halves in them, and pour resin into the halves. For some dozens |
| **Printed** | you print the halves and pour resin in, with a release agent. For a few |

## Your first mould

![The mould opens: a slide leaves first, then the halves](images/check/mould.webp)

1. Open a part and click **Mould** in the bar, in the group **Join, split and move**. Or look at **Can it be made?**, choose **Injection moulding** and
   click **Make the mould**.
2. Choose **Injection**, **Silicone** or **Printed**.
3. Press **Open the mould** and look at it. Blue and grey are the two halves, orange is what moves from the side.
4. Press **Save each piece**. Every half becomes a file of its own.

The mould is a step of the part like any other. Change the part, and the mould follows.

## What Falkonda chooses for you

Each choice stands on the card with its reason, and you can change it.

| | What is chosen | To change it |
| --- | --- | --- |
| **How it opens** | the direction that needs the fewest slides | click another direction |
| The line between the halves | level if it can be. If the edge of the part goes up and down, the line follows it | choose another direction |
| **Slides** | as many as are needed, up to **Slides at most** | type another number; 0 allows none |
| **Shrinkage** | what is usual for the plastic | **Another number** |
| **Filling** | a place on the line between the halves, where the way to the farthest corner is short | click a side |
| **Vents** | thin channels where the air is caught | switch them off |
| **Pins** | four that line the halves up. One stands elsewhere, so that the halves only fit one way round | switch them off |
| **The block** | thick enough for the size of the part | **Make it thicker or thinner** |

## Why is the cavity larger than my part?

Plastic shrinks as it cools, and resin as it hardens. So the cavity is made larger by that much, and the part comes out in the right size.
The usual numbers are rough. Ask your supplier for the exact one, or mould one part, measure it, and type what you find.

## When a part cannot come out

The card says why, and the place is marked on the part.

| It says | What helps |
| --- | --- |
| The part can't leave the mould | allow more slides, choose another direction, or make the part out of two |
| A slide would have to come in, and it is wider inside than its opening | open the hollow up, or close it with a second part. Bottles are blown, not poured |
| There is no line along which two halves could meet | choose another direction |
| The part itself is not sound | the file is damaged. Mend it first |

Every mould is tried out: each piece is pulled out on its way, and Falkonda looks whether it touches the part or another piece. The card says
what came out of it.

## Casting in silicone

1. Print **Tray for the upper half** and **Tray for the lower half**.
2. Pour silicone into both, up to the rim, and let it harden.
3. Take the halves out and put them together. The bumps show how they fit. A **Slide**, if there is one, is printed and put into
   its opening.
4. Stand them with the funnel up, put rubber bands around them and pour the resin in.

## Good to know

- Sides that lean by 1° or more come out far more easily. **Can it be made?** shows the ones that stand upright, and **Draft** leans them.
- Falkonda does not design cooling, ejector pins or the way the steel is milled. A mould maker looks at these.
- The depth of the vents is a usual number for the plastic. Too deep leaves a thin film at the edge, so begin with less.
- Resins get hot, and some are harmful to breathe. Read what stands on the bottle.

Without a window: `cad-app part.step --mould folder` makes the mould, says how it opens, and writes each piece as STEP and STL.
