//! The small pieces the screens are drawn with, painted as the shell paints (text and icons through a
//! [`Painter`]), not egui's stock widgets: a checkbox, text cut to the room it has, a glass capsule of actions, the
//! glass text field (whose text editing is egui's own), a dialog's folder field with the folders that match under
//! it, and a dialog's button.

use std::hash::Hash;

use egui::text::{CCursor, CCursorRange};
use egui::text_edit::TextEditState;
use egui::{
    Align2, Color32, Context, Direction, Event, EventFilter, FontFamily, FontId, Frame, Id, Key, Layout, Margin, Modifiers, Painter, PointerButton,
    Pos2, Rect, Response, RichText, Role, Sense, Stroke, StrokeKind, TextEdit, Ui, UiBuilder, Vec2, WidgetInfo, pos2, vec2,
};

use crate::assets::{self, Icon};
use crate::baker::Want;
use crate::motion::{self, Ease};
use crate::overlay::Kind;
use crate::repos_view::shorten_path;
use crate::shell::Wants;
use crate::theme::{
    self, ACTION_GAP, ACTION_HEIGHT, ACTION_PAD, BUTTON_OFF_OPACITY, BUTTON_PAD, BUTTON_RADIUS, CAPSULE_GAP, CAPSULE_PAD, CHECK_MARK, CHECKBOX,
    CHECKBOX_STROKE_OPACITY, DIALOG_FIELD_HEIGHT, DIALOG_FIELD_RADIUS, DIVIDER_HEIGHT, DIVIDER_OPACITY, DIVIDER_WIDTH, FIELD_EDGE_OPACITY, FIELD_PAD,
    FOCUS_GAP, FOCUS_RING, FOLDER_GAP, FOLDER_INSET_PAD, FOLDER_PICK, FOLDER_ROW, FOLDER_ROWS, HAIRLINE, HOVER_OPACITY, ICON, ICON_GAP, LABEL_PAD,
    MAIN_ACTION_PAD, MOTION_PRESS, MOTION_TINT, PRESS_SINK, Palette, RADIUS_SMALL, SEGMENT_COUNT_GAP, SEGMENT_PAD, SWITCH, SWITCH_KNOB, SWITCH_PAD,
    Surface, TEXT, TEXT_SMALL,
};

/// The mark that ends a text cut short.
const ELLIPSIS: &str = "…";

/// What a checkbox shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tick {
    /// Empty.
    Off,
    /// Ticked.
    On,
    /// Some of what it stands for is ticked.
    Some,
}

/// Draws a checkbox in `state` for the hit area `rect` and returns what the pointer did to it. The box, a
/// [`CHECKBOX`] square, sits at the left of `rect`, centred on its height, as the design's check column holds it;
/// all of `rect` that is inside the `ui`'s clip takes the press. `id_source` tells this checkbox from the others
/// (the key of what it ticks); `label` is what a screen reader says.
pub fn checkbox(ui: &mut Ui, rect: Rect, id_source: impl Hash + std::fmt::Debug, state: Tick, palette: Palette, label: &str) -> Response {
    let response = ui.interact(rect, ui.scope_id().with(("checkbox", id_source)), Sense::CLICK);
    response.widget_info(|| WidgetInfo::selected(Role::CheckBox, true, state == Tick::On, label));
    let shape = box_rect(rect);
    let painter = ui.painter();
    // The empty box's line fades out as its fill and mark fade in, and back; which mark it shows (a tick or a dash)
    // changes at once.
    let ticked = motion::flag(ui.ctx(), response.id.with("ticked"), state != Tick::Off, MOTION_TINT, Ease::Linear);
    let line = motion::mix(palette.on_glass.gamma_multiply(CHECKBOX_STROKE_OPACITY), Color32::TRANSPARENT, ticked);
    if line != Color32::TRANSPARENT {
        painter.rect_stroke(shape, RADIUS_SMALL, Stroke::new(HAIRLINE, line), StrokeKind::Inside);
    }
    let fill = motion::mix(Color32::TRANSPARENT, palette.accent, ticked);
    if fill != Color32::TRANSPARENT {
        painter.rect_filled(shape, RADIUS_SMALL, fill);
        let mark = if state == Tick::Some { Icon::Minus } else { Icon::Check };
        draw_icon(painter, shape.center(), mark, CHECK_MARK, motion::mix(Color32::TRANSPARENT, palette.on_dark_glass, ticked));
    }
    response
}

/// The box of a checkbox whose hit area is `rect`: a [`CHECKBOX`] square at its left, centred on its height.
#[must_use]
pub fn box_rect(rect: Rect) -> Rect {
    Rect::from_min_size(pos2(rect.left(), rect.center().y - CHECKBOX / 2.0), Vec2::splat(CHECKBOX))
}

/// The track of a switch whose hit area is `rect`: a [`SWITCH`] pill centred in it (cut to it when it is smaller).
#[must_use]
pub fn switch_track(rect: Rect) -> Rect {
    Rect::from_center_size(rect.center(), Vec2::from(SWITCH).min(rect.size()).max(Vec2::ZERO))
}

/// The knob of a switch on `track`, `on` of the way from off (0, at its left end) to on (1, at its right end): a
/// [`SWITCH_KNOB`] circle's square, [`SWITCH_PAD`] in from the track's edge.
#[must_use]
pub fn switch_knob(track: Rect, on: f32) -> Rect {
    let travel = (track.width() - 2.0 * SWITCH_PAD - SWITCH_KNOB).max(0.0);
    let left = track.left() + SWITCH_PAD + travel * on.clamp(0.0, 1.0);
    Rect::from_min_size(pos2(left, track.center().y - SWITCH_KNOB / 2.0), Vec2::splat(SWITCH_KNOB))
}

/// Draws a switch (the drawing's `toggle`) at `rect`, `on` or off, and says whether a person pressed it in this frame
/// ([`crate::overlay::fresh_click`]). Off, its track is [`Palette::switch_off`] and the knob sits at
/// its left; on, the track is the accent and the knob at its right. A change glides the knob and turns the track over
/// [`theme::MOTION_GLIDE`], eased out. `id` names it: it takes egui's keyboard focus ([`crate::overlay::walk`]), shows the accent's ring
/// then, and Space (or Enter) presses it. `name` is what a screen reader says it is (the words beside it). It is drawn
/// only on an overlay, as a dialog's button is.
pub fn switch(ui: &mut Ui, rect: Rect, (on, name): (bool, &str), palette: Palette, id: Id) -> bool {
    let response = ui.interact(rect, id, Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::CheckBox, true, on, name));
    let share = motion::flag(ui.ctx(), id.with("on"), on, theme::MOTION_GLIDE, Ease::Out);
    let track = switch_track(rect);
    let radius = track.height() / 2.0;
    let painter = ui.painter();
    painter.rect_filled(track, radius, motion::mix(palette.switch_off, palette.switch_on, share));
    fill_unless_clear(painter, track, radius, hover_fill(&response, Color32::TRANSPARENT, palette.on_glass.gamma_multiply(HOVER_OPACITY)));
    if response.has_focus() {
        painter.rect_stroke(track.expand(FOCUS_GAP), radius + FOCUS_GAP, Stroke::new(FOCUS_RING, palette.focus), StrokeKind::Outside);
    }
    let knob = switch_knob(track, share);
    painter.circle_filled(knob.center(), SWITCH_KNOB / 2.0, palette.on_dark_glass);
    crate::overlay::fresh_click(ui, &response)
}

/// How wide a chip with `words` is ([`chip`]): its padding, its words in the medium face, the gap and its "x".
#[must_use]
pub fn chip_width(painter: &Painter, words: &str) -> f32 {
    theme::CHIP_PAD[0] + width(painter, words, &font(TEXT, assets::medium_family())) + theme::CHIP_GAP + theme::CHIP_ICON + theme::CHIP_PAD[1]
}

/// The part of a chip at `rect` that removes it: its right end, from the gap before its "x" to its edge.
#[must_use]
pub fn chip_remove(rect: Rect) -> Rect {
    let left = rect.right() - theme::CHIP_PAD[1] - theme::CHIP_ICON - theme::CHIP_GAP;
    Rect::from_min_max(pos2(left.max(rect.left()), rect.top()), rect.max)
}

/// Draws a chip at `rect` (the drawing's "Chip": the selection's fill, round ends, `words` in the medium face and a
/// quiet "x" after them) and says whether a person pressed its "x" ([`chip_remove`]) in this frame
/// ([`crate::overlay::fresh_click`]). `id` names the "x": it takes egui's keyboard focus ([`crate::overlay::walk`]),
/// shows the focus ring around the chip then, and Space or Enter press it. The second and third click of a double or
/// triple click press nothing: each line of chips ends at the right, so the chip before slides under the pointer once
/// one goes. Its name to a screen reader is "Remove" and the words.
pub fn chip(ui: &mut Ui, rect: Rect, words: &str, palette: Palette, id: Id) -> bool {
    let remove = chip_remove(rect);
    let response = ui.interact(remove, id, Sense::click()).on_hover_text("Remove");
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("Remove {words}")));
    let painter = ui.painter().with_clip_rect(rect.expand(FOCUS_GAP + FOCUS_RING).intersect(ui.clip_rect()));
    let radius = rect.height() / 2.0;
    painter.rect_filled(rect, radius, palette.selection);
    fill_unless_clear(&painter, remove, radius, hover_fill(&response, Color32::TRANSPARENT, palette.on_glass.gamma_multiply(HOVER_OPACITY)));
    if response.has_focus() {
        painter.rect_stroke(rect.expand(FOCUS_GAP), radius + FOCUS_GAP, Stroke::new(FOCUS_RING, palette.focus), StrokeKind::Outside);
    }
    let medium = font(TEXT, assets::medium_family());
    let room = (remove.left() - rect.left() - theme::CHIP_PAD[0]).max(0.0);
    let shown = ellipsis_in(&painter, words, &medium, room);
    painter.text(pos2(rect.left() + theme::CHIP_PAD[0], rect.center().y), Align2::LEFT_CENTER, shown, medium, palette.on_glass);
    let x = pos2(rect.right() - theme::CHIP_PAD[1] - theme::CHIP_ICON / 2.0, rect.center().y) + press_sink(&response);
    draw_icon(&painter, x, Icon::X, theme::CHIP_ICON, palette.quiet);
    // The rest of a double or triple click is no press: the chip before slides into the place of the one removed.
    crate::overlay::fresh_click(ui, &response) && !response.double_clicked() && !response.triple_clicked()
}

/// Draws a round button at `rect` (the drawing's "Add account": the field's fill, `icon` in its middle) and says
/// whether a person pressed it in this frame. `id` names it: it takes the keyboard's focus and shows its ring then;
/// `name` is its name to a screen reader and its hover text.
pub fn round_button(ui: &mut Ui, rect: Rect, icon: Icon, name: &str, palette: Palette, id: Id) -> bool {
    let response = ui.interact(rect, id, Sense::click()).on_hover_text(name);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
    let painter = ui.painter();
    let radius = rect.height() / 2.0;
    painter.circle_filled(rect.center(), radius, palette.field);
    let hover = hover_fill(&response, Color32::TRANSPARENT, palette.on_glass.gamma_multiply(HOVER_OPACITY));
    if hover != Color32::TRANSPARENT {
        painter.circle_filled(rect.center(), radius, hover);
    }
    if response.has_focus() {
        painter.rect_stroke(rect.expand(FOCUS_GAP), radius + FOCUS_GAP, Stroke::new(FOCUS_RING, palette.focus), StrokeKind::Outside);
    }
    draw_icon(painter, rect.center() + press_sink(&response), icon, ICON, palette.on_glass);
    crate::overlay::fresh_click(ui, &response)
}

/// How wide one option of a [`choice`] with `words` is.
fn choice_option_width(painter: &Painter, words: &str) -> f32 {
    2.0 * theme::CHOICE_OPTION_PAD + width(painter, words, &font(TEXT, assets::medium_family()))
}

/// How wide a [`choice`] of `options` is: its room, its options and the gaps between them.
#[must_use]
pub fn choice_width(painter: &Painter, options: &[&str]) -> f32 {
    let gaps = theme::CHOICE_GAP * f32::from(u16::try_from(options.len().saturating_sub(1)).unwrap_or(u16::MAX));
    2.0 * theme::CHOICE_PAD + options.iter().map(|words| choice_option_width(painter, words)).sum::<f32>() + gaps
}

/// Where the options of a [`choice`] at `rect` are, from its left, each [`theme::CHOICE_OPTION`] high and centred on
/// its height.
#[must_use]
pub fn choice_rects(painter: &Painter, rect: Rect, options: &[&str]) -> Vec<Rect> {
    let mut left = rect.left() + theme::CHOICE_PAD;
    options
        .iter()
        .map(|words| {
            let size = vec2(choice_option_width(painter, words), theme::CHOICE_OPTION);
            let place = Rect::from_min_size(pos2(left, rect.center().y - theme::CHOICE_OPTION / 2.0), size);
            left = place.right() + theme::CHOICE_GAP;
            place
        })
        .collect()
}

/// Draws a choice of `options` at `rect` (the drawing's `choice`: the text colour at
/// [`theme::CHOICE_FILL_OPACITY`] with round ends, the `chosen` option on the field's fill), each option's words in the
/// medium face, and says which option a person pressed in this frame. `ids` name the options, in order: each takes
/// the keyboard's focus and shows its ring then; Space or Enter presses it.
pub fn choice(ui: &mut Ui, rect: Rect, options: &[&str], chosen: usize, palette: Palette, ids: &[Id]) -> Option<usize> {
    let painter = ui.painter().clone();
    painter.rect_filled(rect, rect.height() / 2.0, palette.on_glass.gamma_multiply(theme::CHOICE_FILL_OPACITY));
    let mut pressed = None;
    for (at, ((words, place), id)) in options.iter().zip(choice_rects(&painter, rect, options)).zip(ids).enumerate() {
        let response = ui.interact(place, *id, Sense::click());
        response.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, at == chosen, *words));
        let radius = place.height() / 2.0;
        let hover = hover_fill(&response, Color32::TRANSPARENT, palette.on_glass.gamma_multiply(HOVER_OPACITY));
        let fill = tint(ui.ctx(), id.with("chosen"), at == chosen, hover, palette.field);
        fill_unless_clear(&painter, place, radius, fill);
        if response.has_focus() {
            painter.rect_stroke(place.expand(FOCUS_GAP), radius + FOCUS_GAP, Stroke::new(FOCUS_RING, palette.focus), StrokeKind::Outside);
        }
        let at_words = pos2(place.center().x, place.center().y) + press_sink(&response);
        painter.text(at_words, Align2::CENTER_CENTER, *words, font(TEXT, assets::medium_family()), palette.on_glass);
        if crate::overlay::fresh_click(ui, &response) {
            pressed = Some(at);
        }
    }
    pressed
}

/// `text`, or its start and "…", whichever is the longest that fits `room` points in `font`; nothing when not
/// even the "…" fits.
#[must_use]
pub fn ellipsis(text: &str, font: &FontId, room: f32, ui: &Ui) -> String {
    ellipsis_in(ui.painter(), text, font, room)
}

/// [`ellipsis`], measured with `painter`'s faces: for a plan made before anything is drawn.
#[must_use]
pub fn ellipsis_in(painter: &Painter, text: &str, font: &FontId, room: f32) -> String {
    let fits = |candidate: &str| width(painter, candidate, font) <= room;
    if fits(text) {
        return text.to_owned();
    }
    if !fits(ELLIPSIS) {
        return String::new();
    }
    let chars: Vec<char> = text.chars().collect();
    let cut = |count: usize| chars[..count].iter().collect::<String>().trim_end().to_owned() + ELLIPSIS;
    // The longest start that fits, found by halving: a start's width grows with its length.
    let (mut low, mut high) = (0, chars.len());
    while low < high {
        let mid = (low + high).div_ceil(2);
        if fits(&cut(mid)) { low = mid } else { high = mid - 1 }
    }
    cut(low)
}

/// `path` with as much of its middle left out ([`shorten_path`], the terminal app's rule) as it takes to fit
/// `room` points in `font`; nothing when no shortening fits.
#[must_use]
pub fn path_to_fit(path: &str, font: &FontId, room: f32, ui: &Ui) -> String {
    path_to_fit_in(ui.painter(), path, font, room)
}

/// [`path_to_fit`], measured with `painter`'s faces.
#[must_use]
pub fn path_to_fit_in(painter: &Painter, path: &str, font: &FontId, room: f32) -> String {
    let fits = |candidate: &str| width(painter, candidate, font) <= room;
    if fits(path) {
        return path.to_owned();
    }
    // The most characters whose shortening fits, found by halving: a shorter budget gives a narrower path.
    let (mut low, mut high) = (0, path.chars().count());
    while low < high {
        let mid = (low + high).div_ceil(2);
        if fits(&shorten_path(path, mid)) { low = mid } else { high = mid - 1 }
    }
    if low == 0 { String::new() } else { shorten_path(path, low) }
}

/// `words` with their first letter in upper case, as the window writes the core's words that start a line or a
/// cell ("changes, folder" to "Changes, folder").
#[must_use]
pub fn capitalised(words: &str) -> String {
    let mut chars = words.chars();
    chars.next().map_or_else(String::new, |first| first.to_uppercase().chain(chars).collect())
}

/// How wide `text` is in `font`, in points.
#[must_use]
pub fn width(painter: &Painter, text: &str, font: &FontId) -> f32 {
    painter.layout_no_wrap(text.to_owned(), font.clone(), Color32::PLACEHOLDER).size().x
}

/// What a capsule holds, from its left.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Item<'a> {
    /// Words that say something and take no press.
    Label(&'a str),
    /// A label that stands for longer words: `shown` is drawn as a label is, `name` is its name to a screen reader
    /// and its hover text. It takes no press.
    Count {
        /// What is drawn.
        shown: &'a str,
        /// What it stands for.
        name: &'a str,
    },
    /// The thin upright line between a label and the actions after it; it takes no press.
    Divider,
    /// A button: its icon, its words (none for an icon alone, in the quiet colour), whether it is on, whether it is
    /// drawn in the danger colour, and whether it shows its icon only.
    Action {
        /// Its icon.
        icon: Icon,
        /// Its words; empty for an icon alone.
        words: &'a str,
        /// It is on, and drawn on the selection's fill.
        on: bool,
        /// Its icon and words are in the danger colour.
        danger: bool,
        /// Only its icon is drawn, in a round button; its words are its name to a screen reader and its hover text.
        compact: bool,
    },
}

