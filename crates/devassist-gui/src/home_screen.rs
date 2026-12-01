//! The Home page: how the clones stand and what runs. Its headline and the line under it stand on the bare backdrop;
//! under them two tool cards (Repositories and Docker) and "Running now", each a frosted piece cut from the panel's
//! sheet ([`crate::frost`]): there is no whole-panel sheet behind them.
//!
//! As the other screens: a [`Plan`] made before the bake ([`plan`]), then [`show`], which draws it and gives back what
//! its keys and presses asked ([`Command`]), for the window to do. What it says is the core's (`Repos::home_headline`,
//! `home_state`, `fetched_words`, `running`), but for what the window has no core for yet: Docker (step 5).

use std::time::Instant;

use devassist_core::repos::state::{NOTHING_RUNS, RunState, Running, WAITS};
use egui::text::LayoutJob;
use egui::{Align2, Color32, FontFamily, FontId, Id, Painter, Pos2, Rect, Sense, Stroke, Ui, pos2, vec2};

use crate::assets::{self, Icon};
use crate::baker::Sheet;
use crate::frost;
use crate::overlay;
use crate::repos_screen;
use crate::session::Session;
use crate::shell::{self, Command, Layout, Page};
use crate::theme::{
    self, HAIRLINE, HOME_BUTTON_HEIGHT, HOME_BUTTON_PAD, HOME_CANCEL_HEIGHT, HOME_CANCEL_PAD, HOME_CARD_GAP, HOME_CARD_HEIGHT, HOME_CARD_ICON,
    HOME_CARD_ICON_GAP, HOME_CARD_MIN, HOME_CARD_NAME, HOME_CARD_PAD, HOME_GAP, HOME_HEADLINE, HOME_HEADLINE_ROW, HOME_LINE_HEIGHT, HOME_LINE_ROW,
    HOME_RUN_BAR, HOME_RUN_BAR_LEAST, HOME_RUN_GAP, HOME_RUN_PAD, HOME_RUN_ROW, HOME_RUN_TITLE, HOME_RUN_WORDS_LEAST, HOME_RUNNING_HEAD,
    HOME_RUNNING_HEAD_PAD, HOME_RUNNING_ROWS, HOME_WELCOME_GAP, HOME_WELCOME_PAD, HOVER_OPACITY, ICON, LINE_OPACITY, Mode, Palette, RADIUS_PANEL,
    SPINNER_FRAME, TEXT,
};
use crate::widgets::{self, draw_icon, font};

/// What the line under the headline says of Docker, after the time of the last fetch: the window asks Docker
/// nothing yet (step 5).
pub const DOCKER_NOT_ASKED: &str = "Docker has not been asked yet.";
/// What the Repositories card says it is.
const REPOSITORIES_ABOUT: &str = "The overview of your local clones: which have something new, on every branch, wherever they are on disk.";
/// What the Docker card says it is.
const DOCKER_ABOUT: &str = "Containers, Compose projects, images and volumes, with live logs.";
/// The Docker card's state.
const DOCKER_STATE: &str = "Not asked yet. DevAssist asks Docker nothing before you open it.";
/// The Repositories card's button.
pub const OPEN_REPOSITORIES: &str = "Open Repositories";
/// The Docker card's button.
pub const OPEN_DOCKER: &str = "Open Docker";
/// The head of the card of what runs and waits.
pub const RUNNING_NOW: &str = "Running now";
/// The head's button while something runs or waits.
pub const CANCEL_ALL: &str = "Cancel all";
/// The head's button, off, once the run was asked to stop.
pub const CANCELLING: &str = "Cancelling…";

/// The last row of "Running now" when more wait than it shows: how many more.
#[must_use]
pub fn more_words(more: usize) -> String {
    format!("and {more} more")
}

/// Everything Home draws, decided before it is drawn: where each part is.
#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    /// The panel the page is drawn in; nothing of it is painted.
    pub panel: Rect,
    /// The headline's line, on the bare backdrop.
    pub headline: Rect,
    /// The line under it.
    pub line: Rect,
    /// The Repositories card and the Docker card: beside each other, or the second under the first in a narrow panel.
    pub cards: [Rect; 2],
    /// The card of what runs and waits.
    pub running: Rect,
    /// Its head: "Running now" and "Cancel all".
    pub head: Rect,
    /// How many rows of [`devassist_core::repos::state::Repos::running`] there are.
    pub entries: usize,
    /// The card's rows, from the top: the first `entries` shown (all but `more`), then "and N more" when `more` is not
    /// 0; one row for `NOTHING_RUNS` when nothing runs.
    pub rows: Vec<Rect>,
    /// How many rows of what runs and waits are not shown, said in the last row.
    pub more: usize,
}

