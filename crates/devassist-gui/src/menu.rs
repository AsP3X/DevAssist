//! The row's menu: what can be done to the chosen repositories (the ticked ones, else the highlighted one), opened
//! by a row's "…" or by Enter on a row (`repos_screen`), drawn on the overlay ([`crate::overlay`]) while the core's
//! mode is `Mode::Menu`, through the same bridge as the dialogs (`dialogs::Which::Menu`).
//!
//! It shows the lines the core's menu lists, in its order (`Menu::items`: "Show the forks" only for one repository
//! whose forks are cloned), in the core's words and with the core's keys (`MenuItem::label`, `MenuItem::key`, and the
//! core's `Menu::label` for the forks' line, "Clone the forks" or "Update the forks"), in the drawing's blocks set
//! apart by rules: the work on the repositories, the forks' lines (the rule before the first of them shown), Migrate,
//! Remove. It is as tall as its lines and rules ([`height`]), and its place follows that height; it is the theme's
//! width, or as wide as its longest line needs ([`width`]). A letter of a line it does not list does nothing. A menu
//! has a shield but no scrim; a click outside
//! it or Esc closes it, and the click goes no further. It is not walked with Tab: as in the terminal app, Up and Down
//! (and `k` and `j`) move the highlight and stop at the ends, Home and End go to them, Enter runs the highlighted
//! line, a line's letter runs that line, and `q` closes. The pointer, when it moves over a line, highlights it, so
//! the mouse and the keys never show two highlights; a pointer that only rests where the menu opens chooses nothing.
//! A line that opens a dialog (Update, Move to a group, Remove, the forks' runs) hands the overlay over to it in the
//! next frame, and the key or click that chose the line does nothing in it (`overlay::open`, `overlay::fresh_click`).
//! "Show the forks" closes the menu and the forks screen takes the table's place in the next frame; the press that
//! chose it does nothing there (`overlay::settle`, `overlay::stale_click`).
//!
//! Migrate, set apart by a rule as Remove is, ends with a chevron: Enter, Right, its letter or a click opens the
//! core's Migrate menu at once (`Repos::run_menu`), and so does the pointer that moves onto its line and rests there
//! for `theme::SUBMENU_INTENT`. Moving on the line does not start the wait again; once the side menu has opened, or
//! closed with the pointer on the line, the pointer must leave the line and come back for another rest. The window
//! draws the Migrate menu as a side menu, a second glass pane of the same overlay beside the menu (`overlay::submenu_rect`, `overlay::want_submenu`), with the core's two lines in its
//! words and keys (`MigrateItem`). The side menu follows the core's state (`Repos::migrate_highlight`): the window
//! keeps none of its own. While it is open, Migrate keeps the selection's fill; Up and Down (`k`, `j`, Home, End)
//! move in it and stop at its ends, Right does nothing, Left, Esc or `q` close it and the menu stays, a click on
//! Migrate closes it too, and the menu's letters do nothing; Enter, a line's letter or a click runs the line
//! (`Repos::run_migrate`), whose dialog the bridge opens in the next frame. The pointer moving over another line of
//! the menu closes the side menu and highlights that line, unless it is on its way to the side menu: inside the
//! triangle from where it left Migrate's line to the side menu's near edge (`overlay::aiming`), coming nearer the side
//! menu at least every `theme::SUBMENU_GRACE`. On that way no line it passes over is highlighted or shows its words,
//! though a click there runs that line as ever; when it has come no nearer for that long, the side menu closes and the
//! line under it is highlighted. Both waits ask for the frame they end in, on egui's clock, with motion on or off
//! ([`steer`]). It is drawn only in a frame whose bake placed its glass,
//! and never in a frame that closes it; the key or click that opened it does nothing in it
//! (`overlay::open_submenu`).
//!
//! A fork's menu is the small menu a right click on a fork's row opens on the forks screen (`crate::forks_screen`),
//! drawn here while the core's mode is `Mode::ForkMenu` ([`fork_show`], `dialogs::Which::ForkMenu`): the core's lines
//! for that fork (`Repos::fork_menu`), the buttons its row has, in the core's words (`ForkMenuLine::words`) with the
//! icons of those buttons and no key. Its corner stands at the pointer ([`fork_plan`], `overlay::menu_rect_at`) and it
//! is as large as its lines need. Its lines are drawn as the row menu's are, and the same keys move in it, run its
//! highlighted line and close it (it has no letters); a click outside it, or a right click there, closes it as it
//! closes the row menu.

use std::time::Duration;

use devassist_core::repos::forks::ForkMenuLine;
use devassist_core::repos::state::{Menu, MenuItem, MigrateItem, Repos};
use egui::{Align2, Color32, Event, FontFamily, FontId, Id, Key, Painter, Pos2, Rect, Response, Sense, Ui, Vec2, pos2, vec2};

use crate::assets::Icon;
use crate::baker::Drawn;
use crate::overlay;
use crate::theme::{
    DIALOG_MARGIN, HAIRLINE, ICON, KEY_TEXT, MENU_CHEVRON, MENU_KEY_WIDTH, MENU_LINE, MENU_LINE_OPACITY, MENU_PAD, MENU_ROW, MENU_ROW_GAP,
    MENU_ROW_PAD, MENU_ROW_RADIUS, MENU_WIDTH, Palette, SUBMENU_GRACE, SUBMENU_INTENT, SUBMENU_WIDTH, TEXT,
};
use crate::widgets::{self, draw_icon, font};

/// The drawing's icon of `item`'s line.
fn icon(item: MenuItem) -> Icon {
    match item {
        MenuItem::Update => Icon::ArrowDownToLine,
        MenuItem::Open => Icon::FolderOpen,
        MenuItem::Github => Icon::ExternalLink,
        MenuItem::Group => Icon::Group,
        MenuItem::CopyPath => Icon::Copy,
        MenuItem::Watch => Icon::Eye,
        MenuItem::PullRequests => Icon::GitPullRequest,
        MenuItem::ShowForks => Icon::GitFork,
        MenuItem::Forks => Icon::CopyPlus,
        MenuItem::AllForks => Icon::RefreshCw,
        MenuItem::Migrate => Icon::Truck,
        MenuItem::Remove => Icon::Trash2,
    }
}

/// The drawing's icon of each line of the side menu, in the order of the core's `MigrateItem::ALL`.
const SIDE_ICONS: [Icon; MigrateItem::ALL.len()] = [Icon::FolderOutput, Icon::CloudUpload];

/// The sign the core ends the words of a line that opens a submenu with; the window draws the drawing's chevron
/// instead.
const OPENS: char = '▸';

/// The lines the window's menu shows for `repos`, in order: the lines the core's open menu lists (`Menu::items`: "Show
/// the forks" only for one repository whose forks are cloned); none while it is closed.
#[must_use]
pub fn shown(repos: &Repos) -> Vec<MenuItem> {
    repos.menu.as_ref().map_or_else(Vec::new, Menu::items)
}

/// The words of `item`'s line, for one repository or for several: the core's, without the sign it ends Migrate's
/// with ([`OPENS`]); the forks' line in the words of the core's `menu` while it is open ("Update the forks" once every
/// chosen repository has them).
fn words(item: MenuItem, many: bool, menu: Option<&Menu>) -> &'static str {
    let label = match menu {
        Some(menu) if item == MenuItem::Forks => menu.label(item),
        _ => item.label(many),
    };
    label.trim_end_matches(OPENS).trim_end()
}

/// The room `item`'s line takes beside its words: the row's padding at both ends, the icon and the gap after it, the
/// gap before the key and the key, and for a line that opens the side menu its chevron and the gap before it.
fn beside_words(item: MenuItem) -> f32 {
    let chevron = if opens_side(item) { MENU_CHEVRON + MENU_ROW_GAP } else { 0.0 };
    2.0 * MENU_ROW_PAD + ICON + 2.0 * MENU_ROW_GAP + MENU_KEY_WIDTH + chevron
}

/// How wide the menu is whose lines' words are as wide as `lines` says: the theme's [`MENU_WIDTH`], or, when a line's
/// words, icon and key need more, as wide as the longest needs (in whole points), its pane's padding included; never
/// wider than `most` ([`widest`]): a line whose words need more is cut with an ellipsis there, all of its words on
/// hover ([`cut_words`]).
fn width(lines: &[(MenuItem, f32)], most: f32) -> f32 {
    lines.iter().map(|(item, words)| 2.0 * MENU_PAD + beside_words(*item) + words.ceil()).fold(MENU_WIDTH, f32::max).min(most)
}

/// The widest a menu may be in `window`: the window's width inside the margin a menu keeps from its edges
/// (`overlay::menu_rect`).
fn widest(window: Rect) -> f32 {
    (window.width() - 2.0 * DIALOG_MARGIN).max(0.0)
}

/// How wide the menu of `repos` is in `window`, its lines' words (for its chosen repositories) measured with
/// `painter`'s faces.
pub(crate) fn pane_width(painter: &Painter, repos: &Repos, window: Rect) -> f32 {
    let words_font = font(TEXT, FontFamily::Proportional);
    let many = repos.chosen().len() > 1;
    let lines: Vec<(MenuItem, f32)> =
        shown(repos).into_iter().map(|item| (item, widgets::width(painter, words(item, many, repos.menu.as_ref()), &words_font))).collect();
    width(&lines, widest(window))
}

/// The room the words of `item`'s line at `row` have: from after its icon to the gap before its key.
fn words_room(row: Rect, item: MenuItem) -> f32 {
    let left = row.left() + MENU_ROW_PAD + ICON + MENU_ROW_GAP;
    key_right(row, item) - MENU_KEY_WIDTH - MENU_ROW_GAP - left
}

/// The words `words` of `item`'s line at `row` as they are drawn when they do not fit its room ([`words_room`]): cut
/// with an ellipsis; `None` when they are drawn whole.
fn cut_words(ui: &Ui, row: Rect, item: MenuItem, words: &str) -> Option<String> {
    let said = widgets::ellipsis(words, &font(TEXT, FontFamily::Proportional), words_room(row, item), ui);
    (said != words).then_some(said)
}

/// Runs `item`, a line that opens no side menu, for `repos`'s chosen repositories, as the core's `Repos::run_menu`
/// does: the menu closes, the ticks stay, and the line's work is asked for; a line the menu does not list does
/// nothing. "Show the forks" opens them with `Repos::open_forks_plain`, whose notice for forks that are not cloned
/// (gone since the menu opened) names no key of the terminal's.
fn run(repos: &mut Repos, item: MenuItem) {
    if item == MenuItem::ShowForks && shown(repos).contains(&item) {
        repos.close_menu();
        repos.open_forks_plain();
    } else {
        repos.run_menu(item);
    }
}

/// Whether `item`'s line is one of the forks' block.
fn of_forks(item: MenuItem) -> bool {
    matches!(item, MenuItem::ShowForks | MenuItem::Forks | MenuItem::AllForks)
}

/// Whether a rule stands between the line `index` of `lines` and the one before it: the forks' block (before the first
/// of its lines that is shown), Migrate and Remove are set apart, as the drawing sets them.
fn rule_before(lines: &[MenuItem], index: usize) -> bool {
    let before = index.checked_sub(1).and_then(|before| lines.get(before)).copied();
    match lines.get(index).copied() {
        Some(MenuItem::Migrate | MenuItem::Remove) => true,
        Some(item) if of_forks(item) => before.is_some_and(|before| !of_forks(before)),
        _ => false,
    }
}

/// Whether `item`'s line opens the side menu, and ends with a chevron.
fn opens_side(item: MenuItem) -> bool {
    item == MenuItem::Migrate
}

/// The place of the line that opens the side menu among `lines`.
fn side_line(lines: &[MenuItem]) -> usize {
    lines.iter().position(|item| opens_side(*item)).unwrap_or(0)
}

/// How tall the menu of `lines` is: its lines, the rules between its blocks, and the room above and below them.
fn height(lines: &[MenuItem]) -> f32 {
    let rules = (0..lines.len()).filter(|index| rule_before(lines, *index)).count();
    2.0 * MENU_PAD + line_count(lines.len()) * MENU_ROW + line_count(rules) * MENU_LINE
}

/// How tall the side menu is: its lines, and the room above and below them.
fn side_height() -> f32 {
    2.0 * MENU_PAD + MigrateItem::ALL.iter().map(|_| MENU_ROW).sum::<f32>()
}

/// Where the menu stands.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Places {
    /// Its pane.
    pub pane: Rect,
    /// The side menu's pane, when the core's Migrate menu was open as the frame was placed: its glass is baked there.
    pub side: Option<Rect>,
    /// The point it opened from: the centre of the row's button. It grows from its corner nearest it
    /// (`overlay::menu_origin`).
    pub from: Pos2,
}

impl Places {
    /// The strip between the menu's pane and its side menu's, over the side menu's height (`theme::SUBMENU_GAP` wide):
    /// part of the overlay, so a click or the pointer there changes nothing. None without a side menu, or when the
    /// side menu lies over the menu (a window too narrow for it at either side).
    #[must_use]
    pub fn gap(&self) -> Option<Rect> {
        let side = self.side?;
        let (left, right) = if side.right() <= self.pane.left() {
            (side.right(), self.pane.left())
        } else if side.left() >= self.pane.right() {
            (self.pane.right(), side.left())
        } else {
            return None;
        };
        Some(Rect::from_min_max(pos2(left, side.top()), pos2(right, side.bottom())))
    }

    /// The room both panes take, where the overlay's controls are.
    #[must_use]
    pub fn whole(&self) -> Rect {
        self.side.map_or(self.pane, |side| self.pane.union(side))
    }
}

/// What the open menu stands at, as the screen keeps it with the menu's row.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Anchor {
    /// Under the row's "…" (a click on it, Enter), which it follows as the list moves.
    Dots,
    /// With its corner at this point, where a right click on the row was let go: it stays there while it is open,
    /// also when the list moves under it.
    Point(Pos2),
}

/// Where the menu of `repos` stands in `window` for its row's "…" at `dots` and its `anchor` ([`place`],
/// [`place_at`]), as wide as its lines need, measured with `painter`'s faces ([`pane_width`]), as tall as the lines
/// its core's menu lists ([`shown`]), with its side menu while the core's Migrate menu is open.
#[must_use]
pub fn plan(painter: &Painter, window: Rect, (dots, anchor): (Rect, Anchor), repos: &Repos) -> Places {
    let (side, width, lines) = (repos.migrate_highlight().is_some(), pane_width(painter, repos, window), shown(repos));
    match anchor {
        Anchor::Dots => place(window, dots, (side, width), &lines),
        Anchor::Point(point) => place_at(window, point, (side, width), &lines),
    }
}

/// Where a menu of `lines`, `width` wide, stands in `window` for the button at `anchor`: under it, its right edge on
/// the button's (`overlay::menu_rect`); with `side`, the side menu beside it, level with Migrate
/// (`overlay::submenu_rect`).
fn place(window: Rect, anchor: Rect, (side, width): (bool, f32), lines: &[MenuItem]) -> Places {
    beside(window, overlay::menu_rect(anchor, vec2(width, height(lines)), window), anchor.center(), side, lines)
}

/// Where a menu of `lines`, `width` wide, stands in `window` for a right click let go at `point`: its corner on the
/// point (`overlay::menu_rect_at`); with `side`, the side menu beside it as [`place`] puts it.
fn place_at(window: Rect, point: Pos2, (side, width): (bool, f32), lines: &[MenuItem]) -> Places {
    beside(window, overlay::menu_rect_at(point, vec2(width, height(lines)), window), point, side, lines)
}

/// The places of the menu of `lines` with its pane at `pane`, opened from `from`: with `side`, the side menu beside
/// it, level with Migrate (`overlay::submenu_rect`), wherever the pane stands.
fn beside(window: Rect, pane: Rect, from: Pos2, side: bool, lines: &[MenuItem]) -> Places {
    let migrate = layout(pane, lines).0.get(side_line(lines)).copied().filter(|_| side);
    let side = migrate.map(|line| overlay::submenu_rect(pane, line, vec2(SUBMENU_WIDTH, side_height()), window));
    Places { pane, side, from }
}

/// A right click outside the open menu, which closed it: the pass it came in and where it was let go.
#[derive(Clone, Copy, Debug)]
struct RightClick {
    pass: u64,
    at: Pos2,
}

/// Where egui keeps the [`RightClick`].
fn right_click_id() -> Id {
    Id::unique("menu-right-click")
}

/// Where a right click outside the open menu was let go, when it closed the menu in the last frame or this one; taken
/// once. The screen opens the menu of the repository's row there, if one is, as a right click on that row with no
/// menu open does: so a right click on another row moves the menu there in one click, and anywhere else only closes
/// it.
#[must_use]
pub fn take_right_click(ctx: &egui::Context) -> Option<Pos2> {
    let now = ctx.cumulative_pass_nr();
    let kept = ctx.data(|data| data.get_temp::<RightClick>(right_click_id()));
    ctx.data_mut(|data| data.remove::<RightClick>(right_click_id()));
    kept.filter(|click| click.pass + 1 >= now).map(|click| click.at)
}

/// Keeps where a right click outside an open menu, `right`, was let go, for the screen ([`take_right_click`]).
fn keep_right_click(ctx: &egui::Context, right: Option<Pos2>) {
    if let Some(at) = right {
        let pass = ctx.cumulative_pass_nr();
        ctx.data_mut(|data| data.insert_temp(right_click_id(), RightClick { pass, at }));
    }
}

/// The places of the menu's `lines` in its pane at `pane`, in their order, and the places of the rules between them.
fn layout(pane: Rect, lines: &[MenuItem]) -> (Vec<Rect>, Vec<Rect>) {
    let inside = pane.shrink(MENU_PAD);
    let mut top = inside.top();
    let mut rules = Vec::new();
    let rows = (0..lines.len())
        .map(|index| {
            if rule_before(lines, index) {
                let y = top + MENU_LINE / 2.0;
                rules.push(Rect::from_min_max(
                    pos2(inside.left() + MENU_ROW_PAD, y - HAIRLINE / 2.0),
                    pos2(inside.right() - MENU_ROW_PAD, y + HAIRLINE / 2.0),
                ));
                top += MENU_LINE;
            }
            let row = Rect::from_min_size(pos2(inside.left(), top), vec2(inside.width(), MENU_ROW));
            top = row.bottom();
            row
        })
        .collect();
    (rows, rules)
}

/// The lines of the side menu in its pane at `pane`, in the order of the core's `MigrateItem::ALL`.
fn side_layout(pane: Rect) -> Vec<Rect> {
    let inside = pane.shrink(MENU_PAD);
    let mut top = inside.top();
    MigrateItem::ALL
        .iter()
        .map(|_| {
            let row = Rect::from_min_size(pos2(inside.left(), top), vec2(inside.width(), MENU_ROW));
            top = row.bottom();
            row
        })
        .collect()
}

/// The demo's repositories with the menu open as `--show menu` opens it (on api and web).
#[cfg(test)]
fn demo_menu() -> Repos {
    let mut repos = crate::demo::repos();
    crate::demo::show(&mut repos, "menu").unwrap_or_default();
    repos
}

/// The lines of the demo's menu (on api and web, as `--show menu` opens it): for the tests that place a menu.
#[cfg(test)]
pub(crate) fn demo_lines() -> Vec<MenuItem> {
    shown(&demo_menu())
}

/// The size of the demo's menu (on api and web, as `--show menu` opens it), its words measured with the window's faces:
/// for the tests that place a menu.
#[cfg(test)]
pub(crate) fn demo_size() -> Vec2 {
    let repos = demo_menu();
    let ctx = crate::widgets::tests::context();
    let mut width = 0.0;
    let window = Rect::from_min_size(Pos2::ZERO, vec2(1440.0, 900.0));
    let input = egui::RawInput { screen_rect: Some(window), ..Default::default() };
    ctx.run_ui(input, |ui| width = pane_width(ui.painter(), &repos, window)).drop_without_applying_deltas();
    vec2(width, height(&shown(&repos)))
}

/// The place of Migrate's line, which the side menu stands level with, in the pane at `pane` of the menu of `lines`:
/// for the tests that place a side menu.
#[cfg(test)]
pub(crate) fn migrate_line_rect(pane: Rect, lines: &[MenuItem]) -> Rect {
    layout(pane, lines).0[side_line(lines)]
}

/// The places of the menu's `lines` in its pane at `pane`, in their order: for the tests that press them.
#[cfg(test)]
pub(crate) fn line_rects(pane: Rect, lines: &[MenuItem]) -> Vec<Rect> {
    layout(pane, lines).0
}

/// The place of `item`'s line in the pane at `pane` of the menu of `lines`: for the tests that press it.
///
/// # Panics
/// When `lines` has no `item`.
#[cfg(test)]
pub(crate) fn line_rect(pane: Rect, lines: &[MenuItem], item: MenuItem) -> Rect {
    let index = lines.iter().position(|shown| *shown == item).unwrap_or_else(|| panic!("the menu has no {item:?}"));
    line_rects(pane, lines)[index]
}

/// The places of the side menu's lines in its pane at `pane`, in the order of the core's `MigrateItem::ALL`: for the
/// tests that press them.
#[cfg(test)]
pub(crate) fn side_line_rects(pane: Rect) -> Vec<Rect> {
    side_layout(pane)
}

/// What a key asks of the open menu or side menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ask<T> {
    /// Close it.
    Close,
    /// Move the highlight one line up (`true`) or down.
    Step(bool),
    /// Highlight the first line (`true`) or the last.
    End(bool),
    /// Run the highlighted line.
    Highlighted,
    /// Go back out (Left).
    Back,
    /// Go into the highlighted line's side menu (Right).
    Into,
    /// Run this line.
    Run(T),
}

/// What the keys among `events` ask of the menu, in order, as the terminal app's menu reads them, `letter` giving the
/// line a typed letter runs. Letters are read from the typed text, so they follow the keyboard's layout; a letter of
/// no line is none.
fn asks<T>(events: &[Event], letter: impl Fn(char) -> Option<T>) -> Vec<Ask<T>> {
    let mut asks = Vec::new();
    for event in events {
        match event {
            Event::Key { key, pressed: true, modifiers, .. } if !modifiers.any() => asks.extend(match key {
                Key::Escape => Some(Ask::Close),
                Key::ArrowUp => Some(Ask::Step(true)),
                Key::ArrowDown => Some(Ask::Step(false)),
                Key::Home => Some(Ask::End(true)),
                Key::End => Some(Ask::End(false)),
                Key::Enter => Some(Ask::Highlighted),
                Key::ArrowLeft => Some(Ask::Back),
                Key::ArrowRight => Some(Ask::Into),
                _ => None,
            }),
            Event::Text(text) => {
                for typed in text.chars().map(|typed| typed.to_ascii_lowercase()) {
                    asks.extend(match typed {
                        'q' => Some(Ask::Close),
                        'k' => Some(Ask::Step(true)),
                        'j' => Some(Ask::Step(false)),
                        _ => letter(typed).map(Ask::Run),
                    });
                }
            }
            _ => {}
        }
    }
    asks
}

/// The line of the core's open `menu` whose letter is `typed`: of the lines it lists only (`Menu::item_by_key`).
fn menu_letter(menu: Option<&Menu>, typed: char) -> Option<MenuItem> {
    menu.and_then(|menu| menu.item_by_key(typed))
}

/// The line of the side menu whose letter is `typed`.
fn side_letter(typed: char) -> Option<MigrateItem> {
    MigrateItem::ALL.into_iter().find(|item| item.key() == typed)
}

/// The highlighted line of `lines` after `ask`, from the line at `at`: one up or down, stopping at the ends; the
/// first or the last. From no line, a step goes to the first. With no line at all, none is highlighted.
fn moved<T>(at: Option<usize>, ask: Ask<T>, lines: usize) -> Option<usize> {
    let last = lines.checked_sub(1)?;
    Some(match (ask, at) {
        (Ask::Step(true), Some(at)) => at.saturating_sub(1),
        (Ask::Step(false), Some(at)) => (at + 1).min(last),
        (Ask::Step(_) | Ask::End(true), _) => 0,
        (Ask::End(false), _) => last,
        (Ask::Close | Ask::Highlighted | Ask::Back | Ask::Into | Ask::Run(_), _) => return at,
    })
}

/// The place among `lines` of the line the core highlights; none while the menu is closed.
fn highlighted(repos: &Repos, lines: &[MenuItem]) -> Option<usize> {
    repos.menu_highlight().and_then(|item| lines.iter().position(|shown| *shown == item))
}

/// The id of the menu's line `index`.
fn row_id(index: usize) -> Id {
    Id::unique(("menu-row", index))
}

/// The id of the side menu's line `index`.
fn side_row_id(index: usize) -> Id {
    Id::unique(("submenu-row", index))
}

/// How the pointer rests on the line that opens the side menu while the side menu is closed.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Rest {
    /// Not on the line, or on it without having moved there.
    #[default]
    Away,
    /// On the line since this time on egui's clock, when it moved there, without leaving it since.
    Since(f64),
    /// On the line, and done with: the side menu opened, or closed while the pointer was on the line. It opens by a
    /// rest again only once the pointer has left the line and come back.
    Spent,
}

/// What the menu keeps of the pointer from one frame to the next for its side menu: the rest that opens it and the
/// aim that keeps it open on the pointer's way to it ([`steer`]).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Intent {
    /// The pass it was kept in: one kept before the last pass is a closed menu's, forgotten.
    pass: u64,
    /// The pointer's rest on the line that opens the side menu.
    rest: Rest,
    /// While the side menu is open: the last point the pointer was seen at on the line that opens it, where it left
    /// the line ([`overlay::aiming`]).
    left_at: Option<Pos2>,
    /// On the way from there: how near the side menu the pointer has come, and when (on egui's clock) it last came
    /// nearer.
    aim: Option<(f32, f64)>,
}

/// Where egui keeps the [`Intent`].
fn intent_id() -> Id {
    Id::unique("menu-intent")
}

/// Where the pointer is in a frame, for the side menu's rest and aim.
#[derive(Clone, Copy, Debug)]
struct Seen {
    /// The frame's time on egui's clock.
    now: f64,
    /// The pointer, when it is in the window.
    pointer: Option<Pos2>,
    /// Whether it moved in the frame.
    moving: bool,
    /// The line that opens the side menu.
    line: Rect,
    /// Whether the pointer is over another line of the menu.
    other: bool,
    /// Whether the core's side menu is open.
    open: bool,
    /// The open side menu's pane, where this frame drew it, and the gap between it and the menu.
    side: Option<(Rect, Option<Rect>)>,
}

impl Seen {
    /// What is seen in a frame at `now` of the pointer at `pointer`, `moving` or not, over the menu at `places` with
    /// its lines at `rows`, the one that opens the side menu at `migrate`, its side menu `open` in the core and drawn
    /// at `side`.
    fn of(
        places: Places,
        (rows, migrate): (&[Rect], usize),
        (open, side): (bool, Option<Rect>),
        (now, pointer, moving): (f64, Option<Pos2>, bool),
    ) -> Seen {
        let other = pointer.is_some_and(|at| rows.iter().enumerate().any(|(index, row)| index != migrate && row.intersect(places.pane).contains(at)));
        let line = rows.get(migrate).map_or(Rect::NOTHING, |row| row.intersect(places.pane));
        Seen { now, pointer, moving, line, other, open, side: side.map(|side| (side, places.gap())) }
    }
}

/// What the pointer does to the side menu in a frame ([`steer`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Steer {
    /// Nothing of its own: the line the pointer moves over is highlighted, and closes the open side menu.
    Free,
    /// The pointer is over another line on its way to the open side menu: no line takes its hover.
    Hold,
    /// The pointer's way to the side menu is over (it came no nearer for [`SUBMENU_GRACE`]): the side menu closes and
    /// the line under the pointer is highlighted, moving or not.
    Leave,
    /// The pointer has rested on the line that opens the side menu for [`SUBMENU_INTENT`]: the side menu opens.
    Open,
}

