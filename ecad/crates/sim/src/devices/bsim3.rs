//! BSIM3, version 3.3: MOSFETs of modern chips, with short and narrow channels.
//!
//! The equations are those of the BSIM Research Group of the University of California, Berkeley.
//! Their names are kept, so that they can be compared with the manual.

use super::junction::{Block, Depletion, Warmth, critical_voltage};
use super::mosfet::Ports;
use super::{Device, Setup};
use crate::dual;
use crate::matrix::Complex;
use crate::state::{Phase, Sim, SmallSignal, State};
use ecad_spice::{Element, Settings};

const DRAIN: usize = 0;
const GATE: usize = 1;
const SOURCE: usize = 2;
const BODY: usize = 3;

const OXIDE: f64 = 3.453133e-11;
const SILICON: f64 = 1.03594e-10;
const CHARGE: f64 = 1.60219e-19;
/// The constant of Boltzmann by the charge, as BSIM3 has it.
const PER_KELVIN: f64 = 8.617087e-5;
/// Beyond it, powers of e are cut off.
const STEEP: f64 = 34.0;
const LARGE: f64 = 5.834617425e14;
const TINY: f64 = 1.713908431e-15;

/// A value with its slopes by the voltages of gate, drain and body from the source.
type Dual = dual::Dual<3>;

/// What the equations give: currents from the drain to source and body, and the charges of the
/// channel at gate, body and drain.
#[derive(Clone)]
struct Channel {
    threshold: f64,
    current: Dual,
    to_body: Dual,
    charges: [Dual; 3],
}

/// The values of one size of a transistor at its temperature.
#[derive(Clone)]
struct Law {
    mobility_kind: i64,
    capacitance_kind: i64,
    partition: f64,
    tox: f64,
    cox: f64,
    vtm: f64,
    factor1: f64,
    /// By how much the temperature is above the one of the measurement, as a part.
    warmer: f64,
    leff: f64,
    weff: f64,
    leff_cv: f64,
    weff_cv: f64,
    cdsc: [f64; 3],
    cit: f64,
    nfactor: f64,
    xj: f64,
    vsat: f64,
    a0: f64,
    ags: f64,
    a1: f64,
    a2: f64,
    keta: f64,
    ngate: f64,
    k1: f64,
    k1ox: f64,
    k2ox: f64,
    k3: f64,
    k3b: f64,
    kt1: f64,
    kt1l: f64,
    kt2: f64,
    w0: f64,
    nlx: f64,
    dvt: [f64; 3],
    dvtw: [f64; 3],
    vth0: f64,
    ua: f64,
    ub: f64,
    uc: f64,
    u0: f64,
    voff: f64,
    delta: f64,
    rds0: f64,
    prwg: f64,
    prwb: f64,
    eta0: f64,
    etab: f64,
    pclm: f64,
    pdiblb: f64,
    pscbe1: f64,
    pscbe2: f64,
    pvag: f64,
    dwg: f64,
    dwb: f64,
    b0: f64,
    b1: f64,
    alpha: f64,
    beta0: f64,
    cgsl: f64,
    cgdl: f64,
    ckappa: f64,
    vfbcv: f64,
    acde: f64,
    moin: f64,
    noff: f64,
    voffcv: f64,
    abulk_cv: f64,
    /// Overlaps of the gate with source, drain and body.
    overlap: [f64; 3],
    phi: f64,
    sqrt_phi: f64,
    xdep0: f64,
    litl: f64,
    vbi: f64,
    cdep0: f64,
    ldeb: f64,
    vbsc: f64,
    vfb: f64,
    vfbzb: f64,
    theta0vb0: f64,
    theta_rout: f64,
}

/// `exp(-x) (1 + 2 exp(-x))` for the effects of short channels, cut off where it is nothing.
fn fading(exponent: Dual) -> Dual {
    let grown = if exponent.value > -STEEP { exponent.exp() } else { TINY.into() };
    grown * (1.0 + 2.0 * grown)
}

/// `1 + x`, which can't become negative for coefficients of the body that don't fit.
fn above(part: Dual) -> Dual {
    if part.value >= -0.5 { 1.0 + part } else { (1.0 + 3.0 * part) / (3.0 + 8.0 * part) }
}

/// `x`, but never below 0.1.
fn at_least_a_tenth(x: Dual) -> Dual {
    if x.value < 0.1 { (0.2 - x) / (3.0 - 20.0 * x) } else { x }
}

/// The part of `x` that stays below `most`, without a corner. `bend` is how round it is.
fn below(most: Dual, x: Dual, bend: f64) -> Dual {
    let rest = most - x - bend;
    let root = (rest * rest + 4.0 * bend * most).sqrt();
    if rest.value >= 0.0 {
        most - 0.5 * (rest + root)
    } else {
        most * (1.0 - 2.0 * bend / (root - rest))
    }
}

/// Without a voltage from drain to source nothing is left but the slope by it.
fn nothing_at_zero(mut part: Dual, ds: Dual) -> Dual {
    if ds.value == 0.0 {
        part.value = 0.0;
        for (slope, by) in part.by.iter_mut().zip(ds.by) {
            if by == 0.0 {
                *slope = 0.0;
            }
        }
    }
    part
}

