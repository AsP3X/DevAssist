//! Go to a tool ([`super::Panel::Palette`]): a glass pane at the top centre of the window, under the top row, with a
//! field ("Go to a tool") and under it the places the window can go to ([`spots`]): the four pages, the four
//! categories of Settings, "Help" and "Version". Each row shows the place's icon, its name and a few words on it in the quiet
//! colour; the highlighted row is filled. What is typed narrows the list by the core's rule (`places::matches`: names
//! first, then the words), and the highlight goes to the first match; "No place by that name." when nothing matches.
//!
//! It opens with all places shown and the page the window is on highlighted. Up and Down move the highlight, round
//! from one end to the other; Enter or a click on a row goes there; Esc (a fresh press without modifiers) and a click
//! on the scrim close it. The palette key opens and closes it ([`super::before`]). Everything typed is the field's: no
//! key reaches the page beneath, and `,` and `?` are text here.
//!
//! The design does not draw the palette: it is built to the window's menus and dialogs (a dialog's glass and field,
//! rows filled as Settings' categories are).

use devassist_core::keys::{Key as ComboKey, KeyCombo};
use devassist_core::places::{self, Place};
use egui::{Align2, Color32, Event, FontFamily, Id, Key, Modifiers, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2};

use super::{Category, Panel};
use crate::assets::{self, Icon};
use crate::overlay;
use crate::shell::{Command, Page};
use crate::theme::{
    BAR_HEIGHT, DIALOG_FIELD_HEIGHT, DIALOG_MARGIN, FIELD_EDGE_OPACITY, HAIRLINE, HOVER_OPACITY, ICON, ICON_GAP, INSET, MENU_ROW_RADIUS, PALETTE_GAP,
    PALETTE_NAME, PALETTE_PAD, PALETTE_ROW, PALETTE_ROW_PAD, PALETTE_WIDTH, Palette, TEXT,
};
use crate::widgets::{self, draw_icon, font};

/// The field's hint, and the name of the sidebar's row and Home's field that open the palette.
pub const HINT: &str = "Go to a tool";
/// What the palette says when nothing matches what was typed.
pub const NOTHING: &str = "No place by that name.";

/// Where a place of the palette leads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Goes {
    /// A page of the window.
    Page(Page),
    /// Settings, on a category.
    Settings(Category),
    /// Help: the window's keys.
    Help,
}

impl Goes {
    /// What the window does when a person goes there: a page closes the palette and shows that page; a category of
    /// Settings opens Settings there, and Help opens Help, in the palette's place.
    #[must_use]
    pub(crate) fn commands(self) -> Vec<Command> {
        match self {
            Goes::Page(page) => vec![Command::ClosePanel, Command::Go(page)],
            Goes::Settings(category) => vec![Command::Open(Panel::Settings(category))],
            Goes::Help => vec![Command::Open(Panel::Help)],
        }
    }
}

/// A place of the palette: its name, a few words on it, its icon and where it leads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spot {
    /// Its name.
    pub name: &'static str,
    /// A few words on it, shown in the quiet colour; typing finds them too.
    pub about: &'static str,
    /// Its icon: the sidebar's for a page, the column's for a category.
    pub icon: Icon,
    /// Where it leads.
    pub goes: Goes,
}

/// The words on each page, in [`Page::ALL`]'s order.
const PAGE_WORDS: [&str; 4] = [
    "How your clones stand and what runs now",
    "Your local clones, their branches and what is new",
    "What runs now and what waits",
    "What the last update did, task by task",
];

/// The words on each category of Settings, in [`Category::ALL`]'s order.
const CATEGORY_WORDS: [&str; 4] = [
    "Settings: the theme, the backdrop and its blur",
    "Settings: accounts, pinned repositories, clones",
    "Settings: how often watched repositories are pulled",
    "Settings: the window's title and the settings file",
];

/// "Version": `DevAssist` in Settings, where the version card is.
const VERSION: Spot = Spot {
    name: "Version",
    about: "The version you run, and whether a newer one is out",
    icon: Icon::RefreshCw,
    goes: Goes::Settings(Category::DevAssist),
};

/// "Help": the window's keys, with the sidebar's icon for it.
const HELP: Spot = Spot { name: "Help", about: "The window's keys, page by page", icon: Icon::CircleHelp, goes: Goes::Help };

