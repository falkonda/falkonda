# Instead of a plugin

Do you come from KiCad, Altium or Eagle, with a handful of plugins, scripts or ULPs that you can't do without? Most of what they do is a tool here. This page says which.

![The name of a plugin finds the tool that does the same](../pictures/plugin-names.webp)

**The short way:** press `Ctrl K` and type the name of your plugin, such as *KiKit*. The search knows it and shows the tool. *After 0.8.0*

Nothing has to be installed, nothing breaks with the next version, and each of these works as [a command](commands.md) too.

## From KiCad

| You used | It is here | How |
| --- | --- | --- |
| Interactive HTML BOM | **Interactive BOM** | [Solder it by hand](solder-by-hand.md). *After 0.8.0* |
| Freerouting, KiCadRoutingTools, OrthoRoute | **Autoroute** | [Place and route](place-and-route.md). Or go on with yours: [another autorouter](place-and-route.md#or-let-another-autorouter-do-it). *After 0.8.0* |
| JLCPCB Tools, Fabrication Toolkit, GerberZipper | **Fabrication files (Gerber)** | [Files for the factory](make.md) |
| KiKit, SparkFun Panelizer | **Panelize** | [Several boards on one sheet](panels.md) |
| KiKit stencil | **Solder paste stencil** | [A stencil from your 3D printer](solder-by-hand.md#a-stencil-from-your-3d-printer). *After 0.8.0* |
| KiCAD MCP Server | **Work with an AI** | [Work with an AI](work-with-an-ai.md) |
| SKiDL, kicad-python | **Script console** | [Commands and scripts](commands.md#4-write-a-script) |
| KiBot | **Fabrication files (Gerber)** | [Check each change by itself](commands.md#3-check-each-change-by-itself) |
| PcbDraw | **Render picture** | [A picture of the finished board](drawings.md#a-picture-of-the-finished-board). *After 0.8.0* |
| PinOut Generator | **Pinout picture** | [Which pin is which](drawings.md#which-pin-is-which-a-pinout-picture). *After 0.8.0* |
| KiCanvas | **Share as web page** | [A web page](drawings.md#to-show-the-whole-design-a-web-page). *After 0.8.0* |
| pcb2blender | **Export 3D for Blender** | [For Blender](drawings.md#for-blender-and-for-web-pages-gltf). *After 0.8.0* |
| kicadStepUp | **Export STEP** | [For the case: STEP](drawings.md#for-the-case-step), [Does it fit its case?](check.md#does-it-fit-its-case) |
| altium2kicad | **Import folder** | [Designs from other programs](import.md) |
| Ultra Librarian, SnapEDA, Import-LIB | **Import parts** | [Find and buy parts](parts.md) |
| Round Tracks | **Fillet tracks** | [Lay tracks yourself](by-hand.md) |
| ViaStitching, Via Fence Generator, RF-tools | **Via stitching** | [Lay tracks yourself](by-hand.md) |
| Mask Expander of RF-tools | **Open solder mask over tracks** | [Bare copper over tracks](by-hand.md#bare-copper-over-tracks). *After 0.8.0* |
| ReplicateLayout, HierarchicalPcb | **Replicate layout** | [Use a finished layout again](place-and-route.md#use-a-finished-layout-again) |
| SaveRestoreLayout | **Design blocks** | [Bigger schematics](bigger-schematics.md#use-a-circuit-again) |
| PlaceFootprints | **Circular or grid array** | [Parts in a ring or in rows](patterns.md#parts-in-a-ring-or-in-rows). *After 0.8.0* |
| kbplacer, KLEPlacement | **Keyboard layout** | [A keyboard](patterns.md#a-keyboard). *After 0.8.0* |
| KiMotor | **Coil of tracks** | [A coil of tracks](patterns.md#a-coil-of-tracks). *After 0.8.0* |
| svg2shenzhen, Gerbolyze, svg2mod | **Image or logo** | [Your logo](patterns.md#your-logo). *After 0.8.0* |
| KiBuzzard | **Label in a box** | [A label in a box](patterns.md#a-label-in-a-box-and-a-qr-code). *After 0.8.0* |
| Kiri, KiCad-Diff, plotkicadsch | **Compare versions** | [Compare two versions](compare.md) |
| KiCost, KiBoM, jlcparts | **Bill of materials (BOM)** | [Buy the parts](parts.md#buy-the-parts) |
| KiField | **Symbol fields table** | [Change many parts at once](bigger-schematics.md#change-many-parts-at-once) |
| KiVar | **Assembly variants** | [One board, several versions](bigger-schematics.md#one-board-several-versions-of-it) |
| KiPI, KiCad-Parasitics | **Power and thermal analysis** | [Power and heat](power-and-heat.md) |
| kicad-boardview | **Export board view** | [For whoever repairs it](drawings.md#for-whoever-repairs-it-a-board-view). *After 0.8.0* |
| FlatCAM, pcb2gcode | **Mill at home** | [Mill it at home](mill-at-home.md). *After 0.8.0* |

## From Altium

| You used | It is here | How |
| --- | --- | --- |
| RadialComponentPlacement | **Circular or grid array** | [Parts in a ring or in rows](patterns.md#parts-in-a-ring-or-in-rows). *After 0.8.0* |
| SpiralTrack | **Coil of tracks** | [A coil of tracks](patterns.md#a-coil-of-tracks). *After 0.8.0* |
| QuickSilk, AutoPlaceSilkscreen | **Silkscreen names** | [What is printed on it](board-shape.md#what-is-printed-on-it) |
| ReturnViaCheck | **Return current path** | [Fast signals and radio noise](signals.md#where-the-current-comes-back) |
| StitchingVias | **Via stitching** | [Lay tracks yourself](by-hand.md) |
| ThievingPads | **Copper balancing** | [Better for the factory](better-for-the-factory.md#copper-spread-evenly) |
| TestpointMaker | **Test points** | [Better for the factory](better-for-the-factory.md#places-for-test-probes) |
| LengthTuningHelper | **Tune length** | [Lay tracks yourself](by-hand.md) |
| AddWireStubsSch | **Label open pins** | [Draw a circuit](schematics.md). *After 0.8.0* |

## From Eagle

| You used | It is here | How |
| --- | --- | --- |
| pcb-gcode.ulp, mill-outlines.ulp | **Mill at home** | [Mill it at home](mill-at-home.md). *After 0.8.0* |
| drill-aid.ulp | **Etch at home** | [Etch it at home](etch-at-home.md). *After 0.8.0* |
| bom.ulp | **Bill of materials (BOM)** | [Buy the parts](parts.md#buy-the-parts) |
| import-bmp.ulp | **Image or logo** | [Your logo](patterns.md#your-logo). *After 0.8.0* |
| mountsmd.ulp | **Fabrication files (Gerber)** | [Files for the factory](make.md) |
| zoom-unrouted.ulp | **Next unrouted connection** | press `J` |
| renumber-sheet.ulp | **Annotate** | [Draw a circuit](schematics.md) |
| teardrops.ulp | **Teardrops** | [Teardrops](by-hand.md#teardrops) |
| change-text.ulp | **Find and replace** | [Find and replace](bigger-schematics.md#find-and-replace) |

## What is not here

- **Parts by their number at LCSC.** There is no import by the number alone: we don't know that LCSC allows programs to fetch them. Save the files of the part from
  EasyEDA and drop them on the window: that works.
- **Ordering with one click.** The plugins of PCBWay and AISLER do that. Here you upload the files yourself. It takes a minute, and no factory gets your design before you say so.
- **A breadboard to practise on.** Run the circuit on the screen instead: [Run your board](run.md).

**Do you miss one?** [Tell us](https://github.com/falkonda/falkonda/issues) what it does for you, and how you use it. What most people miss comes first.