impl Law {
    fn new(
        sign: f64,
        model: &Settings,
        settings: &Settings,
        [length, width]: [f64; 2],
        temperature: f64,
        nominal: f64,
    ) -> Result<Law, String> {
        let plain = |name: &str, usual: f64| model.or(name, usual);
        // By how much the edges shrink the channel, from three coefficients. Those for charges are
        // those for currents if they are not given.
        let edges = |names: [[&str; 2]; 3], by_l: f64, by_w: f64| {
            let [l, w, both] = names.map(|[own, usual]| plain(own, plain(usual, 0.0)));
            let (long, wide) = (length.powf(by_l), width.powf(by_w));
            l / long + w / wide + both / (long * wide)
        };
        let (lln, lwn) = (plain("lln", 1.0), plain("lwn", 1.0));
        let (wln, wwn) = (plain("wln", 1.0), plain("wwn", 1.0));
        let (lint, wint) = (plain("lint", 0.0), plain("wint", 0.0));
        let (dlc, dwc) = (plain("dlc", lint), plain("dwc", wint));
        let (whole_l, whole_w) = (length + plain("xl", 0.0), width + plain("xw", 0.0));
        let leff = whole_l - 2.0 * (lint + edges([["ll"; 2], ["lw"; 2], ["lwl"; 2]], lln, lwn));
        let weff = whole_w - 2.0 * (wint + edges([["wl"; 2], ["ww"; 2], ["wwl"; 2]], wln, wwn));
        let leff_cv = whole_l
            - 2.0 * (dlc + edges([["llc", "ll"], ["lwc", "lw"], ["lwlc", "lwl"]], lln, lwn));
        let weff_cv = whole_w
            - 2.0 * (dwc + edges([["wlc", "wl"], ["wwc", "ww"], ["wwlc", "wwl"]], wln, wwn));
        if [leff, weff, leff_cv, weff_cv].iter().any(|&size| size <= 0.0) {
            return Err(format!(
                "its model leaves no channel at a length of {:.3} µm and a width of {:.3} µm",
                length * 1e6,
                width * 1e6
            ));
        }

        // Values may change with the size of the transistor.
        let unit = if plain("binunit", 1.0) == 1.0 { 1e-6 } else { 1.0 };
        let sized = |name: &str, usual: f64| {
            let by = |first: &str| plain(&format!("{first}{name}"), 0.0);
            plain(name, usual)
                + by("l") * unit / leff
                + by("w") * unit / weff
                + by("p") * unit * unit / (leff * weff)
        };
        let is_n = sign > 0.0;
        let mobility_kind = plain("mobmod", 1.0) as i64;
        let tox = plain("tox", 150e-10);
        let toxm = plain("toxm", tox);
        let cox = OXIDE / tox;
        let warmer = temperature / nominal - 1.0;
        let vtm0 = PER_KELVIN * nominal;
        let gap = 1.16 - 7.02e-4 * nominal * nominal / (nominal + 1108.0);
        let part = nominal / 300.15;
        let intrinsic = 1.45e10 * part * part.sqrt() * (21.5565981 - gap / (2.0 * vtm0)).exp();

        // Doping comes per cm³ or per m³.
        let doping = |name: &str, usual: f64, most: f64| {
            let given = sized(name, usual);
            if given > most { given * 1e-6 } else { given }
        };
        let mut nch = doping("nch", 1.7e17, 1e20);
        if !model.has("nch") && model.has("gamma1") {
            let part = sized("gamma1", 0.0) * cox;
            nch = 3.021e22 * part * part;
        }
        let phi = 2.0 * vtm0 * (nch / intrinsic).ln();
        let sqrt_phi = phi.sqrt();
        let xdep0 = (2.0 * SILICON / (CHARGE * nch * 1e6)).sqrt() * sqrt_phi;
        let vbi = vtm0 * (1e20 * nch / (intrinsic * intrinsic)).ln();
        let xj = sized("xj", 0.15e-6);

        let vbm = sized("vbm", -3.0);
        let [k1, k2] = if model.has("k1") || model.has("k2") {
            [sized("k1", 0.53), sized("k2", -0.0186)]
        } else {
            let depth = sized("xt", 1.55e-7);
            let vbx = match model.has("vbx") {
                true => sized("vbx", 0.0),
                false => phi - 7.7348e-4 * nch * depth * depth,
            };
            let gamma = |name: &str, doping: f64| match model.has(name) {
                true => sized(name, 0.0),
                false => 5.753e-12 * doping.sqrt() / cox,
            };
            let gamma1 = gamma("gamma1", nch);
            let gamma2 = gamma("gamma2", sized("nsub", 6e16));
            let vbm = -vbm.abs();
            let near = (phi + vbx.abs()).sqrt() - sqrt_phi;
            let far = (phi * (phi - vbm)).sqrt() - phi;
            let k2 = (gamma1 - gamma2) * near / (2.0 * far + vbm);
            [gamma2 - 2.0 * k2 * (phi - vbm).sqrt(), k2]
        };
        let deepest = if k2 < 0.0 {
            let part = 0.5 * k1 / k2;
            (0.9 * (phi - part * part)).clamp(-30.0, -3.0)
        } else {
            -30.0
        };
        let vbsc = deepest.min(vbm);

        // The threshold and the flat band follow from each other.
        let named = if model.has("vth0") { "vth0" } else { "vtho" };
        let given = model.has(named).then(|| sign * sized(named, 0.0));
        let vfb = match (model.has("vfb"), given) {
            (true, _) => sized("vfb", 0.0),
            (false, Some(vth0)) => vth0 - phi - k1 * sqrt_phi,
            (false, None) => -1.0,
        };
        let vth0 = given.unwrap_or(vfb + phi + k1 * sqrt_phi);
        let (k1ox, k2ox) = (k1 * tox / toxm, k2 * tox / toxm);

        let drout = sized("drout", 0.56);
        let depth = (SILICON / OXIDE * tox * xdep0).sqrt();
        let faded = |by: f64| {
            let part = (-0.5 * by * leff / depth).exp();
            part + 2.0 * part * part
        };
        let theta0vb0 = faded(sized("dsub", plain("drout", 0.56)));
        let theta_rout = sized("pdiblc1", 0.39) * faded(drout) + sized("pdiblc2", 0.0086);

        let factor1 = (SILICON / OXIDE * tox).sqrt();
        let dvt = [sized("dvt0", 2.2), sized("dvt1", 0.53), sized("dvt2", -0.032)];
        let dvtw = [sized("dvt0w", 0.0), sized("dvt1w", 5.3e6), sized("dvt2w", -0.032)];
        let (k3, w0, nlx) = (sized("k3", 80.0), sized("w0", 2.5e-6), sized("nlx", 1.74e-7));
        let (kt1, kt1l) = (sized("kt1", -0.11), sized("kt1l", 0.0));
        let reach = factor1 * xdep0.sqrt();
        let short = |exponent: f64| fading((-0.5 * exponent / reach).into()).value;
        let vfbzb = vth0
            - dvtw[0] * short(dvtw[1] * weff * leff) * (vbi - phi)
            - dvt[0] * short(dvt[1] * leff) * (vbi - phi)
            + k3 * tox * phi / (weff + w0)
            + k1ox * ((1.0 + nlx / leff).sqrt() - 1.0) * sqrt_phi
            + (kt1 + kt1l / leff) * warmer
            - phi
            - k1 * sqrt_phi;

        let given_u0 = sized("u0", if is_n { 0.067 } else { 0.025 });
        let u0 = if given_u0 > 1.0 { given_u0 * 1e-4 } else { given_u0 };
        let [uc, uc1] = if mobility_kind == 3 { [-0.0465, -0.056] } else { [-0.0465e-9, -0.056e-9] };
        let moved = settings.or("delvto", 0.0) * sign;

        let (cgsl, cgdl) = (sized("cgsl", 0.0), sized("cgdl", 0.0));
        let fringe = 2.0 * OXIDE / 3.141592654 * (1.0 + 0.4e-6 / tox).ln();
        let fringe = sized("cf", fringe);
        let side = |name: &str, light: &str| {
            model.get(name).unwrap_or(match model.has("dlc") && dlc > 0.0 {
                true => dlc * cox - plain(light, 0.0),
                false => 0.6 * plain("xj", 0.15e-6) * cox,
            })
        };

        Ok(Law {
            mobility_kind,
            capacitance_kind: plain("capmod", 3.0) as i64,
            partition: plain("xpart", 0.0),
            tox,
            cox,
            vtm: PER_KELVIN * temperature,
            factor1,
            warmer,
            leff,
            weff,
            leff_cv,
            weff_cv,
            cdsc: [sized("cdsc", 2.4e-4), sized("cdscd", 0.0), sized("cdscb", 0.0)],
            cit: sized("cit", 0.0),
            nfactor: sized("nfactor", 1.0),
            xj,
            vsat: sized("vsat", 8e4) - sized("at", 3.3e4) * warmer,
            a0: sized("a0", 1.0),
            ags: sized("ags", 0.0),
            a1: sized("a1", 0.0),
            a2: sized("a2", 1.0),
            keta: sized("keta", -0.047),
            ngate: doping("ngate", 0.0, 1.000001e24),
            k1,
            k1ox,
            k2ox,
            k3,
            k3b: sized("k3b", 0.0),
            kt1,
            kt1l,
            kt2: sized("kt2", 0.022),
            w0,
            nlx,
            dvt,
            dvtw,
            vth0: vth0 + moved,
            ua: sized("ua", 2.25e-9) + sized("ua1", 4.31e-9) * warmer,
            ub: sized("ub", 5.87e-19) + sized("ub1", -7.61e-18) * warmer,
            uc: sized("uc", uc) + sized("uc1", uc1) * warmer,
            u0: u0 * (1.0 + warmer).powf(sized("ute", -1.5)) * settings.or("mulu0", 1.0),
            voff: sized("voff", -0.08),
            delta: sized("delta", 0.01),
            rds0: (sized("rdsw", 0.0) + sized("prt", 0.0) * warmer)
                / (weff * 1e6).powf(sized("wr", 1.0)),
            prwg: sized("prwg", 0.0),
            prwb: sized("prwb", 0.0),
            eta0: sized("eta0", 0.08),
            etab: sized("etab", -0.07),
            pclm: sized("pclm", 1.3),
            pdiblb: sized("pdiblcb", 0.0),
            pscbe1: sized("pscbe1", 4.24e8),
            pscbe2: sized("pscbe2", 1e-5),
            pvag: sized("pvag", 0.0),
            dwg: sized("dwg", 0.0),
            dwb: sized("dwb", 0.0),
            b0: sized("b0", 0.0),
            b1: sized("b1", 0.0),
            alpha: sized("alpha0", 0.0) + sized("alpha1", 0.0) * leff,
            beta0: sized("beta0", 30.0),
            cgsl,
            cgdl,
            ckappa: sized("ckappa", 0.6),
            vfbcv: sized("vfbcv", -1.0),
            acde: sized("acde", 1.0) * (nch / 2e16).powf(-0.25),
            moin: sized("moin", 15.0),
            noff: sized("noff", 1.0),
            voffcv: sized("voffcv", 0.0),
            abulk_cv: 1.0 + (sized("clc", 0.1e-6) / leff_cv).powf(sized("cle", 0.6)),
            overlap: [
                (side("cgso", "cgsl") + fringe) * weff_cv,
                (side("cgdo", "cgdl") + fringe) * weff_cv,
                model.get("cgbo").unwrap_or(2.0 * dwc * cox) * leff_cv,
            ],
            phi,
            sqrt_phi,
            xdep0,
            litl: (3.0 * xj * tox).sqrt(),
            vbi,
            cdep0: (CHARGE * SILICON * nch * 1e6 / 2.0 / phi).sqrt(),
            ldeb: (SILICON * vtm0 / (CHARGE * nch * 1e6)).sqrt() / 3.0,
            vbsc,
            vfb: vfb + moved,
            vfbzb: vfbzb + moved,
            theta0vb0,
            theta_rout,
        })
    }

