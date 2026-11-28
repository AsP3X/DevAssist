//! The demo plays: a run the held demo is asked for (an update of repositories, a fetch or a clone of forks) is played
//! instead of refused, as a script of the core's own job messages on a clock the window passes in. Nothing runs: each
//! step is a message to the core's memory (`Repos::hold_job`, `Repos::hold_fork_job`, `Repos::on_msg`,
//! `Repos::end_held_job`) or a change of the demo's made-up rows ([`demo::updated`], `Repos::hold_forks`). No git, no
//! network, no folder is reached, whatever is pressed and however long a run plays.
//!
//! The scripts are the data below, in one place: what git says for a repository of an update ([`FETCHED`],
//! [`BROUGHT`], the drawing's own lines for api), why one fails ([`LOCAL_CHANGES`]), and how a fetch of forks counts,
//! pauses and goes on. Each run ends with the sentence a live run of its kind ends with, in the core's words.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use devassist_core::repos::forklines;
use devassist_core::repos::gitops::ForkList;
use devassist_core::repos::gitprogress;
use devassist_core::repos::state::{HeldWish, Msg, Repos};
use devassist_core::task::job::{Job, JobEvent};

use crate::demo;
use crate::theme::{PLAY_BURST, PLAY_BURST_FORKS, PLAY_SECOND, PLAY_STEP};

/// One step of a played run, in the order the core's worker would send it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    /// The run starts: an update of the rows `names` (by row name) under `title`, as a live update is named.
    Update {
        /// The run's title.
        title: String,
        /// The rows it updates, in their order.
        names: Vec<String>,
    },
    /// The run starts: a fetch of the forks of the row `repo`, having said `lines`, each with whether it is a progress
    /// line.
    Forks {
        /// The row whose forks are fetched.
        repo: String,
        /// What the fetch said before it counts the forks.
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
    /// These rows were brought up to date ([`demo::updated`]).
    Updated(Vec<String>),
    /// The forks of this row were fetched now ([`demo::played_forks`], fetched today).
    Fetched(String),
    /// The run ends with this result.
    End(Result<String, String>),
}

/// The core's word for a run that was cancelled, as its workers end one: `Repos::end_held_job` ends the run as
/// cancelled with it and says "Cancelled.".
const CANCELLED: &str = "cancelled";

/// Why a played repository fails: git refusing to fast-forward a branch whose files have changes, which is the
/// checkout's own trouble, not the network's. The dialog shows its first line.
const LOCAL_CHANGES: &str = "error: Your local changes to the following files would be overwritten by merge:\n\tsrc/config.rs\nPlease commit your changes or stash them before you merge.\nAborting";

/// The place, in a played update of at least [`FAILS_FROM`] repositories, of the one that fails: the second.
const FAILING: usize = 1;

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

/// What the core says for each branch a played update brings into a repository other than api, each a step, in the
/// core's words (`gitops::update`): `{branch}` is the row's, `{commits}` how far behind it was.
const BROUGHT: [&str; 3] =
    ["{branch}: fast-forwarded {commits}", "dev: fast-forwarded 3 commits", "docs/setup: new local branch that follows origin/docs/setup"];

/// The branch of api the drawing's update brings in last, after the lines it shows ([`demo::RUN_OUTPUT`]).
const API_NEW_BRANCH: &str = "hotfix/tls-renewal: new local branch that follows origin/hotfix/tls-renewal";