impl<'a> Item<'a> {
    /// A button with `icon` and `words`, neither on, nor in the danger colour, nor compact.
    #[must_use]
    pub const fn action(icon: Icon, words: &'a str) -> Item<'a> {
        Item::Action { icon, words, on: false, danger: false, compact: false }
    }
}

/// Adds the glass pane of a capsule or a field at `rect` to the panes baked this frame, its ends round.
pub fn add_glass(wants: &mut Wants, id: &'static str, rect: Rect) {
    wants.add(Want { id, rect, radius: rect.height() / 2.0, surface: Surface::Capsule });
}

/// How wide `item` is in a capsule.
fn item_width(painter: &Painter, item: &Item<'_>) -> f32 {
    let medium = font(TEXT, assets::medium_family());
    match item {
        Item::Label(words) | Item::Count { shown: words, .. } => LABEL_PAD[0] + width(painter, words, &medium) + LABEL_PAD[1],
        Item::Divider => DIVIDER_WIDTH,
        Item::Action { words: "", .. } | Item::Action { compact: true, .. } => ACTION_HEIGHT,
        Item::Action { words, .. } => ACTION_PAD[0] + ICON + ACTION_GAP + width(painter, words, &medium) + ACTION_PAD[1],
    }
}

/// How wide a capsule holding `items` is.
#[must_use]
pub fn capsule_width(painter: &Painter, items: &[Item<'_>]) -> f32 {
    let gaps = CAPSULE_GAP * f32::from(u16::try_from(items.len().saturating_sub(1)).unwrap_or(u16::MAX));
    2.0 * CAPSULE_PAD + items.iter().map(|item| item_width(painter, item)).sum::<f32>() + gaps
}

/// The places of `items` in a capsule at `rect`, each [`ACTION_HEIGHT`] high and centred on its height.
pub(crate) fn item_rects(painter: &Painter, rect: Rect, items: &[Item<'_>]) -> Vec<Rect> {
    let mut left = rect.left() + CAPSULE_PAD;
    items
        .iter()
        .map(|item| {
            let width = item_width(painter, item);
            let place = Rect::from_min_size(pos2(left, rect.center().y - ACTION_HEIGHT / 2.0), vec2(width, ACTION_HEIGHT));
            left = place.right() + CAPSULE_GAP;
            place
        })
        .collect()
}

/// Draws `items` in the capsule at `rect`, whose glass is baked ([`add_glass`]), and says which action was pressed.
pub fn capsule(ui: &mut Ui, rect: Rect, items: &[Item<'_>], palette: Palette) -> Option<usize> {
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    let medium = font(TEXT, assets::medium_family());
    let mut pressed = None;
    for (index, (item, place)) in items.iter().zip(item_rects(&painter, rect, items)).enumerate() {
        match *item {
            Item::Label(words) => {
                painter.text(pos2(place.left() + LABEL_PAD[0], place.center().y), Align2::LEFT_CENTER, words, medium.clone(), palette.on_glass);
            }
            Item::Count { shown, name } => {
                let response = ui.interact(place, ui.scope_id().with(("capsule", rect.min.x.to_bits(), index)), Sense::hover());
                response.widget_info(|| WidgetInfo::labeled(Role::Label, true, name));
                response.on_hover_text(name);
                painter.text(pos2(place.left() + LABEL_PAD[0], place.center().y), Align2::LEFT_CENTER, shown, medium.clone(), palette.on_glass);
            }
            Item::Divider => {
                let line = Rect::from_center_size(place.center(), vec2(DIVIDER_WIDTH, DIVIDER_HEIGHT));
                painter.rect_filled(line, 0.0, palette.on_glass.gamma_multiply(DIVIDER_OPACITY));
            }
            Item::Action { icon, words, on, danger, compact } => {
                let mut response = ui.interact(place, ui.scope_id().with(("capsule", rect.min.x.to_bits(), index)), Sense::CLICK);
                let name = if words.is_empty() { icon.name() } else { words };
                response.widget_info(|| WidgetInfo::selected(Role::Button, true, on, name));
                if compact && !words.is_empty() {
                    response = response.on_hover_text(words);
                }
                let ink = if danger { palette.danger } else { palette.on_glass };
                let hover = hover_fill(&response, Color32::TRANSPARENT, palette.on_glass.gamma_multiply(HOVER_OPACITY));
                let fill = tint(ui.ctx(), response.id.with("on"), on, hover, palette.selection);
                painter.rect_filled(place, ACTION_HEIGHT / 2.0, fill);
                // Held down, its icon and words sink; its fill stays.
                let down = press_sink(&response);
                if words.is_empty() {
                    draw_icon(&painter, place.center() + down, icon, ICON, palette.quiet);
                } else if compact {
                    draw_icon(&painter, place.center() + down, icon, ICON, ink);
                } else {
                    draw_icon(&painter, pos2(place.left() + ACTION_PAD[0] + ICON / 2.0, place.center().y) + down, icon, ICON, ink);
                    let x = place.left() + ACTION_PAD[0] + ICON + ACTION_GAP;
                    painter.text(pos2(x, place.center().y) + down, Align2::LEFT_CENTER, words, medium.clone(), ink);
                }
                if response.clicked() {
                    pressed = Some(index);
                }
            }
        }
    }
    pressed
}

/// A segment of a segmented control ([`segments`]): its words, the count after them, and whether it is the chosen
/// one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Segment<'a> {
    /// Its words, in the medium face.
    pub words: &'a str,
    /// The count after them, small and quiet.
    pub count: &'a str,
    /// It is the chosen one, on the selection's fill.
    pub chosen: bool,
}

/// The faces of a segment's words and of its count.
fn segment_faces() -> (FontId, FontId) {
    (font(TEXT, assets::medium_family()), font(TEXT_SMALL, assets::medium_family()))
}

/// How wide `segment` is in its capsule.
fn segment_width(painter: &Painter, segment: &Segment<'_>) -> f32 {
    let (words, count) = segment_faces();
    SEGMENT_PAD[0] + width(painter, segment.words, &words) + SEGMENT_COUNT_GAP + width(painter, segment.count, &count) + SEGMENT_PAD[1]
}

/// How wide a segmented control holding `segments` is: a capsule's padding at its ends and its gap between them.
#[must_use]
pub fn segments_width(painter: &Painter, segments: &[Segment<'_>]) -> f32 {
    let gaps = CAPSULE_GAP * f32::from(u16::try_from(segments.len().saturating_sub(1)).unwrap_or(u16::MAX));
    2.0 * CAPSULE_PAD + segments.iter().map(|segment| segment_width(painter, segment)).sum::<f32>() + gaps
}

/// The places of `segments` in a segmented control at `rect`, each [`ACTION_HEIGHT`] high and centred on its height.
pub(crate) fn segment_rects(painter: &Painter, rect: Rect, segments: &[Segment<'_>]) -> Vec<Rect> {
    let mut left = rect.left() + CAPSULE_PAD;
    segments
        .iter()
        .map(|segment| {
            let place = Rect::from_min_size(pos2(left, rect.center().y - ACTION_HEIGHT / 2.0), vec2(segment_width(painter, segment), ACTION_HEIGHT));
            left = place.right() + CAPSULE_GAP;
            place
        })
        .collect()
}

/// Draws a segmented control at `rect`, whose glass is baked ([`add_glass`]), as the design's `segments` draws it:
/// each segment's words in the medium face, its count after them small and quiet (the chosen one's a little stronger,
/// `chosen_count`), the chosen one on the selection's fill and another under the pointer on the hover's. Like every control of a screen it senses clicks
/// but never takes the keyboard's focus. Says which segment was pressed.
pub fn segments(ui: &mut Ui, rect: Rect, segments: &[Segment<'_>], palette: Palette) -> Option<usize> {
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    let (words_face, count_face) = segment_faces();
    let mut pressed = None;
    let places = segment_rects(&painter, rect, segments);
    // The chosen segment's pill glides from the segment chosen before; on its way it is painted by itself, under the
    // segments' words, and no segment paints its own.
    // One mark per control: a resize moves its segments, so the pill is at the chosen one at once.
    let pill = ui.scope_id().with("segments-pill");
    let gliding = segments.iter().position(|segment| segment.chosen).is_some_and(|chosen| {
        let at = |key: Id| (0..places.len()).find(|&index| Id::unique(index) == key).map(|index| places[index]);
        let drawn = glide(ui.ctx(), pill, pill, Id::unique(chosen), places[chosen], at);
        let gliding = drawn != places[chosen];
        if gliding {
            painter.rect_filled(drawn, ACTION_HEIGHT / 2.0, palette.selection);
        }
        gliding
    });
    for (index, (segment, place)) in segments.iter().zip(places).enumerate() {
        let response = ui.interact(place, ui.scope_id().with(("segment", rect.min.x.to_bits(), index)), Sense::CLICK);
        response.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, segment.chosen, format!("{} {}", segment.words, segment.count)));
        let hover = hover_fill(&response, Color32::TRANSPARENT, palette.on_glass.gamma_multiply(HOVER_OPACITY));
        let chosen = response.id.with("chosen");
        let fill = tint(ui.ctx(), chosen, segment.chosen, hover, palette.selection);
        let fill = match (gliding, segment.chosen) {
            (false, _) => fill,
            (true, true) => Color32::TRANSPARENT,
            (true, false) => hover,
        };
        painter.rect_filled(place, ACTION_HEIGHT / 2.0, fill);
        // Held down, its words and count sink; its fill stays.
        let down = press_sink(&response);
        let drawn = painter.text(
            pos2(place.left() + SEGMENT_PAD[0], place.center().y) + down,
            Align2::LEFT_CENTER,
            segment.words,
            words_face.clone(),
            palette.on_glass,
        );
        let x = drawn.right() + SEGMENT_COUNT_GAP;
        let count_ink = tint(ui.ctx(), chosen, segment.chosen, palette.quiet, palette.chosen_count);
        painter.text(pos2(x, place.center().y) + down, Align2::LEFT_CENTER, segment.count, count_face.clone(), count_ink);
        if response.clicked() {
            pressed = Some(index);
        }
    }
    pressed
}

/// How wide the top row's main button with `icon` and `words` is ([`main_action`]): with its words, or as wide as
/// it is `high` with its icon alone (`compact`).
#[must_use]
pub fn main_action_width(painter: &Painter, words: &str, compact: bool, high: f32) -> f32 {
    if compact {
        high
    } else {
        MAIN_ACTION_PAD[0] + ICON + ACTION_GAP + width(painter, words, &font(TEXT, assets::medium_family())) + MAIN_ACTION_PAD[1]
    }
}

/// Draws the top row's main button at `rect` as the design's `primary` draws it: a fill, never glass, in the accent
/// colour, round at its ends, with `icon` and `words` in white; with its icon alone when `compact`, its words then
/// its name and hover text. `id` names it. Like every control of the screen it senses clicks but never takes the
/// keyboard's focus (`Sense::CLICK`, not `Sense::click()`): the filter is the one control there that holds it, so
/// it needs no focus ring. Says whether it was clicked.
pub fn main_action(ui: &mut Ui, rect: Rect, icon: Icon, words: &str, compact: bool, palette: Palette, id: Id) -> bool {
    let mut response = ui.interact(rect, id, Sense::CLICK);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, words));
    if compact {
        response = response.on_hover_text(words);
    }
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    let radius = rect.height() / 2.0;
    painter.rect_filled(rect, radius, palette.accent);
    fill_unless_clear(&painter, rect, radius, hover_fill(&response, Color32::TRANSPARENT, palette.on_glass.gamma_multiply(HOVER_OPACITY)));
    let ink = palette.on_dark_glass;
    // Held down, its icon and words sink; its fill stays.
    let down = press_sink(&response);
    if compact {
        draw_icon(&painter, rect.center() + down, icon, ICON, ink);
    } else {
        draw_icon(&painter, pos2(rect.left() + MAIN_ACTION_PAD[0] + ICON / 2.0, rect.center().y) + down, icon, ICON, ink);
        let x = rect.left() + MAIN_ACTION_PAD[0] + ICON + ACTION_GAP;
        painter.text(pos2(x, rect.center().y) + down, Align2::LEFT_CENTER, words, font(TEXT, assets::medium_family()), ink);
    }
    response.clicked()
}

/// Draws a one-line text field at `rect`, whose glass is baked ([`add_glass`]): `icon` at its left, then `text`,
/// or `hint` in the quiet colour while `text` is empty. `id` names it, so it can be given the focus. While it has
/// the focus, Tab and the arrows do not move the focus away. The hint is drawn in the quiet colour: egui gives a
/// field's hint its style's weak text colour whatever colour the hint asks for, so that colour is set to `quiet` for
/// the field.
pub fn field(ui: &mut Ui, rect: Rect, text: &mut String, hint: &str, icon: Icon, palette: Palette, id: Id) -> Response {
    field_keeping(ui, rect, text, hint, icon, palette, id, false)
}

/// [`field`], which also keeps the focus on Esc when `escape` (egui's own Esc takes it away).
#[expect(clippy::too_many_arguments, reason = "the field's own seven and whether it keeps Esc")]
pub(crate) fn field_keeping(ui: &mut Ui, rect: Rect, text: &mut String, hint: &str, icon: Icon, palette: Palette, id: Id, escape: bool) -> Response {
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    draw_icon(&painter, pos2(rect.left() + FIELD_PAD + ICON / 2.0, rect.center().y), icon, ICON, palette.quiet);
    let room = Rect::from_min_max(pos2(rect.left() + FIELD_PAD + ICON + ICON_GAP, rect.top()), pos2(rect.right() - FIELD_PAD, rect.bottom()));
    let regular = font(TEXT, FontFamily::Proportional);
    let before = text.clone();
    let edit = TextEdit::singleline(text)
        .id(id)
        .font(regular.clone())
        .text_color(palette.on_glass)
        .hint_text(RichText::new(hint).font(regular).color(palette.quiet))
        .frame(Frame::NONE)
        .margin(Margin::ZERO)
        .desired_width(room.width())
        .min_size(room.size())
        .align(Align2::LEFT_CENTER)
        // Tab and the arrows stay with the field: nothing else on a screen takes the keyboard's focus, and the
        // screen reads the up and down arrows itself.
        .event_filter(EventFilter { tab: true, horizontal_arrows: true, vertical_arrows: true, escape });
    // A right click in the field does nothing: egui's field takes a press of any button as a click there (the focus,
    // the caret, a drag of the selection), so while the secondary button alone is at work they are put back as they were;
    // but what the keyboard did to the caret in that frame (typing, an arrow) stays, as it would without the button.
    let right = ui.input(|input| {
        let state = &input.pointer;
        (state.button_down(PointerButton::Secondary) || state.button_released(PointerButton::Secondary))
            && !state.primary_down()
            && !state.primary_released()
    });
    let kept = right.then(|| (TextEdit::load_state(ui.ctx(), id), ui.memory(|memory| memory.has_focus(id))));
    let output = ui
        .scope(|ui| {
            ui.visuals_mut().weak_text_color = Some(palette.quiet);
            // As `Ui::put` places a widget, keeping the field's output: the caret the keyboard left, before the pointer.
            ui.scope_builder(UiBuilder::new().max_rect(room).layout(Layout::centered_and_justified(Direction::TopDown)), |ui| edit.show(ui)).inner
        })
        .inner;
    if let Some((state, focused)) = kept {
        let old = state.as_ref().and_then(|state| state.cursor.char_range());
        let typed = output.cursor_range.filter(|caret| *text != before || old.is_some_and(|old| old != *caret));
        match state {
            Some(mut state) => {
                if let Some(caret) = typed {
                    state.cursor.set_char_range(Some(caret));
                }
                state.store(ui.ctx(), id);
            }
            None => ui.ctx().data_mut(|data| data.remove::<TextEditState>(id)),
        }
        if !focused {
            ui.memory_mut(|memory| memory.surrender_focus(id));
        }
    }
    output.response.response
}

/// What a person did in a [`folder_field`] in one frame.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FolderDid {
    /// The text changed: typed, or a suggestion taken. The caller asks for new suggestions then, and only then.
    pub changed: bool,
    /// The suggestion taken, as the caller gave it; the text is now that folder with a separator at its end.
    pub took: Option<String>,
}

/// What a folder field keeps from one frame to the next, in egui's memory under its id.
#[derive(Clone, Debug, Default)]
struct FolderRows {
    /// The lit row, which Enter takes; none while the keyboard is in the field itself.
    highlight: Option<usize>,
    /// Esc closed the rows: they stay closed until the text changes.
    closed: bool,
    /// How far the rows are moved up, in points.
    scroll: f32,
    /// The suggestions of the last frame, to tell when they change.
    suggestions: Vec<String>,
    /// The text of the last frame, to tell when it changes.
    text: String,
    /// The rows were drawn in the last frame.
    shown: bool,
    /// The rows were drawn in the last frame with the room for one whole row at least: only then do the keys go to
    /// them, so Down and Enter never take a folder nobody could see.
    seen: bool,
    /// The keys the rows took while they are held: their repeats are the rows' too, and reach nothing else.
    held: Vec<Key>,
    /// The pass the field was last drawn in ([`Context::cumulative_pass_nr`]).
    pass: u64,
    /// The pass the rows' box came in while the field was drawn before it, while it shows: it fades in and drops into
    /// place ([`arrive`]). `None` while it is not shown, or came with the field.
    box_came: Option<u64>,
    /// The suggestions in the box, each with the pass it came in while the box showed, while it shows: `None` for one
    /// that came with the box.
    came: Vec<(String, Option<u64>)>,
}

impl FolderRows {
    /// How the box of the rows and each of `suggestions` in it are painted in this pass, the box shown when `show`, for
    /// the field `id`, which was not drawn in the last pass when `fresh`. The box that comes while the field was drawn,
    /// and later a suggestion that comes into it, drops into place from above ([`arrive`]); a suggestion that stays and
    /// moves (the text changed the rows above it) is at its new place at once, and a box that comes with the field (its
    /// dialog opens) is there at once, with the dialog.
    fn arrivals(&mut self, ctx: &Context, id: Id, suggestions: &[String], (show, fresh): (bool, bool)) -> (Arrival, Vec<Arrival>) {
        if !show {
            self.box_came = None;
            self.came.clear();
            return (Arrival::WHOLE, Vec::new());
        }
        let pass = ctx.cumulative_pass_nr();
        if !self.shown {
            self.box_came = (!fresh).then_some(pass);
            self.came.clear();
        }
        let came: Vec<(String, Option<u64>)> = suggestions
            .iter()
            .map(|folder| {
                let kept = self.came.iter().find(|(had, _)| had == folder).map(|(_, since)| *since);
                (folder.clone(), if self.shown { kept.unwrap_or(Some(pass)) } else { None })
            })
            .collect();
        self.came = came;
        let from = vec2(0.0, -theme::ARRIVE_SLIDE);
        let arrivals = self
            .came
            .iter()
            .map(|(folder, since)| since.map_or(Arrival::WHOLE, |since| arrive(ctx, id.with(("folder-row-came", folder, since)), from)))
            .collect();
        (self.box_came.map_or(Arrival::WHOLE, |since| arrive(ctx, id.with(("folder-rows-came", since)), from)), arrivals)
    }
}

/// The id a folder field `id` keeps its [`FolderRows`] under.
fn folder_rows_id(id: Id) -> Id {
    id.with("folder-rows")
}

/// The [`FolderRows`] of the folder field `id`. A field that was not drawn in the last pass (its dialog closed, and
/// is open again) starts afresh: no row lit, its rows not closed, no key held, its rows at the top.
fn folder_rows(ctx: &Context, id: Id) -> FolderRows {
    let mut rows = ctx.data(|data| data.get_temp::<FolderRows>(folder_rows_id(id))).unwrap_or_default();
    if rows.pass + 1 < ctx.cumulative_pass_nr() {
        rows = FolderRows { suggestions: rows.suggestions, text: rows.text, ..FolderRows::default() };
    }
    rows
}

/// `count` as points' worth of rows.
fn row_count(count: usize) -> f32 {
    f32::from(u16::try_from(count).unwrap_or(u16::MAX))
}

/// How tall a [`folder_field`] showing `rows` rows is: the field ([`DIALOG_FIELD_HEIGHT`]) and, when it shows
/// any, the [`FOLDER_GAP`] and the box of up to [`FOLDER_ROWS`] rows under it (more scroll).
///
/// A dialog sizes itself with this, passing [`folder_field_rows`]: it grows when the rows open and shrinks when
/// they close (on Esc, and while the field has no focus).
#[must_use]
pub fn folder_field_height(rows: usize) -> f32 {
    if rows == 0 {
        DIALOG_FIELD_HEIGHT
    } else {
        DIALOG_FIELD_HEIGHT + FOLDER_GAP + 2.0 * FOLDER_INSET_PAD + row_count(rows.min(FOLDER_ROWS)) * FOLDER_ROW
    }
}

/// How many rows the folder field `id` with `suggestions` suggestions shows in this frame, to pass to
/// [`folder_field_height`]: none while the field has no focus or Esc has closed its rows, else `suggestions` up to
/// [`FOLDER_ROWS`]. Asked before the field is drawn, it goes by the field's state after the last frame: a key that
/// opens or closes the rows in this frame (Esc, or typing after Esc) shows in the room the next frame, and the field
/// never draws rows outside the room it is given.
#[must_use]
pub fn folder_field_rows(ctx: &Context, id: Id, suggestions: usize) -> usize {
    if suggestions == 0 || folder_rows(ctx, id).closed || !ctx.memory(|memory| memory.has_focus(id)) { 0 } else { suggestions.min(FOLDER_ROWS) }
}

/// The box of the rows of a folder field at `rect` with `count` suggestions: under the field, as tall as
/// [`folder_field_height`] gives it, cut to `rect`.
fn folder_inset(rect: Rect, count: usize) -> Rect {
    let top = rect.top() + DIALOG_FIELD_HEIGHT + FOLDER_GAP;
    let bottom = (rect.top() + folder_field_height(count)).min(rect.bottom());
    Rect::from_min_max(pos2(rect.left(), top), pos2(rect.right(), bottom.max(top)))
}

/// The row of the suggestion `index` in the box `inset`, its rows moved up by `scroll`.
fn folder_row(inset: Rect, index: usize, scroll: f32) -> Rect {
    let top = inset.top() + FOLDER_INSET_PAD + row_count(index) * FOLDER_ROW - scroll;
    Rect::from_min_size(pos2(inset.left(), top), vec2(inset.width(), FOLDER_ROW))
}

/// How far `count` rows can be moved up in a box `height` points tall.
fn folder_most_scroll(count: usize, height: f32) -> f32 {
    (2.0 * FOLDER_INSET_PAD + row_count(count) * FOLDER_ROW - height).max(0.0)
}

/// The scroll that shows the whole row `index` in a box `height` points tall, moving `scroll` as little as it takes.
fn folder_follow(index: usize, scroll: f32, height: f32) -> f32 {
    let top = row_count(index) * FOLDER_ROW;
    let bottom = top + FOLDER_ROW + 2.0 * FOLDER_INSET_PAD;
    if top < scroll {
        top
    } else if bottom > scroll + height {
        (bottom - height).max(0.0)
    } else {
        scroll
    }
}

/// The text a taken suggestion `folder` leaves in the field: the folder with the platform's separator at its end,
/// unless it ends in one already.
#[must_use]
fn taken_text(folder: &str) -> String {
    if folder.ends_with(std::path::is_separator) { folder.to_owned() } else { format!("{folder}{}", std::path::MAIN_SEPARATOR) }
}

/// `path`, or as much of its end as fits `room` points in `font` with "…" in front, so its last folder stays in
/// view: cut on a path separator (`\` or `/`) where one leaves an end that fits, else by characters; nothing when not
/// even the "…" fits.
#[must_use]
pub(crate) fn path_tail(path: &str, font: &FontId, room: f32, ui: &Ui) -> String {
    path_tail_in(ui.painter(), path, font, room)
}

/// [`path_tail`], measured with `painter`'s faces: for a plan made before anything is drawn.
#[must_use]
pub(crate) fn path_tail_in(painter: &Painter, path: &str, font: &FontId, room: f32) -> String {
    let fits = |candidate: &str| width(painter, candidate, font) <= room;
    if fits(path) {
        return path.to_owned();
    }
    if !fits(ELLIPSIS) {
        return String::new();
    }
    // The first separator from the left whose end fits keeps the most whole folders.
    let separators = path.char_indices().filter(|(at, c)| *at > 0 && matches!(c, '\\' | '/'));
    if let Some(cut) = separators.map(|(at, _)| format!("{ELLIPSIS}{}", &path[at..])).find(|cut| fits(cut)) {
        return cut;
    }
    let chars: Vec<char> = path.chars().collect();
    let tail = |count: usize| ELLIPSIS.to_owned() + &chars[chars.len() - count..].iter().collect::<String>();
    // The longest end that fits, found by halving: an end's width grows with its length.
    let (mut low, mut high) = (0, chars.len());
    while low < high {
        let mid = (low + high).div_ceil(2);
        if fits(&tail(mid)) { low = mid } else { high = mid - 1 }
    }
    tail(low)
}

/// What a folder field's hint says while it is empty.
const FOLDER_HINT: &str = "Folder";

/// Draws a folder field at `rect`, [`folder_field_height`] of [`folder_field_rows`] tall: a dialog's text field (the
/// field's fill, its outline at [`FIELD_EDGE_OPACITY`], the folder icon, [`FOLDER_HINT`] in the quiet colour while
/// it is empty), and under it, while it has the focus and `suggestions` are some, a box with the field's fill of up
/// to [`FOLDER_ROWS`] rows, one a suggestion, which scrolls with the wheel. No row is drawn outside `rect`.
/// `suggestions` are the caller's: full folder paths that match the text (the core's `Repos::path_suggestions`),
/// asked for again only when [`FolderDid::changed`] says so. `id` names the field, so it can be given the focus.
///
/// The keyboard, while the rows show (they were drawn in the last frame with the room for one whole row at least;
/// rows cut shorter than that take no key, which stays the field's or the dialog's): Down moves the light into the
/// rows and down them (it stays on the last), Up
/// back up and from the first back into the field; the lit row is scrolled into view, and new suggestions light
/// none. Enter takes the lit row. With none lit, Enter is left to the dialog, and the field keeps the focus (egui's
/// own would give it up), so a person can type on when the dialog refuses the folder. A click takes a row
/// ([`crate::overlay::fresh_click`]). One row at most is filled: while one is lit by the keys, the row under the
/// pointer is not, and the pointer moving over the rows puts the keys' light out and lights the row under it on
/// the hover's fill; a resting pointer takes nothing. Taking a row makes the text that folder with the platform's
/// separator at its end, the cursor after it, and the field keeps the focus. Esc closes the rows, which stay
/// closed until the text changes; a second Esc is the dialog's. A long folder is cut from the left on a separator,
/// so its last folder's name shows; its hover text is all of it. There is no Tab completion: Tab
/// is [`crate::overlay::walk`]'s.
///
/// Every key the rows take (Down, Up, Enter with a row lit, Esc) is taken from egui's input, also while it is held
/// and repeats, so nothing after the field sees it. A dialog with a folder field reads its own Esc and Enter after
/// drawing the field. A field not drawn in the last frame (its dialog closed and opened again) starts afresh: no
/// row lit, its rows open.
pub fn folder_field(ui: &mut Ui, rect: Rect, text: &mut String, suggestions: &[String], palette: Palette, id: Id) -> FolderDid {
    let ctx = ui.ctx().clone();
    // A field not drawn in the last pass (its dialog opens) shows its rows at once, with the dialog.
    let fresh =
        ctx.data(|data| data.get_temp::<FolderRows>(folder_rows_id(id))).is_none_or(|kept| kept.pass.saturating_add(1) < ctx.cumulative_pass_nr());
    let mut rows = folder_rows(&ctx, id);
    if rows.suggestions != suggestions {
        rows.suggestions = suggestions.to_vec();
        rows.highlight = None;
        rows.scroll = 0.0;
    }
    if rows.text != *text {
        rows.text.clone_from(text);
        rows.closed = false;
    }
    // The repeats of a key the rows took are theirs as long as it is held.
    ui.input_mut(|input| {
        rows.held.retain(|key| input.key_down(*key));
        input.events.retain(|event| !matches!(event, Event::Key { key, pressed: true, repeat: true, .. } if rows.held.contains(key)));
    });
    let inset = folder_inset(rect, suggestions.len());
    // The pointer moving over the rows puts out the keys' light: one row at most is ever filled.
    if rows.shown && ui.input(|input| input.pointer.delta() != Vec2::ZERO && input.pointer.hover_pos().is_some_and(|at| inset.contains(at))) {
        rows.highlight = None;
    }
    let focused = ui.memory(|memory| memory.has_focus(id));
    let mut did = FolderDid::default();
    if focused && rows.seen && !rows.closed && !suggestions.is_empty() {
        let mut held = Vec::new();
        let mut take = |ui: &mut Ui, key: Key| {
            let taken = ui.input_mut(|input| input.consume_key(Modifiers::NONE, key));
            if taken {
                held.push(key);
            }
            taken
        };
        let last = suggestions.len() - 1;
        let before = rows.highlight;
        if take(ui, Key::ArrowDown) {
            rows.highlight = Some(rows.highlight.map_or(0, |index| (index + 1).min(last)));
        }
        if take(ui, Key::ArrowUp) {
            rows.highlight = rows.highlight.and_then(|index| index.checked_sub(1));
        }
        if let Some(index) = rows.highlight {
            if rows.highlight != before {
                rows.scroll = folder_follow(index, rows.scroll, inset.height());
            }
            if take(ui, Key::Enter) {
                did.took = Some(suggestions[index].clone());
            }
        }
        if take(ui, Key::Escape) {
            rows.closed = true;
            rows.highlight = None;
        }
        rows.held.extend(held);
    }
    if let Some(folder) = &did.took {
        *text = taken_text(folder);
        put_cursor_at_end(&ctx, id, text);
    }

    let field_rect = Rect::from_min_size(rect.min, vec2(rect.width(), DIALOG_FIELD_HEIGHT));
    ui.painter().rect_filled(field_rect, DIALOG_FIELD_RADIUS, palette.field);
    let edge = Stroke::new(HAIRLINE, palette.on_glass.gamma_multiply(FIELD_EDGE_OPACITY));
    ui.painter().rect_stroke(field_rect, DIALOG_FIELD_RADIUS, edge, StrokeKind::Inside);
    // Esc stays with the field while the rows take it: while they show, and while the Esc that closed them is held.
    let keeps_escape = (!rows.closed && !suggestions.is_empty()) || rows.held.contains(&Key::Escape);
    // An Enter the rows did not take is the dialog's; egui's field gives up the focus on it, and it stays.
    let enter = focused && ui.input(|input| input.key_pressed(Key::Enter));
    let before = text.clone();
    field_keeping(ui, field_rect, text, FOLDER_HINT, Icon::Folder, palette, id, keeps_escape);
    if enter {
        ui.memory_mut(|memory| memory.request_focus(id));
    }
    if *text != before {
        rows.closed = false;
        rows.highlight = None;
    }

    // A press or a click on the rows would take the focus from the field (egui gives it up on a click elsewhere):
    // it stays there.
    let pressed_on_rows = focused
        && rows.shown
        && ui.input(|input| {
            (input.pointer.any_pressed() || input.pointer.any_released()) && input.pointer.interact_pos().is_some_and(|at| inset.contains(at))
        });
    if pressed_on_rows {
        ui.memory_mut(|memory| memory.request_focus(id));
    }
    // Rows only in the room given: none when `rect` is the bare field.
    let show = ui.memory(|memory| memory.has_focus(id)) && !rows.closed && !suggestions.is_empty() && inset.height() > 0.0;
    let (box_arrival, arrivals) = rows.arrivals(&ctx, id, suggestions, (show, fresh));
    if show {
        let layer = ui.layer_id();
        let clicked = arriving(&ctx, layer, box_arrival, &[], || draw_folder_rows(ui, inset, suggestions, &mut rows, palette, (id, &arrivals)));
        if let (Some(folder), None) = (clicked, &did.took) {
            *text = taken_text(&folder);
            put_cursor_at_end(&ctx, id, text);
            ui.memory_mut(|memory| memory.request_focus(id));
            did.took = Some(folder);
        }
    }
    rows.shown = show;
    rows.seen = show && inset.height() >= FOLDER_INSET_PAD + FOLDER_ROW;
    rows.pass = ctx.cumulative_pass_nr();
    did.changed = *text != rows.text;
    rows.text.clone_from(text);
    ctx.data_mut(|data| data.insert_temp(folder_rows_id(id), rows));
    did
}

/// Puts the cursor of the text field `id` at the end of `text`: for a field whose text was set from outside it.
pub fn put_cursor_at_end(ctx: &Context, id: Id, text: &str) {
    let mut state = TextEditState::load(ctx, id).unwrap_or_default();
    state.cursor.set_char_range(Some(CCursorRange::one(CCursor::new(text.chars().count()))));
    state.store(ctx, id);
}

/// Draws the rows of `suggestions` in the box at `inset`, scrolled by the wheel, the lit one on the selection's
/// fill and the one under the pointer on the hover's; says which one was clicked.
fn draw_folder_rows(
    ui: &Ui,
    inset: Rect,
    suggestions: &[String],
    rows: &mut FolderRows,
    palette: Palette,
    (id, arrivals): (Id, &[Arrival]),
) -> Option<String> {
    let inset_drawn = crate::dialogs::inset(ui, inset, palette);
    rows.scroll = (rows.scroll - inset_drawn.wheel).clamp(0.0, folder_most_scroll(suggestions.len(), inset.height()));
    let regular = font(TEXT, FontFamily::Proportional);
    let mut clicked = None;
    for (index, folder) in suggestions.iter().enumerate() {
        let row = folder_row(inset, index, rows.scroll);
        let visible = row.intersect(inset).intersect(ui.clip_rect());
        if !visible.is_positive() {
            continue;
        }
        let arrival = arrivals.get(index).copied().unwrap_or(Arrival::WHOLE);
        let clicked_now = arriving(ui.ctx(), ui.layer_id(), arrival, &[], || {
            draw_folder_row(ui, (row, visible), folder, (&inset_drawn.painter, &regular), rows, palette, (id, index))
        });
        clicked = clicked.or(clicked_now);
    }
    clicked
}

/// Draws the suggestion `folder`, the `index`th of the folder field `id`, in the row at `row` of which `visible` shows,
/// with `painter` (the box's) in the face `regular`; gives the folder back when it was clicked.
fn draw_folder_row(
    ui: &Ui,
    (row, visible): (Rect, Rect),
    folder: &str,
    (painter, regular): (&Painter, &FontId),
    rows: &FolderRows,
    palette: Palette,
    (id, index): (Id, usize),
) -> Option<String> {
    // The rows' words stand where the field's text does.
    let indent = FIELD_PAD + ICON + ICON_GAP;
    let response = ui.interact(visible, id.with(("folder-row", index)), Sense::CLICK);
    let fill = row.shrink2(vec2(FOLDER_PICK[0], 0.0));
    // Named by the folder, not its place: the tint stays with the folder as the typed text changes the rows.
    let tints = id.with(("folder-row-tint", folder));
    let hover = tint(
        ui.ctx(),
        tints.with("hover"),
        rows.highlight.is_none() && response.hovered(),
        Color32::TRANSPARENT,
        palette.on_glass.gamma_multiply(HOVER_OPACITY),
    );
    fill_unless_clear(painter, fill, FOLDER_PICK[1], tint(ui.ctx(), tints.with("lit"), rows.highlight == Some(index), hover, palette.selection));
    let words = path_tail(folder, regular, row.width() - indent - FIELD_PAD, ui);
    painter.text(pos2(row.left() + indent, row.center().y), Align2::LEFT_CENTER, &words, regular.clone(), palette.on_glass);
    response.widget_info(|| WidgetInfo::labeled(Role::ListItem, true, folder));
    let clicked = crate::overlay::fresh_click(ui, &response).then(|| folder.to_owned());
    if words != folder {
        response.on_hover_text(folder);
    }
    clicked
}

/// How wide a dialog's button with `words` is: its words in the medium face and [`BUTTON_PAD`] at either side.
#[must_use]
pub fn button_width(ui: &Ui, words: &str) -> f32 {
    2.0 * BUTTON_PAD + width(ui.painter(), words, &font(TEXT, assets::medium_family()))
}

/// Draws a dialog's button of `kind` with `words` centred in it at `rect`, and says whether a person pressed it
/// in this frame ([`crate::overlay::fresh_click`]: never the rest of the gesture that opened the overlay). Its fill
/// is a fill, never glass: the selection's for a plain one, the accent with white words for the main one, the
/// danger tint with the danger colour's words for a danger one.
///
/// `id` names it, so [`crate::overlay::walk`] can give it egui's keyboard focus: Enter and Space press it while it has
/// the focus, and a ring in the accent colour, [`FOCUS_GAP`] out, marks it then. It is the one control that takes
/// the focus besides the filter field, and it is drawn only on an overlay, which takes every key from the screen
/// under it.
pub fn button(ui: &mut Ui, rect: Rect, words: &str, kind: Kind, palette: Palette, id: Id) -> bool {
    let response = ui.interact(rect, id, Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, words));
    let (fill, ink) = match kind {
        Kind::Plain => (palette.selection, palette.on_glass),
        Kind::Main => (palette.accent, palette.on_dark_glass),
        Kind::Danger => (palette.danger_tint, palette.danger),
    };
    let painter = ui.painter();
    painter.rect_filled(rect, BUTTON_RADIUS, fill);
    fill_unless_clear(painter, rect, BUTTON_RADIUS, hover_fill(&response, Color32::TRANSPARENT, palette.on_glass.gamma_multiply(HOVER_OPACITY)));
    if response.has_focus() {
        painter.rect_stroke(rect.expand(FOCUS_GAP), BUTTON_RADIUS + FOCUS_GAP, Stroke::new(FOCUS_RING, palette.focus), StrokeKind::Outside);
    }
    // Held down, its words sink; its fill and its ring stay.
    painter.with_clip_rect(rect.intersect(ui.clip_rect())).text(
        rect.center() + press_sink(&response),
        Align2::CENTER_CENTER,
        words,
        font(TEXT, assets::medium_family()),
        ink,
    );
    crate::overlay::fresh_click(ui, &response)
}

