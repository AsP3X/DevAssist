//! The version card at the top of Settings' `DevAssist` (not drawn; built to the sign-in panel's pattern), and what the
//! window keeps of the update: the core's updater for the window's own program ([`Version`]).
//!
//! The card says what the core's `Updater::words` say, less the buttons that only close a dialog (the card is no
//! dialog): the headline with its mark, the version that runs, the bar with its megabytes while a download runs, the
//! lines under it (the release's notes, which scroll inside the card when they are long, or why it did not work), and
//! the buttons: "Look again" and "Try again" look ([`Asked::Look`]), "Install" installs, "Open the release page" opens it
//! in the browser, "Restart now" starts the new version and closes this window. While the core's work runs or waits,
//! "Restart now" is off and says so ([`WAITS`]).
//!
//! The updater is the core's own only in a window that is looked at ([`start_for`]): a demo, a picture (`--screenshot`),
//! a frame log (`--bench`) and every test build hold it, so it never looks, downloads or installs. The two things the
//! card does outside the window, starting a program and opening a page, go through [`Outside`], a seam tests fill
//! with stand-ins: no test starts or opens anything.

use std::ffi::OsString;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use devassist_core::update::{Action, Button, Mark, UpdateState, Updater, VERSION, Words};
use egui::{Color32, Galley, Id, Painter, Pos2, Rect, Ui, pos2, vec2};

use super::rows;
use crate::assets::{self, Icon};
use crate::launch::Launch;
use crate::overlay::Kind;
use crate::session::Session;
use crate::theme::{
    BUTTON_GAP, BUTTON_HEIGHT, BUTTON_PAD, ICON, ICON_GAP, PROGRESS_HEIGHT, Palette, SETTING_TEXT_GAP, SIGNED_IN_GAP, SIGNED_IN_PAD,
    SIGNED_IN_RADIUS, TEXT, TICK_BUSY, VERSION_NOTES_MOST,
};
use crate::theme::{CLEAN_UP_AGAIN, SWAP_WAIT_MOST, SWAP_WAIT_STEP};
use crate::widgets::{self, draw_icon, font};

/// What "Restart now" says while the core's work runs or waits: it is off then.
pub const WAITS: &str = "Waits for the running work";

/// The line under the card's headline: the version that runs.
#[must_use]
pub fn running() -> String {
    format!("DevAssist {VERSION} is running.")
}

/// The core's news about a newer version (`Updater::notice`, "version 9.0.0 is out") as the window writes it at the
/// status bar's right end: with a capital, "Version 9.0.0 is out". The terminal app writes the core's words as they are.
#[must_use]
pub fn notice_words(notice: &str) -> String {
    widgets::capitalised(notice)
}

/// How the window's updater starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Start {
    /// Held: it never looks or installs. A demo, a picture (`--screenshot`) and a frame log (`--bench`).
    Held,
    /// The core's own: the window is looked at. With `look`, it looks quietly at once (the settings' "look at start" is
    /// on and `--no-update-check` was not given; a failure then says nothing).
    Live {
        /// Whether it looks now.
        look: bool,
    },
}

/// How the updater of a window started with `launch` over `session` starts: held in a demo, a picture or a frame log;
/// else the core's own, looking at once when the settings say so and the command line does not say no. Over a broken
/// settings file nothing says to look.
#[must_use]
pub fn start_for(launch: &Launch, session: &Session) -> Start {
    if launch.demo || launch.screenshot.is_some() || launch.bench.is_some() || session.is_demo() {
        return Start::Held;
    }
    let look = !launch.no_update_check && session.repos().is_some_and(|repos| !repos.work_held() && repos.update_check());
    Start::Live { look }
}

/// What the card does outside the window: starts a program (the new version, with this one's options) and opens a web
/// page (the release's). A seam: in a test build both are stand-ins that start and open nothing and say so.
#[derive(Clone, Copy)]
pub struct Outside {
    /// Starts the program at the path with the options, and lets it run on its own.
    pub start: fn(&Path, &[OsString]) -> Result<(), String>,
    /// Opens the web page in the browser.
    pub open: fn(&str) -> Result<(), String>,
    /// Opens the file with the system's own program (the settings file).
    pub file: fn(&Path) -> Result<(), String>,
}

