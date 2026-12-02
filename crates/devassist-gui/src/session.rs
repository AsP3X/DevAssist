//! What the window has loaded: the repositories, live, kept current by taking in what the core's workers send.

use std::ops::{Deref, DerefMut};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use devassist_core::config::{self, Settings};
use devassist_core::repos::state::Repos;

use crate::demo;
use crate::demo_play::Player;
use crate::launch::Launch;
use crate::theme;

/// What the window has loaded.
pub enum Session {
    /// The settings file has a mistake: its message. Nothing is loaded, so nothing can be saved over it.
    Broken(String),
    /// The repositories, live.
    Live(Box<Repos>),
    /// The drawing's repositories (`--demo`): they are on no disk, so all their work is held in the core from the
    /// start ([`Held`]), and nothing a person asks of them is run, fetched, opened or written.
    Demo(Held),
}

/// Repositories whose work the core holds (`Repos::hold_work`): made only by [`Held::new`] and [`Held::playing`],
/// which hold it, so a [`Session::Demo`] can never be unheld, whoever builds it.
pub struct Held {
    repos: Box<Repos>,
    /// What plays the runs the demo is asked for, when it plays them ([`Held::playing`]).
    player: Option<Player>,
    /// When the demo was made: the player's clock counts from here.
    made: Instant,
}

impl Held {
    /// `repos`, with all their work held from now on: what is asked of them is refused, and the status line says so.
    #[must_use]
    pub fn new(mut repos: Repos) -> Held {
        repos.hold_work();
        Held { repos: Box::new(repos), player: None, made: Instant::now() }
    }

    /// `repos`, with all their work held from now on, and a player that plays an update or a fetch of forks asked of
    /// them in place of refusing it (`demo_play`): still nothing runs.
    #[must_use]
    pub fn playing(repos: Repos) -> Held {
        let mut held = Held::new(repos);
        held.repos.held_player(true);
        held.player = Some(Player::default());
        held
    }

    /// Plays what is due by `now`: the wait until the next step, or None when nothing plays.
    fn play(&mut self, now: Duration) -> Option<Duration> {
        self.player.as_mut()?.step(&mut self.repos, now)
    }
}

impl Deref for Held {
    type Target = Repos;

    fn deref(&self) -> &Repos {
        &self.repos
    }
}

impl DerefMut for Held {
    fn deref_mut(&mut self) -> &mut Repos {
        &mut self.repos
    }
}

/// Where the window reads its settings file again when it had a mistake ("Read it again" in Settings), and which file
/// "Open the settings file" opens then.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Reload {
    /// Nowhere: a demo reads and opens no file. The default, so nothing reads a file it was not told to.
    #[default]
    Held,
    /// The file `--config` named (`config`), else the usual one; `picture` when the window only takes a picture
    /// (`--screenshot`), whose session reads and changes nothing ([`Session::live`]).
    File {
        /// The file `--config` named, if any.
        config: Option<PathBuf>,
        /// Whether the window only takes a picture.
        picture: bool,
    },
}

impl Reload {
    /// Where a window started with `launch` reads its settings again: nowhere in a demo, else the file it read at the
    /// start.
    #[must_use]
    pub fn of(launch: &Launch) -> Reload {
        if launch.demo { Reload::Held } else { Reload::File { config: launch.config.clone(), picture: launch.screenshot.is_some() } }
    }

    /// The file at `path`, read as a window that is looked at reads it.
    #[must_use]
    pub fn file(path: PathBuf) -> Reload {
        Reload::File { config: Some(path), picture: false }
    }

    /// The settings file it reads, when it reads one: the one named, else where the usual one is.
    #[must_use]
    pub fn path(&self) -> Option<PathBuf> {
        match self {
            Reload::Held => None,
            Reload::File { config: Some(path), .. } => Some(path.clone()),
            Reload::File { config: None, .. } => config::default_path().ok(),
        }
    }
}

impl Session {
    /// Reads the settings file again where `reload` says, when nothing is loaded because it had a mistake: a file
    /// without one makes the session live (as a start would, without the first run's questions), and a file that still
    /// has one keeps it broken with the new mistake. Does nothing for a session that is loaded, nor for [`Reload::Held`].
    pub fn read_again(&mut self, reload: &Reload) {
        if !matches!(self, Session::Broken(_)) {
            return;
        }
        let (read, picture) = match reload {
            Reload::Held => return,
            Reload::File { config: Some(path), picture } => (config::load(path), *picture),
            Reload::File { config: None, picture } => (config::load_default(), *picture),
        };
        *self = match read {
            Ok(settings) => Session::live(settings, picture),
            Err(message) => Session::Broken(message),
        };
    }

