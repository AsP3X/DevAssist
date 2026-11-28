//! What every menu and dialog shares: where it stands, the layer it is drawn on, the shield and the scrim under
//! it, its glass pane, its buttons and how the keyboard walks them.
//!
//! **[`open`] is the one way to open an overlay**, in the frame the key or press that asks for it comes, as soon
//! as that is known (before the screen is drawn when the window can tell, else right after). It gives the focus
//! to the control Enter should press, if any, and makes sure the key or the press that opened the overlay does
//! nothing in it: its Enter or Space presses no button (not in that frame, not while the key is held), a held
//! letter types nothing into its field, and the rest of its click (a double click's second click) does not land
//! on the scrim. From the moment it is called, nothing under the overlay is hovered or turned by the wheel.
//!
//! Then, every frame while it is open, the overlay is drawn after the screen, in [`show`]: a layer of its own
//! above the screen's, which egui treats as modal. On it come, in this order, the [`shield`] (one area over the
//! whole window that takes every click and wheel turn, and says whether the scrim itself was clicked), for a
//! dialog the [`scrim`], the pane's [`glass`] (baked from the wallpaper like every pane, from [`want_dialog`] or
//! [`want_menu`]), the [`pane`] that keeps a click on the pane's empty part off the scrim, then [`walk`] and the
//! controls. The screen under an open overlay ([`is_open`]) is told it has no keyboard and takes no press
//! (`repos_screen::show` takes `keys`). It closes when it is no longer shown, and what is left of the press that
//! closed it does nothing under it ([`settle`]): the repeats of a key held since, its text, the second click of a
//! double click whose first click closed it. Only the window's own top row stays above it ([`above`]): the window
//! can be moved, minimised, maximised and closed under a dialog.
//!
//! The keyboard: only the controls in an overlay take egui's focus ([`crate::widgets::button`]). [`walk`] moves it
//! among them on Tab and Shift-Tab, and nowhere else; Enter and Space press the one that has it, and nothing else.
//! With no control given to [`open`], Enter and Space do nothing until Tab or Shift-Tab has chosen one, and either
//! chooses the first control, never the last.
//!
//! How an overlay moves ([`crate::motion`]): each of its parts (a dialog, a menu, a menu's side menu) is drawn in
//! [`part`], which fades it in from nothing and grows it from [`OPEN_SCALE`] to its size about a point (its
//! [`Shown`]) over [`MOTION_OPEN`], from the first frame it is drawn in after it opened; a dialog's scrim fades in
//! with it. Only the picture moves: the part's glass is baked at its final place from its first frame (its want is
//! never changed), and every control answers at its final place from that frame on, at any point of the fade. A
//! part that is no longer drawn leaves its last picture behind, a [`Ghost`] that takes no input at all and fades out
//! over [`MOTION_CLOSE`] under whatever overlay is open ([`fade_out`]); what is under it is kept from the press that
//! closed it by [`settle`], as it always was. With motion off, nothing moves and no ghost is kept: a part is whole in
//! its first frame and gone in the frame it closes.

use std::collections::HashMap;
use std::sync::Arc;

use egui::emath::TSTransform;
use egui::epaint::ClippedShape;
use egui::layers::ShapeIdx;
use egui::mutex::Mutex;
use egui::{
    Align2, Area, AreaState, Color32, Context, Event, FocusDirection, Id, Key, LayerId, Memory, Mesh, Order, PointerButton, Pos2, Rect, Response,
    Sense, Ui, Vec2, pos2, vec2,
};

use crate::baker::{Drawn, Want};
use crate::motion::{self, Ease};
use crate::theme::{
    BUTTON_GAP, BUTTON_HEIGHT, DIALOG_MARGIN, DIALOG_RADIUS, MENU_GAP, MENU_RADIUS, MOTION_CLOSE, MOTION_OPEN, OPEN_SCALE, Palette, SUBMENU_GAP,
    Surface,
};

/// The glass pane of a dialog.
pub const DIALOG: &str = "dialog";
/// The glass pane of a menu.
pub const MENU: &str = "menu";
/// The glass pane of the side menu a menu's line opens, beside the menu: a second pane of the menu's overlay.
pub const SUBMENU: &str = "submenu";

/// What a button of a dialog is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// One of the others, on the selection's fill.
    Plain,
    /// The one Enter presses, on the accent.
    Main,
    /// One that removes or loses something, on the danger tint.
    Danger,
}

/// The glass pane of a dialog at `rect`, to add to the panes baked this frame.
#[must_use]
pub fn want_dialog(rect: Rect) -> Want {
    Want { id: DIALOG, rect, radius: DIALOG_RADIUS, surface: Surface::Dialog }
}

/// The glass pane of a menu at `rect`, to add to the panes baked this frame.
#[must_use]
pub fn want_menu(rect: Rect) -> Want {
    Want { id: MENU, rect, radius: MENU_RADIUS, surface: Surface::Menu }
}

/// The glass pane of a menu's side menu at `rect`, to add to the panes baked this frame: the one way a side menu
/// gets its glass, as [`want_menu`] gives the menu its own.
#[must_use]
pub fn want_submenu(rect: Rect) -> Want {
    Want { id: SUBMENU, rect, radius: MENU_RADIUS, surface: Surface::Menu }
}

/// Whether the baked picture named `id` is an overlay's pane, which is drawn on the overlay over its scrim
/// ([`glass`]), not under the screen.
#[must_use]
pub fn is_overlay_pane(id: &str) -> bool {
    id == DIALOG || id == MENU || id == SUBMENU
}

/// Where a dialog of `size` stands in `window`: centred in it, never closer than [`DIALOG_MARGIN`] to an edge. A
/// dialog taller or wider than the room is cut to the room.
#[must_use]
pub fn dialog_rect(window: Rect, size: Vec2) -> Rect {
    let room = window.shrink(DIALOG_MARGIN).size().max(Vec2::ZERO);
    Rect::from_center_size(window.center(), size.min(room).max(Vec2::ZERO))
}

/// Where a menu of `size` stands in `window` for the button at `anchor`: under it, [`MENU_GAP`] away, with its
/// right edge on the button's; above the button when there is no room below (and more above). It is pushed back
/// inside the window to [`DIALOG_MARGIN`] from an edge, or as near the edge as the button itself is, when that is
/// nearer: a menu keeps its right edge on a button at the window's edge. A menu larger than the room is cut to it.
#[must_use]
pub fn menu_rect(anchor: Rect, size: Vec2, window: Rect) -> Rect {
    let left = window.left() + DIALOG_MARGIN.min((anchor.left() - window.left()).max(0.0));
    let right = window.right() - DIALOG_MARGIN.min((window.right() - anchor.right()).max(0.0));
    let (top, bottom) = (window.top() + DIALOG_MARGIN, window.bottom() - DIALOG_MARGIN);
    let size = size.min(vec2(right - left, bottom - top)).max(Vec2::ZERO);
    let below = anchor.bottom() + MENU_GAP;
    let above = anchor.top() - MENU_GAP;
    let y = if below + size.y <= bottom || bottom - below >= above - top { below } else { above - size.y };
    let x = anchor.right() - size.x;
    Rect::from_min_size(pos2(x.min(right - size.x).max(left), y.min(bottom - size.y).max(top)), size)
}

/// Where a menu of `size` stands in `window` for a right click let go at `point`: its corner on the point, below it
/// and to its right; at the point's left where the window's right edge would cut it (and there is more room at the
/// left), above the point where the bottom would (and there is more room above). It is pushed back inside the window
/// to [`DIALOG_MARGIN`] from an edge, and cut to that room when larger.
#[must_use]
pub fn menu_rect_at(point: Pos2, size: Vec2, window: Rect) -> Rect {
    let room = window.shrink(DIALOG_MARGIN);
    let size = size.min(room.size()).max(Vec2::ZERO);
    // Along one axis: from the point on, or back from it when the room's end cuts it and there is more room before it.
    let along = |at: f32, length: f32, start: f32, end: f32| {
        let from = if at + length <= end || end - at >= at - start { at } else { at - length };
        from.min(end - length).max(start)
    };
    Rect::from_min_size(pos2(along(point.x, size.x, room.left(), room.right()), along(point.y, size.y, room.top(), room.bottom())), size)
}

/// Where the side menu of `size` stands in `window` for the line `line` of the menu at `menu`: at the menu's left,
/// [`SUBMENU_GAP`] away, its bottom level with the line's; at the menu's right when the left has no room. Neither
/// side leaves the window's [`DIALOG_MARGIN`]: in a window too narrow for both, it lies over the menu at the side
/// with more room. It is pushed up or down to stay inside the margin, and cut to the room when larger.
#[must_use]
pub fn submenu_rect(menu: Rect, line: Rect, size: Vec2, window: Rect) -> Rect {
    let room = window.shrink(DIALOG_MARGIN);
    let size = size.min(room.size()).max(Vec2::ZERO);
    let left = menu.left() - SUBMENU_GAP - size.x;
    let right = menu.right() + SUBMENU_GAP;
    let x = if left >= room.left() {
        left
    } else if right + size.x <= room.right() {
        right
    } else if menu.left() - room.left() >= room.right() - menu.right() {
        room.left()
    } else {
        room.right() - size.x
    };
    let y = (line.bottom() - size.y).min(room.bottom() - size.y).max(room.top());
    Rect::from_min_size(pos2(x, y), size)
}

/// The places of buttons of `widths`, in the order given, at the bottom of `room`: [`BUTTON_HEIGHT`] high,
/// [`BUTTON_GAP`] apart, the last one's right edge on `room`'s.
#[must_use]
pub fn buttons(room: Rect, widths: &[f32]) -> Vec<Rect> {
    let top = room.bottom() - BUTTON_HEIGHT;
    let mut right = room.right();
    let mut places: Vec<Rect> = widths
        .iter()
        .rev()
        .map(|width| {
            let place = Rect::from_min_max(pos2(right - width, top), pos2(right, room.bottom()));
            right = place.left() - BUTTON_GAP;
            place
        })
        .collect();
    places.reverse();
    places
}

/// The keys a button takes as a press.
const PRESS_KEYS: [Key; 2] = [Key::Enter, Key::Space];

/// What the open overlay keeps from one frame to the next.
#[derive(Clone, Debug, Default)]
struct Opening {
    /// The pass it was opened in.
    pass: u64,
    /// The last pass it was shown in.
    shown: Option<u64>,
    /// Enter and Space, when they were down as it opened: until they come up, their presses (the key's repeats)
    /// are not the overlay's.
    held: Vec<Key>,
    /// Every key that was down as it opened (the letter that asked for it, say): until all of them come up, no text
    /// is typed in it, so a held `m` does not repeat into the group dialog's field.
    typing: Vec<Key>,
    /// How many frames had a pointer button pressed on the overlay after the pass it opened in: a click whose
    /// presses (one, two for a double click, three for a triple) all came since is a person's click on the overlay,
    /// not the rest of the gesture that opened it ([`fresh_click`]).
    presses: u32,
    /// The keys that were down the last time it was shown: when it closes, the screen under it hears none of them
    /// until it comes up ([`settle`]).
    down: Vec<Key>,
}

