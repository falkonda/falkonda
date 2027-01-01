# Show it to somebody

One file that opens in any browser, on a computer or a phone. Whoever gets it needs no program, no account and no network.

![A machine in a browser, cut open](images/showing.png)

## Make the file

1. Open a part or an assembly.
2. Click **Show it to somebody** on the right, or **Export** and **Somebody without this program**.
3. Look at what goes in, then press **Save file**. Send it by mail, or put it on a website.

An assembly of 500 parts takes 1 to 2 MB, no more than a photo.

## What goes in

Only what you see now. A part that is hidden is not in the file at all, not even its name.

| | |
| --- | --- |
| **Exact** | Everything can be measured. Whoever gets the file can read the exact shape and rebuild it |
| **Rounded** | Only to look at. The sheet says how far the shape is off. There is no measuring, and no exact size is in the file |
| **Names and materials** | Switch it off, and the parts are called Part 1, Part 2 |
| **Notes** | What you pinned to the design, see below |

Circuit boards show as they really look if the shape is **Exact**, with their copper and every component. **Rounded** makes plain boxes of them.

Rounded is no lock: who sees a shape can build something like it. For a secret part, hide it.

The file is yours: send it, sell it, or put it on a website as you like. The licence of Falkonda asks nothing of you for it.

## What one can do with it

- **Turn** it by dragging, move it with the right button or two fingers, and zoom with the wheel or two fingers.
- **Cut open** from the side, the front or the top.
- **Measure**: click two places. Shown are the distance, the angle and the way along X, Y and Z.
- **Pull apart**, to see how it goes together.
- **Move**: pull a part, or go through the positions you kept.
- **Parts**: search, hide, or look at one alone. Click a part for its material and mass.
- **Notes**: click a number to go there.

The arrow keys, `+`, `-`, `F` and `Esc` work too.

## Pin notes to a place

1. Click **Notes** in the bar at the top. In a small window it is under **More**.
2. Click a place on the model, type, and press `Enter`.
3. Click a number to see its note. Empty the line or click the bin, and the note is gone.

A note goes along with its part when it moves. If the face below it moves a little, the note lies on it again. Notes are saved in your project.

## When it does not open

- Some mail programs only show a preview. Save the file first, then open it with a browser.
- If a phone shows only a still picture, that is its preview of files. Open it with the browser, or from a website. An iPhone was not tried yet.
- The browser has to be from 2023 or newer.

## From a script

```
cad-app page product.cad --html product.html
```

`--rounded`, `--no-names`, `--no-notes` and `--of NAME` choose what goes in.
