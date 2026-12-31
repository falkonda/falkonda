# Solder it by hand

The boards are here, and fifty tiny parts lie in bags. Which one goes where, and which way round? Falkonda makes a page for your browser that lies open
beside the soldering iron.

*This page comes with the next version.*

![A line is clicked, and all its places light up on the board](../pictures/soldering-page.webp)

## Make the page

1. Open the board, click **Make** at the top and then **Interactive BOM**.
2. The file `NAME soldering.html` lies beside your board and opens in your browser. It needs no network, so you can also send it to somebody.

## Solder with it

1. Click a line, such as *14 × 100 nF*. All its places light up.
2. Put these parts on, then tick the first box: placed.
3. Solder them, and tick the second box. *Done, next* ticks the line and goes to the next one.

**One value at a time:** that is the whole trick. Open one bag, put all of its parts on, close it. So no two bags get mixed up.

**The order is made for you:** first what needs hot air, because its pads lie below it. Then fine legs, then low parts, and at the end what goes through
the board. High parts would be in the way of your iron.

**Which way round?** Pin 1, or the cathode or plus of a part with two legs, is red and has its sign on it. Where the design doesn't name its pins, the page
says that it only goes by what is usual. Then look at the part and its data sheet.

## While you work

- *Do not fit* are places that stay empty. They are crossed out on the board. If the design has variants, choose yours at the top.
- *Find* takes a value, a name such as `R12`, or a net. A click on a pad shows everything that it is joined to. That helps when something doesn't work.
- **Several boards of the same kind:** the arrows at the top give each its own ticks.
- Your ticks stay in this browser. *Save a copy* makes a file with the ticks inside, for another computer.
- You changed the design? Make the page again: the ticks stay, and a part that has another value now says *Look again*.
- On a phone open the file in a browser. The preview of files on an iPhone does not run the page.

| In the page | What it does |
| --- | --- |
| arrow down, arrow up | the next line, the one before |
| P, S | placed, soldered |
| N | the next part that is open |
| F, R, 0 | front or back, turn the board, see all of it |
| / | find |

## When all is soldered

Don't plug it in yet. [The first switch-on](what-can-go-wrong.md#first-switch-on) tells you where to measure first.

## As a command

```sh
ecad build board.kicad_pcb

# for one variant only
ecad build board.kicad_pcb --variant NAME
```
