//! Settings ([`super::Panel::Settings`]): a dialog over the window, as the drawing has it (`settingsDialog`). Its header
//! says "Settings" and that changes are saved at once, with a round close button; a column at its left lists the four
//! categories ([`Category`]), the open one filled, with "Open the settings file" at its foot; the open category's
//! settings are at its right: Appearance ([`super::appearance`]), GitHub ([`super::github`]), Updating
//! ([`super::updating`]) and `DevAssist` ([`super::devassist`]). The detail scrolls when its settings do not fit.
//!
//! When the settings file has a mistake (nothing is loaded), the detail shows the mistake instead, with "Open the
//! settings file" and "Read it again", and no control that would write.
//!
//! Esc, a click on the scrim and the close button close it. Up and Down move to the category above or below, Ctrl-Tab
//! and Ctrl-Shift-Tab to the next or the one before, round from one end to the other, while no text field has the
//! keyboard. Tab walks its buttons. A press asks for something ([`Asked`]); the panels do it.

use egui::{Align2, Color32, Event, FontFamily, Id, Key, Painter, Rect, Response, Sense, Stroke, StrokeKind, Ui, Vec2, pos2, vec2};

use super::{Category, appearance, devassist, github, updating};
use crate::assets::{self, Icon};
use crate::dialogs::Header;
use crate::overlay::{self, Kind};
use crate::session::Session;
use crate::theme::{
    APPEARANCE_GAP, BAR_HEIGHT, BUTTON_GAP, BUTTON_HEIGHT, BUTTON_PAD, DIALOG_GAP, DIALOG_MARGIN, DIALOG_TITLE, FOCUS_GAP, FOCUS_RING, HAIRLINE,
    HOVER_OPACITY, ICON, ICON_GAP, INSET, LINE_OPACITY, Palette, RADIUS_ROW, SETTINGS_CATEGORIES, SETTINGS_CATEGORY_GAP, SETTINGS_CATEGORY_PAD,
    SETTINGS_CATEGORY_ROW, SETTINGS_CATEGORY_ROW_PAD, SETTINGS_CLOSE, SETTINGS_DETAIL_PAD, SETTINGS_HEADER, SETTINGS_HEADER_GAP, SETTINGS_HEADER_PAD,
    SETTINGS_SIZE, TEXT, TEXT_SMALL,
};
use crate::widgets::{self, draw_icon, font};

/// The dialog's title.
pub const TITLE: &str = "Settings";
/// The quiet note in its header.
pub const SAVED: &str = "Changes are saved at once";
/// The row at the foot of the categories, and the button beside the mistake of a broken settings file.
pub const OPEN_FILE: &str = "Open the settings file";
/// The button that reads a broken settings file again.
pub const READ_AGAIN: &str = "Read it again";
/// What the close button says on hover and to a screen reader.
const CLOSE: &str = "Close";

/// What a press or a key in Settings asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Asked {
    /// Close Settings.
    Close,
    /// Show this category.
    Show(Category),
    /// Open the settings file with the system's own program.
    OpenFile,
    /// Read the settings file again.
    ReadAgain,
    /// Change a setting of Appearance (one setter of the core).
    Set(appearance::Asked),
    /// Change a setting of GitHub (one setter of the core).
    GitHub(github::Asked),
    /// Change the minutes between pulls (Updating: one setter of the core).
    Updating(updating::Asked),
    /// A setting of `DevAssist` (one setter of the core), "Open the settings file" in its row, or a button of the
    /// version card.
    DevAssist(devassist::Asked),
}

/// What Settings draws of Appearance: its state, and the tiles' pictures (by backdrop; `None` until they are made).
#[derive(Clone, Copy)]
pub(super) struct Appearance<'a> {
    /// What Appearance shows.
    pub(super) state: &'a appearance::State,
    /// The tiles' pictures on this context.
    pub(super) textures: Option<&'a [Option<egui::TextureHandle>]>,
}

