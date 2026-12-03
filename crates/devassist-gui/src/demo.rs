//! The drawing's story, as the core holds it: twelve repositories in four groups, with their pull requests,
//! ticks and watch, for screenshots and for comparing the window with the design. Nothing here reads a disk or
//! asks a network.
//!
//! The values are those of the design's scripts (`v2-data.mjs`, and the `pulls` table, the renamed
//! `customer-portal-i18n` of `v5-app.mjs`; the paths are the full ones of `v2-data.mjs`, the table shortens them), mapped onto the core's own
//! rows so that the core's own words (`sync_label`, `remote_label`, `state_label`) give the drawing's.

use std::collections::HashMap;
use std::path::PathBuf;

use devassist_core::config::Settings;
use devassist_core::repos::forklines;
use devassist_core::repos::forks::ForkState;
use devassist_core::repos::github::{PullCounts, RemoteRepo, SignedIn, TokenSource};
use devassist_core::repos::gitops::{self, ForkInfo, ForkList, LocalRepo, PendingPulls};
use devassist_core::repos::state::{Action, MenuItem, MigrateItem, Repos};
use devassist_core::task::job::{Job, JobEvent};

/// The folder, under the system's temporary folder, of the demo's settings path, which is never written.
const SETTINGS_FOLDER: &str = "devassist-gui-demo";
/// The settings file's name in it.
const SETTINGS_FILE: &str = "devassist.toml";
/// The account every demo repository belongs to.
const OWNER: &str = "acme";
/// What the demo says when it has loaded: a fixed picture, not a computed state.
const STATUS: &str = "12 installed. 2 are behind. 1 has new commits on other branches.";
/// What the one that failed says.
const NOT_FOUND: &str = "Not found on GitHub";

/// A repository's pull requests: open, merged, closed without a merge, new to the clone, changed since saved.
type Pulls = (u32, u32, u32, u32, u32);

/// What GitHub says of a repository without pull requests: counts of zero, which the table reads as "None". Every
/// repository of the drawing but the one GitHub does not know has counts.
const NO_PULLS: Pulls = (0, 0, 0, 0, 0);

/// One repository of the drawing.
struct Entry {
    name: &'static str,
    group: &'static str,
    path: &'static str,
    branch: &'static str,
    ahead: u32,
    behind: u32,
    /// Has uncommitted changes.
    dirty: bool,
    /// New commits on another branch: how many, and on which.
    fresh: Option<(u32, &'static str)>,
    /// What the core says went wrong with it.
    error: Option<&'static str>,
    watched: bool,
    ticked: bool,
    pulls: Option<Pulls>,
}

impl Entry {
    /// The same entry.
    #[cfg(test)]
    fn copy(&self) -> Entry {
        Entry { ..*self }
    }

    /// This entry with the state of `like`: its counts, changes, failure, watch and pull requests (not its ticks).
    #[cfg(test)]
    fn like(self, like: &Entry) -> Entry {
        Entry {
            ahead: like.ahead,
            behind: like.behind,
            dirty: like.dirty,
            fresh: like.fresh,
            error: like.error,
            watched: like.watched,
            pulls: like.pulls,
            ..self
        }
    }

    const fn new(name: &'static str, group: &'static str, path: &'static str, branch: &'static str) -> Entry {
        Entry {
            name,
            group,
            path,
            branch,
            ahead: 0,
            behind: 0,
            dirty: false,
            fresh: None,
            error: None,
            watched: false,
            ticked: false,
            pulls: Some(NO_PULLS),
        }
    }
}

/// The drawing's twelve, in its order.
const ENTRIES: [Entry; 12] = [
    Entry { pulls: Some((0, 2, 0, 0, 0)), ..Entry::new("dotfiles", "home", "D:\\code\\home\\dotfiles", "main") },
    Entry { watched: true, ..Entry::new("homelab", "home", "D:\\code\\home\\homelab", "main") },
    Entry { ahead: 1, ..Entry::new("recipes", "home", "D:\\code\\home\\recipes", "main") },
    Entry { behind: 4, ticked: true, pulls: Some((2, 14, 3, 2, 0)), ..Entry::new("api", "Work", "D:\\code\\work\\api", "main") },
    Entry::new("customer-portal-i18n", "Work", "D:\\code\\work\\customer-portal-i18n", "main"),
    Entry { dirty: true, pulls: Some((3, 21, 0, 0, 1)), ..Entry::new("portal", "Work", "D:\\code\\work\\portal", "feature/login") },
    Entry { fresh: Some((3, "dev")), ticked: true, pulls: Some((1, 37, 0, 0, 0)), ..Entry::new("web", "Work", "D:\\code\\work\\web", "main") },
    Entry { ahead: 1, behind: 2, pulls: Some((0, 9, 1, 0, 0)), ..Entry::new("DevAssist", "Tools", "D:\\code\\DevAssist", "master") },
    Entry { pulls: Some((1, 6, 0, 0, 0)), ..Entry::new("release-scripts", "Tools", "D:\\code\\tools\\release-scripts", "main") },
    Entry { ahead: 1, ..Entry::new("notes", "", "D:\\code\\notes", "main") },
    Entry { error: Some(NOT_FOUND), pulls: None, ..Entry::new("old-blog", "", "E:\\archive\\old-blog", "main") },
    Entry { dirty: true, ..Entry::new("sandbox", "", "D:\\code\\sandbox", "experiment/wasm") },
];

/// The row the core holds for `entry`.
fn local(entry: &Entry) -> LocalRepo {
    let folder = entry.path.rsplit('\\').next().unwrap_or(entry.path).to_owned();
    LocalRepo {
        folder,
        owner: OWNER.to_owned(),
        repo: entry.name.to_owned(),
        origin: format!("https://github.com/{OWNER}/{}.git", entry.name),
        path: PathBuf::from(entry.path),
        group: entry.group.to_owned(),
        branch: entry.branch.to_owned(),
        dirty: entry.dirty,
        ahead: Some(entry.ahead),
        behind: Some(entry.behind),
        total_ahead: entry.ahead,
        total_behind: entry.behind,
        all_branches_current: true,
        behind_branches: u32::from(entry.behind > 0),
        remote_new: entry.fresh.map_or(0, |(count, _)| count),
        remote_branches: entry.fresh.map(|(_, branch)| branch.to_owned()).into_iter().collect(),
        ready: true,
        fetched: true,
        error: entry.error.map(str::to_owned),
        ..LocalRepo::default()
    }
}

/// The demo's settings: every one at its default (the default look among them), with the drawing's checkouts, and
/// a settings path under the system's temporary folder, never the person's settings file. Nothing is written
/// there: the demo's [`repos`] hold all work, and a held core writes no settings. Reads nothing.
#[must_use]
pub fn settings() -> Settings {
    settings_of(&ENTRIES)
}

/// The demo's settings for the repositories `entries`: [`settings`] with their checkouts.
fn settings_of(entries: &[Entry]) -> Settings {
    // The core keeps a watched repository only while it is among the checkouts, also when it saves a fold.
    let checkouts = entries.iter().map(|entry| PathBuf::from(entry.path)).collect();
    Settings::for_folder(checkouts, std::env::temp_dir().join(SETTINGS_FOLDER).join(SETTINGS_FILE))
}

/// The drawing's twelve repositories in four groups, with its pull request counts, ticks and watch, reading no disk
/// and no network, with the demo's [`settings`]. All work is held (`Repos::hold_work`): whatever a person asks of
/// them, nothing is run, fetched, pulled, opened or written, and the status line says so.
#[must_use]
pub fn repos() -> Repos {
    story(&ENTRIES)
}

/// The demo's repositories made of `entries`, as [`repos`] makes the drawing's twelve.
fn story(entries: &[Entry]) -> Repos {
    let mut repos = Repos::offline(settings_of(entries));
    repos.hold_work();
    // The core keeps pull request counts under the owner and the repository, in lower case.
    let mut pulls = HashMap::new();
    for entry in entries {
        let row = local(entry);
        if let Some((open, merged, closed, new, changed)) = entry.pulls {
            pulls.insert(format!("{OWNER}/{}", entry.name).to_lowercase(), PullCounts { open, merged, closed });
            if new + changed > 0 {
                repos.pulls_pending.insert(row.path.clone(), PendingPulls { new, changed });
            }
        }
        if entry.ticked {
            repos.marked.push(row.folder.clone());
        }
        if entry.watched {
            repos.watched.push(row.path.clone());
        }
        if !row.group.is_empty() {
            repos.placement.push((row.path.clone(), row.group.clone()));
        }
        repos.installed.push(row);
    }
    repos.pulls = pulls;
    // Settings' GitHub as the drawing has it: its two accounts, signed in through the GitHub CLI (made up: a held
    // core asks nobody).
    repos.owners = ACCOUNTS.map(str::to_owned).to_vec();
    repos.hold_signed_in(SignedIn::As { login: SIGNED_IN_AS.to_owned(), source: TokenSource::Cli });
    STATUS.clone_into(&mut repos.status);
    repos.hold_forks(FORKS_OF, forks());
    // As the drawing has it: the clones were fetched a little while ago (Home says when).
    repos.hold_fetched(FETCHED_AGO);
    repos
}

/// How long ago the demo's clones were fetched, as the drawing's Home says it ("Fetched 2 minutes ago.").
const FETCHED_AGO: std::time::Duration = std::time::Duration::from_secs(150);

/// The repository whose forks the demo holds: the drawing's api.
pub(crate) const FORKS_OF: &str = "api";
/// The fork the drawing highlights.
const FORK_HIGHLIGHTED: &str = "bob";
/// The branch the forks are compared with, on the demo's account.
const FORKS_BASE: &str = "main";
/// One of the drawing's forks: owner, name, branches, pull requests, commits ahead, the day of the newest commit
/// (year, month, day) and its state.
type DemoFork = (&'static str, &'static str, u32, u32, u32, (i64, i64, i64), ForkState);
/// The drawing's forks of api: owner, name, branches, pull requests, commits ahead, the day of the newest commit
/// (year, month, day) and its state. `Changes` forks have a folder; the gone one is no longer on GitHub.
const FORKS: [DemoFork; 13] = [
    ("mkoenig", "api", 4, 2, 47, (2026, 11, 23), ForkState::Changes),
    ("tessera-labs", "api", 6, 5, 18, (2026, 11, 25), ForkState::Changes),
    ("bob", "api", 2, 1, 9, (2026, 11, 19), ForkState::Changes),
    ("lin-wei", "api-next", 3, 0, 6, (2026, 11, 2), ForkState::Changes),
    ("sgarcia", "api", 2, 1, 3, (2026, 10, 14), ForkState::Changes),
    ("northwind-it", "api", 1, 0, 1, (2026, 9, 30), ForkState::Changes),
    ("a-petrov", "api", 1, 0, 0, (2026, 11, 8), ForkState::Unchanged),
    ("devkit-bot", "api", 2, 0, 0, (2026, 11, 8), ForkState::Unchanged),
    ("hanna-l", "api", 1, 0, 0, (2026, 10, 21), ForkState::Unchanged),
    ("jmeier", "api", 1, 0, 0, (2026, 9, 3), ForkState::Unchanged),
    ("old-contrib", "api", 2, 0, 0, (2025, 3, 11), ForkState::Gone),
    ("quiet-otter", "api", 1, 0, 0, (2026, 7, 17), ForkState::Unchanged),
    ("zed-0", "api", 1, 0, 0, (2026, 6, 2), ForkState::Unchanged),
];
/// The day the demo's forks were fetched.
const FORKS_FETCHED: (i64, i64, i64) = (2026, 11, 25);

/// Noon in UTC of the day `(year, month, day)`, in seconds since 1970 (the days from the civil calendar, as the
/// core's `day` reads them back).
const fn noon((year, month, day): (i64, i64, i64)) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let of_era = year - era * 400;
    let shifted = if month > 2 { month - 3 } else { month + 9 };
    let of_year = (153 * shifted + 2) / 5 + day - 1;
    let of_cycle = of_era * 365 + of_era / 4 - of_era / 100 + of_year;
    (era * 146_097 + of_cycle - 719_468) * 86_400 + 43_200
}

/// The forks the demo's core holds for api, as a collection beside its checkout would give them. Reads nothing: the
/// folder is the core's name for it beside the demo's made-up checkout.
fn forks() -> ForkList {
    let checkout = ENTRIES.iter().find(|entry| entry.name == FORKS_OF).map_or_else(PathBuf::new, |entry| PathBuf::from(entry.path));
    ForkList {
        original: format!("{OWNER}/{FORKS_OF}"),
        dest: gitops::forks_folder(&checkout).unwrap_or_default(),
        forks: FORKS.iter().map(|fork| fork_info(fork, fork.1)).collect(),
        base: Some(format!("{OWNER}/{FORKS_BASE}")),
        fetched: Some(noon(FORKS_FETCHED)),
    }
}

/// The core's fork for the drawing's `fork`, named `name`.
fn fork_info(&(owner, _, branches, pulls, ahead, date, state): &DemoFork, name: &str) -> ForkInfo {
    ForkInfo {
        owner: owner.to_owned(),
        name: name.to_owned(),
        branches,
        pulls,
        ahead: (state != ForkState::Gone).then_some(ahead),
        date: noon(date),
        folder: state == ForkState::Changes,
        gone: state == ForkState::Gone,
    }
}

/// The groups the made-up repositories of [`many`] are spread over, the last being no group.
#[cfg(test)]
const MANY_GROUPS: [&str; 5] = ["home", "Work", "Tools", "Clients", ""];

/// `count` repositories (at least the drawing's twelve) for measuring the window with many: the drawing's twelve, then
/// made-up ones in a few groups, each like one of the twelve under a name of its own, made as [`repos`] makes the
/// drawing's (the same path, its forks of api held). Test-only: their names and paths live as long as the test run.
#[cfg(test)]
#[must_use]
pub(crate) fn many(count: usize) -> Repos {
    let leak = |text: String| -> &'static str { Box::leak(text.into_boxed_str()) };
    let made = (ENTRIES.len()..count).map(|index| {
        let like = &ENTRIES[index % ENTRIES.len()];
        let group = MANY_GROUPS[index % MANY_GROUPS.len()];
        let name = leak(format!("{}-{index}", like.name));
        let path = leak(format!(r"D:\code\{}\{name}", if group.is_empty() { "misc" } else { group }));
        Entry::new(name, group, path, like.branch).like(like)
    });
    let entries: Vec<Entry> = ENTRIES.iter().map(Entry::copy).chain(made).collect();
    story(&entries)
}

/// The demo's `repos` with `count` made-up forks of api held in place of the drawing's thirteen, each like one of
/// them under an owner of its own: for measuring the forks screen with many.
#[cfg(test)]
pub(crate) fn with_forks(repos: &mut Repos, count: usize) {
    let forks = (0..count)
        .map(|index| {
            let like = &FORKS[index % FORKS.len()];
            let mut fork = fork_info(like, like.1);
            if index >= FORKS.len() {
                fork.owner = format!("{}-{index}", like.0);
            }
            fork
        })
        .collect();
    repos.hold_forks(FORKS_OF, ForkList { forks, ..self::forks() });
}

/// How many forks the demo makes up for a repository whose forks a played run clones (`demo_play`).
pub(crate) const CLONED_FORKS: usize = 6;

/// The forks the row `repo` (by row name) of the demo's `repos` has once a played run fetched or cloned them, without
/// the day of the fetch: api's own, or, for another row, the first [`CLONED_FORKS`] of the drawing's forks of api made
/// forks of it, in the folder beside its made-up checkout. None for a row that is not there. Reads nothing.
#[must_use]
pub(crate) fn played_forks(repo: &str, repos: &Repos) -> Option<ForkList> {
    let row = repos.installed.iter().find(|row| row.folder == repo)?;
    if repo == FORKS_OF {
        return Some(ForkList { fetched: None, ..forks() });
    }
    Some(ForkList {
        original: format!("{}/{}", row.owner, row.repo),
        dest: gitops::forks_folder(&row.path).unwrap_or_default(),
        forks: FORKS[..CLONED_FORKS].iter().map(|fork| fork_info(fork, &row.repo)).collect(),
        base: Some(format!("{}/{FORKS_BASE}", row.owner)),
        fetched: None,
    })
}

/// The rows `names` of the demo's `repos` once a played update brought them up to date: nothing behind on any branch
/// and nothing new on another; what they are ahead by stays. Story data, in memory, as [`repos`] sets the rows up.
pub(crate) fn updated(repos: &mut Repos, names: &[String]) {
    for row in repos.installed.iter_mut().filter(|row| names.contains(&row.folder)) {
        row.behind = Some(0);
        row.total_behind = 0;
        row.behind_branches = 0;
        row.remote_new = 0;
        row.remote_branches.clear();
    }
}

/// The overlays `--show` can open in a demo, by name, each with what sets it up in the demo's repositories.
/// Another overlay is one more line here.
pub const SHOWS: [(&str, Opener); 14] = [
    (PROGRESS, show_progress),
    (PROGRESS_HIDDEN, show_progress_hidden),
    ("remove", show_remove),
    ("group", show_group),
    ("menu", show_menu),
    ("migrate", show_migrate),
    ("add", show_add),
    (ADD_FOLDER, show_add),
    ("import", show_import),
    ("move", show_move),
    ("push", show_push),
    (FORKS_SCREEN, show_forks),
    (FORKS_FETCHING, show_forks_fetching),
    (RUNNING, show_running),
];

/// The name `--show` opens the drawing's Home by: a run of one under way, hidden, with one task waiting after it. No
/// overlay: usable on any page (`--page`).
pub const RUNNING: &str = "running";
/// The repository the drawing's Home updates.
const RUNNING_REPO: &str = "customer-portal-i18n";
/// What git says of it so far, as a progress line: the drawing's "Receiving objects, 50%".
const RUNNING_LINE: &str = "Receiving objects:  50% (133/266), 1.2 MiB | 2.4 MiB/s";
/// Its steps: objects received, of the objects there are ("133 of 266").
const RUNNING_STEPS: (u32, u32) = (133, 266);
/// The repository whose update waits after it ("Update api").
const RUNNING_WAITS: &str = "api";

/// The drawing's Home: an update of customer-portal-i18n under way, 133 of 266 objects received, its dialog hidden,
/// and the update of api waiting after it. Made with the core's held run (`hold_job`, `held_job_event`) and a held
/// wish (`hold_waiting`), so nothing runs and it never ends.
fn show_running(repos: &mut Repos) {
    use devassist_core::repos::state::{HeldWish, update_job};
    // Titled as the core titles an update of one; its percentage read as git says it, as the drawing shows it (the
    // core's update weighs git's phases, which says 42% where git says 50%).
    let title = update_job(vec![RUNNING_REPO.to_owned()], None).title;
    repos.hold_job(Job::new(title, vec![RUNNING_REPO.to_owned()], 0));
    repos.held_job_event(JobEvent::Start(0));
    repos.held_job_event(JobEvent::Line(RUNNING_LINE.to_owned(), true));
    repos.held_job_event(JobEvent::Steps(RUNNING_STEPS.0, RUNNING_STEPS.1));
    repos.hold_waiting(HeldWish::Update { names: vec![RUNNING_WAITS.to_owned()], skipped: None });
    repos.hide_job();
}

/// The names of the run of [`queue_run`], in its order.
#[cfg(test)]
pub(crate) const QUEUE_RUN: [&str; 4] = ["api", "web", "homelab", "dotfiles"];

/// For the Queue page's tests and shots: a held run of four updates under way, hidden, with an item of each state
/// (api updated, web failed, homelab at 3 of 4 steps, dotfiles waiting), and two updates waiting behind it.
#[cfg(test)]
pub(crate) fn queue_run(repos: &mut Repos) {
    use devassist_core::repos::state::{HeldWish, update_job};
    repos.hold_job(update_job(QUEUE_RUN.map(str::to_owned).to_vec(), None));
    for event in [
        JobEvent::Start(0),
        JobEvent::Done(0, String::new()),
        JobEvent::Start(1),
        JobEvent::Failed(1, "the remote hung up".to_owned()),
        JobEvent::Start(2),
        JobEvent::Steps(3, 4),
    ] {
        repos.held_job_event(event);
    }
    for name in [RUNNING_REPO, RUNNING_WAITS] {
        repos.hold_waiting(HeldWish::Update { names: vec![name.to_owned()], skipped: None });
    }
    repos.hide_job();
}

/// For the Last update page's shots and benchmark: the drawing's run (`--show progress-hidden`), ended well: api and
/// web updated.
#[cfg(test)]
pub(crate) fn last_ended_well(repos: &mut Repos) {
    show_progress_hidden(repos);
    if let Some(job) = repos.job.as_mut() {
        for event in [
            JobEvent::Done(0, String::new()),
            JobEvent::Start(1),
            JobEvent::Line("Already up to date.".to_owned(), false),
            JobEvent::Done(1, String::new()),
        ] {
            job.on(event);
        }
        job.finish(Ok("Updated 2.".to_owned()), false);
    }
}

/// For the Last update page's shots: the drawing's run ended with web failed, api picked (its output on the page, its
/// row on the selection's fill), web's state in the danger colour on the tasks' field. (A shot picks web too: its danger
/// words then stand on the selection's fill, in `Palette::danger_selected`.)
#[cfg(test)]
pub(crate) fn last_failed(repos: &mut Repos) {
    show_progress_hidden(repos);
    if let Some(job) = repos.job.as_mut() {
        for event in [
            JobEvent::Done(0, String::new()),
            JobEvent::Start(1),
            JobEvent::Line("fatal: unable to access 'https://github.com/acme/web/': Could not resolve host".to_owned(), false),
            JobEvent::Failed(1, "could not reach the origin".to_owned()),
        ] {
            job.on(event);
        }
        job.finish(Err("Updated 1, 1 failed: web".to_owned()), false);
    }
    repos.pick_job_at(0);
}

/// For the Queue page's tests, shots and benchmark: `count` updates held waiting behind what already waits, each of one
/// of `repos`'s clones in turn.
#[cfg(test)]
pub(crate) fn hold_waiting_updates(repos: &mut Repos, count: usize) {
    let names: Vec<String> = repos.installed.iter().map(|row| row.folder.clone()).collect();
    for index in 0..count {
        let name = names[index % names.len()].clone();
        repos.hold_waiting(devassist_core::repos::state::HeldWish::Update { names: vec![name], skipped: None });
    }
}

/// The name `--show` opens the drawing's run by, in the progress dialog: the one overlay that opens over any page
/// (`--page`); the others belong to the Repositories page.
pub const PROGRESS: &str = "progress";

/// The name `--show` holds the drawing's run by with its dialog hidden: no overlay, so the Last update page shows it
/// uncovered (`--page last-update --show progress-hidden`).
pub const PROGRESS_HIDDEN: &str = "progress-hidden";

/// The drawing's run of [`show_progress`], its dialog hidden through the core (`hide_job`): the run goes on, nothing
/// covers the page under it.
fn show_progress_hidden(repos: &mut Repos) {
    show_progress(repos);
    repos.hide_job();
}

/// The name `--show` opens the forks of api by: a screen of the Repositories page, not an overlay.
pub const FORKS_SCREEN: &str = "forks";

/// The name `--show` opens the forks of api by with the drawing's fetch of them running in the progress dialog.
pub const FORKS_FETCHING: &str = "forks-fetching";
/// How many forks the drawing's fetch has to fetch. (The demo's forks screen keeps its thirteen.)
pub(crate) const FETCH_TOTAL: usize = 38;
/// How many of them it has fetched.
pub(crate) const FETCH_DONE: usize = 24;
/// Why the drawing's fetch pauses, without its full stop.
pub(crate) const FETCH_PAUSE_WHY: &str = "The fetch timed out";
/// How long it pauses, in seconds.
const FETCH_PAUSE: u64 = 30;
/// How much of the pause is left, in seconds.
pub(crate) const FETCH_LEFT: u64 = 12;
/// The drawing's fork that is gone from GitHub: one of the demo's forks.
const FETCH_GONE: &str = "old-contrib";

/// The lines the drawing's fetch of the forks of api into `into` has said so far, each with whether it is a progress
/// line, as the core's fetch says them: the fork lines in the core's own writers, the others in its words. (The
/// progress lines stand in the dialog's count and its pause, not among the output's lines.)
fn fetch_lines(into: &std::path::Path) -> Vec<(String, bool)> {
    let mut lines = fetch_opening(FORKS_OF, FETCH_TOTAL, into);
    lines.extend([
        (forklines::fetching(FETCH_DONE, FETCH_TOTAL), true),
        (forklines::paused(FETCH_PAUSE_WHY, FETCH_PAUSE), false),
        (forklines::countdown(FETCH_LEFT), true),
    ]);
    lines
}

/// The lines a fetch of the forks of the demo's `repo` (by name) into `into` says before it counts them, `total` of
/// them listed, each with whether it is a progress line, as the core's fetch says them; for api with the drawing's fork
/// that is gone from GitHub.
pub(crate) fn fetch_opening(repo: &str, total: usize, into: &std::path::Path) -> Vec<(String, bool)> {
    let original = format!("{OWNER}/{repo}");
    let mut lines = vec![
        (format!("Asking GitHub for the forks of {original}."), false),
        (format!("Listing forks: {total}"), true),
        (forklines::total(total, into), false),
        (format!("Fetching {original}, the original."), false),
    ];
    if repo == FORKS_OF {
        lines.push((format!("{FETCH_GONE}/{FORKS_OF} is no longer on GitHub. What was fetched from it stays."), false));
    }
    lines
}

/// The forks of api as [`show_forks`] opens them, with the drawing's fetch of them held in the progress dialog (the
/// core's `hold_fork_job`): 24 of 38 fetched into api's forks folder, paused after a timeout with 0:12 left. Nothing
/// runs it; its pause stands still.
fn show_forks_fetching(repos: &mut Repos) {
    show_forks(repos);
    let into = repos.forks.as_ref().map_or_default(|view| view.dest.clone());
    let lines = fetch_lines(&into);
    let said: Vec<(&str, bool)> = lines.iter().map(|(line, progress)| (line.as_str(), *progress)).collect();
    repos.hold_fork_job(FORKS_OF, &said);
}

/// The forks of api as the drawing has them, opened through the core (`open_forks_plain`) from api highlighted
/// alone (the ticks are cleared: the core shows the forks of one repository), bob highlighted.
fn show_forks(repos: &mut Repos) {
    repos.clear_marks();
    repos.pick(FORKS_OF);
    repos.open_forks_plain();
    repos.pick_fork(FORK_HIGHLIGHTED);
}

/// The name `--show` opens the Add dialog by with the keyboard in its folder field, so a picture shows the folders
/// it suggests (the window gives the field the focus once the dialog is open).
pub const ADD_FOLDER: &str = "add-folder";

/// What sets an overlay up in the demo's repositories.
pub type Opener = fn(&mut Repos);

/// Opens the overlay `name` (one of [`SHOWS`]) in the demo's `repos`, through the core's own methods.
///
/// # Errors
/// A sentence naming the overlays there are, when `name` is none of them.
pub fn show(repos: &mut Repos, name: &str) -> Result<(), String> {
    let (_, open) = SHOWS.iter().find(|(known, _)| *known == name).ok_or_else(|| show_error(name))?;
    open(repos);
    Ok(())
}

/// The name `--show` opens Settings by, over the demo, on its first category.
pub const SETTINGS: &str = "settings";
/// The name `--show` opens Settings by over a settings file with a mistake: nothing is loaded, and Settings shows the
/// mistake ([`BROKEN_SETTINGS`]).
pub const SETTINGS_BROKEN: &str = "settings-broken";
/// The name `--show` opens Settings by, over the demo, on GitHub.
pub const SETTINGS_GITHUB: &str = "settings-github";
/// The name `--show` opens Settings by, over the demo, on Updating.
pub const SETTINGS_UPDATING: &str = "settings-updating";
/// The name `--show` opens Settings by, over the demo, on `DevAssist`: the version card says this is the latest version.
pub const SETTINGS_DEVASSIST: &str = "settings-devassist";
/// The name `--show` opens Settings by, on `DevAssist`, with a made-up newer version ([`release`]) available.
pub const VERSION_AVAILABLE: &str = "version-available";
/// The same, with the made-up version being downloaded: its bar part way.
pub const VERSION_INSTALLING: &str = "version-installing";
/// The same, with the made-up version installed: it runs after a restart.
pub const VERSION_INSTALLED: &str = "version-installed";
/// The same, with the made-up install failed, in the core's words for a download that did not match its checksum.
pub const VERSION_FAILED: &str = "version-failed";
/// The name `--show` opens Go to a tool by, over the demo: every place listed, the page the window is on highlighted.
pub const PALETTE: &str = "palette";
/// The name `--show` opens Help by, over the demo: the keys, those of the page the window is on first.
pub const HELP: &str = "help";
/// The window's own overlays `--show` can open in a demo, by name: they need nothing of the demo's repositories (the
/// window opens them, `panels::Panels::for_launch`), unlike [`SHOWS`].
pub const PANEL_SHOWS: [&str; 11] = [
    SETTINGS,
    SETTINGS_BROKEN,
    SETTINGS_GITHUB,
    SETTINGS_UPDATING,
    SETTINGS_DEVASSIST,
    VERSION_AVAILABLE,
    VERSION_INSTALLING,
    VERSION_INSTALLED,
    VERSION_FAILED,
    PALETTE,
    HELP,
];
/// The made-up newer version of the demo's version card: always one minor version above the one that runs
/// (`update::VERSION`), so the card never offers the version it says is running.
#[must_use]
pub fn newer_version() -> String {
    one_minor_above(devassist_core::update::VERSION)
}

