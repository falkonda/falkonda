# The first board of a beginner

State: 31 December 2026. Three boards were made by hand in the real window, only by what the screen says: no notes, no keys that
the screen doesn't name, no command line. A stumble is a place where one is stuck, clicks wrongly, reads a word that nobody
explains, or is told that all is well when it isn't. Do the same again after each large change of the window.

| Board | Clicks before | After | Stumbles before | After |
| --- | --- | --- | --- | --- |
| Blinking light, with the course | 93 | | 11 | |
| Room sensor: ESP32, USB-C, 3.3 V supply, DS18B20 | 63 | | 15 | |
| Driver for two motors: DRV8833, plugs | 36 | | 5 | |

One more stumble was at the start: the window was larger than the screen. Before, all three passed KiCad 11, and two of them could never
have worked: the ESP32 had no way to get a program in, and the driver had no plug for a motor. That is the lesson of it: **a
check that finds nothing says nothing about whether a board does its job.**

## What was mended, the worst first

- **"Connect the power" joins what is on the page** (`ecad_helper::feed`, `ports.rs`, `rail.rs`, `ecad_roles::supply`). It drew one more
  plug and left the ground of the ESP32 open, as pins on top of each other were counted wrongly. Now a USB plug, a regulator and a chip find
  each other in any order (`crates/blocks/tests/supplies.rs`).
- **Plugs with one click** (`ecad_helper::plugs`): each motor of a driver, what steers it, and the way in for a program. Tables of what
  a chip needs: `ecad_roles::program` (16 families of processors) and `ecad_roles::driver`. "Mark all as unused" leaves those pins out.
  Tips: `no-program-way`, `asleep`, `own-voltage`.
- **"Place the parts" works on a board that is still empty**: it takes over the schematic first.
- **Making the files saves the design.** "You made it" stood there while the files on the disk were empty.
- **Values that cannot be are told** (`unfit-value`): 330 at a capacitor, 10u at a resistor. A course offers its value typed in (`do: value`,
  goal `sized`), and one far from it does not finish the task.
- **Parts around a chip** are offered on the card with two buttons, not in a message that goes away. New rules: VCP and VINT of motor drivers,
  the pull-up of 1-Wire sensors, current sense pins to ground.
- `SLEEP` and `STEP` hold the letters EP and counted as a pad to ground, so what a driver needs was wrong.
- The main button of the step card is always at its right end, so a second click hits it again. "Draw an edge" had taken its place.
- A part clicked onto the ring of a course goes beside the pin, where there is room (`free_beside` in `parts.rs`). A power symbol turns away from
  the part. A chip hangs at the pointer only once, resistors go on.
- "Draw a wire" keeps the view and begins at the pin. A wire to a pin marked as unused takes the mark away. An offered wire goes to the
  nearest place of its net, not across it. A supply pin on a net with a name is no quarrel of names.
- A page with little on it opens close up (`Document::first_view`); `Home` still shows all of it.
- The search of parts finds blocks: "usb c", "usbc" and "USB-C" are one. The chooser has a button that takes the part.
- What a via is stands above the layouts. The last step of a course offers to try the board before one pays for it.

## Kept in mind

- A course that says `joined` with two pins of one part means these two (`are_two_pins`). With "any pin of the capacitor" its ground was offered.
- The way in for a program is told only if nothing is on the pins and nobody marked them on purpose.
- Tests of the window that click at places in millimetres need `sees_the_page` first where a page holds little.

## Left

- Parts from the schematic that lie in a heap count as placed once an edge is around them. One no longer gets there by a wrong click.
- Names can lie over each other where many small parts stand around a chip.
