# Draw a circuit

You draw a small circuit from an empty page: a plug, a resistor and a lamp, and then a chip with everything that it needs around it. It takes
about ten minutes. You need no experience.

![A plug, a resistor and a lamp are placed and joined](../pictures/draw-a-circuit.webp)

Whatever you do, `Ctrl Z` takes it back. So click around, nothing can break.

## 1. Place the parts

![Each part is taken from the list and put on the page](../pictures/place-the-parts.webp)

1. Click **New circuit board** on the first page, give it a name and click **Begin**. An empty page opens.
2. Press `A` and type what you look for: a name, a value, or what it does. "Lamp", "usb c" and "10k" all work.
3. Take one from the list with a click, or with `Enter`. It hangs on the pointer.
4. Press `R` if it should stand the other way. Then click where it goes.
5. `Esc` puts the tool away.

Place parts roughly the way the current flows: the plug at the left, what it feeds to the right of it, ground at the bottom. The next person
who reads it will thank you, and that is mostly you, in half a year.

## 2. Join them

![Wires go from pin to pin](../pictures/join-the-parts.webp)

1. Press `W`.
2. Click one pin, then the other. The wire finds its own way around other parts and wires.
3. Join the rest the same way.

A dot shows where wires are joined. Wires that only cross have none, and are not joined.

**Too far away for a wire?** Press `L` at both ends and give both the same name. Wires with the same name belong together, wherever they are.
Names are worth it anyway: they show in the simulation, on the test list and in the check. "MOTOR_ON" tells you more than "Net-(R7-Pad2)".

**A chip with many pins:** select it, press `Ctrl K` and choose **Label open pins**. Each open pin gets a label with its name, such as `PA5`. Then you only give the other end the
same name. Supplies are left out, and nothing is joined by it: two chips with a pin SDA get `U1_SDA` and `U2_SDA`. *This comes after 0.8.1.*

## 3. Say what they are

![The resistor gets its value, 330 ohms](../pictures/give-a-value.webp)

1. Click a part and press `V`. Type its value, such as `330`, `4k7` or `100n`, and press `Enter`.
2. Press `P` for ground and for supplies, such as +5V. Place one wherever it is needed, instead of long wires.
3. Press `X`, then click the pins of a chip that stay open on purpose. The check then knows that you didn't forget them.
4. Press `Shift N`. All parts get their numbers: R1, R2, C1.

A resistor without a value is asked for before the board is made, so nothing gets lost.

## 4. Let Falkonda draw what a chip needs

![A chip is placed, and its capacitor and resistor are drawn around it](../pictures/what-a-chip-needs.webp)

Nearly every chip needs a few small parts around it, and its data sheet says which on page 14. Falkonda knows them.

1. Place a chip and click it.
2. Press `Shift A`. **Application circuit** shows what belongs around it.
3. Take it. The capacitors and resistors are drawn, already wired.

It tells you why each part is there, and how sure it is:

```text
$ ecad around weather-station.kicad_sch
U5 pin 2 VCC: capacitor 100nF to ground
  feeds the short bursts of current that the chip takes; put it right at the pin
  72% sure: 51 of 75 open designs with a pin of this name have it
```

A few more things that it does for you:

- **Connect the power** is offered when a chip takes power but nothing feeds it. It draws one connector for all such supplies, with the
  ground symbols and all wires.
- **A regulator feeds what fits.** Put an AMS1117-3.3 and an ATtiny85 on a page and draw what each of them needs: the chip gets +3V3 from the
  regulator, and a line says so: "U2 runs from U1 (3.3 V)". An ESP32 beside a 5 V regulator is not joined, as it takes 3 to 3.6 V, and
  Falkonda says that too. It knows the common chips from their data sheets. For others it asks you to look, and never guesses.
- **Add its memory** is offered for an RP2040 or RP2350, which starts from a flash chip beside it. One click draws that chip with all its
  lines and parts.
- **Mark all** says of all other open pins of a chip that they stay unused.

## 5. Make it easy to read

1. Press `Shift T`. **Tidy up page** puts parts and wires in good order. What is connected stays the same.
2. Does a name lie over a wire? Click the part and press `O`. **Autoplace fields** puts name and value where they are easy to read.
3. Press `T` for a title or a note, such as "2 A at most".

## 6. Look for mistakes

![A click on a finding leads to its place](../pictures/find-mistakes-in-a-circuit.webp)

Press `F7`. It names pins that are open, wires that end nowhere, two outputs on one wire, and parts without a value. Click a line and you are
at the place.

It also looks for what is allowed but probably wrong: SDA and SCL swapped, a missing resistor at a bus, 5 V at a chip for 3.3 V, or a battery
plug that can be put in the wrong way round.

**When it finds nothing, you are not done yet.** It can't know what you want the circuit to do. Try it: `Shift F11` shows the voltages of the
circuit before there is a board at all, see [Run your board](run.md#a-circuit-before-there-is-a-board).

## Now make a board of it

| Next | With |
| --- | --- |
| Give all parts their usual size | `Shift U`. It asks nothing if all have one already |
| Make the whole board in one go | `Shift F8`, see [Place and route](place-and-route.md) |
| Draw on, over several sheets | [Bigger schematics](bigger-schematics.md) |
| Make a supply from its numbers | [A power supply](power-supply.md) |
| Find a part you can really buy | [Find and buy parts](parts.md) |

Can't find something? `Ctrl K` finds every tool by its name and in your own words. "Make this track wider" works too.

## All keys of this page

| To | Press |
| --- | --- |
| place a part | `A` |
| draw a wire, a bus | `W`, `B` |
| place ground or a supply | `P` |
| name a net | `L` |
| write a text | `T` |
| set a value, a name | `V`, `E` |
| mark a pin as unused | `X` |
| number all parts | `Shift N` |
| draw what a chip needs | `Shift A` |
| tidy up | `Shift T` |

## As a command

```sh
# draw what the chips need
ecad around my-board.kicad_sch --add

# draw a connector for the power
ecad feed my-board.kicad_sch --add

# each open pin of a chip gets a label with its name
ecad label-pins my-board.kicad_sch U1

# electrical check
ecad erc my-board.kicad_sch

# swapped lines, missing pull-ups, levels that are too high, plugs that can be swapped
ecad mistakes my-board.kicad_sch
```
