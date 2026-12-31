# Workshop drawings

A drawing tells a workshop everything it needs on paper: views, sizes, how exact they have to be, the material. Falkonda lays it out by itself, and it follows the part.

**When?** Whenever a person makes or checks the part. A 3D printer or a laser needs only the file. A workshop also has to know which sizes
matter, and how exact they have to be.

## Make one

![One click, and the sheet is there with every size on it](images/drawings/first.webp)

1. Open the part and click **Drawing** under **Go on with** at the right, or the sheet of paper beside the 3D view.
2. Look at **Check** at the left. It says **Everything has its size**, or names what the workshop could not know yet. **Add** puts that size on the paper.
3. Fill in the **Title block** at the right: a number, your name. Title, material and mass come from the part.
4. Click **Save as PDF**.

`Esc` or **Back to the part** leaves the drawing. It is kept with the part.

## Of an assembly

Open the assembly and click **Drawing**. Falkonda cuts it open where one sees the most, gives every part a number in a circle, and writes the parts list with material, mass and how many there are. The numbers are the ones of the parts list in the window.

An assembly of three or more different parts gets a second sheet, on which everything is **pulled apart**, so that parts inside show too, each with its number. A parts list of more than 16 rows gets sheets of its own, and has as many as it needs. A part that would still stand behind another one goes further out until it is seen.

- **View**, then **Pulled apart** adds such a sheet by hand. Click the view and switch **Pulled apart** off to put it together again.
- With more than 25 different parts the numbers stand only on the sheet that is pulled apart, because they would cover the other views.
- A file with many bodies that was opened as one part: click **Make an assembly of it** under **Check**. Equal bodies then share one row.
- Move a part or change a joint, and the drawing follows.
- Screws, pins, nuts and shafts are left whole in a section, because there is nothing to see inside of them. Click the section to change that: under **Cut open** each part has a switch.
- **Check** also tells when no view shows a part that is in the list.
- Only the sizes over everything are on it. The sizes to make a part stand on the drawing of that part.

## Change it

![A section is added with one click on a hole](images/drawings/change.webp)

- **Drag** a view or a size to move it. Views in line with each other stay in line.
- **Click** a size to change how it is written. Click it twice quickly to change the part itself: the number moves the part, and the drawing follows.
- `Del` deletes what is picked, `Ctrl Z` brings it back.
- **Paper**, **Scale** and **Projection** are at the right when nothing is picked. **First angle** is usual in Europe and India, **Third angle** in America.

When something new does not fit, the paper becomes larger by itself, and Falkonda says so.

## Add something

| | |
| --- | --- |
| **View** | the part from another side, or in 3D |
| **Section** | click a hole, and the part is cut open there |
| **Detail** | click a small place to show it larger |
| **Dimension** | click one line, or two for the distance between them |
| **Tolerance** | position, flatness and the like |
| **Surface** | how smooth a face has to be |
| **Note** | words, with a line to the part or free on the paper |
| **Auto dimension** | adds every dimension that is still missing |

## How exact

Every size may be off by what **For everything without its own sign** says. **Medium** is right for most milled parts and means ±0.2 mm at 20 mm.
Where that is not enough, click the size and choose under **How exact**:

- **Fit**, for a bearing or a pin. `H7` in a hole lets a pin slide in by hand. The limits are written into a table on the sheet.
- **Plus and minus**, for one number both ways.

Ask for as little as you can: every tight size costs money.

A position or a right angle is measured from another face. Choose **Tolerance**, **Reference face**, and click that face first. It gets the letter A.

## Give it away

Send the PDF together with the STEP file: the machine reads the STEP file, a person checks against the drawing. **DXF** saves the sheet for other CAD programs.
