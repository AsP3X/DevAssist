use std::collections::BTreeSet;
use std::fmt::Debug;

use egui::{Event, Key, Modifiers, RawInput, Rect, Ui};

use super::*;
use crate::session::Session;

/// One input of the sweep: a key pressed with modifiers, or a character typed.
#[derive(Clone, Copy, Debug)]
enum Input {
    /// A key pressed and let go, with these modifiers; nothing typed.
    Key(Key, Modifiers),
    /// A character typed, with no key before it.
    Text(char),
}

/// Ctrl as egui reports it on Windows and Linux: Ctrl, and the command key it stands for.
const CTRL: Modifiers = Modifiers { alt: false, ctrl: true, shift: false, mac_cmd: false, command: true };

/// The modifiers each key is swept with.
const MODIFIERS: [Modifiers; 4] = [Modifiers::NONE, Modifiers::SHIFT, CTRL, Modifiers::ALT];

/// Every key egui knows with each of [`MODIFIERS`], then every printable character typed alone.
fn inputs() -> Vec<Input> {
    let mut inputs: Vec<Input> = Key::ALL.iter().flat_map(|key| MODIFIERS.map(|modifiers| Input::Key(*key, modifiers))).collect();
    inputs.extend((' '..='~').map(Input::Text));
    inputs
}

/// The events of `input`.
fn events(input: Input) -> Vec<Event> {
    match input {
        Input::Key(key, modifiers) => [true, false].map(|pressed| Event::Key { key, physical_key: None, pressed, repeat: false, modifiers }).to_vec(),
        Input::Text(typed) => vec![Event::Text(typed.to_string())],
    }
}

/// The name of `key` as the lists write it: a letter in lower case, the arrows and Page Up and Down short.
fn key_name(key: Key) -> String {
    let name = match key {
        Key::ArrowUp => "Up",
        Key::ArrowDown => "Down",
        Key::ArrowLeft => "Left",
        Key::ArrowRight => "Right",
        Key::PageUp => "PgUp",
        Key::PageDown => "PgDn",
        Key::Escape => "Esc",
        other => other.name(),
    };
    if name.len() == 1 { name.to_lowercase() } else { name.to_owned() }
}

/// The name of `input` as the lists write it: "ctrl-a", "shift-u", "Up", "/"; a capital typed is its letter with
/// Shift.
fn name(input: Input) -> String {
    match input {
        Input::Key(key, modifiers) => {
            let mut name = String::new();
            for (held, part) in [(modifiers.ctrl, "ctrl-"), (modifiers.alt, "alt-"), (modifiers.shift, "shift-")] {
                if held {
                    name.push_str(part);
                }
            }
            name + &key_name(key)
        }
        Input::Text(' ') => "Space".to_owned(),
        Input::Text(typed) if typed.is_ascii_uppercase() => format!("shift-{}", typed.to_ascii_lowercase()),
        Input::Text(typed) => typed.to_string(),
    }
}

/// `input` without its modifiers (a capital as its small letter), when it has any.
fn bare(input: Input) -> Option<Input> {
    match input {
        Input::Key(key, modifiers) if modifiers != Modifiers::NONE => Some(Input::Key(key, Modifiers::NONE)),
        Input::Text(typed) if typed.is_ascii_uppercase() => Some(Input::Text(typed.to_ascii_lowercase())),
        Input::Key(..) | Input::Text(_) => None,
    }
}

/// What a screen's code made of some input, as words: empty when it did nothing.
fn said<T: Debug>(asked: &[T]) -> String {
    if asked.is_empty() { String::new() } else { format!("{asked:?}") }
}

/// The keys a screen handles, by what its code makes of each input (`outcome`: empty for nothing), each as its caps:
/// every input of the sweep that does something, named as the lists name it. A key with a modifier, or a capital,
/// that does just what the same key without it does is that key (Shift-Up moves as Up does, `L` shows the run as `l`
/// does); one that does something else is a key of its own (`U` updates everything, `u` the selection).
fn handled(outcome: impl Fn(Input) -> String) -> BTreeSet<Vec<String>> {
    let mut found = BTreeSet::new();
    for input in inputs() {
        let did = outcome(input);
        if did.is_empty() {
            continue;
        }
        let named = match bare(input) {
            Some(bare) if outcome(bare) == did => name(bare),
            _ => name(input),
        };
        found.insert(caps(&named));
    }
    found
}

/// Every key of `lists`, each as its caps.
fn listed(lists: &[&[(&str, &str)]]) -> BTreeSet<Vec<String>> {
    lists.iter().flat_map(|list| list.iter()).flat_map(|(keys, _)| alternatives(keys)).collect()
}

/// What `on` makes of `input` in one pass of a context, given a `Ui` whose input is the input's events.
fn on_ui(ctx: &egui::Context, input: Input, on: impl Fn(&mut Ui) -> String) -> String {
    let mut did = String::new();
    let raw = RawInput { events: events(input), ..RawInput::default() };
    ctx.run_ui(raw, |ui| did = on(ui)).drop_without_applying_deltas();
    did
}

