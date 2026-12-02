//! The forks of one repository, a screen of the Repositories page: it takes the table's place while the core has
//! an overview of forks open (`Repos::forks`). In the top row "Read again" and "Open the folder" and the main button
//! "Fetch the forks"; in the toolbar the filter, the segments "All" and "With changes" and the sort; a head row and
//! a row a fork, in the core's order, each cell in the core's words, with its buttons that open its folder and its
//! page on GitHub; the highlighted fork (`ForksView::chosen`) on the selection's fill. The status bar says what the
//! core said since the person last did something here (`Repos::fork_notice`), else the forks' sentence, their folder
//! and when they were fetched. Back to the repositories is the shell's round button, Esc or Backspace.
//!
//! [`plan`] decides every cell and control, from the core's overview; [`show`] draws them and says what the keys and
//! presses asked ([`Command`]), which [`apply_all`] does through the core's methods. The window keeps its own scroll
//! and its own filter field; the core's `scroll` and `filtering` are the terminal app's.
//!
//! A right click on a fork's row (on its cells or its buttons) opens that fork's small menu with its corner at the
//! pointer: the core's `Repos::open_fork_menu`, drawn by the dialogs' bridge (`crate::menu::fork_show`). While it is
//! open, a right click on another fork's row moves it there; anywhere else it only closes it. The head, the empty
//! room under the rows, the panel that says why there is no fork, the top row and the toolbar open none, and a right
//! click presses nothing. No key opens it.
//!
//! Where the window differs from the terminal app: `q` and Left do not go back (Esc and Backspace do), `/` keeps the
//! filter's text, and Esc in the filter clears its text first, then leaves it.

use devassist_core::repos::forks::{DayForm, ForkMenuLine, ForkState, day, fork_ahead};
use devassist_core::repos::gitops::ForkInfo;
use devassist_core::repos::state::{ForkSort, ForksView, Mode as CoreMode, Repos};
use egui::{
    Align2, Color32, Context, Event, FontFamily, Id, Key, Modifiers, Painter, PointerButton, Pos2, Rect, Response, Role, Sense, Ui, Vec2, WidgetInfo,
    pos2,
};

use crate::assets::{self, Icon};
use crate::baker::Sheet;
use crate::columns::{self, ForkColumns, Span};
use crate::menu::{self, Anchor};
use crate::repos_screen::{self, Fit, Top};
use crate::repos_view::Status;
use crate::shell::{self, Layout, Wants};
use crate::table::{self, Fill, Highlight};
use crate::theme::{
    self, BAR_GAP, CELL_ICON_GAP, FIELD_MIN_WIDTH, FIELD_WIDTH, FORKS_EMPTY_GAP, HOVER_OPACITY, ICON, ICON_SMALL, Mode, PAGE_ROWS, PANEL_TEXT_INSET,
    Palette, RADIUS_PANEL, ROW_BUTTON, ROW_BUTTON_RADIUS, ROW_HEIGHT, RULE_LABEL_GAP, TEXT, TITLE_LEAST, TOOLBAR_GAP,
};
use crate::widgets::{self, Item, Segment, draw_icon, font};
use crate::{frost, overlay};

/// The head over the forks' names.
const FORK: &str = "Fork";
/// The head over their branches.
const BRANCHES: &str = "Branches";
/// The head over their pull requests.
const PULL_REQUESTS: &str = "Pull requests";
/// The head over the date of their newest commit.
const NEWEST_COMMIT: &str = "Newest commit";
/// The head over their state.
const STATE: &str = "State";
/// The ahead column's head when the core cannot tell what it compares with.
const AHEAD_OF_THE_ORIGINAL: &str = "Ahead of the original";
/// A fork with no pull requests.
const NO_PULLS: &str = "None";
/// A fork with nothing ahead of the original.
const NOTHING_AHEAD: &str = "Nothing";
/// A fork with a folder whose ahead could not be counted (Git older than 2.41, or the original's `HEAD` unreadable):
/// not known. The core has no word for it, and the terminal leaves the place blank.
const AHEAD_NOT_KNOWN: &str = "\u{2014}";
/// The top row's action: read the forks' folder again.
const READ_AGAIN: &str = "Read again";
/// The top row's action and a row's button: open the folder of the fork (the highlighted one, or the row's), in the
/// core's words of the fork menu's line that does the same.
const OPEN_THE_FOLDER: &str = ForkMenuLine::OpenFolder.words();
/// A row's button: open the fork's page on GitHub, in the core's words of the fork menu's line that does the same.
const OPEN_ON_GITHUB: &str = ForkMenuLine::OpenOnGithub.words();
/// The top row's main button: fetch the forks of the repository.
const FETCH_THE_FORKS: &str = "Fetch the forks";
/// What the filter field says while it is empty.
const FILTER_HINT: &str = "Filter by owner or name";
/// The segment that shows every fork.
const ALL: &str = "All";
/// The segment that shows the forks with commits of their own.
const WITH_CHANGES: &str = "With changes";
/// The filter field's glass pane.
const FILTER_PANE: &str = "forks-filter";
/// The segments' glass pane.
const SEGMENTS_PANE: &str = "forks-segments";
/// The sort capsule's glass pane.
const SORT_PANE: &str = "forks-sort";
/// The glass pane of the top row's actions.
const ACTIONS_PANE: &str = "forks-actions";
/// The places of the top row's actions among its capsule's items ([`top_items`]): Read again.
const TOP_READ: usize = 0;
/// Open the folder.
const TOP_OPEN: usize = 1;

/// The ahead column's head: what the forks are compared with, as the core names it (`AsP3X/main`).
fn ahead_of(base: &str) -> String {
    format!("Ahead of {base}")
}

/// How far a fork is ahead.
fn ahead(commits: u32) -> String {
    format!("{commits} ahead")
}

/// The screen's title: the forks of the original's repository, by its name (`owner/name` without its owner); by
/// the repository's own name when the original names none.
fn forks_of(view: &ForksView) -> String {
    let name = view.original.rsplit_once('/').map_or(view.original.as_str(), |(_, name)| name);
    let name = if name.trim().is_empty() { view.repo.as_str() } else { name };
    format!("Forks of {name}")
}

/// Whether the Repositories page shows the forks of a repository instead of its table: while the core has them open.
#[must_use]
pub fn shown(repos: &Repos) -> bool {
    repos.forks.is_some()
}

/// What the status bar says while the forks show; `None` while they do not. Its words: what the core said since the
/// person last did something to the forks (`Repos::fork_notice`), in the danger colour when it is an error; else an
/// error of the last read (until a read goes well: the core takes the rows away with it, and the panel says it too);
/// else the core's sentence about the forks.
/// They are kept whole; the folder of the forks (cut from its left) and, when the core knows it, the day they were
/// fetched give way first in a narrow window.
#[must_use]
pub fn status(repos: &Repos) -> Option<Status> {
    let view = repos.forks.as_ref()?;
    let dest = view.dest.display().to_string();
    // No folder known, no note with an icon and no words.
    let mut notes: Vec<(Icon, String)> = (!dest.is_empty()).then_some((Icon::Folder, dest)).into_iter().collect();
    let path = (!notes.is_empty()).then_some(0);
    if let Some(fetched) = view.fetched() {
        notes.push((Icon::Clock, format!("Fetched {}", day(fetched, DayForm::Words))));
    }
    let (text, error) = match (repos.fork_notice(), &view.error) {
        (Some((said, error)), _) => (said.to_owned(), error),
        (None, Some(error)) => (widgets::capitalised(error.trim()), true),
        (None, _) => (view.summary(), false),
    };
    Some(Status { text, error, notes, keep_text: true, path })
}

/// How a cell's words are drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Tone {
    /// In the text colour.
    Plain,
    /// In the text colour, medium.
    Medium,
    /// In the quiet colour: nothing to look at.
    Quiet,
    /// In the warning colour, medium.
    Warning,
}

/// A cell's words and how they are drawn.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Cell {
    /// The words.
    pub(crate) text: String,
    /// How.
    pub(crate) tone: Tone,
}

impl Cell {
    fn new(text: impl Into<String>, tone: Tone) -> Cell {
        Cell { text: text.into(), tone }
    }
}

/// A fork's row, as the core says it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Row {
    /// The fork's owner: how the core names it.
    pub(crate) owner: String,
    /// `owner/name`.
    pub(crate) fork: Cell,
    /// How many branches it has.
    pub(crate) branches: Cell,
    /// How many pull requests it has, or "None".
    pub(crate) pulls: Cell,
    /// The commits it is ahead, for the rule: 0 for nothing to show.
    pub(crate) ahead: u32,
    /// "{n} ahead", "Nothing", or a dash where it could not be counted.
    pub(crate) ahead_words: Cell,
    /// The day of its newest commit; empty when nothing was fetched from it.
    pub(crate) newest: Cell,
    /// Its state in the core's words, with a capital.
    pub(crate) state: Cell,
    /// The icon before the state, when it has one.
    pub(crate) state_icon: Option<Icon>,
    /// It is the highlighted fork.
    pub(crate) chosen: bool,
    /// It has a folder of its own: its row has the button that opens it.
    pub(crate) folder: bool,
    /// It is on GitHub: its row has the button that opens its page there.
    pub(crate) github: bool,
}

/// Which column's head carries the sort's arrow.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Sorted {
    /// By name.
    Fork,
    /// Most changes first.
    Ahead,
    /// Newest commit first.
    Newest,
}

/// Why the panel shows no fork, in the core's words (trimmed), whether that is an error, and, for an error whose
/// words the core's sentence does not hold, those words as a second, quiet line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Empty {
    /// The core's sentence.
    pub(crate) text: String,
    /// It says the forks could not be read.
    pub(crate) error: bool,
    /// What went wrong, with a capital.
    pub(crate) detail: Option<String>,
}

/// The toolbar's controls: the filter field, the segments and the sort capsule at the right end.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Toolbar {
    /// The filter field.
    pub(crate) field: Rect,
    /// The segments "All" and "With changes".
    pub(crate) segments: Rect,
    /// The sort capsule.
    pub(crate) sort: Rect,
    /// The sort's words, with a capital.
    pub(crate) sort_words: String,
    /// The sort shows its icon alone, its words then its name and hover text.
    pub(crate) sort_compact: bool,
    /// How many forks there are, after "All".
    all: String,
    /// How many have commits of their own, after "With changes".
    changed: String,
}

/// Everything the screen draws, decided before it is drawn (and its glass baked).
#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    /// The repository whose forks these are, by row name.
    repo: String,
    /// The panel.
    panel: Rect,
    /// Where the columns are.
    pub(crate) columns: ForkColumns,
    /// The ahead column's head.
    pub(crate) ahead_head: String,
    /// The column sorted by.
    pub(crate) sorted: Sorted,
    /// The rows, in the core's order.
    pub(crate) rows: Vec<Row>,
    /// Why the panel shows no fork: then no head row is drawn.
    pub(crate) empty: Option<Empty>,
    /// The top row's actions and its main button, when there is room for them.
    pub(crate) top: Option<Top>,
    /// The screen's title as the top row shows it: whole, or cut with an ellipsis to leave the controls their room.
    title: String,
    /// The whole title, shown on hover where it is cut.
    title_whole: String,
    /// How wide the title is drawn.
    title_width: f32,
    /// The toolbar.
    pub(crate) toolbar: Toolbar,
    /// The filter's text, as the core keeps it.
    filter: String,
    /// Only the forks with commits of their own are shown.
    changed_only: bool,
}

impl Plan {
    /// The screen's title as the top row shows it: cut with an ellipsis where it would leave the controls no room.
    #[must_use]
    pub fn title(&self) -> &str {
        &self.title
    }

    /// Adds the glass of the screen's controls to the panes baked this frame. The main button is a fill, not glass.
    pub fn add_wants(&self, wants: &mut Wants) {
        widgets::add_glass(wants, FILTER_PANE, self.toolbar.field);
        widgets::add_glass(wants, SEGMENTS_PANE, self.toolbar.segments);
        widgets::add_glass(wants, SORT_PANE, self.toolbar.sort);
        if let Some(top) = &self.top {
            widgets::add_glass(wants, ACTIONS_PANE, top.actions);
        }
    }
}

/// The row of `fork`, `chosen` when it is the highlighted one.
fn row(fork: &ForkInfo, chosen: bool) -> Row {
    let state = ForkState::of(fork);
    let quiet = matches!(state, ForkState::Unchanged | ForkState::NotFetched);
    let pulls = if fork.pulls == 0 { Cell::new(NO_PULLS, Tone::Quiet) } else { Cell::new(fork.pulls.to_string(), Tone::Plain) };
    let commits = fork_ahead(fork).unwrap_or(0);
    let ahead_words = match (commits, fork.folder && fork.ahead.is_none()) {
        (0, true) => Cell::new(AHEAD_NOT_KNOWN, Tone::Quiet),
        (0, false) => Cell::new(NOTHING_AHEAD, Tone::Quiet),
        (commits, _) => Cell::new(ahead(commits), Tone::Medium),
    };
    let words = widgets::capitalised(state.words());
    let (state, state_icon) = match state {
        ForkState::Changes => (Cell::new(words, Tone::Medium), Some(Icon::Folder)),
        ForkState::Gone => (Cell::new(words, Tone::Warning), Some(Icon::CloudOff)),
        ForkState::Unchanged | ForkState::NotFetched => (Cell::new(words, Tone::Quiet), None),
    };
    // A date before 1970 is a clock gone wrong, not a day: no date, as for a fork nothing was fetched from.
    let newest = if fork.date > 0 { day(fork.date, DayForm::Words) } else { String::new() };
    Row {
        owner: fork.owner.clone(),
        fork: Cell::new(format!("{}/{}", fork.owner, fork.name), Tone::Medium),
        branches: Cell::new(fork.branches.to_string(), Tone::Plain),
        pulls,
        ahead: commits,
        ahead_words,
        newest: Cell::new(newest, if quiet { Tone::Quiet } else { Tone::Plain }),
        state,
        state_icon,
        chosen,
        folder: fork.folder,
        github: !fork.gone,
    }
}

/// The top row's capsule: "Read again" and "Open the folder", with their icons only unless it is [`Fit::Full`].
/// Their places are `TOP_READ` and `TOP_OPEN`.
fn top_items(fit: Fit) -> [Item<'static>; 2] {
    let compact = fit != Fit::Full;
    [
        Item::Action { icon: Icon::RotateCw, words: READ_AGAIN, on: false, danger: false, compact },
        Item::Action { icon: Icon::FolderOpen, words: OPEN_THE_FOLDER, on: false, danger: false, compact },
    ]
}

/// The sort capsule's one item: the sort, whose words say which it is; its icon alone when `compact`.
fn sort_items(words: &str, compact: bool) -> [Item<'_>; 1] {
    [Item::Action { icon: Icon::ArrowUpDown, words, on: false, danger: false, compact }]
}

/// The segments: "All" with how many forks there are, "With changes" with how many have commits of their own; the
/// chosen one is the second when `changed_only`.
fn segment_items<'a>(all: &'a str, changed: &'a str, changed_only: bool) -> [Segment<'a>; 2] {
    [Segment { words: ALL, count: all, chosen: !changed_only }, Segment { words: WITH_CHANGES, count: changed, chosen: changed_only }]
}

/// The places of the filter field, the segments (`segments` wide) and the sort capsule (`full` wide with its words,
/// `compact` with its icon alone) in the toolbar row at `toolbar`: the field and the segments from the left, the sort
/// at the right end. The sort keeps its words as long as it can: beside a field of [`FIELD_WIDTH`], else beside a
/// field narrowed for it down to [`FIELD_MIN_WIDTH`]; then it shows its icon alone, beside a field as wide as is left
/// (down to none, in windows narrower than the app allows). Gives the three and whether the sort is compact; nothing
/// leaves the row or lies over another.
pub(crate) fn toolbar_places(toolbar: Rect, segments: f32, [full, compact]: [f32; 2]) -> (Rect, Rect, Rect, bool) {
    let (top, bottom) = (toolbar.top(), toolbar.bottom());
    // What is left for the sort beside a field `field` wide.
    let room = |field: f32| toolbar.width() - field - TOOLBAR_GAP - segments - TOOLBAR_GAP;
    let narrowed = |sort: f32| FIELD_WIDTH - (sort - room(FIELD_WIDTH));
    let (field_width, sort_width, is_compact) = if full <= room(FIELD_WIDTH) {
        (FIELD_WIDTH, full, false)
    } else if full <= room(FIELD_MIN_WIDTH) {
        (narrowed(full), full, false)
    } else if compact <= room(FIELD_WIDTH) {
        (FIELD_WIDTH, compact, true)
    } else {
        (narrowed(compact).max(0.0), compact, true)
    };
    let field = Rect::from_min_max(pos2(toolbar.left(), top), pos2((toolbar.left() + field_width).min(toolbar.right()), bottom));
    let segments_left = (field.right() + TOOLBAR_GAP).min(toolbar.right());
    let segments = Rect::from_min_max(pos2(segments_left, top), pos2((segments_left + segments).min(toolbar.right()), bottom));
    let sort_left = (toolbar.right() - sort_width).max(segments.right() + TOOLBAR_GAP).min(toolbar.right());
    let sort = Rect::from_min_max(pos2(sort_left, top), pos2(toolbar.right(), bottom));
    (field, segments, sort, is_compact)
}

/// The title `whole` as the top row of `layout` shows it, how wide it is drawn, and where the top row's controls stand
/// beside it (the capsule `actions` wide with its words and without, the main button `main` wide), measured with
/// `painter`'s faces. The title gives way first: for each way the controls fit, in their order
/// ([`repos_screen::top_fits`]), it is cut with an ellipsis as far as that way needs, but never narrower than
/// [`TITLE_LEAST`] (a title narrower than that is never cut); the first way that leaves it that much is taken. When
/// none does, the title stays whole and the controls are not drawn.
fn title_and_top(painter: &Painter, layout: &Layout, whole: &str, actions: [f32; 2], main: [f32; 2]) -> (String, f32, Option<Top>) {
    let face = shell::title_font();
    let full = widgets::width(painter, whole, &face);
    let least = TITLE_LEAST.min(full);
    for (_, actions_width, main_width) in repos_screen::top_fits(actions, main) {
        // The widest the title may be beside the controls fitted this way.
        // (The shell draws no title past its own room.)
        let room = (layout.actions.right() - layout.title.left() - BAR_GAP - (actions_width + BAR_GAP + main_width)).min(layout.title.width());
        if room.min(full) < least {
            continue;
        }
        let title = if full <= room { whole.to_owned() } else { widgets::ellipsis_in(painter, whole, &face, room) };
        let width = widgets::width(painter, &title, &face);
        if let Some(top) = repos_screen::top_place(shell::action_room(layout, width), actions, main) {
            return (title, width, Some(top));
        }
    }
    (whole.to_owned(), full, None)
}

