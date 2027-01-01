//! What the side panel says about something on a schematic.

use ecad_say::{Said, say, code};
use crate::document::{Document, Goal, Target};
use crate::facts::{Facts, Link, Unit, degrees, seen_from};
use crate::keep;
use crate::pages::{Owner, Pages, What};
use crate::printed;
use crate::settings::shape_name;
use ecad_arrange::{FIELD, names};
use ecad_board::NetId;
use ecad_scene::Source;
use ecad_schematic::{DrawingKind, Field, Item, LabelKind, Mirror, Part, PinKind, Power, unescape};

impl Document {
    pub(crate) fn page_facts(&self, pages: &Pages, t: Target, unit: Unit) -> Facts {
        match t {
            Target::Part(p) => match pages.owner(p) {
                Owner::Symbol(i) => self.symbol_facts(pages, i, unit),
                Owner::Sheet(i) => self.sheet_facts(pages, i),
                Owner::Label(i) => {
                    let l = &pages.page().labels[i as usize];
                    let kind = match l.kind {
                        LabelKind::Local => say!("Label"),
                        LabelKind::Global => say!("Global label"),
                        LabelKind::Hierarchical => say!("Label to the sheet above"),
                    };
                    let has_shape = l.kind != LabelKind::Local;
                    let rows = has_shape.then(|| (say!("Shape"), Said::known(shape_name(l.shape))));
                    Facts {
                        kind,
                        title: Said::name(unescape(&l.text)),
                        rows: rows.into_iter().collect(),
                        links: self.up(pages, i).into_iter().chain(self.net_link_of(t)).collect(),
                        links_title: say!("Net"),
                        ..Facts::default()
                    }
                }
                Owner::Directive(i) => {
                    let d = &pages.page().directives[i as usize];
                    Facts {
                        kind: say!("Net class flag"),
                        title: d.fields.first().map_or(Said::default(), |f| Said::name(f.value.clone())),
                        fields: fields(pages, &d.fields),
                        ..Facts::default()
                    }
                }
            },
            Target::Net(n) => self.page_net_facts(pages, n),
            Target::Item(i) => {
                let item = *self.item(i);
                let mut facts = self.page_item_facts(pages, item.source, unit);
                if let Some(link) = self.net_link_of(t) {
                    facts.links.insert(0, link);
                }
                facts
            }
        }
    }

    fn net_link_of(&self, t: Target) -> Option<Link> {
        let n = self.net_of(t);
        (n != NetId::NONE).then(|| self.net_link(n))
    }

    /// From a label to the sheet pin that it is on the sheet above.
    fn up(&self, pages: &Pages, label: u32) -> Option<Link> {
        let l = &pages.page().labels[label as usize];
        let (above, symbol) = pages.design.sheets[pages.sheet].parent?;
        let pins = &pages.design.page(above).sheets[symbol].pins;
        let pin = pins.iter().find(|p| l.kind == LabelKind::Hierarchical && p.name == l.text)?;
        Some(Link {
            label: say!("Sheet above"),
            note: Said::name(pages.sheet_name(above).to_owned()),
            target: Goal::There(above, Source::Node(pin.node)),
        })
    }