impl Default for Outside {
    /// The real ones; in a test build the stand-ins ([`tests::refused`]).
    fn default() -> Outside {
        #[cfg(not(test))]
        {
            Outside { start: start_program, open: devassist_core::sys::open::url, file: devassist_core::sys::open::file }
        }
        #[cfg(test)]
        {
            tests::refused()
        }
    }
}

/// Starts the program `exe` with `args`, on its own: the window closes after.
///
/// # Errors
/// A sentence when it could not be started.
#[cfg(not(test))]
fn start_program(exe: &Path, args: &[OsString]) -> Result<(), String> {
    std::process::Command::new(exe).args(args).spawn().map(drop).map_err(|err| format!("could not start {}: {err}", exe.display()))
}

/// What a button of the card asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asked {
    /// Look for a newer version (again): "Look again", "Try again".
    Look,
    /// Download and put in place what is available: "Install".
    Install,
    /// Open the release's page in the browser: "Open the release page".
    OpenPage,
    /// Start the new version and close this window: "Restart now".
    Restart,
}

impl Asked {
    /// What a button that does `action` asks for; none for one that closes (the card is no dialog).
    #[must_use]
    pub fn of(action: Action) -> Option<Asked> {
        match action {
            Action::Look => Some(Asked::Look),
            Action::Install => Some(Asked::Install),
            Action::OpenPage => Some(Asked::OpenPage),
            Action::Restart => Some(Asked::Restart),
            Action::Close => None,
        }
    }
}

/// What the window keeps of the update: the core's updater for the window, whether it is the core's own (`live`) or
/// held, what it does outside the window, and what the last press could not do.
#[expect(clippy::struct_excessive_bools, reason = "each bool is one plain fact of this start: live, shown, told not to look, looked")]
pub struct Version {
    /// The core's updater for `Program::Window`.
    updater: Updater,
    /// It is the core's own, in a window that is looked at: only then is a page opened or a program started.
    live: bool,
    /// What starts a program and opens a page.
    outside: Outside,
    /// What the last press of a button could not do (the page not opened, the new version not started).
    said: Option<String>,
    /// `DevAssist` was shown in the last frame.
    shown: bool,
    /// The command line said not to look at this start (`--no-update-check`).
    no_update_check: bool,
    /// The quiet look of this start was made (at the start, or when "Read it again" made the session live).
    looked: bool,
    /// When to clear away once more what an update left beside the program: a while after a live start, because the
    /// old program may still have held its file at the start.
    clean_again: Option<Instant>,
    /// What the card's buttons asked, in order: the tests read it.
    #[cfg(test)]
    pub(crate) done: Vec<Asked>,
    /// Each look the window itself asked for, by why ("start", "read again", "shown"): the tests read it (a test
    /// build's updater is held, so the look itself does nothing).
    #[cfg(test)]
    pub(crate) looks: Vec<&'static str>,
}

impl Default for Version {
    /// Held, nobody has looked: what a window has before it starts its updater, and what a demo keeps.
    fn default() -> Version {
        Version::held(UpdateState::Unknown)
    }
}

impl std::fmt::Debug for Version {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Version").field("state", self.updater.state()).field("live", &self.live).field("said", &self.said).finish_non_exhaustive()
    }
}

impl Version {
    /// An updater held in `state`: it never looks or installs, and the card opens and starts nothing.
    #[must_use]
    pub fn held(state: UpdateState) -> Version {
        Version {
            updater: Updater::held(devassist_core::update::Program::Window, state),
            live: false,
            outside: Outside::default(),
            said: None,
            shown: false,
            no_update_check: false,
            looked: false,
            clean_again: None,
            #[cfg(test)]
            done: Vec::new(),
            #[cfg(test)]
            looks: Vec::new(),
        }
    }

