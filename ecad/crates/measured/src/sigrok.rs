//! Sessions of sigrok (`.sr`), as PulseView saves them: a packed folder with a page about the channels, and the
//! samples of logic and of voltages in pieces.

use ecad_say::{Said, say};
use crate::curve::{Channel, Curve, Measured, Times, Unit};
use crate::words::amount;
use std::io::{Cursor, Read};

/// All samples together, unpacked.
const LARGEST: u64 = 2 << 30;
const MOST: usize = 1024;

pub fn read(data: &[u8]) -> Result<Measured, Said> {
    let broken = |_| say!("This packed file is damaged.");
    let mut zip = zip::ZipArchive::new(Cursor::new(data)).map_err(broken)?;
    let mut names: Vec<String> = Vec::new();
    for i in 0..zip.len() {
        names.push(zip.by_index(i).map_err(broken)?.name().map_err(|_| say!("This packed file is damaged."))?.into_owned());
    }
    let mut left = LARGEST;
    let mut content = |name: &str| -> Result<Option<Vec<u8>>, Said> {
        let Some(i) = names.iter().position(|n| n == name) else { return Ok(None) };
        let file = zip.by_index(i).map_err(broken)?;
        let mut out = Vec::new();
        file.take(left + 1).read_to_end(&mut out).map_err(|_| say!("This packed file is damaged."))?;
        if out.len() as u64 > left {
            return Err(say!("There is too much in this file. Save a shorter part of the measurement."));
        }
        left -= out.len() as u64;
        Ok(Some(out))
    };
    let Some(about) = content("metadata")? else { return Err(say!("This packed file is not one of sigrok.")) };
    let about = String::from_utf8_lossy(&about).into_owned();
    let mut out = Measured { from: Said::same("sigrok"), ..Measured::default() };
    let find = |name: &str| about.lines().find_map(|l| l.split_once('=').filter(|(n, _)| n.trim() == name).map(|(_, v)| v.trim()));
    let rate = find("samplerate").and_then(amount).map(|a| a.0).filter(|r| *r > 0.0);
    let step = 1.0 / rate.ok_or_else(|| say!("This file doesn't say how fast it was sampled."))?;
    let times = Times::Even { start: 0.0, step };

    // The pieces in their order, `logic-1-1`, `logic-1-2`, or all in `logic-1`.
    let mut whole = |base: &str| -> Result<Vec<u8>, Said> {
        let mut all = content(base)?.unwrap_or_default();
        for i in 1.. {
            let Some(more) = content(&format!("{base}-{i}"))? else { break };
            all.extend(more);
        }
        Ok(all)
    };
    let mut channels: Vec<(usize, Channel)> = Vec::new();
    let named = |what: &str| -> Vec<(usize, String)> {
        let own = about.lines().filter_map(|l| {
            let (name, value) = l.split_once('=')?;
            Some((name.trim().strip_prefix(what)?.parse().ok()?, value.trim().to_owned()))
        });
        own.take(MOST).collect()
    };
    let probes = named("probe");
    if !probes.is_empty() {
        let unit: usize = find("unitsize").and_then(|u| u.parse().ok()).filter(|u| (1..=128).contains(u)).ok_or_else(|| say!("This file doesn't say how its samples are packed."))?;
        let data = whole(find("capturefile").unwrap_or("logic-1"))?;
        for (n, name) in probes {
            // Each channel is a bit, counted from 1.
            let Some(bit) = n.checked_sub(1).filter(|b| b / 8 < unit) else { continue };
            let values: Vec<f32> = data.chunks_exact(unit).map(|s| f32::from(s[bit / 8] >> (bit % 8) & 1)).collect();
            channels.push((n, Channel { name, unit: Unit::Logic, curve: Curve { times: times.clone(), values, holds: true } }));
        }
    }
    for (n, name) in named("analog") {
        let data = whole(&format!("analog-1-{n}"))?;
        let mut values: Vec<f32> = data.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).collect();
        let bad = values.iter().filter(|v| !v.is_finite()).count();
        values.iter_mut().filter(|v| !v.is_finite()).for_each(|v| *v = 0.0);
        if bad > 0 {
            out.remarks.push(say!("{bad} values of {name} are no numbers."));
        }
        channels.push((n, Channel { name, unit: Unit::Volts, curve: Curve { times: times.clone(), values, holds: false } }));
    }
    channels.retain(|(_, c)| c.curve.len() > 1);
    channels.sort_by_key(|c| c.0);
    out.channels = channels.into_iter().map(|c| c.1).collect();
    if out.channels.is_empty() { Err(say!("There are no samples in this file.")) } else { Ok(out) }
}
