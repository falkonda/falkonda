+++
title = "Make a case for a KiCad board"
description = "Open a .kicad_pcb file and get a 3D printable case with posts for the screws and openings for plugs, lights and buttons. Free and open source."
[extra]
menu = "A case for a KiCad board"
+++

Open a `.kicad_pcb` file, click **Make a case**, and Falkonda builds a case around your board. It has posts for the screws, openings for the plugs, holes over the lights, and a lid.

![A case around a weather station, its lid lifted, with holes for the screws, the plug, the lights and a button](../pictures/board-and-case.webp)

## Make it

1. [Install Falkonda](@/docs/install.md).
2. On the first page click **Case for a circuit board** and choose your `.kicad_pcb` file. If the board is open already, click **Make a case** at the top.
3. Look through the list on the right. Point at a line, and you see where it is on the case.
4. Change what you like: walls, corners, room around the board, the size outside.
5. Click **OK**. Then **Export**, **3D printing**, **Save file**.

Case and lid lie side by side for printing.

## Change the board, and the case follows

Move a plug and save the board. The case says **The board file changed**. **Show what** tells what is different, and **Take it over** moves the openings, the posts and the lid.

It goes the other way too. Give the case another size, or move a plug along its wall, and click **Change the board**. The edge, the screw holes and the plugs of the board move. Its tracks may have to be laid again. [A board and its case](@/docs/board-and-case.md)

## Measure before you print

- **The plug of a cable is wider than its socket.** Measure yours, and give the opening more room if it needs it.
- **A part without a 3D model** is a simple box in the case. Measure tall parts yourself.
- **Print the case first**, and try the board in it before you print the lid.

A printed case is no protection against mains voltage. If the board carries the mains, have someone qualified look at the board and the case.

The [guide to cases](@/docs/case.md) has the rest.
