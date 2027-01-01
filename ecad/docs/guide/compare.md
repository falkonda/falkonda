# Compare two versions, and put two together

You changed a lot and want to know what. Or two people worked on the same board, and both changes should be in it.

## See what has changed

Open the board or the schematic, then *Check → Compare versions*. It begins with what fits best: the last save, or
the last commit if the project is in git.

- The list says in words what is different: "R1: Value 4k7 → 10k", "U3: Turned by 90°", a new track, another rule.
- On the design, what is new is green, and what was there before is red. All else is dark.
- Click a line to go there. Click it again to see all changes.
- The list goes along while you work, so you always see what you did since.
- What only looks different, such as a part that moved on its page, is left out. Tick **Also what only looks different** to
  see it, too.

Press **Compare with something else** for any earlier save, any commit of git, or **Another file**, such as the one that
a colleague sent.

## Compare with what a factory got

This comes with the version after 0.7.0.

Is the board that lies here the one that was ordered? Open it, press *Check → Compare versions*, **Compare with something else**,
then **Another file**, and choose the zip that went to the factory, or one of its Gerber files. The others beside it come along.

Falkonda makes the files of your board as it is now and lays both on each other: all copper, the solder mask, the paste, the
printing and every hole. Each place that differs is one line with its size. Green is only on yours, red is only in the files.
What is narrower than 0.005 mm counts as the same, as programs round.

For two sets of files, without any board: `ecad diff old.zip new.zip`.

## See what the board does differently

For a board, **What it does** stands above that list. *Simulate → Compare versions* leads there, too. Falkonda powers up both versions in simulation and says what is different:

- **Supplies:** "VPP: 1.11 V lower: 11.7 V, was 12.9 V", and what each gives and loses in the copper.
- **Start:** "+3V3: starts 395 µs later", and what it takes at first.
- **Lights and clocks:** "D1: blinks 55 % faster", or shines brighter.
- **Heat:** "U1: 24 °C cooler", with the watts that it makes now and made before.
- **Limits, noise and fast signals:** what comes closer to its limit, shakes its supply more, or doesn't arrive any more.
- **Mistakes:** those that are new, with an exclamation mark, and those that are gone, with a tick.

Click a line, and the board shows the part or the net. "Does the same as before" means that nothing is different by more than
the calculation itself can tell.

It goes along with your changes. On large boards that take longer, press **Work it out again**.

> Voltages and loads that you set under *Simulate* count for both versions. "Rests on a guess" says that a part or a load isn't
> known for sure. It is guessed alike for both, so what is different is surer than the numbers themselves. Programs of processors don't run here.

## Bring one change back

Click a line, then **Bring this back**. Only that change goes back to how it was, and all else stays. `Ctrl Z` takes that back.

For a whole earlier version: *File → Version history*.

## Put the work of two people together

You both started from the same file, and each of you changed it.

1. Open yours, and press *Check → Compare versions*.
2. Press **Compare with something else**, then **Another file**, and choose theirs.
3. Press **Put both together**.

Before you do, the list shows what is different between you: yours is green, and theirs is red.

What only one of you changed is taken over: parts, wires, tracks, texts. Copper areas are filled again.
Where both changed the same thing, yours stays, and the list says so. Click such a line and press **Take theirs** if theirs is better.

Then press `F7`. Nobody has seen both together yet: two tracks may cross now, though each was right alone.

> It finds what you both started from in the earlier saves on your computer, or in git. If it has none, it says so. You
> can still take their changes one by one.

## With git

Git puts texts together line by line, which breaks boards and schematics. Tell it once in each copy of the project to ask
Falkonda instead:

```sh
ecad merge --git
```

From then on `git merge` and `git pull` put both sides together by parts and tracks. If both changed the same, git stops
as it always does: open the design, and *Compare versions* shows the other side. When it is as you want it, save, then `git add` and `git commit`.

## With commands

```sh
ecad diff board.kicad_pcb                  # since the last commit, or else since the last save
ecad diff board.kicad_pcb --git v1.0       # since a commit, a tag or a branch
ecad diff old.kicad_pcb new.kicad_pcb      # between two files
ecad diff old.kicad_pcb new.kicad_pcb --does   # and what the new one does differently
ecad merge before.kicad_pcb mine.kicad_pcb theirs.kicad_pcb -o both.kicad_pcb
```

```sh
ecad diff board.kicad_pcb sent.zip         # a board and what the factory got
ecad diff old.zip new.zip                  # two sets of Gerber files or ODB++
```

`--does` also works with `--git` and `--back`. `--supply +5V=9`, `--load U1=80m`, `--around 40` and `--wind 1` tell the
simulation what it can't know, for both versions. `--json` gives the list to other programs, with the numbers before and after.
