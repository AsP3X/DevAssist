use devassist_core::keys::KeyCombo;
use egui::{Event, Key, Modifiers, Pos2, Rect, vec2};

use super::help::{self, CLOSE, TITLE};
use super::tests::{demo_window, focused, foot_row, key_events, page_state, press, type_text};
use super::*;
use crate::app::tests::Running;
use crate::demo;
use crate::keys;
use crate::shell::{Foot, Page};
use crate::theme::{BAR_HEIGHT, DIALOG_MARGIN, HELP_WIDTH, INSET, MIN_WINDOW, WINDOW};

/// Help's places in `window`, on the page it is on, with the default palette key.
fn help_places(window: &Running) -> help::Places {
    let mut places = None;
    let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, window.size)), ..Default::default() };
    crate::widgets::tests::context()
        .run_ui(input, |ui| {
            places = Some(help::places(ui.painter(), Rect::from_min_size(Pos2::ZERO, window.size), (window.pages.page, false), &KeyCombo::default()));
        })
        .drop_without_applying_deltas();
    places.expect("Help's places")
}

/// Whether `window`'s last frame showed Help: its title in its title row.
fn shows_help(window: &Running) -> bool {
    window.ink(TITLE).is_some_and(|(at, _)| help_places(window).title.contains(at))
}

/// `?` typed (Shift and the key that types it), then a frame at rest.
fn question_mark(window: &mut Running) {
    window.frame(0.01, key_events(Key::Questionmark, Modifiers::SHIFT, Some("?")));
    window.frame(0.01, Vec::new());
}

/// Where `words` were drawn in `window`'s last frame inside Help's list, if they were.
fn in_list(window: &Running, words: &str) -> Option<Pos2> {
    let list = help_places(window).list;
    window.inks.iter().rev().find(|(said, at, _)| said == words && list.contains(*at)).map(|(_, at, _)| *at)
}

/// Where `words` were drawn in `window`'s last frame in Help's list on the row whose words stand at `y`, if they were:
/// within half a row of it (a cap's smaller face stands a little lower than the words).
fn in_row(window: &Running, words: &str, y: f32) -> Option<Pos2> {
    let list = help_places(window).list;
    let near = crate::theme::HELP_ROW / 2.0;
    window.inks.iter().find(|(said, at, _)| said == words && list.contains(*at) && (at.y - y).abs() < near).map(|(_, at, _)| *at)
}

#[test]
fn a_question_mark_opens_help_on_every_page_and_closes_it_and_no_key_reaches_the_page() {
    for page in Page::ALL {
        let mut window = demo_window();
        window.pages.page = page;
        window.frame(0.5, Vec::new());
        window.frame(0.5, Vec::new());
        let before = page_state(&window);
        question_mark(&mut window);
        assert_eq!(window.pages.panels.open(), Some(Panel::Help), "{page:?}: ? did not open Help");
        assert!(shows_help(&window), "{page:?}: no Help drawn");
        assert!(crate::overlay::is_open(&window.ctx), "{page:?}: Help is not on the overlay");
        // A fresh one closes it.
        question_mark(&mut window);
        assert_eq!(window.pages.panels.open(), None, "{page:?}: ? did not close Help");
        assert_eq!(page_state(&window), before, "{page:?}: the ? reached the page");
        // Held: it opens once, and its repeats (each typing `?` again) neither close it nor open it again.
        window.frame(0.6, Vec::new());
        let held = |repeat| Event::Key { key: Key::Questionmark, physical_key: None, pressed: true, repeat, modifiers: Modifiers::SHIFT };
        window.frame(0.01, vec![held(false), Event::Text("?".to_owned())]);
        assert_eq!(window.pages.panels.open(), Some(Panel::Help), "{page:?}: a held ? did not open it");
        for _ in 0..6 {
            window.frame(0.03, vec![held(true), Event::Text("?".to_owned())]);
            assert_eq!(window.pages.panels.open(), Some(Panel::Help), "{page:?}: a held ?'s repeat closed it");
        }
        window
            .frame(0.01, vec![Event::Key { key: Key::Questionmark, physical_key: None, pressed: false, repeat: false, modifiers: Modifiers::SHIFT }]);
        question_mark(&mut window);
        assert_eq!(window.pages.panels.open(), None, "{page:?}: ? did not close Help after a held one");
    }
    // With Ctrl held it is no key.
    let mut window = demo_window();
    window.frame(0.01, key_events(Key::Questionmark, Modifiers::CTRL, Some("?")));
    window.frame(0.01, Vec::new());
    assert_eq!(window.pages.panels.open(), None, "Ctrl-? opened Help");
}

