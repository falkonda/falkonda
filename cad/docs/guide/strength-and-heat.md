# Strength and heat

Does your part hold, how far does it bend, and how hot does it get? Falkonda works it out and shows it in colours on the part. You need
no other program and no mesh.

**It is an estimate.** It never replaces a test of the real part. Where people depend on a part, test it.

**When?** Before you print or order, and each time you make something thinner. Also the other way round: a part that holds ten times what it
has to can lose weight.

**How it is thought.** Three things decide: what holds the part, what pulls on it, and what it is made of. Take them from the real thing. A
shelf bracket is held by its screws, not by the whole wall behind it.

## Does it hold?

![The wall holds, a force pushes the shelf down, and the colours show where it hurts](images/strength/hold.webp)

1. Open your part. With nothing picked, choose **Strength and heat** on the right.
2. Press **Hold** at the top and click what holds the part, such as a screw hole. **Take all** adds the other holes of the same kind.
3. Press **Force** and click the face that is pulled or pushed. Type how much: 10 N is about the weight of 1 kg.
4. Drag the round knob on the arrow to turn the force.
5. Read the answer on the right. A first one comes at once, the fine one a few seconds later.
6. Press **Show the weakest spot**. That is where more material or a larger fillet helps most.

**Holds** means that it stands the load as many times over as you want. That number is **You want at least**, and 2 is a good start. Take more
for loads that hit or that come and go. **Does not hold** means that it bends for good or breaks, and **What helps** says what to do.

## How hot does it get?

![Five watts go in on one face](images/strength/heat.webp)

1. On the same page, choose **Heat**.
2. Press **Heat source** and click the face where the heat goes in: under a chip, a motor or a heater. Type how many watts.
3. Under **The air around it**, say how warm the air is, and whether it is **Still**, a **Draught** or a **Fan**.
4. Read on the right how warm it gets and how long that takes.

## Which hold is the right one?

| Hold | For |
| --- | --- |
| **Fixed** | screwed tight, welded, glued |
| **Slides** | a face that lies against something: it can slide along it, but not move into it or away |
| **Turns** | a pin or a shaft in a hole |

If it says **It can still move**, the part would drift away. Hold one more face.

## Good to know

- **The picture bends too much:** the bending is shown much larger than it is, so that you can see it. The real number is **Moves at most**. The colours are never made larger.
- **Point** at a place to read the stress or the warmth there. `X` cuts the part open.
- **Several loads:** one that comes at another time gets a **load case** of its own. All of them are worked out, and each shows how many times over it holds.
- **Pressure** is for air and water, **Twist** for a motor or a wrench. A part of many kilos needs **Its own weight**, too.
- **Warmth bends it, too** shows up once there is a heat source. A part that gets warm and cannot grow pushes hard on what holds it.
- **How finely:** **Good** fits nearly always. Use **Best** for thin walls and for the last look.
- **Several bodies:** those that touch count as glued together.
- **In an assembly:** open one of its parts. The page looks at one part at a time.
- **Everything is saved with the part.** Change the part, and the answer changes with it.

## How far to trust it

The page says it for each answer under **How far to trust it**. In short:

- **Bending** is the surest number, if you hold the part as it is held in reality. A wrong hold is the most common mistake.
- **Stress:** the program looks closer at the hardest place by itself and says how much that still changed.
- **Sharp inside corners:** they have no true highest stress. Such a corner is taken as rounded by 0.5 mm, and the page says so. A real fillet there is better.
- **Right beside a hold:** nothing counts there. Check the screws yourself.
- **Heat:** the warmth above the air can be a fifth more or less, because air is hard to foresee.
- **Printed parts:** they are weaker between their layers. Keep more in reserve.
- **Not looked at:** thin walls that buckle, loads that come and go many times, vibration, parts that slide on each other, and plastic that creeps.

The sums are compared with published answers, such as the test cases of NAFEMS, each time the program is changed.

## Without the window

```
cad-app part.cad --test
```

This prints the same answers as text, for all load cases and the heat saved in the file.