/// Where egui keeps the [`Opening`].
fn opening_id() -> Id {
    Id::unique("overlay-opening")
}

/// The overlay's layer: one overlay is open at a time.
#[must_use]
pub fn layer() -> LayerId {
    LayerId::new(Order::Foreground, Id::unique("overlay"))
}

/// The open overlay's [`Opening`], if one was opened.
fn opening(ctx: &Context) -> Option<Opening> {
    ctx.data(|data| data.get_temp::<Opening>(opening_id()))
}

/// Opens an overlay, the one way to: gives egui's keyboard focus to `focus` (the control Enter should press; none
/// takes the focus from whatever held it), and keeps what opened it from acting in it. This frame's presses of
/// Enter and Space are taken, and while either stays down its repeats are no press; while any key that was down
/// stays down, no text is typed in it; a click on the scrim counts only once a button was pressed after this
/// frame, and never as the second click of a double click. From now on nothing under the overlay's layer is
/// hovered or turned by the wheel, also for the rest of this frame.
pub fn open(ctx: &Context, focus: Option<Id>) {
    let (held, typing) = ctx.input_mut(|input| {
        input.events.retain(|event| !matches!(event, Event::Key { key: Key::Enter | Key::Space, pressed: true, .. }));
        (PRESS_KEYS.into_iter().filter(|key| input.key_down(*key)).collect(), input.keys_down.iter().copied().collect())
    });
    let opened = Opening { pass: ctx.cumulative_pass_nr(), shown: None, held, typing, presses: 0, down: Vec::new() };
    ctx.data_mut(|data| data.insert_temp(opening_id(), opened));
    // A menu that closed while a key that closed its side menu was down leaves that key to no later overlay; what is
    // left of the gesture that closed the last overlay is this one's to keep from itself, as above.
    forget_side_closing(ctx);
    ctx.data_mut(|data| data.remove::<Closing>(closing_id()));
    seed(ctx, layer(), ctx.content_rect());
    ctx.memory_mut(|memory| match (focus, memory.focused()) {
        (Some(id), _) => memory.request_focus(id),
        (None, Some(other)) => memory.surrender_focus(other),
        (None, None) => {}
    });
}

/// Whether an overlay is open: opened this frame, or shown in the last one. The screen under it then has no
/// keyboard and takes no press.
#[must_use]
pub fn is_open(ctx: &Context) -> bool {
    let now = ctx.cumulative_pass_nr();
    opening(ctx).is_some_and(|opening| opening.pass == now || opening.shown.is_some_and(|shown| shown + 1 >= now))
}

/// Runs `contents` on the overlay's own layer, over the whole window and above the screen, and gives back what it
/// returned. Called every frame the overlay is open, after the screen; an overlay not shown in a frame is closed.
/// One shown without [`open`] is opened here, with no control given the focus. The layer is modal: nothing under
/// it gets the pointer (no hover, no click, no wheel) or the keyboard's focus. What its [`part`]s painted is then
/// faded and scaled as each part's [`Shown`] says; what is painted outside a part stands as it is.
pub fn show<R>(ctx: &Context, contents: impl FnOnce(&mut Ui) -> R) -> R {
    let shown = show_layer(ctx, contents);
    finish(ctx);
    shown
}

/// [`show`] without the parts' fade.
fn show_layer<R>(ctx: &Context, contents: impl FnOnce(&mut Ui) -> R) -> R {
    if !is_open(ctx) {
        open(ctx, None);
    }
    let now = ctx.cumulative_pass_nr();
    let mut opened = opening(ctx).unwrap_or_default();
    ctx.input_mut(|input| {
        // A held Enter or Space repeats; its presses up to its release are the key that opened the overlay.
        let mut held = std::mem::take(&mut opened.held);
        input.events.retain(|event| match event {
            Event::Key { key, pressed, .. } if held.contains(key) => {
                if !*pressed {
                    held.retain(|known| known != key);
                }
                !*pressed
            }
            _ => true,
        });
        held.retain(|key| input.key_down(*key));
        opened.held = held;
        // The text of a key held since the overlay opened (its repeats) is not the overlay's.
        opened.typing.retain(|key| input.key_down(*key));
        if !opened.typing.is_empty() {
            input.events.retain(|event| !matches!(event, Event::Text(_)));
        }
        if now > opened.pass && input.pointer.any_pressed() {
            opened.presses = opened.presses.saturating_add(1);
        }
        opened.down = input.keys_down.iter().copied().collect();
    });
    opened.shown = Some(now);
    ctx.data_mut(|data| data.insert_temp(opening_id(), opened));
    area(ctx, layer(), ctx.content_rect(), |ui| {
        let layer = ui.layer_id();
        ui.ctx().memory_mut(|memory| memory.set_modal_layer(layer));
        contents(ui)
    })
}

/// Runs `contents` on a small layer `id` at `rect`, above an open overlay: for the window's own top row, which
/// moves, minimises, maximises and closes the window under a dialog as everywhere else.
pub fn above<R>(ctx: &Context, id: Id, rect: Rect, contents: impl FnOnce(&mut Ui) -> R) -> R {
    area(ctx, LayerId::new(Order::Tooltip, id), rect, contents)
}

/// Tells egui the area of `layer` is at `rect`, whole and touchable. A new area is otherwise laid out unseen and
/// untouchable in its first frame, to learn its size, and loses the focus given to what is in it.
fn seed(ctx: &Context, layer: LayerId, rect: Rect) {
    let state = AreaState {
        pivot_pos: Some(rect.min),
        pivot: Align2::LEFT_TOP,
        size: Some(rect.size()),
        interactable: true,
        ..AreaState::load(ctx, layer.id).unwrap_or_default()
    };
    ctx.memory_mut(|memory| memory.areas_mut().set_state(layer, state));
}

/// Runs `contents` on the area of `layer` at `rect`, there from its first frame ([`seed`]), clipped to `rect`.
fn area<R>(ctx: &Context, layer: LayerId, rect: Rect, contents: impl FnOnce(&mut Ui) -> R) -> R {
    seed(ctx, layer, rect);
    Area::new(layer.id)
        .order(layer.order)
        .fixed_pos(rect.min)
        .default_size(rect.size())
        .constrain(false)
        .fade_in(false)
        .show(ctx, |ui| {
            ui.set_clip_rect(rect);
            ui.expand_to_include_rect(rect);
            contents(ui)
        })
        .inner
}

/// How a part of the overlay is drawn in a frame: how opaque (0 to 1), how large against its size (from
/// [`OPEN_SCALE`] to 1), and the point it is scaled about, which stays where it is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shown {
    /// How opaque it is drawn: 0 for not at all, 1 for whole.
    pub opacity: f32,
    /// How large it is drawn against its size: 1 once it has opened.
    pub scale: f32,
    /// The point it is scaled about.
    pub anchor: Pos2,
}

impl Shown {
    /// A part `open` of its way in (0 to 1), about `anchor`: as opaque as it is open, and grown from [`OPEN_SCALE`] in
    /// the same share; exactly whole at 1.
    #[must_use]
    pub fn at(open: f32, anchor: Pos2) -> Shown {
        let open = open.clamp(0.0, 1.0);
        Shown { opacity: open, scale: 1.0 - (1.0 - OPEN_SCALE) * (1.0 - open), anchor }
    }

    /// Whether it is drawn as it was painted, whole and at its size: then nothing of it is changed.
    #[must_use]
    pub fn whole(self) -> bool {
        self.opacity >= 1.0 && self.scale >= 1.0
    }

    /// The transform that scales a picture about the anchor.
    fn transform(self) -> TSTransform {
        TSTransform::new(self.anchor.to_vec2() * (1.0 - self.scale), self.scale)
    }
}

/// A part of the overlay, drawn in [`part`]: what names it, the point it grows from, and a dialog's scrim.
#[derive(Clone, Copy, Debug)]
pub struct Part {
    /// What names it: the same in every frame it is shown, another for another dialog. A part has one ghost at most.
    pub id: Id,
    /// The point it grows from as it opens: the corner of a menu nearest what it opened from ([`menu_origin`]), the
    /// edge of a side menu facing its menu ([`side_origin`]), a dialog's centre.
    pub anchor: Pos2,
    /// The colour of the scrim laid over the window under it, for a dialog; a menu has none.
    pub scrim: Option<Color32>,
    /// Whether it is a menu's side menu, which fades in from the frame it opened in ([`open_submenu`]); any other part
    /// fades in from the frame the overlay opened in ([`open`]).
    pub side: bool,
}

/// A part's last picture, left behind as it is no longer shown: the shapes it painted in its last frame (its glass
/// among them, its fade as it stood) and its scrim, painted fading out over [`MOTION_CLOSE`] and then dropped
/// ([`fade_out`]). It takes no input: it is paint only.
#[derive(Clone)]
pub struct Ghost {
    /// The part's name.
    id: Id,
    /// The pass it was left behind in.
    since: u64,
    /// The shapes it painted in its last frame.
    shapes: Vec<ClippedShape>,
    /// Its scrim, a dialog's.
    scrim: Option<Scrim>,
}

/// A dialog's scrim: where, in what colour before its fade, and how opaque it was painted.
#[derive(Clone, Copy, Debug)]
struct Scrim {
    rect: Rect,
    colour: Color32,
    opacity: f32,
}

/// A part drawn in a pass: the shapes of the overlay's layer it painted, and how it is shown.
struct Region {
    id: Id,
    shapes: std::ops::Range<usize>,
    shown: Shown,
    scrim: Option<Scrim>,
}

/// The last picture of a part still shown, kept with motion on for its ghost.
struct Picture {
    /// The pass it was painted in.
    pass: u64,
    shapes: Vec<ClippedShape>,
    scrim: Option<Scrim>,
}

/// What the overlay's parts painted, how they were shown, and their ghosts.
#[derive(Default)]
struct Fades {
    /// The parts drawn in the pass `pass`, in the order they ended.
    regions: Vec<Region>,
    /// The pass of `regions`.
    pass: u64,
    /// How each part was shown, and in which pass.
    shown: HashMap<Id, (u64, Shown)>,
    /// The last picture of each part shown, with motion on.
    pictures: HashMap<Id, Picture>,
    /// The parts no longer shown, fading out: one per part at most.
    ghosts: Vec<Ghost>,
    /// The pass the scrim was last painted in, and how opaque.
    scrim: Option<(u64, f32)>,
}

/// The store as kept in the context's data, changed under its own lock.
type SharedFades = Arc<Mutex<Fades>>;

/// The context's [`Fades`], put there by the first call.
fn fades(ctx: &Context) -> SharedFades {
    let id = Id::unique("overlay-fades");
    match ctx.data(|data| data.get_temp::<SharedFades>(id)) {
        Some(fades) => fades,
        None => ctx.data_mut(|data| data.get_temp_mut_or_default::<SharedFades>(id).clone()),
    }
}

/// The layer the ghosts are painted on: above the screen and under the overlay's own layer, with no area, so nothing
/// on it is ever hovered or clicked.
#[must_use]
pub fn ghost_layer() -> LayerId {
    LayerId::new(Order::Middle, Id::unique("overlay-ghost"))
}