    fn symbol_facts(&self, pages: &Pages, i: u32, unit: Unit) -> Facts {
        let page = pages.page();
        let s = pages.symbol(i);
        let part = pages.part(i);
        let lib = page.lib(s);
        let power = lib.is_some_and(|l| l.power != Power::No);
        let (angle, mirror) = s.turn.parts();
        let turn = match mirror {
            None => Said::measure(degrees(angle as f64)),
            Some(Mirror::UpsideDown) => say!("{}, upside down", degrees(angle as f64)),
            Some(Mirror::LeftRight) => say!("{}, mirrored", degrees(angle as f64)),
        };
        let yes = |on: bool| {
            if power {
                Said::default()
            } else if on {
                say!("yes")
            } else {
                say!("no")
            }
        };
        let place = match power || !s.on_board {
            true => Said::default(),
            false => keep::both(s.field(FIELD).unwrap_or_default(), s.field(ecad_arrange::distance::FIELD), unit),
        };
        let printed = match power || !s.on_board {
            true => Said::default(),
            false => Said::known(printed::choice_of(s.field(names::FIELD))),
        };
        let mut rows = vec![
            (say!("Value"), Said::name(unescape(&part.value))),
            (say!("Symbol"), Said::name(unescape(&s.lib_id))),
            (Said::same("X"), Said::measure(unit.length(s.at.x as f64))),
            (Said::same("Y"), Said::measure(unit.length(s.at.y as f64))),
            (say!("Rotation"), turn),
            (say!("Place"), place),
            (Said::known(printed::ROW), printed),
            (say!("Fitted"), yes(!s.dnp)),
            (say!("In the parts list"), yes(s.in_bom)),
            (say!("On the board"), yes(s.on_board)),
        ];
        rows.retain(|r| !r.1.is_empty());
        let has_row = [code("Reference"), code("Value"), FIELD, names::FIELD];
        let own = |f: &&Field| !has_row.contains(&&*f.name);
        let more: Vec<Field> = s.fields.iter().filter(own).cloned().collect();
        let mut links: Vec<Link> = pages
            .design
            .pins(part)
            .map(|p| {
                let source = Source::Pin { symbol: i, pin: p.index as u32 };
                // Hidden pins are not drawn, but they still have a net.
                let item = self.scene.items.iter().find(|i| i.source == source);
                let net = item.map_or("", |i| self.net_name(i.net));
                let on = pages.nets.all.iter().find(|n| n.name == net);
                // Its own pins of the same name on top of it are no company.
                let is_open = on.is_some_and(|n| ecad_guide::is_open_pin(n).is_some());
                let on = on.into_iter().flat_map(|n| &n.nodes);
                let on = on.map(|n| (n.reference.clone(), n.pin.clone()));
                Link {
                    label: Said::name(format!("{}  {}", p.pin.number, plain(p.name)).trim().to_owned()),
                    note: if is_open { say!("not connected") } else { seen_from(&part.reference, net, on) },
                    target: Goal::There(pages.sheet, source),
                }
            })
            .collect();
        links.sort_by(|a, b| ecad_schematic::natural_order(a.label.english(), b.label.english()));
        if power {
            let whole = Target::Part(pages.part_number(Owner::Symbol(i)));
            links = self.net_link_of(whole).into_iter().collect();
        }
        Facts {
            kind: if power { say!("Power symbol") } else { say!("Part") },
            title: match power {
                true => Said::name(unescape(&part.value)),
                false => Said::name(pages.design.reference_with_unit(part)),
            },
            rows,
            fields: own_fields(pages, &more, !power),
            links_title: if power { say!("Net") } else { say!("Pins") },
            links,
        }
    }

    fn sheet_facts(&self, pages: &Pages, i: u32) -> Facts {
        let s = &pages.page().sheets[i as usize];
        let below = pages.below(Owner::Sheet(i));
        let mut links: Vec<Link> = below
            .map(|sheet| Link {
                label: say!("Open this sheet"),
                note: say!("page {}", pages.design.sheets[sheet].number),
                target: Goal::Sheet(sheet),
            })
            .into_iter()
            .collect();
        links.extend(s.pins.iter().map(|p| Link {
            label: Said::name(unescape(&p.name)),
            note: Said::known(shape_name(p.shape)),
            target: Goal::There(pages.sheet, Source::Node(p.node)),
        }));
        let mut rows = vec![(say!("File"), Said::name(s.file.clone()))];
        rows.extend(below.map(|sheet| (say!("Page"), Said::name(pages.design.sheets[sheet].number.clone()))));
        rows.extend(s.dnp.then(|| (say!("Fitted"), say!("no"))));
        rows.extend((!s.on_board).then(|| (say!("On the board"), say!("no"))));
        Facts {
            kind: say!("Sheet"),
            title: Said::name(s.name.clone()),
            rows,
            links_title: say!("Goes to"),
            links,
            ..Facts::default()
        }
    }

