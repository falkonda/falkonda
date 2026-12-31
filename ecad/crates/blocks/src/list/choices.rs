//! What can be on a list, and how people call it.

/// Where a choice stands on the screen.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Group {
    Processor,
    Power,
    Feels,
    Shows,
    Moves,
    Joins,
}

impl Group {
    pub const ALL: [Group; 6] = [Group::Processor, Group::Power, Group::Feels, Group::Shows, Group::Moves, Group::Joins];

    pub fn title(self) -> &'static str {
        match self {
            Group::Processor => "Processor",
            Group::Power => "Power",
            Group::Feels => "What it notices",
            Group::Shows => "What it shows",
            Group::Moves => "What it switches and moves",
            Group::Joins => "What can be plugged in",
        }
    }
}

pub struct Choice {
    /// Its name in files and commands.
    pub key: &'static str,
    pub title: &'static str,
    /// One line for a beginner.
    pub help: &'static str,
    pub group: Group,
    /// How many of them there can be.
    pub most: usize,
    /// How people call it, in small letters. A word that is several of these goes to the longest.
    pub words: &'static [&'static str],
    /// Where its circuit is from.
    pub source: &'static str,
}

const fn choice(group: Group, key: &'static str, title: &'static str, most: usize, help: &'static str, words: &'static [&'static str], source: &'static str) -> Choice {
    Choice { key, title, help, group, most, words, source }
}

pub const CHOICES: &[Choice] = &[
    choice(
        Group::Processor, "ESP32-C3", "ESP32-C3", 1, "Wi-Fi and Bluetooth, up to 10 pins. The simplest one to solder", &["esp32-c3", "esp32c3", "c3"],
        "Espressif, ESP32-C3 hardware design guidelines",
    ),
    choice(
        Group::Processor, "ESP32-C6", "ESP32-C6", 1, "Wi-Fi 6, Bluetooth, Zigbee and Thread, up to 15 pins", &["esp32-c6", "esp32c6", "c6", "zigbee", "thread", "matter"],
        "Espressif, ESP32-C6 hardware design guidelines",
    ),
    choice(
        Group::Processor, "ESP32-S3", "ESP32-S3", 1, "Wi-Fi and Bluetooth, fast, up to 25 pins", &["esp32-s3", "esp32s3", "s3"],
        "Espressif, ESP32-S3 hardware design guidelines",
    ),
    choice(
        Group::Processor, "RP2040", "RP2040", 1, "The chip of the Raspberry Pi Pico, without radio, up to 30 pins", &["rp2040", "pico", "raspberry pi pico", "raspberry pi"],
        "Raspberry Pi, Hardware design with RP2040",
    ),
    choice(
        Group::Power, "usb", "USB-C", 1, "5 V and new programs over one cable. Always there", &["usb-c", "usb c", "usb", "type-c", "usb plug"],
        "ST AN5225, table 6, for the CC resistors",
    ),
    choice(
        Group::Power, "battery", "Battery with charger", 1, "A lithium cell with a plug, charged over USB, with its voltage measured",
        &["battery with charger", "battery and charger", "battery", "charger", "lipo", "li-ion", "lithium", "lithium cell", "18650", "rechargeable battery", "portable"],
        "Top Power TP4056X data sheet; Adafruit HUZZAH32 Feather, published circuit, for the switch-over",
    ),
    choice(
        Group::Power, "plug", "Power input, 7 to 24 V", 1, "Screw terminal for a power supply or a 12 V battery",
        &["7-24v", "7 to 24 v", "7-24 v", "24 v", "24v", "12 v", "12v", "9 v", "9v", "power input", "power supply", "power plug", "car battery", "12 v battery", "12v battery", "12 v input", "12v input", "24 v input", "24v input", "screw terminal for power"],
        "our own power supply designer, see the note on supplies",
    ),
    choice(
        Group::Feels, "temperature", "Temperature and humidity", 1, "Sensor SHT40, good to 0.2 °C", &["temperature", "temperature sensor", "thermometer", "humidity", "humidity sensor", "temperature and humidity", "sht40"],
        "Sensirion SHT4x data sheet",
    ),
    choice(
        Group::Feels, "weather", "Air pressure", 1, "Sensor BME280: pressure, and with it height, temperature and humidity",
        &["air pressure", "pressure", "barometer", "weather", "weather sensor", "altitude", "height", "bme280"], "Bosch BME280 data sheet",
    ),
    choice(
        Group::Feels, "light", "Brightness", 1, "Tells how bright it is around the board", &["light sensor", "brightness", "light", "ldr", "photoresistor", "day and night"],
        "a divider with a light dependent resistor",
    ),
    choice(Group::Feels, "buttons", "Buttons", 6, "Small buttons to press", &["button", "buttons", "push button", "push buttons", "key", "keys", "switch to press"], "a contact to ground"),
    choice(Group::Feels, "knob", "Knob", 1, "Turns from one end to the other, such as for volume", &["knob", "potentiometer", "poti", "pot"], "a divider"),
    choice(
        Group::Feels, "dial", "Dial that can be pressed", 1, "Turns without an end, in steps, such as for menus", &["dial", "rotary encoder", "encoder", "rotary knob", "wheel"],
        "a filter of 10k and 10nF at both contacts",
    ),
    choice(
        Group::Shows, "display", "Small display", 1, "0.91 inch, 128 x 32 dots, white on black", &["display", "small display", "screen", "small screen", "oled", "oled display"],
        "SSD1306 module of BuyDisplay, ER-OLEDM0.91",
    ),
    choice(Group::Shows, "lamps", "Lamps", 6, "Small green LEDs", &["lamp", "lamps", "led", "leds", "status led", "status lamp", "indicator"], "a resistor and an LED"),
    choice(
        Group::Shows, "pixels", "Colour lamps", 16, "Any colour, each by itself (WS2812B, NeoPixel)",
        &["colour lamp", "colour lamps", "color lamp", "color lamps", "color led", "color leds", "colour led", "colour leds", "rgb", "rgb led", "rgb leds", "neopixel", "neopixels", "pixel", "pixels", "ws2812", "ws2812b", "colour lights", "color lights"],
        "Worldsemi WS2812B-V5 data sheet",
    ),
    choice(Group::Shows, "buzzer", "Buzzer", 1, "Beeps and simple tunes", &["buzzer", "beeper", "sound", "beep", "alarm"], "Murata PKMCS0909E4000-R1 data sheet"),
    choice(
        Group::Moves, "switches", "Switched output", 4, "Turns a motor, fan, valve or strip of lamps on, up to 1 A. Needs the power input",
        &["switched output", "switched outputs", "output", "outputs", "motor", "motors", "fan", "fans", "pump", "pumps", "valve", "valves", "led strip", "led strips", "strip of lamps"],
        "onsemi NTR4170N data sheet",
    ),
    choice(Group::Moves, "servos", "Servo", 3, "Plugs for model servos. Needs the power input", &["servo", "servos", "servo motor", "servo motors"], "the usual plug of model servos"),
    choice(Group::Joins, "card", "Memory card", 1, "Socket for a microSD card", &["memory card", "sd card", "sd", "microsd", "micro sd", "data logger", "microsd card"], "pull-ups on the lines of the card"),
    choice(
        Group::Joins, "socket", "Socket for more sensors", 1, "Qwiic or STEMMA QT: plug in small boards without solder", &["qwiic", "stemma", "stemma qt", "i2c socket", "sensor socket", "i2c", "socket for more sensors", "more sensors", "grove"],
        "SparkFun Qwiic and Adafruit STEMMA QT",
    ),
    choice(Group::Joins, "row", "Free pins", 1, "A row of pins with what is left of the processor", &["free pins", "pin header", "pins", "header", "spare pins", "gpio"], "a row of pins"),
    choice(Group::Joins, "holes", "Holes for screws", 1, "Four holes for M3", &["holes", "screw holes", "mounting holes", "holes for screws"], "ISO 273"),
];

pub fn find(key: &str) -> Option<&'static Choice> {
    CHOICES.iter().find(|c| c.key == key)
}
