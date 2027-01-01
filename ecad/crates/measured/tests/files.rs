//! Files of many makers. Their heads are taken from what the makers print in their manuals and from files that people
//! show, and the same signal is in all of them, so each has to give the same curve.

use ecad_measured::{Curve, Measured, Settings, Unit, read};
use std::fmt::Write as _;
use std::path::Path;

const STEP: f64 = 2e-6;
const COUNT: usize = 500;
const BEGIN: f64 = -2e-4;


fn wave(i: usize) -> f64 {
    let t = i as f64 * STEP;
    ((1.65 + 1.6 * (std::f64::consts::TAU * 5e3 * t).sin() * (-t / 4e-4).exp()) * 1e3).round() / 1e3
}

fn time(i: usize) -> f64 {
    BEGIN + STEP * i as f64
}

fn rows(head: &str, row: impl Fn(usize) -> String) -> String {
    (0..COUNT).fold(head.to_owned(), |mut all, i| { let _ = write!(all, "{}\r\n", row(i)); all })
}

fn opened(data: &[u8], name: &str) -> Result<Measured, ecad_say::Said> {
    read(data, Path::new(name), &|_| Vec::new(), &Settings::default())
}

fn makers() -> Vec<(&'static str, &'static str, String)> {
    let t = |i: usize| format!("{:.7E}", time(i));
    let plain = |i: usize| format!("{},{}", t(i), wave(i));
    let comma = |text: String| text.replace('.', ",");
    // Beside the numbers, as older ones write it.
    let beside = |facts: &[&str], between: &str, i: usize| format!("{}{between}{},{}", facts.get(i).copied().unwrap_or(","), t(i), wave(i));
    vec![
        ("Rigol", "a.csv", rows("X,CH1,Start,Increment,\r\nSequence,Volt,-2.000000e-04,2.000000e-06\r\n", |i| format!("{i},{:.2e},", wave(i)))),
        ("Rigol", "b.csv", rows("X,CH1,\r\nSecond,Volt,\r\n", |i| format!("{},{:e},", t(i), wave(i)))),
        ("Rigol", "c.csv", rows("Time(s),CH1V\r\n", plain)),
        ("Rigol", "d.csv", rows("CH1V,t0 =-2.000000e-04, tInc = 2.000000e-06,\r\n", |i| format!("{:.6},,", wave(i)))),
        ("Siglent", "e.csv", rows("Record Length,Analog:500\r\nSample Interval,Analog:0.000002\r\nVertical Units,CH1:V\r\nVertical Scale,CH1:0.50\r\nVertical Offset,CH1:-1.50\r\nHorizontal Units,s\r\nHorizontal Scale,0.0001\r\nModel Number,SDS1104X-E\r\nSerial Number,SDSMMXXXXXXXXX\r\nSoftware Version,8.2.6.1.37R2\r\nSource,CH1\r\nSecond,Volt\r\n", plain)),
        ("Siglent", "f.csv", rows("Record Length,500,,Source,CH1\r\nSample Interval,CH1:0.0000020000,,Second,Volt\r\n", |i| {
            beside(&["Vertical Units,CH1:V", "Vertical Scale,CH1:0.50", "Vertical Offset,CH1:0.00", "Horizontal Units,s", "Horizontal Scale,0.0001", "Model Number,SDS1102CM"], ",,", i)
        })),
        ("Tektronix", "F0001CH1.CSV", rows("", |i| {
            beside(&["Record Length,5.000000e+02", "Sample Interval,2.000000e-06", "Trigger Point,1.000000e+02", ",", ",", ",", "Source,CH1", "Vertical Units,V", "Vertical Scale,5.000000e-01",
                "Vertical Offset,0.000000e+00", "Horizontal Units,s", "Horizontal Scale,1.000000e-04", "Pt Fmt,Y", "Yzero,0.000000e+00", "Probe Atten,1.000000e+00", "Model Number,TDS2024B", "Serial Number,C000000", "Firmware Version,FV:v22.11"], ",,", i)
        })),
        ("Tektronix", "tek0000.csv", rows("Model,MDO3024\r\nFirmware Version,1.26\r\n\r\nWaveform Type,ANALOG\r\nPoint Format,Y\r\nHorizontal Units,s\r\nHorizontal Scale,0.0001\r\nHorizontal Delay,0\r\nSample Interval,2e-06\r\nRecord Length,500\r\nGating,0.0% to 100.0%\r\nProbe Attenuation,1\r\nVertical Units,V\r\nVertical Offset,0\r\nVertical Scale,0.5\r\nVertical Position,0\r\n,\r\n,\r\n,\r\nLabel,\r\nTIME,CH1\r\n", plain)),
        ("Keysight", "scope_0.csv", rows("x-axis,1\r\nsecond,Volt\r\n", |i| format!("{:+.5E},{:+.4E}", time(i), wave(i)))),
        ("Keysight", "infiniium.csv", rows("Revision:,0\r\nType:,Raw Data\r\nStart:,0\r\nPoints:,500\r\nCount:,1\r\nXDispRange:,1.0E-03\r\nXInc:,2.0E-06\r\nXOrg:,-2.0E-04\r\nXUnits:,Second\r\nYUnits:,Volt\r\nFrame:,INFINIIUM\r\nData:\r\n", |i| wave(i).to_string())),
        ("Rohde & Schwarz", "rtb.csv", rows("in s,CH1 in V\r\n", |i| format!("{:.4E},{:.3E}", time(i), wave(i)))),
        ("LeCroy", "C1Trace00000.csv", rows("LECROYWR64Xi,12345,Waveform\r\nSegments,1,SegmentSize,500\r\nSegment,TrigTime,TimeSinceSegment1\r\n#1,31-Dec-2026 12:00:00,0\r\nTime,Ampl\r\n", plain)),
        ("PicoScope", "pico.csv", rows("Time,Channel A\r\n(us),(mV)\r\n\r\n", |i| format!("{:.5},{:.4}", time(i) * 1e6, wave(i) * 1e3))),
        ("PicoScope", "pico-de.csv", rows("Time;Channel A\r\n(ms);(V)\r\n\r\n", |i| comma(format!("{:.8};{:.4}", time(i) * 1e3, wave(i))))),
        ("Digilent WaveForms", "waveforms.csv", rows("#Digilent WaveForms Oscilloscope Acquisition\r\n#Device Name: Discovery2\r\n#Serial Number: SN:210321000000\r\n#Date Time: 2020-04-17 17:38:35.342\r\n#Sample rate: 500000Hz\r\n#Samples: 500\r\n#Trigger: Source: Channel 1 Type: Edge Condition: Rising Level: 5 V Hyst.: Auto HoldOff: 0 s\r\n#Channel 1: Range: 2 V/div Offset: -8 V Attenuation: 1 X\r\n\r\nTime (s),Channel 1 (V)\r\n", plain)),
        ("Saleae", "analog.csv", rows("Trigger [s],Time [s],Channel 0\r\n", |i| format!("{:.12},{:.12},{:.6}", time(i), time(i) + 2e-4, wave(i)))),
        ("Hantek", "hantek.csv", rows("#CHANNEL:CH1\r\n#CLOCK=2.00uS\r\n#SIZE=500\r\n#UNITS:V\r\n", |i| wave(i).to_string())),
        ("sigrok", "sigrok.csv", rows("; CSV generated by libsigrok 0.5.2\r\n; from Demo driver on Thu Dec 31 21:40:22 2026\r\n; Channels (1/1): A0\r\n; Samplerate: 500 kHz\r\nV DC\r\n", |i| wave(i).to_string())),
        ("a table", "table.txt", rows("time\tV(out)\r\n", |i| format!("{:e}\t{:e}", time(i), wave(i)))),
        ("a table", "bare.csv", rows("", plain)),
    ]
}

