# Air and water

How hard does the wind push? How much pressure does a pipe eat? Does a fan keep the chip in its case cool? Falkonda works out how air or water
moves and shows it as lines on your part. You need no other program and no mesh.

**It is an estimate.** Each answer says how far off it may be. Where it matters, measure it.

**When?** Before you print a case for a board that gets warm, when you choose a fan, and when something stands in the wind or moves fast.

## Around it: how hard does the wind push?

![Lines of air around a part, coloured by their speed](images/air/wind.webp)

1. Open your part. With nothing picked, choose **Strength and heat** on the right, then **Air**.
2. Choose **Around it**. Type the **Speed**: 10 m/s is a fresh wind, and a bicycle is about as fast.
3. Say where it comes from, such as **From the left**.
4. Read the answer on the right. A rough one comes first, the fine one after it.

The same holds for a part that moves through still air: only the speed between the two counts.

## Through it: how much pressure does it eat?

![Water goes through a bent pipe](images/air/pipe.webp)

1. Choose **Through it**, and **Air** or **Water**.
2. Press **Way in** and click the inside of the hole it comes in through. Type how much.
3. Press **Way out** and click the hole it leaves through. There can be several.

All other holes have to be closed. If one is not, a red dot shows where it is open.

A corner out of two pipes is often open behind: a ball as wide as the pipe closes it.

## In a case: does the board stay cool?

![A fan pulls air through a case, and the chip says how warm it gets](images/air/case.webp)

1. Open the case of your board ([how to make one](case.md)).
2. In the card of the case, under **Air**, click a side for **Slits**, such as **Left**. They find their own room between plugs and screws.
3. Under **Opening for a fan** click the side the fan goes on. Is it too large, the card offers a size that fits.
4. Click **Does it stay cool?**, then **Add a fan**. It goes into its opening. Take a usual size from the list, or type both numbers from the data sheet of the fan.
5. Press **Warm part**, choose the part of the board that gets warm, and type how many watts.
6. Read how warm the part gets. Try it without a fan, too: with slits at the bottom and at the top, warm air often is enough.

## The colours

| Choose below the picture | To see |
| --- | --- |
| **Speed** | the lines the air goes along: blue is slow, red is fast |
| **Pressure** | where it presses on the part and where it sucks |
| **Warmth** | how warm the part gets, if something in it is warm |

Point at the part to read the number there. `X` cuts it open.

## Good to know

- Something warm in the wind, such as a cooler: choose **Around it** and add a heat source. **Kept at** tells how many watts it gives away at that temperature.
- **Blows out or in?** A fan that blows out pulls cool air through all slits. One that blows in hits what stands right behind it. Try both.
- **The way counts more than the fan.** Air takes the shortest way. Put the slits so that it has to pass the warm part.
- **Less drag:** round the front, and let the back get slimmer slowly.
- **How finely:** **Good** fits nearly always. **Best** is for thin walls and narrow slits.
- **Everything is saved with the part.** Change the part, and the answer changes with it.

## How far to trust it

- The sums are compared with published measurements, such as a ball and a cube in the wind, a pipe, a step, and a warm plate. Slow and smooth
  flows come out within a few percent.
- When it whirls, at the back of a block in strong wind for example, 15 % more or less is normal.
- Warmth in a case can be a fifth off: nobody knows exactly how much of its heat a chip gives to the board.
- **Not looked at:** sound, shock waves, bubbles, water with a surface, and things that move or bend in the flow. Above about 100 m/s in air it says no.
- It never says that something is safe. Measure a real one before people depend on it.

## Without the window

```
cad-app part.cad --test
```

This prints the answers as text, for everything that is saved in the file.
