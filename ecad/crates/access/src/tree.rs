//! The things of a window as a tree of AccessKit, and what comes back from there.
use crate::{Ask, Is, Loud, Thing, Typed};
use accesskit::{Action, ActionData, ActionRequest, Affine, HasPopup, Invalid, Live, Node, NodeId, Rect, Role, TextPosition, TextSelection, Toggled, TreeId, TreeInfo, TreeUpdate};
use std::collections::{HashMap, HashSet};

fn role(t: &Thing) -> Role {
    match t.is {
        Is::Group if t.name.is_empty() => Role::GenericContainer,
        Is::Group => Role::Group,
        Is::Region => Role::Region,
        Is::Words | Is::Said => Role::Label,
        Is::Heading => Role::Heading,
        Is::Button => Role::Button,
        Is::Link => Role::Link,
        Is::Switch => Role::Switch,
        Is::Tick => Role::CheckBox,
        Is::Choice => Role::RadioButton,
        Is::Chooser => Role::ComboBox,
        Is::Tab => Role::Tab,
        Is::Tabs => Role::TabList,
        Is::List => Role::List,
        Is::Item => Role::ListItem,
        Is::Menu => Role::Menu,
        Is::Entry if t.on.is_some() => Role::MenuItemCheckBox,
        Is::Entry => Role::MenuItem,
        Is::Field => Role::TextInput,
        Is::Search => Role::SearchInput,
        Is::Lines => Role::MultilineTextInput,
        Is::Number => Role::SpinButton,
        Is::Picture => Role::Image,
        Is::Stage => Role::Canvas,
        Is::Bar => Role::Toolbar,
        Is::Dialog => Role::Dialog,
        Is::Progress => Role::ProgressIndicator,
    }
}

/// The number of the line of letters inside a field.
fn run_of(field: u64) -> u64 {
    field.rotate_left(17) ^ 0x9e37_79b9_7f4a_7c15
}
/// Nothing has this number but the window itself.
const ROOT: NodeId = NodeId(0);

/// Turns the things of a window into the tree, and knows afterwards which node is which thing.
#[derive(Default)]
pub struct Trees {
    /// The fields whose letters are there, by their line: a caret is asked for by it.
    runs: HashMap<u64, u64>,
}

impl Trees {
    /// The whole window. `scale` is how many pixels of the screen one unit of the places is. Where nothing in the list
    /// has the keyboard, the window itself does.
    pub fn make(&mut self, title: &str, things: &[Thing], focus: Option<u64>, scale: f32) -> TreeUpdate {
        self.runs.clear();
        let mut nodes = vec![];
        let mut taken = HashSet::from([0]);
        let mut root = Node::new(Role::Window);
        root.set_label(title);
        root.set_transform(Affine::scale(f64::from(scale)));
        let kids: Vec<NodeId> = things.iter().filter_map(|t| self.add(t, &mut nodes, &mut taken)).collect();
        root.set_children(kids);
        nodes.push((ROOT, root));
        let focus = focus.filter(|f| taken.contains(f)).map_or(ROOT, NodeId);
        let mut info = TreeInfo::new(ROOT);
        info.toolkit_name = Some("Falkonda".into());
        TreeUpdate { nodes, tree: Some(info), tree_id: TreeId::ROOT, focus }
    }

    /// A number that is there twice would end the program, so the second one is left out.
    fn add(&mut self, t: &Thing, nodes: &mut Vec<(NodeId, Node)>, taken: &mut HashSet<u64>) -> Option<NodeId> {
        if !taken.insert(t.id) {
            return None;
        }
        let mut n = Node::new(role(t));
        let mut kids: Vec<NodeId> = t.kids.iter().filter_map(|k| self.add(k, nodes, taken)).collect();
        let [x, y, w, h] = t.place.map(f64::from);
        n.set_bounds(Rect { x0: x, y0: y, x1: x + w, y1: y + h });
        // the words of a label are its value
        if matches!(t.is, Is::Words | Is::Said) {
            n.set_value(t.name.as_str());
        } else if !t.name.is_empty() {
            n.set_label(t.name.as_str());
        }
        if !t.more.is_empty() {
            n.set_description(t.more.as_str());
        }
        if !t.key.is_empty() {
            n.set_keyboard_shortcut(t.key.replace(' ', "+"));
        }
        match t.is {
            Is::Tab | Is::Item => {
                if let Some(on) = t.on {
                    n.set_selected(on);
                }
            }
            _ => {
                if let Some(on) = t.on {
                    n.set_toggled(Toggled::from(on));
                }
            }
        }
        if let Some(open) = t.open {
            n.set_expanded(open);
            n.set_has_popup(HasPopup::Menu);
        }
        if t.is == Is::Dialog {
            n.set_modal();
        }
        if t.is == Is::Heading {
            n.set_level(2);
        }
        if t.off {
            n.set_disabled();
        }
        if t.wrong {
            n.set_invalid(Invalid::True);
        }
        if let Some(loud) = t.loud {
            n.set_live(match loud { Loud::Soon => Live::Polite, Loud::Now => Live::Assertive });
        }
        if t.can.focus {
            n.add_action(Action::Focus);
            n.add_action(Action::ScrollIntoView);
        }
        if t.can.press && !t.off {
            n.add_action(Action::Click);
        }
        if t.can.menu {
            n.add_action(Action::ShowContextMenu);
        }
        if t.can.write {
            n.add_action(Action::SetValue);
        }
        if let Some(v) = t.number {
            n.set_numeric_value(v.now);
            n.set_min_numeric_value(v.least);
            n.set_max_numeric_value(v.most);
            n.set_numeric_value_step(v.step);
            n.add_action(Action::Increment);
            n.add_action(Action::Decrement);
        }
        if let Some(typed) = &t.typed {
            let run = run_of(t.id);
            if !typed.letters.is_empty() == !typed.text.is_empty() && taken.insert(run) {
                self.runs.insert(run, t.id);
                nodes.push((NodeId(run), line(typed, t.place)));
                kids.push(NodeId(run));
                let at = |byte: usize| TextPosition { node: NodeId(run), character_index: letter_at(typed, byte) };
                n.set_text_selection(TextSelection { anchor: at(typed.other), focus: at(typed.caret) });
                n.add_action(Action::SetTextSelection);
                n.add_action(Action::ReplaceSelectedText);
            } else {
                n.set_value(typed.text.as_str());
            }
        } else if !t.value.is_empty() {
            n.set_value(t.value.as_str());
        }
        n.set_children(kids);
        nodes.push((NodeId(t.id), n));
        Some(NodeId(t.id))
    }

