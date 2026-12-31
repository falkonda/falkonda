# Part library

- Goal: a very large library inside the app, no service of another company, fast search or an easy way to add everything missing. Only ship data whose licence allows it.
- On main 2026-12-25 (falkonda pull request 65): `crates/library/data/parts.pack`, 22,946 symbols and 15,476 footprints of KiCad's libraries (CC-BY-SA 4.0 with exception; licence and credits beside it). KiCad need not be installed. Not in the pack: 3D models, `Simulation_SPICE.sp`, ids inside footprints.
- Code: `ecad_library::pack::built_in()`; `Libraries::for_project` includes it (`Places.built_in`); search in `search.rs` (`Searchable`, `Query`). A wrong digit is never accepted as a typing error.
- Our own parts, made from data sheets: `crates/library/data/sheets.pack`, see [datasheets](datasheets.md). `pack::built_in()` has all, `pack::of_kicad()` only the libraries with KiCad's names, some of whose parts are ours by now.
- Rebuild the pack: `cargo run --release -p xtask --features pack -- pack SYMBOLS FOOTPRINTS` with clones of gitlab.com/kicad/libraries. It compares every part with its source.
- Crate `ecad-package`: datasheet dimensions to a footprint (PR 68). Check: `ECAD_PACKAGE_DATA=<kicad-footprint-generator>/data/package`, ignored test `against_kicad`; 522 of 533 have the same pads as KiCad's. With a small pitch the contacts at the corners of a QFN lose the corner beside the next side, so that 0.2 mm stay between them, as in KiCad.
- Same crate, PR 74: pasted pin table to a symbol (`PinTable::read`, `Symbol{..}.make()`). Pin kinds come from names learned from KiCad's own parts (`examples/learn.rs`): with half the libraries held back, 58 % of pins had a known name and 92 % of those were right. Unknown ones must be shown to the user.
- Crate `ecad-parts`, PR 81: downloaded zip or files, KiCad 5 `.lib` included, into the user's own library `My_Parts` in `~/.local/share/ecad/parts` (`Found::open`, `Store::of_user().add`). Check: ignored test `symbols_are_those_of_kicad` with `ECAD_OLD_SYMBOLS`, `ECAD_NEW_SYMBOLS`; 16,147 of 16,348 equal KiCad 11's conversion.
- PR 85: "4k7 0603 1%" in the chooser gives value, footprint, order number (`ecad_library::passive`). Order numbers only for Yageo RC_L resistors, 0201 to 1210, 1 % and 5 %; no rule for capacitors or inductors was checked, so they get none. Stock is not known.
- Libraries that are folders are read file by file: 22,839 own symbols took 0.95 s and 334 MB.
- Crate `ecad-models`: 7,255 of KiCad's 3D models in 14.7 MB (`crates/models/data/models.pack`). Rebuild: `cargo run --release -p xtask --features pack -- models <kicad-packages3D>`, about 17 min on 4 cores; a few large Würth coils take minutes each.
- Crate `ecad-casing`: true 3D bodies for parts made from dimensions, see [board-3d](board-3d.md). The form asks for the gap below the body and the thickness of the leads too; without them usual ones are taken.
- `crates/space/src/made.rs`: estimated bodies for footprints without a model. Check: `cargo run --release -p ecad-space --example made -- 12` (74 % of heights within 10 %).
- `ecad_schematic::Pairing`: pins without a pad; 78 of KiCad's 18,242 symbols with a footprint have some. The chooser warns.
- PR 113, 119: `ecad parts find|add|make|packages`; in the window `add_parts.rs` (dropped files) and `make_part.rs` (form). Questions per package: `ecad_package::Form`. Altium and Eagle libraries work (tested end to end), EasyEDA Standard since PR 140; EasyEDA Pro since PR 147, all through `ecad_formats::read_library`.
- PR 151: the own folder can hold several libraries besides `My_Parts` (`Store::library(name)`); imported folders of other programs land there.
- Plan: one place to manage own parts (all own libraries, not only `My_Parts`); more open sources. PR 121: sides with places without a pin (SOT-23 with 3 or 5 pins); 529 of 541 now equal KiCad's. From 2026-12-26 `Form::Tab` (TO-252, TO-263, SOT-223, SOT-89) and `Form::Upright` (TO-220, TO-247, TO-92); compared by hand with KiCad's nine: same places, leads a little narrower (IPC). `Form::Joined` is for power MOSFETs of 5 × 6 mm (PowerPAK, TDSON, WPAK): the metal is one with the second row of contacts and has the first number of that row, or all have the number in `joined`. `first` of `Form::TwoSides` is a wider first lead that stands nearer to the middle (SOT-143; same places as KiCad within 0.02 mm), `turned` of `Form::NoLeadTwo` a metal area turned by 45° between four contacts that lose a corner (DFN 1 × 1 mm; written as pads of a free shape, 0.15 mm of room in KiCad 11).
- Pictures without a window (`shot`) need the apt package `mesa-vulkan-drivers`.

