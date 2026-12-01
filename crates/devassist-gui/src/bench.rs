//! `--demo --bench FILE`: the frame log of the real window.
//!
//! The demo plays a fixed script of made-up input ([`script`]), given to egui through eframe's raw-input hook as if a
//! person did it: the pointer over rows, the row's menu opened by a right click and closed, the Remove dialog opened and
//! closed, the forks and back, the table scrolled, a filter typed and cleared, a played update started and let end, and
//! then Home, the Queue page and back to Repositories by their rows in the sidebar (each a swap of two pages).
//! For every frame the log keeps the CPU time from the hook to the end of the window's update, the time of each glass
//! bake apart, the time since the frame before, and what eframe measured of the frame before (its whole CPU work, the
//! tessellation and the painting included). When the script is over it writes the rows and a summary ([`Summary`]) to
//! the file and closes the window. It reads and writes nothing else, and does nothing a demo cannot do.

use std::fmt::Write as _;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use egui::{Event, Key, Modifiers, PointerButton, Pos2, Rect};

use crate::repos_view::Lines;
use crate::shell::Page;
use crate::table;
use crate::theme::{
    BENCH_AFTER_RUN as AFTER_RUN, BENCH_END, BENCH_FAST as FAST, BENCH_FORKS_STAY, BENCH_GAP, BENCH_HOLD as HOLD, BENCH_HOVER_STEP as HOVER_STEP,
    BENCH_MOST_WAIT as MOST_WAIT, BENCH_SHORT, BENCH_SLOW as SLOW, BENCH_START, BENCH_TYPING, BENCH_WHEEL, BENCH_WHEEL_TURNS,
};

/// When the process started, as near as the program can tell: the first thing `main` does is [`mark_start`].
static STARTED: OnceLock<Instant> = OnceLock::new();

/// Notes the time the process started, for the frame log's time to the first frame. Called first in `main`.
pub fn mark_start() {
    let _ = STARTED.set(Instant::now());
}

