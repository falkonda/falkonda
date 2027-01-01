# Run your board

![The weather station running](../pictures/station-runs.webp)

**Live simulation** (`F11`) switches the board on. Press its buttons, turn its knobs, pull its plug, and watch its lamps and
displays. Sliders set what its sensors feel. There is nothing to set up. In 3D (`Alt 3`) they light up on the real shape of the board.

## With your program

An ATmega328P, STM32F103, STM32F4, nRF52, RP2040, ESP32, ESP32-S2, S3, C3, C6 or H2 runs the file that you would flash: `.hex`, `.elf`, `.bin` or
`.uf2`, and `main.py` on an RP2040, STM32F411, ESP32, ESP32-S2, ESP32-S3, ESP32-C3, ESP32-C6, nRF52840 or nRF52832. Falkonda takes the newest one near the board, or choose one under *Program*.

- What it prints stands below the program, and you can type to its serial port.
- **Wi-Fi** of the ESP32, ESP32-S2, S3, C3 and C6 needs no setup: your program joins, and you open the web page of the board in your browser. The
  internet stays closed until you allow it.
- **Bluetooth** of the ESP32-C6 and ESP32-H2: a phone lies beside your board. Under *Phone (Bluetooth)* press *Join it and see what it offers*. Then you see its
  values, write to them, and are told when they change, as in the app on a real phone. Does your program look for a sensor instead?
  One lies near under *Sensor nearby (Bluetooth)*. It has the services that your program names, and you type what it says. Two of these chips
  on one board find each other. Pairing doesn't work yet.

Modules plugged onto your board run too: Raspberry Pi Pico, XIAO RP2040, Arduino Nano, Uno, Pro Mini and Nano 33 BLE, Blue Pill,
Black Pill, Nucleo-64 with an STM32F4 or STM32F103, XIAO, Feather and nice!nano with an nRF52840, and XIAO, SuperMini, Zero and
DevKit with an ESP32-S3, C3, C6 or H2, also the Arduino Nano ESP32, Feather, QT Py and LOLIN with an S3. With an ESP32-S2 it is the DevKitC, DevKitM, Saola, LOLIN S2 mini, Feather and QT Py. With the first ESP32 it
is the DevKitC, the DevKit V1, NodeMCU-32S, D1 mini, LOLIN32 and D32, ESP32-CAM, Feather HUZZAH32, Feather V2, QT Py, FireBeetle 2 and PICO-KIT. Their colour lamps shine, too. Bluetooth of the others, Zigbee and Thread do not run yet.
If nothing else brings power, their own USB cable does. Pull it out and plug it in like any other.

Programs of other processors do not run yet. Those chips only draw their current.

## The first program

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
displays. Of other chips it tells the address. It comes with the version after 0.8.0.

As a command: `ecad program board.kicad_sch` shows the pins, `ecad program board.kicad_sch rust` writes the files into the folder `firmware`.

## Look into your program while it runs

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

While a debugger holds the board, only the debugger lets it go on. All of this comes with the version after 0.8.0.

## Onto the real board

It runs here. Now it goes there: **Put it on the real chip** below the program, or **Flash firmware** in the list of *Make*. This comes
with the version after 0.8.1.

![The program is on the chip. What was on it before is kept. Below stand its text and its pins](../pictures/onto-the-chip.webp)

1. **Plug it in.** Falkonda lists what leads to this chip, and where each wire goes on your board. A click on a wire shows the connector.
2. **Look at the big button.** It names the file and the chip, such as *Write lamp.elf to U1 (STM32F103x8)*. Nothing is written before you press it.
3. **Press it.** What was on the chip is kept in a file first, in the folder `kept-programs` beside the board. Then the program is written, read
   back, compared and started. **Put the old program back** undoes it.

| Chip | How it gets there |
| --- | --- |
| ATmega328P | its USB or serial port if the loader of an Arduino is on it; for an empty chip an Arduino with the sketch ArduinoISP |
| STM32F103 | a probe (ST-Link, J-Link, CMSIS-DAP), or an adapter from USB to serial while BOOT0 is high |
| STM32F4 | the same, or its USB port while BOOT0 is high |
| nRF52 | a probe |
| RP2040 | its USB port, at the first time with BOOTSEL held; or a probe |
| ESP32, S2, S3, C3, C6, H2 | its USB port or an adapter from USB to serial |

- **Serial port** shows what the program writes, and you can type to it. If the letters look wrong, choose another speed.
- **Inside the chip** shows its pins and the variables of the program while it runs: with a probe, and on an ESP32-C3, C6 and H2 by their USB port.
  Variables need an `.elf` with its debug information (`-g`).