## KiCad's libraries replaced by our own, one by one
- Aim: every library of KiCad's is replaced by one of ours, checked very thoroughly. Ours keep the names of library and part, so projects open as before. A library may be replaced in part first: what ours does not have stays KiCad's (`PARTLY` in the test `against_kicad` lists these).
- Done (31 Dec 2026): `Fiducial`, `MountingHole`, `NetTie`: 517 footprints, of which KiCad has 189. Crate `ecad-standard` makes them, `xtask standard` packs them into `crates/library/data/standard.pack`, `Pack::with_ours` puts them in KiCad's place, and `xtask pack` leaves KiCad's out of `parts.pack`. After a change run `standard`; for a new library run `pack` too.
- In part: `Connector_PinHeader_2.54mm` (upright and angled) and `Connector_PinSocket_2.54mm` (upright), 1 to 40 rows, 240 footprints with pads as in KiCad. Still KiCad's: 118 headers for the surface, 198 sockets (angled, surface), until their sizes are found in two sources; data sheets show them only in drawings. The 3D bodies are still KiCad's models.
  `TestPoint`: pads, holes, bent wires (45, of which KiCad has 39); 18 loops and Keystone parts are still KiCad's. The bridge of 6.35 mm is 6.35 mm wide, KiCad's 6.38.
