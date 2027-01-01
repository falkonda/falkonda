//! Chips with balls of solder below them.
//!
//! The name tells the body, the grid and the pitch. Balls by NXP's AN10778 for each pitch, pads for these
//! by IPC-7351 (the ball melts into a round pad that is about a fifth smaller, the mask stays away from
//! it). NXP and AMD (UG1099, and Xilinx' table for wire bonded ones) come to the same within 0.05 mm.

use crate::draw::{Page, Point, ROOM, mm};
use std::fmt::Write;

/// Balls on the whole grid.
const FULL: [&str; 63] = [
    "BGA-100_11.0x11.0mm_Layout10x10_P1.0mm_Ball0.5mm_Pad0.4mm_NSMD",
    "BGA-1156_35.0x35.0mm_Layout34x34_P1.0mm",
    "BGA-121_9.0x9.0mm_Layout11x11_P0.8mm_Ball0.4mm_Pad0.35mm_NSMD",
    "BGA-144_13.0x13.0mm_Layout12x12_P1.0mm",
    "BGA-169_11.0x11.0mm_Layout13x13_P0.8mm_Ball0.5mm_Pad0.4mm_NSMD",
    "BGA-196_15x15mm_Layout14x14_P1.0mm",
    "BGA-256_14.0x14.0mm_Layout16x16_P0.8mm_Ball0.45mm_Pad0.32mm_NSMD",
    "BGA-256_17.0x17.0mm_Layout16x16_P1.0mm_Ball0.5mm_Pad0.4mm_NSMD",
    "BGA-324_15.0x15.0mm_Layout18x18_P0.8mm_Ball0.5mm_Pad0.4mm_NSMD",
    "BGA-324_15x15mm_Layout18x18_P0.8mm",
    "BGA-324_19.0x19.0mm_Layout18x18_P1.0mm_Ball0.5mm_Pad0.4mm_NSMD",
    "BGA-400_21.0x21.0mm_Layout20x20_P1.0mm",
    "BGA-484_23.0x23.0mm_Layout22x22_P1.0mm",
    "BGA-48_8.0x9.0mm_Layout6x8_P0.8mm",
    "BGA-529_19x19mm_Layout23x23_P0.8mm",
    "BGA-625_21.0x21.0mm_Layout25x25_P0.8mm",
    "BGA-676_27.0x27.0mm_Layout26x26_P1.0mm_Ball0.6mm_Pad0.5mm_NSMD",
    "BGA-16_1.92x1.92mm_Layout4x4_P0.5mm",
    "BGA-9_1.6x1.6mm_Layout3x3_P0.5mm",
    "BGA-36_3.396x3.466mm_Layout6x6_P0.4mm_Ball0.25mm_Pad0.2mm_NSMD",
    "BGA-81_4.496x4.377mm_Layout9x9_P0.4mm_Ball0.25mm_Pad0.2mm_NSMD",
    "BGA-90_8.0x13.0mm_Layout2x3x15_P0.8mm",
    "BGA-96_9.0x13.0mm_Layout2x3x16_P0.8mm",
    "FBGA-78_7.5x10.5mm_Layout9x13_P0.8mm",
    "FBGA-78_7.5x10.6mm_Layout9x13_P0.8mm",
    "FBGA-78_7.5x11mm_Layout2x3x13_P0.8mm",
    "FBGA-78_8x10.5mm_Layout9x13_P0.8mm",
    "FBGA-78_9x10.5mm_Layout9x13_P0.8mm",
    "FBGA-78_9x10.6mm_Layout9x13_P0.8mm",
    "FBGA-96_7.5x13.5mm_Layout9x16_P0.8mm",
    "FBGA-96_7.5x13mm_Layout9x16_P0.8mm",
    "FBGA-96_8x13mm_Layout9x16_P0.8mm",
    "FBGA-96_8x14mm_Layout9x16_P0.8mm",
    "FBGA-96_9x13mm_Layout9x16_P0.8mm",
    "FBGA-96_9x14mm_Layout9x16_P0.8mm",
    "LFBGA-144_10x10mm_Layout12x12_P0.8mm",
    "LFBGA-289_14x14mm_Layout17x17_P0.8mm",
    "LFBGA-400_16x16mm_Layout20x20_P0.8mm",
    "LFBGA-484_18x18mm_Layout22x22_P0.8mm",
    "TFBGA-100_5.5x5.5mm_Layout10x10_P0.5mm",
    "TFBGA-100_8x8mm_Layout10x10_P0.8mm",
    "TFBGA-100_9.0x9.0mm_Layout10x10_P0.8mm",
    "TFBGA-121_10x10mm_Layout11x11_P0.8mm",
    "TFBGA-169_9x9mm_Layout13x13_P0.65mm",
    "TFBGA-225_10x10mm_Layout15x15_P0.65mm",
    "TFBGA-256_13x13mm_Layout16x16_P0.8mm",
    "TFBGA-289_9x9mm_Layout17x17_P0.5mm",
    "TFBGA-324_12x12mm_Layout18x18_P0.65mm",
    "TFBGA-361_13x13mm_Layout19x19_P0.65mm",
    "TFBGA-49_3x3mm_Layout7x7_P0.4mm",
    "TFBGA-576_16x16mm_Layout24x24_P0.65mm",
    "TFBGA-64_5x5mm_Layout8x8_P0.5mm",
    "TFBGA-81_5x5mm_Layout9x9_P0.5mm",
    "UCBGA-36_2.5x2.5mm_Layout6x6_P0.4mm",
    "UCBGA-49_3x3mm_Layout7x7_P0.4mm",
    "UCBGA-81_4x4mm_Layout9x9_P0.4mm",
    "UFBGA-144_10x10mm_Layout12x12_P0.8mm",
    "UFBGA-144_7x7mm_Layout12x12_P0.5mm",
    "UFBGA-169_7x7mm_Layout13x13_P0.5mm",
    "UFBGA-64_5x5mm_Layout8x8_P0.5mm",
    "VFBGA-100_7.0x7.0mm_Layout10x10_P0.65mm",
    "VFBGA-49_5.0x5.0mm_Layout7x7_P0.65mm",
    "XBGA-121_10x10mm_Layout11x11_P0.8mm",
];