/// What `l` asks on a page with no handling of its own (`shell::run_asked`), as words.
fn run_asked(ui: &Ui) -> String {
    said(&crate::shell::run_asked(ui, Rect::NOTHING, false, true))
}

/// A page's own list, and `l` (the shell's, which every page hears).
fn with_l(list: &[(&str, &str)]) -> BTreeSet<Vec<String>> {
    listed(&[list, &crate::shell::KEYS])
}

#[test]
fn every_key_repositories_handles_is_listed_and_help_lists_no_other() {
    let found = handled(|input| said(&crate::repos_screen::commands(&events(input))));
    assert_eq!(found, with_l(&crate::repos_screen::KEYS));
}

#[test]
fn every_key_the_forks_handle_is_listed_and_help_lists_no_other() {
    let found = handled(|input| said(&crate::forks_screen::presses(&events(input))));
    assert_eq!(found, with_l(&crate::forks_screen::KEYS));
}

/// The keys `names` (as the lists write them), each as its caps.
fn named(names: &[&str]) -> BTreeSet<Vec<String>> {
    names.iter().map(|name| caps(name)).collect()
}

#[test]
fn the_keys_repositories_hears_while_its_filter_has_the_keyboard_are_these_and_listed() {
    // While the filter has the keyboard the field takes every key but these (`show` reads only these then). A key
    // added there must be added here, and to the list if it is not on it.
    let ctx = crate::widgets::tests::bare();
    let found = handled(|input| {
        on_ui(&ctx, input, |ui| {
            let moves = crate::repos_screen::filter_moves(ui);
            let escaped = crate::repos_screen::filter_escaped(&events(input));
            if moves.is_empty() && !escaped { String::new() } else { format!("{moves:?} {escaped}") }
        })
    });
    assert_eq!(found, named(&["Up", "Down", "PgUp", "PgDn", "Esc"]));
    assert!(found.is_subset(&listed(&[&crate::repos_screen::KEYS])), "a key the filter hears is not in Help");
}

#[test]
fn the_keys_the_forks_hear_while_their_filter_has_the_keyboard_are_these_and_listed() {
    let ctx = crate::widgets::tests::bare();
    let found = handled(|input| {
        on_ui(&ctx, input, |ui| {
            let leaves = crate::forks_screen::filter_leaves(ui);
            let escaped = crate::forks_screen::filter_escaped(&events(input));
            if leaves || escaped { format!("{leaves} {escaped}") } else { String::new() }
        })
    });
    assert_eq!(found, named(&["Down", "Esc"]));
    assert!(found.is_subset(&listed(&[&crate::forks_screen::KEYS])), "a key the filter hears is not in Help");
}

#[test]
fn every_key_the_queue_handles_is_listed_and_help_lists_no_other() {
    // In the middle of a list a page and more long: every key that scrolls moves it.
    let (from, room, total) = (500.0, 300.0, 1000.0);
    let ctx = crate::widgets::tests::bare();
    let found = handled(|input| {
        on_ui(&ctx, input, |ui| {
            let asked = run_asked(ui);
            let scroll = crate::queue_screen::scroll_keys(ui, from, room, total);
            if (scroll - from).abs() < f32::EPSILON { asked } else { format!("{scroll} {asked}") }
        })
    });
    assert_eq!(found, with_l(&crate::queue_screen::KEYS));
}

#[test]
fn every_key_the_last_update_handles_is_listed_and_help_lists_no_other() {
    let ctx = crate::widgets::tests::bare();
    let found = handled(|input| {
        on_ui(&ctx, input, |ui| {
            let asked = run_asked(ui);
            match crate::last_screen::pick_keys(ui) {
                0 => asked,
                moved => format!("{moved} {asked}"),
            }
        })
    });
    assert_eq!(found, with_l(&crate::last_screen::KEYS));
}

#[test]
fn every_key_home_handles_is_listed_and_help_lists_no_other() {
    let ctx = crate::widgets::tests::bare();
    let found = handled(|input| on_ui(&ctx, input, |ui| run_asked(ui)));
    assert_eq!(found, with_l(&crate::home_screen::KEYS));
}

#[test]
fn every_key_the_window_hears_on_every_page_is_listed_under_everywhere() {
    // The window's own keys (before any page hears them): the palette key, `,` and `?`; with nothing loaded, as over a
    // settings file with a mistake, the palette key is Ctrl-P.
    let ctx = crate::widgets::tests::bare();
    let session = Session::Broken("a mistake".to_owned());
    let found = handled(|input| {
        on_ui(&ctx, input, |ui| {
            let mut panels = crate::panels::Panels::default();
            crate::panels::hear(ui.ctx(), &session, &mut panels);
            panels.open().map_or_else(String::new, |panel| format!("{panel:?}"))
        })
    });
    let mut expected = listed(&[&crate::panels::KEYS]);
    expected.insert(caps("ctrl-p"));
    assert_eq!(found, expected);
    // Under "Everywhere": those, and `l`, which every page hears.
    let everywhere = &sections(Page::Home, false, &KeyCombo::default())[0];
    assert_eq!(everywhere.title, EVERYWHERE);
    let shown: BTreeSet<Vec<String>> = everywhere.keys.iter().flat_map(|(keys, _)| alternatives(keys)).collect();
    expected.insert(caps("l"));
    assert_eq!(shown, expected);
    assert_eq!(everywhere.keys[0], ("ctrl-p".to_owned(), PALETTE_WORDS), "the palette key is not the first row");
}

