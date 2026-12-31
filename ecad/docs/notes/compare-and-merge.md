# Compare two versions, and merge them

State: 31 December 2026.

**Comparing** (`crates/diff`, `crates/app/src/differs.rs`, `ecad diff`)
- Things are matched by their ids and then by their names, never by their place in the file. What only looks different has
  `only_looks` and is left out unless asked for.
- States come from files, the kept versions (`ecad-earlier`) and git (`State::of_git`, which runs `git show`).
- The window compares again after each change, in the background. `Differs::old` goes along with that work and comes back with
  the answer. If the work ends without one, the panel says that this program has a fault.
- Two parts of the picture (`Part::Gone`, `Part::New`) lie over the dimmed design. `Part::Fresh` is something else: what an AI just changed.

**What a board does differently** (`crates/behaviour`, `crates/app/src/doing.rs`, `ecad diff --does`)
- `Behaviour::of` keeps the numbers of one version: the `Report` of ecad-bench, what blinks and swings (`Pace`), the edges of
  clocks and the eyes of fast signals. `shifts` pairs two of them by `ecad_diff::same`, so a renamed part or net stays the same one.
- Nothing is told below `least.rs`. A test turns a board by 10° on its sheet, so that all squares of copper and heat lie
  otherwise, and nothing may be told. The example `turned` does that with any board. Its largest was 1.1 °C at 83 °C over the air, so
  heat counts from 1 °C and from 3 % of what a part is warmer than the air. On four KiCad demos (118 lines) nothing is told, and the nearest is at 0.67 of what counts.
- `Pace` runs the board for up to 6 s of its own time, but no more than 60,000 steps in each of its three parts. It goes by steps and never by the
  clock of the computer, or two equal versions could differ.
- Parts that only get warmer with the board around them are one line from the fourth on. A part that makes other heat has its own.
- The old version stays worked out while one goes on editing. If both together took more than 20 s, the window waits to be asked.
- Against calculations by hand (tests): half the load halves current and heat, a feedback resistor sets 3.85 V instead of 3.34 V, 220 µF
  through 22 ohms start 2.2 times later (within 3 %), a 555 blinks 55 % faster with 4.7 k instead of 10 k (within 2 %). On KiCad's demo
  pic_programmer, R16 from 62 k to 56 k takes 1.11 V from VPP, and by hand 185.8 µA through 6 k are 1.115 V.
- Equal versions of pic_programmer, RoyalBlue54L-Feather, StickHub, tinytapeout-demo and vme-wren tell nothing. Both versions
  together take 4, 7, 17, 10 and 80 s.
- Limits: what is wrong in a model is wrong on both sides; no programs run; what swings slower than about once in 2 s isn't
  counted; eyes and edges use the usual drivers. Tracks of USB 2 half as wide changed its eye by less than 1 mV, and that tells nothing,
  as `ecad eye` says the same. A schematic alone does nothing.

**Merging** (`crates/merge`, `ecad merge`, "Put both together")
- Parts of a library are merged by the same code, see [team-library](team-library.md).
- By the tree of the file: a part, track or value is known by its id or name. What one side changed is taken over. Where both
  changed the same, one wins and that is told (`Clash`). A name given twice by two people is told (`twice`).
- The window looks for the state that both started from: the kept one or commit of which theirs has changed the least.
- `ecad merge --git` writes `.gitattributes` and a merge driver into the settings of that copy. Git does not take drivers from the
  repository itself, so each person runs it once.
- The same command writes the rule for `NAME.remarks`, which needs no driver: [remarks](remarks.md).
- Schematics: pages are matched by their place beside the first one (`by_place`).

**Checked** by the tests of both crates, `crates/app/tests/app/differs.rs`, a real git merge, and vme-wren merged with itself changed on two
sides (17 s).

**Not done:** differences in 3D; undo of a merged schematic in the window (yours alone is among the earlier versions); footprints and symbols in libraries are merged but not compared.
