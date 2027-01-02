# Pictures and videos from a script

One PartScript can make a part, its pictures and its video. Change a size, run it again, and all of them are new.

```sh
ecad film lamp.kern          # makes every picture and video in the script
ecad film lamp.kern --look   # first only small pictures of each scene, on one sheet
```

A script without any of the words below gets a video of everything in it.

## In the window

1. Open the page **Picture** and click **Script** above the part. What you chose there stands on the left as a script.
2. Type a line below it, such as `light("evening")` or `scene(3,view="low")`, and press `Enter`. The picture changes at once, and `Ctrl Z` takes it back.
3. Click a line of a scene to see that scene. A right click puts a line into the field below, to change it and send it again as a new one.
4. The button with two sheets at the top copies everything: the part and its video, as one script.

In the window `film` and `picture` need no bodies and no file name: `film(style="catalogue")` is enough, and **Save video** makes the file.

## The shortest way

```python
b=box(60,40,12)
b.fillet(4,Z)
film(b,"box.mp4")
```

That is a finished video: near first, then all of it, with its name and its size. `style=` chooses another one:

| `style=` | |
|---|---|
| `"launch"` | dark and slow, near first; this one if nothing is said |
| `"catalogue"` | on white, from all sides |
| `"apart"` | every part on its own, and back together |
| `"turntable"` | one turn without an end |
| `"short"` | upright, seven seconds, for a phone |

Several bodies go in as a list: `film([housing,lid,screws],"lamp.mp4")`. The program finds out by itself which way each one comes out.

## Surfaces, light and ground

These hold for every picture and video after them.

The quickest way is a ready look: `ready_look("Neon")` sets the light, the ground and the lens in one go. The names are those on the **Picture** page, under **Ready looks**. `turn=20` turns its lamps around the part. The few looks with a surface, such as `"Catalogue"`, leave alone what has a `look` of its own, and steel screws and shafts. Or say each thing yourself:

```python
look(housing,"black anodised")
look(knob,"glossy plastic","red")
light("studio")
ground("dark")
lens(85)
```

- **Surfaces:** raw, blasted, brushed or polished aluminium; black, blue, orange or natural anodised; steel, blackened steel, zinc-plated steel, cast iron; brass, copper, bronze, titanium, gold, chrome; rubber, glass, frosted glass, oak, walnut, carbon fibre; matte, glossy, printed or clear plastic, glossy paint, powder coat, leather, fabric. Plastic, paint, leather and fabric take a colour: white, grey, black, red, orange, yellow, green or blue.
- If no `look` names it, a body is blasted aluminium, and what is called a screw, bolt, nut, washer, pin, bearing, spring or shaft is steel.
- **Logos:** `label(housing,"logo.png","top",wide=30)` puts a picture on a body. The file lies in the folder of the script, and in the window in the folder of the project. The sides are top, bottom, front, back, left and right; without `at=[x,y,z]` it stands in the middle. `turn=` turns it, `finish="glossy"` or `"foil"` makes it shine.
- **Music:** `music("song.mp3",loud=60)` puts your own MP3, WAV or M4A under the film. It lies in the same folder, and it fades out at the end.
- **Light:** `"studio"`, `"box"`, `"window"`, `"evening"`, or lamps of your own: `"one lamp"`, `"three lamps"`, `"edges"`, `"above"`. `power=` is the brightness in percent.
- **Lamps:** `light("own",turn=-140,up=48)` puts one lamp, and each `lamp(30,25,power=80)` after it adds another: how far around the part, how high, both in degrees, and how strong against the first. `wide=` makes the shadows softer, `tall=5` makes the lamp a strip, `warm=3400` is warm light, `color="magenta"` a coloured one. `fill=` in `light` is the light from everywhere.
- **Ground:** `"white"`, `"grey"`, `"dark"`, `"none"`, or a colour such as `"sand"`, `"teal"` or `"#c25a30"`. `shine=60` lets it mirror the part, from 0 to 100.
- **Lens:** `lens(mm)`. With `deep=` only so many mm around the middle are sharp.

