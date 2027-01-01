# Our numbers against real boards

State: one table holds what others measured on real boards and published, beside what we say of the same board. Every page that shows such a
number takes its sentence "usually … off, at worst …" from this table, so nothing has to be written twice.

| File | |
| --- | --- |
| `crates/bench/src/measured.tsv` | The table: 45 boards with the address of their files, each value with its source |
| `crates/bench/src/trust.rs` | Reads it. `usual(kind)`, and `says(kind)` for the command |
| `crates/app/src/sure.rs` | The same sentence in the window |
| `crates/compare/src/measured.rs` | Gets the boards, imports them, and works ours out anew |
| `crates/bench/src/asleep.rs`, `asleep.txt` | What a board takes asleep, before there is a program for it |

    ecad-compare --measured FOLDER [--only asleep,buck] [--write crates/bench/src/measured.tsv] [--note docs/notes/measured-boards.md]

`ECAD` names the command `ecad`, which reads the Eagle and Allegro files. Without `--write` it only prints. Lines with `by` are worked out by the test
or note that is named there. Build again after `--write`, as the table is in the program, and only then use `--note`. Whoever changes a
model of a chip, a regulator or the air should run it once: it takes half a minute.

The boards aren't in the repository. They belong to others; the links are all it needs.

## What is weak

- **Asleep.** Where nobody wrote a current down we guess 3 µA for a chip. XIAO ESP32S3 Plus and RA4M1 take four to five times what we say, and the files don't
  tell why: the data sheets of their chips give our number. So a time that a battery lasts can come out several times too long. The command and the page mark each guess.
- **Lamps with a chip inside.** SparkFun tells 65 mA for ten APA102 at full white and 3.3 V, and allows 40 mA for each on the same page. We say 610 mA. Both can't be true; we stay with the data sheet, as a supply
  has to bear it. At 3.3 V the blue and green ones surely get less than at 5 V, which we don't calculate.
- **Ripple at outputs** comes out at a quarter to a half of what was measured. An oscilloscope sees the spikes of each switching too, and we only have the slow part.
- **Warmth**: on small boards right within a fifth mostly. The two with the AP3429A come out twice as warm as their picture shows at small currents. Losses of that chip are a guess by its family.
- "Not fitted" that only the schematic says isn't known if the board doesn't say it as well (XIAO ESP32C6, R22 and R23: 200 µA more).

## What nobody published

Looked for and not found with files that one may use: how long supplies take to start, how steep edges are, how loud a buzzer is, how fast a motor turns, and how much voltage is lost in
copper. Those pages say that they were never compared. Left out: reports of Richtek, whose terms forbid programs to fetch anything; the 5 V board with the AP63357, which was measured under a heat
sink, and we have none; currents with the radio off, as our "awake" has it on.

## Mended by it

- Small radio boards had currents through turned diodes, closed jumpers that counted as open, and charger chips that fed backwards.
- A converter whose voltage nobody knew was fed 5 V from its own output plug, and its board came out at 1,000 °C.
- A plug called `CON_PICO` counted as the Pico that goes into it, and switched the regulator of the real one off.
- Chips with Wi-Fi counted less than they take just for listening (100 mA for the ESP32, 80 mA for the C family).
- A small servo that moves nothing took 250 mA, now 110 (FS90 by its data sheet; 70 measured). Coils of usual buzzers go by the names of their makers.
- Converters lose by their input voltage, and wires at the plug and the air around small boards cool them.

## All of it

<!-- from here on by `ecad-compare --measured` -->

| | How far off |
| --- | --- |
| Currents asleep | usually 30 % off, at worst 5.5 times (20 measured values, 16 boards) |
| Currents awake | usually 30 % off, at worst 9.4 times (14 measured values, 13 boards) |
| Warmth above the air | usually 10 % off, at worst 2.7 times (33 measured values, 5 boards) |
| Ripple at the input of converters | usually 60 % off, at worst 90 %, mostly too low (4 measured values, 4 boards) |
| Ripple at the output of converters | usually 3.4 times off, at worst 8.8 times, mostly too low (4 measured values, 4 boards) |
| The jump of a live cable | usually 5 % off, at worst 30 %, mostly too high (4 measured values, 1 board) |
| Times until supplies are up | never compared with a real board |
| Noise through the air | usually 2 dB off, at worst 9 dB (16 measured values, 1 board) |
| Noise on the supply cable | usually 5 dB off, at worst 24 dB (80 measured values, 4 boards) |
| Frequencies of antennas | usually 1 % off, at worst 3 % (5 measured values, 2 boards) |
| Coils drawn in copper | usually 1 % off, at worst 1 % (5 measured values, 1 board) |
| Losses of fast lines | usually 3 % off, at worst 6 % (7 measured values, 1 board) |
| Sparks that break a chip | usually 6 % off, at worst 8 % (2 measured values, 2 boards) |
| Currents of buzzers | usually 4 % off, at worst 4 % (1 measured value, 1 board) |
| Currents of motors | usually 40 % off, at worst 60 % (2 measured values, 1 board) |
| Voltage lost in the copper | never compared with a real board |

All values. How sure: *good* where the board and what it did are told, *fair* where something had to be taken for granted, *rough* where it was rounded or read off a picture.

**Currents asleep**

