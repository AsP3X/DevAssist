//! What the window is started with: its command line, and the look it opens in.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use devassist_core::config::{BACKDROP_BY_TIME, BACKDROPS, Look, Settings, backdrop_at};

use crate::demo;
use crate::shell::Page;
use crate::theme::{Mode, TIME_ZONE_KEPT};

/// How the command line is written.
pub const USAGE: &str = "usage: devassist-gui [--config PATH] [--screenshot OUT.png] [--light|--dark] [--backdrop KEY] [--no-blur] [--no-sidebar] [--no-motion] [--page NAME] [--no-update-check] [--demo [--show NAME]]";
/// What `--bench` says when it is given without `--demo`, or with `--show` or `--screenshot`.
const BENCH_ALONE: &str = "--bench is for the demo alone: add --demo, without --show or --screenshot";
/// What `--bench` says when it is given with `--page`: its script plays on the Repositories page.
const BENCH_PAGE: &str = "--bench plays its script on the Repositories page: leave out --page";
/// What `--bench` says when it is given with `--no-sidebar`: its script goes to pages by their rows in the sidebar.
const BENCH_SIDEBAR: &str = "--bench clicks the pages in the sidebar: leave out --no-sidebar";

/// What the command line asks for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[expect(clippy::struct_excessive_bools, reason = "each bool is one on-or-off option of the command line, read as written")]
pub struct Launch {
    /// The settings file to read instead of the usual one.
    pub config: Option<PathBuf>,
    /// Where to save a picture of the window; the run ends once it is saved.
    pub screenshot: Option<PathBuf>,
    /// Light or dark, whatever the settings say.
    pub mode: Option<Mode>,
    /// The backdrop's key, whatever the settings say.
    pub backdrop: Option<String>,
    /// The backdrop is not blurred, whatever the settings say.
    pub no_blur: bool,
    /// The window opens with its sidebar hidden.
    pub sidebar_hidden: bool,
    /// Nothing in the window moves: every change is drawn at its end at once ([`Launch::motion`]).
    pub no_motion: bool,
    /// The window shows the drawing's twelve repositories instead of the real ones, reading no disk and no network.
    pub demo: bool,
    /// The page the window opens on (`--page`), instead of Repositories.
    pub page: Option<Page>,
    /// The overlay or screen the demo opens before anything is drawn (one of `demo::SHOWS`): for pictures of a dialog.
    pub show: Option<String>,
    /// Where the demo writes its frame log (`crate::bench`), playing its script, before it closes: a hidden option for
    /// measuring, with `--demo` alone only.
    pub bench: Option<PathBuf>,
    /// The window does not look for a newer version at this start, whatever the settings say (`--no-update-check`, as
    /// the terminal app takes it).
    pub no_update_check: bool,
}

/// Reads the command line `args`, without the program's own name.
///
/// # Errors
/// A sentence naming the first option that is unknown or lacks its value.
pub fn parse(args: impl Iterator<Item = String>) -> Result<Launch, String> {
    let mut launch = Launch::default();
    let mut args = args;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--config" => launch.config = Some(PathBuf::from(args.next().ok_or("--config needs a file name")?)),
            "--screenshot" => launch.screenshot = Some(PathBuf::from(args.next().ok_or("--screenshot needs a file name")?)),
            "--light" => launch.mode = Some(Mode::Light),
            "--dark" => launch.mode = Some(Mode::Dark),
            "--backdrop" => {
                launch.backdrop =
                    Some(args.next().ok_or_else(|| {
                        format!("--backdrop needs a key: {}, or {BACKDROP_BY_TIME} to follow the time of day", BACKDROPS.join(", "))
                    })?);
            }
            "--no-blur" => launch.no_blur = true,
            "--no-sidebar" => launch.sidebar_hidden = true,
            "--no-motion" => launch.no_motion = true,
            "--no-update-check" => launch.no_update_check = true,
            "--demo" => launch.demo = true,
            "--page" => launch.page = Some(page_named(&args.next().ok_or("--page needs the name of a page")?)?),
            "--show" => launch.show = Some(args.next().ok_or("--show needs the name of a dialog, menu or screen")?),
            "--bench" => launch.bench = Some(PathBuf::from(args.next().ok_or("--bench needs a file name")?)),
            flag if flag.starts_with('-') => return Err(format!("unknown option {flag}")),
            other => return Err(format!("unexpected argument {other}")),
        }
    }
    if launch.bench.is_some() && (!launch.demo || launch.show.is_some() || launch.screenshot.is_some()) {
        return Err(BENCH_ALONE.to_owned());
    }
    if launch.bench.is_some() && launch.page.is_some() {
        return Err(BENCH_PAGE.to_owned());
    }
    if launch.bench.is_some() && launch.sidebar_hidden {
        return Err(BENCH_SIDEBAR.to_owned());
    }
    if let Some(name) = &launch.show {
        if !launch.demo {
            return Err("--show is for the demo: add --demo".to_owned());
        }
        if !demo::is_show(name) {
            return Err(demo::show_error(name));
        }
    }
    Ok(launch)
}

