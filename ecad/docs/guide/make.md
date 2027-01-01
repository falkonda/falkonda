# Files for the factory

You order two things: the empty board from a board house, and the parts, or the board with its parts already on it.
Falkonda makes the files for both.

## Make the files

1. Press `Ctrl M`, or click **Make** at the top and then **Fabrication files (Gerber)**.
2. Falkonda looks at the board first. If something is open or wrong, it says so and shows you where. Repair it, then
   come back.
3. Click **Make the files**, then **Show the folder**.

## Who can make it

The page lists some factories under **Who can make it**. Falkonda measures the copper and the holes of your board and
compares them with what each factory says on its own page:

| It says | That means |
| --- | --- |
| can make it | everything is within its limits, without extra cost for small sizes |
| costs more | it makes it, but something on your board makes it dearer |
| outside its limits | something is finer or larger than its page allows. Ask before you order there |
| not known | its page says nothing about boards with so many layers |

1. Click a factory to see the reasons, each with the size that would cost nothing extra.
2. Click **Show** beside a reason to see the places on the board.
3. To keep to a factory from the start, take its limits as [rules of your board](routing-rules.md). Then the check and
   the autorouter hold them too.

The limits were read on the day that stands below the list, and factories change them. Look at the factory's page
before you order.

As a command: `ecad factory board.kicad_pcb`, or `ecad factory board.kicad_pcb JLCPCB` for one of them.

## What makes it dear

This comes with the version after 0.8.0.

Small things make a board much dearer: one thin hole, a few parts on the back, the same resistor under two names.

![A list of what makes the weather station dear, with three resistors lit on the board and a button to change them](../pictures/cost-check.webp)

1. Open the board, click **Make** at the top and then **Cost check**.
2. Choose your factory above the list. What costs most stands first.
3. Click a line. The board shows where it is, and the text says why it costs and what to do.
4. Where there is a button **Change it if it does no harm**, click it. Falkonda makes the change on a copy, runs all checks and the
   simulation again, and keeps it only if nothing got worse. If something is in the way, it stands below and lights up on the board.
   `Ctrl Z` takes a change back.

| It says | What it means |
| --- | --- |
| usual | made without extra cost |
| one step up | the factory makes it, for more money |
| special | smaller than its page allows, so ask first |

- **Values:** only resistors whose exact value doesn't matter are offered, such as those beside a light or those that hold a pin high. Take
  the tick away from parts that have to stay. What the part itself costs is not counted, so look at its order number.
- **Amounts** are shown only where a factory has them on a public page, with the day they were read. They change. Tick
  **Prices of my own factory** and type in yours; they stay for all boards and count more.
- **Fewer layers:** this is a guess from the connections and signals. Try it on a copy before you believe it.

As a command: `ecad cost board.kicad_pcb`. `--change all --write` does everything that does no harm, in the schematic too.
`--change holes -o cheaper.kicad_pcb` makes one change in a copy, and `--price side=40` is a price of your own.

## Several boards on one sheet

Small boards are often made as a **panel**: many of them on one sheet, which is broken apart at the end. Machines that
put parts on need this for boards that are too small to hold.

1. Click **Make** at the top, then **Panelize**.
2. Falkonda chooses how many boards fit well and what holds them together, shows the sheet, and says why. Change the
   numbers with **−** and **+**. **Choose the best again** goes back.
3. **Grooves** (V-cut) are straight lines along which the sheet breaks. They need a rectangular board with nothing close
   to its edge. **Bridges** are small pieces with a row of holes, for any other shape.
4. Keep **Strips for the machine that puts parts on** if a factory places the parts. They have three marks for its camera
   and four holes to hold the sheet.
5. **Uncut** cuts nothing. Lines are printed around the boards, and you saw along them. For the board house it is one
   board then.
6. Click **Make the files**. They are in the folder `fabrication-panel` beside your board, apart from those of the
   single board. Send only one of the two.

### Different boards on it

Click **Add another board…**, and it lies on the same sheet. If your board belongs to a product, one click adds all of
its boards. Each has a line with its number, a button that turns it, and one that takes it off. Falkonda packs them
close together: as many of each as fit on a small sheet, or one of each.

- All boards of a sheet get the same layers, thickness and colours. What a board loses by that is said beside the sheet.
- Grooves go from edge to edge of the sheet, so they work only if none would go through a board. Bridges always work.
- Most board houses charge extra for each design on a sheet. With **Uncut** some count it as one: ask them.
- What you chose lies beside the board in `my-board.ecad_panel`, and is there the next time.

When you order, say that you bring the panel yourself, and how many designs are in it. In the lists of parts, `3-R7` is
R7 on the third board. What is printed on the boards stays `R7`.