/// The points start-up has passed, each with its time: a handful, noted once each.
static MARKS: Mutex<Vec<(&'static str, Instant)>> = Mutex::new(Vec::new());

/// Notes that start-up has reached the point `name`, for the frame log's account of where the time to the first
/// frame goes. A dozen calls in a start, each a clock read.
pub fn mark(name: &'static str) {
    MARKS.lock().unwrap_or_else(PoisonError::into_inner).push((name, Instant::now()));
}

/// The log's account of start-up: each of `marks` with its time since `started` and since the mark before, in
/// microseconds.
#[must_use]
pub(crate) fn startup_text(started: Instant, marks: &[(&'static str, Instant)]) -> String {
    let mut out = String::from(
        "
start-up	at_us	step_us
",
    );
    let mut before = started;
    for (name, at) in marks {
        let _ = writeln!(out, "{name}	{}	{}", micros(at.duration_since(started)), micros(at.duration_since(before)));
        before = *at;
    }
    out
}

/// Where a step of the script acts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Target {
    /// The middle of the row of the repository with this key, as the table places it now.
    Row(&'static str),
    /// The middle of the table's panel.
    Panel,
    /// The shell's round button back, in the sidebar button's place while the forks show.
    Back,
    /// The middle of this page's row in the sidebar.
    Page(Page),
}

/// One step of the script.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Step {
    /// The pointer moves to the target.
    Move(Target),
    /// A pointer button goes down at the target.
    Down(Target, PointerButton),
    /// A pointer button is let go at the target.
    Up(Target, PointerButton),
    /// A key goes down.
    Press(Key),
    /// A key is let go.
    Release(Key),
    /// Text is typed.
    Type(&'static str),
    /// The wheel turns this many points over the table (less than 0 is down the list).
    Wheel(f32),
    /// The played update is waited for: the script goes on once it has ended.
    AwaitRun,
    /// The log is over.
    End,
}

/// A step, due this many seconds after the window's first frame (after the run ended, for the steps after
/// [`Step::AwaitRun`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Scripted {
    /// When it is due, in seconds.
    pub at: f64,
    /// What it does.
    pub step: Step,
}

/// The rows the pointer moves over, top to bottom of the demo's table.
const HOVERED: [&str; 8] = ["dotfiles", "homelab", "recipes", "api", "customer-portal-i18n", "portal", "web", "DevAssist"];

/// The fixed script, in order of time; the times after [`Step::AwaitRun`] count from the end of the played update.
#[must_use]
pub(crate) fn script() -> Vec<Scripted> {
    let mut steps = Vec::new();
    let mut at = BENCH_START;
    let mut add = |at: f64, step: Step| steps.push(Scripted { at, step });
    // The pointer over the rows, down and back up.
    for row in HOVERED.iter().chain(HOVERED.iter().rev()) {
        add(at, Step::Move(Target::Row(row)));
        at += HOVER_STEP;
    }
    // The row's menu by a right click on api, closed by Esc.
    let api = Target::Row("api");
    at += BENCH_SHORT;
    for (offset, step) in click(api, PointerButton::Secondary) {
        add(at + offset, step);
    }
    at += BENCH_GAP;
    for (offset, step) in key(Key::Escape) {
        add(at + offset, step);
    }
    // api picked by a click, the Remove dialog by Delete, closed by Esc.
    at += BENCH_GAP;
    for (offset, step) in click(api, PointerButton::Primary) {
        add(at + offset, step);
    }
    at += BENCH_SHORT;
    for (offset, step) in key(Key::Delete) {
        add(at + offset, step);
    }
    at += BENCH_GAP;
    for (offset, step) in key(Key::Escape) {
        add(at + offset, step);
    }
    // The forks of the highlighted api (f), and back by the round button.
    at += BENCH_GAP;
    add(at, Step::Type("f"));
    at += BENCH_FORKS_STAY;
    for (offset, step) in click(Target::Back, PointerButton::Primary) {
        add(at + offset, step);
    }
    // The table scrolled down and up again.
    at += BENCH_GAP;
    add(at, Step::Move(Target::Panel));
    for turn in 0..BENCH_WHEEL_TURNS {
        at += 1.0 / f64::from(BENCH_WHEEL_TURNS);
        add(at, Step::Wheel(if turn < BENCH_WHEEL_TURNS / 2 { -BENCH_WHEEL } else { BENCH_WHEEL }));
    }
    // The filter: "/" to type into it, "api" a letter at a time, Esc to clear it.
    at += BENCH_SHORT;
    add(at, Step::Type("/"));
    for letter in ["a", "p", "i"] {
        at += BENCH_TYPING;
        add(at, Step::Type(letter));
    }
    at += BENCH_SHORT;
    for (offset, step) in key(Key::Escape) {
        add(at + offset, step);
    }
    // A played update of all (U), waited for; its dialog closed by Esc once it has ended.
    at += BENCH_GAP;
    add(at, Step::Type("U"));
    add(at + HOLD, Step::AwaitRun);
    let mut at = AFTER_RUN;
    for (offset, step) in key(Key::Escape) {
        add(at + offset, step);
    }
    // Home, the Queue page and back to Repositories by their rows in the sidebar: the pages swap as a pair each time.
    for page in [Page::Home, Page::Queue, Page::Repositories] {
        at += BENCH_FORKS_STAY;
        for (offset, step) in click(Target::Page(page), PointerButton::Primary) {
            add(at + offset, step);
        }
    }
    add(at + BENCH_END, Step::End);
    steps
}

/// A click at `target` with `button`: down, and up a moment later.
fn click(target: Target, button: PointerButton) -> [(f64, Step); 3] {
    [(0.0, Step::Move(target)), (HOLD, Step::Down(target, button)), (2.0 * HOLD, Step::Up(target, button))]
}

/// A press of `key` and its letting go a moment later.
fn key(key: Key) -> [(f64, Step); 2] {
    [(0.0, Step::Press(key)), (HOLD, Step::Release(key))]
}

/// Where the script's targets are in this frame: the table's panel, the shell's button back, the table's lines and how
/// far they are scrolled.
pub(crate) struct Places<'a> {
    /// The table's panel.
    pub panel: Rect,
    /// The sidebar button's place: the round button back while the forks show.
    pub back: Rect,
    /// The sidebar, whose rows go to the pages (empty while it is hidden: a page's row is then nowhere to click).
    pub sidebar: Rect,
    /// The table's lines.
    pub lines: &'a dyn Lines,
    /// How far the lines are moved up.
    pub scroll: f32,
}

impl Places<'_> {
    /// The point of `target`: the middle of the row of a repository (across the table's middle, at its row's height),
    /// the panel's or the button's middle. A row that is not in the table is the panel's middle.
    #[must_use]
    pub(crate) fn point(&self, target: Target) -> Pos2 {
        match target {
            Target::Row(key) => table::dots_rect(self.panel, self.lines, self.scroll, key)
                .map_or(self.panel.center(), |dots| Pos2::new(self.panel.center().x, dots.center().y)),
            Target::Panel => self.panel.center(),
            Target::Back => self.back.center(),
            Target::Page(page) => {
                crate::shell::page_rows(self.sidebar).into_iter().find(|(at, _)| *at == page).map_or(self.sidebar.center(), |(_, row)| row.center())
            }
        }
    }
}

