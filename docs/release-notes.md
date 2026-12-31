**This is an early test version**, for Windows and Linux. Look through every design before you order or print it.

Circuit boards and the parts around them are in one window now: draw a schematic, let Falkonda place and route the board, and get a case that fits it. Change one, and the other follows.

## Get it

- **Windows 10 or 11:** start `Falkonda-Setup.exe`. Windows warns, because the file is not signed yet: click "More info", then "Run anyway".
- **Linux, 64 bit:** unpack `falkonda-linux.tar.xz` and double-click "Install Falkonda" in it.

An older version finds this one by itself.

## New since 0.6.0

- **Sheet metal:** fold up sides, hems and steps, look at the flat sheet, and save it for the laser with every bend line.
- **3D printing without another program:** Falkonda finds the best side, puts supports in, warns about what would fail, and writes the file for the printer or sends it there.
- **Start from what you have:** DXF and SVG drawings, a picture to draw over or trace, and STL, OBJ, 3MF or PLY files that become real solids.
- **Boards that bend:** draw a flexible part, click where it folds, and see the board folded in 3D.
- **Several boards in one product:** plug them together, find swapped pins and missing grounds, and see all of them in 3D.
- **The right screw for every hole:** press `F` in an assembly, and one click fills them all.
- **Surfaces:** make them from lines and faces, close openings, give them a thickness, or cut a part with them.
- **More for sketches:** text, patterns, move and copy, chamfer, extend, split, exact copies of curves at a distance, and curves from a formula.
- **More for parts:** ribs, thin walls, rounds that change their size, chamfers by an angle, and faces that can be deleted or replaced, also in files from other programs.
- **Is the supply of each chip quiet enough?** Falkonda shows it at every frequency, and which capacitor helps.
- **Printed names on boards** are chosen by themselves, so that full boards stay readable. You can choose for each part.
- **"The fast card" draws at once** when you choose it, without a restart, and stays chosen after Falkonda is closed. Choosing it used to reset all settings at the next start.
- Large files are saved once while they open, and the window no longer waits for a slow disk.
- Copper areas keep the whole distance at round corners. Some were 0.0001 mm too close, and the design check reported it.

## Known mistakes

- **Nobody has printed a part, folded a sheet or ordered a flexible board with this version yet.** Begin with something small, and watch the first print.
- Printers from Bambu Lab need Bambu Studio for the last step.
- On very large boards with many pairs, a connection can stay open although the autorouter counts it as made. Where areas have rules of their own, a track at the border of one can be too close. The design check finds both: run it before you order.
- Chinese names in some STEP files from SolidWorks show as wrong letters.
- Some rounds still fail where many edges meet; Falkonda says so then. A ball cut by a rod that just touches its pole, within about 0.0001 mm, can come out empty or whole without a warning. Measure a part that has to fit.
- It was tried on real Windows only by automatic tests, not on many different computers yet.
- Pictures on the graphics card need an NVIDIA card from 2018 or later. Without one the processor does it.
- macOS has never been tried.

Something is wrong? [Tell us](https://github.com/falkonda/falkonda/issues/new) what you did and what happened.
