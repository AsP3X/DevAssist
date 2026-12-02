//! A test-only module: the headless benchmark of the window's frames.
//!
//! Each `perf_` test drives the window as the app runs it (`app::tests::Running`: the pages, the dialogs and a baker
//! of their own, motion on, on a clock moved by hand, one frame every sixtieth of a second) through one scenario, with
//! the demo's twelve repositories and again with 200 and 2,000 made-up ones (`demo::many`), and prints one row per
//! kind of frame: how many frames, and the median, the 95th percentile and the worst of each frame's CPU work (its
//! egui pass, the bake in it included, and the tessellation of its shapes, as eframe does after it), in microseconds;
//! the tessellation's median apart; and, for the frames that baked glass, how many and the bake's median.
//!
//! Allocations are not counted: a counting allocator needs `unsafe impl GlobalAlloc`, and the crate forbids `unsafe`.
//!
//! They are ignored by a plain `cargo test`; run them in release, one at a time:
//! `cargo test --release -p devassist-gui perf_ -- --ignored --nocapture --test-threads 1`.

use std::time::Duration;

use devassist_core::repos::state::Repos;
use egui::{Event, Key, Modifiers, Pos2, Rect, pos2, vec2};

use crate::app::tests::{Running, Took, clicked};
use crate::session::Session;
use crate::{baker, demo, overlay, table, theme};

/// The time between two frames: a display at 60 frames a second.
const STEP: f64 = 1.0 / 60.0;
/// Frames drawn before a scenario is measured.
const WARM: usize = 30;
/// Frames measured in a scenario that repeats one kind of frame.
const FRAMES: usize = 240;
/// Times a scenario that has a frame of its own once per round (an overlay opening, a swap) is done.
const ROUNDS: usize = 200;
/// The most frames a movement may take before a round gives up waiting for it to end.
const MOST_FRAMES: usize = 240;
/// How many repositories each scenario is measured with: the demo's, and two made-up lists.
const SIZES: [usize; 3] = [12, 200, 2_000];
/// How many forks the forks screen is measured with: the demo's and a made-up list.
const FORK_SIZES: [usize; 2] = [13, 500];

/// The frames of one kind seen in a scenario, as they are printed.
struct Rows(Vec<(String, Vec<Took>)>);

impl Rows {
    fn new() -> Rows {
        Rows(Vec::new())
    }

    /// Adds `took` to the row `name`, made at its first frame.
    fn add(&mut self, name: &str, took: Took) {
        match self.0.iter_mut().find(|(row, _)| row == name) {
            Some((_, frames)) => frames.push(took),
            None => self.0.push((name.to_owned(), vec![took])),
        }
    }

    /// Adds `took` to the row `name`, or, when it baked glass, to the row of `name`'s frames that bake: a baking frame
    /// is never mixed into a row of frames that do not bake.
    fn add_apart(&mut self, name: &str, took: Took) {
        if took.baked { self.add(&format!("{name}: the frame that bakes"), took) } else { self.add(name, took) }
    }

    /// Prints every row.
    fn print(&self) {
        for (name, frames) in &self.0 {
            println!("{}", line(name, frames));
        }
    }
}

/// `count` as a length, for counts of frames and rounds (at most a few thousand).
fn float(count: usize) -> f32 {
    u16::try_from(count).map_or(f32::from(u16::MAX), f32::from)
}

/// Opens one dialog in a window, its frames added to the rows under a name.
type Opener = Box<dyn Fn(&mut Running, &mut Rows, &str)>;

/// Microseconds of `duration`.
fn micros(duration: Duration) -> u128 {
    duration.as_micros()
}

/// The median, the 95th percentile and the worst of `values`, which must not be empty.
fn spread(mut values: Vec<Duration>) -> (Duration, Duration, Duration) {
    values.sort_unstable();
    let at = |share: usize| values[(values.len() * share / 100).min(values.len() - 1)];
    (at(50), at(95), values[values.len() - 1])
}

/// One printed row: `name`, the frames, and their CPU work's median, 95th percentile and worst, the tessellation's
/// median, and the bakes and their median.
fn line(name: &str, frames: &[Took]) -> String {
    let (median, p95, worst) = spread(frames.iter().map(|took| took.pass + took.tessellate).collect());
    let (tess, ..) = spread(frames.iter().map(|took| took.tessellate).collect());
    let bake_times: Vec<Duration> = frames.iter().filter(|took| took.baked).map(|took| took.bake).collect();
    let bakes = if bake_times.is_empty() { "-".to_owned() } else { format!("{} x {}", bake_times.len(), micros(spread(bake_times).0)) };
    format!(
        "| {name:<58} | {:>5} | {:>7} | {:>7} | {:>7} | {:>6} | {bakes:>12} |",
        frames.len(),
        micros(median),
        micros(p95),
        micros(worst),
        micros(tess)
    )
}

