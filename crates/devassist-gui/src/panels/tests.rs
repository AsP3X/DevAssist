use egui::{Event, Key, Modifiers, Pos2, Rect, pos2, vec2};

use super::settings::{OPEN_FILE, READ_AGAIN, SAVED, TITLE};
use super::*;
use crate::app::tests::Running;
use crate::demo;
use crate::shell::{self, Foot, Page};
use crate::theme::{MIN_WINDOW, SETTINGS_CATEGORIES, SETTINGS_SIZE, WINDOW};

/// The window of `size`.
fn window_of(size: [f32; 2]) -> Rect {
    Rect::from_min_size(Pos2::ZERO, vec2(size[0], size[1]))
}

#[test]
fn the_frames_places_stay_inside_the_window_and_apart() {
    for size in [WINDOW, MIN_WINDOW] {
        let window = window_of(size);
        let places = places(window);
        let what = format!("{size:?}");
        assert!(window.contains_rect(places.pane), "{what}: the pane leaves the window");
        if size == WINDOW {
            assert_eq!(places.pane.size(), vec2(SETTINGS_SIZE[0], SETTINGS_SIZE[1]), "{what}: the drawing's size");
        } else {
            assert!(places.pane.width() < SETTINGS_SIZE[0] && places.pane.height() < SETTINGS_SIZE[1], "{what}: not smaller in a small window");
        }
        assert_eq!(places.pane.center().x, window.center().x, "{what}: not centred");
        if size == WINDOW {
            assert_eq!(places.pane.center(), window.center(), "{what}: not centred");
        }
        // The header across the top, the categories and the detail under it, side by side, filling the pane.
        assert_eq!((places.header.top(), places.header.height()), (places.pane.top(), crate::theme::SETTINGS_HEADER), "{what}");
        assert_eq!(places.categories.width(), SETTINGS_CATEGORIES, "{what}: the categories keep their width");
        assert_eq!(places.categories.top(), places.header.bottom(), "{what}");
        assert_eq!(places.detail.left(), places.categories.right(), "{what}");
        assert_eq!(
            (places.categories.bottom(), places.detail.bottom(), places.detail.right()),
            (places.pane.bottom(), places.pane.bottom(), places.pane.right())
        );
        assert!(places.header.contains_rect(places.close) && places.header.contains_rect(places.title), "{what}: the header's parts");
        assert!(places.title.right() < places.close.left(), "{what}: the title runs into the close button");
        assert!(places.detail.contains_rect(places.content) && places.content.is_positive(), "{what}: the detail's content");
        // The rows, one under another, and the file's row at the foot, all inside the column and apart.
        let mut rows: Vec<Rect> = places.rows.to_vec();
        rows.push(places.file);
        for (index, row) in rows.iter().enumerate() {
            assert!(places.categories.contains_rect(*row), "{what}: row {index} leaves the column");
            for other in &rows[index + 1..] {
                assert!(!row.intersects(*other) || row.bottom() <= other.top(), "{what}: row {index} overlaps another");
                assert!(row.bottom() <= other.top(), "{what}: row {index} is not above the next");
            }
        }
    }
}

#[test]
fn the_pane_lies_under_the_top_row_and_its_window_buttons() {
    use crate::theme::{BAR_HEIGHT, DIALOG_MARGIN, INSET};
    for size in [WINDOW, MIN_WINDOW, [1000.0, 640.0], [960.0, 680.0]] {
        let window = window_of(size);
        let pane = places(window).pane;
        let what = format!("{size:?}");
        // The top row stays pressable above an overlay across its own band: the window's buttons and its drag area.
        let band = Rect::from_min_max(Pos2::ZERO, pos2(window.right(), INSET + BAR_HEIGHT));
        for sidebar in [true, false] {
            let captions = shell::layout(window.size(), sidebar, false).captions;
            assert!(!pane.intersects(captions), "{what}: the pane meets the window's buttons");
        }
        assert!(!pane.intersects(band), "{what}: the pane meets the top row's band");
        assert!(pane.top() >= INSET + BAR_HEIGHT + INSET, "{what}: the pane is higher than the top row and the inset");
        assert!(pane.bottom() <= window.bottom() - DIALOG_MARGIN && pane.is_positive(), "{what}: the pane leaves the room under the top row");
    }
}

/// The bottom of the page's panel in `window`, as the shell lays it out (the same with or without the sidebar and the
/// toolbar), and the status bar's top.
fn panel_and_status(window: Rect) -> (f32, f32) {
    let mut bottoms = Vec::new();
    for (sidebar, toolbar) in [(true, false), (false, false), (true, true), (false, true)] {
        let layout = shell::layout(window.size(), sidebar, toolbar);
        bottoms.push((layout.panel.bottom(), layout.status.top()));
    }
    assert!(bottoms.windows(2).all(|pair| pair[0] == pair[1]), "the panel's bottom or the status bar moves with the sidebar or toolbar");
    bottoms[0]
}

#[test]
fn settings_never_lies_over_the_status_bar() {
    for size in [MIN_WINDOW, [960.0, 640.0], [1280.0, 720.0], WINDOW] {
        let window = window_of(size);
        let (panel, status) = panel_and_status(window);
        let pane = places(window).pane;
        assert!(pane.bottom() <= status, "{size:?}: over the status bar");
        // Nor over the bare wallpaper between the panel and the status bar: it keeps the inset above the panel's bottom.
        assert!(pane.bottom() <= panel - crate::theme::INSET, "{size:?}: not the inset above the panel's bottom");
    }
    // The lowest window: the pane ends exactly there, its height cut.
    let window = window_of(MIN_WINDOW);
    assert_eq!(places(window).pane.bottom(), panel_and_status(window).0 - crate::theme::INSET);
}

#[test]
fn settings_moves_with_a_window_that_does_not_start_at_the_top_left() {
    // In the lowest window both cuts move the pane: the top row's inset and the panel's bottom. A window moved down
    // and right puts every part of Settings in the same place relative to it.
    let shift = vec2(20.0, 30.0);
    let at_zero = places(window_of(MIN_WINDOW));
    let moved = places(window_of(MIN_WINDOW).translate(shift));
    let parts = |at: &Places| [at.pane, at.header, at.title, at.close, at.categories, at.file, at.detail, at.content];
    for (index, (zero, moved)) in parts(&at_zero).into_iter().zip(parts(&moved)).enumerate() {
        assert_eq!(moved, zero.translate(shift), "part {index} does not move with the window");
    }
    for (index, (zero, moved)) in at_zero.rows.into_iter().zip(moved.rows).enumerate() {
        assert_eq!(moved, zero.translate(shift), "category row {index} does not move with the window");
    }
}

#[test]
fn settings_keeps_the_drawings_size_where_the_window_has_room_above_the_status_bar() {
    assert_eq!(places(window_of([1280.0, 720.0])).pane.size(), vec2(SETTINGS_SIZE[0], SETTINGS_SIZE[1]));
    // And its place: where a dialog of the drawing's size stands, as before.
    for size in [[1280.0, 720.0], WINDOW] {
        let window = window_of(size);
        assert_eq!(places(window).pane, crate::overlay::dialog_rect(window, vec2(SETTINGS_SIZE[0], SETTINGS_SIZE[1])), "{size:?}");
    }
}

/// Whether `control`, where it stands unscrolled, lies across inside `seen` (the detail under its header's line, what
/// is drawn of it), and some scroll from 0 to `most` brings it wholly into `seen`'s height.
fn reachable(control: Rect, seen: Rect, most: f32) -> bool {
    let across = control.left() >= seen.left() - 1e-3 && control.right() <= seen.right() + 1e-3;
    // The least scroll that shows its bottom, and the most that still shows its top.
    let least = (control.bottom() - seen.bottom()).max(0.0);
    let latest = (control.top() - seen.top()).min(most);
    across && least <= latest + 1e-3
}

/// `window` made the lowest window, a frame later, its detail not scrolled.
fn lowest(window: &mut Running) {
    window.size = vec2(MIN_WINDOW[0], MIN_WINDOW[1]);
    window.frame(0.1, Vec::new());
    assert_eq!(window.pages.panels.scroll(), 0.0, "the detail is scrolled");
}

#[test]
fn every_row_of_every_category_can_be_reached_in_the_lowest_window() {
    let window = window_of(MIN_WINDOW);
    let at = places(window);
    let content = at.content;
    let (panel, _) = panel_and_status(window);
    // The categories, and "Open the settings file" at their foot, in the pane over the page's panel.
    for (index, row) in at.rows.iter().chain([&at.file]).enumerate() {
        assert!(at.categories.contains_rect(*row) && row.bottom() <= panel, "row {index} of the categories is cut off");
    }
    assert!(at.file.top() >= at.rows[3].bottom(), "the file's row is not under the categories");
    // What is drawn of the detail: under the header's line (Settings' own `view`).
    let seen = Rect::from_min_max(pos2(at.detail.left(), at.detail.top() + crate::theme::HAIRLINE), at.detail.max);
    assert!(seen.bottom() <= panel, "the detail lies off the panel");
    // How far the detail scrolls: what does not fit of the content (each category's `steer`).
    let check = |what: &str, controls: &[Rect], height: f32| {
        let most = (height - content.height()).max(0.0);
        for (index, control) in controls.iter().enumerate() {
            assert!(reachable(*control, seen, most), "{what}: control {index} at {control:?} cannot be reached in {seen:?}, scrolling {most}");
        }
    };
    // The contrast test measures a switch's track (and a chosen tile's ring, and a progress bar) whole, wherever it is
    // drawn, even where the view cuts it. At the detail's first scroll and its last, one that is drawn must not reach
    // below what is seen (there it would lie off the pane's glass). Scrolled up, it may pass under the header's line:
    // that is still the pane's glass. `drawn` is the row it is drawn with (a row partly seen is drawn whole); `None`
    // for a detail that draws every control, cut to the view.
    let on_glass = Rect::from_min_max(pos2(seen.left(), at.pane.top()), seen.max);
    let track = |hit: Rect| Rect::from_center_size(hit.center(), vec2(crate::theme::SWITCH[0], crate::theme::SWITCH[1]));
    let whole = |what: &str, graphic: Rect, drawn: Option<Rect>| {
        if drawn.is_none_or(|drawn| drawn.intersects(seen)) {
            assert!(on_glass.contains_rect(graphic), "{what}: {graphic:?} is drawn but not wholly on the glass above {on_glass:?}");
        }
    };

    // Appearance: its tiles and its two switches.
    let appearance = appearance::places(content, 0.0);
    let mut controls: Vec<Rect> = appearance.themes.iter().chain(&appearance.backdrops).map(appearance::Tile::whole).collect();
    controls.extend([appearance.time_switch, appearance.blur_switch]);
    check("Appearance", &controls, appearance.height);
    for scroll in [0.0, appearance::most_scroll(content)] {
        let at = appearance::places(content, scroll);
        let what = format!("Appearance at scroll {scroll}");
        whole(&what, track(at.time_switch), Some(at.backdrop_heading));
        whole(&what, track(at.blur_switch), Some(at.foot));
        for tile in at.themes.iter().chain(&at.backdrops) {
            whole(&what, tile.picture, Some(tile.whole()));
        }
    }

    // GitHub: the chips and "+" of both lists, the choice and the switch.
    let mut github = window_on(Category::GitHub);
    lowest(&mut github);
    let at = github_places(&github);
    let mut controls: Vec<Rect> = at.accounts.chips.iter().chain(&at.pinned.chips).copied().collect();
    controls.extend([at.accounts.add, at.pinned.add, at.choice, at.switch]);
    check("GitHub", &controls, at.height);
    for scroll in [0.0, (at.height - content.height()).max(0.0)] {
        whole(&format!("GitHub at scroll {scroll}"), track(at.switch).translate(vec2(0.0, -scroll)), None);
    }

    // Updating: its field.
    let mut updating = window_on(Category::Updating);
    lowest(&mut updating);
    let at = updating_places(&updating);
    check("Updating", &[at.line.control], at.height);

    // DevAssist, in every state of its card: the card's buttons, the switch, the field and "Open the settings file".
    for (index, state) in every_state().into_iter().enumerate() {
        let what = format!("DevAssist, the card's state {index}");
        let mut devassist = devassist_window(state);
        lowest(&mut devassist);
        let at = devassist_places(&devassist);
        let mut controls: Vec<Rect> = at.card.buttons.iter().map(|(rect, ..)| *rect).collect();
        controls.extend([at.switch, at.field, at.open]);
        check(&what, &controls, at.height);
        // The switch, and the card's progress bar while it installs.
        let mut graphics = vec![track(at.switch)];
        graphics.extend(at.card.bar.map(|(rect, _)| rect));
        for scroll in [0.0, (at.height - content.height()).max(0.0)] {
            for graphic in &graphics {
                whole(&format!("{what} at scroll {scroll}"), graphic.translate(vec2(0.0, -scroll)), None);
            }
        }
    }

    // The broken file's mistake: its two buttons, under its words, with nothing to scroll.
    let mut broken = Running::new(false, true, Session::Broken(demo::BROKEN_SETTINGS.to_owned()));
    broken.pages.panels.ask(Panel::Settings(Category::Appearance));
    broken.frame(0.0, Vec::new());
    lowest(&mut broken);
    let (open, read) = super::settings::broken_buttons(&broken_plan(&broken)).expect("the mistake's buttons");
    check("The broken file", &[open, read], 0.0);
}

#[test]
fn a_category_steps_to_its_neighbours_kept_at_the_ends_or_round() {
    use Category::{Appearance, DevAssist, GitHub, Updating};
    assert_eq!(Category::ALL.map(Category::name), ["Appearance", "GitHub", "Updating", "DevAssist"]);
    assert_eq!(Appearance.step(1, false), GitHub);
    assert_eq!(Appearance.step(-1, false), Appearance);
    assert_eq!(DevAssist.step(1, false), DevAssist);
    assert_eq!(Updating.step(-2, false), Appearance);
    assert_eq!(DevAssist.step(1, true), Appearance);
    assert_eq!(Appearance.step(-1, true), DevAssist);
    assert_eq!(Category::ALL.map(Category::index), [0, 1, 2, 3]);
}

#[test]
fn settings_go_to_a_tool_and_help_can_be_asked_for() {
    let mut panels = Panels::default();
    panels.ask(Panel::Help);
    assert_eq!(panels.open(), Some(Panel::Help));
    panels.ask(Panel::Palette);
    assert_eq!(panels.open(), Some(Panel::Palette));
    // Help asked over the palette takes its place.
    panels.ask(Panel::Help);
    assert_eq!(panels.open(), Some(Panel::Help));
    panels.close();
    panels.ask(Panel::Settings(Category::Updating));
    assert_eq!(panels.open(), Some(Panel::Settings(Category::Updating)));
    panels.close();
    // Settings opens again on the category it showed last.
    assert_eq!(panels.settings(), Panel::Settings(Category::Updating));
    assert_eq!(*panels.reload(), Reload::Held, "a default reads no file");
}

#[test]
fn a_demo_shown_with_settings_opens_it_and_reads_nothing() {
    use crate::launch::Launch;
    let shown = |name: &str| Launch { demo: true, show: Some(name.to_owned()), ..Launch::default() };
    for name in demo::PANEL_SHOWS.into_iter().filter(|name| ![demo::PALETTE, demo::HELP].contains(name)) {
        let panels = Panels::for_launch(&shown(name));
        let category = match name {
            demo::SETTINGS_GITHUB => Category::GitHub,
            demo::SETTINGS_UPDATING => Category::Updating,
            demo::SETTINGS_DEVASSIST | demo::VERSION_AVAILABLE | demo::VERSION_INSTALLING | demo::VERSION_INSTALLED | demo::VERSION_FAILED => {
                Category::DevAssist
            }
            _ => Category::Appearance,
        };
        assert_eq!(panels.open(), Some(Panel::Settings(category)), "{name}");
        assert_eq!(*panels.reload(), Reload::Held, "{name}: a demo reads no file");
    }
    assert_eq!(Panels::for_launch(&shown(demo::SETTINGS)).open(), Some(Panel::Settings(Category::Appearance)));
    assert_eq!(Panels::for_launch(&shown(demo::SETTINGS_BROKEN)).open(), Some(Panel::Settings(Category::Appearance)));
    assert_eq!(Panels::for_launch(&shown("progress")).open(), None);
    // `--show palette` opens Go to a tool (`palette_tests`).
    assert_eq!(Panels::for_launch(&shown(demo::PALETTE)).open(), Some(Panel::Palette));
    let live = Launch { config: Some("c.toml".into()), ..Launch::default() };
    assert_eq!(*Panels::for_launch(&live).reload(), Reload::file("c.toml".into()));
    // The broken one has nothing loaded, and its mistake.
    let session = Session::start(Err("ignored in a demo".into()), &shown(demo::SETTINGS_BROKEN));
    assert!(matches!(&session, Session::Broken(message) if message == demo::BROKEN_SETTINGS));
    let session = Session::start(Err("ignored in a demo".into()), &shown(demo::SETTINGS));
    assert!(session.is_demo() && !session.has_player(), "a picture of Settings stands still");
}

/// A key pressed and let go in one frame, with `modifiers`, and the text it types.
pub(super) fn key_events(key: Key, modifiers: Modifiers, text: Option<&str>) -> Vec<Event> {
    let mut events = vec![Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers }];
    events.extend(text.map(|text| Event::Text(text.to_owned())));
    events.push(Event::Key { key, physical_key: None, pressed: false, repeat: false, modifiers });
    events
}

/// `key` pressed and let go without modifiers, over two frames.
pub(super) fn press(window: &mut Running, key: Key, text: Option<&str>) {
    window.frame(0.01, key_events(key, Modifiers::NONE, text));
    window.frame(0.01, Vec::new());
}

/// The demo's window at rest, motion off.
pub(super) fn demo_window() -> Running {
    let mut window = Running::new(false, true, Session::demo(demo::repos()));
    for after in [0.0, 0.1] {
        window.frame(after, Vec::new());
    }
    window
}

/// Where the sidebar's foot row `foot` is.
pub(super) fn foot_row(window: &Running, foot: Foot) -> Rect {
    shell::foot_rows(window.layout().sidebar).into_iter().find(|(at, _)| *at == foot).unwrap().1
}

/// Settings' places in `window`.
pub(super) fn settings_places(window: &Running) -> Places {
    places(Rect::from_min_size(Pos2::ZERO, window.size))
}

/// Whether `window`'s last frame showed Settings: its title on its glass.
pub(super) fn shows_settings(window: &Running) -> bool {
    window.ink(TITLE).is_some_and(|(at, _)| settings_places(window).header.contains(at))
}

/// What a key on the page under Settings would change: the highlight, the ticks, the sort and the filter.
pub(super) fn page_state(window: &Running) -> (Option<String>, Vec<String>, String, String) {
    let repos = window.session.repos().unwrap();
    (
        repos.selected.clone(),
        repos.marked.clone(),
        (repos.sort == devassist_core::repos::state::SortMode::Name).to_string(),
        repos.list_filter.clone(),
    )
}

