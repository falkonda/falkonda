# Numbers and variants

## Type sums

Every number takes a sum: `25.4*3`, `80/2-5`.

## Give a number a name

If the same number counts in several places, name it once.

1. On the left click **+** beside **Parameters**.
2. Type a name, such as `wall`, and press `Enter`.
3. Type its value and press `Enter`.
4. In a step click a number and type `wall`, or `wall*2+1`.

![A number gets a name, and everything that uses it follows](images/numbers/parameter.webp)

Quicker: click a number with the right button and choose **Make it a parameter**.

Change `wall`, and everything that uses it follows. Point at a parameter to see what uses it.

## One part in several sizes

Small, medium and large can be one project.

1. Give the numbers that differ a name, as above.
2. At the right, under **Go on with**, click **In more sizes**. The small table beside **Parameters** does the same.
3. Click **Add a variant**. Name each row and type its numbers.

Pale numbers are shared by all rows. As soon as you change one, it counts for its row only. The table also shows how heavy and how large
each size is.

A size that does not work says why at the end of its row, for example a hole that is wider than the plate. The other sizes go on working.

With nothing chosen, the right side has **Variant**: click a name there to see that size. **See all of them** puts all sizes side by side.

## A table from a spreadsheet

![A table is pasted, and the part has all its sizes](images/numbers/sizes.webp)

Falkonda reads the tables of Excel, LibreOffice and Google Sheets. The first column says what each size is called, the first row what the
columns mean:

| Name | wide | Rib | Material |
| --- | --- | --- | --- |
| Small | 36 | no | Steel |
| Large | 84 | yes | Brass |

1. Copy the cells in the spreadsheet.
2. Open the table under the part and press `Ctrl V`, or click **From a spreadsheet** and **Paste a table**.

A heading is the name of a number, the name of a step, or Material. Rows with a name that is there already are changed, others are new, and
none is taken away. Decimal points and commas both work, and so do headings with a unit, such as `wide (in)`. If something in the table is
wrong, Falkonda says in which row, and nothing changes.

**Open a CSV file** reads a file. **Copy the table** and **Save as CSV** go the other way, with the mass and the size of each.
Cells can also go in from one number on: click it in the table and press `Ctrl V`.

## More than numbers

**Add a column** below the table:

- **A size in a sketch** takes one that has a name there.
- **A step, in it or not** switches a hole, a rib or anything else on and off in each size. What stands on a step that is off goes with it, such as
  its rounded edges. The same is in the menu of each step: **Only in some sizes**.
- **Material** lets each size be made of something else.

Click the name of a column and choose **The same in every variant** to take the difference out again.

## Use the sizes

- In an assembly, pick the part and choose its **Variant** at the right. The same part can be there in several sizes, and the parts list
  counts each by itself. A size that an assembly uses cannot be deleted by mistake.
- On a drawing, click **Tables** and **Sizes**: one drawing for all sizes, with a list of what they differ in.
- **Export** saves the size you see, and its name is in the name of the file. **All sizes** there makes a file for each one, as STEP, 3MF or STL.
- The pages for printing and milling show at the right which **Size** is meant. Choose another one there, and everything is worked out again.

Without a window: `cad-app sizes part.cad --table sizes.csv --step folder` takes a table and writes every size. `cad-app sizes --help` shows the rest.