/// What the pointer `seen` in a frame does to the side menu, from what was kept of it (`intent`): what is kept for
/// the next frame, what it does, and the time on egui's clock at which it will do something with the pointer still
/// (the frame to ask for). With the side menu closed, the pointer that moves onto its line and stays on it for
/// [`SUBMENU_INTENT`] opens it, however it moves on the line. With it open, the pointer that leaves its line keeps it
/// open over the other lines of the menu as long as it is on its way to it ([`overlay::aiming`] from where it left)
/// and comes nearer it at least every [`SUBMENU_GRACE`]; in the side menu or the gap between, it stays open; off the
/// way, the line it comes over closes it, as without an aim. Behaviour, not motion: none of it reads the motion
/// switch.
fn steer(mut intent: Intent, seen: Seen) -> (Intent, Steer, Option<f64>) {
    let on_line = seen.pointer.is_some_and(|at| seen.line.contains(at));
    let Some((side, gap)) = seen.side else {
        (intent.left_at, intent.aim) = (None, None);
        intent.rest = match intent.rest {
            _ if !on_line => Rest::Away,
            _ if seen.open => Rest::Spent,
            Rest::Away if seen.moving => Rest::Since(seen.now),
            rest => rest,
        };
        let Rest::Since(since) = intent.rest else { return (intent, Steer::Free, None) };
        let due = since + f64::from(SUBMENU_INTENT);
        if seen.now >= due {
            intent.rest = Rest::Spent;
            return (intent, Steer::Open, None);
        }
        return (intent, Steer::Free, Some(due));
    };
    intent.rest = if on_line { Rest::Spent } else { Rest::Away };
    let Some(at) = seen.pointer else {
        intent.aim = None;
        return (intent, Steer::Free, None);
    };
    if on_line {
        (intent.left_at, intent.aim) = (Some(at), None);
        return (intent, Steer::Free, None);
    }
    if side.contains(at) || gap.is_some_and(|gap| gap.contains(at)) {
        (intent.left_at, intent.aim) = (None, None);
        return (intent, Steer::Free, None);
    }
    let Some(from) = intent.left_at else { return (intent, Steer::Free, None) };
    if !overlay::aiming(from, at, side) {
        intent.aim = None;
        if seen.other {
            // Off the way, onto another line: that line closes it.
            intent.left_at = None;
        }
        return (intent, Steer::Free, None);
    }
    let near = side.distance_to_pos(at);
    let (nearest, since) = match intent.aim {
        Some((nearest, since)) if near >= nearest => (nearest, since),
        _ => (near, seen.now),
    };
    intent.aim = Some((nearest, since));
    if !seen.other {
        // On the way over no line (a rule, the pane's padding): nothing to keep from a hover.
        return (intent, Steer::Free, None);
    }
    let due = since + f64::from(SUBMENU_GRACE);
    if seen.now >= due {
        (intent.left_at, intent.aim) = (None, None);
        return (intent, Steer::Leave, None);
    }
    (intent, Steer::Hold, Some(due))
}

/// The [`Intent`] the last pass kept; a fresh one when none did (the menu was closed).
fn kept_intent(ctx: &egui::Context) -> Intent {
    let pass = ctx.cumulative_pass_nr();
    ctx.data(|data| data.get_temp::<Intent>(intent_id())).filter(|kept| kept.pass + 1 >= pass).unwrap_or_default()
}

/// Keeps what [`steer`] gave in this frame at `now`, `(intent, steered, due)`, for the next frame, once the keys have
/// moved the highlight (`on_migrate`: it is on Migrate): a rest is over when a key took the highlight off Migrate (it
/// starts again when the pointer moves on Migrate). Asks for the frame at `due`, so a rest or an aim ends on time with
/// the pointer still, and nothing after. Gives whether the side menu opens by the rest.
fn keep_intent(ctx: &egui::Context, (mut intent, steered, mut due): (Intent, Steer, Option<f64>), now: f64, on_migrate: bool) -> bool {
    let resting = matches!(intent.rest, Rest::Since(_)) || steered == Steer::Open;
    if resting && !on_migrate {
        (intent.rest, due) = (Rest::Away, None);
    }
    let pass = ctx.cumulative_pass_nr();
    ctx.data_mut(|data| data.insert_temp(intent_id(), Intent { pass, ..intent }));
    if let Some(due) = due {
        ctx.request_repaint_after(Duration::from_secs_f64((due - now).max(0.0)));
    }
    steered == Steer::Open && on_migrate
}

/// What a person did in the menu in a frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Done {
    /// Closed it.
    Close,
    /// Ran this line of it (Migrate opens the side menu).
    Run(MenuItem),
    /// Closed the side menu, back to the menu.
    Back,
    /// Ran this line of the side menu.
    Side(MigrateItem),
}

/// The menu at `places`, for `repos`'s chosen repositories, on the overlay in `ui`: its lines, the highlighted one
/// on the selection's fill, Remove in the danger colour, each line's key at its right, Migrate's before its chevron;
/// and the side menu, while the core's Migrate menu is open and the frame baked its glass (among `drawn`). `outside`
/// is whether the shield was clicked this frame (outside both panes), `right` where it was right-clicked: either
/// closes the menu, and a right click is kept for the screen ([`take_right_click`]). The highlight follows the pointer
/// only in a frame the pointer moves, so a highlight moved by a key stays while the pointer rests, and a pointer
/// resting where the menu opens does not choose its line; and not while the pointer is on its way to the open side
/// menu ([`steer`]). What a person does goes to `repos` through its methods.
pub fn show(ui: &mut Ui, places: Places, repos: &mut Repos, palette: Palette, (outside, right): (bool, Option<Pos2>), drawn: &[Drawn]) {
    // No Tab here: the lines take no focus, so Enter and Space press none of them; the arrows move the highlight.
    overlay::walk(ui, &[]);
    // The lines the core's menu lists, as the plan placed them.
    let (lines, open) = (shown(repos), repos.migrate_highlight().is_some());
    let migrate = side_line(&lines);
    // The side menu is touched and drawn only where this frame's bake placed its glass.
    let side = places.side.filter(|_| open);
    if let Some(side) = side {
        overlay::pane(ui, side, Id::unique("submenu-pane"));
    }
    // The gap between the two panes is theirs: a click there closes nothing.
    if let Some(gap) = side.and(places.gap()) {
        overlay::pane(ui, gap, Id::unique("submenu-gap"));
    }
    let events = if open { overlay::submenu_events(ui.ctx()) } else { overlay::menu_events(ui.ctx()) };
    // While the side menu is open, a click counts only once every press of it came after the side menu opened.
    let fresh = |ui: &Ui, response: &Response| if open { overlay::fresh_submenu_click(ui, response) } else { overlay::fresh_click(ui, response) };
    let rows = layout(places.pane, &lines).0;
    let side_rows = side.map_or_else(Vec::new, side_layout);
    let mut at = highlighted(repos, &lines);
    let mut side_at = repos.migrate_highlight().and_then(|item| MigrateItem::ALL.iter().position(|known| *known == item));
    // The pointer moved over another line of the menu than Migrate: the side menu closes.
    let mut leave = false;
    let mut done = None;
    let (moving, now, pointer) = ui.input(|input| (input.pointer.delta() != Vec2::ZERO, input.time, input.pointer.hover_pos()));
    let many = repos.chosen().len() > 1;
    // The pointer's rest on Migrate, which opens the side menu, and its way to the open side menu, which keeps it.
    let (intent, steered, due) = steer(kept_intent(ui.ctx()), Seen::of(places, (&rows, migrate), (open, side), (now, pointer, moving)));
    // Which line the primary button is held on, the menu's and the side menu's: drawn pressed.
    let (mut down, mut side_down) = (None, None);
    for (index, (row, item)) in rows.iter().zip(lines.iter().copied()).enumerate() {
        let response = ui.interact(row.intersect(places.pane), row_id(index), Sense::CLICK);
        if widgets::pressed(&response) {
            down = Some(index);
        }
        // On its way to the side menu, the pointer passing over another line does nothing to it but a click.
        let held = steered == Steer::Hold && index != migrate;
        if (moving || steered == Steer::Leave) && response.hovered() && !held {
            at = Some(index);
            leave = open && index != migrate;
        }
        if fresh(ui, &response) {
            done = Some(if open && index == migrate { Done::Back } else { Done::Run(item) });
        }
        // A line cut to the window's room has all of its words on hover.
        let whole = words(item, many, repos.menu.as_ref());
        if cut_words(ui, *row, item, whole).is_some() && !held {
            response.on_hover_text(whole);
        }
    }
    leave |= open && steered == Steer::Leave;
    if let Some(pane) = side {
        for (index, row) in side_rows.iter().enumerate() {
            let response = ui.interact(row.intersect(pane), side_row_id(index), Sense::CLICK);
            if widgets::pressed(&response) {
                side_down = Some(index);
            }
            if moving && response.hovered() {
                (at, side_at, leave) = (Some(migrate), Some(index), false);
            }
            if fresh(ui, &response) {
                done = Some(Done::Side(MigrateItem::ALL[index]));
            }
        }
    }
    let on_side = open && !leave;
    let letter = |typed| menu_letter(repos.menu.as_ref(), typed);
    let mut done = keyed(&events, (on_side, &lines, letter), &mut at, &mut side_at, done.or((outside || right.is_some()).then_some(Done::Close)));
    if keep_intent(ui.ctx(), (intent, steered, due), now, at == Some(migrate)) {
        // Rested on Migrate: it opens as a click on it opens it.
        done = done.or(Some(Done::Run(MenuItem::Migrate)));
    }
    if leave {
        repos.close_migrate();
        // As every other way it closes: a key down now (one held since before it opened) is not the menu's.
        overlay::close_submenu(ui.ctx());
    }
    if let Some(item) = at.and_then(|at| lines.get(at)) {
        repos.highlight_menu(*item);
    }
    if let Some(side_at) = side_at.filter(|_| on_side) {
        repos.highlight_migrate(MigrateItem::ALL[side_at]);
    }

    draw_menu(ui, (places.pane, &lines), (at, down), many, repos.menu.as_ref(), palette);
    // Not in a frame that closes it: no pane stands for a side menu that is gone.
    if let Some((side, line)) = side.zip(rows.get(migrate).copied()).filter(|_| on_side && done.is_none()) {
        let anchor = overlay::side_origin(places.pane, side, line);
        overlay::part(ui, overlay::Part { id: overlay::submenu_part(), morph: overlay::Morph::Menu, anchor, scrim: None, side: true }, |ui| {
            overlay::submenu_glass(ui, drawn);
            draw_side(ui, side, (side_at, side_down), palette);
        });
    }
    match done {
        Some(Done::Run(item)) if opens_side(item) => {
            repos.highlight_menu(item);
            repos.run_menu(item);
            overlay::open_submenu(ui.ctx());
        }
        Some(Done::Run(item)) => run(repos, item),
        Some(Done::Close) => {
            repos.close_menu();
            keep_right_click(ui.ctx(), right);
        }
        Some(Done::Back) => {
            repos.close_migrate();
            overlay::close_submenu(ui.ctx());
        }
        Some(Done::Side(item)) => repos.run_migrate(item),
        None => {}
    }
    if repos.migrate_highlight().is_some() && side.is_none() {
        // Opened after this frame's bake: drawn, with its glass, in the next frame, asked for at once.
        ui.ctx().request_repaint();
    }
}

/// What the keys among `events` do, after the clicks of the frame did `done` (nothing more, then): in the side menu
/// when `on_side` (its letters, Left, Esc and `q` back to the menu, Right nothing), else in the menu of `lines` (Right
/// into Migrate's side menu), `letter` giving the line a typed letter runs (one of `lines`, or none). Moves the
/// highlight `at` of the menu (a place among `lines`) or `side_at` of the side menu; while the side menu has the keys,
/// the menu's highlight stays on Migrate.
fn keyed(
    events: &[Event],
    (on_side, lines, letter): (bool, &[MenuItem], impl Fn(char) -> Option<MenuItem>),
    at: &mut Option<usize>,
    side_at: &mut Option<usize>,
    done: Option<Done>,
) -> Option<Done> {
    let migrate = side_line(lines);
    let mut done = done;
    if on_side {
        // The menu's letters do nothing here.
        for ask in asks(events, side_letter) {
            if done.is_some() {
                break;
            }
            match ask {
                Ask::Close | Ask::Back => done = Some(Done::Back),
                Ask::Run(item) => done = Some(Done::Side(item)),
                Ask::Highlighted => done = side_at.map(|index| Done::Side(MigrateItem::ALL[index])),
                Ask::Into => {}
                Ask::Step(_) | Ask::End(_) => *side_at = moved(*side_at, ask, MigrateItem::ALL.len()),
            }
        }
        *at = Some(migrate);
        return done;
    }
    for ask in asks(events, letter) {
        if done.is_some() {
            break;
        }
        match ask {
            Ask::Close => done = Some(Done::Close),
            Ask::Run(item) => done = Some(Done::Run(item)),
            Ask::Highlighted => done = at.and_then(|index| lines.get(index)).map(|item| Done::Run(*item)),
            Ask::Into => done = (*at == Some(migrate)).then_some(Done::Run(MenuItem::Migrate)),
            Ask::Back => {}
            Ask::Step(_) | Ask::End(_) => *at = moved(*at, ask, lines.len()),
        }
    }
    done
}

/// Draws the menu's `lines` in its pane at `pane` on the overlay in `ui`, the line `at` on the selection's fill and
/// the line `down` pressed (`(at, down)`), in the words for several repositories when `many`, the forks' line in the
/// words of the core's `menu`.
fn draw_menu(
    ui: &Ui,
    (pane, lines): (Rect, &[MenuItem]),
    (at, down): (Option<usize>, Option<usize>),
    many: bool,
    menu: Option<&Menu>,
    palette: Palette,
) {
    let (rows, rules) = layout(pane, lines);
    let painter = ui.painter().with_clip_rect(pane.intersect(ui.clip_rect()));
    for rule in rules {
        painter.rect_filled(rule, 0.0, palette.on_glass.gamma_multiply(MENU_LINE_OPACITY));
    }
    let words_font = font(TEXT, FontFamily::Proportional);
    for (index, (row, item)) in rows.iter().zip(lines.iter().copied()).enumerate() {
        let icon = icon(item);
        let (ink, icon_ink) = if item == MenuItem::Remove { (palette.danger, palette.danger) } else { (palette.on_glass, palette.quiet) };
        let line = Line {
            words: words(item, many, menu),
            key: Some(item.key()),
            icon,
            ink,
            icon_ink,
            id: row_id(index),
            lit: Some(index) == at,
            down: Some(index) == down,
            key_right: key_right(*row, item),
        };
        line.draw(ui, &painter, *row, palette, &words_font);
        if opens_side(item) {
            let down = widgets::sink(ui.ctx(), row_id(index), Some(index) == down);
            draw_icon(&painter, chevron_centre(*row) + down, Icon::ChevronRight, MENU_CHEVRON, palette.quiet);
        }
    }
}

/// Draws the side menu's lines in its pane at `side` on the overlay in `ui`, the line `at` on the selection's fill and
/// the line `down` pressed (`(at, down)`).
fn draw_side(ui: &Ui, side: Rect, (at, down): (Option<usize>, Option<usize>), palette: Palette) {
    let painter = ui.painter().with_clip_rect(side.intersect(ui.clip_rect()));
    let words_font = font(TEXT, FontFamily::Proportional);
    for (index, (row, (item, icon))) in side_layout(side).into_iter().zip(MigrateItem::ALL.into_iter().zip(SIDE_ICONS)).enumerate() {
        let line = Line {
            words: item.label(),
            key: Some(item.key()),
            icon,
            ink: palette.on_glass,
            icon_ink: palette.quiet,
            id: side_row_id(index),
            lit: Some(index) == at,
            down: Some(index) == down,
            key_right: row.right() - MENU_ROW_PAD,
        };
        line.draw(ui, &painter, row, palette, &words_font);
    }
}

/// One line of the menu or the side menu, as it is drawn.
struct Line {
    /// Its words.
    words: &'static str,
    /// The core's key that runs it; a fork menu's line has none.
    key: Option<char>,
    /// Its icon.
    icon: Icon,
    /// The colour of its words.
    ink: Color32,
    /// The colour of its icon.
    icon_ink: Color32,
    /// What names it, and its tints.
    id: Id,
    /// It is highlighted: on the selection's fill.
    lit: bool,
    /// The primary button is held on it: on the selection's fill pressed ([`crate::theme::pressed`]).
    down: bool,
    /// Where its key's name ends at the right.
    key_right: f32,
}

impl Line {
    /// Draws it at `row` with `painter`: the selection's fill when lit (stronger when pressed, each fading in and
    /// out), its icon, its words cut to the room left of its key, and its key in the quiet colour (for a line with one).
    fn draw(&self, ui: &Ui, painter: &Painter, row: Rect, palette: Palette, words_font: &FontId) {
        let fill = widgets::lit_fill(ui.ctx(), self.id, self.lit, self.down, Color32::TRANSPARENT, palette.selection);
        widgets::fill_unless_clear(painter, row, MENU_ROW_RADIUS, fill);
        // Held down, its icon, words and key sink; its fill stays.
        let y = row.center().y + widgets::sink(ui.ctx(), self.id, self.down).y;
        draw_icon(painter, pos2(row.left() + MENU_ROW_PAD + ICON / 2.0, y), self.icon, ICON, self.icon_ink);
        let left = row.left() + MENU_ROW_PAD + ICON + MENU_ROW_GAP;
        let room = self.key_right - MENU_KEY_WIDTH - MENU_ROW_GAP - left;
        painter.text(pos2(left, y), Align2::LEFT_CENTER, widgets::ellipsis(self.words, words_font, room, ui), words_font.clone(), self.ink);
        if let Some(key) = self.key {
            painter.text(pos2(self.key_right, y), Align2::RIGHT_CENTER, key_name(key), font(KEY_TEXT, FontFamily::Proportional), palette.quiet);
        }
    }
}

/// Where the right edge of the key's name of `item`'s line at `row` stands: at the row's padding, or for a line that
/// opens the side menu, before its chevron ([`MENU_CHEVRON`], [`MENU_ROW_GAP`] apart).
fn key_right(row: Rect, item: MenuItem) -> f32 {
    let end = row.right() - MENU_ROW_PAD;
    if opens_side(item) { end - MENU_CHEVRON - MENU_ROW_GAP } else { end }
}

/// The centre of the chevron of the line at `row` that opens the side menu: at the row's right padding.
fn chevron_centre(row: Rect) -> Pos2 {
    pos2(row.right() - MENU_ROW_PAD - MENU_CHEVRON / 2.0, row.center().y)
}

/// The name of a line's key `key` at the end of its line: the core's key, as a capital, as the drawing writes it.
fn key_name(key: char) -> String {
    key.to_ascii_uppercase().to_string()
}

/// The lines of `repos`'s open fork menu, in order; none while it is closed.
fn fork_lines(repos: &Repos) -> Vec<ForkMenuLine> {
    repos.fork_menu().map_or_else(Vec::new, |view| view.lines)
}

/// The drawing's icon of a fork menu's line: the icon of the fork row's button that does the same.
fn fork_icon(line: ForkMenuLine) -> Icon {
    match line {
        ForkMenuLine::OpenFolder => Icon::FolderOpen,
        ForkMenuLine::OpenOnGithub => Icon::ExternalLink,
    }
}

/// `count` as points' worth of lines.
fn line_count(count: usize) -> f32 {
    f32::from(u16::try_from(count).unwrap_or(u16::MAX))
}

/// How tall a fork's menu of `count` lines is: its lines and the room above and below them.
fn fork_height(count: usize) -> f32 {
    2.0 * MENU_PAD + line_count(count) * MENU_ROW
}

/// How wide a fork's menu of `lines` is in `window`, their words measured with `painter`'s faces: as wide as its
/// longest line needs, laid out as a line of the row's menu is (its padding, icon and gaps, and the room a key takes
/// there), its pane's padding included; never wider than the window allows ([`widest`]), a line cut there.
fn fork_pane_width(painter: &Painter, lines: &[ForkMenuLine], window: Rect) -> f32 {
    let words_font = font(TEXT, FontFamily::Proportional);
    let beside = 2.0 * MENU_ROW_PAD + ICON + 2.0 * MENU_ROW_GAP + MENU_KEY_WIDTH;
    lines
        .iter()
        .map(|line| 2.0 * MENU_PAD + beside + widgets::width(painter, line.words(), &words_font).ceil())
        .fold(0.0, f32::max)
        .min(widest(window))
}

/// Where `repos`'s open fork menu stands in `window` for a right click let go at `point`: its corner on the point
/// (`overlay::menu_rect_at`), as large as its lines need ([`fork_pane_width`], [`fork_height`]), measured with
/// `painter`'s faces. It has no side menu.
#[must_use]
pub fn fork_plan(painter: &Painter, window: Rect, point: Pos2, repos: &Repos) -> Places {
    let lines = fork_lines(repos);
    let size = vec2(fork_pane_width(painter, &lines, window), fork_height(lines.len()));
    Places { pane: overlay::menu_rect_at(point, size, window), side: None, from: point }
}

/// The places of a fork menu's `count` lines in its pane at `pane`, from the top.
fn fork_layout(pane: Rect, count: usize) -> Vec<Rect> {
    let inside = pane.shrink(MENU_PAD);
    (0..count)
        .map(|index| Rect::from_min_size(pos2(inside.left(), inside.top() + line_count(index) * MENU_ROW), vec2(inside.width(), MENU_ROW)))
        .collect()
}

/// The places of the open fork menu's lines in its pane at `pane`, for `repos`, in order: for the tests that press
/// them.
#[cfg(test)]
pub(crate) fn fork_line_rects(pane: Rect, repos: &Repos) -> Vec<Rect> {
    fork_layout(pane, fork_lines(repos).len())
}

/// The id of a fork menu's line `index`.
fn fork_row_id(index: usize) -> Id {
    Id::unique(("fork-menu-row", index))
}

/// The room the words of a fork menu's line at `row` have, as [`Line::draw`] gives them: from after its icon to
/// where a key's room would start.
fn fork_words_room(row: Rect) -> f32 {
    let left = row.left() + MENU_ROW_PAD + ICON + MENU_ROW_GAP;
    row.right() - MENU_ROW_PAD - MENU_KEY_WIDTH - MENU_ROW_GAP - left
}

/// What a person did in a fork's menu in a frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ForkDone {
    /// Closed it.
    Close,
    /// Ran this line of it.
    Run(ForkMenuLine),
}

/// The open fork menu at `places`, for `repos`, on the overlay in `ui`: its lines, the highlighted one on the
/// selection's fill. As the row menu ([`show`]): a fresh click on a line runs it (`Repos::run_fork_menu`, which does
/// what the fork row's button does); Up and Down (`k`, `j`, Home, End) move the highlight and stop at the ends, Enter
/// runs the highlighted line, Esc or `q` closes it; the pointer, when it moves over a line, highlights it. `outside`
/// is whether the shield was clicked this frame, `right` where it was right-clicked: either closes it, acting on
/// nothing, and a right click is kept for the screen ([`take_right_click`]).
pub fn fork_show(ui: &mut Ui, places: Places, repos: &mut Repos, palette: Palette, (outside, right): (bool, Option<Pos2>)) {
    // No Tab here: the lines take no focus; the arrows move the highlight.
    overlay::walk(ui, &[]);
    let lines = fork_lines(repos);
    let events = overlay::menu_events(ui.ctx());
    let rows = fork_layout(places.pane, lines.len());
    let mut at = repos.fork_menu_highlight().and_then(|line| lines.iter().position(|shown| *shown == line));
    let moving = ui.input(|input| input.pointer.delta() != Vec2::ZERO);
    let words_font = font(TEXT, FontFamily::Proportional);
    let (mut down, mut done) = (None, None);
    for (index, (row, line)) in rows.iter().zip(&lines).enumerate() {
        let response = ui.interact(row.intersect(places.pane), fork_row_id(index), Sense::CLICK);
        if widgets::pressed(&response) {
            down = Some(index);
        }
        if moving && response.hovered() {
            at = Some(index);
        }
        if overlay::fresh_click(ui, &response) {
            done = Some(ForkDone::Run(*line));
        }
        // A line cut to the window's room has all of its words on hover.
        if widgets::ellipsis(line.words(), &words_font, fork_words_room(*row), ui) != line.words() {
            response.on_hover_text(line.words());
        }
    }
    let mut done = done.or((outside || right.is_some()).then_some(ForkDone::Close));
    // Its lines have no letters.
    for ask in asks(&events, |_| None::<ForkMenuLine>) {
        if done.is_some() {
            break;
        }
        match ask {
            Ask::Close => done = Some(ForkDone::Close),
            Ask::Run(line) => done = Some(ForkDone::Run(line)),
            Ask::Highlighted => done = at.and_then(|index| lines.get(index)).map(|line| ForkDone::Run(*line)),
            Ask::Back | Ask::Into => {}
            Ask::Step(_) | Ask::End(_) => at = moved(at, ask, lines.len()),
        }
    }
    // A read may have taken every line away since the bridge asked for the menu: then nothing is highlighted.
    if let Some(line) = at.and_then(|index| lines.get(index)) {
        repos.highlight_fork_menu(*line);
    }
    let painter = ui.painter().with_clip_rect(places.pane.intersect(ui.clip_rect()));
    for (index, (row, line)) in rows.iter().zip(&lines).enumerate() {
        let drawn = Line {
            words: line.words(),
            key: None,
            icon: fork_icon(*line),
            ink: palette.on_glass,
            icon_ink: palette.quiet,
            id: fork_row_id(index),
            lit: Some(index) == at,
            down: Some(index) == down,
            key_right: row.right() - MENU_ROW_PAD,
        };
        drawn.draw(ui, &painter, *row, palette, &words_font);
    }
    match done {
        Some(ForkDone::Run(line)) => repos.run_fork_menu(line),
        Some(ForkDone::Close) => {
            repos.close_menu();
            keep_right_click(ui.ctx(), right);
        }
        None => {}
    }
}

#[cfg(test)]
mod tests {
    use devassist_core::repos::state::{GROUP_KEY, HELD, Mode as CoreMode};
    use egui::{Memory, Modifiers, Pos2};

    use super::*;
    use crate::dialogs::Which;
    use crate::dialogs::testing::{Window, behind, live, until};
    use crate::repos_view::Line;
    use crate::session::Session;
    use crate::table;
    use crate::theme::SUBMENU_GAP;

    /// Every line of the core's menu, and whether the window shows it. No wildcard: a new line of the core's must
    /// be placed here on purpose. Every line is shown.
    fn placed(item: MenuItem) -> bool {
        match item {
            MenuItem::Update
            | MenuItem::Open
            | MenuItem::Github
            | MenuItem::Group
            | MenuItem::CopyPath
            | MenuItem::Watch
            | MenuItem::PullRequests
            | MenuItem::ShowForks
            | MenuItem::Forks
            | MenuItem::AllForks
            | MenuItem::Migrate
            | MenuItem::Remove => true,
        }
    }

    /// Every line of the core's Migrate menu, and whether the window's side menu shows it. No wildcard.
    fn placed_in_side(item: MigrateItem) -> bool {
        match item {
            MigrateItem::Folder | MigrateItem::Service => true,
        }
    }

    #[test]
    fn the_menu_lists_every_line_of_the_core() {
        let all: Vec<MenuItem> = MenuItem::ALL.into_iter().filter(|item| placed(*item)).collect();
        assert_eq!(all, MenuItem::ALL, "no line of the core's is hidden");
        // The menu on one repository whose forks are cloned lists every line.
        let menu = |repos: &[&str], forks_cloned| devassist_core::repos::state::Menu {
            repos: repos.iter().map(|name| (*name).to_owned()).collect(),
            selected: 0,
            migrate: None,
            forks_cloned,
        };
        let mut repos = crate::demo::repos();
        repos.menu = Some(menu(&["api"], true));
        let every = shown(&repos);
        assert_eq!(every, all, "the shown lines, in the core's order");
        // The core's words and keys, one of them in the plural; Migrate's without the core's own arrow, which the
        // window draws as the drawing's chevron.
        let said: Vec<(&str, String)> = every.iter().copied().map(|item| (words(item, false, None), key_name(item.key()))).collect();
        assert_eq!(
            said,
            [
                ("Update", "U"),
                ("Open the folder", "O"),
                ("Open on GitHub", "G"),
                ("Move to a group…", "M"),
                ("Copy the path", "C"),
                ("Auto-pull on or off", "W"),
                ("Fetch the pull requests", "P"),
                ("Show the forks", "F"),
                ("Clone the forks", "N"),
                ("Update the forks of all repositories", "A"),
                ("Migrate", "T"),
                ("Remove…", "D"),
            ]
            .map(|(label, key)| (label, key.to_owned()))
        );
        assert_eq!(MenuItem::Migrate.label(false), "Migrate ▸", "the core's words, of which the window draws the arrow as an icon");
        assert_eq!((words(MenuItem::Open, true, None), words(MenuItem::CopyPath, true, None)), ("Open the folders", "Copy the paths"));
        // The forks' line in the core's words for the menu it is in: an update once every chosen repository has them.
        assert_eq!(words(MenuItem::Forks, false, Some(&menu(&["api"], true))), "Update the forks");
        assert_eq!(words(MenuItem::Forks, false, Some(&menu(&["api"], false))), "Clone the forks");
        assert_eq!(words(MenuItem::ShowForks, false, Some(&menu(&["api"], true))), "Show the forks");
        // The drawing's icons, and its rules: before the forks' block, before Migrate, before Remove.
        assert_eq!([MenuItem::ShowForks, MenuItem::Forks, MenuItem::AllForks].map(icon), [Icon::GitFork, Icon::CopyPlus, Icon::RefreshCw]);
        let ruled =
            |lines: &[MenuItem]| -> Vec<MenuItem> { (0..lines.len()).filter(|index| rule_before(lines, *index)).map(|index| lines[index]).collect() };
        assert_eq!(ruled(&every), [MenuItem::ShowForks, MenuItem::Migrate, MenuItem::Remove]);
        // Without Show the forks (one repository whose forks are not cloned, or several): every other line, the rule
        // before the forks' first line that is shown.
        let others: Vec<MenuItem> = all.iter().copied().filter(|item| *item != MenuItem::ShowForks).collect();
        for (chosen, forks_cloned) in [(&["api"][..], false), (&["api", "web"][..], true), (&["api", "web"][..], false)] {
            repos.menu = Some(menu(chosen, forks_cloned));
            let lines = shown(&repos);
            assert_eq!(lines, others, "{chosen:?}, cloned {forks_cloned}");
            assert_eq!(ruled(&lines), [MenuItem::Forks, MenuItem::Migrate, MenuItem::Remove]);
        }
        // Closed, it shows none.
        repos.menu = None;
        assert_eq!(shown(&repos), []);
        // The side menu: every line of the core's, in its order, words and keys.
        let side: Vec<MigrateItem> = MigrateItem::ALL.into_iter().filter(|item| placed_in_side(*item)).collect();
        assert_eq!(side, MigrateItem::ALL);
        let side: Vec<(&str, String)> = MigrateItem::ALL.into_iter().map(|item| (item.label(), key_name(item.key()))).collect();
        assert_eq!(side, [("Move to another folder…", "F"), ("Push to another service…", "S")].map(|(label, key)| (label, key.to_owned())));
    }