    /// What is asked for, if this window can do it.
    pub fn ask(&self, r: &ActionRequest) -> Option<Ask> {
        let node = r.target_node.0;
        let id = self.runs.get(&node).copied().unwrap_or(node);
        Some(match (r.action, &r.data) {
            (Action::Click, _) => Ask::Press(id),
            (Action::Focus, _) => Ask::Focus(id),
            (Action::ShowContextMenu, _) => Ask::Menu(id),
            (Action::ScrollIntoView, _) => Ask::Show(id),
            (Action::Increment, _) => Ask::More(id),
            (Action::Decrement, _) => Ask::Less(id),
            (Action::SetValue, Some(ActionData::Value(v))) => Ask::Write(id, v.to_string()),
            (Action::SetValue, Some(ActionData::NumericValue(v))) => Ask::Set(id, *v),
            (Action::ReplaceSelectedText, Some(ActionData::Value(v))) => Ask::Insert(id, v.to_string()),
            (Action::SetTextSelection, Some(ActionData::SetTextSelection(s))) => Ask::Caret(id, s.focus.character_index, s.anchor.character_index),
            _ => return None,
        })
    }
}

/// Which letter begins at this byte; behind the last one it is their number.
fn letter_at(t: &Typed, byte: usize) -> usize {
    let mut at = 0;
    t.letters.iter().position(|l| {
        let here = at >= byte;
        at += usize::from(l.bytes);
        here
    }).unwrap_or(t.letters.len())
}
/// The byte where a letter begins, for a caret that is asked for by letters.
pub fn byte_of(t: &Typed, letter: usize) -> usize {
    t.letters.iter().take(letter).map(|l| usize::from(l.bytes)).sum()
}

