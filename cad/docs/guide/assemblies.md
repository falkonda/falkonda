# Put parts together

An assembly holds several parts, says how they are joined, and moves the way the real thing will. You see what bumps into what before anything is made.

## Make one

1. Click the plus beside the tabs, then **Assembly**. If a part is open, the menu also offers an assembly that begins with it.
2. Click **Insert** and choose a part of this project, **A new part**, **A circuit board** or a file. The first one stands on the ground: it never moves.
3. Insert the next part, and drag it to where you can see it well.
4. Click **Joint**, or press `J`. Click a place on the part that should move, such as a hole, then the place on the other part where it belongs.

The part jumps into its place. Falkonda looks at both places and picks the joint that fits, and says why. Is it another one? Change **Kind** at the right.

| Kind | |
| --- | --- |
| **Fixed** | nothing moves, as with screws or glue |
| **Turns** | a hinge or a wheel |
| **Slides** | a drawer |
| **Turns and slides** | a rod in a hole |
| **Lies flat** | slides and turns on a face |
| **Ball** | turns every way about a point |
| **Screw** | turning drives it along |
| **Pin in a slot** | a pin in a long hole |

Is it the wrong way round? **Turn over**, or **Quarter** for a quarter turn. **Distance** leaves a gap between the two places.

## Move it

- **Drag** a part. Everything that is joined to it comes along, also when the parts form a closed chain.
- Click a joint and type a number, or pull the slider.
- **Turns only so far**, or **Goes only so far**, gives a joint its two ends.
- **Hold it here** is a brake: nothing else moves this joint.
- **Stop at contact** in the bar lets a part stop where it runs into another one.
- **Start pose** brings all joints back.

To play a movement, click the plus beside **Poses**, move the parts, and click the plus again. `Space` plays the poses one after the other.

## Does it fit?

Look at **Checks** at the right, with nothing picked.

- Parts that run into each other are marked, with how deep. **Show** goes there. A press fit or a screw in plastic is right that way: **It is meant to** takes it off the list.
- "It can move in 2 ways" says what is still loose. **Everything is held** means nothing moves any more.
- Click two parts with `Ctrl` held down to see how near they are to each other.
- **Section** cuts the view open, the parts stay whole.

## Many parts

- Click a part and the list at the left goes to it. In a closed group the first click takes the group, the next one opens it and takes the part.
- **Group** puts what is picked together. A group can be moved, hidden and folded away as one thing.
- An assembly can be put into another assembly.
- Change a part once, and it changes everywhere it is used. Double-click a part to open it.
- **Pull apart** shows how everything goes together.
- **Parts list** counts equal parts and gives material and mass. **Save as a table** writes it for a spreadsheet.

## Boards and cases

**Insert**, **A circuit board** puts a KiCad board in with all its parts. If a [case](case.md) made around that board is there too, the board goes to its place in it by itself. When the board changes, the assembly follows.

## Pictures and videos

Click **Picture** in the bar. Every ready video shows by itself how the joints move: from pose to pose, or a single joint between its two ends. In a scene, **The joints** at the right says what moves: **Stand still**, **Show how it moves**, or go to one of your poses. Click a part to give it a surface, for all equal parts or for **Only this one**. More is in [Pictures and videos](pictures-and-videos.md).

## From a script

A PartScript can make the parts and join them, move them in a video, and list the nearest distances on the way. `assembly([...],"arm.cad")` in it writes a project that opens here. See [Videos from a script](videos-from-a-script.md).

## Files of other programs

Open a STEP file with several bodies and click **Make an assembly of it**. The bodies keep their names and colours, stand where they stood, and equal ones are counted together. The joints of Fusion 360 and SolidWorks are not taken over yet: join the parts that should move here.

**Export** saves the assembly with every part in its place.