/// The page `--page` names by `name` ([`Page::key`]).
///
/// # Errors
/// A sentence naming the pages there are, when `name` is none of them.
fn page_named(name: &str) -> Result<Page, String> {
    Page::from_key(name).ok_or_else(|| {
        let names: Vec<&str> = Page::ALL.iter().map(|page| page.key()).collect();
        format!("--page knows {}, not {name}", names.join(", "))
    })
}

impl Launch {
    /// The page the window opens on: the one `--page` names, else Repositories. A demo's overlay (`--show`) other than
    /// the progress dialog belongs to the table, so it opens on Repositories whatever `--page` says; the progress
    /// dialog and the window's own overlays (Settings) open over any page, and the drawing's runs that open no overlay
    /// (`running`, `progress-hidden`) show on any page.
    #[must_use]
    pub fn page(&self) -> Page {
        match self.show.as_deref() {
            Some(name)
                if self.demo && ![demo::PROGRESS, demo::PROGRESS_HIDDEN, demo::RUNNING].contains(&name) && !demo::PANEL_SHOWS.contains(&name) =>
            {
                Page::Repositories
            }
            _ => self.page.unwrap_or_default(),
        }
    }

    /// Whether things in the window move (see `motion`): not with `--no-motion`, and not in a `--screenshot` run,
    /// whose picture must be the same at every run.
    #[must_use]
    pub fn motion(&self) -> bool {
        !self.no_motion && self.screenshot.is_none()
    }
}

/// What the command line sets of the look, over whatever the settings say: `--light` or `--dark`, `--backdrop`,
/// `--no-blur`. A control of Settings that one of them sets is off, and says so.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Overrides {
    /// Light or dark (`--light`, `--dark`).
    pub mode: Option<Mode>,
    /// The backdrop's key (`--backdrop`).
    pub backdrop: Option<String>,
    /// The backdrop is not blurred (`--no-blur`).
    pub no_blur: bool,
}

impl Launch {
    /// What this command line sets of the look.
    #[must_use]
    pub fn overrides(&self) -> Overrides {
        Overrides { mode: self.mode, backdrop: self.backdrop.clone(), no_blur: self.no_blur }
    }
}

/// The hour of the day on the computer's clock, as the backdrop that follows the time needs it: the hour (0 to 23),
/// and how long until the next hour starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Clock {
    /// The hour, 0 to 23.
    pub hour: u32,
    /// How long until the next hour starts.
    pub to_next: Duration,
}

impl Clock {
    /// The clock at `since_epoch` (time since 1970), `offset` seconds ahead of UTC.
    #[must_use]
    pub fn at(since_epoch: Duration, offset: i64) -> Clock {
        let seconds = i64::try_from(since_epoch.as_secs()).unwrap_or(i64::MAX).saturating_add(offset).rem_euclid(SECONDS_A_DAY);
        let into_hour = seconds % SECONDS_AN_HOUR;
        let hour = u32::try_from(seconds / SECONDS_AN_HOUR).unwrap_or_default();
        let left = Duration::from_secs(u64::try_from(SECONDS_AN_HOUR - into_hour).unwrap_or_default());
        let to_next = left.saturating_sub(Duration::from_nanos(u64::from(since_epoch.subsec_nanos()))).max(Duration::from_millis(1));
        Clock { hour, to_next }
    }

