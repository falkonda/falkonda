# Screen readers, and colours for all eyes

The crate `access` (`crates/access`) is the base for both apps. It draws nothing and knows no page.

| | |
| --- | --- |
| `Thing` | what a screen reader is told of something in the window: what it is, its name, its value, whether it is chosen, open, greyed or wrong, its place, what hangs in it |
| `Ask` | what comes back: press, focus, menu, show, write, set, more, less, move the caret |
| `colour` | how a colour looks without the cones for red, green or blue (Machado, Oliveira and Fernandes 2009), how far two colours are apart (Oklab, 0 to 100), contrast by WCAG 2 |
| `tree` (feature) | turns the things into a tree of AccessKit, and its requests into `Ask` |
| `window` (feature) | `Voice`: the adapter for a window of winit |

## Traps

- `Voice::new` wants a window that was never shown. Make it with `with_visible(false)` and show it afterwards, or the program stops.
- Build the things only when `Voice::listens()` says that somebody does. Otherwise it is work for nothing in each frame.
- The ids have to stay the same from frame to frame, or the reader begins anew each time.
- What is said by itself (`loud`) has to be a thing that stays; a new one with each message is read twice by some readers.
- `least_apart` finds the worst of all kinds of eyes. From about 10 on a thin line is told from another without looking twice. Words on a
  light ground need a contrast of 4.5, which leaves little room: 7 is what such colours reach, so a sign stands beside them.

## State

- On Linux tried with a real window over AT-SPI 2: names, roles, states, focus and pressing arrive.
- Not tried: NVDA and Narrator on Windows, VoiceOver on a Mac.
- The board app does not use it yet. What it needs: a list of `Thing` from its window, an answer to each `Ask`, and a walk by keyboard that
  fails when a button has no name or can be reached only with a mouse. A test that looks after every command of every other test finds the
  most: it is a few lines in the helper that all of them use.