/// The input events `step` gives, at `places`.
#[must_use]
pub(crate) fn events(step: Step, places: &Places<'_>) -> Vec<Event> {
    let button = |target, button, pressed| Event::PointerButton { pos: places.point(target), button, pressed, modifiers: Modifiers::NONE };
    let key = |key, pressed| Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: Modifiers::NONE };
    match step {
        Step::Move(target) => vec![Event::PointerMoved(places.point(target))],
        Step::Down(target, pressed) => vec![button(target, pressed, true)],
        Step::Up(target, pressed) => vec![button(target, pressed, false)],
        Step::Press(pressed) => vec![key(pressed, true)],
        Step::Release(pressed) => vec![key(pressed, false)],
        Step::Type(text) => vec![Event::Text(text.to_owned())],
        Step::Wheel(points) => vec![Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, points),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Wheel,
            modifiers: Modifiers::NONE,
        }],
        Step::AwaitRun | Step::End => Vec::new(),
    }
}

/// One frame as the log keeps it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Frame {
    /// When it started, since the window's first frame.
    pub at: Duration,
    /// The CPU time from the input hook to the end of the window's update.
    pub update: Duration,
    /// The time of the glass bake in it, when it baked.
    pub bake: Option<Duration>,
    /// The time since the frame before started; none for the first.
    pub gap: Option<Duration>,
    /// What eframe measured of the frame before: its whole CPU work.
    pub eframe: Option<Duration>,
}

/// What the log says of all its frames.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Summary {
    /// How many frames.
    pub frames: usize,
    /// The median, the 95th percentile and the worst of the frames' update time.
    pub update: [Duration; 3],
    /// The same of eframe's measure of each frame's whole CPU work.
    pub eframe: [Duration; 3],
    /// The same of the time between frames.
    pub gap: [Duration; 3],
    /// How many frames took longer than [`FAST`] and longer than [`SLOW`] to update.
    pub over: [usize; 2],
    /// How many frames baked glass, and the bakes' time in all.
    pub bakes: (usize, Duration),
    /// The longest a frame that baked nothing took to update.
    pub worst_unbaked: Duration,
    /// The time from the process's start to the end of the first frame's update.
    pub first_frame: Option<Duration>,
}

/// The median, the 95th percentile (the value below which 95 of 100 lie, the nearest rank) and the largest of
/// `values`; zeros for none.
#[must_use]
pub(crate) fn spread(mut values: Vec<Duration>) -> [Duration; 3] {
    if values.is_empty() {
        return [Duration::ZERO; 3];
    }
    values.sort_unstable();
    let rank = |share: usize| values[(values.len() * share).div_ceil(100).saturating_sub(1).min(values.len() - 1)];
    [rank(50), rank(95), values[values.len() - 1]]
}

