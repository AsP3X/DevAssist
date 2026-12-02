//! The Queue page: what runs and what waits, on one frosted panel (the panel's sheet, as the table's). Its head
//! ("Running now", "Cancel all") stays where it is while the list under it scrolls: the run that runs now, under it its
//! items (each with its name, its bar and its state, as the progress dialog lists its tasks, inset by the icon's
//! width), then every task that waits, in the order it starts. With nothing: [`NOTHING_QUEUED`] at the panel's centre.
//!
//! Only the lines in view are made: a line's height follows from its kind alone ([`Outline`], as the table's outline),
//! so where each line is needs none of them built, and the core is asked for the rows in view alone
//! (`Repos::running_at`). The wheel and the keys (Up, Down, Page Up, Page Down, Home, End) scroll it as the table's
//! wheel scrolls the table.
//!
//! Home's card of what runs and waits draws its head and its rows with this module's [`draw_head`], [`row_places`] and
//! [`draw_entry`]: one look for both.
//!
//! As the other screens: a [`Plan`] made before the bake ([`plan`]), then [`show`], which draws it and gives back what
//! its keys and presses asked ([`Command`]), for the window to do.

use std::ops::Range;

use devassist_core::repos::state::{Repos, RunState, Running, WAITS};
use egui::{Align2, Color32, Context, FontFamily, Id, Key, Modifiers, Painter, Pos2, Rect, Sense, Stroke, Ui, pos2, vec2};

use crate::assets::{self, Icon};
use crate::baker::Sheet;
use crate::dialogs::{Column, TaskColumns};
use crate::overlay;
use crate::session::Session;
use crate::shell::{self, Command, Layout};
use crate::table;
use crate::theme::{
    self, HAIRLINE, HOME_CANCEL_HEIGHT, HOME_CANCEL_PAD, HOME_RUN_BAR, HOME_RUN_BAR_LEAST, HOME_RUN_GAP, HOME_RUN_PAD, HOME_RUN_ROW, HOME_RUN_TITLE,
    HOME_RUN_WORDS_LEAST, HOME_RUNNING_HEAD, HOME_RUNNING_HEAD_PAD, HOVER_OPACITY, ICON, LINE_OPACITY, Mode, Palette, QUEUE_ITEM_INSET,
    QUEUE_KEY_STEP, SPINNER_FRAME, TASK_HEIGHT, TEXT,
};
use crate::widgets::{self, draw_icon, font};

/// What the Queue page says when nothing runs and nothing waits: the window's own words (Home says the core's
/// `NOTHING_RUNS`).
pub const NOTHING_QUEUED: &str = "Nothing is running or waiting.";
/// The head of the list of what runs and waits, on Home and on the Queue page.
pub const RUNNING_NOW: &str = "Running now";
/// The head's button while something runs or waits.
pub const CANCEL_ALL: &str = "Cancel all";
/// The head's button, off, once the run was asked to stop.
pub const CANCELLING: &str = "Cancelling…";

/// What a line of the Queue page's list is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// The run that runs now: the first row of `Repos::running`.
    Run,
    /// The run's item at this place in its items.
    Item(usize),
    /// A task that waits: the row at this place of `Repos::running`.
    Waiting(usize),
}

impl Kind {
    /// The height of a line of this kind: a row of what runs and waits is as high as Home's, an item as the progress
    /// dialog's task row.
    #[must_use]
    pub fn height(self) -> f32 {
        match self {
            Kind::Run | Kind::Waiting(_) => HOME_RUN_ROW,
            Kind::Item(_) => TASK_HEIGHT,
        }
    }

    /// The row of `Repos::running` the line shows; none for an item, which the run's job shows.
    #[must_use]
    pub fn entry(self) -> Option<usize> {
        match self {
            Kind::Run => Some(0),
            Kind::Item(_) => None,
            Kind::Waiting(entry) => Some(entry),
        }
    }
}

/// The Queue page's list in outline: whether a run runs, how many items it has, how many tasks wait. Where each line
/// lies follows from it alone.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Outline {
    /// A run runs now.
    pub run: bool,
    /// How many items the run has (none without a run).
    pub items: usize,
    /// How many tasks wait.
    pub waiting: usize,
}

/// `count` as a length: exact up to 16,777,216, far past any list's length.
#[expect(clippy::cast_precision_loss, reason = "a count of lines, exact in f32 far beyond any queue")]
fn float(count: usize) -> f32 {
    count as f32
}

impl Outline {
    /// The outline of `repos`'s list, as the core counts it (`running_len`, `waiting_count`), without building a row.
    /// The first row is the run, or the work the core does without a job (which has no items, and the run that ended
    /// before it shows none of its own). A run of one item lists none: its row says what its item would.
    #[must_use]
    pub fn of(repos: &Repos) -> Outline {
        let waiting = repos.waiting_count();
        let run = repos.running_len() > waiting;
        let items = repos.job.as_ref().filter(|job| run && job.running()).map_or(0, |job| job.items.len());
        Outline { run, items: if items > 1 { items } else { 0 }, waiting }
    }

    /// How many lines there are.
    #[must_use]
    pub fn count(self) -> usize {
        usize::from(self.run) + self.items + self.waiting
    }