    /// The clock now, on the computer's local time. The local offset is read at every call, so a change to or from
    /// summer time while the window runs is followed. Where it cannot be read, the hour is UTC's ([`local_offset`]).
    #[must_use]
    pub fn now() -> Clock {
        let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
        Clock::at(since, local_offset().unwrap_or(0))
    }
}

/// The computer's local clock for a window that runs: the time zone is read at most once every [`TIME_ZONE_KEPT`],
/// and again as soon as the hour changes (summer time starts and ends on the hour), so a change of the time zone is
/// still followed.
#[derive(Debug, Default)]
pub struct LocalTime {
    /// The time zone last read: when, the offset, and the hour it gave then.
    kept: Option<(Instant, i64, u32)>,
}

impl LocalTime {
    /// The clock now ([`Clock::now`]), the time zone read only when the kept one is too old.
    pub fn clock(&mut self) -> Clock {
        let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
        self.clock_at(Instant::now(), since, local_offset)
    }

    /// The clock at `since_epoch`, it being `now`; `read` reads the time zone when the kept one is too old or the hour
    /// has changed since it was read.
    pub fn clock_at(&mut self, now: Instant, since_epoch: Duration, read: impl FnOnce() -> Option<i64>) -> Clock {
        if let Some((read_at, offset, hour)) = self.kept {
            let clock = Clock::at(since_epoch, offset);
            if clock.hour == hour && now.saturating_duration_since(read_at) < TIME_ZONE_KEPT {
                return clock;
            }
        }
        let offset = read().unwrap_or(0);
        let clock = Clock::at(since_epoch, offset);
        self.kept = Some((now, offset, clock.hour));
        clock
    }
}

/// How many seconds the computer's local time is ahead of UTC now (behind, when negative). `None` where the `time`
/// crate cannot tell: on Unix in a program that runs several threads, as the window does; the hour is then UTC's.
#[must_use]
pub fn local_offset() -> Option<i64> {
    time::UtcOffset::current_local_offset().ok().map(|offset| i64::from(offset.whole_seconds()))
}

/// Seconds in an hour.
const SECONDS_AN_HOUR: i64 = 3_600;
/// Seconds in a day.
const SECONDS_A_DAY: i64 = 24 * SECONDS_AN_HOUR;

/// The look the window shows in a frame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shown {
    /// Light or dark.
    pub mode: Mode,
    /// The key of the backdrop picture: one of `BACKDROPS`, never `time`.
    pub backdrop: String,
    /// Whether the backdrop is blurred.
    pub blur: bool,
    /// Whether the backdrop follows the clock (the settings, or `--backdrop`, say `time`): the window then asks for a
    /// frame when the hour changes.
    pub by_time: bool,
}

/// The look the window shows: `look` (the settings' own, the default one when nothing is loaded), with what the
/// command line sets over it (`overrides`). `system_dark` is whether the computer asks for dark now, `hour` the hour
/// of its clock: a backdrop that follows the time is the picture for that hour (`config::backdrop_at`). A backdrop key
/// that names no backdrop gives the default backdrop.
#[must_use]
pub fn look(look: Option<&Look>, overrides: &Overrides, system_dark: bool, hour: u32) -> Shown {
    let fallback = Look::default();
    let look = look.unwrap_or(&fallback);
    let mode = overrides.mode.unwrap_or_else(|| Mode::of(look.theme, system_dark));
    let asked = overrides.backdrop.as_deref().unwrap_or(&look.backdrop);
    let by_time = asked == BACKDROP_BY_TIME;
    let backdrop = if by_time {
        backdrop_at(hour).to_owned()
    } else if BACKDROPS.contains(&asked) {
        asked.to_owned()
    } else {
        fallback.backdrop.clone()
    };
    Shown { mode, backdrop, blur: look.blur && !overrides.no_blur, by_time }
}

