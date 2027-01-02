# Words in other languages

Every word a person reads goes through `say!` of the crate `ecad-say` (it lies in falkonda/falkonda, `ecad/crates/say`; the boards use the same one). English stays in the code and is
the key. What `say!` gives is a `Said`: the pattern and its values. It becomes a text only when it is drawn, so the language can change at once.

| In the code | For |
| --- | --- |
| `say!("Hide")`, `say!("{} mm wide", fmt(x, 2))` | all a person reads, instead of `"Hide"` and `format!` |
| `say!("{n} part\|{n} parts", n = l.len())` | one and several. Never `if n == 1`, never an `s` glued on |
| `say!("Route", as "job")` | one English word with two meanings |
| `word!("Extrude")` | where a `&'static str` is needed; `Said::known(x)` shows it. A table may hold `Said` too, as `say!` without values is a constant |
| `Said::name(x)` | names a person gave: parts, files, sketches. Never translated |
| `Said::measure(format!("{} mm", ..))` | a number with its unit; it gets the decimal sign of the language |
| `Said::join(list, ", ")`, `Said::names(&list, ", ")` | lists, instead of `.join(" and ")` |
| `.inside()`, `.large()`, `.sentence()` | small or capital letter in front, full stop behind, instead of `to_lowercase` and the like |
| `.english()` | the English text, for commands, files, scripts and tests |

- **Whole sentences.** Don't put a sentence together from pieces (`"{} {} lines"` with "takes" or "take"): other languages turn it around. Two whole sentences cost nothing.
- A `Said` has no `Display`: `format!("{x}")` doesn't compile with it, on purpose. Use `say!("{x}")` or `Said::join`.
- `String::from(said)` and `.into()` into a `String` give English without a word. Good for a file, wrong for the screen.
- **Names that are kept in a document** (a new step, a stop, a variant) stay English text, written with `word!` or listed as plain, or the file would change with the language.
- What only the program reads, such as ids, keys and lines of a file, needs nothing if it looks like one. Else it goes into `languages/plain.txt`.
- Commands (`--help`, what they print), scripts, and the setup sheet of the milling stay English.

`cargo test -p app-ui --test words` finds every text that nobody marked. After a change of the texts of `app-exchange` it asks for a new `crates/app/src/told.txt` and says how.

## Bringing a branch over

1. `git merge origin/main`. With conflicts: `cargo run -p app-ui --example bring -- settle`. It goes word by word, so a line where you changed the code and main put `say!` around a text mostly
   settles itself. What it prints as left is yours.
2. `cargo run -p app-ui --example bring -- wrap` puts `say!` around the texts that came with your branch.
3. `cargo check --workspace --all-targets`. The usual mistakes: `&'static str` wanted (`word!`), `String` in a signature that now carries a `Said` (change the signature), `if n == 1` (plural),
   `{e}` in the `println!` of a test (`e.english()`).
4. `cargo test -p app-ui --test words`.

Missing: the books of `app-build` (`LATER` in that test) are still English.
