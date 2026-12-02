use devassist_core::keys::KeyCombo;
use egui::{Event, Key, Modifiers, Pos2, Rect, vec2};

use super::palette::{self, Goes, HINT, NOTHING};
use super::tests::{demo_window, focused, foot_row, into_interval, key_events, page_state, press, shows_settings, type_text, window_on};
use super::*;
use crate::app::tests::Running;
use crate::demo;
use crate::home_screen;
use crate::shell::{Foot, Page};
use crate::theme::{BAR_HEIGHT, DIALOG_MARGIN, INSET, MIN_WINDOW, PALETTE_WIDTH, WINDOW};

/// The palette's places in `window`.
fn palette_places(window: &Running) -> palette::Places {
    palette::places(Rect::from_min_size(Pos2::ZERO, window.size))
}

/// Whether `window`'s last frame showed the palette: its hint in its field.
fn shows_palette(window: &Running) -> bool {
    window.ink(HINT).is_some_and(|(at, _)| palette_places(window).field.contains(at))
}

/// The palette key `combo` pressed and let go in one frame (a repeat when `repeat`), then a frame at rest.
fn press_combo(window: &mut Running, key: Key, modifiers: Modifiers) {
    window.frame(0.01, key_events(key, modifiers, None));
    window.frame(0.01, Vec::new());
}

/// Where Home's "Go to a tool" field is in `window`, its title measured with the window's faces.
fn home_field(window: &Running) -> Rect {
    let mut field = None;
    let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, window.size)), ..Default::default() };
    crate::widgets::tests::context()
        .run_ui(input, |ui| field = home_screen::plan_with_field(ui.painter(), &window.layout(), &window.session).field)
        .drop_without_applying_deltas();
    field.expect("Home has its field")
}

/// Ctrl-P, the default palette key.
fn ctrl_p(window: &mut Running) {
    press_combo(window, Key::P, Modifiers::CTRL);
}

/// The names of the rows the palette showed in `window`'s last frame, from the top.
fn rows_shown(window: &Running) -> Vec<String> {
    let names: Vec<&str> = palette::spots().iter().map(|spot| spot.name).collect();
    let mut shown: Vec<(f32, String)> = names
        .iter()
        .filter_map(|name| window.ink(name).filter(|(at, _)| palette_places(window).pane.contains(*at)).map(|(at, _)| (at.y, (*name).to_owned())))
        .collect();
    shown.sort_by(|a, b| a.0.total_cmp(&b.0));
    shown.into_iter().map(|(_, name)| name).collect()
}

/// The demo's twelve with `key` as their palette key, all work held, in a window at rest.
fn window_with_key(key: &str) -> Running {
    let mut settings = devassist_core::config::Settings::for_folder(Vec::new(), std::env::temp_dir().join("devassist-palette-key-test.toml"));
    settings.shell.palette_key = KeyCombo::parse(key).unwrap();
    settings.first_run = false;
    let mut repos = devassist_core::repos::state::Repos::offline(settings);
    repos.hold_work();
    let mut window = Running::new(false, true, Session::demo(repos));
    for after in [0.0, 0.1] {
        window.frame(after, Vec::new());
    }
    window
}

#[test]
fn the_palette_lists_the_pages_the_categories_help_and_version() {
    let spots = palette::spots();
    let names: Vec<&str> = spots.iter().map(|spot| spot.name).collect();
    assert_eq!(names, ["Home", "Repositories", "Queue", "Last update", "Appearance", "GitHub", "Updating", "DevAssist", "Help", "Version"]);
    let goes: Vec<Goes> = spots.iter().map(|spot| spot.goes).collect();
    let mut expected: Vec<Goes> = Page::ALL.into_iter().map(Goes::Page).collect();
    expected.extend(Category::ALL.into_iter().map(Goes::Settings));
    expected.push(Goes::Help);
    expected.push(Goes::Settings(Category::DevAssist));
    // Help has the sidebar's icon for it.
    assert_eq!(spots[8].icon, crate::assets::Icon::CircleHelp);
    assert_eq!(goes, expected, "a place leads somewhere else");
    // The icons are the sidebar's and the column's.
    for spot in &spots[..4] {
        let Goes::Page(page) = spot.goes else { panic!("{} is no page", spot.name) };
        assert_eq!(spot.icon, page.icon(), "{}", spot.name);
    }
    for spot in &spots[4..8] {
        let Goes::Settings(category) = spot.goes else { panic!("{} is no category", spot.name) };
        assert_eq!(spot.icon, category.icon(), "{}", spot.name);
    }
    // Every place has a few words, on one line.
    for spot in &spots {
        assert!(!spot.about.is_empty() && !spot.about.contains('\n') && !spot.about.ends_with('.'), "{}: {:?}", spot.name, spot.about);
    }
}

