# Power and heat

Is the regulator too hot to touch? Why does the motor chip get 4.6 V and not 5? This page shows how warm each part gets, where voltage is lost on the way, and
what to change.

![The board in the colours of its warmth, and the pointer tells the degrees](../pictures/power-and-heat-moves.webp)

## How warm does it get?

1. Open the board and press `F10`. **Power and thermal analysis** switches it on and works it out.
2. Look at the colours. The list says how warm each chip is inside, the warmest first.
3. Point at a place to read its temperature, or at a line in the list to see the part.
4. Say how warm it is around the board, and whether a fan blows.

**What is too much?** Most chips may have 125 °C inside, many cheap ones only 85. Capacitors live twice as long for every 10 °C less. And what you can touch
should stay below 60.

**What helps, from cheap to dear:**

1. More copper around the hot part, on both sides, with vias between. That alone is often enough.
2. The hot part away from the others, and above all away from the temperature sensor.
3. Less voltage to burn: from 12 V to 3.3 V, a linear regulator turns nearly three quarters of the power into heat. A switching one takes a tenth.
4. A fan, or a pad that leads the heat to the case.

### In 3D

![The same board in 3D, each part in the colour of its inside](../pictures/warmth-in-3d.webp)

Click **See it in 3D**, or the tick **How warm it gets** in the 3D view. Each part has the colour of its inside, and the pointer tells its temperature. A grey
part can't be simulated yet, so nobody knows how warm it gets.

## Where voltage is lost

![The copper of a supply in the colours of what is lost along it](../pictures/lost-voltage.webp)

Copper is no perfect wire. A thin track with 2 A on it can lose half a volt.

1. Press `F10` and choose **Lost voltage** at the top of the list.
2. Click a supply. Dark blue is where the current comes in, yellow is where the most is missing. A layer shows only that one.
3. The list says what each part is short of and where most of it is lost. That is the track to widen.
4. Select it, type a new width, and look again.

On a ground it is the other way round: its voltage rises.

## What it takes asleep

*Comes after 0.8.1.*

**Asleep** in the list of *Power and thermal analysis* adds up what the board takes while its programs sleep: chips at rest, regulators without a load, lamps and
resistors that nobody can turn off. You need no program for it, so you see early that a power lamp takes more than all chips together.

- *A guess* stands where nobody wrote the current of a chip down. Give the part a field `Sleep` with `5uA` from its data sheet, and it counts.
- With your program in it, [Battery life](what-can-go-wrong.md#how-long-the-battery-lasts) is more exact.

## How far off is this?

*Comes after 0.8.1.*

Below the numbers stands how far off they usually are, for instance "usually 30 % off, at worst 5.5 times". It comes from 45 boards that others built, measured and
published, each compared with what Falkonda says of the same board. All of them, with their sources and what is weak, are
in [one table](https://github.com/falkonda/falkonda/blob/main/ecad/docs/notes/measured-boards.md). Where nobody published a measurement, it says that it was never compared.

## What each part has to bear

A capacitor made for 16 V stands at 24. It works, for a week.

**Closest to what they are made for** lists every part that comes near its limit: a capacitor with too much voltage, a transistor with too much at its gate, a
thin contact with a large current. **Buy capacitors for this voltage or more** tells what to order where the drawing says nothing. Write the voltage into the
value, `10uF 50V`, and it is checked.

**No part has exactly its value.** **How far off they can be** tells what each supply can be on real boards, and which parts are the cause. If a supply can get
too high for a chip, it says so. Write `10k 0.1%` into a value for a better resistor.

## Is each supply quiet enough?

![The supply of a chip over frequency, with its limit](../pictures/supply-impedance.webp)

A chip takes its current in short bursts, and its supply must not shake. That is what all the small capacitors are for. Are they the right ones?

1. Press `F10` and click a supply in the list.
2. Look at the curve. It has to stay below the line in the lit part.
3. If it does not, Falkonda says which capacitor or which copper is the cause, and what to change.
4. **Change this value** does it, on the board and in the schematic.

How much its current changes at once is a guess. Your data sheet knows better: type it below the curve.

**What to learn from it:** a capacitor right at the pin does more than a large one that is 20 mm away.

## How long capacitors last

Electrolytic capacitors dry out, twice as fast for every 10 °C more. **How long capacitors last** tells the years for each of them if the board is always on, from
its simulated warmth and the hours that its maker promises. These hours have to be on the board, in a field `Life` such as `2000 h at 105 °C`, or in the value or
description. Without them the list says **not known** and shows no number. More than 15 years are never told, as makers don't promise more.

What else ages: [what goes first, and when](what-can-go-wrong.md#what-ages-and-when).

## Tell it what you know

The list ends with the values that nobody has checked against a data sheet. A motor, a cable or a plug can't be known. Give it those that you know: click a line
and type how much the part really takes. The more you tell, the truer the result.

## As a command

```sh
# volts, amps and heat
ecad simulate board.kicad_pcb
ecad simulate board.kicad_pcb --supply VIN=12 --load +3V3=0.5

# where a supply loses voltage, in colours
ecad simulate board.kicad_pcb --lost +5V --picture loss.png
```

```text
$ ecad impedance board.kicad_pcb
VCC, 4.99 V
  U9  1.72 Ω at 28.7 MHz  should be 998 mΩ for steps of 250 mA  too high 17.8 MHz to 28.7 MHz
  U9: the way through C4 (32 %), the way through C6 (32 %), the way into U9 itself (30 %)
  To do: put 100 nF (0402) right beside U9. Then all is well.
```

`--step U9=100m` says how much a chip's current changes. `--spare` lists capacitors that no chip would miss, and `--to FILE.s1p` writes the curve for other
programs.