impl Plan {
    /// How many of the rows of what runs and waits are drawn.
    #[must_use]
    pub fn shown(&self) -> usize {
        self.entries - self.more
    }
}

/// What Home draws in `layout` for `session`.
#[must_use]
pub fn plan(layout: &Layout, session: &Session) -> Plan {
    let entries = session
        .repos()
        .map_or(0, |repos| usize::from(repos.job.as_ref().is_some_and(devassist_core::task::job::Job::running)) + repos.waiting_count());
    places(layout.panel, entries)
}

/// Where Home's parts lie in `panel` with `entries` rows of what runs and waits: the welcome at the top; the two
/// cards in a row, each as wide as the other, while each keeps [`HOME_CARD_MIN`], else the one under the other; under
/// them "Running now", as high as its rows, at most [`HOME_RUNNING_ROWS`] and no more than the panel has room for
/// (at least one), the last saying how many more wait when they do not all fit.
#[must_use]
pub fn places(panel: Rect, entries: usize) -> Plan {
    let [top, right, bottom, left] = HOME_WELCOME_PAD;
    let headline =
        Rect::from_min_max(pos2(panel.left() + left, panel.top() + top), pos2(panel.right() - right, panel.top() + top + HOME_HEADLINE_ROW));
    let line = Rect::from_min_size(pos2(headline.left(), headline.bottom() + HOME_WELCOME_GAP), vec2(headline.width(), HOME_LINE_ROW));
    let cards_top = line.bottom() + bottom;
    let half = (panel.width() - HOME_GAP) / 2.0;
    let cards = if half >= HOME_CARD_MIN {
        [
            Rect::from_min_size(pos2(panel.left(), cards_top), vec2(half, HOME_CARD_HEIGHT)),
            Rect::from_min_max(pos2(panel.right() - half, cards_top), pos2(panel.right(), cards_top + HOME_CARD_HEIGHT)),
        ]
    } else {
        let first = Rect::from_min_size(pos2(panel.left(), cards_top), vec2(panel.width(), HOME_CARD_HEIGHT));
        [first, first.translate(vec2(0.0, HOME_CARD_HEIGHT + HOME_GAP))]
    };
    let running_top = cards[1].bottom() + HOME_GAP;
    // The rows the panel has room for under the head, at least one, at most the most Home shows.
    let room = ((panel.bottom() - running_top - HOME_RUNNING_HEAD) / HOME_RUN_ROW).floor().max(1.0);
    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a count of rows, at least one and at most a few hundred")]
    let fit = (room as usize).min(HOME_RUNNING_ROWS);
    // More than fit: the last row says how many more.
    let shown = if entries > fit { fit.saturating_sub(1).max(1) } else { entries };
    let more = entries - shown;
    let count = (shown + usize::from(more > 0)).max(1);
    let head = Rect::from_min_size(pos2(panel.left(), running_top), vec2(panel.width(), HOME_RUNNING_HEAD));
    let rows: Vec<Rect> = (0..count)
        .map(|index| {
            let top = head.bottom() + HOME_RUN_ROW * f32::from(u16::try_from(index).unwrap_or(u16::MAX));
            Rect::from_min_size(pos2(panel.left(), top), vec2(panel.width(), HOME_RUN_ROW))
        })
        .collect();
    let bottom = rows.last().map_or(head.bottom(), Rect::bottom);
    Plan { panel, headline, line, cards, running: Rect::from_min_max(head.min, pos2(head.right(), bottom)), head, entries, rows, more }
}

/// Where the parts of a row of "Running now" lie in `row` with the count `count` points wide at its right end (0 for a
/// waiting row, which has none): the icon's centre, the title ([`HOME_RUN_TITLE`] wide), the bar ([`HOME_RUN_BAR`],
/// none once it would be narrower than [`HOME_RUN_BAR_LEAST`]), the words, the count; and `after`, all from the bar's
/// start to the row's end (a waiting row's words). In a narrow row the bar gives way first, then the title; the count
/// keeps its whole width.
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