    /// The first line that waits.
    fn first_waiting(self) -> usize {
        usize::from(self.run) + self.items
    }

    /// The kind of the line at `index`.
    #[must_use]
    pub fn kind(self, index: usize) -> Kind {
        if self.run && index == 0 {
            Kind::Run
        } else if index < self.first_waiting() {
            Kind::Item(index - 1)
        } else {
            Kind::Waiting(index - self.first_waiting() + usize::from(self.run))
        }
    }

    /// The height of the run's line: none without a run.
    fn run_height(self) -> f32 {
        if self.run { HOME_RUN_ROW } else { 0.0 }
    }

    /// Where the line at `index` starts, from the list's top, unscrolled (the end of the list for `count()`).
    #[must_use]
    pub fn top(self, index: usize) -> f32 {
        if self.run && index == 0 {
            0.0
        } else if index < self.first_waiting() {
            self.run_height() + float(index - 1) * TASK_HEIGHT
        } else {
            self.run_height() + float(self.items) * TASK_HEIGHT + float(index - self.first_waiting()) * HOME_RUN_ROW
        }
    }

    /// How tall the whole list is.
    #[must_use]
    pub fn total(self) -> f32 {
        self.top(self.count())
    }

    /// The line at the height `y` from the list's top (the last line under its end, the first above its top); none in
    /// an empty list.
    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a whole, positive count of lines")]
    fn at(self, y: f32) -> Option<usize> {
        let last = self.count().checked_sub(1)?;
        let whole = |y: f32, height: f32| (y / height).floor().max(0.0) as usize;
        let mut y = y.max(0.0);
        if self.run && y < HOME_RUN_ROW {
            return Some(0);
        }
        y -= self.run_height();
        let items = float(self.items) * TASK_HEIGHT;
        let index = if y < items { usize::from(self.run) + whole(y, TASK_HEIGHT) } else { self.first_waiting() + whole(y - items, HOME_RUN_ROW) };
        Some(index.min(last))
    }

    /// The lines in view in `room` points with the list moved up by `scroll`: every line that reaches into the room.
    #[must_use]
    pub fn in_view(self, scroll: f32, room: f32) -> Range<usize> {
        let scroll = if scroll.is_finite() { scroll.max(0.0) } else { 0.0 };
        let (Some(first), Some(last)) = (self.at(scroll), self.at(scroll + room)) else { return 0..0 };
        if room <= 0.0 || scroll >= self.total() {
            return 0..0;
        }
        let end = if self.top(last) < scroll + room { last + 1 } else { last };
        first..end.max(first)
    }
}

/// The rows of `Repos::running` the lines `lines` of `outline` show: from the first's to the last's (the items show
/// none of them).
#[must_use]
pub fn entries_in(outline: Outline, lines: Range<usize>) -> Range<usize> {
    let mut entries = lines.filter_map(|index| outline.kind(index).entry());
    let Some(first) = entries.next() else { return 0..0 };
    first..entries.next_back().unwrap_or(first) + 1
}

/// Everything the Queue page draws, decided before it is drawn (and its glass baked).
#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    /// The panel: one frosted sheet.
    pub panel: Rect,
    /// The head at its top: "Running now" and "Cancel all"; it stays put while the list scrolls.
    pub head: Rect,
    /// The list's room, under the head.
    pub body: Rect,
    /// The list in outline.
    pub outline: Outline,
}

impl Plan {
    /// The line at `index` with the list moved up by `scroll`: across the body, at its place (which may lie outside
    /// the body).
    #[must_use]
    pub fn line(&self, index: usize, scroll: f32) -> Rect {
        let top = self.body.top() + self.outline.top(index) - scroll;
        Rect::from_min_size(pos2(self.body.left(), top), vec2(self.body.width(), self.outline.kind(index).height()))
    }
}

/// What the Queue page draws in `layout` for `session`.
#[must_use]
pub fn plan(layout: &Layout, session: &Session) -> Plan {
    places(layout.panel, session.repos().map_or_default(Outline::of))
}

/// Where the Queue page's parts lie in `panel` for the list `outline`: the head along the panel's top, the list's room
/// under it.
#[must_use]
pub fn places(panel: Rect, outline: Outline) -> Plan {
    let head = Rect::from_min_size(panel.min, vec2(panel.width(), HOME_RUNNING_HEAD.min(panel.height())));
    Plan { panel, head, body: Rect::from_min_max(pos2(panel.left(), head.bottom()), panel.max), outline }
}

/// The name the list's scroll is kept under between frames, with the run it was the list of (`Repos::job_stamp`).
fn scroll_id() -> Id {
    Id::unique("queue-scroll")
}

/// How far the Queue page's list is moved up, as it was last drawn.
#[cfg(test)]
#[must_use]
pub(crate) fn scroll(ctx: &Context) -> f32 {
    ctx.data(|data| data.get_temp::<(u64, f32)>(scroll_id())).map_or(0.0, |(_, scroll)| scroll)
}

