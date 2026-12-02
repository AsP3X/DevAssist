//! What GitHub and Updating share in Settings' detail: a setting's row (the drawing's `line`: its title and the quiet
//! line under it at the left, its control at the right, a hairline under it but the last), the sentence under a
//! control, the scroll of a detail that does not fit, and a key taken from the frame's input.

use std::sync::Arc;

use egui::text::LayoutJob;
use egui::{Color32, Event, FontFamily, Galley, Key, Painter, Rect, Stroke, Ui, Vec2, pos2, vec2};

use crate::assets;
use crate::theme::{
    HAIRLINE, LINE_OPACITY, Palette, SETTING_ABOUT_LINE_HEIGHT, SETTING_CONTROL_SHARE, SETTING_ROW_GAP, SETTING_ROW_PAD, SETTING_TEXT_GAP,
    SETTING_UNDER_GAP, TEXT, TEXT_SMALL,
};
use crate::widgets::font;

/// A setting's row, laid out: where it is, its words, and where its control and the sentence under that stand.
#[derive(Clone, Debug)]
pub struct Line {
    /// The whole row, its padding in.
    pub rect: Rect,
    /// Its title, in the medium face.
    pub title: Arc<Galley>,
    /// The quiet line under the title, wrapped to the words' room.
    pub about: Arc<Galley>,
    /// Where the title's top left is.
    pub words: Rect,
    /// Where the control stands: at the row's right, centred on its height.
    pub control: Rect,
    /// The sentence under the control (a mistake, in the danger colour), wrapped to the control's room, with its
    /// place; none when there is nothing to say.
    pub under: Option<(Arc<Galley>, Rect)>,
}

/// The room a control may take at most in a row `width` wide.
#[must_use]
pub fn control_room(width: f32) -> f32 {
    (width * SETTING_CONTROL_SHARE).max(0.0)
}

/// `words` wrapped to `width` in the 12-point face at the drawing's line height, in `colour`.
#[must_use]
pub fn small_galley(painter: &Painter, words: &str, width: f32, colour: Color32) -> Arc<Galley> {
    let mut job = LayoutJob::simple(words.to_owned(), font(TEXT_SMALL, FontFamily::Proportional), colour, width.max(1.0));
    for section in &mut job.sections {
        section.format.line_height = Some(TEXT_SMALL * SETTING_ABOUT_LINE_HEIGHT);
    }
    painter.layout_job(job)
}

/// A setting's row from `top` across `width` from `left`: `title` and `about` at its left, a control of `control`'s
/// size at its right, and `under` (a mistake) under the control, wrapped to the room a control has, in `ink`.
#[must_use]
pub fn line(
    painter: &Painter,
    (left, top, width): (f32, f32, f32),
    (title, about): (&str, &str),
    control: Vec2,
    under: Option<(&str, Color32)>,
) -> Line {
    let under = under.map(|(words, ink)| small_galley(painter, words, control_room(width), ink));
    let under_height = under.as_ref().map_or(0.0, |galley| SETTING_UNDER_GAP + galley.size().y);
    let control_width = control.x.max(under.as_ref().map_or(0.0, |galley| galley.size().x));
    let words_width = (width - control_width - SETTING_ROW_GAP).max(0.0);
    let title = painter.layout(title.to_owned(), font(TEXT, assets::medium_family()), Color32::PLACEHOLDER, words_width.max(1.0));
    let about = small_galley(painter, about, words_width, Color32::PLACEHOLDER);
    let words_height = title.size().y + SETTING_TEXT_GAP + about.size().y;
    let inner = words_height.max(control.y + under_height);
    let rect = Rect::from_min_size(pos2(left, top), vec2(width, inner + 2.0 * SETTING_ROW_PAD));
    let words = Rect::from_min_size(pos2(left, top + SETTING_ROW_PAD + (inner - words_height) / 2.0), vec2(words_width, words_height));
    let control_top = top + SETTING_ROW_PAD + (inner - control.y - under_height) / 2.0;
    let control_rect = Rect::from_min_size(pos2(rect.right() - control.x, control_top), control);
    let under = under.map(|galley| {
        let size = galley.size();
        let place = Rect::from_min_size(pos2(rect.right() - size.x, control_rect.bottom() + SETTING_UNDER_GAP), size);
        (galley, place)
    });
    Line { rect, title, about, words, control: control_rect, under }
}

