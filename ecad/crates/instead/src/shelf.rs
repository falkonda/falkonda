//! Every part of all libraries, and what of it can stand in for another one.

use crate::legs::{Leg, Wire, fits, lay, legs};
use crate::makers::named_by;
use crate::nature::{Nature, compare, compare_facts, letters};
use crate::note::{Note, Reason, Refused, Topic};
use crate::package::is_same as is_same_package;
use crate::{Original, StandIn, Unknown, Way};
use ecad_library::{Facts, Libraries, Library, LibraryError, Symbol, SymbolInfo, facts};
use ecad_schematic::{Design, LibSymbol, read_lib_symbol};
use rayon::prelude::*;
use std::collections::BTreeMap;
use std::sync::OnceLock;

/// Every symbol there is, with what is known about it.
pub struct Shelf {
    libraries: Libraries,
    /// With the place of its library.
    all: Vec<(usize, String, SymbolInfo)>,
    /// `Library:Name` of every footprint, read when the first is wanted.
    footprints: OnceLock<Vec<String>>,
}

/// Those that are only drawings, and those that every value and size tells enough about.
fn is_plain(library: &str, reference: &str) -> bool {
    let drawn = ["Device", "Connector", "Simulation", "power", "Mechanical", "Graphic", "Jumper", "Switch", "LED"];
    !matches!(reference, "U" | "Q" | "D" | "IC" | "VR" | "T" | "TR" | "V") || drawn.iter().any(|d| library.starts_with(d))
}

impl Shelf {
    /// Reads all libraries. Takes about a second.
    pub fn new(libraries: Libraries) -> Shelf {
        let read = |(i, l): (usize, &Library)| {
            let all = if l.disabled || l.hidden { Vec::new() } else { l.symbol_infos().unwrap_or_default() };
            all.into_iter().map(move |(name, info)| (i, name, info))
        };
        let all = libraries.symbols.par_iter().enumerate().flat_map_iter(read).collect();
        Shelf { libraries, all, footprints: OnceLock::new() }
    }

    /// The symbol of a stand-in, for [`put`].
    pub fn symbol(&self, id: &str) -> Result<Symbol, LibraryError> {
        self.libraries.symbol(id)
    }

    fn each(&self) -> impl Iterator<Item = (&Library, &String, &SymbolInfo)> {
        self.all.iter().map(|(l, name, info)| (&self.libraries.symbols[*l], name, info))
    }

