//! Settings' Appearance (the drawing's "9 · Settings, appearance"): the theme, the backdrop and its blur.
//!
//! Three theme tiles show each theme as a small window on the backdrop the window shows now; six backdrop tiles show
//! each picture with its name and place. The chosen tile of each row is ringed in the accent, the chosen theme with a
//! tick too. "Change with the time of day" lets the clock choose the picture (`backdrop = time`): its tiles then ring
//! the one the clock chose, and a press on a tile turns it off by choosing that picture. "Blur the backdrop" turns the
//! blur on or off. A choice the command line made (`--light`, `--dark`, `--backdrop`, `--no-blur`) wins: its controls
//! are off and say so.
//!
//! A press asks for one setter of the core ([`Asked`]); the panels call it. What the controls show is what the core
//! has. Left and Right move among the tiles of a row; Enter or Space chooses; Tab walks every control. The detail
//! scrolls when it does not fit: only what is in view is drawn.

use devassist_core::config::{BACKDROP_BY_TIME, BACKDROPS, Look, Theme};
use egui::{
    Align2, Color32, CornerRadius, Event, FontFamily, Id, Key, Painter, Rect, Response, Sense, Stroke, StrokeKind, TextureHandle, Ui, Vec2, pos2,
    vec2,
};

use crate::assets::{self, Icon};
use crate::launch::{Overrides, Shown};
use crate::theme::{
    APPEARANCE_ABOUT_LINE, APPEARANCE_BACKDROP_HEIGHT, APPEARANCE_FOOT, APPEARANCE_GAP, APPEARANCE_HEADING, APPEARANCE_LABEL_LINE,
    APPEARANCE_LINE_GAP, APPEARANCE_MARK_LINE, APPEARANCE_RING, APPEARANCE_SWITCH_ROOM, APPEARANCE_TEXT_GAP, APPEARANCE_THEME_HEIGHT,
    APPEARANCE_TICK, APPEARANCE_TICK_ICON, APPEARANCE_TICK_INSET, APPEARANCE_TILE_RADIUS, BUTTON_OFF_OPACITY, FOCUS_GAP, FOCUS_RING, HOVER_OPACITY,
    MOCK_BAR, MOCK_CONTENT_LEFT, MOCK_DARK, MOCK_INSET, MOCK_LIGHT, MOCK_NIGHT, MOCK_PANEL_TOP, MOCK_RADIUS, MOCK_SIDEBAR, Palette,
    SETTINGS_DETAIL_GAP, SWITCH, TEXT, TEXT_SMALL,
};
use crate::widgets::{self, draw_icon, font};

/// The heading over the theme tiles.
pub const THEME: &str = "Theme";
/// The heading over the backdrop tiles.
pub const BACKDROP: &str = "Backdrop";
/// The words beside the switch that lets the clock choose the picture.
pub const BY_TIME: &str = "Change with the time of day";
/// The words beside the blur's switch.
pub const BLUR: &str = "Blur the backdrop";
/// What a control the command line set says.
pub const BY_COMMAND_LINE: &str = "Set by the command line";

/// The theme tiles, in the drawing's order: the theme, its name and what it is.
pub const THEMES: [(Theme, &str, &str); 3] = [
    (Theme::Light, "Light", "Bright glass, dark text"),
    (Theme::Dark, "Dark", "Dark glass, the backdrop dimmed"),
    (Theme::System, "System", "Follows your computer"),
];

/// The backdrop tiles, in the drawing's order: the backdrop's key, its name (the time of day it shows) and its place.
pub const PICTURES: [(&str, &str, &str); 6] = [
    ("lake", "Sunrise", "Alpine lake"),
    ("midday", "Midday", "Sea coast"),
    ("golden", "Golden hour", "Oak hills"),
    ("dusk", "Blue hour", "Fjord"),
    ("night", "Night", "Desert"),
    ("forest", "Foggy morning", "Beech forest"),
];

/// What a press in Appearance asks of the core: each is one setter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asked {
    /// `Repos::set_theme`.
    Theme(Theme),
    /// `Repos::set_backdrop`: a picture's key, or `time`.
    Backdrop(&'static str),
    /// `Repos::set_blur`.
    Blur(bool),
}

