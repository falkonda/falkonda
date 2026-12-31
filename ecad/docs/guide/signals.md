# Fast signals and radio noise

A slow signal goes through any track. A fast one doesn't: it comes back from open ends, talks to its neighbours, and turns a track into an antenna. This page
shows how to see that on the screen, and what to do about it.

![The current of a fast signal goes out, and comes back in the copper below it](../pictures/returns.webp)

**Do you need this page?** If there is USB, a radio, a memory chip, Ethernet or a processor above about 50 MHz on your board, yes. For a lamp, a relay or a
sensor with I2C, no.

What counts is not how often a signal changes, but how quickly. A line that switches once a second with a modern chip can still be a fast one.

## Where the current comes back

*Comes with the next version.*

Every signal needs a way back. Fast currents come back in the copper right below their track. A gap there sends them around it, and signal and way back
become an antenna.

1. Open *Check → Return current path* (`Shift F12`). The worst signal of the board is shown first.
2. The dots show the signal going out and its current coming back. The glow has the colour of the layer it flows in.
3. An orange mark is a gap that does harm, a grey one is harmless. Click on its line in the panel to look there.
4. The panel says what cuts the copper and what helps. If Falkonda can repair it, there is a button for that.

Click on any other track to see its current. *If it were slow* shows how different a slow current flows: it takes the short way, a fast one stays below its
track.

**What you can take from this for every board:** keep the ground below fast tracks whole. A single track across it on the back is enough to spoil it. When a
signal changes its side, put a ground via beside its via.

It is worked out from the copper as it is filled now. What happens inside the chips it can't know.

## Does the data arrive, and how loud is the board?

![A list of fast signals, and the noise of the board against the limits](../pictures/radio-noise.webp)

1. Open *Check → Signal integrity and EMC* (`Shift F7`). It takes 10 to 30 seconds.
2. Say how fast your signals are, where the list asks. The board alone doesn't tell.
3. Read what it says for each line: whether a clock rings, whether fast data arrives, and which small resistor calms it.
4. The curve shows how loud the board is next to the limits of FCC and CE. Click a peak to see where it comes from.

**This is an estimate, never a pass.** Only a test house can say that. It can be up to 10 dB off either way, so use it to see what is loudest and to compare
two versions of a board.

**What helps most, in this order:** a whole ground below, short tracks for clocks, a resistor of 22 to 47 ohms right at the chip that sends, the slowest
edges that the program can set, and a filter where a cable leaves the board.

## Noise on the supply cable

*Comes with the next version.*

A switching supply takes its current in blocks. What its capacitors don't deliver comes through the cable, and disturbs whatever else hangs on it.

1. Click **Simulate** at the top, then **Conducted emissions** (`Alt F10`). It shows how loud the cable is, from 150 kHz to 30 MHz.
2. Choose whose limit counts: homes, offices or cars.
3. Look at the filters it offers. They are the smallest ones that are enough, with values and footprints.
4. Click **Draw it into the schematic**. The filter goes between the plug and the supply. `F8` brings its parts to the board.
5. Place them at the plug, as far from the converter as it says. A filter that is too near is jumped over by the field.

> An estimate, never a pass. Against published measurements it was 3 to 11 dB off in the mean. Only a laboratory can tell.

## Pairs, side by side

*Comes with the next version.*

![A curve shows how far one line of a pair is behind, from chip to chip](../pictures/pairs.webp)

Fast plugs such as USB 3, HDMI and PCI Express send each signal over two lines. Both have to arrive together, and run side by side all the way. In a bend the
outer line falls behind.

1. Open *Check → Differential pair check* (`Alt F7`). The worst pair is shown first. Click on any track to see its pair.
2. The curve shows how far one line is behind. Point at it to see the place on the board.
3. Click **Mend it where it happens**. Small teeth on the line that is ahead put both side by side again. If a rule of the board stops it, you can do it
   anyway.

**The glass in the board:** boards have woven glass inside, and a line over a thread is slower than one between two. The panel says how much that can be.
**Lead it in a slight zigzag** makes it small, and so does a tick at **The factory turns the board**. Say the turn in your order too: some factories want more
money for it.

At the end of the panel you choose how fast the signals are, and the material, the glass and the copper of the board. What the glass does is an estimate:
nobody knows where its threads will lie under your pair.

**When it matters:** from about 5 Gbit/s. USB 2 forgives nearly everything.

## Measure an antenna before it exists

**Network analyzer** (`F12`) does what the expensive box in a laboratory does, on the board on your screen.

1. Press `F12`. It finds antennas made of copper and coils for NFC by itself, and calculates for 15 to 60 seconds.
2. Read the frequency of its best match. "It is too long for this band. Make it about 4 % shorter" tells you what to do.
3. Take the small parts that it names, the match, and put three places for them beside the antenna.
4. For a fast line, click its pad to see what comes back, and a second one with `Shift` to see what gets through.

Hold a piece of the board free below and around every antenna: `Shift O` draws a [keepout area](by-hand.md#keep-an-area-free).

A match can't be promised on a small board, as a cable or a hand on it is part of the antenna. Take the values as a start and leave the places on the board.
When you have the first board, measure it and drop its file on the page: both curves lie over each other.

## Layers and impedance

Falkonda chooses the number of layers and says why, under **Copper layers** at the side of the window: "2 layers are best: every connection fits, and nothing
on this board needs more." If a signal needs a certain impedance, the width of its track follows from the layers.

**Take four layers:** they cost more than two, for a few small boards not by much, and make nearly everything on this page easier: one layer inside is a whole ground. For a board with a radio
or USB 3, begin with four.

## As a command

```sh
ecad returns board.kicad_pcb                  # signals whose way back does harm, and what to do
ecad returns board.kicad_pcb SPI_SCK          # one signal, more exactly
ecad advice board.kicad_pcb                   # tips about signals, power and noise
ecad eye board.kicad_pcb                      # what the receivers of fast signals see
ecad noise board.kicad_pcb                    # what a test house would hear
ecad pairs board.kicad_pcb                    # pairs with a line that is behind, and where
ecad pairs board.kicad_pcb --mend             # put them right there
ecad pairs board.kicad_pcb USB3 --zigzag      # one pair in a slight zigzag over the glass
ecad pairs board.kicad_pcb --turn 10          # ask the factory to turn the board
ecad pairs board.kicad_pcb --material "Megtron 6 1078" --foil hvlp
```
