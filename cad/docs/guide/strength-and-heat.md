# Strength and heat

Does your part hold, how far does it bend, does it swing, and how hot does it get? Falkonda works it out and shows it in colours, on one
part or on a whole assembly with its screws. You need no other program and no mesh.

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
6. Press **Show the weakest spot**. That is where more material or a larger fillet helps most. If another part covers it, that part steps aside; deep in a hole, the view cuts itself open. **Show everything again** brings it all back.

**Holds** means that it stands the load as many times over as you want. That number is **You want at least**, and 2 is a good start. Take more
for loads that hit or that come and go. **Does not hold** means that it bends for good or breaks, and **What helps** says what to do.

### A load that comes again and again

A part can break after a million small loads although it stands one large one. Under **How often it comes** choose **On and off** or **To and fro**, and
type how many times. The answer then says how often it lasts. The **Surface** counts, too: a crack starts sooner on a rough one.

### When a thin part gives way

Press on a ruler from its end, and it jumps out to the side long before it breaks. The page looks for that by itself and says at how many times the load it happens.
**Show how it buckles** shows where to. A stronger material does not help there, but a thicker or shorter part, a rib or one more hold does.

## A whole assembly

Open the assembly and choose **Strength and heat**, with nothing picked. Everything works as with one part, and the page finds these by itself:

- **Screws** from **Fasten**: they are tightened the way a workshop does it. The page says for each whether it is overloaded, whether its joint opens,
  and warns if it finds no thread or nut that holds it.
- **Where parts touch:** parts with a screw between them press on each other and rub. They can lift off and slide. If friction is not enough, the page says so.
- **Joints** that turn or slide stay free to do so. **Count the joints as locked** holds them still, as a motor or a brake does. Two holes on a turning joint without a pin get a steel one by themselves.
- Parts that touch without a screw count as one piece. If they only lie on each other, click them under **Where parts touch** and choose **Press and rub**.
  A pin that is larger than its hole is **Pressed in**: type by how much.

![A force pushes the upper of two plates, and their screws hold it by friction](images/strength/screws.webp)

Hidden parts and boards don't count. Materials belong to the parts: click one under **Material** to open its part, then **Back to the assembly**.

## Does it swing?

Everything has speeds at which it swings by itself. A motor that shakes it just that fast makes it rattle, until something breaks.

1. On the same page, choose **Vibration**.
2. Press **Hold** and click what holds it. Without a hold it hangs in the air.
3. Under **Shaken at** type how fast the motor turns: 3000 turns a minute are 50 Hz.
4. Read on the right whether that is far enough away. Click one of the speeds to see how the part moves.

![First the shelf hangs in the air, then it is held at its screws, and each time it shows how it swings](images/strength/swing.webp)

**With its load on it** counts what pulls or presses meanwhile. What is pulled swings faster, like a string.

## How hot does it get?

![Five watts go in on one face](images/strength/heat.webp)

1. On the same page, choose **Heat**.
2. Press **Heat source** and click the face where the heat goes in: under a chip, a motor or a heater. Type how many watts.
3. Under **The air around it**, say how warm the air is, and whether it is **Still**, a **Draught** or a **Fan**.
4. Read on the right how warm it gets and how long that takes.

Where the air comes from, what a fan does in a case, and how hard the wind pushes: [Air and water](air-and-water.md).

## Make it lighter

![Three lighter shapes, one after the other](images/strength/lighter.webp)

If it holds many times over, the part is heavier than it has to be. Falkonda finds what carries nothing and cuts it away.

1. Ask **Does it hold?** as above, so that the page knows what holds the part and what pulls on it.
2. Press **Make lighter** at the top, or `L`.
3. Look at **What stays**. The round holes, and every face that is held or pushed, stay by themselves. Pick other faces that have to stay, or switch on **The outside edge**.
4. Press **Find lighter shapes** and wait. It takes one to six minutes. You can stop it at any time.
5. Click the answers one after the other. Each says what it weighs, how many times over it holds and how far it moves.
6. Press **Keep this one**.

