# Check and repair

**Look for mistakes** (`F7`) checks distances, holes, connections, and whether the board still fits its schematic.
Each finding is shown on the board. Where Falkonda knows a repair, it draws it first; the board changes only when
you press **Repair**. A repair is offered only after all checks ran again and nothing new was wrong.

```sh
ecad drc board.kicad_pcb           # find mistakes
ecad repair board.kicad_pcb --try  # tell what could be repaired
ecad repair board.kicad_pcb        # do it
```

## Fast signals and radio noise

*Check → Signals and radio noise* (`Shift F7`) says whether clocks ring, whether fast data arrives, and how loud the
board is next to the limits of FCC and CE. **This is an estimate, never a pass.** Only a test house can say that.

```sh
ecad advice board.kicad_pcb   # tips about signals, power and noise
ecad eye board.kicad_pcb      # what the receivers of fast signals see
ecad noise board.kicad_pcb    # what a test house would hear
```

## Remarks

Say something about a place, for yourself or for others who work on the design.

1. Click **Check** at the top, then **Remarks** (`Shift F9`), then **New remark**.
2. Click the place, on the board or on a page of the schematic. On a part, the remark stays with the part when it moves.
3. Write, and press `Enter`. The place gets a number. A click on the number opens the remark again.

Anyone can answer, or press **Done**. **About everything** is for what has no place. Before the files for the factory
are made, Falkonda says how many remarks are still open.

## Review

The tab **Review** beside it is a list of what no program can see: does the plug fit the cable, is there a way to find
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
