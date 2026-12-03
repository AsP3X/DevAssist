//! Help ([`super::Panel::Help`]): a dialog titled "Keys" over the window, [`HELP_WIDTH`] wide. It lists the window's
//! keys in sections (`crate::keys::sections`): "Everywhere", then the page the window is on, then the other pages. Each
//! row is a key, drawn as key caps (as Home's field draws the palette key), and its words beside it. The list scrolls
//! when it does not fit: the wheel over it, Up and Down a row, Page Up and Page Down a view, Home and End to an end.
//!
//! "Close", `?`, Esc, Enter and a click on the scrim close it. It needs nothing loaded: it works over a settings file
//! with a mistake too.
//!
//! The design does not draw Help: it is built to the window's dialogs (a dialog's glass, title and button) and to Home's
//! key caps.

use std::sync::Arc;

use devassist_core::keys::KeyCombo;
use egui::{Align2, Color32, FontFamily, Galley, Id, Key, Modifiers, Painter, Rect, Ui, pos2, vec2};

use crate::assets;
use crate::keys;
use crate::overlay::{self, Kind};
use crate::shell::{Command, Page};
use crate::theme::{
    BAR_HEIGHT, BUTTON_HEIGHT, DIALOG_GAP, DIALOG_MARGIN, DIALOG_PAD, DIALOG_TITLE, HELP_CAP_GAP, HELP_GAP, HELP_HEADING, HELP_KEY_GAP, HELP_KEYS,
    HELP_ROW, HELP_ROW_PAD, HELP_SECTION_GAP, HELP_TITLE_ROW, HELP_WIDTH, INSET, KEY_CAP_HEIGHT, KEY_CAP_PAD, KEY_CAP_RADIUS, KEY_TEXT, Palette,
    TEXT,
};
use crate::widgets::{self, font};

/// The dialog's title.
pub const TITLE: &str = "Keys";
/// Its one button.
pub const CLOSE: &str = "Close";

/// A line of Help's list, placed from the list's top as if it were not scrolled. It keeps its words, not their
/// layout: a layout points into egui's font atlas, which egui makes again when the look's text options change or the
/// atlas fills, so the lines in view are laid out in every frame they are drawn, from egui's own cache of layouts.
#[derive(Clone, Debug)]
pub enum Line {
    /// A section's title.
    Heading {
        /// Where its line starts.
        top: f32,
        /// The section's title.
        title: &'static str,
    },
    /// A key and its words.
    Row {
        /// Where its line starts.
        top: f32,
        /// How high it is: its words may take more than one line.
        height: f32,
        /// Every key of the row, each as its caps, each cap's name.
        keys: Vec<Vec<String>>,
        /// Its words, wrapped to their column.
        words: &'static str,
    },
}

impl Line {
    /// Where the line starts, from the list's top.
    #[must_use]
    pub fn top(&self) -> f32 {
        match self {
            Line::Heading { top, .. } | Line::Row { top, .. } => *top,
        }
    }

    /// How high the line is.
    #[must_use]
    pub fn height(&self) -> f32 {
        match self {
            Line::Heading { .. } => HELP_HEADING,
            Line::Row { height, .. } => *height,
        }
    }
}

/// Where Help's parts are.
#[derive(Clone, Debug)]
pub struct Places {
    /// The whole pane.
    pub pane: Rect,
    /// The title's row, across the pane's top.
    pub title: Rect,
    /// The room the list scrolls in.
    pub list: Rect,
    /// The row of the button, at the pane's foot.
    pub buttons: Rect,
    /// The list's lines, from the top.
    pub lines: Vec<Line>,
    /// How high all the lines are together.
    pub total: f32,
    /// How wide the words' column is: the words wrap to it.
    pub words_width: f32,
}

impl Places {
    /// How far the list can scroll: what does not fit in its room.
    #[must_use]
    pub fn most_scroll(&self) -> f32 {
        (self.total - self.list.height()).max(0.0)
    }
}

/// `count` as points' worth of lines.
fn lines_of(count: usize) -> f32 {
    f32::from(u16::try_from(count).unwrap_or(u16::MAX))
}

/// The words of a row of Help, wrapped to `width`, laid out with `painter`'s faces (from egui's cache when they were
/// laid out alike in this frame or the one before).
fn words_galley(painter: &Painter, words: &str, width: f32) -> Arc<Galley> {
    painter.layout(words.to_owned(), font(TEXT, FontFamily::Proportional), Color32::PLACEHOLDER, width.max(1.0))
}