#[test]
fn every_place_leads_where_it_says() {
    for spot in palette::spots() {
        let commands = spot.goes.commands();
        match spot.goes {
            Goes::Page(page) => assert_eq!(commands, [Command::ClosePanel, Command::Go(page)], "{}", spot.name),
            Goes::Settings(category) => assert_eq!(commands, [Command::Open(Panel::Settings(category))], "{}", spot.name),
            Goes::Help => assert_eq!(commands, [Command::Open(Panel::Help)], "{}", spot.name),
        }
    }
    // "Version" is DevAssist in Settings, where the version card is.
    let version = palette::spots().into_iter().find(|spot| spot.name == "Version").unwrap();
    assert_eq!(version.goes, Goes::Settings(Category::DevAssist));
}

#[test]
fn the_list_narrows_by_the_cores_rule_names_first_then_the_words() {
    let names = |filter: &str| -> Vec<&'static str> {
        let spots = palette::spots();
        palette::matches(filter).into_iter().map(|index| spots[index].name).collect()
    };
    assert_eq!(names("").len(), palette::spots().len(), "nothing typed lists every place");
    assert_eq!(names("up"), ["Last update", "Updating"]);
    assert_eq!(names("git"), ["GitHub"]);
    // In no name: the words find them, in the list's order.
    assert_eq!(names("clones"), ["Home", "Repositories", "GitHub"]);
    assert_eq!(names("settings"), ["Appearance", "GitHub", "Updating", "DevAssist"]);
    // A name that holds it comes before words that do.
    assert_eq!(names("version"), ["Version"]);
    assert_eq!(names("re"), ["Repositories", "GitHub", "Updating"]);
    assert_eq!(names("  QUEUE "), ["Queue"]);
    assert_eq!(names("zzz"), [] as [&str; 0]);
}

#[test]
fn up_and_down_go_round_and_the_highlight_starts_on_the_page_the_window_is_on() {
    assert_eq!(palette::step(0, -1, 9), 8);
    assert_eq!(palette::step(8, 1, 9), 0);
    assert_eq!(palette::step(3, 2, 9), 5);
    assert_eq!(palette::step(0, 1, 0), 0, "no rows");
    let all = palette::matches("");
    assert_eq!(Page::ALL.map(|page| palette::start(&all, page)), [0, 1, 2, 3]);
    // A list without the page starts at its first row.
    assert_eq!(palette::start(&palette::matches("git"), Page::Home), 0);
}

#[test]
fn the_key_caps_are_the_keys_name_split_at_each_dash() {
    let caps = |name: &str| palette::key_caps(&KeyCombo::parse(name).unwrap());
    assert_eq!(caps("ctrl-p"), ["Ctrl", "P"]);
    assert_eq!(caps("alt-shift-f2"), ["Alt", "Shift", "F2"]);
    assert_eq!(caps("ctrl-alt-1"), ["Ctrl", "Alt", "1"]);
    assert_eq!(caps("f12"), ["F12"]);
}

