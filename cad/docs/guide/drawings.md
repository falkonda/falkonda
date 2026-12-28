# Workshop drawings

A drawing tells a workshop everything it needs on paper: views, sizes, how exact they have to be, the material. Falkonda lays it out by itself, and it follows the part.

## Make one

1. Open the part and click **Drawing** under **Go on with** at the right, or the sheet of paper beside the 3D view.
2. Look at **Check** at the left. It says **Everything has its size**, or names what the workshop could not know yet. **Add** puts that size on the paper.
3. Fill in the **Title block** at the right: a number, your name. Title, material and mass come from the part.
4. Click **Save as PDF**.

`Esc` or **Back to the part** leaves the drawing. It is kept with the part.

## Change it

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
| **Size** | click one line, or two for the distance between them |
| **Tolerance** | position, flatness and the like |
| **Surface** | how smooth a face has to be |
| **Note** | words, with a line to the part or free on the paper |
| **Missing sizes** | adds every size that is still missing |

## How exact

Every size may be off by what **For everything without its own sign** says. **Medium** is right for most milled parts and means ±0.2 mm at 20 mm.
Where that is not enough, click the size and choose under **How exact**:

- **Fit**, for a bearing or a pin. `H7` in a hole lets a pin slide in by hand. The limits are written into a table on the sheet.
- **Plus and minus**, for one number both ways.

Ask for as little as you can: every tight size costs money.

A position or a right angle is measured from another face. Choose **Tolerance**, **Reference face**, and click that face first. It gets the letter A.

## Give it away

Send the PDF together with the STEP file: the machine reads the STEP file, a person checks against the drawing. **DXF** saves the sheet for other CAD programs.
