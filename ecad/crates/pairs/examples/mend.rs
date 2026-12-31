//! `mend BOARD OUT [zigzag] [speed]`: mends all pairs of a board and tells what became of them.
use ecad_pairs::*;
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut board = ecad_board::Board::open(std::path::Path::new(&args[1])).unwrap();
    let rules = ecad_rules::Rules::load(&board, &ecad_shape::Places::new(&board));
    let advisor = ecad_advice::Advisor::new(&board, &rules);
    let speed = args.get(4).and_then(|s| s.parse::<f64>().ok()).map(|s| s * 1e9);
    let name = std::env::var("ONLY").unwrap_or_default();
    let nets: Vec<_> = pairs(&advisor, &board).into_iter().filter(|n| board.nets[n.0 as usize].contains(&name)).collect();
    let begun = std::time::Instant::now();
    if args.get(3).is_some_and(|a| a == "zigzag") {
        for net in nets {
            let w = weave(&mut board, net, None, "Zigzag", false).unwrap();
            let w = w.map(|w| format!("{:.2} -> {:.2} ps, worst {:.2} -> {:.2}, {:.1} mm {:.2} wide, {:.2} longer {:?}", w.before.usual, w.after.usual, w.before.worst, w.after.worst, w.length, w.wide, w.longer, w.but));
            println!("{:28} {} {:.1?}", board.nets[net.0 as usize], w.unwrap_or("not followed".into()), begun.elapsed());
        }
    } else {
        let all = mend(&mut board, &nets, How { speed, is_free: std::env::var_os("FREE").is_some() }, "Mend", false, |_| {}).unwrap();
        for (net, m) in nets.iter().zip(all) {
            let m = m.map(|m| {
                let sum = |a: &Along| format!("end {:.2} worst {:.2} late {:.0} mm", a.end, a.worst().0, a.late().iter().map(|l| l[1] - l[0]).sum::<f64>().abs());
                format!("{} -> {} (allowed {:.2}) off {} {:?} {:?}", sum(&m.before), sum(&m.after), m.after.needs.lag, m.taken_off, m.put.iter().map(|p| (p.cause, (p.add * 100.0).round() / 100.0, p.off.round())).collect::<Vec<_>>(), m.but)
            });
            println!("{:28} {}", board.nets[net.0 as usize], m.unwrap_or("not followed".into()));
        }
        println!("{:.1?}", begun.elapsed());
    }
    std::fs::write(&args[2], board.doc.write(Default::default()).to_string()).unwrap();
}
