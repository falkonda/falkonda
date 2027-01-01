# Keys and names for circuit boards

`Ctrl K` finds everything by name, so you need none of these. Say it in your own words: "make this track wider" finds
**Track width**. Pointing at a tool shows its key. A right click on a part, track or pin offers what fits it, and
*All tools* at the top has every tool by what it does. A grey one says what it needs first.

![A tool is found by saying what it should do](../pictures/find-anything.webp)

If you know another program, *Keys and names as in* on the start screen switches to its keys. This page lists
Falkonda's own.

**Learn five first:** `Ctrl K` finds, `Ctrl Z` takes back, `M` moves, `W` draws a wire or a track, `F7` checks. The others come by themselves, because each tool shows its key.

## Everywhere

| Key | What it does |
| --- | --- |
| `Ctrl K` | search for a part, net or command |
| `?` | what is this, and why? |
| `F1` | show or hide the next step |
| `Tab` | between schematic and board |
| `Home` | see everything |
| `Z` | zoom to the selection |
| `M`, `R`, `Shift R` | move, turn, turn back |
| `Ctrl Z`, `Ctrl Shift Z` | undo, redo |
| `Ctrl D` | duplicate |
| `Ctrl A` | select everything |
| `Ctrl Shift A` | select all that are like the selected one |
| `Ctrl H` | find and replace |
| `E`, `V` | edit, set the value |
| `U` | millimetres, mils or inches |
| `H` | hide or show the panels |
| `Esc` | put a tool away |
| `Ctrl ,` | preferences |

## The jobs

| Key | What it does |
| --- | --- |
| `F7` | design rule check: look for mistakes |
| `Shift F7` | signal integrity and radio noise |
| `Alt F7` | check differential pairs |
| `F8` | update the board from the schematic |
| `Shift F8` | auto-place and autoroute in one go |
| `Alt F8` | compare layouts: smaller, cheaper or cooler |
| `F9` | scripts |
| `Shift F9` | comments, and the design review |
| `F10` | power and thermal analysis |
| `Shift F10` | bring-up of the real board |
| `Alt F10` | conducted emissions: noise on the supply cable, and its filter |
| `F11` | live simulation: switch the board on |
| `Shift F11` | SPICE simulation, in plots |
| `Alt F11` | ESD and surge: sparks, and the kick of coils |
| `Alt O` | power cycling: switched on, unplugged, plugged in again, after 0.8.1 |
| `F12` | network analyzer |
| `Shift F12` | return current path |
| `Shift F5` | check in enclosure |
| `Alt A` | lifetime: what ages, and when |
| `Alt B` | battery life: how many days, after 0.8.1 |
| `Alt J` | solder joint fatigue: which joints crack first. *After 0.8.1* |
| `Alt M` | measurement accuracy: how exactly it measures. *After 0.8.1* |
| `Alt F12` | failure analysis: break each part once |
| `Ctrl M` | fabrication files (Gerber) |
| `Ctrl P` | print, or make a PDF |

## Schematic

| Key | What it does |
| --- | --- |
| `A` | place a part |
| `W`, `B` | wire, bus |
| `P` | ground or a supply |
| `L`, `T` | net label, text |
| `X` | no connect: a pin that stays open |
| `S` | trace a signal through all sheets |
| `O` | autoplace fields: name and value beside the part |
| `Shift A` | application circuit: what a chip needs |
| `Shift B` | design blocks |
| `Shift N` | annotate: number the parts |
| `Shift T` | tidy up the page |
| `Shift P`, `Shift U` | change the footprint, assign the usual ones to all |
| `Shift V` | assembly variants |
| `Page Up`, `Page Down` | sheet before, sheet after |

## Board

| Key | What it does |
| --- | --- |
| `Shift M` | auto-place parts |
| `Shift W` | autoroute |
| `W`, `Alt W` | route a track, a differential pair |
| `J`, `K` | next unrouted connection, ratsnest |
| `X` | fanout: lead all pads of a chip out |
| `L` | tune length |
| `P`, `B` | copper zone, refill all zones |
| `Shift O` | keepout area |
| `I` | autorouter settings |
| `Shift I` | design rules: widths, gaps, vias and net classes |
| `O` | board outline: shape and size |
| `Shift K` | fix a part in place |
| `Shift L` | lock |
| `F` | flip the selected part to the other side |
| `Shift F` | turn the board over |
| `N` | select the whole net |
| `1`, `2`, `3`, `4` | front, back, copper, usual layers |
| `Page Up`, `Page Down` | work on the front, on the back |
| `Alt 3` | the board in 3D |
| `Alt R` | rotate the view by a quarter; the board stays as it is. *After 0.8.1* |
| `D`, `S`, `C`, `G`, `Shift D` | line, rectangle, circle, polygon, arc |
| `Shift S` | write a size, with arrows |

## Your own keys

*Comes after 0.8.1.*

![The slot gets the keys Y and S, and they work at once](../pictures/own-keys.webp)

1. Open **Keyboard shortcuts** with `Ctrl K` and "keys". It shows the keys of every tool.
2. Click on them and press others: one, or up to three one after the other, such as `P` and then `W`.

The wheel, when you press it without moving, and the two buttons at the thumb of a mouse can be chosen like keys. It says at once what would lose its key.

*Key for a script…* gives one to a [script](commands.md) of yours, which then runs on what is open.


## Dark or light

![The window changes from dark to light](../pictures/dark-or-light.webp)

Press `Ctrl ,` for the **Preferences**. There you also choose the colours, the size of the interface, millimetres or inches, and the keys of another program.

## New names

Since 0.8.0 tools have the names that other CAD programs use, and their note says in plain words what
they do. The search finds the names from before, too.

| Before | Now |
| --- | --- |
| Place all parts, route all connections | Auto-place parts, Autoroute |
| What I want of the tracks | Autorouter settings |
| Lead all pads of a chip out | Fanout |
| Rows of vias | Via stitching |
| Make the corners of tracks round | Fillet tracks |
| Lay equal circuits out like this one | Replicate layout |
| Look for mistakes | Design rule check (DRC) |
| Check it in its case | Check in enclosure |
| Where the current flows | Return current path |
| Switch the board on and try it out | Live simulation |
| The circuit, in plots | SPICE simulation |
| Sparks and kicks | ESD and surge |
| Break each part once | Failure analysis |
| Used the wrong way | Misuse analysis |
| Parts to buy | Bill of materials (BOM) |
| Several boards on one sheet | Panelize |
| First switch-on | Board bring-up |