    /// The live session of `settings`, as a start makes it and as "Read it again" does: when the window only takes a
    /// picture (`picture`), the repositories are read as they are on disk and nothing is changed (no fetch, no pull, no
    /// write of the settings file); else they are loaded and kept current, without the first run's questions (the
    /// window does not set `DevAssist` up).
    #[must_use]
    pub fn live(mut settings: Settings, picture: bool) -> Session {
        if picture {
            return Session::Live(Box::new(Repos::reading(settings)));
        }
        settings.first_run = false;
        Session::Live(Box::new(Repos::new(settings)))
    }

    /// Loads the repositories of `settings`, or the drawing's twelve when `launch` asks for the demo (whatever
    /// `settings` is), with the overlay `--show` names open. A demo started to be looked at, without `--show` and
    /// without `--screenshot`, plays an update or a fetch of forks asked of it ([`Session::playing_demo`]); a picture
    /// of one stands still.
    ///
    /// The window does not set `DevAssist` up: the settings' first-run mark is cleared, so the core opens no
    /// settings dialog and looks up no account. A run that only takes a picture reads the repositories as they are
    /// on disk and changes none: no fetch, no pull of the watched ones, no write of the settings file.
    #[must_use]
    pub fn start(settings: Result<Settings, String>, launch: &Launch) -> Session {
        if launch.demo {
            let mut repos = demo::repos();
            if launch.show.as_deref() == Some(demo::SETTINGS_BROKEN) {
                // Settings over a settings file with a mistake: nothing is loaded, and nothing is read.
                return Session::Broken(demo::BROKEN_SETTINGS.to_owned());
            }
            if let Some(name) = launch.show.as_deref().filter(|name| !demo::PANEL_SHOWS.contains(name))
                && let Err(message) = demo::show(&mut repos, name)
            {
                // `launch::parse` lets only known names through.
                log::warn!("{message}");
            }
            if launch.show.is_none() && launch.screenshot.is_none() {
                return Session::playing_demo(repos);
            }
            return Session::demo(repos);
        }
        match settings {
            Err(message) => Session::Broken(message),
            Ok(settings) => Session::live(settings, launch.screenshot.is_some()),
        }
    }

    /// A demo of `repos` (the drawing's, from [`demo::repos`]), its work held: what is asked of it is refused.
    #[must_use]
    pub fn demo(repos: Repos) -> Session {
        Session::Demo(Held::new(repos))
    }

    /// A demo of `repos` (the drawing's, from [`demo::repos`]), its work held, that plays an update or a fetch of
    /// forks asked of it ([`Held::playing`]).
    #[must_use]
    pub fn playing_demo(repos: Repos) -> Session {
        Session::Demo(Held::playing(repos))
    }

    /// Takes in what the core's workers sent, plays what is due of a demo's run, and keeps the highlight on a row that
    /// is there. Returns how long the window may sleep before the next call: a short while when the core waits for
    /// something, until the next step of a run a demo plays, a longer one otherwise (the core's own timers still run
    /// then).
    pub fn tick(&mut self) -> Duration {
        let now = match self {
            Session::Demo(held) => held.made.elapsed(),
            Session::Live(_) | Session::Broken(_) => Duration::ZERO,
        };
        self.tick_at(now)
    }

    /// [`Session::tick`] at `now` on the demo's clock (counted from when it was made; a live session has none).
    pub fn tick_at(&mut self, now: Duration) -> Duration {
        let usual = match self.repos_mut() {
            None => theme::TICK_IDLE,
            Some(repos) => {
                repos.drain();
                // As the terminal app does at every draw: a highlight on a row that went (a removal ended, the list
                // was read again) moves to one that is there. A window that opened without one keeps none.
                if repos.selected.is_some() {
                    repos.ensure_selection();
                }
                if repos.waiting() { theme::TICK_BUSY } else { theme::TICK_IDLE }
            }
        };
        let next = match self {
            Session::Demo(held) => held.play(now),
            Session::Live(_) | Session::Broken(_) => None,
        };
        next.map_or(usual, |next| next.min(usual))
    }

    /// Whether a demo plays a run it was asked for.
    #[must_use]
    pub fn playing(&self) -> bool {
        matches!(self, Session::Demo(held) if held.player.as_ref().is_some_and(Player::playing))
    }

    /// Whether the session is a demo with a player: one that plays an update or a fetch of forks asked of it
    /// ([`Session::playing_demo`]).
    #[must_use]
    pub fn has_player(&self) -> bool {
        matches!(self, Session::Demo(held) if held.player.is_some())
    }

