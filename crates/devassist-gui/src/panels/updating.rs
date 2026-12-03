//! Settings' Updating (not drawn; built to the Settings rows' pattern): "Pull watched repositories every" with a field
//! of minutes, the core's hint under the title, the default as the field's hint; under the row, how many repositories
//! are watched now, in the core's words.
//!
//! The field saves on Enter or when it loses the keyboard; a mistake stays in the field with the core's sentence under
//! it in the danger colour, and nothing is written; Esc puts the old value back. What it holds when Settings closes,
//! shows another category, gives way to a dialog of the core's, or the window loses its focus is saved when it is
//! right and dropped when it is not ([`settle`]).

use devassist_core::config::{self, DEFAULT_WATCH_INTERVAL};
use devassist_core::repos::form::window_watch_hint;
use devassist_core::repos::state::{Repos, watching_words};
use egui::{Align2, Color32, FontFamily, Id, Key, Painter, Rect, Ui, Vec2, pos2};

use super::rows::{self, Line};
use crate::assets::Icon;
use crate::theme::{DIALOG_FIELD_RADIUS, FIELD_EDGE_OPACITY, HAIRLINE, ICON, ICON_GAP, Palette, SETTING_FIELD, SETTING_ROW_PAD, TEXT_SMALL};
use crate::widgets::{self, draw_icon, font};

/// The row's title.
pub const INTERVAL: &str = "Pull watched repositories every";

/// What Updating shows, as the core has it now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct View {
    /// Minutes between the pulls.
    pub watch_interval: u32,
    /// How many repositories are watched.
    pub watched: usize,
}

impl View {
    /// What `repos` has.
    #[must_use]
    pub fn of(repos: &Repos) -> View {
        View { watch_interval: repos.watch_interval, watched: repos.watched_count() }
    }
}

/// The field of minutes, kept between frames.
#[derive(Clone, Debug, Default)]
pub struct Draft {
    /// What the field shows: the core's value, or what is typed.
    pub text: String,
    /// The core's sentence for what was typed, under the field until the text changes or the old value is put back.
    pub error: Option<String>,
    /// Something was typed that is not saved yet.
    pub editing: bool,
    /// The field had the keyboard in the last frame.
    had_focus: bool,
}

impl Draft {
    /// The field shows the core's value again; what was typed and its mistake go.
    fn put_back(&mut self, view: View) {
        *self = Draft { text: view.watch_interval.to_string(), ..Draft::default() };
    }
}

/// What the field asks of the core: `Repos::set_watch_interval_text` with what is typed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asked(pub String);

/// The id of the field.
#[must_use]
pub fn field_id() -> Id {
    Id::unique("updating-field")
}

/// Where Updating's parts are.
#[derive(Clone, Debug)]
pub struct Places {
    /// The row: its words, the field, the mistake under it.
    pub line: Line,
    /// How many repositories are watched, under the row: where the icon and the words start.
    pub watched: Rect,
    /// How tall all of it is, unscrolled.
    pub height: f32,
}

/// Where Updating's parts are in the detail's `content`, scrolled `scroll` points down, for `draft`, laid out with
/// `painter`'s faces.
#[must_use]
pub fn places(painter: &Painter, content: Rect, scroll: f32, draft: &Draft) -> Places {
    let top = content.top() - scroll;
    let mistake = draft.error.as_deref().map(|error| (error, Color32::PLACEHOLDER));
    let line = rows::line(painter, (content.left(), top, content.width()), (INTERVAL, window_watch_hint()), Vec2::from(SETTING_FIELD), mistake);
    let watched = Rect::from_min_size(pos2(content.left(), line.rect.bottom() + SETTING_ROW_PAD), Vec2::new(content.width(), ICON));
    Places { height: watched.bottom() - top, line, watched }
}

