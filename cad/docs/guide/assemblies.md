# Put parts together

An assembly holds several parts, says how they are joined, and moves the way the real thing will. You see what bumps into what before anything is made.

![A small robot arm that moves in both joints](images/assemblies/arm.webp)

**When?** As soon as two parts have to fit. Draw each part by itself first, and put them together early: then you see that a hole is in the
wrong place while it is still one number, and not a finished part.

**How it is thought.** An assembly does not copy its parts, it shows them. Change a part, and it changes here too. One part stands on the
ground, and every other one hangs on it by a joint. A joint says two things at once: where a part sits, and how it may still move.

## Make one

![Insert offers a new part, a circuit board or a file](images/assemblies/insert.webp)

1. Click the plus beside the tabs, then **Assembly**. If a part is open, the menu also offers an assembly that begins with it.
2. Click **Insert** and choose a part of this project, **A new part**, **A circuit board** or a file. The first one stands on the ground: it never moves.
3. Insert the next part, and drag it to where you can see it well.
4. Click **Joint**, or press `J`. Click a place on the part that should move, such as a hole, then the place on the other part where it belongs.

![Two clicks on two holes, and the arm hangs on its hinge](images/assemblies/joint.webp)

The part jumps into its place. Falkonda looks at both places and picks the joint that fits, and says why. Is it another one? Change **Kind** at the right.

| Kind | |
| --- | --- |
| **Rigid** | nothing moves, as with screws or glue |
| **Revolute** | a hinge or a wheel |
| **Slider** | a drawer |
| **Cylindrical** | a rod in a hole |
| **Planar** | slides and turns on a face |
| **Ball** | turns every way about a point |
| **Screw** | turning drives it along |
| **Pin slot** | a pin in a long hole |

**Which one?** Ask yourself what the real part may still do. Screwed on: **Rigid**. Turns on a pin: **Revolute**. Runs on a rail: **Slider**. When
you are not sure, take what Falkonda picked and drag the part: you see at once whether it moves as it should.

Is it the wrong way round? **Turn over**, or **Quarter** for a quarter turn. **Distance** leaves a gap between the two places.

## Change a part between the others

A cover has to fit its housing. Draw it from the housing itself, and it goes on fitting when the housing changes.

1. Click a part, then **Edit in place** at the right or in the bar, or press `Enter`. For something new, click **Insert**, then **A new part**: it opens in place by itself.
2. The part opens, and the others stay around it, see-through. **Others** above the stage makes them solid or hides them.
3. Click a flat face of another part and then **Sketch**.
4. In the sketch press `P` for **Project** and click an edge of the other part. The whole outline comes along.
5. Pull it up as usual. Then **Back to** the assembly, above the stage.

Change the housing, and the cover follows by itself. Its first step carries the name of the housing, so you see where its lines come from.

- **Up to** and **Plane** take faces of other parts too.
- **One of two parts leads.** If the cover takes lines from the housing, the housing can take none from the cover: each would wait for the other. Falkonda says so when you try.
- **Moved parts.** Open a lid, and its lines don't jump along: what you took stays where the other part stood then. **Follow** above the stage takes the new place.
- **To let go of it,** right-click the step with the name of the other part, then **Follow it no more**. The lines stay. The same happens by itself when you delete the other part.

Need it? Whenever two parts share an outline, a row of holes or a height: covers, seals, brackets, inserts. Parts that only touch need a joint and nothing else.

## Screw it together

![Fasten fills five empty holes at once](images/assemblies/screws.webp)

Press `F`, or click **Fasten** in the bar.

- **Empty holes** lists every hole that waits for a screw, with the right one for it. Blue lines show them all. **Fill 5 holes** puts them in at once.
- Switch a line off to leave its holes empty. The arrow beside it gives them another kind of screw. Holes that go **Through one part only** hold nothing together, so they start switched off.
- **No hole yet?** Click where two parts touch. Both are drilled, and the screw goes in. It lands on half millimetres from the middle, or just where you point with `Alt` held down.
- **How many** drills one hole, two across from each other, or all four corners.
- **It holds in** a thread, a brass insert or a nut. **Auto** takes a thread where the part is thick enough, and otherwise a nut.
- `Ctrl Z` takes the screws and their holes back together.
- A hole in inches gets a screw in inches. A pipe thread gets none, and the card says so: it takes a pipe fitting.

Make a plate thicker or a hole larger, and its screws change with it. Only a size that you chose yourself stays. Under **Checks** you see empty holes, screws that hold in too little thread and screws that are too long. **Fit it** puts that right.

