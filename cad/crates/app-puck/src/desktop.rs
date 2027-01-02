//! Windows and macOS: both read through the package `async-hid`, which asks the system itself and shares the device with others.
use crate::devices::with_axes;
use crate::hid::Decoder;
use crate::{Event, Why, tell_shut};
use async_hid::{AsyncHidRead, HidBackend};
use futures_lite::StreamExt;
use futures_lite::future::block_on;

pub fn watch(send: crate::Send<'_>, shut: &mut Option<String>) -> bool {
    let all = HidBackend::default();
    // The axes are in the collection for controllers with several axes. Models from the time at Logitech have only one, whatever it says.
    let found = block_on(async { let mut l = all.enumerate().await.ok()?; while let Some(d) = l.next().await { if let Some(m) = with_axes(d.vendor_id, d.product_id, (d.usage_page, d.usage_id) == (1, 8)) { return Some((d, m)); } } None });
    let Some((d, m)) = found else { return shut.take().is_none() || send(Event::Gone) };
    let Ok(mut from) = block_on(d.open_readable()) else { return tell_shut(send, shut, m.name, Why::Taken) };
    *shut = None;
    if !send(Event::Here(m.name.into(), m.layout)) { return false; }
    let (mut d, mut buf, mut out) = (Decoder::new(m.format), [0u8; 64], vec![]);
    while let Ok(n) = block_on(from.read_input_report(&mut buf)) {
        d.feed(&buf[..n.min(64)], &mut out);
        if !out.drain(..).all(&mut *send) { return false; }
    }
    d.release_all(&mut out);
    out.drain(..).all(&mut *send) && send(Event::Gone)
}