    fn page_net_facts(&self, pages: &Pages, n: NetId) -> Facts {
        let Some(net) = (n.0 as usize).checked_sub(1).and_then(|i| pages.nets.all.get(i)) else {
            return Facts::default();
        };
        let design = &pages.design;
        let mut links = Vec::new();
        let mut power = 0;
        for &(sheet, item) in &net.items {
            let Item::Pin { part, pin } = item else { continue };
            let part = &design.parts[part as usize];
            if part.reference.starts_with('#') {
                power += 1;
                continue;
            }
            let Some(p) = design.pin(part, pin as usize) else { continue };
            let there = match sheet == pages.sheet {
                true => String::new(),
                false => format!("  {}", pages.sheet_name(sheet)),
            };
            links.push(Link {
                label: Said::name(format!("{}  {}", part.reference, p.pin.number)),
                note: Said::name(format!("{}{there}", plain(p.name))),
                target: pages.pin_goal(part, pin),
            });
        }
        links.sort_by(|a, b| ecad_schematic::natural_order(a.label.english(), b.label.english()));
        let mut sheets: Vec<usize> = net.items.iter().map(|i| i.0).collect();
        sheets.sort_unstable();
        sheets.dedup();
        let mut rows = vec![(say!("Pins"), Said::measure(links.len().to_string()))];
        rows.extend((power > 0).then(|| (say!("Power symbols"), Said::measure(power.to_string()))));
        rows.extend((sheets.len() > 1).then(|| (say!("Sheets"), Said::measure(sheets.len().to_string()))));
        rows.extend(
            (!net.members.is_empty()).then(|| (say!("Nets in it"), Said::measure(net.members.len().to_string()))),
        );
        Facts {
            kind: if net.members.is_empty() { say!("Net") } else { say!("Bus") },
            title: self.net_shown(n),
            rows,
            links_title: say!("Pins"),
            links,
            ..Facts::default()
        }
    }

    fn page_item_facts(&self, pages: &Pages, source: Source, unit: Unit) -> Facts {
        let page = pages.page();
        let titled = |kind: Said, title: Said| Facts {
            kind,
            title,
            links_title: say!("Net"),
            ..Facts::default()
        };
        let what = match source {
            Source::Pin { symbol, pin } => {
                let part = pages.part(symbol);
                let Some(p) = pages.design.pin(part, pin as usize) else {
                    return Facts::default();
                };
                let mut rows = vec![(say!("Name"), Said::name(plain(p.name))), (say!("Kind"), kind(p.kind))];
                rows.retain(|r| !r.1.is_empty());
                let mut facts = titled(say!("Pin"), Said::name(format!("{} {}", part.reference, p.pin.number)));
                facts.rows = rows;
                facts.links_title = say!("Belongs to");
                facts.links = vec![self.part_link(pages, part)];
                return facts;
            }
            Source::Node(n) => pages.what(n),
            _ => None,
        };
        match what {
            Some(What::Line(i)) => {
                let l = &page.lines[i as usize];
                let mut facts =
                    titled(if l.is_bus { say!("Bus line") } else { say!("Wire") }, self.net_title(source));
                facts.rows = vec![(say!("Length"), Said::measure(unit.length(l.from.distance(l.to).round())))];
                facts
            }
            Some(What::BusEntry(_)) => titled(say!("Way into a bus"), self.net_title(source)),
            Some(What::Junction(_)) => titled(say!("Junction"), self.net_title(source)),
            Some(What::NoConnect(_)) => titled(say!("Stays unconnected"), Said::default()),
            Some(What::Field(o, k)) => {
                let field = &pages.parts_of(o).1[k as usize];
                let mut facts = titled(Said::name(field.name.clone()), Said::name(value(pages, field, o)));
                facts.links_title = say!("Belongs to");
                if let Owner::Symbol(i) = o {
                    facts.links = vec![self.part_link(pages, pages.part(i))];
                }
                facts
            }
            Some(What::SheetPin(sheet, pin)) => {
                let s = &page.sheets[sheet as usize];
                let p = &s.pins[pin as usize];
                let mut facts = titled(say!("Sheet pin"), Said::name(unescape(&p.name)));
                facts.rows =
                    vec![(say!("Shape"), Said::known(shape_name(p.shape))), (say!("Sheet"), Said::name(s.name.clone()))];
                let below = pages.below(Owner::Sheet(sheet)).and_then(|below| {
                    let labels = &pages.design.page(below).labels;
                    let is_it = |l: &&ecad_schematic::Label| {
                        l.kind == LabelKind::Hierarchical && l.text == p.name
                    };
                    let l = labels.iter().find(is_it)?;
                    Some(Link {
                        label: say!("Inside the sheet"),
                        note: Said::name(pages.sheet_name(below).to_owned()),
                        target: Goal::There(below, Source::Node(l.node)),
                    })
                });
                facts.links.extend(below);
                facts
            }
            Some(What::Drawing(i)) => {
                let shown = |text: &str| {
                    let text = pages.design.shown(&unescape(text), pages.sheet, &[]);
                    Said::name(text.split_whitespace().collect::<Vec<_>>().join(" "))
                };
                match &page.drawings[i as usize].kind {
                    DrawingKind::Note(n) => titled(say!("Text"), shown(&n.text)),
                    DrawingKind::Box(b) => titled(say!("Text box"), shown(&b.text)),
                    DrawingKind::Table(t) => {
                        let rows = t.cells.len() / t.columns.max(1);
                        titled(say!("Table"), Said::measure(format!("{} × {rows}", t.columns)))
                    }
                    DrawingKind::Figure(_) => titled(say!("Drawing"), Said::default()),
                    DrawingKind::RuleArea(_) => titled(say!("Rule area"), Said::default()),
                }
            }
            Some(What::Whole(_)) | None => Facts::default(),
        }
    }