/// How many shapes `layer` has had painted in this frame.
fn shapes_on(ctx: &Context, layer: LayerId) -> usize {
    ctx.graphics(|layers| layers.get(layer).map_or(0, |list| list.next_idx().0))
}

/// `shape` drawn `opacity` as opaque, as egui's painter fades what it paints.
pub(crate) fn faded(shape: &mut egui::Shape, opacity: f32) {
    if opacity < 1.0 {
        egui::epaint::shape_transform::adjust_colors(shape, move |colour| {
            if *colour != Color32::PLACEHOLDER {
                *colour = colour.gamma_multiply(opacity);
            }
        });
    }
}

/// Draws `contents`, the part `part` of the overlay in `ui` (from [`show`]), and gives back what it returned: a dialog
/// (its scrim first), a menu, a menu's side menu. With motion on it fades in and grows about its anchor over
/// [`MOTION_OPEN`] from the frame it opened in ([`Shown`]); its places, and so its glass's want and where its controls
/// answer, are its final ones throughout, and it answers from its first frame. A part drawn again while its ghost
/// fades drops the ghost at once, and opens from nothing. A dialog's scrim is as opaque as the dialog, but never less
/// than the scrim was in the frame before: a dialog that comes as another goes takes the scrim over as it stood, so
/// it never thins between the two. Each part is drawn once a frame at most; a side menu is drawn inside its menu.
pub fn part<R>(ui: &mut Ui, part: Part, contents: impl FnOnce(&mut Ui) -> R) -> R {
    let ctx = ui.ctx().clone();
    let now = ctx.cumulative_pass_nr();
    let since = if part.side {
        ctx.data(|data| data.get_temp::<SideOpening>(side_opening_id())).map(|opened| opened.pass)
    } else {
        opening(&ctx).map(|opened| opened.pass)
    };
    let open = motion::flag_from(&ctx, part.id.with(("open", since.unwrap_or(now))), true, false, MOTION_OPEN, Ease::Out);
    let shown = Shown::at(open, part.anchor);
    let store = fades(&ctx);
    let floor = {
        let mut fades = store.lock();
        fades.ghosts.retain(|ghost| ghost.id != part.id);
        fades.shown.insert(part.id, (now, shown));
        // A dialog that comes as another goes (or as its ghost fades) takes the scrim over as it stood.
        fades.scrim.filter(|(pass, _)| *pass + 1 == now).map_or(0.0, |(_, opacity)| opacity)
    };
    let scrim = part.scrim.map(|colour| {
        let rect = ctx.content_rect();
        let opacity = shown.opacity.max(floor);
        let mut painter = ui.painter().clone();
        painter.set_opacity(opacity);
        painter.rect_filled(rect, 0.0, colour);
        store.lock().scrim = Some((now, opacity));
        Scrim { rect, colour, opacity }
    });
    let layer = ui.layer_id();
    let start = shapes_on(&ctx, layer);
    let inner = contents(ui);
    let end = shapes_on(&ctx, layer);
    let mut fades = store.lock();
    if fades.pass != now {
        fades.regions.clear();
        fades.pass = now;
    }
    fades.regions.push(Region { id: part.id, shapes: start..end, shown, scrim });
    inner
}

/// After the overlay's layer is drawn: fades and scales what each part painted as its [`Shown`] says (a part inside
/// another as its own, the rest of the outer one as the outer's), and with motion on keeps each part's picture for its
/// ghost. A part drawn whole is not touched: its shapes are exactly as painted.
fn finish(ctx: &Context) {
    let now = ctx.cumulative_pass_nr();
    let keep = motion::on(ctx);
    let store = fades(ctx);
    let mut fades = store.lock();
    if fades.pass != now {
        return;
    }
    let regions = std::mem::take(&mut fades.regions);
    if !keep && regions.iter().all(|region| region.shown.whole()) {
        return;
    }
    let pictures: Vec<(Id, Picture)> = ctx.graphics_mut(|layers| {
        let list = layers.entry(layer());
        let mut done = vec![false; list.next_idx().0];
        regions
            .iter()
            .map(|region| {
                let mut shapes = Vec::new();
                for index in region.shapes.clone() {
                    match done.get_mut(index) {
                        Some(seen) if !*seen => *seen = true,
                        _ => continue,
                    }
                    list.mutate_shape(ShapeIdx(index), |clipped| {
                        if !region.shown.whole() {
                            clipped.transform(region.shown.transform());
                            faded(&mut clipped.shape, region.shown.opacity);
                        }
                        if keep {
                            shapes.push(clipped.clone());
                        }
                    });
                }
                (region.id, Picture { pass: now, shapes, scrim: region.scrim })
            })
            .collect()
    });
    if keep {
        fades.pictures.extend(pictures);
    }
}

/// Once a frame, after the overlay was drawn or not (`dialogs::after`): a part shown in the last frame but not in this
/// one leaves its last picture behind as a [`Ghost`] (in place of an older ghost of it), and every ghost is painted on
/// the [`ghost_layer`], fading out over [`MOTION_CLOSE`]; under them the scrim of a dialog that went, fading out with
/// it from how it was painted last, while no dialog shows its own (a dialog that comes takes the scrim over as it
/// stood, see [`part`], so it never thins between two). A ghost that has faded out is dropped and asks for no frame
/// more. With motion off there are no ghosts.
pub fn fade_out(ctx: &Context) {
    let now = ctx.cumulative_pass_nr();
    let moving = motion::on(ctx);
    let store = fades(ctx);
    let mut fades = store.lock();
    fades.shown.retain(|_, (pass, _)| *pass + 1 >= now);
    let gone: Vec<Id> = fades.pictures.iter().filter(|(_, picture)| picture.pass != now).map(|(id, _)| *id).collect();
    for id in gone {
        if let Some(picture) = fades.pictures.remove(&id)
            && moving
            && picture.pass + 1 == now
        {
            fades.ghosts.retain(|ghost| ghost.id != id);
            fades.ghosts.push(Ghost { id, since: now, shapes: picture.shapes, scrim: picture.scrim });
        }
    }
    if !moving {
        fades.ghosts.clear();
    }
    if fades.ghosts.is_empty() {
        return;
    }
    let live_scrim = fades.scrim.is_some_and(|(pass, _)| pass == now);
    // The baker drops its pictures with a new theme or backdrop: a ghost's glass whose texture went is not painted.
    let textures = ctx.tex_manager();
    let (mut paint, mut left, mut scrim) = (Vec::new(), Vec::new(), None::<(Scrim, f32)>);
    for ghost in &fades.ghosts {
        let opacity = motion::flag_from(ctx, ghost.id.with(("ghost", ghost.since)), false, true, MOTION_CLOSE, Ease::Out);
        if opacity <= 0.0 {
            continue;
        }
        left.push(ghost.id);
        // Of the scrims that go, the most opaque, fading with its ghost from how it was painted last.
        if let Some(gone) = ghost.scrim.filter(|_| !live_scrim)
            && scrim.is_none_or(|(_, most)| gone.opacity * opacity > most)
        {
            scrim = Some((gone, gone.opacity * opacity));
        }
        paint.extend(ghost.shapes.iter().filter(|clipped| !gone_picture(&textures, &clipped.shape)).cloned().map(|mut clipped| {
            faded(&mut clipped.shape, opacity);
            clipped
        }));
    }
    fades.ghosts.retain(|ghost| left.contains(&ghost.id));
    if let Some((gone, opacity)) = scrim {
        paint.insert(0, ClippedShape::new(gone.rect, egui::Shape::rect_filled(gone.rect, 0.0, gone.colour.gamma_multiply(opacity))));
        fades.scrim = Some((now, opacity));
    }
    drop(fades);
    ctx.graphics_mut(|layers| {
        let list = layers.entry(ghost_layer());
        for clipped in paint {
            list.add(clipped.clip_rect, clipped.shape);
        }
    });
}

/// Whether `shape` is a picture (a pane's glass) whose texture egui no longer has: one the baker dropped since the
/// ghost that kept it was painted live.
fn gone_picture(textures: &Arc<egui::epaint::mutex::RwLock<egui::epaint::textures::TextureManager>>, shape: &egui::Shape) -> bool {
    match shape {
        egui::Shape::Mesh(mesh) => matches!(mesh.texture_id, egui::TextureId::Managed(_)) && textures.read().meta(mesh.texture_id).is_none(),
        _ => false,
    }
}

/// How the part `id` was shown in this frame or the last, while it is shown.
#[must_use]
pub fn shown(ctx: &Context, id: Id) -> Option<Shown> {
    let now = ctx.cumulative_pass_nr();
    fades(ctx).lock().shown.get(&id).filter(|(pass, _)| pass + 1 >= now).map(|(_, shown)| *shown)
}

/// The parts whose ghosts fade out now, in the order they were left behind, each with the pass it was left in.
#[cfg(test)]
pub(crate) fn ghosts(ctx: &Context) -> Vec<(Id, u64)> {
    fades(ctx).lock().ghosts.iter().map(|ghost| (ghost.id, ghost.since)).collect()
}

/// The corner of a menu at `menu` nearest the point `from` it opened from (the centre of the row's button): the
/// point it grows from as it opens.
#[must_use]
pub fn menu_origin(menu: Rect, from: Pos2) -> Pos2 {
    let x = if (from.x - menu.left()).abs() <= (from.x - menu.right()).abs() { menu.left() } else { menu.right() };
    let y = if (from.y - menu.top()).abs() <= (from.y - menu.bottom()).abs() { menu.top() } else { menu.bottom() };
    pos2(x, y)
}

/// The point a side menu at `side` grows from as it opens beside its menu at `menu`, from the menu's line at `line`:
/// on its edge facing the menu, level with the line, or the nearest point of that edge.
#[must_use]
pub fn side_origin(menu: Rect, side: Rect, line: Rect) -> Pos2 {
    let x = if side.center().x <= menu.center().x { side.right() } else { side.left() };
    pos2(x, line.center().y.max(side.top()).min(side.bottom()))
}

/// Whether the pointer at `now`, having left a menu's line at `left_at` while that line's side menu is open at
/// `side`, is on its way to the side menu: inside the triangle (its edges included) whose corners are `left_at` and
/// the two corners of the side menu's edge facing the point it left from (the side menu's right edge when it stands
/// at the left of that point, its left edge when it stands at the right). A side menu that lies over the point's
/// column (a window too narrow for it beside its menu) has no edge facing it: no point is on its way there.
#[must_use]
pub fn aiming(left_at: Pos2, now: Pos2, side: Rect) -> bool {
    let x = if left_at.x >= side.right() {
        side.right()
    } else if left_at.x <= side.left() {
        side.left()
    } else {
        return false;
    };
    let corners = [left_at, pos2(x, side.top()), pos2(x, side.bottom())];
    // Which side of each edge, in turn, the point lies on: inside (or on an edge) when never on both.
    let turns = (0..3).map(|edge| {
        let (from, to) = (corners[edge], corners[(edge + 1) % 3]);
        (to - from).x * (now - from).y - (to - from).y * (now - from).x
    });
    let (mut left, mut right) = (false, false);
    for turn in turns {
        left |= turn > 0.0;
        right |= turn < 0.0;
    }
    !(left && right)
}