How thick it has to be, and whether it holds: [Shafts, bearings, bolts and springs that hold](machine-parts.md).

## Screws, bearings and profiles

Click **Standard parts** in the bar, type what you need, such as `M5 x 20`, `6204` or `2020`, and press `Enter`. Then click a hole.

- **Screws** take their size from how wide the hole is, and their length from how thick everything under it is. Where the hole goes right through, a nut comes along. Where there is a thread, it ends in it. A hole made for a brass insert gets the insert too.
- **Bearings** and the rings that hold them fit a bore or a shaft. **Pins** fill their hole.
- Before you click, thin blue lines show what would go in, and its name stands beside the pointer.
- Are there more holes like it? The button at the foot of the panel fills them all.
- Profiles, tubes and bars are cut to any length: type it, then **Put it in**.

A size or length that you choose yourself switches **Size and length from the hole** off. Switch it on again when the hole should decide.

To change one later, double-click it. Another size, length or kind goes to all equal ones, or only to this one. In the **Parts list** each size is counted under its norm, ready to be ordered.

Threads are only drawn, which is fast. **Cut the real thread** makes them for a 3D printer.

## Many of one: rows, circles, holes

Pick a part, or several with `Shift`, and click **Pattern** in the bar. What holds it is held again at each copy, so the joints come along.

- A screw in a hole goes into all holes that were made together with it. Its nut and its washer come along. Everything else starts as a **Row**. **Circle** puts the copies around an axis, and **Holes** goes back to the holes.
- Type how many and how far apart. With another number, the copies that stay keep their joints. A distance below zero goes the other way.
- **Along** takes X, Y or Z, or click **Pick** and then an edge or a round face. The row follows that edge when its part changes.
- **Leave one out:** click its dot. Click the dot again to bring it back, or **Fill all** for all of them.
- Gears, belts and cams come along: make one planet wheel, link it to the sun, and put three in a **Circle**. All of them turn.
- Pick one copy to see what it belongs to. **On its own** takes it out of the pattern, and it stays where it is.
- **Dissolve** makes ordinary parts of all copies.

All patterns stand at the left under **Patterns**. The **Parts list** counts every copy that is there.

## The other side: mirror

Pick a part and click **Mirror**. Choose **Left right**, **Front back** or **Top down**, or **Pick a face** to mirror at it.

The panel says what stands there:

- Is the part its own mirror image, the same part is used, turned over if needed, and the parts list counts one more of it.
- Is it not, it needs a left and a right one. They stand in the parts list as two parts, and the mirrored one follows every change of the first. Standard parts such as screws are never mirrored.
- **Use the same part** and **Mirror it for real** let you decide otherwise.

## Put another part in its place

Pick a part and click **Replace**. Take a part of this project, or **Another size or kind** for a screw, a nut or a bearing.

The new one stands where the old one stood, turned the same way, and each joint looks for the same place on it: the same hole, the same shaft, the same end. Then you read how many joints fit. Those that find nothing to hold on to are switched off and named with the reason, and **Show** goes there. Nothing is thrown away.

Were there more of the old part, one click replaces them too. Copies follow their original by themselves. `Ctrl Z` brings the old part back.

## Move it

![The arm follows the pointer](images/assemblies/move.webp)

- **Drag** a part. Everything that is joined to it comes along, also when the parts form a closed chain.
- Click a joint and type a number, or pull the slider.
- **Turns only so far**, or **Goes only so far**, gives a joint its two ends.
- **Hold it here** is a brake: nothing else moves this joint.
- **Stop at contact** in the bar lets a part stop where it runs into another one.
- **Start pose** brings all joints back.

To play a movement, click the plus beside **Poses**, move the parts, and click the plus again. `Space` plays the poses one after the other.

## Cables, hoses and pipes

![Two clicks, and a cable follows the lid as it shuts and opens](images/assemblies/cable.webp)

Press `C`, or click **Cable or pipe** in the bar. Choose at the right what it is, then click where it begins and where it ends: a plug of a board, a hole, a nozzle or any face. It finds its way through the case by itself, around everything that is there.

| Kind | |
| --- | --- |
| **Cable** | wires in one jacket |
| **Bundle** | single wires side by side, in their colours |
| **Hose** | bends, and water or air flows in it |
| **Pipe** | straight pieces with bends, or with elbows |

**Lead it where you want it.** Pull the cable, or a teal dot on it, onto a wall or a floor: there it is held, as with a clip, and goes along when that part moves. Hold `Alt` to leave the point hanging in the air. `Del` takes the point away again.

