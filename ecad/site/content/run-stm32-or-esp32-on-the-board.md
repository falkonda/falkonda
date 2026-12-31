+++
title = "Run your STM32 or ESP32 program before the board exists"
description = "Try your firmware on the board you are designing. Falkonda runs the program of an STM32F103, ESP32-C6, RP2040 or ATmega328P, with lamps, displays and sensors."
[extra]
menu = "Run STM32 and ESP32 programs"
+++

Falkonda runs your real program on the board that you are still designing. Its lamps light up, its display shows something, and you press its buttons with the mouse. There is nothing to set up.

![The weather station running in Falkonda: its display shows the time and the weather, and sliders set what the sensors feel](../pictures/station-runs.webp)

*This board has never been built. Its STM32 runs its program, and the sliders are the weather.*

## Which processors

- **STM32F103**, also on a Blue Pill
- **ESP32-C6**
- **RP2040**, also on a Raspberry Pi Pico
- **ATmega328P**, also on an Arduino Uno, Nano or Pro Mini

Each runs the file that you would flash: `.hex`, `.elf`, `.bin` or `.uf2`. The ESP32-C6 and the RP2040 run MicroPython too, from a `main.py`.

Programs of other processors may not run yet. Such a chip then only draws its current. The [guide](@/docs/run.md) has the list of the newest version.

## Try it

1. Open your board, a KiCad file or one made in Falkonda.
2. Press `F11`, **Switch the board on and try it out**.
3. Falkonda takes the newest program that lies near the board. Choose another one under *Program*.
4. Press buttons, turn knobs, pull the plug. Sliders set what the sensors feel.

What the program prints stands below it, and you can type to its serial port. Wi-Fi of the ESP32-C6 works without a setup: the program joins, and you open its web page in your browser. The internet stays closed until you allow it.

## In a script

`ecad live` does the same without a window, one step after the other:

```text
$ ecad live weather-station.kicad_pcb press SW1 wait 1
U1 (STM32F103C8T6) runs ./station.elf
After 1.2 s
  +3V3        3.3 V
```

## What it can't tell you

- Bluetooth, Zigbee and Thread do not run yet.
- It is a simulation. A program that runs here still has to be tried on the real board.

When the real board arrives, [first switch-on](@/docs/run.md#first-switch-on) shows where to measure and what it should be.
