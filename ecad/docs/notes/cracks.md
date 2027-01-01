# Joints that crack

`ecad cracks BOARD`, in the window *Solder joint fatigue* (Alt J, in the list of *Simulate*). It tells which solder joints crack
first from warm and cold in turn, from shaking and in a fall, after how many years or falls, and what helps. Where the board is
used is picked in words; nobody needs a formula.

| File in `crates/bench/src/cracks/` | |
| --- | --- |
| `uses.rs` | Desk, pocket, outside, machine, truck, car, under the bonnet, engine: each with the source of its numbers. Reads `60=2/day`, `3@120=20`, `1.5m` |
| `joints.rs` | What holds a part (chip, ceramic case, balls, bare chip, pads below, leads), its size and weight, and why some get no number |
| `plate.rs` | The board as a bent plate of triangles, held at its screw holes, with the weight of its parts: how it swings |
| `shake.rs` | How far that bends the board below each part, in a shake (Miles) and in a fall (half a sine) |
| `rules.rs` | From stretch and warmth to a life, each formula and constant with its source |
| `proof.rs` | The published tests for shaking, falls and swinging; those for warm and cold stand in `rules.rs` |
| `mod.rs` | `Joints`: the board once, then any use. `helps` builds each idea and works it out again |

## The rules

- **Warm and cold:** Engelmaier's model with his constants for solder with and without lead (IPC Midwest 2009). The swing is the
  larger one of the air's and of what the part itself warms up, from the simulation.
- **Shaking:** Steinberg's exponent of 6.4, but by how much the board bends *below the part*. His own rule by the size of the board
  came out 45 times too short for a large circuit.
- **Falls:** the same rule, flat on a hard floor, 1,500 g for 0.5 ms from 1.1 m as in JESD22-B111, and by the root of the height for others.
- **Ceramic capacitors** break when the board is bent: Keimasi's limits by size (Maryland 2007), for a board that was bowed by 0.75 %
  and is screwed flat, and for a fall. Capacitors up to 1 nF are taken as tough.
- The first number is when 1 of 100 boards has a crack, the second when half of them have.

## Against published tests

Within a factor of two: **51 of 66**. 11 are too short, 4 too long. The tests fail as soon as one of these counts gets worse.

| | Within a factor of two | Too short | Too long |
| --- | --- | --- | --- |
| Warm and cold, 29 tests | 24 | 4, down to 0.24 | 1: a QFN of 9 mm, 2.7 |
| Shaking, 22 tests | 15 | 5, down to 0.05 | 2: 3.1 and 2.1 |
| Falls, 15 tests | 12 | 2, down to 0.28 | 1: 2.9 |

- Chip resistors shaken by a sine come out up to 20 times too short: 1210 and 2512 bore far more at Maryland than in any random shake.
- Ageing: aged balls break earlier. The rule is near the aged ones (0.73), so it is short for new ones (0.37).
- The 2512 of Auburn lasted four times as long as the same size at Ansys and at Smetana. The rule goes by those two.

## Somebody trusts these numbers

Where one may be off, it is rather too short. What to know:

- **Beside a screw** the board is stretched nearly as much as Fan and Ranouta calculated and measured: 4,500 millionths instead of
  5,000, and in the middle 2,500 instead of 3,100. The life there is still on the short side, as a fall first presses these
  joints together and pulls only when the board swings back. Nothing was found for nearer than 3 mm.
- A board without two screw holes is taken as held at its two shorter sides, and the page says so. Clips, rails and a case that
  holds it at its edge are not known.
- A case, foam or a fall on an edge make a fall softer. Not counted.
- Underfill and glue have no number: it depends on which glue. Coating and potting are not known either; hard potting can make it worse.
- No number, but named with the reason: joints in holes, plugs and switches (hands break those), modules on a board, parts much larger
  than any that was tested.
- A board whose simulation fails still gets its joints, without the warmth that its parts make. `is_cold` says why.
- A thicker board does not help a soft one in a fall, so that is offered only where it does.
- Nothing here was measured on a real board of ours.

## Sources that can be read

Warm and cold: [Engelmaier](https://www.electronics.org/system/files/technical_resource/E12%26S01_01.pdf),
[Ansys](https://imapsource.org/article/147192.pdf) (IMAPS 2025), Libot and Milesi (SMTA Journal 38-1, 2025),
[Smetana and others](https://www.electronics.org/system/files/technical_resource/E6%26S28_01.pdf), T. Sanders (Auburn 2016, with the
tests of iNEMI), Zhou Hai (Auburn 2013). Shaking: [Irvine](https://www.vibrationdata.com/tutorials2/electronic_rd_n.pdf) after
Steinberg, JCAA/JG-PP, [Y. Zhou](https://drum.lib.umd.edu/handle/1903/9253) (Maryland 2008),
[Muthuram and Saravanan](https://doi.org/10.1007/s10836-024-06151-5) (2024), Lindström and Casen (Chalmers 2023). Falls:
[Kraemer and others](https://doi.org/10.1109/ESIME.2010.5464560) (2010), P. B. Gregory (Maryland 2010),
[Fan and Ranouta](https://doi.org/10.1109/TCPMT.2012.2204884) (2012). Capacitors:
[Keimasi](https://drum.lib.umd.edu/handle/1903/4257) (Maryland 2007). Paid standards such as IPC-SM-785 were not used.

Tests: in `rules.rs`, `proof.rs`, `plate.rs`, and `crates/bench/tests/cracks.rs`, `crates/app/tests/app/cracks.rs`, `crates/cli/tests/cracks.rs`.
