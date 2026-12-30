**This is an early test version**, for Windows and Linux. Look through every design before you order or print it.

Circuit boards and the parts around them are in one window now: draw a schematic, let Falkonda place and route the board, and get a case that fits it. Change one, and the other follows.

## Get it

- **Windows 10 or 11:** start `Falkonda-Setup.exe`. Windows warns, because the file is not signed yet: click "More info", then "Run anyway".
- **Linux, 64 bit:** unpack `falkonda-linux.tar.xz` and double-click "Install Falkonda" in it.

An older version finds this one by itself.

## New since 0.4.0

- **Click a part and the list on the left goes to it**, in long lists too. In an assembly a second click opens a closed group.
- **A fault in background work no longer closes Falkonda.**
- **Project** (`P`) brings edges and faces into a sketch and follows them. `Shift P` puts a sketch onto a face.
- **Ready looks** for pictures, sorted by product. Components keep their own colours.
- **More for product videos:** your own lamps, logos, parts that move, and music.
- **Strength and heat of parts:** does it hold, how far does it bend, how hot does it get. An estimate, in colours on the part.
- **Boards:** lay tracks along a line you draw, try the first switch-on before you build it, run programs for the RP2040, draw your own symbols.
- Two pin headers for one module, such as an ESP32 board, stay as far apart as the module needs.
- **An AI on your computer can work on a board while you watch**, if you let it in: the star at the top right of a board. Falkonda needs none.
- Capacitors stand at the supply pin they belong to, and names at their own part.
- Fusion 360 and SolidWorks files are read with several cores at once.
- Falkonda warns before an update while the autorouter works.

## Known mistakes

- Some rounds still fail where many edges meet; Falkonda says so then. A ball cut by a rod that just touches its pole, within about 0.0001 mm, can come out empty or whole without a warning. Measure a part that has to fit.
- It was tried on real Windows only by automatic tests, not on many different computers yet.
- Pictures on the graphics card need an NVIDIA card from 2018 or later. Without one the processor does it.
- macOS has never been tried.

Something is wrong? [Tell us](https://github.com/falkonda/falkonda/issues/new) what you did and what happened.