/// The places of a row of "Running now" ([`RowPlaces`]).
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

/// Draws Home in `layout` from `plan` (from [`plan`] this frame) for `session` in `mode`, its cards cut from `sheet`,
/// the panel's frosted sheet, and gives back what its keys and presses asked, in order: a card's button goes to its
/// page, "Cancel all" stops everything, a click on the running row or `l` or a click on the status bar shows the run,
/// "and N more" goes to the queue. Without `keys` (an overlay is open over the screen) it hears no key and takes no
/// press; nor does it take the rest of a double click whose first click closed an overlay, nor a double click's second
/// click (one press).
pub(crate) fn show(ui: &mut Ui, layout: &Layout, plan: &Plan, session: &Session, sheet: Option<&Sheet>, mode: Mode, keys: bool) -> Vec<Command> {
    let repos = session.repos();
    let mut asked = shell::run_asked(ui, layout.status, repos.is_some_and(|repos| repos.job.is_some()), keys);
    let second = ui.input(|input| {
        input.pointer.button_double_clicked(egui::PointerButton::Primary) || input.pointer.button_triple_clicked(egui::PointerButton::Primary)
    });
    let presses = keys && !overlay::stale_click(ui.ctx()) && !second;
    let palette = theme::palette(mode);
    let window = Rect::from_min_size(Pos2::ZERO, ui.ctx().content_rect().size());
    let painter = ui.painter().with_clip_rect(plan.panel.intersect(ui.clip_rect()));
    if let Some(sheet) = sheet {
        for piece in plan.cards.iter().chain(std::iter::once(&plan.running)) {
            frost::paint(&painter, window, *piece, RADIUS_PANEL, sheet);
        }
    }

    // The welcome, on the bare backdrop.
    let (headline, line) = match (session, repos) {
        (Session::Broken(message), _) => (repos_screen::BROKEN.to_owned(), message.clone()),
        (_, Some(repos)) => (repos.home_headline(), format!("{} {DOCKER_NOT_ASKED}", repos.fetched_words(Instant::now()))),
        (_, None) => (String::new(), String::new()),
    };
    let big = font(HOME_HEADLINE, assets::medium_family());
    let regular = font(TEXT, FontFamily::Proportional);
    let medium = font(TEXT, assets::medium_family());
    let at_left = |rect: Rect| pos2(rect.left(), rect.center().y);
    painter.text(at_left(plan.headline), Align2::LEFT_CENTER, widgets::ellipsis(&headline, &big, plan.headline.width(), ui), big, palette.on_glass);
    painter.text(
        at_left(plan.line),
        Align2::LEFT_CENTER,
        widgets::ellipsis(&line, &regular, plan.line.width(), ui),
        regular.clone(),
        palette.on_glass,
    );

    // The two tool cards.
    let state = repos.map(devassist_core::repos::state::Repos::home_state);
    let repositories_state = match &state {
        Some((words, true)) => (words.as_str(), palette.warning, medium.clone()),
        Some((words, false)) => (words.as_str(), palette.quiet, regular.clone()),
        None => ("", palette.quiet, regular.clone()),
    };
    let cards = [
        (Icon::FolderGit2, Page::Repositories.name(), REPOSITORIES_ABOUT, repositories_state, OPEN_REPOSITORIES, Page::Repositories),
        (Icon::Container, Page::Docker.name(), DOCKER_ABOUT, (DOCKER_STATE, palette.quiet, regular.clone()), OPEN_DOCKER, Page::Docker),
    ];
    for (card, (icon, name, about, (state, ink, face), button, page)) in plan.cards.iter().zip(cards) {
        let inner = card.shrink(HOME_CARD_PAD);
        let head_y = inner.top() + HOME_CARD_ICON / 2.0;
        draw_icon(&painter, pos2(inner.left() + HOME_CARD_ICON / 2.0, head_y), icon, HOME_CARD_ICON, palette.on_glass);
        let name_left = inner.left() + HOME_CARD_ICON + HOME_CARD_ICON_GAP;
        painter.text(pos2(name_left, head_y), Align2::LEFT_CENTER, name, font(HOME_CARD_NAME, assets::medium_family()), palette.on_glass);
        let button_width = widgets::plain_width(&painter, button, HOME_BUTTON_PAD).min(inner.width());
        let button_rect = Rect::from_min_max(pos2(inner.right() - button_width, inner.bottom() - HOME_BUTTON_HEIGHT), inner.max);
        let about_top = inner.top() + HOME_CARD_ICON + HOME_CARD_GAP;
        let words = wrapped(&painter, about, &regular, inner.width(), palette.on_glass);
        let about_room = Rect::from_min_max(pos2(inner.left(), about_top), pos2(inner.right(), button_rect.top() - HOME_CARD_GAP / 2.0));
        painter.with_clip_rect(about_room.intersect(painter.clip_rect())).galley(about_room.min, words, palette.on_glass);
        let state_room = (button_rect.left() - HOME_CARD_ICON_GAP - inner.left()).max(0.0);
        let state_words = wrapped(&painter, state, &face, state_room, ink);
        let state_top = (button_rect.center().y - state_words.size().y / 2.0).min(button_rect.bottom() - state_words.size().y);
        painter.galley(pos2(inner.left(), state_top), state_words, ink);
        if widgets::plain(ui, button_rect, button, palette, Id::unique(("home-open", page.key()))) && presses {
            asked.push(Command::Go(page));
        }
    }

    // What runs and waits.
    let rows = repos.map_or_default(devassist_core::repos::state::Repos::running);
    asked.extend(running_card(ui, &painter, plan, (&rows, repos.map_or(0, devassist_core::repos::state::Repos::job_stamp)), palette, presses));
    asked
}