/// The look of `settings` (the default one when they could not be read) with `overrides` over it, at `clock`: the
/// window's look in its first frame, for each answer the computer may give (light, dark).
#[must_use]
pub fn first_looks(settings: &Result<Settings, String>, overrides: &Overrides, clock: Clock) -> [Shown; 2] {
    let read = settings.as_ref().ok().map(|settings| &settings.look);
    [look(read, overrides, false, clock.hour), look(read, overrides, true, clock.hour)]
}

#[cfg(test)]
mod tests {
    use devassist_core::config::Theme;

    use super::*;

    #[test]
    fn the_options_are_read() {
        let l = parse(["--screenshot", "a.png", "--dark", "--backdrop", "night", "--no-blur"].map(String::from).into_iter()).unwrap();
        assert_eq!(l.screenshot, Some(PathBuf::from("a.png")));
        assert_eq!((l.mode, l.backdrop.as_deref(), l.no_blur), (Some(Mode::Dark), Some("night"), true));
        assert_eq!(parse(["--screenshot".to_string()].into_iter()).unwrap_err(), "--screenshot needs a file name");
        assert_eq!(parse(["--frobnicate".to_string()].into_iter()).unwrap_err(), "unknown option --frobnicate");
    }

    #[test]
    fn the_other_options_are_read_too() {
        let l = parse(["--config", "c.toml", "--light", "--no-sidebar"].map(String::from).into_iter()).unwrap();
        assert_eq!((l.config, l.mode, l.sidebar_hidden, l.no_blur), (Some(PathBuf::from("c.toml")), Some(Mode::Light), true, false));
        assert!(parse(["--demo".to_string()].into_iter()).unwrap().demo);
        assert!(!l.demo);
        assert_eq!(parse(std::iter::empty()).unwrap(), Launch::default());
        assert_eq!(parse(["--config".to_string()].into_iter()).unwrap_err(), "--config needs a file name");
        let missing = parse(["--backdrop".to_string()].into_iter()).unwrap_err();
        assert!(missing.starts_with("--backdrop needs a key"), "{missing}");
        assert!(missing.contains(&format!("or {BACKDROP_BY_TIME} to follow the time of day")), "{missing} does not name the time");
        assert_eq!(parse(["stray".to_string()].into_iter()).unwrap_err(), "unexpected argument stray");
    }

    #[test]
    fn no_update_check_is_read_as_the_terminal_app_reads_it() {
        let args = |list: &[&str]| parse(list.iter().map(|arg| (*arg).to_owned())).unwrap();
        assert!(args(&["--no-update-check"]).no_update_check);
        assert!(!args(&[]).no_update_check);
        assert!(args(&["--config", "c.toml", "--no-update-check", "--dark"]).no_update_check);
        assert!(USAGE.contains("[--no-update-check]"));
    }

    #[test]
    fn no_motion_and_a_screenshot_each_stop_the_motion() {
        let args = |list: &[&str]| parse(list.iter().map(|arg| (*arg).to_owned())).unwrap();
        assert!(args(&["--no-motion"]).no_motion);
        assert!(!args(&[]).no_motion);
        assert!(args(&[]).motion());
        assert!(args(&["--demo"]).motion());
        assert!(!args(&["--no-motion"]).motion());
        assert!(!args(&["--screenshot", "a.png"]).motion());
        assert!(!args(&["--demo", "--no-motion", "--screenshot", "a.png"]).motion());
    }