/// What Appearance shows: the settings' look as the core has it, the look the window shows (the clock's picture, the
/// computer's theme and the command line counted), and what the command line set.
#[derive(Clone, Debug)]
pub struct State {
    /// The settings' look, as the core has it.
    pub look: Look,
    /// The look the window shows.
    pub shown: Shown,
    /// What the command line set.
    pub overrides: Overrides,
}

impl State {
    /// The theme whose tile is chosen: the one the command line set (light or dark), else the settings'.
    #[must_use]
    pub fn theme(&self) -> Theme {
        match self.overrides.mode {
            Some(crate::theme::Mode::Light) => Theme::Light,
            Some(crate::theme::Mode::Dark) => Theme::Dark,
            None => self.look.theme,
        }
    }

    /// The backdrop whose tile is chosen: the picture the window shows (the clock's, while the clock chooses).
    #[must_use]
    pub fn backdrop(&self) -> &str {
        &self.shown.backdrop
    }

    /// Whether the clock chooses the picture.
    #[must_use]
    pub fn by_time(&self) -> bool {
        self.shown.by_time
    }

    /// Whether the command line set the theme, the backdrop, the blur: those controls are off.
    #[must_use]
    pub fn set_by_command_line(&self) -> (bool, bool, bool) {
        (self.overrides.mode.is_some(), self.overrides.backdrop.is_some(), self.overrides.no_blur)
    }
}

/// Where one tile's parts are.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tile {
    /// Its picture.
    pub picture: Rect,
    /// Its first line (the name).
    pub label: Rect,
    /// Its second line.
    pub about: Rect,
}

impl Tile {
    /// The whole tile: its picture and its words.
    #[must_use]
    pub fn whole(&self) -> Rect {
        self.picture.union(self.about)
    }
}

/// Where Appearance's parts are.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Places {
    /// "Theme".
    pub theme_heading: Rect,
    /// The theme tiles, in [`THEMES`]' order.
    pub themes: [Tile; 3],
    /// "Backdrop", with "Change with the time of day" and its switch at its right end.
    pub backdrop_heading: Rect,
    /// The switch of "Change with the time of day" (its hit area).
    pub time_switch: Rect,
    /// The backdrop tiles, in [`PICTURES`]' order.
    pub backdrops: [Tile; 6],
    /// The foot row: "Blur the backdrop" and its switch at its right end.
    pub foot: Rect,
    /// The blur's switch (its hit area).
    pub blur_switch: Rect,
    /// How tall all of it is, unscrolled.
    pub height: f32,
}

/// `count` as points' worth of tiles or gaps.
fn count(count: usize) -> f32 {
    f32::from(u16::try_from(count).unwrap_or(u16::MAX))
}

/// A row of `N` tiles across `width` from `left`, [`APPEARANCE_GAP`] apart, their pictures `height` high from `top`,
/// their two lines under them.
fn row<const N: usize>(left: f32, top: f32, width: f32, height: f32) -> [Tile; N] {
    let each = ((width - count(N - 1) * APPEARANCE_GAP) / count(N)).max(0.0);
    std::array::from_fn(|at| {
        let x = left + count(at) * (each + APPEARANCE_GAP);
        let picture = Rect::from_min_size(pos2(x, top), vec2(each, height));
        let label = Rect::from_min_size(pos2(x, picture.bottom() + APPEARANCE_TEXT_GAP), vec2(each, APPEARANCE_LABEL_LINE));
        let about = Rect::from_min_size(pos2(x, label.bottom() + APPEARANCE_LINE_GAP), vec2(each, APPEARANCE_ABOUT_LINE));
        Tile { picture, label, about }
    })
}

/// The hit area of a switch whose track's right end is at `right`, centred on `y`.
fn switch_at(right: f32, y: f32) -> Rect {
    let size = Vec2::from(SWITCH) + Vec2::splat(2.0 * APPEARANCE_SWITCH_ROOM);
    Rect::from_center_size(pos2(right - SWITCH[0] / 2.0, y), size)
}

/// How tall a row of tiles is with pictures `height` high: the picture and its two lines.
fn tiles_height(height: f32) -> f32 {
    height + APPEARANCE_TEXT_GAP + APPEARANCE_LABEL_LINE + APPEARANCE_LINE_GAP + APPEARANCE_ABOUT_LINE
}