/// How far the list of the run `run` is moved up, as it was last drawn: from the top when the list last drawn was
/// another run's.
fn scroll_of(ctx: &Context, run: u64) -> f32 {
    ctx.data(|data| data.get_temp::<(u64, f32)>(scroll_id())).filter(|(of, _)| *of == run).map_or(0.0, |(_, scroll)| scroll)
}

/// Draws the Queue page in `layout` from `plan` (from [`plan`] this frame) for `session` in `mode`, on `sheet`, the
/// panel's frosted sheet, and gives back what its keys and presses asked, in order: "Cancel all" stops everything; a
/// click on the run's row, `l` or a click on the status bar shows the run; a click on one of its items shows the run
/// on that item. The wheel over the list and the keys scroll it. Without `keys` (an overlay is open over the screen) it
/// hears no key and takes no press; nor does it take the rest of a double click whose first click closed an overlay,
/// nor a double click's second click (one press).
pub(crate) fn show(ui: &mut Ui, layout: &Layout, plan: &Plan, session: &Session, sheet: Option<&Sheet>, mode: Mode, keys: bool) -> Vec<Command> {
    let repos = session.repos();
    let mut asked = shell::run_asked(ui, layout.status, repos.is_some_and(|repos| repos.job.is_some()), keys);
    let second = ui.input(|input| {
        input.pointer.button_double_clicked(egui::PointerButton::Primary) || input.pointer.button_triple_clicked(egui::PointerButton::Primary)
    });
    let presses = keys && !overlay::stale_click(ui.ctx()) && !second;
    let palette = theme::palette(mode);
    shell::frosted_panel(ui, plan.panel, sheet);

    // The scroll: the wheel over the list, then the keys, held to the list. A new run's list starts at its top.
    let ctx = ui.ctx().clone();
    let run = repos.map_or(0, Repos::job_stamp);
    let mut scroll = scroll_of(&ctx, run);
    if ui.rect_contains_pointer(plan.body) {
        scroll -= ui.input(|input| input.smooth_scroll_delta().y);
    }
    if keys {
        scroll = scroll_keys(ui, scroll, plan.body.height(), plan.outline.total());
    }
    let scroll = table::held(scroll, plan.outline.total(), plan.body.height());
    if ctx.data(|data| data.get_temp::<(u64, f32)>(scroll_id())) != Some((run, scroll)) {
        ctx.data_mut(|data| data.insert_temp(scroll_id(), (run, scroll)));
    }

    // The head stays put.
    let painter = ui.painter().with_clip_rect(plan.panel.intersect(ui.clip_rect()));
    let cancelling = plan.outline.run && repos.and_then(|repos| repos.job.as_ref()).is_some_and(|job| job.cancelling);
    if draw_head(ui, &painter, plan.head, (plan.outline.count() > 0, cancelling), "queue", palette, presses) {
        asked.push(Command::CancelAll);
    }
    let line = Stroke::new(HAIRLINE, palette.on_glass.gamma_multiply(LINE_OPACITY));
    painter.hline(plan.head.x_range(), plan.head.bottom() - HAIRLINE / 2.0, line);
    match repos.filter(|_| plan.outline.count() > 0) {
        Some(repos) => asked.extend(draw_list(ui, plan, scroll, plan.outline.in_view(scroll, plan.body.height()), repos, palette, presses)),
        None => {
            painter.text(plan.panel.center(), Align2::CENTER_CENTER, NOTHING_QUEUED, font(TEXT, FontFamily::Proportional), palette.quiet);
        }
    }
    asked
}

/// The keys [`scroll_keys`] reads, with their words in Help (`crate::keys`). `l` is the shell's (`shell::KEYS`), listed
/// under "Everywhere".
pub(crate) const KEYS: [(&str, &str); 3] = [("Up Down", "scroll"), ("PgUp PgDn", "scroll a page"), ("Home End", "go to the top or the end")];

/// The scroll `scroll` after this frame's keys, also their repeats while held, in a list `total` points tall shown in
/// `room` points: Up and Down a row ([`QUEUE_KEY_STEP`]), Page Up and Page Down the room less a row, Home to the top
/// and End to the end. Only a key pressed without Ctrl, Alt or Cmd counts.
pub(crate) fn scroll_keys(ui: &Ui, scroll: f32, room: f32, total: f32) -> f32 {
    let page = (room - QUEUE_KEY_STEP).max(QUEUE_KEY_STEP);
    ui.input_mut(|input| {
        let mut scroll = scroll;
        for (key, step) in [(Key::ArrowDown, QUEUE_KEY_STEP), (Key::ArrowUp, -QUEUE_KEY_STEP), (Key::PageDown, page), (Key::PageUp, -page)] {
            let presses = input.count_and_consume_key(Modifiers::NONE, key);
            scroll += step * float(presses);
        }
        if input.count_and_consume_key(Modifiers::NONE, Key::Home) > 0 {
            scroll = 0.0;
        }
        if input.count_and_consume_key(Modifiers::NONE, Key::End) > 0 {
            scroll = total;
        }
        scroll
    })
}

