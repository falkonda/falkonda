# Set the routing rules

You don't have to. A new board starts with sizes that most factories make at their usual price. This page is for those who want control: over widths,
gaps and vias, and over what the autorouter does.

![A width is typed, and the board says at once who can still make it](../pictures/rules-typed.webp)

## Change a size

1. Open the board and choose *Route → Design rules* (`Shift I`).
2. Under **Sizes**, click a number, type a new one and press `Enter`.
3. Read the top line. It says at once if a factory can't make it, or wants more money.
4. Press **Route all** for the connections that are missing, or **Start over** to lay all tracks again.

`Ctrl Z` takes a change back. The rules are kept in the project when you save. The autorouter, routing by hand, the check and KiCad all go by them.

**Which size to change first?** If the board is too tight, make the gap smaller, not the track. If you want it cheap, leave everything as it is: 0.2 mm
for tracks and gaps, and holes of 0.3 mm, cost nothing extra nearly everywhere.

## Give some nets other sizes

A motor needs wide tracks, and the rest of the board doesn't. A net class is a name for nets that have sizes of their own.

![The rules of a board: who can make it, then each size with its reason](../pictures/rules-of-a-board.webp)

1. Select tracks or pads of these nets, if they are there already.
2. Under **Net classes**, press **New net class** and give it a name, such as "Motor".
3. Type its sizes. What is grey is as for all nets.
4. Under **Add nets**, type more names. `USB_*` takes all that begin with USB_.
5. Pick a colour, if you like. The wires of the schematic and the lines of missing connections take it. *After 0.8.1*

**When you need it:** for currents above 1 A, for mains, where the gap has to be wide, and for lines with an impedance.

## Take the limits of a factory

1. Under **Sizes**, look for *Who can make it*.
2. Press **Take limits** beside the one where you want to order. JLCPCB, PCBWay, OSH Park and AISLER are there.

The numbers are from their own pages on 27 December 2026. Factories change them, so look there before you order.

Under **Limits** is each of them alone: the least that the check allows, such as copper to the edge or hole to hole.

## Tell the autorouter more

![What the autorouter should do: layers, vias, and nets that go first](../pictures/wishes.webp)

Press `I` for **Autorouter settings**. Nothing there has to be set. What you ask for is kept with the project, and you are told what it costs.

| You want | Set |
| --- | --- |
| one track laid before all others | select it, then **Lay them before all others** |
| a net that you lay yourself | select it, then **Leave them to me** |
| a signal that stays on its layer | select it, then **Never change the layer** |
| fewer vias | make "A via is worth" larger: a longer track is then taken to save one |
| no vias that end inside the board | **Never**. Or say how many at most, only at some parts, or only in an area |
| an end after some minutes | **Stop after**. It ends with the best it has by then |

**Is something still open afterwards?** Then the places of the parts are nearly always the reason, not the settings. Move the parts at that spot apart
and press `Shift W` again.

## As a command

```sh
# show them, and who can make it
ecad rules board.kicad_pcb

# for all nets
ecad rules board.kicad_pcb track=0.25 gap=0.2

# a net class
ecad rules board.kicad_pcb Motor.track=1.5 Motor.nets="OUT*,+24V"

# limits of a factory
ecad rules board.kicad_pcb factory=JLCPCB

# lay all tracks again, in at most 5 minutes
ecad route board.kicad_pcb --again --seconds 300
```