#[test]
fn the_palette_key_matches_its_letter_digit_or_f_key_with_exactly_its_modifiers() {
    let combo = |name: &str| KeyCombo::parse(name).unwrap();
    let (ctrl, alt, shift) = (Modifiers::CTRL, Modifiers::ALT, Modifiers::SHIFT);
    // Letters.
    assert!(palette::is_key(&combo("ctrl-p"), Key::P, ctrl));
    assert!(!palette::is_key(&combo("ctrl-p"), Key::P, Modifiers::NONE), "P alone");
    assert!(!palette::is_key(&combo("ctrl-p"), Key::P, ctrl | shift), "Ctrl-Shift-P is another key");
    assert!(!palette::is_key(&combo("ctrl-p"), Key::P, ctrl | alt));
    assert!(!palette::is_key(&combo("ctrl-p"), Key::O, ctrl));
    assert!(palette::is_key(&combo("ctrl-shift-k"), Key::K, ctrl | shift));
    assert!(!palette::is_key(&combo("ctrl-shift-k"), Key::K, ctrl));
    assert!(palette::is_key(&combo("alt-g"), Key::G, alt));
    assert!(!palette::is_key(&combo("ctrl-p"), Key::P, Modifiers::MAC_CMD | ctrl), "Cmd is part of no palette key");
    // Digits.
    assert!(palette::is_key(&combo("ctrl-alt-1"), Key::Num1, ctrl | alt));
    assert!(!palette::is_key(&combo("ctrl-alt-1"), Key::Num1, ctrl));
    assert!(!palette::is_key(&combo("ctrl-alt-1"), Key::Num2, ctrl | alt));
    // F-keys, alone or with modifiers.
    assert!(palette::is_key(&combo("f2"), Key::F2, Modifiers::NONE));
    assert!(!palette::is_key(&combo("f2"), Key::F2, shift));
    assert!(!palette::is_key(&combo("f2"), Key::F12, Modifiers::NONE));
    assert!(palette::is_key(&combo("alt-shift-f12"), Key::F12, alt | shift));
    assert!(!palette::is_key(&combo("alt-shift-f12"), Key::F12, alt));
}

#[test]
fn the_palette_lies_at_the_top_centre_under_the_top_row_and_fits_every_place() {
    for size in [WINDOW, MIN_WINDOW, [1000.0, 640.0]] {
        let window = Rect::from_min_size(Pos2::ZERO, vec2(size[0], size[1]));
        let places = palette::places(window);
        let what = format!("{size:?}");
        assert!(window.contains_rect(places.pane), "{what}: the pane leaves the window");
        assert_eq!(places.pane.width(), PALETTE_WIDTH, "{what}: the plan's width");
        assert_eq!(places.pane.center().x, window.center().x, "{what}: not centred");
        assert_eq!(places.pane.top(), INSET + BAR_HEIGHT + INSET, "{what}: not right under the top row");
        assert!(places.pane.bottom() <= window.bottom() - DIALOG_MARGIN, "{what}: the pane leaves the room");
        for sidebar in [true, false] {
            let layout = crate::shell::layout(window.size(), sidebar, false);
            assert!(!places.pane.intersects(layout.captions), "{what}: the pane meets the window's buttons");
        }
        // The field at the top, then a row for every place, one under another, all inside the pane.
        assert!(places.pane.contains_rect(places.field), "{what}");
        assert_eq!(places.rows.len(), palette::spots().len(), "{what}: not every place has its row");
        let mut above = places.field.bottom();
        for row in &places.rows {
            assert!(places.pane.contains_rect(*row) && row.top() >= above, "{what}: {row:?}");
            above = row.bottom();
        }
    }
    // A window too low for every row shows those that fit, none cut.
    let low = palette::places(Rect::from_min_size(Pos2::ZERO, vec2(960.0, 300.0)));
    assert!(!low.rows.is_empty() && low.rows.len() < palette::spots().len());
    assert!(low.rows.iter().all(|row| low.pane.contains_rect(*row)));
}

#[test]
fn the_palette_key_opens_and_closes_it_and_a_held_key_acts_once() {
    let mut window = demo_window();
    let before = page_state(&window);
    ctrl_p(&mut window);
    assert_eq!(window.pages.panels.open(), Some(Panel::Palette));
    assert!(shows_palette(&window), "Ctrl-P drew no palette");
    assert_eq!(focused(&window), Some(palette::field_id()), "the field has not the keyboard");
    // It opens on every place, the page the window is on highlighted.
    assert_eq!(rows_shown(&window).len(), palette::spots().len());
    assert_eq!(window.pages.panels.palette_state().highlight(), Some(1), "Repositories is not highlighted");
    // The same key closes it.
    ctrl_p(&mut window);
    assert_eq!(window.pages.panels.open(), None, "Ctrl-P did not close it");
    // Held: it opens once, and its repeats neither close it nor open it again.
    let held = |repeat| Event::Key { key: Key::P, physical_key: None, pressed: true, repeat, modifiers: Modifiers::CTRL };
    window.frame(0.6, vec![held(false)]);
    for _ in 0..6 {
        window.frame(0.03, vec![held(true)]);
        assert_eq!(window.pages.panels.open(), Some(Panel::Palette), "a repeat closed it");
    }
    window.frame(0.01, vec![Event::Key { key: Key::P, physical_key: None, pressed: false, repeat: false, modifiers: Modifiers::CTRL }]);
    ctrl_p(&mut window);
    assert_eq!(window.pages.panels.open(), None);
    assert_eq!(page_state(&window), before, "the key reached the page");
}