/// The version one minor above `version` (`0.7.0` gives `0.8.0`). A version that is not `major.minor…` numbers gets
/// `.1` added, which still sorts above it.
fn one_minor_above(version: &str) -> String {
    let mut parts = version.split('.');
    match (parts.next().map(str::parse::<u64>), parts.next().map(str::parse::<u64>)) {
        (Some(Ok(major)), Some(Ok(minor))) => format!("{major}.{}.0", minor.saturating_add(1)),
        _ => format!("{version}.1"),
    }
}
/// How much of the made-up download is done in `--show version-installing`, and its whole size, in bytes.
pub const DOWNLOADED: (u64, u64) = (14_680_064, 24_117_248);
/// The core's sentence for a download that did not match its checksum: the reason `--show version-failed` gives.
pub const CHECKSUM_FAILED: &str = "The download does not match its checksum. Nothing was changed.";

/// A made-up release of [`newer_version`], with notes long enough to scroll in the card, the window's file and the
/// terminal app's for Windows, and the checksum file. Nothing is fetched: it is never downloaded.
#[must_use]
pub fn release() -> devassist_core::update::Release {
    use devassist_core::update::{Asset, Program, Release};
    let asset = |name: String, size: u64| Asset { name: name.clone(), url: format!("https://example.invalid/{name}"), size };
    let newer = newer_version();
    let window = asset(Program::Window.asset_name(&newer), DOWNLOADED.1);
    let terminal = asset(Program::Terminal.asset_name(&newer), DOWNLOADED.1 / 2);
    let sums = asset("SHA256SUMS.txt".to_owned(), 256);
    Release {
        version: newer.clone(),
        notes: [
            "Settings in the window: Appearance, GitHub, Updating and DevAssist.",
            "The backdrop can follow the time of day.",
            "Who is signed in to GitHub, and through what.",
            "The version card: look, install and restart from the window.",
            "Pull watched repositories every few minutes, set in the window.",
            "The title in the top left can be changed.",
            "Faster frames while a dialog is open.",
            "Fixes: a field keeps its text when the window loses focus.",
        ]
        .join("\n"),
        page: format!("https://github.com/{}/releases/tag/v{newer}", devassist_core::update::REPOSITORY),
        download: Some(terminal.clone()),
        sums: Some(sums.clone()),
        assets: vec![terminal, window, sums],
    }
}

/// What the version card of the demo shows for the `--show` name `name`: this is the latest version on `DevAssist`, the
/// made-up [`release`] available, downloading, installed or failed; `None` for a name that is no show of the card.
#[must_use]
pub fn version_shown(name: &str) -> Option<devassist_core::update::UpdateState> {
    use devassist_core::update::UpdateState;
    match name {
        SETTINGS_DEVASSIST => Some(UpdateState::Current),
        VERSION_AVAILABLE => Some(UpdateState::Available(release())),
        VERSION_INSTALLING => Some(UpdateState::Installing { release: release(), done: DOWNLOADED.0, total: DOWNLOADED.1 }),
        VERSION_INSTALLED => Some(UpdateState::Installed(newer_version())),
        VERSION_FAILED => Some(UpdateState::Failed(CHECKSUM_FAILED.to_owned())),
        _ => None,
    }
}
/// The accounts the demo's Settings lists, as the drawing has them.
pub const ACCOUNTS: [&str; 2] = ["AsP3X", "artcraft-org"];
/// The account the demo is signed in to GitHub as, through the GitHub CLI, as the drawing has it: made up, nothing is
/// asked.
pub const SIGNED_IN_AS: &str = "AsP3X";
/// The made-up mistake of the settings file in `--show settings-broken`, in the core's words for such a mistake.
pub const BROKEN_SETTINGS: &str = "line 3: theme is light, dark or system";

/// Whether `--show` knows `name`: one of [`SHOWS`] or of [`PANEL_SHOWS`].
#[must_use]
pub fn is_show(name: &str) -> bool {
    SHOWS.iter().any(|(known, _)| *known == name) || PANEL_SHOWS.contains(&name)
}

/// What `--show` says of a name it does not know.
#[must_use]
pub fn show_error(name: &str) -> String {
    let names: Vec<&str> = SHOWS.iter().map(|(name, _)| *name).chain(PANEL_SHOWS).collect();
    format!("--show knows {}, not {name}", names.join(", "))
}

/// The drawing's update: api at three of its four branches, web waiting.
const RUN_TITLE: &str = "Updating 2 repositories";
/// The repositories of the drawing's update.
const RUN_NAMES: [&str; 2] = ["api", "web"];
/// How far api is: branches done, of the branches with news.
pub(crate) const RUN_STEPS: (u32, u32) = (3, 4);
/// What git printed for api so far, as the drawing has it: the fetch's four lines, then a line a branch.
pub(crate) const RUN_OUTPUT: [&str; 7] = [
    "From https://github.com/acme/api",
    "   4c1e2aa..9d03b71  main        -> origin/main",
    "   77ab120..0e5f9c3  release/2.4 -> origin/release/2.4",
    " * [new branch]      hotfix/tls-renewal -> origin/hotfix/tls-renewal",
    "main: fast-forwarded 4 commits",
    "release/2.4: fast-forwarded 1 commit",
    "feature/audit-log: left alone, it has your commits",
];

/// The drawing's update in progress, as the core keeps a run: made with the core's `Job` and its events, so nothing
/// runs. The core is not busy with it (no worker), so it waits for nothing and never ends; its dialog is open.
fn show_progress(repos: &mut Repos) {
    let mut job = Job::new(RUN_TITLE, RUN_NAMES.map(str::to_owned).to_vec(), 0);
    job.on(JobEvent::Start(0));
    job.on(JobEvent::Steps(RUN_STEPS.0, RUN_STEPS.1));
    for line in RUN_OUTPUT {
        job.on(JobEvent::Line(line.to_owned(), false));
    }
    repos.job = Some(job);
    repos.show_job();
}

/// The drawing's remove dialog: for the ticked api and web, as the core asks.
fn show_remove(repos: &mut Repos) {
    repos.begin_remove();
}

/// The group dialog (the design draws none): moving the ticked api and web, their group in the field.
fn show_group(repos: &mut Repos) {
    repos.open_group_prompt();
}

/// The row's menu, on the first ticked row (api), for both ticked rows, as Enter on that row opens it. (The design
/// opens it on homelab, which is not ticked, and keeps the ticks; in the window the "…" of a row that is not ticked
/// clears them.)
fn show_menu(repos: &mut Repos) {
    if let Some(first) = repos.marked.first().cloned() {
        repos.pick(&first);
    }
    repos.enter_row();
}

/// The row's menu as [`show_menu`] opens it, with Migrate highlighted and its side menu open, as the drawing has it
/// (the drawing opens it on homelab, see [`show_menu`]): opened through the core's own methods.
fn show_migrate(repos: &mut Repos) {
    show_menu(repos);
    repos.highlight_menu(MenuItem::Migrate);
    repos.run_menu(MenuItem::Migrate);
}

/// The folder the demo's made-up folders are in: the drawing's `D:\code` (`/srv/code` on other systems).
pub const CODE_DIR: &str = if cfg!(windows) { r"D:\code" } else { "/srv/code" };

/// The folder the demo's Add dialog offers for a clone: the drawing's `D:\code\work`, one of [`FOLDERS`].
pub const CLONE_DIR: &str = if cfg!(windows) { r"D:\code\work" } else { "/srv/code/work" };

/// The made-up folders in [`CODE_DIR`] the demo's folder fields suggest. The demo never asks the disk for folders:
/// what it suggests is only these ([`folders_matching`]).
const FOLDERS: [&str; 4] = ["forks", "play", "work", "work-archive"];

/// The demo's made-up folders that match `text` as the core's `prompt::suggest` matches folders on disk: those in
/// the folder `text` names up to its last separator, whose names start with what follows it, ignoring case; full
/// paths, sorted. Quotes and spaces around `text` are dropped. Reads nothing.
#[must_use]
pub fn folders_matching(text: &str) -> Vec<String> {
    let same = |path: &str| path.replace(['/', '\\'], std::path::MAIN_SEPARATOR_STR).to_lowercase();
    let text = text.trim().trim_matches('"').trim();
    let Some(cut) = text.rfind(['/', '\\']) else { return Vec::new() };
    let (head, typed) = text.split_at(cut + 1);
    let parent = format!("{CODE_DIR}{}", std::path::MAIN_SEPARATOR);
    if same(head) != same(&parent) {
        return Vec::new();
    }
    let typed = typed.to_lowercase();
    FOLDERS.iter().filter(|name| name.to_lowercase().starts_with(&typed)).map(|name| format!("{parent}{name}")).collect()
}

/// What the demo's GitHub knows: a made-up list of eight, by owner, name, description, archived and private.
/// Two of them are installed (acme's api and portal); one is of another owner, so every row names its owner.
const CATALOG: [(&str, &str, &str, bool, bool); 8] = [
    (OWNER, "api", "The public HTTP API", false, false),
    (OWNER, "artcraft", "Tools for drawing and exporting canvas designs", false, false),
    (OWNER, "artcraft-docs", "The documentation site of artcraft", false, false),
    (OWNER, "artcraft-plugins", "Example plugins and the plugin template", false, false),
    (OWNER, "billing-legacy", "The billing service before the rewrite", true, false),
    (OWNER, "design-tokens", "Colours, sizes and type of every product", false, true),
    ("octo-labs", "glass-kit", "A liquid glass toolkit for egui", false, false),
    (OWNER, "portal", "The customer portal", false, false),
];

/// The repositories the demo's Add dialog opens with ticked.
const ADD_TICKED: [&str; 2] = ["acme/artcraft", "acme/artcraft-docs"];

/// The Add dialog as the drawing has it: the demo's catalog of eight found, two of them installed and two ticked, the
/// folder field at [`CLONE_DIR`]. Opened through the core (`Action::Add`), as the window opens it.
fn show_add(repos: &mut Repos) {
    repos.remotes = CATALOG
        .iter()
        .map(|&(owner, name, description, archived, private)| RemoteRepo {
            owner: owner.to_owned(),
            name: name.to_owned(),
            description: description.to_owned(),
            clone_url: format!("https://github.com/{owner}/{name}.git"),
            language: String::new(),
            archived,
            private,
            pushed: String::new(),
            direct: false,
        })
        .collect();
    // The demo's own account, so the status line counts what it found there, as the core words it.
    repos.owners = vec![OWNER.to_owned()];
    repos.clone_dir = PathBuf::from(CLONE_DIR);
    repos.run(Action::Add);
    for id in ADD_TICKED {
        repos.toggle_add_mark_of(id);
    }
    repos.ensure_selection();
}

/// The Import dialog, opened through the core (`Action::Import`) as `i` and the top row's "Import" open it, its
/// folder field at the made-up [`CODE_DIR`] (the core starts it at the clone folder, which a demo keeps made-up too).
fn show_import(repos: &mut Repos) {
    repos.clone_dir = PathBuf::from(CODE_DIR);
    repos.run(Action::Import);
}

/// The made-up folder the demo's Move dialog moves into: the drawing's `E:\work`, on another drive than the demo's
/// checkouts, so the note on another drive shows on Windows. On other systems it is `/mnt/work`, and no note shows:
/// the held core cannot tell a mount point from a path's text.
pub const MOVE_DIR: &str = if cfg!(windows) { r"E:\work" } else { "/mnt/work" };

/// The drawing's Move dialog: the ticked api and web, opened as the Migrate menu's move line opens it, its folder
/// [`MOVE_DIR`]. The held core tells where each goes, and on Windows that the drive is another, from the text alone:
/// nothing reads the disk.
fn show_move(repos: &mut Repos) {
    repos.run_migrate(MigrateItem::Folder);
    repos.set_path_input(MOVE_DIR);
}

/// The made-up address the demo's Push dialog has typed: the drawing's, on Codeberg, for the demo's account.
pub const PUSH_ADDRESS: &str = "git@codeberg.org:acme/api.git";

/// The drawing's Push dialog for api, opened as the Migrate menu's push line opens it: on the ticked api alone (web's
/// tick is taken off: each repository goes to an address of its own), with [`PUSH_ADDRESS`] typed. A push asked for
/// there is refused by the held core, which looks at nothing first: the address names its host.
fn show_push(repos: &mut Repos) {
    repos.toggle_mark_of("web");
    repos.run_migrate(MigrateItem::Service);
    repos.set_service_input(PUSH_ADDRESS);
}

#[cfg(test)]
pub(crate) mod tests {
    use devassist_core::repos::state::Mode;
    use devassist_core::task::job::ItemState;
    use egui::{Event, Key, Modifiers};

    use devassist_core::repos::state::ForksView;

    use crate::dialogs::Which;
    use crate::dialogs::testing::Window;
    use crate::forks_screen::tests::Win;
    use crate::repos_screen::{self, Command};
    use crate::{menu, table};

    use super::*;

    #[test]
    fn the_demos_run_is_the_drawings_and_waits_for_nothing() {
        let mut repos = repos();
        show(&mut repos, "progress").unwrap();
        assert!(repos.mode == Mode::Progress);
        let job = repos.job.as_ref().unwrap();
        assert_eq!(job.title, "Updating 2 repositories");
        assert_eq!(job.summary().to_string(), "1 of 2  api");
        assert_eq!((job.items[0].short_state(), job.items[0].bar_fill()), ("3/4".to_owned(), Some(0.75)));
        assert_eq!((job.items[1].state, job.items[1].short_state()), (ItemState::Waiting, "waiting".to_owned()));
        assert_eq!(job.items[0].output.len(), 7);
        assert!(job.running(), "it shows a run that goes on");
        // Yet the core waits for nothing: the window sleeps, and the dialog stays.
        assert!(!repos.busy && !repos.waiting() && repos.work_held());
        for _ in 0..5 {
            repos.drain();
        }
        assert!(repos.mode == Mode::Progress && !repos.waiting());
        assert_eq!(
            show(&mut repos, "nothing").unwrap_err(),
            "--show knows progress, progress-hidden, remove, group, menu, migrate, add, add-folder, import, move, push, forks, forks-fetching, running, settings, settings-broken, settings-github, settings-updating, settings-devassist, version-available, version-installing, version-installed, version-failed, palette, help, not nothing"
        );
    }

    #[test]
    fn the_demos_fetch_of_forks_is_the_drawings_and_stands_still() {
        let _live = crate::session::tests::live_git();
        let before = reached_now();
        let reads = devassist_core::sys::disk_reads_here();
        let mut repos = repos();
        show(&mut repos, FORKS_FETCHING).unwrap();
        // The forks screen under the progress dialog of a held fetch, into api's forks folder.
        assert!(repos.mode == Mode::Progress);
        let dest = repos.forks.as_ref().expect("the forks of api are open").dest.clone();
        assert_eq!(repos.forks.as_ref().unwrap().forks.len(), 13, "the demo's forks screen keeps its thirteen");
        assert_eq!(repos.fork_job_into(), Some(dest.clone()));
        let paused = Some("The fetch timed out. Paused, going on in 0:12.".to_owned());
        let progress = repos.fork_progress().expect("no count");
        assert_eq!((progress.done, progress.total, progress.at_a_time, progress.pause.clone()), (24, 38, 8, paused.clone()));
        let job = repos.job.as_ref().unwrap();
        assert!(job.running() && !repos.busy && !repos.waiting() && repos.work_held());
        assert_eq!(job.title, "Updating the forks of api");
        // The drawing's five lines of output, in the core's words.
        assert_eq!(
            job.items[0].output.iter().map(String::as_str).collect::<Vec<_>>(),
            [
                "Asking GitHub for the forks of acme/api.",
                format!("38 forks, into {}", dest.display()).as_str(),
                "Fetching acme/api, the original.",
                "old-contrib/api is no longer on GitHub. What was fetched from it stays.",
                "The fetch timed out. Paused for 0:30.",
            ]
        );
        // Held, it never moves: the same picture every time.
        std::thread::sleep(std::time::Duration::from_millis(1100));
        for _ in 0..3 {
            repos.drain();
        }
        assert_eq!(repos.fork_progress().and_then(|progress| progress.pause), paused);
        assert!(repos.mode == Mode::Progress && repos.job.as_ref().is_some_and(devassist_core::task::job::Job::running));
        assert_eq!(devassist_core::sys::disk_reads_here(), reads, "the demo read the disk");
        assert_eq!(reached_now(), before, "the fetch reached a program, the clipboard, the network or the disk");
    }

    #[test]
    fn the_demos_forks_are_the_drawings_and_read_no_disk() {
        let _live = crate::session::tests::live_git();
        let before = reached_now();
        let mut repos = repos();
        show(&mut repos, FORKS_SCREEN).unwrap();
        assert!(repos.mode == Mode::List && !repos.status_error, "{}", repos.status);
        let view = repos.forks.as_ref().expect("the forks of api are open");
        assert_eq!((view.repo.as_str(), view.original.as_str(), view.base()), ("api", "acme/api", Some("acme/main")));
        assert_eq!(view.dest, gitops::forks_folder(std::path::Path::new(r"D:\code\work\api")).unwrap());
        assert_eq!(view.chosen().map(|fork| fork.owner.as_str()), Some("bob"));
        let days: Vec<String> =
            view.forks.iter().map(|fork| devassist_core::repos::forks::day(fork.date, devassist_core::repos::forks::DayForm::Words)).collect();
        assert_eq!(days[..4], ["23 Nov 2026", "25 Nov 2026", "19 Nov 2026", "2 Nov 2026"]);
        assert_eq!(days[10], "11 Mar 2025");
        assert_eq!(
            view.fetched().map(|at| devassist_core::repos::forks::day(at, devassist_core::repos::forks::DayForm::Words)).as_deref(),
            Some("25 Nov 2026")
        );
        let states: Vec<ForkState> = view.forks.iter().map(ForkState::of).collect();
        assert_eq!(states.iter().filter(|state| **state == ForkState::Changes).count(), 6);
        assert_eq!(states.iter().filter(|state| **state == ForkState::Gone).count(), 1);
        // Back to the table: the demo's repositories are as they were, but for the ticks the forks cleared.
        repos.close_forks();
        assert_eq!(repos.installed.len(), 12);
        assert_eq!(reached_now(), before, "the forks reached a program, the clipboard, the network or the disk");
    }

    #[test]
    fn the_demo_opens_the_remove_and_group_dialogs_as_the_core_asks() {
        let mut repos = repos();
        show(&mut repos, "remove").unwrap();
        assert!(repos.mode == Mode::ConfirmRemove { folders: vec!["api".to_owned(), "web".to_owned()] });
        assert!(repos.remove_lines().iter().all(|line| !line.dirty()));
        let mut repos = super::repos();
        show(&mut repos, "group").unwrap();
        assert!(repos.mode == Mode::Group);
        let prompt = repos.group_prompt.as_ref().unwrap();
        assert_eq!((prompt.repos.as_slice(), prompt.input.as_str()), (["api".to_owned(), "web".to_owned()].as_slice(), "Work"));
    }

    #[test]
    fn the_demo_opens_add_with_eight_found_two_installed_and_two_ticked() {
        let mut repos = repos();
        show(&mut repos, "add").unwrap();
        assert!(repos.mode == Mode::Add);
        let found = repos.add_list();
        assert_eq!(found.len(), 8);
        assert_eq!(found.iter().filter(|remote| repos.is_installed(remote)).count(), 2);
        assert_eq!(repos.add_marked.iter().map(RemoteRepo::id).collect::<Vec<_>>(), ADD_TICKED);
        assert_eq!(repos.add_selected.as_deref(), Some("acme/artcraft"));
        assert!(!repos.waiting() && repos.work_held());
        assert_eq!(repos.add_status().text, "8 repositories · 2 cloned · type owner/ or paste a link to list any account");
    }

    #[test]
    fn the_demo_opens_move_for_api_and_web_onto_another_drive() {
        let mut repos = repos();
        show(&mut repos, "move").unwrap();
        assert!(repos.mode == Mode::Path);
        let lines = repos.move_lines();
        assert_eq!(lines.iter().map(|line| line.name.as_str()).collect::<Vec<_>>(), ["api", "web"]);
        assert!(lines.iter().all(|line| line.to.as_ref().is_some_and(|to| to.starts_with(MOVE_DIR)) && !line.there && !line.taken));
        if cfg!(windows) {
            // The drawing's note: E: is another drive than the demo's D:, told without the disk.
            assert_eq!(repos.move_crosses_volumes(), Some(true));
        }
        assert!(repos.work_held());
    }

    #[test]
    fn the_demo_opens_push_for_api_with_an_address_typed() {
        let mut repos = repos();
        show(&mut repos, "push").unwrap();
        assert!(repos.mode == Mode::Service);
        let prompt = repos.service_prompt.as_ref().unwrap();
        assert_eq!((prompt.repo.as_str(), prompt.input.as_str(), prompt.error.as_ref()), ("api", PUSH_ADDRESS, None));
        assert_eq!(repos.marked, ["api"]);
        assert!(repos.work_held());
        // Pushed: the held core closes it and refuses the work, saying so; the tick stays.
        repos.accept_service();
        assert!(repos.mode == Mode::List && repos.service_prompt.is_none());
        assert_eq!(repos.status, devassist_core::repos::state::HELD);
        assert!(repos.queue.is_empty() && !repos.busy && repos.job.is_none());
        assert_eq!(repos.marked, ["api"]);
    }

    #[test]
    fn the_demo_opens_the_menu_on_its_first_ticked_row_for_both() {
        let mut repos = repos();
        show(&mut repos, "menu").unwrap();
        assert!(repos.mode == Mode::Menu);
        assert_eq!(repos.selected.as_deref(), Some("api"));
        assert_eq!(repos.chosen(), ["api", "web"]);
    }

    #[test]
    fn the_demo_opens_the_menu_with_its_migrate_menu_open() {
        let mut repos = repos();
        show(&mut repos, "migrate").unwrap();
        assert!(repos.mode == Mode::Menu);
        assert_eq!(repos.chosen(), ["api", "web"]);
        assert_eq!(repos.menu_highlight(), Some(devassist_core::repos::state::MenuItem::Migrate));
        assert_eq!(repos.migrate_highlight(), Some(MigrateItem::Folder));
        assert!(repos.work_held());
    }

    #[test]
    fn the_demo_is_the_drawings_story() {
        let repos = repos();
        let api = repos.installed.iter().find(|r| r.folder == "api").unwrap();
        assert_eq!((api.sync_counts(), api.group.as_str()), ((0, 4), "Work"));
        assert!(repos.is_marked_local("api") && repos.is_marked_local("web"));
        assert_eq!(repos.watched_count(), 1);
        assert_eq!(repos.status, "12 installed. 2 are behind. 1 has new commits on other branches.");
        assert!(repos.config_path.starts_with(std::env::temp_dir())); // never the real settings, though nothing is written
        assert!(repos.work_held());
    }

    #[test]
    fn the_core_words_the_demo_as_the_drawing_does() {
        let repos = repos();
        let by = |name: &str| repos.installed.iter().find(|r| r.repo == name).unwrap();
        assert_eq!(by("api").sync_label(), "behind 4");
        assert_eq!(by("web").sync_label(), "3 new on dev");
        assert_eq!(by("DevAssist").sync_label(), "ahead 1, behind 2");
        assert_eq!(by("recipes").sync_label(), "ahead 1");
        assert_eq!(by("homelab").sync_label(), "up to date");
        assert_eq!(by("old-blog").sync_label(), "Not found on GitHub");
        assert_eq!(by("old-blog").state_label(), "error");
        assert_eq!(by("portal").state_label(), "dirty");
        assert_eq!(by("sandbox").state_label(), "dirty");
        assert_eq!(by("dotfiles").state_label(), "clean");
        assert_eq!(by("web").remote_label().as_deref(), Some("3 new on dev"));
        assert_eq!(by("customer-portal-i18n").folder, "customer-portal-i18n");
        assert_eq!(by("release-scripts").folder, "release-scripts");
        assert_eq!(by("DevAssist").folder, "DevAssist");
        assert!(repos.installed.iter().all(|r| r.ready));
        assert!(repos.installed.iter().all(|r| !r.path.to_string_lossy().contains('\u{2026}')));
    }

