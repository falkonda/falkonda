# Place and route

This is where a schematic becomes a board. Falkonda can do all of it with one key, or step by step while you look. This page shows both, how to choose
between several boards, and how to make a good one better.

![Parts are placed, tracks are laid, and the board is finished](../pictures/place-and-route-in-one-go.webp)

## Everything in one go

1. Finish the schematic and press `F7`: nothing should be open there.
2. Press `Shift F8`. **Auto-place and autoroute** chooses the number of layers, the place of each part, the tracks and the copper areas.
3. Look at the result. `Ctrl Z` takes all of it back.

Nothing has to be set. A small board is done in seconds, a large one takes some minutes, and the film is sped up.

**When to take this way:** for a first look, always. It shows at once how large the board becomes and whether it works out at all. You can still change
everything afterwards.

## Place the parts first

![Falkonda tries many places for the parts and gives each layout points](../pictures/place-all-parts.webp)

1. Is something given, such as the size or the place of a plug? [Say so first](board-shape.md).
2. Press `Shift M`. **Auto-place parts** moves parts and lays no tracks.
3. Watch it search. "Try 3 of at most 12" says how far it is. You can take a layout at any time, and when it is over it says "Finished".
4. Click the layouts to compare them. The best one is at the top. Others are called by what they are best at, such as "Smallest" or "Short tracks".

**What are the points?** Each layout has up to 10. They tell how an experienced engineer would see the places of the parts: capacitors right at their
chips, fuses behind their plugs, sockets at the edge, equal parts in rows. Below the layouts stands what keeps the chosen one from 10. Click a line to
see the parts.

**Only some of them?** Select those parts first, then press `Shift M`. All others stay.

**Parts on both sides?** If small parts on the back make a board clearly smaller, *Choose a layout* shows such a board too, with how many parts go there
and what soldering both sides costs more. Plugs, buttons, lamps and large parts stay on top. *Top only* hides it.

## Then lay the tracks

![Tracks appear one after the other until all pads are joined](../pictures/route-all.webp)

1. Press `Shift W`. **Autoroute** lays tracks and moves no part.
2. If something stays open, it says what and why.