#[test]
fn a_changed_palette_key_opens_it_and_ctrl_p_then_does_nothing() {
    let mut window = window_with_key("ctrl-k");
    ctrl_p(&mut window);
    assert_eq!(window.pages.panels.open(), None, "Ctrl-P opened it, though the key is Ctrl-K");
    press_combo(&mut window, Key::K, Modifiers::CTRL);
    assert_eq!(window.pages.panels.open(), Some(Panel::Palette));
    press_combo(&mut window, Key::K, Modifiers::CTRL);
    assert_eq!(window.pages.panels.open(), None);
    let mut window = window_with_key("f2");
    press_combo(&mut window, Key::F2, Modifiers::NONE);
    assert_eq!(window.pages.panels.open(), Some(Panel::Palette), "F2 did not open it");
    // Under a settings file with a mistake, the default.
    let mut window = Running::new(false, true, Session::Broken(demo::BROKEN_SETTINGS.to_owned()));
    window.frame(0.0, Vec::new());
    ctrl_p(&mut window);
    assert_eq!(window.pages.panels.open(), Some(Panel::Palette), "the default key does not open it over a broken file");
    assert!(shows_palette(&window));
}

#[test]
fn the_sidebars_row_and_homes_field_open_it_and_typing_on_home_does_not() {
    let mut window = demo_window();
    window.click(foot_row(&window, Foot::Palette).center(), 0.01);
    window.frame(0.01, Vec::new());
    assert_eq!(window.pages.panels.open(), Some(Panel::Palette), "the sidebar's row opened nothing");
    assert!(shows_palette(&window));
    press(&mut window, Key::Escape, None);
    window.frame(0.01, Vec::new());
    assert_eq!(window.pages.panels.open(), None);
    // Home: typing opens nothing; a press on the field does, with the page highlighted.
    window.pages.page = Page::Home;
    window.frame(0.6, Vec::new());
    window.frame(0.1, Vec::new());
    type_text(&mut window, "repo");
    assert_eq!(window.pages.panels.open(), None, "typing on Home opened the palette");
    let field = home_field(&window);
    for words in [HINT, "Ctrl", "P"] {
        assert!(window.ink(words).is_some_and(|(at, _)| field.contains(at)), "{words} is not in Home's field");
    }
    window.click(field.center(), 0.6);
    window.frame(0.01, Vec::new());
    assert_eq!(window.pages.panels.open(), Some(Panel::Palette), "Home's field opened nothing");
    assert_eq!(window.pages.panels.palette_state().highlight(), Some(0), "Home is not highlighted");
    assert_eq!(window.pages.panels.palette_state().text, "", "what was typed on Home went into the palette");
}

#[test]
fn homes_field_shows_a_changed_key_as_its_caps() {
    let mut window = window_with_key("alt-shift-f2");
    window.pages.page = Page::Home;
    window.frame(0.6, Vec::new());
    window.frame(0.1, Vec::new());
    let field = home_field(&window);
    for words in ["Alt", "Shift", "F2"] {
        assert!(window.ink(words).is_some_and(|(at, _)| field.contains(at)), "{words} is not in Home's field");
    }
    assert!(window.ink("Ctrl").is_none());
}

#[test]
fn homes_field_is_the_drawings_at_the_top_rows_right_end() {
    // "Home" in the title's face is about 45 points wide; 60 leaves room to spare.
    let title = 60.0;
    for (size, sidebar) in [(WINDOW, true), (MIN_WINDOW, true), (MIN_WINDOW, false)] {
        let layout = crate::shell::layout(vec2(size[0], size[1]), sidebar, false);
        let room = crate::shell::action_room(&layout, title);
        let field = home_screen::go_field(&layout, title).unwrap_or_else(|| panic!("{size:?}: no field"));
        assert_eq!(field.size(), vec2(crate::theme::FIELD_WIDTH, BAR_HEIGHT), "{size:?}: the drawing's 280 by 36");
        assert_eq!(field.right(), layout.actions.right(), "{size:?}: not at the right end");
        assert!(room.contains_rect(field) && !field.intersects(layout.captions), "{size:?}");
        assert!(field.left() >= layout.title.left() + title, "{size:?}: the field lies over the title");
    }
    // Where the row has no room, there is no field.
    let narrow = crate::shell::layout(vec2(560.0, 600.0), true, false);
    assert_eq!(home_screen::go_field(&narrow, title), None);
}