    fn net_title(&self, source: Source) -> Said {
        let item = self.scene.items.iter().find(|i| i.source == source);
        item.map_or(Said::default(), |i| self.net_shown(i.net))
    }

    fn part_link(&self, pages: &Pages, part: &Part) -> Link {
        Link {
            label: Said::name(pages.design.reference_with_unit(part)),
            note: Said::name(unescape(&part.value)),
            target: pages.part_goal(part),
        }
    }
}

/// A pin's name as people read it. `~` is how files say that there is none.
fn plain(name: &str) -> String {
    if name == "~" { String::new() } else { unescape(name) }
}

fn value(pages: &Pages, f: &Field, o: Owner) -> String {
    let text = unescape(&f.value);
    match o {
        Owner::Symbol(i) => {
            let part = pages.part(i);
            match f.name.as_str() {
                "Reference" => pages.design.reference_with_unit(part),
                "Value" => unescape(&part.value),
                _ => {
                    let s = pages.design.symbol(part);
                    pages.design.symbol_value(s, &text, pages.sheet)
                }
            }
        }
        _ => pages.design.shown(&text, pages.sheet, pages.parts_of(o).1),
    }
}

/// The fields that say something, with their names.
fn fields(pages: &Pages, all: &[Field]) -> Vec<(Said, Said)> {
    own_fields(pages, all, false)
}

/// The same, and with `place` also the footprint if there is none yet.
fn own_fields(pages: &Pages, all: &[Field], place: bool) -> Vec<(Said, Said)> {
    all.iter()
        .map(|f| (f.name.clone(), pages.design.shown(&unescape(&f.value), pages.sheet, all)))
        .filter(|(n, v)| (place && n == "Footprint") || (!v.trim().is_empty() && v != "~"))
        .map(|(n, v)| (Said::name(n), Said::name(v)))
        .collect()
}

fn kind(k: PinKind) -> Said {
    match k {
        PinKind::Input => say!("input"),
        PinKind::Output => say!("output"),
        PinKind::Bidirectional => say!("both ways"),
        PinKind::TriState => say!("three states"),
        PinKind::Passive => say!("passive"),
        PinKind::Free => say!("free"),
        PinKind::Unspecified => say!("not specified"),
        PinKind::PowerIn => say!("power input"),
        PinKind::PowerOut => say!("power output"),
        PinKind::OpenCollector => say!("open collector"),
        PinKind::OpenEmitter => say!("open emitter"),
        PinKind::NoConnect => say!("not connected inside"),
    }
}
