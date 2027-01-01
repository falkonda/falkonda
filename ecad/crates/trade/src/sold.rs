//! Who has a part, as far as a list of a shop or an answer from one tells it. Nothing is guessed.

use ecad_shops::offer::{State, money};
use ecad_shops::{Memory, Offer, memory};

/// The best known offer for an order number: one that is there, then the cheapest.
pub fn sold<'a>(memory: &'a Memory, number: &str) -> Option<&'a Offer> {
    let is_exact = |o: &Offer| ecad_shops::plain(&o.number) == ecad_shops::plain(number);
    let price = |o: &Offer| o.buy(1).map_or(f64::INFINITY, |b| b.sum);
    let best = |a: &&Offer, b: &&Offer| {
        let key = |o: &Offer| (!is_exact(o), o.has(1) != Some(true), o.stock.is_none());
        key(a).cmp(&key(b)).then_with(|| price(a).total_cmp(&price(b)))
    };
    memory.versions(number).min_by(best)
}

/// `412 at Mouser (621-AP2112K-3.3TRG1), 0.35 EUR each`. Always with the shop that says so.
pub fn said(offer: &Offer) -> String {
    let number = if offer.order.is_empty() { &offer.number } else { &offer.order };
    let mut out = match offer.stock {
        Some(0) => format!("none left at {} ({number})", offer.shop),
        Some(n) => format!("{n} at {} ({number})", offer.shop),
        None => format!("at {} ({number}), which does not say how many", offer.shop),
    };
    if let Some(buy) = offer.buy(1) {
        out += &format!(", {} each", money(buy.each, &offer.currency));
    }
    let more = [offer.state.says().map(str::to_owned), memory::age(offer, memory::now())];
    more.into_iter().flatten().for_each(|m| out += &format!(", {m}"));
    out
}

/// Whether the shop says that it can be had.
pub fn is_there(offer: &Offer) -> bool {
    offer.has(1) == Some(true) && offer.state != State::Gone
}