/// The places the palette lists, in its order: the four pages, the four categories of Settings, "Help", then
/// "Version".
#[must_use]
pub fn spots() -> Vec<Spot> {
    let pages =
        Page::ALL.into_iter().zip(PAGE_WORDS).map(|(page, about)| Spot { name: page.name(), about, icon: page.icon(), goes: Goes::Page(page) });
    let categories = Category::ALL.into_iter().zip(CATEGORY_WORDS).map(|(category, about)| Spot {
        name: category.name(),
        about,
        icon: category.icon(),
        goes: Goes::Settings(category),
    });
    pages.chain(categories).chain([HELP, VERSION]).collect()
}

/// The places `filter` lets through, by their index in [`spots`], in the order the core's rule gives (names that hold
/// it first, then words that do).
#[must_use]
pub fn matches(filter: &str) -> Vec<usize> {
    let spots = spots();
    let listed: Vec<Place<'_>> = spots.iter().map(|spot| Place { name: spot.name, about: spot.about }).collect();
    places::matches(filter, &listed)
}

/// The place in the list of `matches` (indexes into [`spots`]) of the page `page`: where the highlight starts when the
/// palette opens. The first when the page is not listed.
#[must_use]
pub fn start(matches: &[usize], page: Page) -> usize {
    let spots = spots();
    matches.iter().position(|index| spots[*index].goes == Goes::Page(page)).unwrap_or(0)
}

/// The place `by` rows below `at` (above, when negative) in a list of `count`, round from one end to the other.
#[must_use]
pub fn step(at: usize, by: isize, count: usize) -> usize {
    let Ok(count) = isize::try_from(count) else { return at };
    if count == 0 {
        return 0;
    }
    let at = isize::try_from(at).unwrap_or(0) + by;
    usize::try_from(at.rem_euclid(count)).unwrap_or(0)
}

/// The key cap names of `combo` as Home's field shows them: its name (`KeyCombo::label`) split at each `-`, each part
/// with a capital ("ctrl-p" gives "Ctrl" and "P", "alt-shift-f2" gives "Alt", "Shift" and "F2"). Help draws every key
/// by the same rule ([`caps_of`]).
#[must_use]
pub fn key_caps(combo: &KeyCombo) -> Vec<String> {
    caps_of(&combo.label())
}

/// The key cap names of the key named `name` as the settings file names keys: `name` split at each `-`, each part
/// with a capital ("shift-u" gives "Shift" and "U", "`PgUp`" stays "`PgUp`").
#[must_use]
pub fn caps_of(name: &str) -> Vec<String> {
    name.split('-').filter(|part| !part.is_empty()).map(widgets::capitalised).collect()
}

/// Whether a press of `key` with `modifiers` held is `combo`: the same letter, digit or F-key, with exactly the Ctrl,
/// Alt and Shift `combo` names (Cmd is no part of any).
#[must_use]
pub fn is_key(combo: &KeyCombo, key: Key, modifiers: Modifiers) -> bool {
    let name = match combo.key {
        ComboKey::Char(letter) => letter.to_ascii_uppercase().to_string(),
        ComboKey::F(number) => format!("F{number}"),
    };
    Key::from_name(&name) == Some(key)
        && modifiers.ctrl == combo.ctrl
        && modifiers.alt == combo.alt
        && modifiers.shift == combo.shift
        && !modifiers.mac_cmd
}

/// Takes the presses of `combo` from this frame's input (a held key's repeats too, which do nothing); says whether one
/// was fresh. A key that acts does so once while held: holding it neither opens and closes nor flickers.
#[must_use]
pub fn take_key(ctx: &egui::Context, combo: &KeyCombo) -> bool {
    ctx.input_mut(|input| {
        let mut fresh = false;
        input.events.retain(|event| match event {
            Event::Key { key, pressed: true, repeat, modifiers, .. } if is_key(combo, *key, *modifiers) => {
                fresh |= !*repeat;
                false
            }
            _ => true,
        });
        fresh
    })
}

/// What the palette keeps between frames: what was typed, the highlighted row and the first row shown.
#[derive(Clone, Debug, Default)]
pub struct State {
    /// What was typed in the field.
    pub(super) text: String,
    /// The highlighted row, as its place in the list of matches; none until the palette is first drawn (it then
    /// starts on the page the window is on).
    highlight: Option<usize>,
    /// The first match shown, when not all fit.
    top: usize,
}