| Board | When | Measured | Ours | Off | How sure | Source |
| --- | --- | --- | --- | --- | --- | --- |
| [Seeed Studio XIAO ESP32C3 v1.3](https://files.seeedstudio.com/wiki/XIAO_WiFi/Resources/XIAO_ESP32C3_v1.3_KiCad_260116.zip) | net VBAT volts 3.8 | 44 uA | 31.1 | -29 % | good | [there](https://wiki.seeedstudio.com/XIAO_ESP32C3_Getting_Started/) |
| [Seeed Studio XIAO ESP32C6 v1.0](https://files.seeedstudio.com/wiki/SeeedStudio-XIAO-ESP32C6/XIAO_ESP32_C6_v1.0_SCH&PCB_260114.zip) | net VBAT volts 3.8 without R22,R23. R22 and R23 aren't fitted by the schematic, which the board doesn't say | 15 uA | 7.93 | -47 % | fair | [there](https://wiki.seeedstudio.com/xiao_esp32c6_getting_started/) |
| [Seeed Studio XIAO ESP32S3 v1.4](https://files.seeedstudio.com/wiki/SeeedStudio-XIAO-ESP32S3/new-res/202003751_XIAO%20ESP32S3_v1.4_SCH&PCB_260226.zip) | net VBAT volts 3.8 | 14 uA | 8.24 | -41 % | good | [there](https://wiki.seeedstudio.com/xiao_esp32s3_getting_started/) |
| [Seeed Studio XIAO ESP32S3 Plus v1.1](https://files.seeedstudio.com/wiki/SeeedStudio-XIAO-ESP32S3/res/XIAO_ESP32S3_Plus_V1.1_KiCad_260115.zip) | net VBAT volts 3.8 | 33.5 uA | 8.24 | 4.1 times too low | good | [there](https://wiki.seeedstudio.com/xiao_esp32s3_getting_started/) |
| [Seeed Studio XIAO MG24 v1.0](https://files.seeedstudio.com/wiki/XIAO_MG24/Getting_Start/XIAO_MG24_v1.0_KiCad_260114.zip) | net VBAT volts 3.8 | 1.95 uA | 2.84 | +46 % | good | [there](https://wiki.seeedstudio.com/xiao_mg24_getting_started/) |
| [Seeed Studio XIAO nRF52840 v1.1](https://files.seeedstudio.com/wiki/XIAO-BLE/Seeed-Studio-XIAO-nRF52840V1.1-KiCad-Project-260105.zip) | net VBAT volts 3.8. told as less than 5 uA | 5 uA | 4.56 | -9 % | rough | [there](https://wiki.seeedstudio.com/XIAO_BLE/) |
| [Seeed Studio XIAO nRF54LM20A v1.0](https://files.seeedstudio.com/wiki/XIAO_nRF54LM20A/getting_start/RES/XIAO_nRF54LM20A_V1.0_SCH&PCB_260508.zip) | net VBAT volts 3.8 | 4.76 uA | 6.34 | +33 % | good | [there](https://wiki.seeedstudio.com/xiao_nrf54lm20a_getting_started/) |
| [Seeed Studio XIAO RA4M1 v1.01](https://files.seeedstudio.com/wiki/XIAO-R4AM1/res/202003977_XIAO%20RA4M1%20v1.01_SCH&PCB_260114.zip) | net VBAT volts 3.7 | 42.6 uA | 7.7 | 5.5 times too low | good | [there](https://wiki.seeedstudio.com/getting_started_xiao_ra4m1/) |
| [SparkFun Thing Plus ESP32 WROOM (USB-C)](https://docs.sparkfun.com/SparkFun_Thing_Plus_ESP32_WROOM_C/board_files/eagle_files.zip) | net V_BATT volts 3.7 without D12. the lamps are cut off. The colour lamp was taken as still there | 845 uA | 1179 | +40 % | fair | [there](https://docs.sparkfun.com/SparkFun_Thing_Plus_ESP32_WROOM_C/hardware_overview/) |
| [SparkFun Thing Plus NORA-W306](https://docs.sparkfun.com/SparkFun_Thing_Plus_NORA-W306/assets/board_files/SparkFun_Thing_Plus_NORA_W306_v1_0.zip) | net V_BATT volts 3.7. with its lamps | 884 uA | 1467 | +66 % | good | [there](https://docs.sparkfun.com/SparkFun_Thing_Plus_NORA-W306/hardware_overview/) |
| [SparkFun Thing Plus NORA-W306](https://docs.sparkfun.com/SparkFun_Thing_Plus_NORA-W306/assets/board_files/SparkFun_Thing_Plus_NORA_W306_v1_0.zip) | net V_BATT volts 3.7 without D4,D5. lamps cut off | 115 uA | 127 | +10 % | good | [there](https://docs.sparkfun.com/SparkFun_Thing_Plus_NORA-W306/hardware_overview/) |
| [Raspberry Pi Pico R3](https://datasheets.raspberrypi.com/pico/RPi-Pico-R3-PUBLIC-20200119.zip) | net VBUS volts 5. DORMANT, table 3 | 800 uA | 626 | -22 % | good | [there](https://datasheets.raspberrypi.com/pico/pico-datasheet.pdf) |
| [SparkFun OpenPIR](https://cdn.sparkfun.com/assets/learn_tutorials/6/2/8/SparkFun-OpenPIR-NCS36000_1.zip) | volts 5. nothing moves | 80 uA | 169 | 2.1 times too high | good | [there](https://learn.sparkfun.com/tutorials/openpir-hookup-guide) |
| Adafruit ESP32-C6 Feather | by battery-life.md. light sleep, its program runs, `ecad battery` | 353 uA | 283 | -20 % | good | [there](https://learn.adafruit.com/adafruit-esp32-c6-feather/low-power-use) |
| Adafruit ESP32-C6 Feather | by battery-life.md. deep sleep, its program runs, `ecad battery` | 72 uA | 86 | +19 % | good | [there](https://learn.adafruit.com/adafruit-esp32-c6-feather/low-power-use) |
| Adafruit ESP32 Feather V2 | by battery-life.md. light sleep, its program runs, `ecad battery` | 1100 uA | 866 | -21 % | good | [there](https://learn.adafruit.com/adafruit-esp32-feather-v2/power-management) |
| Adafruit ESP32 Feather V2 | by battery-life.md. deep sleep, its program runs, `ecad battery` | 70 uA | 75.5 | +8 % | good | [there](https://learn.adafruit.com/adafruit-esp32-feather-v2/power-management) |
| Adafruit QT Py ESP32-C3 | by battery-life.md. light sleep, its program runs, `ecad battery` | 500 uA | 485 | -3 % | good | [there](https://learn.adafruit.com/adafruit-qt-py-esp32-c3-wifi-dev-board/low-power-usage) |
| Adafruit QT Py ESP32-C3 | by battery-life.md. deep sleep, its program runs, `ecad battery` | 290 uA | 360 | +24 % | good | [there](https://learn.adafruit.com/adafruit-qt-py-esp32-c3-wifi-dev-board/low-power-usage) |
| Atmel ATmega328P without a board | by battery-life.md. deep sleep with watchdog | 6.54 uA | 6.1 | -7 % | good | [there](https://www.gammon.com.au/power) |

**Currents awake**

| Board | When | Measured | Ours | Off | How sure | Source |
| --- | --- | --- | --- | --- | --- | --- |
| [Seeed Studio XIAO ESP32C3 v1.3](https://files.seeedstudio.com/wiki/XIAO_WiFi/Resources/XIAO_ESP32C3_v1.3_KiCad_260116.zip) | net VBAT volts 3.8. Wi-Fi in use | 75 mA | 79.6 | +6 % | good | [there](https://wiki.seeedstudio.com/XIAO_ESP32C3_Getting_Started/) |
| [Seeed Studio XIAO ESP32S3 v1.4](https://files.seeedstudio.com/wiki/SeeedStudio-XIAO-ESP32S3/new-res/202003751_XIAO%20ESP32S3_v1.4_SCH&PCB_260226.zip) | net VBAT volts 3.8. Wi-Fi in use | 100 mA | 93.6 | -6 % | good | [there](https://wiki.seeedstudio.com/xiao_esp32s3_getting_started/) |
| [SparkFun Thing Plus ESP32 WROOM (USB-C)](https://docs.sparkfun.com/SparkFun_Thing_Plus_ESP32_WROOM_C/board_files/eagle_files.zip) | net V_BATT volts 3.7. Wi-Fi in use, average | 140 mA | 111 | -21 % | good | [there](https://docs.sparkfun.com/SparkFun_Thing_Plus_ESP32_WROOM_C/hardware_overview/) |
| [SparkFun Thing Plus ESP32 WROOM (USB-C)](https://docs.sparkfun.com/SparkFun_Thing_Plus_ESP32_WROOM_C/board_files/eagle_files.zip) | net V_BATT volts 3.7 most. Wi-Fi in use, the highest | 300 mA | 564 | +88 % | good | [there](https://docs.sparkfun.com/SparkFun_Thing_Plus_ESP32_WROOM_C/hardware_overview/) |
| [SparkFun ESP32 Thing](https://cdn.sparkfun.com/assets/learn_tutorials/5/0/7/esp32-thing-v10.zip) | volts 5. Wi-Fi in use | 150 mA | 114 | -24 % | rough | [there](https://learn.sparkfun.com/tutorials/esp32-thing-hookup-guide) |
| [SparkFun ESP32 Thing Plus](https://cdn.sparkfun.com/assets/a/3/9/3/b/ESP32_Thing_Plus_v20.zip) | volts 5. Wi-Fi in use | 150 mA | 120 | -20 % | rough | [there](https://learn.sparkfun.com/tutorials/esp32-thing-plus-hookup-guide) |
| [SparkFun ESP8266 Thing](https://cdn.sparkfun.com/datasheets/Wireless/WiFi/SparkFun_ESP8266_Thing_v10.zip) | volts 5. Wi-Fi in use | 80 mA | 91.2 | +14 % | rough | [there](https://learn.sparkfun.com/tutorials/esp8266-thing-hookup-guide) |
| [SparkFun Thing Plus RP2040](https://cdn.sparkfun.com/assets/7/f/e/c/2/RP2040_Thing_Plus_Eagle_Files.zip) | volts 5. without a program | 24 mA | 33.9 | +41 % | rough | [there](https://learn.sparkfun.com/tutorials/rp2040-thing-plus-hookup-guide) |
| [SparkFun OpenScale](https://cdn.sparkfun.com/assets/learn_tutorials/3/7/4/OpenScale_EagleFiles.zip) | volts 5. nothing on it, lamp off | 18 mA | 25.9 | +44 % | good | [there](https://learn.sparkfun.com/tutorials/openscale-applications-and-hookup-guide) |
| [SparkFun OpenPIR](https://cdn.sparkfun.com/assets/learn_tutorials/6/2/8/SparkFun-OpenPIR-NCS36000_1.zip) | volts 5. something moves, lamp on | 3 mA | 4.98 | +66 % | rough | [there](https://learn.sparkfun.com/tutorials/openpir-hookup-guide) |
| [SparkFun Qwiic LED Stick](https://cdn.sparkfun.com/assets/2/0/8/b/2/Qwiic_LED_Stick.zip) | volts 3.3 most. told as about 65 mA with all 10 lamps white at full brightness. The same page allows 40 mA for each | 65 mA | 610 | 9.4 times too high | rough | [there](https://learn.sparkfun.com/tutorials/qwiic-led-stick---apa102c-hookup-guide) |
| Adafruit ESP32-C6 Feather | by battery-life.md. its program runs, `ecad battery` | 33.4 mA | 25 | -25 % | good | [there](https://learn.adafruit.com/adafruit-esp32-c6-feather/low-power-use) |
| Adafruit ESP32 Feather V2 | by battery-life.md. its program runs, `ecad battery` | 40 mA | 34.7 | -13 % | good | [there](https://learn.adafruit.com/adafruit-esp32-feather-v2/power-management) |
| Adafruit QT Py ESP32-C3 | by battery-life.md. its program runs, `ecad battery` | 20 mA | 20.9 | +4 % | good | [there](https://learn.adafruit.com/adafruit-qt-py-esp32-c3-wifi-dev-board/low-power-usage) |

**Warmth above the air**

| Board | When | Measured | Ours | Off | How sure | Source |
| --- | --- | --- | --- | --- | --- | --- |
| [SparkFun Buck Regulator AP63203](https://cdn.sparkfun.com/assets/b/5/5/b/e/18356_SparkFun_Buck_Regulator_EagleFiles.zip) | in VIN=5 out 3.3V=0.5. read off a diagram, air taken as 25 °C | 7 K | 9.93 | +42 % | rough | [there](https://learn.sparkfun.com/tutorials/buck-regulator-hookup-guide) |
| [SparkFun Buck Regulator AP63203](https://cdn.sparkfun.com/assets/b/5/5/b/e/18356_SparkFun_Buck_Regulator_EagleFiles.zip) | in VIN=5 out 3.3V=1. read off a diagram, air taken as 25 °C | 20 K | 25.3 | +27 % | rough | [there](https://learn.sparkfun.com/tutorials/buck-regulator-hookup-guide) |
| [SparkFun Buck Regulator AP63203](https://cdn.sparkfun.com/assets/b/5/5/b/e/18356_SparkFun_Buck_Regulator_EagleFiles.zip) | in VIN=5 out 3.3V=1.5. read off a diagram, air taken as 25 °C | 43 K | 46.3 | +8 % | rough | [there](https://learn.sparkfun.com/tutorials/buck-regulator-hookup-guide) |
| [SparkFun Buck Regulator AP63203](https://cdn.sparkfun.com/assets/b/5/5/b/e/18356_SparkFun_Buck_Regulator_EagleFiles.zip) | in VIN=5 out 3.3V=2. read off a diagram, air taken as 25 °C | 75 K | 72.5 | -3 % | rough | [there](https://learn.sparkfun.com/tutorials/buck-regulator-hookup-guide) |
| [SparkFun Buck Regulator AP63203](https://cdn.sparkfun.com/assets/b/5/5/b/e/18356_SparkFun_Buck_Regulator_EagleFiles.zip) | in VIN=12 out 3.3V=0.5. read off a diagram, air taken as 25 °C | 12 K | 18.2 | +52 % | rough | [there](https://learn.sparkfun.com/tutorials/buck-regulator-hookup-guide) |
| [SparkFun Buck Regulator AP63203](https://cdn.sparkfun.com/assets/b/5/5/b/e/18356_SparkFun_Buck_Regulator_EagleFiles.zip) | in VIN=12 out 3.3V=1. read off a diagram, air taken as 25 °C | 27 K | 40.2 | +49 % | rough | [there](https://learn.sparkfun.com/tutorials/buck-regulator-hookup-guide) |
| [SparkFun Buck Regulator AP63203](https://cdn.sparkfun.com/assets/b/5/5/b/e/18356_SparkFun_Buck_Regulator_EagleFiles.zip) | in VIN=12 out 3.3V=1.5. read off a diagram, air taken as 25 °C | 53 K | 66.5 | +25 % | rough | [there](https://learn.sparkfun.com/tutorials/buck-regulator-hookup-guide) |
| [SparkFun Buck Regulator AP63203](https://cdn.sparkfun.com/assets/b/5/5/b/e/18356_SparkFun_Buck_Regulator_EagleFiles.zip) | in VIN=12 out 3.3V=1.9. read off a diagram, air taken as 25 °C | 79 K | 90.4 | +14 % | rough | [there](https://learn.sparkfun.com/tutorials/buck-regulator-hookup-guide) |
| [SparkFun Buck Regulator AP63203](https://cdn.sparkfun.com/assets/b/5/5/b/e/18356_SparkFun_Buck_Regulator_EagleFiles.zip) | in VIN=24 out 3.3V=0.5. read off a diagram, air taken as 25 °C | 29 K | 33 | +14 % | rough | [there](https://learn.sparkfun.com/tutorials/buck-regulator-hookup-guide) |
| [SparkFun Buck Regulator AP63203](https://cdn.sparkfun.com/assets/b/5/5/b/e/18356_SparkFun_Buck_Regulator_EagleFiles.zip) | in VIN=24 out 3.3V=1. read off a diagram, air taken as 25 °C | 62 K | 68.4 | +10 % | rough | [there](https://learn.sparkfun.com/tutorials/buck-regulator-hookup-guide) |
| [SparkFun Buck Regulator AP63203](https://cdn.sparkfun.com/assets/b/5/5/b/e/18356_SparkFun_Buck_Regulator_EagleFiles.zip) | in VIN=24 out 3.3V=1.2. read off a diagram, air taken as 25 °C | 82 K | 83.5 | +2 % | rough | [there](https://learn.sparkfun.com/tutorials/buck-regulator-hookup-guide) |
| [SparkFun Buck Regulator AP63203](https://cdn.sparkfun.com/assets/b/5/5/b/e/18356_SparkFun_Buck_Regulator_EagleFiles.zip) | in VIN=32 out 3.3V=0.5. read off a diagram, air taken as 25 °C | 41 K | 42.9 | +5 % | rough | [there](https://learn.sparkfun.com/tutorials/buck-regulator-hookup-guide) |
| [SparkFun Buck Regulator AP63203](https://cdn.sparkfun.com/assets/b/5/5/b/e/18356_SparkFun_Buck_Regulator_EagleFiles.zip) | in VIN=32 out 3.3V=0.9. read off a diagram, air taken as 25 °C | 77 K | 78 | +1 % | rough | [there](https://learn.sparkfun.com/tutorials/buck-regulator-hookup-guide) |
| [SparkFun BabyBuck Regulator AP63203](https://cdn.sparkfun.com/assets/b/d/4/d/c/18357_SparkFun_BabyBuck_EagleFiles.zip) | in VIN=5 out 3.3V=0.5. read off a diagram, air taken as 25 °C | 10 K | 10.2 | +2 % | rough | [there](https://learn.sparkfun.com/tutorials/babybuck-regulator-hookup-guide) |
| [SparkFun BabyBuck Regulator AP63203](https://cdn.sparkfun.com/assets/b/d/4/d/c/18357_SparkFun_BabyBuck_EagleFiles.zip) | in VIN=5 out 3.3V=1. read off a diagram, air taken as 25 °C | 27 K | 26.8 | -1 % | rough | [there](https://learn.sparkfun.com/tutorials/babybuck-regulator-hookup-guide) |
| [SparkFun BabyBuck Regulator AP63203](https://cdn.sparkfun.com/assets/b/d/4/d/c/18357_SparkFun_BabyBuck_EagleFiles.zip) | in VIN=5 out 3.3V=1.5. read off a diagram, air taken as 25 °C | 61 K | 49.6 | -19 % | rough | [there](https://learn.sparkfun.com/tutorials/babybuck-regulator-hookup-guide) |
| [SparkFun BabyBuck Regulator AP63203](https://cdn.sparkfun.com/assets/b/d/4/d/c/18357_SparkFun_BabyBuck_EagleFiles.zip) | in VIN=5 out 3.3V=1.7. read off a diagram, air taken as 25 °C | 80 K | 60.4 | -24 % | rough | [there](https://learn.sparkfun.com/tutorials/babybuck-regulator-hookup-guide) |
| [SparkFun BabyBuck Regulator AP63203](https://cdn.sparkfun.com/assets/b/d/4/d/c/18357_SparkFun_BabyBuck_EagleFiles.zip) | in VIN=12 out 3.3V=0.5. read off a diagram, air taken as 25 °C | 17 K | 18.8 | +11 % | rough | [there](https://learn.sparkfun.com/tutorials/babybuck-regulator-hookup-guide) |
| [SparkFun BabyBuck Regulator AP63203](https://cdn.sparkfun.com/assets/b/d/4/d/c/18357_SparkFun_BabyBuck_EagleFiles.zip) | in VIN=12 out 3.3V=1. read off a diagram, air taken as 25 °C | 40 K | 42.2 | +6 % | rough | [there](https://learn.sparkfun.com/tutorials/babybuck-regulator-hookup-guide) |
| [SparkFun BabyBuck Regulator AP63203](https://cdn.sparkfun.com/assets/b/d/4/d/c/18357_SparkFun_BabyBuck_EagleFiles.zip) | in VIN=12 out 3.3V=1.5. read off a diagram, air taken as 25 °C | 79 K | 70.4 | -11 % | rough | [there](https://learn.sparkfun.com/tutorials/babybuck-regulator-hookup-guide) |
| [SparkFun BabyBuck Regulator AP63203](https://cdn.sparkfun.com/assets/b/d/4/d/c/18357_SparkFun_BabyBuck_EagleFiles.zip) | in VIN=24 out 3.3V=0.5. read off a diagram, air taken as 25 °C | 31 K | 34 | +10 % | rough | [there](https://learn.sparkfun.com/tutorials/babybuck-regulator-hookup-guide) |
| [SparkFun BabyBuck Regulator AP63203](https://cdn.sparkfun.com/assets/b/d/4/d/c/18357_SparkFun_BabyBuck_EagleFiles.zip) | in VIN=24 out 3.3V=1. read off a diagram, air taken as 25 °C | 71 K | 71 | +0 % | rough | [there](https://learn.sparkfun.com/tutorials/babybuck-regulator-hookup-guide) |
| [SparkFun BabyBuck Regulator AP63203](https://cdn.sparkfun.com/assets/b/d/4/d/c/18357_SparkFun_BabyBuck_EagleFiles.zip) | in VIN=24 out 3.3V=1.1. read off a diagram, air taken as 25 °C | 80 K | 78.8 | -2 % | rough | [there](https://learn.sparkfun.com/tutorials/babybuck-regulator-hookup-guide) |
| [SparkFun BabyBuck Regulator AP63203](https://cdn.sparkfun.com/assets/b/d/4/d/c/18357_SparkFun_BabyBuck_EagleFiles.zip) | in VIN=32 out 3.3V=0.5. read off a diagram, air taken as 25 °C | 46 K | 44.1 | -4 % | rough | [there](https://learn.sparkfun.com/tutorials/babybuck-regulator-hookup-guide) |
| [SparkFun BabyBuck Regulator AP63203](https://cdn.sparkfun.com/assets/b/d/4/d/c/18357_SparkFun_BabyBuck_EagleFiles.zip) | in VIN=32 out 3.3V=0.8. read off a diagram, air taken as 25 °C | 84 K | 71.3 | -15 % | rough | [there](https://learn.sparkfun.com/tutorials/babybuck-regulator-hookup-guide) |
| [SparkFun Buck Regulator AP3429A 3.3 V](https://docs.sparkfun.com/SparkFun_Buck_Regulator_AP3429A/board_files/eagle_files-Buck3V3.zip) | in VIN=5 out VOUT=1. read off a diagram, air taken as 23 °C | 12 K | 23.1 | +92 % | rough | [there](https://docs.sparkfun.com/SparkFun_Buck_Regulator_AP3429A/) |
| [SparkFun Buck Regulator AP3429A 3.3 V](https://docs.sparkfun.com/SparkFun_Buck_Regulator_AP3429A/board_files/eagle_files-Buck3V3.zip) | in VIN=5 out VOUT=1.5. read off a diagram, air taken as 23 °C | 26 K | 42.6 | +64 % | rough | [there](https://docs.sparkfun.com/SparkFun_Buck_Regulator_AP3429A/) |
| [SparkFun Buck Regulator AP3429A 3.3 V](https://docs.sparkfun.com/SparkFun_Buck_Regulator_AP3429A/board_files/eagle_files-Buck3V3.zip) | in VIN=5 out VOUT=2. read off a diagram, air taken as 23 °C | 49 K | 67.4 | +38 % | rough | [there](https://docs.sparkfun.com/SparkFun_Buck_Regulator_AP3429A/) |
| [SparkFun Buck Regulator AP3429A 1.8 V](https://docs.sparkfun.com/SparkFun_Buck_Regulator_AP3429A/board_files/eagle_files-Buck1V8.zip) | in VIN=5 out VOUT=1. read off a diagram, air taken as 23 °C | 8 K | 21.3 | 2.7 times too high | rough | [there](https://docs.sparkfun.com/SparkFun_Buck_Regulator_AP3429A/) |
| [SparkFun Buck Regulator AP3429A 1.8 V](https://docs.sparkfun.com/SparkFun_Buck_Regulator_AP3429A/board_files/eagle_files-Buck1V8.zip) | in VIN=5 out VOUT=1.5. read off a diagram, air taken as 23 °C | 17 K | 38.8 | 2.3 times too high | rough | [there](https://docs.sparkfun.com/SparkFun_Buck_Regulator_AP3429A/) |
| [SparkFun Buck Regulator AP3429A 1.8 V](https://docs.sparkfun.com/SparkFun_Buck_Regulator_AP3429A/board_files/eagle_files-Buck1V8.zip) | in VIN=5 out VOUT=2. read off a diagram, air taken as 23 °C | 32 K | 60.7 | +90 % | rough | [there](https://docs.sparkfun.com/SparkFun_Buck_Regulator_AP3429A/) |
| EN 140400 Test board for resistors | by test warmth of ecad-heat. 1206 with 1 W, inside | 157 K | 175 | +11 % | good |  |
| EN 140400 Test board for resistors | by test warmth of ecad-heat. 0603 with 1 W, inside | 250 K | 215 | -14 % | good |  |

**Ripple at the input of converters**

| Board | When | Measured | Ours | Off | How sure | Source |
| --- | --- | --- | --- | --- | --- | --- |
| Texas Instruments TPS54331 board | by test noise of ecad-bench. rebuilt from its parts list, with a usual layout | 200 mV | 124 | -38 % | fair | [there](https://www.ti.com/lit/pdf/slvu247) |
| Texas Instruments TPS54334 board | by test noise of ecad-bench. rebuilt from its parts list, with a usual layout | 400 mV | 210 | -48 % | fair | [there](https://www.ti.com/lit/pdf/slvuah4) |
| Texas Instruments TPS54332 board | by test noise of ecad-bench. rebuilt from its parts list, with a usual layout | 110 mV | 112 | +2 % | fair | [there](https://www.ti.com/lit/pdf/slvu276) |
| Texas Instruments TPS5430 board | by test noise of ecad-bench. rebuilt from its parts list, with a usual layout | 255 mV | 168 | -34 % | fair | [there](https://www.ti.com/lit/pdf/slvu157) |

**Ripple at the output of converters**

| Board | When | Measured | Ours | Off | How sure | Source |
| --- | --- | --- | --- | --- | --- | --- |
| Texas Instruments TPS54331 board | by test noise of ecad-bench. rebuilt from its parts list. The measured value has the spikes of switching in it | 10 mV | 2.4 | 4.2 times too low | fair | [there](https://www.ti.com/lit/pdf/slvu247) |
| Texas Instruments TPS54334 board | by test noise of ecad-bench. rebuilt from its parts list. The measured value has the spikes of switching in it | 30 mV | 3.4 | 8.8 times too low | fair | [there](https://www.ti.com/lit/pdf/slvuah4) |
| Texas Instruments TPS54332 board | by test noise of ecad-bench. rebuilt from its parts list. The measured value has the spikes of switching in it | 10 mV | 4.1 | 2.4 times too low | fair | [there](https://www.ti.com/lit/pdf/slvu276) |
| Texas Instruments TPS5430 board | by test noise of ecad-bench. rebuilt from its parts list. The measured value has the spikes of switching in it | 20 mV | 7.5 | 2.7 times too low | fair | [there](https://www.ti.com/lit/pdf/slvu157) |

**The jump of a live cable**

| Board | When | Measured | Ours | Off | How sure | Source |
| --- | --- | --- | --- | --- | --- | --- |
| Linear Technology 22 uF behind a 24 V adapter | by test time of ecad-bench. 22 uF ceramic | 40.8 V | 40.2 | -1 % | fair | [there](https://www.analog.com/media/en/technical-documentation/application-notes/an88f.pdf) |
| Linear Technology 22 uF behind a 24 V adapter | by test time of ecad-bench. with 22 uF tantalum beside it | 33 V | 33.3 | +1 % | fair | [there](https://www.analog.com/media/en/technical-documentation/application-notes/an88f.pdf) |
| Linear Technology 22 uF behind a 24 V adapter | by test time of ecad-bench. with a polymer capacitor beside it | 35 V | 38 | +9 % | fair | [there](https://www.analog.com/media/en/technical-documentation/application-notes/an88f.pdf) |
| Linear Technology 22 uF behind a 24 V adapter | by test time of ecad-bench. with an aluminium can beside it | 25 V | 31.4 | +26 % | fair | [there](https://www.analog.com/media/en/technical-documentation/application-notes/an88f.pdf) |

**Noise through the air**

| Board | When | Measured | Ours | Off | How sure | Source |
| --- | --- | --- | --- | --- | --- | --- |
| Shim and Hubing Board of 178 x 102 mm with cables | by test body of ecad-noise. two cables, 110 MHz | 43.2 dBuV/m | 41.9 | -1.3 dB | rough |  |
| Shim and Hubing Board of 178 x 102 mm with cables | by test body of ecad-noise. one, 110 MHz | 26.8 dBuV/m | 32.1 | +5.3 dB | rough |  |
| Shim and Hubing Board of 178 x 102 mm with cables | by test body of ecad-noise. two cables, 130 MHz | 42.4 dBuV/m | 51.3 | +8.9 dB | rough |  |
| Shim and Hubing Board of 178 x 102 mm with cables | by test body of ecad-noise. one, 130 MHz | 36.2 dBuV/m | 35.2 | -1.0 dB | rough |  |
| Shim and Hubing Board of 178 x 102 mm with cables | by test body of ecad-noise. two cables, 150 MHz | 39 dBuV/m | 45.9 | +6.9 dB | rough |  |
| Shim and Hubing Board of 178 x 102 mm with cables | by test body of ecad-noise. one, 150 MHz | 41.8 dBuV/m | 39.4 | -2.4 dB | rough |  |
| Shim and Hubing Board of 178 x 102 mm with cables | by test body of ecad-noise. two cables, 170 MHz | 43 dBuV/m | 41.3 | -1.7 dB | rough |  |
| Shim and Hubing Board of 178 x 102 mm with cables | by test body of ecad-noise. one, 170 MHz | 37.2 dBuV/m | 46.5 | +9.3 dB | rough |  |
| Shim and Hubing Board of 178 x 102 mm with cables | by test body of ecad-noise. two cables, 190 MHz | 40 dBuV/m | 39.6 | -0.4 dB | rough |  |
| Shim and Hubing Board of 178 x 102 mm with cables | by test body of ecad-noise. one, 190 MHz | 33 dBuV/m | 40.6 | +7.6 dB | rough |  |
| Shim and Hubing Board of 178 x 102 mm with cables | by test body of ecad-noise. two cables, 210 MHz | 39.5 dBuV/m | 41.1 | +1.6 dB | rough |  |
| Shim and Hubing Board of 178 x 102 mm with cables | by test body of ecad-noise. one, 210 MHz | 33 dBuV/m | 35.3 | +2.3 dB | rough |  |
| Shim and Hubing Board of 178 x 102 mm with cables | by test body of ecad-noise. two cables, 230 MHz | 37.5 dBuV/m | 34.3 | -3.2 dB | rough |  |
| Shim and Hubing Board of 178 x 102 mm with cables | by test body of ecad-noise. one, 230 MHz | 35.3 dBuV/m | 31.7 | -3.6 dB | rough |  |
| Shim and Hubing Board of 178 x 102 mm with cables | by test body of ecad-noise. one, 250 MHz | 29.5 dBuV/m | 28.7 | -0.8 dB | rough |  |
| Shim and Hubing Board of 178 x 102 mm with cables | by test body of ecad-noise. one, 270 MHz | 27.8 dBuV/m | 25.6 | -2.2 dB | rough |  |

**Noise on the supply cable**

| Board | When | Measured | Ours | Off | How sure | Source |
| --- | --- | --- | --- | --- | --- | --- |
| Riener and others Half bridge of GaN, 200 kHz | by conducted/measured.rs. at 10 V, 0.2 MHz | 98.5 dBuV | 99.4 | +0.9 dB | rough | [there](https://doi.org/10.3390/electronics11244217) |
| Riener and others Half bridge of GaN, 200 kHz | by conducted/measured.rs. at 10 V, 0.4 MHz | 86 dBuV | 86.7 | +0.7 dB | rough | [there](https://doi.org/10.3390/electronics11244217) |
| Riener and others Half bridge of GaN, 200 kHz | by conducted/measured.rs. at 10 V, 0.6 MHz | 80 dBuV | 75.3 | -4.7 dB | rough | [there](https://doi.org/10.3390/electronics11244217) |
| Riener and others Half bridge of GaN, 200 kHz | by conducted/measured.rs. at 10 V, 1 MHz | 74 dBuV | 68.1 | -5.9 dB | rough | [there](https://doi.org/10.3390/electronics11244217) |
| Riener and others Half bridge of GaN, 200 kHz | by conducted/measured.rs. at 10 V, 1.4 MHz | 70.5 dBuV | 67.5 | -3.0 dB | rough | [there](https://doi.org/10.3390/electronics11244217) |
| Riener and others Half bridge of GaN, 200 kHz | by conducted/measured.rs. at 10 V, 3 MHz | 63.5 dBuV | 65.1 | +1.6 dB | rough | [there](https://doi.org/10.3390/electronics11244217) |
| Riener and others Half bridge of GaN, 200 kHz | by conducted/measured.rs. at 10 V, 6 MHz | 67 dBuV | 66.3 | -0.7 dB | rough | [there](https://doi.org/10.3390/electronics11244217) |
| Riener and others Half bridge of GaN, 200 kHz | by conducted/measured.rs. at 10 V, 12 MHz | 68 dBuV | 66.7 | -1.3 dB | rough | [there](https://doi.org/10.3390/electronics11244217) |
| Riener and others Half bridge of GaN, 200 kHz | by conducted/measured.rs. at 10 V, 20 MHz | 64 dBuV | 66.8 | +2.8 dB | rough | [there](https://doi.org/10.3390/electronics11244217) |
| Riener and others Half bridge of GaN, 200 kHz | by conducted/measured.rs. at 10 V, 30 MHz | 60 dBuV | 66.5 | +6.5 dB | rough | [there](https://doi.org/10.3390/electronics11244217) |
| Riener and others Half bridge of GaN, 200 kHz | by conducted/measured.rs. at 60 V, 0.2 MHz | 114 dBuV | 115 | +0.5 dB | rough | [there](https://doi.org/10.3390/electronics11244217) |
| Riener and others Half bridge of GaN, 200 kHz | by conducted/measured.rs. at 60 V, 0.4 MHz | 102 dBuV | 102 | +0.0 dB | rough | [there](https://doi.org/10.3390/electronics11244217) |
| Riener and others Half bridge of GaN, 200 kHz | by conducted/measured.rs. at 60 V, 0.6 MHz | 96 dBuV | 90.9 | -5.1 dB | rough | [there](https://doi.org/10.3390/electronics11244217) |
| Riener and others Half bridge of GaN, 200 kHz | by conducted/measured.rs. at 60 V, 1 MHz | 88 dBuV | 83.6 | -4.4 dB | rough | [there](https://doi.org/10.3390/electronics11244217) |
| Riener and others Half bridge of GaN, 200 kHz | by conducted/measured.rs. at 60 V, 1.4 MHz | 85 dBuV | 83 | -2.0 dB | rough | [there](https://doi.org/10.3390/electronics11244217) |
| Riener and others Half bridge of GaN, 200 kHz | by conducted/measured.rs. at 60 V, 3 MHz | 82.5 dBuV | 80.6 | -1.9 dB | rough | [there](https://doi.org/10.3390/electronics11244217) |
| Riener and others Half bridge of GaN, 200 kHz | by conducted/measured.rs. at 60 V, 6 MHz | 82.5 dBuV | 81.9 | -0.6 dB | rough | [there](https://doi.org/10.3390/electronics11244217) |
| Riener and others Half bridge of GaN, 200 kHz | by conducted/measured.rs. at 60 V, 12 MHz | 82.5 dBuV | 82.3 | -0.2 dB | rough | [there](https://doi.org/10.3390/electronics11244217) |
| Riener and others Half bridge of GaN, 200 kHz | by conducted/measured.rs. at 60 V, 20 MHz | 80 dBuV | 82.3 | +2.3 dB | rough | [there](https://doi.org/10.3390/electronics11244217) |
| Riener and others Half bridge of GaN, 200 kHz | by conducted/measured.rs. at 60 V, 30 MHz | 73 dBuV | 82 | +9.0 dB | rough | [there](https://doi.org/10.3390/electronics11244217) |
| Johannesson and Fransson Buck converter from 60 to 12 V | by conducted/measured.rs. with a filter, 0.206 MHz | 85.3 dBuV | 93.5 | +8.2 dB | rough |  |
| Johannesson and Fransson Buck converter from 60 to 12 V | by conducted/measured.rs. with a filter, 0.412 MHz | 78.5 dBuV | 90.4 | +11.9 dB | rough |  |
| Johannesson and Fransson Buck converter from 60 to 12 V | by conducted/measured.rs. with a filter, 0.62 MHz | 74.3 dBuV | 85.1 | +10.8 dB | rough |  |
| Johannesson and Fransson Buck converter from 60 to 12 V | by conducted/measured.rs. with a filter, 0.825 MHz | 71.7 dBuV | 78.4 | +6.7 dB | rough |  |
| Johannesson and Fransson Buck converter from 60 to 12 V | by conducted/measured.rs. with a filter, 1.03 MHz | 75.2 dBuV | 67.9 | -7.3 dB | rough |  |
| Johannesson and Fransson Buck converter from 60 to 12 V | by conducted/measured.rs. with a filter, 1.235 MHz | 75.2 dBuV | 65.8 | -9.4 dB | rough |  |
| Johannesson and Fransson Buck converter from 60 to 12 V | by conducted/measured.rs. with a filter, 1.44 MHz | 74.5 dBuV | 66.5 | -8.0 dB | rough |  |
| Johannesson and Fransson Buck converter from 60 to 12 V | by conducted/measured.rs. with a filter, 1.65 MHz | 72.1 dBuV | 66.5 | -5.6 dB | rough |  |
| Yoppy and others Boost converter from 7.4 to 12 V | by conducted/measured.rs. can, 0.2 MHz | 89 dBuV | 89.3 | +0.3 dB | rough |  |
| Yoppy and others Boost converter from 7.4 to 12 V | by conducted/measured.rs. can, 0.4 MHz | 72 dBuV | 74.4 | +2.4 dB | rough |  |
| Yoppy and others Boost converter from 7.4 to 12 V | by conducted/measured.rs. can, 0.6 MHz | 66 dBuV | 68.6 | +2.6 dB | rough |  |
| Yoppy and others Boost converter from 7.4 to 12 V | by conducted/measured.rs. can, 0.8 MHz | 64 dBuV | 65.8 | +1.8 dB | rough |  |
| Yoppy and others Boost converter from 7.4 to 12 V | by conducted/measured.rs. can, 1 MHz | 54 dBuV | 55.4 | +1.4 dB | rough |  |
| Yoppy and others Boost converter from 7.4 to 12 V | by conducted/measured.rs. can, 1.2 MHz | 58 dBuV | 58.5 | +0.5 dB | rough |  |
| Yoppy and others Boost converter from 7.4 to 12 V | by conducted/measured.rs. can, 2 MHz | 52.5 dBuV | 51.7 | -0.8 dB | rough |  |
| Yoppy and others Boost converter from 7.4 to 12 V | by conducted/measured.rs. can, 3 MHz | 50 dBuV | 45.1 | -4.9 dB | rough |  |
| Yoppy and others Boost converter from 7.4 to 12 V | by conducted/measured.rs. can, 5 MHz | 41 dBuV | 36.2 | -4.8 dB | rough |  |
| Yoppy and others Boost converter from 7.4 to 12 V | by conducted/measured.rs. can, 10 MHz | 34 dBuV | 24.3 | -9.7 dB | rough |  |
| Yoppy and others Boost converter from 7.4 to 12 V | by conducted/measured.rs. solid capacitor, 0.2 MHz | 76 dBuV | 67.4 | -8.6 dB | rough |  |
| Yoppy and others Boost converter from 7.4 to 12 V | by conducted/measured.rs. solid capacitor, 0.4 MHz | 51 dBuV | 51.8 | +0.8 dB | rough |  |
| Yoppy and others Boost converter from 7.4 to 12 V | by conducted/measured.rs. solid capacitor, 0.6 MHz | 41 dBuV | 46.1 | +5.1 dB | rough |  |
| Yoppy and others Boost converter from 7.4 to 12 V | by conducted/measured.rs. solid capacitor, 2 MHz | 36 dBuV | 30.5 | -5.5 dB | rough |  |
| Yoppy and others Boost converter from 7.4 to 12 V | by conducted/measured.rs. solid capacitor, 3.4 MHz | 38 dBuV | 23.3 | -14.7 dB | rough |  |
| Yoppy and others Boost converter from 7.4 to 12 V | by conducted/measured.rs. solid capacitor, 5 MHz | 35 dBuV | 19 | -16.0 dB | rough |  |
| Yoppy and others Boost converter from 7.4 to 12 V | by conducted/measured.rs. larger capacitor, 0.2 MHz | 60 dBuV | 62.8 | +2.8 dB | rough |  |
| Yoppy and others Boost converter from 7.4 to 12 V | by conducted/measured.rs. larger capacitor, 0.4 MHz | 45 dBuV | 47.6 | +2.6 dB | rough |  |
| Yoppy and others Boost converter from 7.4 to 12 V | by conducted/measured.rs. larger capacitor, 0.6 MHz | 44 dBuV | 42.1 | -1.9 dB | rough |  |
| Yoppy and others Boost converter from 7.4 to 12 V | by conducted/measured.rs. larger capacitor, 1 MHz | 36 dBuV | 29.6 | -6.4 dB | rough |  |
| Yoppy and others Boost converter from 7.4 to 12 V | by conducted/measured.rs. larger capacitor, 3 MHz | 42 dBuV | 23.2 | -18.8 dB | rough |  |
| Yoppy and others Boost converter from 7.4 to 12 V | by conducted/measured.rs. larger capacitor, 5 MHz | 38 dBuV | 17.8 | -20.2 dB | rough |  |
| Yoppy and others Boost converter from 7.4 to 12 V | by conducted/measured.rs. larger capacitor, 10 MHz | 35 dBuV | 11.2 | -23.8 dB | rough |  |
| Yoppy and others Buck converter from 8 to 5 V | by conducted/measured.rs. can, 0.184 MHz | 98 dBuV | 100 | +2.0 dB | rough |  |
| Yoppy and others Buck converter from 8 to 5 V | by conducted/measured.rs. can, 0.368 MHz | 93 dBuV | 93.9 | +0.9 dB | rough |  |
| Yoppy and others Buck converter from 8 to 5 V | by conducted/measured.rs. can, 0.552 MHz | 79 dBuV | 85.6 | +6.6 dB | rough |  |
| Yoppy and others Buck converter from 8 to 5 V | by conducted/measured.rs. can, 0.736 MHz | 84 dBuV | 88.6 | +4.6 dB | rough |  |
| Yoppy and others Buck converter from 8 to 5 V | by conducted/measured.rs. can, 0.92 MHz | 84.5 dBuV | 86.4 | +1.9 dB | rough |  |
| Yoppy and others Buck converter from 8 to 5 V | by conducted/measured.rs. can, 1.1 MHz | 76 dBuV | 84 | +8.0 dB | rough |  |
| Yoppy and others Buck converter from 8 to 5 V | by conducted/measured.rs. can, 1.5 MHz | 79 dBuV | 82.3 | +3.3 dB | rough |  |
| Yoppy and others Buck converter from 8 to 5 V | by conducted/measured.rs. can, 2 MHz | 73 dBuV | 80.1 | +7.1 dB | rough |  |
| Yoppy and others Buck converter from 8 to 5 V | by conducted/measured.rs. can, 3.5 MHz | 63 dBuV | 73.3 | +10.3 dB | rough |  |
| Yoppy and others Buck converter from 8 to 5 V | by conducted/measured.rs. solid capacitor, 0.184 MHz | 85 dBuV | 78.4 | -6.6 dB | rough |  |
| Yoppy and others Buck converter from 8 to 5 V | by conducted/measured.rs. solid capacitor, 0.368 MHz | 74 dBuV | 71.4 | -2.6 dB | rough |  |
| Yoppy and others Buck converter from 8 to 5 V | by conducted/measured.rs. solid capacitor, 0.552 MHz | 51 dBuV | 63 | +12.0 dB | rough |  |
| Yoppy and others Buck converter from 8 to 5 V | by conducted/measured.rs. solid capacitor, 0.736 MHz | 58 dBuV | 66.1 | +8.1 dB | rough |  |
| Yoppy and others Buck converter from 8 to 5 V | by conducted/measured.rs. solid capacitor, 0.92 MHz | 58 dBuV | 64 | +6.0 dB | rough |  |
| Yoppy and others Buck converter from 8 to 5 V | by conducted/measured.rs. solid capacitor, 1.5 MHz | 59.5 dBuV | 60.6 | +1.1 dB | rough |  |
| Yoppy and others Buck converter from 8 to 5 V | by conducted/measured.rs. solid capacitor, 2.4 MHz | 60 dBuV | 57.7 | -2.3 dB | rough |  |
| Yoppy and others Buck converter from 8 to 5 V | by conducted/measured.rs. solid capacitor, 4 MHz | 58 dBuV | 54.3 | -3.7 dB | rough |  |
| Yoppy and others Buck converter from 8 to 5 V | by conducted/measured.rs. larger capacitor, 0.184 MHz | 69 dBuV | 73.7 | +4.7 dB | rough |  |
| Yoppy and others Buck converter from 8 to 5 V | by conducted/measured.rs. larger capacitor, 0.368 MHz | 63 dBuV | 67.1 | +4.1 dB | rough |  |
| Yoppy and others Buck converter from 8 to 5 V | by conducted/measured.rs. larger capacitor, 0.552 MHz | 51 dBuV | 59 | +8.0 dB | rough |  |
| Yoppy and others Buck converter from 8 to 5 V | by conducted/measured.rs. larger capacitor, 0.736 MHz | 63 dBuV | 62.2 | -0.8 dB | rough |  |
| Yoppy and others Buck converter from 8 to 5 V | by conducted/measured.rs. larger capacitor, 0.92 MHz | 67 dBuV | 60.4 | -6.6 dB | rough |  |
| Yoppy and others Buck converter from 8 to 5 V | by conducted/measured.rs. larger capacitor, 1.5 MHz | 67 dBuV | 57.6 | -9.4 dB | rough |  |
| Yoppy and others Buck converter from 8 to 5 V | by conducted/measured.rs. larger capacitor, 2 MHz | 65 dBuV | 56.3 | -8.7 dB | rough |  |
| Yoppy and others Buck converter from 8 to 5 V | by conducted/measured.rs. larger capacitor, 3.2 MHz | 64 dBuV | 54 | -10.0 dB | rough |  |
| Yoppy and others Buck converter from 8 to 5 V | by conducted/measured.rs. larger capacitor, 5 MHz | 63 dBuV | 51.2 | -11.8 dB | rough |  |
| Yoppy and others Buck converter from 8 to 5 V | by conducted/measured.rs. larger capacitor, 7 MHz | 61 dBuV | 46.2 | -14.8 dB | rough |  |
| Yoppy and others Buck converter from 8 to 5 V | by conducted/measured.rs. larger capacitor, 15 MHz | 58 dBuV | 40.9 | -17.1 dB | rough |  |
| Yoppy and others Buck converter from 8 to 5 V | by conducted/measured.rs. larger capacitor, 30 MHz | 44 dBuV | 32 | -12.0 dB | rough |  |

**Frequencies of antennas**

| Board | When | Measured | Ours | Off | How sure | Source |
| --- | --- | --- | --- | --- | --- | --- |
| Sheen and others Patch antenna | by antennas.md | 7.6 GHz | 7.59 | -0 % | good |  |
| Sheen and others Patch antenna | by antennas.md | 18.3 GHz | 18.4 | +1 % | good |  |
| Cypress Meandered antenna of AN91445 | by example mifa of ecad-fields. ground of 20 x 7 mm | 2.45 GHz | 2.38 | -3 % | rough |  |
| Cypress Meandered antenna of AN91445 | by example mifa of ecad-fields. ground of 26 x 12.5 mm | 2.33 GHz | 2.33 | -0 % | rough |  |
| Cypress Meandered antenna of AN91445 | by example mifa of ecad-fields. ground of 45.5 x 24.5 mm | 2.19 GHz | 2.24 | +2 % | rough |  |

**Coils drawn in copper**

| Board | When | Measured | Ours | Off | How sure | Source |
| --- | --- | --- | --- | --- | --- | --- |
| arXiv 2507.16982 Five windings on boards | by test coil of ecad-fields. 6 turns, 150 mm | 6.17 uH | 6.13 | -1 % | good | [there](https://arxiv.org/abs/2507.16982) |
| arXiv 2507.16982 Five windings on boards | by test coil of ecad-fields. 8 turns, 163 mm | 8.4 uH | 8.29 | -1 % | good | [there](https://arxiv.org/abs/2507.16982) |
| arXiv 2507.16982 Five windings on boards | by test coil of ecad-fields. 10 turns, 163 mm | 13.5 uH | 13.4 | -1 % | good | [there](https://arxiv.org/abs/2507.16982) |
| arXiv 2507.16982 Five windings on boards | by test coil of ecad-fields. 6 turns, 266 mm | 14.4 uH | 14.5 | +1 % | good | [there](https://arxiv.org/abs/2507.16982) |
| arXiv 2507.16982 Five windings on boards | by test coil of ecad-fields. 10 turns, 297 mm | 32 uH | 32.2 | +1 % | good | [there](https://arxiv.org/abs/2507.16982) |

**Losses of fast lines**

| Board | When | Measured | Ours | Off | How sure | Source |
| --- | --- | --- | --- | --- | --- | --- |
| Wild River Technology CMP-28, stripline of 6 inches | by test published of ecad-wave. 5 GHz | 2.35 dB | 2.43 | +3 % | rough |  |
| Wild River Technology CMP-28, stripline of 6 inches | by test published of ecad-wave. 7.5 GHz | 3.37 dB | 3.51 | +4 % | rough |  |
| Wild River Technology CMP-28, stripline of 6 inches | by test published of ecad-wave. 10 GHz | 4.42 dB | 4.56 | +3 % | rough |  |
| Wild River Technology CMP-28, stripline of 6 inches | by test published of ecad-wave. 15 GHz | 6.53 dB | 6.6 | +1 % | rough |  |
| Wild River Technology CMP-28, stripline of 6 inches | by test published of ecad-wave. 25 GHz | 10.8 dB | 10.5 | -3 % | rough |  |
| Wild River Technology CMP-28, stripline of 6 inches | by test published of ecad-wave. 30 GHz | 13 dB | 12.4 | -5 % | rough |  |
| Wild River Technology CMP-28, stripline of 6 inches | by test published of ecad-wave. 40 GHz | 17.2 dB | 16.2 | -6 % | rough |  |

**Sparks that break a chip**

| Board | When | Measured | Ours | Off | How sure | Source |
| --- | --- | --- | --- | --- | --- | --- |
| Infineon XC866 | by shock/clamp.rs | 5.5 kV | 5.7 | +4 % | rough |  |
| NXP TJA1041 | by shock/clamp.rs | 2.5 kV | 2.7 | +8 % | rough |  |

**Currents of buzzers**

| Board | When | Measured | Ours | Off | How sure | Source |
| --- | --- | --- | --- | --- | --- | --- |
| [SparkFun Qwiic Buzzer](https://docs.sparkfun.com/SparkFun_Qwiic_Buzzer/assets/board_files/SparkFun_Qwiic_Buzzer_V10.zip) | by sounder.rs. at full volume. Its coil of 16 ohms at 3.3 V behind two transistors, half of the time | 95 mA | 91 | -4 % | rough | [there](https://docs.sparkfun.com/SparkFun_Qwiic_Buzzer/) |

**Currents of motors**

| Board | When | Measured | Ours | Off | How sure | Source |
| --- | --- | --- | --- | --- | --- | --- |
| SparkFun Small continuous servo at a Servo Trigger | by servo.rs. at rest, with a light horn | 10 mA | 8 | -20 % | good | [there](https://learn.sparkfun.com/tutorials/continuous-rotation-servo-trigger-hookup-guide) |
| SparkFun Small continuous servo at a Servo Trigger | by servo.rs. turning, with a light horn | 70 mA | 110 | +57 % | good | [there](https://learn.sparkfun.com/tutorials/continuous-rotation-servo-trigger-hookup-guide) |

<!-- to here -->
