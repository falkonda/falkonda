//! Two in a row: one that switches does the work and stays cool, and a linear one behind it takes its ripple away.

use super::Ready;
use super::calm::Steady;
use super::chips::{Chip, CHIPS, Net, Way};
use super::draw::{At, Drawing};
use super::power::{EDGE, ESL, ESR};
use super::supply::{Figures, Supply, Worked, range, volts, with};
use ecad_say::{plain, say, word};
use ecad_schematic::Shape;

/// What the linear one gets above what it needs, so that it still works while its input shakes or dips.
const SPARE: f64 = 0.3;
/// Sheets tell the most that a transistor resists, and here the least counts. That of both kinds is above this, by their usual dropout.
const LEAST_OHMS: f64 = 0.4;
/// The net between the two.
const MIDDLE: &str = "VMID";
/// What is between the names of the two chips.
pub const AND: &str = " + ";

/// What is left of a ripple behind a linear one. At the speed of a switched supply it no longer regulates, so that only its pass
/// transistor and the capacitor at its output are in the way. Here the transistor resists no more than when it is fully on, which is
/// the worst that it can do.
fn passes(chip: &Chip, farads: f64, hertz: f64) -> f64 {
    let ohms = chip.dropout.iter().map(|(amps, lost)| lost / amps).fold(LEAST_OHMS, f64::min);
    let at = |hertz: f64| ESR.hypot(1.0 / (std::f64::consts::TAU * hertz * farads) - std::f64::consts::TAU * hertz * ESL);
    let of = |hertz: f64| at(hertz) / (ohms + ESR).hypot(at(hertz));
    of(hertz).max(of(0.35 / EDGE))
}

/// The linear chips that can be the second one, each behind the supply that suits it best.
pub(super) fn pairs(ask: &Supply) -> Vec<Worked> {
    CHIPS.iter().filter(|c| c.way == Way::Linear).filter_map(|last| behind(ask, last, None)).collect()
}

/// `name`: with this one in front.
pub(super) fn behind(ask: &Supply, last: &'static Chip, name: Option<&str>) -> Option<Worked> {
    let lost = last.dropout.iter().find(|(amps, _)| ask.current <= amps + 1e-9)?.1;
    let least = (ask.output * last.feedback.2 / last.feedback.1 + lost).max(last.input.0) + SPARE;
    let middle = (least * 10.0).ceil() / 10.0;
    let second = with(last, &Supply { input: (middle, middle), ..*ask }, false, true).ok()?;
    let front = Supply { output: middle, current: ask.current + last.idle, ..*ask };
    let all = CHIPS.iter().filter(|c| c.way != Way::Linear && name.is_none_or(|n| c.name.eq_ignore_ascii_case(n)));
    let first = all.filter_map(|c| with(c, &front, name.is_some(), false).ok());
    // The one behind it takes care of the ripple, so heat, room and price decide.
    let costs = |w: &Worked| 4.0 * w.figures.loss / (0.1 + ask.output * ask.current) + w.figures.area / 100.0 + 0.3 * f64::from(w.figures.price);
    let first = first.min_by(|a, b| costs(a).total_cmp(&costs(b)))?;
    Some(joined(ask, middle, first, second, last))
}

fn joined(ask: &Supply, middle: f64, first: Worked, second: Worked, last: &Chip) -> Worked {
    let (a, b) = (first.figures, second.figures);
    let passes = passes(last, b.at_output, a.hertz);
    let figures = Figures {
        efficiency: (a.efficiency.0 * b.efficiency.0, a.efficiency.1 * b.efficiency.1),
        loss: a.loss + b.loss,
        hot: a.hot.max(b.hot),
        ripple: a.ripple * passes,
        at_output: b.at_output,
        area: a.area + b.area,
        parts: a.parts + b.parts,
        price: 3,
        dips: b.dips,
        from_curves: a.from_curves,
        ..a
    };
    let summary = say!("{} from {}, first switching and then linear: {} efficient", second.gives, range(ask.input), figures.percent());
    let mut check = vec![say!(
        "Ripple: {:.1} mV arrive at the linear one, and at most {:.2} mV are left behind it, by calculation from its pass transistor and the capacitor at \
         its output. Its datasheet shows how well it keeps ripple out only up to 100 kHz, and the ways around it, through ground and the air, are not in \
         this: keep the coil away from its output.",
        1e3 * a.ripple,
        1e3 * figures.ripple
    )];
    // What is told for both counts once.
    for c in first.ready.check.into_iter().chain(second.ready.check) {
        if !check.contains(&c) && !c.starts_with("Ripple:") {
            check.push(c);
        }
    }
    if !matches!(figures.steady, Steady::Known { .. }) {
        check.push(say!("The control loop of which that is said is the one of the switched supply."));
    }
    let mut drawing = Drawing::default();
    let end = first.ready.drawing.words.1.1;
    drawing.heads.push((plain!("First {} to {}, {}", range(ask.input).english(), volts(middle).english(), first.kind.to_lowercase()), (12, 18)));
    drawing.heads.push((plain!("Then {} to {}, linear, which takes the ripple away", volts(middle).english(), volts(ask.output).english()), (12, end + 4)));
    put(&mut drawing, first.ready.drawing, 0, true);
    put(&mut drawing, second.ready.drawing, end - 16, false);
    let words = drawing.words.1;
    let mut ready = Ready::new(say!("{} supply", volts(ask.output)), summary, check, drawing, words);
    ready.figures = Some(figures);
    ready.curves = first.ready.curves;
    Worked { name: format!("{}{AND}{}", first.name, second.name), kind: word!("Switched, then linear"), figures, gives: second.gives, ready }
}

/// Adds the drawing of one of the two, so much lower. What is the output of the first is the input of the second.
fn put(to: &mut Drawing, from: Drawing, lower: i32, is_first: bool) {
    let at = |(x, y): At| (x, y + lower);
    let [own, input, output, feedback] = [MIDDLE, "VIN", "VOUT", super::sketch::name(Net::Feedback)];
    let name = |n: &str| match n {
        n if is_first && n == output || !is_first && n == input => own.to_owned(),
        n if !is_first && n == feedback => format!("{n}2"),
        n => n.to_owned(),
    };
    to.items.extend(from.items.into_iter().map(|i| super::draw::Item { at: at(i.at), ..i }));
    to.wires.extend(from.wires.into_iter().map(|w| w.into_iter().map(at).collect()));
    to.labels.extend(from.labels.into_iter().map(|(n, p, out)| (name(&n), at(p), out)));
    to.crosses.extend(from.crosses.into_iter().map(at));
    for (n, shape, p, right) in from.ports {
        if name(&n) == own {
            to.labels.push((own.to_owned(), at(p), (if right { 1 } else { -1 }, 0)));
        } else {
            to.ports.push((n, if right { Shape::Output } else { shape }, at(p), right));
        }
    }
    if is_first {
        to.ground_flag = from.ground_flag;
    }
    to.words.1 = at(from.words.1);
}
