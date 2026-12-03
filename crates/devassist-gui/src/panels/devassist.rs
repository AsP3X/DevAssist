//! Settings' `DevAssist` (not drawn; built to the Settings rows' pattern): the version card ([`super::version`]), then
//! the rows "Look for a newer version at start" (a switch), "Title" (a field) and "Settings file" (its path, cut in the
//! middle to fit, with "Open the settings file").
//!
//! The switch saves on the press. The title's field saves on Enter or when it loses the keyboard; any text is right
//! (empty means `DevAssist`), so a mistake can only be a write that failed: the core's sentence then stays under the
//! field. Esc puts the old value back. What it holds when Settings closes, shows another category, or gives way to a
//! dialog of the core's is saved ([`settle`]); when the window loses its focus it keeps its text and saves nothing.

use devassist_core::config::APP_NAME;
use devassist_core::repos::form::Field;
use devassist_core::repos::state::Repos;
use egui::{Color32, Id, Key, Painter, Rect, Sense, Ui, Vec2, vec2};

use super::rows::{self, Line};
use super::settings::OPEN_FILE;
use super::version::{self, Card, Shown, Version};
use crate::assets::Icon;
use crate::overlay::Kind;
use crate::theme::{
    APPEARANCE_SWITCH_ROOM, BUTTON_HEIGHT, BUTTON_PAD, DIALOG_FIELD_RADIUS, FIELD_EDGE_OPACITY, HAIRLINE, Palette, SETTING_FIELD, SETTING_ROW_GAP,
    SETTINGS_DETAIL_GAP, SWITCH,
};
use crate::widgets;

/// The switch's row: its title.
pub const LOOK_AT_START: &str = "Look for a newer version at start";
/// The switch's row: what it does.
pub const LOOK_ABOUT: &str = "Each start asks GitHub quietly. A newer version shows at the right end of the status bar.";
/// The title's row: its title.
pub const TITLE: &str = "Title";
/// The settings file's row: its title.
pub const FILE: &str = "Settings file";
/// What "Open the settings file" says when there is no settings file yet (the core writes it at the first change).
pub const NO_FILE_YET: &str = "There is no settings file yet. DevAssist writes it the first time a setting is changed.";

/// What `DevAssist` shows, as the core and the updater have it now.
#[derive(Clone, Debug, PartialEq)]
pub struct View {
    /// What the version card shows.
    pub card: Shown,
    /// Whether the window looks for a newer version at start.
    pub update_check: bool,
    /// The title the person chose; empty when it is the default.
    pub title: String,
    /// The settings file's path.
    pub path: String,
}

impl View {
    /// What `repos` and `version` have.
    #[must_use]
    pub fn of(repos: &Repos, version: &Version) -> View {
        View {
            card: version.shown(repos.running_len() > 0),
            update_check: repos.update_check(),
            title: repos.custom_title.clone().unwrap_or_default(),
            path: repos.config_path.display().to_string(),
        }
    }
}

/// The title's field, kept between frames.
#[derive(Clone, Debug, Default)]
pub struct Draft {
    /// What the field shows: the core's value, or what is typed.
    pub text: String,
    /// The core's sentence when what was typed could not be saved, under the field until the text changes.
    pub error: Option<String>,
    /// Something was typed that is not saved yet.
    pub editing: bool,
    /// The field had the keyboard in the last frame.
    had_focus: bool,
}

impl Draft {
    /// The field shows the core's value again; what was typed and its mistake go.
    fn put_back(&mut self, title: &str) {
        *self = Draft { text: title.to_owned(), ..Draft::default() };
    }
}

/// What `DevAssist` keeps between frames: the title's field, and how far the card's lines are scrolled (back at their
/// top when the card says something else).
#[derive(Clone, Debug, Default)]
pub struct State {
    /// The title's field.
    pub draft: Draft,
    /// How far the card's lines are scrolled down.
    pub notes_scroll: f32,
    /// The card's headline the scroll is for.
    notes_of: String,
}

/// What a press or a key in `DevAssist` asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Asked {
    /// `Repos::set_update_check`.
    UpdateCheck(bool),
    /// `Repos::set_title_text` with what is typed.
    Title(String),
    /// Open the settings file, as the categories' foot row does.
    OpenFile,
    /// A button of the version card.
    Card(version::Asked),
}

/// The id of the switch.
#[must_use]
pub fn switch_id() -> Id {
    Id::unique("devassist-look-at-start")
}

/// The id of the title's field.
#[must_use]
pub fn field_id() -> Id {
    Id::unique("devassist-title")
}

/// The id of "Open the settings file" in the file's row.
#[must_use]
pub fn open_id() -> Id {
    Id::unique("devassist-open-file")
}

/// The controls Tab walks, in their order: the card's buttons that take a press, the switch, the field, the button.
#[must_use]
pub fn ids(view: &View) -> Vec<Id> {
    let mut ids = version::ids(&view.card);
    ids.extend([switch_id(), field_id(), open_id()]);
    ids
}

