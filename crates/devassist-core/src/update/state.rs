//! What is known about a newer version, the work that looks for one and
//! installs it, and what each state says. The programs add their own keys
//! and drawing on top.

use super::{Program, Release, SwapGate};
use crate::task::worker::Worker;
use std::sync::Arc;

/// What is known about a newer version.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpdateState {
    /// Nobody has looked yet.
    Unknown,
    Checking,
    /// The running version is the latest.
    Current,
    /// A newer version. Whether it can be installed from here is
    /// `Updater::offers_install`; otherwise its page is `release.page`.
    Available(Release),
    Installing {
        release: Release,
        done: u64,
        total: u64,
    },
    /// This version was put in place. It runs after a restart.
    Installed(String),
    Failed(String),
}

/// What the threads report. Outside the core it is seen only by tests
/// (`Updater::on_msg`).
pub enum Msg {
    /// The answer to "is there a newer version?".
    Found(Result<Option<Release>, String>),
    Progress(u64, u64),
    Done(Result<(), String>),
}

/// A sign before a headline.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    /// It worked, or there is nothing to do.
    Done,
    /// It did not work.
    Failed,
}

impl Mark {
    /// The sign as one character.
    pub fn symbol(self) -> &'static str {
        match self {
            Mark::Done => "✓",
            Mark::Failed => "✗",
        }
    }
}

/// What a button does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// Look for a newer version (again).
    Look,
    /// Download and put in place what is available.
    Install,
    /// Open the release's page.
    OpenPage,
    /// Start the new version.
    Restart,
    /// Close, hide or leave for later.
    Close,
}

/// A button of the version dialog.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Button {
    pub label: &'static str,
    pub does: Action,
}

/// What a state says, without key hints: a headline with its sign, the
/// lines under it, and the buttons, the first one the main one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Words {
    pub mark: Option<Mark>,
    pub headline: String,
    /// The release notes, the bytes downloaded, or the reason it failed.
    pub lines: Vec<String>,
    pub buttons: Vec<Button>,
}

const fn button(label: &'static str, does: Action) -> Button {
    Button { label, does }
}

/// Bytes as megabytes with one decimal, "4.0 MB".
pub fn megabytes(bytes: u64) -> String {
    format!("{:.1} MB", bytes as f64 / 1_048_576.0)
}

impl UpdateState {
    /// What this state says. `install_offered` is whether an available
    /// version can be installed from here (`Updater::offers_install`);
    /// otherwise the release page is offered.
    pub fn words(&self, install_offered: bool) -> Words {
        let close = button("Close", Action::Close);
        let later = button("Later", Action::Close);
        let (mark, headline, lines, buttons) = match self {
            UpdateState::Unknown | UpdateState::Checking => (
                None,
                "Looking for a newer version…".to_string(),
                Vec::new(),
                vec![close],
            ),
            UpdateState::Current => (
                Some(Mark::Done),
                "This is the latest version.".to_string(),
                Vec::new(),
                vec![button("Look again", Action::Look), close],
            ),
            UpdateState::Available(release) => (
                None,
                format!("Version {} is available.", release.version),
                release
                    .notes
                    .lines()
                    .map(str::trim_end)
                    .filter(|line| !line.trim().is_empty())
                    .map(str::to_string)
                    .collect(),
                if install_offered {
                    vec![button("Install", Action::Install), later]
                } else {
                    vec![button("Open the release page", Action::OpenPage), later]
                },
            ),
            UpdateState::Installing {
                release,
                done,
                total,
            } => (
                None,
                format!("Downloading version {}…", release.version),
                vec![format!("{} of {}", megabytes(*done), megabytes(*total))],
                vec![button("Hide", Action::Close)],
            ),
            UpdateState::Installed(version) => (
                Some(Mark::Done),
                format!("Version {version} is installed."),
                vec!["It runs the next time DevAssist starts.".to_string()],
                vec![button("Restart now", Action::Restart), later],
            ),
            UpdateState::Failed(err) => (
                Some(Mark::Failed),
                "That did not work.".to_string(),
                vec![err.clone()],
                vec![button("Try again", Action::Look), close],
            ),
        };
        Words {
            mark,
            headline,
            lines,
            buttons,
        }
    }

