+++
title = "Free PCB design and 3D CAD in one program"
description = "Design a circuit board and the 3D parts around it in one free, open source program for Windows and Linux. No account, no cloud."
+++

Falkonda designs circuit boards and the 3D parts around them, in one window. It is free, open source, and runs on Windows and Linux. It needs no account, and your files stay on your computer.

![The weather station placed, routed, in 3D and in the colours of its warmth](../pictures/falkonda-on-dark.webp)

## Circuit boards

- **From the schematic to the board.** Draw what connects to what. Falkonda places the parts and lays the tracks, or you do it by hand. [How that works](@/docs/place-and-route.md)
- **Tried before you order.** Switch the board on in the program, press its buttons, and see where it gets warm. [Run your board](@/docs/run.md)
- **Ready for the factory.** Gerber files, drill files, part positions and the parts list. [Files for the factory](@/docs/make.md)
- **Symbols and footprints are built in**: 22,946 symbols and 15,476 footprints by KiCad's library team. [Parts](@/docs/parts.md)

## 3D parts

- **Draw a shape and pull it up**, then add holes, threads, rounds and patterns. Each step can be changed later. [Your first part](https://github.com/falkonda/falkonda/blob/main/cad/docs/guide/first-part.md)
- **Print it.** The slicer is built in and warns about what would fail. [3D printing](https://github.com/falkonda/falkonda/blob/main/cad/docs/guide/printing.md)
- **See whether it holds.** Strength and heat of a single part are worked out in the program. It is an estimate, not a test. [Strength and heat](https://github.com/falkonda/falkonda/blob/main/cad/docs/guide/strength-and-heat.md)
- **Open STEP, Fusion 360 and SolidWorks files.** [Which files it reads](https://github.com/falkonda/falkonda/blob/main/cad/docs/guide/files.md)

## Both together

Click **Make a case** on a board, and you get a case with openings for its plugs and lights. Change the board, and the case can follow. [A case for a KiCad board](@/case-for-a-kicad-board.md)

## What you should know first

- It is an early test version. Look through every design before you order or print it.
- On Windows it was hardly tried on real computers so far. macOS has never been tried.
- A board with mains voltage must be checked by someone qualified.

## Start

[Install Falkonda](@/docs/install.md), then make [your first board](@/docs/first-board.md). You need no experience.