#[test]
fn the_sidebars_settings_row_opens_it_and_esc_the_scrim_and_its_button_close_it() {
    let mut window = demo_window();
    assert!(!shows_settings(&window));
    // The row's press: its frame opens the overlay (its shield), the next draws Settings whole.
    window.click(foot_row(&window, Foot::Settings).center(), 0.01);
    assert_eq!(window.pages.panels.open(), Some(Panel::Settings(Category::Appearance)));
    window.frame(0.01, Vec::new());
    assert!(shows_settings(&window), "the row opened nothing");
    for words in [SAVED, "Appearance", "GitHub", "Updating", "DevAssist", OPEN_FILE] {
        assert!(window.ink(words).is_some(), "{words} is not drawn");
    }
    // Esc closes it.
    press(&mut window, Key::Escape, None);
    window.frame(0.01, Vec::new());
    assert!(window.pages.panels.open().is_none() && !shows_settings(&window), "Esc did not close it");
    // A click on the scrim beside it closes it, and does nothing on the page under it.
    let before = page_state(&window);
    // (Slower than a double click: a click on the row just after the one before would be the rest of that one.)
    window.click(foot_row(&window, Foot::Settings).center(), 0.6);
    window.frame(0.01, Vec::new());
    assert!(shows_settings(&window), "the row did not open it again");
    let places = settings_places(&window);
    let beside = pos2(f32::midpoint(window.layout().panel.right(), places.pane.right()), places.pane.center().y);
    window.click(beside, 0.6);
    window.frame(0.01, Vec::new());
    assert!(window.pages.panels.open().is_none(), "the scrim did not close it");
    assert_eq!(page_state(&window), before, "the scrim's click reached the page");
    // The round close button closes it.
    window.click(foot_row(&window, Foot::Settings).center(), 0.6);
    window.frame(0.01, Vec::new());
    window.click(settings_places(&window).close.center(), 0.6);
    window.frame(0.01, Vec::new());
    assert!(window.pages.panels.open().is_none(), "the close button did not close it");
    // "Help" opens Help (`help_tests`); "Go to a tool" opens the palette (`palette_tests`).
    window.click(foot_row(&window, Foot::Help).center(), 0.6);
    window.frame(0.01, Vec::new());
    assert_eq!(window.pages.panels.open(), Some(Panel::Help), "Help's row opened nothing");
}

#[test]
fn a_comma_opens_settings_on_every_page_but_not_while_a_field_has_the_keyboard() {
    for page in Page::ALL {
        let mut window = demo_window();
        window.pages.page = page;
        window.frame(0.5, Vec::new());
        window.frame(0.5, Vec::new());
        let before = page_state(&window);
        press(&mut window, Key::Comma, Some(","));
        assert!(shows_settings(&window), "{page:?}: , did not open Settings");
        assert_eq!(page_state(&window), before, "{page:?}: the , reached the page");
        // Held, its repeats do nothing more; a fresh one under Settings does nothing either.
        window.frame(0.01, vec![Event::Key { key: Key::Comma, physical_key: None, pressed: true, repeat: true, modifiers: Modifiers::NONE }]);
        press(&mut window, Key::Escape, None);
        window.frame(0.01, Vec::new());
        assert!(window.pages.panels.open().is_none(), "{page:?}");
    }
    // With Ctrl held it is no key.
    let mut window = demo_window();
    window.frame(0.01, key_events(Key::Comma, Modifiers::CTRL, Some(",")));
    window.frame(0.01, Vec::new());
    assert!(window.pages.panels.open().is_none(), "Ctrl-, opened Settings");
    // In the filter it is typed.
    let mut window = demo_window();
    press(&mut window, Key::Slash, Some("/"));
    press(&mut window, Key::Comma, Some(","));
    assert!(window.pages.panels.open().is_none(), "a , typed in the filter opened Settings");
    assert_eq!(window.session.repos().unwrap().list_filter, ",", "the , was not typed into the filter");
}

#[test]
fn up_down_and_ctrl_tab_change_the_category_and_no_key_reaches_the_page() {
    let mut window = demo_window();
    press(&mut window, Key::Comma, Some(","));
    let before = page_state(&window);
    let category = |window: &Running| match window.pages.panels.open() {
        Some(Panel::Settings(category)) => category,
        other => panic!("not Settings: {other:?}"),
    };
    press(&mut window, Key::ArrowDown, None);
    assert_eq!(category(&window), Category::GitHub);
    press(&mut window, Key::ArrowDown, None);
    press(&mut window, Key::ArrowDown, None);
    press(&mut window, Key::ArrowDown, None);
    assert_eq!(category(&window), Category::DevAssist, "Down goes past the last");
    window.frame(0.01, key_events(Key::Tab, Modifiers::CTRL, None));
    assert_eq!(category(&window), Category::Appearance, "Ctrl-Tab does not go round");
    window.frame(0.01, key_events(Key::Tab, Modifiers::CTRL | Modifiers::SHIFT, None));
    assert_eq!(category(&window), Category::DevAssist);
    press(&mut window, Key::ArrowUp, None);
    assert_eq!(category(&window), Category::Updating);
    // The page's own keys, typed under Settings: none of them acts.
    for (key, text) in
        [(Key::J, "j"), (Key::Space, " "), (Key::S, "s"), (Key::Slash, "/"), (Key::A, "a"), (Key::U, "u"), (Key::M, "m"), (Key::L, "l")]
    {
        press(&mut window, key, Some(text));
    }
    window.frame(0.01, key_events(Key::A, Modifiers::COMMAND, None));
    assert_eq!(page_state(&window), before, "a key reached the page under Settings");
    assert!(dialogs::which(window.session.repos().unwrap()).is_none(), "a key opened a dialog under Settings");
    assert!(shows_settings(&window));
    // A click on a category's row shows it.
    window.click(settings_places(&window).rows[1].center(), 0.6);
    assert_eq!(category(&window), Category::GitHub);
    window.frame(0.01, Vec::new());
    // The open one is filled with the selection's fill, as drawn in the medium face.
    assert!(shows_settings(&window));
}

#[test]
fn a_dialog_of_the_core_takes_the_overlay_from_settings_and_shuts_it() {
    let mut window = demo_window();
    press(&mut window, Key::Comma, Some(","));
    assert!(shows_settings(&window));
    window.session.repos_mut().unwrap().open_group_prompt();
    window.frame(0.01, Vec::new());
    window.frame(0.01, Vec::new());
    assert!(window.pages.panels.open().is_none(), "Settings stayed open under a dialog");
    assert_eq!(dialogs::which(window.session.repos().unwrap()), Some(dialogs::Which::Group));
    // Under the dialog, , does not open Settings.
    window.frame(0.01, key_events(Key::Comma, Modifiers::NONE, Some(",")));
    window.frame(0.01, Vec::new());
    assert!(window.pages.panels.open().is_none(), ", opened Settings over a dialog");
}

#[test]
fn an_idle_window_with_settings_open_asks_for_no_frame() {
    // Appearance's tiles once their pictures are made: until then a frame looks again a little later.
    crate::baker::wait_for_tile_pictures();
    for session in [Session::demo(demo::repos()), Session::Broken(demo::BROKEN_SETTINGS.to_owned())] {
        let mut window = Running::new(true, true, session);
        window.pages.panels.ask(Panel::Settings(Category::Appearance));
        for after in [0.0, 0.01, 0.5, 0.5, 0.5] {
            window.frame(after, Vec::new());
        }
        assert!(shows_settings(&window));
        assert!(!window.repaint, "Settings at rest asks for frames");
        assert_eq!(window.delay, std::time::Duration::MAX, "Settings at rest asks for a frame later");
    }
}

#[test]
fn the_demo_walks_settings_and_nothing_is_reached() {
    // The tests that run git on real checkouts take turns with this one: the counts are the whole process's.
    let _live = crate::session::tests::live_git();
    let before = demo::tests::reached_now();
    let mut window = demo_window();
    window.click(foot_row(&window, Foot::Settings).center(), 0.01);
    window.frame(0.01, Vec::new());
    let places = settings_places(&window);
    for row in places.rows {
        window.click(row.center(), 0.6);
    }
    press(&mut window, Key::ArrowUp, None);
    window.frame(0.01, key_events(Key::Tab, Modifiers::CTRL, None));
    // "Open the settings file" by the pointer, and by Tab and Space.
    window.click(places.file.center(), 0.6);
    press(&mut window, Key::Tab, None);
    press(&mut window, Key::Tab, None);
    press(&mut window, Key::Space, Some(" "));
    window.frame(0.01, Vec::new());
    assert!(window.pages.panels.said.is_none(), "the demo tried to open a file");
    window.click(places.close.center(), 0.6);
    window.frame(0.01, Vec::new());
    assert!(window.pages.panels.open().is_none());
    // Appearance: every control by the pointer (a theme tile, a backdrop tile, both switches), then the tiles by keys
    // (Tab to the first, Right, Left, Enter; to the backdrop row, Right, Space).
    crate::baker::wait_for_tile_pictures();
    window.click(foot_row(&window, Foot::Settings).center(), 0.6);
    window.frame(0.01, Vec::new());
    window.click(settings_places(&window).rows[0].center(), 0.6);
    window.frame(0.01, Vec::new());
    assert_eq!(window.pages.panels.open(), Some(Panel::Settings(Category::Appearance)));
    let at = appearance::places(settings_places(&window).content, 0.0);
    for point in [at.themes[1].picture.center(), at.backdrops[3].picture.center(), at.time_switch.center(), at.blur_switch.center()] {
        window.click(point, 0.6);
    }
    window.click(at.time_switch.center(), 0.6);
    for _ in 0..3 {
        press(&mut window, Key::Tab, None);
    }
    press(&mut window, Key::ArrowRight, None);
    press(&mut window, Key::ArrowLeft, None);
    press(&mut window, Key::Enter, None);
    for _ in 0..4 {
        press(&mut window, Key::Tab, None);
    }
    press(&mut window, Key::ArrowRight, None);
    press(&mut window, Key::Space, Some(" "));
    let look = window.session.repos().unwrap().look().clone();
    assert_eq!((look.theme, look.backdrop.as_str(), look.blur), (Theme::Light, "midday", false), "the walk did not press what it pressed");
    window.click(settings_places(&window).close.center(), 0.6);
    window.frame(0.01, Vec::new());
    let repos = window.session.repos().unwrap();
    assert!(repos.work_held() && !repos.busy && repos.queue.is_empty(), "the demo's work is no longer held");
    assert!(!repos.config_path.exists(), "the demo wrote its settings");
    assert_eq!(demo::tests::reached_now(), before, "a program ran, the network was asked, or the disk read");
    // Over a broken file, the demo's two buttons do nothing.
    let mut window = Running::new(false, true, Session::Broken(demo::BROKEN_SETTINGS.to_owned()));
    window.pages.panels.ask(Panel::Settings(Category::Appearance));
    window.frame(0.0, Vec::new());
    window.frame(0.1, Vec::new());
    let plan = broken_plan(&window);
    let (open, read) = super::settings::broken_buttons(&plan).expect("the mistake's buttons");
    window.click(open.center(), 0.6);
    window.click(read.center(), 0.6);
    window.frame(0.01, Vec::new());
    assert!(matches!(&window.session, Session::Broken(message) if message == demo::BROKEN_SETTINGS));
    assert!(window.pages.panels.said.is_none());
    assert_eq!(demo::tests::reached_now(), before, "the broken demo reached something");
}

/// Settings as planned in `window` over its broken session.
fn broken_plan(window: &Running) -> super::settings::Plan {
    let mut plan = None;
    let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, window.size)), ..Default::default() };
    crate::widgets::tests::context()
        .run_ui(input, |ui| plan = Some(super::settings::plan(ui.painter(), ui.ctx().content_rect(), &window.session, Category::Appearance)))
        .drop_without_applying_deltas();
    plan.unwrap()
}

/// A folder of its own for a test, removed when dropped.
struct Temp(std::path::PathBuf);

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn a_broken_file_shows_its_mistake_and_is_read_again() {
    let _live = crate::session::tests::live_git();
    let root = Temp(std::env::temp_dir().join(format!("devassist-gui-settings-{}", std::process::id())));
    let _ = std::fs::remove_dir_all(&root.0);
    std::fs::create_dir_all(&root.0).unwrap();
    let file = root.0.join("devassist.toml");
    std::fs::write(&file, "theme = purple\n").unwrap();
    let message = devassist_core::config::load(&file).unwrap_err();
    let network = devassist_core::sys::reached(devassist_core::sys::Reach::Network);
    let mut window = Running::new(false, true, Session::Broken(message.clone()));
    window.pages.panels = Panels::new(Reload::file(file.clone()));
    press(&mut window, Key::Comma, Some(","));
    assert!(shows_settings(&window), ", did not open Settings over a broken file");
    for words in [crate::repos_screen::BROKEN, message.as_str(), OPEN_FILE, READ_AGAIN] {
        assert!(window.ink(words).is_some_and(|(at, _)| settings_places(&window).pane.contains(at)), "{words} is not in Settings");
    }
    let (_, read) = super::settings::broken_buttons(&broken_plan(&window)).unwrap();
    // Still wrong: still broken, with the new mistake.
    std::fs::write(&file, "blur = maybe\n").unwrap();
    window.click(read.center(), 0.6);
    let again = devassist_core::config::load(&file).unwrap_err();
    assert!(matches!(&window.session, Session::Broken(said) if *said == again), "not the new mistake");
    window.frame(0.01, Vec::new());
    assert!(window.ink(&again).is_some(), "the new mistake is not shown");
    // Mended: the session is live, Settings stays open, and its detail no longer shows a mistake.
    std::fs::write(&file, "owners = none\nupdate_check = false\n").unwrap();
    // The new mistake's words may wrap otherwise: the buttons are where Settings now places them.
    let (_, read) = super::settings::broken_buttons(&broken_plan(&window)).unwrap();
    window.click(read.center(), 0.6);
    let said = match &window.session {
        Session::Broken(message) => message.clone(),
        _ => String::new(),
    };
    assert!(matches!(&window.session, Session::Live(_)), "the mended file was not loaded: {said}");
    window.frame(0.01, Vec::new());
    window.frame(0.01, Vec::new());
    assert!(shows_settings(&window) && window.ink(READ_AGAIN).is_none(), "the mistake is still shown");
    assert_eq!(window.session.repos().unwrap().config_path, file);
    assert_eq!(devassist_core::sys::reached(devassist_core::sys::Reach::Network), network, "the network was asked");
    window.session.close();
}

#[test]
fn reading_again_leaves_a_loaded_or_held_session_alone() {
    let mut demo = Session::demo(demo::repos());
    demo.read_again(&Reload::file("never-read.toml".into()));
    assert!(demo.is_demo());
    let mut broken = Session::Broken("x".to_owned());
    broken.read_again(&Reload::Held);
    assert!(matches!(&broken, Session::Broken(message) if message == "x"));
}

#[test]
fn the_file_opened_is_the_cores_or_the_one_read_and_none_in_a_demo() {
    let demo_session = Session::demo(demo::repos());
    assert_eq!(settings_file(&demo_session, &Reload::file("c.toml".into())), None, "a demo opens nothing");
    let broken = Session::Broken("x".to_owned());
    assert_eq!(settings_file(&broken, &Reload::file("c.toml".into())), Some("c.toml".into()));
    assert_eq!(settings_file(&broken, &Reload::Held), None);
    let live = Session::Live(Box::new(devassist_core::repos::state::Repos::offline(devassist_core::repos::state::testing::test_settings())));
    let path = live.repos().unwrap().config_path.clone();
    assert_eq!(settings_file(&live, &Reload::Held), Some(path));
}

/// A window over a broken settings file, Settings open, "Open the settings file" pointing at a file that is not there:
/// the window, and that file's path.
fn broken_with_missing_file() -> (Running, std::path::PathBuf) {
    let missing = std::env::temp_dir().join(format!("devassist-gui-no-such-settings-{}.toml", std::process::id()));
    let mut window = Running::new(false, true, Session::Broken(demo::BROKEN_SETTINGS.to_owned()));
    window.pages.panels = Panels::new(Reload::file(missing.clone()));
    window.pages.panels.ask(Panel::Settings(Category::Appearance));
    window.frame(0.0, Vec::new());
    window.frame(0.1, Vec::new());
    assert!(shows_settings(&window));
    (window, missing)
}

/// The sentence "Open the settings file" says for a file that is not there: its own sentence (ruling N3 of the Task 3
/// review; before Task 6 it was the core's "… is not a file"), whatever the path.
fn not_a_file(_path: &std::path::Path) -> String {
    super::devassist::NO_FILE_YET.to_owned()
}

#[test]
fn open_the_settings_file_is_pressed_by_a_click_and_by_tab_and_space() {
    // The counts are the whole process's: the tests that run git take turns with this one.
    let _live = crate::session::tests::live_git();
    let before = demo::tests::reached_now();
    // By a click, on the row at the categories' foot and on the button beside the mistake.
    let (mut window, missing) = broken_with_missing_file();
    window.click(settings_places(&window).file.center(), 0.6);
    assert_eq!(window.pages.panels.said.as_deref(), Some(not_a_file(&missing).as_str()), "the row's click did not press it");
    window.pages.panels.said = None;
    let (open, _) = super::settings::broken_buttons(&broken_plan(&window)).unwrap();
    window.click(open.center(), 0.6);
    assert_eq!(window.pages.panels.said.as_deref(), Some(not_a_file(&missing).as_str()), "the button's click did not press it");
    // By Tab (the close button, then the row) and Space.
    let (mut window, missing) = broken_with_missing_file();
    press(&mut window, Key::Tab, None);
    press(&mut window, Key::Tab, None);
    assert_eq!(window.ctx.memory(egui::Memory::focused), Some(super::settings::file_id()), "Tab did not reach the row");
    press(&mut window, Key::Space, Some(" "));
    assert_eq!(window.pages.panels.said.as_deref(), Some(not_a_file(&missing).as_str()), "Space did not press it");
    assert!(window.pages.panels.open().is_some(), "Settings closed");
    // The file was refused before any program was made ready.
    assert_eq!(demo::tests::reached_now()[0], before[0], "a program was made ready");
}

#[test]
fn a_held_space_presses_open_the_settings_file_once() {
    let (mut window, missing) = broken_with_missing_file();
    press(&mut window, Key::Tab, None);
    press(&mut window, Key::Tab, None);
    let space = |pressed, repeat| Event::Key { key: Key::Space, physical_key: None, pressed, repeat, modifiers: Modifiers::NONE };
    window.frame(0.01, vec![space(true, false), Event::Text(" ".to_owned())]);
    assert_eq!(window.pages.panels.said.as_deref(), Some(not_a_file(&missing).as_str()), "the first press did not press it");
    // Its sentence taken away: a repeat that pressed it again would say it again.
    window.pages.panels.said = None;
    for _ in 0..8 {
        window.frame(0.03, vec![space(true, true), Event::Text(" ".to_owned())]);
        assert_eq!(window.pages.panels.said, None, "a repeat of the held Space pressed it again");
    }
    window.frame(0.01, vec![space(false, false)]);
}

/// A double click at `at`: two clicks well inside the time of a double click.
fn double_click(window: &mut Running, at: Pos2) {
    window.click(at, 0.02);
    window.click(at, 0.02);
}

