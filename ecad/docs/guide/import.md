# Designs from other programs

You have boards already, made in another program. Bring them over: parts, tracks, rules and libraries come along, and your old files are never changed.

![The first page of Falkonda, where files and folders can be dropped](../pictures/start-screen.webp)

## KiCad

Falkonda works on KiCad's own files. Open a `.kicad_pro`, `.kicad_sch` or `.kicad_pcb`, and go on in either program.
What Falkonda does not understand, it keeps and writes back. For files of KiCad 5 and older: `ecad convert FILE`.

## Altium, Eagle, EasyEDA, Allegro, OrCAD, PADS, DipTrace, CADSTAR, P-CAD, LTspice, Sprint-Layout, gEDA

1. Drop a file or a whole folder on the start screen, or press **Bring over a folder**.
2. Every design in it becomes a project, and its libraries become your own.
3. Press `F7` in each of them, and compare the result with the original before you order.

**Try it with your whole folder,** not only with one design. Then the parts that you made over the years are in the search of `A`.

As a command: `ecad import design.zip my-folder`.

### PADS

| | As text | As PADS saves it |
| --- | --- | --- |
| Board | `.asc` | `.pcb` |
| Schematic | `.txt` | `.sch` |
| Library | `.p` `.d` `.c` `.l` | `.pt9` `.pd9` `.ld9` `.ln9` |

Keep the board and the schematic in one folder: open one of them, and Falkonda finds the other. A library is several files too, so
leave them together and drop one on the window, or add it with `ecad parts add common.p`.

Two things need the text form, which PADS makes with *File > Export*: attributes of the parts on a board
(maker, order number), and symbols of a library, which are plain boxes otherwise. `import-notes.txt` in the new project
says what could not be read.

### DipTrace

Boards (`.dip`), schematics (`.dch`), libraries of parts (`.eli`) and of footprints (`.lib`), as DipTrace saves them. Its export as
XML is not read, so take the file itself.

Keep the board and the schematic in one folder: open one of them, and Falkonda finds the other. A schematic alone brings its
footprints along. Add a library by dropping it on the window, or with `ecad parts add discrete.eli`.

3D models are not in these files, only their names. Falkonda draws the parts itself.

### CADSTAR

Falkonda reads the archives of CADSTAR, not the files it saves by itself. In CADSTAR: *File > Export*, with
*CADSTAR PCB Archive* (`.cpa`) or *CADSTAR Schematic Archive* (`.csa`) as the format.

Keep the board and the schematic in one folder: open one of them, and Falkonda finds the other. A library is three files:
the list of parts (`.lib`), its symbols (`.csa`) and its footprints (`.cpa`). Leave them together and drop the list on the
window, or add it with `ecad parts add parts.lib`.

### P-CAD

*Comes after 0.8.1.*

Falkonda reads the text files of P-CAD, not those that it usually saves. In P-CAD: *File > Save As*, with *ASCII Files* as the type, for boards (`.pcb`) and
schematics (`.sch`). Libraries (`.lia`) come from its Library Manager in the same way.

Keep the board and the schematic in one folder: open one of them, and Falkonda finds the other. Add a library by dropping it on the window, or with
`ecad parts add parts.lia`.

Supply pins that a schematic of P-CAD does not show stand below the drawing, each with the name of its net.

### LTspice

*Comes after 0.8.1.*

Open a schematic (`.asc`), and press **Simulate**: sources, commands and models come along. With a command:

```sh
ecad import filter.asc my-folder
ecad simulate my-folder/filter.kicad_sch
```

- Leave files with models (`.lib`, `.sub`) and your own symbols (`.asy`) beside the schematic. They come along, and so do pages below it.
- With LTspice on the same computer, its own symbols and models are found by themselves. If it lies in another place, name its folder
  `lib` in `LTSPICE_LIB`.
- Without it, its usual symbols are drawn as they are there, and chips and transistors get usual models. `import-notes.txt` says which.
- Add a symbol to your library by dropping its `.asy` on the window, or with `ecad parts add chip.asy`.

LTspice knows no footprints. Choose one for each part before you make a board of it.

Not taken over: `.step` (the first value counts, others are set with `--step`), formulas with `Laplace`, and sound files.

### Sprint-Layout

*Comes after 0.8.1.*

Open a board of version 6 (`.lay6`). A file with several boards gives a project each. Older boards (`.lay`) open in Sprint-Layout 6, which saves them anew.

- Sprint-Layout has no schematic and numbers no pads. Pads get the numbers of their order, and nets are what copper and the wires in the air join.
- Planes are cut out as they were.
- Add a part of its library by dropping its `.lmk` on the window, or with `ecad parts add part.lmk`.

### gEDA and Lepton EDA

*Comes after 0.8.1.*

| | File |
| --- | --- |
| Board | `.pcb` |
| Schematic | `.sch`, with the pages below it |
| Symbol, footprint | `.sym`, `.fp` |

Open the board or the schematic. If both lie in one folder, both come along.

- Leave your own symbols (`.sym`) and the settings (`gafrc`, `lepton.conf`) beside the schematic.
- With gEDA or Lepton EDA on the same computer, its symbols are found by themselves. Without it, the usual ones are drawn as they are there.
- A symbol that nobody has becomes a box with pins where wires end. `import-notes.txt` says which: check their pin numbers.
- Files of pcb-rnd in its own form: save them there in the form of gEDA PCB first.

## Only the factory files are left: Gerber and ODB++

*Comes after 0.8.1.*

The board was made years ago, its design is lost, and only the zip for the factory is there. That is enough for a board that you can open, measure and turn in 3D.

1. Drop the zip or the folder on the start screen. One of the files is enough too, the others beside it come along.
2. Look at the list of what came in: which file is which layer.
3. Change it like any other board.

It doesn't matter which program made the files. What comes back depends on what they say:

| | |
| --- | --- |
| Always | outline, holes, tracks, vias, copper areas, solder mask, print |
| Only if the files name them | the names of nets, parts and pins, and values. Newer programs write them, such as KiCad 5 and later, and ODB++ has them |
| Found out, not told | which copper is one net, and which pads are one part |
| Never | the schematic, and the rules for distances and widths |

**Before you order a board from it:**

- Look at the order of the inner layers. If it is a guess, the notes say so.
- Leave the copper areas as they are. Filling them again changes them, as nobody knows with which distances they were made.
- Files that are cut off or damaged are read as far as they go, and the notes name each.

You still have the design, and only want to know if it is the same board? [Compare the two](compare.md#compare-it-with-what-the-factory-got).

```sh
# which file is which layer
ecad info sent.zip

# make a project of it
ecad import sent.zip my-folder
```

## Keys you know

On the start screen, *Keys and names as in* switches to the keys and words of KiCad, Altium, EAGLE, EasyEDA, OrCAD or
PADS.