    /// The updater of a window started with `launch` over `session` ([`start_for`]): held, or the core's own, which
    /// clears away what an update left beside the program (now, and once more [`CLEAN_UP_AGAIN`] later) and looks
    /// quietly when it should.
    #[must_use]
    pub fn start(launch: &Launch, session: &Session) -> Version {
        match start_for(launch, session) {
            Start::Held => Version::default(),
            Start::Live { look } => {
                clean_up();
                let mut version = Version {
                    updater: live_updater(),
                    live: true,
                    no_update_check: launch.no_update_check,
                    clean_again: Some(Instant::now() + CLEAN_UP_AGAIN),
                    ..Version::default()
                };
                if look {
                    version.look_quietly("start");
                }
                version
            }
        }
    }

    /// The quiet look of this start (a failure says nothing), asked for `why`.
    fn look_quietly(&mut self, why: &'static str) {
        self.looked = true;
        self.updater.look(true);
        #[cfg(test)]
        self.looks.push(why);
        #[cfg(not(test))]
        let _ = why;
    }

    /// "Read it again" made `session` live: in a live window that has not looked yet (it started over a broken settings
    /// file), the quiet look of the start is made now, on the same conditions (the settings' "look at start" on, no
    /// `--no-update-check`).
    pub fn read_again(&mut self, session: &Session) {
        let wanted = session.repos().is_some_and(|repos| !repos.work_held() && repos.update_check());
        if self.live && !self.looked && !self.no_update_check && wanted {
            self.look_quietly("read again");
        }
    }

    /// When the second clear-away is due, for the tests.
    #[cfg(test)]
    pub(crate) fn clean_again(&self) -> Option<Instant> {
        self.clean_again
    }

    /// Makes the second clear-away due now, for the tests.
    #[cfg(test)]
    pub(crate) fn clean_again_now(&mut self) {
        self.clean_again = Some(Instant::now());
    }

    /// The core's updater.
    #[must_use]
    pub fn updater(&self) -> &Updater {
        &self.updater
    }

    /// The core's updater, for the tests to set its state.
    #[cfg(test)]
    pub(crate) fn updater_mut(&mut self) -> &mut Updater {
        &mut self.updater
    }

    /// This, made the core's own with `outside` in place of what starts and opens: for the tests (the updater stays
    /// held: it never looks).
    #[cfg(test)]
    pub(crate) fn live_with(mut self, outside: Outside) -> Version {
        self.live = true;
        self.outside = outside;
        self
    }

    /// Whether the updater is the core's own.
    #[must_use]
    pub fn live(&self) -> bool {
        self.live
    }

    /// What the last press could not do.
    #[must_use]
    pub fn said(&self) -> Option<&str> {
        self.said.as_deref()
    }

    /// The news for the status bar's right end ([`notice_words`]), while there is one.
    #[must_use]
    pub fn notice(&self) -> Option<String> {
        self.updater.notice().as_deref().map(notice_words)
    }

    /// Takes in what the updater's threads sent. Gives whether something changed (the window then draws it at once),
    /// and how soon to look again: [`TICK_BUSY`] while a live download runs, its numbers changing; none otherwise. A
    /// look under way is no reason to look sooner: one that never answers must not keep the window awake, and its answer
    /// is taken in at the window's idle look a moment later. The second clear-away of a live start is made on the first
    /// tick after it is due, and while a look, a download or a swap runs it waits for a later tick: it asks for no
    /// frame of its own.
    pub fn tick(&mut self) -> (bool, Option<Duration>) {
        // Not while a look, a download or a swap is under way: the clean-up removes every download left beside the
        // program, this one's own too. It is made on a later tick, once nothing runs.
        let busy = self.updater.waiting() || self.updater.swapping();
        if !busy && self.clean_again.is_some_and(|at| Instant::now() >= at) {
            self.clean_again = None;
            clean_up();
        }
        let changed = self.updater.drain();
        let downloading = self.live && matches!(self.updater.state(), UpdateState::Installing { .. });
        (changed, downloading.then_some(TICK_BUSY))
    }

