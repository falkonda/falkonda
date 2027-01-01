//! What is in bitstreams: `count ONE.bin …`

use ecad_fpga::ice40;

fn main() {
    for name in std::env::args().skip(1) {
        let bytes = std::fs::read(&name).expect("a bitstream");
        let ice40::bits::Read::Done(bits) = ice40::bits::read(&bytes) else { panic!("{name} is no bitstream") };
        let begin = std::time::Instant::now();
        let chip = ice40::Chip::of(bits.die);
        let read = begin.elapsed();
        let begin = std::time::Instant::now();
        let design = ice40::build(chip, &bits);
        let built = begin.elapsed();
        let begin = std::time::Instant::now();
        let simple = ecad_fpga::simplify::simplify(design.clone(), &[]);
        println!("{name}: chip {read:.1?}, cells {built:.1?}, simpler {:.1?}", begin.elapsed());
        for d in [&design, &simple.design] {
            println!(
                "  {} tables, {} carries, {} flip-flops, {} latches, {} products, {} sums, {} memories, lacks {:?}",
                d.luts.len(), d.carries.len(), d.flips.len(), d.latches.len(), d.products.len(), d.sums.len(), d.memories.len(), d.lacks
            );
        }
        println!("  clocks {:?}", simple.design.clocks);
        let used = simple.design.pads.iter().filter(|p| p.drives != 0 || p.level.is_some());
        for p in used {
            println!("  pad {},{},{}: in {:?} out {} drives {} pull {:?} sinks {:?}", p.pad / 2 / chip.height, p.pad / 2 % chip.height, p.pad % 2, p.level, p.out, p.drives, p.pulls_up, p.sinks);
        }
    }
}
