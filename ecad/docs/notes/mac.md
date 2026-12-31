# Mac

- State: it runs, see "What was tried" below. Only GitHub's Macs so far, no real one. No release, no download, no signature.
- `cargo xtask mac [READER]`, one folder up and on a Mac, makes `dist/Falkonda-Mac.dmg`: `Falkonda.app` for Apple chips and macOS 12, with
  `cad-exchange` beside the program and `ecad` as a link to it (the program is that command under this name). READER is a `cad-exchange`
  built before; building it takes most of the time. What opens with it stands in `crates/xtask/src/mac.rs`, a test compares it with Linux.
- The workflow `mac` tests everything, builds the image and uses it (`crates/falkonda/mac/try.sh`), with pictures. It runs by hand, and on main when
  its file changes, never for a pull request: GitHub has few Macs, and a job that gets none in about 15 minutes is given up. Then ask again.
- **`crates/falkonda/mac/cad.patch`** is what the CAD app needs for a Mac. `cad/` is an exact copy, so it lies beside it and the workflow puts it on.
  Once `cargo xtask cad` brings the change in, delete the file.
- **To see quickly whether code fits a Mac, on Linux:** `rustup target add aarch64-apple-darwin`, zig and `cargo-zigbuild`, then
  `cargo-zigbuild check -p falkonda --all-targets --target aarch64-apple-darwin`. It cannot link there: Apple's libraries are missing.
- **Names of keys:** the code writes them as on a PC, `Ctrl Shift Z`. `ecad-keys` turns that into `Cmd Shift Z` where words are drawn, in both apps.
  Cmd and Control do the same in the program. Cmd H, Cmd M, Cmd Tab and Cmd Space belong to the system, so these keep the name Ctrl.
- **The window** is the one of the CAD app, and what only a Mac needs is in its `mac.rs`: the menu, files opened by the system, the end of the
  program, light or dark, the place of the three buttons. winit (0.30) has the delegate of the program and passes nothing on, so its
  class is given the missing methods while it runs. Undo, cut, copy and so on have the selectors of the system, or the file dialog could not paste.
- Settings are in `~/Library/Application Support`: `cad-app` for the CAD app and the window, `ecad` for boards.
- No program watches over the window (`start.rs`): Metal is the only way to draw, and the system writes reports of crashes itself.
- New versions: nothing is found or put in place yet (`renew::installed` is `None`). It needs a release first, then a way for the image.
- **Without a signature**: the program is signed "ad hoc", with no name. With none at all an Apple chip
  refuses to run it and the Mac calls it damaged. A copy from the net is stopped with "Apple could not verify"; the way around is System Settings,
  Privacy & Security, Open Anyway, within an hour, with the password (Apple's help, read 31 December 2026). Without that needs an account of the
  Apple Developer Program, which costs money each year, `codesign` with its certificate, and `notarytool`.

## What was tried

On GitHub's Mac with macOS 15.8, 31 December 2026, with the patch:

| | |
| --- | --- |
| The image | Builds in 85 minutes, 60 of them `cad-exchange`. It needs no library but the system's. `spctl` refuses it, as it has no signature |
| The window | Menu, Cmd K, the file dialog, full screen, Cmd Q, a board and a part by double click, before and while it runs |
| The command | `ecad new`, `script`, `make`, `draw`; a case around a board without a window |
| Tests, all pass | `cad-exchange`, and the window of the boards (`ecad-app`) |
| Tests, CAD app | 386 of 390 of `app`; 4 fail because "Option" is longer than "Alt" and is cut off in the cards of sketches. `long_drags` of `app-sketch` fails by a last digit, on Linux too with a path changed that little; it is mended in the CAD app |
| Tests, the rest of the boards | **Not finished:** `product::from_two_boards_to_a_cable` of `ecad-cli` never ends there, so nobody knows yet about the crates after it |
| `cargo test` of what joins both | Never got a Mac |

Never tried: a real Mac, a screen with twice as many dots, a trackpad, sound, macOS older than 15, an Intel Mac (not built).
Logging out of the Mac while Falkonda runs is stopped, as it saves and closes by itself first; then log out again.