impl State {
    /// The palette with `text` typed and the highlight on the first match, as typing leaves it: for the pictures.
    #[cfg(test)]
    pub(crate) fn typed(text: &str) -> State {
        State { text: text.to_owned(), highlight: Some(0), top: 0 }
    }

    /// The highlighted row's place among the matches, once drawn.
    #[cfg(test)]
    pub(crate) fn highlight(&self) -> Option<usize> {
        self.highlight
    }
}

/// Where the parts of the palette are.
#[derive(Clone, Debug, PartialEq)]
pub struct Places {
    /// The whole pane.
    pub pane: Rect,
    /// The field, across its top.
    pub field: Rect,
    /// The rows under it, from the top: one for each place, as many as fit.
    pub rows: Vec<Rect>,
}

/// `count` as points' worth of rows.
fn rows_of(count: usize) -> f32 {
    f32::from(u16::try_from(count).unwrap_or(u16::MAX))
}

/// Where the palette's parts are in `window`: a pane [`PALETTE_WIDTH`] wide (less in a narrower window, never closer
/// than [`DIALOG_MARGIN`] to an edge), centred across it, its top the top row's bottom and the inset under it; as high
/// as the field and a row for every place, so typing never changes it (its glass is baked once); cut at the bottom to
/// the room left, where only the rows that fit are shown.
#[must_use]
pub fn places(window: Rect) -> Places {
    let count = spots().len();
    let width = PALETTE_WIDTH.min(window.width() - 2.0 * DIALOG_MARGIN).max(0.0);
    let top = window.top() + INSET + BAR_HEIGHT + INSET;
    let wanted = 2.0 * PALETTE_PAD + DIALOG_FIELD_HEIGHT + PALETTE_GAP + rows_of(count) * PALETTE_ROW;
    let bottom = (top + wanted).min(window.bottom() - DIALOG_MARGIN).max(top);
    let left = window.center().x - width / 2.0;
    let pane = Rect::from_min_max(pos2(left, top), pos2(left + width, bottom));
    let inside = pane.shrink(PALETTE_PAD);
    let field = Rect::from_min_size(inside.min, vec2(inside.width(), DIALOG_FIELD_HEIGHT));
    let rows = (0..count)
        .map(|index| {
            Rect::from_min_size(pos2(inside.left(), field.bottom() + PALETTE_GAP + rows_of(index) * PALETTE_ROW), vec2(inside.width(), PALETTE_ROW))
        })
        .take_while(|row| row.bottom() <= inside.bottom() + 1e-3)
        .collect();
    Places { pane, field, rows }
}

/// The id of the palette's field, which has the keyboard while the palette is open.
#[must_use]
pub fn field_id() -> Id {
    Id::unique("palette-field")
}

/// The id of the row of the place at `index` of [`spots`].
fn row_id(index: usize) -> Id {
    Id::unique(("palette-row", index))
}

/// The keys the palette reads before its field: how far Up and Down move the highlight (a held key repeats), whether
/// Enter was pressed fresh, and whether Esc was (fresh, without modifiers). The field never sees them.
fn keys(ui: &Ui) -> (isize, bool, bool) {
    let moved = ui.input_mut(|input| {
        let mut by = 0;
        input.events.retain(|event| match event {
            Event::Key { key: Key::ArrowUp, pressed: true, modifiers, .. } if modifiers.is_none() => {
                by -= 1;
                false
            }
            Event::Key { key: Key::ArrowDown, pressed: true, modifiers, .. } if modifiers.is_none() => {
                by += 1;
                false
            }
            _ => true,
        });
        by
    });
    let enter = super::rows::take_key(ui, Key::Enter);
    let escape = super::rows::take_key(ui, Key::Escape);
    (moved, enter, escape)
}

