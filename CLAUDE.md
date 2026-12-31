# Falkonda, both apps in one

One window: circuit boards (`ecad/`) stand as tabs in the CAD app (`falkonda-cad`), so that a board and its
case shape each other. This repository is public: no personal details in commits, pull requests or files.

## What lies where

| | |
| --- | --- |
| `cad/` | An exact copy of the repository falkonda-cad, without `concept/`, `parked/` and `.github/`. **Change nothing in it.** Changes are made there and come in with `cargo xtask cad`. Only its `Cargo.lock` is ours: it goes by `ecad/`, where the CAD app takes its boards from (`../ecad`). |
| `ecad/` | The circuit boards. This is where they are worked on: a build of its own with its own rules, start with [ecad/CLAUDE.md](ecad/CLAUDE.md). Until 31 December 2026 it was the repository falkonda-ecad. |
| `NOTICES.txt` | Everybody whose work is in the download. `cargo xtask notices` writes it, `cargo xtask check` says if it is old. |
| `crates/falkonda` | What joins them. `board.rs`: a board in a tab (`Guest` of the CAD app, on the board app's `Desk`). |

The direction is always board app, CAD app, this one. The CAD app knows only that there can be guests, the board app only
that it can be inside of something. What both need belongs into one of them, never as a copy into this repository.

## Rules

- What comes in with `cargo xtask cad` becomes public here. Read `git diff --cached cad` for names, folders and private links before you commit it.
- Rust for everything, scripts too.
- Three builds, each with a `Cargo.lock`: this folder, `cad/` and `ecad/`. New packages in `ecad/` change all three: `cargo tree` in each, then `cargo xtask notices`.
- This repository names its contents by SHA-256. Cargo can't take it as a dependency by git, so its parts name each other by path.
- Nothing that works in one of the two apps may be lost here.
- A beginner has to find every feature on the screen.
- `cad/kernel/setup.sh` once after cloning, as for the CAD app itself.
- Everything that is not about both at once is fixed in the app it belongs to.

## Trying and shipping it

- `falkonda --do "open board.kicad_pcb; click Make a case; wait 500; shot case.png; words"` uses it without a window
  (`--help` lists the words). `CAD_HOME`, `XDG_STATE_HOME`, `XDG_DATA_HOME` and `XDG_CONFIG_HOME` keep it away from your own settings.
- The real window works on a screen without a monitor too: Xvfb with a window manager such as openbox, and xdotool for hands and
  keys. Mistakes with focus, keys, OpenGL and a crash show only there.
- Started from a menu, one process watches over the one with the window and tries other ways to draw (`ecad_app::start`). In a
  terminal there is no watching.
- `cargo xtask package` makes the download, for glibc 2.28 and newer; it needs `zig` and `cargo-zigbuild`. The workflow `release`, started by hand, makes
  both downloads and the command `ecad` alone on GitHub, tries them, and puts them into a draft of a release with `docs/release-notes.md`; publishing it makes the tag. `cad-exchange` takes an hour of it; it can be given to the command if nothing it is
  built from has changed: the kernel, `app-exchange`, `app-engine`, `app-doc`, `app-case`, `app-sketch`, `app-stage`.
- `cargo xtask mac`, on a Mac, makes `Falkonda-Mac.dmg`. Nobody tried it on a real one: [mac](ecad/docs/notes/mac.md).
- New versions (`renew.rs`): the releases of this repository, checked, put in place by the installer, and
  taken back if no window ever shows. The engine is `ecad-renew`, its note is [renewing](ecad/docs/notes/renewing.md); the page is
  `app::renew` of the CAD app. A release needs the tag `v` and the version of `Cargo.toml`, and the file as `cargo xtask package` names it.
  To try it: `ECAD_RENEW_FROM` and the example `pretend` there.
- 3D parts, circuit boards or both: the setup of Windows asks, else the first start. The answer lies as one word in the file `chosen` beside the
  program (`chosen.rs`) until the first window reads it; what then shows is up to the CAD app (`uses.rs` there). Everything is always
  installed. `before` in that file is an update of a program with both, which changes nothing. The workflow `setup` tries the setup alone.
- Who had the app for circuit boards alone gets this one as its new version: the last release of falkonda-ecad holds the files of a release from here,
  as `ecad-linux.tar.xz` and `Falkonda-Setup.exe`. On Linux `install.rs` notices that it lies in `ecad/next`, and leaves a link in the place of the old program.
  The old program stays in `ecad/before`: it comes back by itself if this one shows no window at its first start, by `ecad upgrade --back`, and by removing
  this one. On Windows both have one folder, and there is no way back but the old setup. `cargo xtask last-ecad v0.8.0` makes that release out of a
  public one and publishes nothing. The workflow `move` lets the real 0.2.0 on Windows renew itself to it before that. After it no other release may follow there, as the old program takes the newest.
- The installer (`install.rs`) needs no password. It hides the menu entries of the two apps from before and `--remove` brings
  them back. Settings and projects are those of the two apps, in their own places.