/// The table's head.
fn head(title: &str) {
    let gpu = if devassist_glass::gpu::install_own_device() { "glass on the GPU" } else { "no GPU: glass drawn frosted" };
    println!("\n{title} ({gpu}; microseconds of CPU work per frame)\n");
    println!("| {:<58} | {:>5} | {:>7} | {:>7} | {:>7} | {:>6} | {:>12} |", "scenario", "n", "median", "p95", "worst", "tess", "bakes x med");
    println!("|{:-<60}|{:->7}|{:->9}|{:->9}|{:->9}|{:->8}|{:->14}|", "", "", "", "", "", "", "");
}

/// A window of the demo's pages over `repos`, motion on, the sidebar shown, drawn until it is at rest, then measured.
fn window(repos: Repos) -> Running {
    window_of(Session::demo(repos))
}

/// A window of `session`'s pages, motion on, the sidebar shown, drawn until it is at rest, then measured.
fn window_of(session: Session) -> Running {
    let mut window = Running::new(true, true, session);
    for _ in 0..WARM {
        window.frame(STEP, Vec::new());
    }
    window.measure = true;
    window
}

/// One frame of `window`, `STEP` after the last, with `events`; how long it took.
fn frame(window: &mut Running, events: Vec<Event>) -> Took {
    // The app's `logic` first: the session's tick, which takes in what the core's workers sent.
    let start = std::time::Instant::now();
    window.session.tick_at(Duration::from_secs_f64(window.time + STEP));
    let tick = start.elapsed();
    window.frame(STEP, events);
    Took { pass: window.took.pass + tick, ..window.took }
}

/// Frames of `window` with no input until no movement asks for another, at most [`MOST_FRAMES`]; each added to
/// `rows` as `baking` when it baked glass and as `moving` otherwise.
fn until_rest(window: &mut Running, rows: &mut Rows, (baking, moving): (&str, &str)) {
    for _ in 0..MOST_FRAMES {
        let took = frame(window, Vec::new());
        rows.add(if took.baked { baking } else { moving }, took);
        if !window.repaint {
            return;
        }
    }
    println!("  ({moving}: still moving after {MOST_FRAMES} frames)");
}

/// The press of `key`, and its letting go.
fn key(key: Key, pressed: bool, repeat: bool) -> Event {
    Event::Key { key, physical_key: None, pressed, repeat, modifiers: Modifiers::NONE }
}

/// `text` typed.
fn typed(text: &str) -> Event {
    Event::Text(text.to_owned())
}

/// A key pressed in one frame and let go in the next, each measured as `name` (a frame that bakes apart).
fn tap(window: &mut Running, rows: &mut Rows, name: &str, pressed: Key) {
    let took = frame(window, vec![key(pressed, true, false)]);
    rows.add_apart(name, took);
    let took = frame(window, vec![key(pressed, false, false)]);
    rows.add_apart(name, took);
}

/// The table's room for its lines in `window`.
fn body(window: &Running) -> Rect {
    table::body_rect(window.layout().panel)
}

/// The scenario `name` with `count` repositories.
fn named(name: &str, count: usize) -> String {
    format!("{name}, {count} repos")
}

