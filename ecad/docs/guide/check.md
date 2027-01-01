# Check and repair

**Design rule check (DRC)** (`F7`) checks distances, holes, connections, and whether the board still fits its schematic.
Each finding is shown on the board. Where Falkonda knows a repair, it draws it first; the board changes only when
you press **Repair**. A repair is offered only after all checks ran again and nothing new was wrong.

```sh
ecad drc board.kicad_pcb           # find mistakes
ecad repair board.kicad_pcb --try  # tell what could be repaired
ecad repair board.kicad_pcb        # do it
```

## Will it solder?

In the oven, the solder at one end of a tiny part can melt first and pull the part upright. The list of mistakes names
such parts, says why, and offers a repair: thin bridges to the copper area, another track width at the pad, or equal
paste. If all is well, a line at its end says how fast the oven may warm up. This is an estimate, not a promise.

```sh
ecad solder board.kicad_pcb            # which parts, and why
ecad solder board.kicad_pcb --fix all  # change what can be changed
```

## Where the current of a fast signal flows

Every signal needs a way back. Fast currents come back in the copper right below their track. A gap there sends
them around it, and signal and way back become an antenna.

1. Open *Check → Return current path* (`Shift F12`). The worst signal of the board is shown first.
2. The dots show the signal going out and its current coming back. The glow has the colour of the layer it flows in.
3. An orange mark is a gap that does harm, a grey one is harmless. Click on its line in the panel to look there.
4. The panel says what cuts the copper and what helps. If Falkonda can repair it, there is a button for that.

Click on any other track to see its current. *If it were slow* shows how different a slow current flows.

```sh
ecad returns board.kicad_pcb           # signals whose way back does harm, and what to do
ecad returns board.kicad_pcb SPI_SCK   # one signal, more exactly
```

It is worked out from the copper as it is filled now. What happens inside the chips it can't know.

## Are the tracks good, not only allowed?

A board can keep every rule and still work badly: a supply track that gets warm, a capacitor that is close to its chip but far
away along the copper, a pair whose lines go separate ways. When all is joined, *Route* looks for such things by itself and
lists them in the panel at the side.

```sh
ecad quality board.kicad_pcb                   # any board, also one that somebody laid by hand
ecad quality mine.kicad_pcb theirs.kicad_pcb   # numbers of both side by side
```

Behind each line stands where its limit comes from: a rule of your board, a calculation, or our opinion.

## Does it fit its case, and how warm does it get inside?

1. Open *Check → Check in enclosure* (`Shift F5`) and choose the case as a STEP file. Every mechanical program can save one.
2. The case stands around the board, and one sees through it. The place of the board is found by its screw holes. If it
   is wrong, turn the board, take the next place, or move it by hand.
3. The list says what doesn’t fit: an opening that is off, with how far and which way, a button that doesn’t reach, a part
   under the lid, a finger that could touch the mains, an antenna in metal. Click a line to go there.
4. Below is how warm the parts, the air and the outside of the case get. Say what the case is made of, whether it stands on
   a table, which side is up, and whether a fan blows through it. Select a part to lead its heat to the case with a pad.

