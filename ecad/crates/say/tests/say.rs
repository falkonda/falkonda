use ecad_say::{By, Language, Measure, Name, Plural, Said, Say, Told, number, say};

fn german() -> Language {
    let (l, faults) = Language::read(
        "de",
        r"name: Deutsch
plural: one
decimal: ,

# The tools
Autoroute
~ Automatisch verlegen
+ entflechten, Leiterbahnen

Route @job
= Verlegen

Route
~ Weg

Track {net} is {gap} mm too close to {1}
~ {1} ist der Leiterbahn {net} um {gap} mm zu nah

{n} part|{n} parts
~ Ein Teil|{n} Teile

{parts} on {layers}
~ {parts} auf {layers}

Two\nlines
~ Zwei\nZeilen

\# starts oddly
~ Beginnt seltsam

Curly {{x}} || line
~ Geschweift {{x}} || Strich

Not yet
?
",
    );
    assert_eq!(faults, []);
    l
}

#[test]
fn a_text_shows_in_the_language() {
    let de = german();
    let en = Language::english();
    let s = say!("Autoroute");
    assert_eq!((&*s.shown(&de), &*s.shown(&en), s.english()), ("Automatisch verlegen", "Autoroute", "Autoroute"));
    assert_eq!(say!("Route", as "job").shown(&de), "Verlegen");
    assert_eq!(say!("Route").shown(&de), "Weg");
    assert_eq!(say!("Route", as "unknown").shown(&de), "Weg");
    assert_eq!(say!("Not yet").shown(&de), "Not yet");
    assert_eq!(say!("Two\nlines").shown(&de), "Zwei\nZeilen");
    assert_eq!(say!("# starts oddly").shown(&de), "Beginnt seltsam");
    let s = say!("Curly {{x}} || line");
    assert_eq!((s.english(), &*s.shown(&de)), ("Curly {x} | line", "Geschweift {x} | Strich"));
    assert_eq!(de.usual("Autoroute"), ["entflechten", "Leiterbahnen"]);
}

#[test]
fn names_stay_and_numbers_follow() {
    let de = german();
    let (net, gap, part) = ("USB_1.5", 0.254, String::from("U1.2"));
    let s = say!("Track {net} is {gap:.2} mm too close to {}", part);
    assert_eq!(s, "Track USB_1.5 is 0.25 mm too close to U1.2");
    assert_eq!(s.shown(&de), "U1.2 ist der Leiterbahn USB_1.5 um 0,25 mm zu nah");
    assert_eq!(Said::measure("1.6 mm, 3 of them.").shown(&de), "1,6 mm, 3 of them.");
    assert_eq!(Measure("0.2").shown(&de), "0,2");
    assert_eq!(Name("Autoroute 1.5").shown(&de), "Autoroute 1.5");
    assert_eq!("Autoroute".shown(&de), "Autoroute");
    assert!("Autoroute".is_plain() && !Name("x").is_plain() && !s.is_plain());
}

#[test]
fn one_and_several() {
    let de = german();
    let parts = |n: usize| say!("{n} part|{n} parts");
    assert_eq!([parts(0), parts(1), parts(2)], ["0 parts", "1 part", "2 parts"]);
    assert_eq!(parts(1).shown(&de), "Ein Teil");
    assert_eq!(parts(5).shown(&de), "5 Teile");
    let both = say!("{parts} on {layers}", parts = parts(3), layers = Name("F.Cu"));
    assert_eq!((both.english(), &*both.shown(&de)), ("3 parts on F.Cu", "3 Teile auf F.Cu"));
    let all = Said::join([parts(1), Said::default(), parts(2)], " · ");
    assert_eq!((all.english(), &*all.shown(&de)), ("1 part · 2 parts", "Ein Teil · 2 Teile"));
    // the same form for all in Chinese
    let (zh, faults) = Language::read("zh-Hans", "name: 简体中文\nplural: same\n{n} part|{n} parts\n~ {n} 个元件\n");
    assert_eq!(faults, []);
    assert_eq!(parts(1).shown(&zh), "1 个元件");
    let forms = |p: Plural, all: &[i64]| all.iter().map(|n| p.form(*n)).collect::<Vec<_>>();
    assert_eq!(forms(Plural::Russian, &[1, 2, 5, 11, 12, 21, 22, 111]), [0, 1, 2, 2, 2, 0, 1, 2]);
    assert_eq!(forms(Plural::Polish, &[1, 2, 5, 12, 21, 22]), [0, 1, 2, 2, 2, 1]);
    assert_eq!(forms(Plural::Czech, &[1, 2, 5, 22]), [0, 1, 2, 2]);
    assert_eq!(forms(Plural::ZeroOne, &[0, 1, 2]), [0, 0, 1]);
    assert_eq!(forms(Plural::Arabic, &[0, 1, 2, 3, 10, 11, 99, 100, 102, 103]), [0, 1, 2, 3, 3, 4, 4, 5, 5, 3]);
}