#[test]
#[ignore = "a benchmark: cargo test --release -p devassist-gui perf_ -- --ignored --nocapture --test-threads 1"]
fn perf_table() {
    head("The table");
    for count in SIZES {
        let mut rows = Rows::new();
        // At rest: a frame asked for, with nothing changed.
        let mut window = window(demo::many(count));
        for _ in 0..FRAMES {
            let took = frame(&mut window, Vec::new());
            rows.add(&named("table at rest", count), took);
        }
        // The same with motion off, which keeps no picture of the page for a swap.
        let mut still = Running::new(false, true, Session::demo(demo::many(count)));
        for _ in 0..WARM {
            still.frame(STEP, Vec::new());
        }
        still.measure = true;
        for _ in 0..FRAMES {
            let took = frame(&mut still, Vec::new());
            rows.add(&named("table at rest, motion off", count), took);
        }
        // The pointer over the rows, a little further each frame, so the hovered row changes every other frame.
        let room = body(&window);
        for index in 0..FRAMES {
            let y = room.top() + 4.0 + (float(index) * theme::ROW_HEIGHT / 2.0) % (room.height() - 8.0);
            let took = frame(&mut window, vec![Event::PointerMoved(pos2(room.center().x, y))]);
            rows.add(&named("pointer moving over rows", count), took);
        }
        // The wheel over the table, down then up.
        for index in 0..FRAMES {
            let down = (index / 60) % 2 == 0;
            let at = Event::PointerMoved(room.center());
            let took = frame(&mut window, vec![at, crate::dialogs::testing::wheel(if down { -40.0 } else { 40.0 })]);
            rows.add(&named("scrolling the table", count), took);
        }
        // The highlight moving with a held key, down then up.
        window.session.repos_mut().unwrap().pick("dotfiles");
        for index in 0..FRAMES {
            let down = (index / 30) % 2 == 0;
            let took = frame(&mut window, vec![key(if down { Key::ArrowDown } else { Key::ArrowUp }, true, true)]);
            rows.add(&named("highlight moving with a held key", count), took);
        }
        frame(&mut window, vec![key(Key::ArrowUp, false, false)]);
        // Sorting by each key in turn, at every frame.
        for _ in 0..FRAMES {
            let took = frame(&mut window, vec![typed("s")]);
            rows.add(&named("sorting (each frame changes the sort)", count), took);
        }
        // Folding and unfolding a group: the frame it changes, and the frames of its glide.
        for round in 0..ROUNDS / 4 {
            let _ = round;
            window.session.repos_mut().unwrap().toggle_group("Work");
            let took = frame(&mut window, Vec::new());
            rows.add(&named("fold or unfold: its frame", count), took);
            until_rest(&mut window, &mut rows, (&named("fold: frame that bakes", count), &named("fold or unfold: the glide's frames", count)));
        }
        // Typing into the filter: the frame the filter changes, and the five after.
        frame(&mut window, vec![typed("/")]);
        for round in 0..ROUNDS / 2 {
            let change = if round % 2 == 0 { vec![typed("e")] } else { vec![key(Key::Backspace, true, false), key(Key::Backspace, false, false)] };
            let took = frame(&mut window, change);
            rows.add(&named("filter: the frame a letter changes it", count), took);
            for _ in 0..5 {
                let took = frame(&mut window, Vec::new());
                rows.add(&named("filter: the frames after", count), took);
            }
        }
        rows.print();
    }
}

#[test]
#[ignore = "a benchmark: cargo test --release -p devassist-gui perf_ -- --ignored --nocapture --test-threads 1"]
fn perf_overlays() {
    head("Menus and dialogs (each opening bakes its pane anew, as the first time it opens)");
    for count in SIZES {
        let mut rows = Rows::new();
        let mut window = window(demo::many(count));
        // The row's menu, opened by Enter on api's row and closed by Esc.
        for _ in 0..ROUNDS {
            window.baker.forget_overlays();
            window.session.repos_mut().unwrap().pick("api");
            tap(&mut window, &mut rows, &named("menu: the frames of its key", count), Key::Enter);
            until_rest(&mut window, &mut rows, (&named("menu opening: the frame that bakes", count), &named("menu opening: its spring", count)));
            tap(&mut window, &mut rows, &named("menu: the frames of Esc", count), Key::Escape);
            until_rest(&mut window, &mut rows, (&named("menu closing: frame that bakes", count), &named("menu closing", count)));
        }
        // The dialogs: Remove (Delete on api's row), Add (a), the progress of a run; each closed by Esc.
        let dialogs: [(&str, Opener); 3] = [
            (
                "Remove",
                Box::new(|window: &mut Running, rows: &mut Rows, name: &str| {
                    window.session.repos_mut().unwrap().pick("api");
                    tap(window, rows, name, Key::Delete);
                }),
            ),
            (
                "Add",
                Box::new(|window: &mut Running, rows: &mut Rows, name: &str| {
                    let took = frame(window, vec![typed("a")]);
                    rows.add_apart(name, took);
                }),
            ),
            (
                "progress",
                Box::new(|window: &mut Running, rows: &mut Rows, name: &str| {
                    demo::show(window.session.repos_mut().unwrap(), "progress").unwrap();
                    let took = frame(window, Vec::new());
                    rows.add_apart(name, took);
                }),
            ),
        ];
        for (dialog, open) in &dialogs {
            for _ in 0..ROUNDS {
                window.baker.forget_overlays();
                open(&mut window, &mut rows, &named(&format!("{dialog} dialog: the frame asked to open it"), count));
                until_rest(
                    &mut window,
                    &mut rows,
                    (
                        &named(&format!("{dialog} dialog opening: the frame that bakes"), count),
                        &named(&format!("{dialog} dialog opening: its spring"), count),
                    ),
                );
                tap(&mut window, &mut rows, &named(&format!("{dialog} dialog: the frames of Esc"), count), Key::Escape);
                until_rest(
                    &mut window,
                    &mut rows,
                    (&named(&format!("{dialog} closing: frame that bakes"), count), &named(&format!("{dialog} dialog closing"), count)),
                );
                if overlay::is_open(&window.ctx) {
                    println!("  ({dialog} did not close)");
                    break;
                }
            }
        }
        rows.print();
    }
}