#[test]
fn all_makers_give_the_same_curve() {
    for (maker, name, text) in makers() {
        let m = opened(text.as_bytes(), name).unwrap_or_else(|e| panic!("{maker} {name}: {}", e.english()));
        assert_eq!((m.from.english(), m.channels.len(), m.remarks.len()), (maker, 1, 0), "{name}: {:?}", m.remarks);
        let c = &m.channels[0];
        assert_eq!((c.unit, c.curve.len()), (Unit::Volts, COUNT), "{maker} {name}");
        let zero = if ["hantek.csv", "sigrok.csv"].contains(&name) { BEGIN } else { 0.0 };
        for i in 0..COUNT {
            assert!((c.curve.time(i) + zero - time(i)).abs() < 0.03 * STEP, "{maker} {name}: {i} at {} instead of {}", c.curve.time(i), time(i));
            assert!((f64::from(c.curve.values[i]) - wave(i)).abs() < 6e-3, "{maker} {name}: {i}");
        }
        // The same as text of Windows with two bytes for each letter.
        let wide: Vec<u8> = [0xff, 0xfe].into_iter().chain(text.encode_utf16().flat_map(u16::to_le_bytes)).collect();
        assert_eq!(opened(&wide, name).unwrap().channels[0].curve, c.curve);
    }
}

