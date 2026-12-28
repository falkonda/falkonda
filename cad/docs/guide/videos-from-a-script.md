# Pictures and videos from a script

One PartScript can make a part, its pictures and its video. Change a size, run it again, and all of them are new.

```sh
cad-app film lamp.kern          # makes every picture and video in the script
cad-app film lamp.kern --look   # first only small pictures of each scene, on one sheet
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

```python
look(housing,"black anodised")
look(knob,"glossy plastic","red")
light("studio")
ground("dark")
lens(85)
```

- **Surfaces:** raw, blasted, brushed or polished aluminium; black, blue, orange or natural anodised; steel, blackened steel, zinc-plated steel, cast iron; brass, copper, bronze, titanium, gold, chrome; rubber, glass, frosted glass, oak, walnut; matte, glossy, printed or clear plastic, glossy paint, powder coat. Plastic and paint take a colour: white, grey, black, red, orange, yellow, green or blue.
- If no `look` names it, a body is blasted aluminium, and what is called a screw, bolt, nut, washer, pin, bearing, spring or shaft is steel.
- **Light:** `"studio"`, `"box"`, `"window"`, `"evening"`, or `"own"` with `turn=`, `up=`, `wide=` and `warm=`. `power=` is its brightness in percent.
- **Ground:** `"white"`, `"grey"`, `"dark"` or `"none"`.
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

`animate(body,...)` belongs to the scene before it. `x=`, `y=` and `z=` move by so many mm, `deg=` turns around `axis=` through `at=`, and
`start=` and `end=` are seconds of that scene. The body stays there afterwards. `hide(body)` leaves something out of that scene.

## Size and quality

`film` and `picture` take `size="screen"`, `"phone"`, `"square"`, `"a4"` or `[width,height]`, and `quality="draft"`, `"good"` or `"best"`.

<!-- web -->
A complete example is [lamp.kern](../examples/lamp.kern).
<!-- window -->