/// Where Appearance's parts are in the detail's `content`, scrolled `scroll` points down: the theme (its heading, then
/// its three tiles), [`SETTINGS_DETAIL_GAP`] under it the backdrop (its heading with the clock's switch at its right,
/// then its six tiles), and the foot row at the content's bottom, or under the backdrop when there is no room.
#[must_use]
pub fn places(content: Rect, scroll: f32) -> Places {
    let (left, width) = (content.left(), content.width());
    let top = content.top() - scroll;
    let theme_heading = Rect::from_min_size(pos2(left, top), vec2(width, APPEARANCE_HEADING));
    let themes = row::<3>(left, theme_heading.bottom() + APPEARANCE_GAP, width, APPEARANCE_THEME_HEIGHT);
    let backdrop_top = theme_heading.bottom() + APPEARANCE_GAP + tiles_height(APPEARANCE_THEME_HEIGHT) + SETTINGS_DETAIL_GAP;
    let backdrop_heading = Rect::from_min_size(pos2(left, backdrop_top), vec2(width, APPEARANCE_HEADING));
    let time_switch = switch_at(backdrop_heading.right(), backdrop_heading.center().y);
    let backdrops = row::<6>(left, backdrop_heading.bottom() + APPEARANCE_GAP, width, APPEARANCE_BACKDROP_HEIGHT);
    let after = backdrop_heading.bottom() + APPEARANCE_GAP + tiles_height(APPEARANCE_BACKDROP_HEIGHT) + SETTINGS_DETAIL_GAP;
    // The foot keeps to the content's bottom (the drawing's `growDown`), never higher than the gap under the tiles.
    let foot_top = (content.bottom() - scroll - APPEARANCE_FOOT).max(after);
    let foot = Rect::from_min_size(pos2(left, foot_top), vec2(width, APPEARANCE_FOOT));
    let blur_switch = switch_at(foot.right(), foot.center().y);
    Places { theme_heading, themes, backdrop_heading, time_switch, backdrops, foot, blur_switch, height: foot.bottom() - top }
}

/// How far Appearance scrolls at most in the detail's `content`: what does not fit.
#[must_use]
pub fn most_scroll(content: Rect) -> f32 {
    (places(content, 0.0).height - content.height()).max(0.0)
}

/// The id of a theme tile.
pub(super) fn theme_id(at: usize) -> Id {
    Id::unique(("appearance-theme", at))
}

/// The id of a backdrop tile.
pub(super) fn backdrop_id(at: usize) -> Id {
    Id::unique(("appearance-backdrop", at))
}

/// The id of the switch of "Change with the time of day".
pub(super) fn time_id() -> Id {
    Id::unique("appearance-time")
}

/// The id of the blur's switch.
pub(super) fn blur_id() -> Id {
    Id::unique("appearance-blur")
}

/// The controls Tab walks in `state`, in their order: the theme tiles, the clock's switch, the backdrop tiles, the
/// blur's switch; those the command line set are off and left out.
#[must_use]
pub(super) fn ids(state: &State) -> Vec<Id> {
    let (theme, backdrop, blur) = state.set_by_command_line();
    let mut ids = Vec::new();
    if !theme {
        ids.extend((0..THEMES.len()).map(theme_id));
    }
    if !backdrop {
        ids.push(time_id());
        ids.extend((0..PICTURES.len()).map(backdrop_id));
    }
    if !blur {
        ids.push(blur_id());
    }
    ids
}

/// Where the control `id` is in `places`, with its words for a tile.
fn control_rect(places: &Places, id: Id) -> Option<Rect> {
    if id == time_id() {
        return Some(places.time_switch);
    }
    if id == blur_id() {
        return Some(places.blur_switch);
    }
    let theme = (0..THEMES.len()).find(|at| theme_id(*at) == id).map(|at| places.themes[at].whole());
    theme.or_else(|| (0..PICTURES.len()).find(|at| backdrop_id(*at) == id).map(|at| places.backdrops[at].whole()))
}

