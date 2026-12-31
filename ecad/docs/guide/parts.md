# Find and buy parts

A part in Falkonda is three things: a symbol for the schematic, a footprint for the board, and a body in 3D. You search for it once and get all
three. This page shows how to find one, how to get one that is missing, and how to buy them all.

![What the parts of a board cost, and who has them](../pictures/parts-to-buy.webp)

## Find a part

![A USB-C plug is found by its name and put on the page](../pictures/find-a-part.webp)

1. In the schematic press `A`.
2. Type a name (`BME280`), a value (`10k`), or what it does: "button", "usb c", "terminal block". A plain word shows the part first that most
   people take.
3. Click one, or press `Enter`, and click where it goes.

KiCad's whole library is built in: 22,946 symbols, 15,476 footprints and 7,255 3D models, and 2,986 parts of our own.

**Which size of resistor?** For your first boards take 0805: large enough for an iron and good eyes. 0603 is what most people solder by hand
with some practice. 0402 and smaller are for machines. `Shift P` changes the footprint of a part, and `Shift U` gives the usual one to all that
have none.

## A part that is missing

Try these in this order, the first is the quickest:

| You have | Do this |
| --- | --- |
| a file from a part site or from the maker | *Schematic → Import parts*, or drop it on the window. It takes libraries of KiCad, Altium, Eagle and EasyEDA too |
| only the order number | `ecad parts get TPS54331DR` opens the page with its data sheet in your browser. Save the PDF, and the part is made |
| the data sheet as a PDF | [Part from datasheet](own-parts.md#from-its-data-sheet) reads pins and size from it |
| only the part in your hand | [Draw it yourself](own-parts.md#draw-a-symbol), with a ruler |

**Always compare a new part with its data sheet before you order,** wherever it came from. Which pin is number 1, and how far apart are the pads?
A wrong footprint is the most common reason for a board that ends in the bin.

There is also a [public collection](https://github.com/falkonda/parts) that grows bit by bit. Falkonda looks once a day whether it has new parts,
and shows them in the same search as all others. A part is loaded when you take it and stays on your computer, so it also works without internet.
Nothing about you or your project is sent. As with every download, GitHub sees which file was asked for. *Preferences → Projects* switches it off.

## Buy the parts

*Make → Bill of materials (BOM)* lists every part with what it costs and who has it, for as many boards as you like.

### 1. Say exactly which one

A shop needs the number of the maker, such as `RC0603FR-0710KL`. "10k" is not enough.

1. Click *Fill in order numbers*. All plain resistors and capacitors get one.
2. For other parts, the buttons beside *Look at* search the shops. Copy the number into *Order number*.

All of them go into your schematic, so you do it only once.

### 2. Get the prices

Two ways, take the one you like:

- **Without an account in Falkonda:** *Save the list*, upload it at DigiKey, Mouser, LCSC or any other shop, and drop the file that you get
  there on the window.
- **With a key:** *Connect a shop*. Farnell (with Newark and element14) and TME answer with a free key of your own. Then *Ask the shops* is
  enough. Only order numbers are sent, and only when you press it. The key stays on your computer.

### 3. Order

1. Say how many boards you make, and how many of a part you have at home. Only the rest is bought.
2. Falkonda takes the cheapest offer that has enough in stock. Click another one to take that, or choose *All from* one shop to pay shipping
   once.
3. Save the list for the shop and upload it there.

Everything works without a network too, with the prices that came last. Prices change, and what fits on paper may be sold out: look at the cart
before you pay.

**Tip:** do this before you route the board, not after. If a chip is sold out for half a year, you want to know it now.

## Another part in its place

Sold out, or too dear?

1. Select the part and press *Other parts that fit*, or choose *What else fits* beside it in the bill of materials.
2. Falkonda looks for parts with the same pins, the same size and the same function, the best first. What is worse stands there in yellow:
   `800 mA instead of 1 A`.
3. *Take* puts one into your schematic. `Ctrl Z` brings the old one back.

Falkonda compares what the library says. It can't see everything, so it also names what to compare in the data sheets before you order.

## As a command

```sh
ecad parts find BME280                                          # search
ecad parts get TPS54331DR                                       # from an order number
ecad parts add FILE.zip                                         # from a part site
ecad parts buy board.kicad_sch --boards 5 --fill --list order.csv
ecad parts buy board.kicad_sch --boards 5 --prices from-the-shop.xlsx
ecad parts instead AMS1117-3.3                                  # what fits in its place
ecad parts instead board.kicad_sch U1 --take NCP1117-3.3_SOT223
```