/// The name of a menu's side menu as a [`Part`].
#[must_use]
pub fn submenu_part() -> Id {
    Id::unique("overlay-part-submenu")
}

/// The shield of the overlay in `ui` (from [`show`]): one area over the whole `window` that takes every click and
/// wheel turn, so nothing under it gets them. Says whether the scrim itself was clicked: not what lies over it on
/// the overlay ([`pane`], the controls), not the rest of the click that opened the overlay, not the second click
/// of a double click. Added before anything else on the overlay.
pub fn shield(ui: &mut Ui, window: Rect, id: Id) -> bool {
    shield_clicks(ui, window, id).0
}

/// The [`shield`], which also says where a right click on it was let go ([`fresh_right_click`]): whether the scrim
/// itself was clicked, and the point of a right click on it. Only a menu acts on that right click; a dialog's scrim
/// takes it and does nothing.
pub fn shield_clicks(ui: &mut Ui, window: Rect, id: Id) -> (bool, Option<Pos2>) {
    let response = ui.interact(window, id, Sense::CLICK);
    (fresh_click(ui, &response), fresh_right_click(ui, &response))
}

/// Where `response`, of a control on the open overlay, was right-clicked by a person in this frame: the point the
/// secondary button was let go at, when its press came after the overlay opened. `None` for any other click: a right
/// click is never a press of a control ([`fresh_click`] takes none).
#[must_use]
pub fn fresh_right_click(ui: &Ui, response: &Response) -> Option<Pos2> {
    let fresh = response.secondary_clicked() && opening(ui.ctx()).is_some_and(|opening| opening.presses >= 1);
    fresh.then(|| response.interact_pointer_pos().or_else(|| ui.input(|input| input.pointer.interact_pos()))).flatten()
}

/// Whether `response`, of a control on the open overlay, was pressed by a person in this frame: by the keyboard
/// (Enter or Space on the control with the focus; the key that opened the overlay is already kept from it, see
/// [`open`]), or by a click whose every press came after the overlay opened. A press that is part of the gesture
/// that opened the overlay never acts inside it: not the rest of the click that opened it, not the second click of
/// a double click (nor the second and third of a triple click) whose first click opened it, also when the overlay
/// it opened has since handed over to another (a menu's line that opens a dialog). A double click made wholly on
/// the overlay is a click as egui says it is. Every control on an overlay is asked through this, never through
/// `clicked` alone: the scrim ([`shield`]), the dialogs' buttons ([`crate::widgets::button`]), the rows of their
/// lists and the menu's lines.
#[must_use]
pub fn fresh_click(ui: &Ui, response: &Response) -> bool {
    if !response.clicked() {
        return false;
    }
    if !response.clicked_by(PointerButton::Primary) {
        // Enter or Space on the control with the focus.
        return true;
    }
    opening(ui.ctx()).is_some_and(|opening| opening.presses >= clicks(response))
}

/// How many presses the click on `response` is made of: three for a triple click, two for a double click, else one.
fn clicks(response: &Response) -> u32 {
    if response.triple_clicked() {
        3
    } else if response.double_clicked() {
        2
    } else {
        1
    }
}

/// What a menu's open side menu keeps from one frame to the next: as [`Opening`] for the overlay, for the side menu
/// that opens on the menu's overlay without opening another.
#[derive(Clone, Debug, Default)]
struct SideOpening {
    /// The pass it was opened in.
    pass: u64,
    /// The last pass it was shown in.
    shown: Option<u64>,
    /// Every key that was down as it opened (the Enter, the Right or the letter that asked for it): until each comes
    /// up, its presses (its repeats) are not the side menu's, and while any is down, no text is.
    held: Vec<Key>,
    /// How many frames had a pointer button pressed after the pass it opened in ([`fresh_submenu_click`]).
    presses: u32,
}

/// Where egui keeps the [`SideOpening`].
fn side_opening_id() -> Id {
    Id::unique("overlay-side-opening")
}

/// Opens a menu's side menu on the open overlay, the one way the window opens one: from now on the keys that are
/// down (the one that asked for it) and the rest of the click that asked for it do nothing in it
/// ([`submenu_events`], [`fresh_submenu_click`]). Its glass comes with the next bake ([`want_submenu`]).
pub fn open_submenu(ctx: &Context) {
    let held = ctx.input(|input| input.keys_down.iter().copied().collect());
    let opened = SideOpening { pass: ctx.cumulative_pass_nr(), shown: None, held, presses: 0 };
    ctx.data_mut(|data| data.insert_temp(side_opening_id(), opened));
    // The keys that closed it before are the menu's no more: it may close again without them (the pointer on another
    // line), and a key let go while it was open is no longer down.
    forget_side_closing(ctx);
}

/// This frame's events for the open side menu: without the presses of a key held since it opened (its repeats), and
/// without text while such a key is down. Called once every frame the side menu is open, before its lines are asked
/// for clicks; one the core opened without [`open_submenu`] is opened here, with the keys down now held.
#[must_use]
pub fn submenu_events(ctx: &Context) -> Vec<Event> {
    let now = ctx.cumulative_pass_nr();
    let kept = ctx
        .data(|data| data.get_temp::<SideOpening>(side_opening_id()))
        .filter(|opened| opened.pass + 1 >= now || opened.shown.is_some_and(|shown| shown + 1 >= now));
    let mut opened = kept.unwrap_or_else(|| SideOpening {
        pass: now,
        shown: None,
        held: ctx.input(|input| input.keys_down.iter().copied().collect()),
        presses: 0,
    });
    let events = ctx.input(|input| {
        let held = opened.held.clone();
        opened.held.retain(|key| input.key_down(*key));
        if now > opened.pass && input.pointer.any_pressed() {
            opened.presses = opened.presses.saturating_add(1);
        }
        let typing = !opened.held.is_empty();
        input
            .events
            .iter()
            .filter(|event| match event {
                Event::Key { key, pressed: true, .. } => !held.contains(key),
                Event::Text(_) => !typing,
                _ => true,
            })
            .cloned()
            .collect()
    });
    opened.shown = Some(now);
    ctx.data_mut(|data| data.insert_temp(side_opening_id(), opened));
    events
}

/// What is left of the gesture that closed something on the overlay, for what is under it: the keys that were down
/// as it closed (the Esc, `q` or Left that closed a menu's side menu; the Space, Enter or letter that closed the whole
/// overlay), and the presses of the pointer made since. Until such a key comes up, its presses (its repeats) are not
/// for what is under it, and while any is down, no text is; a click counts only when all its presses came since, so
/// the second click of a double click whose first click closed it does nothing under it. Kept for a menu whose side
/// menu closed ([`close_submenu`], [`menu_events`]) and for the screen under an overlay that closed ([`settle`]).
#[derive(Clone, Debug, Default)]
struct Closing {
    /// The keys down as it closed that are still down.
    held: Vec<Key>,
    /// How many frames had a pointer button pressed since it closed.
    presses: u32,
    /// The pass it last took the input in ([`Closing::take_in`]).
    seen: u64,
    /// Whether that pass had a click made of presses that did not all come since it closed.
    stale: bool,
}

impl Closing {
    /// A closing now in `ctx`: the keys among `down` that are still down, or every key that is down without `down`.
    fn now(ctx: &Context, down: Option<Vec<Key>>) -> Closing {
        let held = ctx.input(|input| match down {
            Some(down) => down.into_iter().filter(|key| input.key_down(*key)).collect(),
            None => input.keys_down.iter().copied().collect(),
        });
        Closing { held, ..Closing::default() }
    }

    /// Takes in the `input` of pass `now` once (a second call in the same pass changes nothing): forgets the keys that
    /// came up, counts a press, and notes whether a click in it is stale. Gives what to keep of the frame's events:
    /// none of the presses of a key held since it closed, no text while one is down.
    fn take_in(&mut self, input: &egui::InputState, now: u64) -> impl Fn(&Event) -> bool + use<> {
        let held = self.held.clone();
        if self.seen != now {
            self.seen = now;
            self.held.retain(|key| input.key_down(*key));
            if input.pointer.any_pressed() {
                self.presses = self.presses.saturating_add(1);
            }
            let clicks = if input.pointer.button_triple_clicked(PointerButton::Primary) {
                3
            } else if input.pointer.button_double_clicked(PointerButton::Primary) {
                2
            } else {
                1
            };
            self.stale = input.pointer.any_click() && clicks > self.presses;
        }
        let typing = !self.held.is_empty();
        move |event: &Event| match event {
            Event::Key { key, pressed: true, .. } => !held.contains(key),
            Event::Text(_) => !typing,
            _ => true,
        }
    }
}

/// Where egui keeps the [`Closing`] of a menu's side menu.
fn side_closing_id() -> Id {
    Id::unique("overlay-side-closing")
}

/// Where egui keeps the [`Closing`] of the overlay, for the screen under it.
fn closing_id() -> Id {
    Id::unique("overlay-closing")
}

/// Closes a menu's side menu on the open overlay, as the window closes one: from now on the keys that are down (the
/// one that closed it) do nothing in the menu while they stay down ([`menu_events`]).
pub fn close_submenu(ctx: &Context) {
    let closing = Closing::now(ctx, None);
    ctx.data_mut(|data| data.insert_temp(side_closing_id(), closing));
}

/// Forgets the keys that were down as a menu's side menu closed ([`close_submenu`]): when the side menu opens again,
/// and when an overlay opens ([`open`]), so a fresh press of such a key in a later menu is that menu's.
fn forget_side_closing(ctx: &Context) {
    ctx.data_mut(|data| data.remove::<Closing>(side_closing_id()));
}

/// This frame's events for an open menu whose side menu is closed: without the presses of a key held since the side
/// menu closed (its repeats), and without text while such a key is down. Called once every such frame.
#[must_use]
pub fn menu_events(ctx: &Context) -> Vec<Event> {
    let now = ctx.cumulative_pass_nr();
    let mut closing = ctx.data(|data| data.get_temp::<Closing>(side_closing_id())).unwrap_or_default();
    let events = ctx.input(|input| {
        let keep = closing.take_in(input, now);
        input.events.iter().filter(|event| keep(event)).cloned().collect()
    });
    ctx.data_mut(|data| data.insert_temp(side_closing_id(), closing));
    events
}

/// Keeps what is left of the gesture that closed the overlay from the screen under it. Called once at the start of
/// every frame, before the shell or the screen read the input ([`crate::dialogs::before`]). In the first frame the
/// overlay is no longer open ([`is_open`]) it notes the keys that were down the last time it was shown; from then
/// on, until each comes up, the frame's presses of such a key (its repeats) are taken from the input, and while one
/// is down its text too; a click made of presses that did not all come after the close is stale ([`stale_click`]).
/// So a press that closes an overlay never acts in what is under it, whatever closed it: a key, a button, the scrim,
/// the core.
pub fn settle(ctx: &Context) {
    let now = ctx.cumulative_pass_nr();
    if let Some(opening) = opening(ctx)
        && !is_open(ctx)
    {
        let closing = Closing::now(ctx, Some(opening.down));
        ctx.data_mut(|data| {
            data.remove::<Opening>(opening_id());
            data.insert_temp(closing_id(), closing);
        });
    }
    let Some(mut closing) = ctx.data(|data| data.get_temp::<Closing>(closing_id())) else { return };
    ctx.input_mut(|input| {
        let keep = closing.take_in(input, now);
        input.events.retain(|event| keep(event));
    });
    ctx.data_mut(|data| data.insert_temp(closing_id(), closing));
}