/// Draws a plain dialog's button with `words` at `rect` that cannot be pressed: the plain one's fill and words at
/// [`BUTTON_OFF_OPACITY`], taking no press and never the keyboard's focus.
pub fn button_off(ui: &Ui, rect: Rect, words: &str, palette: Palette) {
    let painter = ui.painter();
    painter.rect_filled(rect, BUTTON_RADIUS, palette.selection.gamma_multiply(BUTTON_OFF_OPACITY));
    painter.with_clip_rect(rect.intersect(ui.clip_rect())).text(
        rect.center(),
        Align2::CENTER_CENTER,
        words,
        font(TEXT, assets::medium_family()),
        palette.on_glass.gamma_multiply(BUTTON_OFF_OPACITY),
    );
}

/// How wide a screen's plain button with `words` is ([`plain`]): its words in the medium face and `pad` at either
/// side.
#[must_use]
pub fn plain_width(painter: &Painter, words: &str, pad: f32) -> f32 {
    2.0 * pad + width(painter, words, &font(TEXT, assets::medium_family()))
}

/// Draws a screen's plain button at `rect` as the design's `onPane` draws it on a frosted card: a fill (the
/// selection's), never glass, round at its ends, with `words` centred in the medium face. `id` names it. Like every
/// control of a screen it senses clicks but never takes the keyboard's focus (`Sense::CLICK`). Says whether it was
/// clicked: the screen decides whether that acts (not under an overlay, not as the rest of a double click).
pub fn plain(ui: &mut Ui, rect: Rect, words: &str, palette: Palette, id: Id) -> bool {
    let response = ui.interact(rect, id, Sense::CLICK);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, words));
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    let radius = rect.height() / 2.0;
    painter.rect_filled(rect, radius, palette.selection);
    fill_unless_clear(&painter, rect, radius, hover_fill(&response, Color32::TRANSPARENT, palette.on_glass.gamma_multiply(HOVER_OPACITY)));
    // Held down, its words sink; its fill stays.
    painter.text(rect.center() + press_sink(&response), Align2::CENTER_CENTER, words, font(TEXT, assets::medium_family()), palette.on_glass);
    response.clicked()
}

