//! Settings' GitHub (the drawing's "9b · Settings, GitHub"): who is signed in, then the rows Accounts, Pinned
//! repositories, How clones are fetched and Save pull requests.
//!
//! The sign-in panel says who `DevAssist` is signed in to GitHub as and through what, or that nobody is and what to do;
//! the core asks GitHub once a run, the first time this category is shown, and never while it holds its work (a demo,
//! a picture run): then it answers what the demo set. `DevAssist` stores no credentials.
//!
//! Accounts and pinned repositories are chips with an "x" that removes one, and a "+" that turns into a field: Enter
//! adds what was typed through the core's setter; a mistake stays under the field in the danger colour and nothing is
//! written; Esc puts the field away. What a field holds when it loses the keyboard is added as Enter adds it. What it
//! holds when Settings closes, shows another category, gives way to a dialog of the core's, or the window loses its
//! focus is added when it is right and dropped when it is not ([`settle`]). Chips wrap to a further line and the row
//! grows. The choice and the switch save on the press.

use std::sync::Arc;

use devassist_core::config;
use devassist_core::repos::form::{Field, PROTOCOLS};
use devassist_core::repos::github::{RepoSpec, SIGNED_IN_WORKING, SignedIn};
use devassist_core::repos::gitops::Protocol;
use devassist_core::repos::state::{PULLS_NEXT_FETCH, Repos};
use egui::{Align2, Color32, Galley, Id, Key, Painter, Rect, Ui, Vec2, pos2, vec2};

use super::rows::{self, Line};
use crate::assets::{self, Icon};
use crate::theme::{
    AVATAR, CHIP_FIELD_WIDTH, CHIP_GAP, CHIP_HEIGHT, DIALOG_FIELD_RADIUS, FIELD_EDGE_OPACITY, HAIRLINE, ICON, Palette, SETTING_TEXT_GAP,
    SETTINGS_DETAIL_GAP, SIGNED_IN_GAP, SIGNED_IN_PAD, SIGNED_IN_RADIUS, SIGNED_IN_STATE_GAP, SWITCH, TEXT,
};
use crate::widgets::{self, draw_icon, font};

/// The accounts' row: its title.
pub const ACCOUNTS: &str = "Accounts";
/// The accounts' row: what it is, as the drawing says it.
pub const ACCOUNTS_ABOUT: &str = "The users and organisations whose repositories Add lists.";
/// The pinned repositories' row: its title.
pub const PINNED: &str = "Pinned repos";
/// How clones are fetched: its title.
pub const PROTOCOL: &str = "How clones are fetched";
/// How clones are fetched: what it is, as the drawing says it.
pub const PROTOCOL_ABOUT: &str = "Auto follows what your existing clones use, and falls back to https.";
/// The pull requests' row: its title.
pub const PULLS: &str = "Save pull requests";
/// The pull requests' row: what it is, as the drawing says it.
pub const PULLS_ABOUT: &str = "Every fetch also saves the commits of all pull requests in the clone. The first time can take a while.";
/// The choice's options, in the order of the core's `PROTOCOLS`.
pub const PROTOCOL_NAMES: [&str; 3] = ["Auto", "https", "ssh"];

/// One of the two lists of chips.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum List {
    /// The accounts Add lists.
    Accounts,
    /// The repositories pinned.
    Pinned,
}

impl List {
    /// The list's row: its title and what it is.
    #[must_use]
    pub fn words(self) -> (&'static str, &'static str) {
        match self {
            List::Accounts => (ACCOUNTS, ACCOUNTS_ABOUT),
            List::Pinned => (PINNED, Field::Pinned.hint()),
        }
    }

