# Pairs for 10 Gbit/s and more

Equally long at the end is not enough. A line that falls behind in a bend and catches up at the other end of the board was behind all the way, and turned a part of the signal into noise. `ecad pairs BOARD [NET...]`, and in the window Check, "Pairs, side by side" (`Alt F7`), show where that happens and put it right there. Crate `ecad-pairs`; glass and materials are in `ecad-signal`.

## Where a line falls behind (`along.rs`)
- Both lines are followed from part to part (`Way::trace` of `ecad-returns`), through holes, small parts and the ways inside of chips that footprints tell. `Mark`: a place where both run side by side, with the lag there. `Jump`: a place where the lag changes, with its cause: pads, chip, bend, holes, parts, teeth.
- Plus lag means that the minus line is later. Window and command say "plus" and "minus" instead.
- Allowed is what the kind of signal asks for, and 5 % of a bit at most (`Need`). Where a line is behind only for a shorter way than an edge takes, that is no harm (`Along::late`).
- The names of the two may change at a capacitor (plus becomes minus). So each line is followed by itself, not by the partners of its nets. Other parts that hang on one line only are left out.

## Putting it right (`mend.rs`)
- Old teeth of the pair go first, as they are often at the wrong end. Then teeth of 5 mm at most are laid at each place where the lag would stay too large for longer than an edge, and at the end what is left. `ecad_tune::lay_at` looks for the nearest room.
- A pair is changed only if it gets better by 10 %. Each set of teeth has a small price, so that nobody gets seven of them for the last tenth of a picosecond.
- The rules of the board come first: how far lines may run without each other, lengths, areas that must stay in one piece. If a rule stops it, the result says so (`RULED`), and `--free` or "Mend it against that rule" does it anyway. That is the choice of the person.
- Areas are poured once, at the end (`stay_whole`): it takes 7 s on vme-wren.

## The glass (`weave.rs` in `ecad-signal`, `glass.rs`)
- Under one line may lie a bundle of glass (permittivity about 6), under the other resin (about 3). `Section::woven` works out what each of the cloths around a layer does to a pair that runs along its threads: one solution of the field, then what small changes of the material do to it.
- Nobody knows where the threads will lie. So the pair is laid over 400 boards at random, each turned by about 1° as real ones are, along warp or fill. What 19 of 20 stay below is told, and the worst that can happen. More than 10 % of a bit is too much.
- `cloths.txt` has 13 kinds, 7 of them measured by others. If the board doesn't name its glass, the kind that fits the height of the sheet is taken, and it is said that this is a guess.
- **Slight zigzag** (`Tuner::weave` in `crates/route/src/tune/zigzag.rs`): 10° to and fro, three threads wide where there is room. Both lines get longer by the same.
- **Turned board**: a remark on Cmts.User and in the drawing asks the factory to turn the artwork by 10°. No track changes. `ecad_stackup::turned` finds the remark again, and the numbers go by it.

## Materials that change with frequency (`material.rs`)
- `laminates.txt`: permittivity and loss at several frequencies, as the makers print them. Between them a curve of Djordjevic and Sarkar's kind goes through all of them (`Curve`), so that what is faster also has less permittivity. The material is found by its name in the stack; one that nobody knows keeps the values of the board as the curve through one point.
- Rough foil adds loss and delay by Huray's balls (Simonovich's cannonballs), from the roughness that the foil has by its name.
- `ecad pairs --material "Megtron 6 1078" --foil hvlp`, or the lists at the end of the panel, write it into the stack of the board.
- KiCad 11 has the tokens `spec_frequency` and `dielectric_model` in its stack. We keep them and don't write them.

## Checked
- **Loss and delay against a measured line** (Wild River CMP-28, a stripline in FR408HR; test `crates/wave/tests/published.rs`):

| GHz | 5 | 7.5 | 10 | 15 | 25 | 30 | 40 |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Loss, ours against measured | +3.6 % | +4.0 % | +3.0 % | +1.1 % | −2.9 % | −4.2 % | −5.8 % |

  Permittivity from its delay +0.5 to +0.7 %; without what the foil adds −2.1 %. With smooth copper the loss at 40 GHz would be 32 % too low.
- **Bends**: test `crates/pairs/tests/turn.rs` has four of 45°, and each leaves the outer line behind by 2 · d · tan(22.5°), within 2 %. Pairs that people tuned by hand on CM5_MINIMA_3 (HDMI, MIPI, PCI Express) come out equal within 0.07 ps, which nobody had told the program.
- **Glass**: published measurements go from 0 to 15 ps for each inch that a pair runs along the threads. Ours for a pair of 0.1 mm lines, in ps per inch along warp and fill:

| 106 | 1067 | 1078 | 1080 | 2116 | 3313 | 7628 |
| --- | --- | --- | --- | --- | --- | --- |
| 9.2 / 9.5 | 1.7 / 1.4 | 7.1 / 3.9 | 9.3 / 3.5 | 4.8 / 4.9 | 6.7 / 4.0 | 0.4 / 8.0 |

  Against the field worked out anew for each place it is 4 to 15 % too high. Against single lines measured by SiSoft and LeCroy it is within a factor of 2, once too high and once too low: **take it for the size of the thing, not for a number to rely on.**
- **Glass, both lines of real pairs** (arXiv 2304.01909: 21 striplines on 5 boards, 5 mil lines at a pitch of 12 mil, 4.2 inches, Tachyon-100G, kind of glass not told; test `glass_throws_lines_apart_as_far_as_was_measured`): the spread from board to board was measured as 0.64 to 2.33 ps along the glass and 0.19 to 0.49 ps when turned by 10°, the probes included. Ours: 1.61 (1067), 2.50 (1035) and 2.99 ps (1078) along it, 0.04 to 0.06 ps turned.
- **On finished boards** (KiCad's demos), and with the checks of KiCad 11 before and after:

| Board | Done | Late before and after | Findings of KiCad 11 |
| --- | --- | --- | --- |
| vme-wren, 28 pairs | `--mend` | 8, 8 (one for 10 mm instead of 159, the others may not by the rule of 5 mm) | the same, all kinds |
| vme-wren | `--mend --free` | 8, 3 | 6 more lines without each other, which that says before; one length less out of its range |
| Thor carrier, 93 pairs | `--mend` | 7, 4 | the same |
| CM5_MINIMA_3, 18 pairs | `--zigzag` | 1, 1; the glass does 0.3 to 2.5 ps instead of 1.7 to 6.5 on 11 of them | the same, but 112 times "library not found", as the copy lies beside no libraries |
| StickHub, 8 pairs at 10 Gbit/s | `--mend` | 1, 1: no room, nothing changed | |

  vme-wren takes 3 s to look at and about 45 s to mend, the Thor carrier 2 minutes to mend.

## Not in it
- Lines of a pair on different layers, or in different sheets of glass, are not compared for their glass.
- Teeth for a pair at its zigzag. A pair gets either; mend it first, then the zigzag.
- The glass of a sheet with two cloths is taken as two cloths that lie at random to each other.
