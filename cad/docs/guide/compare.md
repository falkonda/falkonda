# Compare two versions

See what has changed since yesterday, what a supplier did to the STEP file you sent, or what a colleague did while you worked on the same
part. What is gone is red, what is new is green. Single changes can be brought back, and the work of two people can be put together.

## See what has changed

![The older version in red, the newer one in green, and every change as a line on the right](images/compare.png)

Open the newer part and click **Compare versions** in the menu **File**, or at the right under **Go on with**. In the bar at the top the button
is called **Compare**.

The page begins with the last version the program kept. Click its name to take another one:

- **Another file** is for what somebody sent you: a project, STEP, Fusion 360 or SolidWorks. You can also drop the file onto the page.
- Below it are the earlier versions that were kept, and the commits if the file lies in git.

Which of the two is the older one shows on the left. **Swap the two** turns them around.

On the right stand size, weight and volume before and after, then every change: parts, places in the shape, parameters, steps, components,
joints, patterns, sizes and variants, loads, bend tables, flat patterns, gears and notes. Click a line: the view turns to the place, and only what belongs to it keeps its colour. Or click a coloured face, and its line is found.

| Key | |
| --- | --- |
| `W` | the next difference |
| `B` | only the version before |
| `A` | only the version after |
| `Space` | goes to and fro between them |
| `Esc` | shows both, then all of them, then closes the page |

Blue is what changed without becoming another shape, such as the material. Colours, names of steps and their order are left out at first:
**Also how it looks** lists them, too.

## A file that came back from a supplier

A STEP file holds only the shape, no steps and no parameters. So the shapes are compared: every bore, face or pocket that is gone, new, moved or
of another size. How another program cuts a surface into faces makes no difference, so a part that was only saved again shows **No difference**.

If the whole part was moved or turned, the list says so once, and both are laid over each other for the rest.

Such changes cannot be taken over with a click. Make them in your own part, and compare again until nothing is left.

## Bring one change back

1. Click the change in the list.
2. Click **Bring this back**, or press `Enter`. If the other version is the newer one, the button says **Take this over**.

Only this one thing changes, all your other work stays. What it cannot do without comes along, and the line at the bottom tells you.
`Ctrl Z` takes it back.

## Put the work of two people together

1. Open your own file and compare it with theirs: **Another file**.
2. Click **Put both together**.

Everything that only they changed comes into your file. What only you changed stays. Where you both changed the same thing, yours stays at first,
and the list shows both: click **Take theirs** or **Keep yours**.

For this the program has to know what you both began with. It finds that by itself among the earlier versions and in git. If it finds none, it
says so, and you can choose the file you both started from.

Look through the result once: nobody has seen both changes together before, and two good changes can still be in each other's way.

## With git

Once in the folder of your project:

```sh
cad-app merge --git
```

From then on `git merge` and `git pull` put changes to the same part together by themselves. Where both changed the same, yours stays, and git
stops and lists it, as it does with text.

## With commands

```sh
cad-app diff old.cad new.cad          # what differs, as text
cad-app diff part.cad                 # since the last commit, or the last version that was kept
cad-app diff part.cad --git v1.2      # since a commit, a tag or a branch
cad-app diff part.cad back.step       # with a shape that came back
cad-app diff old.cad new.cad --json   # for other programs
cad-app merge before.cad mine.cad theirs.cad -o both.cad
```

## How far to trust it

Two surfaces count as the same when they lie within two millionths of the size of the part: 0.2 µm on 100 mm. Smaller differences are not told. If two shapes are
completely different, the list becomes long and says little: then look at **Before** and **After** one after the other.
