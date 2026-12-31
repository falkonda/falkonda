# The first board of a beginner

Three boards made by hand in the real window (Xvfb), only by what the screen says. Draft: raw list of where one gets stuck, 2026-12-31.

- blink: part chooser has no button to take the part; only a click on the row, or Enter. Nothing says so
- start: on a 1440x900 screen under X11 the window is taller than the screen; the foot with its hints is cut off
- blink: while a part hangs at the pointer, the step card still says 'Place connector'; 'Click to place it' is small at the foot
- blink WRONG CLICK: the ring says 'here', but the resistor may not be put there
- blink: suggested wire C1-THRES runs across the wire of its own net instead of joining it
- blink: a ground put on a pin that points up lies on top of the part (C2, C3): unreadable
- blink WRONG VALUE: typed 330 into C1 and 10u into R3; nothing said a word, the step counted as done. The lamp would never blink
- blink WRONG CLICK: the main button of the step card jumps from x 710 to 967 between two steps, the second click hits nothing
- blink WRONG CLICK: 'Draw an edge' stood where the main button had been; the heap of parts then counted as placed and the course went on to routing
- blink: word 'via' in the list of layouts explained nowhere there
- blink: the course never offers to try the lamp before ordering, though Simulate can
- blink WORST: after 'You made it' the design has never been saved: the files on the disk are the empty ones; 'edited' in grey is the only sign
- esp: after placing the chip a second one hangs at the pointer (U2); next click on the page puts it down
- esp: 'Shift A draws them' is a message that goes away, only a key, no button
- esp WORST/STUCK: card 'Pin 1 (GND) of U1 is open - Connect the power': draws a connector out of view, GND of U1 stays open; pressed again it says 'Every supply is fed by something already'. No way on
- esp WRONG CLICK: 'Draw what a chip needs' with one chip on the page asks to select one first
- esp: 'usb c' finds only bare plugs, though the list Schematic promises 'a USB plug with all it needs'
- esp: the block '3.3 V supply' lands by itself, half under the left panel; one never clicked where
- esp: 'Nothing feeds VDD - Draw a connector', though a 3.3 V supply with an open VOUT lies beside it; nor is VBUS joined to VIN
- esp: opening a page shows the whole sheet; the parts on it are too small to read
- esp: a right wire from VOUT to VDD gets a red message, as if it were a mistake
- esp WORST: the sensor's 100nF goes to a net of its own 'U3_VDD' and 'Nothing feeds U3_VDD - Draw a connector' would give the sensor its own plug; 3.3 V is on the page
- esp: DS18B20 needs a pull-up at DQ, nobody says so
- esp WORST: 'Mark all 26 of U1' leaves the ESP32 with no way to get a program in (TXD0, RXD0, IO0); nobody ever says so
- esp WRONG CLICK: 'Draw a wire' zooms so far into the pin that the chip to wire it to is out of view, and does not begin the wire
- esp: a wire drawn to a pin marked as unused leaves the cross there; schematic counts as done
- esp WORST/STUCK: main button 'Place the parts' answers 'The board is still empty. Shift F8 makes it from the schematic' and nothing happens
- motor WORST: 'Connect the power' wires VINT of the DRV8833 (the output of its own regulator, wants only a capacitor) to a pin of the plug
- motor WORST: 'Mark all 13 of U1' marks the motor's own pins and all inputs as unused, and the page counts as done; nothing offers a plug for them
- motor: no word on the capacitor at VCP, on AISEN and BISEN (to ground) and on SLEEP (must be high)
- motor STUCK: 'Place the parts' again does nothing
- motor WORST: 'Your board is ready to make', though SLEEP is off and AISEN, BISEN are open: it can never turn a motor
