//! All boards of a product in one case: where each of them stands, and everything that a look at them tells.

use ecad_say::{Said, say};
use crate::cable::Run;
use crate::case::{Case, Piece};
use crate::clash::clashes;
use crate::fitted::{Fitted, Seat};
use crate::grid::Grid;
use crate::look::{About, Finding, and_deep, bends, materials, of_clash, of_matter};
use crate::meet::{Level, Meeting, by_weight, in_order};
use crate::seat::{How, posts, rings};
use crate::setup::Setup;
use crate::several::{One, Put, Tie, put};
use crate::tree::{P, Tree, middle};
use crate::want::{Want, What, wants};
use ecad_product::{Place as Spotted, Spot, Whole};
use ecad_together::{Body, Stood, stand};
use rayon::prelude::*;
use std::sync::Arc;

/// A finding with the board that it is about.
#[derive(Clone, PartialEq, Debug)]
pub struct Told {
    /// By its number in the product. `None` for the case or the whole.
    pub board: Option<usize>,
    pub finding: Finding,
}

/// A product in its case.
#[derive(Clone, Debug)]
pub struct Packed {
    /// All pieces of the file, also those that are boards: see [`Put::own`].
    pub case: Case,
    /// In the order of the boards of the product. `None` for one that is not in the case.
    pub boards: Vec<Option<Put>>,
    /// Other places for the boards that move together, by the first of them: where this one would be.
    pub others: Vec<(usize, Vec<Seat>)>,
    /// How each plug, button, lamp and screen meets its opening, for each board.
    pub meetings: Vec<Vec<Meeting>>,
    /// The worst first.
    pub findings: Vec<Told>,
    /// The way of each cable through the case.
    pub runs: Vec<Run>,
    /// The product as it stands in the case.
    pub stood: Stood,
    /// The names of the boards.
    pub name: Vec<String>,
}

/// Which boards of a product are in the case, by the words of a person.
fn is_out(setup: &Setup, name: &str) -> bool {
    setup.outside.iter().any(|o| o == name)
}