/// Takes Left and Right from this frame's input while a tile has the keyboard, and gives it to the tile beside it in
/// its row (kept at the row's ends). Tiles the command line set are not reached: they are off.
fn arrows(ui: &Ui, state: &State) {
    let Some(focused) = ui.memory(egui::Memory::focused) else { return };
    let (theme, backdrop, _) = state.set_by_command_line();
    let rows: [(bool, Vec<Id>); 2] = [(theme, (0..THEMES.len()).map(theme_id).collect()), (backdrop, (0..PICTURES.len()).map(backdrop_id).collect())];
    let Some((_, row, at)) = rows.iter().find_map(|(off, row)| row.iter().position(|id| *id == focused).map(|at| (off, row, at))) else {
        return;
    };
    let mut at = at;
    ui.input_mut(|input| {
        input.events.retain(|event| match event {
            Event::Key { key: Key::ArrowLeft, pressed: true, modifiers, .. } if modifiers.is_none() => {
                at = at.saturating_sub(1);
                false
            }
            Event::Key { key: Key::ArrowRight, pressed: true, modifiers, .. } if modifiers.is_none() => {
                at = (at + 1).min(row.len() - 1);
                false
            }
            _ => true,
        });
    });
    if row[at] != focused {
        ui.memory_mut(|memory| memory.request_focus(row[at]));
    }
}

/// Before Appearance is drawn, after the controls' Tab walk: Left and Right among the tiles, the wheel over `view` (the
/// detail's room) and, in the frame the keyboard moves, the control that got it ([`super::rows::steer`]) move
/// `scroll`, kept within what does not fit of `content`. Gives the places at the new scroll.
pub(super) fn steer(ui: &Ui, state: &State, content: Rect, view: Rect, scroll: &mut f32) -> Places {
    arrows(ui, state);
    let focused = ui.memory(egui::Memory::focused);
    super::rows::steer(ui, view, most_scroll(content), scroll, |scroll| focused.and_then(|id| control_rect(&places(content, scroll), id)));
    places(content, *scroll)
}

/// The part of a picture of `size` (its width over its height) that covers a rectangle of `cover`'s shape, about its
/// middle, in the picture's 0 to 1.
fn cover_uv(size: [u32; 2], cover: Rect) -> Rect {
    let picture = f64::from(size[0]) / f64::from(size[1].max(1));
    let wanted = f64::from(cover.width()) / f64::from(cover.height().max(1.0));
    #[expect(clippy::cast_possible_truncation, reason = "a share between 0 and 1")]
    let (u, v) = if wanted >= picture { (1.0, (picture / wanted) as f32) } else { ((wanted / picture) as f32, 1.0) };
    Rect::from_center_size(pos2(0.5, 0.5), vec2(u, v))
}

/// Paints `texture` (the small picture of a backdrop; the field's plain fill until it is made) covering `rect`, round at
/// [`APPEARANCE_TILE_RADIUS`], `opacity` strong.
fn paint_picture(painter: &Painter, rect: Rect, texture: Option<&TextureHandle>, palette: Palette, opacity: f32) {
    match texture {
        Some(texture) => {
            let size = texture.size().map(|side| u32::try_from(side).unwrap_or(u32::MAX));
            let shape = egui::epaint::RectShape::filled(rect, APPEARANCE_TILE_RADIUS, Color32::WHITE.gamma_multiply(opacity))
                .with_texture(texture.id(), cover_uv(size, rect));
            painter.add(shape);
        }
        None => {
            painter.rect_filled(rect, APPEARANCE_TILE_RADIUS, palette.field.gamma_multiply(opacity));
        }
    }
}

/// The mock window's three parts (sidebar, bar, panel) in a theme tile's `picture`, as the drawing's `mock` lays them.
#[must_use]
pub fn mock(picture: Rect) -> [Rect; 3] {
    let (left, top) = (picture.left(), picture.top());
    let sidebar = Rect::from_min_size(pos2(left + MOCK_INSET, top + MOCK_INSET), vec2(MOCK_SIDEBAR, picture.height() - 2.0 * MOCK_INSET));
    let bar = Rect::from_min_size(pos2(left + MOCK_CONTENT_LEFT, top + MOCK_INSET), Vec2::from(MOCK_BAR));
    let panel =
        Rect::from_min_max(pos2(left + MOCK_CONTENT_LEFT, top + MOCK_PANEL_TOP), pos2(picture.right() - MOCK_INSET, picture.bottom() - MOCK_INSET));
    [sidebar, bar, panel]
}

/// Paints the mock window in `picture` in `fill`.
fn paint_mock(painter: &Painter, picture: Rect, fill: Color32) {
    for part in mock(picture) {
        painter.rect_filled(part, MOCK_RADIUS, fill);
    }
}

