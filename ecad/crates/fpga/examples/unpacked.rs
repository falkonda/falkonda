//! Compares how bitstreams are read with what `iceunpack` of Project IceStorm makes of them:
//! `unpacked ONE.bin ONE.asc …`

use ecad_fpga::ice40::bits::{Read, read};

fn main() {
    let all: Vec<String> = std::env::args().skip(1).collect();
    for pair in all.chunks_exact(2) {
        let bytes = std::fs::read(&pair[0]).expect("a bitstream");
        let text = std::fs::read_to_string(&pair[1]).expect("its text");
        let bits = match read(&bytes) {
            Read::Done(bits) => bits,
            other => panic!("{}: {other:?}", pair[0]),
        };
        let (mut same, mut wrong, mut words, mut bad_words) = (0, 0, 0, 0);
        let mut lines = text.lines().peekable();
        while let Some(line) = lines.next() {
            let parts: Vec<&str> = line.split_whitespace().collect();
            let Some(head) = parts.first().filter(|p| p.starts_with('.')) else { continue };
            let at: Vec<usize> = parts[1..].iter().filter_map(|p| p.parse().ok()).collect();
            if head.ends_with("_tile") {
                let mut row = 0;
                while let Some(own) = lines.next_if(|l| !l.starts_with('.')) {
                    for (column, c) in own.trim().chars().enumerate() {
                        if bits.of_tile(at[0], at[1], row * 64 + column as u16) == (c == '1') {
                            same += 1;
                        } else {
                            wrong += 1;
                            if wrong < 5 {
                                println!("  {head} {at:?} bit {row}.{column} is {c}");
                            }
                        }
                    }
                    row += u16::from(!own.trim().is_empty());
                }
            } else if *head == ".ram_data" {
                let own = bits.memory(at[0], at[1]);
                let mut row = 0;
                while let Some(line) = lines.next_if(|l| !l.starts_with('.')) {
                    if line.trim().is_empty() {
                        continue;
                    }
                    for k in 0..4 {
                        let want = u64::from_str_radix(&line[k * 16..k * 16 + 16], 16).expect("hex");
                        words += 1;
                        bad_words += usize::from(own[row * 4 + 3 - k] != want);
                    }
                    row += 1;
                }
            } else if *head == ".extra_bit" && !bits.single(at[0], at[1], at[2]) {
                println!("  extra bit {at:?} isn't set");
                wrong += 1;
            }
        }
        println!("{}: {:?}, {same} bits the same, {wrong} wrong, {words} words of memories, {bad_words} wrong", pair[0], bits.die);
    }
}