/// Whether this frame's click is the rest of the gesture that closed the overlay ([`settle`]): the second click of a
/// double click whose first click closed it (on Cancel, on the scrim), or the third of a triple click. The screen and
/// the shell under it then act on no press in this frame.
#[must_use]
pub fn stale_click(ctx: &Context) -> bool {
    let now = ctx.cumulative_pass_nr();
    ctx.data(|data| data.get_temp::<Closing>(closing_id())).is_some_and(|closing| closing.seen == now && closing.stale)
}

/// Whether `response`, of a line of a menu whose side menu is open, was clicked by a person: as [`fresh_click`], and
/// with every press of the click made after the side menu opened, so the second click of a double click whose first
/// click opened it does nothing in it, nor on the menu's line that opened it.
#[must_use]
pub fn fresh_submenu_click(ui: &Ui, response: &Response) -> bool {
    if !fresh_click(ui, response) {
        return false;
    }
    !response.clicked_by(PointerButton::Primary)
        || ui.ctx().data(|data| data.get_temp::<SideOpening>(side_opening_id())).is_some_and(|opened| opened.presses >= clicks(response))
}

/// Lays the scrim over `window`, whole, under a dialog drawn without [`part`] (a dialog's [`Part`] lays its own,
/// fading with it). A menu has none.
pub fn scrim(ui: &Ui, window: Rect, palette: Palette) {
    ui.painter().rect_filled(window, 0.0, palette.scrim);
}

/// Paints the overlays' panes among `drawn` (the baker's pictures of this frame) on the overlay in `ui`, over its
/// scrim; the others are painted under the screen. A menu's side menu is not among them: its menu paints its glass
/// ([`submenu_glass`]) once it knows the side menu is shown in this frame.
pub fn glass(ui: &Ui, drawn: &[Drawn]) {
    paint_panes(ui, drawn, |id| is_overlay_pane(id) && id != SUBMENU);
}

/// Paints the glass of a menu's side menu among `drawn` on the overlay in `ui`, under the side menu's lines.
pub fn submenu_glass(ui: &Ui, drawn: &[Drawn]) {
    paint_panes(ui, drawn, |id| id == SUBMENU);
}

/// Paints the pictures among `drawn` whose id `which` takes.
fn paint_panes(ui: &Ui, drawn: &[Drawn], which: impl Fn(&str) -> bool) {
    for pane in drawn.iter().filter(|drawn| which(drawn.id)) {
        let mut mesh = Mesh::with_texture(pane.texture);
        mesh.add_rect_with_uv(pane.rect, pane.uv, Color32::WHITE);
        ui.painter().add(mesh);
    }
}

/// Takes the clicks on the pane at `rect`, so that a click on its empty part is not a click on the scrim.
pub fn pane(ui: &Ui, rect: Rect, id: Id) {
    ui.interact(rect, id, Sense::CLICK);
}

/// Keeps egui's keyboard focus among the controls `ids`, in their Tab order: Tab gives it to the next, Shift-Tab to
/// the one before, round from the end to the start. When none has it, either key gives it to the first: a dialog
/// lists its controls so that the first is the safe one (Cancel), and one key press never lands on the last, which
/// may be the one that deletes.
/// A focus outside them (the filter's, say) is taken away; the arrows and egui's own Tab move it nowhere. Called
/// on the overlay before its controls, every frame it is open; the Tab keys are its own, no control sees them.
pub fn walk(ui: &mut Ui, ids: &[Id]) {
    let presses: Vec<bool> = ui.input(|input| {
        input
            .events
            .iter()
            .filter_map(|event| match event {
                Event::Key { key: Key::Tab, pressed: true, modifiers, .. } if !modifiers.any() || modifiers.shift_only() => Some(modifiers.shift),
                _ => None,
            })
            .collect()
    });
    ui.input_mut(|input| input.events.retain(|event| !matches!(event, Event::Key { key: Key::Tab, .. })));
    let focused = ui.memory(Memory::focused);
    let mut current = focused.filter(|id| ids.contains(id));
    for back in presses {
        current = step(ids, current, back);
    }
    ui.memory_mut(|memory| {
        match (current, focused) {
            (Some(id), _) => memory.request_focus(id),
            (None, Some(outside)) => memory.surrender_focus(outside),
            (None, None) => {}
        }
        // egui read the Tab and the arrows before this: they must not move the focus again at the frame's end.
        memory.move_focus(FocusDirection::None);
    });
}

/// Keeps a screen's text field `field` out of an overlay's way and gives it the keyboard back after it: without `keys`
/// (an overlay is open over the screen) the field gives up the focus, and egui's own Tab, which would give it to the
/// field (the one control of a screen that takes it) as the field is drawn in the frame an overlay opens, before its
/// layer is modal, moves nothing; `refocus` remembers that the field had the focus (`focused`). With `keys` again, the
/// field gets it back before it is drawn, so what is typed in that frame (the rest of a word) is the field's, not the
/// screen's keys.
pub(crate) fn keep_field_focus(ui: &Ui, field: Id, keys: bool, focused: &mut bool, refocus: &mut bool) {
    if !keys {
        ui.memory_mut(|memory| {
            memory.surrender_focus(field);
            memory.move_focus(FocusDirection::None);
        });
        *refocus |= *focused;
        *focused = false;
    } else if std::mem::take(refocus) {
        ui.memory_mut(|memory| memory.request_focus(field));
        *focused = true;
    }
}

