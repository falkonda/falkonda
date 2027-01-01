//! Every number that a report tells, one in a line with its name in front, to compare two versions of the
//! simulation: `cargo run --release -p ecad-bench --example numbers -- BOARD`

use ecad_bench::{Report, Settings};
use ecad_board::Board;

fn main() -> Result<(), String> {
    let file = std::env::args().nth(1).ok_or("which board?")?;
    let board = Board::open(file.as_ref()).map_err(|e| e.to_string())?;
    let names: Vec<String> = board.footprints.iter().map(|f| f.reference().to_owned()).collect();
    let nets = board.nets.clone();
    let net = |n: ecad_board::NetId| &nets[n.0 as usize];
    let part = |p: u32| names.get(p as usize).cloned().unwrap_or_default();
    let r = Report::of(board, None, &Settings::default())?;
    let say = |what: String, value: f64| println!("{what}\t{value:.6e}");
    for a in &r.rails {
        say(format!("rail {} volts", net(a.net)), a.volts);
        say(format!("rail {} amps", net(a.net)), a.amps);
        say(format!("rail {} most", net(a.net)), a.most);
        a.lost.iter().for_each(|l| say(format!("rail {} lost at {}", net(a.net), part(l.1)), l.0));
    }
    for h in &r.hot {
        say(format!("hot {} normal", part(h.part)), h.normal);
        say(format!("hot {} most", part(h.part)), h.most);
        say(format!("hot {} celsius", part(h.part)), h.celsius);
    }
    say("watts".to_owned(), r.watts);
    r.strains.iter().for_each(|s| say(format!("strain {} {:?}", part(s.part), s.what), s.is));
    for s in &r.spreads.nets {
        say(format!("spread {} volts", net(s.net)), s.volts);
        say(format!("spread {} likely", net(s.net)), s.likely);
        say(format!("spread {} worst", net(s.net)), s.worst);
    }
    for l in &r.lost {
        say(format!("lost {} most", net(l.net)), l.most);
        say(format!("lost {} watts", net(l.net)), l.watts);
        say(format!("lost {} apart {:?} mostly {:?}", net(l.net), l.apart.len(), l.mostly), 0.0);
    }
    if let Some(s) = &r.story {
        for c in &s.courses {
            say(format!("story {} up", net(c.net)), c.up.unwrap_or(-1.0));
            say(format!("story {} peak", net(c.net)), c.peak);
            say(format!("story {} dip", net(c.net)), c.dip);
        }
        s.plugged.iter().for_each(|p| say(format!("plugged {}", net(p.net)), p.peak));
    }
    for h in &r.noise.supplies {
        for q in &h.chips {
            say(format!("noise {} {} hertz", net(h.net), part(q.part)), q.worst.0);
            say(format!("noise {} {} ohms", net(h.net), part(q.part)), q.worst.1);
        }
        h.ripples.iter().for_each(|p| say(format!("ripple {} {}", net(h.net), part(p.part)), p.volts));
    }
    r.lives.iter().for_each(|l| println!("life {l:?}"));
    r.notes.iter().for_each(|n| println!("note {}", n.text.english()));
    Ok(())
}