/// Draws a screen's plain button with `words` at `rect` that cannot be pressed ([`plain`]'s look at
/// [`BUTTON_OFF_OPACITY`]): it takes no press.
pub fn plain_off(ui: &Ui, rect: Rect, words: &str, palette: Palette) {
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    painter.rect_filled(rect, rect.height() / 2.0, palette.selection.gamma_multiply(BUTTON_OFF_OPACITY));
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        words,
        font(TEXT, assets::medium_family()),
        palette.on_glass.gamma_multiply(BUTTON_OFF_OPACITY),
    );
}

/// Draws the turning loader centred on `center`, `size` points across, in `colour`: an arc that turns once every
/// [`theme::SPINNER_TURN`] seconds of the frame's time. The caller asks for the next frame while it turns
/// ([`theme::SPINNER_FRAME`]).
#[expect(clippy::cast_possible_truncation, reason = "a share of one turn, between 0 and 1, fits an f32")]
pub fn spinner(painter: &Painter, time: f64, center: Pos2, size: f32, colour: Color32) {
    let turn = (time / theme::SPINNER_TURN).fract() as f32;
    let radius = (size - theme::SPINNER_STROKE) / 2.0;
    let start = turn * std::f32::consts::TAU;
    let steps = f32::from(theme::SPINNER_STEPS);
    let points: Vec<Pos2> = (0..=theme::SPINNER_STEPS)
        .map(|step| {
            let angle = start + theme::SPINNER_SWEEP * std::f32::consts::TAU * f32::from(step) / steps;
            center + radius * vec2(angle.cos(), angle.sin())
        })
        .collect();
    painter.add(egui::Shape::line(points, Stroke::new(theme::SPINNER_STROKE, colour)));
}

/// A face at `size` points.
#[must_use]
pub fn font(size: f32, family: FontFamily) -> FontId {
    FontId::new(size, family)
}

/// Draws the icon `name` at `size` points centred on `center`.
pub fn draw_icon(painter: &Painter, center: Pos2, name: Icon, size: f32, colour: Color32) {
    painter.text(center, Align2::CENTER_CENTER, assets::icon(name).to_string(), font(size, assets::icons_family()), colour);
}

/// The colour of a control's state that fades: `off_colour` while `on` is false and `on_colour` while it holds,
/// and, for [`MOTION_TINT`] after it changes, the mix of the two that far on its way (linear; a change back midway
/// returns from where it is). `id` names this one state of this one control, the same in every frame (a row's from
/// its key). A control drawn already in its state shows it at once, and with motion off it is always one of the two
/// colours, exactly.
#[must_use]
pub fn tint(ctx: &Context, id: Id, on: bool, off_colour: Color32, on_colour: Color32) -> Color32 {
    motion::mix(off_colour, on_colour, motion::flag(ctx, id, on, MOTION_TINT, Ease::Linear))
}

/// The control a press of the primary button began on, and when that press began on egui's clock.
#[derive(Clone, Copy, Debug, PartialEq)]
struct PressOrigin(Id, Option<f64>);

/// Where [`PressOrigin`] is kept in the context's data.
fn press_origin_id() -> Id {
    Id::unique("widgets-press-origin")
}

/// Whether the primary pointer button is held down on the control of `response`: pressed on it, not yet let go,
/// and the pointer still over it, for as long as it is held (also once egui no longer counts the press as a click,
/// after a long hold or a move inside it; whether the release acts stays egui's to say). Another button held, or
/// the primary pressed elsewhere and moved onto it, is no press of it; nor is a press that left it and came back
/// (egui does not click on its release): the pointer leaving the control drops the press.
#[must_use]
pub fn pressed(response: &Response) -> bool {
    let ctx = &response.ctx;
    let (began, down, start) = ctx.input(|input| (input.pointer.primary_pressed(), input.pointer.primary_down(), input.pointer.press_start_time()));
    let here = PressOrigin(response.id, start);
    if !down {
        return false;
    }
    if !response.contains_pointer() {
        ctx.data_mut(|data| {
            if data.get_temp::<PressOrigin>(press_origin_id()) == Some(here) {
                data.remove::<PressOrigin>(press_origin_id());
            }
        });
        return false;
    }
    if began && response.is_pointer_button_down_on() {
        ctx.data_mut(|data| data.insert_temp(press_origin_id(), here));
    }
    ctx.data(|data| data.get_temp::<PressOrigin>(press_origin_id())) == Some(here)
}

/// How far the content of a control named `id` is moved down while `down` (pressed): [`PRESS_SINK`] while held,
/// none at rest, eased between them over [`MOTION_PRESS`] with the press of its fill ([`lit_fill`]). The control's
/// fill, glass and the place it takes a press do not move.
#[must_use]
pub fn sink(ctx: &Context, id: Id, down: bool) -> Vec2 {
    vec2(0.0, motion::flag(ctx, id.with("pressed"), down, MOTION_PRESS, Ease::Linear) * PRESS_SINK)
}

/// [`sink`] for the control of `response`, pressed while [`pressed`].
#[must_use]
pub fn press_sink(response: &Response) -> Vec2 {
    sink(&response.ctx, response.id, pressed(response))
}

/// The fill of the button-like control of `response` that the pointer tints: `rest` without the pointer, `hover`
/// under it, and while it is pressed ([`pressed`]) the pressed fill made from `hover` ([`theme::pressed`]); fading
/// to the hover in [`MOTION_TINT`] and to the pressed fill and back in [`MOTION_PRESS`]. Its ids are the control's.
#[must_use]
pub fn hover_fill(response: &Response, rest: Color32, hover: Color32) -> Color32 {
    lit_fill(&response.ctx, response.id, lit(response), pressed(response), rest, hover)
}

/// [`hover_fill`] for a control whose lit state is not its hover (a menu's line, lit by the keys too): `rest`, or
/// `hover` while `lit`, or the pressed fill made from `hover` while `down`, fading as [`hover_fill`] does, under the
/// ids of the control's `id`.
#[must_use]
pub fn lit_fill(ctx: &Context, id: Id, lit: bool, down: bool, rest: Color32, hover: Color32) -> Color32 {
    let shown = tint(ctx, id.with("hover"), lit, rest, hover);
    let pressing = motion::flag(ctx, id.with("pressed"), down, MOTION_PRESS, Ease::Linear);
    motion::mix(shown, theme::pressed(hover), pressing)
}

/// Whether the control of `response` is on its hover's tint: under the pointer, or pressed.
#[must_use]
pub fn lit(response: &Response) -> bool {
    response.hovered() || pressed(response)
}

/// The id of the hover's tint of the control of `response` ([`hover_fill`]): for an ink that follows the same
/// hover, with [`tint`] and [`lit`].
#[must_use]
pub fn hover_id(response: &Response) -> Id {
    response.id.with("hover")
}

/// Paints `fill` at `rect` with round corners of `radius`, unless it is clear: a tint at rest paints nothing.
pub fn fill_unless_clear(painter: &Painter, rect: Rect, radius: f32, fill: Color32) {
    if fill != Color32::TRANSPARENT {
        painter.rect_filled(rect, radius, fill);
    }
}

// While a mark glides it is painted by itself and the items' own tints of it are hidden: they must have arrived when
// it does, or the item it came to would fade in a second time.
const _: () = assert!(MOTION_TINT <= theme::MOTION_GLIDE, "a tint must settle within a glide");

/// What a gliding mark ([`glide`]) kept from the pass that last drew it.
#[derive(Clone, Copy, Debug)]
struct Mark {
    /// The list it was drawn in.
    list: Id,
    /// The item it marked.
    key: Id,
    /// That item's place.
    target: Rect,
    /// Where its glide to `target` started (`target` once it has arrived).
    from: Rect,
    /// Where it was drawn.
    drawn: Rect,
    /// The pass it was drawn in.
    pass: u64,
    /// Its glides so far: each one is a movement of its own.
    glides: u64,
}

/// Where to paint the mark `id` that marks one item of a list (the highlighted row, the chosen segment or page):
/// the item `key` of the list `list`, whose place this pass is `target`. The mark glides over [`theme::MOTION_GLIDE`]
/// (eased out) from where it was to `target` only when it moves to another item of the same list and the item it
/// was on is still where it was in the last pass (`place_of` gives an item's place this pass, `None` for one not
/// shown); also when it was drawn in the pass before. In every other case (the list was filtered, sorted, folded,
/// scrolled or replaced, the mark's item moved, the mark was not drawn) it is at `target` at once. Gives exactly
/// `target` at rest and with motion off; anything else is a mark on its way, to be painted by itself. Places are in
/// a frame that is the list's own (a table's rows unscrolled), so a scroll moves no place.
pub(crate) fn glide(ctx: &Context, id: Id, list: Id, key: Id, target: Rect, place_of: impl FnOnce(Id) -> Option<Rect>) -> Rect {
    let pass = ctx.cumulative_pass_nr();
    let kept = ctx.data(|data| data.get_temp::<Mark>(id));
    let (from, glides) = match kept {
        Some(mark) if mark.pass.saturating_add(1) == pass && mark.list == list => {
            if mark.key != key && place_of(mark.key) == Some(mark.target) {
                (mark.drawn, mark.glides.wrapping_add(1))
            } else if mark.key == key && mark.target == target {
                (mark.from, mark.glides)
            } else {
                (target, mark.glides.wrapping_add(1))
            }
        }
        Some(mark) => (target, mark.glides.wrapping_add(1)),
        None => (target, 0),
    };
    let share = if from == target { 1.0 } else { motion::flag_from(ctx, id.with(("glide", glides)), true, false, theme::MOTION_GLIDE, Ease::Out) };
    let (from, drawn) =
        if share >= 1.0 { (target, target) } else { (from, Rect::from_min_max(from.min.lerp(target.min, share), from.max.lerp(target.max, share))) };
    ctx.data_mut(|data| data.insert_temp(id, Mark { list, key, target, from, drawn, pass, glides }));
    drawn
}

/// How a thing that arrives is painted in a frame: how opaque (0 to 1), and how far from its place. Only its paint
/// moves: where it is placed, and so where it takes a press, is its place from its first frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Arrival {
    /// How opaque it is painted.
    pub opacity: f32,
    /// How far from its place it is painted.
    pub offset: Vec2,
}

impl Arrival {
    /// A thing at its place, whole: painted as it was drawn.
    pub const WHOLE: Arrival = Arrival { opacity: 1.0, offset: Vec2::ZERO };

    /// Whether it is painted as it was drawn.
    #[must_use]
    pub fn whole(self) -> bool {
        self.opacity >= 1.0 && self.offset == Vec2::ZERO
    }

    /// The same, painted `by` further from its place.
    #[must_use]
    pub fn moved(self, by: Vec2) -> Arrival {
        Arrival { offset: self.offset + by, ..self }
    }
}

/// How the arrival `id` is painted now: it fades in from nothing and slides from `from` to its place over
/// [`theme::MOTION_ARRIVE`], eased out, from the first frame it is asked for; exactly [`Arrival::WHOLE`] after it, and
/// with motion off at once. `id` names this one arrival (another arrival of the same thing is another id); ask for it
/// every frame the thing is drawn.
#[must_use]
pub fn arrive(ctx: &Context, id: Id, from: Vec2) -> Arrival {
    let share = motion::flag_from(ctx, id, true, false, theme::MOTION_ARRIVE, Ease::Out);
    if share >= 1.0 { Arrival::WHOLE } else { Arrival { opacity: share, offset: from * (1.0 - share) } }
}

/// What a place showed: the thing shown, the one before it and the pass it came in (when it came in another's place),
/// and the pass the place was last drawn in.
#[derive(Clone)]
struct Showing<T> {
    key: T,
    came: Option<(u64, T)>,
    pass: u64,
}

/// Notes that the place `id` (a screen, a dialog's line) shows `key` in this pass, and gives the pass `key` came in
/// with what the place showed before it, when it came in another's place while the place was drawn: in the pass
/// before, the place showed another. `None` while the place shows what it showed when it was first drawn after a
/// pass it was not drawn in (the window's first frame, a dialog that opens): nothing came, all is there at once.
/// What a thing is, is its `key`: the same key in a window of another size, scrolled, filtered or sorted, is the
/// same thing. Asked once a pass for each place, in every pass it is drawn.
pub(crate) fn came<T: Clone + PartialEq + Send + Sync + 'static>(ctx: &Context, id: Id, key: T) -> Option<(u64, T)> {
    let pass = ctx.cumulative_pass_nr();
    let kept = ctx.data(|data| data.get_temp::<Showing<T>>(id));
    let showing = match kept {
        Some(kept) if kept.pass == pass => kept,
        Some(kept) if kept.pass.saturating_add(1) == pass && kept.key == key => Showing { pass, ..kept },
        Some(kept) if kept.pass.saturating_add(1) == pass => Showing { came: Some((pass, kept.key)), key, pass },
        _ => Showing { key, came: None, pass },
    };
    let came = showing.came.clone();
    ctx.data_mut(|data| data.insert_temp(id, showing));
    came
}

/// How many shapes `layer` has had painted in this pass.
fn shapes_on(ctx: &Context, layer: egui::LayerId) -> usize {
    ctx.graphics(|layers| layers.get(layer).map_or(0, |list| list.next_idx().0))
}

/// Whether `shape` is part of a pane: a glass picture or a frosted sheet (a shape with a texture of its own), or a
/// frosted pane's edge, the outline painted at once after its sheet (`sheet` is the rectangle of the sheet painted
/// just before, kept from one shape to the next).
fn pane_part(shape: &egui::Shape, sheet: &mut Option<Rect>) -> bool {
    let before = sheet.take();
    match shape {
        egui::Shape::Rect(rect) if rect.fill_texture_id() != egui::TextureId::default() => {
            *sheet = Some(rect.rect);
            true
        }
        egui::Shape::Rect(rect) => before == Some(rect.rect) && rect.fill == Color32::TRANSPARENT,
        _ => shape.texture_id() != egui::TextureId::default(),
    }
}

/// The middle of what is seen of `clipped`: of its shape cut to its clip (a row half under its panel's edge is seen in
/// the panel), or of the whole shape when none of it is seen.
fn seen_middle(clipped: &egui::epaint::ClippedShape) -> egui::Pos2 {
    let bounds = clipped.shape.visual_bounding_rect();
    let seen = bounds.intersect(clipped.clip_rect);
    if seen.is_positive() { seen.center() } else { bounds.center() }
}

/// Whether a part of the window is arriving now, kept in the context's data while its `contents` are drawn.
#[derive(Clone, Copy, Debug)]
struct Within;