#[test]
fn a_double_click_opens_or_closes_settings_once_and_never_reaches_the_table() {
    // On the sidebar's row: the first click opens it, the second lands on its scrim and closes nothing.
    let mut window = demo_window();
    let row = foot_row(&window, Foot::Settings).center();
    double_click(&mut window, row);
    window.frame(0.5, Vec::new());
    window.frame(0.5, Vec::new());
    assert!(shows_settings(&window), "the second click of a double click closed Settings again");
    // On the close button and on the scrim beside the pane: the first click closes it, the second does nothing to the
    // table under it.
    let places = settings_places(&window);
    let beside = pos2(f32::midpoint(window.layout().panel.right(), places.pane.right()), places.pane.center().y);
    for at in [places.close.center(), beside] {
        let mut window = demo_window();
        window.click(foot_row(&window, Foot::Settings).center(), 0.6);
        window.frame(0.6, Vec::new());
        assert!(shows_settings(&window));
        let before = page_state(&window);
        double_click(&mut window, at);
        window.frame(0.5, Vec::new());
        window.frame(0.5, Vec::new());
        assert!(window.pages.panels.open().is_none(), "{at:?}: the first click did not close Settings");
        assert_eq!(page_state(&window), before, "{at:?}: the second click reached the table");
        // A click of its own, later, is the table's: a row lies under the point, so the test proves something.
        window.click(at, 0.6);
        window.frame(0.5, Vec::new());
        assert_ne!(page_state(&window), before, "{at:?}: a fresh click on the table did nothing");
    }
}

// Appearance (Task 4 of the settings plan).

use super::appearance::{self, BLUR, BY_COMMAND_LINE, THEME};
use crate::launch::{Clock, Launch};
use crate::theme::Mode;
use devassist_core::config::{BACKDROP_BY_TIME, Theme, backdrop_at};

/// Where Appearance's parts are in `window`, at its scroll.
fn appearance_places(window: &Running) -> appearance::Places {
    appearance::places(settings_places(window).content, window.pages.panels.scroll())
}

/// The demo's window at rest with Settings open on Appearance, its tiles' pictures made, motion off.
fn appearance_window() -> Running {
    crate::baker::wait_for_tile_pictures();
    let mut window = demo_window();
    window.pages.panels.ask(Panel::Settings(Category::Appearance));
    for after in [0.0, 0.1, 0.1] {
        window.frame(after, Vec::new());
    }
    assert!(shows_settings(&window) && window.ink(THEME).is_some(), "Appearance is not shown");
    window
}

/// The core's settings stamp in `window`.
fn stamp(window: &Running) -> u64 {
    window.session.repos().unwrap().settings_stamp()
}

#[test]
fn appearances_places_stay_in_the_detail_and_apart_and_scroll_when_they_do_not_fit() {
    for size in [WINDOW, MIN_WINDOW] {
        let content = places(window_of(size)).content;
        let at = appearance::places(content, 0.0);
        let what = format!("{size:?}");
        let mut parts: Vec<Rect> = at.themes.iter().chain(&at.backdrops).map(appearance::Tile::whole).collect();
        parts.extend([at.theme_heading, at.backdrop_heading, at.foot]);
        for (index, part) in parts.iter().enumerate() {
            assert!(part.left() >= content.left() - 1e-3 && part.right() <= content.right() + 1e-3, "{what}: part {index} leaves the detail");
            for other in &parts[index + 1..] {
                assert!(!part.intersects(*other), "{what}: part {index} overlaps another");
            }
        }
        assert_eq!(at.themes[0].picture.height(), crate::theme::APPEARANCE_THEME_HEIGHT, "{what}");
        assert_eq!(at.backdrops[0].picture.height(), crate::theme::APPEARANCE_BACKDROP_HEIGHT, "{what}");
        assert!(
            at.backdrop_heading.contains(at.time_switch.center()) && at.foot.contains(at.blur_switch.center()),
            "{what}: a switch is not in its row"
        );
        let most = appearance::most_scroll(content);
        if size == WINDOW {
            // The drawing's window: all fits, the foot at the detail's bottom.
            assert!(most.abs() < 1e-3, "{what}: it scrolls by {most}");
            assert!((at.foot.bottom() - content.bottom()).abs() < 1e-3, "{what}: the foot is not at the bottom");
        } else {
            // 960 by 600: it does not fit; scrolled all the way, the foot ends at the bottom.
            assert!(most > 0.0, "{what}: nothing to scroll");
            let end = appearance::places(content, most);
            assert!((end.foot.bottom() - content.bottom()).abs() < 1e-3, "{what}: scrolled to the end, the foot is not at the bottom");
        }
    }
    // The tiles' pictures are cut about their middle to their shape.
    let wide = appearance::uv_for([480, 300], Rect::from_min_size(Pos2::ZERO, vec2(320.0, 100.0)));
    assert!((wide.width() - 1.0).abs() < 1e-6 && (wide.height() - 0.5).abs() < 1e-6 && (wide.center().y - 0.5).abs() < 1e-6);
    let tall = appearance::uv_for([480, 300], Rect::from_min_size(Pos2::ZERO, vec2(80.0, 100.0)));
    assert!((tall.height() - 1.0).abs() < 1e-6 && (tall.width() - 0.5).abs() < 1e-6);
    // The mock window: the drawing's sidebar, bar and panel in a tile of 232 by 136.
    let [sidebar, bar, panel] = appearance::mock(Rect::from_min_size(Pos2::ZERO, vec2(232.0, 136.0)));
    assert_eq!((sidebar.min, sidebar.size()), (pos2(8.0, 8.0), vec2(48.0, 120.0)));
    assert_eq!((bar.min, bar.size()), (pos2(64.0, 8.0), vec2(72.0, 12.0)));
    assert_eq!((panel.min, panel.size()), (pos2(64.0, 28.0), vec2(160.0, 100.0)));
    // A control out of view is brought just into it.
    let view = Rect::from_min_max(pos2(0.0, 100.0), pos2(100.0, 300.0));
    let below = Rect::from_min_max(pos2(0.0, 280.0), pos2(10.0, 320.0));
    assert!((super::rows::scroll_to_show(below, view, 50.0) - 70.0).abs() < 1e-3);
    let above = Rect::from_min_max(pos2(0.0, 80.0), pos2(10.0, 90.0));
    assert!((super::rows::scroll_to_show(above, view, 50.0) - 30.0).abs() < 1e-3);
    assert!((super::rows::scroll_to_show(view.shrink(10.0), view, 50.0) - 50.0).abs() < 1e-3);
}

#[test]
fn a_press_on_each_tile_and_switch_calls_its_setter_once_and_the_next_frame_shows_it() {
    let mut window = appearance_window();
    let path = window.session.repos().unwrap().config_path.clone();
    // The themes: the demo starts on System.
    for (at, theme) in [(1, Theme::Dark), (0, Theme::Light), (2, Theme::System)] {
        let was = (stamp(&window), window.look.clone());
        window.click(appearance_places(&window).themes[at].picture.center(), 0.6);
        assert_eq!(stamp(&window), was.0 + 1, "{theme:?}: not one setter call");
        assert_eq!(window.session.repos().unwrap().look().theme, theme);
        assert_eq!(window.look, was.1, "{theme:?}: the frame of the press showed part of a new look");
        window.frame(0.01, Vec::new());
        let mode = if theme == Theme::Dark { Mode::Dark } else { Mode::Light };
        assert_eq!(window.look.mode, mode, "{theme:?}: the next frame is not in the new look");
    }
    // The pictures, the chosen one (the lake) last.
    for (at, key) in [(1, "midday"), (2, "golden"), (3, "dusk"), (4, "night"), (5, "forest"), (0, "lake")] {
        let was = stamp(&window);
        window.click(appearance_places(&window).backdrops[at].picture.center(), 0.6);
        assert_eq!(stamp(&window), was + 1, "{key}: not one setter call");
        window.frame(0.01, Vec::new());
        assert_eq!((window.session.repos().unwrap().look().backdrop.as_str(), window.look.backdrop.as_str()), (key, key));
    }
    // The blur's switch, off and on again.
    for blur in [false, true] {
        let was = stamp(&window);
        window.click(appearance_places(&window).blur_switch.center(), 0.6);
        assert_eq!(stamp(&window), was + 1);
        window.frame(0.01, Vec::new());
        assert_eq!((window.session.repos().unwrap().look().blur, window.look.blur), (blur, blur));
    }
    // The clock's switch: on, the clock's picture is shown (noon: midday); a press on a tile turns it off.
    window.click(appearance_places(&window).time_switch.center(), 0.6);
    assert_eq!(window.session.repos().unwrap().look().backdrop, BACKDROP_BY_TIME);
    window.frame(0.01, Vec::new());
    assert!(window.look.by_time && window.look.backdrop == backdrop_at(12));
    window.click(appearance_places(&window).backdrops[4].picture.center(), 0.6);
    window.frame(0.01, Vec::new());
    assert_eq!((window.session.repos().unwrap().look().backdrop.as_str(), window.look.by_time), ("night", false));
    // On, then off by its switch: the clock's picture stays.
    window.click(appearance_places(&window).time_switch.center(), 0.6);
    window.frame(0.01, Vec::new());
    window.click(appearance_places(&window).time_switch.center(), 0.6);
    assert_eq!(window.session.repos().unwrap().look().backdrop, backdrop_at(12));
    // A demo writes nothing.
    assert!(!path.exists(), "the demo wrote its settings");
    assert!(window.pages.panels.said.is_none());
}

#[test]
fn a_look_change_costs_one_bake_and_nothing_else_bakes() {
    let mut window = appearance_window();
    for _ in 0..3 {
        window.frame(0.1, Vec::new());
    }
    let dark = appearance_places(&window).themes[1].picture.center();
    let mut counts = vec![window.baker.counts()];
    for events in crate::app::tests::clicked(dark) {
        window.frame(0.1, events);
        counts.push(window.baker.counts());
    }
    for _ in 0..5 {
        window.frame(0.1, Vec::new());
        counts.push(window.baker.counts());
    }
    let baking = counts.windows(2).filter(|pair| pair[0] != pair[1]).count();
    let wallpapers = counts[counts.len() - 1].1 - counts[0].1;
    assert_eq!((baking, wallpapers), (1, 1), "the change of theme baked in {baking} frames, {wallpapers} wallpapers: {counts:?}");
    assert_eq!(window.look.mode, Mode::Dark);
}

#[test]
fn system_follows_the_computers_theme_while_the_window_runs() {
    let mut window = appearance_window();
    assert_eq!(window.look.mode, Mode::Light);
    let wallpapers = window.baker.counts().1;
    window.system = Some(egui::Theme::Dark);
    window.frame(0.1, Vec::new());
    assert_eq!(window.look.mode, Mode::Dark, "System did not follow the computer to dark");
    assert_eq!(window.baker.counts().1, wallpapers + 1, "the change was not baked");
    window.system = Some(egui::Theme::Light);
    window.frame(0.1, Vec::new());
    assert_eq!(window.look.mode, Mode::Light);
    // A chosen theme does not follow it.
    window.click(appearance_places(&window).themes[1].picture.center(), 0.6);
    window.frame(0.1, Vec::new());
    assert_eq!(window.look.mode, Mode::Dark);
}

#[test]
fn the_command_line_wins_and_its_controls_are_off_and_say_so() {
    crate::baker::wait_for_tile_pictures();
    let launch = Launch { mode: Some(Mode::Dark), backdrop: Some("night".to_owned()), no_blur: true, ..Launch::default() };
    let mut window = Running::new(false, true, Session::demo(demo::repos()));
    window.pages.panels = Panels::for_launch(&launch);
    window.pages.panels.ask(Panel::Settings(Category::Appearance));
    for after in [0.0, 0.1, 0.1] {
        window.frame(after, Vec::new());
    }
    assert_eq!((window.look.mode, window.look.backdrop.as_str(), window.look.blur), (Mode::Dark, "night", false));
    assert!(window.ink(BY_COMMAND_LINE).is_some(), "the controls do not say the command line set them");
    let before = (stamp(&window), window.session.repos().unwrap().look().clone());
    let at = appearance_places(&window);
    for point in [at.themes[0].picture.center(), at.backdrops[1].picture.center(), at.time_switch.center(), at.blur_switch.center()] {
        window.click(point, 0.6);
    }
    window.frame(0.01, Vec::new());
    assert_eq!((stamp(&window), window.session.repos().unwrap().look().clone()), before, "a control the command line set took a press");
    assert_eq!((window.look.mode, window.look.backdrop.as_str(), window.look.blur), (Mode::Dark, "night", false));
    // Tab walks the close button and the file's row only: the off controls take no keyboard.
    for _ in 0..3 {
        press(&mut window, Key::Tab, None);
        let focused = window.ctx.memory(egui::Memory::focused);
        assert!(focused == Some(super::settings::close_id()) || focused == Some(super::settings::file_id()), "Tab reached {focused:?}");
    }
}

#[test]
fn with_the_clock_choosing_the_window_asks_for_one_frame_at_the_next_hour() {
    let mut window = appearance_window();
    for _ in 0..3 {
        window.frame(0.5, Vec::new());
    }
    assert!(!window.repaint && window.delay == std::time::Duration::MAX, "Appearance at rest asks for a frame: {:?}", window.delay);
    // A backdrop that does not follow the time reads no clock, so no time zone.
    assert_eq!(window.clock_reads, 0, "the clock was read for a fixed backdrop");
    window.session.repos_mut().unwrap().set_backdrop(BACKDROP_BY_TIME).unwrap();
    for _ in 0..3 {
        window.frame(0.5, Vec::new());
    }
    assert_eq!(window.look.backdrop, backdrop_at(12));
    assert!(!window.repaint && window.delay == window.clock.to_next, "not one frame at the next hour: {:?}", window.delay);
    assert!(window.clock_reads > 0, "the backdrop follows the time but no clock was read");
    // The hour comes: the next picture, and again one frame at the hour after.
    window.clock = Clock::at(std::time::Duration::from_hours(20), 0);
    for _ in 0..3 {
        window.frame(0.5, Vec::new());
    }
    assert_eq!(window.look.backdrop, "dusk");
    assert_eq!(window.delay, std::time::Duration::from_secs(3_600));
    // Without Settings too.
    press(&mut window, Key::Escape, None);
    for _ in 0..3 {
        window.frame(0.5, Vec::new());
    }
    assert!(window.pages.panels.open().is_none() && window.delay == window.clock.to_next && !window.repaint);
}

#[test]
fn arrows_move_among_the_tiles_of_a_row_and_enter_or_space_chooses_once() {
    let mut window = appearance_window();
    let before = page_state(&window);
    let focused = |window: &Running| window.ctx.memory(egui::Memory::focused);
    for _ in 0..3 {
        press(&mut window, Key::Tab, None);
    }
    assert_eq!(focused(&window), Some(appearance::theme_id(0)), "Tab does not reach the first tile after the close button and the file");
    press(&mut window, Key::ArrowRight, None);
    assert_eq!(focused(&window), Some(appearance::theme_id(1)));
    press(&mut window, Key::ArrowRight, None);
    press(&mut window, Key::ArrowRight, None);
    assert_eq!(focused(&window), Some(appearance::theme_id(2)), "Right went past the row's end");
    press(&mut window, Key::ArrowLeft, None);
    assert_eq!(focused(&window), Some(appearance::theme_id(1)));
    // Space chooses, once while held.
    let was = stamp(&window);
    let space = |pressed, repeat| Event::Key { key: Key::Space, physical_key: None, pressed, repeat, modifiers: Modifiers::NONE };
    window.frame(0.01, vec![space(true, false), Event::Text(" ".to_owned())]);
    for _ in 0..5 {
        window.frame(0.03, vec![space(true, true), Event::Text(" ".to_owned())]);
    }
    window.frame(0.01, vec![space(false, false)]);
    assert_eq!((stamp(&window), window.session.repos().unwrap().look().theme), (was + 1, Theme::Dark), "Space did not choose once");
    // Tab to the clock's switch, then the first picture; Right to the last, Enter chooses it.
    press(&mut window, Key::Tab, None);
    press(&mut window, Key::Tab, None);
    press(&mut window, Key::Tab, None);
    assert_eq!(focused(&window), Some(appearance::backdrop_id(0)));
    for _ in 0..8 {
        press(&mut window, Key::ArrowRight, None);
    }
    assert_eq!(focused(&window), Some(appearance::backdrop_id(5)));
    press(&mut window, Key::Enter, None);
    assert_eq!(window.session.repos().unwrap().look().backdrop, "forest");
    // Tab to the blur's switch, Space turns it off.
    press(&mut window, Key::Tab, None);
    assert_eq!(focused(&window), Some(appearance::blur_id()));
    press(&mut window, Key::Space, Some(" "));
    assert!(!window.session.repos().unwrap().look().blur);
    assert_eq!(page_state(&window), before, "a key reached the page under Settings");
    assert_eq!(window.pages.panels.open(), Some(Panel::Settings(Category::Appearance)), "an arrow changed the category");
}

#[test]
fn the_page_beneath_gets_no_key_and_no_wheel() {
    let mut window = appearance_window();
    let before = (page_state(&window), window.pages.repos_screen().scroll());
    let over = settings_places(&window).content.center();
    let wheel = crate::dialogs::testing::wheel(-200.0);
    for _ in 0..5 {
        window.frame(0.05, vec![Event::PointerMoved(over), wheel.clone()]);
    }
    for key in [Key::ArrowLeft, Key::ArrowRight, Key::Enter, Key::Space, Key::PageDown, Key::End] {
        press(&mut window, key, None);
    }
    for _ in 0..10 {
        window.frame(0.1, Vec::new());
    }
    assert_eq!((page_state(&window), window.pages.repos_screen().scroll()), before, "a key or the wheel reached the table");
    assert!(window.pages.panels.scroll().abs() < 1e-3, "the detail scrolled where all fits");
}

#[test]
fn the_detail_scrolls_when_it_does_not_fit_and_draws_only_what_is_in_view() {
    crate::baker::wait_for_tile_pictures();
    let mut window = Running::new(false, true, Session::demo(demo::repos()));
    window.size = vec2(960.0, 400.0);
    window.pages.panels.ask(Panel::Settings(Category::Appearance));
    for after in [0.0, 0.1, 0.1] {
        window.frame(after, Vec::new());
    }
    let content = settings_places(&window).content;
    let most = appearance::most_scroll(content);
    assert!(most > 0.0);
    assert!(window.ink(THEME).is_some() && window.ink(BLUR).is_none(), "at the top, the foot out of view is drawn");
    // The wheel over the detail scrolls it to its end, no further.
    let wheel = crate::dialogs::testing::wheel(-400.0);
    for _ in 0..20 {
        window.frame(0.05, vec![Event::PointerMoved(content.center()), wheel.clone()]);
    }
    for _ in 0..10 {
        window.frame(0.1, Vec::new());
    }
    assert!((window.pages.panels.scroll() - most).abs() < 1e-3, "scrolled {} of {most}", window.pages.panels.scroll());
    assert!(window.ink(THEME).is_none() && window.ink(BLUR).is_some(), "at the end, the heading out of view is drawn");
    // Tab round to the first tile brings it into view.
    for _ in 0..3 {
        press(&mut window, Key::Tab, None);
    }
    assert_eq!(window.ctx.memory(egui::Memory::focused), Some(appearance::theme_id(0)));
    let view_top = settings_places(&window).detail.top();
    assert!(appearance_places(&window).themes[0].picture.top() >= view_top, "the tile with the keyboard is out of view");
    // Tab back to the blur's switch, at the end: the detail scrolls to it once. The wheel then moves away from it, all
    // the way to the top, though the switch keeps the keyboard.
    for _ in 0..10 {
        press(&mut window, Key::Tab, None);
    }
    assert_eq!(window.ctx.memory(egui::Memory::focused), Some(appearance::blur_id()));
    let detail = settings_places(&window).detail;
    let switch = appearance_places(&window).blur_switch;
    assert!(window.pages.panels.scroll() > 0.0 && detail.contains_rect(switch), "Tab did not bring the switch into view: {switch:?} in {detail:?}");
    let up = crate::dialogs::testing::wheel(400.0);
    for _ in 0..20 {
        window.frame(0.05, vec![Event::PointerMoved(content.center()), up.clone()]);
    }
    for _ in 0..10 {
        window.frame(0.1, Vec::new());
    }
    assert_eq!(window.ctx.memory(egui::Memory::focused), Some(appearance::blur_id()), "the switch lost the keyboard");
    assert!(window.pages.panels.scroll().abs() < 1e-3, "the wheel was pulled back to the focus: at {}", window.pages.panels.scroll());
    // Another category starts at the top.
    press(&mut window, Key::ArrowDown, None);
    assert!(window.pages.panels.scroll().abs() < 1e-3);
}