#[test]
fn channels_have_their_names() {
    let of = |text: &str| opened(text.as_bytes(), "x.csv").unwrap().channels.iter().map(|c| c.name.clone()).collect::<Vec<_>>();
    assert_eq!(of("in s,CH1 in V,CH3 in mV\n0,1,2\n1e-3,2,3\n2e-3,2,3\n"), ["CH1", "CH3"]);
    assert_eq!(of("Time [s],SCL,SDA\n0,1,1\n0.1,0,1\n0.25,1,0\n0.3,0,0\n"), ["SCL", "SDA"]);
    let tek = "Record Length,4,,0,1.5,,Record Length,4,,0,2.5,\nSource,CH1,,1,1.5,,Source,CH2,,1,2.5,\n,,,2,1.5,,,,,2,2.5,\n,,,3,1.5,,,,,3,2.5,\n";
    assert_eq!(of(tek), ["CH1", "CH2"]);
}

/// A logic analyser writes a line only when something changes.
#[test]
fn logic_holds_until_the_next_change() {
    let m = opened(b"Time [s],Channel 0,Channel 1\n0.000000000,0,1\n0.125000000,1,1\n0.5,0,X\n0.75,0,0\n", "digital.csv").unwrap();
    assert_eq!(m.channels[0].unit, Unit::Logic);
    let at = |c: usize, t: f64| m.channels[c].curve.at(t);
    assert_eq!([at(0, 0.1), at(0, 0.13), at(0, 0.49), at(0, 0.6), at(1, 0.6), at(1, 0.76)], [0.0, 1.0, 1.0, 0.0, 1.0, 0.0]);
}

#[test]
fn what_was_out_of_range_is_told() {
    let m = opened("Time,Channel A\n(ms),(V)\n\n0,1\n1,∞\n2,∞\n3,-∞\n4,-1\n".as_bytes(), "p.csv").unwrap();
    assert_eq!(m.channels[0].curve.values, [1.0, 1.0, 1.0, -1.0, -1.0]);
    assert!(m.remarks[0].contains("beyond the range"), "{:?}", m.remarks);
}

/// Times with too few digits stand still for several samples.
#[test]
fn times_with_too_few_digits_are_spread_evenly() {
    let text = rows("in s,CH1 in V\r\n", |i| format!("{:.2E},{}", 1e-3 * (1.0 + i as f64 / 1000.0), wave(i)));
    let c = opened(text.as_bytes(), "x.csv").unwrap().channels.remove(0).curve;
    assert!((c.time(250) - 1.25e-3).abs() < 1.2e-5 && c.time(250) > c.time(249), "{}", c.time(250));
}

#[test]
fn a_dump_of_changes_is_read() {
    let text = "$date today $end\n$timescale 10 us $end\n$scope module top $end\n$var wire 1 ! SCL $end\n$var wire 4 \" D [3:0] $end\n$var real 64 # A0 $end\n$upscope $end\n$enddefinitions $end\n\
        #0 $dumpvars 1! b0 \" r1.5 # $end\n#10 0! b1010 \"\n#20 1! bx1 \" r-2 #\n#30\n";
    let m = opened(text.as_bytes(), "x.vcd").unwrap();
    let names: Vec<&str> = m.channels.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["SCL", "D[3]", "D[2]", "D[1]", "D[0]", "A0"]);
    let at = |c: usize, t: f64| m.channels[c].curve.at(t);
    assert_eq!([at(0, 5e-5), at(0, 1.5e-4), at(0, 2.9e-4)], [1.0, 0.0, 1.0]);
    assert_eq!([at(1, 1.5e-4), at(2, 1.5e-4), at(3, 1.5e-4), at(4, 1.5e-4), at(4, 2.5e-4)], [1.0, 0.0, 1.0, 0.0, 1.0]);
    assert_eq!((at(5, 1e-4), at(5, 2.5e-4), m.channels[5].unit), (1.5, -2.0, Unit::Volts));
    assert!((m.span().1 - 3e-4).abs() < 1e-12);
}

/// A sound with 16 bits and two sides.
fn sound() -> Vec<u8> {
    let mut out = b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0\x01\0\x02\0".to_vec();
    out.extend(48_000u32.to_le_bytes());
    out.extend(192_000u32.to_le_bytes());
    out.extend([4, 0, 16, 0]);
    out.extend(b"data");
    out.extend(400u32.to_le_bytes());
    (0..100i16).for_each(|i| { out.extend((i * 100).to_le_bytes()); out.extend((-16384i16).to_le_bytes()); });
    out
}

#[test]
fn sound_is_read() {
    let m = opened(&sound(), "x.wav").unwrap();
    assert_eq!((m.channels.len(), m.channels[0].curve.len(), m.channels[0].unit), (2, 100, Unit::Unknown));
    assert_eq!(m.channels[1].curve.values[3], -0.5);
    assert!((m.channels[0].curve.time(48) - 1e-3).abs() < 1e-9);
}

