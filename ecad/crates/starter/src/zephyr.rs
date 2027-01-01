//! An overlay for Zephyr: what is connected to which pin, for a board of its own that has the same processor.

use crate::brain::{Esp, Family, Pin};
use crate::known::Display;
use crate::pen::{NOTE, Pen, about, screen};
use crate::plan::{Bus, Device, Job, Plan, Pull, Use};
use ecad_helper::join::{Bus as Kind, Line};

/// How Zephyr calls a part, by the begin of its name, and what it wants to be told. An empty name is one that it
/// has no driver for.
const PARTS: &[(&str, &str, &str)] = &[
    ("SHT3", "sensirion,sht3xd", ""),
    ("SHT85", "sensirion,sht3xd", ""),
    ("SHT4", "sensirion,sht4x", "repeatability = <2>;"),
    ("SHTC", "sensirion,shtcx", "measure-mode = \"normal\";"),
    ("SHTW2", "sensirion,shtcx", "measure-mode = \"normal\";"),
    ("SHT2", "sensirion,sht21", ""),
    ("HTU21", "meas,htu21d", ""),
    ("SI70", "silabs,si7006", ""),
    ("AHT2", "aosong,aht20", ""),
    ("DHT20", "aosong,dht20", ""),
    ("AM2301B", "aosong,aht20", ""),
    ("HDC10", "ti,hdc", ""),
    ("TMP1075", "ti,tmp1075", ""),
    ("TMP112", "ti,tmp112", ""),
    ("TMP102", "ti,tmp112", ""),
    ("TMP11", "ti,tmp11x", ""),
    ("LM75", "lm75", ""),
    ("TMP75", "lm75", ""),
    ("DS75", "lm75", ""),
    ("CT75", "lm75", ""),
    ("STLM75", "lm75", ""),
    ("TCN75", "lm75", ""),
    ("BME280", "bosch,bme280", ""),
    ("BMP280", "bosch,bme280", ""),
    ("BH1750", "rohm,bh1750", ""),
    ("OPT3001", "ti,opt3001", ""),
    ("OPT3004", "ti,opt3004", ""),
    ("MPU6050", "invensense,mpu6050", ""),
    ("MPU-6050", "invensense,mpu6050", ""),
    ("GY-521", "invensense,mpu6050", ""),
    ("LIS3DH", "st,lis3dh", ""),
    ("LIS2DH", "st,lis2dh", ""),
    ("LSM6DSL", "st,lsm6dsl", ""),
    ("ADXL34", "adi,adxl345", ""),
    ("PCF8563", "nxp,pcf8563", ""),
    ("ADS1113", "ti,ads1113", "#io-channel-cells = <1>;"),
    ("ADS1114", "ti,ads1114", "#io-channel-cells = <1>;"),
    ("ADS1115", "ti,ads1115", "#io-channel-cells = <1>;"),
    ("ADS1013", "ti,ads1013", "#io-channel-cells = <1>;"),
    ("ADS1014", "ti,ads1014", "#io-channel-cells = <1>;"),
    ("ADS1015", "ti,ads1015", "#io-channel-cells = <1>;"),
    ("INA219", "ti,ina219", "lsb-microamp = <100>; shunt-milliohm = <100>;"),
    ("INA226", "ti,ina226", "current-lsb-microamps = <100>; rshunt-micro-ohms = <100000>;"),
    ("INA230", "ti,ina230", "current-lsb-microamps = <100>; rshunt-micro-ohms = <100000>;"),
    ("MAX17048", "maxim,max17048", ""),
    ("VEML7700", "vishay,veml7700", ""),
    ("PCF8575", "nxp,pcf857x", "gpio-controller; #gpio-cells = <2>; ngpios = <16>;"),
    ("PCA8575", "nxp,pcf857x", "gpio-controller; #gpio-cells = <2>; ngpios = <16>;"),
    ("TCA8575", "nxp,pcf857x", "gpio-controller; #gpio-cells = <2>; ngpios = <16>;"),
    ("PCF857", "nxp,pcf857x", "gpio-controller; #gpio-cells = <2>; ngpios = <8>;"),
    ("PCA857", "nxp,pcf857x", "gpio-controller; #gpio-cells = <2>; ngpios = <8>;"),
    ("TCA857", "nxp,pcf857x", "gpio-controller; #gpio-cells = <2>; ngpios = <8>;"),
    ("MCP23017", "microchip,mcp23017", "gpio-controller; #gpio-cells = <2>; ngpios = <16>;"),
    ("MCP23018", "microchip,mcp23018", "gpio-controller; #gpio-cells = <2>; ngpios = <16>;"),
    ("MCP23008", "microchip,mcp23008", "gpio-controller; #gpio-cells = <2>; ngpios = <8>;"),
    ("MCP23009", "microchip,mcp23009", "gpio-controller; #gpio-cells = <2>; ngpios = <8>;"),
    ("MCP3204", "microchip,mcp3204", "#io-channel-cells = <1>;"),
    ("MCP3208", "microchip,mcp3208", "#io-channel-cells = <1>;"),
    ("AS5600", "ams,as5600", ""),
];