/// Smaller families of the same.
const MORE: [&str; 6] = [
    "XFBGA-121_8x8mm_Layout11x11_P0.65mm",
    "XFBGA-36_3.5x3.5mm_Layout6x6_P0.5mm",
    "XFBGA-64_5.0x5.0mm_Layout8x8_P0.5mm",
    "csBGA-64_5x5mm_Layout8x8_P0.5mm",
    "BGA-24_6x8mm_Layout5x5_P1.0mm",
    "BGA-24_8x8mm_Layout5x5_P1.0mm",
];

/// The same by the names of their makers. As many balls as places: the grid is full.
const MAKERS: [&str; 44] = [
    "Micron_FBGA-78_7.5x10.6mm_Layout9x13_P0.8mm",
    "Micron_FBGA-78_8x10.5mm_Layout9x13_P0.8mm",
    "Micron_FBGA-78_9x10.5mm_Layout9x13_P0.8mm",
    "Micron_FBGA-96_7.5x13.5mm_Layout9x16_P0.8mm",
    "Micron_FBGA-96_8x14mm_Layout9x16_P0.8mm",
    "Micron_FBGA-96_9x14mm_Layout9x16_P0.8mm",
    "Alliance_TFBGA-54_8x8mm_Layout9x9_P0.8mm",
    "Analog_BGA-165_11.9x16mm_Layout11x15_P1.0mm",
    "Analog_BGA-209_9.5x16mm_Layout11x19_P0.8mm",
    "Analog_BGA-28_4x6.25mm_Layout4x7_P0.8mm",
    "Analog_BGA-49_6.25x6.25mm_Layout7x7_P0.8mm",
    "Analog_BGA-77_9x15mm_Layout7x11_P1.27mm",
    "FB-BGA-484_23.0x23.0mm_Layout22x22_P1.0mm",
    "Infineon_TFBGA-48_6x10mm_Layout6x8_P0.75mm",
    "LFBGA-100_10x10mm_Layout10x10_P0.8mm",
    "MAPBGA-289_14x14mm_Layout17x17_P0.8mm",
    "Maxim_WLP-12_2.008x1.608mm_Layout4x3_P0.4mm",
    "Microchip_FCVG484_BGA-484_19x19mm_Layout22x22_P0.8mm",
    "Microchip_FCVG784_BGA-784_23x23mm_Layout28x28_P0.8mm",
    "Microchip_TFBGA-196_11x11mm_Layout14x14_P0.75mm_SMD",
    "NXP_VFBGA-42_2.6x3mm_Layout6x7_P0.4mm",
    "ST_TFBGA-169_7x7mm_Layout13x13_P0.5mm",
    "ST_TFBGA-225_13x13mm_Layout15x15_P0.8mm",
    "ST_UFBGA-121_6x6mm_Layout11x11_P0.5mm",
    "ST_UFBGA-81_5x5mm_Layout9x9_P0.5mm",
    "ST_VFBGA-361_10x10mm_Layout19x19_P0.5mm",
    "ST_uTFBGA-36_3.6x3.6mm_Layout6x6_P0.5mm",
    "TFBGA-48_6x10mm_Layout6x8_P0.75mm",
    "Texas_BGA-289_15x15mm_Layout17x17_P0.8mm",
    "Texas_DSBGA-12_2.11x1.61mm_Layout4x3_P0.5mm",
    "Texas_DSBGA-12_1.61x2.11mm_Layout3x4_P0.5mm",
    "Texas_DSBGA-28_1.9x3mm_Layout4x7_P0.4mm",
    "Texas_DSBGA-49_3.33x3.488mm_Layout7x7_P0.4mm",
    "Texas_DSBGA-4_1.46x0.99mm_Layout2x2_P0.5mm",
    "Texas_DSBGA-64_3.415x3.535mm_Layout8x8_P0.4mm",
    "Texas_DSBGA-6_0.76x1.16mm_Layout2x3_P0.4mm",
    "Texas_DSBGA-6_0.95x1.488mm_Layout2x3_P0.4mm",
    "Texas_DSBGA-8_0.705x1.468mm_Layout2x4_P0.4mm",
    "Texas_DSBGA-9_1.62x1.58mm_Layout3x3_P0.5mm",
    "Texas_MicroStar_Junior_BGA-12_2.0x2.5mm_Layout4x3_P0.5mm",
    "Texas_PicoStar_BGA-4_0.758x0.758mm_Layout2x2_P0.4mm",
    "Texas_YFP0020_DSBGA-20_1.588x1.988mm_Layout4x5_P0.4mm",
    "ucBGA-64_4x4mm_Layout8x8_P0.4mm",
    "WLP-9_1.468x1.448mm_Layout3x3_P0.4mm",
];

