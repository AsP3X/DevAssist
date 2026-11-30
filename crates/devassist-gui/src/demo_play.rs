//! The demo plays: a run the held demo is asked for (an update of repositories, a fetch or a clone of forks) is played
//! instead of refused, as a script of the core's own job messages on a clock the window passes in. Nothing runs: each
//! step is a message to the core's memory (`Repos::hold_job`, `Repos::hold_forks_job`, `Repos::held_job_event`,
//! `Repos::end_held_job`) or a change of the demo's made-up rows ([`demo::updated`], `Repos::hold_forks`). No git, no
//! network, no folder is reached, whatever is pressed and however long a run plays.
//!
//! The scripts are the data below, in one place: what git says for a repository of an update ([`FETCHED`],
//! [`BROUGHT`], the drawing's own lines for api), why one fails ([`LOCAL_CHANGES`]), and how a fetch of forks counts,
//! pauses and goes on. Each run is titled and ends with the core's own words for a live run of its kind
//! (`update_job`, `update_one_result`, `update_batch_result`, `forks_title`, `forks_result`).

use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use devassist_core::repos::forklines;
use devassist_core::repos::gitops::{ForkList, ForksSaved};
use devassist_core::repos::state::{self, CANCELLED, ForksTally, HeldWish, Repos};
use devassist_core::task::job::{Job, JobEvent};

use crate::demo;
use crate::theme::{PLAY_BURST, PLAY_BURST_FORKS, PLAY_SECOND, PLAY_STEP};

/// One step of a played run, in the order the core's worker would send it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    /// The run starts: an update of the rows `names` (by row name), `skipped` left out by an "Update all"
    /// (`state::update_job`).
    Update {
        /// The rows it updates, in their order.
        names: Vec<String>,
        /// How many rows an "Update all" left out as up to date; None for the chosen rows.
        skipped: Option<usize>,
    },
    /// The run starts: a fetch or a clone (`cloning`) of the forks of the rows `repos`, the first having said `lines`,
    /// each with whether it is a progress line (`Repos::hold_forks_job`).
    Forks {
        /// The rows whose forks are fetched, in their order.
        repos: Vec<String>,
        /// Whether the forks are cloned, not yet there.
        cloning: bool,
        /// What the first fetch said before it counts the forks.
        lines: Vec<(String, bool)>,
    },
    /// The repository at this place of the run starts.
    Start(usize),
    /// Of the running repository's branches with news, so many are done, of so many.
    Steps(u32, u32),
    /// A line of output; true for a progress line, which takes the place of the one before.
    Line(String, bool),
    /// The repository at this place is done, in these words.
    Done(usize, String),
    /// The repository at this place failed, for this reason (git's words).
    Failed(usize, String),
    /// This row was brought up to date ([`demo::updated`]), as its update is done.
    Updated(String),
    /// The forks of this row were fetched now ([`demo::played_forks`], fetched today), as its fetch is done.
    Fetched(String),
    /// The run ends with this result.
    End(Result<String, String>),
}

/// Why a played repository fails: git refusing to fast-forward a branch whose files have changes, which is the
/// checkout's own trouble, not the network's. The dialog shows its first line.
const LOCAL_CHANGES: &str = "error: Your local changes to the following files would be overwritten by merge:\n\tsrc/config.rs\nPlease commit your changes or stash them before you merge.\nAborting";

/// How many repositories a played update has before one of them fails: with fewer, none does.
const FAILS_FROM: usize = 3;

/// What git says as a played update fetches a repository other than api: `{owner}`, `{repo}` and `{branch}` are the
/// row's.
const FETCHED: [&str; 4] = [
    "From https://github.com/{owner}/{repo}",
    "   1f3a9c2..7be04d1  {branch} -> origin/{branch}",
    "   5c88e01..a93f6b7  dev -> origin/dev",
    " * [new branch]      docs/setup -> origin/docs/setup",
];

/// What the core's update says for the checked-out branch of a repository other than api when it was behind
/// (`gitops::update`'s words): `{branch}` is the row's, `{commits}` how far behind it was.
const BROUGHT_HEAD: &str = "{branch}: fast-forwarded {commits}";

/// What the core's update says for the other branches it brings into a repository other than api, each a step
/// (`gitops::update`'s words).
const BROUGHT: [&str; 2] = ["dev: fast-forwarded 3 commits", "docs/setup: new local branch that follows origin/docs/setup"];

/// The branch of api the drawing's update brings in last, after the lines it shows ([`demo::RUN_OUTPUT`]).
const API_NEW_BRANCH: &str = "hotfix/tls-renewal: new local branch that follows origin/hotfix/tls-renewal";

/// What the core's update says on a repository's line when it brought something, and when there was nothing new.
const UPDATED: &str = "updated";
/// See [`UPDATED`].
const UP_TO_DATE: &str = "up to date";

/// What the core's fetch of forks says of a repository that has none, on its line and in its output.
const NO_FORKS: &str = "no forks";
/// See [`NO_FORKS`].
const NO_FORKS_LINE: &str = "It has no forks.";

/// The script of the run `wish` asks for on the demo's `repos`: each step with when it is due, counted from the moment
/// the run is taken. Reads nothing but `repos`.
///
/// An update plays each repository in turn: its start, git's fetch, a step a branch, its end, about two seconds; of
/// three or more, one with news fails (the second that has news). A fetch of the forks of api plays the drawing's
/// fetch: its opening lines, the count to 38 in bursts, one pause of twelve seconds at 24, counted down each second,
/// then on to 38. A fetch or a clone of the forks of another row counts its six made-up forks without a pause. Each
/// row changes as its own part is done; the run ends as a live run of its kind ends.
#[must_use]
pub fn script(wish: &HeldWish, repos: &Repos) -> Vec<(Duration, Step)> {
    match wish {
        HeldWish::Update { names, skipped } => update(names, *skipped, repos),
        HeldWish::ForksOf(repo) => fetch(std::slice::from_ref(repo), false, repos),
        HeldWish::CloneForks(repo) => fetch(std::slice::from_ref(repo), true, repos),
        HeldWish::AllForks(names) => fetch(names, false, repos),
    }
}