    /// `DevAssist` is shown in this frame (`now`) or not: in the frame it comes, the updater looks unless an update is
    /// known or under way (`Updater::opened`, as the terminal's version dialog does when it opens). While it stays
    /// shown and nothing is known with nothing under way (a quiet look failed meanwhile, which says nothing), it looks
    /// again, not quietly: the card never sits on "Looking…" without a button. A held one does not look.
    pub fn showing(&mut self, now: bool) {
        if now && !self.shown {
            self.updater.opened();
            self.said = None;
        } else if now && matches!(self.updater.state(), UpdateState::Unknown) {
            self.updater.look(false);
            #[cfg(test)]
            self.looks.push("shown");
        }
        self.shown = now;
    }

    /// The window is closing: marks that on the updater first (`Updater::close`), so no install starts moving files
    /// from now on, then waits for a move already under way to end, at most [`SWAP_WAIT_MOST`]: a window that ends half
    /// way through could leave no program to start. Gives whether no move is left.
    #[must_use]
    pub fn wait_for_swap(&self) -> bool {
        !self.updater.close() || wait_while(|| self.updater.swapping(), SWAP_WAIT_MOST)
    }

    /// Opens the file `path` with the system's own program, through [`Outside::file`]: a test build opens nothing.
    ///
    /// # Errors
    /// The sentence, when it could not be opened.
    pub fn open_file(&self, path: &Path) -> Result<(), String> {
        (self.outside.file)(path)
    }

    /// What the card shows now, with "Restart now" off while work runs (`working`).
    #[must_use]
    pub fn shown(&self, working: bool) -> Shown {
        let mut words = self.updater.words();
        words.buttons.retain(|button| Asked::of(button.does).is_some());
        let downloading = matches!(self.updater.state(), UpdateState::Installing { .. });
        Shown { words, downloading, fraction: self.updater.state().fraction(), restart_off: working, said: self.said.clone() }
    }

    /// Does what a button asked: looks, installs, or opens the release page in the browser (only while the updater is
    /// the core's own). "Restart now" is the panels' to do ([`Version::restart`]).
    pub fn apply(&mut self, asked: Asked) {
        #[cfg(test)]
        self.done.push(asked);
        match asked {
            Asked::Look => {
                self.said = None;
                self.updater.look(false);
            }
            Asked::Install => {
                self.said = None;
                self.updater.install();
            }
            Asked::OpenPage => {
                if let (true, UpdateState::Available(release)) = (self.live, self.updater.state()) {
                    self.said = (self.outside.open)(&release.page).err();
                }
            }
            Asked::Restart => {}
        }
    }

    /// Whether "Restart now" may start the new version: the updater is the core's own and has installed one.
    #[must_use]
    pub fn may_restart(&self) -> bool {
        self.live && matches!(self.updater.state(), UpdateState::Installed(_))
    }

    /// Starts the new version with this one's options (`update::restart_command`), through [`Outside::start`]. What
    /// could not be done is said in the card.
    ///
    /// # Errors
    /// The sentence, when the command could not be made or the program not started.
    pub fn restart(&mut self, command: Result<(std::path::PathBuf, Vec<OsString>), String>) -> Result<(), String> {
        let started = command.and_then(|(exe, args)| (self.outside.start)(&exe, &args));
        self.said = started.as_ref().err().cloned();
        started
    }
}

/// The core's updater for the window, in a window that is looked at; held in a test build, so no test can look.
fn live_updater() -> Updater {
    #[cfg(not(test))]
    {
        Updater::new(devassist_core::update::Program::Window, devassist_core::repos::github::token)
    }
    #[cfg(test)]
    {
        Updater::held(devassist_core::update::Program::Window, UpdateState::Unknown)
    }
}

