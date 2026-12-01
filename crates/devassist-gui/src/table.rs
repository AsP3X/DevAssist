//! The repositories table: a head row and the lines in view on a frosted panel, each cell drawn from what
//! [`crate::repos_view`] decided, at the places [`crate::columns`] gives. It draws and says what was clicked; it
//! changes nothing itself.
//!
//! The lines are of two heights and are placed by hand ([`in_view`]); only those in view are drawn, so a table of
//! a thousand repositories costs a frame no more than one of twelve. The wheel over the table moves it.

use std::collections::HashMap;
use std::f32::consts::{FRAC_PI_2, PI};
use std::sync::Arc;

use egui::epaint::CornerRadiusF32;
use egui::{Align2, Color32, Context, FontFamily, Id, Painter, Pos2, Rect, Response, Role, Sense, Shape, Stroke, Ui, WidgetInfo, pos2, vec2};

use crate::assets::{self, Icon};
use crate::baker::Sheet;
use crate::columns::{self, Columns, Span};
use crate::frost;
use crate::motion::{self, Ease};
use crate::repos_view::{Changes, GroupLine, Line, Lines, Origin, Outline, Pulls, RepoLine, Tone};
use crate::theme::{
    self, CELL_ICON_GAP, DOTS_HEIGHT, DOTS_RADIUS, GROUP_FILL_OPACITY, GROUP_HEIGHT, GROUP_ROW_GAP, HAIRLINE, HEAD_FILL_OPACITY, HEAD_HEIGHT,
    HOVER_OPACITY, ICON, ICON_SMALL, LINE_OPACITY, MOTION_GLIDE, Mode, NAME_ICON_GAP, PROGRESS_HEIGHT, PROGRESS_LEAST, PROGRESS_TRACK_OPACITY,
    PULL_GAP, PULL_ICON_GAP, Palette, RADIUS_PANEL, ROW_HEIGHT, ROW_PAD_RIGHT, RULE_BAR, RULE_BAR_TOP, RULE_BREAK_END, RULE_BREAK_GAP,
    RULE_FIFTH_OPACITY, RULE_HEIGHT, RULE_LABEL_GAP, RULE_LEGEND_GAP, RULE_TICK, RULE_TICK_FIFTH, RULE_TICK_OPACITY, RULE_WIDTH, RULE_ZERO_WIDTH,
    TEXT, TEXT_SMALL,
};
use crate::widgets::{self, Tick, draw_icon, font};

/// The head over the names.
const REPOSITORY: &str = "Repository";
/// The head over the folders.
const FOLDER: &str = "Folder";
/// The head over the branches.
const BRANCH: &str = "Branch";
/// The head over whether a checkout has uncommitted changes.
const CHANGES: &str = "Changes";
/// The head over the pull requests.
const PULL_REQUESTS: &str = "Pull requests";
/// The head over the rule's left half.
const BEHIND: &str = "Behind";
/// The head over the rule's right half.
const AHEAD: &str = "Ahead";
/// A checkout without uncommitted changes.
const CLEAN: &str = "Clean";
/// A checkout with uncommitted changes.
const UNCOMMITTED: &str = "Uncommitted";
/// A repository GitHub knows no pull requests of.
const NO_PULLS: &str = "None";
/// A repository not read yet.
const READING: &str = "…";
/// What a screen reader says for the head's checkbox.
const SELECT_ALL: &str = "Select all repositories";
/// Before the number of pull requests on the remote that the clone has not saved.
const NEW_MARK: &str = "+";
/// Before the number of saved pull requests that changed on the remote.
const CHANGED_MARK: &str = "~";

/// What a screen reader says for a repository's checkbox.
fn select(name: &str) -> String {
    format!("Select {name}")
}

/// What a person did to the table this frame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Did {
    /// Chose the repository with this key (a click on its row).
    Picked(String),
    /// Ticked or unticked the repository with this key (a click on its box).
    Ticked(String),
    /// Folded or unfolded the group with this key (a click on its header).
    Folded(String),
    /// Ticked or unticked every repository shown (a click on the head's box).
    TickedAll,
    /// Asked for the menu of the repository with this key (a click on its row's "…"), the button at `anchor`.
    Menu {
        /// The repository's key.
        key: String,
        /// Where its button is: the menu stands under it.
        anchor: Rect,
    },
    /// Asked for the menu of the repository with this key by a right click on its row (on its tick and its "…" too),
    /// let go at `at`: the menu stands with its corner there.
    Context {
        /// The repository's key.
        key: String,
        /// Where the secondary button was let go.
        at: Pos2,
    },
    /// Nothing.
    None,
}

/// Which lines are in view: the first line's index, how many, and the first one's top, for lines of the two heights.
///
/// `heights` are the lines' heights from the top, `scroll` how far the table is moved up and `room` the height
/// the lines have. The top is measured from the room's top, so it is zero or less (a line partly scrolled away).
/// No room, or a scroll past the end, is no line in view.
#[must_use]
pub fn in_view(heights: &[f32], scroll: f32, room: f32) -> (usize, usize, f32) {
    let scroll = if scroll.is_finite() { scroll.max(0.0) } else { 0.0 };
    let mut top = 0.0;
    let Some(first) = heights.iter().position(|height| {
        let past = top + height <= scroll;
        if past {
            top += height;
        }
        !past
    }) else {
        return (heights.len(), 0, 0.0);
    };
    let first_top = top - scroll;
    let mut count = 0;
    let mut at = first_top;
    for height in &heights[first..] {
        if at >= room {
            break;
        }
        count += 1;
        at += height;
    }
    (first, count, first_top)
}

/// Draws the head row and the lines in view on a frosted panel in `rect`, and says what was clicked.
///
/// `sheet` is the baker's frosted sheet for the panel, `scroll` how far the lines are moved up: the wheel over the
/// table changes it, and it is held to the content at every frame, also when the lines got fewer. `menu` is the key
/// of the row whose menu is open: its "…" has the selection's fill. Every line is read in outline; a whole line is
/// asked of `lines` only for the rows in view.
#[expect(clippy::too_many_arguments, reason = "the table's one entry: what it draws, on what, and the row whose menu is open")]
pub fn show<L: Lines + ?Sized>(
    ui: &mut Ui,
    rect: Rect,
    lines: &L,
    sheet: &Sheet,
    palette: Palette,
    mode: Mode,
    scroll: &mut f32,
    menu: Option<&str>,
) -> Did {
    let heights = heights(lines);
    let body = body_rect(rect);
    if ui.rect_contains_pointer(rect) {
        *scroll -= ui.input(|input| input.smooth_scroll_delta().y);
    }
    *scroll = held(*scroll, heights.iter().sum(), body.height());

    let window = Rect::from_min_size(Pos2::ZERO, ui.ctx().content_rect().size());
    frost::paint(ui.painter(), window, rect, RADIUS_PANEL, sheet);
    let columns = columns::columns(rect.width());
    let mut did = Did::None;

    let outer_clip = ui.clip_rect();
    ui.set_clip_rect(rect.intersect(outer_clip));
    let head = head_rect(rect);
    draw_head(ui, head, &columns, palette);
    if widgets::checkbox(ui, tick_rect(head, &columns), SELECT_ALL, head_tick(lines), palette, SELECT_ALL).clicked() {
        did = Did::TickedAll;
    }

    // The lines are clipped to the body, and their fills and lines also to the panel's round corners.
    ui.set_clip_rect(body.intersect(outer_clip));
    let ctx = ui.ctx().clone();
    let rows = placed(body, &heights, *scroll);
    let keys: Vec<Id> = (0..lines.count()).map(|index| line_key(lines.outline(index))).collect();
    let moves = Folds::moves(&ctx, ui.scope_id().with("table-folds"), lines, (&keys, &heights), (body, *scroll), &rows);
    // While rows are on their way after a fold the highlight does not glide: its bar is its row's own fill, which goes
    // with the row.
    let bar = Highlight { id: ui.scope_id().with("table-highlight"), list: Id::unique("table-lines"), colour: palette.selection };
    let folding = moves.iter().any(|arrival| !arrival.whole());
    let chosen = (0..lines.count()).position(|index| lines.outline(index).chosen());
    let gliding = !folding && bar.glides(ui.painter(), (rect, body, *scroll), (&heights, &rows), &keys, chosen);
    let mut widths = Widths::kept(&ctx, ui.scope_id().with("table-bar-widths"));
    let layer = ui.layer_id();
    for ((index, row), arrival) in rows.into_iter().zip(moves) {
        widgets::arriving(&ctx, layer, arrival, &[], || {
            let (line, under_line) = (lines.line(index), index + 1 < lines.count());
            if let Some(clicked) = draw_line(ui, row, (&line, under_line, body, rect), &columns, (palette, mode), (gliding, menu), &mut widths) {
                did = clicked;
            }
        });
    }
    widths.keep(&ctx);
    ui.set_clip_rect(outer_clip);
    did
}

/// Draws `line` in the row at `row` of the table at `rect` whose lines have the room `body` (`under_line` when another
/// line follows it), and says what was clicked on it. `gliding` is whether the highlight glides (its bar painted by
/// itself), `menu` the key of the row whose menu is open.
fn draw_line(
    ui: &mut Ui,
    row: Rect,
    (line, under_line, body, rect): (&Line, bool, Rect, Rect),
    columns: &Columns,
    (palette, mode): (Palette, Mode),
    (gliding, menu): (bool, Option<&str>),
    widths: &mut Widths,
) -> Option<Did> {
    let ctx = ui.ctx().clone();
    let mut did = None;
    let shown = row.intersect(body);
    let hovered = ui.rect_contains_pointer(shown) && takes_hover(line.outline());
    // A line's tints are named by its key, so they stay with it as the lines are filtered, sorted or folded.
    let fill = |id: Id| Fill { row, shown, panel: rect, under_line, hover: hover_tint(&ctx, id, hovered, palette) };
    match line {
        Line::Group(group) => {
            let response = ui.interact(shown, ui.scope_id().with(("table-group", &group.key)), Sense::CLICK);
            response.widget_info(|| WidgetInfo::labeled(Role::Button, true, &group.name));
            let highlight = widgets::tint(ui.ctx(), response.id.with("chosen"), group.chosen, Color32::TRANSPARENT, palette.selection);
            // While the highlight glides, its bar is painted by itself.
            let highlight = if gliding { Color32::TRANSPARENT } else { highlight };
            draw_fill(ui.painter(), &fill(response.id), &[soft(palette, GROUP_FILL_OPACITY), highlight], palette);
            draw_group(ui, row, columns, group, palette);
            if response.clicked() {
                did = Some(Did::Folded(group.key.clone()));
            }
        }
        Line::Repo(repo) => {
            let response = ui.interact(shown, ui.scope_id().with(("table-row", &repo.key)), Sense::CLICK);
            response.widget_info(|| WidgetInfo::labeled(Role::Row, true, &repo.name));
            draw_fill(ui.painter(), &fill(response.id), &[repo_fill(&ctx, response.id, repo, (palette, mode), gliding)], palette);
            draw_repo(ui, row, columns, repo, palette, (response.id, widths));
            let tick = if repo.ticked { Tick::On } else { Tick::Off };
            // Placed on the whole row, so the box keeps to the row's centre line; the clip keeps its press to the
            // part shown.
            let ticked = widgets::checkbox(ui, tick_rect(row, columns), &repo.key, tick, palette, &select(&repo.name));
            let dots = cell(row, columns.action);
            let open = menu == Some(repo.key.as_str());
            let asked = draw_dots(ui, dots, shown, &repo.key, &repo.name, open, palette);
            // A right click anywhere on the row, its tick and its "…" too, asks for its menu, and is no press of them.
            let right = [&response, &ticked, &asked].into_iter().any(Response::secondary_clicked);
            if ticked.clicked() {
                did = Some(Did::Ticked(repo.key.clone()));
            } else if asked.clicked() {
                did = Some(Did::Menu { key: repo.key.clone(), anchor: dots });
            } else if response.clicked() {
                did = Some(Did::Picked(repo.key.clone()));
            } else if right && let Some(at) = ui.input(|input| input.pointer.interact_pos()) {
                did = Some(Did::Context { key: repo.key.clone(), at });
            }
        }
    }
    did
}

/// What a table keeps from one pass to the next for its folds: every line's place in the last pass (its key, its top
/// unscrolled), the room's top and the scroll then, which groups were folded, and the rows in view on their way: a row
/// gliding to its new place after a fold (the pass it started in, and how far from its place it started), and a row
/// that came as its group unfolded (the pass it came in), with how far from its place each was painted.
#[derive(Clone, Default)]
struct Folds {
    pass: u64,
    places: Arc<Vec<(Id, f32)>>,
    body_top: f32,
    scroll: f32,
    folded: Arc<HashMap<String, bool>>,
    filtering: bool,
    moving: HashMap<Id, Moving>,
}

/// A row in view on its way after a fold.
#[derive(Clone, Copy, Debug, Default)]
struct Moving {
    /// The pass its glide started in, and how far below its place it started (above when less than 0).
    glide: Option<(u64, f32)>,
    /// The pass it came in, as its group unfolded.
    came: Option<u64>,
    /// How far below its place it was painted in the last pass.
    painted: f32,
}

