# Shafts, bearings, bolts and springs that hold

Say what a part has to do, and Falkonda finds the smallest one that does it, puts it into the assembly as a real solid, and keeps an eye on it. When
something changes and it gets too weak, it turns red.

![Say what a shaft has to do, put it in, and its bearings go onto it](images/machine-parts/shaft.webp)

**When?** As soon as something turns, pulls or carries. A shaft that is a little too thin works for a week, and a bearing that is too small for a month.
Guessing costs more than these five minutes.

> [!IMPORTANT]
> These are sums by public formulas, with the loads that you typed in. They replace no engineer who checks it and signs for it. A wrong load
> gives a wrong answer that looks just as good.

Open **Machine parts** in the bar above an assembly and choose one of the four. In a part they stand under **All tools**, and the search (`Ctrl K`)
finds them too. A part that is there already has the button **Does it hold?** when you pick it.

## How a page reads

1. **What it has to do** comes first. Drag a number or click it and type. **More to set** opens what matters now and then.
2. **Proposed** is the answer. A green tick is enough, a red sign is not, an amber one is worth a look. Below each line stands what it means, the formula, and the standard or the book that it is from.
3. Below that are others that would do too. Click one to take it.
4. **Put it in** makes the part. From then on the title says **Does it hold?**, and every number you change is checked at once.

Is something too weak, **Make it hold** puts in the smallest one that does it. With a shaft its bearings go along: they get the right size, rollers where balls are
too weak, and where no bearing of that width bears the load, the shaft gets thicker there. `Ctrl Z` takes all of it back at once.

**Done** closes the page. It opens again with **Look at it** when you pick the part.

## Shaft

![Too much load turns it red, and one click makes it hold](images/machine-parts/shaft-page.webp)

Tell what sits on it from left to right: bearings, wheels with a key, wheels that are pressed on, and the ends. Click a line to open it. The
force across comes from a gear or a belt, and the torque goes in at one place and out at another. Leave one place at 0, and the rest goes out there.

The shaft gets its steps, the grooves for its keys (DIN 6885) and the rounding at each step. The picture shows where it bends most, and an orange line
where it is weakest. Checked are:

- that it lasts for ever while it turns, and does not stay bent from the worst moment (DIN 743), with the notches at each step, key and bearing,
- how far it sags, how much it tilts in its bearings, and at which speed it begins to whip,
- whether each key presses too hard (DIN 6892).

**Add bearings** puts a bearing at each end, in its place and joined so that the shaft turns. Where balls are too weak it takes rollers and says so. They take their loads from the shaft: make the
force larger, and the bearings are checked again as well. Click one to choose another.

**Read from the assembly** takes over where the wheels on it sit, how wide they are and what they weigh. Fix them to the shaft with a **Rigid** joint first.

**Loads from Simulate** takes over what pushed it in the last run of [Simulate](assemblies.md#simulate-the-whole-product): the most at each place, and the speed.
Only what touches it is felt there. A load that goes through a joint is not, so type that in.

## Bearing

Five kinds stand ready, 319 sizes in all: deep groove balls for nearly everything, angular contact balls and tapered rollers where much pushes along the shaft,
cylindrical rollers for much across, and thrust balls for along only. Each is a solid with its real rolling parts.

Say load, speed and hours. **Add a stretch** tells of a machine that runs slowly under much load for some of the time and fast with little for the rest.

The life is that of ISO 281, with the thickness of the oil and with dirt. Good clean oil promises a far longer life there, and the page does not count that
unless you switch on **Count good oil in full**. Also checked: no dents while it stands still (ISO 76), and the speed it may have.

Angular contact balls and tapered rollers work in pairs, turned against each other. What one pushes the other with is counted.

## Bolted joint

Say how many bolts stand on which circle, and what acts on all of them together: pull, a force across, a torque and what tilts it. The page finds the
bolt that has to bear the most, and for each strength the thinnest that holds, with the torque to tighten it.

It follows the public method of VDI 2230: how soft bolt and parts are, what gets lost by settling, how much tightening scatters, whether the bolt stretches
for good, lasts under a swinging load, digs in under its head, slides, or tears its thread out.

**Put them in** opens [Fasten](assemblies.md#screw-it-together) with that size set. Click where the parts touch. For screws that are there already, pick one and click
**Does it hold?**: how many there are, their circle, how thick the parts are and what they are made of is read from the assembly.

How hard it is tightened decides more than anything else. Feel alone scatters by a factor of 2.5 and more, a good torque wrench by 1.6.

## Spring

![One page for springs that push, pull and twist](images/machine-parts/springs.webp)

To push, to pull or to twist. Give two forces and the way between them, and how often it moves. The page finds the lightest spring of each wire that
does it, with its hooks or legs. A tube around it, a rod through it and its length under load can be set.

Checked are the strength of the wire, whether it may be pressed flat, whether it lasts, whether it topples to the side, and whether hooks hold, as
they break first (EN 13906 and Shigley).

**Shown shorter by** in the card of its part shows it pressed or pulled. It does not move along with the assembly.

## How near it is

Each of the four was held against worked examples from books, standards and makers, five or more for each. Most come out within 5 %. Where not:

| | |
| --- | --- |
| Bolts under a swinging load | 10 % less than the example of a rectangular face. The page promises less |
| How soft the clamped parts are, in one example | 9 % more, and the force that is needed 0.4 % less |
| A spring pressed flat, in one example | 7 % longer, as ends are counted by EN 13906 and not as in the book |
| The load a bearing bears for ever | up to 41 % below what its maker says for it. The page promises less |
| A shaft by DIN 743 | no open example with numbers was found. The method was held against five examples of another one, and its notches against Peterson's |

What it does not know: knocks that you don't tell it, rust, heat of more than 100 °C, splines, cages of bearings, and how long plastic stays pressed.