/// The lines of `sections` placed with `painter`'s faces, the words wrapped to `words_width`, and how high they are
/// together: each section's title, then its rows, [`HELP_SECTION_GAP`] between two sections.
fn lines(painter: &Painter, sections: &[keys::Section], words_width: f32) -> (Vec<Line>, f32) {
    let mut lines = Vec::new();
    let mut top = 0.0;
    for (index, section) in sections.iter().enumerate() {
        if index > 0 {
            top += HELP_SECTION_GAP;
        }
        lines.push(Line::Heading { top, title: section.title });
        top += HELP_HEADING;
        for (keys, words) in &section.keys {
            let height = (words_galley(painter, words, words_width).size().y + 2.0 * HELP_ROW_PAD).max(HELP_ROW);
            lines.push(Line::Row { top, height, keys: keys::alternatives(keys), words });
            top += height;
        }
    }
    (lines, top)
}

/// What Help's list was laid out for: the window's rect, the page, whether a repository's forks are shown, the palette
/// key and the pixels per point. A list laid out for the same is the same.
#[derive(Clone, Debug, PartialEq)]
pub struct For {
    /// The window's rect.
    pub window: Rect,
    /// The page the window is on.
    pub page: Page,
    /// Whether a repository's forks are shown in the table's place.
    pub forks: bool,
    /// The palette key.
    pub palette_key: KeyCombo,
    /// How many pixels a point is.
    pub pixels_per_point: f32,
}

/// Help's list as it was last placed, and what for: it is placed again only when that changes. It keeps no layout
/// (see [`Line`]): an open Help at rest takes its lines' layouts from egui's cache.
#[derive(Debug, Default)]
pub struct Kept {
    /// The places last made, and what for.
    made: Option<(For, Arc<Places>)>,
    /// How many times the places were made, for the tests.
    #[cfg(test)]
    pub(crate) builds: usize,
}

impl Kept {
    /// Help's places for `wanted`, laid out with `painter`'s faces: those kept when they were made for the same,
    /// else made now and kept.
    pub fn places(&mut self, painter: &Painter, wanted: For) -> Arc<Places> {
        if let Some((made_for, places)) = &self.made
            && *made_for == wanted
        {
            return Arc::clone(places);
        }
        let places = Arc::new(places(painter, wanted.window, (wanted.page, wanted.forks), &wanted.palette_key));
        #[cfg(test)]
        {
            self.builds += 1;
        }
        self.made = Some((wanted, Arc::clone(&places)));
        places
    }
}

/// Where Help's parts are in `window` on `page` (`forks`: a repository's forks shown in the table's place) with the
/// palette key `palette_key`, its words laid out with `painter`'s faces: a pane [`HELP_WIDTH`] wide (less in a narrower
/// window), as high as its title, its whole list and its button (cut to the room a dialog has), centred, but never
/// higher than the top row's bottom and the inset under it, and cut at the bottom to the room left. The pane does not
/// depend on the page: every section is listed on every page, only their order changes, so its glass is baked once.
#[must_use]
pub fn places(painter: &Painter, window: Rect, (page, forks): (Page, bool), palette_key: &KeyCombo) -> Places {
    let width = HELP_WIDTH.min(window.width() - 2.0 * DIALOG_MARGIN).max(0.0);
    let words_width = width - 2.0 * DIALOG_PAD - HELP_KEYS - HELP_GAP;
    let (lines, total) = lines(painter, &keys::sections(page, forks, palette_key), words_width);
    let wanted = 2.0 * DIALOG_PAD + HELP_TITLE_ROW + DIALOG_GAP + total + DIALOG_GAP + BUTTON_HEIGHT;
    let centred = overlay::dialog_rect(window, vec2(HELP_WIDTH, wanted));
    let top = centred.top().max(window.top() + INSET + BAR_HEIGHT + INSET);
    let bottom = (top + centred.height()).min(window.bottom() - DIALOG_MARGIN).max(top);
    let whole = Rect::from_min_max(pos2(centred.left(), top), pos2(centred.right(), bottom));
    let inside = whole.shrink(DIALOG_PAD);
    let title = Rect::from_min_size(inside.min, vec2(inside.width(), HELP_TITLE_ROW.min(inside.height())));
    let buttons = Rect::from_min_max(pos2(inside.left(), (inside.bottom() - BUTTON_HEIGHT).max(title.bottom())), inside.max);
    let list_top = title.bottom() + DIALOG_GAP;
    let list = Rect::from_min_max(pos2(inside.left(), list_top), pos2(inside.right(), (buttons.top() - DIALOG_GAP).max(list_top)));
    Places { pane: whole, title, list, buttons, lines, total, words_width }
}

/// The id of the "Close" button.
pub(super) fn close_id() -> Id {
    Id::unique("help-close")
}

