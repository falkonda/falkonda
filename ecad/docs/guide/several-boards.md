# Several boards in one product

A robot has a main board, a sensor and two motor drivers. Each of them is a project of its own, and each can be right by
itself while the product still doesn't work: the sensor has its pins in another order, or nobody gave it a ground.
Falkonda looks at all of them together.

## Join them

1. Open one of the boards. Click **Check** at the top, then **Multi-board assembly**.
2. Under **Add the other boards** are the projects beside this one. Click one, or take **Choose a file…**
3. Plugs that clearly belong together are joined at once. Pairs that only seem to are listed with a button to join them.
4. For the others, click a plug on its board, then the plug it goes to. Falkonda chooses whether one sits in the other or
   a cable joins them. Click the line between them to change that, the length of the cable, or which pins it joins.

Every change is saved at once in a small file above your boards that ends in `.ecad_product`. **Undo** or Ctrl Z takes it
back. Your boards are never changed from here.

## Begin a new board from a plug

Click a plug that is still free and choose **Begin a new board…**. Give it a name and click **Begin the board**. Falkonda
makes a project beside the others and joins it at once:

- Its schematic has the plug that fits: a socket for pins, the other half for a small plug between boards, or the same plug
  again with a cable. Every pin has the net it has on the first board, with TX and RX swapped.
- On its board the plugs lie exactly where they meet the other ones, and are locked there. Other plugs of the first board
  that the new one sits on too have a tick.
- **Fitting** makes it as large as the first board, with the same screw holes, if the plugs reach over most of it, or else just
  as large as they need. **Same size** and **Small** decide that yourself.

What you should look at is said when it is done, such as a header that has to be soldered to the other side.

## What is checked

| | Example |
| --- | --- |
| Supplies | +5V of one board on GND or on 3.3 V of the other, a board that nothing feeds, two regulators on one line |
| Ground | two boards that talk and have none in common |
| Signals | SDA on SCL, TX on TX, two outputs on one line, 5 V into a chip that runs from 3.3 V |
| I2C | no resistor to the supply on any board, or too many of them together |
| Plugs | pins that don't lie alike, two headers that would swap their rows, a header that also goes in the wrong way round |
| Cables | wires or contacts that are too thin for what flows |

Each finding says what to do. Where the cable can put it right, **Cross the wires** does it. **Show in** and the name of
a board opens that board at the place, and **This is fine** puts away what you want to be so.

Falkonda goes by the names of the nets and the kinds of the pins. What nobody has named it can't judge: name the nets at
your plugs, and it finds more. How much a contact carries is a usual value for its kind. Look in the data sheet of the
maker before a cable carries as much as it can.

## One cable for several boards

Click a cable, or its line at the right. Below the boards you see it with each wire in its colour.

- **Branch from** one of its plugs leads it to one more board. Each pin goes where the net has the same name; a supply, its
  ground and a bus such as SDA and SCL go to both. Where one wire goes to two boards, a splice joins them at the branch.
- **Tie together with** another cable makes one bundle of both, such as from two plugs of a main board that part on
  their way. Every cable keeps its length. **Tie all together** takes all that go the same way.
- At the right are the lengths, such as `Main.J3 to A`: from each plug to the branch A and from there on. A piece that several
  cables share makes all of them longer.
- Click the colour beside a pin to choose another one. By itself ground is black, a supply red, and no two signals look alike.
- **Save its drawing** writes a PDF for whoever makes the cable: its plugs with every pin, all lengths, how thick each
  piece is, the wires with colour, copper and the length to cut, the splices, which wires to twist, and what to order.

Falkonda also tells if the pin that feeds several cables carries less than all of them take together.

## Cables for a workshop

This comes with the version after 0.8.1.

**Save everything** below **Cables for the workshop** writes one folder next to the product, for whoever makes the cables:

