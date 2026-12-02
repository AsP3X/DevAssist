//! What the window is started with: its command line, and the look it opens in.

use std::path::PathBuf;

use devassist_core::config::{BACKDROPS, Look, Settings};

use crate::demo;
use crate::shell::Page;
use crate::theme::Mode;

/// How the command line is written.
pub const USAGE: &str = "usage: devassist-gui [--config PATH] [--screenshot OUT.png] [--light|--dark] [--backdrop KEY] [--no-blur] [--no-sidebar] [--no-motion] [--page NAME] [--demo [--show NAME]]";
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
            "--backdrop" => launch.backdrop = Some(args.next().ok_or_else(|| format!("--backdrop needs a key: {}", BACKDROPS.join(", ")))?),
            "--no-blur" => launch.no_blur = true,
            "--no-sidebar" => launch.sidebar_hidden = true,
            "--no-motion" => launch.no_motion = true,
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

/// The mode, backdrop key and blur the window opens in: the settings' look (the default one when they could
/// not be read), with what `launch` asks for over it. `system_dark` is whether the system asks for dark. A
/// backdrop key that names no backdrop gives the default backdrop.
#[must_use]
pub fn look(settings: Result<Settings, String>, launch: &Launch, system_dark: bool) -> (Mode, String, bool) {
    let look = settings.map_or_default(|settings| settings.look);
    let mode = launch.mode.unwrap_or_else(|| Mode::of(look.theme, system_dark));
    let backdrop = launch.backdrop.clone().unwrap_or(look.backdrop);
    let backdrop = if BACKDROPS.contains(&backdrop.as_str()) { backdrop } else { Look::default().backdrop };
    (mode, backdrop, look.blur && !launch.no_blur)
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
        assert!(parse(["--backdrop".to_string()].into_iter()).unwrap_err().starts_with("--backdrop needs a key"));
        assert_eq!(parse(["stray".to_string()].into_iter()).unwrap_err(), "unexpected argument stray");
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
            "--show knows progress, progress-hidden, remove, group, menu, migrate, add, add-folder, import, move, push, forks, forks-fetching, running, settings, settings-broken, not drawer"
        );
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

    #[test]
    fn a_broken_or_missing_settings_file_gives_the_default_look() {
        let none = Launch::default();
        assert_eq!(look(Err("line 1: theme is light, dark or system".into()), &none, false), (Mode::Light, "lake".to_string(), true));
        assert_eq!(look(Err("x".into()), &none, true), (Mode::Dark, "lake".to_string(), true));
    }

    #[test]
    fn the_settings_look_is_used_and_options_win_over_it() {
        let mut settings = Settings::for_folder(Vec::new(), PathBuf::from("devassist.toml"));
        settings.look = Look { theme: Theme::Dark, backdrop: "golden".to_owned(), blur: false };
        assert_eq!(look(Ok(settings.clone()), &Launch::default(), false), (Mode::Dark, "golden".to_owned(), false));
        let asked = Launch { mode: Some(Mode::Light), backdrop: Some("night".to_owned()), ..Launch::default() };
        assert_eq!(look(Ok(settings.clone()), &asked, false), (Mode::Light, "night".to_owned(), false));
        let unknown = Launch { backdrop: Some("moon".to_owned()), ..Launch::default() };
        assert_eq!(look(Ok(settings.clone()), &unknown, false).1, "lake");
        // `--no-blur` turns a blurring look's blur off.
        settings.look.blur = true;
        let sharp = Launch { no_blur: true, ..Launch::default() };
        assert_eq!(look(Ok(settings), &sharp, true), (Mode::Dark, "golden".to_owned(), false));
    }
}