impl Packed {
    /// `bodies` and `fitted` are in the order of the boards of the product. What the setup says of boards that the product
    /// has no more is passed over, so that it is there again if somebody takes such a board back.
    pub fn new(mut case: Case, whole: &Whole, bodies: &[Option<Arc<Body>>], fitted: &[Option<Fitted>], setup: &Setup) -> Result<Packed, Said> {
        let boards = &whole.product.boards;
        materials(&mut case, setup)?;
        let mut told: Vec<Told> = Vec::new();
        let mut say = |board: Option<usize>, finding: Finding| told.push(Told { board, finding });
        let place = |level, title: Said, help: Said| Finding { about: About::Place, level, title, help, footprint: None, at: middle(case.room), meeting: None };

        let stood = stand(whole, bodies);
        let is_in = |b: usize| fitted[b].is_some() && stood.places[b].is_some() && !is_out(setup, &boards[b].name);
        for (b, own) in boards.iter().enumerate() {
            if is_out(setup, &own.name) {
                say(Some(b), place(Level::Note, say!("{} is not in this case, as you said", own.name), Said::default()));
            } else if !is_in(b) {
                say(Some(b), place(Level::Doubt, say!("{} has no board yet, so it is not in the check", own.name), say!("Lay out its board, or say that it is not in this case")));
            }
        }
        if !(0..boards.len()).any(is_in) {
            return Err(say!("No board of this product is in the case"));
        }

        // Plugs that go to another board in the case need no opening.
        let goes_on = |b: usize, reference: &str| {
            whole.links.iter().any(|l| {
                let Some(ends) = l.ends else { return false };
                (0..2).any(|k| ends[k].0 == b && is_in(ends[1 - k].0) && whole.part(ends[k]).is_some_and(|p| p.reference == reference))
            })
        };
        let wanted: Vec<Vec<Want>> = (0..boards.len())
            .map(|b| match fitted[b].as_ref().filter(|_| is_in(b)) {
                Some(f) => wants(f).into_iter().filter(|w| !matches!(w.what, What::Plug(_)) || !goes_on(b, &w.name)).collect(),
                None => Vec::new(),
            })
            .collect();

        let ones: Vec<Option<One>> = (0..boards.len())
            .map(|b| {
                let place = Seat::of_place(&stood.places[b]?);
                let told = setup.boards.iter().find(|t| t.0 == boards[b].name).map(|t| t.1);
                is_in(b).then_some(())?;
                Some(One { fitted: fitted[b].as_ref()?, wants: &wanted[b], place, group: stood.groups[b], told })
            })
            .collect();
        let ties: Vec<Tie> = whole
            .links
            .iter()
            .zip(&stood.mouths)
            .zip(&whole.product.links)
            .filter_map(|((seen, mouths), link)| {
                let ([a, b], [x, y]) = (seen.ends?, mouths.as_ref()?);
                let is_there = is_in(a.0) && is_in(b.0) && a.0 != b.0;
                is_there.then_some(Tie { boards: [a.0, b.0], at: [x.at, y.at].map(|p| p.map(f64::from)), long: link.cable()?.length_mm.max(1.0) })
            })
            .collect();
        let is_laid = (0..boards.len()).filter(|b| is_in(*b)).all(|b| (0..boards.len()).any(|o| stood.groups[o] == stood.groups[b] && boards[o].spot.is_some()));
        let (put, others) = put(&case, &ones, &ties, is_laid);
        let there: Vec<(usize, &Fitted, &Put)> = (0..boards.len()).filter_map(|b| Some((b, fitted[b].as_ref()?, put[b].as_ref()?))).collect();

        // From here on the case is one without boards.
        let own: Vec<usize> = there.iter().flat_map(|t| t.2.own.iter().copied()).collect();
        let bare = case.clone().without(&own);
        if bare.pieces.is_empty() {
            return Err(say!("This file holds only the boards, and no case around them"));
        }
        let guests: Vec<Vec<Piece>> = (0..boards.len())
            .into_par_iter()
            .map(|b| match (&fitted[b], &put[b]) {
                (Some(f), Some(p)) => crate::guest::pieces(f, &p.seat, b, &boards[b].name, copper(f)),
                _ => Vec::new(),
            })
            .collect();
        let others_in = |b: usize| guests.iter().enumerate().filter(move |g| g.0 != b).flat_map(|g| g.1.iter().cloned());

        told.extend(of_matter(&bare, there[0].2.seat.origin).map(|finding| Told { board: None, finding }));
        told.extend(places(whole, &case, &bare, &there));
        let mut meetings = vec![Vec::new(); boards.len()];
        for &(b, f, p) in &there {
            let mut say = |finding: Finding| told.push(Told { board: Some(b), finding });
            bends(f, p.seat.origin).into_iter().for_each(&mut say);
            let with: Case = bare.clone().with(others_in(b));
            let mut own = in_order(&bare, &p.seat, &wanted[b], &[]);
            if there.len() > 1 {
                hidden(&bare, &with, &guests, b, &p.seat, &wanted[b], &mut own, |g| boards[g].name.as_str());
            }
            by_weight(&mut own);
            let mut all: Vec<Finding> = own.iter().enumerate().map(|(i, m)| of_meeting(m, i)).collect();
            for c in clashes(&bare, f, &p.seat, &[]) {
                match all.iter_mut().find(|f| f.level == Level::Wrong && f.footprint == c.footprint) {
                    Some(f) => f.help = and_deep(&f.help, c.deep),
                    None => all.push(of_clash(&bare, c)),
                }
            }
            all.extend(crate::risks::fingers(&with, f, &p.seat));
            all.extend(crate::risks::radios(&with, f, &p.seat));
            all.into_iter().for_each(say);
            meetings[b] = own;
        }

        // The product as it stands here, with a place that is said for each board, so that what is in the way is sure.
        let mut product = whole.product.clone();
        product.boards.iter_mut().for_each(|b| b.spot = Some(Spot::default()));
        let whole = Whole::new(&product, whole.members.clone());
        let stood = stood.placed(&whole, put.iter().map(|p| p.as_ref().map(|p| p.seat.place())).collect());
        let bodies: Vec<Option<Arc<Body>>> = bodies.iter().zip(&put).map(|(b, p)| b.clone().filter(|_| p.is_some())).collect();
        let between = stood.findings.iter().cloned().chain(ecad_together::clashes(&whole, &bodies, &stood));
        told.extend(between.filter(|f| f.link.is_none_or(|l| stood.mouths[l].is_some())).map(|f| of_product(f, fitted, &put, &case)));

        let mut runs = Vec::new();
        if whole.product.links.iter().any(|l| l.cable().is_some()) {
            // What is in the way of cables: the case with all boards.
            let mut all = bare.tree.triangles.clone();
            let mut next = bare.pieces.len() as u32;
            for (_, f, p) in &there {
                let most = f.board.footprints.len() as u32;
                all.extend(crate::risks::things(f, &p.seat).into_iter().map(|t| crate::tree::Triangle { of: if t.of == u32::MAX { next + most } else { next + t.of }, ..t }));
                next += most + 1;
            }
            let tree = Tree::new(all);
            let (found, says) = crate::cable::runs(&whole, &stood, &tree, |seeds| Grid::new(&tree, seeds));
            runs = found;
            told.extend(says.into_iter().map(|finding| Told { board: None, finding }));
        }
        told.sort_by(|a, b| b.finding.level.cmp(&a.finding.level));
        let name = boards.iter().map(|b| b.name.clone()).collect();
        Ok(Packed { case, boards: put, others, meetings, findings: told, runs, stood, name })
    }