/// Clears away what an update left beside the program (`update::clean_up`); in a test build it only counts the asking
/// ([`tests::cleaned`]).
fn clean_up() {
    #[cfg(not(test))]
    devassist_core::update::clean_up();
    #[cfg(test)]
    tests::count_clean_up();
}

/// Waits while `busy` says so, looking again every [`SWAP_WAIT_STEP`], at most `most`. Gives whether it stopped being
/// busy in time.
pub fn wait_while(busy: impl Fn() -> bool, most: Duration) -> bool {
    let until = Instant::now() + most;
    while busy() {
        if Instant::now() >= until {
            return false;
        }
        std::thread::sleep(SWAP_WAIT_STEP);
    }
    true
}

/// What the card shows: the core's words (less the buttons that close), how far a download is, whether "Restart now"
/// is off, and what the last press could not do.
#[derive(Clone, Debug, PartialEq)]
pub struct Shown {
    /// The core's words, the buttons that close left out.
    pub words: Words,
    /// A download runs: the card shows its bar.
    pub downloading: bool,
    /// How far a download is, from 0 to 1, while one runs and its size is known.
    pub fraction: Option<f64>,
    /// "Restart now" is off: work runs or waits.
    pub restart_off: bool,
    /// What the last press could not do.
    pub said: Option<String>,
}

/// The card's lines, laid out: their words, where they are seen, and how far they scroll at most.
#[derive(Clone, Debug)]
pub struct Lines {
    /// The lines, wrapped to the card.
    pub galley: Arc<Galley>,
    /// Where they are seen: no taller than [`VERSION_NOTES_MOST`].
    pub view: Rect,
    /// How much of them does not fit.
    pub most: f32,
}

/// The card, laid out.
#[derive(Clone, Debug)]
pub struct Card {
    /// The whole card.
    pub rect: Rect,
    /// The mark before the headline (its icon's centre), when the words have one.
    pub mark: Option<(Mark, Pos2)>,
    /// The headline, in the medium face, and where it starts.
    pub headline: (Arc<Galley>, Pos2),
    /// The version that runs, quiet, and where it starts.
    pub running: (Arc<Galley>, Pos2),
    /// The progress bar while a download runs, and how far it is.
    pub bar: Option<(Rect, Option<f64>)>,
    /// The lines under it.
    pub lines: Option<Lines>,
    /// What the last press could not do, in the danger colour, and where it starts.
    pub said: Option<(Arc<Galley>, Pos2)>,
    /// The buttons, the first the main one; "Restart now" off says [`WAITS`].
    pub buttons: Vec<(Rect, Button, bool)>,
    /// The lines say why it did not work: they are in the danger colour.
    pub failed: bool,
}

/// The id of the card's button at `at`.
#[must_use]
pub fn button_id(at: usize) -> Id {
    Id::unique(("version-button", at))
}

/// The ids of the card's buttons that take a press, in order, for `shown`.
#[must_use]
pub fn ids(shown: &Shown) -> Vec<Id> {
    shown.words.buttons.iter().enumerate().filter(|(_, button)| !off(button, shown)).map(|(at, _)| button_id(at)).collect()
}

/// Whether `button` is off: "Restart now" while work runs.
fn off(button: &Button, shown: &Shown) -> bool {
    button.does == Action::Restart && shown.restart_off
}

