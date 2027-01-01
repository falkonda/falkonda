# Run your board

Your board is not made yet, and you can already press its buttons. Falkonda works out the voltages and currents of all parts, runs the program of the
processor, and shows what lamps and displays do. There is nothing to set up.

![A simulated weather station reacts to its sliders and buttons](../pictures/running.webp)

## Switch it on

1. Open the board and press `F11`. **Live simulation** switches it on.
2. At the side is all that you can do: press a button, turn a knob, pull the plug, move a slider for what a sensor feels.
3. Watch the lamps and displays, there and on the board.
4. Point at a track or a pad to read its voltage.

**Too quick to see?** At the top you slow it down: 1:10, 1:100, 1:1000. In real life a start takes a thousandth of a second, here you can watch it.

**What to try first:**

- Pull the plug while it works, and put it in again. Does it come up by itself?
- Press two buttons at once.
- Set a sensor to a value that you don't expect, such as −20 °C.
- Leave a cable off. Many devices hang when a sensor is missing.

## With your program

1. Build your program as always, for the real chip.
2. Put the file near the board, or choose it under *Program*. Falkonda takes the newest one.
3. Press `F11`. What it prints stands below the program, and you can type to its serial port.
4. Change the program, build it again, and run it again. The board stays open.

It is the same file that you would flash: `.hex`, `.elf`, `.bin` or `.uf2`, or `main.py` for MicroPython.

| Processor | Runs your program | MicroPython | Wi-Fi |
| --- | --- | --- | --- |
| ATmega328P | yes | | |
| STM32F103 | yes | | |
| RP2040 | yes | yes | |
| ESP32-C6 | yes | yes | yes |
| ESP32, ESP32-S2, S3 and C3 | yes | yes | yes |
| ESP32-H2, STM32F4 | yes | | |
| nRF52840, nRF52832 | yes | yes | |

**Wi-Fi** needs no setup: your program joins, and you open the web page of the board in your browser. The internet stays closed until you allow it.
Zigbee and Thread do not run yet. Programs of other processors do not run yet either: those chips only draw their current.

**Modules plugged onto your board run too:** Raspberry Pi Pico, XIAO RP2040, Arduino Nano, Uno and Pro Mini, and Blue Pill. Their colour lamps shine as well. If
nothing else brings power, their own USB cable does. Pull it out and plug it in like any other.

And many more:

| With | Modules |
| --- | --- |
| nRF52840 | Arduino Nano 33 BLE, XIAO, Feather, nice!nano |
| STM32F4, STM32F103 | Black Pill, Nucleo-64 |
| ESP32-S3, C3, C6, H2 | XIAO, SuperMini, Zero, DevKit; with an S3 also Arduino Nano ESP32, Feather, QT Py and LOLIN |
| ESP32-S2 | DevKitC, DevKitM, Saola, LOLIN S2 mini, Feather, QT Py |
| ESP32 | DevKitC, DevKit V1, NodeMCU-32S, D1 mini, LOLIN32 and D32, ESP32-CAM, Feather HUZZAH32, Feather V2, QT Py, FireBeetle 2, PICO-KIT |

### Bluetooth, with a phone beside the board

For the ESP32-C6 and ESP32-H2 a phone lies beside your board.

1. Press `F11`, and look for *Phone (Bluetooth)* in the list.
2. Press **Join it and see what it offers**. You see the values of your board, as in an app on a real phone.
3. Write to them, and watch how they change.

Does your program look for a sensor instead? One lies near under *Sensor nearby (Bluetooth)*. It has what your program looks for, and you type what it
says. Two of these chips on one board find each other. Pairing doesn't work yet.

**What this is good for:** you can write and test the whole program while the board is still at the factory. When the parcel comes, it works on the first
evening.

## The first program

*Comes after 0.8.1.*

Your schematic knows already what each pin does. **Generate code** (in the list of *Make*, or a right click on the processor) writes a
program from it: each pin with the name of its net, lamps, buttons and voltages set up, the chips on the buses with their addresses, and a
loop that tries every part once and says what it finds.

![The pins of the board, and the program in MicroPython](../pictures/first-program.webp)

- **Arduino**, **MicroPython** or **Rust** (`embedded-hal`), and for **Zephyr** an overlay with the pins and parts. Below stands step by step how it gets
  onto the board.
- The program is yours. When the schematic changes, call it again: only the file with the pins is made anew. If you wrote
  into that one too, yours is kept beside it.
- A pin that can't do what its net asks for, such as `SDA` on a pin without I²C, is told and left out. Better now than on the finished board.
- The program in MicroPython runs on the simulated board at once: **Try it on the simulated board**. The others do once they are built.

It knows STM32, RP2040, RP2350, ESP32 (also S2, S3, C2, C3, C6 and H2), nRF52832, nRF52840 and ATmega328, and how to talk to about 160 usual sensors and
displays. Of other chips it tells the address.

As a command: `ecad program board.kicad_sch` shows the pins, `ecad program board.kicad_sch rust` writes the files into the folder `firmware`.

## Look into your program while it runs

*Comes after 0.8.1.*