    /// Currents and charges with the drain at the higher voltage.
    fn at(&self, [vgs, vds, vbs]: [Dual; 3], needs_charges: bool) -> Channel {
        let p = self;
        let (leff, vtm, cox) = (p.leff, p.vtm, p.cox);

        // The body never goes so deep that the equations fail.
        let part = vbs - p.vbsc - 0.001;
        let mut vbseff = p.vbsc + 0.5 * (part + (part * part - 0.004 * p.vbsc).sqrt());
        if vbseff.value < vbs.value {
            vbseff.value = vbs.value;
        }
        let (phis, sqrt_phis) = if vbseff.value > 0.0 {
            let square = p.phi * p.phi / (p.phi + vbseff);
            (square, p.phi * p.sqrt_phi / (p.phi + 0.5 * vbseff))
        } else {
            let phis = p.phi - vbseff;
            (phis, phis.sqrt())
        };
        let xdep = p.xdep0 / p.sqrt_phi * sqrt_phis;

        // The threshold, with short and narrow channels.
        let v0 = p.vbi - p.phi;
        let depth = p.factor1 * xdep.sqrt();
        let theta0 = fading(-0.5 * p.dvt[1] * leff / (depth * above(p.dvt[2] * vbseff)));
        let narrow = -0.5 * p.dvtw[1] * p.weff * leff / (depth * above(p.dvtw[2] * vbseff));
        let mut eta = p.eta0 + p.etab * vbseff;
        if eta.value < 1e-4 {
            eta = (2e-4 - eta) / (3.0 - 2e4 * eta);
        }
        let vth = p.vth0 - p.k1 * p.sqrt_phi + p.k1ox * sqrt_phis
            - p.k2ox * vbseff
            - p.dvt[0] * theta0 * v0
            - p.dvtw[0] * fading(narrow) * v0
            + (p.k3 + p.k3b * vbseff) * (p.tox * p.phi / (p.weff + p.w0))
            + p.k1ox * ((1.0 + p.nlx / leff).sqrt() - 1.0) * p.sqrt_phi
            + (p.kt1 + p.kt1l / leff + p.kt2 * vbseff) * p.warmer
            - eta * p.theta0vb0 * vds;

        // How fast the current fades below the threshold.
        let coupled = p.cdsc[0] + p.cdsc[1] * vds + p.cdsc[2] * vbseff;
        let n = above((p.nfactor * SILICON / xdep + coupled * theta0 + p.cit) / cox);

        // The gate of polysilicon loses a part of the voltage.
        let flat = p.vfb + p.phi;
        let vgs_eff = if p.ngate > 1e18 && p.ngate < 1e25 && vgs.value > flat {
            let scale = 1e6 * CHARGE * SILICON * p.ngate / (cox * cox);
            let across = scale * ((1.0 + 2.0 * (vgs - flat) / scale).sqrt() - 1.0);
            let rest = 1.12 - 0.5 * across * across / scale - 0.05;
            vgs - (1.12 - 0.5 * (rest + (rest * rest + 0.224).sqrt()))
        } else {
            vgs
        };
        let vgst = vgs_eff - vth;
        let wide = 2.0 * n * vtm;
        let vgsteff = if (vgst / wide).value > STEEP {
            vgst
        } else if ((2.0 * p.voff - vgst) / wide).value > STEEP {
            vtm * p.cdep0 / cox * ((vgst - p.voff) / (n * vtm)).exp()
        } else {
            let strong = wide * (1.0 + (vgst / wide).exp()).ln();
            let weak = ((2.0 * p.voff - vgst) / wide).exp();
            strong / (1.0 + wide * (cox / (vtm * p.cdep0)) * weak)
        };

        // The width of the channel and the resistance beside it.
        let rise = sqrt_phis - p.sqrt_phi;
        let mut weff = p.weff - 2.0 * (p.dwg * vgsteff + p.dwb * rise);
        if weff.value < 2e-8 {
            weff = 2e-8 * (4e-8 - weff) / (6e-8 - 2.0 * weff);
        }
        let part = p.prwg * vgsteff + p.prwb * rise;
        let rds = p.rds0
            * if part.value >= -0.9 { 1.0 + part } else { (0.8 + part) / (17.0 + 20.0 * part) };

        // The charge of the body along the channel.
        let part = leff / (leff + 2.0 * (p.xj * xdep).sqrt());
        let by_body = 0.5 * p.k1ox / sqrt_phis;
        let whole = 1.0 + by_body * (p.a0 * part + p.b0 / (p.weff + p.b1));
        let by_gate = p.ags * p.a0 * (part * part * part) * by_body;
        let turn = p.keta * vbseff;
        let turn = match turn.value >= -0.9 {
            true => 1.0 / (1.0 + turn),
            false => (17.0 + 20.0 * turn) / (0.8 + turn),
        };
        let abulk0 = at_least_a_tenth(whole) * turn;
        let abulk = at_least_a_tenth(whole - by_gate * vgsteff) * turn;

        // Mobility.
        let field = match p.mobility_kind {
            2 => vgsteff / p.tox,
            _ => (vgsteff + 2.0 * vth) / p.tox,
        };
        let slowed = match p.mobility_kind {
            1 | 2 => field * (p.ua + p.uc * vbseff + p.ub * field),
            _ => field * (p.ua + p.ub * field) * (1.0 + p.uc * vbseff),
        };
        let slowed = match slowed.value >= -0.8 {
            true => 1.0 + slowed,
            false => (0.6 + slowed) / (7.0 + 10.0 * slowed),
        };
        let ueff = p.u0 / slowed;

        // Where the carriers reach their highest speed.
        let wv_cox_rds = weff * p.vsat * cox * rds;
        let esat_l = 2.0 * p.vsat / ueff * leff;
        let lambda: Dual = if p.a1 == 0.0 {
            p.a2.into()
        } else if p.a1 > 0.0 {
            let rest = 1.0 - p.a2;
            let near = rest - p.a1 * vgsteff - 0.0001;
            1.0 - 0.5 * (near + (near * near + 0.0004 * rest).sqrt())
        } else {
            let near = p.a2 + p.a1 * vgsteff - 0.0001;
            0.5 * (near + (near * near + 0.0004 * p.a2).sqrt())
        };
        let vgst2 = vgsteff + 2.0 * vtm;
        let vdsat = if rds.value == 0.0 && lambda.value == 1.0 {
            esat_l * vgst2 / (abulk * esat_l + vgst2)
        } else {
            let lost = abulk * wv_cox_rds;
            let a = 2.0 * abulk * (lost - 1.0 + 1.0 / lambda);
            let b = vgst2 * (2.0 / lambda - 1.0) + abulk * esat_l + 3.0 * vgst2 * lost;
            let c = vgst2 * (esat_l + 2.0 * vgst2 * wv_cox_rds);
            (b - (b * b - 2.0 * a * c).sqrt()) / a
        };
        let rest = vdsat - vds - p.delta;
        let vdseff = vdsat - 0.5 * (rest + (rest * rest + 4.0 * p.delta * vdsat).sqrt());
        let mut vdseff = nothing_at_zero(vdseff, vds);
        let short_of_sat = 1.0 - 0.5 * abulk * vdsat / vgst2;
        let vasat = (esat_l + vdsat + 2.0 * wv_cox_rds * vgsteff * short_of_sat)
            / (2.0 / lambda - 1.0 + wv_cox_rds * abulk);
        vdseff.value = vdseff.value.min(vds.value);
        let beyond = vds - vdseff;

        // The slope of the current in saturation.
        let vaclm: Dual = if p.pclm > 0.0 && beyond.value > 1e-10 {
            leff * (abulk + vgsteff / esat_l) * beyond / (p.pclm * abulk * p.litl)
        } else {
            LARGE.into()
        };
        let vadibl: Dual = if p.theta_rout > 0.0 {
            let across = abulk * vdsat;
            let plain = (vgst2 - vgst2 * across / (vgst2 + across)) / p.theta_rout;
            let part = p.pdiblb * vbseff;
            match part.value >= -0.9 {
                true => plain / (1.0 + part),
                false => plain * (17.0 + 20.0 * part) / (0.8 + part),
            }
        } else {
            LARGE.into()
        };
        let part = p.pvag / esat_l * vgsteff;
        let by_gate = match part.value > -0.9 {
            true => 1.0 + part,
            false => (0.8 + part) / (17.0 + 20.0 * part),
        };
        let va = vasat + by_gate * vaclm * vadibl / (vaclm + vadibl);
        let hot = p.pscbe1 * p.litl;
        let vascbe: Dual = if p.pscbe2 <= 0.0 {
            LARGE.into()
        } else if beyond.value > hot / STEEP {
            leff * (hot / beyond).exp() / p.pscbe2
        } else {
            (LARGE * leff / p.pscbe2).into()
        };

        // The current.
        let beta = ueff * cox * weff / leff;
        let conductance = beta * vgsteff * (1.0 - 0.5 * abulk * vdseff / vgst2)
            / (1.0 + vdseff / esat_l);
        let linear = conductance * vdseff / (1.0 + conductance * rds);
        let saturated = linear * (1.0 + beyond / va);
        let current = saturated * (1.0 + beyond / vascbe);
        let to_body: Dual = if p.alpha <= 0.0 || p.beta0 <= 0.0 {
            0.0.into()
        } else if beyond.value > p.beta0 / STEEP {
            p.alpha / leff * beyond * (-p.beta0 / beyond).exp() * saturated
        } else {
            p.alpha / leff * TINY * beyond * saturated
        };

        let charges = if !needs_charges || p.partition < 0.0 {
            [Dual::from(0.0); 3]
        } else if p.capacitance_kind == 0 {
            p.simple_charges([vgs_eff, vds, vbs], phis, sqrt_phis, abulk0)
        } else {
            let body = if vbseff.value < 0.0 { vbseff } else { p.phi - phis };
            p.charges([vgs_eff, vds, body], vgst, vth, n, abulk0)
        };
        Channel { threshold: vth.value, current, to_body, charges }
    }

