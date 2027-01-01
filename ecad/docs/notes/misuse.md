# Used the wrong way

`crates/bench/src/misuse/`, command `ecad misuse`, window `crates/app/src/misuse.rs` ("Misuse analysis", in the list of
*Simulate*). **It never calls a board safe**, and what hangs on the mains or has more than 60 V is not tried. Keep both.
`ecad broken` breaks parts. This breaks what comes from outside.

## How it works

- `bench/src/plug.rs` is the one list of all connectors: what sort each is, who gets to it (anybody, who builds it, the factory),
  what each contact is for, and its family, which tells whose cable fits. Power cycling (`cycle/`) uses it too.
- `cases.rs`: the mistakes at each plug. Turned round, one pin beside, too many volts, the cable of another socket, two pins
  touch, an output or a pin on ground, a wet finger. Only what its shape allows: a plug with a key isn't turned, but the board can
  be wired so. USB isn't shorted to its own 5 V, as its standard asks chips to bear that.
- `mod.rs`, `judge`: the case is put into the simulation at rest. It looks for heat, volts, backward capacitors, cells without a
  fuse, and pins. The ending is the worst of them: can burn, kills parts, may kill parts (nobody told what it bears), new fuse, survives.
- `fix.rs`: a Schottky diode, a P-channel transistor, one that cuts off above a voltage, a fuse that comes back with a diode
  behind it, a fuse in a supply that goes out, resistors in lines. Each is put into the **same simulation, and offered only if it
  works there**, and only if the board still gets its voltages on a good day.
- Which one is best: the cheapest for what it saves. A diode counts 40 ct divided by the voltage on top, for the 0.4 V that it takes:
  at a battery a transistor wins, at 24 V the diode.
- Drawing: `ecad_helper::before_all` gives the pins of the plug a net of their own (`VIN_IN`) and draws the circuit in a free place
  of the page, all lines of a plug in one step. `ecad_finish::add_protection` joins the two, for the command and the window.

## Where the limits come from

- `bears.txt`: pins of 103 kinds of chip. `holds.txt`: chips that protect, and from where on they cut off. Both from memory of
  the data sheets and rounded to the safe side. The list says so to the person. Add a line when a board shows a chip that is missing.
- A chip that nobody knows is named ("nobody told what it bears") and not taken as fine. Above 12 V it counts as dead.
- Protection chips with transistors of their own (LTC4367) switch those off: `gates`. Where their limit is set by resistors it is
  taken as 1.3 times the usual voltage. **The resistors aren't read yet.**
- A fuse without a value is taken as 2 A, and that is said. Order numbers of PTC fuses are read (`MF-PSML075`, `1812L110`).
- Prices are for small numbers and from memory. Four were looked up on 1 January 2027 at a shop: AO3401A 4.7 ct for 100, AO3407A
  from 1.9 ct, AOD409 from 21 ct, SMBJ5.0A from 5 ct. Ours are 5, 6, 30 and 6 ct.

## Checked

- `tests/misuse.rs`, `what_others_published_does_what_they_say`: 24 circuits that others published, each with its link. All 24 end as
  their source says. About 15 s in release. The sources tell what survives and what doesn't, not volts, so that is what is compared.
- `a_good_protection_gets_no_false_alarm`: a fuse that comes back, a transistor, a surge diode, a regulator for 35 V and resistors at the
  pins: everything survives, and nothing is offered.
- 100 public boards of strangers (1 January 2027): 89 have something at their plugs, 11 have no supply that can be found. 985 plugs,
  1,190 mistakes: 45 can burn or burst, 106 kill parts, 215 may kill parts, 1 blows a fuse, 820 survive, 3 were not worked out. For 130
  of the 151 that surely do harm there is a circuit that worked in the simulation. Half of the boards take less than 3.1 s, the slowest 59 s.
  The results were read by eye, and what was wrong was mended (a fuse "MF-MSMF050" taken for an "SMF" surge diode, switches in chips
  without their guard against heat, heat that is there on a good day too). Nobody knows the truth for these boards, so there is no
  number of false alarms.
- More than half (215 of 366) of what isn't well is "may": nobody told what the chip bears. More limits in `bears.txt` make that less.
- **Nothing was ever tried on a real board.**

## Not in it

- Time: the board is looked at when it is at rest. Sparks at plugging in are in [sparks-and-kicks](sparks-and-kicks.md), a supply that
  comes and goes in power cycling.
- What is behind a part that dies.
- Where the new parts go on the board: the person is told to put them right at the plug.
- The new circuit can lie over lines that somebody drew on the page as a frame.
