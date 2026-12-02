//! The Home page: how the clones stand and what runs. Its headline and the line under it stand on the bare backdrop;
//! under them the Repositories card across the panel and "Running now", each a frosted piece cut from the panel's
//! sheet ([`crate::frost`]): there is no whole-panel sheet behind them.
//!
//! As the other screens: a [`Plan`] made before the bake ([`plan`]), then [`show`], which draws it and gives back what
//! its keys and presses asked ([`Command`]), for the window to do. What it says is the core's (`Repos::home_words`,
//! `running_at`). The head of the card of what runs and waits, its rows and their places are the Queue page's
//! ([`queue_screen`]): one look for both.
//!
//! The top row holds the drawing's "Go to a tool" field at its right end ([`go_field`]): the search icon, the words in
//! the quiet colour and the palette key as key caps. It is a button: a press opens Go to a tool. Typing while no field
//! has the keyboard does not open it; only the press and the palette key do.

use std::time::Instant;

use devassist_core::repos::state::{NOTHING_RUNS, RunState, Running};
use egui::{Align2, Color32, CornerRadius, FontFamily, FontId, Id, Painter, Pos2, Rect, Sense, Stroke, Ui, pos2, vec2};

use crate::assets::{self, Icon};
use crate::baker::Sheet;
use crate::frost;
use crate::overlay;
use crate::panels::{Panel, palette as go_to};
use crate::queue_screen;
use crate::queue_screen::row_places;
use crate::repos_screen;
use crate::session::Session;
use crate::shell::{self, Command, Layout, Page, Wants};
use crate::theme::{
    self, FIELD_MIN_WIDTH, FIELD_WIDTH, GO_FIELD_GAP, GO_FIELD_PAD, HAIRLINE, HOME_BUTTON_HEIGHT, HOME_BUTTON_PAD, HOME_CARD_FOOT_GAP, HOME_CARD_GAP,
    HOME_CARD_HEIGHT, HOME_CARD_ICON, HOME_CARD_ICON_GAP, HOME_CARD_NAME, HOME_CARD_PAD, HOME_COLUMN_GAP, HOME_GAP, HOME_HEADLINE, HOME_HEADLINE_ROW,
    HOME_LINE_HEIGHT, HOME_LINE_ROW, HOME_RUN_ROW, HOME_RUNNING_HEAD, HOME_RUNNING_ROWS, HOME_WELCOME_GAP, HOME_WELCOME_PAD, HOVER_OPACITY, ICON,
    KEY_CAP_HEIGHT, KEY_CAP_PAD, KEY_CAP_RADIUS, KEY_TEXT, LINE_OPACITY, Mode, Palette, RADIUS_PANEL, TEXT,
};
use crate::widgets::{self, draw_icon, font};

/// Home's own keys in Help (`crate::keys`): none. It hears only the shell's `l` (`shell::KEYS`, through
/// `shell::run_asked`), listed under "Everywhere".
pub(crate) const KEYS: [(&str, &str); 0] = [];

/// The glass of the "Go to a tool" field in the top row.
const GO_FIELD: &str = "go-to-a-tool";

/// What the Repositories card says it is.
const REPOSITORIES_ABOUT: &str = "The overview of your local clones: which have something new, on every branch, wherever they are on disk.";
/// The Repositories card's button.
pub const OPEN_REPOSITORIES: &str = "Open Repositories";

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
    /// The Repositories card, across the panel.
    pub card: Rect,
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
    /// The "Go to a tool" field at the top row's right end, when the row has room for it ([`go_field`]).
    pub field: Option<Rect>,
}

impl Plan {
    /// How many of the rows of what runs and waits are drawn.
    #[must_use]
    pub fn shown(&self) -> usize {
        self.entries - self.more
    }