**It moves with the joints.** Falkonda tries every joint that moves the two ends, from one limit to the other, and makes the cable just long enough. At the right it says if it is too short, caught, bent too sharply or too near to a part, and at which position of which joint. **Show** takes you there. A hinge without limits is tried until something touches, so give it limits.

**The numbers.** *Smallest bend* is a rule of thumb for the kind and the thickness, larger for what moves. If your case has no room for it, Falkonda takes the widest bend that fits and tells you. The data sheet of your cable knows better: click the number and type it. *Distance to parts* is the air it keeps. **Fixed length** is for a cable you bought: it hangs with the rest of its length, or says that it is too short.

**Branches.** Click a point where the cable is held, then **Branch off here**, then the other plug.

**Wires.** Between two plugs of boards the wires are there by themselves: one for each pin, to the pin with the same net on the other board. The plus beside **Wires** adds one. With its wires the cable knows how thick it is. If your boards are joined in one product in the board app, **Cables from the board app** brings all of its cables with their wires, colours and branches, and you do nothing but lead them.

**To the bench.** **Laid flat** is a drawing with every length, the plugs, the branches and a table of the wires; for a pipe it says how to bend it. Save it as PDF or DXF, also **As large as it is**, to lay the wires on it. The **Parts list** says what to cut off each roll. The STEP file has the cables too.

Cables are in the parts list, on workshop drawings with what they weigh, in STEP files, and in pictures and videos, where they bend along with the parts.

In [PartScript](videos-from-a-script.md) the word is `cable(...)`.

Without a window: `falkonda-cad cable product.cad --table wires.csv --flat cables.pdf`. It ends with an error if a cable is too short or caught.

## Gears, belts, racks and cams

No gears yet? **Gears** in the bar makes a pair, a planetary set or a worm that holds your torque: [Gears that carry their load](gears.md). Those are linked already.

One part drives another. Give both their joints first, so that a wheel turns on its axle and a bar slides on its rail.

1. Click **Motion link** in the bar, or press `L`. It stands there as soon as two joints can move.
2. Click the part that drives.
3. Click the part it drives.

Falkonda looks at their shapes and finds the rest by itself: it counts the teeth, measures the wheels, and turns the second gear a little so that its teeth stand in the gaps. The panel at the right says what it found.

| Kind | |
| --- | --- |
| **Gears** | teeth in teeth: side by side, one inside of the other, at an angle, or a worm and its wheel |
| **Belt or chain** | two wheels apart. You see the belt and how long it has to be |
| **Rack and pinion** | turning drives a bar along, also a lead screw and its nut |
| **Cam** | the outline of one pushes the other. A small curve shows how high it lifts at each angle |
| **Any ratio** | you say how far the second one goes |

- Is it another kind? Change **Kind**. Every number can be typed, too. **Count them on the parts again** goes back to what the parts say.
- **The other way round** turns the direction, and crosses a belt.
- Pull at either of the two parts, and the other one comes along. **Show how it moves** goes once around.
- Give a gear more teeth, and its link counts them again. Only a number that you typed stays.
- For a train of gears, link the first with the second and the second with the third. In a planetary gearbox join the planets to their carrier, then link sun and planet, and planet and ring.
- Links work in poses, in videos and in **Simulate** as well.

All of them stand under **Motion links** at the left. Click one to change it, and press `Del` to delete it.

## Does it fit?

Look at **Checks** at the right, with nothing picked.

![A joint is turned too far, and the clash is marked](images/assemblies/fits.webp)