As a command: `ecad panel board.kicad_pcb fabrication-panel`. With `--across 3 --down 2`, `--score`, `--tabs` or `--uncut`, and
`--no-rails` you choose yourself. `--with other.kicad_pcb --count 2` puts two of another board on it.

## The files

They are in the folder `fabrication` beside your board:

| File | What it is for |
| --- | --- |
| `…-gerber.zip` | the board itself: copper, holes, print. The board house needs only this one |
| `…-parts.csv` | the parts list: what to buy, and how many |
| `…-all-pos.csv` | where each part sits, for a factory that puts them on |
| `…-drawing.pdf` | sizes, layers, holes and notes on one page, and where each part goes on the next |
| `…-ipc2581.zip` | the whole board with its parts in one file. Send it instead of the others if a factory asks for IPC-2581 |
| `…-odb.tgz` | the same, for a factory that asks for ODB++ |
| `…-drill-map.pdf` | all holes on paper |
| `….d356` | test points: which places have to be connected |

As a command: `ecad fab board.kicad_pcb fabrication`.

## The drawing

Open `…-drawing.pdf` before you order. It is made by itself from your board:

- **Page 1, for the board house:** the outline with its size, where the mounting holes are, what each layer is made of,
  how many holes of each size, and notes on what is special about the board.
- **The pages after it, for assembly:** each part in its place with its name, one page for each side. A dot marks pin 1,
  a bar the first pad of diodes and capacitors that must not be turned round. Parts that are not fitted are
  crossed out.

Name, company, revision and date come from the title block of the board.

As a command: `ecad drawing board.kicad_pcb board.pdf`.

### Change the drawings

Click **Make** at the top and then **Fabrication drawings**. All sheets are there already, and you
only add what is missing or move what is in the way:

- **Move and take off.** Drag anything on the paper. The arrow keys move it by 1 mm, with `Shift` by 10. `Delete` takes
  it off, and the eye beside its name in the list brings it back.
- **Size:** click two corners, holes or pads, then where the line goes. Below or above them it is measured across, beside
  them upright, and else straight. **Diameter** needs a hole or a round edge, **Angle** three places. At the right you say
  how far it may be off, or write a text around the number: `2 × <>`.
- **Note:** click what it is about, then where it goes, and type.
- **Detail:** drag a box around a part of the board, and it is drawn larger beside it, with a letter that says where it is.
- **More views and tables:** they are at the right. The board, its parts, the board from its edge with how tall it is, a single
  layer, all parts, or the pins of a plug.
- **New sheet** begins an empty one, for example for whoever makes the case.

**Everything follows the board.** Sizes and arrows hold on to a hole, a pad or a corner, not to a place on the paper. Move
the plug, and its size says the new distance. If the part is gone, the page tells you, and so does the page with
the files for the board house.

Your changes lie beside the board in a small file, `my-board.ecad_drawing`. Give it along with the board. Where you
changed nothing, the drawings stay as the program makes them.

As commands:

```sh
ecad drawing board.kicad_pcb                                    # what is on each sheet
ecad drawing board.kicad_pcb add size "edge left bottom" H1 --level --tolerance 0.1
ecad drawing board.kicad_pcb add note "M3 screw" --to H1
ecad drawing board.kicad_pcb add sheet For the case
ecad drawing board.kicad_pcb add view side --sheet "For the case"
```

## One file for everything

Large factories often ask for IPC-2581 or ODB++: one file with the copper, the holes, what each layer is made
of, all nets and all parts, so nothing has to be put together from many files. Falkonda makes both together with the
others, as `…-ipc2581.zip` and `…-odb.tgz`. Send one of them, or the files above, but never two kinds, so that nobody
has to ask which one counts. If the factory takes either, choose IPC-2581, which belongs to no company.

If parts of the board bend, take IPC-2581: it says which layers go on through each part, where the bends are and what
the stiffeners are made of. ODB++ as we write it has one stack of layers for the whole board.

As commands: `ecad ipc2581 board.kicad_pcb board.xml` and `ecad odb board.kicad_pcb board.tgz`.

## Solder it by hand

This comes with the version after 0.8.0.

**Interactive BOM** makes one page for the browser that lies open beside the soldering iron. It shows where each part goes,
which way round, and what is done already.

1. Open the board, click **Make** at the top and then **Interactive BOM**. The file `NAME soldering.html` lies beside your
   board and opens in your browser. It needs no network, so you can also send it to somebody.
2. Click a line, such as *14 × 100 nF*. All of its places light up on the board.
3. Put the parts on and tick them: the first box is for placed, the second for soldered. **Done, next** ticks the line and goes on
   to the next one.