- **You get a real part, not a mesh.** What was cut away stands among the steps as **Lighter, outline** and **Lighter, cut**. Open the outline and change it like any other sketch.
- **Each answer is checked.** The page tests it itself, in the same way as every other part, also for thin bars that buckle and for loads that come again and again. None is shown that holds less than you want.
- **Choose the bars myself:** the thinnest bar and the inside corners should fit your tool. A milling cutter of 6 mm needs rounds of at least 3 mm.
- **It cuts straight.** It goes through flat walls, as a mill, a laser or a water jet does. **How it is made** says whether from one side of each wall or from all sides. A part without a flat wall gets no answer.
- **It has to hold as it is.** If it does not, make it thicker first.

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
- **Several bodies:** in one part they count as one piece where they touch. **Where parts touch** changes that.
- **It takes long:** parts that press on each other need their time, because the program has to find out where they touch. **Quick** gives a first look.
- **Saving:** everything is kept with the part or the assembly. Change it, and the answer changes with it.

## How far to trust it

The page says it for each answer under **How far to trust it**. In short:

- **Bending** is the surest number, if you hold the part as it is held in reality. A wrong hold is the most common mistake.
- **Stress:** the program looks closer at the hardest place by itself and says how much that still changed.
- **Sharp inside corners:** they have no true highest stress. Such a corner is taken as rounded by 0.5 mm, and the page says so. A real fillet there is better.
- **Right beside a hold:** nothing counts there, even if the colours show more. The label then reads "Highest that counts". A screw counts only if it is a part of the assembly.
- **Screws:** what a wrench gives varies by a quarter up or down, even if you are careful. Friction is a guess, too. Thread and washer are not drawn into the sum.
- **More than 10 times stronger:** where parts press on each other, the page promises no more than that. Under a much larger load they would touch elsewhere, and nobody can say so from a small one.
- **How often it lasts:** the number of times can be wrong by a factor of ten. That is so in every textbook, as two equal parts never last equally long. Weld seams are weaker than the page thinks.
- **Buckling:** a real part is never quite straight and gives way sooner than the sum says. That is why the page wants at least 3 times.
- **Vibration** says how fast it swings, not how far. How far depends on how much the part dampens, which nobody knows before a test.
- **Heat:** the warmth above the air can be a fifth more or less, because air is hard to foresee.
- **Printed parts:** they are weaker between their layers. Keep more in reserve.
- **Not looked at:** knocks and falls, parts that move far, material that has begun to bend for good, plastic that creeps, wear, and rust.

### Compared with published answers

These sums run again each time the program is changed.

| What | From | Off by |
| --- | --- | --- |
| Thick plate under pressure | NAFEMS LE10 | 1.8 % |
| Cylinder and ball that get warm | NAFEMS LE11 | 0.5 % |
| Warmth in a plate that air cools | NAFEMS T4 | 0.3 % |
| Hollow ball under pressure, the stress looked at closer | Lamé | 0.5 % |
| Strip with a hole, pulled | Howland | 2.4 % |
| Stepped shaft with a round, pulled | Peterson | 4.2 % |
| Six ways a tapered plate swings | NAFEMS FV32 | 0.04 % |
| Seven ways a thick plate swings | NAFEMS FV52 | 0.01 to 3.6 % |
| Column that buckles | Euler | 0.3 % |
| Plate pressed from two sides that buckles | Timoshenko | 0.02 % |
| Tall thin strip that tips over sideways | Timoshenko and Gere | 2.8 % |
| Ball on a plate, the highest pressure | Hertz | 1.5 % |
| Roller on a plate, the highest pressure | Hertz | 0.03 % |
| Ring pressed onto a ring | Lamé | 0.4 % |
| How far two plates give under a tightened screw | Wileman | 0.4 % |
| How often a stepped shaft lasts | Shigley, example 6-9 | 2.4 % |

Where two round things touch, the touching strip comes out up to 9 % too narrow, because it is smaller than what the program looks at. The pressure in it is right within 2 %.

When something pulls two screwed plates apart, a small share of the pull goes into the screw: here 17 %, in the book 15 %. The book lets the pull arrive in a single point, which no real part does.

## Without the window

```
cad-app part.cad --test
```

This prints the same answers as text, for all load cases, the vibration and the heat saved in the file. It works with assemblies, too.

```
cad-app part.cad --lighter new.cad
```

This looks for the lightest part that holds, prints all it found, and saves the lightest as a new file.