| File | What it is |
| --- | --- |
| `cables.pdf` | each cable with its plugs as you see them from the side of the wires: the colour in every place, all lengths, twists, shields, and what each wire carries |
| `cables.csv` | every wire: from, to, colour, copper, length, how long to cut it, what it is twisted with |
| `cable-parts.csv` | housings, contacts, seals, splices, sleeves and metres of each wire |
| `cable-board-A4.pdf`, `cable-board-A3.pdf` | a board to lay each cable on, in its real size over several pages |
| `cable-tests.csv` | what to measure once it is made, for a cable tester or a multimeter |
| `cables.yml` | the same cables for [WireViz](https://github.com/wireviz/WireViz) |

Print the board in 1:1, without "fit to page". Two lines on each page are 100 mm long: measure them first. Then lay the pages
over each other until the crosses meet.

Click a cable to change what is in there:

- **Shield** puts a braid around the cable and says at which end it goes to the ground.
- Click the colour of a wire to twist it with another one. Pairs such as CANH and CANL are twisted by themselves. A twisted wire
  is cut longer, as its way is longer.
- **How warm the cables get**: how warm it is around them, and how warm their copper may get. The size of each wire goes by that,
  by its current, and by how much gets lost over its length. Without other words it is 50 °C around and 70 °C in the copper.
- **What to order for its plugs** has the numbers that are known. Click one to type your own, also for seals.

The current of a wire goes by published tables for single wires in air and for wires in bundles. They are named beside it. A
closed case without air, or wires coiled up, get warmer than that.

**Take cables from a file…** is the other way: a table of wires (.csv), or a file of WireViz. Each plug in it has the name
of its board, such as `Main.J3`. So you can change the table in a spreadsheet and take it back.

You have only such a file, and no boards? The command draws it all the same:

```sh
ecad harness cable.yml                        # plugs, wires, and what to order
ecad harness cable.csv make workshop          # all files from above
ecad harness cable.yml board board.pdf --paper A3
```

## Look at it in 3D

Choose **In 3D** at the top of the page. All boards stand there as they will in the case: those that are plugged together
lie over each other as far apart as their plugs hold them, and cables go from plug to plug.

- Drag to turn the view, scroll to come closer. Hold Shift or the right button to shift it.
- Click a board, then drag it to put it elsewhere. At the right you can set its height, turn it, or turn it over.
  **Find its place again** undoes all that.
- Parts of one board that are in the way of another board are told at the right, also while you look at the plugs.
- For boards that are plugged together, click their connection to see the distance **Between the boards**. Without 3D models it
  is the usual one for such plugs. Look it up in their data sheets and set it there.
- **Save as STEP** writes all of it into one file for whoever draws the case.

## Do all boards fit into one case?

This comes with the version after 0.8.0.

Below the plugs, choose **Check them in their case**, then the case as a STEP file. If you checked one of the boards in its
case before, that file is offered.

- Each board finds its place by its screw holes, and boards in each other go together. Click a board, then drag it if it belongs elsewhere.
  **It is not in this case** leaves one out.
- The list says what does not fit: openings that are off, parts and boards in the way of each other, and cables that are too short or have to
  bend too hard. A click goes there, and the button below a cable that is too short makes it long enough.
- **How warm it gets** is worked out for all boards together: they warm each other through the air, the walls and their plugs, and one may feed
  another. A board that gets warmer than boards stand is named.

How high plugs hold two boards apart is usual for their kind, not read in their data sheets. Try it with the real parts before you order many.

## Make everything

**Make all files** writes one folder for the whole product: the files for the factory of each board, `parts.csv` with the
parts of all boards in one list, `cables.csv` with each wire of each cable, and `cable-parts.csv` with the housings,
contacts and wire to order. `cables.pdf` has the drawing of every cable. The other files for a workshop are there, too.

## As a command

```sh
ecad product robot.ecad_product new main/main.kicad_pro eye/eye.kicad_pro
ecad product robot.ecad_product                       # what is joined, and what is wrong
ecad product robot.ecad_product join main.J3 eye.J1 --cable 300
ecad product robot.ecad_product fix                   # cross wires where that helps
ecad product robot.ecad_product pins main.J3          # what each pin meets, and what to order
ecad product robot.ecad_product branch main.J3 foot.J1     # the same cable goes to a second board
ecad product robot.ecad_product bundle main.J3 main.J4     # two cables become one that branches
ecad product robot.ecad_product way main.J3 A 150          # millimetres from a plug to the branch A
ecad product robot.ecad_product colour main.J3 2 OG        # orange
ecad product robot.ecad_product drawing cables.pdf         # for whoever makes them
ecad product robot.ecad_product shield main.J3 here        # a braid, on the ground at this plug
ecad product robot.ecad_product twist main.J3 3+4
ecad product robot.ecad_product warmth 60 90               # °C around the cables, and the most in their copper
ecad product robot.ecad_product plug main.J3 --housing PHR-4 --seal 7158-3030-50
ecad product robot.ecad_product take cables.csv            # the table, changed in a spreadsheet
ecad harness robot.ecad_product make workshop              # everything for the cables alone
ecad product robot.ecad_product begin hat main.J1 main.J2   # a new board that sits on both
ecad product robot.ecad_product together              # where each board stands, and what is in the way
ecad product robot.ecad_product gap main.J5 11        # millimetres between two boards that are plugged together
ecad product robot.ecad_product put eye 40,0,12 --turn 90
ecad product robot.ecad_product step robot.step       # all of it for the case
ecad case robot.ecad_product case.step                # do all boards fit into it, and how warm they get
ecad case robot.ecad_product case.step --board eye --move 0,0,2 --keep
ecad product robot.ecad_product make factory
```

It ends with an error as long as something is wrong, so it can stand in a check that runs by itself.
