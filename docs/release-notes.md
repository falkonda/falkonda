**This is an early test version**, for Windows and Linux. Look through every design before you order or print it.

Circuit boards and the parts around them are in one window now: draw a schematic, let Falkonda place and route the board, and get a case that fits it. Change one, and the other follows.

## Get it

- **Windows 10 or 11:** start `Falkonda-Setup.exe`. Windows warns, because the file is not signed yet: click "More info", then "Run anyway".
- **Linux, 64 bit:** unpack `falkonda-linux.tar.xz` and double-click "Install Falkonda" in it.

If you have the test version 0.2.9, it finds this one by itself.

## New since the test version 0.2.9

- Guides for every function, inside the program: press F1.
- A bar is full only when the work is done, also while Falkonda searches for a better board.
- Parts that carry weak signals keep further away from coils.
- A chip beside a regulator runs from it if the voltage fits.
- Large boards: the autorouter finds room for the last connections.

## Known mistakes

- At some rounds and corners of 3D parts the volume comes out wrong by about 0.1 % without a warning, and some rounds fail where many edges meet. Measure a part that has to fit. A newer kernel that repairs this is being tested.
- It was tried on real Windows only by automatic tests, not on many different computers yet.
- Pictures on the graphics card need an NVIDIA card from 2018 or later. Without one the processor does it.
- macOS has never been tried.

Something is wrong? [Tell us](https://github.com/falkonda/falkonda/issues/new) what you did and what happened.
