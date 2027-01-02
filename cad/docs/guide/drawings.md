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
| **Tables** | a hole table, a bend table, the parts list, the table of fits, the list of changes |
| **Revision** | writes down what has changed |
| **Template** | your company, its logo, and a frame of your own |
| **Auto dimension** | adds every dimension that is still missing |

## Slanted faces, several holes, long parts

Falkonda adds these views by itself where a part needs them. By hand they stand under **View**. Each has a line that says what it does, and the bar at the bottom tells the next click.

![Click the line of a slanted face, and the view looks straight at it](images/drawings/slanted.webp)

| | |
| --- | --- |
| **Auxiliary view** | Looks straight at a slanted face, so nothing in it is squeezed and its holes are round. Click the line of the face. An arrow with a letter shows from where. |
| **Aligned section** | Cuts from place to place and lays everything flat. Click the middles of the holes one after the other, then press `Enter`. Every distance along the cut is true. |
| **Crop view** | Keeps only a piece of a view. Draw around it with the mouse button held, or click its corners and press `Enter`. |
| **Broken view** | Leaves out the middle of something long, so the rest can be larger. The sizes still say how long it really is. |

`Esc` takes the last place back, then puts the tool away. Click such a view to change it at the right:

- **Only the face** leaves out everything behind a slanted face. **Turned upright** turns the view straight on the paper; a bent arrow with the angle then says so.
- **Shortened** switches the gaps on and off. The scale of the sheet changes with it, so that everything fits. **Left out** is how much is gone.
- **By hand** and **Zigzag** are the two ways to draw the line where a view is cut off. **Show all of it** brings the rest back.

Is a hole in a slanted face without a view that looks at it? **Check** says so, and **Add** makes the view with its sizes.

## Many holes

**Tables**, then **Hole table** gives every hole a name, and a table tells its place and size. The dimensions that say the same go, so the view stays easy to read. Holes with a tolerance keep it.

- Click the table to change it. **Equal ones together** counts them, instead of a row for each.
- **Places are counted from** the lower left corner of the part, or from the middle of a round one. **Another place**: click a hole, or an upright and a level edge.
- **Drag** the table where you like. **Place it by itself** lets Falkonda choose again.

## Sheet metal

A bent part gets a second sheet with its **flat pattern**: what the laser cuts, how large and how thick it is, thin lines where it is bent, and a table with every bend. **Up** is towards you, **Down** away from you.

- **View**, then **Flat pattern** adds it by hand, also to a part from a STEP file. Falkonda then guesses how much a bend takes: tell your workshop, or let them unfold it themselves.
- For the laser itself send the file from **Flat pattern** of the part: see [Sheet metal](sheet-metal.md).

## When something changes

Click **Revision** and **Write it down as** A when the drawing leaves your hands. From then on Falkonda knows what is different: change the part, click **Revision** again, and it says what each dimension was before. **Write it down as** B puts that into the list on the sheet, the letter into the title block, and a small triangle at every dimension that changed. You can write words of your own instead.

## Inches

Click beside the drawing, so that nothing is picked. Under **Sizes** at the right choose **Inches**, and **Millimetres behind them** if both should be read. Under **Paper** are A to E of America. The part itself stays as it is, and the next drawing begins the same way.

## Your company on every drawing

1. Click **Template**. Type the name of your company and choose a logo: a picture (PNG, JPG) or a drawing (SVG, DXF).
2. **Add a field** if your drawings need one more, such as the customer.
3. Switch **Use it for new drawings** on.

Has your company a frame of its own? **Open a frame** takes it from a DXF or SVG file in its real size. Words in curly brackets are filled in, such as `{title}` or `{number}`. **Save an example** gives you the usual frame to begin with. Each paper size can have its own; the others keep the usual one. The template goes with the file of the part, so whoever opens it sees the same.

## Rules of your company

![The drawing says what breaks a rule, and one click mends it](images/drawings/rules.webp)

Many companies have rules for their drawings: which paper, how thick the lines, which fields are filled in. Write them down once, and Falkonda looks after them.

1. Click beside the drawing, so that nothing is picked, and then **Company rules** at the right.
2. Click **Begin with this drawing**. What it does already becomes the rules. Change them as you like; what you leave open is allowed.
3. Switch **Use them for new drawings** on.

From then on **Check** at the left names everything that breaks a rule, and why. **Mend** repairs one thing, **Mend all of them** the rest. What only you can know, such as a drawing number, has **Show** instead: it takes you to the place. Falkonda never changes a tolerance or a material by itself, because then the part could be another one.

| Rule | |
| --- | --- |
| **Paper**, **Scales**, **Sizes**, **Projection** | what a sheet may look like. Mending takes the nearest one on which everything fits |
| **Visible lines**, **Letters at least** | in millimetres on the paper |
| **General tolerances**, **Never closer than**, **Fits** | how exact your workshop works |
| **Has to be filled in**, **Fields of your own** | the title block. A field of your own gets a place in it |
| **Drawing number** | its pattern: `AB-####` is AB, a dash and four figures. `@` stands for a letter, `*` for anything |
| **Materials that may be used** | everything else is told. In an assembly each part is looked at |
| **Layers of a DXF** | names, colours and lines, as the other program or the laser expects them. The file of a flat pattern keeps to them too |

The rules go with the file of the part, so whoever opens it sees the same. **Save a file** gives them to a colleague, **Open a file** takes them. It is plain text, which you can also write yourself:

```
rules 1
# what begins with a # is only for people
name "Example Ltd."
papers A4 A3 A2
scales 2 1 0.5 0.2 0.1
angle first
general f m
fits "H7" "g6"
need "title" "number" "material" "Checked by"
number "AB-####"
material "Steel S235"
layer visible "OUTLINE" 7 continuous
end
```

## How exact

Every size may be off by what **For everything without its own sign** says. **Medium** is right for most milled parts and means ±0.2 mm at 20 mm.
Where that is not enough, click the size and choose under **How exact**:

- **Fit**, for a bearing or a pin. `H7` in a hole lets a pin slide in by hand. The limits are written into a table on the sheet.
- **Plus and minus**, for one number both ways.

Ask for as little as you can: every tight size costs money.

A position or a right angle is measured from another face. Choose **Tolerance**, **Reference face**, and click that face first. It gets the letter A.

## Give it away

Send the PDF together with the STEP file: the machine reads the STEP file, a person checks against the drawing. **DXF** saves the sheet for other CAD programs. Click a table and **CSV** saves it for a spreadsheet.

The STEP file can carry the sizes and tolerances itself: **Export**, **Another CAD program or a machine shop**, **Sizes and tolerances**. Measuring machines and other CAD programs then know which face each one is about. Opening such a file puts them back onto a drawing.