#[test]
#[ignore = "a benchmark: cargo test --release -p devassist-gui perf_ -- --ignored --nocapture --test-threads 1"]
fn perf_swap_and_forks() {
    head("The swap to the forks and back, and the forks screen");
    for count in SIZES {
        let mut rows = Rows::new();
        let mut window = window(demo::many(count));
        for _ in 0..ROUNDS / 2 {
            demo::show(window.session.repos_mut().unwrap(), "forks").unwrap();
            let took = frame(&mut window, Vec::new());
            rows.add(&named("swap to the forks: its first frame", count), took);
            until_rest(
                &mut window,
                &mut rows,
                (&named("swap to the forks: frame that bakes", count), &named("swap to the forks: its frames", count)),
            );
            let back = window.layout().toggle.center();
            for events in clicked(back) {
                let took = frame(&mut window, events);
                rows.add(&named("swap back: the frames of the click", count), took);
            }
            until_rest(&mut window, &mut rows, (&named("swap back: frame that bakes", count), &named("swap back: its frames", count)));
        }
        rows.print();
    }
    for forks in FORK_SIZES {
        let mut rows = Rows::new();
        let mut repos = demo::repos();
        demo::with_forks(&mut repos, forks);
        demo::show(&mut repos, "forks").unwrap();
        let mut window = window(repos);
        let name = |what: &str| format!("{what}, {forks} forks");
        for _ in 0..FRAMES {
            let took = frame(&mut window, Vec::new());
            rows.add(&name("forks at rest"), took);
        }
        let room = window.layout().panel;
        for index in 0..FRAMES {
            let y = room.top() + 60.0 + (float(index) * theme::ROW_HEIGHT / 2.0) % (room.height() - 80.0);
            let took = frame(&mut window, vec![Event::PointerMoved(pos2(room.center().x, y))]);
            rows.add(&name("pointer moving over forks"), took);
        }
        for index in 0..FRAMES {
            let down = (index / 60) % 2 == 0;
            let took = frame(&mut window, vec![Event::PointerMoved(room.center()), crate::dialogs::testing::wheel(if down { -40.0 } else { 40.0 })]);
            rows.add(&name("scrolling the forks"), took);
        }
        rows.print();
    }
}

#[test]
#[ignore = "a benchmark: cargo test --release -p devassist-gui perf_ -- --ignored --nocapture --test-threads 1"]
fn perf_played_run() {
    head("A played update in the demo (Update all), its frames while the progress dialog fills");
    for count in SIZES {
        let mut rows = Rows::new();
        let mut window = window_of(Session::playing_demo(demo::many(count)));
        let mut runs = 0;
        while rows.0.first().is_none_or(|(_, frames)| frames.len() < FRAMES) && runs < 20 {
            runs += 1;
            let took = frame(&mut window, vec![typed("U")]);
            rows.add(&named("played run: its frames", count), took);
            for _ in 0..FRAMES * 4 {
                let took = frame(&mut window, Vec::new());
                rows.add(&named("played run: its frames", count), took);
                if !window.session.playing() && !window.repaint {
                    break;
                }
            }
            // Its dialog, still open at the end, is closed.
            tap(&mut window, &mut rows, &named("played run: closing its dialog", count), Key::Escape);
            until_rest(&mut window, &mut rows, (&named("played run: frame that bakes", count), &named("played run: closing its dialog", count)));
        }
        rows.print();
    }
}

/// How many tasks wait behind the run in the long queue Home is measured with.
const LONG_QUEUE: usize = 200;

/// A window of `repos` on Home, motion on, the sidebar shown, at rest, then measured.
fn home_window(repos: Repos) -> Running {
    let mut window = Running::new(true, true, Session::demo(repos));
    window.pages.page = crate::shell::Page::Home;
    for _ in 0..WARM {
        window.frame(STEP, Vec::new());
    }
    window.measure = true;
    window
}

