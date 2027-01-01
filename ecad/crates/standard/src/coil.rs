//! Inductors for the surface, with the pads that their makers ask for. One line of the table holds all
//! that have the same body, seen from above, and the same pads.

use crate::draw::{Page, mm};
use std::fmt::Write;

struct Coil {
    maker: &'static str,
    /// As in the names of the footprints, with a space between two.
    kinds: &'static str,
    /// Along the pads and across them.
    body: [f64; 2],
    /// How long a pad is along that line, how far apart the two are, and how wide they are.
    pads: [f64; 3],
    has_model: bool,
}

const fn coil(maker: &'static str, kinds: &'static str, body: [f64; 2], pads: [f64; 3]) -> Coil {
    Coil { maker, kinds, body, pads, has_model: true }
}

/// The same where there is no 3D body of the name.
const fn bare(maker: &'static str, kinds: &'static str, body: [f64; 2], pads: [f64; 3]) -> Coil {
    Coil { maker, kinds, body, pads, has_model: false }
}

/// Where the sheet gives the distance between the middles of the pads.
const fn apart(long: f64, middles: f64, wide: f64) -> [f64; 3] {
    [long, middles - long, wide]
}

/// Where the sheet gives the distance between their outer ends.
const fn ends(all: f64, gap: f64, wide: f64) -> [f64; 3] {
    [(all - gap) / 2.0, gap, wide]
}

