//! `on_board BOARD NET...`: signals of a board between chips that have files of their makers, here and in ngspice. The
//! lines lose nothing in both, as ngspice has none that lose as real ones do; the last number is what the loss is worth.

use ecad_advice::Advisor;
use ecad_board::Board;
use ecad_channel::{Eyes, Models};
use ecad_ibis::{Meeting, Play, Seat};
use ecad_rules::Rules;
use ecad_shape::Places;
use ecad_wave::Network;
use std::fmt::Write;
use std::path::Path;
use std::process::Command;

const LONG: f64 = 20e-9;
const STEPS: usize = 16384;
const HERTZ: f64 = 1e9;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let path = Path::new(&args[0]);
    let board = Board::open(path).expect("a board");
    let rules = Rules::load(&board, &Places::new(&board));
    let advisor = Advisor::new(&board, &rules);
    let models = Models::find(&advisor, &board, path, &[]);
    let eyes = Eyes::with(&advisor, &board, |_| None, Some(&models));
    let name = |n: ecad_board::NetId| board.nets[n.0 as usize].rsplit('/').next().unwrap_or_default().to_owned();
    let every = LONG / STEPS as f64;
    let folder = std::env::temp_dir().join(format!("ecad-board-against-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    for s in eyes.sights(|all| all.iter().any(|&n| args[1..].contains(&name(n)))) {
        let part = |p: u32| board.footprints[p as usize].reference();
        let what = format!("{} from {} to {}", name(s.nets[0]), part(s.from), part(s.to));
        let Some(c) = eyes.circuit(&s) else {
            println!("{what}: not both chips have a file");
            continue;
        };
        let Some(plain) = c.network.without_loss(HERTZ) else {
            println!("{what}: runs beside another line of its own signal");
            continue;
        };
        // 0 1 0 1 1 0 0 0 1 0
        let bit = 1.0 / s.traffic.speed;
        let changes: Vec<(f64, bool)> = [1, 2, 3, 5, 8, 9].iter().enumerate().map(|(i, k)| (2e-9 + f64::from(*k) * bit, i % 2 == 0)).collect();
        let seats = [(c.at[0], c.sender.farads), (c.at[1], c.hearer.farads)].map(|(at, farads)| Seat { at, farads, is_in: true });
        let play = |network: &Network| {
            let highest = (12.0 / s.traffic.edge).min(0.45 / every);
            let plays = [Play { buffer: &c.sender, starts_high: false, changes: changes.clone() }, Play::quiet(&c.hearer)];
            Meeting::fed(network, &seats, &c.feeds, every, STEPS, highest).unwrap().play(&plays).unwrap().remove(1)
        };
        let (own, lossy) = (play(&plain), play(&c.network));
        let [from, to] = c.at.map(|n| format!("n{n}"));
        let mut text = format!("a signal\n{}", plain.spice().unwrap());
        for (i, (at, amps)) in c.feeds.iter().enumerate() {
            let _ = writeln!(text, "Ifeed{i} 0 n{at} {amps:e}");
        }
        // The network holds their farads already.
        let (mut sender, mut hearer) = (c.sender.clone(), c.hearer.clone());
        (sender.farads, hearer.farads) = (0.0, 0.0);
        text += &sender.spice("tx", &from, false, &changes, LONG);
        text += &hearer.spice("rx", &to, false, &[], LONG);
        let _ = write!(
            text,
            ".options reltol=1e-4\n.tran {every:e} {LONG:e} 0 {:e}\n.control\nrun\nset wr_singlescale\nwrdata out.txt v({to})\nquit\n.endc\n.end\n",
            2.0 * every
        );
        std::fs::write(folder.join("net.cir"), &text).unwrap();
        let _ = std::fs::remove_file(folder.join("out.txt"));
        let said = Command::new("timeout").args(["100", "ngspice", "-b", "net.cir"]).current_dir(&folder).output().expect("ngspice");
        let Ok(out) = std::fs::read_to_string(folder.join("out.txt")) else {
            println!("{what}: ngspice finds no end: {}", String::from_utf8_lossy(&said.stderr).lines().last().unwrap_or("it took too long"));
            continue;
        };
        let rows: Vec<[f64; 2]> = out
            .lines()
            .filter_map(|l| {
                let mut all = l.split_whitespace().map(|w| w.parse().ok());
                Some([all.next()??, all.next()??])
            })
            .collect();
        let theirs = |t: f64| {
            let i = rows.partition_point(|r| r[0] <= t).clamp(1, rows.len() - 1);
            let (a, b) = (rows[i - 1], rows[i]);
            a[1] + (b[1] - a[1]) * (t - a[0]) / (b[0] - a[0])
        };
        let swing = own.iter().fold([f64::MAX, f64::MIN], |s, v| [s[0].min(*v), s[1].max(*v)]);
        let swing = swing[1] - swing[0];
        let far: Vec<f64> = own.iter().enumerate().map(|(i, v)| (v - theirs(i as f64 * every)).abs() / swing).collect();
        let most = far.iter().copied().fold(0.0, f64::max);
        let mean = (far.iter().map(|v| v * v).sum::<f64>() / far.len() as f64).sqrt();
        let loss = own.iter().zip(&lossy).map(|(a, b)| (a - b).abs() / swing).fold(0.0, f64::max);
        println!(
            "{what}: {:.2} % of {swing:.2} V at most, {:.3} % in the mean; the loss changes {:.1} %",
            100.0 * most, 100.0 * mean, 100.0 * loss
        );
    }
    let _ = std::fs::remove_dir_all(folder);
}