impl Folds {
    /// How each row in view of `lines` (`placed`, from [`placed`]) is painted in this pass, the table's room at `body`
    /// moved up by `scroll`; `keys` and `heights` are the lines' keys and heights. Only a fold moves a row: in the
    /// pass after a group was folded or unfolded, the rows of a group unfolded fade in and drop into place from above
    /// ([`widgets::arrive`]), and the rows that were there glide from where they were painted to their new places
    /// over [`MOTION_GLIDE`], starting at most [`theme::GLIDE_REACH`] from them. A row that was not in the list goes,
    /// and a filter, a sort, a scroll, the first pass and another size move nothing: every row is at its place at once,
    /// as with motion off. A fold is a group's own fold changing while the filter stays on or off: a filter shows every
    /// group unfolded, so the pass a filter starts or ends in is no fold, and it stops what was on its way. A fold made
    /// while the table arrives ([`widgets::within_arrival`]) moves nothing of its own either: it comes with the table. Their
    /// places, and where they take a press, are the new ones from the first pass.
    fn moves<L: Lines + ?Sized>(
        ctx: &Context,
        id: Id,
        lines: &L,
        (keys, heights): (&[Id], &[f32]),
        (body, scroll): (Rect, f32),
        placed: &[(usize, Rect)],
    ) -> Vec<widgets::Arrival> {
        let pass = ctx.cumulative_pass_nr();
        let outlines = || (0..lines.count()).map(|index| lines.outline(index));
        let filtering = outlines().any(|line| matches!(line, Outline::Group(group) if group.filtered));
        let kept = ctx.data(|data| data.get_temp::<Folds>(id)).filter(|kept| kept.pass.saturating_add(1) == pass && kept.filtering == filtering);
        let folded: HashMap<String, bool> = outlines()
            .filter_map(|line| match line {
                Outline::Group(group) => Some((group.key.clone(), group.collapsed)),
                Outline::Repo { .. } => None,
            })
            .collect();
        // A fold made while the table itself arrives (back from the forks) comes in with the table: no row of it starts
        // a glide or an arrival of its own, which would go on, and pop, after the table's arrival is over.
        let outer = widgets::within_arrival(ctx);
        let changed = |key: &str| kept.as_ref().and_then(|kept| kept.folded.get(key).copied()).filter(|was| !outer && Some(was) != folded.get(key));
        let any_fold = folded.keys().any(|key| changed(key).is_some());
        // The lines of a group that was folded in the last pass and is not now: they came.
        let mut came = vec![false; lines.count()];
        let mut unfolding = false;
        for (line, came) in outlines().zip(&mut came) {
            match line {
                Outline::Group(group) => unfolding = changed(&group.key) == Some(true),
                Outline::Repo { .. } => *came = unfolding,
            }
        }
        let mut tops = Vec::with_capacity(lines.count());
        let mut top = 0.0;
        for (key, height) in keys.iter().zip(heights) {
            tops.push((*key, top));
            top += height;
        }
        let was: HashMap<Id, f32> = match kept.as_ref().filter(|_| any_fold) {
            Some(kept) => kept
                .places
                .iter()
                .map(|(key, top)| (*key, kept.body_top + top - kept.scroll + kept.moving.get(key).map_or(0.0, |moving| moving.painted)))
                .collect(),
            None => HashMap::new(),
        };
        let mut moving = HashMap::new();
        let from = vec2(0.0, -theme::ARRIVE_SLIDE);
        let arrivals = placed
            .iter()
            .map(|(index, row)| {
                let key = keys[*index];
                let before = kept.as_ref().and_then(|kept| kept.moving.get(&key)).copied().unwrap_or_default();
                let now = if came[*index] {
                    Moving { glide: None, came: Some(pass), painted: 0.0 }
                } else if let Some(was) = was
                    .get(&key)
                    .map(|was| (was - row.top()).clamp(-theme::GLIDE_REACH, theme::GLIDE_REACH))
                    .filter(|by| by.abs() > theme::MOTION_SAME)
                {
                    Moving { glide: Some((pass, was)), ..before }
                } else {
                    before
                };
                let glide =
                    now.glide.map_or(0.0, |(since, by)| motion::value_from(ctx, key.with(("fold-glide", since)), 0.0, by, MOTION_GLIDE, Ease::Out));
                let arrival = now
                    .came
                    .map_or(widgets::Arrival::WHOLE, |since| widgets::arrive(ctx, key.with(("fold-came", since)), from))
                    .moved(vec2(0.0, glide));
                if !arrival.whole() {
                    moving.insert(key, Moving { painted: arrival.offset.y, ..now });
                }
                arrival
            })
            .collect();
        let folds = Folds { pass, places: Arc::new(tops), body_top: body.top(), scroll, folded: Arc::new(folded), filtering, moving };
        ctx.data_mut(|data| data.insert_temp(id, folds));
        arrivals
    }
}

/// The widths the bars of a table's rows were drawn at in the last pass, by bar ([`grown`]'s id), and the ones drawn
/// in this pass: a row's bars are kept while they are drawn, and also while the row is busy (a run shows its progress
/// in the rule's place), so a bar that comes back after a run grows from the width it had. A row out of view keeps
/// none (it shows its count at once when it comes back), so there are never more than the rows in view.
struct Widths {
    /// Where they are kept in the context's data.
    id: Id,
    /// The last pass's.
    last: HashMap<Id, f32>,
    /// This pass's.
    now: HashMap<Id, f32>,
}

/// [`Widths`] as kept in the context's data: the pass they were drawn in, and the widths.
#[derive(Clone, Default)]
struct KeptWidths(u64, Arc<HashMap<Id, f32>>);

impl Widths {
    /// The widths kept under `id` from the last pass; none when the table was not drawn in it.
    fn kept(ctx: &Context, id: Id) -> Widths {
        let pass = ctx.cumulative_pass_nr();
        let last = ctx
            .data(|data| data.get_temp::<KeptWidths>(id))
            .filter(|KeptWidths(drawn, _)| drawn.saturating_add(1) == pass)
            .map_or_else(HashMap::new, |KeptWidths(_, widths)| (*widths).clone());
        Widths { id, last, now: HashMap::new() }
    }

    /// The width the bar `bar` had in the last pass, if it was drawn or kept then.
    fn had(&self, bar: Id) -> Option<f32> {
        self.last.get(&bar).copied()
    }

    /// Notes that the bar `bar` was drawn `width` wide in this pass.
    fn drawn(&mut self, bar: Id, width: f32) {
        self.now.insert(bar, width);
    }

    /// Keeps the bars of the row `row`, which shows no rule in this pass (it is busy), as they were.
    fn hold(&mut self, row: Id) {
        for bar in bar_ids(row) {
            if let Some(width) = self.had(bar) {
                self.now.insert(bar, width);
            }
        }
    }

    /// Keeps this pass's widths for the next.
    fn keep(self, ctx: &Context) {
        let pass = ctx.cumulative_pass_nr();
        ctx.data_mut(|data| data.insert_temp(self.id, KeptWidths(pass, Arc::new(self.now))));
    }
}

/// The ids of the behind and the ahead bar of the row `row`.
fn bar_ids(row: Id) -> [Id; 2] {
    [row.with("behind"), row.with("ahead")]
}

/// The height of a line.
#[must_use]
pub fn height(line: &Line) -> f32 {
    outline_height(line.outline())
}

/// The height of a line in outline: it follows from its kind.
#[must_use]
pub fn outline_height(line: Outline<'_>) -> f32 {
    match line {
        Outline::Group(_) => GROUP_HEIGHT,
        Outline::Repo { .. } => ROW_HEIGHT,
    }
}

/// The heights of `lines`, from the top.
#[must_use]
pub fn heights<L: Lines + ?Sized>(lines: &L) -> Vec<f32> {
    (0..lines.count()).map(|index| outline_height(lines.outline(index))).collect()
}

/// The head row of the table at `rect`.
pub(crate) fn head_rect(rect: Rect) -> Rect {
    Rect::from_min_max(rect.min, pos2(rect.right(), rect.top() + HEAD_HEIGHT.min(rect.height())))
}

/// Where the lines are, in the table at `rect`: all of it below the head row. Its height is the room the lines
/// have.
#[must_use]
pub fn body_rect(rect: Rect) -> Rect {
    Rect::from_min_max(pos2(rect.left(), head_rect(rect).bottom()), rect.max)
}

/// The lines in view in the room `body`, each with its index and the whole row it fills (which may reach past
/// `body` at the top or the bottom).
pub(crate) fn placed(body: Rect, heights: &[f32], scroll: f32) -> Vec<(usize, Rect)> {
    let (first, count, top) = in_view(heights, scroll, body.height());
    let mut y = body.top() + top;
    (first..first + count)
        .map(|index| {
            let row = Rect::from_min_max(pos2(body.left(), y), pos2(body.right(), y + heights[index]));
            y = row.bottom();
            (index, row)
        })
        .collect()
}

/// The part of the row at `row` that takes a press on its checkbox: the check column, the row's whole height.
fn tick_rect(row: Rect, columns: &Columns) -> Rect {
    Rect::from_min_max(pos2(row.left() + columns.check.left, row.top()), pos2(row.left() + columns.check.right(), row.bottom()))
}

/// `scroll` held between the top and the furthest the lines of `content` points can be moved up in `room`.
pub(crate) fn held(scroll: f32, content: f32, room: f32) -> f32 {
    let furthest = (content - room).max(0.0);
    if scroll.is_nan() { 0.0 } else { scroll.clamp(0.0, furthest) }
}

/// The head's checkbox: on when every repository shown is ticked, off when none is (or none is shown), some
/// otherwise.
fn head_tick<L: Lines + ?Sized>(lines: &L) -> Tick {
    let (mut ticked, mut repos) = (0, 0);
    for index in 0..lines.count() {
        if let Outline::Repo { ticked: on, .. } = lines.outline(index) {
            repos += 1;
            ticked += usize::from(on);
        }
    }
    match ticked {
        0 => Tick::Off,
        all if all == repos => Tick::On,
        _ => Tick::Some,
    }
}

/// The pieces of a bar from `left`, `width` long: one piece, or, when `over` (more commits than the rule shows),
/// two with a gap near the bar's outer end, which is its left end when `outer_left`.
fn bar_pieces(left: f32, width: f32, over: bool, outer_left: bool) -> Vec<(f32, f32)> {
    let inner = width - RULE_BREAK_END - RULE_BREAK_GAP;
    if !over || inner <= 0.0 {
        return vec![(left, width)];
    }
    if outer_left {
        vec![(left, RULE_BREAK_END), (left + RULE_BREAK_END + RULE_BREAK_GAP, inner)]
    } else {
        vec![(left, inner), (left + width - RULE_BREAK_END, RULE_BREAK_END)]
    }
}

/// The text colour at `opacity`.
pub(crate) fn soft(palette: Palette, opacity: f32) -> Color32 {
    palette.on_glass.gamma_multiply(opacity)
}

/// The cell of `span` in the row at `row`.
fn cell(row: Rect, span: Span) -> Rect {
    Rect::from_min_max(pos2(row.left() + span.left, row.top()), pos2(row.left() + span.right(), row.bottom()))
}

/// A repository row's fill: the ticked rows filled as the drawing fills them, the highlighted one (the keyboard's
/// place) in the selection colour; a row that is both shows the ticked fill. Each fades in and out
/// ([`widgets::tint`]) under the ids of the row's `id`. While the highlight glides (`gliding`) its bar is painted by
/// itself ([`Highlight::glides`]), and no row has the selection's fill.
fn repo_fill(ctx: &Context, id: Id, repo: &RepoLine, (palette, mode): (Palette, Mode), gliding: bool) -> Color32 {
    let chosen = widgets::tint(ctx, id.with("chosen"), repo.chosen, Color32::TRANSPARENT, palette.selection);
    let chosen = if gliding { Color32::TRANSPARENT } else { chosen };
    widgets::tint(ctx, id.with("ticked"), repo.ticked, chosen, theme::selected_fill(mode))
}

/// The key a line's tints and the highlight know it by.
fn line_key(line: Outline<'_>) -> Id {
    match line {
        Outline::Group(group) => Id::unique(("table-group", &group.key)),
        Outline::Repo { key, .. } => Id::unique(("table-row", key)),
    }
}

/// The bar behind a table's highlighted row, as it glides from one row to another: the mark `id` of the rows of the
/// list `list` (the forks of one repository, say), painted in `colour`.
pub(crate) struct Highlight {
    /// The mark's name.
    pub(crate) id: Id,
    /// The list whose rows it marks: in another list it starts afresh.
    pub(crate) list: Id,
    /// Its fill.
    pub(crate) colour: Color32,
}

impl Highlight {
    /// The bar of the row at `chosen` among the rows of `heights` (`keys` naming them), on the panel at `panel` whose
    /// rows have the room `body` and are moved up by `scroll`; `placed` are the rows in view ([`placed`]). It glides
    /// ([`widgets::glide`]) from the row highlighted before when the highlight moved to another row and both are in
    /// view, the one before where it was; while it does, it is painted here, cut to the body and the panel's round
    /// corners, and this says so: the rows then paint no highlight of their own. At rest (also when the rows moved
    /// for another reason: filtered, sorted, folded, scrolled or replaced) nothing is painted here, and the row's own
    /// fill is the bar, as without motion. The rows' places and presses never move.
    pub(crate) fn glides(
        &self,
        painter: &Painter,
        (panel, body, scroll): (Rect, Rect, f32),
        (heights, placed): (&[f32], &[(usize, Rect)]),
        keys: &[Id],
        chosen: Option<usize>,
    ) -> bool {
        let Some(chosen) = chosen.filter(|chosen| placed.iter().any(|(index, _)| index == chosen)) else { return false };
        // Each row's place unscrolled: a scroll moves none.
        let mut tops = Vec::with_capacity(heights.len());
        let mut top = 0.0;
        for height in heights {
            tops.push(top);
            top += height;
        }
        let place = |index: usize| Rect::from_min_max(pos2(body.left(), tops[index]), pos2(body.right(), tops[index] + heights[index]));
        let in_view = |key: Id| placed.iter().find(|(index, _)| keys[*index] == key).map(|(index, _)| place(*index));
        let target = place(chosen);
        let drawn = widgets::glide(painter.ctx(), self.id, self.list, keys[chosen], target, in_view);
        if drawn == target {
            return false;
        }
        fill_inside(painter, drawn.translate(vec2(0.0, body.top() - scroll)).intersect(body), panel, self.colour);
        true
    }
}