    /// Charges of long channels (CAPMOD 0).
    fn simple_charges(
        &self,
        [vgs, vds, vbs]: [Dual; 3],
        phis: Dual,
        sqrt_phis: Dual,
        abulk0: Dual,
    ) -> [Dual; 3] {
        let body = if vbs.value < 0.0 { vbs } else { self.phi - phis };
        let whole = self.cox * self.weff_cv * self.leff_cv;
        let vfb = self.vfbcv;
        let vgst = vgs - (vfb + self.phi + self.k1ox * sqrt_phis);
        let over = vgs - body - vfb;
        if over.value <= 0.0 {
            return [whole * over, -whole * over, 0.0.into()];
        }
        if vgst.value <= 0.0 {
            let half = 0.5 * self.k1ox;
            let gate = whole * self.k1ox * ((half * half + over).sqrt() - half);
            return [gate, -gate, 0.0.into()];
        }
        let vdsat = vgst / (abulk0 * self.abulk_cv);
        let top = vgs - vfb - self.phi;
        if vdsat.value <= vds.value {
            let gate = whole * (top - vdsat / 3.0);
            let channel = -2.0 / 3.0 * whole * vgst;
            return [gate, -(gate + channel), self.part_at_drain([0.0, 0.4, 0.5]) * channel];
        }
        let scale = 0.25 * whole * vgst / vdsat;
        let near = 2.0 * vdsat - vds;
        let bend = vds / (3.0 * near);
        let curve = bend * vds;
        let gate = whole * (top - 0.5 * (vds - curve));
        let channel = -2.0 * scale * (near + curve);
        let drain = if self.partition > 0.5 {
            scale * (2.0 * vds - near - 3.0 * curve)
        } else if self.partition < 0.5 {
            let square = 8.0 * vdsat * vdsat - 6.0 * vdsat * vds + 1.2 * vds * vds;
            scale * (vds - near - bend / near * square)
        } else {
            0.5 * channel
        };
        [gate, -(gate + channel), drain]
    }