/// What Settings draws in its detail for the open category, while something is loaded: what the category shows and
/// what it keeps between frames.
pub(super) enum Detail<'a> {
    /// Nothing: nothing is loaded.
    Empty,
    /// Appearance.
    Appearance(Appearance<'a>),
    /// GitHub: what the core has, and the fields.
    GitHub(&'a github::View, &'a mut github::State),
    /// Updating: what the core has, and the field of minutes.
    Updating(updating::View, &'a mut updating::Draft),
    /// `DevAssist`: what the core and the updater have, and what it keeps.
    DevAssist(&'a devassist::View, &'a mut devassist::State),
}

impl Detail<'_> {
    /// The category it is the detail of; none for nothing.
    fn category(&self) -> Option<Category> {
        match self {
            Detail::Empty => None,
            Detail::Appearance(_) => Some(Category::Appearance),
            Detail::GitHub(..) => Some(Category::GitHub),
            Detail::Updating(..) => Some(Category::Updating),
            Detail::DevAssist(..) => Some(Category::DevAssist),
        }
    }
}

/// Where the parts of Settings are.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Places {
    /// The whole pane.
    pub pane: Rect,
    /// The header row, across the pane's top.
    pub header: Rect,
    /// The room of the title, from the header's left padding to the close button's gap.
    pub title: Rect,
    /// The round close button.
    pub close: Rect,
    /// The column of categories, at the pane's left under the header.
    pub categories: Rect,
    /// The row of each category, in [`Category::ALL`]'s order.
    pub rows: [Rect; 4],
    /// "Open the settings file", at the column's foot.
    pub file: Rect,
    /// The detail: the rest of the pane under the header.
    pub detail: Rect,
    /// The detail inside its padding, where the open category's settings stand.
    pub content: Rect,
}

/// `count` as points' worth of rows.
fn rows(count: usize) -> f32 {
    f32::from(u16::try_from(count).unwrap_or(u16::MAX))
}

/// Where the parts of Settings are in `window`: a [`SETTINGS_SIZE`] pane centred in it (cut to the room a dialog has in
/// a smaller window, `overlay::dialog_rect`), but never higher than the top row's bottom and the inset under it (the
/// window's own buttons stay pressable above an overlay), and cut at the bottom to the room left. Its bottom is never
/// lower than [`INSET`] above the bottom of the page's panel (`shell::layout`): all of Settings lies over the panel,
/// and its glass, which blurs what lies near it, keeps clear of the bare wallpaper and the status bar under the
/// panel, where its quiet words and switches would miss their contrast in the dark theme. What no longer fits in the
/// detail scrolls. The header [`SETTINGS_HEADER`] high across its top, the categories' column [`SETTINGS_CATEGORIES`]
/// wide at its left (its rows from the top, "Open the settings file" at its foot), the detail beside it.
#[must_use]
pub fn places(window: Rect) -> Places {
    // Under the top row, whose window buttons and drag area stay pressable above an overlay: its top at least the
    // row's bottom and the inset under it, cut at the bottom to the room a dialog keeps there and to the inset above
    // the panel's bottom. In any window the app allows, the panel's bottom does not depend on the sidebar or the
    // toolbar. Where the window has room for the drawing's size there, neither cut moves it.
    let centred = overlay::dialog_rect(window, Vec2::from(SETTINGS_SIZE));
    let top = centred.top().max(window.top() + INSET + BAR_HEIGHT + INSET);
    let panel_bottom = window.top() + crate::shell::layout(window.size(), true, false).panel.bottom();
    let floor = (window.bottom() - DIALOG_MARGIN).min(panel_bottom - INSET);
    let bottom = (top + centred.height()).min(floor).max(top);
    let pane = Rect::from_min_max(pos2(centred.left(), top), pos2(centred.right(), bottom));
    let header = Rect::from_min_size(pane.min, vec2(pane.width(), SETTINGS_HEADER.min(pane.height())));
    let close_centre = pos2(header.right() - SETTINGS_HEADER_PAD[1] - SETTINGS_CLOSE / 2.0, header.center().y);
    let close = Rect::from_center_size(close_centre, Vec2::splat(SETTINGS_CLOSE));
    let title_left = header.left() + SETTINGS_HEADER_PAD[0];
    let title = Rect::from_min_max(pos2(title_left, header.top()), pos2((close.left() - SETTINGS_HEADER_GAP).max(title_left), header.bottom()));
    let body = Rect::from_min_max(pos2(pane.left(), header.bottom()), pane.max);
    let categories = Rect::from_min_size(body.min, vec2(SETTINGS_CATEGORIES.min(body.width()), body.height()));
    let inside = categories.shrink(SETTINGS_CATEGORY_PAD);
    let row_rects: [Rect; 4] = std::array::from_fn(|index| {
        let top = inside.top() + rows(index) * (SETTINGS_CATEGORY_ROW + SETTINGS_CATEGORY_GAP);
        Rect::from_min_size(pos2(inside.left(), top), vec2(inside.width(), SETTINGS_CATEGORY_ROW))
    });
    let file = Rect::from_min_max(pos2(inside.left(), (inside.bottom() - SETTINGS_CATEGORY_ROW).max(inside.top())), inside.max);
    let detail = Rect::from_min_max(pos2(categories.right(), body.top()), body.max);
    let [top, right, bottom, left] = SETTINGS_DETAIL_PAD;
    let content = Rect::from_min_max(pos2(detail.left() + left, detail.top() + top), pos2(detail.right() - right, detail.bottom() - bottom));
    Places { pane, header, title, close, categories, rows: row_rects, file, detail, content }
}