#[test]
fn esc_enter_close_and_the_scrim_close_help_and_nothing_reaches_the_page() {
    let mut window = demo_window();
    let before = page_state(&window);
    for closing in ["Esc", "Enter", "Close", "scrim"] {
        question_mark(&mut window);
        assert!(shows_help(&window), "{closing}");
        let places = help_places(&window);
        match closing {
            "Esc" => press(&mut window, Key::Escape, None),
            "Enter" => press(&mut window, Key::Enter, None),
            "Close" => {
                let close = window.ink(CLOSE).map(|(at, _)| at).expect("no Close drawn");
                assert!(places.buttons.contains(close), "Close is not in the button row");
                window.click(close, 0.6);
            }
            _ => window.click(Pos2::new(places.pane.right() + 40.0, places.pane.center().y), 0.6),
        }
        window.frame(0.01, Vec::new());
        assert_eq!(window.pages.panels.open(), None, "{closing} did not close Help");
        assert!(!crate::overlay::is_open(&window.ctx), "{closing}: the overlay stayed open");
        window.frame(0.6, Vec::new());
    }
    assert_eq!(page_state(&window), before, "a key or a click reached the page");
    let repos = window.session.repos().unwrap();
    assert!(dialogs::which(repos).is_none() && repos.job.is_none(), "Enter or Esc acted on the page under Help");
}

#[test]
fn a_question_mark_is_text_while_a_field_has_the_keyboard() {
    // The Repositories filter.
    let mut window = demo_window();
    press(&mut window, Key::Slash, Some("/"));
    question_mark(&mut window);
    assert_eq!(window.pages.panels.open(), None, "? opened Help while the filter had the keyboard");
    assert_eq!(window.session.repos().unwrap().list_filter, "?", "the ? was not typed into the filter");
    // Go to a tool's field: `?` is text there too.
    let mut window = demo_window();
    window.frame(0.01, key_events(Key::P, Modifiers::CTRL, None));
    window.frame(0.01, Vec::new());
    question_mark(&mut window);
    assert_eq!(window.pages.panels.open(), Some(Panel::Palette));
    // Over Settings, `?` opens nothing either: a page key is not heard under an overlay.
    let mut window = demo_window();
    press(&mut window, Key::Comma, Some(","));
    question_mark(&mut window);
    assert!(matches!(window.pages.panels.open(), Some(Panel::Settings(_))), "? took Settings' place");
}

#[test]
fn the_sidebars_row_and_go_to_a_tool_open_help() {
    let mut window = demo_window();
    window.click(foot_row(&window, Foot::Help).center(), 0.6);
    window.frame(0.01, Vec::new());
    assert_eq!(window.pages.panels.open(), Some(Panel::Help), "the sidebar's row opened nothing");
    assert!(shows_help(&window));
    press(&mut window, Key::Escape, None);
    window.frame(0.6, Vec::new());
    // In Go to a tool: "Help" goes to Help, in the palette's place.
    window.frame(0.01, key_events(Key::P, Modifiers::CTRL, None));
    window.frame(0.01, Vec::new());
    type_text(&mut window, "help");
    press(&mut window, Key::Enter, None);
    window.frame(0.01, Vec::new());
    assert_eq!(window.pages.panels.open(), Some(Panel::Help), "Go to a tool's Help opened nothing");
    assert!(shows_help(&window));
    // The Enter that went there did not close Help in the frame after.
    window.frame(0.01, Vec::new());
    assert_eq!(window.pages.panels.open(), Some(Panel::Help));
}

#[test]
fn help_opens_over_a_settings_file_with_a_mistake() {
    let mut window = Running::new(false, true, Session::Broken(demo::BROKEN_SETTINGS.to_owned()));
    window.frame(0.0, Vec::new());
    window.frame(0.1, Vec::new());
    question_mark(&mut window);
    assert_eq!(window.pages.panels.open(), Some(Panel::Help));
    assert!(shows_help(&window), "no Help drawn over a broken settings file");
    // Its keys: the default palette key heads the list.
    assert!(in_list(&window, "Ctrl").is_some() && in_list(&window, keys::PALETTE_WORDS).is_some(), "the palette key's row is not drawn");
    press(&mut window, Key::Escape, None);
    window.frame(0.01, Vec::new());
    assert_eq!(window.pages.panels.open(), None);
    // The sidebar's row too.
    window.click(foot_row(&window, Foot::Help).center(), 0.6);
    window.frame(0.01, Vec::new());
    assert!(shows_help(&window));
}