/// One ball less is that of the corner, where the chip is marked; 4 or 12 less are those of all corners.
const CORNERS: [&str; 7] = [
    "BGA-672_27.0x27.0mm_Layout26x26_P1.0mm_Ball0.6mm_Pad0.5mm_NSMD",
    "FCPBGA-780_23x23mm_Layout28x28_P0.8mm",
    "Microchip_FCG1152_BGA-1152_35x35mm_Layout34x34_P1.0mm",
    "BGA-1023_33.0x33.0mm_Layout32x32_P1.0mm",
    "BGA-1295_37.5x37.5mm_Layout36x36_P1.0mm",
    "BGA-624_21x21mm_Layout25x25_P0.8mm",
    "UFBGA-15_3.0x3.0mm_Layout4x4_P0.65mm",
];

/// Xilinx: body, balls along a side, and pitch, by the tables 1-1 of UG475 and UG865. All are square and full,
/// but for the corners of the two largest. The number in the name is not always that of the balls: it tells
/// apart chips of one size.
const XILINX: [(&str, f64, usize, f64); 38] = [
    ("Xilinx_CLG225", 13.0, 15, 0.8),
    ("Xilinx_CLG400", 17.0, 20, 0.8),
    ("Xilinx_CLG484_CLG485", 19.0, 22, 0.8),
    ("Xilinx_CPGA196", 8.0, 14, 0.5),
    ("Xilinx_CSG324", 15.0, 18, 0.8),
    ("Xilinx_CSG325", 15.0, 18, 0.8),
    ("Xilinx_CSGA225", 13.0, 15, 0.8),
    ("Xilinx_CSGA324", 15.0, 18, 0.8),
    ("Xilinx_FBG484", 23.0, 22, 1.0),
    ("Xilinx_FBG676", 27.0, 26, 1.0),
    ("Xilinx_FBG900", 31.0, 30, 1.0),
    ("Xilinx_FFG1156", 35.0, 34, 1.0),
    ("Xilinx_FFG1157_FFG1158", 35.0, 34, 1.0),
    ("Xilinx_FFG1761", 42.5, 42, 1.0),
    ("Xilinx_FFG1926_FFG1927_FFG1928_FFG1930", 45.0, 44, 1.0),
    ("Xilinx_FFG676", 27.0, 26, 1.0),
    ("Xilinx_FFG900_FFG901", 31.0, 30, 1.0),
    ("Xilinx_FFV1761", 42.5, 42, 1.0),
    ("Xilinx_FGG484", 23.0, 22, 1.0),
    ("Xilinx_FGG676", 27.0, 26, 1.0),
    ("Xilinx_FGGA484", 23.0, 22, 1.0),
    ("Xilinx_FGGA676", 27.0, 26, 1.0),
    ("Xilinx_FHG1761", 45.0, 42, 1.0),
    ("Xilinx_FLG1925_FLG1926_FLG1928_FLG1930", 45.0, 44, 1.0),
    ("Xilinx_FTG256", 17.0, 16, 1.0),
    ("Xilinx_FTGB196", 15.0, 14, 1.0),
    ("Xilinx_RB484", 23.0, 22, 1.0),
    ("Xilinx_RB676", 27.0, 26, 1.0),
    ("Xilinx_RF1156", 35.0, 34, 1.0),
    ("Xilinx_RF1157_RF1158", 35.0, 34, 1.0),
    ("Xilinx_RF1761", 42.5, 42, 1.0),
    ("Xilinx_RF1930", 45.0, 44, 1.0),
    ("Xilinx_RF676", 27.0, 26, 1.0),
    ("Xilinx_RF900", 31.0, 30, 1.0),
    ("Xilinx_RFG676", 27.0, 26, 1.0),
    ("Xilinx_RS484", 19.0, 22, 0.8),
    ("Xilinx_SBG484", 19.0, 22, 0.8),
    ("Xilinx_SBG485", 19.0, 22, 0.8),
];

