//! Usage numbers, only for those who switch them on. They are counted on this computer, and for
//! each day on which the program was used one short message goes out on a later day. It holds no
//! design, no name of a file or a person, and no number that stands for a computer. As long as
//! nobody has switched it on, nothing is written down either.

mod book;
mod post;

pub use book::{Book, Day};

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

/// Where the messages go. Empty as long as there is no such place: then nobody is asked, and
/// nothing is counted.
pub const ADDRESS: &str = "";
/// To try it with a server of one's own.
const ELSEWHERE: &str = "FALKONDA_COUNT_TO";

/// Clicks that follow each other are written down together.
const TOGETHER: Duration = Duration::from_secs(3);
/// A program that stays open for days looks so often whether a day is over.
const LOOKS: Duration = Duration::from_secs(3600);

/// What the program is and runs on, the same on all days.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct About {
    pub version: String,
    pub system: String,
}

enum Event {
    Tool(&'static str),
    Fault,
    Graphics(String),
    Start(Duration),
}

struct Counter {
    counts: Counts,
    sender: Mutex<Sender<Event>>,
    began: Instant,
}

/// What the page with the switch needs.
#[derive(Clone, Debug)]
pub struct Counts {
    book: Book,
    about: About,
}

impl Counts {
    pub fn new(folder: PathBuf, about: About) -> Counts {
        Counts { book: Book::new(folder), about: About { system: plain(&about.system), ..about } }
    }

    pub fn is_on(&self) -> bool {
        self.book.is_on()
    }

    /// Switching it off also deletes what was counted and not sent yet.
    pub fn switch(&self, on: bool) -> std::io::Result<()> {
        self.book.switch(on)
    }

    /// The message about today as it stands now, word for word. Before it is switched on, it is
    /// one with nothing counted yet.
    pub fn message(&self) -> String {
        let mut day = self.book.today();
        day.about(&self.about);
        day.message()
    }
}

static COUNTER: OnceLock<Counter> = OnceLock::new();

/// Where the messages go, if there is such a place.
fn address() -> Option<String> {
    let own = std::env::var(ELSEWHERE).ok().filter(|a| a.starts_with("http"));
    own.or_else(|| Some(ADDRESS.to_owned())).filter(|a| !a.is_empty())
}

/// Called once by the window, as early as it can. Without it, as in tests and commands, nothing is
/// ever counted. Gives nothing if there is nothing to switch on.
pub fn begin(folder: PathBuf, about: About) -> Option<Counts> {
    let address = address()?;
    let (sender, receiver) = channel();
    let counts = Counts::new(folder, about);
    let counter = Counter { counts: counts.clone(), sender: Mutex::new(sender), began: Instant::now() };
    if COUNTER.set(counter).is_ok() {
        // Without the thread nothing is counted, which is no reason to bother anyone.
        let keep = move || keep(&receiver, &address);
        let _ = std::thread::Builder::new().name("count".to_owned()).spawn(keep);
    }
    Some(counts)
}

/// A tool was used. Only names that stand in the program can be given here, never a text of the
/// person.
pub fn tool(name: &'static str) {
    send(Event::Tool(name.trim_end_matches('…')));
}

/// Something went wrong in the program.
pub fn fault() {
    send(Event::Fault);
}

/// The name of the card that draws the window.
pub fn graphics(name: &str) {
    send(Event::Graphics(plain(name)));
}

/// The first picture is on the screen.
pub fn shown() {
    if let Some(counter) = COUNTER.get() {
        send(Event::Start(counter.began.elapsed()));
    }
}

/// Names of cards and systems come from others. The server takes only such letters.
fn plain(name: &str) -> String {
    let fits = |c: &char| (' '..='~').contains(c) && !"<>\"\\{}".contains(*c);
    name.chars().filter(fits).take(80).collect::<String>().trim().to_owned()
}

fn send(event: Event) {
    if let Some(counter) = COUNTER.get() {
        let sender = counter.sender.lock().unwrap_or_else(PoisonError::into_inner);
        let _ = sender.send(event);
    }
}

fn keep(receiver: &Receiver<Event>, address: &str) {
    let Some(counter) = COUNTER.get() else { return };
    let mut looked: Option<Instant> = None;
    // The card and the time of the start come before the person may have switched it on.
    let (mut graphics, mut start) = (None, None);
    loop {
        if looked.is_none_or(|l| l.elapsed() >= LOOKS) {
            looked = Some(Instant::now());
            post::send_due(&counter.counts.book, address);
        }
        let mut next = match receiver.recv_timeout(LOOKS) {
            Ok(event) => Some(event),
            Err(RecvTimeoutError::Timeout) => continue,
            Err(RecvTimeoutError::Disconnected) => return,
        };
        let (mut tools, mut faults) = (BTreeMap::new(), 0);
        let until = Instant::now() + TOGETHER;
        while let Some(event) = next {
            match event {
                Event::Tool(name) => *tools.entry(name).or_insert(0) += 1,
                Event::Fault => faults += 1,
                Event::Graphics(name) => graphics = Some(name),
                Event::Start(took) => start = Some(took),
            }
            next = receiver.recv_timeout(until.saturating_duration_since(Instant::now())).ok();
        }
        // A full disk costs these numbers, and nothing else.
        let _ = counter.counts.book.add(|day| {
            day.about(&counter.counts.about);
            day.graphics = graphics.clone().or_else(|| day.graphics.take());
            if let Some(took) = start.take() {
                day.start = Some((took.as_secs_f64() * 10.0).round() / 10.0);
            }
            day.faults += faults;
            for (name, times) in tools {
                *day.tools.entry(name.to_owned()).or_insert(0) += times;
            }
        });
    }
}
