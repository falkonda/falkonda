# Languages: every word of the window in one place

State: the crate `ecad-say`, its macro and the tool `words` are there. Pages are wrapped one after another; a page that isn't yet
shows English in every language, and nothing breaks. No language ships yet.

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