    #[test]
    fn show_opens_a_known_overlay_in_the_demo_only() {
        let args = |list: &[&str]| parse(list.iter().map(|arg| (*arg).to_owned()));
        assert_eq!(args(&["--demo", "--show", "progress"]).unwrap().show.as_deref(), Some("progress"));
        assert_eq!(args(&["--show", "progress", "--demo"]).unwrap().show.as_deref(), Some("progress"));
        assert_eq!(args(&["--show", "progress"]).unwrap_err(), "--show is for the demo: add --demo");
        assert_eq!(args(&["--demo", "--show", "menu"]).unwrap().show.as_deref(), Some("menu"));
        assert_eq!(args(&["--demo", "--show", "forks"]).unwrap().show.as_deref(), Some("forks"));
        assert_eq!(args(&["--demo", "--show", "forks-fetching"]).unwrap().show.as_deref(), Some("forks-fetching"));
        assert_eq!(
            args(&["--demo", "--show", "drawer"]).unwrap_err(),
            "--show knows progress, progress-hidden, remove, group, menu, migrate, add, add-folder, import, move, push, forks, forks-fetching, running, settings, settings-broken, settings-github, settings-updating, settings-devassist, version-available, version-installing, version-installed, version-failed, palette, help, not drawer"
        );
        for name in ["settings-devassist", "version-available", "version-installing", "version-installed", "version-failed"] {
            assert_eq!(args(&["--demo", "--show", name]).unwrap().show.as_deref(), Some(name));
        }
        // The window's own overlays.
        assert_eq!(args(&["--demo", "--show", "settings"]).unwrap().show.as_deref(), Some("settings"));
        assert_eq!(args(&["--demo", "--show", "settings-broken"]).unwrap().show.as_deref(), Some("settings-broken"));
        assert_eq!(args(&["--show", "settings"]).unwrap_err(), "--show is for the demo: add --demo");
        assert_eq!(args(&["--demo", "--show"]).unwrap_err(), "--show needs the name of a dialog, menu or screen");
        assert_eq!(args(&["--demo"]).unwrap().show, None);
    }

    #[test]
    fn page_names_are_read_and_an_unknown_one_is_refused_with_the_list() {
        let args = |list: &[&str]| parse(list.iter().map(|arg| (*arg).to_owned()));
        for (name, page) in [("home", Page::Home), ("repositories", Page::Repositories), ("queue", Page::Queue), ("last-update", Page::LastUpdate)] {
            assert_eq!(args(&["--page", name]).unwrap().page, Some(page), "{name}");
            assert_eq!(args(&["--page", name]).unwrap().page(), page, "{name}: without --demo");
            assert_eq!(args(&["--demo", "--page", name]).unwrap().page(), page, "{name}: with --demo");
        }
        assert_eq!(args(&[]).unwrap().page(), Page::Repositories, "the window opens on Repositories");
        assert_eq!(args(&["--page", "settings"]).unwrap_err(), "--page knows home, repositories, queue, last-update, not settings");
        assert_eq!(args(&["--page", "Home"]).unwrap_err(), "--page knows home, repositories, queue, last-update, not Home");
        assert_eq!(args(&["--page"]).unwrap_err(), "--page needs the name of a page");
        assert!(USAGE.contains("[--page NAME]"));
        // A demo's progress dialog opens over the page given; every other overlay, and the forks, on Repositories.
        assert_eq!(args(&["--demo", "--page", "home", "--show", "progress"]).unwrap().page(), Page::Home);
        assert_eq!(args(&["--demo", "--page", "home", "--show", "running"]).unwrap().page(), Page::Home);
        assert_eq!(args(&["--demo", "--page", "queue", "--show", "running"]).unwrap().page(), Page::Queue);
        assert_eq!(args(&["--demo", "--page", "last-update", "--show", "progress-hidden"]).unwrap().page(), Page::LastUpdate);
        // Settings opens over the page given, as the progress dialog does.
        assert_eq!(args(&["--demo", "--page", "queue", "--show", "settings"]).unwrap().page(), Page::Queue);
        assert_eq!(args(&["--demo", "--page", "home", "--show", "settings-broken"]).unwrap().page(), Page::Home);
        assert_eq!(args(&["--demo", "--show", "settings"]).unwrap().page(), Page::Repositories);
        for show in ["menu", "remove", "forks", "forks-fetching"] {
            assert_eq!(args(&["--demo", "--page", "queue", "--show", show]).unwrap().page(), Page::Repositories, "{show}");
        }
    }