/// The summary of `frames`, the first of which ended `first_frame` after the process started.
#[must_use]
pub(crate) fn summary(frames: &[Frame], first_frame: Option<Duration>) -> Summary {
    let updates: Vec<Duration> = frames.iter().map(|frame| frame.update).collect();
    let baked: Vec<Duration> = frames.iter().filter_map(|frame| frame.bake).collect();
    Summary {
        frames: frames.len(),
        update: spread(updates.clone()),
        eframe: spread(frames.iter().filter_map(|frame| frame.eframe).collect()),
        gap: spread(frames.iter().filter_map(|frame| frame.gap).collect()),
        over: [FAST, SLOW].map(|limit| updates.iter().filter(|update| **update > limit).count()),
        bakes: (baked.len(), baked.iter().sum()),
        worst_unbaked: frames.iter().filter(|frame| frame.bake.is_none()).map(|frame| frame.update).max().unwrap_or_default(),
        first_frame,
    }
}

/// Microseconds of `duration`.
fn micros(duration: Duration) -> u128 {
    duration.as_micros()
}

/// The log's text: the summary, then one line per frame.
#[must_use]
pub(crate) fn text(frames: &[Frame], summary: &Summary) -> String {
    let three =
        |[median, p95, worst]: [Duration; 3]| format!("median {} us, 95th percentile {} us, worst {} us", micros(median), micros(p95), micros(worst));
    let mut out = String::new();
    let _ = writeln!(out, "DevAssist frame log (--demo --bench)");
    let _ = writeln!(out, "frames: {}", summary.frames);
    let _ = writeln!(out, "update (input hook to the end of the window's update): {}", three(summary.update));
    let _ = writeln!(out, "eframe's measure of the whole frame's CPU work: {}", three(summary.eframe));
    let _ = writeln!(out, "time between frames: {}", three(summary.gap));
    let _ = writeln!(out, "updates over 8.3 ms: {}, over 16.7 ms: {}", summary.over[0], summary.over[1]);
    let _ = writeln!(out, "worst update of a frame that baked nothing: {} us", micros(summary.worst_unbaked));
    let _ = writeln!(out, "frames that baked glass: {}, their bakes {} us in all", summary.bakes.0, micros(summary.bakes.1));
    match summary.first_frame {
        Some(first) => {
            let _ = writeln!(out, "from the process's start to the end of the first frame's update: {} us", micros(first));
        }
        None => {
            let _ = writeln!(out, "from the process's start to the first frame: not known");
        }
    }
    let _ = writeln!(out, "\nframe\tat_ms\tupdate_us\tbake_us\tgap_us\teframe_us");
    let optional = |value: Option<Duration>| value.map_or_else(|| "-".to_owned(), |value| micros(value).to_string());
    for (index, frame) in frames.iter().enumerate() {
        let _ = writeln!(
            out,
            "{index}\t{}\t{}\t{}\t{}\t{}",
            frame.at.as_millis(),
            micros(frame.update),
            optional(frame.bake),
            optional(frame.gap),
            optional(frame.eframe)
        );
    }
    out
}

/// The frame log of a window started with `--bench`: where it is written, the script's steps still to come, and the
/// frames so far.
pub(crate) struct Log {
    path: PathBuf,
    steps: std::collections::VecDeque<Scripted>,
    frames: Vec<Frame>,
    /// When the window's first frame started.
    first: Option<Instant>,
    /// When this frame started, in the input hook.
    began: Option<Instant>,
    /// When the played update ended, once it has; the steps after it count from there.
    run_ended: Option<f64>,
    /// Whether the script is over.
    over: bool,
    /// Whether the log was written and the window asked to close.
    done: bool,
}

impl Log {
    /// A log for `path`, at the start of the script.
    #[must_use]
    pub(crate) fn new(path: PathBuf) -> Log {
        Log { path, steps: script().into(), frames: Vec::new(), first: None, began: None, run_ended: None, over: false, done: false }
    }

