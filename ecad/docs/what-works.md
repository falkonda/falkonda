# What works today

| | |
| --- | --- |
| **Schematics** | Several sheets, blocks to use again, variants, electrical check, the parts a chip needs around it drawn for you, power supplies worked out and laid out, their control loops checked, a whole schematic from a list of what the board shall do, tidying up, find and replace, a table to change many parts at once |
| **Parts** | KiCad's whole library built in; search by value or order number; parts made from a data sheet (PDF); downloads from part sites; one library for a team without a server; another part when one can't be had, tried on your board first (after 0.8.1) |
| **Placing** | All parts at once, with a reason for each; any board shape, also from a DXF of the case; several finished boards to choose from: smallest, cheapest, coolest; free pins of the processor chosen so that tracks get short, with a file for the program |
| **Routing** | Whole boards by themselves; by hand with push and shove, pairs, buses, length tuning, and all pads of a chip led out at once; parts lined up or spread evenly with their tracks; widths, gaps, vias and net classes with the limits of four factories |
| **Fast signals** | Layer stack chosen with its reason; widths for each impedance; eye diagrams; a network analyzer for antennas; an estimate of radio noise against FCC and CE limits (never a pass) |
| **Checks** | KiCad's design rules and more, repairs with a preview, gaps for mains voltage, small parts that would stand up in the oven |
| **Simulation** | Whole boards without setup: supplies, heat, start-up, buttons, lamps, displays, sensors, motors and sound; programs for ATmega328P, STM32F103, STM32F4, ESP32-H2, nRF52, RP2040, ESP32, ESP32-C3, ESP32-C6, ESP32-S2 and ESP32-S3, with MicroPython on the last seven and Wi-Fi on the last five; SPICE |
| **Lifetime** | Relays, fans, batteries, lamps, LEDs, memories, plugs, capacitors: which goes first, after how many years, and what helps. A part without data is named, not guessed |
| **Power cycling** | What fails when the board is switched on slowly, plugged in live, unplugged for a moment and plugged in again, and the cure (not measured on a board yet) |
| **ESD and surge** | What a static discharge at a plug or button, or a relay that is switched off, breaks, and the smallest thing that protects it (no replacement for a laboratory) |
| **Used the wrong way** | A battery turned round, 24 V into the 5 V plug, an output on ground: what survives at each plug, what dies, and the circuit of a few cents that saves it, drawn by one click (after 0.8.1; no proof that a board is safe) |
| **Board bring-up** | Where to measure on the real board, step by step, what it should be, and which part is probably broken if it is not |
| **Broken on purpose** | Each part open, shorted and turned round once in the simulation: what dies, how hot it gets, and whether your test would find it. A list to check, not a proof that a board is safe |
| **Solder joints** | Which crack first in a pocket, in a car or on a machine, and what helps. Within a factor of two in 51 of 66 published tests. Comes with the version after 0.8.1 |
| **In its case** | A case from a STEP file around the board: plugs, buttons, lamps and screens that miss their openings, parts in the way, fingers near the mains, antennas in metal, and how warm it gets inside |
| **3D** | Real bodies with colours, in any colour of solder mask |
| **Import** | Altium, Eagle, EasyEDA (Standard and Pro), Allegro, OrCAD, PADS, DipTrace, CADSTAR, P-CAD, LTspice with its simulation, Sprint-Layout, gEDA with Lepton EDA, KiCad back to version 4, and Gerber files, drill files and ODB++ |
| **Boards that bend** | Rigid boards with flexible parts, and boards of film with stiffeners: drawn on the board, checked for radius, holes and tracks, folded in 3D and as STEP with what is in the way, and in the factory files |
| **Several boards** | One product of several boards: which plug goes to which, over which cable, what is wrong between them, all of them in 3D with what is in the way, a new board that fits the plugs of another one, and all files in one go |
| **Factory** | Gerbers, drill files, part positions, parts list, electrical test, PDF, which factories can make the board, several boards on one sheet, and after 0.8.1 a page for soldering by hand, what makes a board dear, lists for JLCPCB, files for a small milling machine, and a printed stencil for solder paste |
| **Showing it** (after 0.8.1) | Pictures of the finished board and its pinout, the whole design as a page for any browser, glTF for Blender, a board view for repairs |
| **Patterns** (after 0.8.1) | Parts in rings and rows, keyboards by their layout file, logos, labels and QR codes |
| **Earlier versions** | What each save replaces is kept, and comes back with one click or `ecad earlier`. What has changed is told in words and shown in colours, also against git or another file, with what the board does differently: volts, heat, start, lights and fast signals, and the work of two people is put together |
| **Automation** | Scripts in [PartScript](https://github.com/falkonda/PartScript), and a server (MCP) and a [skill](https://github.com/falkonda/falkonda/blob/main/ecad/.agents/skills/ecad/SKILL.md) for language models |

