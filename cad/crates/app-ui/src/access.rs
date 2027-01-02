//! What a screen reader gets to know of a view. Most of it is read off the elements: the words on a button are its name, a hint says
//! more, the words in front of a field say what belongs into it. Only what cannot be seen from outside is said by `On::about`.
use crate::el::{About, Is, Kind};
use crate::layout::Id;
use crate::ui::{Key, Ui};
use ecad_access::{Can, Letter, Thing, Typed};
use unicode_segmentation::UnicodeSegmentation;

impl<M: Clone> Ui<M> {
    /// Everything that is shown, with what lies out of sight in a list that scrolls. Where something covers the window, only that.
    pub fn things(&mut self) -> Vec<Thing> {
        if self.tree.n.is_empty() { return vec![]; }
        self.letters = self.measured();
        let mut out = vec![];
        match self.above() {
            0 => self.kids_of(0, &mut out),
            a => {
                self.add(a, &mut out);
                // what was opened after it lies above it
                let mut i = a;
                while let Some(up) = self.tree.n.get(i).map(|n| n.up).filter(|u| *u < self.tree.n.len()) { for k in self.tree.kids(up).filter(|k| *k > i) { self.add(k, &mut out); } i = up; }
                // and what is said is heard from anywhere
                for i in (0..a).filter(|i| self.about(*i).is_some_and(|q| q.loud.is_some())) { self.add(i, &mut out); }
            }
        }
        name_by_words_before(&mut out, "");
        out
    }

    fn about(&self, id: Id) -> Option<&About> { self.tree.n[id].on.about.as_deref() }
    fn kids_of(&self, id: Id, out: &mut Vec<Thing>) { for k in self.tree.kids(id) { self.add(k, out); } }
    /// It does something, so it is a thing of its own.
    fn alive(&self, id: Id) -> bool { let n = &self.tree.n[id]; self.reach(id) || n.on.click.is_some() || n.on.menu.is_some() && !n.on.at_once || matches!(n.kind, Kind::Field(_)) || self.about(id).is_some_and(|a| a.off || a.is.is_some()) }