#[test]
fn in_a_narrow_field_long_key_caps_take_the_words_room_then_the_icons() {
    use crate::theme::{FIELD_MIN_WIDTH, FIELD_WIDTH, GO_FIELD_GAP, GO_FIELD_PAD, ICON};
    let parts_in = |width: f32, caps: &[f32]| {
        let rect = Rect::from_min_size(Pos2::new(100.0, 10.0), vec2(width, BAR_HEIGHT));
        (rect, home_screen::go_field_parts(rect, rect.center().y, caps))
    };
    // Ctrl-P at the drawing's width: the icon, the words, then the caps at the right end, nothing overlapping.
    let (rect, parts) = parts_in(FIELD_WIDTH, &[34.0, 19.0]);
    let (icon, words) = (parts.icon.expect("no icon"), parts.words.expect("no words"));
    assert_eq!(icon.x, rect.left() + GO_FIELD_PAD[0] + ICON / 2.0);
    assert_eq!(parts.caps.last().unwrap().right(), rect.right() - GO_FIELD_PAD[1]);
    assert_eq!(parts.caps[1].left() - parts.caps[0].right(), GO_FIELD_GAP);
    assert!(words.left() > icon.x + ICON / 2.0 && words.right() + GO_FIELD_GAP <= parts.caps[0].left() + 1e-3);
    // Ctrl-Alt-Shift-F12 in the narrowest field: the caps reach past the words and the icon, so neither is drawn, and
    // every cap stays inside the field.
    let (rect, parts) = parts_in(FIELD_MIN_WIDTH, &[34.0, 30.0, 40.0, 30.0]);
    assert_eq!((parts.icon, parts.words), (None, None), "the words or the icon lie under the caps");
    assert!(parts.caps.iter().all(|cap| rect.contains_rect(*cap)), "a cap leaves the field");
    // Caps that leave the icon its room but not the words: the icon only.
    let room = FIELD_MIN_WIDTH - GO_FIELD_PAD[1] - (GO_FIELD_PAD[0] + ICON + GO_FIELD_GAP / 2.0) - 3.0 * GO_FIELD_GAP;
    let (_, parts) = parts_in(FIELD_MIN_WIDTH, &[room / 3.0, room / 3.0, room / 3.0]);
    assert!(parts.icon.is_some() && parts.words.is_none(), "{parts:?}");
}

#[test]
fn typing_filters_the_arrows_go_round_and_enter_goes_to_the_highlighted_place() {
    let mut window = demo_window();
    ctrl_p(&mut window);
    let before = page_state(&window);
    // Typing narrows the list; the highlight goes to the first match.
    type_text(&mut window, "up");
    assert_eq!(rows_shown(&window), ["Last update", "Updating"]);
    assert_eq!(window.pages.panels.palette_state().highlight(), Some(0));
    // Down twice goes round to the first, Up once to the last.
    press(&mut window, Key::ArrowDown, None);
    press(&mut window, Key::ArrowDown, None);
    assert_eq!(window.pages.panels.palette_state().highlight(), Some(0));
    press(&mut window, Key::ArrowUp, None);
    assert_eq!(window.pages.panels.palette_state().highlight(), Some(1));
    // Enter on Updating opens Settings there, in the palette's place.
    press(&mut window, Key::Enter, None);
    window.frame(0.01, Vec::new());
    assert_eq!(window.pages.panels.open(), Some(Panel::Settings(Category::Updating)));
    assert!(shows_settings(&window));
    assert_eq!(window.pages.page, Page::Repositories);
    // Again, to a page: the palette closes and the page shows.
    press(&mut window, Key::Escape, None);
    window.frame(0.01, Vec::new());
    ctrl_p(&mut window);
    type_text(&mut window, "queue");
    press(&mut window, Key::Enter, None);
    window.frame(0.01, Vec::new());
    assert_eq!((window.pages.panels.open(), window.pages.page), (None, Page::Queue));
    assert!(!crate::overlay::is_open(&window.ctx), "the overlay stayed open");
    // Nothing that matches: the sentence, and Enter goes nowhere.
    ctrl_p(&mut window);
    type_text(&mut window, "zzz");
    assert!(window.ink(NOTHING).is_some(), "no sentence when nothing matches");
    assert_eq!(rows_shown(&window), [] as [String; 0]);
    press(&mut window, Key::Enter, None);
    assert_eq!((window.pages.panels.open(), window.pages.page), (Some(Panel::Palette), Page::Queue));
    window.pages.page = Page::Repositories;
    press(&mut window, Key::Escape, None);
    window.frame(0.01, Vec::new());
    assert_eq!(page_state(&window), before, "a key reached the page");
}

