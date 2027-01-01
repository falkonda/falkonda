# Files for the factory

You order two things: the empty board from a board house, and the parts, or the board with its parts already on it. Falkonda makes the files for both. This page
goes from the finished board to the order. It takes about ten minutes.

![One click makes all files, and says where they are](../pictures/factory-files.webp)

## 1. Look once more

Each of these takes a minute, and each has saved somebody a board:

1. Run the check (`F7`) until nothing is left that you cannot explain.
2. Look at the board in 3D (`Alt 3`). Do the plugs point outwards? Does it fit its case?
3. Compare the footprints of the main chips with their data sheets.
4. Compare the order numbers in the parts list with what you mean to buy. The list goes by the board: after a change in the schematic press `F8` to bring it over.
   The program tells you if you forget.
5. Print the board in its true size (`Ctrl P`) and lay the real parts on the paper.

![The board turns in 3D, so that every side can be seen](../pictures/turn-in-3d.webp)

## 2. Make the files

1. Press `Ctrl M`, or click **Make** at the top and then **Fabrication files (Gerber)**.
2. Falkonda looks at the board first. If something is open or wrong, it says so and shows you where. Repair it, then come back.
3. Click **Make the files**, then **Show the folder**.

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
| `…-jlcpcb-parts.csv`, `…-jlcpcb-places.csv` | the same two lists in the form that JLCPCB wants, if it puts the parts on. *After 0.8.0* |
| `….d356` | test points: which places have to be connected |

**More columns for the assembly house:** below the list of files, tick fields of your parts such as *Tolerance* or *MPN*. They become columns of the positions,
so nobody takes a 1 % resistor for a 0.1 % one. *After 0.8.0*

Each assembly variant gets a list of positions and of parts of its own, with its name in the name of the file.

## With parts from JLCPCB

*Comes after 0.8.0.*

JLCPCB wants its two lists in columns of its own, and counts the turns of some parts differently. Falkonda writes both for you:

1. Give your parts their numbers at LCSC, such as `C25804`: select a part and add a field `LCSC`, or do all at once in the **Symbol fields table**.
2. Make the files as above. Below the list stands which parts have no number yet.
3. At JLCPCB upload `…-gerber.zip`, switch on the assembly, then upload `…-jlcpcb-parts.csv` as BOM and `…-jlcpcb-places.csv` as CPL.
4. **Look at each chip, diode and plug in its preview.** The turns go by what others found out, and JLCPCB may change them. Parts that nobody has tried are named below the list.

Is a part turned wrongly there? Give it a field `JLCPCB Rotation Offset` with the degrees that are missing, such as `180`, and make the files again.


## 3. See who can make it

The page lists some factories under **Who can make it**. Falkonda measures the copper and the holes of your board and compares them with what each factory says on its
own page:

| It says | That means |
| --- | --- |
| can make it | everything is within its limits, without extra cost for small sizes |
| costs more | it makes it, but something on your board makes it dearer |
| outside its limits | something is finer or larger than its page allows. Ask before you order there |
| not known | its page says nothing about boards with so many layers |

1. Click a factory to see the reasons, each with the size that would cost nothing extra.
2. Click **Show** beside a reason to see the places on the board. Often it is a single via that makes the whole board dearer.

To keep to a factory from the start, take its limits as [rules of your board](routing-rules.md#take-the-limits-of-a-factory). Then the check and the autorouter hold
them too. The limits were read on the day that stands below the list, and factories change them. Look at the factory's page before you order.

## 4. Order it

1. Open the website of a board house and upload the file that ends in `gerber.zip`.
2. Look at its preview: is the outline right, are all holes there, is the print readable?
3. Compare the size and the number of layers with what Falkonda shows on the right when nothing is selected.
4. Leave the rest as it is offered for a first board: 1.6 mm thick, any colour. If your layers show another thickness, choose that one.
5. For a board with its parts on it, also upload the parts list and the positions. Look at each part in the preview: factories count turns differently, so chips,
   diodes and plugs may have to be turned there.

**How many?** The smallest number that they sell, mostly five. The first one nearly always teaches something.

**With parts, or without?** Plugs and parts down to 0603 can be soldered at home with an iron and some patience. For chips with pads below them, or for more than
ten boards, let the factory do it.

## 5. When the parcel comes

Don't plug it in yet. `Shift F10` tells you [where to measure first](what-can-go-wrong.md#first-switch-on).

## One file for everything

Large factories often ask for IPC-2581 or ODB++: one file with the copper, the holes, what each layer is made of, all nets and all parts, so nothing has to be put
together from many files. Falkonda makes both together with the others. Send one of them, or the files above, but never two kinds, so that nobody has to ask which one
counts. If the factory takes either, choose IPC-2581, which belongs to no company.

If parts of the board bend, take IPC-2581: it says which layers go on through each part, where the bends are and what the stiffeners are made of. ODB++ as we write it
has one stack of layers for the whole board.

## What makes it dear

*Comes after 0.8.0.*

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

## More for your order

| You want | Page |
| --- | --- |
| many small boards on one sheet | [Several boards on one sheet](panels.md) |
| sizes and notes for whoever makes it | [Drawings, prints and 3D files](drawings.md) |
| boards that stay flat, and that can be tested | [Better for the factory](better-for-the-factory.md) |
| to put the parts on yourself | [Solder it by hand](solder-by-hand.md) |
| to have the board today, from your own machine | [Mill it at home](mill-at-home.md) |
| to have it today without a machine | [Etch it at home](etch-at-home.md) |
| the parts | [Find and buy parts](parts.md#buy-the-parts) |

## As a command

```sh
ecad fab board.kicad_pcb fabrication        # all files into a folder

# with fields of the parts as columns of the positions
ecad fab board.kicad_pcb fabrication --columns MPN,Tolerance

ecad factory board.kicad_pcb                # who can make it
ecad factory board.kicad_pcb JLCPCB         # one of them
ecad ipc2581 board.kicad_pcb board.xml
ecad odb board.kicad_pcb board.tgz
```