/// Where `DevAssist`'s parts are.
#[derive(Clone, Debug)]
pub struct Places {
    /// The version card.
    pub card: Card,
    /// The three rows: Look for a newer version at start, Title, Settings file.
    pub lines: [Line; 3],
    /// The switch (its hit area).
    pub switch: Rect,
    /// The title's field.
    pub field: Rect,
    /// "Open the settings file".
    pub open: Rect,
    /// The settings file's path as its row shows it: cut in the middle to fit.
    pub path: String,
    /// How tall all of it is, unscrolled.
    pub height: f32,
}

impl Places {
    /// Where the control `id` is, when it is one of `DevAssist`'s.
    #[must_use]
    pub fn control(&self, id: Id) -> Option<Rect> {
        let button = self.card.buttons.iter().enumerate().find(|(at, _)| version::button_id(*at) == id).map(|(_, (rect, ..))| *rect);
        button.or_else(|| {
            [(switch_id(), self.switch), (field_id(), self.field), (open_id(), self.open)].into_iter().find(|(of, _)| *of == id).map(|(_, rect)| rect)
        })
    }
}

/// Where `DevAssist`'s parts are in the detail's `content`, scrolled `scroll` points down, for `view` and the title's
/// `draft`, laid out with `painter`'s faces: the card, then [`SETTINGS_DETAIL_GAP`] under it the three rows.
#[must_use]
pub fn places(painter: &Painter, content: Rect, scroll: f32, view: &View, draft: &Draft) -> Places {
    let (left, width) = (content.left(), content.width());
    let top = content.top() - scroll;
    let card = version::card(painter, (left, top, width), &view.card);
    let switch_size = Vec2::from(SWITCH) + Vec2::splat(2.0 * APPEARANCE_SWITCH_ROOM);
    let look = rows::line(painter, (left, card.rect.bottom() + SETTINGS_DETAIL_GAP, width), (LOOK_AT_START, LOOK_ABOUT), switch_size, None);
    let mistake = draft.error.as_deref().map(|error| (error, Color32::PLACEHOLDER));
    let title = rows::line(painter, (left, look.rect.bottom(), width), (TITLE, Field::Title.hint()), Vec2::from(SETTING_FIELD), mistake);
    let open_size = vec2(widgets::plain_width(painter, OPEN_FILE, BUTTON_PAD).min(rows::control_room(width)), BUTTON_HEIGHT);
    let room = (width - open_size.x - SETTING_ROW_GAP).max(0.0);
    let path = widgets::path_to_fit_in(painter, &view.path, &widgets::font(crate::theme::TEXT_SMALL, egui::FontFamily::Proportional), room);
    let file = rows::line(painter, (left, title.rect.bottom(), width), (FILE, &path), open_size, None);
    let (switch, field, open, height) = (look.control, title.control, file.control, file.rect.bottom() - top);
    Places { card, lines: [look, title, file], switch, field, open, path, height }
}

/// Before `DevAssist` is drawn, after the controls' Tab walk: the field follows the core while nothing is typed in it;
/// Enter asks to save what is typed and Esc puts the old value back (both taken before the field sees them); a field
/// that lost the keyboard asks to save as Enter does. The wheel over the card's lines scrolls them while they do not
/// fit; elsewhere over `view_rect` (the detail's room) it moves `scroll`, kept within what does not fit of `content`, as
/// a control given the keyboard out of view does. Gives the places at the new scroll, and what the field asked for.
pub(super) fn steer(ui: &Ui, content: Rect, view_rect: Rect, view: &View, state: &mut State, scroll: &mut f32) -> (Places, Option<Asked>) {
    let draft = &mut state.draft;
    if !draft.editing && draft.text != view.title {
        widgets::put_cursor_at_end(ui.ctx(), field_id(), &view.title);
        draft.text.clone_from(&view.title);
    }
    let has = ui.memory(|memory| memory.has_focus(field_id()));
    let mut asked = None;
    // Esc also while the field holds a title not saved without the keyboard (kept when the window lost its focus):
    // taken before Settings sees it, it puts the old title back and does not close Settings.
    let open = draft.editing || draft.error.is_some();
    if (has || open) && rows::take_key(ui, Key::Escape) {
        draft.put_back(&view.title);
        widgets::put_cursor_at_end(ui.ctx(), field_id(), &draft.text);
        ui.memory_mut(|memory| memory.surrender_focus(field_id()));
    } else {
        // Enter is the field's also when a Tab in the same frame moved the keyboard on: it presses nothing else then.
        let enter = (has || draft.had_focus) && rows::take_key(ui, Key::Enter);
        if draft.editing && (enter || (draft.had_focus && !has)) {
            asked = Some(Asked::Title(draft.text.clone()));
        }
    }
    draft.had_focus = has && ui.memory(|memory| memory.has_focus(field_id()));
    if state.notes_of != view.card.words.headline {
        state.notes_of.clone_from(&view.card.words.headline);
        state.notes_scroll = 0.0;
    }
    let painter = ui.painter();
    let most = (places(painter, content, 0.0, view, &state.draft).height - content.height()).max(0.0);
    // The card's lines take the wheel while they do not fit and the pointer is over them.
    let notes = places(painter, content, *scroll, view, &state.draft).card.lines.filter(|lines| lines.most > 0.0);
    let over_notes = notes.as_ref().is_some_and(|lines| ui.rect_contains_pointer(lines.view.intersect(view_rect)));
    if let (true, Some(lines)) = (over_notes, &notes) {
        state.notes_scroll = (state.notes_scroll - ui.input(|input| input.smooth_scroll_delta().y)).clamp(0.0, lines.most);
    }
    let focused = ui.memory(egui::Memory::focused);
    let draft = &state.draft;
    rows::steer_with(ui, (view_rect, !over_notes), most, scroll, |scroll| {
        focused.and_then(|id| places(painter, content, scroll, view, draft).control(id))
    });
    (places(painter, content, *scroll, view, &state.draft), asked)
}