    /// `package` is the footprint if it is known.
    fn named(&self, name: &str, package: &str) -> Option<(&Library, &String, &SymbolInfo)> {
        let is_id = |(l, n, _): &(&Library, &String, &SymbolInfo)| name.split_once(':') == Some((&l.name, n));
        let wanted = letters(name);
        // Some libraries only draw it, and say nothing about it.
        let same = || {
            let of = self.each().filter(|(_, n, _)| letters(n) == wanted);
            of.min_by_key(|(.., i)| i.description.is_empty())
        };
        let is_number = |c: char| c.is_ascii_digit();
        // Order numbers have endings for the package and the reel.
        let begins = || {
            let first = letters(name.split([',', '/']).next().unwrap_or(name));
            let of = self.each().filter(|(l, n, i)| {
                let is_long = n.len() >= 5 && !is_plain(&l.name, &i.reference);
                // Other digits can be a voltage or another part.
                let is_end = |rest: &str| !rest.contains(is_number) || ["LT1G", "LT3G", "T1G", "T3G"].contains(&rest);
                is_long && first.strip_prefix(&letters(n)).is_some_and(is_end)
            });
            of.max_by_key(|(_, n, _)| n.len())
        };
        // `7805` for LM7805, and `LT1373` for LT1373CN8, if all of these do the same.
        let part_of = || {
            if wanted.len() < 4 || wanted.chars().filter(|c| is_number(*c)).count() < 3 {
                return None;
            }
            let extra = |n: &str| {
                let n = letters(n);
                let start = if wanted.starts_with(is_number) { n.find(is_number).filter(|at| *at < 4)? } else { 0 };
                let rest = n[start..].strip_prefix(&wanted)?;
                (!rest.starts_with(is_number)).then_some(rest.len())
            };
            let of = self.each().filter(|(l, _, i)| {
                let is_told = !i.description.is_empty() && !is_plain(&l.name, &i.reference);
                is_told && (package.is_empty() || fits_package(i, package))
            });
            let mut all: Vec<_> = of.filter_map(|p| Some((extra(p.1)?, p))).collect();
            all.sort_by_key(|(extra, _)| *extra);
            let nature = |p: &(&Library, &String, &SymbolInfo)| Nature::of(&format!("{}:{}", p.0.name, p.1), p.2, p.1, facts(p.1));
            let first = nature(&all.first()?.1);
            let is_same = |n: Nature| n.gives == first.gives && n.jobs == first.jobs;
            all.iter().all(|(_, p)| is_same(nature(p))).then(|| all[0].1)
        };
        // An order number that the library itself tells: `SGM2036S-3.3XN5G/TR`.
        let ordered = || {
            let of = self.each().filter(|(.., i)| i.keywords.contains(name));
            (name.len() > 6 && name.contains(is_number))
                .then(|| of.into_iter().find(|(.., i)| i.keywords.split_whitespace().any(|w| w == name)))
                .flatten()
        };
        // `TPS7A2018PDBVR` for TPS7A20xxxDBV, which stands for all voltages.
        let any = || {
            let is_any = |n: &str| n.contains("xx") && is_like(&format!("{}*", n.replace('x', "?")), name);
            self.each().filter(|(_, n, _)| is_any(n)).max_by_key(|(_, n, i)| (fits_package(i, package), n.len()))
        };
        let tells = |p: &(&Library, &String, &SymbolInfo)| !p.2.description.is_empty();
        let own = self.each().find(is_id);
        let known = own.filter(tells).or_else(|| same().filter(tells)).or_else(ordered).or_else(begins).or_else(any).or_else(part_of);
        known.or(own).or_else(same)
    }

    pub fn libraries(&self) -> &Libraries {
        &self.libraries
    }

    /// All parts there are, as `Library:Name`.
    pub fn ids(&self) -> impl Iterator<Item = String> {
        self.each().map(|(l, name, _)| format!("{}:{name}", l.name))
    }

    /// A part by its name in a library, or its order number.
    pub fn original(&self, name: &str) -> Result<Original, Unknown> {
        let (library, own, info) = self.named(name, "").ok_or(Unknown::Missing)?;
        let symbol = library.symbol(own).map_err(|_| Unknown::Missing)?;
        let (symbol, _) = read_lib_symbol(&symbol.doc).ok_or(Unknown::Missing)?;
        // An order number tells more than the name of its family.
        let is_order = info.keywords.split_whitespace().any(|w| w == name) || own.contains("xx") && !name.contains("xx");
        Ok(Original {
            name: if is_order { name.to_owned() } else { info.name.clone() },
            id: format!("{}:{own}", library.name),
            package: match &*info.footprint {
                "" => self.footprint_of(info).unwrap_or_default().to_owned(),
                own => own.to_owned(),
            },
            info: info.clone(),
            legs: legs(&symbol, &|_| (None, false)),
            reference: String::new(),
        })
    }

