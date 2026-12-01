//! The progress dialog ([`super::Which::Progress`]): the run the core keeps (`Repos::job`), with its title, its
//! summary, its tasks with their bars, the picked task's output, and its buttons. Esc hides it while the run goes
//! on and closes it once it has ended; a click on the scrim does nothing while the run goes on and closes it once
//! it has ended. The core closes a run that went well by itself, a moment after its end.
//!
//! While the run is a fetch of forks whose task has said how many there are (`Repos::fork_progress`), the dialog is
//! [`FETCH_WIDTH`] wide and counts them above its output, as drawn: "24 of 38 forks, 8 at a time", one bar, and
//! under it, while the fetch pauses, a pause icon with the core's sentence. The line under its title says where they
//! go (`Repos::fork_job_into`), its folder cut from the left when it would take more than [`INTO_LINES`] lines. A
//! fetch of one repository's forks shows no task list (the count stands in its place); a run of several keeps it,
//! above the count of the one fetched now. Between two repositories of a run and once the run has ended, the core
//! gives the last count, without a pause, whether or not the dialog was shown meanwhile; the next run starts afresh.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Arc;

use devassist_core::repos::forklines::ForkProgress;
use devassist_core::repos::state::{Repos, with_queued};
use devassist_core::task::job::{Item, ItemState, Job};
use egui::{Color32, Context, CornerRadius, FontFamily, Galley, Id, Key, Modifiers, Painter, Pos2, Rect, Sense, Stroke, Ui, pos2, vec2};

use super::{Dialogs, Header, Parts, Plan, inset, main_id, rows};
use crate::assets::{self, Icon};
use crate::motion::{self, Ease};
use crate::overlay::{self, Kind};
use crate::theme::{
    ARRIVE_SLIDE, BUTTON_HEIGHT, COUNT_GAP, COUNT_PAD, DIALOG_GAP, DIALOG_PAD, FETCH_WIDTH, HAIRLINE, HEADER_GAP, ICON, INSET_RADIUS, INTO_LINES,
    LINE_OPACITY, MOTION_GLIDE, OUTPUT_GAP, OUTPUT_LINE, OUTPUT_PAD, OUTPUT_ROWS, OUTPUT_TEXT, PAUSE_ICON_GAP, PROGRESS_HEIGHT, PROGRESS_LEAST,
    PROGRESS_TRACK_OPACITY, PROGRESS_WIDTH, Palette, TASK_BAR, TASK_HEIGHT, TASK_NAME, TASK_PAD, TASK_ROWS, TEXT,
};
use crate::widgets::{self, draw_icon, font};

/// The start of the line under a fetch's title, before the folder.
const INTO: &str = "Into ";
/// The rest of that line, after the folder.
const INTO_REST: &str = ". What the checkout has already is taken from disk, so only what the forks added is downloaded.";

/// The line under the title of a fetch of forks into `folder`, with `queued` tasks waiting after it.
fn into_words(folder: &str, queued: usize) -> String {
    with_queued(&format!("{INTO}{folder}{INTO_REST}"), queued)
}

/// The count of a fetch of forks: "24 of 38 forks, 8 at a time".
fn counted(progress: &ForkProgress) -> String {
    format!("{} of {} forks, {} at a time", progress.done, progress.total, progress.at_a_time)
}

/// What the progress dialog shows of a fetch of forks: how far it is, and the collection the forks go into.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Fetch {
    /// How far it is, in the core's numbers and words.
    progress: ForkProgress,
    /// The collection, once the core knows it.
    into: Option<PathBuf>,
}

/// The fetch of forks the dialog of `repos`'s run shows, as the core says it now.
fn fetch_shown(repos: &Repos) -> Option<Fetch> {
    repos.fork_progress().map(|progress| Fetch { progress, into: repos.fork_job_into() })
}

/// The face of the count's words and its pause's.
fn count_face() -> egui::FontId {
    font(TEXT, assets::medium_family())
}

/// The count's words laid out with `painter`'s faces in `width`.
fn count_galley(painter: &Painter, progress: &ForkProgress, width: f32) -> Arc<Galley> {
    painter.layout(counted(progress), count_face(), Color32::PLACEHOLDER, width)
}

/// The pause's words laid out with `painter`'s faces beside its icon, in a count `width` wide inside.
fn pause_galley(painter: &Painter, words: &str, width: f32) -> Arc<Galley> {
    painter.layout(words.to_owned(), count_face(), Color32::PLACEHOLDER, width - ICON - PAUSE_ICON_GAP)
}

/// How tall the count of `progress` is in a dialog whose inside is `width` wide, laid out with `painter`'s faces: its
/// words, its bar and, while the fetch pauses, the pause's line, with the room around them.
fn count_height(painter: &Painter, progress: &ForkProgress, width: f32) -> f32 {
    let inner = width - 2.0 * COUNT_PAD;
    let words = count_galley(painter, progress, inner).size().y;
    let pause = progress.pause.as_deref().map_or(0.0, |pause| COUNT_GAP + pause_galley(painter, pause, inner).size().y.max(ICON));
    2.0 * COUNT_PAD + words + COUNT_GAP + PROGRESS_HEIGHT + pause
}

/// The line under the title of a fetch into `folder` with `queued` tasks waiting after it, laid out with `painter`'s
/// faces in `width`: whole when it takes [`INTO_LINES`] lines at most, else with as much of the folder's end as keeps
/// it to them ([`widgets::path_tail_in`]).
fn into_line(painter: &Painter, folder: &str, width: f32, queued: usize) -> String {
    let face = font(TEXT, FontFamily::Proportional);
    let fits = |words: &str| painter.layout(words.to_owned(), face.clone(), Color32::PLACEHOLDER, width).rows.len() <= INTO_LINES;
    let whole = into_words(folder, queued);
    if fits(&whole) {
        return whole;
    }
    // The most room the folder may take, found by halving: a folder given more room takes more lines.
    let cut = |room: f32| into_words(&widgets::path_tail_in(painter, folder, &face, room), queued);
    let (mut low, mut high) = (0.0, widgets::width(painter, folder, &face));
    for _ in 0..INTO_STEPS {
        let mid = f32::midpoint(low, high);
        if fits(&cut(mid)) { low = mid } else { high = mid }
    }
    // With no room for any of the folder, the line names it in words; the hover still has the whole path.
    let tail = widgets::path_tail_in(painter, folder, &face, low);
    if tail.trim_start_matches('…').is_empty() { into_words(THE_FORKS_FOLDER, queued) } else { into_words(&tail, queued) }
}

/// The folder in the line under a fetch's title when there is no room for any of its path.
const THE_FORKS_FOLDER: &str = "the forks folder";

/// How many times [`into_line`] halves the room it looks in: to well under a character of a folder of a few
/// thousand points.
const INTO_STEPS: usize = 14;

/// The progress dialog's button that stops the run. The drawing says "Cancel the update"; one dialog serves every
/// kind of run, so it says what the button does to any of them.
const CANCEL: &str = "Cancel";
/// The same button once it was pressed and the run is stopping.
const CANCELLING: &str = "Cancelling…";
/// The progress dialog's main button while the run goes on: the dialog goes, the run goes on.
const HIDE: &str = "Hide";
/// The progress dialog's main button once the run has ended.
const CLOSE: &str = "Close";
/// The same button once the run has failed with tasks waiting: the core holds them while a failure is on screen, and
/// closing the dialog lets the next start (the terminal app's "enter closes and starts the next task").
const CLOSE_AND_START_NEXT: &str = "Close and start the next";

/// The id of the progress dialog's button that stops the run.
fn cancel_id() -> Id {
    Id::unique("dialog-cancel")
}

/// The parts of the progress dialog.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Places {
    /// The whole pane.
    pub(super) pane: Rect,
    /// The title and the quiet line.
    pub(super) header: Rect,
    /// The box of the tasks.
    pub(super) tasks: Rect,
    /// The count of a fetch of forks, while the run is one.
    pub(super) count: Option<Rect>,
    /// The box of the output.
    pub(super) output: Rect,
    /// The row of the buttons.
    pub(super) buttons: Rect,
}

/// The height of an output box that shows `lines` lines.
pub(crate) fn output_height(lines: usize) -> f32 {
    2.0 * OUTPUT_PAD + rows(lines) * OUTPUT_LINE + rows(lines.saturating_sub(1)) * OUTPUT_GAP
}

/// How many whole lines an output box `height` points tall shows.
#[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a whole, positive count of a few lines")]
fn output_rows(height: f32) -> usize {
    ((height - 2.0 * OUTPUT_PAD + OUTPUT_GAP) / (OUTPUT_LINE + OUTPUT_GAP)).floor().max(0.0) as usize
}

/// Where the progress dialog's parts are in `window`, with a header `header` points tall and `tasks` tasks: the
/// header at the top, the buttons at the bottom, between them the tasks (up to [`TASK_ROWS`] rows; more scroll)
/// and the output ([`OUTPUT_ROWS`] lines). In a window too short for all of it, the tasks keep one row and the
/// output gives up lines first, then the tasks; the buttons stay inside the pane.
#[cfg(test)]
fn progress_places(window: Rect, header: f32, tasks: usize) -> Places {
    places_with(window, header, Some(tasks), None)
}

/// [`progress_places`] with `tasks` rows of tasks (`None`: no task list) and, for a fetch of forks, a count `count`
/// points tall between the tasks and the output, the dialog [`FETCH_WIDTH`] wide. The count keeps its whole height
/// while there is room; the output gives up lines first, then the tasks; the buttons stay inside the pane. Without a
/// count it is the progress dialog as it always was.
fn places_with(window: Rect, header: f32, tasks: Option<usize>, count: Option<f32>) -> Places {
    let tasks_want = TASK_HEIGHT * rows(tasks.unwrap_or(0).min(TASK_ROWS));
    let output_want = output_height(OUTPUT_ROWS);
    let count_want = count.unwrap_or(0.0);
    // The boxes between the header and the buttons, each with the gap above it, and the gap above the buttons.
    let boxes = 1 + usize::from(tasks.is_some()) + usize::from(count.is_some());
    let width = if count.is_some() { FETCH_WIDTH } else { PROGRESS_WIDTH };
    let height = 2.0 * DIALOG_PAD + header + rows(boxes + 1) * DIALOG_GAP + tasks_want + count_want + output_want + BUTTON_HEIGHT;
    let pane = overlay::dialog_rect(window, vec2(width, height));
    let inside = pane.shrink(DIALOG_PAD);
    let buttons = Rect::from_min_max(pos2(inside.left(), (inside.bottom() - BUTTON_HEIGHT).max(inside.top())), inside.max);
    let header = Rect::from_min_size(inside.min, vec2(inside.width(), header.min(inside.height())));
    let top = header.bottom() + DIALOG_GAP;
    let room = (buttons.top() - DIALOG_GAP - top - rows(boxes - 1) * DIALOG_GAP).max(0.0);
    let count_height = count_want.min(room);
    let left = room - count_height;
    let tasks_height = if tasks.is_some() { tasks_want.min((left - output_want).max(TASK_HEIGHT.min(tasks_want))).min(left) } else { 0.0 };
    let output_height = (left - tasks_height).clamp(0.0, output_want);
    let tasks_rect = Rect::from_min_size(pos2(inside.left(), top), vec2(inside.width(), tasks_height));
    let mut next = if tasks.is_some() { tasks_rect.bottom() + DIALOG_GAP } else { top };
    let count = count.map(|_| {
        let rect = Rect::from_min_size(pos2(inside.left(), next), vec2(inside.width(), count_height));
        next = rect.bottom() + DIALOG_GAP;
        rect
    });
    let output = Rect::from_min_size(pos2(inside.left(), next), vec2(inside.width(), output_height));
    Places { pane, header, tasks: tasks_rect, count, output, buttons }
}

/// The line under the title of `repos`'s run, laid out with `painter`'s faces in `width`: for a fetch of forks that
/// knows where they go, where they go ([`into_line`]); else the run's summary in the core's words (`Job::summary`).
/// With tasks waiting after the run it ends "· 3 queued", as the terminal app heads its progress dialog (the core's
/// `with_queued`, counting the core's `waiting_count`). `None` without a run. The progress dialog and the Last update
/// page say the same.
pub(crate) fn header_line(painter: &Painter, repos: &Repos, width: f32) -> Option<String> {
    let job = repos.job.as_ref()?;
    let queued = repos.waiting_count();
    Some(match fetch_shown(repos).as_ref().and_then(|fetch| fetch.into.as_ref()) {
        Some(folder) => into_line(painter, &folder.display().to_string(), width, queued),
        None => with_queued(&job.summary().to_string(), queued),
    })
}

/// Where the progress dialog of `repos`'s run stands in `window`, its header laid out with `painter`'s faces. `None`
/// without a run.
pub(super) fn plan(painter: &Painter, window: Rect, repos: &Repos) -> Option<Plan> {
    let job = repos.job.as_ref()?;
    let fetch = fetch_shown(repos);
    let width = if fetch.is_some() { FETCH_WIDTH } else { PROGRESS_WIDTH } - 2.0 * DIALOG_PAD;
    let line = header_line(painter, repos, width)?;
    let header = Header::new(painter, &job.title, &line, width);
    // A fetch of one repository's forks shows its count in the task list's place.
    let tasks = (fetch.is_none() || job.items.len() > 1).then_some(job.items.len());
    let count = fetch.as_ref().map(|fetch| count_height(painter, &fetch.progress, width));
    let places = places_with(window, header.height(), tasks, count);
    Some(Plan::dialog(header, Parts::Progress(places)))
}

/// What a button of the progress dialog does when pressed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Press {
    /// Stops the run.
    Cancel,
    /// Hides the dialog; the run goes on.
    Hide,
    /// Closes the dialog of a run that has ended.
    Close,
}

/// A button of the progress dialog: its words, its kind, and what it does; `None` when it cannot be pressed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Button {
    /// Its words.
    words: &'static str,
    /// Its kind.
    kind: Kind,
    /// What a press does; `None` while it cannot be pressed.
    press: Option<Press>,
}

impl Button {
    /// Its id, for the keyboard's focus: the main button's for the main one.
    fn id(self) -> Id {
        if self.kind == Kind::Main { main_id() } else { cancel_id() }
    }
}

