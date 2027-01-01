# Commands and scripts

Everything the window does is also a command. `ecad help` lists all of them. The most useful:

| Command | What it does |
| --- | --- |
| `ecad new FOLDER/NAME` | a new project |
| `ecad make SCHEMATIC` | the whole way: placed, routed, checked, factory files |
| `ecad layouts SCHEMATIC` | several finished boards to choose from |
| `ecad arrange BOARD` | place the parts |
| `ecad judge BOARD` | points for the places of the parts, and what could be better |
| `ecad rules BOARD` | widths, gaps, vias, net classes, and who can make them |
| `ecad route BOARD` | lay the missing tracks |
| `ecad along BOARD U1 20,8 40,8 J1` | lay all tracks between two parts along a rough line |
| `ecad curve BOARD` | makes the corners of tracks round, or sharp again with `--sharp`; `--curved` does it for new tracks |
| `ecad vias BOARD beside NET` | a wall of vias beside tracks; also at the `edge`, `along` a line or all over an area (`in`) |
| `ecad keep-out BOARD X,Y X,Y` | an area without tracks, vias and copper; without places it lists those there are |
| `ecad measure BOARD` | writes the sizes of the board on it, or how far any two places are apart |
| `ecad erc SCHEMATIC`, `ecad drc BOARD` | check; `--json` for programs |
| `ecad teardrops BOARD on` | tracks get wider at pads and vias; `off`, or only for some parts, pads or nets |
| `ecad fill BOARD` | fill the copper areas again; `--only NAME` for one area, net or layer |
| `ecad repair BOARD` | repair what tracks and vias can repair |
| `ecad solder BOARD` | small parts that would stand up in the oven, and `--fix all` |
| `ecad upgrade` | gets the newest Falkonda; `--look` only says what is new, `--back` goes back to the version before |
| `ecad block SCHEMATIC ready supply "12V to 5V 3A" --try` | power supplies worked out, side by side; without `--try` the best one is added |
| `ecad earlier FILE` | what a board or schematic was before each save; `--back 1` goes back to the newest of them |
| `ecad why BOARD [PLACE]` | why things are as they are |
| `ecad simulate BOARD` | volts, amps and heat, how long capacitors last; `--lost NET` tells where a supply loses voltage |
| `ecad simulate SCHEMATIC` | what a circuit does: at rest, over time, at each frequency, with other values or tolerances; `--board` the same once more with the copper of its board (with the version after 0.8.0) |
| `ecad model SCHEMATIC U1 FILE` | gives a part the SPICE model of its maker; `--try` only shows which pins belong together (with the version after 0.8.0) |
| `ecad impedance BOARD` | how quiet the supply of each chip is at each frequency, and which capacitor is missing |
| `ecad returns BOARD [NET]` | where the current of fast signals comes back, and which gaps send it around |
| `ecad quality BOARD [OTHER]` | whether the tracks are good for currents and signals, and not only allowed; two boards side by side |
| `ecad pairs BOARD [NET]` | where one line of a pair falls behind, `--mend` puts it right there; `--zigzag` or `--turn 10` against the glass in the board, `--material` for another one |
| `ecad first BOARD` | where to measure on the real board, and what is broken |
| `ecad case BOARD CASE.step` | whether plugs, buttons and lamps meet their openings, what is in the way, and how warm it gets in the case |
| `ecad case PRODUCT CASE.step` | all boards of a product in one case: what is in the way, which cable is too short, and how they warm each other. Comes with the version after 0.8.0 |
| `ecad ages BOARD` | what wears out first and when: relays, fans, batteries, lamps, memories, plugs; `--often K1=20/day`, `--on 8` hours a day |
| `ecad battery BOARD` | how many days a battery lasts with the real program, what empties it and what would help; `--battery "LiPo 1200 mAh"`, `--program FILE`. Comes with the version after 0.8.0 |
| `ecad conducted BOARD` | noise that switching supplies send back into the cable, and the smallest filter against it; `--draw` puts it into the schematic |
| `ecad shocks BOARD` | what sparks from hands and coils that are switched off break, and what protects it |
| `ecad broken BOARD` | what happens when each part breaks, and whether your test finds it; `--table` for a spreadsheet |
| `ecad live BOARD STEP...` | run the board. With the version after 0.8.0 also `stop "LED falls"`, `stop main.c:42`, and `--gdb` for debuggers |
| `ecad draw FILE PICTURE.png` | a picture of a board or a page |
| `ecad factory BOARD` | who can make the board, where it is too fine, and what makes it dearer |
| `ecad product FILE` | several boards that are one product: how they are joined, and what is wrong between them; cables that branch, and their drawings |
| `ecad panel BOARD FOLDER` | several boards on one sheet, with all files for the factory; `--with OTHER` for different ones |
| `ecad balance BOARD` | how evenly the copper lies on each layer, and dots of copper where it is missing |
| `ecad backdrill BOARD` | which holes have ends that harm fast signals, and drilling those away from outside |
| `ecad probes BOARD` | which nets needles reach to test the finished board, new spots for the others, and a list for the test house |
| `ecad pins BOARD` | better pins for the processor, so that tracks get short, and a file with them for the program |
| `ecad program SCHEMATIC rust` | the first program for the board, with its pins and addresses: `arduino`, `micropython`, `rust`, `zephyr` or `all`; without one it only shows the pins (with the version after 0.8.0) |
| `ecad flash BOARD write FILE` | the program goes onto the real chip, and what was on it is kept; also `back`, `keep FILE`, `listen 10`, `say TEXT`, `look`. Without a step it says what to connect. `--stand-in` to practise (with the version after 0.8.1) |
| `ecad swap BOARD` | swaps gates, lines of a buffer, resistors in one case and pins of an FPGA, so that tracks get short; `U3A U3C` for just these two |
| `ecad pattern BOARD D1-D12 rings 8 4` | spreads LEDs or other equal parts evenly, and says how even that is. Comes with the version after 0.8.0 |
| `ecad aluminium BOARD on` | one layer on aluminium: rules, files and heat; alone it checks what would touch the metal. Comes with the version after 0.8.0 |
| `ecad line-up BOARD left R1 R2` | brings parts to one line, or spreads them evenly, with their tracks. Works for schematics too |
| `ecad repeat BOARD U1` | lays all equal circuits out like the finished one that `U1` is in, with their tracks |
| `ecad replace SCHEMATIC SDA SCL` | find and replace on all sheets, or in the texts of a board |
| `ecad table SCHEMATIC parts.csv` | all parts with their fields for a spreadsheet; `--from parts.csv --write` takes the changes back |
| `ecad diff BOARD` | what has changed since the last commit or save, or between two files, in words; `--does` also says what the board does differently: volts, heat, start, lights, fast signals |
| `ecad merge BEFORE MINE THEIRS` | puts the work of two people into one file; `ecad merge --git` teaches git to do it |
| `ecad remarks PROJECT` | what people say about the design and what is open; also adds, answers and ticks off |
| `ecad review PROJECT` | the list to go through before a board is made |
| `ecad fab BOARD FOLDER` | files for the factory |
| `ecad build BOARD [OUT.html]` | a page for the browser for soldering by hand: where each part goes, and what is done (after 0.8.0) |
| `ecad pdf3d BOARD OUT.pdf` | the board as a PDF that can be turned in Adobe Acrobat Reader |
| `ecad parts buy SCHEMATIC` | what the parts cost and who has them, and a list to order by |
| `ecad parts instead SCHEMATIC U1` | other parts that fit in its place, and what is worse about them |
| `ecad parts team` | one part library for several people, through a folder or git: who changed what, what is approved, what is newer than on your board |
| `ecad parts edit NAME` | shows the pins of a symbol, adds, changes, swaps and arranges them |
| `ecad parts pads NAME` | shows the pads of a footprint, changes, adds, copies and counts them, and draws lines and texts |
| `ecad parts give NAME --maker WHO` | checks a part of yours and packs it for everyone |
| `ecad notices` | whose work is in Falkonda, and the licences |