/// A script as it is written: the steps so far, and the time the next one is due.
#[derive(Default)]
struct Script {
    at: Duration,
    steps: Vec<(Duration, Step)>,
}

impl Script {
    /// `step`, due when the step before it is.
    fn now(&mut self, step: Step) {
        self.steps.push((self.at, step));
    }

    /// `step`, due `wait` after the step before it.
    fn after(&mut self, wait: Duration, step: Step) {
        self.at += wait;
        self.now(step);
    }
}

/// What git says for the row `name` of `repos` in a played update: the fetch's lines, then a line a branch with news,
/// each with whether that branch was brought in (a step). For api the drawing's lines; for another row a template, the
/// line of its checked-out branch only when it was behind.
fn output(name: &str, repos: &Repos) -> (Vec<String>, Vec<(String, bool)>) {
    if name == demo::FORKS_OF {
        let (fetched, branches) = demo::RUN_OUTPUT.split_at(4);
        // Two branches fast-forwarded, one left alone, one new: three of four, as the drawing counts them.
        let mut lines: Vec<(String, bool)> = branches.iter().map(|line| ((*line).to_owned(), !line.contains("left alone"))).collect();
        lines.push((API_NEW_BRANCH.to_owned(), true));
        return (fetched.iter().map(|line| (*line).to_owned()).collect(), lines);
    }
    let row = repos.installed.iter().find(|row| row.folder == name);
    let (owner, repo, branch) = row.map_or(("acme", name, "main"), |row| (row.owner.as_str(), row.repo.as_str(), row.branch.as_str()));
    let behind = row.and_then(|row| row.behind).unwrap_or(0);
    let commits = if behind == 1 { "1 commit".to_owned() } else { format!("{behind} commits") };
    let fill = |line: &str| line.replace("{owner}", owner).replace("{repo}", repo).replace("{branch}", branch).replace("{commits}", &commits);
    let head = (behind > 0).then(|| (fill(BROUGHT_HEAD), true));
    (FETCHED.iter().map(|line| fill(line)).collect(), head.into_iter().chain(BROUGHT.iter().map(|line| (fill(line), true))).collect())
}

/// Whether the row `name` of `repos` has anything to bring in: behind on its branch, or new commits on another.
fn has_news(name: &str, repos: &Repos) -> bool {
    repos.installed.iter().any(|row| row.folder == name && (row.behind.unwrap_or(0) > 0 || row.remote_new > 0))
}

/// Which of `names` a played update fails: of three or more, the second that has news (one with nothing new has no
/// merge to refuse), else none.
fn failing(names: &[String], repos: &Repos) -> Option<usize> {
    if names.len() < FAILS_FROM {
        return None;
    }
    names.iter().enumerate().filter(|(_, name)| has_news(name, repos)).nth(1).map(|(index, _)| index)
}

/// The script of an update of the rows `names` of `repos`, `skipped` left out by an "Update all".
fn update(names: &[String], skipped: Option<usize>, repos: &Repos) -> Vec<(Duration, Step)> {
    let mut play = Script::default();
    play.now(Step::Update { names: names.to_vec(), skipped });
    let fails = failing(names, repos);
    let (mut updated, mut current, mut failed) = (0, 0, Vec::new());
    for (index, name) in names.iter().enumerate() {
        play.after(PLAY_STEP, Step::Start(index));
        if !has_news(name, repos) {
            // Nothing new: git's fetch says nothing, and there is no branch to bring in.
            play.after(PLAY_STEP, Step::Steps(0, 0));
            play.after(PLAY_STEP, Step::Done(index, UP_TO_DATE.to_owned()));
            current += 1;
            continue;
        }
        let (fetched, branches) = output(name, repos);
        let total = u32::try_from(branches.len()).unwrap_or(u32::MAX);
        play.at += PLAY_STEP;
        for line in fetched {
            play.now(Step::Line(line, false));
        }
        play.now(Step::Steps(0, total));
        if fails == Some(index) {
            // The checked-out branch is merged first: its refusal ends the repository, which stays as it was.
            play.after(PLAY_STEP, Step::Failed(index, LOCAL_CHANGES.to_owned()));
            failed.push(name.clone());
            continue;
        }
        let mut done = 0;
        for (line, step) in branches {
            play.after(PLAY_STEP, Step::Line(line, false));
            if step {
                done += 1;
                play.now(Step::Steps(done, total));
            }
        }
        play.after(PLAY_STEP, Step::Done(index, UPDATED.to_owned()));
        play.now(Step::Updated(name.clone()));
        updated += 1;
    }
    let result = if let ([only], None) = (names, skipped) {
        // One asked for itself never fails here (failures only from three on).
        Ok(state::update_one_result(only, updated == 0))
    } else {
        let skipped = skipped.unwrap_or(0);
        state::update_batch_result(updated, current + skipped, &failed, names.len() + skipped)
    };
    play.after(PLAY_STEP, Step::End(result));
    play.steps
}