/// What the screen draws for the overview `view` in `layout`, measured with `painter`'s faces: the top row's
/// controls (through the Repositories screen's fitting, [`repos_screen::top_place`]), the toolbar's, and the panel's.
#[must_use]
pub fn plan(view: &ForksView, layout: &Layout, painter: &Painter) -> Plan {
    let panel = layout.panel;
    // The core's rows once: the highlighted one is found among them.
    let shown = view.rows();
    let chosen = view.chosen_in(&shown).map(|fork| fork.owner.clone());
    let rows = shown.into_iter().map(|fork| row(fork, chosen.as_ref() == Some(&fork.owner))).collect();
    let sorted = match view.sort {
        ForkSort::Changed => Sorted::Ahead,
        ForkSort::Newest => Sorted::Newest,
        ForkSort::Name => Sorted::Fork,
    };
    let empty = view.empty_message().map(|message| {
        let error = view.error.is_some() && !view.loading;
        // The core's sentence names no detail of the error; its own words go under it, unless the sentence has them.
        let detail = view
            .error
            .as_deref()
            .map(str::trim)
            .filter(|detail| error && !detail.is_empty() && !message.to_lowercase().contains(&detail.to_lowercase()))
            .map(widgets::capitalised);
        Empty { text: message.trim().to_owned(), error, detail }
    });
    let counts = view.counts();
    let (all, changed) = (counts.all.to_string(), counts.changed.to_string());
    let sort_words = widgets::capitalised(view.sort.label());
    let segments_width = widgets::segments_width(painter, &segment_items(&all, &changed, view.changed_only));
    let sort_widths = [false, true].map(|compact| widgets::capsule_width(painter, &sort_items(&sort_words, compact)));
    let (field, segments, sort, sort_compact) = toolbar_places(layout.toolbar, segments_width, sort_widths);
    let title_whole = forks_of(view);
    let actions = [Fit::Full, Fit::Compact].map(|fit| widgets::capsule_width(painter, &top_items(fit)));
    let main = [false, true].map(|compact| widgets::main_action_width(painter, FETCH_THE_FORKS, compact, layout.actions.height()));
    let (title, title_width, top) = title_and_top(painter, layout, &title_whole, actions, main);
    Plan {
        repo: view.repo.clone(),
        panel,
        columns: columns::fork_columns(panel.width()),
        ahead_head: view.base().map_or_else(|| AHEAD_OF_THE_ORIGINAL.to_owned(), ahead_of),
        sorted,
        rows,
        empty,
        top,
        title,
        title_whole,
        title_width,
        toolbar: Toolbar { field, segments, sort, sort_words, sort_compact, all, changed },
        filter: view.filter.clone(),
        changed_only: view.changed_only,
    }
}

/// What a key or a press on the screen asks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    /// Highlight the fork of this owner (a click on its row).
    Pick(String),
    /// Move the highlight this many rows.
    Move(isize),
    /// Open the highlighted fork's folder.
    Open,
    /// Highlight the fork of this owner and open its folder (its row's button, a double click on its row).
    OpenRow(String),
    /// Open the highlighted fork's page on GitHub.
    Github,
    /// Highlight the fork of this owner and open its page on GitHub (its row's button).
    GithubRow(String),
    /// Highlight the fork of this owner and open its menu (a right click on its row).
    Menu(String),
    /// Fetch the forks.
    Fetch,
    /// Read the forks' folder again.
    Read,
    /// Show the run's progress dialog again.
    ShowRun,
    /// Sort the next way.
    Sort,
    /// Show only the forks with commits of their own (`true`), or all of them.
    ShowChanged(bool),
    /// Switch between all the forks and the ones with commits of their own.
    ToggleChanged,
    /// The filter's text is now this.
    Filter(String),
    /// Clear a filter that has text, else go back to the repositories.
    Escape,
    /// Go back to the repositories.
    Back,
}

/// Does what `command` asks of `repos`, through the core's methods. With no fork shown, opening one (its folder, its
/// page) does nothing and says nothing: no fork is highlighted.
pub fn apply(command: Command, repos: &mut Repos) {
    let rows = repos.forks.as_ref().is_some_and(|view| !view.rows().is_empty());
    match command {
        Command::Pick(owner) => repos.pick_fork(&owner),
        Command::Move(rows) => repos.move_fork(rows),
        Command::Open if rows => repos.open_fork_folder(),
        Command::OpenRow(owner) => {
            repos.pick_fork(&owner);
            repos.open_fork_folder();
        }
        Command::Github if rows => repos.open_fork_on_github(),
        Command::GithubRow(owner) => {
            repos.pick_fork(&owner);
            repos.open_fork_on_github();
        }
        Command::Open | Command::Github => {}
        Command::Menu(owner) => repos.open_fork_menu(&owner),
        Command::Fetch => repos.update_shown_forks(),
        Command::Read => repos.load_forks(),
        Command::ShowRun => repos.show_job(),
        Command::Sort => repos.cycle_fork_sort(),
        Command::ShowChanged(on) => repos.set_fork_changed_only(on),
        Command::ToggleChanged => repos.toggle_fork_changed_only(),
        Command::Filter(text) => repos.set_fork_filter(&text),
        Command::Escape if repos.forks.as_ref().is_some_and(|view| !view.filter.is_empty()) => repos.clear_fork_filter(),
        Command::Escape | Command::Back => repos.close_forks(),
    }
}

/// Does what `commands` ask of `repos`, in order, until one closes the forks or opens a dialog: what comes after it
/// is no longer this screen's.
pub fn apply_all(commands: Vec<Command>, repos: &mut Repos) {
    for command in commands {
        if repos.forks.is_none() || repos.mode != CoreMode::List {
            break;
        }
        apply(command, repos);
    }
}

/// What a key on the screen asks, as the terminal app reads it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Press {
    /// Move the highlight this many rows.
    Move(isize),
    /// Open the highlighted fork's folder (Enter, `o`).
    Open,
    /// Open its page on GitHub (`g`).
    Github,
    /// Fetch the forks (`u`).
    Fetch,
    /// Read them again (`r`, F5).
    Read,
    /// Show a hidden run (`l`).
    ShowRun,
    /// Sort the next way (`s`).
    Sort,
    /// Switch All and With changes (`c`).
    Changed,
    /// Put the keyboard in the filter (`/`).
    Filter,
    /// Type this into the filter: text that came after `/` in the same frame.
    Type(char),
    /// Clear the filter, else go back (Esc).
    Escape,
    /// Go back (Backspace).
    Back,
}

impl Press {
    /// Whether it moves the highlight, and so goes on while its key is held; every other key acts once a press.
    fn moves(self) -> bool {
        matches!(self, Press::Move(_))
    }
}

/// The keys [`presses`] reads, with their words in Help (`crate::keys`): the terminal's hint on the forks where the key
/// does the same. `l` is the shell's (`shell::KEYS`), listed under "Everywhere".
pub(crate) const KEYS: [(&str, &str); 12] = [
    ("Up Down j k", "move"),
    ("PgUp PgDn", "move a page"),
    ("Home End", "go to the first or the last"),
    ("Enter o", "open the folder"),
    ("g", "open the fork on GitHub"),
    ("u", "update the forks shown"),
    ("r F5", "read the forks again"),
    ("s", "sort the next way"),
    ("c", "only the forks with changes, or all"),
    ("/", "filter the forks"),
    ("Esc", "clear the filter, or go back"),
    ("Backspace", "go back"),
];

/// Whether this frame's Down leaves the filter while it has the keyboard (the field takes every other key but Esc,
/// [`filter_escaped`]); taken from the input before the field sees it. Every key here is in [`KEYS`] (the tests sweep
/// it).
pub(crate) fn filter_leaves(ui: &Ui) -> bool {
    ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::ArrowDown))
}

/// Whether `events` hold a fresh Esc while the filter had the keyboard: it empties the filter, or, with nothing in it,
/// leaves it. Every key here is in [`KEYS`] (the tests sweep it).
pub(crate) fn filter_escaped(events: &[Event]) -> bool {
    events.iter().any(|event| matches!(event, Event::Key { key: Key::Escape, pressed: true, repeat: false, .. }))
}

/// What the keys among `events` ask, in order. Letters are read from the typed text, so they follow the keyboard's
/// layout; nothing typed or pressed with Ctrl, Alt or Cmd held is a key here. A held key moves the highlight again
/// and again, but acts once. Once `/` has asked for the filter, the rest of the frame's text is typed into it and its
/// other keys are the field's.
pub(crate) fn presses(events: &[Event]) -> Vec<Press> {
    let mut presses = Vec::new();
    // The modifiers held with the last key, and whether it was a repeat: the text a key types comes after it.
    let (mut held, mut repeated) = (Modifiers::NONE, false);
    let commanding = |modifiers: Modifiers| modifiers.ctrl || modifiers.alt || modifiers.command || modifiers.mac_cmd;
    for event in events {
        if let Event::Key { modifiers, repeat, .. } = event {
            (held, repeated) = (*modifiers, *repeat);
        }
        match event {
            Event::Key { .. } if presses.contains(&Press::Filter) => {}
            Event::Key { key, pressed: true, modifiers, repeat, .. } if !commanding(*modifiers) => {
                let press = match key {
                    Key::ArrowUp => Press::Move(-1),
                    Key::ArrowDown => Press::Move(1),
                    Key::PageUp => Press::Move(-PAGE_ROWS),
                    Key::PageDown => Press::Move(PAGE_ROWS),
                    Key::Home => Press::Move(isize::MIN / 2),
                    Key::End => Press::Move(isize::MAX / 2),
                    Key::Enter => Press::Open,
                    Key::Escape => Press::Escape,
                    Key::Backspace => Press::Back,
                    Key::F5 => Press::Read,
                    _ => continue,
                };
                if !*repeat || press.moves() {
                    presses.push(press);
                }
            }
            Event::Text(text) => {
                for typed in text.chars() {
                    if presses.contains(&Press::Filter) {
                        presses.push(Press::Type(typed));
                        continue;
                    }
                    if commanding(held) {
                        continue;
                    }
                    let press = match typed {
                        'j' => Press::Move(1),
                        'k' => Press::Move(-1),
                        'o' | 'O' => Press::Open,
                        'g' | 'G' => Press::Github,
                        'u' | 'U' => Press::Fetch,
                        'r' => Press::Read,
                        'l' | 'L' => Press::ShowRun,
                        's' | 'S' => Press::Sort,
                        'c' | 'C' => Press::Changed,
                        '/' => Press::Filter,
                        _ => continue,
                    };
                    if !repeated || press.moves() {
                        presses.push(press);
                    }
                }
            }
            _ => {}
        }
    }
    presses
}

/// What the screen keeps from one frame to the next.
#[derive(Clone, Debug, Default)]
pub struct Screen {
    /// How far the rows are moved up.
    scroll: f32,
    /// The owner of the fork highlighted in the last frame: when the highlight moves, it is followed into view.
    chosen: Option<String>,
    /// The repository whose forks were shown in the last frame: the forks of another start afresh.
    repo: Option<String>,
    /// The filter and the segment of the last frame: when either changes, the rows start at the top.
    shown: Option<(String, bool)>,
    /// The filter field had the focus at the end of the last frame.
    filter_focused: bool,
    /// The filter field had the focus when an overlay took the keyboard, and gets it back when the overlay goes.
    refocus: bool,
    /// The owner of the row the last click landed on, when it highlighted that row: a second click on the same row
    /// makes a double click that opens its folder; a click on anything else (a row's button) does not.
    clicked_row: Option<String>,
    /// While a fork's menu is open: the owner of the fork it was opened on, and the point of the right click that
    /// opened it, where it stands.
    menu: Option<(String, Pos2)>,
}

/// Where the open fork menu stands, as the screen kept it: at the point of the right click that opened it (with no
/// button: `Rect::NOTHING`). `None` while none is open, and in the frame one opens, before the screen has kept it.
#[must_use]
pub fn menu_anchor(screen: &Screen) -> Option<(Rect, Anchor)> {
    screen.menu.as_ref().map(|(_, at)| (Rect::NOTHING, Anchor::Point(*at)))
}

/// Keeps what `screen` knows of the fork menu in line with `repos`, after the screen's commands: it forgets the point
/// of a menu the core did not open or has closed; and a menu the core keeps open with no fork to stand for (the fork
/// is no longer shown) or no point to stand at closes.
pub fn keep_menu(screen: &mut Screen, repos: &mut Repos) {
    let open = repos.fork_menu().map(|view| view.fork);
    if open.is_none() || screen.menu.as_ref().map(|(owner, _)| owner) != open.as_ref() {
        screen.menu = None;
    }
    if repos.mode == CoreMode::ForkMenu && screen.menu.is_none() {
        repos.close_menu();
    }
}

/// The owner of the fork whose row is at `at` in the table of `plan`, its rows moved up by `scroll`: none on the
/// head, under the last row, outside the panel, or while the panel says why it shows no fork.
#[must_use]
pub(crate) fn row_at(plan: &Plan, scroll: f32, at: Pos2) -> Option<&str> {
    if plan.empty.is_some() {
        return None;
    }
    let body = table::body_rect(plan.panel);
    if !body.contains(at) {
        return None;
    }
    table::placed(body, &heights(plan), scroll)
        .into_iter()
        .find(|(_, row)| row.intersect(body).contains(at))
        .map(|(index, _)| plan.rows[index].owner.as_str())
}

/// The id of the filter field.
fn filter_id() -> Id {
    Id::unique("forks-filter")
}

/// The id of the top row's main button.
fn main_id() -> Id {
    Id::unique("forks-fetch")
}

/// Takes the keyboard from the screen's filter as the forks close: it does not stay behind for another screen.
pub fn leave(ctx: &Context) {
    ctx.memory_mut(|memory| memory.surrender_focus(filter_id()));
}

/// The rows' heights, from the top.
fn heights(plan: &Plan) -> Vec<f32> {
    vec![ROW_HEIGHT; plan.rows.len()]
}

/// The face and colour of a cell's words.
fn ink(tone: Tone, palette: Palette) -> (FontFamily, Color32) {
    match tone {
        Tone::Plain => (FontFamily::Proportional, palette.on_glass),
        Tone::Medium => (assets::medium_family(), palette.on_glass),
        Tone::Quiet => (FontFamily::Proportional, palette.quiet),
        Tone::Warning => (assets::medium_family(), palette.warning),
    }
}

/// Gives the place `area` (cut to `shown`) all of `words` as its hover text, named `id`: for words drawn cut there.
fn hover_whole(ui: &Ui, area: Rect, shown: Rect, id: Id, words: &str) {
    let area = area.intersect(shown);
    if area.is_positive() {
        ui.interact(area, id, Sense::hover()).on_hover_text(words);
    }
}

/// Draws `cell` from `left`, centred on `y`, cut to `room`, in the row at `place` of which `shown` is in view; when it
/// is cut, all of its words show on hover there (`id`).
#[expect(clippy::too_many_arguments, reason = "where the cell is, what it says, and the name of its hover")]
fn draw_cell(ui: &Ui, place: Rect, shown: Rect, left: f32, cell: &Cell, room: f32, palette: Palette, id: Id) {
    let (family, colour) = ink(cell.tone, palette);
    let face = font(TEXT, family);
    let said = widgets::ellipsis(&cell.text, &face, room, ui);
    if said != cell.text {
        let area = Rect::from_min_max(pos2(left, place.top()), pos2(left + room.max(0.0), place.bottom()));
        hover_whole(ui, area, shown, id, &cell.text);
    }
    if !said.is_empty() {
        ui.painter().text(pos2(left, place.center().y), Align2::LEFT_CENTER, said, face, colour);
    }
}

/// The places of a row's two buttons in the row at `place`: the folder's, then GitHub's, each [`ROW_BUTTON`] wide
/// from the left of the actions column and the row's whole height, to take its press.
fn button_rects(place: Rect, columns: &ForkColumns) -> [Rect; 2] {
    let left = place.left() + columns.actions.left;
    [0.0, 1.0].map(|at| Rect::from_min_max(pos2(left + at * ROW_BUTTON, place.top()), pos2(left + (at + 1.0) * ROW_BUTTON, place.bottom())))
}

/// Draws a row's round button with `icon` at `button` (its press taken on the part in `shown`), on the hover's fill
/// under the pointer, `words` its name and hover text; `id` names it. Gives what the pointer did to it.
fn row_button(ui: &Ui, button: Rect, shown: Rect, icon: Icon, words: &str, palette: Palette, id: Id) -> Response {
    let response = ui.interact(button.intersect(shown), id, Sense::CLICK).on_hover_text(words);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, words));
    let round = Rect::from_center_size(button.center(), Vec2::splat(ROW_BUTTON));
    widgets::fill_unless_clear(
        ui.painter(),
        round,
        ROW_BUTTON_RADIUS,
        widgets::hover_fill(&response, Color32::TRANSPARENT, palette.on_glass.gamma_multiply(HOVER_OPACITY)),
    );
    // Held down, its icon sinks; its fill stays.
    draw_icon(ui.painter(), button.center() + widgets::press_sink(&response), icon, ICON, palette.quiet);
    response
}

/// Draws the screen in `layout` from `plan` (from [`plan`] this frame): the top row's and the toolbar's controls,
/// then the rows or the sentence that stands for them on the panel, with `sheet` the panel's frosted sheet; `screen`
/// keeps the scroll, the filter's focus and the last click between frames. Gives back what the keys and presses
/// asked, in order.
///
/// Without `keys` (an overlay is open over the screen: `overlay::is_open`) the screen hears no key and takes no
/// press, and its filter neither keeps nor takes the keyboard's focus (it gets it back when the overlay goes). While
/// the filter has the keyboard, no key of the screen acts: letters type; Esc clears its text, or with none leaves
/// it; Enter and Down leave it, the highlight where it was.
pub fn show(ui: &mut Ui, layout: &Layout, plan: &Plan, sheet: Option<&Sheet>, mode: Mode, screen: &mut Screen, keys: bool) -> Vec<Command> {
    let palette = theme::palette(mode);
    if screen.repo.as_deref() != Some(plan.repo.as_str()) {
        leave(ui.ctx());
        *screen = Screen { repo: Some(plan.repo.clone()), ..Screen::default() };
    }
    overlay::keep_field_focus(ui, filter_id(), keys, &mut screen.filter_focused, &mut screen.refocus);
    // A title cut to leave the controls their room is whole on hover.
    if plan.title != plan.title_whole {
        let title = Rect::from_min_size(layout.title.min, Vec2::new(plan.title_width, layout.title.height())).intersect(layout.title);
        if title.is_positive() {
            ui.interact(title, Id::unique("forks-title"), Sense::hover()).on_hover_text(&plan.title_whole);
        }
    }
    // The frame's keys are the filter's when it held the focus at the end of the last frame.
    let typing = screen.filter_focused;
    // Taken every frame, so a right click that closed the fork menu is heard in the next frame or never: on a fork's
    // row, as the rows stand in this frame's plan (the scroll as the last frame left it), that fork's menu opens there.
    let right_click = menu::take_right_click(ui.ctx()).map(|at| (row_at(plan, screen.scroll, at).map(str::to_owned), at));
    // The rest of a double click whose first click closed an overlay is no press here.
    let presses_count = keys && !overlay::stale_click(ui.ctx());
    let mut asked = Vec::new();
    let events = if keys { ui.input(|input| input.events.clone()) } else { Vec::new() };
    if keys && typing && filter_leaves(ui) {
        // Down gives the keyboard to the table, taken before the field sees it.
        ui.memory_mut(|memory| memory.surrender_focus(filter_id()));
    }
    let text = controls(ui, plan, palette, presses_count, &mut asked);
    if typing {
        let escaped = filter_escaped(&events);
        if escaped && !text.is_empty() {
            asked.push(Command::Filter(String::new()));
        } else if escaped {
            ui.memory_mut(|memory| memory.surrender_focus(filter_id()));
        }
    } else {
        // The filter's text as the keys leave it: `/` keeps it, and what is typed after it in the frame goes on it.
        let mut typed: Option<String> = None;
        for press in presses(&events) {
            asked.push(match press {
                Press::Move(rows) => Command::Move(rows),
                Press::Open => Command::Open,
                Press::Github => Command::Github,
                Press::Fetch => Command::Fetch,
                Press::Read => Command::Read,
                Press::ShowRun => Command::ShowRun,
                Press::Sort => Command::Sort,
                Press::Changed => Command::ToggleChanged,
                Press::Escape => Command::Escape,
                Press::Back => Command::Back,
                Press::Filter => {
                    ui.memory_mut(|memory| memory.request_focus(filter_id()));
                    typed = Some(text.clone());
                    continue;
                }
                Press::Type(letter) => {
                    let Some(typed) = typed.as_mut() else { continue };
                    typed.push(letter);
                    Command::Filter(typed.clone())
                }
            });
        }
    }
    if !keys {
        // Nor a press on the field in the frame an overlay opens, before its shield is in place.
        ui.memory_mut(|memory| memory.surrender_focus(filter_id()));
    }
    screen.filter_focused = ui.memory(|memory| memory.has_focus(filter_id()));
    if !asked.is_empty() {
        ui.ctx().request_repaint();
    }
    let Some(sheet) = sheet else { return asked };
    let window = Rect::from_min_size(Pos2::ZERO, ui.ctx().content_rect().size());
    frost::paint(ui.painter(), window, layout.panel, RADIUS_PANEL, sheet);
    if let Some(empty) = &plan.empty {
        draw_empty(ui, layout.panel, empty, palette);
        screen.chosen = None;
        return asked;
    }
    let context = table_rows(ui, plan, mode, screen, presses_count, &mut asked);
    let context = match right_click {
        Some((owner, at)) => owner.map(|owner| (owner, at)),
        None => context,
    };
    if let Some((owner, at)) = context {
        screen.menu = Some((owner.clone(), at));
        asked.push(Command::Menu(owner));
    }
    asked
}

