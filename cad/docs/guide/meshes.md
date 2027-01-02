# Meshes

A mesh is a body made only of triangles: a scan, a model from the internet, or a file for a 3D printer. Falkonda keeps it as it is, repairs it,
makes it lighter, cuts and joins it, and saves it again.

## Repair a file for printing

1. Press `Ctrl O` and open the file (`.stl`, `.obj`, `.ply` or `.3mf`).
2. On the right, at **It is opened as**, choose **Mesh**.
3. Below it stands what is wrong with it. Red lines on the stage are the rims of holes, orange lines are triangles that run through each other.
4. Click **Repair mesh** in the bar at the top and press `Enter`.
5. Press `Ctrl E` and save it for your printer.

![A mesh with its triangles. The red line is the rim of a hole, and the bar has the tools for meshes](images/meshes.png)

## Solid or mesh?

| | |
| --- | --- |
| **Solid** | has faces and edges. Every tool works on it. Falkonda finds holes and fillets behind the triangles again. |
| **Mesh** | stays as it is, triangle for triangle. Best for scans and figures. |

A file opens as a solid if nothing is lost by it. If it has very many triangles, or no inside, it opens as a mesh. You can switch on the card of the
step for as long as the window is open; later **Mesh to solid** does the same.

## The tools

They come into the bar as soon as there is a mesh. **All tools** always lists them.

| | What it does |
| --- | --- |
| **Repair mesh** | closes holes, turns triangles that face the wrong way, joins what runs through itself, and takes loose crumbs away |
| **Reduce mesh** | leaves fewer triangles: by **Number**, or by **Accuracy**, which is how far they may be off |
| **Smooth mesh** | takes the noise of a scan away; sharp edges stay |
| **Mesh to solid** | gives it faces and edges, with its holes and fillets |
| **Convert to mesh** | makes triangles of a solid |

- **Repair mesh** says what it found and what is left. If something is left, look at the marks: often a small cut or fewer triangles help.
- **Small ones** at **Close holes** leaves large openings open, such as the underside of a scan.
- **Show triangles** draws them on the stage, up to 100,000 of them.
- **Reduce mesh** measures the new mesh against the old one: **Off at the worst place** and **On average**.

## Work on it like on any other body

- **Split** cuts it with a plane, for example to give a scan a flat base.
- **Combine** joins and cuts, also with solids. A new shape that touches a mesh joins it too, and becomes part of the mesh.
- **Move**, **Mirror** and **Pattern** work as always.
- A mesh with holes has no inside. Repair it before you join or cut it.
- **Fillet**, **Shell**, **Hole** and others need faces and edges, so they are not in the bar while there is only a mesh.
- A STEP file, a Fusion or SolidWorks file and a workshop drawing need faces too. Save a mesh as 3MF or STL, or make a solid of it first.

## In a script

`load("scan.stl")` gives a mesh, and `b.repair()`, `b.reduce(5000)`, `b.reduce(off=0.1)`, `b.smooth(0.3)` and `b.mesh(off=0.05)` are the same tools
([Parts from a script](partscript.md)).
