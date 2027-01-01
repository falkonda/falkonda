# Better for the factory

These three tools are for boards that are made in numbers, or that carry very fast signals. They keep a board flat in the oven, let a machine test each one, and take away the
ends of holes that send an echo. For your first five boards, skip this page.

![Dots of copper fill the empty places of a layer](../pictures/copper-evenly.webp)

## Copper spread evenly

Where a layer has little copper, two things go wrong. In the bath that makes copper thicker, lonely tracks grow more than they should. And a board with much copper on one side and
little on the other bends in the oven. Dots of copper that touch nothing help against both, and they cost nothing.

1. Finish the tracks and the copper areas first. Then open **Make** and take **Copper balancing**.
2. The list says how much of each layer is copper. 40 to 60 % is best, and a full ground is fine. Layers that need more are ticked already, with what the dots bring.
3. Click a layer to see it: the stronger the colour, the more copper is around that place. White is where dots will be.
4. The button at the bottom right adds them. `Ctrl Z` takes them back, and so does **Take them away**, also later.

Dots keep away from tracks and pads, three times as far as a line is wide from fast lines, 10 mm from antennas, and out of the gap between circuits that are isolated from each
other.

**Ask your board house first,** if you order many boards. Some add dots of their own and want to know if you did. Set their numbers under **Numbers as my board house wants them**.

In boards of KiCad 11 the dots are areas: they go around whatever you change later. In older files each dot is drawn and stays where it is, so add them last, and after a change
**Renew the dots**.

## Places for test probes

![Needles reach the nets of a board, and new spots are added for the rest](../pictures/test-probes.webp)

A factory can test each finished board with needles: they touch its nets and measure whether all is soldered and nothing is shorted. A net that no needle can touch stays untested.

1. Finish the tracks first. Then open **Make** and take **Test points**.
2. Choose who tests. **A frame of needles** touches all nets at once, in seconds, but it is made and paid for this one board. **Flying needles** touch a few at a time. That takes
   minutes for each board and needs no frame.
3. Look at the picture and the list: how many nets are reached, and why not the others.
4. The button at the bottom right adds new spots: bare copper where nothing can be touched yet, with a short track or a via if one is needed.
5. **Save the list** writes all needles with their places into `my-board-probes.csv`, for whoever builds the frame.

**Which one?** For some dozens of boards the flying needles. A frame pays from some hundreds on.

Good to know:

- A frame mostly touches the back. **The front** and **Both** are there too, but a frame for both sides costs more.
- Lines with an impedance and fast pairs get no new spots, as those would harm the signal.
- To leave out nets, select them on the board before you open the page.
- Test houses differ. Ask yours for its smallest spot and its distances, and set them under **Distances as my test house wants them**.
- For a frame, plan two holes of 3 mm without copper in opposite corners. The page tells you if they are missing.

## A test frame to print yourself

*Comes after 0.8.0.*

![A test frame is made for a board, and the page lists what it finds](../pictures/test-frame.webp)

For ten or fifty boards you can print a frame at home. Needles below the board touch its nets, a lid presses it down, and a Raspberry Pi Pico says good or bad in two seconds.

1. Open **Make** and take **Test points**. Add the new spots before you order your boards.
2. Press **Make a test frame**. A folder beside your board gets everything.
3. Open `BUILD.md` there. It says what to buy, what to print and how to put it together.
4. Solder the wires as `wires.csv` says. `wires.svg` shows all needles from below, with their numbers.
5. Hold BOOTSEL on the Pico, plug it in, and drop `tester.uf2` on it.

Then lay a board in, close the lid and press the button. Green is good, red is bad. A serial terminal says which net is wrong:

```text
BAD +3V3: 0.000 V, should be 3.090 to 3.509
```

Good to know:

- **It doesn't find everything.** On our five demo boards it found 163 of 255 faults. It sees wrong voltages, not a chip that is dead or a clock that stands still. The page lists what it misses on yours.
- Nobody has printed one of these frames yet. Try one sleeve in the plate first. Too tight? `--wider 0.3` makes the holes wider.
- Use a supply that limits its current. The frame looks for shorts before it switches the power on.
- Boards for the mains or with more than 60 V get no frame.
- Test before the program is in the chips, or add `--programmed`. Their pins are then told and not judged.

## Holes drilled back

A via goes through the whole board. If a signal comes from the front and leaves on the third layer, the rest of the hole hangs on it like a dead end. Fast signals come back from that
end as an echo. The board house can take it away with a second, slightly wider drill from outside. That makes the board 5 to 10 % dearer, so do it only where it helps.

1. Finish the tracks first. Then open **Make** and take **Backdrilling**.
2. Look at the speeds in the list and set those that yours have. A board does not say them: PCI Express runs at 5 Gbit/s as well as at 32.
3. The picture shows which holes are worth it, and where a drill has no room. The list says why.
4. The button at the bottom right drills them. `Ctrl Z` takes it back, and so does **Leave all holes whole**, also later.

**When you need it:** below about 8 Gbit/s the answer is nearly always that no hole needs it.

Good to know:

- Each signal is worked out with and without the end. If it gets no better, the hole stays as it is.
- Both lines of a pair are drilled or neither, as they have to stay alike.
- To choose nets yourself, select them on the board before you open the page.
- The files for the board house then have one more drill file for each depth. Ask it for its numbers first, and set them under **Numbers as my board house wants them**.
- Files from before KiCad 10 don't know such holes, so the board becomes a file of KiCad 10.

## As a command

```text
$ ecad balance my-board.kicad_pcb
  Front        8 % copper, which is little
  Back        77 % copper, which is a lot
Front: 2091 squares of 1 mm, 0.5 mm apart, bring it from 8 to about 34 %

$ ecad probes my-board.kicad_pcb
Needles reach 353 of 371 nets, 95 %
  360 needles: 213 on pins, 147 on new spots

$ ecad backdrill my-board.kicad_pcb --speed 16
4 holes drilled from B.Cu to In3.Cu, 0.4 mm wide
/PCIE_TX0_N: at 16.0 Gbit/s it stands 0.48 mm
  15,21  1.42 mm beyond In2.Cu: 0.50 mm at most after drilling to In3.Cu
```

That only shows it, and `--write` does it.

| Command | More |
| --- | --- |
| `ecad balance` | `--layers`, `--goal`, `--size` and `--apart` choose for yourself |
| `ecad probes` | `--list probes.csv` writes the list, `--flying` is for needles that fly |
| `ecad frame` | `--front` has the needles at the front, `--needles long` is for tall pins, `--without` leaves nets out. *After 0.8.0* |
| `ecad backdrill` | `--none --write` takes it back |
