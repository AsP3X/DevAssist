//! The Home page: how the clones stand and what runs. Its headline and the line under it stand on the bare backdrop;
//! under them two tool cards (Repositories and Docker) and "Running now", each a frosted piece cut from the panel's
//! sheet ([`crate::frost`]): there is no whole-panel sheet behind them.
//!
//! As the other screens: a [`Plan`] made before the bake ([`plan`]), then [`show`], which draws it and gives back what
//! its keys and presses asked ([`Command`]), for the window to do. What it says is the core's (`Repos::home_words`,
//! `running_at`), but for what the window has no core for yet: Docker (step 5).

use std::time::Instant;

use devassist_core::repos::state::{NOTHING_RUNS, RunState, Running, WAITS};
use egui::{Align2, Color32, CornerRadius, FontFamily, FontId, Id, Painter, Pos2, Rect, Sense, Stroke, Ui, pos2, vec2};

use crate::assets::{self, Icon};
use crate::baker::Sheet;
use crate::frost;
use crate::overlay;
use crate::repos_screen;
use crate::session::Session;
use crate::shell::{self, Command, Layout, Page};
use crate::theme::{
    self, HAIRLINE, HOME_BUTTON_HEIGHT, HOME_BUTTON_PAD, HOME_CANCEL_HEIGHT, HOME_CANCEL_PAD, HOME_CARD_FOOT_GAP, HOME_CARD_GAP, HOME_CARD_HEIGHT,
    HOME_CARD_ICON, HOME_CARD_ICON_GAP, HOME_CARD_MIN, HOME_CARD_NAME, HOME_CARD_PAD, HOME_COLUMN_GAP, HOME_GAP, HOME_HEADLINE, HOME_HEADLINE_ROW,
    HOME_LINE_HEIGHT, HOME_LINE_ROW, HOME_RUN_BAR, HOME_RUN_BAR_LEAST, HOME_RUN_GAP, HOME_RUN_PAD, HOME_RUN_ROW, HOME_RUN_TITLE,
    HOME_RUN_WORDS_LEAST, HOME_RUNNING_HEAD, HOME_RUNNING_HEAD_PAD, HOME_RUNNING_ROWS, HOME_WELCOME_GAP, HOME_WELCOME_PAD, HOVER_OPACITY, ICON,
    LINE_OPACITY, Mode, Palette, RADIUS_PANEL, SPINNER_FRAME, TEXT,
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
    /// The rows of what runs and waits that are shown, from the top (the first `entries` less `more`); one row for
    /// `NOTHING_RUNS` when nothing runs.
    pub rows: Vec<Rect>,
    /// How many rows of what runs and waits are not shown.
    pub more: usize,
    /// The line under the rows that says how many more there are ("and N more"), when they are not all shown and the
    /// panel has room for it.
    pub more_row: Option<Rect>,
}

impl Plan {
    /// How many of the rows of what runs and waits are drawn.
    #[must_use]
    pub fn shown(&self) -> usize {
        self.entries - self.more
    }

    /// Every line of the card under its head, from the top: the rows, then "and N more".
    #[must_use]
    pub fn lines(&self) -> Vec<Rect> {
        self.rows.iter().copied().chain(self.more_row).collect()
    }
}

/// What Home draws in `layout` for `session`.
#[must_use]
pub fn plan(layout: &Layout, session: &Session) -> Plan {
    places(layout.panel, session.repos().map_or(0, devassist_core::repos::state::Repos::running_len))
}

