+++
title = "A free autorouter for KiCad boards"
description = "Open a KiCad board, route all connections with one key, and save it as a KiCad file again. Free, open source, for Windows and Linux."
[extra]
menu = "Autorouter for KiCad"
+++

Falkonda opens your KiCad board, lays all its tracks and saves it as a KiCad file again. It is free, open source, and needs no account. Your board stays on your computer.

![Tracks around a chip, laid by the autorouter](../pictures/tracks-around-a-chip.webp)

## Route a board

1. [Install Falkonda](@/docs/install.md) and make a copy of your project.
2. Open the `.kicad_pcb` file.
3. Press `Shift` `W`, **Route all connections**. No part moves.
4. Press `F7` for the list of mistakes, and look through the board.
5. Save it with `Ctrl` `S`, and go on in KiCad if you like.

It goes by the widths, gaps, vias and net classes of your project. You can also say which nets go first, which layers to use and when to stop: [routing rules](@/docs/routing-rules.md).

Without a window:

```sh
ecad route my-board.kicad_pcb
```

## No places for the parts yet?

**Place and route in one go** (`Shift` `F8`) makes the whole board from the schematic: the places of the parts, the tracks and the copper areas. [Place and route](@/docs/place-and-route.md)

## How well does it work?

We took the tracks off 44 boards from KiCad's demos and tests and let Falkonda lay them again.

| | |
| --- | --- |
| Boards | 44 |
| Connections | 12,065 |
| Left open | 6, all on one board whose own pads break its rules |
| Rule violations in a separate design check | 4 |
| Time for all boards together | about 21 minutes on three processor cores |

For 9 of these boards the rules were worked out from the old tracks. [How it was measured](https://github.com/falkonda/falkonda/blob/main/ecad/docs/notes/autorouter-tests.md)

## Where it is weak

On very large boards with many pairs, a connection can stay open although the autorouter counts it as made. Where areas have rules of their own, a track at the border of one can be too close. The design check finds both, so [run it before you order](@/docs/check.md).

## Why is this track here?

Point at a track or a via and press `?`. Falkonda says why it is there. Everything it laid can be changed by hand.
