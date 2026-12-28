**This is an early test version**, for Windows and Linux. Look through every design before you order or print it.

Circuit boards and the parts around them are in one window now: draw a schematic, let Falkonda place and route the board, and get a case that fits it. Change one, and the other follows.

## Get it

- **Windows 10 or 11:** start `Falkonda-Setup.exe`. Windows warns, because the file is not signed yet: click "More info", then "Run anyway".
- **Linux, 64 bit:** unpack `falkonda-linux.tar.xz` and double-click "Install Falkonda" in it.

If you have 0.2.9 or 0.3.0, it finds this one by itself.

## New since 0.3.0

- **Assemblies:** put parts and circuit boards together with joints, move them, and see what bumps into what.
- **Workshop drawings** of parts and assemblies, with sizes and tolerances, as PDF or DXF.
- **Product videos** with several scenes, words and moving cameras, in the window or from a script, and more surfaces to choose from.
- **A repaired 3D kernel:** all rounds and corners we know of that came out with a slightly wrong volume are right now.
- **Rules of a board** set by hand: widths, gaps, vias and net classes.
- **Parts to buy:** prices, stock and order lists.
- The first page opens at once, however many projects you have.
- **Smaller boards**, also with parts on both sides, offered beside the others.
- A clear sign at the top when a new version is ready, from the next update on.
- The simulation tells which parts run beyond their limits, and how far voltages can be off.

## Known mistakes

- Some rounds still fail where many edges meet; Falkonda says so then. A ball cut by a rod that just touches its pole, within about 0.0001 mm, can come out empty or whole without a warning. Measure a part that has to fit.
- It was tried on real Windows only by automatic tests, not on many different computers yet.
- Pictures on the graphics card need an NVIDIA card from 2018 or later. Without one the processor does it.
- macOS has never been tried.

Something is wrong? [Tell us](https://github.com/falkonda/falkonda/issues/new) what you did and what happened.
