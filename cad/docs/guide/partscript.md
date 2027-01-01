# PartScript

Every part can be read and written as text. The steps and the text are the same thing: change one, and the other follows.

Click **`</>`** beside **Steps** to see the text, and again to return to the steps.

**When?** When typing is quicker than clicking: twenty holes in a row, a part that comes out of a formula, or one that you want to keep in Git.
You need not choose. Click a while, type a line, and click on.

## Your first lines

![Three typed lines make a drilled and rounded block](images/partscript/lines.webp)

1. Make a new project, and click `</>`.
2. Click the field at the bottom left, type this line and press `Enter`:

```
b=box(40,30,10)
```

3. A block appears. Type the next lines, each with `Enter`:

```
b.hole(3,at=[10,5])
b.fillet(1,top)
b.size
```

The second line drills a hole of 3 mm, the third rounds the edges at the top. The last one is a question: the answer, `[40, 30, 10]`,
stands beside it, and the part stays as it is.

While you type, Falkonda suggests what can follow. If a line is wrong, it says why, and nothing changes.

## Good to know

- Each number in the text is live: drag it left or right, or click it and type another.
- Click a line to see its step in the part.
- `Ctrl Z` takes back a line, like any step.
- Save the text with **Export**, **Backup or Git**. It can be read in ten years, and Git shows what changed.
- The size and place of what you draw in a sketch are in the text. The rules between its lines are only in the sketch.

## Pictures and videos

The same field makes them too. Type this line in a part with a body `b`:

```
film(style="launch")
```

The page **Picture** opens with a finished video of your part. More lines change it, such as `look(b,"black anodised")` or
`scene(3,view="low",title="New")`. All words are in [Videos from a script](videos-from-a-script.md).

## The whole language

[PartScript](https://github.com/falkonda/PartScript) is open and works without Falkonda too. Its
[language guide](https://github.com/falkonda/PartScript/blob/main/docs/LANGUAGE.md) lists everything it can say.