/// Those whose 3D body the program has. The others get one that is estimated.
const WITH_BODY: [&str; 55] = [
    "DiodesInc_GEA20_WLCSP-20_1.7x2.1mm_Layout4x5_P0.4mm",
    "NXP_SOT1444-5_WLCSP-49_3.44x3.44mm_Layout7x7_P0.4mm",
    "NXP_SOT1450-2_WLCSP-100_5.07x5.07mm_Layout10x10_P0.5mm",
    "NXP_WLCSP-12_1.055x1.405mm_Layout3x4_P0.35mm",
    "NXP_WLCSP-15_1.54x2.56mm_Layout3x5_P0.5mm",
    "ST_WLCSP-20_1.94x2.4mm_Layout4x5_P0.4mm",
    "ST_WLCSP-25_2.33x2.24mm_Layout5x5_P0.4mm",
    "ST_WLCSP-39_2.76x2.78mm_Layout11x7_P0.4mm_Stagger",
    "WLCSP-6_1.46x1.1mm_Layout3x2_P0.4mm",
    "WLCSP-9_1.21x1.22mm_Layout3x3_P0.4mm",
    "BGA-100_11.0x11.0mm_Layout10x10_P1.0mm_Ball0.5mm_Pad0.4mm_NSMD",
    "BGA-1156_35.0x35.0mm_Layout34x34_P1.0mm",
    "BGA-144_13.0x13.0mm_Layout12x12_P1.0mm",
    "BGA-169_11.0x11.0mm_Layout13x13_P0.8mm_Ball0.5mm_Pad0.4mm_NSMD",
    "BGA-16_1.92x1.92mm_Layout4x4_P0.5mm",
    "BGA-24_8x8mm_Layout5x5_P1.0mm",
    "BGA-256_14.0x14.0mm_Layout16x16_P0.8mm_Ball0.45mm_Pad0.32mm_NSMD",
    "BGA-256_17.0x17.0mm_Layout16x16_P1.0mm_Ball0.5mm_Pad0.4mm_NSMD",
    "BGA-324_15.0x15.0mm_Layout18x18_P0.8mm_Ball0.5mm_Pad0.4mm_NSMD",
    "BGA-324_19.0x19.0mm_Layout18x18_P1.0mm_Ball0.5mm_Pad0.4mm_NSMD",
    "BGA-400_21.0x21.0mm_Layout20x20_P1.0mm",
    "BGA-484_23.0x23.0mm_Layout22x22_P1.0mm",
    "BGA-48_8.0x9.0mm_Layout6x8_P0.8mm",
    "BGA-625_21.0x21.0mm_Layout25x25_P0.8mm",
    "BGA-81_4.496x4.377mm_Layout9x9_P0.4mm_Ball0.25mm_Pad0.2mm_NSMD",
    "BGA-90_8.0x13.0mm_Layout2x3x15_P0.8mm",
    "BGA-96_9.0x13.0mm_Layout2x3x16_P0.8mm",
    "BGA-9_1.6x1.6mm_Layout3x3_P0.5mm",
    "FBGA-78_7.5x11mm_Layout2x3x13_P0.8mm",
    "LFBGA-144_10x10mm_Layout12x12_P0.8mm",
    "TFBGA-100_8x8mm_Layout10x10_P0.8mm",
    "TFBGA-100_9.0x9.0mm_Layout10x10_P0.8mm",
    "TFBGA-121_10x10mm_Layout11x11_P0.8mm",
    "TFBGA-64_5x5mm_Layout8x8_P0.5mm",
    "UCBGA-36_2.5x2.5mm_Layout6x6_P0.4mm",
    "UCBGA-49_3x3mm_Layout7x7_P0.4mm",
    "csBGA-64_5x5mm_Layout8x8_P0.5mm",
    "Analog_BGA-165_11.9x16mm_Layout11x15_P1.0mm",
    "Analog_BGA-209_9.5x16mm_Layout11x19_P0.8mm",
    "Analog_BGA-49_6.25x6.25mm_Layout7x7_P0.8mm",
    "Analog_BGA-77_9x15mm_Layout7x11_P1.27mm",
    "BGA-1023_33.0x33.0mm_Layout32x32_P1.0mm",
    "BGA-1295_37.5x37.5mm_Layout36x36_P1.0mm",
    "BGA-624_21x21mm_Layout25x25_P0.8mm",
    "FCPBGA-780_23x23mm_Layout28x28_P0.8mm",
    "LFBGA-100_10x10mm_Layout10x10_P0.8mm",
    "NXP_VFBGA-42_2.6x3mm_Layout6x7_P0.4mm",
    "Texas_BGA-289_15x15mm_Layout17x17_P0.8mm",
    "Texas_DSBGA-12_2.11x1.61mm_Layout4x3_P0.5mm",
    "Texas_DSBGA-12_1.61x2.11mm_Layout3x4_P0.5mm",
    "Texas_DSBGA-49_3.33x3.488mm_Layout7x7_P0.4mm",
    "Texas_DSBGA-4_1.46x0.99mm_Layout2x2_P0.5mm",
    "Texas_DSBGA-8_0.705x1.468mm_Layout2x4_P0.4mm",
    "Texas_MicroStar_Junior_BGA-12_2.0x2.5mm_Layout4x3_P0.5mm",
    "ucBGA-64_4x4mm_Layout8x8_P0.4mm",
];