- **Which way round:** pin 1, or the cathode or plus of a part with two legs, is red and has its sign on it. Where the design
  doesn't name its pins, the page says that it only goes by what is usual. Look at the part and its data sheet then.
- **The order** makes it easy: first what needs hot air because pads lie below the part, then fine legs, then low parts, and
  at the end what goes through the board.
- **Do not fit** are places that stay empty. They stand at the end of the list, crossed out on the board. If the design has
  variants, choose yours at the top.
- **Find** takes a value, a name such as `R12`, or a net. A click on a pad shows everything it is joined to.
- Your ticks stay in this browser. **Save a copy** makes a file with the ticks inside, for another
  computer. If you make the page again after a change, the ticks stay too. A part that has another value now says
  **Look again**.
- **Several boards of the same kind:** the arrows at the top give each its own ticks.
- On a phone, open the file in a browser. The file preview of an iPhone does not run the page.

| Key | What it does |
| --- | --- |
| `↓` `↑` | the next line, the one before |
| `P` `S` | placed, soldered |
| `N` | the next part that is open |
| `F` `R` `0` | front or back, turn the board, see all of it |
| `/` | find |

As a command: `ecad build board.kicad_pcb`. `--variant NAME` makes the page for one variant only.

## Copper spread evenly

Where a layer has little copper, two things go wrong. In the bath that makes copper thicker, lonely tracks grow more than
they should. And a board with much copper on one side and little on the other bends in the oven. Dots of copper that touch
nothing help against both, and they cost nothing.

1. Finish the tracks and the copper areas first. Then open **Make** and take **Copper balancing**.
2. The list says how much of each layer is copper. 40 to 60 % is best, and a full ground is fine. Layers that need more are
   ticked already, with what the dots bring.
3. Click a layer to see it: the stronger the colour, the more copper is around that place. White is where dots will be.
4. The button at the bottom right adds them. Undo takes them back, and so does **Take them away**, also later.

- Dots keep away from tracks and pads, three times as far as a line is wide from fast lines, 10 mm from antennas, and out of the gap
  between circuits that are isolated from each other.
- Ask your board house first if you order many boards. Some add dots of their own and want to know if you did. Set their
  numbers under **Numbers as my board house wants them**.
- In boards of KiCad 11 the dots are areas: they go around whatever you change later. In older files each dot
  is drawn and stays where it is, so add them last, and after a change **Renew the dots**.

```text
$ ecad balance my-board.kicad_pcb
  Front        8 % copper, which is little
  Back        77 % copper, which is a lot
Front: 2091 squares of 1 mm, 0.5 mm apart, bring it from 8 to about 34 %
```

`--write` adds them. `--layers`, `--goal`, `--size` and `--apart` choose for yourself.

## Holes drilled back

A via goes through the whole board. If a signal comes from the front and leaves on the third layer, the rest of the hole hangs
on it like a dead end. Fast signals come back from that end as an echo. The board house can take it away with a second,
slightly wider drill from outside. That makes the board 5 to 10 % dearer, so do it only where it helps.

1. Finish the tracks first. Then open **Make** and take **Backdrilling**.
2. Look at the speeds in the list and set those that yours have. A board does not say them: PCI Express runs at
   5 Gbit/s as well as at 32.
3. The picture shows which holes are worth it, and where a drill has no room. The list says why. Below about 8 Gbit/s the answer is nearly
   always that no hole needs it.
4. The button at the bottom right drills them. Undo takes it back, and so does **Leave all holes whole**, also later.

- Each signal is worked out with and without the end. If it gets no better, the hole stays as it is.
- Both lines of a pair are drilled or neither, as they have to stay alike.
- To choose nets yourself, select them on the board before you open the page.
- The files for the board house then have one more drill file for each depth. Ask it for its numbers first, and set them under
  **Numbers as my board house wants them**.
- Files from before KiCad 10 don't know such holes, so the board becomes a file of KiCad 10.

```text
$ ecad backdrill my-board.kicad_pcb --speed 16
4 holes drilled from B.Cu to In3.Cu, 0.4 mm wide
/PCIE_TX0_N: at 16.0 Gbit/s it stands 0.48 mm
  15,21  1.42 mm beyond In2.Cu: 0.50 mm at most after drilling to In3.Cu
```

`--write` does it, `--none --write` takes it back.

## Places for test probes

A factory can test each finished board with needles: they touch its nets and measure whether all is soldered and nothing is
shorted. A net that no needle can touch stays untested. It pays for larger numbers of boards.

