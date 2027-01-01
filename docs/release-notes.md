**This is an early test version**, for Windows and Linux. Look through every design before you order or print it.

Circuit boards and the parts around them are in one window now: draw a schematic, let Falkonda place and route the board, and get a case that fits it. Change one, and the other follows.

## Get it

- **Windows 10 or 11:** start `Falkonda-Setup.exe`. Windows warns, because the file is not signed yet: click "More info", then "Run anyway".
- **Linux, 64 bit:** unpack `falkonda-linux.tar.xz` and double-click "Install Falkonda" in it.

An older version finds this one by itself.

## New since 0.8.0

- **Shared part libraries of a team open on Windows.** In 0.8.0 they ended in "Access is denied". On Linux they always worked.

## New in 0.8.0

- **The whole product runs before it exists:** the real program on the board turns its motors, and the parts of the assembly move, push each other and fall. Press "Simulate" in an assembly.
- **Milling:** press "Mill it" beside a part. Falkonda proposes tools and steps, writes the G-code, and shows in a simulation what would go wrong.
- **Every tool in its place, with the name designers know:** Fillet, Box, Press pull, Concentric. The search still finds the everyday words, such as "round".
- **Files of SolidWorks and Fusion 360:** more steps that can be changed, among them rounds, springs, ribs and thin walls. Names, colours and materials come along, and domes come out right.
- **A tutorial for 3D parts:** how to build anything, and each tool with a short film on the website.
- **3D parts, circuit boards or both:** the setup asks what you want to see. The other half is one click away later. An update changes nothing.
- **More for parts:** offset and split faces, curves where two things meet, bridges between curves, lines in space for pipes, and a size of its own for each direction.
- **Drawings for the workshop:** tables of holes and bends, a list of changes, inches, and your own frames.
- **More processors run their real program:** ESP32, ESP32-S2, S3, C3 and H2, STM32F4 and nRF52. Lamps and displays of the running board light up in 3D.
- **What could go wrong with a board:** sparks from hands, parts that stand up in the oven, what ages first, what happens when a part breaks, lost voltage in colours, and noise on the supply cable.
- **The board in its case:** does every plug meet its opening, is a part in the way, and how warm does it get?
- **More for boards:** curved tracks, teardrops, drawings that can be changed, remarks and a review, several different boards on one sheet, cables that branch, and a PDF that turns in 3D.
- **Power supplies:** type "12 V battery, 5 V at 3 A, quiet", and finished ones stand side by side to choose from, with a finished layout.
- **The autorouter** needs about half as many vias where there is room, and lays laser vias in the pads of very small chips. Buses move with their chip.
- **PADS, DipTrace and CADSTAR** designs open: boards, schematics and libraries.
- **One part library for a team**, in a folder or a git repository. More than 9,000 footprints in the built-in library are our own now.
- **Faster:** large sketches, springs, lofts and assemblies with many holes. After a change to a board the simulation works out only what is different.
- **A full disk no longer costs work:** a command that saves a board used to empty the old file first. Now the old one stays until the new one is complete.
- **Old computers:** the window opens on graphics cards that only know OpenGL 3.3, and sooner than before.
- "Report a problem" stands in the settings under About. It fills in the version and your system, and sends nothing by itself.
- The opening of a case for a round power plug was 0.6 mm too high. Make such a case anew before you print it.

## Known mistakes

- **Nobody has printed a part, folded a sheet or ordered a flexible board with this version yet.** Begin with something small, and watch the first print.
- **No real machine has run the G-code for milling yet.** Let the machine run it in the air first, and stay beside it with a hand on the stop.
- "Simulate" knows one friction for all parts, and motors only on a circuit board. Many parts that tumble at once run slower than in reality.
- Printers from Bambu Lab need Bambu Studio for the last step.
- On very large boards with many pairs, a connection can stay open although the autorouter counts it as made. Where areas have rules of their own, a track at the border of one can be too close. The design check finds both: run it before you order.
- Chinese names in some STEP files from SolidWorks show as wrong letters.
- How many steps of a SolidWorks or Fusion 360 file can be changed depends a little on the speed of the computer. The shape is always compared with the one in the file.
- Some rounds still fail where many edges meet; Falkonda says so then. A ball cut by a rod that just touches its pole, within about 0.0001 mm, can come out empty or whole without a warning. Measure a part that has to fit.
- It was tried on real Windows only by automatic tests, not on many different computers yet.
- A board saved as a 3D PDF was read back by programs, but nobody has opened one in Adobe Acrobat Reader yet.
- Pictures on the graphics card need an NVIDIA card from 2018 or later. Without one the processor does it.
- There is no download for Macs yet, and nobody has tried it on one. You can [build it yourself](https://github.com/falkonda/falkonda/blob/main/docs/guide/install.md#mac).

Something is wrong? [Tell us](https://github.com/falkonda/falkonda/issues/new/choose) what you did and what happened.