const COILS: &[Coil] = &[
    // Sheet FXL, version 6.0 of 2025.
    coil("Changjiang", "FXL0412 FXL0420", [4.4, 4.2], ends(5.2, 2.2, 2.5)),
    bare("Changjiang", "FXL0410", [4.1, 4.1], ends(4.4, 2.2, 2.2)),
    coil("Changjiang", "FXL0518 FXL0530", [5.4, 5.2], ends(6.0, 2.2, 2.5)),
    coil(
        "Changjiang",
        "FXL0615 FXL0618 FXL0624 FXL0630 FXL0640 FXL0650",
        [7.0, 6.6],
        ends(8.4, 3.7, 3.5),
    ),
    coil("Changjiang", "FXL0840", [8.8, 8.2], ends(9.5, 4.0, 5.5)),
    coil("Changjiang", "FXL1030 FXL1040 FXL1050", [11.5, 10.0], ends(13.6, 5.4, 4.1)),
    coil("Changjiang", "FXL1340", [13.45, 12.8], ends(14.5, 8.0, 5.5)),
    coil("Changjiang", "FXL1350 FXL1360 FXL1365", [13.45, 12.6], ends(14.5, 8.0, 5.5)),
    coil("Changjiang", "FXL1770", [17.15, 17.15], ends(18.2, 11.2, 12.8)),
    coil("Changjiang", "FXL2213", [23.5, 22.0], ends(24.0, 12.5, 19.6)),
    // Sheet FTC, version A9 of 2023.
    coil("Changjiang", "FTC201610D", [2.0, 1.6], ends(2.0, 0.5, 1.6)),
    coil("Changjiang", "FTC322510S FTC322512S FTC322520S", [3.2, 2.5], ends(3.2, 0.9, 2.5)),
    coil(
        "Changjiang",
        "FTC303010D FTC303012D FTC303015D FTC303018D FTC303020D",
        [3.0, 3.0],
        ends(3.0, 0.8, 3.0),
    ),
    coil(
        "Changjiang",
        "FTC404010S FTC404012S FTC404020S FTC404030S",
        [4.1, 4.1],
        ends(4.1, 1.1, 4.1),
    ),
    coil("Changjiang", "FTC100765D", [1.0, 0.7], ends(1.1, 0.3, 0.8)),
    coil("Changjiang", "FTC121065S", [1.2, 1.0], ends(1.3, 0.3, 1.1)),
    coil("Changjiang", "FTC141207S FTC141208S FTC141265S", [1.4, 1.2], ends(1.5, 0.4, 1.3)),
    coil("Changjiang", "FTC160808S FTC160865S", [1.6, 0.8], ends(1.7, 0.5, 0.9)),
    coil(
        "Changjiang",
        "FTC201208S FTC201210S FTC201212S FTC201265S",
        [2.0, 1.2],
        ends(2.1, 0.5, 1.3),
    ),
    coil(
        "Changjiang",
        "FTC201607S FTC201608S FTC201610S FTC201612S FTC201655S FTC201665S",
        [2.0, 1.6],
        ends(2.1, 0.5, 1.7),
    ),
    coil(
        "Changjiang",
        "FTC252008S FTC252010S FTC252012S FTC252075S",
        [2.5, 2.0],
        ends(2.6, 0.7, 2.1),
    ),
    // Sheet FEXU, version 3.0 of 2026.
    bare(
        "Changjiang",
        "FEXU0412S FEXU0415S FEXU0420S FEXU0421S FEXU0430S FEXU0440S",
        [4.1, 4.1],
        ends(4.1, 1.1, 4.1),
    ),
    bare(
        "Changjiang",
        "FEXU0512S FEXU0518S FEXU0520S FEXU0524S FEXU0528S FEXU0530S FEXU0531S FEXU0540S",
        [5.2, 5.0],
        ends(5.5, 1.6, 5.3),
    ),
    bare("Changjiang", "FEXU5130S", [5.1, 5.3], ends(5.5, 1.7, 5.7)),
    bare("Changjiang", "FEXU5324S FEXU5330S FEXU5350S", [5.3, 5.5], ends(5.6, 1.3, 6.0)),
    bare(
        "Changjiang",
        "FEXU0630S FEXU0631S FEXU0640S FEXU0650S FEXU0660S",
        [6.2, 6.0],
        ends(6.5, 2.0, 6.3),
    ),
    bare(
        "Changjiang",
        "FEXU6415S FEXU6420S FEXU6424S FEXU6430S FEXU6440S FEXU6450S FEXU6460S",
        [6.4, 6.6],
        ends(6.8, 2.0, 7.0),
    ),
    bare(
        "Changjiang",
        "FEXU0715S FEXU0720S FEXU0730S FEXU0740S FEXU0750S FEXU0760S",
        [7.2, 7.0],
        ends(7.5, 2.4, 7.3),
    ),
    bare(
        "Changjiang",
        "FEXU0820S FEXU0830S FEXU0840S FEXU0854S FEXU0870S",
        [8.2, 8.0],
        ends(8.5, 2.6, 8.3),
    ),
    bare("Changjiang", "FEXU1030S FEXU1040S FEXU1050S", [10.2, 10.0], ends(10.5, 3.2, 10.3)),
    bare("Changjiang", "FEXU1230S FEXU1260S FEXU1265S", [12.2, 12.0], ends(12.5, 3.6, 12.3)),
    // Sheet SWPA of 2019, and 2015 for 6010 and 6012.
    coil("Sunlord", "SWPA252010S SWPA252012S", [2.5, 2.0], [0.85, 0.8, 2.0]),
    coil("Sunlord", "SWPA3010S SWPA3012S SWPA3015S", [3.0, 3.0], [0.8, 1.5, 2.7]),
    coil(
        "Sunlord",
        "SWPA4010S SWPA4012S SWPA4018S SWPA4020S SWPA4026S SWPA4030S",
        [4.0, 4.0],
        [1.1, 1.9, 3.7],
    ),
    coil("Sunlord", "SWPA5012S SWPA5020S SWPA5040S", [5.0, 5.0], [1.4, 2.3, 4.2]),
    bare("Sunlord", "SWPA5045S", [5.0, 5.0], [1.4, 2.3, 4.2]),
    coil("Sunlord", "SWPA6020S SWPA6028S SWPA6040S SWPA6045S", [6.0, 6.0], [1.7, 2.8, 5.7]),
    bare("Sunlord", "SWPA6010S SWPA6012S", [6.0, 6.0], [1.7, 2.8, 5.7]),
    coil("Sunlord", "SWPA8040S", [8.0, 8.0], [2.2, 3.8, 7.5]),
    bare("Sunlord", "SWPA8050S SWPA8060S SWPA8065S", [8.0, 8.0], [2.2, 3.8, 7.5]),
    // Sheet MWSA-S of 2023.
    coil("Sunlord", "MWSA0402S MWSA0412S", [4.4, 4.2], [1.5, 2.2, 2.5]),
    coil("Sunlord", "MWSA0503S MWSA0518S", [5.4, 5.2], [1.9, 2.2, 2.5]),
    coil(
        "Sunlord",
        "MWSA0602S MWSA0603S MWSA0604S MWSA0605S MWSA0615S MWSA0618S MWSA0624S",
        [7.0, 6.6],
        [2.35, 3.7, 3.5],
    ),
    coil("Sunlord", "MWSA0804S", [8.8, 8.2], [2.75, 4.0, 5.5]),
    coil("Sunlord", "MWSA1003S MWSA1005S", [11.5, 10.0], [4.1, 5.4, 4.1]),
    coil("Sunlord", "MWSA1004S", [11.0, 10.0], [4.1, 5.4, 4.1]),
    coil(
        "Sunlord",
        "MWSA1204S-R22 MWSA1204S-R47 MWSA1204S-R68 MWSA1204S-R82 MWSA1204S-1R0 MWSA1204S-1R5 \
         MWSA1204S-2R2 MWSA1204S-3R3 MWSA1204S-4R7 MWSA1204S-6R8 MWSA1204S-100 MWSA1204S-150 \
         MWSA1204S-220",
        [13.45, 12.8],
        [3.25, 8.0, 5.5],
    ),
    coil(
        "Sunlord",
        "MWSA1205S-R22 MWSA1205S-R36 MWSA1205S-R50 MWSA1205S-R68 MWSA1205S-R82 MWSA1205S-1R0 \
         MWSA1205S-1R5 MWSA1205S-2R2 MWSA1205S-3R3 MWSA1205S-4R7 MWSA1205S-6R8 MWSA1205S-100 \
         MWSA1205S-150 MWSA1205S-220 MWSA1205S-330 MWSA1205S-470 MWSA1206S-R68 MWSA1206S-1R5 \
         MWSA1206S-2R2 MWSA1206S-3R3 MWSA1206S-4R7 MWSA1206S-5R6 MWSA1206S-6R8 MWSA1206S-8R2 \
         MWSA1206S-100 MWSA1206S-120 MWSA1206S-150 MWSA1206S-180 MWSA1206S-220 MWSA1206S-270 \
         MWSA1206S-330 MWSA1206S-470 MWSA1206S-680 MWSA1206S-101 MWSA1206S-121 MWSA1206S-151 \
         MWSA1265S",
        [13.45, 12.6],
        [3.25, 8.0, 5.5],
    ),
    coil("Sunlord", "MWSA1707S", [17.15, 17.15], [3.5, 11.2, 12.8]),
    coil("Sunlord", "MWSA2213S", [23.5, 22.0], [5.75, 12.5, 19.6]),
    bare("SXN", "SMNR4030", [4.0, 4.0], [1.1, 1.9, 3.7]),
    // Coilcraft documents 806, 1529 and 745; 887 and 801; 804, 812 and 962; 863 and 856; 947 and 891; 1032;
    // Coilcraft documents 844E, 843, 287 and 1027: 9.4, 5.71 and 10.6 mm from middle to middle.
    coil("Coilcraft", "MSS1038T-XXX MSS1048T-XXX", [10.0, 10.2], apart(1.78, 9.4, 3.56)),
    coil("Coilcraft", "MOS6020-XXX", [6.8, 6.0], apart(1.39, 5.71, 2.54)),
    coil("Coilcraft", "XAL1513-153", [15.2, 16.2], apart(3.18, 10.6, 13.2)),
    // Sheet SWRB-S of 2022: I, J and H are length, distance and width of the pads.
    coil("Sunlord", "SWRB1204S SWRB1205S SWRB1207S", [12.5, 12.5], [2.9, 7.0, 5.4]),
    // Sheet SRR1210A: 7.3 between pads of 2.8 x 5.3.
    bare("Bourns", "SRR1210A", [12.0, 12.0], [2.8, 7.3, 5.3]),
    // Sheet P761: 1.9 between pads of 1.1 x 3.7; sheet P821: 12.5 between them, 24 over both, 19.6 wide.
    coil("Pulse", "PA4332", [4.2, 4.2], [1.1, 1.9, 3.7]),
    bare("Pulse", "PA4349", [23.5, 22.0], ends(24.0, 12.5, 19.6)),
    // Sheet SMDRI: F, G and H are length, distance and width of the pads.
    coil("SXN", "SMDRI62 SMDRI64", [6.8, 6.5], [1.4, 4.6, 1.9]),
    coil("SXN", "SMDRI73 SMDRI74", [7.5, 7.5], [1.6, 4.8, 2.2]),
    coil("SXN", "SMDRI124 SMDRI125 SMDRI127", [12.3, 12.3], [2.9, 7.0, 5.4]),
    // 1576.
    coil("Coilcraft", "XAL4020-XXX XAL4030-XXX XAL4040-XXX", [4.0, 4.0], apart(0.98, 2.37, 3.4)),
    bare("Coilcraft", "XxL4020 XxL4030 XxL4040", [4.0, 4.0], apart(0.98, 2.37, 3.4)),
    coil("Coilcraft", "XAL6020-XXX XAL6030-XXX XAL6060-XXX", [6.36, 6.56], apart(1.43, 4.04, 5.5)),
    coil("Coilcraft", "XAL1010-XXX XAL1030-XXX XAL1060-XXX", [10.0, 11.3], apart(2.38, 6.65, 9.0)),
    coil(
        "Coilcraft",
        "XAL7030-161 XAL7030-301 XAL7030-601 XAL7030-102 XAL7030-152 XAL7030-222 XAL7030-272 \
         XAL7030-332",
        [7.5, 7.5],
        [1.78, 2.94, 6.5],
    ),
    coil(
        "Coilcraft",
        "XAL7030-472 XAL7030-562 XAL7030-682 XAL7030-822 XAL7030-103",
        [7.5, 7.5],
        [1.58, 2.94, 6.5],
    ),
    coil(
        "Coilcraft",
        "XAL1510-472 XAL1510-682 XAL1510-822 XAL1510-103 XAL1510-153 XAL1510-223 XAL1510-333 \
         XAL1580-401 XAL1580-741 XAL1580-102 XAL1580-132 XAL1580-182 XAL1580-202 XAL1580-302 \
         XAL1580-452 XAL1580-532 XAL1580-612",
        [15.2, 16.2],
        apart(3.18, 10.6, 13.2),
    ),
    coil("Coilcraft", "XAL1350-XXX", [13.0, 14.0], apart(2.98, 8.6, 12.0)),
    bare("Coilcraft", "XGL5030-XXX", [5.28, 5.48], apart(1.18, 3.31, 4.7)),
    coil("Coilcraft", "XAL7070-XXX", [7.2, 7.5], apart(1.92, 4.82, 6.5)),
    // 991 and 871.
    coil("Coilcraft", "XAL5020-XXX", [5.48, 5.28], apart(1.18, 3.31, 4.7)),
    coil(
        "Coilcraft",
        "XAL7020-151 XAL7020-271 XAL7020-331 XAL7020-471 XAL7020-681 XAL7020-102 XAL7020-122 \
         XAL7020-152 XAL7020-222",
        [7.5, 7.5],
        apart(1.78, 4.72, 6.5),
    ),
    // 378, 462 and 1111.
    coil("Coilcraft", "MSS1038-XXX MSS1048-XXX", [10.2, 10.0], apart(1.78, 9.4, 3.56)),
    coil("Coilcraft", "MSS1583-XXX", [15.0, 15.0], apart(3.8, 11.5, 6.0)),
    // 720, coils of thick wire without a core.
    coil("Coilcraft", "1515SQ-47N", [4.06, 3.56], apart(1.78, 3.56, 4.45)),
    coil("Coilcraft", "1515SQ-68N", [5.33, 3.56], apart(1.78, 4.83, 4.45)),
    coil("Coilcraft", "1515SQ-82N", [5.84, 3.56], apart(1.78, 5.33, 4.45)),
    coil("Coilcraft", "2222SQ-90N", [5.21, 5.46], apart(2.16, 4.45, 6.48)),
    coil("Coilcraft", "2222SQ-111", [6.35, 5.59], apart(2.16, 5.84, 6.73)),
    coil("Coilcraft", "2222SQ-131", [6.73, 5.59], apart(2.16, 6.22, 6.73)),
    coil("Coilcraft", "2222SQ-161", [7.37, 5.59], apart(2.16, 6.6, 6.73)),
    coil("Coilcraft", "2222SQ-181", [8.13, 5.59], apart(2.16, 7.37, 6.73)),
    coil("Coilcraft", "2222SQ-221", [9.91, 5.59], apart(2.16, 9.14, 6.73)),
    coil("Coilcraft", "2222SQ-271", [11.68, 5.59], apart(2.16, 10.67, 6.73)),
    coil("Coilcraft", "2222SQ-301", [11.94, 5.72], apart(2.16, 11.18, 6.73)),
    coil("Coilcraft", "2929SQ-331", [10.29, 7.49], apart(2.29, 9.53, 8.26)),
    coil("Coilcraft", "2929SQ-361", [11.3, 7.49], apart(2.29, 10.541, 8.26)),
    coil("Coilcraft", "2929SQ-391", [12.32, 7.49], apart(2.29, 11.56, 8.26)),
    coil("Coilcraft", "2929SQ-431", [13.21, 7.49], apart(2.29, 12.45, 8.26)),
    coil("Coilcraft", "2929SQ-501", [14.0, 7.49], apart(2.29, 13.21, 8.26)),
    // 190 and 285, bodies as large as they may be.
    bare(
        "Coilcraft",
        "1008HQ_2520Metric 1008HQ_2520Metric_LowProfile",
        [2.92, 2.79],
        [1.02, 1.27, 2.54],
    ),
    bare("Coilcraft", "0604HQ_1610Metric", [1.85, 1.37], [0.63, 0.63, 1.35]),
    // Sheet BMRx. It gives 5 mm for F00131360 and 5.5 mm for G00131360, whose leads are alike.
    coil("Chilisin", "BMRx00040412 BMRA00040415 BMRA00040420", [4.6, 4.1], apart(1.5, 3.7, 2.5)),
    coil(
        "Chilisin",
        "BMRB00050512 BMRx00050515 BMRB00050518 BMRA00050520 BMRA00050530",
        [5.7, 5.4],
        apart(1.9, 4.1, 2.5),
    ),
    coil("Chilisin", "BMRx00050512-B BMRB00050518-B", [5.4, 5.2], apart(1.9, 4.1, 2.5)),
    coil(
        "Chilisin",
        "BMRB00060612 BMRx00060615 BMRB00060618 BMRB00060624 BMRx00060630 BMRB00060650",
        [7.3, 6.6],
        apart(2.35, 6.05, 3.5),
    ),
    coil("Chilisin", "BMRG00101030 BMRF00101040", [11.6, 10.1], apart(3.5, 9.5, 4.0)),
    coil("Chilisin", "BMRF00131350", [13.8, 12.6], apart(4.0, 10.5, 5.0)),
    coil("Chilisin", "BMRF00131360 BMRG00131360", [13.8, 12.6], apart(4.0, 10.5, 5.5)),
    coil("Chilisin", "BMRF00171770", [17.15, 17.15], apart(3.5, 14.7, 12.8)),
    // Sheet BWVS.
    coil("Chilisin", "BWVS00404012", [4.0, 4.0], [1.5, 1.2, 4.2]),
    coil("Chilisin", "BWVS00404018 BWVS00404026", [4.0, 4.0], [1.2, 1.6, 3.7]),
    coil("Chilisin", "BWVS00505020 BWVS00505040", [5.0, 5.0], [1.5, 2.1, 4.0]),
    coil("Chilisin", "BWVS00606020 BWVS00606028", [6.0, 6.0], [1.6, 2.9, 5.7]),
    coil("Chilisin", "BWVS00606045", [6.0, 6.0], [2.0, 2.4, 5.7]),
    coil("Chilisin", "BWVS00808040", [8.0, 8.0], [2.5, 3.4, 7.5]),
    // Sheet DLG, its columns I, J and H.
    bare("Ferrocore", "DLG-0302", [3.0, 2.8], [1.4, 0.8, 3.0]),
    bare("Ferrocore", "DLG-0403", [4.5, 4.0], [1.75, 1.5, 4.5]),
    bare("Ferrocore", "DLG-0504", [5.8, 5.2], [2.15, 1.7, 5.5]),
    bare("Ferrocore", "DLG-0703 DLG-0705", [7.8, 7.0], [3.0, 2.0, 7.5]),
    bare("Ferrocore", "DLG-1004 DLG-1005", [10.0, 9.0], [3.75, 2.5, 9.5]),
    // P767 and P820.
    coil("Pulse", "PA4340", [6.0, 5.4], [2.0, 2.5, 1.8]),
    coil("Pulse", "PA4341", [7.1, 6.6], ends(8.0, 3.7, 3.4)),
    // Catalogue of coils for cars, ETQP and PCC.
    coil("Panasonic", "PCC-M0530M PCC-M0540M", [5.5, 5.0], ends(7.2, 2.2, 3.6)),
    coil("Panasonic", "PCC-M0630M PCC-M0645M", [6.5, 6.0], ends(8.8, 2.8, 3.6)),
    coil("Panasonic", "PCC-M0750M PCC-M0754M", [7.5, 7.0], ends(10.0, 2.8, 3.6)),
    coil("Panasonic", "PCC-M0850M PCC-M0854M", [8.5, 8.0], ends(12.4, 3.8, 4.0)),
    coil("Panasonic", "PCC-M1050M PCC-M1054M", [10.7, 10.0], ends(13.7, 6.1, 4.8)),
    coil("Panasonic", "PCC-M1040ML", [10.9, 10.0], ends(12.7, 5.8, 5.0)),
    coil("Panasonic", "PCC-M1050ML PCC-M1060ML", [10.9, 10.0], ends(13.9, 6.5, 7.9)),
    // Sheet of 2026-08-05.
    coil("APV", "ANR252010 ANR252012", [2.5, 2.0], [0.85, 0.8, 2.2]),
    coil("APV", "ANR3010 ANR3012 ANR3015", [3.0, 3.0], [0.8, 1.5, 2.7]),
    coil("APV", "ANR4010 ANR4012 ANR4018 ANR4020 ANR4026 ANR4030", [4.0, 4.0], [1.1, 1.9, 3.7]),
    coil("APV", "ANR5012 ANR5020 ANR5040 ANR5045", [5.0, 5.0], [1.4, 2.3, 4.2]),
    coil("APV", "ANR6020 ANR6028 ANR6045", [6.0, 6.0], [1.7, 2.8, 5.7]),
    coil("APV", "ANR8040 ANR8065", [8.0, 8.0], [2.2, 3.8, 7.5]),
    // Sheets 74438335068, 744383360033, 74438356010, 74438357082; 744323020, 7443552150, 7443550820,
    // 7443551131; 744309047; 74439346068, 74439358068; 74479298222, 74479332257110, 74479320165222.
    coil("Wuerth", "MAPI-4020 MAPI-4030", [4.1, 4.1], [0.98, 1.39, 3.7]),
    coil("Wuerth", "HCM-1050", [10.2, 7.0], ends(10.35, 6.35, 3.05)),
    coil("Wuerth", "HCI-1040", [10.2, 10.2], [3.5, 4.5, 4.0]),
    coil("Wuerth", "HCI-1350 HCI-1365", [12.8, 12.8], [4.5, 6.0, 5.0]),
    coil("Wuerth", "HCM-1390", [12.5, 13.0], ends(15.0, 10.0, 5.0)),
    coil("Wuerth", "XHMI-6060", [6.65, 6.45], [1.45, 2.55, 5.5]),
    coil("Wuerth", "XHMI-8080", [8.8, 8.3], [1.6, 3.4, 7.35]),
    coil("Wuerth", "PMCI-201610 PMFI-201610_PMCI-compatible", [2.0, 1.6], [0.8, 0.8, 1.8]),
    coil(
        "Wuerth",
        "PMCI-322510 PMCI-322512 PMCI-322515 PMFI-322512_PMCI-compatible",
        [3.2, 2.5],
        [1.2, 1.7, 2.8],
    ),
    coil("Wuerth", "PMFI-201610", [2.0, 1.6], apart(1.0, 1.5, 1.8)),
    coil("Wuerth", "PMFI-322512", [3.2, 2.5], apart(1.2, 2.5, 2.9)),
    coil("Wuerth", "MAPI-3015 MAPI-3020", [3.0, 3.0], ends(3.4, 0.8, 3.4)),
    coil("Wuerth", "HCI-1030", [10.6, 10.6], [3.8, 3.9, 3.5]),
    // Documents 34299, 34197, 34253, 34241, 34313, 34363, 34105 and 34296; 34018, 34020 and 34021. KiCad's
    // pads for the 5050 end 0.5 mm nearer, which none of the sheets has.
    coil("Vishay", "IHLP-1212", [3.0, 3.0], [1.5, 1.2, 1.2]),
    coil("Vishay", "IHLP-1616", [4.45, 4.06], ends(5.639, 1.93, 2.286)),
    coil("Vishay", "IHLP-2020", [5.49, 5.18], ends(6.756, 2.946, 2.79)),
    coil("Vishay", "IHLP-5050", [13.2, 12.9], ends(14.732, 8.255, 4.95)),
    coil("Vishay", "IHSM-3825", [11.18, 6.35], [4.572, 5.08, 5.588]),
    coil("Vishay", "IHSM-5832", [16.26, 8.13], [6.604, 8.763, 7.366]),
    coil("Vishay", "IHSM-7832", [21.34, 8.13], [6.604, 13.462, 7.366]),
    coil("Vishay", "IHLP-2525", [6.86, 6.47], ends(8.255, 3.429, 3.429)),
    coil("Vishay", "IHLP-3232", [8.64, 8.18], ends(9.652, 4.826, 5.334)),
    coil("Vishay", "IHLP-4040", [10.795, 10.16], ends(12.192, 5.842, 4.953)),
    coil("Vishay", "IHLP-6767", [17.15, 17.15], ends(18.16, 12.42, 12.45)),
    // Catalogue SLF of 2013, sheet VLF10045 of 2008.
    coil("TDK", "SLF6025 SLF6028 SLF6045", [6.0, 6.0], [1.5, 4.0, 2.2]),
    coil("TDK", "SLF7032 SLF7045 SLF7055", [7.0, 7.0], [1.5, 4.8, 2.2]),
    coil("TDK", "SLF10145 SLF10165", [10.1, 10.1], [2.5, 5.6, 3.2]),
    coil("TDK", "SLF12555 SLF12565 SLF12575", [12.5, 12.5], [2.6, 8.5, 3.2]),
    bare("TDK", "VLF10045", [10.0, 9.7], ends(10.7, 7.3, 3.6)),
    // Each has a sheet of its own.
    coil("Bourns-", "SRN4018", [4.0, 4.0], ends(4.55, 1.55, 3.6)),
    bare("Bourns-", "SRN6028", [6.0, 6.0], ends(6.3, 3.1, 5.7)),
    coil("Bourns", "SRN6045TA", [6.0, 6.0], ends(6.5, 1.8, 5.1)),
    bare("Bourns", "SRN8040TA", [8.0, 8.0], ends(8.5, 2.8, 6.6)),
    bare("Bourns", "SRP7028A_7.3x6.6mm", [7.3, 6.6], ends(8.4, 2.5, 3.5)),
    bare("Bourns", "SRR1208_12.7x12.7mm", [12.7, 12.7], [4.0, 6.0, 7.0]),
    bare("Bourns-", "SRU8028_8.0x8.0mm", [8.0, 8.0], [2.0, 5.8, 3.2]),
    // Sheets APH of 2026 and AWLU of 2025.
    coil("APV", "APH0412 APH0420", [4.4, 4.2], [1.5, 2.2, 2.5]),
    coil("APV", "APH0518 APH0530", [5.4, 5.2], [1.9, 2.2, 2.5]),
    bare("APV", "APH0515 APH0520", [5.4, 5.2], [1.9, 2.2, 2.5]),
    coil(
        "APV",
        "APH0615 APH0618 APH0620 APH0624 APH0630 APH0640 APH0650",
        [7.0, 6.6],
        [2.35, 3.7, 3.5],
    ),
    coil("APV", "APH0840 APH0850", [8.8, 8.0], [3.0, 4.0, 4.1]),
    coil("APV", "APH1030 APH1040 APH1050", [11.0, 10.0], [4.1, 5.4, 4.1]),
    coil("APV", "APH1240 APH1250 APH1260 APH1265", [13.45, 12.8], [4.1, 6.5, 5.5]),
    coil("APV", "APH1770", [17.65, 17.0], [3.5, 11.2, 12.8]),
    coil("APV", "APH2213", [23.5, 22.0], [5.75, 12.5, 19.6]),
    bare("APV", "AWLU0412 AWLU0415 AWLU0420 AWLU0421 AWLU0430", [4.1, 4.1], ends(4.1, 1.1, 4.1)),
    bare(
        "APV",
        "AWLU0512 AWLU0520 AWLU0524 AWLU0528 AWLU0530 AWLU0531 AWLU0540",
        [5.2, 5.0],
        ends(5.5, 1.6, 5.3),
    ),
    bare("APV", "AWLU5524 AWLU5530", [5.3, 5.5], ends(5.6, 1.3, 6.0)),
    bare("APV", "AWLU0630 AWLU0631 AWLU0640 AWLU0650 AWLU0660", [6.2, 6.0], ends(6.5, 2.0, 6.3)),
    bare("APV", "AWLU6615 AWLU6620 AWLU6630", [6.4, 6.6], ends(6.8, 2.0, 7.0)),
    bare(
        "APV",
        "AWLU0715 AWLU0720 AWLU0730 AWLU0740 AWLU0750 AWLU0760",
        [7.2, 7.0],
        ends(7.5, 2.4, 7.3),
    ),
    bare("APV", "AWLU1030 AWLU1040 AWLU1050 AWLU1060", [10.2, 10.0], ends(10.5, 3.2, 10.3)),
    bare("APV", "AWLU1230 AWLU1260 AWLU1265", [12.2, 12.0], ends(12.5, 3.6, 12.3)),
    // Sheet SL0420 to 1265 of 2024.
    coil("TechFuse", "SL0420", [4.5, 4.1], ends(4.95, 2.15, 2.3)),
    coil("TechFuse", "SL0520 SL0530", [5.7, 5.2], ends(5.2, 2.0, 2.5)),
    coil("TechFuse", "SL0620 SL0624 SL0630 SL0650", [7.1, 6.6], ends(8.4, 3.6, 3.5)),
    coil("TechFuse", "SL1040 SL1050", [11.0, 10.5], ends(12.5, 6.0, 4.0)),
    coil("TechFuse", "SL1250 SL1265", [13.5, 12.8], ends(14.5, 8.0, 4.5)),
    // Sheet CKCS.
    coil("Cenker", "CKCS201610", [2.0, 1.6], [0.8, 0.6, 1.8]),
    coil("Cenker", "CKCS252010 CKCS252012", [2.5, 2.0], [1.1, 0.6, 2.0]),
    coil("Cenker", "CKCS3012 CKCS3015", [3.0, 3.0], [1.4, 0.7, 2.7]),
    coil("Cenker", "CKCS4018 CKCS4020", [4.0, 4.0], [1.7, 1.0, 3.7]),
    coil("Cenker", "CKCS4030", [4.0, 4.0], [1.9, 0.8, 3.7]),
    coil("Cenker", "CKCS5020", [5.0, 5.0], [2.3, 0.9, 4.2]),
    coil("Cenker", "CKCS5040", [5.0, 5.0], [2.2, 1.1, 4.2]),
    coil("Cenker", "CKCS6020 CKCS6028 CKCS6045", [6.0, 6.0], [2.4, 1.8, 5.7]),
    coil("Cenker", "CKCS8040 CKCS8060 CKCS8080", [8.0, 8.0], [2.7, 3.1, 7.5]),
    // Sheets NR of 2009 and 2011, NRS, NRV and NRH, and MD of 2018.
    bare("Taiyo-Yuden", "NR-20xx MD-2020", [2.0, 2.0], apart(0.65, 1.35, 2.0)),
    bare("Taiyo-Yuden", "NR-24xx", [2.4, 2.4], apart(0.7, 1.45, 2.0)),
    bare("Taiyo-Yuden", "NR-30xx MD-3030", [3.0, 3.0], apart(0.8, 2.2, 2.7)),
    bare("Taiyo-Yuden", "NR-40xx MD-4040", [4.0, 4.0], apart(1.2, 2.8, 3.7)),
    bare("Taiyo-Yuden", "NR-50xx", [4.9, 4.9], apart(1.5, 3.6, 4.0)),
    bare("Taiyo-Yuden", "NR-60xx", [6.0, 6.0], apart(1.6, 4.7, 5.7)),
    bare("Taiyo-Yuden", "NR-80xx", [8.0, 8.0], apart(1.8, 5.6, 7.5)),
    bare("Taiyo-Yuden", "NR-10050_9.8x10.0mm", [9.8, 10.0], [2.6, 5.4, 4.5]),
    bare("Taiyo-Yuden", "MD-1616", [1.64, 1.64], apart(0.5, 1.1, 1.65)),
    bare("Taiyo-Yuden", "MD-5050", [4.9, 4.9], apart(1.5, 3.6, 4.2)),
    // Each has a sheet of its own.
    coil("Bourns", "SRR1260", [12.5, 12.5], [2.9, 7.0, 5.4]),
    coil("Coilcraft", "MSS1260-XXX MSS1278-XXX", [12.0, 12.0], apart(4.0, 8.5, 5.5)),
    // Sheet FXL-B of 2026. Left out: FXL1175B, whose height is not that of its name.
    bare("Changjiang", "FXL0412B FXL0415B FXL0420B", [4.45, 4.2], ends(5.1, 1.7, 2.5)),
    bare(
        "Changjiang",
        "FXL0515B FXL0518B FXL0520B FXL0530B FXL0540B",
        [5.6, 5.2],
        ends(6.2, 1.9, 2.5),
    ),
    bare(
        "Changjiang",
        "FXL0615B FXL0618B FXL0620B FXL0624B FXL0628B FXL0630B FXL0640B FXL0650B",
        [7.1, 6.6],
        ends(7.8, 2.9, 3.5),
    ),
    bare(
        "Changjiang",
        "FXL0820B FXL0830B FXL0840B FXL0850B FXL0860B",
        [8.7, 8.0],
        ends(9.0, 4.5, 3.5),
    ),
    bare(
        "Changjiang",
        "FXL1020B FXL1024B FXL1025B FXL1030B FXL1040B FXL1045B FXL1050B FXL1060B",
        [11.5, 10.2],
        ends(11.8, 6.0, 3.5),
    ),
    bare("Changjiang", "FXL1075B", [11.5, 10.2], ends(11.8, 6.0, 4.5)),
    bare(
        "Changjiang",
        "FXL1235B FXL1240B FXL1250B FXL1260B FXL1265B",
        [14.5, 12.8],
        ends(14.1, 7.6, 4.5),
    ),
    coil("Changjiang", "FNR252010S FNR252012S", [2.5, 2.0], [0.85, 0.8, 2.0]),
    bare("Coilcraft", "LPS5030", [4.8, 4.8], ends(5.51, 3.4, 3.4)),
    bare("Abracon", "ASPI-0630LR", [7.1, 6.6], ends(8.4, 3.7, 3.4)),
    bare("Abracon", "ASPI-3012S", [3.0, 3.0], [0.8, 1.5, 2.7]),
    bare("Abracon", "ASPI-4030S", [4.0, 4.0], [1.1, 1.9, 3.4]),
    bare("Wuerth", "WE-PD-Typ-M-Typ-S", [7.3, 7.3], ends(8.0, 4.8, 2.2)),
    bare("Wuerth", "WE-PD-Typ-M-Typ-S_Handsoldering", [7.3, 7.3], ends(12.0, 4.8, 2.2)),
    bare("Wuerth", "WE-PD2-Typ-XL", [10.0, 9.0], ends(10.0, 2.5, 9.5)),
    bare("Wuerth", "WE-PDF", [10.2, 10.2], ends(10.6, 5.8, 3.4)),
    bare("Wuerth", "WE-PDF_Handsoldering", [10.2, 10.2], ends(14.6, 5.8, 3.4)),
];