/// Chips as small as the silicon itself, with a ball at each place, or at every other one like the white
/// fields of a chess board.
const CHIPS: [&str; 39] = [
    "Anpec_WLCSP-20_1.76x2.03mm_Layout4x5_P0.4mm",
    "DiodesInc_GEA20_WLCSP-20_1.7x2.1mm_Layout4x5_P0.4mm",
    "Efinix_WLCSP-64_3.5353x3.3753mm_Layout8x8_P0.4mm",
    "Efinix_WLCSP-80_4.4567x3.5569mm_Layout10x8_P0.4mm",
    "Maxim_WLCSP-35_2.998x2.168mm_Layout7x5_P0.4mm",
    "NXP_SOT1444-5_WLCSP-49_3.44x3.44mm_Layout7x7_P0.4mm",
    "NXP_SOT1450-2_WLCSP-100_5.07x5.07mm_Layout10x10_P0.5mm",
    "NXP_WLCSP-12_1.055x1.405mm_Layout3x4_P0.35mm",
    "NXP_WLCSP-15_1.54x2.56mm_Layout3x5_P0.5mm",
    "ST_WLCSP-100_4.437x4.456mm_Layout10x10_P0.4mm",
    "ST_WLCSP-115_3.73x4.15mm_Layout11x21_P0.35mm_Stagger",
    "ST_WLCSP-115_4.63x4.15mm_Layout21x11_P0.4mm_Stagger",
    "ST_WLCSP-132_4.57x4.37mm_Layout12x11_P0.35mm",
    "ST_WLCSP-150_5.38x5.47mm_Layout13x23_P0.4mm_Stagger",
    "ST_WLCSP-156_4.96x4.64mm_Layout13x12_P0.35mm",
    "ST_WLCSP-18_1.86x2.14mm_Layout7x5_P0.4mm_Stagger",
    "ST_WLCSP-20_1.94x2.4mm_Layout4x5_P0.4mm",
    "ST_WLCSP-25_2.33x2.24mm_Layout5x5_P0.4mm",
    "ST_WLCSP-25_2.3x2.48mm_Layout5x5_P0.4mm",
    "ST_WLCSP-36_2.58x3.07mm_Layout6x6_P0.4mm",
    "ST_WLCSP-39_2.76x2.78mm_Layout11x7_P0.4mm_Stagger",
    "ST_WLCSP-49_3.15x3.13mm_Layout7x7_P0.4mm",
    "ST_WLCSP-64_3.56x3.52mm_Layout8x8_P0.4mm",
    "ST_WLCSP-81_4.02x4.27mm_Layout9x9_P0.4mm",
    "ST_WLCSP-81_4.36x4.07mm_Layout9x9_P0.4mm",
    "ST_WLCSP-99_4.42x3.77mm_Layout11x9_P0.35mm",
    "WLCSP-16_1.409x1.409mm_Layout4x4_P0.35mm",
    "WLCSP-16_2.225x2.17mm_Layout4x4_P0.5mm",
    "WLCSP-20_1.934x2.434mm_Layout4x5_P0.4mm",
    "WLCSP-20_1.994x1.609mm_Layout5x4_P0.4mm",
    "WLCSP-20_1.994x1.94mm_Layout4x5_P0.4mm",
    "WLCSP-36_2.374x2.459mm_Layout6x6_P0.35mm",
    "WLCSP-36_2.82x2.67mm_Layout6x6_P0.4mm",
    "WLCSP-4_0.64x0.64mm_Layout2x2_P0.35mm",
    "WLCSP-4_0.89x0.89mm_Layout2x2_P0.5mm",
    "WLCSP-56_3.170x3.444mm_Layout7x8_P0.4mm",
    "WLCSP-6_1.46x1.1mm_Layout3x2_P0.4mm",
    "WLCSP-8_1.551x2.284mm_Layout2x4_P0.5mm",
    "WLCSP-9_1.21x1.22mm_Layout3x3_P0.4mm",
];

