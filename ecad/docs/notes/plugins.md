# What people install beside their program

The 50 most starred plugins and helpers of KiCad and the best known scripts of Altium and ULPs of Eagle, looked up on 31 December 2026, and what this app has of
them. **Have**: it was there. **New**: built for this list, comes after 0.8.1. **Half**: a part of it, the rest is said. **No**: missing.

Found by: KiCad's own list of packages (repository.kicad.org, which counts no downloads) and searches on GitHub, sorted by stars (read through ecosyste.ms).
Stars say how many liked it, not how many use it. Left out: lists, copies, and what no longer runs.

For users: the guide [Instead of a plugin](../guide/plugins.md). The names are in the search (`plugins.rs`), and a test sees to it that each finds its tool first.
Nothing was copied from any of them; some have licences that would not allow it.

## KiCad

| Stars | Plugin | What it does | State | Where, or what is missing |
| ---: | --- | --- | --- | --- |
| 4767 | [InteractiveHtmlBom](https://github.com/openscopeproject/InteractiveHtmlBom) | Page for soldering by hand | New | Interactive BOM, `ecad build` ([soldering-page](soldering-page.md)) |
| 4113 | [KiCAD-MCP-Server](https://github.com/mixelpixx/KiCAD-MCP-Server), and [537](https://github.com/lamaalrajih/kicad-mcp), [335](https://github.com/oaslananka/kicad-mcp-pro), [94](https://github.com/Ssbullock/kicad-pilot), [85](https://github.com/Copperpour/Copperpour) | An AI works on the design | Have | Work with an AI, `ecad serve`, `ecad skill` |
| 2433 | [freerouting](https://github.com/freerouting/freerouting) | Autorouter | Have | Autoroute, `ecad route`. Its exchange files (new): Export Specctra DSN, Import Specctra session, `ecad dsn`, `ecad ses` |
| 2211 | [kicad-jlcpcb-tools](https://github.com/Bouni/kicad-jlcpcb-tools) | Files for JLCPCB, LCSC numbers | New | Fabrication files, `ecad fab`. Choosing a part in the stock of JLCPCB is missing: needs its database |
| 2097 | [KiKit](https://github.com/yaqwsx/KiKit) | Panels, and files for factories | Have | Panelize, `ecad panel` ([panels](panels.md)). Its stencils to print in 3D: Solder paste stencil, `ecad stencil` (new; nobody printed one yet) |
| 1836 | [easyeda2kicad](https://github.com/uPesy/easyeda2kicad.py), [JLC2KiCad_lib](https://github.com/TousstNicolas/JLC2KiCad_lib) (498) | A part by its LCSC number | Half | Files of EasyEDA are read when dropped. Fetching by number is left out: nobody has shown that LCSC allows it |
| 1770 | [SKiDL](https://github.com/devbisme/skidl) | Circuits as a program | Have | Script console (F9), `ecad script` |
| 1465 | [PcbDraw](https://github.com/yaqwsx/PcbDraw) | Picture of the board | New | Render picture, `ecad photo`; labels at the pins with Pinout picture, `ecad pinout` |
| 1194 | [KiCanvas](https://github.com/theacodes/kicanvas) | Design in a browser | New | Share as web page, `ecad web` |
| 999 | [KiCadRoutingTools](https://github.com/drandyhaas/KiCadRoutingTools) | Autorouter, fanout | Have | Autoroute, Fanout |
| 956 | [altium2kicad](https://github.com/thesourcerer8/altium2kicad) | Reads Altium | Have | Open, Import folder, `ecad import` |
| 897 | [round-tracks](https://github.com/mitxela/kicad-round-tracks) | Round corners of tracks | Have | Fillet tracks, `ecad curve` |
| 877 | [svg2shenzhen](https://github.com/badgeek/svg2shenzhen), [gerbolyze](https://github.com/jaseg/gerbolyze) (422), [svg2mod](https://github.com/mtl/svg2mod) (260) | Drawings become boards | New | Image or logo, `ecad art`. A finished Gerber can't be changed: put it on the board |
| 860 | [jlcparts](https://github.com/yaqwsx/jlcparts) | Search by values in the stock of JLCPCB | Half | `ecad parts find` searches by value in the libraries, the BOM asks shops for prices and stock. Not the whole stock of one shop |
| 844 | [RF-tools](https://github.com/easyw/RF-tools-KiCAD) | Round tracks, via fences, mask over tracks | Have | Fillet tracks, Via stitching, `ecad vias`. Open solder mask over tracks, `ecad track-mask` (new) |
| 817 | [pcb2blender](https://github.com/30350n/pcb2blender) | Board in Blender | New | Export 3D for Blender, `ecad glb` |
| 774 | [KiBot](https://github.com/INTI-CMNB/KiBot) | All files from one command, for each change | Have | The commands, each ends with an error if something is wrong. No one file that lists all outputs |
| 734 | [Kiri](https://github.com/leoheck/kiri), [KiCad-Diff](https://github.com/Gasman2014/KiCad-Diff) (302), [plotkicadsch](https://github.com/jnavila/plotkicadsch) (235), [kicad-git](https://github.com/adamws/kicad-git) (44) | What has changed, with git | Have | Compare versions, `ecad diff`, `ecad merge --git` |
| 724 | [Fabrication-Toolkit](https://github.com/bennymeg/Fabrication-Toolkit), [wokwi's](https://github.com/wokwi/kicad-jlcpcb-bom-plugin) (205) | Files for JLCPCB | New | As above. `JLCPCB Rotation Offset` is read |
| 713 | [kicadStepUp](https://github.com/easyw/kicadStepUpMod) | Board and case together | Have | Export STEP, Check in enclosure, and the CAD half of Falkonda |
| 630 | [KiCost](https://github.com/hildogjr/KiCost), [KiBoM](https://github.com/SchrodingersGat/KiBoM) (373) | Parts list with prices | Have | Bill of materials, `ecad parts buy` |
| 587 | [kicad_scripts](https://github.com/NilujePerchut/kicad_scripts) | Teardrops | Have | Teardrops, `ecad teardrops` |
| 553 | [kbplacer](https://github.com/adamws/kicad-kbplacer), [KLEPlacement](https://github.com/gauravmm/KLEPlacement) (4) | Keyboards by their layout | New | Keyboard layout, `ecad keyboard`. Lays no tracks by a template: Autoroute does it |
| 478 | [KiBuzzard](https://github.com/gregdavill/KiBuzzard), [kobeestudio](https://github.com/mrcpuddington/kobeestudio) (78) | Labels in boxes | New | Label in a box, `ecad label`, `ecad code` |
| 419 | [Kicad_action_plugins](https://github.com/MitjaNemec/Kicad_action_plugins), [ReplicateLayout](https://github.com/MitjaNemec/ReplicateLayout) (138), [HierarchicalPcb](https://github.com/gauravmm/HierarchicalPcb) (62) | Layouts again, lengths, pad swap, archive | Have | Replicate layout, Tune length, Pin and gate swap, `ecad parts keep` |
| 404 | [OrthoRoute](https://github.com/bbenchoff/OrthoRoute) | Autorouter on a graphics card | Have | Autoroute, on the processor |
| 296 | [kicad-action-scripts](https://github.com/jsreynaud/kicad-action-scripts), [viastitcher](https://github.com/weirdgyn/viastitcher) (117) | Vias all over an area | Have | Via stitching, `ecad vias` |
| 277 | [Import-LIB](https://github.com/Steffen-W/Import-LIB-KiCad-Plugin) | Downloads of part sites | Have | Import parts, `ecad parts add` |
| 185 | [kicad-boardview](https://github.com/whitequark/kicad-boardview) | File for repairs | New | Export board view, `ecad board-view` |
| 175 | [KiPI](https://github.com/drewsum/KiPI), [KiCad-Parasitics](https://github.com/Steffen-W/KiCad-Parasitics) (72) | Losses and impedance of supplies | Have | Power and thermal analysis, `ecad impedance`, `ecad simulate` |
| 154 | [Stretch](https://github.com/JarrettR/Stretch) | Board to SVG, change it, and back | No | Drawings come in (Image or logo, outline from DXF), a whole board doesn't go round |
| 124 | [kicad-breadboard](https://github.com/kerstensrobin/kicad-breadboard) | Circuit on a breadboard | No | |
| 108 | [kicad-action-tools](https://github.com/easyw/kicad-action-tools) | Grid, annular rings, drawings to a layer | Have | Align to grid, the check, the layer of what is selected |
| 106 | [kimotor](https://github.com/cooked/kimotor) | Windings of motors | Half | The coil designer (task of its own, same version) makes each coil, in a ring with Circular array; joining them to phases is by hand |
| 89 | [WireIt](https://github.com/devbisme/WireIt) | Nets made on the board | Half | Pin and gate swap. Nets come from the schematic here |
| 87 | [PCBWay](https://github.com/pcbway/PCBWay-Plug-in-for-Kicad), [AISLER Push](https://github.com/aislerhq/PushForKiCad) (61) | Orders with one click | No | Left out: needs their service and sends the design there |
| 83 | [kicad-python](https://github.com/atait/kicad-python), [pykicad](https://github.com/dvc94ch/pykicad) (68) | Boards from Python | Have | `ecad script`, in our own language |
| 75 | [KiField](https://github.com/devbisme/KiField) | Fields as a spreadsheet | Have | Symbol fields table, `ecad table` |
| 65 | [KiVar](https://github.com/markh-de/KiVar) | Variants | Have | Assembly variants, `ecad variants` |
| 63 | [gerber_to_order](https://github.com/asukiaaa/gerber_to_order), [gerberzipper](https://github.com/g200kg/kicad-gerberzipper) (62) | Gerbers in a zip | Have | `…-gerber.zip` of Fabrication files |
| 54 | [PlaceFootprints](https://github.com/MitjaNemec/PlaceFootprints) | Parts in a circle or grid | New | Circular or grid array, `ecad array` |
| 49 | [pinout-generator](https://github.com/CGrassin/kicad-pinout-generator) | Table of the pins of a plug | New | Pinout picture, `ecad pinout`; Fabrication drawings, view *pins of a plug*; `ecad pins` writes them as code |
| 36 | [SparkFun Panelizer](https://github.com/sparkfun/SparkFun_KiCad_Panelizer) | Panels | Have | Panelize |
| 0 | [kicad2gcode](https://github.com/andresarmento/kicad2gcode), and programs of their own: FlatCAM, pcb2gcode, CopperCAM | Milling at home | New | Mill at home, `ecad mill` |

## Altium and Eagle

There is no count for them. Altium's come from [scripts-libraries](https://github.com/Altium-Designer-addons/scripts-libraries) (600 stars) and
[its next](https://github.com/RnDMonkey/Altium-Scripts); Eagle's from two lists of element14, "The 20 most popular Eagle ULPs of all time" and "Eagle ULPs every user
should know".

| Script | What it does | State | Where, or what is missing |
| --- | --- | --- | --- |
| Distribute, FormatCopy, MoveToLayer | Spacing, looks, layers | Have | Distribute, Select similar, the panel of what is selected |
| Fillet | Round corners | Have | Fillet tracks |
| QuickSilk, AutoPlaceSilkscreen | Names beside parts | Have | Silkscreen names, `ecad names --fix` |
| FindUnmatchedPorts, SelectBadConnections | Ends that lead nowhere | Have | ERC and DRC |
| ReturnViaCheck | Vias without ground beside them | Have | Return current path |
| CurrentCalculator | Amps of a track | Have | Inspect (`?`), `ecad intent`, Power and thermal analysis |
| StitchingVias, ThievingPads, TestpointMaker, LengthTuningHelper | As they say | Have | Via stitching, Copper balancing, Test points, Tune length |
| RadialComponentPlacement, SpiralTrack | Rings, coils | New | Circular or grid array; the coil designer |
| RenumberPads | Numbers of pads | Have | Footprint editor, `ecad parts pads` |
| AddWireStubsSch | Short wires with labels at all pins | New | Label open pins, `ecad label-pins` |
| pcb-gcode, mill-outlines | Milling | New | Mill at home |
| drill-aid | White points in pads, for the drill | New | Etch at home, `ecad etch`: the copper on film or for toner. Nobody has etched one from it yet |
| bom, mountsmd, teardrops, renumber-sheet, change-text | As they say | Have | BOM, positions, Teardrops, Annotate, Find and replace |
| import-bmp | Pictures | New | Image or logo |
| zoom-unrouted, length-freq-ri | Open ends, lengths | Have | Next unrouted connection (`J`), Tune length |
| exp-lbr, diff-sch-lbr | Library out of a design, parts that differ | Half | `ecad parts keep`; Update from library compares only with a library that is shared |
| importbom, wirelist | Lists in and out | Have | `ecad table --from`, `ecad netlist` |

## Checked against others
- **DSN and SES** (1 January 2027): our file and the one that KiCad 11 writes, both through Freerouting 2.3.0 with 10 passes, then KiCad's check. Tracks were taken off
  before. Ours counts parts as they lie, each with its own image, so nothing is turned or mirrored by the other program.

  | Board | Open before | Open after, our file | Open after, KiCad's file | New faults, ours | New faults, KiCad's |
  | --- | ---: | ---: | ---: | --- | --- |
  | blink (555) | 12 | 0 | not tried | none | |
  | pic_programmer | 86 | 5 | 4 | none | 4 holes too near to tracks, 4 at the edge |
  | interf_u | 169 | 11 | 10 | 8 vias that lead nowhere | 6 of the same |
  | weather station | 77 | 8 | not tried | 48 tracks thinner than allowed (Freerouting does it), 2 vias that lead nowhere | |

## Tried by hand
On 1 January 2027, in the running window (Linux, a board with 35 parts), 60 of the names above were typed into the search and what came was opened. Every *Have* and *New* of the
lists was among them. What that showed, all mended:
- `fillet` opened the teardrops, `Import LIB` a SPICE model, `KiCad Parasitics` the dialog for files. `Multiboard`, `easyeda2kicad` and `drill-aid` found nothing.
  Names are now also found with other hyphens or none (`joined` in `search.rs`).
- There was no print for etching at home at all. *Etch at home* came out of it.
- *Update from library* tells about changed parts only if the library is shared with a team.
- If no program of the computer opens a file that was written, the window says where it lies. Before, it only said that it can't be shown.

Not tried: on Windows or a Mac, with a real printer, etching bath, milling machine or 3D printer. Traps: coils come from the coil designer, not from here; the picture in the browser,
the script and what an AI does were only opened, their own notes say how they were checked.