    /// How much of a download is done, from 0 to 1, while one runs and
    /// its size is known.
    pub fn fraction(&self) -> Option<f64> {
        match self {
            UpdateState::Installing { done, total, .. } if *total > 0 => {
                Some(*done as f64 / *total as f64)
            }
            _ => None,
        }
    }
}

/// Looks for a newer version and installs it, each on a thread of its
/// own, and keeps what is known (`state`).
pub struct Updater {
    /// What is known. Public for tests only: a program reads it through
    /// `state()`, and a demo sets it with `held`.
    pub state: UpdateState,
    /// A failed look at startup stays quiet; one the user asked for says
    /// why. Public for tests only; `look(quiet)` sets it.
    pub quiet: bool,
    program: Program,
    /// Finds the GitHub token to ask with, if there is one.
    token: fn() -> Option<String>,
    /// Never looks or installs: the state stays what it was given.
    held: bool,
    /// Taken by the install thread while it moves files into place (or
    /// puts them back): a program must not end then (`swapping`, `close`).
    swapping: Arc<SwapGate>,
    /// What does the install on the worker: `install_for_marking`, or a
    /// test's stand-in (`install_through`).
    install: Install,
    worker: Worker<Msg>,
}

/// What an install runs on the worker: the release, this program, the
/// token, the gate to take while files are moved, and where progress goes.
pub type Install =
    fn(&Release, Program, Option<&str>, &SwapGate, &mut dyn FnMut(u64, u64)) -> Result<(), String>;

/// The real install: `update::install_for_marking`.
fn install_for_real(
    release: &Release,
    program: Program,
    token: Option<&str>,
    swapping: &SwapGate,
    on_progress: &mut dyn FnMut(u64, u64),
) -> Result<(), String> {
    super::install_for_marking(release, program, token, swapping, on_progress)
}

impl Updater {
    /// An updater for `program`, which nobody has asked yet.
    pub fn new(program: Program, token: fn() -> Option<String>) -> Self {
        Self {
            state: UpdateState::Unknown,
            quiet: false,
            program,
            token,
            held: false,
            swapping: Arc::new(SwapGate::default()),
            install: install_for_real,
            worker: Worker::default(),
        }
    }

    /// Installs through `install` in place of the real download and swap.
    /// For tests only: it lets a test see that the updater hands the
    /// install its own flag, without any network.
    #[cfg(any(test, feature = "testing"))]
    pub fn install_through(&mut self, install: Install) {
        self.install = install;
    }

    /// True while an install moves files into place, or puts them back
    /// after a failure. During that short time a program's file may be
    /// missing, so the program must wait for this to clear before it ends.
    pub fn swapping(&self) -> bool {
        self.swapping.swapping()
    }

    /// The program begins to close: no install may start moving files from
    /// now on. True when one already is; the program must then wait until
    /// `swapping` clears before it ends.
    pub fn close(&self) -> bool {
        self.swapping.close()
    }

    /// An updater that stays in `state`: it never looks or installs. For
    /// demos and tests.
    pub fn held(program: Program, state: UpdateState) -> Self {
        Self {
            state,
            held: true,
            ..Self::new(program, || None)
        }
    }

    /// The program this updater updates.
    pub fn program(&self) -> Program {
        self.program
    }

    /// What is known.
    pub fn state(&self) -> &UpdateState {
        &self.state
    }

    /// Asks GitHub for a newer version, on a thread of its own.
    pub fn look(&mut self, quiet: bool) {
        if self.held
            || matches!(
                self.state,
                UpdateState::Checking | UpdateState::Installing { .. } | UpdateState::Installed(_)
            )
        {
            return;
        }
        self.state = UpdateState::Checking;
        self.quiet = quiet;
        let token = self.token;
        self.worker.spawn(move |tx| {
            let _ = tx.send(Msg::Found(super::check(token().as_deref())));
        });
    }

