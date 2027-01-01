# Every tool, and what it is for

All tools of Falkonda on one page, in the order in which you find them under **All tools** at the top of the window. Look here when you know what you want and not what it
is called.

![A tool is found by saying what it should do](../pictures/find-anything.webp)

**Three ways to every tool:** press `Ctrl K` and say it in your own words, click **All tools**, or click a part with the right button. A grey tool says what it needs
first. What says *After 0.8.1* comes with the version after that one. Before 0.8.0 some had [other names](keys.md#new-names).

## Draw and place

What you put on the page or on the board. In the schematic a part is a symbol, on the board it is its footprint. How to use them: [Draw a circuit](schematics.md), [Place and route](place-and-route.md).

| Tool | Key | What it is for |
| --- | --- | --- |
| **Place part** | `A` | Search for LED, USB or anything else, and click where it goes |
| **Application circuit** | `Shift A` | What a chip needs around it: its capacitors and resistors, with their wires |
| **Place power symbol** | `P` | Ground, 3V3 and other supplies |
| **Power connector** |  | For each supply that nothing feeds yet |
| **Power supply designer** |  | Say what goes in and what comes out, and choose among finished supplies. |
| **Text** | `T` | A title, or what somebody has to know |
| **Auto-place parts** | `Shift M` | Finds the best place for each one, or for the selected ones. Lays no tracks |
| **Auto-place and autoroute** | `Shift F8` | Places the parts, lays the tracks and checks the board, all in one go |
| **Update board from schematic** | `F8` | Brings over what changed. New parts wait beside the board |
| **Board outline** | `O` | Its shape and size, typed, drawn or taken from a drawing of the case |
| **Compare layouts** | `Alt F8` | Makes smaller, cheaper and cooler boards and shows them side by side |
| **Rigid-flex** |  | Rigid boards joined by film that bends, or a board that is film all over |
| **Line** | `D` | On any layer: print, edge or copper |
| **Arc** | `Shift D` | Through three points |
| **Rectangle** | `S` | From one corner to the other |
| **Circle** | `C` | From its middle to its edge |
| **Polygon** | `G` | A filled shape with as many corners as you like |
| **Text on the board** | `T` | Its name, a version, what a plug is for |
| **Dimension** | `Shift S` | Sizes with arrows, for whoever makes the board or its case. Also all at once |
| **Leader** |  | A note with an arrow: what somebody has to know about one place |
| **Keepout area** | `Shift O` | No tracks, vias or copper there. Around antennas, or below something high |
| **Keepout from drawings** |  | Lines and shapes that are drawn or selected become areas without copper. *After 0.8.1* |
| **Slot** |  | A long hole through the board, for a tab, a strap or air between voltages. *After 0.8.1* |
| **Insert 3D model** |  | A screw, a heat sink or a display that belongs to no part. *After 0.8.1* |
| **Coil designer** |  | Coils, NFC antennas, charging pads and flat transformers made of tracks. *After 0.8.1* |
| **Image or logo** |  | A picture or a drawing as print, as shining copper or in all colours of the board. *After 0.8.1* |
| **Label in a box** |  | Words in a filled box, as beside plugs and buttons. *After 0.8.1* |
| **QR code or barcode** |  | A link or a serial number that a phone reads from the board. *After 0.8.1* |
| **Keyboard layout** |  | Switches and their diodes go where a file of keyboard-layout-editor, VIA or QMK says. *After 0.8.1* |

## Change

For what is there already. Select it first, then a right click offers all that fits it. How to use them: [Bigger schematics](bigger-schematics.md), [Shape, size and fixed places](board-shape.md), [Rings, keyboards and logos](patterns.md).

| Tool | Key | What it is for |
| --- | --- | --- |
| **Select and move** | `Esc` | Click a thing, or pull a box around several |
| **Undo** | `Ctrl Z` | Takes back the last step |
| **Redo** | `Ctrl Shift Z` | Does again what was taken back |
| **Move** | `M` | It hangs on the pointer until you click |
| **Rotate** | `R` | A quarter turn, also while it moves |
| **Rotate back** | `Shift R` | A quarter turn back |
| **Flip to the other side** | `F` | From the front of the board to its back |
| **Mirror vertically** | `Shift F` | Its upper side goes down |
| **Delete** | `Del` | Takes away what is selected |
| **Edit name or text** | `E` | R1 becomes R5, or other words |
| **Edit value** | `V` | 10k becomes 4k7 |
| **Track width** |  | A track that carries more current has to be wider |
| **Change footprint** | `Shift P` | Another size or package of the same part |
| **Copy** | `Ctrl C` | Also into another design |
| **Cut** | `Ctrl X` | Takes it away, to paste it somewhere else |
| **Paste** | `Ctrl V` | What was copied, at the pointer |
| **Lock or unlock** | `Shift L` | Nothing moves it by accident |
| **Fix in place** | `Shift K` | The part stays here and all others go around it. Once more lets it go |
| **Drag tracks along** | `T` | They stay joined to a part when it moves. Once more leaves them behind |
| **Select all** | `Ctrl A` | All that can be seen |
| **Select net** | `N` | Everything that is joined to it |
| **Select similar** | `Ctrl Shift A` | The same value, width or kind, to change them at once |
| **Find and replace** | `Ctrl H` | Names, values and texts, all at once |
| **Symbol fields table** |  | All parts in one table, to change many values, footprints or fields at once |
| **Annotate** | `Shift N` | Numbers the parts: R? becomes R1, R2 and so on |
| **Renumber sheets** |  | Page 1, 2, 3 as in the list on the left, where you can drag them. *After 0.8.1* |
| **Tidy up page** | `Shift T` | Parts and wires in good order |
| **Autoplace fields** | `O` | Puts name and value beside the part, where they are easy to read |
| **Assign usual footprints** | `Shift U` | For all parts that have none yet |
| **Pin planner** |  | Better pins for the processor, so that tracks get short |
| **Pin and gate swap** |  | Gates and pins that do the same change places, so that tracks get short. |
| **Silkscreen names** |  | All names of parts, or without those of small ones where it is tight |
| **Align left** |  | Their left edges on one line |
| **Align in a column** |  | One below the other, by their middles |
| **Align right** |  | Their right edges on one line |
| **Align top** |  | Their upper edges on one line |
| **Align in a row** |  | Side by side, by their middles |
| **Align bottom** |  | Their lower edges on one line |
| **Distribute horizontally** |  | The same gaps from left to right. The first and the last one stay |
| **Distribute vertically** |  | The same gaps from top to bottom. The first and the last one stay |
| **Align to grid** |  | Each selected part goes to the next point of the grid. *After 0.8.1* |
| **Push aside** |  | Parts that lie in the way of the selected ones make room, with their tracks. *After 0.8.1* |
| **Pattern** |  | LEDs, buttons or sensors in rings, a grid, a row or along the edge, all equally far apart. *After 0.8.1* |
| **Circular or grid array** |  | LEDs in a ring, or parts in rows. *After 0.8.1* |

## Repeat and reuse

Do it well once, then never again. How to use them: [Bigger schematics](bigger-schematics.md#use-a-circuit-again), [Make your own parts](own-parts.md).

| Tool | Key | What it is for |
| --- | --- | --- |
| **Duplicate** | `Ctrl D` | One more of it, on the pointer |
| **Replicate layout** |  | Select a part of the finished circuit. Equal ones get the same layout |
| **Design blocks** | `Shift B` | A circuit to use again, such as a USB plug with all it needs |
| **Assembly variants** | `Shift V` | The same board with other parts on it |
| **Part from datasheet** |  | Reads pins and size from the PDF |
| **Symbol editor** |  | Draw or change one: of the chosen part, of one of yours, or a new one |
| **Footprint editor** |  | Its pads, holes and print, or a new one |
| **Import parts** |  | Files from a maker or a library site |
| **Part libraries** |  | What you added, packs from others, and sharing your own |
| **Team library** |  | The same parts for all of you, through a folder or git. Who changed what. |
| **Update from library** |  | What was changed in your team's library since you took a part from it. |
| **Share a part** |  | It goes into Falkonda's collection for everyone, once it was checked |

## Connect

Wires in the schematic, tracks and copper on the board. How to use them: [Place and route](place-and-route.md), [Lay tracks yourself](by-hand.md), [Set the routing rules](routing-rules.md).

| Tool | Key | What it is for |
| --- | --- | --- |
| **Wire** | `W` | Click on one pin, then on the other |
| **Net label** | `L` | Names a net. Wires with the same name belong together |
| **Label open pins** |  | Each open pin of the selected part gets a label with its name. *After 0.8.1* |
| **Bus** | `B` | One thick line for many wires |
| **No connect** | `X` | A pin that stays open on purpose |
| **Define differential pair** |  | Names two nets alike, NAME_P and NAME_N, so that they are routed side by side. *After 0.8.1* |
| **Net tie** |  | Grounds or other nets that have to meet, but only at one place. *After 0.8.1* |
| **Autoroute** | `Shift W` | Lays the tracks that are missing. Moves no part |
| **Autorouter settings** | `I` | Layers, order, nets to leave alone. Nothing has to be set |
| **Design rules** | `Shift I` | Track widths, gaps, vias, net classes, and who can make it |
| **Route track** | `W` | By hand: click on a pad and lead the track to the other one |
| **Route differential pair** | `Alt W` | By hand: two lines side by side, as USB needs them |
| **Copper zone** | `P` | Fills an area with copper, mostly for ground |
| **Sketch route** | `Q` | Draw one line from part to part. All tracks that connect them go along it |
| **Fanout** | `X` | Leads all pads of a chip out. For chips with rows of pads below them |
| **Export Specctra DSN** |  | For another autorouter, such as Freerouting. *After 0.8.1* |
| **Import Specctra session** |  | Puts the tracks of another autorouter on the board (`.ses`). *After 0.8.1* |
| **Via stitching** |  | A wall beside a fast track or at the board's edge, or all over an area |
| **Tune length** | `L` | For signals that have to arrive together |
| **Refill all zones** | `B` | After tracks or parts have moved |
| **Refill selected zones** |  | The others keep their copper. Quicker on large boards. |
| **Teardrops** |  | Tracks get wider at pads and vias, so they don't tear off there. |
| **Fillet tracks** |  | Makes the corners round: of the selected tracks, or of all. |
| **Remove track fillets** |  | Makes round corners sharp again: of the selected tracks, or of all. |
| **Square track ends** |  | For wide tracks that carry current or radio. Once more makes them round. *After 0.8.1* |
| **Open solder mask over tracks** |  | Bare copper that takes solder and carries more, or an antenna without anything over it. Once more closes it. *After 0.8.1* |

## Check

What a program can find before the factory does. How to use them: [Check and repair](check.md), [Fast signals and radio noise](signals.md), [Compare two versions](compare.md).

| Tool | Key | What it is for |
| --- | --- | --- |
| **Design rule check (DRC)** | `F7` | Distances, holes, connections and solder, with a way to put them right |
| **Fix errors** |  | All that the app can put right by itself |
| **Inspect: what is this, and why?** | `?` | For the part, track or place under the pointer |
| **Return current path** | `Shift F12` | Where the current of a signal flows back, and whether a gap is in its way. |
| **Differential pair check** | `Alt F7` | Where one line of a pair falls behind, and buttons that mend it. |
| **Signal integrity and EMC** | `Shift F7` | Do clocks ring, does fast data arrive, and how loud is it for FCC and CE |
| **Check in enclosure** | `Shift F5` | Do plugs meet their openings, is a part in the way, how warm does it get. |
| **Multi-board assembly** |  | Which plug goes to which board, the cables between them, and whether all fit into one case |
| **Comments** | `Shift F9` | Say something about a place. Others answer there, and tick it off. |
| **Design review** |  | The list to go through before the board is made: what no program can see. |
| **Compare versions** |  | What has changed against an earlier version or another file |

## Simulate

Try the board before it exists. How to use them: [Run your board](run.md), [Power and heat](power-and-heat.md), [What can go wrong](what-can-go-wrong.md).

| Tool | Key | What it is for |
| --- | --- | --- |
| **Live simulation** | `F11` | Switch the board on and try it out: buttons, lights, voltages |
| **SPICE simulation** | `Shift F11` | The circuit in plots: voltages and currents over time and frequency |
| **Compare with a measurement** |  | Lay the file of your oscilloscope over the simulation: what differs, and why. *After 0.8.1* |
| **Loop stability** |  | Whether a switched supply stays calm when its load jumps, and parts that calm it. *After 0.8.1* |
| **Assign SPICE model** |  | The file that the maker of a chip offers, for the selected part. *After 0.8.1* |
| **Power and thermal analysis** | `F10` | How warm it gets, and where voltage is lost |
| **Power cycling** | `Alt O` | Switched on, unplugged and plugged in again: what fails then, and the cure. *After 0.8.1* |
| **ESD and surge** | `Alt F11` | What a static spark or a coil that is switched off breaks, and the cure. |
| **Misuse analysis** |  | What survives a battery turned round or the wrong supply at each plug, and the circuit that saves it. *After 0.8.1* |
| **Measurement accuracy** | `Alt M` | How far off a measured weight, temperature or current is, and through what. *After 0.8.1* |
| **Conducted emissions** | `Alt F10` | Noise on the supply cable against CISPR and FCC, and the filter for it. |
| **Failure analysis** | `Alt F12` | Breaks each part once: what dies, and whether your test finds it. |
| **Lifetime** | `Alt A` | What ages, and when: relays, fans, batteries, lamps, memories. |
| **Battery life** | `Alt B` | How many days a battery lasts with your real program, and what empties it. *After 0.8.1* |
| **Solder joint fatigue** | `Alt J` | Which joints crack first from warmth, shaking and falls, and what helps. *After 0.8.1* |
| **Network analyzer** | `F12` | Measures antennas, coils and fast lines |

## Look

These change only what you see, never the design.

| Tool | Key | What it is for |
| --- | --- | --- |
| **3D view** | `Alt 3` | As it will look when it is made. Once more for the flat one |
| **Zoom to fit** | `Home` | All of it in the window |
| **Zoom to selection** | `Z` | Close to what is selected |
| **Zoom in** | `+` | Also with the wheel of the mouse |
| **Zoom out** | `-` | Also with the wheel of the mouse |
| **Flip board view** | `Shift F` | Look at its back as if you held it |
| **Rotate view** | `Alt R` | You see it a quarter further round. The board itself stays as it is. *After 0.8.1* |
| **Snap and grid** |  | How wide the grid is, and what the pointer goes to by itself. *After 0.8.1* |
| **Switch to schematic** | `Tab` | The other half of the project |
| **Trace signal** | `S` | Follow it through all sheets, from its source to its end |
| **Next unrouted connection** | `J` | What is not joined yet |
| **Ratsnest** | `K` | Hides or shows the thin lines from pad to pad that are not joined yet; in the schematic the lines between equal names (*after 0.8.1*) |
| **Show front layers** | `1` | Without the back |
| **Show back layers** | `2` | Without the front |
| **Show all copper layers** | `3` | Every copper layer and nothing else |
| **Show default layers** | `4` | As it was when it was opened |
| **Front as active layer** | `Page Up` | New tracks and lines go there |
| **Back as active layer** | `Page Down` | New tracks and lines go there |
| **Enter sheet** | `Enter` | What is inside of it |
| **Leave sheet** | `Alt Up` | To the one above, where this one is used |
| **Next sheet** | `Page Down` | By the page numbers |
| **Previous sheet** | `Page Up` | By the page numbers |
| **Hide or show panels** | `H` | The whole window for the design |

## Make

From the finished board to the parcel. How to use them: [Files for the factory](make.md), [Several boards on one sheet](panels.md), [Drawings, prints and 3D files](drawings.md), [Better for the factory](better-for-the-factory.md).

| Tool | Key | What it is for |
| --- | --- | --- |
| **Fabrication files (Gerber)** | `Ctrl M` | Copper, holes, mask and part places in one folder |
| **Cost check** |  | What makes the board dearer than it has to be, and ways to change that. *After 0.8.1* |
| **Bill of materials (BOM)** |  | Parts to buy: what they cost, who has them, and lists to order by |
| **Interactive BOM** |  | For soldering by hand: a page that shows where each part goes. *After 0.8.1* |
| **Fabrication drawings** |  | For the board house and assembly: sizes, holes, layers and parts on paper |
| **Print or export a PDF** | `Ctrl P` | The schematic, or layers of the board |
| **Panelize** |  | Several boards on one sheet, the same or different ones, to break apart later |
| **Copper balancing** |  | Dots where a layer has too little copper, so that the board stays flat. |
| **Backdrilling** |  | Finds holes whose unused ends harm fast signals, and has those drilled away. |
| **Test points** |  | Spots that needles can touch, and a frame to print that tests your boards. |
| **Generate code** |  | The first program for your processor: its pins, and a loop that tries each part. *After 0.8.1* |
| **Export STEP** |  | The board with all parts, for whoever draws its case |
| **Export 3D PDF** |  | For somebody without a program for boards: they turn it in Acrobat. |
| **Export 3D for Blender** |  | A glTF file, also for web pages: each part with its name. *After 0.8.1* |
| **Render picture** |  | The finished board from the front, the back and at an angle. *After 0.8.1* |
| **Pinout picture** |  | The board with a label at each pin of its plugs, or of the selected parts. *After 0.8.1* |
| **Solder paste stencil** |  | To print in 3D: a plate with the openings, and a wall that holds it on the board. *After 0.8.1* |
| **Share as web page** |  | For somebody without a program for boards: all sheets and the board in any browser. *After 0.8.1* |
| **Export board view** |  | For OpenBoardView: whoever repairs the board sees each pin and its net. *After 0.8.1* |
| **Etch at home** |  | The copper to print on film or for toner. *After 0.8.1* |
| **Mill at home** |  | For a small milling machine: gaps around the copper, holes and the outline. *After 0.8.1* |
| **Board bring-up** | `Shift F10` | Your real board is here: where to measure, and what is broken |

## File

Everything about files. Each save keeps what was there before.

| Tool | Key | What it is for |
| --- | --- | --- |
| **New project** | `Ctrl N` | An empty schematic and its board |
| **Open** | `Ctrl O` | A design of this app, KiCad, Altium, Eagle and others |
| **Save** | `Ctrl S` | What was there before is kept as an earlier version |
| **Start screen** |  | All designs you worked on, and the courses |
| **New window** | `Ctrl Shift N` | Two designs side by side |
| **Version history** |  | Go back to an earlier one. Each save keeps the one before |
| **Reload file** | `F5` | After another program has changed it |
| **Import folder** |  | All designs and libraries of another program in it at once |

## Help and settings

For the program itself, for scripts and for an AI: [Commands and scripts](commands.md), [Work with an AI](work-with-an-ai.md), [Keys and names](keys.md).

| Tool | Key | What it is for |
| --- | --- | --- |
| **Search** | `Ctrl K` | Any tool, part, net or layer, by the word you know for it |
| **Next step** | `F1` | What is still to do on the way to the finished board. Once more hides it |
| **Work with an AI** |  | It works on this design, and you watch |
| **Script console** | `F9` | What has to be done many times, in a few lines |
| **Read-only** | `Ctrl L` | You only look, so that nothing changes by accident. Once more allows changes |
| **Units** | `U` | Millimetres, mils or inches |
| **Colours** |  | Of the window and the design, light or dark |
| **Preferences** | `Ctrl ,` | Keys of the program you know, size, processor cores |
| **Keyboard shortcuts** |  | Your own keys and mouse buttons for any tool, and for your scripts. *After 0.8.1* |
| **Check for updates** |  | And what is new in it |
| **Report a problem** |  | For a mistake, an idea or a question: a form opens in the browser, and you press send. *After 0.8.1* |
| **About Falkonda** |  | Its version, and whose work is in it |