/// The mistake of a broken settings file in the detail: its words, and where they and the two buttons stand.
#[derive(Clone, Debug)]
pub(super) struct Broken {
    /// "The settings file has a mistake" and the core's sentence under it.
    header: Header,
    /// Where they stand.
    words: Rect,
    /// "Open the settings file".
    open: Rect,
    /// "Read it again".
    read: Rect,
}

/// Settings as planned before the bake: the category it shows, where its parts are, and the mistake of a broken
/// settings file when nothing is loaded.
#[derive(Clone, Debug)]
pub(super) struct Plan {
    /// The category it shows.
    pub(super) category: Category,
    /// Where its parts are.
    pub(super) places: Places,
    /// The mistake, when the settings file has one.
    broken: Option<Broken>,
}

/// Settings on `category` in `window` for `session`, its words laid out with `painter`'s faces.
pub(super) fn plan(painter: &Painter, window: Rect, session: &Session, category: Category) -> Plan {
    let places = places(window);
    let broken = match session {
        Session::Broken(message) => Some(broken_places(painter, places.content, message)),
        Session::Live(_) | Session::Demo(_) => None,
    };
    Plan { category, places, broken }
}

/// Where the mistake `message` and its two buttons stand in the detail's `content`: the words at its top, the buttons
/// [`DIALOG_GAP`] under them at its left.
fn broken_places(painter: &Painter, content: Rect, message: &str) -> Broken {
    let header = Header::new(painter, crate::repos_screen::BROKEN, message, content.width());
    let words = Rect::from_min_size(content.min, vec2(content.width(), header.height()));
    let top = words.bottom() + DIALOG_GAP;
    let open = Rect::from_min_size(pos2(content.left(), top), vec2(widgets::plain_width(painter, OPEN_FILE, BUTTON_PAD), BUTTON_HEIGHT));
    let read = Rect::from_min_size(pos2(open.right() + BUTTON_GAP, top), vec2(widgets::plain_width(painter, READ_AGAIN, BUTTON_PAD), BUTTON_HEIGHT));
    Broken { header, words, open, read }
}

/// Where the mistake's buttons stand in `plan`, when it shows one: "Open the settings file" and "Read it again".
#[cfg(test)]
pub(super) fn broken_buttons(plan: &Plan) -> Option<(Rect, Rect)> {
    plan.broken.as_ref().map(|broken| (broken.open, broken.read))
}

/// The id of the close button.
pub(super) fn close_id() -> Id {
    Id::unique("settings-close")
}

/// The id of "Open the settings file" at the categories' foot.
pub(super) fn file_id() -> Id {
    Id::unique("settings-file")
}

