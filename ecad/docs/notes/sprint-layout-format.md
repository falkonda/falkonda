# Sprint-Layout: boards and parts of its library

Found out from files that people published and from comparing with KiCad 11's finished program. **Write no code here by reading KiCad's
source.** No files of others go into this repository: the tests write their own (`src/tests.rs` of the crate `sprint`).

Version 6 (`.lay6`) and its library (`.lmk`) are read. Older files (`.lay`) begin with their version, and `trouble` says to save them anew
in version 6.

## The file

Little endian. Lengths are 1/10000 mm, y points up, and the board goes from 0 down to minus its height. Texts are in the code page of
Windows: 1252, or 1251 if the letters look like it.

- `06 33 aa ff`, then the number of boards. In `.lmk` it is the number of things, and there is no board around them.
- **Board, 534 bytes:** name at 0 (its length first, 31 bytes), width 35, height 39, a byte for each of seven layers from 43 on: the rest
  of it is copper. Names of two background pictures at 87 and 288, origin 521 and 525, 529 has inner layers, 530 number of things.
- **Thing, 77 bytes:** kind (2 pad, 4 area, 5 circle, 6 track, 7 text, 8 flat pad), x and y (floats) at 1 and 5.

| At | |
| --- | --- |
| 9 | radius, height of a text, width of a flat pad (float) |
| 13 | radius of the hole or the inner one of a circle, height of a flat pad (float); thickness of a text |
| 17 | width of a line or a spoke; where an arc begins, in 1/1000 degrees |
| 22 | layer: 1 copper on top, 2 print on top, 3 copper below, 4 print below, 5 and 6 inner copper, 7 outline |
| 23 | pad: 1 round, 2 eight-sided, 3 square, 4 to 6 the same twice as long, 7 to 9 the other way; circle: 1 filled; text: 1 designator, 2 value |
| 28 | number of the part, 2 bytes |
| 31 | where an arc ends; for pads a byte for each copper layer, a bit for every spoke in steps of 45 degrees |
| 41 | how far a plane stays away, 0 is joined |
| 50 | pad: joined with spokes; text: mirrored. 51 text: upside down |
| 52 | area: cut out of the plane |
| 53 | text: degrees clockwise |
| 57, 58 | hole has copper; no solder mask on it |
| 74 | 1 on areas that say one point more than they have |

- Behind the 77 bytes: its text, the name of its part, the groups it is in. Then kinds other than 5 and 7 have their points. A text has its
  lines as things of their own (without text and groups), and a designator what the placing machine needs: middle, turn, package, comment.
- Behind all things, for each pad: the numbers of those it is to be joined with, counted from 0. Both ends say it.
- At the end the project's name, author and company, 101 bytes each, and a comment.

## What we make of it

- **Parts:** things with the same number. Else a group with two pads or more, or with one pad and print, if no track or area is in it. A
  part has no origin: it is the middle of its pads. Pads have no numbers. They get those of their order, and the notes say so.
- **Vias:** round pads with copper in the hole that belong to no part, with a hole up to 0.5 mm, or up to 1 mm with tracks on two layers.
- **Nets:** what copper joins, and the wires in the air. The plane is GND.
- **Planes:** the same copper as there, cut out here, as a zone. Only the edge gets 0.3 mm. Our letters are a little different, so the
  plane is cut out around ours.
- A filled arc is filled up to the line between its ends. That is how marks of capacitors and transistors come out right.
- Copper inside of a pad or its hole is left out. It changes nothing, and KiCad finds it open.
- Tracks with flat ends become round, which the notes say.

## Numbers (31 Dec 2026)

- 17 public files with 21 boards and 1 part of a library, all of KiCad's test data. A search on GitLab found no other.
- All are read to the last byte. The 17 boards that KiCad 11 imports too have the same number of pads there, 10,379 together.
- KiCad 11's design check: no error on 13. The other 4 have 7 open connections, which are open in the original too: wires in the air, and
  a piece of plane that nothing joins.
- All 17 take 3.6 seconds.
- KiCad's import has no planes, no nets and no vias, and turns some texts wrongly. Those we could compare only with the eye.

## Not read

- Pictures behind the board: the file has only their names. Which rules the planner had set.
- Versions 5 and older, and `.lmk` from them.