    /// A part of a design, by its reference.
    pub fn original_of(&self, design: &Design, reference: &str) -> Result<Original, Unknown> {
        let part = design.parts.iter().find(|p| p.reference == reference).ok_or(Unknown::Missing)?;
        let symbol = design.symbol(part);
        let drawn = design.page(part.sheet).lib(symbol).ok_or(Unknown::Missing)?;
        let field = |name: &str| symbol.field(name).map(str::trim).filter(|v| !matches!(*v, "" | "~"));
        let value = field("Value").unwrap_or_default().to_owned();
        let nets = ecad_schematic::Nets::new(design);
        let all = design.components(&nets, ecad_schematic::Audience::PartsList);
        let ends = |net: &str| all.iter().flat_map(|c| &c.terminals).filter(|t| t.net == net).count();
        let ours = all.iter().find(|c| c.reference == reference).ok_or(Unknown::Missing)?;
        let on = |number: &str| {
            let end = ours.terminals.iter().find(|t| t.number == number);
            (end.map(|t| t.net.clone()), end.is_none_or(|t| ends(&t.net) < 2))
        };
        let footprint = field("Footprint").unwrap_or_default();
        let known = self.named(&value, footprint).filter(|_| value.len() > 3);
        let known = known.or_else(|| self.named(&symbol.lib_id, footprint));
        let library = symbol.lib_id.split_once(':').map_or("", |(l, _)| l);
        let known = known.filter(|(l, _, i)| !is_plain(&l.name, &i.reference));
        let info = match known {
            Some((_, _, info)) => info.clone(),
            None if is_plain(library, &drawn.reference) => return Err(Unknown::Plain),
            None => SymbolInfo {
                name: value.clone(),
                description: drawn.description.clone(),
                keywords: drawn.keywords.clone(),
                reference: drawn.reference.clone(),
                ..SymbolInfo::default()
            },
        };
        let package = footprint.to_owned();
        if package.is_empty() {
            return Err(Unknown::NoPackage);
        }
        let id = known.map_or(symbol.lib_id.clone(), |(l, n, _)| format!("{}:{n}", l.name));
        let legs = legs(drawn, &on);
        Ok(Original { name: value, id, package, info, legs, reference: reference.to_owned() })
    }

    fn footprints(&self) -> &[String] {
        self.footprints.get_or_init(|| {
            let of = |l: &Library| {
                let names = if l.disabled || l.hidden { Vec::new() } else { l.footprint_names().unwrap_or_default() };
                names.into_iter().map(|n| format!("{}:{n}", l.name)).collect::<Vec<_>>()
            };
            // One after the other: whoever waits for this in the pool would keep others from doing it.
            self.libraries.footprints.iter().flat_map(of).collect()
        })
    }

    /// The footprint of a part that only says which ones fit: the plainest with as many pads.
    fn footprint_of(&self, info: &SymbolInfo) -> Option<&str> {
        let fits = |id: &&String| fits_package(info, id) && crate::package::leads(id) == Some(info.pins);
        self.footprints().iter().filter(fits).min_by_key(|id| id.len()).map(String::as_str)
    }

