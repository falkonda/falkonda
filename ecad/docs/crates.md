# The crates

Falkonda is a workspace of small crates, all named `ecad-*` and all in Rust. Each part of the engine
stands alone, so the window and the `ecad` command use the same code. How they fit together is in
[port-architecture](notes/port-architecture.md).

| Crate | What it does |
| --- | --- |
| `sexpr` | Reads and writes KiCad files without losing anything |
| `geom` | Points, arcs and outlines in whole nanometres |
| `board` | The board data model |
| `save` | Writes files so that the power can go off at any point |
| `harm` | Damages files in many ways and looks whether a reader falls over; not part of the app |
| `edit` | Undo and other things that all editors share |
| `schematic` | Schematic pages and their editing, the sheet hierarchy, and nets under KiCad's names |
| `rules` | Net classes and design rules, and what they mean for actual items |
| `text` | KiCad's stroke font |
| `scene`, `render` | Turns boards and schematic pages into shapes and draws them, on the graphics card or on the processor |
| `say`, `say-macro` | The words of the window in every language, with numbers and plurals, and the tool that finds words written straight into the code |
| `app` | The desktop window: look around boards and schematics, search them, change and save them, lay tracks, and go from one to the other |
| `poly` | Joins, cuts and grows polygons, with the same points as KiCad |
| `shape` | The outlines of everything on a board, the distances between them, the board's edge and courtyards |
| `compute` | How much of the computer heavy work may use |
| `connect` | What touches what, the nets that copper takes from pads and zones, and connections that are still missing |
| `fill` | Pours the copper of zones, with the same points as KiCad |
| `teardrop` | Copper that widens the ends of tracks towards pads, vias and wider tracks, in the same places and shapes as KiCad, switched on and off for all or for some |
| `drc` | Finds what breaks the design rules of a board, with KiCad's words and numbers |
| `isolation` | Finds what carries the mains and which parts isolate, how far apart that has to be by IEC 60664-1, keeps new boards to it, and says where a board has less |
| `route` | Lays and drags tracks, vias and differential pairs that go around others or push them aside, like KiCad's router; with sharp or round corners; moved parts take their tracks along, and all pads of a chip are led out at once |
| `tune` | Makes tracks of a whole board as long as its rules and its fast pairs need, with calm shapes where there is room |
| `autoroute` | Routes whole boards by itself: plans all nets at once, settles their fights, pulls the tracks tight, and says what could not be connected and where |
| `roles` | What the parts and nets of a board are for, and which parts belong together |
| `keys` | What keys are called on the computer in use: `Cmd Z` on a Mac |
| `congest` | A quick estimate of how well the parts can be connected where they stand, for placement |
| `arrange` | Finds good places for the parts: searches many layouts at once and gives the best few, with a reason for each part. New boards get an outline, connectors at its edge and holes in its corners. Circuits that repeat are laid out alike, also without a repeated sheet, radio parts go under their metal shield, and knobs and connectors stand in rows. The names of the parts go where they can be read. Can route the best few to see which one really is the best |
| `repeat` | Finds circuits that are on a board several times, by their sheets or their wiring, and lays them out like the finished one: parts, tracks, vias, areas and names |
| `outline` | The shape of a board: rectangle, round corners, circle, ring or L with typed sizes, found again on any board, or an outline with holes from a DXF drawing of the case |
| `mend` | Repairs mistakes on a board: works each repair out on a copy, checks everything again, and only offers what works. In the list of mistakes and as `ecad repair` |
| `renew` | Finds, fetches and checks new versions of the program, puts them in place, and goes back to the one before |
| `earlier` | Keeps what a board or schematic was before it is saved over, and goes back to it: in the window and as `ecad earlier` |
| `diff` | What is different between two boards or schematics, in words, also against a commit of git |
| `behaviour` | What two versions of a board do differently: both are powered up and run, and voltages, currents, start, lights, heat, limits, noise and fast signals are compared. It knows how much the calculation itself is off, and tells nothing below that |
| `debug` | Lets gdb, VS Code and others join the programs on a running board, as they join a real one with a probe. Also stops the board at a voltage, an edge, a line or a function, tells the line that ran, and goes on to the next line |
| `merge` | Puts what two people changed in the same file into one, by parts and tracks, and says where they disagree |
| `remarks` | What people say about places of a design, and the list of a review, in a file that git can merge |
| `guide` | What a design still needs and why: open points as tips, short [lessons](../crates/guide/lessons/en), and courses that build a real board |
| `fab` | Files for making the board: Gerbers, drill files and part positions |
| `solid` | Reads the 3D models of parts, STEP and VRML, as triangles with colours |
| `script` | Scripts that read and change boards and schematics, in [PartScript](https://github.com/falkonda/PartScript). The guides for [boards](../crates/script/GUIDE.md) and [schematics](../crates/script/SHEET_GUIDE.md) are also for language models. In the app, F9 opens a panel to write and run them |
| `casing` | True bodies of parts, drawn from the dimensions in their data sheets |
| `datasheet` | Reads pins and package sizes out of data sheets (PDF), each in two ways, and makes the part |
| `flex` | Boards that bend: flexible parts, bends and stiffeners, what would break, and how the board is folded |
| `space` | The board as a body in space, folded if it bends, where the models of its parts stand, and what is in the way |
| `step` | Writes the board with its parts as a STEP file |
| `u3d` | The board with its parts as a 3D PDF that can be turned in Adobe Acrobat Reader |
| `starter` | Writes the first program for a board from its schematic, in Rust, Arduino, MicroPython and for Zephyr, with the right pins and addresses |
| `hand` | A page for the browser for whoever solders the board by hand: where each part goes, which way round, and what is done |
| `art` | Pictures, drawings, labels and codes on a board: as print, as copper, as bare copper, or in the colours that the board itself has |
| `switches` | Puts the switches of a keyboard, each with its diode, where its layout says |
| `mill` | A board from a small milling machine: gaps around the copper, holes, and the board cut out, as G-code |
| `pinout` | A picture of a board with a label at each pin of its plugs |
| `stencil` | Stencils for solder paste, to print in 3D or to cut out of foil |
| `specctra` | Boards for other autorouters (DSN), and their tracks back (SES) |
| `show` | A design as one page for any browser, to look at, search and follow |
| `paper` | Writes scenes as PDF and SVG, with lines that stay lines |
| `drawing` | Drawings of a board for the board house and for assembly, as a PDF, with what a person changes on them |
| `exchange` | The whole board in one file for a factory: IPC-2581 and ODB++ |
| `even` | Lines parts up and spreads them evenly. The router takes their tracks along |
| `tell` | What a person tells us about the program: the ready-filled form on GitHub, with everything private taken out |
| `count` | Usage numbers of those who switch them on: counted on the computer, one short message for each day. The server that adds them up is `counter/` of the repository |
| `team` | Parts that several people share through a folder or git: history, approvals, changes put together, what is newer |
| `table` | The parts of a schematic as a table, to change many at once, and as CSV |
| `replace` | Finds words in a schematic and on a board, puts others there, and tells which nets that would join |
| `pins` | Chooses the pins of a processor so that its tracks get short, changes the schematic, and writes the pins for the program |
| `swap` | Swaps gates, lines of a buffer, resistors in one case and pins of an FPGA that do the same, so that tracks get short, and tells the schematic |
| `pattern` | Spreads equal parts evenly, such as the LEDs of a lamp or buttons: rings, grid, row, along the edge; says how even that is, and how even the light on a wall |
| `lamp` | Boards full of lights: places for plug and drivers, and tracks as true arcs and straight lines that keep the supply out from between the lights |
| `metal` | Boards on a sheet of aluminium: their material, the rules that keep copper, vias and legs off the metal, and a check |
| `panel` | Several boards on one sheet, the same or different ones: grooves or bridges, strips, marks and holes for the machine |
| `probes` | Where needles touch a finished board to test it, how many nets they reach, and new spots for the rest |
| `jig` | A frame to print that tests boards: plate, lid, wiring list, and the program of its Pico, which judges by what `bench` expects |
| `balance` | How evenly the copper lies on each layer, and dots of copper where it is missing |
| `backdrill` | Which plated holes have ends that harm fast signals, and drilling those away from outside |
| `thrift` | What makes a board and its assembly dearer than they need to be, and changes that are proven to do no harm |
| `product` | Several boards as one product: plugs, cables, and what is wrong between the boards |
| `mate` | A new board from the plugs of another one: the plugs that fit, with the same nets, where they meet |
| `together` | Boards of one product in space: where each stands, what is in the way, and the cables |
| `render3d` | Draws the board in 3D on the graphics card, with shadows; says what the pointer meets |
| `blocks` | Turns parts of a schematic into a block with pins, uses blocks again, and keeps them for other projects in KiCad's own form, with their finished layout. Has ready blocks with calculated values: a USB-C input, and supplies with two or three answers side by side, which it also lays out; tells whether switched supplies stay calm, and which parts calm them. Draws whole schematics from a list of what a board shall do |
| `library` | All symbols and footprints of the KiCad libraries in one small file inside the program, a search that understands order numbers and typing mistakes, and the libraries of a project |
| `package` | Footprints from the dimensions of a package and symbols from a pasted table of pins, as datasheets give them |
| `parts` | The parts of the user: takes over downloaded zips and KiCad files, new and old, and keeps symbol, footprint and 3D model together |
| `shops` | What a design needs, who has it and for how much: reads the lists of shops (CSV and Excel), asks Farnell and TME with the user's own free key, knows what is at home, and writes a list to order by |
| `draft` | Changes symbols and footprints by hand: pins, pads, shapes and texts, with undo, and says what would not work. What it doesn't understand in a file stays as it is |
| `collection` | Parts that many people add to, as in falkonda/parts: checks them for mistakes, shows their pins as a table, makes the pack that Falkonda reads, and gets an own part ready for it |
| `instead` | Parts that can stand in for another one, on paper: with the same pins, with other pins on the same land, or in another package, with what is worse about them and what makers name themselves |
| `trade` | Puts another part in the place of one that can't be had: judges it by what the board gives it, powers the board up with it, and changes schematic, board and tracks |
| `spice` | SPICE netlists and model libraries, read as ngspice reads them |
| `simulate` | the circuit of a schematic with the models of its parts: as a SPICE netlist, or simulated, with signals such as `P(U1)` and measurements |
| `bench` | Powers up a whole board in simulation, without setup: voltages, currents, losses and warmth, and what gets lost in the copper. Parts get models by their values and names, and it tells which are guesses and what is left out. Then it plugs the board in: how high the supply jumps, in which order all come up, and how far they fall when all chips take their most at once. For each chip it knows the impedance of its supply over frequency, what it should be, why it is too high and which capacitor repairs that. It also works out what switching converters send back into the supply cable, and the smallest filter against it. In the app, F10 draws the warmth on the board and each supply over time. It tries what people do wrong at the plugs, and which small circuit saves the board. It can also run on and on while buttons are pressed, knobs turned and pins switched, with lights, logic chips, timers, amplifiers, relays, drivers of motors and lines, motors, steppers, fans and servos that turn, optocouplers and analog sensors at work, and with an ATmega328P, STM32F103, STM32F4, nRF52, RP2040 or ESP32-C6 that runs its real program, in Python too on the last three, and speaks to the displays and sensors: in the app with F11, where LEDs glow on the board, its buttons and knobs are used where they are, and a click on a track shows its voltage over time |
| `measured` | What oscilloscopes and logic analysers save (CSV of many makers, sigrok, VCD, WAV): reads it, lines it up in time with a simulation, says what differs and why, and reads buses out as text |
| `copper` | How currents spread over the real copper of a net, through tracks, vias and areas, and what they lose; how large a coil it is over its ground, and how areas ring. It also has the memory that lets a simulation work out only what changed |
| `enclosure` | A board, or all boards of a product, in its real case from a STEP file: where it stands, whether plugs, buttons, lamps and screens meet their openings, what is in the way, fingers and mains, antennas in metal, whether cables have room, and how warm it gets inside |
| `heat` | How warm each place of a board and each part gets, with all copper layers, vias and the air around it, and a picture of it |
| `sim` | Circuit simulation: the state at rest, sweeps, small signals and behaviour over time |
| `chips` | What chips around a processor do, from their data sheets: displays (dots, letters and colour), lamps with a chip, sensors, memories, clocks, converters, meters, port expanders |
| `air` | What a simulated board reaches by Wi-Fi: a router that every program finds, addresses, names, time, a way out if it is allowed, a phone that joins the network of a board. Over Bluetooth a phone that reads, writes and listens, and a sensor that a program finds |
| `player` | Plays the sound of a running board through the computer |
| `mcu` | Processors that run their real program cycle by cycle: the ATmega328P and its smaller relatives, the STM32F103, the STM32F4, the nRF52, the RP2040, and the ESP32, ESP32-S2, S3, C3, C6 and H2 |
| `advice` | Tips about signals, power and noise, for a board and for a track that is being drawn, the right widths, and why each part, track and via is as it is |
| `intent` | What each net carries, and what that asks of its tracks: impedance, speed, current |
| `stackup` | Which copper layers a board needs, why, what each is for, and how makers build them |
| `standard` | Footprints that follow from standards (screw holes, fiducials, net ties, test points, pin headers, resistors, capacitors (also tantalum and electrolytic, and with wires), inductors, fuses, LEDs, diodes, DIP, SO, SOT, TO-220, TO-247, QFP, QFN, DFN, SON), in place of KiCad's |
| `classes` | Finds the fast signals of a board, works out width and gap of their tracks on each layer and which are equally long, and writes net classes, tuning profiles and rules |
| `signal` | Impedance, delay, crosstalk, current and voltage drop of copper, with a field solver |
| `wave` | Lines, holes and parts as a network at each frequency: scattering (Touchstone files too), loss, crosstalk between lines, and the eye at the end |
| `ibis` | Signal models of chip makers (.ibs files): reads them, and lets a pin drive a line or listen as its tables say |
| `fields` | Electromagnetic fields in space, followed through time, for antennas |
| `winding` | Coils and flat transformers made of tracks: from words to copper, what they do, and their footprints. `ecad coil`, in the app *Coil designer* |
| `antenna` | Antennas made of the copper of a board, and what a network analyzer would see of them |
| `vna` | A network analyzer for boards that are not built yet, and the small parts that match an antenna or tune an NFC coil. In the app with F12: click an antenna or two pads |
| `ways` | How far a current goes from pad to pad through all copper of a net |
| `quality` | How good the tracks of a board are for its currents and signals, measured alike for people and programs |
| `returns` | Where the current of a fast signal comes back in the copper below, which gaps it has to go round, and what helps |
| `pairs` | Where along its way one line of a pair falls behind, teeth that put it right there, and what the glass in the board adds |
| `solder` | Which small parts would stand up or sit askew in the oven, because one pad warms up slower or has more paste, and how fast the oven may be. `ecad solder` and in the list of mistakes. An estimate, never a promise |
| `noise` | What a board sends out by accident: which signal or regulator, by which cable, and how that stands to the FCC and CE limits. An estimate, never a pass |
| `channel` | Fast signals of a finished board as such networks: what each receiver sees, whether that is enough, why, and what would make it better |
| `import` | What designs of other programs become: one model, one writer and a report of what differs, for all formats |
| `altium` | Reads designs of Altium Designer: boards, schematics and whole projects |
| `eagle` | Reads designs and libraries of Eagle, today's XML and the old binary files |
| `easyeda` | Reads designs and libraries of EasyEDA, Standard and Pro |
| `cadence` | Reads boards and footprints of Allegro and OrCAD's board program, from version 16 on, and schematics and symbols of OrCAD Capture |
| `pads` | Reads boards, schematics and libraries of PADS, as text and as PADS saves them |
| `gerber` | Reads Gerber files, drill files, IPC-D-356 and ODB++, makes a board of them, and compares them with each other or with a board |
| `diptrace` | Reads boards, schematics and libraries of DipTrace |
| `cadstar` | Reads boards, schematics and libraries of CADSTAR |
| `pcad` | Reads boards, schematics and libraries of P-CAD, as text |
| `ltspice` | Reads schematics and symbols of LTspice, with all that its simulation needs |
| `sprint` | Reads boards and library parts of Sprint-Layout 6, with its planes as they are |
| `geda` | Reads boards, schematics, symbols and footprints of gEDA and Lepton EDA |
| `formats` | Knows the files of other programs and turns them into projects |
| `migrate` | Brings over whole folders of other programs: every design becomes a project, every library one of the user's own |
| `link` | Lets an AI program on this computer work on the design that is open in a window: the protocol (MCP), the bridge that `ecad serve` is, and the door that a person opens. Knows nothing about boards |
| `cli` | The `ecad` command |
| `compare` | Compares our drawings, nets, design rules, connections, copper, teardrops and what the design check finds with those of the real KiCad |
