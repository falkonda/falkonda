# What can go wrong

Your board works on the screen. Now a hand with a spark touches the plug, a relay kicks back, a resistor breaks, and after six years the fan stands still. This
page tries all that before it happens, and helps you with the real board when it is there.

![First each step says where to measure, then what should be there](../pictures/first-measure.webp)

## First switch-on

Your real board is here. The first minute decides whether a mistake costs nothing or a chip.

1. Press `Shift F10`. **Board bring-up** takes you through it, one step at a time.
2. First it tells you what to look at, and what to measure without power. A short shows now, when nothing can burn yet.
3. Then it says how to give it power, with little current. Set your supply to that, and it can't hurt much.
4. Then come the voltages, in the order in which they come up. Both tips of your meter are marked on the board.
5. Type what you read. Is it right, you go on.

![A wrong voltage, and its likely causes](../pictures/first-switch-on.webp)

**If it is wrong,** Falkonda names the parts that would cause just that, the likeliest first, and where to measure next to tell them apart. A click on one shows
where it is.

It breaks each part once in the simulation and compares. So it knows single mistakes, not two at once, and it can be wrong. On a board with mains it ends before
the power: that is work for somebody who is trained.

**You need** a meter for a few euros, and best a supply that limits its current. A USB plug has no such limit.

## Sparks and kicks

![A spark at a button: which chip breaks, and what saves it](../pictures/sparks-and-kicks.webp)

You walk over a carpet and touch a plug: several thousand volts jump into your board. And each relay or motor that is switched off pushes back with hundreds of
volts.

1. Press `Alt F11`. **ESD and surge** sends a spark into every pin that a hand or a cable reaches, as the usual test does (IEC 61000-4-2, 4 kV at metal, or choose
   2 to 8).
2. It says which chip breaks, whether a protection is missing, too weak or too far away, and the smallest thing that helps.
3. It switches every relay, motor and coil off, and says if the diode for it is missing or the wrong way round.
4. Click a line. You see both places on the board, and the spark over time.

**The rule behind it:** protection belongs right at the plug, before anything else. Three centimetres behind it, the spark is through the chip first.

How much a chip bears is taken as usual for chips. If its data sheet says more, write it into its field `ESD`, such as `8kV`.

> It doesn't replace a test in a laboratory. It sees what breaks, not chips that only stumble and start again, and it doesn't know your case.

## Switch it on and off

*Comes after 0.8.1.*

![Power cycling: the supply jumps when the plug goes in, and what helps](../pictures/power-cycling.webp)

It works, then somebody pulls the plug and puts it back at once, and it hangs. Or a live 12 V plug goes in, and the regulator is dead.

1. Press `Alt O`. **Power cycling** switches the board on slowly, plugs it in live, with a short and a long cable, takes the supply away for 10 ms,
   unplugs it, and plugs it in again at the worst moment.
2. **To repair** comes first: what happens, its curve, and what helps. A click shows the part on the board.
3. **To look at** is what can go wrong. Somebody has to decide whether it matters on your board.
4. Under **See for yourself** choose a way to switch it, and click a supply. You see its voltage, and the current at the plug.
5. Choose the program of your processor. Then you also see whether it goes on after the break.

**Why a plug makes more than 12 V:** the cable is a coil. Into empty ceramic capacitors the voltage swings up to twice as high. An ordinary electrolytic
capacitor of 100 µF beside them calms it.

It knows what some common chips ask of their supply, and names all others under **Chips that are not known**. The jump at the plug comes out a bit low: where
somebody measured almost 40 V, it says 29.

## Used the wrong way

*Comes after 0.8.1.*

A battery goes in the wrong way round. Somebody plugs the 24 V supply into the 5 V socket. **Misuse analysis** (in the list of
*Simulate*) does that to every plug of your board, one mistake at a time, and says how it ends.

![A plug that gets 12 V instead of 5 V, and the circuit that saves the board](../pictures/used-the-wrong-way.webp)

- It finds the plugs by itself, and tries what fits each: turned round, one pin beside, too many volts, the cable of another
  socket, an output on ground, a wet finger, a USB charger that gives 20 V without being asked.
- Each line says what survives, what dies and why. A click shows the parts on the board.
- **What saves it** is a circuit of a few cents. It was tried in the same simulation, and is only offered if it works there.
- **Draw it into the schematic** puts it between the plug and the board. *Update the board* brings the parts there: place them
  right at the plug.

```text
$ ecad misuse board.kicad_pcb
BT1 18650, battery holder
  Kills parts: the battery put in the wrong way round
      U3 (ATmega328P-AU) gets 3.7 V the wrong way round.
  1. a transistor AO3401A in the plus line, which closes if it comes the wrong way round, about 6 ct, the best here
```

`--draw` draws the best circuits, `--draw 2` the second of the list, `--volts 24V` tries that voltage, `--table misuse.csv` saves all lines.

> It doesn't make a board safe and replaces no test. What hangs on the mains or has more than 60 V is not tried: that is work for
> somebody who is trained. What chips bear is from memory of their data sheets, so look it up before you rely on it.

## Break each part once

![What a chip that sits the wrong way round does](../pictures/broken-parts.webp)

What happens if this resistor breaks? Does only a lamp stay dark, or does the battery get 9 V? Somebody who builds devices for others has to know.

