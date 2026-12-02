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
    assert!((appearance::scroll_to_show(below, view, 50.0) - 70.0).abs() < 1e-3);
    let above = Rect::from_min_max(pos2(0.0, 80.0), pos2(10.0, 90.0));
    assert!((appearance::scroll_to_show(above, view, 50.0) - 30.0).abs() < 1e-3);
    assert!((appearance::scroll_to_show(view.shrink(10.0), view, 50.0) - 50.0).abs() < 1e-3);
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
    window.session.repos_mut().unwrap().set_backdrop(BACKDROP_BY_TIME).unwrap();
    for _ in 0..3 {
        window.frame(0.5, Vec::new());
    }
    assert_eq!(window.look.backdrop, backdrop_at(12));
    assert!(!window.repaint && window.delay == window.clock.to_next, "not one frame at the next hour: {:?}", window.delay);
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