/// A board of Zephyr with this STM32, for its memory and its clock. Then the MHz of its crystal, or 0 where it goes
/// without one, by what it divides that first, or 0 where that is done otherwise, and whether it has a watch crystal.
const STM32: &[(&str, &str, u32, u32, bool)] = &[
    ("F411C", "blackpill_f411ce", 25, 25, false),
    ("F401C", "blackpill_f401cc", 25, 25, false),
    ("F103", "stm32_min_dev/stm32f103x8", 8, 0, false),
    ("F405", "adafruit_feather_stm32f405", 12, 12, false),
    ("F407", "stm32f4_disco", 8, 8, false),
    ("F446", "nucleo_f446re", 8, 8, false),
    ("F401", "nucleo_f401re", 8, 8, false),
    ("F411", "nucleo_f411re", 8, 8, false),
    ("F412", "nucleo_f412zg", 8, 8, false),
    ("F429", "nucleo_f429zi", 8, 8, false),
    ("G431", "nucleo_g431rb", 24, 6, true),
    ("G474", "nucleo_g474re", 24, 6, false),
    ("G071", "nucleo_g071rb", 0, 0, false),
    ("G0B1", "nucleo_g0b1re", 0, 0, false),
    ("G031", "nucleo_g031k8", 0, 0, false),
    ("L476", "nucleo_l476rg", 0, 0, true),
    ("L432", "nucleo_l432kc", 0, 0, false),
    ("L433", "nucleo_l433rc_p", 0, 0, false),
    ("L452", "nucleo_l452re", 0, 0, false),
    ("L496", "nucleo_l496zg", 0, 0, false),
    ("L053", "nucleo_l053r8", 8, 0, false),
    ("L073", "nucleo_l073rz", 8, 0, false),
    ("L152", "nucleo_l152re", 0, 0, false),
    ("C031", "nucleo_c031c6", 48, 0, true),
    ("F030", "nucleo_f030r8", 8, 0, false),
    ("F072", "nucleo_f072rb", 8, 0, true),
    ("F303", "nucleo_f303re", 8, 0, false),
    ("F746", "nucleo_f746zg", 8, 4, false),
    ("F767", "nucleo_f767zi", 8, 4, false),
    ("H743", "nucleo_h743zi", 8, 2, false),
    ("H503", "nucleo_h503rb", 24, 2, false),
    ("H563", "nucleo_h563zi", 8, 2, true),
    ("U575", "nucleo_u575zi_q", 0, 0, true),
    ("WB55", "nucleo_wb55rg", 32, 0, true),
    ("WL55", "nucleo_wl55jc", 0, 0, true),
];

fn stm32(plan: &Plan) -> Option<&'static (&'static str, &'static str, u32, u32, bool)> {
    STM32.iter().find(|s| plan.brain.chip.get(5..).is_some_and(|c| c.starts_with(s.0)))
}

/// The board of Zephyr that the overlay goes onto, or nothing if it has none with this processor.
pub fn board(plan: &Plan) -> Option<&'static str> {
    Some(match plan.brain.family {
        Family::Rp { is_new: false } => "rpi_pico",
        Family::Rp { .. } => "rpi_pico2/rp2350a/m33_0",
        Family::Nrf { is_large: true } => "nrf52840dk/nrf52840",
        Family::Nrf { .. } => "nrf52dk/nrf52832",
        Family::Esp(kind) => match kind {
            Esp::First => "esp32_devkitc/esp32/procpu",
            Esp::S2 => "esp32s2_devkitc",
            Esp::S3 => "esp32s3_devkitc/esp32s3/procpu",
            Esp::C2 => "esp8684_devkitm",
            Esp::C3 => "esp32c3_devkitc",
            Esp::C6 => "esp32c6_devkitc/esp32c6/hpcore",
            Esp::H2 => "esp32h2_devkitm",
        },
        Family::Stm32 => stm32(plan)?.1,
        Family::Atmega328 => return None,
    })
}

fn at(plan: &Plan, pin: Pin) -> String {
    let n = pin.0;
    match plan.brain.family {
        Family::Rp { .. } => format!("&gpio0 {n}"),
        Family::Stm32 => format!("&gpio{} {}", char::from(b'a' + (n / 16) as u8), n % 16),
        _ => format!("&gpio{} {}", n / 32, n % 32),
    }
}

fn pull(pull: Pull) -> &'static str {
    match pull {
        Pull::None => "",
        Pull::Up => " | GPIO_PULL_UP",
        Pull::Down => " | GPIO_PULL_DOWN",
    }
}

fn level(is_low: bool) -> &'static str {
    if is_low { "GPIO_ACTIVE_LOW" } else { "GPIO_ACTIVE_HIGH" }
}

/// `led-red` of `LED_RED`, as a property is called.
fn word(u: &Use) -> String {
    u.name.to_lowercase().replace('_', "-")
}

/// The label of an interface: `i2c0`.
fn bus(plan: &Plan, b: &Bus) -> String {
    if !b.which.is_empty() {
        return b.which.to_lowercase();
    }
    let place = plan.buses.iter().filter(|x| x.kind == b.kind).position(|x| x == b).unwrap_or(0);
    match (b.kind, plan.brain.family) {
        (Kind::I2c, _) => format!("i2c{place}"),
        (Kind::Spi, Family::Nrf { is_large }) => format!("spi{}", if is_large { 3 - place } else { 2 - place }),
        (Kind::Spi, _) => format!("spi{}", place + 2),
        _ if plan.console() == Some(b) => "uart0".to_owned(),
        _ => format!("uart{}", place.max(1)),
    }
}

