# Other programs

## KiCad

Falkonda works on KiCad's own files. Open a `.kicad_pro`, `.kicad_sch` or `.kicad_pcb`, and go on in either program.
What Falkonda does not understand, it keeps and writes back. For files of KiCad 5 and older: `ecad convert FILE`.

## Altium, Eagle, EasyEDA, Allegro, OrCAD, PADS, DipTrace, CADSTAR, P-CAD

Drop a file or a whole folder on the start screen, or press **Bring over a folder**. With a command:

```sh
ecad import design.zip my-folder
```

Every design in it becomes a project, and its libraries become your own. Your old files are not changed.

Compare the result with the original before you order.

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

This comes with the next version, 0.7.0 cannot read these files yet.

Boards (`.dip`), schematics (`.dch`), libraries of parts (`.eli`) and of footprints (`.lib`), as DipTrace saves them. Its export as
XML is not read, so take the file itself.

Keep the board and the schematic in one folder: open one of them, and Falkonda finds the other. A schematic alone brings its
footprints along. Add a library by dropping it on the window, or with `ecad parts add discrete.eli`.

3D models are not in these files, only their names. Falkonda draws the parts itself.

### CADSTAR

This comes with the next version, 0.7.0 cannot read these files yet.

Falkonda reads the archives of CADSTAR, not the files it saves by itself. In CADSTAR: *File > Export*, with
*CADSTAR PCB Archive* (`.cpa`) or *CADSTAR Schematic Archive* (`.csa`) as the format.

Keep the board and the schematic in one folder: open one of them, and Falkonda finds the other. A library is three files:
the list of parts (`.lib`), its symbols (`.csa`) and its footprints (`.cpa`). Leave them together and drop the list on the
window, or add it with `ecad parts add parts.lib`.

### P-CAD

This comes with the version after 0.7.0.

Falkonda reads the text files of P-CAD, not those it usually saves. In P-CAD: *File > Save As*, with *ASCII Files* as the type,
for boards (`.pcb`) and schematics (`.sch`). Libraries (`.lia`) come from its Library Manager in the same way.

Keep the board and the schematic in one folder: open one of them, and Falkonda finds the other. Add a library by dropping it on
the window, or with `ecad parts add parts.lia`.

Supply pins that a schematic of P-CAD does not show stand below the drawing, each with the name of its net.

## Gerber files and ODB++

This comes with the version after 0.7.0.

Only the files for the factory are left? Drop them on the start screen: a zip, a folder, or one of the files, which brings the others
beside it along. Gerber files with their drill files work, and ODB++, no matter which program made them. You see the board, measure
it and turn it in 3D like any other. If the board is still there, compare it with them instead: [Compare two versions](compare.md).

It becomes a project that you can change. What comes back depends on what the files say:

| | |
| --- | --- |
| Always | Outline, holes, tracks, vias, copper areas, solder mask, printing |
| Only if the files name them | Names of the nets, parts and pins, and values. Newer programs write them, such as KiCad 5 and later, and ODB++ has them |
| Found out, not told | Which copper is one net, and which pads are one part |
| Never | The schematic, and the rules for distances and widths |

Look at these before you order a board from it:

- Which file is which layer is known by what the file says of itself, or else by its name. The notes list it. If the order of the
  inner layers is a guess, they say so.
- Copper areas stay as they are. Filling them again changes them, as nobody knows with which distances they were made.
- Files that are cut off or damaged are read as far as they go, and the notes name each.

```sh
ecad info sent.zip                 # which file is which layer
ecad import sent.zip my-folder     # make a project of it
ecad diff board.kicad_pcb sent.zip # is this the same board?
```

## Keys you know

On the start screen, *Keys and names as in* switches to the keys and words of KiCad, Altium, EAGLE, EasyEDA, OrCAD or
PADS.
