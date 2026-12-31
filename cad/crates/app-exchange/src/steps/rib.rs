//! Ribs and webs.
use super::*;
use cadmpeg_ir::design::ops::swept::{Rib, RibGrowth};
use cadmpeg_ir::design::options::NativeOption;

impl Maker<'_> {
    pub(super) fn rib(&mut self, e: &Rib, id: &FeatureId) -> Vec<Way> {
        // one that ends at a depth of its own, before it meets the part, has no match here
        if matches!(e.extent, Some(Limit::Amount(_))) { return vec![]; }
        let mut thick: Vec<(Said, Vec<st::Stands>)> = match &e.thickness {
            Some(Thickness::Symmetric(t)) => self.sums.len(t).map(|t| (t, vec![st::Stands::Middle])).into_iter().collect(),
            Some(Thickness::OneSide { value: Some(t), .. }) => self.sums.len(t).map(|t| (t, vec![st::Stands::Middle, st::Stands::In, st::Stands::Out])).into_iter().collect(),
            _ => vec![],
        };
        if thick.is_empty() { thick = self.own(id).1.into_iter().filter(|t| t.v > 1e-6).map(|t| (t, vec![st::Stands::Middle, st::Stands::In, st::Stands::Out])).collect(); }
        let lean = e.draft.as_ref().and_then(|a| self.sums.angle(a)).or_else(|| e.native_options.iter().find(|o| o.0.as_str().ends_with("draft_angle")).and_then(|o| if let NativeOption::Angle(a) = o.1 { self.sums.angle(a) } else { None })).filter(|a| a.v.abs() > 1e-9);
        let lean = lean.map_or(Num::from(0.0), |a| if a.v < 0.0 { a.minus() } else { a }.num());
        // the lines the file names, or else the drawings that nothing has used yet
        let told = self.rows_of(target(&e.profile));
        let mut of: Vec<(u32, Vec<u32>)> = told.into_iter().map(|(sit, rows)| (sit.step, rows.iter().flatten().map(|l| l.number()).collect())).collect();
        if of.is_empty() { of = self.free().into_iter().map(|s| (s.step, vec![])).collect(); }
        let grows = match e.growth { Some(RibGrowth::InPlane) => vec![st::Grows::Along], Some(RibGrowth::Normal) => vec![st::Grows::Down], _ => vec![st::Grows::Along, st::Grows::Down] };
        let first = e.flipped.as_ref().is_some_and(|f| self.sums.is(f));
        let mut ways = vec![];
        for (of, lines) in &of { for (t, stands) in &thick { for grows in &grows { for stands in stands { for flip in [first, !first] {
            ways.push(vec![Does::Rib(st::Rib { of: *of, lines: lines.clone(), t: t.num(), stands: stands.clone(), grows: grows.clone(), flip, taper: lean.clone() })]);
        } } } } }
        ways
    }
}
