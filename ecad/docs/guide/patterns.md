# Rings, keyboards and logos

Some boards have things that go by a pattern: twelve LEDs of a clock, the keys of a keyboard, your logo. Nobody should place those one
by one. Here each of them takes a minute.

*This page comes after 0.8.1.*

![Twelve LEDs go into a ring](../pictures/ring-of-leds.webp)

## Parts in a ring or in rows

1. Select the parts, for example `D1` to `D12`: pull a box around them, or click them with `Shift` held.
2. Press `Ctrl K` and choose **Circular or grid array**. It is also in the list of **Place**, and under the right button.
3. Choose **In a circle** or **In a grid**. Thin lines show where each part will stand.
4. Type what you know: the radius, or how many are in each row and how far it is to the next.
5. Click **Place them**. One `Ctrl Z` takes it back.

They go in the order of their names, from the top clockwise, or row by row. Tracks go along with a part. What is locked stays.

**An arc instead of a ring:** type less than 360 under **All over**. With 180 they stand over half of the circle, one at each end.

**Should all LEDs look the same way?** Then take off **Each one is turned along**.

**If it says that they lie on each other,** the ring is too small for so many parts. Make the radius larger.

**LEDs of a lamp?** There it matters that the light is even and that each string has a short way. The tool **Pattern** does that, and finds the places itself. See
[A lamp](place-and-route.md).

## A keyboard

![Switches and diodes go where the layout says](../pictures/keyboard-layout.webp)

You have drawn the schematic with its switches and diodes, and your layout lies in a file.

1. Get that file: in keyboard-layout-editor.com click *Download JSON*. The files of VIA and QMK (`info.json`, `keyboard.json`) work as well.
2. Open the board, press `Ctrl K` and choose **Keyboard layout**.
3. Choose how far it is from key to key: 19.05 mm for most switches, 18 × 17 mm for flat ones.
4. Click **Place them**.

Which switch is which key? If the file holds the matrix, that decides. Otherwise they go by their numbers, row by row, so number them like that. If there are more
keys than switches, or the other way round, it says which.

**Your own place for the diodes:** put the first diode where you like it beside its switch, then do this. All others lie alike.

Turned keys, wide keys and thumb clusters go where the file has them. The holes for the stabilizers of wide keys are part of the footprint that you choose.

## Your logo

![A logo goes on the board in the size that you type](../pictures/logo-and-code.webp)

1. Choose **Image or logo** in the search (`Ctrl K`), and then the file: SVG, PNG, JPEG, GIF, BMP or WebP.
2. Choose what it becomes: **Print**, **Bare copper** that shines like gold, **Copper** below the solder mask, **No mask**, or **All colours**.
3. Type its width and click **Put it on the board**.
4. Drag it where you want it. Select it and choose the tool again to change it.

**All colours** is for a real picture: each place gets what comes closest to it, out of print, gold, solder mask and bare board. It looks best on a black one.

A photo needs **As dots**: grey becomes small dots, as in a newspaper.

**If it says that something is thinner than 0.12 mm,** the factory may lose those lines. Make it larger or simpler.

## A label in a box, and a QR code

- **Label in a box** writes words in a filled box, so that they are easy to read beside a plug. Its ends can be round, square or point to one side: 5 V to the left, GND to
  the right.
- **QR code or barcode** puts a link or a serial number on the board. Type it, and the code is as small as a phone still reads it. Make it larger if there is room, and try
  it with your phone on a print in true size (`Ctrl P`).

## As a command

```sh
# twelve LEDs in a ring, and keys in rows
ecad array board.kicad_pcb circle D1-D12 --radius 20
ecad array board.kicad_pcb grid SW1-SW12 --columns 4 --step 19.05

# a keyboard by its layout
ecad keyboard board.kicad_pcb layout.json

# a logo, a label and a code
ecad art board.kicad_pcb logo.svg --as bare --width 15
ecad label board.kicad_pcb "5 V" --ends left
ecad code board.kicad_pcb https://example.com
```