/// How the pins of an interface are written for `pinctrl`: outputs, and those that listen.
fn lines(plan: &Plan, b: &Bus) -> [Vec<String>; 2] {
    let mut all = [Vec::new(), Vec::new()];
    let unit = bus(plan, b).to_uppercase();
    for (line, k) in &b.lines {
        let n = plan.uses[*k].pin.0;
        let is_in = matches!(line, Line::Miso | Line::Rx);
        let name = match (plan.brain.family, line) {
            (Family::Rp { .. }, l) => {
                let l = match l {
                    Line::Data => "SDA",
                    Line::Clock if b.kind == Kind::I2c => "SCL",
                    Line::Clock => "SCK",
                    Line::Mosi | Line::Tx => "TX",
                    Line::Miso | Line::Rx => "RX",
                    _ => continue,
                };
                format!("<{unit}_{l}_P{n}>")
            }
            (Family::Nrf { .. }, l) => {
                let l = match l {
                    Line::Data => "TWIM_SDA",
                    Line::Clock if b.kind == Kind::I2c => "TWIM_SCL",
                    Line::Clock => "SPIM_SCK",
                    Line::Mosi => "SPIM_MOSI",
                    Line::Miso => "SPIM_MISO",
                    Line::Tx => "UART_TX",
                    Line::Rx => "UART_RX",
                    _ => continue,
                };
                format!("<NRF_PSEL({l}, {}, {})>", n / 32, n % 32)
            }
            (Family::Stm32, l) => {
                let l = match l {
                    Line::Data => "sda",
                    Line::Clock if b.kind == Kind::I2c => "scl",
                    Line::Clock => "sck",
                    Line::Mosi => "mosi",
                    Line::Miso => "miso",
                    Line::Tx => "tx",
                    Line::Rx => "rx",
                    _ => continue,
                };
                let (unit, pin) = (unit.to_lowercase(), plan.brain.call(plan.uses[*k].pin).to_lowercase());
                if plan.brain.chip.get(5..7) == Some("F1") {
                    // The first kind says as well where a line was moved to.
                    let moved = match (unit.as_str(), pin.as_str()) {
                        ("spi1", "pa15" | "pb3" | "pb4" | "pb5") | ("i2c1", "pb8" | "pb9") | ("usart1", "pb6" | "pb7") => "_remap1",
                        ("usart2", "pd5" | "pd6") | ("usart3", "pc10" | "pc11") => "_remap1",
                        ("usart3", "pd8" | "pd9") => "_remap2",
                        _ => "",
                    };
                    format!("&{unit}_{l}{moved}{}_{pin}", if b.kind == Kind::Spi { "_master" } else { "" })
                } else {
                    format!("&{unit}_{l}_{pin}")
                }
            }
            (_, l) => {
                let unit = if b.kind == Kind::Spi { unit.replace("SPI", "SPIM") } else { unit.clone() };
                let l = match l {
                    Line::Data => "SDA",
                    Line::Clock if b.kind == Kind::I2c => "SCL",
                    Line::Clock => "SCLK",
                    Line::Mosi => "MOSI",
                    Line::Miso => "MISO",
                    Line::Tx => "TX",
                    Line::Rx => "RX",
                    _ => continue,
                };
                format!("<{unit}_{l}_GPIO{n}>")
            }
        };
        all[usize::from(is_in)].push(name);
    }
    all
}

/// Whether messages go over USB because no serial port leads anywhere.
/// Zephyr's boards for these have nothing at the USB pins, and the clock for it takes more than a line.
const NO_USB: &[&str] = &["F446", "F401R", "F401V", "F401Z", "F411R", "F411V", "F303", "L152", "L476"];
/// And for these neither, but the chip has a clock of its own for it.
const OWN_USB: &[&str] = &["G431", "G474", "L432", "L433", "L452", "L053", "L073", "F072"];

fn says_by_usb(plan: &Plan) -> bool {
    plan.has_usb && plan.console().is_none() && !plan.brain.family.is_esp() && !is_one_of(plan, NO_USB)
}

fn is_one_of(plan: &Plan, chips: &[&str]) -> bool {
    plan.brain.family == Family::Stm32 && plan.brain.chip.get(5..).is_some_and(|c| chips.iter().any(|n| c.starts_with(n)))
}

fn part(d: &Device) -> Option<&'static (&'static str, &'static str, &'static str)> {
    PARTS.iter().find(|p| d.names.split(|c: char| c.is_whitespace() || c == ':').any(|n| n.starts_with(p.0)))
}

/// The colours of these need long lists of numbers that only the maker of the glass knows.
fn wants_gamma(d: &Device) -> bool {
    ["ST7735", "ST7796", "TFT-1.8"].iter().any(|n| d.names.contains(n))
}