/// `text` in `font` wrapped to `width`, its lines [`HOME_LINE_HEIGHT`] apart, in `colour`.
fn wrapped(painter: &Painter, text: &str, font: &FontId, width: f32, colour: Color32) -> std::sync::Arc<egui::Galley> {
    let mut job = LayoutJob::simple(text.to_owned(), font.clone(), colour, width.max(0.0));
    if let Some(section) = job.sections.first_mut() {
        section.format.line_height = Some(font.size * HOME_LINE_HEIGHT);
    }
    painter.layout_job(job)
}

/// Draws "Running now" of `plan` with `painter` (cut to the panel): its head with "Cancel all" while something runs or
/// waits ("Cancelling…", off, once the run was asked to stop), then a row for each of `rows` that is shown, the run
/// `run` (the core's stamp) first, and "and N more"; or `NOTHING_RUNS`. Gives back what its presses asked (`presses`:
/// whether a press acts).
fn running_card(ui: &mut Ui, painter: &Painter, plan: &Plan, (rows, run): (&[Running], u64), palette: Palette, presses: bool) -> Vec<Command> {
    let mut asked = Vec::new();
    let regular = font(TEXT, FontFamily::Proportional);
    let medium = font(TEXT, assets::medium_family());
    let [head_left, head_right] = HOME_RUNNING_HEAD_PAD;
    painter.text(pos2(plan.head.left() + head_left, plan.head.center().y), Align2::LEFT_CENTER, RUNNING_NOW, medium.clone(), palette.on_glass);
    if !rows.is_empty() {
        let cancelling = rows.iter().any(|row| matches!(row.state, RunState::Now { cancelling: true, .. }));
        let words = if cancelling { CANCELLING } else { CANCEL_ALL };
        let width = widgets::plain_width(painter, words, HOME_CANCEL_PAD);
        let right = plan.head.right() - head_right;
        let button = Rect::from_min_max(
            pos2(right - width, plan.head.center().y - HOME_CANCEL_HEIGHT / 2.0),
            pos2(right, plan.head.center().y + HOME_CANCEL_HEIGHT / 2.0),
        );
        if cancelling {
            widgets::plain_off(ui, button, words, palette);
        } else if widgets::plain(ui, button, words, palette, Id::unique("home-cancel-all")) && presses {
            asked.push(Command::CancelAll);
        }
    }
    let line = Stroke::new(HAIRLINE, palette.on_glass.gamma_multiply(LINE_OPACITY));
    painter.hline(plan.head.x_range(), plan.head.bottom() - HAIRLINE / 2.0, line);
    let last = plan.rows.len().saturating_sub(1);
    for (index, row) in plan.rows.iter().enumerate() {
        if index != last {
            painter.hline(row.x_range(), row.bottom() - HAIRLINE / 2.0, line);
        }
    }
    let Some(first) = plan.rows.first() else { return asked };
    if rows.is_empty() {
        let places = row_places(*first, 0.0);
        painter.text(pos2(places.title.left(), first.center().y), Align2::LEFT_CENTER, NOTHING_RUNS, regular, palette.quiet);
        return asked;
    }
    let visible = plan.panel.intersect(painter.clip_rect());
    for (row, entry) in plan.rows.iter().zip(rows).take(plan.shown()) {
        let y = row.center().y;
        match &entry.state {
            RunState::Now { fraction, words, count, .. } => {
                // Named by the run: a press that began on the row of a run that has since ended is no click on the next.
                let response = ui.interact(row.intersect(visible), Id::unique(("home-run-row", run)), Sense::CLICK);
                let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
                let hover = widgets::hover_fill(&response, Color32::TRANSPARENT, palette.on_glass.gamma_multiply(HOVER_OPACITY));
                widgets::fill_unless_clear(painter, *row, 0.0, hover);
                if response.clicked() && presses {
                    asked.push(Command::ShowRun);
                }
                let count_width = widgets::width(painter, count, &regular);
                let places = row_places(*row, count_width);
                widgets::spinner(painter, ui.input(|input| input.time), places.icon, ICON, palette.on_glass);
                ui.ctx().request_repaint_after(SPINNER_FRAME);
                let title = widgets::ellipsis(&entry.title, &medium, places.title.width(), ui);
                painter.text(pos2(places.title.left(), y), Align2::LEFT_CENTER, title, medium.clone(), palette.on_glass);
                if let Some(bar) = places.bar {
                    let share = crate::dialogs::eased(ui.ctx(), (Id::unique("home-run-bar"), run), Some(f64::from(*fraction)), true);
                    crate::dialogs::draw_bar(painter, bar.min, bar.width(), share, palette);
                }
                let said = widgets::ellipsis(words, &regular, places.words.width(), ui);
                painter.text(pos2(places.words.left(), y), Align2::LEFT_CENTER, said, regular.clone(), palette.on_glass);
                painter.text(pos2(places.count.right(), y), Align2::RIGHT_CENTER, count, regular.clone(), palette.quiet);
            }
            RunState::Waiting => {
                let places = row_places(*row, 0.0);
                draw_icon(painter, places.icon, Icon::Clock, ICON, palette.quiet);
                let title = widgets::ellipsis(&entry.title, &regular, places.title.width(), ui);
                painter.text(pos2(places.title.left(), y), Align2::LEFT_CENTER, title, regular.clone(), palette.on_glass);
                let waits = widgets::ellipsis(WAITS, &regular, places.after.width(), ui);
                painter.text(pos2(places.after.left(), y), Align2::LEFT_CENTER, waits, regular.clone(), palette.quiet);
            }
        }
    }
    if plan.more > 0
        && let Some(row) = plan.rows.last()
    {
        let response = ui.interact(row.intersect(visible), Id::unique("home-run-more"), Sense::CLICK).on_hover_cursor(egui::CursorIcon::PointingHand);
        let hover = widgets::hover_fill(&response, Color32::TRANSPARENT, palette.on_glass.gamma_multiply(HOVER_OPACITY));
        widgets::fill_unless_clear(painter, *row, 0.0, hover);
        if response.clicked() && presses {
            asked.push(Command::Go(Page::Queue));
        }
        let places = row_places(*row, 0.0);
        painter.text(pos2(places.title.left(), row.center().y), Align2::LEFT_CENTER, more_words(plan.more), regular, palette.quiet);
    }
    asked
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Whether no two of `rects` overlap.
    fn apart(rects: &[Rect]) -> bool {
        rects.iter().enumerate().all(|(index, a)| rects[index + 1..].iter().all(|b| !a.intersect(*b).is_positive()))
    }

    #[test]
    fn home_places_the_headline_two_cards_and_the_running_card() {
        let layout = shell::layout(vec2(1440.0, 900.0), true, false);
        let plan = places(layout.panel, 2);
        // The panel starts below the top row; the welcome is padded 24 from its top and 12 from its left.
        assert_eq!(plan.headline.min, pos2(292.0, 84.0));
        assert_eq!(plan.headline.height(), HOME_HEADLINE_ROW);
        assert_eq!(plan.line.top(), plan.headline.bottom() + HOME_WELCOME_GAP);
        // Two cards of the drawing's height side by side, 12 apart, across the panel.
        let [repositories, docker] = plan.cards;
        assert_eq!(repositories.top(), plan.line.bottom() + 12.0);
        assert_eq!((repositories.left(), docker.right()), (layout.panel.left(), layout.panel.right()));
        assert_eq!((repositories.height(), docker.height()), (HOME_CARD_HEIGHT, HOME_CARD_HEIGHT));
        assert_eq!(repositories.width(), docker.width());
        assert_eq!(docker.left() - repositories.right(), HOME_GAP);
        // "Running now" under them: a head of 44 and a row of 48 for the run and one for what waits.
        assert_eq!(plan.running.top(), repositories.bottom() + HOME_GAP);
        assert_eq!(plan.head.height(), HOME_RUNNING_HEAD);
        assert_eq!(plan.rows.len(), 2);
        assert_eq!(plan.running.height(), HOME_RUNNING_HEAD + 2.0 * HOME_RUN_ROW);
        assert_eq!((plan.shown(), plan.more), (2, 0));
        // Nothing running: one row says so.
        let none = places(layout.panel, 0);
        assert_eq!((none.rows.len(), none.shown(), none.more), (1, 0, 0));
        // A running row at the drawing's size: the bar where the drawing has it, the count at the row's end.
        let row = row_places(plan.rows[0], 70.0);
        assert_eq!(row.title.width(), HOME_RUN_TITLE);
        assert_eq!(row.bar.map(|bar| (bar.left(), bar.width())), Some((656.0, HOME_RUN_BAR)));
        assert_eq!(row.count.right(), layout.panel.right() - HOME_RUN_PAD);
        // A waiting row's words start where the bar does.
        assert_eq!(row_places(plan.rows[1], 0.0).after.left(), 656.0);
    }

    #[test]
    fn in_a_narrow_window_the_cards_stack_and_nothing_overlaps() {
        // The smallest window the app allows: still side by side, nothing over another, all in the panel's width.
        for (size, sidebar, stacked) in [([960.0, 600.0], true, false), ([960.0, 600.0], false, false), ([560.0, 900.0], false, true)] {
            let layout = shell::layout(vec2(size[0], size[1]), sidebar, false);
            let plan = places(layout.panel, 3);
            let [a, b] = plan.cards;
            assert_eq!((a.left() - b.left()).abs() < 1e-3, stacked, "{size:?}: stacked");
            assert!(apart(&[plan.headline, plan.line, a, b, plan.running]), "{size:?}: {plan:?}");
            for rect in [plan.headline, plan.line, a, b, plan.running] {
                assert!(rect.left() >= layout.panel.left() && rect.right() <= layout.panel.right(), "{size:?}: {rect:?} leaves the panel");
            }
            if !stacked {
                assert!(a.width() >= HOME_CARD_MIN, "{size:?}");
            }
            // The row gives way: its count kept whole, the bar before the words, nothing over another.
            for count in [70.0, 140.0] {
                let row = row_places(plan.rows[0], count);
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
    fn more_rows_than_fit_end_in_and_n_more() {
        let layout = shell::layout(vec2(1440.0, 900.0), true, false);
        let plan = places(layout.panel, 201);
        assert_eq!(plan.rows.len(), HOME_RUNNING_ROWS);
        assert_eq!((plan.shown(), plan.more), (HOME_RUNNING_ROWS - 1, 201 - (HOME_RUNNING_ROWS - 1)));
        assert_eq!(more_words(plan.more), "and 196 more");
        assert!(plan.running.bottom() <= layout.panel.bottom(), "the card grows past the panel");
        // Six fit exactly: no "more".
        let six = places(layout.panel, HOME_RUNNING_ROWS);
        assert_eq!((six.shown(), six.more), (HOME_RUNNING_ROWS, 0));
        // In the smallest window fewer fit, and the card still ends in the panel.
        let small = places(shell::layout(vec2(960.0, 600.0), true, false).panel, 20);
        assert!(small.rows.len() < HOME_RUNNING_ROWS && small.more > 0, "{small:?}");
        assert!(small.running.bottom() <= shell::layout(vec2(960.0, 600.0), true, false).panel.bottom());
    }
}
