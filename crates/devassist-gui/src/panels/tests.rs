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
fn only_settings_can_be_asked_for_so_far() {
    let mut panels = Panels::default();
    panels.ask(Panel::Palette);
    panels.ask(Panel::Help);
    assert_eq!(panels.open(), None, "Go to a tool and Help are not built yet");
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
    for name in demo::PANEL_SHOWS {
        let panels = Panels::for_launch(&shown(name));
        assert_eq!(panels.open(), Some(Panel::Settings(Category::Appearance)), "{name}");
        assert_eq!(*panels.reload(), Reload::Held, "{name}: a demo reads no file");
    }
    assert_eq!(Panels::for_launch(&shown("progress")).open(), None);
    let live = Launch { config: Some("c.toml".into()), ..Launch::default() };
    assert_eq!(*Panels::for_launch(&live).reload(), Reload::file("c.toml".into()));
    // The broken one has nothing loaded, and its mistake.
    let session = Session::start(Err("ignored in a demo".into()), &shown(demo::SETTINGS_BROKEN));
    assert!(matches!(&session, Session::Broken(message) if message == demo::BROKEN_SETTINGS));
    let session = Session::start(Err("ignored in a demo".into()), &shown(demo::SETTINGS));
    assert!(session.is_demo() && !session.has_player(), "a picture of Settings stands still");
}

/// A key pressed and let go in one frame, with `modifiers`, and the text it types.
fn key_events(key: Key, modifiers: Modifiers, text: Option<&str>) -> Vec<Event> {
    let mut events = vec![Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers }];
    events.extend(text.map(|text| Event::Text(text.to_owned())));
    events.push(Event::Key { key, physical_key: None, pressed: false, repeat: false, modifiers });
    events
}

/// `key` pressed and let go without modifiers, over two frames.
fn press(window: &mut Running, key: Key, text: Option<&str>) {
    window.frame(0.01, key_events(key, Modifiers::NONE, text));
    window.frame(0.01, Vec::new());
}

/// The demo's window at rest, motion off.
fn demo_window() -> Running {
    let mut window = Running::new(false, true, Session::demo(demo::repos()));
    for after in [0.0, 0.1] {
        window.frame(after, Vec::new());
    }
    window
}

/// Where the sidebar's foot row `foot` is.
fn foot_row(window: &Running, foot: Foot) -> Rect {
    shell::foot_rows(window.layout().sidebar).into_iter().find(|(at, _)| *at == foot).unwrap().1
}

/// Settings' places in `window`.
fn settings_places(window: &Running) -> Places {
    places(Rect::from_min_size(Pos2::ZERO, window.size))
}

/// Whether `window`'s last frame showed Settings: its title on its glass.
fn shows_settings(window: &Running) -> bool {
    window.ink(TITLE).is_some_and(|(at, _)| settings_places(window).header.contains(at))
}

/// What a key on the page under Settings would change: the highlight, the ticks, the sort and the filter.
fn page_state(window: &Running) -> (Option<String>, Vec<String>, String, String) {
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
    // "Go to a tool" and "Help" take no press yet.
    for foot in [Foot::Palette, Foot::Help] {
        window.click(foot_row(&window, foot).center(), 0.6);
        window.frame(0.01, Vec::new());
        assert!(window.pages.panels.open().is_none() && !crate::overlay::is_open(&window.ctx), "{foot:?} opened something");
    }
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
    for session in [Session::demo(demo::repos()), Session::Broken(demo::BROKEN_SETTINGS.to_owned())] {
        let mut window = Running::new(true, true, session);
        window.pages.panels.ask(Panel::Settings(Category::Appearance));
        for after in [0.0, 0.01, 0.5, 0.5, 0.5] {
            window.frame(after, Vec::new());
        }
        assert!(shows_settings(&window));
        assert!(!window.repaint, "Settings at rest asks for frames");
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

/// The sentence "Open the settings file" says for a file that is not there.
fn not_a_file(path: &std::path::Path) -> String {
    format!("{} is not a file", path.display())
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