/// The id of the mistake's "Open the settings file".
fn open_id() -> Id {
    Id::unique("settings-broken-open")
}

/// The id of the mistake's "Read it again".
fn read_id() -> Id {
    Id::unique("settings-broken-read")
}

/// The id of a category's row.
fn row_id(category: Category) -> Id {
    Id::unique(("settings-category", category))
}

/// Takes from this frame's input the keys that change the category, in order: Up and Down (one place, kept at the
/// ends; a held key repeats) and Ctrl-Tab and Ctrl-Shift-Tab (one place, round). Each comes as how far, and whether
/// round. None while a text field has the keyboard.
fn category_keys(ui: &Ui) -> Vec<(isize, bool)> {
    if ui.ctx().text_edit_focused() {
        return Vec::new();
    }
    ui.input_mut(|input| {
        let mut steps = Vec::new();
        input.events.retain(|event| match event {
            Event::Key { key: Key::ArrowUp, pressed: true, modifiers, .. } if modifiers.is_none() => {
                steps.push((-1, false));
                false
            }
            Event::Key { key: Key::ArrowDown, pressed: true, modifiers, .. } if modifiers.is_none() => {
                steps.push((1, false));
                false
            }
            Event::Key { key: Key::Tab, pressed: true, modifiers, .. } if modifiers.ctrl && !modifiers.alt => {
                steps.push((if modifiers.shift { -1 } else { 1 }, true));
                false
            }
            _ => true,
        });
        steps
    })
}

/// Draws Settings as `plan` places it on the overlay in `ui`, in `palette`, with `said` (what the last "Open the
/// settings file" or setting could not do) under the detail; `scrim` is whether the scrim was clicked in this frame;
/// `detail` is what the open category shows while something is loaded, and `scroll` how far its detail is scrolled.
/// Gives what a person asked for, in order.
pub(super) fn show(
    ui: &mut Ui,
    plan: &Plan,
    palette: Palette,
    (said, scrim): (Option<&str>, bool),
    detail: Detail<'_>,
    scroll: &mut f32,
) -> Vec<Asked> {
    let places = &plan.places;
    let mut asked = Vec::new();
    let mut category = plan.category;
    for (by, round) in category_keys(ui) {
        category = category.step(by, round);
    }
    // A category's detail is drawn only on its category, over a session that has something loaded.
    let mut detail = detail;
    if detail.category().is_some_and(|of| of != category || of != plan.category) || plan.broken.is_some() {
        detail = Detail::Empty;
    }
    let mut ids = vec![close_id(), file_id()];
    if plan.broken.is_some() {
        ids.extend([open_id(), read_id()]);
    }
    match &detail {
        Detail::Empty => {}
        Detail::Appearance(shown) => ids.extend(appearance::ids(shown.state)),
        Detail::GitHub(view, state) => ids.extend(github::ids(view, state)),
        Detail::Updating(..) => ids.push(updating::field_id()),
        Detail::DevAssist(view, _) => ids.extend(devassist::ids(view)),
    }
    overlay::walk(ui, &ids);
    let painter = ui.painter().clone();
    // What the last press could not do, under the detail; Appearance keeps clear of it.
    let said =
        said.map(|said| painter.layout(said.to_owned(), font(TEXT_SMALL, FontFamily::Proportional), palette.danger_small, places.content.width()));
    let room = said.as_ref().map_or(places.content, |galley| {
        Rect::from_min_max(places.content.min, pos2(places.content.right(), places.content.bottom() - galley.size().y - APPEARANCE_GAP))
    });
    let line = Stroke::new(HAIRLINE, palette.on_glass.gamma_multiply(LINE_OPACITY));
    painter.hline(places.pane.x_range(), places.header.bottom() - HAIRLINE / 2.0, line);
    painter.vline(places.categories.right() - HAIRLINE / 2.0, places.categories.y_range(), line);

    // The header: the title, the note and the close button.
    let y = places.header.center().y;
    painter.with_clip_rect(places.title).text(
        pos2(places.title.left(), y),
        Align2::LEFT_CENTER,
        TITLE,
        font(DIALOG_TITLE, assets::medium_family()),
        palette.on_glass,
    );
    painter.with_clip_rect(places.title).text(
        pos2(places.title.right(), y),
        Align2::RIGHT_CENTER,
        SAVED,
        font(TEXT_SMALL, FontFamily::Proportional),
        palette.quiet_small,
    );
    if close_button(ui, places.close, palette) {
        asked.push(Asked::Close);
    }

    // The categories, the open one filled, and the file at their foot.
    for (category_at, row) in Category::ALL.into_iter().zip(places.rows) {
        if category_row(ui, row, category_at, category_at == category, palette) {
            category = category_at;
        }
    }
    if file_row(ui, places.file, palette) {
        asked.push(Asked::OpenFile);
    }

    // The detail: the mistake of a broken file, or the open category's settings.
    if let Some(broken) = &plan.broken {
        broken.header.draw(ui, broken.words, palette);
        if widgets::button(ui, broken.open, OPEN_FILE, Kind::Plain, palette, open_id()) {
            asked.push(Asked::OpenFile);
        }
        if widgets::button(ui, broken.read, READ_AGAIN, Kind::Main, palette, read_id()) {
            asked.push(Asked::ReadAgain);
        }
    }
    // The detail's room under the header's line: what scrolls is cut to it. With a sentence under it, the room ends
    // above the sentence.
    let bottom = if said.is_some() { room.bottom() } else { places.detail.bottom() };
    let view =
        Rect::from_min_max(pos2(places.detail.left(), places.detail.top() + HAIRLINE), pos2(places.detail.right(), bottom)).intersect(ui.clip_rect());
    asked.extend(draw_detail(ui, detail, (room, view), palette, scroll));
    if let Some(galley) = said {
        let at = pos2(places.content.left(), places.content.bottom() - galley.size().y);
        painter.with_clip_rect(places.content).galley(at, galley, palette.danger_small);
    }

    if category != plan.category {
        asked.push(Asked::Show(category));
    }
    // A fresh Esc with no modifiers: a held one's repeats (after a field took the first) and Shift-Esc close nothing.
    let escape = super::rows::take_key(ui, Key::Escape);
    if escape || scrim {
        asked.push(Asked::Close);
    }
    asked
}