/// Paints a theme tile's fills over its `picture`: the light theme's window; the dark theme's window over the picture
/// dimmed; the system's half of each, the dark half dimmed.
fn paint_theme(painter: &Painter, picture: Rect, theme: Theme, opacity: f32) {
    let (light, dark, night) = (MOCK_LIGHT.gamma_multiply(opacity), MOCK_DARK.gamma_multiply(opacity), MOCK_NIGHT.gamma_multiply(opacity));
    match theme {
        Theme::Light => paint_mock(painter, picture, light),
        Theme::Dark => {
            painter.rect_filled(picture, APPEARANCE_TILE_RADIUS, night);
            paint_mock(painter, picture, dark);
        }
        Theme::System => {
            let middle = picture.center().x;
            let left_half = Rect::from_min_max(picture.min, pos2(middle, picture.bottom()));
            let right_half = Rect::from_min_max(pos2(middle, picture.top()), picture.max);
            #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a round of a few points")]
            let round = APPEARANCE_TILE_RADIUS as u8;
            painter.rect_filled(right_half, CornerRadius { nw: 0, ne: round, sw: 0, se: round }, night);
            paint_mock(&painter.with_clip_rect(left_half.intersect(painter.clip_rect())), picture, light);
            paint_mock(&painter.with_clip_rect(right_half.intersect(painter.clip_rect())), picture, dark);
        }
    }
}

/// How a tile is drawn: chosen (ringed, its name in the medium face), with a tick (the theme tiles), off (the command
/// line set it).
#[derive(Clone, Copy)]
struct TileLook {
    chosen: bool,
    tick: bool,
    off: bool,
}

/// Draws the frame of a tile at `tile` over its picture, already painted: the hover's tint, the accent's ring and tick
/// when chosen, the focus ring, and its two lines `words`. Says whether a person pressed it (never when off).
fn tile_frame(ui: &mut Ui, tile: &Tile, id: Id, words: (&str, &str), how: TileLook, palette: Palette) -> bool {
    let response = (!how.off).then(|| ui.interact(tile.picture, id, Sense::click()));
    let painter = ui.painter().clone();
    if let Some(response) = &response {
        response.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, how.chosen, words.0));
        widgets::fill_unless_clear(
            &painter,
            tile.picture,
            APPEARANCE_TILE_RADIUS,
            widgets::hover_fill(response, Color32::TRANSPARENT, palette.on_glass.gamma_multiply(HOVER_OPACITY)),
        );
    }
    if how.chosen {
        // The white line between the ring and the picture first, then the ring over its outer part.
        let line = Stroke::new(APPEARANCE_RING + APPEARANCE_MARK_LINE, palette.on_dark_glass);
        painter.rect_stroke(tile.picture, APPEARANCE_TILE_RADIUS, line, StrokeKind::Inside);
        painter.rect_stroke(tile.picture, APPEARANCE_TILE_RADIUS, Stroke::new(APPEARANCE_RING, palette.accent), StrokeKind::Inside);
    }
    if how.chosen && how.tick {
        let centre = pos2(
            tile.picture.right() - APPEARANCE_TICK_INSET - APPEARANCE_TICK / 2.0,
            tile.picture.top() + APPEARANCE_TICK_INSET + APPEARANCE_TICK / 2.0,
        );
        // The white line round the tick first, between it and the picture.
        painter.circle_filled(centre, APPEARANCE_TICK / 2.0 + APPEARANCE_MARK_LINE, palette.on_dark_glass);
        painter.circle_filled(centre, APPEARANCE_TICK / 2.0, palette.accent);
        draw_icon(&painter, centre, Icon::Check, APPEARANCE_TICK_ICON, palette.on_dark_glass);
    }
    if response.as_ref().is_some_and(Response::has_focus) {
        let ring = Stroke::new(FOCUS_RING, palette.focus);
        painter.rect_stroke(tile.picture.expand(FOCUS_GAP), APPEARANCE_TILE_RADIUS + FOCUS_GAP, ring, StrokeKind::Outside);
    }
    let (ink, quiet) = if how.off {
        (palette.on_glass.gamma_multiply(BUTTON_OFF_OPACITY), palette.on_glass.gamma_multiply(BUTTON_OFF_OPACITY))
    } else {
        (palette.on_glass, palette.quiet_small)
    };
    let family = if how.chosen { assets::medium_family() } else { FontFamily::Proportional };
    let label_font = font(TEXT, family);
    let about_font = font(TEXT_SMALL, FontFamily::Proportional);
    let label = widgets::ellipsis_in(&painter, words.0, &label_font, tile.label.width());
    let about = widgets::ellipsis_in(&painter, words.1, &about_font, tile.about.width());
    let clip = painter.clip_rect();
    painter.with_clip_rect(tile.label.intersect(clip)).text(tile.label.left_center(), Align2::LEFT_CENTER, label, label_font, ink);
    painter.with_clip_rect(tile.about.intersect(clip)).text(tile.about.left_center(), Align2::LEFT_CENTER, about, about_font, quiet);
    response.is_some_and(|response| crate::overlay::fresh_click(ui, &response))
}