/// The progress dialog's buttons for `job` with `waiting` tasks after it, from the left: while it runs, Cancel (it
/// reads "Cancelling…" and cannot be pressed once pressed) and Hide, the main one; once it has ended, Close, the main
/// one, which reads "Close and start the next" when the run failed (or was cancelled) and tasks wait.
fn progress_buttons(job: &Job, waiting: usize) -> Vec<Button> {
    if !job.running() {
        let failed = matches!(job.result, Some(Err(_)));
        let words = if failed && waiting > 0 { CLOSE_AND_START_NEXT } else { CLOSE };
        return vec![Button { words, kind: Kind::Main, press: Some(Press::Close) }];
    }
    let cancel = if job.cancelling {
        Button { words: CANCELLING, kind: Kind::Plain, press: None }
    } else {
        Button { words: CANCEL, kind: Kind::Plain, press: Some(Press::Cancel) }
    };
    vec![cancel, Button { words: HIDE, kind: Kind::Main, press: Some(Press::Hide) }]
}

/// The words of the progress dialog's buttons for `repos`'s run, from the left.
#[cfg(test)]
pub(super) fn button_words(repos: &Repos) -> Vec<&'static str> {
    repos.job.as_ref().map_or_else(Vec::new, |job| progress_buttons(job, repos.waiting_count()).into_iter().map(|button| button.words).collect())
}

/// The lines of `output` a box of `rows` lines shows, `scroll` lines back from the newest: the newest at the
/// bottom.
fn visible_lines(output: &VecDeque<String>, scroll: usize, rows: usize) -> Vec<&str> {
    let end = output.len().saturating_sub(scroll);
    let start = end.saturating_sub(rows);
    output.iter().skip(start).take(end - start).map(String::as_str).collect()
}

/// The scroll of a list of rows [`TASK_HEIGHT`] tall in `room` points that shows the whole row `index`, moving
/// `scroll` as little as it takes.
fn follow(index: usize, scroll: f32, room: f32) -> f32 {
    let top = rows(index) * TASK_HEIGHT;
    let bottom = top + TASK_HEIGHT;
    if top < scroll {
        top
    } else if bottom > scroll + room {
        (bottom - room).max(0.0)
    } else {
        scroll
    }
}

/// What a person did in the progress dialog in one frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Done {
    /// The task clicked.
    picked: Option<usize>,
    /// Lines the output was scrolled back (negative: forward).
    scrolled: isize,
    /// The button pressed.
    pressed: Option<Press>,
    /// Lines of output the box shows.
    view: usize,
}

/// The progress dialog at `places`, with `header`, for `repos`'s run, on the overlay in `ui`; `scrim` is whether
/// the scrim was clicked in this frame.
pub(super) fn show(ui: &mut Ui, header: &Header, places: Places, repos: &mut Repos, palette: Palette, dialogs: &mut Dialogs, scrim: bool) {
    let fetch = fetch_shown(repos);
    let Some(job) = repos.job.as_ref() else { return };
    let running = job.running();
    let buttons = progress_buttons(job, repos.waiting_count());
    let ids: Vec<Id> = buttons.iter().filter(|button| button.press.is_some()).map(|button| button.id()).collect();
    overlay::walk(ui, &ids);
    header.draw(ui, places.header, palette);
    let mut done = Done::default();
    if let Some(fetch) = &fetch {
        if let Some(folder) = &fetch.into {
            whole_folder_on_hover(ui, header, places.header, &folder.display().to_string());
        }
        if let Some(rect) = places.count {
            count(ui, rect, &fetch.progress, (repos.job_stamp(), running), palette);
        }
    }
    // A fetch of one repository's forks has no task list: its count stands there.
    if places.count.is_none() || job.items.len() > 1 {
        let kept = (&mut dialogs.tasks_scroll, &mut dialogs.shown);
        done.picked = tasks(ui, places.tasks, (job, repos.job_stamp()), palette, kept, (DIALOG_LIST, &overlay::fresh_click));
    }
    (done.view, done.scrolled) = output(ui, places.output, job, palette, &mut dialogs.wheel);
    let widths: Vec<f32> = buttons.iter().map(|button| widgets::button_width(ui, button.words)).collect();
    for (place, button) in overlay::buttons(places.buttons, &widths).into_iter().zip(&buttons) {
        match button.press {
            Some(press) => {
                if widgets::button(ui, place, button.words, button.kind, palette, button.id()) {
                    done.pressed = Some(press);
                }
            }
            None => widgets::button_off(ui, place, button.words, palette),
        }
    }
    let escape = ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape));
    // Esc hides a run that goes on and closes one that has ended; a click on the scrim only closes one that ended.
    if done.pressed.is_none() && (escape || (scrim && !running)) {
        done.pressed = Some(if running { Press::Hide } else { Press::Close });
    }
    act(repos, done);
}

/// Does in `repos` what a person did in the progress dialog.
fn act(repos: &mut Repos, done: Done) {
    repos.set_job_view(done.view);
    if let Some(index) = done.picked {
        repos.pick_job_at(index);
    }
    if done.scrolled != 0 {
        repos.scroll_job(done.scrolled);
    }
    match done.pressed {
        Some(Press::Cancel) => repos.cancel_work(),
        // The terminal app closes a run's dialog, ended or not, the same way.
        Some(Press::Hide | Press::Close) => repos.hide_job(),
        None => {}
    }
}

/// The names a list of task rows ([`tasks`]) keeps its presses, its rows' tints and its bars under: one set for each
/// list, so two lists drawn in one frame (the dialog over the Last update page) keep theirs apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ListIds {
    /// A row's press, with its place.
    pub(crate) row: &'static str,
    /// A row's tint, with the run and its place.
    pub(crate) chosen: &'static str,
    /// A row's bar, with its place ([`task_row`]).
    pub(crate) bar: &'static str,
}

/// The names of the progress dialog's task list: those it always had.
pub(crate) const DIALOG_LIST: ListIds = ListIds { row: "dialog-task", chosen: "dialog-task-chosen", bar: DIALOG_TASK_BAR };

/// Whether a press on a row of a task list acts: on an overlay, a fresh click ([`overlay::fresh_click`]).
pub(crate) type Clicked<'a> = &'a dyn Fn(&Ui, &egui::Response) -> bool;

/// Draws the tasks of `job`, the core's run `run`, in the box at `rect`: one row each, the shown one on the selection's
/// fill, scrolled by the wheel. What the list keeps between frames is `scroll` (how far it is moved up) and `followed`
/// (the task it showed last, so it follows a run that moves on); its names are `ids`, and a press on a row acts when
/// `clicked` says so. Says which one was clicked. The progress dialog and the Last update page draw their tasks with it.
pub(crate) fn tasks(
    ui: &Ui,
    rect: Rect,
    (job, run): (&Job, u64),
    palette: Palette,
    (scroll, followed): (&mut f32, &mut Option<usize>),
    (ids, clicked): (ListIds, Clicked<'_>),
) -> Option<usize> {
    let inset = inset(ui, rect, palette);
    let most = (TASK_HEIGHT * rows(job.items.len()) - rect.height()).max(0.0);
    let shown = job.shown();
    if *followed != Some(shown) {
        *followed = Some(shown);
        *scroll = follow(shown, *scroll, rect.height());
    }
    *scroll = (*scroll - inset.wheel).clamp(0.0, most);
    let last = job.items.len().saturating_sub(1);
    let mut picked = None;
    for (index, item) in job.items.iter().enumerate() {
        let row = Rect::from_min_size(pos2(rect.left(), rect.top() + rows(index) * TASK_HEIGHT - *scroll), vec2(rect.width(), TASK_HEIGHT));
        let visible = row.intersect(rect);
        if !visible.is_positive() {
            continue;
        }
        if clicked(ui, &ui.interact(visible, Id::unique((ids.row, index)), Sense::CLICK)) {
            picked = Some(index);
        }
        // A task keeps its place in its run: the run (`run`, the core's stamp) and its index name its tint, so a new
        // run does not take on the last one's.
        let chosen = widgets::tint(ui.ctx(), Id::unique((ids.chosen, run, index)), index == shown, Color32::TRANSPARENT, palette.selection);
        if chosen != Color32::TRANSPARENT {
            inset.painter.rect_filled(visible, row_corners(visible, rect), chosen);
        }
        if index != last {
            let y = row.bottom() - HAIRLINE / 2.0;
            inset.painter.hline(row.x_range(), y, Stroke::new(HAIRLINE, palette.on_glass.gamma_multiply(LINE_OPACITY)));
        }
        task_row(ui, &inset.painter, dialog_columns(row), (item, run, index), ids.bar, (palette, index == shown));
    }
    picked
}

/// The name the dialog's task bars keep their fills under ([`task_row`]).
const DIALOG_TASK_BAR: &str = "dialog-task-bar";

/// The corners of a row's fill `visible` in the box at `rect`: round where it meets the box's round corners.
fn row_corners(visible: Rect, rect: Rect) -> CornerRadius {
    let round = CornerRadius::from(INSET_RADIUS);
    let top = visible.top() <= rect.top() + HAIRLINE / 2.0;
    let bottom = visible.bottom() >= rect.bottom() - HAIRLINE / 2.0;
    CornerRadius {
        nw: if top { round.nw } else { 0 },
        ne: if top { round.ne } else { 0 },
        sw: if bottom { round.sw } else { 0 },
        se: if bottom { round.se } else { 0 },
    }
}

/// A column of a task's row: where it starts and how wide it is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Column {
    /// Where it starts.
    pub(crate) left: f32,
    /// How wide it is: its words are cut with an ellipsis past it.
    pub(crate) width: f32,
}

/// Where the parts of a task's row lie: the height its line is centred on, its name's column, its bar's (none: no
/// bar) and its state's.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct TaskColumns {
    /// The height the row's words and bar are centred on.
    pub(crate) y: f32,
    /// The name.
    pub(crate) name: Column,
    /// The bar, when the row has room for one.
    pub(crate) bar: Option<Column>,
    /// The state, in the core's words.
    pub(crate) state: Column,
}

/// The progress dialog's columns of a task's row at `row`: the name [`TASK_NAME`] wide after [`TASK_PAD`], the bar
/// [`TASK_BAR`] wide, the state to the row's end less [`TASK_PAD`].
pub(crate) fn dialog_columns(row: Rect) -> TaskColumns {
    let left = row.left() + TASK_PAD;
    let bar_left = left + TASK_NAME + TASK_PAD;
    let state_left = bar_left + TASK_BAR + TASK_PAD;
    TaskColumns {
        y: row.center().y,
        name: Column { left, width: TASK_NAME },
        bar: Some(Column { left: bar_left, width: TASK_BAR }),
        state: Column { left: state_left, width: row.right() - TASK_PAD - state_left },
    }
}

/// Draws one task's row in the columns `columns` with `painter`: its name, its bar (easing to its fill while it runs,
/// named by `bars` (one name for each list that draws task rows), the run `run` and its place `index`; a waiting task's
/// is its track with nothing on it, not even the least fill a bar at nothing has) and its state in the core's words. On a `chosen` row
/// (on the selection's fill) a finished task's bar takes [`Palette::progress_selected`] and a failure's words
/// [`Palette::danger_selected`]. The progress dialog's and the Last update page's task lists draw their rows with it in
/// the dialog's columns ([`dialog_columns`]), and the Queue page the items of the run in its run row's: one look for all.
pub(crate) fn task_row(
    ui: &Ui,
    painter: &Painter,
    columns: TaskColumns,
    (item, run, index): (&Item, u64, usize),
    bars: &str,
    (palette, chosen): (Palette, bool),
) {
    let y = columns.y;
    let medium = font(TEXT, assets::medium_family());
    let regular = font(TEXT, FontFamily::Proportional);
    let name = widgets::ellipsis(&item.name, &medium, columns.name.width, ui);
    painter.text(pos2(columns.name.left, y), egui::Align2::LEFT_CENTER, name, medium.clone(), palette.on_glass);
    let finished = matches!(item.state, ItemState::Done | ItemState::Failed);
    if let Some(bar) = columns.bar {
        // A task that waits has its track and nothing on it: not even the least fill a bar at nothing has.
        let share = if item.state == ItemState::Waiting { None } else { item.bar_fill() };
        let fill = eased(ui.ctx(), (Id::unique((bars, index)), run), share, item.state == ItemState::Running);
        let bar_palette = if chosen && finished { Palette { progress: palette.progress_selected, ..palette } } else { palette };
        draw_bar(painter, pos2(bar.left, y - PROGRESS_HEIGHT / 2.0), bar.width, fill, bar_palette);
    }
    let colour = match item.state {
        ItemState::Waiting => palette.quiet,
        ItemState::Failed if chosen => palette.danger_selected,
        ItemState::Failed => palette.danger,
        ItemState::Running | ItemState::Done => palette.on_glass,
    };
    // The running task's state is in the medium face, as the design sets it; the others in the regular one.
    let words = if item.state == ItemState::Running { medium } else { regular };
    let state = widgets::ellipsis(&item.short_state(), &words, columns.state.width, ui);
    painter.text(pos2(columns.state.left, y), egui::Align2::LEFT_CENTER, state, words, colour);
}

/// What a bar of the dialog kept of its fill between frames ([`eased`]).
#[derive(Clone, Copy, Debug, PartialEq)]
struct Rise {
    /// The run it is the bar of.
    run: u64,
    /// The fill it was going to.
    target: f32,
    /// How many times its fill fell back: each fall starts a movement of its own, so it drops at once.
    falls: u64,
}

/// The fill `share` of a bar named `id` as drawn: while `going` (its task or run goes on), a fill that grows eases
/// to it over [`MOTION_GLIDE`] (eased out) from where it was; a fill that falls back (the steps start over) is there
/// at once, so the bar never runs backwards. Once it has ended (not `going`), with motion off, on first sight and at
/// rest it is `share` exactly: a bar is full in the frame its run ends. `None` (not known) stays `None`. `id` names
/// the bar by its place in the dialog (one kept fill each), `run` the run it is a bar of (`Repos::job_stamp`): a new
/// run starts afresh.
pub(crate) fn eased(ctx: &Context, (id, run): (Id, u64), share: Option<f64>, going: bool) -> Option<f64> {
    let share = share?;
    if !going {
        return Some(share);
    }
    #[expect(clippy::cast_possible_truncation, reason = "a share between 0 and 1, which f32 holds")]
    let target = share.clamp(0.0, 1.0) as f32;
    let kept = ctx.data(|data| data.get_temp::<Rise>(id));
    let falls = match kept {
        Some(kept) if kept.run == run => {
            if target < kept.target {
                kept.falls.wrapping_add(1)
            } else {
                kept.falls
            }
        }
        _ => 0,
    };
    let now = Rise { run, target, falls };
    if kept != Some(now) {
        ctx.data_mut(|data| data.insert_temp(id, now));
    }
    let drawn = motion::value(ctx, id.with((run, falls)), target, MOTION_GLIDE, Ease::Out);
    Some(if drawn.to_bits() == target.to_bits() { share } else { f64::from(drawn) })
}

