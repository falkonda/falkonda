//! Shows the steps that a bitstream becomes: `steps ONE.bin`

use ecad_fpga::ice40;

fn main() {
    let file = std::env::args().nth(1).expect("a bitstream");
    let ice40::bits::Read::Done(bits) = ice40::bits::read(&std::fs::read(file).expect("a bitstream")) else { panic!("no bitstream") };
    let design = ice40::build(ice40::Chip::of(bits.die), &bits);
    let plan = ecad_fpga::words::Plan::new(ecad_fpga::simplify::simplify(design, &[]));
    print!("{}", plan.list());
    println!("{}", plan.tell());
}