    /// The pieces of the file that are boards.
    pub fn own(&self) -> Vec<usize> {
        self.boards.iter().flatten().flat_map(|b| b.own.iter().copied()).collect()
    }

    pub fn count(&self, level: Level) -> usize {
        self.findings.iter().filter(|f| f.finding.level == level).count()
    }

    /// What a person says who moves one board: all that are plugged to it go with it, and all others stay.
    pub fn say_seat(&self, setup: &mut Setup, board: usize, seat: Seat) {
        let Some(own) = self.boards[board].as_ref() else { return };
        for (b, p) in self.boards.iter().enumerate().filter_map(|(b, p)| Some((b, p.as_ref()?))) {
            let is_with = p.group == own.group;
            setup.boards.retain(|s| s.0 != self.name[b] || !is_with);
            if b == board {
                setup.boards.push((self.name[b].clone(), seat));
            }
        }
    }
}

/// How well the copper of a board passes warmth along it.
pub(crate) fn copper(fitted: &Fitted) -> f64 {
    ecad_heat::Body::new(fitted.board).map_or(1.0, |b| b.passes_along())
}

/// How sure the places are, and whether posts are where the plugs hold the boards.
fn places(whole: &Whole, case: &Case, bare: &Case, there: &[(usize, &Fitted, &Put)]) -> Vec<Told> {
    let mut out = Vec::new();
    let rings = rings(bare);
    for &(b, f, p) in there {
        let name = whole.name(b);
        let mut say = |level, title: Said, help: Said| {
            let finding = Finding { about: About::Place, level, title, help, footprint: None, at: p.seat.origin, meeting: None };
            out.push(Told { board: Some(b), finding });
        };
        let is_first = there.iter().find(|t| t.2.group == p.group).is_some_and(|t| t.0 == b);
        let mates = there.iter().filter(|t| t.2.group == p.group && t.0 != b).map(|t| Said::name(whole.name(t.0).to_owned())).reduce(|a, b| say!("{a} and {b}"));
        let is_guess = there.iter().filter(|t| t.2.group == p.group).all(|t| matches!(t.2.how, How::Middle | How::Plugged));
        if is_first && is_guess {
            say(
                Level::Doubt,
                match &mates {
                    Some(others) => say!("Where {name} belongs in the case, with {others} is a guess"),
                    None => say!("Where {name} belongs in the case is a guess"),
                },
                say!("No posts of the case fit its screw holes. Say where it is, or draw the boards into the case and save all as STEP"),
            );
        } else if is_first && !p.is_sure {
            let how = there.iter().filter(|t| t.2.group == p.group).map(|t| t.2.how).find(|h| !matches!(h, How::Middle | How::Plugged)).unwrap_or(p.how);
            let how = how.says(case);
            let title = match &mates {
                Some(others) => say!("{name}, with {others} also fits another way: this place was found {how}"),
                None => say!("{name} also fits another way: this place was found {how}"),
            };
            say(Level::Note, title, say!("Look whether it stands the right way round. If not, take the next place or turn it"));
        }
        // A board that hangs on its plugs, with posts under it that don't reach it.
        if let Some((_, gap)) = posts(&rings, f, &p.seat).filter(|(_, gap)| *gap > 0.05 && matches!(p.how, How::Plugged | How::Told)) {
            let level = if gap > 0.4 { Level::Wrong } else { Level::Doubt };
            let title = match p.how {
                How::Plugged => say!("The posts for {name} end {gap:.1} mm below it: its plugs hold it higher"),
                _ => say!("The posts for {name} end {gap:.1} mm below it"),
            };
            say(level, title, say!("Screws would bend the board or pull the plugs out. Make the posts {gap:.1} mm higher, or take plugs of another height"));
        }
    }
    out
}