/// The hover's tint over the line of `id`: the hover's fill while `hovered`, fading in and out.
pub(crate) fn hover_tint(ctx: &Context, id: Id, hovered: bool, palette: Palette) -> Color32 {
    widgets::tint(ctx, id.with("hover"), hovered, Color32::TRANSPARENT, soft(palette, HOVER_OPACITY))
}

/// Whether the hover is painted over a line under the pointer: not over a ticked or highlighted row, nor over a
/// highlighted group's header, whose own fill already marks it (and the hover over it would leave its text too
/// little contrast).
fn takes_hover(line: Outline<'_>) -> bool {
    match line {
        Outline::Group(group) => !group.chosen,
        Outline::Repo { ticked, chosen, .. } => !ticked && !chosen,
    }
}

/// Where a line's fill goes.
pub(crate) struct Fill {
    /// The whole row.
    pub(crate) row: Rect,
    /// The part of it shown.
    pub(crate) shown: Rect,
    /// The panel, whose round corners the fill keeps inside.
    pub(crate) panel: Rect,
    /// A line is drawn along the row's bottom.
    pub(crate) under_line: bool,
    /// The hover's tint over it ([`hover_tint`]): clear while the pointer is elsewhere.
    pub(crate) hover: Color32,
}

/// Paints a line's fills, one over the other, the hover's tint over them, and the line under it; each cut to the
/// panel's round corners.
pub(crate) fn draw_fill(painter: &Painter, fill: &Fill, fills: &[Color32], palette: Palette) {
    for &colour in fills.iter().chain([&fill.hover]) {
        fill_inside(painter, fill.shown, fill.panel, colour);
    }
    if fill.under_line {
        let line = Rect::from_min_max(pos2(fill.row.left(), fill.row.bottom() - HAIRLINE), fill.row.max).intersect(fill.shown);
        fill_inside(painter, line, fill.panel, soft(palette, LINE_OPACITY));
    }
}

/// Paints the line along the bottom of `row`.
fn draw_line_under(painter: &Painter, row: Rect, palette: Palette) {
    painter.rect_filled(Rect::from_min_max(pos2(row.left(), row.bottom() - HAIRLINE), row.max), 0.0, soft(palette, LINE_OPACITY));
}

/// Paints the part of `shape` that is inside the panel at `panel` with its round corners in `colour`.
pub(crate) fn fill_inside(painter: &Painter, shape: Rect, panel: Rect, colour: Color32) {
    if colour == Color32::TRANSPARENT || !shape.is_positive() {
        return;
    }
    let outline = inside_panel(shape, panel);
    if outline.len() >= 3 {
        painter.add(Shape::convex_polygon(outline, colour, Stroke::NONE));
    }
}

/// The outline of the part of `shape` inside the panel at `panel` with its corners round at [`RADIUS_PANEL`]: a
/// convex polygon whose corners lie on or inside the panel's outline; empty when nothing of `shape` is inside.
fn inside_panel(shape: Rect, panel: Rect) -> Vec<Pos2> {
    let mut points = vec![shape.left_top(), shape.right_top(), shape.right_bottom(), shape.left_bottom()];
    let outline = panel_outline(panel);
    let centre = panel.center();
    for (index, &from) in outline.iter().enumerate() {
        let to = outline[(index + 1) % outline.len()];
        // Which side of the edge from `from` to `to` a point is on; the panel's centre is inside.
        let side = |p: Pos2| (to.x - from.x) * (p.y - from.y) - (to.y - from.y) * (p.x - from.x);
        let inside = |p: Pos2| side(p) * side(centre) >= 0.0;
        let mut kept = Vec::with_capacity(points.len() + 1);
        for (at, &here) in points.iter().enumerate() {
            let next = points[(at + 1) % points.len()];
            if inside(here) {
                kept.push(here);
            }
            if inside(here) != inside(next) {
                let part = side(here) / (side(here) - side(next));
                kept.push(here + (next - here) * part);
            }
        }
        points = kept;
        if points.is_empty() {
            break;
        }
    }
    points
}

/// The outline of the panel at `panel`, clockwise: its four round corners, each cut into [`theme::CORNER_STEPS`]
/// straight pieces whose ends lie on a round [`theme::CORNER_SLACK`] wider than the panel's, so that the pieces
/// stay inside the panel as egui paints it (its own round is cut into pieces too, and its edge is softened).
fn panel_outline(panel: Rect) -> Vec<Pos2> {
    let radius = (RADIUS_PANEL + theme::CORNER_SLACK).min(panel.width() / 2.0).min(panel.height() / 2.0).max(0.0);
    let corners = [
        (pos2(panel.right() - radius, panel.top() + radius), -FRAC_PI_2),
        (pos2(panel.right() - radius, panel.bottom() - radius), 0.0),
        (pos2(panel.left() + radius, panel.bottom() - radius), FRAC_PI_2),
        (pos2(panel.left() + radius, panel.top() + radius), PI),
    ];
    let steps = f32::from(theme::CORNER_STEPS);
    corners
        .into_iter()
        .flat_map(|(centre, start)| {
            (0..=theme::CORNER_STEPS).map(move |step| {
                let angle = start + FRAC_PI_2 * f32::from(step) / steps;
                centre + vec2(angle.cos(), angle.sin()) * radius
            })
        })
        .collect()
}

/// Paints a head row's fill at `head`, its top corners the panel's, and the line under it.
pub(crate) fn draw_head_fill(painter: &Painter, head: Rect, palette: Palette) {
    let corners = CornerRadiusF32 { nw: RADIUS_PANEL, ne: RADIUS_PANEL, sw: 0.0, se: 0.0 };
    painter.rect_filled(head, corners, soft(palette, HEAD_FILL_OPACITY));
    draw_line_under(painter, head, palette);
}

/// Paints the head row's fill, its line and its words (its checkbox is drawn by the caller).
fn draw_head(ui: &Ui, head: Rect, columns: &Columns, palette: Palette) {
    let painter = ui.painter();
    draw_head_fill(painter, head, palette);
    let medium = font(TEXT, assets::medium_family());
    let y = head.center().y;
    let word = |span: Span, text: &str| {
        painter.text(pos2(head.left() + span.left, y), Align2::LEFT_CENTER, text, medium.clone(), palette.on_glass);
    };
    let name = painter.text(pos2(head.left() + columns.name.left, y), Align2::LEFT_CENTER, REPOSITORY, medium.clone(), palette.on_glass);
    draw_icon(painter, pos2(name.right() + CELL_ICON_GAP + ICON_SMALL / 2.0, y), Icon::ArrowUp, ICON_SMALL, palette.quiet);
    for (span, text) in [(columns.folder, FOLDER), (columns.branch, BRANCH), (columns.changes, CHANGES), (columns.pulls, PULL_REQUESTS)] {
        if let Some(span) = span {
            word(span, text);
        }
    }
    let zero = head.left() + columns.origin.left + columns::rule(0, 0).zero;
    painter.text(pos2(zero - RULE_LEGEND_GAP, y), Align2::RIGHT_CENTER, BEHIND, medium.clone(), palette.on_glass);
    painter.text(pos2(zero + RULE_ZERO_WIDTH + RULE_LEGEND_GAP, y), Align2::LEFT_CENTER, AHEAD, medium, palette.on_glass);
}

/// Paints a group's header: its fold arrow, its name and its note.
/// The name keeps to the name column; the note has what is left of the row after it.
fn draw_group(ui: &Ui, row: Rect, columns: &Columns, group: &GroupLine, palette: Palette) {
    let painter = ui.painter();
    let y = row.center().y;
    let arrow = if group.collapsed { Icon::ChevronRight } else { Icon::ChevronDown };
    draw_icon(painter, pos2(row.left() + columns.check.left + ICON / 2.0, y), arrow, ICON, palette.on_glass);
    let medium = font(TEXT, assets::medium_family());
    let left = row.left() + columns.check.right() + GROUP_ROW_GAP;
    let name = widgets::ellipsis(&group.name, &medium, row.left() + columns.name.right() - left, ui);
    let right = draw_text(painter, left, y, name, true, palette.on_glass);
    let small = font(TEXT_SMALL, FontFamily::Proportional);
    let note_left = right + GROUP_ROW_GAP;
    let note = widgets::ellipsis(&group.note, &small, row.right() - ROW_PAD_RIGHT - note_left, ui);
    if !note.is_empty() {
        painter.text(pos2(note_left, y), Align2::LEFT_CENTER, note, small, palette.quiet);
    }
}

/// Paints `text` at the left of `x`, centred on `y`, unless it is empty; gives back where its right end is.
fn draw_text(painter: &Painter, x: f32, y: f32, text: String, medium: bool, colour: Color32) -> f32 {
    if text.is_empty() {
        return x;
    }
    let family = if medium { assets::medium_family() } else { FontFamily::Proportional };
    painter.text(pos2(x, y), Align2::LEFT_CENTER, text, font(TEXT, family), colour).right()
}

/// Paints a repository's cells (its checkbox is drawn by the caller); `id` is its row's, which names its bars, and
/// `widths` keeps what they were drawn at.
fn draw_repo(ui: &Ui, row: Rect, columns: &Columns, repo: &RepoLine, palette: Palette, (id, widths): (Id, &mut Widths)) {
    let painter = ui.painter();
    let y = row.center().y;
    let medium = font(TEXT, assets::medium_family());
    let regular = font(TEXT, FontFamily::Proportional);

    let eye_room = if repo.watched { NAME_ICON_GAP + ICON_SMALL } else { 0.0 };
    let name = widgets::ellipsis(&repo.name, &medium, columns.name.width - eye_room, ui);
    let right = draw_text(painter, row.left() + columns.name.left, y, name, true, palette.on_glass);
    if repo.watched {
        draw_icon(painter, pos2(right + NAME_ICON_GAP + ICON_SMALL / 2.0, y), Icon::Eye, ICON_SMALL, palette.quiet);
    }

    if let Some(span) = columns.folder {
        let folder = widgets::path_to_fit(&repo.folder, &regular, span.width, ui);
        draw_text(painter, row.left() + span.left, y, folder, false, palette.quiet);
    }
    if let Some(span) = columns.branch {
        let left = row.left() + span.left;
        draw_icon(painter, pos2(left + ICON / 2.0, y), Icon::GitBranch, ICON, palette.quiet);
        let branch = widgets::ellipsis(&repo.branch, &regular, span.width - ICON - CELL_ICON_GAP, ui);
        draw_text(painter, left + ICON + CELL_ICON_GAP, y, branch, false, palette.on_glass);
    }
    if let Some(span) = columns.changes {
        let (words, colour) = match repo.changes {
            Changes::Clean => (CLEAN, palette.quiet),
            Changes::Uncommitted => (UNCOMMITTED, palette.on_glass),
            Changes::Unknown => ("", palette.quiet),
        };
        draw_text(painter, row.left() + span.left, y, words.to_owned(), false, colour);
    }
    if let Some(span) = columns.pulls {
        let clipped = painter.with_clip_rect(cell(row, span).intersect(painter.clip_rect()));
        draw_pulls(&clipped, row.left() + span.left, y, repo.pulls, palette);
    }
    draw_origin(ui, cell(row, columns.origin), &repo.origin, palette, (id, widths));
}

/// What a screen reader says for a row's menu button.
fn actions(name: &str) -> String {
    format!("Actions for {name}")
}

/// The menu button of the repository `key` (named `name`) in the cell `dots` (the action column, the row's whole
/// height); it takes the press on the part of it in `shown`. Paints the "…", on the selection's fill while its
/// menu is `open`, on the hover's fill under the pointer.
fn draw_dots(ui: &Ui, dots: Rect, shown: Rect, key: &str, name: &str, open: bool, palette: Palette) -> Response {
    let response = ui.interact(dots.intersect(shown), ui.scope_id().with(("table-dots", key)), Sense::CLICK);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, actions(name)));
    let open_id = response.id.with("open");
    let fill =
        widgets::tint(ui.ctx(), open_id, open, widgets::hover_fill(&response, Color32::TRANSPARENT, soft(palette, HOVER_OPACITY)), palette.selection);
    let ink = widgets::tint(ui.ctx(), open_id, open, palette.quiet, palette.on_glass);
    widgets::fill_unless_clear(ui.painter(), Rect::from_center_size(dots.center(), vec2(dots.width(), DOTS_HEIGHT)), DOTS_RADIUS, fill);
    // Held down, the "…" sinks; its fill stays.
    draw_icon(ui.painter(), dots.center() + widgets::press_sink(&response), Icon::Ellipsis, ICON, ink);
    response
}