![The board stands still at a line of the program. The lamps show how it is at this moment](../pictures/stands-still.webp)

Let the board stand still when something happens. Everything stands then: the program, the voltages and the time. Nothing is lost, and
the board goes on as if it had never stood.

Type what you wait for under *Stand still when*:

| You type | The board stands still |
| --- | --- |
| `LED falls`, `LED rises` | when the net `LED` goes from high to low, or from low to high |
| `+3V3 < 3 V`, `VBAT > 4.2 V` | when a voltage gets too low or too high |
| `main.c:42` | before this line runs |
| `loop` | when this function begins |

A probe on a track has the buttons **Stop when it falls** and **Stop when it rises**, too. The panel tells which line ran at that
moment, and shows it if the source lies near the board. **Next line** goes one line on, **Go on** lets the board run.

Lines need an `.elf` with its debug information (`-g`); a `.hex` has none. The first ESP32, the ESP32-S2 and the S3 can't stand still at
a line yet, only at a voltage.

### With VS Code

![VS Code stands at a line of a program on the simulated board, with its variables and who called it](../pictures/join-with-vs-code.webp)

A debugger joins the board like a real one with a probe: break points, steps, variables, registers and memory.

1. Press **Let a debugger join** below the program. It then says at which number it waits, usually `localhost:3333`. Only programs on
   this computer can join, and only until you press **Close it to debuggers** or close the board.
2. In VS Code, install the extension *C/C++* by Microsoft. It works for Rust, too.
3. Put this into the file `.vscode/launch.json` of your program, and change the last line to your `.elf`:

```json
{
    "version": "0.2.0",
    "configurations": [{
        "name": "Falkonda",
        "type": "cppdbg",
        "request": "launch",
        "MIMode": "gdb",
        "miDebuggerPath": "gdb-multiarch",
        "miDebuggerServerAddress": "localhost:3333",
        "targetArchitecture": "arm",
        "stopAtConnect": true,
        "cwd": "${workspaceFolder}",
        "program": "${workspaceFolder}/build/program.elf"
    }]
}
```

4. Press `F5`.

`miDebuggerPath` is the gdb for your chip. On Linux `gdb-multiarch` knows them all. Otherwise it is the one that came with your compiler:
`arm-none-eabi-gdb`, `riscv32-esp-elf-gdb` or `avr-gdb`. Leave out the line `targetArchitecture` if the chip is no ARM. The extension
*Cortex-Debug* works as well, with `"servertype": "external"` and `"gdbTarget": "localhost:3333"`.

Without VS Code it is one line: `gdb-multiarch program.elf -ex "target remote localhost:3333"`. There `monitor help` lists what the board itself
can do, such as `monitor stop +3V3 < 3`.

While a debugger holds the board, only the debugger lets it go on.

### As a command

`--gdb` lets a debugger join, and `stop` says what to wait for:

```text
$ ecad live climate.kicad_pcb stop "/SDA falls" wait 0.3
U1 (ESP32-C6-MINI-1-N4) runs ./climate.elf
The board stood still after 0.314718 s: /SDA falls
  U1 (ESP32-C6-MINI-1-N4) was at i2c_hal.c:97 in i2c_hal_master_trans_start
...
```

## A circuit, before there is a board

![A filter, its circuit above and how it damps below](../pictures/circuit-plots.webp)

You want to know if a filter filters, long before you place a single part.

1. In the schematic press `Shift F11`. **SPICE simulation** shows the voltages at rest, right at the wires. They follow each change that you make.
2. A supply called `+5V` has 5 V. Does the power come through a plug? Click a wire and feed it with a voltage.
3. Click a wire and choose **Put a signal in** to try out a filter or an amplifier.
4. Choose what you want to see:

| Choose | It answers |
| --- | --- |
| **At rest** | Which voltage is where, once all has settled? |
| **Over time** | What happens when I switch it on, or press the button? |
| **Frequencies** | What does the filter let through? |
| **Sweep** | From which input voltage on does it work? |

**Want to look closer?** The wheel zooms along the axis. **Scale** above a plot sets from where to where it goes, and whether by powers of ten.
**Powers of ten along the axis** does the same for time and frequencies. *After 0.8.1*

**Which value is best?** **Values** tries several values of a part at once and draws all curves. **Tolerances** shows how far real parts move the result, and
which one matters. So you pay for one good resistor, and not for ten.

Parts without a model get a usual one: diodes, LEDs, transistors, operational amplifiers, comparators and simple regulators. After 0.8.1 also logic,
converters, batteries, and several transistors in one package. The list at the left says which, and what is not simulated.

### The model of the maker

*Comes after 0.8.1.*

A usual amplifier is good enough to see whether a filter filters. How near to the supply its output comes, only its maker knows, and many offer a file with
that (`.lib`, `.mod`, `.cir`, `.sub`).

1. Get the file from the page of the chip on its maker's website.
2. Right-click the part and choose **Assign SPICE model…**. The button for it also stands beside the plots.
3. The pins find each other by what the maker wrote. Compare them with the data sheet, then press **Use this model**.

