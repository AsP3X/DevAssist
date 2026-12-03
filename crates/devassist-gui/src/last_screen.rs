//! The Last update page: the run the core keeps (`Repos::job`, the one that runs or the last that ran), as a page
//! instead of a dialog, on one frosted panel (the panel's sheet, as the table's). Built to the progress dialog's
//! pattern, with the dialog's own parts ([`crate::dialogs::tasks`], [`crate::dialogs::output`],
//! [`crate::dialogs::header_line`]): the run's title, under it the line the dialog has under its title (how far it is,
//! or how it ended), its time at the right; the tasks, a click or Up and Down picking one (the core's pick, so the
//! dialog shows the same one); and the picked task's output, filling the rest of the panel, scrolled by the wheel.
//! While the run goes on, "Show progress" shows its dialog. Without a run: the core's sentence, `NOTHING_UPDATED`.
//!
//! Nothing is kept on disk: after a restart the page has no run, as `l` in the terminal app has none.
//!
//! As the other screens: a [`Plan`] made before the bake ([`plan`]), then [`show`], which draws it and gives back what
//! its keys and presses asked ([`Command`]), for the window to do; the window writes none of the core's fields.

use std::time::Duration;

use devassist_core::repos::state::{NOTHING_UPDATED, Repos};
use devassist_core::task::job::{Job, clock};
use egui::{Align2, Context, FontFamily, Id, Key, Modifiers, Painter, Rect, Ui, pos2, vec2};

use crate::baker::Sheet;
use crate::dialogs::{self, Header, ListIds};
use crate::overlay;
use crate::session::Session;
use crate::shell::{self, Command, Layout};
use crate::theme::{
    self, LAST_BUTTON_HEIGHT, LAST_BUTTON_PAD, LAST_CLOCK_GAP, LAST_CLOCK_STEP, LAST_GAP, LAST_PAD, Mode, OUTPUT_ROWS, TASK_HEIGHT, TASK_ROWS, TEXT,
};
use crate::widgets::{self, font};

/// The button that shows the run's progress dialog while the run goes on.
pub const SHOW_PROGRESS: &str = "Show progress";

/// The names the page's task list keeps its presses, its tints and its bars under: not the dialog's, which may be
/// drawn over it in the same frame.
const LAST_LIST: ListIds = ListIds { row: "last-task", chosen: "last-task-chosen", bar: "last-task-bar" };

/// Where the parts of the page lie inside its panel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Places {
    /// The title and the line under it.
    pub header: Rect,
    /// The run's time, at the right of the title's line.
    pub clock: Rect,
    /// "Show progress", while the run goes on.
    pub button: Option<Rect>,
    /// The box of the tasks.
    pub tasks: Rect,
    /// The box of the picked task's output: the rest of the panel.
    pub output: Rect,
}

/// `count` as a length.
#[expect(clippy::cast_precision_loss, reason = "a count of a few rows")]
fn float(count: usize) -> f32 {
    count as f32
}

/// Where the page's parts lie in `inside` (the panel less its room): the header `header` points tall (its title
/// `title` tall) at the top, as wide as the time (`clock` points) and "Show progress" (`button` points, while the run
/// goes on) leave it, those two at its right on the title's line; under it the tasks, `tasks` rows of them up to the
/// dialog's [`TASK_ROWS`] (more scroll); under them the output, to the bottom. In a short panel the tasks give way to
/// the output's [`OUTPUT_ROWS`] lines first, keeping one row; then the output gives way.
#[must_use]
pub fn places(inside: Rect, (header, title): (f32, f32), tasks: usize, (clock, button): (f32, Option<f32>)) -> Places {
    let y = inside.top() + title / 2.0;
    let button = button.map(|width| {
        Rect::from_min_max(pos2(inside.right() - width, y - LAST_BUTTON_HEIGHT / 2.0), pos2(inside.right(), y + LAST_BUTTON_HEIGHT / 2.0))
    });
    let clock_right = button.map_or(inside.right(), |button| button.left() - LAST_CLOCK_GAP);
    let clock = Rect::from_min_max(pos2(clock_right - clock, inside.top()), pos2(clock_right, inside.top() + title));
    let header = Rect::from_min_size(inside.min, vec2((clock.left() - LAST_GAP - inside.left()).max(0.0), header));
    let top = (header.bottom().max(button.map_or(header.bottom(), |button| button.bottom())) + LAST_GAP).min(inside.bottom());
    let room = inside.bottom() - top;
    let tasks_want = TASK_HEIGHT * float(tasks.min(TASK_ROWS));
    let output_want = dialogs::output_height(OUTPUT_ROWS);
    let tasks_height = tasks_want.min((room - LAST_GAP - output_want).max(TASK_HEIGHT.min(tasks_want))).min(room).max(0.0);
    let tasks = Rect::from_min_size(pos2(inside.left(), top), vec2(inside.width(), tasks_height));
    // A run of no tasks has no task box, and no gap under it.
    let output_top = if tasks_height > 0.0 { (tasks.bottom() + LAST_GAP).min(inside.bottom()) } else { top };
    let output = Rect::from_min_max(pos2(inside.left(), output_top), pos2(inside.right(), inside.bottom()));
    Places { header, clock, button, tasks, output }
}