    /// The name of its "+", to a screen reader and on hover.
    #[must_use]
    pub fn add_name(self) -> &'static str {
        match self {
            List::Accounts => "Add an account",
            List::Pinned => "Pin a repository",
        }
    }

    /// The hint in its field while it is empty.
    #[must_use]
    pub fn hint(self) -> &'static str {
        match self {
            List::Accounts => "Name or link",
            List::Pinned => "owner/name",
        }
    }

    /// The icon in its field.
    #[must_use]
    pub fn icon(self) -> Icon {
        match self {
            List::Accounts => Icon::User,
            List::Pinned => Icon::FolderGit2,
        }
    }

    /// Whether `text` is right for this list, as the core's setter reads it.
    fn valid(self, text: &str) -> bool {
        match self {
            List::Accounts => config::parse_owner_list(text).is_ok(),
            List::Pinned => config::parse_pinned_list(text).is_ok(),
        }
    }
}

/// What GitHub shows, as the core has it now.
#[derive(Clone, Debug)]
pub struct View {
    /// Who is signed in.
    pub signed_in: SignedIn,
    /// The accounts Add lists.
    pub owners: Vec<String>,
    /// The repositories pinned.
    pub pinned: Vec<RepoSpec>,
    /// How clones are fetched.
    pub protocol: Protocol,
    /// Whether every fetch saves the pull requests.
    pub pull_requests: bool,
}

impl View {
    /// What `repos` has.
    #[must_use]
    pub fn of(repos: &Repos) -> View {
        View {
            signed_in: repos.signed_in().clone(),
            owners: repos.owners.clone(),
            pinned: repos.pinned.clone(),
            protocol: repos.protocol,
            pull_requests: repos.pull_requests,
        }
    }

    /// The chips of `list`, in their words.
    #[must_use]
    pub fn chips(&self, list: List) -> Vec<String> {
        match list {
            List::Accounts => self.owners.clone(),
            List::Pinned => self.pinned.iter().map(RepoSpec::id).collect(),
        }
    }

    /// Which option of the choice is the core's.
    #[must_use]
    pub fn chosen(&self) -> usize {
        PROTOCOLS.iter().position(|protocol| *protocol == self.protocol).unwrap_or_default()
    }
}

/// A list's "+" and the field it turns into, kept between frames.
#[derive(Clone, Debug, Default)]
pub struct Adder {
    /// The field is shown in place of the "+".
    pub open: bool,
    /// What is typed in it.
    pub text: String,
    /// The core's sentence for what was typed, under the field until the text changes or it is put away.
    pub error: Option<String>,
    /// The field had the keyboard in the last frame.
    had_focus: bool,
    /// The "+" is to get the keyboard in the next frame (the field went after an add that worked).
    focus_add: bool,
}

impl Adder {
    /// Puts the field away: its text and its mistake go.
    fn put_away(&mut self) {
        *self = Adder { focus_add: self.focus_add, ..Adder::default() };
    }

    /// Whether something is typed in an open field.
    #[must_use]
    pub fn typed(&self) -> bool {
        self.open && !self.text.trim().is_empty()
    }
}

/// What GitHub keeps between frames: the two lists' fields.
#[derive(Clone, Debug, Default)]
pub struct State {
    /// The accounts' field.
    pub accounts: Adder,
    /// The pinned repositories' field.
    pub pinned: Adder,
}

impl State {
    /// The field of `list`.
    #[must_use]
    pub fn adder(&self, list: List) -> &Adder {
        match list {
            List::Accounts => &self.accounts,
            List::Pinned => &self.pinned,
        }
    }

    /// The field of `list`, to change.
    pub fn adder_mut(&mut self, list: List) -> &mut Adder {
        match list {
            List::Accounts => &mut self.accounts,
            List::Pinned => &mut self.pinned,
        }
    }
}

/// What a press or a key in GitHub asks of the core: each is one setter.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Asked {
    /// Add what was typed in the field of the list (`Repos::add_owner`, `Repos::add_pinned`).
    Add(List, String),
    /// Remove the chip at this place of the list (`Repos::remove_owner`, `Repos::remove_pinned`).
    Remove(List, usize),
    /// `Repos::set_protocol`.
    Protocol(Protocol),
    /// `Repos::set_pull_requests`.
    PullRequests(bool),
}