fn of_meeting(m: &Meeting, i: usize) -> Finding {
    Finding { about: About::Opening, level: m.level, title: m.title.clone(), help: m.help.clone(), footprint: Some(m.footprint), at: m.at, meeting: Some(i) }
}

/// Where another board is in the way of a plug, a button, a lamp or a screen.
#[allow(clippy::too_many_arguments)]
fn hidden<'a>(bare: &Case, with: &Case, guests: &[Vec<Piece>], board: usize, seat: &Seat, wants: &[Want], own: &mut [Meeting], name: impl Fn(usize) -> &'a str) {
    let worse = in_order(with, seat, wants, &[]);
    for (i, (was, is)) in own.iter_mut().zip(worse).enumerate().filter(|(_, (was, is))| is.level > was.level) {
        // By itself, to know which one it is.
        let is_it = |g: &usize| {
            let one = bare.clone().with(guests[*g].iter().cloned());
            in_order(&one, seat, &wants[i..=i], &[])[0].level > was.level
        };
        let who = (0..guests.len()).filter(|g| *g != board && !guests[*g].is_empty()).find(is_it);
        let who = who.map_or_else(|| say!("another board"), |g| Said::name(name(g).to_owned()));
        let title = say!("{who} is in the way of {} ({})", was.name, was.what);
        *was = Meeting { title, help: say!("{}. Move one of the two boards, or put the part somewhere else", is.title), ..is };
    }
}

/// What is wrong between two boards, in the words of the product.
fn of_product(f: ecad_product::Finding, fitted: &[Option<Fitted>], put: &[Option<Put>], case: &Case) -> Told {
    let part = f.places.iter().find_map(|(b, p)| match p {
        Spotted::Part(name) => {
            let body = fitted[*b].as_ref()?;
            let part = body.parts.iter().find(|p| p.name == *name)?;
            Some((*b, part.footprint, put[*b].as_ref()?.seat.point(middle(part.room))))
        }
        _ => None,
    });
    let level = match f.level {
        _ if f.is_accepted => Level::Note,
        ecad_product::Level::Wrong => Level::Wrong,
        ecad_product::Level::Doubt => Level::Doubt,
        ecad_product::Level::Note => Level::Note,
    };
    let at: P = part.map_or_else(|| f.places.first().and_then(|p| Some(put[p.0].as_ref()?.seat.origin)).unwrap_or(middle(case.room)), |p| p.2);
    let finding = Finding { about: About::Boards, level, title: f.says, help: f.help, footprint: part.map(|p| p.1), at, meeting: None };
    Told { board: part.map(|p| p.0), finding }
}
