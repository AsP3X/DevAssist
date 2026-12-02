//! What the repositories tool knows and does. Its keys and its mouse are
//! the terminal app's, in `src/features/repos/app.rs`.

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

use crate::list;
use crate::prompt::{self as pathprompt, PathPrompt};
use crate::repos::forklines::{self, ForkProgress, ForkWatch};
use crate::repos::forks::{self, ForkCounts, ForkMenuLine};
use crate::repos::form::Form;

use crate::config::{self, Settings};
use crate::repos::github::{self, AccountQuery, RemoteRepo};
use crate::repos::gitops::{self, LocalRepo};
use crate::repos::gitprogress;
use crate::sys::open;
use crate::sys::paths;
use crate::sys::process;
use crate::task::job::{Item, ItemState, Job, JobEvent};
use crate::task::worker::Worker;

/// How long the Add search waits after the last key before asking GitHub.
const LOOKUP_DELAY: Duration = Duration::from_millis(350);

/// Opening more folders than this at once is refused.
#[doc(hidden)]
pub const OPEN_LIMIT: usize = 8;
/// How long the progress dialog stays after a run that went well.
#[doc(hidden)]
pub const JOB_LINGER: Duration = Duration::from_millis(1200);
/// What the status line says when held work was asked for (see `Repos::hold_work`).
pub const HELD: &str = "This is a demo. Nothing is run or changed.";

/// How a new `Repos` asks who is signed in to GitHub: `github::signed_in_now`
/// (which may run `gh` and asks GitHub); in a build for tests, an ask that
/// reaches nothing and answers that nobody is signed in, so a test that forgets
/// its own (`testing::sign_in_source`) still reaches nothing.
fn default_sign_in() -> fn() -> github::SignedIn {
    #[cfg(any(test, feature = "testing"))]
    {
        || github::SignedIn::No
    }
    #[cfg(not(any(test, feature = "testing")))]
    {
        github::signed_in_now
    }
}

/// What a window says once the pull requests are to be saved: the terminal
/// app says it too, with its key.
pub const PULLS_NEXT_FETCH: &str = "Pull requests are saved with the next fetch.";

/// How many repositories are pulled on the timer, in words: "Watching 1
/// repository", "Watching 3 repositories", or that none is.
pub fn watching_words(count: usize) -> String {
    match count {
        0 => "No repository is watched".to_string(),
        1 => "Watching 1 repository".to_string(),
        many => format!("Watching {many} repositories"),
    }
}
/// What the status line says when a push to another service was cancelled.
const PUSH_CANCELLED: &str =
    "Cancelled. What was already sent stays on the other service; the address was not kept.";
/// How the status line starts while an automatic pull runs.
const WATCH_LABEL: &str = "Auto-pull: checking";

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Add,
    UpdateOne,
    UpdateAll,
    Remove,
    Refresh,
    Quit,
    Confirm,
    Cancel,
    Clone,
    Retry,
    Settings,
    Save,
    Hide,
    Forget,
    Import,
}

#[derive(Clone, PartialEq, Eq)]
pub enum Mode {
    List,
    Filter,
    Add,
    ConfirmRemove {
        folders: Vec<String>,
    },
    /// The dialog that asks for a folder: where to clone, or what to import.
    Path,
    /// The dialog that asks for a group: where to move, or the new name.
    Group,
    /// The dialog that asks for the address on another service.
    Service,
    /// The actions for the chosen repositories, opened with Enter.
    Menu,
    /// The small menu of one fork of the open fork overview
    /// (`Repos::open_fork_menu`). Only the window opens it.
    ForkMenu,
    Settings,
    Progress,
}

/// The open menu of a fork (`Repos::fork_menu`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ForkMenuView {
    /// The owner of the fork it is for.
    pub fork: String,
    /// Its lines, in order: the buttons the fork's row has.
    pub lines: Vec<ForkMenuLine>,
}

/// What the core keeps of the open menu of a fork.
#[derive(Clone, Debug)]
struct ForkMenu {
    /// The owner of the fork it is for.
    fork: String,
    /// The highlighted line.
    selected: ForkMenuLine,
}

/// One folder the remove dialog asks about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemoveLine {
    /// The folder's name on the list.
    pub name: String,
    /// Where it is on disk. Empty when it is no longer on the list.
    pub path: PathBuf,
    /// What is known of its uncommitted changes.
    pub state: RemoveState,
}

impl RemoveLine {
    /// It has uncommitted changes. False while that is not known: not
    /// read yet, the read failed, or no longer on the list.
    pub fn dirty(&self) -> bool {
        self.state == RemoveState::Dirty
    }
}

/// What the remove dialog knows of a folder's uncommitted changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RemoveState {
    /// Read: it has none.
    Clean,
    /// It has some.
    Dirty,
    /// Not known: its state is not read yet, or the read failed.
    Unread,
    /// It is no longer on the list.
    Gone,
}

/// A checkout of the open move question whose forks folder will not go
/// along with it (`Repos::move_forks_blocked`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ForksBlocked {
    /// Its name on the list.
    pub name: String,
    /// Why, as a clause: "something is at E:\work\api-fork already".
    pub why: String,
}

/// One checkout the move question asks about. A line that is `there` or
/// `taken` does not move: the dialog shows it as staying where it is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MoveLine {
    /// Its name on the list.
    pub name: String,
    /// Where it is now.
    pub from: PathBuf,
    /// Where the move puts it: the typed folder and its folder name. None
    /// while the typed folder is not one a move can use.
    pub to: Option<PathBuf>,
    /// It is in that folder already (`from` is `to`): the move leaves it
    /// where it is and says so.
    pub there: bool,
    /// The move of this one will be refused: something is at `to`
    /// already, an earlier line of the same move goes to the same `to`,
    /// or `to` lies inside the checkout itself. The others still move.
    pub taken: bool,
}

/// One thing a push to another service does or leaves, in a sentence.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fact {
    /// It goes over or is done there; false for what stays as it is or is
    /// not done.
    pub goes: bool,
    /// One or two short sentences a person reads, as they are shown.
    pub words: String,
}

/// What Enter in Add asks for, before a folder is given.
enum AddChoice {
    /// Clone these.
    Clone(Vec<RemoteRepo>),
    /// Nothing is listed and a plain word is typed: list that account.
    ListAccount,
}

/// Where a move into `dir` puts the checkout at `from`: under the folder
/// name it has now. None for a path without one.
fn move_target(dir: &Path, from: &Path) -> Option<PathBuf> {
    Some(dir.join(from.file_name()?))
}

/// The line under the Add search box.
pub struct AddStatus {
    pub text: String,
    pub error: bool,
    pub busy: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SortMode {
    Name,
    NeedsUpdate,
}

/// Something the user asked for. It runs at once when nothing else does,
/// and waits in the queue otherwise.
#[derive(Clone)]
pub enum Queued {
    Update(Vec<String>),
    UpdateAll,
    Remove(Vec<String>),
    /// Clone these into that folder.
    Clone(Vec<RemoteRepo>, PathBuf),
    /// Add the clones that already sit in that folder.
    Import(PathBuf),
    Refresh,
    /// Save the pull requests of these folders now.
    PullRequests(Vec<String>),
    /// Collect the forks of these folders, each in a folder beside it.
    Forks(Vec<String>),
    /// Move these checkouts, each by row name and path, into that folder.
    Move(Vec<(String, PathBuf)>, PathBuf),
    /// Push the checkout with this row name and path to that address.
    Service(String, PathBuf, String),
}

impl Queued {
    /// A few words for the status line, such as "update api".
    pub fn label(&self) -> String {
        let named = |verb: &str, names: Vec<String>| match names.as_slice() {
            [only] => format!("{verb} {only}"),
            many => format!("{verb} {}", count_label(many.len())),
        };
        match self {
            Queued::Update(folders) => named("update", folders.clone()),
            Queued::UpdateAll => "update all".to_string(),
            Queued::Remove(folders) => named("remove", folders.clone()),
            Queued::Clone(remotes, _) => {
                named("clone", remotes.iter().map(RemoteRepo::id).collect())
            }
            Queued::Import(dir) => format!("import {}", dir.display()),
            Queued::Refresh => "refresh".to_string(),
            Queued::PullRequests(folders) => named("fetch the pull requests of", folders.clone()),
            Queued::Forks(folders) => named("fetch the forks of", folders.clone()),
            Queued::Service(name, _, _) => format!("push {name} to another service"),
            Queued::Move(repos, _) => {
                named("move", repos.iter().map(|(name, _)| name.clone()).collect())
            }
        }
    }
}

/// A run a held session was asked for, handed to the player that
/// listens (`Repos::held_player`) in place of the held notice, so that
/// it can play it (`Repos::take_held_wish`). Repositories are named as
/// their rows show them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HeldWish {
    /// Update `names`, in the order they are installed: the ticked rows
    /// or the highlighted one (`skipped` None), or what "Update all"
    /// would update, every row but the `skipped` ones already up to date
    /// (`skipped` Some, 0 too). Play it as `update_job(names, skipped)`
    /// and end it with `update_one_result` for a run of one asked for
    /// itself, else with `update_batch_result` over `names.len()` plus
    /// `skipped` rows.
    Update {
        names: Vec<String>,
        skipped: Option<usize>,
    },
    /// Fetch the forks of this repository, which has them cloned: the
    /// forks screen's "Fetch the forks", or the menu's "Update the forks".
    ForksOf(String),
    /// Update the forks of every repository that has them cloned: these,
    /// in the order they are installed ("Update all forks").
    AllForks(Vec<String>),
    /// Clone the forks of this repository, which has none cloned yet:
    /// the menu's "Clone the forks".
    CloneForks(String),
}

impl HeldWish {
    /// The words of the live task it stands for (`Queued::label`), as a
    /// held session's queued notice says them: "update api", "update
    /// all", "fetch the forks of api".
    fn label(&self) -> String {
        match self {
            HeldWish::Update {
                names,
                skipped: None,
            } => Queued::Update(names.clone()).label(),
            HeldWish::Update { .. } => Queued::UpdateAll.label(),
            HeldWish::ForksOf(name) | HeldWish::CloneForks(name) => {
                Queued::Forks(vec![name.clone()]).label()
            }
            HeldWish::AllForks(names) => Queued::Forks(names.clone()).label(),
        }
    }
}

/// What the folder dialog is asking for.
#[derive(Clone)]
pub enum Purpose {
    /// Clone these repositories into the folder.
    Clone(Vec<RemoteRepo>),
    /// Add the clones that already sit in the folder to the overview.
    Import,
    /// Move these checkouts, each by row name and path, into the folder.
    Move(Vec<(String, PathBuf)>),
}

impl Purpose {
    /// The dialog for this purpose. Only an import needs a folder that is
    /// already there: cloning creates it.
    pub fn prompt(self, start: &Path) -> PathPrompt<Purpose> {
        let must_exist = matches!(self, Purpose::Import);
        PathPrompt::new(self, start, must_exist)
    }
}

/// Where a single repository ends up, to show under the field.
pub fn clone_target(prompt: &PathPrompt<Purpose>) -> Option<PathBuf> {
    match &prompt.purpose {
        Purpose::Clone(remotes) if remotes.len() == 1 => Some(
            pathprompt::resolve(&prompt.input)
                .ok()?
                .join(&remotes[0].name),
        ),
        Purpose::Move(repos) if repos.len() == 1 => {
            move_target(&pathprompt::resolve(&prompt.input).ok()?, &repos[0].1)
        }
        _ => None,
    }
}

/// A row name that starts with this is the header of a group, not a
/// repository. What follows is the group's name; nothing follows for the
/// repositories that are in no group.
pub const GROUP_KEY: &str = "group::";

pub fn group_key(name: &str) -> String {
    format!("{GROUP_KEY}{name}")
}

/// The longest name a group may have.
const GROUP_NAME_LIMIT: usize = 40;

/// One line of the overview.
pub enum Row<'a> {
    /// The header of a group. An empty name heads the repositories that
    /// are in no group.
    Group {
        name: String,
        repos: usize,
        /// Repositories in it that have something to bring in.
        incoming: usize,
        collapsed: bool,
    },
    Repo(&'a LocalRepo),
}

impl Row<'_> {
    pub fn key(&self) -> String {
        match self {
            Row::Group { name, .. } => group_key(name),
            Row::Repo(repo) => repo.folder.clone(),
        }
    }
}

/// One line of the actions menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuItem {
    Update,
    Open,
    Github,
    Group,
    CopyPath,
    Remove,
    /// Start or stop pulling the repositories on a timer.
    Watch,
    /// Fetch the pull requests of the repositories now.
    PullRequests,
    /// Clone every fork of the repositories into a folder beside each.
    Forks,
    /// The overview of the forks that were cloned of one repository.
    ShowForks,
    /// Bring every fork folder that is there up to date, whatever is
    /// selected.
    AllForks,
    /// Opens the lines that take a repository somewhere else.
    Migrate,
}

/// One line of the Migrate submenu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MigrateItem {
    /// Move the checkout to another folder on disk.
    Folder,
    /// Push a complete copy to a repository on another service.
    Service,
}

impl MigrateItem {
    pub const ALL: [MigrateItem; 2] = [MigrateItem::Folder, MigrateItem::Service];

    pub fn label(self) -> &'static str {
        match self {
            MigrateItem::Folder => "Move to another folder…",
            MigrateItem::Service => "Push to another service…",
        }
    }

    pub fn key(self) -> char {
        match self {
            MigrateItem::Folder => 'f',
            MigrateItem::Service => 's',
        }
    }
}

/// The dialog that asks where on another service a repository goes.
pub struct ServicePrompt {
    /// The repository, by row name.
    pub repo: String,
    pub path: PathBuf,
    pub input: String,
    pub error: Option<String>,
}

impl MenuItem {
    pub const ALL: [MenuItem; 12] = [
        MenuItem::Update,
        MenuItem::Open,
        MenuItem::Github,
        MenuItem::Group,
        MenuItem::CopyPath,
        MenuItem::Watch,
        MenuItem::PullRequests,
        MenuItem::ShowForks,
        MenuItem::Forks,
        MenuItem::AllForks,
        MenuItem::Migrate,
        MenuItem::Remove,
    ];

    /// What the line says, for one repository or for several.
    pub fn label(self, many: bool) -> &'static str {
        match (self, many) {
            (MenuItem::Update, _) => "Update",
            (MenuItem::Watch, _) => "Auto-pull on or off",
            (MenuItem::PullRequests, _) => "Fetch the pull requests",
            (MenuItem::Forks, _) => "Clone the forks",
            (MenuItem::ShowForks, _) => "Show the forks",
            (MenuItem::AllForks, _) => "Update the forks of all repositories",
            (MenuItem::Migrate, _) => "Migrate ▸",
            (MenuItem::Open, false) => "Open the folder",
            (MenuItem::Open, true) => "Open the folders",
            (MenuItem::Github, _) => "Open on GitHub",
            (MenuItem::Group, _) => "Move to a group…",
            (MenuItem::CopyPath, false) => "Copy the path",
            (MenuItem::CopyPath, true) => "Copy the paths",
            (MenuItem::Remove, _) => "Remove…",
        }
    }

    /// The key that runs it straight from the menu. Each is the key that
    /// does the same in the list, where there is one.
    pub fn key(self) -> char {
        match self {
            MenuItem::Update => 'u',
            MenuItem::Watch => 'w',
            MenuItem::PullRequests => 'p',
            MenuItem::Forks => 'n',
            MenuItem::ShowForks => 'f',
            MenuItem::AllForks => 'a',
            MenuItem::Migrate => 't',
            MenuItem::Open => 'o',
            MenuItem::Github => 'g',
            MenuItem::Group => 'm',
            MenuItem::CopyPath => 'c',
            MenuItem::Remove => 'd',
        }
    }
}

/// How the fork overview is sorted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ForkSort {
    /// Forks with commits of their own first, the one furthest ahead on
    /// top.
    Changed,
    /// By the date of the newest commit.
    Newest,
    Name,
}

impl ForkSort {
    pub fn label(self) -> &'static str {
        match self {
            ForkSort::Changed => "most changes first",
            ForkSort::Newest => "newest commit first",
            ForkSort::Name => "by name",
        }
    }

    fn next(self) -> Self {
        match self {
            ForkSort::Changed => ForkSort::Newest,
            ForkSort::Newest => ForkSort::Name,
            ForkSort::Name => ForkSort::Changed,
        }
    }
}

/// The overview of the forks of one repository, which takes the place
/// of the list of repositories while it is open.
pub struct ForksView {
    /// The repository they are forks of, by row name.
    pub repo: String,
    /// Where that repository is checked out.
    path: PathBuf,
    /// It on GitHub, as `owner/name`.
    pub original: String,
    /// The folder the forks are in.
    pub dest: PathBuf,
    pub forks: Vec<gitops::ForkInfo>,
    /// The folder is being read.
    pub loading: bool,
    pub error: Option<String>,
    /// The highlighted fork, by owner.
    pub selected: Option<String>,
    pub scroll: usize,
    pub sort: ForkSort,
    pub filter: String,
    /// The filter is being typed.
    pub filtering: bool,
    /// Only forks with commits of their own are shown.
    pub changed_only: bool,
    /// What "ahead" is counted against, as the collection says it.
    base: Option<String>,
    /// When the forks were last fetched, in seconds since 1970.
    fetched: Option<i64>,
    /// The status stamp when the person last did something to the
    /// overview (`Repos::fork_notice`).
    seen: u64,
}

impl ForksView {
    /// The numbers of the overview: of every fork, and of the ones shown.
    pub fn counts(&self) -> ForkCounts {
        ForkCounts {
            all: self.forks.len(),
            shown: self.rows().len(),
            changed: self.forks.iter().filter(|fork| fork.folder).count(),
            gone: self.forks.iter().filter(|fork| fork.gone).count(),
            // Held at the largest number: a sum past it is no count anyone reads.
            branches: self
                .forks
                .iter()
                .fold(0, |sum: u32, fork| sum.saturating_add(fork.branches)),
            pulls: self
                .forks
                .iter()
                .fold(0, |sum: u32, fork| sum.saturating_add(fork.pulls)),
        }
    }

    /// The sentence that sums up the forks, as "38 forks. 6 have changes
    /// and a folder. 1 is gone from GitHub. 61 branches and 9 pull
    /// requests are saved.": the parts that are zero are left out.
    pub fn summary(&self) -> String {
        forks::summary(&self.counts())
    }

    /// Why the list shows no fork, or None when it shows some.
    pub fn empty_message(&self) -> Option<String> {
        if !self.rows().is_empty() {
            return None;
        }
        let text = if self.loading {
            "Reading the forks…"
        } else if self.error.is_some() {
            "The forks could not be read. r tries again."
        } else if self.forks.is_empty() {
            "No fork is in the folder yet. u fetches them."
        } else {
            "No fork matches. esc clears the filter, c shows the forks without changes."
        };
        Some(text.to_string())
    }

    /// What "ahead" is counted against, as `AsP3X/main`, when the
    /// collection says it.
    pub fn base(&self) -> Option<&str> {
        self.base.as_deref()
    }

    /// When the forks were last fetched, in seconds since 1970.
    pub fn fetched(&self) -> Option<i64> {
        self.fetched
    }

    /// Takes what a read of the collection found.
    fn take(&mut self, list: gitops::ForkList) {
        self.loading = false;
        self.error = None;
        self.original = list.original;
        self.dest = list.dest;
        self.forks = list.forks;
        self.base = list.base;
        self.fetched = list.fetched;
    }

    /// The forks the list shows, in its order.
    pub fn rows(&self) -> Vec<&gitops::ForkInfo> {
        let filter = self.filter.trim().to_lowercase();
        let mut rows: Vec<&gitops::ForkInfo> = self
            .forks
            .iter()
            .filter(|fork| !self.changed_only || fork.folder)
            .filter(|fork| {
                filter.is_empty()
                    || fork.owner.to_lowercase().contains(&filter)
                    || fork.name.to_lowercase().contains(&filter)
            })
            .collect();
        let name = |fork: &gitops::ForkInfo| fork.owner.to_lowercase();
        // Each key is worked out once, not at every comparison; both sorts
        // are stable, so the order is the same.
        match self.sort {
            ForkSort::Name => rows.sort_by_cached_key(|fork| name(fork)),
            ForkSort::Newest => {
                rows.sort_by_cached_key(|fork| (std::cmp::Reverse(fork.date), name(fork)));
            }
            ForkSort::Changed => rows.sort_by_cached_key(|fork| {
                (
                    !fork.folder,
                    std::cmp::Reverse(if fork.folder { fork.ahead } else { None }),
                    std::cmp::Reverse(fork.date),
                    name(fork),
                )
            }),
        }
        rows
    }

    /// The highlighted fork, or the first one when none is.
    pub fn chosen(&self) -> Option<&gitops::ForkInfo> {
        self.chosen_in(&self.rows())
    }

    /// `chosen`, among `rows`: what `rows` gave, for a caller that has
    /// them already.
    pub fn chosen_in<'a>(&self, rows: &[&'a gitops::ForkInfo]) -> Option<&'a gitops::ForkInfo> {
        self.selected
            .as_ref()
            .and_then(|owner| rows.iter().find(|fork| &fork.owner == owner).copied())
            .or_else(|| rows.first().copied())
    }
}

/// The running job's items by name (`Repos::job_shares`).
pub struct JobShares<'a>(HashMap<&'a str, &'a crate::task::job::Item>);

impl JobShares<'_> {
    /// What `Repos::job_share_of` says of `folder`.
    pub fn get(&self, folder: &str) -> Option<(f32, String)> {
        self.0.get(folder).map(|item| item_share(item))
    }
}

/// How far a job's item is, from 0 to 1, and its state in a few words.
fn item_share(item: &crate::task::job::Item) -> (f32, String) {
    let share = item.bar_fill().unwrap_or(0.0).clamp(0.0, 1.0) as f32;
    (share, item.short_state())
}

/// The actions menu: what it is about and which line is highlighted.
pub struct Menu {
    pub repos: Vec<String>,
    /// The highlighted line, by its place among the lines listed
    /// (`Menu::items`).
    pub selected: usize,
    /// The Migrate submenu is open, with this line highlighted.
    pub migrate: Option<usize>,
    /// Every repository it is about has its forks cloned beside it.
    pub forks_cloned: bool,
}

impl Menu {
    /// What a line says in this menu.
    pub fn label(&self, item: MenuItem) -> &'static str {
        match item {
            // Choosing it again fetches what is new, so it says so.
            MenuItem::Forks if self.forks_cloned => "Update the forks",
            item => item.label(self.repos.len() > 1),
        }
    }

    /// The lines this menu lists, in the order of `MenuItem::ALL`: every
    /// line, but "Show the forks" only for one repository whose forks are
    /// cloned.
    pub fn items(&self) -> Vec<MenuItem> {
        let show_forks = self.repos.len() == 1 && self.forks_cloned;
        MenuItem::ALL
            .into_iter()
            .filter(|item| *item != MenuItem::ShowForks || show_forks)
            .collect()
    }

    /// The listed line whose key is `key`; none for a key of a line this
    /// menu does not list.
    pub fn item_by_key(&self, key: char) -> Option<MenuItem> {
        self.items().into_iter().find(|item| item.key() == key)
    }
}

/// The dialog that moves repositories into a group or renames a group.
pub struct GroupPrompt {
    /// The repositories to move, by row name. Empty for a rename.
    pub repos: Vec<String>,
    /// The group that gets a new name.
    pub rename: Option<String>,
    pub input: String,
    pub error: Option<String>,
}

struct Planned {
    folder: String,
    path: PathBuf,
    /// Branches the last check saw something new on.
    expected: u32,
    skip: bool,
    gone: bool,
}

#[doc(hidden)]
pub enum Msg {
    Status {
        generation: u64,
        folder: String,
        check: gitops::RepoCheck,
    },
    Github {
        generation: u64,
        catalog: github::Catalog,
    },
    Account {
        key: String,
        result: Result<Vec<RemoteRepo>, String>,
    },
    Login(Option<String>),
    /// Who is signed in to GitHub, as asked by `ask_who_is_signed_in`.
    SignedIn(github::SignedIn),
    Job(JobEvent),
    /// An automatic pull of the watched repositories is done.
    Watched {
        /// The repositories that got something new.
        updated: Vec<String>,
        /// The ones that could not be pulled, each with the reason.
        failed: Vec<(String, String)>,
    },
    /// The fork folder of the open fork overview was read.
    Forks {
        generation: u64,
        result: Result<gitops::ForkList, String>,
    },
    /// A clone landed here, or a checkout that was already here was found.
    Cloned(PathBuf),
    JobFinished(Result<String, String>),
    /// The running job did all it had to do, before its `JobFinished`: a
    /// cancel that came after its last work does not make it end as
    /// cancelled.
    RanToTheEnd,
    /// The pull requests of the checkout at this path were just saved.
    PullsSaved(PathBuf),
    /// A checkout was moved to another folder.
    Moved {
        from: PathBuf,
        to: PathBuf,
    },
    /// GitHub said how many pull requests these repositories have.
    Pulls {
        generation: u64,
        /// "owner/name" in lowercase, with the counts of each.
        counts: Vec<(String, github::PullCounts)>,
    },
}

#[derive(Clone, PartialEq, Eq)]
pub enum RemoteState {
    Loading,
    Ready,
    Failed(String),
}

/// The settings a setter may change, as they were before it changed one:
/// put back when the write fails (`Repos::write_setting`).
struct SettingsBefore {
    look: config::Look,
    update_check: bool,
    protocol: gitops::Protocol,
    pull_requests: bool,
    watch_interval: u32,
    owners: Vec<String>,
    owners_explicit: bool,
    pinned: Vec<github::RepoSpec>,
    title: String,
    custom_title: Option<String>,
}

pub struct Repos {
    /// Every checkout the overview manages, wherever it is on disk.
    pub checkouts: Vec<PathBuf>,
    /// The folder the Add dialog offers for a new clone: the last one used.
    pub clone_dir: PathBuf,
    owners_explicit: bool,
    /// The open folder dialog.
    pub prompt: Option<PathPrompt<Purpose>>,
    /// Checkouts a running remove is deleting.
    #[doc(hidden)]
    pub removing: Vec<PathBuf>,
    /// Which group each checkout is in. Groups only sort the overview.
    pub placement: Vec<(PathBuf, String)>,
    /// Groups that are folded shut. An empty name is "no group".
    pub collapsed: Vec<String>,
    /// The open group dialog.
    pub group_prompt: Option<GroupPrompt>,
    /// The open dialog for the address on another service.
    pub service_prompt: Option<ServicePrompt>,
    /// The open actions menu.
    pub menu: Option<Menu>,
    /// The open menu of a fork.
    fork_menu: Option<ForkMenu>,
    /// The open fork overview. It stays under the dialogs opened from it.
    pub forks: Option<ForksView>,
    #[doc(hidden)]
    pub forks_generation: u64,
    /// Made-up forks a held session shows, by repository (`hold_forks`).
    held_forks: HashMap<String, gitops::ForkList>,
    pub title: String,
    pub custom_title: Option<String>,
    pub config_path: PathBuf,
    pub form: Option<Form>,
    pub owners: Vec<String>,
    pub pinned: Vec<github::RepoSpec>,
    pub protocol: gitops::Protocol,
    pub installed: Vec<LocalRepo>,
    pub remotes: Vec<RemoteRepo>,
    pub remotes_state: RemoteState,
    pub catalog_warning: Option<String>,
    pub selected: Option<String>,
    pub add_selected: Option<String>,
    /// Repositories ticked with Space in Add. Enter clones all of them.
    pub add_marked: Vec<RemoteRepo>,
    /// Installed repositories ticked with Space, by folder. Update, Remove
    /// and Open act on all of them.
    pub marked: Vec<String>,
    /// What waits for the running task to finish, oldest first.
    pub queue: VecDeque<Queued>,
    /// The user hid the progress dialog of a run. Queued runs that follow
    /// stay out of the way too.
    dialog_hidden: bool,
    pub mode: Mode,
    pub sort: SortMode,
    pub list_filter: String,
    pub add_filter: String,
    pub list_scroll: usize,
    pub add_scroll: usize,
    /// The running update or clone, or the last one that ran.
    pub job: Option<Job>,
    /// The job is a fetch of forks: what the lines of its task running now
    /// said. None for every other job. Set by `start_fork_job` and
    /// `hold_fork_job`, cleared by `start_job`: code that assigns `job`
    /// itself bypasses it, and only tests do that.
    fork_watch: Option<ForkWatch>,
    pub status: String,
    pub status_error: bool,
    /// How often the status has been said: one more each time `notice`
    /// sets it, the same words again too (`status_stamp`).
    status_stamp: u64,
    pub busy: bool,
    pub fetching: bool,
    /// What the status line said when the work now `busy` began: the
    /// title of its row in `running` when it has no job (a deletion from
    /// disk, the automatic pull).
    work_label: String,
    pub tick: u64,
    pub should_quit: bool,
    /// Look for a newer version at startup: the setting, kept to be saved.
    update_check: bool,
    /// Checkouts that are pulled on a timer while the program runs.
    pub watched: Vec<PathBuf>,
    /// Minutes between those pulls.
    pub watch_interval: u32,
    /// Every fetch also saves the commits of all pull requests.
    pub pull_requests: bool,
    /// Pull requests on GitHub by state, by "owner/name" in lowercase.
    pub pulls: HashMap<String, github::PullCounts>,
    pulls_generation: u64,
    /// Pull requests the remote has that a checkout has not saved, as the
    /// last fetch found them, by the path of the checkout.
    pub pulls_pending: HashMap<PathBuf, gitops::PendingPulls>,
    /// When the next automatic pull is due.
    #[doc(hidden)]
    pub watch_due: Instant,
    /// Nothing runs and nothing is written: set by `hold_work`, and by
    /// `reading` once its first read has started.
    work_held: bool,
    /// A player plays what a held session is asked to run
    /// (`held_player`). Never set by the terminal app.
    player_listens: bool,
    /// The run a held session was asked for that the player starts now,
    /// as a live session would start it at once (`take_held_wish`).
    held_wish: Option<HeldWish>,
    /// The runs a held session was asked for while its run played,
    /// oldest first, as the live `queue` keeps them.
    held_queue: VecDeque<HeldWish>,
    /// Cancel was asked while a held run played, for its player
    /// (`take_held_cancel`).
    held_cancel: bool,
    /// `take_held_wish` gave a wish that waited in `held_queue`: the run
    /// started for it keeps a hidden dialog hidden, as `start_queued` does.
    held_from_queue: bool,
    /// GitHub is not asked for the catalog or the pull request counts,
    /// while local work runs as always: set by `testing::hold_github`, for
    /// the tests that run real work on checkouts whose origin names GitHub.
    github_held: bool,
    /// Where a token for GitHub comes from: `github::token`, or a test's own
    /// (`testing::token_source`). Never asked while GitHub is held.
    token_source: fn() -> Option<String>,
    /// A fetch of forks takes these accounts and addresses (the
    /// original's among them) in place of GitHub's list of forks (the
    /// token is asked as for every run): set only by `testing::local_forks`, for tests
    /// whose forks are folders on this disk. None otherwise.
    local_forks: Option<Vec<(String, String)>>,
    /// Which run `job` is (`job_stamp`).
    job_stamp: u64,
    /// The remotes of the checkout the service dialog is open for, with
    /// their addresses: read once when it opens.
    service_remotes: Vec<(String, String)>,
    /// The run is a push to another service: a cancel of it says what
    /// stays there.
    push_running: bool,
    /// The running job said it did all it had to do (`Msg::RanToTheEnd`).
    job_whole: bool,
    /// What the status line said before an automatic pull took it over.
    /// A pull that brings nothing puts it back.
    watch_status: Option<(String, bool)>,
    /// The shell's settings, kept to be saved with the rest.
    shell: config::ShellPrefs,
    /// The window's look, kept to be saved with the rest. Not used here.
    look: config::Look,
    generation: u64,
    remote_generation: u64,
    status_pending: usize,
    /// Set at startup: fetch once the first local read is done.
    fetch_after_read: bool,
    /// Repositories of accounts looked up from the Add search, by lowercase name.
    lookups: HashMap<String, Result<Vec<RemoteRepo>, String>>,
    lookup_due: Option<(String, Instant)>,
    lookup_running: Option<String>,
    pub job_close_at: Option<Instant>,
    /// When the last fetch of every repository ended well. None until
    /// one has; a held session is given it (`hold_fetched`).
    fetched_at: Option<Instant>,
    /// Rows of the round of status checks under way whose fetch reached
    /// their remote.
    round_fetched: usize,
    worker: Worker<Msg>,
    /// The settings as this program last read or wrote them. A save writes
    /// only what changed since, so what another DevAssist changed in the
    /// file stays. None writes everything: the settings changed at startup
    /// and are not in the file yet.
    last_saved: Option<config::Saved>,
    /// One more each time a setting changes here (`settings_stamp`).
    settings_stamp: u64,
    /// Who is signed in to GitHub, as last asked (`ask_who_is_signed_in`).
    signed_in: github::SignedIn,
    /// Whether that was asked in this run: it is asked once.
    signed_in_asked: bool,
    /// What a held session answers when asked who is signed in
    /// (`hold_signed_in`): a demo's made-up account.
    held_signed_in: github::SignedIn,
    /// How who is signed in is asked: `github::signed_in_now` (which may
    /// run `gh` and asks GitHub), or a test's own (`testing::sign_in_source`).
    sign_in: fn() -> github::SignedIn,
    /// How often GitHub's list was asked to be read again, held or not:
    /// for the tests that a failed write asks nothing.
    #[cfg(test)]
    catalog_asks: usize,
}

impl Repos {
    pub fn new(settings: Settings) -> Self {
        let first_run = settings.first_run;
        let unsaved = settings.unsaved;
        let mut app = Self::empty(settings);
        app.reload_lists(false, false);
        app.fetch_after_read = true;
        if unsaved {
            // Checkouts taken over at startup go into the settings file.
            app.save_config();
        }
        if first_run {
            app.open_settings(true);
            if app.owners.is_empty() {
                app.worker.spawn(|tx| {
                    let _ = tx.send(Msg::Login(github::current_login()));
                });
            }
        }
        app
    }

    /// Reads the checkouts as they are on disk and changes none of them:
    /// no fetch, no automatic pull, no settings dialog, and the settings
    /// file is not written. For a run that only looks, such as a picture
    /// of the window.
    pub fn reading(settings: Settings) -> Self {
        let mut app = Self::empty(settings);
        // The first read runs as it always did, then everything is held.
        app.reload_lists(false, false);
        app.hold_work();
        app
    }

    /// Holds all work from now on, for a run that only shows: nothing is
    /// started or queued, nothing is fetched or pulled, GitHub is not
    /// asked, no folder, page or clipboard is touched, and the settings
    /// file is not written. What was asked for says `HELD` on the status
    /// line. Menus, dialogs, ticks, the highlight, sort, filter, folding
    /// and groups work as always, and the local read of the rows goes on.
    pub fn hold_work(&mut self) {
        self.work_held = true;
        self.queue.clear();
        self.lookup_due = None;
        self.fetch_after_read = false;
        // No catalog read was asked for, and none will be: nothing is
        // loading. One already asked for (by `reading`) is left to land.
        if self.remote_generation == 0 && self.remotes_state == RemoteState::Loading {
            self.remotes_state = RemoteState::Ready;
        }
    }

    /// Whether `hold_work` holds all work.
    pub fn work_held(&self) -> bool {
        self.work_held
    }

    /// When work is held, says so on the status line and returns true:
    /// the caller then does nothing.
    fn held(&mut self) -> bool {
        if self.work_held {
            self.notice(HELD, false);
        }
        self.work_held
    }

    /// Whether a player `listens` to this session: one that plays a
    /// pretend run of what a held session is asked for, such as a demo's.
    /// While one listens, a held session asked to update repositories or
    /// to fetch, update or clone forks hands that over (`take_held_wish`)
    /// instead of saying the held notice; every other held action says it
    /// as before. A player that stops listening drops what it was handed
    /// and had not taken; it ends its run first (`end_held_job`), since
    /// nothing else ends it. Outside a held session it changes nothing.
    pub fn held_player(&mut self, listens: bool) {
        self.player_listens = listens;
        if !listens {
            self.held_wish = None;
            self.held_queue.clear();
            self.held_cancel = false;
            self.held_from_queue = false;
        }
    }

    /// With a player listening to a held session, hands it `wish` and
    /// returns true: the caller then does nothing else. `task` is what a
    /// live session would run for it. As a live session would start it
    /// at once, the wish waits silently for the player; while a held run
    /// plays, or another wish waits, it is queued with the live queue's
    /// words. Without a player, or live, it returns false.
    fn hand_over(&mut self, wish: HeldWish, task: &Queued) -> bool {
        if !self.hands_over() {
            return false;
        }
        if self.held_running() || self.held_wish.is_some() || !self.held_queue.is_empty() {
            self.held_queue.push_back(wish);
            let words = queued_words(&task.label(), self.held_queue.len());
            self.notice(words, false);
        } else {
            self.held_wish = Some(wish);
        }
        true
    }

    /// A held session that a player listens to: what it can play is
    /// handed over (`hand_over`) instead of held.
    fn hands_over(&self) -> bool {
        self.work_held && self.player_listens
    }

    /// A held session has a run on screen that has not ended: a player's,
    /// or one the story gave.
    fn held_running(&self) -> bool {
        self.work_held && self.job.as_ref().is_some_and(Job::running)
    }

    /// The run a held session was asked for, for its player to play
    /// (`held_player`), once: after that it is gone. A run asked while a
    /// held run played waits, as the live queue does, until that run has
    /// ended (`end_held_job`) and, when it failed, until its dialog is
    /// closed; the run the player then starts (`hold_job`,
    /// `hold_forks_job`) keeps a dialog the person hid hidden, as the live
    /// queue keeps it. Rows that left the list meanwhile (Forget) are no
    /// longer named, and a wish that names none is dropped, as a live run
    /// acts only on the rows still there. None when nothing waits or
    /// nothing may start yet.
    pub fn take_held_wish(&mut self) -> Option<HeldWish> {
        while let Some(wish) = self.held_wish.take() {
            if let Some(wish) = self.still_named(wish) {
                self.held_from_queue = false;
                return Some(wish);
            }
        }
        if self.held_running() || self.failed_on_screen() {
            return None;
        }
        while let Some(wish) = self.held_queue.pop_front() {
            if let Some(wish) = self.still_named(wish) {
                self.held_from_queue = true;
                return Some(wish);
            }
        }
        None
    }

    /// `wish` with only the rows still on the list; None when it names
    /// none of them.
    fn still_named(&self, wish: HeldWish) -> Option<HeldWish> {
        let there = |name: &String| self.installed.iter().any(|repo| &repo.folder == name);
        let kept = |names: Vec<String>| {
            let names: Vec<String> = names.into_iter().filter(there).collect();
            (!names.is_empty()).then_some(names)
        };
        match wish {
            HeldWish::Update { names, skipped } => {
                kept(names).map(|names| HeldWish::Update { names, skipped })
            }
            HeldWish::AllForks(names) => kept(names).map(HeldWish::AllForks),
            HeldWish::ForksOf(name) => there(&name).then_some(HeldWish::ForksOf(name)),
            HeldWish::CloneForks(name) => there(&name).then_some(HeldWish::CloneForks(name)),
        }
    }

    /// Whether Cancel was asked for the held run that plays, since this
    /// was last asked: true once, for its player, which then ends the run
    /// (`end_held_job`). Always false without a player.
    pub fn take_held_cancel(&mut self) -> bool {
        std::mem::take(&mut self.held_cancel)
    }

    /// A tool that reads no folder and calls no network.
    pub fn offline(settings: Settings) -> Self {
        let first_run = settings.first_run;
        let mut app = Self::empty(settings);
        app.remotes_state = RemoteState::Ready;
        if first_run {
            app.open_settings(true);
        }
        app
    }

    #[doc(hidden)]
    pub fn empty(settings: Settings) -> Self {
        let unsaved = settings.unsaved;
        let mut app = Self {
            checkouts: settings.checkouts,
            clone_dir: settings.clone_dir,
            owners_explicit: settings.owners_explicit,
            prompt: None,
            removing: Vec::new(),
            placement: settings.placement,
            collapsed: settings.collapsed,
            group_prompt: None,
            service_prompt: None,
            menu: None,
            fork_menu: None,
            forks: None,
            forks_generation: 0,
            held_forks: HashMap::new(),
            title: settings.title,
            custom_title: settings.custom_title,
            config_path: settings.config_path,
            form: None,
            owners: settings.owners,
            pinned: settings.pinned,
            protocol: settings.protocol,
            installed: Vec::new(),
            remotes: Vec::new(),
            remotes_state: RemoteState::Loading,
            catalog_warning: None,
            selected: None,
            add_selected: None,
            add_marked: Vec::new(),
            marked: Vec::new(),
            queue: VecDeque::new(),
            dialog_hidden: false,
            mode: Mode::List,
            sort: SortMode::Name,
            list_filter: String::new(),
            add_filter: String::new(),
            list_scroll: 0,
            add_scroll: 0,
            job: None,
            fork_watch: None,
            job_close_at: None,
            status: "Looking for repositories…".to_string(),
            status_error: false,
            status_stamp: 0,
            busy: false,
            fetching: false,
            work_label: String::new(),
            tick: 0,
            should_quit: false,
            update_check: settings.update_check,
            watched: settings.watched,
            watch_interval: settings.watch_interval,
            pull_requests: settings.pull_requests,
            // The first pull runs as soon as the startup check is done.
            watch_due: Instant::now(),
            work_held: false,
            player_listens: false,
            held_wish: None,
            held_queue: VecDeque::new(),
            held_cancel: false,
            held_from_queue: false,
            github_held: false,
            token_source: github::token,
            local_forks: None,
            job_stamp: 0,
            service_remotes: Vec::new(),
            push_running: false,
            job_whole: false,
            watch_status: None,
            pulls: HashMap::new(),
            pulls_generation: 0,
            pulls_pending: HashMap::new(),
            shell: settings.shell,
            look: settings.look,
            generation: 0,
            remote_generation: 0,
            status_pending: 0,
            fetch_after_read: false,
            lookups: HashMap::new(),
            lookup_due: None,
            lookup_running: None,
            fetched_at: None,
            round_fetched: 0,
            worker: Worker::default(),
            last_saved: None,
            settings_stamp: 0,
            signed_in: github::SignedIn::NotAsked,
            signed_in_asked: false,
            held_signed_in: github::SignedIn::NotAsked,
            sign_in: default_sign_in(),
            #[cfg(test)]
            catalog_asks: 0,
        };
        if !unsaved {
            app.last_saved = Some(app.saved());
        }
        app
    }

    pub fn drain(&mut self) -> bool {
        let started = self.start_due_lookup() | self.close_finished_job();
        let messages = self.worker.drain();
        let arrived = !messages.is_empty();
        for message in messages {
            self.on_msg(message);
        }
        let next = self.start_queued();
        let watch = !next && self.start_due_watch();
        arrived || started || next || watch
    }

    pub fn waiting(&self) -> bool {
        self.busy
            || self.fetching
            || self.status_pending > 0
            || self.remotes_state == RemoteState::Loading
            || self.lookup_due.is_some()
            || self.lookup_running.is_some()
            || self.job_close_at.is_some()
            || !self.queue.is_empty()
    }

    /// How many clones have something to bring in, on any branch.
    fn behind_count(&self) -> usize {
        self.installed
            .iter()
            .filter(|repo| repo.sync_counts().1 > 0)
            .count()
    }

    /// How many clones there are and how many have something to bring in,
    /// as the terminal's welcome screen says it: "1 clone", "12 clones",
    /// "12 clones · 2 behind".
    pub fn tool_summary(&self) -> String {
        let mut summary = clones_words(self.installed.len());
        let behind = self.behind_count();
        if behind > 0 {
            summary.push_str(&format!(" · {behind} behind"));
        }
        summary
    }

    /// The first check of the clones runs: nothing was fetched yet, and
    /// a read or a fetch of the rows is under way.
    fn first_check_runs(&self) -> bool {
        self.fetched_at.is_none() && (self.fetching || self.status_pending > 0)
    }

    /// Home's headline: "2 of your 12 clones are behind", "1 of your 12
    /// clones is behind", "Your 12 clones are up to date", "Your clone is
    /// up to date", "Your clone is behind", "No clones yet", and
    /// "Checking your clones…" while the first check runs. Until a fetch
    /// has reached a remote nothing is said to be up to date: "You have 12
    /// clones", "You have 1 clone" (what is known to be behind is said).
    /// Part of `home_words`, which the window calls; kept as the plan's
    /// named interface and for the tests.
    pub fn home_headline(&self) -> String {
        self.headline_for(self.behind_count())
    }

    /// The state on Home's Repositories card, and whether anything is
    /// behind (it is then said in the warning colour): "12 clones, 2
    /// behind", else "12 clones", "1 clone" or "No clones yet". Part of
    /// `home_words`, as `home_headline` is.
    pub fn home_state(&self) -> (String, bool) {
        self.state_for(self.behind_count())
    }

    /// Everything Home says of the clones as of `now`, the clones walked
    /// once: the headline (`home_headline`), the Repositories card's state
    /// and whether anything is behind (`home_state`), and when they were
    /// last fetched (`fetched_words`).
    pub fn home_words(&self, now: Instant) -> HomeWords {
        let behind = self.behind_count();
        let (state, any_behind) = self.state_for(behind);
        HomeWords {
            headline: self.headline_for(behind),
            state,
            behind: any_behind,
            fetched: self.fetched_words(now),
        }
    }

    /// The headline when `behind` clones are behind.
    fn headline_for(&self, behind: usize) -> String {
        let clones = self.installed.len();
        if clones == 0 {
            return "No clones yet".to_string();
        }
        if self.first_check_runs() {
            return "Checking your clones…".to_string();
        }
        if self.fetched_at.is_none() && behind == 0 {
            return format!("You have {}", clones_words(clones));
        }
        match (clones, behind) {
            (1, 0) => "Your clone is up to date".to_string(),
            (1, _) => "Your clone is behind".to_string(),
            (_, 0) => format!("Your {clones} clones are up to date"),
            (_, 1) => format!("1 of your {clones} clones is behind"),
            (_, behind) => format!("{behind} of your {clones} clones are behind"),
        }
    }

    /// The card's state when `behind` clones are behind.
    fn state_for(&self, behind: usize) -> (String, bool) {
        let clones = self.installed.len();
        if clones == 0 {
            return ("No clones yet".to_string(), false);
        }
        match behind {
            0 => (clones_words(clones), false),
            behind => (format!("{}, {behind} behind", clones_words(clones)), true),
        }
    }

    /// When the last fetch of every clone ended well, as of `now`:
    /// "Fetched just now." under a minute, "Fetched 2 minutes ago.",
    /// "Fetched 3 hours ago.", or "Not fetched yet." before one has.
    pub fn fetched_words(&self, now: Instant) -> String {
        let Some(at) = self.fetched_at else {
            return "Not fetched yet.".to_string();
        };
        let minutes = now.saturating_duration_since(at).as_secs() / 60;
        match (minutes, minutes / 60) {
            (0, _) => "Fetched just now.".to_string(),
            (1, _) => "Fetched 1 minute ago.".to_string(),
            (minutes, 0) => format!("Fetched {minutes} minutes ago."),
            (_, 1) => "Fetched 1 hour ago.".to_string(),
            (_, hours) => format!("Fetched {hours} hours ago."),
        }
    }

    /// How long after `now` `fetched_words` next says something else
    /// (`fetched_words_change`); None before any fetch, when it never does.
    pub fn fetched_words_change(&self, now: Instant) -> Option<Duration> {
        self.fetched_at
            .map(|at| fetched_words_change(now.saturating_duration_since(at)))
    }

    /// Gives a held session a fetch that ended `ago`, as a story tells it
    /// (`fetched_words`). A live session gets nothing here.
    pub fn hold_fetched(&mut self, ago: Duration) {
        if !self.work_held {
            return;
        }
        let now = Instant::now();
        self.fetched_at = Some(now.checked_sub(ago).unwrap_or(now));
    }

    /// Gives a held session `wish` as one that waits behind the others,
    /// as a story tells it (`running`): nothing is said and nothing else
    /// changes, as when a player was handed it while a run played. A
    /// player that listens takes it in its turn (`take_held_wish`). A
    /// live session gets nothing here.
    pub fn hold_waiting(&mut self, wish: HeldWish) {
        if self.work_held {
            self.held_queue.push_back(wish);
        }
    }

    /// What runs and what waits, as Home and the Queue list it: first the
    /// run that runs now, when one does, or else the work the core does
    /// without a job (`RunState::Working`: the fetch at start, a refresh,
    /// a deletion from disk, the automatic pull), titled with what the
    /// status line said when it began; then every waiting task in the
    /// order it starts, a held session's waiting wishes too, each titled
    /// by its label with its first letter in upper case ("Update api").
    /// The whole of `running_at`, which the window calls; kept as the
    /// list's named interface and for the tests.
    pub fn running(&self) -> Vec<Running> {
        self.running_at(0..self.running_len())
    }

    /// How many rows `running` has, without building them.
    pub fn running_len(&self) -> usize {
        usize::from(self.run_shown().is_some() || self.works_without_job()) + self.waiting_count()
    }

    /// The core works and no job runs: what runs is shown by no dialog.
    fn works_without_job(&self) -> bool {
        (self.busy || self.fetching) && self.run_shown().is_none()
    }

    /// The title of the work without a job (`works_without_job`): what the
    /// status line said when it began.
    fn work_title(&self) -> String {
        if self.busy {
            self.work_label.clone()
        } else {
            checking_words(self.installed.len())
        }
    }

    /// The rows of `running` in `range` alone, the others not built: as
    /// many as there are of them (none past the end).
    pub fn running_at(&self, range: std::ops::Range<usize>) -> Vec<Running> {
        let end = range.end.min(self.running_len());
        let start = range.start.min(end);
        let mut rows = Vec::with_capacity(end - start);
        let run = self.run_shown();
        let working = self.works_without_job();
        if start == 0 && end > 0 {
            if let Some(job) = run {
                rows.push(Running {
                    title: job.title.clone(),
                    state: run_now(job),
                });
            } else if working {
                rows.push(Running {
                    title: self.work_title(),
                    state: RunState::Working,
                });
            }
        }
        // The waiting rows wanted, counted from the first waiting one: the
        // live queue's, then the held ones.
        let first = usize::from(run.is_some() || working);
        let (from, to) = (start.max(first) - first, end.saturating_sub(first));
        let live = self.queue.len();
        let labels = self
            .queue
            .range(from.min(live)..to.min(live))
            .map(Queued::label)
            .chain(
                self.held_queue
                    .range(from.saturating_sub(live)..to.saturating_sub(live))
                    .map(HeldWish::label),
            );
        rows.extend(labels.map(|label| Running {
            title: first_upper(&label),
            state: RunState::Waiting,
        }));
        rows
    }

    /// The run `running` lists first: the job, while it runs.
    fn run_shown(&self) -> Option<&Job> {
        self.job.as_ref().filter(|job| job.running())
    }

    /// How many rows of `running` wait, without building them.
    pub fn waiting_count(&self) -> usize {
        self.queue.len() + self.held_queue.len()
    }

    /// The installed repositories the filter lets through, sorted.
    fn sorted_matches(&self) -> Vec<&LocalRepo> {
        let filter = self.list_filter.trim().to_lowercase();
        let mut repos: Vec<&LocalRepo> = self
            .installed
            .iter()
            .filter(|repo| list_matches(repo, &filter))
            .collect();
        if self.sort == SortMode::NeedsUpdate {
            // Each key is worked out once, not at every comparison; the
            // sort is stable either way, so the order is the same.
            repos.sort_by_cached_key(|repo| {
                (
                    std::cmp::Reverse(gitops::attention_rank(repo)),
                    repo.folder.to_lowercase(),
                )
            });
        }
        repos
    }

    /// The lines of the overview. Without groups that is the repositories.
    /// With groups, each group has a header and its repositories under it,
    /// in the order of the group names; what is in no group comes last.
    /// A folded group shows its header only. A filter unfolds everything.
    pub fn rows(&self) -> Vec<Row<'_>> {
        let repos = self.sorted_matches();
        if !self.has_groups() {
            return repos.into_iter().map(Row::Repo).collect();
        }
        let filtering = self.list_filtering();
        let mut names: Vec<String> = Vec::new();
        for repo in &repos {
            if !repo.group.is_empty() && !names.contains(&repo.group) {
                names.push(repo.group.clone());
            }
        }
        names.sort_by_key(|name| name.to_lowercase());
        if repos.iter().any(|repo| repo.group.is_empty()) {
            names.push(String::new());
        }
        let mut rows = Vec::new();
        for name in names {
            let members: Vec<&LocalRepo> = repos
                .iter()
                .copied()
                .filter(|repo| repo.group == name)
                .collect();
            let collapsed = !filtering && self.collapsed.contains(&name);
            rows.push(Row::Group {
                name,
                repos: members.len(),
                incoming: members.iter().filter(|repo| repo.has_incoming()).count(),
                collapsed,
            });
            if !collapsed {
                rows.extend(members.into_iter().map(Row::Repo));
            }
        }
        rows
    }

    /// The repositories the overview shows, in its order.
    pub fn visible_installed(&self) -> Vec<&LocalRepo> {
        self.rows()
            .into_iter()
            .filter_map(|row| match row {
                Row::Repo(repo) => Some(repo),
                Row::Group { .. } => None,
            })
            .collect()
    }

    fn has_groups(&self) -> bool {
        self.installed.iter().any(|repo| !repo.group.is_empty())
    }

    /// The groups in use, by name.
    pub fn groups(&self) -> Vec<String> {
        let mut names: Vec<String> = Vec::new();
        for repo in &self.installed {
            if !repo.group.is_empty() && !names.contains(&repo.group) {
                names.push(repo.group.clone());
            }
        }
        names.sort_by_key(|name| name.to_lowercase());
        names
    }

    /// The group whose header is highlighted.
    pub fn selected_group(&self) -> Option<String> {
        self.selected
            .as_ref()?
            .strip_prefix(GROUP_KEY)
            .map(str::to_string)
    }

    /// The repositories of a group that the filter lets through.
    fn group_members(&self, group: &str) -> Vec<String> {
        self.sorted_matches()
            .into_iter()
            .filter(|repo| repo.group == group)
            .map(|repo| repo.folder.clone())
            .collect()
    }

    /// Reads the listed checkouts again and puts each into its group.
    fn load_rows(&mut self) {
        self.installed = gitops::load(&self.checkouts);
        self.assign_groups();
    }

    pub fn assign_groups(&mut self) {
        for repo in &mut self.installed {
            repo.group = self
                .placement
                .iter()
                .find(|(path, _)| paths::same_path(path, &repo.path))
                .map(|(_, group)| group.clone())
                .unwrap_or_default();
        }
    }

    /// Rows of the Add dialog: the default accounts filtered by the search,
    /// plus the repositories of an account named in the search.
    pub fn add_list(&self) -> Vec<RemoteRepo> {
        let query = self.add_query();
        let wanted = |repo: &RemoteRepo| {
            remote_matches(repo, &self.add_filter)
                || query
                    .as_ref()
                    .is_some_and(|query| account_matches(repo, query))
        };
        let mut remotes: Vec<RemoteRepo> = self
            .remotes
            .iter()
            .filter(|repo| wanted(repo))
            .cloned()
            .collect();
        if let Some(query) = &query
            && let Some(Ok(found)) = self.lookups.get(&query.owner.to_ascii_lowercase())
        {
            for repo in found.iter().filter(|repo| account_matches(repo, query)) {
                if !remotes
                    .iter()
                    .any(|listed| listed.id().eq_ignore_ascii_case(&repo.id()))
                {
                    remotes.push(repo.clone());
                }
            }
        }
        remotes.sort_by(|a, b| {
            a.archived.cmp(&b.archived).then(
                a.name
                    .to_lowercase()
                    .cmp(&b.name.to_lowercase())
                    .then(a.owner.to_lowercase().cmp(&b.owner.to_lowercase())),
            )
        });
        if let Some(spec) = github::parse_repo_spec(&self.add_filter) {
            let listed = remotes.iter().any(|repo| repo.matches_spec(&spec));
            if !listed {
                remotes.insert(0, RemoteRepo::direct(spec));
            }
        }
        remotes
    }

    /// The account the Add search names, as in `owner/` or a GitHub link.
    pub fn add_account(&self) -> Option<String> {
        self.add_query().map(|query| query.owner)
    }

    /// A plain search word that could be an account. Tab lists it.
    pub fn add_word(&self) -> Option<String> {
        let word = self.add_filter.trim();
        let plain = !word.is_empty()
            && word.len() <= 39
            && word
                .chars()
                .all(|ch| ch.is_ascii_alphanumeric() || ch == '-');
        (plain && github::valid_account(word)).then(|| word.to_string())
    }

    pub fn add_status(&self) -> AddStatus {
        self.add_status_with(true)
    }

    /// `add_status` without its hint at a key: where Tab lists the
    /// typed word as an account, that part is left out. For a window,
    /// where Tab moves the focus.
    pub fn add_status_plain(&self) -> AddStatus {
        self.add_status_with(false)
    }

    /// Add's status line, with or without the hint that Tab lists the
    /// typed word.
    fn add_status_with(&self, tab_hint: bool) -> AddStatus {
        let plain = |text: String| AddStatus {
            text,
            error: false,
            busy: false,
        };
        let failed = |text: String| AddStatus {
            text,
            error: true,
            busy: false,
        };
        let loading = |text: String| AddStatus {
            text,
            error: false,
            busy: true,
        };
        if let Some(query) = self.add_query()
            && !self.in_catalog(&query.owner)
        {
            let site = format!("github.com/{}", query.owner);
            return match self.lookups.get(&query.owner.to_ascii_lowercase()) {
                Some(Ok(repos)) => {
                    let cloned = repos.iter().filter(|repo| self.is_installed(repo)).count();
                    plain(format!(
                        "{site} · {} · {cloned} cloned",
                        count_label(repos.len())
                    ))
                }
                Some(Err(err)) => failed(err.clone()),
                // Held, no lookup is started: nothing is loading. One that
                // was already running is left to land.
                None if self.work_held
                    && self.lookup_running.as_deref()
                        != Some(query.owner.to_ascii_lowercase().as_str()) =>
                {
                    plain(HELD.to_string())
                }
                None => loading(format!("Loading {site}…")),
            };
        }
        match &self.remotes_state {
            RemoteState::Loading => loading("Loading repositories from GitHub…".to_string()),
            RemoteState::Failed(err) => failed(err.clone()),
            RemoteState::Ready => {
                let other = match self.add_word() {
                    Some(word) if tab_hint => Some(format!("tab lists github.com/{word}")),
                    Some(_) => None,
                    None => Some("type owner/ or paste a link to list any account".to_string()),
                };
                let other = other.map(|other| format!(" · {other}")).unwrap_or_default();
                if self.owners.is_empty() && self.pinned.is_empty() {
                    return plain(format!("No default account{other}"));
                }
                let cloned = self
                    .remotes
                    .iter()
                    .filter(|repo| self.is_installed(repo))
                    .count();
                plain(format!(
                    "{} · {cloned} cloned{other}",
                    count_label(self.remotes.len())
                ))
            }
        }
    }

    pub fn add_empty_message(&self) -> String {
        if let Some(query) = self.add_query()
            && !self.in_catalog(&query.owner)
        {
            return match self.lookups.get(&query.owner.to_ascii_lowercase()) {
                Some(Ok(repos)) if repos.is_empty() => format!(
                    "github.com/{} has no repositories you can see.",
                    query.owner
                ),
                Some(Ok(_)) => "Nothing matches that search.".to_string(),
                _ => String::new(),
            };
        }
        match &self.remotes_state {
            RemoteState::Loading | RemoteState::Failed(_) => String::new(),
            RemoteState::Ready if self.add_filter.is_empty() => {
                "Type owner/repo, owner/ for a whole account, or paste a GitHub link.".to_string()
            }
            RemoteState::Ready => match self.add_word() {
                Some(word) => {
                    format!("Nothing in your list matches. Press Enter to list github.com/{word}.")
                }
                None => "Nothing matches that search.".to_string(),
            },
        }
    }

    /// Where Add looks, for its title: the account the search names, the
    /// one default account, or GitHub.
    pub fn add_source(&self) -> String {
        if let Some(owner) = self.add_account() {
            return format!("github.com/{owner}");
        }
        match self.owners.as_slice() {
            [owner] => format!("github.com/{owner}"),
            _ => "GitHub".to_string(),
        }
    }

    fn add_query(&self) -> Option<AccountQuery> {
        github::parse_account_query(&self.add_filter)
    }

    /// The default accounts already hold this account's repositories.
    fn in_catalog(&self, owner: &str) -> bool {
        self.owners
            .iter()
            .any(|item| item.eq_ignore_ascii_case(owner))
    }

    pub fn missing_count(&self) -> usize {
        self.remotes
            .iter()
            .filter(|repo| !self.is_installed(repo))
            .count()
    }

    pub fn about(&self, repo: &LocalRepo) -> String {
        if let Some(description) = self
            .remotes
            .iter()
            .find(|remote| {
                remote.owner.eq_ignore_ascii_case(&repo.owner)
                    && remote.name.eq_ignore_ascii_case(&repo.repo)
            })
            .map(|remote| remote.description.clone())
            .filter(|text| !text.is_empty())
        {
            return description;
        }
        String::new()
    }

    pub fn is_marked(&self, remote: &RemoteRepo) -> bool {
        let id = remote.id();
        self.add_marked
            .iter()
            .any(|marked| marked.id().eq_ignore_ascii_case(&id))
    }

    /// Ticks or unticks the highlighted row, then moves down so Space can
    /// be pressed again. A repository that is already cloned is skipped.
    pub fn toggle_mark(&mut self) {
        let Some(id) = self.add_selected.clone() else {
            return;
        };
        let Some(remote) = self
            .add_list()
            .into_iter()
            .find(|repo| repo.id().eq_ignore_ascii_case(&id))
        else {
            return;
        };
        if let Some(index) = self
            .add_marked
            .iter()
            .position(|marked| marked.id().eq_ignore_ascii_case(&id))
        {
            self.add_marked.remove(index);
        } else if !self.is_installed(&remote) {
            self.add_marked.push(remote);
        }
        self.move_by(1);
    }

    /// Highlights the found repository `id` ("owner/name"). Nothing when
    /// Add is closed or `id` is not on its list.
    pub fn pick_add(&mut self, id: &str) {
        if self.mode != Mode::Add {
            return;
        }
        if let Some(remote) = self
            .add_list()
            .into_iter()
            .find(|repo| repo.id().eq_ignore_ascii_case(id))
        {
            self.add_selected = Some(remote.id());
        }
    }

    /// Ticks or unticks the found repository `id` ("owner/name"), and
    /// leaves the highlight where it is. One already cloned is not ticked.
    /// Nothing when Add is closed or `id` is not on its list.
    pub fn toggle_add_mark_of(&mut self, id: &str) {
        if self.mode != Mode::Add {
            return;
        }
        let Some(remote) = self
            .add_list()
            .into_iter()
            .find(|repo| repo.id().eq_ignore_ascii_case(id))
        else {
            return;
        };
        if let Some(index) = self
            .add_marked
            .iter()
            .position(|marked| marked.id().eq_ignore_ascii_case(id))
        {
            self.add_marked.remove(index);
        } else if !self.is_installed(&remote) {
            self.add_marked.push(remote);
        }
    }

    pub fn is_installed(&self, remote: &RemoteRepo) -> bool {
        self.installed.iter().any(|local| {
            local.owner.eq_ignore_ascii_case(&remote.owner)
                && local.repo.eq_ignore_ascii_case(&remote.name)
        })
    }

    /// Opens the overview of the forks of the highlighted repository,
    /// read from the folder they were cloned into.
    pub fn open_forks(&mut self) {
        self.open_forks_with(true);
    }

    /// `open_forks`, whose notice for forks that are not cloned names no
    /// key. For a window.
    pub fn open_forks_plain(&mut self) {
        self.open_forks_with(false);
    }

    /// Opens the fork overview; `key_hint` says whether the notice for
    /// forks that are not cloned names the terminal's keys. Held, the
    /// forks are the ones `hold_forks` gave, and no folder is looked at.
    fn open_forks_with(&mut self, key_hint: bool) {
        self.mode = Mode::List;
        let repo = self
            .selected
            .as_ref()
            .filter(|_| self.marked.len() <= 1)
            .and_then(|folder| {
                let folder = self.marked.first().unwrap_or(folder);
                self.installed.iter().find(|repo| &repo.folder == folder)
            });
        let Some(repo) = repo else {
            self.notice("Highlight one repository to see its forks.", true);
            return;
        };
        let cloned = if self.work_held {
            self.held_forks.contains_key(&repo.folder)
        } else {
            gitops::forks_cloned(&repo.path)
        };
        if !cloned {
            let how = if key_hint {
                "Enter, then n clones them."
            } else {
                "Clone the forks does it."
            };
            self.notice(
                format!("The forks of {} are not cloned yet. {how}", repo.folder),
                true,
            );
            return;
        }
        self.forks = Some(ForksView {
            repo: repo.folder.clone(),
            path: repo.path.clone(),
            original: format!("{}/{}", repo.owner, repo.repo),
            dest: gitops::forks_folder(&repo.path).unwrap_or_default(),
            forks: Vec::new(),
            loading: false,
            error: None,
            selected: None,
            scroll: 0,
            sort: ForkSort::Changed,
            filter: String::new(),
            filtering: false,
            changed_only: false,
            base: None,
            fetched: None,
            seen: self.status_stamp,
        });
        self.load_forks();
    }

    /// Gives a held session the forks it shows for the repository `repo`
    /// (by row name), in place of a collection on disk: story data for a
    /// demo. A later list for the same repository replaces this one. A
    /// live session never looks at them.
    pub fn hold_forks(&mut self, repo: &str, list: gitops::ForkList) {
        self.held_forks.insert(repo.to_string(), list);
    }

    /// Filters the fork overview by `text`, from the top of the list. A
    /// highlighted fork the filter hides gives way as `ForksView::chosen`
    /// says. Nothing happens when the text is the same or no overview is
    /// open.
    pub fn set_fork_filter(&mut self, text: &str) {
        let Some(view) = self.forks.as_mut() else {
            return;
        };
        if view.filter == text {
            return;
        }
        view.filter = text.to_string();
        view.scroll = 0;
        self.forks_looked_at();
    }

    /// Empties the fork overview's filter and ends its typing.
    pub fn clear_fork_filter(&mut self) {
        self.set_fork_filter("");
        if let Some(view) = self.forks.as_mut() {
            view.filtering = false;
        }
    }

    /// Sorts the fork overview by `sort`, from the top of the list.
    pub fn set_fork_sort(&mut self, sort: ForkSort) {
        let Some(view) = self.forks.as_mut() else {
            return;
        };
        if view.sort != sort {
            view.sort = sort;
            view.scroll = 0;
            self.forks_looked_at();
        }
    }

    /// Shows only the forks with commits of their own, or all of them,
    /// from the top of the list.
    pub fn set_fork_changed_only(&mut self, on: bool) {
        let Some(view) = self.forks.as_mut() else {
            return;
        };
        if view.changed_only != on {
            view.changed_only = on;
            view.scroll = 0;
            self.forks_looked_at();
        }
    }

    /// Reads the fork folder of the open overview again, in the background,
    /// as the person asks: what the core said before is old news to the
    /// overview then (`fork_notice`). Held, it takes the forks
    /// `hold_forks` gave at once.
    pub fn load_forks(&mut self) {
        self.forks_looked_at();
        self.read_forks();
    }

    /// `load_forks`, which leaves what the core said news: for a read the
    /// core makes itself, as after a run.
    fn read_forks(&mut self) {
        let Some(view) = self.forks.as_mut() else {
            return;
        };
        if self.work_held {
            self.forks_generation += 1;
            match self.held_forks.get(&view.repo) {
                Some(list) => view.take(list.clone()),
                None => {
                    view.loading = false;
                    self.notice(HELD, false);
                }
            }
            return;
        }
        view.loading = true;
        view.error = None;
        self.forks_generation += 1;
        let generation = self.forks_generation;
        let path = view.path.clone();
        self.worker.spawn(move |tx| {
            let result = gitops::list_forks(&path);
            let _ = tx.send(Msg::Forks { generation, result });
        });
    }

    pub fn close_forks(&mut self) {
        self.forks = None;
        self.fork_menu = None;
        self.forks_generation += 1;
        self.mode = Mode::List;
    }

    pub fn move_fork(&mut self, delta: isize) {
        let Some(view) = self.forks.as_mut() else {
            return;
        };
        let names: Vec<String> = view
            .rows()
            .into_iter()
            .map(|fork| fork.owner.clone())
            .collect();
        let delta = delta.clamp(-(names.len() as isize), names.len() as isize);
        list::move_by(&mut view.selected, &names, delta);
        self.forks_looked_at();
    }

    /// Opens the folder with the files of the highlighted fork.
    pub fn open_fork_folder(&mut self) {
        if self.held() {
            return;
        }
        let Some((fork, dest)) = self
            .forks
            .as_ref()
            .and_then(|view| Some((view.chosen()?.clone(), view.dest.clone())))
        else {
            return;
        };
        if !fork.folder {
            self.notice(
                format!(
                    "{} has no commits of its own, so it has no folder. g opens it on GitHub.",
                    fork.owner
                ),
                true,
            );
            return;
        }
        let folder = dest.join(&fork.owner);
        match open::folder(&folder) {
            Ok(()) => self.notice(format!("Opened {}.", folder.display()), false),
            Err(err) => self.notice(err, true),
        }
    }

    pub fn open_fork_on_github(&mut self) {
        if self.held() {
            return;
        }
        let Some(fork) = self.forks.as_ref().and_then(|view| view.chosen().cloned()) else {
            return;
        };
        if fork.gone {
            self.notice(
                format!("{}/{} is no longer on GitHub.", fork.owner, fork.name),
                true,
            );
            return;
        }
        let page = format!("https://github.com/{}/{}", fork.owner, fork.name);
        match open::url(&page) {
            Ok(()) => self.notice(format!("Opened {page}."), false),
            Err(err) => self.notice(err, true),
        }
    }

    /// Fetches the forks of the repository whose overview is open.
    pub fn update_shown_forks(&mut self) {
        if let Some(repo) = self.forks.as_ref().map(|view| view.repo.clone()) {
            let task = Queued::Forks(vec![repo.clone()]);
            if self.hand_over(HeldWish::ForksOf(repo), &task) {
                return;
            }
            self.submit(task);
        }
    }

    /// Sorts the fork overview the next way.
    pub fn cycle_fork_sort(&mut self) {
        if let Some(sort) = self.forks.as_ref().map(|view| view.sort.next()) {
            self.set_fork_sort(sort);
        }
    }

    /// Shows only the forks with commits of their own, or all of them.
    pub fn toggle_fork_changed_only(&mut self) {
        if let Some(on) = self.forks.as_ref().map(|view| !view.changed_only) {
            self.set_fork_changed_only(on);
        }
    }

    /// Starts typing a new filter for the fork overview.
    pub fn start_fork_filter(&mut self) {
        let Some(view) = self.forks.as_mut() else {
            return;
        };
        view.filter.clear();
        view.filtering = true;
    }

    /// Highlights a fork in the overview, by owner, and ends the typing
    /// of its filter.
    pub fn pick_fork(&mut self, owner: &str) {
        let Some(view) = self.forks.as_mut() else {
            return;
        };
        view.selected = Some(owner.to_string());
        view.filtering = false;
        self.forks_looked_at();
    }

    pub fn is_marked_local(&self, folder: &str) -> bool {
        self.marked.iter().any(|marked| marked == folder)
    }

    /// Ticks or unticks the highlighted repository, then moves down so
    /// Space can be pressed again. On a group's header it ticks the whole
    /// group, or unticks it when all of it is ticked.
    pub fn toggle_list_mark(&mut self) {
        let names = self.list_names();
        let Some(row) = self
            .selected
            .clone()
            .filter(|row| names.contains(row))
            .or_else(|| names.first().cloned())
        else {
            return;
        };
        self.toggle_mark_of(&row);
        self.selected = Some(row);
        // The overview's highlight moves, also while Add is open over it.
        if matches!(self.mode, Mode::List | Mode::Filter | Mode::Add) {
            list::move_by(&mut self.selected, &names, 1);
        }
    }

    /// Ticks or unticks the row with this key (a repository's folder or a
    /// group's key) without moving the highlight. A group's key ticks the
    /// whole group, or unticks it when all of it is ticked. A key that is
    /// not a row changes nothing.
    pub fn toggle_mark_of(&mut self, row: &str) {
        if !self.list_names().iter().any(|name| name == row) {
            return;
        }
        if let Some(group) = row.strip_prefix(GROUP_KEY) {
            let members = self.group_members(group);
            if members.iter().all(|name| self.marked.contains(name)) {
                self.marked.retain(|marked| !members.contains(marked));
            } else {
                for name in members {
                    if !self.marked.contains(&name) {
                        self.marked.push(name);
                    }
                }
            }
        } else if let Some(index) = self.marked.iter().position(|marked| marked == row) {
            self.marked.remove(index);
        } else {
            self.marked.push(row.to_string());
        }
    }

    /// Unticks everything.
    pub fn clear_marks(&mut self) {
        self.marked.clear();
    }

    /// Highlights the row with this key (a repository's folder or a
    /// group's key). Only a row the list shows can be picked: an unknown
    /// key, or one the filter or a folded group hides, changes nothing.
    pub fn pick(&mut self, key: &str) {
        if self.list_names().iter().any(|name| name == key) {
            self.selected = Some(key.to_string());
        }
    }

    /// Ticks every repository the list shows. When they all are ticked
    /// already, unticks them.
    pub fn mark_all_visible(&mut self) {
        let names: Vec<String> = self
            .visible_installed()
            .into_iter()
            .map(|repo| repo.folder.clone())
            .collect();
        if names.iter().all(|name| self.marked.contains(name)) {
            self.marked.retain(|marked| !names.contains(marked));
            return;
        }
        for name in names {
            if !self.marked.contains(&name) {
                self.marked.push(name);
            }
        }
    }

    /// The repositories an action applies to: the ticked ones in the
    /// order they are installed, else the highlighted one, or the whole
    /// group when a group's header is highlighted.
    pub fn chosen(&self) -> Vec<String> {
        if self.marked.is_empty() {
            return match self.selected_group() {
                Some(group) => self.group_members(&group),
                None => self.selected.clone().into_iter().collect(),
            };
        }
        self.installed
            .iter()
            .filter(|repo| self.marked.contains(&repo.folder))
            .map(|repo| repo.folder.clone())
            .collect()
    }

    /// Enter in the list: folds or unfolds a group, and opens the actions
    /// menu for a repository or for what is ticked.
    pub fn enter_row(&mut self) {
        match self.selected_group() {
            Some(group) if self.marked.is_empty() => self.toggle_group(&group),
            _ => self.open_menu(),
        }
    }

    fn open_menu(&mut self) {
        let repos = self.chosen();
        if repos.is_empty() {
            self.notice("Select a repository first.", true);
            return;
        }
        // Held (a demo), no folder is looked for: the forks are cloned
        // where the story gave some (`hold_forks`), for every name chosen.
        let forks_cloned = if self.work_held {
            repos.iter().all(|name| self.held_forks.contains_key(name))
        } else {
            self.installed
                .iter()
                .filter(|repo| repos.contains(&repo.folder))
                .all(|repo| gitops::forks_cloned(&repo.path))
        };
        self.menu = Some(Menu {
            repos,
            selected: 0,
            migrate: None,
            forks_cloned,
        });
        self.mode = Mode::Menu;
    }

    /// Closes the actions menu or the menu of a fork, whichever is open,
    /// without doing anything.
    pub fn close_menu(&mut self) {
        self.menu = None;
        self.fork_menu = None;
        self.mode = Mode::List;
    }

    /// Opens the small menu of the fork of `owner` in the fork overview:
    /// the fork is highlighted, as a press on its row's button does, and
    /// the menu offers what that row's buttons do (`ForkMenuLine::of`),
    /// the first line highlighted. A fork whose row has no button opens
    /// no menu; an owner the overview does not show changes nothing, and
    /// so does any call while the overview is not what is shown (a dialog
    /// or a menu is open: `Mode::List` only). A held session opens it too:
    /// its lines answer as the buttons do.
    pub fn open_fork_menu(&mut self, owner: &str) {
        if self.mode != Mode::List {
            return;
        }
        let Some(lines) = self
            .forks
            .as_ref()
            .and_then(|view| view.rows().into_iter().find(|fork| fork.owner == owner))
            .map(ForkMenuLine::of)
        else {
            return;
        };
        self.pick_fork(owner);
        let Some(first) = lines.first().copied() else {
            return;
        };
        self.menu = None;
        self.fork_menu = Some(ForkMenu {
            fork: owner.to_string(),
            selected: first,
        });
        self.mode = Mode::ForkMenu;
    }

    /// The open menu of a fork: for which fork, and its lines (never
    /// none). None while it is closed, while the overview no longer shows
    /// its fork, or while its fork offers no line (a read took its last
    /// one away), so an interface closes it as for a fork that left.
    pub fn fork_menu(&self) -> Option<ForkMenuView> {
        if self.mode != Mode::ForkMenu {
            return None;
        }
        let menu = self.fork_menu.as_ref()?;
        let view = self.forks.as_ref()?;
        let fork = view
            .rows()
            .into_iter()
            .find(|fork| fork.owner == menu.fork)?;
        let lines = ForkMenuLine::of(fork);
        if lines.is_empty() {
            return None;
        }
        Some(ForkMenuView {
            fork: menu.fork.clone(),
            lines,
        })
    }

    /// The highlighted line of the open menu of a fork; its first line
    /// when the highlighted one is no longer offered (a read took the
    /// fork's folder away).
    pub fn fork_menu_highlight(&self) -> Option<ForkMenuLine> {
        let selected = self.fork_menu.as_ref()?.selected;
        let lines = self.fork_menu()?.lines;
        if lines.contains(&selected) {
            Some(selected)
        } else {
            lines.first().copied()
        }
    }

    /// Highlights the line `line` of the open menu of a fork. Nothing
    /// while it is closed, or for a line it does not offer.
    pub fn highlight_fork_menu(&mut self, line: ForkMenuLine) {
        if self
            .fork_menu()
            .is_some_and(|view| view.lines.contains(&line))
            && let Some(menu) = self.fork_menu.as_mut()
        {
            menu.selected = line;
        }
    }

    /// Closes the open menu of a fork and does what its line `line` says,
    /// exactly as the fork's row button does: the fork is highlighted and
    /// its folder or its page is opened, with the same refusals and, held,
    /// the same notice. Nothing but the closing for a line it does not
    /// offer, or while no menu of a fork is open.
    pub fn run_fork_menu(&mut self, line: ForkMenuLine) {
        if self.mode != Mode::ForkMenu {
            return;
        }
        let view = self.fork_menu();
        self.close_menu();
        let Some(view) = view.filter(|view| view.lines.contains(&line)) else {
            return;
        };
        self.pick_fork(&view.fork);
        match line {
            ForkMenuLine::OpenFolder => self.open_fork_folder(),
            ForkMenuLine::OpenOnGithub => self.open_fork_on_github(),
        }
    }

    /// The menu's line that is highlighted, while the menu is open.
    pub fn menu_highlight(&self) -> Option<MenuItem> {
        let menu = self.menu.as_ref()?;
        menu.items().get(menu.selected).copied()
    }

    /// Highlights the menu's line `item`. Nothing while the menu is
    /// closed, or for a line it does not list.
    pub fn highlight_menu(&mut self, item: MenuItem) {
        if let Some(menu) = self.menu.as_mut()
            && let Some(index) = menu.items().iter().position(|known| *known == item)
        {
            menu.selected = index;
        }
    }

    /// The Migrate submenu's line that is highlighted, while it is open.
    pub fn migrate_highlight(&self) -> Option<MigrateItem> {
        let index = self.menu.as_ref()?.migrate?;
        MigrateItem::ALL.get(index).copied()
    }

    /// Highlights the Migrate submenu's line `item`. Nothing while the
    /// submenu is closed.
    pub fn highlight_migrate(&mut self, item: MigrateItem) {
        if let Some(selected) = self.menu.as_mut().and_then(|menu| menu.migrate.as_mut())
            && let Some(index) = MigrateItem::ALL.iter().position(|known| *known == item)
        {
            *selected = index;
        }
    }

    /// Closes the Migrate submenu and goes back to the menu it came from.
    /// Nothing while the submenu is closed.
    pub fn close_migrate(&mut self) {
        if let Some(menu) = self.menu.as_mut() {
            menu.migrate = None;
        }
    }

    /// Closes the menu and does what a line of the Migrate submenu says.
    pub fn run_migrate(&mut self, item: MigrateItem) {
        self.close_menu();
        match item {
            MigrateItem::Folder => self.open_move(),
            MigrateItem::Service => self.open_service(),
        }
    }

    /// Asks for the address of the repository on another service. One
    /// repository at a time: each goes to an address of its own.
    fn open_service(&mut self) {
        let repos: Vec<(String, PathBuf, String)> = self
            .chosen_repos()
            .iter()
            .map(|repo| (repo.folder.clone(), repo.path.clone(), repo.origin.clone()))
            .collect();
        match repos.as_slice() {
            [] => self.notice("Select a repository first.", true),
            [(repo, path, origin)] => {
                // Held (a demo), the row's origin stands for its remotes:
                // no git is run.
                self.service_remotes = if self.work_held {
                    vec![("origin".to_string(), origin.clone())]
                } else {
                    gitops::remote_urls(path)
                };
                self.service_prompt = Some(ServicePrompt {
                    repo: repo.clone(),
                    path: path.clone(),
                    input: String::new(),
                    error: None,
                });
                self.mode = Mode::Service;
            }
            _ => self.notice(
                "Select one repository: each needs an address of its own.",
                true,
            ),
        }
    }

    /// The service dialog's address becomes `text`, whole; what went wrong
    /// with the last one is forgotten. Nothing while the dialog is closed
    /// or when the text is the same. The address is checked by
    /// `accept_service`.
    pub fn set_service_input(&mut self, text: &str) {
        if let Some(prompt) = self.service_prompt.as_mut()
            && prompt.input != text
        {
            text.clone_into(&mut prompt.input);
            prompt.error = None;
        }
    }

    pub fn close_service(&mut self) {
        self.service_prompt = None;
        self.mode = Mode::List;
    }

    /// Enter in the service dialog: pushes, when the address can be one.
    pub fn accept_service(&mut self) {
        let Some(prompt) = self.service_prompt.as_mut() else {
            return;
        };
        // Held, the text alone is checked: no folder it names is looked for.
        let checked = if self.work_held {
            gitops::push_address_text(&prompt.input, &prompt.path)
        } else {
            gitops::push_address(&prompt.input, &prompt.path)
        };
        let url = match checked {
            Ok(url) => url,
            Err(err) => {
                prompt.error = Some(err);
                return;
            }
        };
        let Some(prompt) = self.service_prompt.take() else {
            return;
        };
        self.mode = Mode::List;
        // Held, the dialog closes and the ticks stay.
        if self.held() {
            return;
        }
        self.marked.clear();
        self.submit(Queued::Service(prompt.repo, prompt.path, url));
    }

    /// What a push to another service takes over or does (`goes`) and what
    /// it leaves as it is or does not do, as `gitops::migrate_to` works.
    /// The fourth names the remote the address is kept as once the service
    /// dialog has an address a push can use, and says when a remote of
    /// that name this checkout has already is pointed at it. Told by the
    /// text alone (`gitops::push_address_text`): it reads nothing, so it
    /// can be asked on every keystroke. Whether a folder named is there is
    /// looked at by Push (`accept_service`) and by the push itself.
    pub fn service_facts(&self) -> Vec<Fact> {
        let url = self
            .service_prompt
            .as_ref()
            .and_then(|prompt| gitops::push_address_text(&prompt.input, &prompt.path).ok());
        let kept = url.as_ref().map_or_else(
            || "This checkout keeps its files and origin, and keeps the address as one more remote, named after its host.".to_string(),
            |url| {
                let name = gitops::remote_name_for(url);
                let repointed = self
                    .service_remotes
                    .iter()
                    .any(|(known, address)| *known == name && address.trim() != url);
                let mut words = format!(
                    "This checkout keeps its files and origin, and keeps the address as the remote {name}."
                );
                if repointed {
                    words.push_str(
                        " A remote of that name that this checkout already has is pointed at the new address.",
                    );
                }
                words
            },
        );
        let fact = |goes: bool, words: &str| Fact {
            goes,
            words: words.to_string(),
        };
        vec![
            fact(
                true,
                "Every branch and tag goes over; a branch goes as origin has it where the one here is behind it or missing, otherwise as it is here.",
            ),
            fact(
                true,
                "Origin, if there is one, is fetched first; if it cannot be reached, what is saved here goes.",
            ),
            fact(
                true,
                "Every GitHub pull request, open, merged or closed, goes over as a branch pull/<number> (or under another name if pull is taken here), replaced on every push.",
            ),
            fact(true, &kept),
            fact(
                false,
                "Apart from those pull-request branches, nothing there is overwritten or deleted: a branch there only moves forward, so no commit there is lost.",
            ),
            fact(
                false,
                "A branch there that has commits the pushed branch lacks, or a tag there that differs from the pushed one, stops the push part-way with an error, before the address is kept.",
            ),
            fact(
                false,
                "No pull request is opened there, and no issue, comment or release goes over.",
            ),
        ]
    }

    /// Where a token for GitHub comes from now: nowhere while GitHub is
    /// held (`testing::hold_github`), so a test never asks `gh` for one.
    fn token_getter(&self) -> fn() -> Option<String> {
        if self.github_held {
            || None
        } else {
            self.token_source
        }
    }

    /// Pushes every branch, tag and pull request of one checkout to
    /// another service, in the progress dialog, after fetching what origin
    /// has now. The checkout keeps its files and its origin.
    fn push_to_service(&mut self, name: String, path: PathBuf, url: String) {
        let host = gitops::address_host(&url).unwrap_or_else(|| url.clone());
        let job = gitprogress::job(format!("Pushing {name} to {host}"), vec![name.clone()], 0);
        let token = self.token_getter();
        self.push_running = true;
        self.start_job(
            format!("Pushing {name} to {host}…"),
            Some(job),
            move |tx| {
                send(tx, JobEvent::Start(0));
                let token = token();
                let done = gitops::migrate_to(&path, &url, token.as_deref(), |line, progress| {
                    send_line(tx, line, progress)
                })?;
                // The fetch before the push saved the pull requests too.
                if done.stale.is_none() {
                    let _ = tx.send(Msg::PullsSaved(path.clone()));
                }
                Ok(service_summary(&name, &host, &done))
            },
        );
    }

    /// Asks which folder the chosen repositories should move to.
    fn open_move(&mut self) {
        let repos: Vec<(String, PathBuf)> = self
            .chosen_repos()
            .iter()
            .map(|repo| (repo.folder.clone(), repo.path.clone()))
            .collect();
        let Some((_, first)) = repos.first() else {
            self.notice("Select a repository first.", true);
            return;
        };
        // Start where the first one is now.
        let start = first
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| self.clone_dir.clone());
        self.prompt = Some(Purpose::Move(repos).prompt(&start));
        self.mode = Mode::Path;
    }

    /// Moves the checkouts into `dir` one after another, each under the
    /// folder name it has now, and keeps them on the list.
    fn move_checkouts(&mut self, repos: Vec<(String, PathBuf)>, dir: PathBuf) {
        let named = match repos.as_slice() {
            [(name, _)] => name.clone(),
            many => count_label(many.len()),
        };
        let names = repos.iter().map(|(name, _)| name.clone()).collect();
        let job = gitprogress::job(format!("Moving {named}"), names, 0);
        // A checkout on the list is never taken for another's forks folder.
        let listed = self.listed_paths();
        // Where each one goes that moves, as the question shows it: a forks
        // folder does not take the place of another of the same move.
        let targets = move_targets(&move_lines_of(&repos, Some(&dir), false));
        self.start_job(format!("Moving {named}…"), Some(job), move |tx| {
            let mut moved = 0;
            let mut stayed = 0;
            let mut failed = Vec::new();
            // What was left on the disk that should not have been.
            let mut left: Vec<String> = Vec::new();
            // The cancel itself stopped work that was still to do: a copy,
            // or a forks folder that was to follow (`MoveFailed::cancelled`).
            // An error of its own while a cancel is up does not count.
            let mut cut_short = false;
            for (index, (name, from)) in repos.iter().enumerate() {
                // Asked of the checkout about to move: a test cancels here
                // through it (`gitops::seams::cancel_within`).
                if gitops::stopped(from) {
                    return Err(cancelled_leaving(&left));
                }
                send(tx, JobEvent::Start(index));
                let Some(to) = move_target(&dir, from) else {
                    failed.push(name.clone());
                    send(tx, JobEvent::Failed(index, "has no folder name".into()));
                    continue;
                };
                if paths::same_path(from, &to) {
                    stayed += 1;
                    send(tx, JobEvent::Done(index, "is there already".into()));
                    continue;
                }
                send_line(tx, &format!("{} → {}", from.display(), to.display()), false);
                let kind = forks_collection_of(from, &listed);
                let blocked = forks_blocked_why(&kind, &to, index, &targets);
                // Said before the checkout moves: it moves all the same.
                if let Some(why) = &blocked {
                    send_line(tx, &forks_cannot_follow(name, why), false);
                }
                let moving = gitops::move_checkout(from, &to, |line, progress| {
                    send_line(tx, line, progress)
                });
                match moving {
                    Ok(stays) => {
                        moved += 1;
                        let _ = tx.send(Msg::Moved {
                            from: from.clone(),
                            to: to.clone(),
                        });
                        let mut note = if stays.original.is_some() {
                            "moved, the old folder stayed"
                        } else {
                            "moved"
                        };
                        for words in stays.sentences() {
                            send_line(tx, &words, false);
                            left.push(words);
                        }
                        let forks = match (&kind, blocked) {
                            (gitops::ForksFolder::NotOne, _) => Ok(None),
                            (_, Some(why)) => Err(why),
                            (_, None) => gitops::move_forks_folder(from, &to, |line, progress| {
                                send_line(tx, line, progress)
                            })
                            .map_err(|failed| {
                                cut_short |= failed.cancelled;
                                failed.says()
                            }),
                        };
                        if forks.is_err() {
                            note = "moved, its forks folder stayed";
                        }
                        for (words, stays) in forks_moved_words(name, from, &to, forks) {
                            send_line(tx, &words, false);
                            if stays {
                                left.push(words);
                            }
                        }
                        send(tx, JobEvent::Done(index, note.into()));
                    }
                    Err(err) => {
                        cut_short |= err.cancelled;
                        left.extend(err.left.sentences());
                        failed.push(name.clone());
                        send(tx, JobEvent::Failed(index, err.says()));
                    }
                }
            }
            if !cut_short {
                // Nothing was still to do: a cancel that came while the last
                // old folder was deleted does not make it end as cancelled.
                let _ = tx.send(Msg::RanToTheEnd);
            }
            move_ended(cut_short, &named, &dir, (moved, stayed), &failed, &left)
        });
    }

    /// A checkout is in another folder now: everything that names it by
    /// its path follows, and the settings are saved. An open overview of
    /// its forks reads them at the new place from then on; where they are
    /// (`dest`) the next read says: the new place once the forks folder
    /// went along, else the old one, where it stayed.
    fn on_moved(&mut self, from: &Path, to: PathBuf) {
        if let Some(view) = self
            .forks
            .as_mut()
            .filter(|view| paths::same_path(&view.path, from))
        {
            view.path = to.clone();
        }
        for path in self.checkouts.iter_mut().chain(self.watched.iter_mut()) {
            if paths::same_path(path, from) {
                *path = to.clone();
            }
        }
        for (path, _) in &mut self.placement {
            if paths::same_path(path, from) {
                *path = to.clone();
            }
        }
        if let Some(pending) = self.pulls_pending.remove(from) {
            self.pulls_pending.insert(to.clone(), pending);
        }
        for repo in &mut self.installed {
            if paths::same_path(&repo.path, from) {
                repo.path = to.clone();
            }
        }
        self.save_config();
    }

    /// Does what the line says, to the repositories that are ticked or
    /// highlighted. Every line closes the menu, except the one that opens
    /// a submenu. A line the open menu does not list (`Menu::items`) does
    /// nothing: the menu stays open and nothing is said.
    pub fn run_menu(&mut self, item: MenuItem) {
        if self
            .menu
            .as_ref()
            .is_some_and(|menu| !menu.items().contains(&item))
        {
            return;
        }
        if item == MenuItem::Migrate {
            if let Some(menu) = self.menu.as_mut() {
                menu.migrate = Some(0);
            }
            return;
        }
        self.close_menu();
        match item {
            MenuItem::Update => self.update_chosen(),
            MenuItem::Watch => self.toggle_watch(),
            MenuItem::PullRequests => self.fetch_pull_requests_chosen(),
            MenuItem::Forks => self.clone_forks_chosen(),
            MenuItem::ShowForks => self.open_forks(),
            MenuItem::AllForks => self.update_all_forks(),
            MenuItem::Migrate => {}
            MenuItem::Open => self.open_selected(),
            MenuItem::Github => self.open_on_github(),
            MenuItem::Group => self.open_group_prompt(),
            MenuItem::CopyPath => self.copy_paths(),
            MenuItem::Remove => self.begin_remove(),
        }
    }

    /// The chosen repositories that still are on the list.
    fn chosen_repos(&self) -> Vec<&LocalRepo> {
        let names = self.chosen();
        self.installed
            .iter()
            .filter(|repo| names.contains(&repo.folder))
            .collect()
    }

    fn open_on_github(&mut self) {
        if self.held() {
            return;
        }
        let pages: Vec<String> = self
            .chosen_repos()
            .into_iter()
            .filter(|repo| !repo.owner.is_empty())
            .map(|repo| format!("https://github.com/{}/{}", repo.owner, repo.repo))
            .collect();
        if pages.is_empty() {
            self.notice("There is no GitHub page for this.", true);
            return;
        }
        if pages.len() > OPEN_LIMIT {
            self.notice(
                format!(
                    "{} pages are too many to open at once. Select {OPEN_LIMIT} or fewer.",
                    pages.len()
                ),
                true,
            );
            return;
        }
        let failed = pages
            .iter()
            .filter_map(|page| open::url(page).err())
            .next_back();
        match (failed, pages.as_slice()) {
            (Some(err), _) => self.notice(err, true),
            (None, [page]) => self.notice(format!("Opened {page}."), false),
            (None, _) => self.notice(format!("Opened {} pages on GitHub.", pages.len()), false),
        }
    }

    /// Puts the paths of the chosen repositories on the clipboard, one a line.
    fn copy_paths(&mut self) {
        if self.held() {
            return;
        }
        let paths: Vec<String> = self
            .chosen_repos()
            .into_iter()
            .map(|repo| repo.path.display().to_string())
            .collect();
        if paths.is_empty() {
            self.notice("Select a repository first.", true);
            return;
        }
        match crate::sys::clipboard::set_text(&paths.join("\n")) {
            Err(err) => self.notice(err, true),
            Ok(()) => match paths.as_slice() {
                [path] => self.notice(format!("Copied {path}."), false),
                many => self.notice(format!("Copied {} paths.", many.len()), false),
            },
        }
    }

    pub fn toggle_group(&mut self, group: &str) {
        if let Some(index) = self.collapsed.iter().position(|name| name == group) {
            self.collapsed.remove(index);
        } else {
            self.collapsed.push(group.to_string());
        }
        self.save_config();
    }

    /// Left folds the highlighted group, Right unfolds it. Left on a
    /// repository goes to the header of its group.
    pub fn fold_selected(&mut self, fold: bool) {
        match self.selected_group() {
            Some(group) => {
                if self.collapsed.contains(&group) != fold {
                    self.toggle_group(&group);
                }
            }
            None if fold && self.has_groups() => {
                let group = self
                    .selected
                    .as_ref()
                    .and_then(|name| self.installed.iter().find(|repo| &repo.folder == name))
                    .map(|repo| repo.group.clone());
                if let Some(group) = group {
                    self.selected = Some(group_key(&group));
                }
            }
            None => {}
        }
    }

    /// `m`: asks which group the chosen repositories go into. On a group's
    /// header it asks for the group's new name.
    pub fn open_group_prompt(&mut self) {
        let prompt = match self.selected_group().filter(|_| self.marked.is_empty()) {
            Some(group) if group.is_empty() => {
                self.notice(
                    "Select repositories here and press m to put them into a group.",
                    false,
                );
                return;
            }
            Some(group) => GroupPrompt {
                repos: Vec::new(),
                input: group.clone(),
                rename: Some(group),
                error: None,
            },
            None => {
                let repos = self.chosen();
                let Some(first) = repos.first() else {
                    self.notice("Select a repository first.", true);
                    return;
                };
                let input = self
                    .installed
                    .iter()
                    .find(|repo| &repo.folder == first)
                    .map(|repo| repo.group.clone())
                    .unwrap_or_default();
                GroupPrompt {
                    repos,
                    rename: None,
                    input,
                    error: None,
                }
            }
        };
        self.group_prompt = Some(prompt);
        self.mode = Mode::Group;
    }

    pub fn close_group(&mut self) {
        self.group_prompt = None;
        self.mode = Mode::List;
    }

    /// Up or Down in the group dialog: walks through the groups that exist.
    pub fn step_group(&mut self, down: bool) {
        let groups = self.groups();
        let Some(prompt) = self.group_prompt.as_mut() else {
            return;
        };
        if groups.is_empty() {
            return;
        }
        let at = groups
            .iter()
            .position(|group| group.eq_ignore_ascii_case(prompt.input.trim()));
        let last = groups.len() - 1;
        let next = match (at, down) {
            (Some(index), true) if index < last => index + 1,
            (Some(index), false) if index > 0 => index - 1,
            (_, true) => 0,
            (_, false) => last,
        };
        prompt.input = groups[next].clone();
        prompt.error = None;
    }

    /// The group dialog's name becomes `name`, as typed or picked; what
    /// went wrong with the last one is forgotten. Nothing while the dialog
    /// is closed. The name is tidied and checked by `accept_group`.
    pub fn set_group_name(&mut self, name: &str) {
        if let Some(prompt) = self.group_prompt.as_mut()
            && prompt.input != name
        {
            name.clone_into(&mut prompt.input);
            prompt.error = None;
        }
    }

    /// Enter in the group dialog: moves the repositories, or renames.
    pub fn accept_group(&mut self) {
        let Some(prompt) = self.group_prompt.as_mut() else {
            return;
        };
        let name = match clean_group_name(&prompt.input) {
            Ok(name) => name,
            Err(err) => {
                prompt.error = Some(err);
                return;
            }
        };
        if prompt.rename.is_some() && name.is_empty() {
            prompt.error = Some("A group needs a name.".to_string());
            return;
        }
        let Some(prompt) = self.group_prompt.take() else {
            return;
        };
        self.mode = Mode::List;
        // A group that exists keeps its spelling: "work" joins "Work".
        let name = self
            .groups()
            .into_iter()
            .find(|group| group.eq_ignore_ascii_case(&name))
            .filter(|group| prompt.rename.as_ref() != Some(group))
            .unwrap_or(name);
        let text = match prompt.rename {
            Some(old) => {
                for (_, group) in &mut self.placement {
                    if *group == old {
                        *group = name.clone();
                    }
                }
                let folded = self.collapsed.contains(&old);
                self.collapsed
                    .retain(|group| *group != old && *group != name);
                if folded {
                    self.collapsed.push(name.clone());
                }
                self.selected = Some(group_key(&name));
                format!("{old} is called {name} now.")
            }
            None => {
                let paths: Vec<PathBuf> = self
                    .installed
                    .iter()
                    .filter(|repo| prompt.repos.contains(&repo.folder))
                    .map(|repo| repo.path.clone())
                    .collect();
                self.placement
                    .retain(|(path, _)| !paths.iter().any(|moved| paths::same_path(moved, path)));
                if !name.is_empty() {
                    self.placement
                        .extend(paths.into_iter().map(|path| (path, name.clone())));
                    // What was just moved stays in view.
                    self.collapsed.retain(|group| *group != name);
                }
                self.marked.clear();
                let what = match prompt.repos.as_slice() {
                    [one] => format!("{one} is"),
                    many => format!("{} are", count_label(many.len())),
                };
                if name.is_empty() {
                    format!("{what} in no group now.")
                } else {
                    format!("{what} in {name} now.")
                }
            }
        };
        self.assign_groups();
        self.snap_visible_selection();
        self.notice(text, false);
        self.save_config();
    }

    /// `d` on a group's header: the group goes, its repositories stay.
    fn dissolve_group(&mut self, group: &str) {
        if group.is_empty() {
            self.notice("These repositories are in no group.", false);
            return;
        }
        let count = self
            .installed
            .iter()
            .filter(|repo| repo.group == group)
            .count();
        self.placement.retain(|(_, name)| name != group);
        self.collapsed.retain(|name| name != group);
        self.assign_groups();
        self.snap_visible_selection();
        self.notice(
            format!(
                "The group {group} is gone. Its {} stay on the list.",
                count_label(count)
            ),
            false,
        );
        self.save_config();
    }

    /// Forgets ticks for folders that are gone.
    pub fn prune_marks(&mut self) {
        let installed = &self.installed;
        self.marked
            .retain(|marked| installed.iter().any(|repo| repo.folder == *marked));
    }

    /// Starts filtering the installed list, with an empty filter.
    pub fn open_filter(&mut self) {
        self.mode = Mode::Filter;
        self.list_filter.clear();
    }

    /// Ends filtering the installed list and shows all of it again.
    pub fn close_filter(&mut self) {
        self.mode = Mode::List;
        self.list_filter.clear();
        self.list_scroll = 0;
    }

    /// The filter of the installed list was typed into.
    pub fn note_list_filter_changed(&mut self) {
        self.list_scroll = 0;
        self.snap_visible_selection();
    }

    /// Whether the installed list is filtered: its filter has more than
    /// spaces. While it is, every group shows its rows, folded or not
    /// ([`Repos::rows`]).
    pub fn list_filtering(&self) -> bool {
        !self.list_filter.trim().is_empty()
    }

    /// Sets the filter of the installed list to `text` in one step, without
    /// opening the filter mode, and does what typing into it does. The same
    /// text again does nothing.
    pub fn set_list_filter(&mut self, text: &str) {
        if self.list_filter == text {
            return;
        }
        self.list_filter = text.to_string();
        self.note_list_filter_changed();
    }

    /// The folder dialog's folder becomes `text`, whole; what went wrong
    /// with the last one and what Tab found are forgotten. Nothing while
    /// the dialog is closed or when the text is the same.
    pub fn set_path_input(&mut self, text: &str) {
        if let Some(prompt) = self.prompt.as_mut() {
            prompt.set_input(text);
        }
    }

    pub fn open_import(&mut self) {
        self.prompt = Some(Purpose::Import.prompt(&self.clone_dir));
        self.mode = Mode::Path;
    }

    /// The Clone or Import button of the folder dialog. Held, only the
    /// text is checked: no folder is looked at, and the held notice says
    /// that nothing was done.
    fn accept_path(&mut self) {
        let held = self.work_held;
        let Some(prompt) = self.prompt.as_mut() else {
            return;
        };
        let checked = if held {
            pathprompt::resolve_text(&prompt.input)
        } else {
            prompt.folder()
        };
        match checked {
            Ok(folder) => self.use_folder(folder),
            Err(err) => {
                prompt.matches.clear();
                prompt.error = Some(err);
            }
        }
    }

    pub fn use_folder(&mut self, folder: PathBuf) {
        let Some(prompt) = self.prompt.take() else {
            return;
        };
        self.answer_path(prompt.purpose, folder);
    }

    /// Does what the folder question asked for with `folder`, a folder
    /// that passed its checks, and goes back to the list.
    fn answer_path(&mut self, purpose: Purpose, folder: PathBuf) {
        self.mode = Mode::List;
        // Held, the dialog closes and the ticks and the clone folder stay.
        // Nothing is made on disk either: that happens when the task runs.
        if self.held() {
            return;
        }
        match purpose {
            Purpose::Clone(remotes) => {
                self.add_marked.clear();
                // The next clone is offered the same folder.
                if !paths::same_path(&self.clone_dir, &folder) {
                    self.clone_dir = folder.clone();
                    self.save_config();
                }
                self.submit(Queued::Clone(remotes, folder));
            }
            Purpose::Import => self.submit(Queued::Import(folder)),
            Purpose::Move(repos) => {
                self.marked.clear();
                self.submit(Queued::Move(repos, folder));
            }
        }
    }

    /// The folders that fit what the open folder question has typed, as
    /// `PathPrompt::suggestions` finds them; empty while none is open. It
    /// reads the disk on every call: ask again only when the text changed.
    pub fn path_suggestions(&self) -> Vec<String> {
        self.prompt
            .as_ref()
            .map(PathPrompt::suggestions)
            .unwrap_or_default()
    }

    /// Each checkout of the open move question, with where a move into the
    /// typed folder puts it and whether that move will be refused, as the
    /// move itself works that out (`move_checkouts`, `gitops::move_checkout`).
    /// Empty while no move question is open. It looks at the disk on every
    /// call: ask again only when the text changed.
    ///
    /// While work is held (`hold_work`) it reads nothing: where each goes is
    /// told by the text alone, and only what the disk would tell is left
    /// out (a file at the typed folder, something at a checkout's target).
    pub fn move_lines(&self) -> Vec<MoveLine> {
        let Some(prompt) = &self.prompt else {
            return Vec::new();
        };
        let Purpose::Move(repos) = &prompt.purpose else {
            return Vec::new();
        };
        let held = self.work_held;
        let dir = if held {
            pathprompt::resolve_text(&prompt.input).ok()
        } else {
            prompt.folder().ok()
        };
        move_lines_of(repos, dir.as_deref(), held)
    }

    /// The checkouts of `lines` (the open move question's, `move_lines`)
    /// that move but whose forks folder will not go along, each with why
    /// as a clause (`forks_blocked_why`): its configuration cannot be read,
    /// something is at the place it would go already, or another row of
    /// the same move goes there. A folder that is no forks collection, or
    /// that is a checkout on the list, is not counted. It looks at the disk
    /// on every call: ask it with `move_lines`, when the text changed.
    /// Empty while work is held (it reads nothing then).
    pub fn move_forks_blocked(&self, lines: &[MoveLine]) -> Vec<ForksBlocked> {
        if self.work_held {
            return Vec::new();
        }
        let listed = self.listed_paths();
        let targets = move_targets(lines);
        lines
            .iter()
            .enumerate()
            .filter_map(|(index, line)| {
                let to = targets[index].as_deref()?;
                let kind = forks_collection_of(&line.from, &listed);
                let why = forks_blocked_why(&kind, to, index, &targets)?;
                Some(ForksBlocked {
                    name: line.name.clone(),
                    why,
                })
            })
            .collect()
    }

    /// Every path the list knows as a checkout: none of them is ever taken
    /// for the forks collection of another.
    fn listed_paths(&self) -> Vec<PathBuf> {
        self.checkouts
            .iter()
            .chain(self.installed.iter().map(|repo| &repo.path))
            .cloned()
            .collect()
    }

    /// Whether the open move question would take a checkout onto another
    /// volume, where a move copies everything and then deletes the old
    /// folder. True when one is known to; None while no move question is
    /// open, its folder is not usable, or a checkout's volume cannot be
    /// told. Checkouts that do not move (`there` or `taken`) do not count.
    /// While work is held it reads nothing: the drives or roots the paths
    /// name are compared (`gitops::volume_root`).
    pub fn move_crosses_volumes(&self) -> Option<bool> {
        let lines = self.move_lines();
        if lines.is_empty() {
            return None;
        }
        let same = |from: &Path, to: &Path| {
            if self.work_held {
                let root = |path: &Path| gitops::volume_root(path).map(|root| root.to_lowercase());
                Some(root(from)? == root(to)?)
            } else {
                gitops::same_volume(from, to)
            }
        };
        let mut known = true;
        for line in lines.iter().filter(|line| !line.there && !line.taken) {
            match line.to.as_deref().and_then(|to| same(&line.from, to)) {
                Some(false) => return Some(true),
                Some(true) => {}
                None => known = false,
            }
        }
        known.then_some(false)
    }

    /// Why the open folder question would refuse its text, as `Confirm`
    /// would say it, without submitting it: None while nothing is typed,
    /// while the folder is usable, or while no question is open. While
    /// work is held it reads nothing: only what the text tells. It looks
    /// at the disk otherwise: ask again only when the text changed.
    pub fn path_reason(&self) -> Option<String> {
        let prompt = self.prompt.as_ref()?;
        if prompt.input.trim().is_empty() {
            return None;
        }
        let checked = if self.work_held {
            pathprompt::resolve_text(&prompt.input)
        } else {
            prompt.folder()
        };
        checked.err()
    }

    /// Esc in the folder dialog. It goes back to Add when it asked where
    /// to clone, with the selection still in place.
    pub fn close_path(&mut self) {
        let cloning = matches!(
            self.prompt.take().map(|prompt| prompt.purpose),
            Some(Purpose::Clone(_))
        );
        self.mode = if cloning { Mode::Add } else { Mode::List };
    }

    /// Writes the settings and the list of checkouts.
    pub fn save_config(&mut self) {
        // A checkout that left the list is no longer watched.
        let checkouts = &self.checkouts;
        self.watched
            .retain(|path| checkouts.iter().any(|known| paths::same_path(known, path)));
        // Held, what changed stays in memory; nobody asked for this write.
        if self.work_held {
            return;
        }
        let saved = self.saved();
        if let Err(err) = self.write_settings(&self.config_path.clone(), saved) {
            self.notice(err, true);
        }
    }

    /// Writes what changed since the last read or write, and remembers it.
    fn write_settings(&mut self, path: &Path, saved: config::Saved) -> Result<(), String> {
        match &self.last_saved {
            Some(before) => config::save_changes(path, before, &saved)?,
            None => config::save(path, &saved)?,
        }
        self.last_saved = Some(saved);
        Ok(())
    }

    /// The settings and the list of checkouts as they are written.
    fn saved(&self) -> config::Saved {
        config::Saved {
            title: self.custom_title.clone(),
            owners: self.owners.clone(),
            owners_set: self.owners_explicit,
            pinned: self.pinned.clone(),
            protocol: self.protocol,
            clone_dir: Some(self.clone_dir.clone()),
            checkouts: self.checkouts.clone(),
            placement: self.placement.clone(),
            collapsed: self.collapsed.clone(),
            update_check: self.update_check,
            watched: self.watched.clone(),
            watch_interval: self.watch_interval,
            pull_requests: self.pull_requests,
            shell: self.shell.clone(),
            look: self.look.clone(),
        }
    }

    /// Takes the repositories of the remove dialog off the list. Their
    /// folders stay on disk.
    pub fn forget_chosen(&mut self) {
        let Mode::ConfirmRemove { folders } = self.mode.clone() else {
            return;
        };
        self.mode = Mode::List;
        self.marked.clear();
        let paths: Vec<PathBuf> = self
            .installed
            .iter()
            .filter(|repo| folders.contains(&repo.folder))
            .map(|repo| repo.path.clone())
            .collect();
        self.checkouts
            .retain(|path| !paths.iter().any(|gone| paths::same_path(gone, path)));
        self.installed
            .retain(|repo| !folders.contains(&repo.folder));
        self.snap_visible_selection();
        let text = match folders.as_slice() {
            [one] => format!("{one} is off the list. Its folder stays on disk."),
            many => format!(
                "{} are off the list. Their folders stay on disk.",
                count_label(many.len())
            ),
        };
        self.notice(text, false);
        self.save_config();
    }

    /// Lists the GitHub clones in `dir`: the folder itself and the folders
    /// directly inside it. Returns how many were new.
    pub fn register_folder(&mut self, dir: &Path) -> Result<usize, String> {
        let mut found: Vec<PathBuf> = gitops::read_checkout(dir)
            .map(|repo| repo.path)
            .into_iter()
            .collect();
        found.extend(gitops::scan(dir).into_iter().map(|repo| repo.path));
        if found.is_empty() {
            return Err(format!("No GitHub clones in {}.", dir.display()));
        }
        let mut added = 0;
        for path in found {
            added += usize::from(paths::push_path(&mut self.checkouts, path));
        }
        if added > 0 {
            self.save_config();
        }
        Ok(added)
    }

    fn import_folder(&mut self, dir: &Path) {
        match self.register_folder(dir) {
            Err(err) => self.notice(err, true),
            Ok(0) => self.notice(
                format!("Everything in {} is on the list already.", dir.display()),
                false,
            ),
            Ok(added) => {
                if !self.status_error {
                    self.notice(
                        format!("Added {} from {}.", count_label(added), dir.display()),
                        false,
                    );
                }
                self.reload_lists(true, false);
            }
        }
    }

    /// After a remove: checkouts whose folder is gone leave the list.
    pub fn settle_removed(&mut self) {
        let removing = std::mem::take(&mut self.removing);
        if removing.is_empty() {
            return;
        }
        let before = self.checkouts.len();
        self.checkouts.retain(|path| {
            path.exists() || !removing.iter().any(|gone| paths::same_path(gone, path))
        });
        if self.checkouts.len() != before {
            self.save_config();
        }
    }

    /// How many output lines of the shown repository the front end draws,
    /// so scrolling back stops at the first line. A view that grew pulls a
    /// scroll it no longer allows back down, so the view ends at the oldest
    /// line with no empty row under the lines. Does nothing without a run.
    pub fn set_job_view(&mut self, lines: usize) {
        if let Some(job) = self.job.as_mut() {
            job.view = lines;
            job.scroll_by(0);
        }
    }

    /// Closes the progress dialog. A run that is still going carries on.
    pub fn hide_job(&mut self) {
        self.job_close_at = None;
        self.dialog_hidden = self.job.as_ref().is_some_and(Job::running);
        self.mode = Mode::List;
    }

    pub fn show_job(&mut self) {
        if self.job.is_some() {
            self.job_close_at = None;
            self.dialog_hidden = false;
            self.mode = Mode::Progress;
        } else {
            self.notice(NOTHING_UPDATED, false);
        }
    }

    /// Shows the repository above or below in the progress dialog. A run
    /// of one repository scrolls its output instead.
    pub fn pick_job(&mut self, delta: isize) {
        self.job_close_at = None;
        if let Some(job) = self.job.as_mut() {
            if job.items.len() > 1 {
                job.pick(delta);
            } else {
                job.scroll_by(-delta);
            }
        }
    }

    /// Shows the repository at this place in the progress dialog.
    pub fn pick_job_at(&mut self, index: usize) {
        if let Some(job) = self.job.as_mut() {
            self.job_close_at = None;
            job.pick_index(index);
        }
    }

    /// Scrolls git's output. Reading it keeps the dialog open.
    pub fn scroll_job(&mut self, delta: isize) {
        self.job_close_at = None;
        if let Some(job) = self.job.as_mut() {
            job.scroll_by(delta);
        }
    }

    pub fn close_finished_job(&mut self) -> bool {
        if !self.job_close_at.is_some_and(|at| Instant::now() >= at) {
            return false;
        }
        self.job_close_at = None;
        if self.mode == Mode::Progress {
            self.mode = Mode::List;
        }
        true
    }

    pub fn paste(&mut self, text: String) {
        let text: String = text
            .chars()
            .filter(|ch| !matches!(ch, '\r' | '\n'))
            .collect();
        if text.is_empty() {
            return;
        }
        match self.mode {
            Mode::Add => {
                self.add_filter.push_str(&text);
                self.note_add_filter_changed();
            }
            Mode::Filter => {
                self.list_filter.push_str(&text);
                self.list_scroll = 0;
                self.snap_visible_selection();
            }
            Mode::Settings => {
                if let Some(form) = self.form.as_mut() {
                    form.paste(&text);
                }
            }
            Mode::Path => {
                if let Some(prompt) = self.prompt.as_mut() {
                    prompt.paste(&text);
                }
            }
            Mode::Group => {
                if let Some(prompt) = self.group_prompt.as_mut() {
                    prompt.input.push_str(&text);
                    prompt.error = None;
                }
            }
            Mode::Service => {
                if let Some(prompt) = self.service_prompt.as_mut() {
                    prompt.input.push_str(text.trim());
                    prompt.error = None;
                }
            }
            _ => {}
        }
    }

    pub fn run(&mut self, action: Action) {
        // The buttons under the fork overview.
        if self.forks.is_some() && self.mode == Mode::List {
            match action {
                Action::Cancel => return self.close_forks(),
                Action::UpdateOne => return self.update_shown_forks(),
                Action::Refresh => return self.load_forks(),
                _ => {}
            }
        }
        match action {
            Action::Add => self.open_add(),
            Action::UpdateOne => self.update_chosen(),
            Action::UpdateAll => self.update_all(),
            Action::Remove => self.begin_remove(),
            Action::Refresh | Action::Retry => {
                if self.mode == Mode::Add && matches!(action, Action::Retry) {
                    self.retry_add();
                } else {
                    self.refresh();
                }
            }
            Action::Quit => self.quit(),
            Action::Confirm if self.mode == Mode::Path => self.accept_path(),
            Action::Confirm if self.mode == Mode::Group => self.accept_group(),
            Action::Confirm if self.mode == Mode::Service => self.accept_service(),
            Action::Cancel if matches!(self.mode, Mode::Menu | Mode::ForkMenu) => {
                self.close_menu();
            }
            Action::Cancel if self.mode == Mode::Group => self.close_group(),
            Action::Cancel if self.mode == Mode::Service => self.close_service(),
            Action::Cancel if matches!(self.mode, Mode::ConfirmRemove { .. }) => {
                self.cancel_remove();
            }
            Action::Confirm => self.confirm_remove(),
            Action::Forget => self.forget_chosen(),
            Action::Import => self.open_import(),
            Action::Cancel if self.mode == Mode::Path => self.close_path(),
            Action::Cancel if self.mode == Mode::Settings => self.close_settings(),
            Action::Cancel if self.mode == Mode::Progress => {
                if self.job.as_ref().is_some_and(Job::running) {
                    self.cancel_work();
                } else {
                    self.hide_job();
                }
            }
            Action::Hide => self.hide_job(),
            Action::Cancel => self.mode = Mode::List,
            Action::Clone => self.clone_selected(),
            Action::Settings => self.open_settings(false),
            Action::Save => self.save_settings(),
        }
    }

    pub fn move_by(&mut self, delta: isize) {
        if !matches!(self.mode, Mode::List | Mode::Filter | Mode::Add) {
            return;
        }
        let names = self.current_names();
        list::move_by(self.chosen_slot(), &names, delta);
    }

    pub fn move_to_end(&mut self, start: bool) {
        let names = self.current_names();
        list::move_to_end(self.chosen_slot(), &names, start);
    }

    /// The choice of the list that is on screen: Add's, or the overview's.
    fn chosen_slot(&mut self) -> &mut Option<String> {
        if self.mode == Mode::Add {
            &mut self.add_selected
        } else {
            &mut self.selected
        }
    }

    /// The keys of the list that is on screen: Add's ids, or the
    /// overview's rows.
    fn current_names(&self) -> Vec<String> {
        if self.mode == Mode::Add {
            self.add_list().into_iter().map(|repo| repo.id()).collect()
        } else {
            self.list_names()
        }
    }

    /// The keys of the overview's rows, whatever is open over it.
    fn list_names(&self) -> Vec<String> {
        self.rows().iter().map(Row::key).collect()
    }

    pub fn ensure_selection(&mut self) {
        if self.mode == Mode::Add {
            let names = self.current_names();
            if names.is_empty() {
                return;
            }
            let valid = self
                .add_selected
                .as_ref()
                .is_some_and(|name| names.iter().any(|item| item.eq_ignore_ascii_case(name)));
            if !valid {
                self.add_selected = self.preferred_add_id();
            }
            return;
        }
        let still_here =
            self.selected
                .as_ref()
                .is_some_and(|name| match name.strip_prefix(GROUP_KEY) {
                    Some(group) => self.installed.iter().any(|repo| repo.group == group),
                    None => self.installed.iter().any(|repo| &repo.folder == name),
                });
        if !still_here {
            self.selected = self.list_names().into_iter().next();
        }
    }

    fn preferred_add_id(&self) -> Option<String> {
        let list = self.add_list();
        list.iter()
            .find(|repo| !repo.direct && !self.is_installed(repo))
            .or_else(|| list.iter().find(|repo| !self.is_installed(repo)))
            .or_else(|| list.first())
            .map(|repo| repo.id())
    }

    fn snap_visible_selection(&mut self) {
        let names = self.list_names();
        list::snap(&mut self.selected, &names);
    }

    /// Sets Add's search to `text` in one step and does what typing into
    /// it does. The same text again does nothing, and so does a closed Add.
    pub fn set_add_filter(&mut self, text: &str) {
        if self.mode != Mode::Add || self.add_filter == text {
            return;
        }
        text.clone_into(&mut self.add_filter);
        self.note_add_filter_changed();
    }

    pub fn note_add_filter_changed(&mut self) {
        self.add_scroll = 0;
        self.plan_lookup();
        self.settle_add_selection();
    }

    /// Selects the repository the search names exactly. Otherwise keeps a
    /// listed selection, and leaves the "clone what I typed" row for the
    /// first real match.
    fn settle_add_selection(&mut self) {
        let list = self.add_list();
        let real = |id: &str| {
            list.iter()
                .any(|repo| !repo.direct && repo.id().eq_ignore_ascii_case(id))
        };
        if let Some(spec) = github::parse_repo_spec(&self.add_filter)
            && real(&spec.id())
        {
            self.add_selected = Some(spec.id());
            return;
        }
        if !self.add_selected.as_deref().is_some_and(real) {
            self.add_selected = self.preferred_add_id();
        }
    }

    /// Schedules a GitHub lookup for the account in the search box, unless
    /// its repositories are already at hand.
    fn plan_lookup(&mut self) {
        self.lookup_due = None;
        if self.work_held {
            return;
        }
        let Some(query) = self.add_query() else {
            return;
        };
        let key = query.owner.to_ascii_lowercase();
        if self.in_catalog(&query.owner)
            || self.lookups.contains_key(&key)
            || self.lookup_running.as_deref() == Some(key.as_str())
        {
            return;
        }
        self.lookup_due = Some((query.owner, Instant::now() + LOOKUP_DELAY));
    }

    fn start_due_lookup(&mut self) -> bool {
        let due = self
            .lookup_due
            .as_ref()
            .is_some_and(|(_, at)| Instant::now() >= *at);
        if !due {
            return false;
        }
        let Some((owner, _)) = self.lookup_due.take() else {
            return false;
        };
        if self.mode != Mode::Add {
            return false;
        }
        self.start_lookup(owner);
        true
    }

    fn start_lookup(&mut self, owner: String) {
        if self.work_held {
            return;
        }
        let key = owner.to_ascii_lowercase();
        self.lookup_running = Some(key.clone());
        self.worker.spawn(move |tx| {
            let result = github::fetch_account(&owner);
            let _ = tx.send(Msg::Account { key, result });
        });
    }

    fn retry_add(&mut self) {
        if self.held() {
            return;
        }
        match self.add_query() {
            Some(query) if !self.in_catalog(&query.owner) => {
                let key = query.owner.to_ascii_lowercase();
                if self.lookup_running.as_deref() != Some(key.as_str()) {
                    self.lookups.remove(&key);
                    self.lookup_due = None;
                    self.start_lookup(query.owner);
                }
            }
            _ => self.reload_github_only(),
        }
    }

    /// Turns a plain search word into `word/`, which lists that account.
    pub fn list_typed_account(&mut self) {
        if let Some(word) = self.add_word() {
            self.add_filter = format!("{word}/");
            self.note_add_filter_changed();
        }
    }

    pub fn open_add(&mut self) {
        self.mode = Mode::Add;
        self.add_filter.clear();
        self.add_scroll = 0;
        self.add_selected = None;
        self.add_marked.clear();
        self.lookup_due = None;
        if matches!(self.remotes_state, RemoteState::Failed(_)) {
            self.reload_github_only();
        }
    }

    pub fn open_settings(&mut self, welcome: bool) {
        let mut form = Form::new(
            welcome,
            &self.owners,
            &self.pinned,
            self.protocol,
            self.watch_interval,
            self.custom_title.as_deref(),
            self.config_path.clone(),
        );
        form.pull_requests = self.pull_requests;
        self.form = Some(form);
        self.mode = Mode::Settings;
    }

    pub fn close_settings(&mut self) {
        let welcome = self.form.take().is_some_and(|form| form.welcome);
        self.mode = Mode::List;
        if welcome {
            self.notice("Setup skipped. Press c to open the settings.", false);
        }
    }

    pub fn save_settings(&mut self) {
        if self.held() {
            return;
        }
        let Some(form) = self.form.as_mut() else {
            return;
        };
        let Some(mut saved) = form.validate() else {
            return;
        };
        saved.clone_dir = Some(self.clone_dir.clone());
        saved.checkouts = self.checkouts.clone();
        saved.placement = self.placement.clone();
        saved.collapsed = self.collapsed.clone();
        saved.update_check = self.update_check;
        saved.watched = self.watched.clone();
        saved.shell = self.shell.clone();
        saved.look = self.look.clone();
        let pulls_turned_on = saved.pull_requests && !self.pull_requests;
        let path = form.path.clone();
        if let Err(err) = self.write_settings(&path, saved.clone()) {
            if let Some(form) = self.form.as_mut() {
                form.error = Some(err);
            }
            return;
        }
        self.settings_stamp += 1;
        let path = path.display().to_string();
        self.form = None;
        self.mode = Mode::List;
        self.owners = saved.owners;
        self.owners_explicit = true;
        self.pinned = saved.pinned;
        self.protocol = saved.protocol;
        self.pull_requests = saved.pull_requests;
        if self.watch_interval != saved.watch_interval {
            // A new interval counts from now.
            self.watch_interval = saved.watch_interval;
            self.watch_due = Instant::now() + self.watch_every();
        }
        self.title = saved.title.clone().unwrap_or_else(config::default_title);
        self.custom_title = saved.title;
        if pulls_turned_on {
            self.notice(
                format!(
                    "Settings saved. {}: press r.",
                    PULLS_NEXT_FETCH.trim_end_matches('.')
                ),
                false,
            );
        } else {
            self.notice(format!("Settings saved to {path}."), false);
        }
        self.reload_github_only();
    }

    /// Asks GitHub who is signed in, on a worker, once a run: later calls
    /// do nothing. `signed_in` is `Asking` until the answer lands. While
    /// work or GitHub is held nothing is run and nothing is asked: the
    /// answer is at once what `hold_signed_in` set.
    pub fn ask_who_is_signed_in(&mut self) {
        if self.signed_in_asked {
            return;
        }
        self.signed_in_asked = true;
        if self.work_held || self.github_held {
            self.signed_in = self.held_signed_in.clone();
            return;
        }
        self.signed_in = github::SignedIn::Asking;
        let ask = self.sign_in;
        self.worker.spawn(move |tx| {
            let _ = tx.send(Msg::SignedIn(ask()));
        });
    }

    /// Who is signed in to GitHub, as last asked (`ask_who_is_signed_in`).
    pub fn signed_in(&self) -> &github::SignedIn {
        &self.signed_in
    }

    /// What a held session answers when asked who is signed in: for a demo,
    /// a made-up account. Nothing is asked.
    pub fn hold_signed_in(&mut self, answer: github::SignedIn) {
        self.held_signed_in = answer;
    }

    /// Says `words` on the status line (in the error colour when `error`),
    /// for an interface that says what a setter it called did.
    pub fn say(&mut self, words: impl Into<String>, error: bool) {
        self.notice(words, error);
    }

    /// How often a setting has changed here: one more for each setter
    /// that changed something and for each save of the settings dialog.
    /// An interface reads the settings again when it changes.
    pub fn settings_stamp(&self) -> u64 {
        self.settings_stamp
    }

    /// How the window looks.
    pub fn look(&self) -> &config::Look {
        &self.look
    }

    /// Whether a newer version is looked for at start.
    pub fn update_check(&self) -> bool {
        self.update_check
    }

    /// The key that opens the palette (Go to a tool).
    pub fn palette_key(&self) -> &crate::keys::KeyCombo {
        &self.shell.palette_key
    }

    /// The settings a setter may change, as they are now: put back when
    /// its write fails.
    fn settings_before(&self) -> SettingsBefore {
        SettingsBefore {
            look: self.look.clone(),
            update_check: self.update_check,
            protocol: self.protocol,
            pull_requests: self.pull_requests,
            watch_interval: self.watch_interval,
            owners: self.owners.clone(),
            owners_explicit: self.owners_explicit,
            pinned: self.pinned.clone(),
            title: self.title.clone(),
            custom_title: self.custom_title.clone(),
        }
    }

    /// Writes one setting a setter changed here, through the same merge
    /// as every save, so what another DevAssist wrote meanwhile stays.
    /// Held, it writes nothing: the change stays in memory. When the
    /// write fails (a file that cannot be read now is left as it is), the
    /// settings are put back as `before` has them and the mistake is
    /// returned. The stamp rises only when the change stays.
    fn write_setting(&mut self, before: SettingsBefore) -> Result<(), String> {
        if !self.work_held {
            let path = self.config_path.clone();
            let saved = self.saved();
            let written =
                config::check_file(&path).and_then(|()| self.write_settings(&path, saved));
            if let Err(err) = written {
                let SettingsBefore {
                    look,
                    update_check,
                    protocol,
                    pull_requests,
                    watch_interval,
                    owners,
                    owners_explicit,
                    pinned,
                    title,
                    custom_title,
                } = before;
                self.look = look;
                self.update_check = update_check;
                self.protocol = protocol;
                self.pull_requests = pull_requests;
                self.watch_interval = watch_interval;
                self.owners = owners;
                self.owners_explicit = owners_explicit;
                self.pinned = pinned;
                self.title = title;
                self.custom_title = custom_title;
                return Err(err);
            }
        }
        self.settings_stamp += 1;
        Ok(())
    }

    /// Sets the theme, and saves it.
    pub fn set_theme(&mut self, theme: config::Theme) -> Result<(), String> {
        if self.look.theme == theme {
            return Ok(());
        }
        let before = self.settings_before();
        self.look.theme = theme;
        self.write_setting(before)
    }

    /// Sets the backdrop by name (one of `config::BACKDROPS`, or
    /// `config::BACKDROP_BY_TIME`, in any case), and saves it.
    pub fn set_backdrop(&mut self, name: &str) -> Result<(), String> {
        let name = config::parse_backdrop(name)?;
        if self.look.backdrop == name {
            return Ok(());
        }
        let before = self.settings_before();
        self.look.backdrop = name;
        self.write_setting(before)
    }

    /// Turns the blur behind the panes on or off, and saves it.
    pub fn set_blur(&mut self, blur: bool) -> Result<(), String> {
        if self.look.blur == blur {
            return Ok(());
        }
        let before = self.settings_before();
        self.look.blur = blur;
        self.write_setting(before)
    }

    /// Whether a newer version is looked for at start, saved. It counts
    /// from the next start.
    pub fn set_update_check(&mut self, on: bool) -> Result<(), String> {
        if self.update_check == on {
            return Ok(());
        }
        let before = self.settings_before();
        self.update_check = on;
        self.write_setting(before)
    }

    /// How clones are fetched, saved.
    pub fn set_protocol(&mut self, protocol: gitops::Protocol) -> Result<(), String> {
        if self.protocol == protocol {
            return Ok(());
        }
        let before = self.settings_before();
        self.protocol = protocol;
        self.write_setting(before)
    }

    /// Whether every fetch also saves the commits of all pull requests,
    /// saved. It counts from the next fetch.
    pub fn set_pull_requests(&mut self, on: bool) -> Result<(), String> {
        if self.pull_requests == on {
            return Ok(());
        }
        let before = self.settings_before();
        self.pull_requests = on;
        self.write_setting(before)
    }

    /// The minutes between automatic pulls, as typed (empty is the
    /// default), saved. Once written, the new interval counts from now,
    /// as the settings dialog has it. A mistake changes nothing and is
    /// returned in the settings dialog's words.
    pub fn set_watch_interval_text(&mut self, text: &str) -> Result<(), String> {
        let minutes = config::parse_watch_interval(text)?;
        if self.watch_interval == minutes {
            return Ok(());
        }
        let before = self.settings_before();
        self.watch_interval = minutes;
        self.write_setting(before)?;
        self.watch_due = Instant::now() + self.watch_every();
        Ok(())
    }

    /// Adds the accounts in `text` (as the settings dialog reads them:
    /// names, `@name` or links) to those Add lists, saved, and then reads
    /// GitHub's list again. An account already there is not added twice;
    /// text with no account in it changes nothing. A mistake changes
    /// nothing and is returned in the dialog's words.
    pub fn add_owner(&mut self, text: &str) -> Result<(), String> {
        let names = config::parse_owner_list(text)?;
        if names.is_empty() {
            return Ok(());
        }
        let mut owners = self.owners.clone();
        for name in names {
            if !owners.iter().any(|known| known.eq_ignore_ascii_case(&name)) {
                owners.push(name);
            }
        }
        if owners == self.owners && self.owners_explicit {
            return Ok(());
        }
        let before = self.settings_before();
        self.owners = owners;
        self.owners_explicit = true;
        self.write_setting(before)?;
        self.reload_github_only();
        Ok(())
    }

    /// Takes the account `name` (any case) out of those Add lists, saved,
    /// and then reads GitHub's list again. With the last one gone the
    /// file says `owners = none`.
    pub fn remove_owner(&mut self, name: &str) -> Result<(), String> {
        let name = name.trim();
        if !self
            .owners
            .iter()
            .any(|known| known.eq_ignore_ascii_case(name))
        {
            return Ok(());
        }
        let before = self.settings_before();
        self.owners
            .retain(|known| !known.eq_ignore_ascii_case(name));
        self.owners_explicit = true;
        self.write_setting(before)?;
        self.reload_github_only();
        Ok(())
    }

    /// Adds the repositories in `text` (as owner/name or links) to those
    /// pinned, saved, and then reads GitHub's list again. One already
    /// pinned is not added twice; text with no repository in it changes
    /// nothing. A mistake changes nothing and is returned in the settings
    /// dialog's words.
    pub fn add_pinned(&mut self, text: &str) -> Result<(), String> {
        let specs = config::parse_pinned_list(text)?;
        let has = |list: &[github::RepoSpec], id: &str| {
            list.iter().any(|known| known.id().eq_ignore_ascii_case(id))
        };
        let mut pinned = self.pinned.clone();
        for spec in specs {
            if !has(&pinned, &spec.id()) {
                pinned.push(spec);
            }
        }
        if pinned.len() == self.pinned.len() {
            return Ok(());
        }
        let before = self.settings_before();
        self.pinned = pinned;
        self.write_setting(before)?;
        self.reload_github_only();
        Ok(())
    }

    /// Takes `spec` off the pinned repositories, saved, and then reads
    /// GitHub's list again.
    pub fn remove_pinned(&mut self, spec: &github::RepoSpec) -> Result<(), String> {
        let id = spec.id();
        if !self
            .pinned
            .iter()
            .any(|known| known.id().eq_ignore_ascii_case(&id))
        {
            return Ok(());
        }
        let before = self.settings_before();
        self.pinned
            .retain(|known| !known.id().eq_ignore_ascii_case(&id));
        self.write_setting(before)?;
        self.reload_github_only();
        Ok(())
    }

    /// The title as typed, saved. Empty is the default, DevAssist, and is
    /// not written down.
    pub fn set_title_text(&mut self, text: &str) -> Result<(), String> {
        let text = text.trim();
        let custom = (!text.is_empty()).then(|| text.to_string());
        if self.custom_title == custom {
            return Ok(());
        }
        let before = self.settings_before();
        self.title = custom.clone().unwrap_or_else(config::default_title);
        self.custom_title = custom;
        self.write_setting(before)
    }

    pub fn toggle_sort(&mut self) {
        self.sort = match self.sort {
            SortMode::Name => SortMode::NeedsUpdate,
            SortMode::NeedsUpdate => SortMode::Name,
        };
        self.list_scroll = 0;
        let label = match self.sort {
            SortMode::Name => "Sorted by name.",
            SortMode::NeedsUpdate => "Sorted by what needs attention.",
        };
        self.notice(label, false);
    }

    pub fn open_selected(&mut self) {
        if self.held() {
            return;
        }
        let folders = self.chosen();
        if folders.is_empty() {
            self.notice("Select a repository first.", true);
            return;
        }
        if folders.len() > OPEN_LIMIT {
            self.notice(
                format!(
                    "{} folders are too many to open at once. Select {OPEN_LIMIT} or fewer.",
                    folders.len()
                ),
                true,
            );
            return;
        }
        let mut failed = None;
        for folder in &folders {
            let Some(repo) = self.installed.iter().find(|repo| repo.folder == *folder) else {
                continue;
            };
            if let Err(err) = open::folder(&repo.path) {
                failed = Some(err);
            }
        }
        match (failed, folders.as_slice()) {
            (Some(err), _) => self.notice(err, true),
            (None, [folder]) => self.notice(format!("Opened {folder}."), false),
            (None, _) => self.notice(format!("Opened {} folders.", folders.len()), false),
        }
    }

    /// Updates the ticked repositories, or the highlighted one.
    pub fn update_chosen(&mut self) {
        let folders = self.chosen();
        if folders.is_empty() {
            self.notice("Select a repository first.", true);
            return;
        }
        if !self.hands_over() && self.held() {
            return;
        }
        self.marked.clear();
        self.mode = Mode::List;
        let task = Queued::Update(folders.clone());
        let wish = HeldWish::Update {
            names: folders,
            skipped: None,
        };
        if self.hand_over(wish, &task) {
            return;
        }
        self.submit(task);
    }

    /// Updates the highlighted repository, whatever is ticked.
    pub fn update_one(&mut self) {
        if self.selected_group().is_some() {
            self.update_chosen();
            return;
        }
        let Some(folder) = self.selected.clone() else {
            self.notice("Select a repository first.", true);
            return;
        };
        self.mode = Mode::List;
        self.submit(Queued::Update(vec![folder]));
    }

    /// Saves the pull requests of the ticked repositories, or the
    /// highlighted one, now. It does not need the setting to be on.
    fn fetch_pull_requests_chosen(&mut self) {
        let folders = self.chosen();
        self.mode = Mode::List;
        if folders.is_empty() {
            self.notice("Select a repository first.", true);
            return;
        }
        if self.held() {
            return;
        }
        self.marked.clear();
        self.submit(Queued::PullRequests(folders));
    }

    /// Fetches the pull requests of the named folders one after another
    /// in the progress dialog: new ones, and ones that got more commits.
    fn save_pull_requests(&mut self, folders: &[String]) {
        let work: Vec<(String, PathBuf)> = self
            .installed
            .iter()
            .filter(|repo| folders.contains(&repo.folder))
            .map(|repo| (repo.folder.clone(), repo.path.clone()))
            .collect();
        if work.is_empty() {
            self.notice(
                format!("{} is no longer in this folder.", folders.join(", ")),
                true,
            );
            return;
        }
        let named = match work.as_slice() {
            [(folder, _)] => folder.clone(),
            many => count_label(many.len()),
        };
        let names = work.iter().map(|(folder, _)| folder.clone()).collect();
        let job = gitprogress::job(format!("Fetching the pull requests of {named}"), names, 0);
        let label = format!("Fetching the pull requests of {named}…");
        self.start_job(label, Some(job), move |tx| {
            let token = github::token();
            let mut total = 0;
            let mut changed = 0;
            let mut failed = Vec::new();
            for (index, (folder, path)) in work.iter().enumerate() {
                if process::was_cancelled() {
                    return Err("cancelled".into());
                }
                send(tx, JobEvent::Start(index));
                let saved = gitops::save_pull_requests(path, token.as_deref(), |line, progress| {
                    send_line(tx, line, progress)
                });
                match saved {
                    Ok(saved) => {
                        let _ = tx.send(Msg::PullsSaved(path.clone()));
                        total += saved.total;
                        changed += saved.changed;
                        let note = match (saved.total, saved.changed) {
                            (0, _) => "no pull requests".to_string(),
                            (_, 0) => "nothing new".to_string(),
                            (_, count) => format!("{count} new or changed"),
                        };
                        send(tx, JobEvent::Done(index, note));
                    }
                    Err(err) => {
                        if process::was_cancelled() {
                            return Err(err);
                        }
                        failed.push(folder.clone());
                        send(tx, JobEvent::Failed(index, err));
                    }
                }
            }
            if !failed.is_empty() {
                return Err(format!(
                    "Pull requests: {changed} new or changed, {} failed: {}",
                    failed.len(),
                    failed.join(", ")
                ));
            }
            Ok(match (total, changed) {
                (0, _) => format!("{named} has no pull requests."),
                (_, 0) => format!("Pull requests of {named}: {total} saved, nothing new."),
                _ => format!("Pull requests of {named}: {total} saved, {changed} new or changed."),
            })
        });
    }

    /// Collects the forks of the ticked repositories, or the highlighted
    /// one, each in a folder beside the checkout.
    fn clone_forks_chosen(&mut self) {
        let folders = self.chosen();
        self.mode = Mode::List;
        if folders.is_empty() {
            self.notice("Select a repository first.", true);
            return;
        }
        // One repository is handed to a player: its forks are updated
        // when the story has them cloned, else cloned. Several have no
        // wish of their own and stay held.
        if let [only] = folders.as_slice() {
            let wish = if self.held_forks.contains_key(only) {
                HeldWish::ForksOf(only.clone())
            } else {
                HeldWish::CloneForks(only.clone())
            };
            if self.hands_over() {
                // As the live run goes on after its held check.
                self.marked.clear();
                self.hand_over(wish, &Queued::Forks(folders));
                return;
            }
        }
        if self.held() {
            return;
        }
        self.marked.clear();
        self.submit(Queued::Forks(folders));
    }

    /// Brings the forks of every repository up to date that has them
    /// cloned beside it, one repository after another in the progress
    /// dialog: "Update the forks of all repositories". The selection and
    /// the ticks play no part.
    pub fn update_all_forks(&mut self) {
        // Held (a demo), no folder is looked for: the forks are cloned
        // where the story gave some (`hold_forks`).
        let held = self.work_held;
        let folders: Vec<String> = self
            .installed
            .iter()
            .filter(|repo| {
                if held {
                    self.held_forks.contains_key(&repo.folder)
                } else {
                    gitops::forks_cloned(&repo.path)
                }
            })
            .map(|repo| repo.folder.clone())
            .collect();
        self.mode = Mode::List;
        if folders.is_empty() {
            self.notice(
                "No forks are cloned yet. Clone the forks of a repository first.",
                true,
            );
            return;
        }
        let task = Queued::Forks(folders.clone());
        if self.hand_over(HeldWish::AllForks(folders), &task) || self.held() {
            return;
        }
        self.submit(task);
    }

    /// Asks GitHub for the forks of the named folders and fetches them
    /// one repository after another in the progress dialog. The forks of
    /// `api` go into `api-fork` beside it: one repository with every fork
    /// as a remote, with all its branches and pull requests.
    fn clone_forks(&mut self, folders: &[String]) {
        struct Work {
            folder: String,
            path: PathBuf,
            original: (String, String),
            origin: String,
        }
        let work: Vec<Work> = self
            .installed
            .iter()
            .filter(|repo| folders.contains(&repo.folder))
            .map(|repo| Work {
                folder: repo.folder.clone(),
                path: repo.path.clone(),
                original: (repo.owner.clone(), repo.repo.clone()),
                origin: repo.origin.clone(),
            })
            .collect();
        if work.is_empty() {
            self.notice(
                format!("{} is no longer in this folder.", folders.join(", ")),
                true,
            );
            return;
        }
        let names: Vec<String> = work.iter().map(|work| work.folder.clone()).collect();
        // With every folder there already it is an update.
        let cloning = !work.iter().all(|work| gitops::forks_cloned(&work.path));
        let job = gitprogress::job(forks_title(&names, cloning), names.clone(), 0);
        let label = format!("{}…", job.title);
        let local = self.local_forks.clone();
        let token_of = self.token_getter();
        self.start_fork_job(label, job, move |tx| {
            let token = token_of();
            let mut tally = ForksTally::default();
            let mut failed = Vec::new();
            let mut last = None;
            for (index, work) in work.iter().enumerate() {
                if process::was_cancelled() {
                    return Err("cancelled".into());
                }
                send(tx, JobEvent::Start(index));
                match forks_of(
                    tx,
                    &work.path,
                    &work.original,
                    &work.origin,
                    &token,
                    local.as_deref(),
                ) {
                    Ok(None) => send(tx, JobEvent::Done(index, "no forks".into())),
                    Ok(Some((dest, saved))) => {
                        tally.add(&saved);
                        let mut note = format!(
                            "{} forks, {} fetched, {} with a folder",
                            saved.fetched + saved.unchanged + saved.gone,
                            saved.fetched,
                            saved.folders
                        );
                        if saved.gone > 0 {
                            note.push_str(&format!(", {} gone from GitHub", saved.gone));
                        }
                        if !saved.failed.is_empty() {
                            note.push_str(&format!(", {} not fetched", saved.failed.len()));
                        }
                        last = Some((dest, saved));
                        send(tx, JobEvent::Done(index, note));
                    }
                    Err(err) => {
                        if process::was_cancelled() {
                            return Err(err);
                        }
                        failed.push(work.folder.clone());
                        send(tx, JobEvent::Failed(index, err));
                    }
                }
            }
            if !failed.is_empty() {
                return Err(forks_failed_result(tally, &failed));
            }
            let last = last.as_ref().map(|(dest, saved)| (dest.as_path(), saved));
            Ok(forks_result(&names, tally, last))
        });
    }

    pub fn is_watched(&self, path: &Path) -> bool {
        self.watched
            .iter()
            .any(|known| paths::same_path(known, path))
    }

    /// How many repositories are watched, for the automatic pull.
    pub fn watched_count(&self) -> usize {
        self.watched.len()
    }

    /// For a repository the running job has an item for: how far it is, from
    /// 0 to 1, and its state in a few words, as the progress dialog shows
    /// them. None when no job is running (a finished one is not) or the job
    /// has no item for the repository.
    pub fn job_share_of(&self, folder: &str) -> Option<(f32, String)> {
        let job = self.job.as_ref().filter(|job| job.running())?;
        let item = job.items.iter().find(|item| item.name == folder)?;
        Some(item_share(item))
    }

    /// `job_share_of` for every repository at once: the running job's
    /// items by name, found once, for a caller that asks it of many rows.
    pub fn job_shares(&self) -> JobShares<'_> {
        let mut items = HashMap::new();
        if let Some(job) = self.job.as_ref().filter(|job| job.running()) {
            // The first item of a name, as `job_share_of` finds it.
            for item in &job.items {
                items.entry(item.name.as_str()).or_insert(item);
            }
        }
        JobShares(items)
    }

    fn watch_every(&self) -> Duration {
        Duration::from_secs(u64::from(self.watch_interval.max(1)) * 60)
    }

    /// Starts or stops the automatic pull for the chosen repositories.
    /// When all of them are watched already it stops; otherwise the rest
    /// join, and everything watched is pulled right away.
    pub fn toggle_watch(&mut self) {
        if self.held() {
            return;
        }
        let repos: Vec<(String, PathBuf)> = self
            .chosen_repos()
            .iter()
            .map(|repo| (repo.folder.clone(), repo.path.clone()))
            .collect();
        self.mode = Mode::List;
        if repos.is_empty() {
            self.notice("Select a repository first.", true);
            return;
        }
        let named = match repos.as_slice() {
            [(folder, _)] => folder.clone(),
            many => count_label(many.len()),
        };
        if repos.iter().all(|(_, path)| self.is_watched(path)) {
            self.watched
                .retain(|known| !repos.iter().any(|(_, path)| paths::same_path(known, path)));
            self.notice(format!("Auto-pull is off for {named}."), false);
        } else {
            for (_, path) in &repos {
                paths::push_path(&mut self.watched, path.clone());
            }
            self.watch_due = Instant::now();
            let every = match self.watch_interval {
                1 => "every minute".to_string(),
                minutes => format!("every {minutes} minutes"),
            };
            self.notice(
                format!("Auto-pull is on for {named}: {every} while DevAssist runs."),
                false,
            );
        }
        self.marked.clear();
        self.save_config();
    }

    /// Pulls the watched repositories once their interval is over and
    /// nothing else runs. It stays out of the progress dialog: the status
    /// line says what came in.
    fn start_due_watch(&mut self) -> bool {
        if self.watched.is_empty()
            || self.work_held
            || self.busy
            || self.fetching
            || self.status_pending > 0
            || self.fetch_after_read
            || !self.queue.is_empty()
            || Instant::now() < self.watch_due
        {
            return false;
        }
        self.watch_due = Instant::now() + self.watch_every();
        let work: Vec<(String, PathBuf)> = self
            .installed
            .iter()
            .filter(|repo| self.is_watched(&repo.path) && !repo.upstream_gone)
            .map(|repo| (repo.folder.clone(), repo.path.clone()))
            .collect();
        if work.is_empty() {
            return false;
        }
        process::clear_cancel();
        let named = match work.as_slice() {
            [(folder, _)] => folder.clone(),
            many => count_label(many.len()),
        };
        self.watch_begins(named);
        let pull_requests = self.pull_requests;
        self.worker.spawn(move |tx| {
            let token = github::token();
            let how = gitops::Fetch {
                token: token.as_deref(),
                pull_requests,
            };
            let mut updated = Vec::new();
            let mut failed = Vec::new();
            for (folder, path) in work {
                if process::was_cancelled() {
                    break;
                }
                match gitops::update(&path, how, |_, _| {}, |_, _| {}) {
                    Ok(result) if result.changed() => updated.push(folder),
                    Ok(_) => {}
                    Err(err) => failed.push((folder, err)),
                }
            }
            let _ = tx.send(Msg::Watched { updated, failed });
        });
        true
    }

    /// An automatic pull of `named` (a folder, or how many) begins: the
    /// core is busy without a job, and the status line says so in the
    /// words its row in `running` has.
    fn watch_begins(&mut self, named: String) {
        self.busy = true;
        self.watch_status = Some((self.status.clone(), self.status_error));
        self.work_label = format!("{WATCH_LABEL} {named}…");
        self.notice(self.work_label.clone(), false);
    }

    /// An automatic pull is done: say what came in, and read the rows
    /// again where they stand.
    fn on_watched(&mut self, updated: Vec<String>, failed: Vec<(String, String)>) {
        self.busy = false;
        let cancelled = process::was_cancelled();
        process::clear_cancel();
        let before = self.watch_status.take();
        if cancelled {
            self.notice("Cancelled.", false);
        } else if let [(folder, err)] = failed.as_slice() {
            self.notice(format!("Auto-pull of {folder} failed: {err}"), true);
        } else if !failed.is_empty() {
            let names: Vec<&str> = failed.iter().map(|(folder, _)| folder.as_str()).collect();
            self.notice(
                format!(
                    "Auto-pull failed for {}: {}",
                    count_label(failed.len()),
                    names.join(", ")
                ),
                true,
            );
        } else if !updated.is_empty() {
            self.notice(format!("Auto-pull updated {}.", updated.join(", ")), false);
        } else if let Some((text, error)) = before
            && self.status.starts_with(WATCH_LABEL)
        {
            // Nothing new: the status line goes back to what it said.
            self.notice(text, error);
        }
        self.generation += 1;
        self.spawn_status(self.generation, false);
    }

    pub fn update_all(&mut self) {
        if self.installed.is_empty() {
            self.notice("There are no repositories to update.", true);
            return;
        }
        self.mode = Mode::List;
        if self.work_held && self.player_listens {
            // What a live run of all would update, named now.
            let folders: Vec<String> = self
                .installed
                .iter()
                .filter(|repo| !skips_update(repo))
                .map(|repo| repo.folder.clone())
                .collect();
            if folders.is_empty() {
                let total = self.installed.len();
                self.notice(format!("All {total} repositories are up to date."), false);
            } else {
                let skipped = Some(self.installed.len() - folders.len());
                let wish = HeldWish::Update {
                    names: folders,
                    skipped,
                };
                self.hand_over(wish, &Queued::UpdateAll);
            }
            return;
        }
        self.submit(Queued::UpdateAll);
    }

    /// Updates the named folders: one on its own, several as a batch.
    fn update_folders(&mut self, folders: &[String]) {
        let mut work: Vec<Planned> = self
            .installed
            .iter()
            .filter(|repo| folders.contains(&repo.folder))
            .map(|repo| Planned {
                folder: repo.folder.clone(),
                path: repo.path.clone(),
                expected: repo.incoming_branches(),
                skip: false,
                gone: repo.ready && repo.error.is_none() && repo.upstream_gone,
            })
            .collect();
        if work.len() > 1 {
            let total = work.len();
            self.update_batch(work, 0, total);
            return;
        }
        let Some(Planned {
            folder,
            path,
            expected,
            ..
        }) = work.pop()
        else {
            self.notice(
                format!("{} is no longer in this folder.", folders.join(", ")),
                true,
            );
            return;
        };
        let job = update_job(vec![folder.clone()], None);
        let label = format!("{}…", job.title);
        let pull_requests = self.pull_requests;
        self.start_job(label, Some(job), move |tx| {
            let token = github::token();
            let how = gitops::Fetch {
                token: token.as_deref(),
                pull_requests,
            };
            send(tx, JobEvent::Start(0));
            let up_to_date = pull_one(tx, &path, how, expected)?;
            Ok(update_one_result(&folder, up_to_date))
        });
    }

    fn run_update_all(&mut self) {
        let total = self.installed.len();
        if total == 0 {
            self.notice("There are no repositories to update.", true);
            return;
        }
        let work: Vec<Planned> = self
            .installed
            .iter()
            .map(|repo| Planned {
                folder: repo.folder.clone(),
                path: repo.path.clone(),
                expected: repo.incoming_branches(),
                skip: skips_update(repo),
                gone: repo.ready && repo.error.is_none() && repo.upstream_gone,
            })
            .filter(|item| !item.skip)
            .collect();
        let skipped = total - work.len();
        if work.is_empty() {
            self.notice(format!("All {total} repositories are up to date."), false);
            return;
        }
        self.update_batch(work, skipped, total);
    }

    /// Updates `work` one after another in the progress dialog. `skipped`
    /// of the `total` were left out because they had nothing new.
    fn update_batch(&mut self, work: Vec<Planned>, skipped: usize, total: usize) {
        let names = work.iter().map(|item| item.folder.clone()).collect();
        let job = update_job(names, Some(skipped));
        let label = format!("{}…", job.title);
        let pull_requests = self.pull_requests;
        self.start_job(label, Some(job), move |tx| {
            let token = github::token();
            let how = gitops::Fetch {
                token: token.as_deref(),
                pull_requests,
            };
            let mut updated = 0;
            let mut current = skipped;
            let mut failed = Vec::new();
            for (index, item) in work.iter().enumerate() {
                if process::was_cancelled() {
                    return Err("cancelled".into());
                }
                if item.gone {
                    failed.push(item.folder.clone());
                    send(tx, JobEvent::Failed(index, "upstream is gone".into()));
                    continue;
                }
                send(tx, JobEvent::Start(index));
                match pull_one(tx, &item.path, how, item.expected) {
                    Ok(true) => {
                        current += 1;
                        send(tx, JobEvent::Done(index, "up to date".into()));
                    }
                    Ok(false) => {
                        updated += 1;
                        send(tx, JobEvent::Done(index, "updated".into()));
                    }
                    Err(err) => {
                        if process::was_cancelled() {
                            return Err(err);
                        }
                        failed.push(item.folder.clone());
                        send(tx, JobEvent::Failed(index, err));
                    }
                }
            }
            update_batch_result(updated, current, &failed, total)
        });
    }

    pub fn begin_remove(&mut self) {
        if self.marked.is_empty()
            && let Some(group) = self.selected_group()
        {
            self.dissolve_group(&group);
            return;
        }
        let folders = self.chosen();
        if folders.is_empty() {
            self.notice("Select a repository to remove.", true);
            return;
        }
        self.mode = Mode::ConfirmRemove { folders };
    }

    /// Says that repositories must be picked before anything is removed,
    /// and changes nothing else. The window calls it for `d` on a group's
    /// header with nothing ticked, where [`Repos::begin_remove`] would
    /// dissolve the group without asking.
    pub fn ask_for_repositories_to_remove(&mut self) {
        self.notice("Pick repositories to remove.", true);
    }

    /// The folders the remove dialog asks about, in its order. Empty when
    /// the dialog is not open.
    pub fn remove_lines(&self) -> Vec<RemoveLine> {
        let Mode::ConfirmRemove { folders } = &self.mode else {
            return Vec::new();
        };
        folders
            .iter()
            .map(|folder| {
                let repo = self.installed.iter().find(|repo| &repo.folder == folder);
                let state = match repo {
                    None => RemoveState::Gone,
                    Some(repo) if repo.dirty => RemoveState::Dirty,
                    Some(repo) if !repo.ready || repo.error.is_some() => RemoveState::Unread,
                    Some(_) => RemoveState::Clean,
                };
                RemoveLine {
                    name: folder.clone(),
                    path: repo.map(|repo| repo.path.clone()).unwrap_or_default(),
                    state,
                }
            })
            .collect()
    }

    /// Closes the remove dialog and goes back to the list. Nothing is
    /// removed and the ticks stay.
    pub fn cancel_remove(&mut self) {
        if matches!(self.mode, Mode::ConfirmRemove { .. }) {
            self.mode = Mode::List;
        }
    }

    pub fn confirm_remove(&mut self) {
        let Mode::ConfirmRemove { folders } = self.mode.clone() else {
            return;
        };
        self.mode = Mode::List;
        // Held, the dialog closes and the ticks stay.
        if self.held() {
            return;
        }
        self.marked.clear();
        self.submit(Queued::Remove(folders));
    }

    fn remove_folders(&mut self, folders: Vec<String>) {
        let targets: Vec<(String, PathBuf)> = self
            .installed
            .iter()
            .filter(|repo| folders.contains(&repo.folder))
            .map(|repo| (repo.folder.clone(), repo.path.clone()))
            .collect();
        if targets.is_empty() {
            self.notice(
                format!("{} is no longer on the list.", folders.join(", ")),
                true,
            );
            return;
        }
        self.removing
            .extend(targets.iter().map(|(_, path)| path.clone()));
        if let [(folder, path)] = targets.as_slice() {
            let (folder, path) = (folder.clone(), path.clone());
            self.start_job(format!("Removing {folder}…"), None, move |_tx| {
                remove_or_gone(&path)?;
                Ok(format!("Removed {folder}."))
            });
            return;
        }
        let label = format!("Removing {}…", count_label(targets.len()));
        self.start_job(label, None, move |_tx| {
            let mut removed = 0;
            let mut failed = Vec::new();
            for (folder, path) in &targets {
                if process::was_cancelled() {
                    return Err("cancelled".into());
                }
                match remove_or_gone(path) {
                    Ok(()) => removed += 1,
                    Err(err) => failed.push(format!("{folder} ({err})")),
                }
            }
            if failed.is_empty() {
                Ok(format!("Removed {}.", count_label(removed)))
            } else {
                Err(format!(
                    "Removed {removed}, {} failed: {}",
                    failed.len(),
                    failed.join(", ")
                ))
            }
        });
    }

    /// Enter in Add: asks where the chosen repositories should go.
    pub fn clone_selected(&mut self) {
        match self.add_choice() {
            Ok(AddChoice::Clone(remotes)) => {
                self.prompt = Some(Purpose::Clone(remotes).prompt(&self.clone_dir));
                self.mode = Mode::Path;
            }
            Ok(AddChoice::ListAccount) => self.list_typed_account(),
            Err(err) => self.notice(err, true),
        }
    }

    /// Enter in Add and then in the folder question, in one step, with
    /// `folder` as the question's text: the ticked repositories, or the
    /// highlighted one when none is ticked, are cloned into it. The
    /// question is never open.
    ///
    /// `Ok` when the clone was submitted: the ticks are gone, `clone_dir`
    /// is the folder (saved when it changed) and the mode is what the
    /// question's Enter leaves: the list, under the run's progress dialog
    /// when the clone starts at once. The folder is made when it runs.
    /// `Ok` too when nothing is listed and a plain word is typed: that
    /// account is listed, as Enter in Add does, and the mode stays Add.
    /// Held, it is `Ok` with the mode the list, `HELD` on the status line,
    /// the ticks and `clone_dir` kept, and nothing made or started; the
    /// folder is then checked by its text alone, not looked at.
    /// `Err` holds Add's words or the question's; nothing changed and the
    /// mode is still Add. Outside Add it is `Err("Add is not open.")` and
    /// changes nothing, whatever else is open.
    pub fn clone_marked_into(&mut self, folder: &str) -> Result<(), String> {
        if self.mode != Mode::Add {
            return Err("Add is not open.".into());
        }
        let remotes = match self.add_choice()? {
            AddChoice::Clone(remotes) => remotes,
            AddChoice::ListAccount => {
                self.list_typed_account();
                return Ok(());
            }
        };
        let mut prompt = Purpose::Clone(remotes).prompt(&self.clone_dir);
        prompt.set_input(folder);
        // Held, the text alone: no folder is looked at.
        let folder = if self.work_held {
            pathprompt::resolve_text(&prompt.input)?
        } else {
            prompt.folder()?
        };
        self.answer_path(prompt.purpose, folder);
        Ok(())
    }

    /// What Enter in Add asks for: the ticked repositories that are not on
    /// the list yet, or else the highlighted one. `Err` says why there is
    /// nothing to clone.
    fn add_choice(&self) -> Result<AddChoice, String> {
        if !self.add_marked.is_empty() {
            let remotes: Vec<RemoteRepo> = self
                .add_marked
                .iter()
                .filter(|remote| !self.is_installed(remote))
                .cloned()
                .collect();
            if remotes.is_empty() {
                return Err("Those repositories are on the list already.".into());
            }
            return Ok(AddChoice::Clone(remotes));
        }
        if self.add_list().is_empty() && self.add_word().is_some() {
            return Ok(AddChoice::ListAccount);
        }
        let missing = || "Select a repository to add.".to_string();
        let id = self.add_selected.as_ref().ok_or_else(missing)?;
        let remote = self
            .add_list()
            .into_iter()
            .find(|repo| repo.id().eq_ignore_ascii_case(id))
            .ok_or_else(missing)?;
        if self.is_installed(&remote) {
            return Err(format!("{} is on the list already.", remote.id()));
        }
        Ok(AddChoice::Clone(vec![remote]))
    }

    /// Clones `remotes` into `dir`, one after another. One failure does
    /// not stop the rest. A checkout of the same repository that already
    /// sits there is put on the list instead.
    fn clone_remotes(&mut self, remotes: Vec<RemoteRepo>, dir: PathBuf) {
        let jobs: Vec<(String, String, String)> = remotes
            .into_iter()
            .filter(|remote| !self.is_installed(remote))
            .map(|remote| {
                let url = gitops::clone_url(
                    &remote.owner,
                    &remote.name,
                    self.protocol,
                    &self.installed,
                    &remote.clone_url,
                );
                (remote.owner, remote.name, url)
            })
            .collect();
        if jobs.is_empty() {
            self.notice("Those repositories are on the list already.", true);
            return;
        }
        if let Err(err) = std::fs::create_dir_all(&dir) {
            self.notice(format!("could not create {}: {err}", dir.display()), true);
            return;
        }
        let root = dir;
        let count = jobs.len();
        let names: Vec<String> = jobs
            .iter()
            .map(|(owner, name, _)| format!("{owner}/{name}"))
            .collect();
        let (title, label) = match jobs.as_slice() {
            [(owner, name, _)] => (
                format!("Cloning {owner}/{name}"),
                format!("Cloning {name}…"),
            ),
            _ => (
                format!("Cloning {}", count_label(count)),
                format!("Cloning {}…", count_label(count)),
            ),
        };
        let job = gitprogress::job(title, names, 0);
        self.start_job(label, Some(job), move |tx| {
            let token = github::token();
            let single = jobs.len() == 1;
            let mut cloned = 0;
            let mut adopted = 0;
            // Local branches made for the other branches of the clones.
            let mut branches = 0;
            let mut failed = Vec::new();
            for (index, (owner, name, url)) in jobs.iter().enumerate() {
                if process::was_cancelled() {
                    return Err("cancelled".into());
                }
                let id = format!("{owner}/{name}");
                if let Some(path) = gitops::existing_checkout(&root, owner, name) {
                    send(tx, JobEvent::Start(index));
                    send_line(
                        tx,
                        &format!(
                            "{} is a checkout of {id} already. It is on the list now.",
                            path.display()
                        ),
                        false,
                    );
                    let _ = tx.send(Msg::Cloned(path));
                    send(tx, JobEvent::Done(index, "already there".into()));
                    adopted += 1;
                    continue;
                }
                let dest = match gitops::clone_destination(&root, owner, name) {
                    Ok(dest) => dest,
                    Err(err) if single => return Err(err),
                    Err(err) => {
                        send(tx, JobEvent::Failed(index, err));
                        failed.push(id);
                        continue;
                    }
                };
                send(tx, JobEvent::Start(index));
                match gitops::clone_repo(url, &dest, token.as_deref(), |line, progress| {
                    send_line(tx, line, progress)
                }) {
                    Ok(()) => {
                        cloned += 1;
                        // A clone only checks out the default branch. The
                        // others get local branches, as an update makes them.
                        match gitops::track_remote_branches(&dest, |line, progress| {
                            send_line(tx, line, progress)
                        }) {
                            Ok(done) => branches += done.created.len(),
                            Err(err) => {
                                send_line(tx, &format!("other branches: {err}"), false);
                            }
                        }
                        let _ = tx.send(Msg::Cloned(dest));
                        send(tx, JobEvent::Done(index, "cloned".into()));
                    }
                    Err(err) => {
                        if single || process::was_cancelled() {
                            return Err(err);
                        }
                        send(tx, JobEvent::Failed(index, err));
                        failed.push(id);
                    }
                }
            }
            let place = root.display();
            let extra = match branches {
                0 => String::new(),
                1 => " 1 more branch was set up.".to_string(),
                count => format!(" {count} more branches were set up."),
            };
            match (failed.is_empty(), jobs.as_slice()) {
                (true, [(_, name, _)]) if adopted == 1 => Ok(format!(
                    "{name} was in {place} already. It is on the list now."
                )),
                (true, [(_, name, _)]) => Ok(format!("Cloned {name} into {place}.{extra}")),
                (true, _) if adopted > 0 => Ok(format!(
                    "Cloned {cloned} into {place}. {adopted} already there.{extra}"
                )),
                (true, _) => Ok(format!(
                    "Cloned {} into {place}.{extra}",
                    count_label(cloned)
                )),
                (false, _) => Err(format!(
                    "Cloned {cloned}, {} failed: {}",
                    failed.len(),
                    failed.join(", ")
                )),
            }
        });
    }

    /// Fetches and re-reads everything, unless that is happening or queued
    /// already.
    pub fn refresh(&mut self) {
        if self.fetching && !self.busy {
            self.notice("Already checking the repositories.", false);
        } else if self
            .queue
            .iter()
            .any(|task| matches!(task, Queued::Refresh))
        {
            self.notice("A refresh is already queued.", false);
        } else {
            self.submit(Queued::Refresh);
        }
    }

    /// Runs `task` now, or queues it behind whatever is running.
    fn submit(&mut self, task: Queued) {
        if self.held() {
            return;
        }
        if !(self.busy || self.fetching) && self.queue.is_empty() {
            self.dialog_hidden = false;
            self.begin(task);
            return;
        }
        let label = task.label();
        self.queue.push_back(task);
        self.notice(queued_words(&label, self.queue.len()), false);
    }

    fn begin(&mut self, task: Queued) {
        match task {
            Queued::Update(folders) => self.update_folders(&folders),
            Queued::UpdateAll => self.run_update_all(),
            Queued::Remove(folders) => self.remove_folders(folders),
            Queued::Clone(remotes, dir) => self.clone_remotes(remotes, dir),
            Queued::Import(dir) => self.import_folder(&dir),
            Queued::Refresh => self.reload_lists(false, true),
            Queued::PullRequests(folders) => self.save_pull_requests(&folders),
            Queued::Forks(folders) => self.clone_forks(&folders),
            Queued::Move(repos, dir) => self.move_checkouts(repos, dir),
            Queued::Service(name, path, url) => self.push_to_service(name, path, url),
        }
    }

    /// Starts the oldest queued task once nothing else runs. A run that
    /// failed stays on screen first: the queue waits until its dialog is
    /// closed.
    pub fn start_queued(&mut self) -> bool {
        if self.work_held || self.busy || self.fetching || self.queue.is_empty() {
            return false;
        }
        if self.failed_on_screen() {
            return false;
        }
        let Some(task) = self.queue.pop_front() else {
            return false;
        };
        // A dialog the user hid stays hidden for the runs that follow.
        let before = self.mode.clone();
        self.begin(task);
        if self.dialog_hidden && before != Mode::Progress && self.mode == Mode::Progress {
            self.mode = before;
        }
        true
    }

    /// A run that failed is in the progress dialog: what is queued waits
    /// until the dialog is closed.
    fn failed_on_screen(&self) -> bool {
        self.mode == Mode::Progress
            && self
                .job
                .as_ref()
                .is_some_and(|job| matches!(job.result, Some(Err(_))))
    }

    /// Forgets everything that waits. Returns how many tasks that was.
    pub fn drop_queue(&mut self) -> usize {
        let dropped = self.queue.len();
        self.queue.clear();
        dropped
    }

    pub fn cancel_work(&mut self) {
        // Held, a run on screen is the demo's: nothing runs to stop, and
        // the status line says so, as for every other held action. With a
        // player, the cancel is its to act on (`take_held_cancel`): the
        // dialog says it is cancelling and what waited is dropped, as a
        // live cancel drops the queue; nothing is said.
        // Held wishes that wait with no run are handled the same way: there
        // is only nothing to stop.
        let running = self.held_running();
        if running || (self.work_held && !self.held_queue.is_empty()) {
            if self.player_listens {
                self.held_queue.clear();
                if running {
                    self.held_cancel = true;
                    if let Some(job) = self.job.as_mut() {
                        job.cancelling = true;
                    }
                }
            } else {
                self.held();
            }
            return;
        }
        if self.busy || self.fetching {
            process::request_cancel();
            if let Some(job) = self.job.as_mut().filter(|job| job.running()) {
                job.cancelling = true;
            }
            match self.drop_queue() {
                0 => self.notice("Cancelling…", false),
                1 => self.notice("Cancelling… The queued task is dropped too.", false),
                count => self.notice(
                    format!("Cancelling… The {count} queued tasks are dropped too."),
                    false,
                ),
            }
        }
    }

    pub fn quit(&mut self) {
        // Stop git only if this app started some. The cancel flag is shared
        // by everything in the process, so it is not raised without need.
        if self.busy || self.fetching || self.status_pending > 0 {
            process::request_cancel();
        }
        self.should_quit = true;
    }

    fn notice(&mut self, text: impl Into<String>, error: bool) {
        self.status = text.into();
        self.status_error = error;
        self.status_stamp += 1;
    }

    /// How often the status has been said so far: it grows by one each
    /// time the core says something, the same words again too.
    pub fn status_stamp(&self) -> u64 {
        self.status_stamp
    }

    /// What the core said since the person last did something to the
    /// open fork overview (opened it, moved its highlight, changed its
    /// filter, sort or segment, or read it again), and whether it is an
    /// error; `None` when it said nothing since, or no overview is open.
    /// For a window, whose status line shows the overview's own sentence
    /// otherwise.
    pub fn fork_notice(&self) -> Option<(&str, bool)> {
        self.forks
            .as_ref()
            .filter(|view| self.status_stamp > view.seen)
            .map(|_| (self.status.as_str(), self.status_error))
    }

    /// Notes that the person did something to the open fork overview:
    /// what the core said before is old news to it (`fork_notice`).
    fn forks_looked_at(&mut self) {
        let stamp = self.status_stamp;
        if let Some(view) = self.forks.as_mut() {
            view.seen = stamp;
        }
    }

    fn ready_message(&self) -> String {
        let behind = self
            .installed
            .iter()
            .filter(|repo| repo.sync_counts().1 > 0)
            .count();
        let mut text = if self.installed.is_empty() {
            "No repositories installed.".to_string()
        } else if behind == 0 {
            format!("{} installed.", self.installed.len())
        } else if behind == 1 {
            format!("{} installed. 1 is behind.", self.installed.len())
        } else {
            format!("{} installed. {behind} are behind.", self.installed.len())
        };
        match self
            .installed
            .iter()
            .filter(|repo| repo.remote_new > 0)
            .count()
        {
            0 => {}
            1 => text.push_str(" 1 has new commits on other branches."),
            n => text.push_str(&format!(" {n} have new commits on other branches.")),
        }
        text
    }

    /// Runs `work` on its own thread. With a `job`, the progress dialog
    /// opens and follows it; without one, only the status line does.
    fn start_job<F>(&mut self, label: String, job: Option<Job>, work: F)
    where
        F: FnOnce(&Sender<Msg>) -> Result<String, String> + Send + 'static,
    {
        process::clear_cancel();
        self.busy = true;
        self.work_label.clone_from(&label);
        self.job_whole = false;
        self.job_close_at = None;
        self.fork_watch = None;
        if let Some(job) = job {
            self.job = Some(job);
            self.job_stamp += 1;
            // Someone in another dialog is not pulled out of it.
            if matches!(self.mode, Mode::List | Mode::Filter | Mode::Progress) {
                self.mode = Mode::Progress;
            }
        }
        self.notice(label, false);
        self.worker.spawn(move |tx| {
            let result = work(tx);
            let _ = tx.send(Msg::JobFinished(result));
        });
    }

    /// Runs a fetch of forks as `start_job` runs a job, and marks the job
    /// as one, so that its lines are read for `fork_progress`.
    fn start_fork_job<F>(&mut self, label: String, job: Job, work: F)
    where
        F: FnOnce(&Sender<Msg>) -> Result<String, String> + Send + 'static,
    {
        self.start_job(label, Some(job), work);
        self.fork_watch = Some(ForkWatch::default());
    }

    /// How far the fetch of forks that `job` is stands: the task running
    /// now, once its lines have said how many forks there are; between two
    /// tasks of a run of several, until the next says its total, the count
    /// of the one before; once the run has ended, its last count. A count
    /// that is not the running task's shows no pause: a pause belongs to
    /// the moment it was said. None without a job, for a job that is not a
    /// fetch of forks, and before any task said its total; the next job
    /// starts from nothing.
    pub fn fork_progress(&self) -> Option<ForkProgress> {
        let job = self.job.as_ref()?;
        let mut progress = self.fork_watch.as_ref()?.progress()?;
        if !job.running() {
            progress.pause = None;
        }
        Some(progress)
    }

    /// The collection folder of the count `fork_progress` gives.
    pub fn fork_job_into(&self) -> Option<PathBuf> {
        self.job.as_ref()?;
        self.fork_watch.as_ref()?.folder().map(Path::to_path_buf)
    }

    /// Which run `job` is: a number that changes each time a run with a
    /// dialog starts (or a held one is given), so that what is shown of one
    /// run is not taken for another's.
    pub fn job_stamp(&self) -> u64 {
        self.job_stamp
    }

    /// Gives a held session a fetch of forks that runs for `repo` (by row
    /// name) and has said `lines` (each with whether it is a progress
    /// line), and shows it in the progress dialog: story data for a demo.
    /// No worker runs it, so it never ends by itself; Cancel says the held
    /// notice (with a player, the cancel is the player's) and Hide hides
    /// it. It is `hold_forks_job` of one repository whose forks are
    /// cloned. A live session gets nothing here.
    pub fn hold_fork_job(&mut self, repo: &str, lines: &[(&str, bool)]) {
        self.hold_forks_job(&[repo], false, lines);
    }

    /// Gives a held session `job` as a run that starts now, for a player
    /// to play (`held_player`): as a live run starts, it gets a stamp of
    /// its own (`job_stamp`), the status line says its title, and it
    /// opens in the progress dialog unless someone is in another dialog,
    /// and nothing of the run before (its fetch of forks, its closing, a
    /// cancel of it) carries over. A dialog the person hid shows again,
    /// except for a run of a wish that waited in the queue
    /// (`take_held_wish`): that one stays out of the way, as the live
    /// queue's runs do, until the person shows it (`show_job`). Nothing
    /// runs it: it is not busy, nothing is fetched or queued, and it ends
    /// only by `end_held_job`. Its events go to `held_job_event`, as a
    /// worker would send them. A live session gets nothing here, and
    /// nothing is said.
    pub fn hold_job(&mut self, job: Job) {
        if !self.work_held {
            return;
        }
        let stay_hidden = std::mem::take(&mut self.held_from_queue) && self.dialog_hidden;
        self.notice(format!("{}…", job.title), false);
        self.job = Some(job);
        self.job_stamp += 1;
        self.fork_watch = None;
        self.job_close_at = None;
        self.held_cancel = false;
        if stay_hidden {
            return;
        }
        self.dialog_hidden = false;
        if matches!(self.mode, Mode::List | Mode::Filter | Mode::Progress) {
            self.mode = Mode::Progress;
        }
    }

    /// Hands `event` to the held run that plays, as a worker's
    /// `Msg::Job` would reach it: its progress, output, steps and what
    /// each repository ended with, and the count of a fetch of forks.
    /// Nothing else can be sent this way. Nothing happens live or without
    /// a held run that plays.
    pub fn held_job_event(&mut self, event: JobEvent) {
        if self.held_running() {
            self.on_msg(Msg::Job(event));
        }
    }

    /// Ends the held run that plays (`hold_job`, `hold_fork_job`) with
    /// `result`, as a live run ends: what still ran is done, or failed
    /// with the error; the dialog shows its result line and Close and
    /// waits to be closed; the status line says the result (an error as
    /// one). An error that is the core's word for a cancel ("cancelled",
    /// or "Cancelled.") ends it as a cancelled run, saying "Cancelled.".
    /// A fetch of forks keeps its last count, and an open fork overview
    /// takes the forks `hold_forks` gave it, so give those first. The
    /// rows are not read again, no folder is looked at, nothing starts:
    /// what was asked meanwhile is the player's to take next
    /// (`take_held_wish`). Nothing happens live or without a running job.
    pub fn end_held_job(&mut self, result: Result<String, String>) {
        if !self.work_held {
            return;
        }
        let Some(job) = self.job.as_mut().filter(|job| job.running()) else {
            return;
        };
        let cancelled = result.as_ref().is_err_and(|err| is_cancelled_text(err));
        job.finish(result.clone(), cancelled);
        self.held_cancel = false;
        let (words, error) = finished_words(result, cancelled, false);
        self.notice(words, error);
        // A run may have fetched the forks that are on screen; what it
        // said stays news to them.
        if self
            .forks
            .as_ref()
            .is_some_and(|view| self.held_forks.contains_key(&view.repo))
        {
            self.read_forks();
        }
    }

    /// Gives a held session a fetch of the forks of `repos` (row names,
    /// one task each, in this order), the first running and having said
    /// `lines` (each with whether it is a progress line), as `hold_job`
    /// gives a run: titled as the live run is (`forks_title`), "Cloning
    /// the forks of …" when it clones them (`cloning`), else "Updating
    /// the forks of …". Its lines are read for `fork_progress`; no worker
    /// counts its pauses down, so they stand as they were said until the
    /// next line. A player feeds it with `held_job_event` and ends it with
    /// `end_held_job`. Held only: a live session gets nothing here.
    pub fn hold_forks_job(&mut self, repos: &[&str], cloning: bool, lines: &[(&str, bool)]) {
        if !self.work_held {
            return;
        }
        let names: Vec<String> = repos.iter().map(|repo| (*repo).to_string()).collect();
        self.hold_job(gitprogress::job(forks_title(&names, cloning), names, 0));
        // No worker counts its pauses down: they stand as they were said.
        self.fork_watch = Some(ForkWatch::held());
        self.on_msg(Msg::Job(JobEvent::Start(0)));
        for (line, progress) in lines {
            self.on_msg(Msg::Job(JobEvent::Line((*line).to_string(), *progress)));
        }
    }

    pub fn reload_lists(&mut self, keep_status: bool, fetch: bool) {
        // Held, it only reads what is on disk.
        let fetch = fetch && !self.work_held;
        if self.busy || self.fetching {
            self.notice("Wait for the current Git command to finish.", true);
            return;
        }
        process::clear_cancel();
        self.generation += 1;
        self.fetching = fetch;
        self.fetch_after_read = false;
        self.load_rows();
        self.prune_marks();
        if !keep_status {
            self.notice(
                if fetch {
                    checking_words(self.installed.len())
                } else {
                    format!("Reading {} repositories…", self.installed.len())
                },
                false,
            );
        }
        self.spawn_status(self.generation, fetch);
        self.reload_github_only();
        self.reload_pull_counts();
    }

    /// True once: when the first local read after startup is done and
    /// nothing else is going on.
    fn startup_fetch_due(&mut self) -> bool {
        std::mem::take(&mut self.fetch_after_read)
            && !self.work_held
            && !self.busy
            && !self.installed.is_empty()
            && !process::was_cancelled()
    }

    /// Fetches every repository in the background. The rows keep what
    /// they show and change as each fetch lands.
    fn fetch_in_place(&mut self) {
        self.generation += 1;
        self.fetching = true;
        self.notice(checking_words(self.installed.len()), false);
        self.spawn_status(self.generation, true);
    }

    /// The pull requests `repo` has on GitHub, once GitHub has answered.
    pub fn pull_counts(&self, repo: &LocalRepo) -> Option<github::PullCounts> {
        self.pulls.get(&pulls_key(&repo.owner, &repo.repo)).copied()
    }

    /// New and changed pull requests on the remote that `repo` has not
    /// saved, as the last fetch found them.
    pub fn pending_pulls(&self, repo: &LocalRepo) -> gitops::PendingPulls {
        self.pulls_pending
            .get(&repo.path)
            .copied()
            .unwrap_or_default()
    }

    /// Asks GitHub in the background how many pull requests every
    /// repository has, by state. Needs a sign-in; without one the column
    /// stays empty.
    fn reload_pull_counts(&mut self) {
        if self.work_held || self.github_held {
            return;
        }
        let mut repos: Vec<(String, String)> = Vec::new();
        for repo in &self.installed {
            if repo.owner.is_empty() || repo.repo.is_empty() {
                continue;
            }
            let key = pulls_key(&repo.owner, &repo.repo);
            if !repos
                .iter()
                .any(|(owner, name)| pulls_key(owner, name) == key)
            {
                repos.push((repo.owner.clone(), repo.repo.clone()));
            }
        }
        if repos.is_empty() {
            return;
        }
        self.pulls_generation += 1;
        let generation = self.pulls_generation;
        self.worker.spawn(move |tx| {
            let Some(token) = github::token() else {
                return;
            };
            let Ok(answers) = github::fetch_pull_counts(&repos, &token) else {
                return;
            };
            let counts = repos
                .iter()
                .zip(answers)
                .filter_map(|((owner, name), counts)| Some((pulls_key(owner, name), counts?)))
                .collect();
            let _ = tx.send(Msg::Pulls { generation, counts });
        });
    }

    fn reload_github_only(&mut self) {
        #[cfg(test)]
        {
            self.catalog_asks += 1;
        }
        if self.work_held || self.github_held {
            return;
        }
        self.remote_generation += 1;
        self.remotes_state = RemoteState::Loading;
        let generation = self.remote_generation;
        let owners = self.owners.clone();
        let pinned = self.pinned.clone();
        self.worker.spawn(move |tx| {
            let catalog = github::fetch_catalog(&owners, &pinned);
            let _ = tx.send(Msg::Github {
                generation,
                catalog,
            });
        });
    }

    fn spawn_status(&mut self, generation: u64, fetch: bool) {
        // Held, every status read is a local one.
        let fetch = fetch && !self.work_held;
        let repos: Vec<(String, PathBuf)> = self
            .installed
            .iter()
            .map(|repo| (repo.folder.clone(), repo.path.clone()))
            .collect();
        self.status_pending = repos.len();
        self.round_fetched = 0;
        if repos.is_empty() {
            self.fetching = false;
            if !self.busy
                && (self.status.starts_with("Reading") || self.status.starts_with("Checking"))
            {
                self.notice("No repositories installed.".to_string(), false);
            }
            return;
        }
        let token = if fetch { self.token_getter()() } else { None };
        let pull_requests = self.pull_requests;
        let queue = std::sync::Arc::new(std::sync::Mutex::new(repos));
        let workers = (if fetch { 4 } else { 8 }).min(self.status_pending.max(1));
        for _ in 0..workers {
            let queue = queue.clone();
            let token = token.clone();
            self.worker.spawn(move |tx| {
                loop {
                    let next = queue.lock().ok().and_then(|mut queue| queue.pop());
                    let Some((folder, path)) = next else {
                        break;
                    };
                    let fetch_this = fetch && !process::was_cancelled();
                    let how = gitops::Fetch {
                        token: token.as_deref(),
                        pull_requests,
                    };
                    let check = gitops::check(&path, fetch_this, how);
                    if tx
                        .send(Msg::Status {
                            generation,
                            folder,
                            check,
                        })
                        .is_err()
                    {
                        break;
                    }
                }
            });
        }
    }

    /// The last row of a round of status checks has landed, the round
    /// `cancelled` or not: the fetch is over, and the status line says
    /// how it went. A fetch that was not cancelled and reached the remote
    /// of at least one row (`round_fetched`) is the last fetch
    /// (`fetched_at`); any other round leaves the time as it was.
    fn round_ended(&mut self, cancelled: bool) {
        let fetched = std::mem::take(&mut self.fetching);
        if cancelled {
            if !self.busy {
                self.notice("Cancelled.".to_string(), false);
            }
            return;
        }
        if fetched && self.round_fetched > 0 {
            self.fetched_at = Some(Instant::now());
        }
        if !self.busy && (self.status.starts_with("Reading") || self.status.starts_with("Checking"))
        {
            self.notice(self.ready_message(), false);
        }
    }

    #[doc(hidden)]
    pub fn on_msg(&mut self, message: Msg) {
        match message {
            Msg::Status {
                generation,
                folder,
                check,
            } => {
                if generation != self.generation {
                    return;
                }
                if check.fetched {
                    self.round_fetched += 1;
                }
                if let Some(repo) = self.installed.iter_mut().find(|repo| repo.folder == folder) {
                    if let Some(pending) = check.pulls {
                        self.pulls_pending.insert(repo.path.clone(), pending);
                    }
                    repo.warning = check.warning;
                    repo.fetched = check.fetched;
                    match check.info {
                        Ok(info) => {
                            repo.apply(info);
                        }
                        Err(err) => {
                            repo.ready = true;
                            repo.error = Some(err);
                        }
                    }
                }
                self.status_pending = self.status_pending.saturating_sub(1);
                if self.status_pending == 0 {
                    if self.startup_fetch_due() {
                        self.fetch_in_place();
                        return;
                    }
                    let cancelled = process::was_cancelled();
                    if cancelled {
                        process::clear_cancel();
                    }
                    self.round_ended(cancelled);
                }
            }
            Msg::Github {
                generation,
                catalog,
            } => {
                if generation != self.remote_generation {
                    return;
                }
                let failed = catalog.repos.is_empty() && !catalog.errors.is_empty();
                self.catalog_warning = if catalog.errors.is_empty() {
                    None
                } else {
                    Some(catalog.errors.join(" · "))
                };
                if failed {
                    let err = self
                        .catalog_warning
                        .clone()
                        .unwrap_or_else(|| "GitHub request failed".to_string());
                    self.remotes.clear();
                    self.remotes_state = RemoteState::Failed(err.clone());
                    if !self.busy {
                        self.notice(err, true);
                    }
                } else {
                    self.remotes = catalog.repos;
                    self.remotes_state = RemoteState::Ready;
                    if let Some(warning) = self.catalog_warning.clone() {
                        if !self.busy && !self.fetching {
                            self.notice(warning, true);
                        }
                    } else if self.status_error && !self.busy && !self.fetching {
                        self.notice(self.ready_message(), false);
                    }
                }
            }
            Msg::Account { key, result } => {
                if self.lookup_running.as_deref() == Some(key.as_str()) {
                    self.lookup_running = None;
                }
                self.lookups.insert(key, result);
                if self.mode == Mode::Add {
                    self.settle_add_selection();
                }
            }
            Msg::Login(login) => {
                if let (Some(form), Some(login)) = (self.form.as_mut(), login) {
                    form.suggest_account(&login);
                }
            }
            Msg::SignedIn(answer) => self.signed_in = answer,
            Msg::Job(event) => {
                if let Some(job) = self.job.as_mut() {
                    // What an ended job hears is not heard here either.
                    if job.running()
                        && let Some(watch) = self.fork_watch.as_mut()
                    {
                        watch.on(&event);
                    }
                    job.on(event);
                }
            }
            Msg::Watched { updated, failed } => self.on_watched(updated, failed),
            Msg::PullsSaved(path) => {
                self.pulls_pending.remove(&path);
            }
            Msg::Moved { from, to } => self.on_moved(&from, to),
            Msg::Pulls { generation, counts } => {
                if generation == self.pulls_generation {
                    self.pulls = counts.into_iter().collect();
                }
            }
            Msg::Forks { generation, result } => {
                if generation != self.forks_generation {
                    return;
                }
                if let Some(view) = self.forks.as_mut() {
                    match result {
                        Ok(list) => view.take(list),
                        Err(err) => {
                            // Nothing that was read before is acted on.
                            view.loading = false;
                            view.forks.clear();
                            view.error = Some(err);
                        }
                    }
                }
            }
            Msg::Cloned(path) => {
                if paths::push_path(&mut self.checkouts, path) {
                    self.save_config();
                }
            }
            Msg::RanToTheEnd => self.job_whole = true,
            Msg::JobFinished(result) => {
                self.busy = false;
                let cancelled = ended_cancelled(&result, process::was_cancelled(), self.job_whole);
                if let Some(job) = self.job.as_mut().filter(|job| job.running()) {
                    job.finish(result.clone(), cancelled);
                    if self.mode == Mode::Progress && result.is_ok() {
                        self.job_close_at = Some(Instant::now() + JOB_LINGER);
                    }
                }
                let push = std::mem::take(&mut self.push_running);
                let (words, error) = finished_words(result, cancelled, push);
                self.notice(words, error);
                process::clear_cancel();
                self.generation += 1;
                self.fetching = false;
                self.settle_removed();
                self.load_rows();
                self.prune_marks();
                self.spawn_status(self.generation, false);
                // A run may have fetched the forks that are on screen; what
                // it said stays news to them.
                self.read_forks();
            }
        }
    }
}

/// How a move of `named` into `dir` ended: `moved` and `stayed` count
/// the checkouts moved and those that were there already. With checkouts
/// that `failed`, or with something `left` on the disk that should not be
/// there (an old folder that could not be deleted, a partial copy that
/// could not be removed), it is an error, which the progress dialog keeps
/// open and the status line shows whole.
fn moved_words(
    named: &str,
    dir: &Path,
    (moved, stayed): (usize, usize),
    failed: &[String],
    left: &[String],
) -> Result<String, String> {
    let mut words = if failed.is_empty() {
        match (moved, stayed) {
            (0, _) => format!("{named} is in {} already.", dir.display()),
            (_, 0) => format!("Moved {named} to {}.", dir.display()),
            _ => format!(
                "Moved {moved} to {}. {stayed} already there.",
                dir.display()
            ),
        }
    } else {
        format!(
            "Moved {moved}, {} failed: {}",
            failed.len(),
            failed.join(", ")
        )
    };
    for sentence in left {
        if !words.ends_with('.') {
            words.push('.');
        }
        words.push(' ');
        words.push_str(sentence);
    }
    if failed.is_empty() && left.is_empty() {
        Ok(words)
    } else {
        Err(words)
    }
}

/// How a move ends once every checkout had its turn: cancelled, with what
/// was `left`, when a cancel stopped work that was still to do
/// (`cut_short`); else as `moved_words` says, however late a cancel came.
fn move_ended(
    cut_short: bool,
    named: &str,
    dir: &Path,
    counts: (usize, usize),
    failed: &[String],
    left: &[String],
) -> Result<String, String> {
    if cut_short {
        Err(cancelled_leaving(left))
    } else {
        moved_words(named, dir, counts, failed, left)
    }
}

/// Each of `repos` (name and checkout) with where a move into `dir` puts
/// it and whether that move will be refused, as `Repos::move_lines` tells
/// it and `move_checkouts` runs it. `held`: nothing on the disk is looked
/// at, only what the text tells.
fn move_lines_of(repos: &[(String, PathBuf)], dir: Option<&Path>, held: bool) -> Vec<MoveLine> {
    let mut lines: Vec<MoveLine> = Vec::with_capacity(repos.len());
    for (name, from) in repos {
        let to = dir.and_then(|dir| move_target(dir, from));
        let there = to.as_deref().is_some_and(|to| paths::same_path(from, to));
        let taken = !there
            && to.as_deref().is_some_and(|to| {
                // The moves run in this order: an earlier one that
                // moves takes the place first.
                let earlier = lines.iter().any(|line| {
                    !line.there
                        && !line.taken
                        && line
                            .to
                            .as_deref()
                            .is_some_and(|other| paths::same_path(other, to))
                });
                (!held && to.exists()) || earlier || paths::is_within(to, from)
            });
        lines.push(MoveLine {
            name: name.clone(),
            from: from.clone(),
            to,
            there,
            taken,
        });
    }
    lines
}

/// Where each of a move's `lines` goes, for those that move; None for one
/// that stays (there already, refused, or with nowhere to go). The places
/// a forks folder may not take, the same for the question and the run.
fn move_targets(lines: &[MoveLine]) -> Vec<Option<PathBuf>> {
    lines
        .iter()
        .map(|line| line.to.clone().filter(|_| !line.there && !line.taken))
        .collect()
}

/// What the folder beside the checkout `from` is for its forks
/// (`gitops::forks_collection`); not one when it is itself a checkout on
/// the list (`listed`): that one moves only as itself.
fn forks_collection_of(from: &Path, listed: &[PathBuf]) -> gitops::ForksFolder {
    match gitops::forks_collection(from) {
        gitops::ForksFolder::Collection(dest) | gitops::ForksFolder::CannotTell(dest, _)
            if listed.iter().any(|path| paths::same_path(path, &dest)) =>
        {
            gitops::ForksFolder::NotOne
        }
        kind => kind,
    }
}

/// Why the forks folder `kind` of the checkout that row `index` of a move
/// takes to `to` cannot follow it, as a clause: its configuration cannot
/// be read, something is at its place already, or another row of the same
/// move goes there (`targets`, from `move_targets`). None when it can, and
/// when there is no forks collection to take along.
fn forks_blocked_why(
    kind: &gitops::ForksFolder,
    to: &Path,
    index: usize,
    targets: &[Option<PathBuf>],
) -> Option<String> {
    match kind {
        gitops::ForksFolder::NotOne => None,
        gitops::ForksFolder::CannotTell(_, why) => Some(gitops::cannot_read(why)),
        gitops::ForksFolder::Collection(_) => {
            let target = gitops::forks_folder(to)?;
            crate::sys::note_read();
            if std::fs::symlink_metadata(&target).is_ok() {
                return Some(format!("something is at {} already", target.display()));
            }
            let taken = targets.iter().enumerate().any(|(other, place)| {
                other != index
                    && place
                        .as_deref()
                        .is_some_and(|place| paths::same_path(place, &target))
            });
            taken.then(|| {
                format!(
                    "another repository of this move goes to {}",
                    target.display()
                )
            })
        }
    }
}

/// The line a move says before the checkout of `name` moves, when its
/// forks folder will not be able to follow it, for the reason `why`.
fn forks_cannot_follow(name: &str, why: &str) -> String {
    format!("The forks folder of {name} cannot follow: {why}.")
}

/// What a move says of the forks folder of `name`, whose checkout moved
/// from `from` to `to`, once `gitops::move_forks_folder` gave `moved`: the
/// job's lines, each with whether it joins what the run left behind (and
/// so ends it as an error). Nothing without a forks folder.
fn forks_moved_words(
    name: &str,
    from: &Path,
    to: &Path,
    moved: Result<Option<gitops::ForksFolderMoved>, String>,
) -> Vec<(String, bool)> {
    let folder = |path: &Path| gitops::forks_folder(path).unwrap_or_default();
    let (old, new) = (folder(from), folder(to));
    match moved {
        Ok(None) => Vec::new(),
        Ok(Some(moved)) => {
            let mut words = vec![(
                format!("Its forks folder went along to {}.", new.display()),
                false,
            )];
            words.extend(moved.left.map(|left| (left, true)));
            words.extend(moved.unrepaired.map(|why| {
                (
                    format!(
                        "The forks folder of {name} moved to {}, but its fork folders could not be \
                         repaired: {why}. Fetch the forks again to repair them.",
                        new.display()
                    ),
                    true,
                )
            }));
            words
        }
        Err(why) => vec![(
            format!(
                "The forks folder of {name} stayed at {}: {}.",
                old.display(),
                why.trim_end_matches('.')
            ),
            true,
        )],
    }
}

/// "Update all" leaves `repo` out: it was read and fetched, says nothing
/// is wrong, and nothing is coming in.
fn skips_update(repo: &LocalRepo) -> bool {
    let gone = repo.ready && repo.error.is_none() && repo.upstream_gone;
    !gone
        && repo.ready
        && repo.fetched
        && repo.error.is_none()
        && repo.warning.is_none()
        && repo.behind == Some(0)
        && !repo.has_incoming()
}

/// What the status line says when a run named `label` (`Queued::label`)
/// is queued and `waiting` runs wait now, it among them: "Queued: {label}.
/// It starts when the current task is done." for one, "Queued: {label}.
/// {waiting} tasks are waiting." for more.
pub fn queued_words(label: &str, waiting: usize) -> String {
    match waiting {
        1 => format!("Queued: {label}. It starts when the current task is done."),
        count => format!("Queued: {label}. {count} tasks are waiting."),
    }
}

/// What the status line says when a run ends cancelled.
pub const CANCELLED: &str = "Cancelled.";

/// What a waiting task says in the list of what runs and waits
/// (`Repos::running`).
pub const WAITS: &str = "Waits for the task above";

/// What the list of what runs and waits says when it is empty.
pub const NOTHING_RUNS: &str = "Nothing is running.";

/// What `Repos::show_job` says when there is no run to show: nothing has
/// run since the program started (runs are kept in memory only).
pub const NOTHING_UPDATED: &str = "Nothing has been updated or cloned yet.";

/// `text` with how many tasks wait after its run, as the progress dialog
/// heads it: "Updating 2 repositories · 3 queued"; `text` alone when none
/// waits.
pub fn with_queued(text: &str, queued: usize) -> String {
    match queued {
        0 => text.to_owned(),
        _ => format!("{text} · {queued} queued"),
    }
}

/// One row of what runs and waits (`Repos::running`).
#[derive(Clone, Debug, PartialEq)]
pub struct Running {
    /// The run's title, "Updating customer-portal-i18n", or what a
    /// waiting task will do, "Update api".
    pub title: String,
    /// Whether it runs now, and how far, or waits.
    pub state: RunState,
}

/// Whether a row of `Repos::running` runs now or waits.
#[derive(Clone, Debug, PartialEq)]
pub enum RunState {
    /// The run that runs now: how far it is, from 0 to 1 (0 while a run
    /// of one says no percentage), what it does (a run of several: its
    /// whole summary, "2 of 3  docs"; a run of one: `Summary::words`), its
    /// count (a run of one: its steps, "133 of 266"; empty for a run of
    /// several, whose words count), and whether a cancel was asked.
    Now {
        fraction: f32,
        words: String,
        count: String,
        cancelling: bool,
    },
    /// Work the core does without a job, and so without a progress
    /// dialog: the fetch at start, a refresh, a deletion from disk, the
    /// automatic pull. Its title is what the status line said when it
    /// began; nothing counts how far it is.
    Working,
    /// A task that starts after the ones above it.
    Waiting,
}

/// The row of `job`, which runs, in `Repos::running`. A run of several
/// tasks says the job's summary as the progress dialog's line says it,
/// which of how many runs and its name ("2 of 3  docs"), and has no count
/// of its own (empty): one "of 3" is enough. A run of one task that runs
/// says that task's own steps when it counts them, "133 of 266" (else "0
/// of 1"), and what it does with its percentage when one is known,
/// "Receiving objects, 50%" (while cancelling, only "■ Cancelling…").
fn run_now(job: &Job) -> RunState {
    if job.items.len() > 1 {
        return RunState::Now {
            fraction: job.fraction().unwrap_or(0.0) as f32,
            words: job.summary().to_string(),
            count: String::new(),
            cancelling: job.cancelling,
        };
    }
    let summary = job.summary().words;
    let only = match job.items.as_slice() {
        [item] if item.state == ItemState::Running => Some(item),
        _ => None,
    };
    let steps = only
        .and_then(|item| item.steps)
        .filter(|(_, total)| *total > 0);
    let count = match steps {
        Some((done, total)) => format!("{done} of {total}"),
        None => format!("{} of {}", job.settled(), job.items.len()),
    };
    let words = match only.and_then(Item::percent) {
        Some(percent) if !job.cancelling => format!("{summary}, {percent}%"),
        _ => summary,
    };
    RunState::Now {
        fraction: job.fraction().unwrap_or(0.0) as f32,
        words,
        count,
        cancelling: job.cancelling,
    }
}

/// Everything Home says of the clones (`Repos::home_words`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HomeWords {
    /// The headline (`Repos::home_headline`).
    pub headline: String,
    /// The Repositories card's state (`Repos::home_state`).
    pub state: String,
    /// Whether anything is behind: the state is then said in the warning
    /// colour.
    pub behind: bool,
    /// When the clones were last fetched (`Repos::fetched_words`).
    pub fetched: String,
}

/// How long after a fetch `ago` its words (`Repos::fetched_words`) next
/// change: at the next whole minute during the first hour, then at the
/// next whole hour.
pub fn fetched_words_change(ago: Duration) -> Duration {
    let secs = ago.as_secs();
    let step = if secs < 3_600 { 60 } else { 3_600 };
    Duration::from_secs(step - secs % step)
}

/// `text` with its first letter in upper case: "update api" becomes
/// "Update api".
fn first_upper(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// What the status line says while `count` repositories are fetched: the
/// fetch at start and a refresh. Also the title of that work's row in
/// `Repos::running`.
fn checking_words(count: usize) -> String {
    format!("Checking {count} repositories…")
}

/// A number of clones: "1 clone", "12 clones".
fn clones_words(count: usize) -> String {
    match count {
        1 => "1 clone".to_string(),
        _ => format!("{count} clones"),
    }
}

/// The progress dialog's run for an update of `names` (in this order):
/// one repository asked for itself (`skipped` None) is titled by its
/// name, "Updating api"; any other is titled by the count, "Updating 3
/// repositories", and an "Update all" (`skipped` Some) says how many it
/// left out as up to date. The live update builds its run with it.
pub fn update_job(names: Vec<String>, skipped: Option<usize>) -> Job {
    let title = match (names.as_slice(), skipped) {
        ([only], None) => format!("Updating {only}"),
        (many, _) => format!("Updating {}", count_label(many.len())),
    };
    gitprogress::job(title, names, skipped.unwrap_or(0))
}

/// The result line of an update of one repository, `folder`, asked for
/// itself (the run `update_job` titles by its name) that ended well:
/// "{folder} is already up to date." when it brought nothing
/// (`up_to_date`), else "Updated {folder}.". One that failed ends with
/// git's error as its result.
pub fn update_one_result(folder: &str, up_to_date: bool) -> String {
    if up_to_date {
        format!("{folder} is already up to date.")
    } else {
        format!("Updated {folder}.")
    }
}

/// The result of an update of several repositories, or of an "Update
/// all" (the runs `update_job` titles by their count), over `total` rows:
/// `updated` brought something, `current` were already up to date (the
/// ones "Update all" left out among them), and `failed` (by name, in
/// order) did not get through. Ok with "All {total} repositories are up
/// to date.", "Updated {updated}." or "Updated {updated}. {current}
/// already up to date."; Err with "Updated {updated}, {n} failed:
/// {names}" when any failed.
pub fn update_batch_result(
    updated: usize,
    current: usize,
    failed: &[String],
    total: usize,
) -> Result<String, String> {
    if failed.is_empty() {
        if updated == 0 {
            Ok(format!("All {total} repositories are up to date."))
        } else if current == 0 {
            Ok(format!("Updated {updated}."))
        } else {
            Ok(format!("Updated {updated}. {current} already up to date."))
        }
    } else {
        Err(format!(
            "Updated {updated}, {} failed: {}",
            failed.len(),
            failed.join(", ")
        ))
    }
}

/// The progress dialog's title of a run over the forks of `names` (row
/// names, in order): "Cloning the forks of api" when it clones them
/// (`cloning`: not every one has its forks cloned yet), else "Updating
/// the forks of api"; several are named by their count, "Updating the
/// forks of 2 repositories".
pub fn forks_title(names: &[String], cloning: bool) -> String {
    let verb = if cloning { "Cloning" } else { "Updating" };
    format!("{verb} the forks of {}", forks_named(names))
}

/// How a run over the forks of `names` names them: the one row, or the
/// count.
fn forks_named(names: &[String]) -> String {
    match names {
        [only] => only.clone(),
        many => count_label(many.len()),
    }
}

/// What a fetch or clone of forks counted over all its repositories, for
/// its result line (`forks_result`, `forks_failed_result`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ForksTally {
    /// Forks fetched now.
    pub fetched: u32,
    /// Forks left as they were: unchanged ones and ones gone from GitHub.
    pub kept: u32,
    /// Forks GitHub lists but no longer has.
    pub gone: u32,
    /// Forks that could not be fetched.
    pub missed: usize,
}

impl ForksTally {
    /// Counts what collecting the forks of one more repository did.
    pub fn add(&mut self, saved: &gitops::ForksSaved) {
        self.fetched += saved.fetched;
        self.kept += saved.unchanged + saved.gone;
        self.gone += saved.gone;
        self.missed += saved.failed.len();
    }
}

/// The result line of a fetch or clone of the forks of `names` (row
/// names, in order) that ended well, every repository done: `tally` over
/// all of them, and `last`, the folder and what collecting there did, of
/// the last repository that had forks (None when none had any). One
/// repository: "Forks of api: 38 in {folder}, 12 fetched now, 3 with
/// changes and a folder. 90 branches, 7 pull requests."; several: "Forks
/// of 2 repositories: 41 in the -fork folders beside the repositories,
/// 12 fetched now."; each with what could not be fetched or is gone said
/// after it. "api has no forks." when none had any.
pub fn forks_result(
    names: &[String],
    tally: ForksTally,
    last: Option<(&Path, &gitops::ForksSaved)>,
) -> String {
    let named = forks_named(names);
    let ForksTally {
        fetched,
        kept,
        gone,
        missed,
    } = tally;
    let mut missed = match missed {
        0 => String::new(),
        count => format!(" {count} could not be fetched."),
    };
    if gone > 0 {
        missed.push_str(&format!(
            " {gone} are no longer on GitHub and were left as they are."
        ));
    }
    match (last, names.len()) {
        (None, _) => format!("{named} has no forks."),
        (Some((dest, saved)), 1) => format!(
            "Forks of {named}: {} in {}, {} fetched now, {} with changes and a folder. {} branches, {} pull requests.{missed}",
            saved.fetched + saved.unchanged + saved.gone,
            dest.display(),
            saved.fetched,
            saved.folders,
            saved.branches,
            saved.pulls
        ),
        _ => format!(
            "Forks of {named}: {} in the -fork folders beside the repositories, {fetched} fetched now.{missed}",
            fetched + kept
        ),
    }
}

/// The error a fetch or clone of forks ends with when the repositories
/// `failed` (by name, in order) did not get through: "Forks: {fetched}
/// fetched, {kept} unchanged, {n} failed: {names}".
pub fn forks_failed_result(tally: ForksTally, failed: &[String]) -> String {
    format!(
        "Forks: {} fetched, {} unchanged, {} failed: {}",
        tally.fetched,
        tally.kept,
        failed.len(),
        failed.join(", ")
    )
}

/// The error a held run ends with (`Repos::end_held_job`) is the core's
/// word for a cancelled run: "cancelled" as a worker gives it, what it
/// gives with something left on the disk, or `CANCELLED` as said.
fn is_cancelled_text(err: &str) -> bool {
    err == "cancelled" || err == CANCELLED || err.starts_with(CANCELLED_LEAVING)
}

/// Whether a run that ended with `result` ended as cancelled: it failed
/// while a cancel was up (`cancel_up`), unless it said it did all it had to
/// do (`whole`, `Msg::RanToTheEnd`) and the cancel came after its last work.
fn ended_cancelled(result: &Result<String, String>, cancel_up: bool, whole: bool) -> bool {
    result.is_err() && cancel_up && !whole
}

/// The error of a run that was cancelled with something `left` on the
/// disk: the status line says "Cancelled." and then what was left.
fn cancelled_leaving(left: &[String]) -> String {
    if left.is_empty() {
        "cancelled".to_string()
    } else {
        format!("{CANCELLED_LEAVING}{}", left.join(" "))
    }
}

/// How the error of a cancelled run starts that has more to say.
const CANCELLED_LEAVING: &str = "cancelled. ";

/// What the status line says when a run ends with `result`: "Cancelled."
/// when it was `cancelled`, and for a `push` to another service also what
/// stays there; else its message, or its error (true).
fn finished_words(result: Result<String, String>, cancelled: bool, push: bool) -> (String, bool) {
    match result {
        Err(_) if cancelled && push => (PUSH_CANCELLED.to_string(), false),
        Err(err) if cancelled => match err.strip_prefix(CANCELLED_LEAVING) {
            Some(left) => (format!("Cancelled. {left}"), true),
            None => (CANCELLED.to_string(), false),
        },
        Ok(message) => (message, false),
        Err(err) => (err, true),
    }
}

fn send(tx: &Sender<Msg>, event: JobEvent) {
    let _ = tx.send(Msg::Job(event));
}

fn send_line(tx: &Sender<Msg>, line: &str, progress: bool) {
    send(tx, JobEvent::Line(line.to_string(), progress));
}

/// Lists the forks of one checkout on GitHub and collects them in the
/// folder beside it, which is handed back with what it holds. None when
/// the repository has no forks: no folder is made then.
fn forks_of(
    tx: &Sender<Msg>,
    path: &Path,
    original: &(String, String),
    origin: &str,
    token: &Option<String>,
    local: Option<&[(String, String)]>,
) -> Result<Option<(PathBuf, gitops::ForksSaved)>, String> {
    let (owner, name) = original;
    if owner.is_empty() || name.is_empty() {
        return Err("is not a repository on GitHub".into());
    }
    let dest = gitops::forks_folder(path).ok_or("has no folder name")?;
    let forks: Vec<gitops::ForkSource> = match local {
        // A test's own forks, folders on this disk: GitHub is not asked.
        Some(local) => local
            .iter()
            .filter(|(account, _)| account != owner)
            .map(|(account, _)| gitops::ForkSource {
                owner: account.clone(),
                name: name.clone(),
                stamp: String::new(),
            })
            .collect(),
        None => {
            send_line(
                tx,
                &format!("Asking GitHub for the forks of {owner}/{name}."),
                false,
            );
            let listed = github::fetch_forks(owner, name, token.as_deref(), |line, progress| {
                send_line(tx, line, progress)
            })?;
            if let Some(warning) = &listed.warning {
                send_line(tx, &format!("The list is not complete: {warning}."), false);
            }
            listed
                .forks
                .into_iter()
                .map(|fork| gitops::ForkSource {
                    owner: fork.owner,
                    name: fork.name,
                    stamp: fork.stamp,
                })
                .collect()
        }
    };
    if forks.is_empty() {
        send_line(tx, "It has no forks.", false);
        return Ok(None);
    }
    send_line(tx, &forklines::total(forks.len(), &dest), false);
    let url_of = |owner: &str, name: &str| {
        local
            .and_then(|local| local.iter().find(|(account, _)| account == owner))
            .map_or_else(
                || gitops::fork_url(origin, owner, name),
                |(_, url)| url.clone(),
            )
    };
    let saved = gitops::save_forks(
        path,
        &dest,
        original,
        &forks,
        &url_of,
        token.as_deref(),
        |line, progress| send_line(tx, line, progress),
    )?;
    Ok(Some((dest, saved)))
}

/// Updates one checkout on every branch. True means nothing moved.
/// `expected` is what the last check saw, shown until the fetch has
/// counted the branches again.
fn pull_one(
    tx: &Sender<Msg>,
    path: &Path,
    how: gitops::Fetch,
    expected: u32,
) -> Result<bool, String> {
    if expected > 0 {
        send(tx, JobEvent::Steps(0, expected));
    }
    let updated = gitops::update(
        path,
        how,
        |line, progress| send_line(tx, line, progress),
        |done, total| send(tx, JobEvent::Steps(done, total)),
    )?;
    Ok(!updated.changed())
}

/// Whether `repo` matches the list's filter, `filter` being the filter
/// trimmed and in lower case.
fn list_matches(repo: &LocalRepo, filter: &str) -> bool {
    if filter.is_empty() {
        return true;
    }
    lower_contains(&repo.folder, filter)
        || lower_contains(&repo.repo, filter)
        || lower_contains(&repo.owner, filter)
        || lower_contains(&repo.branch, filter)
        || lower_contains(&repo.path.to_string_lossy(), filter)
}

/// Whether `text` in lower case contains `lower` (itself in lower case):
/// `text.to_lowercase().contains(lower)`, without making the lower-case
/// copy when both are ASCII, where lower case is ASCII's.
fn lower_contains(text: &str, lower: &str) -> bool {
    if !(text.is_ascii() && lower.is_ascii()) {
        return text.to_lowercase().contains(lower);
    }
    let (text, lower) = (text.as_bytes(), lower.as_bytes());
    lower.is_empty()
        || text.windows(lower.len()).any(|part| {
            part.iter()
                .zip(lower)
                .all(|(a, b)| a.to_ascii_lowercase() == *b)
        })
}

/// Tidies a typed group name. Empty means "no group".
fn clean_group_name(input: &str) -> Result<String, String> {
    let name = input.split_whitespace().collect::<Vec<_>>().join(" ");
    if name.chars().any(char::is_control) {
        return Err("A group name cannot hold control characters.".to_string());
    }
    if name.chars().count() > GROUP_NAME_LIMIT {
        return Err(format!(
            "A group name can be {GROUP_NAME_LIMIT} characters at most."
        ));
    }
    if name.starts_with(GROUP_KEY) {
        return Err(format!("A group name cannot start with {GROUP_KEY}"));
    }
    Ok(name)
}

/// Deletes a checkout. One whose folder is gone already counts as removed.
fn remove_or_gone(path: &Path) -> Result<(), String> {
    if path.exists() {
        #[cfg(feature = "testing")]
        crate::sys::note(crate::sys::Reach::Disk);
        gitops::remove_checkout(path)
    } else {
        Ok(())
    }
}

fn remote_matches(repo: &RemoteRepo, filter: &str) -> bool {
    let filter = filter.trim();
    if filter.is_empty() {
        return true;
    }
    let filter = filter.to_lowercase();
    repo.name.to_lowercase().contains(&filter)
        || repo.owner.to_lowercase().contains(&filter)
        || repo.id().to_lowercase().contains(&filter)
        || repo.description.to_lowercase().contains(&filter)
        || repo.language.to_lowercase().contains(&filter)
}

fn account_matches(repo: &RemoteRepo, query: &AccountQuery) -> bool {
    repo.owner.eq_ignore_ascii_case(&query.owner)
        && repo
            .name
            .to_lowercase()
            .contains(&query.rest.to_lowercase())
}

/// The name the pull request counts of a repository are kept under.
fn pulls_key(owner: &str, repo: &str) -> String {
    format!("{owner}/{repo}").to_lowercase()
}

/// The line that says what a push to another service took over.
fn service_summary(name: &str, host: &str, done: &gitops::Migrated) -> String {
    let count = |count: u32, one: &str, many: &str| match count {
        1 => format!("1 {one}"),
        count => format!("{count} {many}"),
    };
    let pulls = match done.pulls {
        0 => "no pull requests".to_string(),
        pulls => format!(
            "{} as branches {}/<number>",
            count(pulls, "pull request", "pull requests"),
            done.pull_prefix
        ),
    };
    let mut text = format!(
        "Pushed {name} to {host}: {}, {} and {pulls}. The address is kept as the remote {}.",
        count(done.branches, "branch", "branches"),
        count(done.tags, "tag", "tags"),
        done.remote
    );
    if let Some(why) = &done.stale {
        text.push_str(&format!(
            " Origin could not be fetched first ({why}), so this is what was saved here."
        ));
    }
    text
}

fn count_label(count: usize) -> String {
    if count == 1 {
        "1 repository".to_string()
    } else {
        format!("{count} repositories")
    }
}

#[cfg(any(test, feature = "testing"))]
#[doc(hidden)]
pub mod testing {
    use super::*;

    /// Makes `dir` read as the collection of the forks of `original`
    /// (`owner/name`), as `gitops::save_forks` marks one: a `.git` folder
    /// whose configuration names the original. Nothing else of a
    /// repository is made; Git is not run.
    pub fn mark_forks_collection(dir: &Path, original: &str) {
        std::fs::create_dir_all(dir.join(".git")).unwrap();
        std::fs::write(
            dir.join(".git").join("config"),
            format!("[devassist]\n\tforksof = {original}\n"),
        )
        .unwrap();
    }

    pub fn test_settings() -> Settings {
        Settings {
            checkouts: Vec::new(),
            placement: Vec::new(),
            collapsed: Vec::new(),
            update_check: false,
            watched: Vec::new(),
            watch_interval: 5,
            pull_requests: false,
            update_check_now: false,
            shell: Default::default(),
            look: Default::default(),
            clone_dir: std::env::temp_dir().join("devassist-clones"),
            owners_explicit: true,
            unsaved: false,
            title: "Test".into(),
            custom_title: None,
            owners: vec!["storytold".into()],
            pinned: Vec::new(),
            protocol: gitops::Protocol::Https,
            doctor: false,
            config_path: std::env::temp_dir().join(format!(
                "devassist-test-{}-{:?}.toml",
                std::process::id(),
                std::thread::current().id()
            )),
            first_run: false,
        }
    }

    pub fn installed(owner: &str, repo: &str) -> LocalRepo {
        LocalRepo {
            folder: repo.into(),
            owner: owner.into(),
            repo: repo.into(),
            origin: format!("https://github.com/{owner}/{repo}.git"),
            path: PathBuf::from(repo),
            branch: "main".into(),
            dirty: false,
            ahead: Some(0),
            behind: Some(0),
            upstream_gone: false,
            total_ahead: 0,
            total_behind: 0,
            all_branches_current: true,
            behind_branches: 0,
            remote_new: 0,
            remote_branches: Vec::new(),
            pull_requests: 0,
            ready: true,
            fetched: false,
            error: None,
            warning: None,
            group: String::new(),
        }
    }

    pub fn remote(owner: &str, name: &str) -> RemoteRepo {
        RemoteRepo {
            owner: owner.into(),
            name: name.into(),
            description: String::new(),
            clone_url: format!("https://github.com/{owner}/{name}.git"),
            language: "Rust".into(),
            archived: false,
            private: false,
            pushed: String::new(),
            direct: false,
        }
    }

    /// Keeps `repos` from asking GitHub (or `gh` for a token) for its
    /// catalog and its pull request counts from now on, as a reload after
    /// an import would; local work (reading, importing, saving) runs as
    /// always. For tests whose checkouts' origins name GitHub.
    pub fn hold_github(repos: &mut Repos) {
        repos.github_held = true;
    }

    /// Holds all work in `repos` and gives it a fetch of forks for `repo`
    /// that runs, without a worker, and has said `lines`: for the window's
    /// tests of the fetch dialog (`Repos::hold_fork_job`).
    pub fn fork_job(repos: &mut Repos, repo: &str, lines: &[(&str, bool)]) {
        repos.hold_work();
        repos.hold_fork_job(repo, lines);
    }

    /// Makes `repos` busy with work that has no job, begun with the words
    /// `label` (as a deletion from disk is), without a worker: nothing
    /// runs, and only a test ends it. For the window's tests of the row
    /// that work has in `Repos::running`.
    pub fn works_without_a_job(repos: &mut Repos, label: &str) {
        repos.busy = true;
        label.clone_into(&mut repos.work_label);
    }

    /// Gives `repos` `job` as a run that starts now in its progress dialog,
    /// with a stamp of its own and no fetch of forks, as a run the queue
    /// starts would be; nothing runs it.
    pub fn start_run(repos: &mut Repos, job: Job) {
        repos.job = Some(job);
        repos.job_stamp += 1;
        repos.fork_watch = None;
        repos.job_close_at = None;
        repos.dialog_hidden = false;
        if matches!(repos.mode, Mode::List | Mode::Filter | Mode::Progress) {
            repos.mode = Mode::Progress;
        }
    }

    /// `fork_job` for the forks of several repositories, one task each:
    /// the first runs and has said `lines`.
    pub fn fork_job_of(repos: &mut Repos, names: &[&str], lines: &[(&str, bool)]) {
        repos.hold_work();
        repos.hold_forks_job(names, false, lines);
    }

    /// Moves the held fetch of forks (`fork_job_of`) on: the task that
    /// runs ends well and the next starts, when there is one; then the
    /// running task says `lines`.
    pub fn fork_job_next(repos: &mut Repos, lines: &[(&str, bool)]) {
        let Some(job) = repos.job.as_ref() else {
            return;
        };
        let now = job.shown();
        if now + 1 < job.items.len() {
            repos.on_msg(Msg::Job(JobEvent::Done(now, "fetched".into())));
            repos.on_msg(Msg::Job(JobEvent::Start(now + 1)));
        }
        for (line, progress) in lines {
            repos.on_msg(Msg::Job(JobEvent::Line((*line).to_string(), *progress)));
        }
    }

    /// Ends the held fetch of forks (`fork_job_of`): the task that runs
    /// ends well, then the run, as a worker's last messages would end it.
    pub fn fork_job_end(repos: &mut Repos) {
        let Some(now) = repos.job.as_ref().map(Job::shown) else {
            return;
        };
        repos.on_msg(Msg::Job(JobEvent::Done(now, "fetched".into())));
        if let Some(job) = repos.job.as_mut() {
            job.finish(Ok("Updated the forks.".into()), false);
        }
    }

    /// Opens the fork overview of `repo` (by row name) on `list`, as a
    /// read of its collection would have found it, without reading
    /// anything: for the window's tests of what a core that is not held
    /// answers (a fork without a folder that is asked to open it). Work
    /// is not held by it: what the overview is asked after runs for real.
    pub fn open_forks_of(repos: &mut Repos, repo: &str, list: gitops::ForkList) {
        let path = repos
            .installed
            .iter()
            .find(|installed| installed.folder == repo)
            .map(|installed| installed.path.clone())
            .unwrap_or_default();
        let mut view = ForksView {
            repo: repo.to_string(),
            path,
            original: String::new(),
            dest: PathBuf::new(),
            forks: Vec::new(),
            loading: false,
            error: None,
            selected: None,
            scroll: 0,
            sort: ForkSort::Changed,
            filter: String::new(),
            filtering: false,
            changed_only: false,
            base: None,
            fetched: None,
            seen: repos.status_stamp,
        };
        view.take(list);
        repos.forks = Some(view);
        repos.mode = Mode::List;
    }

    /// Makes a fetch of forks in `repos` take `remotes` (account, and the
    /// folder of its repository on this disk; the original's account among
    /// them) in place of GitHub's list of forks: for the
    /// tests that fetch forks for real from local repositories.
    pub fn local_forks(repos: &mut Repos, remotes: &[(&str, &Path)]) {
        repos.local_forks = Some(
            remotes
                .iter()
                .map(|(account, folder)| ((*account).to_string(), folder.display().to_string()))
                .collect(),
        );
    }

    /// Makes `ask` how `repos` asks who is signed in to GitHub, in place of
    /// `gh`, the environment and GitHub: for a test of the worker's ask.
    pub fn sign_in_source(repos: &mut Repos, ask: fn() -> github::SignedIn) {
        repos.sign_in = ask;
    }

    /// Makes `source` where `repos` gets a token for GitHub from, in place
    /// of `gh` and the environment: for a test that counts the asks.
    pub fn token_source(repos: &mut Repos, source: fn() -> Option<String>) {
        repos.token_source = source;
    }

    /// Four repositories at paths of their own, so groups can be saved.
    pub fn grouped_app() -> Repos {
        let mut app = Repos::empty(test_settings());
        for name in ["api", "docs", "notes", "web"] {
            let mut repo = installed("acme", name);
            repo.path = PathBuf::from("/srv/code").join(name);
            app.checkouts.push(repo.path.clone());
            app.installed.push(repo);
        }
        app.selected = Some("api".into());
        app
    }
}

#[cfg(test)]
mod tests {
    use super::testing::*;
    use super::*;

    #[test]
    fn a_reload_held_from_github_asks_github_nothing() {
        let mut app = grouped_app();
        app.remotes_state = RemoteState::Ready;
        hold_github(&mut app);
        let (remotes, pulls) = (app.remote_generation, app.pulls_generation);
        // What a reload after an import asks of GitHub: its catalog, and the pull request counts of the rows.
        app.reload_github_only();
        app.reload_pull_counts();
        assert_eq!(
            (app.remote_generation, app.pulls_generation),
            (remotes, pulls),
            "GitHub was asked"
        );
        assert!(app.remotes_state == RemoteState::Ready);
        assert!(!app.work_held(), "local work is not held");
    }

    #[test]
    fn the_line_after_a_push_to_a_service_counts_the_pull_requests() {
        let mut done = gitops::Migrated {
            remote: "gitlab".into(),
            branches: 3,
            tags: 1,
            pulls: 19,
            pull_prefix: "pull".into(),
            stale: None,
        };
        assert_eq!(
            service_summary("api", "gitlab.com", &done),
            "Pushed api to gitlab.com: 3 branches, 1 tag and 19 pull requests as branches pull/<number>. The address is kept as the remote gitlab."
        );
        done.pulls = 0;
        done.stale = Some("could not reach github.com".into());
        let text = service_summary("api", "gitlab.com", &done);
        assert!(text.contains("1 tag and no pull requests."), "{text}");
        assert!(
            text.ends_with("(could not reach github.com), so this is what was saved here."),
            "{text}"
        );
    }

    fn scratch(name: &str) -> PathBuf {
        let root =
            std::env::temp_dir().join(format!("devassist-app-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        root
    }

    #[test]
    fn the_plain_add_status_names_no_tab() {
        let mut app = Repos::empty(test_settings());
        app.remotes_state = RemoteState::Ready;
        app.remotes = vec![remote("storytold", "alpha"), remote("storytold", "beta")];
        app.mode = Mode::Add;
        // The terminal app's words are as they were.
        assert_eq!(
            app.add_status().text,
            "2 repositories · 0 cloned · type owner/ or paste a link to list any account"
        );
        assert_eq!(app.add_status_plain().text, app.add_status().text);
        app.add_filter = "someone".into();
        assert_eq!(
            app.add_status().text,
            "2 repositories · 0 cloned · tab lists github.com/someone"
        );
        assert_eq!(app.add_status_plain().text, "2 repositories · 0 cloned");
        app.owners.clear();
        assert_eq!(
            app.add_status().text,
            "No default account · tab lists github.com/someone"
        );
        assert_eq!(app.add_status_plain().text, "No default account");
        app.add_filter.clear();
        assert_eq!(
            app.add_status_plain().text,
            "No default account · type owner/ or paste a link to list any account"
        );
    }

    #[test]
    fn add_list_offers_a_repository_outside_the_catalog() {
        let mut app = Repos::empty(test_settings());
        app.add_filter = "other/tool".into();
        let list = app.add_list();
        assert_eq!(list.len(), 1);
        assert!(list[0].direct);
        assert_eq!(list[0].id(), "other/tool");
    }

    #[test]
    fn add_list_keeps_an_installed_repository_visible() {
        let mut app = Repos::empty(test_settings());
        app.installed.push(installed("other", "tool"));
        app.add_filter = "other/tool".into();
        let list = app.add_list();
        assert_eq!(list.len(), 1);
        assert!(app.is_installed(&list[0]));
    }

    #[test]
    fn add_list_shows_installed_catalog_repositories_but_prefers_a_new_one() {
        let mut app = Repos::empty(test_settings());
        app.mode = Mode::Add;
        app.installed.push(installed("storytold", "alpha"));
        app.remotes.push(remote("storytold", "alpha"));
        app.remotes.push(remote("storytold", "beta"));
        let list = app.add_list();
        assert_eq!(list.len(), 2);
        assert!(app.is_installed(&list[0]));
        assert!(!app.is_installed(&list[1]));
        app.ensure_selection();
        assert_eq!(app.add_selected.as_deref(), Some("storytold/beta"));
    }

    #[test]
    fn a_link_to_another_account_lists_its_repositories() {
        let mut app = Repos::empty(test_settings());
        app.mode = Mode::Add;
        app.remotes_state = RemoteState::Ready;
        app.remotes.push(remote("storytold", "alpha"));
        app.add_filter = "https://github.com/UCS-Care-Group".into();
        app.note_add_filter_changed();
        assert!(app.lookup_due.is_some());
        assert!(app.add_status().busy);
        assert!(app.add_list().is_empty());

        app.on_msg(Msg::Account {
            key: "ucs-care-group".into(),
            result: Ok(vec![
                remote("UCS-Care-Group", "portal"),
                remote("UCS-Care-Group", "api"),
            ]),
        });
        let ids: Vec<String> = app.add_list().iter().map(RemoteRepo::id).collect();
        assert_eq!(ids, vec!["UCS-Care-Group/api", "UCS-Care-Group/portal"]);
        assert_eq!(app.add_selected.as_deref(), Some("UCS-Care-Group/api"));
        assert!(app.add_status().text.contains("2 repositories"));

        app.add_filter = "ucs-care-group/por".into();
        app.note_add_filter_changed();
        assert!(app.lookup_due.is_none());
        let ids: Vec<String> = app.add_list().iter().map(RemoteRepo::id).collect();
        assert_eq!(ids, vec!["ucs-care-group/por", "UCS-Care-Group/portal"]);
        assert_eq!(app.add_selected.as_deref(), Some("UCS-Care-Group/portal"));
    }

    #[test]
    fn a_default_account_is_not_looked_up_again() {
        let mut app = Repos::empty(test_settings());
        app.mode = Mode::Add;
        app.remotes_state = RemoteState::Ready;
        app.remotes.push(remote("storytold", "alpha"));
        app.remotes.push(remote("storytold", "beta"));
        app.add_filter = "storytold/al".into();
        app.note_add_filter_changed();
        assert!(app.lookup_due.is_none());
        let list = app.add_list();
        assert_eq!(list.len(), 2);
        assert!(list[0].direct);
        assert_eq!(app.add_selected.as_deref(), Some("storytold/alpha"));
    }

    #[test]
    fn a_plain_word_becomes_an_account_search_on_tab() {
        let mut app = Repos::empty(test_settings());
        app.mode = Mode::Add;
        app.remotes_state = RemoteState::Ready;
        app.add_filter = "UCS-Care-Group".into();
        assert!(
            app.add_empty_message()
                .contains("github.com/UCS-Care-Group")
        );
        app.list_typed_account();
        assert_eq!(app.add_filter, "UCS-Care-Group/");
        assert_eq!(app.add_account().as_deref(), Some("UCS-Care-Group"));
        app.add_filter = "two words".into();
        assert!(app.add_word().is_none());
    }

    #[test]
    fn a_failed_lookup_shows_the_error() {
        let mut app = Repos::empty(test_settings());
        app.mode = Mode::Add;
        app.remotes_state = RemoteState::Ready;
        app.add_filter = "@nobody".into();
        app.on_msg(Msg::Account {
            key: "nobody".into(),
            result: Err("GitHub user or organization nobody was not found".into()),
        });
        let status = app.add_status();
        assert!(status.error);
        assert!(status.text.contains("not found"));
    }

    #[test]
    fn saving_settings_writes_the_file_and_applies_them() {
        let path = std::env::temp_dir().join(format!(
            "devassist-test-{}-{:?}.toml",
            std::process::id(),
            std::thread::current().id()
        ));
        let mut settings = test_settings();
        settings.config_path = path.clone();
        let mut app = Repos::empty(settings);
        app.open_settings(true);
        assert!(app.mode == Mode::Settings);
        let form = app.form.as_mut().unwrap();
        form.accounts.clear();
        form.title = "Desk".into();
        form.click("protocol:ssh");
        app.save_settings();
        let text = std::fs::read_to_string(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert!(app.mode == Mode::List);
        assert!(app.form.is_none());
        assert!(app.owners.is_empty());
        assert_eq!(app.title, "Desk");
        assert!(app.protocol == gitops::Protocol::Ssh);
        assert!(text.contains("owners = none"));
        assert!(text.contains("title = Desk"));
        assert!(text.contains("protocol = ssh"));
    }

    #[test]
    fn a_setting_left_alone_here_is_saved_as_the_file_has_it_now() {
        let mut app = Repos::empty(test_settings());
        let _ = std::fs::remove_file(&app.config_path);
        app.save_config();
        // Another DevAssist changes the interval and the look in the file.
        let other = std::fs::read_to_string(&app.config_path).unwrap()
            + "watch_interval = 30\ntheme = dark\n";
        std::fs::write(&app.config_path, other).unwrap();

        // A save from the list keeps both.
        app.clone_dir = std::env::temp_dir().join("devassist-elsewhere");
        app.save_config();
        let text = std::fs::read_to_string(&app.config_path).unwrap();
        assert!(text.contains("watch_interval = 30\n"), "{text}");
        assert!(text.contains("theme = dark\n"), "{text}");
        assert!(
            text.contains(&format!("clone_dir = {}\n", app.clone_dir.display())),
            "{text}"
        );

        // So does the settings dialog, which changes the title only.
        app.open_settings(false);
        app.form.as_mut().unwrap().title = "Desk".into();
        app.save_settings();
        let text = std::fs::read_to_string(&app.config_path).unwrap();
        let _ = std::fs::remove_file(&app.config_path);
        assert!(text.contains("title = Desk\n"), "{text}");
        assert!(text.contains("watch_interval = 30\n"), "{text}");
        assert!(text.contains("theme = dark\n"), "{text}");
    }

    #[test]
    fn checkouts_taken_over_at_startup_are_written_whole_and_then_merged() {
        let api = std::env::temp_dir().join("devassist-taken-api");
        let web = std::env::temp_dir().join("devassist-taken-web");
        let mut settings = test_settings();
        // The file knows api; web was imported at this start.
        settings.checkouts = vec![api.clone(), web.clone()];
        settings.unsaved = true;
        let path = settings.config_path.clone();
        std::fs::write(&path, format!("checkout = {}\n", api.display())).unwrap();
        let mut app = Repos::empty(settings);

        // The first save writes the checkouts as the app has them.
        app.save_config();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(
            text.contains(&format!("checkout = {}\n", api.display())),
            "{text}"
        );
        assert!(
            text.contains(&format!("checkout = {}\n", web.display())),
            "{text}"
        );

        // A later save keeps what another DevAssist changed meanwhile.
        std::fs::write(&path, text + "watch_interval = 30\n").unwrap();
        app.clone_dir = std::env::temp_dir().join("devassist-taken-elsewhere");
        app.save_config();
        let text = std::fs::read_to_string(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert!(text.contains("watch_interval = 30\n"), "{text}");
        assert!(
            text.contains(&format!("checkout = {}\n", web.display())),
            "{text}"
        );
        assert!(
            text.contains(&format!("clone_dir = {}\n", app.clone_dir.display())),
            "{text}"
        );
    }

    #[test]
    fn saving_keeps_the_look_the_settings_file_had() {
        let look = config::Look {
            theme: config::Theme::Dark,
            backdrop: "forest".into(),
            blur: false,
        };
        let mut settings = test_settings();
        settings.look = look.clone();
        let mut app = Repos::empty(settings);

        // Any save from the list writes it back.
        app.save_config();
        let text = std::fs::read_to_string(&app.config_path).unwrap();
        let _ = std::fs::remove_file(&app.config_path);
        assert!(text.contains("theme = dark\n"), "{text}");
        assert!(text.contains("backdrop = forest\n"), "{text}");
        assert!(text.contains("blur = off\n"), "{text}");

        // So does the settings dialog, which does not edit them.
        app.open_settings(true);
        app.save_settings();
        let text = std::fs::read_to_string(&app.config_path).unwrap();
        let _ = std::fs::remove_file(&app.config_path);
        assert!(text.contains("theme = dark\n"), "{text}");
        assert!(text.contains("backdrop = forest\n"), "{text}");
        assert!(text.contains("blur = off\n"), "{text}");
    }

    #[test]
    fn a_mistake_keeps_the_settings_dialog_open() {
        let mut app = Repos::empty(test_settings());
        app.open_settings(false);
        app.form.as_mut().unwrap().accounts = "ada/tool".into();
        app.save_settings();
        assert!(app.mode == Mode::Settings);
        assert!(app.form.as_ref().unwrap().error.is_some());
        app.run(Action::Cancel);
        assert!(app.mode == Mode::List);
        assert_eq!(app.owners, vec!["storytold".to_string()]);
    }

    /// A folder of its own for one test's settings file, gone with the guard.
    struct SettingsFolder(PathBuf);

    impl Drop for SettingsFolder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// The test settings, saved in a file of their own in `folder`, with
    /// GitHub never asked.
    fn settings_in(folder: &SettingsFolder, adjust: impl FnOnce(&mut Settings)) -> Repos {
        let mut settings = test_settings();
        settings.config_path = folder.0.join("devassist.toml");
        adjust(&mut settings);
        let mut app = Repos::empty(settings);
        hold_github(&mut app);
        app
    }

    /// The lines of a settings file, sorted.
    fn lines_of(text: &str) -> Vec<String> {
        let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
        lines.sort();
        lines
    }

    /// Two programs, one file: this one writes its settings, another
    /// DevAssist then adds `other` to the file, and this one calls
    /// `change`. The file must then hold the other program's line and
    /// this one's change, `added` in and `removed` out, and nothing else
    /// new. Returns the program for its own checks.
    fn two_programs(
        name: &str,
        adjust: impl FnOnce(&mut Settings),
        other: &str,
        change: impl FnOnce(&mut Repos) -> Result<(), String>,
        added: &[&str],
        removed: &[&str],
    ) -> Repos {
        let folder = SettingsFolder(scratch(&format!("setter-{name}")));
        let mut app = settings_in(&folder, adjust);
        app.save_config();
        let path = app.config_path.clone();
        let mine = std::fs::read_to_string(&path).unwrap();
        std::fs::write(&path, format!("{mine}{other}\n")).unwrap();
        let stamp = app.settings_stamp();
        assert_eq!(change(&mut app), Ok(()), "{name}");
        assert!(app.settings_stamp() > stamp, "{name}: the stamp is raised");
        let text = std::fs::read_to_string(&path).unwrap();
        let mut expected = lines_of(&mine);
        expected.push(other.to_string());
        expected.retain(|line| !removed.contains(&line.as_str()));
        expected.extend(added.iter().map(|line| line.to_string()));
        expected.sort();
        assert_eq!(lines_of(&text), expected, "{name}:\n{text}");
        app
    }

    #[test]
    fn each_look_setter_applies_and_keeps_what_another_program_wrote() {
        let app = two_programs(
            "theme",
            |_| {},
            "watch_interval = 30",
            |app| app.set_theme(config::Theme::Dark),
            &["theme = dark"],
            &[],
        );
        assert_eq!(app.look().theme, config::Theme::Dark);

        let app = two_programs(
            "backdrop",
            |_| {},
            "theme = dark",
            |app| app.set_backdrop("Time"),
            &["backdrop = time"],
            &[],
        );
        assert_eq!(app.look().backdrop, config::BACKDROP_BY_TIME);

        let app = two_programs(
            "blur",
            |_| {},
            "pull_requests = on",
            |app| app.set_blur(false),
            &["blur = off"],
            &[],
        );
        assert!(!app.look().blur);

        let app = two_programs(
            "update-check",
            |_| {},
            "theme = light",
            |app| app.set_update_check(true),
            &[],
            &["update_check = off"],
        );
        assert!(app.update_check());
    }

    #[test]
    fn each_github_setter_applies_and_keeps_what_another_program_wrote() {
        let app = two_programs(
            "protocol",
            |_| {},
            "backdrop = night",
            |app| app.set_protocol(gitops::Protocol::Ssh),
            &["protocol = ssh"],
            &["protocol = https"],
        );
        assert!(app.protocol == gitops::Protocol::Ssh);

        let app = two_programs(
            "pulls",
            |_| {},
            "title = Desk",
            |app| app.set_pull_requests(true),
            &["pull_requests = on"],
            &[],
        );
        assert!(app.pull_requests);

        // Another program's account and this one's are both kept.
        let app = two_programs(
            "add-owner",
            |_| {},
            "owner = bob",
            |app| app.add_owner("ada"),
            &["owner = ada"],
            &[],
        );
        assert_eq!(app.owners, ["storytold", "ada"]);

        // The last account removed is written as none.
        let app = two_programs(
            "remove-owner",
            |_| {},
            "watch_interval = 30",
            |app| app.remove_owner("StoryTold"),
            &["owners = none"],
            &["owner = storytold"],
        );
        assert!(app.owners.is_empty());

        let app = two_programs(
            "add-pinned",
            |_| {},
            "repo = bob/lib",
            |app| app.add_pinned("https://github.com/ada/tool"),
            &["repo = ada/tool"],
            &[],
        );
        assert_eq!(app.pinned[0].id(), "ada/tool");

        let tool = github::parse_repo_spec("ada/tool").unwrap();
        let pinned = tool.clone();
        let app = two_programs(
            "remove-pinned",
            move |settings| settings.pinned = vec![pinned],
            "theme = dark",
            |app| app.remove_pinned(&tool),
            &[],
            &["repo = ada/tool"],
        );
        assert!(app.pinned.is_empty());
    }

    #[test]
    fn the_interval_and_the_title_apply_and_keep_what_another_program_wrote() {
        let before = Instant::now();
        let app = two_programs(
            "interval",
            |_| {},
            "repo = ada/tool",
            |app| app.set_watch_interval_text(" 30 "),
            &["watch_interval = 30"],
            &[],
        );
        assert_eq!(app.watch_interval, 30);
        // A new interval counts from now, as the settings dialog has it.
        assert!(app.watch_due >= before + Duration::from_secs(30 * 60));

        let app = two_programs(
            "title",
            |_| {},
            "pull_requests = on",
            |app| app.set_title_text("  Desk "),
            &["title = Desk"],
            &[],
        );
        assert_eq!(app.title, "Desk");
        assert_eq!(app.custom_title.as_deref(), Some("Desk"));

        // An empty title is the default, and is not written down.
        let app = two_programs(
            "no-title",
            |settings| settings.custom_title = Some("Desk".into()),
            "blur = off",
            |app| app.set_title_text("  "),
            &[],
            &["title = Desk"],
        );
        assert_eq!(app.title, "DevAssist");
        assert_eq!(app.custom_title, None);
    }

    #[test]
    fn a_mistake_is_refused_with_the_terminals_sentence_and_writes_nothing() {
        let folder = SettingsFolder(scratch("setter-mistakes"));
        let mut app = settings_in(&folder, |_| {});
        app.save_config();
        let path = app.config_path.clone();
        let text = std::fs::read_to_string(&path).unwrap();
        let stamp = app.settings_stamp();
        type Change = fn(&mut Repos) -> Result<(), String>;
        let cases: [(&str, Change, &str); 6] = [
            (
                "interval 0",
                |app| app.set_watch_interval_text("0"),
                "The interval is a number of minutes from 1 to 1440.",
            ),
            (
                "interval 9999",
                |app| app.set_watch_interval_text("9999"),
                "The interval is a number of minutes from 1 to 1440.",
            ),
            (
                "account with a slash",
                |app| app.add_owner("ada/tool"),
                "ada/tool is a repository. Put it under Pinned repos.",
            ),
            (
                "account that is no name",
                |app| app.add_owner("-ada-"),
                "-ada- is not a GitHub account name.",
            ),
            (
                "repository that is no repository",
                |app| app.add_pinned("justaname"),
                "justaname should look like owner/name.",
            ),
            (
                "backdrop there is none of",
                |app| app.set_backdrop("moon"),
                "The backdrop is lake, midday, golden, dusk, night, forest or time.",
            ),
        ];
        for (name, change, sentence) in cases {
            assert_eq!(change(&mut app), Err(sentence.to_string()), "{name}");
            assert_eq!(std::fs::read_to_string(&path).unwrap(), text, "{name}");
            assert_eq!(app.settings_stamp(), stamp, "{name}");
        }
        assert_eq!(app.watch_interval, 5);
        assert_eq!(app.owners, ["storytold"]);
        assert!(app.pinned.is_empty());
        assert_eq!(app.look().backdrop, "lake");
    }

    #[test]
    fn held_work_changes_the_settings_in_memory_and_writes_nothing() {
        let folder = SettingsFolder(scratch("setter-held"));
        let mut app = settings_in(&folder, |_| {});
        app.hold_work();
        let path = app.config_path.clone();
        let stamp = app.settings_stamp();
        assert_eq!(app.set_theme(config::Theme::Dark), Ok(()));
        assert_eq!(app.set_backdrop("night"), Ok(()));
        assert_eq!(app.set_blur(false), Ok(()));
        assert_eq!(app.set_update_check(true), Ok(()));
        assert_eq!(app.set_protocol(gitops::Protocol::Ssh), Ok(()));
        assert_eq!(app.set_pull_requests(true), Ok(()));
        assert_eq!(app.set_watch_interval_text("30"), Ok(()));
        assert_eq!(app.add_owner("ada"), Ok(()));
        assert_eq!(app.remove_owner("storytold"), Ok(()));
        assert_eq!(app.add_pinned("ada/tool"), Ok(()));
        assert_eq!(app.set_title_text("Desk"), Ok(()));
        assert!(!path.exists(), "nothing is written while work is held");
        assert!(app.settings_stamp() > stamp);
        assert_eq!(
            app.look(),
            &config::Look {
                theme: config::Theme::Dark,
                backdrop: "night".into(),
                blur: false
            }
        );
        assert!(app.update_check());
        assert!(app.protocol == gitops::Protocol::Ssh);
        assert!(app.pull_requests);
        assert_eq!(app.watch_interval, 30);
        assert_eq!(app.owners, ["ada"]);
        assert_eq!(app.pinned[0].id(), "ada/tool");
        assert_eq!(app.title, "Desk");
        // Nothing asks GitHub either.
        assert_eq!(app.remote_generation, 0);
    }

    #[test]
    fn a_settings_file_broken_meanwhile_is_not_written_over() {
        let folder = SettingsFolder(scratch("setter-broken"));
        let mut app = settings_in(&folder, |_| {});
        app.save_config();
        let path = app.config_path.clone();
        std::fs::write(&path, "theme = purple\n").unwrap();
        let err = app.set_blur(false).unwrap_err();
        assert!(
            err.ends_with("line 1: theme is light, dark or system"),
            "{err}"
        );
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "theme = purple\n");
    }

    #[test]
    fn a_setting_that_does_not_change_writes_nothing() {
        let folder = SettingsFolder(scratch("setter-same"));
        let mut app = settings_in(&folder, |_| {});
        let stamp = app.settings_stamp();
        assert_eq!(app.add_owner("StoryTold"), Ok(()));
        assert_eq!(app.remove_owner("nobody"), Ok(()));
        assert_eq!(app.set_protocol(gitops::Protocol::Https), Ok(()));
        assert_eq!(app.set_watch_interval_text("5"), Ok(()));
        assert!(!app.config_path.exists());
        assert_eq!(app.settings_stamp(), stamp);
        assert_eq!(app.owners, ["storytold"]);
    }

    #[test]
    fn the_settings_dialog_raises_the_settings_stamp() {
        let folder = SettingsFolder(scratch("setter-dialog"));
        let mut app = settings_in(&folder, |_| {});
        let stamp = app.settings_stamp();
        app.open_settings(false);
        app.form.as_mut().unwrap().title = "Desk".into();
        app.save_settings();
        assert!(app.settings_stamp() > stamp);
        // A mistake in the dialog saves nothing and raises nothing.
        let stamp = app.settings_stamp();
        app.open_settings(false);
        app.form.as_mut().unwrap().interval = "0".into();
        app.save_settings();
        assert_eq!(app.settings_stamp(), stamp);
    }

    /// A program whose settings file cannot be written: its folder would
    /// sit under a file. `check_file` finds no file, so the write itself
    /// fails.
    fn cannot_write(folder: &SettingsFolder) -> Repos {
        let blocker = folder.0.join("blocker");
        std::fs::write(&blocker, "a file, not a folder").unwrap();
        settings_in(folder, |settings| {
            settings.config_path = blocker.join("devassist.toml");
        })
    }

    #[test]
    fn a_failed_write_puts_the_old_value_back() {
        let folder = SettingsFolder(scratch("setter-failed-blur"));
        let mut app = cannot_write(&folder);
        let stamp = app.settings_stamp();
        assert!(app.set_blur(false).is_err());
        assert!(app.look().blur);
        assert_eq!(app.settings_stamp(), stamp);

        // Every other setter puts its own value back the same way.
        let due = app.watch_due;
        assert!(app.set_theme(config::Theme::Dark).is_err());
        assert!(app.set_backdrop("night").is_err());
        assert!(app.set_update_check(true).is_err());
        assert!(app.set_protocol(gitops::Protocol::Ssh).is_err());
        assert!(app.set_pull_requests(true).is_err());
        assert!(app.set_watch_interval_text("30").is_err());
        assert!(app.set_title_text("Desk").is_err());
        assert_eq!(app.look(), &config::Look::default());
        assert!(!app.update_check());
        assert!(app.protocol == gitops::Protocol::Https);
        assert!(!app.pull_requests);
        assert_eq!(app.watch_interval, 5);
        assert_eq!(app.watch_due, due);
        assert_eq!(app.title, "Test");
        assert_eq!(app.custom_title, None);
        assert_eq!(app.settings_stamp(), stamp);
    }

    #[test]
    fn a_failed_write_of_the_accounts_puts_them_back_and_asks_github_nothing() {
        let folder = SettingsFolder(scratch("setter-failed-owner"));
        let mut app = cannot_write(&folder);
        app.owners_explicit = false;
        let stamp = app.settings_stamp();
        let generation = app.remote_generation;
        assert!(app.add_owner("ada").is_err());
        assert_eq!(app.owners, ["storytold"]);
        assert!(!app.owners_explicit);
        assert_eq!(app.remote_generation, generation);
        assert_eq!(app.catalog_asks, 0);
        assert!(app.remove_owner("storytold").is_err());
        assert_eq!(app.owners, ["storytold"]);
        assert!(!app.owners_explicit);

        let tool = github::parse_repo_spec("ada/tool").unwrap();
        app.pinned = vec![tool.clone()];
        assert!(app.add_pinned("bob/lib").is_err());
        assert!(app.remove_pinned(&tool).is_err());
        assert_eq!(app.pinned, [tool]);
        assert_eq!(app.catalog_asks, 0);
        assert_eq!(app.settings_stamp(), stamp);
    }

    #[test]
    fn a_written_account_or_repository_asks_github_after_the_write() {
        let folder = SettingsFolder(scratch("setter-asks"));
        let mut app = settings_in(&folder, |_| {});
        assert_eq!(app.add_owner("ada"), Ok(()));
        assert_eq!(app.remove_owner("ada"), Ok(()));
        assert_eq!(app.add_pinned("ada/tool"), Ok(()));
        let tool = github::parse_repo_spec("ada/tool").unwrap();
        assert_eq!(app.remove_pinned(&tool), Ok(()));
        assert_eq!(app.catalog_asks, 4);
    }

    #[test]
    fn nothing_to_add_changes_nothing() {
        let folder = SettingsFolder(scratch("setter-empty"));
        let mut app = settings_in(&folder, |_| {});
        // Even accounts that follow the checkouts stay that way.
        app.owners_explicit = false;
        let stamp = app.settings_stamp();
        for text in ["", "  ", ","] {
            assert_eq!(app.add_owner(text), Ok(()), "{text:?}");
            assert_eq!(app.add_pinned(text), Ok(()), "{text:?}");
        }
        assert!(!app.owners_explicit);
        assert_eq!(app.owners, ["storytold"]);
        assert!(app.pinned.is_empty());
        assert_eq!(app.settings_stamp(), stamp);
        assert_eq!(app.catalog_asks, 0);
        assert!(!app.config_path.exists());
    }

    #[test]
    fn with_the_last_account_removed_the_next_start_has_none() {
        let folder = SettingsFolder(scratch("setter-no-owners"));
        let mut app = settings_in(&folder, |_| {});
        app.save_config();
        assert_eq!(app.remove_owner("storytold"), Ok(()));
        let settings = config::load(&app.config_path).unwrap();
        assert!(settings.owners.is_empty(), "{:?}", settings.owners);
        assert!(settings.owners_explicit);
    }

    #[test]
    fn the_file_only_settings_can_be_read() {
        use crate::keys::KeyCombo;
        let mut settings = test_settings();
        settings.shell.palette_key = KeyCombo::parse("ctrl-k").unwrap();
        settings.update_check = true;
        settings.look.blur = false;
        let app = Repos::empty(settings);
        assert_eq!(app.palette_key(), &KeyCombo::parse("ctrl-k").unwrap());
        assert!(app.update_check());
        assert!(!app.look().blur);
    }

    #[test]
    fn missing_count_treats_the_same_name_on_another_owner_as_new() {
        let mut app = Repos::empty(test_settings());
        app.installed.push(installed("storytold", "photocraft"));
        app.remotes.push(remote("storytold", "photocraft"));
        app.remotes.push(remote("other", "photocraft"));
        assert_eq!(app.missing_count(), 1);
    }

    #[test]
    fn needs_update_sort_puts_behind_repositories_first() {
        let mut app = Repos::empty(test_settings());
        app.sort = SortMode::NeedsUpdate;
        let clean = installed("acme", "clean");
        let mut behind = installed("acme", "behind");
        behind.behind = Some(4);
        app.installed = vec![clean, behind];
        let visible = app.visible_installed();
        assert_eq!(visible[0].folder, "behind");
    }

    #[test]
    fn new_commits_on_other_remote_branches_count_as_needing_attention() {
        let mut app = Repos::empty(test_settings());
        app.sort = SortMode::NeedsUpdate;
        let clean = installed("acme", "clean");
        let mut branchy = installed("acme", "branchy");
        branchy.remote_new = 3;
        branchy.remote_branches = vec!["dev".into()];
        let mut behind = installed("acme", "behind");
        behind.behind = Some(1);
        app.installed = vec![clean, branchy, behind];
        let order: Vec<&str> = app
            .visible_installed()
            .iter()
            .map(|repo| repo.folder.as_str())
            .collect();
        assert_eq!(order, ["behind", "branchy", "clean"]);
        assert_eq!(
            app.ready_message(),
            "3 installed. 1 is behind. 1 has new commits on other branches."
        );
    }

    #[test]
    fn the_startup_fetch_is_due_once_and_only_when_idle() {
        let mut app = Repos::empty(test_settings());
        app.installed = vec![installed("acme", "one")];
        assert!(!app.startup_fetch_due());

        app.fetch_after_read = true;
        assert!(app.startup_fetch_due());
        assert!(!app.startup_fetch_due());

        // A run that started in the meantime wins, and the fetch is dropped.
        app.fetch_after_read = true;
        app.busy = true;
        assert!(!app.startup_fetch_due());
        app.busy = false;
        assert!(!app.startup_fetch_due());

        // Nothing installed, nothing to fetch.
        app.installed.clear();
        app.fetch_after_read = true;
        assert!(!app.startup_fetch_due());
    }

    #[test]
    fn group_names_are_tidied_and_checked() {
        assert_eq!(
            clean_group_name("  Client   work "),
            Ok("Client work".to_string())
        );
        assert_eq!(clean_group_name("   "), Ok(String::new()));
        assert!(clean_group_name(&"x".repeat(GROUP_NAME_LIMIT + 1)).is_err());
        assert!(clean_group_name("group::x").is_err());
    }

    #[test]
    fn filter_matches_the_owner() {
        let mut app = Repos::empty(test_settings());
        app.installed = vec![
            installed("storytold", "photocraft"),
            installed("other", "tool"),
        ];
        app.list_filter = "other".into();
        let visible = app.visible_installed();
        assert_eq!(visible.len(), 1);
        assert_eq!(visible[0].repo, "tool");
    }

    #[test]
    fn pull_request_counts_from_github_land_on_their_repository() {
        let mut app = grouped_app();
        let api = app.installed[0].clone();
        assert_eq!(app.pull_counts(&api), None);
        let counts = github::PullCounts {
            open: 2,
            merged: 14,
            closed: 3,
        };
        app.pulls_generation = 4;
        // An answer to an older question is dropped.
        app.on_msg(Msg::Pulls {
            generation: 3,
            counts: vec![("acme/api".into(), counts)],
        });
        assert_eq!(app.pull_counts(&api), None);
        app.on_msg(Msg::Pulls {
            generation: 4,
            counts: vec![("acme/api".into(), counts)],
        });
        assert_eq!(app.pull_counts(&api), Some(counts));
        // Upper and lower case name the same repository.
        let mut shouted = api.clone();
        shouted.owner = "ACME".into();
        assert_eq!(app.pull_counts(&shouted), Some(counts));
        assert_eq!(app.pull_counts(&app.installed[1].clone()), None);
        let _ = std::fs::remove_file(&app.config_path);
    }

    #[test]
    fn pull_requests_waiting_on_the_remote_are_kept_until_they_are_saved() {
        let mut app = grouped_app();
        let api = app.installed[0].clone();
        assert!(!app.pending_pulls(&api).any());
        let waiting = gitops::PendingPulls { new: 2, changed: 1 };
        let check = |pulls| gitops::RepoCheck {
            info: Err("not read".into()),
            warning: None,
            fetched: true,
            pulls,
        };
        app.status_pending = 2;
        app.on_msg(Msg::Status {
            generation: app.generation,
            folder: "api".into(),
            check: check(Some(waiting)),
        });
        assert_eq!(app.pending_pulls(&api), waiting);
        // A check that did not ask the remote leaves what is known.
        app.on_msg(Msg::Status {
            generation: app.generation,
            folder: "api".into(),
            check: check(None),
        });
        assert_eq!(app.pending_pulls(&api), waiting);
        // Saving them clears it.
        app.on_msg(Msg::PullsSaved(api.path.clone()));
        assert!(!app.pending_pulls(&api).any());
        let _ = std::fs::remove_file(&app.config_path);
    }

    #[test]
    fn a_moved_checkout_keeps_its_place_on_the_list() {
        let mut app = grouped_app();
        let old = PathBuf::from("/srv/code/api");
        let new = PathBuf::from("/srv/elsewhere/api");
        app.watched = vec![old.clone()];
        app.placement = vec![(old.clone(), "Work".into())];
        let waiting = gitops::PendingPulls { new: 1, changed: 0 };
        app.pulls_pending.insert(old.clone(), waiting);

        app.on_msg(Msg::Moved {
            from: old.clone(),
            to: new.clone(),
        });
        assert!(app.checkouts.contains(&new));
        assert!(!app.checkouts.contains(&old));
        assert_eq!(app.watched, std::slice::from_ref(&new));
        assert_eq!(app.placement, [(new.clone(), "Work".to_string())]);
        assert_eq!(app.installed[0].path, new);
        assert_eq!(app.pending_pulls(&app.installed[0].clone()), waiting);
        let text = std::fs::read_to_string(&app.config_path).unwrap();
        assert!(text.contains("elsewhere"), "{text}");
        let _ = std::fs::remove_file(&app.config_path);
    }

    /// `cargo test --workspace -- --ignored live_forks`
    #[test]
    #[ignore = "asks GitHub and clones a small public repository"]
    fn live_forks_of_a_public_repository_are_collected_beside_it() {
        let root = std::env::temp_dir().join(format!("devassist-live-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let original = ("octocat".to_string(), "boysenberry-repo-1".to_string());
        let origin = gitops::fork_url("", &original.0, &original.1);
        let path = root.join("berry");
        let token = github::token();
        gitops::clone_repo(&origin, &path, token.as_deref(), |_, _| {}).unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        let (dest, saved) = forks_of(&tx, &path, &original, &origin, &token, None)
            .unwrap()
            .expect("it has forks");
        drop(tx);
        for msg in rx {
            if let Msg::Job(JobEvent::Line(line, false)) = msg {
                println!("{line}");
            }
        }
        println!("{saved:?}");
        assert_eq!(dest, root.join("berry-fork"));
        assert!(saved.created);
        assert!(saved.fetched > 1, "{saved:?}");
        assert!(saved.branches > saved.fetched, "{saved:?}");
        assert!(saved.pulls > 0, "{saved:?}");
        assert!(saved.folders > 0, "{saved:?}");
        let folders = std::fs::read_dir(&dest).unwrap().count();
        // The folders of the changed forks, and the repository itself.
        assert_eq!(folders, saved.folders as usize + 1);
        // Again at once: no fork has changed, so none is fetched.
        let (tx, _rx) = std::sync::mpsc::channel();
        let (_, again) = forks_of(&tx, &path, &original, &origin, &token, None)
            .unwrap()
            .expect("it has forks");
        println!("{again:?}");
        assert_eq!((again.fetched, again.unchanged), (0, saved.fetched));
        assert_eq!(again.folders, saved.folders);
        let _ = gitops::remove_checkout(&dest);
        let _ = gitops::remove_checkout(&path);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_automatic_pull_waits_for_its_turn() {
        let mut app = grouped_app();
        // Nothing is watched: nothing starts.
        assert!(!app.start_due_watch());
        app.watched = vec![PathBuf::from("/srv/code/api")];

        app.watch_due = Instant::now() + Duration::from_secs(60);
        assert!(!app.start_due_watch(), "not due yet");
        app.watch_due = Instant::now();
        app.busy = true;
        assert!(!app.start_due_watch(), "another task runs");
        app.busy = false;
        app.queue.push_back(Queued::Refresh);
        assert!(!app.start_due_watch(), "a task waits");
        app.queue.clear();
        app.status_pending = 1;
        assert!(!app.start_due_watch(), "the rows are being read");
        app.status_pending = 0;

        // A repository whose upstream is gone has nothing to pull.
        app.installed[0].upstream_gone = true;
        assert!(!app.start_due_watch());
        assert!(!app.busy);
        // The interval started over all the same.
        assert!(app.watch_due > Instant::now() + Duration::from_secs(200));
    }

    #[test]
    fn a_finished_automatic_pull_reports_on_the_status_line() {
        let mut app = Repos::empty(test_settings());
        let finish = |app: &mut Repos, updated: &[&str], failed: &[(&str, &str)]| {
            app.notice("7 installed.", false);
            app.watch_status = Some((app.status.clone(), false));
            app.notice(format!("{WATCH_LABEL} api…"), false);
            app.busy = true;
            app.on_watched(
                updated.iter().map(|name| name.to_string()).collect(),
                failed
                    .iter()
                    .map(|(name, err)| (name.to_string(), err.to_string()))
                    .collect(),
            );
            assert!(!app.busy);
        };
        // Nothing new: the line says what it said before.
        finish(&mut app, &[], &[]);
        assert_eq!(app.status, "7 installed.");
        finish(&mut app, &["api", "web"], &[]);
        assert_eq!(app.status, "Auto-pull updated api, web.");
        assert!(!app.status_error);
        finish(&mut app, &["web"], &[("api", "no network")]);
        assert_eq!(app.status, "Auto-pull of api failed: no network");
        assert!(app.status_error);
    }

    /// Runs git for a test, quietly and with a fixed author.
    fn git(dir: &Path, args: &[&str]) {
        let output = std::process::Command::new("git")
            .arg("-C")
            .arg(dir)
            .args([
                "-c",
                "user.name=Test",
                "-c",
                "user.email=test@example.invalid",
            ])
            .args(["-c", "commit.gpgsign=false", "-c", "core.autocrlf=false"])
            .args(args)
            .output()
            .expect("git runs");
        assert!(
            output.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    #[test]
    fn a_watched_repository_is_pulled_when_its_time_has_come() {
        let root = scratch("watch");
        let origin = root.join("origin");
        std::fs::create_dir_all(&origin).unwrap();
        git(&origin, &["init", "-q", "-b", "main"]);
        std::fs::write(origin.join("one"), "one").unwrap();
        git(&origin, &["add", "one"]);
        git(&origin, &["commit", "-q", "-m", "one"]);
        git(&root, &["clone", "-q", origin.to_str().unwrap(), "tool"]);
        let clone = root.join("tool");
        // The origin moves on after the clone.
        std::fs::write(origin.join("two"), "two").unwrap();
        git(&origin, &["add", "two"]);
        git(&origin, &["commit", "-q", "-m", "two"]);
        assert!(!clone.join("two").exists());

        let mut app = Repos::empty(test_settings());
        let mut repo = installed("acme", "tool");
        repo.path = clone.clone();
        app.checkouts.push(clone.clone());
        app.installed.push(repo);
        app.watched = vec![clone.clone()];
        app.notice("1 installed.", false);

        let wait = |app: &mut Repos| {
            let until = Instant::now() + Duration::from_secs(60);
            while app.busy || app.status_pending > 0 {
                assert!(Instant::now() < until, "the pull did not finish");
                app.drain();
                std::thread::sleep(Duration::from_millis(10));
            }
        };
        assert!(app.drain(), "the pull starts on the first idle moment");
        assert!(app.busy);
        // It stays out of the way: no dialog opens.
        assert!(app.mode == Mode::List);
        assert!(app.job.is_none());
        wait(&mut app);
        assert_eq!(app.status, "Auto-pull updated tool.");
        assert!(clone.join("two").exists());

        // The next one is an interval away. Brought forward, it finds
        // nothing and leaves the status line as it was.
        assert!(!app.start_due_watch());
        app.notice("1 installed.", false);
        app.watch_due = Instant::now();
        assert!(app.start_due_watch());
        wait(&mut app);
        assert_eq!(app.status, "1 installed.");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_reading_start_fetches_nothing_pulls_nothing_and_writes_nothing() {
        let root = scratch("reading");
        let origin = root.join("origin");
        std::fs::create_dir_all(&origin).unwrap();
        git(&origin, &["init", "-q", "-b", "main"]);
        std::fs::write(origin.join("one"), "one").unwrap();
        git(&origin, &["add", "one"]);
        git(&origin, &["commit", "-q", "-m", "one"]);
        git(&root, &["clone", "-q", origin.to_str().unwrap(), "tool"]);
        let clone = root.join("tool");
        // The origin moves on after the clone: a fetch or a pull would show.
        std::fs::write(origin.join("two"), "two").unwrap();
        git(&origin, &["add", "two"]);
        git(&origin, &["commit", "-q", "-m", "two"]);
        let tip = |dir: &Path, rev: &str| {
            let output = std::process::Command::new("git")
                .arg("-C")
                .arg(dir)
                .args(["rev-parse", rev])
                .output()
                .expect("git runs");
            String::from_utf8_lossy(&output.stdout).trim().to_string()
        };
        let known = tip(&clone, "origin/main");

        let settings = Settings {
            checkouts: vec![clone.clone()],
            watched: vec![clone.clone()],
            owners: Vec::new(),
            // Checkouts taken over at startup would be written by a normal start.
            unsaved: true,
            first_run: true,
            config_path: root.join("devassist.toml"),
            ..test_settings()
        };
        let mut app = Repos::reading(settings);
        assert!(app.form.is_none(), "no settings dialog");
        let until = Instant::now() + Duration::from_secs(60);
        while app.waiting() {
            assert!(!app.fetching, "nothing is fetched");
            assert!(Instant::now() < until, "the read did not finish");
            app.drain();
            std::thread::sleep(Duration::from_millis(10));
        }
        // Idle now: a normal start would fetch, then pull the watched one.
        for _ in 0..20 {
            app.drain();
            assert!(
                !app.busy && !app.fetching,
                "nothing starts once the read is done"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(app.installed.len(), 1);
        assert_eq!(app.installed[0].branch, "main");
        assert_eq!(app.watched_count(), 1);
        assert_eq!(tip(&clone, "origin/main"), known, "not fetched");
        assert!(!clone.join("two").exists(), "not pulled");
        assert!(
            !root.join("devassist.toml").exists(),
            "the settings file is not written"
        );
        app.quit();
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_row_is_picked_by_its_key_and_an_unknown_key_changes_nothing() {
        let mut app = grouped_app();
        app.pick("docs");
        assert_eq!(app.selected.as_deref(), Some("docs"));
        app.pick("nope");
        assert_eq!(app.selected.as_deref(), Some("docs"));
        // A repository the filter hides is not a row, so it is not picked.
        app.list_filter = "web".into();
        app.pick("api");
        assert_eq!(app.selected.as_deref(), Some("docs"));
        app.pick("web");
        assert_eq!(app.selected.as_deref(), Some("web"));
    }

    #[test]
    fn a_groups_header_is_picked_and_a_member_of_a_folded_group_is_not() {
        let mut app = grouped_app();
        app.placement = vec![
            (PathBuf::from("/srv/code/api"), "Work".into()),
            (PathBuf::from("/srv/code/web"), "Work".into()),
        ];
        app.assign_groups();
        app.pick("group::Work");
        assert_eq!(app.selected.as_deref(), Some("group::Work"));
        app.pick("web");
        assert_eq!(app.selected.as_deref(), Some("web"));
        // Folded, the group hides its members: they are no rows to pick.
        app.collapsed = vec!["Work".into()];
        app.pick("group::Work");
        app.pick("api");
        assert_eq!(app.selected.as_deref(), Some("group::Work"));
        app.pick("docs");
        assert_eq!(app.selected.as_deref(), Some("docs"));
    }

    #[test]
    fn a_repository_is_ticked_without_moving_the_highlight() {
        let mut app = grouped_app();
        app.toggle_mark_of("docs");
        assert_eq!(app.selected.as_deref(), Some("api"));
        assert_eq!(app.marked, ["docs"]);
        app.toggle_mark_of("docs");
        assert_eq!(app.selected.as_deref(), Some("api"));
        assert!(app.marked.is_empty());
        // What is not a row is not ticked.
        app.toggle_mark_of("nope");
        assert!(app.marked.is_empty());
    }

    #[test]
    fn ticking_a_group_ticks_its_repositories() {
        let mut app = grouped_app();
        app.installed[0].group = "work".into();
        app.installed[1].group = "work".into();
        app.toggle_mark_of(&group_key("work"));
        assert_eq!(app.marked, ["api", "docs"]);
        assert_eq!(app.selected.as_deref(), Some("api"));
        app.toggle_mark_of(&group_key("work"));
        assert!(app.marked.is_empty());
    }

    #[test]
    fn clearing_the_ticks_unticks_everything() {
        let mut app = grouped_app();
        app.toggle_mark_of("api");
        app.toggle_mark_of("web");
        assert_eq!(app.marked.len(), 2);
        app.clear_marks();
        assert!(app.marked.is_empty());
    }

    #[test]
    fn a_filter_of_more_than_spaces_filters_and_unfolds_a_folded_group() {
        let mut app = grouped_app();
        for repo in &mut app.installed[..2] {
            repo.group = "work".into();
        }
        assert!(
            app.rows()
                .iter()
                .any(|row| matches!(row, Row::Group { name, .. } if name == "work"))
        );
        app.toggle_group("work");
        let folded = app.rows().len();
        assert!(!app.list_filtering());
        app.set_list_filter("  ");
        assert!(!app.list_filtering(), "spaces are no filter");
        assert_eq!(app.rows().len(), folded);
        app.set_list_filter("a");
        assert!(app.list_filtering());
        assert!(
            app.rows().iter().all(|row| !matches!(
                row,
                Row::Group {
                    collapsed: true,
                    ..
                }
            )),
            "a filter unfolds every group"
        );
        app.set_list_filter("");
        assert!(!app.list_filtering());
        assert_eq!(
            app.rows().len(),
            folded,
            "the fold is kept under the filter"
        );
    }

    #[test]
    fn the_filter_is_set_in_one_step_and_the_highlight_stays_on_a_shown_row() {
        let mut app = Repos::empty(test_settings());
        for name in ["api", "portal", "poll"] {
            app.installed.push(installed("acme", name));
        }
        app.selected = Some("api".into());
        app.set_list_filter("po");
        assert!(app.mode == Mode::List, "no filter mode is opened");
        assert_eq!(app.list_filter, "po");
        let keys: Vec<String> = app.rows().iter().map(Row::key).collect();
        assert_eq!(keys, ["portal", "poll"]);
        assert!(keys.contains(app.selected.as_ref().unwrap()));
        // The same text again does nothing, not even the scroll.
        app.list_scroll = 3;
        app.set_list_filter("po");
        assert_eq!(app.list_scroll, 3);
        app.set_list_filter("");
        assert_eq!(app.rows().len(), 3);
    }

    #[test]
    fn a_running_job_says_how_far_each_repository_is() {
        let mut app = grouped_app();
        assert_eq!(app.job_share_of("api"), None, "no job");
        app.job = Some(Job::new("Updating", vec!["api".into(), "docs".into()], 0));
        let job = app.job.as_mut().unwrap();
        job.on(JobEvent::Start(0));
        job.on(JobEvent::Steps(3, 4));
        let (share, text) = app.job_share_of("api").unwrap();
        assert!((share - 0.75).abs() < 1e-6);
        assert_eq!(text, "3/4");
        // Waiting is at the start; a repository outside the job has nothing.
        let (share, text) = app.job_share_of("docs").unwrap();
        assert!(share.abs() < 1e-6);
        assert_eq!(text, "waiting");
        assert_eq!(app.job_share_of("web"), None);
        // A finished run is not busy any more.
        app.job.as_mut().unwrap().finish(Ok("done".into()), false);
        assert_eq!(app.job_share_of("api"), None);
    }

    #[test]
    fn the_overview_keeps_its_own_list_while_add_is_open() {
        let mut app = Repos::empty(test_settings());
        for name in ["api", "web"] {
            app.installed.push(installed("acme", name));
        }
        // Add lists ids of its own: "acme/web" is no row of the overview.
        app.remotes = vec![remote("acme", "web"), remote("acme", "api")];
        app.remotes_state = RemoteState::Ready;
        app.selected = Some("api".into());
        app.open_add();
        assert!(app.mode == Mode::Add);
        app.pick("web");
        assert_eq!(app.selected.as_deref(), Some("web"));
        app.toggle_mark_of("api");
        assert!(app.is_marked_local("api"));
        app.pick("api");
        app.set_list_filter("we");
        assert_eq!(
            app.selected.as_deref(),
            Some("web"),
            "a row key, never an id"
        );
        // Add's own highlight is Add's.
        app.pick("acme/web");
        assert_eq!(app.selected.as_deref(), Some("web"));
    }

    /// A temporary folder that stands for a checkout, and a settings file
    /// beside it that must not be written.
    fn held_app(name: &str) -> (Repos, PathBuf) {
        let root = scratch(name);
        let path = root.join("tool");
        std::fs::create_dir_all(&path).unwrap();
        let settings = Settings {
            config_path: root.join("devassist.toml"),
            ..test_settings()
        };
        let mut app = Repos::empty(settings);
        let mut repo = installed("acme", "tool");
        repo.path = path.clone();
        app.checkouts.push(path.clone());
        app.installed.push(repo);
        app.watched = vec![path.clone()];
        app.watch_due = Instant::now();
        app.selected = Some("tool".into());
        app.hold_work();
        (app, root)
    }

    #[test]
    fn asking_for_repositories_to_remove_says_so_and_changes_nothing_else() {
        let mut app = grouped_app();
        app.pick("api");
        app.status = "Sorted by name.".into();
        let (mode, marked, selected) = (app.mode.clone(), app.marked.clone(), app.selected.clone());
        app.ask_for_repositories_to_remove();
        assert_eq!(app.status, "Pick repositories to remove.");
        assert!(app.status_error);
        assert!(app.mode == mode);
        assert_eq!(
            (app.marked.clone(), app.selected.clone()),
            (marked, selected)
        );
    }

    #[test]
    fn remove_lines_name_each_folder_and_what_is_known_of_its_changes() {
        let mut app = grouped_app();
        app.installed[1].dirty = true;
        // Its state is not read yet: nobody knows whether it is clean.
        app.installed[3].ready = false;
        assert!(app.remove_lines().is_empty(), "no dialog, no lines");
        app.marked = vec!["api".into(), "docs".into(), "web".into()];
        app.begin_remove();
        let lines = app.remove_lines();
        let line = |name: &str, state: RemoveState| RemoveLine {
            name: name.into(),
            path: PathBuf::from("/srv/code").join(name),
            state,
        };
        assert_eq!(app.installed[3].folder, "web");
        assert_eq!(
            lines,
            [
                line("api", RemoveState::Clean),
                line("docs", RemoveState::Dirty),
                line("web", RemoveState::Unread)
            ]
        );
        assert_eq!(
            lines.iter().map(RemoveLine::dirty).collect::<Vec<_>>(),
            [false, true, false],
            "only what has changes counts as dirty"
        );
        // Read, but the read failed: not known either.
        app.installed[3].ready = true;
        app.installed[3].error = Some("could not read".into());
        assert_eq!(app.remove_lines()[2].state, RemoveState::Unread);
        app.installed[3].error = None;
        assert_eq!(app.remove_lines()[2].state, RemoveState::Clean);
        // A folder that left the list meanwhile has no path and says so.
        app.mode = Mode::ConfirmRemove {
            folders: vec!["gone".into()],
        };
        assert_eq!(
            app.remove_lines(),
            [RemoveLine {
                name: "gone".into(),
                path: PathBuf::new(),
                state: RemoveState::Gone,
            }]
        );
        assert!(!app.remove_lines()[0].dirty());
        // Held, it reads the same.
        app.hold_work();
        app.mode = Mode::ConfirmRemove {
            folders: vec!["docs".into()],
        };
        assert_eq!(app.remove_lines(), [line("docs", RemoveState::Dirty)]);
        app.mode = Mode::List;
        assert!(app.remove_lines().is_empty());
    }

    #[test]
    fn cancelling_a_removal_goes_back_to_the_list_and_removes_nothing() {
        for held in [false, true] {
            let (mut app, root) = held_app(if held { "cancel-held" } else { "cancel" });
            if !held {
                app.work_held = false;
            }
            app.marked = vec!["tool".into()];
            app.begin_remove();
            assert!(matches!(app.mode, Mode::ConfirmRemove { .. }));
            app.notice("before", false);
            app.cancel_remove();
            assert!(app.mode == Mode::List, "held {held}");
            assert_eq!(app.marked, ["tool"], "the tick stays");
            assert_eq!(app.installed.len(), 1, "still on the list");
            assert_eq!(app.checkouts.len(), 1);
            assert!(app.installed[0].path.exists(), "the folder is still there");
            assert!(app.job.is_none() && app.queue.is_empty() && !app.busy);
            assert_eq!(app.status, "before", "nothing to say");
            // Outside the dialog it does nothing.
            app.mode = Mode::Menu;
            app.cancel_remove();
            assert!(app.mode == Mode::Menu);
            let _ = std::fs::remove_dir_all(&root);
        }
    }

    #[test]
    fn the_front_end_says_how_many_output_lines_it_shows() {
        let mut app = Repos::empty(test_settings());
        app.hold_work();
        // No run: nothing to set, and nothing breaks.
        app.set_job_view(7);
        assert!(app.job.is_none());
        let mut job = Job::new("Updating", vec!["api".into()], 0);
        job.on(JobEvent::Start(0));
        for index in 0..10 {
            job.on(JobEvent::Line(format!("line {index}"), false));
        }
        app.job = Some(job);
        app.set_job_view(4);
        assert_eq!(app.job.as_ref().unwrap().view, 4);
        // Scrolling stops where the shown lines reach the first one.
        app.job.as_mut().unwrap().scroll_by(100);
        assert_eq!(app.job.as_ref().unwrap().scroll, 6);
    }

    #[test]
    fn a_held_repos_that_asked_github_nothing_waits_for_nothing() {
        let mut app = Repos::empty(test_settings());
        assert!(app.waiting(), "a fresh one waits for the catalog");
        app.hold_work();
        assert!(!app.waiting(), "held, no catalog is coming");
        assert!(app.remotes_state == RemoteState::Ready);
        // A catalog read already asked for is left to land.
        let mut app = Repos::empty(test_settings());
        app.remote_generation = 1;
        app.hold_work();
        assert!(app.remotes_state == RemoteState::Loading);
    }

    #[test]
    fn space_in_add_moves_the_overviews_highlight_not_adds() {
        let mut app = Repos::empty(test_settings());
        for name in ["api", "web"] {
            app.installed.push(installed("acme", name));
        }
        app.remotes = vec![remote("acme", "one"), remote("acme", "two")];
        app.remotes_state = RemoteState::Ready;
        app.selected = Some("api".into());
        app.open_add();
        app.add_selected = Some("acme/one".into());
        app.toggle_list_mark();
        assert_eq!(app.marked, ["api"]);
        assert_eq!(app.selected.as_deref(), Some("web"));
        assert_eq!(app.add_selected.as_deref(), Some("acme/one"));
    }

    #[test]
    fn held_work_starts_nothing_and_says_so() {
        let (mut app, root) = held_app("held");
        assert!(app.work_held());
        assert!(!Repos::empty(test_settings()).work_held());
        let idle = |app: &Repos, what: &str| {
            assert!(!app.busy, "{what}: busy");
            assert!(app.queue.is_empty(), "{what}: queued");
            assert!(!app.fetching, "{what}: fetching");
            assert!(app.lookup_due.is_none() && app.lookup_running.is_none());
            assert!(!app.waiting(), "{what}: waiting");
        };
        /// What a person asks for, by name.
        type Call = (&'static str, fn(&mut Repos));
        let calls: Vec<Call> = vec![
            ("update_all", Repos::update_all),
            ("update_chosen", Repos::update_chosen),
            ("update_one", Repos::update_one),
            ("refresh", Repos::refresh),
            ("toggle_watch", Repos::toggle_watch),
            ("open_selected", Repos::open_selected),
            ("copy_paths", |app| app.run_menu(MenuItem::CopyPath)),
            ("open_on_github", |app| app.run_menu(MenuItem::Github)),
            ("pull requests", |app| app.run_menu(MenuItem::PullRequests)),
            ("forks", |app| app.run_menu(MenuItem::Forks)),
            ("remove", |app| {
                app.begin_remove();
                assert!(matches!(app.mode, Mode::ConfirmRemove { .. }));
                app.confirm_remove();
            }),
            ("import", |app| {
                app.open_import();
                let dir = app.clone_dir.clone();
                app.use_folder(dir);
            }),
            ("move", |app| {
                app.run_migrate(MigrateItem::Folder);
                assert!(app.mode == Mode::Path);
                app.use_folder(std::env::temp_dir());
            }),
            ("clone", |app| {
                app.prompt =
                    Some(Purpose::Clone(vec![remote("acme", "new")]).prompt(&app.clone_dir));
                app.use_folder(std::env::temp_dir().join("devassist-held-clone"));
            }),
            ("clone from add", |app| {
                app.mode = Mode::Add;
                let folder = std::env::temp_dir()
                    .join(format!("devassist-held-add-{}", std::process::id()))
                    .join("new");
                assert_eq!(app.clone_marked_into(&folder.display().to_string()), Ok(()));
                assert!(
                    !folder.exists() && !folder.parent().unwrap().exists(),
                    "no folder is made"
                );
            }),
            ("service", |app| {
                app.run_migrate(MigrateItem::Service);
                assert!(app.mode == Mode::Service);
                app.service_prompt.as_mut().unwrap().input =
                    "https://example.invalid/acme/tool.git".into();
                app.accept_service();
            }),
            ("save_settings", |app| {
                app.open_settings(false);
                app.save_settings();
                assert!(app.form.is_some(), "the dialog stays open");
                app.close_settings();
            }),
            ("run Refresh", |app| app.run(Action::Refresh)),
        ];
        let clone_dir = app.clone_dir.clone();
        for (what, call) in calls {
            app.notice("before", false);
            app.marked = vec!["tool".into()];
            app.add_marked = vec![remote("acme", "new")];
            call(&mut app);
            assert_eq!(app.status, HELD, "{what}");
            assert!(!app.status_error, "{what}");
            idle(&app, what);
            // A refused action leaves what a person sees as it was.
            assert_eq!(app.marked, ["tool"], "{what}: the tick is kept");
            assert_eq!(app.add_marked.len(), 1, "{what}: Add's tick is kept");
            assert_eq!(app.clone_dir, clone_dir, "{what}: the clone folder");
            assert!(app.mode == Mode::List, "{what}: back on the list");
            assert!(app.prompt.is_none() && app.service_prompt.is_none());
        }
        // The watch is as it was, and nothing pulls it, though it is due.
        assert_eq!(app.watched_count(), 1);
        app.notice("before", false);
        assert!(!app.drain());
        assert!(!app.start_due_watch());
        assert_eq!(app.status, "before", "the held watch says nothing");
        // Typing in Add asks GitHub nothing.
        app.open_add();
        app.add_filter = "someone/".into();
        app.note_add_filter_changed();
        // Retry is refused as every held action is, and says so.
        app.notice("before", false);
        app.retry_add();
        assert_eq!(app.status, HELD, "retry");
        assert!(!app.status_error, "retry");
        idle(&app, "add");
        assert!(app.installed[0].path.exists(), "the folder is still there");
        assert!(app.job.is_none());
        assert!(
            !root.join("devassist.toml").exists(),
            "the settings file is not written"
        );
        // A run shown while held (a demo's) is cancelled by nobody, and
        // its Cancel says so rather than nothing.
        let mut job = Job::new("Updating", vec!["tool".into()], 0);
        job.on(JobEvent::Start(0));
        app.job = Some(job);
        app.notice("before", false);
        app.cancel_work();
        assert_eq!(app.status, HELD, "cancel");
        assert!(
            !app.job.as_ref().unwrap().cancelling,
            "nothing was asked to stop"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_group_name_is_set_whole_and_forgets_the_last_error() {
        let (mut app, root) = held_app("group-name");
        app.set_group_name("Tools");
        assert!(
            app.group_prompt.is_none(),
            "nothing while the dialog is closed"
        );
        app.open_group_prompt();
        app.set_group_name(&"x".repeat(41));
        app.accept_group();
        assert!(app.mode == Mode::Group, "too long a name is refused");
        assert!(app.group_prompt.as_ref().unwrap().error.is_some());
        app.set_group_name("Tools");
        let prompt = app.group_prompt.as_ref().unwrap();
        assert_eq!(
            (prompt.input.as_str(), prompt.error.as_deref()),
            ("Tools", None)
        );
        app.accept_group();
        assert_eq!(app.installed[0].group, "Tools");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_menu_offers_to_update_the_forks_of_a_repository_that_has_them_cloned() {
        let (mut app, root) = held_app("menu-forks");
        app.enter_row();
        let menu = app.menu.as_ref().unwrap();
        assert_eq!(menu.label(MenuItem::Forks), "Clone the forks");
        let folder = menu.repos[0].clone();
        app.close_menu();

        // Its forks are cloned beside it: the same line now updates them.
        let path = app
            .installed
            .iter()
            .find(|repo| repo.folder == folder)
            .unwrap()
            .path
            .clone();
        let forks = gitops::forks_folder(&path).unwrap();
        testing::mark_forks_collection(&forks, "storytold/tool");
        // Held (a demo), the menu looks for no folder: the forks count as not cloned.
        app.enter_row();
        assert_eq!(
            app.menu.as_ref().unwrap().label(MenuItem::Forks),
            "Clone the forks"
        );
        app.close_menu();
        // Not held, it looks; opening the menu starts no work.
        app.work_held = false;
        app.enter_row();
        assert!(!app.busy && app.queue.is_empty());
        let menu = app.menu.as_ref().unwrap();
        assert_eq!(menu.label(MenuItem::Forks), "Update the forks");
        assert_eq!(
            menu.label(MenuItem::AllForks),
            "Update the forks of all repositories"
        );
        assert_eq!(menu.label(MenuItem::Open), "Open the folder");
        let _ = std::fs::remove_dir_all(&forks);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_folder_only_named_like_the_forks_does_not_count_as_cloned_forks() {
        let temp = Temp::new("menu-unmarked");
        let mut app = Repos::empty(test_settings());
        let mut repo = installed("acme", "api");
        repo.folder = "api".into();
        repo.path = temp.0.join("api");
        std::fs::create_dir_all(&repo.path).unwrap();
        // A Git folder of someone's own beside it: no marker.
        std::fs::create_dir_all(temp.0.join("api-fork").join(".git")).unwrap();
        std::fs::write(
            temp.0.join("api-fork").join(".git").join("config"),
            "[core]\n\tbare = false\n",
        )
        .unwrap();
        app.checkouts.push(repo.path.clone());
        app.installed.push(repo);
        app.selected = Some("api".into());
        app.enter_row();
        assert_eq!(
            app.menu.as_ref().unwrap().label(MenuItem::Forks),
            "Clone the forks"
        );
        app.close_menu();
        testing::mark_forks_collection(&temp.0.join("api-fork"), "acme/api");
        app.enter_row();
        assert_eq!(
            app.menu.as_ref().unwrap().label(MenuItem::Forks),
            "Update the forks"
        );
    }

    #[test]
    fn the_menu_highlights_the_line_asked_for_and_nothing_while_it_is_closed() {
        let (mut app, root) = held_app("menu-highlight");
        app.highlight_menu(MenuItem::Remove);
        assert!(app.menu.is_none() && app.menu_highlight().is_none());
        app.enter_row();
        assert_eq!(
            app.menu_highlight(),
            Some(MenuItem::Update),
            "the first line"
        );
        app.highlight_menu(MenuItem::Remove);
        assert_eq!(app.menu_highlight(), Some(MenuItem::Remove));
        let listed = app.menu.as_ref().unwrap().items().len();
        assert_eq!(app.menu.as_ref().unwrap().selected, listed - 1);
        app.highlight_menu(MenuItem::Github);
        assert_eq!(app.menu_highlight(), Some(MenuItem::Github));
        app.close_menu();
        assert!(app.menu_highlight().is_none());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_menu_lists_show_the_forks_only_for_one_repository_whose_forks_are_cloned() {
        let menu = |repos: &[&str], forks_cloned: bool| Menu {
            repos: repos.iter().map(|name| name.to_string()).collect(),
            selected: 0,
            migrate: None,
            forks_cloned,
        };
        let without: Vec<MenuItem> = MenuItem::ALL
            .into_iter()
            .filter(|item| *item != MenuItem::ShowForks)
            .collect();
        assert_eq!(menu(&["api"], true).items(), MenuItem::ALL, "every line");
        assert_eq!(menu(&["api"], false).items(), without, "not cloned");
        assert_eq!(menu(&["api", "web"], true).items(), without, "several");
        assert_eq!(menu(&["api", "web"], false).items(), without, "several");

        // Opened from the list: a held repository has its forks where the story gave some.
        let (mut app, root) = held_app("menu-forks-line");
        app.enter_row();
        assert_eq!(app.menu.as_ref().unwrap().items(), without);
        app.close_menu();
        app.hold_forks("tool", gitops::ForkList::default());
        app.enter_row();
        assert_eq!(app.menu.as_ref().unwrap().items(), MenuItem::ALL);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_line_the_menu_does_not_list_is_neither_highlighted_nor_run() {
        let (mut app, root) = held_app("menu-unlisted");
        app.enter_row();
        let items = app.menu.as_ref().unwrap().items();
        assert!(!items.contains(&MenuItem::ShowForks));
        // The highlight is a place among the listed lines: Down from the pull
        // requests is the forks' first listed line, End is Remove.
        app.highlight_menu(MenuItem::PullRequests);
        app.highlight_menu(MenuItem::ShowForks);
        assert_eq!(app.menu_highlight(), Some(MenuItem::PullRequests));
        app.menu.as_mut().unwrap().selected += 1;
        assert_eq!(app.menu_highlight(), Some(MenuItem::Forks));
        app.menu.as_mut().unwrap().selected = items.len() - 1;
        assert_eq!(app.menu_highlight(), Some(MenuItem::Remove));
        app.menu.as_mut().unwrap().selected = 0;
        assert_eq!(app.menu_highlight(), Some(MenuItem::Update));
        // Its letter is no line's; run anyway, it does nothing.
        let menu = app.menu.as_ref().unwrap();
        assert_eq!(menu.item_by_key('f'), None);
        assert_eq!(menu.item_by_key('n'), Some(MenuItem::Forks));
        app.status.clear();
        app.run_menu(MenuItem::ShowForks);
        assert!(app.mode == Mode::Menu && app.menu.is_some() && app.forks.is_none());
        assert_eq!(app.status, "", "no notice");

        // Listed, it is highlighted and runs.
        app.close_menu();
        app.hold_forks("tool", gitops::ForkList::default());
        app.enter_row();
        app.highlight_menu(MenuItem::ShowForks);
        assert_eq!(app.menu_highlight(), Some(MenuItem::ShowForks));
        assert_eq!(
            app.menu.as_ref().unwrap().item_by_key('f'),
            Some(MenuItem::ShowForks)
        );
        app.run_menu(MenuItem::ShowForks);
        assert!(app.menu.is_none() && app.forks.is_some());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_add_search_is_set_and_plans_a_lookup_once() {
        let mut app = Repos::empty(test_settings());
        app.remotes_state = RemoteState::Ready;
        app.remotes = vec![remote("storytold", "alpha"), remote("storytold", "beta")];
        assert_eq!(app.add_source(), "github.com/storytold");
        app.set_add_filter("someone/");
        assert!(app.add_filter.is_empty(), "nothing while Add is closed");
        assert!(app.lookup_due.is_none());

        app.open_add();
        app.add_scroll = 4;
        app.set_add_filter("bet");
        assert_eq!(app.add_filter, "bet");
        assert_eq!(app.add_scroll, 0, "the list starts at the top again");
        assert_eq!(app.add_selected.as_deref(), Some("storytold/beta"));
        assert!(app.lookup_due.is_none(), "no account is named");

        app.set_add_filter("someone/");
        assert_eq!(app.add_source(), "github.com/someone");
        let (owner, at) = app.lookup_due.clone().expect("a lookup is planned");
        assert_eq!(owner, "someone");
        app.add_scroll = 2;
        app.set_add_filter("someone/");
        assert_eq!(
            app.lookup_due.as_ref().map(|(_, due)| *due),
            Some(at),
            "the same text plans nothing new"
        );
        assert_eq!(app.add_scroll, 2, "the same text changes nothing");

        // Several default accounts, or none: GitHub.
        app.set_add_filter("");
        app.owners = vec!["storytold".into(), "acme".into()];
        assert_eq!(app.add_source(), "GitHub");
        app.owners.clear();
        assert_eq!(app.add_source(), "GitHub");
    }

    #[test]
    fn a_found_repository_is_picked_and_ticked_by_its_id() {
        let mut app = Repos::empty(test_settings());
        app.remotes_state = RemoteState::Ready;
        app.installed.push(installed("storytold", "alpha"));
        app.remotes = vec![
            remote("storytold", "alpha"),
            remote("storytold", "beta"),
            remote("storytold", "gamma"),
        ];
        app.pick_add("storytold/beta");
        app.toggle_add_mark_of("storytold/beta");
        assert!(app.add_selected.is_none() && app.add_marked.is_empty());
        assert!(app.mode == Mode::List, "nothing while Add is closed");

        app.open_add();
        app.pick_add("Storytold/Gamma");
        assert_eq!(app.add_selected.as_deref(), Some("storytold/gamma"));
        app.pick_add("storytold/nowhere");
        assert_eq!(
            app.add_selected.as_deref(),
            Some("storytold/gamma"),
            "an unknown id does nothing"
        );

        app.toggle_add_mark_of("storytold/beta");
        assert!(app.is_marked(&remote("storytold", "beta")));
        assert_eq!(
            app.add_selected.as_deref(),
            Some("storytold/gamma"),
            "the highlight stays"
        );
        app.toggle_add_mark_of("storytold/alpha");
        assert!(
            !app.is_marked(&remote("storytold", "alpha")),
            "an installed one is not ticked"
        );
        app.toggle_add_mark_of("storytold/nowhere");
        assert_eq!(app.add_marked.len(), 1, "an unknown id does nothing");
        app.toggle_add_mark_of("STORYTOLD/BETA");
        assert!(app.add_marked.is_empty(), "a second time unticks");
    }

    #[test]
    fn a_question_takes_its_text_and_forgets_its_error() {
        let (mut app, root) = held_app("question-text");
        app.set_path_input("anything");
        app.set_service_input("anything");
        assert!(app.prompt.is_none() && app.service_prompt.is_none());
        assert!(app.mode == Mode::List, "nothing while no question is open");

        // The folder question.
        app.open_import();
        let prompt = app.prompt.as_mut().unwrap();
        prompt.error = Some("That is not a folder.".into());
        prompt.matches = vec!["api".into()];
        let before = prompt.input.clone();
        app.set_path_input(&before);
        let prompt = app.prompt.as_ref().unwrap();
        assert!(
            prompt.error.is_some() && !prompt.matches.is_empty(),
            "the same text changes nothing"
        );
        let typed = root.join("elsewhere").display().to_string();
        app.set_path_input(&typed);
        let prompt = app.prompt.as_ref().unwrap();
        assert_eq!(prompt.input, typed);
        assert!(prompt.error.is_none() && prompt.matches.is_empty());
        app.close_path();

        // The service question.
        app.run_migrate(MigrateItem::Service);
        assert!(app.mode == Mode::Service);
        app.accept_service();
        assert!(app.service_prompt.as_ref().unwrap().error.is_some());
        app.set_service_input("https://gitlab.com/acme/tool.git");
        let prompt = app.service_prompt.as_ref().unwrap();
        assert_eq!(prompt.input, "https://gitlab.com/acme/tool.git");
        assert!(prompt.error.is_none());
        app.set_service_input("");
        assert!(app.service_prompt.as_ref().unwrap().input.is_empty());
        app.close_service();
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_migrate_menu_is_stepped_and_closed_through_methods() {
        let (mut app, root) = held_app("migrate-menu");
        app.highlight_migrate(MigrateItem::Service);
        app.close_migrate();
        assert!(app.menu.is_none() && app.migrate_highlight().is_none());
        app.enter_row();
        app.highlight_migrate(MigrateItem::Service);
        assert!(
            app.migrate_highlight().is_none(),
            "nothing while the submenu is closed"
        );
        assert_eq!(app.menu.as_ref().unwrap().migrate, None);
        app.highlight_menu(MenuItem::Migrate);
        app.run_menu(MenuItem::Migrate);
        assert_eq!(app.migrate_highlight(), Some(MigrateItem::Folder));
        app.highlight_migrate(MigrateItem::Service);
        assert_eq!(app.migrate_highlight(), Some(MigrateItem::Service));
        assert_eq!(app.menu.as_ref().unwrap().migrate, Some(1));
        app.highlight_migrate(MigrateItem::Folder);
        assert_eq!(app.migrate_highlight(), Some(MigrateItem::Folder));
        app.close_migrate();
        assert!(app.migrate_highlight().is_none());
        assert!(app.mode == Mode::Menu, "back on the menu it came from");
        assert_eq!(app.menu_highlight(), Some(MenuItem::Migrate));
        app.close_menu();
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_held_add_says_so_instead_of_loading_for_ever() {
        let (mut app, root) = held_app("held-add");
        app.remotes_state = RemoteState::Ready;
        app.open_add();
        app.set_add_filter("someone/");
        let status = app.add_status();
        assert_eq!(status.text, HELD);
        assert!(!status.busy && !status.error);
        assert!(app.lookup_due.is_none());
        assert!(!app.waiting(), "no lookup is coming");
        assert!(!app.drain());
        assert!(!app.waiting());
        // One that was running when work was held is left to land.
        app.lookup_running = Some("someone".into());
        assert!(app.add_status().busy);
        app.lookup_running = None;
        // Not held, it loads.
        app.work_held = false;
        app.set_add_filter("other/");
        let status = app.add_status();
        assert_eq!(status.text, "Loading github.com/other…");
        assert!(status.busy);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn held_work_still_opens_and_closes_what_a_person_looks_at() {
        let (mut app, root) = held_app("held-looks");
        app.enter_row();
        assert!(app.mode == Mode::Menu);
        app.close_menu();
        assert!(app.mode == Mode::List);
        app.begin_remove();
        assert!(matches!(app.mode, Mode::ConfirmRemove { .. }));
        app.run(Action::Cancel);
        assert!(app.mode == Mode::List);
        app.toggle_mark_of("tool");
        assert!(app.is_marked_local("tool"));
        app.clear_marks();
        app.toggle_sort();
        app.open_group_prompt();
        assert!(app.mode == Mode::Group);
        app.group_prompt.as_mut().unwrap().input = "Tools".into();
        app.accept_group();
        assert_eq!(app.installed[0].group, "Tools");
        assert_eq!(app.status, "tool is in Tools now.");
        app.toggle_group("Tools");
        assert_eq!(app.rows().len(), 1, "folded");
        app.open_settings(false);
        assert!(app.mode == Mode::Settings);
        app.close_settings();
        app.open_add();
        assert!(app.mode == Mode::Add);
        app.run(Action::Cancel);
        assert!(app.mode == Mode::List);
        assert!(
            !root.join("devassist.toml").exists(),
            "the settings file is not written"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A scratch folder that is deleted when the test ends, also when it
    /// panics. Git's read-only files go too.
    struct Temp(PathBuf);

    impl Temp {
        fn new(name: &str) -> Self {
            Self(scratch(name))
        }
    }

    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = gitops::remove_tree(&self.0);
        }
    }

    /// A file URL Git clones from, for a folder on this disk.
    fn file_url(path: &Path) -> String {
        let text = path.display().to_string().replace('\\', "/");
        if text.starts_with('/') {
            format!("file://{text}")
        } else {
            format!("file:///{text}")
        }
    }

    /// A bare repository with one commit, standing in for one on GitHub.
    fn bare_origin(root: &Path, name: &str) -> PathBuf {
        let work = root.join(format!("{name}-work"));
        std::fs::create_dir_all(&work).unwrap();
        git(&work, &["init", "-q", "-b", "main"]);
        std::fs::write(work.join("readme"), name).unwrap();
        git(&work, &["add", "readme"]);
        git(&work, &["commit", "-q", "-m", "one"]);
        let bare = root.join(format!("{name}.git"));
        git(
            root,
            &[
                "clone",
                "-q",
                "--bare",
                work.to_str().unwrap(),
                bare.to_str().unwrap(),
            ],
        );
        bare
    }

    /// Waits for the running task to end and its rows to be read.
    fn finish(app: &mut Repos) {
        let until = Instant::now() + Duration::from_secs(60);
        while app.busy || app.status_pending > 0 {
            assert!(Instant::now() < until, "the task did not finish");
            app.drain();
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn cloning_into_a_folder_from_add_is_one_step() {
        let temp = Temp::new("clone-from-add");
        let root = temp.0.clone();
        let settings = Settings {
            config_path: root.join("devassist.toml"),
            ..test_settings()
        };
        let mut app = Repos::empty(settings);
        app.remotes_state = RemoteState::Ready;
        let mut tool = remote("storytold", "tool");
        tool.clone_url = file_url(&bare_origin(&root, "tool"));
        let mut other = remote("storytold", "other");
        other.clone_url = file_url(&bare_origin(&root, "other"));
        app.remotes = vec![tool, other.clone()];
        app.open_add();
        app.add_selected = Some("storytold/tool".into());
        let code = root.join("code");

        // The highlighted one, nothing ticked.
        assert_eq!(app.clone_marked_into(&code.display().to_string()), Ok(()));
        // As after the question's Enter: the list, under the run's dialog.
        assert!(app.busy && app.mode == Mode::Progress, "the run is shown");
        assert!(app.prompt.is_none(), "the folder question never opened");
        assert_eq!(app.clone_dir, code, "the next clone is offered it");
        let saved = std::fs::read_to_string(root.join("devassist.toml")).unwrap();
        assert!(
            saved.contains(&format!("clone_dir = {}\n", code.display())),
            "{saved}"
        );
        finish(&mut app);
        assert!(!app.status_error, "{}", app.status);
        assert!(app.status.starts_with("Cloned tool into"), "{}", app.status);
        assert!(code.join("tool").join(".git").is_dir());
        assert!(
            app.checkouts
                .iter()
                .any(|path| paths::same_path(path, &code.join("tool")))
        );

        // The ticked ones, whatever is highlighted; the ticks go.
        app.open_add();
        app.add_selected = Some("storytold/tool".into());
        app.add_marked = vec![other];
        assert_eq!(app.clone_marked_into(&code.display().to_string()), Ok(()));
        assert!(app.add_marked.is_empty());
        finish(&mut app);
        assert!(
            app.status.starts_with("Cloned other into"),
            "{}",
            app.status
        );
        assert!(code.join("other").join(".git").is_dir());
    }

    #[test]
    fn a_bad_folder_leaves_add_as_it_was() {
        let temp = Temp::new("bad-add-folder");
        let root = temp.0.clone();
        let mut app = Repos::empty(test_settings());
        app.remotes_state = RemoteState::Ready;
        app.remotes = vec![remote("storytold", "tool"), remote("storytold", "web")];

        // Only from Add: another question stays as it is.
        app.add_selected = Some("storytold/tool".into());
        app.notice("before", false);
        let folder = root.display().to_string();
        assert_eq!(
            app.clone_marked_into(&folder),
            Err("Add is not open.".into())
        );
        assert!(app.mode == Mode::List && app.status == "before");
        app.open_import();
        assert_eq!(
            app.clone_marked_into(&folder),
            Err("Add is not open.".into())
        );
        assert!(app.mode == Mode::Path);
        assert!(matches!(
            app.prompt.as_ref().map(|prompt| &prompt.purpose),
            Some(Purpose::Import)
        ));
        assert!(!app.busy && app.queue.is_empty() && app.status == "before");
        app.close_path();

        app.open_add();
        app.add_selected = Some("storytold/tool".into());
        app.add_marked = vec![remote("storytold", "web")];
        let clone_dir = app.clone_dir.clone();
        let file = root.join("file.txt");
        std::fs::write(&file, "x").unwrap();
        let unchanged = |app: &Repos, what: &str| {
            assert!(app.mode == Mode::Add, "{what}: still Add");
            assert!(app.prompt.is_none(), "{what}: no question");
            assert_eq!(app.add_marked.len(), 1, "{what}: the tick stays");
            assert_eq!(
                app.add_selected.as_deref(),
                Some("storytold/tool"),
                "{what}"
            );
            assert_eq!(app.clone_dir, clone_dir, "{what}: the clone folder");
            assert_eq!(app.status, "before", "{what}: the status line");
            assert!(!app.busy && app.queue.is_empty(), "{what}: nothing runs");
        };

        // The question's own words.
        let file_text = file.display().to_string();
        assert_eq!(
            app.clone_marked_into(&file_text),
            Err(format!("{file_text} is a file, not a folder."))
        );
        unchanged(&app, "a file");
        let relative = app.clone_marked_into("dev").unwrap_err();
        assert!(
            relative.starts_with("Use a full path, such as "),
            "{relative}"
        );
        assert_eq!(Err(relative), pathprompt::resolve("dev"));
        unchanged(&app, "a relative path");
        assert_eq!(app.clone_marked_into("  "), Err("Type the folder.".into()));
        unchanged(&app, "nothing typed");

        // Add's own words, before the folder is looked at.
        app.installed.push(installed("storytold", "web"));
        assert_eq!(
            app.clone_marked_into(&folder),
            Err("Those repositories are on the list already.".into())
        );
        unchanged(&app, "ticked ones on the list");
        app.add_marked.clear();
        app.installed.push(installed("storytold", "tool"));
        assert_eq!(
            app.clone_marked_into(&folder),
            Err("storytold/tool is on the list already.".into())
        );
        app.add_selected = None;
        assert_eq!(
            app.clone_marked_into(&folder),
            Err("Select a repository to add.".into())
        );
        assert!(app.mode == Mode::Add && app.status == "before");

        // An empty list and a plain word: that account is listed, and
        // Add stays open. Held, so nobody asks GitHub.
        app.hold_work();
        app.add_filter = "someone".into();
        assert!(app.add_list().is_empty());
        assert_eq!(app.clone_marked_into(&folder), Ok(()));
        assert!(app.mode == Mode::Add);
        assert_eq!(app.add_filter, "someone/");
        assert_eq!(app.clone_dir, clone_dir);
        assert!(!app.busy && app.queue.is_empty());
    }

    #[test]
    fn move_lines_say_from_and_to_and_what_is_there_already() {
        let temp = Temp::new("move-lines");
        let root = temp.0.clone();
        let here = root.join("here");
        let there = root.join("there");
        let busy = root.join("busy");
        std::fs::create_dir_all(&there).unwrap();
        // Something called docs sits in busy already.
        std::fs::create_dir_all(busy.join("docs")).unwrap();
        let mut app = Repos::empty(test_settings());
        // api-copy is a second checkout in a folder called api.
        for (name, path) in [
            ("api", here.join("api")),
            ("docs", here.join("docs")),
            ("web", here.join("web")),
            ("api-copy", root.join("else").join("api")),
        ] {
            let mut repo = installed("acme", name);
            repo.folder = name.into();
            repo.path = path;
            std::fs::create_dir_all(&repo.path).unwrap();
            app.checkouts.push(repo.path.clone());
            app.installed.push(repo);
        }
        assert!(app.move_lines().is_empty(), "no question is open");
        assert_eq!(app.move_crosses_volumes(), None);
        app.selected = Some("api".into());
        app.marked = vec!["api".into(), "docs".into()];
        app.run_migrate(MigrateItem::Folder);
        assert!(app.mode == Mode::Path);
        let line =
            |name: &str, from: &Path, to: Option<PathBuf>, there: bool, taken: bool| MoveLine {
                name: name.into(),
                from: from.to_path_buf(),
                to,
                there,
                taken,
            };
        let api = here.join("api");
        let docs = here.join("docs");

        // It starts where the first one is: both are there already.
        assert_eq!(
            app.move_lines(),
            [
                line("api", &api, Some(api.clone()), true, false),
                line("docs", &docs, Some(docs.clone()), true, false),
            ]
        );
        assert_eq!(app.move_crosses_volumes(), Some(false), "nothing moves");
        app.set_path_input(&there.display().to_string());
        assert_eq!(
            app.move_lines(),
            [
                line("api", &api, Some(there.join("api")), false, false),
                line("docs", &docs, Some(there.join("docs")), false, false),
            ]
        );
        assert_eq!(app.move_crosses_volumes(), Some(false));
        // A folder that is not there yet is made by the move.
        let later = root.join("later");
        app.set_path_input(&later.display().to_string());
        assert_eq!(app.move_lines()[0].to, Some(later.join("api")));
        assert_eq!(app.move_crosses_volumes(), Some(false));

        // Refused: something is at the target already.
        app.set_path_input(&busy.display().to_string());
        assert_eq!(
            app.move_lines(),
            [
                line("api", &api, Some(busy.join("api")), false, false),
                line("docs", &docs, Some(busy.join("docs")), false, true),
            ]
        );
        // Refused: the target is inside the checkout itself.
        app.set_path_input(&api.display().to_string());
        assert_eq!(
            app.move_lines(),
            [
                line("api", &api, Some(api.join("api")), false, true),
                line("docs", &docs, Some(api.join("docs")), false, false),
            ]
        );

        // Not a usable folder: nowhere to go yet.
        for bad in ["", "dev"] {
            app.set_path_input(bad);
            assert_eq!(
                app.move_lines(),
                [
                    line("api", &api, None, false, false),
                    line("docs", &docs, None, false, false)
                ],
                "{bad:?}"
            );
            assert_eq!(app.move_crosses_volumes(), None, "{bad:?}");
        }

        // The question's folders, and the text stays.
        let typed = format!("{}{}th", root.display(), std::path::MAIN_SEPARATOR);
        app.set_path_input(&typed);
        assert_eq!(app.path_suggestions(), [there.display().to_string()]);
        assert_eq!(app.prompt.as_ref().unwrap().input, typed);
        app.close_path();
        assert!(app.path_suggestions().is_empty());

        // Refused: an earlier one of the same move goes to the same place.
        let copy = root.join("else").join("api");
        app.marked = vec!["api".into(), "api-copy".into()];
        app.run_migrate(MigrateItem::Folder);
        app.set_path_input(&there.display().to_string());
        assert_eq!(
            app.move_lines(),
            [
                line("api", &api, Some(there.join("api")), false, false),
                line("api-copy", &copy, Some(there.join("api")), false, true),
            ]
        );
    }

    #[test]
    fn a_move_that_leaves_the_old_folder_says_so_and_stays_on_screen() {
        let temp = Temp::new("move-left");
        let root = temp.0.clone();
        let old = root.join("here").join("api");
        std::fs::create_dir_all(&old).unwrap();
        std::fs::write(old.join("readme"), "api").unwrap();
        let there = root.join("there");
        let settings = Settings {
            config_path: root.join("devassist.toml"),
            ..test_settings()
        };
        let mut app = Repos::empty(settings);
        let mut repo = installed("acme", "api");
        repo.path = old.clone();
        app.checkouts.push(old.clone());
        app.installed.push(repo);
        gitops::seams::as_if_another_drive(&old);
        gitops::seams::refuse(&old);

        app.move_checkouts(vec![("api".into(), old.clone())], there.clone());
        finish(&mut app);
        let words = format!(
            "Moved api to {}. The old folder {} could not be deleted: refused by the test.",
            there.display(),
            old.display()
        );
        assert_eq!(app.status, words);
        assert!(app.status_error, "it is said as a fault");
        let job = app.job.as_ref().unwrap();
        assert_eq!(job.result, Some(Err(words)));
        assert!(app.job_close_at.is_none(), "the dialog waits to be closed");
        // The copy is complete: it is the repository now.
        assert!(app.checkouts.contains(&there.join("api")));
        assert!(!app.checkouts.contains(&old));
        assert!(there.join("api").join("readme").is_file());
    }

    /// A checkout `name` at `root/here/name` with a file in it, put on the
    /// list of `app`, and copied when it moves, as onto another drive.
    /// Where it is comes back.
    fn far_checkout(app: &mut Repos, root: &Path, name: &str) -> PathBuf {
        let old = root.join("here").join(name);
        std::fs::create_dir_all(&old).unwrap();
        std::fs::write(old.join("readme"), name).unwrap();
        let mut repo = installed("acme", name);
        repo.path = old.clone();
        app.checkouts.push(old.clone());
        app.installed.push(repo);
        gitops::seams::as_if_another_drive(&old);
        old
    }

    /// The note each task of the run on screen ended with.
    fn notes(app: &Repos) -> Vec<String> {
        let job = app.job.as_ref().unwrap();
        job.items.iter().map(|item| item.note.clone()).collect()
    }

    #[test]
    fn what_a_move_left_reads_the_same_in_each_case() {
        let temp = Temp::new("move-left-words");
        let root = temp.0.clone();
        let session = |root: &Path| {
            Repos::empty(Settings {
                config_path: root.join("devassist.toml"),
                ..test_settings()
            })
        };
        let refused = "refused by the test";

        // Nothing is left: the copy is complete, the original deleted.
        let case = root.join("neither");
        let mut app = session(&case);
        let api = far_checkout(&mut app, &case, "api");
        let there = case.join("there");
        app.move_checkouts(vec![("api".into(), api)], there.clone());
        finish(&mut app);
        assert_eq!(app.status, format!("Moved api to {}.", there.display()));
        assert!(!app.status_error);
        assert_eq!(notes(&app), ["moved"]);

        // The original is left: the copy is the checkout.
        let case = root.join("original");
        let mut app = session(&case);
        let api = far_checkout(&mut app, &case, "api");
        gitops::seams::refuse(&api);
        let there = case.join("there");
        app.move_checkouts(vec![("api".into(), api.clone())], there.clone());
        finish(&mut app);
        let original = format!(
            "The old folder {} could not be deleted: {refused}.",
            api.display()
        );
        assert_eq!(
            app.status,
            format!("Moved api to {}. {original}", there.display())
        );
        assert!(app.status_error);
        assert_eq!(notes(&app), ["moved, the old folder stayed"]);
        assert!(first_lines(&app).contains(&original));

        // A partial copy is left: the copy failed and could not be removed.
        let case = root.join("partial");
        let mut app = session(&case);
        let web = far_checkout(&mut app, &case, "web");
        gitops::seams::refuse(&web.join("readme"));
        let there = case.join("there");
        gitops::seams::refuse(&there.join("web"));
        app.move_checkouts(vec![("web".into(), web.clone())], there.clone());
        finish(&mut app);
        let partial = format!(
            "The partial copy at {} could not be removed: {refused}.",
            there.join("web").display()
        );
        let failed = format!(
            "could not copy to {}: {}: {refused}. {partial}",
            there.join("web").display(),
            web.join("readme").display()
        );
        assert_eq!(app.status, format!("Moved 0, 1 failed: web. {partial}"));
        assert!(app.status_error);
        assert_eq!(notes(&app), [failed]);

        // Both, of two checkouts in one move.
        let case = root.join("both");
        let mut app = session(&case);
        let api = far_checkout(&mut app, &case, "api");
        gitops::seams::refuse(&api);
        let web = far_checkout(&mut app, &case, "web");
        gitops::seams::refuse(&web.join("readme"));
        let there = case.join("there");
        gitops::seams::refuse(&there.join("web"));
        let repos = vec![("api".into(), api.clone()), ("web".into(), web.clone())];
        app.move_checkouts(repos, there.clone());
        finish(&mut app);
        let original = format!(
            "The old folder {} could not be deleted: {refused}.",
            api.display()
        );
        let partial = format!(
            "The partial copy at {} could not be removed: {refused}.",
            there.join("web").display()
        );
        let failed = format!(
            "could not copy to {}: {}: {refused}. {partial}",
            there.join("web").display(),
            web.join("readme").display()
        );
        assert_eq!(
            app.status,
            format!("Moved 1, 1 failed: web. {original} {partial}")
        );
        assert_eq!(
            notes(&app),
            ["moved, the old folder stayed".to_string(), failed]
        );

        // The forks folder's copy is complete, its original is left.
        let case = root.join("forks-original");
        let (mut app, api) = api_with_forks(&case);
        let from = case.join("here").join("api-fork");
        gitops::seams::as_if_another_drive(&from);
        gitops::seams::refuse(&from);
        let there = case.join("there");
        app.move_checkouts(vec![("api".into(), api)], there.clone());
        finish(&mut app);
        let original = format!(
            "The old folder {} could not be deleted: {refused}.",
            from.display()
        );
        assert_eq!(
            app.status,
            format!("Moved api to {}. {original}", there.display())
        );
        assert_eq!(notes(&app), ["moved"]);
        assert!(first_lines(&app).contains(&original));

        // The forks folder's copy failed, and its partial copy is left.
        let case = root.join("forks-partial");
        let (mut app, api) = api_with_forks(&case);
        let from = case.join("here").join("api-fork");
        let there = case.join("there");
        let to = there.join("api-fork");
        gitops::seams::as_if_another_drive(&from);
        gitops::seams::refuse(&from.join("bob"));
        gitops::seams::refuse(&to);
        app.move_checkouts(vec![("api".into(), api)], there.clone());
        finish(&mut app);
        let stayed = format!(
            "The forks folder of api stayed at {}: could not copy to {}: {}: {refused}. The \
             partial copy at {} could not be removed: {refused}.",
            from.display(),
            to.display(),
            from.join("bob").display(),
            to.display()
        );
        assert_eq!(
            app.status,
            format!("Moved api to {}. {stayed}", there.display())
        );
        assert_eq!(notes(&app), ["moved, its forks folder stayed"]);
    }

    /// A session with one checkout, api, at `root/here/api`, a file in it,
    /// and a forks collection beside it with a file of its own; its
    /// settings are kept in `root`. Where api is comes back with it.
    fn api_with_forks(root: &Path) -> (Repos, PathBuf) {
        let old = root.join("here").join("api");
        std::fs::create_dir_all(&old).unwrap();
        std::fs::write(old.join("readme"), "api").unwrap();
        let forks = root.join("here").join("api-fork");
        testing::mark_forks_collection(&forks, "acme/api");
        std::fs::write(forks.join("bob"), "bob").unwrap();
        let settings = Settings {
            config_path: root.join("devassist.toml"),
            ..test_settings()
        };
        let mut app = Repos::empty(settings);
        let mut repo = installed("acme", "api");
        repo.path = old.clone();
        app.checkouts.push(old.clone());
        app.installed.push(repo);
        (app, old)
    }

    /// The lines the progress dialog shows for its first task.
    fn first_lines(app: &Repos) -> Vec<String> {
        app.job.as_ref().unwrap().items[0]
            .output
            .iter()
            .cloned()
            .collect()
    }

    #[test]
    fn a_move_takes_the_forks_folder_along_and_says_so_in_a_line() {
        let temp = Temp::new("move-forks");
        let root = temp.0.clone();
        let (mut app, old) = api_with_forks(&root);
        let there = root.join("there");
        app.move_checkouts(vec![("api".into(), old.clone())], there.clone());
        finish(&mut app);
        assert_eq!(app.status, format!("Moved api to {}.", there.display()));
        assert!(!app.status_error);
        let went = format!(
            "Its forks folder went along to {}.",
            there.join("api-fork").display()
        );
        assert!(first_lines(&app).contains(&went), "{:?}", first_lines(&app));
        assert!(there.join("api-fork").join("bob").is_file());
        assert!(!root.join("here").join("api-fork").exists());
        assert!(app.checkouts.contains(&there.join("api")));
    }

    /// Drains `app` until its open overview of the forks is read.
    fn forks_read(app: &mut Repos) {
        let until = Instant::now() + Duration::from_secs(60);
        while app.forks.as_ref().is_some_and(|view| view.loading) {
            assert!(Instant::now() < until, "the forks were not read");
            app.drain();
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// `api_with_forks` whose collection is a real one, as `save_forks`
    /// leaves it, with bob's fork named in it (nothing is fetched).
    fn api_with_read_forks(root: &Path) -> (Repos, PathBuf) {
        let (app, old) = api_with_forks(root);
        let forks = root.join("here").join("api-fork");
        std::fs::remove_dir_all(forks.join(".git")).unwrap();
        git(&forks, &["init", "-q"]);
        git(&forks, &["config", "devassist.forksof", "acme/api"]);
        let bob = root.join("bob");
        git(&forks, &["remote", "add", "bob", bob.to_str().unwrap()]);
        (app, old)
    }

    fn owners(app: &Repos) -> Vec<String> {
        let view = app.forks.as_ref().expect("the overview is open");
        view.forks.iter().map(|fork| fork.owner.clone()).collect()
    }

    #[test]
    fn an_open_overview_of_the_forks_follows_its_repository_when_it_moves() {
        let temp = Temp::new("move-open-forks");
        let root = temp.0.clone();
        let (mut app, old) = api_with_read_forks(&root);
        app.selected = Some("api".into());
        app.open_forks_plain();
        forks_read(&mut app);
        assert_eq!(owners(&app), ["bob"]);
        let there = root.join("there");
        app.move_checkouts(vec![("api".into(), old)], there.clone());
        finish(&mut app);
        forks_read(&mut app);
        let view = app.forks.as_ref().unwrap();
        assert_eq!(view.path, there.join("api"));
        assert_eq!(view.dest, there.join("api-fork"));
        assert_eq!(view.error, None);
        assert_eq!(owners(&app), ["bob"]);
        // Read again, it reads the new place.
        app.load_forks();
        forks_read(&mut app);
        assert_eq!(app.forks.as_ref().unwrap().error, None);
        assert_eq!(owners(&app), ["bob"]);

        // A forks folder that stays: the overview names where it stayed,
        // and its rows go with the read that fails at the new place.
        let case = root.join("stays");
        let (mut app, old) = api_with_read_forks(&case);
        let there = case.join("there");
        std::fs::create_dir_all(there.join("api-fork")).unwrap();
        app.selected = Some("api".into());
        app.open_forks_plain();
        forks_read(&mut app);
        assert_eq!(owners(&app), ["bob"]);
        app.move_checkouts(vec![("api".into(), old)], there.clone());
        finish(&mut app);
        forks_read(&mut app);
        let view = app.forks.as_ref().unwrap();
        assert_eq!(view.path, there.join("api"));
        assert_eq!(view.dest, case.join("here").join("api-fork"));
        assert!(view.error.is_some());
        assert!(owners(&app).is_empty(), "stale rows stayed");
    }

    #[test]
    fn a_read_of_the_forks_that_fails_takes_the_old_rows_away() {
        let mut app = grouped_app();
        let list = gitops::ForkList {
            original: "acme/api".into(),
            dest: PathBuf::from("api-fork"),
            forks: vec![a_fork("bob", 3, 1, true, false)],
            ..gitops::ForkList::default()
        };
        testing::open_forks_of(&mut app, "api", list);
        assert_eq!(owners(&app), ["bob"]);
        let generation = app.forks_generation;
        app.on_msg(Msg::Forks {
            generation,
            result: Err("The forks are not cloned yet.".into()),
        });
        let view = app.forks.as_ref().unwrap();
        assert!(view.forks.is_empty(), "stale rows stayed");
        assert!(view.rows().is_empty());
        assert_eq!(view.error.as_deref(), Some("The forks are not cloned yet."));
        assert!(!view.loading);
    }

    #[test]
    fn a_forks_folder_that_cannot_follow_is_left_behind_and_the_move_stands() {
        let temp = Temp::new("move-forks-stay");
        let root = temp.0.clone();
        let (mut app, old) = api_with_forks(&root);
        let there = root.join("there");
        std::fs::create_dir_all(there.join("api-fork")).unwrap();
        app.move_checkouts(vec![("api".into(), old.clone())], there.clone());
        finish(&mut app);
        let from = root.join("here").join("api-fork");
        let to = there.join("api-fork");
        let words = format!(
            "Moved api to {}. The forks folder of api stayed at {}: something is at {} already.",
            there.display(),
            from.display(),
            to.display()
        );
        assert_eq!(app.status, words);
        assert!(app.status_error, "it is said as a fault");
        assert_eq!(app.job.as_ref().unwrap().result, Some(Err(words)));
        assert!(app.job_close_at.is_none(), "the dialog waits to be closed");
        let early = format!(
            "The forks folder of api cannot follow: something is at {} already.",
            to.display()
        );
        assert!(
            first_lines(&app).contains(&early),
            "{:?}",
            first_lines(&app)
        );
        // The checkout moved all the same; its forks folder is whole.
        assert!(app.checkouts.contains(&there.join("api")));
        assert!(there.join("api").join("readme").is_file());
        assert!(from.join("bob").is_file());

        // Cancelled after the checkout moved: the forks folder stays, and
        // the run says so as it ends.
        let (mut app, old) = api_with_forks(&root.join("again"));
        let from = root.join("again").join("here").join("api-fork");
        gitops::seams::cancel_within(&from);
        let there = root.join("again").join("there");
        app.move_checkouts(vec![("api".into(), old)], there.clone());
        finish(&mut app);
        let stayed = format!(
            "The forks folder of api stayed at {}: cancelled.",
            from.display()
        );
        // The cancel stopped the forks folder: the run ends as cancelled,
        // and says what stays.
        assert_eq!(
            app.job.as_ref().unwrap().result,
            Some(Err(cancelled_leaving(std::slice::from_ref(&stayed))))
        );
        assert!(!app.job_whole);
        assert!(first_lines(&app).contains(&stayed));
        assert!(from.join("bob").is_file() && !there.join("api-fork").exists());
        assert_eq!(
            said_with_a_cancel_up(&app),
            (format!("Cancelled. {stayed}"), true)
        );
    }

    #[test]
    fn the_move_question_names_the_forks_folders_that_cannot_follow() {
        let temp = Temp::new("move-forks-blocked");
        let root = temp.0.clone();
        let (mut app, old) = api_with_forks(&root);
        let mut web = installed("acme", "web");
        web.folder = "web".into();
        web.path = root.join("here").join("web");
        std::fs::create_dir_all(&web.path).unwrap();
        app.checkouts.push(web.path.clone());
        app.installed.push(web);
        app.installed[0].folder = "api".into();
        let blocked = |app: &Repos| -> Vec<String> {
            let lines = app.move_lines();
            app.move_forks_blocked(&lines)
                .into_iter()
                .map(|blocked| blocked.name)
                .collect()
        };
        assert!(blocked(&app).is_empty(), "no question is open");
        app.marked = vec!["api".into(), "web".into()];
        app.run_migrate(MigrateItem::Folder);
        let there = root.join("there");
        app.set_path_input(&there.display().to_string());
        assert!(blocked(&app).is_empty(), "nothing is at the target");
        // Something at api's target: api's forks cannot follow. web has no
        // forks folder, whatever is at its target.
        std::fs::create_dir_all(there.join("api-fork")).unwrap();
        std::fs::create_dir_all(there.join("web-fork")).unwrap();
        assert_eq!(blocked(&app), ["api"]);
        // A checkout that does not move takes nothing along.
        app.set_path_input(&old.parent().unwrap().display().to_string());
        assert!(blocked(&app).is_empty());
        // Held, nothing is read and nothing is said.
        app.hold_work();
        app.set_path_input(&there.display().to_string());
        assert!(blocked(&app).is_empty());
    }

    #[test]
    fn a_forks_folder_whose_configuration_cannot_be_read_is_named_and_stays() {
        let temp = Temp::new("move-forks-unread");
        let root = temp.0.clone();
        let (mut app, old) = api_with_forks(&root);
        app.installed[0].folder = "api".into();
        let from = root.join("here").join("api-fork");
        std::fs::remove_file(from.join(".git").join("config")).unwrap();
        let gitops::ForksFolder::CannotTell(_, why) = gitops::forks_collection(&old) else {
            panic!("it can be told");
        };
        let clause = format!("its Git configuration could not be read ({why})");
        // The question names it, with the reason.
        let there = root.join("there");
        app.marked = vec!["api".into()];
        app.run_migrate(MigrateItem::Folder);
        app.set_path_input(&there.display().to_string());
        let lines = app.move_lines();
        assert_eq!(
            app.move_forks_blocked(&lines),
            [ForksBlocked {
                name: "api".into(),
                why: clause.clone()
            }]
        );
        app.close_path();
        // The run moves the checkout, leaves the folder and says so.
        app.move_checkouts(vec![("api".into(), old)], there.clone());
        finish(&mut app);
        let stayed = format!(
            "The forks folder of api stayed at {}: {clause}.",
            from.display()
        );
        assert_eq!(
            app.status,
            format!("Moved api to {}. {stayed}", there.display())
        );
        assert!(app.status_error);
        assert!(app.job_close_at.is_none(), "the dialog waits to be closed");
        let early = format!("The forks folder of api cannot follow: {clause}.");
        assert!(
            first_lines(&app).contains(&early),
            "{:?}",
            first_lines(&app)
        );
        assert!(from.join("bob").is_file() && from.join(".git").is_dir());
        assert!(!there.join("api-fork").exists());
    }

    #[test]
    fn a_forks_target_another_row_of_the_move_goes_to_is_blocked() {
        let temp = Temp::new("move-forks-row");
        let root = temp.0.clone();
        let (mut app, _) = api_with_forks(&root);
        app.installed[0].folder = "api".into();
        // A repository of its own called api-fork, elsewhere, moves along.
        let mut other = installed("acme", "api-fork");
        other.folder = "api-fork".into();
        other.path = root.join("else").join("api-fork");
        std::fs::create_dir_all(&other.path).unwrap();
        app.checkouts.push(other.path.clone());
        app.installed.push(other);
        app.marked = vec!["api".into(), "api-fork".into()];
        app.run_migrate(MigrateItem::Folder);
        app.set_path_input(&root.join("there").display().to_string());
        let lines = app.move_lines();
        assert!(lines.iter().all(|line| !line.taken), "{lines:?}");
        assert_eq!(
            app.move_forks_blocked(&lines),
            [ForksBlocked {
                name: "api".into(),
                why: format!(
                    "another repository of this move goes to {}",
                    root.join("there").join("api-fork").display()
                ),
            }]
        );
    }

    #[test]
    fn a_folder_only_named_like_a_forks_folder_stays_untouched_by_a_move() {
        let temp = Temp::new("move-forks-name");
        let root = temp.0.clone();
        let (mut app, old) = api_with_forks(&root);
        app.installed[0].folder = "api".into();
        // Not a collection: the marker is gone; the folder is a clone of
        // someone's own with a configuration of its own.
        let beside = root.join("here").join("api-fork");
        std::fs::write(
            beside.join(".git").join("config"),
            "[core]\n\tbare = false\n",
        )
        .unwrap();
        let config = std::fs::read(beside.join(".git").join("config")).unwrap();
        let there = root.join("there");
        std::fs::create_dir_all(there.join("api-fork")).unwrap();
        app.marked = vec!["api".into()];
        app.run_migrate(MigrateItem::Folder);
        app.set_path_input(&there.display().to_string());
        assert!(app.move_forks_blocked(&app.move_lines()).is_empty());
        app.close_path();
        app.move_checkouts(vec![("api".into(), old.clone())], there.clone());
        finish(&mut app);
        assert_eq!(app.status, format!("Moved api to {}.", there.display()));
        assert!(!app.status_error);
        let lines = first_lines(&app);
        assert!(
            lines.iter().all(|line| !line.contains("api-fork")),
            "{lines:?}"
        );
        assert_eq!(
            std::fs::read(beside.join(".git").join("config")).unwrap(),
            config
        );
        assert_eq!(std::fs::read(beside.join("bob")).unwrap(), b"bob");

        // A listed repository is moved only as itself, marked or not: api's
        // move leaves the listed api-fork where it is.
        let (mut app, old) = api_with_forks(&root.join("listed"));
        let listed = root.join("listed").join("here").join("api-fork");
        let mut repo = installed("acme", "api-fork");
        repo.folder = "api-fork".into();
        repo.path = listed.clone();
        app.checkouts.push(listed.clone());
        app.installed.push(repo);
        app.marked = vec!["api".into()];
        app.run_migrate(MigrateItem::Folder);
        let there = root.join("listed").join("there");
        std::fs::create_dir_all(there.join("api-fork")).unwrap();
        app.set_path_input(&there.display().to_string());
        assert!(app.move_forks_blocked(&app.move_lines()).is_empty());
        app.close_path();
        std::fs::remove_dir_all(there.join("api-fork")).unwrap();
        app.move_checkouts(vec![("api".into(), old)], there.clone());
        finish(&mut app);
        assert_eq!(app.status, format!("Moved api to {}.", there.display()));
        assert!(listed.join("bob").is_file() && !there.join("api-fork").exists());
        assert!(
            first_lines(&app)
                .iter()
                .all(|line| !line.contains("api-fork"))
        );
    }

    /// The dialogs' checks of a held session look at no folder; live, the
    /// same checks do, and are counted.
    #[cfg(feature = "testing")]
    #[test]
    fn a_held_session_checks_its_dialogs_by_the_text_alone() {
        let reads = crate::sys::disk_reads_here;
        // A full path that is nowhere: live, nothing is pushed to it.
        let folder = std::env::temp_dir()
            .join(format!("devassist-nowhere-{}", std::process::id()))
            .display()
            .to_string();
        let walk = |app: &mut Repos| {
            app.selected = Some("api".into());
            app.enter_row();
            assert!(app.menu.is_some());
            app.close_menu();
            app.run_migrate(MigrateItem::Service);
            app.set_service_input(&folder);
            let facts = app.service_facts();
            assert!(
                facts[3].words.contains("the remote mirror"),
                "{}",
                facts[3].words
            );
            app.accept_service();
            app.close_service();
            app.open_import();
            app.set_path_input(&folder);
            app.run(Action::Confirm);
            app.close_path();
            app.run_migrate(MigrateItem::Folder);
            app.set_path_input(&folder);
            let _ = app.move_forks_blocked(&app.move_lines());
            app.run(Action::Confirm);
            app.close_path();
            app.remotes_state = RemoteState::Ready;
            app.remotes = vec![remote("storytold", "tool")];
            app.open_add();
            app.add_selected = Some("storytold/tool".into());
            let _ = app.clone_marked_into(&folder);
        };
        let mut held = grouped_app();
        held.hold_work();
        let before = reads();
        walk(&mut held);
        assert_eq!(reads(), before, "the held session looked at the disk");
        assert_eq!(held.status, HELD);
        assert!(held.queue.is_empty() && !held.busy);

        // Live, the facts still read nothing; the other checks look.
        let mut live = grouped_app();
        testing::hold_github(&mut live);
        live.run_migrate(MigrateItem::Service);
        live.set_service_input(&folder);
        let before = reads();
        let _ = live.service_facts();
        assert_eq!(reads(), before, "the facts looked at the disk");
        live.accept_service();
        assert!(reads() > before, "Push did not look");
        live.close_service();
        let before = reads();
        live.selected = Some("api".into());
        live.enter_row();
        assert!(reads() > before, "the menu did not look for the forks");
    }

    fn a_fork(
        owner: &str,
        branches: u32,
        pulls: u32,
        folder: bool,
        gone: bool,
    ) -> gitops::ForkInfo {
        gitops::ForkInfo {
            owner: owner.into(),
            name: "api".into(),
            branches,
            pulls,
            ahead: Some(2),
            date: 1_795_392_000,
            folder,
            gone,
        }
    }

    /// An open overview of these forks of acme/api.
    fn fork_view(forks: Vec<gitops::ForkInfo>) -> ForksView {
        ForksView {
            repo: "api".into(),
            path: PathBuf::from("api"),
            original: "acme/api".into(),
            dest: PathBuf::from("api-fork"),
            forks,
            loading: false,
            error: None,
            selected: None,
            scroll: 0,
            sort: ForkSort::Changed,
            filter: String::new(),
            filtering: false,
            changed_only: false,
            base: None,
            fetched: None,
            seen: 0,
        }
    }

    #[test]
    fn the_overview_counts_every_fork_and_sums_them_up() {
        let mut view = fork_view(vec![
            a_fork("amy", 4, 1, true, false),
            a_fork("bob", 1, 0, false, false),
            a_fork("cy", 2, 3, false, true),
        ]);
        assert_eq!(
            view.counts(),
            ForkCounts {
                all: 3,
                shown: 3,
                changed: 1,
                gone: 1,
                branches: 7,
                pulls: 4,
            }
        );
        let sentence = "3 forks. 1 has changes and a folder. 1 is gone from GitHub. 7 branches and 4 pull requests are saved.";
        assert_eq!(view.summary(), sentence);
        // The filter changes what is shown, not what there is.
        view.filter = "amy".into();
        assert_eq!(view.counts().shown, 1);
        assert_eq!(view.counts().all, 3);
        assert_eq!(view.summary(), sentence);
        assert_eq!(fork_view(Vec::new()).summary(), "No forks.");
    }

    #[test]
    fn the_empty_message_says_why_nothing_shows() {
        let mut view = fork_view(Vec::new());
        view.loading = true;
        view.error = Some("broken".into());
        assert_eq!(view.empty_message().as_deref(), Some("Reading the forks…"));
        view.loading = false;
        assert_eq!(
            view.empty_message().as_deref(),
            Some("The forks could not be read. r tries again.")
        );
        view.error = None;
        assert_eq!(
            view.empty_message().as_deref(),
            Some("No fork is in the folder yet. u fetches them.")
        );
        view.forks = vec![a_fork("bob", 1, 0, false, false)];
        assert_eq!(view.empty_message(), None, "a fork shows");
        // Shown forks win over a read that is running again.
        view.loading = true;
        assert_eq!(view.empty_message(), None);
        view.loading = false;
        view.changed_only = true;
        assert_eq!(
            view.empty_message().as_deref(),
            Some("No fork matches. esc clears the filter, c shows the forks without changes.")
        );
        view.changed_only = false;
        view.filter = "nobody".into();
        assert_eq!(
            view.empty_message().as_deref(),
            Some("No fork matches. esc clears the filter, c shows the forks without changes.")
        );
    }

    #[test]
    fn the_fork_filter_is_set_and_cleared_through_methods() {
        let mut app = grouped_app();
        // With no overview open, nothing happens.
        app.set_fork_filter("cy");
        app.clear_fork_filter();
        app.set_fork_sort(ForkSort::Name);
        app.set_fork_changed_only(true);
        assert!(app.forks.is_none());

        let mut view = fork_view(vec![
            a_fork("bob", 1, 0, true, false),
            a_fork("cy", 1, 0, false, false),
        ]);
        view.selected = Some("bob".into());
        view.scroll = 5;
        view.filtering = true;
        app.forks = Some(view);
        fn open(app: &Repos) -> &ForksView {
            app.forks.as_ref().unwrap()
        }
        app.set_fork_filter("cy");
        assert_eq!(open(&app).filter, "cy");
        assert_eq!(open(&app).scroll, 0, "the list starts at the top");
        assert!(open(&app).filtering, "the typing goes on");
        // The highlighted fork is filtered out: the first one shown is it.
        assert_eq!(open(&app).chosen().unwrap().owner, "cy");
        // The same text changes nothing.
        app.forks.as_mut().unwrap().scroll = 3;
        app.set_fork_filter("cy");
        assert_eq!(open(&app).scroll, 3);
        app.clear_fork_filter();
        assert_eq!(open(&app).filter, "");
        assert!(!open(&app).filtering);
        assert_eq!(open(&app).scroll, 0);

        app.forks.as_mut().unwrap().scroll = 3;
        app.set_fork_sort(ForkSort::Changed);
        assert_eq!(open(&app).scroll, 3, "the sort it has already");
        app.set_fork_sort(ForkSort::Name);
        assert_eq!(open(&app).sort, ForkSort::Name);
        assert_eq!(open(&app).scroll, 0);
        app.forks.as_mut().unwrap().scroll = 3;
        app.set_fork_changed_only(false);
        assert_eq!(open(&app).scroll, 3, "all are shown already");
        app.set_fork_changed_only(true);
        assert!(open(&app).changed_only);
        assert_eq!(open(&app).scroll, 0);
        // The cycling and the toggling neighbours do the same.
        app.cycle_fork_sort();
        assert_eq!(open(&app).sort, ForkSort::Changed);
        app.toggle_fork_changed_only();
        assert!(!open(&app).changed_only);
    }

    #[test]
    fn the_sums_of_the_overview_stop_at_the_largest_number_instead_of_overflowing() {
        let mut huge = a_fork("bob", u32::MAX, u32::MAX, true, false);
        huge.ahead = Some(u32::MAX);
        let cy = gitops::ForkInfo {
            owner: "cy".into(),
            ..huge.clone()
        };
        let view = fork_view(vec![huge, cy]);
        let counts = view.counts();
        assert_eq!((counts.branches, counts.pulls), (u32::MAX, u32::MAX));
        assert!(view.summary().contains(&u32::MAX.to_string()));
    }

    #[test]
    fn the_forks_overview_hears_what_the_core_said_since_the_person_last_looked() {
        let mut app = grouped_app();
        app.notice("Said before the forks opened.", false);
        assert_eq!(app.fork_notice(), None, "no overview, nothing to hear");
        let mut view = fork_view(vec![
            a_fork("bob", 1, 0, true, false),
            a_fork("cy", 1, 0, false, false),
            a_fork("dee", 1, 0, false, true),
        ]);
        view.seen = app.status_stamp();
        app.forks = Some(view);
        assert_eq!(app.fork_notice(), None, "what was said before is old");

        // A refusal is heard, in the danger colour, until the highlight moves.
        app.pick_fork("cy");
        app.open_fork_folder();
        assert_eq!(
            app.fork_notice(),
            Some((
                "cy has no commits of its own, so it has no folder. g opens it on GitHub.",
                true
            ))
        );
        app.move_fork(1);
        assert_eq!(app.fork_notice(), None, "the highlight moved");
        app.open_fork_on_github();
        assert_eq!(
            app.fork_notice(),
            Some(("dee/api is no longer on GitHub.", true))
        );

        // The filter, the sort and the segment each make it old; the same
        // filter, sort or segment again changes nothing, and so does not.
        app.set_fork_filter("e");
        assert_eq!(app.fork_notice(), None, "the filter changed");
        app.notice("Plain news.", false);
        assert_eq!(app.fork_notice(), Some(("Plain news.", false)));
        app.set_fork_filter("e");
        assert_eq!(app.fork_notice(), Some(("Plain news.", false)));
        app.set_fork_sort(ForkSort::Name);
        assert_eq!(app.fork_notice(), None, "the sort changed");
        app.notice("Plain news.", false);
        app.set_fork_sort(ForkSort::Name);
        assert_eq!(
            app.fork_notice(),
            Some(("Plain news.", false)),
            "the same words said again are news again"
        );
        app.cycle_fork_sort();
        assert_eq!(app.fork_notice(), None);
        app.notice("Plain news.", false);
        app.set_fork_changed_only(false);
        assert!(app.fork_notice().is_some());
        app.set_fork_changed_only(true);
        assert_eq!(app.fork_notice(), None, "the segment changed");
        app.notice("Plain news.", false);
        app.toggle_fork_changed_only();
        assert_eq!(app.fork_notice(), None);
        app.notice("Plain news.", false);
        app.close_forks();
        assert_eq!(app.fork_notice(), None, "no overview, nothing to hear");
        let before = app.status_stamp();
        app.notice("Plain news.", false);
        assert_eq!(app.status_stamp(), before + 1, "every saying counts");
    }

    #[test]
    fn a_forks_menu_offers_its_rows_buttons_and_closes_without_acting() {
        use crate::repos::forks::ForkMenuLine::{OpenFolder, OpenOnGithub};
        let mut app = grouped_app();
        // Nothing to open while no overview is open.
        app.open_fork_menu("bob");
        assert!(app.mode == Mode::List && app.fork_menu().is_none());
        let mut eve = a_fork("eve", 1, 0, true, true);
        eve.ahead = Some(1);
        app.forks = Some(fork_view(vec![
            a_fork("bob", 1, 0, true, false),
            a_fork("cy", 1, 0, false, false),
            a_fork("dee", 1, 0, false, true),
            eve,
        ]));
        let chosen = |app: &Repos| {
            app.forks
                .as_ref()
                .unwrap()
                .chosen()
                .map(|fork| fork.owner.clone())
        };
        let view = |fork: &str, lines: Vec<ForkMenuLine>| ForkMenuView {
            fork: fork.into(),
            lines,
        };
        // With a folder on GitHub: both, the first highlighted; the fork is
        // highlighted, as its row's button does.
        app.open_fork_menu("bob");
        assert!(app.mode == Mode::ForkMenu);
        assert_eq!(
            app.fork_menu(),
            Some(view("bob", vec![OpenFolder, OpenOnGithub]))
        );
        assert_eq!(app.fork_menu_highlight(), Some(OpenFolder));
        app.highlight_fork_menu(OpenOnGithub);
        assert_eq!(app.fork_menu_highlight(), Some(OpenOnGithub));
        // Esc leaves it, the forks stay, nothing was said.
        let stamp = app.status_stamp();
        app.run(Action::Cancel);
        assert!(app.mode == Mode::List && app.fork_menu().is_none() && app.forks.is_some());
        assert_eq!(app.fork_menu_highlight(), None);
        assert_eq!(app.status_stamp(), stamp, "closing it said something");
        // Without a folder: GitHub only.
        app.open_fork_menu("cy");
        assert_eq!(chosen(&app).as_deref(), Some("cy"));
        assert_eq!(app.fork_menu(), Some(view("cy", vec![OpenOnGithub])));
        assert_eq!(app.fork_menu_highlight(), Some(OpenOnGithub));
        app.close_menu();
        assert!(app.mode == Mode::List && app.fork_menu().is_none());
        // Gone with a folder: its row has no GitHub button, the menu no such line.
        app.open_fork_menu("eve");
        assert_eq!(app.fork_menu(), Some(view("eve", vec![OpenFolder])));
        app.close_menu();
        // Gone and no folder: no button, so no menu; the fork is highlighted.
        app.open_fork_menu("dee");
        assert!(app.mode == Mode::List && app.fork_menu().is_none());
        assert_eq!(chosen(&app).as_deref(), Some("dee"));
        // An owner the list does not show opens nothing and moves nothing.
        app.open_fork_menu("nobody");
        assert!(app.mode == Mode::List && app.fork_menu().is_none());
        assert_eq!(chosen(&app).as_deref(), Some("dee"));
        app.forks.as_mut().unwrap().filter = "bob".into();
        app.open_fork_menu("cy");
        assert!(app.mode == Mode::List && app.fork_menu().is_none());
        // A fork the list stops showing while its menu is open has no menu.
        app.open_fork_menu("bob");
        assert!(app.fork_menu().is_some());
        app.forks.as_mut().unwrap().filter = "cy".into();
        assert_eq!(app.fork_menu(), None);
        // The forks closing take it along.
        app.forks.as_mut().unwrap().filter.clear();
        app.open_fork_menu("bob");
        app.close_forks();
        assert!(app.mode == Mode::List && app.fork_menu().is_none());
        // A read that takes the highlighted line away leaves the first one
        // that is left highlighted.
        app.forks = Some(fork_view(vec![
            a_fork("bob", 1, 0, true, false),
            a_fork("cy", 1, 0, false, false),
        ]));
        app.open_fork_menu("bob");
        assert_eq!(app.fork_menu_highlight(), Some(OpenFolder));
        app.forks.as_mut().unwrap().forks[0].folder = false;
        assert_eq!(app.fork_menu_highlight(), Some(OpenOnGithub));
        // A read that takes the last line away (the fork is now gone from
        // GitHub, with no folder) leaves no menu to draw or to move in.
        app.forks.as_mut().unwrap().forks[0].gone = true;
        assert_eq!(app.fork_menu(), None, "a menu with no line");
        assert_eq!(app.fork_menu_highlight(), None);
        app.highlight_fork_menu(OpenOnGithub);
        assert_eq!(app.fork_menu_highlight(), None);
        app.close_menu();
        // The same for a gone fork whose folder a read finds removed.
        app.forks = Some(fork_view(vec![a_fork("eve", 1, 0, true, true)]));
        app.open_fork_menu("eve");
        assert_eq!(app.fork_menu(), Some(view("eve", vec![OpenFolder])));
        app.forks.as_mut().unwrap().forks[0].folder = false;
        assert_eq!(app.fork_menu(), None, "a menu with no line");
        assert_eq!(app.fork_menu_highlight(), None);
        app.close_menu();
        app.forks = Some(fork_view(vec![
            a_fork("bob", 1, 0, true, false),
            a_fork("cy", 1, 0, false, false),
        ]));
        // Under a dialog (a run's progress) no menu opens and nothing moves.
        app.pick_fork("cy");
        app.mode = Mode::Progress;
        app.open_fork_menu("bob");
        assert!(app.mode == Mode::Progress && app.fork_menu.is_none());
        assert_eq!(chosen(&app).as_deref(), Some("cy"));
        app.mode = Mode::List;
        // A line that runs with no menu open does nothing.
        app.forks = Some(fork_view(vec![a_fork("bob", 1, 0, true, false)]));
        let stamp = app.status_stamp();
        app.run_fork_menu(OpenOnGithub);
        assert_eq!(app.status_stamp(), stamp);
    }

    #[test]
    fn the_folder_line_of_a_forks_menu_opens_the_folder_not_the_page() {
        use crate::repos::forks::ForkMenuLine::OpenFolder;
        // Not held, so each line takes its own way; GitHub held, so nothing
        // asks gh. The fork is gone from GitHub and its folder is not on
        // disk: the folder's way refuses before any program starts, and
        // the page's way would refuse too (it is gone), so no line here
        // can start a program or open a browser, whichever way it took.
        let temp = Temp::new("fork-menu-live");
        let dest = temp.0.join("api-fork");
        let mut app = Repos::empty(test_settings());
        testing::hold_github(&mut app);
        let mut bob = a_fork("bob", 1, 0, true, true);
        bob.ahead = Some(1);
        testing::open_forks_of(
            &mut app,
            "api",
            gitops::ForkList {
                original: "acme/api".into(),
                dest: dest.clone(),
                forks: vec![bob],
                ..gitops::ForkList::default()
            },
        );
        app.open_fork_menu("bob");
        assert_eq!(
            app.fork_menu().map(|view| view.lines),
            Some(vec![OpenFolder])
        );
        app.run_fork_menu(OpenFolder);
        assert!(app.mode == Mode::List && app.fork_menu().is_none());
        let refusal = format!("{} is not a folder", dest.join("bob").display());
        assert_eq!(
            app.fork_notice(),
            Some((refusal.as_str(), true)),
            "the folder line did not ask for the fork's folder"
        );
    }

    #[test]
    fn a_line_of_a_forks_menu_does_what_its_rows_button_does_and_held_reaches_nothing() {
        use crate::repos::forks::ForkMenuLine::{OpenFolder, OpenOnGithub};
        let (mut app, root) = held_app("fork-menu-held");
        let _temp = Temp(root.clone());
        app.hold_forks(
            "tool",
            gitops::ForkList {
                original: "acme/tool".into(),
                forks: vec![
                    a_fork("bob", 3, 1, true, false),
                    a_fork("cy", 1, 0, false, false),
                ],
                ..gitops::ForkList::default()
            },
        );
        app.open_forks_plain();
        app.pick_fork("bob");
        let chosen = |app: &Repos| {
            app.forks
                .as_ref()
                .unwrap()
                .chosen()
                .map(|fork| fork.owner.clone())
        };
        // Held, the menu opens as it does live.
        app.open_fork_menu("cy");
        assert!(app.mode == Mode::ForkMenu);
        assert_eq!(chosen(&app).as_deref(), Some("cy"));
        // A line answers as the row's button does: the held notice, once,
        // for that fork; the menu is gone.
        app.status.clear();
        let stamp = app.status_stamp();
        app.run_fork_menu(OpenOnGithub);
        assert!(app.mode == Mode::List && app.fork_menu().is_none());
        assert_eq!((app.status.as_str(), app.status_stamp()), (HELD, stamp + 1));
        assert_eq!(app.fork_notice(), Some((HELD, false)));
        assert_eq!(chosen(&app).as_deref(), Some("cy"));
        // The highlight moved elsewhere since: the menu of bob runs for bob.
        app.pick_fork("cy");
        app.open_fork_menu("bob");
        app.status.clear();
        app.run_fork_menu(OpenFolder);
        assert_eq!((app.status.as_str(), app.status_stamp()), (HELD, stamp + 2));
        assert_eq!(chosen(&app).as_deref(), Some("bob"));
        assert!(app.mode == Mode::List && app.forks.is_some());
        // Nothing runs. (That nothing reaches out is counted by the window's
        // test, which takes its turn with the tests that run git: the
        // counts are the whole process's.)
        assert!(app.queue.is_empty() && !app.busy && app.job.is_none());
    }

    #[test]
    fn a_read_the_person_asks_for_makes_old_news_and_a_fetchs_end_is_heard() {
        let (mut app, root) = held_app("forks-heard");
        let _temp = Temp(root.clone());
        app.hold_forks(
            "tool",
            gitops::ForkList {
                original: "acme/tool".into(),
                forks: vec![a_fork("bob", 3, 1, true, false)],
                ..gitops::ForkList::default()
            },
        );
        app.notice("Said before the forks opened.", false);
        app.open_forks_plain();
        assert!(app.forks.is_some());
        assert_eq!(app.fork_notice(), None, "opening the forks makes old news");
        // Held, what would run or open says the demo's words, and they are
        // heard.
        app.update_shown_forks();
        assert_eq!(app.fork_notice(), Some((HELD, false)));
        app.load_forks();
        assert_eq!(app.fork_notice(), None, "the person read again");
        app.open_fork_folder();
        assert_eq!(app.fork_notice(), Some((HELD, false)));
        // The end of a run is heard, though the run reads the forks again.
        app.on_msg(Msg::JobFinished(Ok("Fetched the forks.".into())));
        assert_eq!(app.fork_notice(), Some(("Fetched the forks.", false)));
        // A read that finishes from the worker makes no old news by itself.
        app.on_msg(Msg::Forks {
            generation: app.forks_generation,
            result: Err("the folder could not be read".into()),
        });
        assert_eq!(app.fork_notice(), Some(("Fetched the forks.", false)));
    }

    #[test]
    fn a_held_session_shows_the_forks_it_was_given_and_reads_no_disk() {
        let (mut app, root) = held_app("forks-held");
        let _temp = Temp(root.clone());
        let mut other = installed("acme", "other");
        other.path = root.join("other");
        app.installed.push(other);
        let list = gitops::ForkList {
            original: "acme/tool".into(),
            dest: PathBuf::from("story").join("tool-fork"),
            forks: vec![
                a_fork("bob", 3, 1, true, false),
                a_fork("cy", 1, 0, false, false),
            ],
            base: Some("acme/main".into()),
            fetched: Some(1_795_392_000),
        };
        app.hold_forks("tool", gitops::ForkList::default());
        // A later list replaces the first.
        app.hold_forks("tool", list.clone());
        #[cfg(feature = "testing")]
        let before = crate::sys::disk_reads_here();

        // The menu knows the forks are there.
        app.enter_row();
        assert_eq!(
            app.menu.as_ref().unwrap().label(MenuItem::Forks),
            "Update the forks"
        );
        app.close_menu();
        app.open_forks();
        let view = app.forks.as_ref().expect("the overview is open");
        assert!(!view.loading, "the forks are there at once");
        assert_eq!(view.forks, list.forks);
        assert_eq!(view.original, "acme/tool");
        assert_eq!(view.dest, list.dest);
        assert_eq!(view.base(), Some("acme/main"));
        assert_eq!(view.fetched(), Some(1_795_392_000));
        // Reading again takes the same list, at once.
        app.forks.as_mut().unwrap().forks.clear();
        app.load_forks();
        let view = app.forks.as_ref().unwrap();
        assert!(!view.loading);
        assert_eq!(view.forks, list.forks);
        app.close_forks();
        app.open_forks_plain();
        assert_eq!(app.forks.as_ref().unwrap().forks, list.forks);

        // What would run or open something says the demo's words.
        app.status.clear();
        app.update_shown_forks();
        assert_eq!(app.status, HELD);
        assert!(app.queue.is_empty() && !app.busy && app.job.is_none());
        app.status.clear();
        app.open_fork_folder();
        assert_eq!(app.status, HELD);
        app.status.clear();
        app.open_fork_on_github();
        assert_eq!(app.status, HELD);
        app.close_forks();

        // A repository without made-up forks has none cloned.
        app.selected = Some("other".into());
        app.enter_row();
        assert_eq!(
            app.menu.as_ref().unwrap().label(MenuItem::Forks),
            "Clone the forks"
        );
        app.close_menu();
        app.open_forks();
        assert!(app.forks.is_none());
        assert_eq!(
            app.status,
            "The forks of other are not cloned yet. Enter, then n clones them."
        );
        app.open_forks_plain();
        assert_eq!(
            app.status,
            "The forks of other are not cloned yet. Clone the forks does it."
        );
        #[cfg(feature = "testing")]
        assert_eq!(
            crate::sys::disk_reads_here(),
            before,
            "the held session looked at the disk"
        );
        // No read was sent to the worker.
        std::thread::sleep(Duration::from_millis(200));
        assert!(
            app.worker.drain().is_empty(),
            "a read ran in the background"
        );
        assert!(!root.join("tool-fork").exists());
    }

    #[test]
    fn a_held_session_updates_all_forks_from_its_story_alone() {
        let (mut app, root) = held_app("forks-all-held");
        let _temp = Temp(root.clone());
        #[cfg(feature = "testing")]
        let before = crate::sys::disk_reads_here();
        // No story forks: none are cloned.
        app.update_all_forks();
        assert_eq!(
            app.status,
            "No forks are cloned yet. Clone the forks of a repository first."
        );
        assert!(app.status_error);
        // With them, it is the demo's notice, and nothing runs.
        app.hold_forks("tool", gitops::ForkList::default());
        app.status.clear();
        app.update_all_forks();
        assert_eq!(app.status, HELD);
        assert!(app.queue.is_empty() && !app.busy && app.job.is_none());
        assert!(app.mode == Mode::List);
        #[cfg(feature = "testing")]
        assert_eq!(
            crate::sys::disk_reads_here(),
            before,
            "the held session looked at the disk"
        );
    }

    #[test]
    fn a_held_menu_counts_the_forks_of_every_chosen_name() {
        let (mut app, root) = held_app("forks-menu-held");
        let _temp = Temp(root.clone());
        app.hold_forks("tool", gitops::ForkList::default());
        app.enter_row();
        assert_eq!(
            app.menu.as_ref().unwrap().label(MenuItem::Forks),
            "Update the forks"
        );
        app.close_menu();
        // A chosen name that is no row has no forks in the story.
        app.selected = Some("ghost".into());
        app.enter_row();
        assert_eq!(
            app.menu.as_ref().unwrap().label(MenuItem::Forks),
            "Clone the forks"
        );
    }

    /// What a worker would send of a job, sent by hand.
    fn job_says(app: &mut Repos, event: JobEvent) {
        app.on_msg(Msg::Job(event));
    }

    fn job_line(app: &mut Repos, line: &str, progress: bool) {
        job_says(app, JobEvent::Line(line.to_string(), progress));
    }

    fn fork_fetch(done: u32, total: u32, pause: Option<&str>) -> Option<ForkProgress> {
        Some(ForkProgress {
            done,
            total,
            // Eight at a time, or as many as there are.
            at_a_time: (total as usize).clamp(1, 8),
            pause: pause.map(String::from),
        })
    }

    #[test]
    fn the_progress_of_a_fetch_follows_its_lines() {
        let mut app = grouped_app();
        assert_eq!(app.fork_progress(), None, "nothing runs");
        let job = gitprogress::job(
            "Updating the forks of 2 repositories",
            vec!["api".into(), "docs".into()],
            0,
        );
        // The worker ends at once; what it says is sent by hand below.
        app.start_fork_job("Updating the forks…".into(), job, |_| Ok("Done.".into()));
        job_says(&mut app, JobEvent::Start(0));
        let dest = PathBuf::from("/srv/code").join("api-fork");
        job_line(&mut app, "Asking GitHub for the forks of acme/api.", false);
        job_line(&mut app, "Listing forks: 38", true);
        assert_eq!(app.fork_progress(), None, "no total yet");
        assert_eq!(app.fork_job_into(), None);
        // The drawing's five lines.
        job_line(
            &mut app,
            &format!("38 forks, into {}", dest.display()),
            false,
        );
        assert_eq!(app.fork_progress(), fork_fetch(0, 38, None));
        assert_eq!(app.fork_job_into(), Some(dest.clone()));
        job_line(&mut app, "Fetching acme/api, the original.", false);
        job_line(&mut app, "Fetching forks:  63% (24/38)", true);
        assert_eq!(app.fork_progress(), fork_fetch(24, 38, None));
        job_line(&mut app, "The fetch timed out. Paused for 0:30.", false);
        assert_eq!(
            app.fork_progress(),
            fork_fetch(
                24,
                38,
                Some("The fetch timed out. Paused, going on in 0:30.")
            )
        );
        job_line(&mut app, "Paused, going on in 0:12", true);
        assert_eq!(
            app.fork_progress(),
            fork_fetch(
                24,
                38,
                Some("The fetch timed out. Paused, going on in 0:12.")
            )
        );
        // The next repository: until it says its total, the last count
        // stands, without its pause.
        job_says(&mut app, JobEvent::Done(0, "38 forks".into()));
        job_says(&mut app, JobEvent::Start(1));
        assert_eq!(app.fork_progress(), fork_fetch(24, 38, None));
        assert_eq!(app.fork_job_into(), Some(dest.clone()));
        let docs = PathBuf::from("/srv/code").join("docs-fork");
        job_line(
            &mut app,
            &format!("3 forks, into {}", docs.display()),
            false,
        );
        job_line(&mut app, "Fetching forks:  33% (1/3)", true);
        assert_eq!(app.fork_progress(), fork_fetch(1, 3, None));
        assert_eq!(app.fork_job_into(), Some(docs.clone()));
        // A run that has ended keeps its last count.
        app.job.as_mut().unwrap().finish(Ok("Done.".into()), false);
        assert_eq!(app.fork_progress(), fork_fetch(1, 3, None));
        assert_eq!(app.fork_job_into(), Some(docs));
    }

    #[test]
    fn an_ended_fetch_keeps_its_last_count_until_the_next_job_starts() {
        let lines = [
            ("38 forks, into api-fork", false),
            ("Fetching forks:  63% (24/38)", true),
            ("The fetch timed out. Paused for 0:30.", false),
        ];
        let ended = |end: JobEvent, result: Result<String, String>| {
            let mut app = grouped_app();
            let job = gitprogress::job("Updating the forks of api", vec!["api".into()], 0);
            app.start_fork_job("Updating the forks of api…".into(), job, |_| {
                Ok("Done.".into())
            });
            job_says(&mut app, JobEvent::Start(0));
            for (line, progress) in lines {
                job_line(&mut app, line, progress);
            }
            // Hidden while it runs; it ends with a pause still up.
            app.hide_job();
            job_says(&mut app, end);
            app.job.as_mut().unwrap().finish(result, false);
            app
        };
        for mut app in [
            ended(JobEvent::Done(0, "38 forks".into()), Ok("Done.".into())),
            ended(JobEvent::Failed(0, "lost".into()), Err("Failed.".into())),
            // A run that ends with no word from its task.
            ended(JobEvent::Line(String::new(), false), Ok("Done.".into())),
        ] {
            // Shown again: the run's last count, and no pause.
            app.show_job();
            assert_eq!(app.fork_progress(), fork_fetch(24, 38, None));
            assert_eq!(app.fork_job_into(), Some(PathBuf::from("api-fork")));
            // The next job starts from nothing.
            app.busy = false;
            let job = Job::new("Updating", vec!["api".into()], 0);
            app.start_job("Updating api…".into(), Some(job), |_| Ok("Done.".into()));
            assert_eq!(app.fork_progress(), None);
            assert_eq!(app.fork_job_into(), None);
        }
    }

    #[test]
    fn the_facts_outlast_the_kept_lines_and_stand_once_the_run_ended() {
        let mut app = grouped_app();
        let job = gitprogress::job("Updating the forks of api", vec!["api".into()], 0);
        app.start_fork_job("Updating the forks of api…".into(), job, |_| {
            Ok("Done.".into())
        });
        job_says(&mut app, JobEvent::Start(0));
        job_line(&mut app, "600 forks, into api-fork", false);
        for fork in 0..600 {
            job_line(&mut app, &format!("Fetching fork{fork}/api."), false);
        }
        job_line(&mut app, "Fetching forks:   5% (30/600)", true);
        let output = &app.job.as_ref().unwrap().items[0].output;
        assert!(
            !output.iter().any(|line| line.contains(" forks, into ")),
            "the total line is still kept"
        );
        assert_eq!(app.fork_progress(), fork_fetch(30, 600, None));
        assert_eq!(app.fork_job_into(), Some(PathBuf::from("api-fork")));
        // What comes after the run ended is not heard.
        app.job.as_mut().unwrap().finish(Ok("Done.".into()), false);
        let before = app.fork_watch.as_ref().unwrap().progress();
        job_says(&mut app, JobEvent::Start(0));
        job_line(&mut app, "3 forks, into other-fork", false);
        job_line(&mut app, "The fetch timed out. Paused for 0:10.", false);
        assert_eq!(app.fork_watch.as_ref().unwrap().progress(), before);
        assert_eq!(app.fork_progress(), fork_fetch(30, 600, None));
    }

    #[test]
    fn a_pause_ends_when_the_fetch_goes_on() {
        let total = "38 forks, into api-fork";
        let mut app = grouped_app();
        testing::fork_job(
            &mut app,
            "api",
            &[
                (total, false),
                ("Fetching forks:  63% (24/38)", true),
                ("GitHub's limit is reached. Paused for 4:12.", false),
                ("Paused, going on in 4:10", true),
            ],
        );
        assert_eq!(
            app.fork_progress(),
            fork_fetch(
                24,
                38,
                Some("GitHub's limit is reached. Paused, going on in 4:10.")
            )
        );
        job_line(&mut app, "Going on.", false);
        assert_eq!(app.fork_progress(), fork_fetch(24, 38, None));
        // A fork that pauses while the others go on: the next count ends
        // what it says.
        let mut app = grouped_app();
        testing::fork_job(
            &mut app,
            "api",
            &[
                (total, false),
                ("The fetch timed out. Paused for 0:10.", false),
            ],
        );
        assert_eq!(
            app.fork_progress(),
            fork_fetch(
                0,
                38,
                Some("The fetch timed out. Paused, going on in 0:10.")
            )
        );
        job_line(&mut app, "Fetching forks:  65% (25/38)", true);
        assert_eq!(app.fork_progress(), fork_fetch(25, 38, None));
    }

    #[test]
    fn a_held_fetch_of_forks_stays_until_it_is_hidden() {
        // Live, there is no story to show.
        let mut app = grouped_app();
        app.hold_fork_job("api", &[("38 forks, into api-fork", false)]);
        assert!(app.job.is_none());
        assert!(app.mode == Mode::List);
        assert_eq!(app.fork_progress(), None);

        app.hold_work();
        app.hold_fork_job("api", &[("38 forks, into api-fork", false)]);
        assert!(app.mode == Mode::Progress);
        assert_eq!(app.fork_progress(), fork_fetch(0, 38, None));
        assert_eq!(app.fork_job_into(), Some(PathBuf::from("api-fork")));
        let job = app.job.as_ref().unwrap();
        assert!(job.running());
        assert_eq!(job.items.len(), 1);
        assert_eq!(job.items[0].name, "api");
        assert!(!app.busy, "no worker runs it");
        // It never ends, nor closes by itself.
        for _ in 0..3 {
            app.drain();
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(app.job.as_ref().unwrap().running());
        assert!(app.mode == Mode::Progress);
        assert!(app.job_close_at.is_none());
        // Cancel only says the demo's words.
        app.status.clear();
        app.cancel_work();
        assert_eq!(app.status, HELD);
        let job = app.job.as_ref().unwrap();
        assert!(job.running() && !job.cancelling);
        assert_eq!(app.fork_progress(), fork_fetch(0, 38, None));
        // Hide hides it; it is still there to show again.
        app.hide_job();
        assert!(app.mode == Mode::List);
        assert!(app.job.as_ref().unwrap().running());
        app.show_job();
        assert!(app.mode == Mode::Progress);
        assert_eq!(app.fork_progress(), fork_fetch(0, 38, None));
    }

    #[test]
    fn a_tests_own_forks_are_fetched_without_asking_github() {
        let root = scratch("local-forks");
        let commit = |dir: &Path, name: &str| {
            std::fs::write(dir.join(name), name).unwrap();
            git(dir, &["add", name]);
            git(dir, &["commit", "-q", "-m", name]);
        };
        let ada = root.join("ada");
        std::fs::create_dir_all(&ada).unwrap();
        git(&ada, &["init", "-q", "-b", "main"]);
        commit(&ada, "one");
        git(&root, &["clone", "-q", ada.to_str().unwrap(), "bob"]);
        let bob = root.join("bob");
        commit(&bob, "bobs");
        git(&root, &["clone", "-q", ada.to_str().unwrap(), "api"]);
        let api = root.join("api");
        let mut app = Repos::empty(test_settings());
        let mut repo = installed("ada", "api");
        repo.path = api.clone();
        app.checkouts.push(api.clone());
        app.installed.push(repo);
        // Without them a fetch of forks asks GitHub for the list.
        testing::local_forks(&mut app, &[("ada", &ada), ("bob", &bob)]);
        // The token is asked of the same source as every other run: a test's.
        static ASKED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        testing::token_source(&mut app, || {
            ASKED.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            None
        });

        app.clone_forks(&["api".to_string()]);
        let until = Instant::now() + Duration::from_secs(60);
        while app.busy {
            assert!(Instant::now() < until, "the fetch did not finish");
            app.drain();
            std::thread::sleep(Duration::from_millis(10));
        }
        let job = app.job.as_ref().unwrap();
        let output = &job.items[0].output;
        assert!(
            matches!(job.result, Some(Ok(_))),
            "{:?} {output:?}",
            job.result
        );
        let dest = root.join("api-fork");
        assert!(output.contains(&forklines::total(1, &dest)), "{output:?}");
        assert!(
            !output.iter().any(|line| line.contains("GitHub")),
            "{output:?}"
        );
        assert!(gitops::forks_cloned(&api));
        assert!(dest.join("bob").join("bobs").exists(), "{output:?}");
        assert_eq!(
            ASKED.load(std::sync::atomic::Ordering::SeqCst),
            1,
            "the token was not asked of the run's source"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn live_runs_over_forks_end_with_their_titles_and_sentences() {
        // A temporary folder, removed when dropped: also when the test fails.
        struct Scratch(PathBuf);
        impl Drop for Scratch {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        let root = Scratch(scratch("forks-sentences"));
        let root_dir = root.0.clone();
        let commit = |dir: &Path, name: &str| {
            std::fs::write(dir.join(name), name).unwrap();
            git(dir, &["add", name]);
            git(dir, &["commit", "-q", "-m", name]);
        };
        // The original (ada's) and one fork (bob's, with a commit of its own), and two checkouts of the original.
        let ada = root_dir.join("ada");
        std::fs::create_dir_all(&ada).unwrap();
        git(&ada, &["init", "-q", "-b", "main"]);
        commit(&ada, "one");
        git(&root_dir, &["clone", "-q", ada.to_str().unwrap(), "bob"]);
        let bob = root_dir.join("bob");
        commit(&bob, "bobs");
        let mut app = Repos::empty(test_settings());
        for name in ["api", "web"] {
            git(&root_dir, &["clone", "-q", ada.to_str().unwrap(), name]);
            app.checkouts.push(root_dir.join(name));
        }
        // As GitHub's: a run's end reads the checkouts again, which have a folder for their origin, so before each
        // run they are given back as the test's.
        let as_on_github = |app: &mut Repos| {
            app.installed = ["api", "web"]
                .map(|name| LocalRepo {
                    path: root_dir.join(name),
                    ..installed("ada", name)
                })
                .to_vec();
        };
        // No GitHub: the forks are the local ones, and no token is asked of gh.
        testing::hold_github(&mut app);
        testing::local_forks(&mut app, &[("ada", &ada), ("bob", &bob)]);
        testing::token_source(&mut app, || None);
        let ended = |app: &mut Repos| {
            let until = Instant::now() + Duration::from_secs(120);
            while app.busy {
                assert!(Instant::now() < until, "the run did not finish");
                app.drain();
                std::thread::sleep(Duration::from_millis(10));
            }
            let job = app.job.as_ref().unwrap();
            (
                job.title.clone(),
                job.result.clone().expect("a run that ended with no result"),
            )
        };
        // The forks of api alone: cloned, named by its row, its folder and counts said.
        as_on_github(&mut app);
        app.clone_forks(&["api".to_string()]);
        let (title, result) = ended(&mut app);
        assert_eq!(title, "Cloning the forks of api");
        let dest = root_dir.join("api-fork");
        let said = result.unwrap();
        let start = format!(
            "Forks of api: 1 in {}, 1 fetched now, 1 with changes and a folder. ",
            dest.display()
        );
        assert!(
            said.starts_with(&start) && said.ends_with(" branches, 0 pull requests."),
            "{said}"
        );
        // Both: web's are not cloned yet, so this clones; named by their count.
        as_on_github(&mut app);
        app.clone_forks(&["api".to_string(), "web".to_string()]);
        let (title, result) = ended(&mut app);
        assert_eq!(title, "Cloning the forks of 2 repositories");
        let both = "Forks of 2 repositories: 2 in the -fork folders beside the repositories, 2 fetched now.";
        assert_eq!(result, Ok(both.to_string()));
        // Every fork folder there: an update of both.
        as_on_github(&mut app);
        app.update_all_forks();
        let (title, result) = ended(&mut app);
        assert_eq!(title, "Updating the forks of 2 repositories");
        assert_eq!(result, Ok(both.to_string()));
        // web read as no repository on GitHub (no owner): it fails, and the run says so by name.
        as_on_github(&mut app);
        app.installed[1].owner.clear();
        app.clone_forks(&["api".to_string(), "web".to_string()]);
        let (_, result) = ended(&mut app);
        assert_eq!(
            result,
            Err("Forks: 1 fetched, 0 unchanged, 1 failed: web".to_string())
        );
    }

    #[test]
    fn each_run_has_a_stamp_of_its_own() {
        let mut app = grouped_app();
        let first = app.job_stamp();
        app.start_job(
            "Updating api…".into(),
            Some(Job::new("Updating", vec!["api".into()], 0)),
            |_| Ok("Done.".into()),
        );
        let second = app.job_stamp();
        assert_ne!(first, second, "a run with a dialog has a stamp of its own");
        app.busy = false;
        app.start_job("Looking…".into(), None, |_| Ok("Done.".into()));
        assert_eq!(
            app.job_stamp(),
            second,
            "a run without a dialog keeps the shown run's"
        );
        app.hold_work();
        app.hold_fork_job("api", &[]);
        assert_ne!(app.job_stamp(), second, "a held run has one too");
    }

    #[test]
    fn a_held_fetch_of_several_moves_from_task_to_task() {
        let mut app = grouped_app();
        testing::fork_job_of(
            &mut app,
            &["api", "docs"],
            &[("38 forks, into api-fork", false)],
        );
        let job = app.job.as_ref().unwrap();
        assert_eq!(job.title, "Updating the forks of 2 repositories");
        assert_eq!(app.fork_progress(), fork_fetch(0, 38, None));
        let stamp = app.job_stamp();
        // The next task, in the same run, has said nothing yet: the count
        // before stands.
        testing::fork_job_next(&mut app, &[]);
        assert_eq!(app.fork_progress(), fork_fetch(0, 38, None));
        assert_eq!(app.job.as_ref().unwrap().shown(), 1);
        assert_eq!(app.job_stamp(), stamp);
        testing::fork_job_next(&mut app, &[("3 forks, into docs-fork", false)]);
        assert_eq!(
            app.job.as_ref().unwrap().shown(),
            1,
            "there is no third task"
        );
        assert_eq!(app.fork_progress(), fork_fetch(0, 3, None));
        assert_eq!(app.fork_job_into(), Some(PathBuf::from("docs-fork")));
        assert!(app.job.as_ref().unwrap().running());
        // The last task ends, and the run with it.
        testing::fork_job_end(&mut app);
        let job = app.job.as_ref().unwrap();
        assert!(
            !job.running()
                && job
                    .items
                    .iter()
                    .all(|item| item.state == crate::task::job::ItemState::Done)
        );
        assert_eq!(app.fork_progress(), fork_fetch(0, 3, None));
    }

    #[test]
    fn a_held_fetch_of_forks_shows_its_pause_as_it_was_said() {
        let mut app = grouped_app();
        testing::fork_job(
            &mut app,
            "api",
            &[
                ("38 forks, into api-fork", false),
                ("Fetching forks:  63% (24/38)", true),
                ("The fetch timed out. Paused for 0:30.", false),
                ("Paused, going on in 0:12", true),
            ],
        );
        let paused = fork_fetch(
            24,
            38,
            Some("The fetch timed out. Paused, going on in 0:12."),
        );
        assert_eq!(app.fork_progress(), paused);
        // No worker counts it down: a held story draws the same each time.
        std::thread::sleep(Duration::from_millis(1100));
        app.drain();
        assert_eq!(app.fork_progress(), paused);
    }

    #[test]
    fn a_run_that_is_not_a_fetch_of_forks_has_no_fork_progress() {
        let lines = [
            ("38 forks, into api-fork", false),
            ("Fetching forks:  63% (24/38)", true),
            ("The fetch timed out. Paused for 0:30.", false),
        ];
        let mut app = grouped_app();
        let job = Job::new("Updating", vec!["api".into()], 0);
        app.start_job("Updating api…".into(), Some(job), |_| Ok("Done.".into()));
        job_says(&mut app, JobEvent::Start(0));
        for (line, progress) in lines {
            job_line(&mut app, line, progress);
        }
        assert_eq!(app.fork_progress(), None);
        assert_eq!(app.fork_job_into(), None);
        // A run that follows a fetch of forks is not one either.
        let mut app = grouped_app();
        let forks = gitprogress::job("Updating the forks of api", vec!["api".into()], 0);
        app.start_fork_job("Updating the forks of api…".into(), forks, |_| {
            Ok("Done.".into())
        });
        job_says(&mut app, JobEvent::Start(0));
        job_line(&mut app, lines[0].0, false);
        assert_eq!(app.fork_progress(), fork_fetch(0, 38, None));
        app.job.as_mut().unwrap().finish(Ok("Done.".into()), false);
        app.busy = false;
        let job = Job::new("Updating", vec!["api".into()], 0);
        app.start_job("Updating api…".into(), Some(job), |_| Ok("Done.".into()));
        job_says(&mut app, JobEvent::Start(0));
        for (line, progress) in lines {
            job_line(&mut app, line, progress);
        }
        assert_eq!(app.fork_progress(), None);
        assert_eq!(app.fork_job_into(), None);
    }

    #[test]
    fn show_the_forks_of_a_repository_without_them_says_so_plainly() {
        let mut app = grouped_app();
        app.selected = Some("api".into());
        app.open_forks_plain();
        assert!(app.forks.is_none());
        assert_eq!(
            app.status,
            "The forks of api are not cloned yet. Clone the forks does it."
        );
        assert!(app.status_error);
        // The terminal's words still name its keys.
        app.open_forks();
        assert_eq!(
            app.status,
            "The forks of api are not cloned yet. Enter, then n clones them."
        );
        app.marked = vec!["api".into(), "web".into()];
        app.open_forks_plain();
        assert_eq!(app.status, "Highlight one repository to see its forks.");
    }

    #[test]
    fn what_a_move_left_is_said_after_how_it_went() {
        let dir = Path::new("/srv/new");
        let old = "The old folder /srv/old/api could not be deleted: busy.".to_string();
        assert_eq!(
            moved_words("api", dir, (1, 0), &[], &[]),
            Ok("Moved api to /srv/new.".into())
        );
        assert_eq!(
            moved_words(
                "2 repositories",
                dir,
                (2, 0),
                &[],
                std::slice::from_ref(&old)
            ),
            Err(format!("Moved 2 repositories to /srv/new. {old}"))
        );
        assert_eq!(
            moved_words(
                "2 repositories",
                dir,
                (1, 0),
                &["web".into()],
                std::slice::from_ref(&old)
            ),
            Err(format!("Moved 1, 1 failed: web. {old}"))
        );
        let partial = "The partial copy at /srv/new/web could not be removed: busy.";
        assert_eq!(
            finished_words(Err(cancelled_leaving(&[partial.into()])), true, false),
            (format!("Cancelled. {partial}"), true)
        );
        assert_eq!(
            finished_words(Err(cancelled_leaving(&[])), true, false),
            ("Cancelled.".into(), false)
        );
    }

    /// What the status line says of the run on screen had a cancel been
    /// up as it ended: the core's tests never raise the process's cancel,
    /// so its effect is fed through the same decision `Msg::JobFinished`
    /// makes, with what the run itself said (`Msg::RanToTheEnd`).
    fn said_with_a_cancel_up(app: &Repos) -> (String, bool) {
        let result = app.job.as_ref().unwrap().result.clone().unwrap();
        let cancelled = ended_cancelled(&result, true, app.job_whole);
        finished_words(result, cancelled, false)
    }

    #[test]
    fn a_cancel_after_the_last_work_leaves_the_move_finished() {
        let temp = Temp::new("move-late-cancel");
        let root = temp.0.clone();

        // The last checkout's forks folder is blocked for its own reason:
        // a cancel pressed while its old folder is deleted stops nothing.
        let case = root.join("blocked");
        let (mut app, api) = api_with_forks(&case);
        gitops::seams::as_if_another_drive(&api);
        let there = case.join("there");
        std::fs::create_dir_all(there.join("api-fork")).unwrap();
        app.move_checkouts(vec![("api".into(), api)], there.clone());
        finish(&mut app);
        let words = format!(
            "Moved api to {}. The forks folder of api stayed at {}: something is at {} already.",
            there.display(),
            case.join("here").join("api-fork").display(),
            there.join("api-fork").display()
        );
        assert!(app.job_whole, "the move did not say it ran to the end");
        assert_eq!(said_with_a_cancel_up(&app), (words, true));

        // The last checkout fails for its own reason: its place is taken.
        let case = root.join("taken");
        let mut app = Repos::empty(Settings {
            config_path: case.join("devassist.toml"),
            ..test_settings()
        });
        let api = far_checkout(&mut app, &case, "api");
        let web = far_checkout(&mut app, &case, "web");
        let there = case.join("there");
        std::fs::create_dir_all(there.join("web")).unwrap();
        let repos = vec![("api".into(), api), ("web".into(), web)];
        app.move_checkouts(repos, there.clone());
        finish(&mut app);
        assert!(app.job_whole, "the move did not say it ran to the end");
        assert_eq!(
            said_with_a_cancel_up(&app),
            ("Moved 1, 1 failed: web".into(), true)
        );

        // The cancel itself stopped the copy, and its partial copy stays:
        // there was work still to do, so it stays "Cancelled.".
        let case = root.join("stopped");
        let mut app = Repos::empty(Settings {
            config_path: case.join("devassist.toml"),
            ..test_settings()
        });
        let web = far_checkout(&mut app, &case, "web");
        // Within the copy, past the check before the checkout moves.
        std::fs::create_dir_all(web.join("sub")).unwrap();
        std::fs::write(web.join("sub").join("note"), "note").unwrap();
        gitops::seams::cancel_within(&web.join("sub"));
        let there = case.join("there");
        gitops::seams::refuse(&there.join("web"));
        app.move_checkouts(vec![("web".into(), web)], there.clone());
        finish(&mut app);
        let partial = format!(
            "The partial copy at {} could not be removed: refused by the test.",
            there.join("web").display()
        );
        assert!(
            !app.job_whole,
            "a move the cancel stopped said it ran to the end"
        );
        assert_eq!(
            said_with_a_cancel_up(&app),
            (format!("Cancelled. {partial}"), true)
        );

        // The cancel came between two checkouts: the next one never starts,
        // and the run that ends at that check did not run to the end.
        let case = root.join("between");
        let mut app = Repos::empty(Settings {
            config_path: case.join("devassist.toml"),
            ..test_settings()
        });
        let api = far_checkout(&mut app, &case, "api");
        let web = far_checkout(&mut app, &case, "web");
        gitops::seams::cancel_within(&web);
        let there = case.join("there");
        let repos = vec![("api".into(), api), ("web".into(), web.clone())];
        app.move_checkouts(repos, there.clone());
        finish(&mut app);
        let job = app.job.as_ref().unwrap();
        assert_eq!(
            job.items[1].state,
            crate::task::job::ItemState::Waiting,
            "web started after the cancel"
        );
        assert_eq!(job.result, Some(Err("cancelled".into())));
        assert!(
            !app.job_whole,
            "a move that ended at the cancel check said it ran to the end"
        );
        assert!(there.join("api").join("readme").is_file() && web.join("readme").is_file());
        assert_eq!(said_with_a_cancel_up(&app), ("Cancelled.".into(), false));

        // The pure ends, for the record.
        let dir = Path::new("/srv/new");
        assert_eq!(
            move_ended(false, "api", dir, (1, 0), &[], &[]),
            Ok("Moved api to /srv/new.".into())
        );
        assert_eq!(
            move_ended(true, "api", dir, (0, 0), &[], &[]),
            Err("cancelled".into())
        );
        assert!(ended_cancelled(&Err("x".into()), true, false));
        assert!(!ended_cancelled(&Err("x".into()), true, true));
        assert!(!ended_cancelled(&Err("x".into()), false, false));
        assert!(!ended_cancelled(&Ok("x".into()), true, false));
    }

    #[test]
    fn what_a_move_says_of_a_forks_folder() {
        let (old, new) = (Path::new("/srv/old"), Path::new("/srv/new"));
        let (from, to) = (old.join("api"), new.join("api"));
        let (old_forks, new_forks) = (old.join("api-fork"), new.join("api-fork"));
        let (old_forks, new_forks) = (old_forks.display(), new_forks.display());
        assert!(forks_moved_words("api", &from, &to, Ok(None)).is_empty());
        let went = (
            format!("Its forks folder went along to {new_forks}."),
            false,
        );
        let plain = Ok(Some(gitops::ForksFolderMoved::default()));
        assert_eq!(
            forks_moved_words("api", &from, &to, plain),
            std::slice::from_ref(&went)
        );
        let not_deleted = format!("The old folder {old_forks} could not be deleted: busy.");
        let moved = gitops::ForksFolderMoved {
            unrepaired: Some("error: .git file broken".into()),
            left: Some(not_deleted.clone()),
        };
        assert_eq!(
            forks_moved_words("api", &from, &to, Ok(Some(moved))),
            [
                went,
                (not_deleted, true),
                (
                    format!(
                        "The forks folder of api moved to {new_forks}, but its fork folders could \
                         not be repaired: error: .git file broken. Fetch the forks again to \
                         repair them."
                    ),
                    true
                ),
            ]
        );
        assert_eq!(
            forks_moved_words("api", &from, &to, Err("cancelled".into())),
            [(
                format!("The forks folder of api stayed at {old_forks}: cancelled."),
                true
            )]
        );
        assert_eq!(
            forks_cannot_follow("api", &format!("something is at {new_forks} already")),
            format!("The forks folder of api cannot follow: something is at {new_forks} already.")
        );
    }

    #[test]
    fn a_held_move_question_says_where_each_goes_from_the_text_alone() {
        let temp = Temp::new("move-held");
        let root = temp.0.clone();
        // Something sits where api would go: a live question calls it taken,
        // a held one does not look.
        std::fs::create_dir_all(root.join("there").join("api")).unwrap();
        let (here, elsewhere) = if cfg!(windows) {
            (PathBuf::from(r"D:\code\work"), PathBuf::from(r"E:\work"))
        } else {
            (PathBuf::from("/srv/code/work"), PathBuf::from("/mnt/work"))
        };
        let mut app = Repos::empty(test_settings());
        app.hold_work();
        for name in ["api", "web", "docs"] {
            let mut repo = installed("acme", name);
            repo.folder = name.into();
            repo.path = here.join(name);
            app.checkouts.push(repo.path.clone());
            app.installed.push(repo);
        }
        app.marked = vec!["api".into(), "web".into()];
        app.run_migrate(MigrateItem::Folder);
        assert!(app.mode == Mode::Path);
        let to = |dir: &Path, name: &str| Some(dir.join(name));
        // It starts where they are: both are there already, by their text.
        let lines = app.move_lines();
        assert_eq!(
            lines.iter().map(|line| line.there).collect::<Vec<_>>(),
            [true, true]
        );
        assert_eq!(app.move_crosses_volumes(), Some(false), "nothing moves");
        // Another drive, told by the text.
        app.set_path_input(&elsewhere.display().to_string());
        let lines = app.move_lines();
        assert_eq!(
            lines.iter().map(|line| line.to.clone()).collect::<Vec<_>>(),
            [to(&elsewhere, "api"), to(&elsewhere, "web")]
        );
        assert!(lines.iter().all(|line| !line.there && !line.taken));
        // Told by the drive in the text on Windows; elsewhere a mount point
        // cannot be told from it, and nothing is said.
        let crosses = cfg!(windows).then_some(true);
        assert_eq!(app.move_crosses_volumes(), crosses);
        // What is on the disk is not looked at.
        let there = root.join("there");
        app.set_path_input(&there.display().to_string());
        let lines = app.move_lines();
        assert_eq!(lines[0].to, to(&there, "api"));
        assert!(!lines[0].taken, "a held question looked at the disk");
        assert_eq!(
            app.move_crosses_volumes(),
            crosses,
            "{} is on another drive",
            there.display()
        );
        // Still refused by the text: into the checkout itself.
        app.set_path_input(&here.join("api").display().to_string());
        assert!(app.move_lines()[0].taken);
        // A text that is no folder: nowhere to go yet.
        app.set_path_input("dev");
        assert!(app.move_lines().iter().all(|line| line.to.is_none()));
        assert_eq!(app.move_crosses_volumes(), None);
    }

    #[test]
    fn the_folder_questions_reason_is_told_while_typing_without_submitting() {
        let temp = Temp::new("path-reason");
        let file = temp.0.join("notes.txt");
        std::fs::create_dir_all(&temp.0).unwrap();
        std::fs::write(&file, "notes").unwrap();
        let mut app = Repos::empty(test_settings());
        assert_eq!(app.path_reason(), None, "no question is open");
        app.open_import();
        let says = |app: &mut Repos, text: &str| {
            app.set_path_input(text);
            app.path_reason()
        };
        assert_eq!(says(&mut app, ""), None, "nothing typed yet");
        assert_eq!(says(&mut app, "   "), None, "nothing typed yet");
        assert!(says(&mut app, "dev").is_some_and(|reason| reason.starts_with("Use a full path")));
        assert_eq!(
            says(&mut app, &file.display().to_string()),
            Some(format!("{} is a file, not a folder.", file.display()))
        );
        assert_eq!(says(&mut app, &temp.0.display().to_string()), None);
        // Nothing was submitted: the question is open and has no error.
        assert!(app.mode == Mode::Path && app.prompt.as_ref().unwrap().error.is_none());
        // Held: only what the text tells.
        app.hold_work();
        assert_eq!(
            says(&mut app, &file.display().to_string()),
            None,
            "a held question looked at the disk"
        );
        assert!(says(&mut app, "dev").is_some());
    }

    #[test]
    fn a_target_inside_the_checkout_by_another_case_is_refused_where_case_does_not_count() {
        let temp = Temp::new("move-case");
        let api = temp.0.join("code").join("api");
        std::fs::create_dir_all(&api).unwrap();
        let mut app = Repos::empty(test_settings());
        let mut repo = installed("acme", "api");
        repo.folder = "api".into();
        repo.path = api.clone();
        app.checkouts.push(api.clone());
        app.installed.push(repo);
        app.marked = vec!["api".into()];
        app.run_migrate(MigrateItem::Folder);
        let inside = PathBuf::from(api.display().to_string().to_uppercase()).join("sub");
        app.set_path_input(&inside.display().to_string());
        assert_eq!(
            app.move_lines()[0].taken,
            cfg!(windows),
            "{}",
            inside.display()
        );
    }

    /// How often [`counted_token`] was asked for a token.
    static TOKENS_ASKED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

    /// A token source that counts its asks and gives none.
    fn counted_token() -> Option<String> {
        TOKENS_ASKED.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        None
    }

    #[test]
    fn a_push_while_github_is_held_asks_for_no_token() {
        let temp = Temp::new("push-token");
        let root = temp.0.clone();
        let tool = root.join("tool");
        std::fs::create_dir_all(&tool).unwrap();
        git(&tool, &["init", "-q", "-b", "main"]);
        std::fs::write(tool.join("one"), "one").unwrap();
        git(&tool, &["add", "one"]);
        git(&tool, &["commit", "-q", "-m", "one"]);
        git(&root, &["init", "-q", "--bare", "target.git"]);
        let address = root.join("target.git").display().to_string();
        let settings = Settings {
            config_path: root.join("devassist.toml"),
            ..test_settings()
        };
        let mut app = Repos::empty(settings);
        let mut repo = installed("acme", "tool");
        repo.path = tool.clone();
        app.checkouts.push(tool.clone());
        app.installed.push(repo);
        testing::token_source(&mut app, counted_token);
        let push = |app: &mut Repos| {
            app.clear_marks();
            app.pick("tool");
            app.run_migrate(MigrateItem::Service);
            assert!(app.mode == Mode::Service, "{}", app.status);
            app.set_service_input(&address);
            app.accept_service();
            finish(app);
            assert!(
                matches!(
                    app.job.as_ref().and_then(|job| job.result.clone()),
                    Some(Ok(_))
                ),
                "{}",
                app.status
            );
        };
        testing::hold_github(&mut app);
        push(&mut app);
        assert_eq!(
            TOKENS_ASKED.load(std::sync::atomic::Ordering::SeqCst),
            0,
            "held, a token was asked for"
        );
        // Not held, the same push asks the source: it is the one the push uses.
        app.github_held = false;
        push(&mut app);
        assert_eq!(TOKENS_ASKED.load(std::sync::atomic::Ordering::SeqCst), 1);
    }

    #[test]
    fn a_cancelled_push_says_what_stays_there_and_other_runs_do_not() {
        let cancelled = Err("cancelled".to_string());
        assert_eq!(
            finished_words(cancelled.clone(), true, true),
            (
                "Cancelled. What was already sent stays on the other service; the address was not kept.".to_string(),
                false
            )
        );
        assert_eq!(
            finished_words(cancelled.clone(), true, false),
            ("Cancelled.".to_string(), false)
        );
        // A push that failed, or went well, says so as every run does.
        assert_eq!(
            finished_words(Err("rejected".into()), false, true),
            ("rejected".to_string(), true)
        );
        assert_eq!(
            finished_words(Ok("Pushed.".into()), false, true),
            ("Pushed.".to_string(), false)
        );
        // Only a push's run is marked as one, and the mark goes with it.
        let mut app = Repos::empty(test_settings());
        app.busy = true;
        app.push_running = true;
        app.on_msg(Msg::JobFinished(Ok("Pushed.".into())));
        assert!(!app.push_running);
    }

    #[test]
    fn the_push_facts_match_what_a_push_does() {
        let temp = Temp::new("push-facts");
        let root = temp.0.clone();
        let upstream = root.join("upstream");
        let clone = root.join("clone");
        let target = root.join("target.git");
        let commit = |dir: &Path, name: &str| {
            std::fs::write(dir.join(name), name).unwrap();
            git(dir, &["add", name]);
            git(dir, &["commit", "-q", "-m", name]);
        };
        let tip = |dir: &Path, name: &str| {
            let output = std::process::Command::new("git")
                .arg("-C")
                .arg(dir)
                .args(["rev-parse", "--verify", "-q", name])
                .output()
                .unwrap();
            String::from_utf8_lossy(&output.stdout).trim().to_string()
        };
        let refs = |dir: &Path| {
            let output = std::process::Command::new("git")
                .arg("-C")
                .arg(dir)
                .args(["for-each-ref", "--format=%(refname)"])
                .output()
                .unwrap();
            String::from_utf8_lossy(&output.stdout)
                .lines()
                .map(str::to_string)
                .collect::<Vec<_>>()
        };
        let config = || std::fs::read_to_string(clone.join(".git").join("config")).unwrap();
        std::fs::create_dir_all(&upstream).unwrap();
        git(&upstream, &["init", "-q", "-b", "main"]);
        commit(&upstream, "one");
        git(&upstream, &["tag", "v1"]);
        git(&upstream, &["checkout", "-q", "-b", "dev"]);
        commit(&upstream, "dev-work");
        git(&upstream, &["checkout", "-q", "-b", "old"]);
        git(&upstream, &["checkout", "-q", "-b", "split", "main"]);
        commit(&upstream, "split-work");
        git(&upstream, &["checkout", "-q", "main"]);
        git(&root, &["clone", "-q", "upstream", "clone"]);
        git(&root, &["init", "-q", "--bare", "target.git"]);
        // Here: main has a commit of its own, old is behind origin's, mine
        // is here only. Origin gets a branch and two pull requests after
        // the clone: 1 is open, 2 was closed and its branch deleted, as
        // GitHub keeps the ref of a closed or merged one.
        commit(&clone, "local");
        git(&clone, &["branch", "-q", "old", "origin/old~1"]);
        git(&clone, &["branch", "-q", "mine"]);
        // split here went another way from origin's.
        git(&clone, &["checkout", "-q", "-b", "split", "origin/split~1"]);
        commit(&clone, "split-here");
        git(&clone, &["checkout", "-q", "main"]);
        git(&upstream, &["checkout", "-q", "-b", "late"]);
        commit(&upstream, "late-work");
        git(&upstream, &["checkout", "-q", "--detach", "main"]);
        commit(&upstream, "pull-1");
        git(&upstream, &["update-ref", "refs/pull/1/head", "HEAD"]);
        git(&upstream, &["checkout", "-q", "-b", "fix", "main"]);
        commit(&upstream, "pull-2");
        git(&upstream, &["update-ref", "refs/pull/2/head", "HEAD"]);
        git(&upstream, &["checkout", "-q", "main"]);
        git(&upstream, &["branch", "-q", "-D", "fix"]);
        // The other service has a branch of its own, and a pull/1 that
        // went another way.
        let address = target.display().to_string();
        git(
            &upstream,
            &["push", "-q", &address, "main:refs/heads/theirs"],
        );
        git(
            &upstream,
            &["push", "-q", &address, "dev:refs/heads/pull/1"],
        );
        let theirs = tip(&target, "refs/heads/theirs");

        // Here, a remote of the name the address gets, at another address.
        git(
            &clone,
            &["remote", "add", "mirror", "https://example.invalid/old.git"],
        );

        let mut app = Repos::empty(test_settings());
        app.service_prompt = Some(ServicePrompt {
            repo: "tool".into(),
            path: clone.clone(),
            input: address.clone(),
            error: None,
        });
        // As the dialog reads them when it opens.
        app.service_remotes = gitops::remote_urls(&clone);
        let facts = app.service_facts();
        let words: Vec<(bool, &str)> = facts
            .iter()
            .map(|fact| (fact.goes, fact.words.as_str()))
            .collect();
        assert_eq!(
            words,
            [
                (
                    true,
                    "Every branch and tag goes over; a branch goes as origin has it where the one here is behind it or missing, otherwise as it is here."
                ),
                (
                    true,
                    "Origin, if there is one, is fetched first; if it cannot be reached, what is saved here goes."
                ),
                (
                    true,
                    "Every GitHub pull request, open, merged or closed, goes over as a branch pull/<number> (or under another name if pull is taken here), replaced on every push."
                ),
                (
                    true,
                    "This checkout keeps its files and origin, and keeps the address as the remote mirror. A remote of that name that this checkout already has is pointed at the new address."
                ),
                (
                    false,
                    "Apart from those pull-request branches, nothing there is overwritten or deleted: a branch there only moves forward, so no commit there is lost."
                ),
                (
                    false,
                    "A branch there that has commits the pushed branch lacks, or a tag there that differs from the pushed one, stops the push part-way with an error, before the address is kept."
                ),
                (
                    false,
                    "No pull request is opened there, and no issue, comment or release goes over."
                ),
            ]
        );
        let kept = |app: &Repos| app.service_facts()[3].words.clone();
        // No remote of that name: the second sentence is left out.
        let remotes = std::mem::take(&mut app.service_remotes);
        assert_eq!(
            kept(&app),
            "This checkout keeps its files and origin, and keeps the address as the remote mirror."
        );
        app.service_remotes = remotes;
        // Without a usable address, the remote is not named yet.
        app.service_prompt.as_mut().unwrap().input = "nowhere".into();
        assert_eq!(
            kept(&app),
            "This checkout keeps its files and origin, and keeps the address as one more remote, named after its host."
        );
        app.service_prompt.as_mut().unwrap().input = address.clone();

        // The push the dialog's Enter runs.
        let done = gitops::migrate_to(&clone, &address, None, |_, _| {}).unwrap();
        // 1. Every branch and tag; origin's where the one here is behind it or
        // missing, else the one here: ahead (main) or gone another way (split).
        assert_eq!(
            tip(&target, "refs/heads/main"),
            tip(&clone, "refs/heads/main")
        );
        assert_eq!(
            tip(&target, "refs/heads/split"),
            tip(&clone, "refs/heads/split")
        );
        assert_ne!(
            tip(&clone, "refs/heads/split"),
            tip(&clone, "refs/remotes/origin/split")
        );
        assert_eq!(
            tip(&target, "refs/heads/mine"),
            tip(&clone, "refs/heads/mine")
        );
        assert_eq!(
            tip(&target, "refs/heads/dev"),
            tip(&clone, "refs/remotes/origin/dev")
        );
        assert_eq!(
            tip(&target, "refs/heads/old"),
            tip(&clone, "refs/remotes/origin/old")
        );
        assert_eq!(tip(&target, "refs/tags/v1"), tip(&clone, "refs/tags/v1"));
        // 2. Origin was fetched first: what it got after the clone went too.
        assert!(done.stale.is_none());
        assert_eq!(
            tip(&target, "refs/heads/late"),
            tip(&upstream, "refs/heads/late")
        );
        // 3. Open and closed pull requests as branches pull/<number>; the
        // pull/1 that was there is replaced.
        assert_eq!(done.pull_prefix, "pull");
        assert_eq!(done.pulls, 2);
        for number in ["1", "2"] {
            assert_eq!(
                tip(&target, &format!("refs/heads/pull/{number}")),
                tip(&upstream, &format!("refs/pull/{number}/head")),
                "pull {number}"
            );
        }
        // 4. Nothing else there was overwritten or deleted.
        assert_eq!(tip(&target, "refs/heads/theirs"), theirs);
        // 6. Only branches and tags went over; here, the files, the branch,
        // origin, and the address as "mirror".
        for name in refs(&target) {
            assert!(
                name.starts_with("refs/heads/") || name.starts_with("refs/tags/"),
                "{name}"
            );
        }
        assert!(clone.join("local").is_file() && clone.join("one").is_file());
        assert_eq!(tip(&clone, "HEAD"), tip(&clone, "refs/heads/main"));
        let saved = config();
        assert!(
            saved.contains("[remote \"origin\"]") && saved.contains("upstream"),
            "{saved}"
        );
        assert_eq!(done.remote, "mirror");
        assert!(saved.contains("[remote \"mirror\"]"), "{saved}");
        // 4. The remote of that name that was here points at the address now;
        // it was not added twice.
        let remotes = gitops::remote_urls(&clone);
        assert!(
            remotes.contains(&("mirror".to_string(), address.clone())),
            "{remotes:?}"
        );
        assert_eq!(saved.matches("[remote \"mirror\"]").count(), 1, "{saved}");
        app.service_remotes = remotes;
        assert_eq!(
            kept(&app),
            "This checkout keeps its files and origin, and keeps the address as the remote mirror.",
            "a remote at the address already is not repointed"
        );

        // 3. Replaced on every push, though that is no fast-forward.
        git(&upstream, &["checkout", "-q", "--detach", "main"]);
        commit(&upstream, "pull-1-again");
        git(&upstream, &["update-ref", "refs/pull/1/head", "HEAD"]);
        git(&upstream, &["checkout", "-q", "main"]);
        gitops::migrate_to(&clone, &address, None, |_, _| {}).unwrap();
        assert_eq!(
            tip(&target, "refs/heads/pull/1"),
            tip(&upstream, "refs/pull/1/head")
        );

        // 2. Origin cannot be reached: what is saved here goes.
        gitops::remove_tree(&upstream).unwrap();
        commit(&clone, "offline");
        let done = gitops::migrate_to(&clone, &address, None, |_, _| {}).unwrap();
        assert!(done.stale.is_some());
        assert_eq!(
            tip(&target, "refs/heads/main"),
            tip(&clone, "refs/heads/main")
        );

        // 5. A tag there that went another way stops the push, and stays.
        let main = tip(&clone, "refs/heads/main");
        git(
            &clone,
            &["push", "-q", "--force", &address, "main:refs/tags/v1"],
        );
        assert!(gitops::migrate_to(&clone, &address, None, |_, _| {}).is_err());
        assert_eq!(tip(&target, "refs/tags/v1^{commit}"), main);
        git(
            &clone,
            &[
                "push",
                "-q",
                "--force",
                &address,
                "refs/tags/v1:refs/tags/v1",
            ],
        );

        // 5. So does a branch there that went another way; it stays as it
        // was, and the address is not kept.
        git(&clone, &["remote", "remove", "mirror"]);
        git(&clone, &["checkout", "-q", "-b", "side", "v1"]);
        commit(&clone, "elsewhere");
        git(
            &clone,
            &["push", "-q", "--force", &address, "side:refs/heads/dev"],
        );
        git(&clone, &["checkout", "-q", "main"]);
        git(&clone, &["branch", "-q", "-D", "side"]);
        let moved = tip(&target, "refs/heads/dev");
        assert!(gitops::migrate_to(&clone, &address, None, |_, _| {}).is_err());
        assert_eq!(tip(&target, "refs/heads/dev"), moved);
        assert!(!config().contains("[remote \"mirror\"]"), "{}", config());

        // 4, 5. A branch there that is only ahead of the pushed one stops the
        // push too; it only moves forward, so it keeps its commits.
        git(
            &clone,
            &[
                "push",
                "-q",
                "--force",
                &address,
                "refs/remotes/origin/dev:refs/heads/dev",
            ],
        );
        git(&clone, &["checkout", "-q", "-b", "further", "main"]);
        commit(&clone, "there-only");
        git(&clone, &["push", "-q", &address, "further:refs/heads/main"]);
        git(&clone, &["checkout", "-q", "main"]);
        git(&clone, &["branch", "-q", "-D", "further"]);
        let ahead = tip(&target, "refs/heads/main");
        assert_ne!(ahead, tip(&clone, "refs/heads/main"));
        assert!(gitops::migrate_to(&clone, &address, None, |_, _| {}).is_err());
        assert_eq!(tip(&target, "refs/heads/main"), ahead);
        assert!(!config().contains("[remote \"mirror\"]"), "{}", config());
    }

    /// Runs `scenario` until one run of it leaves the process's reach
    /// outside itself (`sys::reached`: programs, the clipboard, the
    /// network, the disk) and this thread's disk reads as they were.
    /// Other tests reach in parallel and may move the counts during a
    /// run; a scenario that reached itself would move them in every run.
    /// A reach on a worker thread may land after the compare and be
    /// missed, so the scenarios also assert that nothing is busy,
    /// fetching or waiting. Without the `testing` feature there are no
    /// counts: it runs once.
    fn reaches_nothing(mut scenario: impl FnMut()) -> bool {
        #[cfg(feature = "testing")]
        {
            use crate::sys::{Reach, disk_reads_here, reached};
            let now = || {
                let [a, b, c, d] = [
                    Reach::Program,
                    Reach::Clipboard,
                    Reach::Network,
                    Reach::Disk,
                ]
                .map(reached);
                [a, b, c, d, disk_reads_here()]
            };
            (0..50).any(|_| {
                let before = now();
                scenario();
                now() == before
            })
        }
        #[cfg(not(feature = "testing"))]
        {
            scenario();
            true
        }
    }

    /// A held session of api, docs, notes and web, api highlighted, with
    /// made-up forks of api cloned beside it.
    fn played_app() -> Repos {
        let mut app = grouped_app();
        app.hold_work();
        app.hold_forks(
            "api",
            gitops::ForkList {
                original: "acme/api".into(),
                dest: PathBuf::from("story").join("api-fork"),
                forks: vec![a_fork("bob", 3, 1, true, false)],
                base: Some("acme/main".into()),
                fetched: Some(1_795_392_000),
            },
        );
        app.notice("before", false);
        app
    }

    /// Nothing runs, waits or is queued, and the status line is as it was.
    fn quiet(app: &Repos, what: &str) {
        assert!(!app.busy && !app.fetching, "{what}: busy");
        assert!(app.queue.is_empty(), "{what}: queued");
        assert!(!app.waiting(), "{what}: waiting");
        assert!(app.work_held(), "{what}: held");
        assert_eq!(app.status, "before", "{what}: said something");
    }

    #[test]
    fn without_a_player_the_runs_a_player_could_play_say_the_held_notice() {
        /// What a person asks for, by name.
        type Call = (&'static str, fn(&mut Repos));
        let calls: [Call; 6] = [
            ("update_chosen", Repos::update_chosen),
            ("update_all", Repos::update_all),
            ("update_all_forks", Repos::update_all_forks),
            ("forks menu", |app| app.run_menu(MenuItem::Forks)),
            ("forks menu of docs", |app| {
                app.selected = Some("docs".into());
                app.run_menu(MenuItem::Forks);
            }),
            ("fetch the shown forks", |app| {
                app.open_forks();
                app.update_shown_forks();
            }),
        ];
        for listens in [false, true] {
            for (what, call) in calls {
                let mut app = played_app();
                if listens {
                    // A player that stopped listening is no player.
                    app.held_player(true);
                    app.held_player(false);
                }
                call(&mut app);
                assert_eq!(app.status, HELD, "{what}");
                assert!(
                    app.job.is_none() && app.queue.is_empty() && !app.busy,
                    "{what}"
                );
                assert_eq!(app.take_held_wish(), None, "{what}");
            }
        }
    }

    #[test]
    fn a_held_player_is_handed_each_run_it_can_play_and_nothing_runs() {
        /// What a person asks for, by name, and the wish it hands over.
        type Case = (&'static str, fn(&mut Repos), HeldWish);
        let cases: [Case; 7] = [
            (
                "update the highlighted",
                Repos::update_chosen,
                HeldWish::Update {
                    names: vec!["api".into()],
                    skipped: None,
                },
            ),
            (
                "update the ticked, in their order",
                |app| {
                    app.marked = vec!["web".into(), "docs".into()];
                    app.update_chosen();
                },
                HeldWish::Update {
                    names: vec!["docs".into(), "web".into()],
                    skipped: None,
                },
            ),
            (
                "update all but the one up to date",
                |app| {
                    for repo in &mut app.installed {
                        repo.fetched = true;
                    }
                    app.installed[3].behind = Some(2);
                    app.installed[1].dirty = true;
                    app.installed[1].behind = Some(1);
                    app.installed[0].behind = Some(0);
                    app.installed[2].fetched = false;
                    app.update_all();
                },
                HeldWish::Update {
                    names: vec!["docs".into(), "notes".into(), "web".into()],
                    skipped: Some(1),
                },
            ),
            (
                "update the forks from the menu",
                |app| app.run_menu(MenuItem::Forks),
                HeldWish::ForksOf("api".into()),
            ),
            (
                "fetch the forks on the forks screen",
                |app| {
                    app.open_forks();
                    app.update_shown_forks();
                },
                HeldWish::ForksOf("api".into()),
            ),
            (
                "update all forks",
                Repos::update_all_forks,
                HeldWish::AllForks(vec!["api".into()]),
            ),
            (
                "clone the forks",
                |app| {
                    app.selected = Some("docs".into());
                    app.run_menu(MenuItem::Forks);
                },
                HeldWish::CloneForks("docs".into()),
            ),
        ];
        for (what, call, wish) in cases {
            assert!(
                reaches_nothing(|| {
                    let mut app = played_app();
                    app.held_player(true);
                    let paths: Vec<PathBuf> =
                        app.installed.iter().map(|r| r.path.clone()).collect();
                    let stamp = app.job_stamp();
                    call(&mut app);
                    quiet(&app, what);
                    assert!(app.job.is_none(), "{what}: a run was started");
                    assert_eq!(app.job_stamp(), stamp, "{what}");
                    assert_eq!(
                        app.installed
                            .iter()
                            .map(|r| r.path.clone())
                            .collect::<Vec<_>>(),
                        paths,
                        "{what}"
                    );
                    assert_eq!(app.take_held_wish(), Some(wish.clone()), "{what}");
                    assert_eq!(app.take_held_wish(), None, "{what}: given once");
                }),
                "{what}: reached outside"
            );
        }
    }

    #[test]
    fn a_held_player_is_not_handed_what_a_live_session_would_refuse_or_cannot_name() {
        let mut app = played_app();
        app.held_player(true);
        // Nothing chosen: the live words, no wish.
        app.selected = None;
        app.update_chosen();
        assert_eq!(app.status, "Select a repository first.");
        assert_eq!(app.take_held_wish(), None);
        // Every row up to date: what a live run of them says.
        app.selected = Some("api".into());
        for repo in &mut app.installed {
            repo.fetched = true;
        }
        app.update_all();
        assert_eq!(app.status, "All 4 repositories are up to date.");
        assert_eq!(app.take_held_wish(), None);
        // No forks anywhere: the live words.
        app.held_forks.clear();
        app.update_all_forks();
        assert_eq!(
            app.status,
            "No forks are cloned yet. Clone the forks of a repository first."
        );
        assert_eq!(app.take_held_wish(), None);
        // The forks of several at once have no wish of their own: held.
        app.marked = vec!["api".into(), "docs".into()];
        app.run_menu(MenuItem::Forks);
        assert_eq!(app.status, HELD);
        assert_eq!(app.take_held_wish(), None);
        // What a player cannot play says the notice, player or not.
        app.marked.clear();
        app.status.clear();
        app.open_selected();
        assert_eq!(app.status, HELD);
        app.status.clear();
        app.run_menu(MenuItem::PullRequests);
        assert_eq!(app.status, HELD);
        assert_eq!(app.take_held_wish(), None);
    }

    #[test]
    fn a_player_outside_a_held_session_is_handed_nothing() {
        let mut app = grouped_app();
        app.held_player(true);
        // A live session that is busy queues, as always.
        app.busy = true;
        app.update_chosen();
        assert_eq!(app.queue.len(), 1);
        assert_eq!(app.take_held_wish(), None);
        app.queue.clear();
        app.busy = false;
    }

    #[test]
    fn a_wish_while_a_held_run_plays_is_queued_as_a_live_run_would_be() {
        let mut app = played_app();
        app.held_player(true);
        app.update_chosen();
        let Some(HeldWish::Update { names, .. }) = app.take_held_wish() else {
            panic!("the first wish is handed over");
        };
        app.hold_job(Job::new("Updating api", names, 0));
        app.notice("before", false);
        // Asked again while it plays: queued, with the live words.
        app.selected = Some("docs".into());
        app.update_chosen();
        assert_eq!(
            app.status,
            "Queued: update docs. It starts when the current task is done."
        );
        app.update_all_forks();
        assert_eq!(
            app.status,
            "Queued: fetch the forks of api. 2 tasks are waiting."
        );
        assert!(
            app.queue.is_empty() && !app.busy,
            "the live queue stays empty"
        );
        assert_eq!(app.take_held_wish(), None, "not while the run plays");
        // The run ends well: the queued wishes come, oldest first.
        app.end_held_job(Ok("Updated api.".into()));
        assert_eq!(
            app.take_held_wish(),
            Some(HeldWish::Update {
                names: vec!["docs".into()],
                skipped: None
            })
        );
        app.hold_job(Job::new("Updating docs", vec!["docs".into()], 0));
        assert_eq!(app.take_held_wish(), None);
        // A failed run stays on screen first, as the live queue waits.
        app.end_held_job(Err("docs failed.".into()));
        assert_eq!(app.take_held_wish(), None, "the failed run is on screen");
        app.hide_job();
        assert_eq!(
            app.take_held_wish(),
            Some(HeldWish::AllForks(vec!["api".into()]))
        );
        assert_eq!(app.take_held_wish(), None);
        assert!(app.queue.is_empty() && !app.busy && !app.waiting());
    }

    #[test]
    fn a_cancel_of_a_held_run_goes_to_its_player_and_stops_nothing_else() {
        assert!(reaches_nothing(|| {
            let mut app = played_app();
            app.held_player(true);
            assert!(!app.take_held_cancel(), "no run, no cancel");
            app.cancel_work();
            assert_eq!(app.status, "before", "no run: nothing to say");
            app.hold_job(Job::new("Updating api", vec!["api".into()], 0));
            app.on_msg(Msg::Job(JobEvent::Start(0)));
            app.selected = Some("docs".into());
            app.update_chosen();
            app.notice("before", false);
            let stamp = app.job_stamp();
            app.cancel_work();
            quiet(&app, "cancel");
            let job = app.job.as_ref().unwrap();
            assert!(job.running(), "the run is the player's to end");
            assert!(job.cancelling, "the dialog says it is cancelling");
            assert_eq!(app.job_stamp(), stamp);
            assert!(app.take_held_cancel());
            assert!(!app.take_held_cancel(), "read once");
            // What waited is dropped, as a live cancel drops the queue:
            // with the dialog closed, nothing holds a kept one back.
            app.end_held_job(Err("Cancelled.".into()));
            app.hide_job();
            assert_eq!(app.take_held_wish(), None, "the queued wish is dropped");
            let job = app.job.as_ref().unwrap();
            assert!(job.cancelled && !job.running());
            assert_eq!(app.status, "Cancelled.");
            assert!(!app.status_error);
        }));
        // Without a player, a cancel says the notice as before.
        let mut app = played_app();
        app.hold_job(Job::new("Updating api", vec!["api".into()], 0));
        app.cancel_work();
        assert_eq!(app.status, HELD);
        assert!(!app.take_held_cancel());
        assert!(!app.job.as_ref().unwrap().cancelling);
    }

    #[test]
    fn a_held_run_is_given_only_to_a_held_session_and_starts_afresh() {
        // Live: nothing happens and nothing is said.
        let mut app = grouped_app();
        app.notice("before", false);
        let stamp = app.job_stamp();
        app.hold_job(Job::new("Updating api", vec!["api".into()], 0));
        assert!(app.job.is_none() && app.mode == Mode::List);
        assert_eq!((app.job_stamp(), app.status.as_str()), (stamp, "before"));
        app.end_held_job(Ok("Updated.".into()));
        assert_eq!(app.status, "before");
        // Live with a job of its own: the job is not ended, nothing said.
        let mut job = Job::new("Updating api", vec!["api".into()], 0);
        job.on(JobEvent::Start(0));
        app.job = Some(job);
        app.end_held_job(Ok("Updated.".into()));
        app.held_job_event(JobEvent::Line("not heard".into(), false));
        let job = app.job.as_ref().unwrap();
        assert!(job.running() && job.items[0].output.is_empty());
        assert_eq!(app.status, "before");
        assert!(app.mode == Mode::List);

        // Held: a run of its own in the progress dialog, nothing running.
        assert!(reaches_nothing(|| {
            let mut app = played_app();
            testing::fork_job(&mut app, "api", &[("38 forks, into api-fork", false)]);
            app.hide_job();
            assert!(app.dialog_hidden && app.fork_progress().is_some());
            app.job_close_at = Some(Instant::now() + Duration::from_secs(60));
            let stamp = app.job_stamp();
            app.hold_job(Job::new(
                "Updating 2 repositories",
                vec!["api".into(), "web".into()],
                0,
            ));
            assert_ne!(app.job_stamp(), stamp, "a stamp of its own");
            assert!(app.mode == Mode::Progress);
            assert!(!app.dialog_hidden && app.job_close_at.is_none());
            assert_eq!(app.fork_progress(), None, "not a fetch of forks");
            assert_eq!(app.status, "Updating 2 repositories…");
            assert!(!app.busy && !app.fetching && app.queue.is_empty() && !app.waiting());
            let job = app.job.as_ref().unwrap();
            assert!(job.running() && job.items.len() == 2);
            // Someone in another dialog is not pulled out of it.
            app.end_held_job(Ok("Updated.".into()));
            app.mode = Mode::Settings;
            app.hold_job(Job::new("Updating api", vec!["api".into()], 0));
            assert!(app.mode == Mode::Settings);
        }));
        // A held fetch of forks starts afresh the same way.
        let mut app = played_app();
        app.held_player(true);
        app.hold_job(Job::new("Updating api", vec!["api".into()], 0));
        app.hide_job();
        app.cancel_work();
        let stamp = app.job_stamp();
        app.hold_fork_job("api", &[]);
        assert_ne!(app.job_stamp(), stamp);
        assert!(app.mode == Mode::Progress && !app.dialog_hidden);
        assert!(
            !app.take_held_cancel(),
            "a cancel of the run before is not this one's"
        );
    }

    #[test]
    fn a_held_run_ends_as_a_live_one_shows_it_and_reads_nothing() {
        assert!(reaches_nothing(|| {
            let mut app = played_app();
            let rows: Vec<(PathBuf, Option<u32>)> = app
                .installed
                .iter()
                .map(|r| (r.path.clone(), r.behind))
                .collect();
            let generation = app.generation;
            app.hold_job(Job::new(
                "Updating 2 repositories",
                vec!["api".into(), "web".into()],
                0,
            ));
            app.on_msg(Msg::Job(JobEvent::Start(0)));
            app.on_msg(Msg::Job(JobEvent::Done(0, "updated".into())));
            app.on_msg(Msg::Job(JobEvent::Start(1)));
            app.end_held_job(Ok("Updated 2 repositories.".into()));
            let job = app.job.as_ref().unwrap();
            assert!(!job.running());
            assert_eq!(job.result, Some(Ok("Updated 2 repositories.".into())));
            assert!(app.mode == Mode::Progress, "the dialog waits to be closed");
            assert!(app.job_close_at.is_none() && !app.waiting());
            assert_eq!(app.status, "Updated 2 repositories.");
            assert_eq!(app.generation, generation, "the rows are not read again");
            assert_eq!(
                app.installed
                    .iter()
                    .map(|r| (r.path.clone(), r.behind))
                    .collect::<Vec<_>>(),
                rows
            );
            // Ended, it ends no more, and hears nothing.
            app.end_held_job(Err("late".into()));
            app.held_job_event(JobEvent::Line("late".into(), false));
            assert_eq!(
                app.job.as_ref().unwrap().result,
                Some(Ok("Updated 2 repositories.".into()))
            );
            assert_eq!(app.status, "Updated 2 repositories.");
            assert!(app.job.as_ref().unwrap().items[1].output.is_empty());

            // A failed run: an error, and what ran failed with its reason.
            app.hold_job(Job::new("Updating api", vec!["api".into()], 0));
            app.on_msg(Msg::Job(JobEvent::Start(0)));
            app.end_held_job(Err("api: no network.".into()));
            let job = app.job.as_ref().unwrap();
            assert!(!job.cancelled);
            assert_eq!(job.items[0].note, "api: no network.");
            assert_eq!(app.status, "api: no network.");
            assert!(app.status_error);
            // The core's own word for a cancelled run ends it as one too.
            app.hold_job(Job::new("Updating api", vec!["api".into()], 0));
            app.end_held_job(Err("cancelled".into()));
            assert!(app.job.as_ref().unwrap().cancelled);
            assert_eq!(app.status, "Cancelled.");
            // And so does the spelling that says what was left on the
            // disk: "Cancelled." and what was left, as an error.
            app.hold_job(Job::new("Updating api", vec!["api".into()], 0));
            app.end_held_job(Err("cancelled. api-fork was left.".into()));
            assert!(app.job.as_ref().unwrap().cancelled);
            assert_eq!(app.status, "Cancelled. api-fork was left.");
            assert!(app.status_error);
        }));
    }

    #[test]
    fn a_held_fetch_of_forks_ends_with_its_last_count_and_the_forks_it_was_given() {
        assert!(reaches_nothing(|| {
            let mut app = played_app();
            app.open_forks();
            assert_eq!(app.forks.as_ref().unwrap().fetched(), Some(1_795_392_000));
            let into = PathBuf::from("story").join("api-fork");
            let total = forklines::total(38, &into);
            app.hold_fork_job("api", &[(total.as_str(), false)]);
            // The player feeds it as a worker would.
            app.on_msg(Msg::Job(JobEvent::Line(forklines::fetching(12, 38), true)));
            assert_eq!(app.fork_progress(), fork_fetch(12, 38, None));
            // The story's forks were fetched today: given before the end.
            let mut list = app.held_forks["api"].clone();
            list.fetched = Some(1_795_478_400);
            app.hold_forks("api", list);
            app.hide_job();
            app.on_msg(Msg::Job(JobEvent::Done(0, "fetched".into())));
            app.end_held_job(Ok("Updated the forks.".into()));
            assert_eq!(
                app.fork_progress(),
                fork_fetch(12, 38, None),
                "the last count stays"
            );
            assert_eq!(app.forks.as_ref().unwrap().fetched(), Some(1_795_478_400));
            assert_eq!(
                app.fork_notice(),
                Some(("Updated the forks.", false)),
                "what the run said is news to the overview"
            );
            app.show_job();
            assert!(!app.job.as_ref().unwrap().running());
        }));
    }

    #[test]
    fn a_queued_held_run_keeps_a_hidden_dialog_hidden_as_the_live_queue_does() {
        let mut app = played_app();
        app.held_player(true);
        app.update_chosen();
        let Some(HeldWish::Update { names, skipped }) = app.take_held_wish() else {
            panic!("the first wish is handed over");
        };
        app.hold_job(update_job(names, skipped));
        assert!(app.mode == Mode::Progress, "a fresh run opens its dialog");
        // The person hides the dialog and asks for more while it plays.
        app.hide_job();
        app.selected = Some("docs".into());
        app.update_chosen();
        app.update_all_forks();
        app.end_held_job(Ok(update_one_result("api", false)));
        let Some(HeldWish::Update { names, skipped }) = app.take_held_wish() else {
            panic!("the queued update comes next");
        };
        app.hold_job(update_job(names, skipped));
        assert!(app.mode == Mode::List, "the hidden dialog stays hidden");
        let job = app.job.as_ref().unwrap();
        assert!(job.running() && job.title == "Updating docs");
        assert_eq!(app.status, "Updating docs…");
        // A fetch of forks from the queue stays out of the way too.
        app.end_held_job(Ok(update_one_result("docs", true)));
        let Some(HeldWish::AllForks(names)) = app.take_held_wish() else {
            panic!("the queued fetch of forks comes last");
        };
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        app.hold_forks_job(&names, false, &[]);
        assert!(app.mode == Mode::List && app.job.as_ref().unwrap().running());
        // Shown (`l`), it is there.
        app.show_job();
        assert!(app.mode == Mode::Progress);
        // Hidden again and ended hidden: a fresh press opens its dialog,
        // as a live run begun at once does.
        app.hide_job();
        app.end_held_job(Ok("Updated the forks.".into()));
        app.selected = Some("web".into());
        app.update_chosen();
        let Some(HeldWish::Update { names, skipped }) = app.take_held_wish() else {
            panic!("a fresh wish");
        };
        app.hold_job(update_job(names, skipped));
        assert!(app.mode == Mode::Progress && !app.dialog_hidden);
    }

    #[test]
    fn a_hand_over_leaves_the_ticks_and_the_screen_as_the_live_action_does() {
        /// What a person asks for, by name.
        type Call = (&'static str, fn(&mut Repos));
        let calls: [Call; 3] = [
            ("update_chosen", Repos::update_chosen),
            ("clone the forks", Repos::clone_forks_chosen),
            ("update_all", Repos::update_all),
        ];
        let set_up = |app: &mut Repos| {
            app.marked = vec!["docs".into()];
            app.mode = Mode::Filter;
        };
        for (what, call) in calls {
            // Live and busy, the action queues and starts nothing.
            let mut live = grouped_app();
            live.busy = true;
            set_up(&mut live);
            call(&mut live);
            assert_eq!(live.queue.len(), 1, "{what}: the live one queues");
            let mut held = played_app();
            held.held_player(true);
            set_up(&mut held);
            call(&mut held);
            assert!(held.take_held_wish().is_some(), "{what}");
            assert_eq!(held.marked, live.marked, "{what}: the ticks");
            assert!(held.mode == live.mode, "{what}: the screen");
            // Without a player the ticks stay, as before.
            let mut plain = played_app();
            set_up(&mut plain);
            call(&mut plain);
            assert_eq!(plain.status, HELD, "{what}");
            assert_eq!(plain.marked, ["docs"], "{what}");
        }
    }

    #[test]
    fn a_waiting_wish_no_longer_names_rows_that_were_forgotten() {
        let mut app = played_app();
        app.held_player(true);
        app.update_chosen();
        assert!(app.take_held_wish().is_some());
        app.hold_job(update_job(vec!["api".into()], None));
        app.marked = vec!["docs".into(), "web".into()];
        app.update_chosen();
        app.selected = Some("notes".into());
        app.run_menu(MenuItem::Forks);
        app.selected = Some("web".into());
        app.update_chosen();
        // Forget docs and notes while the run plays.
        app.mode = Mode::ConfirmRemove {
            folders: vec!["docs".into(), "notes".into()],
        };
        app.forget_chosen();
        assert!(
            app.installed
                .iter()
                .all(|repo| repo.folder != "docs" && repo.folder != "notes")
        );
        app.end_held_job(Ok("Updated api.".into()));
        let web = HeldWish::Update {
            names: vec!["web".into()],
            skipped: None,
        };
        assert_eq!(app.take_held_wish(), Some(web.clone()), "docs is not named");
        assert_eq!(
            app.take_held_wish(),
            Some(web),
            "the clone of notes' forks is dropped"
        );
        assert_eq!(app.take_held_wish(), None);
    }

    #[test]
    fn a_held_run_hears_its_events_as_a_workers_and_nothing_else_does() {
        let events = || {
            vec![
                JobEvent::Start(0),
                JobEvent::Steps(1, 3),
                JobEvent::Line("Fetching origin".into(), false),
                JobEvent::Line("Receiving objects: 50%".into(), true),
                JobEvent::Done(0, "updated".into()),
                JobEvent::Start(1),
                JobEvent::Failed(1, "no network".into()),
            ]
        };
        let seen = |app: &Repos| {
            let job = app.job.as_ref().unwrap();
            let items: Vec<_> = job
                .items
                .iter()
                .map(|item| {
                    (
                        item.note.clone(),
                        item.output.clone(),
                        item.progress.clone(),
                        item.steps,
                    )
                })
                .collect();
            (items, job.shown(), job.running())
        };
        let mut by_msg = played_app();
        by_msg.hold_job(update_job(vec!["api".into(), "web".into()], None));
        for event in events() {
            by_msg.on_msg(Msg::Job(event));
        }
        let mut app = played_app();
        // No run yet: nothing hears it.
        app.held_job_event(JobEvent::Start(0));
        assert!(app.job.is_none());
        app.hold_job(update_job(vec!["api".into(), "web".into()], None));
        for event in events() {
            app.held_job_event(event);
        }
        assert_eq!(seen(&app), seen(&by_msg));
        assert!(app.job.as_ref().unwrap().running(), "no event ends a run");
        assert_eq!(app.job.as_ref().unwrap().items[1].note, "no network");
        // A fetch of forks counts from what it hears.
        app.end_held_job(Ok("Updated 1, 1 failed: web".into()));
        let total = forklines::total(38, &PathBuf::from("api-fork"));
        app.hold_forks_job(&["api"], false, &[(total.as_str(), false)]);
        app.held_job_event(JobEvent::Line(forklines::fetching(5, 38), true));
        assert_eq!(app.fork_progress(), fork_fetch(5, 38, None));
        assert!(!app.busy && !app.fetching && !app.waiting());
    }

    #[test]
    fn a_held_fetch_of_forks_is_titled_as_the_live_run_and_may_run_over_several() {
        let mut live = grouped_app();
        live.hold_forks_job(&["api"], true, &[]);
        assert!(live.job.is_none(), "live, nothing is held");
        let mut app = played_app();
        app.hold_forks_job(&["docs"], true, &[]);
        assert_eq!(app.job.as_ref().unwrap().title, "Cloning the forks of docs");
        assert_eq!(app.status, "Cloning the forks of docs…");
        app.end_held_job(Ok("docs has no forks.".into()));
        app.hold_forks_job(
            &["api", "docs"],
            false,
            &[("38 forks, into api-fork", false)],
        );
        let job = app.job.as_ref().unwrap();
        assert_eq!(job.title, "Updating the forks of 2 repositories");
        assert_eq!((job.items.len(), job.shown()), (2, 0));
        assert_eq!(app.fork_progress(), fork_fetch(0, 38, None));
        app.end_held_job(Ok("Updated.".into()));
        app.hold_fork_job("api", &[]);
        assert_eq!(app.job.as_ref().unwrap().title, "Updating the forks of api");
    }

    #[test]
    fn the_sentences_a_run_ends_with_are_the_live_runs() {
        assert_eq!(update_job(vec!["api".into()], None).title, "Updating api");
        let all = update_job(vec!["api".into()], Some(3));
        assert_eq!(
            (all.title.as_str(), all.skipped),
            ("Updating 1 repository", 3)
        );
        let two = update_job(vec!["api".into(), "web".into()], None);
        assert_eq!(
            (two.title.as_str(), two.skipped),
            ("Updating 2 repositories", 0)
        );
        assert_eq!(update_one_result("api", true), "api is already up to date.");
        assert_eq!(update_one_result("api", false), "Updated api.");
        assert_eq!(
            update_batch_result(0, 4, &[], 4),
            Ok("All 4 repositories are up to date.".into())
        );
        assert_eq!(update_batch_result(2, 0, &[], 2), Ok("Updated 2.".into()));
        assert_eq!(
            update_batch_result(2, 3, &[], 5),
            Ok("Updated 2. 3 already up to date.".into())
        );
        assert_eq!(
            update_batch_result(1, 1, &["web".into(), "docs".into()], 4),
            Err("Updated 1, 2 failed: web, docs".into())
        );
        assert_eq!(
            forks_title(&["api".into()], true),
            "Cloning the forks of api"
        );
        assert_eq!(
            forks_title(&["api".into(), "web".into()], false),
            "Updating the forks of 2 repositories"
        );
        let saved = gitops::ForksSaved {
            created: false,
            fetched: 12,
            unchanged: 25,
            gone: 1,
            failed: vec!["bob/api".into()],
            folders: 3,
            branches: 90,
            pulls: 7,
        };
        let mut tally = ForksTally::default();
        tally.add(&saved);
        assert_eq!(
            tally,
            ForksTally {
                fetched: 12,
                kept: 26,
                gone: 1,
                missed: 1
            }
        );
        let dest = Path::new("api-fork");
        assert_eq!(
            forks_result(&["api".into()], tally, Some((dest, &saved))),
            "Forks of api: 38 in api-fork, 12 fetched now, 3 with changes and a folder. \
             90 branches, 7 pull requests. 1 could not be fetched. \
             1 are no longer on GitHub and were left as they are."
        );
        assert_eq!(
            forks_result(&["api".into(), "web".into()], tally, Some((dest, &saved))),
            "Forks of 2 repositories: 38 in the -fork folders beside the repositories, \
             12 fetched now. 1 could not be fetched. \
             1 are no longer on GitHub and were left as they are."
        );
        assert_eq!(
            forks_result(&["api".into()], ForksTally::default(), None),
            "api has no forks."
        );
        assert_eq!(
            forks_failed_result(tally, &["web".into()]),
            "Forks: 12 fetched, 26 unchanged, 1 failed: web"
        );
        assert_eq!(
            queued_words("update api", 1),
            "Queued: update api. It starts when the current task is done."
        );
        assert_eq!(
            queued_words("update api", 3),
            "Queued: update api. 3 tasks are waiting."
        );
        assert_eq!(CANCELLED, "Cancelled.");
        assert_eq!(
            finished_words(Err("cancelled".into()), true, false),
            (CANCELLED.to_string(), false)
        );
    }

    #[test]
    fn a_filter_matches_as_lowercasing_the_whole_text_would() {
        let texts = [
            "Api",
            "API-Gateway",
            "devassist",
            "Ünïcode-Straße",
            "feature/Login",
            "",
            "ab",
            "İstanbul",
            "ΣΟΦΙΑ",
        ];
        let filters = [
            "api",
            "gate",
            "",
            "straße",
            "login",
            "x",
            "abc",
            "i̇stan",
            "σοφια",
            "b",
        ];
        for text in texts {
            for filter in filters {
                let filter = filter.to_lowercase();
                assert_eq!(
                    lower_contains(text, &filter),
                    text.to_lowercase().contains(&filter),
                    "{text:?} {filter:?}"
                );
            }
        }
    }

    /// `count` clones, the first `behind` of them behind.
    fn clones(count: usize, behind: usize) -> Repos {
        let mut app = Repos::empty(test_settings());
        for index in 0..count {
            let mut repo = installed("acme", &format!("repo{index}"));
            if index < behind {
                repo.behind = Some(2);
                repo.total_behind = 3;
            }
            app.installed.push(repo);
        }
        app
    }

    #[test]
    fn the_tool_summary_counts_clones_and_those_behind() {
        assert_eq!(clones(1, 0).tool_summary(), "1 clone");
        assert_eq!(clones(12, 0).tool_summary(), "12 clones");
        assert_eq!(clones(12, 2).tool_summary(), "12 clones · 2 behind");
        assert_eq!(clones(1, 1).tool_summary(), "1 clone · 1 behind");
        assert_eq!(clones(0, 0).tool_summary(), "0 clones");
        // Behind on another branch than the one checked out counts too.
        let mut app = clones(3, 0);
        app.installed[2].total_behind = 1;
        assert_eq!(app.tool_summary(), "3 clones · 1 behind");
    }

    /// `clones(count, behind)` after a fetch that reached a remote.
    fn fetched_clones(count: usize, behind: usize) -> Repos {
        let mut app = clones(count, behind);
        app.fetched_at = Some(Instant::now());
        app
    }

    #[test]
    fn before_any_fetch_the_headline_says_how_many_clones_and_never_up_to_date() {
        assert_eq!(clones(12, 0).home_headline(), "You have 12 clones");
        assert_eq!(clones(1, 0).home_headline(), "You have 1 clone");
        // What is known to be behind is said all the same.
        assert_eq!(
            clones(12, 2).home_headline(),
            "2 of your 12 clones are behind"
        );
        assert_eq!(clones(1, 1).home_headline(), "Your clone is behind");
        assert_eq!(clones(0, 0).home_headline(), "No clones yet");
        // While the first check runs it is still checking.
        let mut app = clones(12, 0);
        app.fetching = true;
        assert_eq!(app.home_headline(), "Checking your clones…");
    }

    #[test]
    fn the_headline_names_how_many_are_behind_and_has_words_for_one_none_and_nothing() {
        assert_eq!(
            clones(12, 2).home_headline(),
            "2 of your 12 clones are behind"
        );
        assert_eq!(
            clones(12, 1).home_headline(),
            "1 of your 12 clones is behind"
        );
        assert_eq!(
            fetched_clones(12, 0).home_headline(),
            "Your 12 clones are up to date"
        );
        assert_eq!(
            fetched_clones(1, 0).home_headline(),
            "Your clone is up to date"
        );
        assert_eq!(clones(1, 1).home_headline(), "Your clone is behind");
        assert_eq!(clones(0, 0).home_headline(), "No clones yet");
        assert_eq!(
            clones(12, 2).home_state(),
            ("12 clones, 2 behind".to_string(), true)
        );
        assert_eq!(clones(12, 0).home_state(), ("12 clones".to_string(), false));
        assert_eq!(clones(1, 0).home_state(), ("1 clone".to_string(), false));
        assert_eq!(
            clones(0, 0).home_state(),
            ("No clones yet".to_string(), false)
        );
        // While the first check runs: the rows are not known yet.
        let mut app = clones(12, 2);
        app.fetching = true;
        assert_eq!(app.home_headline(), "Checking your clones…");
        app.fetching = false;
        app.status_pending = 3;
        assert_eq!(app.home_headline(), "Checking your clones…");
        // A later check leaves the counts on show.
        app.fetched_at = Some(Instant::now());
        app.fetching = true;
        assert_eq!(app.home_headline(), "2 of your 12 clones are behind");
        // With no clones there is nothing to check.
        let mut none = clones(0, 0);
        none.fetching = true;
        assert_eq!(none.home_headline(), "No clones yet");
    }

    #[test]
    fn fetched_words_count_minutes_and_hours_and_say_when_nothing_was_fetched() {
        let mut app = grouped_app();
        let now = Instant::now();
        assert_eq!(app.fetched_words(now), "Not fetched yet.");
        let at = now;
        app.fetched_at = Some(at);
        let after = |secs: u64| at + Duration::from_secs(secs);
        assert_eq!(app.fetched_words(after(0)), "Fetched just now.");
        assert_eq!(app.fetched_words(after(59)), "Fetched just now.");
        assert_eq!(app.fetched_words(after(60)), "Fetched 1 minute ago.");
        assert_eq!(app.fetched_words(after(125)), "Fetched 2 minutes ago.");
        assert_eq!(app.fetched_words(after(3599)), "Fetched 59 minutes ago.");
        assert_eq!(app.fetched_words(after(3600)), "Fetched 1 hour ago.");
        assert_eq!(
            app.fetched_words(after(3 * 3600 + 59 * 60)),
            "Fetched 3 hours ago."
        );
        // A clock that reads earlier than the fetch says just now.
        app.fetched_at = Some(after(10));
        assert_eq!(app.fetched_words(at), "Fetched just now.");

        // A fetch that reached a remote sets it; a local read does not.
        let mut app = grouped_app();
        land_round(&mut app, &[false]);
        assert_eq!(app.fetched_words(Instant::now()), "Not fetched yet.");
        app.fetching = true;
        land_round(&mut app, &[false, true]);
        assert!(!app.fetching);
        assert_eq!(app.fetched_words(Instant::now()), "Fetched just now.");

        // A held core is told; a live one is not.
        let mut held = played_app();
        held.hold_fetched(Duration::from_secs(120));
        assert_eq!(held.fetched_words(Instant::now()), "Fetched 2 minutes ago.");
        let mut live = grouped_app();
        live.hold_fetched(Duration::from_secs(120));
        assert_eq!(live.fetched_words(Instant::now()), "Not fetched yet.");
    }

    /// Lands a round of status checks on `app`, one per entry, each
    /// saying whether its fetch reached the remote (false with a warning,
    /// as `gitops::check` says a fetch that failed).
    fn land_round(app: &mut Repos, fetched: &[bool]) {
        app.round_fetched = 0;
        app.status_pending = fetched.len();
        for fetched in fetched {
            app.on_msg(Msg::Status {
                generation: app.generation,
                folder: "api".into(),
                check: gitops::RepoCheck {
                    info: Err("not read".into()),
                    warning: (!fetched).then(|| "could not reach github.com".to_string()),
                    fetched: *fetched,
                    pulls: None,
                },
            });
        }
    }

    #[test]
    fn a_fetch_that_reached_no_remote_says_nothing_was_fetched_and_keeps_an_earlier_time() {
        let mut app = grouped_app();
        app.fetching = true;
        land_round(&mut app, &[false, false, false]);
        assert!(!app.fetching);
        assert_eq!(app.fetched_words(Instant::now()), "Not fetched yet.");
        // The first check is over: the headline counts what is known, and
        // claims no "up to date" that no fetch has shown.
        assert_eq!(app.home_headline(), "You have 4 clones");
        // An earlier good fetch is kept, not cleared.
        let earlier = Instant::now();
        app.fetched_at = Some(earlier);
        app.fetching = true;
        land_round(&mut app, &[false, false]);
        assert_eq!(app.fetched_at, Some(earlier));
        // A round where some rows reached their remote counts as fetched.
        app.fetching = true;
        land_round(&mut app, &[false, true, false]);
        assert!(app.fetched_at.is_some_and(|at| at > earlier));
    }

    #[test]
    fn a_cancelled_fetch_says_nothing_was_fetched_and_keeps_an_earlier_time() {
        let mut app = grouped_app();
        app.fetching = true;
        app.round_fetched = 2;
        app.round_ended(true);
        assert!(!app.fetching);
        assert_eq!(app.status, "Cancelled.");
        assert_eq!(app.fetched_words(Instant::now()), "Not fetched yet.");
        let earlier = Instant::now();
        app.fetched_at = Some(earlier);
        app.fetching = true;
        app.round_fetched = 2;
        app.round_ended(true);
        assert_eq!(app.fetched_at, Some(earlier));
        // The same round not cancelled is a fetch.
        app.fetching = true;
        app.round_fetched = 2;
        app.round_ended(false);
        assert!(app.fetched_at.is_some_and(|at| at > earlier));
    }

    #[test]
    fn a_run_of_one_item_says_its_own_steps_and_percentage() {
        let now = |app: &Repos| match app.running().into_iter().next().map(|row| row.state) {
            Some(RunState::Now { words, count, .. }) => (words, count),
            other => panic!("no run: {other:?}"),
        };
        let mut app = played_app();
        app.hold_job(Job::new(
            "Updating customer-portal-i18n",
            vec!["customer-portal-i18n".into()],
            0,
        ));
        // Starting: nothing said yet.
        assert_eq!(now(&app), ("Working".into(), "0 of 1".into()));
        app.held_job_event(JobEvent::Start(0));
        assert_eq!(now(&app), ("Working".into(), "0 of 1".into()));
        // A percentage, no steps yet.
        app.held_job_event(JobEvent::Line(
            "Receiving objects:  50% (133/266)".into(),
            true,
        ));
        assert_eq!(
            now(&app),
            ("Receiving objects, 50%".into(), "0 of 1".into())
        );
        // Steps known.
        app.held_job_event(JobEvent::Steps(133, 266));
        assert_eq!(
            now(&app),
            ("Receiving objects, 50%".into(), "133 of 266".into())
        );
        // Cancelling: the summary's words, the steps still counted.
        app.held_player(true);
        app.cancel_work();
        assert_eq!(now(&app), ("■ Cancelling…".into(), "133 of 266".into()));
        // Ended: no row.
        app.end_held_job(Err("cancelled".into()));
        assert!(app.running().is_empty());
        // Steps without a percentage: the phase, the steps.
        let mut app = played_app();
        let mut job = Job::new("Fetching the forks of api", vec!["api".into()], 0);
        job.on(JobEvent::Start(0));
        job.on(JobEvent::Steps(3, 38));
        app.hold_job(job);
        assert_eq!(now(&app), ("Working".into(), "3 of 38".into()));
    }

    #[test]
    fn first_upper_takes_empty_and_any_letter() {
        assert_eq!(first_upper(""), "");
        assert_eq!(first_upper("update api"), "Update api");
        assert_eq!(first_upper("ßtraße"), "SStraße");
        assert_eq!(first_upper("éclair"), "Éclair");
    }

    /// The titles of `running()` and whether each waits.
    fn rows(app: &Repos) -> Vec<(String, bool)> {
        app.running()
            .into_iter()
            .map(|row| (row.title, row.state == RunState::Waiting))
            .collect()
    }

    #[test]
    fn running_lists_the_run_first_then_what_waits_in_order() {
        let mut app = grouped_app();
        assert!(app.running().is_empty());
        let mut job = Job::new(
            "Updating 3 repositories",
            vec!["api".into(), "docs".into(), "web".into()],
            0,
        );
        job.on(JobEvent::Start(0));
        job.on(JobEvent::Done(0, "updated".into()));
        job.on(JobEvent::Start(1));
        start_run(&mut app, job);
        app.queue.push_back(Queued::Update(vec!["notes".into()]));
        app.queue.push_back(Queued::Refresh);
        let running = app.running();
        assert_eq!(
            running[0],
            Running {
                title: "Updating 3 repositories".into(),
                // A run of several says which of how many runs once, in its words as the dialog's line says
                // them; it has no count of its own.
                state: RunState::Now {
                    fraction: 1.0 / 3.0,
                    words: "2 of 3  docs".into(),
                    count: String::new(),
                    cancelling: false,
                },
            }
        );
        assert_eq!(
            rows(&app),
            vec![
                ("Updating 3 repositories".to_string(), false),
                ("Update notes".to_string(), true),
                ("Refresh".to_string(), true),
            ]
        );
        // A run that ended is not running: only what waits is listed.
        if let Some(job) = app.job.as_mut() {
            job.finish(Ok("Updated 3.".into()), false);
        }
        assert_eq!(
            rows(&app),
            vec![
                ("Update notes".to_string(), true),
                ("Refresh".to_string(), true)
            ]
        );
        // A run of one that says no percentage has an empty bar.
        let mut app = grouped_app();
        let mut job = Job::new("Updating api", vec!["api".into()], 0);
        job.on(JobEvent::Start(0));
        start_run(&mut app, job);
        let RunState::Now {
            fraction, count, ..
        } = &app.running()[0].state
        else {
            panic!("the run runs");
        };
        assert_eq!((*fraction, count.as_str()), (0.0, "0 of 1"));
    }

    /// `app`'s rows of what runs and waits, each as its title and whether
    /// it is work without a job.
    fn working_rows(app: &Repos) -> Vec<(String, bool)> {
        app.running()
            .into_iter()
            .map(|row| (row.title, row.state == RunState::Working))
            .collect()
    }

    #[test]
    fn a_fetch_without_a_job_is_listed_first_in_the_words_it_began_with() {
        // The fetch at start and a refresh: the core fetches, no job runs.
        let mut app = grouped_app();
        app.fetching = true;
        assert_eq!(app.running_len(), 1);
        assert_eq!(
            working_rows(&app),
            vec![(checking_words(app.installed.len()), true)]
        );
        assert_eq!(checking_words(4), "Checking 4 repositories…");
        // What is queued behind it waits for it, under it.
        app.submit(Queued::Update(vec!["notes".into()]));
        assert_eq!(app.waiting_count(), 1);
        assert_eq!(
            working_rows(&app),
            vec![
                ("Checking 4 repositories…".to_string(), true),
                ("Update notes".to_string(), false),
            ]
        );
        assert_eq!(app.running_at(1..2)[0].state, RunState::Waiting);
        // The fetch over: what waited is first.
        app.fetching = false;
        assert_eq!(
            working_rows(&app),
            vec![("Update notes".to_string(), false)]
        );
    }

    #[test]
    fn a_deletion_from_disk_is_listed_in_the_words_it_began_with() {
        let mut app = grouped_app();
        // An update ran and ended; then a deletion, which has no job.
        let mut job = Job::new("Updating api", vec!["api".into()], 0);
        job.finish(Ok("Updated api.".into()), false);
        app.job = Some(job);
        app.start_job("Removing api…".into(), None, |_| Ok("Removed api.".into()));
        assert_eq!(app.status, "Removing api…");
        assert_eq!(app.running_len(), 1);
        assert_eq!(
            working_rows(&app),
            vec![("Removing api…".to_string(), true)]
        );
        // A run with a job is its own row, not this one.
        app.start_job(
            "Updating web…".into(),
            Some(Job::new("Updating web", vec!["web".into()], 0)),
            |_| Ok("Done.".into()),
        );
        assert_eq!(
            working_rows(&app),
            vec![("Updating web".to_string(), false)]
        );
        assert!(matches!(app.running()[0].state, RunState::Now { .. }));
    }

    #[test]
    fn the_automatic_pull_is_listed_in_the_words_it_began_with() {
        // No rows: its end reads none again.
        let mut app = Repos::empty(test_settings());
        app.watch_begins("api".into());
        assert_eq!(app.status, format!("{WATCH_LABEL} api…"));
        assert_eq!(
            working_rows(&app),
            vec![(format!("{WATCH_LABEL} api…"), true)]
        );
        app.queue.push_back(Queued::Refresh);
        assert_eq!(
            working_rows(&app),
            vec![
                ("Auto-pull: checking api…".to_string(), true),
                ("Refresh".to_string(), false),
            ]
        );
        // Over, it leaves the list.
        app.on_watched(Vec::new(), Vec::new());
        assert_eq!(working_rows(&app), vec![("Refresh".to_string(), false)]);
    }

    #[test]
    fn a_held_core_does_no_work_without_a_job() {
        let mut app = played_app();
        app.held_player(true);
        app.update_chosen();
        app.refresh();
        app.hold_job(Job::new("Updating api", vec!["api".into()], 0));
        app.hold_waiting(HeldWish::ForksOf("api".into()));
        assert!(!app.busy && !app.fetching);
        assert!(
            !app.running()
                .iter()
                .any(|row| row.state == RunState::Working),
            "{:?}",
            app.running()
        );
    }

    #[test]
    fn cancel_all_on_a_held_core_with_wishes_and_no_run_is_not_silent() {
        // Without a player: the held notice, as for every held action, and
        // nothing dropped.
        let mut app = played_app();
        app.hold_waiting(HeldWish::ForksOf("api".into()));
        app.cancel_work();
        assert_eq!(app.status, HELD);
        assert_eq!(app.waiting_count(), 1);
        // With one: what waits is dropped, as a live cancel drops the queue.
        let mut app = played_app();
        app.held_player(true);
        app.hold_waiting(HeldWish::ForksOf("api".into()));
        app.cancel_work();
        assert_eq!(app.status, "before");
        assert_eq!(app.waiting_count(), 0);
        assert!(!app.take_held_cancel(), "no run to cancel");
    }

    #[test]
    fn a_held_core_lists_its_waiting_wishes_too() {
        let mut app = played_app();
        app.held_player(true);
        app.update_chosen();
        let Some(HeldWish::Update { names, .. }) = app.take_held_wish() else {
            panic!("the first wish is handed over");
        };
        app.hold_job(Job::new("Updating api", names, 0));
        app.selected = Some("docs".into());
        app.update_chosen();
        assert_eq!(
            app.status,
            "Queued: update docs. It starts when the current task is done."
        );
        app.update_all_forks();
        app.update_all();
        assert_eq!(
            rows(&app),
            vec![
                ("Updating api".to_string(), false),
                ("Update docs".to_string(), true),
                ("Fetch the forks of api".to_string(), true),
                ("Update all".to_string(), true),
            ]
        );
    }

    #[test]
    fn a_story_gives_a_held_core_a_waiting_wish_silently_and_a_live_one_nothing() {
        let mut app = played_app();
        app.hold_job(Job::new("Updating api", vec!["api".into()], 0));
        let (status, stamp, marked) = (app.status.clone(), app.status_stamp(), app.marked.clone());
        let wish = || HeldWish::Update {
            names: vec!["docs".into()],
            skipped: None,
        };
        app.hold_waiting(wish());
        assert_eq!(
            rows(&app),
            vec![
                ("Updating api".to_string(), false),
                ("Update docs".to_string(), true),
            ]
        );
        assert_eq!(app.waiting_count(), 1);
        // Nothing is said, nothing else changes, and no player is asked to listen.
        assert_eq!(
            (app.status.clone(), app.status_stamp(), app.marked.clone()),
            (status, stamp, marked)
        );
        assert_eq!(app.take_held_wish(), None, "the run still plays");
        // A live core is given nothing.
        let mut live = grouped_app();
        live.hold_waiting(wish());
        assert_eq!(live.waiting_count(), 0);
    }

    #[test]
    fn home_words_say_in_one_walk_what_the_headline_the_state_and_the_fetch_say() {
        let now = Instant::now();
        let mut cases = vec![
            clones(12, 2),
            clones(12, 1),
            clones(12, 0),
            fetched_clones(12, 0),
            fetched_clones(1, 0),
            clones(1, 1),
            clones(0, 0),
        ];
        let mut checking = clones(12, 0);
        checking.fetching = true;
        cases.push(checking);
        for app in &cases {
            let (state, behind) = app.home_state();
            assert_eq!(
                app.home_words(now),
                HomeWords {
                    headline: app.home_headline(),
                    state,
                    behind,
                    fetched: app.fetched_words(now),
                }
            );
        }
    }

    #[test]
    fn the_fetched_words_next_change_at_the_next_minute_and_after_an_hour_at_the_next_hour() {
        let next = |secs: u64| fetched_words_change(Duration::from_secs(secs)).as_secs();
        assert_eq!(next(0), 60);
        assert_eq!(next(61), 59);
        assert_eq!(next(3_599), 1);
        assert_eq!(next(3_600), 3_600);
        assert_eq!(next(5_400), 1_800);
        // The words do change there, and not before.
        let mut app = grouped_app();
        let at = Instant::now();
        app.fetched_at = Some(at);
        for secs in [0, 61, 3_599, 3_600, 5_400] {
            let now = at + Duration::from_secs(secs);
            let change = app.fetched_words_change(now).unwrap();
            assert_eq!(
                app.fetched_words(now + change - Duration::from_secs(1)),
                app.fetched_words(now)
            );
            assert_ne!(app.fetched_words(now + change), app.fetched_words(now));
        }
        assert_eq!(grouped_app().fetched_words_change(at), None);
    }

    #[test]
    fn a_part_of_the_running_list_is_the_same_slice_of_the_whole() {
        let mut app = played_app();
        app.hold_job(Job::new("Updating api", vec!["api".into()], 0));
        app.queue.push_back(Queued::Refresh);
        app.queue.push_back(Queued::UpdateAll);
        app.hold_waiting(HeldWish::ForksOf("api".into()));
        app.hold_waiting(HeldWish::Update {
            names: vec!["docs".into()],
            skipped: None,
        });
        let mut idle = played_app();
        idle.queue.push_back(Queued::Refresh);
        let mut working = grouped_app();
        working.fetching = true;
        working.queue.push_back(Queued::Refresh);
        working.queue.push_back(Queued::UpdateAll);
        assert_eq!(working.running_len(), 3);
        for app in [&app, &idle, &grouped_app(), &working] {
            let whole = app.running();
            assert_eq!(app.running_len(), whole.len());
            assert_eq!(app.running_at(0..app.running_len()), whole);
            for start in 0..=whole.len() + 2 {
                for end in start..=whole.len() + 2 {
                    let clipped = start.min(whole.len())..end.min(whole.len());
                    assert_eq!(
                        app.running_at(start..end),
                        whole[clipped].to_vec(),
                        "{start}..{end}"
                    );
                }
            }
        }
        assert_eq!(app.running_len(), 5);
    }

    #[test]
    fn waiting_count_is_the_number_of_waiting_rows() {
        let waiting = |app: &Repos| {
            app.running()
                .iter()
                .filter(|row| row.state == RunState::Waiting)
                .count()
        };
        let mut app = grouped_app();
        assert_eq!(app.waiting_count(), 0);
        app.queue.push_back(Queued::Refresh);
        app.queue.push_back(Queued::UpdateAll);
        assert_eq!((app.waiting_count(), waiting(&app)), (2, 2));
        let mut held = played_app();
        held.held_player(true);
        held.update_chosen();
        let Some(HeldWish::Update { names, .. }) = held.take_held_wish() else {
            panic!("the first wish is handed over");
        };
        held.hold_job(Job::new("Updating api", names, 0));
        held.update_all_forks();
        assert_eq!((held.waiting_count(), waiting(&held)), (1, 1));
        assert_eq!(held.running().len(), 2);
    }

    #[test]
    fn a_cancelling_run_says_so() {
        let mut app = played_app();
        app.held_player(true);
        app.update_chosen();
        let Some(HeldWish::Update { names, .. }) = app.take_held_wish() else {
            panic!("the first wish is handed over");
        };
        let mut job = Job::new("Updating api", names, 0);
        job.on(JobEvent::Start(0));
        app.hold_job(job);
        app.update_all_forks();
        app.cancel_work();
        let running = app.running();
        assert_eq!(running.len(), 1, "what waited is dropped");
        let RunState::Now {
            words, cancelling, ..
        } = &running[0].state
        else {
            panic!("the run still runs");
        };
        assert!(*cancelling);
        assert_eq!(words, "■ Cancelling…");
        assert_eq!(WAITS, "Waits for the task above");
        assert_eq!(NOTHING_RUNS, "Nothing is running.");
    }

    #[test]
    fn show_job_without_a_run_says_the_sentence_a_front_end_can_read() {
        let mut app = grouped_app();
        assert!(app.job.is_none());
        app.show_job();
        assert_eq!(app.status, NOTHING_UPDATED);
        assert_eq!(NOTHING_UPDATED, "Nothing has been updated or cloned yet.");
        assert!(app.mode == Mode::List, "no dialog without a run");
    }

    #[test]
    fn a_heading_says_how_many_tasks_are_queued_after_it() {
        assert_eq!(
            with_queued("Updating 2 repositories", 0),
            "Updating 2 repositories"
        );
        assert_eq!(
            with_queued("Updating 2 repositories", 1),
            "Updating 2 repositories · 1 queued"
        );
        assert_eq!(with_queued("2 of 3 · web", 12), "2 of 3 · web · 12 queued");
    }

    #[test]
    fn a_taller_view_pulls_a_scrolled_back_output_down_to_fill_it() {
        let mut app = Repos::empty(test_settings());
        app.hold_work();
        let mut job = Job::new("Updating", vec!["api".into()], 0);
        job.on(JobEvent::Start(0));
        for index in 0..500 {
            job.on(JobEvent::Line(format!("line {index}"), false));
        }
        app.job = Some(job);
        // Scrolled back to the oldest line in a view of seven.
        app.set_job_view(7);
        app.scroll_job(1000);
        assert_eq!(app.job.as_ref().unwrap().scroll, 493);
        // A view of 25: it ends 24 lines under the oldest, no empty row.
        app.set_job_view(25);
        assert_eq!(app.job.as_ref().unwrap().scroll, 475);
        // A smaller view again leaves the scroll where it is.
        app.set_job_view(7);
        assert_eq!(app.job.as_ref().unwrap().scroll, 475);
        // A short output scrolled to its oldest: a view taller than it shows
        // all of it, the newest at the bottom.
        let mut job = Job::new("Updating", vec!["web".into()], 0);
        job.on(JobEvent::Start(0));
        for index in 0..10 {
            job.on(JobEvent::Line(format!("line {index}"), false));
        }
        app.job = Some(job);
        app.set_job_view(7);
        app.scroll_job(1000);
        assert_eq!(app.job.as_ref().unwrap().scroll, 3);
        app.set_job_view(25);
        assert_eq!(app.job.as_ref().unwrap().scroll, 0);
    }

    /// What a test's ask answers: a made-up account, through `GH_TOKEN`.
    fn made_up_sign_in() -> github::SignedIn {
        github::SignedIn::As {
            login: "octo".into(),
            source: github::TokenSource::GhToken,
        }
    }

    #[test]
    fn who_is_signed_in_is_asked_once_on_the_worker() {
        static ASKS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        fn counted() -> github::SignedIn {
            ASKS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            made_up_sign_in()
        }
        let mut app = Repos::offline(test_settings());
        testing::sign_in_source(&mut app, counted);
        assert_eq!(*app.signed_in(), github::SignedIn::NotAsked);
        assert!(!app.waiting());
        app.ask_who_is_signed_in();
        assert_eq!(*app.signed_in(), github::SignedIn::Asking);
        // The window does not hurry for it: its usual tick takes the answer in.
        assert!(!app.waiting(), "asking keeps the window busy");
        let deadline = Instant::now() + Duration::from_secs(10);
        while *app.signed_in() == github::SignedIn::Asking && Instant::now() < deadline {
            app.drain();
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(*app.signed_in(), made_up_sign_in());
        // Asked again: nothing more is asked.
        app.ask_who_is_signed_in();
        app.ask_who_is_signed_in();
        std::thread::sleep(Duration::from_millis(20));
        app.drain();
        assert_eq!(ASKS.load(std::sync::atomic::Ordering::SeqCst), 1);
        assert_eq!(*app.signed_in(), made_up_sign_in());
    }

    #[test]
    fn a_new_repos_in_a_test_asks_nobody_who_is_signed_in() {
        let mut answer = github::SignedIn::NotAsked;
        assert!(reaches_nothing(|| {
            let mut app = Repos::offline(test_settings());
            app.ask_who_is_signed_in();
            let deadline = Instant::now() + Duration::from_secs(10);
            while *app.signed_in() == github::SignedIn::Asking && Instant::now() < deadline {
                app.drain();
                std::thread::sleep(Duration::from_millis(2));
            }
            answer = app.signed_in().clone();
        }));
        assert_eq!(answer, github::SignedIn::No);
    }

    #[test]
    fn a_held_session_answers_what_was_set_and_asks_nothing() {
        fn never() -> github::SignedIn {
            panic!("a held session asked who is signed in")
        }
        let mut answers = Vec::new();
        assert!(reaches_nothing(|| {
            let mut app = Repos::offline(test_settings());
            testing::sign_in_source(&mut app, never);
            app.hold_work();
            app.ask_who_is_signed_in();
            let unset = app.signed_in().clone();
            let mut app = Repos::offline(test_settings());
            testing::sign_in_source(&mut app, never);
            app.hold_work();
            app.hold_signed_in(made_up_sign_in());
            app.ask_who_is_signed_in();
            assert!(!app.waiting() && !app.busy);
            answers = vec![unset, app.signed_in().clone()];
        }));
        assert_eq!(answers, [github::SignedIn::NotAsked, made_up_sign_in()]);
        // GitHub held (a test of real checkouts): the same.
        let mut app = Repos::offline(test_settings());
        testing::sign_in_source(&mut app, never);
        testing::hold_github(&mut app);
        app.hold_signed_in(github::SignedIn::No);
        app.ask_who_is_signed_in();
        assert_eq!(*app.signed_in(), github::SignedIn::No);
    }

    #[test]
    fn the_window_says_pull_requests_come_with_the_next_fetch_and_the_terminal_adds_its_key() {
        assert_eq!(
            PULLS_NEXT_FETCH,
            "Pull requests are saved with the next fetch."
        );
        let mut app = Repos::offline(test_settings());
        app.hold_work();
        let stamp = app.status_stamp();
        app.say(PULLS_NEXT_FETCH, false);
        assert_eq!(
            (app.status.as_str(), app.status_error, app.status_stamp()),
            (PULLS_NEXT_FETCH, false, stamp + 1)
        );
        assert_eq!(
            format!(
                "Settings saved. {}: press r.",
                PULLS_NEXT_FETCH.trim_end_matches('.')
            ),
            "Settings saved. Pull requests are saved with the next fetch: press r."
        );
        assert_eq!(watching_words(0), "No repository is watched");
        assert_eq!(watching_words(1), "Watching 1 repository");
        assert_eq!(watching_words(3), "Watching 3 repositories");
    }
}