#[test]
fn help_lists_everywhere_then_the_page_the_window_is_on_then_the_others() {
    let titles = |page| sections(page, false, &KeyCombo::default()).iter().map(|section| section.title).collect::<Vec<_>>();
    assert_eq!(titles(Page::Repositories), [EVERYWHERE, "Repositories", FORKS, "Queue", "Last update"]);
    assert_eq!(titles(Page::Queue), [EVERYWHERE, "Queue", "Repositories", FORKS, "Last update"]);
    assert_eq!(titles(Page::LastUpdate), [EVERYWHERE, "Last update", "Repositories", FORKS, "Queue"]);
    // Home has no keys of its own: no section of its own.
    assert_eq!(titles(Page::Home), [EVERYWHERE, "Repositories", FORKS, "Queue", "Last update"]);
    // While the forks are shown in the table's place, their section comes right after Everywhere; on another page the
    // forks change nothing.
    let with_forks = |page| sections(page, true, &KeyCombo::default()).iter().map(|section| section.title).collect::<Vec<_>>();
    assert_eq!(with_forks(Page::Repositories), [EVERYWHERE, FORKS, "Repositories", "Queue", "Last update"]);
    assert_eq!(with_forks(Page::Queue), titles(Page::Queue));
    // Each page's section is its screen's list, as it is.
    let sections = sections(Page::Repositories, false, &KeyCombo::default());
    let as_listed = |list: &[(&str, &'static str)]| list.iter().map(|(keys, words)| ((*keys).to_owned(), *words)).collect::<Vec<_>>();
    assert_eq!(sections[1].keys, as_listed(&crate::repos_screen::KEYS));
    assert_eq!(sections[2].keys, as_listed(&crate::forks_screen::KEYS));
    assert_eq!(sections[3].keys, as_listed(&crate::queue_screen::KEYS));
    assert_eq!(sections[4].keys, as_listed(&crate::last_screen::KEYS));
    // Every row has a key and a few words on one line.
    for section in &sections {
        for (keys, words) in &section.keys {
            assert!(!alternatives(keys).is_empty() && !words.is_empty() && !words.contains('\n'), "{}: {keys:?}", section.title);
        }
    }
}

#[test]
fn a_palette_key_that_is_also_a_pages_key_is_listed_for_the_palette_only() {
    let combo = |name: &str| KeyCombo::parse(name).unwrap();
    // F5: the palette's; Repositories and the forks keep `r` for refreshing.
    let sections = sections(Page::Repositories, false, &combo("f5"));
    assert_eq!(sections[0].keys[0], ("f5".to_owned(), PALETTE_WORDS));
    let f5 = caps("F5");
    for section in &sections[1..] {
        assert!(section.keys.iter().all(|(keys, _)| !alternatives(keys).contains(&f5)), "{} lists F5", section.title);
    }
    assert!(sections[1].keys.contains(&("r".to_owned(), "fetch and refresh")));
    assert!(sections[2].keys.contains(&("r".to_owned(), "read the forks again")));
    // Ctrl-A: the row that has no other key goes.
    let sections = super::sections(Page::Repositories, false, &combo("ctrl-a"));
    assert!(sections[1].keys.iter().all(|(_, words)| *words != "select all shown"), "Ctrl-A is still listed on Repositories");
    // A palette key no page uses changes no page's rows.
    let plain = super::sections(Page::Repositories, false, &KeyCombo::default());
    assert_eq!(super::sections(Page::Repositories, false, &combo("alt-shift-f12"))[1..], plain[1..]);
}

#[test]
fn a_keys_caps_are_the_palettes_and_a_row_holds_each_of_its_keys() {
    assert_eq!(caps("ctrl-a"), ["Ctrl", "A"]);
    assert_eq!(caps("shift-u"), ["Shift", "U"]);
    assert_eq!(caps("j"), ["J"]);
    assert_eq!(caps("/"), ["/"]);
    assert_eq!(caps("PgUp"), ["PgUp"]);
    assert_eq!(caps(&KeyCombo::default().label()), palette::key_caps(&KeyCombo::default()));
    assert_eq!(alternatives("Up Down j k"), [vec!["Up"], vec!["Down"], vec!["J"], vec!["K"]]);
    assert_eq!(alternatives("d Delete"), [vec!["D"], vec!["Delete"]]);
}
