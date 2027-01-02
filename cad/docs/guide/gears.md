# Gears that carry their load

A motor turns fast and weakly, a machine wants it slow and strong. Gears do that. Say how hard the motor turns and how much slower it should
get, and Falkonda gives you a set that holds, with its pins, and it turns on the screen.

![A planetary set, just put in](images/gears/planets.webp)

**When?** As soon as you know the motor and what it has to move. Gears decide how large everything around them gets, so choose them early.

## Make a set

1. Open an assembly and click **Gears** in the bar. Without an assembly you find it under **All tools**, and a new one opens by itself.
2. Choose what it should be:

| | Good for | Ratio |
| --- | --- | --- |
| **Pair** | the plain way, two wheels side by side | up to 10 |
| **Planetary** | much torque in a small, round place, in and out on one line | 3 to 12 |
| **Worm** | very slow in one step, around a corner, quiet | 5 to 100 |

3. Type the **Torque** and the **Speed** of the motor, the **Ratio**, and for how many hours it runs. You find torque and speed in the motor's data sheet.
4. Choose the materials. For a 3D printer take **PETG**, **PLA** or nylon.
5. Look at **How well it holds**, and click **Put it in**.

Slide the angle at the right: all gears turn together, as the real ones will.

![Torque and ratio are typed, and the set comes in](images/gears/pair.webp)

**What ratio do I need?** Divide the speed you have by the speed you want. A motor with 3000 turns a minute and a wheel that should do 600: ratio 5.
The torque grows by about the same number.

## What the numbers say

Falkonda looks through thousands of sets and takes the smallest that holds. **Why these numbers?** tells the reason for each one.

- **Roots** 1.6× means that the teeth would break only at 1.6 times what you asked for. The flanks are the same for the faces of the teeth, which wear out.
  Green is what it should be, yellow is tight, red does not last.
- **Teeth that carry at once** should be above 1.2. Then there is always one that holds while the next one comes.
- **Play** is the small gap between the teeth. Without it they jam.
- **Power that arrives**: the rest becomes heat. A worm wastes the most.

**Leaning teeth** run quieter and carry a little more, but push the gears along their shafts, so the bearings have to hold that.

**Is it sure?** No. The sums are those that engineers use (ISO 6336 for pairs and planets, DIN 3996 for worms), and they were compared with
published examples. They don't know your bearings, your housing or your workshop. For printed gears nobody has good numbers: a print from
another machine can be half as strong. Print one and try it before anything depends on it.

## Change it afterwards

Double-click a gear, or pick it and click **Change the gears**. Every number can be changed there, and everything follows: the
distance of the axes, the pins, the joints and the ratio.

![More teeth, and the axes move apart](images/gears/change.webp)

- **The axes have a fixed distance?** Type it at **Distance of the axes**. The teeth keep their number and get a slightly other shape that fits.
- **A module you can buy?** Type it at **Module**. Only gears with the same module fit together.
- **Propose the smallest that holds** goes back to a set of Falkonda's own.
- Open a gear like any part to drill holes into it or to make it lighter. What you added stays when the numbers change. It is not part of the
  sums, so leave about two modules of material under the teeth.
- `Ctrl Z` takes back a change, with everything that followed it.

Take away one of its parts, and the others stay as ordinary parts. They no longer change together.

## Gears in your own machine

The plate with its pins only shows how far apart everything stands. Build your housing around it: make holes at the same distance, join the
gears there, and take the plate away.

A single gear is also a step of a part: open a part, and click **Gears** under **All tools**. So you get teeth on a shaft or inside of a housing.

## Print or order them

- **Print** the gears lying flat, with at least four walls. Leaning teeth print as well as straight ones.
- A shop that cuts gears wants the numbers, not the shape: teeth, module, lean, shift and width. They all stand in **Change the numbers**.
- A worm and its wheel have to be made for each other, with the same thickness of the worm.

## Did it work?

- All gears turn when you slide the angle of the first one.
- Everything under **How well it holds** is green, or you know why it is not.
- **Checks** finds no parts in each other.

Next: [Put parts together](assemblies.md), [Strength and heat](strength-and-heat.md) for the housing around it, [Print it](printing.md).