/// Draws a switch that is off (the command line set it) at `rect`, `on` or not, at [`BUTTON_OFF_OPACITY`]: it takes no
/// press and never the keyboard.
fn switch_off(painter: &Painter, rect: Rect, on: bool, palette: Palette) {
    let track = widgets::switch_track(rect);
    let fill = if on { palette.switch_on } else { palette.switch_off };
    painter.rect_filled(track, track.height() / 2.0, fill.gamma_multiply(BUTTON_OFF_OPACITY));
    let knob = widgets::switch_knob(track, if on { 1.0 } else { 0.0 });
    painter.circle_filled(knob.center(), knob.width() / 2.0, palette.on_dark_glass.gamma_multiply(BUTTON_OFF_OPACITY));
}

/// Draws a switch at `rect` for `id`, named `name` to a screen reader, `on` or not; off when the command line set it. Says whether a person pressed it.
fn a_switch(ui: &mut Ui, (rect, name): (Rect, &str), on: bool, off: bool, palette: Palette, id: Id) -> bool {
    if off {
        switch_off(ui.painter(), rect, on, palette);
        false
    } else {
        widgets::switch(ui, rect, (on, name), palette, id)
    }
}

/// Paints `words` in `ink` and `font` with their right end at `right`, centred on `y`; gives where their left end is.
fn words_left_of(painter: &Painter, right: f32, y: f32, words: &str, font_id: egui::FontId, ink: Color32) -> f32 {
    let rect = painter.text(pos2(right, y), Align2::RIGHT_CENTER, words, font_id, ink);
    rect.left()
}