## Pictures

```python
picture([housing,lid],"lamp.png",view="low")
```

Views have names: `"corner"`, `"low"`, `"high"`, `"front"`, `"back"`, `"left"`, `"right"`, `"top"` and `"near"`. Or say it in degrees: `view=[-58,24]` is turned and tilted, and a third number brings it nearer, so `2` is twice as near. Three more numbers say which point is in the middle.

## Your own scenes

`scene` begins a scene, and `film` takes all scenes before it.

```python
scene(3,view="near",to=[-40,20,2],start="fade")
scene(4,view="corner",apart=[0,1],title="Ten parts",say="Sealed and screwed")
scene(3,to="low",apart=0)
animate(lid,deg=90,start=1,end=2)
film([housing,lid,screws],"lamp.mp4")
```

| In `scene(...)` | |
|---|---|
| the first number | how many seconds it takes, 3 if nothing is said |
| `view=`, `to=` | where the camera begins and ends. Without `view` it goes on from where the last scene ended |
| `title=`, `say=` | words at the lower left |
| `apart=` | how far the bodies are apart at the end, 0 to 1, or `[beginning,end]` |
| `turn=360` | the part turns, in degrees |
| `start=` | `"cut"`, `"mix"`, `"fade"` or `"on"` |
| `blur=` | how soft it gets behind, 0 to 1, or `[beginning,end]` |
| `even=True` | the camera moves evenly instead of starting gently |
| `come=` | how the words come: `"fade"`, `"words"`, `"type"`, `"slide"` or `"grow"` |
| `place=` | where they stand: `"below"`, `"middle"`, `"above"` or `"subtitle"` |

`animate(body,...)` belongs to the scene before it. `x=`, `y=` and `z=` move by so many mm, `deg=` turns around `axis=` through `at=`, and
`start=` and `end=` are seconds of that scene. The body stays there afterwards. `hide(body)` leaves something out of that scene.

## Your own clips and a voice

```python
scene(3,view="near",title="The hinge",come="type")
voice("hello.wav")
clip("workshop.mp4",at=2,long=5,loud=40,start="mix")
clip("logo.png",long=3,whole=True)
film([housing,lid],"lamp.mp4")
```

`clip` is a scene too: a film or a picture of yours instead of the part. `voice` is spoken in the scene before it. If that scene has no length of its own, it gets as long as the voice. The files lie in the folder of the script.

| In `clip(...)` | |
|---|---|
| `at=` | where in the film it begins, in seconds |
| `long=` | how many seconds it shows. Without it, to its end; a picture 4 seconds |
| `speed=` | `2` is twice as fast. Its sound is heard only at `1` |
| `whole=True` | all of it is seen, with a border if it must be |
| `near=` | how near it is, or `[beginning,end]`, such as `[1,1.15]` |
| `loud=` | its sound, in percent |
| `title=`, `say=`, `come=`, `place=`, `start=` | as in `scene` |

`voice("hello.wav",start=0.5,loud=100)` begins half a second into the scene.

## Joints that move

A script can say how its bodies are held, and move them the way the real thing will.

```python
base=box(70,70,10).at(z=-10)-cylinder(5,30).at(z=-20)
pin=cylinder(4.9,24).at(z=-9)
arm=box(90,18,8).at(x=35,z=2)-cylinder(5,20).at(z=-3)
hinge=join([arm,pin],base,"turns",min=-90,max=90)
scene(2,view="corner")
animate(hinge,to=60)
film([base,pin,arm],"arm.mp4")
```

`join(what moves, what stays, kind)` moves nothing by itself: the bodies already stand where they belong, and that is 0. Several bodies in a list are held together.