#[test]
fn a_click_on_a_row_goes_and_one_on_the_scrim_closes() {
    let mut window = demo_window();
    ctrl_p(&mut window);
    let places = palette_places(&window);
    // The scrim beside the pane closes it, and nothing under it is reached.
    let before = page_state(&window);
    window.click(Pos2::new(places.pane.right() + 40.0, places.pane.bottom() - 10.0), 0.6);
    window.frame(0.01, Vec::new());
    assert_eq!(window.pages.panels.open(), None, "the scrim did not close it");
    assert_eq!(page_state(&window), before, "the scrim's click reached the page");
    // A click on "Last update" goes there.
    ctrl_p(&mut window);
    window.click(places.rows[3].center(), 0.6);
    window.frame(0.01, Vec::new());
    assert_eq!((window.pages.panels.open(), window.pages.page), (None, Page::LastUpdate));
    // A click on "Help" opens Help, and one on "Version" Settings on DevAssist.
    ctrl_p(&mut window);
    window.click(places.rows[8].center(), 0.6);
    window.frame(0.01, Vec::new());
    assert_eq!(window.pages.panels.open(), Some(Panel::Help));
    window.pages.panels.close();
    window.frame(0.6, Vec::new());
    ctrl_p(&mut window);
    window.click(places.rows[9].center(), 0.6);
    window.frame(0.01, Vec::new());
    assert_eq!(window.pages.panels.open(), Some(Panel::Settings(Category::DevAssist)));
}

#[test]
fn nothing_typed_in_the_palette_reaches_the_page_and_comma_and_question_mark_are_text() {
    let mut window = demo_window();
    ctrl_p(&mut window);
    let before = page_state(&window);
    // The page's own keys, typed into the field: each is text there, none acts on the page.
    for (key, text) in [(Key::J, "j"), (Key::Space, " "), (Key::Slash, "/"), (Key::A, "a"), (Key::M, "m"), (Key::L, "l")] {
        press(&mut window, key, Some(text));
    }
    press(&mut window, Key::Comma, Some(","));
    press(&mut window, Key::Questionmark, Some("?"));
    assert_eq!(window.pages.panels.palette_state().text, "j /aml,?");
    assert_eq!(window.pages.panels.open(), Some(Panel::Palette), "a , or a ? took the palette away");
    assert_eq!(page_state(&window), before, "a key reached the page");
    let repos = window.session.repos().unwrap();
    assert!(dialogs::which(repos).is_none() && repos.job.is_none(), "a key opened something under the palette");
    // Backspace and Tab stay in the field.
    press(&mut window, Key::Backspace, None);
    press(&mut window, Key::Tab, None);
    assert_eq!(window.pages.panels.palette_state().text, "j /aml,");
    assert_eq!(focused(&window), Some(palette::field_id()));
    // While a field of the page has the keyboard, the palette key is that field's (it types nothing there).
    press(&mut window, Key::Escape, None);
    window.frame(0.01, Vec::new());
    press(&mut window, Key::Slash, Some("/"));
    ctrl_p(&mut window);
    assert_eq!(window.pages.panels.open(), None, "the palette key acted while the filter had the keyboard");
}

#[test]
fn over_settings_it_takes_settings_place_and_a_half_typed_field_is_settled() {
    // While the field has the keyboard, the palette key is not heard.
    let mut window = window_on(Category::Updating);
    into_interval(&mut window);
    type_text(&mut window, "15");
    ctrl_p(&mut window);
    assert_eq!(window.pages.panels.open(), Some(Panel::Settings(Category::Updating)), "the key acted in a field of Settings");
    // A field that kept its text when the window lost its focus: the palette takes Settings' place, and the field is
    // settled as a change of category settles it (a right value saved, a wrong one dropped).
    let default = devassist_core::config::DEFAULT_WATCH_INTERVAL;
    for (typed, saved) in [("12", 12), ("0", default)] {
        let mut window = window_on(Category::Updating);
        into_interval(&mut window);
        type_text(&mut window, typed);
        window.frame(0.01, vec![Event::WindowFocused(false)]);
        window.frame(0.01, vec![Event::WindowFocused(true)]);
        window.frame(0.01, Vec::new());
        assert_eq!(window.pages.panels.updating.text, typed, "{typed}: the field lost its text");
        ctrl_p(&mut window);
        assert_eq!(window.pages.panels.open(), Some(Panel::Palette), "{typed}");
        assert!(shows_palette(&window) && !shows_settings(&window), "{typed}");
        assert_eq!(window.session.repos().unwrap().watch_interval, saved, "{typed}: not settled");
        assert!(!window.pages.panels.updating.editing, "{typed}: the field kept its draft under the palette");
    }
}