/// Where Home's parts lie in `panel` with `entries` rows of what runs and waits: the welcome at the top; the two
/// cards in a row, each as wide as the other, while each keeps [`HOME_CARD_MIN`], else the one under the other; under
/// them "Running now", as high as its lines: at most [`HOME_RUNNING_ROWS`] rows, then "and N more" for the rest, and
/// no more lines than the panel has room for (at least one row; where only one fits, no "and N more").
#[must_use]
pub fn places(panel: Rect, entries: usize) -> Plan {
    let [top, right, bottom, left] = HOME_WELCOME_PAD;
    let headline =
        Rect::from_min_max(pos2(panel.left() + left, panel.top() + top), pos2(panel.right() - right, panel.top() + top + HOME_HEADLINE_ROW));
    let line = Rect::from_min_size(pos2(headline.left(), headline.bottom() + HOME_WELCOME_GAP), vec2(headline.width(), HOME_LINE_ROW));
    let cards_top = line.bottom() + bottom + HOME_COLUMN_GAP;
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
    // The lines the panel has room for under the head, at least one.
    let room = ((panel.bottom() - running_top - HOME_RUNNING_HEAD) / HOME_RUN_ROW).floor().max(1.0);
    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a count of lines, at least one and at most a few hundred")]
    let room = room as usize;
    let (shown, more_line) = if entries <= HOME_RUNNING_ROWS && entries <= room {
        (entries, false)
    } else if room == 1 {
        (1, false)
    } else {
        (HOME_RUNNING_ROWS.min(room - 1), true)
    };
    let head = Rect::from_min_size(pos2(panel.left(), running_top), vec2(panel.width(), HOME_RUNNING_HEAD));
    let line_at = |index: usize| {
        let top = head.bottom() + HOME_RUN_ROW * f32::from(u16::try_from(index).unwrap_or(u16::MAX));
        Rect::from_min_size(pos2(panel.left(), top), vec2(panel.width(), HOME_RUN_ROW))
    };
    let rows: Vec<Rect> = (0..shown.max(1)).map(line_at).collect();
    let more_row = more_line.then(|| line_at(rows.len()));
    let bottom = more_row.or(rows.last().copied()).map_or(head.bottom(), |line| line.bottom());
    Plan {
        panel,
        headline,
        line,
        cards,
        running: Rect::from_min_max(head.min, pos2(head.right(), bottom)),
        head,
        entries,
        rows,
        more: entries - shown,
        more_row,
    }
}

/// The corners of the fill of the line `line` of "Running now" whose card is `card`: round where the line meets the
/// card's round bottom corners (its last line), square elsewhere.
#[must_use]
pub fn line_corners(line: Rect, card: Rect) -> CornerRadius {
    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "the panel's radius, a few points")]
    let round = RADIUS_PANEL as u8;
    let last = line.bottom() >= card.bottom() - HAIRLINE / 2.0;
    CornerRadius { nw: 0, ne: 0, sw: if last { round } else { 0 }, se: if last { round } else { 0 } }
}

/// Where the parts of a tool card lie in `card`, its button `button` wide: the icon's centre and where its name starts
/// (on the head's centre line), the room of the about text, the button at the foot's right, and the room of the state
/// before it. The about text ends [`HOME_CARD_FOOT_GAP`] above the foot.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CardPlaces {
    /// The icon's centre.
    pub icon: Pos2,
    /// Where the name starts, on the head's centre line.
    pub name: Pos2,
    /// The room of the about text.
    pub about: Rect,
    /// The button.
    pub button: Rect,
    /// The room of the state, beside the button.
    pub state: Rect,
}