    /// One of three values, by how the channel's charge is shared: nothing to the drain, 40 % or
    /// the half.
    fn part_at_drain(&self, [none, less, half]: [f64; 3]) -> f64 {
        if self.partition > 0.5 {
            none
        } else if self.partition < 0.5 {
            less
        } else {
            half
        }
    }

    /// Charges of short channels (CAPMOD 1 to 3).
    fn charges(
        &self,
        [vgs, vds, vbs]: [Dual; 3],
        vgst: Dual,
        vth: Dual,
        n: Dual,
        abulk0: Dual,
    ) -> [Dual; 3] {
        let p = self;
        let whole = p.cox * p.weff_cv * p.leff_cv;
        let wide = p.vtm * n * p.noff;
        let part = (vgst - p.voffcv) / wide;
        let vgsteff = if part.value > STEEP {
            vgst - p.voffcv
        } else if part.value < -STEEP {
            wide * (1.0 + TINY).ln()
        } else {
            wide * (1.0 + part.exp()).ln()
        };
        let abulk = abulk0 * p.abulk_cv;
        // The charge of the channel at gate and source, and in the body below it.
        let shared = |scale: Dual, over: Dual, across: Dual| {
            let along = abulk * across;
            let twelve = 12.0 * (over - 0.5 * along + 1e-20);
            let curve = along * across / twelve;
            let gate = scale * (over - 0.5 * across + curve);
            let body = scale * (1.0 - abulk) * (0.5 * across - curve);
            let source = if p.partition > 0.5 {
                -scale * (0.5 * over + 0.25 * along - along * along / (2.0 * twelve))
            } else if p.partition < 0.5 {
                let one = twelve / 12.0;
                let cube = over
                    * (2.0 / 3.0 * along * along + over * (over - 4.0 / 3.0 * along))
                    - 2.0 / 15.0 * along * along * along;
                -0.5 * scale / (one * one) * cube
            } else {
                -0.5 * (gate + body)
            };
            [gate, body, source]
        };
        let split = |[gate, body, source]: [Dual; 3], more: Dual| {
            let (gate, body) = (gate + more, body - more);
            [gate, body, -(gate + body + source)]
        };
        let half = 0.5 * p.k1ox;

        if p.capacitance_kind == 1 {
            let over = vgs - vbs - p.vfbzb - vgsteff;
            let depleted = if over.value <= 0.0 {
                whole * over
            } else {
                whole * p.k1ox * ((half * half + over).sqrt() - half)
            };
            let vdsat = vgsteff / abulk;
            let channel = if vdsat.value < vds.value {
                let source = -whole * p.part_at_drain([2.0 / 3.0, 0.4, 1.0 / 3.0]);
                let gate = whole * (vgsteff - vdsat / 3.0);
                [gate, whole / 3.0 * (vdsat - vgsteff), source * vgsteff]
            } else {
                shared(whole.into(), vgsteff, vds)
            };
            return split(channel, depleted);
        }

        // The flat band is reached without a corner.
        let rest = p.vfbzb - vgs + vbs - 0.02;
        let vfbeff = p.vfbzb - 0.5 * (rest + (rest * rest + 0.08 * p.vfbzb.abs()).sqrt());
        let depletion = |scale: Dual| {
            let over = vgs - vfbeff - vbs - vgsteff;
            let depth = if p.k1ox == 0.0 {
                0.0.into()
            } else if over.value < 0.0 {
                over / p.k1ox
            } else {
                (half * half + over).sqrt() - half
            };
            scale * (vfbeff - p.vfbzb) + scale * p.k1ox * depth
        };
        if p.capacitance_kind == 2 {
            let vdsat = vgsteff / abulk;
            let across = nothing_at_zero(below(vdsat, vds, 0.02), vds);
            return split(shared(whole.into(), vgsteff, across), depletion(whole.into()));
        }

        // The layer of charge has a thickness of its own.
        let behind = |thickness: Dual| {
            let layer = SILICON / thickness;
            whole * layer / (p.cox + layer)
        };
        let tox = 1e8 * p.tox;
        let bent = (vgs - vbs - p.vfbzb) / tox * p.acde;
        let thickness: Dual = if bent.value.abs() < STEEP {
            p.ldeb * bent.exp()
        } else {
            (p.ldeb * if bent.value < 0.0 { TINY } else { LARGE }).into()
        };
        let link = 1e-3 * p.tox;
        let rest = p.ldeb - thickness - link;
        let thickness = p.ldeb - 0.5 * (rest + (rest * rest + 4.0 * link * p.ldeb).sqrt());
        let depleted = depletion(behind(thickness));

        let (scale, twice) = if p.k1ox <= 0.0 {
            (0.25 * p.moin * p.vtm, p.sqrt_phi)
        } else {
            (p.moin * p.vtm * p.k1ox * p.k1ox, 2.0 * p.k1ox * p.sqrt_phi)
        };
        let bent = p.vtm * (1.0 + (twice + vgsteff) * vgsteff / scale).ln();
        let part = vgsteff - bent - 0.001;
        let over = 0.5 * (part + (part * part + 0.004 * vgsteff).sqrt());
        let far = 4.0 * (vth - p.vfbzb - p.phi);
        let field = match far.value >= 0.0 {
            true => vgsteff + far,
            false => vgsteff + 1e-20,
        } / (2.0 * tox);
        let scale = behind(1.9e-9 / (1.0 + field.powf(0.7)));
        let across = nothing_at_zero(below(over / abulk, vds, 0.02), vds);
        // Here the gate's part holds only the channel; the body's charge comes on top.
        let along = abulk * across;
        let twelve = 12.0 * (over - 0.5 * along + 1e-20);
        let [_, body, source] = shared(scale, over, across);
        let inverted = scale * (over - along * (0.5 - along / twelve));
        let source = if p.partition == 0.5 { -0.5 * inverted } else { source };
        split([inverted - body, body, source], depleted)
    }

