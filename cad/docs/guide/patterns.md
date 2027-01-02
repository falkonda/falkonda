# Patterns for fabric and leather

A seat cover, a bag, a drum skin, veneer on a curved door: what is cut out of a flat sheet has to lie on a curved shape later. **Flatten**
lays the faces of your part flat, finds the seams, says how far the stuff has to stretch, and prints the pieces in true size.

## Open it

Pick the faces that shall be covered, or nothing for the whole body, and click **Flatten** in the bar at the top. Where the bar is full it is under **All tools** (`Shift A`). In the search (`Ctrl K`) it
answers to "pattern", "upholstery", "veneer" or "unwrap", too.

![A ball becomes eight pieces, with the stretch in colours](images/patterns.png)

1. Choose the stuff under **Made of** at the right: leather, woven fabric, veneer, paper and six more.
2. Wait a few seconds. The program tries many ways to cut the shape open and takes the one with the fewest and shortest seams.
3. Press `Space` to see the pieces flat, and `Space` again for the shape.
4. Click **Save PDF** and print it at 100 %.

## Choose the faces

With **Faces** (`F`) a click takes a face, or leaves it out. **Add what joins smoothly** at the left takes everything that goes on from there
without an edge. **Whole body** takes all.

## Read the colours

| Colour | What it means |
| --- | --- |
| Pale | It lies there as it is |
| Orange to red | It is stretched. Red is all this stuff gives. |
| Blue | There is too much of it, it has to be pressed together. Dark blue is as much as goes without a fold. |

Point at a place to read the number. At the right stand the largest stretch and the largest shrink, and whether the stuff goes around the shape.
Flat faces, cylinders and cones unroll without any stretch.

Single spots, such as the tip of a seam that ends inside of a piece, may be a little over the limit: that is less than half a percent of a piece,
and real stuff gives there.

## Change the seams

| In the bar | What a click does |
| --- | --- |
| Seams, `S` | On an edge: it becomes a seam. On a green seam: it is taken away. |
| Draw a seam, `D` | The first click says where a seam begins, the second where it ends. It may end inside of a piece: that is a dart. |

A seam all around the shape comes with **X**, **Y** or **Z** at the right. It goes through the middle, or through the place you clicked with
**Draw a seam**.

As soon as you change a seam, all of them are your own and stay where they are. **Let the program propose them** (`P`) gives the work back to
it, `Ctrl Z` undoes each step.

**Every sharp edge is a seam** cuts at the edges where the stuff would be folded otherwise.

## Tell it about your stuff

Every stuff comes with usual numbers. Yours may be different, so measure it once:

- **May stretch:** draw two marks 100 mm apart on a strip, pull it as hard as you would on the shape, and measure again. 104 mm are 4 %.
- **Threads may lean:** woven stuff hardly stretches, but when it is pulled slanted its squares become rhombs. So far they may lean before it folds.
- **Thickness:** the pattern is made for the middle of the stuff, so thick stuff on the outside comes out larger. **As a lining** makes it smaller.

**Thread** says where the thread or the grain runs: along the longest way of each piece, or along X, Y or Z of the part. **Turned by** 45° lays woven stuff
on the bias, which goes around curves much better.

## Edges and marks

| Number | What it does |
| --- | --- |
| Seam allowance | So much is added outside of every seam, for the stitches or the glue |
| Hem | So much is added where nothing is sewn on, to be folded over |
| A mark every | Short lines on both sides of a seam. They meet when it is sewn right. One end has two, so that nobody sews it on upside down. |

Both sides of a seam have the same letter and the same length. Click a letter in the list, or a seam in the flat picture: both sides light up.

## Cut it out

- **PDF:** in true size over as many pages as it takes. Glue the pages together at their names, A1 beside A2. First measure the line of 100 mm on
  the first page: if it is not 100 mm, the printer has changed the size. "One large page" is for a plotter or a copy shop.
- **DXF** and **SVG:** for a cutting table or a laser. The line that is cut, the one that is sewn, marks, thread and words lie on layers of their own.
- **Lay on sheets** lays the pieces onto a roll or a hide with little waste: [Cut parts out of sheets](cutting-sheets.md). Pieces with a thread keep it along the roll.

> [!WARNING]
> Artificial leather and wrapping film are often PVC. Never cut that with a laser: it gives off chlorine.

## In a terminal

`--flatten folder` says everything about the pattern of a part, and writes PDF, DXF and SVG into the folder. The choices are those that are saved in the part.

## Good to know

- Cut a trial piece first, out of cheap stuff. The limits are usual values, and nobody can work out how your roll behaves.
- An assembly is covered part by part: open one of its parts first.
- A mesh has no faces. **Mesh to solid** makes them first.