/// What the page draws of a run: its header laid out, its time in words, and where its parts lie.
#[derive(Clone, Debug)]
struct Shown {
    /// The title and the line under it, laid out.
    header: Header,
    /// The run's time: how long it has run, or ran.
    clock: String,
    /// Where the parts lie.
    places: Places,
}

/// Everything the screen draws, decided before it is drawn (and its glass baked).
#[derive(Clone, Debug)]
pub struct Plan {
    /// The panel: one frosted sheet.
    pub panel: Rect,
    /// The run and where its parts lie; none without a run.
    shown: Option<Shown>,
}

impl Plan {
    /// Where the parts of the page lie: none without a run.
    #[must_use]
    pub fn places(&self) -> Option<Places> {
        self.shown.as_ref().map(|shown| shown.places)
    }
}

/// What the Last update page draws in `layout` for `session`, its words laid out with `painter`'s faces.
#[must_use]
pub fn plan(painter: &Painter, layout: &Layout, session: &Session) -> Plan {
    let panel = layout.panel;
    let shown = session.repos().and_then(|repos| shown(painter, panel.shrink(LAST_PAD), repos));
    Plan { panel, shown }
}

/// The run of `repos` as the page shows it in `inside`; none without a run.
fn shown(painter: &Painter, inside: Rect, repos: &Repos) -> Option<Shown> {
    let job = repos.job.as_ref()?;
    let regular = font(TEXT, FontFamily::Proportional);
    let time = clock(job.elapsed());
    let clock_width = widgets::width(painter, &time, &regular);
    let button = job.running().then(|| widgets::plain_width(painter, SHOW_PROGRESS, LAST_BUTTON_PAD));
    let right = clock_width + button.map_or(0.0, |button| LAST_CLOCK_GAP + button);
    let width = (inside.width() - right - LAST_GAP).max(0.0);
    let line = dialogs::header_line(painter, repos, width)?;
    let header = Header::new(painter, &job.title, &line, width);
    let places = places(inside, (header.height(), header.title_height()), job.items.len(), (clock_width, button));
    Some(Shown { header, clock: time, places })
}

/// What the page keeps between frames for the run it shows: its task list's scroll and the task it followed, and the
/// wheel's turn over the output that does not come to a whole line yet.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Kept {
    /// The run (`Repos::job_stamp`) it is kept for: another run's list starts afresh.
    run: u64,
    /// How far the task list is moved up.
    scroll: f32,
    /// The task the list showed last.
    followed: Option<usize>,
    /// The wheel's turn over the output, in points.
    wheel: f32,
}

/// The name what the page keeps is kept under.
fn kept_id() -> Id {
    Id::unique("last-update-kept")
}

/// What the page keeps for the run `run`: afresh when it kept it for another.
fn kept(ctx: &Context, run: u64) -> Kept {
    ctx.data(|data| data.get_temp::<Kept>(kept_id())).filter(|kept| kept.run == run).unwrap_or(Kept { run, ..Kept::default() })
}

/// How long until the time of `job` is next said otherwise: the rest of its second ([`LAST_CLOCK_STEP`]).
pub(crate) fn next_second(job: &Job) -> Duration {
    LAST_CLOCK_STEP.saturating_sub(Duration::from_nanos(u64::from(job.elapsed().subsec_nanos())))
}

/// The keys [`pick_keys`] reads, with their words in Help (`crate::keys`). `l` is the shell's (`shell::KEYS`), listed
/// under "Everywhere".
pub(crate) const KEYS: [(&str, &str); 1] = [("Up Down", "pick the task above or below")];

/// How many tasks down (up, when negative) this frame's Up and Down move the pick, also while held; taken from the
/// input.
pub(crate) fn pick_keys(ui: &Ui) -> isize {
    let (down, up) = ui.input_mut(|input| {
        (input.count_and_consume_key(Modifiers::NONE, Key::ArrowDown), input.count_and_consume_key(Modifiers::NONE, Key::ArrowUp))
    });
    isize::try_from(down).unwrap_or(isize::MAX).saturating_sub(isize::try_from(up).unwrap_or(isize::MAX))
}