    /// Adds the glass of the "Go to a tool" field to the panes baked this frame.
    pub fn add_wants(&self, wants: &mut Wants) {
        if let Some(field) = self.field {
            widgets::add_glass(wants, GO_FIELD, field);
        }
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

/// What Home draws in `layout` for `session`, with the "Go to a tool" field in the top row: the page's title measured
/// with `painter`'s faces, the field takes the room after it ([`go_field`]).
#[must_use]
pub fn plan_with_field(painter: &Painter, layout: &Layout, session: &Session) -> Plan {
    let title = widgets::width(painter, Page::Home.name(), &shell::title_font());
    Plan { field: go_field(layout, title), ..plan(layout, session) }
}

/// Where the "Go to a tool" field stands in `layout`'s top row when the page's title is `title_width` wide:
/// [`FIELD_WIDTH`] wide and as high as the row (the drawing's 280 by 36), at the right end of the room after the title
/// (`shell::action_room`), before the window's own buttons; narrower where the room is, down to [`FIELD_MIN_WIDTH`];
/// none where even that does not fit.
#[must_use]
pub fn go_field(layout: &Layout, title_width: f32) -> Option<Rect> {
    let room = shell::action_room(layout, title_width);
    let width = FIELD_WIDTH.min(room.width());
    (width >= FIELD_MIN_WIDTH).then(|| Rect::from_min_max(pos2(room.right() - width, room.top()), room.max))
}

/// Where Home's parts lie in `panel` with `entries` rows of what runs and waits: the welcome at the top; the
/// Repositories card across the panel; under it "Running now", as high as its lines: at most [`HOME_RUNNING_ROWS`] rows, then "and N more" for the rest, and
/// no more lines than the panel has room for (at least one row; where only one fits, no "and N more").
#[must_use]
pub fn places(panel: Rect, entries: usize) -> Plan {
    let [top, right, bottom, left] = HOME_WELCOME_PAD;
    let headline =
        Rect::from_min_max(pos2(panel.left() + left, panel.top() + top), pos2(panel.right() - right, panel.top() + top + HOME_HEADLINE_ROW));
    let line = Rect::from_min_size(pos2(headline.left(), headline.bottom() + HOME_WELCOME_GAP), vec2(headline.width(), HOME_LINE_ROW));
    let card = Rect::from_min_size(pos2(panel.left(), line.bottom() + bottom + HOME_COLUMN_GAP), vec2(panel.width(), HOME_CARD_HEIGHT));
    let running_top = card.bottom() + HOME_GAP;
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
        card,
        running: Rect::from_min_max(head.min, pos2(head.right(), bottom)),
        head,
        entries,
        rows,
        more: entries - shown,
        more_row,
        field: None,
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
        for piece in [plan.card, plan.running] {
            frost::paint(&painter, window, piece, RADIUS_PANEL, sheet);
        }
    }

    // The welcome, on the bare backdrop: what the core says of the clones, the clones walked once.
    let now = Instant::now();
    let words = repos.map(|repos| repos.home_words(now));
    if let Some(change) = repos.and_then(|repos| repos.fetched_words_change(now)) {
        ui.ctx().request_repaint_after(change);
    }
    // With no clones there is nothing to fetch: the time of a fetch is not said, and the line says nothing.
    let clones = repos.is_some_and(|repos| !repos.installed.is_empty());
    let (headline, line) = match (session, &words) {
        (Session::Broken(message), _) => (repos_screen::BROKEN.to_owned(), message.clone()),
        (_, Some(words)) if clones => (words.headline.clone(), words.fetched.clone()),
        (_, Some(words)) => (words.headline.clone(), String::new()),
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

    // The tool card: Repositories.
    let (state, ink, face) = match &words {
        Some(words) if words.behind => (words.state.as_str(), palette.warning, medium),
        Some(words) => (words.state.as_str(), palette.quiet, regular.clone()),
        None => ("", palette.quiet, regular.clone()),
    };
    let page = Page::Repositories;
    let places = card_places(plan.card, widgets::plain_width(&painter, OPEN_REPOSITORIES, HOME_BUTTON_PAD));
    draw_icon(&painter, places.icon, Icon::FolderGit2, HOME_CARD_ICON, palette.on_glass);
    painter.text(places.name, Align2::LEFT_CENTER, page.name(), font(HOME_CARD_NAME, assets::medium_family()), palette.on_glass);
    let about = about_text(&painter, REPOSITORIES_ABOUT, &regular, places.about.width(), palette.on_glass);
    painter.with_clip_rect(places.about.intersect(painter.clip_rect())).galley(places.about.min, about, palette.on_glass);
    // The state in the face's own line height, as the design sets it (only the about text is 1.45).
    let state_words = painter.layout(state.to_owned(), face, ink, places.state.width());
    let state_top = (places.state.center().y - state_words.size().y / 2.0).min(places.state.bottom() - state_words.size().y);
    painter.galley(pos2(places.state.left(), state_top), state_words, ink);
    if widgets::plain(ui, places.button, OPEN_REPOSITORIES, palette, Id::unique(("home-open", page.key()))) && presses {
        asked.push(Command::Go(page));
    }
    if let Some(field) = plan.field {
        let combo = repos.map_or_else(devassist_core::keys::KeyCombo::default, |repos| *repos.palette_key());
        if go_field_button(ui, field, &go_to::key_caps(&combo), palette) && presses {
            asked.push(Command::Open(Panel::Palette));
        }
    }

    // What runs and waits: only the rows shown are made.
    let rows = repos.map_or_default(|repos| repos.running_at(0..plan.shown()));
    asked.extend(running_card(ui, &painter, plan, (&rows, repos.map_or(0, devassist_core::repos::state::Repos::job_stamp)), palette, presses));
    asked
}

/// The width of a key cap holding `name`: its words in the 12-point medium face and [`KEY_CAP_PAD`] at either side.
fn key_cap_width(painter: &Painter, name: &str) -> f32 {
    widgets::width(painter, name, &font(KEY_TEXT, assets::medium_family())) + 2.0 * KEY_CAP_PAD
}

/// Where the parts of the "Go to a tool" field stand in `rect` (its centre line at `y`), its key caps `widths` wide.
#[derive(Clone, Debug, PartialEq)]
pub struct GoFieldParts {
    /// The search icon's centre, when the caps leave room for it.
    pub icon: Option<Pos2>,
    /// The room of the words, when the caps leave room for them after the icon.
    pub words: Option<Rect>,
    /// Each key cap, from the left.
    pub caps: Vec<Rect>,
}

/// Where the parts of the "Go to a tool" field stand in `rect`, its centre line at `y` (moved down while pressed), with
/// key caps `widths` wide: the caps from the right end, [`GO_FIELD_GAP`] apart; the search icon at the left; the words
/// between them. Where the caps reach the words, there are no words; where they reach the icon too, no icon either: the
/// caps (the key) are what the field must show.
#[must_use]
pub fn go_field_parts(rect: Rect, y: f32, widths: &[f32]) -> GoFieldParts {
    let mut right = rect.right() - GO_FIELD_PAD[1];
    let mut caps: Vec<Rect> = widths
        .iter()
        .rev()
        .map(|width| {
            let cap = Rect::from_min_max(pos2(right - width, y - KEY_CAP_HEIGHT / 2.0), pos2(right, y + KEY_CAP_HEIGHT / 2.0));
            right = cap.left() - GO_FIELD_GAP;
            cap
        })
        .collect();
    caps.reverse();
    let icon_centre = pos2(rect.left() + GO_FIELD_PAD[0] + ICON / 2.0, y);
    let icon_right = icon_centre.x + ICON / 2.0;
    let words_left = icon_right + GO_FIELD_GAP;
    let words = (right > words_left).then(|| Rect::from_min_max(pos2(words_left, rect.top()), pos2(right, rect.bottom())));
    let icon = (right >= icon_right).then_some(icon_centre);
    GoFieldParts { icon, words, caps }
}

/// Draws the "Go to a tool" field at `rect` over its glass, as the drawing has it: the search icon and the words in the
/// quiet colour, then a key cap for each of `caps` (the palette key's parts) at its right end, on the selection's fill
/// ([`go_field_parts`]: in a narrow field long caps take the words' room, then the icon's). It is a button: says
/// whether it was clicked.
fn go_field_button(ui: &Ui, rect: Rect, caps: &[String], palette: Palette) -> bool {
    let response = ui.interact(rect, Id::unique("home-go-to-a-tool"), Sense::CLICK).on_hover_cursor(egui::CursorIcon::PointingHand);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, go_to::HINT));
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    let radius = rect.height() / 2.0;
    widgets::fill_unless_clear(
        &painter,
        rect,
        radius,
        widgets::hover_fill(&response, Color32::TRANSPARENT, palette.on_glass.gamma_multiply(HOVER_OPACITY)),
    );
    let down = widgets::press_sink(&response);
    let y = rect.center().y + down.y;
    let widths: Vec<f32> = caps.iter().map(|name| key_cap_width(&painter, name)).collect();
    let parts = go_field_parts(rect, y, &widths);
    if let Some(icon_centre) = parts.icon {
        draw_icon(&painter, icon_centre, Icon::Search, ICON, palette.quiet);
    }
    let small = font(KEY_TEXT, assets::medium_family());
    for (name, cap) in caps.iter().zip(&parts.caps) {
        painter.rect_filled(*cap, KEY_CAP_RADIUS, palette.selection);
        painter.text(cap.center(), Align2::CENTER_CENTER, name, small.clone(), palette.on_glass);
    }
    if let Some(room) = parts.words {
        let regular = font(TEXT, FontFamily::Proportional);
        let words = widgets::ellipsis_in(&painter, go_to::HINT, &regular, room.width());
        painter.text(pos2(room.left(), y), Align2::LEFT_CENTER, words, regular, palette.quiet);
    }
    response.clicked()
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
    // (Work without a job has no such state: the core says "Cancelling…" on the status line.)
    let cancelling = rows.iter().any(|row| matches!(row.state, RunState::Now { cancelling: true, .. }));
    if queue_screen::draw_head(ui, painter, plan.head, (plan.entries > 0, cancelling), "home", palette, presses) {
        asked.push(Command::CancelAll);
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
        if matches!(entry.state, RunState::Now { .. }) {
            // Named by the run: a press that began on the row of a run that has since ended is no click on the next.
            let response = ui.interact(row.intersect(visible), Id::unique(("home-run-row", run)), Sense::CLICK);
            let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
            line_hover(painter, &response, *row, plan.running, palette);
            if response.clicked() && presses {
                asked.push(Command::ShowRun);
            }
        }
        queue_screen::draw_entry(ui, painter, *row, (entry, run), "home", palette);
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
    fn home_places_the_headline_one_card_and_the_running_card() {
        let layout = shell::layout(vec2(1440.0, 900.0), true, false);
        let plan = places(layout.panel, 2);
        // The panel starts below the top row; the welcome is padded 24 from its top and 12 from its left.
        assert_eq!(plan.headline.min, pos2(292.0, 84.0));
        assert_eq!(plan.headline.height(), HOME_HEADLINE_ROW);
        assert_eq!(plan.line.top(), plan.headline.bottom() + HOME_WELCOME_GAP);
        // One card of the drawing's height across the whole panel; 24 under the welcome's line (its padding of 12 and
        // the column's gap of 12).
        let card = plan.card;
        assert_eq!(card.top(), plan.line.bottom() + 24.0);
        assert_eq!((card.left(), card.right()), (layout.panel.left(), layout.panel.right()));
        assert_eq!(card.height(), HOME_CARD_HEIGHT);
        // "Running now" under it: a head of 44 and a row of 48 for the run and one for what waits.
        assert_eq!(plan.running.top(), card.bottom() + HOME_GAP);
        assert_eq!(plan.head.height(), HOME_RUNNING_HEAD);
        assert_eq!((plan.rows.len(), plan.more_row), (2, None));
        assert_eq!(plan.running.height(), HOME_RUNNING_HEAD + 2.0 * HOME_RUN_ROW);
        assert_eq!((plan.shown(), plan.more), (2, 0));
        // Nothing running: one row says so.
        let none = places(layout.panel, 0);
        assert_eq!((none.rows.len(), none.shown(), none.more, none.more_row), (1, 0, 0, None));
        // (Where the parts of a row lie is the Queue page's: `queue_screen`'s tests.)
        // Only the card's last line is round at the bottom, as the card is.
        assert_eq!(line_corners(plan.rows[0], plan.running), CornerRadius::ZERO);
        let last = line_corners(plan.rows[1], plan.running);
        assert_eq!((last.nw, last.ne, f32::from(last.sw), f32::from(last.se)), (0, 0, RADIUS_PANEL, RADIUS_PANEL));
    }

    #[test]
    fn in_a_narrow_window_the_card_spans_the_panel_and_nothing_overlaps() {
        // The smallest window the app allows, and narrower: the card across the panel, nothing over another.
        for (size, sidebar) in [([960.0, 600.0], true), ([960.0, 600.0], false), ([560.0, 900.0], false)] {
            let layout = shell::layout(vec2(size[0], size[1]), sidebar, false);
            let plan = places(layout.panel, 3);
            let card = plan.card;
            assert_eq!((card.left(), card.right()), (layout.panel.left(), layout.panel.right()), "{size:?}");
            assert!(apart(&[plan.headline, plan.line, card, plan.running]), "{size:?}: {plan:?}");
            for rect in [plan.headline, plan.line, card, plan.running] {
                assert!(rect.left() >= layout.panel.left() && rect.right() <= layout.panel.right(), "{size:?}: {rect:?} leaves the panel");
            }
            // Inside the card: the about text, the state and the button apart, all in the card.
            for button in [110.0, 160.0] {
                let inside = card_places(card, button);
                assert!(apart(&[inside.about, inside.state, inside.button]), "{size:?}: {inside:?}");
                assert!(inside.about.bottom() + HOME_CARD_FOOT_GAP <= inside.button.top() + 1e-3, "{size:?}: {inside:?}");
                for rect in [inside.about, inside.state, inside.button] {
                    assert!(card.contains_rect(rect), "{size:?}: {rect:?} leaves {card:?}");
                }
            }
        }
    }

    #[test]
    fn cancel_all_over_work_without_a_job_asks_to_cancel_all() {
        // The page alone, its commands not done: a cancel would stop this process's git, which tests run too.
        let mut repos = crate::demo::repos();
        devassist_core::repos::state::testing::works_without_a_job(&mut repos, "Checking 12 repositories…");
        let session = Session::demo(repos);
        let size = vec2(1440.0, 900.0);
        let layout = shell::layout(size, true, false);
        let ctx = crate::widgets::tests::context();
        let mut time = 1.0;
        let mut frame = |events: Vec<egui::Event>| {
            time += 0.05;
            let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)), events, time: Some(time), ..Default::default() };
            let mut asked = Vec::new();
            let output = ctx.run_ui(input, |ui| asked = show(ui, &layout, &plan(&layout, &session), &session, None, Mode::Light, true));
            let button = output.shapes.iter().find_map(|clipped| match &clipped.shape {
                egui::Shape::Text(text) if text.galley.text() == queue_screen::CANCEL_ALL => Some(text.pos + text.galley.rect.center().to_vec2()),
                _ => None,
            });
            output.drop_without_applying_deltas();
            (asked, button)
        };
        let at = frame(Vec::new()).1.expect("no Cancel all over work without a job");
        let press = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
        let mut asked = frame(vec![egui::Event::PointerMoved(at)]).0;
        asked.extend(frame(vec![press(true)]).0);
        asked.extend(frame(vec![press(false)]).0);
        assert_eq!(asked, [Command::CancelAll]);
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