/// The card for `shown` across `width` from `(left, top)`, laid out with `painter`'s faces: the headline with its mark,
/// the version that runs, the bar, the lines (at most [`VERSION_NOTES_MOST`] high: they scroll inside the card), the
/// sentence of the last press, the buttons.
#[must_use]
pub fn card(painter: &Painter, (left, top, width): (f32, f32, f32), shown: &Shown) -> Card {
    let inner_left = left + SIGNED_IN_PAD;
    let room = (width - 2.0 * SIGNED_IN_PAD).max(1.0);
    let mut y = top + SIGNED_IN_PAD;
    let words = &shown.words;
    let mark_room = if words.mark.is_some() { ICON + ICON_GAP } else { 0.0 };
    let headline = painter.layout(words.headline.clone(), font(TEXT, assets::medium_family()), Color32::PLACEHOLDER, (room - mark_room).max(1.0));
    let headline_height = headline.size().y.max(if words.mark.is_some() { ICON } else { 0.0 });
    let mark = words.mark.map(|mark| (mark, pos2(inner_left + ICON / 2.0, y + headline_height / 2.0)));
    let headline_at = pos2(inner_left + mark_room, y + (headline_height - headline.size().y) / 2.0);
    y += headline_height + SETTING_TEXT_GAP;
    let running = rows::small_galley(painter, &running(), room, Color32::PLACEHOLDER);
    let running_at = pos2(inner_left, y);
    y += running.size().y;
    let bar = shown.downloading.then(|| {
        y += SIGNED_IN_GAP;
        let rect = Rect::from_min_size(pos2(inner_left, y), vec2(room, PROGRESS_HEIGHT));
        y += PROGRESS_HEIGHT;
        (rect, shown.fraction)
    });
    let lines = (!words.lines.is_empty()).then(|| {
        y += SIGNED_IN_GAP;
        let galley = rows::small_galley(painter, &words.lines.join("\n"), room, Color32::PLACEHOLDER);
        let height = galley.size().y.min(VERSION_NOTES_MOST);
        let view = Rect::from_min_size(pos2(inner_left, y), vec2(room, height));
        y += height;
        Lines { most: (galley.size().y - height).max(0.0), galley, view }
    });
    let said = shown.said.as_deref().map(|said| {
        y += SETTING_TEXT_GAP;
        let galley = rows::small_galley(painter, said, room, Color32::PLACEHOLDER);
        let at = pos2(inner_left, y);
        y += galley.size().y;
        (galley, at)
    });
    let mut buttons = Vec::new();
    if !words.buttons.is_empty() {
        y += SIGNED_IN_GAP;
        let mut x = inner_left;
        for button in &words.buttons {
            let is_off = off(button, shown);
            let label = if is_off { WAITS } else { button.label };
            let rect = Rect::from_min_size(pos2(x, y), vec2(widgets::plain_width(painter, label, BUTTON_PAD).min(room), BUTTON_HEIGHT));
            x = rect.right() + BUTTON_GAP;
            buttons.push((rect, *button, is_off));
        }
        y += BUTTON_HEIGHT;
    }
    let rect = Rect::from_min_max(pos2(left, top), pos2(left + width, y + SIGNED_IN_PAD));
    let failed = words.mark == Some(Mark::Failed);
    Card { rect, mark, headline: (headline, headline_at), running: (running, running_at), bar, lines, said, buttons, failed }
}

/// Draws the card `card` in `ui`, its lines scrolled `scroll` points; gives what a press of a button asked for.
pub fn draw(ui: &mut Ui, card: &Card, scroll: f32, palette: Palette) -> Option<Asked> {
    let painter = ui.painter().clone();
    painter.rect_filled(card.rect, SIGNED_IN_RADIUS, palette.field);
    if let Some((mark, at)) = card.mark {
        let icon = if mark == Mark::Failed { Icon::CircleAlert } else { Icon::CircleCheck };
        draw_icon(&painter, at, icon, ICON, palette.on_glass);
    }
    painter.galley(card.headline.1, card.headline.0.clone(), palette.on_glass);
    painter.galley(card.running.1, card.running.0.clone(), palette.quiet_small);
    if let Some((rect, fraction)) = card.bar {
        crate::dialogs::progress::draw_bar(&painter, rect.min, rect.width(), fraction, palette);
    }
    if let Some(lines) = &card.lines {
        let ink = if card.failed { palette.danger_small } else { palette.quiet_small };
        let seen = painter.with_clip_rect(lines.view.intersect(painter.clip_rect()));
        seen.galley(pos2(lines.view.left(), lines.view.top() - scroll.clamp(0.0, lines.most)), lines.galley.clone(), ink);
    }
    if let Some((galley, at)) = &card.said {
        painter.galley(*at, galley.clone(), palette.danger_small);
    }
    let mut asked = None;
    for (at, (rect, button, is_off)) in card.buttons.iter().enumerate() {
        if *is_off {
            widgets::button_off(ui, *rect, WAITS, palette);
            continue;
        }
        let kind = if at == 0 { Kind::Main } else { Kind::Plain };
        if widgets::button(ui, *rect, button.label, kind, palette, button_id(at)) {
            asked = Asked::of(button.does);
        }
    }
    asked
}

