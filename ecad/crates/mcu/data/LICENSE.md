# Files of Espressif

These come from Espressif Systems, under the Apache License 2.0 (`LICENSE-APACHE` beside this file). They are
only packed smaller, not changed, but for `esp32c3.registers`: what its pins hold after a reset is from the data
sheet, as the SVD file has them wrong.

| File | What it is | From |
| --- | --- | --- |
| `esp32c6.rom.gz` | The program that is burnt into every ESP32-C6 | esp-rom-elfs |
| `esp32c6.bootloader.gz` | The usual second start program, built without changes | ESP-IDF 5.4.1 |
| `esp32c6.registers` | What the registers hold after a reset, address and value | the SVD file of the ESP32-C6 |
| `esp32c3.rom.gz` | The program that is burnt into every ESP32-C3 | esp-rom-elfs |
| `esp32c3.bootloader.gz` | The usual second start program, as in MicroPython 1.29.0 | ESP-IDF 5.5.2 |
| `esp32c3.registers` | What the registers hold after a reset, address and value | the SVD file of the ESP32-C3 |
| `esp32h2.rom.gz` | The program that is burnt into every ESP32-H2 | esp-rom-elfs |
| `esp32h2.bootloader.gz` | The usual second start program, as espflash 4.7.0 brings it | ESP-IDF, branch release/v6.1 |
| `esp32h2.registers` | What the registers hold after a reset, address and value | the SVD file of the ESP32-H2 |
| `esp32s3.rom.gz` | The program that is burnt into every ESP32-S3 | esp-rom-elfs |
| `esp32s3.bootloader.gz` | The usual second start program, as espflash 4.7.0 brings it | ESP-IDF, branch release/v6.1 |
| `esp32s3.registers` | What the registers hold after a reset, address and value | the SVD file of the ESP32-S3 |
| `esp32.rom.gz` | The program that is burnt into every ESP32 of revision 3 | esp-rom-elfs |
| `esp32.bootloader.gz` | The usual second start program, as espflash 4.7.0 brings it | ESP-IDF, branch release/v6.1 |
| `esp32.registers` | What the registers hold after a reset, address and value | the SVD file of the ESP32 |
| `esp32s2.rom.gz` | The program that is burnt into every ESP32-S2 | esp-rom-elfs |
| `esp32s2.bootloader.gz` | The usual second start program, as espflash 4.7.0 brings it | ESP-IDF, branch release/v6.1 |
| `esp32s2.registers` | What the registers hold after a reset, address and value | the SVD file of the ESP32-S2 |