/// Draws the screen in `layout` from `plan` (from [`plan`] this frame) for `session` in `mode`, on `sheet`, the panel's
/// frosted sheet, and gives back what its keys and presses asked, in order: the output's view (when it changed), a
/// task picked (a click, Up or Down), the output scrolled (the wheel), the run shown ("Show progress", `l`, a click on
/// the status bar). Without `keys` (an overlay is open over the screen) it hears no key and takes no press; nor does it
/// take the rest of a double click whose first click closed an overlay, nor a double click's second click. While the
/// run goes on it asks for one frame when its time is next said otherwise, and no other at rest.
pub(crate) fn show(ui: &mut Ui, layout: &Layout, plan: &Plan, session: &Session, sheet: Option<&Sheet>, mode: Mode, keys: bool) -> Vec<Command> {
    let repos = session.repos();
    let run_asked = shell::run_asked(ui, layout.status, repos.is_some_and(|repos| repos.job.is_some()), keys);
    let second = ui.input(|input| {
        input.pointer.button_double_clicked(egui::PointerButton::Primary) || input.pointer.button_triple_clicked(egui::PointerButton::Primary)
    });
    let presses = keys && !overlay::stale_click(ui.ctx()) && !second;
    let palette = theme::palette(mode);
    shell::frosted_panel(ui, plan.panel, sheet);
    let (Some(repos), Some(shown)) = (repos, plan.shown.as_ref()) else {
        let painter = ui.painter().with_clip_rect(plan.panel.intersect(ui.clip_rect()));
        painter.text(plan.panel.center(), Align2::CENTER_CENTER, NOTHING_UPDATED, font(TEXT, FontFamily::Proportional), palette.quiet);
        return run_asked;
    };
    let Some(job) = repos.job.as_ref() else { return run_asked };
    let mut asked = Vec::new();
    let places = shown.places;
    let painter = ui.painter().with_clip_rect(plan.panel.intersect(ui.clip_rect()));
    shown.header.draw(ui, places.header, palette);
    let regular = font(TEXT, FontFamily::Proportional);
    painter.text(pos2(places.clock.right(), places.clock.center().y), Align2::RIGHT_CENTER, &shown.clock, regular, palette.quiet);
    let mut show_run = false;
    if let Some(button) = places.button {
        show_run = widgets::plain(ui, button, SHOW_PROGRESS, palette, Id::unique("last-show-progress")) && presses;
    }

    if keys {
        let delta = pick_keys(ui);
        if delta != 0 {
            asked.push(Command::PickBy(delta));
        }
    }

    // The tasks and the output, with the dialog's own parts; what they keep is the page's, by run.
    let stamp = repos.job_stamp();
    let mut kept = kept(ui.ctx(), stamp);
    let clicked = |_: &Ui, response: &egui::Response| response.clicked() && presses;
    let picked = dialogs::tasks(ui, places.tasks, (job, stamp), palette, (&mut kept.scroll, &mut kept.followed), (LAST_LIST, &clicked));
    let (view, scrolled) = dialogs::output(ui, places.output, job, palette, &mut kept.wheel);
    if ui.ctx().data(|data| data.get_temp::<Kept>(kept_id())) != Some(kept) {
        ui.ctx().data_mut(|data| data.insert_temp(kept_id(), kept));
    }
    // The core is told how many lines the output shows first, so a scroll stops at the first line; the frame after shows
    // the output as the core then holds it, so it is asked for (no input brings it). Never while a dialog is open: it
    // holds its own view and the page's commands are dropped, so the frame would be asked for again every frame (the
    // drawing's own clamp keeps the page's box full there). Once the core has closed the dialog it is asked for, also
    // in the frame where the closing overlay still takes the keys.
    if view != job.view {
        asked.insert(0, Command::OutputView(view));
        if dialogs::which(repos).is_none() {
            ui.ctx().request_repaint();
        }
    }
    if let Some(index) = picked {
        asked.push(Command::PickTask(index));
    }
    if scrolled != 0 && keys {
        asked.push(Command::ScrollOutput(scrolled));
    }
    if show_run {
        asked.push(Command::ShowRun);
    }
    asked.extend(run_asked);
    if job.running() {
        ui.ctx().request_repaint_after(next_second(job));
    }
    asked
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn without_the_keys_the_page_hears_no_key_and_takes_no_wheel() {
        // The page itself, not the window that drops its commands under a dialog: with the keys (no overlay) Down picks
        // and the wheel over the output scrolls it; without them (an overlay over the page) neither.
        let mut repos = crate::demo::repos();
        crate::demo::show(&mut repos, crate::demo::PROGRESS_HIDDEN).unwrap();
        let session = Session::demo(repos);
        let window = Rect::from_min_size(pos2(0.0, 0.0), vec2(theme::WINDOW[0], theme::WINDOW[1]));
        let layout = shell::layout(window.size(), true, false);
        let ctx = crate::widgets::tests::context();
        let mut time = 1.0;
        // What the page asks in a frame of `events`, and where its output box is.
        let mut frame = |keys: bool, events: Vec<egui::Event>| {
            time += 0.05;
            let input = egui::RawInput { screen_rect: Some(window), events, time: Some(time), ..Default::default() };
            let (mut asked, mut output) = (Vec::new(), None);
            ctx.run_ui(input, |ui| {
                let plan = plan(ui.painter(), &layout, &session);
                output = plan.places().map(|places| places.output);
                asked = show(ui, &layout, &plan, &session, None, Mode::Light, keys);
            })
            .drop_without_applying_deltas();
            (asked, output)
        };
        let down = |pressed| egui::Event::Key { key: Key::ArrowDown, physical_key: None, pressed, repeat: false, modifiers: Modifiers::NONE };
        let wheel = egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: vec2(0.0, 400.0),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Wheel,
            modifiers: Modifiers::NONE,
        };
        let over = frame(true, Vec::new()).1.expect("no output box").center();
        for keys in [true, false] {
            let (said, _) = frame(keys, vec![egui::Event::PointerMoved(over), down(true), down(false)]);
            assert_eq!(said.contains(&Command::PickBy(1)), keys, "keys {keys}: {said:?}");
            // The wheel's turn comes over a few frames.
            let mut said = frame(keys, vec![wheel.clone()]).0;
            for _ in 0..10 {
                said.extend(frame(keys, Vec::new()).0);
            }
            assert_eq!(said.iter().any(|command| matches!(command, Command::ScrollOutput(_))), keys, "keys {keys}: {said:?}");
        }
    }

    #[test]
    fn the_page_places_its_header_its_tasks_and_its_output_down_the_panel() {
        let inside = Rect::from_min_size(pos2(304.0, 84.0), vec2(1100.0, 752.0));
        // The drawing's run: two tasks, the header two lines tall, running.
        let drawn = places(inside, (44.0, 20.0), 2, (24.0, Some(120.0)));
        let button = drawn.button.expect("no Show progress while it runs");
        assert_eq!(button.right(), inside.right());
        assert!((button.center().y - (inside.top() + 10.0)).abs() < 1e-3 && (button.height() - LAST_BUTTON_HEIGHT).abs() < 1e-3);
        assert_eq!(drawn.clock.right(), button.left() - LAST_CLOCK_GAP);
        assert!((drawn.clock.width() - 24.0).abs() < 1e-3);
        assert_eq!(drawn.header.right(), drawn.clock.left() - LAST_GAP);
        assert_eq!(drawn.header.min, inside.min);
        // The tasks under the header, as many rows as there are; the output to the bottom.
        assert_eq!(drawn.tasks.top(), drawn.header.bottom() + LAST_GAP);
        assert!((drawn.tasks.height() - 2.0 * TASK_HEIGHT).abs() < 1e-3);
        assert_eq!(drawn.output.top(), drawn.tasks.bottom() + LAST_GAP);
        assert_eq!(drawn.output.bottom(), inside.bottom());
        assert_eq!((drawn.tasks.width(), drawn.output.width()), (inside.width(), inside.width()));
        // Fifty tasks: the dialog's six rows, then they scroll.
        assert!((places(inside, (44.0, 20.0), 50, (24.0, None)).tasks.height() - 6.0 * TASK_HEIGHT).abs() < 1e-3);
        // Ended: no button, the time at the right end.
        let ended = places(inside, (44.0, 20.0), 2, (24.0, None));
        assert_eq!((ended.button, ended.clock.right()), (None, inside.right()));
        // A short panel: the tasks give way to the output's seven lines, keeping one row; nothing leaves the panel.
        let short = Rect::from_min_size(inside.min, vec2(600.0, 420.0));
        let squeezed = places(short, (44.0, 20.0), 50, (24.0, Some(120.0)));
        assert!(squeezed.tasks.height() >= TASK_HEIGHT - 1e-3, "{squeezed:?}");
        assert!(
            squeezed.output.height() >= dialogs::output_height(OUTPUT_ROWS) - 1e-3 || squeezed.tasks.height() <= TASK_HEIGHT + 1e-3,
            "{squeezed:?}"
        );
        for part in [squeezed.header, squeezed.tasks, squeezed.output] {
            assert!(short.expand(1e-3).contains_rect(part), "{part:?} leaves {short:?}");
        }
        let tiny = places(Rect::from_min_size(inside.min, vec2(300.0, 60.0)), (44.0, 20.0), 3, (24.0, None));
        assert!(tiny.tasks.height() >= 0.0 && tiny.output.height() >= 0.0, "{tiny:?}");
        // A run of no tasks: no task box, the output one gap under the header.
        let none = places(inside, (44.0, 20.0), 0, (24.0, None));
        assert_eq!(none.tasks.height(), 0.0);
        assert_eq!(none.output.top(), none.header.bottom() + LAST_GAP);
    }
}