/// The key of the repository whose row is at `at` in the table at `rect`, its lines moved up by `scroll`: where its
/// row takes a press, inside the lines' room. `None` on a group's header, the head, the room under the last line, and
/// outside the table.
#[must_use]
pub fn repo_at<L: Lines + ?Sized>(rect: Rect, lines: &L, scroll: f32, at: Pos2) -> Option<&str> {
    let body = body_rect(rect);
    if !body.contains(at) {
        return None;
    }
    placed(body, &heights(lines), scroll).into_iter().find(|(_, row)| row.intersect(body).contains(at)).and_then(|(index, _)| {
        match lines.outline(index) {
            Outline::Repo { key, .. } => Some(key),
            Outline::Group(_) => None,
        }
    })
}

/// Where the menu button of the line with `key` is in the table at `rect`, its lines moved up by `scroll`: the
/// action column, the line's whole height (a group's header has no button, but a menu for what is ticked stands
/// there). A line scrolled out of view gives the nearest edge of the lines' room, with no height, so a menu for it
/// stands at the table's top or bottom. `None` when no line has the key.
#[must_use]
pub fn dots_rect<L: Lines + ?Sized>(rect: Rect, lines: &L, scroll: f32, key: &str) -> Option<Rect> {
    let index = (0..lines.count()).position(|index| lines.outline(index).key() == key)?;
    let body = body_rect(rect);
    let top = body.top() + (0..index).map(|above| outline_height(lines.outline(above))).sum::<f32>() - scroll;
    let row = Rect::from_min_max(pos2(body.left(), top), pos2(body.right(), top + outline_height(lines.outline(index))));
    let dots = cell(row, columns::columns(rect.width()).action);
    let edge = |y: f32| Rect::from_min_max(pos2(dots.left(), y), pos2(dots.right(), y));
    Some(if dots.bottom() <= body.top() {
        edge(body.top())
    } else if dots.top() >= body.bottom() {
        edge(body.bottom())
    } else {
        dots
    })
}

/// Paints the pull requests cell from `left`: open, merged and closed each with its icon (a state with none left
/// out), then what the clone has not saved; "None" when GitHub knows none and nothing waits; nothing when GitHub
/// has not answered and nothing waits.
fn draw_pulls(painter: &Painter, left: f32, y: f32, pulls: Pulls, palette: Palette) {
    let mut x = left;
    for (count, icon) in [(pulls.open, Icon::GitPullRequest), (pulls.merged, Icon::GitMerge), (pulls.closed, Icon::GitPullRequestClosed)] {
        if count > 0 {
            draw_icon(painter, pos2(x + ICON_SMALL / 2.0, y), icon, ICON_SMALL, palette.quiet);
            x = draw_text(painter, x + ICON_SMALL + PULL_ICON_GAP, y, count.to_string(), false, palette.on_glass) + PULL_GAP;
        }
    }
    for (count, mark) in [(pulls.new, NEW_MARK), (pulls.changed, CHANGED_MARK)] {
        if count > 0 {
            x = draw_text(painter, x, y, format!("{mark}{count}"), true, palette.warning) + PULL_GAP;
        }
    }
    let none = [pulls.open, pulls.merged, pulls.closed, pulls.new, pulls.changed].iter().all(|&count| count == 0);
    if pulls.known && none {
        draw_text(painter, left, y, NO_PULLS.to_owned(), false, palette.quiet);
    }
}

/// Paints how the repository stands to its remote in its cell; `id` is its row's. While the row is busy its bars'
/// widths are held in `widths`, so they grow from them once it is measured again.
fn draw_origin(ui: &Ui, cell: Rect, origin: &Origin, palette: Palette, (id, widths): (Id, &mut Widths)) {
    let painter = ui.painter();
    let y = cell.center().y;
    let regular = font(TEXT, FontFamily::Proportional);
    let words_left = cell.left() + RULE_WIDTH + RULE_LABEL_GAP;
    let words_room = cell.right() - words_left;
    match origin {
        Origin::Reading => {
            draw_text(painter, cell.left(), y, READING.to_owned(), false, palette.quiet);
        }
        Origin::Busy { share, text } => {
            widths.hold(id);
            let track = Rect::from_min_size(pos2(cell.left(), y - PROGRESS_HEIGHT / 2.0), vec2(RULE_WIDTH, PROGRESS_HEIGHT));
            painter.rect_filled(track, PROGRESS_HEIGHT / 2.0, soft(palette, PROGRESS_TRACK_OPACITY));
            let filled = (RULE_WIDTH * share.clamp(0.0, 1.0)).round().clamp(PROGRESS_LEAST, RULE_WIDTH);
            painter.rect_filled(Rect::from_min_size(track.min, vec2(filled, PROGRESS_HEIGHT)), PROGRESS_HEIGHT / 2.0, palette.progress);
            draw_text(painter, words_left, y, widgets::ellipsis(text, &regular, words_room, ui), false, palette.on_glass);
        }
        Origin::Failed(reason) => {
            draw_icon(painter, pos2(cell.left() + ICON / 2.0, y), Icon::TriangleAlert, ICON, palette.danger);
            let left = cell.left() + ICON + CELL_ICON_GAP;
            draw_text(painter, left, y, widgets::ellipsis(reason, &regular, cell.right() - left, ui), false, palette.danger);
        }
        Origin::Measured { behind, ahead, text, tone } => {
            draw_rule(painter, cell.left(), y, (*behind, *ahead), palette, (id, widths));
            let (colour, medium) = match tone {
                Tone::Quiet => (palette.quiet, false),
                Tone::Plain => (palette.on_glass, true),
                Tone::Warning => (palette.warning, true),
            };
            let family = if medium { assets::medium_family() } else { FontFamily::Proportional };
            draw_text(painter, words_left, y, widgets::ellipsis(text, &font(TEXT, family), words_room, ui), medium, colour);
        }
    }
}

/// Paints the rule from `left`, centred on `y`: its ticks, its zero line, and the bars of the commits behind (in
/// the warning colour) and ahead, each growing to a new count ([`grown`]) under the ids of the row's `id`, from the
/// width `widths` kept of it when the bar's own movement was forgotten (after a run).
fn draw_rule(painter: &Painter, left: f32, y: f32, (behind, ahead): (u32, u32), palette: Palette, (id, widths): (Id, &mut Widths)) {
    let top = y - RULE_HEIGHT / 2.0;
    draw_scale(painter, left, top, &columns::ticks(), palette);
    let rule = columns::rule(behind, ahead);
    draw_mark(painter, left + rule.zero, top, palette);
    let ctx = painter.ctx();
    let [behind_id, ahead_id] = bar_ids(id);
    let mut grow = |bar_id: Id, bar: Option<(f32, f32)>, anchor: f32, outer_left: bool| {
        let drawn = grown(ctx, bar_id, bar, (anchor, outer_left), widths.had(bar_id));
        widths.drawn(bar_id, drawn.map_or(0.0, |(_, width)| width));
        drawn
    };
    let bars = [
        (grow(behind_id, rule.behind, rule.zero, true), rule.behind_over, true, palette.warning),
        (grow(ahead_id, rule.ahead, rule.zero + RULE_ZERO_WIDTH, false), rule.ahead_over, false, palette.on_glass),
    ];
    for (bar, over, outer_left, colour) in bars {
        if let Some(bar) = bar {
            draw_bar(painter, left, top, bar, over, outer_left, colour);
        }
    }
}

/// Paints the forks table's rule from `left`, centred on `y`: the ticks of its `room` commits, the origin mark at its
/// left edge and the bar of `forward` to the right of it, broken past its room, growing to a new count ([`grown`])
/// under the id `id`. The same pieces as the table's rule.
pub(crate) fn draw_forward(painter: &Painter, left: f32, y: f32, forward: columns::Forward, room: u32, palette: Palette, id: Id) {
    let top = y - RULE_HEIGHT / 2.0;
    draw_scale(painter, left, top, &columns::scale(room), palette);
    draw_mark(painter, left, top, palette);
    if let Some(bar) = grown(painter.ctx(), id, forward.bar, (RULE_ZERO_WIDTH, false), None) {
        draw_bar(painter, left, top, bar, forward.over, false, palette.on_glass);
    }
}

/// A rule's bar `bar` (its left edge and width from the rule's left edge; `None` for none) as it grows or shrinks to a
/// new count, named `id`: over [`MOTION_GLIDE`] (eased out) from the width it had, its fixed end at `anchor` (its
/// right end when `outer_left`, the behind bar's, which grows to the left; else its left end). On first sight (a row
/// that comes into view, say) it is `bar` at once, unless it `had` a width kept from before (a row that was busy):
/// then it grows from that. With motion off it is `bar` at once, and at rest `bar` exactly.
fn grown(ctx: &Context, id: Id, bar: Option<(f32, f32)>, (anchor, outer_left): (f32, bool), had: Option<f32>) -> Option<(f32, f32)> {
    let target = bar.map_or(0.0, |(_, width)| width);
    let width = match had {
        Some(had) => motion::value_from(ctx, id, target, had, MOTION_GLIDE, Ease::Out),
        None => motion::value(ctx, id, target, MOTION_GLIDE, Ease::Out),
    };
    if width.to_bits() == target.to_bits() {
        return bar;
    }
    (width > 0.0).then_some(if outer_left { (anchor - width, width) } else { (anchor, width) })
}

/// Paints the ticks of a rule whose left edge is `left` and top `top`: each at its place of `ticks`, the fifths
/// taller and stronger.
fn draw_scale(painter: &Painter, left: f32, top: f32, ticks: &[(f32, bool)], palette: Palette) {
    let bottom = top + RULE_HEIGHT;
    for &(x, fifth) in ticks {
        let (tall, opacity) = if fifth { (RULE_TICK_FIFTH, RULE_FIFTH_OPACITY) } else { (RULE_TICK, RULE_TICK_OPACITY) };
        painter.rect_filled(Rect::from_min_max(pos2(left + x, bottom - tall), pos2(left + x + HAIRLINE, bottom)), 0.0, soft(palette, opacity));
    }
}

/// Paints a rule's mark (its zero line, or the forks rule's origin) at `x`, the rule's height from `top`.
fn draw_mark(painter: &Painter, x: f32, top: f32, palette: Palette) {
    painter.rect_filled(Rect::from_min_max(pos2(x, top), pos2(x + RULE_ZERO_WIDTH, top + RULE_HEIGHT)), 0.0, palette.on_glass);
}