The file is copied into your project. One that is locked for a single other program can't be read.

Parts of the type IBIS in schematics from KiCad are simulated too: a pin of a chip that holds a level, sends waves or bits, or listens.

### The same on its board

*Comes after 0.8.1.*

Copper costs voltage and time. Once the board of the schematic has tracks, each plot has a second one beside it: the same circuit with the copper of the board.
The list says how far each signal is off, at which pin, and why.

**When you need it:** the circuit worked on the page, and the finished board doesn't do quite the same.

## How exactly it measures

*Comes after 0.8.1.*

**Measurement accuracy** (`Alt M`, or in the list of *Simulate*) lists everything that your board measures, such as a voltage
behind a divider, a current through a shunt, a thermistor or a load cell, and how far off each number can be: "±0.4 °C, half of it
from the reference".

![How exactly it measures: a battery voltage, and which part makes most of the error](../pictures/measurement-accuracy.webp)

- It finds them by itself, from the converter back to the plug or the sensor.
- A click on a line opens it: how good it is when new, what is left if your program is set right at two points, its noise, and
  each part with its share of the error, the largest first. Below is what a better part brings, and the line for your program.
- **Around it**, **For** and **Mean of** are the warmth around the board, its years, and how many samples your program takes the mean of.
- What hangs at a plug can't be seen on a board. Type it at **Sensor**, such as `ntc 10k 3950 1%`, `pt1000`, `bridge 2mV/V 5kg` or
  `amps`, and the number is in °C, kg or A. It is kept in the field `Sensor` of the plug.
- **Always the same number** warns of a pin that looks at a part of the very supply that the converter goes by.
- If a data sheet tells more than the app knows, write it into the field `Figures` of the part, such as `vos=-~-~0.00005 drift=1e-7`.

997 of 1,000 boards are no further off than that, if each part keeps its promise. Noise that tracks beside it bring in isn't counted. If
figures of a part are not compared with its data sheet yet, it says so.

As a command: `ecad exact board.kicad_pcb`, and for one pin all about it: `ecad exact board.kicad_pcb U1.PA0 --sensor J3="ntc 10k 3950 1%"`.

## Is it true?

It is as true as what is known about the parts. Falkonda knows the common ones from their data sheets, and says "typical" or "guessed" where it doesn't. What a
part of yours really takes, you can tell it: [Power and heat](power-and-heat.md). A board that runs here can still fail on the table, but the mistakes that most
first boards have, a wrong pin, a missing resistor, a supply that is too weak, all show here.

What else can be tried: [how warm it gets](power-and-heat.md), and [what happens when something breaks](what-can-go-wrong.md).

## Compare with a measurement

*Comes after 0.8.1.*

Save what your oscilloscope or logic analyser shows as a file, and drop it onto the board or the schematic. The measured curves
lie over the simulated ones. Which channel was where, and when, is found by itself.

![What an oscilloscope measured lies over the running board](../pictures/measured.webp)

- White is measured, green is simulated. What differs is marked, with the likely reason, such as "rises slower: 158 pF more
  than thought at R5".
- In a schematic it also tries other values of the parts, and names those that would explain it.
- I²C, SPI and serial ports are read out as text, and it says whether the simulated board says the same.
- **Show it** goes to the place where both are furthest apart.
- Was the tip somewhere else? Click the net on the board, then the button beside the channel.
- The board runs as you set it: its program, its buttons and what its sensors feel. Set it like the real one was.

It takes CSV files of Rigol, Siglent, Tektronix, Keysight, Rohde & Schwarz, LeCroy, PicoScope, Digilent, Saleae, Hantek, GW Instek
and sigrok, most other tables with times, sessions of sigrok (`.sr`), VCD and WAV. A file without times needs to be told how
far its samples are apart: `ecad measured file.csv --sampled 1us`.

As a command: `ecad live board.kicad_pcb --measured scope.csv`, or `ecad simulate circuit.kicad_sch --measured scope.csv`. Where a tip
was is told with `--as CH1=/SCL`. `ecad measured scope.csv` only reads a file, without a board.

A likely reason is a guess from the shape of the curve. The tip and the cable of the instrument add some 10 pF themselves.

## As a command

Steps run one after the other:

```text
$ ecad live weather-station.kicad_pcb press SW1 wait 1
U1 (STM32F103C8T6) runs ./station.elf
After 1.2 s
  +3V3        3.3 V
  /SCL        17.5 mV to 3.3 V  260 kHz
...
Lights
  D1 (GREEN)  0 mA
  D2 (BLUE)   205 µA
```

It also lists all that you can press, plug in or set, such as `set U3.Temperature=30`. Circuits:

```sh
ecad simulate amplifier.kicad_sch --signal /in=10m,1k
ecad simulate filter.kicad_sch --run ".ac dec 20 10 100k" --step C1=10n,22n,47n
ecad simulate supply.kicad_sch --supply /VIN=12

# the same once more, with the copper of its board
ecad simulate supply.kicad_sch --board

# the model of its maker for a part
ecad model supply.kicad_sch U1 lm358.lib
```
