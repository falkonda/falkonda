# Languages: every word of the window in one place

State: the crate `ecad-say`, its macro and the tool `words` are there. Nearly all pages and engines are wrapped; what isn't shows English
in every language, and nothing breaks.

## Saying something

- `say!("Track {net} is {gap:.2} mm too close")` instead of `format!` or a plain text. English is the key, so there are no invented
  names and no list to keep. It gives a `Said`, which becomes a text only when it is drawn: another language shows at once, also in
  what was said before. The command, scripts and files stay English.
- What draws (`Ui::text`, `button`, `paragraph`, `wrapped`, …) takes `impl Say`: a `Said`, or a plain text, which stays English.
- A `Said` has no `Display` and no `Deref` on purpose. `format!("{said}")` would be English for ever without anybody noticing, so it
  doesn't compile. `.english()` or `String::from` where English is meant: files, ids, tests, comparing.
- Values: names of nets and parts stay as they are, numbers get the decimal sign of the language. A text that is wholly a size
  (`0.25 mm`) is noticed by itself; else `Said::measure`. `Said::name` for what is the same everywhere.
- `say!("{n} part|{n} parts")` for one and several. The first value that counts decides; `say!("{n} of {m}|…", n = …)` names it.
  `||` is a real line, `{{` a brace.
- `say!("Route", as "job")` where one English word has two meanings.
- Whole sentences, never pieces: not `"Here it {verb} {name}"` with a verb from elsewhere. Other languages order them differently.
- `Said::join(all, ", ")`, `a.then(b, " ")`, `+=`. `.sentence()` gives a capital and a full stop, `.inside()` small letters in the
  middle of an English sentence.
- A text that has to be a `&'static str` first, such as the label of a step to undo or the words of an engine: `word!("Route all")`, and
  `Said::known(text)` where it is shown.
- `code("Footprint")` for what only the program reads: words of KiCad in a report, names of fields.
- Names of buttons for tests (`ui.button("rules start", …)`, the first text) are never shown and stay plain.

## Engines

An engine gives `Said` for everything that the window shows, never a finished `String`. The command and reports print `.english()`.

- An error that is an enum gets `said()`, and its `Display` writes `self.said().english()`. An error that is only words is a `Said`:
  `Result<_, Said>`. Into a `Box<dyn Error>` it goes by itself with `?`, into a `String` with `.map_err(String::from)?`, and is English then.
- Through `std::io::Error` or a boxed error a text goes as `Told(say!(…))`. `Said::of(&error)` gives it back, and looks up the words of
  any other error, so texts of errors that are fixed stand in `word!`. In `say!("… {e}")` errors are taken that way by themselves.
- A `From<Said> for String` exists, so `?` and `.into()` can lose the language without a word of the compiler. Look where `String`s are kept.
- A word chosen in the code and put into a sentence (`let side = word!("front")`) counts as a name: `Said::known(side)`. Better is one
  sentence for each word.
- Importers: `report.add(level, word!(…))`, and `report.item(level, sentence, thing)`, where the thing may be a name or a `Said`.
- Comparing two texts of a simulation or a check: compare the English ones.
- A `From<&str>` and `From<String>` exist too, and what comes in by them stays English. `Said::known` for a fixed text, `Said::same` or
  `Said::name` for what is the same everywhere, `Word(text)` where it is drawn.

The compiler finds what was lost on such ways, if it is asked. In `say/src/lib.rs` put `#[cfg(any())]` in front of one of these, never to be
committed, and read what `cargo check -p ecad-app --keep-going` says:

1. `From<Said> for String`: texts that turn into English and go on as such. `ecad-cli` may be emptied meanwhile, it needs them.
2. `From<String> for Said`: sentences that were put together before. Sizes and names may come that way.
3. `From<&str> for Said` and `Say` for `str`, `String` and `Cow`: fixed texts that are drawn as they are, such as the name of a tool.
   Many of these are names of buttons for tests, or names of parts and nets, and are right.

What stays English on purpose: netlists and messages of SPICE, files and drawings for the factory and for cables, tables as CSV, names of
rules and the files of rules, KiCad's own words for its findings (`describe.rs` in `drc` and `erc`) and for mistakes in rules, program files with pins,
everything that is written into a board or schematic, descriptions of footprints and symbols, the file of notes beside an import, the ledger of a team,
countries of shops, what an AI reads (`ecad-link`, apart from `programs.rs`), and texts that only a command prints.

## The tool

    cargo run -p ecad-say --features tool --bin words -- crates/app/src          what is written straight into the code
    cargo run -p ecad-say --features tool --bin words -- --wrap FILES            puts say! around it, then mend what the compiler says
    cargo run -p ecad-say --features tool --bin words -- --into languages crates brings each file of a language up to date

`--wrap` is for a page that has none yet. On one that has, it would also wrap what was left plain on purpose.

## A language

One text file in `languages/`, such as `de.txt`: `name:`, `plural:` (same, one, zero-one, russian, polish, czech, arabic) and `decimal:` at the
top, then the English line and below it the translation. `= ` was read by a person, `~ ` was made by a machine, `?` is missing, `+ ` are
everyday words for the search. A translation whose values differ from the English ones is told by the tool and shown in English.
`Language::trial()` is the test language: brackets around every text and doubled vowels, to see what was forgotten and what is cut off.

The CAD app has files of its own and adds them with `Language::add`. The crate knows nothing of boards.
