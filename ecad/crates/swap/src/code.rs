//! Which net is on which pin of an FPGA, in the file that its own program reads.

use crate::find::Found;
use crate::kinds::Fpga;
use ecad_schematic::Nets;
use std::fmt::Write;

/// A file for the program of the FPGA.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Code {
    pub name: String,
    pub text: String,
}

/// `nets` are those of the schematic before the swaps.
pub(crate) fn code(found: &Found, origin: &[usize], nets: &Nets) -> Vec<Code> {
    let mut out = Vec::new();
    for (reference, fpga) in &found.fpgas {
        let start = match fpga {
            Fpga::Xilinx | Fpga::Ice40 => "#",
            Fpga::Ecp5 => "//",
        };
        let mut text = format!("{start} Pins of {reference}, from the schematic\n");
        let mut all: Vec<(String, &str, &str)> = Vec::new();
        for (p, &o) in origin.iter().enumerate().filter(|(p, _)| found.pins[*p].reference == *reference) {
            let (pin, was) = (&found.pins[p], &found.pins[o]);
            let Some(net) = was.spot.net.filter(|n| nets.all[*n].nodes.len() > 1) else { continue };
            // Supplies and pins for loading are not up to the program.
            let is_io = pin.name.starts_with("IO") || (*fpga == Fpga::Ecp5 && fpga.free(&pin.name).is_some());
            if is_io {
                all.push((crate::short(&nets.all[net].name), &pin.spot.pad, if p == o { "" } else { &was.spot.pad }));
            }
        }
        all.sort_by(|a, b| ecad_schematic::natural_order(&a.0, &b.0));
        for (net, pad, was) in all {
            let line = match fpga {
                Fpga::Xilinx => format!("set_property PACKAGE_PIN {pad} [get_ports {{{net}}}]"),
                Fpga::Ice40 => format!("set_io {net} {pad}"),
                Fpga::Ecp5 => format!("LOCATE COMP \"{net}\" SITE \"{pad}\";"),
            };
            if !was.is_empty() {
                let _ = writeln!(text, "{start} was on {was}");
            }
            let _ = writeln!(text, "{line}");
        }
        let ending = match fpga {
            Fpga::Xilinx => "xdc",
            Fpga::Ice40 => "pcf",
            Fpga::Ecp5 => "lpf",
        };
        out.push(Code { name: format!("{reference}.{ending}"), text });
    }
    out
}