#[test]
fn it_never_opens_over_a_dialog_of_the_core_and_a_dialog_takes_it_away() {
    let mut window = demo_window();
    window.session.repos_mut().unwrap().open_group_prompt();
    window.frame(0.01, Vec::new());
    window.frame(0.01, Vec::new());
    ctrl_p(&mut window);
    assert_eq!(window.pages.panels.open(), None, "the palette opened over a dialog");
    window.session.repos_mut().unwrap().close_group();
    window.frame(0.6, Vec::new());
    window.frame(0.1, Vec::new());
    ctrl_p(&mut window);
    assert_eq!(window.pages.panels.open(), Some(Panel::Palette));
    window.session.repos_mut().unwrap().open_group_prompt();
    window.frame(0.01, Vec::new());
    window.frame(0.01, Vec::new());
    assert_eq!(window.pages.panels.open(), None, "the palette stayed open under a dialog");
}

#[test]
fn an_idle_palette_asks_for_no_frame_and_typing_never_bakes() {
    let mut window = Running::new(true, true, Session::demo(demo::repos()));
    window.frame(0.0, Vec::new());
    ctrl_p(&mut window);
    for after in [0.5, 0.5, 0.5, 0.5] {
        window.frame(after, Vec::new());
    }
    assert!(shows_palette(&window));
    // Its field has the keyboard: its caret does not blink, so no frame is asked for later either.
    assert_eq!(focused(&window), Some(palette::field_id()));
    assert!(!window.repaint && window.delay == std::time::Duration::MAX, "the palette at rest asks for frames: {:?}", window.delay);
    let counts = window.baker.counts();
    for (key, text) in [(Key::U, "u"), (Key::P, "p"), (Key::Z, "z"), (Key::Backspace, ""), (Key::ArrowDown, "")] {
        let text = (!text.is_empty()).then_some(text);
        press(&mut window, key, text);
        assert_eq!(window.baker.counts(), counts, "typing {key:?} baked");
    }
    for after in [0.5, 0.5, 0.5] {
        window.frame(after, Vec::new());
    }
    assert_eq!(window.baker.counts(), counts, "the palette baked at rest");
    assert!(!window.repaint && window.delay == std::time::Duration::MAX, "the palette asks for frames after typing: {:?}", window.delay);
}

#[test]
fn a_focused_field_at_rest_asks_for_no_frame_later_and_homes_field_neither() {
    // The caret does not blink anywhere in the window: the Repositories filter with the keyboard, at rest, asks for
    // nothing, at once or later.
    let mut window = Running::new(true, true, Session::demo(demo::repos()));
    window.frame(0.0, Vec::new());
    press(&mut window, Key::Slash, Some("/"));
    for after in [0.5, 0.5, 0.5, 0.5] {
        window.frame(after, Vec::new());
    }
    assert_eq!(focused(&window), Some(crate::repos_screen::filter_id()), "the filter has not the keyboard");
    assert!(!window.repaint && window.delay == std::time::Duration::MAX, "the focused filter at rest asks for frames: {:?}", window.delay);
    // Home with its "Go to a tool" field, nothing fetched (so no clock of the fetch), at rest and with the pointer
    // resting on the field: no frame at once, none later.
    let mut unfetched = devassist_core::repos::state::Repos::offline(devassist_core::repos::state::testing::test_settings());
    unfetched.hold_work();
    let mut window = Running::new(true, true, Session::demo(unfetched));
    window.pages.page = Page::Home;
    for after in [0.0, 0.01, 0.5, 0.5, 0.5] {
        window.frame(after, Vec::new());
    }
    let field = home_field(&window);
    assert!(!window.repaint && window.delay == std::time::Duration::MAX, "Home's field at rest asks for frames: {:?}", window.delay);
    window.frame(0.01, vec![Event::PointerMoved(field.center())]);
    for after in [0.5, 0.5, 0.5] {
        window.frame(after, Vec::new());
    }
    assert!(!window.repaint && window.delay == std::time::Duration::MAX, "Home's field hovered at rest asks for frames: {:?}", window.delay);
}