/// `app.overlay`
pub fn overlay(plan: &Plan, name: &str) -> String {
    let mut p = Pen::default();
    let base = board(plan).unwrap_or("");
    p.line("/*");
    p.line(format!(" * {name}: the pins of {} ({}) and what is connected to them, for Zephyr.", plan.brain.reference, plan.brain.name));
    p.line(format!(" * {}", NOTE[0]));
    p.line(" * Put what is yours into a second overlay.");
    p.line(" *");
    p.line(format!(" * west build -b {base} YOUR_PROGRAM -- -DEXTRA_DTC_OVERLAY_FILE=$PWD/app.overlay -DEXTRA_CONF_FILE=$PWD/board.conf"));
    p.line(" */");
    p.line("#include <zephyr/dt-bindings/gpio/gpio.h>");
    p.line("#include <zephyr/dt-bindings/input/input-event-codes.h>");
    p.line("#include <zephyr/dt-bindings/adc/adc.h>");
    if plan.uses.iter().any(|u| matches!(u.job, Job::Voltage { .. })) && matches!(plan.brain.family, Family::Nrf { .. }) {
        p.line("#include <zephyr/dt-bindings/adc/nrf-saadc.h>");
    }
    if plan.uses.iter().any(|u| matches!(u.job, Job::Pixels { .. })) {
        p.line("#include <zephyr/dt-bindings/led/led.h>");
    }
    p.line("");
    root(&mut p, plan);
    for b in &plan.buses {
        interface(&mut p, plan, b);
    }
    voltages(&mut p, plan);
    clocks(&mut p, plan);
    if says_by_usb(plan) {
        p.line("");
        let is_own = is_one_of(plan, OWN_USB);
        if is_own {
            if !plan.brain.chip.contains("F072") {
                node(&mut p, "&clk_hsi48", |p| p.line("status = \"okay\";"));
                p.line("");
            }
            node(&mut p, "zephyr_udc0: &usb", |p| {
                p.line("pinctrl-0 = <&usb_dm_pa11 &usb_dp_pa12>;");
                p.line("pinctrl-names = \"default\";");
                p.line("status = \"okay\";");
            });
            p.line("");
        }
        node(&mut p, "&zephyr_udc0", |p| node(p, "usb_serial: usb_serial", |p| p.line("compatible = \"zephyr,cdc-acm-uart\";")));
    }
    p.text
}

/// The board of Zephyr has crystals that this one may not have. It would wait for them forever.
fn clocks(p: &mut Pen, plan: &Plan) {
    if matches!(plan.brain.family, Family::Nrf { .. }) && !plan.has_watch {
        p.line("");
        p.line("/* No watch crystal here, so the clock inside of the chip has to do. */");
        node(p, "&lfclk", |p| p.line("k32src = \"rc\";"));
        return;
    }
    let Some(&(chip, _, usual, divided, has_watch)) = stm32(plan).filter(|_| plan.brain.family == Family::Stm32) else { return };
    if has_watch && !plan.has_watch {
        p.line("");
        p.line("/* There is no watch crystal here. */");
        node(p, "&clk_lse", |p| p.line("status = \"disabled\";"));
        if chip == "U575" {
            node(p, "&clk_msis", |p| p.line("/delete-property/ msi-pll-mode;"));
        }
        if !matches!(chip, "G431" | "L476") {
            node(p, "&rtc", |p| p.line("status = \"disabled\";"));
        }
    }
    let own = plan.quartz.map(|hz| (hz / 1e6).round() as u32);
    if usual == 0 || own == Some(usual) && !matches!(chip.as_bytes()[0], b'F' | b'L' | b'H') {
        return;
    }
    let after = |mhz: u32| (divided > 0 && divided * mhz % usual == 0).then(|| divided * mhz / usual);
    p.line("");
    let more: &[&str] = match chip {
        "H743" | "H563" => &["&fdcan1", "&pll2"],
        "F407" => &["&i2s3", "&plli2s"],
        _ => &[],
    };
    if own != Some(usual) && !more.is_empty() {
        p.line("/* What else of the board of Zephyr goes by its crystal. */");
        for m in more {
            node(p, m, |p| p.line("status = \"disabled\";"));
        }
    }
    if let Some(own) = own.filter(|own| *own == usual || after(*own).is_some()) {
        p.line(format!("/* The crystal here has {own} MHz. */"));
        node(p, "&clk_hse", |p| {
            p.line("/delete-property/ hse-bypass;");
            p.line(format!("clock-frequency = <{own}000000>;"));
        });
        if let Some(by) = after(own).filter(|_| own != usual) {
            node(p, "&pll", |p| p.line(format!("div-m = <{by}>;")));
        }
        return;
    }
    let inner = match chip.get(..2) {
        Some("F0" | "F1" | "F3") => 8,
        Some("H7" | "H5") => 64,
        Some("C0") => 48,
        _ => 16,
    };
    p.line(match own {
        None => "/* There is no crystal here, so the clock inside of the chip has to do. */".to_owned(),
        Some(own) => format!("/* The speed that Zephyr wants can't be made from {own} MHz, so the clock inside of the chip has to do. */"),
    });
    node(p, "&clk_hsi", |p| p.line("status = \"okay\";"));
    if let Some(by) = after(inner) {
        node(p, "&pll", |p| {
            p.line("clocks = <&clk_hsi>;");
            p.line(format!("div-m = <{by}>;"));
        });
    } else {
        if !matches!(chip, "C031" | "WB55") {
            node(p, "&pll", |p| p.line("status = \"disabled\";"));
        }
        node(p, "&rcc", |p| {
            p.line("clocks = <&clk_hsi>;");
            p.line(format!("clock-frequency = <{inner}000000>;"));
        });
    }
    node(p, "&clk_hse", |p| p.line("status = \"disabled\";"));
}