/// The control among `ids` that one Tab (Shift-Tab when `back`) moves the focus to from `current`.
fn step(ids: &[Id], current: Option<Id>, back: bool) -> Option<Id> {
    let last = ids.len().checked_sub(1)?;
    let at = match (current.and_then(|id| ids.iter().position(|known| *known == id)), back) {
        // From no focus, both ways start at the first control, never at the last.
        (None, _) => 0,
        (Some(at), false) => {
            if at == last {
                0
            } else {
                at + 1
            }
        }
        (Some(at), true) => at.checked_sub(1).unwrap_or(last),
    };
    ids.get(at).copied()
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use devassist_glass::raster::Bitmap;
    use egui::{FontFamily, Modifiers, MouseWheelSource, MouseWheelUnit, PointerButton, Pos2, RawInput, TextEdit, TextureId, TouchPhase};

    use super::*;
    use crate::baker::{Scene, Sheet, pane_picture, sheet_picture};
    use crate::contrast::{luminance, ratio};
    use crate::picture::{self, over};
    use crate::repos_screen::{self, Screen};
    use crate::session::Session;
    use crate::shell::{self, Page, Shown};
    use crate::theme::{self, DIALOG_GAP, DIALOG_PAD, DIALOG_TITLE, Mode, TEXT, WINDOW};
    use crate::widgets::{self, font, tests::context};
    use crate::{assets, demo};

    fn window() -> Rect {
        Rect::from_min_size(Pos2::ZERO, vec2(WINDOW[0], WINDOW[1]))
    }

    #[test]
    #[expect(clippy::cast_precision_loss, reason = "window and dialog sizes of a few thousand points")]
    fn a_dialog_is_centred_and_stays_inside_any_window() {
        let window = window();
        assert_eq!(dialog_rect(window, vec2(480.0, 300.0)).center(), window.center());
        assert_eq!(dialog_rect(window, vec2(480.0, 300.0)).size(), vec2(480.0, 300.0));
        for width in (400..=2000).step_by(80) {
            for height in (300..=1200).step_by(60) {
                let window = Rect::from_min_size(Pos2::ZERO, vec2(width as f32, height as f32));
                let room = window.shrink(DIALOG_MARGIN);
                for w in (0..=800).step_by(100) {
                    for h in (0..=1000).step_by(100) {
                        let size = vec2(w as f32, h as f32);
                        let rect = dialog_rect(window, size);
                        assert!(room.contains_rect(rect), "{rect:?} for {size:?} leaves {room:?}");
                        assert!((rect.center() - window.center()).length() < 1e-3, "{rect:?} is not centred in {window:?}");
                        // Cut only where the room is too small.
                        assert_eq!(rect.width(), size.x.min(room.width()));
                        assert_eq!(rect.height(), size.y.min(room.height()));
                    }
                }
            }
        }
    }

    #[test]
    fn a_part_is_shown_from_nothing_and_small_to_exactly_whole() {
        let at = pos2(10.0, 20.0);
        let start = super::Shown::at(0.0, at);
        assert_eq!((start.opacity.to_bits(), start.scale.to_bits(), start.anchor), (0.0f32.to_bits(), OPEN_SCALE.to_bits(), at));
        assert!(!start.whole());
        let end = super::Shown::at(1.0, at);
        assert_eq!((end.opacity.to_bits(), end.scale.to_bits()), (1.0f32.to_bits(), 1.0f32.to_bits()));
        assert!(end.whole() && super::Shown::at(2.0, at).whole());
        let half = super::Shown::at(0.5, at);
        assert!((half.scale - f32::midpoint(OPEN_SCALE, 1.0)).abs() < 1e-6 && !half.whole());
        // Scaled about its anchor: the anchor stays, a point away from it comes nearer by the scale.
        let transform = half.transform();
        assert!((transform * at - at).length() < 1e-4);
        assert!((transform * pos2(110.0, 20.0) - pos2(10.0 + 100.0 * half.scale, 20.0)).length() < 1e-3);
    }

    #[test]
    fn a_menu_grows_from_its_corner_nearest_its_button_and_a_side_menu_from_its_edge_facing_the_menu() {
        let menu = Rect::from_min_max(pos2(100.0, 100.0), pos2(300.0, 500.0));
        assert_eq!(menu_origin(menu, pos2(290.0, 80.0)), pos2(300.0, 100.0), "under the button at its right: top right");
        assert_eq!(menu_origin(menu, pos2(290.0, 520.0)), pos2(300.0, 500.0), "over it: bottom right");
        assert_eq!(menu_origin(menu, pos2(90.0, 80.0)), pos2(100.0, 100.0));
        let line = Rect::from_min_max(pos2(100.0, 400.0), pos2(300.0, 432.0));
        let left = Rect::from_min_max(pos2(0.0, 360.0), pos2(92.0, 432.0));
        assert_eq!(side_origin(menu, left, line), pos2(92.0, 416.0), "at the menu's left: its right edge, level with the line");
        let right = Rect::from_min_max(pos2(308.0, 360.0), pos2(400.0, 432.0));
        assert_eq!(side_origin(menu, right, line), pos2(308.0, 416.0));
        // A line beside no part of it: the nearest point of the edge.
        let low = Rect::from_min_max(pos2(100.0, 470.0), pos2(300.0, 500.0));
        assert_eq!(side_origin(menu, left, low), pos2(92.0, 432.0));
    }

    #[test]
    fn a_menu_opens_under_its_button_and_flips_or_shifts_to_stay_inside() {
        let window = window();
        // The row's menu as it is drawn: as wide as its longest line needs.
        let size = crate::menu::demo_size();
        // The drawing's place: the row's button at the right of the table.
        let anchor = Rect::from_min_max(pos2(1388.0, 242.0), pos2(1420.0, 274.0));
        let menu = menu_rect(anchor, size, window);
        assert_eq!(menu.min, pos2(1420.0 - size.x, 278.0));
        assert_eq!((menu.right(), menu.top() - anchor.bottom()), (anchor.right(), MENU_GAP));
        // Near the bottom: above the button, MENU_GAP over its top.
        let low = anchor.translate(vec2(0.0, 800.0 - 242.0));
        let menu = menu_rect(low, size, window);
        assert_eq!(menu.bottom(), low.top() - MENU_GAP);
        assert_eq!(menu.right(), low.right());
        // Near the left edge: pushed in to the margin.
        let left = Rect::from_min_max(pos2(30.0, 242.0), pos2(62.0, 274.0));
        assert_eq!(menu_rect(left, size, window).min.x, DIALOG_MARGIN);
        // A window too short for it above or below: inside the top and bottom margins, cut to them, and still on
        // its button's right edge, which is nearer the window's than the margin.
        let short = Rect::from_min_size(Pos2::ZERO, vec2(1440.0, 300.0));
        let menu = menu_rect(Rect::from_min_max(pos2(1388.0, 120.0), pos2(1420.0, 152.0)), size, short);
        assert_eq!((menu.top(), menu.bottom(), menu.right()), (DIALOG_MARGIN, 300.0 - DIALOG_MARGIN, 1420.0), "{menu:?}");
        // Wherever its button is, it stays in the window.
        for x in (0..=1440).step_by(40) {
            for y in (0..=860).step_by(40) {
                #[expect(clippy::cast_precision_loss, reason = "places in a 1440 by 900 window")]
                let anchor = Rect::from_min_size(pos2(x as f32, y as f32), vec2(32.0, 32.0)).intersect(window);
                let menu = menu_rect(anchor, size, window);
                assert!(window.contains_rect(menu) && menu.height().to_bits() == size.y.to_bits(), "{menu:?} for {anchor:?}");
            }
        }
    }

    #[test]
    fn a_menu_at_a_point_opens_below_right_of_it_and_flips_where_an_edge_would_cut_it() {
        let window = Rect::from_min_size(Pos2::ZERO, vec2(960.0, 600.0));
        let size = vec2(292.0, 419.0);
        // Room below and to the right: its top left corner on the point, and it grows from there.
        let at = pos2(100.0, 100.0);
        let menu = menu_rect_at(at, size, window);
        assert_eq!((menu.min, menu.size()), (at, size));
        assert_eq!(menu_origin(menu, at), at);
        // Near the right edge: at the point's left, its top right corner on the point.
        let right = pos2(900.0, 100.0);
        let menu = menu_rect_at(right, size, window);
        assert_eq!((menu.right(), menu.top(), menu.size()), (right.x, right.y, size));
        assert_eq!(menu_origin(menu, right), right);
        // Near the bottom: above the point, its bottom left corner on it.
        let low = pos2(100.0, 560.0);
        let menu = menu_rect_at(low, size, window);
        assert_eq!((menu.left(), menu.bottom()), (low.x, low.y));
        assert_eq!(menu_origin(menu, low), low);
        // Both: its bottom right corner on the point.
        let corner = pos2(900.0, 560.0);
        let menu = menu_rect_at(corner, size, window);
        assert_eq!(menu.max, corner);
        // Too close to the left edge: pushed in to the margin.
        assert_eq!(menu_rect_at(pos2(4.0, 100.0), size, window).left(), DIALOG_MARGIN);
        // Room for it neither above nor below: inside the margins.
        let middle = menu_rect_at(pos2(400.0, 300.0), size, window);
        assert!(middle.top() >= DIALOG_MARGIN && middle.bottom() <= 600.0 - DIALOG_MARGIN, "{middle:?}");
        // Wherever the point is in the window, the menu stays in it, whole.
        let room = window.shrink(DIALOG_MARGIN);
        for x in (0..=960).step_by(8) {
            for y in (0..=600).step_by(8) {
                #[expect(clippy::cast_precision_loss, reason = "places in a 960 by 600 window")]
                let at = pos2(x as f32, y as f32);
                let menu = menu_rect_at(at, size, window);
                assert!(room.contains_rect(menu) && window.contains_rect(menu), "{menu:?} for {at:?}");
                assert_eq!(menu.size(), size, "{at:?}");
            }
        }
        // A window smaller than the menu: cut to its room.
        let small = Rect::from_min_size(Pos2::ZERO, vec2(200.0, 300.0));
        assert_eq!(menu_rect_at(pos2(50.0, 50.0), size, small), small.shrink(DIALOG_MARGIN));
    }

    #[test]
    #[expect(clippy::cast_precision_loss, reason = "window sizes and places of a few thousand points")]
    fn the_side_menu_stays_inside_the_window() {
        use crate::theme::{SUBMENU_GAP, SUBMENU_WIDTH};
        // The drawing's menu with Migrate open: its line from 616 to 648, the placed menu of two lines at its left. The
        // menu everywhere else as it is drawn: as wide as its longest line needs, Migrate's line where it lays it out.
        let (menu_size, size) = (crate::menu::demo_size(), vec2(SUBMENU_WIDTH, 72.0));
        let line_of = crate::menu::migrate_line_rect;
        let menu = Rect::from_min_size(pos2(1164.0, 274.0), vec2(256.0, 415.0));
        let placed = submenu_rect(menu, Rect::from_min_size(pos2(1168.0, 616.0), vec2(248.0, 32.0)), size, window());
        assert_eq!(placed, Rect::from_min_max(pos2(892.0, 648.0 - 72.0), pos2(1156.0, 648.0)));
        // A menu at the window's left: the placed menu flips to its right.
        let left = Rect::from_min_size(pos2(DIALOG_MARGIN, 274.0), menu_size);
        let placed = submenu_rect(left, line_of(left), size, window());
        assert_eq!((placed.left(), placed.bottom()), (left.right() + SUBMENU_GAP, line_of(left).bottom()));
        // Every window from 960 by 600 up, a menu at buttons all along each edge and across the middle: the placed
        // menu is whole inside the window's margin, level with its line, never over the menu, at the left when
        // there is room there.
        for width in (960..=2560).step_by(160) {
            for height in (600..=1440).step_by(120) {
                let (w, h) = (width as f32, height as f32);
                let window = Rect::from_min_size(Pos2::ZERO, vec2(w, h));
                let room = window.shrink(DIALOG_MARGIN);
                let mut anchors = Vec::new();
                for x in (0..=width).step_by(16) {
                    for y in [0.0, h / 2.0, h - 32.0] {
                        anchors.push(pos2(x as f32, y));
                    }
                }
                for y in (0..=height).step_by(16) {
                    for x in [0.0, w / 2.0, w - 32.0] {
                        anchors.push(pos2(x, y as f32));
                    }
                }
                for at in anchors {
                    let anchor = Rect::from_min_size(at, vec2(32.0, 32.0)).intersect(window);
                    let menu = menu_rect(anchor, menu_size, window);
                    let line = line_of(menu);
                    let placed = submenu_rect(menu, line, size, window);
                    let what = format!("{placed:?} for the menu {menu:?} in {w}x{h}");
                    assert!(room.contains_rect(placed), "{what} leaves the window");
                    assert_eq!(placed.size(), size, "{what} is cut");
                    assert!((placed.bottom() - line.bottom()).abs() < 1e-3, "{what} is not level with its line");
                    assert!(
                        placed.right() + SUBMENU_GAP <= menu.left() + 1e-3 || placed.left() + 1e-3 >= menu.right() + SUBMENU_GAP,
                        "{what} is over the menu"
                    );
                    if menu.left() - SUBMENU_GAP - size.x >= room.left() {
                        assert!((placed.right() + SUBMENU_GAP - menu.left()).abs() < 1e-3, "{what} is not at the menu's left");
                    }
                }
            }
        }
        // A window too narrow for it at either placed: over the menu, at the placed with more room, still inside.
        let narrow = Rect::from_min_size(Pos2::ZERO, vec2(520.0, 600.0));
        let menu = Rect::from_min_size(pos2(264.0, 40.0), menu_size);
        let placed = submenu_rect(menu, line_of(menu), size, narrow);
        assert_eq!((placed.left(), placed.bottom(), placed.size()), (DIALOG_MARGIN, line_of(menu).bottom(), size));
        let menu = Rect::from_min_size(pos2(0.0, 40.0), menu_size);
        let placed = submenu_rect(menu, line_of(menu), size, narrow);
        assert_eq!(placed.right(), 520.0 - DIALOG_MARGIN);
        // Low in a short window: pushed up to stay inside.
        let short = Rect::from_min_size(Pos2::ZERO, vec2(1440.0, 300.0));
        let menu = Rect::from_min_size(pos2(1164.0, 24.0), vec2(256.0, 252.0));
        let line = Rect::from_min_size(pos2(1168.0, 260.0), vec2(248.0, 32.0));
        assert_eq!(submenu_rect(menu, line, size, short).bottom(), 300.0 - DIALOG_MARGIN);
    }

    #[test]
    fn a_pointer_aims_at_the_side_menu_inside_the_triangle_to_its_near_edge() {
        // The drawing's side menu at the menu's left (892 to 1156, 576 to 648), the pointer leaving Migrate's line at
        // 1300, 632: the triangle's corners are that point, 1156, 576 and 1156, 648.
        let side = Rect::from_min_max(pos2(892.0, 576.0), pos2(1156.0, 648.0));
        let from = pos2(1300.0, 632.0);
        let inside = [pos2(1200.0, 620.0), pos2(1160.0, 600.0), pos2(1160.0, 646.0), pos2(1290.0, 631.0)];
        for at in inside {
            assert!(aiming(from, at, side), "{at:?} is on the way");
        }
        // Over the lines above and below the way, behind the point, past the side menu's top or bottom, away to the right.
        let outside = [pos2(1200.0, 560.0), pos2(1200.0, 660.0), pos2(1310.0, 632.0), pos2(1160.0, 570.0), pos2(1160.0, 652.0), pos2(1300.0, 500.0)];
        for at in outside {
            assert!(!aiming(from, at, side), "{at:?} is not on the way");
        }
        // Its edges and corners are on the way: the point itself, the near edge's ends and middle, the middle of each side.
        let edges = [from, pos2(1156.0, 576.0), pos2(1156.0, 648.0), pos2(1156.0, 612.0), pos2(1228.0, 604.0), pos2(1228.0, 640.0)];
        for at in edges {
            assert!(aiming(from, at, side), "{at:?} on an edge is on the way");
        }
        // Not past the near edge: the side menu's own room is not the triangle's (the side menu is its own place).
        assert!(!aiming(from, pos2(1000.0, 612.0), side));
        // A side menu at the menu's right: the triangle goes to its left edge.
        let right = Rect::from_min_max(pos2(460.0, 576.0), pos2(724.0, 648.0));
        let from = pos2(300.0, 632.0);
        for at in [pos2(400.0, 620.0), pos2(456.0, 600.0), pos2(460.0, 576.0), pos2(460.0, 648.0), from] {
            assert!(aiming(from, at, right), "{at:?} is on the way to the right");
        }
        for at in [pos2(400.0, 560.0), pos2(400.0, 660.0), pos2(290.0, 632.0), pos2(500.0, 612.0)] {
            assert!(!aiming(from, at, right), "{at:?} is not on the way to the right");
        }
        // A side menu over the point's column has no edge facing it.
        let over = Rect::from_min_max(pos2(200.0, 576.0), pos2(464.0, 648.0));
        assert!(!aiming(from, pos2(300.0, 600.0), over) && !aiming(from, from, over));
    }

    #[test]
    fn a_side_menu_is_an_overlay_pane() {
        assert!(is_overlay_pane(SUBMENU) && is_overlay_pane(MENU) && is_overlay_pane(DIALOG));
        assert!(!is_overlay_pane("sidebar"));
        let rect = Rect::from_min_size(pos2(892.0, 576.0), vec2(264.0, 72.0));
        assert_eq!(want_submenu(rect), Want { id: SUBMENU, rect, radius: MENU_RADIUS, surface: Surface::Menu });
    }

    #[test]
    fn buttons_stand_at_the_right_in_the_order_given() {
        let room = Rect::from_min_max(pos2(500.0, 300.0), pos2(956.0, 520.0));
        let places = buttons(room, &[90.0, 100.0, 80.0]);
        let edges: Vec<(f32, f32)> = places.iter().map(|place| (place.left(), place.right())).collect();
        assert_eq!(edges, [(670.0, 760.0), (768.0, 868.0), (876.0, 956.0)]);
        assert_eq!(places[2].right(), room.right());
        assert_eq!(places[1].right() + BUTTON_GAP, places[2].left());
        assert_eq!(places[0].right() + BUTTON_GAP, places[1].left());
        assert!(places.iter().all(|place| place.max.y.to_bits() == room.max.y.to_bits() && place.height().to_bits() == BUTTON_HEIGHT.to_bits()));
        assert_eq!(places.iter().map(Rect::width).collect::<Vec<_>>(), [90.0, 100.0, 80.0]);
        assert_eq!(buttons(room, &[]), Vec::<Rect>::new());
    }

    /// What the screen under the overlay heard in a frame.
    #[derive(Clone, Copy, Debug, Default, PartialEq)]
    struct Heard {
        /// The pointer was over its area, as the table asks before it lights a row or reads the wheel.
        hovered: bool,
        /// Its area was clicked.
        clicked: bool,
        /// The wheel it read while the pointer was over it.
        wheel: f32,
        /// The shield's scrim was clicked.
        scrim: bool,
    }

    /// Runs frames of a clickable area under an overlay with these events. The overlay is opened in the frame at
    /// `open_at` (never when `None`), before the area is drawn, and shown from then on, after it.
    fn under(open_at: Option<usize>, frames: Vec<Vec<Event>>) -> Vec<Heard> {
        let ctx = context();
        let area = Rect::from_min_size(pos2(300.0, 200.0), vec2(600.0, 400.0));
        let dialog = Rect::from_min_size(pos2(500.0, 300.0), vec2(200.0, 100.0));
        frames
            .into_iter()
            .enumerate()
            .map(|(at, events)| {
                let input = RawInput { screen_rect: Some(window()), events, ..Default::default() };
                let mut heard = Heard::default();
                let shown = open_at.is_some_and(|open_at| at >= open_at);
                ctx.run_ui(input, |ui| {
                    if open_at == Some(at) {
                        open(ui.ctx(), None);
                    }
                    let response = ui.interact(area, Id::unique("under"), Sense::CLICK);
                    heard.hovered = ui.rect_contains_pointer(area);
                    heard.clicked = response.clicked();
                    if heard.hovered {
                        heard.wheel = ui.input(|input| input.smooth_scroll_delta().y);
                    }
                    if shown {
                        show(ui.ctx(), |ui| {
                            heard.scrim = shield(ui, window(), Id::unique("shield"));
                            pane(ui, dialog, Id::unique("pane"));
                        });
                    }
                })
                .drop_without_applying_deltas();
                heard
            })
            .collect()
    }

    fn click_at(at: Pos2) -> Vec<Vec<Event>> {
        let button = |pressed| Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
        let wheel = Event::MouseWheel {
            unit: MouseWheelUnit::Point,
            delta: vec2(0.0, -40.0),
            phase: TouchPhase::Move,
            source: MouseWheelSource::Wheel,
            modifiers: Modifiers::NONE,
        };
        let mut frames = vec![Vec::new(), Vec::new(), vec![Event::PointerMoved(at)], vec![button(true)], vec![button(false)]];
        frames.extend((0..5).map(|_| vec![wheel.clone()]));
        frames
    }

    #[test]
    fn nothing_under_a_shield_hears_a_click_or_a_wheel_turn() {
        let at = pos2(350.0, 250.0);
        // Without the shield the area hears it all: the test can tell.
        let bare = under(None, click_at(at));
        assert!(bare.iter().any(|heard| heard.hovered));
        assert!(bare.iter().any(|heard| heard.clicked));
        assert!(bare.iter().map(|heard| heard.wheel).sum::<f32>() != 0.0);
        // With it, nothing: no hover, no click, no wheel; the click was the scrim's.
        let shielded = under(Some(0), click_at(at));
        assert!(shielded.iter().all(|heard| !heard.hovered && !heard.clicked && heard.wheel == 0.0), "{shielded:?}");
        assert_eq!(shielded.iter().filter(|heard| heard.scrim).count(), 1, "{shielded:?}");
    }

    #[test]
    fn nothing_under_an_overlay_is_hovered_or_turned_in_the_frame_it_opens() {
        let at = pos2(350.0, 250.0);
        let wheel = Event::MouseWheel {
            unit: MouseWheelUnit::Point,
            delta: vec2(0.0, -40.0),
            phase: TouchPhase::Move,
            source: MouseWheelSource::Wheel,
            modifiers: Modifiers::NONE,
        };
        let frames = vec![Vec::new(), vec![Event::PointerMoved(at)], Vec::new(), vec![wheel]];
        let heard = under(Some(3), frames);
        assert!(heard[2].hovered, "the pointer is over the area before the overlay opens: {heard:?}");
        assert!(!heard[3].hovered && heard[3].wheel == 0.0, "in the frame it opens: {:?}", heard[3]);
    }

    #[test]
    fn a_click_on_the_pane_is_not_a_click_on_the_scrim() {
        let heard = under(Some(0), click_at(pos2(600.0, 350.0)));
        assert!(heard.iter().all(|heard| !heard.scrim && !heard.clicked), "{heard:?}");
    }

    #[test]
    fn the_second_click_of_a_double_click_that_opened_it_does_not_close_it() {
        let ctx = context();
        let at = pos2(350.0, 250.0);
        let target = Rect::from_center_size(at, vec2(40.0, 40.0));
        let button = |pressed| Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
        // (seconds, events): a double click on the opener, then a single click on the scrim much later.
        let frames = [
            (0.0, vec![Event::PointerMoved(at)]),
            (0.05, vec![button(true)]),
            (0.1, vec![button(false)]),
            (0.15, vec![button(true)]),
            (0.2, vec![button(false)]),
            (0.25, Vec::new()),
            (1.5, vec![button(true)]),
            (1.6, vec![button(false)]),
        ];
        let mut opened = false;
        let mut said = Vec::new();
        for (time, events) in frames {
            let input = RawInput { screen_rect: Some(window()), time: Some(time), events, ..Default::default() };
            let mut scrim = false;
            ctx.run_ui(input, |ui| {
                if ui.interact(target, Id::unique("opener"), Sense::CLICK).clicked() && !opened {
                    open(ui.ctx(), None);
                    opened = true;
                }
                if opened {
                    show(ui.ctx(), |ui| scrim = shield(ui, window(), Id::unique("shield")));
                }
            })
            .drop_without_applying_deltas();
            said.push((opened, scrim));
        }
        assert!(said[2].0, "the first click opened it: {said:?}");
        assert!(said[..7].iter().all(|(_, scrim)| !scrim), "the double click's second click closed it: {said:?}");
        assert!(said[7].1, "a click of its own on the scrim is one: {said:?}");
    }

    #[test]
    fn a_tab_moves_to_the_next_round_to_the_start_and_shift_tab_back() {
        let ids = [Id::unique("a"), Id::unique("b"), Id::unique("c")];
        assert_eq!(step(&ids, None, false), Some(ids[0]));
        assert_eq!(step(&ids, None, true), Some(ids[0]), "from no focus, Shift-Tab starts at the first too");
        assert_eq!(step(&ids, Some(ids[0]), false), Some(ids[1]));
        assert_eq!(step(&ids, Some(ids[2]), false), Some(ids[0]));
        assert_eq!(step(&ids, Some(ids[0]), true), Some(ids[2]));
        assert_eq!(step(&ids, Some(ids[1]), true), Some(ids[0]));
        assert_eq!(step(&ids, Some(Id::unique("elsewhere")), false), Some(ids[0]));
        assert_eq!(step(&[], Some(ids[0]), false), None);
    }

    fn key(key: Key, modifiers: Modifiers) -> Event {
        Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers }
    }

    /// A field under an overlay of three buttons: runs a frame with `events`, and says which button was pressed
    /// and whether the field's text changed.
    struct Walked {
        ctx: Context,
        text: String,
        ids: [Id; 3],
    }

    impl Walked {
        fn new() -> Walked {
            Walked { ctx: context(), text: String::new(), ids: [Id::unique("cancel"), Id::unique("keep"), Id::unique("go")] }
        }

        fn field() -> Id {
            Id::unique("field")
        }

        fn frame(&mut self, events: Vec<Event>, overlay: bool) -> Vec<usize> {
            let input = RawInput { screen_rect: Some(window()), events, ..Default::default() };
            let mut pressed = Vec::new();
            let (text, ids) = (&mut self.text, self.ids);
            self.ctx
                .run_ui(input, |ui| {
                    ui.put(Rect::from_min_size(pos2(20.0, 20.0), vec2(200.0, 30.0)), TextEdit::singleline(text).id(Walked::field()));
                    if overlay {
                        show(ui.ctx(), |ui| {
                            shield(ui, window(), Id::unique("shield"));
                            walk(ui, &ids);
                            let places = buttons(Rect::from_min_size(pos2(500.0, 300.0), vec2(400.0, 100.0)), &[100.0; 3]);
                            for (index, (place, id)) in places.into_iter().zip(ids).enumerate() {
                                if widgets::button(ui, place, "Go", Kind::Plain, theme::palette(Mode::Light), id) {
                                    pressed.push(index);
                                }
                            }
                        });
                    }
                })
                .drop_without_applying_deltas();
            pressed
        }

        fn focused(&self) -> Option<Id> {
            self.ctx.memory(Memory::focused)
        }
    }

    #[test]
    fn the_enter_that_opens_an_overlay_does_not_press_its_main_button() {
        let ctx = context();
        let main = Id::unique("main");
        let mut opened = false;
        let mut frame = |events: Vec<Event>| {
            let input = RawInput { screen_rect: Some(window()), events, ..Default::default() };
            let mut pressed = false;
            ctx.run_ui(input, |ui| {
                // The screen under it: Enter asks for the dialog.
                if !opened && ui.input(|input| input.key_pressed(Key::Enter)) {
                    open(ui.ctx(), Some(main));
                    opened = true;
                }
                if opened {
                    show(ui.ctx(), |ui| {
                        shield(ui, window(), Id::unique("shield"));
                        walk(ui, &[main]);
                        let place = Rect::from_min_size(pos2(600.0, 400.0), vec2(100.0, 36.0));
                        pressed = widgets::button(ui, place, "Go", Kind::Main, theme::palette(Mode::Light), main);
                    });
                }
            })
            .drop_without_applying_deltas();
            (pressed, ctx.memory(Memory::focused))
        };
        let enter = |pressed, repeat| Event::Key { key: Key::Enter, physical_key: None, pressed, repeat, modifiers: Modifiers::NONE };
        assert_eq!(frame(vec![enter(true, false)]), (false, Some(main)), "the Enter that opened it pressed its button");
        assert_eq!(frame(Vec::new()), (false, Some(main)), "the next frame, the key still down");
        assert_eq!(frame(vec![enter(true, true)]), (false, Some(main)), "the key's repeat");
        assert_eq!(frame(vec![enter(false, false)]), (false, Some(main)), "its release");
        assert_eq!(frame(vec![enter(true, false)]), (true, Some(main)), "a second Enter presses it");
    }

    #[test]
    fn tab_walks_the_overlays_controls_and_enter_and_space_press_the_current_one_only() {
        let mut walked = Walked::new();
        let [cancel, keep, go] = walked.ids;
        walked.frame(Vec::new(), false);
        walked.ctx.memory_mut(|memory| memory.request_focus(Walked::field()));
        walked.frame(Vec::new(), false);
        assert_eq!(walked.focused(), Some(Walked::field()));

        // The overlay opens: the field loses the focus, and nothing has it.
        for _ in 0..3 {
            walked.frame(Vec::new(), true);
        }
        assert_eq!(walked.focused(), None);
        // Enter and Space with nothing current press nothing.
        assert_eq!(walked.frame(vec![key(Key::Enter, Modifiers::NONE), key(Key::Space, Modifiers::NONE)], true), Vec::<usize>::new());

        let tab = || vec![key(Key::Tab, Modifiers::NONE)];
        let back = || vec![key(Key::Tab, Modifiers::SHIFT)];
        walked.frame(tab(), true);
        assert_eq!(walked.focused(), Some(cancel));
        walked.frame(tab(), true);
        walked.frame(tab(), true);
        assert_eq!(walked.focused(), Some(go));
        walked.frame(tab(), true);
        assert_eq!(walked.focused(), Some(cancel), "round to the start; never to the field under the overlay");
        walked.frame(back(), true);
        assert_eq!(walked.focused(), Some(go));
        walked.frame(back(), true);
        assert_eq!(walked.focused(), Some(keep));
        // The arrows do not move it.
        for arrow in [Key::ArrowLeft, Key::ArrowRight, Key::ArrowUp, Key::ArrowDown] {
            walked.frame(vec![key(arrow, Modifiers::NONE)], true);
            walked.frame(Vec::new(), true);
            assert_eq!(walked.focused(), Some(keep), "{arrow:?}");
        }

        // Space and Enter press the current button, once each, and nothing else.
        assert_eq!(walked.frame(vec![key(Key::Space, Modifiers::NONE)], true), [1]);
        assert_eq!(walked.frame(vec![key(Key::Enter, Modifiers::NONE)], true), [1]);
        assert_eq!(walked.text, "", "the field under the overlay got no key");
        // Two Tabs in one frame move twice.
        walked.frame([tab(), tab()].concat(), true);
        assert_eq!(walked.focused(), Some(cancel));
    }

    /// Writes `bitmap` to `target/shots/{name}`.
    fn write(bitmap: &Bitmap, name: &str) {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/shots").join(name);
        crate::screenshot::write_png(&path, &bitmap.image()).unwrap();
        eprintln!("wrote {}", path.display());
    }

    /// The test's dialog: its size, and its three buttons from the left with their kinds.
    const SIZE: [f32; 2] = [480.0, 170.0];
    const BUTTONS: [(&str, Kind); 3] = [("Cancel", Kind::Plain), ("Remove", Kind::Danger), ("Update", Kind::Main)];
    const TITLE: &str = "Update 2 repositories?";
    const BODY: &str = "api and web are pulled from their origins.";

    /// A picture of the demo's Repositories screen over the lake in `mode`, with a test dialog over it when
    /// `dialog`: the scrim, the dialog's glass, its title and line, and three buttons, the main one current. Gives
    /// back the picture and the dialog's main button.
    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_precision_loss, reason = "pixel places on a 1440 by 900 window")]
    fn render(mode: Mode, dialog: bool) -> (Bitmap, Rect) {
        let palette = theme::palette(mode);
        let size = vec2(WINDOW[0], WINDOW[1]);
        let scene = Scene { size: WINDOW, pixels_per_point: 1.0, mode, backdrop: "lake".to_owned(), blur: true };
        let (wall, mut bitmap) = picture::wallpaper_window(&scene);
        let ctx = context();
        let mut session = Session::demo(demo::repos());
        let layout = shell::layout(size, true, true);
        let input = || RawInput { screen_rect: Some(window()), ..Default::default() };
        let mut plan = None;
        ctx.run_ui(input(), |ui| plan = repos_screen::plan(ui.painter(), &layout, &session)).drop_without_applying_deltas();
        let plan = plan.unwrap();

        // The glass under the screen, laid on the wallpaper as the window paints it before the screen.
        let mut wants = shell::wants(&layout);
        plan.add_wants(&mut wants);
        for want in wants.as_slice() {
            let pane = pane_picture(&wall, &scene, want).unwrap();
            let (left, top) = (want.rect.min.x.round() as usize, want.rect.min.y.round() as usize);
            for y in 0..pane.h.min(bitmap.h - top) {
                for x in 0..pane.w.min(bitmap.w - left) {
                    let at = (top + y) * bitmap.w + left + x;
                    bitmap.px[at] = over(bitmap.px[at], pane.px[y * pane.w + x]);
                }
            }
        }
        let panel = sheet_picture(&wall, &scene, Surface::Panel).unwrap();
        let sheet = Sheet { texture: TextureId::User(1), uv: panel.uv, edge: panel.edge };
        let rect = dialog_rect(window(), vec2(SIZE[0], SIZE[1]));
        let glass_picture = pane_picture(&wall, &scene, &want_dialog(rect)).unwrap();
        let uv = Rect::from_min_max(Pos2::ZERO, pos2(rect.width() / glass_picture.w as f32, rect.height() / glass_picture.h as f32));
        let drawn = [Drawn { id: DIALOG, texture: TextureId::User(2), rect, uv }];
        let mut textures = HashMap::from([(sheet.texture, panel.bitmap.image()), (TextureId::User(2), glass_picture.image())]);

        let ids = BUTTONS.map(|(words, _)| Id::unique(("test-dialog", words)));
        let mut screen = Screen::default();
        let mut main = Rect::NOTHING;
        let mut shapes = Vec::new();
        // The first frames lay the faces out; the last is the one painted.
        for frame in 0..3 {
            let mut output = ctx.run_ui(input(), |ui| {
                if dialog && frame == 0 {
                    open(ui.ctx(), Some(ids[2]));
                }
                let status = repos_screen::status(&session);
                let shown = Shown { mode, waiting: 0, status: status.as_ref(), back: None };
                shell::draw(ui, &layout, &mut true, &mut Page::Repositories, shown);
                repos_screen::show(ui, &layout, Some(&plan), &mut session, Some(&sheet), mode, &mut screen, !dialog);
                if !dialog {
                    return;
                }
                show(ui.ctx(), |ui| {
                    shield(ui, window(), Id::unique("test-shield"));
                    scrim(ui, window(), palette);
                    glass(ui, &drawn);
                    pane(ui, rect, Id::unique("test-pane"));
                    let inside = rect.shrink(DIALOG_PAD);
                    let painter = ui.painter().clone();
                    let title =
                        painter.text(inside.left_top(), egui::Align2::LEFT_TOP, TITLE, font(DIALOG_TITLE, assets::medium_family()), palette.on_glass);
                    painter.text(
                        pos2(inside.left(), title.bottom() + DIALOG_GAP),
                        egui::Align2::LEFT_TOP,
                        BODY,
                        font(TEXT, FontFamily::Proportional),
                        palette.quiet,
                    );
                    walk(ui, &ids);
                    let widths = BUTTONS.map(|(words, _)| widgets::button_width(ui, words));
                    for ((place, (words, kind)), id) in buttons(inside, &widths).into_iter().zip(BUTTONS).zip(ids) {
                        widgets::button(ui, place, words, kind, palette, id);
                        if kind == Kind::Main {
                            main = place;
                        }
                    }
                });
            });
            picture::take_textures(std::mem::take(&mut output.textures_delta), &mut textures);
            shapes = std::mem::take(&mut output.shapes);
        }
        picture::paint(&mut bitmap, &ctx.tessellate(shapes, 1.0), &textures);
        (bitmap, main)
    }

    #[test]
    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "pixel places on a 1440 by 900 window")]
    fn the_overlay_is_drawn_over_the_screen_in_both_modes() {
        let pixel = |bitmap: &Bitmap, at: Pos2| bitmap.px[at.y as usize * bitmap.w + at.x as usize];
        for (mode, name) in [(Mode::Light, "overlay-light.png"), (Mode::Dark, "overlay-dark.png")] {
            let (with, main) = render(mode, true);
            write(&with, name);
            let (without, _) = render(mode, false);
            // Away from the dialog, the scrim darkens the screen.
            let away = pos2(400.0, 200.0);
            assert!(luminance(pixel(&with, away)) < luminance(pixel(&without, away)), "{mode:?}: the scrim did not darken the screen");
            // The main button is the accent, and the current one: its ring, FOCUS_GAP out, against the glass past it.
            assert!(main.is_positive(), "{mode:?}: no main button was drawn");
            let accent = palette_rgb(theme::palette(mode).accent);
            let fill = pixel(&with, pos2(main.left() + 4.0, main.center().y));
            assert!((0..3).all(|i| (fill[i] - accent[i]).abs() < 0.02), "{mode:?}: the main button is {fill:?}, the accent {accent:?}");
            let ring = pixel(&with, pos2(main.right() + theme::FOCUS_GAP + theme::FOCUS_RING / 2.0, main.center().y));
            let glass = pixel(&with, pos2(main.right() + theme::FOCUS_GAP + theme::FOCUS_RING + 6.0, main.center().y));
            eprintln!("{mode:?}: the focus ring's contrast on the dialog's glass is {:.2}", ratio(luminance(ring), luminance(glass)));
        }
    }

    /// A colour's red, green and blue, 0 to 1, as the pictures hold them.
    fn palette_rgb(colour: Color32) -> [f32; 3] {
        [colour.r(), colour.g(), colour.b()].map(|channel| f32::from(channel) / 255.0)
    }
}