/// Draws one of the dialog's bars from `at`, `width` long: its track and, when it is known, `share` of it filled, at
/// least [`PROGRESS_LEAST`].
pub(crate) fn draw_bar(painter: &Painter, at: Pos2, width: f32, share: Option<f64>, palette: Palette) {
    painter.rect_filled(
        Rect::from_min_size(at, vec2(width, PROGRESS_HEIGHT)),
        PROGRESS_HEIGHT / 2.0,
        palette.on_glass.gamma_multiply(PROGRESS_TRACK_OPACITY),
    );
    if let Some(share) = share {
        #[expect(clippy::cast_possible_truncation, reason = "a share between 0 and 1 of the bar's width")]
        let filled = (f64::from(width) * share.clamp(0.0, 1.0)).round() as f32;
        let filled = filled.clamp(PROGRESS_LEAST, width);
        painter.rect_filled(Rect::from_min_size(at, vec2(filled, PROGRESS_HEIGHT)), PROGRESS_HEIGHT / 2.0, palette.progress);
    }
}

/// Draws the count of a fetch of forks in the box at `rect`: its words, its bar filled as far as the forks are, and,
/// while the fetch pauses, the pause icon and the core's sentence, wrapped when it does not fit.
/// The bar eases while the run `run` goes on (`going`, [`eased`]).
fn count(ui: &Ui, rect: Rect, progress: &ForkProgress, (run, going): (u64, bool), palette: Palette) {
    let inset = inset(ui, rect, palette);
    let inner = rect.shrink(COUNT_PAD);
    let words = count_galley(&inset.painter, progress, inner.width());
    let bar = pos2(inner.left(), inner.top() + words.size().y + COUNT_GAP);
    inset.painter.galley(inner.min, words, palette.on_glass);
    let share = if progress.total == 0 { 0.0 } else { f64::from(progress.done) / f64::from(progress.total) };
    let share = eased(ui.ctx(), (Id::unique("dialog-count-bar"), run), Some(share), going);
    draw_bar(&inset.painter, bar, inner.width(), share, palette);
    // The pause's line that comes while the dialog shows drops into place from above as the dialog grows by it at once;
    // one there as the dialog opens comes with it.
    let ctx = ui.ctx().clone();
    let arrival = match widgets::came(&ctx, pause_arrival(), progress.pause.is_some()) {
        Some((since, false)) => widgets::arrive(&ctx, pause_arrival().with(since), vec2(0.0, -ARRIVE_SLIDE)),
        _ => widgets::Arrival::WHOLE,
    };
    if let Some(pause) = &progress.pause {
        widgets::arriving(&ctx, ui.layer_id(), arrival, &[], || {
            let top = bar.y + PROGRESS_HEIGHT + COUNT_GAP;
            let said = pause_galley(&inset.painter, pause, inner.width());
            let line = said.size().y.max(ICON);
            draw_icon(&inset.painter, pos2(inner.left() + ICON / 2.0, top + line / 2.0), Icon::Pause, ICON, palette.on_glass);
            let at = pos2(inner.left() + ICON + PAUSE_ICON_GAP, top + (line - said.size().y) / 2.0);
            inset.painter.galley(at, said, palette.on_glass);
        });
    }
}

/// The place of the count's pause line, as it notes whether the line is shown ([`widgets::came`]) and names its
/// arrival.
pub(super) fn pause_arrival() -> Id {
    Id::unique("dialog-count-pause-arrival")
}

/// Gives the line under the title of `header` (at `rect`) the whole of `folder` as its hover text, when the line
/// shows it cut.
fn whole_folder_on_hover(ui: &Ui, header: &Header, rect: Rect, folder: &str) {
    if header.line.text().contains(folder) {
        return;
    }
    let line = Rect::from_min_size(pos2(rect.left(), rect.top() + header.title.size().y + HEADER_GAP), header.line.size()).intersect(rect);
    if line.is_positive() {
        ui.interact(line, Id::unique("progress-into"), Sense::hover()).on_hover_text(folder);
    }
}