- `Resistor_SMD` 01005 to 2512 and `Capacitor_SMD` 01005 to 2225, each also with long pads for soldering by hand: 42. Sizes are the limits of two makers together (Yageo RC_L with Vishay CRCW; Kemet X7R with Samsung CL or Vishay VJ), pads come from `ecad-package`. The middles of the pads are within 0.13 mm of KiCad's, their sizes within 0.21 mm. The name of a hand pad tells its size, so that is fixed. 0201 and 01005 (Yageo and Panasonic; Samsung, Kyocera AVX and Murata) have openings for paste that are smaller than the pads and further apart, or the part stands up at one end. Missing: capacitors 2220 (Kemet and Vishay VJ give pads 0.3 mm shorter than KiCad's, find out why first); resistors 1812 (only Panasonic) and the wide ones such as 0612.
- `Capacitor_Tantalum_SMD`: the twelve cases that Kemet (T491) and Vishay (TL3, TM3) both give, each also with long pads: 24. Pads by IPC-7351B for leads that are bent inwards (`diode::under`), which come out as Kemet prints them, within 0.05 mm (a test holds them to that); KiCad's are up to 0.4 mm shorter. Missing: the cases that only AVX has.
- `Capacitor_SMD`, electrolytic ones 4 to 10 mm thick, with a plus (`CP_Elec`) and those that work either way round (`C_Elec`): 54, in `can.rs`. The foot by Kyocera AVX and Lelon, the pads by two of Nichicon, Panasonic and AVX. The height is only in the name. At least three quarters of each pad lie on KiCad's. Missing: 3 mm (no source), 12.5 mm and more (Nichicon and Panasonic want different pads, KiCad's are 9.6 mm wide). Trap: in Nichicon's table X is how wide the pad is, Y how long, a the room between them.
- `Resistor_SMD`, round ones: MMU 0102, MMA 0204, MMB 0207, with the pads that Vishay wants for a wave of solder, as KiCad's.
- Parts with two wires, all in `wire.rs`, 170 with holes and pads as KiCad's: `Resistor_THT` (DIN 0204, 0207, 0414, lying and standing: 15), `Diode_THT` (DO-34, DO-35, DO-41, DO-15 by JEDEC DO-204: 34), `Capacitor_THT` (electrolytic 4 to 18 mm, with a plus and either way round; film by Wima MKS 2, MKS 4 and Vishay MKT370; ceramic discs: 121). The name gives the body and the pitch, data sheets give the thickest wire, and `Part::file` stops if a hole is not at least 0.15 mm wider. On purpose larger than KiCad's: 0.7 instead of 0.6 mm for cans of 4 and 5 mm, whose wire can be 0.5 mm. Missing, as no second source gives the wire: DIN 0309, 0411, 0516 and larger, cans of 7.5, 13, 14, 17 mm and those that snap in, tantalum drops, axial capacitors, Vishay MKT with 9 to 29 mm length, DO-201AD, DO-27, P600, T-1.
- `Package_TO_SOT_THT`, in `tab.rs`: TO-220, TO-220F and TO-247 with 2 or 3 leads, upright and lying with the tab down or up: 18. Leads by Vishay, Alpha & Omega and Nexperia. Pads and the hole for the screw are where KiCad has them; the holes for the leads are 0.2 mm larger for TO-220 (1.3) and TO-247 (1.7), as the widest leads (1.01 by 0.61, 1.33 by 0.68 mm) do not go through KiCad's. How far the leads are from the back is not clear from the text of the sheets, so the outline has room for either reading. Missing: staggered leads, 4 and more leads, TO-3P, TO-218.
- `Crystal`: HC-49 of low height, 1. Missing: all others.
- `Connector_PinHeader_2.00mm` (upright, 80), `Connector_PinHeader_1.27mm` and `Connector_PinSocket_1.27mm` (upright, two rows, 40 each): holes and pads as in KiCad. Sizes by Adam Tech, Harwin and Wuerth. Missing: one row with 1.27 mm (no source tells how wide the plastic is), angled ones, sockets with 2.00 mm, those for the surface, 1.00 mm.
- `Package_BGA`, in `bga.rs`: 69 with a pitch of 0.4 to 1 mm: those with a ball at each place of the grid, DDR memories (three empty columns in the middle), flash with 24 balls (none in the corner). The name tells body, grid and pitch, and often ball and pad. The others get the ball by NXP (AN10778) for the pitch and the pad by IPC-7351 for this ball, within 0.1 mm of KiCad's. Missing: other grids with gaps (which balls exist has to come from a sheet), those with the name of a maker, AMD's (ball 0.5 mm, pads by UG1099: 0.5 mm at 1 mm pitch, 0.4 at 0.8; the bodies are not in it), WLP.
- `Connector_JST`, in `jst.rs`: XH, PH, EH, ZH (through the board), VH, XA, ZE (same), PHD, PUD, GH, SH: 375, holes and pads where KiCad has them. All sizes by the sheet of each series. The text of a sheet holds the numbers of the drawings without saying what they are, so each was fitted to the drawing by sums that have to come out (1.7 + 2.8 = 4.5 for the depth of PH). `plug.rs` draws any header from its pads and body and leaves the print out where a pad is; use it for the next maker. Missing, as the numbers did not add up: the headers for the surface of PH, ZH, ZE and XH, XA with a hook (slot in the board), and the series not read yet (SUR, SHL, SHD, ACH, AUH, J2100, JWPF, LEA, SFH, NV, XAG).
- `Connector_Wire`, in `lead.rs`: all 330. The name gives copper and insulation; hole, ring, pitch and the holes that hold the cable follow by the rules at the top of the file.
- `Connector_Molex`, in `molex.rs`: 300 by Molex's drawings for customers: PicoBlade 53047, 53048, 53261, 53398, Pico-Clasp 501331, 202396, CLIK-Mate 502443, 502494, 502585, DuraClik 502352, MicroClasp 55932, Micro-Latch 53253, SPOX 5267, 5268, KK 396 41791, Mega-Fit 76825, Micro-Fit 43045 (-00, -10, -12, -15, -18), 43650-00. Micro-Fit's pegs are at 2.15 mm, KiCad's at 2.16 mm. The drawings are linked from the pages of LCSC. Without readable text, so missing: MicroClasp 55935, Micro-Fit 43045-21, 43650-10 and -15; not found yet: KK 254, Pico-Lock, SlimStack, Sabre, SL, Picoflex, Panelmate, the other CLIK-Mate.
- `Connector_IDC`, in `idc.rs`: 70 upright box headers, with and without levers. Length by the tables of Würth (WR-BHD), HARTING (SEK) and Connfly, which agree to 0.1 mm. Missing: those that lie down (how far the box is from the contacts is in no text), with metal holders, for surface.
- `LED_THT`, in `led.rs`: 74, upright and lying. Rims by Vishay, Broadcom and Luckylight; no sheet gives the rim of 4 and 10 mm, so it is the lens and 0.9 to 1 mm. Missing: VCC 5381 (4), BL-FL7680RGB, the square one with four legs, the one that shines to the side.
- `Package_TO_SOT_THT`: 72 more, metal cans and TO-3 in `metal.rs` by MIL-HDBK-6100 (US Navy) and Renesas, TO-92 and TO-92S in `small.rs`, TO-126, TO-251 and TO-262 in `tab.rs`. Holes of TO-92 are 0.8 mm (KiCad 0.75), of TO-126 1.2 mm (KiCad 1.0): the leads in the sheets are 0.74 and 1.07 mm from corner to corner. Missing: cans with eight leads on 5.84 mm (Renesas has 5.08 mm for that case), TO-8, TO-11, TO-12, TO-17, TO-33, TO-38, TO-75, "Pin2Center", TO-92L (no table found), TO-92Flat and Mini, TO-218, TO-264, TO-3P, all that lie with the tab soldered.
- `Package_DIP`: the plain ones by JEDEC MS-001 (8 to 28 leads) and MS-011 (24, 28, 40), each also with long pads: 20, pads as in KiCad. The length of DIP-18 is 22.35 to 23.37 mm (Amkor: 22.86); the text of Renesas' sheet says 33.27, which can't be. And 21 sockets with 4 to 64 contacts (Preci-Dip and Mill-Max, series 110), each also with long pads: 42. Missing: chips with other counts of leads, those for the surface.
- `Package_SO`: SOIC (narrow, wide), SO, TSSOP (4.4 and 6.1 mm wide, 0.4 to 0.65 mm pitch), MSOP, QSOP and SSOP as JEDEC MS-012, MS-013, MO-153, MO-187, MO-137, MO-150 and MO-118 have them, and SOIC, MSOP, TSSOP with metal below (HTSSOP, HVSSOP, HSOP), these also with vias. Memories: TSOP-I (JEDEC MO-142, sizes by Intel and Renesas: 19) and TSOP-II with 44 and 54 leads (Renesas, MS-024). Pads by IPC-7351B through `ecad-package`, but never closer than 0.2 mm to each other. Some of KiCad's go by the chips of one maker and have shorter pads (QSOP, SSOP with 0.635 mm); ours are at least as long, up to 0.11 mm. Missing: TSSOP 8 mm wide (no second source found), those where the mask covers part of the metal (`_Mask`), the rest of TSOP, SOJ, and those of single makers.
- `LED_SMD`: 0603, 0805, 1206, each also with long pads: 6. Pads as Wuerth wants them (WL-SMCW); Vishay's 0603 has the same body. 1 is the cathode, and the print goes around it. Missing: other sizes, as only one maker gives them in text.
- `Package_QFP`: LQFP and TQFP by JEDEC MS-026, 5 to 28 mm, 32 to 216 leads: 43, of which KiCad has 39. Widths of the leads by JEITA EDR-7311A, NXP and Renesas, which agree. Missing: those with metal below, PQFP (longer leads), those of single makers.
- `Package_DFN_QFN`: QFN, VQFN, WQFN, UQFN by JEDEC MO-220 with a pitch of 0.4 to 0.8 mm and metal in the middle: 168, all names that KiCad has. Sizes by Renesas and NXP. The metal has the size in the name. The contacts are as long as each maker likes; ours take 0.3 to 0.5 mm (0.4 and 0.5 mm pitch) or up to 0.75 mm, end outside within 0.11 mm of KiCad's, and at least three quarters of the shorter pad lie on the other. Each also as `_ThermalVias`, with holes of 0.2 mm in the metal: `vias.rs` divides the paste by lanes and puts the vias into these, so that no solder runs off (KiCad's lie under the paste). Missing: those that begin at another side or with uneven rows (WQFN-20 2.5 x 4.5, WQFN-28 3.5 x 5.5, WQFN-42 3.5 x 9, QFN-16 1.8 x 2.6), WQFN-32 with 3.1 mm and QFN-44 of 9 mm (shorter pads), QFN-24 of 3 mm (pads would touch at the corners).
- DFN (in `Package_DFN_QFN`, 98) and `Package_SON` (27), both in `son.rs`, by JEDEC MO-229 with a pitch of 0.4, 0.5, 0.65 or 0.8 mm and metal in the middle, also with vias. Contacts by drawings of NXP, Nexperia, Renesas, Alpha & Omega and Diodes, which agree on a middle of 0.4 mm length. Ours may end up to 0.13 mm further out than KiCad's. Missing: 0.45 mm pitch and 1.27 mm (memories of 6 x 5 mm: only Macronix gives the length of the contacts in text), those without metal, and 22 that KiCad has with shorter pads, away from the edge, or with more copper.
- Trap: the name of a QFN doesn't tell at which side pin 1 is or how many contacts each side has. Compare with KiCad's before a rectangular one goes in.
- `Package_TO_SOT_SMD`: SOT-23, SOT-23-3/5/6, TSOT-23/-5/-6, SOT-323, SOT-353, SOT-363, SOT-89-3 (pads as Diodes wants them): 11, pads up to 0.11 mm as in KiCad. `Diode_SMD`: SMA, SMB, SMC, SMF, SOD-123, SOD-323, and SOD-523, SOD-923, MiniMELF, MELF with the pads that Diodes wants: 10, middles of the pads up to 0.13 mm, sizes up to 0.41 mm as in KiCad, whose pads don't follow the leads there. Sizes are the limits of two makers together, named in `sot.rs` and `diode.rs`. Missing: long pads for soldering by hand, SOD-882 (its openings for paste have to be smaller than the pads, no maker's size found), SOD-128, PowerDI (one lead is wider), those with more leads, MicroMELF.
- Power parts, also in `Package_TO_SOT_SMD`: SOT-223, TO-252, TO-263, each with the numbers that KiCad has for the tab: 8. At least three quarters of each pad lie on KiCad's. Between the leads and the tab of TO-252 and TO-263 stay 2 mm, as they carry up to 600 V.
- `Inductor_SMD` 0402 to 1812 (also for ferrite beads) and `Fuse` 0805 to 2920 (resettable ones), each also with long pads: 24. Inductors: limits of Taiyo Yuden and Vishay, pads by IPC-7351B but as far apart as Vishay wants them; middles up to 0.15 mm and sizes up to 0.25 mm as in KiCad. Fuses: the pads that Bourns and Schurter both recommend, up to 0.17 mm and 0.38 mm. Missing: 0201 and smaller, 1008, 2010, 2512, coils of single makers, fuses 0402 and 0603 and fuses that melt.
- Added later on 31 December 2026, 1,458 more:
  - `Capacitor_THT`: 197 more: cans of 7.5 to 17 mm, films (EPCOS B32560 to 64, Wima FKP 3, MKS 02, MKS 4), tantalum drops (AVX TAP), cans that snap in (Kemet ELX, Nichicon, Vishay 093: hole 2 mm), axial ceramic (Kemet Aximax) and axial cans (Vishay 021, 118, 138, Kemet PEG124 and 130). `Part.second` is a second hole for the same lead. Missing: axial cans 42 to 93 mm long and 23 to 35 mm thick, snap-in with three pins, film 27 and 32 mm without a maker, double-layer capacitors.
  - `Inductor_THT` (98): Vishay IM, IHA, IHB, Murata 1400, Fastron 07HCP in `wire.rs`; chokes Schaffner RN and ring cores (Vishay TJ, Bourns 5700, 2300) in `choke.rs`. Holes of the chokes are 0.25 mm wider than the pin, KiCad's fit tighter. The standing TJ5 and the Bourns of 46 mm are missing: their sheets of today give other sizes than the names. Missing too: Würth WE-CMB, Fastron's axial ones, 07P, 11P, 09HCP (no thickness of the wire found).
  - `Package_DIP`: 112 more: other counts of leads and widths, ceramic ones with leads at the side (hole 0.95 mm, KiCad 0.8: the leads are up to 0.76 mm from corner to corner) and their sockets, and those bent for the surface (SMDIP 9.53 and 11.48 mm, pads by Vishay and Broadcom). Missing: sockets for the surface, SMDIP of other widths, 5-6, 8-16 and those of single makers.
  - `Jumper` (29, plain geometry) in `jumper.rs`, and `Panelization` (27) in `bite.rs`: the name holds all sizes. `MouseBite-Part` is one side of a slot. Still KiCad's: the two ends of a slot without holes and the two places for a resistor across it.
  - Phoenix Contact in `phoenix.rs` (514): headers MC and MCV 1,5 (3.5, 3.81 and 5.08 mm), MSTB and MSTBV 2,5, GMSTB and GMSTBV 2,5, plain, with nuts for the plug, and with holes for screws: all of KiCad's four libraries, `Connector_Phoenix_SPT` is missing. Sizes by the drilling plans of the maker, of which copies lie at Farnell, RS and Rapid. The ends of MSTB with flange and 5 mm follow from the width of MSTBV (30 mm for 4 contacts); the rest is said outright.
  - `Connector_Samtec_HLE_SMD` in `samtec.rs`, all 290, by the maker's drawing HLE-DV-FOOTPRINT. Missing: `Connector_Samtec_HLE_THT` (no drawing of the holes found).
  - `Varistor` in `varistor.rs` (95): EPCOS SIOV S05 to S20. KiCad's holes of 0.6, 0.8 and 1.0 mm are too small for wires of up to 0.65, 0.85 and 1.05 mm, ours are 0.8, 1.0 and 1.2 mm. Missing: the discs of other makers (D9 W6.1, D16.5, D21.5 with 7.5 mm), V25S440P, Panasonic VF.
  - `TerminalBlock_Phoenix` in `terminal.rs` (96): screw terminals MKDS 1, 1,5 and 3, PT 1,5 and MPT 0,5. Missing: MPT 0,5 with 3 contacts (the sheet leaves the place of its second plastic pin open), the other series of the library.