/// The script of the run `wish` asks for on the demo's `repos`: each step with when it is due, counted from the moment
/// the run is taken. Reads nothing but `repos`.
///
/// An update plays each repository in turn: its start, git's fetch, a step a branch, its end, about two seconds; of
/// three or more, the second fails. A fetch of the forks of api plays the drawing's fetch: its opening lines, the count
/// to 38 in bursts, one pause of twelve seconds at 24, counted down each second, then on to 38. A fetch or a clone of
/// the forks of another row counts its six made-up forks without a pause. Each ends as a live run of its kind ends,
/// the made-up rows changed first. `AllForks` plays the forks of api: in the demo only api has forks cloned.
#[must_use]
pub fn script(wish: &HeldWish, repos: &Repos) -> Vec<(Duration, Step)> {
    match wish {
        HeldWish::Update(names) => update(names, repos),
        HeldWish::ForksOf(repo) | HeldWish::CloneForks(repo) => fetch(repo, repos),
        HeldWish::AllForks => fetch(demo::FORKS_OF, repos),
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

/// `count` repositories, as the core names them in a run's title.
fn repositories(count: usize) -> String {
    if count == 1 { "1 repository".to_owned() } else { format!("{count} repositories") }
}

/// What git says for the row `name` of `repos` in a played update: the fetch's lines, then a line a branch with news,
/// each with whether that branch was brought in (a step). For api the drawing's lines; for a row that is not there
/// (forgotten meanwhile), the lines of one with the demo's name.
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
    let behind = row.and_then(|row| row.behind).unwrap_or(0).max(1);
    let commits = if behind == 1 { "1 commit".to_owned() } else { format!("{behind} commits") };
    let fill = |line: &str| line.replace("{owner}", owner).replace("{repo}", repo).replace("{branch}", branch).replace("{commits}", &commits);
    (FETCHED.iter().map(|line| fill(line)).collect(), BROUGHT.iter().map(|line| (fill(line), true)).collect())
}

/// Whether the row `name` of `repos` has anything to bring in: behind on its branch, or new commits on another.
fn has_news(name: &str, repos: &Repos) -> bool {
    repos.installed.iter().any(|row| row.folder == name && (row.behind.unwrap_or(0) > 0 || row.remote_new > 0))
}

/// The script of an update of the rows `names` of `repos`.
fn update(names: &[String], repos: &Repos) -> Vec<(Duration, Step)> {
    let title = match names {
        [only] => format!("Updating {only}"),
        many => format!("Updating {}", repositories(many.len())),
    };
    let mut play = Script::default();
    play.now(Step::Update { title, names: names.to_vec() });
    let (mut updated, mut current, mut failed) = (Vec::new(), 0, Vec::new());
    for (index, name) in names.iter().enumerate() {
        play.after(PLAY_STEP, Step::Start(index));
        let fails = index == FAILING && names.len() >= FAILS_FROM;
        if !fails && !has_news(name, repos) {
            // Nothing new: git's fetch says nothing, and there is no branch to bring in.
            play.after(PLAY_STEP, Step::Steps(0, 0));
            play.after(PLAY_STEP, Step::Done(index, "up to date".to_owned()));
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
        if fails {
            // The checked-out branch is merged first: its refusal ends the repository.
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
        play.after(PLAY_STEP, Step::Done(index, "updated".to_owned()));
        updated.push(name.clone());
    }
    let result = update_result(names, updated.len(), current, &failed);
    play.after(PLAY_STEP, Step::Updated(updated));
    play.now(Step::End(result));
    play.steps
}

/// What a live update of `names` ends with when `updated` of them were updated, `current` were up to date already and
/// `failed` failed: the core's sentences (`Repos::update_chosen`'s runs), one repository named, several counted.
fn update_result(names: &[String], updated: usize, current: usize, failed: &[String]) -> Result<String, String> {
    if let [only] = names
        && failed.is_empty()
    {
        return Ok(if updated == 0 { format!("{only} is already up to date.") } else { format!("Updated {only}.") });
    }
    if !failed.is_empty() {
        return Err(format!("Updated {updated}, {} failed: {}", failed.len(), failed.join(", ")));
    }
    Ok(if updated == 0 {
        format!("All {} repositories are up to date.", names.len())
    } else if current == 0 {
        format!("Updated {updated}.")
    } else {
        format!("Updated {updated}. {current} already up to date.")
    })
}

/// The script of a fetch of the forks of the row `repo` of `repos`: api's as the drawing counts them, with its pause;
/// another row's made-up six without one.
fn fetch(repo: &str, repos: &Repos) -> Vec<(Duration, Step)> {
    let mut play = Script::default();
    let Some(list) = demo::played_forks(repo, repos) else {
        // A row that is gone has no forks to fetch: the core's words for that.
        play.now(Step::Forks { repo: repo.to_owned(), lines: Vec::new() });
        play.after(PLAY_STEP, Step::Line("It has no forks.".to_owned(), false));
        play.after(PLAY_STEP, Step::Done(0, "no forks".to_owned()));
        play.now(Step::End(Ok(format!("{repo} has no forks."))));
        return play.steps;
    };
    let story = repo == demo::FORKS_OF;
    let total = if story { demo::FETCH_TOTAL } else { list.forks.len() };
    let pause = story.then_some(demo::FETCH_DONE);
    play.now(Step::Forks { repo: repo.to_owned(), lines: demo::fetch_opening(repo, total, &list.dest) });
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
    let (note, sentence) = fetched_words(repo, total, &list);
    play.after(PLAY_STEP, Step::Done(0, note));
    play.now(Step::Fetched(repo.to_owned()));
    play.now(Step::End(Ok(sentence)));
    play.steps
}

/// What a live fetch of the `total` forks of the row `repo` into the collection `list` says as it ends: the note on its
/// line in the dialog and the run's sentence, in the core's words (its fetch of forks). Every fork but those gone from
/// GitHub was fetched now.
fn fetched_words(repo: &str, total: usize, list: &ForkList) -> (String, String) {
    let gone = list.forks.iter().filter(|fork| fork.gone).count();
    let folders = list.forks.iter().filter(|fork| fork.folder).count();
    let branches: u32 = list.forks.iter().map(|fork| fork.branches).sum();
    let pulls: u32 = list.forks.iter().map(|fork| fork.pulls).sum();
    let fetched = total - gone;
    let (gone_note, missed) = if gone > 0 {
        (format!(", {gone} gone from GitHub"), format!(" {gone} are no longer on GitHub and were left as they are."))
    } else {
        (String::new(), String::new())
    };
    let note = format!("{total} forks, {fetched} fetched, {folders} with a folder{gone_note}");
    let sentence = format!(
        "Forks of {repo}: {total} in {}, {fetched} fetched now, {folders} with changes and a folder. {branches} branches, {pulls} pull requests.{missed}",
        list.dest.display()
    );
    (note, sentence)
}

/// Now, in seconds since 1970: the day a played fetch of forks was fetched on.
fn today() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| i64::try_from(since.as_secs()).unwrap_or(i64::MAX))
}

/// Does `step` to the demo's `repos`, in memory only.
fn apply(step: &Step, repos: &mut Repos) {
    let job = |event| Msg::Job(event);
    match step {
        Step::Update { title, names } => repos.hold_job(gitprogress::job(title.clone(), names.clone(), 0)),
        Step::Forks { repo, lines } => {
            let said: Vec<(&str, bool)> = lines.iter().map(|(line, progress)| (line.as_str(), *progress)).collect();
            repos.hold_fork_job(repo, &said);
        }
        Step::Start(index) => repos.on_msg(job(JobEvent::Start(*index))),
        Step::Steps(done, total) => repos.on_msg(job(JobEvent::Steps(*done, *total))),
        Step::Line(line, progress) => repos.on_msg(job(JobEvent::Line(line.clone(), *progress))),
        Step::Done(index, note) => repos.on_msg(job(JobEvent::Done(*index, note.clone()))),
        Step::Failed(index, reason) => repos.on_msg(job(JobEvent::Failed(*index, reason.clone()))),
        Step::Updated(names) => demo::updated(repos, names),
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
    /// Plays what is due by `now` in the demo's `repos`: ends the run that plays as cancelled when Cancel was pressed,
    /// takes the next run asked for when none plays, and plays every step whose time has come. Returns the wait until
    /// the next step, or None when nothing plays.
    pub fn step(&mut self, repos: &mut Repos, now: Duration) -> Option<Duration> {
        if repos.take_held_cancel() && self.run.take().is_some() {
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
mod tests {
    use devassist_core::repos::forks::{DayForm, day};
    use devassist_core::repos::state::{Mode, Queued};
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

    /// The update of the ticked api and web, with `DevAssist` ticked too: three, in their order on the list.
    fn three(session: &mut Session) {
        let repos = of_mut(session);
        repos.marked.push("DevAssist".to_owned());
        repos.update_chosen();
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
        let wish = HeldWish::Update(vec!["api".to_owned(), "web".to_owned(), "DevAssist".to_owned()]);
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
        assert_eq!(job.title, "Updating 3 repositories");
        assert_eq!(job.items.iter().map(|item| item.state).collect::<Vec<_>>(), [ItemState::Done, ItemState::Failed, ItemState::Done]);
        assert_eq!(job.items[1].note, "error: Your local changes to the following files would be overwritten by merge:");
        assert_eq!(job.items[0].steps, Some(demo::RUN_STEPS), "api ends as the drawing counts it");
        assert_eq!(job.items[2].steps, Some((3, 3)));
        assert!(job.items[0].output.iter().any(|line| line == demo::RUN_OUTPUT[0]) && job.items[2].output.len() >= 3);
        assert_eq!(job.result, Some(Err("Updated 2, 1 failed: web".to_owned())));
        assert!(repos.status == "Updated 2, 1 failed: web" && repos.status_error);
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
        assert!(!script(&HeldWish::Update(vec!["api".to_owned()]), repos).iter().any(|(_, step)| matches!(step, Step::Failed(..))));
        let mut now = Duration::ZERO;
        play_out(&mut session, &mut now, |_| {});
        let repos = of(&session);
        assert_eq!(repos.job.as_ref().unwrap().title, "Updating api");
        assert_eq!(repos.job.as_ref().unwrap().result, Some(Ok("Updated api.".to_owned())));
        assert!(repos.status == "Updated api." && !repos.status_error);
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
        assert_eq!(job.result, Some(Ok("Updated 1. 1 already up to date.".to_owned())));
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
        assert_eq!(job.title, "Updating the forks of api");
        let into = repos.forks.as_ref().unwrap().dest.clone();
        let sentence = format!(
            "Forks of api: 38 in {}, 37 fetched now, 6 with changes and a folder. 27 branches, 9 pull requests. 1 are no longer on GitHub and were left as they are.",
            into.display()
        );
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
        assert!(
            repos
                .job
                .as_ref()
                .unwrap()
                .result
                .as_ref()
                .is_some_and(|result| result.as_ref().is_ok_and(|said| said.starts_with("Forks of homelab: 6 in ")))
        );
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
                tick(&mut session, &mut now);
                let repos = of(&session);
                let job = repos.job.as_ref().unwrap();
                assert!(!job.running() && job.cancelled, "step {at}: not cancelled");
                assert!(repos.status == "Cancelled." && !repos.status_error, "step {at}: {}", repos.status);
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
        assert!(repos.mode == Mode::Progress && repos.status == "Updating 3 repositories…" && !repos.waiting());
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
        assert_eq!(of(&session).status, format!("Queued: {forks}. It starts when the current task is done."));
        // Played out, the first ends and the queued one plays after it.
        let mut stamps = Vec::new();
        play_out(&mut session, &mut now, |session| stamps.push(of(session).job_stamp()));
        assert!(stamps.contains(&first) && stamps.last() == Some(&(first + 1)), "{stamps:?}");
        assert_eq!(of(&session).job.as_ref().unwrap().result, Some(Ok(of(&session).status.clone())));
        // A run of three fails; one asked while it plays waits while the failure is on screen, and plays once its
        // dialog is closed.
        of_mut(&mut session).hide_job();
        three(&mut session);
        tick(&mut session, &mut now);
        assert_eq!(of(&session).job_stamp(), first + 2);
        of_mut(&mut session).hide_job();
        of_mut(&mut session).update_all();
        assert_eq!(of(&session).status, format!("Queued: {}. It starts when the current task is done.", Queued::UpdateAll.label()));
        // `l`: the run on screen again, as it fails.
        of_mut(&mut session).show_job();
        while of(&session).job.as_ref().is_some_and(Job::running) {
            tick(&mut session, &mut now);
        }
        assert!(of(&session).job.as_ref().unwrap().result.as_ref().is_some_and(Result::is_err));
        for _ in 0..5 {
            assert_eq!(tick(&mut session, &mut now), TICK_IDLE);
            assert!(!session.playing() && of(&session).job_stamp() == first + 2, "it started over the failure");
        }
        of_mut(&mut session).hide_job();
        tick(&mut session, &mut now);
        assert!(session.playing() && of(&session).job_stamp() == first + 3);
        assert!(of(&session).job.as_ref().unwrap().title.starts_with("Updating "));
    }

    #[test]
    fn a_run_plays_on_through_the_forks_and_back_and_a_dropped_session_ends_it() {
        let _live = crate::session::tests::live_git();
        let before = devassist_core::sys::disk_reads_here();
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
        assert_eq!(of(&session).job.as_ref().unwrap().result, Some(Err("Updated 2, 1 failed: web".to_owned())));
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
    }
}
