# Milling

Falkonda plans how your part is cut out of a block, runs the finished G-code on a simulated machine, and tells you beforehand what would
go wrong.

> **No real machine has run this G-code yet.** Run it in the air first, well above the block, and keep a hand on the stop. Then begin with
> a soft material and slow feeds.

**When?** For parts of metal or wood, for exact holes and flat faces, or when a print is not strong enough. A part with hollows inside is
better [printed](printing.md): a tool only gets in from outside.

## Your first part

![A warning is repaired with one click, then the part is milled from both sides in the simulation](images/milling/simulate.webp)

1. Open a part and click the milling cutter beside the part, or **Mill it** at the right.
2. Choose your **Machine** and the **Material** at the left.
3. Look at **Will it work?** at the right. A button beside a warning repairs it.
4. Press **Simulate** and watch it being cut.
5. Press **Save the G-code**. The setup sheet beside it says what to clamp, where zero is, and which tools come in which order.

## Look before you mill

![A part in the vise, half milled](images/milling.png)

- Drag the scale below the part to any moment. Each colour is one tool.
- `Up` and `Down` go from step to step, `Left` and `Right` move by move, with `Shift` 25 moves.
- **Ways** (`W`) shows where the tool goes: blue through the material, orange through the air.
- **G-code** (`G`) shows the text for the machine. Click a line to see what it does.
- Point at a step at the right to light up its ways. Click it for its numbers. Its box leaves it out.

What you see is what the G-code does, not what was planned: Falkonda reads its own file again, as a machine would.

## Hold it

| | When |
| --- | --- |
| **Vise** | for blocks. The jaws hold the lowest part, the rest is milled |
| **Plate** | for flat parts. They are cut out of a plate that lies on a board. **Bridges** keep the part in place until the end |
| **One side** | everything is reached from above |
| **Both sides** | the block is turned over, front to back, and milled from below as well |

**Turn 90°** lays the part a quarter around, so that the jaws hold its other two sides.

**Which side up?** compares all sides and says how much no tool gets to. The best one is chosen at the start.

## Zero point

Set the machine's zero where the three arrows stand. It is the front left corner of the block and its top, unless you choose
**Middle** or **Underneath**. After a tool is changed by hand, measure its length again: the G-code stops and says so.

## Tools

Falkonda proposes tools for the part. Open one to change how fast it turns and moves. Press the plus to add one that you have.
With **Only my tools** nothing else is used, and what they don't reach is told.

Inner corners are never sharper than the tool is round. Give inner edges a radius a little larger than that of your cutter, and it runs
more quietly too.

## The settings

| | What to choose |
| --- | --- |
| **Feeds** | 50 % for the first part on a machine, more once it sounds good |
| **Left for the last pass** | as proposed. More if walls look rough |
| **Ridges on curves** | smaller is smoother and takes longer |
| **Fastest spindle** | what your spindle really reaches |

Pale numbers are proposed. They are saved with the part, and `Ctrl Z` takes a change back.

## Good to know

- Turns and feeds are from tables for sharp tools and a firm grip. Listen to the machine: when it squeals, take less depth.
- Only the tool, its holder and the jaws are checked. Falkonda knows nothing of other clamps, hoses or the rest of the machine.
- Threads are not cut. Their holes are drilled or milled, tap them by hand.
- Wear glasses. Some materials burn or harm the lungs: **Will it work?** says so when it matters.

## Without the window

```
cad-app part.cad --machine router --stuff alu --mill --gcode part.nc
```

This says how it is milled and what would go wrong, and writes the G-code with its setup sheet.
