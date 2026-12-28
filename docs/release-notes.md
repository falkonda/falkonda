**This is an early test version**, for Windows and Linux. Look through every design before you order or print it.

Circuit boards and the parts around them are in one window now: draw a schematic, let Falkonda place and route the board, and get a case that fits it. Change one, and the other follows.

## Get it

- **Windows 10 or 11:** start `Falkonda-Setup.exe`. Windows warns, because the file is not signed yet: click "More info", then "Run anyway".
- **Linux, 64 bit:** unpack `falkonda-linux.tar.xz` and double-click "Install Falkonda" in it.

An older version finds this one by itself.

## New since 0.4.0

- **Strength and heat of parts:** does it hold, how far does it bend, how hot does it get. An estimate, in colours on the part.
- **Symbols for parts** drawn by hand, and a public collection of parts.
- Capacitors stand at the supply pin they belong to, and names at their own part.
- Falkonda warns before an update while the autorouter works.

## Known mistakes

- Some rounds still fail where many edges meet; Falkonda says so then. A ball cut by a rod that just touches its pole, within about 0.0001 mm, can come out empty or whole without a warning. Measure a part that has to fit.
- It was tried on real Windows only by automatic tests, not on many different computers yet.
- Pictures on the graphics card need an NVIDIA card from 2018 or later. Without one the processor does it.
- macOS has never been tried.

Something is wrong? [Tell us](https://github.com/falkonda/falkonda/issues/new) what you did and what happened.