/// The places of a tool card ([`CardPlaces`]).
#[must_use]
pub fn card_places(card: Rect, button: f32) -> CardPlaces {
    let inner = card.shrink(HOME_CARD_PAD);
    let head_y = inner.top() + HOME_CARD_ICON / 2.0;
    let width = button.min(inner.width());
    let button = Rect::from_min_max(pos2(inner.right() - width, inner.bottom() - HOME_BUTTON_HEIGHT), inner.max);
    let about_top = inner.top() + HOME_CARD_ICON + HOME_CARD_GAP;
    let about = Rect::from_min_max(pos2(inner.left(), about_top), pos2(inner.right(), (button.top() - HOME_CARD_FOOT_GAP).max(about_top)));
    let state_right = (button.left() - HOME_CARD_ICON_GAP).max(inner.left());
    CardPlaces {
        icon: pos2(inner.left() + HOME_CARD_ICON / 2.0, head_y),
        name: pos2(inner.left() + HOME_CARD_ICON + HOME_CARD_ICON_GAP, head_y),
        about,
        button,
        state: Rect::from_min_max(pos2(inner.left(), button.top()), pos2(state_right, button.bottom())),
    }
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
/// click (one press). Once the clones were fetched it asks for one frame at the moment the time of the fetch is next
/// said otherwise ("Fetched 3 minutes ago."), and no other at rest.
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

    // The welcome, on the bare backdrop: what the core says of the clones, the clones walked once.
    let now = Instant::now();
    let words = repos.map(|repos| repos.home_words(now));
    if let Some(change) = repos.and_then(|repos| repos.fetched_words_change(now)) {
        ui.ctx().request_repaint_after(change);
    }
    let (headline, line) = match (session, &words) {
        (Session::Broken(message), _) => (repos_screen::BROKEN.to_owned(), message.clone()),
        (_, Some(words)) => (words.headline.clone(), format!("{} {DOCKER_NOT_ASKED}", words.fetched)),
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
    let repositories_state = match &words {
        Some(words) if words.behind => (words.state.as_str(), palette.warning, medium.clone()),
        Some(words) => (words.state.as_str(), palette.quiet, regular.clone()),
        None => ("", palette.quiet, regular.clone()),
    };
    let cards = [
        (Icon::FolderGit2, Page::Repositories.name(), REPOSITORIES_ABOUT, repositories_state, OPEN_REPOSITORIES, Page::Repositories),
        (Icon::Container, Page::Docker.name(), DOCKER_ABOUT, (DOCKER_STATE, palette.quiet, regular.clone()), OPEN_DOCKER, Page::Docker),
    ];
    for (card, (icon, name, about, (state, ink, face), button, page)) in plan.cards.iter().zip(cards) {
        let places = card_places(*card, widgets::plain_width(&painter, button, HOME_BUTTON_PAD));
        draw_icon(&painter, places.icon, icon, HOME_CARD_ICON, palette.on_glass);
        painter.text(places.name, Align2::LEFT_CENTER, name, font(HOME_CARD_NAME, assets::medium_family()), palette.on_glass);
        let words = about_text(&painter, about, &regular, places.about.width(), palette.on_glass);
        painter.with_clip_rect(places.about.intersect(painter.clip_rect())).galley(places.about.min, words, palette.on_glass);
        // The state in the face's own line height, as the design sets it (only the about text is 1.45).
        let state_words = painter.layout(state.to_owned(), face, ink, places.state.width());
        let state_top = (places.state.center().y - state_words.size().y / 2.0).min(places.state.bottom() - state_words.size().y);
        painter.galley(pos2(places.state.left(), state_top), state_words, ink);
        if widgets::plain(ui, places.button, button, palette, Id::unique(("home-open", page.key()))) && presses {
            asked.push(Command::Go(page));
        }
    }

    // What runs and waits: only the rows shown are made.
    let rows = repos.map_or_default(|repos| repos.running_at(0..plan.shown()));
    asked.extend(running_card(ui, &painter, plan, (&rows, repos.map_or(0, devassist_core::repos::state::Repos::job_stamp)), palette, presses));
    asked
}

/// `text` in `font` wrapped to `width`, its lines [`HOME_LINE_HEIGHT`] apart, in `colour`: a card's about text.
fn about_text(painter: &Painter, text: &str, font: &FontId, width: f32, colour: Color32) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple(text.to_owned(), font.clone(), colour, width.max(0.0));
    if let Some(section) = job.sections.first_mut() {
        section.format.line_height = Some(font.size * HOME_LINE_HEIGHT);
    }
    painter.layout_job(job)
}