/// The id of the chip at `at` of `list` (its "x").
#[must_use]
pub fn chip_id(list: List, at: usize) -> Id {
    Id::unique(("github-chip", list, at))
}

/// The id of the "+" of `list`.
#[must_use]
pub fn add_id(list: List) -> Id {
    Id::unique(("github-add", list))
}

/// The id of the field of `list`.
#[must_use]
pub fn field_id(list: List) -> Id {
    Id::unique(("github-field", list))
}

/// The id of the choice's option at `at`.
#[must_use]
pub fn option_id(at: usize) -> Id {
    Id::unique(("github-protocol", at))
}

/// The id of the pull requests' switch.
#[must_use]
pub fn pulls_id() -> Id {
    Id::unique("github-pulls")
}

/// The controls Tab walks, in their order: each list's chips and its "+" (or its field), the choice's options, the
/// switch.
#[must_use]
pub fn ids(view: &View, state: &State) -> Vec<Id> {
    let mut ids = Vec::new();
    for list in [List::Accounts, List::Pinned] {
        ids.extend((0..view.chips(list).len()).map(|at| chip_id(list, at)));
        ids.push(if state.adder(list).open { field_id(list) } else { add_id(list) });
    }
    ids.extend((0..PROTOCOL_NAMES.len()).map(option_id));
    ids.push(pulls_id());
    ids
}

/// Where a list's chips and its "+" (or field) stand in its row's control.
#[derive(Clone, Debug, PartialEq)]
pub struct Flow {
    /// Each chip.
    pub chips: Vec<Rect>,
    /// The "+", or the field in its place.
    pub add: Rect,
}

/// Items of `widths` laid in lines no wider than `room`, [`CHIP_GAP`] apart, each line ending at the right: their
/// places from the top left of the box they need, and its size.
#[must_use]
pub fn flow(widths: &[f32], room: f32) -> (Vec<Rect>, Vec2) {
    let mut lines: Vec<Vec<f32>> = vec![Vec::new()];
    let mut used = 0.0;
    for &width in widths {
        let line = lines.last_mut().filter(|line| line.is_empty() || used + CHIP_GAP + width <= room);
        if let Some(line) = line {
            used += if line.is_empty() { width } else { CHIP_GAP + width };
            line.push(width);
        } else {
            lines.push(vec![width]);
            used = width;
        }
    }
    let line_width = |line: &Vec<f32>| line.iter().sum::<f32>() + CHIP_GAP * rows(line.len().saturating_sub(1));
    let box_width = lines.iter().map(line_width).fold(0.0, f32::max);
    let mut places = Vec::new();
    for (at, line) in lines.iter().enumerate() {
        let top = rows(at) * (CHIP_HEIGHT + CHIP_GAP);
        let mut left = box_width - line_width(line);
        for width in line {
            places.push(Rect::from_min_size(pos2(left, top), vec2(*width, CHIP_HEIGHT)));
            left += width + CHIP_GAP;
        }
    }
    let height = rows(lines.len()) * CHIP_HEIGHT + rows(lines.len().saturating_sub(1)) * CHIP_GAP;
    (places, vec2(box_width, height))
}

/// `count` as points' worth of rows or gaps.
fn rows(count: usize) -> f32 {
    f32::from(u16::try_from(count).unwrap_or(u16::MAX))
}

/// The sign-in panel, laid out.
#[derive(Clone, Debug)]
pub struct Panel {
    /// The whole panel.
    pub rect: Rect,
    /// Its round avatar.
    pub avatar: Rect,
    /// Its first line, in the medium face.
    pub headline: Arc<Galley>,
    /// The quiet line under it.
    pub line: Arc<Galley>,
    /// Where the words start.
    pub words: egui::Pos2,
    /// "Working" with its icon, at the right end, when signed in.
    pub state: Option<Rect>,
}

