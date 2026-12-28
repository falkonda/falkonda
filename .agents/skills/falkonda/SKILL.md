---
name: falkonda
description: Use when somebody wants something made or changed with Falkonda, or wants a thing that needs both electronics and mechanics - a circuit board with a case that fits it, a printable enclosure for a KiCad board (.kicad_pcb), a 3D part from a script, realistic pictures or a product video of a part, or a file converted from STEP, Fusion 360 (.f3d) or SolidWorks (.sldprt). Everything works without a window, from the command line.
---

# Falkonda: boards, cases and parts

Falkonda is one program for circuit boards and for the 3D parts around them. You use it by commands. Pick the way:

| The person wants | Use |
| --- | --- |
| a schematic, a circuit board, factory files, a simulation | the command `ecad`. Read `ecad skill ecad` first |
| a case for a circuit board | [A case](#a-case-for-a-board) |
| a new 3D part | [A part from a script](#a-part-from-a-script) |
| a realistic picture or a video | [Pictures and videos](#pictures-and-videos) |
| anything else that the window can do | [The window by words](#the-window-by-words) |

A device is all of these: first the board, then its case, then the picture.

**Get it:** everything is in the one command `ecad`: `command -v ecad`. `ecad skill` prints this page as it fits the version that is
installed. If there is none, ask the person to install Falkonda from <https://github.com/falkonda/falkonda/releases/latest>, or, on Linux,
unpack `falkonda-linux.tar.xz` from there and start `"Install Falkonda" --install`, which needs no password. If it knows no
`ecad skill falkonda`, it is an older version, or only the program for circuit boards.

## Rules

- **Mains:** a printed case is no protection against 230 V or 110 V. Say so, and that somebody qualified has to check board and case.
- Look at every result yourself: `shot` writes a picture, then open it. Numbers miss what eyes see.
- Never call something tested, safe or fitting that nobody has built. Say what you guessed and what has to be measured.
- Work on a copy of a file that is the person's own, or ask before you write over it.
- Each run that opens a board and makes a case leaves a project in the person's list. To try things, give the program a place of its own:
  `export CAD_HOME=$(mktemp -d)`. Leave that out for the run that makes the final thing, if the person wants to go on with it in Falkonda.

## A case for a board

First look what Falkonda makes by itself and which words can be set:

```sh
ecad --size 1600x2000 --do "open board.kicad_pcb; click Make a case; wait 1500; shot case.png; words"
```

The card at the right lists it all: the openings with their plugs, the holes over lights, printed buttons, walls, room, screws, and what was
looked at. Then make it, with the numbers that the person wants:

```sh
ecad --size 1600x2000 --do "open board.kicad_pcb; click Make a case; wait 1500; set Walls = 2.5; set Floor = 2.5; set Lid = 2.5; shot case.png; words; click OK; write case.3mf; write case.step"
```

- A `.3mf` holds case, lid and buttons side by side the way they print best. `.stl` is for old slicers, `.step` for other CAD programs.
- "Walls of 3 mm" may mean the floor and the lid too. They are numbers of their own: say what you did.
- A plug whose cable stays inside needs no opening: `beside USB-C J1`, with its name from the card. It clicks the switch on that line, and
  the line below says what it is now. Lights and buttons go the same way.
- A certain size outside: `click Give it another size; set Width = 80`. If the board has to become larger for that, the card says so, and
  `click Change the board; wait 500; key Ctrl S` changes the board file itself. Ask before that. Its tracks may have to be laid again.
- Close the lid for a picture of how it looks shut: `click Close the lid; wait 1500; shot shut.png`.
- Heights of parts without a 3D model are guesses. Name the tallest part (the card does) and let the person measure it and the plugs.
- Give the person the list of screws from **To buy** in the card.

## A part from a script

Write a PartScript and run it. It writes what it asks for with `export`:

```kern
# Wall holder for a pipe of 32 mm
pipe=32.6
wall=4
b=rect(pipe+2*wall+30,14,r=3).extrude(5)
b+=box(pipe+2*wall,14,pipe/2+wall).at(z=0)
b-=cylinder(d=pipe,h=20,axis=X,center=True).rotate(Z,90).at(z=pipe/2+wall)
b.hole(4.5,at=[[-27,0],[27,0]])
b
export(b,"holder.step")
export(b,"holder.3mf")
export(b,"holder.png")
```

```sh
ecad run holder.kern --out made
```

A mistake is named with its line and how to repair it. The `.png` of `export` shows the part from four sides within a second. The whole
language: <https://github.com/falkonda/PartScript/blob/main/docs/LANGUAGE-LLM.md>. Read it before your first script. If the command `kern` is
there, its skill `partscript` says more, and `kern run` does the same.

## Pictures and videos

In the same script, after the part:

```kern
look(b,"black anodised")
light("studio")
picture(b,"holder-real.png",view="corner",size=[960,720],quality="draft")
film(b,"holder.mp4",style="turntable",quality="draft")
```

```sh
ecad film holder.kern --look       # small pictures of each scene on one sheet: look at it first
ecad film holder.kern --out made
```

Without a graphics card a picture takes about a minute and a video many: begin with `"draft"` and a small size, then make the good one.
All words for surfaces, light, scenes and joints: <https://github.com/falkonda/falkonda/blob/main/cad/docs/guide/videos-from-a-script.md>.

## The window by words

`ecad --do "..."` uses the whole program as a person does, without showing a window. The commands are parted by `;`, each waits until the
one before is finished, and the first that does not work ends it with its reason. So everything in the user guide works here:
<https://github.com/falkonda/falkonda/tree/main/docs/guide>.

- `words` prints all that can be read, each with x, y, width and height. `click WORDS` needs exactly these words, `WORDS#1` is the second
  place that says it. `beside WORDS` clicks the switch on the same line,
  `set WORDS = VALUE` fills the field there. Whatever has no words is clicked by its place: `click 1555 494`.
- `key Ctrl K; type NAME; key Enter` finds and does anything by its name, such as `mirror` or `section`.
- What is outside of the picture cannot be clicked. A higher `--size` shows the whole card.
- Another file: `ecad --do "open part.f3d; write part.step"`. `say` prints what the program told about it.
- A new part that the person can go on with step by step in Falkonda:

```sh
ecad --do "click New project; type Holder; key Enter; key Ctrl K; type script; key Enter; wait 300; click Type a line, like b=box(40,30,10); type b=box(60,40,5); key Enter; type b.fillet(5,Z); key Enter; type b.hole(4.5,at=grid(2,2,40,20)); key Enter; words; shot holder.png"
```

  Each line becomes a step with numbers that the person can change. Loops, `def` and `if` do not work there.

## Hand over

The files, a picture, the size outside, the numbers you chose, what Falkonda itself found (`Looked at` or **Checks**), the screws to buy, and
what the person has to measure or try before they order or print.
