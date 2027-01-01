// Made from KiCad's source and changed, 2026. Copyright The KiCad Developers, GPL-3.0-or-later; see NOTICES.txt.
//! The kinds of findings, with the names that KiCad has for them in projects and reports. How bad
//! each is follows from [`ecad_rules::Settings::severity`].


use ecad_say::word;

macro_rules! kinds {
    ($($name:ident, $key:literal, $title:expr;)*) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub enum Kind {
            $($name,)*
        }

        impl Kind {
            pub const ALL: &[Kind] = &[$(Kind::$name,)*];

            /// The name in project files and reports.
            pub fn key(self) -> &'static str {
                match self {
                    $(Kind::$name => $key,)*
                }
            }

            pub fn title(self) -> &'static str {
                match self {
                    $(Kind::$name => $title,)*
                }
            }

            pub fn parse(key: &str) -> Option<Kind> {
                Kind::ALL.iter().copied().find(|k| k.key() == key)
            }
        }
    };
}

kinds! {
    UnconnectedItems, "unconnected_items", word!("Missing connection between items");
    ShortingItems, "shorting_items", word!("Items shorting two nets");
    ItemsNotAllowed, "items_not_allowed", word!("Items not allowed");
    TextOnEdgeCuts, "text_on_edge_cuts", word!("Text or graphic on Edge.Cuts layer");
    Clearance, "clearance", word!("Clearance violation");
    Creepage, "creepage", word!("Creepage violation");
    TracksCrossing, "tracks_crossing", word!("Tracks crossing");
    CopperEdgeClearance, "copper_edge_clearance", word!("Board edge clearance violation");
    IsolatedCopper, "isolated_copper", word!("Isolated copper fill");
    StarvedThermal, "starved_thermal", word!("Thermal relief connection to zone incomplete");
    ViaDangling, "via_dangling", word!("Via is not connected or connected on only one layer");
    TrackDangling, "track_dangling", word!("Track has unconnected end");
    HoleToHole, "hole_to_hole", word!("Drilled hole too close to other hole");
    HolesCoLocated, "holes_co_located", word!("Drilled holes co-located");
    HoleClearance, "hole_clearance", word!("Hole clearance violation");
    TrackWidth, "track_width", word!("Track width");
    TrackAngle, "track_angle", word!("Track angle");
    TrackSegmentLength, "track_segment_length", word!("Track segment length");
    AnnularWidth, "annular_width", word!("Annular width");
    ConnectionWidth, "connection_width", word!("Copper connection too narrow");
    DrillOutOfRange, "drill_out_of_range", word!("Hole size out of range");
    ViaDiameter, "via_diameter", word!("Via diameter");
    Padstack, "padstack", word!("Padstack is questionable");
    PadstackInvalid, "padstack_invalid", word!("Padstack is not valid");
    MicroviaDrillOutOfRange, "microvia_drill_out_of_range", word!("Microvia hole size out of range");
    MalformedMicroviaStackSpan, "malformed_microvia_stack_span", word!("Microvia stack has malformed span");
    MicroviaStackNotFilled, "microvia_stack_not_filled", word!("Microvia under microvia not filled");
    MicroviaStackDepth, "microvia_stack_depth", word!("Microvia stack too deep");
    HoleAspectRatio, "hole_aspect_ratio", word!("Hole too deep for its diameter");
    MicroviaCrossesCore, "microvia_crosses_core", word!("Microvia crosses core material");
    MicroviaSpansDielectrics, "microvia_spans_dielectrics", word!("Microvia spans more than one dielectric");
    CourtyardsOverlap, "courtyards_overlap", word!("Courtyards overlap");
    MissingCourtyard, "missing_courtyard", word!("Footprint has no courtyard defined");
    MalformedCourtyard, "malformed_courtyard", word!("Footprint has malformed courtyard");
    PthInsideCourtyard, "pth_inside_courtyard", word!("PTH inside courtyard");
    NpthInsideCourtyard, "npth_inside_courtyard", word!("NPTH inside courtyard");
    ItemOnDisabledLayer, "item_on_disabled_layer", word!("Item on a disabled copper layer");
    InvalidOutline, "invalid_outline", word!("Board has malformed outline");
    MissingFootprint, "missing_footprint", word!("Missing footprint");
    DuplicateFootprints, "duplicate_footprints", word!("Duplicate footprints");
    ExtraFootprint, "extra_footprint", word!("Extra footprint");
    NetConflict, "net_conflict", word!("Pad net doesn't match schematic");
    FootprintSymbolMismatch, "footprint_symbol_mismatch", word!("Footprint attributes don't match symbol");
    FootprintFiltersMismatch, "footprint_filters_mismatch", word!("Footprint doesn't match symbol's footprint filters");
    FootprintTypeMismatch, "footprint_type_mismatch", word!("Footprint component type doesn't match footprint pads");
    LibFootprintIssues, "lib_footprint_issues", word!("Footprint not found in libraries");
    LibFootprintMismatch, "lib_footprint_mismatch", word!("Footprint doesn't match copy in library");
    ThroughHolePadWithoutHole, "through_hole_pad_without_hole", word!("Through hole pad has no hole");
    Footprint, "footprint", word!("Footprint is not valid");
    FootprintScaledWithPads, "footprint_scaled_with_pads", word!("Footprint with pads is scaled (physical part size unchanged)");
    UnresolvedVariable, "unresolved_variable", word!("Unresolved text variable");
    AssertionFailure, "assertion_failure", word!("Assertion failure");
    GenericWarning, "generic_warning", word!("Warning");
    GenericError, "generic_error", word!("Error");
    CopperSliver, "copper_sliver", word!("Copper sliver");
    SolderMaskBridge, "solder_mask_bridge", word!("Solder mask aperture bridges items with different nets");
    SilkOverCopper, "silk_over_copper", word!("Silkscreen clipped by solder mask");
    SilkEdgeClearance, "silk_edge_clearance", word!("Silkscreen clipped by board edge");
    SilkOverlap, "silk_overlap", word!("Silkscreen clearance");
    TextHeight, "text_height", word!("Text height out of range");
    LineWidth, "line_width", word!("Line width out of range");
    LengthOutOfRange, "length_out_of_range", word!("Track length out of range");
    NetChainStubLength, "net_chain_stub_length", word!("Net chain stub length out of range");
    NetChainReturnPath, "net_chain_return_path", word!("Net chain routed without continuous copper on the required reference layer");
    NetChainTuningProfiles, "net_chain_tuning_profiles", word!("Net chain nets do not have consistent tuning profile assignment");
    SkewOutOfRange, "skew_out_of_range", word!("Skew between tracks out of range");
    TooManyVias, "too_many_vias", word!("Too many or too few vias on a connection");
    DiffPairGapOutOfRange, "diff_pair_gap_out_of_range", word!("Differential pair gap out of range");
    DiffPairUncoupledLengthTooLong, "diff_pair_uncoupled_length_too_long", word!("Differential uncoupled length too long");
    MirroredTextOnFrontLayer, "mirrored_text_on_front_layer", word!("Mirrored text on front layer");
    NonmirroredTextOnBackLayer, "nonmirrored_text_on_back_layer", word!("Non-Mirrored text on back layer");
    MissingTuningProfile, "missing_tuning_profile", word!("Missing tuning profile");
    TuningProfileTrackGeometries, "tuning_profile_track_geometries", word!("Tuning profile track geometries");
    TrackOnPostMachinedLayer, "track_on_post_machined_layer", word!("Track connected to post-machined or backdrilled layer");
    TrackNotCenteredOnVia, "track_not_centered_on_via", word!("Track endpoint not centered on via");
    FootprintSymbolFieldMismatch, "footprint_symbol_field_mismatch", word!("Footprint field does not match symbol field");
    ViaStitchOverlap, "via_stitch_overlap", word!("Via-stitching zones overlap for same net");
    CopperOutsideBoard, "copper_outside_board", word!("Copper outside board outline");
}
