//! Everybody can use the window. A window describes what it shows as plain [`Thing`]s, each with what it is, its
//! name and its state; with the feature `window` they go to the screen readers of Windows, Linux and the Mac through
//! AccessKit, and what people do there comes back as [`Ask`]. [`colour`] says how well two colours can be told
//! apart, also by somebody who is colour blind.

pub mod colour;
#[cfg(feature = "tree")]
pub mod tree;
#[cfg(feature = "window")]
pub mod window;

/// What something is. It decides how a screen reader speaks of it and which keys it offers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Is {
    /// Holds others together and has no meaning of its own. Without a name it is passed over.
    #[default]
    Group,
    /// A large part of the window with a name. Screen readers jump from one to the next.
    Region,
    /// Words that can be read.
    Words,
    /// Words above others.
    Heading,
    Button,
    Link,
    /// On or off.
    Switch,
    /// On or off, in a list.
    Tick,
    /// One of a few, of which exactly one holds.
    Choice,
    /// Opens a list to choose from. What is chosen is its value.
    Chooser,
    Tab,
    Tabs,
    List,
    Item,
    Menu,
    Entry,
    /// Something to type into.
    Field,
    /// The same, for finding things.
    Search,
    /// Many lines to type into.
    Lines,
    /// A number that goes up and down.
    Number,
    Picture,
    /// The large picture that one works in.
    Stage,
    Bar,
    /// Covers the window until it is answered.
    Dialog,
    /// What was just said, such as "Saved".
    Said,
    Progress,
}

/// A number with its ends.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Number {
    pub now: f64,
    pub least: f64,
    pub most: f64,
    pub step: f64,
}

/// What stands in a field that is being typed into, in one line. The places are bytes of `text`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Typed {
    pub text: String,
    pub caret: usize,
    /// The other end of what is picked; the caret itself if nothing is.
    pub other: usize,
    /// Each letter as one sees it: how many bytes, where it begins and how wide it is. May be empty.
    pub letters: Vec<Letter>,
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Letter {
    pub bytes: u8,
    pub at: f32,
    pub wide: f32,
}

/// What can be done with something, besides going there.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Can {
    /// The keyboard can stand on it.
    pub focus: bool,
    pub press: bool,
    /// It has a menu of its own.
    pub menu: bool,
    /// Another text or number can be put in.
    pub write: bool,
}

/// How soon a screen reader speaks of something new without being asked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Loud {
    /// When it has finished what it is saying.
    Soon,
    Now,
}

/// One thing on the screen.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Thing {
    /// Stays the same for as long as it is the same thing. Nothing else has it.
    pub id: u64,
    pub is: Is,
    pub name: String,
    pub value: String,
    /// What else there is to say, such as the words of its hint.
    pub more: String,
    /// The key that does the same.
    pub key: String,
    pub on: Option<bool>,
    /// A list hangs from it: whether it is open.
    pub open: Option<bool>,
    pub off: bool,
    /// What stands there can not be used.
    pub wrong: bool,
    /// Left, top, width and height, in the same measure as the window.
    pub place: [f32; 4],
    pub can: Can,
    pub number: Option<Number>,
    pub typed: Option<Typed>,
    pub loud: Option<Loud>,
    pub kids: Vec<Thing>,
}

/// What somebody asks for through a screen reader, a braille line or their voice.
#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    Press(u64),
    Focus(u64),
    Menu(u64),
    /// Brings it into view.
    Show(u64),
    Write(u64, String),
    /// Writes at the caret, in place of what is picked.
    Insert(u64, String),
    Set(u64, f64),
    More(u64),
    Less(u64),
    /// Puts the caret there: this end of what is picked, and the other one, in letters.
    Caret(u64, usize, usize),
}

impl Thing {
    pub fn new(id: u64, is: Is, name: impl Into<String>) -> Self {
        Self { id, is, name: name.into(), ..Self::default() }
    }

    /// Looks at it and at everything inside of it, from the top down.
    pub fn each<'a>(&'a self, look: &mut dyn FnMut(&'a Thing)) {
        look(self);
        for kid in &self.kids {
            kid.each(look);
        }
    }

    pub fn find(&self, id: u64) -> Option<&Thing> {
        if self.id == id { Some(self) } else { self.kids.iter().find_map(|k| k.find(id)) }
    }

    /// Moves it with all that is inside and makes it so many times as large, for a window that shows another one in a part of itself.
    pub fn moved(mut self, x: f32, y: f32, times: f32) -> Self {
        let [a, b, w, h] = self.place;
        self.place = [x + a * times, y + b * times, w * times, h * times];
        self.kids = self.kids.into_iter().map(|k| k.moved(x, y, times)).collect();
        self
    }

    /// What nobody could use who does not see it: things that do something and have no name. For tests.
    pub fn nameless(&self) -> Vec<&Thing> {
        let mut found = vec![];
        self.each(&mut |t| {
            if (t.can.press || t.can.focus || t.can.write) && t.name.trim().is_empty() {
                found.push(t);
            }
        });
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_does_something_needs_a_name() {
        let press = Can { press: true, ..Can::default() };
        let mut all = Thing::new(1, Is::Group, "");
        all.kids = vec![Thing { can: press, ..Thing::new(2, Is::Button, "Save") }, Thing { can: press, ..Thing::new(3, Is::Button, " ") }, Thing::new(4, Is::Words, "")];
        assert_eq!(all.nameless().iter().map(|t| t.id).collect::<Vec<_>>(), [3]);
        assert_eq!(all.find(4).map(|t| t.is), Some(Is::Words));
        assert_eq!(all.moved(5.0, 7.0, 1.0).kids[0].place, [5.0, 7.0, 0.0, 0.0]);
    }
}