    #[test]
    fn bench_writes_a_frame_log_of_the_demo_alone() {
        let args = |list: &[&str]| parse(list.iter().map(|arg| (*arg).to_owned()));
        assert_eq!(args(&["--demo", "--bench", "log.txt"]).unwrap().bench, Some(PathBuf::from("log.txt")));
        assert_eq!(args(&["--bench", "log.txt", "--demo"]).unwrap().bench, Some(PathBuf::from("log.txt")));
        assert_eq!(args(&["--demo"]).unwrap().bench, None);
        assert_eq!(args(&["--bench", "log.txt"]).unwrap_err(), BENCH_ALONE);
        assert_eq!(args(&["--config", "c.toml", "--bench", "log.txt"]).unwrap_err(), BENCH_ALONE);
        assert_eq!(args(&["--demo", "--show", "menu", "--bench", "log.txt"]).unwrap_err(), BENCH_ALONE);
        assert_eq!(args(&["--demo", "--screenshot", "a.png", "--bench", "log.txt"]).unwrap_err(), BENCH_ALONE);
        assert_eq!(args(&["--demo", "--bench"]).unwrap_err(), "--bench needs a file name");
        // Its script clicks the sidebar's rows: the sidebar must be shown.
        assert_eq!(args(&["--demo", "--no-sidebar", "--bench", "log.txt"]).unwrap_err(), BENCH_SIDEBAR);
        assert_eq!(args(&["--demo", "--bench", "log.txt", "--no-sidebar"]).unwrap_err(), BENCH_SIDEBAR);
        assert!(args(&["--demo", "--no-sidebar"]).is_ok());
        // Its script plays on the Repositories page: another page is refused, with a sentence.
        assert_eq!(args(&["--demo", "--bench", "log.txt", "--page", "home"]).unwrap_err(), BENCH_PAGE);
        assert_eq!(args(&["--demo", "--page", "repositories", "--bench", "log.txt"]).unwrap_err(), BENCH_PAGE);
        // Hidden: the usage line does not name it.
        assert!(!USAGE.contains("--bench"));
    }

    /// The look as a tuple: mode, backdrop, blur.
    fn seen(shown: &Shown) -> (Mode, String, bool) {
        (shown.mode, shown.backdrop.clone(), shown.blur)
    }

    #[test]
    fn a_broken_or_missing_settings_file_gives_the_default_look() {
        let none = Overrides::default();
        let broken: Result<Settings, String> = Err("line 1: theme is light, dark or system".into());
        let [light, dark] = first_looks(&broken, &none, Clock::at(Duration::ZERO, 0));
        assert_eq!(seen(&light), (Mode::Light, "lake".to_string(), true));
        assert_eq!(seen(&dark), (Mode::Dark, "lake".to_string(), true));
        assert_eq!(seen(&look(None, &none, true, 3)), (Mode::Dark, "lake".to_string(), true));
    }

    #[test]
    fn the_settings_look_is_used_and_options_win_over_it() {
        let mut settings = Look { theme: Theme::Dark, backdrop: "golden".to_owned(), blur: false };
        assert_eq!(seen(&look(Some(&settings), &Overrides::default(), false, 12)), (Mode::Dark, "golden".to_owned(), false));
        let asked = Launch { mode: Some(Mode::Light), backdrop: Some("night".to_owned()), ..Launch::default() }.overrides();
        assert_eq!(seen(&look(Some(&settings), &asked, false, 12)), (Mode::Light, "night".to_owned(), false));
        let unknown = Overrides { backdrop: Some("moon".to_owned()), ..Overrides::default() };
        assert_eq!(look(Some(&settings), &unknown, false, 12).backdrop, "lake");
        // `--no-blur` turns a blurring look's blur off.
        settings.blur = true;
        let sharp = Overrides { no_blur: true, ..Overrides::default() };
        assert_eq!(seen(&look(Some(&settings), &sharp, true, 12)), (Mode::Dark, "golden".to_owned(), false));
        // System follows what the computer asks for now.
        settings.theme = Theme::System;
        assert_eq!(look(Some(&settings), &Overrides::default(), false, 12).mode, Mode::Light);
        assert_eq!(look(Some(&settings), &Overrides::default(), true, 12).mode, Mode::Dark);
    }