/// Before Updating is drawn, after the controls' Tab walk: the field follows the core while nothing is typed in it;
/// Enter asks to save what is typed and Esc puts the old value back (both taken before the field sees them; Esc also
/// while a value typed and not saved waits in the field without the keyboard); a field
/// that lost the keyboard asks to save as Enter does. Then the wheel over `view_rect` (the detail's room) and the field
/// given the keyboard out of view move `scroll`, kept within what does not fit of `content`. Gives the places at the
/// new scroll, and what the field asked for.
pub(super) fn steer(ui: &Ui, content: Rect, view_rect: Rect, view: View, draft: &mut Draft, scroll: &mut f32) -> (Places, Option<Asked>) {
    let core = view.watch_interval.to_string();
    if !draft.editing && draft.text != core {
        // The field follows the core; typing goes on at the end of the new text.
        widgets::put_cursor_at_end(ui.ctx(), field_id(), &core);
        draft.text = core;
    }
    let has = ui.memory(|memory| memory.has_focus(field_id()));
    let mut asked = None;
    // Esc also while the field holds a value not saved without the keyboard (kept when the window lost its focus):
    // taken before Settings sees it, it puts the old value back and does not close Settings.
    let open = draft.editing || draft.error.is_some();
    if (has || open) && rows::take_key(ui, Key::Escape) {
        draft.put_back(view);
        widgets::put_cursor_at_end(ui.ctx(), field_id(), &draft.text);
        ui.memory_mut(|memory| memory.surrender_focus(field_id()));
    } else {
        // Enter is the field's also when a Tab in the same frame moved the keyboard on: it presses nothing else then.
        let enter = (has || draft.had_focus) && rows::take_key(ui, Key::Enter);
        if draft.editing && (enter || (draft.had_focus && !has)) {
            asked = Some(Asked(draft.text.clone()));
        }
    }
    draft.had_focus = has && ui.memory(|memory| memory.has_focus(field_id()));
    let painter = ui.painter();
    let most = (places(painter, content, 0.0, draft).height - content.height()).max(0.0);
    let focused = ui.memory(|memory| memory.has_focus(field_id()));
    rows::steer(ui, view_rect, most, scroll, |scroll| focused.then(|| places(painter, content, scroll, draft).line.control));
    (places(painter, content, *scroll, draft), asked)
}

/// Draws Updating in `ui` (the detail's room) at `places`, for `view`, with the field's `draft`.
pub(super) fn show(ui: &mut Ui, places: &Places, view: View, draft: &mut Draft, palette: Palette) {
    let painter = ui.painter().clone();
    places.line.draw(&painter, palette, false);
    let field = places.line.control;
    let radius = DIALOG_FIELD_RADIUS.min(field.height() / 2.0);
    painter.rect_filled(field, radius, palette.field);
    painter.rect_stroke(field, radius, egui::Stroke::new(HAIRLINE, palette.on_glass.gamma_multiply(FIELD_EDGE_OPACITY)), egui::StrokeKind::Inside);
    let before = draft.text.clone();
    // Esc stays with the field (egui's own Esc would take the keyboard away first): `steer` puts the old value back.
    widgets::field_keeping(ui, field, &mut draft.text, &DEFAULT_WATCH_INTERVAL.to_string(), Icon::Clock, palette, field_id(), true);
    if draft.text != before {
        draft.editing = true;
        draft.error = None;
    }
    let at = places.watched;
    draw_icon(&painter, pos2(at.left() + ICON / 2.0, at.center().y), Icon::Eye, ICON, palette.quiet);
    let words = pos2(at.left() + ICON + ICON_GAP, at.center().y);
    painter.text(words, Align2::LEFT_CENTER, watching_words(view.watched), font(TEXT_SMALL, FontFamily::Proportional), palette.quiet_small);
}

/// Does what the field asked of `repos`, once: saved, the field follows the core again; a mistake stays in it with the
/// core's sentence under it.
pub(super) fn apply(Asked(text): Asked, repos: &mut Repos, draft: &mut Draft) {
    match repos.set_watch_interval_text(&text) {
        Ok(()) => draft.put_back(View::of(repos)),
        Err(error) => draft.error = Some(error),
    }
}

/// The window lost its focus: the field keeps its text and its mistake and saves nothing; it only gives up the
/// keyboard (the caller takes it), and its losing it is not taken for moving on.
pub(super) fn window_left(draft: &mut Draft) {
    draft.had_focus = false;
}

/// What the field holds when Updating is no longer shown (Settings closed, another category, a dialog of the core's
/// took the overlay): saved when it is right, dropped when it is not; the field then follows the core again. A right
/// one the core could not write is said on the status line, in the core's words. (When the window loses its focus,
/// nothing is settled: [`window_left`].)
pub(super) fn settle(draft: &mut Draft, repos: &mut Repos) {
    if draft.editing
        && config::parse_watch_interval(&draft.text).is_ok()
        && let Err(error) = repos.set_watch_interval_text(&draft.text)
    {
        repos.say(error, true);
    }
    if draft.editing || draft.error.is_some() || draft.had_focus {
        draft.put_back(View::of(repos));
    }
}