#[test]
fn the_pane_is_640_wide_under_the_top_row_and_its_parts_lie_apart() {
    for size in [WINDOW, MIN_WINDOW, [1000.0, 640.0]] {
        let mut window = demo_window();
        window.size = vec2(size[0], size[1]);
        let places = help_places(&window);
        let room = Rect::from_min_size(Pos2::ZERO, window.size);
        let what = format!("{size:?}");
        assert_eq!(places.pane.width(), HELP_WIDTH, "{what}: the plan's width");
        assert_eq!(places.pane.center().x, room.center().x, "{what}: not centred");
        assert!(places.pane.top() >= INSET + BAR_HEIGHT + INSET, "{what}: the pane lies over the top row");
        assert!(places.pane.bottom() <= room.bottom() - DIALOG_MARGIN, "{what}: the pane leaves the room");
        for sidebar in [true, false] {
            assert!(
                !places.pane.intersects(crate::shell::layout(room.size(), sidebar, false).captions),
                "{what}: the pane meets the window's buttons"
            );
        }
        // The title at the top, the list under it, the button at the foot, apart and inside the pane.
        assert!(places.title.bottom() < places.list.top() && places.list.bottom() < places.buttons.top(), "{what}");
        for part in [places.title, places.list, places.buttons] {
            assert!(places.pane.contains_rect(part), "{what}: {part:?}");
        }
        // The whole list is longer than any of these windows: it scrolls.
        assert!(places.most_scroll() > 0.0, "{what}: every key fits");
        // The lines follow one another, each starting where the one before ends (or a section's gap after it).
        let mut end = 0.0;
        for line in &places.lines {
            assert!(line.top() >= end - 1e-3, "{what}: a line overlaps the one before");
            end = line.top() + line.height();
        }
        assert!((end - places.total).abs() < 1e-3, "{what}: the total is not the lines'");
    }
    // The pane is the same on every page: its glass is baked once.
    let mut window = demo_window();
    let panes: Vec<Rect> = Page::ALL
        .into_iter()
        .map(|page| {
            window.pages.page = page;
            help_places(&window).pane
        })
        .collect();
    assert!(panes.windows(2).all(|two| two[0] == two[1]), "{panes:?}");
}

#[test]
fn the_page_the_window_is_on_comes_first_and_the_keys_are_drawn_as_caps() {
    let mut window = demo_window();
    window.pages.page = Page::Queue;
    window.frame(0.5, Vec::new());
    window.frame(0.5, Vec::new());
    question_mark(&mut window);
    let everywhere = in_list(&window, keys::EVERYWHERE).expect("no Everywhere");
    let queue = in_list(&window, Page::Queue.name()).expect("the Queue's section is not drawn");
    assert!(everywhere.y < queue.y, "the Queue's section comes before Everywhere");
    // Repositories' section comes after the Queue's: below it, or out of view under it.
    if let Some(repositories) = in_list(&window, Page::Repositories.name()) {
        assert!(queue.y < repositories.y, "Repositories' section comes before the page the window is on");
    }
    // The palette key as two caps, and its words beside them.
    let words = in_list(&window, keys::PALETTE_WORDS).expect("no palette words");
    let ctrl = in_row(&window, "Ctrl", words.y).expect("no Ctrl cap in the palette key's row");
    let p = in_row(&window, "P", words.y).expect("no P cap in the palette key's row");
    assert!(ctrl.x < p.x && p.x < words.x, "the caps do not stand before the words");
    // The queue's own rows: "Up" and "Down" caps, and their words.
    assert!(in_list(&window, "scroll").is_some(), "the queue's keys are not drawn");
}