    /// The version dialog was opened: look, unless an update is already
    /// known or being installed.
    pub fn opened(&mut self) {
        if matches!(
            self.state,
            UpdateState::Unknown | UpdateState::Current | UpdateState::Failed(_)
        ) {
            self.look(false);
        }
    }

    /// Installs the available version on a thread of its own: this
    /// program, and the other one beside it (`update::plan`). Does
    /// nothing unless a version is available.
    pub fn install(&mut self) {
        if self.held {
            return;
        }
        let UpdateState::Available(release) = &self.state else {
            return;
        };
        let release = release.clone();
        let total = release
            .asset_for(self.program)
            .map_or(0, |asset| asset.size);
        self.state = UpdateState::Installing {
            release: release.clone(),
            done: 0,
            total,
        };
        let (token, program) = (self.token, self.program);
        let (swapping, install) = (Arc::clone(&self.swapping), self.install);
        self.worker.spawn(move |tx| {
            let result = install(
                &release,
                program,
                token().as_deref(),
                &swapping,
                &mut |done, total| {
                    let _ = tx.send(Msg::Progress(done, total));
                },
            );
            let _ = tx.send(Msg::Done(result));
        });
    }

    /// Takes in what the threads reported. True when something changed.
    pub fn drain(&mut self) -> bool {
        let messages = self.worker.drain();
        let arrived = !messages.is_empty();
        for message in messages {
            self.take(message);
        }
        arrived
    }

    /// Takes in one report as if a thread had sent it. For tests only.
    #[cfg(any(test, feature = "testing"))]
    pub fn on_msg(&mut self, message: Msg) {
        self.take(message);
    }

    /// Takes in one report. `drain` calls it for each.
    fn take(&mut self, message: Msg) {
        match message {
            Msg::Found(result) => {
                self.state = match result {
                    Ok(Some(release)) => UpdateState::Available(release),
                    Ok(None) => UpdateState::Current,
                    // Nobody asked: a failed look at startup is not news.
                    Err(_) if self.quiet => UpdateState::Unknown,
                    Err(err) => UpdateState::Failed(err),
                };
            }
            Msg::Progress(done, total) => {
                if let UpdateState::Installing {
                    done: shown,
                    total: of,
                    ..
                } = &mut self.state
                {
                    *shown = done;
                    *of = total;
                }
            }
            Msg::Done(result) => {
                // Only an install under way can end.
                let UpdateState::Installing { release, .. } = &self.state else {
                    return;
                };
                let version = release.version.clone();
                self.state = match result {
                    Ok(()) => UpdateState::Installed(version),
                    Err(err) => UpdateState::Failed(err),
                };
            }
        }
    }

    /// True while a look or a download is under way.
    pub fn waiting(&self) -> bool {
        matches!(
            self.state,
            UpdateState::Checking | UpdateState::Installing { .. }
        )
    }

    /// The news about a newer version, if there is any: "version 9.0.0
    /// is out", "version 9.0.0 runs after a restart".
    pub fn notice(&self) -> Option<String> {
        match &self.state {
            UpdateState::Available(release) => Some(format!("version {} is out", release.version)),
            UpdateState::Installed(version) => {
                Some(format!("version {version} runs after a restart"))
            }
            _ => None,
        }
    }

    /// Whether the available version can be installed from here: the
    /// release carries this program's file for this system and the
    /// checksum file to check it with.
    pub fn offers_install(&self) -> bool {
        match &self.state {
            UpdateState::Available(release) => {
                release.download_for(self.program).is_some() && release.sums.is_some()
            }
            _ => false,
        }
    }

    /// What the state says, Install offered or not (`offers_install`).
    pub fn words(&self) -> Words {
        self.state.words(self.offers_install())
    }
}
