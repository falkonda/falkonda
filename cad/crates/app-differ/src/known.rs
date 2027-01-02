//! Stops the build when a part or an assembly got something new that comparing and merging don't know: a merge would drop it without a word.
//!
//! What to do for a new field, before its name goes in here:
//! - `compare.rs`: a line in `part` or `assembly`, most often `record(Kind::…, At::…, &a.new, &b.new, …)`, so that a change is found and named.
//! - `merge.rs`: a line in `part` or `assembly` with `j.record(…)` for one value, or `by_name(…)` for a list of things with names or numbers.
//! - `take.rs`: a line for its `At`, so that one change can be taken over or brought back.
//! - Does it name faces, steps or bodies? `remap_part` in `merge.rs`. Components, joints or links? `renumber` in `team.rs`, and `tell_swept` there if it goes with them.
//! - `tests/common/mod.rs`: one or two random changes of it, and `KINDS` counts them.
use app_doc::assembly::Assembly;
use app_doc::{Item, Part, Project, Variant, setup::Setup};

/// Without `..`, so that each new field is an error here.
const _: fn(&Project, &Item, &Part, &Variant, &Assembly, &Setup) = |project, item, part, variant, assembly, setup| {
    let Project { name: _, items: _, last: _ } = project;
    let Item { id: _, what: _ } = item;
    // `others` stands in no file and follows from the other parts
    let Part { name: _, material: _, params: _, steps: _, now: _, last: _, bodies: _, faces: _, variants: _, variant: _, pic: _, sheets: _, trial: _, remarks: _, print: _, mill: _, charts: _, brake: _, cloth: _, others: _ } = part;
    let Variant { name: _, v: _, off: _, material: _, no: _ } = variant;
    let Assembly { name: _, mech: _, comps: _, grips: _, drives: _, poses: _, setups: _, setup: _, meant: _, sheets: _, runs: _, robot: _, howto: _, stacks: _, remarks: _, cables: _, pic: _, trial: _, manys: _, duties: _, gears: _ } = assembly;
    let Setup { id: _, name: _, out: _, rows: _, of: _, last: _ } = setup;
};
