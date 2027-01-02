# A case for a circuit board

Falkonda reads a board and makes a case that fits it: posts for its screws, openings for its plugs, holes over its lights, and a lid.

**When?** As soon as the plugs and the screw holes of the board have their places. The tracks can still change: a case made early shows
that a plug sits too far in while it is easy to move.

## Make it

![One click on Make a case, and the case stands around the board](images/case/make.webp)

1. On the first page click **Case for a circuit board** and choose the board, a `.kicad_pcb` file.
   Is the board open in Falkonda already? Then click **Make a case** at the top.
2. The case appears around the board, and its card on the right lists what was made. Point at a line in the card to see where it is.
3. The lid floats above, so that you can look inside. **Close the lid** puts it on.
4. Click **OK**.

To come back to the card, double-click the step **Case** on the left.

## Check these before you print

- **Openings:** each plug has a switch. Switch it off if its cable stays inside.
- **Room around the plugs:** the plug of the cable is wider than the socket. Measure yours, and give it more room if it needs it. Click an
  opening to change that one alone.
- **In the lid:** holes over lights, printed buttons, and holes for the screwdriver.
- **Height:** if the board has no 3D model for a part, a box stands in its place. Measure tall parts yourself and compare them with **Over the
  tallest part**.
- **Screws:** they hold **In the plastic** or **In brass**, which is an insert that you melt in. A board without holes lies on its corners, and the lid is pressed in.

> A printed case is no protection against mains voltage. If the board carries the mains, have someone qualified look at the board and the
> case before you use it.

## Change it

| | |
| --- | --- |
| Thicker walls, rounder corners | **Walls**, **Corners**, **Floor**, **Lid** |
| More room around the board | **Room for the board** |
| Slits for air, an opening for a fan | **Air** |
| A certain size outside | **Give it another size** |
| Something of your own, such as feet, vents or a logo | click **OK**, then use any [tool](tools.md) on it, also those for [plastic parts](plastic-parts.md) |

If the size you want is too small for the board, Falkonda says how large the board may be. In Falkonda with circuit boards,
**Change the board** then makes the board fit.

## Does it stay cool?

If something on the board gets warm, ask before you print: [Air and water](air-and-water.md) shows how warm it gets in the closed case, and what
a fan or slits change. Both stand in the card of the case under **Air**: click the sides where slits go, and the side for a fan. They keep clear of plugs and screws by themselves.

## The board changes

Save the board. A few seconds later the case says **The board file changed**. Click **Show what** to see what is different, and
**Take it over** to let the case follow. With **Not now** it stays as it is, and you can come back to it on its card.

## Print it

**Export**, **3D printing**, **Save file**. Case and lid lie side by side the way they print best. PETG or ABS stand more heat than PLA.

Print the case first and try the board in it before you print the lid.
