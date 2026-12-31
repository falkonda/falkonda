//! Reads a list as a person writes it: `ESP32, USB-C, battery with charger, temperature, small display, two buttons`.

use super::List;
use super::choices::{CHOICES, Choice};

const NUMBERS: [(&str, usize); 14] = [
    ("a", 1), ("an", 1), ("one", 1), ("two", 2), ("three", 3), ("four", 4), ("five", 5), ("six", 6), ("seven", 7), ("eight", 8), ("ten", 10), ("twelve", 12), ("sixteen", 16),
    ("some", 2),
];

/// Words that say nothing here.
const EMPTY: [&str; 10] = ["the", "with", "and", "for", "my", "small", "of", "please", "sensor", "it"];

/// What a piece of the list is: the choice with the longest name in it. The second is what is left of the piece.
fn choice(piece: &str) -> Option<(&'static Choice, String)> {
    let padded = format!(" {piece} ");
    let mut best: Option<(&'static Choice, &str)> = None;
    for c in CHOICES {
        for word in c.words {
            if padded.contains(&format!(" {word} ")) && best.is_none_or(|b| word.len() > b.1.len()) {
                best = Some((c, word));
            }
        }
    }
    let (c, word) = best?;
    Some((c, padded.replacen(&format!(" {word} "), " ", 1).trim().to_owned()))
}

/// The number at the start of a piece, such as `two` or `4x`, and the rest.
fn number(piece: &str) -> (Option<usize>, &str) {
    let (first, rest) = piece.split_once(' ').unwrap_or((piece, ""));
    let digits = first.trim_end_matches('x');
    let count = digits.parse().ok().or_else(|| NUMBERS.iter().find(|n| n.0 == first).map(|n| n.1));
    match count {
        Some(n) if !rest.is_empty() => (Some(n), rest.trim_start_matches("x ")),
        _ => (None, piece),
    }
}

/// How alike two words are, from 0 to 1, by the pairs of letters they share.
fn alike(a: &str, b: &str) -> f64 {
    let pairs = |s: &str| {
        let c: Vec<char> = s.chars().collect();
        c.windows(2).map(|w| (w[0], w[1])).collect::<Vec<_>>()
    };
    let (a, mut b) = (pairs(a), pairs(b));
    let all = a.len() + b.len();
    let shared = a.iter().filter(|p| b.iter().position(|q| q == *p).map(|i| b.remove(i)).is_some()).count();
    if all == 0 { 0.0 } else { 2.0 * shared as f64 / all as f64 }
}

fn unknown(piece: &str) -> String {
    let near = CHOICES.iter().flat_map(|c| c.words.iter().map(move |w| (alike(piece, w), c)));
    let best = near.max_by(|a, b| a.0.total_cmp(&b.0)).filter(|b| b.0 > 0.45);
    let hint = best.map_or(String::new(), |b| format!(" Did you mean \"{}\"?", b.1.title));
    format!("\"{piece}\" is not among the blocks.{hint}")
}

/// The list, or in words what is not understood.
pub fn read(typed: &str) -> Result<List, String> {
    let text = typed.to_lowercase().replace(['\n', ';', '+', '•'], ",").replace('–', "-");
    let mut list = List::default();
    let mut any_esp = false;
    for piece in text.split(',') {
        let piece = piece.split_whitespace().collect::<Vec<_>>().join(" ");
        let mut rest = piece.trim_matches(['.', '-', ' ']).to_owned();
        if rest.is_empty() {
            continue;
        }
        let (mut count, after) = number(&rest);
        rest = after.to_owned();
        while !rest.is_empty() {
            let Some((c, left)) = choice(&rest) else {
                let left: Vec<&str> = rest.split(' ').filter(|w| !EMPTY.contains(w)).collect();
                if left == ["esp32"] || left == ["esp"] || left == ["wi-fi"] || left == ["wifi"] || left == ["bluetooth"] {
                    any_esp = true;
                } else if !left.is_empty() {
                    return Err(unknown(&left.join(" ")));
                }
                break;
            };
            let n = count.take().unwrap_or(if c.key == "buttons" && rest.contains("buttons") { 2 } else { 1 });
            list.set(c.key, n)?;
            // `and two lamps` in the same piece has a number of its own.
            let left = left.strip_prefix("and ").or_else(|| left.strip_prefix("with ")).unwrap_or(&left).to_owned();
            let (next, after) = number(&left);
            count = next;
            rest = after.to_owned();
        }
    }
    if list.processor().is_none() {
        if any_esp || !list.is_empty() {
            list.choose_processor()?;
        } else {
            return Err("Write what the board shall have, such as: ESP32, USB-C, battery with charger, temperature, small display, two buttons".into());
        }
    }
    Ok(list)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_of_the_task_is_understood() {
        let list = read("ESP32, USB-C, battery with charger, temperature, small display, two buttons").unwrap();
        assert_eq!(list.processor(), Some("ESP32-C3"));
        for key in ["battery", "temperature", "display"] {
            assert!(list.has(key), "{key}");
        }
        assert_eq!(list.count("buttons"), 2);
    }

    #[test]
    fn other_ways_to_say_it() {
        let list = read("raspberry pi pico; 12 V, 3x fan and two lamps, 8 rgb leds").unwrap();
        assert_eq!((list.processor(), list.count("switches"), list.count("lamps"), list.count("pixels")), (Some("RP2040"), 3, 2, 8));
        assert!(list.has("plug"));
        assert!(read("esp32-s3, a temperature sensor and a buzzer").unwrap().has("buzzer"));
        assert!(read("esp32, thermometre").unwrap_err().contains("Temperature"), "{}", read("esp32, thermometre").unwrap_err());
        assert!(read("esp32, camera").unwrap_err().contains("camera"));
        assert!(read("").is_err());
        assert!(read("esp32, 9 buttons").is_err());
    }
}