/// A translation with a mistake is told and never drawn.
#[test]
fn a_wrong_translation_is_told_and_shown_in_english() {
    for (file, told) in [
        ("Track {net}\n~ Leiterbahn {nets}\n", "{nets} is not in the English text"),
        ("Track {net}\n~ Leiterbahn\n", "{net} of \"Track {net}\" is missing"),
        ("Track {net}\n~ Leiterbahn {net\n", "not closed"),
        ("{n} part|{n} parts\n~ {n} Teile\n", "needs 2 forms"),
        ("Track {net}\n~\n", "is missing"),
        ("Track\n~\n", "is empty"),
        ("~ Leiterbahn\n", "belongs to no English text"),
        ("plural: many\n", "no such rule"),
    ] {
        let (l, faults) = Language::read("de", file);
        assert!(faults.len() == 1 && faults[0].what.contains(told), "{file}: {faults:?}");
        let net = "GND";
        assert_eq!(say!("Track {net}").shown(&l), "Track GND");
    }
}

#[test]
fn the_newest_file_wins_and_the_trial_marks_all() {
    let mut de = german();
    assert_eq!((de.size(), de.is_by_machine()), ((9, 1), true));
    assert_eq!(de.add("Autoroute\n= Autorouter\n"), []);
    assert_eq!(say!("Autoroute").shown(&de), "Autorouter");
    assert_eq!(de.entry("Autoroute", "").unwrap().by, By::Person);
    let (n, trial) = (2, Language::trial());
    assert_eq!(say!("{n} part|{n} parts").shown(&trial), "⟦2 paarts⟧");
    assert_eq!(say!("Make").shown(&trial), "⟦Maakee⟧");
    assert_eq!("Make".shown(&trial), "Make");
}

#[test]
fn numbers_are_typed_both_ways() {
    assert_eq!([number("0,25"), number(" 0.25 "), number("1,000.5"), number("a"), number("-1,5")], [Some(0.25), Some(0.25), None, None, Some(-1.5)]);
}