/// What collecting the `total` forks of `list` did, as the core counts it: every fork but those gone from GitHub
/// fetched now.
fn saved(total: usize, list: &ForkList, cloning: bool) -> ForksSaved {
    let gone = list.forks.iter().filter(|fork| fork.gone).count();
    let count = |count: usize| u32::try_from(count).unwrap_or(u32::MAX);
    ForksSaved {
        created: cloning,
        fetched: count(total - gone),
        unchanged: 0,
        gone: count(gone),
        failed: Vec::new(),
        folders: count(list.forks.iter().filter(|fork| fork.folder).count()),
        branches: list.forks.iter().map(|fork| fork.branches).sum(),
        pulls: list.forks.iter().map(|fork| fork.pulls).sum(),
    }
}

/// The note on a repository's line when collecting its forks did `saved`, in the core's words (its fetch of forks).
fn saved_note(saved: &ForksSaved) -> String {
    let mut note = format!("{} forks, {} fetched, {} with a folder", saved.fetched + saved.unchanged + saved.gone, saved.fetched, saved.folders);
    if saved.gone > 0 {
        note = format!("{note}, {} gone from GitHub", saved.gone);
    }
    note
}

/// The script of a fetch, or a clone (`cloning`), of the forks of the rows `names` of `repos`, one after another:
/// api's as the drawing counts them, with its pause; another row's made-up six without one.
fn fetch(names: &[String], cloning: bool, repos: &Repos) -> Vec<(Duration, Step)> {
    let mut play = Script::default();
    let mut tally = ForksTally::default();
    let mut newest: Option<(PathBuf, ForksSaved)> = None;
    for (index, repo) in names.iter().enumerate() {
        let list = demo::played_forks(repo, repos);
        let story = repo == demo::FORKS_OF;
        let total = list.as_ref().map_or(0, |list| if story { demo::FETCH_TOTAL } else { list.forks.len() });
        let lines = list.as_ref().map_or_else(Vec::new, |list| demo::fetch_opening(repo, total, &list.dest));
        if index == 0 {
            play.now(Step::Forks { repos: names.to_vec(), cloning, lines });
        } else {
            play.after(PLAY_STEP, Step::Start(index));
            for (line, progress) in lines {
                play.now(Step::Line(line, progress));
            }
        }
        let Some(list) = list else {
            // A row that is gone has no forks to fetch.
            play.after(PLAY_STEP, Step::Line(NO_FORKS_LINE.to_owned(), false));
            play.after(PLAY_STEP, Step::Done(index, NO_FORKS.to_owned()));
            continue;
        };
        let pause = story.then_some(demo::FETCH_DONE);
        for done in 1..=total {
            if (done - 1) % PLAY_BURST_FORKS == 0 {
                play.at += PLAY_BURST;
            }
            play.now(Step::Line(forklines::fetching(done, total), true));
            if pause == Some(done) {
                play.now(Step::Line(forklines::paused(demo::FETCH_PAUSE_WHY, demo::FETCH_LEFT), false));
                play.now(Step::Line(forklines::countdown(demo::FETCH_LEFT), true));
                for left in (0..demo::FETCH_LEFT).rev() {
                    play.after(PLAY_SECOND, Step::Line(forklines::countdown(left), true));
                }
                play.after(PLAY_BURST, Step::Line(forklines::going_on(), false));
            }
        }
        let saved = saved(total, &list, cloning);
        tally.add(&saved);
        play.after(PLAY_STEP, Step::Done(index, saved_note(&saved)));
        play.now(Step::Fetched(repo.clone()));
        newest = Some((list.dest, saved));
    }
    let result = state::forks_result(names, tally, newest.as_ref().map(|(dest, saved)| (dest.as_path(), saved)));
    play.after(PLAY_STEP, Step::End(Ok(result)));
    play.steps
}

/// Now, in seconds since 1970: the day a played fetch of forks was fetched on.
fn today() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| i64::try_from(since.as_secs()).unwrap_or(i64::MAX))
}

/// Does `step` to the demo's `repos`, in memory only.
fn apply(step: &Step, repos: &mut Repos) {
    match step {
        Step::Update { names, skipped } => repos.hold_job(state::update_job(names.clone(), *skipped)),
        Step::Forks { repos: names, cloning, lines } => {
            let names: Vec<&str> = names.iter().map(String::as_str).collect();
            let said: Vec<(&str, bool)> = lines.iter().map(|(line, progress)| (line.as_str(), *progress)).collect();
            repos.hold_forks_job(&names, *cloning, &said);
        }
        Step::Start(index) => repos.held_job_event(JobEvent::Start(*index)),
        Step::Steps(done, total) => repos.held_job_event(JobEvent::Steps(*done, *total)),
        Step::Line(line, progress) => repos.held_job_event(JobEvent::Line(line.clone(), *progress)),
        Step::Done(index, note) => repos.held_job_event(JobEvent::Done(*index, note.clone())),
        Step::Failed(index, reason) => repos.held_job_event(JobEvent::Failed(*index, reason.clone())),
        Step::Updated(name) => demo::updated(repos, std::slice::from_ref(name)),
        Step::Fetched(repo) => {
            if let Some(list) = demo::played_forks(repo, repos) {
                repos.hold_forks(repo, ForkList { fetched: Some(today()), ..list });
            }
        }
        Step::End(result) => repos.end_held_job(result.clone()),
    }
}

/// Plays what the held demo is asked for, one run at a time, on the clock it is given: what the core hands over
/// (`Repos::take_held_wish`, once its session listens with `Repos::held_player`) is played as its [`script`], and a
/// Cancel of it (`Repos::take_held_cancel`) ends it at once. Made by the session of a demo started to be looked at.
#[derive(Debug, Default)]
pub struct Player {
    /// The run that plays.
    run: Option<Run>,
}