#[test]
#[ignore = "a benchmark: cargo test --release -p devassist-gui perf_ -- --ignored --nocapture --test-threads 1"]
fn perf_home() {
    head("Home: at rest, with the drawing's run (its loader turns, so every frame draws), and with a long queue");
    for count in SIZES {
        let mut rows = Rows::new();
        let mut window = home_window(demo::many(count));
        for _ in 0..FRAMES {
            let took = frame(&mut window, Vec::new());
            rows.add(&named("home at rest", count), took);
        }
        let mut repos = demo::many(count);
        demo::show(&mut repos, demo::RUNNING).unwrap();
        let mut window = home_window(repos);
        for _ in 0..FRAMES {
            let took = frame(&mut window, Vec::new());
            rows.add(&named("home with a run", count), took);
        }
        let mut repos = demo::many(count);
        demo::show(&mut repos, demo::RUNNING).unwrap();
        for index in 0..LONG_QUEUE {
            let name = repos.installed[index % repos.installed.len()].folder.clone();
            repos.hold_waiting(devassist_core::repos::state::HeldWish::Update { names: vec![name], skipped: None });
        }
        let mut window = home_window(repos);
        for _ in 0..FRAMES {
            let took = frame(&mut window, Vec::new());
            rows.add(&named(&format!("home with a run and {LONG_QUEUE} waiting"), count), took);
        }
        rows.print();
    }
}

#[test]
#[ignore = "a benchmark: cargo test --release -p devassist-gui perf_ -- --ignored --nocapture --test-threads 1"]
fn perf_queue() {
    head("The Queue page: the drawing's run with a long queue behind it, at rest (its loader turns) and scrolled by the wheel");
    for count in SIZES {
        let mut rows = Rows::new();
        let mut repos = demo::many(count);
        demo::show(&mut repos, demo::RUNNING).unwrap();
        demo::hold_waiting_updates(&mut repos, LONG_QUEUE);
        let mut window = home_window(repos);
        window.pages.page = crate::shell::Page::Queue;
        for _ in 0..WARM {
            frame(&mut window, Vec::new());
        }
        for _ in 0..FRAMES {
            let took = frame(&mut window, Vec::new());
            rows.add(&named(&format!("queue with {LONG_QUEUE} waiting, at rest"), count), took);
        }
        // The wheel over the list, down then up.
        let room = crate::queue_screen::plan(&window.layout(), &window.session).body;
        for index in 0..FRAMES {
            let down = (index / 60) % 2 == 0;
            let took = frame(&mut window, vec![Event::PointerMoved(room.center()), crate::dialogs::testing::wheel(if down { -40.0 } else { 40.0 })]);
            rows.add(&named(&format!("queue with {LONG_QUEUE} waiting, scrolling"), count), took);
        }
        rows.print();
    }
}

/// How many lines of output a task keeps (the core's limit): the Last update page is measured with that many.
const OUTPUT_KEPT: usize = 500;

#[test]
#[ignore = "a benchmark: cargo test --release -p devassist-gui perf_ -- --ignored --nocapture --test-threads 1"]
fn perf_last_update() {
    head(
        "The Last update page: the drawing's run under way, its task's output as long as the core keeps it, at rest (its time is kept) and scrolled by the wheel",
    );
    for count in SIZES {
        let mut rows = Rows::new();
        let mut repos = demo::many(count);
        demo::show(&mut repos, demo::PROGRESS_HIDDEN).unwrap();
        let job = repos.job.as_mut().unwrap();
        for line in 0..OUTPUT_KEPT + 100 {
            job.on(devassist_core::task::job::JobEvent::Line(format!("   4c1e2aa..9d03b71  branch-{line:04}  -> origin/branch-{line:04}"), false));
        }
        assert_eq!(job.items[0].output.len(), OUTPUT_KEPT);
        let mut window = home_window(repos);
        window.pages.page = crate::shell::Page::LastUpdate;
        for _ in 0..WARM {
            frame(&mut window, Vec::new());
        }
        for _ in 0..FRAMES {
            let took = frame(&mut window, Vec::new());
            rows.add(&named(&format!("last update with {OUTPUT_KEPT} lines, at rest"), count), took);
        }
        // The wheel over the output, back then forward.
        let output = window.layout().panel.shrink(theme::LAST_PAD).max - egui::vec2(200.0, 100.0);
        for index in 0..FRAMES {
            let back = (index / 60) % 2 == 0;
            let took = frame(&mut window, vec![Event::PointerMoved(output), crate::dialogs::testing::wheel(if back { 40.0 } else { -40.0 })]);
            rows.add(&named(&format!("last update with {OUTPUT_KEPT} lines, scrolling"), count), took);
        }
        assert!(window.session.repos().unwrap().job.as_ref().unwrap().view > 0);
        rows.print();
    }
}