#[test]
fn in_a_low_window_the_highlight_moved_past_the_last_row_shown_is_drawn() {
    // A window 300 high shows only a few rows: Down past the last one shown scrolls the list, and the highlighted
    // place is drawn, whole, inside the pane.
    let mut window = demo_window();
    window.size = vec2(960.0, 300.0);
    window.frame(0.5, Vec::new());
    window.frame(0.5, Vec::new());
    ctrl_p(&mut window);
    let places = palette_places(&window);
    let shown = places.rows.len();
    assert!(shown < palette::spots().len(), "every row fits a window 300 high: {shown}");
    let spots = palette::spots();
    // It opens on Repositories (the second row); Down until the highlight is the last place.
    for _ in 1..spots.len() - 1 {
        press(&mut window, Key::ArrowDown, None);
        let at = window.pages.panels.palette_state().highlight().unwrap();
        let name = spots[palette::matches("")[at]].name;
        let drawn = window.ink(name).map(|(at, _)| at);
        assert!(drawn.is_some_and(|at| places.pane.contains(at)), "{name}, highlighted, is not drawn in the pane");
    }
    let last = spots.last().unwrap().name;
    assert_eq!(rows_shown(&window).last().map(String::as_str), Some(last), "the last place is not the last row shown");
    assert!(!rows_shown(&window).contains(&"Home".to_owned()), "the first place is still shown though the list scrolled");
    // Down once more goes round to the first: the list scrolls back to the top.
    press(&mut window, Key::ArrowDown, None);
    assert_eq!(rows_shown(&window).first().map(String::as_str), Some("Home"));
}

#[test]
fn the_demo_walks_the_palette_and_nothing_is_reached() {
    // The tests that run git on real checkouts take turns with this one: the counts are the whole process's.
    let _live = crate::session::tests::live_git();
    let before = demo::tests::reached_now();
    let mut window = demo_window();
    // Every way in: the key, the sidebar's row, Home's field; every way out and on: Esc, the key, the scrim, a row,
    // Enter on a page, on a category and on "Version".
    ctrl_p(&mut window);
    press(&mut window, Key::Escape, None);
    window.click(foot_row(&window, Foot::Palette).center(), 0.6);
    window.frame(0.01, Vec::new());
    ctrl_p(&mut window);
    window.pages.page = Page::Home;
    window.frame(0.6, Vec::new());
    window.click(home_field(&window).center(), 0.6);
    window.frame(0.01, Vec::new());
    let places = palette_places(&window);
    window.click(Pos2::new(places.pane.right() + 40.0, places.pane.bottom() - 10.0), 0.6);
    window.frame(0.01, Vec::new());
    for row in &places.rows {
        ctrl_p(&mut window);
        window.click(row.center(), 0.6);
        window.frame(0.01, Vec::new());
        window.pages.panels.close();
        window.frame(0.6, Vec::new());
    }
    for filter in ["home", "github", "version", "zzz"] {
        ctrl_p(&mut window);
        type_text(&mut window, filter);
        press(&mut window, Key::ArrowDown, None);
        press(&mut window, Key::ArrowUp, None);
        press(&mut window, Key::Enter, None);
        window.pages.panels.close();
        window.frame(0.6, Vec::new());
    }
    let repos = window.session.repos().unwrap();
    assert!(repos.work_held() && !repos.busy && repos.queue.is_empty(), "the demo's work is no longer held");
    assert!(!repos.config_path.exists(), "the demo wrote its settings");
    assert_eq!(demo::tests::reached_now(), before, "a program ran, the network was asked, or the disk read");
}

#[test]
fn a_demo_shown_with_the_palette_opens_it_and_reads_nothing() {
    let launch = crate::launch::Launch { demo: true, show: Some(demo::PALETTE.to_owned()), ..crate::launch::Launch::default() };
    let panels = Panels::for_launch(&launch);
    assert_eq!(panels.open(), Some(Panel::Palette));
    assert_eq!(*panels.reload(), Reload::Held);
    let session = Session::start(Err("ignored in a demo".into()), &launch);
    assert!(session.is_demo() && !session.has_player(), "a picture of the palette stands still");
}
