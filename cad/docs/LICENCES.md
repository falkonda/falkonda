# Licences: what is under which, and what a copy that is passed on needs

This is a summary, not legal advice. The duties begin when a copy goes to somebody else, not while the
program is only used at home.

| Part | Licence | Text |
|---|---|---|
| The app: all crates `app*` | GPL, version 3 or any later version | `LICENSE` |
| `kern-*`, from PartScript | Apache License 2.0 | the same text as `crates/app-exchange/LICENCE-cadmpeg.txt` |
| Falkonda's crates, which read circuit boards | GPL, version 3 or any later version | `LICENSE` |
| The kernel, OCCT-Rust | `LGPL-2.1-only WITH OCCT-exception-1.0` | `kernel/LICENSE-LGPL-2.1.txt`, `kernel/OCCT_LGPL_EXCEPTION.txt` |
| The renderer in `renderer/`, a port of Blender's Cycles, with networks of Open Image Denoise | Apache License 2.0; parts under BSD, MIT and Zlib | `renderer/LICENSE`, `renderer/NOTICE`, `renderer/LICENCES-OTHERS.md` |
| `cadmpeg`, which reads files of Fusion 360, SolidWorks, FreeCAD, Rhino, IGES, Parasolid and ACIS | Apache License 2.0 | `crates/app-exchange/LICENCE-cadmpeg.txt` |
| `acadrust`, which reads DWG files | Mozilla Public License 2.0 | `crates/app-exchange/LICENCE-acadrust.txt` |

The GPL was chosen on 27 December 2026, because Falkonda, which began as a port of KiCad, becomes part of
the app. It has to be version 3 or later: the Apache License 2.0 does not go together with version 2.

## The app and Falkonda: GPL

- Every copy comes with the text of the licence, and with the full source of exactly this version or an offer of it from the
  same place. The source includes the scripts that build it.
- Whoever gets a copy may use, change and pass it on under the same licence.

## The kernel: LGPL

Read from the texts in OCCT-Rust at revision bace758: `LICENSE-LGPL-2.1.txt`, `OCCT_LGPL_EXCEPTION.txt` and `NOTICE`.

- **Every copy needs** a clear notice that it uses the kernel (OCCT-Rust, based on Open CASCADE Technology), the text
  of the LGPL, and the kernel's copyright line wherever the app shows its own.
- **Rust builds the kernel into the program.** So the source that comes with a copy includes the kernel with our
  changes (`kernel/patches`).
- The Open CASCADE exception only speaks of material from header files. Rust has none, so nothing here relies on it.
- With the changes in `kernel/patches`, the kernel has a crate `occt-libm`, translated from glibc:
  `LGPL-2.1-or-later`, without the exception. The duties are the same.

## The renderer: Apache 2.0

Every copy needs its three texts from `renderer/`: the licence, `NOTICE` and the licences of the parts by other authors. They go into the package.
"Blender" and "Cycles" are names of others: say what it is a port of, not that they made it.

## The page for the browser

A page that somebody saves holds a piece of our program (built from `crates/app-page`, `app-stage`, `app-joint`, `kern-math` and `ecad-say`) beside their design. **Whoever saves a page may pass it on under any terms,
without source and without the text of the licence**: an exception from the GPL, decided by the owner on 1 January 2027, in `crates/app-page/EXCEPTION.txt`. It holds for saved pages only. The app, and the
source of that piece, stay under the GPL.

We can give it only for our own code. Looked at on 1 January 2027: the piece holds those five crates, all ours (`ecad-say`, the words in every language, was written for Falkonda alone and has nothing of KiCad), icons that were drawn for it, and the standard library of Rust (MIT or Apache 2.0). Nothing of
KiCad, of the kernel, or of the renderer. **Before another crate goes into it, look at its licence**: a test fails when there is one.

## Letters

The program has two typefaces built in, unchanged: Ubuntu Sans and Ubuntu Sans Mono (`crates/app/assets/fonts`), under the
Ubuntu Font Licence 1.0. It allows bundling them with any program, also a closed one. Each copy passed on needs the copyright
line and the text of the licence: `LICENCE-ubuntu-fonts.txt`, which goes into the package.

## Reading files of other CAD programs

`crates/app-exchange` uses the `cadmpeg` crates, version 0.7.19, under the Apache License 2.0. The text goes into the
package. The sample files in `crates/app-exchange/tests/data` come from the same project and are in the public domain
(CC0-1.0).

`acadrust`, version 0.7.0, is under the Mozilla Public License 2.0. It goes together with the GPL. Whoever gets the program must be able to get
the source of `acadrust` itself: it is used unchanged, from crates.io. If we ever change it, our changed files have to be public under the same licence.

## Reading 3D mice

`crates/app-puck` began as the crate `anvil-3dmouse` of AnvilCAD by Jay Proctor, under the MIT licence: its text and copyright line are in
`crates/app-puck/LICENCE-anvil-3dmouse.txt` and go into the package. The recordings in its tests come from `spacemouse` by Johan Nyman
(MIT) and from a description by lordbagel42; they are not part of the program. Windows and Mac read through `async-hid` (MIT).

## Packages from crates.io

Those that read films and sounds: `rusty_h264-encoder` and `-decoder` (BSD-2-Clause), `rust_h265` (MIT or Apache-2.0), `rusty_aac` and `rusty_mp3` (Apache-2.0), `cpal` and `pulseaudio` for the sound card. This is the licence of the
code only. **Patents** are another matter: H.265, and in some countries still H.264, are covered by pools, which ask makers of programs that pack or read them. Nobody was asked; look at it before the program is sold.

`NOTICES.txt` of Falkonda, the program that holds this one and the board app, names every package in it with its notices. Its
`cargo xtask notices` writes that file, and the download carries it. The package of the CAD app alone does not have it yet, so do not
hand that one out.