/// Where GitHub's parts are.
#[derive(Clone, Debug)]
pub struct Places {
    /// Who is signed in.
    pub panel: Panel,
    /// The four rows: Accounts, Pinned repos, How clones are fetched, Save pull requests.
    pub lines: [Line; 4],
    /// The accounts' chips and "+".
    pub accounts: Flow,
    /// The pinned repositories' chips and "+".
    pub pinned: Flow,
    /// The choice.
    pub choice: Rect,
    /// The switch (its hit area).
    pub switch: Rect,
    /// How tall all of it is, unscrolled.
    pub height: f32,
}

impl Places {
    /// The chips and "+" of `list`.
    #[must_use]
    pub fn flow(&self, list: List) -> &Flow {
        match list {
            List::Accounts => &self.accounts,
            List::Pinned => &self.pinned,
        }
    }

    /// Where the control `id` is, when it is one of GitHub's.
    #[must_use]
    pub fn control(&self, id: Id) -> Option<Rect> {
        for list in [List::Accounts, List::Pinned] {
            let flow = self.flow(list);
            if id == add_id(list) || id == field_id(list) {
                return Some(flow.add);
            }
            if let Some(rect) = flow.chips.iter().enumerate().find(|(at, _)| chip_id(list, *at) == id).map(|(_, rect)| *rect) {
                return Some(rect);
            }
        }
        if (0..PROTOCOL_NAMES.len()).any(|at| option_id(at) == id) || id == pulls_id() {
            return Some(if id == pulls_id() { self.switch } else { self.choice });
        }
        None
    }
}

/// The sign-in panel for `signed_in` across `width` from `(left, top)`.
fn panel(painter: &Painter, (left, top, width): (f32, f32, f32), signed_in: &SignedIn) -> Panel {
    let said = signed_in.words();
    let medium = font(TEXT, assets::medium_family());
    let state_width = if said.working { ICON + SIGNED_IN_STATE_GAP + widgets::width(painter, SIGNED_IN_WORKING, &medium) } else { 0.0 };
    let words_left = left + SIGNED_IN_PAD + AVATAR + SIGNED_IN_GAP;
    let words_right = left + width - SIGNED_IN_PAD - if said.working { state_width + SIGNED_IN_GAP } else { 0.0 };
    let room = (words_right - words_left).max(1.0);
    let headline = painter.layout(said.headline, medium, Color32::PLACEHOLDER, room);
    let line = rows::small_galley(painter, &said.line, room, Color32::PLACEHOLDER);
    let words_height = headline.size().y + SETTING_TEXT_GAP + line.size().y;
    let inner = words_height.max(AVATAR);
    let rect = Rect::from_min_size(pos2(left, top), vec2(width, inner + 2.0 * SIGNED_IN_PAD));
    let middle = rect.center().y;
    let avatar = Rect::from_center_size(pos2(left + SIGNED_IN_PAD + AVATAR / 2.0, middle), Vec2::splat(AVATAR));
    let words = pos2(words_left, middle - words_height / 2.0);
    let state =
        said.working.then(|| Rect::from_min_size(pos2(rect.right() - SIGNED_IN_PAD - state_width, middle - ICON / 2.0), vec2(state_width, ICON)));
    Panel { rect, avatar, headline, line, words, state }
}