/// Draws `detail` in the detail's `room` (where its settings stand), cut to `view` (the part that is seen),
/// scrolled `scroll` points down. Gives what a person asked for in it, in order.
fn draw_detail(ui: &mut Ui, detail: Detail<'_>, (room, view): (Rect, Rect), palette: Palette, scroll: &mut f32) -> Vec<Asked> {
    let mut asked = Vec::new();
    match detail {
        Detail::Empty => {}
        Detail::Appearance(shown) => {
            // Only what lies in the view is drawn.
            let at = appearance::steer(ui, shown.state, room, view, scroll);
            let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(view));
            inner.set_clip_rect(view);
            asked.extend(appearance::show(&mut inner, &at, view, shown.state, shown.textures, palette).into_iter().map(Asked::Set));
        }
        Detail::GitHub(shown, state) => {
            // Every control is drawn, cut to the view: one with the keyboard keeps it out of view too.
            let (at, keys) = github::steer(ui, room, view, shown, state, scroll);
            asked.extend(keys.into_iter().map(Asked::GitHub));
            let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(view));
            inner.set_clip_rect(view);
            asked.extend(github::show(&mut inner, &at, shown, state, palette).into_iter().map(Asked::GitHub));
        }
        Detail::Updating(shown, draft) => {
            let (at, key) = updating::steer(ui, room, view, shown, draft, scroll);
            asked.extend(key.map(Asked::Updating));
            let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(view));
            inner.set_clip_rect(view);
            updating::show(&mut inner, &at, shown, draft, palette);
        }
        Detail::DevAssist(shown, state) => {
            let (at, key) = devassist::steer(ui, room, view, shown, state, scroll);
            asked.extend(key.map(Asked::DevAssist));
            let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(view));
            inner.set_clip_rect(view);
            asked.extend(devassist::show(&mut inner, &at, shown, state, palette).into_iter().map(Asked::DevAssist));
        }
    }
    asked
}