fn node(p: &mut Pen, head: impl AsRef<str>, f: impl FnOnce(&mut Pen)) {
    p.line(format!("{} {{", head.as_ref()));
    p.into(f);
    p.line("};");
}

fn root(p: &mut Pen, plan: &Plan) {
    let lights: Vec<&Use> = plan.uses.iter().filter(|u| matches!(u.job, Job::Light { .. })).collect();
    let buttons: Vec<&Use> = plan.uses.iter().filter(|u| matches!(u.job, Job::Button { .. })).collect();
    let shown = plan.devices.iter().find(|d| screen(plan, d).is_some() && !wants_gamma(d));
    node(p, "/", |p| {
        node(p, "chosen", |p| {
            let console = plan.console().map(|b| bus(plan, b)).or(says_by_usb(plan).then(|| "usb_serial".to_owned()));
            if let Some(c) = console {
                p.line(format!("zephyr,console = &{c};"));
                p.line(format!("zephyr,shell-uart = &{c};"));
            }
            if let Some(d) = shown {
                p.line(format!("zephyr,display = &{};", crate::pen::small(d)));
            }
        });
        if !lights.is_empty() || !buttons.is_empty() {
            p.line("");
            p.line("/* The names that the examples of Zephyr go by. */");
            node(p, "aliases", |p| {
                lights.iter().enumerate().for_each(|(k, u)| p.line(format!("led{k} = &board_{};", u.name.to_lowercase())));
                buttons.iter().enumerate().for_each(|(k, u)| p.line(format!("sw{k} = &board_{};", u.name.to_lowercase())));
            });
        }
        if !lights.is_empty() {
            p.line("");
            node(p, "board_lights", |p| {
                p.line("compatible = \"gpio-leds\";");
                for u in &lights {
                    let Job::Light { is_low } = u.job else { continue };
                    p.line(format!("/* {} */", about(plan, u)));
                    node(p, format!("board_{0}: board_{0}", u.name.to_lowercase()), |p| {
                        p.line(format!("gpios = <{} {}>;", at(plan, u.pin), level(is_low)));
                        p.line(format!("label = \"{}\";", u.name));
                    });
                }
            });
        }
        if !buttons.is_empty() {
            p.line("");
            node(p, "board_buttons", |p| {
                p.line("compatible = \"gpio-keys\";");
                for (k, u) in buttons.iter().enumerate() {
                    let Job::Button { is_low, pull: own } = u.job else { continue };
                    p.line(format!("/* {} */", about(plan, u)));
                    node(p, format!("board_{0}: board_{0}", u.name.to_lowercase()), |p| {
                        p.line(format!("gpios = <{} ({}{})>;", at(plan, u.pin), level(is_low), pull(own)));
                        p.line(format!("label = \"{}\";", u.name));
                        p.line(format!("zephyr,code = <INPUT_KEY_{}>;", k % 10));
                    });
                }
            });
        }
        let others: Vec<&Use> = plan
            .uses
            .iter()
            .filter(|u| matches!(u.job, Job::Output { .. } | Job::Input { .. } | Job::Voltage { .. }))
            .collect();
        if !others.is_empty() {
            p.line("");
            p.line("/* For DT_PATH(zephyr_user): GPIO_DT_SPEC_GET and ADC_DT_SPEC_GET_BY_NAME. */");
            node(p, "zephyr,user", |p| {
                let (mut channels, mut names) = (Vec::new(), Vec::new());
                for (u, node, k) in measured(plan) {
                    p.line(format!("/* {} */", about(plan, u)));
                    channels.push(format!("<&{node} {k}>"));
                    names.push(format!("\"{}\"", word(u)));
                }
                if !channels.is_empty() {
                    p.line(format!("io-channels = {};", channels.join(", ")));
                    p.line(format!("io-channel-names = {};", names.join(", ")));
                }
                for u in others {
                    let flags = match u.job {
                        Job::Output { is_high } => level(is_high).to_owned(),
                        Job::Input { pull: own } => format!("({}{})", level(false), pull(own)),
                        _ => continue,
                    };
                    p.line(format!("/* {} */", about(plan, u)));
                    p.line(format!("{}-gpios = <{} {flags}>;", word(u), at(plan, u.pin)));
                }
            });
        }
        for d in plan.devices.iter().filter(|d| plan.bus(d).kind == Kind::Spi) {
            if let Some((Display::Colour { .. }, size)) = screen(plan, d) {
                p.line("");
                colour(p, plan, d, size);
            }
        }
        for u in &plan.uses {
            if let Job::Pixels { count, is_red_first } = u.job {
                p.line("");
                pixels(p, plan, u, count, is_red_first);
            }
        }
    });
}

fn pixels(p: &mut Pen, plan: &Plan, u: &Use, count: usize, is_red_first: bool) {
    p.line(format!("/* {} */", about(plan, u)));
    if plan.brain.family.is_esp() {
        p.line("/* On this chip Zephyr drives colour lamps over SPI or I2S only, so it isn't set up here. */");
        return;
    }
    node(p, format!("board_{0}: board_{0}", u.name.to_lowercase()), |p| {
        p.line("compatible = \"worldsemi,ws2812-gpio\";");
        p.line(format!("gpios = <{} GPIO_ACTIVE_HIGH>;", at(plan, u.pin)));
        p.line(format!("chain-length = <{count}>;"));
        let order = if is_red_first { "RED> , <LED_COLOR_ID_GREEN" } else { "GREEN>, <LED_COLOR_ID_RED" };
        p.line(format!("color-mapping = <LED_COLOR_ID_{}>, <LED_COLOR_ID_BLUE>;", order.replace("> ,", ">,")));
    });
}