    /// The charge between the gate and one side for the overlap. `light` is the capacitance of its
    /// part with little doping.
    fn overlapped(&self, voltage: Dual, fixed: f64, light: f64) -> Dual {
        let light = self.weff_cv * light;
        match self.capacitance_kind {
            0 => fixed * voltage,
            1 if voltage.value < 0.0 => {
                let root = (1.0 - 4.0 * voltage / self.ckappa).sqrt();
                fixed * voltage - 0.5 * light * self.ckappa * (root - 1.0)
            }
            1 => (fixed + light) * voltage,
            _ => {
                let near = voltage + 0.02;
                let low = 0.5 * (near - (near * near + 0.08).sqrt());
                let root = (1.0 - 4.0 * low / self.ckappa).sqrt();
                (fixed + light) * voltage - light * (low + 0.5 * self.ckappa * (root - 1.0))
            }
        }
    }
}

/// A junction between the body and the drain or the source.
#[derive(Clone)]
struct Side {
    saturation: f64,
    /// The voltage from which the current is a straight line.
    knee: f64,
    layers: [Depletion; 3],
}

#[derive(Clone)]
pub struct Bsim3 {
    block: Block,
    ports: Ports,
    law: Law,
    /// At the source, then at the drain.
    sides: [Side; 2],
    /// The thermal voltage with the junctions' emission coefficient.
    vt: f64,
    /// Conductances of drain and source.
    series: [f64; 2],
    /// Charges of gate, body and drain.
    charges: [State; 3],
    small: Small,
}