- A program in Python brings MicroPython along. Its files go onto the chip after it.
- If something goes wrong, it says what, whether the chip still has its old program, and what to do. A locked chip opens only if
  everything on it is erased, and only if you press the button for that.

No board at hand? **Practise with a simulated chip** takes all the same steps.

**This was only tried with simulated chips** that answer as the published papers say. Nobody has tried it on a real board yet. If you do,
[tell us](https://github.com/falkonda/falkonda/issues) how it went, also if it worked.

**On Linux** probes and ports open only by a rule. Run this once, then plug your board in again:

```console
$ ecad flash rules | sudo tee /etc/udev/rules.d/69-falkonda.rules
```

**On Windows** an ST-Link and a J-Link need the driver of their maker. An RP2040 shows itself as a drive, which needs none. The USB port of an
STM32F4 needs the driver WinUSB, which the free program [Zadig](https://zadig.akeo.ie) installs.

As a command: `ecad flash board.kicad_pcb` shows what is plugged in and where the wires go, and writes nothing.

```console
$ ecad flash board.kicad_pcb write lamp.elf listen 10 look
$ ecad flash board.kicad_pcb back
$ ecad flash board.kicad_pcb --stand-in write lamp.elf look
```

The last one is for practice, without a board.

## Without a window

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

It also lists all that you can press, plug in or set, such as `set U3.Temperature=30`.

With the version after 0.8.0 the board stands still when something happens, and tells the line that ran then. `--gdb` lets a debugger join:

```text
$ ecad live climate.kicad_pcb stop "/SDA falls" wait 0.3
U1 (ESP32-C6-MINI-1-N4) runs ./climate.elf
The board stood still after 0.314718 s: /SDA falls
  U1 (ESP32-C6-MINI-1-N4) was at i2c_hal.c:97 in i2c_hal_master_trans_start
...
```

## A circuit, before there is a board

![A filter, its circuit above and how it damps below](../pictures/circuit-plots.webp)

**SPICE simulation** (`Shift F11`, on the schematic) shows its voltages at rest, over time, at each frequency, or while
one value changes. The voltages stand on the wires, too, and follow each change that you make.

- A supply called `+5V` has 5 V. Does the power come through a plug? Click a wire and feed it with a voltage.
- Click a wire and choose **Put a signal in** to try out a filter or an amplifier.
- **Values** tries several values of a part at once, **Tolerances** shows how far real parts move the result, and which one matters.
- Parts without a model get a usual one: diodes, LEDs, transistors, amplifiers, comparators, regulators, and with the
  version after 0.8.0 also logic, converters, batteries and several transistors in one package. The list at the left says which, and what
  is not simulated.

### The model of the maker

Many makers offer a file for their chip (`.lib`, `.mod`, `.cir`, `.sub`). Right-click the part and choose **Assign SPICE model…**. The button for it also stands beside the plots.
The pins find each other by what the maker wrote. Compare them with the data sheet, then press **Use this model**. The file is
copied into your project. A file that is locked for one other program can't be read. This comes with the version after 0.8.0.

Parts of the type IBIS in schematics from KiCad are simulated too: a pin of a chip that holds a level, sends waves or bits, or listens. This
comes with the version after 0.8.0.

### The same on its board

A board has copper, and copper costs voltage and time. Once the board of the schematic has tracks, each plot has a second one beside it: the same
circuit with the copper of the board. The list says how far each signal is off, at which pin, and why. This comes with the version after 0.8.0.

```text
$ ecad simulate amplifier.kicad_sch --signal /in=10m,1k
$ ecad simulate filter.kicad_sch --run ".ac dec 20 10 100k" --step C1=10n,22n,47n
$ ecad simulate supply.kicad_sch --supply /VIN=12
$ ecad simulate supply.kicad_sch --board
$ ecad model supply.kicad_sch U1 Downloads/lm358.lib
```

## Power and heat

![The board in the colours of its warmth](../pictures/power-and-heat.webp)

**Power and thermal analysis** (`F10`) shows how warm each chip gets, where voltage is lost, and what happens in the first
microseconds after you plug it in. As a command: `ecad simulate board.kicad_pcb`.

![The same board in 3D, each part in the colour of its inside](../pictures/warmth-in-3d.webp)

**See it in 3D**, or the tick **How warm it gets** in the 3D view, puts the same colours on the board in 3D. There each
part has the colour of its inside, and the pointer tells its temperature. A grey part can't be simulated yet, so nobody
knows how warm it gets.

### Where voltage is lost

![The copper of a supply in the colours of what is lost along it](../pictures/lost-voltage.webp)

Copper is no perfect wire. **Lost voltage** at the top of the list colours the copper of one supply by what is lost up to
each place: dark blue where the current comes in, yellow where the most is missing. Click another supply in the list, or a
layer to see only that one. The pointer tells the volts, and the list tells what each part is short of and where most of
it is lost, so that you know which track to widen. On a ground it is the other way round: its voltage rises.

As a command: `ecad simulate board.kicad_pcb --lost +5V`, with `--picture loss.png` for the colours.

### How long capacitors last

Electrolytic capacitors dry out, twice as fast for every 10 °C more. **How long capacitors last** tells the years for each
of them if the board is always on, from its simulated warmth and the hours that its maker promises. These hours have to be
on the board, in a field `Life` such as `2000 h at 105 °C`, or in the value or description. Without them the list says
**not known** and shows no number. More than 15 years are never told, as makers don't promise more.

### What each part has to bear

It also compares every part with what it is made for: a capacitor for 16 V at 24 V, a transistor with too much at its gate,
a thin contact with a large current. **Closest to what they are made for** lists them, and **Buy capacitors for this
voltage or more** tells what to order where the drawing says nothing. Write the voltage into the value, `10uF 50V`, and it is checked.

No part has exactly its value. **How far off they can be** tells what each supply can be on real boards, and which parts are
the cause. If a supply can get too high for a chip, it says so. Write `10k 0.1%` into a value for a better resistor.

### Is each supply quiet enough?

![The supply of a chip over frequency, with its limit](../pictures/supply-impedance.webp)

A chip takes its current in short bursts, and its supply must not shake. Click a supply in the list: the curve has to stay
below the line in the lit part. If it does not, Falkonda says which capacitor or which copper is the cause and what to
change. **Change this value** does it, on the board and in the schematic.

```text
$ ecad impedance board.kicad_pcb
VCC, 4.99 V
  U9  1.72 Ω at 28.7 MHz  should be 998 mΩ for steps of 250 mA  too high 17.8 MHz to 28.7 MHz
  U9: the way through C4 (32 %), the way through C6 (32 %), the way into U9 itself (30 %)
  To do: put 100 nF (0402) right beside U9. Then all is well.
```

How much its current changes at once is a guess. Your data sheet knows better: type it below the curve, or
`--step U9=100m`. `--spare` lists capacitors that no chip would miss, and `--to FILE.s1p` writes the curve for other programs.

It lists the values that nobody has checked against a data sheet. Give it the ones you know:
`--supply VIN=12`, `--load +3V3=0.5`.

## Sparks and kicks

![A spark at a button: which chip breaks, and what saves it](../pictures/sparks-and-kicks.webp)

You walk over a carpet and touch a plug: several thousand volts jump into your board. And each relay or motor that is switched off
pushes back with hundreds of volts. **ESD and surge** (`Alt F11`, or in the list of *Simulate*) tries both.

- It sends a spark into every pin that a hand or a cable reaches, as the usual test does (IEC 61000-4-2, 4 kV at metal, or choose 2 to 8).
- It says which chip breaks, whether a protection is missing, too weak or too far away, and the smallest thing that helps.
- It switches every relay, motor and coil off, and says if the diode for it is missing or the wrong way round.
- A click on a line shows both places on the board, and the spark over time.

How much a chip bears is taken as usual for chips. If its data sheet says more, write it into its field `ESD`, such as `8kV`.

```text
$ ecad shocks board.kicad_pcb
Sparks of 4 kV, as in the test of IEC 61000-4-2 at metal: 5 pins got one of each sign

At the edge, for hands and cables
  J1: nothing leads sparks away
```

`--kv 8` takes stronger sparks, `--at J1.2` looks at one pin, `--table spark.csv` saves its curves, `--netlist` prints its circuit for SPICE.

> It doesn't replace a test in a laboratory. It sees what breaks, not chips that only stumble and start again, and it doesn't know your case.

## Conducted emissions: noise on the supply cable

A switching supply takes its current in blocks. What its capacitors don't deliver comes through the cable, and disturbs whatever else
hangs on it. **Conducted emissions** (`Alt F10`, or in the list of *Simulate*) shows how much, from 150 kHz to 30 MHz.

- Choose whose limit counts: homes, offices or cars (CISPR 32 and 25, FCC part 15).
- It offers the smallest filter that is enough, with values and footprints. None is offered that makes the supply swing.
- **Draw it into the schematic** puts it between the plug and the supply. *Update the board* brings the parts to the board.
- Place them at the plug, and as far from the converter as it says. Its field goes past a filter that is too near.

```text
$ ecad conducted board.kicad_pcb
  J1 (+12V): 38 dB over the limit at 3.3 MHz
  1. 4.7 µF ceramic, 1.5 µH: 7 dB under the limit
```

`--limit 25-5` takes the strictest limit for cars, `--draw` draws the first filter, `--table noise.csv` saves all tones.

> An estimate, never a pass. Against published measurements it was 3 to 11 dB off in the mean. Only a laboratory can tell.

## First switch-on

Your real board is here. **Board bring-up** (`Shift F10`, or in the list of *Make*) takes you through it: what to look at, what to
measure without power, how to give it power with little current, then each voltage in the order in which it comes up.

![First switch-on: a wrong voltage and its likely causes](../pictures/first-switch-on.webp)

Both tips of your meter are marked on the board. Type what you read. If it is wrong, Falkonda names the parts that would
cause just that, the likeliest first, and where to measure next to tell them apart. A click on one shows where it is.

As a command, `ecad first board.kicad_pcb` prints all steps, and `ecad first board.kicad_pcb +5V=5.02 +3V3=0` names the causes.

It breaks each part once in the simulation and compares. So it knows single mistakes, not two at once, and it can be wrong. On a
board with mains it ends before the power: that is work for somebody who is trained.

## Break each part once

**Failure analysis** (`Alt F12`, or in the list of *Simulate*) opens every part, shorts it and turns it round, one at a
time, and works the board out again each time. The list says what dies, how hot it gets, and whether your test finds it.
The worst comes first. A board with 50 parts takes a few seconds, a large one up to some minutes.

![Break each part once: what a chip that sits the wrong way round does](../pictures/broken-parts.webp)

- A click on a line shows the part and what happens.
- **Where your test measures** begins with the test points of the board, or with its supplies if it has none. Tick others and
  see at once what the test finds then. Below are the places that would find the most.
- **The supply gives at most**: a short on a supply with 0.5 A warms a board, one with 10 A burns it.
- **Save as a table** writes all lines for a spreadsheet, with an empty column for who has checked each of them.

**This list doesn't make a board safe.** It is a start for somebody who knows the rules for the product. It breaks one part at a
time and looks at the board at rest: what a program does, tracks that burn, and what a dying part does to others is not in it.
What hangs on the mains is not tried at all.

As a command: `ecad broken board.kicad_pcb --test +3V3,+5V --table faults.csv`. With names of parts, only those are broken.

## How long the battery lasts

**Battery life** (`Alt B`, or in the list of *Simulate*) runs your real program from the battery until it has slept and woken a few
times, and says how many days that gives. This comes with the version after 0.8.0.

![Battery life: days, what would help and what empties the battery](../pictures/battery-life.webp)

- **Battery**: type what is printed on it, such as `LiPo 1200 mAh`, `CR2032` or `3xAA`. It is kept in the part, on the board and in
  the schematic.
- **Program**: the newest one near the board is taken, or choose one.
- **What would help most** gives the days for each step alone.
- **What empties the battery** lists all that takes a current, the greatest first. A click shows it awake and asleep, and on the board.
- **Not known** names the parts whose current no data sheet told. Type it there, such as `5 uA`.

On boards that others measured, this was off by about a quarter at most, to both sides. A real battery also loses with age and in the cold, and
Wi-Fi takes more where the router is far.

As a command: `ecad battery board.kicad_pcb --battery "LiPo 1200 mAh" --program sleeper.bin`.

## What ages, and when

**Lifetime** (`Alt A`, or in the list of *Simulate*) tells which part goes first, after how many years, and what
would help: relays, fans, batteries, lamps, LEDs, memories, plugs, buttons and capacitors. The shortest line is at the top.

![What ages, and when: a motor, a fan, a plug and a button of a board](../pictures/what-wears-out.webp)

- **On for** is how many hours a day the board is on.
- A click on a part shows what its maker promises, what it has to bear here, and what helps.
- A relay or a plug lasts so many uses. Type how often it is used, such as `20 a day`, and it becomes years. `3 an hour` counts
  only while the board is on. If you let the board run (`F11`) first, its count is offered.
- **Not known** lists the parts that nothing is known of. Type what the data sheet says right there, such as `100000 at 10 A`.
  It is kept in the part, on the board and in the schematic.
- **Save as a table** writes all of it for a spreadsheet.

These are times that most parts reach, and no promise for a single one. Where a number is unsure, the shorter one is taken. A relay
that switches more than 30 V of direct current gets a number only if its data sheet has one for that. Tell if it switches a motor or
a lamp, such as `2 A motor`, as they wear it faster.

As a command: `ecad ages board.kicad_pcb --often K1=20/day --on 8`. `--run 10` lets the board run for ten seconds and counts.

## Antennas

The **network analyzer** (`F12`) measures antennas made of copper, coils for NFC and fast lines, and finds the small
parts that match them.