#[test]
fn the_list_scrolls_by_the_keys_and_the_wheel_and_shows_its_last_row() {
    let mut window = demo_window();
    question_mark(&mut window);
    let places = help_places(&window);
    let last = keys::sections(Page::Repositories, false, &KeyCombo::default()).last().unwrap().keys.last().unwrap().1;
    assert!(in_list(&window, last).is_none(), "the last row is in view before scrolling");
    // End: the list at its end, its last row in view; Home: back at the top.
    press(&mut window, Key::End, None);
    assert_eq!(window.pages.panels.help_scroll(), places.most_scroll());
    assert!(in_list(&window, last).is_some(), "the last row is not drawn at the end");
    press(&mut window, Key::Home, None);
    assert_eq!(window.pages.panels.help_scroll(), 0.0);
    // Down a row, Page Down further, Up back; never past the ends.
    press(&mut window, Key::ArrowDown, None);
    let one = window.pages.panels.help_scroll();
    assert!(one > 0.0, "Down did not scroll");
    press(&mut window, Key::PageDown, None);
    assert!(window.pages.panels.help_scroll() > one, "Page Down did not scroll");
    press(&mut window, Key::ArrowUp, None);
    press(&mut window, Key::PageUp, None);
    press(&mut window, Key::PageUp, None);
    assert_eq!(window.pages.panels.help_scroll(), 0.0, "Up went past the top");
    // The wheel over the list.
    window.frame(0.01, vec![Event::PointerMoved(places.list.center())]);
    window.frame(0.01, vec![crate::dialogs::testing::wheel(-120.0)]);
    for _ in 0..10 {
        window.frame(0.05, Vec::new());
    }
    assert!(window.pages.panels.help_scroll() > 0.0, "the wheel did not scroll");
    assert_eq!(window.pages.panels.open(), Some(Panel::Help), "scrolling closed Help");
    // Opened again, it starts at the top.
    press(&mut window, Key::Escape, None);
    window.frame(0.6, Vec::new());
    question_mark(&mut window);
    assert_eq!(window.pages.panels.help_scroll(), 0.0);
}

#[test]
fn help_at_rest_asks_for_no_frame_and_bakes_once() {
    let mut window = Running::new(true, true, Session::demo(demo::repos()));
    window.frame(0.0, Vec::new());
    question_mark(&mut window);
    for after in [0.5, 0.5, 0.5, 0.5] {
        window.frame(after, Vec::new());
    }
    assert!(shows_help(&window));
    assert!(!window.repaint && window.delay == std::time::Duration::MAX, "Help at rest asks for frames: {:?}", window.delay);
    // Scrolling moves no glass: nothing is baked.
    let counts = window.baker.counts();
    press(&mut window, Key::End, None);
    press(&mut window, Key::Home, None);
    for after in [0.5, 0.5, 0.5] {
        window.frame(after, Vec::new());
    }
    assert_eq!(window.baker.counts(), counts, "scrolling Help baked");
    assert!(!window.repaint && window.delay == std::time::Duration::MAX, "Help asks for frames after scrolling: {:?}", window.delay);
    // Over Home, which keeps no clock with nothing fetched: no frame either.
    let mut unfetched = devassist_core::repos::state::Repos::offline(devassist_core::repos::state::testing::test_settings());
    unfetched.hold_work();
    let mut window = Running::new(true, true, Session::demo(unfetched));
    window.pages.page = Page::Home;
    window.frame(0.0, Vec::new());
    question_mark(&mut window);
    for after in [0.5, 0.5, 0.5, 0.5] {
        window.frame(after, Vec::new());
    }
    assert!(!window.repaint && window.delay == std::time::Duration::MAX, "Help over Home at rest asks for frames: {:?}", window.delay);
}

#[test]
fn an_open_help_lays_out_its_list_once_and_again_only_when_what_it_shows_changes() {
    let mut window = demo_window();
    question_mark(&mut window);
    assert_eq!(window.pages.panels.help_builds(), 1, "Help's list was not laid out once as it opened");
    // At rest, scrolled, the pointer moving over it: nothing is laid out again.
    for after in [0.5, 0.5] {
        window.frame(after, Vec::new());
    }
    press(&mut window, Key::End, None);
    window.frame(0.01, vec![Event::PointerMoved(help_places(&window).list.center())]);
    assert!(shows_help(&window));
    assert_eq!(window.pages.panels.help_builds(), 1, "a frame at rest laid out Help's list again");
    // Another window size, another page: laid out again, once each.
    window.size = vec2(1000.0, 640.0);
    window.frame(0.01, Vec::new());
    window.frame(0.01, Vec::new());
    assert_eq!(window.pages.panels.help_builds(), 2, "a new window size was not laid out once");
    window.pages.page = Page::Queue;
    window.frame(0.01, Vec::new());
    window.frame(0.01, Vec::new());
    assert_eq!(window.pages.panels.help_builds(), 3, "a new page was not laid out once");
}

