# Bluetooth on a running board

Goal: a program that uses Bluetooth LE works on the simulated board, and a phone beside it shows what an app on a real one would: it finds the board, joins it, reads, writes and is told what changes. No setup. Wi-Fi has its own note, [wifi](wifi.md).

## State
- ESP32-C6: a program that shows itself, is joined, and offers services. Arduino programs run as they are (`BLE.h` of its core 4.0.0, which uses NimBLE).
- Beside each chip that uses Bluetooth lies one phone (`Live::phones`, `Live::tap`). It never does anything by itself but look around, so a program that waits for a phone waits.
- Command: `ecad live BOARD phone listen Temperature phone write Lamp=on`. The steps join the board first, and wait for its answer. Window: "Phone (Bluetooth)" in the list of the running board.
- Values are told in words where everybody knows their kind (temperature, humidity, pressure, battery, heart rate), else as text, else as bytes with the number that they make.

## Where it is
- `crates/mcu/src/esp/parts/blue.rs`: the part of the chip that sends and hears by itself.
- `crates/mcu/src/central.rs`: the quick half of the phone: who speaks when, on which channel, what is said again, and the messages about the way to talk. It sits in the chip, as an answer has to come after 150 µs. So it goes back in time with the chip, and the board needs no look at the air in between.
- `crates/air/src/handset.rs`: the slow half: services, values, texts. Whole messages cross between the two (`Ask`, `Told`), once in 10 ms.

## The part of the ESP32-C6
Espressif doesn't describe it. This was found by watching what its library writes and expects; names are ours.

- **Plans.** The program puts plans of 72 bytes in memory, each with the place of the next. Bytes 0: next (20 bits). 4: link (20 bits), and from bit 20 what to do: 6 shows itself, 2 talks to who joined it, 7 looks for others. 8: when it begins, in microseconds of 0x600A_1924; the radio works 40 µs later. 12: when it ends. 21: megahertz above 2402. 28: how long it listens in 1/16 µs, times bits 16 on plus one. 36: moment of the first message heard. 40: what came of it; the hardware clears it at the start (the library stops with an assert if bit 13 still stands), bit 11 is "heard somebody", bit 30 "too late".
- **Links** of 120 bytes. 0: message to send. 8: buffer for the next that comes. 20: marks, bit 26 message not sent yet, bit 27 buffer still free. 24: moment of the last message. 36: beginning of the sum (24 bits), bit 24 own address was drawn. 48: access address.
- **Chains.** A place in a chain has its flags, the next one, and the buffer. In the buffer of a message to send, its head is at 16, its size at 17 and its content at 18. In one that came, 12 has how strong it was (highest byte), 16 its moment, 24 its channel, and 28 the message.
- The moment of a message is 44 µs after its beginning. If it is not, the library places the next talks wrong and loses the link after a while.
- The 6 bytes of the own address are counted in the size of what it shows, but aren't in memory: the hardware puts them there, from 0x600A_180C or, if drawn, 0x600A_1814.
- Registers: 0x600A_18FC first plan, 1028 begin, 102C stop, 1900 the plan at which it is, 1904 the next, 190C a lock, 130C events with 1308 to clear and 1304 to let through (bit 28: a plan is done), 1960 and 1964 where it sends and hears in the chains.

## How it is checked
- `parts/blue.rs`: plans made by hand; it shows itself, tells more when asked, is joined, both say something in one talk, and nothing comes on a wrong channel. Times are compared to the microsecond.
- `air/src/handset.rs`: the phone against a small board with services, also long values, refusals and lost links.
- Programs that aren't in the repository, as they hold libraries of others: Espressif's examples Server, MultiService, UART and HID_Keyboard for the Arduino core 4.0.0, and one with a temperature that tells and a lamp that is written. Links stay for minutes without a lost message, at about nine times real time on a whole board.

## Known gaps
- Pairing, and talk with secrets. The phone says that it can't, and the window says so. A keyboard shows itself and is joined, but a real phone would pair before it types.
- Programs that look for others and join them. They find nobody, and the list of what isn't simulated names it.
- The first standard only: 1 Mbit, no long or periodic showing, no sound over Bluetooth.
- All other chips: their radios are named as missing as soon as a program uses them.
- Everybody is near: -50 dBm always. Sending takes 190 mA (9 dBm by the data sheet), whatever strength a program sets.