/// Where GitHub's parts are in the detail's `content`, scrolled `scroll` points down, for `view` and `state`, laid out
/// with `painter`'s faces: the sign-in panel, then [`SETTINGS_DETAIL_GAP`] under it the four rows.
#[must_use]
pub fn places(painter: &Painter, content: Rect, scroll: f32, view: &View, state: &State) -> Places {
    let (left, width) = (content.left(), content.width());
    let top = content.top() - scroll;
    let panel = panel(painter, (left, top, width), &view.signed_in);
    let room = rows::control_room(width);
    let flow_of = |list: List| {
        let mut widths: Vec<f32> = view.chips(list).iter().map(|words| widgets::chip_width(painter, words).min(room)).collect();
        widths.push(if state.adder(list).open { CHIP_FIELD_WIDTH.min(room) } else { CHIP_HEIGHT });
        flow(&widths, room)
    };
    // A list's row from `y`: its line, and its chips and "+" placed in the line's control.
    let list_row = |list: List, y: f32| {
        let (places, size) = flow_of(list);
        let mistake = state.adder(list).error.as_deref().map(|error| (error, Color32::PLACEHOLDER));
        let line = rows::line(painter, (left, y, width), list.words(), size, mistake);
        let origin = line.control.min.to_vec2();
        let mut places: Vec<Rect> = places.into_iter().map(|place| place.translate(origin)).collect();
        let add = places.pop().unwrap_or(line.control);
        (line, Flow { chips: places, add })
    };
    let (accounts_line, accounts) = list_row(List::Accounts, panel.rect.bottom() + SETTINGS_DETAIL_GAP);
    let (pinned_line, pinned) = list_row(List::Pinned, accounts_line.rect.bottom());
    let choice_size = vec2(widgets::choice_width(painter, &PROTOCOL_NAMES), crate::theme::CHOICE_HEIGHT);
    let choice_line = rows::line(painter, (left, pinned_line.rect.bottom(), width), (PROTOCOL, PROTOCOL_ABOUT), choice_size, None);
    let switch_size = Vec2::from(SWITCH) + Vec2::splat(2.0 * crate::theme::APPEARANCE_SWITCH_ROOM);
    let pulls_line = rows::line(painter, (left, choice_line.rect.bottom(), width), (PULLS, PULLS_ABOUT), switch_size, None);
    let (choice, switch, height) = (choice_line.control, pulls_line.control, pulls_line.rect.bottom() - top);
    Places { panel, lines: [accounts_line, pinned_line, choice_line, pulls_line], accounts, pinned, choice, switch, height }
}

/// How far GitHub scrolls at most in the detail's `content`: what does not fit.
#[must_use]
pub fn most_scroll(painter: &Painter, content: Rect, view: &View, state: &State) -> f32 {
    (places(painter, content, 0.0, view, state).height - content.height()).max(0.0)
}

/// Before GitHub is drawn, after the controls' Tab walk: Enter and Esc in a field (and a field that lost the
/// keyboard: [`field_keys`]), Left and Right among the choice's options, the wheel over `view_rect` (the detail's room)
/// and a control given the keyboard out of view move `scroll`, kept within what does not fit of `content`. Gives the
/// places at the new scroll, and what the fields asked for.
pub(super) fn steer(ui: &Ui, content: Rect, view_rect: Rect, view: &View, state: &mut State, scroll: &mut f32) -> (Places, Vec<Asked>) {
    let mut asked = Vec::new();
    for list in [List::Accounts, List::Pinned] {
        field_keys(ui, list, state.adder_mut(list), &mut asked);
    }
    let options: Vec<Id> = (0..PROTOCOL_NAMES.len()).map(option_id).collect();
    rows::arrows(ui, &options);
    let painter = ui.painter();
    let most = most_scroll(painter, content, view, state);
    let focused = ui.memory(egui::Memory::focused);
    rows::steer(ui, view_rect, most, scroll, |scroll| focused.and_then(|id| places(painter, content, scroll, view, state).control(id)));
    (places(painter, content, *scroll, view, state), asked)
}