1. Press `Alt F12`. **Failure analysis** opens every part, shorts it and turns it round, one at a time, and works the board out again each time. 50 parts take a few
   seconds, a large board up to some minutes.
2. Read the list, the worst first: what dies, how hot it gets, and whether your test finds it.
3. **Where your test measures** begins with the test points of the board, or with its supplies if it has none. Tick others and see at once what the test finds
   then. Below are the places that would find the most.
4. **The supply gives at most** makes a large difference: a short on a supply with 0.5 A warms a board, one with 10 A burns it.
5. **Save as a table** writes all lines for a spreadsheet, with an empty column for who has checked each of them.

**The cheapest lesson from it:** a fuse, or a supply that gives no more than it has to.

**This list doesn't make a board safe.** It is a start for somebody who knows the rules for the product. It breaks one part at a time and looks at the board at
rest: what a program does, tracks that burn, and what a dying part does to others is not in it. What hangs on the mains is not tried at all.

## How long the battery lasts

*Comes after 0.8.1.*

![Battery life: days, what would help and what empties the battery](../pictures/battery-life.webp)

1. Press `Alt B`. **Battery life** runs your real program from the battery until it has slept and woken a few times, and says how many days that gives.
2. Type under **Battery** what is printed on it, such as `LiPo 1200 mAh`, `CR2032` or `3xAA`. It is kept in the part, on the board and in the schematic.
3. Choose the **Program**, if the newest one near the board is not the right one.
4. Look at **What would help most**: it gives the days for each step alone.
5. **What empties the battery** lists all that takes a current, the greatest first. A click shows it awake and asleep, and on the board.
6. **Not known** names the parts whose current no data sheet told. Type it there, such as `5 uA`.

On four boards that others measured, each with its real program in it, this was off by about a quarter at most, to both sides. Without the program it is less sure, and the page says how much. A real battery also loses with age and in the cold, and Wi-Fi takes more where
the router is far.

## Which solder joints crack

*Comes after 0.8.1.*

![Which solder joints crack: where the board is used, what goes first, and what helps](../pictures/solder-cracks.webp)

Metal gets tired when it is bent often enough. Warmth, shaking and falls bend the joints of a board a little each time, until one breaks.

1. Press `Alt J`. **Solder joint fatigue** tells which joints break first, and what helps.
2. Pick **Where is it used?** in words: in a pocket, on a machine, in a car under the bonnet. Each line already says how long all goes well there. With
   *your own numbers* you type how warm it gets, how it is shaken and from where it falls.
3. Click a part. It is shown on the board, and Falkonda tries what helps: another place, turned round, a smaller one, a thicker board, one more screw.
   `2 ×` means twice as long.

- **May break when the board is bent** lists large ceramic capacitors near a screw or an edge. They crack inside and can burn later.
- **Without a number** names the parts that it can't judge, and why: plugs, modules, very large ones.

The times are for 1 of 100 boards; *half* is when half of them have a crack. Held against 66 published tests, 51 came out within a factor of two and 4 too long. So it is
good for finding the weak spot, and no promise. Shake and drop a real one before you sell it. The board counts as held at its screw holes. Without two of them it is
taken as held at its shorter sides.

## What ages, and when

![A motor, a fan, a plug and a button of a board, and how long each lasts](../pictures/what-wears-out.webp)

1. Press `Alt A`. **Lifetime** tells which part goes first, after how many years, and what would help: relays, fans, batteries, lamps, LEDs, memories, plugs,
   buttons and capacitors. The shortest line is at the top.
2. Say under **On for** how many hours a day the board is on.
3. A relay or a plug lasts so many uses. Type how often it is used, such as `20 a day`, and it becomes years. `3 an hour` counts only while the board is on. If you
   let the board run (`F11`) first, its count is offered.
4. **Not known** lists the parts that nothing is known of. Type what the data sheet says right there, such as `100000 at 10 A`. It is kept in the part, on the board
   and in the schematic.
5. Click a part to see what its maker promises, what it has to bear here, and what helps.

**A trap that many fall into:** a program that writes to its memory every second. A memory for 100,000 writes is dead after a day.

These are times that most parts reach, and no promise for a single one. Where a number is unsure, the shorter one is taken. A relay that switches more than 30 V of
direct current gets a number only if its data sheet has one for that. Tell if it switches a motor or a lamp, such as `2 A motor`, as they wear it faster.

## As a command

```sh
# all steps of the first switch-on
ecad first board.kicad_pcb

# what you measured: names the causes
ecad first board.kicad_pcb +5V=5.02 +3V3=0

# sparks and coils
ecad shocks board.kicad_pcb
ecad cycle board.kicad_pcb
ecad broken board.kicad_pcb --test +3V3,+5V --table faults.csv

# what wears out first
ecad ages board.kicad_pcb --often K1=20/day --on 8

# how many days the battery gives
ecad battery board.kicad_pcb --battery "LiPo 1200 mAh" --program sleeper.bin
```

`ecad shocks`: `--kv 8` takes stronger sparks, `--at J1.2` looks at one pin, `--table spark.csv` saves its curves, `--netlist` prints its circuit for SPICE. `ecad broken`
with names of parts breaks only those. `ecad ages --run 10` lets the board run for ten seconds and counts how often its relays switch.