/// A hidden run says how it goes in the status bar at `layout.status`; while there is a run, a click there shows its
/// dialog again, as `l` does and as on the Repositories screen. Not without `keys` (an overlay is open), nor for the
/// rest of a double click whose first click closed one.
pub fn status_bar(ui: &Ui, layout: &Layout, repos: &mut Repos, keys: bool) {
    if !keys || overlay::stale_click(ui.ctx()) || repos.job.is_none() {
        return;
    }
    let response = ui.interact(layout.status, Id::unique("forks-status-bar"), Sense::CLICK).on_hover_cursor(egui::CursorIcon::PointingHand);
    if response.clicked() && !crate::shell::on_news(ui.ctx()) {
        repos.show_job();
    }
}

/// Draws the table of `plan` on its panel: the head row, each row in view with its buttons, the highlight followed
/// into view when it moved and the rows from the top when the filter or the segment changed; with `presses`, adds
/// what a click asked to `asked`, and gives the fork whose row was right-clicked (on its cells or its buttons, which
/// it does not press) with where the button was let go.
fn table_rows(ui: &mut Ui, plan: &Plan, mode: Mode, screen: &mut Screen, presses: bool, asked: &mut Vec<Command>) -> Option<(String, Pos2)> {
    let palette = theme::palette(mode);
    let panel = plan.panel;
    let heights = heights(plan);
    let body = table::body_rect(panel);
    let shown_now = (plan.filter.clone(), plan.changed_only);
    if screen.shown.as_ref().is_some_and(|shown| *shown != shown_now) {
        screen.scroll = 0.0;
    }
    screen.shown = Some(shown_now);
    let chosen = plan.rows.iter().position(|row| row.chosen);
    let owner = chosen.map(|index| plan.rows[index].owner.clone());
    if owner != screen.chosen {
        if let Some(index) = chosen {
            screen.scroll = repos_screen::follow(&heights, index, screen.scroll, body.height());
        }
        screen.chosen = owner;
    }
    if ui.rect_contains_pointer(panel) {
        screen.scroll -= ui.input(|input| input.smooth_scroll_delta().y);
    }
    screen.scroll = table::held(screen.scroll, heights.iter().sum(), body.height());

    // The second (or third) click of a double click on a button presses nothing more: a button acts once.
    let second =
        ui.input(|input| input.pointer.button_double_clicked(PointerButton::Primary) || input.pointer.button_triple_clicked(PointerButton::Primary));
    let outer_clip = ui.clip_rect();
    ui.set_clip_rect(panel.intersect(outer_clip));
    draw_head(ui, table::head_rect(panel), plan, palette);
    ui.set_clip_rect(body.intersect(outer_clip));
    let mut on_row = false;
    let mut context = None;
    let placed = table::placed(body, &heights, screen.scroll);
    let keys: Vec<Id> = plan.rows.iter().map(|row| Id::unique(&row.owner)).collect();
    // The forks of another repository are another list: the highlight starts afresh there.
    let bar = Highlight { id: ui.scope_id().with("forks-highlight"), list: Id::unique(&plan.repo), colour: theme::selected_fill(mode) };
    let gliding = bar.glides(ui.painter(), (panel, body, screen.scroll), (&heights, &placed), &keys, plan.rows.iter().position(|row| row.chosen));
    for (index, place) in placed {
        let row = &plan.rows[index];
        let shown = place.intersect(body);
        let id = ui.scope_id().with(("fork-row", &row.owner));
        let response = ui.interact(shown, id, Sense::CLICK);
        response.widget_info(|| WidgetInfo::selected(Role::Row, true, row.chosen, &row.fork.text));
        let hovered = !row.chosen && ui.rect_contains_pointer(shown);
        // Named by the fork's owner, so the tints stay with the fork as the rows are filtered or sorted.
        let fill = widgets::tint(ui.ctx(), id.with("chosen"), row.chosen, Color32::TRANSPARENT, theme::selected_fill(mode));
        // While the highlight glides, its bar is painted by itself.
        let fill = if gliding { Color32::TRANSPARENT } else { fill };
        let under_line = index + 1 < plan.rows.len();
        let hover = table::hover_tint(ui.ctx(), id, hovered, palette);
        table::draw_fill(ui.painter(), &Fill { row: place, shown, panel, under_line, hover }, &[fill], palette);
        draw_row(ui, place, shown, &plan.columns, row, palette, (id, &plan.repo));
        let [folder, github] = button_rects(place, &plan.columns);
        let folder = row.folder.then(|| row_button(ui, folder, shown, Icon::FolderOpen, OPEN_THE_FOLDER, palette, id.with("folder")));
        let github = row.github.then(|| row_button(ui, github, shown, Icon::ExternalLink, OPEN_ON_GITHUB, palette, id.with("github")));
        // A right click anywhere on the row, its buttons too, asks for its menu, and is no press of them.
        let right = std::iter::once(&response).chain(folder.as_ref()).chain(github.as_ref()).any(Response::secondary_clicked);
        let (folder, github) = (folder.map(|button| button.clicked()), github.map(|button| button.clicked()));
        if !presses {
            continue;
        }
        if folder == Some(true) || github == Some(true) {
            if !second {
                let owner = row.owner.clone();
                asked.push(if folder == Some(true) { Command::OpenRow(owner) } else { Command::GithubRow(owner) });
            }
        } else if response.double_clicked() && screen.clicked_row.as_deref() == Some(row.owner.as_str()) {
            asked.push(Command::OpenRow(row.owner.clone()));
            screen.clicked_row = None;
            on_row = true;
        } else if response.clicked() {
            asked.push(Command::Pick(row.owner.clone()));
            screen.clicked_row = Some(row.owner.clone());
            on_row = true;
        } else if right && let Some(at) = ui.input(|input| input.pointer.interact_pos()) {
            context = Some((row.owner.clone(), at));
        }
    }
    ui.set_clip_rect(outer_clip);
    // A click anywhere else (a row's button among them) starts no double click of a row.
    if !on_row && ui.input(|input| input.pointer.any_click()) {
        screen.clicked_row = None;
    }
    context
}

/// Draws the controls of `plan` (the top row's "Read again", "Open the folder" and "Fetch the forks", the filter, the
/// segments and the sort) and, with `presses`, adds what a press on them asked to `asked`. A double click is one
/// press: its second click does nothing. Gives the filter's text after this frame's typing.
fn controls(ui: &mut Ui, plan: &Plan, palette: Palette, presses: bool, asked: &mut Vec<Command>) -> String {
    let second =
        ui.input(|input| input.pointer.button_double_clicked(PointerButton::Primary) || input.pointer.button_triple_clicked(PointerButton::Primary));
    let presses = presses && !second;
    if let Some(top) = plan.top {
        match widgets::capsule(ui, top.actions, &top_items(top.fit), palette) {
            Some(TOP_READ) if presses => asked.push(Command::Read),
            Some(TOP_OPEN) if presses => asked.push(Command::Open),
            _ => {}
        }
        if widgets::main_action(ui, top.main, Icon::ArrowDownToLine, FETCH_THE_FORKS, top.fit == Fit::Bare, palette, main_id()) && presses {
            asked.push(Command::Fetch);
        }
    }
    let toolbar = &plan.toolbar;
    let mut text = plan.filter.clone();
    // Esc stays with the field: the screen reads it, to clear the text before the field gives up the keyboard.
    widgets::field_keeping(ui, toolbar.field, &mut text, FILTER_HINT, Icon::Search, palette, filter_id(), true);
    if text != plan.filter {
        asked.push(Command::Filter(text.clone()));
    }
    if let Some(index) = widgets::segments(ui, toolbar.segments, &segment_items(&toolbar.all, &toolbar.changed, plan.changed_only), palette)
        && presses
    {
        asked.push(Command::ShowChanged(index == 1));
    }
    if widgets::capsule(ui, toolbar.sort, &sort_items(&toolbar.sort_words, toolbar.sort_compact), palette).is_some() && presses {
        asked.push(Command::Sort);
    }
    text
}

/// Draws why the panel at `panel` shows no fork, centred on it: the core's sentence (in the danger colour for an
/// error) and under it, quiet, the error's own words; each cut to the panel's width, and then all of it on hover.
fn draw_empty(ui: &Ui, panel: Rect, empty: &Empty, palette: Palette) {
    let painter = ui.painter().with_clip_rect(panel);
    let face = font(TEXT, FontFamily::Proportional);
    let room = panel.width() - 2.0 * PANEL_TEXT_INSET;
    let colour = if empty.error { palette.danger } else { palette.quiet };
    let lines: Vec<(&str, Color32)> =
        std::iter::once((empty.text.as_str(), colour)).chain(empty.detail.as_deref().map(|detail| (detail, palette.quiet))).collect();
    let galleys: Vec<_> =
        lines.iter().map(|(words, colour)| painter.layout_no_wrap(widgets::ellipsis(words, &face, room, ui), face.clone(), *colour)).collect();
    let gaps = FORKS_EMPTY_GAP * f32::from(u8::try_from(galleys.len().saturating_sub(1)).unwrap_or(u8::MAX));
    let mut top = panel.center().y - f32::midpoint(galleys.iter().map(|galley| galley.size().y).sum::<f32>(), gaps);
    for (index, (galley, (words, colour))) in galleys.into_iter().zip(lines).enumerate() {
        let at = pos2(panel.center().x - galley.size().x / 2.0, top);
        let drawn = Rect::from_min_size(at, galley.size());
        if galley.text() != words {
            hover_whole(ui, drawn, panel, ui.scope_id().with(("forks-empty", index)), words);
        }
        top += galley.size().y + FORKS_EMPTY_GAP;
        painter.galley(at, galley, colour);
    }
}

/// Paints the head row at `head`: its fill and line, each column's head, the sort's arrow after the sorted one's.
fn draw_head(ui: &Ui, head: Rect, plan: &Plan, palette: Palette) {
    let painter = ui.painter();
    table::draw_head_fill(painter, head, palette);
    let medium = font(TEXT, assets::medium_family());
    let y = head.center().y;
    let c = &plan.columns;
    let heads = [
        (Some(c.fork), FORK, Some(Sorted::Fork)),
        (c.branches, BRANCHES, None),
        (c.pulls, PULL_REQUESTS, None),
        (Some(c.ahead), plan.ahead_head.as_str(), Some(Sorted::Ahead)),
        (c.newest, NEWEST_COMMIT, Some(Sorted::Newest)),
        (Some(c.state), STATE, None),
    ];
    for (span, words, sorts) in heads {
        let Some(span) = span else { continue };
        let arrow = sorts == Some(plan.sorted);
        let room = span.width - if arrow { CELL_ICON_GAP + ICON_SMALL } else { 0.0 };
        let said = widgets::ellipsis(words, &medium, room, ui);
        let drawn = painter.text(pos2(head.left() + span.left, y), Align2::LEFT_CENTER, said, medium.clone(), palette.on_glass);
        if arrow {
            draw_icon(painter, pos2(drawn.right() + CELL_ICON_GAP + ICON_SMALL / 2.0, y), Icon::ArrowDown, ICON_SMALL, palette.quiet);
        }
    }
}

/// Paints a fork's cells in the row at `place` (of which `shown` is in view); a cut cell shows all of its words on
/// hover, named from `id`; its ahead bar is named by `id` and the repository `repo` whose forks are shown, so the fork
/// of the same owner of another repository is another bar.
fn draw_row(ui: &Ui, place: Rect, shown: Rect, c: &ForkColumns, row: &Row, palette: Palette, (id, repo): (Id, &str)) {
    let at = |span: Span| place.left() + span.left;
    draw_cell(ui, place, shown, at(c.fork), &row.fork, c.fork.width, palette, id.with("fork"));
    for (span, cell, name) in [(c.branches, &row.branches, "branches"), (c.pulls, &row.pulls, "pulls"), (c.newest, &row.newest, "newest")] {
        if let Some(span) = span {
            draw_cell(ui, place, shown, at(span), cell, span.width, palette, id.with(name));
        }
    }
    let y = place.center().y;
    table::draw_forward(ui.painter(), at(c.ahead), y, columns::forward(row.ahead, c.room), c.room, palette, id.with(("ahead-bar", repo)));
    let words_left = at(c.ahead) + columns::rule_length(c.room) + RULE_LABEL_GAP;
    draw_cell(ui, place, shown, words_left, &row.ahead_words, place.left() + c.ahead.right() - words_left, palette, id.with("ahead"));
    let mut left = at(c.state);
    if let Some(icon) = row.state_icon {
        let colour = if icon == Icon::CloudOff { palette.warning } else { palette.on_glass };
        draw_icon(ui.painter(), pos2(left + ICON_SMALL / 2.0, y), icon, ICON_SMALL, colour);
        left += ICON_SMALL + CELL_ICON_GAP;
    }
    draw_cell(ui, place, shown, left, &row.state, place.left() + c.state.right() - left, palette, id.with("state"));
}

/// The rectangle of the row of the fork of `owner` in the table on `panel`, its rows moved up by `scroll`, whole
/// (it may reach past the panel); `None` when no row has that owner.
#[cfg(test)]
pub(crate) fn row_rect(plan: &Plan, scroll: f32, owner: &str) -> Option<Rect> {
    let index = plan.rows.iter().position(|row| row.owner == owner)?;
    let body = table::body_rect(plan.panel);
    #[expect(clippy::cast_precision_loss, reason = "a few thousand rows")]
    let top = body.top() + index as f32 * ROW_HEIGHT - scroll;
    Some(Rect::from_min_max(pos2(body.left(), top), pos2(body.right(), top + ROW_HEIGHT)))
}

/// The buttons of the row of the fork of `owner`, its rows moved up by `scroll`: the one that opens its folder and
/// the one that opens its page on GitHub, each where it takes its press, when the row has it.
#[cfg(test)]
pub(crate) fn row_buttons(plan: &Plan, scroll: f32, owner: &str) -> [Option<Rect>; 2] {
    let Some((place, row)) = row_rect(plan, scroll, owner).zip(plan.rows.iter().find(|row| row.owner == owner)) else { return [None, None] };
    let [folder, github] = button_rects(place, &plan.columns);
    [row.folder.then_some(folder), row.github.then_some(github)]
}

/// Every control of the screen's top row and toolbar that `plan` places, with its words (the sort by its words),
/// measured with `painter`'s faces: for the tests that press them; it reads the same items the screen draws.
#[cfg(test)]
pub(crate) fn control_places(painter: &Painter, plan: &Plan) -> Vec<(String, Rect)> {
    let toolbar = &plan.toolbar;
    let mut controls = vec![(FILTER_HINT.to_owned(), toolbar.field)];
    let segments = segment_items(&toolbar.all, &toolbar.changed, plan.changed_only);
    controls.extend(segments.iter().map(|segment| segment.words.to_owned()).zip(widgets::segment_rects(painter, toolbar.segments, &segments)));
    controls.push((toolbar.sort_words.clone(), toolbar.sort));
    if let Some(top) = plan.top {
        let items = top_items(top.fit);
        controls.extend([READ_AGAIN, OPEN_THE_FOLDER].map(str::to_owned).into_iter().zip(widgets::item_rects(painter, top.actions, &items)));
        controls.push((FETCH_THE_FORKS.to_owned(), top.main));
    }
    controls
}

/// Whether the screen's filter field has the keyboard in `ctx`, for the tests.
#[cfg(test)]
pub(crate) fn filter_focused(ctx: &Context) -> bool {
    ctx.memory(|memory| memory.has_focus(filter_id()))
}

/// The words of the segment `plan` shows chosen: "All", or "With changes".
#[cfg(test)]
pub(crate) fn chosen_segment(plan: &Plan) -> &'static str {
    if plan.changed_only { WITH_CHANGES } else { ALL }
}

