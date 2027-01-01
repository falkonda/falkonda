# Mill it at home

You want to hold the board this evening, not next week. With a small milling machine you can: it scratches the gaps around the tracks out of a plate of copper, drills the
holes and cuts the board out.

*This page comes after 0.8.0.*

![The gaps that the machine cuts, on the board](../pictures/mill-at-home.webp)

> The files are checked by a program that follows them and compares what is left with your design. Nobody has tried them on a real machine yet. Run the first one above the
> plate, without touching it, and wear glasses: the dust of boards is bad for eyes and lungs.

## What fits

- **One or two layers of copper.** Inner layers can't be milled.
- **Gaps as wide as your bit cuts.** Mostly that is 0.2 mm. Falkonda says which tracks are too close. Set [the rules of the board](routing-rules.md) to 0.25 mm or more before you
  lay the tracks, then it fits.
- **No metal in the holes.** A factory plates them, you don't. Each via needs a piece of wire, soldered on both sides, and parts with legs are soldered on the side where
  their track is. So lay your tracks on the back if you can.

## Make the files

1. Open the board, click **Make** at the top and then **Mill at home**.
2. Type how wide your bit cuts. The board shows what it will take away, and below it stands whether all nets come apart.
3. Change the rest if you have to: the cutter for the outline, how deep it goes each round, and the small bridges that hold the board until you break it out.
4. Click **Write the files**. They lie in the folder `NAME milling` beside your board, one for each tool.

**How wide does a pointed bit cut?** The deeper, the wider. One of 30° with a tip of 0.1 mm cuts 0.15 mm wide at a depth of 0.08 mm.

## At the machine

1. Fix the plate so that it lies flat. Zero is the lower left corner of the board, and the surface of the copper is zero in height.
2. Run `…-front.nc`, if there is one, then the files for the drills. The name says which drill.
3. Two sides? Two holes of 3 mm are drilled beside the board. Put pins into them, turn the plate over from left to right, and run `…-back.nc`.
4. Run `…-outline.nc` last. Break the board out and file the bridges away.
5. Look with your meter for tracks that still touch each other, before you solder anything.

The files hold only plain moves, which GRBL, LinuxCNC, Mach3 and Marlin know.

## As a command

```sh
ecad mill board.kicad_pcb

# a pointed bit: its angle and its tip, and how deep it goes
ecad mill board.kicad_pcb milled --bit 30 0.1 --depth 0.1
```