/// Draws `DevAssist` in `ui` (the detail's room) at `places`, for `view`, with what `state` keeps. Gives what a person
/// asked for, in order.
pub(super) fn show(ui: &mut Ui, places: &Places, view: &View, state: &mut State, palette: Palette) -> Vec<Asked> {
    let mut asked = Vec::new();
    asked.extend(version::draw(ui, &places.card, state.notes_scroll, palette).map(Asked::Card));
    let painter = ui.painter().clone();
    for (at, line) in places.lines.iter().enumerate() {
        line.draw(&painter, palette, at + 1 == places.lines.len());
    }
    if widgets::switch(ui, places.switch, (view.update_check, LOOK_AT_START), palette, switch_id()) {
        asked.push(Asked::UpdateCheck(!view.update_check));
    }
    let field = places.field;
    let radius = DIALOG_FIELD_RADIUS.min(field.height() / 2.0);
    painter.rect_filled(field, radius, palette.field);
    painter.rect_stroke(field, radius, egui::Stroke::new(HAIRLINE, palette.on_glass.gamma_multiply(FIELD_EDGE_OPACITY)), egui::StrokeKind::Inside);
    let draft = &mut state.draft;
    let before = draft.text.clone();
    // Esc stays with the field (egui's own Esc would take the keyboard away first): `steer` puts the old value back.
    widgets::field_keeping(ui, field, &mut draft.text, APP_NAME, Icon::PanelLeft, palette, field_id(), true);
    if draft.text != before {
        draft.editing = true;
        draft.error = None;
    }
    if widgets::button(ui, places.open, OPEN_FILE, Kind::Plain, palette, open_id()) {
        asked.push(Asked::OpenFile);
    }
    // The path cut to fit shows all of it on hover.
    let file = &places.lines[2];
    if places.path != view.path {
        let about = Rect::from_min_size(file.words.min, file.words.size());
        ui.interact(about.intersect(ui.clip_rect()), Id::unique("devassist-path"), Sense::hover()).on_hover_text(&view.path);
    }
    asked
}

/// Does what the switch or the field asked of `repos`, once: the field saved follows the core again; one the core could
/// not write keeps what was typed with the core's sentence under it.
///
/// # Errors
/// The core's sentence when the switch could not be saved; the core then still has the old value.
pub(super) fn apply(asked: &Asked, repos: &mut Repos, draft: &mut Draft) -> Result<(), String> {
    match asked {
        Asked::UpdateCheck(on) => repos.set_update_check(*on),
        Asked::Title(text) => {
            match repos.set_title_text(text) {
                Ok(()) => draft.put_back(&repos.custom_title.clone().unwrap_or_default()),
                Err(error) => draft.error = Some(error),
            }
            Ok(())
        }
        Asked::OpenFile | Asked::Card(_) => Ok(()),
    }
}

/// What the field holds when `DevAssist` is no longer shown (Settings closed, another category, a dialog of the core's
/// took the overlay) or the window closes: saved (every title is right); the field then follows the core again. One the
/// core could not write is said on the status line, in the core's words.
pub(super) fn settle(draft: &mut Draft, repos: &mut Repos) {
    if draft.editing
        && let Err(error) = repos.set_title_text(&draft.text)
    {
        repos.say(error, true);
    }
    if draft.editing || draft.error.is_some() || draft.had_focus {
        draft.put_back(&repos.custom_title.clone().unwrap_or_default());
    }
}

/// The window lost its focus: the field keeps its text and saves nothing; it only gives up the keyboard (the caller
/// takes it), and its losing it is not taken for moving on.
pub(super) fn window_left(draft: &mut Draft) {
    draft.had_focus = false;
}