/// Where [`Within`] is kept.
fn within_id() -> Id {
    Id::unique("widgets-arriving-within")
}

/// Whether what is drawn now is drawn inside a part of the window that is arriving ([`arriving`]): a movement of its
/// own that starts now would be painted with the outer arrival alone, and then go on after it, so it pops; it is at
/// its end at once instead, and comes in with the outer part.
#[must_use]
pub(crate) fn within_arrival(ctx: &Context) -> bool {
    ctx.data(|data| data.get_temp::<Within>(within_id())).is_some()
}

/// Draws `contents` (which paints on `layer`) and paints what it painted there as `arrival` says: its colours faded
/// to the arrival's opacity and moved by its offset, each still cut to the room it was cut to and, when it lies in one
/// of `rooms` (the panes it is drawn on), also to that one, so nothing slides out of its glass. A pane among it (a
/// glass picture, a frosted sheet and its edge) is left as it was painted: no pane moves or fades for an arrival.
/// Where `contents` placed its controls, and so where they take a press, is unchanged. A whole arrival changes
/// nothing, and two arrivals never stack: a part that arrives inside one that is arriving takes the outer's alone.
/// Gives back what `contents` returned.
pub(crate) fn arriving<R>(ctx: &Context, layer: egui::LayerId, arrival: Arrival, rooms: &[Rect], contents: impl FnOnce() -> R) -> R {
    arriving_in(ctx, layer, Arriving { area: Rect::NOTHING, arrival, keep: false }, rooms, contents).0
}

/// How [`arriving_in`] paints what is drawn, and whether the picture of what lies in `area` is kept.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Arriving {
    /// The page's area: a shape whose middle, as far as it is seen (cut to its clip), lies in it is the page's.
    pub area: Rect,
    /// How what is drawn is painted.
    pub arrival: Arrival,
    /// Whether the page's shapes are given back as painted, for a ghost.
    pub keep: bool,
}

/// [`arriving`] as `how.arrival` says. With `how.keep`, also gives back the page's shapes (those whose seen middle
/// lies in `how.area`, no pane among them) as they were painted, each cut to the room it lies in and to the area: the
/// page's last picture, which a ghost repaints when another page comes in its place.
pub(crate) fn arriving_in<R>(
    ctx: &Context,
    layer: egui::LayerId,
    how: Arriving,
    rooms: &[Rect],
    contents: impl FnOnce() -> R,
) -> (R, Vec<egui::epaint::ClippedShape>) {
    let moving = !how.arrival.whole() && !within_arrival(ctx);
    if !moving && !how.keep {
        return (contents(), Vec::new());
    }
    let start = shapes_on(ctx, layer);
    if moving {
        ctx.data_mut(|data| data.insert_temp(within_id(), Within));
    }
    let inner = contents();
    if moving {
        ctx.data_mut(|data| data.remove::<Within>(within_id()));
    }
    let end = shapes_on(ctx, layer);
    let mut kept = Vec::new();
    ctx.graphics_mut(|layers| {
        let list = layers.entry(layer);
        let mut sheet = None;
        for index in start..end {
            list.mutate_shape(egui::layers::ShapeIdx(index), |clipped| {
                if pane_part(&clipped.shape, &mut sheet) {
                    return;
                }
                let at = seen_middle(clipped);
                let room = rooms.iter().find(|room| room.contains(at));
                let inside = how.area.contains(at);
                if moving {
                    let arrival = how.arrival;
                    if let Some(room) = room {
                        clipped.clip_rect = clipped.clip_rect.intersect(*room);
                    }
                    clipped.shape.translate(arrival.offset);
                    crate::overlay::faded(&mut clipped.shape, arrival.opacity);
                }
                if how.keep && inside {
                    let mut copy = clipped.clone();
                    copy.clip_rect = room.map_or(copy.clip_rect, |room| copy.clip_rect.intersect(*room)).intersect(how.area);
                    kept.push(copy);
                }
            });
        }
    });
    (inner, kept)
}

#[cfg(test)]
pub(crate) mod tests {
    use egui::{Context, FullOutput, RawInput, Rect, vec2};

    use super::*;
    use crate::theme::{self, MOTION_GLIDE, Mode, TEXT};

    /// A context with the window's faces installed, and motion off: every movement is at its end in its first frame
    /// and asks for no frame, so a test sees what a still window draws.
    pub(crate) fn context() -> Context {
        let ctx = bare();
        assets::install_fonts(&ctx);
        ctx
    }

    /// A context without the window's faces, motion off: for tests that draw no text (the baker's). Every test
    /// context is made here.
    pub(crate) fn bare() -> Context {
        let ctx = Context::default();
        crate::motion::set_on(&ctx, false);
        ctx
    }

    #[test]
    fn a_switchs_track_and_knob_are_the_drawings() {
        let rect = Rect::from_min_size(egui::pos2(100.0, 50.0), vec2(48.0, 36.0));
        let track = switch_track(rect);
        assert_eq!((track.size(), track.center()), (vec2(32.0, 18.0), rect.center()), "the drawing's 32 by 18, centred");
        let off = switch_knob(track, 0.0);
        let on = switch_knob(track, 1.0);
        assert_eq!((off.size(), off.left(), off.center().y), (vec2(14.0, 14.0), track.left() + 2.0, track.center().y));
        assert_eq!((on.right(), on.center().y), (track.right() - 2.0, track.center().y));
        let half = switch_knob(track, 0.5);
        assert!(off.left() < half.left() && half.left() < on.left(), "the knob does not glide between its ends");
        // Smaller room cuts the track; nothing has a negative size.
        assert_eq!(switch_track(Rect::from_min_size(egui::Pos2::ZERO, vec2(10.0, 4.0))).size(), vec2(10.0, 4.0));
    }

    #[test]
    fn a_chip_and_a_choice_are_the_drawings() {
        let ctx = context();
        let mut measured = None;
        ctx.run_ui(egui::RawInput::default(), |ui| {
            let painter = ui.painter();
            let words = width(painter, "AsP3X", &font(TEXT, assets::medium_family()));
            let choice = Rect::from_min_size(egui::pos2(0.0, 0.0), vec2(choice_width(painter, &["Auto", "https", "ssh"]), 32.0));
            measured = Some((words, chip_width(painter, "AsP3X"), choice_rects(painter, choice, &["Auto", "https", "ssh"]), choice));
        })
        .drop_without_applying_deltas();
        let (words, chip, options, choice) = measured.unwrap();
        // A chip: 12 before the words, 6 to its "x" of 14, 6 after it.
        assert!((chip - (12.0 + words + 6.0 + 14.0 + 6.0)).abs() < 1e-3);
        let rect = Rect::from_min_size(egui::pos2(10.0, 20.0), vec2(chip, 28.0));
        let remove = chip_remove(rect);
        assert_eq!((remove.right(), remove.height(), remove.width()), (rect.right(), 28.0, 26.0), "its x's part is its right end");
        // A choice: 4 inside its edge, options 24 high and 2 apart, the last ending 4 before its right edge.
        assert_eq!(options.len(), 3);
        assert_eq!((options[0].left(), options[0].height(), options[0].center().y), (4.0, 24.0, choice.center().y));
        assert!((options[1].left() - options[0].right() - 2.0).abs() < 1e-3);
        assert!((choice.right() - options[2].right() - 4.0).abs() < 1e-3);
    }

    #[test]
    fn a_switch_takes_the_focus_and_a_click_or_space_presses_it() {
        let ctx = context();
        let id = Id::unique("switch-under-test");
        let window = Rect::from_min_size(egui::Pos2::ZERO, vec2(800.0, 600.0));
        let place = Rect::from_min_size(egui::pos2(300.0, 300.0), vec2(32.0, 18.0));
        let mut on = false;
        let frame = |events: Vec<Event>, on: &mut bool| {
            let input = RawInput { screen_rect: Some(window), events, ..Default::default() };
            let mut pressed = false;
            ctx.run_ui(input, |ui| {
                crate::overlay::show(ui.ctx(), |ui| {
                    crate::overlay::shield(ui, window, Id::unique("switch-shield"));
                    crate::overlay::walk(ui, &[id]);
                    pressed = switch(ui, place, (*on, "Under test"), theme::palette(Mode::Light), id);
                });
            })
            .drop_without_applying_deltas();
            if pressed {
                *on = !*on;
            }
            pressed
        };
        let key = |key, pressed| Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: Modifiers::NONE };
        let button = |pressed| Event::PointerButton { pos: place.center(), button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
        assert!(!frame(Vec::new(), &mut on));
        // A click on it.
        assert!(!frame(vec![Event::PointerMoved(place.center())], &mut on));
        assert!(!frame(vec![button(true)], &mut on));
        assert!(frame(vec![button(false)], &mut on), "a click did not press it");
        assert!(on);
        // Tab gives it the focus, Space presses it.
        frame(vec![key(Key::Tab, true), key(Key::Tab, false)], &mut on);
        assert_eq!(ctx.memory(egui::Memory::focused), Some(id), "Tab did not give it the focus");
        assert!(frame(vec![key(Key::Space, true), Event::Text(" ".to_owned()), key(Key::Space, false)], &mut on), "Space did not press it");
        assert!(!on);
        // Space held down: its first press presses it, its repeats press nothing.
        let repeat = Event::Key { key: Key::Space, physical_key: None, pressed: true, repeat: true, modifiers: Modifiers::NONE };
        let mut presses = usize::from(frame(vec![key(Key::Space, true), Event::Text(" ".to_owned())], &mut on));
        for _ in 0..8 {
            presses += usize::from(frame(vec![repeat.clone(), Event::Text(" ".to_owned())], &mut on));
        }
        frame(vec![key(Key::Space, false)], &mut on);
        assert_eq!(presses, 1, "a held Space pressed it again and again");
        assert!(on);
        // A screen reader's click action, with no key in its frame, presses it.
        let request = egui::accesskit::ActionRequest {
            action: egui::accesskit::Action::Click,
            target_tree: egui::accesskit::TreeId::ROOT,
            target_node: id.accesskit_id(),
            data: None,
        };
        assert!(frame(vec![Event::AccessKitActionRequest(request)], &mut on), "a screen reader's click did not press it");
        assert!(!on);
    }

    #[test]
    fn a_switch_is_named_for_a_screen_reader() {
        let ctx = context();
        ctx.enable_accesskit();
        let id = Id::unique("switch-named");
        let window = Rect::from_min_size(egui::Pos2::ZERO, vec2(800.0, 600.0));
        let place = Rect::from_min_size(egui::pos2(300.0, 300.0), vec2(32.0, 18.0));
        let output = ctx.run_ui(RawInput { screen_rect: Some(window), ..Default::default() }, |ui| {
            crate::overlay::show(ui.ctx(), |ui| {
                let _ = switch(ui, place, (true, "Blur the backdrop"), theme::palette(Mode::Light), id);
            });
        });
        let update = output.platform_output.accesskit_update.clone().expect("no accessibility tree");
        output.drop_without_applying_deltas();
        let node = update.nodes.iter().find(|(node, _)| *node == id.accesskit_id()).map(|(_, node)| node).expect("the switch is not in the tree");
        assert_eq!(node.label(), Some("Blur the backdrop"));
    }