#[test]
fn the_cores_sentence_is_said_in_the_danger_colour_and_the_control_keeps_the_cores_value() {
    crate::baker::wait_for_tile_pictures();
    let root = Temp(std::env::temp_dir().join(format!("devassist-gui-appearance-{}", std::process::id())));
    let _ = std::fs::remove_dir_all(&root.0);
    std::fs::create_dir_all(&root.0).unwrap();
    let blocker = root.0.join("a-file");
    std::fs::write(&blocker, "").unwrap();
    let mut settings = devassist_core::repos::state::testing::test_settings();
    // The settings file's folder would lie under a file: the write fails.
    settings.config_path = blocker.join("devassist.toml");
    let mut window = Running::new(false, true, Session::Live(Box::new(devassist_core::repos::state::Repos::offline(settings))));
    window.pages.panels.ask(Panel::Settings(Category::Appearance));
    for after in [0.0, 0.1, 0.1] {
        window.frame(after, Vec::new());
    }
    window.click(appearance_places(&window).themes[1].picture.center(), 0.6);
    let said = window.pages.panels.said.clone().expect("the failed write is not said");
    window.frame(0.01, Vec::new());
    let (_, colour) = window.ink(&said).expect("the core's sentence is not drawn");
    assert_eq!(colour, crate::theme::palette(Mode::Light).danger);
    assert_eq!(window.session.repos().unwrap().look().theme, Theme::System, "the core did not keep its value");
    assert_eq!(window.look.mode, Mode::Light, "the look changed although nothing was saved");
    window.session.close();
}

#[test]
fn a_broken_file_shows_no_appearance_and_a_file_read_again_gives_its_look() {
    let _live = crate::session::tests::live_git();
    let mut window = Running::new(false, true, Session::Broken(demo::BROKEN_SETTINGS.to_owned()));
    window.pages.panels.ask(Panel::Settings(Category::Appearance));
    for after in [0.0, 0.1] {
        window.frame(after, Vec::new());
    }
    assert!(shows_settings(&window) && window.ink(THEME).is_none() && window.ink(BLUR).is_none(), "Appearance shown over a broken file");
    // Read again, the look is the file's.
    let root = Temp(std::env::temp_dir().join(format!("devassist-gui-appearance-read-{}", std::process::id())));
    let _ = std::fs::remove_dir_all(&root.0);
    std::fs::create_dir_all(&root.0).unwrap();
    let file = root.0.join("devassist.toml");
    std::fs::write(&file, "owners = none\nupdate_check = false\ntheme = dark\nbackdrop = night\nblur = false\n").unwrap();
    window.pages.panels = Panels::new(Reload::file(file));
    window.pages.panels.ask(Panel::Settings(Category::Appearance));
    window.frame(0.1, Vec::new());
    window.frame(0.1, Vec::new());
    let (_, read) = super::settings::broken_buttons(&broken_plan(&window)).unwrap();
    window.click(read.center(), 0.6);
    assert!(matches!(&window.session, Session::Live(_)), "the file was not loaded");
    window.frame(0.01, Vec::new());
    assert_eq!((window.look.mode, window.look.backdrop.as_str(), window.look.blur), (Mode::Dark, "night", false));
    window.frame(0.01, Vec::new());
    assert!(window.ink(THEME).is_some(), "Appearance is not shown once the file is read");
    window.session.close();
}

// GitHub and Updating (Task 5 of the settings plan).

use super::github::{self as gh, List};
use super::updating;
use devassist_core::config::DEFAULT_WATCH_INTERVAL;
use devassist_core::repos::github::{SignedIn, TokenSource};
use devassist_core::repos::gitops::Protocol;
use devassist_core::repos::state::PULLS_NEXT_FETCH;

/// The demo's window at rest with Settings open on `category`, motion off.
pub(super) fn window_on(category: Category) -> Running {
    let mut window = demo_window();
    window.pages.panels.ask(Panel::Settings(category));
    for after in [0.0, 0.1, 0.1] {
        window.frame(after, Vec::new());
    }
    assert!(shows_settings(&window), "Settings is not shown");
    window
}

/// GitHub's places in `window` at its scroll, laid out with the window's faces.
fn github_places(window: &Running) -> gh::Places {
    let view = gh::View::of(window.session.repos().unwrap());
    let state = window.pages.panels.github.clone();
    let content = settings_places(window).content;
    let scroll = window.pages.panels.scroll();
    let mut places = None;
    let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, window.size)), ..Default::default() };
    crate::widgets::tests::context()
        .run_ui(input, |ui| places = Some(gh::places(ui.painter(), content, scroll, &view, &state)))
        .drop_without_applying_deltas();
    places.unwrap()
}

/// Updating's places in `window` at its scroll, laid out with the window's faces.
fn updating_places(window: &Running) -> updating::Places {
    let draft = window.pages.panels.updating.clone();
    let content = settings_places(window).content;
    let scroll = window.pages.panels.scroll();
    let mut places = None;
    let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, window.size)), ..Default::default() };
    crate::widgets::tests::context()
        .run_ui(input, |ui| places = Some(updating::places(ui.painter(), content, scroll, &draft)))
        .drop_without_applying_deltas();
    places.unwrap()
}

/// `text` typed in one frame, then a frame at rest.
pub(super) fn type_text(window: &mut Running, text: &str) {
    window.frame(0.01, vec![Event::Text(text.to_owned())]);
    window.frame(0.01, Vec::new());
}

/// The keyboard's focus in `window`.
pub(super) fn focused(window: &Running) -> Option<egui::Id> {
    window.ctx.memory(egui::Memory::focused)
}

/// Opens the field of `list` by a click on its "+", and waits until it has the keyboard.
fn open_field(window: &mut Running, list: List) {
    window.click(github_places(window).flow(list).add.center(), 0.6);
    window.frame(0.01, Vec::new());
    assert!(window.pages.panels.github.adder(list).open, "{list:?}: the + did not open the field");
    assert_eq!(focused(window), Some(gh::field_id(list)), "{list:?}: the field does not have the keyboard");
}

/// The demo's accounts in `window`.
fn owners(window: &Running) -> Vec<String> {
    window.session.repos().unwrap().owners.clone()
}

/// Gives Updating's field the keyboard by Tab (it comes after the close button and the file's row) and empties it.
pub(super) fn into_interval(window: &mut Running) {
    for _ in 0..3 {
        if focused(window) == Some(updating::field_id()) {
            break;
        }
        press(window, Key::Tab, None);
    }
    assert_eq!(focused(window), Some(updating::field_id()), "Tab did not reach the field");
    for _ in 0..4 {
        press(window, Key::Backspace, None);
    }
    assert_eq!(window.pages.panels.updating.text, "", "the field is not empty");
}

#[test]
fn chips_flow_in_lines_that_end_at_the_right_and_wrap_when_they_do_not_fit() {
    let (places, size) = gh::flow(&[50.0, 60.0, 28.0], 200.0);
    assert_eq!(size, vec2(50.0 + 6.0 + 60.0 + 6.0 + 28.0, 28.0), "one line");
    assert_eq!(places[2].right(), size.x, "the + is last, at the right");
    // Too wide for one line: a second line, the row grows by a chip and a gap, each line ends at the right.
    let (places, size) = gh::flow(&[120.0, 90.0, 28.0], 200.0);
    assert_eq!(size.y, 28.0 + 6.0 + 28.0);
    assert_eq!((places[0].top(), places[1].top(), places[2].top()), (0.0, 34.0, 34.0));
    assert_eq!((places[0].right(), places[2].right()), (size.x, size.x));
    assert!(places[1].right() <= places[2].left(), "two chips of a line overlap");
    // A single chip wider than the room still gets a line of its own.
    let (places, _) = gh::flow(&[300.0, 28.0], 200.0);
    assert!(places[1].top() > places[0].top());
}

#[test]
fn githubs_places_stay_in_the_detail_and_a_row_of_many_chips_grows() {
    for size in [WINDOW, MIN_WINDOW] {
        let mut window = window_on(Category::GitHub);
        window.size = vec2(size[0], size[1]);
        window.frame(0.1, Vec::new());
        let content = settings_places(&window).content;
        let at = github_places(&window);
        let what = format!("{size:?}");
        let mut parts = vec![at.panel.rect];
        parts.extend(at.lines.iter().map(|line| line.rect));
        for (index, part) in parts.iter().enumerate() {
            assert!(part.left() >= content.left() - 1e-3 && part.right() <= content.right() + 1e-3, "{what}: part {index} leaves the detail");
            for other in &parts[index + 1..] {
                assert!(part.bottom() <= other.top() + 1e-3, "{what}: part {index} overlaps the next");
            }
        }
        for (line, control) in at.lines.iter().zip([at.accounts.add, at.pinned.add, at.choice, at.switch]) {
            assert!(line.rect.contains_rect(control), "{what}: a control leaves its row");
            assert!(line.words.right() <= line.control.left(), "{what}: a row's words run into its control");
        }
        // The drawing's two chips and the + on one line, at the row's right end.
        assert_eq!(at.accounts.chips.len(), 2);
        assert!((at.accounts.chips[0].top() - at.accounts.add.top()).abs() < 1e-3, "{what}: the drawing's chips wrapped");
        assert!((at.accounts.add.right() - content.right()).abs() < 1e-3);
        let one_line = at.lines[0].rect.height();
        // Many accounts: the chips wrap, the row grows, the rows under it move down.
        let more: Vec<String> = (0..12).map(|at| format!("organisation-{at}")).collect();
        window.session.repos_mut().unwrap().add_owner(&more.join(",")).unwrap();
        window.frame(0.1, Vec::new());
        let grown = github_places(&window);
        let lines: std::collections::BTreeSet<u32> = grown.accounts.chips.iter().map(|chip| chip.top().round().to_bits()).collect();
        assert!(lines.len() >= 2, "{what}: fourteen chips stayed on one line");
        assert!(grown.lines[0].rect.height() > one_line, "{what}: the row did not grow");
        assert!(grown.lines[1].rect.top() >= grown.lines[0].rect.bottom() - 1e-3, "{what}: the next row did not move down");
        for chip in grown.accounts.chips.iter().chain([&grown.accounts.add]) {
            assert!(chip.right() <= content.right() + 1e-3 && chip.left() >= content.left(), "{what}: a chip leaves the detail");
        }
    }
}

#[test]
fn the_demo_shows_the_drawings_github_and_asks_nobody() {
    let _live = crate::session::tests::live_git();
    let before = demo::tests::reached_now();
    let launch = Launch { demo: true, show: Some(demo::SETTINGS_GITHUB.to_owned()), ..Launch::default() };
    let mut window = Running::new(false, true, Session::start(Err("ignored in a demo".into()), &launch));
    window.pages.panels = Panels::for_launch(&launch);
    for after in [0.0, 0.1, 0.1] {
        window.frame(after, Vec::new());
    }
    for words in [
        "Signed in as AsP3X",
        "Through the GitHub CLI. DevAssist sees your private repositories and has the higher rate limit.",
        "Working",
        "AS",
        gh::ACCOUNTS,
        gh::ACCOUNTS_ABOUT,
        "AsP3X",
        "artcraft-org",
        gh::PINNED,
        gh::PROTOCOL,
        gh::PROTOCOL_ABOUT,
        "Auto",
        "https",
        "ssh",
        gh::PULLS,
        gh::PULLS_ABOUT,
    ] {
        assert!(window.ink(words).is_some_and(|(at, _)| settings_places(&window).detail.contains(at)), "{words} is not in GitHub");
    }
    let repos = window.session.repos().unwrap();
    assert_eq!(*repos.signed_in(), SignedIn::As { login: "AsP3X".into(), source: TokenSource::Cli });
    assert!(!repos.waiting(), "the demo waits for an answer");
    assert_eq!(demo::tests::reached_now(), before, "the demo reached something");
}

#[test]
fn each_github_control_calls_its_setter_once_per_press() {
    let mut window = window_on(Category::GitHub);
    let path = window.session.repos().unwrap().config_path.clone();
    // The "x" of artcraft-org.
    let was = stamp(&window);
    window.click(crate::widgets::chip_remove(github_places(&window).accounts.chips[1]).center(), 0.6);
    assert_eq!((owners(&window), stamp(&window)), (vec!["AsP3X".to_owned()], was + 1));
    // The +, a name, Enter: added once; the field goes and the + has the keyboard again.
    open_field(&mut window, List::Accounts);
    type_text(&mut window, "octo");
    let was = stamp(&window);
    press(&mut window, Key::Enter, None);
    window.frame(0.01, Vec::new());
    assert_eq!((owners(&window), stamp(&window)), (vec!["AsP3X".to_owned(), "octo".to_owned()], was + 1));
    assert!(!window.pages.panels.github.accounts.open, "the field stayed after the add");
    assert_eq!(focused(&window), Some(gh::add_id(List::Accounts)), "the + did not get the keyboard back");
    // A repository pinned the same way, and removed by its "x".
    open_field(&mut window, List::Pinned);
    type_text(&mut window, "acme/api");
    press(&mut window, Key::Enter, None);
    window.frame(0.01, Vec::new());
    let pinned =
        |window: &Running| window.session.repos().unwrap().pinned.iter().map(devassist_core::repos::github::RepoSpec::id).collect::<Vec<_>>();
    assert_eq!(pinned(&window), ["acme/api"]);
    let was = stamp(&window);
    window.click(crate::widgets::chip_remove(github_places(&window).pinned.chips[0]).center(), 0.6);
    assert_eq!((pinned(&window).len(), stamp(&window)), (0, was + 1));
    // The choice: https, ssh, Auto, each once.
    for (at, protocol) in [(1, Protocol::Https), (2, Protocol::Ssh), (0, Protocol::Auto)] {
        let was = stamp(&window);
        let option = {
            let input = egui::RawInput::default();
            let mut rects = Vec::new();
            let choice = github_places(&window).choice;
            crate::widgets::tests::context()
                .run_ui(input, |ui| rects = crate::widgets::choice_rects(ui.painter(), choice, &gh::PROTOCOL_NAMES))
                .drop_without_applying_deltas();
            rects[at]
        };
        window.click(option.center(), 0.6);
        assert_eq!((window.session.repos().unwrap().protocol, stamp(&window)), (protocol, was + 1), "{protocol:?}");
    }
    // The switch: on says the core's notice on the status line, without the terminal's key.
    let on = window.session.repos().unwrap().pull_requests;
    let was = stamp(&window);
    window.click(github_places(&window).switch.center(), 0.6);
    let repos = window.session.repos().unwrap();
    assert_eq!((repos.pull_requests, stamp(&window)), (!on, was + 1));
    if !on {
        assert_eq!(repos.status, PULLS_NEXT_FETCH);
    }
    window.click(github_places(&window).switch.center(), 0.6);
    window.click(github_places(&window).switch.center(), 0.6);
    assert_eq!(window.session.repos().unwrap().status, PULLS_NEXT_FETCH, "turned on, the status line does not say so");
    assert!(!window.session.repos().unwrap().status.contains("press r"));
    // A demo writes nothing.
    assert!(!path.exists(), "the demo wrote its settings");
    assert!(window.pages.panels.said.is_none());
}

#[test]
fn a_mistake_stays_under_the_field_in_the_danger_colour_and_esc_puts_the_field_away() {
    let mut window = window_on(Category::GitHub);
    let danger = crate::theme::palette(Mode::Light).danger;
    for (list, typed, said) in [
        (List::Accounts, "acme/api", "acme/api is a repository. Put it under Pinned repos."),
        (List::Pinned, "justaname", "justaname should look like owner/name."),
    ] {
        let before = (stamp(&window), owners(&window), window.session.repos().unwrap().pinned.clone());
        open_field(&mut window, list);
        type_text(&mut window, typed);
        press(&mut window, Key::Enter, None);
        window.frame(0.01, Vec::new());
        let adder = window.pages.panels.github.adder(list);
        assert_eq!((adder.open, adder.text.as_str(), adder.error.as_deref()), (true, typed, Some(said)), "{list:?}");
        let (at, colour) = window.ink(said).expect("the mistake is not drawn");
        assert_eq!(colour, danger, "{list:?}: the mistake is not in the danger colour");
        let field = github_places(&window).flow(list).add;
        assert!(at.y >= field.bottom(), "{list:?}: the mistake is not under the field");
        assert_eq!((stamp(&window), owners(&window), window.session.repos().unwrap().pinned.clone()), before, "{list:?}: something was written");
        assert_eq!(focused(&window), Some(gh::field_id(list)), "{list:?}: the field lost the keyboard");
        // A change of the text takes the mistake away.
        type_text(&mut window, "x");
        assert!(window.pages.panels.github.adder(list).error.is_none());
        // Esc puts the field away, and gives the keyboard to the +; Settings stays open.
        press(&mut window, Key::Escape, None);
        window.frame(0.01, Vec::new());
        assert!(!window.pages.panels.github.adder(list).open && window.pages.panels.github.adder(list).text.is_empty());
        assert_eq!(focused(&window), Some(gh::add_id(list)));
        assert_eq!(window.pages.panels.open(), Some(Panel::Settings(Category::GitHub)), "{list:?}: Esc closed Settings");
        assert_eq!(stamp(&window), before.0);
    }
}

#[test]
fn removing_the_last_account_leaves_the_plus_to_add_one() {
    let mut window = window_on(Category::GitHub);
    for _ in 0..2 {
        window.click(crate::widgets::chip_remove(github_places(&window).accounts.chips[0]).center(), 0.6);
    }
    assert_eq!(owners(&window), Vec::<String>::new());
    window.frame(0.01, Vec::new());
    let at = github_places(&window);
    assert!(at.accounts.chips.is_empty() && window.ink("AsP3X").is_none_or(|(at, _)| !settings_places(&window).detail.contains(at)));
    assert!(at.lines[0].rect.contains_rect(at.accounts.add), "the + is not in its row");
    open_field(&mut window, List::Accounts);
    type_text(&mut window, "AsP3X");
    press(&mut window, Key::Enter, None);
    assert_eq!(owners(&window), ["AsP3X"]);
}