    /// In the input hook: notes the frame's start and adds the events of the steps that are due to `input`, their
    /// targets at `places`; `playing` is whether the played update is still running. Asks for the next frame while the
    /// script goes on.
    pub(crate) fn input(&mut self, ctx: &egui::Context, input: &mut egui::RawInput, places: &Places<'_>, playing: bool) {
        let now = Instant::now();
        self.began = Some(now);
        let first = *self.first.get_or_insert(now);
        let elapsed = now.duration_since(first).as_secs_f64();
        for step in self.due(elapsed, playing) {
            input.events.extend(events(step, places));
        }
        if !self.done {
            ctx.request_repaint();
        }
    }

    /// The steps due `elapsed` seconds after the first frame, taken from the script; `playing` is whether the played
    /// update is still running, which [`Step::AwaitRun`] waits for (at most [`MOST_WAIT`]). The steps after it count
    /// from the moment it was over; the script is over with [`Step::End`].
    fn due(&mut self, elapsed: f64, playing: bool) -> Vec<Step> {
        let mut due = Vec::new();
        while let Some(next) = self.steps.front().copied() {
            let at = self.run_ended.map_or(next.at, |ended| ended + next.at);
            if next.step == Step::AwaitRun {
                if elapsed < at || (playing && elapsed - at < MOST_WAIT) {
                    break;
                }
                self.run_ended = Some(elapsed);
            } else if elapsed < at {
                break;
            }
            self.steps.pop_front();
            self.over |= next.step == Step::End;
            due.push(next.step);
        }
        due
    }