/// A session of sigrok with nine lines of logic and a voltage, in two pieces.
fn session() -> Vec<u8> {
    use std::io::{Cursor, Write};
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let mut put = |name: &str, data: &[u8]| {
        zip.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(data).unwrap();
    };
    put("version", b"2");
    put("metadata", b"[global]\nsigrok version=0.5.2\n\n[device 1]\ncapturefile=logic-1\ntotal probes=9\nsamplerate=100 kHz\ntotal analog=1\nprobe1=D0\nprobe9=CLK\nanalog10=A0\nunitsize=2\n");
    put("logic-1-1", &[1, 0, 0, 1]);
    put("logic-1-2", &[1, 1]);
    put("analog-1-10-1", &[1.5f32, -2.0].map(f32::to_le_bytes).concat());
    put("analog-1-10-2", &0.25f32.to_le_bytes());
    zip.finish().unwrap().into_inner()
}

#[test]
fn a_session_of_sigrok_is_read() {
    let m = opened(&session(), "x.sr").unwrap();
    let all: Vec<(&str, &[f32])> = m.channels.iter().map(|c| (c.name.as_str(), &c.curve.values[..])).collect();
    assert_eq!(all, [("D0", &[1.0, 0.0, 1.0][..]), ("CLK", &[0.0, 1.0, 1.0]), ("A0", &[1.5, -2.0, 0.25])]);
    assert!((m.channels[0].curve.time(2) - 2e-5).abs() < 1e-15);
}

/// Whatever is wrong with a file, it ends in a sentence and never in a crash.
#[test]
fn damaged_files_end_in_a_sentence() {
    let mut files: Vec<(String, Vec<u8>)> = makers().into_iter().map(|(_, n, t)| (n.to_owned(), t.into_bytes())).collect();
    files.push(("x.wav".into(), sound()));
    files.push(("x.sr".into(), session()));
    files.push(("x.vcd".into(), b"$timescale 1 ns $end $var wire 1 ! A $end $var wire 8 # B $end $enddefinitions $end #0 0! b1010 # #5 1! #9 0! b1 #\n".repeat(1)));
    let mut seed = 5u64;
    let mut dice = |most: usize| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (seed >> 33) as usize % most.max(1)
    };
    let (mut good, mut bad) = (0, 0);
    for (name, whole) in &files {
        for k in 0..60 {
            let mut data = whole.clone();
            match k % 5 {
                0 => data.truncate(dice(data.len())),
                1 => (0..1 + dice(20)).for_each(|_| { let i = dice(whole.len()); data[i] = dice(256) as u8; }),
                2 => { let i = dice(data.len()); let n = dice(data.len() - i); data.drain(i..i + n); }
                3 => { let i = dice(data.len()); let own: Vec<u8> = data[i..(i + dice(300)).min(whole.len())].to_vec(); let j = dice(data.len()); data.splice(j..j, own); }
                _ => (0..1 + dice(6)).for_each(|_| { let i = dice(data.len()); data.splice(i..i, *b"99999999999e99"); }),
            }
            match opened(&data, name) {
                Ok(m) => {
                    good += 1;
                    for c in &m.channels {
                        assert_eq!(c.curve.values.iter().filter(|v| v.is_nan()).count(), 0, "{name}");
                        let (a, b) = c.curve.span();
                        let _ = ecad_measured::shape::Shape::of(&c.curve, a, b);
                    }
                    let _ = ecad_measured::bus::find(&ecad_measured::beside::lines(&m));
                }
                Err(why) => {
                    bad += 1;
                    assert!(why.ends_with(".") && why.english().len() > 15, "{name}: {}", why.english());
                }
            }
        }
    }
    println!("{good} were still read, {bad} ended in a sentence");
    for (data, says) in [(&b""[..], "empty"), (b"\x89PNG\r\n\x1a\n\0\0\0", "no text"), (b"hello\nworld\nhow\nare you", "no columns"), (b"Frequency (Hz),Level (dB)\n1,2\n2,3\n3,4\n", "spectrum"),
        (b"A,B\n1.5,2\n2,1\n1,7\n5,1\n", "--sampled")] {
        assert!(opened(data, "x.csv").unwrap_err().contains(says), "{:?}", opened(data, "x.csv"));
    }
}

#[test]
fn pieces_of_time_have_the_mean_of_the_curve() {
    let c = Curve::of(vec![0.0, 1.0, 3.0], &[0.0, 2.0, 2.0]);
    assert_eq!(c.means(0.0, 1.0, 3), [1.0, 2.0, 2.0]);
    assert_eq!(c.means(-1.0, 1.0, 2), [0.0, 1.0]);
    assert_eq!(Curve { holds: true, ..c }.means(0.0, 1.0, 2), [0.0, 2.0]);
}