/// The converter and channel of each measured pin, as Zephyr counts them.
fn measured(plan: &Plan) -> impl Iterator<Item = (&Use, String, u8)> {
    let family = plan.brain.family;
    plan.uses.iter().filter_map(move |u| match u.job {
        Job::Voltage { unit, channel, .. } => {
            let node = match family {
                Family::Stm32 => format!("adc{unit}"),
                Family::Esp(_) => format!("adc{}", unit.max(1) - 1),
                _ => "adc".to_owned(),
            };
            Some((u, node, channel))
        }
        _ => None,
    })
}

/// How fast a converter of an STM32 goes. That is set for a group of them, and not every board of Zephyr does so.
fn divider(p: &mut Pen, plan: &Plan, converter: &str) {
    let kind = plan.brain.chip.get(5..7).unwrap_or_default();
    let number = converter.trim_start_matches("adc");
    let (group, by, is_told) = match (kind, number) {
        ("F0" | "G0" | "C0" | "L0" | "WB", _) => ("adc1", 4, true),
        ("L1", _) => ("adc1", 4, false),
        ("F1", "1" | "2") => ("adc12", 0, false),
        ("F4" | "F7", _) => ("adc123", 4, false),
        ("L4", _) => ("adc123", 4, true),
        ("F3" | "G4" | "H5" | "H7", "1" | "2") => ("adc12", 4, true),
        ("G4", _) => ("adc345", 4, true),
        ("H7" | "F1", "3") => ("adc3", if kind == "H7" { 4 } else { 0 }, kind == "H7"),
        _ => return,
    };
    node(p, format!("&{group}_common"), |p| {
        p.line("status = \"okay\";");
        if by > 0 {
            p.line(format!("st,adc-prescaler = <{by}>;"));
        }
        if is_told {
            p.line("st,adc-clock-source = \"SYNC\";");
        }
    });
}

fn voltages(p: &mut Pen, plan: &Plan) {
    let mut nodes: Vec<String> = measured(plan).map(|m| m.1).collect();
    nodes.sort();
    nodes.dedup();
    let family = plan.brain.family;
    for n in nodes {
        let own: Vec<(&Use, u8)> = measured(plan).filter(|m| m.1 == n).map(|m| (m.0, m.2)).collect();
        if matches!(family, Family::Rp { .. }) {
            p.line("");
            node(p, "&pinctrl", |p| {
                node(p, format!("board_{n}: board_{n}"), |p| {
                    node(p, "group1", |p| {
                        let all: Vec<String> = own.iter().map(|(u, k)| format!("<ADC_CH{k}_P{}>", u.pin.0)).collect();
                        p.line(format!("pinmux = {};", all.join(", ")));
                        p.line("input-enable;");
                    });
                });
            });
        }
        p.line("");
        node(p, format!("&{n}"), |p| {
            p.line("status = \"okay\";");
            p.line("#address-cells = <1>;");
            p.line("#size-cells = <0>;");
            match family {
                Family::Rp { .. } => {
                    p.line(format!("pinctrl-0 = <&board_{n}>;"));
                    p.line("pinctrl-names = \"default\";");
                }
                Family::Stm32 => {
                    let line = match plan.brain.chip.get(5..7) {
                        Some("F0" | "L0" | "L1") => "adc_in".to_owned(),
                        Some("H5" | "H7") => format!("{n}_inp"),
                        _ => format!("{n}_in"),
                    };
                    let all: Vec<String> = own.iter().map(|(u, k)| format!("&{line}{k}_{}", plan.brain.call(u.pin).to_lowercase())).collect();
                    p.line(format!("pinctrl-0 = <{}>;", all.join(" ")));
                    p.line("pinctrl-names = \"default\";");
                }
                _ => {}
            }
            for (u, k) in &own {
                p.line(format!("/* {} */", u.name));
                node(p, format!("channel@{k}"), |p| {
                    p.line(format!("reg = <{k}>;"));
                    let gain = match family {
                        Family::Nrf { .. } => "1_6",
                        Family::Esp(_) => "1_4",
                        _ => "1",
                    };
                    p.line(format!("zephyr,gain = \"ADC_GAIN_{gain}\";"));
                    p.line("zephyr,reference = \"ADC_REF_INTERNAL\";");
                    p.line("zephyr,acquisition-time = <ADC_ACQ_TIME_DEFAULT>;");
                    if matches!(family, Family::Nrf { .. }) {
                        p.line(format!("zephyr,input-positive = <NRF_SAADC_AIN{k}>;"));
                    }
                    p.line("zephyr,resolution = <12>;");
                });
            }
        });
        if family == Family::Stm32 {
            divider(p, plan, &n);
        }
    }
}