/// The library `Package_CSP`.
pub(crate) fn chips() -> Vec<(String, String)> {
    CHIPS.iter().map(|name| ((*name).to_owned(), Grid::chip(name).file())).collect()
}

pub(crate) fn all() -> Vec<(String, String)> {
    let xilinx = XILINX.iter().map(|&(name, body, side, pitch)| {
        let (ball, pad) = match pitch {
            0.5 => (0.3, 0.25),
            0.8 => (0.45, 0.35),
            // The thin ones have smaller balls.
            _ if name.contains("_FT") => (0.5, 0.4),
            _ => (0.6, 0.5),
        };
        let missing = match side {
            42 => 4,
            44 => 12,
            _ => 0,
        };
        let (balls, columns) = (side * side - missing, (1..=side).collect());
        let grid = Grid { name, balls, body: [body; 2], columns, rows: side, pitch, ball, pad };
        (name.to_owned(), grid.file())
    });
    FULL.iter()
        .chain(&MORE)
        .chain(&MAKERS)
        .chain(&CORNERS)
        .map(|name| ((*name).to_owned(), Grid::read(name).file()))
        .chain(xilinx)
        .collect()
}

/// JEDEC names rows by letters, without those that look like others: A to Y, then AA.
fn row(i: usize) -> String {
    const LETTERS: &[u8; 20] = b"ABCDEFGHJKLMNPRTUVWY";
    let last = char::from(LETTERS[i % 20]);
    match i / 20 {
        0 => last.to_string(),
        n => format!("{}{last}", char::from(LETTERS[n - 1])),
    }
}