/// How far this frame's keys move the list, from `scroll` in a view `view` points high, with `most` the end: Up and
/// Down a row, Page Up and Page Down the view less a row, Home to the top and End to the end; their repeats too. Taken
/// from the input.
fn scroll_keys(ui: &Ui, scroll: f32, view: f32, most: f32) -> f32 {
    let page = (view - HELP_ROW).max(HELP_ROW);
    ui.input_mut(|input| {
        let mut scroll = scroll;
        for (key, step) in [(Key::ArrowDown, HELP_ROW), (Key::ArrowUp, -HELP_ROW), (Key::PageDown, page), (Key::PageUp, -page)] {
            scroll += step * lines_of(input.count_and_consume_key(Modifiers::NONE, key));
        }
        if input.count_and_consume_key(Modifiers::NONE, Key::Home) > 0 {
            scroll = 0.0;
        }
        if input.count_and_consume_key(Modifiers::NONE, Key::End) > 0 {
            scroll = most;
        }
        scroll
    })
}

/// Draws Help at `places` on the overlay in `ui`, in `palette`, its list scrolled `scroll` points down; `scrim` is
/// whether the scrim was clicked in this frame. Gives what the window should do: close it ("Close", `?`, Esc, Enter or
/// the scrim), or nothing.
pub(crate) fn show(ui: &mut Ui, places: &Places, palette: Palette, scroll: &mut f32, scrim: bool) -> Vec<Command> {
    overlay::walk(ui, &[close_id()]);
    // Fresh presses only: a held key's repeats close nothing (the `?` that opened it, held, does not close it).
    let closing = super::typed_key(ui.ctx(), '?') | super::rows::take_key(ui, Key::Escape) | super::rows::take_key(ui, Key::Enter);
    let before = *scroll;
    if ui.rect_contains_pointer(places.list) {
        *scroll -= ui.input(|input| input.smooth_scroll_delta().y);
    }
    *scroll = scroll_keys(ui, *scroll, places.list.height(), places.most_scroll()).clamp(0.0, places.most_scroll());
    if (*scroll - before).abs() > f32::EPSILON {
        ui.ctx().request_repaint();
    }

    let painter = ui.painter().clone();
    painter.with_clip_rect(places.title.intersect(ui.clip_rect())).text(
        pos2(places.title.left(), places.title.center().y),
        Align2::LEFT_CENTER,
        TITLE,
        font(DIALOG_TITLE, assets::medium_family()),
        palette.on_glass,
    );
    draw_list(&painter.with_clip_rect(places.list.intersect(ui.clip_rect())), places, *scroll, palette);

    let width = widgets::button_width(ui, CLOSE);
    let pressed =
        overlay::buttons(places.buttons, &[width]).first().is_some_and(|rect| widgets::button(ui, *rect, CLOSE, Kind::Main, palette, close_id()));
    if pressed || closing || scrim {
        ui.ctx().request_repaint();
        return vec![Command::ClosePanel];
    }
    Vec::new()
}

/// Draws the lines of `places` that lie in its list's room, scrolled `scroll` points down, with `painter` (cut to the
/// room): a section's title in the quiet colour; a row's keys as caps in the keys' column, its words beside them. Only
/// the lines in view are laid out, in this frame's font atlas.
pub(super) fn draw_list(painter: &Painter, places: &Places, scroll: f32, palette: Palette) {
    let list = places.list;
    let medium = font(TEXT, assets::medium_family());
    let small = font(KEY_TEXT, assets::medium_family());
    for line in &places.lines {
        let top = list.top() + line.top() - scroll;
        if top > list.bottom() || top + line.height() < list.top() {
            continue;
        }
        match line {
            Line::Heading { title, .. } => {
                let title = painter.layout_no_wrap((*title).to_owned(), medium.clone(), Color32::PLACEHOLDER);
                let at = pos2(list.left(), top + (HELP_HEADING - title.size().y) / 2.0);
                painter.galley(at, title, palette.quiet);
            }
            Line::Row { height, keys, words, .. } => {
                let y = top + height / 2.0;
                let keys_room = Rect::from_min_max(pos2(list.left(), top), pos2(list.left() + HELP_KEYS, top + height));
                let caps = painter.with_clip_rect(keys_room.intersect(painter.clip_rect()));
                let mut left = list.left();
                for key in keys {
                    for name in key {
                        let name = caps.layout_no_wrap(name.clone(), small.clone(), Color32::PLACEHOLDER);
                        let width = name.size().x + 2.0 * KEY_CAP_PAD;
                        let cap = Rect::from_min_size(pos2(left, y - KEY_CAP_HEIGHT / 2.0), vec2(width, KEY_CAP_HEIGHT));
                        caps.rect_filled(cap, KEY_CAP_RADIUS, palette.selection);
                        caps.galley(cap.center() - name.size() / 2.0, Arc::clone(&name), palette.on_glass);
                        left = cap.right() + HELP_CAP_GAP;
                    }
                    left += HELP_KEY_GAP - HELP_CAP_GAP;
                }
                let words = words_galley(painter, words, places.words_width);
                let at = pos2(list.left() + HELP_KEYS + HELP_GAP, y - words.size().y / 2.0);
                painter.galley(at, words, palette.on_glass);
            }
        }
    }
}