fn interface(p: &mut Pen, plan: &Plan, b: &Bus) {
    let (name, [outs, ins]) = (bus(plan, b), lines(plan, b));
    let family = plan.brain.family;
    p.line("");
    let own = format!("board_{name}");
    match family {
        Family::Stm32 => {}
        Family::Nrf { .. } => node(p, "&pinctrl", |p| {
            let all = [outs.as_slice(), ins.as_slice()].concat().join(", ");
            node(p, format!("{own}: {own}"), |p| node(p, "group1", |p| p.line(format!("psels = {all};"))));
            node(p, format!("{own}_sleep: {own}_sleep"), |p| {
                node(p, "group1", |p| {
                    p.line(format!("psels = {all};"));
                    p.line("low-power-enable;");
                });
            });
        }),
        _ => node(p, "&pinctrl", |p| {
            node(p, format!("{own}: {own}"), |p| {
                if !outs.is_empty() {
                    node(p, "group1", |p| {
                        p.line(format!("pinmux = {};", outs.join(", ")));
                        match (b.kind, family) {
                            (Kind::I2c, Family::Rp { .. }) => {
                                p.line("input-enable;");
                                p.line("input-schmitt-enable;");
                            }
                            (Kind::I2c, _) => {
                                p.line("bias-pull-up;");
                                p.line("drive-open-drain;");
                                p.line("output-high;");
                            }
                            _ => {}
                        }
                    });
                }
                if !ins.is_empty() {
                    node(p, "group2", |p| {
                        p.line(format!("pinmux = {};", ins.join(", ")));
                        p.line(if family.is_esp() { "bias-pull-up;" } else { "input-enable;" });
                    });
                }
            });
        }),
    }
    let on_it: Vec<&Device> = plan.devices.iter().filter(|d| plan.bus(d) == b).collect();
    node(p, format!("&{name}"), |p| {
        p.line("status = \"okay\";");
        match family {
            Family::Stm32 => {
                let all = [outs.as_slice(), ins.as_slice()].concat();
                p.line(format!("pinctrl-0 = <{}>;", all.join(" ")));
                p.line("pinctrl-names = \"default\";");
            }
            Family::Nrf { .. } => {
                match b.kind {
                    Kind::I2c => p.line("compatible = \"nordic,nrf-twim\";"),
                    Kind::Spi => p.line("compatible = \"nordic,nrf-spim\";"),
                    _ => {}
                }
                p.line(format!("pinctrl-0 = <&{own}>;"));
                p.line(format!("pinctrl-1 = <&{own}_sleep>;"));
                p.line("pinctrl-names = \"default\", \"sleep\";");
            }
            _ => {
                p.line(format!("pinctrl-0 = <&{own}>;"));
                p.line("pinctrl-names = \"default\";");
            }
        }
        if b.kind == Kind::Uart {
            p.line("current-speed = <115200>;");
            return;
        }
        if b.kind == Kind::I2c {
            p.line("clock-frequency = <100000>;");
        } else {
            let all: Vec<String> = on_it
                .iter()
                .filter_map(|d| d.select)
                .map(|k| format!("<{} GPIO_ACTIVE_LOW>", at(plan, plan.uses[k].pin)))
                .collect();
            if !all.is_empty() {
                p.line(format!("cs-gpios = {};", all.join(", ")));
            }
        }
        p.line("#address-cells = <1>;");
        p.line("#size-cells = <0>;");
        for d in &on_it {
            p.line("");
            device(p, plan, b, d, &on_it);
        }
    });
}

fn device(p: &mut Pen, plan: &Plan, b: &Bus, d: &Device, on_it: &[&Device]) {
    let (label, title) = (crate::pen::small(d), format!("{} {}", d.reference, d.value));
    let place = match b.kind {
        Kind::I2c => match d.address {
            Some(a) => format!("{a:x}"),
            None => return p.line(format!("/* {title}: its address isn't known. */")),
        },
        _ => on_it.iter().filter(|x| x.select.is_some()).position(|x| x == &d).unwrap_or(0).to_string(),
    };
    let reg = if b.kind == Kind::I2c { format!("reg = <0x{place}>;") } else { format!("reg = <{place}>;") };
    if let Some((display, [width, height])) = screen(plan, d) {
        let Display::Mono { from, .. } = display else {
            return p.line(format!("/* {title} is described above. */"));
        };
        let names = d.names.as_str();
        let kind = ["SSD1309", "SSD1315"].iter().find(|n| names.contains(**n)).map_or("SSD1306", |n| n);
        let kind = if *from > 0 { "sinowealth,sh1106".to_owned() } else { format!("solomon,{}", kind.to_lowercase()) };
        p.line(format!("/* {title} */"));
        return node(p, format!("{label}: display@{place}"), |p| {
            p.line(format!("compatible = \"{kind}\";"));
            p.line(&reg);
            if b.kind == Kind::Spi {
                p.line("spi-max-frequency = <8000000>;");
                d.which.iter().for_each(|k| p.line(format!("data-cmd-gpios = <{} GPIO_ACTIVE_HIGH>;", at(plan, plan.uses[*k].pin))));
            }
            d.reset.iter().for_each(|k| p.line(format!("reset-gpios = <{} GPIO_ACTIVE_LOW>;", at(plan, plan.uses[*k].pin))));
            p.line(format!("width = <{width}>;"));
            p.line(format!("height = <{height}>;"));
            p.line(format!("segment-offset = <{from}>;"));
            p.line("page-offset = <0>;");
            p.line("display-offset = <0>;");
            p.line(format!("multiplex-ratio = <{}>;", height - 1));
            p.line("segment-remap;");
            p.line("com-invdir;");
            if height == 32 {
                p.line("com-sequential;");
            }
            p.line("prechargep = <0x22>;");
        });
    }
    let flash = d.part.is_some_and(|x| x.about.contains("flash"));
    if flash && b.kind == Kind::Spi {
        p.line(format!("/* {title}: its number (jedec-id) and size are in its data sheet. */"));
        return;
    }
    if d.names.contains("DS3231") && b.kind == Kind::I2c {
        p.line(format!("/* {title} */"));
        return node(p, format!("{label}: ds3231@{place}"), |p| {
            p.line("compatible = \"maxim,ds3231-mfd\";");
            p.line(&reg);
            node(p, format!("{label}_clock: rtc"), |p| p.line("compatible = \"maxim,ds3231-rtc\";"));
            node(p, format!("{label}_warmth: temperature"), |p| p.line("compatible = \"maxim,ds3231-sensor\";"));
        });
    }
    match part(d) {
        Some((_, kind, more)) => {
            p.line(format!("/* {title} */"));
            let name = kind.split(',').next_back().unwrap_or(kind);
            node(p, format!("{label}: {name}@{place}"), |p| {
                p.line(format!("compatible = \"{kind}\";"));
                p.line(&reg);
                if b.kind == Kind::Spi {
                    p.line("spi-max-frequency = <1000000>;");
                }
                more.split_inclusive(';').for_each(|m| p.line(m.trim()));
            });
        }
        None => {
            let there = if b.kind == Kind::I2c { format!(" It is at 0x{place}.") } else { String::new() };
            p.line(format!("/* {title}: no driver of Zephyr is known here.{there} */"));
        }
    }
}