/// Draws the lines `lines` of the Queue page's list of `plan`, moved up by `scroll`, for `repos`, cut to the list's
/// room, and gives back what their presses asked (`presses`: whether a press acts): a click on the run's row shows the
/// run, on one of its items the run on that item. Only the rows of `Repos::running` the lines show are made
/// ([`entries_in`]).
pub(crate) fn draw_list(ui: &mut Ui, plan: &Plan, scroll: f32, lines: Range<usize>, repos: &Repos, palette: Palette, presses: bool) -> Vec<Command> {
    let mut asked = Vec::new();
    let room = plan.body.intersect(ui.clip_rect());
    let painter = ui.painter().with_clip_rect(room);
    let outline = plan.outline;
    let run = repos.job_stamp();
    let entries = entries_in(outline, lines.clone());
    let rows = repos.running_at(entries.clone());
    let items = repos.job.as_ref().filter(|_| outline.items > 0).map_or(&[][..], |job| &job.items[..]);
    // An item stands in its run's row's columns: they follow from the width of the run's count.
    let count = if lines.clone().any(|index| matches!(outline.kind(index), Kind::Item(_))) {
        // The run's row is the first of those made when it is in view; else it alone is asked of the core.
        let fetched;
        let run_row = if entries.start == 0 && !entries.is_empty() {
            rows.first()
        } else {
            fetched = repos.running_at(0..1);
            fetched.first()
        };
        match run_row.map(|row| &row.state) {
            Some(RunState::Now { count, .. }) if !count.is_empty() => widgets::width(&painter, count, &font(TEXT, FontFamily::Proportional)),
            _ => 0.0,
        }
    } else {
        0.0
    };
    // The lines between rows, cut to the panel's round corners as the table's are.
    let line = palette.on_glass.gamma_multiply(LINE_OPACITY);
    let last = outline.count().saturating_sub(1);
    for index in lines.clone() {
        let row = plan.line(index, scroll);
        if index != last {
            let under = Rect::from_min_max(pos2(row.left(), row.bottom() - HAIRLINE), row.max).intersect(room);
            table::fill_inside(&painter, under, plan.panel, line);
        }
    }
    for index in lines {
        let row = plan.line(index, scroll);
        let shown = row.intersect(room);
        let kind = outline.kind(index);
        // Each press is named by the run: a press that began on a line of a run that has since ended is no click on
        // the next run's.
        let press_on = |ui: &mut Ui, id: Id| {
            let response = ui.interact(shown, id, Sense::CLICK).on_hover_cursor(egui::CursorIcon::PointingHand);
            let hover = widgets::hover_fill(&response, Color32::TRANSPARENT, palette.on_glass.gamma_multiply(HOVER_OPACITY));
            table::fill_inside(&painter, shown, plan.panel, hover);
            response.clicked() && presses
        };
        match kind {
            Kind::Run | Kind::Waiting(_) => {
                let Some(entry) = kind.entry().and_then(|at| rows.get(at.checked_sub(entries.start)?)) else { continue };
                if matches!(entry.state, RunState::Now { .. }) && press_on(ui, Id::unique(("queue-run-row", run))) {
                    asked.push(Command::ShowRun);
                }
                draw_entry(ui, &painter, row, (entry, run), "queue", palette);
            }
            Kind::Item(at) => {
                let Some(item) = items.get(at) else { continue };
                if press_on(ui, Id::unique(("queue-item", run, at))) {
                    asked.push(Command::ShowTask(at));
                }
                crate::dialogs::task_row(ui, &painter, item_columns(row, count), (item, run, at), "queue-task-bar", (palette, false));
            }
        }
    }
    asked
}

/// Where the parts of a row of what runs and waits lie in `row` with the count `count` points wide at its right end (0
/// for a waiting row, which has none): the icon's centre, the title ([`HOME_RUN_TITLE`] wide), the bar
/// ([`HOME_RUN_BAR`], none once it would be narrower than [`HOME_RUN_BAR_LEAST`]), the words, the count; and `after`,
/// all from the bar's start to the row's end (a waiting row's words). In a narrow row the bar gives way first, then the
/// title; the count keeps its whole width.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RowPlaces {
    /// The icon's centre.
    pub icon: Pos2,
    /// The title.
    pub title: Rect,
    /// The bar, when it has room.
    pub bar: Option<Rect>,
    /// The words of what runs.
    pub words: Rect,
    /// The count.
    pub count: Rect,
    /// From the bar's start to the row's end.
    pub after: Rect,
}

/// The places of a row of what runs and waits ([`RowPlaces`]).
#[must_use]
pub fn row_places(row: Rect, count: f32) -> RowPlaces {
    let (left, right, y) = (row.left() + HOME_RUN_PAD, row.right() - HOME_RUN_PAD, row.center().y);
    let band = |from: f32, to: f32| Rect::from_min_max(pos2(from, row.top()), pos2(to.max(from), row.bottom()));
    let icon = pos2(left + ICON / 2.0, y);
    let start = left + ICON + HOME_RUN_GAP;
    let count_left = right - count;
    let end = if count > 0.0 { count_left - HOME_RUN_GAP } else { right };
    let room = (end - start).max(0.0);
    let mut title = HOME_RUN_TITLE.min(room);
    let after = room - title - HOME_RUN_GAP;
    let bar = Some((after - HOME_RUN_GAP - HOME_RUN_WORDS_LEAST).min(HOME_RUN_BAR)).filter(|bar| *bar >= HOME_RUN_BAR_LEAST);
    if bar.is_none() && after < HOME_RUN_WORDS_LEAST {
        title = (room - HOME_RUN_GAP - HOME_RUN_WORDS_LEAST).clamp(0.0, HOME_RUN_TITLE);
    }
    let title_rect = band(start, start + title);
    let bar_left = title_rect.right() + HOME_RUN_GAP;
    let bar_rect = bar.map(|width| Rect::from_min_size(pos2(bar_left, y - theme::PROGRESS_HEIGHT / 2.0), vec2(width, theme::PROGRESS_HEIGHT)));
    let words_left = bar_rect.map_or(bar_left, |bar| bar.right() + HOME_RUN_GAP);
    RowPlaces { icon, title: title_rect, bar: bar_rect, words: band(words_left, end), count: band(count_left, right), after: band(bar_left, right) }
}