- Parts that run into each other are marked, with how deep. **Show** goes there. A press fit or a screw in plastic is right that way: **It is meant to** takes it off the list.
- **Overlaps in orange** switches the colour off and on. It stays as you leave it, and the list stays too. With very many overlaps, as in a large file of another program, it starts off. **Show** still colours the two parts you look at. The switch is also under **How it looks** below the cube.
- **All of them are meant to** takes every overlap off the list at once. `Ctrl Z` brings them back.
- "It can move in 2 ways" says what is still loose. **Everything is held** means nothing moves any more.
- Click two parts with `Ctrl` held down to see how near they are to each other.
- **Section** cuts the view open, the parts stay whole.
- **Notes** pins words to a place. They go along with their part: [Notes](showing.md#pin-notes-to-a-place).

## Many parts

- Click a part and the list at the left goes to it. In a closed group the first click takes the group, the next one opens it and takes the part.
- Click a part in the list and the view goes to it. What covers it turns see-through, and a hidden part shows as long as it is picked. `Esc`, or the arrow beside **Fit to window**, goes back to the view before.
- **Group** puts what is picked together. A group can be moved, hidden and folded away as one thing.
- An assembly can be put into another assembly.
- Change a part once, and it changes everywhere it is used. Click a part, then **Edit in place** to change it where it stands, or **Open its part alone**.
![Exploded view pulls the arm apart](images/assemblies/apart.webp)

- **Exploded view** shows how everything goes together.
- **Parts list** counts equal parts and gives material and mass. **Save as a table** writes it for a spreadsheet.

Thousands of parts are fine: parts that are small in the picture are drawn simply, and hidden ones are built last.

## Variants

The same product with a cover and without, or with a longer shaft: that is one assembly with two variants.

1. Click the plus beside **Variants** at the left and type a name. What you had so far is now called **Standard**.
2. Click a part with the right button and choose **Leave out of this variant**. It stays grey in the list, and the plus beside it takes it in again. To change a size, pick the part and choose its **Variant** at the right.
3. Click a variant in the list to use it. Whatever you change goes into the one in use.

A part that is left out is not weighed, not counted in the parts list and not exported, and its joints hold nothing in **Checks** and **Simulate**. To only look behind a part, **Hide** it: then it still counts. A part you put in later is in all variants. Copies in a pattern go with their original.

## The same assembly twice, each in its own position

Put an assembly into another one, for example a robot arm on the left and on the right. Pick one of them: under **Position** at the right stand its joints. Pull a slider, type a number, or choose one of its poses under **It stands**. Only this one moves, and what is joined to it comes along. The first line of that list lets it follow the other assembly again.

Has the assembly inside variants of its own, **Variant** at the right chooses which one stands here.

## How it goes together

![The arm is built step by step](images/assemblies/together.webp)

**Assembly instructions** makes instructions like those that come with furniture. You do nothing for them: Falkonda takes the assembly apart in
thought, always what nothing holds back, and turns that round.

- Each step shows the new parts in colour, arrows where they go in, how many screws, and the key or spanner they need.
- `Right` and `Left` go through the steps, `Space` plays them one after the other. Click a part to see its step.
- **Drag** a step in the list to another place to change the order. If a part no longer gets in, the step says what is in the way, and
  **Find a place for it** moves it to where it fits. `Ctrl Z` takes a change back, **Work it out anew** all of them.
- **Join with the one before** makes one step out of two, **Split** takes one apart.
- Write your own title, or a note such as how tight a screw is. Turn the view and click **Use this view** to draw the step from there.

Then take it with you:

- **Save as PDF** has one page for each step, and the parts and tools you need in front.
- **Film** lets every part go in by itself.
- **Browser** is one file for a phone or a tablet at the bench. Steps can be ticked off. It needs no internet.

Good to know:

- Parts go in straight, one after the other or together. What has to be tilted, turned in or bent to get to its place comes "ready made": as one piece, and
  the page says so. A part that is pressed in or made of rubber may squeeze a little.
- Screws, nuts and washers are known by their shape and name. Look over a step in which one is missing its tool.
- Cables, hoses and pipes are named in the last step and not drawn.
- It is a proposal for the order, not a check that a hand or a spanner has room.

## Does it still fit when every part is a bit off?

![The motor has room under the lid, yet 48 of 1,000 get too much](images/stack-up.png)

No part comes out exactly as drawn. **Tolerance stack-up** says what becomes of a gap when they all are a bit off.

1. Click **Tolerance stack-up**, then the two faces the gap is between.
2. Falkonda finds the sizes in between by itself, and what each of them may be off: what the drawing of the part says first, then the norm of a bought part,
   then what is usual (ISO 2768). You see the smallest and the largest gap, how 997 of 1,000 come out, and which size matters most.
3. Say at **Gap from ... to ...** how small and how large it may be. If it does not always fit, **Make it fit** makes the cheapest sizes tighter.
   If another length would do it for free, the page says so.

- Type another tolerance beside a size: `0.1`, `+0.1 -0.05`, or a fit such as `H7`. Empty it to get the usual one back. It counts for every part like it.
- **It has to fit for** every single one is the safest and the dearest. Where many are made, a few that do not fit may be cheaper.
- A pin has play in its hole. Say where it lies if something pushes it to one side.
- **×** beside two parts that touch: they do not hold each other, look for another way.
- Where joints turn, as in a crank, it is worked out with them, for the place they stand in now.
- **Spread** says how sizes lie within their tolerances, **Other sizes** what holds for parts without a drawing.
- **Save table** writes it for a spreadsheet.

The gaps stay in the file. `cad-app stack product.cad` tells them without a window, and ends with an error if one of them does not fit. The housing of the picture is a script, `docs/examples/housing.kern`.

Good to know:

- Only sizes count. Faces that are not flat, holes that lean, parts that bend, and heat are not in it.
- The tolerance that you type is kept with the assembly. Write it on the drawing of the part too, or nobody makes it so.
- A joint between two parts that do not touch is taken as exact, and so are the joints inside an assembly that was put into this one.
- "Usual" is a guess at how a good workshop works. Ask yours, and measure the first parts.

## Boards and cases

**Insert**, **A circuit board** puts a KiCad board in with all its parts. If a [case](case.md) made around that board is there too, the board goes to its place in it by itself. When the board changes, the assembly follows.

## Simulate the whole product

![The program on the board opens a barrier, waits, and closes it](images/assemblies/simulate.webp)

**Simulate** stands in the bar as soon as a joint moves or a part is held by nothing. Parts fall, swing and push each other. With a circuit board in the assembly it also switches the board on, runs the real program on its processor, and lets the motors on it move the joints. The joints press the switches of the board, turn its knobs, and their weight pulls at the motors.

1. Click **Simulate**. A single motor and a single joint find each other by themselves. Otherwise say at the right which motor moves which joint, and how far for one turn.
2. Choose the program of the processor. A program with the name of the board beside it is found by itself.
3. Say what the board feels: which joint presses which switch, and where.
4. Under **Contact**, say which parts are loose. See below.
5. Click **Run** at the right, or press `Space`. Press the buttons of the board at the right, or drag a part to hold it back by hand.

You see speed and current of each motor, what the program says, and whether a motor is stuck. `Space` pauses, `Esc` stops, and every joint goes back to where it was.

### Parts that push each other

An arm stops at what stands in its way, a gripper holds what it closes on, and a ball rolls down a slope. Parts touch with their true surface, so a peg goes into its hole.

- **Add a loose part**: loose parts fall and get pushed around. Every other part without a joint stays where it is, and others run against it. **All without a joint** makes all of them loose at once.
- **Friction coefficient**: oiled steel has about 0.1, dry metal and plastic 0.3, rubber 0.8.
- **Bounce**: 0 stays where it falls, 1 jumps back as high as it came from.
- **Floor under everything**: a floor at the height of the lowest point, so that nothing falls away. It is there unless you turn it off.

While it runs, **Contact forces** says how hard two parts press on each other. Parts that a joint holds together right where they touch, such as a shaft in its hole, don't push each other: the joint does that. Two parts that stand in each other at the start go through each other, and a warning names them. A loose part needs a material, or it weighs nothing.

Turn **Parts push each other** off if only joints and weight should count.

Without a window: `cad-app run product.cad press SW1 wait 3 --table run.csv --shot end.png`. The table also says where each loose part is.

## Does it hold?

**Strength and heat** at the right asks the whole assembly: whether its parts and screws stand a load, whether the parts slip on each other, and how it
swings. The screws from **Fasten** are found by themselves. See [Strength and heat](strength-and-heat.md).

## Colours and surfaces

Click a component and open **Appearance** at the right. It is only for this component: its part, and others of the same part, stay as they are. **As its part** takes it away again. In a component of several bodies, those with a colour of their own keep it, until you click **Replace**.

## Pictures and videos

Click **Picture** in the bar. Every ready video shows by itself how the joints move: from pose to pose, or a single joint between its two ends. In a scene, **The joints** at the right says what moves: **Stand still**, **Show how it moves**, or go to one of your poses. Click a part to give it a surface, for all equal parts or for **Only this one**. They have it outside of the picture too. More is in [Pictures and videos](pictures-and-videos.md).

## From a script

A PartScript can make the parts and join them, move them in a video, and list the nearest distances on the way. `assembly([...],"arm.cad")` in it writes a project that opens here. See [Videos from a script](videos-from-a-script.md).

## Files of other programs

Open a STEP file with several bodies and click **Make an assembly of it**. The bodies keep their names and colours, stand where they stood, and equal ones are counted together.

An assembly from Fusion 360 or SolidWorks opens as one right away. Each design is a part you can change, and a change shows on every copy. Hidden parts stay hidden.

- **Fusion 360**: the joints come along, with their ends. Drag a part and it moves. Joints that Falkonda does not know, such as gears that turn each other, are left out, and the message after opening names them.
- **SolidWorks**: every part stands in its place, and its mates become joints. Mates that are not clear are named: join these parts here. If part files are missing, the message after opening names them, and the rest is shown.

**Export** saves the assembly with every part in its place.

**Nest** lays all its flat parts onto sheets for a laser: [Cut parts out of sheets](cutting-sheets.md).