/// The ways a field stops being shown with something typed in it: the close button, the scrim, another category, a
/// dialog of the core's taking the overlay, the window losing its focus.
#[derive(Clone, Copy, Debug)]
enum Away {
    Close,
    Scrim,
    Category,
    Dialog,
    Unfocused,
}

/// Does `away` to `window`, whose Settings shows a field with something typed in it.
fn go_away(window: &mut Running, away: Away) {
    let places = settings_places(window);
    match away {
        Away::Close => window.click(places.close.center(), 0.6),
        Away::Scrim => window.click(pos2(f32::midpoint(window.layout().panel.right(), places.pane.right()), places.pane.center().y), 0.6),
        Away::Category => window.click(places.rows[Category::DevAssist.index()].center(), 0.6),
        Away::Dialog => {
            window.session.repos_mut().unwrap().open_group_prompt();
            window.frame(0.01, Vec::new());
        }
        Away::Unfocused => window.frame(0.01, vec![Event::WindowFocused(false)]),
    }
    window.frame(0.01, Vec::new());
}

/// The demo's pinned repositories in `window`, as owner/name.
fn pinned(window: &Running) -> Vec<String> {
    window.session.repos().unwrap().pinned.iter().map(devassist_core::repos::github::RepoSpec::id).collect()
}

/// What `list` holds in `window`.
fn chips_of(window: &Running, list: List) -> Vec<String> {
    match list {
        List::Accounts => owners(window),
        List::Pinned => pinned(window),
    }
}

/// For each list: a right entry, and two wrong ones.
fn typed_for(list: List) -> [(&'static str, bool); 3] {
    match list {
        List::Accounts => [("octo", true), ("acme/api", false), ("not a name!", false)],
        List::Pinned => [("acme/api", true), ("justaname", false), ("a/b/c/d", false)],
    }
}

#[test]
fn a_half_typed_entry_is_added_if_right_and_dropped_if_not_whichever_way_it_goes() {
    for list in [List::Accounts, List::Pinned] {
        for away in [Away::Close, Away::Scrim, Away::Category, Away::Dialog] {
            for (typed, added) in typed_for(list) {
                let mut window = window_on(Category::GitHub);
                let before = chips_of(&window, list);
                open_field(&mut window, list);
                type_text(&mut window, typed);
                let was = stamp(&window);
                go_away(&mut window, away);
                let what = format!("{list:?}, {away:?} with {typed}");
                if added {
                    assert_eq!(
                        (chips_of(&window, list).last().map(String::as_str), stamp(&window)),
                        (Some(typed), was + 1),
                        "{what}: not added once"
                    );
                } else {
                    assert_eq!((chips_of(&window, list), stamp(&window)), (before, was), "{what}: something was written");
                }
                let adder = window.pages.panels.github.adder(list);
                assert!(!adder.open && adder.text.is_empty() && adder.error.is_none(), "{what}: the field is still there");
                assert_ne!(focused(&window), Some(gh::field_id(list)), "{what}: the field keeps the keyboard");
            }
        }
    }
}

#[test]
fn when_the_window_loses_its_focus_a_field_keeps_its_text_and_mistake_and_saves_nothing() {
    // The add fields: a right entry and a wrong one with its sentence under it.
    for list in [List::Accounts, List::Pinned] {
        for (typed, right) in [typed_for(list)[0], typed_for(list)[1]] {
            let mut window = window_on(Category::GitHub);
            let before = (chips_of(&window, list), stamp(&window));
            open_field(&mut window, list);
            type_text(&mut window, typed);
            if !right {
                press(&mut window, Key::Enter, None);
            }
            let error = window.pages.panels.github.adder(list).error.clone();
            assert_eq!(error.is_some(), !right, "{list:?} {typed}");
            go_away(&mut window, Away::Unfocused);
            window.frame(0.01, vec![Event::WindowFocused(true)]);
            window.frame(0.01, Vec::new());
            let what = format!("{list:?} with {typed}");
            assert_eq!((chips_of(&window, list), stamp(&window)), before, "{what}: something was written");
            let adder = window.pages.panels.github.adder(list);
            assert_eq!((adder.open, adder.text.as_str(), adder.error.clone()), (true, typed, error), "{what}: the field changed");
            assert_ne!(focused(&window), Some(gh::field_id(list)), "{what}: the field keeps the keyboard");
        }
    }
    // The minutes: a right value and a wrong one with its sentence under it.
    for (typed, right) in [("12", true), ("0", false)] {
        let mut window = window_on(Category::Updating);
        let before = stamp(&window);
        into_interval(&mut window);
        type_text(&mut window, typed);
        if !right {
            press(&mut window, Key::Enter, None);
        }
        let error = window.pages.panels.updating.error.clone();
        go_away(&mut window, Away::Unfocused);
        window.frame(0.01, vec![Event::WindowFocused(true)]);
        window.frame(0.01, Vec::new());
        let draft = &window.pages.panels.updating;
        assert_eq!((draft.text.as_str(), draft.editing, draft.error.clone()), (typed, true, error), "{typed}: the field changed");
        assert_eq!((window.session.repos().unwrap().watch_interval, stamp(&window)), (DEFAULT_WATCH_INTERVAL, before), "{typed}: saved");
        assert_ne!(focused(&window), Some(updating::field_id()), "{typed}: the field keeps the keyboard");
        // Settings closed later: the right one is saved then, the wrong one dropped.
        go_away(&mut window, Away::Close);
        let expected = if right { 12 } else { DEFAULT_WATCH_INTERVAL };
        assert_eq!(window.session.repos().unwrap().watch_interval, expected, "{typed}: not settled on close");
    }
}

#[test]
fn closing_the_window_saves_a_right_half_typed_value_and_drops_a_wrong_one() {
    // What `App::on_exit` calls before it closes the session.
    for (typed, saved) in [("octo", true), ("acme/api", false)] {
        let mut window = window_on(Category::GitHub);
        open_field(&mut window, List::Accounts);
        type_text(&mut window, typed);
        window.pages.panels.settle_now(&mut window.session);
        assert_eq!(owners(&window).iter().any(|owner| owner == typed), saved, "{typed}");
        assert_eq!(owners(&window).len(), if saved { 3 } else { 2 }, "{typed}");
    }
    for (typed, minutes) in [("12", 12), ("0", DEFAULT_WATCH_INTERVAL)] {
        let mut window = window_on(Category::Updating);
        into_interval(&mut window);
        type_text(&mut window, typed);
        window.pages.panels.settle_now(&mut window.session);
        assert_eq!(window.session.repos().unwrap().watch_interval, minutes, "{typed}");
    }
}

#[test]
fn a_held_esc_puts_the_field_away_once_and_shift_esc_does_nothing() {
    let escape = |pressed, repeat, modifiers| Event::Key { key: Key::Escape, physical_key: None, pressed, repeat, modifiers };
    let mut window = window_on(Category::GitHub);
    open_field(&mut window, List::Accounts);
    // Shift-Esc in the field: nothing.
    window.frame(0.01, vec![escape(true, false, Modifiers::SHIFT), escape(false, false, Modifiers::SHIFT)]);
    window.frame(0.01, Vec::new());
    assert!(window.pages.panels.github.accounts.open, "Shift-Esc put the field away");
    assert_eq!(window.pages.panels.open(), Some(Panel::Settings(Category::GitHub)), "Shift-Esc closed Settings");
    // Esc held: the first press puts the field away, its repeats close nothing.
    window.frame(0.01, vec![escape(true, false, Modifiers::NONE)]);
    for _ in 0..8 {
        window.frame(0.05, vec![escape(true, true, Modifiers::NONE)]);
    }
    window.frame(0.01, vec![escape(false, false, Modifiers::NONE)]);
    window.frame(0.01, Vec::new());
    assert!(!window.pages.panels.github.accounts.open, "the held Esc did not put the field away");
    assert_eq!(window.pages.panels.open(), Some(Panel::Settings(Category::GitHub)), "the held Esc's repeats closed Settings");
    // The same in Updating's field: the old value back, Settings stays.
    let mut window = window_on(Category::Updating);
    into_interval(&mut window);
    type_text(&mut window, "3");
    window.frame(0.01, vec![escape(true, false, Modifiers::NONE)]);
    for _ in 0..8 {
        window.frame(0.05, vec![escape(true, true, Modifiers::NONE)]);
    }
    window.frame(0.01, vec![escape(false, false, Modifiers::NONE)]);
    window.frame(0.01, Vec::new());
    assert_eq!(window.pages.panels.updating.text, DEFAULT_WATCH_INTERVAL.to_string());
    assert_eq!(window.pages.panels.open(), Some(Panel::Settings(Category::Updating)), "the held Esc's repeats closed Settings");
    // A fresh Esc later closes it.
    press(&mut window, Key::Escape, None);
    window.frame(0.01, Vec::new());
    assert!(window.pages.panels.open().is_none());
}

#[test]
fn a_double_click_on_the_last_chips_x_removes_one_chip() {
    for clicks in [2, 3] {
        let mut window = window_on(Category::GitHub);
        let x = crate::widgets::chip_remove(github_places(&window).accounts.chips[1]).center();
        for _ in 0..clicks {
            window.click(x, 0.02);
        }
        window.frame(0.5, Vec::new());
        assert_eq!(owners(&window), ["AsP3X"], "{clicks} clicks removed more than one chip");
        // A click of its own, later, removes the next.
        window.click(crate::widgets::chip_remove(github_places(&window).accounts.chips[0]).center(), 0.6);
        assert_eq!(owners(&window), Vec::<String>::new());
    }
}

#[test]
fn two_different_chips_x_clicked_fast_remove_both() {
    let mut window = window_on(Category::GitHub);
    // The first chip's "x", then at once the other's: the line ends at the right, so the other chip stays where it was,
    // far from the first click. Two presses in two places, not a double click.
    let first = crate::widgets::chip_remove(github_places(&window).accounts.chips[0]).center();
    window.click(first, 0.6);
    assert_eq!(owners(&window).len(), 1, "the first click removed no chip");
    let other = crate::widgets::chip_remove(github_places(&window).accounts.chips[0]).center();
    assert!(other.distance(first) > 20.0, "the other chip slid under the first click");
    window.click(other, 0.02);
    window.frame(0.5, Vec::new());
    assert_eq!(owners(&window), Vec::<String>::new(), "a fast click on another chip's x was refused");
}

#[test]
fn a_fresh_esc_puts_away_a_field_that_kept_its_text_without_the_keyboard_and_saves_nothing() {
    // Each field with a half-typed value, then the window loses its focus and gets it back: the field keeps its text
    // but not the keyboard. A fresh Esc then puts the field away (the old value back) and saves nothing; Settings stays
    // open. The next Esc closes Settings, and still nothing is saved.
    let come_back = |window: &mut Running| {
        go_away(window, Away::Unfocused);
        window.frame(0.01, vec![Event::WindowFocused(true)]);
        window.frame(0.01, Vec::new());
    };
    // GitHub's accounts.
    let mut window = window_on(Category::GitHub);
    let before = (owners(&window), stamp(&window));
    open_field(&mut window, List::Accounts);
    type_text(&mut window, "art");
    come_back(&mut window);
    assert!(window.pages.panels.github.accounts.open && focused(&window) != Some(gh::field_id(List::Accounts)));
    press(&mut window, Key::Escape, None);
    window.frame(0.01, Vec::new());
    assert!(!window.pages.panels.github.accounts.open, "Esc did not put the accounts' field away");
    assert_eq!(window.pages.panels.open(), Some(Panel::Settings(Category::GitHub)), "Esc closed Settings instead");
    press(&mut window, Key::Escape, None);
    window.frame(0.01, Vec::new());
    assert!(window.pages.panels.open().is_none(), "the next Esc did not close Settings");
    assert_eq!((owners(&window), stamp(&window)), before, "the half-typed account was saved");
    // Updating's minutes.
    let mut window = window_on(Category::Updating);
    let before = stamp(&window);
    into_interval(&mut window);
    type_text(&mut window, "1");
    come_back(&mut window);
    assert!(window.pages.panels.updating.editing && focused(&window) != Some(updating::field_id()));
    press(&mut window, Key::Escape, None);
    window.frame(0.01, Vec::new());
    assert_eq!(window.pages.panels.updating.text, DEFAULT_WATCH_INTERVAL.to_string(), "Esc did not put the old value back");
    assert_eq!(window.pages.panels.open(), Some(Panel::Settings(Category::Updating)), "Esc closed Settings instead");
    press(&mut window, Key::Escape, None);
    window.frame(0.01, Vec::new());
    assert!(window.pages.panels.open().is_none(), "the next Esc did not close Settings");
    assert_eq!((window.session.repos().unwrap().watch_interval, stamp(&window)), (DEFAULT_WATCH_INTERVAL, before), "the minutes were saved");
    // DevAssist's title.
    let mut window = window_on(Category::DevAssist);
    let (title, before) = (window.session.repos().unwrap().title.clone(), stamp(&window));
    into_title(&mut window);
    type_text(&mut window, "Mine");
    come_back(&mut window);
    assert!(window.pages.panels.title_draft().editing && focused(&window) != Some(devassist::field_id()));
    press(&mut window, Key::Escape, None);
    window.frame(0.01, Vec::new());
    assert!(!window.pages.panels.title_draft().editing, "Esc did not put the old title back");
    assert_eq!(window.pages.panels.open(), Some(Panel::Settings(Category::DevAssist)), "Esc closed Settings instead");
    press(&mut window, Key::Escape, None);
    window.frame(0.01, Vec::new());
    assert!(window.pages.panels.open().is_none(), "the next Esc did not close Settings");
    assert_eq!((window.session.repos().unwrap().title.clone(), stamp(&window)), (title, before), "the half-typed title was saved");
}

#[test]
fn enter_and_tab_in_one_frame_add_once_and_press_nothing_else() {
    let mut window = window_on(Category::GitHub);
    open_field(&mut window, List::Accounts);
    type_text(&mut window, "octo");
    let was = stamp(&window);
    let mut events = key_events(Key::Tab, Modifiers::NONE, None);
    events.extend(key_events(Key::Enter, Modifiers::NONE, None));
    window.frame(0.01, events);
    window.frame(0.01, Vec::new());
    window.frame(0.01, Vec::new());
    assert_eq!((owners(&window).last().map(String::as_str), stamp(&window)), (Some("octo"), was + 1), "not added once");
    assert!(!window.pages.panels.github.pinned.open, "the Enter pressed the next control");
    assert_eq!(pinned(&window), Vec::<String>::new());
}

#[test]
fn a_half_typed_interval_is_saved_if_right_and_dropped_if_not_whichever_way_it_goes() {
    for away in [Away::Close, Away::Scrim, Away::Category, Away::Dialog] {
        for (typed, saved) in [("12", Some(12)), ("0", None), ("9999", None)] {
            let mut window = window_on(Category::Updating);
            into_interval(&mut window);
            type_text(&mut window, typed);
            let was = stamp(&window);
            go_away(&mut window, away);
            let what = format!("{away:?} with {typed}");
            let interval = window.session.repos().unwrap().watch_interval;
            match saved {
                Some(minutes) => assert_eq!((interval, stamp(&window)), (minutes, was + 1), "{what}: not saved once"),
                None => assert_eq!((interval, stamp(&window)), (DEFAULT_WATCH_INTERVAL, was), "{what}: something was written"),
            }
            let draft = &window.pages.panels.updating;
            assert!(!draft.editing && draft.error.is_none(), "{what}: the field still holds what was typed");
        }
    }
}

#[test]
fn the_interval_saves_on_enter_or_when_the_field_loses_the_keyboard_and_esc_puts_the_old_value_back() {
    let mut window = window_on(Category::Updating);
    let danger = crate::theme::palette(Mode::Light).danger;
    let interval = |window: &Running| window.session.repos().unwrap().watch_interval;
    // Under the row, how many repositories are watched now (the demo watches one).
    assert!(window.ink("Watching 1 repository").is_some(), "the watched repositories are not said");
    assert!(window.ink(updating::INTERVAL).is_some() && window.ink(devassist_core::repos::form::window_watch_hint()).is_some());
    // Empty, the field shows the default as its hint.
    into_interval(&mut window);
    window.frame(0.01, Vec::new());
    assert!(window.ink(&DEFAULT_WATCH_INTERVAL.to_string()).is_some(), "the default is not the field's hint");
    // Enter saves, once.
    type_text(&mut window, "12");
    let was = stamp(&window);
    press(&mut window, Key::Enter, None);
    assert_eq!((interval(&window), stamp(&window)), (12, was + 1));
    // A mistake stays in the field with the core's sentence under it, nothing written.
    for _ in 0..3 {
        press(&mut window, Key::Backspace, None);
    }
    type_text(&mut window, "0");
    let was = stamp(&window);
    press(&mut window, Key::Enter, None);
    window.frame(0.01, Vec::new());
    let said = "The interval is a number of minutes from 1 to 1440.";
    assert_eq!((window.pages.panels.updating.text.as_str(), window.pages.panels.updating.error.as_deref()), ("0", Some(said)));
    let (at, colour) = window.ink(said).expect("the mistake is not drawn");
    assert!(colour == danger && at.y >= updating_places(&window).line.control.bottom(), "the mistake is not under the field in the danger colour");
    assert_eq!((interval(&window), stamp(&window)), (12, was));
    // Esc puts the old value back; Settings stays.
    press(&mut window, Key::Escape, None);
    window.frame(0.01, Vec::new());
    let draft = &window.pages.panels.updating;
    assert_eq!((draft.text.as_str(), draft.error.is_none(), draft.editing), ("12", true, false));
    assert!(window.pages.panels.open().is_some(), "Esc closed Settings");
    // Losing the keyboard (Tab) saves.
    into_interval(&mut window);
    type_text(&mut window, "7");
    press(&mut window, Key::Tab, None);
    window.frame(0.01, Vec::new());
    assert_eq!(interval(&window), 7, "the field that lost the keyboard did not save");
    // Empty is the default.
    into_interval(&mut window);
    press(&mut window, Key::Enter, None);
    assert_eq!(interval(&window), DEFAULT_WATCH_INTERVAL);
}

#[test]
fn while_a_field_has_the_keyboard_no_settings_key_and_no_page_key_acts() {
    let mut window = window_on(Category::GitHub);
    let before = page_state(&window);
    open_field(&mut window, List::Accounts);
    press(&mut window, Key::Comma, Some(","));
    // Up and Down are the field's: they move its caret to the start and the end.
    press(&mut window, Key::ArrowUp, None);
    press(&mut window, Key::ArrowDown, None);
    window.frame(0.01, key_events(Key::Tab, Modifiers::CTRL, None));
    for (key, text) in [(Key::J, "j"), (Key::S, "s"), (Key::Slash, "/"), (Key::Space, " ")] {
        press(&mut window, key, Some(text));
    }
    assert_eq!(window.pages.panels.open(), Some(Panel::Settings(Category::GitHub)), "a key changed the category or closed Settings");
    assert_eq!(window.pages.panels.github.accounts.text, ",js/ ", "the keys were not typed into the field");
    assert_eq!(page_state(&window), before, "a key reached the page");
    // The same in Updating's field.
    let mut window = window_on(Category::Updating);
    into_interval(&mut window);
    press(&mut window, Key::Comma, Some(","));
    press(&mut window, Key::ArrowDown, None);
    window.frame(0.01, key_events(Key::Tab, Modifiers::CTRL, None));
    assert_eq!(window.pages.panels.open(), Some(Panel::Settings(Category::Updating)));
    assert_eq!(window.pages.panels.updating.text, ",");
}

#[test]
fn the_sign_in_panel_says_each_state_in_the_cores_words() {
    let failed = SignedIn::Failed { reason: "GitHub: no answer".into(), source: None };
    let refused = SignedIn::Failed { reason: "GitHub HTTP 401: Bad credentials".into(), source: Some(TokenSource::GhToken) };
    for signed_in in [SignedIn::No, failed, refused, SignedIn::NotAsked, SignedIn::As { login: "octo".into(), source: TokenSource::GhToken }] {
        let mut repos = demo::repos();
        repos.hold_signed_in(signed_in.clone());
        let mut window = Running::new(false, true, Session::demo(repos));
        window.pages.panels.ask(Panel::Settings(Category::GitHub));
        for after in [0.0, 0.1, 0.1] {
            window.frame(after, Vec::new());
        }
        let words = signed_in.words();
        for said in [words.headline.as_str(), words.line.as_str()] {
            assert!(window.ink(said).is_some(), "{signed_in:?}: {said} is not drawn");
        }
        assert_eq!(window.ink("Working").is_some(), words.working, "{signed_in:?}");
    }
}

#[test]
fn who_is_signed_in_is_asked_once_a_run_on_the_cores_worker() {
    static ASKS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    fn slow() -> SignedIn {
        ASKS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        std::thread::sleep(std::time::Duration::from_millis(150));
        SignedIn::As { login: "octo".into(), source: TokenSource::GithubToken }
    }
    // The counts are the whole process's: the tests that run git take turns with this one.
    let _live = crate::session::tests::live_git();
    let before = demo::tests::reached_now();
    let mut repos = devassist_core::repos::state::Repos::offline(devassist_core::repos::state::testing::test_settings());
    devassist_core::repos::state::testing::hold_github(&mut repos);
    let mut window = Running::new(false, true, Session::Live(Box::new(repos)));
    // Held GitHub answers at once and asks nobody; a fresh run asks through the seam.
    window.session.repos_mut().unwrap().ask_who_is_signed_in();
    assert_eq!(*window.session.repos().unwrap().signed_in(), SignedIn::NotAsked);
    let mut repos = devassist_core::repos::state::Repos::offline(devassist_core::repos::state::testing::test_settings());
    devassist_core::repos::state::testing::sign_in_source(&mut repos, slow);
    let mut window = Running::new(false, true, Session::Live(Box::new(repos)));
    // Not asked before GitHub is shown.
    window.pages.panels.ask(Panel::Settings(Category::Appearance));
    window.frame(0.0, Vec::new());
    window.frame(0.1, Vec::new());
    assert_eq!(*window.session.repos().unwrap().signed_in(), SignedIn::NotAsked);
    window.pages.panels.ask(Panel::Settings(Category::GitHub));
    window.frame(0.1, Vec::new());
    window.frame(0.01, Vec::new());
    assert!(window.ink("Asking GitHub who is signed in").is_some(), "the panel does not say it is asking");
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while *window.session.repos().unwrap().signed_in() == SignedIn::Asking && std::time::Instant::now() < deadline {
        // Asking keeps no frames coming: the window's tick stays idle, and still takes the answer in.
        assert_eq!(window.session.tick(), crate::theme::TICK_IDLE, "asking made the window busy");
        window.frame(0.05, Vec::new());
    }
    window.frame(0.05, Vec::new());
    assert!(window.ink("Signed in as octo").is_some(), "the answer is not shown");
    // Shown again, closed and opened: not asked again.
    press(&mut window, Key::Escape, None);
    window.pages.panels.ask(Panel::Settings(Category::GitHub));
    for _ in 0..3 {
        window.frame(0.1, Vec::new());
    }
    assert_eq!(ASKS.load(std::sync::atomic::Ordering::SeqCst), 1, "asked more than once");
    assert_eq!(demo::tests::reached_now(), before, "a program ran or the network was asked");
    window.session.close();
}

#[test]
fn a_setting_that_cannot_be_written_is_said_and_a_right_half_typed_one_is_not_lost_silently() {
    let root = Temp(std::env::temp_dir().join(format!("devassist-gui-github-{}", std::process::id())));
    let _ = std::fs::remove_dir_all(&root.0);
    std::fs::create_dir_all(&root.0).unwrap();
    let blocker = root.0.join("a-file");
    std::fs::write(&blocker, "").unwrap();
    let mut settings = devassist_core::repos::state::testing::test_settings();
    // The settings file's folder would lie under a file: every write fails.
    settings.config_path = blocker.join("devassist.toml");
    let mut repos = devassist_core::repos::state::Repos::offline(settings);
    devassist_core::repos::state::testing::hold_github(&mut repos);
    let mut window = Running::new(false, true, Session::Live(Box::new(repos)));
    window.pages.panels.ask(Panel::Settings(Category::GitHub));
    for after in [0.0, 0.1, 0.1] {
        window.frame(after, Vec::new());
    }
    let danger = crate::theme::palette(Mode::Light).danger;
    // The choice: the core's sentence in the danger colour, the old value kept.
    let choice = github_places(&window).choice;
    window.click(pos2(choice.right() - 20.0, choice.center().y), 0.6);
    let said = window.pages.panels.said.clone().expect("the failed write is not said");
    window.frame(0.01, Vec::new());
    assert_eq!(window.ink(&said).map(|(_, colour)| colour), Some(danger));
    assert_eq!(window.session.repos().unwrap().protocol, Protocol::Https, "the core did not keep its value");
    // An account typed and Enter: the sentence stays under the field.
    open_field(&mut window, List::Accounts);
    type_text(&mut window, "octo");
    press(&mut window, Key::Enter, None);
    window.frame(0.01, Vec::new());
    assert!(window.pages.panels.github.accounts.error.is_some(), "the failed add is not said under the field");
    // Typed and Settings closed: a right one that could not be written is said on the status line.
    window.click(settings_places(&window).close.center(), 0.6);
    window.frame(0.01, Vec::new());
    let repos = window.session.repos().unwrap();
    assert!(repos.status_error && !repos.status.is_empty(), "the lost account was not said: {}", repos.status);
    assert!(!repos.owners.iter().any(|owner| owner == "octo"));
    window.session.close();
}

#[test]
fn githubs_detail_scrolls_when_it_does_not_fit_and_a_control_with_the_keyboard_comes_into_view() {
    let mut window = demo_window();
    window.size = vec2(960.0, 400.0);
    window.pages.panels.ask(Panel::Settings(Category::GitHub));
    for after in [0.0, 0.1, 0.1] {
        window.frame(after, Vec::new());
    }
    let view = settings_places(&window).detail;
    assert!(github_places(&window).height > settings_places(&window).content.height(), "it fits: nothing to test");
    // Tab round to the switch: it is brought into view.
    for _ in 0..12 {
        press(&mut window, Key::Tab, None);
        if focused(&window) == Some(gh::pulls_id()) {
            break;
        }
    }
    assert_eq!(focused(&window), Some(gh::pulls_id()));
    let switch = github_places(&window).switch;
    assert!(window.pages.panels.scroll() > 0.0 && switch.bottom() <= view.bottom() && switch.top() >= view.top(), "the switch is out of view");
    // The wheel scrolls back to the top, no further.
    for _ in 0..20 {
        window.frame(0.05, vec![Event::PointerMoved(view.center()), crate::dialogs::testing::wheel(400.0)]);
    }
    for _ in 0..10 {
        window.frame(0.1, Vec::new());
    }
    window.ctx.memory_mut(|memory| memory.surrender_focus(gh::pulls_id()));
    for _ in 0..20 {
        window.frame(0.05, vec![Event::PointerMoved(view.center()), crate::dialogs::testing::wheel(400.0)]);
    }
    for _ in 0..10 {
        window.frame(0.1, Vec::new());
    }
    assert!(window.pages.panels.scroll().abs() < 1e-3, "scrolled {}", window.pages.panels.scroll());
}

#[test]
fn the_demo_walks_github_and_updating_and_nothing_is_reached() {
    let _live = crate::session::tests::live_git();
    let before = demo::tests::reached_now();
    let mut window = window_on(Category::GitHub);
    // Every control: each chip's "x", each +, each field with Enter and Esc, each option, the switch.
    window.click(crate::widgets::chip_remove(github_places(&window).accounts.chips[1]).center(), 0.6);
    for list in [List::Accounts, List::Pinned] {
        open_field(&mut window, list);
        type_text(&mut window, if list == List::Accounts { "octo" } else { "acme/api" });
        press(&mut window, Key::Enter, None);
        window.frame(0.01, Vec::new());
        open_field(&mut window, list);
        press(&mut window, Key::Escape, None);
    }
    window.click(crate::widgets::chip_remove(github_places(&window).pinned.chips[0]).center(), 0.6);
    let choice = github_places(&window).choice;
    for x in [choice.right() - 20.0, choice.right() - 60.0, choice.left() + 20.0] {
        window.click(pos2(x, choice.center().y), 0.6);
    }
    window.click(github_places(&window).switch.center(), 0.6);
    // Updating's field: Enter, a mistake, Esc.
    window.click(settings_places(&window).rows[Category::Updating.index()].center(), 0.6);
    window.frame(0.01, Vec::new());
    into_interval(&mut window);
    type_text(&mut window, "15");
    press(&mut window, Key::Enter, None);
    into_interval(&mut window);
    type_text(&mut window, "0");
    press(&mut window, Key::Enter, None);
    press(&mut window, Key::Escape, None);
    press(&mut window, Key::Escape, None);
    window.frame(0.01, Vec::new());
    assert!(window.pages.panels.open().is_none(), "the second Esc did not close Settings");
    let repos = window.session.repos().unwrap();
    assert_eq!((repos.owners.clone(), repos.watch_interval), (vec!["AsP3X".to_owned(), "octo".to_owned()], 15));
    assert!(repos.work_held() && !repos.busy && repos.queue.is_empty(), "the demo's work is no longer held");
    assert!(!repos.config_path.exists(), "the demo wrote its settings");
    assert_eq!(demo::tests::reached_now(), before, "a program ran, the network was asked, or the disk read");
}

#[test]
fn github_and_updating_at_rest_ask_for_no_frame() {
    for category in [Category::GitHub, Category::Updating] {
        let mut window = Running::new(true, true, Session::demo(demo::repos()));
        window.pages.panels.ask(Panel::Settings(category));
        for after in [0.0, 0.01, 0.5, 0.5, 0.5] {
            window.frame(after, Vec::new());
        }
        assert!(shows_settings(&window));
        assert!(!window.repaint, "{category:?} at rest asks for frames");
        assert_eq!(window.delay, std::time::Duration::MAX, "{category:?} at rest asks for a frame later");
    }
}

// DevAssist, the version card and the update (Task 6 of the settings plan).

use super::devassist;
use super::version::{self, Version};
use devassist_core::repos::state::Queued;
use devassist_core::update::{Program, Release, UpdateState, Updater, megabytes};

/// The demo's window at rest with Settings open on `DevAssist`, its updater held in `state`, motion off.
fn devassist_window(state: UpdateState) -> Running {
    devassist_window_over(Session::demo(demo::repos()), Version::held(state))
}

/// A window over `session` at rest with Settings open on `DevAssist`, with `version` as its updater, motion off.
fn devassist_window_over(session: Session, version: Version) -> Running {
    let mut window = Running::new(false, true, session);
    *window.pages.panels.version_mut() = version;
    window.pages.panels.ask(Panel::Settings(Category::DevAssist));
    for after in [0.0, 0.1, 0.1] {
        window.frame(after, Vec::new());
    }
    assert!(shows_settings(&window), "Settings is not shown");
    window
}

/// `DevAssist`'s places in `window` at its scroll, laid out with the window's faces.
fn devassist_places(window: &Running) -> devassist::Places {
    let view = devassist::View::of(window.session.repos().unwrap(), window.pages.panels.version());
    let draft = window.pages.panels.title_draft().clone();
    let content = settings_places(window).content;
    let scroll = window.pages.panels.scroll();
    let mut places = None;
    let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, window.size)), ..Default::default() };
    crate::widgets::tests::context()
        .run_ui(input, |ui| places = Some(devassist::places(ui.painter(), content, scroll, &view, &draft)))
        .drop_without_applying_deltas();
    places.unwrap()
}