/// A run that plays: its script, how far it is, and when it was taken.
#[derive(Debug)]
struct Run {
    steps: Vec<(Duration, Step)>,
    /// The next step to play.
    next: usize,
    /// When the run was taken, on the player's clock.
    from: Duration,
    /// The core's stamp of the run once it started (`Repos::job_stamp`): a run the core no longer shows plays no more.
    stamp: Option<u64>,
}

impl Player {
    /// Plays what is due by `now` in the demo's `repos`: ends the held run as cancelled when Cancel was pressed, takes
    /// the next run asked for when none plays, and plays every step whose time has come. Returns the wait until the
    /// next step, or None when nothing plays.
    pub fn step(&mut self, repos: &mut Repos, now: Duration) -> Option<Duration> {
        if repos.take_held_cancel() {
            // Whoever's the run on screen is, the cancel ends it: never a "Cancelling…" that stays.
            self.run = None;
            repos.end_held_job(Err(CANCELLED.to_owned()));
        }
        loop {
            if self.run.is_none() {
                let wish = repos.take_held_wish()?;
                self.run = Some(Run { steps: script(&wish, repos), next: 0, from: now, stamp: None });
            }
            if let Some(wait) = self.run.as_mut().and_then(|run| run.play(repos, now)) {
                return Some(wait);
            }
            // Over: what was asked meanwhile may start now.
            self.run = None;
        }
    }

    /// Whether a run plays.
    #[must_use]
    pub fn playing(&self) -> bool {
        self.run.is_some()
    }
}

