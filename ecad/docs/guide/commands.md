# Commands and scripts

Everything the window does is also a command. So a computer without a screen can check each change of your design, and one line makes the files of twenty
boards. This page shows how, and then lists every command by its job.

![A script changes a board, and the window shows what it did](../pictures/run-a-script.webp)

## 1. Your first command

1. Open a terminal in the folder of your project. On Windows, type `cmd` into the address bar of the folder.
2. Write `ecad info my-board.kicad_pcb` and press `Enter`. It says what is on the board.
3. Write `ecad drc my-board.kicad_pcb`. It lists the mistakes, the same ones that `F7` finds.

```sh
ecad drc my-board.kicad_pcb
```

`ecad help` lists all commands with all that they take. Many take `--try`: it tells you what would happen and changes nothing.

Is the command not found? [Install the command](https://github.com/falkonda/falkonda/blob/main/ecad/docs/guide/install.md) first.

## 2. From a schematic to the factory in one line

```sh
ecad make my-board.kicad_sch
```

That places the parts, lays the tracks, checks everything and writes the files for the factory. To decide more yourself, take the steps one by one:

```sh
ecad erc my-board.kicad_sch          # is the circuit right?
ecad update my-board.kicad_sch my-board.kicad_pcb
ecad arrange my-board.kicad_pcb      # place the parts
ecad route my-board.kicad_pcb        # lay the tracks
ecad drc my-board.kicad_pcb          # is the board right?
ecad fab my-board.kicad_pcb factory  # Gerbers, drill files, parts and positions
```

**Watch it work:** `ecad show my-board.kicad_pcb` opens the window, which goes along with each change that a command makes.

## 3. Check each change by itself

Is your design in git? Then let a computer look at each change. `ecad erc` and `ecad drc` end with an error when something is wrong, which stops the check on GitHub,
GitLab or any other place. `--json` gives the list to another program.

```sh
ecad erc my-board.kicad_sch && ecad drc my-board.kicad_pcb --json > findings.json
```

`ecad review` does the same for your list of things to look at before a board is ordered: it fails while something is open.

## 4. Write a script

For what no command does, write a few lines. Scripts are written in [PartScript](https://github.com/falkonda/PartScript). They draw schematics and change boards.

1. Press `F9` in the window. It opens the page for scripts.
2. Write what you want done, or begin with an example there.
3. Run it. The window shows what it changed, and `Ctrl Z` takes it back.

Without a window:

```sh
ecad script my-board.kicad_sch my-script.kern --try
```

[blinker.kern](https://github.com/falkonda/falkonda/blob/main/ecad/examples/blinker.kern) draws a whole circuit. The full guides:
[boards](https://github.com/falkonda/falkonda/blob/main/ecad/crates/script/GUIDE.md) and
[schematics](https://github.com/falkonda/falkonda/blob/main/ecad/crates/script/SHEET_GUIDE.md).

## 5. Let a language model help

Falkonda needs none. If you want one to help, there are three ways:

- It works on the design that is open in the window, and you watch: [Work with an AI](work-with-an-ai.md).
- `ecad serve FILE` is a server (MCP) through which it works on a saved board or schematic without a window. If the file is open in a window that lets an AI in, it
  works there instead, so that nothing is written over.
- With a skill it uses the commands of this page by itself. `ecad skill --install` once, and Claude Code, Codex, Gemini CLI and Cursor on this computer know how.
  Start them again, then write what you want, such as "Make me a night light with a coin cell". For any other AI, give it what `ecad skill` prints.
  `ecad skill --remove` takes it away again.

Look through what it makes, as you would with your own work.

## Every command

Words in capitals are yours to fill in. What says *After 0.8.1* comes with the version after that one.

### Start, and other programs

| Command | What it does |
| --- | --- |
| `ecad new FOLDER/NAME` | a new project: an empty schematic, and an empty board beside it |
| `ecad new FOLDER/NAME --with "ESP32, battery, two buttons" --make` | a finished board from a list of what it shall do; without `--make` only the schematic. `ecad new --blocks` tells what there is. *After 0.8.1* |
| `ecad info PATH` | what is on a board |
| `ecad import FILE FOLDER` | a project out of a design from Altium, Eagle, EasyEDA, Allegro, OrCAD, PADS, DipTrace, CADSTAR or P-CAD, of Gerber files, or of a whole folder of them |
| `ecad convert FILE` | files of today from those of KiCad 5 and older |
| `ecad show FILE` | shows it in the window, which goes along with each change |
| `ecad speed BOARD` | how fast the window is on a board: opening, moving parts, filling, 3D. *After 0.8.1* |
| `ecad roundtrip PATH` | reads and writes files, and checks that nothing changes |
| `ecad upgrade` | gets the newest Falkonda; `--look` only says what is new, `--back` goes back to the version before |
| `ecad notices` | whose work is in Falkonda, and the licences |

### Schematic

| Command | What it does |
| --- | --- |
| `ecad place SCHEMATIC LIBRARY:NAME` | puts a part on the page |
| `ecad around SCHEMATIC U1` | what a chip needs around it, and why; `--add` draws it |
| `ecad join SCHEMATIC U1 U2` | which pins of two chips belong together, such as I2C or USB; `--add` connects them |
| `ecad pair SCHEMATIC PLUS MINUS NAME` | names two nets `NAME_P` and `NAME_N`, so that they are a differential pair. *After 0.8.1* |
| `ecad tie SCHEMATIC NET NET` | a net tie: nets, such as grounds, that meet at one place; `--wide`, `--through`. *After 0.8.1* |
| `ecad bus 'L[0..3]{+ -}'` | writes a short name of a bus out as KiCad reads it. *After 0.8.1* |
| `ecad label-pins SCHEMATIC U1` | each open pin of a part gets a label with its name. *After 0.8.1* |
| `ecad feed SCHEMATIC` | which supplies nothing feeds |
| `ecad block SCHEMATIC ready usb-c` | adds a finished block, such as a USB-C input or a supply; `make`, `keep` and `put` are for blocks of your own |
| `ecad block SCHEMATIC ready supply "12V to 5V 3A"` | works out power supplies and adds the best one; `--try` shows them side by side. |
| `ecad supply SCHEMATIC` | whether its switched supplies stay calm when the load jumps; `--calm` puts in better parts, `--curve` lists gain and phase. *After 0.8.1* |
| `ecad number SCHEMATIC` | gives a number to the parts that have none |
| `ecad sheets SCHEMATIC` | the pages of a design; `in-order` numbers them 1, 2, 3, and `NAME PAGE` moves one. *After 0.8.1* |
| `ecad tidy SCHEMATIC` | makes the pages easier to read; what is connected stays the same |
| `ecad trace SCHEMATIC NET PAGE.kicad_sch` | one signal through all sheets, on a page of its own |
| `ecad replace SCHEMATIC SDA SCL` | find and replace on all sheets, or in the texts of a board |
| `ecad table SCHEMATIC parts.csv` | all parts with their fields for a spreadsheet; `--from parts.csv --write` takes the changes back |
| `ecad variants SCHEMATIC` | the versions of a design, and what is different in each |
| `ecad netlist SCHEMATIC` | what connects to what |
| `ecad erc SCHEMATIC` | finds electrical mistakes |
| `ecad mistakes SCHEMATIC` | swapped lines, missing pull-ups, too high levels, battery plugs |

### Parts

| Command | What it does |
| --- | --- |
| `ecad parts find WORDS` | looks for a part in all libraries |
| `ecad parts add FILE` | adds parts from zips of part sites, and libraries of other programs |
| `ecad parts read SHEET.pdf` | makes a part from a datasheet: symbol, footprint, 3D body |
| `ecad parts get NUMBER` | the same by an order number |
| `ecad parts make NAME` | the same for a chip that Falkonda knows by its datasheet |
| `ecad parts edit NAME` | the pins of a symbol: shows, adds, changes, swaps and arranges them |
| `ecad parts pads NAME` | the pads of a footprint: shows, changes, adds, copies and counts them |
| `ecad parts give NAME --maker WHO` | checks a part of yours and packs it for everyone |
| `ecad parts team` | one part library for several people, through a folder or git. |
| `ecad parts follow` | looks for new parts in the public collection |
| `ecad parts packs`, `ecad parts share` | packs of parts, and making one |
| `ecad parts check FOLDER`, `ecad parts collect` | for people who look after a collection of parts |
| `ecad parts keep SCHEMATIC` | copies the parts into the project, so that it opens on any computer |
| `ecad parts buy SCHEMATIC` | what the parts cost and who has them, and a list to order by |
| `ecad parts instead SCHEMATIC U1` | other parts that do its job on this board, with what differs, and `--take NAME` puts one in |
| `ecad parts have PART COUNT` | what you have at home, which need not be bought |
| `ecad parts shops` | the shops that can be asked, and how to get a free key |

### Board and places

| Command | What it does |
| --- | --- |
| `ecad make SCHEMATIC` | the whole way: placed, routed, checked, factory files |
| `ecad layouts SCHEMATIC` | several finished boards to choose from: the usual one, the smallest, the cheapest |
| `ecad update SCHEMATIC BOARD` | brings over what changed in the schematic |
| `ecad shape BOARD` | the shape of the board and its size, or another one for it |
| `ecad layers SCHEMATIC` | which copper layers the board should have, and why |
| `ecad heights FILE` | how tall parts may be, and how tall they are |
| `ecad mask BOARD COLOR` | the colour of the board |
| `ecad flex BOARD` | what of the board bends, and what would break |
| `ecad roles BOARD` | what the parts and nets are for, and what belongs together |
| `ecad arrange BOARD` | places the parts |
| `ecad fix FILE PART WHERE` | where you want a part, on every board made from this schematic |
| `ecad move BOARD U1 to 20,30` | moves parts with their tracks, and pushes others aside |
| `ecad line-up BOARD left R1 R2` | brings parts to one line, or spreads them evenly. Works for schematics too. `grid all --grid 0.5` brings each part to the next point of a grid. *After 0.8.1* |
| `ecad push-aside BOARD PART` | parts that lie in the way of this one make room, with their tracks. *After 0.8.1* |
| `ecad body BOARD FILE X,Y` | a 3D model that belongs to no part, such as a screw; `--rise`, `--turn`, `--angle`, `--back`. *After 0.8.1* |
| `ecad pattern BOARD D1-D12 rings 8 4` | spreads LEDs or other equal parts evenly, and says how even that is. *After 0.8.1* |
| `ecad coil "10 uH, 1 A, at most 20 mm wide" BOARD` | coils and flat transformers made of tracks; `--put 1` puts the first one on the board. *After 0.8.1* |
| `ecad aluminium BOARD on` | one layer on aluminium: rules, files and heat; alone it checks what would touch the metal. *After 0.8.1* |
| `ecad array BOARD circle D1-D12` | parts in a ring, with `--radius`; or a `grid` with `--columns` and `--step`. *After 0.8.1* |
| `ecad keyboard BOARD LAYOUT.json` | switches and diodes go where a file of keyboard-layout-editor, VIA or QMK says. *After 0.8.1* |
| `ecad art BOARD PICTURE` | a logo or a picture on the board, as print, copper or in colours; with `NAME.kicad_mod` a footprint for a library. *After 0.8.1* |
| `ecad label BOARD TEXT` | words in a filled box. *After 0.8.1* |
| `ecad code BOARD TEXT` | a QR code or a barcode. *After 0.8.1* |
| `ecad repeat BOARD U1` | lays equal circuits out like the finished one that `U1` is in |
| `ecad judge BOARD` | points for the places of the parts, and what could be better |
| `ecad distances BOARD` | what has to stand away from what, how far and why, and what it costs if it is too near. *After 0.8.1* |
| `ecad pins BOARD` | better pins for the processor, so that tracks get short, and a file with them for the program |
| `ecad swap BOARD` | swaps gates, resistors in one case and pins of an FPGA, so that tracks get short. |
| `ecad names BOARD` | printed names that are wrong, missing or beside another part |
| `ecad measure BOARD` | writes the sizes of the board on it, or how far two places are apart |

### Tracks and copper

| Command | What it does |
| --- | --- |
| `ecad rules BOARD` | widths, gaps, vias, net classes and their colours, and who can make them |
| `ecad widths BOARD` | the layers of the board, and the widths for usual impedances |
| `ecad route BOARD` | lays the missing tracks |
| `ecad dsn BOARD` | the board for another autorouter, such as Freerouting. *After 0.8.1* |
| `ecad ses BOARD FILE.ses` | its tracks back onto the board. *After 0.8.1* |
| `ecad track BOARD U1.3 J1.2` | one track between pads and points |
| `ecad along BOARD U1 20,8 40,8 J1` | all tracks between two parts, along a rough line |
| `ecad drag BOARD FROM TO` | drags a track or via, and pushes others aside |
| `ecad fanout BOARD U1` | leads all pads of a chip out |
| `ecad tune BOARD` | makes tracks as long as fast signals need them |
| `ecad curve BOARD` | makes the corners of tracks round; `--sharp` makes them sharp again. |
| `ecad vias BOARD beside NET` | a wall of vias beside tracks; also at the `edge`, `along` a line or all over an area (`in`) |
| `ecad keep-out BOARD X,Y X,Y` | an area without tracks, vias and copper; without places it lists those there are; `--from User.1` takes all that is drawn on a layer. *After 0.8.1* |
| `ecad slot BOARD X,Y X,Y` | a long hole; `--width`, and `--plated NET` for metal inside. *After 0.8.1* |
| `ecad track-ends BOARD square NET` | tracks that end square, and `round` for the way back. *After 0.8.1* |
| `ecad track-mask BOARD open NET` | bare copper over tracks, and `closed` for the way back. *After 0.8.1* |
| `ecad fill BOARD` | fills the copper areas again; `--only NAME` for one area, net or layer |
| `ecad teardrops BOARD on` | tracks get wider at pads and vias; `off`, or only for some parts, pads or nets. |

### Check and repair

| Command | What it does |
| --- | --- |
| `ecad drc BOARD` | what breaks the design rules, and what differs from the schematic |
| `ecad repair BOARD` | repairs what tracks and vias can repair |
| `ecad why BOARD PLACE` | why things are as they are; without a place, what could be better |
| `ecad advice BOARD` | tips about signals, power and noise |
| `ecad quality BOARD` | whether the tracks are good for currents and signals, and not only allowed; with a second board both side by side. |
| `ecad solder BOARD` | small parts that would stand up in the oven, and `--fix all`. |
| `ecad case BOARD CASE.step` | whether plugs, buttons and lamps meet their openings, and how warm it gets in the case. |
| `ecad case PRODUCT CASE.step` | all boards of a product in one case: what is in the way, which cable is too short, and how they warm each other. *After 0.8.1* |
| `ecad diff BOARD` | what has changed since the last commit or save, or between two files, also Gerber files; `--does` also says what the board does differently |
| `ecad merge BEFORE MINE THEIRS` | puts the work of two people into one file; `ecad merge --git` teaches git to do it |
| `ecad earlier FILE` | what a board or schematic was before each save; `--back 1` goes back to the newest of them |
| `ecad remarks PROJECT` | what people say about the design and what is open. |
| `ecad review PROJECT` | the list to go through before a board is made. |

### Fast signals and radio

| Command | What it does |
| --- | --- |
| `ecad intent BOARD` | what each net carries: USB, clocks, supplies and their currents |
| `ecad signals BOARD` | how wide the tracks of fast signals have to be, and why |
| `ecad edge BOARD` | how clocks and other plain logic arrive: how late, and how much they ring |
| `ecad eye BOARD` | what each receiver sees of the fast signals, and whether that is enough |
| `ecad ibis BOARD` | which chips have a signal model of their maker, and what their pins do; `--take U3=flash.ibs` gives a chip one. *After 0.8.1* |
| `ecad returns BOARD` | where the current of fast signals comes back, and which gaps send it around. |
| `ecad pairs BOARD` | where one line of a pair falls behind; `--mend` puts it right there. |
| `ecad impedance BOARD` | how quiet the supply of each chip is, and which capacitor is missing |
| `ecad noise BOARD` | which signals and regulators a test house would hear |
| `ecad conducted BOARD` | noise that switching supplies send back into the cable, and the smallest filter against it; `--draw` puts it into the schematic. |
| `ecad vna BOARD` | what a network analyzer would see of antennas and lines |

### Try it before you order

| Command | What it does |
| --- | --- |
| `ecad simulate SCHEMATIC` | what a circuit does: at rest, over time, at each frequency, with other values |
| `ecad model SCHEMATIC U1 FILE` | gives a part the SPICE model of its maker; `--try` only shows which pins belong together. *After 0.8.1* |
| `ecad simulate BOARD` | volts, amps and heat of the whole board, what it takes asleep, and how far off such numbers usually are; `--lost NET` tells where a supply loses voltage |
| `ecad live BOARD STEP` | runs the board as if it lay on the table: which lamps shine, what turns. Also `stop "LED falls"`, `stop main.c:42`, and `--gdb` for debuggers, *after 0.8.1* |
| `ecad cycle BOARD` | what fails when the board is switched on slowly, plugged in live, unplugged, and plugged in again; `--program FILE`, `--table FILE`. *After 0.8.1* |
| `ecad exact BOARD [PIN]` | how exactly it measures voltages, currents, temperatures and weights, and which part is to blame; `--sensor J3="ntc 10k 3950 1%"`, `--warm -20..60`, `--years 5`, `--samples 16`. *After 0.8.1* |
| `ecad shocks BOARD` | what sparks from hands and coils that are switched off break. |
| `ecad misuse BOARD` | what survives a battery turned round, the wrong supply or a short at each plug, and which small circuit saves it; `--draw` puts it into the schematic. *After 0.8.1* |
| `ecad broken BOARD` | what happens when each part breaks, and whether your test finds it. |
| `ecad ages BOARD` | what wears out first, and when. |
| `ecad cracks BOARD` | which solder joints crack first from warmth, shaking and falls, and what helps; `--use 'in a pocket'`, or your own numbers: `--warm 60=2/day`, `--shake 3@120=20`, `--fall 1.5`. *After 0.8.1* |
| `ecad battery BOARD` | how many days a battery lasts with the real program, and what would help; `--battery "LiPo 1200 mAh"`, `--program FILE`. *After 0.8.1* |
| `ecad program SCHEMATIC rust` | the first program for the board, with its pins and addresses: `arduino`, `micropython`, `rust`, `zephyr` or `all`; without one it only shows the pins. *After 0.8.1* |
| `ecad first BOARD` | the first switch-on of the real board: where to measure, and what is broken |
| `ecad measured FILE` | what an oscilloscope or logic analyser saved, with its buses as text; `--measured FILE` after `ecad live`, `simulate` or `first` lays it over the simulation. *After 0.8.1* |

### Files for the factory

| Command | What it does |
| --- | --- |
| `ecad factory BOARD` | who can make the board, where it is too fine, and what makes it dearer |
| `ecad cost BOARD` | what makes the board and its assembly dear; `--change all` changes what does no harm, proven by all checks and the simulation. *After 0.8.1* |
| `ecad fab BOARD FOLDER` | Gerbers, drill files, positions of the parts and the list to order by |
| `ecad build BOARD` | a page for the browser for soldering by hand: where each part goes, and what is done. *After 0.8.1* |
| `ecad etch BOARD OUT.pdf` | the copper to print for etching at home. *After 0.8.1* |
| `ecad mill BOARD` | files for a small milling machine: gaps around the copper, holes and the outline. *After 0.8.1* |
| `ecad panel BOARD FOLDER` | several boards on one sheet, with all files for the factory |
| `ecad drawing BOARD OUT.pdf` | drawings for the board house and for assembly |
| `ecad balance BOARD` | how evenly the copper lies on each layer, and dots of copper where it is missing. |
| `ecad backdrill BOARD` | which holes have ends that harm fast signals, and drilling those away. |
| `ecad probes BOARD` | which nets needles reach to test the finished board, and new spots for the others. |
| `ecad frame BOARD` | a test frame to print: plate for needles, lid, wiring list, and the program for a Raspberry Pi Pico that says good or bad. *After 0.8.1* |
| `ecad ipc2581 BOARD OUT.xml` | the whole board in one file, as IPC-2581 |
| `ecad odb BOARD OUT.tgz` | the same as ODB++ |
| `ecad step BOARD OUT.step` | the board with its parts for mechanical programs |
| `ecad pdf3d BOARD OUT.pdf` | the board as a PDF that can be turned in Adobe Acrobat Reader. |
| `ecad glb BOARD OUT.glb` | the same for Blender and web pages (glTF). *After 0.8.1* |
| `ecad photo BOARD OUT.png` | a picture of the finished board, clear all around it. *After 0.8.1* |
| `ecad pinout BOARD OUT.png` | the board with a label at each pin of its plugs; `OUT.svg` stays sharp. *After 0.8.1* |
| `ecad stencil BOARD OUT.stl` | a stencil for solder paste to print in 3D; `OUT.svg` for a cutter. *After 0.8.1* |
| `ecad web FILE` | the whole design as one page for any browser. *After 0.8.1* |
| `ecad board-view BOARD OUT.brd` | parts, pins and nets for OpenBoardView, for whoever repairs it. *After 0.8.1* |
| `ecad print FILE OUT.pdf` | all pages of a schematic, or all layers of a board in true size |
| `ecad draw FILE PICTURE.png` | a picture of a board or a page |
| `ecad product FILE` | several boards that are one product: how they are joined, and what is wrong between them |

### Scripts and AI

| Command | What it does |
| --- | --- |
| `ecad script FILE SCRIPT` | reads and changes a board or a schematic with a script; `ecad script --guide` explains how to write one |
| `ecad serve FILE` | a server through which a language model works on a board or schematic |
| `ecad skill` | tells an AI how to make boards with these commands |
