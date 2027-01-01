# Etch it at home

A laser printer, a flat iron and a bath are enough for a board this evening. Or film, a lamp and a plate that takes light.

*This page comes after 0.8.1.*

> Acid and lye burn skin and eyes, and eat metal. Wear gloves and glasses, open the window, and never pour the used bath into the drain: it holds copper. Bring it to
> where your town takes chemicals.

## What fits

- **One or two layers of copper.** Inner layers can't be done at home.
- **Wide tracks.** 0.3 mm and as much space between them works for most people. Set [the rules of the board](routing-rules.md) before you lay the tracks.
- **No metal in the holes.** Each via needs a piece of wire, soldered on both sides. Parts with legs are soldered on the side where their track is.

## Print it

1. Open the board, click **Make** at the top and then **Etch at home**.
2. **On the tracks** is for toner, and for plates that get soft in light. **Around them, for film** is for film that gets hard in light.
3. **A point for the drill** leaves a small white spot in the middle of each pad. The bath makes a dent there, and the drill starts in it by itself.
4. Click **Make the PDF**, and print it at 100 %, not "fit to page".
5. Measure the line below the board. It has to be 50 mm long.

## Onto the copper

- **The printed side goes onto the copper.** That is why the front is mirrored on paper. The words "Front" and "Back" can be read again on the copper.
- **Two sides?** Lay both prints on each other against a lamp until the four crosses meet, glue them at one edge, and push the plate in between.

## As a command

```sh
ecad etch board.kicad_pcb board.pdf

# for film that gets hard in light, with a point of 0.4 mm
ecad etch board.kicad_pcb board.pdf --negative --drill 0.4
```

Rather scratch the copper away than bathe it? [Mill it at home](mill-at-home.md).
