# Can it be made?

A shape can look right on the screen and still be impossible to make. This page says at once whether your part can be printed, milled, bent
from a sheet or moulded, what stands in the way and why, and it mends what it can with one click.

## Open it

![Four sharp corners stand in the way of milling, and one click rounds them](images/check/make.webp)

Pick nothing and click **Can it be made?** beside **Checks** at the right, or in the bar at the top, or type it in the search (`Ctrl K`).

On the left are the four ways of making a part, each with its answer:

| Sign | What it means |
| --- | --- |
| Check | It can be made as it is |
| Orange | It can be made, but it costs more or needs care |
| Red | It cannot be made like this |

The way that goes with the material is looked at first. Click another one to see its reasons.

## Read the reasons

On the right stands every point with its reason. Click one: the view turns to the place, and lines show what is meant. `W` goes on to the next.

1. Click a point.
2. Read why it matters.
3. If there is a button below it, it mends the point. The repair is a step like any other: undo it with `Ctrl Z`, or change its numbers later.

If a repair does not work out on your shape, the part is put back as it was.

## The colours

| In the bar | What it shows |
| --- | --- |
| Problems | Orange costs more, red cannot be made |
| Wall thickness | How thick the material is behind every place. Point at it to read it. |
| Undercuts | What a straight cutter or the two halves of a mould do not get to. For printing: what hangs in the air. |
| Inner fillets | How tight the corners inside are. Red lines have no radius at all. |

**Section** cuts the part open, so that you can point at its inside, too.

## What each way asks for

**3D printing.** The part is really sliced for your printer. It has to fit on the plate, hold on to it, and stand without falling over.

**Milling.** A cutter turns and comes from outside. So it cannot make a sharp corner in a pocket, it does not get into a closed hollow, and
long thin cutters bend. A fillet of a third of the depth of a pocket is cheap to cut. Holes up to 10 times as deep as wide are easy.

**Sheet metal.** The part has to be equally thick everywhere and to unfold flat. Holes stay away from bends, and the radius of a bend depends
on the material.

**Injection moulding.** Two halves of steel close around the part and open along one line. Sides lean by 1° or more so that they slide out.
Walls are equally thick, not too thin to fill and not too thick to cool. What the two halves do not let go of needs a slide, which makes the
mould dearer. You choose the plastic and the way the mould opens; **Best** takes the one that needs the fewest moving pieces.

## How far to trust it

These are the usual limits of ordinary shops. A good shop often does more for more money, and yours has the last word. Threads that are only
drawn are not looked at. The page says nothing about whether a part is strong enough: that is what
[Strength and heat](strength-and-heat.md) is for.