    /// What is known of the part that something is wanted for.
    fn wish<'a>(&self, part: &'a Original) -> Result<Wish<'a>, Unknown> {
        let library = part.id.split_once(':').map_or("", |(l, _)| l);
        if is_plain(library, &part.info.reference) {
            return Err(Unknown::Plain);
        }
        if part.package.is_empty() {
            return Err(Unknown::NoPackage);
        }
        let facts = part.facts();
        let mut nature = Nature::of(&part.id, &part.info, &part.name, facts);
        let mut legs = part.legs.clone();
        nature.set_by_pins(&mut legs, None);
        if !nature.is_known() {
            return Err(Unknown::NoWords);
        }
        if nature.does("unknown voltage") || nature.does("unknown size") {
            return Err(Unknown::NoFigure);
        }
        Ok(Wish {
            part,
            legs,
            library,
            family: family(&part.info),
            names: [letters(&part.name), letters(&part.info.name)],
            nature,
            facts,
        })
    }

    /// Whether one part can stand in, and how, or why not.
    fn look(&self, wish: &Wish, (l, name, info): &(usize, String, SymbolInfo)) -> Result<StandIn, Refused> {
        let (l, part) = (&self.libraries.symbols[*l], wish.part);
        let refuse = |reason: Reason, text: &str| Err(Refused::new(reason, text));
        // Drawings without a number, such as `Q_NMOS_GSD`, can't be bought.
        if is_plain(&l.name, &info.reference) || info.name.starts_with("Q_") || !info.name.contains(|c: char| c.is_ascii_digit()) {
            return refuse(Reason::NoChoice, "it is only a drawing, not a part to buy");
        }
        if info.description.to_lowercase().contains("obsolete") {
            return refuse(Reason::NoChoice, "it is no longer made");
        }
        let is_named = fits_package(info, &part.package);
        // The same part in another package is another order number.
        if wish.names.contains(&letters(&info.name)) && is_named {
            return refuse(Reason::NoChoice, "it is the same part");
        }
        if info.pins.abs_diff(part.legs.len()) > 6 {
            return Err(Refused::new(Reason::Pins, format!("it has {} pins instead of {}", info.pins, part.legs.len())));
        }
        let id = format!("{}:{name}", l.name);
        let own = facts(&info.name);
        let mut theirs = Nature::of(&id, info, &info.name, own);
        let nature = &wish.nature;
        let is_family = l.name == wish.library && family(info) == wish.family;
        let missing = || Refused::new(Reason::Missing, "its symbol can't be read");
        let read = || {
            let symbol = l.symbol(name).ok().and_then(|s| Some(read_lib_symbol(&s.doc)?.0));
            if let Some([a, b]) = symbol.as_ref().and_then(joined) {
                let text = format!("its drawing in the library joins its pins {a} and {b}, so one of them is wrong");
                return Err(Refused::new(Reason::Unknown, text));
            }
            symbol.map(|s| legs(&s, &|_| (None, false))).filter(|legs| !legs.is_empty()).ok_or_else(missing)
        };
        // Reading a drawing takes time, so what differs for sure goes before that.
        nature.may_do_the_same(&theirs)?;
        // Only the pins tell for sure whether resistors set its voltage.
        let mut early = if nature.is_supply() && theirs.is_supply() { Some(read()?) } else { None };
        if let Some(legs) = &mut early {
            theirs.set_by_pins(legs, Some(nature.does("adjustable")));
            if nature.does("adjustable") && !theirs.does("adjustable") && theirs.adjustable.is_some() {
                return refuse(Reason::Unknown, "no library has the pins of its version that is set by resistors");
            }
        }
        nature.same_job(&theirs)?;
        // A processor of another family runs no program of this one.
        if (l.name.starts_with("MCU") || nature.does("processor")) && !is_family {
            return refuse(Reason::Job, "a processor of another family doesn't run your program");
        }
        let (mut notes, share) = compare(nature, &theirs)?;
        if let (Some(a), Some(b)) = (wish.facts, own) {
            for note in compare_facts(a, b)? {
                // The data sheet counts more than a description.
                notes.retain(|n| n.topic != note.topic || n.topic == Topic::Other || !n.is_less);
                notes.push(note);
            }
        }
        // Logic comes in all usual packages, and its symbols name only some.
        let is_logic = nature.logic.is_some() && info.footprint.is_empty() && info.pins == part.info.pins;
        let is_same_land = is_named || is_logic;
        if is_logic && !is_named {
            notes.push(Note::other(Topic::Pins, "look whether it comes in this package"));
        }
        let legs = early.map_or_else(read, Ok)?;
        let is_fit = legs.len() == wish.legs.len()
            && wish.legs.iter().all(|(n, a)| legs.get(n).is_some_and(|b| fits(a, b, is_family)));
        let (wires, more) = if is_fit {
            (legs.iter().map(|(n, l)| Wire::of(n, l, Some(n.clone()))).collect(), Vec::new())
        } else {
            lay(&wish.legs, &legs, nature.is_supply())?
        };
        if !is_fit && is_same_land {
            notes.extend(moved(&wish.legs, &legs, &wires));
        }
        notes.extend(more);
        // Nothing moves if it only leaves open what was open.
        let stays = |w: &Wire| w.to.as_ref() == Some(&w.pin) || w.to.is_none() && wish.legs.get(&w.pin).is_none_or(|l| l.is_open || l.is_none());
        let (way, footprint) = match is_same_land {
            true if wires.iter().all(stays) => (Way::Same, part.package.clone()),
            true => (Way::Pins, part.package.clone()),
            false => {
                let own = Some(info.footprint.as_str()).filter(|f| !f.is_empty());
                let own = own.or_else(|| self.footprint_of(info));
                let own = own.ok_or(Refused::new(Reason::Missing, "no library has its footprint"))?;
                (Way::Package, own.to_owned())
            }
        };
        let order = nature.gives.and_then(|a| theirs.orders.iter().find(|o| (o.0 / a - 1.0).abs() < 0.011));
        Ok(StandIn {
            id,
            name: match (order, &theirs.adjustable) {
                (Some(order), _) => order.1.clone(),
                (_, Some(order)) if theirs.does("adjustable") => order.clone(),
                _ => info.name.clone(),
            },
            description: info.description.clone(),
            datasheet: info.datasheet.clone(),
            is_family,
            notes,
            share,
            way,
            footprint,
            wires,
            limits: theirs.limits(own),
            named_by: named_by(&part.name, &info.name).or_else(|| named_by(&part.info.name, &info.name)),
        })
    }

    /// What can stand in, the best first: on the same pads, then with other pins, then in another
    /// package.
    pub fn find(&self, part: &Original) -> Result<Vec<StandIn>, Unknown> {
        let wish = self.wish(part)?;
        let mut all: Vec<StandIn> = self.all.par_iter().filter_map(|p| self.look(&wish, p).ok()).collect();
        let less = |s: &StandIn| s.notes.iter().filter(|n| n.is_less).count();
        let alike = |s: &StandIn| {
            let (a, b) = (letters(&s.name), &wish.names[1]);
            a.chars().zip(b.chars()).take_while(|(a, b)| a == b).count()
        };
        all.sort_by(|a, b| {
            let key = |s: &StandIn| (less(s), s.notes.len(), std::cmp::Reverse(alike(s)), !s.is_family);
            let by_share = || b.share.total_cmp(&a.share);
            let first = |s: &StandIn| (s.way, s.named_by.is_none(), less(s));
            first(a).cmp(&first(b)).then_with(by_share).then_with(|| key(a).cmp(&key(b))).then_with(|| a.name.cmp(&b.name))
        });
        // The same part can be in two libraries.
        let mut seen = std::collections::HashSet::new();
        all.retain(|s| seen.insert(letters(&s.name)));
        Ok(all)
    }

    /// Whether the part with this name can stand in, in any of its packages, or the reason why not.
    pub fn check(&self, part: &Original, name: &str) -> Result<Result<StandIn, Refused>, Unknown> {
        let wish = self.wish(part)?;
        let wanted = letters(name);
        let is_wanted = |(l, n, i): &&(usize, String, SymbolInfo)| {
            let base = letters(n.split('_').next().unwrap_or(n));
            let same = |end: &str| base == format!("{wanted}{end}");
            letters(n) == wanted
                || same("")
                || same("ADJ")
                || same("FIX")
                || name.split_once(':') == Some((&self.libraries.symbols[*l].name, n))
                || i.keywords.split_whitespace().any(|w| w == name)
        };
        let mut all: Vec<_> = self.all.iter().filter(is_wanted).collect();
        if all.is_empty() {
            // An order number with an ending of its own.
            let found = self.named(name, "").map(|(.., i)| i.name.clone());
            all = self.all.iter().filter(|(.., i)| Some(&i.name) == found.as_ref()).collect();
        }
        let (mut good, mut bad) = (Vec::new(), Vec::new());
        for one in all {
            match self.look(&wish, one) {
                Ok(s) => good.push(s),
                Err(e) => bad.push(e),
            }
        }
        good.sort_by_key(|s| (s.way, s.notes.iter().filter(|n| n.is_less).count(), s.notes.len()));
        if let Some(best) = good.into_iter().next() {
            return Ok(Ok(best));
        }
        // What came furthest says the most.
        let far = |r: &Refused| match r.kind {
            Reason::Missing => 0,
            Reason::NoChoice => 1,
            Reason::Job => 2,
            Reason::Unknown => 3,
            Reason::Value => 4,
            Reason::Pins => 5,
            Reason::Board => 6,
        };
        Ok(Err(bad.into_iter().max_by_key(far).unwrap_or(Refused::new(Reason::Missing, "no library has it"))))
    }
}