/// Where the parts of an item's row `row` lie under the run's row, whose count is `count` points wide: in the run row's
/// columns ([`row_places`]). Its name where the run's title is, in by [`QUEUE_ITEM_INSET`] (the icon's width) and as
/// much narrower; its bar under the run's bar, as long (none where the run's has no room); its state under the run's
/// words.
#[must_use]
pub(crate) fn item_columns(row: Rect, count: f32) -> TaskColumns {
    let places = row_places(row, count);
    TaskColumns {
        y: row.center().y,
        name: Column { left: places.title.left() + QUEUE_ITEM_INSET, width: (places.title.width() - QUEUE_ITEM_INSET).max(0.0) },
        bar: places.bar.map(|bar| Column { left: bar.left(), width: bar.width() }),
        state: Column { left: places.words.left(), width: places.words.width() },
    }
}

/// Draws the head of a list of what runs and waits at `head` with `painter`: [`RUNNING_NOW`], and, while something
/// runs or waits (`any`), the plain button [`CANCEL_ALL`]; once the run was asked to stop (`cancelling`) it reads
/// [`CANCELLING`] and is off. Its press is known by `scope` (the page that draws it). Says whether "Cancel all" was
/// pressed and a press acts (`presses`).
pub(crate) fn draw_head(
    ui: &mut Ui,
    painter: &Painter,
    head: Rect,
    (any, cancelling): (bool, bool),
    scope: &str,
    palette: Palette,
    presses: bool,
) -> bool {
    let medium = font(TEXT, assets::medium_family());
    let [head_left, head_right] = HOME_RUNNING_HEAD_PAD;
    painter.text(pos2(head.left() + head_left, head.center().y), Align2::LEFT_CENTER, RUNNING_NOW, medium, palette.on_glass);
    if !any {
        return false;
    }
    let words = if cancelling { CANCELLING } else { CANCEL_ALL };
    let width = widgets::plain_width(painter, words, HOME_CANCEL_PAD);
    let right = head.right() - head_right;
    let button =
        Rect::from_min_max(pos2(right - width, head.center().y - HOME_CANCEL_HEIGHT / 2.0), pos2(right, head.center().y + HOME_CANCEL_HEIGHT / 2.0));
    if cancelling {
        widgets::plain_off(ui, button, words, palette);
        false
    } else {
        widgets::plain(ui, button, words, palette, Id::unique((scope, "cancel-all"))) && presses
    }
}

