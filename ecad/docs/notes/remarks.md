# Remarks at a place, and the review

State: 31 December 2026. Crate `ecad-remarks`, commands `ecad remarks` and `ecad review`, panel `crates/app/src/remarks.rs`
(*Check → Remarks*, `Shift F9`, and *Check → Review*).

**The file** `NAME.remarks` lies beside the project, never in KiCad's files.
- One line for each thing somebody said or did: remark, answer, done, tick. Nothing is ever changed, only added, and
  "removed" is a line too. So two people who both wrote give a file that is right when git takes the lines of both
  (`*.remarks merge=union` in `.gitattributes`, which `ecad merge --git` and the first remark in a git project see to).
- Lines are sorted by what they belong to, and each has an id. The same line twice counts once. Marks of a conflict that
  somebody committed are skipped, and lines of a newer version are kept.
- `add` reads the file again before it writes, so that two windows don't lose each other's words. The panel looks every two
  seconds if somebody else wrote.
- What is written last counts last: times go to the microsecond, and `add` moves a time that is not later than what it answers
  (`put_last`). With whole seconds two commands in one second counted by their random ids, so by chance.
- The number of a remark counts by time. After a merge numbers can shift; ids don't.

**Places.** A remark on a part keeps the id of the part and the place in its own turn, so it goes along when the part moves,
turns or changes sides. If the part is gone, it stays where it was and says so (`Stands`).

**The review** has 18 points that no program can see; what our checks find is not in it. A tick remembers a fingerprint of what
it is about (`Seen`: the places of parts and the outline for some points, the whole design for others). After a change it is
old and asks to be looked at again; undo makes it fresh again. The last tick counts.

**Before the factory files** open remarks and points found wrong are doubts, as an unfinished connection is. Points not yet
looked at are not told there.

**Checked** by the tests of the crate (with real merges by git, with and without the rule), of the command, and
`crates/app/tests/app/remarks.rs`. With KiCad 11 (`kicad-cli`): a board of 1,198 parts with such a file beside it gives the same
report of 432 findings as without, and no file of the project changed by a byte. The schematic was only compared byte by byte,
as that build of KiCad has no part for schematics.

**Not done:** pictures or drawn lines in a remark, telling people by mail, remarks on a product of several boards.