    /// What one press in the walk of [`a_demo_runs_nothing_whatever_is_pressed`] may do.
    #[derive(Clone, Copy, Debug)]
    enum Expect {
        /// It asks for work: the core refuses it and the status line says so (`HELD`).
        Held,
        /// It changes nothing but what a demo changes in memory on purpose (the ticks, the highlight, the sort, the
        /// filter, the folds, a group, a dialog or the menu opened or closed), or nothing at all.
        Free,
        /// Forget, which takes these off the list in memory; their folders are nowhere.
        Forgot(&'static [&'static str]),
        /// On a demo emptied on purpose (no repositories), nothing asked for work, as [`Expect::Free`].
        Empty,
    }

    /// How often the process has reached out so far: programs, the clipboard, the network, folders deleted; and how
    /// often the core looked at the disk on this thread (`dialogs::disk_reads`): every read it makes for a dialog,
    /// the folders a folder field suggests, the checks of a typed folder when Import's or Move's Confirm or Add's
    /// Clone is pressed, Push's look at a folder address, the row menu's look for a forks folder. A held session
    /// makes none of them: it suggests the demo's own folders and checks what is typed by its text alone.
    pub(crate) fn reached_now() -> [usize; 5] {
        use devassist_core::sys::{Reach, reached};
        let [program, clipboard, network, disk] = [Reach::Program, Reach::Clipboard, Reach::Network, Reach::Disk].map(reached);
        [program, clipboard, network, disk, crate::dialogs::disk_reads()]
    }

    /// The walk's window, on a fresh demo with `start` done to it first.
    fn fresh(window: &mut Window, start: fn(&mut Repos)) {
        let mut repos = repos();
        start(&mut repos);
        window.restart(crate::session::Session::demo(repos));
    }

    /// Checks, after the press `what`, that the demo ran and wrote nothing and reached nothing since `before`.
    fn still_held(window: &Window, what: &str, expect: Expect, before: [usize; 5]) {
        held_in(window.repos(), what, expect, before);
    }

    /// [`still_held`] for the demo's `repos`, whichever window shows them.
    fn held_in(repos: &Repos, what: &str, expect: Expect, before: [usize; 5]) {
        assert!(repos.work_held(), "{what}: the demo's work is no longer held");
        assert!(!repos.busy && !repos.fetching && !repos.waiting(), "{what}: the core is busy");
        assert!(repos.queue.is_empty(), "{what}: work was queued: {}", repos.queue.len());
        let paths: Vec<PathBuf> = repos.installed.iter().map(|repo| repo.path.clone()).collect();
        let gone: &[&str] = if let Expect::Forgot(gone) = expect { gone } else { &[] };
        let kept: Vec<PathBuf> = ENTRIES
            .iter()
            .filter(|entry| !gone.contains(&entry.name) && !matches!(expect, Expect::Empty))
            .map(|entry| PathBuf::from(entry.path))
            .collect();
        assert_eq!(paths, kept, "{what}: the demo's rows changed");
        if matches!(expect, Expect::Held) {
            assert_eq!(repos.status, devassist_core::repos::state::HELD, "{what}: refused without saying so");
        }
        // The held core saves nothing (`save_config` returns before the write): the demo's settings file is never made.
        assert!(!repos.config_path.exists(), "{what}: the demo wrote its settings");
        assert_eq!(
            reached_now(),
            before,
            "{what}: a program ran, the clipboard was written, the network asked, a folder deleted or the disk asked for folders"
        );
    }

    /// The core's words when Update all is asked for with no repositories on the list.
    const NOTHING_TO_UPDATE: &str = "There are no repositories to update.";

    /// The core's words when the forks of every repository are asked for and none has them cloned.
    const NO_FORKS: &str = "No forks are cloned yet. Clone the forks of a repository first.";

    /// What the status line may say after a press.
    #[derive(Clone, Copy, Debug)]
    enum Says<'a> {
        /// The demo's own line, or that the held core refused what was asked (`HELD`).
        HeldOrNothing,
        /// That too, or that the held run on screen runs, as the core says a run it starts: the fetch of forks
        /// (`--show forks-fetching`) in that overlay, and the drawing's run of Home (`--show running`).
        HeldOrFetching,
        /// That too, or this refusal of the core's in its own words: a press meant to be refused.
        OrRefused(&'a str),
        /// The demo's own line, the held notice, or one of these words of a run the demo plays, each with whether it
        /// is an error ([`played_words`]).
        Playing(&'a [(String, bool)]),
    }

    /// The status lines runs the demo plays may leave, each with whether it is an error, as one fixed list built from
    /// the core's own words and the scripts' numbers: each run's title as a run that starts says it (`titles`), each
    /// run's end (`ends`, an error when it failed), the core's `CANCELLED`, and the core's queue words for runs queued as
    /// `queued` (each label with how many waited then).
    fn played_words(titles: &[String], ends: &[Result<String, String>], queued: &[(String, usize)]) -> Vec<(String, bool)> {
        use devassist_core::repos::state::{CANCELLED, queued_words};
        let mut words = vec![(CANCELLED.to_owned(), false)];
        words.extend(titles.iter().map(|title| (format!("{title}…"), false)));
        words.extend(ends.iter().map(|end| match end {
            Ok(said) => (said.clone(), false),
            Err(said) => (said.clone(), true),
        }));
        words.extend(queued.iter().map(|(label, waiting)| (queued_words(label, *waiting), false)));
        words
    }

    /// The title and the end of each run the demo plays in the walks, from the core's own functions with the scripts'
    /// numbers: an update of api, of api, web and `DevAssist` (web fails: it is the second with news), Update all (api,
    /// web, `DevAssist` and old-blog, eight left out; web fails), the forks of api, and the clone of homelab's.
    fn play_ends() -> PlayEnds {
        use crate::demo_play::tests::{api_forks_result, homelab_forks_result};
        use devassist_core::repos::state::{forks_title, update_batch_result, update_job, update_one_result};
        let names = |names: &[&str]| names.iter().map(|name| (*name).to_owned()).collect::<Vec<_>>();
        let web = names(&["web"]);
        let all = names(&["api", "web", "DevAssist", "old-blog"]);
        PlayEnds {
            api: (update_job(names(&["api"]), None).title, Ok(update_one_result("api", false))),
            three: (update_job(names(&["api", "web", "DevAssist"]), None).title, update_batch_result(2, 0, &web, 3)),
            all: (update_job(all, Some(8)).title, update_batch_result(2, 9, &web, 12)),
            forks: (forks_title(&names(&[FORKS_OF]), false), Ok(api_forks_result())),
            clone: (forks_title(&names(&["homelab"]), true), Ok(homelab_forks_result())),
        }
    }

    /// A run's title and its end.
    type PlayEnd = (String, Result<String, String>);

    /// The runs of [`play_ends`].
    struct PlayEnds {
        api: PlayEnd,
        three: PlayEnd,
        all: PlayEnd,
        forks: PlayEnd,
        clone: PlayEnd,
    }

    /// The words [`played_words`] allows for the one run `end`, nothing queued.
    fn words_of((title, end): &PlayEnd) -> Vec<(String, bool)> {
        played_words(std::slice::from_ref(title), std::slice::from_ref(end), &[])
    }

    #[test]
    fn the_played_words_check_fails_on_a_sentence_no_script_says() {
        use devassist_core::repos::state::update_job;
        let api = play_ends().api;
        let ended = |result: Result<String, String>| {
            let mut repos = repos();
            repos.hold_job(update_job(vec![FORKS_OF.to_owned()], None));
            said_in(&repos, "the title", Says::Playing(&words_of(&api)));
            repos.end_held_job(result);
            repos
        };
        // The script's own end passes; another sentence, or the right one as an error, does not.
        said_in(&ended(api.1.clone()), "the end", Says::Playing(&words_of(&api)));
        for wrong in [Ok("Updated 3.".to_owned()), Err("Updated api.".to_owned()), Ok("Updated web.".to_owned())] {
            let repos = ended(wrong.clone());
            let checked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| said_in(&repos, "a wrong end", Says::Playing(&words_of(&api)))));
            assert!(checked.is_err(), "the check let {wrong:?} through");
        }
    }

    /// What the status line may say after a press in the walked overlay `name` that is meant to change nothing.
    fn quiet_in(name: &str) -> Says<'static> {
        if name == FORKS_FETCHING { Says::HeldOrFetching } else { Says::HeldOrNothing }
    }

    /// Checks, after the press `what`, that the status line says what `says` allows, and no other words: a refusal
    /// only where the press is meant to be refused, and then in the core's exact words, and never an error otherwise.
    fn check_said(window: &Window, what: &str, says: Says<'_>) {
        said_in(window.repos(), what, says);
    }

    /// [`check_said`] for the demo's `repos`, whichever window shows them.
    fn said_in(repos: &Repos, what: &str, says: Says<'_>) {
        let running =
            matches!(says, Says::HeldOrFetching) && repos.job.as_ref().is_some_and(|job| job.running() && repos.status == format!("{}…", job.title));
        // `l` with no run says the core's sentence for it on every page: an answer, not work.
        let no_run = repos.status == devassist_core::repos::state::NOTHING_UPDATED && repos.job.is_none();
        let quiet = (repos.status == STATUS || repos.status == devassist_core::repos::state::HELD || running || no_run) && !repos.status_error;
        let refused = matches!(says, Says::OrRefused(words) if repos.status == words && repos.status_error);
        let played =
            matches!(says, Says::Playing(words) if words.iter().any(|(words, error)| *words == repos.status && *error == repos.status_error));
        assert!(quiet || refused || played, "{what}: the status line says {:?} (an error: {}), allowed {says:?}", repos.status, repos.status_error);
    }

    /// Checks, after the press `what`, that the status line says the demo's line or the held notice, nothing else.
    fn says_held_or_nothing(window: &Window, what: &str) {
        check_said(window, what, Says::HeldOrNothing);
    }

    /// The core's words when a push is asked for with two repositories chosen (the menu's Push on the ticked api and
    /// web): it pushes one repository at a time. Taken from the core on the demo as it starts.
    fn push_for_two_refused() -> String {
        let mut repos = repos();
        repos.run_migrate(MigrateItem::Service);
        assert!(repos.status_error && repos.service_prompt.is_none(), "the core did not refuse a push for two");
        repos.status
    }

    /// Whether `press` asks the menu's side menu (open on api and web) for its Push line: its letter typed.
    fn types_the_push_letter(press: &[Event]) -> bool {
        let letter = MigrateItem::Service.key();
        press.iter().any(|event| matches!(event, Event::Text(typed) if typed.eq_ignore_ascii_case(&letter.to_string())))
    }

    /// A key pressed with `modifiers`.
    fn key_event(key: Key, modifiers: Modifiers, pressed: bool) -> Event {
        Event::Key { key, physical_key: None, pressed, repeat: false, modifiers }
    }

    /// A dialog of the walk: its name, what opens it on a fresh demo, and its buttons with what each may do.
    type Dialog = (&'static str, fn(&mut Repos), &'static [(&'static str, Expect)]);

    /// Leaves the demo as it starts.
    fn unchanged(_: &mut Repos) {}

    #[test]
    fn a_demo_runs_nothing_whatever_is_pressed() {
        // The tests that run git on real checkouts take turns with this one: the counts are the whole process's.
        let _live = crate::session::tests::live_git();
        let before = reached_now();
        let mut window = Window::new(crate::session::Session::demo(repos()));
        press_every_key(&mut window, before);
        press_every_key_in_each_overlay(&mut window, before);
        for size in [crate::theme::WINDOW, crate::theme::MIN_WINDOW, NARROW, NARROWEST] {
            press_every_control(&mut window, before, size, false);
        }
        press_every_control(&mut window, before, crate::theme::WINDOW, true);
        press_the_keys_of_the_empty_demo(&mut window, before);
        run_every_line_of_the_menu(&mut window, before);
        run_every_line_of_the_side_menu(&mut window, before);
        right_click_everything_on_the_table(&mut window, before);
        close_the_menu_opened_by_a_right_click(&mut window, before);
        rest_and_aim_toward_the_side_menu(&mut window, before);
        press_every_button_of_the_dialogs(&mut window, before);
        click_everything_in_each_overlay(&mut window, before);
        type_into_every_field(&mut window, before);
        press_retry_in_add(&mut window, before);
        open_each_overlay_in_turn_on_one_window(before);
        // The forks screen, as the window's pages draw it (the shell, the forks or the table, the dialogs over them).
        let mut win = Win::new(crate::session::Session::demo(repos()));
        win.step = 0.02;
        press_every_key_on_the_forks(&mut win, before);
        click_everything_on_the_forks(&mut win, before);
        right_click_everything_on_the_forks(&mut win, before);
        run_and_close_the_fork_menu(&mut win, before);
        press_every_page_of_the_sidebar(&mut win, before);
        press_every_control_of_home(&mut win, before);
        press_every_control_of_the_queue(&mut win, before);
        press_every_control_of_the_last_update(&mut win, before);
        type_into_the_forks_filter(&mut win, before);
        walk_the_fetch_dialog_over_the_forks(&mut win, before);
        walk_the_ways_into_the_forks(&mut win, before);
        for back in [Key::Escape, Key::Backspace] {
            through_the_forks_and_back_on_one_window(&mut win, back, before);
        }
    }

    /// The demo's window with motion on, driven on egui's clock as the test moves it: every press lands at a moment it
    /// chooses, inside the animations it starts.
    struct Moving {
        window: Window,
        /// egui's clock at the last frame, in seconds.
        time: f64,
        before: [usize; 5],
    }

    impl Moving {
        /// One frame `after` seconds after the last, with `events`.
        fn frame(&mut self, after: f64, events: Vec<Event>) {
            frame_after(&mut self.window, &mut self.time, after, events);
        }

        /// The pointer onto `at`, the primary button pressed there a hundredth of a second later and let go two later,
        /// and one frame after it.
        fn click(&mut self, at: egui::Pos2) {
            let button = |pressed| Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
            self.frame(0.01, vec![Event::PointerMoved(at)]);
            self.frame(0.01, vec![button(true)]);
            self.frame(0.02, vec![button(false)]);
            self.frame(0.01, Vec::new());
        }

        /// As [`Moving::click`], with the secondary button.
        fn right_click(&mut self, at: egui::Pos2) {
            let button = |pressed| Event::PointerButton { pos: at, button: egui::PointerButton::Secondary, pressed, modifiers: Modifiers::NONE };
            self.frame(0.01, vec![Event::PointerMoved(at)]);
            self.frame(0.01, vec![button(true)]);
            self.frame(0.02, vec![button(false)]);
            self.frame(0.01, Vec::new());
        }

        /// `key` pressed, and let go two hundredths of a second later.
        fn key(&mut self, key: Key) {
            self.frame(0.01, vec![key_event(key, Modifiers::NONE, true)]);
            self.frame(0.02, vec![key_event(key, Modifiers::NONE, false)]);
        }

        /// The window on a fresh demo, motion still on, and the clock taken from egui's.
        fn fresh(&mut self) {
            self.window.restart(crate::session::Session::demo(repos()));
            self.time = self.window.ctx.input(|input| input.time);
            self.later();
        }

        /// A second later, so that no click is part of a double click with the one before, and every animation is at
        /// its end.
        fn later(&mut self) {
            self.frame(1.0, Vec::new());
            self.frame(0.02, Vec::new());
        }

        /// How far the overlay's part `which` is open in the last frame, from 0 to 1; 1 when it is not shown.
        fn opened(&self, which: Which) -> f32 {
            crate::overlay::shown(&self.window.ctx, crate::dialogs::part_id(which)).map_or(1.0, |shown| shown.opacity)
        }

        /// Frames a fiftieth of a second apart until the overlay's part `which` is drawn (at most five), then on until
        /// it is `share` of the way open: the moment a press lands in its opening.
        fn land_in_the_opening(&mut self, which: Which, share: f32) {
            for _ in 0..5 {
                if self.window.shows(which) && self.window.painted {
                    break;
                }
                self.frame(0.02, Vec::new());
            }
            assert!(self.window.shows(which), "{which:?} did not open");
            assert!(self.window.repaint, "{which:?} opening asks for no frame");
            let opened = self.opened(which);
            assert!(opened < 1.0, "{which:?} is open already");
            self.frame(f64::from(crate::theme::MOTION_OPEN * share), Vec::new());
            let opened = self.opened(which);
            assert!(opened > 0.0 && opened < 1.0, "{which:?} is not on its way open: {opened}");
        }

        /// Checks, after the press `what`, what [`held_in`] checks, and that the status line says only the demo's
        /// words or the held notice.
        fn held(&self, what: &str, expect: Expect) {
            still_held(&self.window, what, expect, self.before);
            says_held_or_nothing(&self.window, what);
        }

        /// The middle of a point on the row `key`, away from its tick and its "…".
        fn on_row(&self, key: &str) -> egui::Pos2 {
            let lines = crate::repos_view::lines(self.window.repos());
            let dots = table::dots_rect(self.window.layout().panel, &lines, 0.0, key).unwrap();
            pos(dots.center().x - 400.0, dots.center().y)
        }

        /// The row's "…" of `key`, where it is.
        fn dots(&self, key: &str) -> egui::Pos2 {
            let lines = crate::repos_view::lines(self.window.repos());
            table::dots_rect(self.window.layout().panel, &lines, 0.0, key).unwrap().center()
        }
    }

    /// The top row's "Update all" pressed a third into its hover's tint, its press let go half into the press's own
    /// fade: refused once; then, at once after the status line's words changed, `u`: refused once more; then the pointer
    /// swept to and fro over the rows faster than their tints: nothing changes.
    fn press_during_the_tints(moving: &mut Moving, update_all: egui::Pos2) {
        use crate::theme::{MOTION_PRESS, MOTION_TINT};
        let stamp = moving.window.repos().status_stamp();
        moving.frame(0.01, vec![Event::PointerMoved(update_all)]);
        let press = |pressed| Event::PointerButton { pos: update_all, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
        moving.frame(f64::from(MOTION_TINT) / 3.0, vec![press(true)]);
        assert!(moving.window.repaint, "the hover's tint asks for no frame");
        moving.frame(f64::from(MOTION_PRESS) / 2.0, vec![press(false)]);
        moving.frame(0.01, Vec::new());
        moving.held("Update all pressed during its tint", Expect::Held);
        assert_eq!(moving.window.repos().status_stamp(), stamp + 1, "Update all pressed during its tint was refused other than once");
        // The status line's words changed, and `u` comes at once after (this window draws no status bar: the shell's
        // cross-fade of its words is the shell's tests'; here the press is what counts).
        moving.frame(0.01, vec![key_event(Key::U, Modifiers::NONE, true), Event::Text("u".to_owned())]);
        moving.frame(0.02, vec![key_event(Key::U, Modifiers::NONE, false)]);
        moving.held("u during the status line's fade", Expect::Held);
        assert_eq!(moving.window.repos().status_stamp(), stamp + 2, "u during the fade was refused other than once");
        // To and fro over five rows, a frame a hundredth of a second, each row left before its tint arrives.
        let was = table_now(&moving.window);
        let rows: Vec<egui::Pos2> = ["homelab", "notes", "dotfiles", "api", "web"].iter().map(|key| moving.on_row(key)).collect();
        for round in 0..4 {
            for at in &rows {
                moving.frame(0.01, vec![Event::PointerMoved(*at)]);
            }
            moving.held(&format!("the pointer swept over the rows, round {round}"), Expect::Free);
        }
        assert_eq!(table_now(&moving.window), was, "a sweep of the pointer changed the table");
    }

    /// The row's menu on api, its Update clicked a third into its opening: refused once, the menu closed; a click at
    /// once where its "Move to a group" stood, on its ghost: the ghost takes nothing (no dialog opens, no line runs; the
    /// screen under it takes the click, as it would with no ghost: the controller's ruling of Task 4); the menu again,
    /// its "Move to a group" a third in: the group dialog opens, once; its Cancel a third into the dialog's opening:
    /// closed; a click at once where its Move stood, on its ghost: nothing is moved, nothing opens.
    fn press_while_the_menu_and_a_dialog_open_and_close(moving: &mut Moving) {
        moving.fresh();
        let api = moving.dots("api");
        moving.click(api);
        moving.land_in_the_opening(Which::Menu, 1.0 / 3.0);
        let pane = moving.window.menu_pane().unwrap();
        // The lines of the menu as it opened (for api and web): its ghost stands where they stood.
        let lines = menu::shown(moving.window.repos());
        let line_of = |pane: egui::Rect, item: MenuItem| menu::line_rect(pane, &lines, item).center();
        let stamp = moving.window.repos().status_stamp();
        let under = screen_under(&moving.window);
        moving.click(line_of(pane, MenuItem::Update));
        moving.held("the menu's Update a third into its opening", Expect::Held);
        assert_eq!(screen_under(&moving.window), under, "the menu's Update also acted on the table under it");
        assert_eq!(moving.window.repos().status_stamp(), stamp + 1, "Update a third into the opening was refused other than once");
        assert!(!moving.window.open(), "the menu stayed after its Update");
        moving.click(line_of(pane, MenuItem::Group));
        assert!(moving.window.ghosted(), "the click did not land during the menu's ghost");
        moving.frame(0.01, Vec::new());
        moving.held("a click on the menu's ghost", Expect::Free);
        assert!(!moving.window.open() && moving.window.repos().mode == Mode::List, "a click on the menu's ghost opened something");
        assert_eq!(moving.window.repos().status_stamp(), stamp + 1, "a click on the menu's ghost ran a line");
        // The menu again, on a fresh demo: Move to a group a third in.
        moving.fresh();
        moving.click(api);
        moving.land_in_the_opening(Which::Menu, 1.0 / 3.0);
        let pane = moving.window.menu_pane().unwrap();
        moving.click(line_of(pane, MenuItem::Group));
        moving.held("the menu's Move to a group a third into its opening", Expect::Free);
        moving.land_in_the_opening(Which::Group, 1.0 / 3.0);
        let groups = moving.window.repos().groups();
        let buttons = moving.window.buttons();
        let place = |words: &str| buttons.iter().find(|(_, said)| said == words).map(|(place, _)| place.center()).unwrap();
        let under = screen_under(&moving.window);
        moving.click(place("Cancel"));
        moving.held("the group dialog's Cancel a third into its opening", Expect::Free);
        assert_eq!(screen_under(&moving.window), under, "the group dialog's Cancel also acted on the table under it");
        assert!(!moving.window.open(), "Cancel a third into the opening left the group dialog open");
        moving.click(place("Move"));
        assert!(moving.window.ghosted(), "the click did not land during the group dialog's ghost");
        moving.frame(0.01, Vec::new());
        moving.held("a click on the group dialog's ghost", Expect::Free);
        assert!(!moving.window.open() && moving.window.repos().groups() == groups, "a click on the group dialog's ghost moved or opened something");
    }

    /// Fast reversals: the menu on homelab by Enter, Esc a third into its opening, Enter again a third into its ghost,
    /// Esc again at once; a right click on homelab's row and, a third into that menu's opening, one on notes': the
    /// menu moves there, then Esc. Nothing is left open, and nothing runs.
    fn reverse_the_menu_fast(moving: &mut Moving) {
        use crate::theme::MOTION_CLOSE;
        moving.fresh();
        moving.click(moving.on_row("homelab"));
        moving.later();
        moving.key(Key::Enter);
        moving.land_in_the_opening(Which::Menu, 1.0 / 3.0);
        moving.key(Key::Escape);
        moving.held("Esc a third into the menu's opening", Expect::Free);
        moving.frame(f64::from(MOTION_CLOSE) / 3.0, Vec::new());
        assert!(moving.window.ghosted(), "no ghost after the Esc");
        moving.key(Key::Enter);
        moving.held("Enter again during the menu's ghost", Expect::Free);
        moving.land_in_the_opening(Which::Menu, 1.0 / 3.0);
        moving.key(Key::Escape);
        moving.held("Esc again at once", Expect::Free);
        moving.later();
        moving.right_click(moving.on_row("homelab"));
        moving.land_in_the_opening(Which::Menu, 1.0 / 3.0);
        let notes = moving.on_row("notes") + egui::vec2(60.0, 0.0);
        moving.right_click(notes);
        moving.frame(0.02, Vec::new());
        moving.frame(0.02, Vec::new());
        assert!(
            moving.window.shows(Which::Menu) && moving.window.screen_menu() == Some("notes"),
            "the right click on notes did not move the menu there"
        );
        assert_eq!(moving.window.screen_menu_at(), Some(menu::Anchor::Point(notes)));
        moving.held("a right click on notes a third into homelab's menu", Expect::Free);
        moving.key(Key::Escape);
        moving.held("Esc on notes' menu", Expect::Free);
    }

    /// The group home folded and unfolded by its keys, and the first of its rows clicked a third into their arrival,
    /// where it lies once arrived: that row is highlighted.
    fn press_during_an_arrival(moving: &mut Moving) {
        use crate::theme::MOTION_ARRIVE;
        moving.fresh();
        moving.window.session.repos_mut().unwrap().pick("group::home");
        moving.frame(0.02, Vec::new());
        moving.key(Key::ArrowLeft);
        moving.held("the group home folded", Expect::Free);
        moving.later();
        let rows = crate::repos_view::lines(moving.window.repos()).len();
        moving.key(Key::ArrowRight);
        let lines = crate::repos_view::lines(moving.window.repos());
        assert!(lines.len() > rows, "the group home did not unfold");
        let header = lines.iter().position(|line| matches!(line, crate::repos_view::Line::Group(group) if group.key == "group::home")).unwrap();
        let first = match &lines[header + 1] {
            crate::repos_view::Line::Repo(repo) => repo.key.clone(),
            crate::repos_view::Line::Group(_) => panic!("no row in the group home"),
        };
        let name = match &lines[header + 1] {
            crate::repos_view::Line::Repo(repo) => repo.name.clone(),
            crate::repos_view::Line::Group(_) => unreachable!(),
        };
        assert!(moving.window.repaint, "the unfolded rows' arrival asks for no frame");
        moving.frame(f64::from(MOTION_ARRIVE) / 3.0 - 0.06, Vec::new());
        // The click's press comes two hundredths later: the row is still on its way in then.
        let arriving = moving.window.ink(&name).expect("the arriving row is not drawn").1;
        moving.click(moving.on_row(&first));
        moving.held("a click on a row a third into its arrival", Expect::Free);
        assert_eq!(moving.window.repos().selected.as_deref(), Some(first.as_str()), "the click on the arriving row did not highlight it");
        moving.later();
        let whole = moving.window.ink(&name).expect("the row is not drawn").1;
        assert!(arriving.a() < whole.a(), "the click did not land in the row's arrival: {arriving:?}, then {whole:?}");
    }

    /// The row's menu on api, a click on Migrate: its side menu opens, and on its way open its first line (Move) is clicked:
    /// the Move dialog opens, once; its Cancel closes it.
    fn press_while_the_side_menu_opens(moving: &mut Moving) {
        moving.fresh();
        moving.click(moving.dots("api"));
        moving.later();
        let pane = moving.window.menu_pane().expect("no menu on api");
        moving.click(menu::migrate_line_rect(pane, &menu::shown(moving.window.repos())).center());
        let side = crate::overlay::submenu_part();
        let mut opening = None;
        for _ in 0..6 {
            opening = crate::overlay::shown(&moving.window.ctx, side).map(|shown| shown.opacity).filter(|opacity| *opacity > 0.0 && *opacity < 1.0);
            if opening.is_some() {
                break;
            }
            moving.frame(0.02, Vec::new());
        }
        assert!(opening.is_some(), "the side menu is not on its way open");
        let pane = moving.window.submenu_pane().expect("the side menu is not drawn");
        moving.click(menu::side_line_rects(pane)[0].center());
        moving.held("the side menu's Move during its opening", Expect::Free);
        for _ in 0..3 {
            moving.frame(0.02, Vec::new());
        }
        assert!(moving.window.shows(Which::Folder), "the side menu's Move during its opening opened no Move dialog");
        moving.later();
        let cancel = moving.window.buttons().into_iter().find(|(_, words)| words == "Cancel").expect("the Move dialog has no Cancel").0;
        moving.click(cancel.center());
        moving.later();
        assert!(!moving.window.open(), "Cancel left the Move dialog open");
        moving.held("Cancel on the Move dialog", Expect::Free);
    }

    /// The remove dialog on api from its menu, its Cancel a third into its opening: closed, the table under it as it was;
    /// a click at once where its Forget stood, on its ghost: nothing is forgotten, nothing opens.
    fn press_while_the_remove_dialog_opens_and_closes(moving: &mut Moving) {
        moving.fresh();
        moving.click(moving.dots("api"));
        moving.later();
        let pane = moving.window.menu_pane().expect("no menu on api");
        let remove = menu::line_rect(pane, &menu::shown(moving.window.repos()), MenuItem::Remove).center();
        moving.click(remove);
        moving.land_in_the_opening(Which::Remove, 1.0 / 3.0);
        let buttons = moving.window.buttons();
        let place = |words: &str| buttons.iter().find(|(_, said)| said == words).map(|(place, _)| place.center()).unwrap();
        let under = screen_under(&moving.window);
        moving.click(place("Cancel"));
        moving.held("the remove dialog's Cancel a third into its opening", Expect::Free);
        assert!(!moving.window.open(), "Cancel a third into the opening left the remove dialog open");
        assert_eq!(screen_under(&moving.window), under, "the remove dialog's Cancel also acted on the table under it");
        moving.click(place("Forget"));
        assert!(moving.window.ghosted(), "the click did not land during the remove dialog's ghost");
        moving.frame(0.01, Vec::new());
        moving.held("a click on the remove dialog's ghost", Expect::Free);
        assert!(!moving.window.open(), "a click on the remove dialog's ghost opened something");
    }

    #[test]
    fn a_demo_with_motion_on_runs_nothing_pressed_mid_animation_and_then_asks_for_no_frame() {
        let _live = crate::session::tests::live_git();
        let mut window = Window::new(crate::session::Session::demo(repos()));
        crate::motion::set_on(&window.ctx, true);
        window.frame_at(Vec::new(), Some(0.0));
        // The capsule's place, asked of the context before the clock is moved by hand (the probe's pass runs on it).
        let update_all = capsule_of(&window)[1].center();
        let mut moving = Moving { window, time: 0.0, before: reached_now() };
        moving.later();
        press_during_the_tints(&mut moving, update_all);
        press_while_the_menu_and_a_dialog_open_and_close(&mut moving);
        reverse_the_menu_fast(&mut moving);
        press_during_an_arrival(&mut moving);
        press_while_the_side_menu_opens(&mut moving);
        press_while_the_remove_dialog_opens_and_closes(&mut moving);
        // The side menu by rest and aim, with motion on: its own clock, from egui's.
        let before = moving.before;
        rest_and_aim_toward_the_side_menu(&mut moving.window, before);
        moving.fresh();
        // Past every animation's time: nothing is left on its way, no ghost, no overlay, and no frame is asked for. (The
        // pointer leaving takes the hover's tint off the row it was on: past that too.)
        moving.frame(1.0, vec![Event::PointerGone]);
        moving.frame(1.0, Vec::new());
        for _ in 0..3 {
            moving.frame(0.1, Vec::new());
        }
        assert!(!moving.window.ghosted() && !moving.window.open(), "a ghost or an overlay stayed");
        assert_eq!(moving.window.repaint_delay, std::time::Duration::MAX, "the still window asks for a frame");
        moving.held("the end of the walk with motion on", Expect::Free);
    }

    /// One frame of `win` `after` seconds after its last, then its frames a `step` apart again.
    fn win_after(win: &mut Win, after: f64, events: Vec<Event>) {
        let step = win.step;
        win.step = after;
        win.frame(events);
        win.step = step;
    }

    /// The forks of api opened from the table by `f`: a right click on mkoenig's row while they arrive opens mkoenig's
    /// menu there, and Esc closes it; back to the table by Esc, a click on homelab's row while the table arrives
    /// highlights homelab.
    fn press_while_the_forks_and_the_table_arrive(win: &mut Win, before: [usize; 5]) {
        let owner = "mkoenig";
        fresh_win(win, |repos| one_chosen(repos, FORKS_OF));
        win.step = 0.01;
        win.letter('f');
        assert!(win.plan.is_some() && win.repaint_delay.is_zero(), "the forks did not open, or their arrival asks for no frame");
        let cell = format!("{owner}/api");
        let arriving = win.ink(&cell).expect("mkoenig's row is not drawn");
        right_click_on(win, win.row(owner).center());
        fork_menu_open(win, "a right click on mkoenig's row while the forks arrive", owner, before);
        win.key(Key::Escape, None);
        win_after(win, 1.0, Vec::new());
        win.frame(Vec::new());
        assert!(!crate::overlay::is_open(&win.ctx), "Esc left the fork menu open");
        let whole = win.ink(&cell).expect("mkoenig's row is not drawn");
        assert!(arriving.a() < whole.a(), "the right click did not land in the forks' arrival: {arriving:?}, then {whole:?}");
        // Back: the table comes from the left; a third in, a click on homelab's row.
        win.key(Key::Escape, None);
        assert!(win.plan.is_none() && win.drew(TABLE_HEAD), "Esc did not go back to the table");
        assert!(win.repaint_delay.is_zero(), "the table's arrival asks for no frame");
        let arriving = win.ink(TABLE_HEAD).expect("the table's head is not drawn");
        let at = win.dots("homelab").center() - egui::vec2(400.0, 0.0);
        win.click(at);
        held_in(win.repos(), "a click on homelab's row while the table arrives", Expect::Free, before);
        said_in(win.repos(), "a click on homelab's row while the table arrives", Says::HeldOrNothing);
        assert_eq!(win.repos().selected.as_deref(), Some("homelab"), "the click on the arriving table did not highlight homelab");
        win_after(win, 1.0, Vec::new());
        let whole = win.ink(TABLE_HEAD).expect("the table's head is not drawn");
        assert!(arriving.a() < whole.a(), "the click did not land in the table's arrival: {arriving:?}, then {whole:?}");
    }

    /// bob's fork menu, its "Open on GitHub" clicked a third into its opening: refused once, bob highlighted, the menu
    /// closed; bob's menu again, closed by Esc, and a click at once where its "Open on GitHub" stood, on its ghost: the
    /// ghost takes nothing (no line runs, nothing opens; the forks under it take the click, as the ruling has it).
    fn press_while_the_fork_menu_opens_and_closes(win: &mut Win, before: [usize; 5]) {
        let part = crate::dialogs::part_id(Which::ForkMenu);
        fresh_forks(win);
        win.step = 0.02;
        let was = forks_now(win).unwrap();
        right_click_on(win, win.row(FORK_HIGHLIGHTED).center());
        let opened = crate::overlay::shown(&win.ctx, part).map_or(1.0, |shown| shown.opacity);
        assert!(opened > 0.0 && opened < 1.0, "the fork menu is not on its way open: {opened}");
        let github = menu::fork_line_rects(win.menu.expect("the fork menu is not drawn"), win.repos())[1].center();
        win.step = 0.01;
        win.click(github);
        // The status bar's words cross-fade: past it, so the bar says the new words alone.
        win_after(win, 1.0, Vec::new());
        forks_left(win, "the fork menu's Open on GitHub a third into its opening", &OnForks::HeldOn(FORK_HIGHLIGHTED.to_owned()), &was, before);
        // Again, closed by Esc, and a click on its ghost.
        fresh_forks(win);
        win.step = 0.02;
        right_click_on(win, win.row(FORK_HIGHLIGHTED).center());
        win_after(win, 1.0, Vec::new());
        let github = menu::fork_line_rects(win.menu.expect("the fork menu is not drawn"), win.repos())[1].center();
        let stamp = win.repos().status_stamp();
        win.step = 0.01;
        win.key(Key::Escape, None);
        win.frame(vec![Event::PointerMoved(github)]);
        assert!(!crate::overlay::ghosts(&win.ctx).is_empty(), "the click does not land during the fork menu's ghost");
        win.click(github);
        win.frame(Vec::new());
        let what = "a click on the fork menu's ghost";
        held_in(win.repos(), what, Expect::Free, before);
        assert!(!crate::overlay::is_open(&win.ctx) && win.repos().fork_menu().is_none(), "{what}: something opened");
        assert_eq!(win.repos().status_stamp(), stamp, "{what}: a line ran");
    }

    /// The sidebar hidden, then shown: a third into its rows' arrival, a click on the queue's row goes to that page.
    fn press_while_the_sidebar_arrives(win: &mut Win, before: [usize; 5]) {
        use crate::shell::Page;
        fresh_win(win, unchanged);
        win.step = 0.02;
        let toggle = win.pages_layout().toggle.center();
        win.click(toggle);
        win_after(win, 1.0, Vec::new());
        assert!(!win.pages.sidebar_shown, "the sidebar did not hide");
        // Without the sidebar the button stands where that layout puts it.
        let hidden = crate::shell::layout(egui::vec2(win.size[0], win.size[1]), false, true).toggle.center();
        win.click(hidden);
        assert!(
            win.pages.sidebar_shown && win.repaint_delay.is_zero(),
            "the sidebar did not show, or its rows' arrival asks for no frame: {} {:?}",
            win.pages.sidebar_shown,
            win.repaint_delay
        );
        let arriving = win.ink(Page::Queue.name()).expect("the sidebar's Queue is not drawn");
        let queue = crate::shell::page_rows(win.pages_layout().sidebar).into_iter().find(|(page, _)| *page == Page::Queue).unwrap().1;
        win.step = 0.01;
        win.click(queue.center());
        win.frame(Vec::new());
        let what = "a click on Queue while the sidebar's rows arrive";
        held_in(win.repos(), what, Expect::Free, before);
        said_in(win.repos(), what, Says::HeldOrNothing);
        assert_eq!(win.pages.page, Page::Queue, "{what}: not on the queue");
        win_after(win, 1.0, Vec::new());
        let whole = win.ink(Page::Queue.name()).expect("the sidebar's Queue is not drawn");
        assert!(arriving.a() < whole.a(), "{what}: it did not land in the arrival: {arriving:?}, then {whole:?}");
    }

    #[test]
    fn a_demo_with_motion_on_runs_nothing_pressed_mid_animation_on_the_forks_and_the_sidebar_and_then_asks_for_no_frame() {
        let _live = crate::session::tests::live_git();
        let before = reached_now();
        let mut win = Win::new(crate::session::Session::demo(repos()));
        crate::motion::set_on(&win.ctx, true);
        press_while_the_forks_and_the_table_arrive(&mut win, before);
        press_while_the_fork_menu_opens_and_closes(&mut win, before);
        press_while_the_sidebar_arrives(&mut win, before);
        // Past every animation's time: nothing on its way, no ghost, no overlay, and no frame asked for (past the hover
        // tint the pointer's leaving takes off, too).
        win_after(&mut win, 1.0, vec![Event::PointerGone]);
        win_after(&mut win, 1.0, Vec::new());
        for _ in 0..3 {
            win_after(&mut win, 0.1, Vec::new());
        }
        assert!(crate::overlay::ghosts(&win.ctx).is_empty() && !crate::overlay::is_open(&win.ctx), "a ghost or an overlay stayed");
        assert_eq!(win.repaint_delay, std::time::Duration::MAX, "the still window asks for a frame");
        held_in(win.repos(), "the end of the forks' walk with motion on", Expect::Free, before);
    }

    /// A run a demo plays: its name, what asks for it, and its title and end among [`play_ends`].
    type PlayedAsk = (&'static str, fn(&mut Repos), fn(PlayEnds) -> PlayEnd);

    /// A press in the walk of a playing demo: its name, and what presses it on the window.
    type WindowPress = (&'static str, Box<dyn Fn(&mut Window)>);

    /// A press in the walk of a playing demo on the forks screen: its name, and what presses it.
    type WinPress = (&'static str, fn(&mut Win));

    /// The runs a demo plays, by name, each with what asks for it on a fresh demo through the core, as the window's
    /// controls ask: an update of one repository and of three (one of which fails), Update all, the forks screen's
    /// "Fetch the forks", Update all forks, and the menu's "Clone the forks" on a repository without forks.
    fn played_asks() -> [PlayedAsk; 6] {
        [
            (
                "an update of api",
                |repos| {
                    one_chosen(repos, FORKS_OF);
                    repos.update_chosen();
                },
                |ends| ends.api,
            ),
            (
                "an update of three",
                |repos| {
                    repos.marked.push("DevAssist".to_owned());
                    repos.update_chosen();
                },
                |ends| ends.three,
            ),
            ("Update all", Repos::update_all, |ends| ends.all),
            (
                "a fetch of the forks of api on their screen",
                |repos| {
                    show_forks(repos);
                    repos.update_shown_forks();
                },
                |ends| ends.forks,
            ),
            ("Update all forks", Repos::update_all_forks, |ends| ends.forks),
            (
                "a clone of the forks of homelab",
                |repos| {
                    one_chosen(repos, "homelab");
                    repos.enter_row();
                    repos.run_menu(MenuItem::Forks);
                },
                |ends| ends.clone,
            ),
        ]
    }

    /// What a run's items said and how far its fetch of forks counted, to tell whether it moved.
    fn played_so_far(repos: &Repos) -> String {
        let job = repos.job.as_ref().expect("no run");
        let items: Vec<_> = job.items.iter().map(|item| (&item.output, item.state, &item.note, item.steps)).collect();
        format!("{items:?} {:?} {:?} {}", job.result, repos.fork_progress(), repos.job_stamp())
    }

    /// Plays the run `ask` asks for on a fresh playing demo in `window`, a frame drawn after each step, checking after
    /// every step what [`held_in`] checks, and that the status line says only the demo's words, the held notice or
    /// `words`. With `cancel`, Cancel is pressed after that step: the next ends the run, cancelled, and nothing plays
    /// after it. The steps it played.
    fn play_on(window: &mut Window, what: &str, ask: fn(&mut Repos), words: &[(String, bool)], cancel: Option<usize>, before: [usize; 5]) -> usize {
        window.restart(crate::session::Session::playing_demo(repos()));
        ask(window.session.repos_mut().unwrap());
        let mut now = std::time::Duration::ZERO;
        let mut steps = 0;
        loop {
            now += window.session.tick_at(now);
            window.frame(Vec::new());
            steps += 1;
            let step = format!("{what}, step {steps}");
            held_in(window.repos(), &step, Expect::Free, before);
            said_in(window.repos(), &step, Says::Playing(words));
            if cancel == Some(steps) {
                assert!(window.session.playing() && window.shows(Which::Progress), "{step}: no run to cancel");
                window.press("Cancel");
                held_in(window.repos(), &format!("{step}, Cancel"), Expect::Free, before);
                said_in(window.repos(), &format!("{step}, Cancel"), Says::Playing(words));
                assert!(window.job().cancelling, "{step}: Cancel did not reach the run");
                now += window.session.tick_at(now);
                window.frame(Vec::new());
                let repos = window.repos();
                assert!(!window.session.playing() && repos.job.as_ref().is_some_and(|job| job.cancelled && !job.running()), "{step}: not cancelled");
                assert_eq!(repos.status, devassist_core::repos::state::CANCELLED, "{step}: the run's end said otherwise");
                let was = played_so_far(repos);
                for _ in 0..5 {
                    now += window.session.tick_at(now);
                    window.frame(Vec::new());
                    held_in(window.repos(), &format!("{step}, after its cancel"), Expect::Free, before);
                    said_in(window.repos(), &format!("{step}, after its cancel"), Says::Playing(words));
                    assert_eq!(played_so_far(window.repos()), was, "{step}: it played on after its cancel");
                }
                return steps;
            }
            if !window.session.playing() {
                assert!(window.repos().job.as_ref().is_some_and(|job| job.result.is_some() && !job.cancelled), "{step}: it ended without a result");
                return steps;
            }
            assert!(steps < 1000, "{what}: it never ended");
        }
    }

    #[test]
    fn every_played_run_runs_nothing_to_its_end_or_through_a_cancel() {
        let _live = crate::session::tests::live_git();
        let before = reached_now();
        let mut window = Window::new(crate::session::Session::playing_demo(repos()));
        for (what, ask, end) in played_asks() {
            let words = words_of(&end(play_ends()));
            let steps = play_on(&mut window, what, ask, &words, None, before);
            assert!(steps > 3, "{what}: {steps} steps");
            // It ended with exactly its end.
            let (_, end) = end(play_ends());
            assert_eq!(window.repos().job.as_ref().unwrap().result.as_ref(), Some(&end), "{what}: it ended otherwise");
            // Cancelled early, half way and late.
            for at in [1, steps / 2, steps - 2] {
                play_on(&mut window, &format!("{what}, cancelled at {at}"), ask, &words, Some(at), before);
            }
        }
    }

    /// The top row's capsule in the last plan of `window`: Import, Update all, Update all forks.
    fn capsule_of(window: &Window) -> Vec<egui::Rect> {
        let layout = window.layout();
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(window.size[0], window.size[1]));
        let (mut controls, mut top) = (Vec::new(), None);
        let input = egui::RawInput { screen_rect: Some(screen), ..Default::default() };
        window
            .ctx
            .clone()
            .run_ui(input, |ui| {
                let plan = repos_screen::plan(ui.painter(), &layout, &window.session).unwrap();
                controls = repos_screen::control_places(ui.painter(), &plan);
                top = repos_screen::top_row(&plan);
            })
            .drop_without_applying_deltas();
        let (capsule, _) = top.expect("no top row");
        controls.iter().map(|(_, place)| *place).filter(|place| capsule.contains_rect(*place)).collect()
    }

    /// What the walk of a playing demo checks after the press `what`: nothing ran, was written or reached out, and the
    /// status line says only the demo's words, the held notice or `words`.
    fn still_playing(repos: &Repos, what: &str, words: &[(String, bool)], before: [usize; 5]) {
        held_in(repos, what, Expect::Free, before);
        said_in(repos, what, Says::Playing(words));
    }

    /// Plays on in `window` until nothing plays, checking each step; a failed run's dialog is closed with Close, so
    /// what was asked meanwhile plays.
    fn play_out_on(window: &mut Window, now: &mut std::time::Duration, labels: &[(String, bool)], before: [usize; 5]) {
        for steps in 1..5000 {
            *now += window.session.tick_at(*now);
            window.frame(Vec::new());
            let step = format!("played out, step {steps}");
            still_playing(window.repos(), &step, labels, before);
            let failed = window.repos().job.as_ref().is_some_and(|job| matches!(job.result, Some(Err(_))) && !job.cancelled);
            if failed && window.shows(Which::Progress) {
                window.press("Close");
                still_playing(window.repos(), &format!("{step}, Close"), labels, before);
            } else if !window.session.playing() {
                return;
            }
        }
        panic!("the demo never stopped playing");
    }

    #[test]
    fn a_playing_demo_with_motion_on_plays_a_run_and_a_queued_one_and_then_asks_for_no_frame() {
        let _live = crate::session::tests::live_git();
        let before = reached_now();
        let mut window = Window::new(crate::session::Session::playing_demo(repos()));
        crate::motion::set_on(&window.ctx, true);
        window.restart(crate::session::Session::playing_demo(repos()));
        let [_, (_, three, three_end), _, _, (_, all_forks, forks_end), _] = played_asks();
        let mut words = words_of(&three_end(play_ends()));
        words.extend(words_of(&forks_end(play_ends())));
        let waiting = devassist_core::repos::state::Queued::Forks(vec![FORKS_OF.to_owned()]).label();
        words.push((devassist_core::repos::state::queued_words(&waiting, 1), false));
        // The update of three plays, its bars easing; Update all forks, asked meanwhile, waits its turn.
        three(window.session.repos_mut().unwrap());
        let mut now = std::time::Duration::ZERO;
        let mut eased = false;
        for step in 0..6 {
            now += window.session.tick_at(now);
            window.frame(Vec::new());
            eased |= window.repaint;
            still_playing(window.repos(), &format!("the update of three with motion on, step {step}"), &words, before);
        }
        assert!(eased, "the played run with motion on asked for no frame");
        all_forks(window.session.repos_mut().unwrap());
        still_playing(window.repos(), "Update all forks asked while the update of three plays", &words, before);
        play_out_on(&mut window, &mut now, &words, before);
        assert!(!window.session.playing(), "the demo plays on");
        let last = window.repos().job.as_ref().map(|job| (job.title.clone(), job.result.clone()));
        let (title, end) = forks_end(play_ends());
        assert_eq!(last, Some((title, Some(end))), "the queued fetch of the forks did not play to its end");
        // At rest: whatever it shows, no frame is asked for.
        let time = window.ctx.input(|input| input.time);
        for (index, after) in [1.0, 2.0, 2.1, 2.2, 2.3].into_iter().enumerate() {
            window.frame_at(if index == 0 { vec![Event::PointerGone] } else { Vec::new() }, Some(time + after));
        }
        assert_eq!(window.repaint_delay, std::time::Duration::MAX, "the window asks for frames after the played runs");
        still_playing(window.repos(), "the end of the played runs with motion on", &words, before);
    }

    #[test]
    fn a_playing_demo_runs_nothing_whatever_is_pressed_while_it_plays() {
        use devassist_core::repos::state::{Queued, update_batch_result, update_job};
        let _live = crate::session::tests::live_git();
        let before = reached_now();
        let label = |task: Queued| task.label();
        let names = |names: &[&str]| names.iter().map(|name| (*name).to_owned()).collect::<Vec<_>>();
        // The runs in turn: api and web; Update all twice, asked while api had not been updated (api, web, DevAssist and
        // old-blog, eight left out), the first played after api and web were, so only DevAssist has news and nothing
        // fails, the second with nothing new at all; the forks of api; those of homelab.
        let ends = play_ends();
        let all = update_job(names(&["api", "web", "DevAssist", "old-blog"]), Some(8)).title;
        let titles = [update_job(names(&["api", "web"]), None).title, all, ends.forks.0.clone(), ends.clone.0.clone()];
        let results = [
            update_batch_result(2, 0, &[], 2),
            update_batch_result(1, 11, &[], 12),
            update_batch_result(0, 12, &[], 12),
            ends.forks.1.clone(),
            ends.clone.1.clone(),
        ];
        let queued = [
            (label(Queued::UpdateAll), 1),
            (label(Queued::UpdateAll), 2),
            (label(Queued::Forks(names(&[FORKS_OF]))), 3),
            (label(Queued::Forks(names(&["homelab"]))), 4),
        ];
        let labels = played_words(&titles, &results, &queued);
        let mut window = Window::new(crate::session::Session::playing_demo(repos()));
        let mut now = std::time::Duration::ZERO;
        let mut step = |window: &mut Window, what: &str| {
            now += window.session.tick_at(now);
            window.frame(Vec::new());
            still_playing(window.repos(), what, &labels, before);
        };
        // `u`: the ticked api and web are updated, in the progress dialog.
        window.typed(Key::U, "u");
        step(&mut window, "u");
        assert!(window.session.playing() && window.shows(Which::Progress), "u played nothing");
        assert_eq!(window.job().title, "Updating 2 repositories");
        step(&mut window, "a step of the update");
        // Esc hides it, and it plays on under what is pressed meanwhile.
        window.key(Key::Escape);
        assert!(!window.open() && window.session.playing(), "Esc did not hide the run");
        still_playing(window.repos(), "Esc", &labels, before);
        let capsule = capsule_of(&window);
        assert_eq!(capsule.len(), 3, "the top row's capsule holds {} actions", capsule.len());
        let (update_all, all_forks) = (capsule[1], capsule[2]);
        let lines = crate::repos_view::lines(window.repos());
        let homelab = table::dots_rect(window.layout().panel, &lines, 0.0, "homelab").unwrap();
        let forks_letter = MenuItem::Forks.key().to_string();
        let forks_key = Key::from_name(&forks_letter.to_uppercase()).unwrap();
        let presses: [WindowPress; 8] = [
            ("U", Box::new(|window| window.typed(Key::U, "U"))),
            ("the capsule's Update all", Box::new(move |window| window.click(update_all.center()))),
            ("the capsule's Update all forks", Box::new(move |window| window.click(all_forks.center()))),
            (
                "the menu's forks line on homelab",
                Box::new(move |window| {
                    window.click(homelab.center());
                    window.frame(Vec::new());
                    assert!(window.shows(Which::Menu), "no menu on homelab");
                    window.typed(forks_key, &forks_letter);
                }),
            ),
            ("r", Box::new(|window| window.typed(Key::R, "r"))),
            ("o", Box::new(|window| window.typed(Key::O, "o"))),
            ("l", Box::new(|window| window.typed(Key::L, "l"))),
            ("Esc", Box::new(|window| window.key(Key::Escape))),
        ];
        for (what, press) in presses {
            press(&mut window);
            window.frame(Vec::new());
            still_playing(window.repos(), what, &labels, before);
            if what == "l" {
                assert!(window.shows(Which::Progress) && window.job().running(), "l did not show the run where it is");
            }
            step(&mut window, &format!("a step after {what}"));
        }
        assert_eq!(window.repos().job_stamp(), 1, "a run asked while one played did not wait for it");
        play_out_on(&mut window, &mut now, &labels, before);
        // Each asked run played, in turn: the update, Update all twice, the forks of api, those of homelab.
        assert_eq!(window.repos().job_stamp(), 5);
        assert!(window.repos().job.as_ref().unwrap().title.ends_with("homelab"));
    }

    #[test]
    fn a_playing_demo_runs_nothing_whatever_is_pressed_on_the_forks_while_it_plays() {
        use devassist_core::repos::state::Queued;
        let _live = crate::session::tests::live_git();
        let before = reached_now();
        let ends = play_ends();
        // The forks screen's "Fetch the forks", and `u` there while it plays; back to the table and to the forks.
        let labels = played_words(
            std::slice::from_ref(&ends.forks.0),
            std::slice::from_ref(&ends.forks.1),
            &[(Queued::Forks(vec![FORKS_OF.to_owned()]).label(), 1)],
        );
        let mut opened = repos();
        show_forks(&mut opened);
        let mut win = Win::new(crate::session::Session::playing_demo(opened));
        let mut now = std::time::Duration::ZERO;
        win.press("Fetch the forks");
        now += win.session.tick_at(now);
        win.frame(Vec::new());
        assert!(win.session.playing() && fetch_open(&win), "Fetch the forks played nothing");
        still_playing(win.repos(), "Fetch the forks", &labels, before);
        let presses: [WinPress; 6] = [
            ("Esc on the dialog", |win| win.key(Key::Escape, None)),
            ("u on the forks", |win| win.key(Key::U, Some("u"))),
            ("Esc on the forks", |win| win.key(Key::Escape, None)),
            ("f on the table", |win| win.key(Key::F, Some("f"))),
            ("l", |win| win.key(Key::L, Some("l"))),
            ("Esc", |win| win.key(Key::Escape, None)),
        ];
        for (what, press) in presses {
            press(&mut win);
            still_playing(win.repos(), what, &labels, before);
            now += win.session.tick_at(now);
            win.frame(Vec::new());
            still_playing(win.repos(), &format!("a step after {what}"), &labels, before);
        }
        for steps in 1..1000 {
            if !win.session.playing() {
                break;
            }
            now += win.session.tick_at(now);
            win.frame(Vec::new());
            still_playing(win.repos(), &format!("the forks played out, step {steps}"), &labels, before);
        }
        // The fetch and the one asked on the forks while it played, each to its end; the forks fetched today.
        let repos = win.repos();
        assert!(!win.session.playing() && repos.job_stamp() == 2, "{}", repos.job_stamp());
        assert!(repos.job.as_ref().unwrap().result.as_ref().is_some_and(Result::is_ok));
        let view = repos.forks.as_ref().expect("the forks are not open");
        assert_ne!(view.fetched(), Some(noon(FORKS_FETCHED)), "the forks were not fetched again");
    }

    /// Windows narrower than the app allows, where the top row gives way: its capsule's icons only, then the main
    /// button's icon too. Their controls are the same.
    const NARROW: [f32; 2] = [900.0, 600.0];
    /// The narrower of the two.
    const NARROWEST: [f32; 2] = [780.0, 600.0];

    /// The demo with no repositories: its panel's two lines, the top row's Import and Add repository.
    fn emptied(repos: &mut Repos) {
        repos.installed.clear();
        repos.marked.clear();
        repos.selected = None;
    }

    /// The Add dialog with GitHub failed (the test's seam: the catalog's failed state) and a plain word typed, so its
    /// status line has Retry and its box the row that lists that account.
    fn show_add_failed(repos: &mut Repos) {
        show_add(repos);
        repos.remotes_state = devassist_core::repos::state::RemoteState::Failed("GitHub answered 502".to_owned());
        repos.set_add_filter("zzzz");
    }

    /// The Add dialog searched for "docs": a ticked repository is hidden, and the line above the buttons names it.
    fn show_add_searched(repos: &mut Repos) {
        show_add(repos);
        repos.set_add_filter("docs");
    }

    /// What is done to the walk's window once its overlay is open: nothing, or the keyboard given to the Add dialog's
    /// folder field, whose rows of folders then show (as `--show add-folder` does).
    type Prepare = fn(&mut Window);

    /// Leaves the overlay as it opens.
    fn as_opened(_: &mut Window) {}

    /// Gives the Add dialog's folder field the keyboard inside a frame, as the window does for `--show add-folder`; its
    /// rows show.
    fn into_the_folder_field(window: &mut Window) {
        let ctx = window.ctx.clone();
        window.between =
            Some(Box::new(move |session| assert!(crate::dialogs::focus_add_folder(&ctx, session.repos()), "the Add dialog is not open")));
        window.frame(Vec::new());
        window.frame(Vec::new());
        assert!(
            window.add_folder_rows_open(),
            "the folder field's rows did not open: {:?} {:?}",
            window.ctx.memory(egui::Memory::focused),
            window.overlay_rect()
        );
    }

    /// The overlays the walk opens, by name, each with what opens it on a fresh demo and what is done once it is open:
    /// every overlay `--show` opens, and the Add dialog with GitHub failed (Retry) and searched (a hidden tick).
    fn walked_overlays() -> Vec<(&'static str, Opener, Prepare)> {
        // The forks are a screen, and the drawing's run of Home and its run with the dialog hidden are runs hidden: none
        // is walked as an overlay (Home's and the Last update page's walks have the runs).
        let mut overlays: Vec<(&'static str, Opener, Prepare)> = SHOWS
            .iter()
            .filter(|(name, _)| *name != FORKS_SCREEN && *name != RUNNING && *name != PROGRESS_HIDDEN)
            .map(|&(name, open)| (name, open, if name == ADD_FOLDER { into_the_folder_field as Prepare } else { as_opened }))
            .collect();
        overlays.push(("add failed", show_add_failed, as_opened));
        overlays.push(("add searched", show_add_searched, as_opened));
        overlays
    }

    /// The walk's window on a fresh demo with the overlay `open` opened and `prepare` done, showing what the walk's
    /// step says it shows ([`shows_what_it_claims`]).
    fn fresh_overlay(window: &mut Window, name: &str, open: Opener, prepare: Prepare) {
        fresh(window, open);
        assert!(window.open(), "the {name} overlay did not open");
        prepare(window);
        shows_what_it_claims(window, name);
    }

    /// Whether the last frame painted the text `words`, whole.
    fn painted(window: &Window, words: &str) -> bool {
        window.texts.iter().any(|(said, _, _)| said == words)
    }

    /// Checks that the overlay `name` of [`walked_overlays`] shows what its step presses: Add failed its Retry and the
    /// row that lists the typed account (the Add dialog's own words, `List github.com/{word}`); Add searched the line
    /// that names the ticked repository the search hides; the menu with its side menu that pane and its two lines;
    /// the Add dialog's folder field its rows; each dialog its own kind.
    fn shows_what_it_claims(window: &Window, name: &str) {
        let dialog = match name {
            "progress" | FORKS_FETCHING => Which::Progress,
            "remove" => Which::Remove,
            "group" => Which::Group,
            "menu" | "migrate" => Which::Menu,
            "import" | "move" => Which::Folder,
            "push" => Which::Push,
            _ => Which::Add,
        };
        assert!(window.shows(dialog), "the {name} overlay is no {dialog:?}");
        match name {
            "add failed" => {
                assert!(window.add_retry().is_some(), "add failed: no Retry");
                assert!(painted(window, "List github.com/zzzz"), "add failed: no row that lists zzzz");
            }
            "add searched" => assert!(painted(window, "Also ticked: acme/artcraft"), "add searched: no line of the hidden tick"),
            "migrate" => {
                assert!(window.submenu_pane().is_some(), "migrate: the side menu is not drawn");
                for item in MigrateItem::ALL {
                    assert!(painted(window, item.label()), "migrate: the side menu has no {}", item.label());
                }
            }
            ADD_FOLDER => assert!(window.add_folder_rows_open(), "add-folder: the folder field's rows are not shown"),
            _ => {}
        }
    }

    /// Every key there is, alone and with Shift, Ctrl or Alt, and every letter, figure and sign typed, each with
    /// what lets it go; and the filter with a letter typed into it in the same frame.
    fn every_input() -> Vec<(Vec<Event>, Vec<Event>)> {
        let modifiers = [Modifiers::NONE, Modifiers::SHIFT, Modifiers::COMMAND, Modifiers::ALT];
        let mut inputs: Vec<(Vec<Event>, Vec<Event>)> =
            Key::ALL.iter().flat_map(|&key| modifiers.map(|held| (vec![key_event(key, held, true)], vec![key_event(key, held, false)]))).collect();
        inputs.extend((' '..='~').map(|typed| (vec![Event::Text(typed.to_string())], Vec::new())));
        inputs.push((vec![Event::Text("/".to_owned()), Event::Text("u".to_owned())], Vec::new()));
        inputs
    }

    /// Every key there is, and every letter, figure and sign typed, each on a fresh demo.
    fn press_every_key(window: &mut Window, before: [usize; 5]) {
        let on_api: fn(&mut Repos) = |repos| repos.pick("api");
        // Every input, on a demo whose highlight is on a group's header and on a ticked row: whatever the screen's
        // keys are now or later, each is pressed. Each starts from a fresh demo, and is let go after.
        let inputs = every_input();
        let mut kinds = [false; Command::KINDS];
        for start in [unchanged, on_api] {
            for (press, release) in &inputs {
                fresh(window, start);
                let commands = repos_screen::commands(press);
                for command in &commands {
                    kinds[command.kind()] = true;
                }
                window.frame(press.clone());
                window.frame(release.clone());
                window.frame(Vec::new());
                // The keys that ask for work: the rest move, tick, sort, filter, fold, or open a dialog or the menu.
                let asks = commands
                    .iter()
                    .any(|command| matches!(command, Command::UpdateChosen | Command::UpdateAll | Command::Watch | Command::Open | Command::Refresh));
                still_held(window, &format!("{press:?}"), if asks { Expect::Held } else { Expect::Free }, before);
            }
        }
        let missed: Vec<usize> = (0..Command::KINDS).filter(|kind| !kinds[*kind]).collect();
        assert!(missed.is_empty(), "the walk pressed no key for the commands {missed:?}");
    }

    /// Every input of [`every_input`] in each overlay of [`walked_overlays`] (the progress, remove and group dialogs,
    /// the menu and its side menu, Add with its search and with its folder field, Import, Move and Push), each on a
    /// fresh demo with that overlay open: whatever a key does there (a line of the menu, a button with the focus, a
    /// field), nothing runs, is written or reaches out. Enter in the Add dialog's search and in the Push dialog's field
    /// asks for the clone and the push, which the held core refuses, saying so.
    fn press_every_key_in_each_overlay(window: &mut Window, before: [usize; 5]) {
        let inputs = every_input();
        let enter = vec![key_event(Key::Enter, Modifiers::NONE, true)];
        let push_refused = push_for_two_refused();
        for (name, open, prepare) in walked_overlays() {
            for (press, release) in &inputs {
                fresh_overlay(window, name, open, prepare);
                window.frame(press.clone());
                window.frame(release.clone());
                window.frame(Vec::new());
                let what = format!("{press:?} in the {name} overlay");
                let asks = *press == enter && ["add", "push"].contains(&name);
                still_held(window, &what, if asks { Expect::Held } else { Expect::Free }, before);
                // The older overlays change what a demo changes in memory, and say so (a group moved). In the side menu
                // on api and web, its Push letter is refused: one repository is pushed at a time.
                if name == "migrate" && types_the_push_letter(press) {
                    check_said(window, &what, Says::OrRefused(&push_refused));
                } else if !OLDER_OVERLAYS.contains(&name) {
                    check_said(window, &what, quiet_in(name));
                }
            }
        }
    }

    /// The overlays before this plan's: their keys are swept too, but they may say what they changed in memory.
    const OLDER_OVERLAYS: [&str; 4] = ["progress", "remove", "group", "menu"];

    /// Every control of the toolbar, the selection bar and the top row, clicked and double-clicked, each on a fresh
    /// demo (`empty`: with no repositories), in a window of `size`; and, on the demo as it starts in the design's
    /// window, the table's.
    fn press_every_control(window: &mut Window, before: [usize; 5], size: [f32; 2], empty: bool) {
        window.size = size;
        let start: fn(&mut Repos) = if empty { emptied } else { unchanged };
        fresh(window, start);
        let layout = window.layout();
        let mut controls = Vec::new();
        let mut top = None;
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(size[0], size[1]));
        let input = egui::RawInput { screen_rect: Some(screen), ..Default::default() };
        let mut started = repos();
        start(&mut started);
        let session = crate::session::Session::demo(started);
        window
            .ctx
            .clone()
            .run_ui(input, |ui| {
                let plan = repos_screen::plan(ui.painter(), &layout, &session).unwrap();
                controls = repos_screen::control_places(ui.painter(), &plan);
                top = repos_screen::top_row(&plan);
            })
            .drop_without_applying_deltas();
        let (capsule, main) = top.unwrap_or_else(|| panic!("{size:?}: no top row"));
        let words: Vec<&str> = controls.iter().map(|(words, _)| words.as_str()).collect();
        let asked: &[&str] = if empty { &["Add repository"] } else { &["Update", "Move to group", "Open folder", "Remove", "x", "Add repository"] };
        for asked in asked {
            assert!(words.contains(asked), "{size:?}: no control {asked} among {words:?}");
        }
        // The top row's capsule (Import, Update all and Update all forks, by their words or their icons) and its main
        // button.
        assert!(controls.len() >= asked.len() + 3, "{size:?}: the top row's capsule is missing among {words:?}");
        let in_capsule: Vec<egui::Rect> = controls.iter().map(|(_, place)| *place).filter(|place| capsule.contains_rect(*place)).collect();
        assert_eq!(in_capsule.len(), 3, "{size:?}: the top row's capsule holds {} actions", in_capsule.len());
        for (words, rect) in &controls {
            for double in [false, true] {
                fresh(window, start);
                window.click(rect.center());
                if double {
                    window.click(rect.center());
                }
                let what = format!("the control {words} at {size:?}{}", if double { ", double-clicked" } else { "" });
                // The capsule's third, Update all forks, asks for the forks' runs, which the held core refuses.
                let third = in_capsule.get(2) == Some(rect);
                let expect = match (["Update", "Open folder", "Update all"].contains(&words.as_str()) || third, empty) {
                    (_, true) => Expect::Empty,
                    (true, false) => Expect::Held,
                    (false, false) => Expect::Free,
                };
                still_held(window, &what, expect, before);
                // The top row's controls are this plan's; the others may say what they changed in memory (a sort).
                // Each landed: "Add repository" opens Add, the capsule's first ("Import", or its icon) Import, its
                // second ("Update all") and third ("Update all forks") are refused by the held core, saying so.
                let refused = if third { NO_FORKS } else { NOTHING_TO_UPDATE };
                if *rect == main {
                    assert!(window.shows(Which::Add), "{what}: no Add dialog");
                } else if capsule.contains_rect(*rect) {
                    if in_capsule.first() == Some(rect) {
                        assert!(window.shows(Which::Folder) && window.repos().prompt.is_some(), "{what}: no Import dialog");
                    } else {
                        // With repositories the held core refuses the run; with none the core refuses it for that
                        // (with no forks cloned, for the forks).
                        assert!(!window.open(), "{what}: a dialog opened");
                        let words = if empty { refused } else { devassist_core::repos::state::HELD };
                        assert_eq!(window.repos().status, words, "{what}: it was not refused");
                    }
                }
                if capsule.contains_rect(*rect) || *rect == main {
                    check_said(window, &what, if empty { Says::OrRefused(refused) } else { Says::HeldOrNothing });
                }
            }
        }
        window.size = crate::theme::WINDOW;
        if empty || size != crate::theme::WINDOW {
            return;
        }
        // The table: a group's header, a row, its tick, the status bar (which brings a run back; there is none).
        let lines = crate::repos_view::lines(window.repos());
        let header = table::dots_rect(layout.panel, &lines, 0.0, "group::home").unwrap();
        let row = table::dots_rect(layout.panel, &lines, 0.0, "homelab").unwrap();
        let table_presses = [
            ("a group's header", pos(header.center().x - 400.0, header.center().y)),
            ("a row", pos(row.center().x - 400.0, row.center().y)),
            ("a row's tick", pos(layout.panel.left() + crate::columns::columns(layout.panel.width()).check.left + 8.0, row.center().y)),
            ("the status bar", layout.status.center()),
        ];
        for (what, at) in table_presses {
            fresh(window, unchanged);
            window.click(at);
            still_held(window, what, Expect::Free, before);
        }
    }

    /// Every input of [`every_input`] on the demo with no repositories, each on a fresh one: nothing runs, is written
    /// or reaches out; and `a` and `i` open Add and Import there too.
    fn press_the_keys_of_the_empty_demo(window: &mut Window, before: [usize; 5]) {
        for (press, release) in every_input() {
            fresh(window, emptied);
            window.frame(press.clone());
            window.frame(release);
            window.frame(Vec::new());
            still_held(window, &format!("{press:?} on the empty demo"), Expect::Empty, before);
        }
        for (key, letter, dialog) in [(Key::A, "a", Which::Add), (Key::I, "i", Which::Folder)] {
            fresh(window, emptied);
            window.frame(vec![key_event(key, Modifiers::NONE, true), Event::Text(letter.to_owned())]);
            window.frame(vec![key_event(key, Modifiers::NONE, false)]);
            window.frame(Vec::new());
            assert!(window.shows(dialog), "{letter} on the empty demo opened no {dialog:?}");
            still_held(window, &format!("{letter} on the empty demo"), Expect::Empty, before);
        }
    }

    /// Every line of the row's menu, by its letter and by a click, each on a fresh demo, the menu opened by the row's
    /// "…" and by a right click on its row.
    fn run_every_line_of_the_menu(window: &mut Window, before: [usize; 5]) {
        // The row's menu, opened by its "…" on the ticked api, or by a right click on its row (so it is for api and
        // web): every line of the core's, by its letter and by a click. A line that asks for work is refused; Move to
        // a group and Remove open their dialogs, whose buttons come next. Show the forks is not shown for two.
        for (item, by_right_click) in MenuItem::ALL.into_iter().flat_map(|item| [(item, false), (item, true)]) {
            for by_click in [false, true] {
                fresh(window, unchanged);
                let lines = crate::repos_view::lines(window.repos());
                let dots = table::dots_rect(window.layout().panel, &lines, 0.0, "api").unwrap();
                if by_right_click {
                    window.right_click(pos(dots.center().x - 400.0, dots.center().y));
                } else {
                    window.click(dots.center());
                }
                window.frame(Vec::new());
                assert!(window.shows(Which::Menu), "the menu did not open");
                let opened = if by_right_click { ", opened by a right click" } else { "" };
                let what = format!("the menu's {item:?} by {}{opened}", if by_click { "a click" } else { "its letter" });
                // Show the forks is for one repository whose forks are cloned: for api and web it is not shown, and
                // its letter does nothing: the menu stays, nothing opens, nothing is said.
                if item == MenuItem::ShowForks {
                    assert!(!menu::shown(window.repos()).contains(&item), "{what}: shown");
                    if by_click {
                        continue;
                    }
                    let stamp = window.repos().status_stamp();
                    window.frame(vec![key_event(Key::F, Modifiers::NONE, true), Event::Text("f".to_owned())]);
                    window.frame(vec![key_event(Key::F, Modifiers::NONE, false)]);
                    window.frame(Vec::new());
                    assert!(window.shows(Which::Menu) && window.repos().forks.is_none(), "{what}: the menu closed or the forks opened");
                    assert_eq!(window.repos().status_stamp(), stamp, "{what}: something was said: {}", window.repos().status);
                    still_held(window, &what, Expect::Free, before);
                    continue;
                }
                if by_click {
                    let at = menu::line_rect(window.menu_pane().unwrap(), &menu::shown(window.repos()), item);
                    window.click(at.center());
                } else {
                    let letter = item.key().to_string();
                    let code = Key::from_name(&letter.to_uppercase()).unwrap();
                    window.frame(vec![key_event(code, Modifiers::NONE, true), Event::Text(letter)]);
                    window.frame(vec![key_event(code, Modifiers::NONE, false)]);
                }
                window.frame(Vec::new());
                let opens = match item {
                    devassist_core::repos::state::MenuItem::Group => Some(Which::Group),
                    devassist_core::repos::state::MenuItem::Remove => Some(Which::Remove),
                    // Migrate opens its side menu, and the menu stays.
                    devassist_core::repos::state::MenuItem::Migrate => Some(Which::Menu),
                    _ => None,
                };
                match opens {
                    Some(dialog) => assert!(window.shows(dialog), "{what}: no dialog"),
                    None => assert!(!window.open(), "{what}: the menu stayed"),
                }
                if item == devassist_core::repos::state::MenuItem::Migrate {
                    assert_eq!(window.repos().migrate_highlight(), Some(MigrateItem::Folder), "{what}: no side menu");
                }
                still_held(window, &what, if opens.is_some() { Expect::Free } else { Expect::Held }, before);
            }
        }
    }

    /// Every line of the menu's side menu (Migrate), by its letter and by a click, each on a fresh demo with the menu
    /// opened on a ticked row (for api and web) and on one alone (homelab): Move opens its dialog, Push its dialog for
    /// one row and the core's refusal for two. Nothing runs; the dialogs' buttons come next.
    fn run_every_line_of_the_side_menu(window: &mut Window, before: [usize; 5]) {
        for (row, rows) in [("api", 2), ("homelab", 1)] {
            for item in MigrateItem::ALL {
                for by_click in [false, true] {
                    fresh(window, unchanged);
                    let lines = crate::repos_view::lines(window.repos());
                    let dots = table::dots_rect(window.layout().panel, &lines, 0.0, row).unwrap();
                    window.click(dots.center());
                    window.frame(Vec::new());
                    assert_eq!(window.repos().chosen().len(), rows);
                    window.frame(vec![key_event(Key::T, Modifiers::NONE, true), Event::Text("t".to_owned())]);
                    window.frame(vec![key_event(Key::T, Modifiers::NONE, false)]);
                    window.frame(Vec::new());
                    assert_eq!(window.repos().migrate_highlight(), Some(MigrateItem::Folder), "the side menu did not open");
                    let what = format!("the side menu's {item:?} on {row} by {}", if by_click { "a click" } else { "its letter" });
                    if by_click {
                        let index = MigrateItem::ALL.iter().position(|known| *known == item).unwrap();
                        let at = menu::side_line_rects(window.submenu_pane().unwrap())[index];
                        window.click(at.center());
                    } else {
                        let letter = item.key().to_string();
                        let code = Key::from_name(&letter.to_uppercase()).unwrap();
                        window.frame(vec![key_event(code, Modifiers::NONE, true), Event::Text(letter)]);
                        window.frame(vec![key_event(code, Modifiers::NONE, false)]);
                    }
                    window.frame(Vec::new());
                    match (item, rows) {
                        (MigrateItem::Folder, _) => assert!(window.shows(Which::Folder), "{what}: no dialog"),
                        (MigrateItem::Service, 1) => assert!(window.shows(Which::Push), "{what}: no dialog"),
                        (MigrateItem::Service, _) => assert!(!window.open() && window.repos().status_error, "{what}: not refused"),
                    }
                    still_held(window, &what, Expect::Free, before);
                }
            }
        }
    }

    /// Each dialog of the walk, as the core opens it on a fresh demo, and its buttons with what each may do.
    fn walked_dialogs() -> [Dialog; 17] {
        // Forget takes api and web off the list (in memory only); Delete from disk is refused.
        [
            ("add", show_add, &[("Cancel", Expect::Free), ("Clone 2 repositories", Expect::Held)]),
            (
                "add on one",
                |repos| {
                    show_add(repos);
                    repos.toggle_add_mark_of("acme/artcraft");
                    repos.toggle_add_mark_of("acme/artcraft-docs");
                },
                &[("Clone acme/artcraft", Expect::Held)],
            ),
            (
                "add failed",
                |repos| {
                    show_add(repos);
                    repos.remotes_state = devassist_core::repos::state::RemoteState::Failed("GitHub answered 502".to_owned());
                },
                &[("Cancel", Expect::Free)],
            ),
            ("remove", show_remove, &[("Cancel", Expect::Free), ("Forget", Expect::Forgot(&["api", "web"])), ("Delete from disk", Expect::Held)]),
            // The made-up folder is refused, or, should it be there, the held core refuses the import: either way nothing
            // changes.
            ("import", show_import, &[("Cancel", Expect::Free), ("Import", Expect::Free)]),
            (
                "import a folder that is there",
                |repos| {
                    show_import(repos);
                    repos.set_path_input(&std::env::temp_dir().display().to_string());
                },
                &[("Import", Expect::Held)],
            ),
            // The made-up folder on another drive is looked at once (the core's check of the folder), then the held
            // core refuses the move.
            ("move", show_move, &[("Cancel", Expect::Free), ("Move 2 repositories", Expect::Held)]),
            (
                "move where they are",
                |repos| {
                    show_move(repos);
                    repos.set_path_input(CLONE_DIR);
                },
                &[("Move", Expect::Free)],
            ),
            (
                "move into a folder that is no full path",
                |repos| {
                    show_move(repos);
                    repos.set_path_input("work");
                },
                &[("Cancel", Expect::Free), ("Move", Expect::Free)],
            ),
            // The held core checks the address by its text, then refuses the push: nothing is run or reached.
            ("push", show_push, &[("Cancel", Expect::Free), ("Push", Expect::Held)]),
            (
                "push to an address Git cannot push to",
                |repos| {
                    show_push(repos);
                    repos.set_service_input("my server");
                },
                &[("Push", Expect::Free)],
            ),
            (
                "push without an address",
                |repos| {
                    show_push(repos);
                    repos.set_service_input("");
                },
                &[("Cancel", Expect::Free), ("Push", Expect::Free)],
            ),
            ("group", show_group, &[("Cancel", Expect::Free), ("Move", Expect::Free)]),
            (
                "group into Tools",
                |repos| {
                    show_group(repos);
                    repos.set_group_name("Tools");
                },
                &[("Move", Expect::Free)],
            ),
            (
                "group without a name",
                |repos| {
                    show_group(repos);
                    repos.set_group_name("");
                },
                &[("Move", Expect::Free)],
            ),
            ("progress", show_progress, &[("Cancel", Expect::Held), ("Hide", Expect::Free)]),
            (
                "progress cancelling",
                |repos| {
                    show_progress(repos);
                    repos.job.as_mut().unwrap().cancelling = true;
                },
                &[("Cancelling…", Expect::Free), ("Hide", Expect::Free)],
            ),
        ]
    }

    /// Each dialog, opened as the core opens it on a fresh demo, and each of its buttons pressed; its keys; its scrim.
    fn press_every_button_of_the_dialogs(window: &mut Window, before: [usize; 5]) {
        let dialogs = walked_dialogs();
        for (name, open, buttons) in dialogs {
            for (words, expect) in buttons {
                for double in [false, true] {
                    fresh(window, open);
                    assert!(window.open(), "the {name} dialog did not open");
                    let said = window.said();
                    assert!(said.iter().any(|said| said == words), "the {name} dialog has no {words}: {said:?}");
                    let (place, _) = window.buttons().into_iter().find(|(_, said)| said == words).unwrap();
                    window.click(place.center());
                    if double {
                        // The second click lands where the button was: on the dialog, or on the screen once it closed.
                        window.click(place.center());
                    }
                    window.frame(Vec::new());
                    let what = format!("{words} in the {name} dialog{}", if double { ", double-clicked" } else { "" });
                    still_held(window, &what, *expect, before);
                }
            }
            // Esc, Enter, Tab and the arrows in it too.
            for key in [Key::Tab, Key::ArrowDown, Key::ArrowUp, Key::Enter, Key::Escape] {
                fresh(window, open);
                tap(window, key, None);
                still_held(window, &format!("{key:?} in the {name} dialog"), Expect::Free, before);
            }
        }
        // A click on each dialog's scrim.
        for open in [show_remove, show_group, show_progress, show_add, show_import, show_move, show_push] {
            fresh(window, open);
            window.click(pos(30.0, 450.0));
            still_held(window, "a click on the scrim", Expect::Free, before);
        }
    }

    /// Every place of each of this plan's overlays of [`walked_overlays`] (the menu with its side menu open, Add with
    /// its search, with its folder field and its rows, failed and searched, Import, Move and Push) a person can point at: the middle of every text it draws
    /// (each button's words, each row's name, description and note, each field's text or hint, each folder it
    /// suggests, each line and key of the menus, Retry, the row that lists an account) and the Add dialog's checkboxes,
    /// each clicked and double-clicked on a fresh demo with that overlay open. Nothing runs, is written or reaches out,
    /// and the status line says only the demo's words, or that the held core refused what was asked.
    fn click_everything_in_each_overlay(window: &mut Window, before: [usize; 5]) {
        let push_refused = push_for_two_refused();
        // The older overlays' buttons are pressed by name ([`press_every_button_of_the_dialogs`]).
        for (name, open, prepare) in walked_overlays().into_iter().filter(|(name, ..)| !OLDER_OVERLAYS.contains(name)) {
            fresh_overlay(window, name, open, prepare);
            let room = window.overlay_rect().unwrap_or_else(|| panic!("the {name} overlay has no place"));
            let mut points: Vec<egui::Pos2> =
                window.texts.iter().map(|(_, rect, _)| rect.center()).filter(|at| room.contains(*at)).chain(window.add_boxes()).collect();
            points.dedup_by(|a, b| a.distance(*b) < 2.0);
            assert!(points.len() >= 4, "the {name} overlay drew almost nothing: {points:?}");
            if name.starts_with("add") && name != "add failed" {
                assert!(!window.add_boxes().is_empty(), "the {name} overlay has no checkbox");
            }
            // The side menu's Push line, on api and web: refused, one repository is pushed at a time.
            let push_line = window
                .submenu_pane()
                .map(|side| menu::side_line_rects(side)[MigrateItem::ALL.iter().position(|item| *item == MigrateItem::Service).unwrap()]);
            // The menu on api and web shows no Show the forks.
            if window.menu_pane().is_some() {
                assert!(!menu::shown(window.repos()).contains(&MenuItem::ShowForks), "the {name} overlay shows Show the forks for two");
            }
            for at in points {
                for double in [false, true] {
                    fresh_overlay(window, name, open, prepare);
                    window.click(at);
                    if double {
                        window.click(at);
                    }
                    window.frame(Vec::new());
                    let what = format!("a {}click at {at:?} in the {name} overlay", if double { "double " } else { "" });
                    still_held(window, &what, Expect::Free, before);
                    if push_line.is_some_and(|line| line.contains(at)) {
                        check_said(window, &what, Says::OrRefused(&push_refused));
                    } else {
                        check_said(window, &what, quiet_in(name));
                    }
                }
            }
        }
    }

    /// Words typed into every field of the new dialogs, each on a fresh demo with the field's dialog open (the field
    /// has the keyboard), after its text and over it, then Enter: Add's search and folder field, Import's, Move's and
    /// Push's fields. Folders under the demo's made-up one are suggested from the demo's own list; nothing runs, is
    /// written or reaches out.
    fn type_into_every_field(window: &mut Window, before: [usize; 5]) {
        let typed = walked_words();
        let fields: [(&str, Opener, Prepare); 5] = [
            ("add", show_add, as_opened),
            (ADD_FOLDER, show_add, into_the_folder_field),
            ("import", show_import, as_opened),
            ("move", show_move, as_opened),
            ("push", show_push, as_opened),
        ];
        for (name, open, prepare) in fields {
            for words in &typed {
                for over in [false, true] {
                    fresh_overlay(window, name, open, prepare);
                    if over {
                        window.frame(vec![key_event(Key::A, Modifiers::COMMAND, true)]);
                        window.frame(vec![key_event(Key::A, Modifiers::COMMAND, false)]);
                    }
                    let was = field_text(window, name);
                    window.frame(vec![Event::Text(words.clone())]);
                    window.frame(Vec::new());
                    let what = format!("{words:?} typed into the {name} dialog{}", if over { " over its text" } else { "" });
                    // The words reached the field's owner: the core's search, folder or address, or Add's folder.
                    let now = field_text(window, name);
                    let wanted = if over { words.clone() } else { format!("{was}{words}") };
                    assert_eq!(now, wanted, "{what}: the text did not reach the field (it held {was:?})");
                    still_held(window, &what, Expect::Free, before);
                    tap(window, Key::Enter, None);
                    let what = format!("{what}, then Enter");
                    still_held(window, &what, Expect::Free, before);
                    says_held_or_nothing(window, &what);
                }
            }
        }
    }

    /// The words the walk types into every field: a folder's name, separators, the demo's made-up folders, an
    /// account, a word nothing matches, a home folder, quotes, and two addresses.
    fn walked_words() -> [String; 10] {
        let sep = std::path::MAIN_SEPARATOR;
        [
            "work".to_owned(),
            format!("{sep}"),
            format!("{CODE_DIR}{sep}"),
            format!("{CODE_DIR}{sep}w"),
            "acme/".to_owned(),
            "zzzz".to_owned(),
            "~/code".to_owned(),
            "\"quoted folder\"".to_owned(),
            "git@codeberg.org:acme/web.git".to_owned(),
            "https://gitlab.com/acme/web.git".to_owned(),
        ]
    }

    /// The text of the field the dialog `name` of [`type_into_every_field`] has the keyboard in, where its owner keeps
    /// it: the core's search (`add_filter`), Add's folder field (the dialog's own), the core's folder question
    /// (Import, Move) or its push address.
    fn field_text(window: &Window, name: &str) -> String {
        let repos = window.repos();
        match name {
            "add" => repos.add_filter.clone(),
            ADD_FOLDER => window.add_folder_text().expect("Add is not open"),
            "import" | "move" => repos.prompt.as_ref().expect("no folder question").input.clone(),
            _ => repos.service_prompt.as_ref().expect("no push question").input.clone(),
        }
    }

    /// Retry in the Add dialog, with GitHub failed (the test's seam: the catalog's failed state): clicked,
    /// double-clicked, and pressed by Enter once Tab gave it the focus. The held core asks GitHub nothing and says so
    /// (`HELD`: the press landed on Retry), and Add stays open on its failed state.
    fn press_retry_in_add(window: &mut Window, before: [usize; 5]) {
        for by in ["a click", "a double click", "Enter"] {
            fresh(window, show_add_failed);
            let retry = window.add_retry().expect("no Retry beside the failed status");
            assert_ne!(window.repos().status, devassist_core::repos::state::HELD, "held before Retry");
            match by {
                "a click" => window.click(retry.center()),
                "a double click" => {
                    window.click(retry.center());
                    window.click(retry.center());
                }
                _ => {
                    tap(window, Key::Tab, None);
                    assert!(window.add_retry_focused(), "Retry in Add: Tab did not give Retry the keys");
                    tap(window, Key::Enter, None);
                }
            }
            window.frame(Vec::new());
            let what = format!("Retry in Add by {by}");
            assert!(window.shows(Which::Add), "{what}: Add closed");
            let failed = matches!(window.repos().remotes_state, devassist_core::repos::state::RemoteState::Failed(_));
            assert!(failed, "{what}: the catalog is no longer failed");
            still_held(window, &what, Expect::Held, before);
        }
    }

    /// A press of `key` (typing `text`), its release, and a frame.
    fn tap(window: &mut Window, key: Key, text: Option<&str>) {
        let mut press = vec![key_event(key, Modifiers::NONE, true)];
        press.extend(text.map(|text| Event::Text(text.to_owned())));
        window.frame(press);
        window.frame(vec![key_event(key, Modifiers::NONE, false)]);
        window.frame(Vec::new());
    }

    /// A second later on egui's clock, so the next click is no double click with the last.
    fn pause(window: &mut Window) {
        let now = window.ctx.input(|input| input.time);
        window.frame_at(Vec::new(), Some(now + 1.0));
    }

    /// Opens the menu by the "…" of `row` and its side menu by its letter, on `window` as it is.
    fn open_side_menu_on(window: &mut Window, row: &str) {
        pause(window);
        let lines = crate::repos_view::lines(window.repos());
        let dots = table::dots_rect(window.layout().panel, &lines, 0.0, row).unwrap();
        window.click(dots.center());
        window.frame(Vec::new());
        assert!(window.shows(Which::Menu), "no menu on {row}");
        assert_eq!(window.repos().menu_highlight(), Some(MenuItem::Update), "the menu on {row} opened on a stale line");
        assert_eq!(window.repos().migrate_highlight(), None, "the menu on {row} opened with its side menu");
        tap(window, Key::T, Some("t"));
        assert_eq!(window.repos().migrate_highlight(), Some(MigrateItem::Folder), "the side menu on {row} did not open");
        assert!(window.submenu_pane().is_some(), "the side menu on {row} is not drawn");
    }

    /// One window, never restarted, through every new overlay in a row, each closed before the next opens: the menu
    /// with its side menu (closed by Esc held over several frames, then the menu by a fresh Esc), Add (typed into, its
    /// folder field's rows closed by Esc, then closed by Esc), Add again (its search empty, its folder field's rows
    /// shown again), Import (and again by a held `i`, which types nothing into it, closed by a held Space on its
    /// Cancel, which ticks nothing under it), Move, Push, and the menu again. Each opens clean (no stale highlight, no
    /// closed rows, a fresh key acts in it), and nothing runs, is written or reaches out.
    fn open_each_overlay_in_turn_on_one_window(before: [usize; 5]) {
        // The clone folder the demo's Add offers, so Add's folder field suggests the demo's folders as it opens.
        let mut start = repos();
        start.clone_dir = PathBuf::from(CLONE_DIR);
        let mut window = Window::new(crate::session::Session::demo(start));
        window.frame(Vec::new());
        let window = &mut window;
        // The menu and its side menu; Esc held closes the side menu only, a fresh Esc the menu.
        open_side_menu_on(window, "homelab");
        window.frame(vec![key_event(Key::Escape, Modifiers::NONE, true)]);
        for _ in 0..4 {
            window.frame(vec![Event::Key { key: Key::Escape, physical_key: None, pressed: true, repeat: true, modifiers: Modifiers::NONE }]);
            assert!(window.shows(Which::Menu) && window.repos().migrate_highlight().is_none(), "a held Esc closed more than the side menu");
        }
        window.frame(vec![key_event(Key::Escape, Modifiers::NONE, false)]);
        tap(window, Key::Escape, None);
        assert!(!window.open(), "a fresh Esc left the menu open");
        still_held(window, "the menu in turn", Expect::Free, before);
        // Add: typed into, its folder field's rows closed by Esc, closed by Esc.
        for round in 0..2 {
            tap(window, Key::A, Some("a"));
            assert!(window.shows(Which::Add), "a opened no Add ({round})");
            assert_eq!(window.repos().add_filter, "", "Add opened with a stale search ({round})");
            tap(window, Key::R, Some("r"));
            assert_eq!(window.repos().add_filter, "r", "a fresh letter did not type ({round})");
            tap(window, Key::Tab, None);
            assert!(window.add_folder_rows_open(), "Add's folder field's rows stayed closed ({round})");
            tap(window, Key::Escape, None);
            assert!(window.shows(Which::Add) && !window.add_folder_rows_open(), "Esc did not close the rows ({round})");
            tap(window, Key::Escape, None);
            assert!(!window.open(), "a fresh Esc left Add open ({round})");
            still_held(window, &format!("Add in turn ({round})"), Expect::Free, before);
        }
        // Import: typed into, closed by Esc.
        tap(window, Key::I, Some("i"));
        assert!(window.shows(Which::Folder), "i opened no Import");
        let typed = window.repos().prompt.as_ref().unwrap().input.clone();
        tap(window, Key::X, Some("x"));
        assert_eq!(window.repos().prompt.as_ref().unwrap().input, format!("{typed}x"), "a fresh letter did not type in Import");
        tap(window, Key::Escape, None);
        assert!(!window.open(), "Esc left Import open");
        still_held(window, "Import in turn", Expect::Free, before);
        // A key held across an overlay opening, and one held across its closing: `i` held opens Import and types
        // nothing into its field while it repeats; Space held on its Cancel closes it, and its repeats tick nothing.
        let repeat = |key: Key| Event::Key { key, physical_key: None, pressed: true, repeat: true, modifiers: Modifiers::NONE };
        window.frame(vec![key_event(Key::I, Modifiers::NONE, true), Event::Text("i".to_owned())]);
        assert!(window.shows(Which::Folder), "a held i opened no Import");
        let typed = window.repos().prompt.as_ref().unwrap().input.clone();
        for _ in 0..4 {
            window.frame(vec![repeat(Key::I), Event::Text("i".to_owned())]);
            assert_eq!(window.repos().prompt.as_ref().unwrap().input, typed, "the i held since Import opened typed into it");
        }
        window.frame(vec![key_event(Key::I, Modifiers::NONE, false)]);
        tap(window, Key::Tab, None);
        let ticks = window.repos().marked.clone();
        window.frame(vec![key_event(Key::Space, Modifiers::NONE, true), Event::Text(" ".to_owned())]);
        assert!(!window.open(), "Space on Import's Cancel did not close it");
        for _ in 0..4 {
            window.frame(vec![repeat(Key::Space), Event::Text(" ".to_owned())]);
            assert_eq!(window.repos().marked, ticks, "the Space held since Import closed ticked the table");
        }
        window.frame(vec![key_event(Key::Space, Modifiers::NONE, false)]);
        window.frame(Vec::new());
        assert_eq!(window.repos().marked, ticks);
        still_held(window, "a key held across Import", Expect::Free, before);
        // Move, by the side menu on the ticked api (api and web), and Push by the side menu on homelab alone.
        for (row, item, dialog) in [("api", MigrateItem::Folder, Which::Folder), ("homelab", MigrateItem::Service, Which::Push)] {
            open_side_menu_on(window, row);
            let letter = item.key().to_string();
            tap(window, Key::from_name(&letter.to_uppercase()).unwrap(), Some(&letter));
            assert!(window.shows(dialog), "the side menu's {item:?} opened no {dialog:?}");
            tap(window, Key::Escape, None);
            if dialog == Which::Folder {
                // Move's field opens at the demo's clone folder, whose folders it suggests: Esc closes those rows first.
                assert!(window.shows(dialog), "the first Esc closed Move, not its rows");
                tap(window, Key::Escape, None);
            }
            assert!(!window.open(), "Esc left {dialog:?} open");
            still_held(window, &format!("{dialog:?} in turn"), Expect::Free, before);
            says_held_or_nothing(window, &format!("{dialog:?} in turn"));
        }
        // The menu again: on its first line, its side menu closed, and a fresh Esc closes it.
        open_side_menu_on(window, "homelab");
        tap(window, Key::Escape, None);
        tap(window, Key::Escape, None);
        assert!(!window.open(), "a fresh Esc left the menu open at the end");
        still_held(window, "the menu again", Expect::Free, before);
        says_held_or_nothing(window, "the menu again");
    }

    /// What a press on the Repositories table of `window` could change, but for the core's line: the highlight, the
    /// ticks, the lines shown, the sort and the filter.
    fn screen_under(window: &Window) -> String {
        let repos = window.repos();
        let sorted = repos.sort == devassist_core::repos::state::SortMode::Name;
        format!("{:?} {:?} {} {sorted} {:?}", repos.selected, repos.marked, crate::repos_view::lines(repos).len(), repos.list_filter)
    }

    /// What the Repositories screen of `window` shows that a press could change, but for the overlay: the highlight,
    /// the ticks, the lines shown, the sort, the filter, who has the keyboard, the core's line and how often it spoke.
    fn table_now(window: &Window) -> String {
        let repos = window.repos();
        let focused = window.ctx.memory(egui::Memory::focused);
        format!(
            "{:?} {:?} {} {} {:?} {focused:?} {:?} {}",
            repos.selected,
            repos.marked,
            crate::repos_view::lines(repos).len(),
            repos.sort == devassist_core::repos::state::SortMode::Name,
            repos.list_filter,
            repos.status,
            repos.status_stamp()
        )
    }

    /// Every control of the toolbar and the top row of the Repositories screen of `window` as its last frame placed
    /// them, with their words: the filter field, the sort, the selection bar's items, the capsule's and the main button.
    fn table_controls(window: &Window) -> Vec<(String, egui::Rect)> {
        let layout = window.layout();
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(window.size[0], window.size[1]));
        let input = egui::RawInput { screen_rect: Some(screen), ..Default::default() };
        let mut controls = Vec::new();
        window
            .ctx
            .clone()
            .run_ui(input, |ui| {
                let plan = repos_screen::plan(ui.painter(), &layout, &window.session).unwrap();
                controls = repos_screen::control_places(ui.painter(), &plan);
            })
            .drop_without_applying_deltas();
        controls
    }

    /// Every place of the Repositories screen of `window` (as its last frame drew it) a person can point at, by name:
    /// across each line of the table in view (its tick, its "…" and seven places along it, a group's header too), every
    /// text of the head, the room under the last line, the status bar, and every control of the toolbar and the top
    /// row (the filter field among them).
    fn table_places(window: &Window) -> Vec<(String, egui::Pos2)> {
        let layout = window.layout();
        let lines = crate::repos_view::lines(window.repos());
        let body = table::body_rect(layout.panel);
        let tick_x = layout.panel.left() + crate::columns::columns(layout.panel.width()).check.left + 8.0;
        let (mut places, mut last) = (Vec::new(), body.top());
        for line in &lines {
            let key = match line {
                crate::repos_view::Line::Group(group) => group.key.clone(),
                crate::repos_view::Line::Repo(repo) => repo.key.clone(),
            };
            let dots = table::dots_rect(layout.panel, &lines, 0.0, &key).unwrap();
            if dots.height() <= 0.0 {
                continue;
            }
            last = last.max(dots.bottom());
            places.push((format!("the tick of {key}"), pos(tick_x, dots.center().y)));
            places.push((format!("the \"…\" of {key}"), dots.center()));
            for eighth in 1..8u8 {
                places.push((
                    format!("the line of {key}, {eighth} eighths along"),
                    pos(body.left() + body.width() * f32::from(eighth) / 8.0, dots.center().y),
                ));
            }
        }
        let texts_in = |room: egui::Rect| {
            window.texts.iter().filter(move |(_, rect, _)| room.contains(rect.center())).map(|(words, rect, _)| (words.clone(), rect.center()))
        };
        let heads: Vec<(String, egui::Pos2)> = texts_in(table::head_rect(layout.panel)).collect();
        assert!(heads.iter().any(|(words, _)| words == TABLE_HEAD), "the table's head is not drawn: {heads:?}");
        places.extend(heads.into_iter().map(|(words, at)| (format!("the head {words}"), at)));
        if last + 8.0 < body.bottom() {
            places.push(("the room under the last line".to_owned(), pos(body.center().x, f32::midpoint(last, body.bottom()))));
        }
        // The window's shell draws the status bar's words, not this screen: its room is pointed at.
        places.push(("the status bar".to_owned(), layout.status.center()));
        places.extend(table_controls(window).into_iter().map(|(words, rect)| (format!("the control {words}"), rect.center())));
        places
    }

    /// What the row's "…" of `key` leaves on a fresh demo in `probe`: the highlight, the ticks, what the menu acts on,
    /// its line, and how often the core spoke.
    fn as_its_dots_leave(probe: &mut Window, key: &str) -> String {
        fresh(probe, unchanged);
        let lines = crate::repos_view::lines(probe.repos());
        let dots = table::dots_rect(probe.layout().panel, &lines, 0.0, key).unwrap();
        probe.click(dots.center());
        probe.frame(Vec::new());
        assert!(probe.shows(Which::Menu), "the \"…\" of {key} opened no menu");
        let repos = probe.repos();
        format!("{:?} {:?} {:?} {:?} {}", repos.selected, repos.marked, repos.chosen(), repos.menu_highlight(), repos.status_stamp())
    }

    /// A right click on every place of [`table_places`], each on a fresh demo: on a repository's row (its tick and its
    /// "…" too) it opens that row's menu at the pointer, leaving the highlight and the ticks as the row's "…" does;
    /// anywhere else it does nothing at all (no tick, no fold, no sort, no keyboard in the filter, nothing pressed).
    /// Nothing runs, is written or reaches out, and the status line says only the demo's words.
    fn right_click_everything_on_the_table(window: &mut Window, before: [usize; 5]) {
        fresh(window, unchanged);
        let places = table_places(window);
        let panel = window.layout().panel;
        let mut probe = Window::new(crate::session::Session::demo(repos()));
        let mut dotted: HashMap<String, String> = HashMap::new();
        let mut menus = 0;
        for (name, at) in &places {
            fresh(window, unchanged);
            let was = table_now(window);
            let row = table::repo_at(panel, &crate::repos_view::lines(window.repos()), 0.0, *at).map(str::to_owned);
            window.right_click(*at);
            window.frame(Vec::new());
            let what = format!("a right click on {name} at {at:?}");
            still_held(window, &what, Expect::Free, before);
            says_held_or_nothing(window, &what);
            let Some(key) = row else {
                assert!(!window.open(), "{what}: an overlay opened");
                assert_eq!(table_now(window), was, "{what}: it acted");
                continue;
            };
            menus += 1;
            assert!(window.shows(Which::Menu), "{what}: no menu");
            assert_eq!((window.screen_menu(), window.screen_menu_at()), (Some(key.as_str()), Some(menu::Anchor::Point(*at))), "{what}");
            let wanted = dotted.entry(key.clone()).or_insert_with(|| as_its_dots_leave(&mut probe, &key)).clone();
            let repos = window.repos();
            let left = format!("{:?} {:?} {:?} {:?} {}", repos.selected, repos.marked, repos.chosen(), repos.menu_highlight(), repos.status_stamp());
            assert_eq!(left, wanted, "{what}: not as the row's \"…\" leaves it");
        }
        assert!(menus >= 12 * 9, "only {menus} right clicks landed on a repository's row");
        assert!(places.len() > menus + 20, "only {} places off the rows", places.len() - menus);
    }

    /// The row's menu opened by a right click on homelab's row, closed by Esc, by a click outside it (on a group's
    /// header) and by a right click outside it (on the same header), each on a fresh demo: it closes, and nothing under
    /// it acts (the header is not highlighted, nothing folds).
    fn close_the_menu_opened_by_a_right_click(window: &mut Window, before: [usize; 5]) {
        for how in ["Esc", "a click outside", "a right click outside"] {
            fresh(window, unchanged);
            let layout = window.layout();
            let lines = crate::repos_view::lines(window.repos());
            let row = table::dots_rect(layout.panel, &lines, 0.0, "homelab").unwrap();
            let header = table::dots_rect(layout.panel, &lines, 0.0, "group::home").unwrap();
            let (on_row, outside) = (pos(row.center().x - 400.0, row.center().y), pos(header.center().x - 400.0, header.center().y));
            window.right_click(on_row);
            window.frame(Vec::new());
            assert!(window.shows(Which::Menu) && !window.menu_pane().unwrap().contains(outside), "the menu on homelab is not open beside its header");
            let opened = table_now(window);
            match how {
                "Esc" => window.key(Key::Escape),
                "a click outside" => window.click(outside),
                _ => window.right_click(outside),
            }
            window.frame(Vec::new());
            window.frame(Vec::new());
            let what = format!("the menu opened by a right click, closed by {how}");
            assert!(!window.open() && window.repos().mode == Mode::List, "{what}: it stayed open");
            assert_eq!(table_now(window), opened, "{what}: it acted under the menu");
            still_held(window, &what, Expect::Free, before);
            says_held_or_nothing(window, &what);
        }
    }

    /// A frame of `window` at egui's clock `*time` moved on by `after` seconds, with `events`.
    fn frame_after(window: &mut Window, time: &mut f64, after: f64, events: Vec<Event>) {
        *time += after;
        window.frame_at(events, Some(*time));
    }

    /// The row's menu on the ticked api (for api and web), its side menu opened by the pointer resting on Migrate
    /// (not before its time, at it), then kept open by a straight move toward it across the line above Migrate (the way
    /// is checked to cross other lines), lighting none of them, and its first line (Move) clicked on the way's end: the Move dialog opens. Nothing runs, is written or
    /// reaches out at any step.
    fn rest_and_aim_toward_the_side_menu(window: &mut Window, before: [usize; 5]) {
        use crate::theme::SUBMENU_INTENT;
        fresh(window, unchanged);
        let lines = crate::repos_view::lines(window.repos());
        let dots = table::dots_rect(window.layout().panel, &lines, 0.0, "api").unwrap();
        window.click(dots.center());
        window.frame(Vec::new());
        assert!(window.shows(Which::Menu) && window.repos().migrate_highlight().is_none(), "no menu on api, or its side menu open");
        let migrate = menu::migrate_line_rect(window.menu_pane().unwrap(), &menu::shown(window.repos()));
        let mut time = window.ctx.input(|input| input.time) + 1.0;
        // Onto Migrate from the line above, then still.
        frame_after(window, &mut time, 0.0, vec![Event::PointerMoved(migrate.center() - egui::vec2(0.0, migrate.height()))]);
        frame_after(window, &mut time, 0.02, vec![Event::PointerMoved(migrate.center())]);
        frame_after(window, &mut time, f64::from(SUBMENU_INTENT) - 0.04, Vec::new());
        assert_eq!(window.repos().migrate_highlight(), None, "the side menu opened before its rest");
        still_held(window, "resting on Migrate, not long enough", Expect::Free, before);
        frame_after(window, &mut time, 0.05, Vec::new());
        frame_after(window, &mut time, 0.02, Vec::new());
        assert_eq!(window.repos().migrate_highlight(), Some(MigrateItem::Folder), "a rest on Migrate did not open the side menu");
        let side = window.submenu_pane().expect("the side menu is not drawn after the rest");
        still_held(window, "a rest on Migrate", Expect::Free, before);
        says_held_or_nothing(window, "a rest on Migrate");
        // Along Migrate to near its far end from the side menu, then a straight move to near the side menu's top corner,
        // a step every hundredth of a second: over the rule and the line above Migrate, through the gap.
        let lines_of_menu = menu::line_rects(window.menu_pane().unwrap(), &menu::shown(window.repos()));
        let start = if side.center().x < migrate.center().x {
            migrate.right_center() - egui::vec2(24.0, 0.0)
        } else {
            migrate.left_center() + egui::vec2(24.0, 0.0)
        };
        frame_after(window, &mut time, 0.02, vec![Event::PointerMoved(start)]);
        let corner = if side.center().x < migrate.center().x {
            egui::pos2(side.right() - 12.0, side.top() + 8.0)
        } else {
            egui::pos2(side.left() + 12.0, side.top() + 8.0)
        };
        let mut crossed = 0;
        for step in 1..=16u8 {
            let at = start.lerp(corner, f32::from(step) / 16.0);
            frame_after(window, &mut time, 0.01, vec![Event::PointerMoved(at)]);
            crossed += usize::from(lines_of_menu.iter().any(|line| *line != migrate && line.contains(at)));
            let what = format!("step {step} of the aim at the side menu");
            assert_eq!(
                (window.repos().menu_highlight(), window.submenu_pane().is_some()),
                (Some(MenuItem::Migrate), true),
                "{what}: the side menu closed or another line lit"
            );
            still_held(window, &what, Expect::Free, before);
        }
        assert!(crossed >= 3, "the aim crossed no other line of the menu ({crossed} steps)");
        // In the side menu, onto its first line.
        let target = menu::side_line_rects(side)[0].center();
        frame_after(window, &mut time, 0.01, vec![Event::PointerMoved(target)]);
        let button = |pressed| Event::PointerButton { pos: target, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
        frame_after(window, &mut time, 0.02, vec![button(true)]);
        frame_after(window, &mut time, 0.02, vec![button(false)]);
        frame_after(window, &mut time, 0.02, Vec::new());
        assert!(window.shows(Which::Folder), "the side menu's Move, reached by the aim, opened no dialog");
        still_held(window, "the side menu's Move, reached by the aim", Expect::Free, before);
        says_held_or_nothing(window, "the side menu's Move, reached by the aim");
    }

    /// A right click at `at` on `win` over four frames, as [`Window::right_click`] gives one, and a frame after it in
    /// which an overlay it opened is drawn.
    fn right_click_on(win: &mut Win, at: egui::Pos2) {
        let button = |pressed| Event::PointerButton { pos: at, button: egui::PointerButton::Secondary, pressed, modifiers: Modifiers::NONE };
        for events in [vec![Event::PointerMoved(at)], vec![button(true)], vec![button(false)], Vec::new(), Vec::new()] {
            win.frame(events);
        }
    }

    /// The fork whose row in the last frame of `win` holds `at`, with the lines its menu offers.
    fn fork_row_at(win: &Win, at: egui::Pos2) -> Option<(String, usize)> {
        let plan = win.plan.as_ref()?;
        let row = plan.rows.iter().find(|row| win.row(&row.owner).contains(at))?;
        let fork = win.view().forks.iter().find(|fork| fork.owner == row.owner)?;
        Some((row.owner.clone(), devassist_core::repos::forks::ForkMenuLine::of(fork).len()))
    }

    /// Checks that the fork menu of `owner` is open on `win` after the press `what`, drawn, that fork highlighted, and
    /// that nothing ran, was written or reached out, nor was said.
    fn fork_menu_open(win: &Win, what: &str, owner: &str, before: [usize; 5]) {
        let repos = win.repos();
        assert!(repos.mode == Mode::ForkMenu && repos.fork_menu().is_some_and(|menu| menu.fork == owner), "{what}: no menu for {owner}");
        assert!(crate::overlay::is_open(&win.ctx) && win.menu.is_some(), "{what}: the fork menu is not drawn");
        assert_eq!(win.chosen().as_deref(), Some(owner), "{what}: its fork is not highlighted");
        assert_eq!(repos.fork_notice(), None, "{what}: the core said something");
        held_in(repos, what, Expect::Free, before);
        said_in(repos, what, Says::HeldOrNothing);
    }

    /// A right click on every place of [`forks_presses`] on the forks screen, each on a fresh one: on a fork's row (its
    /// buttons too) it opens that fork's menu at the pointer, the fork highlighted, and Esc closes it leaving only that
    /// highlight; a fork whose row offers no button gets no menu, only the highlight; anywhere else (the button back,
    /// the top row, the toolbar, the head, the status bar, the room under the rows) it does nothing at all.
    fn right_click_everything_on_the_forks(win: &mut Win, before: [usize; 5]) {
        fresh_forks(win);
        let presses = forks_presses(win, true);
        let mut menus = 0;
        for (name, at, _, _) in presses {
            fresh_forks(win);
            let was = forks_now(win).unwrap();
            let fork = fork_row_at(win, at);
            right_click_on(win, at);
            let what = format!("a right click on {name}");
            match fork {
                Some((owner, lines)) if lines > 0 => {
                    menus += 1;
                    fork_menu_open(win, &what, &owner, before);
                    win.key(Key::Escape, None);
                    win.frame(Vec::new());
                    forks_left(win, &format!("{what}, then Esc"), &OnForks::Picked(owner), &was, before);
                }
                Some((owner, _)) => forks_left(win, &what, &OnForks::Picked(owner), &was, before),
                None => forks_left(win, &what, &OnForks::Nothing, &was, before),
            }
        }
        assert!(menus >= 12, "only {menus} right clicks opened a fork's menu");
    }

    /// Every page of the sidebar clicked, double-clicked and right-clicked, each on a fresh demo on the Repositories
    /// page: a click goes to its page (its item pressed and let go), where `l` and a click on the status bar are pressed
    /// too; a right click does nothing at all; nothing runs,
    /// is written or reaches out, and no overlay opens.
    fn press_every_page_of_the_sidebar(win: &mut Win, before: [usize; 5]) {
        use crate::shell::Page;
        fresh_win(win, unchanged);
        let rows = crate::shell::page_rows(win.pages_layout().sidebar);
        assert_eq!(rows.len(), Page::ALL.len(), "the sidebar does not show every page");
        for (page, rect) in rows {
            for how in ["a click", "a double click", "a right click"] {
                fresh_win(win, unchanged);
                assert_eq!(win.pages.page, Page::Repositories);
                match how {
                    "a right click" => right_click_on(win, rect.center()),
                    "a double click" => {
                        win.click(rect.center());
                        win.click(rect.center());
                    }
                    _ => {
                        win.click(rect.center());
                        // On a page of the shared screens: `l` and a click on the status bar, which show a hidden run
                        // (there is none). (The table's `l` says the core's sentence for no run; its walk has it.)
                        if page != Page::Repositories {
                            win.frame(Vec::new());
                            win.key(Key::L, Some("l"));
                            win.click(win.pages_layout().status.center());
                        }
                    }
                }
                win.frame(Vec::new());
                let what = format!("{how} on the sidebar's {}", page.name());
                held_in(win.repos(), &what, Expect::Free, before);
                said_in(win.repos(), &what, Says::HeldOrNothing);
                assert!(!crate::overlay::is_open(&win.ctx), "{what}: an overlay opened");
                let wanted = if how == "a right click" { Page::Repositories } else { page };
                assert_eq!(win.pages.page, wanted, "{what}: not on the page it should be");
            }
        }
        // The sidebar's round button and the window's own three (close, maximise, minimise: they ask the window, not
        // the core; none is drawn on macOS), clicked and right-clicked: the page stays, nothing runs.
        let layout = win.pages_layout();
        let caption = |index: f32| {
            let right = layout.captions.right() - index * crate::theme::CAPTION_BUTTON;
            pos(right - crate::theme::CAPTION_BUTTON / 2.0, layout.captions.center().y)
        };
        let places =
            [("the sidebar's button", layout.toggle.center()), ("close", caption(0.0)), ("maximise", caption(1.0)), ("minimise", caption(2.0))];
        for (name, at) in places {
            for right in [false, true] {
                fresh_win(win, unchanged);
                if right {
                    right_click_on(win, at);
                } else {
                    win.click(at);
                }
                win.frame(Vec::new());
                let what = format!("a {}click on {name}", if right { "right " } else { "" });
                held_in(win.repos(), &what, Expect::Free, before);
                said_in(win.repos(), &what, Says::HeldOrNothing);
                assert!(!crate::overlay::is_open(&win.ctx) && win.pages.page == Page::Repositories, "{what}: an overlay opened or the page changed");
                // Only a click on the sidebar's button hides the sidebar.
                assert_eq!(win.pages.sidebar_shown, right || name != "the sidebar's button", "{what}: the sidebar");
            }
        }
    }

    /// The drawing's run (`--show running`) with nine more updates waiting behind it: Home's card ends in "and N more".
    fn running_and_more(repos: &mut Repos) {
        show_running(repos);
        for entry in ENTRIES.iter().take(9) {
            repos.hold_waiting(devassist_core::repos::state::HeldWish::Update { names: vec![local(entry).folder], skipped: None });
        }
    }

    /// The middle of the words `words` the last frame of `win` painted.
    fn words_at(win: &Win, words: &str) -> egui::Pos2 {
        let window = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(win.size[0], win.size[1]));
        win.texts_in(window).into_iter().rev().find(|(said, _)| said == words).map_or_else(|| panic!("no {words}"), |(_, rect)| rect.center())
    }

    /// Every control of Home pressed, each on a fresh demo on Home with the drawing's run under way and updates waiting
    /// behind it (as `--show running`, nine more waiting): the card's button goes to its page; "Cancel all", clicked
    /// and double-clicked, is refused by the held core; a click on the running row, `l` and a click on the status bar
    /// show the run's dialog; a waiting row does nothing; "and N more" goes to the queue. Then `l` and a click on the
    /// status bar with that run on every page of the shared screens. Nothing runs, is written or reaches out.
    fn press_every_control_of_home(win: &mut Win, before: [usize; 5]) {
        use crate::shell::Page;
        fn plan(win: &Win) -> crate::home_screen::Plan {
            crate::home_screen::plan(&crate::shell::layout(egui::vec2(win.size[0], win.size[1]), true, false), &win.session)
        }
        type Press = (&'static str, fn(&mut Win), Option<Page>, Expect, Option<Which>);
        let fresh_home = |win: &mut Win| {
            fresh_win(win, running_and_more);
            win.pages.page = Page::Home;
            win.frame(Vec::new());
            win.frame(Vec::new());
        };
        let presses: [Press; 8] = [
            (
                "Open Repositories",
                |win| win.click(words_at(win, crate::home_screen::OPEN_REPOSITORIES)),
                Some(Page::Repositories),
                Expect::Free,
                None,
            ),
            ("Cancel all", |win| win.click(words_at(win, crate::queue_screen::CANCEL_ALL)), None, Expect::Held, None),
            (
                "Cancel all, double-clicked",
                |win| {
                    let at = words_at(win, crate::queue_screen::CANCEL_ALL);
                    win.click(at);
                    win.click(at);
                },
                None,
                Expect::Held,
                None,
            ),
            ("the running row", |win| win.click(plan(win).rows[0].center()), None, Expect::Free, Some(Which::Progress)),
            ("a waiting row", |win| win.click(plan(win).rows[1].center()), None, Expect::Free, None),
            ("and N more", |win| win.click(plan(win).more_row.unwrap().center()), Some(Page::Queue), Expect::Free, None),
            ("l", |win| win.key(Key::L, Some("l")), None, Expect::Free, Some(Which::Progress)),
            (
                "a click on the status bar",
                |win| {
                    let status = crate::shell::layout(egui::vec2(win.size[0], win.size[1]), true, false).status;
                    win.click(status.center());
                },
                None,
                Expect::Free,
                Some(Which::Progress),
            ),
        ];
        for (name, press, page, expect, dialog) in presses {
            fresh_home(win);
            let stamp = win.repos().status_stamp();
            assert!(plan(win).more > 0, "Home's card does not end in \"and N more\"");
            press(win);
            win.frame(Vec::new());
            let what = format!("{name} on Home");
            held_in(win.repos(), &what, expect, before);
            said_in(win.repos(), &what, Says::HeldOrFetching);
            assert_eq!(win.pages.page, page.unwrap_or(Page::Home), "{what}: not on the page it should be");
            assert_eq!(crate::dialogs::which(win.repos()), dialog, "{what}: the dialog");
            if matches!(expect, Expect::Free) && dialog.is_none() {
                assert_eq!(win.repos().status_stamp(), stamp, "{what}: the core said something");
            }
            if matches!(expect, Expect::Held) {
                assert_eq!(win.repos().status_stamp(), stamp + 1, "{what}: refused other than once");
            }
        }
        // `l` and a click on the status bar with the run under way, on every page of the shared screens.
        for page in [Page::Home, Page::Queue, Page::LastUpdate] {
            for how in ["l", "a click on the status bar"] {
                fresh_home(win);
                win.pages.page = page;
                win.frame(Vec::new());
                if how == "l" {
                    win.key(Key::L, Some("l"));
                } else {
                    let status = crate::shell::layout(egui::vec2(win.size[0], win.size[1]), true, false).status;
                    win.click(status.center());
                }
                win.frame(Vec::new());
                let what = format!("{how} on {} with a run", page.name());
                held_in(win.repos(), &what, Expect::Free, before);
                said_in(win.repos(), &what, Says::HeldOrFetching);
                assert_eq!(crate::dialogs::which(win.repos()), Some(Which::Progress), "{what}: the run is not shown");
                assert_eq!(win.pages.page, page, "{what}: the page changed");
            }
        }
    }

    /// The four-task run of `queue_run` under way with 200 more updates waiting behind it: the Queue page's long list.
    fn queue_and_many(repos: &mut Repos) {
        queue_run(repos);
        hold_waiting_updates(repos, 200);
    }

    /// Every control of the Queue page pressed, each on a fresh demo on the Queue page with a four-task run under way
    /// and 202 updates waiting behind it: "Cancel all", clicked and double-clicked, is refused by the held core; a click
    /// on the run's row, `l` and a click on the status bar show the run's dialog; a click on each of its items shows it
    /// on that item; a waiting row does nothing; the wheel over the list and every key that scrolls it move it and do
    /// nothing else. Then the empty queue, its keys and a click on its sentence. Nothing runs, is written or reaches out.
    fn press_every_control_of_the_queue(win: &mut Win, before: [usize; 5]) {
        use crate::shell::Page;
        type Press = (&'static str, fn(&mut Win), Expect, Option<Which>, bool);
        fn plan(win: &Win) -> crate::queue_screen::Plan {
            crate::queue_screen::plan(&crate::shell::layout(egui::vec2(win.size[0], win.size[1]), true, false), &win.session)
        }
        let fresh_queue = |win: &mut Win, start: fn(&mut Repos)| {
            fresh_win(win, start);
            win.pages.page = Page::Queue;
            win.frame(Vec::new());
            win.frame(Vec::new());
        };
        let wheel = |win: &mut Win| {
            win.frame(vec![Event::PointerMoved(plan(win).body.center()), crate::dialogs::testing::wheel(-300.0)]);
            for _ in 0..20 {
                win.frame(Vec::new());
            }
        };
        let presses: [Press; 14] = [
            ("Cancel all", |win| win.click(words_at(win, crate::queue_screen::CANCEL_ALL)), Expect::Held, None, false),
            (
                "Cancel all, double-clicked",
                |win| {
                    let at = words_at(win, crate::queue_screen::CANCEL_ALL);
                    win.click(at);
                    win.click(at);
                },
                Expect::Held,
                None,
                false,
            ),
            ("the run's row", |win| win.click(plan(win).line(0, 0.0).center()), Expect::Free, Some(Which::Progress), false),
            ("its first item", |win| win.click(plan(win).line(1, 0.0).center()), Expect::Free, Some(Which::Progress), false),
            ("its second item", |win| win.click(plan(win).line(2, 0.0).center()), Expect::Free, Some(Which::Progress), false),
            ("its third item", |win| win.click(plan(win).line(3, 0.0).center()), Expect::Free, Some(Which::Progress), false),
            ("its fourth item", |win| win.click(plan(win).line(4, 0.0).center()), Expect::Free, Some(Which::Progress), false),
            ("a waiting row", |win| win.click(plan(win).line(5, 0.0).center()), Expect::Free, None, false),
            ("the wheel over the list", wheel, Expect::Free, None, true),
            ("Down", |win| win.key(Key::ArrowDown, None), Expect::Free, None, true),
            ("Page Down", |win| win.key(Key::PageDown, None), Expect::Free, None, true),
            ("End", |win| win.key(Key::End, None), Expect::Free, None, true),
            ("l", |win| win.key(Key::L, Some("l")), Expect::Free, Some(Which::Progress), false),
            (
                "a click on the status bar",
                |win| {
                    let status = crate::shell::layout(egui::vec2(win.size[0], win.size[1]), true, false).status;
                    win.click(status.center());
                },
                Expect::Free,
                Some(Which::Progress),
                false,
            ),
        ];
        for (name, press, expect, dialog, scrolls) in presses {
            fresh_queue(win, queue_and_many);
            let stamp = win.repos().status_stamp();
            press(win);
            win.frame(Vec::new());
            let what = format!("{name} on the Queue page");
            held_in(win.repos(), &what, expect, before);
            said_in(win.repos(), &what, Says::HeldOrFetching);
            assert_eq!(win.pages.page, Page::Queue, "{what}: not on the page it should be");
            assert_eq!(crate::dialogs::which(win.repos()), dialog, "{what}: the dialog");
            assert_eq!(crate::queue_screen::scroll(&win.ctx) > 0.0, scrolls, "{what}: the list's scroll");
            if matches!(expect, Expect::Free) && dialog.is_none() {
                assert_eq!(win.repos().status_stamp(), stamp, "{what}: the core said something");
            }
            if matches!(expect, Expect::Held) {
                assert_eq!(win.repos().status_stamp(), stamp + 1, "{what}: refused other than once");
            }
        }
        // Up, Page Up and Home from the end of the list: back up, nothing else.
        for (name, key) in [("Up", Key::ArrowUp), ("Page Up", Key::PageUp), ("Home", Key::Home)] {
            fresh_queue(win, queue_and_many);
            win.key(Key::End, None);
            let (stamp, end) = (win.repos().status_stamp(), crate::queue_screen::scroll(&win.ctx));
            win.key(key, None);
            win.frame(Vec::new());
            let what = format!("{name} at the end of the Queue page");
            held_in(win.repos(), &what, Expect::Free, before);
            assert!(crate::queue_screen::scroll(&win.ctx) < end, "{what}: the list did not move up");
            assert_eq!((win.repos().status_stamp(), crate::dialogs::which(win.repos())), (stamp, None), "{what}: something else happened");
        }
        // The empty queue: its keys, a click on its sentence and on its head do nothing.
        fresh_queue(win, unchanged);
        assert!(win.ink(crate::queue_screen::NOTHING_QUEUED).is_some(), "the empty queue says nothing");
        let stamp = win.repos().status_stamp();
        for key in [Key::ArrowDown, Key::ArrowUp, Key::PageDown, Key::PageUp, Key::End, Key::Home, Key::L] {
            win.key(key, None);
        }
        win.click(words_at(win, crate::queue_screen::NOTHING_QUEUED));
        win.click(words_at(win, crate::queue_screen::RUNNING_NOW));
        win.frame(Vec::new());
        held_in(win.repos(), "the empty Queue page", Expect::Free, before);
        assert_eq!((win.repos().status_stamp(), crate::dialogs::which(win.repos())), (stamp, None), "the empty Queue page did something");
        assert_eq!(win.pages.page, Page::Queue);
    }

    /// The drawing's run with its dialog hidden (`--show progress-hidden`), api's output sixty lines longer: more than
    /// the Last update page's output box shows, so its wheel has something to scroll.
    fn progress_with_lines(repos: &mut Repos) {
        show_progress_hidden(repos);
        let job = repos.job.as_mut().expect("no run");
        for line in 0..60 {
            job.on(JobEvent::Line(format!("api line {line}"), false));
        }
    }

    /// The drawing's run, ended with web failed, its dialog hidden.
    fn progress_failed(repos: &mut Repos) {
        show_progress_hidden(repos);
        let job = repos.job.as_mut().expect("no run");
        job.on(JobEvent::Done(0, String::new()));
        job.on(JobEvent::Start(1));
        job.on(JobEvent::Failed(1, "the remote hung up".to_owned()));
        job.finish(Err("Updated 1, 1 failed: web".to_owned()), false);
    }

    /// Every control of the Last update page pressed, each on a fresh demo on the page with the drawing's run under way,
    /// its dialog hidden (`--show progress-hidden`), its output long: "Show progress", `l` and a click on the status bar
    /// show the run's dialog; a click on a task, Down and Up pick it (in memory, the core's pick); the wheel over the
    /// output scrolls it back; the wheel over the tasks does nothing more. Then the run ended with a failure (no "Show
    /// progress"; its tasks, keys and output) and the page without a run (its keys, `l`, a click on its sentence).
    /// Nothing runs, is written or reaches out.
    fn press_every_control_of_the_last_update(win: &mut Win, before: [usize; 5]) {
        use crate::shell::Page;
        type Press = (&'static str, fn(&mut Win), Option<Which>, (Option<usize>, bool));
        /// The wheel turned back over the text `words`, and the frames of its glide.
        fn wheel_over(win: &mut Win, words: &str) {
            win.frame(vec![Event::PointerMoved(words_at(win, words)), crate::dialogs::testing::wheel(120.0)]);
            for _ in 0..20 {
                win.frame(Vec::new());
            }
        }
        /// A click on the status bar.
        fn status(win: &mut Win) {
            let status = crate::shell::layout(egui::vec2(win.size[0], win.size[1]), true, false).status;
            win.click(status.center());
        }
        let fresh_last = |win: &mut Win, start: fn(&mut Repos)| {
            fresh_win(win, start);
            win.pages.page = Page::LastUpdate;
            win.frame(Vec::new());
            win.frame(Vec::new());
        };
        // Each press, the dialog it opens, and the task the core then shows with whether the output was scrolled back.
        let presses: [Press; 9] = [
            ("Show progress", |win| win.click(words_at(win, crate::last_screen::SHOW_PROGRESS)), Some(Which::Progress), (Some(0), false)),
            ("a click on web", |win| win.click(words_at(win, "web")), None, (Some(1), false)),
            ("a click on api", |win| win.click(words_at(win, "api")), None, (Some(0), false)),
            ("Down", |win| win.key(Key::ArrowDown, None), None, (Some(1), false)),
            (
                "Down and Up",
                |win| {
                    win.key(Key::ArrowDown, None);
                    win.key(Key::ArrowUp, None);
                },
                None,
                (Some(0), false),
            ),
            ("the wheel over the output", |win| wheel_over(win, "api line 59"), None, (Some(0), true)),
            ("the wheel over the tasks", |win| wheel_over(win, "web"), None, (Some(0), false)),
            ("l", |win| win.key(Key::L, Some("l")), Some(Which::Progress), (Some(0), false)),
            ("a click on the status bar", status, Some(Which::Progress), (Some(0), false)),
        ];
        for (name, press, dialog, (shown, scrolled)) in presses {
            fresh_last(win, progress_with_lines);
            let stamp = win.repos().status_stamp();
            press(win);
            win.frame(Vec::new());
            let what = format!("{name} on the Last update page");
            held_in(win.repos(), &what, Expect::Free, before);
            said_in(win.repos(), &what, Says::HeldOrFetching);
            assert_eq!(win.pages.page, Page::LastUpdate, "{what}: not on the page it should be");
            assert_eq!(crate::dialogs::which(win.repos()), dialog, "{what}: the dialog");
            let job = win.repos().job.as_ref().expect("the run went");
            assert_eq!((Some(job.shown()), job.scroll > 0), (shown, scrolled), "{what}: the task shown, the output scrolled");
            if dialog.is_none() {
                assert_eq!(win.repos().status_stamp(), stamp, "{what}: the core said something");
            }
        }
        // The run ended with a failure: no "Show progress"; a click on a task, the keys and the wheel only show.
        fresh_last(win, progress_failed);
        assert!(win.ink(crate::last_screen::SHOW_PROGRESS).is_none(), "an ended run offers its progress");
        let stamp = win.repos().status_stamp();
        win.click(words_at(win, "api"));
        win.key(Key::ArrowDown, None);
        win.key(Key::ArrowUp, None);
        win.frame(Vec::new());
        held_in(win.repos(), "the ended run on the Last update page", Expect::Free, before);
        assert_eq!((win.repos().status_stamp(), crate::dialogs::which(win.repos())), (stamp, None), "the ended run's page did something");
        // No run: the core's sentence; its keys and a click on it do nothing, and `l` has the core say once that
        // nothing has run, as on every page.
        fresh_last(win, unchanged);
        assert!(win.ink(devassist_core::repos::state::NOTHING_UPDATED).is_some(), "the page without a run says nothing");
        let stamp = win.repos().status_stamp();
        for key in [Key::ArrowDown, Key::ArrowUp, Key::L] {
            win.key(key, None);
        }
        win.key(Key::L, Some("l"));
        win.click(words_at(win, devassist_core::repos::state::NOTHING_UPDATED));
        status(win);
        win.frame(Vec::new());
        held_in(win.repos(), "the Last update page without a run", Expect::Free, before);
        assert_eq!((win.repos().status_stamp(), crate::dialogs::which(win.repos())), (stamp + 1, None), "the page without a run did something");
        assert_eq!(win.repos().status, devassist_core::repos::state::NOTHING_UPDATED);
        assert_eq!(win.pages.page, Page::LastUpdate);
    }

    /// Opens the fork menu of `owner` by a right click on its row's middle, on `win` as it is.
    fn open_fork_menu_on(win: &mut Win, owner: &str, before: [usize; 5]) {
        let at = win.row(owner).center();
        right_click_on(win, at);
        fork_menu_open(win, &format!("a right click on the row of {owner}"), owner, before);
    }

    /// Every line of the fork menu on bob (who has both), clicked, each on a fresh forks screen: the held core refuses
    /// it, once, bob highlighted, and the menu closes; then a fork menu closed by Esc, by a click outside (on the head)
    /// and by a right click outside (there too): it closes, and nothing under it acts.
    fn run_and_close_the_fork_menu(win: &mut Win, before: [usize; 5]) {
        let lines = devassist_core::repos::forks::ForkMenuLine::ALL.len();
        for index in 0..lines {
            fresh_forks(win);
            let was = forks_now(win).unwrap();
            open_fork_menu_on(win, FORK_HIGHLIGHTED, before);
            let rects = menu::fork_line_rects(win.menu.unwrap(), win.repos());
            assert_eq!(rects.len(), lines, "bob's menu does not offer every line");
            win.click(rects[index].center());
            win.frame(Vec::new());
            forks_left(win, &format!("the fork menu's line {index} on bob"), &OnForks::HeldOn(FORK_HIGHLIGHTED.to_owned()), &was, before);
        }
        fresh_forks(win);
        let owner = win
            .plan
            .as_ref()
            .unwrap()
            .rows
            .iter()
            .map(|row| row.owner.clone())
            .find(|owner| owner != FORK_HIGHLIGHTED && fork_row_at(win, win.row(owner).center()).is_some_and(|(_, lines)| lines > 0))
            .expect("no other fork with a menu");
        let head = win
            .texts_in(table::head_rect(win.pages_layout().panel))
            .into_iter()
            .find(|(words, _)| words == FORKS_HEAD)
            .map(|(_, rect)| rect.center())
            .expect("no head");
        for how in ["Esc", "a click outside", "a right click outside"] {
            fresh_forks(win);
            let was = forks_now(win).unwrap();
            open_fork_menu_on(win, &owner, before);
            assert!(!win.menu.unwrap().contains(head), "the fork menu lies over the head");
            match how {
                "Esc" => win.key(Key::Escape, None),
                "a click outside" => win.click(head),
                _ => right_click_on(win, head),
            }
            win.frame(Vec::new());
            win.frame(Vec::new());
            forks_left(win, &format!("the fork menu closed by {how}"), &OnForks::Picked(owner.clone()), &was, before);
        }
    }

    fn pos(x: f32, y: f32) -> egui::Pos2 {
        egui::pos2(x, y)
    }

    /// The head of the forks' table: drawn while the forks screen shows.
    const FORKS_HEAD: &str = "Fork";
    /// The head of the Repositories table: drawn while the table shows.
    const TABLE_HEAD: &str = "Repository";

    /// What the forks screen shows before a press, to tell what the press changed: the highlighted fork, the sort, the
    /// segment, the filter, and how often the core has spoken.
    #[derive(Clone, Debug, PartialEq)]
    struct ForksNow {
        chosen: Option<String>,
        sort: devassist_core::repos::state::ForkSort,
        changed_only: bool,
        filter: String,
        stamp: u64,
    }

    /// What `win`'s forks screen shows now; `None` while the forks are closed.
    fn forks_now(win: &Win) -> Option<ForksNow> {
        let repos = win.repos();
        let view = repos.forks.as_ref()?;
        Some(ForksNow {
            chosen: view.chosen().map(|fork| fork.owner.clone()),
            sort: view.sort,
            changed_only: view.changed_only,
            filter: view.filter.clone(),
            stamp: repos.status_stamp(),
        })
    }

    /// What one press on the forks screen must leave.
    #[derive(Clone, Debug, PartialEq)]
    enum OnForks {
        /// Nothing changes at all: the forks open, the same highlight, sort, segment and filter, nothing said.
        Nothing,
        /// The highlight moves; nothing said.
        Moved,
        /// The highlight on this fork (a click on its row); nothing said.
        Picked(String),
        /// The held core refuses what was asked, once, saying so; all else as it was.
        Held,
        /// The held core refuses it once, saying so, this fork highlighted (its row's button, a double click on its
        /// row).
        HeldOn(String),
        /// The core's notice that there is no run to show, once (`l` with no run).
        NoRun,
        /// Read again: the forks still shown, the same highlight, nothing said.
        Read,
        /// The core's next sort; nothing said.
        Sorted,
        /// The segment "With changes" (`true`) or "All" chosen; nothing said.
        Segment(bool),
        /// The other segment; nothing said.
        Switched,
        /// The keyboard in the filter, with this text; nothing said.
        Typing(String),
        /// The filter's text this, the keyboard out of it; nothing said.
        Filtered(String),
        /// Back to the Repositories table: the forks closed, the sidebar as it was.
        Back,
    }

    /// The sort the core takes after `sort` (`Repos::cycle_fork_sort`), asked of a demo of its own.
    fn next_sort(sort: devassist_core::repos::state::ForkSort) -> devassist_core::repos::state::ForkSort {
        let mut probe = repos();
        show_forks(&mut probe);
        probe.set_fork_sort(sort);
        probe.cycle_fork_sort();
        probe.forks.as_ref().map_or(sort, |view| view.sort)
    }

    /// The core's notice for `l` with no run, asked of a demo of its own: its words, and that it is no error.
    fn no_run() -> String {
        let mut probe = repos();
        probe.show_job();
        assert!(!probe.status_error && probe.job.is_none(), "the core showed a run");
        probe.status
    }

    /// The core's notice of "Show the forks" for `row` alone, whose forks are not cloned, in a window's words, asked
    /// of a demo of its own.
    fn not_cloned(row: &str) -> String {
        let mut probe = repos();
        probe.clear_marks();
        probe.pick(row);
        probe.open_forks_plain();
        assert!(probe.status_error && probe.forks.is_none(), "the core opened the forks of {row}");
        probe.status
    }

    /// Checks, after the press `what` on the forks screen of `win` (it showed `was` before), that nothing ran, was
    /// written or reached out since `before`, that exactly one screen is drawn, and that the press left what `expect`
    /// says: the forks' state, the core's notice in the status bar, and nothing else.
    fn forks_left(win: &Win, what: &str, expect: &OnForks, was: &ForksNow, before: [usize; 5]) {
        let repos = win.repos();
        let held = matches!(expect, OnForks::Held | OnForks::HeldOn(_));
        held_in(repos, what, if held { Expect::Held } else { Expect::Free }, before);
        assert!(!crate::overlay::is_open(&win.ctx), "{what}: an overlay opened");
        assert!(repos.job.is_none(), "{what}: a run was made");
        if *expect == OnForks::Back {
            assert!(repos.forks.is_none() && win.plan.is_none(), "{what}: the forks are still open");
            assert!(win.drew(TABLE_HEAD) && !win.drew(FORKS_HEAD), "{what}: not the Repositories table alone");
            assert!(win.pages.sidebar_shown, "{what}: the sidebar went");
            said_in(repos, what, Says::HeldOrNothing);
            return;
        }
        let now = forks_now(win).unwrap_or_else(|| panic!("{what}: the forks closed"));
        assert!(win.plan.is_some() && !win.drew(TABLE_HEAD), "{what}: the forks screen is not drawn alone");
        let mut wanted = ForksNow { stamp: was.stamp, ..was.clone() };
        let mut notice = None;
        match expect {
            OnForks::Nothing | OnForks::Read | OnForks::Back => {}
            OnForks::Moved => {
                assert_ne!(now.chosen, was.chosen, "{what}: the highlight did not move");
                wanted.chosen.clone_from(&now.chosen);
            }
            OnForks::Picked(owner) => wanted.chosen = Some(owner.clone()),
            OnForks::Held | OnForks::HeldOn(_) => {
                if let OnForks::HeldOn(owner) = expect {
                    wanted.chosen = Some(owner.clone());
                }
                wanted.stamp += 1;
                notice = Some((devassist_core::repos::state::HELD.to_owned(), false));
            }
            OnForks::NoRun => {
                wanted.stamp += 1;
                notice = Some((no_run(), false));
            }
            OnForks::Sorted => wanted.sort = next_sort(was.sort),
            OnForks::Segment(on) => wanted.changed_only = *on,
            OnForks::Switched => wanted.changed_only = !was.changed_only,
            OnForks::Typing(text) | OnForks::Filtered(text) => {
                assert_eq!(win.typing(), matches!(expect, OnForks::Typing(_)), "{what}: the filter's keyboard");
                // What the filter shows decides what is highlighted.
                wanted.filter.clone_from(text);
                wanted.chosen.clone_from(&now.chosen);
            }
        }
        assert_eq!(now, wanted, "{what}: the forks changed otherwise");
        let said = repos.fork_notice().map(|(said, error)| (said.to_owned(), error));
        assert_eq!(said, notice, "{what}: the core said otherwise");
        // The status bar says it: the core's notice, else the forks' own sentence.
        let bar = notice.map_or_else(|| repos.forks.as_ref().map_or_else(String::new, ForksView::summary), |(said, _)| said);
        assert_eq!(win.status().0, bar, "{what}: the status bar says otherwise");
        if *expect != OnForks::NoRun {
            said_in(repos, what, Says::HeldOrNothing);
        }
    }

    /// The walk's window on a fresh demo with `start` done to it.
    fn fresh_win(win: &mut Win, start: impl FnOnce(&mut Repos)) {
        let mut repos = repos();
        start(&mut repos);
        win.restart(crate::session::Session::demo(repos));
    }

    /// The walk's window on a fresh demo with the forks of api open, as `--show forks` opens them, showing the forks
    /// screen alone with bob highlighted.
    fn fresh_forks(win: &mut Win) {
        fresh_win(win, show_forks);
        assert!(win.plan.is_some() && win.drew(FORKS_HEAD) && !win.drew(TABLE_HEAD), "the forks screen is not shown alone");
        assert_eq!(win.chosen().as_deref(), Some(FORK_HIGHLIGHTED));
    }

    /// What one input of [`every_input`] does on the forks screen with bob highlighted and no filter, as the
    /// terminal's keys there are read: the window's own reading is not asked.
    fn on_forks(press: &[Event]) -> OnForks {
        match press {
            [Event::Key { key, modifiers, .. }] if !(modifiers.ctrl || modifiers.alt || modifiers.command || modifiers.mac_cmd) => match key {
                Key::ArrowUp | Key::ArrowDown | Key::PageUp | Key::PageDown | Key::Home | Key::End => OnForks::Moved,
                // bob has a folder.
                Key::Enter => OnForks::Held,
                Key::Escape | Key::Backspace => OnForks::Back,
                Key::F5 => OnForks::Read,
                _ => OnForks::Nothing,
            },
            [Event::Text(typed)] => match typed.as_str() {
                "j" | "k" => OnForks::Moved,
                // Open bob's folder, his page on GitHub (he is there), fetch the forks.
                "o" | "O" | "g" | "G" | "u" | "U" => OnForks::Held,
                "r" => OnForks::Read,
                "l" | "L" => OnForks::NoRun,
                "s" | "S" => OnForks::Sorted,
                "c" | "C" => OnForks::Switched,
                "/" => OnForks::Typing(String::new()),
                _ => OnForks::Nothing,
            },
            [Event::Text(slash), Event::Text(typed)] if slash == "/" => OnForks::Typing(typed.clone()),
            _ => OnForks::Nothing,
        }
    }

    /// Every input of [`every_input`] on the forks screen, each on a fresh one: whatever it is, nothing runs, is
    /// written or reaches out, and it does what the terminal's key does there, or nothing; `q`, Left and the
    /// Repositories screen's own keys do nothing at all.
    fn press_every_key_on_the_forks(win: &mut Win, before: [usize; 5]) {
        let mut seen: Vec<std::mem::Discriminant<OnForks>> = Vec::new();
        for (press, release) in every_input() {
            fresh_forks(win);
            let was = forks_now(win).unwrap();
            win.frame(press.clone());
            win.frame(release);
            win.frame(Vec::new());
            let expect = on_forks(&press);
            forks_left(win, &format!("{press:?} on the forks"), &expect, &was, before);
            if !seen.contains(&std::mem::discriminant(&expect)) {
                seen.push(std::mem::discriminant(&expect));
            }
        }
        // Every key of the screen was among them: to move, open, read, show a run, sort, switch, filter, go back.
        let keys = [
            OnForks::Nothing,
            OnForks::Moved,
            OnForks::Held,
            OnForks::NoRun,
            OnForks::Read,
            OnForks::Sorted,
            OnForks::Switched,
            OnForks::Typing(String::new()),
            OnForks::Back,
        ];
        for kind in keys {
            assert!(seen.contains(&std::mem::discriminant(&kind)), "no key of the forks did {kind:?}");
        }
        // The keys that open a fork, with a fork highlighted that has no folder (a-petrov) and the one gone from
        // GitHub (old-contrib), and the top row's "Open the folder": the held core refuses before it looks at the fork,
        // so the demo says its held notice, not why that fork cannot be opened (a live core's words, tested on the
        // forks screen with a core that is not held).
        for owner in ["a-petrov", FETCH_GONE] {
            for (key, text) in [(Key::Enter, None), (Key::O, Some("o")), (Key::G, Some("g"))] {
                fresh_forks(win);
                win.repos_mut().pick_fork(owner);
                win.frame(Vec::new());
                let was = forks_now(win).unwrap();
                assert_eq!(was.chosen.as_deref(), Some(owner));
                win.key(key, text);
                win.frame(Vec::new());
                forks_left(win, &format!("{key:?} on {owner}"), &OnForks::Held, &was, before);
            }
            fresh_forks(win);
            win.repos_mut().pick_fork(owner);
            win.frame(Vec::new());
            let was = forks_now(win).unwrap();
            let open = win.control("Open the folder").center();
            win.click(open);
            win.frame(Vec::new());
            forks_left(win, &format!("Open the folder on {owner}"), &OnForks::Held, &was, before);
        }
    }

    /// Everything on the forks screen a person can point at, from the last frame of `win`, each with what a click and
    /// a double click on it must leave: the button back, the top row's and the toolbar's controls; and in the
    /// design's window (`rows`) every row (its name cell and each other cell's middle), both buttons of each row that
    /// has them, the head row's cells, the status bar's items and the panel's room under the rows.
    fn forks_presses(win: &Win, rows: bool) -> Vec<(String, egui::Pos2, OnForks, OnForks)> {
        let layout = win.pages_layout();
        let plan = win.plan.as_ref().expect("the forks are not shown");
        let back = crate::assets::icon(crate::assets::Icon::ArrowLeft).to_string();
        assert!(win.texts_in(layout.toggle).iter().any(|(words, _)| *words == back), "no button back");
        let mut presses = vec![("the button back".to_owned(), layout.toggle.center(), OnForks::Back, OnForks::Back)];
        let sort = widgets_capitalised(win);
        for (words, rect) in win.controls() {
            let (once, twice) = match words.as_str() {
                "Filter by owner or name" => (OnForks::Typing(String::new()), OnForks::Typing(String::new())),
                "All" => (OnForks::Segment(false), OnForks::Segment(false)),
                "With changes" => (OnForks::Segment(true), OnForks::Segment(true)),
                "Read again" => (OnForks::Read, OnForks::Read),
                // bob, highlighted, has a folder; and the forks are fetched: refused, once.
                "Open the folder" | "Fetch the forks" => (OnForks::Held, OnForks::Held),
                // A double click sorts once.
                said if said == sort => (OnForks::Sorted, OnForks::Sorted),
                other => panic!("a control the walk does not know: {other}"),
            };
            // Drawn: its words where it has room for them, else its place in the plan, inside the window.
            let room = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(win.size[0], win.size[1]));
            assert!(rect.is_positive() && room.contains_rect(*rect), "{words}: not placed in the window");
            if win.size == crate::theme::WINDOW && words != "Filter by owner or name" {
                assert!(win.drew(words), "{words} is not drawn");
            }
            presses.push((words.clone(), rect.center(), once, twice));
        }
        if !rows {
            return presses;
        }
        let body = table::body_rect(layout.panel);
        let columns = plan.columns;
        let mut last = body.top();
        for row in &plan.rows {
            let place = win.row(&row.owner);
            assert!(body.contains_rect(place), "{}: not in view", row.owner);
            assert!(win.drew(&row.fork.text), "{}: its row is not drawn", row.owner);
            last = last.max(place.bottom());
            let spans = [Some(columns.fork), columns.branches, columns.pulls, Some(columns.ahead), columns.newest, Some(columns.state)];
            for span in spans.into_iter().flatten() {
                let at = pos(place.left() + span.left + span.width / 2.0, place.center().y);
                presses.push((
                    format!("the row of {} at {at:?}", row.owner),
                    at,
                    OnForks::Picked(row.owner.clone()),
                    OnForks::HeldOn(row.owner.clone()),
                ));
            }
            let [folder, github] = win.row_buttons_of(&row.owner);
            assert_eq!((folder.is_some(), github.is_some()), (row.folder, row.github), "{}: its buttons", row.owner);
            for (button, name) in [(folder, "folder"), (github, "GitHub")] {
                if let Some(button) = button {
                    let once = OnForks::HeldOn(row.owner.clone());
                    presses.push((format!("the {name} button of {}", row.owner), button.center(), once.clone(), once));
                }
            }
        }
        let head = table::head_rect(layout.panel);
        let heads = win.texts_in(head);
        assert!(heads.iter().any(|(words, _)| words == FORKS_HEAD), "the head row is not drawn: {heads:?}");
        for (words, rect) in heads {
            presses.push((format!("the head {words}"), rect.center(), OnForks::Nothing, OnForks::Nothing));
        }
        let items = win.texts_in(layout.status);
        assert!(items.len() >= 2, "the status bar's items are not drawn: {items:?}");
        for (words, rect) in items {
            presses.push((format!("the status bar's {words}"), rect.center(), OnForks::Nothing, OnForks::Nothing));
        }
        let under = pos(body.center().x, f32::midpoint(last, body.bottom()));
        assert!(under.y > last + 4.0 && body.contains(under), "no room under the rows");
        presses.push(("the panel under the rows".to_owned(), under, OnForks::Nothing, OnForks::Nothing));
        presses
    }

    /// The sort's words as the forks' toolbar shows them in `win`'s last frame.
    fn widgets_capitalised(win: &Win) -> String {
        crate::widgets::capitalised(win.view().sort.label())
    }

    /// Every place of [`forks_presses`] clicked and double-clicked, each on a fresh forks screen, in the design's window
    /// and the smallest the app allows (where the top row shows its icons alone): each press lands, does what it is
    /// for once, and nothing runs, is written or reaches out.
    fn click_everything_on_the_forks(win: &mut Win, before: [usize; 5]) {
        for size in [crate::theme::WINDOW, crate::theme::MIN_WINDOW] {
            win.size = size;
            fresh_forks(win);
            let presses = forks_presses(win, size == crate::theme::WINDOW);
            for (name, at, once, twice) in presses {
                for double in [false, true] {
                    fresh_forks(win);
                    let was = forks_now(win).unwrap();
                    win.click(at);
                    if double {
                        win.click(at);
                    }
                    win.frame(Vec::new());
                    let what = format!("a {}click on {name} of the forks at {size:?}", if double { "double " } else { "" });
                    forks_left(win, &what, if double { &twice } else { &once }, &was, before);
                }
            }
        }
        win.size = crate::theme::WINDOW;
    }

    /// The walk's words typed into the forks' filter, each on a fresh forks screen with the keyboard put there by `/`:
    /// the text reaches the core's filter (`ForksView::filter`); then Esc clears it and keeps the keyboard there, Enter
    /// leaves the field and keeps it, Down leaves it with the highlight where it was.
    fn type_into_the_forks_filter(win: &mut Win, before: [usize; 5]) {
        for words in walked_words() {
            for then in [Key::Escape, Key::Enter, Key::ArrowDown] {
                fresh_forks(win);
                let was = forks_now(win).unwrap();
                win.letter('/');
                assert!(win.typing(), "/ did not put the keyboard in the filter");
                win.frame(vec![Event::Text(words.clone())]);
                win.frame(Vec::new());
                let what = format!("{words:?} typed into the forks' filter");
                assert_eq!(win.view().filter, words, "{what}: the text did not reach the core");
                forks_left(win, &what, &OnForks::Typing(words.clone()), &was, before);
                let typed = forks_now(win).unwrap();
                win.key(then, None);
                win.frame(Vec::new());
                let what = format!("{what}, then {then:?}");
                let expect = match then {
                    Key::Escape => OnForks::Typing(String::new()),
                    _ => OnForks::Filtered(words.clone()),
                };
                forks_left(win, &what, &expect, &was, before);
                if then == Key::ArrowDown {
                    assert_eq!(win.chosen(), typed.chosen, "{what}: the Down that left the field moved the highlight");
                }
            }
        }
    }

    /// How the held fetch of `repos` stands: its title, whether it runs and is being cancelled, what each task said,
    /// its count and pause, where it fetches into, and its stamp.
    fn held_job(repos: &Repos) -> String {
        let job = repos.job.as_ref().expect("no run");
        let said: Vec<Vec<&String>> = job.items.iter().map(|item| item.output.iter().collect()).collect();
        format!(
            "{} {} {} {said:?} {:?} {:?} {}",
            job.title,
            job.running(),
            job.cancelling,
            repos.fork_progress(),
            repos.fork_job_into(),
            repos.job_stamp()
        )
    }

    /// Whether the progress dialog is open over the forks screen of `win`.
    fn fetch_open(win: &Win) -> bool {
        crate::dialogs::which(win.repos()) == Some(Which::Progress) && crate::overlay::is_open(&win.ctx)
    }

    /// The walk's window on a fresh demo as `--show forks-fetching` opens it: the forks screen under the held fetch's
    /// dialog, its count drawn.
    fn fresh_fetch(win: &mut Win) {
        fresh_win(win, show_forks_fetching);
        win.frame(Vec::new());
        assert!(fetch_open(win) && win.drew(&format!("{FETCH_DONE} of {FETCH_TOTAL} forks, 8 at a time")), "the fetch's dialog is not open");
        assert!(win.plan.is_some(), "the forks are not under the dialog");
    }

    /// Checks, after the press `what` in or over the fetch's dialog on the forks screen, that nothing ran, was written
    /// or reached out, that the held fetch is as `job` was, and that the forks are under it; with the dialog hidden,
    /// the forks screen alone.
    fn fetch_left(win: &Win, what: &str, job: &str, before: [usize; 5]) {
        let repos = win.repos();
        held_in(repos, what, Expect::Free, before);
        assert_eq!(held_job(repos), job, "{what}: the held fetch changed");
        assert!(repos.forks.is_some() && win.plan.is_some() && !win.drew(TABLE_HEAD), "{what}: the forks are not under the dialog");
        said_in(repos, what, Says::HeldOrFetching);
    }

    /// The fetch's dialog over the forks screen (`--show forks-fetching`), each press on a fresh one: every input of
    /// [`every_input`]; Cancel and Hide clicked and double-clicked; a click and a double click on every text it draws
    /// (its title, the line under it, the count's inset, the pause, the output) and on its scrim; Tab, the arrows, Enter
    /// and Esc; and Hide, then `l` on the forks, which shows it again, and Hide, then a click on the status bar, which
    /// does too. Nothing ends or changes the held fetch; Cancel says the held notice.
    fn walk_the_fetch_dialog_over_the_forks(win: &mut Win, before: [usize; 5]) {
        for (press, release) in every_input() {
            fresh_fetch(win);
            let job = held_job(win.repos());
            win.frame(press.clone());
            win.frame(release);
            win.frame(Vec::new());
            fetch_left(win, &format!("{press:?} in the fetch's dialog"), &job, before);
        }
        // Where its buttons and texts are: the dialog stands where the window's bridge places it, whatever screen is
        // under it; a probe on the same demo gives the places, and each is checked drawn on the forks screen.
        let mut probe = Window::new(crate::session::Session::demo({
            let mut repos = repos();
            show_forks_fetching(&mut repos);
            repos
        }));
        probe.frame(Vec::new());
        probe.frame(Vec::new());
        let room = probe.overlay_rect().expect("the probe's dialog has no place");
        let buttons = probe.buttons();
        assert_eq!(buttons.iter().map(|(_, words)| words.as_str()).collect::<Vec<_>>(), ["Cancel", "Hide"]);
        fresh_fetch(win);
        let drawn = win.texts_in(room);
        let mut points: Vec<(String, egui::Pos2)> = drawn.iter().map(|(words, rect)| (format!("its text {words:?}"), rect.center())).collect();
        assert!(points.len() >= 6, "the fetch's dialog drew almost nothing: {drawn:?}");
        for (place, words) in &buttons {
            assert!(win.drew(words), "the fetch's dialog has no {words}");
            points.push((format!("its {words}"), place.center()));
        }
        points.push(("its scrim".to_owned(), pos(room.left() / 2.0, room.center().y)));
        for (name, at) in points {
            for double in [false, true] {
                fresh_fetch(win);
                let (job, stamp) = (held_job(win.repos()), win.repos().status_stamp());
                win.click(at);
                if double {
                    win.click(at);
                }
                win.frame(Vec::new());
                let what = format!("a {}click on {name} in the fetch's dialog", if double { "double " } else { "" });
                fetch_left(win, &what, &job, before);
                // A text on a button (its words) presses it.
                let on = buttons.iter().find(|(place, _)| place.contains(at)).map(|(_, words)| words.as_str());
                match on {
                    Some("Cancel") => {
                        assert_eq!(win.repos().status, devassist_core::repos::state::HELD, "{what}: not refused");
                        // Each click is a press of its own: the held core keeps no cancelling, so Cancel stays (a live
                        // run's first click makes it "Cancelling…", which cannot be pressed).
                        assert_eq!(win.repos().status_stamp(), stamp + if double { 2 } else { 1 }, "{what}: refused otherwise");
                        assert!(fetch_open(win), "{what}: the dialog closed");
                    }
                    Some(_) => assert!(!fetch_open(win) && win.drew(FORKS_HEAD), "{what}: the dialog is not hidden"),
                    None if name == "its scrim" => assert!(fetch_open(win), "{what}: the dialog closed"),
                    _ => assert_eq!(win.repos().status_stamp(), stamp, "{what}: the core was asked something"),
                }
            }
        }
        for key in [Key::Tab, Key::ArrowDown, Key::ArrowUp, Key::Enter, Key::Escape] {
            fresh_fetch(win);
            let job = held_job(win.repos());
            win.key(key, None);
            win.frame(Vec::new());
            fetch_left(win, &format!("{key:?} in the fetch's dialog"), &job, before);
        }
        // Hidden, then shown again by `l` on the forks, as it was.
        fresh_fetch(win);
        let job = held_job(win.repos());
        let hide = buttons.iter().find(|(_, words)| words == "Hide").map(|(place, _)| place.center()).unwrap();
        win.click(hide);
        win.frame(Vec::new());
        assert!(!fetch_open(win) && win.plan.is_some(), "Hide did not hide the fetch's dialog");
        fetch_left(win, "Hide in the fetch's dialog", &job, before);
        win.letter('l');
        win.frame(Vec::new());
        assert!(fetch_open(win) && win.drew(&format!("{FETCH_DONE} of {FETCH_TOTAL} forks, 8 at a time")), "l did not show the fetch again");
        fetch_left(win, "l on the forks, after Hide", &job, before);
        // Hidden again (a second later, so no click is part of a double click with the one before), then shown by a
        // click on the status bar, as on the table.
        win.step = 1.0;
        win.frame(Vec::new());
        win.step = 0.02;
        win.click(hide);
        win.frame(Vec::new());
        assert!(!fetch_open(win), "Hide did not hide the fetch's dialog again");
        let bar = win.pages_layout().status.center();
        win.click(bar);
        win.frame(Vec::new());
        assert!(
            fetch_open(win) && win.drew(&format!("{FETCH_DONE} of {FETCH_TOTAL} forks, 8 at a time")),
            "a click on the status bar did not show the fetch again"
        );
        fetch_left(win, "a click on the status bar, after Hide", &job, before);
    }

    /// The demo with exactly one repository chosen: no ticks, `row` highlighted.
    fn one_chosen(repos: &mut Repos, row: &str) {
        repos.clear_marks();
        repos.pick(row);
    }

    /// How "Show the forks" is chosen in the walk's ways in.
    #[derive(Clone, Copy, Debug)]
    enum Chosen {
        /// `f` on the list.
        ListKey,
        /// Enter on the menu's line, highlighted by Down.
        Enter,
        /// The menu's letter.
        Letter,
        /// A click on the menu's line.
        Click,
        /// A double click on it.
        DoubleClick,
    }

    /// Opens the menu by the "…" of `row` on `win` as it is.
    fn open_menu_on(win: &mut Win, row: &str) {
        let at = win.dots(row).center();
        win.click(at);
        win.frame(Vec::new());
        assert!(win.repos().mode == Mode::Menu && win.menu.is_some(), "no menu on {row}");
        assert_eq!(win.repos().chosen(), [row]);
    }

    /// The place of `item`'s line in the menu `win` drew last.
    fn menu_line(win: &Win, item: MenuItem) -> egui::Rect {
        menu::line_rect(win.menu.expect("no menu"), &menu::shown(win.repos()), item)
    }

    /// The ways into the forks on a demo where exactly one repository is chosen, each on a fresh one: `f` on the list
    /// and the menu's "Show the forks" by Enter, by its letter, by a click and by a double click open the held forks of
    /// api (and read no disk), and say the core's notice for homelab, whose forks are not cloned; the menu's other two
    /// forks' lines, by letter and by click, and the top row's "Update all forks", by a click and a double click, are
    /// refused by the held core, once.
    fn walk_the_ways_into_the_forks(win: &mut Win, before: [usize; 5]) {
        for row in [FORKS_OF, "homelab"] {
            for by in [Chosen::ListKey, Chosen::Enter, Chosen::Letter, Chosen::Click, Chosen::DoubleClick] {
                fresh_win(win, |repos| one_chosen(repos, row));
                assert!(win.drew(TABLE_HEAD) && win.plan.is_none(), "the list is not shown");
                let stamp = win.repos().status_stamp();
                if !matches!(by, Chosen::ListKey) {
                    open_menu_on(win, row);
                }
                let what = format!("Show the forks of {row} by {by:?}");
                if win.menu.is_some() && !menu::shown(win.repos()).contains(&MenuItem::ShowForks) {
                    // homelab's forks are not cloned: its menu has no Show the forks, and its letter does nothing.
                    assert_ne!(row, FORKS_OF, "{what}: not shown");
                    if matches!(by, Chosen::Letter) {
                        win.letter(MenuItem::ShowForks.key());
                        win.frame(Vec::new());
                    }
                    held_in(win.repos(), &what, Expect::Free, before);
                    assert!(win.repos().mode == Mode::Menu && win.menu.is_some() && win.repos().forks.is_none(), "{what}: the menu closed");
                    assert_eq!(win.repos().status_stamp(), stamp, "{what}: something was said: {}", win.repos().status);
                    continue;
                }
                let line = win.menu.map(|_| menu_line(win, MenuItem::ShowForks));
                match by {
                    Chosen::ListKey => win.letter('f'),
                    Chosen::Enter => {
                        for _ in 0..menu::shown(win.repos()).iter().position(|item| *item == MenuItem::ShowForks).unwrap() {
                            win.key(Key::ArrowDown, None);
                        }
                        assert_eq!(win.repos().menu_highlight(), Some(MenuItem::ShowForks));
                        win.key(Key::Enter, None);
                    }
                    Chosen::Letter => win.letter(MenuItem::ShowForks.key()),
                    Chosen::Click => win.click(line.unwrap().center()),
                    Chosen::DoubleClick => {
                        win.click(line.unwrap().center());
                        win.click(line.unwrap().center());
                    }
                }
                for _ in 0..3 {
                    win.frame(Vec::new());
                }
                held_in(win.repos(), &what, Expect::Free, before);
                assert!(!crate::overlay::is_open(&win.ctx), "{what}: an overlay is open");
                if row == FORKS_OF {
                    assert!(win.plan.is_some() && win.drew(FORKS_HEAD) && !win.drew(TABLE_HEAD), "{what}: the forks are not shown alone");
                    assert_eq!(win.view().repo, FORKS_OF, "{what}");
                    assert_eq!(win.repos().fork_notice(), None, "{what}: the forks say something");
                    assert_eq!(win.repos().status_stamp(), stamp, "{what}: the press said or ran something");
                    said_in(win.repos(), &what, Says::HeldOrNothing);
                } else {
                    let words = not_cloned(row);
                    assert!(win.repos().forks.is_none() && win.drew(TABLE_HEAD), "{what}: the forks opened");
                    assert_eq!(win.repos().status, words, "{what}: not the core's notice");
                    said_in(win.repos(), &what, Says::OrRefused(&words));
                }
            }
            // The menu's other forks' lines: refused, once.
            for item in [MenuItem::Forks, MenuItem::AllForks] {
                for by_click in [false, true] {
                    fresh_win(win, |repos| one_chosen(repos, row));
                    open_menu_on(win, row);
                    let stamp = win.repos().status_stamp();
                    if by_click {
                        let at = menu_line(win, item).center();
                        win.click(at);
                    } else {
                        win.letter(item.key());
                    }
                    win.frame(Vec::new());
                    let what = format!("the menu's {item:?} on {row} by {}", if by_click { "a click" } else { "its letter" });
                    held_in(win.repos(), &what, Expect::Held, before);
                    assert_eq!(win.repos().status_stamp(), stamp + 1, "{what}: refused more than once");
                    assert!(win.repos().mode == Mode::List && !crate::overlay::is_open(&win.ctx), "{what}: the menu stayed");
                }
            }
        }
        // The top row's "Update all forks", the capsule's third: refused, once, by a click and a double click.
        fresh_win(win, |repos| one_chosen(repos, FORKS_OF));
        let at = update_all_forks_place(win);
        for double in [false, true] {
            fresh_win(win, |repos| one_chosen(repos, FORKS_OF));
            let stamp = win.repos().status_stamp();
            win.click(at);
            if double {
                win.click(at);
            }
            win.frame(Vec::new());
            let what = format!("a {}click on Update all forks with one repository chosen", if double { "double " } else { "" });
            held_in(win.repos(), &what, Expect::Held, before);
            assert_eq!(win.repos().status_stamp(), stamp + 1, "{what}: refused more than once");
            assert!(win.repos().forks.is_none() && win.repos().job.is_none(), "{what}");
        }
    }

    /// The middle of the top row's "Update all forks" (the capsule's third) on the Repositories screen of `win`.
    fn update_all_forks_place(win: &Win) -> egui::Pos2 {
        let layout = win.pages_layout();
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(win.size[0], win.size[1]));
        let (mut controls, mut top) = (Vec::new(), None);
        let input = egui::RawInput { screen_rect: Some(screen), ..Default::default() };
        win.ctx
            .clone()
            .run_ui(input, |ui| {
                let plan = repos_screen::plan(ui.painter(), &layout, &win.session).unwrap();
                controls = repos_screen::control_places(ui.painter(), &plan);
                top = repos_screen::top_row(&plan);
            })
            .drop_without_applying_deltas();
        let (capsule, _) = top.expect("no top row");
        let in_capsule: Vec<egui::Rect> = controls.iter().map(|(_, place)| *place).filter(|place| capsule.contains_rect(*place)).collect();
        assert_eq!(in_capsule.len(), 3, "the capsule holds {} actions", in_capsule.len());
        assert!(win.drew("Update all forks"), "Update all forks is not drawn");
        in_capsule[2].center()
    }

    /// A press of `key` (typing `text`) held over several frames, its first frame and its repeats, then let go.
    fn hold(win: &mut Win, key: Key, text: Option<&str>) {
        let down = |repeat| {
            let mut events = vec![Event::Key { key, physical_key: None, pressed: true, repeat, modifiers: Modifiers::NONE }];
            events.extend(text.map(|text| Event::Text(text.to_owned())));
            events
        };
        win.frame(down(false));
        for _ in 0..5 {
            win.frame(down(true));
        }
        win.frame(vec![key_event(key, Modifiers::NONE, false)]);
        win.frame(Vec::new());
    }

    /// Checks that `win` draws exactly one screen: the forks (`forks`) or the Repositories table.
    fn one_screen(win: &Win, forks: bool, what: &str) {
        let shows = (win.plan.is_some() && win.drew(FORKS_HEAD), win.drew(TABLE_HEAD));
        assert_eq!(shows, (forks, !forks), "{what}: the screens drawn (forks, table)");
    }

    /// One window, never restarted, from the list through the forks and back, a key held across each hand-over: Enter
    /// held opens the menu on the ticked api alone (and runs none of its lines), `f` held its "Show the forks" (the
    /// forks screen gets none of it), `u` held asks for the fetch once (refused), the demo's fetch given to the held
    /// core as `--show forks-fetching` gives it (a held session starts none: pressed, its fetch is refused), Esc held
    /// hides its dialog (the forks stay), `l` held shows it again, Hide hides it, and `back` (Esc or Backspace) held
    /// goes back to the list, where its repeats do nothing. Each step draws one screen and runs nothing; the list's
    /// ticks, filter, scroll and highlight are as they were.
    fn through_the_forks_and_back_on_one_window(win: &mut Win, back: Key, before: [usize; 5]) {
        win.size = crate::theme::MIN_WINDOW;
        fresh_win(win, |repos| {
            one_chosen(repos, FORKS_OF);
            repos.toggle_mark_of(FORKS_OF);
            repos.set_list_filter("a");
        });
        // The table scrolled a little, api still in view.
        let panel = win.pages_layout().panel;
        win.frame(vec![Event::PointerMoved(panel.center()), crate::dialogs::testing::wheel(-30.0)]);
        // egui smooths a turn of the wheel over frames: until it stands.
        let mut scroll = f32::NAN;
        while win.pages.repos_screen().scroll().to_bits() != scroll.to_bits() {
            scroll = win.pages.repos_screen().scroll();
            for _ in 0..10 {
                win.frame(Vec::new());
            }
        }
        assert!(scroll > 0.0, "the table did not scroll");
        let list = |win: &Win| {
            let repos = win.repos();
            (repos.marked.clone(), repos.list_filter.clone(), repos.selected.clone(), win.pages.repos_screen().scroll())
        };
        let was = list(win);
        assert_eq!(win.repos().chosen(), [FORKS_OF]);
        one_screen(win, false, "the list");
        // Enter held: the menu, and none of its lines.
        let stamp = win.repos().status_stamp();
        hold(win, Key::Enter, None);
        assert!(win.repos().mode == Mode::Menu && win.menu.is_some(), "a held Enter opened no menu");
        assert_eq!(win.repos().menu_highlight(), Some(MenuItem::Update), "the held Enter moved in the menu");
        assert_eq!(win.repos().status_stamp(), stamp, "the held Enter ran a line of the menu");
        held_in(win.repos(), "a held Enter on the list", Expect::Free, before);
        // f held: the forks of api, and nothing on them.
        hold(win, Key::F, Some("f"));
        one_screen(win, true, "a held f in the menu");
        let forks = forks_now(win).unwrap();
        assert_eq!((forks.filter.as_str(), forks.stamp, win.typing()), ("", stamp, false), "the held f acted on the forks");
        held_in(win.repos(), "a held f in the menu", Expect::Free, before);
        // u held: the fetch asked for once, refused.
        hold(win, Key::U, Some("u"));
        one_screen(win, true, "a held u on the forks");
        assert_eq!(win.repos().status_stamp(), stamp + 1, "the held u asked more than once");
        held_in(win.repos(), "a held u on the forks", Expect::Held, before);
        // The demo's fetch, given to the held core: its dialog over the forks.
        let into = win.view().dest.clone();
        let lines = fetch_lines(&into);
        let said: Vec<(&str, bool)> = lines.iter().map(|(line, progress)| (line.as_str(), *progress)).collect();
        win.repos_mut().hold_fork_job(FORKS_OF, &said);
        win.frame(Vec::new());
        win.frame(Vec::new());
        assert!(fetch_open(win), "the fetch's dialog did not open");
        let job = held_job(win.repos());
        one_screen(win, true, "the fetch's dialog");
        // Esc held: the dialog hidden, the forks stay.
        hold(win, Key::Escape, None);
        assert!(!fetch_open(win), "a held Esc did not hide the fetch's dialog");
        one_screen(win, true, "a held Esc in the fetch's dialog");
        fetch_left(win, "a held Esc in the fetch's dialog", &job, before);
        // l held: shown again, and nothing in it.
        hold(win, Key::L, Some("l"));
        assert!(fetch_open(win), "a held l did not show the fetch again");
        fetch_left(win, "a held l on the forks", &job, before);
        // Hide, then back.
        let mut probe = Window::new(crate::session::Session::demo({
            let mut repos = repos();
            show_forks_fetching(&mut repos);
            repos
        }));
        probe.size = win.size;
        probe.frame(Vec::new());
        probe.frame(Vec::new());
        let hide = probe.buttons().into_iter().find(|(_, words)| words == "Hide").map(|(place, _)| place.center()).unwrap();
        win.click(hide);
        win.frame(Vec::new());
        assert!(!fetch_open(win), "Hide did not hide the fetch's dialog");
        fetch_left(win, "Hide in the fetch's dialog", &job, before);
        one_screen(win, true, "Hide");
        // `back` held: the forks close, and its repeats do nothing on the list (Esc would clear its filter there,
        // Backspace edit it).
        let what = format!("a held {back:?} back from the forks");
        let stamp = win.repos().status_stamp();
        hold(win, back, None);
        one_screen(win, false, &what);
        assert_eq!(list(win), was, "{what}: the list is not as it was");
        assert!(
            win.pages.sidebar_shown && win.ctx.memory(|memory| memory.focused().is_none()),
            "{what}: the sidebar went or a field took the keyboard"
        );
        assert_eq!(win.repos().status_stamp(), stamp, "{what}: the core said something");
        held_in(win.repos(), &what, Expect::Free, before);
        // The held fetch still runs, hidden: the status line says so.
        said_in(win.repos(), &what, Says::HeldOrFetching);
        // A fresh Esc acts on the list (it clears the ticks): what the held one's repeats were kept from. (Backspace
        // does nothing on a list whose filter has no keyboard.)
        if back == Key::Escape {
            win.key(back, None);
            win.frame(Vec::new());
            assert!(win.repos().marked.is_empty(), "a fresh Esc on the list did nothing: the check above proves nothing");
        }
        win.size = crate::theme::WINDOW;
    }

    #[test]
    fn the_demo_has_the_drawings_pull_requests_and_nothing_to_wait_for() {
        let repos = repos();
        let by = |name: &str| repos.installed.iter().find(|r| r.repo == name).unwrap();
        assert_eq!(repos.pull_counts(by("api")), Some(PullCounts { open: 2, merged: 14, closed: 3 }));
        assert_eq!(repos.pending_pulls(by("api")), PendingPulls { new: 2, changed: 0 });
        assert_eq!(repos.pending_pulls(by("portal")), PendingPulls { new: 0, changed: 1 });
        // Zeros where the drawing says "None"; no counts only for the one GitHub does not know.
        assert_eq!(repos.pull_counts(by("notes")), Some(PullCounts::default()));
        assert_eq!(repos.pull_counts(by("homelab")), Some(PullCounts::default()));
        assert_eq!(repos.pull_counts(by("old-blog")), None);
        assert_eq!(repos.installed.iter().filter(|r| repos.pull_counts(r).is_none()).count(), 1);
        assert!(!repos.pending_pulls(by("web")).any());
        assert!(!repos.waiting());
        assert_eq!(repos.groups(), ["home", "Tools", "Work"]);
        assert_eq!(repos.installed.iter().filter(|r| r.group.is_empty()).count(), 3);
    }

    #[test]
    fn the_running_show_is_the_drawings_home() {
        use devassist_core::repos::state::{RunState, Running};
        let mut repos = repos();
        show(&mut repos, RUNNING).unwrap();
        assert_eq!(
            repos.running(),
            [
                Running {
                    title: "Updating customer-portal-i18n".to_owned(),
                    state: RunState::Now {
                        fraction: 0.5,
                        words: "Receiving objects, 50%".to_owned(),
                        count: "133 of 266".to_owned(),
                        cancelling: false
                    },
                },
                Running { title: "Update api".to_owned(), state: RunState::Waiting },
            ]
        );
        assert_eq!(crate::dialogs::which(&repos), None, "the run's dialog is not hidden");
        assert!(repos.job.as_ref().is_some_and(Job::running));
        // The drawing's welcome and the Repositories card's state.
        assert_eq!(repos.home_headline(), "2 of your 12 clones are behind");
        assert_eq!(repos.fetched_words(std::time::Instant::now()), "Fetched 2 minutes ago.");
        assert_eq!(repos.home_state(), ("12 clones, 2 behind".to_owned(), true));
        // The queue's badge counts the one waiting.
        assert_eq!(repos.waiting_count(), 1);
    }

    #[test]
    fn no_show_works_without_a_job() {
        // A held core fetches, pulls and deletes nothing: no show has a row of work without a job.
        use devassist_core::repos::state::RunState;
        let shows = std::iter::once(None).chain(SHOWS.iter().map(|(name, _)| Some(*name)));
        for name in shows {
            let mut repos = repos();
            if let Some(name) = name {
                show(&mut repos, name).unwrap();
            }
            assert!(!repos.busy && !repos.fetching, "{name:?}");
            assert!(!repos.running().iter().any(|row| row.state == RunState::Working), "{name:?}: {:?}", repos.running());
        }
    }
}
