# Fusion 360 and SolidWorks files

`crates/app-exchange` opens and writes part files of Fusion 360 (`.f3d`) and SolidWorks (`.sldprt`), and opens
assemblies (`.f3z`, `.sldasm`). It is Rust only and needs neither program, no account and no connection.

## In the app

**Open** (`Ctrl O`, a dropped file, or a file given at the start) takes `.f3d`, `.f3z`, `.sldprt` and `.sldasm` and
makes a new project out of them. The file itself is never written to. If it takes longer than a moment, a window shows
the step it is at and can stop it. Steps that did not come over as steps are listed at the end; the list
comes back with "What became of the opened file" in the search.

**Export** (`Ctrl E`) has Fusion 360 and SolidWorks beside the other ways. The working file stays the app's
own `.cad`: only it keeps every step.

The app does not contain this crate. It starts `cad-exchange`, a small program beside it (`src/main.rs`), and
talks to it over lines of text (`crates/app/src/foreign.rs`):

- a file that breaks the reader cannot take the window along, and stopping is ending a program;
- the app compiles without `cadmpeg`, which needs more than 5 GB of memory once. That is why
  `default-members` in `Cargo.toml` leaves this crate out: a plain `cargo build` does not touch it.

It is looked for beside the app, then in `../lib/cad-app` (where the package puts it), or where `CAD_EXCHANGE`
points. Without it the app says so, and everything else works. To try it from the sources:

```bash
cargo build --release -p app-exchange --bin cad-exchange
```

## In code

```rust
let o = app_exchange::open(&bytes, "Bracket")?;          // o.part can be edited, o.report says what became of each step
let same = app_exchange::change(&bytes, &sums)?;         // the same file with other numbers, everything else untouched
let new = app_exchange::save(&part, Kind::Fusion)?;      // a new file; new.notes says what it could not keep
```

## How a file is opened

Both programs keep the solid that every step left behind. That is what makes this exact:

1. Parameters, sums, sketches and their rules are taken over.
2. Every step is said again with the app's own steps and built with our kernel.
3. The result is held against the stored solid: volume, area, centre and outer size. Only if they agree
   does the step count as the same and stay editable. If a file is unclear (which side, which edge, which
   axis), several readings are tried, and the stored solid decides.
4. If nothing agrees, the exact solid from the file takes over, and editing goes on from there. The steps before
   it stay to be looked at, switched off.

So a wrong reading cannot slip through quietly: the report says for each step whether it can be edited,
came over as a solid, stands behind such a solid, or is missing, and whether the final solids are those of the file.

## Materials and colours

`look.rs`. Fusion keeps the numbers of every material in the file. A material of the app is taken if it is a metal or
a plastic like the one in the file and is as heavy, within 1.5 %. What most bodies are made of becomes the material of the
part. If nothing fits, the nearest of its kind stands in, and the report gives both.

A body gets a colour of its own only if the file has one that is not simply the look of its material (`BodyLook.color`).
SolidWorks paints faces: the colour that most faces have counts, and its standard colour counts as none. The app has
one colour for a body, so faces painted differently are counted in the report. SolidWorks files do not name a material
that can be relied on. Colours, not materials, also go into written files.

## Assemblies

`whole.rs`. It does not make a real [assembly](ASSEMBLY.md) yet. An assembly becomes a project of several parts:

- the first is the whole assembly. Every component stands in its place as one step with an exact solid, with its
  name, colour and material; hidden copies are hidden, and what is suppressed is left out;
- every design it is made of follows as a part of its own, with its steps. The parts are listed on the Home page.

The two are not tied together: a change in a design does not reach the assembly. Joints are left out, and the
components stand where the file has them. The report says so.

A `.f3z` holds all its designs. A `.sldasm` only names its part files, so they have to lie beside it. SolidWorks writes down
the full path of the other computer; the nearest folder counts first, then the same folders below that of the assembly.
A missing file is reported by its name. A part file holds the solid of the configuration it was saved in. If the assembly
wants another one, the report says so. If the last solid of a component cannot be read, the component stands in the shape of an
earlier step, and the report says that too.

## What was measured

On 25 December 2026, with the fast build and the public samples of the cadmpeg project:

| | Files | Final solids all the same | Steps to edit, proven the same |
| --- | --- | --- | --- |
| Fusion 360, test parts | 226 | 217 | 798 |
| SolidWorks, test parts and two parts of NIST | 23 | 22 | 67 |
| Fusion 360, assemblies | 5 | 5 | 29 |

Another 110 Fusion steps and 75 SolidWorks steps (39 and 33 of them in the two NIST parts) came over, but an exact solid after them
took their place. They can be looked at, and changing them does nothing. The report counts them apart. 13 more SolidWorks steps can
be edited, but something of them is missing, and the report says what.