Save the case again in the other program, and the list follows by itself. What you said is kept beside the board.
More boards in the same case? See [several boards](several-boards.md#do-all-boards-fit-into-one-case).

```sh
ecad case board.kicad_pcb case.step          # what doesn’t fit, and how warm it gets
ecad case board.kicad_pcb case.step --keep   # remember the case for this board
ecad simulate board.kicad_pcb --case         # the whole simulation, in the case
```

The air inside was within a few percent to 22 % of what makers of cases publish. It doesn’t replace a
thermometer in the first real device, and it never says that a device is safe.

## Pairs, side by side

Fast plugs such as USB 3, HDMI and PCI Express send each signal over two lines. Both have to arrive together, and run
side by side all the way. In a bend the outer line falls behind.

1. Open *Check → Differential pair check* (`Alt F7`). The worst pair is shown first. Click on any track to see its pair.
2. The curve shows how far one line is behind, from chip to chip. Point at it to see the place on the board.
3. Click **Mend it where it happens**. Small teeth on the line that is ahead put both side by side again. If a rule of
   the board stops it, you can do it anyway.

Boards have woven glass inside, and a line over a thread is slower than one between two. The panel says how much that
can be. **Lead it in a slight zigzag** makes it small, and so does a tick at **The factory turns the board**. Say the turn in your order too:
some factories want more money for it.

At the end of the panel you choose how fast the signals are, and the material, the glass and the copper of the board.

```sh
ecad pairs board.kicad_pcb                    # pairs with a line that is behind, and where
ecad pairs board.kicad_pcb --mend             # put them right there
ecad pairs board.kicad_pcb USB3 --zigzag      # one pair in a slight zigzag over the glass
ecad pairs board.kicad_pcb --turn 10          # ask the factory to turn the board
ecad pairs board.kicad_pcb --material "Megtron 6 1078" --foil hvlp
```

What the glass does is an estimate: nobody knows where its threads will lie under your pair.

## Memory timing

*This comes with the version after 0.8.0.*

A DDR memory looks at its lines at one moment. Each line has to be there a little before it, and stay a little after it. The
chips take most of that time. Your board gets the rest, and this tool says what is left over for each line.

1. Open *Check → Memory timing (DDR)* (`Alt F9`). Chip, processor and speed are found by themselves. The worst line stands first.
2. Green lines are in time. Red ones come too late or too early, and the list says by how much.
3. Click a line to see it on the board, and what takes its time: length, echoes, lines beside it, the reference voltage and the supply.
4. Click **Repair the red lines**. Only these get another length. Undo takes it back in one step. What another length can’t
   repair stays red, and the panel says what would help.

Is the speed wrong, because you run the memory slower? Choose yours at the end of the panel.

Lines are not equally long inside the case of a processor either. If its maker publishes a list with a row for each ball, copy it
and click **Paste the maker’s list**. Then these ways are in the sum, too.

```sh
ecad memory board.kicad_pcb                 # the worst lines, and all that are red
ecad memory board.kicad_pcb DQ5             # one line, and where its time goes
ecad memory board.kicad_pcb --speed 1066    # at another speed, in Mbit/s
ecad memory board.kicad_pcb --repair        # give the red ones another length
ecad memory board.kicad_pcb --case list.csv # the ways inside of the processor, from its maker
```

It works for DDR3, DDR3L, DDR4 and LPDDR4, with numbers from public data sheets. Few makers of processors publish theirs. Then the
processor is taken to be as exact as the memory, and the panel says so. It is a calculation, not a measurement: test the memory on
your first boards.

## Fast signals and radio noise

*Check → Signal integrity and EMC* (`Shift F7`) says whether clocks ring, whether fast data arrives, and how loud the
board is next to the limits of FCC and CE. **This is an estimate, never a pass.** Only a test house can say that.

```sh
ecad advice board.kicad_pcb   # tips about signals, power and noise
ecad eye board.kicad_pcb      # what the receivers of fast signals see
ecad noise board.kicad_pcb    # what a test house would hear
```

### The chips as their makers describe them

Makers of chips give out signal models, files that end with `.ibs`. They say how hard a pin drives and what it takes.
Without one, Falkonda goes by usual values, and it says which of the two it used.

1. In *Signal integrity and EMC*, look at **Chips, by their makers**. Click a chip.
2. **Find it at its maker** searches the site of the maker in your browser. Save the file: Falkonda notices it and puts it into the folder
   `ibis` beside your board. **Take a file…** does the same with one you already have. You can also drop it on the window.
3. Some pins have several settings, such as strong and weak. Falkonda takes the one that is nearest to what is usual.
   Choose another if your program sets it otherwise.
4. **Slow** and **Fast** show the slowest and the fastest chips that the maker sells. A good board works with both.

```sh
ecad ibis board.kicad_pcb                          # which chips have a file, and what their pins do
ecad ibis board.kicad_pcb --take U3=flash.ibs      # give a chip a file
ecad ibis board.kicad_pcb --chips slow             # then `ecad eye` and `ecad edge` go by slow chips
```

Falkonda never runs programs that come with such files (AMI). It reads the rest and says so.

This comes with the version after 0.8.0.

## Remarks

Say something about a place, for yourself or for others who work on the design.

1. Click **Check** at the top, then **Comments** (`Shift F9`), then **New remark**.
2. Click the place, on the board or on a page of the schematic. On a part, the remark stays with the part when it moves.
3. Write, and press `Enter`. The place gets a number. A click on the number opens the remark again.

Anyone can answer, or press **Done**. **About everything** is for what has no place. Before the files for the factory
are made, Falkonda says how many remarks are still open.

## Review

The tab **Design review** beside it is a list of what no program can see: does the plug fit the cable, is there a way to find
faults. Go through it before you order, best with somebody who did not draw the design. Click a point and say **Right**,
**Wrong** or **Doesn't apply**. If the design changes afterwards, the points it matters for ask to be looked at again. You
can add points of your own. **A finished list is no promise that the board works.**

Remarks and review are in the file `NAME.remarks` beside the project. KiCad leaves it alone. If you use git, commit it
together with `.gitattributes`: then git puts together what several people wrote.

```sh
ecad remarks my-board.kicad_pro                          # what people said, and what is open
ecad remarks my-board.kicad_pro add "Too close?" --at R5 # also: answer, done, open, remove
ecad review my-board.kicad_pro                           # the list
ecad review my-board.kicad_pro ok 1 2                    # also: wrong, skip, clear, add, remove
```

## Mains voltage

Falkonda keeps wide gaps around the mains and tells you what is missing. It never says that a board is safe. Have
someone qualified look at it before you build it.
