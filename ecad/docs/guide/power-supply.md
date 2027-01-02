# A power supply from its numbers

A battery gives 12 V, the chip wants 3.3 V. Between them belongs a power supply, and it is the circuit that most first boards get wrong. Here you say
what goes in and what comes out, and Falkonda works out the rest.

![Finished supplies are compared, and one goes on the page](../pictures/supply-designer.webp)

## Let it work one out

1. Open *Schematic → Power supply designer*.
2. Type what you have and what you need, in your own words: `12 V battery, 5 V at 3 A, quiet` or `usb to 3.3V 500mA`.
3. Two or three finished supplies stand side by side. Click one, or go through them with the arrow keys.
4. **Put it on the page** adds it as a block with a page of its own. Join its pins VIN and VOUT.

**Words that count:** quiet, cool, small, cheap. Two voltages with a line between them, `9-15V`, mean that the input moves.

## Which one to take

| Look at | It matters when |
| --- | --- |
| Efficiency | it runs from a battery |
| Heat | the case is closed, or something nearby measures temperature |
| Ripple | it feeds a sensor, audio or a radio |
| Size | the board is small |
| Price class | you make many |

**The simple rule:** little current and little difference, such as 5 V to 3.3 V at 100 mA, is a job for a linear regulator: cheap, quiet, three parts.
For everything else take one that switches. From 12 V to 3.3 V at 1 A a linear one would turn 8.7 W into heat, more than any small part can bear.

Below the supplies stands why each part has its value, and what you have to check yourself.

## Then on the board

Press `F8`, and its parts come with a finished layout: the capacitor right at the switch and the chip, wide copper where much current flows, and vias
down to the ground. Leave this group together when you move it. Most of the noise of a supply is made by a capacitor that lies too far away.

Afterwards try it: `F10` says [how warm it gets](power-and-heat.md), and [the noise on its cable](signals.md) can be looked at before a laboratory does.

## Does it stay calm?

*Comes after 0.8.1.*

A switched supply measures its own output and corrects it. If it corrects too hard, it swings when the load jumps. *Simulate → Loop stability* looks at each
switched supply in your schematic, also at those that you drew yourself.

1. Open it. A **tick** is calm. A **!** can swing. A **?** means that the chip's data sheet doesn't say enough: then it compares coil and capacitors with those in the
   data sheet.
2. Look at the three curves: the gain, how many degrees are left until it swings, and the output while more current is drawn.
3. **Change these parts** puts in the values that calm it. In green you see what they do before you click. `Ctrl Z` takes it back.
4. Type your input and current. Until then it counts with the whole input range and the highest current of the chip. For a chip that it doesn't know, type five
   numbers of its data sheet.

Against seven loops that others measured it was off by 15 % in frequency and 6° on average. Before you build many, measure one.

## What it can't do

- All numbers are worked out from the data sheets of the makers. The coil is taken as a usual one of its size, so compare the one that you buy with the
  two limits that stand there.
- An input that can be above and below the output, such as one lithium cell to 3.3 V, and currents up to 6 A come after 0.8.1. So does the word `quiet` for a linear
  supply behind a switched one, which leaves about a tenth of the ripple or less.
- The ripple is best for comparing two supplies. A real one can have three times as much, as switching adds spikes that are not in it.
- Ten designs of the makers were worked out again, and the efficiency was 1.5 points off at most. None was built and measured by us.
- What can't be done says why. A chip whose data sheet was not read is never offered.

## As a command

```sh
# the same table; without --try the first one goes on the page
ecad block my-board.kicad_sch ready supply "12V to 5V 3A, quiet" --try

# whether each switched supply stays calm; --calm puts better parts in
ecad supply my-board.kicad_sch --in 9-15 --current 2
```

`--chip NAME` takes another one of them.