#[cfg(test)]
pub(crate) mod tests {
    use std::cell::Cell;

    use super::*;

    thread_local! {
        /// How often this thread's stand-ins were asked to start a program and to open a page.
        static TRIED: Cell<(usize, usize)> = const { Cell::new((0, 0)) };
        /// What the last stand-in that starts was asked to start.
        static STARTED: std::cell::RefCell<Option<(std::path::PathBuf, Vec<OsString>)>> = const { std::cell::RefCell::new(None) };
        /// How often this thread asked to clear away what an update left (a test build clears nothing).
        static CLEANED: Cell<usize> = const { Cell::new(0) };
        /// How often this thread's stand-ins were asked to open a file.
        static FILES: Cell<usize> = const { Cell::new(0) };
    }

    /// Counts one asking to clear away what an update left, on this thread.
    pub(crate) fn count_clean_up() {
        CLEANED.with(|cleaned| cleaned.set(cleaned.get() + 1));
    }

    /// How often this thread asked to clear away what an update left so far.
    pub(crate) fn cleaned() -> usize {
        CLEANED.with(Cell::get)
    }

    /// The sentence of the stand-ins that refuse.
    pub(crate) const REFUSED: &str = "a test starts and opens nothing";

    /// Stand-ins that start and open nothing, count the asking, and say they refused.
    pub(crate) fn refused() -> Outside {
        Outside {
            start: |_, _| {
                TRIED.with(|tried| tried.set((tried.get().0 + 1, tried.get().1)));
                Err(REFUSED.to_owned())
            },
            open: |_| {
                TRIED.with(|tried| tried.set((tried.get().0, tried.get().1 + 1)));
                Err(REFUSED.to_owned())
            },
            file: |path| {
                FILES.with(|files| files.set(files.get() + 1));
                not_a_file(path)?;
                Err(REFUSED.to_owned())
            },
        }
    }

    /// Stand-ins that start and open nothing, count the asking, keep what was to be started, and say it worked.
    pub(crate) fn agreeing() -> Outside {
        Outside {
            start: |exe, args| {
                TRIED.with(|tried| tried.set((tried.get().0 + 1, tried.get().1)));
                STARTED.with(|started| *started.borrow_mut() = Some((exe.to_path_buf(), args.to_vec())));
                Ok(())
            },
            open: |_| {
                TRIED.with(|tried| tried.set((tried.get().0, tried.get().1 + 1)));
                Ok(())
            },
            file: |path| {
                FILES.with(|files| files.set(files.get() + 1));
                not_a_file(path)
            },
        }
    }

    /// What the core's `sys::open::file` says of a path that is not a file, in its words, before it would start
    /// anything; the stand-ins say it too, without calling it.
    fn not_a_file(path: &Path) -> Result<(), String> {
        if path.is_file() { Ok(()) } else { Err(format!("{} is not a file", path.display())) }
    }

    /// How often this thread's stand-ins were asked to open a file so far.
    pub(crate) fn files_opened() -> usize {
        FILES.with(Cell::get)
    }

    /// How often this thread's stand-ins were asked to start a program and to open a page so far.
    pub(crate) fn tried() -> (usize, usize) {
        TRIED.with(Cell::get)
    }

    /// What the last stand-in that agrees was asked to start, on this thread.
    pub(crate) fn started() -> Option<(std::path::PathBuf, Vec<OsString>)> {
        STARTED.with(|started| started.borrow().clone())
    }
}