1. Finish the tracks first. Then open **Make** and take **Test points**.
2. Choose who tests. **A frame of needles** touches all nets at once, in seconds, but it is made and paid for this one
   board. **Flying needles** touch a few at a time. That takes minutes for each board and needs no frame.
3. Look at the picture and the list: how many nets are reached, and why not the others.
4. The button at the bottom right adds new spots: bare copper where nothing can be touched yet, with a short track or a
   via if one is needed. Undo takes them back.
5. **Save the list** writes all needles with their places into `my-board-probes.csv`, for whoever builds the frame.

- A frame mostly touches the back. **The front** and **Both** are there too, but a frame for both sides costs more.
- Lines with an impedance and fast pairs get no new spots, as those would harm the signal.
- To leave out nets, select them on the board before you open the page.
- Test houses differ. Ask yours for its smallest spot and its distances, and set them under **Distances as my test house wants them**.
- For a frame, plan two holes of 3 mm without copper in opposite corners. The page tells you if they are missing.

```text
$ ecad probes my-board.kicad_pcb
Needles reach 353 of 371 nets, 95 %
  360 needles: 213 on pins, 147 on new spots
```

`--write` adds the spots, `--list probes.csv` writes the list, and `--flying` is for needles that fly.

## Before you order

1. Run the check (`F7`) until nothing is left that you cannot explain.
2. Look at the board in 3D (`Alt 3`). Do the connectors point outwards? Does it fit its case?
3. Compare the footprints of the main chips with their data sheets.
4. Compare the order numbers in the parts list with what you mean to buy. The list goes by the board: after a
   change in the schematic press `F8` to bring it over. The program tells you if you forget.
5. Print the board in its true size (`Ctrl P`) and lay the real parts on the paper.

## Order it

1. Open the website of a board house and upload the file that ends in `-gerber.zip`.
2. Look at its preview: is the outline right, are all holes there, is the print readable?
3. Compare the size and the number of layers with what Falkonda shows on the right when nothing is selected.
4. Leave the rest as it is offered for a first board: 1.6 mm thick, any colour. If your layers show another thickness,
   choose that one.
5. For a board with its parts on it, also upload the parts list and the positions. Look at each part in the preview:
   factories count turns differently, so chips, diodes and plugs may have to be turned there.

Order few of a new board. The first one nearly always teaches something.

## For the case

Whoever draws the case needs the board as a body, with everything that stands on it.

1. Open the board, click **Make** at the top and then **Export STEP**.
2. The file lies next to your board and has its name. Falkonda names the parts whose height it had to guess: look
   those up in their data sheets before you make a lid that is only just high enough.
3. Open it in SolidWorks, Fusion, FreeCAD or any other mechanical program. Each part has its name from the board,
   such as `U1`, and can be hidden by itself.

Zero is the middle of the board, half way through it, or the drill and place origin if the board has one. After a
change, do it again: Falkonda writes over its own file, and never over one from another program.

As a command: `ecad step board.kicad_pcb board.step`. `--no-parts` gives the bare board, `--vias` also the holes of vias.

## To show it to somebody

A **3D PDF** shows the board to people who have no program for boards. They can turn it, come closer and hide parts.

1. Open the board, click **Make** at the top and then **Export 3D PDF**. The file `NAME 3D.pdf` lies next to your
   board.
2. It has to be opened in Adobe Acrobat Reader on a computer, and the picture clicked. If Acrobat asks, allow 3D
   content for the file. Browsers, phones and other readers show a still picture of the board.
3. At the left of Acrobat is the list of parts, with their names from the board, and five ready views.

As a command: `ecad pdf3d board.kicad_pcb board.pdf`. `--no-parts` gives the bare board, `--fold 50` a flexible board half
folded.

## Write sizes on the board

`Shift S` measures and leaves the size on the board, with arrows:

- Click two places, then where the line goes. Above or below them it says how far they are apart sideways, beside them
  how far up and down, and otherwise the straight way.
- Click a circle or a hole for its radius.
- `Enter` writes the size of the whole board, and where its screw holes are.

**Leader** (under **Make**) points at a place and says something about it. Both go on the layer for
drawings, which is not printed. Another layer, the units and the digits are at the right when you select one, and KiCad
can change them too. As a command: `ecad measure my-board.kicad_pcb`.

Sizes follow the board. When you drag a part, the sizes that begin or end on it go along and show the new number while
you drag, so you can put a plug exactly 12 mm from the edge. Give the board another shape, and its sizes say the new
ones. The commands `ecad move`, `line-up`, `place` and `shape` take them along too.

## Print

`Ctrl P` prints, or makes a PDF. As a command: `ecad print my-board.kicad_sch out.pdf`. Boards are printed in their
true size. Names and values can be searched and copied in the PDF, also on boards.