/// Slopes of currents and charges for small signals: from where to where, and by the voltages of
/// gate, drain and body from the source.
#[derive(Clone, Default)]
struct Small {
    flows: Vec<([usize; 2], Dual, Dual)>,
}

impl Bsim3 {
    pub fn new(setup: &mut Setup, element: &Element) -> Result<Bsim3, String> {
        let (model, settings) = (setup.model(element), &element.settings);
        for (name, what) in [
            ("nqsmod", "channels that follow with a delay (NQSMOD)"),
            ("acnqsmod", "channels that follow with a delay (ACNQSMOD)"),
            ("acm", "areas calculated from the layout (ACM)"),
        ] {
            if settings.or(name, model.or(name, 0.0)) != 0.0 {
                return Err(format!("its model needs {what}, which is not supported yet"));
            }
        }
        let kind = element.model.map_or("", |m| setup.circuit.models[m].kind.as_str());
        let sign = if kind == "pmos" { -1.0 } else { 1.0 };
        let warmth = Warmth::new(setup.temperature_of(settings), setup.nominal_temperature(model));
        let size = |name| settings.or(name, model.or(name, 5e-6));
        let sizes = [size("l"), size("w")];
        let law = Law::new(sign, model, settings, sizes, warmth.temperature, warmth.nominal)?;

        let emission = model.or("nj", 1.0);
        let gap = |temperature: f64| {
            let gap = 1.16 - 7.02e-4 * temperature * temperature / (temperature + 1108.0);
            gap / (PER_KELVIN * temperature)
        };
        let ratio = warmth.temperature / warmth.nominal;
        let grown = gap(warmth.nominal) - gap(warmth.temperature) + model.or("xti", 3.0) * ratio.ln();
        let grown = (grown / emission).exp();
        let vt = law.vtm * emission;
        let warm = |value: f64, by: &str| value * (1.0 + model.or(by, 0.0) * warmth.rise).max(0.0);
        let cool = |value: f64, by: &str| (value - model.or(by, 0.0) * warmth.rise).max(0.01);
        let (cjsw, pbsw) = (model.or("cjsw", 5e-10), model.or("pbsw", 1.0));
        let mjsw = model.or("mjsw", 0.33);
        let knee_current = model.or("ijth", 0.1);
        let side = |area: &str, edge: &str| {
            let (area, edge) = (settings.or(area, 0.0), settings.or(edge, 0.0));
            let saturation = if area <= 0.0 && edge <= 0.0 {
                1e-14
            } else {
                (area * model.or("js", 1e-4) + edge * model.or("jsw", 0.0)).max(0.0) * grown
            };
            // A straight line above zero, as BSIM3 has it.
            let layer = |capacitance: f64, potential: f64, grading: f64| {
                Depletion::new(capacitance, potential, grading, 0.0)
            };
            let (far, near) = ((edge - law.weff).max(0.0), edge.min(law.weff));
            Side {
                saturation,
                knee: match knee_current > 0.0 && saturation > 0.0 {
                    true => vt * (knee_current / saturation + 1.0).ln(),
                    false => f64::INFINITY,
                },
                layers: [
                    layer(
                        warm(model.or("cj", 5e-4), "tcj") * area,
                        cool(model.or("pb", 1.0), "tpb"),
                        model.or("mj", 0.5),
                    ),
                    layer(warm(cjsw, "tcjsw") * far, cool(pbsw, "tpbsw"), mjsw),
                    layer(
                        warm(model.or("cjswg", cjsw), "tcjswg") * near,
                        cool(model.or("pbswg", pbsw), "tpbswg"),
                        model.or("mjswg", mjsw),
                    ),
                ],
            }
        };
        let sides = [side("as", "ps"), side("ad", "pd")];

        let series = ["nrd", "nrs"].map(|squares| {
            let resistance = model.or("rsh", 0.0) * settings.or(squares, 1.0);
            if resistance > 0.0 { 1.0 / resistance } else { 0.0 }
        });
        let count = settings.or("m", 1.0);
        let is_off = settings.flag("off");
        let start = Ports::start(settings);
        let mut nodes = element.nodes.clone();
        nodes.resize(4, element.nodes[2]);
        let mut inner = |outer: usize, name: &str| {
            if series[outer / 2] == 0.0 {
                return outer;
            }
            nodes.push(setup.inner_node(element, name));
            nodes.len() - 1
        };
        let (drain, source) = (inner(DRAIN, "drain"), inner(SOURCE, "source"));
        let groups: [&[usize]; 3] =
            [&[drain, GATE, source, BODY], &[DRAIN, drain], &[SOURCE, source]];
        let mut block = Block::new(setup, nodes, &groups);
        block.sign = sign;
        block.count = count;
        let critical = critical_voltage(warmth.vt, 1e-14);
        Ok(Bsim3 {
            block,
            ports: Ports {
                drain,
                source,
                state: setup.states(3),
                off: is_off,
                start,
                guess: [law.vth0 + 0.1, 0.1, 0.0],
                threshold: law.vth0,
                vt: warmth.vt,
                critical: [critical; 2],
            },
            law,
            sides,
            vt,
            series,
            charges: [setup.charge(), setup.charge(), setup.charge()],
            small: Small::default(),
        })
    }