/// Paints a rule's bar, `(start, width)` from the rule's left edge `left`, under its top `top`, in `colour`: broken
/// near its outer end (its left one when `outer_left`) when it is `over` the rule's room ([`bar_pieces`]).
fn draw_bar(painter: &Painter, left: f32, top: f32, (start, width): (f32, f32), over: bool, outer_left: bool, colour: Color32) {
    for (piece, length) in bar_pieces(left + start, width, over, outer_left) {
        painter.rect_filled(Rect::from_min_size(pos2(piece, top + RULE_BAR_TOP), vec2(length, RULE_BAR)), 0.0, colour);
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use egui::{Event, FullOutput, PointerButton, RawInput, Stroke, TextureId};

    use super::*;
    use devassist_glass::raster::Bitmap;

    use crate::baker::{Scene, sheet_picture};
    use crate::picture;
    use crate::repos_view::{self, RepoLine};
    use crate::theme::Surface;
    use crate::widgets::tests::{Moving, context, filled, moving};

    /// The window the tests draw in, the design's.
    const WINDOW: [f32; 2] = [1440.0, 900.0];

    /// The table's place in the design's window.
    fn table_rect() -> Rect {
        Rect::from_min_size(pos2(280.0, 108.0), vec2(1148.0, 736.0))
    }

    fn sheet() -> Sheet {
        Sheet { texture: TextureId::User(0), uv: Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)), edge: Stroke::NONE }
    }

    fn demo() -> Vec<Line> {
        repos_view::lines(&crate::demo::repos())
    }

    /// `count` lines: the demo's sixteen again and again, the first round as the demo has them and each later
    /// round with keys and names of its own.
    fn many(count: usize) -> Vec<Line> {
        let all = demo();
        (0..count)
            .map(|index| {
                let (round, line) = (index / all.len(), all[index % all.len()].clone());
                if round == 0 {
                    return line;
                }
                match line {
                    Line::Group(group) => {
                        Line::Group(GroupLine { key: format!("{}#{round}", group.key), name: format!("{}#{round}", group.name), ..group })
                    }
                    Line::Repo(repo) => Line::Repo(RepoLine { key: format!("{}#{round}", repo.key), name: format!("{}#{round}", repo.name), ..repo }),
                }
            })
            .collect()
    }

    /// Runs one frame of the table at `rect` with these lines and pointer events; gives back what it said and the
    /// frame's output.
    fn frame(ctx: &egui::Context, rect: Rect, lines: &[Line], events: Vec<Event>, scroll: &mut f32) -> (Did, FullOutput) {
        let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(WINDOW[0], WINDOW[1]))), events, ..Default::default() };
        let mut did = Did::None;
        let output = ctx.run_ui(input, |ui| {
            did = show(ui, rect, lines, &sheet(), theme::palette(Mode::Light), Mode::Light, scroll, None);
        });
        (did, output)
    }

    /// How many shapes a settled frame of the table at `rect` with these lines paints.
    fn shapes(rect: Rect, lines: &[Line]) -> usize {
        let ctx = context();
        let mut scroll = 0.0;
        // The first frame lays the faces out; the second is a frame like any other.
        frame(&ctx, rect, lines, Vec::new(), &mut scroll).1.drop_without_applying_deltas();
        let (_, output) = frame(&ctx, rect, lines, Vec::new(), &mut scroll);
        let count = output.shapes.len();
        output.drop_without_applying_deltas();
        count
    }

    /// What the table says to a press and release at `at`, after the pointer has come there.
    fn click(lines: &[Line], at: Pos2) -> Vec<Did> {
        click_scrolled(lines, at, 0.0)
    }

    /// What the table, its lines moved up by `scroll`, says to a press and release at `at`.
    fn click_scrolled(lines: &[Line], at: Pos2, scroll: f32) -> Vec<Did> {
        let ctx = context();
        let mut scroll = scroll;
        let button = |pressed| Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: egui::Modifiers::default() };
        [Vec::new(), vec![Event::PointerMoved(at)], vec![button(true)], vec![button(false)], Vec::new()]
            .into_iter()
            .map(|events| {
                let (did, output) = frame(&ctx, table_rect(), lines, events, &mut scroll);
                output.drop_without_applying_deltas();
                did
            })
            .collect()
    }

    /// The row of the line at `index` in the table at `table_rect`, unscrolled.
    fn row_of(lines: &[Line], index: usize) -> Rect {
        row_at(lines, index, 0.0)
    }

    /// The row of the line at `index` in the table at `table_rect`, its lines moved up by `scroll`.
    fn row_at(lines: &[Line], index: usize, scroll: f32) -> Rect {
        let heights: Vec<f32> = lines.iter().map(height).collect();
        placed(body_rect(table_rect()), &heights, scroll).into_iter().find(|(at, _)| *at == index).map(|(_, row)| row).unwrap()
    }

    /// The only thing said among `said`, when it is said once on the release and nothing on the other frames.
    fn said_once(said: &[Did]) -> Did {
        let some: Vec<&Did> = said.iter().filter(|did| **did != Did::None).collect();
        assert_eq!(some.len(), 1, "{said:?}");
        assert_eq!(&said[3], some[0], "said on the release: {said:?}");
        some[0].clone()
    }

    #[test]
    fn only_the_lines_in_view_are_counted() {
        let heights: Vec<f32> = (0..1000).map(|i| if i % 10 == 0 { 36.0 } else { 44.0 }).collect();
        let (first, count, top) = in_view(&heights, 0.0, 600.0);
        assert_eq!((first, top), (0, 0.0));
        assert!(count <= 16);
        let (first, count, top) = in_view(&heights, 4320.0, 600.0); // 100 lines down: 10 groups and 90 rows
        assert_eq!((first, top), (100, 0.0));
        assert!(count <= 16);
        assert_eq!(in_view(&[], 50.0, 600.0), (0, 0, 0.0));
        assert_eq!(in_view(&heights, 1.0e9, 600.0).1, 0); // scrolled past the end: nothing, no panic
    }

    #[test]
    fn a_line_partly_scrolled_away_is_in_view_with_its_top_above() {
        let heights = [36.0, 44.0, 44.0, 44.0];
        // 50 down: the header is gone, the first row shows its lower 30 points.
        assert_eq!(in_view(&heights, 50.0, 60.0), (1, 2, -14.0));
        // The lines in view fill the room and no more: 30 + 44 reaches past 60, a third does not start in it.
        assert_eq!(in_view(&heights, 0.0, 80.0), (0, 2, 0.0));
        assert_eq!(in_view(&heights, 0.0, 0.0).1, 0);
        assert_eq!(in_view(&heights, f32::NAN, 60.0).0, 0);
    }

    #[test]
    fn the_scroll_is_held_to_the_content() {
        assert_eq!(held(-5.0, 1000.0, 600.0), 0.0);
        assert_eq!(held(300.0, 1000.0, 600.0), 300.0);
        assert_eq!(held(900.0, 1000.0, 600.0), 400.0);
        assert_eq!(held(900.0, 300.0, 600.0), 0.0); // content shorter than the room does not move
        assert_eq!(held(f32::NAN, 1000.0, 600.0), 0.0);
    }

    #[test]
    fn a_table_whose_lines_got_fewer_scrolls_back_into_them() {
        let ctx = context();
        let mut scroll = 1.0e6;
        let lines = many(100);
        let (_, output) = frame(&ctx, table_rect(), &lines, Vec::new(), &mut scroll);
        output.drop_without_applying_deltas();
        let content: f32 = lines.iter().map(height).sum();
        assert!((scroll - (content - body_rect(table_rect()).height())).abs() < 1e-3, "{scroll}");
        // The demo's sixteen lines fit the room: back to the top.
        let (_, output) = frame(&ctx, table_rect(), &demo(), Vec::new(), &mut scroll);
        output.drop_without_applying_deltas();
        assert_eq!(scroll, 0.0);
    }

    #[test]
    fn a_wheel_over_the_table_moves_it_and_one_elsewhere_does_not() {
        let lines = many(100);
        let wheel = |at: Pos2| {
            let ctx = context();
            let mut scroll = 0.0;
            let mut events = vec![vec![Event::PointerMoved(at)]];
            events.extend((0..20).map(|_| {
                vec![Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: vec2(0.0, -40.0),
                    phase: egui::TouchPhase::Move,
                    source: egui::MouseWheelSource::Wheel,
                    modifiers: egui::Modifiers::default(),
                }]
            }));
            events.extend((0..20).map(|_| Vec::new()));
            for events in events {
                frame(&ctx, table_rect(), &lines, events, &mut scroll).1.drop_without_applying_deltas();
            }
            scroll
        };
        assert!(wheel(table_rect().center()) > 0.0, "the wheel over the table did not move it");
        assert_eq!(wheel(pos2(100.0, 100.0)), 0.0, "a wheel beside the table moved it");
    }

    #[test]
    fn a_frame_of_a_thousand_lines_lays_out_no_more_text_than_a_frame_of_twelve() {
        let rect = Rect::from_min_size(pos2(280.0, 108.0), vec2(1148.0, 700.0));
        let twelve = shapes(rect, &demo());
        let thousand = shapes(rect, &many(1000));
        assert!(twelve > 50, "the demo's frame painted only {twelve} shapes");
        assert!(thousand <= twelve + 20, "a thousand lines painted {thousand} shapes, twelve painted {twelve}");
    }

    #[test]
    fn a_click_on_a_row_picks_it_and_a_click_on_its_box_ticks_it() {
        let lines = demo();
        let columns = columns::columns(table_rect().width());
        // The drawing's second repository is homelab, under the header of home.
        let index = lines.iter().enumerate().filter(|(_, line)| matches!(line, Line::Repo(_))).nth(1).map(|(at, _)| at).unwrap();
        let Line::Repo(second) = &lines[index] else { unreachable!() };
        assert_eq!(second.key, "homelab");
        let row = row_of(&lines, index);
        let name = pos2(row.left() + columns.name.left + columns.name.width / 2.0, row.center().y);
        assert_eq!(said_once(&click(&lines, name)), Did::Picked("homelab".to_owned()));
        let tick = widgets::box_rect(tick_rect(row, &columns)).center();
        assert_eq!(said_once(&click(&lines, tick)), Did::Ticked("homelab".to_owned()));
        let Line::Group(home) = &lines[0] else { panic!("the demo starts with a header") };
        let header = row_of(&lines, 0);
        assert_eq!(said_once(&click(&lines, pos2(header.center().x, header.center().y))), Did::Folded(home.key.clone()));
        let head = head_rect(table_rect());
        assert_eq!(said_once(&click(&lines, widgets::box_rect(tick_rect(head, &columns)).center())), Did::TickedAll);
        // A click on the head's words does nothing yet.
        assert!(click(&lines, pos2(head.left() + columns.name.left + 10.0, head.center().y)).iter().all(|did| *did == Did::None));
    }

    #[test]
    fn each_repository_row_has_a_menu_button_and_a_groups_header_none() {
        let ctx = context();
        let mut scroll = 0.0;
        let lines = demo();
        frame(&ctx, table_rect(), &lines, Vec::new(), &mut scroll).1.drop_without_applying_deltas();
        let (_, output) = frame(&ctx, table_rect(), &lines, Vec::new(), &mut scroll);
        let menu = assets::icon(Icon::Ellipsis).to_string();
        let drawn = output.shapes.iter().filter(|clipped| matches!(&clipped.shape, egui::Shape::Text(text) if text.galley.text() == menu)).count();
        output.drop_without_applying_deltas();
        assert_eq!(drawn, 12, "one for each of the twelve repositories, none on the four headers");
    }

    #[test]
    fn the_dots_of_the_row_whose_menu_is_open_have_the_selections_fill() {
        let lines = demo();
        let filled = |menu: Option<&str>| {
            let ctx = context();
            let mut scroll = 0.0;
            let input = || RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(WINDOW[0], WINDOW[1]))), ..Default::default() };
            let palette = theme::palette(Mode::Light);
            ctx.run_ui(input(), |ui| {
                show(ui, table_rect(), &lines, &sheet(), palette, Mode::Light, &mut scroll, menu);
            })
            .drop_without_applying_deltas();
            let output = ctx.run_ui(input(), |ui| {
                show(ui, table_rect(), &lines, &sheet(), palette, Mode::Light, &mut scroll, menu);
            });
            let fills: Vec<Rect> = output
                .shapes
                .iter()
                .filter_map(|clipped| match &clipped.shape {
                    egui::Shape::Rect(shape) if shape.fill == palette.selection && (shape.rect.height() - DOTS_HEIGHT).abs() < 1e-3 => {
                        Some(shape.rect)
                    }
                    _ => None,
                })
                .collect();
            output.drop_without_applying_deltas();
            fills
        };
        assert_eq!(filled(None), Vec::<Rect>::new());
        let index = lines.iter().position(|line| matches!(line, Line::Repo(repo) if repo.key == "homelab")).unwrap();
        let row = row_of(&lines, index);
        let fills = filled(Some("homelab"));
        assert_eq!(fills.len(), 1, "{fills:?}");
        assert_eq!(fills[0].center().y, row.center().y);
        assert_eq!(fills[0].width(), columns::columns(table_rect().width()).action.width);
    }

    #[test]
    fn a_click_on_the_dots_asks_for_that_rows_menu_at_its_button() {
        let lines = demo();
        let index = lines.iter().position(|line| matches!(line, Line::Repo(repo) if repo.key == "homelab")).unwrap();
        let row = row_of(&lines, index);
        let action = columns::columns(table_rect().width()).action;
        let dots = Rect::from_min_max(pos2(row.left() + action.left, row.top()), pos2(row.left() + action.right(), row.bottom()));
        assert_eq!(dots_rect(table_rect(), &lines, 0.0, "homelab"), Some(dots));
        // The hit area is the column's width and the row's height: its corner is the button's, not the row's.
        let corner = pos2(dots.left() + 1.0, dots.top() + 1.0);
        assert_eq!(said_once(&click(&lines, corner)), Did::Menu { key: "homelab".to_owned(), anchor: dots });
        // Beside it, the row.
        assert_eq!(said_once(&click(&lines, pos2(dots.left() - 4.0, dots.center().y))), Did::Picked("homelab".to_owned()));
        // The drawing's homelab: the button's cell ends at the table's right padding, on the row's bottom.
        assert_eq!((dots.right(), dots.bottom()), (table_rect().right() - theme::ROW_PAD_RIGHT, 272.0));
    }

    #[test]
    fn a_row_scrolled_away_anchors_its_menu_at_the_nearest_edge_of_the_lines() {
        let lines = many(100);
        let body = body_rect(table_rect());
        let first = match &lines[1] {
            Line::Repo(repo) => repo.key.clone(),
            Line::Group(_) => panic!("the second line is a repository"),
        };
        // Scrolled far down: the first rows are above the room.
        let above = dots_rect(table_rect(), &lines, 2000.0, &first).unwrap();
        assert_eq!((above.top(), above.height()), (body.top(), 0.0));
        let last = match lines.last() {
            Some(Line::Repo(repo)) => repo.key.clone(),
            _ => panic!("the last line is a repository"),
        };
        let below = dots_rect(table_rect(), &lines, 0.0, &last).unwrap();
        assert_eq!((below.top(), below.height()), (body.bottom(), 0.0));
        assert_eq!(dots_rect(table_rect(), &lines, 0.0, "nothing"), None);
        // A header has its place too, for a menu of what is ticked opened on it.
        assert!(dots_rect(table_rect(), &lines, 0.0, "group::home").is_some_and(|rect| rect.height() == GROUP_HEIGHT));
    }

    #[test]
    fn the_heads_box_is_on_some_or_off() {
        let lines = demo();
        assert_eq!(head_tick(&lines), Tick::Some, "api and web of twelve");
        let tick_all = |ticked: bool| -> Vec<Line> {
            lines
                .iter()
                .cloned()
                .map(|line| match line {
                    Line::Repo(repo) => Line::Repo(RepoLine { ticked, ..repo }),
                    group @ Line::Group(_) => group,
                })
                .collect()
        };
        assert_eq!(head_tick(&tick_all(true)), Tick::On);
        assert_eq!(head_tick(&tick_all(false)), Tick::Off);
        assert_eq!(head_tick::<[Line]>(&[]), Tick::Off);
    }

    #[test]
    fn a_bar_past_the_scale_is_broken_near_its_outer_end() {
        assert_eq!(bar_pieces(48.0, 32.0, false, true), [(48.0, 32.0)]);
        // Behind: the outer end is at the left.
        assert_eq!(bar_pieces(0.0, 80.0, true, true), [(0.0, 14.0), (20.0, 60.0)]);
        // Ahead: the outer end is at the right, at the rule's end.
        assert_eq!(bar_pieces(81.0, 80.0, true, false), [(81.0, 60.0), (147.0, 14.0)]);
    }

    /// What a picture shows over the wallpaper.
    #[derive(Clone, Copy, PartialEq)]
    enum Drawn {
        /// Nothing: the bare wallpaper.
        Nothing,
        /// The frosted panel alone, without the table on it.
        Panel,
        /// The whole table.
        Table,
    }

    /// A picture of the window over the lake in `mode` at one pixel a point, with `drawn` where the design has the
    /// table: `lines` moved up by `scroll`, the pointer at `pointer`.
    fn render(lines: &[Line], pointer: Option<Pos2>, mode: Mode, scroll: f32, drawn: Drawn) -> Bitmap {
        let scene = Scene { size: WINDOW, pixels_per_point: 1.0, mode, backdrop: "lake".to_owned(), blur: true };
        let (wall, mut bitmap) = picture::wallpaper_window(&scene);
        if drawn == Drawn::Nothing {
            return bitmap;
        }
        let panel = sheet_picture(&wall, &scene, Surface::Panel).unwrap();
        let sheet = Sheet { texture: TextureId::User(1), uv: panel.uv, edge: panel.edge };
        let ctx = context();
        let mut textures = HashMap::from([(sheet.texture, panel.bitmap.image())]);
        let mut scroll = scroll;
        let mut shapes = Vec::new();
        // The first frame lays the faces out; the second is the one painted.
        for _ in 0..2 {
            let events = pointer.map(Event::PointerMoved).into_iter().collect();
            let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(WINDOW[0], WINDOW[1]))), events, ..Default::default() };
            let mut output = ctx.run_ui(input, |ui| {
                if drawn == Drawn::Table {
                    show(ui, table_rect(), lines, &sheet, theme::palette(mode), mode, &mut scroll, None);
                } else {
                    let window = Rect::from_min_size(Pos2::ZERO, vec2(WINDOW[0], WINDOW[1]));
                    frost::paint(ui.painter(), window, table_rect(), RADIUS_PANEL, &sheet);
                }
            });
            picture::take_textures(std::mem::take(&mut output.textures_delta), &mut textures);
            shapes = std::mem::take(&mut output.shapes);
        }
        picture::paint(&mut bitmap, &ctx.tessellate(shapes, 1.0), &textures);
        bitmap
    }

    /// Writes `bitmap` to `target/shots/{name}`.
    fn write(bitmap: &Bitmap, name: &str) {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/shots").join(name);
        crate::screenshot::write_png(&path, &bitmap.image()).unwrap();
        eprintln!("wrote {}", path.display());
    }

    /// Draws a table of `lines` where the design has it, over the lake in `mode`, with the pointer at `pointer`, and
    /// writes the picture to `target/shots/{name}`.
    fn draw_picture(lines: &[Line], pointer: Option<Pos2>, mode: Mode, name: &str) {
        write(&render(lines, pointer, mode, 0.0, Drawn::Table), name);
    }

    /// The demo's lines again and again, moved up so that the bottom of the ticked `api` of the second round is
    /// `above_bottom` points over the panel's bottom edge (below it when negative), with the pointer over the
    /// panel's last points: (lines, scroll, pointer).
    fn overflowing(above_bottom: f32) -> (Vec<Line>, f32, Pos2) {
        let lines = many(100);
        let index = 16 + lines.iter().position(|line| matches!(line, Line::Repo(repo) if repo.name == "api")).unwrap();
        let Line::Repo(api) = &lines[index] else { unreachable!() };
        assert!(api.ticked);
        let bottom_of_api = body_rect(table_rect()).top() + lines[..=index].iter().map(height).sum::<f32>();
        let scroll = bottom_of_api - (table_rect().bottom() - above_bottom);
        let pointer = pos2(table_rect().left() + RADIUS_PANEL * 3.0, table_rect().bottom() - 2.0);
        (lines, scroll, pointer)
    }

    /// Whether two pixels are exactly the same.
    fn same(a: [f32; 4], b: [f32; 4]) -> bool {
        a.map(f32::to_bits) == b.map(f32::to_bits)
    }

    #[test]
    fn nothing_of_the_table_shows_outside_the_panels_round_corners() {
        let rect = table_rect();
        let wall = render(&[], None, Mode::Light, 0.0, Drawn::Nothing);
        let panel = render(&[], None, Mode::Light, 0.0, Drawn::Panel);
        // The ticked row across the edge with its line 6 points above it (the row below 6 points high, under the
        // pointer), and the ticked row's fill reaching 8 points past the edge.
        for above_bottom in [6.0, 12.5, -8.0] {
            let (lines, scroll, pointer) = overflowing(above_bottom);
            let table = render(&lines, Some(pointer), Mode::Light, scroll, Drawn::Table);
            let (mut outside, mut changed) = (0, Vec::new());
            for corner_left in [rect.left(), rect.right() - RADIUS_PANEL] {
                #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "pixels of a 1440 by 900 window")]
                let (x0, y0) = ((corner_left - 2.0) as usize, (rect.bottom() - RADIUS_PANEL - 2.0) as usize);
                for y in y0..y0 + 20 {
                    for x in x0..x0 + 20 {
                        let at = y * wall.w + x;
                        // Outside the panel's outline: where the panel alone leaves the wallpaper as it is.
                        if same(panel.px[at], wall.px[at]) {
                            outside += 1;
                            if !same(table.px[at], wall.px[at]) {
                                changed.push((x, y));
                            }
                        }
                    }
                }
            }
            assert!(outside > 50, "only {outside} pixels outside the corners were looked at");
            assert!(changed.is_empty(), "{above_bottom}: the table painted outside the panel at {changed:?}");
        }
    }

    #[test]
    #[ignore = "writes pictures for a person to look at; run by hand"]
    fn draw_the_demo_table_to_pictures() {
        let (lines, scroll, pointer) = overflowing(6.0);
        write(&render(&lines, Some(pointer), Mode::Light, scroll, Drawn::Table), "table-overflow-light.png");
        draw_picture(&demo(), None, Mode::Light, "table-light.png");
        draw_picture(&demo(), None, Mode::Dark, "table-dark.png");
        // The states the demo does not show: a highlighted row, the pointer over another, a fetch running, bars past the
        // scale, GitHub knowing no pull requests, a folded group.
        let states: Vec<Line> = demo()
            .into_iter()
            .map(|line| match line {
                Line::Repo(repo) => Line::Repo(match repo.name.as_str() {
                    "portal" => RepoLine { chosen: true, ..repo },
                    "customer-portal-i18n" => RepoLine { origin: Origin::Busy { share: 0.5, text: "Receiving, 50%".to_owned() }, ..repo },
                    "DevAssist" => RepoLine {
                        origin: Origin::Measured { behind: 25, ahead: 12, text: "12 ahead, 25 behind".to_owned(), tone: Tone::Plain },
                        ..repo
                    },
                    "homelab" | "recipes" => RepoLine { pulls: Pulls { known: true, ..repo.pulls }, ..repo },
                    "notes" => RepoLine { origin: Origin::Reading, changes: Changes::Unknown, ..repo },
                    _ => repo,
                }),
                Line::Group(group) if group.name == "No group" => Line::Group(GroupLine { collapsed: true, ..group }),
                group @ Line::Group(_) => group,
            })
            .collect();
        let pointer = row_of(&states, 2).center();
        draw_picture(&states, Some(pointer), Mode::Light, "table-states-light.png");
        draw_picture(&states, Some(pointer), Mode::Dark, "table-states-dark.png");
    }

    #[test]
    fn a_fill_is_cut_to_the_panels_round_corners_only_where_it_reaches_them() {
        let panel = table_rect();
        let inner = Rect::from_min_max(pos2(panel.left(), panel.top() + 100.0), pos2(panel.right(), panel.top() + 144.0));
        let outline = inside_panel(inner, panel);
        assert_eq!(outline.len(), 4);
        for corner in [inner.left_top(), inner.right_top(), inner.right_bottom(), inner.left_bottom()] {
            assert!(outline.iter().any(|p| (*p - corner).length() < 1e-3), "{corner:?} lost: {outline:?}");
        }
        // A row across the bottom: every corner of its outline lies inside the panel's round.
        let bottom = Rect::from_min_max(pos2(panel.left(), panel.bottom() - 30.0), pos2(panel.right(), panel.bottom()));
        let cut = inside_panel(bottom, panel);
        assert!(cut.len() > 4, "{cut:?}");
        for p in &cut {
            for centre in
                [pos2(panel.left() + RADIUS_PANEL, panel.bottom() - RADIUS_PANEL), pos2(panel.right() - RADIUS_PANEL, panel.bottom() - RADIUS_PANEL)]
            {
                let beyond = p.y > centre.y && (p.x < panel.left() + RADIUS_PANEL || p.x > panel.right() - RADIUS_PANEL);
                if beyond && (p.x - centre.x).abs() <= RADIUS_PANEL {
                    assert!((*p - centre).length() <= RADIUS_PANEL + 1e-3, "{p:?} is outside the corner at {centre:?}");
                }
            }
        }
        // Nothing of a rectangle below the panel is inside it.
        assert_eq!(inside_panel(Rect::from_min_size(pos2(panel.left(), panel.bottom() + 1.0), vec2(100.0, 10.0)), panel), Vec::<Pos2>::new());
    }

    #[test]
    fn the_ticked_rows_are_filled_and_the_highlighted_one_has_the_selection() {
        let Some(Line::Repo(api)) = demo().into_iter().find(|line| matches!(line, Line::Repo(repo) if repo.name == "api")) else { panic!("no api") };
        for mode in [Mode::Light, Mode::Dark] {
            let palette = theme::palette(mode);
            let ctx = crate::widgets::tests::context();
            assert_eq!(
                repo_fill(&ctx, Id::unique("api"), &RepoLine { ticked: true, chosen: false, ..api.clone() }, (palette, mode), false),
                theme::selected_fill(mode)
            );
            assert_eq!(
                repo_fill(&ctx, Id::unique("api"), &RepoLine { ticked: false, chosen: true, ..api.clone() }, (palette, mode), false),
                palette.selection
            );
            assert_eq!(
                repo_fill(&ctx, Id::unique("api"), &RepoLine { ticked: true, chosen: true, ..api.clone() }, (palette, mode), false),
                theme::selected_fill(mode)
            );
            assert_eq!(
                repo_fill(&ctx, Id::unique("api"), &RepoLine { ticked: false, chosen: false, ..api.clone() }, (palette, mode), false),
                Color32::TRANSPARENT
            );
        }
    }

    #[test]
    fn the_hover_is_painted_only_over_a_line_without_a_fill_of_its_own() {
        let lines = demo();
        let Some(Line::Repo(api)) = lines.iter().find(|line| matches!(line, Line::Repo(repo) if repo.name == "api")).cloned() else {
            panic!("no api")
        };
        let Some(Line::Group(group)) = lines.first().cloned() else { panic!("the demo starts with a header") };
        let repo = |ticked, chosen| Line::Repo(RepoLine { ticked, chosen, ..api.clone() });
        assert!(takes_hover(repo(false, false).outline()));
        assert!(!takes_hover(repo(true, false).outline()));
        assert!(!takes_hover(repo(false, true).outline()));
        assert!(!takes_hover(repo(true, true).outline()));
        assert!(takes_hover(Line::Group(GroupLine { chosen: false, ..group.clone() }).outline()));
        assert!(!takes_hover(Line::Group(GroupLine { chosen: true, ..group }).outline()));
    }

    #[test]
    fn a_row_half_under_the_head_keeps_its_box_on_its_centre_line() {
        let lines = many(100);
        let columns = columns::columns(table_rect().width());
        // The first repository, dotfiles, half under the head row.
        let scroll = GROUP_HEIGHT + ROW_HEIGHT / 2.0;
        let row = row_at(&lines, 1, scroll);
        assert_eq!(row.center().y, body_rect(table_rect()).top());
        let ctx = context();
        let mut moved = scroll;
        frame(&ctx, table_rect(), &lines, Vec::new(), &mut moved).1.drop_without_applying_deltas();
        let (_, output) = frame(&ctx, table_rect(), &lines, Vec::new(), &mut moved);
        let boxes: Vec<Rect> = output
            .shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                egui::Shape::Rect(shape) if shape.rect.size() == vec2(theme::CHECKBOX, theme::CHECKBOX) => Some(shape.rect),
                _ => None,
            })
            // Below the head's own box: the boxes whose centre is in the row's shown half.
            .filter(|found| {
                (found.left() - (row.left() + columns.check.left)).abs() < 1e-3
                    && found.center().y >= row.center().y
                    && found.center().y < row.bottom()
            })
            .collect();
        output.drop_without_applying_deltas();
        assert_eq!(boxes.len(), 1, "{boxes:?}");
        assert_eq!(boxes[0].center().y, row.center().y, "the box left the row's centre line");
        // A click on the hidden half of its name does nothing; on the hidden half of its box it is the head's box.
        let hidden = row.top() + ROW_HEIGHT / 4.0;
        let name = pos2(row.left() + columns.name.left + columns.name.width / 2.0, hidden);
        assert!(click_scrolled(&lines, name, scroll).iter().all(|did| *did == Did::None));
        let tick = pos2(row.left() + columns.check.left + theme::CHECKBOX / 2.0, hidden);
        assert_eq!(said_once(&click_scrolled(&lines, tick, scroll)), Did::TickedAll);
        // The shown half of the box ticks it.
        let shown = pos2(tick.x, row.center().y + theme::CHECKBOX / 4.0);
        assert_eq!(said_once(&click_scrolled(&lines, shown, scroll)), Did::Ticked("dotfiles".to_owned()));
    }

    #[test]
    fn a_long_group_name_and_note_are_cut_inside_the_row() {
        let long = GroupLine {
            key: "group::long".to_owned(),
            name: "a-group-whose-name-goes-on-and-on-".repeat(8),
            note: "a note that says a great deal more than it needs to, ".repeat(8),
            collapsed: false,
            filtered: false,
            chosen: false,
        };
        let lines = vec![Line::Group(long)];
        let ctx = context();
        let mut scroll = 0.0;
        frame(&ctx, table_rect(), &lines, Vec::new(), &mut scroll).1.drop_without_applying_deltas();
        let (_, output) = frame(&ctx, table_rect(), &lines, Vec::new(), &mut scroll);
        let texts: Vec<(String, f32)> = output
            .shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                egui::Shape::Text(text) => Some((text.galley.text().to_owned(), text.pos.x + text.galley.size().x)),
                _ => None,
            })
            .collect();
        output.drop_without_applying_deltas();
        let columns = columns::columns(table_rect().width());
        let name = texts.iter().find(|(text, _)| text.starts_with("a-group")).unwrap();
        let note = texts.iter().find(|(text, _)| text.starts_with("a note")).unwrap();
        assert!(name.0.ends_with('…') && note.0.ends_with('…'), "{name:?} {note:?}");
        assert!(name.1 <= table_rect().left() + columns.name.right() + 0.5, "the name runs past its column: {name:?}");
        assert!(note.1 <= table_rect().right() - theme::ROW_PAD_RIGHT + 0.5, "the note runs past the row: {note:?}");
    }

    #[test]
    fn the_lines_sit_under_the_head_one_after_another() {
        let lines = demo();
        let heights: Vec<f32> = lines.iter().map(height).collect();
        let body = body_rect(table_rect());
        assert_eq!(body.top(), table_rect().top() + HEAD_HEIGHT);
        let rows = placed(body, &heights, 0.0);
        assert_eq!(rows.len(), 16, "the demo's sixteen lines fit");
        assert_eq!(rows[0].1.top(), body.top());
        assert_eq!(rows[0].1.height(), GROUP_HEIGHT);
        assert_eq!(rows[1].1.height(), ROW_HEIGHT);
        for pair in rows.windows(2) {
            assert_eq!(pair[0].1.bottom(), pair[1].1.top());
        }
        // The drawing's last row ends where its table does: 40 + 4 × 36 + 12 × 44 = 712.
        assert_eq!(rows[15].1.bottom() - table_rect().top(), 712.0);
    }
    /// `lines` with the line at `chosen` highlighted and none ticked.
    fn chosen_at(lines: &[Line], chosen: usize) -> Vec<Line> {
        lines
            .iter()
            .enumerate()
            .map(|(index, line)| match line.clone() {
                Line::Group(group) => Line::Group(GroupLine { chosen: index == chosen, ..group }),
                Line::Repo(repo) => Line::Repo(RepoLine { chosen: index == chosen, ticked: false, ..repo }),
            })
            .collect()
    }

    /// One frame of the table at [`table_rect`] with these lines, `after` seconds after the last; the shapes it paints.
    fn moving_frame(moving: &mut Moving, after: f64, lines: &[Line], scroll: &mut f32) -> Vec<egui::epaint::ClippedShape> {
        let palette = theme::palette(Mode::Light);
        moving
            .frame_with(after, Vec::new(), |ui| {
                show(ui, table_rect(), lines, &sheet(), palette, Mode::Light, scroll, None);
            })
            .1
    }

    /// The selection's fills among `shapes`.
    fn bars(shapes: &[egui::epaint::ClippedShape]) -> Vec<Rect> {
        filled(shapes, theme::palette(Mode::Light).selection)
    }

    /// The part in view of the line at `index`, its lines moved up by `scroll`.
    fn shown_at(lines: &[Line], index: usize, scroll: f32) -> Rect {
        row_at(lines, index, scroll).intersect(body_rect(table_rect()))
    }

    /// The fills among `shapes` as tall as a line (not the lines under the rows) that are not on a line in view: a
    /// bar on its way.
    fn off_the_lines(shapes: &[egui::epaint::ClippedShape], lines: &[Line], scroll: f32) -> Vec<Rect> {
        let heights: Vec<f32> = lines.iter().map(height).collect();
        let body = body_rect(table_rect());
        let rows: Vec<Rect> = placed(body, &heights, scroll).into_iter().map(|(_, row)| row.intersect(body)).collect();
        shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                Shape::Path(path) => Some(Rect::from_points(&path.points)),
                _ => None,
            })
            .filter(|fill| fill.height() > 2.0 * HAIRLINE && !rows.iter().any(|row| (row.top() - fill.top()).abs() < 1e-3))
            .collect()
    }

    /// The key of a line.
    fn key_of(line: &Line) -> String {
        match line {
            Line::Group(group) => group.key.clone(),
            Line::Repo(repo) => repo.key.clone(),
        }
    }

    #[test]
    fn the_highlight_glides_two_rows_down_and_is_on_the_row_after_its_time() {
        let base = many(30);
        let (from, to) = (3, 5);
        let (before, after) = (chosen_at(&base, from), chosen_at(&base, to));
        let mut moving = moving();
        let mut scroll = 0.0;
        moving_frame(&mut moving, 0.0, &before, &mut scroll);
        assert_eq!(bars(&moving_frame(&mut moving, 0.0, &before, &mut scroll)), [shown_at(&before, from, 0.0)]);
        // Moved two rows: the bar starts where it was, is on its way halfway through the glide, and on the row after.
        assert_eq!(bars(&moving_frame(&mut moving, 0.0, &after, &mut scroll)), [shown_at(&after, from, 0.0)], "the bar left at once");
        let midway = bars(&moving_frame(&mut moving, f64::from(MOTION_GLIDE) / 2.0, &after, &mut scroll));
        assert_eq!(midway.len(), 1, "one bar: {midway:?}");
        let (old, new) = (shown_at(&after, from, 0.0), shown_at(&after, to, 0.0));
        assert!(old.top() < midway[0].top() && midway[0].top() < new.top(), "halfway: {midway:?} from {old:?} to {new:?}");
        assert!((midway[0].left() - new.left()).abs() < 1e-3 && (midway[0].right() - new.right()).abs() < 1e-3, "{midway:?}");
        assert_eq!(bars(&moving_frame(&mut moving, f64::from(MOTION_GLIDE) / 2.0, &after, &mut scroll)), [new], "not on the row after its time");
        moving_frame(&mut moving, 0.1, &after, &mut scroll);
        assert!(!moving.repaint, "a bar at rest asks for no frame");
        // The rows' presses never moved: a click lands on the row under it.
        let said = click(&after, shown_at(&after, to, 0.0).center());
        let picked = match &after[to] {
            Line::Repo(repo) => Did::Picked(repo.key.clone()),
            Line::Group(group) => Did::Folded(group.key.clone()),
        };
        assert_eq!(said_once(&said), picked);
    }

    #[test]
    fn a_highlight_moved_by_a_filter_or_a_scroll_is_on_its_row_at_once() {
        let half = f64::from(MOTION_GLIDE) / 2.0;
        let base = chosen_at(&many(30), 8);
        let mut moving = moving();
        let mut scroll = 0.0;
        moving_frame(&mut moving, 0.0, &base, &mut scroll);
        moving_frame(&mut moving, 0.0, &base, &mut scroll);
        // Filtered: four lines above it go, and the highlighted line comes up four places, there at once.
        let filtered: Vec<Line> = base.iter().enumerate().filter(|(index, _)| !(2..6).contains(index)).map(|(_, line)| line.clone()).collect();
        assert_eq!(key_of(&filtered[4]), key_of(&base[8]));
        for after in [0.0, half] {
            let shapes = moving_frame(&mut moving, after, &filtered, &mut scroll);
            assert_eq!(bars(&shapes), [shown_at(&filtered, 4, 0.0)], "filtered, {after} s on");
            assert_eq!(off_the_lines(&shapes, &filtered, 0.0), [], "filtered, {after} s on");
        }
        // Scrolled: the bar moves with its row.
        scroll = 2.0 * ROW_HEIGHT;
        for after in [0.0, half] {
            let shapes = moving_frame(&mut moving, after, &filtered, &mut scroll);
            assert_eq!(bars(&shapes), [shown_at(&filtered, 4, scroll)], "scrolled, {after} s on");
            assert_eq!(off_the_lines(&shapes, &filtered, scroll), [], "scrolled, {after} s on");
        }
        // Filtered again, the highlighted line gone and another highlighted: the bar is on that one, not on its way.
        let other: Vec<Line> = chosen_at(&filtered, 6).into_iter().enumerate().filter(|(index, _)| *index != 4).map(|(_, line)| line).collect();
        assert!(matches!(other[5], Line::Repo(_)), "the highlighted line is a repository's, with no fill of its own");
        let (new, old) = (shown_at(&other, 5, scroll), shown_at(&filtered, 4, scroll));
        // At 0 s, halfway, and at the glide's whole time: never a bar on its way.
        for after in [0.0, half, half] {
            let shapes = moving_frame(&mut moving, after, &other, &mut scroll);
            assert_eq!(off_the_lines(&shapes, &other, scroll), [], "another, {after} s on");
            // Only the new row's own fill, fading in where it is (whole at the end): no bar at the old row nor between.
            let fills: Vec<Rect> = shapes
                .iter()
                .filter_map(|clipped| match &clipped.shape {
                    Shape::Path(path) if path.fill.a() > 0 && Rect::from_points(&path.points).height() > 2.0 * HAIRLINE => {
                        Some(Rect::from_points(&path.points))
                    }
                    _ => None,
                })
                .filter(|fill| fill.top() >= old.top().min(new.top()) - 1e-3 && fill.bottom() <= old.bottom().max(new.bottom()) + 1e-3)
                .collect();
            let expected: &[Rect] = if after > 0.0 { &[new] } else { &[] };
            assert_eq!(fills, expected, "another, {after} s on");
        }
        assert_eq!(bars(&moving_frame(&mut moving, 0.1, &other, &mut scroll)), [shown_at(&other, 5, scroll)]);
    }

    #[test]
    fn a_rules_bar_grows_to_its_new_count_from_where_it_was_and_shows_its_first_count_at_once() {
        let half = f64::from(MOTION_GLIDE) / 2.0;
        let zero = columns::rule(0, 0).zero;
        let start = zero + RULE_ZERO_WIDTH;
        let ahead = |count: u32| columns::rule(0, count).ahead;
        let behind = |count: u32| columns::rule(count, 0).behind;
        let width = |bar: Option<(f32, f32)>| bar.unwrap().1;
        let mut moving = moving();
        let id = Id::unique("test-ahead");
        let mut grow = |after: f64, bar: Option<(f32, f32)>| moving.frame(after, |ui| grown(ui.ctx(), id, bar, (start, false), None));
        // First sight: at its count at once.
        assert_eq!(grow(0.0, ahead(3)), ahead(3));
        // From 3 commits ahead to 9: where it was, on its way halfway with its left end kept, then 9 exactly.
        assert_eq!(grow(0.0, ahead(9)), ahead(3));
        let midway = grow(half, ahead(9)).unwrap();
        assert!((midway.0 - ahead(3).unwrap().0).abs() < 1e-3, "{midway:?}");
        assert!(width(ahead(3)) < midway.1 && midway.1 < width(ahead(9)), "{midway:?}");
        assert_eq!(grow(half, ahead(9)), ahead(9));
        // To none: it shrinks to nothing.
        grow(0.0, None);
        let shrinking = grow(half, None).unwrap();
        assert!(0.0 < shrinking.1 && shrinking.1 < width(ahead(9)), "{shrinking:?}");
        assert_eq!(grow(half, None), None);
        // The behind bar keeps its right end on the zero line as it grows to the left.
        let id = Id::unique("test-behind");
        let mut grow = |after: f64, bar: Option<(f32, f32)>| moving.frame(after, |ui| grown(ui.ctx(), id, bar, (zero, true), None));
        grow(0.0, behind(2));
        grow(0.0, behind(12));
        let (left, grown_by) = grow(half, behind(12)).unwrap();
        assert!((left + grown_by - zero).abs() < 1e-3, "{left} {grown_by}");
        assert!(width(behind(2)) < grown_by && grown_by < width(behind(12)), "{grown_by}");
        assert_eq!(grow(half, behind(12)), behind(12));
        grow(0.1, behind(12));
        assert!(!moving.repaint, "a bar at rest asks for no frame");
        // With motion off a new count is there at once.
        motion::set_on(&moving.ctx, false);
        assert_eq!(moving.frame(0.01, |ui| grown(ui.ctx(), id, behind(4), (zero, true), None)), behind(4));
    }

    /// `lines` with nothing highlighted and the line at `index` a repository standing to its remote as `origin`.
    fn with_origin(lines: &[Line], index: usize, origin: Origin) -> Vec<Line> {
        let mut lines = chosen_at(lines, usize::MAX);
        let Line::Repo(repo) = &mut lines[index] else { panic!("line {index} is no repository") };
        repo.origin = origin;
        lines
    }

    /// The behind bars painted among `shapes` inside `row`, as the rule paints them (in the warning colour).
    fn behind_bars(shapes: &[egui::epaint::ClippedShape], row: Rect) -> Vec<Rect> {
        filled(shapes, theme::palette(Mode::Light).warning).into_iter().filter(|bar| row.contains_rect(*bar)).collect()
    }

    #[test]
    fn a_rows_bars_grow_after_a_run_from_the_count_they_had_before_it() {
        let half = f64::from(MOTION_GLIDE) / 2.0;
        let base = many(30);
        let index = (2..base.len() - 1).find(|&at| matches!((&base[at], &base[at + 1]), (Line::Repo(_), Line::Repo(_)))).unwrap();
        let measured = |behind: u32| Origin::Measured { behind, ahead: 0, text: format!("{behind} behind"), tone: Tone::Warning };
        let (before, busy, after) = (
            with_origin(&base, index, measured(7)),
            with_origin(&base, index, Origin::Busy { share: 0.5, text: "Receiving, 50%".to_owned() }),
            with_origin(&base, index, measured(0)),
        );
        let row = shown_at(&before, index, 0.0);
        let seven = columns::rule(7, 0).behind.unwrap().1;
        let mut moving = moving();
        let mut scroll = 0.0;
        moving_frame(&mut moving, 0.0, &before, &mut scroll);
        let first = behind_bars(&moving_frame(&mut moving, 0.0, &before, &mut scroll), row);
        assert_eq!(first.len(), 1, "seven behind, at once on first sight: {first:?}");
        assert!((first[0].width() - seven).abs() < 1e-3, "{first:?}");
        // The run: the row shows its progress for many frames, longer than any movement is kept unasked.
        for _ in 0..20 {
            assert_eq!(behind_bars(&moving_frame(&mut moving, 0.05, &busy, &mut scroll), row), [], "a busy row shows no rule");
        }
        // Measured again at 0 behind: the bar shrinks from seven, is on its way halfway, and gone after its time.
        let back = behind_bars(&moving_frame(&mut moving, 0.0, &after, &mut scroll), row);
        assert!(back.len() == 1 && (back[0].width() - seven).abs() < 1e-3, "it starts from the seven it had: {back:?}");
        let midway = behind_bars(&moving_frame(&mut moving, half, &after, &mut scroll), row);
        assert!(midway.len() == 1 && 0.0 < midway[0].width() && midway[0].width() < seven, "halfway: {midway:?}");
        assert!((midway[0].right() - back[0].right()).abs() < 1e-3, "its right end stays on the zero line: {midway:?}");
        assert_eq!(behind_bars(&moving_frame(&mut moving, half, &after, &mut scroll), row), [], "not gone after its time");
        moving_frame(&mut moving, 0.1, &after, &mut scroll);
        assert!(!moving.repaint, "a bar at rest asks for no frame");
        // A row seen for the first time shows its count at once, also after another row's run.
        let mut fresh = with_origin(&many(30), index + 1, measured(7));
        if let Line::Repo(repo) = &mut fresh[index + 1] {
            repo.key = "a-repository-not-seen-before".to_owned();
        }
        let other = shown_at(&fresh, index + 1, 0.0);
        let bars = behind_bars(&moving_frame(&mut moving, 0.01, &fresh, &mut scroll), other);
        assert!(bars.len() == 1 && (bars[0].width() - seven).abs() < 1e-3, "{bars:?}");
    }

    #[test]
    fn a_row_scrolling_into_view_shows_its_bars_at_once() {
        let measured = |behind: u32| Origin::Measured { behind, ahead: 0, text: format!("{behind} behind"), tone: Tone::Warning };
        let width = |behind: u32| columns::rule(behind, 0).behind.unwrap().1;
        let base = many(30);
        let body = body_rect(table_rect());
        let index = (0..base.len()).rev().find(|&at| matches!(base[at], Line::Repo(_))).unwrap();
        let heights: Vec<f32> = base.iter().map(height).collect();
        assert!(placed(body, &heights, 0.0).iter().all(|(at, _)| *at != index), "the last row is in view from the start");
        let (seven, three) = (with_origin(&base, index, measured(7)), with_origin(&base, index, measured(3)));
        let mut moving = moving();
        let mut scroll = 0.0;
        for _ in 0..3 {
            moving_frame(&mut moving, 0.1, &seven, &mut scroll);
        }
        // Scrolled to the end: the row comes into view with its seven at once.
        scroll = f32::MAX;
        let shapes = moving_frame(&mut moving, 0.01, &seven, &mut scroll);
        let row = shown_at(&seven, index, scroll);
        let bars = behind_bars(&shapes, row);
        assert!(bars.len() == 1 && (bars[0].width() - width(7)).abs() < 1e-3, "not its seven at once: {bars:?}");
        // Out of view again while its count goes to three; back in view: three at once, not shrinking from seven.
        scroll = 0.0;
        for _ in 0..5 {
            moving_frame(&mut moving, 0.1, &three, &mut scroll);
        }
        scroll = f32::MAX;
        let bars = behind_bars(&moving_frame(&mut moving, 0.01, &three, &mut scroll), row);
        assert!(bars.len() == 1 && (bars[0].width() - width(3)).abs() < 1e-3, "not its three at once: {bars:?}");
    }

    #[test]
    fn a_highlight_on_its_way_moves_with_the_rows_as_they_scroll() {
        let half = f64::from(MOTION_GLIDE) / 2.0;
        let base = many(30);
        let (from, to) = (3, 5);
        let (before, after) = (chosen_at(&base, from), chosen_at(&base, to));
        let mut moving = moving();
        let mut scroll = 0.0;
        moving_frame(&mut moving, 0.0, &before, &mut scroll);
        moving_frame(&mut moving, 0.0, &before, &mut scroll);
        // On its way down, the wheel moves the rows a row up: the bar goes on between the two rows where they are now.
        moving_frame(&mut moving, 0.0, &after, &mut scroll);
        let early = bars(&moving_frame(&mut moving, half / 2.0, &after, &mut scroll));
        scroll = ROW_HEIGHT;
        let scrolled = bars(&moving_frame(&mut moving, 0.0, &after, &mut scroll));
        let (old, new) = (shown_at(&after, from, scroll), shown_at(&after, to, scroll));
        assert_eq!(scrolled.len(), 1, "{scrolled:?}");
        assert!(old.top() < scrolled[0].top() && scrolled[0].top() < new.top(), "still on its way: {scrolled:?} from {old:?} to {new:?}");
        assert!((scrolled[0].top() - (early[0].top() - ROW_HEIGHT)).abs() < 1e-3, "moved with the rows: {scrolled:?} after {early:?}");
        assert_eq!(bars(&moving_frame(&mut moving, f64::from(MOTION_GLIDE), &after, &mut scroll)), [new]);
        // Moved and scrolled in the same frame (a key that follows the highlight into view): it glides too.
        let further = chosen_at(&base, to + 1);
        scroll = 2.0 * ROW_HEIGHT;
        let start = bars(&moving_frame(&mut moving, 0.0, &further, &mut scroll));
        assert_eq!(start, [shown_at(&further, to, scroll)], "it starts from the row it was on, where it is now");
        let midway = bars(&moving_frame(&mut moving, half, &further, &mut scroll));
        let (old, new) = (shown_at(&further, to, scroll), shown_at(&further, to + 1, scroll));
        assert!(midway.len() == 1 && old.top() < midway[0].top() && midway[0].top() < new.top(), "{midway:?}");
    }

    /// A table of a group "big" of 30 repositories (`big-0` to `big-29`), folded when `folded`, and a group "after" of
    /// three (`after-0` to `after-2`), the line `chosen` highlighted.
    fn big_and_after(folded: bool, chosen: &str) -> Vec<Line> {
        let all = demo();
        let group = all.iter().find_map(|line| if let Line::Group(group) = line { Some(group.clone()) } else { None }).unwrap();
        let repo = all.iter().find_map(|line| if let Line::Repo(repo) = line { Some(repo.clone()) } else { None }).unwrap();
        let header = |name: &str, collapsed: bool| {
            let key = format!("group::{name}");
            Line::Group(GroupLine { chosen: key == chosen, key, name: name.to_owned(), collapsed, filtered: false, ..group.clone() })
        };
        let row = |name: String| Line::Repo(RepoLine { chosen: name == chosen, ticked: false, key: name.clone(), name, ..repo.clone() });
        let mut lines = vec![header("big", folded)];
        if !folded {
            lines.extend((0..30).map(|index| row(format!("big-{index}"))));
        }
        lines.push(header("after", false));
        lines.extend((0..3).map(|index| row(format!("after-{index}"))));
        lines
    }

    /// Where the words `words` were painted among `shapes`.
    fn painted_at(shapes: &[egui::epaint::ClippedShape], words: &str) -> Option<Pos2> {
        shapes.iter().find_map(|clipped| match &clipped.shape {
            Shape::Text(text) if text.galley.text() == words => Some(text.pos),
            _ => None,
        })
    }

    /// A frame of the table with motion on, `after` seconds on: its shapes.
    fn moving_table(moving: &mut Moving, after: f64, lines: &[Line], scroll: &mut f32) -> Vec<egui::epaint::ClippedShape> {
        moving.frame_with(after, Vec::new(), |ui| show(ui, table_rect(), lines, &sheet(), theme::palette(Mode::Light), Mode::Light, scroll, None)).1
    }

    #[test]
    fn rows_that_glide_after_a_fold_of_thirty_start_at_most_the_glides_reach_from_their_places() {
        let words = ["after", "after-0", "after-1", "after-2"];
        let (mut moving, mut scroll) = (moving(), 0.0);
        let unfolded = big_and_after(false, "group::big");
        let folded = big_and_after(true, "group::big");
        for _ in 0..3 {
            moving_table(&mut moving, 0.1, &unfolded, &mut scroll);
        }
        let mut frames = Vec::new();
        for after in [0.01, 0.02, 0.05, 0.05, 0.05, 0.05, 0.05, 0.1] {
            frames.push(moving_table(&mut moving, after, &folded, &mut scroll));
        }
        let rest = frames.last().unwrap();
        let mut furthest = 0.0f32;
        for (frame, shapes) in frames.iter().enumerate() {
            for words in words {
                let (now, place) = (painted_at(shapes, words).unwrap(), painted_at(rest, words).unwrap());
                let away = (now - place).length();
                assert!(away <= theme::GLIDE_REACH + 1e-3, "frame {frame}: {words} is painted {away} from its place");
                furthest = furthest.max(away);
            }
        }
        assert!((furthest - theme::GLIDE_REACH).abs() < 1e-3, "the rows below did not glide from the reach: {furthest}");
    }

    #[test]
    fn while_rows_glide_after_a_fold_the_highlights_bar_is_its_rows_own_fill() {
        let selection = theme::palette(Mode::Light).selection;
        let (mut moving, mut scroll) = (moving(), 0.0);
        for _ in 0..3 {
            moving_table(&mut moving, 0.1, &big_and_after(false, "after-0"), &mut scroll);
        }
        // The fold; then, while the rows below glide, the highlight moves down a row (a key, a click).
        moving_table(&mut moving, 0.01, &big_and_after(true, "after-0"), &mut scroll);
        let mut checked = 0;
        for after in [0.03, 0.03, 0.03, 0.03, 0.03, 0.03, 0.03, 0.03, 0.3] {
            let shapes = moving_table(&mut moving, after, &big_and_after(true, "after-1"), &mut scroll);
            // The highlight leaves after-0 and comes to after-1: a full selection fill is one of theirs, where it is painted.
            let rows = ["after-0", "after-1"].map(|words| painted_at(&shapes, words).unwrap());
            for bar in filled(&shapes, selection) {
                let near = rows.iter().any(|row| (bar.center().y - (row.y + 8.0)).abs() < ROW_HEIGHT / 2.0);
                assert!(near, "the bar at {bar:?} is apart from the rows at {rows:?}");
                checked += 1;
            }
        }
        assert!(checked > 0, "no bar was seen");
    }

    /// What one settled frame of the table at `rect` over `lines`, scrolled to `scroll`, paints: each shape as text.
    fn painted<L: Lines + ?Sized>(lines: &L, scroll: f32) -> (Vec<String>, f32) {
        let ctx = context();
        let mut kept = scroll;
        let mut shapes = Vec::new();
        for _ in 0..2 {
            let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(WINDOW[0], WINDOW[1]))), ..Default::default() };
            let output = ctx.run_ui(input, |ui| {
                show(ui, table_rect(), lines, &sheet(), theme::palette(Mode::Light), Mode::Light, &mut kept, None);
            });
            shapes = output.shapes.iter().map(|clipped| format!("{:?} {:?}", clipped.clip_rect, clipped.shape)).collect();
            output.drop_without_applying_deltas();
        }
        (shapes, kept)
    }

    #[test]
    fn a_table_drawn_from_the_outline_paints_what_it_paints_from_the_whole_lines_at_any_scroll() {
        let mut repos = crate::demo::many(2_000);
        repos.marked.push("web-30".to_owned());
        repos.pick("api-15");
        let check = |repos: &devassist_core::repos::state::Repos, what: &str| {
            let (whole, outlined) = (repos_view::lines(repos), repos_view::outlined(repos));
            let content: f32 = whole.iter().map(height).sum();
            for scroll in [0.0, 333.0, content / 2.0, content] {
                assert_eq!(painted(&outlined, scroll), painted(&whole, scroll), "{what}, scrolled {scroll}");
            }
        };
        check(&repos, "as it opens");
        repos.toggle_group("Work");
        repos.toggle_sort();
        check(&repos, "folded, attention first");
        crate::demo::show(&mut repos, "progress").unwrap();
        check(&repos, "a run under way");
    }
}