/// Draws the row `entry` of what runs and waits at `row` with `painter` (its press and its hover are the caller's): the
/// run that runs now (the core's stamp `run`) with the turning loader, its title, its bar easing (known by `scope`, the
/// page that draws it), its words and its count; work without a job with the turning loader and its title alone; a
/// waiting task with the clock, its title and [`WAITS`].
pub(crate) fn draw_entry(ui: &Ui, painter: &Painter, row: Rect, (entry, run): (&Running, u64), scope: &str, palette: Palette) {
    let regular = font(TEXT, FontFamily::Proportional);
    let medium = font(TEXT, assets::medium_family());
    let y = row.center().y;
    match &entry.state {
        RunState::Now { fraction, words, count, .. } => {
            let count_width = if count.is_empty() { 0.0 } else { widgets::width(painter, count, &regular) };
            let places = row_places(row, count_width);
            widgets::spinner(painter, ui.input(|input| input.time), places.icon, ICON, palette.on_glass);
            ui.ctx().request_repaint_after(SPINNER_FRAME);
            let title = widgets::ellipsis(&entry.title, &medium, places.title.width(), ui);
            painter.text(pos2(places.title.left(), y), Align2::LEFT_CENTER, title, medium.clone(), palette.on_glass);
            if let Some(bar) = places.bar {
                let share = crate::dialogs::eased(ui.ctx(), (Id::unique((scope, "run-bar")), run), Some(f64::from(*fraction)), true);
                crate::dialogs::draw_bar(painter, bar.min, bar.width(), share, palette);
            }
            let said = widgets::ellipsis(words, &regular, places.words.width(), ui);
            painter.text(pos2(places.words.left(), y), Align2::LEFT_CENTER, said, regular.clone(), palette.on_glass);
            // A run of several has no count (its words say which of how many): nothing is drawn, no room is kept.
            if !count.is_empty() {
                painter.text(pos2(places.count.right(), y), Align2::RIGHT_CENTER, count, regular, palette.quiet);
            }
        }
        RunState::Working => {
            // No bar and no count: nothing says how far it is. Its title may use the whole row.
            let places = row_places(row, 0.0);
            widgets::spinner(painter, ui.input(|input| input.time), places.icon, ICON, palette.on_glass);
            ui.ctx().request_repaint_after(SPINNER_FRAME);
            let room = places.title.union(places.after);
            let title = widgets::ellipsis(&entry.title, &medium, room.width(), ui);
            painter.text(pos2(room.left(), y), Align2::LEFT_CENTER, title, medium, palette.on_glass);
        }
        RunState::Waiting => {
            let places = row_places(row, 0.0);
            draw_icon(painter, places.icon, Icon::Clock, ICON, palette.quiet);
            let title = widgets::ellipsis(&entry.title, &regular, places.title.width(), ui);
            painter.text(pos2(places.title.left(), y), Align2::LEFT_CENTER, title, regular.clone(), palette.on_glass);
            let waits = widgets::ellipsis(WAITS, &regular, places.after.width(), ui);
            painter.text(pos2(places.after.left(), y), Align2::LEFT_CENTER, waits, regular, palette.quiet);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A list of `run`, `items` and `waiting`, and every line's height in turn.
    fn heights(outline: Outline) -> Vec<f32> {
        (0..outline.count()).map(|index| outline.kind(index).height()).collect()
    }

    #[test]
    fn the_list_in_outline_is_the_run_its_items_and_what_waits() {
        // The run first, its items under it, then what waits, each row of `running` in order.
        let outline = Outline { run: true, items: 3, waiting: 2 };
        let kinds: Vec<Kind> = (0..outline.count()).map(|index| outline.kind(index)).collect();
        assert_eq!(kinds, [Kind::Run, Kind::Item(0), Kind::Item(1), Kind::Item(2), Kind::Waiting(1), Kind::Waiting(2)]);
        assert_eq!(kinds.iter().filter_map(|kind| kind.entry()).collect::<Vec<_>>(), [0, 1, 2]);
        // Without a run: what waits alone, from the first row.
        let waiting = Outline { run: false, items: 0, waiting: 2 };
        assert_eq!((0..2).map(|index| waiting.kind(index)).collect::<Vec<_>>(), [Kind::Waiting(0), Kind::Waiting(1)]);
        // Each line starts where the one above ends; the run and what waits are Home's rows, the items the dialog's.
        let mut top = 0.0;
        for (index, height) in heights(outline).into_iter().enumerate() {
            assert_eq!(outline.top(index), top, "line {index}");
            top += height;
        }
        assert_eq!(outline.total(), top);
        assert_eq!(outline.total(), 3.0 * HOME_RUN_ROW + 3.0 * TASK_HEIGHT);
        // The page: the head across the panel's top, the list under it.
        let panel = Rect::from_min_size(pos2(280.0, 60.0), vec2(1148.0, 800.0));
        let plan = places(panel, outline);
        assert_eq!((plan.head.top(), plan.head.height(), plan.body.top(), plan.body.bottom()), (60.0, HOME_RUNNING_HEAD, 104.0, 860.0));
        assert_eq!(plan.line(1, 0.0), Rect::from_min_size(pos2(280.0, 104.0 + HOME_RUN_ROW), vec2(1148.0, TASK_HEIGHT)));
        assert_eq!(plan.line(1, 30.0).top(), 104.0 + HOME_RUN_ROW - 30.0);
    }

    /// Whether no two of `rects` overlap.
    fn apart(rects: &[Rect]) -> bool {
        rects.iter().enumerate().all(|(index, a)| rects[index + 1..].iter().all(|b| !a.intersect(*b).is_positive()))
    }

    #[test]
    fn a_row_of_what_runs_and_waits_has_the_drawings_places_and_gives_way_in_a_narrow_window() {
        // Home's rows at the drawing's size: the bar where the drawing has it, the count at the row's end.
        let layout = crate::shell::layout(vec2(1440.0, 900.0), true, false);
        let home = crate::home_screen::places(layout.panel, 2);
        let row = row_places(home.rows[0], 70.0);
        assert_eq!(row.title.width(), HOME_RUN_TITLE);
        assert_eq!(row.bar.map(|bar| (bar.left(), bar.width())), Some((656.0, HOME_RUN_BAR)));
        assert_eq!(row.count.right(), layout.panel.right() - HOME_RUN_PAD);
        // A waiting row's words start where the bar does.
        assert_eq!(row_places(home.rows[1], 0.0).after.left(), 656.0);
        // In the smallest windows the row gives way: its count kept whole, the bar before the words, nothing over
        // another.
        for (size, sidebar) in [([960.0, 600.0], true), ([960.0, 600.0], false), ([560.0, 900.0], false)] {
            let home = crate::home_screen::places(crate::shell::layout(vec2(size[0], size[1]), sidebar, false).panel, 3);
            for count in [70.0, 140.0] {
                let row = row_places(home.rows[0], count);
                assert_eq!(row.count.width(), count, "{size:?}: the count is cut");
                let mut parts = vec![row.title, row.words, row.count];
                parts.extend(row.bar);
                assert!(apart(&parts), "{size:?}: {row:?}");
                assert!(row.words.width() >= HOME_RUN_WORDS_LEAST - 1e-3, "{size:?}: the words gave way before the bar: {row:?}");
            }
        }
        // A row so narrow that the bar has no room left: no bar, the words keep theirs and the title gives way.
        let tight = row_places(Rect::from_min_size(Pos2::ZERO, vec2(400.0, HOME_RUN_ROW)), 70.0);
        assert!(tight.bar.is_none());
        assert!(tight.words.width() >= HOME_RUN_WORDS_LEAST - 1e-3 && tight.title.width() < HOME_RUN_TITLE, "{tight:?}");
    }

    #[test]
    fn an_items_row_stands_in_the_run_rows_columns() {
        let panel = Rect::from_min_size(pos2(280.0, 60.0), vec2(1148.0, 800.0));
        // In the design's window and in narrow ones (where the bar and then the title give way), with counts of every
        // width.
        for width in [1148.0, 700.0, 520.0, 400.0] {
            let plan = places(Rect::from_min_size(panel.min, vec2(width, 800.0)), Outline { run: true, items: 3, waiting: 1 });
            for count in [0.0, 42.0, 70.0] {
                let run = row_places(plan.line(0, 0.0), count);
                for index in 1..=3 {
                    let item = plan.line(index, 0.0);
                    let columns = item_columns(item, count);
                    let at = format!("{width} wide, count {count}, item {index}");
                    // Its name where the run's title is, in by the icon's width and as much narrower.
                    assert_eq!(columns.name.left, run.title.left() + ICON, "{at}");
                    assert_eq!(columns.name.width, (run.title.width() - ICON).max(0.0), "{at}");
                    // Its bar under the run's bar, as long; none where the run's has none.
                    assert_eq!(columns.bar.map(|bar| (bar.left, bar.width)), run.bar.map(|bar| (bar.left(), bar.width())), "{at}");
                    // Its state under the run's words.
                    assert_eq!((columns.state.left, columns.state.width), (run.words.left(), run.words.width()), "{at}");
                    assert_eq!(columns.y, item.center().y, "{at}");
                }
            }
        }
        // The dialog keeps its own narrow columns.
        let row = Rect::from_min_size(pos2(40.0, 60.0), vec2(theme::PROGRESS_WIDTH, TASK_HEIGHT));
        let dialog = crate::dialogs::dialog_columns(row);
        assert_eq!((dialog.name.left, dialog.name.width), (40.0 + theme::TASK_PAD, theme::TASK_NAME));
        assert_eq!(dialog.bar.map(|bar| bar.width), Some(theme::TASK_BAR));
    }

    #[test]
    fn a_run_of_one_lists_no_item_and_a_run_of_several_lists_them_all() {
        let mut one = crate::demo::repos();
        crate::demo::show(&mut one, crate::demo::RUNNING).unwrap();
        assert_eq!(Outline::of(&one), Outline { run: true, items: 0, waiting: 1 }, "the run of one lists its item");
        let mut four = crate::demo::repos();
        crate::demo::queue_run(&mut four);
        assert_eq!(Outline::of(&four), Outline { run: true, items: 4, waiting: 2 });
        // A run of one: the run's row, then what waits.
        let outline = Outline::of(&one);
        assert_eq!((0..outline.count()).map(|index| outline.kind(index)).collect::<Vec<_>>(), [Kind::Run, Kind::Waiting(1)]);
    }

    /// Whether `at` lies inside the panel `panel` with its corners round at [`theme::RADIUS_PANEL`], give or take a
    /// hundredth of a point.
    fn inside_round(panel: Rect, at: Pos2) -> bool {
        let radius = theme::RADIUS_PANEL;
        let near = 0.01;
        if !panel.expand(near).contains(at) {
            return false;
        }
        let x = at.x.clamp(panel.left() + radius, panel.right() - radius);
        let y = at.y.clamp(panel.top() + radius, panel.bottom() - radius);
        at.distance(pos2(x, y)) <= radius + near
    }

    #[test]
    fn the_lines_between_rows_are_cut_to_the_panels_round_corners() {
        let mut repos = crate::demo::repos();
        crate::demo::queue_run(&mut repos);
        crate::demo::hold_waiting_updates(&mut repos, 200);
        let panel = crate::shell::layout(vec2(1440.0, 900.0), true, false).panel;
        let plan = places(panel, Outline::of(&repos));
        let room = plan.body.height();
        // Scrolled so that the line under a row lies in the panel's bottom corners, 4 points above its bottom edge.
        let total = plan.outline.total();
        let index = (0..plan.outline.count()).find(|index| plan.outline.top(index + 1) > room + 200.0).unwrap();
        let scroll = plan.outline.top(index + 1) - room + 4.0;
        assert!(scroll < total - room, "{scroll} of {}", total - room);
        let ctx = crate::widgets::tests::context();
        let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1440.0, 900.0))), ..Default::default() };
        let output = ctx.run_ui(input, |ui| {
            draw_list(ui, &plan, scroll, plan.outline.in_view(scroll, room), &repos, theme::palette(Mode::Light), true);
        });
        let line = theme::palette(Mode::Light).on_glass.gamma_multiply(LINE_OPACITY);
        let mut corner_lines = 0;
        for clipped in &output.shapes {
            let points: Vec<Pos2> = match &clipped.shape {
                egui::Shape::LineSegment { points, .. } => points.to_vec(),
                egui::Shape::Path(path) if path.fill == line => path.points.clone(),
                _ => continue,
            };
            let points: Vec<Pos2> = points.into_iter().filter(|at| clipped.clip_rect.expand(0.01).contains(*at)).collect();
            corner_lines += usize::from(points.iter().any(|at| at.y > panel.bottom() - theme::RADIUS_PANEL));
            for at in points {
                assert!(inside_round(panel, at), "a line between rows leaves the panel at {at:?} ({panel:?})");
            }
        }
        output.drop_without_applying_deltas();
        assert!(corner_lines > 0, "no line was drawn in the panel's corners");
    }

    #[test]
    fn only_the_lines_in_view_are_placed_as_the_table_places_them() {
        for outline in [
            Outline::default(),
            Outline { run: true, items: 1, waiting: 1 },
            Outline { run: true, items: 40, waiting: 200 },
            Outline { run: false, items: 0, waiting: 2_000 },
            Outline { run: true, items: 0, waiting: 0 },
        ] {
            let heights = heights(outline);
            let total = outline.total();
            for room in [100.0, 756.0] {
                for scroll in [0.0, 1.0, 47.9, 48.0, 100.0, 333.0, total / 2.0, total - room, total - 1.0, total, total + 10.0] {
                    let (first, count, _) = table::in_view(&heights, scroll, room);
                    let wanted = if count == 0 { 0..0 } else { first..first + count };
                    assert_eq!(outline.in_view(scroll, room), wanted, "{outline:?} in {room} scrolled {scroll}");
                }
            }
        }
        // A long queue: only a window's worth of rows is asked of the core.
        let long = Outline { run: true, items: 1, waiting: 200 };
        let view = long.in_view(1_000.0, 756.0);
        assert!(view.len() <= 17, "{view:?}");
        let entries = entries_in(long, view.clone());
        assert_eq!(entries.len(), view.len(), "{view:?} {entries:?}");
        assert_eq!(entries_in(long, 0..3), 0..2, "the run, its item and the first that waits");
        assert_eq!(entries_in(long, 1..2), 0..0, "an item alone shows no row of the core's");
    }

    /// What one settled frame of the list of `plan` for `repos`, scrolled to `scroll`, paints inside its room when it
    /// draws the lines `lines`: each shape as text.
    fn painted(plan: &Plan, repos: &Repos, scroll: f32, lines: impl Fn() -> Range<usize>) -> Vec<String> {
        let ctx = crate::widgets::tests::context();
        let mut shapes = Vec::new();
        for frame in 0..2 {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1440.0, 900.0))),
                time: Some(1.0 + f64::from(frame)),
                ..Default::default()
            };
            let output = ctx.run_ui(input, |ui| {
                draw_list(ui, plan, scroll, lines(), repos, theme::palette(Mode::Light), true);
            });
            shapes = output
                .shapes
                .iter()
                .filter(|clipped| clipped.shape.visual_bounding_rect().intersects(clipped.clip_rect))
                .map(|clipped| match &clipped.shape {
                    // A text by its words, faces, place and colours: where its glyphs lie in the font's atlas depends on
                    // what was laid out before it, which differs between the two.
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
                .collect();
            output.drop_without_applying_deltas();
        }
        shapes
    }

    #[test]
    fn only_the_rows_in_view_are_built_and_a_painted_list_equals_the_whole_one() {
        let mut repos = crate::demo::repos();
        crate::demo::queue_run(&mut repos);
        crate::demo::hold_waiting_updates(&mut repos, 200);
        let panel = crate::shell::layout(vec2(1440.0, 900.0), true, false).panel;
        let plan = places(panel, Outline::of(&repos));
        assert_eq!(plan.outline, Outline { run: true, items: 4, waiting: 202 });
        let (room, total) = (plan.body.height(), plan.outline.total());
        for scroll in [0.0, 30.0, HOME_RUN_ROW + 2.5 * TASK_HEIGHT, total / 2.0 + 7.0, total - room] {
            let view = plan.outline.in_view(scroll, room);
            // A window's worth of lines, and exactly the rows of the core's those lines show: one for the run's line and
            // each waiting line in view, none for an item.
            assert!(view.len() <= 18, "scrolled {scroll}: {view:?}");
            let shown = view.clone().filter(|index| plan.outline.kind(*index).entry().is_some()).count();
            assert_eq!(entries_in(plan.outline, view.clone()).len(), shown, "scrolled {scroll}: {view:?}");
            let part = painted(&plan, &repos, scroll, || view.clone());
            assert!(part.len() > 10, "scrolled {scroll}: too little painted: {part:?}");
            assert_eq!(part, painted(&plan, &repos, scroll, || 0..plan.outline.count()), "scrolled {scroll}");
        }
    }
}
