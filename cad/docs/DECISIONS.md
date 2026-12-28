# Decisions so far

Made from 22 to 27 December 2026.

| Decision | What it means |
|---|---|
| **Kernel and app are two projects** | The kernel is a library with which others can make CAD programs too. Nothing made for this app goes into it: no windows, no names, no app settings. What the app needs from it becomes a general, documented setting that any program can use. |
| **The kernel is OCCT-Rust** | Thrivima's port of Open CASCADE, improved by pull requests. The earlier own kernel is stopped. |
| **The scripting language belongs to the app** | Not to the kernel. That is why its crates are here. |
| **All in one program** | Modelling, simulation, realistic pictures and mesh work together, like Fusion. The data model and the interface are planned for all four from the start. |
| **Concept of the interface first** | A complete clickable concept comes first. The real app is built only after it is approved. Approved on 24 December 2026: `concept/` is the specification of the app. |
| **Rust with `wgpu`** | One native program drawn by the graphics card, no browser engine. |
| **Windows and Linux first** | GitHub builds and tests both at every change of the code. Mac comes later; nothing is chosen that shuts it out. |
| **Cycles for final pictures** | Blender's renderer gets ported to Rust, in a project of its own: [falkonda/Falkonda-render](https://github.com/falkonda/Falkonda-render). Open CASCADE's own renderer is not used. While a part is turned, the app draws it itself with `wgpu`; Cycles is loaded only for the final picture. In the app since 27 December, see [APP.md](APP.md), "Pictures". |
| **Own server for teams** | People can host it themselves and work together as in Fusion, without anybody else's cloud. |
| **Updates get a signature** | The app asks once whether to look for updates and is to trust only our own signature, never the server. The signature is not built yet. The signing keys are never in a repository, on a build machine or in a chat. The rules are in the concept's `DESIGN.md`. |
| **Fusion as the model** | Its mouse, keys and words are the default. |
| **The app is open, under the GPL** | Version 3 or later, chosen on 27 December 2026. Reason: Falkonda, the program for circuit boards, becomes part of the app, and it began as a port of KiCad. See `LICENCES.md`. |
| **The name is Falkonda** | This program alone is Falkonda CAD, the one for circuit boards Falkonda eCAD, both together Falkonda. Only the logo of Falkonda is used, one per window; its orange stone colour is used for nothing else. The command `cad-app`, the crates and the files keep their names. |
| **Boards come in through a case** | The first thing the app does with a circuit board is a case around it, with the real parts inside. The app uses the crates of Falkonda; Falkonda knows nothing of the app. |
| **Strength and heat are our own** | One part, or bodies that touch, at rest: strength, bending, warmth, and warmth that bends. No mesh to make and no other program. Every answer says how far it can be trusted, and none says that a part is safe. Not yet: buckling, vibration, wear by loads that come and go, parts that slide on each other. |

## Still open

- Which mesh tools.
