# How exactly a board measures
short: Every part between a sensor and the number in your program is off by a little. Mostly one of them makes nearly all of the error.

```figure 320x110
line copper 3 30,40 290,40
box part 30,30 40,20 3
box part 130,30 40,20 3
box part 240,30 50,20 3
text center quiet 50,70 sensor
text center quiet 150,70 divider
text center quiet 265,70 converter
text center warning 50,92 ±1 %
text center warning 150,92 ±1 %
text center warning 265,92 ±3 %
```

A converter turns a voltage into a number by comparing it with another one, its reference. If that is off by 2 %, every number is off by 2 %, no matter how many steps the converter has. In many boards the reference is simply the supply, and a usual regulator is only good to 2 %.

Resistors of 1 % in a divider add their part, and they move with warmth and age. An amplifier sees a small voltage where there is none, its offset, which counts most when little voltages are made larger.

rule: Make the largest part of the error smaller first. A better part anywhere else changes next to nothing.

Some errors stay the same, so the program can take them away: measure at two known values once, and keep the two numbers. What warmth, age and noise do is left then.

The mean of several samples makes noise smaller, sixteen of them to a quarter. It does nothing about all the rest.

see: value, power, noise