    fn press(key: Key) -> Event {
        Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }
    }

    /// A key's ask of the menu.
    type MenuAsk = Ask<MenuItem>;

    #[test]
    fn the_keys_are_read_as_the_terminal_apps_menu_reads_them() {
        // The menu on one repository whose forks are cloned: every line.
        let every = Menu { repos: vec!["api".to_owned()], selected: 0, migrate: None, forks_cloned: true };
        let read = |events: Vec<Event>| asks(&events, |typed| menu_letter(Some(&every), typed));
        assert_eq!(
            read(vec![press(Key::ArrowUp), press(Key::ArrowDown), press(Key::Home), press(Key::End)]),
            [Ask::Step(true), Ask::Step(false), Ask::End(true), Ask::End(false)]
        );
        assert_eq!(read(vec![press(Key::Enter), press(Key::Escape)]), [Ask::Highlighted, Ask::Close]);
        assert_eq!(read(vec![press(Key::ArrowLeft), press(Key::ArrowRight)]), [Ask::Back, Ask::Into]);
        assert_eq!(read(vec![Event::Text("kjq".to_owned())]), [Ask::Step(true), Ask::Step(false), Ask::Close]);
        assert_eq!(read(vec![Event::Text("u".to_owned())]), [Ask::Run(MenuItem::Update)]);
        assert_eq!(read(vec![Event::Text("D".to_owned())]), [Ask::Run(MenuItem::Remove)], "as the terminal app, a capital too");
        assert_eq!(read(vec![Event::Text("t".to_owned())]), [Ask::Run(MenuItem::Migrate)]);
        // The forks' letters run their lines.
        assert_eq!(
            read(vec![Event::Text("fna".to_owned())]),
            [Ask::Run(MenuItem::ShowForks), Ask::Run(MenuItem::Forks), Ask::Run(MenuItem::AllForks)]
        );
        // The letter of a line the menu does not list is no letter: Show the forks of several, or of forks not cloned.
        for (repos, forks_cloned) in [(vec!["api".to_owned()], false), (vec!["api".to_owned(), "web".to_owned()], true)] {
            let menu = Menu { repos, selected: 0, migrate: None, forks_cloned };
            let read = asks(&[Event::Text("fna".to_owned())], |typed| menu_letter(Some(&menu), typed));
            assert_eq!(read, [Ask::Run(MenuItem::Forks), Ask::Run(MenuItem::AllForks)]);
        }
        // With no menu open, no letter is a line's.
        assert_eq!(asks(&[Event::Text("u".to_owned())], |typed| menu_letter(None, typed)), []);
        // A key with Ctrl is no key of the menu's.
        assert_eq!(read(vec![Event::Key { key: Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::COMMAND }]), []);
        // The side menu's letters are its own; the menu's do nothing there.
        let side = |events: Vec<Event>| asks(&events, side_letter);
        assert_eq!(side(vec![Event::Text("fS".to_owned())]), [Ask::Run(MigrateItem::Folder), Ask::Run(MigrateItem::Service)]);
        assert_eq!(side(vec![Event::Text("utdm".to_owned())]), []);
    }

    #[test]
    fn the_rest_and_the_aim_are_decided_from_the_pointer_alone() {
        use crate::theme::{SUBMENU_GRACE, SUBMENU_INTENT};
        let (intent, grace) = (f64::from(SUBMENU_INTENT), f64::from(SUBMENU_GRACE));
        // Migrate's line, the side menu at the menu's left and the gap between them.
        let line = Rect::from_min_max(pos2(1168.0, 616.0), pos2(1416.0, 648.0));
        let side = Rect::from_min_max(pos2(892.0, 576.0), pos2(1156.0, 648.0));
        let gap = Rect::from_min_max(pos2(1156.0, 576.0), pos2(1164.0, 648.0));
        let seen = |now: f64, at: Option<Pos2>, moving: bool, other: bool, open: bool| Seen {
            now,
            pointer: at,
            moving,
            line,
            other,
            open,
            side: open.then_some((side, Some(gap))),
        };
        let on = Some(pos2(1380.0, 632.0));
        // A pointer that is on the line without having moved there (the menu opened under it) waits for nothing.
        let (kept, steered, due) = steer(Intent::default(), seen(1.0, on, false, false, false));
        assert_eq!((kept.rest, steered, due), (Rest::Away, Steer::Free, None));
        // Moved there: it waits its intent, then opens it, and asks for nothing more.
        let (kept, steered, due) = steer(kept, seen(1.0, on, true, false, false));
        assert_eq!((kept.rest, steered, due), (Rest::Since(1.0), Steer::Free, Some(1.0 + intent)));
        let (kept, steered, due) = steer(kept, seen(1.0 + intent, on, false, false, false));
        assert_eq!((kept.rest, steered, due), (Rest::Spent, Steer::Open, None));
        // Spent: closed again with the pointer on the line, it does not open again, however long it rests or moves.
        let (kept, steered, _) = steer(kept, seen(9.0, on, true, false, false));
        assert_eq!((kept.rest, steered), (Rest::Spent, Steer::Free));
        // Open: the point it left the line at is kept; the pointer leaving the window keeps nothing of an aim.
        let (kept, ..) = steer(kept, seen(10.0, on, true, false, true));
        assert_eq!(kept.left_at, on);
        let (gone, steered, due) = steer(Intent { aim: Some((1.0, 10.0)), ..kept }, seen(10.1, None, false, false, true));
        assert_eq!((gone.aim, steered, due), (None, Steer::Free, None));
        // On the way over a rule (no line), it comes nearer but asks for no frame: no line's hover is kept from it.
        let rule = Some(pos2(1220.0, 600.0));
        let (way, steered, due) = steer(kept, seen(10.1, rule, true, false, true));
        assert_eq!((steered, due), (Steer::Free, None));
        assert_eq!(way.aim.map(|(_, since)| since), Some(10.1));
        // Over a line on the way: held until its grace, from the last time it came nearer.
        let (way, steered, due) = steer(way, seen(10.2, Some(pos2(1200.0, 610.0)), true, true, true));
        assert_eq!((steered, due), (Steer::Hold, Some(10.2 + grace)));
        let (still, steered, _) = steer(way, seen(10.2 + grace - 0.01, Some(pos2(1200.0, 610.0)), false, true, true));
        assert_eq!(steered, Steer::Hold);
        let (_, steered, _) = steer(still, seen(10.2 + grace, Some(pos2(1200.0, 610.0)), false, true, true));
        assert_eq!(steered, Steer::Leave);
        // Back away from the side menu on the way: no nearer, so its grace still counts from where it was nearest.
        let (_, steered, due) = steer(way, seen(10.3, Some(pos2(1250.0, 615.0)), true, true, true));
        assert_eq!((steered, due), (Steer::Hold, Some(10.2 + grace)));
        // In the gap or the side menu, it is free, and the aim is forgotten.
        for at in [gap.center(), side.center()] {
            let (kept, steered, due) = steer(way, seen(10.3, Some(at), true, false, true));
            assert_eq!((kept.left_at, kept.aim, steered, due), (None, None, Steer::Free, None), "{at:?}");
        }
        // Off the way over another line: free, and that line closes it.
        let (off, steered, _) = steer(way, seen(10.3, Some(pos2(1300.0, 560.0)), true, true, true));
        assert_eq!((off.left_at, steered), (None, Steer::Free));
    }

    #[test]
    fn the_highlight_stops_at_the_ends_as_in_the_terminal_app() {
        let lines = MenuItem::ALL.len();
        assert_eq!(moved(Some(0), MenuAsk::Step(true), lines), Some(0));
        assert_eq!(moved(Some(0), MenuAsk::Step(false), lines), Some(1));
        assert_eq!(moved(Some(11), MenuAsk::Step(false), lines), Some(11));
        assert_eq!(moved(Some(3), MenuAsk::End(true), lines), Some(0));
        assert_eq!(moved(Some(3), MenuAsk::End(false), lines), Some(11));
        // From no line shown, a step goes to the first; Enter and the rest change nothing.
        assert_eq!(moved(None, MenuAsk::Step(true), lines), Some(0));
        assert_eq!(moved(None, MenuAsk::Step(false), lines), Some(0));
        assert_eq!(moved(None, MenuAsk::End(false), lines), Some(11));
        assert_eq!(moved(None, MenuAsk::Highlighted, lines), None);
        // The side menu's two, the same way.
        assert_eq!(moved(Some(1), MenuAsk::Step(false), 2), Some(1));
        assert_eq!(moved(Some(0), MenuAsk::Step(true), 2), Some(0));
        assert_eq!(moved(Some(0), MenuAsk::End(false), 2), Some(1));
    }

    /// The lines of the menu of one repository whose forks are not cloned, or of several: every line of the core's but
    /// Show the forks.
    fn without_show_forks() -> Vec<MenuItem> {
        MenuItem::ALL.into_iter().filter(|item| *item != MenuItem::ShowForks).collect()
    }

    /// The lines of the menu open in `window`.
    fn lines_of(window: &Window) -> Vec<MenuItem> {
        shown(window.repos())
    }

    /// The place of `item`'s line among `lines`.
    fn line_of(lines: &[MenuItem], item: MenuItem) -> usize {
        lines.iter().position(|shown| *shown == item).unwrap()
    }

    /// The place of `item`'s line in the menu drawn in `window`'s last frame.
    fn row_of(window: &Window, item: MenuItem) -> Rect {
        rows(window)[line_of(&lines_of(window), item)]
    }

    /// How wide the demo's menu is (on api and web, as `--show menu` opens it), measured with the window's faces.
    fn demo_width() -> f32 {
        demo_size().x
    }

    #[test]
    fn the_menu_is_the_drawings() {
        let window = Rect::from_min_size(Pos2::ZERO, vec2(1440.0, 900.0));
        let every = MenuItem::ALL;
        // Seven lines, a rule, the forks' three, a rule, Migrate, a rule, Remove, and the pane's room:
        // 8 + 7 × 32 + 9 + 3 × 32 + 9 + 32 + 9 + 32.
        assert!((height(&every) - 419.0).abs() < f32::EPSILON);
        let anchor = Rect::from_min_max(pos2(1388.0, 228.0), pos2(1420.0, 272.0));
        let places = place(window, anchor, (false, MENU_WIDTH), &every);
        assert_eq!(places.pane, Rect::from_min_size(pos2(1164.0, 276.0), vec2(256.0, 419.0)));
        assert_eq!(places.side, None);
        let (rows, rules) = layout(places.pane, &every);
        assert_eq!(rows.len(), 12);
        assert_eq!(rows[0], Rect::from_min_size(pos2(1168.0, 280.0), vec2(248.0, 32.0)));
        for block in [&rows[..7], &rows[7..10]] {
            for pair in block.windows(2) {
                assert_eq!(pair[0].bottom(), pair[1].top());
            }
        }
        // The rules in the middle of their nine points: before Show the forks, before Migrate, and before Remove.
        assert_eq!(rules.len(), 3);
        for (rule, line) in rules.iter().zip([7, 10, 11]) {
            assert_eq!(rows[line].top() - rows[line - 1].bottom(), MENU_LINE);
            assert!((rule.center().y - (rows[line - 1].bottom() + MENU_LINE / 2.0)).abs() < f32::EPSILON);
            assert_eq!((rule.left(), rule.right(), rule.height()), (1176.0, 1408.0, 1.0));
        }
        assert_eq!(rows[11].bottom() + MENU_PAD, places.pane.bottom());
        // With Migrate open: its side menu of two lines, 264 wide, at the menu's left, level with Migrate's bottom.
        let places = place(window, anchor, (true, MENU_WIDTH), &every);
        let side = places.side.expect("the side menu is placed");
        let migrate = rows[line_of(&every, MenuItem::Migrate)];
        assert_eq!(side, Rect::from_min_max(pos2(1164.0 - SUBMENU_GAP - SUBMENU_WIDTH, migrate.bottom() - 72.0), pos2(1156.0, migrate.bottom())));
        let lines = side_layout(side);
        assert_eq!(lines, [0.0, 32.0].map(|top| Rect::from_min_size(pos2(side.left() + MENU_PAD, side.top() + MENU_PAD + top), vec2(256.0, 32.0))));
        // A wider menu keeps its right edge on the button's.
        let places = place(window, anchor, (false, 300.0), &every);
        assert_eq!(places.pane, Rect::from_min_size(pos2(1120.0, 276.0), vec2(300.0, 419.0)));

        // Without Show the forks: a line less, the rule before Clone the forks, 32 points shorter.
        let others = without_show_forks();
        assert!((height(&others) - 387.0).abs() < f32::EPSILON);
        let places = place(window, anchor, (false, MENU_WIDTH), &others);
        assert_eq!(places.pane, Rect::from_min_size(pos2(1164.0, 276.0), vec2(256.0, 387.0)));
        let (rows, rules) = layout(places.pane, &others);
        assert_eq!(rows.len(), 11);
        assert_eq!(others[7], MenuItem::Forks);
        for block in [&rows[..7], &rows[7..9]] {
            for pair in block.windows(2) {
                assert_eq!(pair[0].bottom(), pair[1].top());
            }
        }
        assert_eq!(rules.len(), 3);
        for (rule, line) in rules.iter().zip([7, 9, 10]) {
            assert_eq!(rows[line].top() - rows[line - 1].bottom(), MENU_LINE);
            assert!((rule.center().y - (rows[line - 1].bottom() + MENU_LINE / 2.0)).abs() < f32::EPSILON);
        }
        assert_eq!(rows[10].bottom() + MENU_PAD, places.pane.bottom());
        // Its side menu stands level with its own Migrate.
        let places = place(window, anchor, (true, MENU_WIDTH), &others);
        let migrate = rows[line_of(&others, MenuItem::Migrate)];
        assert_eq!(places.side.map(|side| side.bottom()), Some(migrate.bottom()));
        // Near the window's bottom both flip above the button, each by its own height.
        let low = anchor.translate(vec2(0.0, 600.0));
        for lines in [&every[..], &others] {
            let places = place(window, low, (false, MENU_WIDTH), lines);
            assert_eq!(places.pane.height(), height(lines));
            assert_eq!(places.pane.bottom(), low.top() - crate::theme::MENU_GAP, "{} lines", lines.len());
        }
    }

    #[test]
    fn the_menu_is_as_wide_as_its_longest_line_needs() {
        // What a line takes beside its words: the row's padding at both ends, the icon, a gap after it, a gap before
        // the key, the key; and the pane's own padding.
        let beside = 2.0 * MENU_PAD + 2.0 * MENU_ROW_PAD + ICON + 2.0 * MENU_ROW_GAP + MENU_KEY_WIDTH;
        // Lines that fit the theme's width: the theme's width.
        let most = f32::INFINITY;
        assert_eq!(width(&[(MenuItem::Update, 40.0), (MenuItem::Remove, 60.0)], most), MENU_WIDTH);
        assert_eq!(width(&[(MenuItem::Update, MENU_WIDTH - beside)], most), MENU_WIDTH);
        // A line whose words need more: as wide as it needs, in whole points.
        assert_eq!(width(&[(MenuItem::AllForks, 220.0), (MenuItem::Update, 40.0)], most), beside + 220.0);
        assert_eq!(width(&[(MenuItem::AllForks, 219.4)], most), beside + 220.0);
        // Migrate's chevron takes its room after the key.
        assert_eq!(width(&[(MenuItem::Migrate, 220.0)], most), beside + 220.0 + MENU_CHEVRON + MENU_ROW_GAP);
        // The demo's menu: the core's longest line needs more than the theme's width, and every line is drawn whole.
        let measured = demo_width();
        assert!(measured > MENU_WIDTH, "{measured}");
        let mut window = demo();
        open_on(&mut window, "api");
        assert!((window.menu_pane().unwrap().width() - measured).abs() < f32::EPSILON);
        // On api and web: every line but Show the forks.
        assert_eq!(lines_of(&window), without_show_forks());
        assert!(!painted(&window, "Show the forks"));
        for item in lines_of(&window) {
            let said = words(item, true, window.repos().menu.as_ref());
            let drawn = window.texts.iter().find(|(words, ..)| words == said);
            assert!(drawn.is_some_and(|(_, _, cut)| !cut), "{said} is cut or missing");
        }
    }

    #[test]
    fn a_line_too_long_for_the_window_is_cut_not_clipped() {
        // A made-up label far longer than the smallest window allows: the menu is as wide as the window leaves it, no
        // wider; it stands whole in the window, and the line's words are cut with an ellipsis to the room left of its
        // key (all of them on hover, `hover_cut`).
        let window = Rect::from_min_size(Pos2::ZERO, vec2(960.0, 600.0));
        let most = widest(window);
        assert_eq!(most, 960.0 - 2.0 * crate::theme::DIALOG_MARGIN);
        assert_eq!(width(&[(MenuItem::AllForks, 2000.0), (MenuItem::Update, 40.0)], most), most);
        // Lines that fit keep the width they need.
        assert_eq!(width(&[(MenuItem::Update, 40.0)], most), MENU_WIDTH);
        let anchor = Rect::from_min_max(pos2(900.0, 120.0), pos2(932.0, 152.0));
        let places = place(window, anchor, (false, most), &MenuItem::ALL);
        assert!(window.contains_rect(places.pane) && (places.pane.width() - most).abs() < f32::EPSILON, "{places:?}");
        let words = "Update the forks of every repository that has them cloned beside it, one after another, a made-up line \
                     far longer than any line of the core's, so long that the smallest window cannot hold it";
        let row = layout(places.pane, &MenuItem::ALL).0[line_of(&MenuItem::ALL, MenuItem::AllForks)];
        let ctx = crate::widgets::tests::context();
        let input = egui::RawInput { screen_rect: Some(window), ..Default::default() };
        let mut drawn = (String::new(), None);
        ctx.run_ui(input, |ui| {
            let face = font(TEXT, FontFamily::Proportional);
            let said = widgets::ellipsis(words, &face, words_room(row, MenuItem::AllForks), ui);
            drawn = (said.clone(), cut_words(ui, row, MenuItem::AllForks, words));
            assert!(widgets::width(ui.painter(), &said, &face) <= words_room(row, MenuItem::AllForks) + 1e-3);
        })
        .drop_without_applying_deltas();
        assert!(drawn.0.ends_with('…') && drawn.0.len() < words.len(), "{:?}", drawn.0);
        assert_eq!(drawn.1.as_deref(), Some(drawn.0.as_str()), "the hover is not given where the words are cut");
        // The demo's own lines are whole at 960: no hover there.
        let row = layout(places.pane, &MenuItem::ALL).0[line_of(&MenuItem::ALL, MenuItem::Update)];
        let mut whole = Some(String::new());
        ctx.run_ui(egui::RawInput { screen_rect: Some(window), ..Default::default() }, |ui| whole = cut_words(ui, row, MenuItem::Update, "Update"))
            .drop_without_applying_deltas();
        assert_eq!(whole, None);
    }

    #[test]
    #[expect(clippy::cast_precision_loss, reason = "places in a window of a few hundred points")]
    fn the_wider_menu_never_leaves_the_smallest_window() {
        let size = vec2(960.0, 600.0);
        let window = Rect::from_min_size(Pos2::ZERO, size);
        let room = window.shrink(crate::theme::DIALOG_MARGIN);
        let width = demo_width();
        let panel = crate::shell::layout(size, true, true).panel;
        let lines = crate::repos_view::lines(&crate::demo::repos());
        // Every row's "…" in the smallest window, and buttons all along its edges and across its middle.
        let mut anchors: Vec<Rect> = lines
            .iter()
            .filter_map(|line| match line {
                crate::repos_view::Line::Repo(repo) => table::dots_rect(panel, &lines, 0.0, &repo.key),
                crate::repos_view::Line::Group(_) => None,
            })
            .collect();
        assert!(anchors.len() >= 8, "the rows in view: {}", anchors.len());
        for x in (0..=960).step_by(16) {
            for y in [0.0, 300.0, 568.0] {
                anchors.push(Rect::from_min_size(pos2(x as f32, y), vec2(32.0, 32.0)).intersect(window));
            }
        }
        for y in (0..=600).step_by(16) {
            for x in [0.0, 480.0, 928.0] {
                anchors.push(Rect::from_min_size(pos2(x, y as f32), vec2(32.0, 32.0)).intersect(window));
            }
        }
        // As the window opens it, with its side menu, on the first row in view and on the last whole one.
        let keys: Vec<String> = lines
            .iter()
            .filter_map(|line| match line {
                crate::repos_view::Line::Repo(repo) => Some(repo.key.clone()),
                crate::repos_view::Line::Group(_) => None,
            })
            .filter(|key| table::dots_rect(panel, &lines, 0.0, key).is_some_and(|dots| dots.height() >= 16.0))
            .collect();
        for key in [keys.first().unwrap(), keys.last().unwrap()] {
            let mut drawn = Window::new(Session::demo(crate::demo::repos()));
            drawn.size = [960.0, 600.0];
            drawn.frame(Vec::new());
            open_on(&mut drawn, key);
            tap(&mut drawn, Key::T, Some("t"));
            let (menu_pane, side_pane) = (drawn.menu_pane().unwrap(), drawn.submenu_pane().expect("the side menu is drawn"));
            assert!(window.contains_rect(menu_pane) && room.contains_rect(side_pane), "{key}: {menu_pane:?} {side_pane:?}");
            let drawn_height = height(&lines_of(&drawn));
            assert_eq!((menu_pane.size(), side_pane.size()), (vec2(width, drawn_height), vec2(SUBMENU_WIDTH, side_height())), "{key}: cut");
        }
        // Every line, and every line but Show the forks.
        let (every, others) = (MenuItem::ALL.to_vec(), without_show_forks());
        for (anchor, menu_lines) in anchors.into_iter().flat_map(|anchor| [(anchor, &every), (anchor, &others)]) {
            for side in [false, true] {
                let places = place(window, anchor, (side, width), menu_lines);
                let what = format!("{places:?} for {anchor:?}, {} lines", menu_lines.len());
                assert!(window.contains_rect(places.pane), "{what}: the menu leaves the window");
                assert_eq!(places.pane.size(), vec2(width, height(menu_lines)), "{what}: the menu is cut");
                if let Some(side) = places.side {
                    assert!(room.contains_rect(side), "{what}: the side menu leaves the window");
                    assert_eq!(side.size(), vec2(SUBMENU_WIDTH, side_height()), "{what}: the side menu is cut");
                }
            }
        }
    }

    #[test]
    fn the_migrate_line_has_its_key_before_its_chevron() {
        let row = Rect::from_min_size(pos2(1168.0, 520.0), vec2(248.0, 32.0));
        // The drawing's `fixed(key, 16)`, then the chevron, 8 apart, the chevron at the row's padding.
        assert_eq!(chevron_centre(row), pos2(1416.0 - MENU_ROW_PAD - MENU_CHEVRON / 2.0, row.center().y));
        assert_eq!(key_right(row, MenuItem::Migrate), 1416.0 - MENU_ROW_PAD - MENU_CHEVRON - MENU_ROW_GAP);
        assert_eq!(key_right(row, MenuItem::Remove), 1416.0 - MENU_ROW_PAD);
    }

    /// The demo's window, a first frame drawn.
    fn demo() -> Window {
        let mut window = Window::new(Session::demo(crate::demo::repos()));
        window.frame(Vec::new());
        window
    }

    /// The place of the "…" of the repository `key` in the window's last frame.
    fn dots(window: &Window, key: &str) -> Rect {
        let layout = window.layout();
        table::dots_rect(layout.panel, &crate::repos_view::lines(window.repos()), 0.0, key).unwrap()
    }

    /// Clicks the "…" of the repository `key`, and the frames after it until the menu is drawn.
    fn open_on(window: &mut Window, key: &str) {
        let at = dots(window, key).center();
        window.click(at);
        window.frame(Vec::new());
        assert!(window.shows(Which::Menu), "the menu is open: {}", window.repos().status);
        assert!(window.painted, "and drawn");
    }

    /// The menu's lines in the last frame, with their places.
    fn rows(window: &Window) -> Vec<Rect> {
        layout(window.menu_pane().expect("the menu was drawn"), &lines_of(window)).0
    }

    #[test]
    fn the_dots_open_the_menu_for_that_row_and_clear_other_ticks() {
        let mut window = demo();
        assert_eq!(window.repos().marked, ["api", "web"]);
        open_on(&mut window, "homelab");
        assert_eq!(window.repos().marked, Vec::<String>::new(), "homelab is not ticked: the ticks are cleared");
        assert_eq!(window.repos().selected.as_deref(), Some("homelab"));
        assert_eq!(window.repos().chosen(), ["homelab"]);
        assert_eq!(window.repos().menu_highlight(), Some(MenuItem::Update));
        // It stands under the button, its right edge on the button's.
        let pane = rows(&window)[0].expand(MENU_PAD);
        let button = dots(&window, "homelab");
        assert_eq!((pane.right(), pane.top()), (button.right(), button.bottom() + crate::theme::MENU_GAP));
        assert_eq!(window.screen_menu(), Some("homelab"), "the screen knows the row");
    }

    #[test]
    fn the_dots_on_a_ticked_row_keep_the_ticks() {
        let mut window = demo();
        open_on(&mut window, "web");
        assert_eq!(window.repos().marked, ["api", "web"]);
        assert_eq!(window.repos().chosen(), ["api", "web"], "the menu is for both");
        assert_eq!(window.repos().selected.as_deref(), Some("web"));
    }

    #[test]
    fn a_letter_runs_its_item_and_closes_the_menu() {
        let mut window = demo();
        open_on(&mut window, "homelab");
        window.typed(Key::W, "w");
        assert_eq!(window.repos().status, HELD);
        assert!(window.repos().mode == CoreMode::List);
        window.frame(Vec::new());
        assert!(!window.open(), "the overlay went with it");
        // A third of a second on egui's clock, so the next click is no double click with the one that opened it.
        for _ in 0..20 {
            window.frame(Vec::new());
        }
        // Esc closes.
        open_on(&mut window, "homelab");
        window.key(Key::Escape);
        assert!(window.repos().mode == CoreMode::List);
        window.frame(Vec::new());
        assert!(!window.open());
    }

    #[test]
    fn keys_do_not_reach_the_table_while_the_menu_is_open() {
        let mut window = demo();
        open_on(&mut window, "homelab");
        let before = (window.repos().marked.clone(), window.repos().selected.clone(), window.repos().list_filter.clone());
        window.typed(Key::Space, " ");
        window.typed(Key::S, "s");
        window.typed(Key::Slash, "/");
        window.frame(vec![Event::Key { key: Key::A, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::COMMAND }]);
        window.key(Key::Tab);
        assert!(window.shows(Which::Menu));
        assert_eq!((window.repos().marked.clone(), window.repos().selected.clone(), window.repos().list_filter.clone()), before);
        assert_eq!(window.ctx.memory(Memory::focused), None, "Tab gave the focus to nothing");
        // The arrows move the menu's highlight, not the table's.
        window.key(Key::ArrowDown);
        window.key(Key::ArrowDown);
        assert_eq!(window.repos().menu_highlight(), Some(MenuItem::Github));
        window.key(Key::End);
        assert_eq!(window.repos().menu_highlight(), Some(MenuItem::Remove));
        window.key(Key::ArrowDown);
        assert_eq!(window.repos().menu_highlight(), Some(MenuItem::Remove), "it stops at the end");
        window.key(Key::Home);
        window.key(Key::ArrowUp);
        assert_eq!(window.repos().menu_highlight(), Some(MenuItem::Update));
        assert_eq!(window.repos().selected.as_deref(), Some("homelab"));
    }

    #[test]
    fn a_click_outside_closes_the_menu_and_goes_no_further() {
        let mut window = demo();
        open_on(&mut window, "homelab");
        // On another row's "…": the menu closes and no other opens, nothing is picked.
        let other = dots(&window, "notes").center();
        window.click(other);
        assert!(window.repos().mode == CoreMode::List);
        assert_eq!(window.repos().selected.as_deref(), Some("homelab"));
        window.frame(Vec::new());
        assert!(!window.open());
    }

    #[test]
    fn the_pointer_moves_the_highlight_and_a_click_runs_the_line() {
        let mut window = demo();
        open_on(&mut window, "homelab");
        let lines = rows(&window);
        window.frame(vec![Event::PointerMoved(lines[3].center())]);
        window.frame(Vec::new());
        assert_eq!(window.repos().menu_highlight(), Some(MenuItem::Group));
        // A key moves it on while the pointer rests; one highlight only.
        window.key(Key::ArrowDown);
        assert_eq!(window.repos().menu_highlight(), Some(MenuItem::CopyPath));
        // The click runs the line under it, Move to a group (a dialog), not the highlighted Copy the path (held).
        window.click(lines[3].center());
        assert!(window.shows(Which::Group), "{}", window.repos().status);
        assert_ne!(window.repos().status, HELD);
    }

    /// A press and release at `at`, at the times `pressed` and `pressed + 0.05` seconds.
    fn click_at_time(window: &mut Window, at: Pos2, pressed: f64) {
        let button = |down| Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed: down, modifiers: Modifiers::NONE };
        window.frame_at(vec![Event::PointerMoved(at)], Some(pressed - 0.01));
        window.frame_at(vec![button(true)], Some(pressed));
        window.frame_at(vec![button(false)], Some(pressed + 0.05));
    }

    /// Opens the menu on `key` at egui's clock 0 to 1 seconds, so the clicks after it start afresh.
    fn open_at_time(window: &mut Window, key: &str) {
        let at = dots(window, key).center();
        click_at_time(window, at, 0.5);
        window.frame_at(Vec::new(), Some(0.6));
        window.frame_at(Vec::new(), Some(0.7));
        assert!(window.shows(Which::Menu));
    }

    /// The buttons of the dialog `probe` shows, placed as offsets from its window's centre: a dialog stands centred,
    /// so in a window of another size its buttons are the same offsets from that window's centre.
    fn button_offsets(probe: &Window) -> Vec<(Rect, String)> {
        let centre = Rect::from_min_size(Pos2::ZERO, vec2(probe.size[0], probe.size[1])).center().to_vec2();
        probe.buttons().into_iter().map(|(place, words)| (place.translate(-centre), words)).collect()
    }

    /// A window size, a row among `keys` of `repos` and a point where the line `item` of the menu of `menu_lines`,
    /// opened on that row, lies over one of `buttons` (offsets from the window's centre): where a double click on that
    /// line has its second click on that button. Looked for in the window sizes `widths` by `heights`.
    ///
    /// # Panics
    /// When no window size of those puts the line over a button.
    fn overlap(
        repos: &Repos,
        keys: &[&str],
        (menu_lines, item): (&[MenuItem], MenuItem),
        buttons: &[(Rect, String)],
        (widths, heights): (&[u16], &[u16]),
    ) -> ([f32; 2], String, Pos2, String) {
        find_overlap(repos, keys, (menu_lines, item), buttons, (widths, heights))
            .unwrap_or_else(|| panic!("no window size puts the line {item:?} of a menu of {} lines over a button", menu_lines.len()))
    }

    /// [`overlap`], none when no window size puts the line over a button.
    fn find_overlap(
        repos: &Repos,
        keys: &[&str],
        (menu_lines, item): (&[MenuItem], MenuItem),
        buttons: &[(Rect, String)],
        (widths, heights): (&[u16], &[u16]),
    ) -> Option<([f32; 2], String, Pos2, String)> {
        let lines = crate::repos_view::lines(repos);
        let menu_width = demo_width();
        for &width in widths {
            for &height in heights {
                let size = vec2(f32::from(width), f32::from(height));
                let screen = Rect::from_min_size(Pos2::ZERO, size);
                let panel = crate::shell::layout(size, true, true).panel;
                for key in keys {
                    let Some(anchor) = table::dots_rect(panel, &lines, 0.0, key) else { continue };
                    let row = layout(place(screen, anchor, (false, menu_width), menu_lines).pane, menu_lines).0[line_of(menu_lines, item)];
                    for (button, words) in buttons {
                        let both = row.intersect(button.translate(screen.center().to_vec2()));
                        if both.width() > 4.0 && both.height() > 4.0 {
                            return Some(([size.x, size.y], (*key).to_owned(), both.center(), words.clone()));
                        }
                    }
                }
            }
        }
        None
    }

    /// A double click at `at`: its first click at egui's clock 5.0, its second at 5.2, `between` run after the
    /// first click's release (egui's clock standing still).
    fn double_click(window: &mut Window, at: Pos2, between: impl FnOnce(&mut Window)) {
        click_at_time(window, at, 5.0);
        between(window);
        click_at_time(window, at, 5.2);
        window.frame_at(Vec::new(), Some(5.3));
    }

    #[test]
    fn the_second_click_of_a_double_click_on_remove_presses_no_button_of_its_dialog() {
        let mut probe = demo();
        probe.session.repos_mut().unwrap().begin_remove();
        probe.frame(Vec::new());
        let buttons = button_offsets(&probe);
        let (size, key, at, words) = overlap(
            probe.repos(),
            &["api", "web"],
            (&without_show_forks(), MenuItem::Remove),
            &buttons,
            (&(520..=760).step_by(20).collect::<Vec<_>>(), &(800..=1600).step_by(25).collect::<Vec<_>>()),
        );
        let mut window = Window::new(Session::demo(crate::demo::repos()));
        window.size = size;
        window.frame(Vec::new());
        open_at_time(&mut window, &key);
        assert!(row_of(&window, MenuItem::Remove).contains(at), "the point is on Remove…");
        double_click(&mut window, at, |window| {
            window.frame_at(Vec::new(), Some(5.1));
            assert!(window.shows(Which::Remove));
            assert!(window.buttons().iter().any(|(place, said)| *said == words && place.contains(at)), "the point is on {words}");
        });
        assert!(window.shows(Which::Remove), "the second click pressed {words}");
        assert_ne!(window.repos().status, HELD, "the second click pressed {words}");
        assert_eq!(window.repos().installed.len(), 12);
        // A click of its own, later, is one.
        click_at_time(&mut window, at, 9.0);
        window.frame_at(Vec::new(), Some(9.1));
        assert!(!window.shows(Which::Remove), "a click of its own on {words} did nothing");
    }

    #[test]
    fn the_second_click_of_a_double_click_on_update_neither_hides_nor_cancels_the_run() {
        let _live = crate::session::tests::live_git();
        // Enough rows that a row's menu reaches down to the progress dialog's buttons.
        let owned: Vec<String> = (0..18).map(|index| format!("r{index:02}")).collect();
        let names: Vec<&str> = owned.iter().map(String::as_str).collect();
        // The progress dialog of a run of all of them, as it stands while the run goes: Cancel and Hide.
        let mut probe = Window::new(crate::dialogs::testing::session_with(crate::dialogs::testing::run(&names, 1)));
        probe.frame(Vec::new());
        assert_eq!(probe.said(), ["Cancel", "Hide"]);
        let buttons = button_offsets(&probe);
        let (_root, settings) = behind("menu-double", &names);
        let mut window = live(settings, names.len());
        window.session.repos_mut().unwrap().marked = names.iter().map(|name| (*name).to_owned()).collect();
        let (size, key, at, words) = overlap(
            window.repos(),
            &names,
            (&without_show_forks(), MenuItem::Update),
            &buttons,
            (&(900..=1120).step_by(10).collect::<Vec<_>>(), &(900..=1400).step_by(10).collect::<Vec<_>>()),
        );
        window.size = size;
        window.frame(Vec::new());
        open_at_time(&mut window, &key);
        assert!(rows(&window)[0].contains(at), "the point is on Update");
        double_click(&mut window, at, |window| {
            // egui's clock stands still while the run starts and its dialog opens.
            let mut tick = 5.06;
            while !window.shows(Which::Progress) || !window.painted {
                window.session.tick();
                window.frame_at(Vec::new(), Some(tick));
                tick += 0.0001;
                assert!(tick < 5.1, "the dialog did not open");
            }
            assert!(window.buttons().iter().any(|(place, said)| *said == words && place.contains(at)), "the point is on {words}");
        });
        assert!(window.shows(Which::Progress), "the second click pressed {words}");
        assert!(!window.job().cancelling, "the second click pressed {words}");
        // A click of its own, later, is one.
        click_at_time(&mut window, at, 9.0);
        window.frame_at(Vec::new(), Some(9.1));
        assert!(!window.shows(Which::Progress) || window.job().cancelling, "a click of its own on {words} did nothing");
        window.session.close();
    }

    #[test]
    fn a_double_click_made_on_an_open_dialog_is_a_click() {
        // The group dialog, opened by the core (no click): a quick double click on Cancel presses it once, on its
        // first click; the first click after opening is never held back.
        let mut window = demo();
        window.session.repos_mut().unwrap().open_group_prompt();
        window.frame_at(Vec::new(), Some(1.0));
        window.frame_at(Vec::new(), Some(1.1));
        assert!(window.shows(Which::Group));
        let (cancel, _) = window.buttons().into_iter().find(|(_, words)| *words == "Cancel").unwrap();
        click_at_time(&mut window, cancel.center(), 5.0);
        assert!(!window.shows(Which::Group), "the first click after opening did nothing");
        click_at_time(&mut window, cancel.center(), 5.2);
        window.frame_at(Vec::new(), Some(5.3));
        assert!(window.repos().mode == CoreMode::List);
    }

    #[test]
    fn a_resting_pointer_does_not_choose_the_line_enter_runs() {
        let mut window = demo();
        window.session.repos_mut().unwrap().clear_marks();
        window.session.repos_mut().unwrap().pick("recipes");
        // The pointer rests where the menu's Remove line will stand.
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(1440.0, 900.0));
        // Its forks are not cloned: every line but Show the forks.
        let others = without_show_forks();
        let remove = layout(place(screen, dots(&window, "recipes"), (false, demo_width()), &others).pane, &others).0
            [line_of(&others, MenuItem::Remove)]
        .center();
        window.frame(vec![Event::PointerMoved(remove)]);
        window.frame(Vec::new());
        window.key(Key::Enter);
        window.frame(Vec::new());
        assert!(window.shows(Which::Menu));
        assert_eq!(row_of(&window, MenuItem::Remove).center(), remove, "the pointer is over Remove");
        assert_eq!(window.repos().menu_highlight(), Some(MenuItem::Update), "the resting pointer moved the highlight");
        // The Enter that opened it comes up, and a second one runs the highlighted line.
        window.frame(vec![Event::Key { key: Key::Enter, physical_key: None, pressed: false, repeat: false, modifiers: Modifiers::NONE }]);
        window.key(Key::Enter);
        assert!(window.repos().mode == CoreMode::List, "Enter ran Remove, not Update");
        assert_eq!(window.repos().status, HELD, "Enter did not run Update");
    }

    #[test]
    fn enter_runs_the_line_the_core_highlights() {
        // The core's highlight is drawn on its line. On homelab, whose forks are not cloned, Show the forks is not
        // shown: the core does not highlight it, Down from the pull requests goes to Clone the forks, and Enter runs
        // the highlighted line.
        let mut window = demo();
        open_on(&mut window, "homelab");
        assert_eq!(lines_of(&window), without_show_forks());
        assert!(!painted(&window, "Show the forks"));
        window.session.repos_mut().unwrap().highlight_menu(MenuItem::PullRequests);
        window.session.repos_mut().unwrap().highlight_menu(MenuItem::ShowForks);
        window.frame(Vec::new());
        assert_eq!(lit(&window), [row_of(&window, MenuItem::PullRequests)]);
        window.key(Key::ArrowDown);
        assert_eq!(window.repos().menu_highlight(), Some(MenuItem::Forks));
        assert_eq!(lit(&window), [row_of(&window, MenuItem::Forks)]);
        window.key(Key::ArrowUp);
        window.key(Key::Enter);
        assert!(window.repos().mode == CoreMode::List && window.repos().menu.is_none() && window.repos().forks.is_none());
        assert_eq!(window.repos().status, HELD, "Enter did not run the pull requests");
    }

    /// The core's refusal of "Show the forks" for more than one repository, reached by the key F on the table.
    const ONE_REPOSITORY: &str = "Highlight one repository to see its forks.";

    #[test]
    fn show_the_forks_leaves_the_core_as_run_menu_does() {
        // On api alone (its forks held), on homelab alone (not cloned), and on the ticked api and web: the window's
        // line leaves the core's menu, mode, ticks, highlight and forks as `run_menu` does. Only on api is it shown:
        // elsewhere it runs nothing, the menu stays and nothing is said.
        for (row, ticked) in [("api", false), ("homelab", false), ("api", true)] {
            let open = |repos: &mut Repos| {
                if !ticked {
                    repos.clear_marks();
                }
                crate::repos_screen::open_menu(repos, row);
                repos.highlight_menu(MenuItem::ShowForks);
            };
            let (mut window_way, mut core_way) = (crate::demo::repos(), crate::demo::repos());
            open(&mut window_way);
            open(&mut core_way);
            let stamp = window_way.status_stamp();
            run(&mut window_way, MenuItem::ShowForks);
            core_way.run_menu(MenuItem::ShowForks);
            let what = format!("{row}, ticked {ticked}");
            let state = |repos: &Repos| {
                (
                    repos.mode == CoreMode::List,
                    repos.menu.is_none(),
                    repos.marked.clone(),
                    repos.selected.clone(),
                    repos.forks.as_ref().map(|view| view.repo.clone()),
                    repos.status_error,
                    repos.menu_highlight(),
                )
            };
            assert_eq!(state(&window_way), state(&core_way), "{what}");
            assert_eq!(window_way.status_stamp(), core_way.status_stamp(), "{what}");
            if (row, ticked) == ("api", false) {
                assert_eq!(window_way.forks.as_ref().map(|view| view.repo.as_str()), Some("api"), "{what}");
                assert_eq!(window_way.status, core_way.status, "{what}");
            } else {
                assert!(window_way.mode == CoreMode::Menu && window_way.menu.is_some() && window_way.forks.is_none(), "{what}");
                assert_eq!(window_way.status_stamp(), stamp, "{what}: something was said");
                assert_eq!(window_way.menu_highlight(), Some(MenuItem::Update), "{what}");
            }
        }
    }

    /// How "Show the forks" is chosen in the hand-over to the forks screen.
    #[derive(Clone, Copy, Debug)]
    enum Chose {
        Enter,
        Letter,
        Click,
        DoubleClick,
    }

    #[test]
    fn show_the_forks_opens_them_and_that_press_does_nothing_there() {
        use crate::forks_screen::tests::Win;
        for by in [Chose::Enter, Chose::Letter, Chose::Click, Chose::DoubleClick] {
            let mut win = Win::new(Session::demo(crate::demo::repos()));
            win.step = 0.02;
            win.repos_mut().clear_marks();
            let at = win.dots("api").center();
            win.click(at);
            win.frame(Vec::new());
            assert!(win.repos().mode == CoreMode::Menu, "{by:?}: the menu did not open");
            assert_eq!(win.repos().chosen(), ["api"]);
            // Its forks are held: every line, Show the forks among them.
            let lines = shown(win.repos());
            assert_eq!(lines, MenuItem::ALL);
            let line = layout(win.menu.expect("the menu was placed"), &lines).0[line_of(&lines, MenuItem::ShowForks)];
            // What opening them alone says, on the same demo.
            let stamp = win.repos().status_stamp();
            let mut probe = crate::demo::repos();
            probe.clear_marks();
            probe.pick("api");
            let before = probe.status_stamp();
            probe.open_forks_plain();
            let opening = probe.status_stamp() - before;
            let held = |win: &mut Win, key: Key, text: Option<&str>| {
                let down = |repeat| {
                    let mut events = vec![Event::Key { key, physical_key: None, pressed: true, repeat, modifiers: Modifiers::NONE }];
                    events.extend(text.map(|text| Event::Text(text.to_owned())));
                    events
                };
                win.frame(down(false));
                for _ in 0..5 {
                    win.frame(down(true));
                }
                win.frame(vec![Event::Key { key, physical_key: None, pressed: false, repeat: false, modifiers: Modifiers::NONE }]);
            };
            match by {
                Chose::Enter => {
                    for _ in 0..line_of(&lines, MenuItem::ShowForks) {
                        win.key(Key::ArrowDown, None);
                    }
                    assert_eq!(win.repos().menu_highlight(), Some(MenuItem::ShowForks));
                    held(&mut win, Key::Enter, None);
                }
                Chose::Letter => held(&mut win, Key::F, Some("f")),
                Chose::Click => win.click(line.center()),
                Chose::DoubleClick => {
                    win.click(line.center());
                    win.click(line.center());
                }
            }
            for _ in 0..3 {
                win.frame(Vec::new());
            }
            let what = format!("{by:?}");
            assert!(win.repos().forks.is_some() && win.plan.is_some(), "{what}: the forks are not shown: {}", win.repos().status);
            assert!(!overlay::is_open(&win.ctx) && win.menu.is_none(), "{what}: the menu is still there");
            // The point that chose the line lies on a fork's row: a press reaching the screen would have picked it.
            let plan = win.plan.clone().unwrap();
            assert!(plan.rows.iter().any(|row| win.row(&row.owner).contains(line.center())), "{what}: the line lies on no row of the forks");
            // Nothing was done there: no fork picked or opened, no filter typed into, no way back taken.
            let view = win.view();
            assert_eq!((view.selected.clone(), view.filter.as_str(), view.filtering, view.changed_only), (None, "", false, false), "{what}");
            assert!(!win.typing(), "{what}: the forks' filter has the keyboard");
            assert_eq!(win.repos().status_stamp(), stamp + opening, "{what}: the press said or ran something on the forks: {}", win.repos().status);
            assert_ne!(win.repos().status, HELD, "{what}");
        }
    }

    #[test]
    fn a_menu_for_several_or_without_cloned_forks_has_no_show_the_forks_and_its_letter_does_nothing() {
        let mut window = demo();
        open_on(&mut window, "api");
        assert_eq!(window.repos().chosen(), ["api", "web"]);
        // For several, though api's forks are cloned: not shown, and its letter does nothing.
        assert_eq!(lines_of(&window), without_show_forks());
        assert!(!painted(&window, "Show the forks"));
        let stamp = window.repos().status_stamp();
        window.typed(Key::F, "f");
        window.frame(Vec::new());
        assert!(window.repos().mode == CoreMode::Menu && window.shows(Which::Menu) && window.repos().forks.is_none());
        assert_eq!(window.repos().status_stamp(), stamp, "something was said: {}", window.repos().status);
        assert_eq!(window.repos().marked, ["api", "web"], "the ticks stay");
        // The key F on the table still says to highlight one.
        let mut window = demo();
        window.typed(Key::F, "f");
        window.frame(Vec::new());
        assert_eq!((window.repos().status.as_str(), window.repos().status_error), (ONE_REPOSITORY, true));
        let status = crate::repos_screen::status(&window.session).unwrap();
        assert_eq!((status.text.as_str(), status.error), (ONE_REPOSITORY, true), "the status line shows the core's words");
        // Opened on a row that is not ticked, the other ticks go and the menu is for that row alone: the core looks
        // for its forks; homelab has none cloned, so its menu has no Show the forks either.
        let mut window = demo();
        window.session.repos_mut().unwrap().toggle_mark_of("web");
        open_on(&mut window, "homelab");
        assert_eq!((window.repos().marked.clone(), window.repos().chosen()), (Vec::<String>::new(), vec!["homelab".to_owned()]));
        assert_eq!(lines_of(&window), without_show_forks());
        let stamp = window.repos().status_stamp();
        window.typed(Key::F, "f");
        window.frame(Vec::new());
        assert!(window.repos().mode == CoreMode::Menu && window.repos().forks.is_none());
        assert_eq!(window.repos().status_stamp(), stamp);
        // On api alone, whose forks are cloned, it is shown.
        let mut window = demo();
        window.session.repos_mut().unwrap().clear_marks();
        open_on(&mut window, "api");
        assert_eq!(lines_of(&window), MenuItem::ALL);
        assert!(painted(&window, "Show the forks"));
    }

    #[test]
    fn the_menu_says_update_when_the_forks_are_there() {
        // On api alone, whose forks the demo holds: "Update the forks"; on homelab, which has none, and on api and
        // web together (web has none): "Clone the forks". Each in the core's words for that menu.
        for (row, ticked, said) in [("api", false, "Update the forks"), ("homelab", false, "Clone the forks"), ("api", true, "Clone the forks")] {
            let mut window = demo();
            if !ticked {
                window.session.repos_mut().unwrap().clear_marks();
            }
            open_on(&mut window, row);
            let core = window.repos().menu.as_ref().unwrap().label(MenuItem::Forks);
            assert_eq!(core, said, "{row}");
            assert!(painted(&window, said), "{row}: {said} is not drawn");
            let other = if said == "Clone the forks" { "Update the forks" } else { "Clone the forks" };
            assert!(!painted(&window, other), "{row}: {other} is drawn");
            // Its line runs what the core runs for it: held, the core says so.
            window.typed(Key::N, "n");
            assert_eq!(window.repos().status, HELD, "{row}");
            assert!(window.repos().mode == CoreMode::List, "{row}");
        }
    }

    #[test]
    fn the_fork_letters_run_their_lines_once() {
        // n and a, each held: the held core refuses the run once, and the menu closes; held on, they do nothing on the
        // table under it (a is Add there, which the press that closed the menu must not open).
        for (key, letter) in [(Key::N, "n"), (Key::A, "a")] {
            let mut window = demo();
            window.session.repos_mut().unwrap().clear_marks();
            open_on(&mut window, "api");
            let stamp = window.repos().status_stamp();
            window.frame(vec![key_down(key, false), Event::Text(letter.to_owned())]);
            for _ in 0..5 {
                window.frame(vec![key_down(key, true), Event::Text(letter.to_owned())]);
            }
            window.frame(vec![key_up(key)]);
            window.frame(Vec::new());
            assert_eq!(window.repos().status, HELD, "{letter}");
            assert_eq!(window.repos().status_stamp(), stamp + 1, "{letter} ran more than once");
            assert!(window.repos().mode == CoreMode::List && !window.open(), "{letter}: {:?} opened", which_open(&window));
        }
        // While the side menu is open, the forks' letters do nothing (f is the side menu's own Move).
        for (key, letter) in [(Key::N, "n"), (Key::A, "a")] {
            let mut window = side_open_on_homelab();
            tap(&mut window, key, Some(letter));
            assert!(window.shows(Which::Menu) && window.repos().migrate_highlight().is_some(), "{letter} acted in the side menu");
            assert_ne!(window.repos().status, HELD, "{letter}");
        }
    }

    /// Which dialog the core's mode asks for in `window`, for a message.
    fn which_open(window: &Window) -> Option<Which> {
        crate::dialogs::which(window.repos())
    }

    #[test]
    fn clone_the_forks_starts_the_run_for_the_chosen_rows() {
        // Held: the core refuses the run of the chosen rows, and of every repository's forks, saying so.
        for item in [MenuItem::Forks, MenuItem::AllForks] {
            let mut window = demo();
            open_on(&mut window, "api");
            let letter = item.key().to_string();
            window.typed(Key::from_name(&letter.to_uppercase()).unwrap(), &letter);
            assert_eq!(window.repos().status, HELD, "{item:?}");
            assert!(window.repos().queue.is_empty() && window.repos().job.is_none() && !window.repos().busy, "{item:?}");
            assert_eq!(window.repos().marked, ["api", "web"], "{item:?}: the held core keeps the ticks");
        }
        // Live, with GitHub held and the forks from local repositories: N on api, whose forks are not cloned, runs
        // the fetch in the progress dialog, which counts the forks; the forks folder is there after it, and the menu
        // then offers to update them.
        let _live = crate::session::tests::live_git();
        // Should the rewrite of GitHub's address to the folder be wrong, git reaches no network: it may use no
        // transport but the local one.
        let _local = devassist_core::repos::gitops::local_git_only();
        let forks = LocalForks::new("menu-clone");
        let asks = TOKEN_ASKS.load(std::sync::atomic::Ordering::SeqCst);
        let mut window = forks.window();
        window.frame(Vec::new());
        assert!(!devassist_core::repos::gitops::forks_cloned(&forks.api()), "the forks are cloned already");
        open_on(&mut window, "api");
        assert_eq!(window.repos().menu.as_ref().unwrap().label(MenuItem::Forks), "Clone the forks");
        window.typed(Key::N, "n");
        until(&mut window, "open", |window| window.shows(Which::Progress) && window.painted);
        until(&mut window, "ended", |window| window.repos().job.as_ref().is_some_and(|job| !job.running()) && !window.repos().busy);
        let job = window.job();
        assert!(matches!(job.result, Some(Ok(_))), "{:?} {:?}", job.result, job.items[0].output);
        assert_eq!(job.items.iter().map(|item| item.name.as_str()).collect::<Vec<_>>(), ["api"]);
        window.frame(Vec::new());
        let count = window.texts.iter().find(|(words, ..)| words.ends_with(" at a time")).map(|(words, ..)| words.clone());
        assert!(count.as_deref().is_some_and(|count| count.starts_with("2 of 2 forks, ")), "the dialog does not count the forks: {count:?}");
        assert!(devassist_core::repos::gitops::forks_cloned(&forks.api()), "the forks folder is not there");
        // Closed, the menu on api says the run is now an update.
        window.press("Close");
        window.frame(Vec::new());
        assert!(!window.open());
        for _ in 0..20 {
            window.frame(Vec::new());
        }
        open_on(&mut window, "api");
        assert_eq!(window.repos().menu.as_ref().unwrap().label(MenuItem::Forks), "Update the forks");
        assert!(painted(&window, "Update the forks"));
        window.session.close();
        assert_eq!(TOKEN_ASKS.load(std::sync::atomic::Ordering::SeqCst), asks, "a token for GitHub was asked for");
    }

    /// How often a test's core asked for a token for GitHub ([`no_token`]).
    static TOKEN_ASKS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

    /// The token source of the tests that fetch forks from this disk: it counts the asks and gives none.
    fn no_token() -> Option<String> {
        TOKEN_ASKS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        None
    }

    /// `key` (typing `text`) pressed in the menu at egui's clock `time` and held while the run its line starts opens
    /// its progress dialog, and on: the held key closes, hides and cancels nothing there.
    fn held_into_the_dialog(window: &mut Window, key: Key, text: Option<&str>, time: f64, what: &str) {
        let down = |repeat| {
            let mut events = vec![Event::Key { key, physical_key: None, pressed: true, repeat, modifiers: Modifiers::NONE }];
            events.extend(text.map(|text| Event::Text(text.to_owned())));
            events
        };
        let mut time = time;
        window.frame_at(down(false), Some(time));
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(180);
        while !window.shows(Which::Progress) || !window.painted {
            assert!(std::time::Instant::now() < deadline, "{what}: the dialog did not open");
            window.session.tick();
            time += 0.03;
            window.frame_at(down(true), Some(time));
        }
        for _ in 0..6 {
            time += 0.03;
            window.frame_at(down(true), Some(time));
            assert!(window.shows(Which::Progress), "{what}: the held key closed or hid the dialog");
            assert!(!window.job().cancelling, "{what}: the held key cancelled the run");
        }
        window.frame_at(vec![Event::Key { key, physical_key: None, pressed: false, repeat: false, modifiers: Modifiers::NONE }], Some(time + 0.03));
    }

    /// Where the pointer and the keys go in [`a_press_that_starts_a_forks_run_presses_nothing_in_its_dialog`].
    #[derive(Clone, Copy, Debug)]
    enum Starts {
        /// The line's letter, held.
        HeldLetter,
        /// Enter on the highlighted line, held.
        HeldEnter,
        /// A double click on the line.
        DoubleClick,
    }

    #[test]
    fn a_press_that_starts_a_forks_run_presses_nothing_in_its_dialog() {
        // Live, the forks from this disk, GitHub held, git held to local folders: "Clone the forks" (then "Update the
        // forks") and the all-forks line, each by a held letter, a held Enter and a double click whose second click
        // lands on a button of the progress dialog that opens. The run goes on to its end: the press neither cancels
        // it nor hides or closes its dialog.
        use crate::dialogs::testing::{fetch_session, run, session_with};
        let _live = crate::session::tests::live_git();
        let _local = devassist_core::repos::gitops::local_git_only();
        let forks = LocalForks::new("menu-forks-press");
        let asks = TOKEN_ASKS.load(std::sync::atomic::Ordering::SeqCst);
        // The dialog's buttons as it opens (no count yet) and once it counts: the double click's second click is on a
        // button that stands there in both.
        let offsets = |session: Session| {
            let mut probe = Window::new(session);
            probe.frame(Vec::new());
            probe.frame(Vec::new());
            button_offsets(&probe)
        };
        let plain = offsets(session_with(run(&["api"], 1)));
        let into = forks.api().with_file_name("api-fork");
        let counted = offsets(fetch_session(&[
            (devassist_core::repos::forklines::total(2, &into), false),
            (devassist_core::repos::forklines::fetching(0, 2), true),
        ]));
        let both: Vec<(Rect, String)> = plain
            .iter()
            .filter_map(|(rect, words)| counted.iter().find(|(_, other)| other == words).map(|(other, _)| (rect.intersect(*other), words.clone())))
            .filter(|(rect, _)| rect.width() > 8.0 && rect.height() > 8.0)
            .collect();
        assert!(!both.is_empty(), "no button stands in the same place before and after the count: {plain:?} {counted:?}");
        let mut window = forks.window();
        let mut clock = 10.0;
        for item in [MenuItem::Forks, MenuItem::AllForks] {
            for by in [Starts::HeldLetter, Starts::HeldEnter, Starts::DoubleClick] {
                let what = format!("{item:?} by {by:?}");
                // Once a run has cloned api's forks, its menu shows them too.
                let menu_lines =
                    if devassist_core::repos::gitops::forks_cloned(&forks.api()) { MenuItem::ALL.to_vec() } else { without_show_forks() };
                let found = find_overlap(
                    window.repos(),
                    &["api"],
                    (&menu_lines, item),
                    &both,
                    (&(960..=1400).step_by(20).collect::<Vec<_>>(), &(600..=1400).step_by(10).collect::<Vec<_>>()),
                );
                // Before the first run has cloned api's forks its menu has no Show the forks, and Clone the forks stands
                // too high to lie over the dialog's buttons in any window from 600 high: a held key needs no such
                // place, so the window keeps its size. A double click always has one.
                assert!(found.is_some() || !matches!(by, Starts::DoubleClick), "{what}: no window size puts the line over a button");
                let (size, _, at, words) = found.unwrap_or((window.size, String::new(), Pos2::ZERO, String::new()));
                window.size = size;
                window.frame_at(Vec::new(), Some(clock));
                let dots = dots(&window, "api").center();
                click_at_time(&mut window, dots, clock + 0.5);
                window.frame_at(Vec::new(), Some(clock + 0.6));
                window.frame_at(Vec::new(), Some(clock + 0.7));
                assert!(window.shows(Which::Menu), "{what}: no menu");
                match by {
                    Starts::HeldLetter | Starts::HeldEnter => {
                        let (key, text) = if let Starts::HeldLetter = by {
                            let letter = item.key().to_string();
                            (Key::from_name(&letter.to_uppercase()).unwrap(), Some(letter))
                        } else {
                            window.session.repos_mut().unwrap().highlight_menu(item);
                            window.frame_at(Vec::new(), Some(clock + 0.8));
                            (Key::Enter, None)
                        };
                        held_into_the_dialog(&mut window, key, text.as_deref(), clock + 1.0, &what);
                    }
                    Starts::DoubleClick => {
                        assert_eq!(lines_of(&window), menu_lines, "{what}: not the lines looked for");
                        assert!(row_of(&window, item).contains(at), "{what}: the point is not on the line");
                        click_at_time(&mut window, at, clock + 5.0);
                        // egui's clock stands still while the run starts and its dialog opens.
                        let mut time = clock + 5.06;
                        while !window.shows(Which::Progress) || !window.painted {
                            window.session.tick();
                            window.frame_at(Vec::new(), Some(time));
                            time += 0.0001;
                            assert!(window.repos().status != HELD, "{what}: the run was refused");
                        }
                        assert!(
                            window.buttons().iter().any(|(place, said)| *said == words && place.contains(at)),
                            "{what}: the point is not on {words}"
                        );
                        click_at_time(&mut window, at, clock + 5.2);
                        window.frame_at(Vec::new(), Some(clock + 5.3));
                    }
                }
                assert!(window.shows(Which::Progress), "{what}: the press closed or hid the dialog");
                assert!(!window.job().cancelling, "{what}: the press cancelled the run");
                until(&mut window, "ended", |window| window.repos().job.as_ref().is_some_and(|job| !job.running()) && !window.repos().busy);
                let job = window.job();
                assert!(matches!(job.result, Some(Ok(_))), "{what}: {:?} {:?}", job.result, job.items[0].output);
                assert!(window.shows(Which::Progress), "{what}: the dialog went before its run ended");
                clock += 20.0;
                let close = window.buttons().into_iter().find(|(_, said)| said == "Close").map(|(place, _)| place.center());
                click_at_time(&mut window, close.unwrap_or_else(|| panic!("{what}: no Close")), clock);
                for step in 1..=10 {
                    window.frame_at(Vec::new(), Some(clock + 0.05 * f64::from(step)));
                }
                assert!(!window.open(), "{what}: Close left the dialog open");
                clock += 20.0;
            }
        }
        assert!(devassist_core::repos::gitops::forks_cloned(&forks.api()));
        window.session.close();
        assert_eq!(TOKEN_ASKS.load(std::sync::atomic::Ordering::SeqCst), asks, "a token for GitHub was asked for");
    }

    /// An original "on GitHub" with two forks that have commits of their own, all on this disk, and a checkout of the
    /// original, api, whose origin names GitHub while git is sent to the folder: a fetch of api's forks, given the
    /// list of them ([`LocalForks::remotes`]), asks GitHub nothing. Removed when dropped.
    struct LocalForks(crate::dialogs::testing::Temp);

    impl LocalForks {
        fn new(name: &str) -> LocalForks {
            use crate::dialogs::testing::{Temp, git};
            let root = Temp(std::env::temp_dir().join(format!("devassist-gui-{name}-{}", std::process::id())));
            let _ = std::fs::remove_dir_all(&root.0);
            std::fs::create_dir_all(&root.0).unwrap();
            let commit = |dir: &std::path::Path, name: &str| {
                std::fs::write(dir.join(name), name).unwrap();
                git(dir, &["add", name]);
                git(dir, &["commit", "-q", "-m", name]);
            };
            let ada = root.0.join("ada");
            std::fs::create_dir_all(&ada).unwrap();
            git(&ada, &["init", "-q", "-b", "main"]);
            commit(&ada, "one");
            for fork in ["bob", "eve"] {
                git(&root.0, &["clone", "-q", ada.to_str().unwrap(), fork]);
                commit(&root.0.join(fork), &format!("{fork}s"));
            }
            git(&root.0, &["clone", "-q", ada.to_str().unwrap(), "api"]);
            let api = root.0.join("api");
            let github = "https://github.com/ada/api.git";
            git(&api, &["remote", "set-url", "origin", github]);
            git(&api, &["config", &format!("url.{}.insteadOf", ada.display().to_string().replace('\\', "/")), github]);
            // A window another test closed asked its git to stop: that ask is not this test's.
            devassist_core::sys::process::clear_cancel();
            LocalForks(root)
        }

        fn api(&self) -> std::path::PathBuf {
            self.0.0.join("api")
        }

        /// The settings that manage api alone, in the temporary folder.
        fn settings(&self) -> devassist_core::config::Settings {
            devassist_core::config::Settings {
                owners_explicit: true,
                update_check: false,
                update_check_now: false,
                ..devassist_core::config::Settings::for_folder(vec![self.api()], self.0.0.join("devassist.toml"))
            }
        }

        /// The accounts and their repositories on this disk, the original's among them.
        fn remotes(&self) -> Vec<(&'static str, std::path::PathBuf)> {
            ["ada", "bob", "eve"].map(|owner| (owner, self.0.0.join(owner))).into()
        }

        /// A live window on api, read: GitHub held, the forks' list from [`LocalForks::remotes`], and a token
        /// source that counts its asks and gives none ([`no_token`]).
        fn window(&self) -> Window {
            let mut repos = Repos::new(self.settings());
            devassist_core::repos::state::testing::hold_github(&mut repos);
            devassist_core::repos::state::testing::token_source(&mut repos, no_token);
            let remotes = self.remotes();
            let remotes: Vec<(&str, &std::path::Path)> = remotes.iter().map(|(owner, folder)| (*owner, folder.as_path())).collect();
            devassist_core::repos::state::testing::local_forks(&mut repos, &remotes);
            let mut window = Window::new(Session::Live(Box::new(repos)));
            until(&mut window, "read", |window| !window.repos().waiting() && window.repos().installed.len() == 1);
            window
        }
    }

    #[test]
    fn the_menu_closes_when_its_row_goes() {
        let mut window = demo();
        open_on(&mut window, "homelab");
        // The list is read again without it.
        window.session.repos_mut().unwrap().installed.retain(|repo| repo.folder != "homelab");
        window.frame(Vec::new());
        assert!(window.repos().mode == CoreMode::List, "the menu stayed for a row that is gone");
        window.frame(Vec::new());
        assert!(!window.open());
        assert_eq!(window.screen_menu(), None);
    }

    #[test]
    fn enter_on_a_highlighted_row_opens_its_menu_at_its_dots() {
        let mut window = demo();
        window.session.repos_mut().unwrap().clear_marks();
        window.session.repos_mut().unwrap().pick("recipes");
        window.key(Key::Enter);
        window.frame(Vec::new());
        assert!(window.shows(Which::Menu));
        assert_eq!(window.repos().chosen(), ["recipes"]);
        let pane = rows(&window)[0].expand(MENU_PAD);
        assert_eq!(pane.top(), dots(&window, "recipes").bottom() + crate::theme::MENU_GAP);
        // The Enter that opened it ran nothing.
        assert_eq!(window.repos().menu_highlight(), Some(MenuItem::Update));
        assert_ne!(window.repos().status, HELD);
        // On a header with nothing ticked, Enter folds. (The first Enter is let go first: a second press of a key
        // egui holds down is a repeat, which folds nothing.)
        window.key(Key::Escape);
        window.frame(vec![Event::Key { key: Key::Enter, physical_key: None, pressed: false, repeat: false, modifiers: Modifiers::NONE }]);
        window.session.repos_mut().unwrap().pick("group::home");
        window.key(Key::Enter);
        assert!(!window.open());
        assert_eq!(window.repos().collapsed, ["home"]);
    }

    /// Runs `choose` on a menu open on the ticked api and web with Remove highlighted, and checks that the remove
    /// dialog came instead, nothing focused, and that the choosing did nothing in it.
    fn remove_comes_instead(choose: impl FnOnce(&mut Window)) {
        let mut window = demo();
        open_on(&mut window, "api");
        window.key(Key::End);
        choose(&mut window);
        assert!(window.shows(Which::Remove), "{}", window.repos().status);
        assert!(window.painted);
        assert_eq!(window.ctx.memory(Memory::focused), None, "the remove dialog opens with nothing focused");
        for _ in 0..3 {
            window.frame(Vec::new());
        }
        assert!(window.shows(Which::Remove));
        assert_ne!(window.repos().status, HELD, "Delete from disk was pressed");
        assert_eq!(window.repos().installed.len(), 12);
        assert_eq!(window.repos().marked, ["api", "web"]);
    }

    #[test]
    fn enter_on_remove_opens_the_remove_dialog_and_deletes_nothing() {
        remove_comes_instead(|window| window.key(Key::Enter));
    }

    #[test]
    fn d_in_the_menu_opens_the_remove_dialog_and_deletes_nothing() {
        remove_comes_instead(|window| window.typed(Key::D, "d"));
    }

    #[test]
    fn a_click_on_remove_opens_the_remove_dialog_and_deletes_nothing() {
        remove_comes_instead(|window| {
            let at = row_of(window, MenuItem::Remove).center();
            window.click(at);
        });
    }

    #[test]
    fn move_to_a_group_hands_over_to_the_group_dialog_with_its_field_focused() {
        let mut window = demo();
        open_on(&mut window, "api");
        window.typed(Key::M, "m");
        assert!(window.shows(Which::Group));
        assert_eq!(window.repos().group_prompt.as_ref().map(|prompt| prompt.input.as_str()), Some("Work"), "the m was not typed into it");
    }

    #[test]
    fn the_dots_then_u_update_that_one_checkout_for_real() {
        let _live = crate::session::tests::live_git();
        let (root, settings) = behind("menu-update", &["api", "web"]);
        let mut window = live(settings, 2);
        // The first frame lays the table out; then "…" on api's row, then u.
        window.frame(Vec::new());
        open_on(&mut window, "api");
        window.typed(Key::U, "u");
        until(&mut window, "open", |window| window.shows(Which::Progress));
        assert_eq!(window.job().items.iter().map(|item| item.name.as_str()).collect::<Vec<_>>(), ["api"]);
        until(&mut window, "ended", |window| !window.job().running());
        assert!(matches!(window.job().result, Some(Ok(_))), "{:?}", window.job().result);
        assert!(root.0.join("api").join("two").exists(), "api was updated");
        assert!(!root.0.join("web").join("two").exists(), "web was not");
        window.session.close();
    }

    #[test]
    fn enter_on_a_row_with_another_ticked_then_u_updates_only_that_row_for_real() {
        let _live = crate::session::tests::live_git();
        let (root, settings) = behind("enter-update", &["api", "web"]);
        let mut window = live(settings, 2);
        // web is ticked, the highlight is on api, which is not: Enter acts as api's "…".
        window.session.repos_mut().unwrap().toggle_mark_of("web");
        window.session.repos_mut().unwrap().pick("api");
        window.frame(Vec::new());
        window.key(Key::Enter);
        window.frame(vec![Event::Key { key: Key::Enter, physical_key: None, pressed: false, repeat: false, modifiers: Modifiers::NONE }]);
        assert!(window.shows(Which::Menu));
        assert_eq!(window.repos().marked, Vec::<String>::new(), "web's tick went, as a click on api's \"…\" clears it");
        window.typed(Key::U, "u");
        until(&mut window, "open", |window| window.shows(Which::Progress));
        assert_eq!(window.job().items.iter().map(|item| item.name.as_str()).collect::<Vec<_>>(), ["api"], "the core was asked for api only");
        until(&mut window, "ended", |window| !window.job().running());
        assert!(root.0.join("api").join("two").exists(), "api was updated");
        assert!(!root.0.join("web").join("two").exists(), "web, ticked before, was not");
        window.session.close();
    }

    #[test]
    fn the_menu_on_a_ticked_pair_stays_for_the_one_left_when_the_other_goes() {
        let mut window = demo();
        open_on(&mut window, "web");
        assert_eq!(window.repos().chosen(), ["api", "web"]);
        // The list is read again without api, the other of the pair.
        let repos = window.session.repos_mut().unwrap();
        repos.installed.retain(|repo| repo.folder != "api");
        repos.marked.retain(|marked| marked != "api");
        window.frame(Vec::new());
        window.frame(Vec::new());
        assert!(window.shows(Which::Menu), "the menu went though its row is there");
        assert_eq!(window.screen_menu(), Some("web"));
        assert_eq!(window.repos().chosen(), ["web"], "it acts on what is still there");
        window.typed(Key::U, "u");
        assert_eq!(window.repos().status, HELD);
        assert!(window.repos().mode == CoreMode::List);
    }

    fn key_down(key: Key, repeat: bool) -> Event {
        Event::Key { key, physical_key: None, pressed: true, repeat, modifiers: Modifiers::NONE }
    }

    fn key_up(key: Key) -> Event {
        Event::Key { key, physical_key: None, pressed: false, repeat: false, modifiers: Modifiers::NONE }
    }

    /// `key` pressed, with the text it types, and let go, and a frame after.
    fn tap(window: &mut Window, key: Key, text: Option<&str>) {
        let mut down = vec![key_down(key, false)];
        down.extend(text.map(|text| Event::Text(text.to_owned())));
        window.frame(down);
        window.frame(vec![key_up(key)]);
        window.frame(Vec::new());
    }

    /// The place of Migrate among the lines of the menu open in `window`.
    fn migrate_line(window: &Window) -> usize {
        side_line(&lines_of(window))
    }

    /// Whether the last frame painted `words`.
    fn painted(window: &Window, words: &str) -> bool {
        window.texts.iter().any(|(said, _, _)| said == words)
    }

    /// The side menu's lines in the last frame, with their places.
    fn side_rows(window: &Window) -> Vec<Rect> {
        side_layout(window.submenu_pane().expect("the side menu was drawn"))
    }

    /// The lines the last frame painted on the selection's fill, in the menu and the side menu. (In the light mode the
    /// rules and the row's "…" have the same colour: a line's fill is a line's height, inside a pane.)
    fn lit(window: &Window) -> Vec<Rect> {
        let selection = crate::theme::palette(crate::theme::Mode::Light).selection;
        let panes: Vec<Rect> = window.menu_pane().into_iter().chain(window.submenu_pane()).collect();
        window
            .fills
            .iter()
            .filter(|(rect, fill)| *fill == selection && rect.height() == MENU_ROW && panes.iter().any(|pane| pane.contains_rect(*rect)))
            .map(|(rect, _)| *rect)
            .collect()
    }

    #[test]
    fn migrate_opens_beside_the_menu_and_left_goes_back() {
        let mut window = demo();
        open_on(&mut window, "homelab");
        let lines = rows(&window);
        let migrate = migrate_line(&window);
        // Right on another line opens nothing.
        tap(&mut window, Key::ArrowRight, None);
        assert_eq!((window.repos().menu_highlight(), window.repos().migrate_highlight()), (Some(MenuItem::Update), None));
        tap(&mut window, Key::End, None);
        tap(&mut window, Key::ArrowUp, None);
        assert_eq!(window.repos().menu_highlight(), Some(MenuItem::Migrate));
        // On Migrate, Right opens its side menu: not drawn in the frame of the key, whose bake did not know it, but
        // in the next one, with its glass.
        window.frame(vec![key_down(Key::ArrowRight, false)]);
        assert_eq!(window.repos().migrate_highlight(), Some(MigrateItem::Folder));
        assert!(window.baked_side.is_none() && !painted(&window, MigrateItem::Folder.label()), "the side menu was drawn without its glass");
        assert!(window.repaint, "the next frame was not asked for at once");
        window.frame(vec![key_up(Key::ArrowRight)]);
        assert!(window.baked_side.is_some(), "its glass was not baked");
        assert_eq!(window.baked_side, window.submenu_pane(), "drawn where its glass was baked");
        assert!(MigrateItem::ALL.iter().all(|item| painted(&window, item.label())), "its lines in the core's words");
        // Beside the menu, at its left, level with Migrate's bottom.
        let (side, pane) = (window.submenu_pane().unwrap(), window.menu_pane().unwrap());
        assert_eq!((side.right() + SUBMENU_GAP, side.bottom(), side.width()), (pane.left(), lines[migrate].bottom(), SUBMENU_WIDTH));
        // Migrate keeps the selection's fill, its first line has it, nothing else.
        assert_eq!(lit(&window), [lines[migrate], side_rows(&window)[0]]);
        // Up and Down move in it and stop at its ends, Home and End go there; Right does nothing.
        let steps = [
            (Key::ArrowDown, MigrateItem::Service),
            (Key::ArrowDown, MigrateItem::Service),
            (Key::ArrowUp, MigrateItem::Folder),
            (Key::ArrowUp, MigrateItem::Folder),
            (Key::End, MigrateItem::Service),
            (Key::Home, MigrateItem::Folder),
            (Key::ArrowRight, MigrateItem::Folder),
        ];
        for (key, highlighted) in steps {
            tap(&mut window, key, None);
            assert_eq!(window.repos().migrate_highlight(), Some(highlighted), "after {key:?}");
            assert_eq!(window.repos().menu_highlight(), Some(MenuItem::Migrate), "after {key:?}");
        }
        assert_eq!(lit(&window), [lines[migrate], side_rows(&window)[0]]);
        // The menu's letters do nothing while it is open.
        for (key, letter) in [(Key::U, "u"), (Key::D, "d"), (Key::M, "m"), (Key::T, "t")] {
            tap(&mut window, key, Some(letter));
            assert!(window.shows(Which::Menu) && window.repos().migrate_highlight() == Some(MigrateItem::Folder), "{letter} acted");
        }
        assert_ne!(window.repos().status, HELD);
        // Left closes it and the menu stays, on Migrate; no frame after shows its pane.
        tap(&mut window, Key::ArrowLeft, None);
        assert_eq!((window.repos().menu_highlight(), window.repos().migrate_highlight()), (Some(MenuItem::Migrate), None));
        assert!(window.shows(Which::Menu));
        assert!(window.baked_side.is_none() && window.submenu_pane().is_none() && !painted(&window, MigrateItem::Folder.label()));
        assert_eq!(lit(&window), [lines[migrate]]);
        // Enter on Migrate opens it again; Esc closes it, and a second Esc the menu.
        tap(&mut window, Key::Enter, None);
        assert_eq!(window.repos().migrate_highlight(), Some(MigrateItem::Folder));
        assert!(window.baked_side.is_some() && painted(&window, MigrateItem::Folder.label()));
        tap(&mut window, Key::Escape, None);
        assert!(window.shows(Which::Menu) && window.repos().migrate_highlight().is_none());
        assert!(!painted(&window, MigrateItem::Folder.label()));
        tap(&mut window, Key::Escape, None);
        assert!(window.repos().mode == CoreMode::List && !window.open());
        assert_ne!(window.repos().status, HELD);
    }

    #[test]
    fn the_pointer_moves_in_the_side_menu_and_back_to_the_menu() {
        let mut window = demo();
        open_at_time(&mut window, "homelab");
        let lines = rows(&window);
        let migrate = migrate_line(&window);
        // A click on Migrate opens its side menu; the pointer resting on Migrate chooses nothing in it.
        click_at_time(&mut window, lines[migrate].center(), 2.0);
        window.frame_at(Vec::new(), Some(2.1));
        window.frame_at(Vec::new(), Some(2.2));
        assert_eq!((window.repos().menu_highlight(), window.repos().migrate_highlight()), (Some(MenuItem::Migrate), Some(MigrateItem::Folder)));
        let side = side_rows(&window);
        // Over its second line, the pointer highlights it, and Migrate keeps its fill.
        window.frame_at(vec![Event::PointerMoved(side[1].center())], Some(2.3));
        window.frame_at(Vec::new(), Some(2.4));
        assert_eq!((window.repos().menu_highlight(), window.repos().migrate_highlight()), (Some(MenuItem::Migrate), Some(MigrateItem::Service)));
        assert_eq!(lit(&window), [lines[migrate], side[1]]);
        // Back over Migrate, it stays open as it is.
        window.frame_at(vec![Event::PointerMoved(lines[migrate].center())], Some(2.5));
        assert_eq!(window.repos().migrate_highlight(), Some(MigrateItem::Service));
        // A click on Migrate closes it and keeps the menu; another opens it again.
        click_at_time(&mut window, lines[migrate].center(), 4.0);
        window.frame_at(Vec::new(), Some(4.1));
        assert!(window.shows(Which::Menu) && window.repos().migrate_highlight().is_none());
        click_at_time(&mut window, lines[migrate].center(), 6.0);
        window.frame_at(Vec::new(), Some(6.1));
        assert_eq!(window.repos().migrate_highlight(), Some(MigrateItem::Folder));
        // Over another line of the menu, it closes and that line is highlighted.
        window.frame_at(vec![Event::PointerMoved(lines[2].center())], Some(6.2));
        assert_eq!((window.repos().menu_highlight(), window.repos().migrate_highlight()), (Some(MenuItem::Github), None));
        window.frame_at(Vec::new(), Some(6.3));
        assert!(window.shows(Which::Menu) && window.submenu_pane().is_none() && !painted(&window, MigrateItem::Folder.label()));
        assert_eq!(lit(&window), [lines[2]]);
        // A double click on Migrate opens it, and its second click does not close it again.
        click_at_time(&mut window, lines[migrate].center(), 7.0);
        click_at_time(&mut window, lines[migrate].center(), 7.2);
        window.frame_at(Vec::new(), Some(7.3));
        assert_eq!(window.repos().migrate_highlight(), Some(MigrateItem::Folder), "the double click's second click closed it");
        // A click outside both closes both, and goes no further.
        let outside = pos2(400.0, 160.0);
        assert!(!window.menu_pane().unwrap().contains(outside) && !window.submenu_pane().unwrap().contains(outside));
        click_at_time(&mut window, outside, 9.0);
        assert!(window.repos().mode == CoreMode::List);
        window.frame_at(Vec::new(), Some(9.2));
        assert!(!window.open());
        assert_eq!(window.repos().selected.as_deref(), Some("homelab"));
        assert_ne!(window.repos().status, HELD);
    }

    #[test]
    fn a_click_on_the_side_menus_empty_room_keeps_both_open() {
        let mut window = demo();
        open_at_time(&mut window, "homelab");
        let migrate = rows(&window)[migrate_line(&window)].center();
        click_at_time(&mut window, migrate, 2.0);
        window.frame_at(Vec::new(), Some(2.1));
        let side = window.submenu_pane().unwrap();
        click_at_time(&mut window, pos2(side.center().x, side.top() + MENU_PAD / 2.0), 4.0);
        window.frame_at(Vec::new(), Some(4.1));
        assert!(window.shows(Which::Menu) && window.repos().migrate_highlight().is_some(), "the click went through its pane");
    }

    /// How a line of the side menu is chosen.
    #[derive(Clone, Copy, Debug)]
    enum By {
        Enter,
        Letter,
        Click,
        DoubleClick,
    }

    #[test]
    fn a_line_of_the_side_menu_opens_its_dialog_and_that_press_does_nothing_in_it() {
        // What the core opens the move's folder field with, for homelab alone.
        let folder_text = {
            let mut repos = crate::demo::repos();
            repos.clear_marks();
            repos.pick("homelab");
            repos.run_migrate(MigrateItem::Folder);
            repos.prompt.as_ref().unwrap().input.clone()
        };
        for (index, item) in MigrateItem::ALL.into_iter().enumerate() {
            for by in [By::Enter, By::Letter, By::Click, By::DoubleClick] {
                let what = format!("{item:?} by {by:?}");
                let mut window = demo();
                open_at_time(&mut window, "homelab");
                window.frame_at(vec![key_down(Key::T, false), Event::Text("t".to_owned())], Some(1.0));
                window.frame_at(vec![key_up(Key::T)], Some(1.1));
                window.frame_at(Vec::new(), Some(1.2));
                assert_eq!(window.repos().migrate_highlight(), Some(MigrateItem::Folder), "{what}: the side menu did not open");
                let at = side_rows(&window)[index].center();
                let letter = item.key().to_string();
                let code = Key::from_name(&letter.to_uppercase()).unwrap();
                match by {
                    By::Enter => {
                        if index == 1 {
                            window.frame_at(vec![key_down(Key::ArrowDown, false)], Some(1.3));
                            window.frame_at(vec![key_up(Key::ArrowDown)], Some(1.4));
                        }
                        // Pressed, held (its repeats) and let go.
                        window.frame_at(vec![key_down(Key::Enter, false)], Some(2.0));
                        window.frame_at(Vec::new(), Some(2.05));
                        window.frame_at(vec![key_down(Key::Enter, true)], Some(2.1));
                        window.frame_at(vec![key_down(Key::Enter, true)], Some(2.15));
                        window.frame_at(vec![key_up(Key::Enter)], Some(2.2));
                    }
                    By::Letter => {
                        // Typed, held (its repeats type it again) and let go.
                        window.frame_at(vec![key_down(code, false), Event::Text(letter.clone())], Some(2.0));
                        window.frame_at(Vec::new(), Some(2.05));
                        window.frame_at(vec![key_down(code, true), Event::Text(letter.clone())], Some(2.1));
                        window.frame_at(vec![key_down(code, true), Event::Text(letter.clone())], Some(2.15));
                        window.frame_at(vec![key_up(code)], Some(2.2));
                    }
                    By::Click => click_at_time(&mut window, at, 2.0),
                    By::DoubleClick => {
                        // Its second click lands where the line was: on the dialog or its scrim.
                        click_at_time(&mut window, at, 2.0);
                        click_at_time(&mut window, at, 2.2);
                    }
                }
                for tick in [3.0, 3.1, 3.2] {
                    window.frame_at(Vec::new(), Some(tick));
                }
                let dialog = match item {
                    MigrateItem::Folder => Which::Folder,
                    MigrateItem::Service => Which::Push,
                };
                assert!(window.shows(dialog), "{what}: no dialog: {}", window.repos().status);
                assert!(window.painted && window.menu_pane().is_none() && window.submenu_pane().is_none(), "{what}: a menu with the dialog");
                assert!(!painted(&window, "Migrate") && !painted(&window, item.label()), "{what}: the menus' words with the dialog");
                // Nothing was done in it: its field holds what the core opened it with, nothing was refused or run.
                assert_ne!(window.repos().status, HELD, "{what}");
                match item {
                    MigrateItem::Folder => {
                        let prompt = window.repos().prompt.as_ref().unwrap();
                        assert_eq!((prompt.input.as_str(), prompt.error.as_ref()), (folder_text.as_str(), None), "{what}");
                    }
                    MigrateItem::Service => {
                        let prompt = window.repos().service_prompt.as_ref().unwrap();
                        assert_eq!((prompt.repo.as_str(), prompt.input.as_str(), prompt.error.as_ref()), ("homelab", "", None), "{what}");
                    }
                }
            }
        }
    }

    #[test]
    fn no_frame_shows_a_menu_and_the_dialog_a_side_line_opens() {
        for item in MigrateItem::ALL {
            let mut window = demo();
            open_on(&mut window, "homelab");
            tap(&mut window, Key::T, Some("t"));
            let letter = item.key().to_string();
            let code = Key::from_name(&letter.to_uppercase()).unwrap();
            window.frame(vec![key_down(code, false), Event::Text(letter)]);
            // The frame of the letter still shows the menus as they were; every frame after, the dialog alone.
            let mut frames = 0;
            while frames < 4 {
                window.frame(vec![]);
                frames += 1;
                let menus = painted(&window, "Migrate") || painted(&window, item.label()) || window.menu_pane().is_some();
                assert!(!menus, "{item:?}: frame {frames} after the letter shows a menu");
            }
            assert!(window.open() && window.painted);
        }
    }

    #[test]
    fn a_push_with_several_rows_chosen_is_refused_in_the_cores_words() {
        let mut window = demo();
        open_on(&mut window, "api");
        assert_eq!(window.repos().chosen(), ["api", "web"]);
        tap(&mut window, Key::T, Some("t"));
        tap(&mut window, Key::S, Some("s"));
        // The core's refusal of the same push, on the demo as it starts (api and web ticked).
        let mut probe = crate::demo::repos();
        probe.run_migrate(MigrateItem::Service);
        assert!(probe.service_prompt.is_none() && probe.status_error);
        for _ in 0..3 {
            window.frame(Vec::new());
        }
        assert!(window.repos().mode == CoreMode::List && !window.open(), "a dialog opened");
        assert_eq!(window.repos().status, probe.status);
        assert_ne!(window.repos().status, HELD);
        let status = crate::repos_screen::status(&window.session).unwrap();
        assert_eq!((status.text.as_str(), status.error), (probe.status.as_str(), true), "the status line shows the core's words");
        assert_eq!(window.repos().marked, ["api", "web"], "the ticks stay");
    }

    #[test]
    fn a_held_s_whose_push_is_refused_does_not_sort_the_list_after_the_menu_closes() {
        let mut window = demo();
        open_on(&mut window, "api");
        assert_eq!(window.repos().chosen(), ["api", "web"]);
        tap(&mut window, Key::T, Some("t"));
        let by_name = |window: &Window| window.repos().sort == devassist_core::repos::state::SortMode::Name;
        let sort = by_name(&window);
        // `s` on the side menu with two rows ticked: the core refuses the push and the menu closes. Held, `s` repeats
        // with its text: on the screen that would be Sort.
        window.frame(vec![key_down(Key::S, false), Event::Text("s".to_owned())]);
        for _ in 0..6 {
            window.frame(vec![key_down(Key::S, true), Event::Text("s".to_owned())]);
            assert!(window.repos().mode == CoreMode::List && !window.open());
            assert_eq!(by_name(&window), sort, "a repeat of the s that closed the menu sorted the list");
        }
        window.frame(vec![key_up(Key::S)]);
        window.frame(Vec::new());
        assert_eq!(by_name(&window), sort);
        // A fresh `s` sorts.
        tap(&mut window, Key::S, Some("s"));
        assert_ne!(by_name(&window), sort, "a fresh s did not sort");
    }

    /// The menu on homelab with its side menu open by its letter, drawn.
    fn side_open_on_homelab() -> Window {
        let mut window = demo();
        open_on(&mut window, "homelab");
        tap(&mut window, Key::T, Some("t"));
        assert_eq!(window.repos().migrate_highlight(), Some(MigrateItem::Folder), "the side menu did not open");
        assert!(window.submenu_pane().is_some());
        window
    }

    /// The strip between the menu's pane and the side menu's, over the side menu's height, in the last frame.
    fn gap_strip(window: &Window) -> Rect {
        let (pane, side) = (window.menu_pane().unwrap(), window.submenu_pane().unwrap());
        let (left, right) = if side.right() <= pane.left() { (side.right(), pane.left()) } else { (pane.right(), side.left()) };
        Rect::from_min_max(pos2(left, side.top()), pos2(right, side.bottom()))
    }

    #[test]
    fn a_held_esc_closes_the_side_menu_and_the_menu_stays() {
        // Esc, q and Left, each held over several frames (its repeats, and for q its text again), then let go.
        for (key, text) in [(Key::Escape, None), (Key::Q, Some("q")), (Key::ArrowLeft, None)] {
            let mut window = side_open_on_homelab();
            let pressed = |repeat| {
                let mut events = vec![key_down(key, repeat)];
                events.extend(text.map(|text: &str| Event::Text(text.to_owned())));
                events
            };
            window.frame(pressed(false));
            assert!(window.shows(Which::Menu) && window.repos().migrate_highlight().is_none(), "{key:?} did not close the side menu");
            for _ in 0..4 {
                window.frame(pressed(true));
                window.frame(Vec::new());
                assert!(window.shows(Which::Menu), "{key:?} held closed the menu");
                assert_eq!((window.repos().menu_highlight(), window.repos().migrate_highlight()), (Some(MenuItem::Migrate), None), "{key:?} held");
            }
            window.frame(vec![key_up(key)]);
            window.frame(Vec::new());
            assert!(window.shows(Which::Menu), "{key:?}: its release closed the menu");
            assert_ne!(window.repos().status, HELD);
            // A fresh Esc closes it.
            tap(&mut window, Key::Escape, None);
            assert!(window.repos().mode == CoreMode::List, "{key:?}: a fresh Esc did nothing");
        }
    }

    #[test]
    fn a_key_held_as_the_side_menu_closed_is_forgotten_by_a_menu_opened_later() {
        // The side menu closed by Esc or q held down, and the menu closed by a click outside while it is still down;
        // let go with no menu open. A menu opened later takes a fresh press of that key in the first frame it is
        // drawn.
        for (key, text) in [(Key::Escape, None), (Key::Q, Some("q"))] {
            let press = |repeat| {
                let mut events = vec![key_down(key, repeat)];
                events.extend(text.map(|text: &str| Event::Text(text.to_owned())));
                events
            };
            let mut window = side_open_on_homelab();
            window.frame(press(false));
            assert!(window.shows(Which::Menu) && window.repos().migrate_highlight().is_none(), "{key:?} did not close the side menu");
            window.click(pos2(400.0, 160.0));
            assert!(window.repos().mode == CoreMode::List, "{key:?}: the click outside left the menu open");
            window.frame(vec![key_up(key)]);
            window.frame(Vec::new());
            assert!(!window.open());
            // A new menu, by Enter on homelab: its first frame keeps it open with its shield and paints nothing; the
            // next draws it, and a fresh press of the key there closes it.
            window.session.repos_mut().unwrap().enter_row();
            window.frame(Vec::new());
            assert!(window.shows(Which::Menu) && !window.painted, "{key:?}: the menu was drawn in the frame it opened");
            window.frame(press(false));
            assert!(window.repos().mode == CoreMode::List, "{key:?}: a fresh press in a new menu did nothing");
        }
        // In one menu: the side menu closed by a held Esc, opened again by a click on Migrate while Esc is still down;
        // Esc let go while it is open; closed by the pointer moving over another line of the menu. A fresh Esc in the
        // first frame after that closes the menu.
        let mut window = demo();
        open_at_time(&mut window, "homelab");
        let lines = rows(&window);
        let migrate = lines[migrate_line(&window)].center();
        click_at_time(&mut window, migrate, 2.0);
        window.frame_at(Vec::new(), Some(2.1));
        assert!(window.repos().migrate_highlight().is_some(), "the side menu did not open");
        window.frame_at(vec![key_down(Key::Escape, false)], Some(3.0));
        window.frame_at(vec![key_down(Key::Escape, true)], Some(3.1));
        assert!(window.shows(Which::Menu) && window.repos().migrate_highlight().is_none(), "Esc did not close the side menu");
        click_at_time(&mut window, migrate, 4.0);
        window.frame_at(Vec::new(), Some(4.1));
        assert!(window.repos().migrate_highlight().is_some(), "the side menu did not open again");
        window.frame_at(vec![key_up(Key::Escape)], Some(4.2));
        window.frame_at(vec![Event::PointerMoved(lines[1].center())], Some(4.3));
        assert!(window.shows(Which::Menu) && window.repos().migrate_highlight().is_none(), "the pointer did not close the side menu");
        window.frame_at(vec![key_down(Key::Escape, false)], Some(4.4));
        assert!(window.repos().mode == CoreMode::List, "a fresh Esc left the menu open");
        assert_ne!(window.repos().status, HELD);
    }

    #[test]
    fn a_key_held_as_the_pointer_closes_the_side_menu_does_nothing_in_the_menu() {
        // Esc and `t` held while the pointer moves from the side menu onto another line of the menu, which closes the
        // side menu: their repeats, and `t`'s text, are not the menu's while they stay down. Esc is held from before the
        // side menu opened (by a click on Migrate), so the side menu itself took none of its presses.
        for (key, text) in [(Key::Escape, None), (Key::T, Some("t"))] {
            let pressed = |repeat| {
                let mut events = vec![key_down(key, repeat)];
                events.extend(text.map(|text: &str| Event::Text(text.to_owned())));
                events
            };
            let mut window = demo();
            open_at_time(&mut window, "homelab");
            let lines = rows(&window);
            let migrate = lines[migrate_line(&window)].center();
            if key == Key::Escape {
                // Opened, then closed by Esc held down, then opened again by a click while Esc stays down.
                click_at_time(&mut window, migrate, 2.0);
                window.frame_at(Vec::new(), Some(2.1));
                window.frame_at(pressed(false), Some(2.5));
                assert!(window.shows(Which::Menu) && window.repos().migrate_highlight().is_none(), "Esc did not close the side menu");
                window.frame_at(pressed(true), Some(2.6));
                click_at_time(&mut window, migrate, 4.0);
            } else {
                // Opened by `t`, which stays down.
                window.frame_at(pressed(false), Some(4.0));
            }
            window.frame_at(pressed(true), Some(4.1));
            window.frame_at(pressed(true), Some(4.15));
            assert!(window.repos().migrate_highlight().is_some(), "{key:?}: the side menu is not open");
            // The pointer onto another line closes it; the key is still down.
            window.frame_at(vec![Event::PointerMoved(lines[1].center())], Some(4.2));
            assert!(window.shows(Which::Menu) && window.repos().migrate_highlight().is_none(), "{key:?}: the pointer did not close the side menu");
            for (index, at) in [4.3, 4.35, 4.4, 4.45].into_iter().enumerate() {
                window.frame_at(pressed(true), Some(at));
                assert!(window.shows(Which::Menu), "{key:?} held closed the menu ({index})");
                assert!(window.repos().migrate_highlight().is_none(), "{key:?} held opened the side menu again ({index})");
            }
            window.frame_at(vec![key_up(key)], Some(4.5));
            window.frame_at(Vec::new(), Some(4.6));
            assert!(window.shows(Which::Menu), "{key:?}: its release closed the menu");
            assert_ne!(window.repos().status, HELD);
        }
    }

    #[test]
    fn a_click_in_the_gap_between_the_panes_does_nothing() {
        // The menu under homelab's "…" at the right of the table (the side menu at its left), and under a button at
        // the window's left (the side menu flipped to its right).
        for anchor in [None, Some(Rect::from_min_size(pos2(30.0, 300.0), vec2(32.0, 32.0)))] {
            let mut window = demo();
            window.anchor = anchor;
            let repos = window.session.repos_mut().unwrap();
            repos.clear_marks();
            repos.pick("homelab");
            repos.enter_row();
            window.frame_at(Vec::new(), Some(0.5));
            window.frame_at(Vec::new(), Some(0.6));
            assert!(window.shows(Which::Menu));
            let migrate = rows(&window)[migrate_line(&window)].center();
            click_at_time(&mut window, migrate, 2.0);
            window.frame_at(Vec::new(), Some(2.1));
            let (pane, side) = (window.menu_pane().unwrap(), window.submenu_pane().unwrap());
            assert_eq!(side.left() > pane.right(), anchor.is_some(), "the side menu is not where this placement puts it");
            let gap = gap_strip(&window);
            assert!((gap.width() - SUBMENU_GAP).abs() < 1e-3 && gap.height() > 0.0, "{anchor:?}: {gap:?}");
            click_at_time(&mut window, gap.center(), 4.0);
            window.frame_at(Vec::new(), Some(4.1));
            assert!(window.shows(Which::Menu) && window.repos().migrate_highlight().is_some(), "{anchor:?}: a click in the gap closed them");
            assert_eq!(window.repos().menu_highlight(), Some(MenuItem::Migrate), "{anchor:?}");
            // Just above the strip, outside both: both close.
            click_at_time(&mut window, pos2(gap.center().x, gap.top() - 3.0), 6.0);
            assert!(window.repos().mode == CoreMode::List, "{anchor:?}: a click outside both left them open");
        }
    }

    #[test]
    fn the_pointer_reaches_the_side_menu_through_the_gap_in_both_placements() {
        // The menu under homelab's "…" at the right of the table (the side menu at its left), and under a button at
        // the window's left (the side menu flipped to its right).
        for anchor in [None, Some(Rect::from_min_size(pos2(30.0, 300.0), vec2(32.0, 32.0)))] {
            let mut window = demo();
            window.anchor = anchor;
            let repos = window.session.repos_mut().unwrap();
            repos.clear_marks();
            repos.pick("homelab");
            repos.enter_row();
            window.frame(Vec::new());
            window.frame(Vec::new());
            tap(&mut window, Key::T, Some("t"));
            let (pane, side) = (window.menu_pane().unwrap(), window.submenu_pane().unwrap());
            assert_eq!(side.left() > pane.right(), anchor.is_some(), "the side menu is not where this placement puts it");
            let lines = rows(&window);
            let (migrate, rule) = (lines[migrate_line(&window)], lines[migrate_line(&window) - 1].bottom() + MENU_LINE / 2.0);
            let push = side_rows(&window)[1];
            let gap = gap_strip(&window);
            // Over Migrate, over the rule above it and the pane's padding, through the gap, onto Push.
            let path = [
                migrate.center(),
                pos2(migrate.center().x, rule),
                pos2(pane.left() + MENU_PAD / 2.0, migrate.center().y),
                pos2(pane.right() - MENU_PAD / 2.0, migrate.center().y),
                gap.center(),
                push.center(),
            ];
            for at in path {
                window.frame(vec![Event::PointerMoved(at)]);
                assert!(window.repos().migrate_highlight().is_some(), "{anchor:?}: the side menu closed at {at:?}");
                assert_eq!(window.repos().menu_highlight(), Some(MenuItem::Migrate), "{anchor:?} at {at:?}");
            }
            assert_eq!(window.repos().migrate_highlight(), Some(MigrateItem::Service), "{anchor:?}: Push is not highlighted");
            // Onto another line of the menu, it closes.
            window.frame(vec![Event::PointerMoved(lines[1].center())]);
            assert_eq!((window.repos().menu_highlight(), window.repos().migrate_highlight()), (Some(MenuItem::Open), None), "{anchor:?}");
        }
    }

    #[test]
    fn the_menu_and_its_side_menu_close_together_when_the_row_goes() {
        let mut window = side_open_on_homelab();
        window.session.repos_mut().unwrap().installed.retain(|repo| repo.folder != "homelab");
        window.frame(Vec::new());
        assert!(window.repos().mode == CoreMode::List, "the menu stayed for a row that is gone");
        assert!(!window.painted, "a pane was drawn in the frame they closed");
        assert!(!painted(&window, "Migrate") && !painted(&window, MigrateItem::Folder.label()));
        window.frame(Vec::new());
        assert!(!window.open() && window.submenu_pane().is_none());
        assert_eq!(window.screen_menu(), None);
    }

    #[test]
    fn the_core_closing_the_side_menu_after_the_bake_draws_no_side_menu() {
        let mut window = side_open_on_homelab();
        window.between = Some(Box::new(|session: &mut Session| session.repos_mut().unwrap().close_migrate()));
        window.frame(Vec::new());
        assert!(window.baked_side.is_some(), "the bake placed it");
        assert!(painted(&window, "Migrate"), "the menu is drawn");
        assert!(MigrateItem::ALL.iter().all(|item| !painted(&window, item.label())), "the side menu was drawn after the core closed it");
        window.frame(Vec::new());
        assert!(window.baked_side.is_none() && window.shows(Which::Menu));
    }

    #[test]
    fn a_held_key_that_opens_the_side_menu_runs_none_of_its_lines() {
        for (key, text) in [(Key::Enter, None), (Key::ArrowRight, None), (Key::T, Some("t"))] {
            let mut window = demo();
            open_on(&mut window, "homelab");
            tap(&mut window, Key::End, None);
            tap(&mut window, Key::ArrowUp, None);
            let pressed = |repeat| {
                let mut events = vec![key_down(key, repeat)];
                events.extend(text.map(|text: &str| Event::Text(text.to_owned())));
                events
            };
            window.frame(pressed(false));
            for _ in 0..5 {
                window.frame(pressed(true));
                window.frame(Vec::new());
            }
            window.frame(vec![key_up(key)]);
            window.frame(Vec::new());
            assert!(window.shows(Which::Menu), "{key:?} held ran a line");
            assert_eq!(window.repos().migrate_highlight(), Some(MigrateItem::Folder), "{key:?} held");
            assert!(window.repos().prompt.is_none() && window.repos().service_prompt.is_none(), "{key:?} held");
            assert_ne!(window.repos().status, HELD);
        }
    }

    /// The button of the dialog the side menu's `item` opens for `key` alone, in a window of `size`, that the second
    /// click of a double click on that line must not press: the Move dialog's main button, and the Push dialog's
    /// Cancel (its "Push" is off while the address is empty, so a press of it would prove nothing; Cancel always
    /// works, and a stray press of it closes the dialog). Its place and its words.
    fn guarded_button(item: MigrateItem, key: &str, size: [f32; 2]) -> (Rect, String) {
        let mut probe = Window::new(Session::demo(crate::demo::repos()));
        probe.size = size;
        let repos = probe.session.repos_mut().unwrap();
        repos.clear_marks();
        repos.pick(key);
        repos.run_migrate(item);
        probe.frame(Vec::new());
        probe.frame(Vec::new());
        let buttons = probe.buttons();
        let guarded = match item {
            MigrateItem::Folder => buttons.last(),
            MigrateItem::Service => buttons.first(),
        };
        guarded.cloned().unwrap()
    }

    /// A window size the app allows (from 960 by 600) and a row alone where the side menu's line `item`, its menu
    /// opened on that row, lies over the guarded button of the dialog that line opens ([`guarded_button`]), with the
    /// point of the overlap and the button's words.
    fn side_overlap(item: MigrateItem) -> Option<([f32; 2], &'static str, Pos2, String)> {
        let index = MigrateItem::ALL.iter().position(|known| *known == item).unwrap();
        let keys =
            ["dotfiles", "homelab", "recipes", "DevAssist", "release-scripts", "customer-portal-i18n", "portal", "notes", "old-blog", "sandbox"];
        let lines = crate::repos_view::lines(&crate::demo::repos());
        let menu_width = demo_width();
        // None of these rows has its forks cloned.
        let menu_lines = without_show_forks();
        for width in (960_u16..=1600).step_by(40) {
            for height in (600_u16..=1100).step_by(50) {
                let size = [f32::from(width), f32::from(height)];
                let screen = Rect::from_min_size(Pos2::ZERO, vec2(size[0], size[1]));
                let panel = crate::shell::layout(screen.size(), true, true).panel;
                // A row's button wholly in view (as tall as the first row's): a row cut at the panel's foot is
                // scrolled into view when it is pressed.
                let whole = table::dots_rect(panel, &lines, 0.0, keys[0]).map_or(0.0, |dots| dots.height());
                for key in keys {
                    let Some(anchor) = table::dots_rect(panel, &lines, 0.0, key).filter(|dots| (dots.height() - whole).abs() < 1e-3) else {
                        continue;
                    };
                    let line = side_layout(place(screen, anchor, (true, menu_width), &menu_lines).side.unwrap())[index];
                    // The dialog that line opens for that row, as it stands then.
                    let (button, words) = guarded_button(item, key, size);
                    let both = line.intersect(button);
                    if both.width() > 4.0 && both.height() > 4.0 {
                        return Some((size, key, both.center(), words));
                    }
                }
            }
        }
        None
    }

    #[test]
    fn the_second_click_of_a_double_click_on_a_side_line_presses_no_button_of_its_dialog() {
        for item in MigrateItem::ALL {
            let Some((size, key, at, words)) = side_overlap(item) else {
                panic!("{item:?}: no window size puts its line over a button of its dialog");
            };
            eprintln!("{item:?}: {size:?} on {key} at {at:?}, over {words}");
            let mut window = Window::new(Session::demo(crate::demo::repos()));
            window.size = size;
            window.frame(Vec::new());
            open_at_time(&mut window, key);
            window.frame_at(vec![key_down(Key::T, false), Event::Text("t".to_owned())], Some(1.0));
            window.frame_at(vec![key_up(Key::T)], Some(1.1));
            window.frame_at(Vec::new(), Some(1.2));
            let index = MigrateItem::ALL.iter().position(|known| *known == item).unwrap();
            assert!(side_rows(&window)[index].contains(at), "{item:?}: the point is not on its line");
            let dialog = if item == MigrateItem::Folder { Which::Folder } else { Which::Push };
            double_click(&mut window, at, |window| {
                window.frame_at(Vec::new(), Some(5.1));
                assert!(window.shows(dialog), "{item:?}: no dialog");
                assert!(window.buttons().iter().any(|(place, said)| *said == words && place.contains(at)), "{item:?}: the point is not on {words}");
            });
            assert!(window.shows(dialog), "{item:?}: the second click pressed {words}");
            assert_ne!(window.repos().status, HELD, "{item:?}: the second click pressed {words}");
            let refused = match item {
                MigrateItem::Folder => window.repos().prompt.as_ref().map(|prompt| prompt.error.is_some()),
                MigrateItem::Service => window.repos().service_prompt.as_ref().map(|prompt| prompt.error.is_some()),
            };
            assert_eq!(refused, Some(false), "{item:?}: the second click pressed {words}");
            if item == MigrateItem::Service {
                // The point is live: a click of its own there, later, is Cancel's, and closes the dialog.
                click_at_time(&mut window, at, 9.0);
                window.frame_at(Vec::new(), Some(9.1));
                assert!(!window.open() && window.repos().mode == CoreMode::List, "{item:?}: a click of its own on {words} did nothing");
            }
        }
    }

    // How the menu moves, with motion on: egui's clock is given with every frame.

    /// The menu as a part of the overlay.
    fn menu_part() -> Id {
        crate::dialogs::part_id(Which::Menu)
    }

    /// The demo's window with motion on, a first frame drawn at egui's clock 0.
    fn moving_demo() -> Window {
        let mut window = Window::new(Session::demo(crate::demo::repos()));
        crate::motion::set_on(&window.ctx, true);
        window.frame_at(Vec::new(), Some(0.0));
        window
    }

    /// Opens the menu on the row `key` alone by Enter, pressed at egui's clock `at` and let go 0.02 s later, in which
    /// frame the menu is first drawn (no click, so the next click is no double click with one before): gives that
    /// frame's time.
    fn open_moving(window: &mut Window, key: &str, at: f64) -> f64 {
        let repos = window.session.repos_mut().unwrap();
        repos.clear_marks();
        repos.pick(key);
        window.frame_at(vec![key_down(Key::Enter, false)], Some(at));
        let first = at + 0.02;
        window.frame_at(vec![key_up(Key::Enter)], Some(first));
        assert!(window.shows(Which::Menu) && window.painted, "the menu on {key} was not drawn");
        first
    }

    /// How the part `id` was shown in the last frame.
    fn shown_part(window: &Window, id: Id) -> overlay::Shown {
        overlay::shown(&window.ctx, id).expect("the part was not shown")
    }

    /// What a press on the screen changes: the highlight, the ticks, the lines shown.
    fn screen_state(window: &Window) -> (Option<String>, Vec<String>, usize) {
        let repos = window.repos();
        (repos.selected.clone(), repos.marked.clone(), crate::repos_view::lines(repos).len())
    }

    /// Where the last frame painted `words`.
    fn text_rect(window: &Window, words: &str) -> Rect {
        window.texts.iter().find(|(said, _, _)| said == words).map(|(_, rect, _)| *rect).expect("not painted")
    }

    /// The parts with a ghost in the last frame, checked against `born` (the frame time each ghost was first seen in, by
    /// the pass it was left in): one ghost per part at most, and none older than `MOTION_CLOSE`.
    fn checked_ghosts(window: &Window, time: f64, born: &mut std::collections::HashMap<u64, f64>) -> Vec<Id> {
        let ghosts = overlay::ghosts(&window.ctx);
        let mut ids: Vec<Id> = ghosts.iter().map(|(id, _)| *id).collect();
        ids.sort_by_key(Id::value);
        ids.dedup();
        assert_eq!(ids.len(), ghosts.len(), "two ghosts of one part at {time}");
        for (_, since) in &ghosts {
            let first = *born.entry(*since).or_insert(time);
            assert!(time - first < f64::from(crate::theme::MOTION_CLOSE), "a ghost outlived its time at {time}");
        }
        ids
    }

    #[test]
    fn a_menu_fades_in_and_grows_from_its_corner_its_glass_baked_once_at_its_final_place() {
        use crate::theme::{MENU_OPEN_SCALE, MOTION_OPEN};
        let mut window = moving_demo();
        window.baker = Some(crate::baker::Baker::new());
        window.frame_at(Vec::new(), Some(0.1));
        let bakes = crate::baker::bakes();
        let start = open_moving(&mut window, "homelab", 0.5);
        let pane = window.menu_pane().unwrap();
        let corner = overlay::menu_origin(pane, dots(&window, "homelab").center());
        assert_eq!(corner, pos2(pane.right(), pane.top()), "under its button, it grows from its top right corner");
        let first = shown_part(&window, menu_part());
        assert_eq!((first.opacity.to_bits(), first.scale.to_bits(), first.anchor), (0.0f32.to_bits(), MENU_OPEN_SCALE.to_bits(), corner));
        assert!(window.repaint, "an opening asks for the next frame");
        // Its glass is wanted at its final place from its first frame on.
        let wants: Vec<Rect> = window.wanted.iter().map(|want| want.rect).collect();
        assert_eq!(wants, [pane]);
        // Its first frame baked its glass: its time starts with the next frame, however long the first one took.
        let start = start + 5.0;
        window.frame_at(Vec::new(), Some(start));
        let held = shown_part(&window, menu_part());
        assert_eq!(
            (held.opacity.to_bits(), held.scale.to_bits()),
            (0.0f32.to_bits(), MENU_OPEN_SCALE.to_bits()),
            "the slow first frame took its time"
        );
        assert!(window.repaint);
        let update = words(MenuItem::Update, false, None);
        // A quarter of the way: between its ends, and its words drawn that much nearer its corner.
        window.frame_at(Vec::new(), Some(start + f64::from(MOTION_OPEN) / 4.0));
        let midway = shown_part(&window, menu_part());
        assert!(midway.opacity > 0.0 && midway.opacity < 1.0, "{midway:?}");
        assert!(midway.scale > MENU_OPEN_SCALE && midway.scale < 1.0, "{midway:?}");
        assert!(window.repaint);
        assert_eq!(window.wanted.iter().map(|want| want.rect).collect::<Vec<_>>(), wants, "the want moved");
        let small = text_rect(&window, update);
        // After its time: exactly whole.
        window.frame_at(Vec::new(), Some(start + f64::from(MOTION_OPEN) + 0.001));
        let open = shown_part(&window, menu_part());
        assert_eq!((open.opacity.to_bits(), open.scale.to_bits()), (1.0f32.to_bits(), 1.0f32.to_bits()));
        let whole = text_rect(&window, update);
        let scaled = |at: Pos2| corner + (at - corner) * midway.scale;
        assert!((small.min - scaled(whole.min)).length() < 1e-2 && (small.max - scaled(whole.max)).length() < 1e-2, "{small:?} {whole:?}");
        window.frame_at(Vec::new(), Some(start + 1.0));
        window.frame_at(Vec::new(), Some(start + 1.1));
        assert!(!window.repaint, "an open menu at rest asks for no frames");
        assert_eq!(window.wanted.iter().map(|want| want.rect).collect::<Vec<_>>(), wants);
        assert_eq!(crate::baker::bakes() - bakes, 1, "one open bakes its glass once");
    }

    #[test]
    fn without_a_bake_a_menu_springs_open_from_its_first_frame_past_its_size_and_rests_exactly_whole() {
        use crate::theme::{MENU_OPEN_SCALE, MOTION_OPEN};
        // No baker: its first frame bakes nothing, so a long gap after it is the opening's own time.
        let mut window = moving_demo();
        let start = open_moving(&mut window, "homelab", 0.5);
        let first = shown_part(&window, menu_part());
        assert_eq!((first.opacity.to_bits(), first.scale.to_bits()), (0.0f32.to_bits(), MENU_OPEN_SCALE.to_bits()));
        let mut late = moving_demo();
        let late_start = open_moving(&mut late, "homelab", 0.5);
        late.frame_at(Vec::new(), Some(late_start + 5.0));
        assert!(shown_part(&late, menu_part()).whole(), "a frame that baked nothing held the opening back");
        // Frames a hundredth of a second apart: it grows past its size and springs back, solid from half way, asking
        // for frames until it is exactly whole, and for none after.
        let (mut time, mut most, mut solid_at) = (start, 0.0f32, None);
        while time < start + f64::from(MOTION_OPEN) + 0.005 {
            time += 0.01;
            window.frame_at(Vec::new(), Some(time));
            let shown = shown_part(&window, menu_part());
            most = most.max(shown.scale);
            if shown.opacity >= 1.0 && solid_at.is_none() {
                solid_at = Some(time - start);
            }
            assert!(shown.whole() || window.repaint, "on its way at {time}, it asks for no frame: {shown:?}");
        }
        assert!(most > 1.015 && most < 1.025, "its spring peaked at {most}");
        let solid_at = solid_at.expect("never solid");
        assert!(solid_at <= f64::from(MOTION_OPEN * crate::theme::OPEN_FADE_SHARE) + 0.011, "solid only at {solid_at}");
        assert!(shown_part(&window, menu_part()).whole());
        window.frame_at(Vec::new(), Some(time + 0.5));
        window.frame_at(Vec::new(), Some(time + 0.6));
        assert!(!window.repaint, "a menu at rest after its spring asks for frames");
    }

    #[test]
    fn a_dialog_opened_by_a_click_on_a_menu_line_grows_from_that_click_and_one_opened_by_a_key_from_its_centre() {
        let mut window = moving_demo();
        let start = open_moving(&mut window, "homelab", 0.5);
        window.frame_at(Vec::new(), Some(start + 1.0));
        let line = row_of(&window, MenuItem::Group);
        let at = pos2(line.left() + 20.0, line.center().y);
        click_at_time(&mut window, at, start + 2.0);
        assert!(window.repos().mode == CoreMode::Group, "the line did not run");
        window.frame_at(Vec::new(), Some(start + 2.07));
        assert!(window.shows(Which::Group) && window.painted, "no group dialog");
        let shown = shown_part(&window, crate::dialogs::part_id(Which::Group));
        assert_eq!(shown.anchor, at, "the group dialog does not grow from the click that opened it");
        assert!(shown.opacity < 1.0 && shown.scale < 1.0, "{shown:?}");
        // The same line by its key: from the dialog's centre.
        let mut window = moving_demo();
        let start = open_moving(&mut window, "homelab", 0.5);
        window.frame_at(Vec::new(), Some(start + 1.0));
        window.frame_at(vec![key_down(Key::M, false), Event::Text("m".to_owned())], Some(start + 2.0));
        window.frame_at(vec![key_up(Key::M)], Some(start + 2.02));
        window.frame_at(Vec::new(), Some(start + 2.04));
        assert!(window.shows(Which::Group), "m did not open the group dialog");
        let pane = window.wanted.first().map(|want| want.rect).expect("no dialog pane wanted");
        assert_eq!(shown_part(&window, crate::dialogs::part_id(Which::Group)).anchor, pane.center());
    }

    #[test]
    fn a_menu_whose_line_opens_a_dialog_shrinks_after_the_slow_frame_that_bakes_the_dialogs_glass() {
        use crate::theme::MOTION_CLOSE;
        let mut window = moving_demo();
        window.baker = Some(crate::baker::Baker::new());
        window.frame_at(Vec::new(), Some(0.1));
        let start = open_moving(&mut window, "homelab", 0.5);
        window.frame_at(Vec::new(), Some(start + 1.0));
        let line = row_of(&window, MenuItem::Group);
        click_at_time(&mut window, pos2(line.left() + 20.0, line.center().y), start + 2.0);
        assert!(window.repos().mode == CoreMode::Group, "the line did not run");
        // The group dialog's first frame bakes its glass, and the menu's ghost is left behind in it.
        let bakes = crate::baker::bakes();
        let born = start + 2.07;
        window.frame_at(Vec::new(), Some(born));
        assert!(crate::baker::bakes() > bakes && window.shows(Which::Group), "the dialog's first frame baked no glass");
        assert_eq!(overlay::ghosts(&window.ctx).iter().map(|(id, _)| *id).collect::<Vec<_>>(), [menu_part()]);
        let first = overlay::ghost_shown(&window.ctx, menu_part()).expect("no ghost of the menu");
        assert!(window.repaint, "a ghost held by a bake asks for the next frame");
        // That frame was slow: the ghost's time starts after it, so it is still all there, not gone.
        let late = born + 5.0;
        window.frame_at(Vec::new(), Some(late));
        let held = overlay::ghost_shown(&window.ctx, menu_part()).expect("the slow frame swallowed the menu's close");
        assert!(
            (held.opacity - first.opacity).abs() < 1e-3 && (held.scale - first.scale).abs() < 1e-3 && window.ghosted(),
            "{held:?} after {first:?}"
        );
        // Then it shrinks and fades over its own time, and goes.
        window.frame_at(Vec::new(), Some(late + f64::from(MOTION_CLOSE) * 0.75));
        let closing = overlay::ghost_shown(&window.ctx, menu_part()).expect("the ghost went before its time");
        assert!(closing.scale < first.scale && closing.opacity < first.opacity, "{closing:?}");
        window.frame_at(Vec::new(), Some(late + f64::from(MOTION_CLOSE) + 0.01));
        assert!(overlay::ghosts(&window.ctx).is_empty() && !window.ghosted());
    }

    #[test]
    fn a_click_on_a_line_a_third_into_the_fade_runs_that_line_once() {
        let mut window = moving_demo();
        let start = open_moving(&mut window, "homelab", 0.5);
        // Just inside the line's lower left, far from the corner the menu grows from: where the line is drawn a third of
        // the way in, the point is on the next line, Copy the path; the line answers at its final place.
        let group = row_of(&window, MenuItem::Group);
        let line = pos2(group.left() + 4.0, group.bottom() - 0.5);
        let third = start + f64::from(crate::theme::MOTION_OPEN) / 3.0;
        let button = |down| Event::PointerButton { pos: line, button: egui::PointerButton::Primary, pressed: down, modifiers: Modifiers::NONE };
        window.frame_at(vec![Event::PointerMoved(line)], Some(third - 0.03));
        window.frame_at(vec![button(true)], Some(third - 0.015));
        window.frame_at(vec![button(false)], Some(third));
        let shown = shown_part(&window, menu_part());
        assert!(shown.opacity > 0.0 && shown.opacity < 1.0 && shown.scale < 1.0, "not a third of the way in: {shown:?}");
        let drawn_bottom = shown.anchor.y + (group.bottom() - shown.anchor.y) * shown.scale;
        assert!(drawn_bottom < line.y, "the point is on the line as it is drawn too: {drawn_bottom} {line:?}");
        assert!(window.repos().mode == CoreMode::Group, "the line under the click did not run: {}", window.repos().status);
        for step in 1..=12 {
            window.frame_at(Vec::new(), Some(third + 0.02 * f64::from(step)));
            assert!(window.shows(Which::Group), "the group dialog went at step {step}");
        }
        assert_eq!(window.repos().group_prompt.as_ref().unwrap().repos, ["homelab"], "for the row it opened on");
        assert_ne!(window.repos().status, HELD, "another line ran");
    }

    #[test]
    fn a_closed_menu_leaves_a_ghost_that_takes_nothing_and_is_gone_after_its_time() {
        let mut window = moving_demo();
        let start = open_moving(&mut window, "homelab", 0.5);
        let group = row_of(&window, MenuItem::Group).center();
        let at = start + 1.0;
        window.frame_at(Vec::new(), Some(at));
        // The highlighted line's fill, live: the one picked shape the ghost is read by, where the ghost's shrink puts it.
        let update = row_of(&window, MenuItem::Update);
        let lit_at = |fills: &[(Rect, Color32)], scale: f32, anchor: Pos2| {
            let place = Rect::from_min_max(anchor + (update.min - anchor) * scale, anchor + (update.max - anchor) * scale);
            fills.iter().find(|(rect, _)| (rect.min - place.min).length() < 1e-3 && (rect.max - place.max).length() < 1e-3).map(|(_, fill)| fill.a())
        };
        let lit = |fills: &[(Rect, Color32)]| lit_at(fills, 1.0, Pos2::ZERO);
        let ghost_lit = |window: &Window| {
            let shown = overlay::ghost_shown(&window.ctx, menu_part()).expect("no ghost");
            (lit_at(&window.ghost_fills(), shown.scale, shown.anchor), shown)
        };
        let live = lit(&window.fills).expect("the highlighted line has no fill");
        // Esc: the core's mode leaves the menu in this frame, which still draws it.
        window.frame_at(vec![key_down(Key::Escape, false)], Some(at + 0.01));
        assert!(window.repos().mode == CoreMode::List);
        assert!(overlay::ghosts(&window.ctx).is_empty() && !window.ghosted());
        // From the next frame its ghost is painted in its place.
        let gone = at + 0.02;
        window.frame_at(vec![key_up(Key::Escape)], Some(gone));
        assert_eq!(overlay::ghosts(&window.ctx).iter().map(|(id, _)| *id).collect::<Vec<_>>(), [menu_part()]);
        assert!(window.ghosted() && window.repaint);
        assert!(overlay::shown(&window.ctx, menu_part()).is_none(), "the menu is still shown");
        let (first, shown) = ghost_lit(&window);
        assert_eq!(first, Some(live), "the ghost's first frame is not the menu's last picture");
        assert_eq!((shown.scale.to_bits(), shown.opacity.to_bits()), (1.0f32.to_bits(), 1.0f32.to_bits()), "the ghost jumped: {shown:?}");
        // A click of its own where the ghost's Move to a group stands: no line of the ghost answers, and the screen
        // under it takes the click, as it would with no ghost there.
        let before = screen_state(&window);
        // Its release comes about midway through the fade: the ghost is fainter than the menu was, and still there.
        click_at_time(&mut window, group, gone + 0.015);
        assert!(window.ghosted(), "the ghost was gone before its time");
        let (midway, shown) = ghost_lit(&window);
        let midway = midway.expect("the ghost lost its highlighted line");
        assert!(midway > 0 && midway < live, "the ghost did not fade: {midway} of {live}");
        assert!(shown.scale < 1.0 && shown.scale > crate::theme::MENU_CLOSE_SCALE, "the ghost did not shrink: {shown:?}");
        assert!(!window.open() && window.repos().mode == CoreMode::List, "a line of the ghost answered");
        assert_ne!(screen_state(&window), before, "the screen under the ghost did not take the click");
        let close = f64::from(crate::theme::MOTION_CLOSE);
        window.frame_at(Vec::new(), Some(gone + close - 0.005));
        assert!(window.ghosted() && window.repaint);
        let (_, last) = ghost_lit(&window);
        assert!(last.scale - crate::theme::MENU_CLOSE_SCALE < 0.03 && last.opacity < 0.15, "the ghost is not near its end: {last:?}");
        window.frame_at(Vec::new(), Some(gone + close + 0.001));
        assert!(!window.ghosted() && overlay::ghosts(&window.ctx).is_empty(), "the ghost outlived its time");
        window.frame_at(Vec::new(), Some(gone + 1.0));
        window.frame_at(Vec::new(), Some(gone + 1.1));
        assert!(!window.repaint, "a ghost that is gone asks for frames");
    }

    #[test]
    fn a_ghost_whose_glass_the_baker_dropped_is_painted_without_it() {
        let mut window = moving_demo();
        window.baker = Some(crate::baker::Baker::new());
        let start = open_moving(&mut window, "homelab", 0.5);
        window.frame_at(Vec::new(), Some(start + 1.0));
        window.frame_at(vec![key_down(Key::Escape, false)], Some(start + 1.01));
        window.frame_at(vec![key_up(Key::Escape)], Some(start + 1.02));
        let glass = |window: &Window| -> Vec<egui::TextureId> {
            window
                .ghost
                .iter()
                .filter_map(|clipped| match &clipped.shape {
                    egui::Shape::Mesh(mesh) => Some(mesh.texture_id),
                    _ => None,
                })
                .collect()
        };
        let kept = glass(&window);
        assert_eq!(kept.len(), 1, "the ghost has no glass: {kept:?}");
        // A new theme or backdrop: the baker's pictures go (here the whole baker, as a new wallpaper clears them).
        window.baker = Some(crate::baker::Baker::new());
        assert!(window.ctx.tex_manager().read().meta(kept[0]).is_none(), "the glass's texture is still there");
        window.frame_at(Vec::new(), Some(start + 1.04));
        assert!(window.ghosted(), "the ghost went with its glass");
        assert_eq!(glass(&window), Vec::new(), "the ghost painted a texture that is gone");
    }

    #[test]
    fn the_second_click_of_a_double_click_that_closed_the_menu_lands_on_nothing_under_its_ghost() {
        let mut window = moving_demo();
        let start = open_moving(&mut window, "homelab", 0.5);
        let github = row_of(&window, MenuItem::Github).center();
        let before = screen_state(&window);
        click_at_time(&mut window, github, start + 1.0);
        assert!(window.repos().status == HELD && window.repos().mode == CoreMode::List, "the line did not run");
        // The second click, 0.2 s later on the same place, comes while the ghost fades there: no frame is drawn between
        // the two clicks here, so the ghost starts with the second click's first frame (in the app it would start
        // ~16 ms after the close and be gone by then). What it proves does not hang on that: nothing opens, the table
        // is unchanged.
        click_at_time(&mut window, github, start + 1.2);
        assert!(window.ghosted(), "no ghost under the second click");
        window.frame_at(Vec::new(), Some(start + 1.3));
        assert!(!window.open(), "the second click opened something");
        assert_eq!(screen_state(&window), before, "the second click acted on the table under the ghost");
    }

    #[test]
    fn a_menu_closed_and_opened_again_inside_its_fades_keeps_one_ghost_and_opens_from_nothing() {
        let (open, close) = (f64::from(crate::theme::MOTION_OPEN), f64::from(crate::theme::MOTION_CLOSE));
        let mut born = std::collections::HashMap::new();
        let mut window = moving_demo();
        let mut time = open_moving(&mut window, "homelab", 0.5);
        // Closed a quarter of the way in, while its pane still fades in (it is solid from half way).
        time += open / 4.0;
        window.frame_at(vec![key_down(Key::Escape, false)], Some(time));
        let left = shown_part(&window, menu_part()).opacity;
        assert!(left > 0.0 && left < 1.0, "{left}");
        time += 0.01;
        window.frame_at(vec![key_up(Key::Escape)], Some(time));
        assert_eq!(checked_ghosts(&window, time, &mut born), [menu_part()]);
        // Open again halfway out: the ghost goes at once, and the menu opens from nothing.
        time += close / 2.0 - 0.01;
        let first = open_moving(&mut window, "homelab", time);
        assert!(checked_ghosts(&window, first, &mut born).is_empty(), "the ghost stayed under the menu opened again");
        assert_eq!(shown_part(&window, menu_part()).opacity.to_bits(), 0.0f32.to_bits(), "it did not open from nothing");
        // Another row's menu while one fades: the same, at that row's button.
        time = first + 1.0;
        window.frame_at(Vec::new(), Some(time));
        time += 0.01;
        window.frame_at(vec![key_down(Key::Escape, false)], Some(time));
        time += 0.01;
        window.frame_at(vec![key_up(Key::Escape)], Some(time));
        assert_eq!(checked_ghosts(&window, time, &mut born), [menu_part()]);
        time += 0.03;
        let first = open_moving(&mut window, "notes", time);
        assert!(checked_ghosts(&window, first, &mut born).is_empty(), "the ghost stayed under another row's menu");
        let notes = shown_part(&window, menu_part());
        assert_eq!(notes.opacity.to_bits(), 0.0f32.to_bits());
        assert_eq!(notes.anchor, overlay::menu_origin(window.menu_pane().unwrap(), dots(&window, "notes").center()));
        // It opens, at rest; closed, its ghost goes in its time; then nothing asks for a frame.
        time = first;
        for _ in 0..20 {
            time += 0.02;
            window.frame_at(Vec::new(), Some(time));
            checked_ghosts(&window, time, &mut born);
        }
        window.frame_at(vec![key_down(Key::Escape, false)], Some(time + 0.01));
        for step in 0..12 {
            time += 0.02;
            window.frame_at(if step == 0 { vec![key_up(Key::Escape)] } else { Vec::new() }, Some(time));
            checked_ghosts(&window, time, &mut born);
        }
        assert_eq!(overlay::ghosts(&window.ctx), Vec::new());
        window.frame_at(Vec::new(), Some(time + 0.5));
        assert!(!window.repaint);
    }

    #[test]
    fn the_side_menu_grows_from_its_edge_facing_the_menu_and_fades_out_alone() {
        let mut window = moving_demo();
        let start = open_moving(&mut window, "homelab", 0.5);
        let migrate = rows(&window)[migrate_line(&window)];
        let mut time = start + 1.0;
        for key in [Key::End, Key::ArrowUp] {
            window.frame_at(vec![key_down(key, false)], Some(time));
            window.frame_at(vec![key_up(key)], Some(time + 0.01));
            time += 0.02;
        }
        assert_eq!(window.repos().menu_highlight(), Some(MenuItem::Migrate));
        window.frame_at(vec![key_down(Key::ArrowRight, false)], Some(time));
        time += 0.02;
        window.frame_at(vec![key_up(Key::ArrowRight)], Some(time));
        let side = window.submenu_pane().expect("the side menu was not drawn");
        let first = shown_part(&window, overlay::submenu_part());
        assert_eq!(first.opacity.to_bits(), 0.0f32.to_bits(), "the side menu did not fade in");
        assert_eq!(first.anchor, pos2(side.right(), migrate.center().y), "at the menu's left, it grows from its right edge, level with Migrate");
        let menu = shown_part(&window, menu_part());
        assert_eq!((menu.opacity.to_bits(), menu.scale.to_bits()), (1.0f32.to_bits(), 1.0f32.to_bits()), "the menu moved with it");
        window.frame_at(Vec::new(), Some(time + f64::from(crate::theme::MOTION_OPEN) + 0.001));
        assert!(shown_part(&window, overlay::submenu_part()).whole());
        // Left closes it: its ghost alone fades, the menu stays whole and live.
        time += 1.0;
        window.frame_at(vec![key_down(Key::ArrowLeft, false)], Some(time));
        window.frame_at(vec![key_up(Key::ArrowLeft)], Some(time + 0.01));
        assert_eq!(overlay::ghosts(&window.ctx).iter().map(|(id, _)| *id).collect::<Vec<_>>(), [overlay::submenu_part()]);
        assert!(window.shows(Which::Menu) && shown_part(&window, menu_part()).whole());
        window.frame_at(Vec::new(), Some(time + 0.01 + f64::from(crate::theme::MOTION_CLOSE) + 0.001));
        assert_eq!(overlay::ghosts(&window.ctx), Vec::new());
    }

    #[test]
    fn with_motion_off_a_menu_is_whole_at_once_and_leaves_no_ghost() {
        let mut window = demo();
        open_on(&mut window, "homelab");
        let shown = shown_part(&window, menu_part());
        assert_eq!((shown.opacity.to_bits(), shown.scale.to_bits()), (1.0f32.to_bits(), 1.0f32.to_bits()));
        window.key(Key::Escape);
        window.frame(Vec::new());
        assert!(!window.open() && !window.ghosted() && !window.painted && overlay::ghosts(&window.ctx).is_empty());
        for _ in 0..3 {
            window.frame(Vec::new());
        }
        assert!(!window.repaint, "an idle window asks for frames");
    }

    /// A point on the row `key` in the last frame, on its name, away from its tick and its "…".
    fn on_row(window: &Window, key: &str) -> Pos2 {
        let dots = dots(window, key);
        pos2(dots.center().x - 400.0, dots.center().y)
    }

    /// A right click let go at `at`, its press at egui's clock `pressed` and its release 0.05 s later, and one frame
    /// after it.
    fn right_click_at_time(window: &mut Window, at: Pos2, pressed: f64) {
        let button = |down| Event::PointerButton { pos: at, button: egui::PointerButton::Secondary, pressed: down, modifiers: Modifiers::NONE };
        window.frame_at(vec![Event::PointerMoved(at)], Some(pressed - 0.01));
        window.frame_at(vec![button(true)], Some(pressed));
        window.frame_at(vec![button(false)], Some(pressed + 0.05));
        window.frame_at(Vec::new(), Some(pressed + 0.07));
    }

    /// What the core keeps of an open menu and the table: the highlight, the ticks, what the menu acts on, its line.
    fn menu_state(window: &Window) -> (Option<String>, Vec<String>, Vec<String>, Option<MenuItem>) {
        let repos = window.repos();
        (repos.selected.clone(), repos.marked.clone(), repos.chosen(), repos.menu_highlight())
    }

    /// The places of the top row's and the toolbar's controls on the demo as it starts, with their words.
    fn control_places(layout: &crate::shell::Layout) -> Vec<(String, Rect)> {
        let input = egui::RawInput { screen_rect: Some(crate::dialogs::testing::window()), ..Default::default() };
        let mut controls = Vec::new();
        let session = Session::demo(crate::demo::repos());
        crate::widgets::tests::context()
            .run_ui(input, |ui| {
                let plan = crate::repos_screen::plan(ui.painter(), layout, &session).unwrap();
                controls = crate::repos_screen::control_places(ui.painter(), &plan);
            })
            .drop_without_applying_deltas();
        controls
    }

    #[test]
    fn a_right_click_on_a_row_opens_its_menu_at_the_pointer_as_its_dots_do() {
        for key in ["homelab", "api"] {
            // The "…" on a fresh demo, for what it does to the highlight and the ticks.
            let mut dotted = demo();
            open_on(&mut dotted, key);
            let mut window = demo();
            let at = on_row(&window, key);
            let button = |pressed| Event::PointerButton { pos: at, button: egui::PointerButton::Secondary, pressed, modifiers: Modifiers::NONE };
            window.frame(vec![Event::PointerMoved(at)]);
            let before = screen_state(&window);
            // The press alone does nothing.
            window.frame(vec![button(true)]);
            window.frame(Vec::new());
            assert!(!window.open() && window.repos().mode == CoreMode::List, "{key}: the press opened the menu");
            assert_eq!(screen_state(&window), before, "{key}: the press changed the table");
            // Let go: the menu opens, drawn in the next frame with its corner at the pointer.
            window.frame(vec![button(false)]);
            assert!(window.repos().mode == CoreMode::Menu, "{key}: the release opened no menu");
            window.frame(Vec::new());
            assert!(window.shows(Which::Menu) && window.painted, "{key}: the menu was not drawn");
            assert_eq!(window.screen_menu(), Some(key));
            assert_eq!(window.screen_menu_at(), Some(Anchor::Point(at)));
            let pane = window.menu_pane().unwrap();
            assert_eq!(pane, overlay::menu_rect_at(at, pane.size(), crate::dialogs::testing::window()), "{key}");
            assert_eq!(overlay::menu_origin(pane, at), at, "{key}: its corner is not at the pointer");
            // The highlight and the ticks as the "…" leaves them: homelab alone, its ticks cleared; api with the
            // ticked web.
            assert_eq!(menu_state(&window), menu_state(&dotted), "{key}");
            assert_eq!(window.repos().selected.as_deref(), Some(key));
        }
    }

    #[test]
    fn a_menu_opened_by_a_right_click_grows_from_the_pointer() {
        let mut window = moving_demo();
        let at = on_row(&window, "homelab");
        let button = |pressed| Event::PointerButton { pos: at, button: egui::PointerButton::Secondary, pressed, modifiers: Modifiers::NONE };
        window.frame_at(vec![Event::PointerMoved(at)], Some(0.4));
        window.frame_at(vec![button(true)], Some(0.45));
        window.frame_at(vec![button(false)], Some(0.5));
        window.frame_at(Vec::new(), Some(0.52));
        assert!(window.shows(Which::Menu) && window.painted);
        let first = shown_part(&window, menu_part());
        assert_eq!((first.opacity.to_bits(), first.anchor), (0.0f32.to_bits(), at), "it does not grow from the pointer");
    }

    #[test]
    fn a_right_click_on_another_row_moves_the_menu_there_in_one_click_and_on_its_row_to_the_new_point() {
        let mut born = std::collections::HashMap::new();
        let mut window = moving_demo();
        let first = on_row(&window, "homelab");
        right_click_at_time(&mut window, first, 0.5);
        assert!(window.shows(Which::Menu) && overlay::menu_origin(window.menu_pane().unwrap(), first) == first);
        // On notes: the first menu closes, notes' opens at the new point, opened afresh (from nothing).
        let second = on_row(&window, "notes") + vec2(60.0, 0.0);
        let mut time = 1.5;
        right_click_at_time(&mut window, second, time);
        time += 0.07;
        checked_ghosts(&window, time, &mut born);
        for _ in 0..3 {
            if window.painted && window.shows(Which::Menu) && window.menu_pane().is_some_and(|pane| overlay::menu_origin(pane, second) == second) {
                break;
            }
            time += 0.02;
            window.frame_at(Vec::new(), Some(time));
            checked_ghosts(&window, time, &mut born);
        }
        assert!(window.shows(Which::Menu), "the menu did not open on notes");
        assert_eq!((window.screen_menu(), window.screen_menu_at()), (Some("notes"), Some(Anchor::Point(second))));
        assert_eq!(overlay::menu_origin(window.menu_pane().unwrap(), second), second);
        assert_eq!(window.repos().selected.as_deref(), Some("notes"));
        assert_eq!(window.repos().chosen(), ["notes"]);
        let shown = shown_part(&window, menu_part());
        assert!(shown.opacity < 1.0 && shown.anchor == second, "notes' menu was not opened afresh at its point: {shown:?}");
        assert!(checked_ghosts(&window, time, &mut born).is_empty(), "the first menu's ghost stayed under notes' menu");
        // On notes again, elsewhere on its row: the menu moves to the new point.
        let third = on_row(&window, "notes") - vec2(120.0, 0.0);
        time += 1.0;
        right_click_at_time(&mut window, third, time);
        window.frame_at(Vec::new(), Some(time + 0.1));
        assert!(window.shows(Which::Menu), "the menu did not move");
        assert_eq!((window.screen_menu(), overlay::menu_origin(window.menu_pane().unwrap(), third)), (Some("notes"), third));
        assert_eq!(window.repos().chosen(), ["notes"]);
    }

    #[test]
    fn a_dialog_that_opens_as_a_right_click_moves_the_menu_keeps_its_mode_and_the_ticks() {
        let mut window = demo();
        // The demo's api and web are ticked: a menu on web keeps them; one on notes would clear them.
        window.right_click(on_row(&window, "web"));
        window.frame(Vec::new());
        assert!(window.shows(Which::Menu) && window.repos().is_marked_local("web"));
        // A right click on notes closes the menu, and the screen would open notes' menu in the next frame.
        let second = on_row(&window, "notes");
        let button = |pressed| Event::PointerButton { pos: second, button: egui::PointerButton::Secondary, pressed, modifiers: Modifiers::NONE };
        window.frame(vec![Event::PointerMoved(second)]);
        window.frame(vec![button(true)]);
        window.frame(vec![button(false)]);
        // But a queued run opens its dialog before that frame, as the core's workers do between frames.
        let repos = window.session.repos_mut().unwrap();
        repos.job = Some(crate::dialogs::testing::run(&["api"], 1));
        repos.show_job();
        for _ in 0..3 {
            window.frame(Vec::new());
        }
        assert!(window.repos().mode == CoreMode::Progress && window.shows(Which::Progress), "the menu took the dialog's place");
        assert!(window.repos().is_marked_local("web"), "the ticks were cleared under the dialog");
        assert_ne!(window.repos().selected.as_deref(), Some("notes"), "notes was picked under the dialog");
    }

    #[test]
    fn a_right_click_outside_the_open_menu_closes_it_and_acts_on_nothing_under_it() {
        let layout = demo().layout();
        let lines = crate::repos_view::lines(demo().repos());
        let header = table::dots_rect(layout.panel, &lines, 0.0, "group::home").unwrap();
        let body = table::body_rect(layout.panel);
        let mut places = vec![
            ("a group's header".to_owned(), pos2(header.center().x - 400.0, header.center().y)),
            ("the table's head".to_owned(), pos2(header.center().x - 400.0, f32::midpoint(layout.panel.top(), body.top()))),
            ("the status bar".to_owned(), layout.status.center()),
        ];
        let lines_height: f32 = lines.iter().map(table::height).sum();
        if body.top() + lines_height + 8.0 < body.bottom() {
            places.push(("the room under the last line".to_owned(), pos2(body.center().x, body.bottom() - 4.0)));
        }
        // The controls of the top row and the toolbar under the shield.
        places.extend(control_places(&layout).into_iter().map(|(words, place)| (words, place.center())));
        for (what, at) in places {
            let mut window = demo();
            open_on(&mut window, "homelab");
            if window.menu_pane().unwrap().contains(at) {
                continue;
            }
            let open = screen_state(&window);
            let (sort, status) = (window.repos().sort == devassist_core::repos::state::SortMode::Name, window.repos().status.clone());
            window.right_click(at);
            window.frame(Vec::new());
            window.frame(Vec::new());
            assert!(!window.open() && window.repos().mode == CoreMode::List, "{what}: the menu stayed open");
            assert_eq!(screen_state(&window), open, "{what}: the right click acted under the menu");
            assert_eq!(
                (window.repos().sort == devassist_core::repos::state::SortMode::Name, &window.repos().status),
                (sort, &status),
                "{what}: the right click pressed something"
            );
        }
    }

    #[test]
    fn a_right_click_presses_nothing() {
        let layout = demo().layout();
        // The top row's and the toolbar's controls: nothing opens, runs or changes.
        let controls = control_places(&layout);
        assert!(controls.len() > 5, "{controls:?}");
        for (words, place) in &controls {
            let mut window = demo();
            let before = (
                screen_state(&window),
                window.repos().sort == devassist_core::repos::state::SortMode::Name,
                window.repos().status.clone(),
                window.repos().list_filter.clone(),
            );
            window.right_click(place.center());
            window.frame(Vec::new());
            assert!(!window.open() && window.repos().mode == CoreMode::List, "{words}: a right click opened something");
            let after = (
                screen_state(&window),
                window.repos().sort == devassist_core::repos::state::SortMode::Name,
                window.repos().status.clone(),
                window.repos().list_filter.clone(),
            );
            assert_eq!(after, before, "{words}: a right click pressed it");
        }
        // A group's header: no fold, no menu, no highlight.
        let mut window = demo();
        let lines = crate::repos_view::lines(window.repos());
        let header = table::dots_rect(layout.panel, &lines, 0.0, "group::home").unwrap();
        let before = screen_state(&window);
        window.right_click(pos2(header.center().x - 400.0, header.center().y));
        window.frame(Vec::new());
        assert!(!window.open() && screen_state(&window) == before, "a right click on a group's header acted");
        // The ticked api's tick and its "…": its menu, for api and web, and the tick stays as it was.
        let tick_x = layout.panel.left() + crate::columns::columns(layout.panel.width()).check.left + 8.0;
        for at in [pos2(tick_x, dots(&window, "api").center().y), dots(&window, "api").center()] {
            let mut window = demo();
            window.right_click(at);
            window.frame(Vec::new());
            assert!(window.shows(Which::Menu), "no menu at {at:?}");
            assert_eq!(window.repos().marked, ["api", "web"], "a right click at {at:?} ticked or cleared");
            assert_eq!(window.screen_menu_at(), Some(Anchor::Point(at)));
        }
        // The menu's lines: none runs, the menu stays.
        let mut window = demo();
        open_on(&mut window, "homelab");
        let status = window.repos().status.clone();
        for (index, row) in rows(&window).iter().enumerate() {
            window.right_click(row.center());
            window.frame(Vec::new());
            assert!(window.shows(Which::Menu) && window.repos().migrate_highlight().is_none(), "a right click on line {index} ran it");
            assert_eq!(window.repos().status, status, "a right click on line {index} asked for work");
        }
        // A dialog's buttons and its scrim: the dialog stays, nothing ran.
        let mut window = demo();
        window.session.repos_mut().unwrap().open_group_prompt();
        window.frame(Vec::new());
        window.frame(Vec::new());
        assert!(window.shows(Which::Group));
        let mut places: Vec<Pos2> = window.buttons().into_iter().map(|(place, _)| place.center()).collect();
        places.push(pos2(layout.panel.left() + 20.0, layout.panel.center().y));
        let prompt = window.repos().group_prompt.as_ref().map(|prompt| (prompt.input.clone(), prompt.repos.clone()));
        for at in places {
            window.right_click(at);
            window.frame(Vec::new());
            assert!(window.shows(Which::Group), "a right click at {at:?} closed the group dialog");
            assert_eq!(window.repos().group_prompt.as_ref().map(|prompt| (prompt.input.clone(), prompt.repos.clone())), prompt);
        }
    }

    #[test]
    fn a_menu_at_a_point_stays_there_as_the_list_moves_and_closes_when_its_row_goes() {
        let lines = crate::repos_view::lines(demo().repos());
        let keys: Vec<String> = lines
            .iter()
            .map(|line| match line {
                Line::Group(group) => group.key.clone(),
                Line::Repo(repo) => repo.key.clone(),
            })
            .collect();
        // The last repository, and a group above it that is not its own: folded, the rows under it move up.
        let last = lines.iter().rev().find_map(|line| match line {
            Line::Repo(repo) => Some(repo.key.clone()),
            Line::Group(_) => None,
        });
        let last = last.expect("no repository");
        let own = keys[..keys.iter().position(|key| *key == last).unwrap()].iter().rev().find(|key| key.starts_with(GROUP_KEY)).cloned();
        let above = keys.iter().find(|key| key.starts_with(GROUP_KEY) && Some(*key) != own.as_ref()).cloned();
        let (own, above) = (own.expect("its group"), above.expect("a group above it"));
        for anchor in ["point", "dots"] {
            let mut window = demo();
            let at = on_row(&window, &last);
            if anchor == "point" {
                window.right_click(at);
            } else {
                open_on(&mut window, &last);
            }
            window.frame(Vec::new());
            let pane = window.menu_pane().unwrap();
            let row = dots(&window, &last);
            window.session.repos_mut().unwrap().toggle_group(above.strip_prefix(GROUP_KEY).unwrap());
            window.frame(Vec::new());
            window.frame(Vec::new());
            assert!(window.shows(Which::Menu), "{anchor}: the menu closed as the list moved");
            let moved = dots(&window, &last);
            assert!(moved.top() < row.top(), "{anchor}: the row did not move up: {row:?} {moved:?}");
            let now = window.menu_pane().unwrap();
            if anchor == "point" {
                assert_eq!(now, pane, "a menu at a point followed its row");
                assert_eq!(overlay::menu_origin(now, at), at);
            } else {
                assert_eq!(now.translate(row.min - moved.min), pane, "a menu under its button did not follow it");
            }
            // Its own group folded: its row is gone, and the menu closes.
            window.session.repos_mut().unwrap().toggle_group(own.strip_prefix(GROUP_KEY).unwrap());
            window.frame(Vec::new());
            window.frame(Vec::new());
            assert!(!window.open() && window.repos().mode == CoreMode::List, "{anchor}: the menu stayed with its row gone");
        }
    }

    /// The menu on homelab, opened by Enter at egui's clock 0.5, with motion on when `moving`, and settled by 1.5; the
    /// pointer in the window, away from it (egui sees no move in the pointer's first place).
    fn menu_on_homelab(moving: bool) -> Window {
        let mut window = if moving { moving_demo() } else { demo() };
        window.frame_at(vec![Event::PointerMoved(pos2(400.0, 160.0))], Some(0.2));
        open_moving(&mut window, "homelab", 0.5);
        window.frame_at(Vec::new(), Some(1.5));
        window
    }

    /// The pointer moved onto Migrate's line, to `at`, at egui's clock `time`, and resting there until the side menu
    /// opens by the rest and is drawn: gives the side menu's pane.
    fn rest_on(window: &mut Window, at: Pos2, time: f64) -> Rect {
        window.frame_at(vec![Event::PointerMoved(at)], Some(time));
        let open = time + f64::from(SUBMENU_INTENT);
        window.frame_at(Vec::new(), Some(open));
        window.frame_at(Vec::new(), Some(open + 0.02));
        assert_eq!(window.repos().migrate_highlight(), Some(MigrateItem::Folder), "the rest did not open the side menu");
        window.submenu_pane().expect("the side menu was not drawn")
    }

    /// The place of Migrate among a menu's lines at `rows`: of every line, or of every line but Show the forks.
    fn migrate_among(rows: &[Rect]) -> usize {
        side_line(&if rows.len() == MenuItem::ALL.len() { MenuItem::ALL.to_vec() } else { without_show_forks() })
    }

    /// Where the pointer rests on Migrate's line among `lines` before it moves to the side menu: near its right end.
    fn on_migrate(lines: &[Rect]) -> Pos2 {
        let migrate = lines[migrate_among(lines)];
        pos2(migrate.right() - 24.0, migrate.center().y)
    }

    /// A point over the line above Migrate's among `lines`, near its left end: on the way from [`on_migrate`] to the
    /// side menu at `side`.
    fn on_the_way(lines: &[Rect], side: Rect) -> Pos2 {
        let above = lines[migrate_among(lines) - 1];
        let stop = pos2(above.left() + 24.0, above.center().y);
        assert!(overlay::aiming(on_migrate(lines), stop, side), "{stop:?} is not on the way to {side:?}");
        stop
    }

    /// The menu's lines among `lines`, but Migrate's, that the last frame painted any fill on.
    fn others_filled(window: &Window, lines: &[Rect]) -> Vec<usize> {
        (0..lines.len())
            .filter(|index| *index != migrate_line(window) && window.fills.iter().any(|(rect, fill)| *rect == lines[*index] && fill.a() > 0))
            .collect()
    }

    #[test]
    fn resting_on_migrate_for_its_intent_opens_the_side_menu_and_less_does_not() {
        let intent = f64::from(SUBMENU_INTENT);
        let mut window = menu_on_homelab(true);
        let lines = rows(&window);
        let migrate = lines[migrate_line(&window)];
        // Onto Migrate and about on it: not open before its intent has passed since the pointer came, and moving on the
        // line does not start the wait again.
        window.frame_at(vec![Event::PointerMoved(migrate.center())], Some(2.0));
        assert_eq!((window.repos().menu_highlight(), window.repos().migrate_highlight()), (Some(MenuItem::Migrate), None));
        window.frame_at(vec![Event::PointerMoved(migrate.center() + vec2(40.0, 4.0))], Some(2.1));
        window.frame_at(Vec::new(), Some(2.0 + intent - 0.01));
        assert_eq!(window.repos().migrate_highlight(), None, "open before its intent");
        // At its intent, the pointer still: open, and drawn in the next frame, where its glass was baked.
        window.frame_at(Vec::new(), Some(2.0 + intent));
        assert_eq!((window.repos().menu_highlight(), window.repos().migrate_highlight()), (Some(MenuItem::Migrate), Some(MigrateItem::Folder)));
        window.frame_at(Vec::new(), Some(2.0 + intent + 0.02));
        assert!(window.submenu_pane().is_some() && window.baked_side == window.submenu_pane(), "not drawn where its glass was baked");
        // Left closes it, as before, and the pointer resting on Migrate does not open it again.
        window.frame_at(vec![key_down(Key::ArrowLeft, false)], Some(3.0));
        window.frame_at(vec![key_up(Key::ArrowLeft)], Some(3.05));
        window.frame_at(Vec::new(), Some(4.0));
        assert!(window.shows(Which::Menu) && window.repos().migrate_highlight().is_none(), "the rest opened it again");
        // On Migrate for less than its intent, then away: it does not open.
        window.frame_at(vec![Event::PointerMoved(lines[2].center())], Some(4.2));
        window.frame_at(vec![Event::PointerMoved(migrate.center())], Some(4.3));
        window.frame_at(vec![Event::PointerMoved(lines[2].center())], Some(4.3 + intent - 0.01));
        window.frame_at(Vec::new(), Some(5.0));
        assert_eq!((window.repos().menu_highlight(), window.repos().migrate_highlight()), (Some(MenuItem::Github), None));
        // Back on Migrate: it waits its whole intent from the return.
        window.frame_at(vec![Event::PointerMoved(migrate.center())], Some(5.1));
        window.frame_at(Vec::new(), Some(5.1 + intent - 0.01));
        assert!(window.repos().migrate_highlight().is_none(), "the wait did not start again from the return");
        window.frame_at(Vec::new(), Some(5.1 + intent));
        assert_eq!(window.repos().migrate_highlight(), Some(MigrateItem::Folder));
    }

    #[test]
    fn a_straight_move_toward_the_side_menu_across_other_lines_keeps_it_open_and_lights_none_of_them() {
        let mut window = menu_on_homelab(true);
        let lines = rows(&window);
        let start = on_migrate(&lines);
        let side = rest_on(&mut window, start, 2.0);
        // From near Migrate's right end to near the side menu's top right corner, straight: over the rule and the line
        // above Migrate, through the gap, onto the side menu's first line.
        let target = pos2(side.right() - 12.0, side.top() + 8.0);
        let (steps, mut crossed) = (16u8, 0);
        for step in 1..=steps {
            let at = start.lerp(target, f32::from(step) / f32::from(steps));
            window.frame_at(vec![Event::PointerMoved(at)], Some(3.0 + 0.016 * f64::from(step)));
            crossed += usize::from(lines.iter().enumerate().any(|(index, line)| index != migrate_line(&window) && line.contains(at)));
            assert!(window.repos().migrate_highlight().is_some(), "the side menu closed at {at:?}");
            assert_eq!(window.repos().menu_highlight(), Some(MenuItem::Migrate), "another line took the highlight at {at:?}");
            assert_eq!(others_filled(&window, &lines), Vec::<usize>::new(), "another line was lit at {at:?}");
        }
        assert!(crossed >= 3, "the way crossed no other line ({crossed} steps)");
        assert_eq!(window.repos().migrate_highlight(), Some(MigrateItem::Folder), "the side menu's first line is not highlighted");
        assert!(window.submenu_pane().is_some());
    }

    #[test]
    fn stopping_on_the_way_for_its_grace_closes_the_side_menu_and_the_line_under_the_pointer_takes_the_hover() {
        let grace = f64::from(SUBMENU_GRACE);
        let mut window = menu_on_homelab(true);
        let lines = rows(&window);
        let side = rest_on(&mut window, on_migrate(&lines), 2.0);
        let stop = on_the_way(&lines, side);
        window.frame_at(vec![Event::PointerMoved(stop)], Some(3.0));
        assert_eq!((window.repos().menu_highlight(), window.repos().migrate_highlight()), (Some(MenuItem::Migrate), Some(MigrateItem::Folder)));
        window.frame_at(Vec::new(), Some(3.0 + grace - 0.01));
        assert!(window.repos().migrate_highlight().is_some(), "closed before its grace");
        assert_eq!(others_filled(&window, &lines), Vec::<usize>::new());
        // Its grace over with the pointer still: the side menu closes, the line under the pointer is highlighted.
        window.frame_at(Vec::new(), Some(3.0 + grace));
        assert_eq!((window.repos().menu_highlight(), window.repos().migrate_highlight()), (Some(MenuItem::AllForks), None));
        window.frame_at(Vec::new(), Some(4.0));
        assert!(window.submenu_pane().is_none() && window.shows(Which::Menu));
        assert_eq!(others_filled(&window, &lines), [migrate_line(&window) - 1], "the line under the pointer is not lit");
    }

    #[test]
    fn moving_away_from_the_side_menu_closes_it_at_once() {
        let mut window = menu_on_homelab(true);
        let lines = rows(&window);
        let migrate = migrate_line(&window);
        // Up, away from it, onto Open on GitHub.
        rest_on(&mut window, on_migrate(&lines), 2.0);
        window.frame_at(vec![Event::PointerMoved(lines[2].center())], Some(3.0));
        assert_eq!((window.repos().menu_highlight(), window.repos().migrate_highlight()), (Some(MenuItem::Github), None));
        // Down onto Remove, below the side menu.
        rest_on(&mut window, on_migrate(&lines), 4.0);
        window.frame_at(vec![Event::PointerMoved(lines[migrate + 1].center())], Some(5.0));
        assert_eq!((window.repos().menu_highlight(), window.repos().migrate_highlight()), (Some(MenuItem::Remove), None));
        // On the way, then onto a line off it: closed as it comes there.
        let side = rest_on(&mut window, on_migrate(&lines), 6.0);
        window.frame_at(vec![Event::PointerMoved(on_the_way(&lines, side))], Some(7.0));
        assert!(window.repos().migrate_highlight().is_some());
        window.frame_at(vec![Event::PointerMoved(lines[migrate - 2].center())], Some(7.05));
        assert_eq!((window.repos().menu_highlight(), window.repos().migrate_highlight()), (Some(MenuItem::Forks), None));
    }

    #[test]
    fn on_the_way_to_the_side_menu_its_keys_act_in_it_and_a_click_acts_on_the_line_under_the_pointer() {
        let mut window = menu_on_homelab(true);
        let lines = rows(&window);
        let side = rest_on(&mut window, on_migrate(&lines), 2.0);
        let stop = on_the_way(&lines, side);
        window.frame_at(vec![Event::PointerMoved(stop)], Some(3.0));
        // Down moves in the side menu, as before.
        window.frame_at(vec![key_down(Key::ArrowDown, false)], Some(3.04));
        window.frame_at(vec![key_up(Key::ArrowDown)], Some(3.06));
        assert_eq!((window.repos().menu_highlight(), window.repos().migrate_highlight()), (Some(MenuItem::Migrate), Some(MigrateItem::Service)));
        // A click there runs the line under the pointer, which the move did not highlight, and the menu closes with
        // its side menu.
        let stamp = window.repos().status_stamp();
        click_at_time(&mut window, stop, 3.15);
        assert_eq!(window.repos().status, HELD);
        assert_eq!(window.repos().status_stamp(), stamp + 1);
        assert!(window.repos().mode == CoreMode::List && window.repos().migrate_highlight().is_none());
    }

    #[test]
    fn with_motion_off_the_rest_and_the_aim_work_and_ask_for_their_frames_only() {
        let (intent, grace) = (f64::from(SUBMENU_INTENT), f64::from(SUBMENU_GRACE));
        // How long after its last frame the window asked for the next, in seconds.
        let asked = |window: &Window| window.repaint_delay.as_secs_f64();
        let mut window = menu_on_homelab(false);
        // (egui asks for one more frame after a frame that had input or changed what it shows.)
        window.frame_at(Vec::new(), Some(1.6));
        assert_eq!(window.repaint_delay, Duration::MAX, "an idle menu asked for a frame");
        let lines = rows(&window);
        let migrate = migrate_line(&window);
        // The rest asks for the frame it runs out in, and it opens then.
        window.frame_at(vec![Event::PointerMoved(on_migrate(&lines))], Some(2.0));
        window.frame_at(Vec::new(), Some(2.04));
        window.frame_at(Vec::new(), Some(2.08));
        assert!((asked(&window) - (intent - 0.08)).abs() < 1e-3, "{:?} asked for", window.repaint_delay);
        window.frame_at(Vec::new(), Some(2.0 + intent));
        assert_eq!(window.repos().migrate_highlight(), Some(MigrateItem::Folder));
        window.frame_at(Vec::new(), Some(2.0 + intent + 0.02));
        let side = window.submenu_pane().expect("the side menu was not drawn");
        window.frame_at(Vec::new(), Some(2.5));
        window.frame_at(Vec::new(), Some(2.6));
        assert_eq!(window.repaint_delay, Duration::MAX, "an open side menu asked for a frame");
        // On the way: no other line lit, and the frame its grace runs out in is asked for.
        let stop = on_the_way(&lines, side);
        window.frame_at(vec![Event::PointerMoved(stop)], Some(3.0));
        window.frame_at(Vec::new(), Some(3.04));
        window.frame_at(Vec::new(), Some(3.08));
        assert_eq!(lit(&window), [lines[migrate], side_rows(&window)[0]]);
        assert!((asked(&window) - (grace - 0.08)).abs() < 1e-3, "{:?} asked for", window.repaint_delay);
        window.frame_at(Vec::new(), Some(3.0 + grace));
        assert_eq!((window.repos().menu_highlight(), window.repos().migrate_highlight()), (Some(MenuItem::AllForks), None));
        assert_eq!(lit(&window), [lines[migrate - 1]]);
        window.frame_at(Vec::new(), Some(3.5));
        window.frame_at(Vec::new(), Some(3.6));
        assert_eq!(window.repaint_delay, Duration::MAX, "a closed side menu asked for a frame");
    }

    /// Moves the pointer straight from `start` to `target` in `steps` frames `step` seconds apart from egui's clock
    /// `time`, checking at each that the side menu stays open and no other line of `lines` takes the highlight or a
    /// fill; gives how many of the frames had the pointer over another line.
    fn aim(window: &mut Window, lines: &[Rect], (start, target): (Pos2, Pos2), (time, steps, step): (f64, u8, f64)) -> usize {
        let mut crossed = 0;
        for at_step in 1..=steps {
            let at = start.lerp(target, f32::from(at_step) / f32::from(steps));
            window.frame_at(vec![Event::PointerMoved(at)], Some(time + step * f64::from(at_step)));
            crossed += usize::from(lines.iter().enumerate().any(|(index, line)| index != migrate_line(window) && line.contains(at)));
            assert!(window.repos().migrate_highlight().is_some(), "the side menu closed at {at:?}");
            assert_eq!(window.repos().menu_highlight(), Some(MenuItem::Migrate), "another line took the highlight at {at:?}");
            assert_eq!(others_filled(window, lines), Vec::<usize>::new(), "another line was lit at {at:?}");
        }
        crossed
    }

    #[test]
    fn an_approach_slower_than_the_grace_that_keeps_coming_nearer_keeps_the_side_menu_open() {
        // The grace bounds a stop, not the way: each step comes nearer within it, so the whole way may take longer.
        let grace = f64::from(SUBMENU_GRACE);
        let mut window = menu_on_homelab(true);
        let lines = rows(&window);
        let start = on_migrate(&lines);
        let side = rest_on(&mut window, start, 2.0);
        let target = pos2(side.right() - 12.0, side.top() + 8.0);
        let (steps, step) = (16u8, grace / 3.0);
        assert!(f64::from(steps) * step > 2.0 * grace, "the way is not longer than the grace");
        let crossed = aim(&mut window, &lines, (start, target), (3.0, steps, step));
        assert!(crossed >= 3, "the way crossed no other line ({crossed} steps)");
        assert_eq!(window.repos().migrate_highlight(), Some(MigrateItem::Folder), "the side menu's first line is not highlighted");
    }

    #[test]
    fn a_side_menu_on_the_menus_right_opens_by_a_rest_and_stays_open_on_the_way_to_it() {
        let mut window = moving_demo();
        // The sidebar hidden, a menu at a point near the panel's left edge: it stands right of the point, and its side
        // menu, with no room at its left, at its right.
        window.sidebar = false;
        window.frame_at(Vec::new(), Some(0.1));
        let layout = window.layout();
        let at = pos2(layout.panel.left() + 40.0, on_row(&window, "homelab").y);
        right_click_at_time(&mut window, at, 0.5);
        window.frame_at(Vec::new(), Some(1.5));
        assert!(window.shows(Which::Menu) && window.screen_menu() == Some("homelab"));
        let lines = rows(&window);
        let migrate = lines[migrate_line(&window)];
        // At Migrate's left end, so the way to the side menu runs across the line above.
        let start = pos2(migrate.left() + 24.0, migrate.center().y);
        let side = rest_on(&mut window, start, 2.0);
        let pane = window.menu_pane().unwrap();
        assert!(side.left() >= pane.right(), "the side menu {side:?} is not at the right of {pane:?}");
        let target = pos2(side.left() + 12.0, side.top() + 8.0);
        let crossed = aim(&mut window, &lines, (start, target), (3.0, 16, 0.016));
        assert!(crossed >= 3, "the way crossed no other line ({crossed} steps)");
        assert_eq!(window.repos().migrate_highlight(), Some(MigrateItem::Folder));
        // Away from it, onto a line above: it closes at once, and that line is highlighted.
        window.frame_at(vec![Event::PointerMoved(lines[2].center())], Some(4.0));
        assert_eq!((window.repos().menu_highlight(), window.repos().migrate_highlight()), (Some(MenuItem::Github), None));
    }

    #[test]
    fn a_click_on_another_line_on_the_way_to_the_side_menu_runs_that_line() {
        use devassist_core::repos::state::HeldWish;
        let mut window = menu_on_homelab(true);
        // The player listens: the line that runs hands its wish over, which names it.
        window.session.repos_mut().unwrap().held_player(true);
        let lines = rows(&window);
        let side = rest_on(&mut window, on_migrate(&lines), 2.0);
        let stop = on_the_way(&lines, side);
        assert_eq!(lines_of(&window)[migrate_line(&window) - 1], MenuItem::AllForks);
        window.frame_at(vec![Event::PointerMoved(stop)], Some(3.0));
        assert_eq!((window.repos().menu_highlight(), window.repos().migrate_highlight()), (Some(MenuItem::Migrate), Some(MigrateItem::Folder)));
        click_at_time(&mut window, stop, 3.1);
        window.frame_at(Vec::new(), Some(3.2));
        assert!(window.repos().mode == CoreMode::List && !window.open(), "the menu stayed, or a dialog opened");
        let wish = window.session.repos_mut().unwrap().take_held_wish();
        assert!(matches!(wish, Some(HeldWish::AllForks(_))), "not the line under the pointer ran: {wish:?}");
    }

    #[test]
    fn a_key_that_takes_the_highlight_off_migrate_ends_a_pending_rest() {
        let intent = f64::from(SUBMENU_INTENT);
        let mut window = menu_on_homelab(true);
        let lines = rows(&window);
        window.frame_at(vec![Event::PointerMoved(on_migrate(&lines))], Some(2.0));
        assert_eq!(window.repos().menu_highlight(), Some(MenuItem::Migrate));
        // Up, before the rest is over: the highlight moves, and the rest is over with the pointer still on Migrate.
        window.frame_at(vec![key_down(Key::ArrowUp, false)], Some(2.0 + intent / 4.0));
        window.frame_at(vec![key_up(Key::ArrowUp)], Some(2.0 + intent / 3.0));
        assert_eq!(window.repos().menu_highlight(), Some(MenuItem::AllForks));
        // Down, back onto Migrate, still inside the rest's time: the rest that was pending does not open it, and the
        // pointer, which has not moved since, starts no other.
        window.frame_at(vec![key_down(Key::ArrowDown, false)], Some(2.0 + intent / 2.0));
        window.frame_at(vec![key_up(Key::ArrowDown)], Some(2.0 + intent * 2.0 / 3.0));
        assert_eq!(window.repos().menu_highlight(), Some(MenuItem::Migrate));
        for time in [2.0 + intent, 2.0 + intent + 0.05, 3.0] {
            window.frame_at(Vec::new(), Some(time));
            assert_eq!(window.repos().migrate_highlight(), None, "the ended rest opened the side menu at {time}");
            assert_eq!(window.repos().menu_highlight(), Some(MenuItem::Migrate), "the highlight moved at {time}");
        }
        window.frame_at(Vec::new(), Some(3.1));
        assert_eq!(window.repaint_delay, Duration::MAX, "the menu asks for frames at rest");
    }
}