/// Draws Appearance in `ui` (the detail's room, clipped to `view`) at `places`, for `state`, with the tiles' pictures
/// `textures` (by backdrop, as `BACKDROPS` orders them; `None` until they are made). Draws only what is in view. Gives
/// what a person pressed, in order.
pub(super) fn show(
    ui: &mut Ui,
    places: &Places,
    view: Rect,
    state: &State,
    textures: Option<&[Option<TextureHandle>]>,
    palette: Palette,
) -> Vec<Asked> {
    let mut asked = Vec::new();
    let (theme_off, backdrop_off, blur_off) = state.set_by_command_line();
    let painter = ui.painter().clone();
    let heading = font(TEXT, assets::medium_family());
    let small = font(TEXT_SMALL, FontFamily::Proportional);
    let texture_of = |key: &str| {
        let at = BACKDROPS.iter().position(|known| *known == key)?;
        textures.and_then(|textures| textures.get(at)).and_then(Option::as_ref)
    };
    let seen = |rect: Rect| rect.intersects(view);

    // The theme: its heading, then a tile for each theme over the picture the window shows.
    if seen(places.theme_heading) {
        let y = places.theme_heading.center().y;
        painter.text(places.theme_heading.left_center(), Align2::LEFT_CENTER, THEME, heading.clone(), palette.on_glass);
        if theme_off {
            words_left_of(&painter, places.theme_heading.right(), y, BY_COMMAND_LINE, small.clone(), palette.quiet_small);
        }
    }
    let chosen_theme = state.theme();
    let opacity = |off: bool| if off { BUTTON_OFF_OPACITY } else { 1.0 };
    for (at, ((theme, name, about), tile)) in THEMES.iter().zip(&places.themes).enumerate() {
        if !seen(tile.whole()) {
            keep_focus(ui, tile.picture, theme_id(at));
            continue;
        }
        let picture = painter.with_clip_rect(tile.picture.intersect(painter.clip_rect()));
        paint_picture(&picture, tile.picture, texture_of(state.backdrop()), palette, opacity(theme_off));
        paint_theme(&picture, tile.picture, *theme, opacity(theme_off));
        let how = TileLook { chosen: *theme == chosen_theme, tick: true, off: theme_off };
        if tile_frame(ui, tile, theme_id(at), (name, about), how, palette) {
            asked.push(Asked::Theme(*theme));
        }
    }

    // The backdrop: its heading with the clock's switch, then a tile for each picture.
    if seen(places.backdrop_heading) {
        let y = places.backdrop_heading.center().y;
        painter.text(places.backdrop_heading.left_center(), Align2::LEFT_CENTER, BACKDROP, heading.clone(), palette.on_glass);
        // Quiet, as the drawing has it (`quiet("Change with the time of day")`).
        let ink = if backdrop_off { palette.on_glass.gamma_multiply(BUTTON_OFF_OPACITY) } else { palette.quiet };
        let words = words_left_of(
            &painter,
            places.time_switch.left() - (APPEARANCE_GAP - APPEARANCE_SWITCH_ROOM),
            y,
            BY_TIME,
            font(TEXT, FontFamily::Proportional),
            ink,
        );
        if backdrop_off {
            words_left_of(&painter, words - APPEARANCE_GAP, y, BY_COMMAND_LINE, small.clone(), palette.quiet_small);
        }
        if a_switch(ui, (places.time_switch, BY_TIME), state.by_time(), backdrop_off, palette, time_id()) {
            // Off, the picture the clock chose now stays.
            asked.push(Asked::Backdrop(if state.by_time() { picture_key(state.backdrop()) } else { BACKDROP_BY_TIME }));
        }
    }
    for (at, ((key, name, place), tile)) in PICTURES.iter().zip(&places.backdrops).enumerate() {
        if !seen(tile.whole()) {
            keep_focus(ui, tile.picture, backdrop_id(at));
            continue;
        }
        let picture = painter.with_clip_rect(tile.picture.intersect(painter.clip_rect()));
        paint_picture(&picture, tile.picture, texture_of(key), palette, opacity(backdrop_off));
        let how = TileLook { chosen: *key == state.backdrop(), tick: false, off: backdrop_off };
        if tile_frame(ui, tile, backdrop_id(at), (name, place), how, palette) {
            asked.push(Asked::Backdrop(key));
        }
    }

    // The foot: the blur's switch at its right end.
    if seen(places.foot) {
        let y = places.foot.center().y;
        let ink = if blur_off { palette.on_glass.gamma_multiply(BUTTON_OFF_OPACITY) } else { palette.on_glass };
        words_left_of(
            &painter,
            places.blur_switch.left() - (APPEARANCE_GAP - APPEARANCE_SWITCH_ROOM),
            y,
            BLUR,
            font(TEXT, FontFamily::Proportional),
            ink,
        );
        if blur_off {
            painter.text(places.foot.left_center(), Align2::LEFT_CENTER, BY_COMMAND_LINE, small, palette.quiet_small);
        }
        if a_switch(ui, (places.blur_switch, BLUR), state.shown.blur, blur_off, palette, blur_id()) {
            asked.push(Asked::Blur(!state.shown.blur));
        }
    }
    // The switches out of view keep the keyboard they have.
    if !seen(places.backdrop_heading) {
        keep_focus(ui, places.time_switch, time_id());
    }
    if !seen(places.foot) {
        keep_focus(ui, places.blur_switch, blur_id());
    }
    asked
}

/// Keeps the keyboard on the control `id` at `rect` while it is out of view and so not drawn: egui takes the focus from a
/// control it does not see in a frame, and the wheel may scroll the control with the keyboard away. Nothing is drawn,
/// and nothing is pressed.
fn keep_focus(ui: &mut Ui, rect: Rect, id: Id) {
    if ui.memory(|memory| memory.has_focus(id)) {
        let _ = ui.interact(rect, id, Sense::click());
    }
}

/// The key of the picture `key` names, as the tiles have it (the default one for a key no tile has).
fn picture_key(key: &str) -> &'static str {
    PICTURES.iter().map(|(known, ..)| *known).find(|known| *known == key).unwrap_or(PICTURES[0].0)
}

/// The part of a picture of `size` that covers `rect`: for the tests of the cover.
#[cfg(test)]
pub(super) fn uv_for(size: [u32; 2], rect: Rect) -> Rect {
    cover_uv(size, rect)
}