    /// The currents and charges at voltages of gate, drain and body from the source: the channel,
    /// what goes to the body, and both junctions, each from where to where.
    fn at(
        &mut self,
        voltages: [f64; 3],
        gmin: f64,
        needs_charges: bool,
    ) -> ([([usize; 2], Dual); 4], [Dual; 3]) {
        let [vgs, vds, vbs] = std::array::from_fn(|at| Dual::variable(voltages[at], at));
        let (drain, source) = (self.ports.drain, self.ports.source);
        let is_turned = vds.value < 0.0;
        let law = &self.law;
        let channel = match is_turned {
            false => law.at([vgs, vds, vbs], needs_charges),
            true => law.at([vgs - vds, -vds, vbs - vds], needs_charges),
        };
        self.ports.threshold = channel.threshold;
        let (high, low) = if is_turned { (source, drain) } else { (drain, source) };

        let mut charges = [Dual::from(0.0); 3];
        if needs_charges {
            let [gate, body, far] = channel.charges;
            let at_drain = if is_turned { -(gate + body + far) } else { far };
            let to_drain = law.overlapped(vgs - vds, law.overlap[1], law.cgdl);
            let to_source = law.overlapped(vgs, law.overlap[0], law.cgsl);
            let to_body = law.overlap[2] * (vgs - vbs);
            charges = [gate + to_drain + to_source + to_body, body - to_body, at_drain - to_drain];
        }
        let mut junction = |place: usize, voltage: Dual| {
            let side = &self.sides[place];
            let at = voltage.value.min(side.knee);
            let grown = side.saturation * (at / self.vt).exp();
            let slope = grown / self.vt;
            let current = grown - side.saturation + slope * (voltage.value - at);
            if needs_charges {
                let mut charge = Dual::from(0.0);
                for layer in &side.layers {
                    let (value, slope) = layer.at(voltage.value);
                    charge = charge + voltage.chain(value, slope);
                }
                charges[1] = charges[1] + charge;
                if place == 1 {
                    charges[2] = charges[2] - charge;
                }
            }
            voltage.chain(current, slope) + gmin * voltage
        };
        let (at_source, at_drain) = (junction(0, vbs), junction(1, vbs - vds));
        let flows = [
            ([high, low], channel.current),
            ([high, BODY], channel.to_body),
            ([BODY, source], at_source),
            ([BODY, drain], at_drain),
        ];
        (flows, charges)
    }

    /// The currents for small signals.
    fn flows(&self, mut add: impl FnMut([usize; 2], [usize; 2], f64, f64)) {
        let source = self.ports.source;
        let controls = [[GATE, source], [self.ports.drain, source], [BODY, source]];
        for (path, current, charge) in &self.small.flows {
            for (at, control) in controls.into_iter().enumerate() {
                add(*path, control, current.by[at], charge.by[at]);
            }
        }
        for ((outer, inner), conductance) in
            [(DRAIN, self.ports.drain), (SOURCE, source)].into_iter().zip(self.series)
        {
            if inner != outer {
                add([outer, inner], [outer, inner], conductance, 0.0);
            }
        }
    }
}

impl Device for Bsim3 {
    fn load(&mut self, sim: &mut Sim) {
        let voltages = self.ports.voltages(&self.block, sim);
        let needs_charges = sim.needs_charges();
        let (flows, charges) = self.at(voltages, sim.gmin, needs_charges);
        let (drain, source) = (self.ports.drain, self.ports.source);
        let ends = [GATE, BODY, drain];
        if sim.phase == Phase::SmallSignal {
            let zero = Dual::from(0.0);
            self.small.flows = flows.map(|(path, current)| (path, current, zero)).to_vec();
            let stored = ends.into_iter().zip(charges);
            self.small.flows.extend(stored.map(|(end, charge)| ([end, source], zero, charge)));
            return;
        }
        self.block.clear();
        let controls = [[GATE, source], [drain, source], [BODY, source]];
        let slopes = |by: [f64; 3], scale: f64| -> [_; 3] {
            std::array::from_fn(|at| (controls[at], scale * by[at], voltages[at]))
        };
        for (path, current) in flows {
            self.block.flow(path, current.value, &slopes(current.by, 1.0));
        }
        if needs_charges {
            for (at, charge) in charges.into_iter().enumerate() {
                let current = sim.charge(self.charges[at], charge.value);
                let slopes = slopes(charge.by, sim.ag[0]);
                self.block.flow([ends[at], source], current, &slopes);
            }
        }
        self.ports.keep(sim, voltages);
        if drain != DRAIN {
            self.block.conduct(DRAIN, drain, self.series[0]);
        }
        if source != SOURCE {
            self.block.conduct(SOURCE, source, self.series[1]);
        }
        self.block.load(sim);
    }

    fn load_small(&self, _: &Sim, small: &mut SmallSignal) {
        self.flows(|path, control, conductance, capacitance| {
            self.block.small(small, path, control, conductance, capacitance);
        });
    }

    fn current(&self, sim: &Sim, terminal: usize) -> f64 {
        if terminal > BODY { 0.0 } else { self.block.current(sim, terminal) }
    }

    fn small_current(&self, _: &Sim, small: &SmallSignal, x: &[Complex], terminal: usize) -> Complex {
        let mut current = Complex::default();
        self.flows(|path, control, conductance, capacitance| {
            let admittance = Complex::new(conductance, small.omega * capacitance);
            current += self.block.small_part(x, terminal, path, control, admittance);
        });
        current
    }
}