    /// At the end of the window's update: notes the frame, with the time `bake` the baker took in it and what eframe
    /// measured of the frame before (`eframe`, seconds). When the script is over, writes the log and asks the window to
    /// close.
    pub(crate) fn end(&mut self, ctx: &egui::Context, bake: Option<Duration>, eframe: Option<f32>) {
        let (Some(first), Some(began)) = (self.first, self.began.take()) else { return };
        let at = began.duration_since(first);
        let gap = self.frames.last().map(|last| at.saturating_sub(last.at));
        let eframe = eframe.filter(|seconds| seconds.is_finite() && *seconds >= 0.0).map(Duration::from_secs_f32);
        self.frames.push(Frame { at, update: began.elapsed(), bake, gap, eframe });
        if self.done || !self.over {
            return;
        }
        self.done = true;
        let first_frame = STARTED.get().map(|started| first.duration_since(*started) + self.frames[0].update);
        let summary = summary(&self.frames, first_frame);
        let mut written = text(&self.frames, &summary);
        if let Some(started) = STARTED.get() {
            let mut marks = MARKS.lock().unwrap_or_else(PoisonError::into_inner).clone();
            marks.push(("the first frame begins", first));
            marks.push(("the first frame's update ends", first + self.frames[0].update));
            marks.sort_by_key(|(_, at)| *at);
            written.push_str(&startup_text(*started, &marks));
        }
        match std::fs::write(&self.path, written) {
            Ok(()) => log::info!("the frame log is written to {}", self.path.display()),
            Err(error) => log::error!("the frame log could not be written to {}: {error}", self.path.display()),
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::demo;

    #[test]
    fn the_script_does_each_thing_in_time_and_ends_after_the_run() {
        let steps = script();
        let wait = steps.iter().position(|step| step.step == Step::AwaitRun).expect("the script waits for no run");
        for part in [&steps[..wait], &steps[wait + 1..]] {
            assert!(part.windows(2).all(|pair| pair[0].at <= pair[1].at), "a step comes before the one before it");
        }
        assert_eq!(steps.last().map(|step| step.step), Some(Step::End));
        let has = |step: Step| steps.iter().filter(|scripted| scripted.step == step).count();
        let api = Target::Row("api");
        assert_eq!(has(Step::Down(api, PointerButton::Secondary)), 1, "the menu by a right click");
        assert_eq!(has(Step::Up(api, PointerButton::Secondary)), 1);
        assert_eq!(has(Step::Down(api, PointerButton::Primary)), 1, "api picked");
        assert_eq!(has(Step::Press(Key::Delete)), 1, "the Remove dialog");
        assert_eq!(has(Step::Press(Key::Escape)), 4, "the menu, the dialog, the filter and the run's dialog closed");
        assert_eq!(has(Step::Type("f")), 1, "the forks");
        assert_eq!(has(Step::Down(Target::Back, PointerButton::Primary)), 1, "back from the forks");
        assert_eq!(has(Step::Type("/")), 1, "the filter");
        assert_eq!(has(Step::Type("U")), 1, "the played update");
        assert!(steps.iter().filter(|step| matches!(step.step, Step::Wheel(_))).count() >= 30, "too little scrolling");
        assert!(steps.iter().filter(|step| matches!(step.step, Step::Move(Target::Row(_)))).count() >= HOVERED.len(), "too little hovering");
        // The run is started before it is waited for.
        let update = steps.iter().position(|step| step.step == Step::Type("U")).unwrap();
        assert!(update < wait);
        // After it, Home, the Queue page and back to Repositories, each by a click on its row in the sidebar, in that
        // order, the last before the end.
        let visits: Vec<Page> = steps[wait..]
            .iter()
            .filter_map(|scripted| match scripted.step {
                Step::Up(Target::Page(page), PointerButton::Primary) => Some(page),
                _ => None,
            })
            .collect();
        assert_eq!(visits, [Page::Home, Page::Queue, Page::Repositories]);
        for page in visits {
            assert_eq!(has(Step::Down(Target::Page(page), PointerButton::Primary)), 1, "{page:?}");
        }
    }

    #[test]
    fn steps_are_given_when_due_and_the_rest_wait_for_the_run_to_end() {
        let mut log = Log::new(PathBuf::from("unused.txt"));
        assert!(log.due(0.5, false).is_empty(), "a step before its time");
        assert_eq!(log.due(1.0, false), [Step::Move(Target::Row(HOVERED[0]))]);
        let start = script().iter().find(|step| step.step == Step::AwaitRun).unwrap().at;
        // Everything up to the wait, at once when it is late; the wait holds while the run plays.
        let before = log.due(start + 10.0, true);
        assert_eq!(before.last(), Some(&Step::Type("U")));
        assert!(log.due(start + 20.0, true).is_empty() && !log.over);
        // The run ends: the wait is over, and the rest is due from then.
        let ended = start + 30.0;
        assert_eq!(log.due(ended, false), [Step::AwaitRun]);
        assert_eq!(log.due(ended + AFTER_RUN - 0.01, false), []);
        assert_eq!(log.due(ended + AFTER_RUN, false), [Step::Press(Key::Escape)]);
        assert!(!log.over);
        assert_eq!(log.due(ended + AFTER_RUN + 1.0, false), [Step::Release(Key::Escape)]);
        assert!(!log.over);
        // Then Home, the Queue page and Repositories, each clicked in the sidebar, and the end.
        let home = Target::Page(Page::Home);
        assert_eq!(log.due(ended + AFTER_RUN + BENCH_FORKS_STAY, false), [Step::Move(home)]);
        let rest = log.due(ended + AFTER_RUN + 4.0 * BENCH_FORKS_STAY + BENCH_END, false);
        assert_eq!(rest.last(), Some(&Step::End));
        assert!(log.over && log.steps.is_empty());
        // A run that never ends is waited for at most MOST_WAIT.
        let mut log = Log::new(PathBuf::from("unused.txt"));
        log.due(start, true);
        assert_eq!(log.due(start + MOST_WAIT - 1.0, true), []);
        assert_eq!(log.due(start + MOST_WAIT, true), [Step::AwaitRun]);
    }

    #[test]
    fn a_step_is_the_input_a_person_would_give_where_its_target_is() {
        let repos = demo::repos();
        let lines = crate::repos_view::lines(&repos);
        let layout = crate::shell::layout(egui::vec2(1440.0, 900.0), true, true);
        let places = Places { panel: layout.panel, back: layout.toggle, sidebar: layout.sidebar, lines: &lines, scroll: 0.0 };
        let dots = table::dots_rect(layout.panel, &lines, 0.0, "api").unwrap();
        let api = places.point(Target::Row("api"));
        assert_eq!(api, Pos2::new(layout.panel.center().x, dots.center().y));
        assert_eq!(table::repo_at(layout.panel, &lines, 0.0, api), Some("api"), "the point is not on api's row");
        assert_eq!(places.point(Target::Row("nowhere")), layout.panel.center());
        assert_eq!(places.point(Target::Back), layout.toggle.center());
        // A page's row in the sidebar.
        for (page, row) in crate::shell::page_rows(layout.sidebar) {
            assert_eq!(places.point(Target::Page(page)), row.center(), "{page:?}");
        }
        // Scrolled, the row is where the table puts it.
        let scrolled = Places { scroll: 40.0, ..places };
        assert_eq!(table::repo_at(layout.panel, &lines, 40.0, scrolled.point(Target::Row("api"))), Some("api"));
        let right = |pressed| Event::PointerButton { pos: api, button: PointerButton::Secondary, pressed, modifiers: Modifiers::NONE };
        assert_eq!(events(Step::Down(Target::Row("api"), PointerButton::Secondary), &places), [right(true)]);
        assert_eq!(events(Step::Up(Target::Row("api"), PointerButton::Secondary), &places), [right(false)]);
        assert_eq!(events(Step::Move(Target::Panel), &places), [Event::PointerMoved(layout.panel.center())]);
        assert_eq!(events(Step::Type("f"), &places), [Event::Text("f".to_owned())]);
        let key = |pressed| Event::Key { key: Key::Delete, physical_key: None, pressed, repeat: false, modifiers: Modifiers::NONE };
        assert_eq!(events(Step::Press(Key::Delete), &places), [key(true)]);
        assert_eq!(events(Step::Release(Key::Delete), &places), [key(false)]);
        assert!(matches!(events(Step::Wheel(-20.0), &places)[..], [Event::MouseWheel { delta, .. }] if delta == egui::vec2(0.0, -20.0)));
        assert!(events(Step::AwaitRun, &places).is_empty() && events(Step::End, &places).is_empty());
    }

    fn ms(ms: u64) -> Duration {
        Duration::from_millis(ms)
    }

    #[test]
    fn the_summary_counts_and_ranks_the_frames() {
        assert_eq!(spread(Vec::new()), [Duration::ZERO; 3]);
        assert_eq!(spread(vec![ms(3)]), [ms(3); 3]);
        // 1..=20 ms: the median is the 10th, the 95th percentile the 19th, the worst the 20th.
        let values: Vec<Duration> = (1..=20).rev().map(ms).collect();
        assert_eq!(spread(values), [ms(10), ms(19), ms(20)]);
        let frame = |at: u64, update: u64, bake: Option<u64>| Frame {
            at: ms(at),
            update: ms(update),
            bake: bake.map(ms),
            gap: (at > 0).then(|| ms(16)),
            eframe: Some(ms(update + 1)),
        };
        let frames = [frame(0, 30, Some(25)), frame(16, 2, None), frame(32, 9, None), frame(48, 17, Some(12)), frame(64, 1, None)];
        let summary = summary(&frames, Some(ms(400)));
        assert_eq!(summary.frames, 5);
        assert_eq!(summary.update, [ms(9), ms(30), ms(30)]);
        assert_eq!(summary.eframe, [ms(10), ms(31), ms(31)]);
        assert_eq!(summary.gap, [ms(16); 3]);
        assert_eq!(summary.over, [3, 2], "over 8.3 ms: 30, 9 and 17; over 16.7 ms: 30 and 17");
        assert_eq!(summary.bakes, (2, ms(37)));
        assert_eq!(summary.worst_unbaked, ms(9));
        assert_eq!(summary.first_frame, Some(ms(400)));
        let text = text(&frames, &summary);
        assert!(text.contains("updates over 8.3 ms: 3, over 16.7 ms: 2"), "{text}");
        assert!(text.contains("frames that baked glass: 2, their bakes 37000 us in all"), "{text}");
        assert!(text.contains("\n3\t48\t17000\t12000\t16000\t18000\n"), "{text}");
        assert!(text.contains("\n0\t0\t30000\t25000\t-\t31000\n"), "{text}");
    }
}
