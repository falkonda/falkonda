# The first board of a beginner

State: 31 December 2026. Three boards were made by hand in the real window, only by what the screen says: no notes, no keys that
the screen doesn't name, no command line. A stumble is a place where one is stuck, clicks wrongly, reads a word that nobody
explains, or is told that all is well when it isn't. Do the same again after each large change of the window.

| Board | Clicks before | After | Stumbles before | After |
| --- | --- | --- | --- | --- |
| Blinking light, with the course | 93 | 82 | 11 | 1, mended since |
| Room sensor: ESP32, USB-C, 3.3 V supply, DS18B20 | 63 | 19 | 15 | 0 |
| Driver for two motors: DRV8833, plugs | 36 | 10 | 5 | 1, the same one |

Clicks are counted from "New board" to the files for the factory. After: KiCad 11 finds 0 errors and nothing open on all three; it only notes 9, 19 and
8 times that its own library isn't installed on that computer (`lib_footprint_issues`).

What these numbers don't say: whoever walked knew the program, so a real beginner stumbles more often. All three were
walked several times between, and 4, 7 and 3 more stumbles were found and mended on the way; the last walk was from the start each time.
The one left in the last walk of the lamp and of the driver was the missing names of the parts, see below. Its course asks for each part and each wire on purpose, so it stays long.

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

- **A chip that needs less than there is gets its supply by a click**: "Draw a 3.3 V supply" stands there instead of a connector
  (`Source::missing`). A net named by a regulator inside a block is joined on the sheet where the net is.
- **The motor driver got wrong capacitors**: 100 nF at VINT and none at VCP. Now those of its data sheet, and AISEN and BISEN go to ground,
  not to the plug.
- After a wire the smaller chip at its ends is looked at again, so the pull-up of a DS18B20 is offered. Declined ones stay declined.
- Pins that decide how a chip starts (IO2, IO8, IO9 ...) are explained and come last (`ecad_roles::program::decides_start`, tip `start-pin`).
- The main button stands at one height, however long the text beside it is.
- "Usual parts" leads to all parts. A ready block is called "Ready circuit" in the chooser.
- **Small boards had lost the names of their parts.** If a quarter of them found no good place, none was printed: 3 of 9 on the blinking light, where
  one solders by hand. Up to 12 small parts on a side now each name that fits is printed (`FEW` in `crates/arrange/src/names.rs`): 7 of 9 there, 7 of 8
  instead of 5 on the motor driver.
- **Tools were found by the names of experts only.** Of 26 plain phrases ("does it work", "my board does not work") 7 led nowhere or too far down.
  Now each tool has plain words in `origin.rs`. 20 more phrases, written before looking: 15 were in the first three at once, the rest is mended.
  All 46 are a test (`a_beginner_finds_the_tools_by_plain_words`). All tools with a function key stand in "All tools" with name and key.

## Kept in mind

- A course that says `joined` with two pins of one part means these two (`are_two_pins`). With "any pin of the capacitor" its ground was offered.
- The way in for a program is told only if nothing is on the pins and nobody marked them on purpose.
- Tests of the window that click at places in millimetres need `sees_the_page` first where a page holds little.

## Left

- Parts from the schematic that lie in a heap count as placed once an edge is around them. One no longer gets there by a wrong click.
- Names can lie over each other where many small parts stand around a chip. Also the signs of two supply pins side by side on the page.
- A pull-up that is only useful (FAULT of a driver) is offered in the panel of the part, not on the step card.
- Two plugs for motors are both printed "MOTOR"; which is which says only J2 and J3.