/// What is looked for, with all that is known of it.
struct Wish<'a> {
    part: &'a Original,
    /// Its pins, named for its version.
    legs: BTreeMap<String, Leg>,
    library: &'a str,
    family: String,
    names: [String; 2],
    nature: Nature,
    facts: Option<&'static Facts>,
}

/// Which pins mean something else than those of the old part in the same place.
fn moved(ours: &BTreeMap<String, Leg>, legs: &BTreeMap<String, Leg>, wires: &[Wire]) -> Option<Note> {
    let plain = |name: &str| name.replace(['{', '}'], "");
    let all: Vec<String> = wires.iter().filter(|w| w.to.as_ref() != Some(&w.pin)).filter_map(|w| {
        let old = ours.get(&w.pin)?;
        let to = ours.get(w.to.as_ref()?)?;
        let is_same = old.name == to.name || old.net.is_some() && old.net == to.net;
        (!is_same).then(|| format!("{} is {} instead of {}", w.pin, plain(&legs[&w.pin].name), plain(&old.name)))
    }).collect();
    let more = all.len().saturating_sub(4);
    let more = if more > 0 { format!(" and {more} more") } else { String::new() };
    (!all.is_empty()).then(|| Note::other(Topic::Pins, format!("its pin {}{more}", all[..all.len().min(4)].join(", "))))
}

