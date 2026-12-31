# Where the current of a fast signal comes back

`ecad returns BOARD [NET...] [--all]`, and in the window Check, "Where the current flows" (`Shift F12`). Crate `ecad-returns`.

## Two halves, kept apart
- **What does harm** is said by the tips of `ecad-advice` (`Advisor::troubles`, `signal.rs` and `bare.rs`: gaps, changes of layer, no copper at all), by what a place throws back: 10 % of a signal, 5 % of a clock. `ecad_returns::harm` asks for it and takes no time, so the list and the plain command know all signals at once: 1 s for the 118 of vme-wren with reading it.
- **How it flows** is worked out for one signal (`Back::of`) and only drawn. It never warns by itself. Keep it so: taken over the whole way, small gaps that are harmless one by one add up, and it would name 22 of the 119 signals of vme-wren, a board that works (5 to 56 % by that measure), and TCLK of coldfire (13 %). Example `judge` lists them.
- `words.rs` puts both into the sentences for the window and the command. `Trouble::cause` names the track or holes that cut the copper, `Trouble::fix` is the button.

## How it goes together
- `way.rs`: the longest way of a signal from part to part, on through small parts in line, with the other line of a pair.
- `sheet.rs`: ground and supply of each layer as squares, 128 across the piece of board around the signal (`Back::finely`: 256, which the command takes for named nets).
- `solve.rs`: quick currents flow so that signal and way back store the least energy in their field. The coils of all squares act on each other (`field.rs`, `wave.rs`: by Fourier transform, layer by layer), holes too. Conjugate gradients, with a net of resistors (`ecad_copper::solve::Solver`) in each round that lets nothing gather anywhere. Slow currents are the same net alone.
- Where two supplies meet, the current changes over by the capacitors between them (`Jump`).
- `paths.rs`: the lines of dots, by chance along the current. 320 to measure how far it goes aside, 48 are drawn; with 48 the measure jumped about.

## Checked
- **Archambeault's track like a U** (IEEE EMC Newsletter, fall 2008: 22 in long, 10 mil wide, 10 mil over a plane, ends 4 in apart). His PEEC: 220 nH quick, 845 nH slow; ours finely 236 (+7 %) and 746 (-12 %), with the coarser squares 263 (+19 %). His plane's size isn't given. The way is the same: 94 % right below the track when quick, 1 % when slow.
- How it spreads below a track over a whole plane: 0.489, 0.706 and 0.877 of it within 0.5, 1 and 2.5 mm, by the formula in books 0.500, 0.705 and 0.874.
- A slot across the way (Johnson and Graham, 5 nH/in · D · ln(D/W)): 4 mm long 2.64 nH, by the formula 2.36; 10 mm long 5.79, by the formula 7.71. The formula is a rule of thumb.
- **Finished boards of KiCad's demos**, 14 of them with example `judge`:

| Board | Fast signals | Warned of |
| --- | --- | --- |
| jetson-agx-thor-baseboard | 95 | 0 |
| vme-wren | 118 | 0 |
| CM5_MINIMA_3 | 14 | 0 |
| StickHub, tinytapeout-demo | 8 each | 0 |
| video | 6 | 1: CLKCDA, 234 mm, crosses where the track of TVB3 cuts +5V open, 8 % |
| kit-dev-coldfire | 5 | 0 |
| pic_programmer | 2 | 1: CLOCK-RB6 has no ground below it, 68 %. Its ground is only strips |
| RoyalBlue54L-Feather | 2 | 0 |
| interf_u | 1 | 0 |
| ecc83, complex_hierarchy, multichannel_mixer, One-Air-Max | 0 | 0 |

  Both warnings are right: one sees the cuts on the board.

## Good to know
- Time for one picture: below 1 s on most boards, 3 to 4 s on CM5_MINIMA_3 (6 layers, 58,000 squares) on four cores. Three quarters of it is the net of resistors, 13 to 16 steps in each of about 40 rounds. It gains nothing from a looser end than 1e-4. Ideas: begin with the result of squares twice as large; weigh by the field of whole sheets.
- The crate and `ecad-copper` are built with `opt-level = 3` for tests too.
- Copper has to be filled; the command says so if not. Only areas count as a way back, not tracks in the ground net.
- The current inside of chips and through plugs to other boards is not known.