#[test]
fn a_said_can_stand_in_a_table() {
    const TABLE: [Said; 2] = [say!("One"), say!(r#"A "quoted" one"#)];
    assert_eq!(TABLE[1], "A \"quoted\" one");
}

#[test]
fn a_text_becomes_a_sentence_in_every_language() {
    let said = say!("there is no {net}", net = Name("USB_D+")).sentence();
    assert_eq!(said.english(), "There is no USB_D+.");
    assert_eq!(say!("Done.").sentence().english(), "Done.");
    let zh = Language::read("zh-Hans", "name: 中文\n\nthere is no {net}\n= 没有{net}网络\n").0;
    assert_eq!(said.shown(&zh), "没有USB_D+网络。");
}

#[test]
fn keys_lists_and_the_room_around_a_text_fit_the_language() {
    let (de, faults) = Language::read("de", "name: Deutsch\nplural: one\nsmall: and = und, Ctrl = Strg, Shift = Umschalt, Del = Entf, Page Up = Bild auf\n\n{k} draws it\n~ {k} zeichnet es\n\nand {n} more\n~ und {n} weitere\n");
    assert_eq!(faults, []);
    let k = "Ctrl Shift F8";
    assert_eq!(say!("{k} draws it").shown(&de), "Strg Umschalt F8 zeichnet es");
    assert_eq!(k.shown(&de), "Strg Umschalt F8");
    assert_eq!("Shift Page Up".shown(&de), "Umschalt Bild auf");
    assert_eq!("Del".shown(&de), "Entf");
    assert_eq!("Shift register".shown(&de), "Shift register");
    assert_eq!(Said::names(["R1", "Del"], " and ").shown(&de), "R1 und Del");
    let n = 3;
    assert_eq!(say!(" and {n} more").shown(&de), " und 3 weitere");
    let (zh, _) = Language::read("zh", "small: and = 和\n\nOpen\n~ 打开\n");
    assert_eq!(Said::names(["R1", "R2"], " and ").shown(&zh), "R1 和 R2");
}

#[derive(Debug)]
struct Stopped;

impl std::fmt::Display for Stopped {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Not yet there")
    }
}

impl std::error::Error for Stopped {}

/// The code that made the error holds its text in a `word!`.
#[test]
fn errors_are_shown_in_the_language() {
    let (de, _) = Language::read("de", "name: Deutsch\nplural: one\ndecimal: ,\n\nIt failed: {e}\n~ Es ging nicht: {e}\n\nNot yet there\n~ Noch nicht da\n");
    let e = Stopped;

    assert_eq!(say!("It failed: {e}").shown(&de), "Es ging nicht: Noch nicht da");
    let e = std::io::Error::other(Told(say!("It failed: {e}")));
    assert_eq!((e.to_string().as_str(), &*Said::of(&e).shown(&de)), ("It failed: Not yet there", "Es ging nicht: Noch nicht da"));
    assert_eq!(Said::of(&std::io::Error::other("Not yet there")).shown(&de), "Noch nicht da");
    assert_eq!(say!("It failed: {e}", e = "Not yet there").shown(&de), "Es ging nicht: Not yet there");
}

/// The sense of a text is for who translates, never a text by itself.
#[cfg(feature = "tool")]
#[test]
fn a_sense_is_not_a_forgotten_text() {
    let q = ecad_say::source::look(r#"fn a() { b(say!("flat", as "a surface that does not bend")); c(say!("{} of {}", f("Left alone"), 2)); }"#).unwrap();
    assert_eq!(q.told[0].sense, "a surface that does not bend");
    assert_eq!(q.forgotten.iter().map(|b| &b.text[..]).collect::<Vec<_>>(), ["Left alone"]);
}

#[test]
fn chinese_and_japanese_have_their_own_signs() {
    let zh = Language::read("zh-Hans", "name: 中文\nplural: same\ndecimal: .\nsmall: and = 和\n\nToo close\n~ 太近\n\nNo ground\n~ 没有接地\n\nAt {net}\n~ 位于 {net}\n").0;
    let ja = Language::read("ja", "name: 日本語\nplural: same\ndecimal: .\n\nToo close\n~ 近すぎます\n\nNo ground\n~ グランドなし\n").0;
    let two = |between: &str| Said::join([say!("Too close"), say!("No ground")], between);
    assert_eq!((&*two(". ").shown(&zh), &*two(". ").shown(&ja)), ("太近。没有接地", "近すぎます。グランドなし"));
    assert_eq!((&*two(", ").shown(&zh), &*two(", ").shown(&ja)), ("太近，没有接地", "近すぎます、グランドなし"));
    assert_eq!(Said::names(["R1", "R2"], ", ").shown(&zh), "R1, R2");
    assert_eq!(Said::names(["R1", "R2"], " and ").shown(&zh), "R1 和 R2");
    assert_eq!(two(" and ").shown(&zh), "太近和没有接地");
    let net = "GND";
    assert_eq!(say!("At {net}").sentence().shown(&zh), "位于 GND。");
}
