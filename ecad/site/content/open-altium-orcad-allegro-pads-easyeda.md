+++
title = "Open Altium, OrCAD, Allegro, PADS and EasyEDA files"
description = "Open designs from Altium, OrCAD, Allegro, PADS, EasyEDA and Eagle for free on Windows or Linux, and save them as KiCad files. No account, no upload."
[extra]
menu = "Open Altium and OrCAD files"
+++

Falkonda opens designs from other programs and turns them into KiCad projects. It is free, and you need no licence of the other program. Nothing is uploaded, and your old files are not changed.

## What it reads

| From | What |
| --- | --- |
| Altium | Boards, schematics, whole projects, libraries |
| OrCAD | Schematics (`.dsn`, `.opj`) and boards from version 16 on |
| Allegro | Boards from version 16 on |
| PADS | Boards saved as text (`.asc`) |
| EasyEDA | Standard and Pro |
| Eagle | Boards, schematics and libraries, also the old binary files |

The [guide](@/docs/import.md) has the list of the newest version.

## How

1. [Install Falkonda](@/docs/install.md).
2. Drop a file, a zip or a whole folder on the first page.
3. Read what Falkonda says about the import. It is kept in `import-notes.txt`.
4. Compare the result with the original.

Or with a command:

```sh
ecad import design.zip my-folder
```

Every design becomes a project of its own, and its libraries become yours. The new files are in the format of KiCad 10.

## Look closely before you order

- What could not be read stands in the notes. Nothing is left out silently.
- Files from before version 16 of Allegro and OrCAD boards are not read.
- Libraries of OrCAD (`.olb`) could not be tried with real files yet.
- Of Altium, `.LibPkg` and `.DbLib` files, and files of Protel 99, are not read.

Then go on as with any other board: [route it](@/kicad-autorouter.md), [check it](@/docs/check.md) or [make a case for it](@/case-for-a-kicad-board.md).
