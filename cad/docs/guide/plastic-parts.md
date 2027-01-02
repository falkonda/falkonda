# Plastic parts that fit together

A case of two halves needs more than walls: something for the screws, something that clicks, and an edge that keeps dust and light out.
Each of these is one tool here. All sizes follow from your wall, your plastic and the way the part is made.

**When?** As soon as the outside shape stands and is hollow. Cut it in two first, then add what joins the halves.

**How it is thought.** Every tool works on both halves at once: a hook gets its catch, a lip its groove, a boss the hole for its screw. The gap
between them is always the same, because both come from the same numbers.

## A case that snaps shut

![A hollow box is cut in two, gets four hooks and a lip](images/plastic-parts/case.webp)

1. Make the outside with [Box](solids.md) or [Extrude](solids.md#extrude), and hollow it with [Shell](edges.md#shell). Choose no open face: it stays closed.
2. Cut it in two: **Plane** at the height where it should open, then **Split** and `Enter`. It takes the plane you just made.
3. Click **Snap hooks**. One hook stands on each side already. Press `Enter`.
4. Click **Lip and groove** and press `Enter`.

While you work, the half in front is see-through. Turn the part around and the other one is.

Say at the top of the card whether the part is **3D printed** or **Moulded**, and choose the **Plastic** at its end. Both change all sizes.

## Snap hooks

![A click on the seam puts one more hook there](images/plastic-parts/hooks.webp)

- **One more:** click the line between the halves, or the wall near it. **One less:** click its dot, then `Del`.
- **Somewhere else:** drag its dot along the edge. It stops at the middle and across from other hooks. Hold `Alt` for a free place.
- **Stays shut** takes a tool to open. **Opens again** gives the hook a slope on both sides.
- **Window** lets it show outside, where you can press it open. **Pocket** hides it. **Automatic** takes a window where the wall is too thin for a pocket.

The card says what nobody sees on the drawing:

| | |
| --- | --- |
| **Bends by** | so far the hook goes aside while it slides in |
| **Stretches its root by** | how much the plastic is stretched there, and how much it may be |
| **Push to close**, **Pull to open** | the force for each hook, in newtons |

Is the stretch red? Make the arm longer or the hook less deep, or click the arrow beside your number: then it is worked out again.

> The numbers come from the formulas the makers of plastics publish, for a hook that is used a few times. Prints count half, because their layers
> part before they stretch. Print one corner and try it before you print the whole case. Lay the part so that the hooks do not stand upright in layers, if you can.

## Lip and groove

![The view cut open: the lip goes into its groove](images/plastic-parts/lip.webp)

Half of the wall of one part goes into the other one, all the way round. It keeps the halves in line and dust out. **Outside** puts it at the
outer side of the wall. **Shadow gap outside**, under **More sizes**, leaves a fine line around the case, which hides small differences.

Hooks and lip go together in any order. The lip leaves room for the hooks.

## Screw boss

Click the floor inside, once for each screw, or **One in each corner**. The boss reaches up to the other half, and that half gets the hole and the
seat for the head.

- **Brass insert:** melted in with a soldering iron. It holds best in a print and stands many screwings.
- **The plastic itself:** a screw that cuts its own thread. Cheaper, for a few times.
- The card says which screw to buy.

## Living hinge

Click a plate where it should fold. The plastic is thinned to a film there. Only **PP** and **PE** last for thousands of times, and **TPU** in prints. With
any other plastic the card says so.

## Vent

Click a wall. Slots, round holes or a honeycomb let air through. Openings with something behind them are left out. The card says how much air gets
through and what stays outside.

## Feet

Four feet stand below the part, or three if you type 3: then it never rocks. **Stick-on** makes shallow seats for rubber feet instead.

## Your own numbers

Each size follows by itself until you type one. Then it stays, and the arrow beside it lets it go again. **More sizes** shows the rest.
