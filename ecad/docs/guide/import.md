# Designs from other programs

You have boards already, made in another program. Bring them over: parts, tracks, rules and libraries come along, and your old files are never changed.

![The first page of Falkonda, where files and folders can be dropped](../pictures/start-screen.webp)

## KiCad

Falkonda works on KiCad's own files. Open a `.kicad_pro`, `.kicad_sch` or `.kicad_pcb`, and go on in either program.
What Falkonda does not understand, it keeps and writes back. For files of KiCad 5 and older: `ecad convert FILE`.

## Altium, Eagle, EasyEDA, Allegro, OrCAD, PADS, DipTrace

1. Drop a file or a whole folder on the start screen, or press **Bring over a folder**.
2. Every design in it becomes a project, and its libraries become your own.
3. Press `F7` in each of them, and compare the result with the original before you order.

**Try it with your whole folder,** not only with one design. Then the parts that you made over the years are in the search of `A`.

As a command: `ecad import design.zip my-folder`.

### PADS

*Boards as text come in with 0.7.0. The rest comes with the next version.*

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

*Comes with the next version.*

Boards (`.dip`), schematics (`.dch`), libraries of parts (`.eli`) and of footprints (`.lib`), as DipTrace saves them. Its export as
XML is not read, so take the file itself.

Keep the board and the schematic in one folder: open one of them, and Falkonda finds the other. A schematic alone brings its
footprints along. Add a library by dropping it on the window, or with `ecad parts add discrete.eli`.

3D models are not in these files, only their names. Falkonda draws the parts itself.

## Keys you know

On the start screen, *Keys and names as in* switches to the keys and words of KiCad, Altium, EAGLE, EasyEDA, OrCAD or
PADS.