impl Run {
    /// Plays the steps due by `now` in `repos`: the wait until the next, or None once the run is over, or no longer the
    /// core's run.
    fn play(&mut self, repos: &mut Repos, now: Duration) -> Option<Duration> {
        while let Some((at, step)) = self.steps.get(self.next) {
            let due = self.from + *at;
            if due > now {
                return Some(due.saturating_sub(now));
            }
            if self.stamp.is_some_and(|stamp| stamp != repos.job_stamp() || !repos.job.as_ref().is_some_and(Job::running)) {
                return None;
            }
            apply(step, repos);
            self.stamp.get_or_insert(repos.job_stamp());
            self.next += 1;
        }
        None
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use devassist_core::repos::forks::{DayForm, day};
    use devassist_core::repos::state::{Mode, Queued, forks_title, queued_words, update_batch_result, update_job, update_one_result};
    use devassist_core::task::job::ItemState;

    use super::*;
    use crate::session::Session;
    use crate::theme::TICK_IDLE;

    /// A demo started to be looked at: it plays what it is asked.
    fn playing() -> Session {
        Session::playing_demo(demo::repos())
    }

    fn of(session: &Session) -> &Repos {
        session.repos().unwrap()
    }

    fn of_mut(session: &mut Session) -> &mut Repos {
        session.repos_mut().unwrap()
    }

    /// One tick at `now`, then the clock moved on to the next step: the wait the tick gave.
    fn tick(session: &mut Session, now: &mut Duration) -> Duration {
        let wait = session.tick_at(*now);
        *now += wait;
        wait
    }

    /// Ticks until nothing plays, calling `each` after every tick; the number of ticks.
    fn play_out(session: &mut Session, now: &mut Duration, mut each: impl FnMut(&Session)) -> usize {
        let mut ticks = 0;
        loop {
            tick(session, now);
            ticks += 1;
            each(session);
            if !session.playing() {
                return ticks;
            }
            assert!(ticks < 1000, "the run never ended");
        }
    }

    /// The rows of [`three`], in their order on the list.
    fn three_names() -> Vec<String> {
        ["api", "web", "DevAssist"].map(str::to_owned).to_vec()
    }

    /// The update of api, web and `DevAssist`, ticked: three.
    fn three(session: &mut Session) {
        let repos = of_mut(session);
        repos.marked = three_names();
        repos.update_chosen();
    }

    /// The title of a run as the status line says it while it plays.
    fn said_title(title: &str) -> String {
        format!("{title}…")
    }

    /// What the core counts for the drawing's fetch of the forks of api: 38, one gone, the demo's thirteen in its
    /// folder (6 with changes, 27 branches, 9 pull requests).
    fn api_saved() -> ForksSaved {
        ForksSaved { fetched: 37, gone: 1, folders: 6, branches: 27, pulls: 9, ..ForksSaved::default() }
    }

    /// The forks folder of api, as the demo's forks show it.
    fn api_forks_folder() -> PathBuf {
        devassist_core::repos::gitops::forks_folder(std::path::Path::new(r"D:\code\work\api")).unwrap()
    }

    /// The forks folder of homelab, beside its made-up checkout.
    fn homelab_forks_folder() -> PathBuf {
        devassist_core::repos::gitops::forks_folder(std::path::Path::new(r"D:\code\home\homelab")).unwrap()
    }

    /// What the core counts for a played fetch or clone of homelab's six made-up forks (6 with changes, 18 branches, 9
    /// pull requests).
    fn homelab_saved() -> ForksSaved {
        ForksSaved { created: true, fetched: 6, folders: 6, branches: 18, pulls: 9, ..ForksSaved::default() }
    }

    /// The core's end of a played fetch of the forks of api alone, with the drawing's numbers.
    pub(crate) fn api_forks_result() -> String {
        let mut tally = ForksTally::default();
        tally.add(&api_saved());
        state::forks_result(&[demo::FORKS_OF.to_owned()], tally, Some((&api_forks_folder(), &api_saved())))
    }

    /// The core's end of a played clone of the forks of homelab.
    pub(crate) fn homelab_forks_result() -> String {
        let mut tally = ForksTally::default();
        tally.add(&homelab_saved());
        state::forks_result(&["homelab".to_owned()], tally, Some((&homelab_forks_folder(), &homelab_saved())))
    }

    /// The fetch of the forks of api from its forks screen.
    fn forks_of_api(session: &mut Session) {
        let repos = of_mut(session);
        demo::show(repos, demo::FORKS_SCREEN).unwrap();
        repos.update_shown_forks();
    }

    fn row<'a>(repos: &'a Repos, name: &str) -> &'a devassist_core::repos::gitops::LocalRepo {
        repos.installed.iter().find(|row| row.folder == name).unwrap()
    }

    #[test]
    fn an_update_of_three_plays_each_with_one_failure_and_ends_with_the_result_line() {
        let mut session = playing();
        three(&mut session);
        let wish = HeldWish::Update { names: three_names(), skipped: None };
        let steps = script(&wish, of(&session));
        let starts: Vec<usize> = steps.iter().filter_map(|(_, step)| if let Step::Start(at) = step { Some(*at) } else { None }).collect();
        assert_eq!(starts, [0, 1, 2]);
        let failed: Vec<&Step> = steps.iter().map(|(_, step)| step).filter(|step| matches!(step, Step::Failed(..))).collect();
        assert_eq!(failed, [&Step::Failed(1, LOCAL_CHANGES.to_owned())], "exactly one, the second, fails");
        // About two seconds a repository, its steps a few hundred milliseconds apart.
        let end = steps.last().unwrap().0;
        assert!(end >= Duration::from_secs(4) && end <= Duration::from_secs(9), "{end:?}");
        assert!(steps.windows(2).all(|pair| pair[1].0 >= pair[0].0 && pair[1].0.saturating_sub(pair[0].0) <= Duration::from_millis(600)));

        let mut now = Duration::ZERO;
        let mut seen = Vec::new();
        play_out(&mut session, &mut now, |session| {
            let job = of(session).job.as_ref().unwrap();
            seen.push(job.items.iter().map(|item| item.state).collect::<Vec<_>>());
            assert!(!of(session).busy && !of(session).fetching && !of(session).waiting());
        });
        assert!(seen.contains(&vec![ItemState::Running, ItemState::Waiting, ItemState::Waiting]), "api never ran on its own");
        let repos = of(&session);
        let job = repos.job.as_ref().unwrap();
        assert_eq!(job.title, update_job(three_names(), None).title);
        assert_eq!(job.items.iter().map(|item| item.state).collect::<Vec<_>>(), [ItemState::Done, ItemState::Failed, ItemState::Done]);
        assert_eq!(job.items[1].note, "error: Your local changes to the following files would be overwritten by merge:");
        assert_eq!(job.items[0].steps, Some(demo::RUN_STEPS), "api ends as the drawing counts it");
        assert_eq!(job.items[2].steps, Some((3, 3)));
        assert!(job.items[0].output.iter().any(|line| line == demo::RUN_OUTPUT[0]) && job.items[2].output.len() >= 3);
        let failed = update_batch_result(2, 0, &["web".to_owned()], 3);
        assert_eq!(job.result, Some(failed.clone()));
        assert!(Err(repos.status.clone()) == failed && repos.status_error);
        // The two that succeeded are behind on nothing, their ahead as it was; the one that failed is as it was.
        assert_eq!(row(repos, "api").sync_counts(), (0, 0));
        assert_eq!((row(repos, "DevAssist").behind, row(repos, "DevAssist").ahead), (Some(0), Some(1)));
        assert_eq!(row(repos, "web").remote_new, 3);
        assert!(repos.mode == Mode::Progress && repos.work_held());
    }

    #[test]
    fn an_update_of_one_does_not_fail() {
        let mut session = playing();
        let repos = of_mut(&mut session);
        repos.clear_marks();
        repos.pick("api");
        repos.update_chosen();
        let wish = HeldWish::Update { names: vec!["api".to_owned()], skipped: None };
        assert!(!script(&wish, repos).iter().any(|(_, step)| matches!(step, Step::Failed(..))));
        let mut now = Duration::ZERO;
        play_out(&mut session, &mut now, |_| {});
        let repos = of(&session);
        assert_eq!(repos.job.as_ref().unwrap().title, update_job(vec!["api".to_owned()], None).title);
        assert_eq!(repos.job.as_ref().unwrap().result, Some(Ok(update_one_result("api", false))));
        assert!(repos.status == update_one_result("api", false) && !repos.status_error);
        assert_eq!(row(repos, "api").behind, Some(0));
        // Two do not fail either; one with nothing new is up to date.
        let mut session = playing();
        let repos = of_mut(&mut session);
        repos.clear_marks();
        repos.marked.extend(["homelab".to_owned(), "api".to_owned()]);
        repos.update_chosen();
        play_out(&mut session, &mut now, |_| {});
        let job = of(&session).job.as_ref().unwrap();
        assert_eq!(
            job.items.iter().map(|item| (item.state, item.note.as_str())).collect::<Vec<_>>(),
            [(ItemState::Done, "up to date"), (ItemState::Done, "updated")]
        );
        assert_eq!(job.result, Some(update_batch_result(1, 1, &[], 2)));
    }

    /// The pause a fetch of forks shows with `left` seconds to go.
    fn paused(left: u64) -> String {
        format!("{}. Paused, going on in 0:{left:02}.", demo::FETCH_PAUSE_WHY)
    }

    #[test]
    fn a_fetch_of_forks_counts_pauses_once_and_ends_fetched_today() {
        let mut session = playing();
        forks_of_api(&mut session);
        let mut now = Duration::ZERO;
        let (mut counts, mut pauses, mut waits) = (Vec::new(), Vec::new(), Vec::new());
        loop {
            let wait = tick(&mut session, &mut now);
            let repos = of(&session);
            if let Some(progress) = repos.fork_progress() {
                counts.push(progress.done);
                if let Some(pause) = progress.pause {
                    assert_eq!(progress.done, 24, "a pause at another count");
                    pauses.push(pause);
                    waits.push(wait);
                }
            }
            if !session.playing() {
                break;
            }
        }
        // Counted 1 to 38 in bursts, never back.
        assert!(counts.windows(2).all(|pair| pair[0] <= pair[1]), "{counts:?}");
        assert_eq!((counts.first(), counts.last()), (Some(&0), Some(&38)));
        assert!(counts.contains(&4) && counts.contains(&24));
        let script = script(&HeldWish::ForksOf("api".to_owned()), of(&session));
        let said: Vec<String> = (1..=38).map(|done| forklines::fetching(done, 38)).collect();
        let lines: Vec<String> =
            script.iter().filter_map(|(_, step)| if let Step::Line(line, true) = step { Some(line.clone()) } else { None }).collect();
        assert_eq!(lines.iter().filter(|line| said.contains(line)).cloned().collect::<Vec<_>>(), said, "every count, in order");
        // One pause, twelve seconds, its countdown once a second.
        let expected: Vec<String> = (0..=12).rev().map(paused).collect();
        assert_eq!(pauses, expected);
        assert!(waits[..12].iter().all(|wait| *wait == PLAY_SECOND), "{waits:?}");
        let repos = of(&session);
        let job = repos.job.as_ref().unwrap();
        let api = [demo::FORKS_OF.to_owned()];
        assert_eq!(job.title, forks_title(&api, false));
        let into = repos.forks.as_ref().unwrap().dest.clone();
        assert_eq!(into, api_forks_folder());
        let sentence = api_forks_result();
        assert_eq!(job.result, Some(Ok(sentence.clone())));
        assert_eq!(job.items[0].note, "38 forks, 37 fetched, 6 with a folder, 1 gone from GitHub");
        assert!(repos.status == sentence && !repos.status_error);
        // The forks screen under it was fetched today.
        let fetched = repos.forks.as_ref().unwrap().fetched().map(|at| day(at, DayForm::Words));
        assert_eq!(fetched, Some(day(today(), DayForm::Words)));
        assert_eq!(repos.fork_progress().map(|progress| (progress.done, progress.total)), Some((38, 38)));
    }

    #[test]
    fn a_clone_of_forks_counts_six_without_a_pause_and_leaves_the_row_with_forks() {
        let mut session = playing();
        let repos = of_mut(&mut session);
        repos.clear_marks();
        repos.pick("homelab");
        repos.enter_row();
        repos.run_menu(devassist_core::repos::state::MenuItem::Forks);
        let mut now = Duration::ZERO;
        play_out(&mut session, &mut now, |session| assert!(of(session).fork_progress().is_none_or(|progress| progress.pause.is_none())));
        let repos = of_mut(&mut session);
        assert_eq!(repos.fork_progress().map(|progress| (progress.done, progress.total)), Some((6, 6)));
        let homelab = ["homelab".to_owned()];
        let job = repos.job.as_ref().unwrap();
        assert_eq!(job.title, forks_title(&homelab, true), "titled as the live clone");
        assert_eq!(job.result, Some(Ok(homelab_forks_result())));
        // homelab has forks now: they show, fetched today.
        repos.hide_job();
        repos.pick("homelab");
        repos.open_forks_plain();
        let view = repos.forks.as_ref().expect("homelab's forks do not open");
        assert_eq!((view.repo.as_str(), view.forks.len()), ("homelab", demo::CLONED_FORKS));
        assert_eq!(view.fetched().map(|at| day(at, DayForm::Words)), Some(day(today(), DayForm::Words)));
    }

    /// The number of ticks a run that `ask` asks for plays, to its end.
    fn ticks_of(ask: fn(&mut Session)) -> usize {
        let mut session = playing();
        ask(&mut session);
        play_out(&mut session, &mut Duration::default(), |_| {})
    }

    #[test]
    fn a_cancel_at_any_step_ends_the_run_cancelled_within_one_step_and_plays_nothing_after() {
        for ask in [three as fn(&mut Session), forks_of_api] {
            let ticks = ticks_of(ask);
            for at in 1..ticks {
                let mut session = playing();
                ask(&mut session);
                let mut now = Duration::ZERO;
                for _ in 0..at {
                    tick(&mut session, &mut now);
                }
                assert!(session.playing());
                of_mut(&mut session).cancel_work();
                assert!(of(&session).job.as_ref().unwrap().cancelling);
                // What was said and what the rows were before the cancel's tick: that tick plays nothing more.
                let said: Vec<_> = of(&session).job.as_ref().unwrap().items.iter().map(|item| item.output.clone()).collect();
                let rows: Vec<Option<u32>> = of(&session).installed.iter().map(|row| row.behind).collect();
                tick(&mut session, &mut now);
                let repos = of(&session);
                let job = repos.job.as_ref().unwrap();
                assert!(!job.running() && job.cancelled, "step {at}: not cancelled");
                assert!(repos.status == CANCELLED && !repos.status_error, "step {at}: {}", repos.status);
                assert_eq!(job.items.iter().map(|item| item.output.clone()).collect::<Vec<_>>(), said, "step {at}: the cancel's tick played on");
                assert_eq!(repos.installed.iter().map(|row| row.behind).collect::<Vec<_>>(), rows, "step {at}: the cancel's tick changed rows");
                assert!(!session.playing());
                let was =
                    (format!("{:?}", job.items.iter().map(|item| (&item.output, item.state, &item.note)).collect::<Vec<_>>()), repos.fork_progress());
                let behind: Vec<Option<u32>> = repos.installed.iter().map(|row| row.behind).collect();
                for _ in 0..5 {
                    assert_eq!(tick(&mut session, &mut now), TICK_IDLE, "step {at}: the window does not sleep");
                }
                let repos = session.repos().unwrap();
                let job = repos.job.as_ref().unwrap();
                assert_eq!(
                    (format!("{:?}", job.items.iter().map(|item| (&item.output, item.state, &item.note)).collect::<Vec<_>>()), repos.fork_progress()),
                    was,
                    "step {at}: it played on"
                );
                assert_eq!(repos.installed.iter().map(|row| row.behind).collect::<Vec<_>>(), behind, "step {at}: the rows changed");
            }
        }
    }

    #[test]
    fn a_playing_demo_ticks_to_its_next_step_and_idles_after() {
        let mut session = playing();
        assert_eq!(session.tick_at(Duration::ZERO), TICK_IDLE, "nothing plays");
        three(&mut session);
        assert_eq!(session.tick_at(Duration::from_secs(10)), PLAY_STEP, "the run started: its first step is due a step later");
        assert_eq!(session.tick_at(Duration::from_millis(10_200)), PLAY_STEP.saturating_sub(Duration::from_millis(200)));
        let repos = of(&session);
        assert!(repos.mode == Mode::Progress && repos.status == said_title(&update_job(three_names(), None).title) && !repos.waiting());
        let mut now = Duration::from_millis(10_200);
        play_out(&mut session, &mut now, |session| assert!(!of(session).waiting()));
        assert_eq!(session.tick_at(now), TICK_IDLE, "the window sleeps again");
        assert_eq!(session.tick_at(now + Duration::from_secs(60)), TICK_IDLE);
    }

    #[test]
    fn hidden_a_run_plays_on_and_shows_where_it_is_or_its_last_count() {
        let mut session = playing();
        forks_of_api(&mut session);
        let mut now = Duration::ZERO;
        for _ in 0..4 {
            tick(&mut session, &mut now);
        }
        let hidden_at = of(&session).fork_progress().unwrap().done;
        let stamp = of(&session).job_stamp();
        of_mut(&mut session).hide_job();
        for _ in 0..3 {
            tick(&mut session, &mut now);
        }
        assert!(of(&session).mode == Mode::List);
        // `l` shows the run where it is now.
        of_mut(&mut session).show_job();
        let repos_now = of(&session);
        assert!(repos_now.mode == Mode::Progress && repos_now.job_stamp() == stamp);
        assert!(repos_now.fork_progress().unwrap().done > hidden_at, "the hidden run stood still");
        // Hidden to its end, it keeps its last count.
        of_mut(&mut session).hide_job();
        play_out(&mut session, &mut now, |_| {});
        let repos = of(&session);
        assert!(repos.mode == Mode::List && !repos.job.as_ref().unwrap().running());
        assert_eq!(repos.fork_progress().map(|progress| progress.done), Some(38));
    }

    #[test]
    fn a_run_asked_while_one_plays_is_queued_and_plays_after_it_and_after_its_failure_is_closed() {
        let mut session = playing();
        // api and web: two, no failure; the forks of every repository asked while it plays.
        of_mut(&mut session).update_chosen();
        let mut now = Duration::ZERO;
        tick(&mut session, &mut now);
        let first = of(&session).job_stamp();
        of_mut(&mut session).hide_job();
        of_mut(&mut session).update_all_forks();
        let forks = Queued::Forks(vec![demo::FORKS_OF.to_owned()]).label();
        assert_eq!(of(&session).status, queued_words(&forks, 1));
        // Played out, the first ends and the queued one plays after it.
        let mut stamps = Vec::new();
        play_out(&mut session, &mut now, |session| stamps.push(of(session).job_stamp()));
        assert!(stamps.contains(&first) && stamps.last() == Some(&(first + 1)), "{stamps:?}");
        assert_eq!(of(&session).job.as_ref().unwrap().result, Some(Ok(of(&session).status.clone())));
        // A run of three fails (on a fresh demo: here api and web were updated already, so none would); one asked
        // while it plays waits while the failure is on screen, and plays once its dialog is closed.
        let mut session = playing();
        let base = of(&session).job_stamp();
        three(&mut session);
        tick(&mut session, &mut now);
        assert_eq!(of(&session).job_stamp(), base + 1);
        of_mut(&mut session).hide_job();
        of_mut(&mut session).update_all();
        assert_eq!(of(&session).status, queued_words(&Queued::UpdateAll.label(), 1));
        // `l`: the run on screen again, as it fails.
        of_mut(&mut session).show_job();
        while of(&session).job.as_ref().is_some_and(Job::running) {
            tick(&mut session, &mut now);
        }
        assert!(of(&session).job.as_ref().unwrap().result.as_ref().is_some_and(Result::is_err));
        for _ in 0..5 {
            assert_eq!(tick(&mut session, &mut now), TICK_IDLE);
            assert!(!session.playing() && of(&session).job_stamp() == base + 1, "it started over the failure");
        }
        of_mut(&mut session).hide_job();
        tick(&mut session, &mut now);
        assert!(session.playing() && of(&session).job_stamp() == base + 2);
        assert!(of(&session).job.as_ref().unwrap().title.starts_with("Updating "));
    }

    #[test]
    fn a_run_plays_on_through_the_forks_and_back_and_a_dropped_session_ends_it() {
        let _live = crate::session::tests::live_git();
        let before = devassist_core::sys::disk_reads_here();
        let reached = crate::demo::tests::reached_now();
        let mut session = playing();
        three(&mut session);
        let mut now = Duration::ZERO;
        for _ in 0..3 {
            tick(&mut session, &mut now);
        }
        let repos_now = of_mut(&mut session);
        repos_now.hide_job();
        repos_now.clear_marks();
        repos_now.pick("api");
        repos_now.open_forks_plain();
        assert!(repos_now.forks.is_some());
        tick(&mut session, &mut now);
        of_mut(&mut session).close_forks();
        play_out(&mut session, &mut now, |_| {});
        assert_eq!(of(&session).job.as_ref().unwrap().result, Some(update_batch_result(2, 0, &["web".to_owned()], 3)));
        // Mid-run from the forks screen: back to the table, and it ends there.
        let mut session = playing();
        forks_of_api(&mut session);
        tick(&mut session, &mut now);
        of_mut(&mut session).hide_job();
        of_mut(&mut session).close_forks();
        play_out(&mut session, &mut now, |_| {});
        assert!(of(&session).job.as_ref().unwrap().result.as_ref().is_some_and(Result::is_ok));
        // Dropped mid-run: nothing is left running, nothing was read or written.
        let mut session = playing();
        three(&mut session);
        tick(&mut session, &mut Duration::default());
        let path = of(&session).config_path.clone();
        session.close();
        drop(session);
        assert!(!path.exists());
        assert_eq!(devassist_core::sys::disk_reads_here(), before, "the demo read the disk");
        assert_eq!(crate::demo::tests::reached_now(), reached, "the demo reached a program, the clipboard, the network or the disk");
    }

    #[test]
    fn each_row_of_an_update_changes_as_it_is_done_and_a_cancel_leaves_the_rest() {
        let behind = |session: &Session| ["api", "web", "DevAssist"].map(|name| row(of(session), name).behind);
        let mut session = playing();
        let was = behind(&session);
        assert_eq!(was, [Some(4), Some(0), Some(2)]);
        let web_news = row(of(&session), "web").remote_new;
        three(&mut session);
        let mut now = Duration::ZERO;
        // Up to api's end: api is behind on nothing as soon as it is done, the others not yet.
        while of(&session).job.as_ref().is_none_or(|job| job.items[0].state != ItemState::Done) {
            tick(&mut session, &mut now);
            if of(&session).job.as_ref().is_some_and(|job| job.items[0].state == ItemState::Running) {
                assert_eq!(behind(&session), was, "a row changed before its update was done");
            }
        }
        assert_eq!(behind(&session), [Some(0), Some(0), Some(2)]);
        // Cancelled while web plays: api stays updated, web and DevAssist as they were.
        // Until web runs; the run ending first, or never getting there, is a failure here, not later.
        for ticks in 0.. {
            let job = of(&session).job.as_ref().expect("the run went before web ran");
            if job.items[1].state == ItemState::Running {
                break;
            }
            assert!(job.running(), "the run ended before web ran: {:?}", job.items.iter().map(|item| item.state).collect::<Vec<_>>());
            assert!(ticks < 10_000, "web never ran in {ticks} ticks");
            tick(&mut session, &mut now);
        }
        of_mut(&mut session).cancel_work();
        tick(&mut session, &mut now);
        assert!(of(&session).job.as_ref().unwrap().cancelled);
        assert_eq!(behind(&session), [Some(0), Some(0), Some(2)]);
        assert_eq!(row(of(&session), "web").remote_new, web_news, "the row not done changed");
        // Played to its end, the failed row never changes.
        let mut session = playing();
        three(&mut session);
        play_out(&mut session, &mut now, |session| assert_eq!(row(of(session), "web").remote_new, web_news, "the failed row changed"));
        assert_eq!(behind(&session), [Some(0), Some(0), Some(0)]);
    }

    #[test]
    fn a_cancel_with_no_run_of_the_players_ends_the_run_on_screen() {
        // A run the player did not start (a story's, which no demo with a player has) is cancelled: the player ends it
        // as cancelled, never leaving "Cancelling…" standing.
        let mut repos = demo::repos();
        demo::show(&mut repos, "progress").unwrap();
        repos.held_player(true);
        repos.cancel_work();
        assert!(repos.job.as_ref().unwrap().cancelling);
        let mut player = Player::default();
        assert_eq!(player.step(&mut repos, Duration::ZERO), None);
        let job = repos.job.as_ref().unwrap();
        assert!(!job.running() && job.cancelled && repos.status == CANCELLED && !player.playing());
    }

    #[test]
    fn the_forks_of_every_row_play_one_after_another_after_a_clone_gave_another_row_forks() {
        let mut session = playing();
        let repos = of_mut(&mut session);
        repos.clear_marks();
        repos.pick("homelab");
        repos.enter_row();
        repos.run_menu(devassist_core::repos::state::MenuItem::Forks);
        let mut now = Duration::ZERO;
        play_out(&mut session, &mut now, |_| {});
        of_mut(&mut session).hide_job();
        of_mut(&mut session).update_all_forks();
        let mut started = Vec::new();
        play_out(&mut session, &mut now, |session| {
            let job = of(session).job.as_ref().unwrap();
            started.push(job.items.iter().map(|item| item.state).collect::<Vec<_>>());
        });
        // In their order on the list: homelab, then api.
        let names = ["homelab".to_owned(), demo::FORKS_OF.to_owned()];
        let job = of(&session).job.as_ref().unwrap();
        assert_eq!(job.title, forks_title(&names, false));
        assert!(started.contains(&vec![ItemState::Done, ItemState::Running]), "api never ran after homelab");
        let mut tally = ForksTally::default();
        tally.add(&api_saved());
        tally.add(&homelab_saved());
        assert_eq!(job.result, Some(Ok(state::forks_result(&names, tally, Some((&api_forks_folder(), &api_saved()))))));
        // The last count is api's, the last to play.
        assert_eq!(of(&session).fork_progress().map(|progress| (progress.done, progress.total)), Some((38, 38)));
    }
}
