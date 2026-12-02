//! The window's keys, as Help shows them ([`crate::panels::help`]): a section for the keys that work everywhere, then
//! one for each page. Each list lives beside the code that handles its keys, and that code's module exports it as
//! `KEYS`: the window's own (`?`, `,`: [`crate::panels::KEYS`]), the shell's (`l`: [`crate::shell::KEYS`]),
//! Repositories' ([`crate::repos_screen::KEYS`]), the forks' ([`crate::forks_screen::KEYS`]), the queue's
//! ([`crate::queue_screen::KEYS`]) and the last update's ([`crate::last_screen::KEYS`]). Home has none of its own.
//!
//! A row of a list is the key and its words. The key is written as its caps are named, alternatives apart by a space
//! ("Up Down j k"), the parts of one key joined by a hyphen ("ctrl-a", "shift-u"), as the settings file writes the
//! palette key. The words are the terminal app's help where the key does the same thing there.
//!
//! The tests sweep every key and every typed character through each screen's own code and fail for a key it handles
//! that its list does not name, or one its list names that it does not handle.

use devassist_core::keys::KeyCombo;

use crate::panels::palette;
use crate::shell::Page;

/// What the palette key does, in Help's first row.
pub const PALETTE_WORDS: &str = "go to a tool: search the pages and settings, and go to one";
/// The title of the section of the keys that work on every page.
pub const EVERYWHERE: &str = "Everywhere";
/// The title of the forks' section: they are shown on the Repositories page, in the table's place.
pub const FORKS: &str = "Forks of a repository";

/// A section of Help: its title and its rows, each the key (as [`caps`] names it) and its words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Section {
    /// "Everywhere", or the page's name.
    pub title: &'static str,
    /// The keys, each with what it does.
    pub keys: Vec<(String, &'static str)>,
}

/// The caps of one key as Help draws them: `key` split at each hyphen, each part with a capital ("ctrl-a" gives
/// "Ctrl" and "A"); the palette's own rule (`palette::key_caps`).
#[must_use]
pub fn caps(key: &str) -> Vec<String> {
    palette::caps_of(key)
}

/// Every key of a row's keys `keys`, each as its caps ([`caps`]): "Up Down j k" gives four.
#[must_use]
pub fn alternatives(keys: &str) -> Vec<Vec<String>> {
    keys.split(' ').filter(|key| !key.is_empty()).map(caps).collect()
}

/// The rows of `list` as a section's rows, with every key that is `palette_key` left out (the palette key wins over a
/// page's key: the window hears it first), and a row left with no key left out.
fn rows(list: &[(&str, &'static str)], palette_key: &[String]) -> Vec<(String, &'static str)> {
    list.iter()
        .filter_map(|(keys, words)| {
            let kept: Vec<&str> = keys.split(' ').filter(|key| !key.is_empty() && caps(key) != palette_key).collect();
            (!kept.is_empty()).then(|| (kept.join(" "), *words))
        })
        .collect()
}

/// The sections of `page`: its own list, and on Repositories the forks' after it. None for Home.
fn page_sections(page: Page, palette_key: &[String]) -> Vec<Section> {
    let lists: Vec<(&'static str, &[(&str, &'static str)])> = match page {
        Page::Home => vec![(page.name(), &crate::home_screen::KEYS[..])],
        Page::Repositories => vec![(page.name(), &crate::repos_screen::KEYS[..]), (FORKS, &crate::forks_screen::KEYS[..])],
        Page::Queue => vec![(page.name(), &crate::queue_screen::KEYS[..])],
        Page::LastUpdate => vec![(page.name(), &crate::last_screen::KEYS[..])],
    };
    lists.into_iter().map(|(title, list)| Section { title, keys: rows(list, palette_key) }).filter(|section| !section.keys.is_empty()).collect()
}

/// Help's sections for a window on `page` (with a repository's forks shown in the table's place when `forks`) whose
/// palette key is `palette_key`: "Everywhere" (the palette key, `?`, `,` and `l`), then what the window shows (the
/// forks' section first while they are shown, then the table's), then the other pages in the sidebar's order. A page
/// with no keys of its own (Home) has no section. A page's key that is also the palette key is listed for the palette
/// only.
#[must_use]
pub fn sections(page: Page, forks: bool, palette_key: &KeyCombo) -> Vec<Section> {
    let label = palette_key.label();
    let combo = caps(&label);
    let mut everywhere = vec![(label, PALETTE_WORDS)];
    everywhere.extend(rows(&crate::panels::KEYS, &combo));
    everywhere.extend(rows(&crate::shell::KEYS, &combo));
    let mut sections = vec![Section { title: EVERYWHERE, keys: everywhere }];
    let mut shown = page_sections(page, &combo);
    if forks && page == Page::Repositories {
        shown.reverse();
    }
    sections.extend(shown);
    for other in Page::ALL.into_iter().filter(|other| *other != page) {
        sections.extend(page_sections(other, &combo));
    }
    sections
}

#[cfg(test)]
mod tests;