    fn add(&self, id: Id, out: &mut Vec<Thing>) {
        let n = &self.tree.n[id];
        let about = self.about(id);
        if n.s.alpha <= 0.001 || about.is_some_and(|a| a.mute) { return; }
        let place = [n.r.x, n.r.y, n.r.w, n.r.h];
        // a frame that only leads a click into its field is no thing of its own
        if n.on.click.is_some() && !n.on.focus && self.has_field(id) { self.kids_of(id, out); return; }
        if !self.alive(id) && about.is_none_or(|a| a.name.is_none()) {
            if let Kind::Text(t) = &n.kind {
                let words: String = t.spans.iter().map(|s| s.text.as_str()).collect();
                if !words.trim().is_empty() { out.push(Thing { place, loud: about.and_then(|a| a.loud), ..Thing::new(n.key, Is::Words, words) }); }
                return;
            }
            // what goes up and down with a list stays together
            if n.s.scroll && n.inside > n.r.h + 0.5 { let mut kids = vec![]; self.kids_of(id, &mut kids); name_by_words_before(&mut kids, ""); out.push(Thing { place, kids, ..Thing::new(n.key, Is::Group, "") }); } else { self.kids_of(id, out); }
            return;
        }
        let holder = |is: Is| matches!(is, Is::Group | Is::Region | Is::Tabs | Is::List | Is::Menu | Is::Bar | Is::Dialog);
        let is = about.and_then(|a| a.is).unwrap_or(match &n.kind {
            Kind::Field(_) => Is::Field,
            Kind::Text(t) if n.on.click.is_some() && t.spans.iter().any(|s| s.under.is_some()) => Is::Link,
            _ if n.on.step.is_some() => Is::Number,
            _ if n.on.raw.is_some() && n.on.keys => Is::Stage,
            _ if n.on.click.is_some() || n.on.focus || n.on.drag.is_some() || about.is_some_and(|a| a.off) => Is::Button,
            Kind::Text(_) => Is::Words,
            Kind::Icon { .. } | Kind::Draw(_) => Is::Picture,
            Kind::Box => Is::Group,
        });
        let mut t = Thing { place, ..Thing::new(n.key, is, "") };
        if let Some(a) = about { (t.value, t.more, t.on, t.open, t.off, t.wrong, t.loud, t.number) = (a.value.clone(), a.more.clone(), a.on, a.open, a.off, a.wrong, a.loud, a.number); }
        if t.on.is_none() && n.on.click.is_some() && n.s.paint.fill == Some(self.look.chosen) { t.on = Some(true); }
        t.can = Can { focus: self.reach(id), press: n.on.click.is_some(), menu: n.on.menu.is_some(), write: matches!(n.kind, Kind::Field(_)) || t.number.is_some() };
        if let Some(name) = about.and_then(|a| a.name.clone()) { t.name = name; }
        if holder(is) { self.kids_of(id, &mut t.kids); name_by_words_before(&mut t.kids, &t.name); }
        else {
            let mut words = vec![];
            self.words_in(id, true, &mut words, &mut t);
            // what a chooser shows is what was chosen
            if matches!(is, Is::Chooser) && t.value.is_empty() { t.value = words.join(", "); } else if t.name.is_empty() {
                // below the name of a switch stands what it does
                if t.is == Is::Switch && words.len() > 1 { t.more = words.split_off(1).join(", "); }
                t.name = words.join(", ");
            }
        }
        if !holder(is) { name_by_words_before(&mut t.kids, &t.name); }
        if let Some(tip) = &n.on.tip {
            if t.name.is_empty() { t.name = tip.title.clone(); } else if tip.title != t.name && t.more.is_empty() { t.more = tip.title.clone(); }
            let more = tip.text.replace('\n', " ");
            if !more.is_empty() && !t.more.contains(&more) { if !t.more.is_empty() { t.more.push_str(". "); } t.more.push_str(&more); }
            if t.key.is_empty() { t.key = tip.key.clone(); }
        }
        if let Kind::Field(f) = &n.kind {
            let hint = crate::tongue::shown(&f.hint);
            if t.more.is_empty() && hint != t.name { t.more = hint; }
            t.typed = Some(self.typed_in(id));
        }
        out.push(t);
    }

    /// The words of a thing. What does something by itself becomes a thing inside of it.
    fn words_in(&self, id: Id, first: bool, words: &mut Vec<String>, t: &mut Thing) {
        let n = &self.tree.n[id];
        let about = self.about(id);
        if n.s.alpha <= 0.001 || !first && about.is_some_and(|a| a.mute) { return; }
        if !first && self.alive(id) { self.add(id, &mut t.kids); return; }
        // a switch in a row that is pressed as a whole says how the row stands
        if !first && let Some(on) = about.and_then(|a| a.on) && t.on.is_none() { t.on = Some(on); if t.is == Is::Button { t.is = Is::Switch; } return; }
        if let Kind::Text(q) = &n.kind {
            let w = q.spans.iter().map(|s| s.text.as_str()).collect::<String>().trim().to_string();
            if about.is_some_and(|a| a.key) { t.key = w; } else if !w.is_empty() { words.push(w); }
        } else if !first && let Some(w) = about.and_then(|a| a.name.clone()) { words.push(w); return; }
        for k in self.tree.kids(id) { self.words_in(k, false, words, t); }
    }

    fn has_field(&self, id: Id) -> bool { matches!(self.tree.n[id].kind, Kind::Field(_)) || self.tree.kids(id).any(|k| self.has_field(k)) }
    fn typed_in(&self, id: Id) -> Typed {
        let n = &self.tree.n[id];
        let Kind::Field(f) = &n.kind else { return Typed::default() };
        let now = self.edited(n.key);
        let text = now.map_or(f.text.as_str(), |e| e.0).to_string();
        let (caret, other) = now.map_or((0, 0), |e| (e.1, e.2));
        Typed { letters: if now.is_some() { self.letters.clone() } else { vec![] }, text, caret, other }
    }
    /// Where each letter of the field with the keyboard stands.
    fn measured(&mut self) -> Vec<Letter> {
        let Some(i) = self.focused().and_then(|k| self.tree.find(k)) else { return vec![] };
        let (Kind::Field(f), Some(text)) = (&self.tree.n[i].kind, self.text().map(str::to_string)) else { return vec![] };
        let (ty, left) = (f.ty, self.tree.n[i].s.pad.left);
        let l = self.studio.fonts.line(&text, ty);
        text.grapheme_indices(true).map(|(a, g)| { let (p, q) = (l.caret(a), l.caret(a + g.len())); Letter { bytes: g.len().min(255) as u8, at: left + p, wide: q - p } }).collect()
    }

