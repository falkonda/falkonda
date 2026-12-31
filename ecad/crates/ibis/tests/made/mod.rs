//! A made-up chip, written like the files of makers. Tests of several crates read it.

/// An output of 25 ohms at 3.3 V with 3 pF, measured into 50 ohms to ground and to the supply. It switches by turning
/// one half down while the other one comes, in 1 ns.
pub fn text() -> String {
    let mut s = String::from(
        "|A chip that nobody makes\n[IBIS Ver]   4.2\n[File Name]  made_up.ibs\n[File Rev]   1.0\n[Component]  MADE1\n\
         [Manufacturer] Nobody\n[Package]\n|       typ   min   max\nR_pkg  100m  50m   200m\nL_pkg  2nH   1nH   3nH\n\
         C_pkg  0.5pF 0.3pF 0.8pF\n[Pin] signal_name model_name R_pin L_pin C_pin\n1 VDD POWER\n2 GND GND\n3 CLK clk 80m 1.5nH 0.4pF\n\
         4 DATA_P data\n5 DATA_N data\n6 RESET in\n[Diff Pin] inv_pin vdiff tdelay_typ tdelay_min tdelay_max\n4 5 200mV 0 NA NA\n\
         [Model Selector] data\nout25 25 ohms, fast\nout50 50 ohms, slow\n",
    );
    for (name, ohms) in [("out25", 25.0), ("clk", 25.0), ("out50", 50.0)] {
        s += &format!(
            "[Model] {name}\nModel_type I/O\nVinl = 0.8\nVinh = 2.0\nVmeas = 1.65\nCref = 15pF\nC_comp 3pF 2pF 4pF\n\
             [Voltage Range] 3.3 3.0 3.6\n"
        );
        for (table, sign) in [("[Pulldown]", 1.0), ("[Pullup]", -1.0)] {
            s += &format!("{table}\n");
            for v in [-3.3, 0.0, 3.3, 6.6] {
                let i = sign * v / ohms;
                s += &format!("{v} {i:.6e} {:.6e} {:.6e}\n", i * 0.8, i * 1.2);
            }
        }
        s += "[GND Clamp]\n-3.3 -0.3 NA NA\n-0.6 0 NA NA\n3.3 0 NA NA\n[Power Clamp]\n-3.3 0.3 NA NA\n-0.6 0 NA NA\n3.3 0 NA NA\n";
        s += "[Ramp]\ndV/dt_r 1.32/0.6n NA NA\ndV/dt_f 1.32/0.6n NA NA\n";
        for (rises, to) in [(true, 0.0), (true, 3.3), (false, 0.0), (false, 3.3)] {
            let name = if rises { "[Rising Waveform]" } else { "[Falling Waveform]" };
            s += &format!("{name}\nR_fixture = 50\nV_fixture = {to}\n");
            // What this pin really does, by small steps.
            let (mut v, step) = (f64::NAN, 1e-13);
            for i in 0..=40_000 {
                let up = ((i as f64 * step - 0.5e-9) / 1e-9).clamp(0.0, 1.0);
                let up = if rises { up } else { 1.0 - up };
                let siemens = 1.0 / 50.0 + 1.0 / ohms;
                let amps = to / 50.0 + up * 3.3 / ohms;
                if i == 0 {
                    v = amps / siemens;
                }
                if i % 500 == 0 {
                    s += &format!("{:.3}n {v:.6} NA NA\n", i as f64 * step * 1e9);
                }
                v += (amps - v * siemens) * step / 3e-12;
            }
        }
    }
    s + "[Model] in\nModel_type Input\nVinl = 0.8\nVinh = 2.0\nC_comp 5pF NA NA\n[Voltage Range] 3.3 3.0 3.6\n[End]\n"
}