#[test]
#[ignore = "a benchmark: cargo test --release -p devassist-gui perf_ -- --ignored --nocapture --test-threads 1"]
fn perf_parts() {
    head("Parts of a table frame, alone (the core's list, the table's lines, the status)");
    for count in SIZES {
        let mut rows = Rows::new();
        let mut repos = demo::many(count);
        for sorted in [false, true] {
            if sorted {
                repos.toggle_sort();
            }
            let how = if sorted { "attention first" } else { "by name" };
            for _ in 0..FRAMES {
                let start = std::time::Instant::now();
                std::hint::black_box(repos.rows());
                rows.add(&named(&format!("the core's rows(), {how}"), count), Took { pass: start.elapsed(), ..Took::default() });
                let start = std::time::Instant::now();
                std::hint::black_box(crate::repos_view::lines(&repos));
                rows.add(&named(&format!("repos_view::lines, {how}"), count), Took { pass: start.elapsed(), ..Took::default() });
                let start = std::time::Instant::now();
                std::hint::black_box(crate::repos_view::status(&repos));
                rows.add(&named("repos_view::status", count), Took { pass: start.elapsed(), ..Took::default() });
            }
        }
        rows.print();
    }
}

#[test]
#[ignore = "a benchmark: cargo test --release -p devassist-gui perf_ -- --ignored --nocapture --test-threads 1"]
fn perf_stores() {
    head("What the window keeps, as it is used: after each lap of menus, dialogs and swaps (12 repos)");
    let mut window = window(demo::repos());
    let mut rows = Rows::new();
    let say = |window: &Running, lap: usize| {
        let (panes, copies, photos) = window.baker.kept();
        println!(
            "lap {lap:>3}: movements {:>4}, ghosts {}, pane pictures {panes}, prepared copies {copies}, photos {photos}",
            crate::motion::kept(&window.ctx),
            overlay::ghosts(&window.ctx).len()
        );
    };
    say(&window, 0);
    for lap in 1..=50 {
        window.session.repos_mut().unwrap().pick("api");
        tap(&mut window, &mut rows, "menu", Key::Enter);
        until_rest(&mut window, &mut rows, ("bake", "move"));
        tap(&mut window, &mut rows, "menu", Key::Escape);
        until_rest(&mut window, &mut rows, ("bake", "move"));
        tap(&mut window, &mut rows, "remove", Key::Delete);
        until_rest(&mut window, &mut rows, ("bake", "move"));
        tap(&mut window, &mut rows, "remove", Key::Escape);
        until_rest(&mut window, &mut rows, ("bake", "move"));
        demo::show(window.session.repos_mut().unwrap(), "forks").unwrap();
        until_rest(&mut window, &mut rows, ("bake", "move"));
        for events in clicked(window.layout().toggle.center()) {
            frame(&mut window, events);
        }
        until_rest(&mut window, &mut rows, ("bake", "move"));
        for index in 0..30 {
            let room = body(&window);
            frame(&mut window, vec![Event::PointerMoved(pos2(room.center().x, room.top() + 10.0 + float(index) * 20.0))]);
        }
        if [1, 10, 50].contains(&lap) {
            say(&window, lap);
        }
    }
}

/// The panes whose bake is measured alone, each of its own surface and id: a menu, a small dialog, a large dialog, a
/// toolbar capsule.
const PANES: [(&str, &str, theme::Surface, f32, f32); 4] = [
    ("a menu", overlay::MENU, theme::Surface::Menu, 240.0, 330.0),
    ("a small dialog", overlay::DIALOG, theme::Surface::Dialog, 480.0, 260.0),
    ("a large dialog", overlay::DIALOG, theme::Surface::Dialog, 640.0, 560.0),
    ("a capsule", "capsule", theme::Surface::Capsule, 120.0, 36.0),
];

#[test]
#[ignore = "a benchmark: cargo test --release -p devassist-gui perf_ -- --ignored --nocapture --test-threads 1"]
fn perf_bake() {
    head("The bake: the window's first frame (wallpaper, sheets and every pane), and one pane alone by size");
    let mut rows = Rows::new();
    for _ in 0..ROUNDS / 4 {
        let mut window = Running::new(true, true, Session::demo(demo::repos()));
        window.measure = true;
        let took = frame(&mut window, Vec::new());
        rows.add("the window's first frame (everything baked)", took);
    }
    let window = Running::new(true, true, Session::demo(demo::repos()));
    let scene = baker::Scene { size: [1440.0, 900.0], pixels_per_point: 1.0, mode: theme::Mode::Light, backdrop: "lake".to_owned(), blur: true };
    for (name, id, surface, w, h) in PANES {
        let mut baker = baker::Baker::new();
        let ctx = window.ctx.clone();
        for index in 0..=ROUNDS {
            // Each a pixel further right: a picture of its own, so each frame bakes it.
            let rect = Rect::from_min_size(Pos2::new(300.0 + float(index), 200.0), vec2(w, h));
            let want = baker::Want { id, rect, radius: theme::RADIUS_PANE, surface };
            let mut took = Took::default();
            let output = ctx.run_pass(egui::RawInput::default(), |ctx| {
                let start = std::time::Instant::now();
                baker.frame(ctx, &scene, std::slice::from_ref(&want), Duration::ZERO);
                took.bake = start.elapsed();
            });
            output.drop_without_applying_deltas();
            (took.pass, took.baked) = (took.bake, true);
            // The first frame bakes the wallpaper too.
            if index > 0 {
                rows.add(&format!("one pane baked: {name} ({w} x {h} points)"), took);
            }
        }
    }
    // The first frame with the backdrop's photo decoded before it, as the window has it from `Baker::decoding`; and the
    // decode alone.
    for _ in 0..ROUNDS / 4 {
        let mut window = Running::new(true, true, Session::demo(demo::repos()));
        window.baker = baker::Baker::decoding(&["lake"]);
        window.baker.wait_for_photos();
        window.measure = true;
        let took = frame(&mut window, Vec::new());
        rows.add("the window's first frame, its photo decoded before it", took);
        let start = std::time::Instant::now();
        std::hint::black_box(baker::decode("lake"));
        rows.add("decoding the backdrop's photo alone", Took { pass: start.elapsed(), ..Took::default() });
    }
    rows.print();
}