Many commands take `--try`, which changes nothing and only tells you what would happen.

## Scripts

Scripts are written in [PartScript](https://github.com/falkonda/PartScript). They draw schematics and change boards.
[blinker.kern](https://github.com/falkonda/falkonda/blob/main/ecad/examples/blinker.kern) draws a whole circuit.

```sh
ecad script my-board.kicad_sch my-script.kern --try
```

In the window, `F9` opens the page for scripts. The full guides:
[boards](https://github.com/falkonda/falkonda/blob/main/ecad/crates/script/GUIDE.md) and [schematics](https://github.com/falkonda/falkonda/blob/main/ecad/crates/script/SHEET_GUIDE.md).

## With a language model

Falkonda needs none. If you want one to help, there are three ways:

- It works on the design that is open in the window, and you watch: [Work with an AI](work-with-an-ai.md). AI programs start
  `ecad serve` for that.
- `ecad serve FILE` is a server (MCP) through which it works on a saved board or schematic without a window. If the file is
  open in a window that lets an AI in, it works there instead, so that nothing is written over.
- With a skill it uses the commands on this page by itself. `ecad skill --install` once, and Claude Code, Codex, Gemini CLI and Cursor on
  this computer know how. Start them again, then write what you want, such as "Make me a night light with a coin cell". For any other AI,
  give it what `ecad skill` prints. `ecad skill --remove` takes it away again.

Look through what it makes, as you would with your own work.