/// Draws the sign-in panel `panel` for `signed_in`.
fn draw_panel(painter: &Painter, panel: &Panel, signed_in: &SignedIn, palette: Palette) {
    painter.rect_filled(panel.rect, SIGNED_IN_RADIUS, palette.field);
    painter.circle_filled(panel.avatar.center(), AVATAR / 2.0, palette.selection);
    match (signed_in.initials(), signed_in) {
        (Some(initials), _) => {
            painter.text(panel.avatar.center(), Align2::CENTER_CENTER, initials, font(TEXT, assets::medium_family()), palette.on_glass);
        }
        (None, SignedIn::Failed { .. }) => draw_icon(painter, panel.avatar.center(), Icon::CircleAlert, ICON, palette.on_glass),
        (None, _) => draw_icon(painter, panel.avatar.center(), Icon::User, ICON, palette.on_glass),
    }
    painter.galley(panel.words, panel.headline.clone(), palette.on_glass);
    painter.galley(pos2(panel.words.x, panel.words.y + panel.headline.size().y + SETTING_TEXT_GAP), panel.line.clone(), palette.quiet_small);
    if let Some(state) = panel.state {
        draw_icon(painter, pos2(state.left() + ICON / 2.0, state.center().y), Icon::CircleCheck, ICON, palette.on_glass);
        let at = pos2(state.left() + ICON + SIGNED_IN_STATE_GAP, state.center().y);
        painter.text(at, Align2::LEFT_CENTER, SIGNED_IN_WORKING, font(TEXT, assets::medium_family()), palette.on_glass);
    }
}

/// Takes Enter and Esc from this frame's input while `list`'s field has the keyboard (before the field sees them): Enter
/// asks to add what is typed; Esc puts the field away, drops what is typed, and gives the keyboard to the "+". Esc does
/// so also while the field is open without the keyboard (it kept its text when the window lost its focus): taken
/// before Settings sees it, it does not close Settings. Then, when the field had the keyboard and lost it (Tab, a click
/// elsewhere), asks to add what is typed as Enter does.
fn field_keys(ui: &Ui, list: List, adder: &mut Adder, asked: &mut Vec<Asked>) {
    let has = ui.memory(|memory| memory.has_focus(field_id(list)));
    if (has || adder.open) && rows::take_key(ui, Key::Escape) {
        adder.put_away();
        ui.memory_mut(|memory| memory.request_focus(add_id(list)));
        return;
    }
    // Enter is the field's also when a Tab in the same frame moved the keyboard on: it presses nothing else then.
    let enter = (has || adder.had_focus) && rows::take_key(ui, Key::Enter);
    if enter || (adder.open && adder.had_focus && !has) {
        asked.push(Asked::Add(list, adder.text.clone()));
    }
    adder.had_focus = has;
}

/// Draws a list's chips and its "+" or field at `flow`; asks for what a person did.
fn draw_list(ui: &mut Ui, flow: &Flow, list: List, words: &[String], adder: &mut Adder, palette: Palette, asked: &mut Vec<Asked>) {
    for (at, (rect, words)) in flow.chips.iter().zip(words).enumerate() {
        if widgets::chip(ui, *rect, words, palette, chip_id(list, at)) {
            asked.push(Asked::Remove(list, at));
        }
    }
    if adder.open {
        let radius = DIALOG_FIELD_RADIUS.min(flow.add.height() / 2.0);
        ui.painter().rect_filled(flow.add, radius, palette.field);
        let edge = egui::Stroke::new(HAIRLINE, palette.on_glass.gamma_multiply(FIELD_EDGE_OPACITY));
        ui.painter().rect_stroke(flow.add, radius, edge, egui::StrokeKind::Inside);
        let before = adder.text.clone();
        // Esc stays with the field (egui's own Esc would take the keyboard away first): `field_keys` puts it away.
        widgets::field_keeping(ui, flow.add, &mut adder.text, list.hint(), list.icon(), palette, field_id(list), true);
        if adder.text != before {
            adder.error = None;
        }
    } else {
        if std::mem::take(&mut adder.focus_add) {
            ui.memory_mut(|memory| memory.request_focus(add_id(list)));
        }
        if widgets::round_button(ui, flow.add, Icon::Plus, list.add_name(), palette, add_id(list)) {
            *adder = Adder { open: true, ..Adder::default() };
            ui.memory_mut(|memory| memory.request_focus(field_id(list)));
        }
    }
}