/// One line of letters.
fn line(t: &Typed, [x, y, w, h]: [f32; 4]) -> Node {
    let mut n = Node::new(Role::TextRun);
    n.set_bounds(Rect { x0: x.into(), y0: y.into(), x1: (x + w).into(), y1: (y + h).into() });
    n.set_value(t.text.as_str());
    n.set_character_lengths(t.letters.iter().map(|l| l.bytes).collect::<Vec<_>>());
    n.set_character_positions(t.letters.iter().map(|l| l.at).collect::<Vec<_>>());
    n.set_character_widths(t.letters.iter().map(|l| l.wide).collect::<Vec<_>>());
    // a word begins behind a gap
    let (mut words, mut byte, mut gap) = (vec![], 0, true);
    for (i, l) in t.letters.iter().enumerate() {
        let next = byte + usize::from(l.bytes);
        let blank = t.text.get(byte..next).is_some_and(|s| s.trim().is_empty());
        if gap && !blank && let Ok(i) = u8::try_from(i) {
            words.push(i);
        }
        (gap, byte) = (blank, next);
    }
    n.set_word_starts(words);
    n
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Can, Letter, Number};
    use accesskit_consumer::{Tree, TreeChangeHandler};

    struct Quiet;
    impl TreeChangeHandler for Quiet {
        fn node_added(&mut self, _: &accesskit_consumer::NodeRef) {}
        fn node_updated(&mut self, _: &accesskit_consumer::NodeRef, _: &accesskit_consumer::NodeRef) {}
        fn focus_moved(&mut self, _: Option<&accesskit_consumer::NodeRef>, _: Option<&accesskit_consumer::NodeRef>) {}
        fn node_removed(&mut self, _: &accesskit_consumer::NodeRef) {}
    }

    fn window() -> Vec<Thing> {
        let can = Can { focus: true, press: true, ..Can::default() };
        let letters = [("3", 1), ("ü", 2), (" ", 1), ("x", 1)].iter().enumerate().map(|(i, l)| Letter { bytes: l.1, at: i as f32 * 8.0, wide: 8.0 }).collect();
        let mut bar = Thing::new(10, Is::Bar, "Tools");
        bar.kids = vec![
            Thing { can, key: "Ctrl S".into(), more: "Keeps it".into(), place: [10.0, 20.0, 30.0, 40.0], ..Thing::new(11, Is::Button, "Save") },
            Thing { can, on: Some(true), ..Thing::new(12, Is::Switch, "Less motion") },
            Thing { can, number: Some(Number { now: 5.0, least: 0.0, most: 9.0, step: 0.5 }), value: "5 mm".into(), ..Thing::new(13, Is::Number, "Height") },
            Thing { can, typed: Some(Typed { text: "3ü x".into(), caret: 4, other: 0, letters }), ..Thing::new(14, Is::Field, "Name") },
            Thing::new(11, Is::Words, "the same number again"),
        ];
        vec![bar, Thing { loud: Some(Loud::Soon), ..Thing::new(20, Is::Said, "Saved") }]
    }

    #[test]
    fn a_screen_reader_finds_everything() {
        let mut all = Trees::default();
        let u = all.make("Plate - Falkonda", &window(), Some(14), 2.0);
        let t = Tree::new(u, true);
        let s = t.state();
        let mut l = vec![];
        let mut look = vec![s.root()];
        while let Some(n) = look.pop() {
            l.push((n.role(), n.label().or(n.value()).unwrap_or_default()));
            look.extend(n.children());
        }
        assert_eq!(l[0], (Role::Window, "Plate - Falkonda".into()));
        for (r, name) in [(Role::Button, "Save"), (Role::Switch, "Less motion"), (Role::SpinButton, "Height"), (Role::TextInput, "Name"), (Role::Label, "Saved")] {
            assert!(l.contains(&(r, name.into())), "{r:?} {name} is not in {l:?}");
        }
        assert!(!l.iter().any(|q| q.1.contains("again")));
        // what has the keyboard, and what stands in it
        let f = s.focus().expect("nothing has the keyboard");
        assert_eq!((f.label().as_deref(), f.value().as_deref()), (Some("Name"), Some("3ü x")));
        let picked = f.text_selection().expect("no caret");
        assert_eq!((picked.text(), picked.end().to_global_utf16_index()), ("3ü ".to_string(), 3));
        // pixels of the screen
        let save = s.root().children().flat_map(|b| b.children().collect::<Vec<_>>()).find(|n| n.label().as_deref() == Some("Save")).unwrap();
        assert_eq!(save.bounding_box(), Some(Rect { x0: 20.0, y0: 40.0, x1: 80.0, y1: 120.0 }));
    }

    #[test]
    fn a_window_that_changes_is_never_wrong() {
        let mut all = Trees::default();
        let mut t = Tree::new(all.make("One", &window(), None, 1.0), true);
        t.update_and_process_changes(all.make("Two", &window()[1..], Some(77), 1.5), &mut Quiet);
        assert_eq!(t.state().root().children().count(), 1);
        t.update_and_process_changes(all.make("Three", &[], None, 1.0), &mut Quiet);
        t.update_and_process_changes(all.make("Four", &window(), Some(13), 1.0), &mut Quiet);
        assert_eq!(t.state().focus().and_then(|f| f.numeric_value()), Some(5.0));
    }

    #[test]
    fn what_is_asked_comes_back() {
        let mut all = Trees::default();
        all.make("One", &window(), None, 1.0);
        let r = |action, node, data| ActionRequest { action, target_tree: TreeId::ROOT, target_node: NodeId(node), data };
        assert_eq!(all.ask(&r(Action::Click, 11, None)), Some(Ask::Press(11)));
        assert_eq!(all.ask(&r(Action::SetValue, 13, Some(ActionData::NumericValue(7.5)))), Some(Ask::Set(13, 7.5)));
        assert_eq!(all.ask(&r(Action::SetValue, 14, Some(ActionData::Value("new".into())))), Some(Ask::Write(14, "new".into())));
        let at = |i| TextPosition { node: NodeId(run_of(14)), character_index: i };
        assert_eq!(all.ask(&r(Action::SetTextSelection, 14, Some(ActionData::SetTextSelection(TextSelection { anchor: at(1), focus: at(2) })))), Some(Ask::Caret(14, 2, 1)));
        assert_eq!(all.ask(&r(Action::ScrollDown, 14, None)), None);
        let t = window().remove(0).kids.remove(3).typed.unwrap();
        assert_eq!((byte_of(&t, 0), byte_of(&t, 2), byte_of(&t, 9)), (0, 3, 5));
    }
}