struct Grid {
    name: &'static str,
    balls: usize,
    body: [f64; 2],
    /// Numbers of the columns that have balls, and how many rows.
    columns: Vec<usize>,
    rows: usize,
    pitch: f64,
    ball: f64,
    pad: f64,
}

impl Grid {
    fn read(name: &'static str) -> Grid {
        let mut parts = name.split('_');
        // Before the kind and the count may be the maker.
        let count = |part| Some((part, str::rsplit_once(part, '-')?.1.parse().ok()?));
        let (part, balls): (&str, usize) = parts.find_map(count).expect("the kind and the count");
        let size = parts.next().and_then(|p| p.strip_suffix("mm")).expect("the body");
        let (x, y) = size.split_once('x').expect("two sides");
        let body = [x, y].map(|v| v.parse().expect("a number"));
        let layout = parts.next().and_then(|p| p.strip_prefix("Layout")).expect("the grid");
        let (across, rows) = layout.rsplit_once('x').expect("columns and rows");
        // Memories (JEDEC JESD79): the three columns in the middle are empty.
        let columns =
            if across == "2x3" || (across == "9" && (part.starts_with("FBGA") || balls == 54)) {
                vec![1, 2, 3, 7, 8, 9]
            } else {
                (1..=across.parse().expect("a number")).collect()
            };
        let mut value = |before: &str| -> Option<f64> {
            let text = parts.next()?.strip_prefix(before)?.strip_suffix("mm")?;
            Some(text.parse().expect("a number"))
        };
        let pitch = value("P").expect("the pitch");
        let (ball, pad) = match (value("Ball"), value("Pad")) {
            (Some(ball), Some(pad)) => (ball, pad),
            // Flash memories in this grid have smaller balls than others of the pitch.
            _ if balls == 24 => (0.4, 0.3),
            _ => match (pitch * 100.0).round() as u32 {
                127 => (0.75, 0.55),
                100 => (0.5, 0.4),
                80 => (0.45, 0.35),
                65 | 75 => (0.4, 0.3),
                50 => (0.3, 0.25),
                40 => (0.25, 0.2),
                _ => unreachable!("no ball is known for {name}"),
            },
        };
        Grid { name, balls, body, columns, rows: rows.parse().expect("a number"), pitch, ball, pad }
    }

    fn chip(name: &'static str) -> Grid {
        let start = name.find("WLCSP-").expect("the kind");
        let mut parts = name[start + 6..].split('_');
        let mut next = || parts.next().expect("a part");
        let two = |text: &str| -> [f64; 2] {
            let (x, y) = text.split_once('x').expect("two numbers");
            [x, y].map(|v| v.parse().expect("a number"))
        };
        let balls = next().parse().expect("the count");
        let body = two(next().trim_end_matches("mm"));
        let layout = two(next().trim_start_matches("Layout")).map(|v| v as usize);
        let pitch: f64 = next()[1..].trim_end_matches("mm").parse().expect("the pitch");
        // Pads by NXP's AN3846; for 0.35 mm in the same relation.
        let pad = match (pitch * 100.0).round() as u32 {
            50 => 0.28,
            40 => 0.22,
            35 => 0.2,
            _ => unreachable!("no pad is known for {name}"),
        };
        let columns = (1..=layout[0]).collect();
        Grid { name, balls, body, columns, rows: layout[1], pitch, ball: 0.0, pad }
    }

    /// Steps from column to column and from row to row. With each ball in the middle between those of the
    /// next row, one is half the pitch and the other makes triangles with three equal sides. The body, which
    /// the grid has to fill, tells which.
    fn steps(&self) -> Point {
        if !self.name.ends_with("_Stagger") {
            return (self.pitch, self.pitch);
        }
        let (short, long) = (self.pitch / 2.0, self.pitch * 0.75_f64.sqrt());
        let spare = |(x, y): Point| {
            let across = self.body[0] - x * (self.columns.len() - 1) as f64;
            let down = self.body[1] - y * (self.rows - 1) as f64;
            (across - down).abs()
        };
        let ways = [(short, long), (long, short)];
        if spare(ways[0]) < spare(ways[1]) { ways[0] } else { ways[1] }
    }

