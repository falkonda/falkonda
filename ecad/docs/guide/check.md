# Check and repair

A board that looks right can have a gap of 0.05 mm too little somewhere among a thousand tracks. The check finds it in a second, says why it matters, and
repairs what it can. Press `F7` often: after each larger change, and always before you order.

![Mistakes are found, shown and repaired](../pictures/check-and-repair.webp)

## Look for mistakes

1. Press `F7`. **Design rule check (DRC)** looks at distances, holes, connections, and whether the board still fits its schematic.
2. Click a line. The board shows the place, and the line says what is wrong, by how much, and what to do.
3. Press **Repair**, or **Repair all that can be** at the top.

Where Falkonda knows a repair, it draws it first. The board changes only when you press the button. A repair is offered only after all checks ran again and
nothing new was wrong.

**Red or yellow?** Red has to go: a short, an open connection, copper that is too close. Yellow is worth a look, such as print that is cut off at the edge.
If something is right as it is, say so with **It is right**, and it goes to the end of the list. **Hide this kind** puts away all of the same sort.

The list follows each change that you make. So leave it open while you put things right.

## Ask why something is there

![A note at a chip says what it does here](../pictures/why.webp)

The check knows rules. It doesn't know whether you meant it that way. Point at a part, a track or a via and press `?`: Falkonda says what it does there, why
it is so wide or so close, and what would be better.

## Are the tracks good, not only allowed?

*Comes with the next version.*

A board can keep every rule and still work badly: a supply track that gets warm, a capacitor that is close to its chip but far away along the copper, a pair
whose lines go separate ways.

When all is joined, *Route* looks for such things by itself and lists them in the panel at the side. Behind each line stands where its limit comes from: a rule of
your board, a calculation, or our opinion.

**When you need it:** after the autorouter, and even more after you laid tracks yourself. And if somebody gives you a finished board: is it as good as they say?

## Will it solder?

*Comes with the next version.*

In the oven, the solder at one end of a tiny part can melt first and pull the part upright. The list of mistakes names such parts, says why, and offers a
repair: thin bridges to the copper area, another track width at the pad, or equal paste. If all is well, a line at its end says how fast the oven may warm
up. This is an estimate, not a promise.

**When it matters:** for parts of size 0402 and smaller, if a factory puts them on. By hand you would notice.

## Does it fit its case?

*Comes with the next version.*

You have the case as a drawing, and you want to know if the plug meets its hole.

1. Open *Check → Check in enclosure* (`Shift F5`) and choose the case as a STEP file. Every mechanical program can save one.
2. The case stands around the board, and one sees through it. The place of the board is found by its screw holes. If it is wrong, turn the board, take the
   next place, or move it by hand.
3. Go through the list. It says what doesn’t fit: an opening that is off, with how far and which way, a button that doesn’t reach, a part under the lid, a
   finger that could touch the mains, an antenna in metal. Click a line to go there.
4. Below is how warm the parts, the air and the outside of the case get. Say what the case is made of, whether it stands on a table, which side is up, and
   whether a fan blows through it. Select a part to lead its heat to the case with a pad.

Save the case again in the other program, and the list follows by itself. What you said is kept beside the board.

The air inside was within a few percent to 22 % of what makers of cases publish. It doesn’t replace a thermometer in the first real device, and it never says
that a device is safe.

More boards in the same case? See [several boards](several-boards.md#do-all-boards-fit-into-one-case).

No case yet? Falkonda makes one around your board: [A board and its case](../../../docs/guide/board-and-case.md).

## Say something about a place

*Comes with the next version.*

![A question is written at a button, and stays there with a number](../pictures/remark.webp)

"Is there room for a finger?" belongs at the button, not into an e-mail.

1. Press `Shift F9`, then **New remark**.
2. Click the place, on the board or on a page of the schematic. On a part, the remark stays with the part when it moves.
3. Write, and press `Enter`. The place gets a number. A click on the number opens the remark again.

Anyone can answer, or press **Done**. **About everything** is for what has no place. Before the files for the factory are made, Falkonda says how many remarks
are still open.

## Go through the list, with somebody else

*Comes with the next version.*

![A list of points to look at before the board is ordered](../pictures/the-review.webp)

**Design review** is a list of what no program can see: does the plug fit the cable, is there a way to find faults, is the right side up?

1. Choose *Check → Design review*. Best sit down with somebody who did not draw the design.
2. Click a point, look, and say **Right**, **Wrong** or **Doesn't apply**.
3. Add points of your own. Next time you will know what went wrong this time.

If the design changes afterwards, the points it matters for ask to be looked at again. **A finished list is no promise that the board works.** But the hour
that it takes is the cheapest hour of the whole project.

Remarks and review are in the file `NAME.remarks` beside the project. KiCad leaves it alone. If you use git, commit it together with `.gitattributes`: then git
puts together what several people wrote.

## Mains voltage

Falkonda keeps wide gaps around the mains and tells you what is missing. It never says that a board is safe. Have someone qualified look at it before you
build it.

## As a command

```sh
# find mistakes; --json for other programs
ecad drc board.kicad_pcb

# tell what could be repaired
ecad repair board.kicad_pcb --try

# do it
ecad repair board.kicad_pcb

# are the tracks good, on any board
ecad quality board.kicad_pcb

# the numbers of two boards side by side
ecad quality mine.kicad_pcb theirs.kicad_pcb

# parts that would stand up in the oven, and why
ecad solder board.kicad_pcb

# change what can be changed
ecad solder board.kicad_pcb --fix all

# what doesn’t fit, and how warm it gets
ecad case board.kicad_pcb case.step

# remember the case for this board
ecad case board.kicad_pcb case.step --keep

# the whole simulation, in the case
ecad simulate board.kicad_pcb --case

# what people said, and what is open
ecad remarks my-board.kicad_pro

# also: answer, done, open, remove
ecad remarks my-board.kicad_pro add "Too close?" --at R5

# the list
ecad review my-board.kicad_pro

# also: wrong, skip, clear, add, remove
ecad review my-board.kicad_pro ok 1 2
```
