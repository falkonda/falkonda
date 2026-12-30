# Files, printing and saving

## Open a file

**Open a file** on the first page, `Ctrl O`, or drop the file on the window.

| | |
| --- | --- |
| Falkonda | `.cad` |
| Any CAD program | STEP: `.step`, `.stp` |
| Fusion 360 | `.f3d`, and `.f3z` for an assembly with linked designs |
| SolidWorks | `.sldprt`, and `.sldasm` for an assembly: keep its part files beside it |
| A circuit board | `.kicad_pcb`, gets [a case](case.md) |

A STEP file has exact faces, but no steps. From Fusion 360 and SolidWorks, Falkonda also takes over what it understands of the steps. What it cannot take over it says, and shows as an exact piece or the exact solid of the file, or as a surface if the file has no closed solid. A SolidWorks part that is only a mesh of triangles becomes a solid with flat faces. The shapes show first; the steps follow by themselves, and you can look around or change something until then. An assembly opens [as an assembly](assemblies.md#files-of-other-programs).

## Export a part

Click **Export**, or press `Ctrl E`, and choose what it is for:

| | |
| --- | --- |
| **3D printing** | 3MF, with names and colours |
| **An older slicer** | STL, only triangles |
| **Another CAD program or a machine shop** | STEP, exact |
| **Fusion 360** | F3D |
| **SolidWorks** | SLDPRT |
| **A workshop drawing** | PDF or DXF, with sizes and tolerances: [Workshop drawings](drawings.md) |
| **A picture** | PNG of what you see; better ones are made on the page [Picture](pictures-and-videos.md) |
| **Backup or Git** | the steps as text |

## Print a part

1. Look at **Checks** on the right. Is it closed? Is the thinnest wall at least as thick as your printer can make, often 0.8 mm?
2. **Export**, **3D printing**, **Save file**.
3. Open the file in the program of your printer and slice it there.

**Put it on its best side** lays the part so that it needs little support. **Finest** is only worth it for large round shapes.
Measure a printed part before you print ten: every printer is off by a little.

## Order a part

Give a machine shop the STEP file and a [workshop drawing](drawings.md) as PDF. The STEP file has the colours of bodies and faces. The drawing says what it cannot: the material and its finish, which holes get a thread, and
which sizes have to be exact.

## Saving

There is nothing to save by hand. Each change is kept a moment after you make it, on this computer and nowhere else.

- **Where:** **Settings**, **Files**, **Open the folder**. Copy that folder to have a backup.
- **Another place:** `Ctrl Shift S`.
- **An earlier version:** `Ctrl H`. The last 30 are kept.
- **Deleted by mistake:** **Deleted** on the first page keeps projects for 30 days.

A circuit board is a KiCad file in a folder you chose. It is saved when you say so, with `Ctrl S`.