#[test]
#[ignore = "a benchmark: cargo test --release -p devassist-gui perf_ -- --ignored --nocapture --test-threads 1"]
fn perf_settings_appearance() {
    use crate::panels::{Category, Panel, appearance};
    head("Settings on Appearance: at rest, hovered, and one change of the look");
    baker::wait_for_tile_pictures();
    for count in SIZES {
        let mut rows = Rows::new();
        let mut window = Running::new(true, true, Session::demo(demo::many(count)));
        window.pages.panels.ask(Panel::Settings(Category::Appearance));
        for _ in 0..WARM {
            window.frame(STEP, Vec::new());
        }
        window.measure = true;
        // At rest: a frame asked for, with nothing changed.
        for _ in 0..FRAMES {
            let took = frame(&mut window, Vec::new());
            rows.add(&named("Appearance at rest", count), took);
        }
        // The pointer over the tiles, from one to the next, so the hovered tile changes every few frames.
        let content = crate::panels::places(Rect::from_min_size(Pos2::ZERO, window.size)).content;
        let at = appearance::places(content, 0.0);
        let tiles: Vec<Pos2> = at.themes.iter().chain(&at.backdrops).map(|tile| tile.picture.center()).collect();
        for index in 0..FRAMES {
            let took = frame(&mut window, vec![Event::PointerMoved(tiles[(index / 4) % tiles.len()])]);
            rows.add_apart(&named("Appearance, the pointer over the tiles", count), took);
        }
        // One change of the look: the dark theme and the light one in turn, each by a click on its tile; the frames
        // of the click, the frame that bakes the new look, and the frames until the window is at rest.
        for round in 0..ROUNDS / 4 {
            let tile = at.themes[usize::from(round % 2 == 0)].picture.center();
            for events in clicked(tile) {
                let took = frame(&mut window, events);
                rows.add_apart(&named("a change of theme: the frames of its click", count), took);
            }
            until_rest(
                &mut window,
                &mut rows,
                (&named("a change of theme: the frame that bakes", count), &named("a change of theme: after it", count)),
            );
        }
        // The same for the backdrop: the golden hour and the sunrise in turn.
        for round in 0..ROUNDS / 4 {
            let tile = at.backdrops[2 * usize::from(round % 2 == 0)].picture.center();
            for events in clicked(tile) {
                let took = frame(&mut window, events);
                rows.add_apart(&named("a change of backdrop: the frames of its click", count), took);
            }
            until_rest(
                &mut window,
                &mut rows,
                (&named("a change of backdrop: the frame that bakes", count), &named("a change of backdrop: after it", count)),
            );
        }
        // The first change to a backdrop this window has not shown yet: a fresh window each round, its photo taken from
        // the tiles' thread (decoded once in the process), never decoded in the frame.
        for round in 0..ROUNDS / 8 {
            let mut fresh = Running::new(true, true, Session::demo(demo::many(count)));
            fresh.pages.panels.ask(Panel::Settings(Category::Appearance));
            for _ in 0..WARM {
                fresh.frame(STEP, Vec::new());
            }
            fresh.measure = true;
            let tile = at.backdrops[1 + round % (at.backdrops.len() - 1)].picture.center();
            for events in clicked(tile) {
                let took = frame(&mut fresh, events);
                rows.add_apart(&named("the first change to a backdrop new to the window: its click", count), took);
            }
            until_rest(
                &mut fresh,
                &mut rows,
                (
                    &named("the first change to a backdrop new to the window: the frame that bakes", count),
                    &named("the first change to a backdrop new to the window: after it", count),
                ),
            );
        }
        // And the blur, off and on in turn.
        for _ in 0..ROUNDS / 4 {
            for events in clicked(at.blur_switch.center()) {
                let took = frame(&mut window, events);
                rows.add_apart(&named("a change of blur: the frames of its click", count), took);
            }
            until_rest(
                &mut window,
                &mut rows,
                (&named("a change of blur: the frame that bakes", count), &named("a change of blur: after it", count)),
            );
        }
        rows.print();
    }
}