Half of the files are open within 0.4 seconds, 95 of 100 within 1.6, on a computer that was busy with other work. `nist_ftc_08` needs about 40 seconds of computing, `1WireRGBWController` 18 seconds.

The five assemblies have 2 to 8 components. Their places and the hidden copies agree with what the notes to the samples say that
Fusion shows. **No assembly from SolidWorks itself was at hand**: that way was tested with one put together in
`tests/whole.rs` around two real part files, with a sub-assembly, a hidden, a suppressed and a missing component.

No file crashed it. The ten SolidWorks samples in `tests/data` were also held against the STEP files that
SolidWorks itself wrote of them: all ten agree.

Two large parts show the limits:

- `1WireRGBWController` (Fusion, 76 steps, not in the table): 6 steps can be edited, 58 stand behind a solid that
  took over, 1 came over as a solid and 11 are missing. Two of its solids cannot be read by the kernel, so the
  end does not agree.
- `nist_ftc_06` (SolidWorks): after `Boss-Extrude2` a stored solid cannot be read, so the later steps are not
  checked, and the final solid does not agree. `nist_ftc_08`, just as large, ends in the right solid, but
  mostly as a solid: 6 steps can be edited, 39 stand behind the solid that took over.

In large SolidWorks parts many sketch rules get lost, because `cadmpeg` cannot tell what they refer to. The
shape of the sketch is right all the same.

Run it again with the example `open`, which prints the report of any file:

```bash
cargo run -p app-exchange --example open -- part.f3d
```

## What cannot be edited after opening

The app has no such steps, so they come over as exact solids: coil, rib and web, flange and fold, thicken,
boundary fill, fitted surfaces, meshes, patterns along a bent path, drafts from a parting line, ellipses
and parabolas in sketches. Surfaces without a volume are left out, and the report says so.

Nine of the Fusion samples do not end in the right solid: six coils, two thin extrudes and a thickened
form. The kernel cannot read the solid that is stored in them, and the report says so each time.

Not taken over at all: splines in sketches (the solid is right all the same), colours of single faces, and joints.

## What a written file keeps

| | Fusion 360 | SolidWorks |
| --- | --- | --- |
| Other numbers in an opened file | yes, all else stays byte for byte | yes, all else stays |
| New file: parameters and sketches | yes | sketches on the three main planes |
| New file: steps | sketch and extrude (new body, one side) | one extrude |
| New file: anything else | one exact solid | one exact solid |

Every written file is read back and compared before it is handed out. **None has been opened in Fusion 360
or SolidWorks so far**, because neither is at hand. Until somebody has tried, treat writing as unproven.

Some sizes in SolidWorks files cannot be changed in place, mostly the first one of a sketch: SolidWorks
measured it a second time, and `cadmpeg` writes only one of the two places. `change` then gives an error and
no file. In the ten samples 27 of 36 sizes can be changed. The example `sizes` tries every size of a file.

**After `change` the file has the new numbers but still the old solid**, in both formats. Fusion 360 or
SolidWorks has to rebuild the part. `open` trusts the stored solid, so it gives back the old shape. To go on
working here, keep the part in the app's own format and use `change` only to hand the file on.

SolidWorks counts its sizes anew in every step, so a name that is there twice needs its step: `D1@Sketch1`.
`app_exchange::names` lists them as `change` wants them.

## Building

The knowledge about the two formats comes from the `cadmpeg` crates, version 0.7.15, fixed on purpose.
Building `cadmpeg-ir` takes more than 5 GB of memory, once; after that it stays built. With `-j 1` it stays under 7 GB, and took two
hours on a busy computer. After a change in the app only the small crates are built again, in two minutes, if the
target folder is kept.

## Where things are

| File | What it does |
| --- | --- |
| `main.rs` | the program `cad-exchange` that the app starts |
| `lib.rs` | tells the formats apart, `open` |
| `sums.rs` | parameters and their sums |
| `sketch.rs` | sketches and their rules |
| `solid.rs`, `mend.rs` | the stored solids, and where components stand; puts back seams that the formats leave out, also across round edges between two circles, where the kernel took the wrong part of the ring |
| `look.rs` | materials and colours |
| `whole.rs` | assemblies |
| `steps.rs` | tries the steps and compares |
| `steps/places.rs`, `again.rs`, `thin.rs` | planes and axes by name; patterns and copies; thin walls |
| `steps/seek.rs` | finds planes and holes in the solid where a SolidWorks file does not name them |
| `write.rs` | `change`, `save` |
| `raw.rs` | the archive of a Fusion file, for changes without touching the rest |