pub(crate) fn all() -> Vec<(String, String)> {
    let each = |c: &'static Coil| {
        let hands: &[bool] = if c.kinds.contains("NR-") { &[false, true] } else { &[false] };
        (c.kinds.split_whitespace())
            .flat_map(move |kind| hands.iter().map(move |&hand| (kind, hand)))
            // KiCad has these pads for the whole series NR.
            .filter(|(kind, by_hand)| !by_hand || kind.starts_with("NR-"))
            .map(move |(kind, by_hand)| c.file(kind, by_hand))
    };
    COILS.iter().flat_map(each).collect()
}

impl Coil {
    fn file(&self, kind: &str, by_hand: bool) -> (String, String) {
        let [mut long, gap, mut wide] = self.pads;
        // Some of KiCad's have a dash after the maker.
        let maker = self.maker.trim_end_matches('-');
        let dash = if maker == self.maker { '_' } else { '-' };
        let mut name = format!("L_{maker}{dash}{kind}");
        let longer = ", longer for soldering by hand";
        let mut hand = if kind.ends_with("_Handsoldering") { longer } else { "" };
        if by_hand {
            // Room for the tip of the iron outside.
            long += 1.0;
            wide += 0.2;
            name += "_HandSoldering";
            hand = longer;
        }
        let kind = kind.trim_end_matches("-XXX").split('_').next().expect("there is one at least");
        let [x, y] = self.body.map(|v| v / 2.0);
        let about = format!(
            "Inductor, {} {kind}, {} x {} mm, pads as the maker wants them{hand}",
            maker.replace('-', " "),
            mm(self.body[0]),
            mm(self.body[1])
        );
        let (inner, outer) = (gap / 2.0, gap / 2.0 + long);
        let end = [x.max(outer) + 0.25, y.max(wide / 2.0) + 0.25];
        let text = (x / 2.0).min(1.2 * y).clamp(0.25, 1.0);
        let mut page = Page::flat(&name, &about, "inductor", text, [-end[1], end[1]]);
        page.shape(&[(-x, -y), (x, -y), (x, y), (-x, y)], 0.1, "F.Fab");
        let [a, b] = end;
        page.shape(&[(-a, -b), (a, -b), (a, b), (-a, b)], 0.05, "F.CrtYd");
        // Beside the body: from corner to corner where the pads are narrower, else between them.
        let line = y + 0.11;
        let to = if line > wide / 2.0 + 0.27 { x + 0.11 } else { inner - 0.27 };
        if to > 0.1 {
            for y in [-line, line] {
                page.line((-to, y), (to, y), 0.12, "F.SilkS");
            }
            // Down to the pads where they do not reach out of the body.
            if to > x && outer < x - 0.16 {
                for x in [-to, to] {
                    page.line((x, -line), (x, line), 0.12, "F.SilkS");
                }
            } else if to > x {
                let stop = wide / 2.0 + 0.27;
                for (x, side) in [(-to, -1.0), (-to, 1.0), (to, -1.0), (to, 1.0)] {
                    if line - stop > 0.1 {
                        page.line((x, side * line), (x, side * stop), 0.12, "F.SilkS");
                    }
                }
            }
        }
        let mut out = String::new();
        for (number, side) in [(1, -1.0), (2, 1.0)] {
            let _ = write!(
                out,
                "(pad \"{number}\" smd roundrect (at {} 0) (size {} {}) \
                 (layers \"F.Cu\" \"F.Mask\" \"F.Paste\") (roundrect_rratio {}))",
                mm(side * (inner + long / 2.0)),
                mm(long),
                mm(wide),
                mm((0.25 / long.min(wide)).min(0.25))
            );
        }
        if self.has_model {
            let _ = write!(
                out,
                "(model \"${{KICAD10_3DMODEL_DIR}}/Inductor_SMD.3dshapes/{name}.step\" \
                 (offset (xyz 0 0 0)) (scale (xyz 1 1 1)) (rotate (xyz 0 0 0)))"
            );
        }
        page.add(&out);
        (name, page.write())
    }
}