    /// What does something for a mouse and nothing for the keyboard, by its words. For tests.
    pub fn out_of_reach(&self) -> Vec<String> {
        let (w, h) = self.size;
        (self.above()..self.tree.n.len()).filter(|i| {
            let n = &self.tree.n[*i];
            let whole = n.r.w >= w - 0.5 && n.r.h >= h - 0.5;
            let shows = n.s.alpha > 0.0 && !n.r.meet(n.seen).is_empty();
            shows && !whole && !self.reach(*i) && !self.has_field(*i) && (n.on.click.is_some() || n.on.menu.is_some() && !n.on.at_once && !self.up(*i).skip(1).any(|u| self.reach(u)))
        }).map(|i| { let mut l = vec![]; self.words_in(i, true, &mut l, &mut Thing::default()); format!("{:?} {}", self.tree.n[i].r, l.join(" ")) }).collect()
    }

    // ---- what a screen reader asks for ----
    /// The same as a click of the mouse on it. What lies out of sight comes into view first.
    pub fn press_on(&mut self, key: u64) -> Vec<M> {
        self.reveal(key);
        let Some(i) = self.tree.find(key).filter(|i| *i >= self.above()) else { return vec![] };
        if matches!(self.tree.n[i].kind, Kind::Field(_)) { self.walk_to(key); return vec![]; }
        let mut out: Vec<M> = self.finish().into_iter().collect();
        out.extend(self.tree.n[i].on.click.clone());
        out
    }
    /// Slides it on by so many steps. Nothing if it is not something that is slid.
    pub fn step_on(&mut self, key: u64, by: f64) -> Option<Vec<M>> { let i = self.tree.find(key)?; let f = self.tree.n[i].on.step.clone()?; Some(f(by).into_iter().collect()) }
    /// Gives it the keyboard.
    pub fn go_to(&mut self, key: u64) -> Vec<M> {
        let Some(i) = self.tree.find(key).filter(|i| *i >= self.above()) else { return vec![] };
        if !self.reach(i) { return vec![]; }
        let out = if self.focused() == Some(key) { vec![] } else { self.finish().into_iter().collect() };
        self.walk_to(key);
        self.reveal(key);
        out
    }
    /// The same as `pick_text`, counted in letters.
    pub fn pick_letters(&mut self, other: usize, caret: usize) {
        let Some(t) = self.text() else { return };
        let at = |n: usize| t.grapheme_indices(true).nth(n).map_or(t.len(), |g| g.0);
        let (a, b) = (at(other), at(caret));
        self.pick_text(a, b);
    }
    /// Another text for a field, as if it had been typed.
    pub fn write_into(&mut self, key: u64, text: &str) -> Vec<M> {
        let mut out = self.go_to(key);
        if !self.typing() || self.focused() != Some(key) { return out; }
        self.pick_text(0, usize::MAX);
        if text.is_empty() { self.key(Key::Delete, &mut out); } else { self.typed(text, &mut out); }
        out
    }
}

/// A field without a name is called by the words in front of it, as somebody reads who sees it.
fn name_by_words_before(l: &mut [Thing], first: &str) {
    let mut before = first.to_string();
    for t in l {
        if matches!(t.is, Is::Words | Is::Heading) { before.clone_from(&t.name); continue; }
        if t.name.is_empty() && (t.can.focus || t.can.write || t.can.press || t.is == Is::Group && t.kids.iter().any(|k| k.is == Is::Choice)) {
            t.name.clone_from(&before);
            // what stands in an empty field says what belongs into it, where no words do
            if t.name.is_empty() && t.can.write { t.name = std::mem::take(&mut t.more); }
        }
    }
}
