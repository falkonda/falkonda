# Frames and cut lists

Tables, racks, machine stands and gates are made of bars. Draw the lines, pick a profile, and Falkonda cuts every corner to fit and
writes down how long each bar is and at which angle the saw stands.

**When?** For anything welded or screwed together from tubes, angles, beams or slotted profiles. For a single bar take the
[standard parts](solids.md#standard-part), and for bent sheets [Sheet metal](sheet-metal.md).
## A table in one minute

![From an empty part to a table and its cut list](images/frames/table.webp)
1. On an empty part click **A frame**. Pick **Table** and type how wide, deep and high it is. Press `Enter`.
2. Pick a **Profile** and its **Size**. Press `Enter`.
3. Click **Cut list**. Every bar stands there with its length and its angles, and below it how many bars to buy.

Change **height** on the left later, and the frame and its cut list follow.

![The height is changed, and the cut list follows](images/frames/height.webp)
## The tools

They stand under **All tools**, in the group **Frames**. Once there is a frame, the last three stand in the bar too.

| | What it does |
| --- | --- |
| **Lines in space** | draws the lines of a frame, or begins with a ready **Table**, **Workbench**, **Box** or **Gate** |
| **Frame** | puts profiles along lines |
| **Gusset** | plates that stiffen the corners |
| **End cap** | plates that close the open ends |
| **Cut list** | every bar with its length and angles, and how many to buy |

## Lines of your own

- Each click is a point, joined with the one before. Close to an axis the line goes straight along it.
- Click a point that is there to join it. Click on a line to begin in its middle or anywhere on it.
- `Esc` lifts the pen, so that the next click begins somewhere else. `Del` takes out the point in hand or the line under the pointer.
- Type exact places in the list of points. A name from the **Parameters** works there too, such as `height`.
- A frame also goes along the lines of a sketch and along straight edges of a part.

## Corners

- **Mitred:** both bars are cut slanted, so no open end shows. A third bar ends at them.
- **Butted:** one bar runs through and the others end at it. This is easier to saw.
- **Square:** every bar ends where its line ends. In the corners they overlap.
- Click the dot on a corner to cut that one another way, and to say which bar runs through.
- **Gap for the weld** leaves a little room between the bars.

## The bars

- Click a bar to give it another **Size**, to turn it, or to leave it out.
- **The line runs** says where the line lies in the profile. In the middle the frame gets larger than its lines, by half a profile on each side. **Outside** at the bottom shows how large it becomes.
- **Lines in a row are one bar** joins lines that go on in the same direction, so that nothing is cut without need.
- **Your own** profile: draw it as a closed shape in a sketch, then pick it under **Profile**.

## Plates

- **Gusset:** click the dots in the corners, or take all. Size, thickness and **Room for the weld** are up to you.
- **End cap** begins with every open end. Click a bar near its end to add or take out one. **Flush** makes the bar shorter by the cap, so that nothing gets longer.

## The cut list

- The length is that of the longest side, as you measure it on the bar.
- An angle is how far the cut leans from square, as a mitre saw shows it: a square cut is 0°, a usual corner 45°.
- Equal bars stand in one line. Click a line to see where they are.
- A length with **≈** is not certain: that bar ends at a corner that cannot be solved, such as two bars that leave it nearly the same way. The step **Frame** shows which corner and what is wrong. Measure that bar, or join the corner in another way.
- **To buy** shares the pieces out over few bars. Type how long bars are where you buy them, and how much the saw takes with each cut.
- **Drawing** puts the list on the sheet for the workshop, with the same numbers beside the bars. **Tables**, then **Cut list** there puts up a short one for the saw.
- **Save as a table** writes a file that every spreadsheet opens.

What this does not tell is whether the frame is strong enough. That is what [Strength and heat](strength-and-heat.md) is for.