/// The ring around a control with the keyboard's focus, round at `radius`.
fn focus_ring(painter: &Painter, rect: Rect, radius: f32, response: &Response, palette: Palette) {
    if response.has_focus() {
        painter.rect_stroke(rect.expand(FOCUS_GAP), radius + FOCUS_GAP, Stroke::new(FOCUS_RING, palette.focus), StrokeKind::Outside);
    }
}

/// Draws the round close button at `rect` (the selection's fill, an x); says whether a person pressed it.
fn close_button(ui: &mut Ui, rect: Rect, palette: Palette) -> bool {
    let response = ui.interact(rect, close_id(), Sense::click()).on_hover_text(CLOSE);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, CLOSE));
    let painter = ui.painter();
    let radius = rect.height() / 2.0;
    painter.circle_filled(rect.center(), radius, palette.selection);
    let hover = widgets::hover_fill(&response, Color32::TRANSPARENT, palette.on_glass.gamma_multiply(HOVER_OPACITY));
    if hover != Color32::TRANSPARENT {
        painter.circle_filled(rect.center(), radius, hover);
    }
    focus_ring(painter, rect, radius, &response, palette);
    draw_icon(painter, rect.center() + widgets::press_sink(&response), Icon::X, ICON, palette.on_glass);
    overlay::fresh_click(ui, &response)
}

/// Draws the row of `category` at `rect`, filled when it is `open` (in the medium face then); says whether a person
/// pressed it.
fn category_row(ui: &mut Ui, rect: Rect, category: Category, open: bool, palette: Palette) -> bool {
    let response = ui.interact(rect, row_id(category), Sense::CLICK);
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Tab, true, open, category.name()));
    let hover = widgets::hover_fill(&response, Color32::TRANSPARENT, palette.on_glass.gamma_multiply(HOVER_OPACITY));
    let fill = widgets::tint(ui.ctx(), response.id.with("open"), open, hover, palette.selection);
    let painter = ui.painter();
    widgets::fill_unless_clear(painter, rect, RADIUS_ROW, fill);
    let down = widgets::press_sink(&response);
    let icon_centre = pos2(rect.left() + SETTINGS_CATEGORY_ROW_PAD + ICON / 2.0, rect.center().y) + down;
    draw_icon(painter, icon_centre, category.icon(), ICON, palette.on_glass);
    let family = if open { assets::medium_family() } else { FontFamily::Proportional };
    painter.with_clip_rect(rect.intersect(ui.clip_rect())).text(
        pos2(icon_centre.x + ICON / 2.0 + ICON_GAP, rect.center().y + down.y),
        Align2::LEFT_CENTER,
        category.name(),
        font(TEXT, family),
        palette.on_glass,
    );
    overlay::fresh_click(ui, &response)
}

/// Draws "Open the settings file" at `rect`, in the quiet colour with its icon; says whether a person pressed it.
fn file_row(ui: &mut Ui, rect: Rect, palette: Palette) -> bool {
    let response = ui.interact(rect, file_id(), Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, OPEN_FILE));
    let painter = ui.painter();
    widgets::fill_unless_clear(
        painter,
        rect,
        RADIUS_ROW,
        widgets::hover_fill(&response, Color32::TRANSPARENT, palette.on_glass.gamma_multiply(HOVER_OPACITY)),
    );
    focus_ring(painter, rect, RADIUS_ROW, &response, palette);
    let down = widgets::press_sink(&response);
    let icon_centre = pos2(rect.left() + SETTINGS_CATEGORY_ROW_PAD + ICON / 2.0, rect.center().y) + down;
    draw_icon(painter, icon_centre, Icon::FileCog, ICON, palette.quiet);
    painter.with_clip_rect(rect.intersect(ui.clip_rect())).text(
        pos2(icon_centre.x + ICON / 2.0 + ICON_GAP, rect.center().y + down.y),
        Align2::LEFT_CENTER,
        OPEN_FILE,
        font(TEXT, FontFamily::Proportional),
        palette.quiet,
    );
    overlay::fresh_click(ui, &response)
}