/// The demo's made-up release without the window's file: what every release before the window's first one is.
fn release_without_window() -> Release {
    let mut release = demo::release();
    let name = Program::Window.asset_name(&release.version);
    release.assets.retain(|asset| asset.name != name);
    release
}

/// Every state the card shows, with the words the core says for it.
fn every_state() -> Vec<UpdateState> {
    vec![
        UpdateState::Unknown,
        UpdateState::Checking,
        UpdateState::Current,
        UpdateState::Available(demo::release()),
        UpdateState::Available(release_without_window()),
        UpdateState::Installing { release: demo::release(), done: demo::DOWNLOADED.0, total: demo::DOWNLOADED.1 },
        UpdateState::Installed(demo::newer_version()),
        UpdateState::Failed(demo::CHECKSUM_FAILED.to_owned()),
    ]
}

/// Whether a frame of `window` so far asked the window to close.
fn closed(window: &Running) -> bool {
    window.commands.iter().any(|command| matches!(command, egui::ViewportCommand::Close))
}

/// The window's card button with `label`, where it stands.
fn card_button(window: &Running, label: &str) -> Rect {
    devassist_places(window).card.buttons.iter().find(|(_, button, _)| button.label == label).map(|(rect, ..)| *rect).expect(label)
}

#[test]
fn the_card_says_each_state_in_the_cores_words_less_the_buttons_that_only_close() {
    for state in every_state() {
        let window = devassist_window(state.clone());
        let words = Updater::held(Program::Window, state.clone()).words();
        let what = format!("{state:?}");
        assert!(window.ink(&words.headline).is_some(), "{what}: the headline is not drawn");
        assert!(window.ink(&version::running()).is_some(), "{what}: the version that runs is not said");
        if !words.lines.is_empty() {
            assert!(window.ink(&words.lines.join("\n")).is_some(), "{what}: the lines are not drawn");
        }
        for button in &words.buttons {
            let drawn = window.ink(button.label).is_some();
            let closes = button.does == devassist_core::update::Action::Close;
            assert_eq!(drawn, !closes, "{what}: {} drawn {drawn}", button.label);
        }
        // The mark before the headline is the core's: none, done or failed.
        assert_eq!(devassist_places(&window).card.mark.map(|(mark, _)| mark), words.mark, "{what}");
    }
}

#[test]
fn the_bar_shows_how_far_the_download_is_and_its_megabytes() {
    let (done, total) = demo::DOWNLOADED;
    let window = devassist_window(UpdateState::Installing { release: demo::release(), done, total });
    assert!(window.ink(&format!("{} of {}", megabytes(done), megabytes(total))).is_some(), "the megabytes are not said");
    let places = devassist_places(&window);
    let (bar, fraction) = places.card.bar.expect("no bar while downloading");
    #[expect(clippy::cast_precision_loss, reason = "the test's sizes are far below 2^52")]
    let share = done as f64 / total as f64;
    assert!(fraction.is_some_and(|fraction| (fraction - share).abs() < 1e-9), "{fraction:?}");
    assert!((bar.width() - (places.card.rect.width() - 2.0 * crate::theme::SIGNED_IN_PAD)).abs() < 1e-3, "the bar is not across the card");
    assert!((bar.height() - crate::theme::PROGRESS_HEIGHT).abs() < 1e-3);
    // Its size not known yet: the track alone. Any other state: no bar.
    let window = devassist_window(UpdateState::Installing { release: demo::release(), done: 0, total: 0 });
    assert_eq!(devassist_places(&window).card.bar.map(|(_, fraction)| fraction), Some(None));
    for state in [UpdateState::Current, UpdateState::Installed(demo::newer_version())] {
        assert!(devassist_places(&devassist_window(state)).card.bar.is_none());
    }
}

#[test]
fn install_is_offered_only_with_the_windows_file_and_checksums_else_the_release_page() {
    let mut without_sums = demo::release();
    without_sums.sums = None;
    for (release, offered) in
        [(demo::release(), devassist_core::update::SYSTEM_HAS_DOWNLOADS), (release_without_window(), false), (without_sums, false)]
    {
        let window = devassist_window(UpdateState::Available(release.clone()));
        let what = format!("{:?}", release.assets.iter().map(|asset| asset.name.as_str()).collect::<Vec<_>>());
        assert_eq!(window.ink("Install").is_some(), offered, "{what}: Install");
        assert_eq!(window.ink("Open the release page").is_some(), !offered, "{what}: the release page");
    }
}

#[test]
fn the_release_page_opens_only_from_a_live_updater_and_a_failure_is_said() {
    let release = release_without_window();
    // Held (a demo): the press opens nothing.
    let before = version::tests::tried();
    let mut window = devassist_window(UpdateState::Available(release.clone()));
    window.click(card_button(&window, "Open the release page").center(), 0.6);
    assert_eq!(window.pages.panels.version().updater().state(), &UpdateState::Available(release.clone()));
    assert_eq!(version::tests::tried(), before, "a held updater opened a page");
    // Live: through the seam, once; what it could not do is said in the card in the danger colour.
    let live = Version::held(UpdateState::Available(release.clone())).live_with(version::tests::refused());
    let mut window = devassist_window_over(Session::demo(demo::repos()), live);
    window.click(card_button(&window, "Open the release page").center(), 0.6);
    window.frame(0.01, Vec::new());
    assert_eq!(version::tests::tried().1, before.1 + 1, "the page was not asked for once");
    let (_, colour) = window.ink(version::tests::REFUSED).expect("the failure is not said");
    assert_eq!(colour, crate::theme::palette(Mode::Light).danger_small);
}

/// What the status bar says while the demo's newer version is out.
fn news_out() -> String {
    format!("Version {} is out", demo::newer_version())
}

#[test]
fn the_demos_newer_version_is_one_minor_above_the_running_one() {
    let newer = demo::newer_version();
    assert!(devassist_core::update::is_newer(&newer, devassist_core::update::VERSION), "{newer} is not newer");
    let [major, minor] = [0, 1].map(|at| devassist_core::update::VERSION.split('.').nth(at).unwrap().parse::<u64>().unwrap());
    assert_eq!(newer, format!("{major}.{}.0", minor + 1));
    assert_eq!(demo::release().version, newer);
}

