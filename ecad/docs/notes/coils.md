# Coils and transformers made of tracks

State: 1 January 2027. Crate `ecad-winding`, solver `ecad_fields::turns`; window *Coil designer* (`crates/app/src/coils.rs`, in the
list *Place* and with a right click on an inductor or transformer); command `ecad coil` (`crates/cli/src/wind.rs`).

**How it goes**
1. `ask` reads the words: value, amperes, size, form, layers, purpose (an inductor, a tag, charging, metal) or a transformer.
   It gives nothing for words about something else, and the hint says what can be asked.
2. `offers` tries forms and layers at the same time. `guess` (Mohan, and how layers help each other) only says where to begin;
   the solver decides, and the last steps are done with it until the value is right. Two or three stay that are best at something.
3. `draw` makes the copper: half circles for round ones, the outline moved inwards for all others, so the gap is the same
   everywhere. Layers wind in turns outwards and inwards, always the same way around. Layers may carry the current side by side.
4. `footprint` writes it, `board` puts it on a board: one footprint with its tracks as copper lines, its holes as pads, an area
   without other copper, and the words it was made from in the hidden field `Coil`, so that it can be changed later.
5. `tell` has the table and the remarks, the same for the window and the command.

**What is worked out** (`measure`): turns as closed rings or polygons, each cut into strips across its width, so skin and
neighbours count; own resonance from the capacitance between turns and layers, to the surroundings and to the track that
brings the inner end back; warmth by air that rises and what a dull face radiates, with the board around it helping;
charging pairs with the best load (`pair`), metal nearby as rings without volts around them. Ferrite is a sheet without an edge.
Transformers (`transformer`): eight flat E cores and four ferrites, losses of the core by Steinmetz, of copper by Dowell.

**The simulation** takes a drawn coil with its inductance, resistance and capacitance (`Electric`, used in `ecad-bench` and
`ecad-simulate`). A flat transformer on a board runs there as one without values of its own so far.

## Against what others built and measured

`cargo test --release -p ecad-fields --test published -- --nocapture` lists 42 coils from eleven open papers; each is named there.

| | Inductance | Resistance |
| --- | --- | --- |
| Within 5 %, and 10 % | 33 of 42 | 12 of them |
| Spiral of 10 turns, 17 mm inside half (T1) | +1.6 % | +2.2 % |
| Charging pad of 90 mm | −3.3 % | +7.4 % |
| Ten of 49 mm, 1 to 3 layers | within 5 % | nine within 10 %, one −17 % |
| Ten rectangles for transformers, 100 to 294 mm | eight within 5 %, two −5.3 and −7 % | not given |

The paper of those of 49 mm doesn't say how large they are. Their size comes from the inductance of one of them (A0), the other ten and all
resistances follow from it. Without A0 eleven coils are within both limits; without that whole paper only two are.

Missed:
- Seven of 200 mm with wide gaps: resistance 12 to 28 % too low at 2 MHz, inductance within 5.1 %.
- A spiral of three turns (T4): inductance 10 % too low, resistance at the floor of their meter. A square of 15.6 mm: +5.8 and +19 %.
- Two of 26 mm with two layers: inductance 13 and 28 % too high. The paper doesn't say how their turns lie.
- Two of 6 mm: inductance 16 and 19 % too high. Their tracks came out far thinner than drawn.
- Two of 56 and 59 mm: resistance 60 % too low; theirs is three times that of the copper they name.
- Two for implants: resistance about 19 % off, one each way.

Others:
- Pairs 10 mm apart: six of eight mutual inductances within 5 %, the others +8 and −13 % (T1 to T4, in the same test).
- Own resonance: 161 MHz against 154 measured, once the 1.1 pF of its plug are counted. Only one coil so far.
- Metal: agrees within 1 % with the mirror picture of the coil. The one paper with plates says 40 to 60 % less at 0.2 mm, we say
  about 80 %; it isn't clear on which side its plate lay. So take that row as a hint.
- Flat cores: 4 to 15 % warmer than published, magnetizing inductance of an E64 prototype 3.5 % too low.
- Nothing was built by us.

## On the board

- KiCad 11 finds nothing wrong in ten coils, two tags and two transformers (`ECAD_COILS=FOLDER cargo test -p ecad-winding lie_on`
  writes them, then `kicad-cli pcb drc --severity-all`).
- The holes between layers must have a pad name that stands in the net tie group: `J`, and `K` for the second winding. Without a name
  KiCad calls them short circuits. `ecad_roles` knows coils by these names and gives their joints no net.
- The footprint has no library before its name, or KiCad misses the library.
- A coil along a board with round corners loses its short sides one after the other on the way in (`Sides::around`). Before, it left the board.
- If copper was changed by hand, `kept` gives nothing: the designer then says so, and `ecad vna` measures any form.
- A transformer needs four copper layers, and refuses a board that is smaller than its core. Only FR4 lies between its
  windings: never call it safe for mains.

## Traps

- Words have four digits, so `kept` compares with a tolerance of 0.02 mm.
- One search runs at a time (`App::coil_search`), also if the designer was closed: many of them held up the copper, and saving with it.
- While a side is pulled `quick_values` is used, within a few percent; when it is let go the exact ones follow.
- The data of cores and ferrites is from OpenMagnetics (`crates/winding/NOTICE.md`).

## Next

Transformers in the simulation with coupling and leakage, coils with a tap, windings on film, more measured resonances, and a tag measured by us.