    /// Name and place of each ball, seen from above with A1 at the left and the top.
    fn places(&self) -> Vec<(String, Point)> {
        let (last_row, last) = (self.rows - 1, self.columns.len() - 1);
        let missing = self.rows * self.columns.len() - self.balls;
        let middle = (self.columns[self.columns.len() - 1] + 1) as f64 / 2.0;
        let (step_x, step_y) = self.steps();
        let is_staggered = self.name.ends_with("_Stagger");
        // With an odd number of places, the count tells if A1 is one of those with a ball.
        let places = self.rows * self.columns.len();
        assert!(
            !is_staggered || places % 2 == 1 && self.balls.abs_diff(missing) == 1,
            "{}",
            self.name
        );
        let odd = usize::from(self.balls < missing);
        let mut out = Vec::new();
        for i in 0..self.rows {
            let y = (i as f64 - (self.rows - 1) as f64 / 2.0) * step_y;
            for (j, &column) in self.columns.iter().enumerate() {
                let from_corner = i.min(last_row - i) + j.min(last - j);
                let is_empty = match missing {
                    _ if is_staggered => (i + j) % 2 != odd,
                    0 => false,
                    // Flash memories lack the ball in the corner, and others.
                    1 => i + j == 0,
                    4 => from_corner == 0,
                    12 => from_corner < 2,
                    _ => unreachable!("no places are known for {}", self.name),
                };
                if is_empty {
                    continue;
                }
                let x = (column as f64 - middle) * step_x;
                out.push((format!("{}{column}", row(i)), (x, y)));
            }
        }
        assert_eq!(out.len(), self.balls, "{}", self.name);
        out
    }

    fn file(&self) -> String {
        let &Grid { name, balls, body, pitch, ball, pad, .. } = self;
        let [x, y] = body.map(|v| v / 2.0);
        let is_chip = ball == 0.0;
        let (size, by, folder) = if is_chip {
            (String::new(), "NXP AN3846", "Package_CSP")
        } else {
            (format!(" of {} mm", mm(ball)), "IPC-7351", "Package_BGA")
        };
        let about = format!(
            "Chip with {balls} balls{size} below it, pitch {} mm, body {} x {} mm, pads of {} mm by {by}",
            mm(pitch),
            mm(body[0]),
            mm(body[1]),
            mm(pad)
        );
        // Room for the tool that takes it off again: 1 mm, as IPC-7352 wants for balls.
        let [far, high] = [x + 1.0, y + 1.0];
        let text = (x.min(y) / 3.0).clamp(0.25, 1.0);
        let mut page = Page::flat(name, &about, "BGA", text, [-high, high]);
        page.shape(&[(-far, -high), (far, -high), (far, high), (-far, high)], 0.05, "F.CrtYd");
        let cut = (x.min(y) / 2.0).min(1.0);
        page.shape(&[(cut - x, -y), (x, -y), (x, y), (-x, y), (-x, cut - y)], 0.1, "F.Fab");
        let [x, y] = [x + 0.11, y + 0.11];
        page.shape(&[(-x, -y), (x, -y), (x, y), (-x, y)], 0.12, "F.SilkS");
        let places = self.places();
        // A mark beside row A, to be seen when the chip is on the board.
        let (tip, first) = (-x - 0.06 - ROOM / 2.0, -self.steps().1 * (self.rows - 1) as f64 / 2.0);
        page.fill(&[(tip, first), (tip - 0.4, first - 0.25), (tip - 0.4, first + 0.25)], "F.SilkS");
        let mut out = String::new();
        for (number, (x, y)) in places {
            let _ = write!(
                out,
                "(pad \"{number}\" smd circle (at {} {}) (size {pad} {pad}) \
                 (layers \"F.Cu\" \"F.Mask\" \"F.Paste\"))",
                mm(x),
                mm(y),
            );
        }
        if WITH_BODY.contains(&name) {
            let _ = write!(
                out,
                "(model \"${{KICAD10_3DMODEL_DIR}}/{folder}.3dshapes/{name}.step\" \
                 (offset (xyz 0 0 0)) (scale (xyz 1 1 1)) (rotate (xyz 0 0 0)))"
            );
        }
        page.add(&out);
        page.write()
    }
}

#[test]
fn rows_are_named_as_jedec_does() {
    let names: Vec<_> = [0, 7, 8, 13, 14, 19, 20, 33].map(row).into();
    assert_eq!(names, ["A", "H", "J", "P", "R", "Y", "AA", "AP"]);
}
