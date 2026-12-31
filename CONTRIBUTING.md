# Contributing to Falkonda

Thank you for helping. From the quickest to the longest:

- **Report what is wrong.** [Open an issue](https://github.com/falkonda/falkonda/issues/new/choose), whatever part of Falkonda it is about, with what you did, what you expected and what
  happened. Issues are public, so only attach designs that may be seen.
- **Say what was hard to find or to understand.** That counts as a bug here.
- **Send a change.** For more than a small fix, open an issue first, so that two people don't do the same work.

## Where a change belongs

| It is about | Send it to |
| --- | --- |
| circuit boards alone, `ecad/` | here. [How to build and test only them](ecad/CONTRIBUTING.md) |
| the script for 3D parts | [PartScript](https://github.com/falkonda/PartScript) |
| the kernel for 3D shapes | [OCCT-Rust](https://github.com/Thrivima-Labs/OCCT-Rust) |
| the 3D parts, `cad/` | here. We take it into the CAD app's own repository, and it comes back from there with the next update |
| both together, the installer, the download | here |

## Rules

- **Rust for everything**, scripts included.
- **A feature counts once a beginner finds it on the screen.**
- **No copied data.** Only add models or test files whose licence allows it, and say where they are from. After a change of packages,
  `cargo xtask notices` writes their licences into [NOTICES.txt](NOTICES.txt).
- A change brings a test that would have caught the bug, or that shows the feature works.

What you send is under the licence of the folder it goes into: the GPL 3 or later, for `cad/renderer` the Apache License 2.0, for
`cad/kernel/patches` the LGPL 2.1 with the Open CASCADE exception.
