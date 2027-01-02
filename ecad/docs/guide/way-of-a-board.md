# From an idea to a finished board

Every board goes the same way: draw it, place it, route it, check it, try it, order it. This page shows the whole way, what each step
is for, and when to go back. It takes about ten minutes to read. If you would rather do it right away, make
[your first board](first-board.md) and come back later.

![The six steps of a board](../pictures/station-in-3d.webp)

The row at the top of the window is this way: **Schematic, Place, Route, Check, Simulate, Make**. A tick means that a step is done. Click
a step, and it lists every tool for it. `F1` says what comes next.

## 1. Draw what is connected to what

![A plug, a resistor and a lamp are placed and joined](../pictures/draw-a-circuit.webp)

The schematic says which parts there are and which pins belong together. It says nothing about sizes or places yet.

1. Press `A`, search for a part and click where it goes.
2. Press `W` and join the pins.
3. Give the parts their values with `V`.
4. Press `F7`. The check finds pins that were forgotten.

**Take your time here.** A wrong wire costs a minute now, and a new board later. Falkonda helps with the parts that everybody forgets: it
[draws what a chip needs](schematics.md#4-let-falkonda-draw-what-a-chip-needs).

→ [Draw a circuit](schematics.md), [Bigger schematics](bigger-schematics.md), [Find and buy parts](parts.md), [Make your own parts](own-parts.md)

## 2. Put the parts where they belong

![The parts find their places on the board](../pictures/place-all-parts.webp)

1. Is there a case already, or a wish for the size? Press `O` and say so first.
2. Say which parts have a fixed place, such as a plug at the left edge: put it there and press `Shift K`.
3. Press `Shift M`. Falkonda places all others.
4. Look at it, and move what you want elsewhere with `M`.

**Good places make good tracks.** Most of what makes a board quiet, cool and cheap is decided here: a capacitor right at its chip, a hot
regulator away from the sensor, a plug at the edge. If the tracks don't work out later, the places are nearly always why.

→ [Shape and fixed places](board-shape.md), [Place and route](place-and-route.md)

## 3. Lay the tracks

![The autorouter lays the tracks of a board](../pictures/route-all.webp)

1. Press `Shift W`. The autorouter lays every missing track and pours the ground.
2. Do you want one track otherwise? Lay it yourself with `W`. The others make way.

You can also do it the other way round: lay the tracks that matter to you first, then let the autorouter do the rest. It leaves yours alone.

→ [Lay tracks yourself](by-hand.md), [Set the routing rules](routing-rules.md)

## 4. Check it

![Mistakes are found, shown and repaired](../pictures/check-and-repair.webp)

1. Press `F7`. Each finding is shown on the board, with the reason.
2. Click **Fix errors**. Falkonda repairs what it can, and shows it first.
3. Go through what is left, one by one.

The check knows distances, holes and connections. It does not know what you meant. So also ask `?` at the parts you are not sure about: it
says what each one does there.

→ [Check and repair](check.md), [Fast signals and radio noise](signals.md)

## 5. Try it before it exists

![A simulated weather station reacts to its sliders and buttons](../pictures/running.webp)

1. Press `F11`. The board is switched on, with your program if it has a processor.
2. Press its buttons, turn its knobs, and look at its lamps and voltages.
3. Press `F10` to see how warm it gets and where voltage is lost.

A mistake that you find here costs nothing. One that you find on the finished board costs a week.

→ [Run your board](run.md), [Power and heat](power-and-heat.md), [What can go wrong](what-can-go-wrong.md)

## 6. Order it

![The files for the board house are made](../pictures/factory-files.webp)

1. Press `Ctrl M`, then **Make the files**.
2. Upload the file that ends in `gerber.zip` at a board house.
3. When the board is there, `Shift F10` tells you where to measure first.

→ [Files for the factory](make.md), [Several boards on one sheet](panels.md), [Solder it by hand](solder-by-hand.md)

## How much you do yourself

You choose, and you can change your mind at every step:

| You want | Do this |
| --- | --- |
| Just a board that works | `Shift F8` in the schematic. It places, routes and checks everything in one go |
| To see each step | `Shift M` for the places, look, then `Shift W` for the tracks |
| Your own hand where it matters | Fix the important parts, lay the important tracks, then `Shift M` and `Shift W` for the rest |
| Everything by hand | `F8` brings the parts to the board, `M` moves them, `W` lays tracks |

What you placed and fixed stays. What Falkonda did, `Ctrl Z` takes back in one step.

## When to go back

No board goes straight from left to right. This is how to go back without losing work:

| What happens | Go back to | What stays |
| --- | --- | --- |
| A part or a wire is missing | the schematic (`Tab`), then `F8` | all places and tracks that still fit |
| Tracks don't find room | the places: move the parts at the tight spot, then `Shift W` | all other tracks |
| It still doesn't fit | a larger board (`O`), or two more layers with `Alt F8` | your board, until you pick another |
| A part gets too hot | the places or the copper: [Power and heat](power-and-heat.md) | the schematic |
| The processor's tracks cross each other | [its pins](place-and-route.md#better-pins-for-the-processor) | the places |
| A part is sold out | [another one that fits](parts.md#another-part-in-its-place) | mostly everything |
| It was better yesterday | *File → Version history* | every save of before |

After each of them press `F7` again. It takes a second, and nothing gets lost on the way.

## Before you spend money

1. `F7` finds nothing that you can't explain.
2. You ran it with `F11`, and it did what you want.
3. You looked at it in 3D (`Alt 3`): the plugs point outwards, and nothing stands in the way.
4. You compared the main parts with their data sheets.
5. You printed it in its true size (`Ctrl P`) and laid the real parts on the paper.

Then order few. The first board nearly always teaches something.