#[test]
fn while_the_forks_are_shown_help_lists_their_keys_right_after_everywhere() {
    let mut window = demo_window();
    demo::show(window.session.repos_mut().unwrap(), "forks").unwrap();
    window.frame(0.5, Vec::new());
    window.frame(0.5, Vec::new());
    assert!(window.session.repos().unwrap().forks.is_some(), "the demo shows no forks");
    question_mark(&mut window);
    assert!(shows_help(&window));
    let everywhere = in_list(&window, keys::EVERYWHERE).expect("no Everywhere");
    let forks = in_list(&window, keys::FORKS).expect("the forks' section is not drawn");
    assert!(everywhere.y < forks.y, "the forks' section comes before Everywhere");
    if let Some(repositories) = in_list(&window, Page::Repositories.name()) {
        assert!(forks.y < repositories.y, "the table's section comes before the forks' while the forks are shown");
    }
}

#[test]
fn a_dialog_of_the_core_closes_help() {
    let mut window = demo_window();
    question_mark(&mut window);
    assert_eq!(window.pages.panels.open(), Some(Panel::Help));
    window.session.repos_mut().unwrap().open_group_prompt();
    window.frame(0.01, Vec::new());
    window.frame(0.01, Vec::new());
    assert_eq!(window.pages.panels.open(), None, "Help stayed open under a dialog of the core's");
    assert!(!shows_help(&window), "Help is still drawn under the dialog");
    // While the dialog is open, `?` does not open Help either.
    question_mark(&mut window);
    assert_eq!(window.pages.panels.open(), None, "? opened Help over a dialog of the core's");
}

#[test]
fn a_held_question_mark_that_closed_help_does_not_open_it_again() {
    let mut window = demo_window();
    question_mark(&mut window);
    window.frame(0.6, Vec::new());
    assert_eq!(window.pages.panels.open(), Some(Panel::Help));
    // A fresh `?`, held down: it closes Help once, and its repeats do not open it again.
    let held = |repeat| Event::Key { key: Key::Questionmark, physical_key: None, pressed: true, repeat, modifiers: Modifiers::SHIFT };
    window.frame(0.01, vec![held(false), Event::Text("?".to_owned())]);
    assert_eq!(window.pages.panels.open(), None, "a fresh ? did not close Help");
    for _ in 0..6 {
        window.frame(0.03, vec![held(true), Event::Text("?".to_owned())]);
        assert_eq!(window.pages.panels.open(), None, "a held ?'s repeat opened Help again");
    }
    window.frame(0.01, vec![Event::Key { key: Key::Questionmark, physical_key: None, pressed: false, repeat: false, modifiers: Modifiers::SHIFT }]);
    window.frame(0.6, Vec::new());
    assert_eq!(window.pages.panels.open(), None);
}

#[test]
fn a_demo_shown_with_help_opens_it_and_reads_nothing() {
    let launch = crate::launch::Launch { demo: true, show: Some(demo::HELP.to_owned()), ..crate::launch::Launch::default() };
    let panels = Panels::for_launch(&launch);
    assert_eq!(panels.open(), Some(Panel::Help));
    assert_eq!(*panels.reload(), Reload::Held);
    let session = Session::start(Err("ignored in a demo".into()), &launch);
    assert!(session.is_demo() && !session.has_player(), "a picture of Help stands still");
}

/// The shapes drawn on `layer` in the frame `ctx` runs now.
fn layer_shapes(ctx: &egui::Context, layer: egui::LayerId) -> Vec<egui::epaint::ClippedShape> {
    ctx.graphics(|layers| layers.get(layer).map_or_else(Vec::new, |list| list.all_entries().cloned().collect()))
}

/// `shapes` painted as a picture `size` big, at one pixel a point, from the pictures in `textures`.
fn painted(
    ctx: &egui::Context,
    shapes: Vec<egui::epaint::ClippedShape>,
    size: egui::Vec2,
    textures: &std::collections::HashMap<egui::TextureId, egui::ColorImage>,
) -> devassist_glass::raster::Bitmap {
    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a window of a few thousand points")]
    let mut bitmap = devassist_glass::raster::Bitmap::new(size.x as usize, size.y as usize);
    crate::picture::paint(&mut bitmap, &ctx.tessellate(shapes, 1.0), textures);
    bitmap
}