/// Two supply pins with different jobs that are drawn at one place, where one wire joins them.
fn joined(symbol: &LibSymbol) -> Option<[String; 2]> {
    let rails: Vec<_> = symbol.pins.iter().filter(|p| p.body < 2).map(|p| (p, crate::legs::meaning(&p.name))).filter(|(_, m)| matches!(&**m, "IN" | "OUT" | "GND" | "VCC")).collect();
    let pairs = rails.iter().enumerate().flat_map(|(i, a)| rails[i + 1..].iter().map(move |b| (a, b)));
    let mut wrong = pairs.filter(|((p, a), (q, b))| p.at == q.at && (p.unit == q.unit || p.unit * q.unit == 0) && a != b);
    wrong.next().map(|((p, _), (q, _))| [p, q].map(|p| format!("{} ({})", p.name, p.number)))
}

fn family(info: &SymbolInfo) -> String {
    info.based_on.clone().unwrap_or(info.name.clone())
}

fn fits_package(info: &SymbolInfo, package: &str) -> bool {
    if !info.footprint.is_empty() {
        return is_same_package(package, &info.footprint);
    }
    let name = package.split_once(':').map_or(package, |(_, n)| n);
    info.footprint_filters.iter().any(|f| is_like(f.split_once(':').map_or(f, |(_, n)| n), name))
}

/// Whether a name follows a pattern with `*` and `?`.
fn is_like(pattern: &str, name: &str) -> bool {
    fn at(p: &[u8], n: &[u8]) -> bool {
        match p.split_first() {
            None => n.is_empty(),
            Some((b'*', rest)) => (0..=n.len()).any(|i| at(rest, &n[i..])),
            Some((b'?', rest)) => !n.is_empty() && at(rest, &n[1..]),
            Some((c, rest)) => n.first().is_some_and(|d| d.eq_ignore_ascii_case(c)) && at(rest, &n[1..]),
        }
    }
    at(pattern.as_bytes(), name.as_bytes())
}