impl Line {
    /// Draws the row's words, the sentence under its control, and the hairline under it unless it is the `last`.
    pub fn draw(&self, painter: &Painter, palette: Palette, last: bool) {
        painter.galley(self.words.min, self.title.clone(), palette.on_glass);
        let about_at = pos2(self.words.left(), self.words.top() + self.title.size().y + SETTING_TEXT_GAP);
        painter.galley(about_at, self.about.clone(), palette.quiet_small);
        if let Some((galley, place)) = &self.under {
            painter.galley(place.min, galley.clone(), palette.danger_small);
        }
        if !last {
            let stroke = Stroke::new(HAIRLINE, palette.on_glass.gamma_multiply(LINE_OPACITY));
            painter.hline(self.rect.x_range(), self.rect.bottom() - HAIRLINE / 2.0, stroke);
        }
    }
}

/// The scroll that keeps `rect` (placed at `scroll`) whole in `view`, as little moved as can be.
#[must_use]
pub fn scroll_to_show(rect: Rect, view: Rect, scroll: f32) -> f32 {
    if rect.top() < view.top() {
        scroll - (view.top() - rect.top())
    } else if rect.bottom() > view.bottom() {
        scroll + (rect.bottom() - view.bottom()).min(rect.top() - view.top())
    } else {
        scroll
    }
}

/// Whether the keyboard went to another control since the last frame that asked (or to none, or from none): noted
/// in egui's memory, so each frame of a detail asks once.
pub fn focus_moved(ui: &Ui) -> bool {
    let id = egui::Id::unique("settings-detail-last-focus");
    let now = ui.memory(egui::Memory::focused);
    let before = ui.data(|data| data.get_temp::<Option<egui::Id>>(id));
    ui.data_mut(|data| data.insert_temp(id, now));
    before != Some(now)
}

/// Moves `scroll` for the wheel turned over `view` (the detail's room), keeps it within `most` (what does not fit),
/// and, in the frame the keyboard goes to another control, brings `focused` (where the control with the keyboard is at
/// the scroll it had) into view. Only then: the wheel may move away from the control that keeps the keyboard.
pub fn steer(ui: &Ui, view: Rect, most: f32, scroll: &mut f32, focused: impl Fn(f32) -> Option<Rect>) {
    steer_with(ui, (view, true), most, scroll, focused);
}

/// [`steer`], the wheel heard only when `wheel` (it is not while something inside the detail scrolls by it).
pub fn steer_with(ui: &Ui, (view, wheel): (Rect, bool), most: f32, scroll: &mut f32, focused: impl Fn(f32) -> Option<Rect>) {
    if wheel && ui.rect_contains_pointer(view) {
        *scroll -= ui.input(|input| input.smooth_scroll_delta().y);
    }
    *scroll = scroll.clamp(0.0, most);
    if focus_moved(ui)
        && let Some(rect) = focused(*scroll)
    {
        *scroll = scroll_to_show(rect, view, *scroll).clamp(0.0, most);
    }
}

/// Takes the fresh presses of `key` without modifiers from this frame's input (a held key's repeats too, which do
/// nothing): says whether one was fresh.
pub fn take_key(ui: &Ui, key: Key) -> bool {
    ui.input_mut(|input| {
        let mut fresh = false;
        input.events.retain(|event| match event {
            Event::Key { key: pressed, pressed: true, repeat, modifiers, .. } if *pressed == key && modifiers.is_none() => {
                fresh |= !*repeat;
                false
            }
            _ => true,
        });
        fresh
    })
}

/// Takes Left and Right from this frame's input while one of `row` has the keyboard, and gives it to the one beside it
/// (kept at the row's ends).
pub fn arrows(ui: &Ui, row: &[egui::Id]) {
    let Some(focused) = ui.memory(egui::Memory::focused) else { return };
    let Some(mut at) = row.iter().position(|id| *id == focused) else { return };
    ui.input_mut(|input| {
        input.events.retain(|event| match event {
            Event::Key { key: Key::ArrowLeft, pressed: true, modifiers, .. } if modifiers.is_none() => {
                at = at.saturating_sub(1);
                false
            }
            Event::Key { key: Key::ArrowRight, pressed: true, modifiers, .. } if modifiers.is_none() => {
                at = (at + 1).min(row.len().saturating_sub(1));
                false
            }
            _ => true,
        });
    });
    if let Some(id) = row.get(at).filter(|id| **id != focused) {
        ui.memory_mut(|memory| memory.request_focus(*id));
    }
}