#[test]
fn a_kept_list_draws_the_same_pixels_as_one_laid_out_in_the_frame_after_the_font_atlas_is_made_again() {
    // As the window and its pictures do: the list is laid out under one look, then the look changes. Light and dark
    // have other text options, so egui makes its font atlas again; what Help kept must still draw the right letters.
    let window = Rect::from_min_size(Pos2::ZERO, vec2(WINDOW[0], WINDOW[1]));
    let ctx = crate::widgets::tests::context();
    let mut pinned = None;
    crate::app::pin_visuals(&ctx, crate::theme::Mode::Dark, &mut pinned);
    let input = || egui::RawInput { screen_rect: Some(window), ..Default::default() };
    let wanted = |ctx: &egui::Context| help::For {
        window,
        page: Page::Repositories,
        forks: false,
        palette_key: KeyCombo::default(),
        pixels_per_point: ctx.pixels_per_point(),
    };
    let mut kept = help::Kept::default();
    let mut textures = std::collections::HashMap::new();
    let output = ctx.run_ui(input(), |ui| {
        kept.places(ui.painter(), wanted(ui.ctx()));
    });
    crate::picture::take_textures(output.textures_delta, &mut textures);
    crate::app::pin_visuals(&ctx, crate::theme::Mode::Light, &mut pinned);
    let palette = crate::theme::palette(crate::theme::Mode::Light);
    let (kept_layer, fresh_layer) = (
        egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("kept")),
        egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("fresh")),
    );
    let mut shapes = (Vec::new(), Vec::new());
    let output = ctx.run_ui(input(), |ui| {
        // Other words first, as the window draws its pages before Help: the new atlas puts the letters elsewhere.
        let _ = ui.painter().layout_no_wrap(
            "Quick zephyrs blow, vexing daft Jim 0123456789".to_owned(),
            egui::FontId::proportional(31.0),
            egui::Color32::PLACEHOLDER,
        );
        let places = kept.places(ui.painter(), wanted(ui.ctx()));
        help::draw_list(&ui.painter().clone().with_layer_id(kept_layer), &places, 0.0, palette);
        let fresh = help::places(ui.painter(), window, (Page::Repositories, false), &KeyCombo::default());
        help::draw_list(&ui.painter().clone().with_layer_id(fresh_layer), &fresh, 0.0, palette);
        shapes = (layer_shapes(ui.ctx(), kept_layer), layer_shapes(ui.ctx(), fresh_layer));
    });
    crate::picture::take_textures(output.textures_delta, &mut textures);
    assert!(!shapes.1.is_empty(), "the fresh list drew nothing");
    let (kept_picture, fresh_picture) = (painted(&ctx, shapes.0, window.size(), &textures), painted(&ctx, shapes.1, window.size(), &textures));
    let differ = kept_picture.px.iter().zip(&fresh_picture.px).filter(|(a, b)| a.map(f32::to_bits) != b.map(f32::to_bits)).count();
    assert_eq!(differ, 0, "the kept list's letters are not the fresh list's: {differ} pixels differ");
    // The kept list is still laid out once: the frame after drew from what was kept.
    assert_eq!(kept.builds, 1);
}

#[test]
fn the_demo_walks_help_and_nothing_is_reached() {
    // The tests that run git on real checkouts take turns with this one: the counts are the whole process's.
    let _live = crate::session::tests::live_git();
    let before = demo::tests::reached_now();
    let mut window = demo_window();
    for page in Page::ALL {
        window.pages.page = page;
        window.frame(0.6, Vec::new());
        question_mark(&mut window);
        for key in [Key::End, Key::ArrowUp, Key::PageUp, Key::Home, Key::ArrowDown] {
            press(&mut window, key, None);
        }
        press(&mut window, Key::Enter, None);
        window.click(foot_row(&window, Foot::Help).center(), 0.6);
        window.frame(0.01, Vec::new());
        window.click(window.ink(CLOSE).map(|(at, _)| at).expect("no Close"), 0.6);
        window.frame(0.01, Vec::new());
        assert_eq!(window.pages.panels.open(), None, "{page:?}");
    }
    let repos = window.session.repos().unwrap();
    assert!(repos.work_held() && !repos.busy && repos.queue.is_empty(), "the demo's work is no longer held");
    assert!(!repos.config_path.exists(), "the demo wrote its settings");
    assert_eq!(demo::tests::reached_now(), before, "a program ran, the network was asked, or the disk read");
    // Nothing focused is left behind.
    assert_eq!(focused(&window), None);
}