/// Draws GitHub in `ui` (the detail's room) at `places`, for `view`, with what `state` keeps. Gives what a person asked
/// for, in order.
pub(super) fn show(ui: &mut Ui, places: &Places, view: &View, state: &mut State, palette: Palette) -> Vec<Asked> {
    let mut asked = Vec::new();
    let painter = ui.painter().clone();
    draw_panel(&painter, &places.panel, &view.signed_in, palette);
    for (at, line) in places.lines.iter().enumerate() {
        line.draw(&painter, palette, at + 1 == places.lines.len());
    }
    for list in [List::Accounts, List::Pinned] {
        draw_list(ui, places.flow(list), list, &view.chips(list), state.adder_mut(list), palette, &mut asked);
    }
    let ids: Vec<Id> = (0..PROTOCOL_NAMES.len()).map(option_id).collect();
    if let Some(at) = widgets::choice(ui, places.choice, &PROTOCOL_NAMES, view.chosen(), palette, &ids) {
        asked.push(Asked::Protocol(PROTOCOLS[at]));
    }
    if widgets::switch(ui, places.switch, (view.pull_requests, PULLS), palette, pulls_id()) {
        asked.push(Asked::PullRequests(!view.pull_requests));
    }
    asked
}

/// Does what `asked` asks of `repos`, once: an add that worked puts its field away (the "+" gets the keyboard back),
/// one that did not keeps the core's sentence under the field; the pull requests turned on say on the status line that
/// they are saved with the next fetch.
///
/// # Errors
/// The core's sentence when a removal, the choice or the switch could not be saved; the core then still has the old
/// value.
pub(super) fn apply(asked: Asked, repos: &mut Repos, state: &mut State) -> Result<(), String> {
    match asked {
        Asked::Add(list, text) => {
            let adder = state.adder_mut(list);
            let done = match list {
                List::Accounts => repos.add_owner(&text),
                List::Pinned => repos.add_pinned(&text),
            };
            match done {
                Ok(()) => {
                    // Added by Enter, the "+" gets the keyboard back; added because the field lost it, it stays where it went.
                    let had = adder.had_focus;
                    adder.put_away();
                    adder.focus_add = had;
                }
                Err(error) => adder.error = Some(error),
            }
            Ok(())
        }
        Asked::Remove(List::Accounts, at) => match repos.owners.get(at).cloned() {
            Some(name) => repos.remove_owner(&name),
            None => Ok(()),
        },
        Asked::Remove(List::Pinned, at) => match repos.pinned.get(at).cloned() {
            Some(spec) => repos.remove_pinned(&spec),
            None => Ok(()),
        },
        Asked::Protocol(protocol) => repos.set_protocol(protocol),
        Asked::PullRequests(on) => {
            repos.set_pull_requests(on)?;
            if on {
                repos.say(PULLS_NEXT_FETCH, false);
            }
            Ok(())
        }
    }
}

/// What the fields hold when GitHub is no longer shown (Settings closed, another category, a dialog of the core's took
/// the overlay): what is right is added, what is not is dropped, and the fields are put away. A right one the core
/// could not write is said on the status line, in the core's words. (When the window loses its focus, nothing is
/// settled: [`window_left`].)
pub(super) fn settle(state: &mut State, repos: &mut Repos) {
    for list in [List::Accounts, List::Pinned] {
        let adder = state.adder_mut(list);
        if adder.typed() && list.valid(&adder.text) {
            let written = match list {
                List::Accounts => repos.add_owner(&adder.text),
                List::Pinned => repos.add_pinned(&adder.text),
            };
            if let Err(error) = written {
                repos.say(error, true);
            }
        }
        if adder.open {
            adder.put_away();
        }
        adder.focus_add = false;
    }
}

/// The window lost its focus: the fields keep their text and their mistakes and save nothing; they only give up the
/// keyboard (the caller takes it), and their losing it is not taken for moving on.
pub(super) fn window_left(state: &mut State) {
    state.accounts.had_focus = false;
    state.pinned.had_focus = false;
}

/// Whether a field of GitHub is open.
#[must_use]
pub fn editing(state: &State) -> bool {
    state.accounts.open || state.pinned.open
}
