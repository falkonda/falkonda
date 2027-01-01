//! Symbols. Pins have the same numbers, kinds and places as those of KiCad with the
//! same name, or the wires of a schematic would end beside them. What is drawn between them is our own.

mod connector;
mod device;
mod figures;
mod generic;
mod named;
mod power;
mod sign;
mod switch;
mod table;

/// A library of symbols.
#[derive(Clone, Debug)]
pub struct Symbols {
    pub name: &'static str,
    pub description: &'static str,
    /// Name and file.
    pub symbols: Vec<(String, String)>,
}

/// All of them, by name.
pub fn symbols() -> Vec<Symbols> {
    use generic::Extra;
    vec![
        Symbols {
            name: "4xxx",
            description: "Logic chips of the 4000 family",
            symbols: table::read(include_str!("logic_4000.txt")),
        },
        Symbols {
            name: "74xGxx",
            description: "Logic chips with one, two or three gates",
            symbols: table::read(include_str!("logic_single.txt")),
        },
        Symbols {
            name: "74xx",
            description: "Logic chips of the 7400 family",
            symbols: table::read(include_str!("logic_7400.txt")),
        },
        Symbols {
            name: "Amplifier_Operational",
            description: "Operational amplifiers by their order numbers",
            symbols: table::read(include_str!("amplifier_operational.txt")),
        },
        Symbols {
            name: "Comparator",
            description: "Comparators by their order numbers",
            symbols: table::read(include_str!("comparator.txt")),
        },
        Symbols {
            name: "Connector",
            description: "Connectors of every kind, jacks, holders for cards, buses, test points",
            symbols: connector::all(),
        },
        Symbols {
            name: "Connector_Generic",
            description: "Connectors of one and two rows",
            symbols: generic::all(Extra::None),
        },
        Symbols {
            name: "Connector_Generic_MountingPin",
            description: "Connectors of one and two rows with nails that can be connected",
            symbols: generic::all(Extra::Nails),
        },
        Symbols {
            name: "Connector_Generic_Shielded",
            description: "Connectors of one and two rows with a shield",
            symbols: generic::all(Extra::Shield),
        },
        Symbols {
            name: "Device",
            description: "Resistors, capacitors, coils, diodes, transistors and other parts without a maker",
            symbols: device::all(),
        },
        Symbols {
            name: "Diode",
            description: "Diodes by their order numbers, with what their data sheets say",
            symbols: named::read(include_str!("diode.txt")),
        },
        Symbols {
            name: "Diode_Bridge",
            description: "Bridge rectifiers by their order numbers",
            symbols: named::read(include_str!("diode_bridge.txt")),
        },
        Symbols {
            name: "Jumper",
            description: "Jumpers of pins and of solder",
            symbols: table::read(include_str!("jumper.txt")),
        },
        Symbols {
            name: "LED",
            description: "Light emitting diodes by their order numbers",
            symbols: named::read(include_str!("led.txt")),
        },
        Symbols {
            name: "Converter_DCDC",
            description: "Ready converters from one voltage to another",
            symbols: table::read(include_str!("converter_dcdc.txt")),
        },
        Symbols {
            name: "Converter_DCDC_Isolated",
            description: "Ready converters whose output is isolated from the input",
            symbols: table::read(include_str!("converter_dcdc_isolated.txt")),
        },
        Symbols {
            name: "Regulator_Switching",
            description: "Switching voltage regulators by their order numbers",
            symbols: table::read(include_str!("regulator_switching.txt")),
        },
        Symbols {
            name: "Converter_ACDC",
            description: "Ready supplies for the mains",
            symbols: table::read(include_str!("converter_acdc.txt")),
        },
        Symbols {
            name: "Reference_Voltage",
            description: "Voltage references by their order numbers",
            symbols: table::read(include_str!("reference_voltage.txt")),
        },
        Symbols {
            name: "Timer",
            description: "Timers and clocks by their order numbers",
            symbols: table::read(include_str!("timer.txt")),
        },
        Symbols {
            name: "Isolator",
            description: "Optocouplers and digital isolators",
            symbols: table::read(include_str!("isolator.txt")),
        },
        Symbols {
            name: "Relay",
            description: "Relays",
            symbols: table::read(include_str!("relay.txt")),
        },
        Symbols {
            name: "Amplifier_Audio",
            description: "Amplifiers for sound",
            symbols: table::read(include_str!("amplifier_audio.txt")),
        },
        Symbols {
            name: "CPU",
            description: "Processors",
            symbols: table::read(include_str!("cpu.txt")),
        },
        Symbols {
            name: "CPU_NXP_6800",
            description: "Processors, NXP 6800",
            symbols: table::read(include_str!("cpu_nxp_6800.txt")),
        },
        Symbols {
            name: "CPU_NXP_68000",
            description: "Processors, NXP 68000",
            symbols: table::read(include_str!("cpu_nxp_68000.txt")),
        },
        Symbols {
            name: "CPU_NXP_IMX",
            description: "Processors, NXP IMX",
            symbols: table::read(include_str!("cpu_nxp_imx.txt")),
        },
        Symbols {
            name: "CPU_PowerPC",
            description: "Processors, PowerPC",
            symbols: table::read(include_str!("cpu_powerpc.txt")),
        },
        Symbols {
            name: "DSP_AnalogDevices",
            description: "Signal processors by AnalogDevices",
            symbols: table::read(include_str!("dsp_analogdevices.txt")),
        },
        Symbols {
            name: "DSP_Freescale",
            description: "Signal processors by Freescale",
            symbols: table::read(include_str!("dsp_freescale.txt")),
        },
        Symbols {
            name: "DSP_Microchip_DSPIC33",
            description: "Signal processors by Microchip DSPIC33",
            symbols: table::read(include_str!("dsp_microchip_dspic33.txt")),
        },
        Symbols {
            name: "DSP_Motorola",
            description: "Signal processors by Motorola",
            symbols: table::read(include_str!("dsp_motorola.txt")),
        },
        Symbols {
            name: "DSP_Texas",
            description: "Signal processors by Texas",
            symbols: table::read(include_str!("dsp_texas.txt")),
        },
        Symbols {
            name: "MCU_AnalogDevices",
            description: "Microcontrollers by AnalogDevices",
            symbols: table::read(include_str!("mcu_analogdevices.txt")),
        },
        Symbols {
            name: "MCU_Cypress",
            description: "Microcontrollers by Cypress",
            symbols: table::read(include_str!("mcu_cypress.txt")),
        },
        Symbols {
            name: "MCU_Dialog",
            description: "Microcontrollers by Dialog",
            symbols: table::read(include_str!("mcu_dialog.txt")),
        },
        Symbols {
            name: "MCU_Espressif",
            description: "Microcontrollers by Espressif",
            symbols: table::read(include_str!("mcu_espressif.txt")),
        },
        Symbols {
            name: "MCU_Intel",
            description: "Microcontrollers by Intel",
            symbols: table::read(include_str!("mcu_intel.txt")),
        },
        Symbols {
            name: "MCU_Microchip_8051",
            description: "Microcontrollers by Microchip, 8051",
            symbols: table::read(include_str!("mcu_microchip_8051.txt")),
        },
        Symbols {
            name: "MCU_Microchip_ATmega",
            description: "Microcontrollers by Microchip, ATmega",
            symbols: table::read(include_str!("mcu_microchip_atmega.txt")),
        },
        Symbols {
            name: "MCU_Microchip_ATtiny",
            description: "Microcontrollers by Microchip, ATtiny",
            symbols: table::read(include_str!("mcu_microchip_attiny.txt")),
        },
        Symbols {
            name: "MCU_Microchip_AVR",
            description: "Microcontrollers by Microchip, AVR",
            symbols: table::read(include_str!("mcu_microchip_avr.txt")),
        },
        Symbols {
            name: "MCU_Microchip_AVR_Dx",
            description: "Microcontrollers by Microchip, AVR_Dx",
            symbols: table::read(include_str!("mcu_microchip_avr_dx.txt")),
        },
        Symbols {
            name: "MCU_Microchip_PIC10",
            description: "Microcontrollers by Microchip, PIC10",
            symbols: table::read(include_str!("mcu_microchip_pic10.txt")),
        },
        Symbols {
            name: "MCU_Microchip_PIC12",
            description: "Microcontrollers by Microchip, PIC12",
            symbols: table::read(include_str!("mcu_microchip_pic12.txt")),
        },
        Symbols {
            name: "MCU_Microchip_PIC16",
            description: "Microcontrollers by Microchip, PIC16",
            symbols: table::read(include_str!("mcu_microchip_pic16.txt")),
        },
        Symbols {
            name: "MCU_Microchip_PIC18",
            description: "Microcontrollers by Microchip, PIC18",
            symbols: table::read(include_str!("mcu_microchip_pic18.txt")),
        },
        Symbols {
            name: "MCU_Microchip_PIC24",
            description: "Microcontrollers by Microchip, PIC24",
            symbols: table::read(include_str!("mcu_microchip_pic24.txt")),
        },
        Symbols {
            name: "MCU_Microchip_PIC32",
            description: "Microcontrollers by Microchip, PIC32",
            symbols: table::read(include_str!("mcu_microchip_pic32.txt")),
        },
        Symbols {
            name: "MCU_Microchip_SAMA",
            description: "Microcontrollers by Microchip, SAMA",
            symbols: table::read(include_str!("mcu_microchip_sama.txt")),
        },
        Symbols {
            name: "MCU_Microchip_SAMD",
            description: "Microcontrollers by Microchip, SAMD",
            symbols: table::read(include_str!("mcu_microchip_samd.txt")),
        },
        Symbols {
            name: "MCU_Microchip_SAME",
            description: "Microcontrollers by Microchip, SAME",
            symbols: table::read(include_str!("mcu_microchip_same.txt")),
        },
        Symbols {
            name: "MCU_Microchip_SAML",
            description: "Microcontrollers by Microchip, SAML",
            symbols: table::read(include_str!("mcu_microchip_saml.txt")),
        },
        Symbols {
            name: "MCU_Microchip_SAMV",
            description: "Microcontrollers by Microchip, SAMV",
            symbols: table::read(include_str!("mcu_microchip_samv.txt")),
        },
        Symbols {
            name: "MCU_Module",
            description: "Boards and modules with a processor",
            symbols: table::read(include_str!("mcu_module.txt")),
        },
        Symbols {
            name: "MCU_NXP_ColdFire",
            description: "Microcontrollers by NXP, ColdFire",
            symbols: table::read(include_str!("mcu_nxp_coldfire.txt")),
        },
        Symbols {
            name: "MCU_NXP_HC11",
            description: "Microcontrollers by NXP, HC11",
            symbols: table::read(include_str!("mcu_nxp_hc11.txt")),
        },
        Symbols {
            name: "MCU_NXP_HC12",
            description: "Microcontrollers by NXP, HC12",
            symbols: table::read(include_str!("mcu_nxp_hc12.txt")),
        },
        Symbols {
            name: "MCU_NXP_HCS12",
            description: "Microcontrollers by NXP, HCS12",
            symbols: table::read(include_str!("mcu_nxp_hcs12.txt")),
        },
        Symbols {
            name: "MCU_NXP_Kinetis",
            description: "Microcontrollers by NXP, Kinetis",
            symbols: table::read(include_str!("mcu_nxp_kinetis.txt")),
        },
        Symbols {
            name: "MCU_NXP_LPC",
            description: "Microcontrollers by NXP, LPC",
            symbols: table::read(include_str!("mcu_nxp_lpc.txt")),
        },
        Symbols {
            name: "MCU_NXP_MAC7100",
            description: "Microcontrollers by NXP, MAC7100",
            symbols: table::read(include_str!("mcu_nxp_mac7100.txt")),
        },
        Symbols {
            name: "MCU_NXP_MCore",
            description: "Microcontrollers by NXP, MCore",
            symbols: table::read(include_str!("mcu_nxp_mcore.txt")),
        },
        Symbols {
            name: "MCU_NXP_NTAG",
            description: "Microcontrollers by NXP, NTAG",
            symbols: table::read(include_str!("mcu_nxp_ntag.txt")),
        },
        Symbols {
            name: "MCU_NXP_S08",
            description: "Microcontrollers by NXP, S08",
            symbols: table::read(include_str!("mcu_nxp_s08.txt")),
        },
        Symbols {
            name: "MCU_Nordic",
            description: "Microcontrollers by Nordic",
            symbols: table::read(include_str!("mcu_nordic.txt")),
        },
        Symbols {
            name: "MCU_Parallax",
            description: "Microcontrollers by Parallax",
            symbols: table::read(include_str!("mcu_parallax.txt")),
        },
        Symbols {
            name: "MCU_Puya",
            description: "Microcontrollers by Puya",
            symbols: table::read(include_str!("mcu_puya.txt")),
        },
        Symbols {
            name: "MCU_RaspberryPi",
            description: "Microcontrollers by RaspberryPi",
            symbols: table::read(include_str!("mcu_raspberrypi.txt")),
        },
        Symbols {
            name: "MCU_Renesas_Synergy_S1",
            description: "Microcontrollers by Renesas Synergy S1",
            symbols: table::read(include_str!("mcu_renesas_synergy_s1.txt")),
        },
        Symbols {
            name: "MCU_STC",
            description: "Microcontrollers by STC",
            symbols: table::read(include_str!("mcu_stc.txt")),
        },
        Symbols {
            name: "MCU_ST_STM32C0",
            description: "Microcontrollers by ST, STM32C0",
            symbols: table::read(include_str!("mcu_st_stm32c0.txt")),
        },
        Symbols {
            name: "MCU_ST_STM32F0",
            description: "Microcontrollers by ST, STM32F0",
            symbols: table::read(include_str!("mcu_st_stm32f0.txt")),
        },
        Symbols {
            name: "MCU_ST_STM32F1",
            description: "Microcontrollers by ST, STM32F1",
            symbols: table::read(include_str!("mcu_st_stm32f1.txt")),
        },
        Symbols {
            name: "MCU_ST_STM32F2",
            description: "Microcontrollers by ST, STM32F2",
            symbols: table::read(include_str!("mcu_st_stm32f2.txt")),
        },
        Symbols {
            name: "MCU_ST_STM32F3",
            description: "Microcontrollers by ST, STM32F3",
            symbols: table::read(include_str!("mcu_st_stm32f3.txt")),
        },
        Symbols {
            name: "MCU_ST_STM32F4",
            description: "Microcontrollers by ST, STM32F4",
            symbols: table::read(include_str!("mcu_st_stm32f4.txt")),
        },
        Symbols {
            name: "MCU_ST_STM32F7",
            description: "Microcontrollers by ST, STM32F7",
            symbols: table::read(include_str!("mcu_st_stm32f7.txt")),
        },
        Symbols {
            name: "MCU_ST_STM32G0",
            description: "Microcontrollers by ST, STM32G0",
            symbols: table::read(include_str!("mcu_st_stm32g0.txt")),
        },
        Symbols {
            name: "MCU_ST_STM32G4",
            description: "Microcontrollers by ST, STM32G4",
            symbols: table::read(include_str!("mcu_st_stm32g4.txt")),
        },
        Symbols {
            name: "MCU_ST_STM32H5",
            description: "Microcontrollers by ST, STM32H5",
            symbols: table::read(include_str!("mcu_st_stm32h5.txt")),
        },
        Symbols {
            name: "MCU_ST_STM32H7",
            description: "Microcontrollers by ST, STM32H7",
            symbols: table::read(include_str!("mcu_st_stm32h7.txt")),
        },
        Symbols {
            name: "MCU_ST_STM32L0",
            description: "Microcontrollers by ST, STM32L0",
            symbols: table::read(include_str!("mcu_st_stm32l0.txt")),
        },
        Symbols {
            name: "MCU_ST_STM32L1",
            description: "Microcontrollers by ST, STM32L1",
            symbols: table::read(include_str!("mcu_st_stm32l1.txt")),
        },
        Symbols {
            name: "MCU_ST_STM32L4",
            description: "Microcontrollers by ST, STM32L4",
            symbols: table::read(include_str!("mcu_st_stm32l4.txt")),
        },
        Symbols {
            name: "MCU_ST_STM32L5",
            description: "Microcontrollers by ST, STM32L5",
            symbols: table::read(include_str!("mcu_st_stm32l5.txt")),
        },
        Symbols {
            name: "MCU_ST_STM32MP1",
            description: "Microcontrollers by ST, STM32MP1",
            symbols: table::read(include_str!("mcu_st_stm32mp1.txt")),
        },
        Symbols {
            name: "MCU_ST_STM32U0",
            description: "Microcontrollers by ST, STM32U0",
            symbols: table::read(include_str!("mcu_st_stm32u0.txt")),
        },
        Symbols {
            name: "MCU_ST_STM32U5",
            description: "Microcontrollers by ST, STM32U5",
            symbols: table::read(include_str!("mcu_st_stm32u5.txt")),
        },
        Symbols {
            name: "MCU_ST_STM32WB",
            description: "Microcontrollers by ST, STM32WB",
            symbols: table::read(include_str!("mcu_st_stm32wb.txt")),
        },
        Symbols {
            name: "MCU_ST_STM32WL",
            description: "Microcontrollers by ST, STM32WL",
            symbols: table::read(include_str!("mcu_st_stm32wl.txt")),
        },
        Symbols {
            name: "MCU_ST_STM8",
            description: "Microcontrollers by ST, STM8",
            symbols: table::read(include_str!("mcu_st_stm8.txt")),
        },
        Symbols {
            name: "MCU_SiFive",
            description: "Microcontrollers by SiFive",
            symbols: table::read(include_str!("mcu_sifive.txt")),
        },
        Symbols {
            name: "MCU_SiliconLabs",
            description: "Microcontrollers by SiliconLabs",
            symbols: table::read(include_str!("mcu_siliconlabs.txt")),
        },
        Symbols {
            name: "MCU_Texas",
            description: "Microcontrollers by Texas Instruments",
            symbols: table::read(include_str!("mcu_texas.txt")),
        },
        Symbols {
            name: "MCU_Texas_MSP430",
            description: "Microcontrollers by Texas Instruments, MSP430",
            symbols: table::read(include_str!("mcu_texas_msp430.txt")),
        },
        Symbols {
            name: "MCU_Texas_SimpleLink",
            description: "Microcontrollers by Texas Instruments, SimpleLink",
            symbols: table::read(include_str!("mcu_texas_simplelink.txt")),
        },
        Symbols {
            name: "MCU_Trident",
            description: "Microcontrollers by Trident",
            symbols: table::read(include_str!("mcu_trident.txt")),
        },
        Symbols {
            name: "MCU_WCH_RiscV",
            description: "Microcontrollers by WCH RiscV",
            symbols: table::read(include_str!("mcu_wch_riscv.txt")),
        },
        Symbols {
            name: "Power_Management",
            description: "Load switches, electronic fuses, hot swap, ideal diodes and other chips that lead supplies.",
            symbols: table::read(include_str!("power_management.txt")),
        },
        Symbols {
            name: "Power_Supervisor",
            description: "Chips that watch supplies and give the reset.",
            symbols: table::read(include_str!("power_supervisor.txt")),
        },
        Symbols {
            name: "Power_Protection",
            description: "Chips and diode arrays that keep sparks and surges from a circuit.",
            symbols: table::read(include_str!("power_protection.txt")),
        },
        Symbols {
            name: "Sensor_Current",
            description: "Sensors for current.",
            symbols: table::read(include_str!("sensor_current.txt")),
        },
        Symbols {
            name: "Driver_FET",
            description: "Drivers for the gates of transistors.",
            symbols: table::read(include_str!("driver_fet.txt")),
        },
        Symbols {
            name: "Analog_ADC",
            description: "Converters from a voltage to a number.",
            symbols: table::read(include_str!("analog_adc.txt")),
        },
        Symbols {
            name: "Analog_DAC",
            description: "Converters from a number to a voltage or current.",
            symbols: table::read(include_str!("analog_dac.txt")),
        },
        Symbols {
            name: "Analog_Switch",
            description: "Switches for analog signals.",
            symbols: table::read(include_str!("analog_switch.txt")),
        },
        Symbols {
            name: "Analog",
            description: "Chips for analog signals that fit nowhere else.",
            symbols: table::read(include_str!("analog.txt")),
        },
        Symbols {
            name: "Interface_UART",
            description: "Serial lines: UART, RS-232 and RS-485.",
            symbols: table::read(include_str!("interface_uart.txt")),
        },
        Symbols {
            name: "Interface",
            description: "Chips that join other chips: buses, clocks, LVDS, old computers.",
            symbols: table::read(include_str!("interface.txt")),
        },
        Symbols {
            name: "Interface_Expansion",
            description: "More pins and more buses for a processor.",
            symbols: table::read(include_str!("interface_expansion.txt")),
        },
        Symbols {
            name: "Interface_CAN_LIN",
            description: "CAN and LIN buses.",
            symbols: table::read(include_str!("interface_can_lin.txt")),
        },
        Symbols {
            name: "Interface_USB",
            description: "USB: bridges, hubs, switches, charging and power delivery.",
            symbols: table::read(include_str!("interface_usb.txt")),
        },
        Symbols {
            name: "Battery_Management",
            description: "Chips that charge, guard and measure batteries.",
            symbols: table::read(include_str!("battery_management.txt")),
        },
        Symbols {
            name: "Regulator_Controller",
            description: "Controllers for switching supplies.",
            symbols: table::read(include_str!("regulator_controller.txt")),
        },
        Symbols {
            name: "Amplifier_Current",
            description: "Amplifiers that measure the current in a resistor.",
            symbols: table::read(include_str!("amplifier_current.txt")),
        },
        Symbols {
            name: "Driver_LED",
            description: "Chips that feed and switch LEDs.",
            symbols: table::read(include_str!("driver_led.txt")),
        },
        Symbols {
            name: "Driver_Motor",
            description: "Chips and boards that drive motors, and some other loads.",
            symbols: table::read(include_str!("driver_motor.txt")),
        },
        Symbols {
            name: "Driver",
            description: "Drivers for what is neither a motor nor an LED.",
            symbols: table::read(include_str!("driver.txt")),
        },
        Symbols {
            name: "Driver_Display",
            description: "Chips and modules around displays and touch screens.",
            symbols: table::read(include_str!("driver_display.txt")),
        },
        Symbols {
            name: "Display_Character",
            description: "Digits of 7 segments and displays for letters",
            symbols: table::read(include_str!("display_character.txt")),
        },
        Symbols {
            name: "Display_Graphic",
            description: "Displays that show pictures",
            symbols: table::read(include_str!("display_graphic.txt")),
        },
        Symbols {
            name: "Oscillator",
            description: "Oscillators and chips that make clocks",
            symbols: table::read(include_str!("oscillator.txt")),
        },
        Symbols {
            name: "Sensor_Temperature",
            description: "Sensors of temperature, thermocouples and platinum resistors",
            symbols: table::read(include_str!("sensor_temperature.txt")),
        },
        Symbols {
            name: "Audio",
            description: "Chips for sound",
            symbols: table::read(include_str!("audio.txt")),
        },
        Symbols {
            name: "Potentiometer_Digital",
            description: "Adjustable resistors set by a processor",
            symbols: table::read(include_str!("potentiometer_digital.txt")),
        },
        Symbols {
            name: "Memory_RAM",
            description: "Memories that forget when the power goes: SRAM, SDRAM, DDR, queues",
            symbols: table::read(include_str!("memory_ram.txt")),
        },
        Symbols {
            name: "Memory_EEPROM",
            description: "Small memories that keep what is written",
            symbols: table::read(include_str!("memory_eeprom.txt")),
        },
        Symbols {
            name: "Memory_Flash",
            description: "Large memories that keep what is written",
            symbols: table::read(include_str!("memory_flash.txt")),
        },
        Symbols {
            name: "Memory_NVRAM",
            description: "Memories as fast as RAM that keep what is written",
            symbols: table::read(include_str!("memory_nvram.txt")),
        },
        Symbols {
            name: "Memory_EPROM",
            description: "Memories written once or erased by light",
            symbols: table::read(include_str!("memory_eprom.txt")),
        },
        Symbols {
            name: "Memory_ROM",
            description: "Memories an FPGA starts from",
            symbols: table::read(include_str!("memory_rom.txt")),
        },
        Symbols {
            name: "Memory_UniqueID",
            description: "Chips that hold nothing but a number",
            symbols: table::read(include_str!("memory_uniqueid.txt")),
        },
        Symbols {
            name: "RF_Module",
            description: "Radios on a small board of their own",
            symbols: table::read(include_str!("rf_module.txt")),
        },
        Symbols {
            name: "RF_Amplifier",
            description: "Amplifiers for radio",
            symbols: table::read(include_str!("rf_amplifier.txt")),
        },
        Symbols {
            name: "RF",
            description: "Radio chips and small parts for radio",
            symbols: table::read(include_str!("rf.txt")),
        },
        Symbols {
            name: "RF_Switch",
            description: "Switches for radio signals",
            symbols: table::read(include_str!("rf_switch.txt")),
        },
        Symbols {
            name: "RF_GPS",
            description: "Modules that know where they are",
            symbols: table::read(include_str!("rf_gps.txt")),
        },
        Symbols {
            name: "RF_GSM",
            description: "Modules for mobile networks",
            symbols: table::read(include_str!("rf_gsm.txt")),
        },
        Symbols {
            name: "RF_Bluetooth",
            description: "Bluetooth modules and chips",
            symbols: table::read(include_str!("rf_bluetooth.txt")),
        },
        Symbols {
            name: "RF_AM_FM",
            description: "Radio for listening and for remote controls",
            symbols: table::read(include_str!("rf_am_fm.txt")),
        },
        Symbols {
            name: "RF_NFC",
            description: "Reading and being a tag by touch",
            symbols: table::read(include_str!("rf_nfc.txt")),
        },
        Symbols {
            name: "RF_ZigBee",
            description: "Zigbee modules and chips",
            symbols: table::read(include_str!("rf_zigbee.txt")),
        },
        Symbols {
            name: "RF_Mixer",
            description: "Mixers for radio",
            symbols: table::read(include_str!("rf_mixer.txt")),
        },
        Symbols {
            name: "RF_WiFi",
            description: "Wi-Fi modules",
            symbols: table::read(include_str!("rf_wifi.txt")),
        },
        Symbols {
            name: "RF_RFID",
            description: "Reading tags by radio",
            symbols: table::read(include_str!("rf_rfid.txt")),
        },
        Symbols {
            name: "Sensor",
            description: "Sensors that measure more than one thing, or something rare",
            symbols: table::read(include_str!("sensor.txt")),
        },
        Symbols {
            name: "Sensor_Magnetic",
            description: "Sensors for magnets, angles and the compass",
            symbols: table::read(include_str!("sensor_magnetic.txt")),
        },
        Symbols {
            name: "Sensor_Optical",
            description: "Sensors for light",
            symbols: table::read(include_str!("sensor_optical.txt")),
        },
        Symbols {
            name: "Sensor_Energy",
            description: "Sensors for current, voltage and power",
            symbols: table::read(include_str!("sensor_energy.txt")),
        },
        Symbols {
            name: "Sensor_Proximity",
            description: "Sensors that notice what is near",
            symbols: table::read(include_str!("sensor_proximity.txt")),
        },
        Symbols {
            name: "Sensor_Motion",
            description: "Sensors for motion and position",
            symbols: table::read(include_str!("sensor_motion.txt")),
        },
        Symbols {
            name: "Sensor_Pressure",
            description: "Sensors for pressure",
            symbols: table::read(include_str!("sensor_pressure.txt")),
        },
        Symbols {
            name: "Sensor_Touch",
            description: "Buttons without moving parts",
            symbols: table::read(include_str!("sensor_touch.txt")),
        },
        Symbols {
            name: "Sensor_Humidity",
            description: "Sensors for humidity",
            symbols: table::read(include_str!("sensor_humidity.txt")),
        },
        Symbols {
            name: "Sensor_Gas",
            description: "Sensors for gases",
            symbols: table::read(include_str!("sensor_gas.txt")),
        },
        Symbols {
            name: "Sensor_Audio",
            description: "Microphones on a chip",
            symbols: table::read(include_str!("sensor_audio.txt")),
        },
        Symbols {
            name: "Sensor_Distance",
            description: "Sensors for distance",
            symbols: table::read(include_str!("sensor_distance.txt")),
        },
        Symbols {
            name: "Sensor_Voltage",
            description: "Sensors for voltage",
            symbols: table::read(include_str!("sensor_voltage.txt")),
        },
        Symbols {
            name: "Logic_LevelTranslator",
            description: "Signals from one voltage to another",
            symbols: table::read(include_str!("logic_leveltranslator.txt")),
        },
        Symbols {
            name: "Logic_Programmable",
            description: "Logic that is programmed",
            symbols: table::read(include_str!("logic_programmable.txt")),
        },
        Symbols {
            name: "Timer_RTC",
            description: "Clocks with time and date",
            symbols: table::read(include_str!("timer_rtc.txt")),
        },
        Symbols {
            name: "Timer_PLL",
            description: "Clocks made from other clocks",
            symbols: table::read(include_str!("timer_pll.txt")),
        },
        Symbols {
            name: "Interface_Optical",
            description: "Infrared receivers and sockets for optical modules",
            symbols: table::read(include_str!("interface_optical.txt")),
        },
        Symbols {
            name: "Interface_Ethernet",
            description: "Ethernet",
            symbols: table::read(include_str!("interface_ethernet.txt")),
        },
        Symbols {
            name: "Interface_LineDriver",
            description: "Drivers and receivers for long lines",
            symbols: table::read(include_str!("interface_linedriver.txt")),
        },
        Symbols {
            name: "Interface_HID",
            description: "Joysticks and wheels on USB",
            symbols: table::read(include_str!("interface_hid.txt")),
        },
        Symbols {
            name: "Interface_Telecom",
            description: "Telephone",
            symbols: table::read(include_str!("interface_telecom.txt")),
        },
        Symbols {
            name: "Interface_CurrentLoop",
            description: "Current loops",
            symbols: table::read(include_str!("interface_currentloop.txt")),
        },
        Symbols {
            name: "Interface_HDMI",
            description: "HDMI",
            symbols: table::read(include_str!("interface_hdmi.txt")),
        },
        Symbols {
            name: "Amplifier_Instrumentation",
            description: "Instrumentation amplifiers",
            symbols: table::read(include_str!("amplifier_instrumentation.txt")),
        },
        Symbols {
            name: "Amplifier_Difference",
            description: "Difference amplifiers",
            symbols: table::read(include_str!("amplifier_difference.txt")),
        },
        Symbols {
            name: "Amplifier_Buffer",
            description: "Buffers",
            symbols: table::read(include_str!("amplifier_buffer.txt")),
        },
        Symbols {
            name: "Amplifier_Video",
            description: "Video amplifiers",
            symbols: table::read(include_str!("amplifier_video.txt")),
        },
        Symbols {
            name: "Regulator_SwitchedCapacitor",
            description: "Charge pumps",
            symbols: table::read(include_str!("regulator_switchedcapacitor.txt")),
        },
        Symbols {
            name: "Regulator_Current",
            description: "Current limiters",
            symbols: table::read(include_str!("regulator_current.txt")),
        },
        Symbols {
            name: "Reference_Current",
            description: "Constant currents",
            symbols: table::read(include_str!("reference_current.txt")),
        },
        Symbols {
            name: "Isolator_Analog",
            description: "Amplifiers across an isolation",
            symbols: table::read(include_str!("isolator_analog.txt")),
        },
        Symbols {
            name: "Security",
            description: "Chips that keep keys",
            symbols: table::read(include_str!("security.txt")),
        },
        Symbols {
            name: "GPU",
            description: "Screen controllers",
            symbols: table::read(include_str!("gpu.txt")),
        },
        Symbols {
            name: "Buffer",
            description: "Clock buffers",
            symbols: table::read(include_str!("buffer.txt")),
        },
        Symbols {
            name: "Diode_Laser",
            description: "Laser diodes",
            symbols: table::read(include_str!("diode_laser.txt")),
        },
        Symbols {
            name: "Fiber_Optic",
            description: "Plastic fibers",
            symbols: table::read(include_str!("fiber_optic.txt")),
        },
        Symbols {
            name: "Video",
            description: "Pictures and cameras",
            symbols: table::read(include_str!("video.txt")),
        },
        Symbols {
            name: "Relay_SolidState",
            description: "Relays without moving parts",
            symbols: table::read(include_str!("relay_solidstate.txt")),
        },
        Symbols {
            name: "Filter",
            description: "Filters for mains, signals and sound",
            symbols: table::read(include_str!("filter.txt")),
        },
        Symbols {
            name: "RF_Filter",
            description: "Filters for radio",
            symbols: table::read(include_str!("rf_filter.txt")),
        },
        Symbols {
            name: "Transformer",
            description: "Transformers for mains, signals, gates, Ethernet and radio",
            symbols: table::read(include_str!("transformer.txt")),
        },
        Symbols {
            name: "Valve",
            description: "Valves: triodes, pentodes and the like",
            symbols: table::read(include_str!("valve.txt")),
        },
        Symbols {
            name: "Triac_Thyristor",
            description: "Thyristors and triacs",
            symbols: table::read(include_str!("triac_thyristor.txt")),
        },
        Symbols {
            name: "Motor",
            description: "Motors and fans",
            symbols: table::read(include_str!("motor.txt")),
        },
        Symbols {
            name: "Transistor_FET_Other",
            description: "Field effect transistors that protect themselves or conduct without a voltage",
            symbols: table::read(include_str!("transistor_fet_other.txt")),
        },
        Symbols {
            name: "Mechanical",
            description: "Mounting holes, heat sinks, marks and housings",
            symbols: table::read(include_str!("mechanical.txt")),
        },
        Symbols {
            name: "Auxiliary_Items",
            description: "What belongs to a board and is not soldered",
            symbols: table::read(include_str!("auxiliary_items.txt")),
        },
        Symbols {
            name: "Graphic",
            description: "Marks and pictures for schematics",
            symbols: table::read(include_str!("graphic.txt")),
        },
        Symbols {
            name: "Connector_Audio",
            description: "Jacks, plugs, XLR and speakON",
            symbols: table::read(include_str!("connector_audio.txt")),
        },
        Symbols {
            name: "74xx_IEEE",
            description: "Logic of the 74 series, drawn by IEC 60617",
            symbols: table::read(include_str!("74xx_ieee.txt")),
        },
        Symbols {
            name: "4xxx_IEEE",
            description: "Logic of the 4000 series, drawn by IEC 60617",
            symbols: table::read(include_str!("4xxx_ieee.txt")),
        },
        Symbols {
            name: "CPLD_Altera",
            description: "Programmable logic of Altera (now Intel)",
            symbols: table::read(include_str!("cpld_altera.txt")),
        },
        Symbols {
            name: "CPLD_Microchip",
            description: "Programmable logic of Microchip (Atmel)",
            symbols: table::read(include_str!("cpld_microchip.txt")),
        },
        Symbols {
            name: "CPLD_Renesas",
            description: "Small programmable chips with logic and analog parts (GreenPAK)",
            symbols: table::read(include_str!("cpld_renesas.txt")),
        },
        Symbols {
            name: "CPLD_Xilinx",
            description: "Programmable logic of Xilinx (now AMD)",
            symbols: table::read(include_str!("cpld_xilinx.txt")),
        },
        Symbols {
            name: "FPGA_Altera_MAX10",
            description: "FPGAs of Altera (now Intel), MAX 10",
            symbols: table::read(include_str!("fpga_altera_max10.txt")),
        },
        Symbols {
            name: "FPGA_CologneChip_GateMate",
            description: "FPGAs of Cologne Chip, GateMate",
            symbols: table::read(include_str!("fpga_colognechip_gatemate.txt")),
        },
        Symbols {
            name: "FPGA_Efinix_Trion",
            description: "FPGAs of Efinix, Trion",
            symbols: table::read(include_str!("fpga_efinix_trion.txt")),
        },
        Symbols {
            name: "FPGA_Lattice",
            description: "FPGAs of Lattice: iCE40, ECP5, XP2",
            symbols: table::read(include_str!("fpga_lattice.txt")),
        },
        Symbols {
            name: "FPGA_Microsemi",
            description: "FPGAs of Microchip (Microsemi, Actel)",
            symbols: table::read(include_str!("fpga_microsemi.txt")),
        },
        Symbols {
            name: "FPGA_Xilinx",
            description: "FPGAs of Xilinx (now AMD), older families",
            symbols: table::read(include_str!("fpga_xilinx.txt")),
        },
        Symbols {
            name: "FPGA_Xilinx_Artix7",
            description: "FPGAs of Xilinx (now AMD), Artix-7",
            symbols: table::read(include_str!("fpga_xilinx_artix7.txt")),
        },
        Symbols {
            name: "FPGA_Xilinx_Kintex7",
            description: "FPGAs of Xilinx (now AMD), Kintex-7",
            symbols: table::read(include_str!("fpga_xilinx_kintex7.txt")),
        },
        Symbols {
            name: "FPGA_Xilinx_Spartan6",
            description: "FPGAs of Xilinx (now AMD), Spartan-6",
            symbols: table::read(include_str!("fpga_xilinx_spartan6.txt")),
        },
        Symbols {
            name: "FPGA_Xilinx_Virtex5",
            description: "FPGAs of Xilinx (now AMD), Virtex-5",
            symbols: table::read(include_str!("fpga_xilinx_virtex5.txt")),
        },
        Symbols {
            name: "FPGA_Xilinx_Virtex6",
            description: "FPGAs of Xilinx (now AMD), Virtex-6",
            symbols: table::read(include_str!("fpga_xilinx_virtex6.txt")),
        },
        Symbols {
            name: "FPGA_Xilinx_Virtex7",
            description: "FPGAs of Xilinx (now AMD), Virtex-7",
            symbols: table::read(include_str!("fpga_xilinx_virtex7.txt")),
        },
        Symbols {
            name: "Regulator_Linear",
            description: "Linear voltage regulators by their order numbers",
            symbols: table::read(include_str!("regulator_linear.txt")),
        },
        Symbols {
            name: "Simulation_SPICE",
            description: "Sources, meters and parts for simulations alone",
            symbols: table::read(include_str!("simulation_spice.txt")),
        },
        Symbols {
            name: "Switch",
            description: "Switches and push buttons",
            symbols: switch::all(),
        },
        Symbols {
            name: "Transistor_Array",
            description: "Several drivers in one case, by their order numbers",
            symbols: named::read(include_str!("transistor_array.txt")),
        },
        Symbols {
            name: "Transistor_BJT",
            description: "Bipolar transistors by their order numbers, with what their data sheets say",
            symbols: named::read(include_str!("transistor_bjt.txt")),
        },
        Symbols {
            name: "Transistor_FET",
            description: "Field effect transistors by their order numbers, with what their data sheets say",
            symbols: named::read(include_str!("transistor_fet.txt")),
        },
        Symbols {
            name: "Transistor_IGBT",
            description: "IGBTs by their order numbers",
            symbols: named::read(include_str!("transistor_igbt.txt")),
        },
        Symbols {
            name: "Transistor_Power_Module",
            description: "Bridges of power transistors in one case",
            symbols: named::read(include_str!("transistor_power_module.txt")),
        },
        Symbols { name: "power", description: "Supplies and grounds", symbols: power::all() },
    ]
}