/// Draws the palette at `places` on the overlay in `ui`, in `palette`, with what it keeps (`state`); `page` is the page
/// the window is on (highlighted when it opens) and `scrim` whether the scrim was clicked in this frame. Gives what the
/// window should do: go to a place, or close the palette.
pub(crate) fn show(ui: &mut Ui, places: &Places, palette: Palette, state: &mut State, page: Page, scrim: bool) -> Vec<Command> {
    let (moved, enter, escape) = keys(ui);
    // The field keeps the keyboard: Tab moves it nowhere else.
    overlay::walk(ui, &[field_id()]);
    ui.memory_mut(|memory| memory.request_focus(field_id()));
    let spots = spots();
    let before = state.text.clone();
    let radius = DIALOG_FIELD_HEIGHT / 2.0;
    ui.painter().rect_filled(places.field, radius, palette.field);
    let edge = Stroke::new(HAIRLINE, palette.on_glass.gamma_multiply(FIELD_EDGE_OPACITY));
    ui.painter().rect_stroke(places.field, radius, edge, StrokeKind::Inside);
    widgets::field(ui, places.field, &mut state.text, HINT, Icon::Search, palette, field_id());
    let found = matches(&state.text);
    let mut at = if state.text == before { state.highlight.unwrap_or_else(|| start(&found, page)) } else { 0 };
    at = step(at, moved, found.len());
    state.highlight = Some(at);
    if moved != 0 || state.text != before {
        ui.ctx().request_repaint();
    }
    // The highlighted row stays in view when not all rows fit.
    let shown = places.rows.len().max(1);
    if at < state.top {
        state.top = at;
    } else if at >= state.top + shown {
        state.top = at + 1 - shown;
    }
    state.top = state.top.min(found.len().saturating_sub(shown));

    let mut went = None;
    let painter = ui.painter().with_clip_rect(places.pane.intersect(ui.clip_rect()));
    if found.is_empty()
        && let Some(row) = places.rows.first()
    {
        let at = pos2(row.left() + PALETTE_ROW_PAD, row.center().y);
        painter.text(at, Align2::LEFT_CENTER, NOTHING, font(TEXT, FontFamily::Proportional), palette.quiet);
    }
    for (slot, row) in places.rows.iter().enumerate() {
        let Some(&index) = found.get(state.top + slot) else { break };
        if spot_row(ui, &painter, *row, (index, &spots[index]), state.top + slot == at, palette) {
            went = Some(index);
        }
    }
    if enter {
        went = went.or_else(|| found.get(at).copied());
    }
    let asked = match went {
        Some(index) => spots[index].goes.commands(),
        None if escape || scrim => vec![Command::ClosePanel],
        None => Vec::new(),
    };
    if !asked.is_empty() {
        ui.ctx().request_repaint();
    }
    asked
}

/// Draws the row of the place `spot` (at `index` of [`spots`]) at `row` with `painter`, filled when `lit`: its icon, its
/// name and its words in the quiet colour, cut to the row. Says whether a person clicked it.
fn spot_row(ui: &Ui, painter: &egui::Painter, row: Rect, (index, spot): (usize, &Spot), lit: bool, palette: Palette) -> bool {
    let response = ui.interact(row.intersect(painter.clip_rect()), row_id(index), Sense::CLICK);
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, lit, spot.name));
    let hover = widgets::hover_fill(&response, Color32::TRANSPARENT, palette.on_glass.gamma_multiply(HOVER_OPACITY));
    widgets::fill_unless_clear(painter, row, MENU_ROW_RADIUS, if lit { palette.selection } else { hover });
    let icon_centre = pos2(row.left() + PALETTE_ROW_PAD + ICON / 2.0, row.center().y);
    draw_icon(painter, icon_centre, spot.icon, ICON, palette.on_glass);
    let name_left = icon_centre.x + ICON / 2.0 + ICON_GAP;
    let medium = font(TEXT, assets::medium_family());
    let name = widgets::ellipsis_in(painter, spot.name, &medium, PALETTE_NAME);
    painter.text(pos2(name_left, row.center().y), Align2::LEFT_CENTER, name, medium, palette.on_glass);
    let about_left = name_left + PALETTE_NAME + ICON_GAP;
    let regular = font(TEXT, FontFamily::Proportional);
    let about = widgets::ellipsis_in(painter, spot.about, &regular, row.right() - PALETTE_ROW_PAD - about_left);
    painter.text(pos2(about_left, row.center().y), Align2::LEFT_CENTER, about, regular, palette.quiet);
    overlay::fresh_click(ui, &response)
}
