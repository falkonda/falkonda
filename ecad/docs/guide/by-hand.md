# Lay tracks yourself

The autorouter does it all, but sometimes you want your own hand: for the one track that carries the motor current, for an antenna, or because you like
it. Everything here works on a finished board too. The other tracks make way, and nothing gets lost.

![A track is laid with two clicks, and another one after it](../pictures/lay-a-track.webp)

## Lay a track

1. Press `J`. It goes to the next connection that is open. The thin lines, the ratsnest, show all of them, and `K` hides them.
2. Point at a pad and press `W`.
3. Lead the track to the other pad. Click for a corner that you want to have, and on the pad to finish.
4. `V` on the way goes to the other side of the board through a via.

In the panel beside the track you choose its width and what happens to others: **Push** moves them aside, **Go around** leaves them.

**How wide?** For signals the usual width is right. For current, take 1 mm for each ampere on the outside of the board as a rough start, then let
[Power and heat](power-and-heat.md) tell you if that is enough.

**Two sides:** a good habit on two layers is parts and tracks on the front, and ground all over the back. Go to the back only where tracks have to cross.
A back that is cut into pieces is the usual reason for noise.

A pair of lines, as USB needs them, goes with `Alt W`: both at once, side by side. [Name the two nets alike](bigger-schematics.md#two-nets-as-a-pair)
before, then the autorouter does it, too.

## Lay many at once

![One rough line, and all tracks between two parts follow it](../pictures/many-tracks.webp)

1. Press `Q`.
2. Hold the mouse button and draw a rough line from one part to another.
3. Let go. Everything that connects the two gets a track along your line, side by side.

`V` on the way goes on on the other side. To lay only one, zoom in and start on its pad. If the result is not what you meant, change the width or what may
be pushed in the panel, and it is laid again. If some find no room, a button offers the width with which more of them fit.

**When you need it:** for a display, a memory, or a plug with many pins. You say where they go, and Falkonda does the work.

## Move a part

![A part moves, and its tracks go with it](../pictures/move-a-part.webp)

1. Click the part and press `M`.
2. Move it and click. `R` turns it on the way.

Its tracks go along. All tracks of a bus turn off together, side by side, and other tracks make way. What finds no room is shown, never left out silently:
try another place, or press `T` to leave the tracks where they are.

`F` flips a part to the other side of the board.

## Lead all pads of a chip out

![Every pad of a chip gets a short track and a via](../pictures/lead-out.webp)

A chip with pads all around, or with balls below it, needs a way out for each of them before anything else can be laid.

1. Click the chip and press `X`. **Fanout** shows a way for each pad.
2. The panel says what found no way, and what would help: narrower tracks, smaller vias, or vias in the pads.
3. Press `Enter` to put it on the board.

**When you need it:** chips with more than two rows of balls, nearly always. For all others the autorouter does it by itself.

## Round corners

![The corners of all tracks become round, and sharp again](../pictures/round-corners.webp)

New tracks turn at 45 degrees. Choose **Round** under *Corners* in the panel beside the track, and they bend in arcs instead, also those that you draw with
`Q`.

For tracks that are there already: select them and press **Round corners** or **Sharp corners** at the right. For all of them at once, take **Fillet
tracks** in the list **Route**. The radius is as large as you say, or smaller where there is no room. Tracks side by side bend around one middle. Round
tracks stay round when others push them, and sharp ones sharp.

**Does it matter?** On most boards no: 45 degrees are fine far above 1 GHz. It matters on film that bends, where sharp corners tear, and for very fast
signals. And it looks good, which is reason enough.

## Make tracks equally long

![A track that is too short gets waves until it is long enough](../pictures/equal-lengths.webp)

Lines that belong together, such as the data lines of a memory, have to arrive at the same time. The short ones then get waves.

1. Press `L` and point at a track. It says how long it is and how long it should be.
2. Type a length, or `Shift` click another track to take its length.
3. Move the pointer along the track. A wave grows there, exactly as long as needed. `S` changes its shape.
4. Click to put it down. **Match all** does it for all connections at once.

**When you need it:** DDR memory, displays and cameras with many fast lines. Not for I2C, SPI below 20 MHz or a serial port: there, a wave only takes room.

## Rows of vias

![Vias stand beside a track and all around the edge](../pictures/rows-of-vias.webp)

A row of ground vias keeps radio waves where they belong, and joins the ground of all layers. Take **Via stitching** (at the left, or under **Route**), then:

1. Click a track: it gets vias on both sides, all the way. Both lines of a pair count as one.
2. Or click along a line and end it with a double click, or pull an area open to fill it. `Enter` goes all around the board's edge.
3. The vias are only shown at first. The panel says how many there are, where there was no room, and up to which frequency they are a wall. Change how far
   apart they are and how large.
4. Press `Enter`. Now they are on the board.

They need ground on two layers to join: draw it with `P` first.

**When you need it:** beside the track to an antenna, and around the edge of a board with a fast processor.

## Fill an area with copper

1. Press `P` and click the corners of the area. For ground, take the whole board.
2. Choose its net and layers at the right. One area can fill several layers.
3. Press `B` after you have moved something. All areas are filled again.

A new board has a ground area already.

**Large boards** take some seconds to fill. Select one area and press **Fill only what is selected** at the right: the others keep their copper, but for
those that must make room.

## Keep an area free

![A piece of the board is kept free of tracks and copper](../pictures/keep-out.webp)

1. Press `Shift O`.
2. Pull the area open, or click its corners.
3. At the right you choose what it forbids: tracks, vias, copper, also pads or whole parts, and on which layers.

**When you need it:** below an antenna, first of all. Copper there makes the radio deaf. Then around screw heads, and below parts that must not touch
anything.

**Is the shape drawn already?** After 0.8.1 you can select lines, circles or arcs and take **Keepout from drawings** in the search (`Ctrl K`). They become such an area.

## Slots

*Comes after 0.8.1.*

![Two clicks make a slot, and a number makes it wider](../pictures/slot.webp)

A slot is a long hole. You need one for the flat pins of a power plug, for a strap, or between two pads with high voltage: along the surface, the way from
one to the other gets longer.

1. Take **Slot** at the left.
2. Click where the mill goes in, then where it comes out.
3. Change its width at the right. The next slot gets the same. Does it have to conduct? Then choose a net under **Metal inside**.

It goes into the drill files, so the factory can't overlook it.


## Coils and transformers made of tracks

*Comes after 0.8.1.*

*Place → Coil designer* makes coils out of copper, also a flat transformer in a core that you buy. Type what it must do:

| Type | You get |
| --- | --- |
| `10 uH, 1 A, at most 20 mm wide` | a coil with that value: round, square or long, on one or several layers |
| `nfc tag 40 x 25 mm`, `nfc tag along the edge` | the antenna of a tag, with the capacitor that tunes it |
| `charging 5 W over 5 mm` | two equal coils that carry power without a wire, and how much of it arrives |
| `metal sensor 18 mm` | a coil that feels metal, and how much its value changes with the distance |
| `transformer 24 V to 5 V 3 A 300 kHz` | both windings around a flat ferrite core, with their turns and losses |

![The coil designer: three coils for a charger side by side, and the chosen one with sides to pull](../pictures/coil-designer.webp)

1. Up to three stand side by side, with inductance, resistance, own resonance, quality and how much warmer they get. Click one.
2. Pull a side of the drawing, or change turns, track and gap. The values follow at once.
3. **Put it on the board** hangs it on the pointer. If an inductor was selected, the coil takes its place and keeps its nets.

Select a coil and open the designer again to change it. Copper areas stay away from it, because copper under a coil takes its
value. The checks tell you if a track crosses it. The simulation takes the coil as it is drawn.

```text
ecad coil "10 uH, 1 A, at most 20 mm wide" my-board.kicad_pcb
ecad coil "10 uH, 1 A, at most 20 mm wide" my-board.kicad_pcb --as L1
ecad coil my-board.kicad_pcb L1 --size 25x20
```

The first line shows the coils, the second puts the best one in the place of L1, the third makes it larger.

All values are worked out from the copper, not measured. Against 42 coils that others built and measured, 33 are within 5 % in
inductance. Resistance is less certain, as copper of a real board is often thinner than ordered. The film between the two windings
of a flat transformer is no protection against mains: leave that to a qualified person.

## Teardrops

![Tracks get wider where they meet pads and vias](../pictures/teardrops.webp)

A teardrop is copper that makes a track wider where it meets a pad or via. The track doesn't tear off there so easily, and a hole that is drilled a little
beside its place still meets it.

1. Choose *Route → Teardrops*.
2. Choose their sides, straight or curved, and one of three sizes.
3. Switch them on for the whole board, or only for the pads, vias and parts that you selected. **Switch off** takes them away.

They follow when you move something. New pads and vias get them too, once they are on for the whole board. A single pad or via has a tick **Teardrops** at the
right when you select it.

**When you need it:** thin tracks at large holes, boards that bend, and plugs that people pull at. It costs nothing.

Boards of KiCad 7 and older can't say what wants teardrops. Save them once in a newer KiCad.

## Square track ends

*Comes after 0.8.1.*

A track ends round. An antenna or a wide track sometimes has to end exactly at a line. Select it and tick **Square ends** at the right.

Only an end where nothing goes on becomes square. KiCad shows and checks it as copper of the same net.

## Bare copper over tracks

*Comes after 0.8.1.*

A track without solder mask takes solder. That makes it thick, so it carries much more current, and an antenna or a contact for a finger has to be bare too.

Select the tracks and choose **Open solder mask over tracks**, or tick **Bare copper** at the right. Once more covers them again.

Bare copper beside other copper makes solder bridges easily. Leave half a millimetre or more around it.


## Line up parts

![Three parts are brought to one line, with their tracks](../pictures/line-up.webp)

1. Select two or more parts: click them with `Shift` held.
2. At the right, below their number, is a row of buttons. The first six bring them to one line: left, middle, right, top, middle, bottom. The last two make
   the gaps between them the same.

The tracks go along, and one `Ctrl Z` takes it all back. Parts never end in a pile: a row that you line up on the left becomes a column. A locked part stays,
and the others go by it. If a part lies on another one afterwards, or a track finds no way, it says so.

In a schematic the same buttons line up symbols, with their wires.

**Align to grid**, the button after them, brings each selected part to the next point of the grid, also a single one. It comes after 0.8.1.

## Push parts aside

*Comes after 0.8.1.*

![A capacitor goes where a resistor is, and the resistor makes room](../pictures/push-aside.webp)

There is no room where a part has to go? Put it there anyway.

1. Select it and choose **Push aside**.
2. What lies in the way goes just as far as needed, with its tracks. Locked parts stay. What finds no place stays too, and Falkonda says so.

Do you want that each time you put a part down? Click **Grid** at the foot of the window and tick **Parts make way for one that is put down**. One `Ctrl Z`
takes both back.

**When you need it:** a board is nearly finished, and one capacitor has to come closer to its chip.

## Grid, and the way you look at the board

*Comes after 0.8.1.*

- **Snap and grid:** click **Grid** at the foot of the window. Choose how wide the grid is, and whether the pointer goes to its points, and to pads, ends and
  middles of lines. Hold `Alt` to leave both off for a moment. In the schematic it also has **Moving never joins two nets**: a part that would touch a
  foreign wire goes back to where it was. *After 0.8.1*
- **Rotate view** (`Alt R`) shows the board a quarter further round, as if you turned your head. Nothing on the board changes. Arrow keys go by what you see.
  Four times brings it back.


## A via to the next layer only

On a board with four layers or more, a via can end at the next layer instead of going through the whole board: *To the next layer* in the panel beside the
track. Falkonda takes a laser or a drilled hole, whichever fits.

Such boards cost more. The page with the files for the board house says how often the board has to be pressed for it, and which holes nobody could make. So
take them only when nothing else fits.

## Select quickly

| To take | Do this |
| --- | --- |
| several things | drag a box around them, or click with `Shift` held |
| everything that is joined | click a piece and press `N` |
| all that are alike, such as all tracks of one width | click one and press `Ctrl Shift A` |
| only what you see | show fewer layers: `1` front, `2` back, `3` all copper, `4` as before |

## As a command

```sh
# all tracks between two parts, along these places
ecad along my-board.kicad_pcb U1 20,8 40,8 J1

# round corners; --sharp takes them back
ecad curve my-board.kicad_pcb
ecad curve my-board.kicad_pcb USB_D+ --radius 1.5

# a wall of vias
ecad vias my-board.kicad_pcb beside RF_IN --up-to 5GHz
ecad vias my-board.kicad_pcb edge

# an area without tracks and copper
ecad keep-out my-board.kicad_pcb 100,60 120,80
ecad keep-out my-board.kicad_pcb --from User.1 --room 0.5

# a slot, and one with metal inside
ecad slot my-board.kicad_pcb 110,130 110,150 --width 1
ecad slot my-board.kicad_pcb 110,130 110,150 --plated GND

# tracks of a net end square
ecad track-ends my-board.kicad_pcb square RF

# fill one area, one net or one layer
ecad fill my-board.kicad_pcb --only GND@B.Cu

# the whole board
ecad teardrops my-board.kicad_pcb on

# only this part and this net
ecad teardrops my-board.kicad_pcb on J1 GND
ecad teardrops my-board.kicad_pcb off --only vias

# parts on one line, or all on a grid
ecad line-up my-board.kicad_pcb left R1 R2 R3
ecad line-up my-board.kicad_pcb grid all --grid 0.5

# what lies in the way of U3 makes room; --try only shows it
ecad push-aside my-board.kicad_pcb U3 --try
```