/// Paints the hover fill of the line `line` of "Running now" (`response` its), round at the card's bottom corners.
fn line_hover(painter: &Painter, response: &egui::Response, line: Rect, card: Rect, palette: Palette) {
    let hover = widgets::hover_fill(response, Color32::TRANSPARENT, palette.on_glass.gamma_multiply(HOVER_OPACITY));
    if hover != Color32::TRANSPARENT {
        painter.rect_filled(line, line_corners(line, card), hover);
    }
}

/// Draws "Running now" of `plan` with `painter` (cut to the panel): its head with "Cancel all" while something runs or
/// waits ("Cancelling…", off, once the run was asked to stop), then a row for each of `rows` (the rows shown), the run
/// `run` (the core's stamp) first, and "and N more"; or `NOTHING_RUNS`. Gives back what its presses asked (`presses`:
/// whether a press acts).
fn running_card(ui: &mut Ui, painter: &Painter, plan: &Plan, (rows, run): (&[Running], u64), palette: Palette, presses: bool) -> Vec<Command> {
    let mut asked = Vec::new();
    let regular = font(TEXT, FontFamily::Proportional);
    let medium = font(TEXT, assets::medium_family());
    let [head_left, head_right] = HOME_RUNNING_HEAD_PAD;
    painter.text(pos2(plan.head.left() + head_left, plan.head.center().y), Align2::LEFT_CENTER, RUNNING_NOW, medium.clone(), palette.on_glass);
    if plan.entries > 0 {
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
    let lines = plan.lines();
    for row in lines.iter().take(lines.len().saturating_sub(1)) {
        painter.hline(row.x_range(), row.bottom() - HAIRLINE / 2.0, line);
    }
    let Some(first) = plan.rows.first() else { return asked };
    if plan.entries == 0 {
        let places = row_places(*first, 0.0);
        painter.text(pos2(places.title.left(), first.center().y), Align2::LEFT_CENTER, NOTHING_RUNS, regular, palette.quiet);
        return asked;
    }
    let visible = plan.panel.intersect(painter.clip_rect());
    for (row, entry) in plan.rows.iter().zip(rows) {
        let y = row.center().y;
        match &entry.state {
            RunState::Now { fraction, words, count, .. } => {
                // Named by the run: a press that began on the row of a run that has since ended is no click on the next.
                let response = ui.interact(row.intersect(visible), Id::unique(("home-run-row", run)), Sense::CLICK);
                let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
                line_hover(painter, &response, *row, plan.running, palette);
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
    if let Some(row) = plan.more_row {
        let response = ui.interact(row.intersect(visible), Id::unique("home-run-more"), Sense::CLICK).on_hover_cursor(egui::CursorIcon::PointingHand);
        line_hover(painter, &response, row, plan.running, palette);
        if response.clicked() && presses {
            asked.push(Command::Go(Page::Queue));
        }
        let places = row_places(row, 0.0);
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
        // Two cards of the drawing's height side by side, 12 apart, across the panel; 24 under the welcome's line (its
        // padding of 12 and the column's gap of 12).
        let [repositories, docker] = plan.cards;
        assert_eq!(repositories.top(), plan.line.bottom() + 24.0);
        assert_eq!((repositories.left(), docker.right()), (layout.panel.left(), layout.panel.right()));
        assert_eq!((repositories.height(), docker.height()), (HOME_CARD_HEIGHT, HOME_CARD_HEIGHT));
        assert_eq!(repositories.width(), docker.width());
        assert_eq!(docker.left() - repositories.right(), HOME_GAP);
        // "Running now" under them: a head of 44 and a row of 48 for the run and one for what waits.
        assert_eq!(plan.running.top(), repositories.bottom() + HOME_GAP);
        assert_eq!(plan.head.height(), HOME_RUNNING_HEAD);
        assert_eq!((plan.rows.len(), plan.more_row), (2, None));
        assert_eq!(plan.running.height(), HOME_RUNNING_HEAD + 2.0 * HOME_RUN_ROW);
        assert_eq!((plan.shown(), plan.more), (2, 0));
        // Nothing running: one row says so.
        let none = places(layout.panel, 0);
        assert_eq!((none.rows.len(), none.shown(), none.more, none.more_row), (1, 0, 0, None));
        // A running row at the drawing's size: the bar where the drawing has it, the count at the row's end.
        let row = row_places(plan.rows[0], 70.0);
        assert_eq!(row.title.width(), HOME_RUN_TITLE);
        assert_eq!(row.bar.map(|bar| (bar.left(), bar.width())), Some((656.0, HOME_RUN_BAR)));
        assert_eq!(row.count.right(), layout.panel.right() - HOME_RUN_PAD);
        // A waiting row's words start where the bar does.
        assert_eq!(row_places(plan.rows[1], 0.0).after.left(), 656.0);
        // Only the card's last line is round at the bottom, as the card is.
        assert_eq!(line_corners(plan.rows[0], plan.running), CornerRadius::ZERO);
        let last = line_corners(plan.rows[1], plan.running);
        assert_eq!((last.nw, last.ne, f32::from(last.sw), f32::from(last.se)), (0, 0, RADIUS_PANEL, RADIUS_PANEL));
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
            // Inside each card: the about text, the state and the button apart, all in the card.
            for card in [a, b] {
                for button in [110.0, 160.0] {
                    let inside = card_places(card, button);
                    assert!(apart(&[inside.about, inside.state, inside.button]), "{size:?}: {inside:?}");
                    assert!(inside.about.bottom() + HOME_CARD_FOOT_GAP <= inside.button.top() + 1e-3, "{size:?}: {inside:?}");
                    for rect in [inside.about, inside.state, inside.button] {
                        assert!(card.contains_rect(rect), "{size:?}: {rect:?} leaves {card:?}");
                    }
                }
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
        // Six rows, then a seventh line for the rest.
        let plan = places(layout.panel, 201);
        assert_eq!((plan.rows.len(), plan.more_row.is_some()), (HOME_RUNNING_ROWS, true));
        assert_eq!((plan.shown(), plan.more), (HOME_RUNNING_ROWS, 201 - HOME_RUNNING_ROWS));
        assert_eq!(more_words(plan.more), "and 195 more");
        assert_eq!(plan.lines().len(), HOME_RUNNING_ROWS + 1);
        assert_eq!(plan.more_row.map(|row| row.top()), Some(plan.rows[HOME_RUNNING_ROWS - 1].bottom()));
        assert!(plan.running.bottom() <= layout.panel.bottom(), "the card grows past the panel");
        // Six exactly: no "more"; seven: six and "and 1 more".
        let six = places(layout.panel, HOME_RUNNING_ROWS);
        assert_eq!((six.shown(), six.more, six.more_row), (HOME_RUNNING_ROWS, 0, None));
        let seven = places(layout.panel, HOME_RUNNING_ROWS + 1);
        assert_eq!((seven.shown(), seven.more, seven.more_row.is_some()), (HOME_RUNNING_ROWS, 1, true));
        // In the smallest window fewer fit, and the card still ends in the panel.
        let small_panel = shell::layout(vec2(960.0, 600.0), true, false).panel;
        let small = places(small_panel, 20);
        assert!(small.rows.len() < HOME_RUNNING_ROWS && small.more_row.is_some() && small.more > 0, "{small:?}");
        assert!(small.running.bottom() <= small_panel.bottom(), "{small:?}");
        // Where only one line fits: the first row alone, no "and N more".
        let one_line = Rect::from_min_max(small_panel.min, pos2(small_panel.right(), small.running.top() + HOME_RUNNING_HEAD + HOME_RUN_ROW + 1.0));
        let one = places(one_line, 3);
        assert_eq!((one.rows.len(), one.more_row, one.more), (1, None, 2));
    }
}