#[test]
#[ignore = "a benchmark: cargo test --release -p devassist-gui perf_ -- --ignored --nocapture --test-threads 1"]
fn perf_help() {
    use crate::panels::Panel;
    head("Help: at rest, its Close hovered, and its list scrolled (never a bake)");
    for count in SIZES {
        let mut rows = Rows::new();
        let mut window = Running::new(true, true, Session::demo(demo::many(count)));
        window.pages.panels.ask(Panel::Help);
        for _ in 0..WARM {
            window.frame(STEP, Vec::new());
        }
        window.measure = true;
        for _ in 0..FRAMES {
            let took = frame(&mut window, Vec::new());
            rows.add(&named("Help at rest", count), took);
        }
        // The pointer on "Close", then on the list beside it, in turn every few frames.
        let mut places = None;
        let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, window.size)), ..Default::default() };
        crate::widgets::tests::context()
            .run_ui(input, |ui| {
                let room = Rect::from_min_size(Pos2::ZERO, window.size);
                places =
                    Some(crate::panels::help::places(ui.painter(), room, (window.pages.page, false), &devassist_core::keys::KeyCombo::default()));
            })
            .drop_without_applying_deltas();
        let Some(places) = places else { return };
        let close = Pos2::new(places.buttons.right() - 30.0, places.buttons.center().y);
        let pointed = [close, places.list.center()];
        for index in 0..FRAMES {
            let took = frame(&mut window, vec![Event::PointerMoved(pointed[(index / 4) % pointed.len()])]);
            rows.add_apart(&named("Help, its Close hovered and not", count), took);
        }
        window.frame(STEP, vec![Event::PointerGone]);
        // Down and Up in turn: the list moves a row a frame.
        for round in 0..FRAMES / 4 {
            let moved = if round % 2 == 0 { Key::ArrowDown } else { Key::ArrowUp };
            tap(&mut window, &mut rows, &named("Help's list scrolled by a key", count), moved);
        }
        rows.print();
    }
}

#[test]
#[ignore = "a benchmark: cargo test --release -p devassist-gui perf_ -- --ignored --nocapture --test-threads 1"]
fn perf_palette() {
    use crate::panels::Panel;
    head("Go to a tool: at rest, a row hovered, and typing in its field (never a bake)");
    for count in SIZES {
        let mut rows = Rows::new();
        let mut window = Running::new(true, true, Session::demo(demo::many(count)));
        window.pages.panels.ask(Panel::Palette);
        for _ in 0..WARM {
            window.frame(STEP, Vec::new());
        }
        window.measure = true;
        // At rest: a frame asked for, with nothing changed.
        for _ in 0..FRAMES {
            let took = frame(&mut window, Vec::new());
            rows.add(&named("the palette at rest", count), took);
        }
        // A row hovered: the pointer over the third row, then the fourth, in turn every few frames, so the hover's
        // fill moves from one to the other.
        let places = crate::panels::palette::places(Rect::from_min_size(Pos2::ZERO, window.size));
        let hovered = [places.rows[2].center(), places.rows[3].center()];
        for index in 0..FRAMES {
            let took = frame(&mut window, vec![Event::PointerMoved(hovered[(index / 4) % hovered.len()])]);
            rows.add_apart(&named("a row of the palette hovered", count), took);
        }
        window.frame(STEP, vec![Event::PointerGone]);
        // Typing: a letter a frame ("settings", then each letter taken back), the list narrowing and widening; a frame
        // that bakes would be printed in a row of its own.
        let word = "settings";
        for round in 0..FRAMES / (2 * word.len()) {
            for letter in word.chars() {
                let took = frame(&mut window, vec![typed(&letter.to_string())]);
                rows.add_apart(&named("typing in the palette", count), took);
            }
            for _ in word.chars() {
                let took = frame(&mut window, vec![key(Key::Backspace, true, false), key(Key::Backspace, false, false)]);
                rows.add_apart(&named("typing in the palette", count), took);
            }
            // Up and Down move the highlight between rounds.
            let moved = if round % 2 == 0 { Key::ArrowDown } else { Key::ArrowUp };
            tap(&mut window, &mut rows, &named("the arrows in the palette", count), moved);
        }
        rows.print();
    }
}