    #[test]
    fn a_backdrop_that_follows_the_time_is_the_clocks_picture_for_each_hour() {
        let by_time = Look { backdrop: BACKDROP_BY_TIME.to_owned(), ..Look::default() };
        for hour in 0..24 {
            let shown = look(Some(&by_time), &Overrides::default(), false, hour);
            assert_eq!((shown.backdrop.as_str(), shown.by_time), (backdrop_at(hour), true), "{hour}");
        }
        // `--backdrop time` follows it too; a picture named on the command line wins over `time` in the file.
        let asked = Overrides { backdrop: Some(BACKDROP_BY_TIME.to_owned()), ..Overrides::default() };
        assert_eq!(look(None, &asked, false, 20).backdrop, "dusk");
        let picture = Overrides { backdrop: Some("forest".to_owned()), ..Overrides::default() };
        let shown = look(Some(&by_time), &picture, false, 20);
        assert_eq!((shown.backdrop.as_str(), shown.by_time), ("forest", false));
        assert!(!look(None, &Overrides::default(), false, 20).by_time);
    }

    #[test]
    fn the_clock_now_is_on_the_computers_local_time() {
        // On Windows the local offset can always be read (on Unix with several threads it cannot: UTC then).
        let offset = local_offset();
        if cfg!(windows) {
            assert!(offset.is_some(), "the local offset could not be read on Windows");
        }
        let offset = offset.unwrap_or(0);
        assert!(offset.abs() <= 14 * 3_600, "an offset of {offset} seconds is no time zone");
        // The clock now is the clock at this moment with that offset (taken twice round the call, in case an hour
        // turns between them).
        let since = || std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap();
        let (before, now, after) = (Clock::at(since(), offset).hour, Clock::now().hour, Clock::at(since(), offset).hour);
        assert!(now == before || now == after, "the clock now says {now}, not {before} or {after}");
    }

    #[test]
    fn the_clock_gives_the_hour_and_the_wait_until_the_next() {
        let at = |seconds: u64| Clock::at(Duration::from_secs(seconds), 0);
        assert_eq!(at(0), Clock { hour: 0, to_next: Duration::from_secs(3_600) });
        assert_eq!(at(3_599), Clock { hour: 0, to_next: Duration::from_secs(1) });
        assert_eq!(at(13 * 3_600 + 600), Clock { hour: 13, to_next: Duration::from_mins(50) });
        assert_eq!(at(3 * 86_400 + 23 * 3_600).hour, 23);
        // Part of a second counts: the frame comes at the hour, not a moment after.
        assert_eq!(Clock::at(Duration::from_millis(1_500), 0).to_next, Duration::from_millis(3_598_500));
        // An offset ahead of UTC moves the hour, round the day.
        assert_eq!(Clock::at(Duration::from_hours(23), 2 * 3_600).hour, 1);
        assert_eq!(Clock::at(Duration::from_secs(3_600), -2 * 3_600).hour, 23);
    }

    #[test]
    fn the_time_zone_is_read_once_a_minute_and_again_when_the_hour_changes() {
        let start = Instant::now();
        let mut local = LocalTime::default();
        let mut reads = 0;
        let clock = |local: &mut LocalTime, after: Duration, since: Duration, reads: &mut usize| {
            local.clock_at(start + after, since, || {
                *reads += 1;
                Some(2 * 3_600)
            })
        };
        // 12:10 UTC, two hours ahead: 14 o'clock. The first ask reads it.
        let ten_past = Duration::from_mins(12 * 60 + 10);
        assert_eq!(clock(&mut local, Duration::ZERO, ten_past, &mut reads).hour, 14);
        assert_eq!(reads, 1);
        // Asked again and again within the minute: kept, not read.
        for second in 1..60 {
            let since = ten_past + Duration::from_secs(second);
            assert_eq!(clock(&mut local, Duration::from_secs(second), since, &mut reads).hour, 14);
        }
        assert_eq!(reads, 1, "the time zone was read more than once in a minute");
        // A minute on: read again.
        clock(&mut local, TIME_ZONE_KEPT, ten_past + TIME_ZONE_KEPT, &mut reads);
        assert_eq!(reads, 2);
        // The hour changes within the minute (summer time starts and ends on the hour): read again at once.
        let next_hour = Duration::from_hours(13);
        let after = TIME_ZONE_KEPT + Duration::from_secs(1);
        assert_eq!(clock(&mut local, after, next_hour, &mut reads).hour, 15);
        assert_eq!(reads, 3);
    }
}