- After that, 790 more:
  - `Inductor_SMD` in `coil.rs` (470 more), one line of the table per body and pads, by the makers' sheets: Changjiang, Sunlord, Coilcraft, Chilisin, Panasonic, TDK, Bourns, APV, TechFuse, Cenker, Taiyo Yuden, Vishay, Würth. Where KiCad differs from the sheet, ours is the sheet's: Taiyo MD-1616 (pads 1.65 mm wide, KiCad 0.65), FTC252012S, CKCS2, IHLP-5050 (KiCad's end 0.5 mm nearer). The BMRF00131360 takes the 5.5 mm of its sister. Missing, as no sheet with numbers was found: Changjiang FNR, Coilcraft MSS12xx, LPS and XAL50xx, Vishay IHSM-4825, many of Würth (WE-PD, DD, LQFS, HCF, most of HCM).
  - `Mounting_Wuerth` in `spacer.rs` (190): steel spacers. The ring is one pad with a circle as its shape; KiCad lays three dots more in it for tracks to end on. Missing: the two spacers that lie (WP-SMRA).
  - `Button_Switch_SMD` in `slide.rs` (56): DIP switches of CTS (219), Omron (A6S, A6H) and Nidec Copal (CHS, CVS). Missing: CTS 204, KingTek, and all push buttons.
  - `Crystal` in `quartz.rs` (74): Micro Crystal, Seiko Epson, some of Abracon, watch crystals in round cans, HC-49/U, HC-51/U, HC-52/U. How much longer the pads of `_HandSoldering` are (1 mm) and the copper under a can that lies are ours, so the comparison looks at the inner edges only. Missing, no sheet with numbers found: EuroQuartz, FOX, TXC, Citizen, HC-18, HC-33, HC-50, AT310, C26-LF, C38-LF, resonators with wires.
- Trap: the text of a maker's drawing often comes without its letters (Vishay). Take tables with letters (MCC, Alpha & Omega) and use the others to confirm them.
- Trap: the second column of a socket is at the left of pin 1, that of a header at the right.
- Sizes come from standards and data sheets, each found in two places, never from KiCad's files. KiCad's are only compared with.
- Checks: `ECAD_KICAD_FOOTPRINTS=<kicad-footprints> cargo test -p ecad-standard -- --ignored` compares pads and holes by name (189 alike, up to 0.21 mm in size); `the_pack_is_up_to_date`; KiCad 11 (`fp upgrade`, `fp export svg`) opened all 517 and kept every pad.
- Different on purpose: rings for the M2.5 button head (ISO 7380) are 4.7 mm, KiCad's 4.5; makers' sheets say both, and the larger one is safe. The mask of the tooling hole is 0.148 mm wider, as JLCPCB asks; KiCad's 0.074.
- Known limit: the 328 that KiCad does not have are in the board file as always, but KiCad's own library of that name lacks them, so "update from library" there finds none. They are not kept with the project: a project library called `MountingHole` would hide KiCad's.
- Next: the rest of the connectors of Molex and JST, the rest of the headers, the chips that are missing, the rest of the inductors, fuses, diodes, SOT, DIP and SO.

## Electrical figures
- `crates/library/data/facts.txt` holds what data sheets say in numbers, one line for each part, in the form that its head explains. `ecad_library::facts(names)` finds the line with the longest start of a name that fits. The field `Figures` of a symbol or footprint has the same form and counts first (`facts_of`), so parts made from a PDF bring their figures along and a person can change them.
- Only what a sheet says goes there, with the sheet and the page. `ecad-bench` takes its models from it, and calls all other figures not checked.

## From an order number to a part
- Most makers forbid programs to fetch their data sheets, but everyone may read them. So `ecad parts get TPS54331DR`, and "Find its datasheet" where one chooses a part, open the page in the browser of the person. They save the PDF as always, the program sees it in their folder for downloads and makes the part. The program itself fetches nothing: keep it so.
- `ecad_parts::sheet`: the address (`page`: DuckDuckGo among PDFs, at the maker's site where the start of the number names only one maker), `is_order`, `downloads`, `Awaited` (gives a file once it has stopped growing). A sheet about something else is told and the wait goes on.
- Tested with folders and a small PDF written in the test. Not tried with a real browser, nor on Windows or macOS.
- `ecad_datasheet::make::ordered` takes the parts that the order number means: by the name, then by the package and number of pins in the row of the sheet where that number stands. Several come if the sheet doesn't tell them apart, and the person picks one. Example `orders` compares it with a maker's list.

## A small program, parts on demand (26 Dec 2026)
- Done: `ecad_library::outside` (`Outside::of_user`: add, remove, all) with packs from `https://` or a file, in `packs/` beside the own parts. Of a pack only the beginning is loaded (header, check sums, index); a piece comes when a part of it is taken, is checked and stays. Libraries of packs have `Scope::Outside` and come last, so nothing in a pack can take the place of a library that is there already. `Library.pack` says where a library that is not files is.
- `ecad parts packs [add|load|remove]`, `ecad parts share` (`Store::share`). A shared pack has the 3D files inside the footprints (`kicad-embed://`, KiCad's own way) and no path of this computer; what had to be left out is told.
- The feature `net` of `ecad-library` brings `ureq` with `rustls`; only `ecad-cli` and `ecad-app` switch it on. `rustls` uses `ring`, which has C and assembler inside: the cryptography in pure Rust is not checked by anybody yet. Test: `cargo test -p ecad-library --features net --test outside`.
- `Packer::write` gives the new form with check sums. The packs of the program are still of the old one, which has none, until they are made again.
- Trap: KiCad 11 calls a footprint unreadable when a file inside it lacks the length in its Zstandard frame, which `ruzstd` leaves out. `embed_model` in `ecad-project` writes it. Checked: KiCad 11 exports a board with such a part, its 3D body included.
- In the window (`add_parts.rs`, `parts.rs`): a `.pack` file is dropped or chosen, or its address is pasted where one looks for a part; then one line says how many parts it has and under which licence. A dropped file is copied whole, of an address only the beginning is loaded. A part of a pack is never loaded where the window is drawn: `Chooser::waits` holds it until its picture came, and the window hangs it on the pointer then. If it can't be loaded, the window says why and stays open, and Enter tries again.
- Trap: `Shelf::is_elsewhere` is true also for a part that was loaded before, since it still has to be read. So all parts of packs go through `waits`, which takes a moment only the first time.
- Projects open anywhere (`ecad_library::kept`, `ecad_parts::keep`): on saving, the window copies the symbols and footprints that the design has from packs, from the user's own libraries and from ours into `parts/` of the project, with a line for each library in the project's tables. 3D files go into the footprints. KiCad's libraries and those of the user's own tables are left out. `ecad make` does it too, `ecad parts keep` on its own, and the preferences can switch it off.
- The copies keep the name of their library, so nothing in the design changes. The description in the table says where they are from (`Kept with the project, from pack …`, `own parts …`, `the program`). `Library::kept` holds them beside the library of the same name. On the computer they are from, the library counts and the copies are renewed on saving. Elsewhere the copies count, since everybody's own library is called `My_Parts`. The number of the own parts is random and lies in the file `number` beside them.
- Copies that are not used any more stay, nobody deletes them yet. If a second person adds parts of their own `My_Parts` to such a project, these go into the same folder and count as copies on both computers, so later changes to them don't come along by themselves.
- "Update the board" loads footprints of packs in the background first (`carry.rs`). An address that could not be reached is let be for a minute, so that many parts don't wait one after the other; whoever takes a part asks again at once (`outside::try_again`).
- The list of packs and "Share them" are in the window, see [app-window](app-window.md).
- Next: several computers with one pack.
- Known limits: the index of all packs is in memory and is read at the start. To `read_symbols` of a library outside loads all of it; the electrical checks read single symbols. A part that is on a board 50 times has its model 50 times in the file, as the model is in the footprint.
- Of chips that fit a search equally well, the package that is easiest to solder comes first (`toil` in `shelf.rs`): legs, then holes, then pads below, then balls.
- Aim: the library may grow without end while the program stays small. Common parts are in the program, all others are in packs outside. The search shows both, and a part that one picks is fetched by itself, without a question or any setup.
- Measured: symbols, footprints and 3D bodies in the program take 22 MB together (KiCad's parts 6.7, its 3D models 14.7, our 2,986 parts 0.6). Our parts need about 250 bytes each, of which 17 are for the search. So a million parts would be about 250 MB, and what the search needs of them 17 MB.
- The form of `pack.rs` fits already: the index comes first, and each piece (about 80 KB) is compressed by itself. A program can ask a server for only the index, later for one piece.
- Where: files of a GitHub release (at most 2 GiB each and 1,000 in a release, no limit for traffic by its documentation); one answered a request for a part of a file in 0.4 s. GitHub Pages is smaller: 1 GB, 100 GB a month.
- Whole packs can be loaded for work without a network, and people can make packs of their own. Parts in use are kept with the project, so a board opens anywhere.
- KiCad's parts stay in a pack of their own, with licence and credits in the same file (CC-BY-SA 4.0 with its exception): a collection handed on must keep both. Ours never go into the same pack.
- A pack needs a check sum per piece, a version, and an address that can be changed. Nothing about the person or the project is sent, only which piece is wanted.

## The public collection (`crates/collection`, repository falkonda/parts, window `give.rs`)
- One file for each symbol, footprint and 3D body, in libraries named after the maker, so a pull request can be read. 3D files are named by `${FALKONDA_PARTS}/Maker.3dshapes/x.step`; the pack has them inside the footprints.
- A person gives a part from the window or `ecad parts give`: the same check as in the repository runs first (`Gift::check`), a zip goes to the downloads, and a GitHub form opens. A program there makes the pull request from the form. Nobody needs Git.
- `ecad-collection check | collect | pack | request` is what the repository's Actions run, built from the commit of falkonda/falkonda that `.github/falkonda.txt` there names. Move that commit when the check changes.
- What the check can't see: two pin names that were swapped. That is why the pull request shows the pins as a table to compare.
- A new pack is made after each merge, with a small file `newest.txt` beside it that names it. `Outside::follow` asks for that at most once in 20 hours, carries over all pieces that are already here (`Packer::growing` cuts them by a hash of the names, so a new part changes only its own piece), and keeps the old pack on any failure.
- The window follows only when `App.collection` is set, which `desk.rs` does: tests and `shot` never use the network. Taking the collection out of the list of packs switches the preference off as well.
- Trap: the shelf may be open while new parts come. `Shelves::renew` keeps the old one until the new one is read.

## Symbols by hand (`crates/draft`, `ecad parts edit`, window `draw_part.rs`)
- `SymbolDraft` changes the parsed file itself, each step can be undone, and a step of several parts is done whole or
  not at all (`together`). Places are in nanometres with y down, the files have y up.
- Checked with more than 1,000 symbols of KiCad: moved and undone, the file is the same as before.
- Pins stay on the grid of 1.27 mm, as wires can't meet them elsewhere; shapes go by a fifth of it.
- What was typed is taken **before** the click that ends it does anything (start of `show_desk`). Otherwise the
  name goes to the pin that is chosen next, a silent wrong pin.
- The symbol of a chosen part is the page's copy, or the own library's newer one. Saved, all parts with the same
  symbol get it by `Edit::exchange_symbol`, which refuses when a pin moved.
- The same number twice is no mistake if both pins are in different units and have one name (74LS78).
- `(pin_names (offset 0))` means: names over the pins, numbers below them.
- Not there yet: second way to draw a gate (De Morgan), units added or taken away, more names for one pin.

## Footprints by hand (`crates/draft/src/footprint.rs`, `ecad parts pads`, window `draw_footprint.rs`)
- `FootprintDraft` changes the parsed file, as `SymbolDraft` does. y goes down, as in the file. Files from before
  KiCad 8 are converted first, through a blank board and `Board::as_library`.
- `Picture` puts the footprint on a blank board. Everything that is seen, clicked and checked comes from there, so
  that it can't differ from a real board. The window draws it with `Part::Sample`; `Ui::picture_at` says which quads lie
  below it, and the others lie on it.
- What is dragged is tried (`FootprintDraft::trial`) and taken back in each frame, without losing what could be redone.
- Checked with all 15,476 built-in footprints (`cargo test -p ecad-draft --test footprint -- --ignored`, 28 s): each is
  read, written again the same, and the same after it was moved there and back. None has a mistake by our words, 448
  have something to look at: 238 have no pads, 19 a gap in the courtyard, 12 none, about 47 openings in the mask that
  meet, and 27 pads that touch on purpose, such as A9 and B4 of USB-C. So touching pads are never "wrong".
- KiCad 11 reads what we write (`fp upgrade`), with the same number of pads.
- The board's copy is opened if its pads differ from the library's. Its names (`U5`) are put back to `REF**` first.
- Saved, `App::give_footprint` exchanges it in both halves of the design. Locked parts keep the old one and are named.
- Escape never closes a changed footprint, also if it is pressed often.
- Not there yet: pads of different size on each layer, chamfered corners, a picture of the datasheet below it, slanted
  pads (kept, not drawn new).

## Buying (`crates/shops`, `ecad parts buy`, window `buy.rs`)

The app comes without any price. It gets them in two ways, both started by the user:

- **A file from a shop** (`table.rs`): our list is uploaded in the user's browser, the answer is read. Columns are
  known by words. The names of the columns are from knowledge of the shops, **not tried with real exported
  files**: when one is not read, add its words there and a test.
- **The user's own free key** (`ask.rs`): Farnell/Newark/element14 and TME. Only order numbers leave the computer,
  only on a press or `--ask`. The addresses and answers follow the documentation; **never tried with a real
  account**, as we have none.

The terms, read on 2026-12-28. Read them again before you add a shop:

| Shop | May we ask it? |
| --- | --- |
| Farnell, Newark, element14 | Yes, with the user's key. Answers may be kept 48 hours (we: 24), the source must be named |
| TME | Yes, a free licence for programs with the user's token. The words `tme::CREDIT` must stand beside the prices |
| DigiKey | No: not together with other programs' data, no database of one's own |
| Mouser | No: nothing may be stored or shown beside others |
| LCSC | Keys only after a review, terms unclear |
| Nexar (Octopart) | 100 parts in a lifetime for free: useless |

Keys, prices and what is at home lie in the folder of the own parts under `shops`, readable by the user only.

`library/src/passive.rs` and `passive/capacitor.rs` give plain resistors and capacitors a number of Yageo, by the
rule and the ranges in its data sheets (X7R V.25 of 2024, X5R V.21 of 2016, NP0 V.18 of 2019). A capacitor without
a voltage gets the highest up to 50 V. The rule does not say that a shop has the part.
Parts without pins and without a number (logos, holes) are not on the list.

## Replacement parts (`crates/instead`, `ecad parts instead`, window `stand_in.rs`)
- `Shelf::find` compares each pin by number and meaning, the package by its name, the function and figures by the
  words of the library's description, and `facts.txt` where both parts are in it. About 1 s for the first search
  (all libraries are read), then 0.1 s. Nothing goes out to a network.
- A wrong stand-in is worse than none: an unknown voltage or memory size finds nothing (`Unknown::NoFigure`), and what is
  less is always a `Note::Less`. What no description tells (gate voltage, capacitors of a regulator) is named by
  `Original::to_compare`.
- `put` keeps the drawing of the symbol if a pin would move, as wires end there, and deletes the old order numbers.
- Order numbers are cut to the library's name only if what follows has no digits: digits can be a voltage.
- Not compared yet: gain of optocouplers, speed grades, temperature range. Not in the search: resistors, capacitors,
  connectors ("any of the same value and size").
- Try one: `cargo run -p ecad-instead --example try 2N7002`.