    /// Stops what runs, for closing the window.
    pub fn close(&mut self) {
        if let Some(repos) = self.repos_mut() {
            repos.quit();
        }
    }

    /// Whether the repositories are the demo's.
    #[must_use]
    pub fn is_demo(&self) -> bool {
        matches!(self, Session::Demo(_))
    }

    /// Asks the core to fetch and read everything again (what `r` does in the terminal app). Does nothing for a
    /// broken settings file; a demo's core holds it and says so.
    pub fn refresh(&mut self) {
        if let Some(repos) = self.repos_mut() {
            repos.refresh();
        }
    }

    /// The repositories, when loaded.
    #[must_use]
    pub fn repos(&self) -> Option<&Repos> {
        match self {
            Session::Live(repos) => Some(repos),
            Session::Demo(repos) => Some(repos),
            Session::Broken(_) => None,
        }
    }

    /// The repositories, when loaded, for changing.
    #[must_use]
    pub fn repos_mut(&mut self) -> Option<&mut Repos> {
        match self {
            Session::Live(repos) => Some(repos),
            Session::Demo(repos) => Some(repos),
            Session::Broken(_) => None,
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::path::Path;
    use std::process::Command;
    use std::time::Instant;

    use super::*;

    fn git(dir: &Path, args: &[&str]) {
        let output = Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(["-c", "user.name=Test", "-c", "user.email=test@example.invalid"])
            .args(["-c", "commit.gpgsign=false", "-c", "core.autocrlf=false"])
            .args(args)
            .output()
            .unwrap();
        assert!(output.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&output.stderr));
    }

    /// Held by every test of this crate that runs the core on real checkouts. Cancelling a run stops every git
    /// the process runs and raises one flag for all of it (`process::request_cancel`), so such tests take turns.
    pub(crate) fn live_git() -> std::sync::MutexGuard<'static, ()> {
        static LIVE: std::sync::Mutex<()> = std::sync::Mutex::new(());
        LIVE.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn demo() -> Launch {
        Launch { demo: true, ..Launch::default() }
    }

    #[test]
    fn a_demo_session_is_held() {
        let mut session = Session::start(Err("ignored in a demo".into()), &demo());
        assert!(session.is_demo());
        assert!(session.repos().unwrap().work_held(), "the demo's core holds all work from the start");
        // A fold works and is written nowhere.
        let path = session.repos().unwrap().config_path.clone();
        session.repos_mut().unwrap().toggle_group("home");
        assert_eq!(session.repos().unwrap().collapsed, ["home"]);
        assert!(!path.exists(), "the held demo wrote its settings");
        // `r` and F5 reach the core, which runs nothing and says so.
        session.refresh();
        session.tick();
        let repos = session.repos().unwrap();
        assert_eq!(repos.status, devassist_core::repos::state::HELD);
        assert!(!repos.waiting() && !repos.fetching && !repos.busy && repos.queue.is_empty());
        session.close();

        // The session holds its demo itself, whatever repositories it is built from.
        let unheld = Repos::offline(devassist_core::repos::state::testing::test_settings());
        assert!(!unheld.work_held());
        let session = Session::demo(unheld);
        assert!(session.is_demo() && session.repos().unwrap().work_held());
        assert!(Held::new(Repos::offline(devassist_core::repos::state::testing::test_settings())).work_held());
    }

    #[test]
    fn a_picture_run_reads_the_repositories_and_fetches_and_pulls_nothing() {
        let _live = live_git();
        let root = std::env::temp_dir().join(format!("devassist-gui-picture-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let origin = root.join("origin");
        std::fs::create_dir_all(&origin).unwrap();
        git(&origin, &["init", "-q", "-b", "main"]);
        std::fs::write(origin.join("one"), "one").unwrap();
        git(&origin, &["add", "one"]);
        git(&origin, &["commit", "-q", "-m", "one"]);
        git(&root, &["clone", "-q", origin.to_str().unwrap(), "tool"]);
        let clone = root.join("tool");
        // The origin moves on: a fetch or the watch's pull would bring "two".
        std::fs::write(origin.join("two"), "two").unwrap();
        git(&origin, &["add", "two"]);
        git(&origin, &["commit", "-q", "-m", "two"]);
        let settings = Settings {
            owners_explicit: true,
            update_check: false,
            update_check_now: false,
            watched: vec![clone.clone()],
            ..Settings::for_folder(vec![clone.clone()], root.join("devassist.toml"))
        };
        let picture = Launch { screenshot: Some(root.join("shot.png")), ..Launch::default() };

        let mut session = Session::start(Ok(settings), &picture);
        let deadline = Instant::now() + Duration::from_secs(20);
        while session.repos().is_some_and(Repos::waiting) {
            assert!(!session.repos().unwrap().fetching, "a picture run fetches nothing");
            assert!(Instant::now() < deadline, "the core was still waiting after 20 seconds");
            session.tick();
            std::thread::sleep(Duration::from_millis(20));
        }
        for _ in 0..10 {
            session.tick();
            let repos = session.repos().unwrap();
            assert!(!repos.fetching && !repos.busy, "nothing starts after the read");
        }
        assert_eq!(session.repos().unwrap().installed.len(), 1);
        assert!(!clone.join("two").exists(), "the watched repository was not pulled");
        let fetched = Command::new("git").arg("-C").arg(&clone).args(["rev-list", "--count", "origin/main"]).output().unwrap();
        assert_eq!(String::from_utf8_lossy(&fetched.stdout).trim(), "1", "origin/main was not fetched");
        session.close();
        drop(session);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_highlight_never_names_a_row_that_is_gone() {
        let mut session = Session::start(Err("ignored in a demo".into()), &demo());
        // A fresh window opens without a highlight, and keeps none.
        session.tick();
        assert_eq!(session.repos().unwrap().selected, None);
        // A removal ends: the highlighted row is no longer on the list, and the highlight moves to one that is.
        session.repos_mut().unwrap().pick("api");
        session.repos_mut().unwrap().installed.retain(|repo| repo.folder != "api");
        session.tick();
        let repos = session.repos().unwrap();
        let selected = repos.selected.clone().unwrap();
        assert_ne!(selected, "api");
        assert!(repos.rows().iter().any(|row| row.key() == selected), "{selected} is not a row");
    }

    #[test]
    fn a_broken_settings_file_loads_nothing() {
        let mut session = Session::start(Err("line 1: theme is light, dark or system".into()), &Launch::default());
        assert!(matches!(&session, Session::Broken(text) if text.contains("line 1")));
        assert!(session.repos().is_none());
        assert!(session.repos_mut().is_none());
        assert_eq!(session.tick(), theme::TICK_IDLE);
        assert!(!session.is_demo());
        session.refresh();
        session.close();
    }

    #[test]
    fn a_start_and_a_read_again_make_their_live_session_the_same_way() {
        // No account, no checkout, no file: the core asks the network and the disk nothing.
        let settings = || Settings {
            owners_explicit: true,
            update_check: false,
            update_check_now: false,
            ..Settings::for_folder(Vec::new(), std::env::temp_dir().join("devassist-gui-never-written.toml"))
        };
        // A picture run's session reads and changes nothing: its core holds its work; a window looked at holds none.
        let picture = Launch { screenshot: Some(std::env::temp_dir().join("devassist-gui-never-written.png")), ..Launch::default() };
        for (launch, held) in [(picture, true), (Launch::default(), false)] {
            let mut started = Session::start(Ok(settings()), &launch);
            let Reload::File { picture, .. } = Reload::of(&launch) else { panic!("a window that is no demo reads its file again") };
            let mut live = Session::live(settings(), picture);
            for session in [&started, &live] {
                let repos = session.repos().unwrap();
                assert_eq!(repos.work_held(), held, "{:?}", launch.screenshot);
                assert!(repos.mode == devassist_core::repos::state::Mode::List, "a settings dialog opened");
            }
            started.close();
            live.close();
        }
        assert!(!std::env::temp_dir().join("devassist-gui-never-written.toml").exists(), "the settings were written");
    }

    #[test]
    fn a_demo_shown_with_its_progress_dialog_ticks_idle() {
        let launch = Launch { show: Some("progress".to_owned()), ..demo() };
        let mut session = Session::start(Err("ignored in a demo".into()), &launch);
        assert!(session.repos().unwrap().mode == devassist_core::repos::state::Mode::Progress);
        for _ in 0..3 {
            assert_eq!(session.tick(), theme::TICK_IDLE, "the demo's run makes the window repaint");
        }
        let repos = session.repos().unwrap();
        assert!(repos.work_held() && !repos.busy && repos.job.as_ref().is_some_and(devassist_core::task::job::Job::running));
        assert!(repos.mode == devassist_core::repos::state::Mode::Progress, "nothing closes the demo's dialog by itself");
    }

    #[test]
    fn only_a_demo_started_to_be_looked_at_plays_and_a_picture_stands_still() {
        use devassist_core::repos::state::{HELD, update_job};
        // Looked at (no --show, no --screenshot): a player, and Update plays.
        let mut session = Session::start(Err("ignored in a demo".into()), &demo());
        assert!(session.has_player() && !session.playing());
        session.repos_mut().unwrap().update_chosen();
        session.tick_at(Duration::ZERO);
        let title = update_job(vec!["api".to_owned(), "web".to_owned()], None).title;
        let repos = session.repos().unwrap();
        assert!(session.playing() && repos.job.as_ref().is_some_and(|job| job.running() && job.title == title));
        assert_eq!(repos.status, format!("{title}…"));
        // A picture (--show of every name, or --screenshot): no player; Update says the held notice and nothing waits.
        let pictures = crate::demo::SHOWS
            .iter()
            .map(|(name, _)| Launch { show: Some((*name).to_owned()), ..demo() })
            .chain([Launch { screenshot: Some(std::env::temp_dir().join("devassist-gui-never-written.png")), ..demo() }]);
        for launch in pictures {
            let what = format!("{:?} {:?}", launch.show, launch.screenshot);
            let mut session = Session::start(Err("ignored in a demo".into()), &launch);
            assert!(!session.has_player(), "{what}: a picture has a player");
            let stamp = session.repos().unwrap().job_stamp();
            let repos = session.repos_mut().unwrap();
            repos.marked = vec!["api".to_owned()];
            repos.update_chosen();
            assert_eq!(repos.status, HELD, "{what}: Update was not refused");
            for at in 0..3 {
                session.tick_at(Duration::from_secs(at));
            }
            let repos = session.repos().unwrap();
            assert!(!session.playing() && repos.job_stamp() == stamp && repos.queue.is_empty() && !repos.waiting(), "{what}: something plays");
        }
        // Cancel on a story's run says the held notice, as before, and the run stands.
        let launch = Launch { show: Some("progress".to_owned()), ..demo() };
        let mut session = Session::start(Err("ignored in a demo".into()), &launch);
        session.repos_mut().unwrap().cancel_work();
        session.tick_at(Duration::from_secs(5));
        let repos = session.repos().unwrap();
        assert_eq!(repos.status, HELD);
        assert!(repos.job.as_ref().is_some_and(|job| job.running() && !job.cancelling && !job.cancelled));
    }

    #[test]
    fn the_demo_is_live_and_waits_for_nothing() {
        let mut session = Session::start(Err("ignored in a demo".into()), &demo());
        let repos = session.repos().unwrap();
        assert_eq!(repos.installed.len(), 12);
        assert_eq!(repos.groups(), ["home", "Tools", "Work"]); // as the core orders them; three more are in no group
        assert!(!repos.waiting());
        assert_eq!(session.tick(), theme::TICK_IDLE);
        // The demo's watched repository is not pulled: nothing started, nothing changed.
        let repos = session.repos().unwrap();
        assert!(!repos.waiting());
        assert_eq!(repos.status, "12 installed. 2 are behind. 1 has new commits on other branches.");
    }

    #[test]
    fn a_live_session_ticks_fast_while_the_core_waits() {
        let _live = live_git();
        let root = std::env::temp_dir().join(format!("devassist-gui-session-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        git(&root, &["init", "-q", "-b", "main", "demo"]);
        let checkout = root.join("demo");
        std::fs::write(checkout.join("one"), "one").unwrap();
        git(&checkout, &["add", "one"]);
        git(&checkout, &["commit", "-q", "-m", "one"]);
        // No account and no remote: the core asks the network nothing.
        let settings = Settings {
            owners_explicit: true,
            update_check: false,
            update_check_now: false,
            ..Settings::for_folder(vec![checkout], root.join("devassist.toml"))
        };

        let mut session = Session::start(Ok(settings), &Launch::default());
        assert!(session.repos().is_some_and(Repos::waiting), "the read of the checkout is pending at the start");
        let deadline = Instant::now() + Duration::from_secs(20);
        let mut ticks = Vec::new();
        loop {
            let slept = session.tick();
            ticks.push(slept);
            let waiting = session.repos().is_some_and(Repos::waiting);
            assert_eq!(slept == theme::TICK_BUSY, waiting, "a busy tick is exactly one taken while the core waits");
            if !waiting {
                break;
            }
            assert!(Instant::now() < deadline, "the core was still waiting after 20 seconds");
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(ticks.first(), Some(&theme::TICK_BUSY));
        assert_eq!(session.tick(), theme::TICK_IDLE);
        assert_eq!(session.repos().unwrap().installed.len(), 1);
        assert_eq!(session.repos().unwrap().installed[0].branch, "main");

        session.close();
        drop(session);
        let _ = std::fs::remove_dir_all(&root);
    }
}