fn colour(p: &mut Pen, plan: &Plan, d: &Device, [width, height]: [usize; 2]) {
    let (label, b) = (crate::pen::small(d), plan.bus(d));
    let kind = [("ILI9488", "ilitek,ili9488"), ("ST7789", "sitronix,st7789v"), ("GC9A01", "galaxycore,gc9x01x")]
        .iter()
        .find(|k| d.names.contains(k.0))
        .map_or("ilitek,ili9341", |k| k.1);
    if wants_gamma(d) {
        return p.line(format!("/* {} {}: Zephyr wants its gamma curves, which its seller has to give. */", d.reference, d.value));
    }
    let place = plan.devices.iter().filter(|x| plan.bus(x) == b && x.select.is_some()).position(|x| x == d).unwrap_or(0);
    p.line(format!("/* {} {} */", d.reference, d.value));
    node(p, format!("{label}_lines: {label}_lines"), |p| {
        p.line("compatible = \"zephyr,mipi-dbi-spi\";");
        p.line(format!("spi-dev = <&{}>;", bus(plan, b)));
        let gpio = |k: usize, flag: &str| format!("<{} {flag}>", at(plan, plan.uses[k].pin));
        d.which.iter().for_each(|k| p.line(format!("dc-gpios = {};", gpio(*k, "GPIO_ACTIVE_HIGH"))));
        d.reset.iter().for_each(|k| p.line(format!("reset-gpios = {};", gpio(*k, "GPIO_ACTIVE_LOW"))));
        p.line("write-only;");
        p.line("#address-cells = <1>;");
        p.line("#size-cells = <0>;");
        node(p, format!("{label}: display@{place}"), |p| {
            p.line(format!("compatible = \"{kind}\";"));
            p.line(format!("reg = <{place}>;"));
            p.line("mipi-max-frequency = <8000000>;");
            p.line("mipi-mode = \"MIPI_DBI_MODE_SPI_4WIRE\";");
            p.line(format!("width = <{width}>;"));
            p.line(format!("height = <{height}>;"));
            if kind.starts_with("sitronix") {
                p.line("x-offset = <0>;");
                p.line("y-offset = <0>;");
            } else {
                p.line("pixel-format = \"rgb565\";");
            }
        });
    });
}

/// `board.conf`: the drivers that a program needs for it.
pub fn drivers(plan: &Plan) -> String {
    let mut all = vec!["GPIO"];
    let has = |kind| plan.buses.iter().any(|b| b.kind == kind);
    let has_job = |f: fn(&Job) -> bool| plan.uses.iter().any(|u| f(&u.job));
    if has(Kind::I2c) {
        all.push("I2C");
    }
    if has(Kind::Spi) {
        all.push("SPI");
    }
    if has_job(|j| matches!(j, Job::Voltage { .. })) {
        all.push("ADC");
    }
    if plan.console().is_some() || says_by_usb(plan) || plan.has_usb {
        all.extend(["SERIAL", "CONSOLE", "UART_CONSOLE"]);
    }
    if plan.devices.iter().any(|d| part(d).is_some_and(|p| !p.2.contains("cells") && p.1 != "nxp,pcf8563")) {
        all.push("SENSOR");
    }
    if plan.devices.iter().any(|d| screen(plan, d).is_some() && !wants_gamma(d)) {
        all.push("DISPLAY");
    }
    if says_by_usb(plan) {
        all.extend(["UART_LINE_CTRL", "USB_DEVICE_STACK_NEXT", "CDC_ACM_SERIAL_INITIALIZE_AT_BOOT"]);
    }
    let mut p = Pen::default();
    p.line(format!("# {}", NOTE[0]));
    all.iter().for_each(|a| p.line(format!("CONFIG_{a}=y")));
    p.text
}
