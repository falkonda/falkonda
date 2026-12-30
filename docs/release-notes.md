**This is an early test version**, for Windows and Linux. Look through every design before you order or print it.

Circuit boards and the parts around them are in one window now: draw a schematic, let Falkonda place and route the board, and get a case that fits it. Change one, and the other follows.

## Get it

- **Windows 10 or 11:** start `Falkonda-Setup.exe`. Windows warns, because the file is not signed yet: click "More info", then "Run anyway".
- **Linux, 64 bit:** unpack `falkonda-linux.tar.xz` and double-click "Install Falkonda" in it.

An older version finds this one by itself.

## New since 0.4.0

- **Click a part and the list on the left goes to it**, also in long lists. In an assembly a second click opens a closed group.
- **Project** (`P`): brings edges, faces and other sketches into a sketch and follows them. `Shift P` puts a sketch onto a face, as lines, engraved or raised.
- **Ready looks** for pictures and videos, sorted by product. Components keep their own colours.
- **More for product videos:** your own lamps, logos, parts that move, and music.
- **Strength and heat of parts:** does it hold, how far does it bend, how hot does it get. An estimate, in colours on the part.
- **A fault in background work no longer closes Falkonda.**
- **Boards:** lay tracks along a line you draw, try the first switch-on before you build it, run programs for the RP2040, draw your own symbols.
- Capacitors stand at the supply pin they belong to, and names at their own part.
- Fusion 360 and SolidWorks files are read with several cores at once.
- Falkonda warns before an update while the autorouter works.

## Known mistakes

- Some rounds still fail where many edges meet; Falkonda says so then. A ball cut by a rod that just touches its pole, within about 0.0001 mm, can come out empty or whole without a warning. Measure a part that has to fit.
- It was tried on real Windows only by automatic tests, not on many different computers yet.
- Pictures on the graphics card need an NVIDIA card from 2018 or later. Without one the processor does it.
- macOS has never been tried.

Something is wrong? [Tell us](https://github.com/falkonda/falkonda/issues/new) what you did and what happened.