    #[test]
    fn a_shape_half_out_of_the_page_area_is_the_pages_by_the_part_of_it_that_is_seen() {
        let ctx = bare();
        let area = Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(200.0, 100.0));
        // A row whose middle lies under the area's edge, but cut to the area: all that is seen of it is in the area.
        let row = Rect::from_min_max(egui::pos2(10.0, 80.0), egui::pos2(190.0, 140.0));
        let below = Rect::from_min_max(egui::pos2(10.0, 120.0), egui::pos2(190.0, 140.0));
        let input = RawInput { screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(400.0, 300.0))), ..Default::default() };
        let mut kept = Vec::new();
        ctx.run_ui(input, |ui| {
            let how = Arriving { area, arrival: Arrival::WHOLE, keep: true };
            kept = arriving_in(&ui.ctx().clone(), ui.layer_id(), how, &[area], || {
                ui.painter().with_clip_rect(area).rect_filled(row, 0.0, Color32::RED);
                // Not cut: wholly outside the area, not the page's.
                ui.painter().rect_filled(below, 0.0, Color32::BLUE);
            })
            .1;
        })
        .drop_without_applying_deltas();
        assert_eq!(kept.len(), 1, "{kept:?}");
        assert!(matches!(&kept[0].shape, egui::Shape::Rect(rect) if rect.rect == row) && area.contains_rect(kept[0].clip_rect));
    }

    /// Every test context comes from [`bare`], so none has motion on by accident: no other place in the crate's
    /// sources makes a context, except the start-up check of the faces (`assets::ready_context`, which draws
    /// nothing) and the motion test that a fresh context has motion on.
    #[test]
    fn every_test_context_is_made_with_motion_off() {
        let needle = concat!("Context", "::default()");
        let mut found = Vec::new();
        let mut folders = vec![std::path::PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/src"))];
        while let Some(folder) = folders.pop() {
            for entry in std::fs::read_dir(&folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    folders.push(path);
                } else if path.extension().is_some_and(|extension| extension == "rs") {
                    let count = std::fs::read_to_string(&path).unwrap().matches(needle).count();
                    if count > 0 {
                        found.push((path.file_name().unwrap().to_string_lossy().into_owned(), count));
                    }
                }
            }
        }
        found.sort();
        let expected = [("assets.rs", 1), ("motion.rs", 1), ("widgets.rs", 1)].map(|(name, count)| (name.to_owned(), count));
        assert_eq!(found, expected, "a context made outside `widgets::tests::bare` may have motion on");
    }

    /// Where the top row's main button stands in the tests of its fill.
    const MAIN: Rect = Rect { min: pos2(600.0, 60.0), max: pos2(760.0, 96.0) };

    /// Draws the top row's main button at [`MAIN`] in `ui`, in the light mode; whether it was clicked.
    fn draw_main(ui: &mut Ui) -> bool {
        main_action(ui, MAIN, Icon::Plus, "Add repository", false, theme::palette(Mode::Light), Id::unique("test-main"))
    }

    /// The fill painted over the main button's accent among `shapes` (the hover's, or the pressed one): clear when
    /// none is.
    fn over_main(shapes: &[egui::epaint::ClippedShape]) -> Color32 {
        let accent = theme::palette(Mode::Light).accent;
        shapes
            .iter()
            .rev()
            .find_map(|clipped| match &clipped.shape {
                egui::Shape::Rect(rect) if rect.rect == MAIN && rect.fill != accent => Some(rect.fill),
                _ => None,
            })
            .unwrap_or(Color32::TRANSPARENT)
    }

    /// Whether `colour` lies between `from` and `to` and is neither: each channel between theirs, its opacity
    /// strictly between.
    fn strictly_between(from: Color32, to: Color32, colour: Color32) -> bool {
        let channels = from.to_array().into_iter().zip(to.to_array()).zip(colour.to_array());
        channels.clone().all(|((a, b), c)| a.min(b) <= c && c <= a.max(b)) && from.a().min(to.a()) < colour.a() && colour.a() < from.a().max(to.a())
    }

    /// A press of the primary button (`pressed`) or its release at `at`.
    fn primary(at: Pos2, pressed: bool) -> Event {
        Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE }
    }

    #[test]
    fn a_buttons_hover_fades_in_over_its_time_and_back_the_same_way() {
        let hover = theme::palette(Mode::Light).on_glass.gamma_multiply(HOVER_OPACITY);
        let half = f64::from(MOTION_TINT) / 2.0;
        let mut moving = moving();
        let mut fill = |after: f64, events: Vec<Event>| over_main(&moving.frame_with(after, events, draw_main).1);
        assert_eq!(fill(0.0, vec![Event::PointerMoved(pos2(10.0, 10.0))]), Color32::TRANSPARENT, "a fill with the pointer elsewhere");
        // The pointer arrives: the fill starts at rest, is on its way halfway through the time, the hover's at its end.
        assert_eq!(fill(0.0, vec![Event::PointerMoved(MAIN.center())]), Color32::TRANSPARENT, "the hover was there at once");
        let arriving = fill(half, Vec::new());
        assert!(strictly_between(Color32::TRANSPARENT, hover, arriving), "halfway in: {arriving:?}");
        assert_eq!(fill(half, Vec::new()), hover, "not the hover's fill once its time is over");
        assert_eq!(fill(1.0, Vec::new()), hover);
        // The pointer leaves: the same way back.
        assert_eq!(fill(0.0, vec![Event::PointerMoved(pos2(10.0, 10.0))]), hover, "the hover went at once");
        let leaving = fill(half, Vec::new());
        assert!(strictly_between(Color32::TRANSPARENT, hover, leaving), "halfway out: {leaving:?}");
        for (going, coming) in leaving.to_array().into_iter().zip(arriving.to_array()) {
            assert!(going.abs_diff(coming) <= 1, "halfway out {leaving:?} is not halfway in {arriving:?}");
        }
        assert_eq!(fill(half, Vec::new()), Color32::TRANSPARENT, "the hover stayed after its time");
    }

    #[test]
    fn a_button_held_down_is_drawn_pressed_and_acts_once_on_release() {
        let hover = theme::palette(Mode::Light).on_glass.gamma_multiply(HOVER_OPACITY);
        let ctx = context();
        let at = MAIN.center();
        let mut seen = Vec::new();
        for events in [vec![], vec![Event::PointerMoved(at)], vec![primary(at, true)], vec![], vec![primary(at, false)], vec![]] {
            let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1440.0, 900.0))), events, ..Default::default() };
            let mut clicked = false;
            let mut output = ctx.run_ui(input, |ui| clicked = draw_main(ui));
            seen.push((clicked, over_main(&std::mem::take(&mut output.shapes))));
            output.drop_without_applying_deltas();
        }
        let pressed = theme::pressed(hover);
        let expected = [(false, Color32::TRANSPARENT), (false, hover), (false, pressed), (false, pressed), (true, hover), (false, hover)];
        assert_eq!(seen, expected, "held down it is pressed, and it acts once, on release");
    }

    /// Where the main button's words are painted among `shapes`: the top left of their galley.
    fn main_words(shapes: &[egui::epaint::ClippedShape]) -> Pos2 {
        shapes
            .iter()
            .find_map(|clipped| match &clipped.shape {
                egui::Shape::Text(text) if text.galley.text() == "Add repository" => Some(text.pos),
                _ => None,
            })
            .unwrap()
    }

    #[test]
    fn a_held_buttons_words_sink_over_the_press_time_and_rise_on_release() {
        let half = f64::from(MOTION_PRESS) / 2.0;
        let at = MAIN.center();
        let mut moving = moving();
        let mut words = |after: f64, events: Vec<Event>| main_words(&moving.frame_with(after, events, draw_main).1);
        let rest = words(0.0, vec![Event::PointerMoved(at)]);
        // At rest the words stand where the button lays them out: after its padding and icon, on its middle.
        assert!((rest.x - (MAIN.left() + MAIN_ACTION_PAD[0] + ICON + ACTION_GAP)).abs() < 1e-3, "{rest:?}");
        assert_eq!(words(1.0, Vec::new()), rest, "the hover moved the words");
        assert_eq!(words(0.0, vec![primary(at, true)]), rest, "the words sank at once");
        let midway = words(half, Vec::new());
        assert!(midway.y > rest.y && midway.y < rest.y + PRESS_SINK, "halfway down: {midway:?} from {rest:?}");
        assert_eq!(midway.x, rest.x);
        let down = words(half, Vec::new());
        assert_eq!(down, rest + vec2(0.0, PRESS_SINK), "not one point lower once the press's time is over");
        assert_eq!(words(1.0, Vec::new()), down);
        assert_eq!(words(0.0, vec![primary(at, false)]), down, "the words rose at once");
        assert_eq!(words(2.0 * half, Vec::new()), rest, "not back after the release");
    }

    #[test]
    fn a_press_held_long_and_moved_inside_the_button_stays_pressed() {
        let hover = theme::palette(Mode::Light).on_glass.gamma_multiply(HOVER_OPACITY);
        let ctx = context();
        let (at, moved) = (MAIN.center(), MAIN.center() + vec2(10.0, 0.0));
        let mut seen = Vec::new();
        for (time, events) in
            [(0.0, vec![Event::PointerMoved(at)]), (0.1, vec![primary(at, true)]), (2.1, vec![Event::PointerMoved(moved)]), (2.2, vec![])]
        {
            let input =
                RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1440.0, 900.0))), time: Some(time), events, ..Default::default() };
            let mut output = ctx.run_ui(input, |ui| {
                draw_main(ui);
            });
            let shapes = std::mem::take(&mut output.shapes);
            seen.push((over_main(&shapes), main_words(&shapes).y));
            output.drop_without_applying_deltas();
        }
        let (pressed, rest) = (theme::pressed(hover), seen[0].1);
        assert_eq!(seen[1], (pressed, rest + PRESS_SINK));
        assert_eq!(seen[2..], [(pressed, rest + PRESS_SINK); 2], "held two seconds and moved ten points inside it, it lost its press");
    }

    #[test]
    fn a_press_dragged_off_the_button_and_back_is_no_press_of_it() {
        let hover = theme::palette(Mode::Light).on_glass.gamma_multiply(HOVER_OPACITY);
        let ctx = context();
        let (at, away) = (MAIN.center(), MAIN.right_center() + vec2(200.0, 0.0));
        let mut seen = Vec::new();
        let frames = [
            vec![Event::PointerMoved(at)],
            vec![primary(at, true)],
            vec![Event::PointerMoved(away)],
            vec![Event::PointerMoved(at)],
            vec![],
            vec![primary(at, false)],
        ];
        for (index, events) in frames.into_iter().enumerate() {
            let time = Some(0.1 * f64::from(u8::try_from(index).unwrap()));
            let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1440.0, 900.0))), time, events, ..Default::default() };
            let mut clicked = false;
            let mut output = ctx.run_ui(input, |ui| clicked = draw_main(ui));
            seen.push((clicked, over_main(&std::mem::take(&mut output.shapes))));
            output.drop_without_applying_deltas();
        }
        assert_eq!(seen[1], (false, theme::pressed(hover)), "the press itself");
        assert_eq!(seen[2], (false, Color32::TRANSPARENT), "off the button");
        // egui does not click on the release of a press that left the button: back on it, held, it does not look
        // pressed (egui gives it no hover while the button is still held), and it is hovered once let go.
        assert!(seen[3..5].iter().all(|seen| *seen == (false, Color32::TRANSPARENT)), "back on the button, the press it left shows again: {seen:?}");
        assert_eq!(seen[5], (false, hover), "the release clicked or left no hover");
    }

    #[test]
    fn a_segments_hover_fades_in_over_its_time() {
        let palette = theme::palette(Mode::Light);
        let hover = palette.on_glass.gamma_multiply(HOVER_OPACITY);
        let rect = Rect::from_min_size(pos2(300.0, 200.0), vec2(400.0, 36.0));
        let shown = [Segment { words: "All", count: "13", chosen: true }, Segment { words: "With changes", count: "6", chosen: false }];
        let place = with_ui(|ui| segment_rects(ui.painter(), rect, &shown)[1]);
        let mut moving = moving();
        let mut fill = |after: f64, events: Vec<Event>| {
            let shapes = moving.frame_with(after, events, |ui| segments(ui, rect, &shown, palette)).1;
            shapes
                .iter()
                .find_map(|clipped| match &clipped.shape {
                    egui::Shape::Rect(drawn) if drawn.rect == place => Some(drawn.fill),
                    _ => None,
                })
                .unwrap()
        };
        let half = f64::from(MOTION_TINT) / 2.0;
        assert_eq!(fill(0.0, Vec::new()), Color32::TRANSPARENT);
        assert_eq!(fill(0.0, vec![Event::PointerMoved(place.center())]), Color32::TRANSPARENT, "the hover was there at once");
        let midway = fill(half, Vec::new());
        assert!(strictly_between(Color32::TRANSPARENT, hover, midway), "halfway in: {midway:?}");
        assert_eq!(fill(half, Vec::new()), hover);
    }

    /// The rectangles of the shapes among `shapes` filled with `fill`.
    pub(crate) fn filled(shapes: &[egui::epaint::ClippedShape], fill: Color32) -> Vec<Rect> {
        shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                egui::Shape::Rect(drawn) if drawn.fill == fill => Some(drawn.rect),
                egui::Shape::Path(path) if path.fill == fill => Some(Rect::from_points(&path.points)),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn the_chosen_segments_pill_glides_to_the_segment_chosen_next() {
        let palette = theme::palette(Mode::Light);
        let rect = Rect::from_min_size(pos2(300.0, 200.0), vec2(400.0, 36.0));
        let chose =
            |second: bool| [Segment { words: "All", count: "13", chosen: !second }, Segment { words: "With changes", count: "6", chosen: second }];
        let places = with_ui(|ui| segment_rects(ui.painter(), rect, &chose(false)));
        let mut moving = moving();
        let pills = |moving: &mut Moving, after: f64, second: bool| {
            filled(&moving.frame_with(after, Vec::new(), |ui| segments(ui, rect, &chose(second), palette)).1, palette.selection)
        };
        assert_eq!(pills(&mut moving, 0.0, false), [places[0]]);
        assert_eq!(pills(&mut moving, 0.0, false), [places[0]]);
        // Chosen: the pill starts where it was, is on its way halfway through the glide, and at the segment after it.
        assert_eq!(pills(&mut moving, 0.0, true), [places[0]], "the pill left at once");
        let midway = pills(&mut moving, f64::from(MOTION_GLIDE) / 2.0, true);
        assert_eq!(midway.len(), 1, "{midway:?}");
        assert!(places[0].left() < midway[0].left() && midway[0].left() < places[1].left(), "{midway:?}");
        assert!(places[0].width() < midway[0].width() && midway[0].width() < places[1].width(), "{midway:?}");
        assert_eq!(pills(&mut moving, f64::from(MOTION_GLIDE) / 2.0, true), [places[1]], "the pill is not at the chosen segment after its time");
        pills(&mut moving, 0.1, true);
        assert!(!moving.repaint, "a pill at rest asks for no frame");
        // With motion off it is at the chosen segment at once.
        motion::set_on(&moving.ctx, false);
        assert_eq!(pills(&mut moving, 0.01, false), [places[0]]);
    }

    #[test]
    fn a_mark_glides_only_between_two_items_in_view_of_one_list_and_is_elsewhere_at_once() {
        let mut moving = moving();
        let (mark, list) = (Id::unique("test-mark"), Id::unique("test-list"));
        let row = |index: u8| Rect::from_min_size(pos2(0.0, 40.0 * f32::from(index)), vec2(200.0, 40.0));
        let all = |key: Id| (0..10u8).find(|&at| Id::unique(at) == key).map(row);
        let mut at = |after: f64, list: Id, index: u8| moving.frame(after, |ui| glide(ui.ctx(), mark, list, Id::unique(index), row(index), all));
        assert_eq!(at(0.0, list, 1), row(1), "on first sight it is at its item");
        // To another item: on its way, then there.
        assert_eq!(at(0.0, list, 3), row(1));
        let midway = at(f64::from(MOTION_GLIDE) / 2.0, list, 3);
        assert!(row(1).top() < midway.top() && midway.top() < row(3).top(), "{midway:?}");
        // Turned midway, it glides on from where it is.
        let turned = at(0.0, list, 0);
        assert_eq!(turned, midway, "{turned:?}");
        let back = at(f64::from(MOTION_GLIDE) / 2.0, list, 0);
        assert!(row(0).top() < back.top() && back.top() < midway.top(), "{back:?}");
        assert_eq!(at(f64::from(MOTION_GLIDE), list, 0), row(0));
        // Another list: there at once.
        assert_eq!(at(0.01, Id::unique("another-list"), 5), row(5));
        // A pass it was not drawn in: there at once.
        moving.frame(0.01, |_| ());
        let mut at = |after: f64, index: u8| moving.frame(after, |ui| glide(ui.ctx(), mark, list, Id::unique(index), row(index), all));
        assert_eq!(at(0.01, 7), row(7));
        // The item it was on is not where it was (the list moved): there at once.
        let shifted = |key: Id| (0..10u8).find(|&at| Id::unique(at) == key).map(|at| row(at).translate(vec2(0.0, 5.0)));
        assert_eq!(moving.frame(0.01, |ui| glide(ui.ctx(), mark, list, Id::unique(2u8), row(2), shifted)), row(2));
        // The item it was on is out of view: there at once.
        assert_eq!(moving.frame(0.01, |ui| glide(ui.ctx(), mark, list, Id::unique(4u8), row(4), |_| None)), row(4));
        moving.frame(0.01, |ui| glide(ui.ctx(), mark, list, Id::unique(4u8), row(4), |_| None));
        assert!(!moving.repaint);
    }

    #[test]
    fn only_the_primary_button_held_on_a_control_presses_it() {
        let rect = MAIN;
        let at = rect.center();
        let button = |button, pressed| Event::PointerButton { pos: at, button, pressed, modifiers: Modifiers::NONE };
        let held = |events: Vec<Vec<Event>>| {
            let ctx = context();
            let mut said = Vec::new();
            for events in events {
                let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1440.0, 900.0))), events, ..Default::default() };
                ctx.run_ui(input, |ui| said.push(pressed(&ui.interact(rect, Id::unique("test-press"), Sense::CLICK)))).drop_without_applying_deltas();
            }
            said
        };
        let primary_held = held(vec![vec![Event::PointerMoved(at)], vec![button(egui::PointerButton::Primary, true)], vec![]]);
        assert_eq!(primary_held, [false, true, true]);
        let secondary_held = held(vec![vec![Event::PointerMoved(at)], vec![button(egui::PointerButton::Secondary, true)], vec![]]);
        assert_eq!(secondary_held, [false, false, false], "the secondary button presses nothing");
        // Pressed elsewhere and moved onto it: no press of it.
        let elsewhere = pos2(10.0, 10.0);
        let from_elsewhere = held(vec![
            vec![Event::PointerMoved(elsewhere)],
            vec![Event::PointerButton { pos: elsewhere, button: egui::PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE }],
            vec![Event::PointerMoved(at)],
        ]);
        assert_eq!(from_elsewhere, [false, false, false], "a press that began elsewhere");
    }

    #[test]
    fn the_test_contexts_have_motion_off() {
        assert!(!crate::motion::on(&context()));
        assert!(!crate::motion::on(&bare()));
        assert!(crate::motion::on(&moving().ctx));
    }

    /// A context with motion on, run frame by frame on a clock the test moves by hand ([`Moving::frame`]). Its first
    /// frames, in which egui asks for more frames of its own, are drawn already (empty, at 0 s), so a frame's
    /// [`Moving::repaint`] is what its own drawing asked for.
    pub(crate) fn moving() -> Moving {
        let ctx = context();
        crate::motion::set_on(&ctx, true);
        let mut moving = Moving { ctx, time: 0.0, repaint: true };
        for _ in 0..4 {
            if !moving.repaint {
                break;
            }
            moving.frame(0.0, |_| ());
        }
        assert!(!moving.repaint, "egui still asks for frames after four empty ones");
        moving
    }

    /// A window of 1440 by 900 points with motion on, whose clock moves only when a test says by how much.
    pub(crate) struct Moving {
        /// The window's context.
        pub(crate) ctx: Context,
        /// egui's clock at the last frame, in seconds.
        pub(crate) time: f64,
        /// Whether the last frame asked for the next one at once. egui keeps each request for one frame more, so the
        /// frame after the last that asked has it too.
        pub(crate) repaint: bool,
    }

    impl Moving {
        /// Runs one frame of `body`, `after` seconds on egui's clock after the last one (0 for the first frame
        /// at 0), and gives back what it returned; [`Moving::repaint`] then says whether the frame asked for another.
        pub(crate) fn frame<R>(&mut self, after: f64, body: impl FnOnce(&mut Ui) -> R) -> R {
            self.frame_with(after, Vec::new(), body).0
        }

        /// [`Moving::frame`] with `events` (the pointer's, the keys'), giving also the shapes the frame painted.
        pub(crate) fn frame_with<R>(
            &mut self,
            after: f64,
            events: Vec<Event>,
            body: impl FnOnce(&mut Ui) -> R,
        ) -> (R, Vec<egui::epaint::ClippedShape>) {
            self.time += after;
            let mut body = Some(body);
            let mut out = None;
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1440.0, 900.0))),
                time: Some(self.time),
                events,
                ..Default::default()
            };
            let mut output: FullOutput = self.ctx.run_ui(input, |ui| {
                if let Some(body) = body.take() {
                    out = Some(body(ui));
                }
            });
            self.repaint = output.viewport_output.get(&egui::ViewportId::ROOT).is_some_and(|viewport| viewport.repaint_delay.is_zero());
            let shapes = std::mem::take(&mut output.shapes);
            output.drop_without_applying_deltas();
            (out.unwrap(), shapes)
        }
    }

    /// Runs one frame of `body` in a window of 1440 by 900 points and gives back what it returned.
    fn with_ui<R>(body: impl FnOnce(&mut Ui) -> R) -> R {
        let ctx = context();
        let mut body = Some(body);
        let mut out = None;
        let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1440.0, 900.0))), ..Default::default() };
        let output: FullOutput = ctx.run_ui(input, |ui| {
            if let Some(body) = body.take() {
                out = Some(body(ui));
            }
        });
        output.drop_without_applying_deltas();
        out.unwrap()
    }

    #[test]
    fn an_empty_fields_hint_is_drawn_in_the_quiet_colour() {
        for mode in [Mode::Light, Mode::Dark] {
            let palette = theme::palette(mode);
            let ctx = context();
            let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1440.0, 900.0))), ..Default::default() };
            let mut text = String::new();
            let output = ctx.run_ui(input, |ui| {
                let rect = Rect::from_min_size(pos2(100.0, 100.0), vec2(280.0, 36.0));
                field(ui, rect, &mut text, "Filter repositories", Icon::Search, palette, Id::unique("hint-test"));
            });
            // egui would draw it in its own weak text colour, whatever colour the hint asks for.
            let hint = output.shapes.iter().find_map(|clipped| match &clipped.shape {
                egui::Shape::Text(shape) if shape.galley.text() == "Filter repositories" => {
                    let section = shape.galley.job.sections[0].format.color;
                    Some(if section == Color32::PLACEHOLDER { shape.fallback_color } else { section })
                }
                _ => None,
            });
            output.drop_without_applying_deltas();
            assert_eq!(hint, Some(palette.quiet), "{mode:?}");
        }
    }

    #[test]
    fn the_top_rows_main_button_never_takes_the_keyboards_focus() {
        let palette = theme::palette(Mode::Light);
        let ctx = context();
        let id = Id::unique("main-action-test");
        let rect = Rect::from_min_size(pos2(100.0, 100.0), vec2(180.0, 36.0));
        let tab = egui::Event::Key { key: egui::Key::Tab, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE };
        let input = |events| RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1440.0, 900.0))), events, ..Default::default() };
        let focus_ring = |output: &FullOutput| {
            output.shapes.iter().any(|clipped| matches!(&clipped.shape, egui::Shape::Rect(shape) if shape.stroke.color == palette.focus))
        };
        // Asked for the focus, and Tab pressed: it keeps neither, so no ring is ever drawn on it.
        ctx.run_ui(input(Vec::new()), |ui| {
            ui.memory_mut(|memory| memory.request_focus(id));
            main_action(ui, rect, Icon::Plus, "Add repository", false, palette, id);
        })
        .drop_without_applying_deltas();
        for events in [Vec::new(), vec![tab.clone()], vec![tab]] {
            let output = ctx.run_ui(input(events), |ui| {
                main_action(ui, rect, Icon::Plus, "Add repository", false, palette, id);
            });
            assert!(!ctx.memory(|memory| memory.has_focus(id)), "the top row's main button took the keyboard's focus");
            assert!(!focus_ring(&output));
            output.drop_without_applying_deltas();
        }
    }

    #[test]
    fn a_name_that_does_not_fit_ends_in_an_ellipsis() {
        let font = font(TEXT, assets::medium_family());
        let (long, short, none, width_of_long) = with_ui(|ui| {
            let long = ellipsis("customer-portal-translations", &font, 80.0, ui);
            let width_of_long = width(ui.painter(), &long, &font);
            (long, ellipsis("api", &font, 80.0, ui), ellipsis("customer-portal-translations", &font, 0.0, ui), width_of_long)
        });
        assert!(long.ends_with('…'), "{long}");
        assert!(long.starts_with("custom"), "{long}");
        assert!(width_of_long <= 80.0, "{long} is {width_of_long} wide");
        assert_eq!(short, "api");
        assert_eq!(none, "");
    }

    #[test]
    fn a_cut_text_keeps_as_much_as_fits() {
        let font = font(TEXT, FontFamily::Proportional);
        let (cut, longer) = with_ui(|ui| {
            let cut = ellipsis("customer-portal-translations", &font, 120.0, ui);
            // One character more than was kept does not fit.
            let kept = cut.trim_end_matches('…').chars().count();
            let longer: String = "customer-portal-translations".chars().take(kept + 1).collect::<String>() + "…";
            (cut, width(ui.painter(), &longer, &font))
        });
        assert!(cut.ends_with('…'));
        assert!(longer > 120.0, "{cut}: one more character would still fit");
    }

    #[test]
    fn a_folder_loses_its_middle_to_fit_its_column() {
        let font = font(TEXT, FontFamily::Proportional);
        let path = r"D:\code\tools\release-scripts";
        let (whole, column, narrow, narrow_width, none) = with_ui(|ui| {
            let whole = path_to_fit(path, &font, 300.0, ui);
            // The folder column of the design: the drawing's path loses its middle there too.
            let column = path_to_fit(path, &font, theme::COLUMN_FOLDER, ui);
            let narrow = path_to_fit(path, &font, 110.0, ui);
            let narrow_width = width(ui.painter(), &narrow, &font);
            (whole, column, narrow, narrow_width, path_to_fit(path, &font, 0.0, ui))
        });
        assert_eq!(whole, path);
        assert!(column.starts_with(r"D:\…\") && column.ends_with(r"\release-scripts"), "{column}");
        assert!(narrow.starts_with(r"D:\…"), "{narrow}");
        assert!(narrow.ends_with("scripts"), "{narrow}");
        assert!(narrow_width <= 110.0, "{narrow} is {narrow_width} wide");
        assert_eq!(none, "");
    }

    #[test]
    fn a_capsule_is_as_wide_as_its_items_and_only_its_actions_take_a_press() {
        let palette = theme::palette(Mode::Light);
        let items = [Item::Label("2 selected"), Item::action(Icon::X, "")];
        let width = with_ui(|ui| capsule_width(ui.painter(), &items));
        let words = with_ui(|ui| self::width(ui.painter(), "2 selected", &font(TEXT, assets::medium_family())));
        // The design's padding, the label's padding and words, a gap, and the round clear button.
        assert!((width - (CAPSULE_PAD + LABEL_PAD[0] + words + LABEL_PAD[1] + CAPSULE_GAP + ACTION_HEIGHT + CAPSULE_PAD)).abs() < 1e-3, "{width}");
        let rect = Rect::from_min_size(pos2(880.0, 60.0), vec2(width, 36.0));
        let press = |at: Pos2| {
            let ctx = context();
            let button =
                |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
            let mut said = Vec::new();
            for events in [vec![], vec![egui::Event::PointerMoved(at)], vec![button(true)], vec![button(false)]] {
                let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1440.0, 900.0))), events, ..Default::default() };
                ctx.run_ui(input, |ui| said.push(capsule(ui, rect, &items, palette))).drop_without_applying_deltas();
            }
            said.into_iter().flatten().collect::<Vec<usize>>()
        };
        assert_eq!(press(pos2(rect.right() - CAPSULE_PAD - ACTION_HEIGHT / 2.0, rect.center().y)), [1]);
        assert_eq!(press(pos2(rect.left() + CAPSULE_PAD + LABEL_PAD[0] + 4.0, rect.center().y)), Vec::<usize>::new());
    }

    #[test]
    fn a_compact_action_is_a_round_button_and_a_divider_its_line() {
        let full = [Item::Label("2"), Item::Divider, Item::action(Icon::Trash2, "Remove")];
        let compact = [Item::Label("2"), Item::Divider, Item::Action { icon: Icon::Trash2, words: "Remove", on: false, danger: true, compact: true }];
        let (full, compact, words, label) = with_ui(|ui| {
            let medium = font(TEXT, assets::medium_family());
            (
                capsule_width(ui.painter(), &full),
                capsule_width(ui.painter(), &compact),
                width(ui.painter(), "Remove", &medium),
                width(ui.painter(), "2", &medium),
            )
        });
        let start = 2.0 * CAPSULE_PAD + LABEL_PAD[0] + label + LABEL_PAD[1] + 2.0 * CAPSULE_GAP + DIVIDER_WIDTH;
        assert!((compact - (start + ACTION_HEIGHT)).abs() < 1e-3, "{compact}");
        assert!((full - (start + ACTION_PAD[0] + ICON + ACTION_GAP + words + ACTION_PAD[1])).abs() < 1e-3, "{full}");
    }

    #[test]
    fn a_glass_control_is_baked_as_a_capsule_with_round_ends() {
        let mut wants = Wants::default();
        add_glass(&mut wants, "filter", Rect::from_min_size(pos2(280.0, 60.0), vec2(280.0, 36.0)));
        let [want] = wants.as_slice() else { panic!("{wants:?}") };
        assert_eq!((want.id, want.surface, want.radius), ("filter", Surface::Capsule, 18.0));
    }

    /// `parts` joined with the platform's separator.
    pub(crate) fn path(parts: &[&str]) -> String {
        parts.join(std::path::MAIN_SEPARATOR_STR)
    }

    /// The folders the test dialog's stand-in for the core knows.
    pub(crate) fn folders() -> Vec<String> {
        let long = "customer-portal-translations-and-the-documentation-of-them";
        [
            &["D:"][..],
            &["D:", "code"],
            &["D:", "code", "tools"],
            &["D:", "code", "work"],
            &["D:", "code", "work", "api"],
            &["D:", "code", "work", "web"],
            &["D:", "code", "work", long],
            &["D:", "docs"],
        ]
        .iter()
        .map(|parts| path(parts))
        .collect()
    }

    /// What the core would suggest for `text` among `folders`: the folders in the folder `text` ends in whose names
    /// start as its last part does, ignoring case.
    pub(crate) fn matching(folders: &[String], text: &str) -> Vec<String> {
        let cut = text.rfind(std::path::is_separator).map_or(0, |at| at + 1);
        let (parent, start) = text.split_at(cut);
        folders
            .iter()
            .filter(|folder| {
                folder.len() > parent.len()
                    && folder.is_char_boundary(parent.len())
                    && folder[..parent.len()].eq_ignore_ascii_case(parent)
                    && !folder[parent.len()..].contains(std::path::is_separator)
                    && folder[parent.len()..].to_lowercase().starts_with(&start.to_lowercase())
            })
            .cloned()
            .collect()
    }

    /// The test dialog's title.
    const FOLDER_TITLE: &str = "Clone into";
    /// The test dialog's quiet line.
    const FOLDER_LINE: &str = "Type a folder, or take one of those that match.";

    /// The id of the test dialog's folder field.
    pub(crate) fn folder_id() -> Id {
        Id::unique("test-folder-field")
    }

    fn folder_cancel_id() -> Id {
        Id::unique("test-folder-cancel")
    }

    fn folder_main_id() -> Id {
        Id::unique("test-folder-main")
    }

    /// Where the test dialog and its folder field stand in `window` with `rows` rows shown
    /// ([`folder_field_rows`]): its pane, its header, the field's place ([`folder_field_height`] of `rows` tall) and
    /// its buttons' room.
    pub(crate) fn folder_dialog_places(painter: &Painter, window: Rect, rows: usize) -> (Rect, crate::dialogs::Header, Rect, Rect) {
        use crate::theme::{BUTTON_HEIGHT, DIALOG_GAP, DIALOG_PAD, DIALOG_WIDTH};
        let header = crate::dialogs::Header::new(painter, FOLDER_TITLE, FOLDER_LINE, DIALOG_WIDTH - 2.0 * DIALOG_PAD);
        let height = 2.0 * DIALOG_PAD + header.height() + 2.0 * DIALOG_GAP + folder_field_height(rows) + BUTTON_HEIGHT;
        let pane = crate::overlay::dialog_rect(window, vec2(DIALOG_WIDTH, height));
        let inside = pane.shrink(DIALOG_PAD);
        let field =
            Rect::from_min_size(pos2(inside.left(), inside.top() + header.height() + DIALOG_GAP), vec2(inside.width(), folder_field_height(rows)));
        let buttons = Rect::from_min_max(pos2(inside.left(), inside.bottom() - BUTTON_HEIGHT), inside.max);
        (pane, header, field, buttons)
    }

    /// What the test dialog did in a frame.
    #[derive(Clone, Debug, PartialEq)]
    pub(crate) struct FolderShown {
        /// What the folder field said.
        pub(crate) did: FolderDid,
        /// Esc, Cancel or the scrim closed the dialog.
        pub(crate) closed: bool,
        /// Enter reached the dialog, or its main button was pressed.
        pub(crate) accepted: bool,
        /// Where the folder field stood.
        pub(crate) field: Rect,
    }

    /// Draws the test dialog with a folder field on the overlay over `window`, its glass among `drawn`: the shield,
    /// the scrim, the glass, the pane, the walk, the header, the field and its two buttons; then the dialog's own
    /// keys, read after the field as a dialog with a folder field reads them: Esc closes it, Enter accepts.
    pub(crate) fn show_folder_dialog(
        ctx: &Context,
        window: Rect,
        text: &mut String,
        suggestions: &[String],
        palette: theme::Palette,
        drawn: &[crate::baker::Drawn],
    ) -> FolderShown {
        crate::overlay::show(ctx, |ui| {
            let scrim = crate::overlay::shield(ui, window, Id::unique("test-folder-shield"));
            crate::overlay::scrim(ui, window, palette);
            crate::overlay::glass(ui, drawn);
            let rows = folder_field_rows(ui.ctx(), folder_id(), suggestions.len());
            let (pane, header, field, buttons) = folder_dialog_places(ui.painter(), window, rows);
            crate::overlay::pane(ui, pane, Id::unique("test-folder-pane"));
            ui.set_clip_rect(pane);
            crate::overlay::walk(ui, &[folder_id(), folder_cancel_id(), folder_main_id()]);
            header.draw(ui, Rect::from_min_size(pane.shrink(crate::theme::DIALOG_PAD).min, vec2(field.width(), header.height())), palette);
            let did = folder_field(ui, field, text, suggestions, palette, folder_id());
            let words = ["Cancel", "Clone"];
            let widths = words.map(|words| button_width(ui, words));
            let places = crate::overlay::buttons(buttons, &widths);
            let cancel = button(ui, places[0], words[0], Kind::Plain, palette, folder_cancel_id());
            let main = button(ui, places[1], words[1], Kind::Main, palette, folder_main_id());
            let escape = ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
            let enter = ui.input(|input| input.key_pressed(egui::Key::Enter));
            FolderShown { did, closed: escape || cancel || scrim, accepted: enter || main, field }
        })
    }

    /// The test dialog in a window of its own, with a stand-in for the core that suggests from [`folders`] each
    /// time the text changed.
    struct FolderTest {
        ctx: Context,
        text: String,
        suggestions: Vec<String>,
        open: bool,
        /// The overlay was opened.
        opened: bool,
        /// What the dialog did in each frame.
        shown: Vec<FolderShown>,
        /// The colours of the rectangles the last frame filled.
        fills: Vec<Color32>,
    }

    impl FolderTest {
        /// The dialog open with `typed` in its field, which has the focus.
        fn new(typed: &str) -> FolderTest {
            let mut dialog = FolderTest {
                ctx: context(),
                text: typed.to_owned(),
                suggestions: matching(&folders(), typed),
                open: true,
                opened: false,
                shown: Vec::new(),
                fills: Vec::new(),
            };
            dialog.frame(Vec::new());
            dialog.frame(Vec::new());
            dialog
        }

        /// Opens the dialog again, closed for a frame first, its field holding what it held.
        fn reopen(&mut self) {
            self.open = false;
            self.frame(Vec::new());
            (self.open, self.opened) = (true, false);
            self.frame(Vec::new());
            self.frame(Vec::new());
        }

        fn frame(&mut self, events: Vec<egui::Event>) {
            let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1440.0, 900.0))), events, ..Default::default() };
            let (text, suggestions, open, opened) = (&mut self.text, &self.suggestions, &mut self.open, &mut self.opened);
            let mut shown = None;
            let output = self.ctx.run_ui(input, |ui| {
                let window = ui.ctx().content_rect();
                if *open && !*opened {
                    crate::overlay::open(ui.ctx(), Some(folder_id()));
                    *opened = true;
                }
                if *open {
                    let said = show_folder_dialog(ui.ctx(), window, text, suggestions, theme::palette(Mode::Light), &[]);
                    *open = !said.closed;
                    shown = Some(said);
                }
            });
            self.fills = output
                .shapes
                .iter()
                .filter_map(|clipped| match &clipped.shape {
                    egui::Shape::Rect(rect) => Some(rect.fill),
                    _ => None,
                })
                .collect();
            output.drop_without_applying_deltas();
            if let Some(shown) = shown {
                if shown.did.changed {
                    self.suggestions = matching(&folders(), &self.text);
                }
                self.shown.push(shown);
            }
        }

        fn key(&mut self, key: egui::Key) {
            self.frame(vec![egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE }]);
            self.frame(vec![egui::Event::Key { key, physical_key: None, pressed: false, repeat: false, modifiers: egui::Modifiers::NONE }]);
        }

        fn typed(&mut self, key: egui::Key, text: &str) {
            self.frame(vec![
                egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE },
                egui::Event::Text(text.to_owned()),
            ]);
            self.frame(vec![egui::Event::Key { key, physical_key: None, pressed: false, repeat: false, modifiers: egui::Modifiers::NONE }]);
        }

        fn click(&mut self, at: Pos2) {
            let button =
                |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
            for events in [vec![egui::Event::PointerMoved(at)], vec![button(true)], vec![button(false)], Vec::new()] {
                self.frame(events);
            }
        }

        fn focused(&self) -> Option<Id> {
            self.ctx.memory(egui::Memory::focused)
        }

        fn rows(&self) -> FolderRows {
            folder_rows(&self.ctx, folder_id())
        }

        /// Whether any frame since `from` took a suggestion, and which.
        fn took_since(&self, from: usize) -> Vec<String> {
            self.shown[from..].iter().filter_map(|shown| shown.did.took.clone()).collect()
        }

        /// The centre of the suggestion `index` in the last frame.
        fn row(&self, index: usize) -> Pos2 {
            let field = self.shown.last().unwrap().field;
            folder_row(folder_inset(field, self.suggestions.len()), index, self.rows().scroll).center()
        }
    }

    #[test]
    fn rows_with_no_room_for_one_whole_row_take_no_key() {
        // A field whose dialog leaves its rows a sliver: Down then Enter would take a folder nobody saw. They take no
        // key, and Enter is left to the dialog; given the room for a row, the same keys take it.
        let text = path(&["D:", "code", ""]);
        let suggestions = matching(&folders(), &text);
        assert!(suggestions.len() > 1);
        let sliver = DIALOG_FIELD_HEIGHT + FOLDER_GAP + FOLDER_INSET_PAD + FOLDER_ROW / 4.0;
        for (height, takes) in [(sliver, false), (folder_field_height(suggestions.len()), true)] {
            let ctx = context();
            let rect = Rect::from_min_size(pos2(100.0, 100.0), vec2(480.0, height));
            let mut text = text.clone();
            let mut took = Vec::new();
            let mut enter_left = Vec::new();
            for key in [None, None, Some(egui::Key::ArrowDown), Some(egui::Key::Enter)] {
                let events = key.map_or_else(Vec::new, |key| {
                    vec![egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE }]
                });
                let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1440.0, 900.0))), events, ..Default::default() };
                ctx.run_ui(input, |ui| {
                    ui.memory_mut(|memory| memory.request_focus(folder_id()));
                    let did = folder_field(ui, rect, &mut text, &suggestions, theme::palette(Mode::Light), folder_id());
                    took.extend(did.took);
                    enter_left.push(ui.input(|input| input.key_pressed(egui::Key::Enter)));
                })
                .drop_without_applying_deltas();
            }
            if takes {
                assert_eq!(took, [suggestions[0].clone()], "the rows in view did not take Down and Enter");
            } else {
                assert!(took.is_empty(), "rows with no room took {took:?}");
                assert_eq!(enter_left.last(), Some(&true), "the Enter went to rows nobody saw");
            }
        }
    }

    #[test]
    fn a_folder_field_is_as_tall_as_its_field_and_up_to_six_rows() {
        assert!((folder_field_height(0) - 36.0).abs() < 1e-3);
        let rows = |count: f32| 36.0 + FOLDER_GAP + 2.0 * FOLDER_INSET_PAD + count * 32.0;
        assert!((folder_field_height(1) - rows(1.0)).abs() < 1e-3);
        assert!((folder_field_height(6) - rows(6.0)).abs() < 1e-3);
        assert!((folder_field_height(40) - rows(6.0)).abs() < 1e-3, "more than six scroll");
        let field = Rect::from_min_size(pos2(100.0, 100.0), vec2(432.0, folder_field_height(3)));
        let inset = folder_inset(field, 3);
        assert!((inset.top() - (136.0 + FOLDER_GAP)).abs() < 1e-3 && (inset.bottom() - field.bottom()).abs() < 1e-3, "{inset:?}");
        assert!((folder_row(inset, 1, 0.0).top() - (inset.top() + FOLDER_INSET_PAD + 32.0)).abs() < 1e-3);
    }

    #[test]
    fn a_taken_folder_ends_in_a_separator() {
        let sep = std::path::MAIN_SEPARATOR;
        assert_eq!(taken_text(&path(&["D:", "code"])), format!("D:{sep}code{sep}"));
        assert_eq!(taken_text(&format!("D:{sep}")), format!("D:{sep}"), "one is enough");
    }

    #[test]
    fn down_and_enter_take_a_suggestion_and_keep_the_focus() {
        let mut test = FolderTest::new(&path(&["D:", "code", ""]));
        assert_eq!(test.focused(), Some(folder_id()));
        assert_eq!(test.suggestions, [path(&["D:", "code", "tools"]), path(&["D:", "code", "work"])]);
        assert!(test.rows().shown, "the rows show while the field has the focus");
        assert_eq!(test.rows().highlight, None);
        // Down into the rows, down to the last and no further, up back out of them.
        test.key(egui::Key::ArrowDown);
        assert_eq!(test.rows().highlight, Some(0));
        test.key(egui::Key::ArrowDown);
        test.key(egui::Key::ArrowDown);
        assert_eq!(test.rows().highlight, Some(1), "down from the last stays on it");
        test.key(egui::Key::ArrowUp);
        test.key(egui::Key::ArrowUp);
        assert_eq!(test.rows().highlight, None, "up from the first is back in the field");
        assert_eq!(test.text, path(&["D:", "code", ""]), "the arrows did not touch the text");
        // Enter takes the lit one: the text is that folder and a separator, and the field keeps the focus.
        test.key(egui::Key::ArrowDown);
        let from = test.shown.len();
        test.key(egui::Key::Enter);
        assert_eq!(test.took_since(from), [path(&["D:", "code", "tools"])]);
        assert_eq!(test.text, path(&["D:", "code", "tools", ""]));
        assert!(test.open, "the Enter was the field's");
        assert!(test.shown[from..].iter().all(|shown| !shown.accepted), "the dialog never saw the Enter");
        assert_eq!(test.focused(), Some(folder_id()));
        // The cursor is at the end: what is typed next goes after the separator.
        test.typed(egui::Key::X, "x");
        assert_eq!(test.text, path(&["D:", "code", "tools", "x"]));
    }

    #[test]
    fn down_stops_at_the_last_row_and_the_rows_follow_the_lit_one() {
        let mut test = FolderTest::new("");
        test.suggestions = (0..10).map(|index| path(&["D:", &format!("folder-{index}")])).collect();
        test.frame(Vec::new());
        assert_eq!(test.rows().highlight, None, "new suggestions light none");
        for _ in 0..12 {
            test.key(egui::Key::ArrowDown);
        }
        assert_eq!(test.rows().highlight, Some(9));
        let field = test.shown.last().unwrap().field;
        let inset = folder_inset(field, 10);
        let lit = folder_row(inset, 9, test.rows().scroll);
        assert!(test.rows().scroll > 0.0 && inset.contains_rect(lit), "{lit:?} is not in {inset:?}");
        // New suggestions light none again and start at the top.
        test.suggestions.truncate(3);
        test.frame(Vec::new());
        assert_eq!((test.rows().highlight, test.rows().scroll), (None, 0.0));
    }

    #[test]
    fn a_click_takes_a_suggestion() {
        let mut test = FolderTest::new(&path(&["D:", "code", ""]));
        // The pointer resting on a row takes nothing; Down lights the first row, and the resting pointer leaves it lit.
        let from = test.shown.len();
        let work = test.row(1);
        test.frame(vec![egui::Event::PointerMoved(work)]);
        test.key(egui::Key::ArrowDown);
        for _ in 0..5 {
            test.frame(vec![egui::Event::PointerMoved(work)]);
        }
        assert_eq!(test.took_since(from), Vec::<String>::new(), "a resting pointer chose something");
        assert_eq!(test.rows().highlight, Some(0), "a resting pointer moved the highlight");
        // A click on another row than the lit one takes the row clicked.
        test.click(work);
        assert_eq!(test.took_since(from), [path(&["D:", "code", "work"])]);
        assert_eq!(test.text, path(&["D:", "code", "work", ""]));
        assert!(test.open);
        assert_eq!(test.focused(), Some(folder_id()), "the field has the focus back");
        assert!(test.rows().shown, "and shows what is in the folder taken");
        assert_eq!(test.suggestions.len(), 3);
        // Typing goes on at the end of the text.
        test.typed(egui::Key::A, "a");
        assert_eq!(test.text, path(&["D:", "code", "work", "a"]));
    }

    #[test]
    fn a_lit_row_is_the_only_one_filled_until_the_pointer_moves_over_the_rows() {
        let hover = theme::palette(Mode::Light).on_glass.gamma_multiply(HOVER_OPACITY);
        let mut test = FolderTest::new(&path(&["D:", "code", ""]));
        let work = test.row(1);
        test.frame(vec![egui::Event::PointerMoved(work)]);
        test.frame(Vec::new());
        assert!(test.fills.contains(&hover), "a row under the pointer is lit on the hover's fill");
        test.key(egui::Key::ArrowDown);
        test.frame(Vec::new());
        assert_eq!(test.rows().highlight, Some(0));
        assert!(!test.fills.contains(&hover), "the row under the pointer is filled beside the lit one");
        // The pointer moving over the rows puts the keys' light out; the hover is drawn again.
        test.frame(vec![egui::Event::PointerMoved(work + vec2(3.0, 1.0))]);
        test.frame(Vec::new());
        assert_eq!(test.rows().highlight, None);
        assert!(test.fills.contains(&hover));
    }

    #[test]
    fn a_reopened_dialog_starts_with_no_row_lit_and_its_rows_open() {
        // Closed with a row lit: opened again, no row is lit, and Enter takes nothing.
        let mut test = FolderTest::new(&path(&["D:", "code", ""]));
        test.key(egui::Key::ArrowDown);
        assert_eq!(test.rows().highlight, Some(0));
        test.reopen();
        assert_eq!(test.rows().highlight, None, "the lit row came back");
        assert!(test.rows().shown);
        let from = test.shown.len();
        test.key(egui::Key::Enter);
        assert_eq!(test.took_since(from), Vec::<String>::new());
        // Closed with its rows closed by Esc: opened again, they show.
        let mut test = FolderTest::new(&path(&["D:", "code", ""]));
        test.key(egui::Key::Escape);
        assert!(test.open && !test.rows().shown);
        test.reopen();
        assert!(test.rows().shown, "the rows Esc closed stayed closed");
    }

    #[test]
    fn the_field_takes_the_room_of_the_rows_it_shows() {
        let mut test = FolderTest::new(&path(&["D:", "code", ""]));
        let height = |test: &FolderTest| test.shown.last().unwrap().field.height();
        assert!((height(&test) - folder_field_height(2)).abs() < 1e-3, "{}", height(&test));
        assert_eq!(folder_field_rows(&test.ctx, folder_id(), 2), 2);
        // After Esc: the bare field.
        test.key(egui::Key::Escape);
        test.frame(Vec::new());
        assert_eq!(folder_field_rows(&test.ctx, folder_id(), 2), 0);
        assert!((height(&test) - folder_field_height(0)).abs() < 1e-3, "{}", height(&test));
        // Typing opens the rows again, and the room follows.
        test.typed(egui::Key::T, "t");
        test.frame(Vec::new());
        assert!(test.rows().shown);
        assert!((height(&test) - folder_field_height(1)).abs() < 1e-3, "{}", height(&test));
        // Without the focus: the bare field, and no row is drawn.
        test.key(egui::Key::Tab);
        test.frame(Vec::new());
        assert_eq!(folder_field_rows(&test.ctx, folder_id(), 1), 0);
        assert!(!test.rows().shown);
        assert!((height(&test) - folder_field_height(0)).abs() < 1e-3, "{}", height(&test));
    }

    #[test]
    fn keys_on_a_button_are_the_dialogs() {
        let mut test = FolderTest::new(&path(&["D:", "code", ""]));
        test.key(egui::Key::Tab);
        test.key(egui::Key::Tab);
        assert_eq!(test.focused(), Some(folder_main_id()));
        let from = test.shown.len();
        test.key(egui::Key::ArrowDown);
        assert_eq!(test.rows().highlight, None, "Down on a button lit a row");
        test.key(egui::Key::Enter);
        assert!(test.shown[from..].iter().any(|shown| shown.accepted), "Enter did not reach the dialog");
        assert_eq!(test.took_since(from), Vec::<String>::new());
        test.key(egui::Key::Escape);
        assert!(!test.open, "Esc did not reach the dialog");
        assert_eq!(test.text, path(&["D:", "code", ""]));
    }

    #[test]
    fn esc_closes_the_suggestions_before_the_dialog() {
        let mut test = FolderTest::new(&path(&["D:", "code", ""]));
        assert!(test.rows().shown);
        // Pressed and held: the press closes the rows, its repeats do nothing.
        let escape =
            |repeat| egui::Event::Key { key: egui::Key::Escape, physical_key: None, pressed: true, repeat, modifiers: egui::Modifiers::NONE };
        test.frame(vec![escape(false)]);
        test.frame(vec![escape(true)]);
        test.frame(vec![escape(true)]);
        assert!(test.open, "the Esc that closed the rows closed the dialog");
        assert!(!test.rows().shown);
        assert_eq!(test.focused(), Some(folder_id()), "the field keeps the focus");
        test.frame(vec![egui::Event::Key {
            key: egui::Key::Escape,
            physical_key: None,
            pressed: false,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }]);
        // They stay closed until the text changes.
        test.frame(Vec::new());
        test.key(egui::Key::ArrowDown);
        assert!(!test.rows().shown && test.rows().highlight.is_none());
        test.typed(egui::Key::W, "w");
        assert!(test.rows().shown, "typing opens them again");
        assert_eq!(test.suggestions, [path(&["D:", "code", "work"])]);
        // Esc closes them again, and then the next is the dialog's.
        test.key(egui::Key::Escape);
        assert!(test.open && !test.rows().shown);
        test.key(egui::Key::Escape);
        assert!(!test.open, "the second Esc closes the dialog");
    }

    #[test]
    fn enter_with_no_row_lit_keeps_the_focus_and_reaches_the_dialog() {
        let mut test = FolderTest::new(&path(&["D:", "code", ""]));
        assert!(test.rows().shown && test.rows().highlight.is_none());
        let from = test.shown.len();
        test.key(egui::Key::Enter);
        assert_eq!(test.took_since(from), Vec::<String>::new());
        assert!(test.shown[from..].iter().any(|shown| shown.accepted), "the dialog did not see the Enter");
        assert_eq!(test.text, path(&["D:", "code", ""]));
        // The dialog refused it, say: the person types on.
        assert_eq!(test.focused(), Some(folder_id()), "Enter took the focus from the field");
        test.typed(egui::Key::W, "w");
        assert_eq!(test.text, path(&["D:", "code", "w"]));
    }

    #[test]
    fn a_long_path_keeps_its_last_folder_in_view() {
        let font = font(TEXT, FontFamily::Proportional);
        let long = r"D:\code\customers\portal\translations\release-scripts";
        let (whole, cut, cut_width, name_only, name_width) = with_ui(|ui| {
            let cut = path_tail(long, &font, 200.0, ui);
            let name_only = path_tail(r"D:\code\customer-portal-translations-and-the-documentation-of-them", &font, 120.0, ui);
            (
                path_tail(long, &font, 600.0, ui),
                cut.clone(),
                width(ui.painter(), &cut, &font),
                name_only.clone(),
                width(ui.painter(), &name_only, &font),
            )
        });
        assert_eq!(whole, long);
        assert!(cut.starts_with(r"…\") && cut.ends_with(r"\release-scripts"), "{cut}");
        assert!(cut_width <= 200.0, "{cut} is {cut_width} wide");
        // Cut on a separator, as much kept as fits: one more folder would not.
        let more = with_ui(|ui| {
            let at = long[..long.len() - cut.len() + "…".len()].rfind('\\').unwrap();
            width(ui.painter(), &format!("…{}", &long[at..]), &font)
        });
        assert!(more > 200.0, "{cut} could keep one more folder");
        // A last folder that alone does not fit keeps its end.
        assert!(name_only.starts_with('…') && name_only.ends_with("of-them"), "{name_only}");
        assert!(name_width <= 120.0, "{name_only} is {name_width} wide");

        // In the field's rows the long one is drawn cut from the left, keeping its end.
        let dialog = FolderTest::new(&path(&["D:", "code", "work", ""]));
        assert_eq!(dialog.suggestions.len(), 3);
        let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1440.0, 900.0))), ..Default::default() };
        let mut typed = dialog.text.clone();
        let output = dialog.ctx.run_ui(input, |ui| {
            show_folder_dialog(ui.ctx(), ui.ctx().content_rect(), &mut typed, &dialog.suggestions, theme::palette(Mode::Light), &[]);
        });
        let drawn: Vec<String> = output
            .shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                egui::Shape::Text(shape) => Some(shape.galley.text().to_owned()),
                _ => None,
            })
            .collect();
        output.drop_without_applying_deltas();
        assert!(drawn.iter().any(|words| words.starts_with('…') && words.ends_with("-of-them")), "{drawn:?}");
    }

    #[test]
    fn letters_that_are_keys_only_type() {
        let mut test = FolderTest::new(&path(&["D:", ""]));
        test.key(egui::Key::ArrowDown);
        assert_eq!(test.rows().highlight, Some(0));
        let from = test.shown.len();
        let keys = [
            (egui::Key::A, "a"),
            (egui::Key::I, "i"),
            (egui::Key::D, "d"),
            (egui::Key::U, "u"),
            (egui::Key::W, "w"),
            (egui::Key::M, "m"),
            (egui::Key::L, "l"),
            (egui::Key::S, "s"),
            (egui::Key::Space, " "),
        ];
        for (key, letter) in keys {
            test.typed(key, letter);
        }
        assert_eq!(test.text, path(&["D:", "aiduwmls "]));
        assert!(test.took_since(from).is_empty(), "a key took a suggestion");
        assert!(test.open && test.shown[from..].iter().all(|shown| !shown.closed && !shown.accepted));
        assert_eq!(test.focused(), Some(folder_id()));
    }

    /// Where the pointer rests in a picture of the test dialog in `window` showing `rows` rows: on the second row.
    pub(crate) fn folder_shot_pointer(painter: &Painter, window: Rect, rows: usize) -> Pos2 {
        let (_, _, field, _) = folder_dialog_places(painter, window, rows);
        folder_row(folder_inset(field, rows), 1, 0.0).center()
    }

    /// The middle of the row of the suggestion `index` under a folder field at `field` (with the room its rows take),
    /// its rows unscrolled.
    pub(crate) fn folder_row_centre(field: Rect, index: usize) -> Pos2 {
        folder_row(folder_inset(field, index + 1), index, 0.0).center()
    }

    /// The events of frame `frame` of a picture of the test dialog: the pointer resting at `pointer` all along, and,
    /// when `lit`, Down in the third frame (the pointer has stopped by then), which lights the first row.
    pub(crate) fn folder_shot_events(frame: usize, pointer: Pos2, lit: bool) -> Vec<egui::Event> {
        let mut events = vec![egui::Event::PointerMoved(pointer)];
        if lit && frame == 2 {
            events.push(egui::Event::Key {
                key: egui::Key::ArrowDown,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            });
        }
        events
    }

    /// A picture of the test dialog over the lake in `mode`, its field holding `D:\code\work\` with its three
    /// folders under it: the first lit by Down, the pointer resting on the second (which is not filled), the third
    /// too long and cut.
    #[expect(clippy::cast_precision_loss, reason = "picture sizes of a few thousand pixels")]
    fn folder_picture(mode: Mode) -> devassist_glass::raster::Bitmap {
        use std::collections::HashMap;

        use crate::baker::{Drawn, Scene, pane_picture};
        use crate::theme::WINDOW;
        let palette = theme::palette(mode);
        let window = Rect::from_min_size(Pos2::ZERO, vec2(WINDOW[0], WINDOW[1]));
        let scene = Scene { size: WINDOW, pixels_per_point: 1.0, mode, backdrop: "lake".to_owned(), blur: true };
        let (wall, mut bitmap) = crate::picture::wallpaper_window(&scene);
        let ctx = context();
        ctx.set_theme(if mode == Mode::Dark { egui::Theme::Dark } else { egui::Theme::Light });
        let mut text = path(&["D:", "code", "work", ""]);
        let suggestions = matching(&folders(), &text);
        let (mut pane, mut pointer) = (Rect::NOTHING, Pos2::ZERO);
        let mut output = ctx.run_ui(RawInput { screen_rect: Some(window), ..Default::default() }, |ui| {
            pane = folder_dialog_places(ui.painter(), window, suggestions.len()).0;
            pointer = folder_shot_pointer(ui.painter(), window, suggestions.len());
        });
        let glass = pane_picture(&wall, &scene, &crate::overlay::want_dialog(pane)).unwrap();
        let uv = Rect::from_min_max(Pos2::ZERO, pos2(pane.width() / glass.w as f32, pane.height() / glass.h as f32));
        let drawn = [Drawn { id: crate::overlay::DIALOG, texture: egui::TextureId::User(2), rect: pane, uv }];
        let mut textures = HashMap::from([(egui::TextureId::User(2), glass.image())]);
        crate::picture::take_textures(std::mem::take(&mut output.textures_delta), &mut textures);
        let mut shapes = Vec::new();
        let mut taken = FolderDid::default();
        for frame in 0..4 {
            let events = folder_shot_events(frame, pointer, true);
            let mut output = ctx.run_ui(RawInput { screen_rect: Some(window), events, ..Default::default() }, |ui| {
                if frame == 0 {
                    crate::overlay::open(ui.ctx(), Some(folder_id()));
                }
                taken = show_folder_dialog(ui.ctx(), window, &mut text, &suggestions, palette, &drawn).did;
            });
            crate::picture::take_textures(std::mem::take(&mut output.textures_delta), &mut textures);
            shapes = std::mem::take(&mut output.shapes);
        }
        assert_eq!(taken, FolderDid::default(), "the picture took nothing");
        let rows = folder_rows(&ctx, folder_id());
        assert!(rows.shown && rows.highlight == Some(0), "{rows:?}");
        crate::picture::paint(&mut bitmap, &ctx.tessellate(shapes, 1.0), &textures);
        bitmap
    }

    #[test]
    fn the_folder_field_is_drawn_in_both_modes() {
        for (mode, name) in [(Mode::Light, "folder-field-light.png"), (Mode::Dark, "folder-field-dark.png")] {
            let bitmap = folder_picture(mode);
            let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/shots").join(name);
            crate::screenshot::write_png(&path, &bitmap.image()).unwrap();
            eprintln!("wrote {}", path.display());
        }
    }

    #[test]
    fn a_checkbox_says_its_state_and_draws_its_box_at_the_left() {
        let hit = Rect::from_min_max(pos2(100.0, 200.0), pos2(124.0, 244.0));
        assert_eq!(box_rect(hit), Rect::from_min_size(pos2(100.0, 214.0), vec2(16.0, 16.0)));
        let palette = theme::palette(Mode::Light);
        let shapes = |state: Tick| {
            let ctx = context();
            let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(400.0, 400.0))), ..Default::default() };
            let output = ctx.run_ui(input, |ui| {
                checkbox(ui, hit, "api", state, palette, "Select api");
            });
            let count = output.shapes.len();
            output.drop_without_applying_deltas();
            count
        };
        // An empty box is its outline; a ticked one its fill and its mark.
        assert_eq!(shapes(Tick::Off) + 1, shapes(Tick::On));
        assert_eq!(shapes(Tick::On), shapes(Tick::Some));
    }
}