#[test]
fn the_status_bar_says_the_news_with_a_capital_and_a_click_opens_devassist() {
    assert_eq!(version::notice_words("version 9.0.0 is out"), "Version 9.0.0 is out");
    assert_eq!(version::notice_words("version 9.0.0 runs after a restart"), "Version 9.0.0 runs after a restart");
    // The core's own words stay as the terminal app says them.
    let held = Updater::held(Program::Window, UpdateState::Available(demo::release()));
    let newer = demo::newer_version();
    assert_eq!(held.notice(), Some(format!("version {newer} is out")));
    let (out, after_restart) = (format!("Version {newer} is out"), format!("Version {newer} runs after a restart"));
    for (state, news) in [
        (UpdateState::Available(demo::release()), Some(out.as_str())),
        (UpdateState::Installed(newer.clone()), Some(after_restart.as_str())),
        (UpdateState::Current, None),
        (UpdateState::Failed(demo::CHECKSUM_FAILED.to_owned()), None),
    ] {
        let mut window = demo_window();
        window.pages.panels.hold_version(state.clone());
        window.frame(0.01, Vec::new());
        let status = window.layout().status;
        let drawn = news.and_then(|news| window.ink(news));
        assert_eq!(drawn.is_some(), news.is_some(), "{state:?}");
        let Some((at, _)) = drawn else { continue };
        assert!(status.contains(at) && at.x > status.center().x, "{state:?}: the news is not at the status bar's right end");
        let before = page_state(&window);
        window.click(pos2(at.x + 10.0, status.center().y), 0.6);
        window.frame(0.01, Vec::new());
        assert_eq!(window.pages.panels.open(), Some(Panel::Settings(Category::DevAssist)), "{state:?}: the click did not open the card");
        assert_eq!(page_state(&window), before, "{state:?}: the click reached the page");
        // Under Settings the news takes no press: the click lands on the scrim, which closes Settings.
        window.pages.panels.ask(Panel::Settings(Category::Appearance));
        window.frame(0.01, Vec::new());
        window.click(pos2(at.x + 10.0, status.center().y), 0.6);
        window.frame(0.01, Vec::new());
        assert_eq!(window.pages.panels.open(), None, "{state:?}: the news was pressed under Settings");
    }
}

#[test]
fn restart_waits_for_the_running_work_then_settles_closes_the_session_and_starts_the_new_version() {
    let installed = || UpdateState::Installed(demo::newer_version());
    let live = || Version::held(installed()).live_with(version::tests::agreeing());
    let mut window = devassist_window_over(Session::demo(demo::repos()), live());
    let before = version::tests::tried();
    // Work waits: the button is off, says so, takes no press and no keyboard.
    window.session.repos_mut().unwrap().queue.push_back(Queued::Refresh);
    window.frame(0.01, Vec::new());
    assert!(window.ink(version::WAITS).is_some() && window.ink("Restart now").is_none(), "the button does not say it waits");
    window.click(card_button(&window, "Restart now").center(), 0.6);
    for _ in 0..8 {
        press(&mut window, Key::Tab, None);
        assert_ne!(focused(&window), Some(version::button_id(0)), "Tab reached the button that is off");
    }
    assert_eq!(version::tests::tried(), before, "a program was started while work waits");
    assert!(!window.session.repos().unwrap().should_quit && !closed(&window));
    // The work is done: a title half typed is saved, the session closes, the new version starts with this one's options,
    // and the window closes.
    window.session.repos_mut().unwrap().queue.clear();
    window.frame(0.01, Vec::new());
    for _ in 0..6 {
        if focused(&window) == Some(devassist::field_id()) {
            break;
        }
        press(&mut window, Key::Tab, None);
    }
    type_text(&mut window, "Desk");
    window.click(card_button(&window, "Restart now").center(), 0.6);
    let repos = window.session.repos().unwrap();
    assert_eq!(repos.custom_title.as_deref(), Some("Desk"), "the half-typed title was lost");
    assert!(repos.should_quit, "the session was not closed");
    assert_eq!(version::tests::tried().0, before.0 + 1, "the new version was not started once");
    let (exe, args) = devassist_core::update::restart_command().unwrap();
    assert_eq!(version::tests::started(), Some((exe, args)), "not started as `update::restart_command` says");
    assert!(closed(&window), "the window did not close");
    // A start that fails is said in the card, and the window stays.
    let refused = Version::held(installed()).live_with(version::tests::refused());
    let mut window = devassist_window_over(Session::demo(demo::repos()), refused);
    window.click(card_button(&window, "Restart now").center(), 0.6);
    window.frame(0.01, Vec::new());
    assert!(window.ink(version::tests::REFUSED).is_some(), "the failed start is not said");
    assert!(!closed(&window), "the window closed");
    // A start that failed closed nothing: the session goes on as it was.
    assert!(!window.session.repos().unwrap().should_quit, "the session was closed for a start that failed");
    // A held updater (a demo) never restarts.
    let before = version::tests::tried();
    let mut window = devassist_window(installed());
    window.click(card_button(&window, "Restart now").center(), 0.6);
    assert_eq!(version::tests::tried(), before);
    assert!(!window.session.repos().unwrap().should_quit && !closed(&window));
}

#[test]
fn nothing_looks_for_an_update_in_a_demo_a_picture_a_frame_log_or_with_no_update_check() {
    use crate::launch::Launch;
    use version::Start;
    let _live = crate::session::tests::live_git();
    let before = demo::tests::reached_now();
    let live = |update_check: bool| {
        let settings = devassist_core::config::Settings { update_check, ..devassist_core::repos::state::testing::test_settings() };
        Session::Live(Box::new(devassist_core::repos::state::Repos::offline(settings)))
    };
    let picture = Launch { screenshot: Some(std::env::temp_dir().join("devassist-gui-never-written.png")), ..Launch::default() };
    let demo_launch = Launch { demo: true, ..Launch::default() };
    let bench = Launch { demo: true, bench: Some(std::env::temp_dir().join("devassist-gui-never-written.log")), ..Launch::default() };
    let no_check = Launch { no_update_check: true, ..Launch::default() };
    let cases = [
        ("a demo", &demo_launch, Session::demo(demo::repos()), Start::Held),
        ("a picture", &picture, live(true), Start::Held),
        ("a frame log", &bench, Session::demo(demo::repos()), Start::Held),
        ("--no-update-check", &no_check, live(true), Start::Live { look: false }),
        ("look at start off", &Launch::default(), live(false), Start::Live { look: false }),
        ("a broken settings file", &Launch::default(), Session::Broken("x".to_owned()), Start::Live { look: false }),
        ("a window looked at", &Launch::default(), live(true), Start::Live { look: true }),
    ];
    for (what, launch, mut session, start) in cases {
        assert_eq!(version::start_for(launch, &session), start, "{what}");
        let mut panels = Panels::for_launch(launch);
        panels.start_update(launch, &session);
        assert_eq!(panels.version().live(), start != Start::Held, "{what}");
        // A test build's updater is held whatever the start: it never looks.
        assert_eq!(panels.version().updater().state(), &UpdateState::Unknown, "{what}");
        assert_eq!(panels.tick_version(), (false, None), "{what}");
        session.close();
    }
    assert_eq!(demo::tests::reached_now(), before, "a program ran, the network was asked, or the disk read");
}

#[test]
fn try_again_looks_again_and_each_failure_says_the_cores_words_and_leaves_nothing_half_shown() {
    let reasons = [
        "could not reach GitHub: connection refused".to_owned(),
        format!("Version {} has no download for this system. Get it from {}", demo::newer_version(), demo::release().page),
        format!("Version {} has no checksum file, so the download cannot be verified.", demo::newer_version()),
        demo::CHECKSUM_FAILED.to_owned(),
        "could not write the download: the disk is full".to_owned(),
        "could not move devassist.exe aside: Access is denied. (os error 5)".to_owned(),
    ];
    let danger = crate::theme::palette(Mode::Light).danger_small;
    for reason in reasons {
        let mut window = devassist_window(UpdateState::Failed(reason.clone()));
        let (_, colour) = window.ink(&reason).unwrap_or_else(|| panic!("{reason}: not said"));
        assert_eq!(colour, danger, "{reason}");
        assert!(window.ink("That did not work.").is_some(), "{reason}");
        window.click(card_button(&window, "Try again").center(), 0.6);
        assert_eq!(window.pages.panels.version().done, [version::Asked::Look], "{reason}: Try again did not look");
        // The look under way: the card says so, and nothing of the failure stays.
        window.pages.panels.version_mut().updater_mut().state = UpdateState::Checking;
        window.frame(0.01, Vec::new());
        assert!(window.ink("Looking for a newer version…").is_some(), "{reason}");
        for gone in [reason.as_str(), "That did not work.", "Try again"] {
            assert!(window.ink(gone).is_none(), "{reason}: {gone} is still shown");
        }
    }
}

#[test]
fn a_look_under_way_keeps_no_frames_coming_and_a_download_asks_for_them() {
    let mut checking = Version::held(UpdateState::Checking).live_with(version::tests::refused());
    let downloading = |live: bool| {
        let held = Version::held(UpdateState::Installing { release: demo::release(), done: 1, total: 2 });
        if live { held.live_with(version::tests::refused()) } else { held }
    };
    assert_eq!(checking.tick(), (false, None), "a look under way keeps the window awake");
    assert_eq!(downloading(true).tick(), (false, Some(crate::theme::TICK_BUSY)), "a download asks for no frames");
    assert_eq!(downloading(false).tick(), (false, None), "a held download (a demo's) asks for frames");
    // The card at rest, in each state: no frame asked for.
    for state in every_state() {
        let mut window = Running::new(true, true, Session::demo(demo::repos()));
        window.pages.panels.hold_version(state.clone());
        window.pages.panels.ask(Panel::Settings(Category::DevAssist));
        for after in [0.0, 0.01, 0.5, 0.5, 0.5] {
            window.frame(after, Vec::new());
        }
        assert!(shows_settings(&window));
        assert!(!window.repaint, "{state:?}: the card at rest asks for frames");
        assert_eq!(window.delay, std::time::Duration::MAX, "{state:?}: the card at rest asks for a frame later");
    }
}

/// Gives the title's field the keyboard by Tab and empties it.
fn into_title(window: &mut Running) {
    for _ in 0..8 {
        if focused(window) == Some(devassist::field_id()) {
            break;
        }
        press(window, Key::Tab, None);
    }
    assert_eq!(focused(window), Some(devassist::field_id()), "Tab did not reach the title");
    for _ in 0..(window.pages.panels.title_draft().text.chars().count() + 2) {
        press(window, Key::Backspace, None);
    }
    assert_eq!(window.pages.panels.title_draft().text, "", "the field is not empty");
}

#[test]
fn the_title_saves_on_enter_or_when_the_field_loses_the_keyboard_and_esc_puts_the_old_value_back() {
    let mut window = devassist_window(UpdateState::Current);
    let title = |window: &Running| {
        let repos = window.session.repos().unwrap();
        (repos.title.clone(), repos.custom_title.clone())
    };
    assert!(window.ink(devassist::TITLE).is_some() && window.ink(devassist_core::repos::form::Field::Title.hint()).is_some());
    // Empty, the field shows the default as its hint.
    into_title(&mut window);
    window.frame(0.01, Vec::new());
    // (The category's row says "DevAssist" too: the field is drawn after it, so its hint is the last one painted.)
    let (hint, _) = window.ink(devassist_core::config::APP_NAME).expect("no DevAssist drawn");
    assert!(devassist_places(&window).field.contains(hint), "the default is not the field's hint");
    // Enter saves, once.
    type_text(&mut window, "Desk");
    let was = stamp(&window);
    press(&mut window, Key::Enter, None);
    assert_eq!((title(&window), stamp(&window)), (("Desk".to_owned(), Some("Desk".to_owned())), was + 1));
    // Esc puts the old value back; Settings stays.
    into_title(&mut window);
    type_text(&mut window, "Tools");
    press(&mut window, Key::Escape, None);
    window.frame(0.01, Vec::new());
    let draft = window.pages.panels.title_draft();
    assert_eq!((draft.text.as_str(), draft.editing), ("Desk", false));
    assert_eq!(title(&window).1.as_deref(), Some("Desk"));
    assert!(window.pages.panels.open().is_some(), "Esc closed Settings");
    // Losing the keyboard (Tab) saves.
    into_title(&mut window);
    type_text(&mut window, "Bench");
    press(&mut window, Key::Tab, None);
    window.frame(0.01, Vec::new());
    assert_eq!(title(&window).1.as_deref(), Some("Bench"), "the field that lost the keyboard did not save");
    // Empty is the default.
    into_title(&mut window);
    press(&mut window, Key::Enter, None);
    assert_eq!(title(&window), (devassist_core::config::APP_NAME.to_owned(), None));
}

#[test]
fn a_half_typed_title_is_saved_whichever_way_it_goes_and_kept_when_the_window_loses_its_focus() {
    let other_category = |window: &mut Running| window.click(settings_places(window).rows[Category::GitHub.index()].center(), 0.6);
    for typed in ["Desk", ""] {
        let expected = (!typed.is_empty()).then(|| typed.to_owned());
        for away in [Some(Away::Close), Some(Away::Scrim), Some(Away::Dialog), None] {
            let mut window = devassist_window(UpdateState::Current);
            window.session.repos_mut().unwrap().set_title_text("Before").unwrap();
            window.frame(0.01, Vec::new());
            into_title(&mut window);
            type_text(&mut window, typed);
            let was = stamp(&window);
            if let Some(away) = away {
                go_away(&mut window, away);
            } else {
                other_category(&mut window);
                window.frame(0.01, Vec::new());
            }
            let what = format!("{away:?} with {typed:?}");
            assert_eq!((window.session.repos().unwrap().custom_title.clone(), stamp(&window)), (expected.clone(), was + 1), "{what}");
            let draft = window.pages.panels.title_draft();
            assert!(!draft.editing && draft.error.is_none(), "{what}: the field still holds what was typed");
        }
    }
    // The window loses its focus: the text stays, nothing is saved; Settings closed later, it is saved.
    let mut window = devassist_window(UpdateState::Current);
    into_title(&mut window);
    type_text(&mut window, "Desk");
    let was = stamp(&window);
    go_away(&mut window, Away::Unfocused);
    window.frame(0.01, vec![Event::WindowFocused(true)]);
    window.frame(0.01, Vec::new());
    let draft = window.pages.panels.title_draft();
    assert_eq!((draft.text.as_str(), draft.editing, stamp(&window)), ("Desk", true, was), "the field changed or saved");
    assert_ne!(focused(&window), Some(devassist::field_id()), "the field keeps the keyboard");
    go_away(&mut window, Away::Close);
    assert_eq!(window.session.repos().unwrap().custom_title.as_deref(), Some("Desk"), "not settled on close");
    // A window that closes saves it too.
    let mut window = devassist_window(UpdateState::Current);
    into_title(&mut window);
    type_text(&mut window, "Shut");
    window.pages.panels.settle_now(&mut window.session);
    assert_eq!(window.session.repos().unwrap().custom_title.as_deref(), Some("Shut"));
}

#[test]
fn the_switch_saves_look_at_start_once_per_press() {
    let mut window = devassist_window(UpdateState::Current);
    let on = window.session.repos().unwrap().update_check();
    for turn in [!on, on] {
        let was = stamp(&window);
        window.click(devassist_places(&window).switch.center(), 0.6);
        assert_eq!((window.session.repos().unwrap().update_check(), stamp(&window)), (turn, was + 1));
    }
    assert!(window.ink(devassist::LOOK_AT_START).is_some() && window.ink(devassist::LOOK_ABOUT).is_some());
}

#[test]
fn open_the_settings_file_says_there_is_none_yet_and_opens_nothing_in_a_demo() {
    let _live = crate::session::tests::live_git();
    let before = demo::tests::reached_now();
    // A live session whose settings file was never written.
    let mut repos = devassist_core::repos::state::Repos::offline(devassist_core::repos::state::testing::test_settings());
    devassist_core::repos::state::testing::hold_github(&mut repos);
    assert!(!repos.config_path.exists());
    let mut window = devassist_window_over(Session::Live(Box::new(repos)), Version::default());
    window.click(devassist_places(&window).open.center(), 0.6);
    window.frame(0.01, Vec::new());
    assert_eq!(window.pages.panels.said.as_deref(), Some(devassist::NO_FILE_YET));
    assert!(window.ink(devassist::NO_FILE_YET).is_some(), "the sentence is not drawn");
    window.session.close();
    // A demo: nothing.
    let mut window = devassist_window(UpdateState::Current);
    window.click(devassist_places(&window).open.center(), 0.6);
    assert_eq!(window.pages.panels.said, None);
    assert_eq!(demo::tests::reached_now(), before, "a program ran, the network was asked, or the disk read");
}

#[test]
fn open_the_settings_file_goes_through_the_test_stand_in_and_starts_no_program() {
    let _live = crate::session::tests::live_git();
    // A live session whose settings file is there (a test's own file in the temporary folder).
    let mut repos = devassist_core::repos::state::Repos::offline(devassist_core::repos::state::testing::test_settings());
    devassist_core::repos::state::testing::hold_github(&mut repos);
    let path = repos.config_path.clone();
    std::fs::write(&path, "").unwrap();
    let (opened, programs) = (version::tests::files_opened(), demo::tests::reached_now()[0]);
    let mut window = devassist_window_over(Session::Live(Box::new(repos)), Version::default());
    window.click(devassist_places(&window).open.center(), 0.6);
    window.frame(0.01, Vec::new());
    window.session.close();
    let _ = std::fs::remove_file(&path);
    assert_eq!(version::tests::files_opened(), opened + 1, "the file was not asked for once through the stand-in");
    assert_eq!(window.pages.panels.said.as_deref(), Some(version::tests::REFUSED));
    assert_eq!(demo::tests::reached_now()[0], programs, "a program was started");
}

#[test]
fn the_settings_files_path_is_cut_in_the_middle_to_fit() {
    let long = std::env::temp_dir().join("a folder with a rather long name for the settings").join("and another one under it").join("devassist.toml");
    let settings = devassist_core::config::Settings { config_path: long.clone(), ..devassist_core::repos::state::testing::test_settings() };
    let mut repos = devassist_core::repos::state::Repos::offline(settings);
    devassist_core::repos::state::testing::hold_github(&mut repos);
    let mut window = Running::new(false, true, Session::Live(Box::new(repos)));
    window.size = vec2(MIN_WINDOW[0], MIN_WINDOW[1]);
    window.pages.panels.ask(Panel::Settings(Category::DevAssist));
    for after in [0.0, 0.1, 0.1] {
        window.frame(after, Vec::new());
    }
    let places = devassist_places(&window);
    let full = long.display().to_string();
    assert!(places.path.contains('…') && places.path.chars().count() < full.chars().count(), "not cut: {}", places.path);
    assert!(places.path.ends_with("devassist.toml"), "the file's name is cut: {}", places.path);
    assert!(window.ink(&places.path).is_some(), "the cut path is not drawn");
    let file = &places.lines[2];
    assert!(file.about.size().x <= file.words.width() + 1e-3, "the cut path does not fit");
    assert!(file.words.right() < places.open.left(), "the path runs under the button");
    window.session.close();
}

