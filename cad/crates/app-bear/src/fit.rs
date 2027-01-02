//! What joins a shaft to what sits on it: keys (DIN 6892, method C) and press fits (DIN 7190-1, elastic).
use std::f64::consts::PI;

/// DIN 6885-1: shafts above and up to, width and height of the key, how deep it goes into the shaft and into the hub.
pub const KEYS: &[[f64; 6]] = &[
    [6.0, 8.0, 2.0, 2.0, 1.2, 1.0], [8.0, 10.0, 3.0, 3.0, 1.8, 1.4], [10.0, 12.0, 4.0, 4.0, 2.5, 1.8], [12.0, 17.0, 5.0, 5.0, 3.0, 2.3], [17.0, 22.0, 6.0, 6.0, 3.5, 2.8], [22.0, 30.0, 8.0, 7.0, 4.0, 3.3], [30.0, 38.0, 10.0, 8.0, 5.0, 3.3],
    [38.0, 44.0, 12.0, 8.0, 5.0, 3.3], [44.0, 50.0, 14.0, 9.0, 5.5, 3.8], [50.0, 58.0, 16.0, 10.0, 6.0, 4.3], [58.0, 65.0, 18.0, 11.0, 7.0, 4.4], [65.0, 75.0, 20.0, 12.0, 7.5, 4.9], [75.0, 85.0, 22.0, 14.0, 9.0, 5.4], [85.0, 95.0, 25.0, 14.0, 9.0, 5.4], [95.0, 110.0, 28.0, 16.0, 10.0, 6.4],
];
pub const KEYS_LONG: &[f64] = &[6.0, 8.0, 10.0, 12.0, 14.0, 16.0, 18.0, 20.0, 22.0, 25.0, 28.0, 32.0, 36.0, 40.0, 45.0, 50.0, 56.0, 63.0, 70.0, 80.0, 90.0, 100.0, 110.0, 125.0, 140.0, 160.0];
pub fn key_for(d: f64) -> Option<&'static [f64; 6]> { KEYS.iter().find(|k| d > k[0] && d <= k[1]) }

/// A key: shaft, its width and height, how deep it lies in the shaft, and the length that carries (without round ends).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Key { pub d: f64, pub wide: f64, pub high: f64, pub deep: f64, pub long: f64 }
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Keyed { /** N/mm² on the sides of the grooves, and along the key. */ pub press: f64, pub shear: f64, pub safe_press: f64, pub safe_shear: f64 }
impl Key {
    /// `count`: one key, or two across from each other, of which three quarters carry. `weakest`: where the softest of key, shaft and hub gives.
    /// `key`: where the key gives.
    pub fn check(&self, twist: f64, count: u32, weakest: f64, key: f64) -> Keyed {
        let carries = if count > 1 { f64::from(count) * 0.75 } else { 1.0 };
        let force = 2.0 * twist / self.d / carries;
        // the lower of both sides: in the hub only what sticks out of the shaft
        let (press, shear) = (force / (self.long * (self.high - self.deep).min(self.deep)), force / (self.long * self.wide));
        Keyed { press, shear, safe_press: weakest / press, safe_shear: 0.577 * key / shear }
    }
}

/// A hub pressed on a shaft: their common width, the bore of the shaft, the outside of the hub, and how long they touch.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Press { pub d: f64, pub bore: f64, pub outer: f64, pub long: f64, /** Stiffness and thinning of hub and shaft. */ pub hub: (f64, f64), pub shaft: (f64, f64) }
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pressed { pub press: f64, /** Nmm and N it holds. */ pub twist: f64, pub along: f64, /** The most stress in hub and shaft, by the change of shape. */ pub in_hub: f64, pub in_shaft: f64, /** The pull around the hole of the hub. */ pub around: f64 }
impl Press {
    /// `over`: how much thicker the shaft is than the hole, in mm, what the roughness loses taken off. `rubs`: friction.
    pub fn check(&self, over: f64, rubs: f64) -> Pressed {
        let (qa, qi) = (self.d / self.outer, self.bore / self.d);
        let give = ((1.0 + qa * qa) / (1.0 - qa * qa) + self.hub.1) / self.hub.0 + ((1.0 + qi * qi) / (1.0 - qi * qi) - self.shaft.1) / self.shaft.0;
        let press = (over / self.d / give).max(0.0);
        let along = PI * self.d * self.long * press * rubs;
        let around = press * (1.0 + qa * qa) / (1.0 - qa * qa);
        let in_hub = (around * around + around * press + press * press).sqrt();
        let in_shaft = if self.bore > 0.0 { 2.0 * press / (1.0 - qi * qi) } else { press };
        Pressed { press, twist: along * self.d / 2.0, along, in_hub, in_shaft, around }
    }
    /// How much thicker the shaft has to be to hold that twist and that push together.
    pub fn needs(&self, twist: f64, along: f64, rubs: f64) -> f64 { let one = self.check(1e-3, rubs); 1e-3 * (2.0 * twist / self.d).hypot(along) / one.along.max(1e-12) }
}
/// What roughness loses of it: 0.8 of both Rz, µm in, mm out (DIN 7190-1).
pub fn smoothed(shaft: f64, hub: f64) -> f64 { 0.8e-3 * (shaft + hub) }