/// How far the screen's rows are moved up, for the tests.
#[cfg(test)]
impl Screen {
    pub(crate) fn scroll(&self) -> f32 {
        self.scroll
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use devassist_core::repos::gitops::ForkList;
    use devassist_core::repos::state::{HELD, Mode as CoreMode, Msg, testing};
    use egui::{Context, Event, Key, Modifiers, PointerButton, RawInput, Shape, Stroke, TextureId, vec2};

    use super::*;
    use crate::app::Pages;
    use crate::dialogs::{self, Dialogs};
    use crate::session::Session;
    use crate::shell::{self, Page, Shown};
    use crate::theme::MOTION_GLIDE;
    use crate::widgets::tests::{Moving, context, filled, moving};

    fn sheet() -> Sheet {
        Sheet { texture: TextureId::User(0), uv: Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)), edge: Stroke::NONE }
    }

    /// The demo with the forks of api open, as `--show forks` opens them.
    fn forks_open() -> Repos {
        let mut repos = crate::demo::repos();
        crate::demo::show(&mut repos, "forks").unwrap();
        repos
    }

    fn view(repos: &Repos) -> &ForksView {
        repos.forks.as_ref().unwrap()
    }

    /// The design's layout while the forks show: with the toolbar.
    fn layout_at(size: [f32; 2]) -> Layout {
        shell::layout(vec2(size[0], size[1]), true, true)
    }

    /// The design's panel.
    fn panel() -> Rect {
        layout_at([1440.0, 900.0]).panel
    }

    /// The plan of the forks of `repos` in a window of `size`, measured on `ctx`.
    fn plan_at(ctx: &Context, repos: &Repos, size: [f32; 2]) -> Plan {
        let mut out = None;
        let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(size[0], size[1]))), ..Default::default() };
        ctx.run_ui(input, |ui| out = Some(plan(view(repos), &layout_at(size), ui.painter()))).drop_without_applying_deltas();
        out.unwrap()
    }

    /// What one frame of the shell and the screen in a window of `size` drew and asked, with `events`: the shapes,
    /// whether back was pressed, and the screen's commands.
    fn frame(ctx: &Context, size: [f32; 2], repos: &mut Repos, screen: &mut Screen, events: Vec<Event>) -> (Vec<Shape>, bool, Vec<Command>) {
        let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(size[0], size[1]))), events, ..Default::default() };
        let (mut back, mut asked) = (false, Vec::new());
        let output = ctx.run_ui(input, |ui| {
            let layout = layout_at(size);
            // As the app draws it: the title as the forks' plan shows it.
            let planned = repos.forks.as_ref().map(|view| plan(view, &layout, ui.painter()));
            let status = status(repos);
            let shown =
                Shown { mode: Mode::Light, listed: 0, status: status.as_ref(), back: planned.as_ref().map(Plan::title), news: None, title: None };
            let (mut sidebar, mut page) = (true, Page::Repositories);
            back = shell::draw(ui, &layout, &mut sidebar, &mut page, shown).back;
            if let Some(plan) = &planned {
                asked = show(ui, &layout, plan, Some(&sheet()), Mode::Light, screen, true);
            }
        });
        let shapes = output.shapes.iter().map(|clipped| clipped.shape.clone()).collect();
        output.drop_without_applying_deltas();
        (shapes, back, asked)
    }

    /// The words of every text shape among `shapes`.
    fn texts(shapes: &[Shape]) -> Vec<String> {
        shapes
            .iter()
            .filter_map(|shape| match shape {
                Shape::Text(text) => Some(text.galley.text().to_owned()),
                _ => None,
            })
            .collect()
    }

    /// A click at `at` over frames: the pointer comes, presses and lets go.
    fn click(at: Pos2) -> Vec<Vec<Event>> {
        let button = |pressed| Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
        vec![vec![Event::PointerMoved(at)], vec![button(true)], vec![button(false)], Vec::new()]
    }

    fn key_event(key: Key, pressed: bool, repeat: bool, modifiers: Modifiers) -> Event {
        Event::Key { key, physical_key: None, pressed, repeat, modifiers }
    }

    /// The window as the app runs it, on the Repositories page: the dialogs placed before the bake, the pages (the
    /// shell, the forks screen or the table) and the dialogs after them. Each frame is a tenth of a second on egui's
    /// clock unless [`Win::step`] says otherwise: a click's press and release make a click, and no two clicks make a
    /// double click by chance. The other screens' tests that need the forks screen drawn use it too.
    pub(crate) struct Win {
        pub(crate) ctx: Context,
        pub(crate) session: Session,
        pub(crate) pages: Pages,
        dialogs: Dialogs,
        pub(crate) size: [f32; 2],
        time: f64,
        pub(crate) step: f64,
        /// The forks' plan in the last frame, when they showed.
        pub(crate) plan: Option<Plan>,
        /// The row menu's pane as the last frame placed it, when the menu was open.
        pub(crate) menu: Option<Rect>,
        /// The forks screen's controls in the last frame, with their words.
        controls: Vec<(String, Rect)>,
        /// The texts the last frame painted: their words, where, and their colour.
        texts: Vec<(String, Rect, Color32)>,
        /// The filled rectangles the last frame painted.
        fills: Vec<(Rect, Color32)>,
        /// How long after the last frame it asked for the next (`Duration::MAX` when it asked for none).
        pub(crate) repaint_delay: std::time::Duration,
    }

    impl Win {
        pub(crate) fn new(session: Session) -> Win {
            let mut win = Win {
                ctx: context(),
                session,
                pages: Pages::default(),
                dialogs: Dialogs::default(),
                size: [1440.0, 900.0],
                time: 0.0,
                step: 0.1,
                plan: None,
                menu: None,
                controls: Vec::new(),
                texts: Vec::new(),
                fills: Vec::new(),
                repaint_delay: std::time::Duration::MAX,
            };
            win.frame(Vec::new());
            win
        }

        pub(crate) fn demo() -> Win {
            Win::new(Session::demo(forks_open()))
        }

        /// The window on `session` from now on, as a fresh one starts, on the same faces (cheaper than a new one): no
        /// key down, the pages and the dialogs as a new window has them, no focus, nothing kept in egui; a second
        /// later on egui's clock, so no click before is part of a double click with the next; a first frame drawn.
        pub(crate) fn restart(&mut self, session: Session) {
            self.session = session;
            self.pages = Pages::default();
            self.dialogs = Dialogs::default();
            self.ctx.memory_mut(|memory| {
                if let Some(focused) = memory.focused() {
                    memory.surrender_focus(focused);
                }
            });
            // The motion switch is the window's, not a control's: it stays as the test set it.
            let motion = crate::motion::on(&self.ctx);
            self.ctx.data_mut(egui::util::IdTypeMap::clear);
            crate::motion::set_on(&self.ctx, motion);
            let down: Vec<Key> = self.ctx.input(|input| input.keys_down.iter().copied().collect());
            self.time += 1.0;
            self.frame(down.into_iter().map(|key| key_event(key, false, false, Modifiers::NONE)).collect());
            self.frame(Vec::new());
        }

        /// The texts the last frame painted whose middle lies in `room`, with where each lies.
        pub(crate) fn texts_in(&self, room: Rect) -> Vec<(String, Rect)> {
            self.texts.iter().filter(|(_, rect, _)| room.contains(rect.center())).map(|(words, rect, _)| (words.clone(), *rect)).collect()
        }

        /// The row buttons of the fork of `owner` in the last frame: open the folder and open on GitHub.
        pub(crate) fn row_buttons_of(&self, owner: &str) -> [Option<Rect>; 2] {
            self.buttons(owner)
        }

        /// Every control of the forks' top row and toolbar in the last frame, with its words.
        pub(crate) fn controls(&self) -> &[(String, Rect)] {
            &self.controls
        }

        pub(crate) fn frame(&mut self, events: Vec<Event>) {
            self.time += self.step;
            let window = Rect::from_min_size(Pos2::ZERO, vec2(self.size[0], self.size[1]));
            let input = RawInput { screen_rect: Some(window), events, time: Some(self.time), ..Default::default() };
            let (session, pages, dialogs) = (&mut self.session, &mut self.pages, &mut self.dialogs);
            let (mut plan, mut controls, mut menu) = (None, Vec::new(), None);
            let output = self.ctx.run_ui(input, |ui| {
                let ctx = ui.ctx().clone();
                pages.page = dialogs::page_for(session.repos(), pages.page);
                let planned = pages.plan(ui.painter(), window.size(), session);
                let dialog = dialogs::before(&ctx, session.repos(), pages.menu_anchor(), dialogs);
                menu = dialog.as_ref().and_then(dialogs::menu_panes).map(|(pane, _)| pane);
                pages.draw(ui, &planned, session, Some(&sheet()), Mode::Light, None);
                dialogs::after(&ctx, dialog, session.repos_mut(), &[], Mode::Light, dialogs);
                plan = planned.forks().cloned();
                controls = plan.as_ref().map_or_default(|plan| control_places(ui.painter(), plan));
            });
            self.texts = output
                .shapes
                .iter()
                .filter_map(|clipped| match &clipped.shape {
                    Shape::Text(text) => Some((text.galley.text().to_owned(), text.galley.rect.translate(text.pos.to_vec2()), text.fallback_color)),
                    _ => None,
                })
                .collect();
            self.fills = output
                .shapes
                .iter()
                .filter_map(|clipped| match &clipped.shape {
                    Shape::Rect(rect) if rect.fill.a() > 0 => Some((rect.rect, rect.fill)),
                    _ => None,
                })
                .collect();
            self.repaint_delay =
                output.viewport_output.get(&egui::ViewportId::ROOT).map_or(std::time::Duration::MAX, |viewport| viewport.repaint_delay);
            output.drop_without_applying_deltas();
            (self.plan, self.controls, self.menu) = (plan, controls, menu);
        }

        /// The colour the last frame painted the text `words` in, the last time it painted it.
        pub(crate) fn ink(&self, words: &str) -> Option<Color32> {
            self.texts.iter().rev().find(|(said, ..)| said == words).map(|(_, _, colour)| *colour)
        }

        /// A key pressed in one frame and let go in the next, typing `text` when it is some.
        pub(crate) fn key(&mut self, key: Key, text: Option<&str>) {
            let mut events = vec![key_event(key, true, false, Modifiers::NONE)];
            events.extend(text.map(|text| Event::Text(text.to_owned())));
            self.frame(events);
            self.frame(vec![key_event(key, false, false, Modifiers::NONE)]);
        }

        /// A letter typed: its key and its text, as the window gets them.
        pub(crate) fn letter(&mut self, typed: char) {
            let key = Key::from_name(&typed.to_ascii_uppercase().to_string()).unwrap_or(Key::Slash);
            self.key(key, Some(&typed.to_string()));
        }

        pub(crate) fn click(&mut self, at: Pos2) {
            for events in click(at) {
                self.frame(events);
            }
        }

        /// The place of the control with `words` in the last frame.
        pub(crate) fn control(&self, words: &str) -> Rect {
            self.controls.iter().find(|(said, _)| said == words).map_or_else(|| panic!("no {words}: {:?}", self.controls), |(_, rect)| *rect)
        }

        pub(crate) fn press(&mut self, words: &str) {
            let at = self.control(words).center();
            self.click(at);
        }

        pub(crate) fn repos(&self) -> &Repos {
            self.session.repos().unwrap()
        }

        pub(crate) fn repos_mut(&mut self) -> &mut Repos {
            self.session.repos_mut().unwrap()
        }

        pub(crate) fn view(&self) -> &ForksView {
            view(self.repos())
        }

        pub(crate) fn chosen(&self) -> Option<String> {
            self.view().chosen().map(|fork| fork.owner.clone())
        }

        fn plan(&self) -> &Plan {
            self.plan.as_ref().expect("the forks are not shown")
        }

        /// Whether the filter field has the keyboard.
        pub(crate) fn typing(&self) -> bool {
            filter_focused(&self.ctx)
        }

        /// What the status bar says, and its colour.
        pub(crate) fn status(&self) -> (String, Color32) {
            let bar = shell::layout(vec2(self.size[0], self.size[1]), true, true).status;
            let left = bar.left() + theme::STATUS_PADDING;
            self.texts
                .iter()
                .find(|(_, rect, _)| bar.contains(rect.center()) && (rect.left() - left).abs() < 1.0)
                .map(|(words, _, colour)| (words.clone(), *colour))
                .expect("the status bar says nothing")
        }

        /// Whether a text with `words` was drawn.
        pub(crate) fn drew(&self, words: &str) -> bool {
            self.texts.iter().any(|(said, ..)| said == words)
        }

        /// The row buttons of the fork of `owner` in the last frame: open the folder and open on GitHub.
        fn buttons(&self, owner: &str) -> [Option<Rect>; 2] {
            row_buttons(self.plan(), self.pages.forks_screen().scroll(), owner)
        }

        pub(crate) fn row(&self, owner: &str) -> Rect {
            row_rect(self.plan(), self.pages.forks_screen().scroll(), owner).unwrap()
        }

        /// The pointer rests at `at` until a tooltip has had time to show.
        fn rest(&mut self, at: Pos2) {
            self.frame(vec![Event::PointerMoved(at)]);
            for _ in 0..10 {
                self.frame(Vec::new());
            }
        }
    }

    #[test]
    fn the_forks_take_the_tables_place_and_back_returns() {
        let mut repos = forks_open();
        assert!(shown(&repos));
        assert_eq!(forks_of(view(&repos)), "Forks of api");
        let ctx = context();
        let mut screen = Screen::default();
        let toggle = layout_at([1440.0, 900.0]).toggle;
        let (shapes, ..) = frame(&ctx, [1440.0, 900.0], &mut repos, &mut screen, Vec::new());
        let said = texts(&shapes);
        // The title is the screen's, in the title's room; "Repositories" is the sidebar's entry alone, and lit.
        let layout = layout_at([1440.0, 900.0]);
        let placed = |words: &str| -> Vec<Pos2> {
            shapes
                .iter()
                .filter_map(|shape| match shape {
                    Shape::Text(text) if text.galley.text() == words => Some(text.galley.rect.translate(text.pos.to_vec2()).center()),
                    _ => None,
                })
                .collect()
        };
        let title_at = placed("Forks of api");
        assert!(title_at.len() == 1 && layout.title.contains(title_at[0]), "{title_at:?}");
        let entry = shell::page_rows(layout.sidebar).into_iter().find(|(page, _)| *page == Page::Repositories).map(|(_, row)| row).unwrap();
        let named = placed("Repositories");
        assert!(named.len() == 1 && entry.contains(named[0]), "{named:?}");
        let lit = theme::palette(Mode::Light).selection;
        assert!(shapes.iter().any(|shape| matches!(shape, Shape::Rect(rect) if rect.fill == lit && rect.rect == entry)), "Repositories is not lit");
        let back = assets::icon(Icon::ArrowLeft).to_string();
        let toggle_icon = assets::icon(Icon::PanelLeft).to_string();
        assert!(said.contains(&back) && !said.contains(&toggle_icon), "the back button stands in the sidebar button's place");
        let mut pressed = false;
        for events in click(toggle.center()) {
            pressed |= frame(&ctx, [1440.0, 900.0], &mut repos, &mut screen, events).1;
        }
        assert!(pressed, "back was not pressed");
        repos.close_forks();
        assert!(!shown(&repos));
        let (shapes, ..) = frame(&ctx, [1440.0, 900.0], &mut repos, &mut screen, Vec::new());
        let said = texts(&shapes);
        assert!(said.contains(&toggle_icon) && !said.contains(&back), "the sidebar button is back");
        assert!(!said.contains(&"Forks of api".to_owned()));
    }

    #[test]
    fn each_fork_row_says_what_the_core_says() {
        let ctx = context();
        let repos = forks_open();
        let view = view(&repos);
        let plan = plan_at(&ctx, &repos, [1440.0, 900.0]);
        let rows = view.rows();
        assert_eq!(plan.rows.len(), 13);
        for (row, fork) in plan.rows.iter().zip(&rows) {
            assert_eq!(row.owner, fork.owner);
            assert_eq!(row.fork, Cell::new(format!("{}/{}", fork.owner, fork.name), Tone::Medium));
            assert_eq!(row.branches.text, fork.branches.to_string());
            assert_eq!(row.newest.text, day(fork.date, DayForm::Words));
            let state = ForkState::of(fork);
            assert_eq!(row.state.text, widgets::capitalised(state.words()));
            assert_eq!(row.ahead, fork_ahead(fork).unwrap_or(0));
            assert_eq!(row.chosen, view.chosen().is_some_and(|chosen| chosen.owner == fork.owner));
            assert_eq!((row.folder, row.github), (fork.folder, !fork.gone));
        }
        let by = |owner: &str| plan.rows.iter().find(|row| row.owner == owner).unwrap();
        let mkoenig = by("mkoenig");
        assert_eq!((mkoenig.pulls.text.as_str(), mkoenig.ahead_words.text.as_str(), mkoenig.newest.text.as_str()), ("2", "47 ahead", "23 Nov 2026"));
        assert_eq!((mkoenig.state.text.as_str(), mkoenig.state.tone, mkoenig.state_icon), ("Changes, folder", Tone::Medium, Some(Icon::Folder)));
        let petrov = by("a-petrov");
        assert_eq!((petrov.pulls.clone(), petrov.ahead_words.clone()), (Cell::new("None", Tone::Quiet), Cell::new("Nothing", Tone::Quiet)));
        assert_eq!((petrov.newest.tone, petrov.state.clone(), petrov.state_icon), (Tone::Quiet, Cell::new("No changes", Tone::Quiet), None));
        let gone = by("old-contrib");
        assert_eq!((gone.state.clone(), gone.state_icon), (Cell::new("Gone from GitHub", Tone::Warning), Some(Icon::CloudOff)));
        assert_eq!(gone.newest, Cell::new("11 Mar 2025", Tone::Plain), "a gone fork's date is plain");
        assert!(by("bob").chosen, "the drawing's highlight");
        assert_eq!(by("lin-wei").fork.text, "lin-wei/api-next");
        // A fork nothing was fetched from: no date, and the core's fourth state drawn as "No changes" is; a date
        // before 1970 (a clock gone wrong) is no date either.
        let fetched_nothing = ForkInfo { branches: 0, ahead: None, date: 0, ..fork("x") };
        let r = row(&fetched_nothing, false);
        assert_eq!((r.newest.text.as_str(), r.state.clone()), ("", Cell::new("Not fetched", Tone::Quiet)));
        assert_eq!(row(&ForkInfo { date: -86_400, ..fork("x") }, false).newest.text, "");
        // A fork with a folder whose ahead could not be counted (an older Git, or the original's HEAD unreadable):
        // not known, so not "Nothing".
        let uncounted = row(&ForkInfo { folder: true, ahead: None, ..fork("x") }, false);
        assert_eq!((uncounted.ahead, uncounted.ahead_words), (0, Cell::new("\u{2014}", Tone::Quiet)));
        assert_eq!(row(&ForkInfo { folder: true, ahead: Some(0), ..fork("x") }, false).ahead_words, Cell::new("Nothing", Tone::Quiet));
        assert_eq!(plan.ahead_head, "Ahead of acme/main");
        assert_eq!(plan.empty, None);
    }

    #[test]
    fn a_fork_past_twenty_gets_a_broken_bar() {
        let mut repos = forks_open();
        let ctx = context();
        let mut screen = Screen::default();
        frame(&ctx, [1440.0, 900.0], &mut repos, &mut screen, Vec::new());
        let (shapes, ..) = frame(&ctx, [1440.0, 900.0], &mut repos, &mut screen, Vec::new());
        let plan = plan_at(&ctx, &repos, [1440.0, 900.0]);
        let bars = |owner: &str| -> Vec<(f32, f32)> {
            let place = row_rect(&plan, 0.0, owner).unwrap();
            let left = place.left() + plan.columns.ahead.left;
            shapes
                .iter()
                .filter_map(|shape| match shape {
                    Shape::Rect(rect)
                        if (rect.rect.height() - theme::RULE_BAR).abs() < 1e-3
                            && place.contains_rect(rect.rect)
                            && rect.fill == theme::palette(Mode::Light).on_glass =>
                    {
                        Some((rect.rect.left() - left, rect.rect.width()))
                    }
                    _ => None,
                })
                .collect()
        };
        // 47 ahead: a long piece, a gap, a short piece, as drawn; 9 ahead: one bar of nine commits.
        assert_eq!(bars("mkoenig"), [(1.0, 140.0), (147.0, 14.0)]);
        assert_eq!(bars("bob"), [(1.0, 72.0)]);
        assert_eq!(bars("a-petrov"), Vec::<(f32, f32)>::new());
        let mkoenig = plan.rows.iter().find(|row| row.owner == "mkoenig").unwrap();
        assert!(columns::forward(mkoenig.ahead, plan.columns.room).over);
    }

    #[test]
    fn the_sorted_column_carries_the_arrow() {
        let ctx = context();
        let mut repos = forks_open();
        assert_eq!(plan_at(&ctx, &repos, [1440.0, 900.0]).sorted, Sorted::Ahead);
        repos.set_fork_sort(ForkSort::Newest);
        assert_eq!(plan_at(&ctx, &repos, [1440.0, 900.0]).sorted, Sorted::Newest);
        repos.set_fork_sort(ForkSort::Name);
        assert_eq!(plan_at(&ctx, &repos, [1440.0, 900.0]).sorted, Sorted::Fork);
        // Drawn after the sorted head's words: one arrow, in the Fork column's head.
        let mut screen = Screen::default();
        frame(&ctx, [1440.0, 900.0], &mut repos, &mut screen, Vec::new());
        let (shapes, ..) = frame(&ctx, [1440.0, 900.0], &mut repos, &mut screen, Vec::new());
        let arrow = assets::icon(Icon::ArrowDown).to_string();
        let head = table::head_rect(panel());
        let arrows: Vec<Rect> = shapes
            .iter()
            .filter_map(|shape| match shape {
                Shape::Text(text) if text.galley.text() == arrow => Some(text.galley.rect.translate(text.pos.to_vec2())),
                _ => None,
            })
            .collect();
        assert_eq!(arrows.len(), 1, "{arrows:?}");
        let fork = plan_at(&ctx, &repos, [1440.0, 900.0]).columns.fork;
        assert!(head.contains(arrows[0].center()) && arrows[0].center().x < head.left() + fork.right(), "{arrows:?}");
    }

    /// A fetched fork of api by `owner` with one branch and nothing of its own.
    fn fork(owner: &str) -> ForkInfo {
        ForkInfo {
            owner: owner.to_owned(),
            name: "api".to_owned(),
            branches: 1,
            pulls: 0,
            ahead: Some(0),
            date: 1_700_000_000,
            folder: false,
            gone: false,
        }
    }

    /// A held core with `count` made-up forks of api open, the first highlighted.
    fn many(count: usize) -> Repos {
        let mut repos = crate::demo::repos();
        let forks = (0..count)
            .map(|index| ForkInfo { date: 1_700_000_000 - i64::try_from(index).unwrap() * 86_400, ..fork(&format!("owner-{index:03}")) })
            .collect();
        repos.hold_forks("api", ForkList { original: "acme/api".to_owned(), forks, ..ForkList::default() });
        repos.clear_marks();
        repos.pick("api");
        repos.open_forks_plain();
        repos
    }

    #[test]
    fn two_hundred_forks_scroll_and_the_highlight_stays_in_view() {
        let size = [960.0, 600.0];
        let mut repos = many(200);
        let ctx = context();
        let mut screen = Screen::default();
        let panel = layout_at(size).panel;
        let body = table::body_rect(panel);
        let in_view = |repos: &Repos, screen: &Screen| {
            let plan = plan_at(&ctx, repos, size);
            let owner = view(repos).chosen().unwrap().owner.clone();
            body.contains_rect(row_rect(&plan, screen.scroll(), &owner).unwrap())
        };
        frame(&ctx, size, &mut repos, &mut screen, Vec::new());
        assert!(in_view(&repos, &screen));
        for (moved, owner) in [(150, "owner-150"), (49, "owner-199"), (-120, "owner-079"), (-79, "owner-000")] {
            repos.move_fork(moved);
            frame(&ctx, size, &mut repos, &mut screen, Vec::new());
            assert_eq!(view(&repos).chosen().unwrap().owner, owner);
            assert!(in_view(&repos, &screen), "{owner} out of view at {}", screen.scroll());
        }
        // The wheel moves the rows, held to the end.
        frame(&ctx, size, &mut repos, &mut screen, vec![Event::PointerMoved(body.center())]);
        for _ in 0..30 {
            frame(&ctx, size, &mut repos, &mut screen, vec![crate::dialogs::testing::wheel(-1.0e6)]);
        }
        for _ in 0..30 {
            frame(&ctx, size, &mut repos, &mut screen, Vec::new());
        }
        assert!((screen.scroll() - (200.0 * ROW_HEIGHT - body.height())).abs() < 1e-3, "{}", screen.scroll());
        // A click on a row highlights it, and nothing else.
        let plan = plan_at(&ctx, &repos, size);
        let last = row_rect(&plan, screen.scroll(), "owner-199").unwrap();
        let mut asked = Vec::new();
        for events in click(last.center()) {
            asked.extend(frame(&ctx, size, &mut repos, &mut screen, events).2);
        }
        assert_eq!(asked, [Command::Pick("owner-199".to_owned())]);
        apply_all(asked, &mut repos);
        assert_eq!(view(&repos).chosen().unwrap().owner, "owner-199");
        assert!(in_view(&repos, &screen));
    }

    /// What a case does to the overview, and whether the panel then says an error.
    type Case = (fn(&mut ForksView), bool);

    #[test]
    fn an_error_or_an_empty_list_is_said_in_the_cores_words() {
        let ctx = context();
        let cases: [Case; 4] = [
            (|view| view.forks.clear(), false),
            (|view| view.loading = true, false),
            (|view| view.error = Some("no folder".to_owned()), true),
            (|view| view.filter = "nobody".to_owned(), false),
        ];
        for (set, error) in cases {
            let mut repos = forks_open();
            let view = repos.forks.as_mut().unwrap();
            set(view);
            if error || view.loading {
                view.forks.clear();
            }
            let said = view.empty_message().unwrap();
            let plan = plan_at(&ctx, &repos, [1440.0, 900.0]);
            let detail = error.then(|| "No folder".to_owned());
            assert_eq!(plan.empty, Some(Empty { text: said.trim().to_owned(), error, detail: detail.clone() }));
            let mut screen = Screen::default();
            frame(&ctx, [1440.0, 900.0], &mut repos, &mut screen, Vec::new());
            let (shapes, ..) = frame(&ctx, [1440.0, 900.0], &mut repos, &mut screen, Vec::new());
            let palette = theme::palette(Mode::Light);
            let drawn: Vec<(String, Color32)> = shapes
                .iter()
                .filter_map(|shape| match shape {
                    Shape::Text(text) if panel().contains(text.pos) => Some((text.galley.text().to_owned(), text.fallback_color)),
                    _ => None,
                })
                .collect();
            let mut wanted = vec![(said.trim().to_owned(), if error { palette.danger } else { palette.quiet })];
            // The error's own words under the core's sentence, quiet: the sentence names no detail.
            wanted.extend(detail.map(|detail| (detail, palette.quiet)));
            assert_eq!(drawn, wanted, "no head row, the core's words");
        }
    }

    #[test]
    fn the_status_bar_counts_the_forks() {
        let repos = forks_open();
        let said = status(&repos).unwrap();
        assert_eq!(said.text, "13 forks. 6 have changes and a folder. 1 is gone from GitHub. 27 branches and 9 pull requests are saved.");
        assert_eq!(said.text, view(&repos).summary());
        let dest = view(&repos).dest.display().to_string();
        assert!(dest.ends_with("api-fork"), "{dest}");
        assert_eq!(said.notes, [(Icon::Folder, dest), (Icon::Clock, "Fetched 25 Nov 2026".to_owned())]);
        assert!(!said.error && said.keep_text);
        assert_eq!(said.path, Some(0));
        // Without a fetch date or a folder, no note.
        assert_eq!(status(&many(2)).unwrap().notes.len(), 0);
        // A narrow bar: the fetched day gives way first, then the folder; never the sentence.
        let words = [300.0, 110.0];
        let note = theme::STATUS_GAP + theme::STATUS_ICON + theme::STATUS_ICON_GAP;
        assert_eq!(shell::notes_fit(1200.0, 600.0, &words, Some(0)), [Some(300.0), Some(110.0)]);
        assert_eq!(shell::notes_fit(600.0 + 2.0 * note + 400.0, 600.0, &words, Some(0)), [Some(300.0), None]);
        assert_eq!(shell::notes_fit(600.0 + note + 200.0, 600.0, &words, Some(0)), [Some(200.0), None], "the folder is cut from its left");
        assert_eq!(shell::notes_fit(600.0 + note + 100.0, 600.0, &words, Some(0)), [None, None]);
        assert_eq!(shell::notes_fit(100.0, 600.0, &words, Some(0)), [None, None]);
        assert_eq!(status(&crate::demo::repos()), None, "no forks, no words of theirs");
    }

    #[test]
    fn the_status_bar_says_what_the_core_said_then_the_forks_again() {
        let mut repos = forks_open();
        repos.update_shown_forks();
        let said = status(&repos).unwrap();
        assert_eq!((said.text.as_str(), said.error), (HELD, false), "the demo's refusal is heard");
        assert_eq!(said.notes.len(), 2, "the notes stay");
        repos.move_fork(1);
        assert_eq!(status(&repos).unwrap().text, view(&repos).summary(), "the highlight moved: the forks' sentence again");
        // An error of a read is on the status bar, in the danger colour, until a read goes well; its rows went.
        let generation = repos.forks_generation;
        repos.on_msg(Msg::Forks { generation, result: Err("the folder of the forks could not be read".to_owned()) });
        let said = status(&repos).unwrap();
        assert_eq!((said.text.as_str(), said.error), ("The folder of the forks could not be read", true));
        assert_eq!(view(&repos).rows().len(), 0, "the old rows stayed");
        repos.load_forks();
        assert_eq!(status(&repos).unwrap().text, view(&repos).summary(), "read again, and well");
        assert!(!status(&repos).unwrap().error);
    }

    #[test]
    fn a_title_or_a_folder_the_core_cannot_name_leaves_no_gap() {
        let mut repos = forks_open();
        for original in ["", "acme/", " "] {
            original.clone_into(&mut repos.forks.as_mut().unwrap().original);
            assert_eq!(forks_of(view(&repos)), "Forks of api", "{original:?}");
        }
        repos.forks.as_mut().unwrap().dest = std::path::PathBuf::new();
        let said = status(&repos).unwrap();
        assert_eq!(said.notes, [(Icon::Clock, "Fetched 25 Nov 2026".to_owned())], "no folder icon without its words");
        assert_eq!(said.path, None);
    }

    #[test]
    fn the_forks_of_another_repository_start_afresh() {
        let size = [960.0, 600.0];
        let mut repos = many(200);
        // The same owners for web.
        let forks = view(&repos).forks.clone();
        repos.hold_forks("web", ForkList { original: "acme/web".to_owned(), forks, ..ForkList::default() });
        let ctx = context();
        let mut screen = Screen::default();
        let body = table::body_rect(layout_at(size).panel);
        repos.pick_fork("owner-150");
        frame(&ctx, size, &mut repos, &mut screen, Vec::new());
        assert!(screen.scroll() > 0.0, "owner-150 was followed");
        // Wheeled back to the top: owner-150 is out of view now, and stays highlighted.
        frame(&ctx, size, &mut repos, &mut screen, vec![Event::PointerMoved(body.center())]);
        for events in std::iter::repeat_n(vec![crate::dialogs::testing::wheel(1.0e6)], 30).chain(std::iter::repeat_n(Vec::new(), 30)) {
            frame(&ctx, size, &mut repos, &mut screen, events);
        }
        assert_eq!(screen.scroll(), 0.0);
        // The pointer leaves the panel, so what is left of the wheel's smoothing moves nothing after.
        frame(&ctx, size, &mut repos, &mut screen, vec![Event::PointerMoved(Pos2::ZERO)]);
        // Back, then the forks of web, the same owner highlighted: they start at the top and follow it into view.
        repos.close_forks();
        repos.pick("web");
        repos.open_forks_plain();
        repos.pick_fork("owner-150");
        assert_eq!(view(&repos).repo, "web");
        frame(&ctx, size, &mut repos, &mut screen, Vec::new());
        let plan = plan_at(&ctx, &repos, size);
        assert!(body.contains_rect(row_rect(&plan, screen.scroll(), "owner-150").unwrap()), "web's highlight is not in view at {}", screen.scroll());
    }

    #[test]
    fn the_screen_starts_at_the_top_when_the_same_forks_open_again() {
        let mut win = Win::new(Session::demo(many(200)));
        win.size = [960.0, 600.0];
        win.frame(Vec::new());
        win.key(Key::End, None);
        assert_eq!(win.chosen().as_deref(), Some("owner-199"));
        assert!(win.pages.forks_screen().scroll() > 0.0, "the last fork was followed");
        win.click(win.pages_layout().toggle.center());
        assert!(win.repos().forks.is_none(), "back closed nothing");
        assert_eq!(win.pages.forks_screen().scroll(), 0.0, "what the screen kept is gone with the forks");
        win.repos_mut().pick("api");
        win.repos_mut().open_forks_plain();
        win.repos_mut().pick_fork("owner-000");
        win.frame(Vec::new());
        assert_eq!(win.pages.forks_screen().scroll(), 0.0, "the same forks again, at the top");
    }

    impl Win {
        pub(crate) fn pages_layout(&self) -> Layout {
            shell::layout(vec2(self.size[0], self.size[1]), true, true)
        }

        /// The place of the "…" of the Repositories table's row `key` in the last frame, while the table shows.
        pub(crate) fn dots(&self, key: &str) -> Rect {
            let lines = crate::repos_view::lines(self.repos());
            let scroll = self.pages.repos_screen().scroll();
            crate::table::dots_rect(self.pages_layout().panel, &lines, scroll, key).unwrap_or_else(|| panic!("no row {key} in view"))
        }
    }

    #[test]
    fn a_restarted_win_keeps_the_motion_switch_as_the_test_set_it() {
        let mut win = Win::demo();
        win.restart(Session::demo(forks_open()));
        assert!(!crate::motion::on(&win.ctx), "motion stays off over a restart");
        crate::motion::set_on(&win.ctx, true);
        win.restart(Session::demo(forks_open()));
        assert!(crate::motion::on(&win.ctx), "and on, when the test turned it on");
    }

    #[test]
    fn the_filter_narrows_the_forks_and_esc_clears_it_before_going_back() {
        let mut win = Win::demo();
        assert_eq!(win.control(FILTER_HINT).width(), theme::FIELD_WIDTH, "the drawing's field");
        assert!(win.drew(FILTER_HINT), "the hint shows while the filter is empty");
        win.letter('/');
        assert!(win.typing(), "/ puts the keyboard in the filter");
        for typed in "lin".chars() {
            win.frame(vec![Event::Text(typed.to_string())]);
        }
        win.frame(Vec::new());
        assert_eq!(win.view().filter, "lin");
        assert_eq!(win.plan().rows.iter().map(|row| row.owner.as_str()).collect::<Vec<_>>(), ["lin-wei"]);
        // Esc in the field with text: the text goes, the keyboard stays.
        win.key(Key::Escape, None);
        assert_eq!(win.view().filter, "");
        assert!(win.typing() && win.repos().forks.is_some());
        win.frame(vec![Event::Text("zz".to_owned())]);
        win.frame(Vec::new());
        assert_eq!(win.plan().rows.len(), 0);
        assert!(win.drew(win.view().empty_message().unwrap().trim()), "the core's words for no match");
        win.key(Key::Escape, None);
        assert_eq!((win.view().filter.as_str(), win.typing()), ("", true));
        // Esc with no text leaves the field; the next goes back.
        win.key(Key::Escape, None);
        assert!(!win.typing() && win.repos().forks.is_some(), "the first Esc on an empty field only leaves it");
        // Enter leaves the field and keeps the filter; Esc then clears it without the keyboard, the next goes back.
        win.letter('/');
        win.frame(vec![Event::Text("bob".to_owned())]);
        win.key(Key::Enter, None);
        assert!(!win.typing());
        assert_eq!(win.view().filter, "bob");
        assert_eq!(win.repos().fork_notice(), None, "Enter in the field opened nothing");
        win.key(Key::Escape, None);
        assert_eq!(win.view().filter, "", "Esc cleared the filter first");
        assert!(win.repos().forks.is_some());
        // Down in the field gives the keyboard to the table; the highlight stays.
        win.letter('/');
        let chosen = win.chosen();
        win.key(Key::ArrowDown, None);
        assert!(!win.typing());
        assert_eq!(win.chosen(), chosen, "the Down that left the field moved nothing");
        win.key(Key::Escape, None);
        assert!(win.repos().forks.is_none(), "Esc with no filter goes back");
        win.frame(Vec::new());
        assert!(!win.typing(), "the filter's keyboard did not stay behind");
        // Backspace goes back too.
        win.repos_mut().pick("api");
        win.repos_mut().open_forks_plain();
        win.frame(Vec::new());
        win.key(Key::Backspace, None);
        assert!(win.repos().forks.is_none());
    }

    #[test]
    fn letters_typed_into_the_fork_filter_only_type() {
        let mut win = Win::demo();
        let reads = devassist_core::sys::disk_reads_here();
        win.letter('/');
        let stamp = win.repos().status_stamp();
        let before = (win.view().sort, win.view().changed_only, win.view().selected.clone());
        let letters = "urscgolfnaq jkUL/";
        for typed in letters.chars() {
            win.letter(typed);
        }
        assert_eq!(win.view().filter, letters, "every letter typed");
        assert_eq!((win.view().sort, win.view().changed_only, win.view().selected.clone()), before);
        assert_eq!(win.repos().status_stamp(), stamp, "nothing said: nothing asked");
        assert!(win.repos().forks.is_some() && win.repos().mode == CoreMode::List && win.repos().job.is_none());
        assert_eq!(devassist_core::sys::disk_reads_here(), reads);
    }

    #[test]
    fn with_changes_shows_only_forks_with_a_folder_and_says_how_many() {
        let mut win = Win::demo();
        win.size = [960.0, 600.0];
        win.frame(Vec::new());
        for words in ["All", "13", "With changes", "6"] {
            assert!(win.drew(words), "{words} is not drawn");
        }
        let lit = theme::palette(Mode::Light).selection;
        let all = win.control(ALL);
        let changes = win.control(WITH_CHANGES);
        let filled = |win: &Win, place: Rect| win.fills.iter().any(|(rect, fill)| *fill == lit && place.expand(0.5).contains_rect(*rect));
        assert!(filled(&win, all) && !filled(&win, changes), "All is the chosen one");
        // Scrolled down to the last fork, then the segment: only the forks with a folder, from the top.
        win.key(Key::End, None);
        assert!(win.pages.forks_screen().scroll() > 0.0);
        win.press(WITH_CHANGES);
        assert!(win.view().changed_only);
        assert!(win.plan().rows.iter().all(|row| row.folder) && win.plan().rows.len() == 6);
        assert_eq!(win.pages.forks_screen().scroll(), 0.0, "the list starts at the top");
        assert!(filled(&win, win.control(WITH_CHANGES)) && !filled(&win, win.control(ALL)));
        // c switches back, and again.
        win.letter('c');
        assert!(!win.view().changed_only);
        win.letter('C');
        assert!(win.view().changed_only);
        win.press(ALL);
        assert!(!win.view().changed_only);
    }

    #[test]
    fn the_sort_capsule_names_the_sort_and_cycles_it() {
        let mut win = Win::demo();
        assert!(win.drew("Most changes first"));
        win.press("Most changes first");
        assert_eq!(win.view().sort, ForkSort::Newest);
        assert!(win.drew("Newest commit first") && !win.drew("Most changes first"));
        win.letter('s');
        assert_eq!(win.view().sort, ForkSort::Name);
        assert!(win.drew("By name"));
        win.letter('S');
        assert_eq!(win.view().sort, ForkSort::Changed);
        // In the smallest window the app allows, every control keeps its words and none lies over another.
        win.size = [960.0, 600.0];
        for sort in [ForkSort::Changed, ForkSort::Newest, ForkSort::Name] {
            win.repos_mut().set_fork_sort(sort);
            win.frame(Vec::new());
            let toolbar = win.pages_layout().toolbar;
            let [field, segments, sort_place] = [FILTER_HINT, ALL, &widgets::capitalised(sort.label())].map(|words| win.control(words));
            assert!(field.right() + theme::TOOLBAR_GAP <= segments.left() + 1e-3, "{sort:?}");
            assert!(sort_place.left() >= win.control(WITH_CHANGES).right(), "{sort:?}");
            assert!(toolbar.contains_rect(sort_place) && (sort_place.right() - toolbar.right()).abs() < 1e-3, "{sort:?}");
            assert!(field.width() >= theme::FIELD_MIN_WIDTH, "{sort:?}");
        }
    }

    #[test]
    fn the_toolbar_gives_way_without_overlapping() {
        // The field narrows first, then the sort shows its icon alone; nothing leaves the toolbar or overlaps.
        let toolbar = Rect::from_min_size(pos2(280.0, 60.0), vec2(700.0, 36.0));
        let at = |width: f32| toolbar_places(Rect::from_min_size(toolbar.min, vec2(width, 36.0)), 200.0, [180.0, 36.0]);
        let (field, segments, sort, compact) = at(700.0);
        assert_eq!((field.width(), segments.width(), sort.width(), compact), (theme::FIELD_WIDTH, 200.0, 180.0, false));
        assert_eq!(sort.right(), toolbar.left() + 700.0);
        let (field, _, sort, compact) = at(620.0);
        assert!(!compact && field.width() < theme::FIELD_WIDTH && field.width() >= theme::FIELD_MIN_WIDTH && (sort.width() - 180.0).abs() < 1e-3);
        let (field, segments, sort, compact) = at(500.0);
        assert!(compact && (sort.width() - 36.0).abs() < 1e-3 && field.right() + theme::TOOLBAR_GAP <= segments.left() + 1e-3);
        for width in (200_u16..800).step_by(5) {
            let width = f32::from(width);
            let (field, segments, sort, _) = at(width);
            let room = Rect::from_min_size(toolbar.min, vec2(width, 36.0));
            for rect in [field, segments, sort] {
                assert!(room.expand(1e-3).contains_rect(rect), "{width}: {rect:?}");
            }
            assert!(field.right() <= segments.left() && segments.right() <= sort.left() + 1e-3, "{width}");
        }
    }

    #[test]
    fn keys_move_open_fetch_and_read_again_once_per_press() {
        let mut win = Win::demo();
        let reads = devassist_core::sys::disk_reads_here();
        let order: Vec<String> = win.view().rows().iter().map(|fork| fork.owner.clone()).collect();
        assert_eq!(win.chosen().as_deref(), Some("bob"));
        // Movement repeats while held.
        win.frame(vec![key_event(Key::ArrowDown, true, false, Modifiers::NONE)]);
        win.frame(vec![key_event(Key::ArrowDown, true, true, Modifiers::NONE)]);
        win.frame(vec![key_event(Key::ArrowDown, false, false, Modifiers::NONE)]);
        assert_eq!(win.chosen(), Some(order[4].clone()), "two down from bob");
        win.letter('k');
        win.letter('j');
        win.letter('j');
        assert_eq!(win.chosen(), Some(order[5].clone()));
        win.key(Key::Home, None);
        assert_eq!(win.chosen(), Some(order[0].clone()));
        win.key(Key::PageDown, None);
        assert_eq!(win.chosen(), Some(order[10].clone()));
        win.key(Key::End, None);
        assert_eq!(win.chosen(), order.last().cloned());
        win.key(Key::PageUp, None);
        assert_eq!(win.chosen(), Some(order[2].clone()));
        // Each acting key acts once, held or not: the held demo says its words once per press.
        let presses: [(Key, Option<&str>); 6] =
            [(Key::Enter, None), (Key::O, Some("o")), (Key::G, Some("g")), (Key::U, Some("u")), (Key::O, Some("O")), (Key::U, Some("U"))];
        for (key, text) in presses {
            let stamp = win.repos().status_stamp();
            let mut down = vec![key_event(key, true, false, Modifiers::NONE)];
            down.extend(text.map(|text| Event::Text(text.to_owned())));
            let mut held = vec![key_event(key, true, true, Modifiers::NONE)];
            held.extend(text.map(|text| Event::Text(text.to_owned())));
            win.frame(down);
            win.frame(held.clone());
            win.frame(held);
            win.frame(vec![key_event(key, false, false, Modifiers::NONE)]);
            assert_eq!(win.repos().status_stamp(), stamp + 1, "{key:?} {text:?} did not act once");
            assert_eq!(win.status(), (HELD.to_owned(), theme::palette(Mode::Light).quiet), "{key:?}: the demo's words on the status bar");
        }
        assert!(win.repos().job.is_none() && win.repos().queue.is_empty(), "the demo ran nothing");
        // Read again, by r and F5: the forks' sentence again, and the highlight stays.
        let chosen = win.chosen();
        win.letter('r');
        assert_eq!(win.status().0, win.view().summary());
        win.repos_mut().update_shown_forks();
        win.key(Key::F5, None);
        assert_eq!(win.status().0, win.view().summary());
        assert_eq!(win.chosen(), chosen);
        // Sort, segment: once per press.
        win.frame(vec![key_event(Key::S, true, false, Modifiers::NONE), Event::Text("s".to_owned())]);
        win.frame(vec![key_event(Key::S, true, true, Modifiers::NONE), Event::Text("s".to_owned())]);
        win.frame(vec![key_event(Key::S, false, false, Modifiers::NONE)]);
        assert_eq!(win.view().sort, ForkSort::Newest, "s acted once");
        // With Ctrl, Alt or Cmd held, a letter is no key here.
        let stamp = win.repos().status_stamp();
        for modifiers in [Modifiers::CTRL, Modifiers::ALT, Modifiers::COMMAND] {
            win.frame(vec![key_event(Key::U, true, false, modifiers), Event::Text("u".to_owned())]);
            win.frame(vec![key_event(Key::U, false, false, modifiers)]);
            win.frame(vec![key_event(Key::Enter, true, false, modifiers)]);
            win.frame(vec![key_event(Key::Enter, false, false, modifiers)]);
        }
        assert_eq!(win.repos().status_stamp(), stamp);
        // The table's keys do nothing here, and q and Left do not go back.
        let ticks = win.repos().marked.clone();
        for typed in ['f', 'a', 'i', 'd', 'w', 'm', 'n', 'q', 'p', 't'] {
            win.letter(typed);
        }
        win.key(Key::Space, Some(" "));
        win.key(Key::ArrowLeft, None);
        win.key(Key::ArrowRight, None);
        win.key(Key::Delete, None);
        win.frame(vec![key_event(Key::A, true, false, Modifiers::COMMAND)]);
        win.frame(vec![key_event(Key::A, false, false, Modifiers::COMMAND)]);
        assert!(win.repos().forks.is_some() && win.repos().mode == CoreMode::List, "a table's key went on");
        assert!(!overlay::is_open(&win.ctx), "a table's key opened something");
        assert_eq!((win.repos().marked.clone(), win.repos().status_stamp()), (ticks, stamp));
        assert_eq!(devassist_core::sys::disk_reads_here(), reads, "the demo read the disk");
    }

    #[test]
    fn no_key_or_press_acts_under_an_overlay() {
        // A run's progress dialog over the forks: its keys are its own, and the Esc that hides it goes no further.
        let mut win = Win::demo();
        win.repos_mut().job = Some(crate::dialogs::testing::run(&["api"], 1));
        win.repos_mut().show_job();
        win.frame(Vec::new());
        win.frame(Vec::new());
        assert!(overlay::is_open(&win.ctx), "the dialog is not open");
        let (sort, chosen) = (win.view().sort, win.chosen());
        win.letter('s');
        win.letter('j');
        win.key(Key::End, None);
        let at = win.control(ALL).center();
        win.click(win.control(WITH_CHANGES).center());
        assert_eq!((win.view().sort, win.chosen(), win.view().changed_only), (sort, chosen.clone(), false));
        win.key(Key::Escape, None);
        win.frame(Vec::new());
        assert!(!overlay::is_open(&win.ctx), "Esc did not hide the dialog");
        assert!(win.repos().forks.is_some(), "the Esc that hid the dialog went back too");
        assert_eq!(win.chosen(), chosen);
        // Then the screen has the keyboard again.
        win.click(at);
        win.letter('s');
        assert_ne!(win.view().sort, sort);
    }

    #[test]
    fn a_fork_without_a_folder_has_no_folder_button_and_enter_says_why() {
        // The count of programs made ready is the whole process's: the tests that run git take turns with this one.
        let _live = crate::session::tests::live_git();
        // A core that is not held: what it is asked of a fork without a folder or a gone one is a refusal in its
        // words, and nothing is opened. (Nothing here asks it to open a fork that could be opened.)
        let mut repos = Repos::empty(testing::test_settings());
        let forks = vec![ForkInfo { folder: true, ahead: Some(3), ..fork("bob") }, fork("cy"), ForkInfo { gone: true, ahead: None, ..fork("dee") }];
        testing::open_forks_of(&mut repos, "api", ForkList { original: "acme/api".to_owned(), forks, ..ForkList::default() });
        let mut win = Win::new(Session::Live(Box::new(repos)));
        let programs = devassist_core::sys::reached(devassist_core::sys::Reach::Program);
        let [folder, github] = win.buttons("bob");
        assert!(folder.is_some() && github.is_some(), "a fork with a folder on GitHub has both");
        assert_eq!(win.buttons("cy").map(|button| button.is_some()), [false, true], "no folder, no folder button");
        assert_eq!(win.buttons("dee").map(|button| button.is_some()), [false, false], "gone, and no folder");
        win.repos_mut().pick_fork("cy");
        win.frame(Vec::new());
        win.key(Key::Enter, None);
        let danger = theme::palette(Mode::Light).danger;
        assert_eq!(win.status(), ("cy has no commits of its own, so it has no folder. g opens it on GitHub.".to_owned(), danger));
        // The same from the top row's button.
        win.letter('j');
        assert_eq!(win.status().0, win.view().summary(), "the highlight moved: the forks' sentence again");
        win.repos_mut().pick_fork("cy");
        win.press(OPEN_THE_FOLDER);
        assert_eq!(win.status().0, "cy has no commits of its own, so it has no folder. g opens it on GitHub.");
        // A gone fork's GitHub page is not asked for: its row has no button, and g says why.
        win.repos_mut().pick_fork("dee");
        win.letter('g');
        assert_eq!(win.status(), ("dee/api is no longer on GitHub.".to_owned(), danger));
        assert!(win.repos().job.is_none());
        assert_eq!(devassist_core::sys::reached(devassist_core::sys::Reach::Program) - programs, 0, "a program was made ready");
    }

    #[test]
    fn a_gone_fork_has_no_github_button() {
        let mut win = Win::demo();
        let reads = devassist_core::sys::disk_reads_here();
        assert_eq!(win.buttons("old-contrib").map(|button| button.is_some()), [false, false]);
        assert_eq!(win.buttons("a-petrov").map(|button| button.is_some()), [false, true]);
        assert_eq!(win.buttons("mkoenig").map(|button| button.is_some()), [true, true]);
        // In the 72 points kept for them, the folder's first.
        let [folder, github] = win.buttons("mkoenig").map(Option::unwrap);
        let row = win.row("mkoenig");
        let actions = win.plan().columns.actions;
        assert_eq!(folder.left(), row.left() + actions.left);
        assert_eq!(github.left(), folder.right());
        assert!(github.right() <= row.left() + actions.right());
        // Their names on hover.
        win.rest(folder.center());
        assert!(win.drew(OPEN_THE_FOLDER), "no hover text on the folder button");
        win.rest(github.center());
        assert!(win.drew(OPEN_ON_GITHUB), "no hover text on the GitHub button");
        // A row's button acts on its row: the fork is highlighted, then the demo's words.
        let stamp = win.repos().status_stamp();
        let github = win.buttons("a-petrov")[1].unwrap();
        win.click(github.center());
        assert_eq!(win.chosen().as_deref(), Some("a-petrov"));
        assert_eq!(win.repos().status_stamp(), stamp + 1);
        assert_eq!(win.status().0, HELD);
        let folder = win.buttons("tessera-labs")[0].unwrap();
        win.click(folder.center());
        assert_eq!(win.chosen().as_deref(), Some("tessera-labs"));
        assert_eq!(win.repos().status_stamp(), stamp + 2);
        assert_eq!(devassist_core::sys::disk_reads_here(), reads);
    }

    #[test]
    fn a_double_click_opens_the_folder_once() {
        let mut win = Win::demo();
        win.step = 0.02;
        let reads = devassist_core::sys::disk_reads_here();
        let stamp = win.repos().status_stamp();
        let row = win.row("mkoenig");
        // Away from its buttons.
        let at = pos2(row.left() + 40.0, row.center().y);
        win.click(at);
        assert_eq!(win.chosen().as_deref(), Some("mkoenig"));
        assert_eq!(win.repos().status_stamp(), stamp, "one click only highlights");
        win.click(at);
        assert_eq!(win.repos().status_stamp(), stamp + 1, "the second click opened it, once");
        assert_eq!(win.status().0, HELD);
        // A third click is no second double click.
        win.click(at);
        assert_eq!(win.repos().status_stamp(), stamp + 1);
        // A click on a row's button, then one on the row beside it: no double click of the row.
        win.step = 1.0;
        win.frame(Vec::new());
        win.step = 0.02;
        let stamp = win.repos().status_stamp();
        let folder = win.buttons("tessera-labs")[0].unwrap();
        win.click(pos2(folder.left() + 2.0, folder.center().y));
        win.click(pos2(folder.left() - 2.0, folder.center().y));
        assert_eq!(win.chosen().as_deref(), Some("tessera-labs"));
        assert_eq!(win.repos().status_stamp(), stamp + 1, "only the button's press acted");
        // A double click on a row's button presses it once.
        win.step = 1.0;
        win.frame(Vec::new());
        win.step = 0.02;
        let stamp = win.repos().status_stamp();
        let folder = win.buttons("bob")[0].unwrap();
        win.click(folder.center());
        win.click(folder.center());
        assert_eq!(win.repos().status_stamp(), stamp + 1, "a double click on a button acts once");
        assert_eq!(devassist_core::sys::disk_reads_here(), reads);
    }

    #[test]
    fn the_top_row_gives_way_before_it_meets_the_title() {
        let ctx = context();
        let repos = forks_open();
        let title = {
            let mut width = 0.0;
            let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1440.0, 900.0))), ..Default::default() };
            ctx.run_ui(input, |ui| width = widgets::width(ui.painter(), "Forks of api", &shell::title_font())).drop_without_applying_deltas();
            width
        };
        let mut seen = Vec::new();
        for width in (400..=2000).step_by(4) {
            for sidebar in [true, false] {
                #[expect(clippy::cast_precision_loss, reason = "window widths of a few thousand points")]
                let size = vec2(width as f32, 900.0);
                let layout = shell::layout(size, sidebar, true);
                let mut planned = None;
                let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)), ..Default::default() };
                ctx.run_ui(input, |ui| planned = Some(plan(view(&repos), &layout, ui.painter()))).drop_without_applying_deltas();
                let planned = planned.unwrap();
                let at = format!("{width} sidebar {sidebar}");
                let Some(top) = planned.top else {
                    assert!(width < 960, "{at}: no top row in a window the app allows");
                    continue;
                };
                assert!(top.actions.left() >= layout.title.left() + title + theme::BAR_GAP - 1e-3, "{at}: over the title");
                assert!(top.main.right() <= layout.captions.left() - theme::BAR_GAP + 1e-3, "{at}: over the window's buttons");
                assert!((top.actions.right() + theme::BAR_GAP - top.main.left()).abs() < 1e-3, "{at}");
                // In the design's window, all the words; in every window the app allows, the main button keeps its own.
                if width >= 1440 {
                    assert_eq!(top.fit, Fit::Full, "{at}");
                }
                if width >= 960 {
                    assert_ne!(top.fit, Fit::Bare, "{at}");
                }
                if !seen.contains(&top.fit) {
                    seen.push(top.fit);
                }
            }
        }
        seen.sort_by_key(|fit| *fit as usize);
        assert_eq!(seen, [Fit::Full, Fit::Compact, Fit::Bare], "a narrow window shows every way the row gives way");
        // Its presses: the demo reads again from its story, and says its words for the rest; icons only keep their
        // words as hover text.
        let mut win = Win::demo();
        let reads = devassist_core::sys::disk_reads_here();
        win.press(OPEN_THE_FOLDER);
        assert_eq!(win.status().0, HELD);
        win.press(READ_AGAIN);
        assert_eq!(win.status().0, win.view().summary());
        win.press(FETCH_THE_FORKS);
        assert_eq!(win.status().0, HELD);
        assert!(win.repos().job.is_none());
        win.size = [700.0, 900.0];
        win.frame(Vec::new());
        assert_eq!(win.plan().top.map(|top| top.fit), Some(Fit::Bare));
        win.rest(win.control(FETCH_THE_FORKS).center());
        assert!(win.drew(FETCH_THE_FORKS), "an icon alone has its words on hover");
        assert_eq!(devassist_core::sys::disk_reads_here(), reads);
    }

    #[test]
    fn nothing_shown_means_nothing_to_act_on() {
        let mut win = Win::demo();
        win.letter('/');
        win.frame(vec![Event::Text("nobody".to_owned())]);
        win.key(Key::Enter, None);
        assert!(win.plan().rows.is_empty() && win.chosen().is_none());
        let stamp = win.repos().status_stamp();
        win.key(Key::Enter, None);
        win.letter('o');
        win.letter('g');
        win.press(OPEN_THE_FOLDER);
        assert_eq!(win.repos().status_stamp(), stamp, "nothing to open, nothing said");
        // With changes and no fork with a folder: the same.
        win.key(Key::Escape, None);
        let mut repos = many(3);
        repos.set_fork_changed_only(true);
        let mut win = Win::new(Session::demo(repos));
        assert_eq!(win.plan().rows.len(), 0);
        let stamp = win.repos().status_stamp();
        win.key(Key::Enter, None);
        win.letter('g');
        assert_eq!(win.repos().status_stamp(), stamp);
        assert!(win.drew(win.view().empty_message().unwrap().trim()));
    }

    #[test]
    fn a_late_read_changes_nothing_after_going_back() {
        let mut win = Win::demo();
        let late = ForkList { original: "acme/api".to_owned(), forks: vec![fork("late")], ..ForkList::default() };
        // A read on its way when the person reads again: its answer is too late, the rows and the highlight stay.
        let first = win.repos().forks_generation;
        win.letter('r');
        win.repos_mut().on_msg(Msg::Forks { generation: first, result: Ok(late.clone()) });
        win.frame(Vec::new());
        assert_eq!(win.plan().rows.len(), 13);
        assert_eq!(win.chosen().as_deref(), Some("bob"));
        // A read on its way when the person goes back: nothing comes back.
        let open = win.repos().forks_generation;
        win.key(Key::Escape, None);
        assert!(win.repos().forks.is_none());
        win.repos_mut().on_msg(Msg::Forks { generation: open, result: Ok(late) });
        win.frame(Vec::new());
        assert!(win.repos().forks.is_none() && win.plan.is_none());
        assert!(win.drew("Repository"), "the table is back");
    }

    #[test]
    fn cut_words_show_all_of_them_on_hover() {
        let mut repos = forks_open();
        let view = repos.forks.as_mut().unwrap();
        let mkoenig = view.forks.iter_mut().find(|fork| fork.owner == "mkoenig").unwrap();
        mkoenig.ahead = Some(4_000_000_000);
        let mut win = Win::new(Session::demo(repos));
        win.size = [960.0, 900.0];
        win.frame(Vec::new());
        let row = win.row("mkoenig");
        let c = win.plan().columns;
        let ahead = "4000000000 ahead".to_owned();
        let words_left = row.left() + c.ahead.left + columns::rule_length(c.room) + RULE_LABEL_GAP;
        assert!(!win.drew(&ahead), "the ahead words are cut at 960");
        win.rest(pos2(words_left + 4.0, row.center().y));
        assert!(win.drew(&ahead), "no hover text with the whole ahead words");
        // The empty panel's sentence and the error's words, cut in a narrow panel, on hover.
        let mut repos = forks_open();
        let view = repos.forks.as_mut().unwrap();
        view.forks.clear();
        let detail = "the folder could not be read because something long and unlikely happened to it on the way ".repeat(4);
        view.error = Some(detail.trim().to_owned());
        let mut win = Win::new(Session::demo(repos));
        let panel = win.pages_layout().panel;
        let shown = win.texts.iter().find(|(words, rect, _)| panel.contains(rect.center()) && words.starts_with("The folder could")).cloned();
        let (said, rect, _) = shown.expect("the error's words are drawn");
        assert!(said.ends_with('…'), "{said}");
        win.rest(rect.center());
        assert!(win.drew(&widgets::capitalised(detail.trim())), "no hover text with the whole error");
    }

    #[test]
    fn a_long_name_cuts_the_title_before_the_main_button_goes() {
        let name = "customer-portal-internationalisation-kit";
        assert_eq!(name.len(), 40);
        let mut repos = forks_open();
        repos.forks.as_mut().unwrap().original = format!("acme/{name}");
        let full = format!("Forks of {name}");
        let mut win = Win::new(Session::demo(repos));
        win.size = [960.0, 600.0];
        win.frame(Vec::new());
        let layout = win.pages_layout();
        let top = win.plan().top.expect("the top row vanished");
        assert!(win.control(FETCH_THE_FORKS).is_positive(), "no main button");
        let (said, at, _) =
            win.texts.iter().find(|(words, at, _)| layout.title.contains(at.center()) && words.starts_with("Forks of")).cloned().expect("no title");
        assert!(said != full && said.ends_with('…'), "the title is not cut: {said}");
        assert!(at.right() + theme::BAR_GAP <= top.actions.left() + 1e-3, "the title meets the capsule: {at:?} {top:?}");
        assert!(top.actions.right() + theme::BAR_GAP <= top.main.left() + 1e-3 && top.main.right() <= layout.captions.left(), "{top:?}");
        // On hover, the whole title.
        win.rest(at.center());
        assert!(win.drew(&full), "no hover text with the whole title");
        // A short name is never cut: the controls give way first, as they did.
        let mut win = Win::demo();
        win.size = [780.0, 600.0];
        win.frame(Vec::new());
        assert!(win.drew("Forks of api"));
    }

    #[test]
    fn backspace_in_the_filter_only_edits_its_text() {
        let mut win = Win::demo();
        win.letter('/');
        win.frame(vec![Event::Text("bob".to_owned())]);
        win.frame(Vec::new());
        assert!(win.typing());
        win.key(Key::Backspace, None);
        assert_eq!(win.view().filter, "bo");
        assert!(win.repos().forks.is_some() && win.typing(), "Backspace in the filter went back");
    }

    #[test]
    fn the_tables_filter_gives_up_the_keyboard_when_the_core_opens_the_forks() {
        let mut win = Win::new(Session::demo(crate::demo::repos()));
        win.letter('/');
        win.frame(vec![Event::Text("ap".to_owned())]);
        win.frame(Vec::new());
        assert_eq!(win.repos().list_filter, "ap", "the table's filter has the keyboard");
        win.repos_mut().set_list_filter("");
        win.repos_mut().clear_marks();
        win.repos_mut().pick("api");
        win.repos_mut().open_forks_plain();
        win.frame(Vec::new());
        win.frame(Vec::new());
        assert!(win.repos().forks.is_some());
        assert!(!win.typing() && win.ctx.memory(|memory| memory.focused().is_none()), "a filter kept the keyboard");
        let sort = win.view().sort;
        win.letter('s');
        win.frame(vec![Event::Text("zz".to_owned())]);
        assert_eq!(win.repos().list_filter, "", "the table's filter got keys while the forks show");
        assert_ne!(win.view().sort, sort, "the forks did not get s");
    }

    #[test]
    fn l_with_no_run_says_the_cores_notice() {
        let mut win = Win::demo();
        assert!(win.repos().job.is_none());
        win.letter('l');
        assert_eq!(win.status().0, "Nothing has been updated or cloned yet.");
        assert!(!overlay::is_open(&win.ctx));
    }

    /// Whether the progress dialog is open over the screen.
    fn dialog_open(win: &Win) -> bool {
        dialogs::which(win.repos()) == Some(dialogs::Which::Progress) && overlay::is_open(&win.ctx)
    }

    #[test]
    fn hide_returns_to_the_forks_and_l_shows_the_run_again() {
        use devassist_core::repos::forklines;
        let mut win = Win::demo();
        let into = view(win.repos()).dest.clone();
        let lines = [forklines::total(38, &into), forklines::fetching(24, 38)];
        testing::fork_job(win.repos_mut(), "api", &[(lines[0].as_str(), false), (lines[1].as_str(), true)]);
        win.frame(Vec::new());
        win.frame(Vec::new());
        assert!(dialog_open(&win), "the fetch's dialog did not open over the forks");
        assert!(win.drew("24 of 38 forks, 8 at a time"));
        let (chosen, stamp) = (win.chosen(), win.repos().status_stamp());
        // Enter presses Hide, which has the focus; the forks under it open nothing.
        win.key(Key::Enter, None);
        win.frame(Vec::new());
        assert!(!dialog_open(&win) && win.repos().job.as_ref().is_some_and(devassist_core::task::job::Job::running), "Hide did not hide it");
        assert!(win.repos().forks.is_some(), "the forks went with the dialog");
        assert_eq!((win.chosen(), win.repos().status_stamp()), (chosen, stamp), "the Enter that hid the dialog acted on the forks");
        // `l` on the forks shows the run again, with its count.
        win.letter('l');
        win.frame(Vec::new());
        assert!(dialog_open(&win), "l did not show the run again");
        assert!(win.drew("24 of 38 forks, 8 at a time"));
        // Esc hides it again, and goes no further: the forks stay.
        win.key(Key::Escape, None);
        win.frame(Vec::new());
        assert!(!dialog_open(&win) && win.repos().forks.is_some());
    }

    #[test]
    fn a_click_on_the_status_bar_shows_a_hidden_run_again() {
        use devassist_core::repos::forklines;
        // With no run, a click there does nothing and says nothing.
        let mut win = Win::demo();
        let bar = win.pages_layout().status.center();
        let stamp = win.repos().status_stamp();
        win.click(bar);
        assert!(!dialog_open(&win) && win.repos().status_stamp() == stamp, "a click on the status bar without a run did something");
        // A fetch hidden by Hide (Enter, which has the focus): the click shows it again, as on the table, and the
        // forks stay under it.
        let into = view(win.repos()).dest.clone();
        let lines = [forklines::total(38, &into), forklines::fetching(24, 38)];
        testing::fork_job(win.repos_mut(), "api", &[(lines[0].as_str(), false), (lines[1].as_str(), true)]);
        win.frame(Vec::new());
        win.frame(Vec::new());
        win.key(Key::Enter, None);
        win.frame(Vec::new());
        assert!(!dialog_open(&win), "Hide did not hide the fetch");
        win.step = 1.0;
        win.frame(Vec::new());
        win.step = 0.1;
        win.click(bar);
        win.frame(Vec::new());
        assert!(dialog_open(&win) && win.drew("24 of 38 forks, 8 at a time"), "the click did not show the fetch again");
        assert!(win.repos().forks.is_some(), "the forks went");
    }

    #[test]
    fn the_forks_are_read_again_when_the_fetch_ends() {
        use crate::dialogs::testing::{Temp, git};
        use devassist_core::config::Settings;
        let _live = crate::session::tests::live_git();
        let root = Temp(std::env::temp_dir().join(format!("devassist-gui-forks-fetch-{}", std::process::id())));
        let _ = std::fs::remove_dir_all(&root.0);
        std::fs::create_dir_all(&root.0).unwrap();
        let commit = |dir: &std::path::Path, name: &str| {
            std::fs::write(dir.join(name), name).unwrap();
            git(dir, &["add", name]);
            git(dir, &["commit", "-q", "-m", name]);
        };
        // The original "on GitHub", two forks with commits of their own, and the checkout of the original.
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
        // Its origin names GitHub, for the core to know the original; git is sent to the folder instead.
        let github = "https://github.com/ada/api.git";
        git(&api, &["remote", "set-url", "origin", github]);
        git(&api, &["config", &format!("url.{}.insteadOf", ada.display().to_string().replace('\\', "/")), github]);
        // The collection as an earlier fetch left it: bob alone.
        let original = ("ada".to_owned(), "api".to_owned());
        let source =
            |owner: &str| devassist_core::repos::gitops::ForkSource { owner: owner.to_owned(), name: "api".to_owned(), stamp: String::new() };
        let url_of = |owner: &str, _: &str| root.0.join(owner).display().to_string();
        let dest = root.0.join("api-fork");
        // A window another test closed asked its git to stop: that ask is not this test's (the core's runs clear it too).
        devassist_core::sys::process::clear_cancel();
        devassist_core::repos::gitops::save_forks(&api, &dest, &original, &[source("bob")], &url_of, None, |_, _| {}).unwrap();

        let settings = Settings {
            owners_explicit: true,
            update_check: false,
            update_check_now: false,
            ..Settings::for_folder(vec![api.clone()], root.0.join("devassist.toml"))
        };
        let mut repos = Repos::new(settings);
        testing::hold_github(&mut repos);
        testing::local_forks(&mut repos, &[("ada", &ada), ("bob", &root.0.join("bob")), ("eve", &root.0.join("eve"))]);
        let mut win = Win::new(Session::Live(Box::new(repos)));
        let wait = |win: &mut Win, what: &str, done: &dyn Fn(&Win) -> bool| {
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(180);
            while !done(win) {
                assert!(std::time::Instant::now() < deadline, "still not {what}");
                win.session.tick();
                win.frame(Vec::new());
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
        };
        wait(&mut win, "read", &|win| !win.repos().waiting() && win.repos().installed.len() == 1);
        win.repos_mut().pick("api");
        win.repos_mut().open_forks_plain();
        wait(&mut win, "the forks read", &|win| win.repos().forks.as_ref().is_some_and(|view| !view.loading));
        let owners = |win: &Win| win.plan().rows.iter().map(|row| row.owner.clone()).collect::<Vec<_>>();
        assert_eq!(owners(&win), ["bob"]);

        // Fetch the forks: the dialog counts them, and the rows are read again when the run ends.
        win.press(FETCH_THE_FORKS);
        wait(&mut win, "ended", &|win| win.repos().job.as_ref().is_some_and(|job| !job.running()) && !win.repos().busy);
        let job = win.repos().job.as_ref().unwrap();
        assert!(matches!(job.result, Some(Ok(_))), "{:?} {:?}", job.result, job.items[0].output);
        wait(&mut win, "read again", &|win| win.plan.as_ref().is_some_and(|plan| plan.rows.len() == 2));
        let mut after = owners(&win);
        after.sort();
        assert_eq!(after, ["bob", "eve"], "the rows did not change after the fetch");
        win.session.close();
    }

    #[test]
    fn a_double_click_on_back_goes_back_and_leaves_the_sidebar_alone() {
        // The second click lands where back was: on the sidebar's button, once the table is back. It is the rest of
        // one press, which acts once.
        let mut win = Win::demo();
        win.step = 0.02;
        let at = win.pages_layout().toggle.center();
        win.click(at);
        win.click(at);
        win.frame(Vec::new());
        assert!(win.repos().forks.is_none(), "back did nothing");
        assert!(win.pages.sidebar_shown, "the second click of the double click hid the sidebar");
        // A click of its own, later, is one.
        win.step = 1.0;
        win.frame(Vec::new());
        win.step = 0.02;
        win.click(at);
        assert!(!win.pages.sidebar_shown, "a click of its own on the sidebar's button did nothing");
    }

    #[test]
    fn a_triple_click_on_back_goes_back_and_leaves_the_sidebar_alone() {
        // Three and four quick clicks are one press too: every click after the first is the rest of it.
        for clicks in [3, 4] {
            let mut win = Win::demo();
            win.step = 0.02;
            let at = win.pages_layout().toggle.center();
            for _ in 0..clicks {
                win.click(at);
            }
            win.frame(Vec::new());
            assert!(win.repos().forks.is_none(), "{clicks} clicks: back did nothing");
            assert!(win.pages.sidebar_shown, "{clicks} clicks: a later click of the run hid the sidebar");
            // A click of its own, later, is one.
            win.step = 1.0;
            win.frame(Vec::new());
            win.step = 0.02;
            win.click(at);
            assert!(!win.pages.sidebar_shown, "{clicks} clicks: a click of its own on the sidebar's button did nothing");
        }
    }

    #[test]
    fn a_quick_click_elsewhere_does_not_swallow_back_or_the_sidebars_button() {
        // egui counts a click as the second of a double click when it comes soon after another within a few points
        // of it. A click just beside the round button (on the top row), then quickly one on the button's edge: that is
        // no second press of the button, which acts.
        let mut win = Win::demo();
        win.step = 0.02;
        let toggle = win.pages_layout().toggle;
        let beside = pos2(toggle.right() + 2.0, toggle.center().y);
        let edge = pos2(toggle.right() - 2.0, toggle.center().y);
        win.click(beside);
        win.click(edge);
        win.frame(Vec::new());
        assert!(win.repos().forks.is_none(), "a click on back after a quick click beside it was swallowed");
        assert!(win.pages.sidebar_shown);
        // On the table: a click on a row, then quickly one on the sidebar's button: it hides the sidebar.
        win.step = 1.0;
        win.frame(Vec::new());
        win.step = 0.02;
        let dots = win.dots("homelab");
        win.click(pos2(dots.left() - 300.0, dots.center().y));
        win.click(toggle.center());
        win.frame(Vec::new());
        assert!(!win.pages.sidebar_shown, "a click on the sidebar's button after a quick click on a row was swallowed");
        // Then a click just beside the button (where it now stands) and quickly one on its edge: it shows the sidebar.
        win.step = 1.0;
        win.frame(Vec::new());
        win.step = 0.02;
        let toggle = shell::layout(vec2(win.size[0], win.size[1]), false, true).toggle;
        win.click(pos2(toggle.right() + 2.0, toggle.center().y));
        win.click(pos2(toggle.right() - 2.0, toggle.center().y));
        win.frame(Vec::new());
        assert!(win.pages.sidebar_shown, "a click on the sidebar's button after a quick click beside it was swallowed");
    }

    #[test]
    fn the_filter_does_not_take_the_tables_filter_or_stay_behind() {
        let mut win = Win::demo();
        win.letter('/');
        win.frame(vec![Event::Text("bo".to_owned())]);
        assert!(win.typing());
        // Back by the round button while typing: the keyboard leaves with the forks, and the table's filter is empty.
        win.click(win.pages_layout().toggle.center());
        assert!(win.repos().forks.is_none());
        win.frame(Vec::new());
        assert!(!win.typing() && win.ctx.memory(|memory| memory.focused().is_none()));
        assert_eq!(win.repos().list_filter, "");
        win.letter('s');
        assert_eq!(win.repos().list_filter, "", "s on the table sorts, and types nowhere");
    }
    /// One frame of the forks screen of `repos` in the design's window with motion on, `after` seconds after the
    /// last: the highlight's fills it paints.
    fn highlight_bars(moving: &mut Moving, after: f64, repos: &Repos, screen: &mut Screen) -> Vec<Rect> {
        let layout = layout_at([1440.0, 900.0]);
        let shapes = moving
            .frame_with(after, Vec::new(), |ui| {
                let plan = plan(view(repos), &layout, ui.painter());
                show(ui, &layout, &plan, Some(&sheet()), Mode::Light, screen, true);
            })
            .1;
        filled(&shapes, theme::selected_fill(Mode::Light))
    }

    /// The part in view of the row of `owner` in the forks of `repos`, unscrolled.
    fn shown_row(repos: &Repos, owner: &str) -> Rect {
        let plan = plan_at(&context(), repos, [1440.0, 900.0]);
        row_rect(&plan, 0.0, owner).unwrap().intersect(table::body_rect(plan.panel))
    }

    #[test]
    fn the_forks_highlight_glides_two_rows_down_and_a_filter_puts_it_on_its_row_at_once() {
        let half = f64::from(MOTION_GLIDE) / 2.0;
        let mut repos = many(30);
        let mut screen = Screen::default();
        let mut moving = moving();
        highlight_bars(&mut moving, 0.0, &repos, &mut screen);
        let first = shown_row(&repos, "owner-000");
        assert_eq!(highlight_bars(&mut moving, 0.0, &repos, &mut screen), [first]);
        repos.move_fork(2);
        let third = shown_row(&repos, "owner-002");
        assert_eq!(highlight_bars(&mut moving, 0.0, &repos, &mut screen), [first], "the bar left at once");
        let midway = highlight_bars(&mut moving, half, &repos, &mut screen);
        assert_eq!(midway.len(), 1, "{midway:?}");
        assert!(first.top() < midway[0].top() && midway[0].top() < third.top(), "halfway: {midway:?}");
        assert_eq!(highlight_bars(&mut moving, half, &repos, &mut screen), [third], "not on the row after its time");
        // Filtered, the highlighted fork comes up to the first row: its bar is on its row at once.
        apply(Command::Filter("2".to_owned()), &mut repos);
        assert_eq!(view(&repos).chosen().unwrap().owner, "owner-002");
        let filtered = shown_row(&repos, "owner-002");
        assert_eq!(filtered, first, "the filter moved the row up");
        for after in [0.0, half] {
            assert_eq!(highlight_bars(&mut moving, after, &repos, &mut screen), [filtered], "{after} s after the filter");
        }
    }

    #[test]
    fn the_forks_highlight_moves_with_the_rows_as_they_scroll() {
        let half = f64::from(MOTION_GLIDE) / 2.0;
        let mut repos = many(30);
        let mut screen = Screen::default();
        let mut moving = moving();
        let row = |repos: &Repos, owner: &str, scroll: f32| {
            let plan = plan_at(&context(), repos, [1440.0, 900.0]);
            row_rect(&plan, scroll, owner).unwrap().intersect(table::body_rect(plan.panel))
        };
        repos.move_fork(4);
        highlight_bars(&mut moving, 0.0, &repos, &mut screen);
        highlight_bars(&mut moving, 0.0, &repos, &mut screen);
        // Scrolled with the highlight where it is: the bar is on its row at once.
        screen.scroll = 2.0 * ROW_HEIGHT;
        for after in [0.0, half] {
            assert_eq!(highlight_bars(&mut moving, after, &repos, &mut screen), [row(&repos, "owner-004", screen.scroll)], "{after} s on");
        }
        // On its way two rows down, the rows scroll a row further: the bar goes on between the two rows where they are.
        repos.move_fork(2);
        highlight_bars(&mut moving, 0.0, &repos, &mut screen);
        let early = highlight_bars(&mut moving, half / 2.0, &repos, &mut screen);
        screen.scroll += ROW_HEIGHT;
        let scrolled = highlight_bars(&mut moving, 0.0, &repos, &mut screen);
        let (old, new) = (row(&repos, "owner-004", screen.scroll), row(&repos, "owner-006", screen.scroll));
        assert!(scrolled.len() == 1 && old.top() < scrolled[0].top() && scrolled[0].top() < new.top(), "{scrolled:?}");
        assert!((scrolled[0].top() - (early[0].top() - ROW_HEIGHT)).abs() < 1e-3, "moved with the rows: {scrolled:?} after {early:?}");
        assert_eq!(highlight_bars(&mut moving, f64::from(MOTION_GLIDE), &repos, &mut screen), [new]);
    }

    /// A right click at `at` over four frames: the pointer comes, the secondary button goes down, it is let go, and a
    /// frame more (in which a menu the release opened is drawn).
    fn right_click(win: &mut Win, at: Pos2) {
        let button = |pressed| Event::PointerButton { pos: at, button: PointerButton::Secondary, pressed, modifiers: Modifiers::NONE };
        for events in [vec![Event::PointerMoved(at)], vec![button(true)], vec![button(false)], Vec::new()] {
            win.frame(events);
        }
    }

    /// A point on the row of the fork of `owner`, on its name, in view.
    fn on_fork(win: &Win, owner: &str) -> Pos2 {
        let row = win.row(owner);
        assert!(table::body_rect(win.plan().panel).contains_rect(row), "{owner}'s row is not in view");
        row.left_center() + vec2(40.0, 0.0)
    }

    /// The fork whose menu is open and shown, if one is.
    fn fork_menu_of(win: &Win) -> Option<String> {
        let shown = dialogs::which(win.repos()) == Some(dialogs::Which::ForkMenu) && overlay::is_open(&win.ctx);
        win.repos().fork_menu().map(|view| view.fork).filter(|_| shown)
    }

    /// What a press on the forks screen changes: the highlight, the sort, the segment, the filter, what the core said,
    /// and whether the forks still show.
    fn screen_state(win: &Win) -> (Option<String>, ForkSort, bool, String, u64, bool) {
        let view = win.view();
        (win.chosen(), view.sort, view.changed_only, view.filter.clone(), win.repos().status_stamp(), win.repos().forks.is_some())
    }

    /// The demo's forks with the menu of the fork of `owner` opened by a right click on its row, and drawn.
    fn menu_open_on(win: &mut Win, owner: &str) -> Pos2 {
        let at = on_fork(win, owner);
        right_click(win, at);
        assert_eq!(fork_menu_of(win).as_deref(), Some(owner), "no menu for {owner}");
        assert!(win.menu.is_some(), "the menu was not drawn");
        at
    }

    /// The places of the open fork menu's lines in the last frame.
    fn fork_lines(win: &Win) -> Vec<Rect> {
        menu::fork_line_rects(win.menu.expect("no menu drawn"), win.repos())
    }

    /// The words the last frame drew on each line of the open fork menu: what starts where a line's words start (after
    /// its icon), or ends where a line's key would end (at its right padding), not the screen's under it.
    fn line_words(win: &Win) -> Vec<Vec<String>> {
        line_texts(win).into_iter().map(|texts| texts.into_iter().map(|(words, _)| words).collect()).collect()
    }

    /// [`line_words`], each with where it was drawn.
    fn line_texts(win: &Win) -> Vec<Vec<(String, Rect)>> {
        let start = |line: Rect| line.left() + theme::MENU_ROW_PAD + ICON + theme::MENU_ROW_GAP;
        let end = |line: Rect| line.right() - theme::MENU_ROW_PAD;
        let on = |line: Rect, rect: Rect| (rect.left() - start(line)).abs() < 0.5 || (rect.right() - end(line)).abs() < 0.5;
        let drawn = |line: Rect| win.texts_in(line).into_iter().filter(|(_, rect)| on(line, *rect)).collect();
        fork_lines(win).into_iter().map(drawn).collect()
    }

    /// Whether `at` is in the window's own top row, which an open overlay leaves to the window (`shell::top_row`): a
    /// click there moves the window and reaches neither the overlay nor the screen.
    fn in_top_row(win: &Win, at: Pos2) -> bool {
        at.y < win.pages_layout().toggle.bottom()
    }

    #[test]
    fn a_right_click_on_a_fork_row_opens_its_menu_at_the_pointer() {
        use devassist_core::repos::forks::ForkMenuLine::{OpenFolder, OpenOnGithub};
        use devassist_core::repos::state::ForkMenuView;
        let mut win = Win::demo();
        crate::motion::set_on(&win.ctx, true);
        let stamp = win.repos().status_stamp();
        let at = on_fork(&win, "a-petrov");
        let button = |pressed| Event::PointerButton { pos: at, button: PointerButton::Secondary, pressed, modifiers: Modifiers::NONE };
        win.frame(vec![Event::PointerMoved(at)]);
        win.frame(vec![button(true)]);
        assert!(win.repos().fork_menu().is_none() && !overlay::is_open(&win.ctx), "the press alone opened something");
        assert_ne!(win.chosen().as_deref(), Some("a-petrov"));
        // The release opens it, through the core: that fork highlighted, the core's lines for it.
        win.frame(vec![button(false)]);
        assert_eq!(win.repos().fork_menu(), Some(ForkMenuView { fork: "a-petrov".into(), lines: vec![OpenOnGithub] }));
        assert_eq!(win.chosen().as_deref(), Some("a-petrov"));
        // Drawn in the next frame, through the bridge, its corner at the pointer, growing from it.
        win.frame(Vec::new());
        assert_eq!(fork_menu_of(&win).as_deref(), Some("a-petrov"));
        let pane = win.menu.expect("not drawn");
        assert_eq!(pane.min, at, "its corner is not at the pointer");
        assert_eq!(pane.height(), 2.0 * theme::MENU_PAD + theme::MENU_ROW, "one line");
        let first = overlay::shown(&win.ctx, dialogs::part_id(dialogs::Which::ForkMenu)).expect("no part");
        assert_eq!((first.opacity.to_bits(), first.anchor), (0.0f32.to_bits(), at), "it does not grow from the pointer");
        for _ in 0..4 {
            win.frame(Vec::new());
        }
        assert_eq!(line_words(&win), [[OpenOnGithub.words()]], "its line, in the core's words, no key");
        assert_eq!(win.repos().status_stamp(), stamp, "something was said");
        // On a row with both buttons, both lines; a right click on its folder button presses nothing.
        win.key(Key::Escape, None);
        let folder = win.row_buttons_of("mkoenig")[0].expect("no folder button").center();
        right_click(&mut win, folder);
        win.frame(Vec::new());
        assert_eq!(fork_menu_of(&win).as_deref(), Some("mkoenig"));
        assert_eq!(win.repos().fork_menu().map(|view| view.lines), Some(vec![OpenFolder, OpenOnGithub]));
        let pane = win.menu.expect("not drawn");
        // Near the window's right edge: at the left of the pointer, its corner there.
        assert_eq!(
            (overlay::menu_origin(pane, folder), pane.right(), pane.height()),
            (folder, folder.x, 2.0 * theme::MENU_PAD + 2.0 * theme::MENU_ROW)
        );
        for _ in 0..4 {
            win.frame(Vec::new());
        }
        assert_eq!(line_words(&win), [[OpenFolder.words()], [OpenOnGithub.words()]]);
        // As wide as its longest line needs: narrower than the row's menu, its words whole inside it.
        let drawn: Vec<Rect> = line_texts(&win).into_iter().flatten().map(|(_, rect)| rect).collect();
        assert!(pane.width() < theme::MENU_WIDTH && drawn.iter().all(|rect| pane.contains_rect(*rect)), "{pane:?}: {drawn:?}");
        assert_eq!(win.repos().status_stamp(), stamp, "the right click pressed the folder button");
        // The gone fork with no folder has no button, so no menu; it is highlighted, as a click on its row does.
        win.key(Key::Escape, None);
        let gone = on_fork(&win, "old-contrib");
        right_click(&mut win, gone);
        win.frame(Vec::new());
        assert!(win.repos().fork_menu().is_none() && !overlay::is_open(&win.ctx));
        assert_eq!(win.chosen().as_deref(), Some("old-contrib"));
        assert_eq!(win.repos().status_stamp(), stamp);
    }

    #[test]
    fn a_fork_menus_lines_do_what_the_row_buttons_do_and_reach_nothing() {
        use devassist_core::sys::{Reach, reached};
        // The counts are the whole process's: the tests that run git take turns with this one.
        let _live = crate::session::tests::live_git();
        let mut win = Win::demo();
        let reaches = || [Reach::Program, Reach::Network, Reach::Disk].map(reached);
        let (before, reads) = (reaches(), devassist_core::sys::disk_reads_here());
        let stamp = win.repos().status_stamp();
        win.repos_mut().pick_fork("tessera-labs");
        menu_open_on(&mut win, "mkoenig");
        let github = fork_lines(&win)[1].center();
        win.click(github);
        assert!(win.repos().mode == CoreMode::List);
        assert!(!overlay::is_open(&win.ctx), "the menu stayed");
        assert_eq!((win.chosen().as_deref(), win.repos().status_stamp()), (Some("mkoenig"), stamp + 1));
        assert_eq!(win.status().0, HELD, "not the row button's answer");
        // Its folder line, on another fork: that fork, the same answer.
        menu_open_on(&mut win, "tessera-labs");
        let folder = fork_lines(&win)[0].center();
        win.click(folder);
        assert!(win.repos().fork_menu().is_none() && !overlay::is_open(&win.ctx));
        assert_eq!((win.chosen().as_deref(), win.repos().status_stamp()), (Some("tessera-labs"), stamp + 2));
        assert_eq!(win.status().0, HELD);
        assert!(win.repos().job.is_none() && win.repos().queue.is_empty());
        assert_eq!((reaches(), devassist_core::sys::disk_reads_here()), (before, reads), "the demo's menu reached out");
    }

    #[test]
    fn a_double_click_on_a_line_runs_it_once_and_its_second_click_lands_on_nothing() {
        let mut win = Win::demo();
        let stamp = win.repos().status_stamp();
        menu_open_on(&mut win, "mkoenig");
        let line = fork_lines(&win)[1].center();
        let under = row_at(win.plan(), win.pages.forks_screen().scroll(), line).map(str::to_owned);
        assert!(under.is_some() && under.as_deref() != Some("mkoenig"), "no other row under the line: {under:?}");
        win.step = 0.02;
        let button = |pressed| Event::PointerButton { pos: line, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
        for events in [vec![Event::PointerMoved(line)], vec![button(true)], vec![button(false)], vec![button(true)], vec![button(false)], Vec::new()]
        {
            win.frame(events);
        }
        win.step = 0.1;
        win.frame(Vec::new());
        assert!(win.repos().fork_menu().is_none() && !overlay::is_open(&win.ctx));
        assert_eq!(win.repos().status_stamp(), stamp + 1, "the line ran more than once");
        assert_eq!(win.chosen().as_deref(), Some("mkoenig"), "the second click picked the row under the line");
    }

    #[test]
    fn esc_and_a_click_outside_close_the_fork_menu_and_act_on_nothing_under_it() {
        let mut win = Win::demo();
        // Esc, held: the menu closes, and its repeats do not take the forks away.
        menu_open_on(&mut win, "mkoenig");
        let before = screen_state(&win);
        win.frame(vec![key_event(Key::Escape, true, false, Modifiers::NONE)]);
        for _ in 0..4 {
            win.frame(vec![key_event(Key::Escape, true, true, Modifiers::NONE)]);
        }
        win.frame(vec![key_event(Key::Escape, false, false, Modifiers::NONE)]);
        win.frame(Vec::new());
        assert!(win.repos().fork_menu().is_none() && !overlay::is_open(&win.ctx), "Esc did not close it");
        assert_eq!(screen_state(&win), before, "a held Esc acted on the screen");
        // A click on another fork's row, outside the menu: it closes, the row is not picked.
        let at = menu_open_on(&mut win, "mkoenig");
        let other = win.row("a-petrov").left_center() + vec2(12.0, 0.0);
        assert!(!win.menu.unwrap().contains(other) && other.x < at.x);
        win.click(other);
        win.frame(Vec::new());
        assert!(win.repos().fork_menu().is_none() && !overlay::is_open(&win.ctx));
        assert_eq!(screen_state(&win), before, "the click outside picked the row under it");
        // A click on the toolbar's controls: each only closes it. The top row's lie in the window's own top row, which
        // an overlay leaves to the window: a click there acts on nothing and the menu stays, as under a dialog.
        let sort = win.view().sort.label();
        let sort = widgets::capitalised(sort);
        for words in [WITH_CHANGES, ALL, FILTER_HINT, sort.as_str(), READ_AGAIN, OPEN_THE_FOLDER, FETCH_THE_FORKS] {
            if fork_menu_of(&win).is_none() {
                menu_open_on(&mut win, "mkoenig");
            }
            let top = in_top_row(&win, win.control(words).center());
            win.press(words);
            win.frame(Vec::new());
            let open = win.repos().fork_menu().is_some() && overlay::is_open(&win.ctx);
            assert_eq!(open, top, "a click on {words}: the menu open {open}, in the top row {top}");
            assert_eq!(screen_state(&win), before, "a click on {words} acted");
            assert!(win.repos().job.is_none() && win.repos().queue.is_empty(), "{words} started a run");
        }
        assert!(!win.typing(), "the filter took the keyboard under the menu");
    }

    #[test]
    fn keys_move_in_the_fork_menu_and_enter_runs_its_line_once() {
        use devassist_core::repos::forks::ForkMenuLine::{OpenFolder, OpenOnGithub};
        let mut win = Win::demo();
        menu_open_on(&mut win, "mkoenig");
        let stamp = win.repos().status_stamp();
        let lit = |win: &Win| win.repos().fork_menu_highlight();
        assert_eq!(lit(&win), Some(OpenFolder), "the first line is not highlighted");
        for (key, now) in [(Key::ArrowDown, OpenOnGithub), (Key::ArrowDown, OpenOnGithub), (Key::ArrowUp, OpenFolder), (Key::ArrowUp, OpenFolder)] {
            win.key(key, None);
            assert_eq!(lit(&win), Some(now), "after {key:?}");
        }
        // Its lines have no letters, and the screen's do not reach under it.
        for typed in ['o', 'g', 'u', 's'] {
            win.letter(typed);
        }
        assert_eq!(fork_menu_of(&win).as_deref(), Some("mkoenig"), "a letter closed it");
        assert_eq!(win.repos().status_stamp(), stamp, "a letter acted");
        assert_eq!(win.view().sort, ForkSort::Changed, "s sorted under the menu");
        // Enter, held, runs the highlighted line once; its repeats do not open the fork's folder under it.
        win.key(Key::ArrowDown, None);
        win.frame(vec![key_event(Key::Enter, true, false, Modifiers::NONE)]);
        for _ in 0..4 {
            win.frame(vec![key_event(Key::Enter, true, true, Modifiers::NONE)]);
        }
        win.frame(vec![key_event(Key::Enter, false, false, Modifiers::NONE)]);
        win.frame(Vec::new());
        assert!(win.repos().fork_menu().is_none() && !overlay::is_open(&win.ctx));
        assert_eq!((win.status().0.as_str(), win.repos().status_stamp()), (HELD, stamp + 1), "a held Enter acted more than once");
        assert!(win.repos().forks.is_some());
        // With the menu closed, a fresh Enter is the screen's again.
        win.key(Key::Enter, None);
        assert_eq!(win.repos().status_stamp(), stamp + 2);
        // A menu of one line: the keys stay on it, and Enter runs it.
        menu_open_on(&mut win, "a-petrov");
        for key in [Key::ArrowDown, Key::ArrowUp, Key::End, Key::Home] {
            win.key(key, None);
            assert_eq!(lit(&win), Some(OpenOnGithub), "after {key:?}");
        }
        win.key(Key::Enter, None);
        assert!(win.repos().fork_menu().is_none() && !overlay::is_open(&win.ctx));
        assert_eq!((win.chosen().as_deref(), win.repos().status_stamp()), (Some("a-petrov"), stamp + 3));
    }

    #[test]
    fn a_right_click_on_another_fork_moves_its_menu_there_and_elsewhere_only_closes_it() {
        let mut win = Win::demo();
        menu_open_on(&mut win, "mkoenig");
        let stamp = win.repos().status_stamp();
        // On another fork's row: the first closes, the other's opens at the new point.
        let second = win.row("a-petrov").left_center() + vec2(12.0, 0.0);
        assert!(!win.menu.unwrap().contains(second));
        right_click(&mut win, second);
        win.frame(Vec::new());
        assert_eq!(fork_menu_of(&win).as_deref(), Some("a-petrov"));
        assert_eq!(win.chosen().as_deref(), Some("a-petrov"));
        assert_eq!(win.menu.map(|pane| pane.min), Some(second), "not at the new point");
        assert_eq!(win.repos().status_stamp(), stamp);
        // Elsewhere: on the head, on the top row's and the toolbar's controls, it only closes.
        let head = table::head_rect(win.plan().panel).center();
        let places: Vec<(String, Pos2)> =
            std::iter::once(("the head".to_owned(), head)).chain(win.controls().iter().map(|(words, rect)| (words.clone(), rect.center()))).collect();
        let before = screen_state(&win);
        for (what, at) in places {
            if fork_menu_of(&win).is_none() {
                menu_open_on(&mut win, "a-petrov");
            }
            assert!(!win.menu.unwrap().contains(at), "{what} is under the menu");
            right_click(&mut win, at);
            win.frame(Vec::new());
            // The window's own top row is the window's under an overlay: the menu stays there, as under a dialog.
            let open = fork_menu_of(&win).is_some();
            assert_eq!(open, in_top_row(&win, at), "a right click on {what}: the menu open {open}");
            assert!(open || !overlay::is_open(&win.ctx), "a right click on {what} opened something");
            assert_eq!(screen_state(&win), before, "a right click on {what} acted");
            assert!(win.repos().job.is_none(), "a right click on {what} started a run");
        }
    }

    #[test]
    fn a_fork_menu_whose_fork_leaves_the_list_closes_and_does_not_come_back_with_it() {
        let mut win = Win::demo();
        let view = win.view();
        let whole = ForkList { original: view.original.clone(), dest: view.dest.clone(), forks: view.forks.clone(), ..ForkList::default() };
        let without = ForkList { forks: whole.forks.iter().filter(|fork| fork.owner != "mkoenig").cloned().collect(), ..whole.clone() };
        menu_open_on(&mut win, "mkoenig");
        // A read of the forks without it, as a run's end reads them: the menu closes, the core too.
        win.repos_mut().hold_forks("api", without);
        win.repos_mut().load_forks();
        for _ in 0..3 {
            win.frame(Vec::new());
        }
        assert!(win.repos().mode == CoreMode::List, "the core kept a fork menu with no fork");
        assert!(!overlay::is_open(&win.ctx), "an overlay stayed with nothing on it");
        // The screen has the keys again.
        let sort = win.view().sort;
        win.letter('s');
        assert_ne!(win.view().sort, sort, "the screen did not take a key");
        // A read that brings the fork back opens nothing.
        win.repos_mut().hold_forks("api", whole);
        win.repos_mut().load_forks();
        for _ in 0..3 {
            win.frame(Vec::new());
        }
        assert!(win.view().rows().iter().any(|fork| fork.owner == "mkoenig"), "the fork did not come back");
        assert!(win.repos().mode == CoreMode::List && win.repos().fork_menu().is_none());
        assert!(!overlay::is_open(&win.ctx), "the menu came back with its fork");
        let sort = win.view().sort;
        win.letter('s');
        assert_ne!(win.view().sort, sort, "the screen did not take a key");
    }

    #[test]
    fn a_fork_menu_whose_last_line_goes_closes_and_its_keys_do_nothing() {
        let mut win = Win::demo();
        let view = win.view();
        let mut gone = ForkList { original: view.original.clone(), dest: view.dest.clone(), forks: view.forks.clone(), ..ForkList::default() };
        for fork in gone.forks.iter_mut().filter(|fork| fork.owner == "a-petrov") {
            (fork.gone, fork.folder) = (true, false);
        }
        menu_open_on(&mut win, "a-petrov");
        let pane = win.menu.expect("not drawn");
        // A read finds the fork gone from GitHub, with no folder: its menu has no line left.
        win.repos_mut().hold_forks("api", gone);
        win.repos_mut().load_forks();
        assert!(win.repos().mode == CoreMode::ForkMenu && win.repos().fork_menu().is_none());
        let stamp = win.repos().status_stamp();
        // The menu as the bridge drew it before that read, given every key that moves in it or runs its line: nothing.
        let ctx = win.ctx.clone();
        let palette = theme::palette(Mode::Light);
        let keys = [Key::ArrowDown, Key::ArrowUp, Key::Home, Key::End, Key::Enter]
            .map(|key| vec![key_event(key, true, false, Modifiers::NONE), key_event(key, false, false, Modifiers::NONE)]);
        for events in keys.into_iter().chain([vec![Event::Text("j".into())], vec![Event::Text("k".into())]]) {
            win.time += win.step;
            let window = Rect::from_min_size(Pos2::ZERO, vec2(win.size[0], win.size[1]));
            let input = RawInput { screen_rect: Some(window), events, time: Some(win.time), ..Default::default() };
            let places = menu::Places { pane, side: None, from: pane.min };
            let repos = win.session.repos_mut().expect("no core");
            ctx.run_ui(input, |ui| overlay::show(ui.ctx(), |ui| menu::fork_show(ui, places, repos, palette, (false, None))))
                .drop_without_applying_deltas();
        }
        assert_eq!(win.repos().status_stamp(), stamp, "a key acted");
        assert_eq!(win.repos().fork_menu_highlight(), None);
        // The window's bridge closes it, the core too, and the screen has the keys again.
        for _ in 0..3 {
            win.frame(Vec::new());
        }
        assert!(win.repos().mode == CoreMode::List, "the core kept a fork menu with no line");
        assert!(!overlay::is_open(&win.ctx), "an empty menu stayed");
        let sort = win.view().sort;
        win.letter('s');
        assert_ne!(win.view().sort, sort, "the screen did not take a key");
    }

    #[test]
    fn no_menu_opens_from_the_head_the_room_under_the_rows_the_panel_or_the_top_row() {
        let mut win = Win::demo();
        let nothing = |win: &Win, what: &str| {
            assert!(win.repos().fork_menu().is_none() && !overlay::is_open(&win.ctx), "a right click on {what} opened something");
        };
        let before = screen_state(&win);
        let head = table::head_rect(win.plan().panel).center();
        right_click(&mut win, head);
        nothing(&win, "the head");
        assert_eq!(screen_state(&win), before);
        // A right click presses no control of the top row or the toolbar.
        let controls: Vec<(String, Rect)> = win.controls().to_vec();
        for (words, rect) in controls {
            right_click(&mut win, rect.center());
            win.frame(Vec::new());
            nothing(&win, &words);
            assert_eq!(screen_state(&win), before, "a right click on {words} acted");
        }
        // Under the last row.
        win.repos_mut().set_fork_filter("mkoenig");
        win.frame(Vec::new());
        let under = win.row("mkoenig").center_bottom() + vec2(0.0, ROW_HEIGHT);
        assert!(table::body_rect(win.plan().panel).contains(under) && row_at(win.plan(), 0.0, under).is_none());
        right_click(&mut win, under);
        nothing(&win, "the room under the rows");
        // The panel that says why there is no fork.
        win.repos_mut().set_fork_filter("no such fork");
        win.frame(Vec::new());
        assert!(win.plan().empty.is_some());
        let centre = win.plan().panel.center();
        assert_eq!(row_at(win.plan(), 0.0, centre), None);
        right_click(&mut win, centre);
        nothing(&win, "the empty panel");
    }
}
