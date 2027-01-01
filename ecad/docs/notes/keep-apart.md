# What has to stand away from what
The placement knows by itself which parts disturb each other, how far they have to be apart and why. If there is no room, it says
what that costs, in dB, °C, µT or years, and never does it silently.

## State (2026-12-31)
- **One list**: `arrange/src/distance.rs`. `Known::of` runs the simulation once for each `Problem` and asks who knows a distance;
  `all` makes a `Distance` of each, with its `Why`; `Why::reason` and `Why::source` are what people read.
- **In the search**: `Way::Far` in `through.rs`, for filters, antennas, compasses and what a person said. Weak signals (`Way::Quiet`) and
  warmth (`heat.rs`) had costs already, which are as before; the list only names them.
- **In the points**: habit "Kept apart" in `review.rs`, without weak signals and warmth. `Review::price` makes a layout that misses a
  distance count as larger or longer in `trial.rs`, or making the board smaller would always win.
- **By hand**: the field `Far from`, such as `U1 20 mm, L2`. Without a number it is what the checks know, at least 10 mm. It is measured
  between the bodies. A distance that isn't kept is an error in `broken`, so in `ecad drc` and the list of the window, and the factory files wait.
- **With the mains**: `finish/src/distances.rs` adds the insulation of `ecad-isolation`, as that crate stands above `ecad-arrange`. The
  rules of the board enforce it (see [isolation](isolation.md)); the list only shows the narrowest place between two parts.
- **Commands**: `ecad distances BOARD [--json]`, `ecad fix FILE L2 far from U1 20`; `ecad make` says what is too near, `ecad why BOARD PART` too.
- **In the window**: the row "Place" of a part, "far from another part…"; the reasons of a part; the points beside a layout.

## Each distance and where it is from

| What | From what | mm | Source |
| --- | --- | --- | --- |
| copper in front of a filter | the converter behind it | worked out, mostly 5 to 15 | `Bench::fronts`: 6 dB below CISPR 32 class B, by our own rule of thumb for the field ([conducted-emissions](conducted-emissions.md)) |
| antenna, from its own area | coils of other converters | 15 | [Espressif, Hardware Design Guidelines](https://docs.espressif.com/projects/esp-hardware-design-guidelines/en/latest/esp32/pcb-layout-design.html): 15 mm free on all sides. That a coil is what matters is our own opinion |
| magnetic sensor | the same coils | 10 | [Bosch Sensortec about the BMM150](https://community.bosch-sensortec.com/t5/MEMS-sensors-forum/BMM150-located-close-to-an-inductor/m-p/16616), an answer in their forum |
| crystal, weak signal | the same coils | 5.5 | **own opinion**, which most boards of professionals keep to |
| sensor of temperature, humidity, pressure | what makes heat | where it is 2 °C | the sheet of `heat.rs`; 2 °C is **our own opinion** |
| capacitor with a liquid | what makes heat | where it is 10 °C | half the life for each 10 °C, Nippon Chemi-Con ([ageing](ageing.md)) |
| the mains | what people touch | by voltage | IEC 60664-1 ([isolation](isolation.md)) |
| what the field names | what it says | its number, else 10 | 10 is **our own opinion** |

What is lost: a field falls with the third power of the distance from the middle of the coil (60 dB for ten times as far). µT at a
compass are those of a straight wire, 0.2 µT·m/A ([NXP AN4247](https://community.nxp.com/pwmxy87654/attachments/pwmxy87654/sensors/2925/2/AN4247.pdf)), so more than a coil in metal really leaks: "up to".

## Checked (31 December 2026)
- **The board of the task**, a buck converter with a filter, by `ecad make`: the filter was 5 mm from the converter and the cable 12 dB over
  the limit. Now they are 11 mm apart and it is 7 dB under it, on 2.3 cm² instead of 2.5, with every connection. Forced onto 14 x 9 mm it says
  that L2 is 8.0 mm away instead of 9.2 and what is left to the limit. Calculated, never measured on a real board.
- **120 real boards**, 100 public ones from GitLab and 20 of KiCad: no crash. Only 6 have one of the four searched distances. The people who
  drew them keep nearly all of them; one antenna has 9.2 mm to a coil instead of 15.
- **These 6 placed before and after**, connections by the example `score --drawn` (4 to 12 tries): 4024 to 3970, 9848 to 9493, 3163 to 3207,
  7579 to 7579, 34758 to 34901 mm, and ssl-main-pcb 1118 to 1119 (24 tries). With 4 tries only one of them looked 9 % longer: chance, use 12.
- **Routed too**, no errors and nothing open before or after: Charge_Amplifier_Unit 3317 to 3350 mm; ssl-main-pcb 6728 to 6505 mm
  and 250 to 220 vias in the sum of 8 tries (the first 4 alone said +4 %: single tries differ by a quarter). The other four were not routed.
- **Not always kept, even with room**: in one of the 4 later tries the antenna of ssl-main-pcb stood 14 mm from the coil instead of 15 (about
  1 dB), before in 3 of 4, down to 9.6 mm. `ecad arrange` says so now as well.
- **What a missed distance costs** in the search (`LOUD` 0, 24 or 48) changed nothing that could be measured on ssl-main-pcb.

## Good to know
- A coil whose converter is the chip itself is left out: nothing can be far from its own coil.
- Boards without one of the four searched distances come out the same as before.
- `Bench` has parts beyond the footprints, for what hangs on a plug. Ask for `part < footprints.len()` first; 25 of 120 real boards crashed.
- The search wants 1 mm more for filters (`TRACKS`), as tracks lead nearer than pads.
- Load resistors that only stand in for a load get hundreds of °C; above 200 °C (`UNBELIEVABLE`) warmth asks for no distance.
- Modules with a plug instead of an antenna (`-32U`, `-1U`) have no antenna (`edge::antenna`).

## Missing
- Loudspeakers and other magnets beside compasses, motors' drivers, relays; antennas printed as copper without a footprint of `RF_Antenna`.
- Cables that leave the board, and shields: a metal lid over the converter would do instead of the distance.
- Warmth has its limit for each pair and not for all hot parts together.
