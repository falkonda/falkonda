//! Small parts that would stand up or sit askew in the oven, for the list of mistakes and its repairs.

use crate::checks::{Finding, Kind};
use ecad_board::Board;
use ecad_say::{Said, word};
use ecad_compute::Watch;
use ecad_finding::{Involved, Severity};
use ecad_mend::{Mend, Mender, Refusal, Settled};
use ecad_solder::{Fault, Kind as InOven, Look, Memory, Oven};
use std::sync::LazyLock;

/// What was worked out already. Most of a board stays as it is from one look to the next.
static KNOWN: LazyLock<Memory> = LazyLock::new(Memory::default);

const HOW_SURE: &str = word!("Worked out for an oven with hot air. Ovens differ, so it can be off by half.");

/// What was found, and what a person should know besides: that all is well, or what to order with the board.
pub(crate) fn look(board: &Board) -> (Vec<Finding>, Vec<Said>) {
    // Without its copper areas a pad looks as if it hung on nothing.
    let mut areas = board.zones.iter().filter(|z| z.keepout.is_none()).peekable();
    if areas.peek().is_some() && areas.all(|z| z.fills.is_empty()) {
        return (Vec::new(), Vec::new());
    }
    let look = Look::of(board, &Oven::default(), &KNOWN);
    let says = look.all_well().into_iter().chain(look.order(board)).collect();
    (look.faults.iter().map(|f| finding(board, f)).collect(), says)
}

fn finding(board: &Board, fault: &Fault) -> Finding {
    let f = &board.footprints[fault.small.part as usize];
    let at = f.transform.translate;
    let mut out = Finding::new(Kind::Solder(fault.kind), Severity::Warning, fault.text.clone(), at);
    let uuid = board.id_of(f.node).unwrap_or_default().to_owned();
    out.items.push(Involved { node: f.node, uuid, sheet: None, at, name: f.reference().to_owned() });
    if fault.kind == InOven::Stands {
        out.details.push(Said::known(HOW_SURE));
    }
    out
}

/// Works out how to help one part, on a board as it was when the finding was made.
pub(crate) fn mend(mender: &Mender, f: &Finding, watch: &Watch) -> Result<Mend, Refusal> {
    let oven = Oven::default();
    let look = Look::of(mender.board(), &oven, &KNOWN);
    let fault = look.faults.iter().find(|g| is_about(mender.board(), g, f));
    mender.level(fault.ok_or(Refusal::NoWay)?, &oven, watch)
}

fn is_about(board: &Board, fault: &Fault, f: &Finding) -> bool {
    let node = board.footprints[fault.small.part as usize].node;
    f.kind == Kind::Solder(fault.kind) && f.items.first().is_some_and(|i| i.node == node)
}

/// Helps all parts that can be helped, except those that somebody decided to leave.
pub(crate) fn mend_all(mender: Mender, wanted: &[Finding], watch: &Watch) -> (Mender, Vec<Settled>) {
    if wanted.is_empty() || watch.is_stopped() {
        return (mender, Vec::new());
    }
    let oven = Oven::default();
    let look = Look::of(mender.board(), &oven, &KNOWN);
    let is_wanted = |g: &&Fault| wanted.iter().any(|f| is_about(mender.board(), g, f));
    let faults: Vec<Fault> = look.faults.iter().filter(is_wanted).cloned().collect();
    let (mender, done, _) = mender.level_all(&faults, &oven, watch);
    (mender, done)
}

/// Whether the list has a finding that was settled.
pub(crate) fn is_settled(board: &Board, done: &[Settled], f: &Finding) -> bool {
    done.iter().any(|d| is_about(board, &d.fault, f))
}