/// Draws the shown task's output in the box at `rect`, the newest line at the bottom, in the 12-point monospaced
/// face: only the lines the box shows are laid out. Gives how many lines the box shows, and how many lines the wheel
/// scrolled it back; `wheel` keeps the turn that does not come to a whole line yet. The progress dialog and the Last
/// update page draw their output with it.
pub(crate) fn output(ui: &Ui, rect: Rect, job: &Job, palette: Palette, wheel: &mut f32) -> (usize, isize) {
    let inset = inset(ui, rect, palette);
    let view = output_rows(rect.height());
    let mono = font(OUTPUT_TEXT, FontFamily::Monospace);
    let room = rect.width() - 2.0 * OUTPUT_PAD;
    if let Some(item) = job.items.get(job.shown()) {
        // The core holds the scroll to the view it was last told of; a taller box under a dialog that holds a shorter
        // one starts no later than its own first full view, so it shows no empty rows either.
        let scroll = job.scroll.min(item.output.len().saturating_sub(view));
        for (at, line) in visible_lines(&item.output, scroll, view).into_iter().enumerate() {
            let top = rect.top() + OUTPUT_PAD + rows(at) * (OUTPUT_LINE + OUTPUT_GAP);
            let words = widgets::ellipsis(line, &mono, room, ui);
            inset.painter.text(pos2(rect.left() + OUTPUT_PAD, top), egui::Align2::LEFT_TOP, words, mono.clone(), palette.on_glass);
        }
    }
    *wheel += inset.wheel;
    let step = OUTPUT_LINE + OUTPUT_GAP;
    let lines = (*wheel / step).trunc();
    *wheel -= lines * step;
    #[expect(clippy::cast_possible_truncation, reason = "a frame's wheel turn is a few lines")]
    let lines = lines as isize;
    (view, lines)
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::time::Instant;

    use devassist_core::repos::forklines;
    use devassist_core::repos::state::{HeldWish, JOB_LINGER, Mode as CoreMode, Msg, Queued};
    use devassist_core::task::job::JobEvent;
    use egui::{Event, Memory, Pos2, RawInput};

    use super::super::Which;
    use super::super::testing::{Window, behind, fetch_session, live, run, session_with, until, wheel, window};
    use super::*;
    use crate::assets::Icon;
    use crate::repos_view;
    use crate::shell;
    use crate::theme::{COUNT_PAD, FETCH_WIDTH, MIN_WINDOW, WINDOW};
    use crate::widgets::tests::context;

    /// How tall the progress dialog's header of `title` and `line` is, laid out as the dialog lays it out.
    fn header_height(_: &Window, title: &str, line: &str) -> f32 {
        let mut height = 0.0;
        let input = RawInput { screen_rect: Some(window()), ..Default::default() };
        context()
            .run_ui(input, |ui| height = Header::new(ui.painter(), title, line, PROGRESS_WIDTH - 2.0 * DIALOG_PAD).height())
            .drop_without_applying_deltas();
        height
    }

    /// The progress dialog's places in the window's last frame.
    fn parts(window: &Window) -> Places {
        let Parts::Progress(places) = window.parts() else { panic!("not the progress dialog") };
        places
    }

    fn words(job: &Job) -> Vec<(&'static str, Kind, bool)> {
        words_with(job, 0)
    }

    /// The progress dialog's buttons for `job` with `waiting` tasks after it: each one's words, kind and whether it can
    /// be pressed.
    fn words_with(job: &Job, waiting: usize) -> Vec<(&'static str, Kind, bool)> {
        progress_buttons(job, waiting).into_iter().map(|button| (button.words, button.kind, button.press.is_some())).collect()
    }

    /// The dialog's task row as it was before [`task_row`] was made one both the dialog and the Queue page call, kept
    /// word for word but for the look Task 6 gave it on purpose: a waiting task's empty track (it had no bar), and on a
    /// `chosen` row a finished bar's and a failure's colours for the selection's fill. What it drew is what the dialog
    /// draws.
    fn task_before(ui: &Ui, painter: &Painter, row: Rect, (item, run, index): (&Item, u64, usize), (palette, chosen): (Palette, bool)) {
        let y = row.center().y;
        let medium = font(TEXT, assets::medium_family());
        let regular = font(TEXT, FontFamily::Proportional);
        let left = row.left() + TASK_PAD;
        painter.text(
            pos2(left, y),
            egui::Align2::LEFT_CENTER,
            widgets::ellipsis(&item.name, &medium, TASK_NAME, ui),
            medium.clone(),
            palette.on_glass,
        );
        let bar = Rect::from_min_size(pos2(left + TASK_NAME + TASK_PAD, y - PROGRESS_HEIGHT / 2.0), vec2(TASK_BAR, PROGRESS_HEIGHT));
        let finished = matches!(item.state, ItemState::Done | ItemState::Failed);
        let share = if item.state == ItemState::Waiting { None } else { item.bar_fill() };
        let fill = eased(ui.ctx(), (Id::unique(("dialog-task-bar", index)), run), share, item.state == ItemState::Running);
        let bar_palette = if chosen && finished { Palette { progress: palette.progress_selected, ..palette } } else { palette };
        draw_bar(painter, bar.min, TASK_BAR, fill, bar_palette);
        let colour = match item.state {
            ItemState::Waiting => palette.quiet,
            ItemState::Failed if chosen => palette.danger_selected,
            ItemState::Failed => palette.danger,
            ItemState::Running | ItemState::Done => palette.on_glass,
        };
        let words = if item.state == ItemState::Running { medium } else { regular };
        let state_left = bar.right() + TASK_PAD;
        let room = row.right() - TASK_PAD - state_left;
        painter.text(pos2(state_left, y), egui::Align2::LEFT_CENTER, widgets::ellipsis(&item.short_state(), &words, room, ui), words, colour);
    }

    #[test]
    fn a_task_row_draws_what_the_dialog_drew() {
        // A run with a task of each state: done, failed, running part of the way, and waiting. Its first frame is drawn
        // by the old row at 1 of 4 steps, so the running bar's fill is kept under the name the dialog always kept it
        // under; then it is at 3 of 4, and 4 of 4 a frame later: the frames after the first are on the bar's way from
        // the kept fill, which a row that kept its fill under another name would not be (it would start afresh).
        let paint = |before: bool| -> Vec<Vec<String>> {
            let ctx = context();
            crate::motion::set_on(&ctx, true);
            let names = ["api", "web", "homelab", "a-name-far-too-long-for-its-column"].map(str::to_owned).to_vec();
            let mut job = Job::new("Updating 4 repositories", names, 0);
            for event in [
                JobEvent::Start(0),
                JobEvent::Done(0, String::new()),
                JobEvent::Start(1),
                JobEvent::Failed(1, "boom".to_owned()),
                JobEvent::Start(2),
                JobEvent::Steps(1, 4),
            ] {
                job.on(event);
            }
            (0..5)
                .map(|frame| {
                    match frame {
                        1 => job.on(JobEvent::Steps(3, 4)),
                        2 => job.on(JobEvent::Steps(4, 4)),
                        _ => {}
                    }
                    let input = RawInput { screen_rect: Some(window()), time: Some(1.0 + 0.05 * f64::from(frame)), ..Default::default() };
                    let output = ctx.run_ui(input, |ui| {
                        for mode in [crate::theme::Mode::Light, crate::theme::Mode::Dark] {
                            let palette = crate::theme::palette(mode);
                            for (index, item) in job.items.iter().enumerate() {
                                let row = Rect::from_min_size(pos2(40.0, 60.0 + TASK_HEIGHT * rows(index)), vec2(PROGRESS_WIDTH, TASK_HEIGHT));
                                if before || frame == 0 {
                                    task_before(ui, ui.painter(), row, (item, 7, index), (palette, false));
                                } else {
                                    task_row(ui, ui.painter(), dialog_columns(row), (item, 7, index), DIALOG_TASK_BAR, (palette, false));
                                }
                            }
                        }
                    });
                    let shapes = output.shapes.iter().map(|clipped| format!("{:?} {:?}", clipped.clip_rect, clipped.shape)).collect();
                    output.drop_without_applying_deltas();
                    shapes
                })
                .collect()
        };
        let (before, now) = (paint(true), paint(false));
        assert!(before.iter().all(|frame| frame.len() >= 4 * 3 * 2 - 2), "the rows painted too little: {before:?}");
        // The running bar is on its way: each frame from the second draws it otherwise than the one before, and the third
        // is not yet where it ends.
        for pair in before.windows(2).take(3) {
            assert_ne!(pair[0], pair[1], "the bar did not move");
        }
        assert_ne!(before[2], before[4], "the bar was not on its way");
        assert_eq!(now, before, "the dialog's task rows draw otherwise than they did");
    }

    /// The progress dialog's `plan` as it was before its line under the title became [`header_line`], kept word for
    /// word but for what Task 6 added on purpose: the line ends with how many tasks are queued.
    fn plan_before(painter: &Painter, window: Rect, repos: &Repos) -> Option<(Header, Places)> {
        let job = repos.job.as_ref()?;
        let fetch = fetch_shown(repos);
        let width = if fetch.is_some() { FETCH_WIDTH } else { PROGRESS_WIDTH } - 2.0 * DIALOG_PAD;
        let line = match fetch.as_ref().and_then(|fetch| fetch.into.as_ref()) {
            Some(folder) => super::into_line(painter, &folder.display().to_string(), width, repos.waiting_count()),
            None => with_queued(&job.summary().to_string(), repos.waiting_count()),
        };
        let header = Header::new(painter, &job.title, &line, width);
        let tasks = (fetch.is_none() || job.items.len() > 1).then_some(job.items.len());
        let count = fetch.as_ref().map(|fetch| count_height(painter, &fetch.progress, width));
        let places = places_with(window, header.height(), tasks, count);
        Some((header, places))
    }

    /// The progress dialog's `show` as it was before its task list and its output became functions the Last update
    /// page calls too, kept word for word (its task rows drawn by [`task_before`]) but for Task 6's Close button, which
    /// says when closing starts the next task.
    fn show_before(ui: &mut Ui, header: &Header, places: Places, repos: &mut Repos, palette: Palette, dialogs: &mut Dialogs, scrim: bool) {
        let fetch = fetch_shown(repos);
        let Some(job) = repos.job.as_ref() else { return };
        let running = job.running();
        let buttons = progress_buttons(job, repos.waiting_count());
        let ids: Vec<Id> = buttons.iter().filter(|button| button.press.is_some()).map(|button| button.id()).collect();
        overlay::walk(ui, &ids);
        header.draw(ui, places.header, palette);
        let mut done = Done::default();
        if let Some(fetch) = &fetch {
            if let Some(folder) = &fetch.into {
                whole_folder_on_hover(ui, header, places.header, &folder.display().to_string());
            }
            if let Some(rect) = places.count {
                count(ui, rect, &fetch.progress, (repos.job_stamp(), running), palette);
            }
        }
        if places.count.is_none() || job.items.len() > 1 {
            done.picked = tasks_before(ui, places.tasks, (job, repos.job_stamp()), palette, dialogs);
        }
        (done.view, done.scrolled) = output_before(ui, places.output, job, palette, dialogs);
        let widths: Vec<f32> = buttons.iter().map(|button| widgets::button_width(ui, button.words)).collect();
        for (place, button) in overlay::buttons(places.buttons, &widths).into_iter().zip(&buttons) {
            match button.press {
                Some(press) => {
                    if widgets::button(ui, place, button.words, button.kind, palette, button.id()) {
                        done.pressed = Some(press);
                    }
                }
                None => widgets::button_off(ui, place, button.words, palette),
            }
        }
        let escape = ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape));
        if done.pressed.is_none() && (escape || (scrim && !running)) {
            done.pressed = Some(if running { Press::Hide } else { Press::Close });
        }
        act(repos, done);
    }

    /// The dialog's task list as it was, kept word for word (its rows by [`task_before`]).
    fn tasks_before(ui: &mut Ui, rect: Rect, (job, run): (&Job, u64), palette: Palette, dialogs: &mut Dialogs) -> Option<usize> {
        let inset = inset(ui, rect, palette);
        let most = (TASK_HEIGHT * rows(job.items.len()) - rect.height()).max(0.0);
        let shown = job.shown();
        if dialogs.shown != Some(shown) {
            dialogs.shown = Some(shown);
            dialogs.tasks_scroll = follow(shown, dialogs.tasks_scroll, rect.height());
        }
        dialogs.tasks_scroll = (dialogs.tasks_scroll - inset.wheel).clamp(0.0, most);
        let last = job.items.len().saturating_sub(1);
        let mut picked = None;
        for (index, item) in job.items.iter().enumerate() {
            let row = Rect::from_min_size(
                pos2(rect.left(), rect.top() + rows(index) * TASK_HEIGHT - dialogs.tasks_scroll),
                vec2(rect.width(), TASK_HEIGHT),
            );
            let visible = row.intersect(rect);
            if !visible.is_positive() {
                continue;
            }
            if overlay::fresh_click(ui, &ui.interact(visible, Id::unique(("dialog-task", index)), Sense::CLICK)) {
                picked = Some(index);
            }
            let chosen =
                widgets::tint(ui.ctx(), Id::unique(("dialog-task-chosen", run, index)), index == shown, Color32::TRANSPARENT, palette.selection);
            if chosen != Color32::TRANSPARENT {
                inset.painter.rect_filled(visible, row_corners(visible, rect), chosen);
            }
            if index != last {
                let y = row.bottom() - HAIRLINE / 2.0;
                inset.painter.hline(row.x_range(), y, Stroke::new(HAIRLINE, palette.on_glass.gamma_multiply(LINE_OPACITY)));
            }
            task_before(ui, &inset.painter, row, (item, run, index), (palette, index == shown));
        }
        picked
    }

    /// The dialog's output as it was, kept word for word.
    fn output_before(ui: &Ui, rect: Rect, job: &Job, palette: Palette, dialogs: &mut Dialogs) -> (usize, isize) {
        let inset = inset(ui, rect, palette);
        let view = output_rows(rect.height());
        let mono = font(OUTPUT_TEXT, FontFamily::Monospace);
        let room = rect.width() - 2.0 * OUTPUT_PAD;
        if let Some(item) = job.items.get(job.shown()) {
            for (at, line) in visible_lines(&item.output, job.scroll, view).into_iter().enumerate() {
                let top = rect.top() + OUTPUT_PAD + rows(at) * (OUTPUT_LINE + OUTPUT_GAP);
                let words = widgets::ellipsis(line, &mono, room, ui);
                inset.painter.text(pos2(rect.left() + OUTPUT_PAD, top), egui::Align2::LEFT_TOP, words, mono.clone(), palette.on_glass);
            }
        }
        dialogs.wheel += inset.wheel;
        let step = OUTPUT_LINE + OUTPUT_GAP;
        let lines = (dialogs.wheel / step).trunc();
        dialogs.wheel -= lines * step;
        #[expect(clippy::cast_possible_truncation, reason = "a frame's wheel turn is a few lines")]
        let lines = lines as isize;
        (view, lines)
    }

    /// Each shape of `shapes` as text, a text by its words, faces, place and colours (where its glyphs lie in the
    /// font's atlas depends on what was laid out before it).
    fn shapes_said(shapes: &[egui::epaint::ClippedShape]) -> Vec<String> {
        shapes
            .iter()
            .map(|clipped| match &clipped.shape {
                egui::Shape::Text(text) => format!(
                    "{:?} {:?} {:?} at {:?} in {:?} {:?} {:?}",
                    clipped.clip_rect,
                    text.galley.text(),
                    text.galley.job.sections,
                    text.pos,
                    text.galley.rect,
                    text.fallback_color,
                    text.override_text_color
                ),
                shape => format!("{:?} {shape:?}", clipped.clip_rect),
            })
            .collect()
    }

    /// The core of the demo with the run `set_up` gives it.
    fn repos_with(set_up: fn(&mut Repos)) -> Repos {
        let mut repos = crate::demo::repos();
        set_up(&mut repos);
        repos
    }

    /// What the progress dialog of the core `set_up` makes paints in five frames, with the code as it was (`before`) or
    /// as it is, light and dark, the pointer over the output and the wheel turned in the third frame; and what the core
    /// was left with (the picked task, the scroll, the view).
    fn paint_dialog(set_up: fn(&mut Repos), before: bool) -> (Vec<Vec<String>>, (Option<usize>, usize, usize)) {
        let ctx = context();
        crate::motion::set_on(&ctx, true);
        let mut repos = repos_with(set_up);
        let mut dialogs = Dialogs::default();
        let mut frames = Vec::new();
        for frame in 0..5 {
            let mode = if frame % 2 == 0 { crate::theme::Mode::Light } else { crate::theme::Mode::Dark };
            let mut events = Vec::new();
            if frame == 2 {
                // Over the output of the dialog in the design's window: the wheel scrolls it back a line or two.
                events.push(Event::PointerMoved(pos2(720.0, 560.0)));
                events.push(wheel(60.0));
            }
            let input = RawInput { screen_rect: Some(window()), time: Some(1.0 + 0.05 * f64::from(frame)), events, ..Default::default() };
            let output = ctx.run_ui(input, |ui| {
                let palette = crate::theme::palette(mode);
                if before {
                    let (header, places) = plan_before(ui.painter(), window(), &repos).expect("no run");
                    show_before(ui, &header, places, &mut repos, palette, &mut dialogs, false);
                } else {
                    let Some(Plan(super::super::Planned::Dialog(header, Parts::Progress(places)))) = plan(ui.painter(), window(), &repos) else {
                        panic!("not the progress dialog")
                    };
                    show(ui, &header, places, &mut repos, palette, &mut dialogs, false);
                }
            });
            frames.push(shapes_said(&output.shapes));
            output.drop_without_applying_deltas();
        }
        let job = repos.job.as_ref().expect("the run went");
        (frames, (job.picked, job.scroll, job.view))
    }

    /// A run the dialog is drawn over, by name, and what sets it up in the demo's core.
    type State = (&'static str, fn(&mut Repos));

    #[test]
    fn the_dialog_draws_what_it_drew() {
        // The demo's fetch of forks opens the forks screen through the core: held, it runs nothing, as the demo's own
        // test of it holds.
        let _live = crate::session::tests::live_git();
        let states: [State; 4] = [
            ("a running run", |repos| crate::demo::show(repos, "progress").unwrap()),
            ("an ended run", |repos| {
                crate::demo::show(repos, "progress").unwrap();
                repos.job.as_mut().unwrap().finish(Ok("Updated 2.".to_owned()), false);
            }),
            ("a failed task picked", |repos| {
                crate::demo::queue_run(repos);
                repos.end_held_job(Err("Updated 1, 1 failed: web".to_owned()));
                repos.pick_job_at(1);
            }),
            ("a fork fetch", |repos| crate::demo::show(repos, crate::demo::FORKS_FETCHING).unwrap()),
        ];
        for (name, set_up) in states {
            let (before, left_before) = paint_dialog(set_up, true);
            let (now, left_now) = paint_dialog(set_up, false);
            assert!(before.iter().all(|frame| frame.len() > 10), "{name}: the dialog painted too little: {before:?}");
            for (frame, (now, before)) in now.iter().zip(&before).enumerate() {
                assert_eq!(now, before, "{name}, frame {frame}: the dialog draws otherwise than it did");
            }
            assert_eq!(left_now, left_before, "{name}: the core was left otherwise");
        }
    }

    #[test]
    fn a_running_dialog_offers_cancel_and_hide_and_a_finished_one_offers_close() {
        let mut job = run(&["api", "web"], 3);
        assert_eq!(words(&job), [("Cancel", Kind::Plain, true), ("Hide", Kind::Main, true)]);
        job.cancelling = true;
        assert_eq!(words(&job), [("Cancelling…", Kind::Plain, false), ("Hide", Kind::Main, true)], "pressed once, it is off");
        job.finish(Ok("Updated 2.".to_owned()), false);
        assert_eq!(words(&job), [("Close", Kind::Main, true)]);

        // In the window: it opens with the focus on Hide, the main button; Close keeps it.
        let mut window = Window::new(session_with(run(&["api", "web"], 3)));
        window.frame(Vec::new());
        window.frame(Vec::new());
        assert!(window.shows(Which::Progress));
        assert_eq!(window.ctx.memory(Memory::focused), Some(main_id()));
        window.session.repos_mut().unwrap().job.as_mut().unwrap().finish(Err("Updated 1, 1 failed: web".to_owned()), false);
        window.frame(Vec::new());
        assert_eq!(window.said(), ["Close"]);
        assert_eq!(window.ctx.memory(Memory::focused), Some(main_id()));
        // Once it has ended, a click on the scrim closes it, and the run stays the core's.
        window.click(pos2(40.0, 40.0));
        assert!(!window.open());
        assert!(window.repos().mode == CoreMode::List && window.repos().job.is_some());

        // Close and Enter close it; Cancel is the core's.
        let mut window = Window::new(session_with(run(&["api", "web"], 3)));
        window.frame(Vec::new());
        // A click on the scrim does nothing while it runs.
        window.click(pos2(40.0, 40.0));
        assert!(window.open(), "a click on the scrim hid a running dialog");
        window.press("Cancel");
        assert!(window.open(), "Cancel does not close the dialog");
        window.session.repos_mut().unwrap().job.as_mut().unwrap().finish(Ok("Updated 2.".to_owned()), false);
        window.frame(Vec::new());
        window.press("Close");
        assert!(!window.open() && window.repos().mode == CoreMode::List);
        window.session.repos_mut().unwrap().show_job();
        window.frame(Vec::new());
        window.frame(Vec::new());
        assert!(window.open());
        window.key(Key::Enter);
        assert!(!window.open(), "Enter presses Close, which has the focus");
    }

    /// A task that waits after the run: an update of web, held as a demo holds it.
    fn wish() -> HeldWish {
        HeldWish::Update { names: vec!["web".to_owned()], skipped: None }
    }

    #[test]
    fn the_header_counts_what_is_queued() {
        let mut window = Window::new(session_with(run(&["api", "web"], 3)));
        window.frame(Vec::new());
        let summary = window.job().summary().to_string();
        let lines = |window: &Window| {
            window.texts.iter().filter(|(words, ..)| words.starts_with(&summary)).map(|(words, ..)| words.clone()).collect::<Vec<_>>()
        };
        assert_eq!(lines(&window), std::slice::from_ref(&summary), "nothing waits: the line is the summary alone");
        // One task in the core's queue and one held wish: two wait.
        let repos = window.session.repos_mut().unwrap();
        repos.queue.push_back(Queued::Refresh);
        repos.hold_waiting(wish());
        assert_eq!(repos.waiting_count(), 2);
        window.frame(Vec::new());
        assert_eq!(lines(&window), [format!("{summary} · 2 queued")], "{:?}", window.texts);
        // The Last update page says the dialog's line: the same function.
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(WINDOW[0], WINDOW[1]));
        let painter = egui::Painter::new(window.ctx.clone(), egui::LayerId::background(), screen);
        assert_eq!(header_line(&painter, window.repos(), PROGRESS_WIDTH), Some(format!("{summary} · 2 queued")));
        // A fetch of forks: its line into the folder ends the same.
        let mut window = Window::new(fetch_session(&fetched(false)));
        window.session.repos_mut().unwrap().hold_waiting(wish());
        window.frame(Vec::new());
        let line = format!("{} · 1 queued", into_line(&into().display().to_string()));
        assert!(window.texts.iter().any(|(words, ..)| *words == line), "{line:?} not in {:?}", window.texts);
    }

    #[test]
    fn close_on_a_failed_run_with_tasks_waiting_says_it_starts_the_next() {
        assert_eq!(CLOSE_AND_START_NEXT, "Close and start the next");
        // While it runs, what waits changes no button.
        assert_eq!(words_with(&run(&["api", "web"], 3), 2), [("Cancel", Kind::Plain, true), ("Hide", Kind::Main, true)]);
        // Ended well: the core starts the next by itself, the button is Close.
        let mut ended = run(&["api", "web"], 3);
        ended.finish(Ok("Updated 2.".to_owned()), false);
        assert_eq!(words_with(&ended, 2), [("Close", Kind::Main, true)]);
        // Failed, or cancelled: the core holds what waits until the dialog is closed, and the button says so.
        let mut failed = run(&["api", "web"], 3);
        failed.finish(Err("Updated 1, 1 failed: web".to_owned()), false);
        assert_eq!(words_with(&failed, 0), [("Close", Kind::Main, true)], "nothing waits");
        assert_eq!(words_with(&failed, 1), [(CLOSE_AND_START_NEXT, Kind::Main, true)]);
        let mut cancelled = run(&["api", "web"], 3);
        cancelled.finish(Err("Cancelled.".to_owned()), true);
        assert_eq!(words_with(&cancelled, 2), [(CLOSE_AND_START_NEXT, Kind::Main, true)]);

        // In the window: drawn, with the focus, and a press closes the dialog as Close does.
        let mut window = Window::new(session_with(failed));
        window.session.repos_mut().unwrap().hold_waiting(wish());
        window.frame(Vec::new());
        window.frame(Vec::new());
        assert_eq!(window.said(), [CLOSE_AND_START_NEXT]);
        assert!(window.texts.iter().any(|(words, ..)| words == CLOSE_AND_START_NEXT), "{:?}", window.texts);
        assert_eq!(window.ctx.memory(Memory::focused), Some(main_id()));
        window.press(CLOSE_AND_START_NEXT);
        assert!(!window.open() && window.repos().mode == CoreMode::List);
    }

    #[test]
    fn a_waiting_task_has_an_empty_track_in_the_dialog_and_in_the_table() {
        // api runs, half way; web waits.
        let mut job = Job::new("Updating 2 repositories", vec!["api".to_owned(), "web".to_owned()], 0);
        job.on(JobEvent::Start(0));
        job.on(JobEvent::Steps(2, 4));
        let mut window = Window::new(session_with(job));
        window.frame(Vec::new());
        assert_eq!(window.job().items[1].state, ItemState::Waiting);
        let palette = crate::theme::palette(crate::theme::Mode::Light);
        let track = palette.on_glass.gamma_multiply(PROGRESS_TRACK_OPACITY);
        let bar_tall = |rect: &Rect| (rect.height() - PROGRESS_HEIGHT).abs() < 1e-3;
        let tracks = |area: Rect, inside: bool| -> Vec<Rect> {
            window
                .fills
                .iter()
                .filter(|(rect, fill)| *fill == track && bar_tall(rect) && area.contains_rect(*rect) == inside)
                .map(|(rect, _)| *rect)
                .collect()
        };
        // How long the fill drawn from where `track` starts is.
        let filled = |track: Rect| -> Vec<f32> {
            window
                .fills
                .iter()
                .filter(|(rect, fill)| *fill == palette.progress && bar_tall(rect) && rect.min == track.min)
                .map(|(rect, _)| rect.width())
                .collect()
        };
        // In the dialog: web's row has its track, as long as the dialog's bars, and nothing on it (not even the least
        // fill a bar at nothing has): the row knows its task waits.
        let tasks = parts(&window).tasks;
        let web_row = Rect::from_min_size(pos2(tasks.left(), tasks.top() + TASK_HEIGHT), vec2(tasks.width(), TASK_HEIGHT));
        let web = tracks(web_row, true);
        assert_eq!(web.len(), 1, "web's row in the dialog has no track: {:?}", window.fills);
        assert!((web[0].width() - TASK_BAR).abs() < 1e-3, "{web:?}");
        assert_eq!(filled(web[0]), Vec::<f32>::new(), "web's bar in the dialog is not empty");
        let on_web_row = window.fills.iter().filter(|(rect, fill)| *fill == palette.progress && web_row.intersects(*rect)).count();
        assert_eq!(on_web_row, 0, "something is painted on web's track");
        // In the table under the dialog (which cannot tell a waiting task from one at nothing): api's row half full,
        // web's track with the least fill, the rule's width long.
        let table = tracks(parts(&window).pane, false);
        let mut fills: Vec<Vec<f32>> = table.iter().map(|track| filled(*track)).collect();
        fills.sort_by(|a, b| a[0].total_cmp(&b[0]));
        assert_eq!(fills, [vec![PROGRESS_LEAST], vec![(crate::theme::RULE_WIDTH * 0.5).round()]], "{table:?}");
        assert!(table.iter().all(|track| (track.width() - crate::theme::RULE_WIDTH).abs() < 1e-3), "{table:?}");
    }

    /// What `task_row` paints of `item` on a row that is `chosen` or not, in `mode`: its bar's fills (the track's
    /// left out) and its state's ink.
    fn row_paint(item: &Item, chosen: bool, mode: crate::theme::Mode) -> (Vec<Color32>, Color32) {
        let palette = crate::theme::palette(mode);
        let track = palette.on_glass.gamma_multiply(PROGRESS_TRACK_OPACITY);
        let input = RawInput { screen_rect: Some(window()), ..Default::default() };
        let output = context().run_ui(input, |ui| {
            let row = Rect::from_min_size(pos2(40.0, 60.0), vec2(PROGRESS_WIDTH, TASK_HEIGHT));
            task_row(ui, ui.painter(), dialog_columns(row), (item, 7, 0), DIALOG_TASK_BAR, (palette, chosen));
        });
        let mut bars = Vec::new();
        let mut inks = Vec::new();
        for clipped in &output.shapes {
            match &clipped.shape {
                egui::Shape::Rect(rect) if rect.fill != track => bars.push(rect.fill),
                egui::Shape::Text(text) => inks.push(text.fallback_color),
                _ => {}
            }
        }
        output.drop_without_applying_deltas();
        (bars, *inks.last().expect("no state drawn"))
    }

    #[test]
    fn on_a_chosen_row_in_the_dark_a_finished_bar_and_a_failures_words_take_their_own_colours() {
        use crate::theme::Mode::{Dark, Light};
        let names = ["api", "web", "homelab", "docs"].map(str::to_owned).to_vec();
        let mut job = Job::new("Updating 4 repositories", names, 0);
        for event in [JobEvent::Start(0), JobEvent::Done(0, String::new()), JobEvent::Start(1), JobEvent::Failed(1, "boom".to_owned())] {
            job.on(event);
        }
        job.on(JobEvent::Start(2));
        job.on(JobEvent::Steps(1, 2));
        let (done, failed, running, waiting) = (&job.items[0], &job.items[1], &job.items[2], &job.items[3]);
        let (light, dark) = (crate::theme::palette(Light), crate::theme::palette(Dark));
        // On a chosen row in the dark: the finished bars take the lighter fill, the failure's words the lighter danger.
        assert_eq!(row_paint(done, true, Dark), (vec![dark.progress_selected], dark.on_glass));
        assert_eq!(row_paint(failed, true, Dark), (vec![dark.progress_selected], dark.danger_selected));
        // Nothing else changes: a running bar on it (a waiting one has no fill at all), every row not chosen, and the
        // light mode.
        assert_eq!(row_paint(running, true, Dark).0, [dark.progress]);
        assert_eq!(row_paint(waiting, true, Dark), (vec![], dark.quiet));
        for item in [done, failed] {
            assert_eq!(row_paint(item, false, Dark).0, [dark.progress]);
            assert_eq!(row_paint(item, true, Light).0, [light.progress]);
        }
        assert_eq!(row_paint(failed, false, Dark).1, dark.danger);
        assert_eq!(row_paint(failed, true, Light).1, light.danger);
        assert_ne!(dark.progress_selected, dark.progress);
        assert_ne!(dark.danger_selected, dark.danger);
    }

    #[test]
    fn a_waiting_row_paints_its_track_and_nothing_on_it() {
        use crate::theme::Mode::{Dark, Light};
        let job = Job::new("Updating 2 repositories", vec!["api".to_owned(), "web".to_owned()], 0);
        let waiting = &job.items[1];
        assert_eq!(waiting.state, ItemState::Waiting);
        for mode in [Light, Dark] {
            for chosen in [false, true] {
                let palette = crate::theme::palette(mode);
                let track = palette.on_glass.gamma_multiply(PROGRESS_TRACK_OPACITY);
                let input = RawInput { screen_rect: Some(window()), ..Default::default() };
                let output = context().run_ui(input, |ui| {
                    let row = Rect::from_min_size(pos2(40.0, 60.0), vec2(PROGRESS_WIDTH, TASK_HEIGHT));
                    task_row(ui, ui.painter(), dialog_columns(row), (waiting, 7, 1), DIALOG_TASK_BAR, (palette, chosen));
                });
                let fills: Vec<Color32> = output
                    .shapes
                    .iter()
                    .filter_map(|clipped| if let egui::Shape::Rect(rect) = &clipped.shape { Some(rect.fill) } else { None })
                    .collect();
                output.drop_without_applying_deltas();
                assert_eq!(fills, [track], "{mode:?}, chosen {chosen}: not the track alone");
            }
        }
    }

    #[test]
    fn a_click_on_a_task_shows_its_output() {
        let mut window = Window::new(session_with(run(&["api", "web"], 12)));
        window.frame(Vec::new());
        assert_eq!(window.job().shown(), 0, "it follows the running task");
        let tasks = parts(&window).tasks;
        window.click(pos2(tasks.center().x, tasks.top() + TASK_HEIGHT * 1.5));
        assert_eq!(window.job().shown(), 1);
        assert_eq!(window.job().picked, Some(1));
        // The box shows the newest lines of the picked task, as many as fit: the drawing's seven.
        let view = output_rows(parts(&window).output.height());
        assert_eq!(view, OUTPUT_ROWS);
        let job = window.job();
        let shown = visible_lines(&job.items[1].output, job.scroll, view);
        assert_eq!(shown, (5..12).map(|line| format!("web line {line}")).collect::<Vec<_>>());
        assert_eq!(job.view, OUTPUT_ROWS, "the core knows how many lines are shown");

        // The wheel over the output scrolls it back, a line at a time, and no further than the oldest line.
        let output = parts(&window).output;
        window.frame(vec![Event::PointerMoved(output.center())]);
        for _ in 0..20 {
            window.frame(vec![wheel(60.0)]);
        }
        for _ in 0..30 {
            window.frame(Vec::new());
        }
        assert_eq!(window.job().scroll, 12 - OUTPUT_ROWS, "scrolled back to the oldest line");
        let job = window.job();
        assert_eq!(visible_lines(&job.items[1].output, job.scroll, view)[0], "web line 0");
    }

    #[test]
    fn a_new_runs_tasks_do_not_take_on_the_last_runs_chosen_fill() {
        let selection = crate::theme::palette(crate::theme::Mode::Light).selection;
        let mut window = Window::new(session_with(run(&["api", "web"], 2)));
        crate::motion::set_on(&window.ctx, true);
        let mut time = 1.0;
        let mut frame = |window: &mut Window, after: f64, events: Vec<Event>| {
            time += after;
            window.frame_at(events, Some(time));
        };
        for _ in 0..3 {
            frame(&mut window, 0.5, Vec::new());
        }
        // web's task chosen, its fill whole.
        let tasks = parts(&window).tasks;
        let row = |index: f32| Rect::from_min_size(pos2(tasks.left(), tasks.top() + index * TASK_HEIGHT), vec2(tasks.width(), TASK_HEIGHT));
        let at = row(1.0).center();
        for events in [vec![Event::PointerMoved(at)], vec![click_event(at, true)], vec![click_event(at, false)], Vec::new()] {
            frame(&mut window, 0.02, events);
        }
        frame(&mut window, 0.5, Vec::new());
        frame(&mut window, 0.5, Vec::new());
        let fills_on =
            |window: &Window, index: f32| window.fills.iter().filter(|(rect, _)| *rect == row(index)).map(|(_, fill)| *fill).collect::<Vec<_>>();
        assert_eq!((fills_on(&window, 0.0), fills_on(&window, 1.0)), (vec![], vec![selection]), "web's task is not the chosen one");
        // A new run of the same two: its running api is chosen at once, and web's row does not fade out from the old fill.
        window.session.repos_mut().unwrap().hold_job(run(&["api", "web"], 2));
        frame(&mut window, 0.01, Vec::new());
        assert_eq!(window.job().shown(), 0);
        assert_eq!((fills_on(&window, 0.0), fills_on(&window, 1.0)), (vec![selection], vec![]), "the new run took on the last one's fills");
    }

    /// A press (`down`) or release of the primary button at `at`.
    fn click_event(at: Pos2, down: bool) -> Event {
        Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed: down, modifiers: egui::Modifiers::NONE }
    }

    #[test]
    fn hiding_keeps_the_run_and_l_shows_it_again() {
        let mut window = Window::new(session_with(run(&["api", "web"], 3)));
        window.frame(Vec::new());
        assert!(window.open());
        window.key(Key::Escape);
        assert!(!window.open(), "Esc hides a running dialog");
        assert!(window.job().running(), "the run goes on");
        window.frame(Vec::new());
        // The screen has the keyboard again: `l` brings the dialog back, in that frame.
        window.typed(Key::L, "l");
        assert!(window.open(), "l shows the run again");
        assert_eq!(window.ctx.memory(Memory::focused), Some(main_id()));
        window.press("Hide");
        assert!(!window.open());
        window.frame(Vec::new());
        // A click on the status bar brings it back too.
        let status = shell::layout(vec2(WINDOW[0], WINDOW[1]), true, true).status;
        window.click(status.center());
        assert!(window.open(), "a click on the status bar shows the run again");
    }

    #[test]
    fn fifty_tasks_scroll_and_the_buttons_stay_in_view() {
        for size in [WINDOW, MIN_WINDOW, [MIN_WINDOW[0], 400.0]] {
            let window = Rect::from_min_size(Pos2::ZERO, vec2(size[0], size[1]));
            for count in [1, 2, 6, 7, 50] {
                let places = progress_places(window, 40.0, count);
                assert!(window.contains_rect(places.pane), "{size:?} {count}: {places:?}");
                for part in [places.header, places.tasks, places.output, places.buttons] {
                    assert!(places.pane.contains_rect(part), "{size:?} {count}: {part:?} leaves {:?}", places.pane);
                }
                assert!((places.buttons.height() - BUTTON_HEIGHT).abs() < 1e-3 || size[1] < 300.0, "{size:?}: {places:?}");
                assert!(places.tasks.height() <= TASK_HEIGHT * rows(count.min(TASK_ROWS)) + 1e-3);
                assert!(places.tasks.bottom() <= places.output.top() && places.output.bottom() <= places.buttons.top());
            }
        }
        // In the design's window: six rows, then the list scrolls; the output keeps its seven lines.
        let places = progress_places(window(), 40.0, 50);
        assert!((places.tasks.height() - 6.0 * TASK_HEIGHT).abs() < 1e-3);
        assert_eq!(output_rows(places.output.height()), OUTPUT_ROWS);
        // The drawing's dialog: 640 wide, two rows of tasks, seven lines of output.
        let places = progress_places(window(), 63.0, 2);
        assert!((places.pane.width() - 640.0).abs() < 1e-3 && (places.tasks.height() - 88.0).abs() < 1e-3);
        assert!((places.output.height() - 170.0).abs() < 1e-3, "{places:?}");

        // Fifty tasks in the window: the wheel moves the list down to the last row and no further; the buttons stay.
        let names: Vec<String> = (0..50).map(|index| format!("repository-{index}")).collect();
        let job = Job::new("Updating 50 repositories", names, 0);
        let mut window = Window::new(session_with(job));
        window.frame(Vec::new());
        let tasks = parts(&window).tasks;
        window.frame(vec![Event::PointerMoved(tasks.center())]);
        for _ in 0..60 {
            window.frame(vec![wheel(-200.0)]);
        }
        for _ in 0..30 {
            window.frame(Vec::new());
        }
        let most = 50.0 * TASK_HEIGHT - tasks.height();
        assert!((window.dialogs.tasks_scroll - most).abs() < 1e-3, "{} of {most}", window.dialogs.tasks_scroll);
        assert_eq!(window.job().scroll, 0, "the wheel over the tasks left the output alone");
        // The last row is there to click.
        window.click(pos2(tasks.center().x, tasks.bottom() - TASK_HEIGHT / 2.0));
        assert_eq!(window.job().picked, Some(49));
        assert!(window.buttons().iter().all(|(place, _)| parts(&window).pane.contains_rect(*place)));
    }

    #[test]
    fn the_list_follows_the_run_and_the_output_shows_the_newest_lines() {
        assert!((follow(8, 0.0, 264.0) - (9.0 * TASK_HEIGHT - 264.0)).abs() < 1e-3);
        assert!((follow(1, 100.0, 264.0) - TASK_HEIGHT).abs() < 1e-3);
        assert!((follow(3, 0.0, 264.0)).abs() < 1e-3);
        let output: VecDeque<String> = (0..10).map(|line| line.to_string()).collect();
        assert_eq!(visible_lines(&output, 0, 3), ["7", "8", "9"]);
        assert_eq!(visible_lines(&output, 2, 3), ["5", "6", "7"]);
        assert_eq!(visible_lines(&output, 20, 3), Vec::<&str>::new());
        assert_eq!(visible_lines(&VecDeque::new(), 0, 3), Vec::<&str>::new());
        assert_eq!(output_rows(output_height(7)), 7);
        assert_eq!(output_rows(output_height(1)), 1);
        assert_eq!(output_rows(0.0), 0);
        let inset = Rect::from_min_size(Pos2::ZERO, vec2(100.0, 88.0));
        assert_eq!(row_corners(Rect::from_min_size(Pos2::ZERO, vec2(100.0, 44.0)), inset), CornerRadius { nw: 16, ne: 16, sw: 0, se: 0 });
        assert_eq!(row_corners(Rect::from_min_size(pos2(0.0, 44.0), vec2(100.0, 44.0)), inset), CornerRadius { nw: 0, ne: 0, sw: 16, se: 16 });
    }

    #[test]
    fn a_real_update_opens_the_dialog_shows_its_tasks_and_closes_after_the_linger() {
        let _live = crate::session::tests::live_git();
        let (root, settings) = behind("update", &["api", "web"]);
        let mut window = live(settings, 2);

        window.session.repos_mut().unwrap().update_all();
        until(&mut window, "open", Window::open);
        let job = window.job();
        assert_eq!(job.items.iter().map(|item| item.name.as_str()).collect::<Vec<_>>(), ["api", "web"]);
        assert_eq!(job.title, "Updating 2 repositories");
        assert_eq!(window.ctx.memory(Memory::focused), Some(main_id()));

        // It ends well: Close, then the core closes it by itself after the linger.
        until(&mut window, "ended", |window| !window.job().running());
        let ended = Instant::now();
        assert!(matches!(window.job().result, Some(Ok(_))), "{:?}", window.job().result);
        // The frame that took in the end has just been drawn, well inside the linger.
        assert!(window.open(), "the dialog stays a moment after a run that went well");
        assert_eq!(window.said(), ["Close"]);
        assert!(window.job().items.iter().all(|item| item.state == ItemState::Done && item.bar_fill() == Some(1.0)));
        until(&mut window, "closed", |window| !window.open());
        assert!(ended.elapsed() >= JOB_LINGER / 2, "it closed before the linger");
        assert!(window.repos().mode == CoreMode::List);
        assert!(root.0.join("api").join("two").exists() && root.0.join("web").join("two").exists(), "both were updated");
        window.session.close();
    }

    #[test]
    fn real_updates_of_one_of_two_and_of_all_end_with_the_cores_titles_and_sentences() {
        let _live = crate::session::tests::live_git();
        let (root, settings) = behind("sentences", &["api", "docs", "web"]);
        let mut window = live(settings, 3);
        let ended = |window: &mut Window, start: &dyn Fn(&mut Repos)| {
            start(window.session.repos_mut().unwrap());
            until(window, "the run ended", |window| !window.repos().busy && window.repos().job.as_ref().is_some_and(|job| !job.running()));
            let job = window.job();
            (job.title.clone(), job.result.clone().expect("a run that ended with no result"))
        };
        // docs alone: the run is named by its row, and says it was updated.
        let one = ended(&mut window, &|repos: &mut Repos| {
            repos.clear_marks();
            repos.pick("docs");
            repos.update_chosen();
        });
        assert_eq!(one, ("Updating docs".to_owned(), Ok("Updated docs.".to_owned())));
        // api and web ticked: named by their count.
        let two = ended(&mut window, &|repos: &mut Repos| {
            repos.clear_marks();
            repos.toggle_mark_of("api");
            repos.toggle_mark_of("web");
            repos.update_chosen();
        });
        assert_eq!(two, ("Updating 2 repositories".to_owned(), Ok("Updated 2.".to_owned())));
        assert!(["api", "docs", "web"].iter().all(|name| root.0.join(name).join("two").exists()), "not all were updated");
        // Everything up to date now: "Update all" says so, whether it runs or not.
        window.session.repos_mut().unwrap().update_all();
        until(&mut window, "the run ended", |window| !window.repos().busy && window.repos().job.as_ref().is_none_or(|job| !job.running()));
        assert_eq!(window.repos().status, "All 3 repositories are up to date.");
        window.session.close();
    }

    #[test]
    fn cancel_stops_a_real_update_and_reads_cancelling_until_it_has() {
        let _live = crate::session::tests::live_git();
        // Enough checkouts that the run is still going when Cancel is pressed.
        let names = ["r0", "r1", "r2", "r3", "r4", "r5", "r6", "r7"];
        let (_root, settings) = behind("cancel", &names);
        let mut window = live(settings, names.len());

        window.session.repos_mut().unwrap().update_all();
        until(&mut window, "open", Window::open);
        assert_eq!(window.said(), ["Cancel", "Hide"]);
        // The press and the frames after it take in nothing from the core's workers: the run is still going.
        window.press("Cancel");
        assert!(window.job().cancelling, "Cancel asked the core to stop the run");
        assert_eq!(window.said(), ["Cancelling…", "Hide"]);
        assert_eq!(progress_buttons(window.job(), 0)[0].press, None, "it cannot be pressed again");
        assert!(window.open(), "Cancel does not close the dialog");

        until(&mut window, "ended", |window| !window.job().running());
        let job = window.job();
        assert!(job.cancelled && matches!(job.result, Some(Err(_))), "{:?}", job.result);
        assert_eq!(job.summary().words, "■ Cancelled.");
        assert_eq!(window.said(), ["Close"]);
        assert!(window.open(), "a cancelled run's dialog stays until it is closed");
        window.session.close();
    }

    #[test]
    fn a_run_that_fails_while_hidden_says_so_in_the_status_bar() {
        let _live = crate::session::tests::live_git();
        let (root, settings) = behind("failure", &["api", "web"]);
        let mut window = live(settings, 2);
        // The origins are gone: every fetch fails.
        std::fs::remove_dir_all(root.0.join("api-origin")).unwrap();
        std::fs::remove_dir_all(root.0.join("web-origin")).unwrap();

        window.session.repos_mut().unwrap().update_all();
        until(&mut window, "open", Window::open);
        window.key(Key::Escape);
        assert!(!window.open(), "Esc hides it");
        assert!(window.job().running(), "it was hidden while it ran");
        until(&mut window, "ended", |window| !window.job().running());
        for _ in 0..5 {
            window.frame(Vec::new());
        }
        assert!(!window.open(), "a run that fails while hidden stays hidden");
        let status = repos_view::status(window.repos());
        assert!(status.error, "{status:?}");
        assert_eq!(status.text, window.repos().status);
        assert_ne!(status.text, "");

        // `l` shows how it ended; Close closes it, and a failed run's dialog never closes by itself.
        window.typed(Key::L, "l");
        assert!(window.open());
        assert!(window.job().summary().words.starts_with('✗'), "{}", window.job().summary());
        assert_eq!(window.said(), ["Close"]);
        std::thread::sleep(JOB_LINGER);
        window.session.tick();
        window.frame(Vec::new());
        assert!(window.open(), "a failed run's dialog stays until it is closed");
        window.press("Close");
        assert!(!window.open());
        window.session.close();
    }

    #[test]
    fn a_run_that_ends_well_while_hidden_says_so_and_stays_hidden() {
        let _live = crate::session::tests::live_git();
        let (_root, settings) = behind("hidden", &["api", "web"]);
        let mut window = live(settings, 2);

        window.session.repos_mut().unwrap().update_all();
        until(&mut window, "open", Window::open);
        window.key(Key::Escape);
        assert!(!window.open() && window.job().running(), "it was hidden while it ran");
        until(&mut window, "ended", |window| !window.job().running());
        // No linger for a dialog that is not shown: nothing waits for it, nothing opens.
        assert!(window.repos().job_close_at.is_none());
        for _ in 0..5 {
            window.frame(Vec::new());
        }
        assert!(!window.open());
        let status = repos_view::status(window.repos());
        assert!(!status.error, "{status:?}");
        assert!(matches!(&window.job().result, Some(Ok(message)) if *message == status.text), "{status:?}");

        // `l` shows how it ended, with Close; it stays until it is closed.
        window.typed(Key::L, "l");
        assert!(window.open());
        assert!(window.job().summary().words.starts_with('✓'), "{}", window.job().summary());
        assert_eq!(window.said(), ["Close"]);
        std::thread::sleep(JOB_LINGER);
        window.session.tick();
        window.frame(Vec::new());
        assert!(window.open(), "a dialog brought back is not closed by the linger");
        window.session.close();
    }

    #[test]
    fn a_dialog_the_screen_opens_paints_nothing_until_its_glass_is_baked() {
        let mut window = Window::new(session_with(run(&["api", "web"], 3)));
        // Opened by the core's mode, before the bake: whole in its first frame.
        window.frame(Vec::new());
        assert!(window.open() && window.baked && window.painted);
        window.key(Key::Escape);
        window.frame(Vec::new());
        assert!(!window.open() && !window.painted);

        // `l` opens it after the bake: that frame keeps the overlay open, with its focus, and paints nothing.
        window.frame(vec![
            Event::Key { key: Key::L, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE },
            Event::Text("l".to_owned()),
        ]);
        assert!(overlay::is_open(&window.ctx), "the overlay is open");
        assert!(!window.baked && !window.painted, "a frame without the dialog's glass painted the dialog");
        assert!(window.repaint, "the next frame is asked for at once");
        assert_eq!(window.ctx.memory(Memory::focused), Some(main_id()));
        // The next frame bakes its glass and draws it whole; the focus is still on Hide.
        window.frame(Vec::new());
        assert!(window.open() && window.baked && window.painted);
        assert_eq!(window.ctx.memory(Memory::focused), Some(main_id()));
    }

    #[test]
    fn the_tables_keys_do_nothing_while_the_progress_dialog_is_open() {
        let mut window = Window::new(session_with(run(&["api", "web"], 3)));
        window.frame(Vec::new());
        let before = (window.repos().marked.clone(), window.repos().selected.clone(), window.repos().list_filter.clone());
        // (Space is not among them: it presses Hide, which has the focus.)
        window.typed(Key::D, "d");
        window.typed(Key::M, "m");
        window.typed(Key::U, "u");
        window.typed(Key::Slash, "/");
        window.key(Key::ArrowDown);
        window.key(Key::Delete);
        assert!(window.shows(Which::Progress), "{}", window.repos().status);
        assert_eq!((window.repos().marked.clone(), window.repos().selected.clone(), window.repos().list_filter.clone()), before);
        assert!(window.repos().queue.is_empty() && window.job().running());
    }

    #[test]
    fn a_long_summary_leaves_the_tasks_and_the_output_their_room_in_the_smallest_window() {
        // An update of a hundred that all failed: the core's summary names every one of them.
        let names: Vec<String> = (0..100).map(|index| format!("repository-{index:03}")).collect();
        let mut job = Job::new("Updating 100 repositories", names.clone(), 0);
        for index in 0..names.len() {
            job.on(devassist_core::task::job::JobEvent::Start(index));
            job.on(devassist_core::task::job::JobEvent::Failed(index, "could not reach the origin".to_owned()));
        }
        job.finish(Err(format!("Updated 0, 100 failed: {}", names.join(", "))), false);
        let mut window = Window::new(session_with(job));
        window.size = MIN_WINDOW;
        window.frame(Vec::new());
        let places = parts(&window);
        assert!(places.tasks.height() >= TASK_HEIGHT, "the tasks are squeezed to {}", places.tasks.height());
        assert!(output_rows(places.output.height()) >= 3, "the output is squeezed to {}", places.output.height());
        assert!(places.header.height() < places.pane.height() / 3.0, "the summary takes {places:?}");
    }

    /// The collection the tests' fetch of forks goes into: the demo's api-fork.
    fn into() -> PathBuf {
        PathBuf::from(crate::demo::CODE_DIR).join("work").join("api-fork")
    }

    /// The lines of a fetch of forks of 38 that has fetched 24, in the core's words; with `paused`, the drawing's pause
    /// after a timeout, 12 seconds left.
    fn fetched(paused: bool) -> Vec<(String, bool)> {
        let mut lines = vec![(forklines::total(38, &into()), false), (forklines::fetching(24, 38), true)];
        if paused {
            lines.extend([(forklines::paused("The fetch timed out", 30), false), (forklines::countdown(12), true)]);
        }
        lines
    }

    /// The drawing's sentence under the title for the fetch into `folder`.
    fn into_line(folder: &str) -> String {
        format!("Into {folder}. What the checkout has already is taken from disk, so only what the forks added is downloaded.")
    }

    /// The texts the dialog drew inside `rect` in the last frame: those from its title on, not the table's under it.
    fn texts_in(window: &Window, rect: Rect) -> Vec<String> {
        let title = window.texts.iter().position(|(words, ..)| *words == window.job().title).expect("no title");
        window.texts[title..].iter().filter(|(_, at, _)| rect.contains(at.center())).map(|(words, ..)| words.clone()).collect()
    }

    /// The bars filled with the progress colour inside `area` in the last frame: the dialog's, not the table's under it.
    fn filled_bars(window: &Window, area: Rect) -> Vec<Rect> {
        let progress = crate::theme::palette(crate::theme::Mode::Light).progress;
        window.fills.iter().filter(|(rect, fill)| *fill == progress && area.contains_rect(*rect)).map(|(rect, _)| *rect).collect()
    }

    #[test]
    fn a_fetch_of_forks_counts_them_in_one_bar() {
        let mut window = Window::new(fetch_session(&fetched(false)));
        window.frame(Vec::new());
        assert!(window.shows(Which::Progress));
        let places = parts(&window);
        assert!((places.pane.width() - FETCH_WIDTH).abs() < 1e-3, "{places:?}");
        let count = places.count.expect("no count");
        assert!(places.header.bottom() <= count.top() && count.bottom() <= places.output.top(), "{places:?}");
        // One repository: the count stands in the task list's place, as drawn.
        assert!(places.tasks.height().abs() < 1e-3, "{places:?}");
        assert_eq!(texts_in(&window, count), ["24 of 38 forks, 8 at a time"]);
        // One bar, the progress dialog's, filled 24 of 38 of its 568 points.
        let bars = filled_bars(&window, count);
        assert_eq!(bars.len(), 1, "{bars:?}");
        let track = count.width() - 2.0 * COUNT_PAD;
        assert!((track - 568.0).abs() < 1e-3);
        assert!((bars[0].width() - (track * 24.0 / 38.0).round()).abs() < 1e-3, "{bars:?}");
        assert!(count.contains_rect(bars[0]));
        // The line under the title says where they go.
        let line = into_line(&into().display().to_string());
        assert!(window.texts.iter().any(|(words, ..)| *words == line), "{:?}", window.texts);
        assert_eq!(window.said(), ["Cancel", "Hide"]);

        // A run that ends keeps its last numbers.
        window.session.repos_mut().unwrap().job.as_mut().unwrap().finish(Ok("Updated the forks of api.".to_owned()), false);
        window.frame(Vec::new());
        let ended = parts(&window);
        assert_eq!(ended.count, Some(count));
        assert_eq!(texts_in(&window, count), ["24 of 38 forks, 8 at a time"]);
        assert_eq!(window.said(), ["Close"]);
        // Closed and shown again later, it still says the run's last count.
        window.press("Close");
        window.session.repos_mut().unwrap().show_job();
        window.frame(Vec::new());
        window.frame(Vec::new());
        assert!(window.open() && parts(&window).count == Some(count));
        assert_eq!(texts_in(&window, count), ["24 of 38 forks, 8 at a time"]);
    }

    #[test]
    fn a_pause_is_said_under_the_bar_and_goes_when_the_fetch_goes_on() {
        let mut window = Window::new(fetch_session(&fetched(true)));
        window.frame(Vec::new());
        let places = parts(&window);
        let count = places.count.expect("no count");
        let pause = "The fetch timed out. Paused, going on in 0:12.";
        let icon = assets::icon(Icon::Pause).to_string();
        assert_eq!(texts_in(&window, count), ["24 of 38 forks, 8 at a time".to_owned(), icon.clone(), pause.to_owned()]);
        let bar = filled_bars(&window, count)[0];
        let said = window.texts.iter().find(|(words, ..)| words == pause).unwrap().1;
        assert!(said.top() >= bar.bottom(), "the pause is under the bar");
        // The pause goes on: its line goes, and the count is as tall as it was without it.
        window.session.repos_mut().unwrap().on_msg(Msg::Job(JobEvent::Line(forklines::going_on(), false)));
        window.frame(Vec::new());
        let without = parts(&window).count.expect("no count");
        assert_eq!(texts_in(&window, without), ["24 of 38 forks, 8 at a time"]);
        assert!(without.height() < count.height());
        let plain = Window::new(fetch_session(&fetched(false)));
        let mut plain = plain;
        plain.frame(Vec::new());
        assert!((parts(&plain).count.unwrap().height() - without.height()).abs() < 1e-3);
        assert!(window.buttons().iter().all(|(place, _)| parts(&window).pane.contains_rect(*place)));
    }

    #[test]
    fn another_run_keeps_the_plain_progress_dialog() {
        let mut window = Window::new(session_with(run(&["api", "web"], 3)));
        window.frame(Vec::new());
        let places = parts(&window);
        assert_eq!(places.count, None);
        let job = window.job();
        let header = header_height(&window, &job.title, &job.summary().to_string());
        assert_eq!(places, progress_places(super::super::testing::window(), header, 2), "the dialog as it was");
        assert!(window.texts.iter().any(|(words, ..)| *words == job.summary().to_string()));
        assert_eq!(filled_bars(&window, places.tasks).len(), 1, "the running task's bar alone");
    }

    #[test]
    fn the_count_and_the_buttons_stay_in_view_at_the_smallest_window() {
        let mut lines = fetched(false);
        lines.extend((0..40).map(|fork| (format!("Fetching owner-{fork}/api."), false)));
        lines.extend(fetched(true).into_iter().skip(2));
        for size in [MIN_WINDOW, [MIN_WINDOW[0], 400.0]] {
            let mut window = Window::new(fetch_session(&lines));
            window.size = size;
            window.frame(Vec::new());
            let places = parts(&window);
            let whole = Rect::from_min_size(Pos2::ZERO, vec2(size[0], size[1]));
            assert!(whole.contains_rect(places.pane), "{size:?}: {places:?}");
            let count = places.count.expect("no count");
            for part in [places.header, count, places.output, places.buttons] {
                assert!(places.pane.contains_rect(part), "{size:?}: {part:?} leaves {:?}", places.pane);
            }
            assert!((places.buttons.height() - BUTTON_HEIGHT).abs() < 1e-3, "{size:?}: {places:?}");
            assert!(count.bottom() <= places.output.top() && places.output.bottom() <= places.buttons.top(), "{size:?}: {places:?}");
            // The whole count, its pause too; the output gives up its lines first.
            assert_eq!(texts_in(&window, count).len(), 3, "{size:?}: {:?}", texts_in(&window, count));
            assert!(output_rows(places.output.height()) >= 1, "{size:?}: {places:?}");
            assert!(window.buttons().iter().all(|(place, _)| places.pane.contains_rect(*place)), "{size:?}");
            window.press("Hide");
            assert!(!window.open(), "{size:?}: Hide was out of reach");
        }
    }

    #[test]
    fn a_long_folder_is_cut_from_its_left_and_shown_whole_on_hover() {
        let deep: PathBuf = (0..12).fold(PathBuf::from(crate::demo::CODE_DIR), |path, at| path.join(format!("a-rather-long-folder-{at}")));
        let into = deep.join("api-fork");
        let mut window = Window::new(fetch_session(&[(forklines::total(38, &into), false)]));
        window.frame(Vec::new());
        let full = into_line(&into.display().to_string());
        let header = parts(&window).header;
        let (line, at, _) = window.texts.iter().find(|(words, ..)| words.starts_with("Into ")).cloned().expect("no line under the title");
        assert_ne!(line, full, "the folder is not cut");
        assert!(
            line.starts_with("Into …")
                && line.ends_with("api-fork. What the checkout has already is taken from disk, so only what the forks added is downloaded."),
            "{line}"
        );
        assert!(at.height() < 3.0 * TEXT * crate::theme::HEADER_LINE_HEIGHT - 1.0, "more than two lines: {at:?}");
        assert!(header.contains_rect(at));
        // On hover, the whole folder.
        let folder = into.display().to_string();
        window.frame_at(vec![Event::PointerMoved(at.center())], Some(10.0));
        for step in 1..=10 {
            window.frame_at(Vec::new(), Some(10.0 + 0.2 * f64::from(step)));
        }
        assert!(window.texts.iter().any(|(words, ..)| *words == folder), "no hover text with the whole folder");
    }

    #[test]
    fn a_fetch_that_ends_while_hidden_shows_its_last_count_when_shown_again() {
        use devassist_core::repos::state::testing;
        let mut window = Window::new(fetch_session(&fetched(false)));
        window.frame(Vec::new());
        window.press("Hide");
        assert!(!window.open());
        // Hidden, it counts on, pauses, and ends; no frame draws the dialog meanwhile.
        let repos = window.session.repos_mut().unwrap();
        repos.on_msg(Msg::Job(JobEvent::Line(forklines::fetching(37, 38), true)));
        repos.on_msg(Msg::Job(JobEvent::Line(forklines::paused("The fetch timed out", 30), false)));
        testing::fork_job_end(repos);
        window.frame(Vec::new());
        window.typed(Key::L, "l");
        window.frame(Vec::new());
        assert!(window.open() && !window.job().running());
        let count = parts(&window).count.expect("the ended fetch lost its count");
        assert_eq!(texts_in(&window, count), ["37 of 38 forks, 8 at a time"], "an old count, or a pause");
        assert!(window.texts.iter().any(|(words, ..)| *words == into_line(&into().display().to_string())));
        assert_eq!(window.said(), ["Close"]);
    }

    #[test]
    fn a_count_belongs_to_its_own_run() {
        use devassist_core::repos::state::testing;
        let mut window = Window::new(fetch_session(&fetched(false)));
        window.frame(Vec::new());
        assert!(parts(&window).count.is_some());
        // The fetch ends; a queued update starts in the same open dialog.
        window.session.repos_mut().unwrap().job.as_mut().unwrap().finish(Ok("Updated the forks of api.".to_owned()), false);
        window.frame(Vec::new());
        assert!(parts(&window).count.is_some(), "the ended fetch keeps its count");
        testing::start_run(window.session.repos_mut().unwrap(), run(&["web"], 3));
        window.frame(Vec::new());
        assert!(window.shows(Which::Progress));
        let plain = |window: &Window| {
            let places = parts(window);
            let summary = window.job().summary().to_string();
            assert_eq!(places.count, None, "the update shows the fetch's count");
            assert!((places.pane.width() - PROGRESS_WIDTH).abs() < 1e-3);
            assert!(window.texts.iter().any(|(words, ..)| *words == summary), "not the update's own line");
            assert!(!window.texts.iter().any(|(words, ..)| words.starts_with("Into ")), "the fetch's folder line stayed");
        };
        plain(&window);
        // And once it has ended, failed.
        window.session.repos_mut().unwrap().job.as_mut().unwrap().finish(Err("Updated 0, 1 failed: web".to_owned()), false);
        window.frame(Vec::new());
        plain(&window);
    }

    #[test]
    fn a_run_of_several_keeps_its_count_between_repositories() {
        use devassist_core::repos::state::testing;
        let mut window = Window::new(super::super::testing::fetch_session_of(&["api", "web"], &fetched(false)));
        window.frame(Vec::new());
        let count = parts(&window).count.expect("no count");
        assert!(parts(&window).tasks.height() > 0.0, "a run of several keeps its task list");
        assert_eq!(texts_in(&window, count), ["24 of 38 forks, 8 at a time"]);
        let api = into_line(&into().display().to_string());
        // web starts: until it says its total, api's count and folder stay.
        testing::fork_job_next(window.session.repos_mut().unwrap(), &[]);
        window.frame(Vec::new());
        let still = parts(&window).count.expect("the count dropped out between repositories");
        assert_eq!(still, count, "the dialog moved");
        assert_eq!(texts_in(&window, still), ["24 of 38 forks, 8 at a time"]);
        assert!(window.texts.iter().any(|(words, ..)| *words == api));
        // web's total arrives: its count and folder.
        let web = into().with_file_name("web-fork");
        let total = forklines::total(3, &web);
        testing::fork_job_next(window.session.repos_mut().unwrap(), &[(total.as_str(), false)]);
        window.frame(Vec::new());
        let count = parts(&window).count.expect("no count");
        assert_eq!(texts_in(&window, count), ["0 of 3 forks, 3 at a time"]);
        assert!(window.texts.iter().any(|(words, ..)| *words == into_line(&web.display().to_string())));
    }

    #[test]
    fn a_kept_count_shows_no_pause_the_fetch_no_longer_reports() {
        use devassist_core::repos::state::testing;
        let height_without = {
            let mut plain = Window::new(super::super::testing::fetch_session_of(&["api", "web"], &fetched(false)));
            plain.frame(Vec::new());
            parts(&plain).count.unwrap().height()
        };
        // A run of two: api paused when last drawn, then api ends and web has said nothing yet.
        let mut window = Window::new(super::super::testing::fetch_session_of(&["api", "web"], &fetched(true)));
        window.frame(Vec::new());
        let count = parts(&window).count.unwrap();
        assert_eq!(texts_in(&window, count).len(), 3, "the pause is not drawn");
        testing::fork_job_next(window.session.repos_mut().unwrap(), &[]);
        window.frame(Vec::new());
        let between = parts(&window).count.expect("the count dropped out");
        assert_eq!(texts_in(&window, between), ["24 of 38 forks, 8 at a time"], "an old pause is shown");
        assert!((between.height() - height_without).abs() < 1e-3, "the pane keeps the old pause's room");
        // A single fetch that ends right after a pause: its last count, no pause.
        let mut window = Window::new(fetch_session(&fetched(true)));
        window.frame(Vec::new());
        testing::fork_job_end(window.session.repos_mut().unwrap());
        window.frame(Vec::new());
        assert!(!window.job().running());
        let ended = parts(&window).count.expect("the finished dialog lost its count");
        assert_eq!(texts_in(&window, ended), ["24 of 38 forks, 8 at a time"]);
        assert_eq!(window.said(), ["Close"]);
    }

    #[test]
    fn the_last_task_of_a_run_of_several_keeps_its_count_when_the_run_ends() {
        use devassist_core::repos::state::testing;
        let mut window = Window::new(super::super::testing::fetch_session_of(&["api", "web"], &fetched(false)));
        window.frame(Vec::new());
        let web = forklines::total(3, &into().with_file_name("web-fork"));
        let done = forklines::fetching(2, 3);
        testing::fork_job_next(window.session.repos_mut().unwrap(), &[(web.as_str(), false), (done.as_str(), true)]);
        window.frame(Vec::new());
        testing::fork_job_end(window.session.repos_mut().unwrap());
        window.frame(Vec::new());
        assert!(!window.job().running());
        let count = parts(&window).count.expect("the finished dialog lost its count");
        assert_eq!(texts_in(&window, count), ["2 of 3 forks, 3 at a time"]);
    }

    #[test]
    fn a_folder_with_no_room_is_named_the_forks_folder() {
        let folder = (0..12).fold(PathBuf::from(crate::demo::CODE_DIR), |path, at| path.join(format!("folder-{at}"))).join("api-fork");
        let mut said = String::new();
        let input = RawInput { screen_rect: Some(window()), ..Default::default() };
        // So narrow that the sentence alone takes its two lines.
        context().run_ui(input, |ui| said = super::into_line(ui.painter(), &folder.display().to_string(), 200.0, 0)).drop_without_applying_deltas();
        assert_eq!(said, into_line("the forks folder"));
    }

    #[test]
    fn four_repositories_a_count_a_pause_and_forty_lines_fit_the_smallest_window() {
        let mut lines = fetched(false);
        lines.extend((0..40).map(|fork| (format!("Fetching owner-{fork}/api."), false)));
        lines.extend(fetched(true).into_iter().skip(2));
        let mut window = Window::new(super::super::testing::fetch_session_of(&["api", "web", "docs", "notes"], &lines));
        window.size = MIN_WINDOW;
        window.frame(Vec::new());
        let places = parts(&window);
        let whole = Rect::from_min_size(Pos2::ZERO, vec2(MIN_WINDOW[0], MIN_WINDOW[1]));
        assert!(whole.contains_rect(places.pane), "{places:?}");
        let count = places.count.expect("no count");
        let parts_in_order = [places.header, places.tasks, count, places.output, places.buttons];
        for part in parts_in_order {
            assert!(places.pane.contains_rect(part), "{part:?} leaves {:?}", places.pane);
        }
        for pair in parts_in_order.windows(2) {
            assert!(pair[0].bottom() <= pair[1].top() + 1e-3, "{:?} overlaps {:?}", pair[0], pair[1]);
        }
        assert!(places.tasks.height() >= TASK_HEIGHT && (places.buttons.height() - BUTTON_HEIGHT).abs() < 1e-3, "{places:?}");
        assert_eq!(texts_in(&window, count).len(), 3, "{:?}", texts_in(&window, count));
        assert!(output_rows(places.output.height()) >= 1, "{places:?}");
        // The output still scrolls back.
        window.frame(vec![Event::PointerMoved(places.output.center())]);
        for _ in 0..10 {
            window.frame(vec![wheel(60.0)]);
        }
        assert!(window.job().scroll > 0, "the output did not scroll");
        assert!(window.buttons().iter().all(|(place, _)| parts(&window).pane.contains_rect(*place)));
    }

    #[test]
    fn a_dialog_that_goes_gives_the_screen_its_keys_in_the_next_frame_at_once() {
        let mut window = Window::new(session_with(run(&["api", "web"], 3)));
        let mut asked = Vec::new();
        for _ in 0..10 {
            window.frame(Vec::new());
            asked.push(window.repaint);
        }
        assert!(window.open() && !window.repaint, "an open dialog over a held run asks for no frames: {asked:?}");
        window.frame(vec![Event::Key { key: Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }]);
        assert!(window.repos().mode == CoreMode::List);
        assert!(window.repaint, "the frame that hid it asks for the next at once");
    }

    #[test]
    fn an_open_dialog_over_a_held_run_asks_for_no_frames_with_motion_on_once_it_has_opened() {
        let mut window = Window::new(session_with(run(&["api", "web"], 3)));
        crate::motion::set_on(&window.ctx, true);
        let mut time = 0.0;
        let mut asked = Vec::new();
        while time <= f64::from(crate::theme::MOTION_OPEN) {
            window.frame_at(Vec::new(), Some(time));
            asked.push(window.repaint);
            time += 0.02;
        }
        assert!(asked[0], "its opening asks for frames");
        for _ in 0..3 {
            time += 0.1;
            window.frame_at(Vec::new(), Some(time));
            asked.push(window.repaint);
        }
        assert!(window.open() && !window.repaint, "an open dialog over a held run asks for no frames once it has opened: {asked:?}");
    }

    #[test]
    fn a_bar_eases_up_as_its_steps_advance_drops_at_once_and_is_its_fill_once_its_run_ends() {
        let half = f64::from(MOTION_GLIDE) / 2.0;
        let mut moving = crate::widgets::tests::moving();
        let run = |stamp: u64| (Id::unique("test-bar"), stamp);
        let mut fill = |after: f64, id: (Id, u64), share: Option<f64>, going: bool| moving.frame(after, |ui| eased(ui.ctx(), id, share, going));
        // First sight: its fill at once.
        assert_eq!(fill(0.0, run(1), Some(0.25), true), Some(0.25));
        // A step on (Steps 1 of 4 to 2 of 4): where it was, halfway on its way, then the new fill exactly.
        assert_eq!(fill(0.0, run(1), Some(0.5), true), Some(0.25));
        let midway = fill(half, run(1), Some(0.5), true).unwrap();
        assert!(0.25 < midway && midway < 0.5, "{midway}");
        assert_eq!(fill(half, run(1), Some(0.5), true), Some(0.5));
        // On its way to more, it never goes back below where it is.
        assert_eq!(fill(0.0, run(1), Some(0.75), true), Some(0.5));
        let mut last = 0.5;
        for _ in 0..5 {
            let now = fill(f64::from(MOTION_GLIDE) / 6.0, run(1), Some(0.75), true).unwrap();
            assert!(now >= last, "{now} after {last}");
            last = now;
        }
        // Steps that start over (0 of 3): there at once, not running back.
        assert_eq!(fill(half, run(1), Some(0.0), true), Some(0.0));
        assert_eq!(fill(0.01, run(1), Some(0.0), true), Some(0.0));
        // Midway to more, the run ends: the bar is its last fill in that very frame.
        fill(0.01, run(1), Some(0.5), true);
        assert_eq!(fill(0.01, run(1), Some(1.0), false), Some(1.0), "full in the frame the run ended");
        // A new run starts afresh: its first fill at once.
        assert_eq!(fill(0.01, run(2), Some(0.1), true), Some(0.1));
        assert_eq!(fill(0.01, run(2), None, true), None, "a fill not known stays not known");
        fill(0.3, run(2), Some(0.1), true);
        fill(0.1, run(2), Some(0.1), true);
        assert!(!moving.repaint, "a bar at rest asks for no frame");
        // With motion off a new fill is there at once.
        crate::motion::set_on(&moving.ctx, false);
        assert_eq!(moving.frame(0.01, |ui| eased(ui.ctx(), run(2), Some(0.9), true)), Some(0.9));
    }

    #[test]
    fn a_running_tasks_bar_eases_to_its_next_step_in_the_dialog() {
        let mut job = run(&["api", "web"], 3);
        job.on(JobEvent::Steps(1, 4));
        let mut window = Window::new(session_with(job));
        crate::motion::set_on(&window.ctx, true);
        let mut time = 0.0;
        let mut width = |window: &mut Window, after: f64| {
            time += after;
            window.frame_at(Vec::new(), Some(time));
            let bars = filled_bars(window, parts(window).tasks);
            assert_eq!(bars.len(), 1, "{bars:?}");
            bars[0].width()
        };
        // The dialog's first frame: it fades in from nothing (its bar is drawn, at opacity 0), so its fill is read
        // the moment the dialog is solid (it still springs to its size: the bar is read at the dialog's scale), before
        // a glide could have ended: a bar seen first is at its fill at once.
        window.frame_at(Vec::new(), Some(0.0));
        let solid = f64::from(crate::theme::MOTION_OPEN * crate::theme::OPEN_FADE_SHARE) + 0.001;
        let first = width(&mut window, solid);
        assert!(solid < f64::from(MOTION_GLIDE));
        let scale = crate::overlay::shown(&window.ctx, crate::dialogs::part_id(Which::Progress)).expect("not shown").scale;
        assert!((first / scale - (TASK_BAR * 0.25).round()).abs() < 1e-3, "{first} at the scale {scale}");
        // Once it has opened, at its size.
        let first = width(&mut window, f64::from(crate::theme::MOTION_OPEN));
        assert!((first - (TASK_BAR * 0.25).round()).abs() < 1e-3, "{first}");
        let quarter = width(&mut window, 0.5);
        assert!((quarter - (TASK_BAR * 0.25).round()).abs() < 1e-3, "{quarter}");
        window.session.repos_mut().unwrap().job.as_mut().unwrap().on(JobEvent::Steps(3, 4));
        assert!((width(&mut window, 0.01) - quarter).abs() < 1e-3, "where it was");
        let midway = width(&mut window, f64::from(MOTION_GLIDE) / 2.0);
        assert!(quarter < midway && midway < (TASK_BAR * 0.75).round(), "halfway: {midway}");
        assert!((width(&mut window, f64::from(MOTION_GLIDE)) - (TASK_BAR * 0.75).round()).abs() < 1e-3);
    }

    /// One frame of a run of the dialog `window`, `after` seconds on: where the pause's words were painted and in what
    /// colour, the glass wanted, and whether a frame was asked for.
    type Seen = (Option<(Pos2, egui::Color32)>, Vec<crate::baker::Want>, bool);

    /// A fetch's dialog opened and at rest (motion on when `motion`, its glass baked), then the fetch pauses; gives each
    /// frame from the pause on, `afters` seconds apart, and how many panes were baked from the dialog's first frame on.
    fn a_fetch_that_pauses(motion: bool, afters: &[f64]) -> (Window, Vec<Seen>, u64) {
        let pause = "The fetch timed out. Paused, going on in 0:12.";
        let mut window = Window::new(fetch_session(&fetched(false)));
        crate::motion::set_on(&window.ctx, motion);
        window.baker = Some(crate::baker::Baker::new());
        let before = crate::baker::bakes();
        let mut time = 10.0;
        // Its first frame bakes its glass, so its opening's time starts with the second.
        for after in [0.0, 0.01, f64::from(crate::theme::MOTION_OPEN) + 0.05, 0.1] {
            time += after;
            window.frame_at(Vec::new(), Some(time));
        }
        assert!(window.shows(Which::Progress) && window.ink(pause).is_none());
        let repos = window.session.repos_mut().unwrap();
        for (line, progress) in &fetched(true)[2..] {
            repos.on_msg(Msg::Job(JobEvent::Line(line.clone(), *progress)));
        }
        let mut seen = Vec::new();
        for after in afters {
            time += after;
            window.frame_at(Vec::new(), Some(time));
            seen.push((window.ink(pause), window.wanted.clone(), window.repaint));
        }
        (window, seen, crate::baker::bakes() - before)
    }

    #[test]
    fn a_pause_that_comes_drops_into_place_while_the_dialog_grows_at_once_and_bakes_as_without_motion() {
        let arrive = f64::from(crate::theme::MOTION_ARRIVE);
        let afters = [0.01, arrive / 2.0, arrive / 2.0 + 0.001, 0.1, 0.1];
        let (_, still, still_bakes) = a_fetch_that_pauses(false, &afters);
        let (_, moving, moving_bakes) = a_fetch_that_pauses(true, &afters);
        assert_eq!(moving_bakes, still_bakes, "motion baked more glass");
        assert!(still_bakes >= 2, "the dialog's glass was baked as it opened and as it grew: {still_bakes}");
        let (rest, ink) = still[0].0.expect("no pause drawn");
        for (frame, (still, moving)) in still.iter().zip(&moving).enumerate() {
            // The dialog's glass is its final, taller one from the pause's first frame on, as without motion.
            assert_eq!(moving.1, still.1, "frame {frame}: the glass wanted");
            assert_eq!(still.0, Some((rest, ink)), "frame {frame}: without motion the pause is at once");
            assert!(!still.2 || frame == 0, "frame {frame}: without motion a frame was asked for");
        }
        // With motion: from nothing and the slide above its place, on its way, then exactly there; then no frame.
        let at = |frame: usize| moving[frame].0.unwrap();
        assert_eq!(at(0).0, rest - vec2(0.0, crate::theme::ARRIVE_SLIDE));
        assert_eq!(at(0).1.a(), 0, "{:?}", at(0).1);
        assert!(moving[0].2, "an arrival asks for frames");
        let (midway, colour) = at(1);
        assert!((midway.x - rest.x).abs() < 1e-3 && rest.y - crate::theme::ARRIVE_SLIDE < midway.y && midway.y < rest.y, "{midway:?} for {rest:?}");
        assert!(0 < colour.a() && colour.a() < ink.a(), "{colour:?} for {ink:?}");
        assert_eq!(at(2), (rest, ink), "not whole once its time is over");
        assert!(!moving[4].2, "a pause at rest asks for frames");
    }

    #[test]
    fn a_click_on_hide_while_the_pause_comes_hides_the_run() {
        let (mut window, seen, _) = a_fetch_that_pauses(true, &[0.01]);
        assert_eq!(seen[0].0.unwrap().1.a(), 0, "the pause has only begun to come");
        // Hide stands lower now: the dialog grew by the pause's line at once.
        let (hide, _) = window.buttons().into_iter().find(|(_, words)| words == "Hide").unwrap();
        window.click(hide.center());
        assert!(!window.open(), "the click on Hide's new place missed it");
        assert!(window.repos().job.is_some(), "hiding ended the run");
    }

    #[test]
    fn a_dialog_shown_again_over_a_pause_that_came_while_it_was_hidden_brings_the_pause_with_it() {
        let pause = "The fetch timed out. Paused, going on in 0:12.";
        let words = "24 of 38 forks, 8 at a time";
        let mut window = Window::new(fetch_session(&fetched(false)));
        crate::motion::set_on(&window.ctx, true);
        let mut time = 10.0;
        for after in [0.0, 0.3, 0.1] {
            time += after;
            window.frame_at(Vec::new(), Some(time));
        }
        // Hidden, with no pause shown; the fetch pauses while no frame draws the dialog; shown again.
        window.session.repos_mut().unwrap().hide_job();
        for after in [0.1, 0.1] {
            time += after;
            window.frame_at(Vec::new(), Some(time));
        }
        assert!(!window.open());
        let repos = window.session.repos_mut().unwrap();
        for (line, progress) in &fetched(true)[2..] {
            repos.on_msg(Msg::Job(JobEvent::Line(line.clone(), *progress)));
        }
        repos.show_job();
        let mut seen = Vec::new();
        for after in [0.1, 0.01, 0.06, 0.5] {
            time += after;
            window.frame_at(Vec::new(), Some(time));
            seen.push((window.ink(pause), window.ink(words)));
        }
        // The pause stands where the dialog puts it as it opens: its place against the count's words is the resting
        // one, as large as the dialog is drawn, and it is as opaque as they are.
        let (rest_pause, rest_words) = (seen[3].0.unwrap().0, seen[3].1.unwrap().0);
        let rest = rest_pause - rest_words;
        for (frame, (pause, words)) in seen.iter().enumerate().take(3) {
            let ((pause, pause_ink), (words, words_ink)) = (pause.unwrap(), words.unwrap());
            let now = pause - words;
            let scale = now.x / rest.x;
            assert!((now.y - rest.y * scale).abs() < 0.5, "frame {frame}: the pause is {now:?} from the count, not {rest:?} at {scale}");
            assert_eq!(pause_ink.a(), words_ink.a(), "frame {frame}: the pause faded on its own");
        }
    }
}
