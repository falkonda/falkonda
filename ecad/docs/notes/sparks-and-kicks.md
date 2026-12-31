# Sparks from hands, and coils that are switched off

`crates/bench/src/shock/`, command `ecad shocks`, window `crates/app/src/shocks.rs` ("Sparks and kicks", Shift F12, in the
list of *Simulate*). What is said comes from `words.rs`, for both.

## How it works

- `gun.rs`: the gun of IEC 61000-4-2 at metal. Two branches (150 pF, 330 Ω, 2.475 µH, and 9.02 pF, 211 Ω, 142 nH) instead of the
  usual single one, because one alone misses the first peak or the second hump. `standard` is the formula that the standard prints.
- `zone.rs`: a small circuit around the pin: the copper on the way (length over the plane next to it, about 0.4 to 0.8 nH for
  each mm), resistors, beads, capacitors with their own inductance, protections, and the pins of chips with their diodes. At most
  14 parts; chips and protections first, or they are lost among the capacitors of a supply.
- `clamp.rs`: what a chip bears. 4 A for 100 ns if nobody tells more, less for a gate. A field `ESD` of the part (`8kV`,
  `2kV HBM`, `5.5A`) or the list of families that are made for plugs (RS-485, USB switches) wins. Short pulses: the power that
  breaks silicon falls with the square root of time (Wunsch and Bell).
- `spark.rs`: one spark of each sign into each pin that a cable or finger reaches. `Reach`: outside (plugs known by name, or at
  the edge), finger (buttons, card slots), inside (pin headers: only a remark). The cure is tried in the same circuit, the smallest
  first: move the protection, add one, add a resistor. `is_open` if copper isn't laid yet.
- `kick.rs`: finds coils like the running board does (`live/motor.rs`), the transistor or driver that switches each, and what
  catches the current. Relays get L and R by their value, else usual ones (`is_guess`, said in the text).

## Checked

| What | Result |
| --- | --- |
| Gun into 2 Ω at 4 kV, against the standard | peak 15.1 A (15), rise 0.85 ns (0.8), 8.35 A at 30 ns (8), 4.30 A at 60 ns (4). 8 % too much charge |
| Two chips that a university measured until they broke | XC866 5.7 kV (measured 5.5), TJA1041 2.7 kV (2.5) |
| The worked example of Texas Instruments, SLAA530, at 8 kV | 27.1 V at the diode (26.5), 1.43 A into the pin (less than 1.47) |
| ngspice, the circuits of 73 pins of three boards | 71 within 0.02 %, the others 0.6 and 2.3 % (small ringing of supplies) |
| Demo boards of KiCad, pins with a protection at the plug | 204, none warned at 4 kV |
| Relay without a diode | 100 Ω and 0.1 A come to 1300 V, as relay makers measure |

`tests/shocks.rs`, the example `shocks` (`--kv`, `NETLIST=J1.2`, `DUMP=folder`). Time with 4 cores: 0.3 s for a small board, 5 to 10 s
for boards with 200 pins.

## Known gaps

- Only what breaks. A chip that stumbles and starts again (the usual fault in a laboratory) isn't seen.
- Sparks through the air, the case, sparks at a metal plate nearby, and the field of the spark in other tracks aren't simulated.
- What a chip bears is 4 A unless a field tells. Real ones lie between about 2 and 10 A, so a number of kV is good to a factor of two.
- Chips without a diode that switch a coil (`By::Chip`) are judged by their kind, not simulated.
- Coils on the *running* board still make no kick.
- Two wires of one plug that are touched at once, and surges by lightning (IEC 61000-4-5), are not covered.
