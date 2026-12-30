**This is an early test version**, for Windows and Linux. Look through every design before you order or print it.

Circuit boards and the parts around them are in one window now: draw a schematic, let Falkonda place and route the board, and get a case that fits it. Change one, and the other follows.

## Get it

- **Windows 10 or 11:** start `Falkonda-Setup.exe`. Windows warns, because the file is not signed yet: click "More info", then "Run anyway".
- **Linux, 64 bit:** unpack `falkonda-linux.tar.xz` and double-click "Install Falkonda" in it.

An older version finds this one by itself.

## New since 0.5.0

- **Large STEP files open in seconds.** The first parts show while the rest is still read, and all cores help.
- **SolidWorks and Fusion 360 files come in far better:** whole assemblies with their joints, and most steps can still be changed.
- **Standard parts:** click a hole, and the screw that fits goes in with its nut. Also bearings, pins, inserts and profiles.
- **Free curves:** splines, ellipses and conics in sketches, and springs and pipes in space.
- **Materials and colours:** 50 materials and your own, real finishes, and a colour for each face. A picture shows exactly what you set.
- Click a body or component in the list on the left, and the view goes to it.
- Parts of some STEP assemblies, also from SolidWorks, lay scattered. They stand in their place now.
- **Boards, finished layouts again:** lay out one channel, and the equal ones follow. Blocks keep their layout for the next project.
- **Compare two versions** of a board or schematic, bring single changes back, and put the work of two people together.
- **The circuit in plots,** before there is a board: voltages over time and at each frequency.
- **Draw your own footprints**, line parts up, find and replace names, and change all parts in one table.
- Sizes and notes on boards, rows of vias, and areas that stay free.
- The autorouter is quicker on large boards, and takes laser vias where a board is too full without them.

## Known mistakes

- Some rounds still fail where many edges meet; Falkonda says so then. A ball cut by a rod that just touches its pole, within about 0.0001 mm, can come out empty or whole without a warning. Measure a part that has to fit.
- It was tried on real Windows only by automatic tests, not on many different computers yet.
- Pictures on the graphics card need an NVIDIA card from 2018 or later. Without one the processor does it.
- macOS has never been tried.

Something is wrong? [Tell us](https://github.com/falkonda/falkonda/issues/new) what you did and what happened.
