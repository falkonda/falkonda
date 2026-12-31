# The page for soldering by hand

State: 31 December 2026. `crates/hand` (`ecad-hand`), `ecad build BOARD`, *Make → Interactive BOM* (`Command::Soldering`, `case_file.rs`).
Measured against what KiCad's plugin InteractiveHtmlBom does; none of its code or text was used.

**How it works**
- `plan.rs` makes the plan: parts, lines, steps, nets and shapes in micrometres from the upper left corner of the board. `page.html`,
  `page.css` and `page.js` are written by hand and lie in the program. `write` puts them and the plan as JSON into one file.
- Lines come from `ecad_fab::lines_of`, so page and parts list agree. What is not placed by a machine but is in the parts list is there too.
- Which pad comes first: `ecad_drawing::mark`, shared with the assembly drawing. Pin names, then pad names, then what is usual. In the
  last case the page says so.
- Steps: hot (a pad lies more than 150 µm below the body), fine (pitch below 0.8 mm), flat, through, loose (nothing to solder), not
  (do not fit). In a step low parts come first (`ecad_space::heights`).
- Ticks are in `localStorage` by the name of the board, and in it by the uuid of the footprint with its value and package. If these
  changed, the tick doesn't count.

**Names can't run.** A design comes from anywhere. The plan has every `<` escaped, the script only writes with `textContent`, and the
page allows only its own script and style by their SHA-256. So **an inline `style=` or `onclick=` does nothing**: put it into the files.
Links are only made of `http(s)`.

**Checked**
- `examples/places.rs` compares pages with the position files of KiCad 11 (`KICAD_CLI`): 17 demo boards, each part once and in its
  place, 1,300 parts. Jetson Orin baseboard and vme-wren are built, but were not compared.
- `tests/page.rs`: lines, variants, places that stay empty, chips turned by 45°, hostile names.
- In Chromium: a made-up board with 3,009 parts is drawn 0.18 s after opening (5.3 MB, made in 1.9 s). Ticks after a reload and in a
  saved copy, variants, keys, a net by a click, two fingers on a small screen.

**Missing**
- Copper zones are not lit for a net, only its pads and tracks.
- What is printed on the board is that of the plain board in all variants.
- Never tried: Firefox, Safari, a real phone. The file preview of an iPhone runs no scripts, and the page says so.
- Only English.

**Trap:** the boxes of turned parts. What lies below a body is looked at in the part's own frame, or each chip at 45° would need hot air.