Tracks that are there already stay. So lay those that matter to you [by hand](by-hand.md) first, and let the autorouter do the rest. What you wish
from it, such as layers or an order, stands in [Autorouter settings](routing-rules.md#tell-the-autorouter-more).

**Around supplies,** it lays areas of copper on the outer layers where there is room. That carries more current and stays cooler.

**Vias that end inside the board:** a via can end at the next layer instead of going through the whole board. The autorouter takes such vias only for
connections that have no room for one through the whole board, or for all if a dense board is too full without them. It then says how many there are,
for which connections, and roughly what that costs. **The same with normal vias** lays them all once more without.

## Or let another autorouter do it

*Comes after 0.8.0.*

You have another router that you like, such as [Freerouting](https://github.com/freerouting/freerouting)? It can work on your board.

1. Open the list of **Route** and click **Export Specctra DSN**. `NAME.dsn` lies next to your board.
2. Open it in the other program, let it work, and save the session (`.ses`).
3. Drop that file on the window, or click **Import Specctra session**. Its tracks take the place of yours. Locked ones stay, and `Ctrl Z` brings the old ones back.
4. Press `F7`. Freerouting makes tracks thinner between close pins, also where your rules don't allow it.

## What disturbs what

*Comes after 0.8.0.*

Some parts don't like each other. The placement keeps them apart by itself:

| This | stays away from | because |
| --- | --- | --- |
| the filter of a supply cable | its converter | the field goes past the filter |
| an antenna, a compass, a crystal, a weak signal | the coils of converters | they pick up the noise |
| a temperature sensor, a wet capacitor | what gets hot | it measures the warmth, or dries out |
| mains | everything you can touch | your life; somebody trained still has to check it |

There isn't always room for all of it. Then Falkonda says what you lose: decibels, degrees, or years of a capacitor. Point at a part and press `?`, or list them all:

```text
$ ecad distances board.kicad_pcb
Too near
  L2 is 4.7 mm from U1 instead of 9.2: the field of U1 goes past the filter, and the noise on the supply cable is about 12 dB over the limit for homes
```

Each distance names its source, or says that it is our own opinion. If you know better, select the part, click **Place** at the right, choose *far from another
part…* and type `far from U1 20`. That counts more. As a command: `ecad fix my-board.kicad_sch L2 far from U1 20`.

## Choose from several boards

![Finished boards at the same scale, from the coolest to the smallest, and what the smallest one costs more](../pictures/pick-a-board.webp)

1. Press `Alt F8`. **Compare layouts** makes several finished boards and shows them at the same scale.
2. Read what each one gains and what it costs: smaller, cheaper, cooler.
3. Say what may be given up for a smaller one, such as parts that are easy to solder by hand.
4. Click **Take this board**, or stay with yours.

Your board stays until you pick another. When the search is *Finished*, one line says what the best new one has over yours, such as *8 % smaller, but 3
more vias*, or that yours is still the best.

**For very small boards:** some have vias in the pads of parts, which the factory fills, and vias made by laser that end inside the board. Both cost more.
Falkonda only shows such a board if it is clearly smaller, says what to order, and puts the *smallest with usual vias* beside it. *No vias in pads* and
*All vias right through* leave them out. *After 0.8.0*

**When it is worth it:** when you order more than ten, or when it has to fit into something. For a single board, the first one is fine.

## You changed the schematic afterwards

Press `F8`. **Update board from schematic** brings it over: new parts and values, other wires. New parts wait beside the board. A part that you deleted
leaves the board too. If you draw it again, it gets its old place and tracks back.

You don't lose your layout. Change the schematic as often as you like.

## Better pins for the processor

![The lines from the processor cross, and with better pins they don't](../pictures/better-pins.webp)

Most jobs of a processor can be done by many of its pins. From the right ones, tracks are short and don't cross.

1. Place the parts first, because where they are decides which pins are best.
2. Open **Place** and take **Pin planner**.
3. Look at the lines from the processor to the other parts. **Now** and **With better pins** switch between them.
4. Take the tick away from a net that has to stay. A net below "These stay, unless you say any pin will do" moves too if you tick it. That is for nets
   where the schematic doesn't tell what they need.
5. Click the button at the bottom right. It says how many pins change. The schematic and the board change together. Then lay the tracks (`Shift W`).
6. Click **Write them for the program**. `pins.h` (C, Arduino) and `pins.py` (MicroPython) are then in the folder `program-pins` next to the board.

**Do this before anybody writes the program,** or tell them. The program has to know the new pins.

Only what surely works on the other pin moves: I2C goes only where the chip has I2C, a voltage is measured only where it can be measured, and a lamp
that may be dimmed stays on a pin that can do so. Pins for USB, loading the program, the start of the chip and its crystal stay. Each net that stays
says why. Falkonda knows STM32, RP2040, RP2350, ESP32 (also S2, S3, C3 and C6), nRF52832, nRF52840 and ATmega328.

## Swap gates and pins that do the same

![Gates of a chip change places, and the lines between the parts stop crossing](../pictures/swap-gates.webp)

A chip with four gates doesn't care which gate does which job, and a bus driver doesn't care which line carries which bit. The tracks do: swapped the
right way, they are short and cross less.

1. Place the parts first.
2. Open **Place** and take **Pin and gate swap**.
3. Look at the lines. **Now** and **Swapped** switch between them. On the right is what changes, part by part.
4. Take the tick away from a part that has to stay as it is.
5. Click the button at the bottom right. It says how many swaps it makes. The schematic and the board change together. Then lay the tracks (`Shift W`).

**Only two of them:** select their two pads on the board first (hold `Shift` for the second one), then open the same page.
**A chip that Falkonda doesn't know:** select all pads that do the same, open the page, and tick that they do.

It swaps gates and amplifiers, the inputs of a gate, lines of a bus driver or level shifter, resistors in one case, and pins and pairs of an FPGA within
a bank (Xilinx 7 series and newer, iCE40, ECP5). Pins of plugs stay, and so do clocks, memory and everything that Falkonda isn't sure about. Nets that
have tracks stay too, unless you tick **Also nets with tracks, which are then laid again**.

For an FPGA, a file with the new pins is written into the folder `program-pins` next to the board: `.xdc`, `.pcf` or `.lpf`.

## Use a finished layout again

![One channel of a mixer is changed, and the others follow it](../pictures/equal-circuits.webp)

Many boards have the same circuit several times: four channels, six drivers, two regulators. Finish one of them, and the others get the same places,
tracks, vias, areas and names. You need no rooms and no setup, as Falkonda sees by itself which circuits are equal.

1. Finish one of them, until you like it.
2. Select any part of it.
3. Click **Lay out 3 others like CH1** at the right. `Ctrl Z` takes it back.

It works in more places than one board:

- **One more channel:** use its sheet again in the schematic (`Ctrl D`) and press `F8`. The new one goes on in the row of the others, with its tracks.
- **In the next project:** keep the block with `Shift B`. Its layout goes along, and comes back with the block.
- **On a new board:** each finished circuit gets its place as one piece, and everything else is laid around it.

If something is in the way, or a copy has other parts, the rest is laid out and a line says what is open. A locked main part keeps its place, and the
others go to it.

## Why is it like this?

![A note at a chip says what it does here and why its capacitor is close enough](../pictures/why.webp)

Point at a part, a track or a via and press `?`. Falkonda says what it does there, why it is where it is, and whether that is good enough:

```text
$ ecad why weather-station.kicad_pcb U1
U1
  + C9 steadies +3V3 for it from 1.3 mm away: 1.3 nH in the way, and up to 9 are fine.
    Y1, C6 and C7 are close by to serve it.
```

**This is the best way to learn.** Go over a finished board and ask everywhere. After a few boards you will know most answers yourself.

## As a command

```sh
# from the schematic to the files for the factory
ecad make my-board.kicad_sch

# place the parts
ecad arrange board.kicad_pcb

# lay the tracks that are missing
ecad route board.kicad_pcb

# several boards to choose from
ecad layouts my-board.kicad_sch

# points for the places of the parts, for any board
ecad judge board.kicad_pcb

# bring over what changed in the schematic
ecad update my-board.kicad_sch board.kicad_pcb

# better pins, and --write does it
ecad pins my-board.kicad_pcb

# why it is there
ecad why my-board.kicad_pcb U1
```

Swapping, and laying equal circuits out alike:

```text
$ ecad swap my-board.kicad_pcb
U1: 4 gates, 4 times 2 inputs of a gate can change places
  U1A and U1B change places: A1, B1, Q1, A2, B2, Q2
  U1C and U1D change places: A3, B3, Q3, A4, B4, Q4
2 swaps: 116 mm with 4 crossings instead of 133 mm with 22 crossings in straight lines

$ ecad repeat mixer.kicad_pcb IC5
CH4: 26 parts, all connected
CH1: where it stands
CH2: where it stands
CH3: where it stands
```

`ecad swap` only shows it, and `--write` does it; `ecad swap my-board.kicad_pcb U1A U1C` swaps just these two. `ecad repeat mixer.kicad_pcb` alone lists the
circuits that are there several times. `--to IC2` changes only that one, and `--try` changes nothing. `ecad update` and `ecad make` do it by themselves;
`--no-layouts` keeps them from it.