#[test]
fn long_release_notes_scroll_inside_the_card_and_the_detail_stays() {
    let mut release = demo::release();
    release.notes = (1..=30).map(|line| format!("Change number {line}.")).collect::<Vec<_>>().join("\n");
    let mut window = devassist_window(UpdateState::Available(release));
    // A window low enough that the detail does not fit either: the wheel could move both.
    window.size = vec2(960.0, 400.0);
    for after in [0.1, 0.1] {
        window.frame(after, Vec::new());
    }
    assert!(devassist_places(&window).height > settings_places(&window).content.height(), "the detail fits: nothing to test");
    let lines = devassist_places(&window).card.lines.expect("no notes");
    assert!((lines.view.height() - crate::theme::VERSION_NOTES_MOST).abs() < 1e-3 && lines.most > 0.0, "the notes are not cut to the card");
    for _ in 0..10 {
        window.frame(0.05, vec![Event::PointerMoved(lines.view.center()), crate::dialogs::testing::wheel(-200.0)]);
    }
    for _ in 0..10 {
        window.frame(0.1, Vec::new());
    }
    let scrolled = window.pages.panels.devassist.notes_scroll;
    assert!((scrolled - lines.most).abs() < 1e-3, "the notes scrolled {scrolled} of {}", lines.most);
    assert!(window.pages.panels.scroll().abs() < 1e-3, "the detail scrolled with the notes");
    // Over the rows under the card, the wheel moves the detail.
    // (The card's headline: in view, and not over the notes.)
    let below = devassist_places(&window).card.headline.1 + vec2(4.0, 4.0);
    for _ in 0..10 {
        window.frame(0.05, vec![Event::PointerMoved(below), crate::dialogs::testing::wheel(-200.0)]);
    }
    for _ in 0..10 {
        window.frame(0.1, Vec::new());
    }
    assert!(window.pages.panels.scroll() > 0.0, "the detail did not scroll");
    // Another state: the notes start at their top again.
    window.pages.panels.version_mut().updater_mut().state = UpdateState::Current;
    window.frame(0.01, Vec::new());
    assert!(window.pages.panels.devassist.notes_scroll.abs() < 1e-3);
}

#[test]
fn a_demo_shown_with_the_card_holds_its_updater_in_the_shows_state() {
    use crate::launch::Launch;
    for name in [demo::SETTINGS_DEVASSIST, demo::VERSION_AVAILABLE, demo::VERSION_INSTALLING, demo::VERSION_INSTALLED, demo::VERSION_FAILED] {
        let launch = Launch { demo: true, show: Some(name.to_owned()), ..Launch::default() };
        let session = Session::start(Err("ignored in a demo".into()), &launch);
        let mut panels = Panels::for_launch(&launch);
        panels.start_update(&launch, &session);
        assert_eq!(panels.open(), Some(Panel::Settings(Category::DevAssist)), "{name}");
        assert!(!panels.version().live(), "{name}: the demo's updater is not held");
        assert_eq!(Some(panels.version().updater().state().clone()), demo::version_shown(name), "{name}");
    }
}

#[test]
fn the_demo_walks_devassist_and_nothing_is_reached() {
    let _live = crate::session::tests::live_git();
    let before = demo::tests::reached_now();
    let tried = version::tests::tried();
    // Every button of the card in each of its states.
    for (state, label) in [
        (UpdateState::Current, "Look again"),
        (UpdateState::Available(demo::release()), if devassist_core::update::SYSTEM_HAS_DOWNLOADS { "Install" } else { "Open the release page" }),
        (UpdateState::Available(release_without_window()), "Open the release page"),
        (UpdateState::Installed(demo::newer_version()), "Restart now"),
        (UpdateState::Failed(demo::CHECKSUM_FAILED.to_owned()), "Try again"),
    ] {
        let mut window = devassist_window(state.clone());
        window.click(card_button(&window, label).center(), 0.6);
        window.frame(0.01, Vec::new());
        assert_eq!(window.pages.panels.version().updater().state(), &state, "{label}: the held updater changed");
        assert!(!closed(&window) && window.pages.panels.version().said().is_none(), "{label}");
    }
    // The switch, the title (Enter, Esc), "Open the settings file", and the status bar's news.
    let mut window = devassist_window(UpdateState::Available(demo::release()));
    let places = devassist_places(&window);
    window.click(places.switch.center(), 0.6);
    into_title(&mut window);
    type_text(&mut window, "Desk");
    press(&mut window, Key::Enter, None);
    into_title(&mut window);
    type_text(&mut window, "Tools");
    press(&mut window, Key::Escape, None);
    window.click(devassist_places(&window).open.center(), 0.6);
    press(&mut window, Key::Escape, None);
    window.frame(0.01, Vec::new());
    assert!(window.pages.panels.open().is_none());
    let (at, _) = window.ink(&news_out()).expect("no news");
    window.click(pos2(at.x + 10.0, window.layout().status.center().y), 0.6);
    window.frame(0.01, Vec::new());
    assert_eq!(window.pages.panels.open(), Some(Panel::Settings(Category::DevAssist)));
    let repos = window.session.repos().unwrap();
    assert_eq!(repos.custom_title.as_deref(), Some("Desk"), "the walk did not press what it pressed");
    assert!(repos.work_held() && !repos.busy && repos.queue.is_empty(), "the demo's work is no longer held");
    assert!(!repos.config_path.exists(), "the demo wrote its settings");
    assert_eq!(version::tests::tried(), tried, "a program was started or a page opened");
    assert_eq!(demo::tests::reached_now(), before, "a program ran, the network was asked, or the disk read");
}

// The fix round of Task 6 (its review: S1, S2, S3, N1, N2, N4, N6, and the ruling on the news's click).

#[test]
fn a_quiet_look_that_failed_while_the_card_is_shown_is_made_again_out_loud() {
    // The quiet look of the start is under way when the person opens DevAssist: nothing more is asked then.
    let mut window = devassist_window(UpdateState::Checking);
    window.pages.panels.version_mut().updater_mut().quiet = true;
    window.frame(0.01, Vec::new());
    assert!(window.pages.panels.version().looks.is_empty(), "a look was asked while one ran");
    // It fails, quietly: the state goes back to "nothing known", which would show "Looking…" with no button.
    let failed = devassist_core::update::Msg::Found(Err("could not reach GitHub: connection refused".to_owned()));
    window.pages.panels.version_mut().updater_mut().on_msg(failed);
    assert_eq!(window.pages.panels.version().updater().state(), &UpdateState::Unknown);
    window.frame(0.01, Vec::new());
    assert_eq!(window.pages.panels.version().looks, ["shown"], "the card did not look again while shown");
    // A card that is not shown does not look.
    press(&mut window, Key::Escape, None);
    window.pages.panels.version_mut().looks.clear();
    for _ in 0..3 {
        window.frame(0.1, Vec::new());
    }
    assert!(window.pages.panels.version().looks.is_empty(), "a look was asked with DevAssist not shown");
}

#[test]
fn a_live_start_clears_away_once_more_a_while_later_and_a_held_one_never() {
    use crate::launch::Launch;
    let live = || {
        let settings = devassist_core::repos::state::testing::test_settings();
        Session::Live(Box::new(devassist_core::repos::state::Repos::offline(settings)))
    };
    // Live: once at the start, once more about five seconds later, on a tick, and no more.
    let before = version::tests::cleaned();
    let mut started = Version::start(&Launch::default(), &live());
    assert_eq!(version::tests::cleaned(), before + 1, "not cleared at the start");
    let due = started.clean_again().expect("no second clear-away");
    let wait = due.saturating_duration_since(std::time::Instant::now());
    let soonest = crate::theme::CLEAN_UP_AGAIN.saturating_sub(std::time::Duration::from_secs(1));
    assert!(wait > soonest && wait <= crate::theme::CLEAN_UP_AGAIN, "{wait:?}");
    assert_eq!(started.tick(), (false, None), "the second clear-away asks for frames");
    assert_eq!(version::tests::cleaned(), before + 1, "cleared again too soon");
    started.clean_again_now();
    assert_eq!(started.tick(), (false, None));
    assert_eq!(version::tests::cleaned(), before + 2, "not cleared once more");
    assert!(started.clean_again().is_none());
    started.tick();
    assert_eq!(version::tests::cleaned(), before + 2, "cleared a third time");
    // Held (a demo, a picture, a frame log): never.
    let picture = Launch { screenshot: Some(std::env::temp_dir().join("devassist-gui-never-written.png")), ..Launch::default() };
    for launch in [Launch { demo: true, ..Launch::default() }, picture] {
        let session = if launch.demo { Session::demo(demo::repos()) } else { live() };
        let mut held = Version::start(&launch, &session);
        held.tick();
        assert!(held.clean_again().is_none(), "{launch:?}");
    }
    assert_eq!(version::tests::cleaned(), before + 2, "a held start cleared something");
}

#[test]
fn read_again_makes_the_look_of_the_start_once_in_a_window_that_has_not_looked() {
    use crate::launch::Launch;
    let live = |update_check: bool| {
        let settings = devassist_core::config::Settings { update_check, ..devassist_core::repos::state::testing::test_settings() };
        Session::Live(Box::new(devassist_core::repos::state::Repos::offline(settings)))
    };
    let broken = || Session::Broken("line 1: theme is light, dark or system".to_owned());
    // Started over a broken file: no look; made live with "look at start" on: the look, once.
    let mut version = Version::start(&Launch::default(), &broken());
    assert!(version.live() && version.looks.is_empty());
    version.read_again(&live(true));
    version.read_again(&live(true));
    assert_eq!(version.looks, ["read again"]);
    // A window that looked at its start does not look again.
    let mut version = Version::start(&Launch::default(), &live(true));
    version.read_again(&live(true));
    assert_eq!(version.looks, ["start"]);
    // Not with "look at start" off, not with --no-update-check, not in a held window.
    let no_check = Launch { no_update_check: true, ..Launch::default() };
    for (launch, session) in [(Launch::default(), live(false)), (no_check, live(true))] {
        let mut version = Version::start(&launch, &broken());
        version.read_again(&session);
        assert!(version.looks.is_empty(), "{launch:?}");
    }
    let mut held = Version::default();
    held.read_again(&live(true));
    assert_eq!(held.looks, Vec::<&str>::new());
}

#[test]
fn a_closing_window_waits_for_a_swap_at_most_a_while() {
    // A move that ends after a few looks: waited for.
    let looks = std::cell::Cell::new(0);
    let busy = || {
        looks.set(looks.get() + 1);
        looks.get() < 4
    };
    assert!(version::wait_while(busy, std::time::Duration::from_secs(5)));
    assert_eq!(looks.get(), 4);
    // One that never ends: given up after the time.
    let start = std::time::Instant::now();
    assert!(!version::wait_while(|| true, std::time::Duration::from_millis(60)));
    assert!(start.elapsed() >= std::time::Duration::from_millis(60));
    // No install under way: nothing to wait for.
    let start = std::time::Instant::now();
    assert!(Panels::default().wait_for_swap());
    assert!(start.elapsed() < std::time::Duration::from_millis(500));
}

#[test]
fn the_sidebar_and_the_window_title_show_the_settings_title() {
    // Any painting of `words` in the sidebar (a page may paint the same words elsewhere later).
    let in_sidebar = |window: &Running, words: &str| window.inks.iter().any(|(said, at, _)| said == words && window.layout().sidebar.contains(*at));
    // The demo's title is the default one.
    let window = demo_window();
    assert!(in_sidebar(&window, "DevAssist"), "the default title is not in the sidebar");
    assert_eq!(crate::app::window_title(&window.session), "DevAssist");
    // Typed in DevAssist and saved with Enter: the frame after shows it, in the sidebar and as the window's title.
    let mut window = devassist_window(UpdateState::Current);
    into_title(&mut window);
    type_text(&mut window, "Desk");
    press(&mut window, Key::Enter, None);
    assert!(in_sidebar(&window, "Desk"), "the new title is not in the sidebar");
    assert_eq!(crate::app::window_title(&window.session), "Desk");
    // A long one is cut with an ellipsis to the sidebar's room; the version line stays.
    window.session.repos_mut().unwrap().set_title_text("A title far too long for the sidebar's top row of the window").unwrap();
    window.frame(0.01, Vec::new());
    let cut =
        window.inks.iter().find(|(words, at, _)| words.ends_with('…') && window.layout().sidebar.contains(*at)).map(|(words, ..)| words.clone());
    assert!(cut.is_some_and(|cut| cut.starts_with("A title")), "the long title is not cut");
    assert!(in_sidebar(&window, &format!("Version {}", devassist_core::update::VERSION)), "the version line went");
    // Nothing loaded: DevAssist.
    let mut window = Running::new(false, true, Session::Broken(demo::BROKEN_SETTINGS.to_owned()));
    window.frame(0.0, Vec::new());
    assert!(in_sidebar(&window, "DevAssist"));
    assert_eq!(crate::app::window_title(&window.session), "DevAssist");
    // The system's title is sent only when it changes.
    let mut shown = "DevAssist".to_owned();
    assert!(crate::app::title_change(&mut shown, "DevAssist").is_none());
    assert!(matches!(crate::app::title_change(&mut shown, "Desk"), Some(egui::ViewportCommand::Title(title)) if title == "Desk"));
    assert_eq!(shown, "Desk");
    assert!(crate::app::title_change(&mut shown, "Desk").is_none());
}

#[test]
fn a_click_on_the_news_opens_devassist_also_while_a_run_makes_the_bar_a_button() {
    for page in [Page::Repositories, Page::Home] {
        let mut repos = demo::repos();
        demo::show(&mut repos, demo::PROGRESS_HIDDEN).unwrap();
        let mut window = Running::new(false, true, Session::demo(repos));
        window.pages.page = page;
        window.pages.panels.hold_version(UpdateState::Available(demo::release()));
        for after in [0.0, 0.1, 0.1] {
            window.frame(after, Vec::new());
        }
        let (at, _) = window.ink(&news_out()).unwrap_or_else(|| panic!("{page:?}: no news"));
        window.click(pos2(at.x + 10.0, window.layout().status.center().y), 0.6);
        window.frame(0.01, Vec::new());
        assert_eq!(window.pages.panels.open(), Some(Panel::Settings(Category::DevAssist)), "{page:?}: the news was not pressed");
        assert!(dialogs::which(window.session.repos().unwrap()).is_none(), "{page:?}: the run's dialog came too");
        // The rest of the bar still shows the run.
        press(&mut window, Key::Escape, None);
        window.frame(0.6, Vec::new());
        window.click(pos2(window.layout().status.left() + 40.0, window.layout().status.center().y), 0.6);
        window.frame(0.01, Vec::new());
        assert!(dialogs::which(window.session.repos().unwrap()).is_some(), "{page:?}: the bar no longer shows the run");
    }
}

#[test]
fn a_settings_path_that_is_a_folder_gives_the_cores_sentence() {
    let folder = Temp(std::env::temp_dir().join(format!("devassist-gui-folder-settings-{}", std::process::id())));
    std::fs::create_dir_all(&folder.0).unwrap();
    let mut window = Running::new(false, true, Session::Broken(demo::BROKEN_SETTINGS.to_owned()));
    window.pages.panels = Panels::new(Reload::file(folder.0.clone()));
    window.pages.panels.ask(Panel::Settings(Category::Appearance));
    window.frame(0.0, Vec::new());
    window.frame(0.1, Vec::new());
    window.click(settings_places(&window).file.center(), 0.6);
    assert_eq!(window.pages.panels.said, Some(format!("{} is not a file", folder.0.display())));
}

#[test]
fn restart_is_off_with_work_without_a_job_and_with_a_hidden_run() {
    type SetUp = (&'static str, fn(&mut devassist_core::repos::state::Repos));
    let installed = || UpdateState::Installed(demo::newer_version());
    let set_ups: [SetUp; 2] = [
        ("work without a job", |repos| devassist_core::repos::state::testing::works_without_a_job(repos, "Deleting old-tool")),
        ("a hidden run", |repos| demo::show(repos, demo::PROGRESS_HIDDEN).unwrap()),
    ];
    for (what, set_up) in set_ups {
        let mut repos = demo::repos();
        set_up(&mut repos);
        let live = Version::held(installed()).live_with(version::tests::agreeing());
        let mut window = devassist_window_over(Session::demo(repos), live);
        let before = version::tests::tried();
        assert!(window.ink(version::WAITS).is_some() && window.ink("Restart now").is_none(), "{what}: the button does not wait");
        window.click(card_button(&window, "Restart now").center(), 0.6);
        assert_eq!(version::tests::tried(), before, "{what}: a program was started");
        assert!(!window.session.repos().unwrap().should_quit && !closed(&window), "{what}");
    }
}

// The second fix round of Task 6 (its re-review: R1, R3).

#[test]
fn the_second_clean_up_waits_while_a_download_runs_and_comes_once_after_it() {
    let downloading = UpdateState::Installing { release: demo::release(), done: 1, total: 2 };
    let mut version = Version::held(downloading).live_with(version::tests::refused());
    let before = version::tests::cleaned();
    // Due while the download runs: nothing is cleared, it stays due, and no frame is asked for.
    version.clean_again_now();
    for _ in 0..3 {
        assert_eq!(version.tick(), (false, Some(crate::theme::TICK_BUSY)), "a download asks for its usual frames only");
    }
    assert_eq!(version::tests::cleaned(), before, "a download's file was cleared away while it ran");
    assert!(version.clean_again().is_some(), "the second clean-up was dropped");
    // The download ended: the next tick clears away, once.
    version.updater_mut().state = UpdateState::Installed(demo::newer_version());
    assert_eq!(version.tick(), (false, None));
    assert_eq!(version::tests::cleaned(), before + 1, "not cleared once the download ended");
    assert!(version.clean_again().is_none());
    version.tick();
    assert_eq!(version::tests::cleaned(), before + 1, "cleared twice");
    // The same while a look runs.
    let mut version = Version::held(UpdateState::Checking).live_with(version::tests::refused());
    version.clean_again_now();
    version.tick();
    assert_eq!(version::tests::cleaned(), before + 1, "cleared while a look ran");
}

#[test]
fn a_click_on_the_news_over_the_forks_opens_devassist_and_the_rest_of_the_bar_shows_the_fetch() {
    let mut repos = demo::repos();
    demo::show(&mut repos, demo::FORKS_FETCHING).unwrap();
    // The fetch's dialog put away: the forks' status bar shows how it goes and is a button.
    repos.hide_job();
    let mut window = Running::new(false, true, Session::demo(repos));
    window.pages.panels.hold_version(UpdateState::Available(demo::release()));
    for after in [0.0, 0.1, 0.1] {
        window.frame(after, Vec::new());
    }
    assert!(window.session.repos().is_some_and(|repos| repos.forks.is_some() && repos.job.is_some()), "the forks and their fetch are not there");
    assert!(dialogs::which(window.session.repos().unwrap()).is_none(), "the fetch's dialog is open");
    let (at, _) = window.ink(&news_out()).expect("no news over the forks");
    window.click(pos2(at.x + 10.0, window.layout().status.center().y), 0.6);
    window.frame(0.01, Vec::new());
    assert_eq!(window.pages.panels.open(), Some(Panel::Settings(Category::DevAssist)), "the news was not pressed");
    assert!(dialogs::which(window.session.repos().unwrap()).is_none(), "the fetch's dialog came too");
    // The rest of the bar still shows the fetch.
    press(&mut window, Key::Escape, None);
    window.frame(0.6, Vec::new());
    window.click(pos2(window.layout().status.left() + 40.0, window.layout().status.center().y), 0.6);
    window.frame(0.01, Vec::new());
    assert!(dialogs::which(window.session.repos().unwrap()).is_some(), "the bar no longer shows the fetch");
}