| Kind | |
|---|---|
| `"fixed"` | nothing moves; this one if nothing is said |
| `"turns"` | a hinge or a wheel, in degrees |
| `"slides"` | a drawer, in mm |
| `"turns and slides"` | a rod in a hole: `[mm,degrees]` |
| `"flat"` | on a face: `[x,y,degrees]` |
| `"ball"` | every way about a point: `[tilt about x,tilt about y,twist]` |
| `"screw"` | turning drives it along, with `pitch=` in mm for each turn |
| `"slot"` | a pin in a long hole: `[mm,degrees]` |

- Where it turns is found by itself, where a round face sits in a hole. Otherwise say it: `at=[x,y,z]` and `axis=Z`.
- `min=` and `max=` are its two ends.
- `drive(hinge,30)` puts it somewhere else for every picture and video after it.
- `animate(hinge,to=60,start=0,end=1)` moves it in a scene. It stays there afterwards.
- `couple(sun,planet,-0.5)` lets the second joint follow the first: here half as far, the other way round.
- `couple(sun,planet)` without a number reads it off the bodies: it counts teeth, measures wheels and follows the outline of a cam. Say which one you mean with `"gears"`, `"belt"`, `"rack"` or `"cam"`, such as `couple(small,large,"belt")`. Both start as they were built, so draw gears with their teeth in the gaps.
- `hold(base)` says what never moves. Without it, it is what stays in the first joint.
- A video with `style=`, or without scenes, shows by itself how the joints move between their two ends.

`clearance(hinge,to=90)` goes the whole way and lists what comes nearest, and what runs into what. With `gap=0.5` the script stops with a mistake when anything comes nearer than half a millimetre. `what=[...]` says which bodies to look at.

`cable(plug,[20,-10,12.6],socket,[-15,5,27],kind="bundle",wires=3)` leads a cable from a place on one body to a place on another. It says how long it has to be so that every joint can go to both its ends, and the script stops with a mistake if the cable is too short, caught or bent too sharply on the way.

| In `cable(...)` | |
|---|---|
| `kind=` | `"cable"`, `"bundle"`, `"hose"` or `"pipe"` |
| `d=`, `wires=`, `wall=` | how thick it is, how many wires are in it, the wall of a hose or pipe |
| `out=Z`, `back=Z` | the way out of the plug at its beginning and at its end, if it is not straight out of the face there |
| `by=[[x,y,z],...]` | places on the way that hold it. They stay with the first body |
| `bend=`, `gap=` | the smallest radius, and the air to everything else |
| `long=` | a length that you have already |
| `what=[...]` | more bodies that are in its way. All that joints hold are looked at anyway |

It is not in the pictures and videos of the script. It is in the project that `assembly` writes, and in the pictures and videos you make there.

`stackup(motor,[0,0,35],lid,[0,0,40],min=0.2,max=6)` watches a gap in the project of `assembly`: does it still fit when every part is a bit off? Each face is told by a place in its middle. `cad-app stack arm.cad` gives the answer, and the window shows it under [Tolerance stack-up](assemblies.md#does-it-still-fit-when-every-part-is-a-bit-off). `out=3` lets 3 of 1,000 be off.

`assembly([base,pin,arm],"arm.cad")` writes a project. Open it in Falkonda to drag its parts, change joints and see the parts list, see [Put parts together](assemblies.md).

`robot([base,pin,arm],"arm.urdf")` makes a folder that ROS and Isaac Sim take, with `.sdf` one for Gazebo, and with `.xml` one for MuJoCo. What everything looks like it is made of says how heavy it is. `free=True` is for what walks, drives or falls. More: [Robots for simulators](robots.md).

## Size and quality

`film` and `picture` take `size="screen"`, `"phone"`, `"square"`, `"a4"` or `[width,height]`, and `quality="draft"`, `"good"` or `"best"`.

<!-- web -->
A complete example is [lamp.kern](../examples/lamp.kern).
<!-- window -->
