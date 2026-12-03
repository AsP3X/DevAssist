//! The window: opened as Quill opens its own, and at each frame the glass baked and the shell drawn over it.

use std::time::Instant;

use devassist_core::config::{self, Settings};
use devassist_core::repos::state::Repos;
use devassist_glass::gpu;
use egui::{Color32, LayerId, Mesh, vec2};

use crate::assets;
use crate::baker::{Baker, Scene, Sheet};
use crate::bench;
use crate::demo;
use crate::dialogs::{self, Dialogs};
use crate::forks_screen;
use crate::home_screen;
use crate::last_screen;
use crate::launch::{self, Launch};
use crate::motion;
use crate::overlay;
use crate::panels::{self, Category, Panel, Panels};
use crate::queue_screen;
use crate::repos_screen::{self, Screen};
use crate::repos_view::Status;
use crate::screenshot;
use crate::session::Session;
use crate::shell::{self, Page, Shown};
use crate::swap::{Swap, Way};
use crate::theme::{self, ARRIVE_SLIDE, Mode, NOTICE_TIME, RESIZE_SETTLE, Surface};
use crate::widgets;

/// The window's first title, and the app's name to the system: the shell's [`shell::APP_TITLE`].
const TITLE: &str = shell::APP_TITLE;
/// The app's id to the system (Wayland and the like).
const APP_ID: &str = "dev.devassist.desktop";

/// The settings the window opens with: the demo's own for `--demo`, which reads no file (so the default look);
/// else the file `--config` names, else the ones a start of the terminal app without options reads (taking over
/// settings from older versions).
///
/// # Errors
/// A sentence saying why the settings file could not be read.
pub fn load_settings(launch: &Launch) -> Result<Settings, String> {
    if launch.demo {
        return Ok(demo::settings());
    }
    match &launch.config {
        Some(path) => config::load(path),
        None => config::load_default(),
    }
}

/// The line to tell the user when `settings` could not be read, the window then opening in the default look;
/// `None` when they were read.
#[must_use]
pub fn settings_warning(settings: &Result<Settings, String>) -> Option<String> {
    settings.as_ref().err().map(|e| format!("devassist-gui: {e}; opening with the default look"))
}

/// What the window says in its status bar when `settings` could not be read, in words for a person; `None` when
/// they were read. The console has its own line ([`settings_warning`]).
#[must_use]
pub fn window_warning(settings: &Result<Settings, String>) -> Option<String> {
    settings.as_ref().err().map(|e| format!("The settings could not be read, so the window opens in the default look: {e}"))
}

/// What the status bar says instead of the screen's own words: the settings warning `notice`, while less than
/// [`NOTICE_TIME`] has passed since the window opened (`elapsed`), as an error.
#[must_use]
pub fn notice_status(notice: Option<&str>, elapsed: std::time::Duration) -> Option<Status> {
    notice.filter(|_| elapsed < NOTICE_TIME).map(|text| Status { text: text.to_owned(), error: true, ..Status::default() })
}

/// The settings warning `notice`, kept until the settings are read and live ("Read it again" in Settings); a demo,
/// which reads no settings, keeps it too.
#[must_use]
pub fn notice_kept(notice: Option<String>, session: &Session) -> Option<String> {
    notice.filter(|_| !matches!(session, Session::Live(_)))
}

/// The look of this frame: the settings of `session` (the default look while nothing is loaded), with `overrides` (the
/// command line's) over them, the computer's theme as `ctx` hears it now (it may change at any time, at sunset say), and
/// the hour of `clock`. Worked out at every frame, so a setting changed in Settings, a settings file read again or a
/// change of the computer's theme shows in the next frame, through one bake. `clock` is asked only while the backdrop
/// follows the time; it then asks for one frame when the hour changes, and for no other.
pub(crate) fn look_now(
    ctx: &egui::Context,
    session: &Session,
    overrides: &launch::Overrides,
    clock: impl FnOnce() -> launch::Clock,
) -> launch::Shown {
    let system_dark = ctx.system_theme() == Some(egui::Theme::Dark);
    let look = session.repos().map(Repos::look);
    // The hour matters only to a backdrop that follows the time: no clock is read for any other.
    let shown = launch::look(look, overrides, system_dark, 0);
    if !shown.by_time {
        return shown;
    }
    let clock = clock();
    ctx.request_repaint_after(clock.to_next);
    launch::look(look, overrides, system_dark, clock.hour)
}

/// The title the window shows for `session`: the settings' title (`Repos::title`, `DevAssist` unless the person chose
/// another), or `DevAssist` while nothing is loaded.
#[must_use]
pub(crate) fn window_title(session: &Session) -> &str {
    session.repos().map_or(shell::APP_TITLE, |repos| repos.title.as_str())
}

/// The command that gives the system's window the title `now`, when it is not `shown` (the title it has), which then
/// becomes `now`; nothing when it is the same, so the title is sent only when it changes.
pub(crate) fn title_change(shown: &mut String, now: &str) -> Option<egui::ViewportCommand> {
    (shown != now).then(|| {
        now.clone_into(shown);
        egui::ViewportCommand::Title(now.to_owned())
    })
}

/// Whether the built-in files are usable ([`assets::check`]): known already, or being found out on a thread.
pub enum Checked {
    /// The answer.
    Now(Result<(), String>),
    /// The thread that is finding it out.
    Later(std::thread::JoinHandle<Result<(), String>>),
}

impl Checked {
    /// The answer, waited for if it is not there yet; a thread that panicked found nothing out, so the files are
    /// checked here.
    fn answer(self) -> Result<(), String> {
        match self {
            Checked::Now(answer) => answer,
            Checked::Later(thread) => thread.join().unwrap_or_else(|_| assets::check()),
        }
    }
}

/// The sentence for built-in files that are not usable, `why` being [`assets::check`]'s message.
fn unusable(why: &str) -> String {
    format!("DevAssist's built-in files are not usable: {why}")
}

/// Opens the window for `launch`, in the look of `settings` (from [`load_settings`]), and runs it until it is
/// closed. `checked` is asked once the window is made and before it shows anything: with built-in files that are
/// not usable no window is shown.
///
/// # Errors
/// A sentence saying why the window could not be opened.
pub fn run(launch: Launch, settings: Result<Settings, String>, checked: Checked) -> Result<(), String> {
    let mut viewport = egui::ViewportBuilder::default()
        .with_title(TITLE)
        .with_app_id(APP_ID)
        .with_inner_size(theme::WINDOW)
        .with_min_inner_size(theme::MIN_WINDOW)
        .with_icon(assets::window_icon());
    if cfg!(target_os = "macos") {
        // The top row is the title bar, with the window buttons inset at its start.
        viewport = viewport.with_fullsize_content_view(true).with_titlebar_shown(false).with_title_shown(false);
    } else {
        // The top row is the title bar: the system's own frame is left off, the row has the three window
        // buttons and moves the window (`shell::draw`), and the window's edges resize it (`resize_edges`).
        viewport = viewport.with_decorations(false);
    }
    if launch.screenshot.is_some() {
        // A run that only takes a picture keeps its window under every other window and out of the way.
        viewport = viewport.with_window_level(egui::WindowLevel::AlwaysOnBottom).with_active(false);
    }
    let options = eframe::NativeOptions { viewport, renderer: eframe::Renderer::Wgpu, ..Default::default() };
    // The backdrops the window can open on are decoded while the window is made.
    let [light, dark] = launch::first_looks(&settings, &launch.overrides(), launch::Clock::now());
    let baker = Baker::decoding(&[light.backdrop.as_str(), dark.backdrop.as_str()]);
    bench::mark("the backdrops' decoding is started");
    // What the check said, when it is why no window opened: eframe's own error would wrap the sentence in its words.
    let failed = std::sync::Arc::new(std::sync::Mutex::new(None));
    let slot = std::sync::Arc::clone(&failed);
    let opened = eframe::run_native(
        TITLE,
        options,
        Box::new(move |cc| {
            bench::mark("eframe has made the window and the GPU device");
            if let Err(why) = checked.answer() {
                let sentence = unusable(&why);
                *slot.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(sentence.clone());
                return Err(sentence.into());
            }
            bench::mark("the built-in files are checked");
            Ok(Box::new(App::new(cc, &launch, settings, baker)))
        }),
    );
    let failed = failed.lock().unwrap_or_else(std::sync::PoisonError::into_inner).take();
    match (failed, opened) {
        (Some(sentence), _) => Err(sentence),
        (None, opened) => opened.map_err(|e| format!("DevAssist couldn't open its window: {e}")),
    }
}

/// The open window.
pub struct App {
    /// The glass's pictures.
    baker: Baker,
    /// The mode egui's own visuals were last set for.
    visuals: Option<Mode>,
    /// The picture to take, in a `--screenshot` run.
    shot: Option<screenshot::Job>,
    /// When the window opened; the baker's clock counts from here.
    start: Instant,
    /// The repositories, loaded and kept current.
    session: Session,
    /// The page the sidebar has chosen and what its screens keep.
    pages: Pages,
    /// What the dialogs keep between frames.
    dialogs: Dialogs,
    /// The settings warning, said in the status bar for the first [`NOTICE_TIME`]: a window started without a
    /// console has nowhere else to say it.
    notice: Option<String>,
    /// A picture of the demo's Add dialog with the keyboard in its folder field (`--show add-folder`): the focus
    /// goes there once the dialog is open.
    folder_focus: bool,
    /// The frame log of a demo started with `--bench`.
    bench: Option<bench::Log>,
    /// The title the system's window has now ([`title_change`]).
    window_title: String,
    /// The computer's clock, for a backdrop that follows the time; it keeps the time zone a while.
    local_time: launch::LocalTime,
}

impl App {
    /// The window's state, with the faces installed and the window's GPU lent to the glass.
    fn new(cc: &eframe::CreationContext<'_>, launch: &Launch, settings: Result<Settings, String>, baker: Baker) -> App {
        assets::install_fonts(&cc.egui_ctx);
        bench::mark("the faces are installed");
        motion::set_on(&cc.egui_ctx, launch.motion());
        // The glass shader runs on the same GPU device the window is drawn with.
        if let Some(state) = &cc.wgpu_render_state {
            gpu::install(state.device.clone(), state.queue.clone());
        }
        let notice = window_warning(&settings);
        let session = Session::start(settings, launch);
        bench::mark("the session is started");
        // The updater: the core's own in a window that is looked at (it may look quietly now), held otherwise.
        let mut panels = Panels::for_launch(launch);
        panels.start_update(launch, &session);
        App {
            baker,
            visuals: None,
            shot: launch.screenshot.clone().map(screenshot::Job::new),
            start: Instant::now(),
            session,
            pages: Pages { page: launch.page(), sidebar_shown: !launch.sidebar_hidden, panels, ..Pages::default() },
            dialogs: Dialogs::default(),
            notice,
            folder_focus: launch.demo && launch.show.as_deref() == Some(demo::ADD_FOLDER),
            bench: launch.bench.clone().filter(|_| launch.demo).map(bench::Log::new),
            window_title: TITLE.to_owned(),
            local_time: launch::LocalTime::default(),
        }
    }
}

impl eframe::App for App {
    /// With `--bench`: the frame's start, and the script's input that is due.
    fn raw_input_hook(&mut self, ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        let Some(log) = self.bench.as_mut() else { return };
        let size = raw_input.screen_rect.map_or_else(|| ctx.content_rect().size(), |rect| rect.size());
        let forks = self.session.repos().is_some_and(|repos| repos.forks.is_some());
        let layout = shell::layout(size, self.pages.sidebar_shown, forks || repos_screen::has_toolbar(&self.session));
        // The lines in outline: where a row is needs no whole line.
        let (outlined, none) = (self.session.repos().map(crate::repos_view::outlined), Vec::<crate::repos_view::Line>::new());
        let lines: &dyn crate::repos_view::Lines = match &outlined {
            Some(outlined) => outlined,
            None => &none,
        };
        let places = bench::Places { panel: layout.panel, back: layout.toggle, sidebar: layout.sidebar, lines, scroll: self.pages.screen.scroll() };
        log.input(ctx, raw_input, &places, self.session.playing());
    }

    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // What the core's workers sent is taken in once a frame, and the next frame is asked for in time; so is what the
        // updater's threads sent (a download asks for frames while it runs, a look never keeps the window awake).
        let (changed, soon) = self.pages.panels.tick_version();
        let next = self.session.tick();
        ctx.request_repaint_after(soon.map_or(next, |soon| soon.min(next)));
        if changed {
            ctx.request_repaint();
        }
        if let Some(code) = self.shot.as_mut().and_then(|job| job.frame(ctx)) {
            // The picture is the whole job. The repositories are closed first (running git is asked to stop), then
            // the process leaves at once.
            self.session.close();
            std::process::exit(code);
        }
    }

    /// Once, as the window closes, however it was asked to (its own close button, the system's, a signal): stops
    /// the git the core started.
    fn on_exit(&mut self) {
        // A value typed in Settings and not saved yet: saved when it is right, dropped when it is not.
        self.pages.panels.settle_now(&mut self.session);
        // The updater hears that the window closes, so no update starts moving files from now on; one already moving
        // them is let finish (a few seconds at most): ended half way, it could leave no program to start.
        if !self.pages.panels.wait_for_swap() {
            log::warn!("an update was still moving files into place as the window closed");
        }
        self.session.close();
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        resize_edges(&ctx);
        // The system's window title follows the settings' title, sent only when it changes.
        if let Some(command) = title_change(&mut self.window_title, window_title(&self.session)) {
            ctx.send_viewport_cmd(command);
        }
        let local_time = &mut self.local_time;
        let shown = look_now(&ctx, &self.session, self.pages.panels.overrides(), || local_time.clock());
        let mode = shown.mode;
        pin_visuals(&ctx, mode, &mut self.visuals);

        let size = ctx.content_rect().size();
        // A dialog of the table is on the Repositories screen: one the core's workers opened brings its page back. The
        // progress dialog stays over the page it opened on.
        self.pages.page = dialogs::page_for(self.session.repos(), self.pages.page);
        let painter = ctx.layer_painter(LayerId::background());
        // The screen's glass is placed before the bake, so it is baked where the screen draws over it.
        let planned = self.pages.plan(&painter, size, &self.session);
        // The dialog or the menu the core's mode asks for, on any screen: opened now when the core's workers asked for
        // it. The menu stands under the row's button the screen placed in the last frame.
        let dialog = dialogs::before(&ctx, self.session.repos(), self.pages.menu_anchor(), &mut self.dialogs);
        // The window's own overlay (Settings, Go to a tool or Help), opened now by its key; never beside a dialog of the
        // core's.
        let panel = panels::before(&ctx, &self.session, &mut self.pages.panels, self.pages.page);
        let mut wants = planned.wants();
        for want in dialog.iter().flat_map(dialogs::Plan::wants).chain(panel.iter().flat_map(panels::Plan::wants)) {
            wants.add(want);
        }
        let scene = Scene { size: size.into(), pixels_per_point: ctx.pixels_per_point(), mode, backdrop: shown.backdrop.clone(), blur: shown.blur };
        // The wallpaper first, stretched over the window, then each glass pane; each shows only its own part of
        // its texture (`uv`), or the backdrop behind a pane would sit shifted against the wallpaper. A dialog's or a
        // menu's pane is not painted here, under the screen, but on its overlay, over the scrim (`overlay::glass`).
        let drawn = self.baker.frame(&ctx, &scene, wants.as_slice(), self.start.elapsed());
        for drawn in drawn.iter().filter(|drawn| !overlay::is_overlay_pane(drawn.id)) {
            let mut mesh = Mesh::with_texture(drawn.texture);
            mesh.add_rect_with_uv(drawn.rect, drawn.uv, Color32::WHITE);
            painter.add(mesh);
        }
        if self.baker.waiting() {
            ctx.request_repaint_after(RESIZE_SETTLE);
        }

        // The frosted panel is no picture: the screen paints it from the sheet, which costs nothing to move.
        let sheet = self.baker.sheet(Surface::Panel);
        let notice = notice_status(self.notice.as_deref(), self.start.elapsed());
        egui::CentralPanel::default().frame(egui::Frame::new()).show(ui, |ui| {
            self.pages.draw(ui, &planned, &mut self.session, sheet.as_ref(), mode, notice);
        });
        // Over everything but the window's own top row: the window's panel or the dialog, also one the screen asked for
        // in this frame. The dialogs' end fades out what went from the overlay, so they come last.
        let page = self.pages.page;
        let asked = panels::after(&ctx, panel, &mut self.session, (&drawn, &shown), &mut self.pages.panels, page);
        apply(asked, &mut self.session, &mut self.pages.page, &mut self.pages.panels);
        // A settings file read again without its mistake ("Read it again") ends the warning about it.
        self.notice = notice_kept(self.notice.take(), &self.session);
        dialogs::after(&ctx, dialog, self.session.repos_mut(), &drawn, mode, &mut self.dialogs);
        if self.folder_focus && dialogs::focus_add_folder(&ctx, self.session.repos()) {
            self.folder_focus = false;
        }
        if let Some(log) = self.bench.as_mut() {
            log.end(&ctx, self.baker.baked(), frame.info().cpu_usage);
        }
    }
}

/// The page the sidebar has chosen and what its screens keep between frames: the Repositories screen, or the forks
/// of a repository in its place while the core has them open; Home, the queue and the last update.
pub(crate) struct Pages {
    /// The page the sidebar has chosen.
    pub(crate) page: Page,
    /// Whether the sidebar is shown.
    pub(crate) sidebar_shown: bool,
    /// What the Repositories screen keeps between frames.
    screen: Screen,
    /// What the forks screen keeps between frames.
    forks: forks_screen::Screen,
    /// The swap of the screens in the screen's place (the table and the forks, the pages the sidebar chooses): the page
    /// that went and the page that comes.
    swap: Swap<On>,
    /// The window's own overlays (Settings, Go to a tool and Help), which their keys and the sidebar's foot rows open.
    pub(crate) panels: Panels,
}

impl Default for Pages {
    /// As the window starts: on the Repositories page, the sidebar shown.
    fn default() -> Pages {
        Pages {
            page: Page::default(),
            sidebar_shown: true,
            screen: Screen::default(),
            forks: forks_screen::Screen::default(),
            swap: Swap::default(),
            panels: Panels::default(),
        }
    }
}

/// What a frame's screen draws, decided before the bake: the page, the layout, the plan of its screen (the
/// Repositories screen's controls, the forks', Home's, the queue's or the last update's: one at most), and the
/// shell's title and status words for the forks.
pub(crate) struct Planned {
    page: Page,
    layout: shell::Layout,
    plan: Option<repos_screen::Plan>,
    forks: Option<forks_screen::Plan>,
    home: Option<home_screen::Plan>,
    queue: Option<queue_screen::Plan>,
    last: Option<last_screen::Plan>,
    title: Option<String>,
    status: Option<Status>,
}

impl Planned {
    /// The glass panes of the shell and the screen.
    pub(crate) fn wants(&self) -> shell::Wants {
        let mut wants = shell::wants(&self.layout);
        if let Some(plan) = &self.plan {
            plan.add_wants(&mut wants);
        }
        if let Some(forks) = &self.forks {
            forks.add_wants(&mut wants);
        }
        if let Some(home) = &self.home {
            home.add_wants(&mut wants);
        }
        wants
    }

    /// The forks' plan, while they show.
    #[cfg(test)]
    pub(crate) fn forks(&self) -> Option<&forks_screen::Plan> {
        self.forks.as_ref()
    }
}

impl Pages {
    /// What the chosen page draws in a window of `size`, measured with `painter`'s faces: the forks of a repository
    /// while the core has them open and the page is Repositories, else the Repositories screen there; Home, the queue
    /// or the last update on theirs.
    pub(crate) fn plan(&self, painter: &egui::Painter, size: egui::Vec2, session: &Session) -> Planned {
        let page = self.page;
        let on_repositories = page == Page::Repositories;
        let view = session.repos().and_then(|repos| repos.forks.as_ref()).filter(|_| on_repositories);
        // The forks have their toolbar always; the table when there are repositories to filter, sort and tick.
        let toolbar = view.is_some() || (on_repositories && repos_screen::has_toolbar(session));
        let layout = shell::layout(size, self.sidebar_shown, toolbar);
        let plan = if on_repositories { repos_screen::plan(painter, &layout, session) } else { None };
        let repos = view.and(session.repos());
        let forks = view.map(|view| forks_screen::plan(view, &layout, painter));
        Planned {
            page,
            plan,
            // As the forks' plan shows it: cut when the top row's controls need the room.
            title: forks.as_ref().map(|forks| forks.title().to_owned()),
            forks,
            home: (page == Page::Home).then(|| home_screen::plan_with_field(painter, &layout, session)),
            queue: (page == Page::Queue).then(|| queue_screen::plan(&layout, session)),
            last: (page == Page::LastUpdate).then(|| last_screen::plan(painter, &layout, session)),
            status: repos.and_then(forks_screen::status),
            layout,
        }
    }

    /// Where the menu stands: a fork's menu at the point of the right click that opened it on the forks screen; else
    /// the "…" of the row the Repositories screen opened its menu on, in the last frame, and what it stands at (that
    /// button, or the point of the right click that opened it).
    pub(crate) fn menu_anchor(&self) -> Option<(egui::Rect, crate::menu::Anchor)> {
        forks_screen::menu_anchor(&self.forks).or_else(|| repos_screen::menu_anchor(&self.screen))
    }

    /// What the forks screen keeps, for the tests.
    #[cfg(test)]
    pub(crate) fn forks_screen(&self) -> &forks_screen::Screen {
        &self.forks
    }

    /// What the Repositories screen keeps, for the tests.
    #[cfg(test)]
    pub(crate) fn repos_screen(&self) -> &Screen {
        &self.screen
    }

    /// Draws the shell and the screen `planned` (this frame's [`Pages::plan`]) on `ui` and does what their presses
    /// ask of `session`; `notice` stands in the status bar over the screen's words while it is given.
    pub(crate) fn draw(
        &mut self,
        ui: &mut egui::Ui,
        planned: &Planned,
        session: &mut Session,
        sheet: Option<&Sheet>,
        mode: Mode,
        notice: Option<Status>,
    ) {
        let ctx = ui.ctx().clone();
        let status = notice.or_else(|| planned.status.clone()).or_else(|| repos_screen::status(session));
        // The queue's badge counts the whole list: what runs, with or without a job, and what waits.
        let listed = session.repos().map_or(0, Repos::running_len);
        let news = self.panels.version_notice();
        let shown = Shown {
            mode,
            listed,
            status: status.as_ref(),
            back: planned.title.as_deref(),
            news: news.as_deref(),
            title: session.repos().map(|repos| repos.title.as_str()),
        };
        let pressed = shell::draw(ui, &planned.layout, &mut self.sidebar_shown, &mut self.page, shown);
        let back = pressed.back;
        let foot = match pressed.foot {
            Some(shell::Foot::Settings) => Some(self.panels.settings()),
            Some(shell::Foot::Palette) => Some(Panel::Palette),
            Some(shell::Foot::Help) => Some(Panel::Help),
            None => None,
        };
        if let Some(panel) = foot {
            apply(vec![shell::Command::Open(panel)], session, &mut self.page, &mut self.panels);
        }
        if pressed.news {
            apply(vec![shell::Command::Open(Panel::Settings(Category::DevAssist))], session, &mut self.page, &mut self.panels);
        }
        // Under an open overlay the screen has no keyboard and takes no press.
        let keys = !overlay::is_open(&ctx);
        // The page that comes in another's place (all the screen draws: its actions in the top row, its toolbar, its
        // panel) swaps with it as a pair (`swap`): the forks come from the right as the table's ghost leaves to the
        // left, the table back from the left as the forks' leave to the right; a page chosen lower in the sidebar comes
        // from below as the one before leaves upward, one higher from above. The forks of one repository after
        // another's come as a thing that arrives does, a little from the right. The top row's title is the shell's: it
        // changes at once, as for the forks. Its glass is whole at once.
        let key = match &planned.forks {
            Some(_) => On::Forks(session.repos().and_then(|repos| repos.forks.as_ref()).map_or_default(|view| view.repo.clone())),
            None => On::of(planned.page),
        };
        let came = widgets::came(&ctx, screen_arrival(), key.clone());
        let swap = came.as_ref().and_then(|(since, from)| way(from, &key).map(|way| (*since, way)));
        let page = self.swap.page(&ctx, &key, swap).unwrap_or_else(|| match (&came, &key) {
            (Some((since, _)), On::Forks(_)) => widgets::arrive(&ctx, screen_arrival().with(*since), vec2(ARRIVE_SLIDE, 0.0)),
            _ => widgets::Arrival::WHOLE,
        });
        let layer = ui.layer_id();
        // What comes stays inside the glass it is drawn on: the top row's and the toolbar's capsules, the panel, and
        // the top row's room for the actions (the main button is a fill, no glass).
        let mut rooms: Vec<egui::Rect> = planned.wants().as_slice().iter().map(|want| want.rect).collect();
        rooms.extend([planned.layout.panel, planned.layout.actions]);
        let area = planned.layout.actions.union(planned.layout.toolbar).union(planned.layout.panel);
        let how = widgets::Arriving { area, arrival: page, keep: motion::on(&ctx) };
        let ((), kept) = widgets::arriving_in(&ctx, layer, how, &rooms, || self.draw_screen(ui, planned, session, sheet, mode, (back, keys)));
        self.swap.after(&ctx, layer, (&key, page), kept, area);
        // Closed, the forks leave nothing behind: the next forks opened start at the top, their highlight followed, and
        // their filter has no keyboard.
        if !session.repos().is_some_and(forks_screen::shown) {
            self.forks = forks_screen::Screen::default();
            forks_screen::leave(&ctx);
        }
    }

    /// Draws the screen of `planned` under the shell and does what its presses ask of `session`; `back` is whether the
    /// shell's button back was pressed, `keys` whether the screen has the keyboard and takes presses.
    fn draw_screen(
        &mut self,
        ui: &mut egui::Ui,
        planned: &Planned,
        session: &mut Session,
        sheet: Option<&Sheet>,
        mode: Mode,
        (back, keys): (bool, bool),
    ) {
        let ctx = ui.ctx().clone();
        if let Some(forks_plan) = &planned.forks {
            // The table's filter does not keep the keyboard under the forks, nor get it back after them.
            repos_screen::leave(&ctx, &mut self.screen);
            let asked = forks_screen::show(ui, &planned.layout, forks_plan, sheet, mode, &mut self.forks, keys);
            if let Some(repos) = session.repos_mut() {
                forks_screen::apply_all(if back { vec![forks_screen::Command::Back] } else { asked }, repos);
                forks_screen::keep_menu(&mut self.forks, repos);
                if repos.forks.is_some() {
                    forks_screen::status_bar(ui, &planned.layout, repos, keys);
                }
            }
        } else if planned.page == Page::Repositories {
            // The table and the forks hear `l` and a click on the status bar themselves.
            repos_screen::show(ui, &planned.layout, planned.plan.as_ref(), session, sheet, mode, &mut self.screen, keys);
        } else {
            let layout = &planned.layout;
            let asked = if let Some(plan) = &planned.home {
                home_screen::show(ui, layout, plan, session, sheet, mode, keys)
            } else if let Some(plan) = &planned.queue {
                queue_screen::show(ui, layout, plan, session, sheet, mode, keys)
            } else if let Some(plan) = &planned.last {
                last_screen::show(ui, layout, plan, session, sheet, mode, keys)
            } else {
                // Every page but Repositories has its plan: this is never reached.
                Vec::new()
            };
            apply(asked, session, &mut self.page, &mut self.panels);
        }
    }
}

/// egui's own visuals in the window's `mode`: its defaults for that mode, with no fill on its panels (the baked
/// pictures are the window's background, which they must not cover) and a text caret that does not blink (a blinking
/// caret asks for a frame every half second: a focused field at rest would never let the window rest).
#[must_use]
pub(crate) fn window_visuals(mode: Mode) -> egui::Visuals {
    let mut visuals = if mode == Mode::Dark { egui::Visuals::dark() } else { egui::Visuals::light() };
    visuals.panel_fill = Color32::TRANSPARENT;
    visuals.text_cursor.blink = false;
    visuals
}

/// Pins egui to the window's `mode` when it is not `pinned` to it yet: egui follows the system's theme by default;
/// pinned to the window's mode, its own defaults match what the window draws, whatever the system does. The theme is
/// pinned first, as the visuals ([`window_visuals`]) are set for it.
pub(crate) fn pin_visuals(ctx: &egui::Context, mode: Mode, pinned: &mut Option<Mode>) {
    if *pinned != Some(mode) {
        *pinned = Some(mode);
        ctx.set_theme(if mode == Mode::Dark { egui::Theme::Dark } else { egui::Theme::Light });
        ctx.set_visuals(window_visuals(mode));
    }
}

/// Does what `commands` (from a screen that shares [`shell::Command`]) ask, in order: goes to a page (`page`), or opens or
/// closes one of the window's own overlays (`panels`), also when the settings could not be read and nothing is loaded;
/// or asks `session`'s repositories to stop all their work, to show their hidden run, or to show it on one of its
/// tasks; to pick a task of the run (by its place, or the one above or below), to scroll the picked task's output, or to
/// know how many lines of it a page shows. None of them while a dialog is open: what comes after one that opened a
/// dialog is no longer the screen's, and no panel opens over a dialog.
fn apply(commands: Vec<shell::Command>, session: &mut Session, page: &mut Page, panels: &mut Panels) {
    for command in commands {
        if session.repos().is_some_and(|repos| dialogs::which(repos).is_some()) {
            return;
        }
        match (command, session.repos_mut()) {
            (shell::Command::Go(to), _) => *page = to,
            (shell::Command::Open(panel), _) => panels.ask(panel),
            (shell::Command::ClosePanel, _) => panels.close(),
            (shell::Command::CancelAll, Some(repos)) => repos.cancel_work(),
            (shell::Command::ShowRun, Some(repos)) => repos.show_job(),
            (shell::Command::ShowTask(index), Some(repos)) => {
                repos.pick_job_at(index);
                repos.show_job();
            }
            (shell::Command::PickTask(index), Some(repos)) => repos.pick_job_at(index),
            (shell::Command::PickBy(delta), Some(repos)) => repos.pick_job(delta),
            (shell::Command::ScrollOutput(lines), Some(repos)) => repos.scroll_job(lines),
            (shell::Command::OutputView(lines), Some(repos)) => repos.set_job_view(lines),
            (
                shell::Command::CancelAll
                | shell::Command::ShowRun
                | shell::Command::ShowTask(_)
                | shell::Command::PickTask(_)
                | shell::Command::PickBy(_)
                | shell::Command::ScrollOutput(_)
                | shell::Command::OutputView(_),
                None,
            ) => {}
        }
    }
}

/// Which screen the window shows, as its arrival knows it: the forks of a repository (by its row's name), the
/// Repositories table, or the screen of another page.
#[derive(Clone, Debug, PartialEq, Eq)]
enum On {
    Home,
    Forks(String),
    Table,
    Queue,
    LastUpdate,
}

impl On {
    /// The screen of `page` (on Repositories, its table).
    fn of(page: Page) -> On {
        match page {
            Page::Home => On::Home,
            Page::Repositories => On::Table,
            Page::Queue => On::Queue,
            Page::LastUpdate => On::LastUpdate,
        }
    }

    /// The page of the sidebar it is on: the forks are on Repositories.
    fn page(&self) -> Page {
        match self {
            On::Home => Page::Home,
            On::Forks(_) | On::Table => Page::Repositories,
            On::Queue => Page::Queue,
            On::LastUpdate => Page::LastUpdate,
        }
    }
}

/// Which way the screen's place swaps pages when it comes to show `to` in place of `from`: deeper from the table to a
/// repository's forks, back from the forks to the table; down to a page lower in the sidebar, up to one higher;
/// `None` for any other change (the forks of one repository after another's), which is no swap.
fn way(from: &On, to: &On) -> Option<Way> {
    let place = |on: &On| Page::ALL.iter().position(|page| *page == on.page());
    match (from, to) {
        (On::Table, On::Forks(_)) => Some(Way::Deeper),
        (On::Forks(_), On::Table) => Some(Way::Back),
        _ if place(to) > place(from) => Some(Way::Down),
        _ if place(to) < place(from) => Some(Way::Up),
        _ => None,
    }
}

/// The place of the window's screen, as it notes which screen it shows ([`widgets::came`]) and names its arrival.
fn screen_arrival() -> egui::Id {
    egui::Id::unique("app-screen-arrival")
}

// Copied from Quill (pencraft) app/src/app.rs at 6c6a0cc: `edge_at` and `resize_edges`.
// Two changes: the edges resize the window on every system where it has no frame of its own (all but macOS),
// not on Windows only; and the unseen area under the pointer senses clicks and drags but takes no keyboard focus
// (`Sense::CLICK | Sense::DRAG`, not `click_and_drag()`), so the filter stays the one control that holds it.

/// Which way a press at `at` resizes a window that covers `window`: `None` away from its edges.
// Human: within `WINDOW_EDGE` of an edge the window is resized that way; within `WINDOW_CORNER` of a corner
// along that edge, both ways at once.
fn edge_at(window: egui::Rect, at: egui::Pos2) -> Option<egui::ResizeDirection> {
    use egui::ResizeDirection as To;
    if !window.contains(at) {
        return None;
    }
    let (left, right) = (at.x - window.left(), window.right() - at.x);
    let (top, bottom) = (at.y - window.top(), window.bottom() - at.y);
    let near = left.min(right).min(top).min(bottom) < theme::WINDOW_EDGE;
    let reach = |edge: f32| edge < theme::WINDOW_CORNER;
    match (near, reach(top), reach(bottom), reach(left), reach(right)) {
        (false, ..) => None,
        (_, true, _, true, _) => Some(To::NorthWest),
        (_, true, _, _, true) => Some(To::NorthEast),
        (_, _, true, true, _) => Some(To::SouthWest),
        (_, _, true, _, true) => Some(To::SouthEast),
        _ if top < theme::WINDOW_EDGE => Some(To::North),
        _ if bottom < theme::WINDOW_EDGE => Some(To::South),
        _ if left < theme::WINDOW_EDGE => Some(To::West),
        _ => Some(To::East),
    }
}

/// Lets the window's edges and corners resize it, where Quill draws the title bar itself (Windows) and the
/// system's frame, which did that, is gone. Not while the window is maximised or fills the screen.
// Agent: while the pointer is at an edge a small unseen area lies under it, above everything else, so the press
// that starts the resize goes to nothing beneath it.
fn resize_edges(ctx: &egui::Context) {
    use egui::{CursorIcon, ResizeDirection as To};
    let fixed = ctx.input(|i| i.viewport().maximized.unwrap_or(false) || i.viewport().fullscreen.unwrap_or(false));
    let Some(at) = ctx.input(|i| i.pointer.latest_pos()).filter(|_| !cfg!(target_os = "macos") && !fixed) else { return };
    let Some(to) = edge_at(ctx.content_rect(), at) else { return };
    let catch = egui::Rect::from_center_size(at, egui::Vec2::splat(2.0 * theme::WINDOW_CORNER));
    let caught = egui::Area::new(egui::Id::unique("window-edge"))
        .order(egui::Order::Tooltip)
        .fixed_pos(catch.min)
        .show(ctx, |ui| ui.allocate_exact_size(catch.size(), egui::Sense::CLICK | egui::Sense::DRAG).1)
        .inner;
    ctx.set_cursor_icon(match to {
        To::North | To::South => CursorIcon::ResizeVertical,
        To::East | To::West => CursorIcon::ResizeHorizontal,
        To::NorthWest | To::SouthEast => CursorIcon::ResizeNwSe,
        To::NorthEast | To::SouthWest => CursorIcon::ResizeNeSw,
    });
    if caught.is_pointer_button_down_on() && ctx.input(|i| i.pointer.primary_pressed()) {
        ctx.send_viewport_cmd(egui::ViewportCommand::BeginResize(to));
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use egui::{ResizeDirection as To, pos2};

    use super::*;

    #[test]
    fn the_built_in_files_answer_is_the_same_known_at_once_or_found_out_on_a_thread() {
        assert_eq!(Checked::Now(Ok(())).answer(), Ok(()));
        assert_eq!(Checked::Now(Err("no face".to_owned())).answer(), Err("no face".to_owned()));
        let later = |answer: Result<(), String>| Checked::Later(std::thread::spawn(move || answer));
        assert_eq!(later(Ok(())).answer(), Ok(()));
        assert_eq!(later(Err("no face".to_owned())).answer(), Err("no face".to_owned()));
        assert_eq!(unusable("no face"), "DevAssist's built-in files are not usable: no face");
    }

    #[test]
    fn a_check_whose_thread_panicked_is_made_again_and_the_built_in_files_are_usable() {
        let panicked = Checked::Later(std::thread::spawn(|| panic!("the check's thread fails, as the test asks")));
        assert_eq!(panicked.answer(), Ok(()));
        assert_eq!(assets::check(), Ok(()));
    }

    #[test]
    fn a_settings_file_that_could_not_be_read_is_said() {
        let broken = Err("line 1: theme is light, dark or system".to_owned());
        assert_eq!(
            settings_warning(&broken).as_deref(),
            Some("devassist-gui: line 1: theme is light, dark or system; opening with the default look")
        );
        let read = Ok(Settings::for_folder(Vec::new(), std::path::PathBuf::from("devassist.toml")));
        assert_eq!(settings_warning(&read), None);
        assert_eq!(
            window_warning(&broken).as_deref(),
            Some("The settings could not be read, so the window opens in the default look: line 1: theme is light, dark or system")
        );
        assert_eq!(window_warning(&read), None);
    }

    #[test]
    fn a_demo_reads_no_settings_file() {
        let path = std::env::temp_dir().join(format!("devassist-gui-broken-{}.toml", std::process::id()));
        std::fs::write(&path, "theme = 5\n[[[").unwrap();
        let named = Launch { config: Some(path.clone()), ..Launch::default() };
        assert!(load_settings(&named).is_err(), "the file has a mistake");
        // The demo does not read it: no warning, and the default look.
        let settings = load_settings(&Launch { demo: true, ..named });
        assert_eq!(window_warning(&settings), None);
        assert_eq!(settings.map(|settings| settings.look), Ok(devassist_core::config::Look::default()));
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn the_settings_warning_goes_once_the_settings_are_read_again() {
        let notice = || Some("The settings could not be read".to_owned());
        let broken = Session::Broken("line 1: theme is light, dark or system".to_owned());
        assert_eq!(notice_kept(notice(), &broken), notice());
        let mut live = Session::Live(Box::new(Repos::offline(devassist_core::repos::state::testing::test_settings())));
        assert_eq!(notice_kept(notice(), &live), None);
        assert_eq!(notice_kept(None, &broken), None);
        // A demo run over a settings file with a mistake keeps saying it: the demo read no settings.
        assert_eq!(notice_kept(notice(), &Session::demo(demo::repos())), notice());
        live.close();
    }

    #[test]
    fn the_settings_warning_is_the_status_for_its_first_seconds_only() {
        let notice = Some("The settings could not be read");
        let said = notice_status(notice, std::time::Duration::from_secs(3)).unwrap();
        assert_eq!((said.text.as_str(), said.error, said.notes.len()), ("The settings could not be read", true, 0));
        assert_eq!(notice_status(notice, NOTICE_TIME), None);
        assert_eq!(notice_status(notice, NOTICE_TIME + std::time::Duration::from_secs(1)), None);
        assert_eq!(notice_status(None, std::time::Duration::ZERO), None);
    }

    /// Which screens one frame of the window's pages drew: the forks table's head ("Fork"), the Repositories table's
    /// head ("Repository"), the queue's head ("Running now").
    fn screens_drawn(ctx: &egui::Context, pages: &mut Pages, session: &mut Session, events: Vec<egui::Event>) -> [bool; 3] {
        let size = egui::vec2(1440.0, 900.0);
        let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)), events, ..Default::default() };
        let sheet =
            Sheet { texture: egui::TextureId::User(0), uv: egui::Rect::from_min_max(egui::Pos2::ZERO, pos2(1.0, 1.0)), edge: egui::Stroke::NONE };
        let output = ctx.run_ui(input, |ui| {
            let planned = pages.plan(ui.painter(), size, session);
            pages.draw(ui, &planned, session, Some(&sheet), Mode::Light, None);
        });
        let said: Vec<String> = output
            .shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                egui::Shape::Text(text) => Some(text.galley.text().to_owned()),
                _ => None,
            })
            .collect();
        output.drop_without_applying_deltas();
        ["Fork", "Repository", queue_screen::RUNNING_NOW].map(|words| said.iter().any(|said| said == words))
    }

    /// A click at `at`, over three frames.
    pub(crate) fn clicked(at: egui::Pos2) -> [Vec<egui::Event>; 3] {
        let button =
            |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
        [vec![egui::Event::PointerMoved(at)], vec![button(true)], vec![button(false)]]
    }

    #[test]
    fn one_screen_a_frame_as_the_forks_open_close_and_the_page_changes() {
        const FORKS: [bool; 3] = [true, false, false];
        const TABLE: [bool; 3] = [false, true, false];
        const QUEUE: [bool; 3] = [false, false, true];
        let ctx = crate::widgets::tests::context();
        let mut repos = demo::repos();
        demo::show(&mut repos, "forks").unwrap();
        let mut session = Session::demo(repos);
        let mut pages = Pages { sidebar_shown: true, ..Pages::default() };
        let layout = shell::layout(egui::vec2(1440.0, 900.0), true, false);
        assert_eq!(screens_drawn(&ctx, &mut pages, &mut session, Vec::new()), FORKS);
        // The press on back: its frame still draws the forks, the next the table alone.
        for events in clicked(layout.toggle.center()) {
            assert_eq!(screens_drawn(&ctx, &mut pages, &mut session, events), FORKS);
        }
        assert!(session.repos().unwrap().forks.is_none(), "back closed nothing");
        assert_eq!(screens_drawn(&ctx, &mut pages, &mut session, Vec::new()), TABLE);
        // Open again, then away to the queue and back: the forks, the queue, the forks.
        demo::show(session.repos_mut().unwrap(), "forks").unwrap();
        assert_eq!(screens_drawn(&ctx, &mut pages, &mut session, Vec::new()), FORKS);
        let row = |page: Page| shell::page_rows(layout.sidebar).into_iter().find(|(at, _)| *at == page).unwrap().1.center();
        for events in clicked(row(Page::Queue)) {
            screens_drawn(&ctx, &mut pages, &mut session, events);
        }
        assert_eq!(screens_drawn(&ctx, &mut pages, &mut session, Vec::new()), QUEUE);
        for events in clicked(row(Page::Repositories)) {
            screens_drawn(&ctx, &mut pages, &mut session, events);
        }
        assert_eq!(screens_drawn(&ctx, &mut pages, &mut session, Vec::new()), FORKS, "the forks are still open in the core");
        assert!(pages.sidebar_shown, "the sidebar kept its state");
    }

    #[test]
    fn a_press_near_an_edge_or_corner_resizes_that_way() {
        let window = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1440.0, 900.0));
        assert_eq!(edge_at(window, pos2(700.0, 400.0)), None);
        assert_eq!(edge_at(window, pos2(700.0, 2.0)), Some(To::North));
        assert_eq!(edge_at(window, pos2(1438.0, 400.0)), Some(To::East));
        assert_eq!(edge_at(window, pos2(2.0, 898.0)), Some(To::SouthWest));
        assert_eq!(edge_at(window, pos2(10.0, 2.0)), Some(To::NorthWest));
        assert_eq!(edge_at(window, pos2(-5.0, 400.0)), None);
    }

    /// The window's pages and its dialogs as the app runs them, their glass baked by a baker of their own, on a clock
    /// the test moves.
    pub(crate) struct Running {
        pub(crate) ctx: egui::Context,
        pub(crate) pages: Pages,
        pub(crate) session: Session,
        dialogs: dialogs::Dialogs,
        pub(crate) baker: Baker,
        pub(crate) time: f64,
        pub(crate) size: egui::Vec2,
        /// The last frame asked for the next one at once.
        pub(crate) repaint: bool,
        /// How long after the last frame it asked for the next (`Duration::MAX` when it asked for none).
        pub(crate) delay: std::time::Duration,
        /// Whether a frame is measured ([`Running::took`]) and tessellated as eframe does after it; what the tests read
        /// of its shapes is then not kept.
        pub(crate) measure: bool,
        /// How long the last frame's work took, when it was measured.
        pub(crate) took: Took,
        /// The glass the last frame wanted baked.
        wanted: Vec<crate::baker::Want>,
        /// The texts the last frame painted: their words, where, and in what colour (their fade in its alpha).
        pub(crate) inks: Vec<(String, egui::Pos2, Color32)>,
        /// What each of those texts was cut to, in the same order.
        clips: Vec<(String, egui::Rect)>,
        /// Where the last frame painted its panes: each shape with a picture of its own (glass, the frosted sheet).
        panes: Vec<egui::Rect>,
        /// What the computer says its theme is, in every frame (none: it says nothing, which is light).
        pub(crate) system: Option<egui::Theme>,
        /// The clock the frames read the hour from.
        pub(crate) clock: launch::Clock,
        /// How many times the frames so far read the clock: only while the backdrop follows the time.
        pub(crate) clock_reads: usize,
        /// The look the last frame showed.
        pub(crate) look: launch::Shown,
        /// What the frames so far asked of the window itself (close it, say), in order.
        pub(crate) commands: Vec<egui::ViewportCommand>,
        /// The mode egui's own visuals were last set for, as the window sets them ([`pin_visuals`]).
        visuals: Option<Mode>,
    }

    /// How long one frame of a [`Running`] window took: its egui pass (the bake in it included), the bake alone, and the
    /// tessellation of its shapes.
    #[derive(Clone, Copy, Debug, Default)]
    pub(crate) struct Took {
        pub(crate) pass: std::time::Duration,
        pub(crate) bake: std::time::Duration,
        pub(crate) tessellate: std::time::Duration,
        /// Whether the frame made a picture: a wallpaper or a pane's glass.
        pub(crate) baked: bool,
    }

    impl Running {
        /// The demo's pages in a window of 1440 by 900, motion on when `motion`, the sidebar shown when `sidebar`.
        pub(crate) fn new(motion: bool, sidebar: bool, session: Session) -> Running {
            let ctx = crate::widgets::tests::context();
            motion::set_on(&ctx, motion);
            Running {
                ctx,
                pages: Pages { sidebar_shown: sidebar, ..Pages::default() },
                session,
                dialogs: dialogs::Dialogs::default(),
                baker: Baker::new(),
                time: 10.0,
                size: egui::vec2(1440.0, 900.0),
                repaint: false,
                delay: std::time::Duration::MAX,
                measure: false,
                took: Took::default(),
                wanted: Vec::new(),
                inks: Vec::new(),
                clips: Vec::new(),
                panes: Vec::new(),
                system: None,
                // Noon, half an hour before one.
                clock: launch::Clock::at(std::time::Duration::from_mins(12 * 60 + 30), 0),
                clock_reads: 0,
                look: launch::look(None, &launch::Overrides::default(), false, 12),
                commands: Vec::new(),
                visuals: None,
            }
        }

        /// One frame, `after` seconds after the last, with `events`.
        pub(crate) fn frame(&mut self, after: f64, events: Vec<egui::Event>) {
            self.time += after;
            let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, self.size);
            let input = egui::RawInput { screen_rect: Some(screen), time: Some(self.time), events, system_theme: self.system, ..Default::default() };
            let counted = self.baker.counts();
            let (pages, session, dialogs, baker) = (&mut self.pages, &mut self.session, &mut self.dialogs, &mut self.baker);
            let (size, time, clock) = (self.size, self.time, self.clock);
            let clock_reads = &mut self.clock_reads;
            let pinned = &mut self.visuals;
            let mut wanted = Vec::new();
            let mut look = self.look.clone();
            let mut bake = std::time::Duration::ZERO;
            let start = Instant::now();
            let mut output = self.ctx.clone().run_ui(input, |ui| {
                let ctx = ui.ctx().clone();
                let shown = look_now(&ctx, session, pages.panels.overrides(), || {
                    *clock_reads += 1;
                    clock
                });
                let mode = shown.mode;
                pin_visuals(&ctx, mode, pinned);
                let painter = ctx.layer_painter(LayerId::background());
                let planned = pages.plan(&painter, size, session);
                let dialog = dialogs::before(&ctx, session.repos(), pages.menu_anchor(), dialogs);
                let panel = panels::before(&ctx, session, &mut pages.panels, pages.page);
                let mut wants = planned.wants();
                for want in dialog.iter().flat_map(dialogs::Plan::wants).chain(panel.iter().flat_map(panels::Plan::wants)) {
                    wants.add(want);
                }
                let scene = Scene { size: size.into(), pixels_per_point: 1.0, mode, backdrop: shown.backdrop.clone(), blur: shown.blur };
                let baking = Instant::now();
                let drawn = baker.frame(&ctx, &scene, wants.as_slice(), std::time::Duration::from_secs_f64(time));
                bake = baking.elapsed();
                for drawn in drawn.iter().filter(|drawn| !overlay::is_overlay_pane(drawn.id)) {
                    let mut mesh = Mesh::with_texture(drawn.texture);
                    mesh.add_rect_with_uv(drawn.rect, drawn.uv, Color32::WHITE);
                    painter.add(mesh);
                }
                let sheet = baker.sheet(Surface::Panel);
                egui::CentralPanel::default().frame(egui::Frame::new()).show(ui, |ui| pages.draw(ui, &planned, session, sheet.as_ref(), mode, None));
                let asked = panels::after(&ctx, panel, session, (&drawn, &shown), &mut pages.panels, pages.page);
                apply(asked, session, &mut pages.page, &mut pages.panels);
                dialogs::after(&ctx, dialog, session.repos_mut(), &drawn, mode, dialogs);
                wanted = wants.as_slice().to_vec();
                look = shown;
            });
            self.look = look;
            let pass = start.elapsed();
            self.delay = output.viewport_output.get(&egui::ViewportId::ROOT).map_or(std::time::Duration::MAX, |viewport| viewport.repaint_delay);
            if let Some(viewport) = output.viewport_output.get(&egui::ViewportId::ROOT) {
                self.commands.extend(viewport.commands.iter().cloned());
            }
            self.repaint = self.delay.is_zero();
            self.wanted = wanted;
            if self.measure {
                let start = Instant::now();
                let primitives = self.ctx.tessellate(std::mem::take(&mut output.shapes), output.pixels_per_point);
                self.took = Took { pass, bake, tessellate: start.elapsed(), baked: self.baker.counts() != counted };
                drop(primitives);
                output.drop_without_applying_deltas();
                return;
            }
            self.inks = output
                .shapes
                .iter()
                .filter_map(|clipped| match &clipped.shape {
                    egui::Shape::Text(text) => Some((text.galley.text().to_owned(), text.pos, text.fallback_color)),
                    _ => None,
                })
                .collect();
            self.clips = output
                .shapes
                .iter()
                .filter_map(|clipped| match &clipped.shape {
                    egui::Shape::Text(text) => Some((text.galley.text().to_owned(), clipped.clip_rect)),
                    _ => None,
                })
                .collect();
            self.panes = output
                .shapes
                .iter()
                .filter(|clipped| clipped.shape.texture_id() != egui::TextureId::default())
                .map(|clipped| clipped.shape.visual_bounding_rect())
                .collect();
            output.drop_without_applying_deltas();
        }

        /// A click at `at`, its frames `step` seconds apart.
        pub(crate) fn click(&mut self, at: egui::Pos2, step: f64) {
            for events in clicked(at) {
                self.frame(step, events);
            }
        }

        /// Where the text `words` was painted last in the last frame and in what colour: the screen's over the
        /// sidebar's (a group can share its name with a label there).
        pub(crate) fn ink(&self, words: &str) -> Option<(egui::Pos2, Color32)> {
            self.inks.iter().rev().find(|(said, ..)| said == words).map(|(_, at, colour)| (*at, *colour))
        }

        /// The window's layout in the next frame, as its pages plan it.
        pub(crate) fn layout(&self) -> shell::Layout {
            let toolbar = self.pages.page == Page::Repositories
                && (self.session.repos().is_some_and(|repos| repos.forks.is_some()) || repos_screen::has_toolbar(&self.session));
            shell::layout(self.size, self.pages.sidebar_shown, toolbar)
        }
    }

    /// What one frame of a [`Running`] window showed of some words: each one's place and colour, the glass wanted, the
    /// panes painted, and whether a frame was asked for.
    type Look = (Vec<Option<(egui::Pos2, Color32)>>, Vec<crate::baker::Want>, Vec<egui::Rect>, bool);

    /// The frames `afters` seconds apart of `window` after `change`, each as it showed `words`.
    fn after_change(window: &mut Running, change: impl FnOnce(&mut Running), afters: &[f64], words: &[&str]) -> Vec<Look> {
        change(window);
        afters
            .iter()
            .map(|after| {
                window.frame(*after, Vec::new());
                (words.iter().map(|words| window.ink(words)).collect(), window.wanted.clone(), window.panes.clone(), window.repaint)
            })
            .collect()
    }

    /// The frames of a change seen with motion off (`still`) and on (`moving`): the glass wanted and the panes painted are
    /// the same in every frame, and without motion every one of the words is at once where it rests; with motion each
    /// that `came` is painted from nothing at `from` off its place in the first frame, on its way in the second and whole
    /// in the third, and the rest are whole at their places throughout; the fifth asks for no frame.
    fn an_arrival(still: &[Look], moving: &[Look], came: &[bool], from: egui::Vec2) {
        let rest = &still[0].0;
        for (frame, (still, moving)) in still.iter().zip(moving).enumerate() {
            assert_eq!(moving.1, still.1, "frame {frame}: the glass wanted");
            assert_eq!(moving.2, still.2, "frame {frame}: the panes painted");
            assert_eq!(&still.0, rest, "frame {frame}: without motion all is at once where it rests");
        }
        for (index, came) in came.iter().enumerate() {
            let (place, ink) = rest[index].unwrap_or_else(|| panic!("text {index} is not painted"));
            let first = moving[0].0[index].unwrap();
            if *came {
                assert_eq!((first.0, first.1.a()), (place + from, 0), "text {index}: it did not come from {from:?}");
                let (midway, colour) = moving[1].0[index].unwrap();
                let between = |a: f32, b: f32, x: f32| a.min(b) < x && x < a.max(b);
                let moved = if from.x == 0.0 { between(place.y, place.y + from.y, midway.y) } else { between(place.x, place.x + from.x, midway.x) };
                assert!(moved && 0 < colour.a() && colour.a() < ink.a(), "text {index}: {midway:?} {colour:?} for {place:?} {ink:?}");
            } else {
                assert_eq!(first, (place, ink), "text {index}: what was there came again");
            }
            assert_eq!(moving[2].0[index], Some((place, ink)), "text {index}: not whole once its time is over");
        }
        assert!(moving[0].3, "an arrival asks for frames");
        assert!(!moving[4].3, "at rest a frame was asked for");
    }

    /// The frames after an arrival's change: its first, midway, just past its time, and two more.
    fn arrival_frames() -> [f64; 5] {
        let arrive = f64::from(theme::MOTION_ARRIVE);
        [0.01, arrive / 2.0, arrive / 2.0 + 0.001, 0.1, 0.1]
    }

    /// A window at rest on the demo, motion on when `motion`, the sidebar shown when `sidebar`; and the bakes before it.
    fn at_rest(motion: bool, sidebar: bool) -> (Running, u64) {
        let before = crate::baker::bakes();
        let mut window = Running::new(motion, sidebar, Session::demo(demo::repos()));
        for after in [0.0, 0.1, 0.1] {
            window.frame(after, Vec::new());
        }
        (window, before)
    }

    #[test]
    fn the_sidebars_rows_come_from_the_left_as_it_shows_and_nothing_else_moves_or_bakes_more() {
        // A sidebar row, the top row's main button, the table's head and a repository's name: only the row comes.
        let words = ["Queue", "Add repository", "Repository", "api"];
        let show = |window: &mut Running| window.click(window.layout().toggle.center(), 0.01);
        let (mut still, before) = at_rest(false, false);
        let seen_still = after_change(&mut still, show, &arrival_frames(), &words);
        let still_bakes = crate::baker::bakes() - before;
        let (mut moving, before) = at_rest(true, false);
        assert!(moving.ink("Queue").is_none());
        let seen_moving = after_change(&mut moving, show, &arrival_frames(), &words);
        assert_eq!(crate::baker::bakes() - before, still_bakes, "motion baked more glass");
        assert!(still.pages.sidebar_shown && moving.pages.sidebar_shown);
        an_arrival(&seen_still, &seen_moving, &[true, false, false, false], egui::vec2(-theme::ARRIVE_SLIDE, 0.0));
        // Hidden again, its rows go at once.
        moving.click(moving.layout().toggle.center(), 0.01);
        moving.frame(0.01, Vec::new());
        assert!(moving.ink("Queue").is_none(), "the rows stayed as the sidebar went");
    }

    #[test]
    fn a_click_on_a_sidebar_row_while_the_rows_come_chooses_that_page() {
        let (mut window, _) = at_rest(true, false);
        window.click(window.layout().toggle.center(), 0.01);
        window.frame(0.01, Vec::new());
        let (_, colour) = window.ink("Queue").unwrap();
        assert!(colour.a() < 64, "the rows have only begun to come: {colour:?}");
        let queue = shell::page_rows(window.layout().sidebar).into_iter().find(|(page, _)| *page == Page::Queue).unwrap().1;
        window.click(queue.center(), 0.01);
        assert_eq!(window.pages.page, Page::Queue, "the click on the queue's place missed it");
    }

    /// What one frame of a [`Running`] window showed in a swap: each word's place and colour, how the swap's ghost was
    /// painted, whether a frame was asked for, the glass wanted and the panes painted.
    type Swapped = (Vec<Option<(egui::Pos2, Color32)>>, Option<widgets::Arrival>, bool, Vec<crate::baker::Want>, Vec<egui::Rect>);

    /// The frames of a swap: the last before it, those up to the one its time starts in, and five after.
    type SwapFrames = (Swapped, Vec<Swapped>, [Swapped; 5]);

    /// How the last frame of `window` showed `words`.
    fn swapped(window: &Running, words: &[&str]) -> Swapped {
        let inks = words.iter().map(|words| window.ink(words)).collect();
        (inks, window.pages.swap.ghost(), window.repaint, window.wanted.clone(), window.panes.clone())
    }

    /// The frames of the swap `change` makes in `window`, each as it showed `words`: the last frame before it (after
    /// `change`, which may draw frames of its own); the frames up to the one its time starts in (its first, and the
    /// next when the first baked glass, with motion on); then half its time later, just before its end, just past it,
    /// and two more.
    fn swap_frames(window: &mut Running, change: impl FnOnce(&mut Running), words: &[&str]) -> SwapFrames {
        change(window);
        let before = swapped(window, words);
        let bakes = crate::baker::bakes();
        window.frame(0.01, Vec::new());
        let mut first = vec![swapped(window, words)];
        if crate::baker::bakes() > bakes && motion::on(&window.ctx) {
            window.frame(0.01, Vec::new());
            first.push(swapped(window, words));
        }
        let page = f64::from(theme::MOTION_PAGE);
        let later = [page / 2.0, page / 2.0 - 0.002, 0.003, 0.1, 0.1].map(|after| {
            window.frame(after, Vec::new());
            swapped(window, words)
        });
        (before, first, later)
    }

    /// A swap `way` seen with motion off (`still`) and on (`moving`), from [`swap_frames`], of a word of the page that
    /// comes (`new`) and of the page that goes (`old`): without motion the new page is whole at its place at once and the
    /// old is gone, no ghost; with motion the new page starts from nothing, [`theme::PAGE_SLIDE`] off its place on the
    /// side `way` comes from, while the ghost of the old is whole where it was; half its time later the new page has
    /// slid seven eighths of the way in (eased out) and faded seven elevenths in (linearly), while the ghost, slid
    /// seven eighths of the way away (eased out), has faded out already; just before the end the ghost is still painted; just
    /// past it the ghost is gone and the new page is whole at its place; at rest no frame is asked for. The glass wanted
    /// and the panes painted are the still window's throughout.
    fn a_swap(still: &SwapFrames, moving: &SwapFrames, way: Way, (new, old): (usize, usize)) {
        let (_, still_first, still) = still;
        let (before, first, moving) = moving;
        let (place, ink) = still[4].0[new].unwrap_or_else(|| panic!("word {new} is not painted at rest"));
        let (was, was_ink) = before.0[old].unwrap_or_else(|| panic!("word {old} was not painted before the swap"));
        for (frame, look) in still_first.iter().chain(still.iter()).enumerate() {
            assert_eq!((look.0[new], look.0[old], look.1), (Some((place, ink)), None, None), "still frame {frame}");
        }
        assert!(!still[4].2, "a still window asks for frames at rest");
        let rest = (&still[4].3, &still[4].4);
        for (frame, look) in first.iter().chain(moving.iter()).enumerate() {
            assert_eq!((&look.3, &look.4), rest, "frame {frame}: the glass wanted or the panes painted");
        }
        let close =
            |at: egui::Pos2, to: egui::Pos2, colour: Color32, alpha: f32| (at - to).length() < 1e-3 && (f32::from(colour.a()) - alpha).abs() <= 2.0;
        for (frame, look) in first.iter().enumerate() {
            let (at, colour) = look.0[new].unwrap();
            assert!(close(at, place + way.from(), colour, 0.0), "start frame {frame}: the new page at {at:?} {colour:?}, not from {:?}", way.from());
            assert_eq!(look.0[old], Some((was, was_ink)), "start frame {frame}: the ghost is not where the old page was");
            assert_eq!(look.1, Some(widgets::Arrival::WHOLE), "start frame {frame}");
            assert!(look.2, "start frame {frame}: the swap asks for no frame");
        }
        let half = &moving[0];
        let (at, colour) = half.0[new].unwrap();
        assert!(close(at, place + way.from() * 0.125, colour, f32::from(ink.a()) * 7.0 / 11.0), "half: the new page at {at:?} {colour:?}");
        let (at, colour) = half.0[old].unwrap();
        assert!(close(at, was + way.away() * 0.875, colour, 0.0), "half: the ghost at {at:?} {colour:?}");
        let ghost = half.1.expect("no ghost half way");
        assert!(ghost.opacity.abs() < 1e-3 && (ghost.offset - way.away() * 0.875).length() < 1e-3, "half: {ghost:?}");
        assert!(moving[1].1.is_some() && moving[1].0[old].is_some(), "the ghost went before its time");
        assert_eq!((moving[2].0[new], moving[2].0[old], moving[2].1), (Some((place, ink)), None, None), "just past its time");
        assert_eq!(moving[4].0, still[4].0, "at rest");
        assert!(!moving[4].2, "at rest a frame was asked for");
    }

    #[test]
    fn a_page_slides_out_as_the_next_slides_in_and_back_the_other_way_and_no_glass_moves_or_bakes_more() {
        // The forks table's head, the Repositories table's head, a row of the sidebar, which never moves, and each page's
        // main button in the top row, outside the toolbar and the panel, which swaps with its page.
        let words = ["Fork", "Repository", "Queue", "Fetch the forks", "Add repository"];
        let open = |window: &mut Running| demo::show(window.session.repos_mut().unwrap(), "forks").unwrap();
        let back = |window: &mut Running| window.click(window.layout().toggle.center(), 0.01);
        let mut seen = Vec::new();
        for motion in [false, true] {
            let (mut window, before) = at_rest(motion, true);
            let sidebar = window.ink("Queue");
            let forks = swap_frames(&mut window, open, &words);
            let table = swap_frames(&mut window, back, &words);
            assert!(window.session.repos().unwrap().forks.is_none());
            for (frame, look) in forks.1.iter().chain(&forks.2).chain(&table.1).chain(&table.2).enumerate() {
                assert_eq!(look.0[2], sidebar, "frame {frame}: the sidebar's row moved");
            }
            seen.push((forks, table, crate::baker::bakes() - before));
        }
        let [(still_forks, still_table, still_bakes), (moving_forks, moving_table, moving_bakes)] = &seen[..] else { unreachable!() };
        assert_eq!(moving_bakes, still_bakes, "motion baked more glass");
        // The forks' toolbar is new glass: the swap's first frame bakes it, and its time starts in the next.
        assert_eq!(moving_forks.1.len(), 2, "the forks' first frame baked no glass, or its time did not wait for it");
        a_swap(still_forks, moving_forks, Way::Deeper, (0, 1));
        a_swap(still_table, moving_table, Way::Back, (1, 0));
        a_swap(still_forks, moving_forks, Way::Deeper, (3, 4));
        a_swap(still_table, moving_table, Way::Back, (4, 3));
    }

    #[test]
    fn a_menu_whose_line_opens_the_forks_shrinks_after_the_slow_frame_that_bakes_their_glass() {
        let menu = dialogs::part_id(dialogs::Which::Menu);
        let (mut window, _) = at_rest(true, true);
        let repos = window.session.repos_mut().unwrap();
        repos.clear_marks();
        repos.pick(demo::FORKS_OF);
        let enter =
            |pressed| egui::Event::Key { key: egui::Key::Enter, physical_key: None, pressed, repeat: false, modifiers: egui::Modifiers::NONE };
        window.frame(0.01, vec![enter(true)]);
        window.frame(0.02, vec![enter(false)]);
        // Its first frame baked its glass; its opening runs from the next.
        for after in [1.0, 0.5, 0.1] {
            window.frame(after, Vec::new());
        }
        assert!(overlay::shown(&window.ctx, menu).is_some_and(overlay::Shown::whole), "the menu is not open at rest");
        // Its line "Show the forks", as it runs: the menu closes and the forks open, whose first frame bakes their
        // toolbar's glass; the menu's ghost is left behind in that frame.
        let repos = window.session.repos_mut().unwrap();
        repos.close_menu();
        repos.open_forks_plain();
        let bakes = crate::baker::bakes();
        window.frame(0.01, Vec::new());
        assert!(crate::baker::bakes() > bakes && window.session.repos().unwrap().forks.is_some(), "the forks' first frame baked no glass");
        assert_eq!(overlay::ghosts(&window.ctx).iter().map(|(id, _)| *id).collect::<Vec<_>>(), [menu]);
        let first = overlay::ghost_shown(&window.ctx, menu).expect("no ghost of the menu");
        // That frame was slow: the ghost's time starts after it, as the swap's does, so it is still all there.
        window.frame(5.0, Vec::new());
        let held = overlay::ghost_shown(&window.ctx, menu).expect("the slow frame swallowed the menu's close");
        assert!((held.opacity - first.opacity).abs() < 1e-3 && (held.scale - first.scale).abs() < 1e-3, "{held:?} after {first:?}");
        window.frame(f64::from(theme::MOTION_CLOSE) * 0.75, Vec::new());
        let closing = overlay::ghost_shown(&window.ctx, menu).expect("the ghost went before its time");
        assert!(closing.scale < first.scale && closing.opacity < first.opacity, "{closing:?}");
        window.frame(f64::from(theme::MOTION_CLOSE), Vec::new());
        assert!(overlay::ghosts(&window.ctx).is_empty(), "the ghost outlived its time");
    }

    #[test]
    fn a_click_during_a_swap_lands_on_the_new_page_at_its_final_place_and_never_on_the_ghost() {
        let open = |window: &mut Running| demo::show(window.session.repos_mut().unwrap(), "forks").unwrap();
        let (mut still, _) = at_rest(false, true);
        open(&mut still);
        still.frame(0.01, Vec::new());
        let forks = still.session.repos().unwrap().forks.as_ref().unwrap();
        // A fork painted on the screen, not the one highlighted.
        let chosen = forks.chosen().map(|fork| fork.owner.clone());
        let (owner, words) = forks
            .forks
            .iter()
            .map(|fork| (fork.owner.clone(), format!("{}/{}", fork.owner, fork.name)))
            .filter(|(owner, words)| still.ink(words).is_some() && Some(owner) != chosen.as_ref())
            .nth(1)
            .expect("too few forks painted");
        let (place, _) = still.ink(&words).unwrap();
        let (mut window, _) = at_rest(true, true);
        open(&mut window);
        for after in [0.01, 0.01, 0.05] {
            window.frame(after, Vec::new());
        }
        let (painted, _) = window.ink(&words).unwrap();
        assert!(painted.x > place.x + 1.0, "the forks are not on their way in: {painted:?} for {place:?}");
        assert!(window.pages.swap.ghost().is_some(), "no ghost of the table");
        let picked = window.session.repos().unwrap().selected.clone();
        window.click(place + egui::vec2(4.0, 6.0), 0.01);
        assert!(window.pages.swap.ghost().is_some(), "the click came after the swap");
        let repos = window.session.repos().unwrap();
        let forks = repos.forks.as_ref().expect("the click closed the forks");
        assert_eq!(forks.chosen().map(|fork| fork.owner.clone()), Some(owner.clone()), "the click on {owner}'s final place missed it");
        assert_eq!(repos.selected, picked, "the click landed on the table's ghost");
    }

    #[test]
    fn a_swap_back_midway_turns_from_where_both_pages_are_and_never_jumps() {
        let words = ["Fork", "Repository"];
        let (mut window, _) = at_rest(true, true);
        demo::show(window.session.repos_mut().unwrap(), "forks").unwrap();
        for after in [0.01, 0.01, 0.07] {
            window.frame(after, Vec::new());
        }
        // Back: its press's last frame still draws the forks on their way in, over the table's ghost.
        window.click(window.layout().toggle.center(), 0.01);
        assert!(window.session.repos().unwrap().forks.is_none(), "back closed nothing");
        let was = words.map(|words| window.ink(words).unwrap_or_else(|| panic!("{words} is not painted before the swap back")));
        let ghost = window.pages.swap.ghost().expect("no ghost of the table before the swap back");
        assert!(ghost.opacity < 1.0 && was[0].1.a() < 250, "the swap was not under way: {ghost:?} {was:?}");
        // The swap back, in the same instant: both are where they were.
        window.frame(0.0, Vec::new());
        for (index, words) in words.iter().enumerate() {
            let (at, colour) = window.ink(words).unwrap_or_else(|| panic!("{words} is gone in the swap back"));
            assert!(
                (at - was[index].0).length() < 1e-3 && colour.a().abs_diff(was[index].1.a()) <= 1,
                "{words} jumped from {:?} to {:?}",
                was[index],
                (at, colour)
            );
        }
        // Then the table comes on from the left and the forks' ghost goes on to the right, never back.
        let mut seen = vec![words.map(|words| window.ink(words))];
        for _ in 0..20 {
            window.frame(0.02, Vec::new());
            seen.push(words.map(|words| window.ink(words)));
        }
        let x = |ink: Option<(egui::Pos2, Color32)>| ink.map(|(at, _)| at.x);
        let alpha = |ink: Option<(egui::Pos2, Color32)>| ink.map_or(0, |(_, colour)| colour.a());
        for pair in seen.windows(2) {
            assert!(x(pair[0][1]) <= x(pair[1][1]) && alpha(pair[0][1]) <= alpha(pair[1][1]), "the table went back: {pair:?}");
            assert!(alpha(pair[0][0]) >= alpha(pair[1][0]), "the forks' ghost came back: {pair:?}");
            if let (Some(a), Some(b)) = (x(pair[0][0]), x(pair[1][0])) {
                assert!(a <= b, "the forks' ghost went left: {pair:?}");
            }
        }
        assert!(seen.last().unwrap()[0].is_none() && window.pages.swap.ghost().is_none(), "the forks' ghost stayed");
        window.frame(0.1, Vec::new());
        assert!(!window.repaint, "at rest a frame was asked for");
    }

    #[test]
    fn nothing_comes_in_the_first_frame_nor_as_the_window_is_resized() {
        let words = ["Queue", "Repository", "api"];
        let looks = |window: &Running| words.map(|words| window.ink(words));
        let mut still = Running::new(false, true, Session::demo(demo::repos()));
        let mut moving = Running::new(true, true, Session::demo(demo::repos()));
        for (after, size) in [(0.0, egui::vec2(1440.0, 900.0)), (0.1, egui::vec2(1440.0, 900.0)), (0.01, egui::vec2(1200.0, 800.0))] {
            for window in [&mut still, &mut moving] {
                window.size = size;
                window.frame(after, Vec::new());
            }
            assert!(looks(&still).iter().all(Option::is_some));
            assert_eq!(looks(&moving), looks(&still), "at {size:?} something came");
        }
    }

    /// The demo's first group: its name in the core, its header's words and its repositories' names; and the line after
    /// its rows: the next group's header.
    fn first_group(window: &Running) -> (String, Vec<String>, String) {
        let lines = crate::repos_view::lines(window.session.repos().unwrap());
        let mut groups = lines.iter().filter_map(|line| match line {
            crate::repos_view::Line::Group(group) => Some(group),
            crate::repos_view::Line::Repo(_) => None,
        });
        let (first, next) = (groups.next().unwrap(), groups.next().unwrap());
        let start = lines.iter().position(|line| matches!(line, crate::repos_view::Line::Group(group) if group.key == first.key)).unwrap();
        let names = lines[start + 1..]
            .iter()
            .map_while(|line| match line {
                crate::repos_view::Line::Repo(repo) => Some(repo.name.clone()),
                crate::repos_view::Line::Group(_) => None,
            })
            .collect();
        let group = first.key.strip_prefix(devassist_core::repos::state::GROUP_KEY).unwrap().to_owned();
        (group, names, next.name.clone())
    }

    /// Folds or unfolds the group `group`, as a press on its header does.
    fn fold(window: &mut Running, group: &str) {
        window.session.repos_mut().unwrap().toggle_group(group);
    }

    #[test]
    fn a_fold_moves_no_glass_so_the_rows_below_glide_and_the_rows_unfolded_come_from_above() {
        let mut seen = Vec::new();
        for motion in [false, true] {
            let (mut window, before) = at_rest(motion, true);
            let (group, names, next) = first_group(&window);
            assert!(names.len() >= 2, "{names:?}");
            let wanted = window.wanted.clone();
            let mut words: Vec<&str> = vec![next.as_str()];
            words.extend(names.iter().map(String::as_str));
            // The frames of a glide, which is longer than an arrival: its first, midway, just past its time, two more.
            let glide = f64::from(theme::MOTION_GLIDE);
            assert!(glide >= f64::from(theme::MOTION_ARRIVE));
            let frames = [0.01, glide / 2.0, glide / 2.0 + 0.001, 0.1, 0.1];
            let folded = after_change(&mut window, |window| fold(window, &group), &frames, &words);
            // The finding: a fold changes no glass. The table is drawn on the one frosted panel, which is no picture;
            // the glass panes (the sidebar, the top row's, the toolbar's capsules, the status bar) stay as they were.
            assert_eq!(window.wanted, wanted, "a fold moved a glass pane");
            let unfolded = after_change(&mut window, |window| fold(window, &group), &frames, &words);
            assert_eq!(window.wanted, wanted, "an unfold moved a glass pane");
            seen.push((folded, unfolded, crate::baker::bakes() - before, names.len()));
        }
        let [(still_folded, still_unfolded, still_bakes, rows), (moving_folded, moving_unfolded, moving_bakes, _)] = &seen[..] else {
            unreachable!()
        };
        assert_eq!(moving_bakes, still_bakes, "motion baked more glass");
        // The fold's rows go at once; the next group's header glides up from where it was, by the rows that went.
        // (at most the glide's reach).
        let by = (theme::ROW_HEIGHT * f32::from(u8::try_from(*rows).unwrap())).min(theme::GLIDE_REACH);
        a_glide(still_folded, moving_folded, by);
        for (frame, look) in moving_folded.iter().enumerate() {
            assert!(look.0[1..].iter().all(Option::is_none), "frame {frame}: a folded row stayed");
        }
        // Unfolded: the next header glides down from where it was, and the group's rows come from above.
        a_glide(still_unfolded, moving_unfolded, -by);
        let came: Vec<bool> = std::iter::once(false).chain(std::iter::repeat_n(true, *rows)).collect();
        let only_rows = |looks: &[Look]| -> Vec<Look> {
            looks.iter().map(|(inks, wanted, panes, repaint)| (inks[1..].to_vec(), wanted.clone(), panes.clone(), *repaint)).collect()
        };
        an_arrival(&only_rows(still_unfolded), &only_rows(moving_unfolded), &came[1..], egui::vec2(0.0, -theme::ARRIVE_SLIDE));
    }

    /// The frames of a fold seen with motion off (`still`) and on (`moving`), the first word's line `by` points below its
    /// new place before it (above for less than 0): without motion it is there at once; with motion it is painted where
    /// it was in the first frame, on its way in the second, whole at its place in the third, as opaque throughout; the
    /// glass wanted and the panes painted are the same in every frame; the fifth asks for no frame.
    fn a_glide(still: &[Look], moving: &[Look], by: f32) {
        let (place, ink) = still[0].0[0].unwrap();
        for (frame, (still, moving)) in still.iter().zip(moving).enumerate() {
            assert_eq!(moving.1, still.1, "frame {frame}: the glass wanted");
            assert_eq!(moving.2, still.2, "frame {frame}: the panes painted");
            assert_eq!(still.0[0], Some((place, ink)), "frame {frame}: without motion the line is at once where it rests");
        }
        let at = |frame: usize| moving[frame].0[0].unwrap();
        assert!(
            (at(0).0.y - (place.y + by)).abs() < 1e-3 && (at(0).0.x - place.x).abs() < 1e-3 && at(0).1 == ink,
            "{:?}, not {by} from {place:?}",
            at(0)
        );
        let midway = at(1).0.y;
        assert!(place.y.min(place.y + by) < midway && midway < place.y.max(place.y + by) && at(1).1 == ink, "{midway} on the way from {by}");
        assert_eq!(at(2), (place, ink), "not at its place once the glide is over");
        assert!(moving[0].3 && !moving[4].3, "a glide asks for frames while it runs, and only then");
    }

    #[test]
    fn a_click_on_a_row_while_it_glides_after_a_fold_picks_that_row_at_its_new_place() {
        let (mut still, _) = at_rest(false, true);
        let (group, _, next) = first_group(&still);
        fold(&mut still, &group);
        still.frame(0.01, Vec::new());
        let (place, _) = still.ink(&next).unwrap();
        let (mut window, _) = at_rest(true, true);
        fold(&mut window, &group);
        window.frame(0.01, Vec::new());
        let (painted, _) = window.ink(&next).unwrap();
        assert!(painted.y > place.y + theme::ROW_HEIGHT, "the header has only begun to glide: {painted:?} for {place:?}");
        window.click(place + egui::vec2(4.0, 6.0), 0.01);
        let chosen = window.session.repos().unwrap().selected.clone();
        assert!(chosen.as_deref().is_some_and(|key| key.ends_with(&next)), "the click on {next}'s new place picked {chosen:?}");
    }

    #[test]
    fn a_fold_made_while_the_table_arrives_comes_with_it_and_never_pops() {
        let arrive = f64::from(theme::MOTION_ARRIVE);
        let (mut window, _) = at_rest(true, true);
        let (group, names, next) = first_group(&window);
        fold(&mut window, &group);
        window.frame(0.01, Vec::new());
        window.frame(0.5, Vec::new());
        demo::show(window.session.repos_mut().unwrap(), "forks").unwrap();
        window.frame(0.01, Vec::new());
        window.frame(0.5, Vec::new());
        // Back to the table, which arrives from the left; halfway into its arrival the group is unfolded.
        window.click(window.layout().toggle.center(), 0.01);
        assert!(window.session.repos().unwrap().forks.is_none());
        window.frame(0.01, Vec::new());
        window.frame(arrive / 2.0, Vec::new());
        let head = window.ink("Repository");
        fold(&mut window, &group);
        let mut seen = Vec::new();
        for _ in 0..20 {
            window.frame(0.02, Vec::new());
            seen.push((window.ink(&names[0]), window.ink(&next)));
        }
        window.frame(0.5, Vec::new());
        let rest = (window.ink(&names[0]).unwrap(), window.ink(&next).unwrap());
        assert!(head.is_some() && head != window.ink("Repository"), "the table was not on its way as the group unfolded: {head:?}");
        // The rows that came and the header that moved come in with the table, together, and never fade back.
        let alpha = |ink: Option<(egui::Pos2, Color32)>| ink.map_or(0, |(_, colour)| colour.a());
        let rows: Vec<u8> = seen.iter().map(|look| alpha(look.0)).collect();
        let headers: Vec<u8> = seen.iter().map(|look| alpha(look.1)).collect();
        for (what, alphas) in [("the unfolded row", rows), ("the next header", headers)] {
            assert!(alphas.windows(2).all(|pair| pair[0] <= pair[1]), "{what} faded back: {alphas:?}");
        }
        // Once the table's arrival is over, both are whole at their places.
        let over = seen.len() - 8;
        for (frame, look) in seen[over..].iter().enumerate() {
            assert_eq!((look.0, look.1), (Some(rest.0), Some(rest.1)), "frame {frame} after the table's arrival: not whole at its place");
        }
    }

    /// A change a test makes to a [`Running`] window.
    type Change = Box<dyn Fn(&mut Running)>;

    #[test]
    fn a_filter_a_sort_and_a_scroll_move_no_row_and_bring_none_in() {
        let changes: [(&str, Change); 4] = [
            ("filtered", Box::new(|window: &mut Running| window.session.repos_mut().unwrap().set_list_filter("e"))),
            ("unfiltered", Box::new(|window: &mut Running| window.session.repos_mut().unwrap().set_list_filter(""))),
            ("sorted", Box::new(|window: &mut Running| window.session.repos_mut().unwrap().toggle_sort())),
            (
                "scrolled",
                Box::new(|window: &mut Running| {
                    let at = window.layout().panel.center();
                    window.frame(0.01, vec![egui::Event::PointerMoved(at), crate::dialogs::testing::wheel(-60.0)]);
                }),
            ),
        ];
        let (mut still, _) = at_rest(false, true);
        let (mut moving, _) = at_rest(true, true);
        // A folded group first: a filter shows its rows, and clearing it hides them again, with no fold of its own.
        let (group, names, _) = first_group(&still);
        let mut words: Vec<&str> = vec!["home", "Work", "api", "web", "notes", "sandbox"];
        words.extend(names.iter().map(String::as_str));
        for window in [&mut still, &mut moving] {
            fold(window, &group);
            window.frame(0.01, Vec::new());
            window.frame(0.5, Vec::new());
        }
        assert!(names.iter().all(|name| moving.ink(name).is_none()), "the group is not folded");
        for (what, change) in &changes {
            let still_seen = after_change(&mut still, change, &[0.01, 0.05], &words);
            let moving_seen = after_change(&mut moving, change, &[0.01, 0.05], &words);
            for frame in 0..2 {
                assert_eq!(moving_seen[frame].0, still_seen[frame].0, "{what}, frame {frame}: a row moved or came");
            }
            assert!(still_seen[0].0.iter().any(Option::is_some), "{what}: no row to look at");
        }
    }

    #[test]
    fn what_comes_with_the_forks_stays_inside_the_glass_it_is_drawn_on() {
        let (mut window, _) = at_rest(true, true);
        demo::show(window.session.repos_mut().unwrap(), "forks").unwrap();
        // The swap's first frame bakes the forks' glass, and its time starts in the next: a third of it later, all that
        // comes is on its way.
        for after in [0.01, 0.01, f64::from(theme::MOTION_PAGE) / 3.0] {
            window.frame(after, Vec::new());
        }
        let first: Vec<_> = window.inks.iter().cloned().zip(window.clips.iter().map(|(_, clip)| *clip)).collect();
        window.frame(0.5, Vec::new());
        let glass: Vec<egui::Rect> = window.wanted.iter().map(|want| want.rect).collect();
        let once = |words: &str| first.iter().filter(|((said, ..), _)| said == words).count() == 1;
        let mut checked = 0;
        // Each text that comes and rests on a glass pane is cut to that pane while it comes, so the slide never leaves
        // it. Texts said once in the frame are matched by their words.
        for ((words, came, coming), clip) in first.iter().filter(|((words, ..), _)| once(words)) {
            let Some((at, ink)) = window.ink(words) else { continue };
            if coming.a() >= ink.a() || at == *came {
                continue;
            }
            if let Some(pane) = glass.iter().find(|pane| pane.contains(at)) {
                assert!(pane.contains_rect(*clip), "{words:?} at {at:?} on {pane:?} is cut to {clip:?}");
                checked += 1;
            }
        }
        // The top row's actions among them, and its main button (a fill, no glass) cut to the top row's room for them.
        assert!(checked > 3, "too few coming texts on glass: {checked}");
        let ((_, came, coming), clip) = first.iter().find(|((words, ..), _)| words == "Fetch the forks").expect("no main button");
        assert!(*came != window.ink("Fetch the forks").unwrap().0 && coming.a() < 255, "the main button was not on its way");
        assert!(window.layout().actions.contains_rect(*clip), "the main button is cut to {clip:?}");
    }

    /// Draws one more frame of `window`, on the Last update page with a run under way, and checks that it asks for its
    /// next frame only when the run's clock reaches its next second: never at once, and at most a second later. The
    /// run's clock runs in real time, so the wait must lie between what is left of the second just before the frame and
    /// just after it (as Home's clock is checked), whichever second the frame falls in.
    fn assert_waits_for_the_runs_next_second(window: &mut Running) {
        let rest = |window: &Running| last_screen::next_second(window.session.repos().unwrap().job.as_ref().unwrap());
        let before = rest(window);
        window.frame(0.5, Vec::new());
        let after = rest(window);
        let kept = if after <= before {
            after <= window.delay && window.delay <= before
        } else {
            // A second ended during the frame.
            window.delay <= before || window.delay >= after
        };
        assert!(!window.repaint && kept, "the Last update page asks for a frame in {:?}, its clock in {after:?} to {before:?}", window.delay);
        assert!(window.delay <= std::time::Duration::from_secs(1), "the clock is not kept: {:?}", window.delay);
    }

    /// The window's own overlays, as `--show` opens them (Settings over the demo and over a broken settings file, each
    /// category, the version card in each state, Go to a tool and Help), at rest: each asks for no frame, neither at
    /// once nor later.
    fn panel_shows_at_rest() {
        // Appearance's tiles once their pictures are made: until then a frame looks again a little later.
        crate::baker::wait_for_tile_pictures();
        for name in demo::PANEL_SHOWS {
            let launch = Launch { demo: true, show: Some(name.to_owned()), ..Launch::default() };
            let mut window = Running::new(true, true, Session::start(Err("ignored in a demo".into()), &launch));
            window.pages.panels = Panels::for_launch(&launch);
            for after in [0.0, 0.01, 0.5, 0.5, 0.5] {
                window.frame(after, Vec::new());
            }
            assert!(window.pages.panels.open().is_some() && overlay::is_open(&window.ctx), "{name} is not open");
            assert!(!window.repaint, "{name} at rest asks for frames");
            assert_eq!(window.delay, std::time::Duration::MAX, "{name} at rest asks for a frame later");
        }
    }

    #[test]
    fn every_screen_and_overlay_at_rest_asks_for_no_frame() {
        let shows = std::iter::once(None).chain(demo::SHOWS.iter().map(|(name, _)| Some(*name)));
        for show in shows {
            let mut repos = demo::repos();
            if let Some(name) = show {
                demo::show(&mut repos, name).unwrap();
            }
            let mut window = Running::new(true, true, Session::demo(repos));
            for after in [0.0, 0.01, 0.5, 0.5, 0.5] {
                window.frame(after, Vec::new());
            }
            assert!(!window.repaint, "{} at rest asks for frames", show.unwrap_or("the table"));
        }
        panel_shows_at_rest();
        // (The shows that stand on any page are drawn on each: `the_shows_that_stand_on_any_page_ask_for_no_frame_…`.)
        // Every page the sidebar chooses, one after another, each once its swap is over.
        let (mut window, _) = at_rest(true, true);
        for page in [Page::Home, Page::Queue, Page::LastUpdate, Page::Repositories, Page::Home] {
            window.click(page_row(&window, page).center(), 0.01);
            for after in [0.01, 0.5, 0.5, 0.5] {
                window.frame(after, Vec::new());
            }
            assert_eq!(window.pages.page, page);
            assert!(!window.repaint, "{page:?} at rest asks for frames");
            // Only Home keeps a clock (the time of the fetch); every other page at rest asks for no timed frame either.
            if page != Page::Home {
                assert_eq!(window.delay, std::time::Duration::MAX, "{page:?} at rest asks for a frame later");
            }
        }
        // Home at rest asks for one frame only, timed: when the time of the fetch is next said otherwise (the demo
        // fetched 150 seconds before it started, so within the minute), never at once and never sooner than that. The
        // core's words change on whole seconds: the frame's own wait lies between what it is just before and just after
        // the frame, whichever second the frame falls in.
        let (mut window, _) = at_rest(true, true);
        window.click(page_row(&window, Page::Home).center(), 0.01);
        for after in [0.01, 0.5, 0.5] {
            window.frame(after, Vec::new());
        }
        let change = |window: &Running| window.session.repos().unwrap().fetched_words_change(Instant::now()).unwrap();
        let before = change(&window);
        window.frame(0.5, Vec::new());
        let after = change(&window);
        assert!(!window.repaint, "Home at rest asks for a frame at once");
        assert!(
            after <= window.delay && window.delay <= before && window.delay > theme::SPINNER_FRAME,
            "Home at rest asks for a frame in {:?}, the fetch's words change in {after:?} to {before:?}",
            window.delay
        );
        // Home with nothing fetched has no such clock: no timed frame at all.
        let mut unfetched = Repos::offline(devassist_core::repos::state::testing::test_settings());
        unfetched.hold_work();
        let mut window = Running::new(true, true, Session::demo(unfetched));
        window.pages.page = Page::Home;
        for after in [0.0, 0.01, 0.5, 0.5, 0.5] {
            window.frame(after, Vec::new());
        }
        assert_eq!(window.session.repos().unwrap().fetched_words_change(Instant::now()), None);
        assert!(!window.repaint && window.delay == std::time::Duration::MAX, "Home with nothing fetched asks for a frame: {:?}", window.delay);
        // Home with a run: once its bar has eased in, only its loader asks for frames, one a `SPINNER_FRAME`, never at
        // once; once the run has ended, the loader's frames end too.
        let mut repos = demo::repos();
        demo::show(&mut repos, demo::RUNNING).unwrap();
        let mut window = Running::new(true, true, Session::demo(repos));
        window.pages.page = Page::Home;
        for after in [0.0, 0.01, 0.5, 0.5, 0.5] {
            window.frame(after, Vec::new());
        }
        assert!(!window.repaint, "Home with a run asks for frames at once");
        assert!(window.delay <= theme::SPINNER_FRAME, "the loader asks for no frame: {:?}", window.delay);
        window.session.repos_mut().unwrap().end_held_job(Ok("Updated customer-portal-i18n.".to_owned()));
        window.session.repos_mut().unwrap().hide_job();
        for after in [0.01, 0.5, 0.5, 0.5] {
            window.frame(after, Vec::new());
        }
        assert!(!window.repaint && window.delay > theme::SPINNER_FRAME, "the ended run still asks for frames: {:?}", window.delay);
        // The Queue page with only tasks that wait, no run: nothing turns, nothing asks.
        let mut repos = demo::repos();
        demo::hold_waiting_updates(&mut repos, 3);
        let mut window = Running::new(true, true, Session::demo(repos));
        window.pages.page = Page::Queue;
        for after in [0.0, 0.01, 0.5, 0.5, 0.5] {
            window.frame(after, Vec::new());
        }
        assert!(window.ink(devassist_core::repos::state::WAITS).is_some(), "nothing waits on the Queue page");
        assert!(!window.repaint && window.delay > std::time::Duration::from_secs(1), "the waiting list asks for frames: {:?}", window.delay);
        // The Last update page with the drawing's run under way: only its clock asks, once a second, never at once.
        let mut repos = demo::repos();
        demo::show(&mut repos, demo::PROGRESS_HIDDEN).unwrap();
        let mut window = Running::new(true, true, Session::demo(repos));
        window.pages.page = Page::LastUpdate;
        for after in [0.0, 0.01, 0.5, 0.5] {
            window.frame(after, Vec::new());
        }
        assert_waits_for_the_runs_next_second(&mut window);
        // The run ends while the page shows it: "Show progress" goes in that frame, and no frame is asked for after.
        assert!(window.ink(last_screen::SHOW_PROGRESS).is_some());
        window.session.repos_mut().unwrap().end_held_job(Ok("Updated 2 repositories.".to_owned()));
        window.session.repos_mut().unwrap().hide_job();
        window.frame(0.01, Vec::new());
        assert!(window.ink(last_screen::SHOW_PROGRESS).is_none(), "an ended run still offers its progress");
        for after in [0.5, 0.5, 0.5] {
            window.frame(after, Vec::new());
        }
        assert!(!window.repaint && window.delay > std::time::Duration::from_secs(1), "the ended run's page asks for frames: {:?}", window.delay);
        // The page opened on a run that has ended: no frame at all.
        let mut repos = demo::repos();
        demo::last_ended_well(&mut repos);
        let mut window = Running::new(true, true, Session::demo(repos));
        window.pages.page = Page::LastUpdate;
        for after in [0.0, 0.01, 0.5, 0.5, 0.5] {
            window.frame(after, Vec::new());
        }
        assert!(window.ink(last_screen::SHOW_PROGRESS).is_none() && window.ink("api").is_some(), "not the ended run");
        assert!(!window.repaint && window.delay > std::time::Duration::from_secs(1), "the ended run's page asks for frames: {:?}", window.delay);
    }

    #[test]
    fn the_shows_that_stand_on_any_page_ask_for_no_frame_at_rest_there() {
        // The shows that stand on any page (`Launch::page`): the progress dialog over each of the five pages, and the
        // runs without an overlay on each.
        for name in [demo::PROGRESS, demo::PROGRESS_HIDDEN, demo::RUNNING] {
            for page in Page::ALL {
                let mut repos = demo::repos();
                demo::show(&mut repos, name).unwrap();
                let mut window = Running::new(true, true, Session::demo(repos));
                window.pages.page = page;
                for after in [0.0, 0.01, 0.5, 0.5, 0.5] {
                    window.frame(after, Vec::new());
                }
                assert!(!window.repaint, "{name} on {page:?} at rest asks for frames");
            }
        }
    }

    /// The row of `page` in the sidebar of `window`.
    fn page_row(window: &Running, page: Page) -> egui::Rect {
        shell::page_rows(window.layout().sidebar).into_iter().find(|(at, _)| *at == page).unwrap().1
    }

    /// The events of `l` typed once.
    fn typed_l() -> Vec<egui::Event> {
        let key = |pressed| egui::Event::Key { key: egui::Key::L, physical_key: None, pressed, repeat: false, modifiers: egui::Modifiers::NONE };
        vec![key(true), egui::Event::Text("l".to_owned()), key(false)]
    }

    #[test]
    fn the_queue_badge_counts_what_runs_and_what_waits_in_a_demo_too() {
        let mut window = Running::new(false, true, Session::playing_demo(demo::repos()));
        window.frame(0.0, Vec::new());
        // A run asked of a demo that plays, which its player starts, and one asked after it, which waits.
        window.session.repos_mut().unwrap().update_chosen();
        window.session.tick_at(std::time::Duration::from_secs(11));
        let repos = window.session.repos_mut().unwrap();
        repos.update_all();
        let running = repos.job.as_ref().is_some_and(devassist_core::task::job::Job::running);
        assert!(running && repos.waiting_count() == 1 && repos.running_len() == 2, "not one running and one waiting");
        window.frame(0.01, Vec::new());
        let queue = page_row(&window, Page::Queue);
        assert!(window.inks.iter().any(|(said, at, _)| said == "2" && queue.contains(*at)), "the queue's row shows no 2");
        // The drawing's Home: one running, one waiting, and the badge says 2, as the drawing has it.
        let window = home(|repos| demo::show(repos, demo::RUNNING).unwrap(), Session::demo);
        let queue = page_row(&window, Page::Queue);
        assert!(window.inks.iter().any(|(said, at, _)| said == "2" && queue.contains(*at)), "the drawing's badge is not 2");
    }

    #[test]
    fn the_shared_commands_go_to_a_page_cancel_all_and_show_the_run() {
        let mut repos = demo::repos();
        demo::show(&mut repos, "progress").unwrap();
        repos.hide_job();
        let mut session = Session::demo(repos);
        let mut page = Page::Home;
        apply(vec![shell::Command::Go(Page::Queue)], &mut session, &mut page, &mut Panels::default());
        assert_eq!(page, Page::Queue);
        let mut panels = Panels::default();
        apply(
            vec![
                shell::Command::ShowRun,
                shell::Command::Go(Page::LastUpdate),
                shell::Command::Open(panels::Panel::Settings(panels::Category::Updating)),
            ],
            &mut session,
            &mut page,
            &mut panels,
        );
        assert_eq!(dialogs::which(session.repos().unwrap()), Some(dialogs::Which::Progress));
        assert_eq!(page, Page::Queue, "what came after the dialog opened was done");
        assert_eq!(panels.open(), None, "Settings opened over a dialog");
        // Cancel all: the core asks its run to stop and drops what waits, as Cancel in the progress dialog does.
        // (A demo that plays: its run is the player's to stop, so no git is asked to stop.)
        let mut repos = demo::repos();
        demo::show(&mut repos, "progress").unwrap();
        repos.hide_job();
        let mut asked = Session::playing_demo(repos);
        apply(vec![shell::Command::CancelAll], &mut asked, &mut page, &mut Panels::default());
        assert!(asked.repos().unwrap().job.as_ref().unwrap().cancelling, "the run was not asked to stop");
        // Settings that could not be read: nothing is loaded, yet a page is still gone to; the rest asks nothing.
        let mut broken = Session::Broken("line 1: theme is light, dark or system".to_owned());
        let mut page = Page::Home;
        apply(
            vec![shell::Command::CancelAll, shell::Command::ShowRun, shell::Command::Go(Page::Queue)],
            &mut broken,
            &mut page,
            &mut Panels::default(),
        );
        assert_eq!(page, Page::Queue, "a broken session went to no page");
        // Settings opens and closes also then.
        let mut panels = Panels::default();
        apply(vec![shell::Command::Go(Page::Repositories), shell::Command::Open(panels.settings())], &mut broken, &mut page, &mut panels);
        assert_eq!(panels.open(), Some(panels::Panel::Settings(panels::Category::Appearance)));
        apply(vec![shell::Command::ClosePanel], &mut broken, &mut page, &mut panels);
        assert_eq!(panels.open(), None);
        assert_eq!(page, Page::Repositories);
    }

    #[test]
    fn the_ways_between_pages_follow_the_sidebars_rows() {
        // `way` reads the order of `Page::ALL`: it must be the sidebar's, row by row.
        let rows: Vec<Page> =
            shell::page_rows(shell::layout(egui::vec2(1440.0, 900.0), true, false).sidebar).into_iter().map(|(page, _)| page).collect();
        assert_eq!(rows, Page::ALL, "the sidebar's rows and the pages' order differ");
        for (index, from) in rows.iter().enumerate() {
            for (other, to) in rows.iter().enumerate() {
                let wanted = match index.cmp(&other) {
                    std::cmp::Ordering::Less => Some(Way::Down),
                    std::cmp::Ordering::Greater => Some(Way::Up),
                    std::cmp::Ordering::Equal => None,
                };
                assert_eq!(way(&On::of(*from), &On::of(*to)), wanted, "{from:?} to {to:?}");
            }
        }
    }

    /// A window on Home over the demo set up by `set_up`, at rest, motion off.
    pub(crate) fn home(set_up: impl FnOnce(&mut Repos), session: impl FnOnce(Repos) -> Session) -> Running {
        let mut repos = demo::repos();
        set_up(&mut repos);
        let mut window = Running::new(false, true, session(repos));
        window.pages.page = Page::Home;
        for after in [0.0, 0.1, 0.1] {
            window.frame(after, Vec::new());
        }
        window
    }

    /// Home's plan in `window` as its pages plan it.
    fn home_plan(window: &Running) -> home_screen::Plan {
        home_screen::plan(&window.layout(), &window.session)
    }

    /// The middle of the words `words` in the last frame of `window`, where they were painted (their left end and
    /// centre line for words drawn from their left, as Home draws them) nudged into them.
    fn on_words(window: &Running, words: &str) -> egui::Pos2 {
        let (at, _) = window.ink(words).unwrap_or_else(|| panic!("{words} is not drawn"));
        at + egui::vec2(4.0, 6.0)
    }

    #[test]
    fn open_repositories_goes_to_its_page() {
        for broken in [false, true] {
            let mut window = if broken {
                let mut window = Running::new(false, true, Session::Broken("line 1: theme is light, dark or system".to_owned()));
                window.pages.page = Page::Home;
                window.frame(0.0, Vec::new());
                window.frame(0.1, Vec::new());
                window
            } else {
                home(|_| {}, Session::demo)
            };
            let at = on_words(&window, home_screen::OPEN_REPOSITORIES);
            window.click(at, 0.01);
            window.frame(0.01, Vec::new());
            assert_eq!(window.pages.page, Page::Repositories, "broken {broken}");
        }
    }

    #[test]
    fn home_says_the_cores_words_with_no_clones_and_with_settings_that_failed() {
        let said = |window: &Running| -> Vec<String> { window.inks.iter().map(|(words, ..)| words.clone()).collect() };
        // The drawing's twelve: the core's headline and the time of its fetch, alone on the line under it.
        let window = home(|_| {}, Session::demo);
        let repos = window.session.repos().unwrap();
        assert!(window.ink(&repos.home_headline()).is_some(), "no headline: {:?}", said(&window));
        let (at, _) = window.ink(&repos.fetched_words(Instant::now())).unwrap_or_else(|| panic!("{:?}", said(&window)));
        assert!(home_screen::plan(&window.layout(), &window.session).line.contains(at), "the time of the fetch is not on the line: {at:?}");
        assert!(window.ink(&repos.home_state().0).is_some() && window.ink(devassist_core::repos::state::NOTHING_RUNS).is_some());
        // No clones at all: the core's words, and no "0 of your 0".
        let mut empty = Repos::offline(devassist_core::repos::state::testing::test_settings());
        empty.hold_work();
        let mut window = Running::new(false, true, Session::demo(empty));
        window.pages.page = Page::Home;
        window.frame(0.0, Vec::new());
        window.frame(0.1, Vec::new());
        assert_eq!(window.session.repos().unwrap().home_headline(), "No clones yet");
        let texts = said(&window);
        assert!(texts.iter().filter(|words| *words == "No clones yet").count() >= 2, "the headline and the card's state: {texts:?}");
        assert!(!texts.iter().any(|words| words.contains("0 of your") || words.contains("0 clones")), "{texts:?}");
        // Nothing to fetch: no time of a fetch is said, and the line under the headline says nothing.
        assert!(!texts.iter().any(|words| words.contains("fetched") || words.contains("Fetched")), "{texts:?}");
        let home = home_screen::plan(&window.layout(), &window.session);
        assert!(window.inks.iter().all(|(words, at, _)| words.is_empty() || !home.line.contains(*at)), "{texts:?}");
        // Settings that failed to load: the window's words for it and the reason, the card's button still there.
        let reason = "line 1: theme is light, dark or system";
        let mut window = Running::new(false, true, Session::Broken(reason.to_owned()));
        window.pages.page = Page::Home;
        window.frame(0.0, Vec::new());
        window.frame(0.1, Vec::new());
        let texts = said(&window);
        assert!(window.ink(crate::repos_screen::BROKEN).is_some() && window.ink(reason).is_some(), "{texts:?}");
        assert!(window.ink(home_screen::OPEN_REPOSITORIES).is_some(), "{texts:?}");
        assert!(!texts.iter().any(|words| words.contains("clones are") || words.contains("Fetched") || words.contains("0 clones")), "{texts:?}");
    }

    #[test]
    fn cancel_all_asks_the_core_once_and_is_off_while_cancelling() {
        // A demo that plays: its held run is the player's to stop, so the core marks it cancelling and drops what waits.
        let mut window = home(|repos| demo::show(repos, demo::RUNNING).unwrap(), Session::playing_demo);
        assert!(window.ink(queue_screen::CANCEL_ALL).is_some() && window.ink(queue_screen::CANCELLING).is_none());
        let at = on_words(&window, queue_screen::CANCEL_ALL);
        // A double click: one press.
        window.click(at, 0.01);
        window.click(at, 0.01);
        window.frame(0.01, Vec::new());
        let repos = window.session.repos().unwrap();
        assert!(repos.job.as_ref().is_some_and(|job| job.cancelling), "the run was not asked to stop");
        assert_eq!(repos.waiting_count(), 0, "what waited was not dropped");
        assert!(window.ink(queue_screen::CANCELLING).is_some() && window.ink(queue_screen::CANCEL_ALL).is_none(), "the button does not say so");
        let (_, ink) = window.ink(queue_screen::CANCELLING).unwrap();
        let off = theme::palette(Mode::Light).on_glass.gamma_multiply(theme::BUTTON_OFF_OPACITY);
        assert_eq!(ink, off, "the button is not off");
        // Pressed again while cancelling: nothing more is asked, nothing said.
        let stamp = window.session.repos().unwrap().status_stamp();
        window.click(on_words(&window, queue_screen::CANCELLING), 0.5);
        window.frame(0.01, Vec::new());
        assert_eq!(window.session.repos().unwrap().status_stamp(), stamp, "the core was asked again");
        assert_eq!(window.pages.page, Page::Home);
        // A held demo without a player refuses it and the button stays pressable: a double click is still one press,
        // refused once.
        let mut window = home(|repos| demo::show(repos, demo::RUNNING).unwrap(), Session::demo);
        let stamp = window.session.repos().unwrap().status_stamp();
        let at = on_words(&window, queue_screen::CANCEL_ALL);
        window.click(at, 0.01);
        window.click(at, 0.01);
        window.frame(0.01, Vec::new());
        let repos = window.session.repos().unwrap();
        assert_eq!((repos.status.as_str(), repos.status_stamp()), (devassist_core::repos::state::HELD, stamp + 1), "not refused exactly once");
        assert!(window.ink(queue_screen::CANCEL_ALL).is_some(), "the held core's run is not cancelling");
    }

    #[test]
    fn a_click_on_the_running_row_shows_its_dialog_and_a_waiting_row_does_nothing() {
        let mut window = home(|repos| demo::show(repos, demo::RUNNING).unwrap(), Session::demo);
        assert_eq!(dialogs::which(window.session.repos().unwrap()), None, "the run is not hidden");
        let rows = home_plan(&window).rows;
        assert_eq!(rows.len(), 2);
        let stamp = window.session.repos().unwrap().status_stamp();
        window.click(rows[1].center(), 0.01);
        window.frame(0.01, Vec::new());
        assert_eq!(dialogs::which(window.session.repos().unwrap()), None, "the waiting row showed something");
        assert_eq!(window.session.repos().unwrap().status_stamp(), stamp, "the waiting row asked the core");
        window.click(rows[0].center(), 0.5);
        window.frame(0.01, Vec::new());
        assert_eq!(dialogs::which(window.session.repos().unwrap()), Some(dialogs::Which::Progress), "the running row showed no run");
        assert_eq!(window.pages.page, Page::Home, "the dialog took the window to another page");
    }

    #[test]
    fn a_played_run_over_home_keeps_the_page_and_its_failure_starts_the_next_from_the_dialog() {
        // A demo that plays: "Update all" runs (one of its repositories fails), one update waits behind it.
        let mut window = Running::new(false, true, Session::playing_demo(demo::repos()));
        window.pages.page = Page::Home;
        window.frame(0.0, Vec::new());
        let mut clock = std::time::Duration::from_secs(11);
        window.session.repos_mut().unwrap().update_all();
        window.session.tick_at(clock);
        window.session.repos_mut().unwrap().update_chosen();
        // Its dialog over Home.
        window.session.repos_mut().unwrap().show_job();
        for _ in 0..3 {
            window.frame(0.1, Vec::new());
        }
        let first = window.session.repos().unwrap().job_stamp();
        assert_eq!(
            dialogs::which(window.session.repos().unwrap()),
            Some(dialogs::Which::Progress),
            "the run opened no dialog: {:?} {:?}",
            window.session.repos().unwrap().job.as_ref().map(|job| (job.title.clone(), job.running())),
            window.session.repos().unwrap().status
        );
        assert_eq!((window.pages.page, window.session.repos().unwrap().waiting_count()), (Page::Home, 1));
        // A click through the scrim on Home's "Open Repositories" and on its "Cancel all": the page does neither.
        for words in [home_screen::OPEN_REPOSITORIES, queue_screen::CANCEL_ALL] {
            window.session.repos_mut().unwrap().show_job();
            window.frame(0.1, Vec::new());
            let at = on_words(&window, words);
            window.click(at, 0.1);
            window.frame(0.1, Vec::new());
            let repos = window.session.repos().unwrap();
            assert_eq!(window.pages.page, Page::Home, "{words} through the scrim went to a page");
            assert!(!repos.job.as_ref().unwrap().cancelling && repos.waiting_count() == 1, "{words} through the scrim cancelled");
        }
        // The run plays to its end with its dialog open: it failed, and the dialog holds what waits.
        window.session.repos_mut().unwrap().show_job();
        while window.session.repos().unwrap().job.as_ref().unwrap().running() && clock < std::time::Duration::from_secs(600) {
            clock += std::time::Duration::from_secs(1);
            window.session.tick_at(clock);
        }
        for _ in 0..2 {
            window.frame(0.1, Vec::new());
        }
        let repos = window.session.repos().unwrap();
        assert!(matches!(repos.job.as_ref().unwrap().result, Some(Err(_))), "the played run did not fail");
        assert_eq!(repos.waiting_count(), 1, "what waited did not wait for the failure's dialog");
        let at = on_words(&window, "Close and start the next");
        // Its button starts the next: its dialog opens over the same page, and nothing waits any more.
        window.click(at, 0.1);
        clock += std::time::Duration::from_secs(1);
        window.session.tick_at(clock);
        for _ in 0..2 {
            window.frame(0.1, Vec::new());
        }
        let repos = window.session.repos().unwrap();
        assert!(repos.job_stamp() != first && repos.job.as_ref().is_some_and(devassist_core::task::job::Job::running), "the next did not start");
        assert_eq!(dialogs::which(repos), Some(dialogs::Which::Progress), "the next run's dialog is not shown");
        assert_eq!((window.pages.page, repos.waiting_count(), repos.running_len()), (Page::Home, 0, 1));
    }

    #[test]
    fn the_wheel_over_the_queue_under_a_dialog_moves_nothing() {
        let mut window = queue(
            |repos| {
                demo::queue_run(repos);
                demo::hold_waiting_updates(repos, 200);
            },
            Session::demo,
        );
        window.session.repos_mut().unwrap().show_job();
        window.frame(0.01, Vec::new());
        assert_eq!(dialogs::which(window.session.repos().unwrap()), Some(dialogs::Which::Progress));
        let body = queue_plan(&window).body;
        // Over a part of the list the dialog does not cover.
        let at = pos2(body.left() + 20.0, body.bottom() - 20.0);
        window.frame(0.01, vec![egui::Event::PointerMoved(at), crate::dialogs::testing::wheel(-400.0)]);
        for _ in 0..20 {
            window.frame(0.05, Vec::new());
        }
        assert_eq!(queue_screen::scroll(&window.ctx), 0.0, "the wheel under the dialog moved the list");
    }

    #[test]
    fn a_row_whose_run_ended_under_the_press_does_nothing() {
        for next in [false, true] {
            let mut window = home(|repos| demo::show(repos, demo::RUNNING).unwrap(), Session::demo);
            let row = home_plan(&window).rows[0].center();
            let [moved, down, up] = clicked(row);
            window.frame(0.01, moved);
            window.frame(0.01, down);
            // The run ends between the press and its letting go; with `next`, another run starts in its row.
            let repos = window.session.repos_mut().unwrap();
            repos.end_held_job(Ok("Updated customer-portal-i18n.".to_owned()));
            repos.hide_job();
            if next {
                repos.hold_job(devassist_core::repos::state::update_job(vec!["web".to_owned()], None));
                repos.hide_job();
            }
            let stamp = window.session.repos().unwrap().status_stamp();
            window.frame(0.01, up);
            window.frame(0.01, Vec::new());
            assert_eq!(dialogs::which(window.session.repos().unwrap()), None, "next {next}: the press showed a run");
            assert_eq!(window.session.repos().unwrap().status_stamp(), stamp, "next {next}: the press asked the core");
        }
    }

    /// A window on the Queue page over the demo set up by `set_up`, at rest, motion off.
    pub(crate) fn queue(set_up: impl FnOnce(&mut Repos), session: impl FnOnce(Repos) -> Session) -> Running {
        let mut window = home(set_up, session);
        window.pages.page = Page::Queue;
        for after in [0.0, 0.1, 0.1] {
            window.frame(after, Vec::new());
        }
        window
    }

    /// The Queue page's plan in `window` as its pages plan it.
    fn queue_plan(window: &Running) -> queue_screen::Plan {
        queue_screen::plan(&window.layout(), &window.session)
    }

    /// The events of `key` pressed and let go, without a modifier.
    fn tapped(key: egui::Key) -> Vec<egui::Event> {
        let event = |pressed| egui::Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: egui::Modifiers::NONE };
        vec![event(true), event(false)]
    }

    #[test]
    fn the_queue_lists_the_run_its_items_and_what_waits() {
        let window = queue(demo::queue_run, Session::demo);
        let said = |words: &str| window.ink(words).unwrap_or_else(|| panic!("{words} is not drawn: {:?}", window.inks));
        let repos = window.session.repos().unwrap();
        let job = repos.job.as_ref().unwrap();
        // The head, then the run, its four items in their order, and the two that wait, each under the one before.
        let (head, _) = said(queue_screen::RUNNING_NOW);
        assert!(window.ink(queue_screen::CANCEL_ALL).is_some());
        let mut lines = vec![said(&job.title)];
        lines.extend(demo::QUEUE_RUN.iter().map(|name| said(name)));
        lines.extend(["Update customer-portal-i18n", "Update api"].map(said));
        assert!(head.y < lines[0].0.y, "the head is not over the list");
        for pair in lines.windows(2) {
            assert!(pair[0].0.y < pair[1].0.y, "{lines:?}");
        }
        // The items stand in the run's columns: their names under the run's title, in by the icon's width; their states
        // under the run's words, each in the core's words, a failed one in the danger colour, one that waits in the
        // quiet colour.
        for (name, _) in &lines[1..5] {
            assert_eq!(name.x, lines[0].0.x + theme::QUEUE_ITEM_INSET, "an item does not start under the run's title, in by the icon");
        }
        // The run's row as Home draws it: its words, which say which of how many runs ("3 of 4  …"), and no count of
        // its own, so "of 4" is said once; the waiting rows say so.
        let Some(devassist_core::repos::state::RunState::Now { words, count, .. }) = repos.running_at(0..1).pop().map(|row| row.state) else {
            panic!("no run")
        };
        assert!(count.is_empty() && words.starts_with("3 of 4"), "{words:?} {count:?}");
        assert!(window.ink(&words).is_some(), "{:?}", window.inks);
        let of_four = window.inks.iter().filter(|(said, ..)| said.contains("of 4")).count();
        assert_eq!(of_four, 1, "the run's row says its count twice: {:?}", window.inks);
        // (The run's words: the first text that says them is the run's row's.)
        let run_words = window.inks.iter().find(|(said, ..)| *said == words).map(|(_, at, _)| *at).unwrap();
        let palette = theme::palette(Mode::Light);
        for (item, colour) in job.items.iter().zip([palette.on_glass, palette.danger, palette.on_glass, palette.quiet]) {
            let (at, ink) = said(&item.short_state());
            assert_eq!(ink, colour, "{}: {}", item.name, item.short_state());
            assert_eq!(at.x, run_words.x, "{}: its state is not under the run's words", item.name);
        }
        let waits = window.inks.iter().filter(|(said, ..)| said == devassist_core::repos::state::WAITS).count();
        assert_eq!(waits, 2);
        // The whole page is one frosted sheet: one pane in the panel, the panel (the backdrop under it is the window's).
        let panel = window.layout().panel;
        assert_eq!(window.panes.iter().filter(|pane| panel.contains_rect(**pane)).collect::<Vec<_>>(), [&panel], "{:?}", window.panes);
    }

    #[test]
    fn a_run_of_several_says_its_count_once_on_home() {
        let window = home(demo::queue_run, Session::demo);
        let row = home_plan(&window).rows[0];
        let on_row: Vec<&str> = window.inks.iter().filter(|(_, at, _)| row.contains(*at)).map(|(said, ..)| said.as_str()).collect();
        assert_eq!(on_row.iter().filter(|said| said.contains("of 4")).count(), 1, "{on_row:?}");
        assert!(on_row.iter().any(|said| said.starts_with("3 of 4")), "{on_row:?}");
    }

    #[test]
    fn cancel_all_on_the_queue_is_homes() {
        let home = home(|repos| demo::show(repos, demo::RUNNING).unwrap(), Session::playing_demo);
        let mut window = queue(|repos| demo::show(repos, demo::RUNNING).unwrap(), Session::playing_demo);
        // The same head: "Running now" and "Cancel all" where Home has them in its card's head.
        let (home_head, queue_head) = (home_plan(&home).head, queue_plan(&window).head);
        for words in [queue_screen::RUNNING_NOW, queue_screen::CANCEL_ALL] {
            let (at_home, at_queue) = (home.ink(words).unwrap(), window.ink(words).unwrap());
            assert_eq!(at_home.0 - home_head.min, at_queue.0 - queue_head.min, "{words}");
            assert_eq!(at_home.1, at_queue.1, "{words}");
        }
        // A double click: one press; the run is asked to stop and what waited is dropped.
        let at = on_words(&window, queue_screen::CANCEL_ALL);
        window.click(at, 0.01);
        window.click(at, 0.01);
        window.frame(0.01, Vec::new());
        let repos = window.session.repos().unwrap();
        assert!(repos.job.as_ref().is_some_and(|job| job.cancelling), "the run was not asked to stop");
        assert_eq!(repos.waiting_count(), 0, "what waited was not dropped");
        let (_, ink) = window.ink(queue_screen::CANCELLING).expect("the button does not say so");
        assert_eq!(ink, theme::palette(Mode::Light).on_glass.gamma_multiply(theme::BUTTON_OFF_OPACITY), "the button is not off");
        assert!(window.ink(queue_screen::CANCEL_ALL).is_none());
        // Pressed again while cancelling: nothing more is asked.
        let stamp = window.session.repos().unwrap().status_stamp();
        window.click(on_words(&window, queue_screen::CANCELLING), 0.5);
        window.frame(0.01, Vec::new());
        assert_eq!(window.session.repos().unwrap().status_stamp(), stamp, "the core was asked again");
        // A held demo without a player refuses it, once.
        let mut window = queue(|repos| demo::show(repos, demo::RUNNING).unwrap(), Session::demo);
        let stamp = window.session.repos().unwrap().status_stamp();
        let at = on_words(&window, queue_screen::CANCEL_ALL);
        window.click(at, 0.01);
        window.click(at, 0.01);
        window.frame(0.01, Vec::new());
        let repos = window.session.repos().unwrap();
        assert_eq!((repos.status.as_str(), repos.status_stamp()), (devassist_core::repos::state::HELD, stamp + 1), "not refused exactly once");
        assert_eq!(window.pages.page, Page::Queue);
    }

    #[test]
    fn the_empty_queue_says_so() {
        let window = queue(|_| {}, Session::demo);
        let (at, colour) = window.ink(queue_screen::NOTHING_QUEUED).expect("the empty queue says nothing");
        assert_eq!(colour, theme::palette(Mode::Light).quiet);
        // At the panel's centre (the words are drawn from their top left, around it).
        let panel = window.layout().panel;
        assert!(at.x < panel.center().x && at.y < panel.center().y && panel.center().y - at.y < theme::TEXT * 1.5, "{at:?} in {panel:?}");
        assert!(panel.center().x - at.x < 200.0, "{at:?} in {panel:?}");
        assert!(window.ink(queue_screen::RUNNING_NOW).is_some() && window.ink(queue_screen::CANCEL_ALL).is_none());
        assert!(window.ink(devassist_core::repos::state::NOTHING_RUNS).is_none(), "Home's words on the Queue page");
        // Settings that failed to load: nothing is loaded, nothing runs.
        let mut window = Running::new(false, true, Session::Broken("line 1: theme is light, dark or system".to_owned()));
        window.pages.page = Page::Queue;
        window.frame(0.0, Vec::new());
        window.frame(0.1, Vec::new());
        assert!(window.ink(queue_screen::NOTHING_QUEUED).is_some());
    }

    #[test]
    fn the_list_scrolls_by_wheel_and_keys() {
        let mut window = queue(
            |repos| {
                demo::queue_run(repos);
                demo::hold_waiting_updates(repos, 200);
            },
            Session::demo,
        );
        let plan = queue_plan(&window);
        let (room, total) = (plan.body.height(), plan.outline.total());
        assert_eq!(plan.outline.count(), 1 + 4 + 202);
        let scroll = |window: &Running| queue_screen::scroll(&window.ctx);
        let head = window.ink(queue_screen::RUNNING_NOW);
        let title = window.session.repos().unwrap().job.as_ref().unwrap().title.clone();
        assert_eq!(scroll(&window), 0.0);
        // The keys: a row down and up, a page down and up, the end and the top.
        let steps: [(egui::Key, f32); 7] = [
            (egui::Key::ArrowDown, theme::QUEUE_KEY_STEP),
            (egui::Key::ArrowDown, 2.0 * theme::QUEUE_KEY_STEP),
            (egui::Key::ArrowUp, theme::QUEUE_KEY_STEP),
            (egui::Key::PageDown, room),
            (egui::Key::PageUp, theme::QUEUE_KEY_STEP),
            (egui::Key::End, total - room),
            (egui::Key::Home, 0.0),
        ];
        for (key, wanted) in steps {
            window.frame(0.01, tapped(key));
            window.frame(0.01, Vec::new());
            assert_eq!(scroll(&window), wanted, "{key:?}");
            assert_eq!(window.ink(queue_screen::RUNNING_NOW), head, "{key:?}: the head moved");
            if key == egui::Key::End {
                assert!(window.ink(&title).is_none(), "the run's row is still drawn at the end");
                let installed = &window.session.repos().unwrap().installed;
                let last = format!("Update {}", installed[199 % installed.len()].folder);
                assert!(window.ink(&last).is_some_and(|(at, _)| at.y < plan.body.bottom()), "the last row is not in view");
            }
        }
        assert!(window.ink(&title).is_some(), "back at the top, the run's row is not drawn");
        // The wheel over the list moves it down; over the sidebar it does not.
        let sidebar = window.layout().sidebar.center();
        window.frame(0.01, vec![egui::Event::PointerMoved(sidebar), crate::dialogs::testing::wheel(-200.0)]);
        for _ in 0..30 {
            window.frame(0.05, Vec::new());
        }
        assert_eq!(scroll(&window), 0.0, "the wheel over the sidebar moved the list");
        window.frame(0.01, vec![egui::Event::PointerMoved(plan.body.center()), crate::dialogs::testing::wheel(-200.0)]);
        for _ in 0..30 {
            window.frame(0.05, Vec::new());
        }
        assert!(scroll(&window) > 0.0, "the wheel did not move the list");
        assert_eq!(window.ink(queue_screen::RUNNING_NOW), head, "the head moved with the wheel");
        // Under an open dialog the keys are the dialog's.
        let before = scroll(&window);
        window.session.repos_mut().unwrap().show_job();
        window.frame(0.01, Vec::new());
        window.frame(0.01, tapped(egui::Key::End));
        window.frame(0.01, Vec::new());
        assert_eq!(scroll(&window), before, "a key under the dialog scrolled the list");
    }

    #[test]
    fn a_click_on_the_run_or_one_of_its_items_shows_the_dialog_on_it() {
        let lines = |window: &Running| {
            let plan = queue_plan(window);
            (0..plan.outline.count()).map(|index| plan.line(index, 0.0)).collect::<Vec<_>>()
        };
        // The run's row: its dialog, on the task it shows.
        let mut window = queue(demo::queue_run, Session::demo);
        assert_eq!(dialogs::which(window.session.repos().unwrap()), None, "the run is not hidden");
        let shown = window.session.repos().unwrap().job.as_ref().unwrap().shown();
        window.click(lines(&window)[0].center(), 0.01);
        window.frame(0.01, Vec::new());
        let repos = window.session.repos().unwrap();
        assert_eq!(dialogs::which(repos), Some(dialogs::Which::Progress), "the run's row showed no run");
        assert_eq!(repos.job.as_ref().unwrap().shown(), shown);
        assert_eq!(window.pages.page, Page::Queue, "the dialog took the window to another page");
        // Each item: the dialog on it.
        for item in 0..demo::QUEUE_RUN.len() {
            let mut window = queue(demo::queue_run, Session::demo);
            window.click(lines(&window)[1 + item].center(), 0.01);
            window.frame(0.01, Vec::new());
            let repos = window.session.repos().unwrap();
            assert_eq!(dialogs::which(repos), Some(dialogs::Which::Progress), "item {item} showed no run");
            assert_eq!(repos.job.as_ref().unwrap().shown(), item, "the dialog is not on item {item}");
        }
        // A waiting row: nothing.
        let mut window = queue(demo::queue_run, Session::demo);
        let stamp = window.session.repos().unwrap().status_stamp();
        window.click(lines(&window)[5].center(), 0.01);
        window.frame(0.01, Vec::new());
        assert_eq!(dialogs::which(window.session.repos().unwrap()), None, "the waiting row showed something");
        assert_eq!(window.session.repos().unwrap().status_stamp(), stamp, "the waiting row asked the core");
        // An item whose run ended between the press and its letting go: nothing.
        let mut window = queue(demo::queue_run, Session::demo);
        let [moved, down, up] = clicked(lines(&window)[2].center());
        window.frame(0.01, moved);
        window.frame(0.01, down);
        let repos = window.session.repos_mut().unwrap();
        repos.end_held_job(Ok("Updated 4 repositories.".to_owned()));
        repos.hide_job();
        repos.hold_job(devassist_core::repos::state::update_job(demo::QUEUE_RUN.map(str::to_owned).to_vec(), None));
        repos.hide_job();
        let stamp = window.session.repos().unwrap().status_stamp();
        window.frame(0.01, up);
        window.frame(0.01, Vec::new());
        assert_eq!(dialogs::which(window.session.repos().unwrap()), None, "the press showed the next run");
        assert_eq!(window.session.repos().unwrap().status_stamp(), stamp, "the press asked the core");
    }

    #[test]
    fn a_run_that_ends_under_a_press_on_the_queue_page_shows_nothing() {
        // Pressed on the run's row (line 0) or on one of its items (line 2); the run ends before the press is let go,
        // and with `next` another run of as many items starts in its place.
        for line in [0, 2] {
            for next in [false, true] {
                let mut window = queue(demo::queue_run, Session::demo);
                let at = queue_plan(&window).line(line, 0.0).center();
                let [moved, down, up] = clicked(at);
                window.frame(0.01, moved);
                window.frame(0.01, down);
                let repos = window.session.repos_mut().unwrap();
                repos.end_held_job(Ok("Updated 4 repositories.".to_owned()));
                repos.hide_job();
                if next {
                    repos.hold_job(devassist_core::repos::state::update_job(demo::QUEUE_RUN.map(str::to_owned).to_vec(), None));
                    repos.hide_job();
                }
                let (stamp, picked) = {
                    let repos = window.session.repos().unwrap();
                    (repos.status_stamp(), repos.job.as_ref().and_then(|job| job.picked))
                };
                window.frame(0.01, up);
                window.frame(0.01, Vec::new());
                let repos = window.session.repos().unwrap();
                assert_eq!(dialogs::which(repos), None, "line {line}, next {next}: the press showed a run");
                assert_eq!(repos.status_stamp(), stamp, "line {line}, next {next}: the press asked the core");
                assert_eq!(repos.job.as_ref().and_then(|job| job.picked), picked, "line {line}, next {next}: the press picked a task");
            }
        }
    }

    #[test]
    fn a_click_on_an_item_of_a_scrolled_list_shows_the_item_under_the_pointer() {
        let set_up = |repos: &mut Repos| {
            demo::queue_run(repos);
            demo::hold_waiting_updates(repos, 200);
        };
        // Two rows down: the run's row and the first item are gone above the list, the second item stands half under
        // the head.
        let scrolled = || {
            let mut window = queue(set_up, Session::demo);
            for _ in 0..2 {
                window.frame(0.01, tapped(egui::Key::ArrowDown));
            }
            window.frame(0.01, Vec::new());
            assert_eq!(queue_screen::scroll(&window.ctx), 2.0 * theme::QUEUE_KEY_STEP);
            window
        };
        let scroll = 2.0 * theme::QUEUE_KEY_STEP;
        let plan = queue_plan(&scrolled());
        let second = plan.line(2, scroll);
        assert!(second.top() < plan.body.top() && second.bottom() > plan.body.top(), "{second:?} under {:?}", plan.head);
        // The part of the second item in view, the third and the fourth item: each opens the dialog on itself.
        for (at, item) in [
            (pos2(second.center().x, f32::midpoint(plan.body.top(), second.bottom())), 1),
            (plan.line(3, scroll).center(), 2),
            (plan.line(4, scroll).center(), 3),
        ] {
            let mut window = scrolled();
            window.click(at, 0.01);
            window.frame(0.01, Vec::new());
            let repos = window.session.repos().unwrap();
            assert_eq!(dialogs::which(repos), Some(dialogs::Which::Progress), "item {item} showed no run");
            assert_eq!(repos.job.as_ref().unwrap().shown(), item, "the dialog is not on item {item}");
        }
        // The head over the hidden part of the second item takes the click: nothing is shown. (Further in than egui's
        // reach for the nearest control, 5 points, which would give the press to the item's part in view.)
        let mut window = scrolled();
        window.click(pos2(plan.head.center().x - 200.0, plan.head.bottom() - 10.0), 0.01);
        window.frame(0.01, Vec::new());
        assert_eq!(dialogs::which(window.session.repos().unwrap()), None, "a click on the head showed an item under it");
    }

    #[test]
    fn a_new_runs_list_starts_at_its_top() {
        let mut window = queue(
            |repos| {
                demo::queue_run(repos);
                demo::hold_waiting_updates(repos, 200);
            },
            Session::demo,
        );
        window.frame(0.01, tapped(egui::Key::End));
        window.frame(0.01, Vec::new());
        assert!(queue_screen::scroll(&window.ctx) > 0.0);
        // Left and come back to while the same run goes on: where it was.
        window.pages.page = Page::Home;
        window.frame(0.01, Vec::new());
        window.pages.page = Page::Queue;
        window.frame(0.01, Vec::new());
        let end = queue_screen::scroll(&window.ctx);
        assert!(end > 0.0, "the same run's list did not keep its place");
        // Another run starts: its list from the top, its row in view.
        let repos = window.session.repos_mut().unwrap();
        repos.end_held_job(Ok("Updated 4 repositories.".to_owned()));
        repos.hide_job();
        repos.hold_job(devassist_core::repos::state::update_job(demo::QUEUE_RUN.map(str::to_owned).to_vec(), None));
        repos.hide_job();
        window.frame(0.01, Vec::new());
        assert_eq!(queue_screen::scroll(&window.ctx), 0.0, "the new run's list opened scrolled");
        let title = window.session.repos().unwrap().job.as_ref().unwrap().title.clone();
        assert!(window.ink(&title).is_some(), "the new run's row is not in view");
    }

    /// The core busy deleting api from disk, which has no job, with one update queued behind it.
    fn deleting_with_one_waiting(repos: &mut Repos) {
        devassist_core::repos::state::testing::works_without_a_job(repos, "Removing api…");
        demo::hold_waiting_updates(repos, 1);
    }

    #[test]
    fn work_without_a_job_is_the_first_row_on_home_and_the_queue() {
        for page in [Page::Home, Page::Queue] {
            let mut window =
                if page == Page::Home { home(deleting_with_one_waiting, Session::demo) } else { queue(deleting_with_one_waiting, Session::demo) };
            let row = if page == Page::Home { home_plan(&window).rows[0] } else { queue_plan(&window).line(0, 0.0) };
            // Its row first: the core's words, and nothing else on it (no bar, no count, no words of how far).
            let on_row: Vec<&str> = window.inks.iter().filter(|(_, at, _)| row.contains(*at)).map(|(said, ..)| said.as_str()).collect();
            assert_eq!(on_row, ["Removing api…"], "{page:?}");
            // What waits is under it, and truly waits for the task above.
            let (waits, _) = window.ink(devassist_core::repos::state::WAITS).unwrap_or_else(|| panic!("{page:?}: nothing waits"));
            assert!(waits.y > row.bottom(), "{page:?}: the waiting row is not under it");
            assert!(window.ink(devassist_core::repos::state::NOTHING_RUNS).is_none(), "{page:?}: says nothing runs");
            // The badge counts it, Cancel all is offered, and its loader asks for frames.
            let queue = page_row(&window, Page::Queue);
            assert!(window.inks.iter().any(|(said, at, _)| said == "2" && queue.contains(*at)), "{page:?}: the badge is not 2");
            assert!(window.ink(queue_screen::CANCEL_ALL).is_some(), "{page:?}: no Cancel all");
            assert!(window.delay <= theme::SPINNER_FRAME, "{page:?}: the loader asks for no frame: {:?}", window.delay);
            // A click on it does nothing: there is no dialog to show.
            let stamp = window.session.repos().unwrap().status_stamp();
            window.click(row.center(), 0.01);
            window.frame(0.01, Vec::new());
            assert_eq!(dialogs::which(window.session.repos().unwrap()), None, "{page:?}: a click showed something");
            assert_eq!(window.session.repos().unwrap().status_stamp(), stamp, "{page:?}: a click asked the core");
        }
    }

    #[test]
    fn work_without_a_job_after_a_run_of_several_lists_none_of_that_runs_tasks() {
        let window = queue(
            |repos| {
                demo::queue_run(repos);
                repos.end_held_job(Ok("Updated 4 repositories.".to_owned()));
                repos.hide_job();
                devassist_core::repos::state::testing::works_without_a_job(repos, "Removing api…");
            },
            Session::demo,
        );
        assert_eq!(queue_plan(&window).outline, queue_screen::Outline { run: true, items: 0, waiting: 2 });
        assert!(window.ink("Removing api…").is_some());
        for name in demo::QUEUE_RUN {
            assert!(window.ink(name).is_none(), "the ended run's {name} is listed");
        }
    }

    #[test]
    fn a_run_of_one_shows_no_item_row_on_the_queue_page() {
        let window = queue(|repos| demo::show(repos, demo::RUNNING).unwrap(), Session::demo);
        let job = window.session.repos().unwrap().job.as_ref().unwrap();
        assert_eq!(job.items.len(), 1);
        assert!(window.ink(&job.title).is_some(), "the run's row is not drawn");
        assert!(window.ink(&job.items[0].name).is_none(), "the run of one lists its item");
        assert!(window.ink(&job.items[0].short_state()).is_none(), "the run of one lists its item's state");
        assert_eq!(queue_plan(&window).outline.count(), 2, "the run and the one that waits");
        // A click on the line under the run's row is the waiting row's: nothing.
        let mut window = window;
        window.click(queue_plan(&window).line(1, 0.0).center(), 0.01);
        window.frame(0.01, Vec::new());
        assert_eq!(dialogs::which(window.session.repos().unwrap()), None);
    }

    /// A window on the Last update page over the demo set up by `set_up`, at rest, motion off.
    pub(crate) fn last(set_up: impl FnOnce(&mut Repos), session: impl FnOnce(Repos) -> Session) -> Running {
        let mut window = home(set_up, session);
        window.pages.page = Page::LastUpdate;
        for after in [0.0, 0.1, 0.1] {
            window.frame(after, Vec::new());
        }
        window
    }

    /// The Last update page's places in `window` as its pages plan it.
    fn last_places(window: &Running) -> last_screen::Places {
        let ctx = crate::widgets::tests::context();
        let mut places = None;
        let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, window.size)), ..Default::default() };
        ctx.run_ui(input, |ui| places = last_screen::plan(ui.painter(), &window.layout(), &window.session).places()).drop_without_applying_deltas();
        places.expect("the page shows no run")
    }

    /// The drawing's run (api at 3 of 4 branches, web waiting), its dialog hidden, ended with web failed: a failed task
    /// for the page to show.
    fn ended_with_a_failure(repos: &mut Repos) {
        demo::show(repos, demo::PROGRESS_HIDDEN).unwrap();
        let job = repos.job.as_mut().unwrap();
        job.on(devassist_core::task::job::JobEvent::Done(0, String::new()));
        job.on(devassist_core::task::job::JobEvent::Start(1));
        job.on(devassist_core::task::job::JobEvent::Line("fatal: could not read from remote repository".to_owned(), false));
        job.on(devassist_core::task::job::JobEvent::Failed(1, "the remote hung up".to_owned()));
        job.finish(Err("Updated 1, 1 failed: web".to_owned()), false);
    }

    #[test]
    fn the_last_update_shows_the_runs_tasks_and_the_picked_tasks_output() {
        // How long the run's frames take is read around them: the time drawn is what the run's clock said in one of
        // those frames, whichever second it then was.
        let started = Instant::now();
        let window = last(|repos| demo::show(repos, demo::PROGRESS_HIDDEN).unwrap(), Session::demo);
        let said = |words: &str| window.ink(words).unwrap_or_else(|| panic!("{words} is not drawn: {:?}", window.inks));
        let repos = window.session.repos().unwrap();
        assert_eq!(dialogs::which(repos), None, "the dialog covers the page");
        let job = repos.job.as_ref().unwrap();
        let places = last_places(&window);
        // The title, the dialog's line under it (the core's summary), the time at the right, "Show progress".
        let (title, title_ink) = said(&job.title);
        assert_eq!(title_ink, theme::palette(Mode::Light).on_glass);
        assert!(places.header.contains(title), "{title:?} in {places:?}");
        let (line, line_ink) = said(&job.summary().to_string());
        assert!(line.y > title.y && line_ink == theme::palette(Mode::Light).quiet);
        // Any second from now back to when the frames began (and one more, for a second begun in between).
        let (now, frames) = (job.elapsed(), started.elapsed());
        let times: Vec<String> = (0..=frames.as_secs() + 1)
            .map(|back| devassist_core::task::job::clock(now.saturating_sub(std::time::Duration::from_secs(back))))
            .collect();
        assert!(
            times.iter().any(|time| window.ink(time).is_some_and(|(at, _)| places.clock.contains(at))),
            "none of {times:?} is drawn: {:?}",
            window.inks
        );
        assert!(window.ink(last_screen::SHOW_PROGRESS).is_some_and(|(at, _)| places.button.unwrap().contains(at)));
        // The tasks, in the dialog's look: each name and state in its row, in order.
        let (api, _) = said("api");
        let (web, _) = said("web");
        assert!(places.tasks.contains(api) && places.tasks.contains(web) && api.y < web.y);
        assert_eq!(said(&job.items[1].short_state()).1, theme::palette(Mode::Light).quiet);
        // The shown task's output (api's seven lines), in the output's box, in order; the box is the rest of the panel.
        let lines: Vec<egui::Pos2> = demo::RUN_OUTPUT.iter().map(|line| said(line).0).collect();
        assert!(lines.iter().all(|at| places.output.contains(*at)), "{lines:?} out of {places:?}");
        assert!(lines.windows(2).all(|pair| pair[0].y < pair[1].y));
        let inside = window.layout().panel.shrink(theme::LAST_PAD);
        assert_eq!(places.output.bottom(), inside.bottom());
        // The whole page is one frosted sheet: one pane in the panel, the panel (the backdrop under it is the window's).
        let panel = window.layout().panel;
        assert_eq!(window.panes.iter().filter(|pane| panel.contains_rect(**pane)).collect::<Vec<_>>(), [&panel], "{:?}", window.panes);

        // Ended, with a failure: the failed task is shown (the core's choice), its output, no "Show progress".
        let window = last(ended_with_a_failure, Session::demo);
        let job = window.session.repos().unwrap().job.as_ref().unwrap();
        assert_eq!(job.shown(), 1);
        assert!(window.ink("fatal: could not read from remote repository").is_some(), "{:?}", window.inks);
        assert!(window.ink(demo::RUN_OUTPUT[0]).is_none(), "api's output is shown");
        assert!(window.ink(last_screen::SHOW_PROGRESS).is_none(), "an ended run offers its progress");
        assert!(window.ink(&job.summary().to_string()).is_some_and(|(_, ink)| ink == theme::palette(Mode::Light).quiet));
        assert_eq!(window.ink(&job.items[1].short_state()).map(|(_, ink)| ink), Some(theme::palette(Mode::Light).danger));
    }

    #[test]
    fn picking_a_task_here_picks_it_in_the_dialog_too() {
        let mut window = last(|repos| demo::show(repos, demo::PROGRESS_HIDDEN).unwrap(), Session::demo);
        let places = last_places(&window);
        let row = |index: f32| pos2(places.tasks.center().x, places.tasks.top() + (index + 0.5) * theme::TASK_HEIGHT);
        // A click on web: the core shows web, the page web's output (none yet), the dialog web too.
        let stamp = window.session.repos().unwrap().status_stamp();
        window.click(row(1.0), 0.01);
        window.frame(0.01, Vec::new());
        let job = window.session.repos().unwrap().job.as_ref().unwrap();
        assert_eq!((job.picked, job.shown()), (Some(1), 1));
        assert!(window.ink(demo::RUN_OUTPUT[0]).is_none(), "the page still shows api's output");
        assert_eq!(dialogs::which(window.session.repos().unwrap()), None, "a pick opened the dialog");
        assert_eq!(window.session.repos().unwrap().status_stamp(), stamp, "the core said something");
        // Up: api again; Down: web.
        window.frame(0.01, tapped(egui::Key::ArrowUp));
        window.frame(0.01, Vec::new());
        assert_eq!(window.session.repos().unwrap().job.as_ref().unwrap().shown(), 0);
        assert!(window.ink(demo::RUN_OUTPUT[0]).is_some());
        window.frame(0.01, tapped(egui::Key::ArrowDown));
        window.frame(0.01, Vec::new());
        assert_eq!(window.session.repos().unwrap().job.as_ref().unwrap().shown(), 1);
        // The dialog, shown now, is on web; a pick in it is the page's too.
        window.session.repos_mut().unwrap().show_job();
        window.frame(0.01, Vec::new());
        window.frame(0.01, Vec::new());
        assert_eq!(dialogs::which(window.session.repos().unwrap()), Some(dialogs::Which::Progress));
        assert_eq!(window.session.repos().unwrap().job.as_ref().unwrap().shown(), 1, "the dialog is not on web");
        // Keys under the dialog are the dialog's: Up picks nothing on the page.
        window.frame(0.01, tapped(egui::Key::ArrowUp));
        window.frame(0.01, Vec::new());
        assert_eq!(window.session.repos().unwrap().job.as_ref().unwrap().shown(), 1, "a key under the dialog picked a task");
        window.session.repos_mut().unwrap().pick_job_at(0);
        window.session.repos_mut().unwrap().hide_job();
        window.frame(0.01, Vec::new());
        window.frame(0.01, Vec::new());
        assert!(window.ink(demo::RUN_OUTPUT[0]).is_some(), "the page does not follow the dialog's pick");
    }

    #[test]
    fn with_no_run_the_page_says_the_cores_sentence() {
        let mut window = last(|_| {}, Session::demo);
        let (at, colour) = window.ink(devassist_core::repos::state::NOTHING_UPDATED).expect("the page says nothing");
        assert_eq!(colour, theme::palette(Mode::Light).quiet);
        let panel = window.layout().panel;
        assert!(at.x < panel.center().x && at.y < panel.center().y && panel.center().y - at.y < theme::TEXT * 1.5, "{at:?} in {panel:?}");
        // Drawing it said nothing in the core.
        let stamp = window.session.repos().unwrap().status_stamp();
        for _ in 0..3 {
            window.frame(0.1, Vec::new());
        }
        assert_eq!(window.session.repos().unwrap().status_stamp(), stamp, "drawing the page changed the core");
        assert_ne!(window.session.repos().unwrap().status, devassist_core::repos::state::NOTHING_UPDATED);
        // Keys and clicks do nothing; `l` neither (no run).
        for key in [egui::Key::ArrowDown, egui::Key::ArrowUp] {
            window.frame(0.01, tapped(key));
        }
        window.click(panel.center(), 0.01);
        window.frame(0.01, Vec::new());
        assert_eq!(window.session.repos().unwrap().status_stamp(), stamp);
        // Settings that failed to load: the same sentence.
        let mut window = Running::new(false, true, Session::Broken("line 1: theme is light, dark or system".to_owned()));
        window.pages.page = Page::LastUpdate;
        window.frame(0.0, Vec::new());
        window.frame(0.1, Vec::new());
        assert!(window.ink(devassist_core::repos::state::NOTHING_UPDATED).is_some());
    }

    #[test]
    fn show_progress_and_l_show_the_run_and_the_wheel_scrolls_the_output() {
        // "Show progress": the dialog, over this page.
        let mut window = last(|repos| demo::show(repos, demo::PROGRESS_HIDDEN).unwrap(), Session::demo);
        window.click(last_places(&window).button.unwrap().center(), 0.01);
        window.frame(0.01, Vec::new());
        assert_eq!(dialogs::which(window.session.repos().unwrap()), Some(dialogs::Which::Progress));
        assert_eq!(window.pages.page, Page::LastUpdate);
        // `l`, also with the run ended: the dialog.
        for set_up in [|repos: &mut Repos| demo::show(repos, demo::PROGRESS_HIDDEN).unwrap(), ended_with_a_failure] {
            let mut window = last(set_up, Session::demo);
            window.frame(0.01, typed_l());
            window.frame(0.01, Vec::new());
            assert_eq!(dialogs::which(window.session.repos().unwrap()), Some(dialogs::Which::Progress));
        }
        // 500 lines: only the lines the box shows are laid out, the newest at the bottom; the wheel scrolls them back,
        // the core knowing how many the box shows.
        let mut window = last(
            |repos| {
                demo::show(repos, demo::PROGRESS_HIDDEN).unwrap();
                let job = repos.job.as_mut().unwrap();
                for line in 0..600 {
                    job.on(devassist_core::task::job::JobEvent::Line(format!("api line {line}"), false));
                }
            },
            Session::demo,
        );
        let output = last_places(&window).output;
        let drawn = |window: &Running| window.inks.iter().filter(|(said, ..)| said.starts_with("api line ")).count();
        let view = window.session.repos().unwrap().job.as_ref().unwrap().view;
        // (More lines than the dialog's seven: the page's output is taller than the dialog's.)
        assert!(view > theme::OUTPUT_ROWS && drawn(&window) == view, "{view} lines shown, {} laid out", drawn(&window));
        assert!(window.ink("api line 599").is_some_and(|(at, _)| output.contains(at)));
        window.frame(0.01, vec![egui::Event::PointerMoved(output.center())]);
        for _ in 0..10 {
            window.frame(0.01, vec![crate::dialogs::testing::wheel(60.0)]);
        }
        for _ in 0..20 {
            window.frame(0.05, Vec::new());
        }
        let scroll = window.session.repos().unwrap().job.as_ref().unwrap().scroll;
        assert!(scroll > 0, "the wheel did not scroll the output");
        assert!(window.ink("api line 599").is_none() && drawn(&window) == view, "{scroll}");
        // To the oldest line kept (500 of them), and no further.
        for _ in 0..200 {
            window.frame(0.01, vec![crate::dialogs::testing::wheel(400.0)]);
        }
        for _ in 0..20 {
            window.frame(0.05, Vec::new());
        }
        assert_eq!(window.session.repos().unwrap().job.as_ref().unwrap().scroll, 500 - view);
        assert!(window.ink("api line 100").is_some(), "the oldest line kept is not in view");
        // Twelve tasks, more than the list's six rows: the wheel over the list moves it, and leaves the output alone.
        let mut window = last(
            |repos| {
                let names = (0..12).map(|index| format!("repo-{index:02}")).collect();
                repos.hold_job(devassist_core::task::job::Job::new("Updating 12 repositories", names, 0));
                repos.hide_job();
            },
            Session::demo,
        );
        let tasks = last_places(&window).tasks;
        assert!(window.ink("repo-00").is_some() && window.ink("repo-11").is_none());
        window.frame(0.01, vec![egui::Event::PointerMoved(tasks.center())]);
        for _ in 0..20 {
            window.frame(0.01, vec![crate::dialogs::testing::wheel(-200.0)]);
        }
        for _ in 0..20 {
            window.frame(0.05, Vec::new());
        }
        assert!(window.ink("repo-11").is_some_and(|(at, _)| tasks.contains(at)), "the list did not move to its end");
        assert_eq!(window.session.repos().unwrap().job.as_ref().unwrap().scroll, 0, "the wheel over the list scrolled the output");
    }

    #[test]
    fn the_page_fills_its_output_after_the_dialog_was_scrolled_back_to_the_oldest_line() {
        // api wrote 600 lines, 500 kept; its dialog (a view of seven) was scrolled back to the oldest, then hidden.
        let window = last(
            |repos| {
                demo::show(repos, demo::PROGRESS_HIDDEN).unwrap();
                let job = repos.job.as_mut().unwrap();
                for line in 0..600 {
                    job.on(devassist_core::task::job::JobEvent::Line(format!("api line {line}"), false));
                }
                repos.set_job_view(theme::OUTPUT_ROWS);
                repos.scroll_job(1000);
                assert_eq!(repos.job.as_ref().unwrap().scroll, 500 - theme::OUTPUT_ROWS);
            },
            Session::demo,
        );
        // The page's taller box: as many lines as it shows, from the oldest kept down, the last in its last row; no
        // empty row under them.
        let job = window.session.repos().unwrap().job.as_ref().unwrap();
        let view = job.view;
        assert!(view > theme::OUTPUT_ROWS, "the page's box is no taller than the dialog's: {view}");
        assert_eq!(job.scroll, 500 - view, "the scroll was not pulled down to the taller view");
        let drawn: Vec<(String, egui::Pos2)> =
            window.inks.iter().filter(|(said, ..)| said.starts_with("api line ")).map(|(said, at, _)| (said.clone(), *at)).collect();
        let said: Vec<&str> = drawn.iter().map(|(said, _)| said.as_str()).collect();
        let wanted: Vec<String> = (100..100 + view).map(|line| format!("api line {line}")).collect();
        assert_eq!(said, wanted, "not the oldest lines kept, as many as fit");
        let output = last_places(&window).output;
        let step = theme::OUTPUT_LINE + theme::OUTPUT_GAP;
        let last = drawn.last().unwrap().1;
        assert!(last.y + step > output.bottom() - theme::OUTPUT_PAD - theme::OUTPUT_LINE, "an empty row under {last:?} in {output:?}");
    }

    /// Turns the wheel over the Last update page's output of `window` back by `points` and lets the turn settle.
    fn wheel_back_output(window: &mut Running, points: f32) {
        let output = last_places(window).output;
        window.frame(0.01, vec![egui::Event::PointerMoved(output.center())]);
        window.frame(0.01, vec![crate::dialogs::testing::wheel(points)]);
        for _ in 0..20 {
            window.frame(0.05, Vec::new());
        }
    }

    #[test]
    fn the_last_update_page_never_shows_empty_rows_while_its_run_prints() {
        use devassist_core::task::job::JobEvent;
        let drawn = |window: &Running, from: &str| window.inks.iter().filter(|(said, ..)| said.starts_with(from)).count();
        // api has printed its 500 kept lines; the person reads back to the oldest of them while api goes on printing.
        let mut window = last(
            |repos| {
                demo::show(repos, demo::PROGRESS_HIDDEN).unwrap();
                for line in 0..500 {
                    repos.held_job_event(JobEvent::Line(format!("api line {line}"), false));
                }
            },
            Session::demo,
        );
        let view = window.session.repos().unwrap().job.as_ref().unwrap().view;
        assert!(view > theme::OUTPUT_ROWS, "{view}");
        wheel_back_output(&mut window, 40_000.0);
        assert_eq!(window.session.repos().unwrap().job.as_ref().unwrap().scroll, 500 - view, "not at the oldest line");
        for line in 0..60 {
            window.session.repos_mut().unwrap().held_job_event(JobEvent::Line(format!("api more {line}"), false));
            window.frame(0.01, Vec::new());
            let job = window.session.repos().unwrap().job.as_ref().unwrap();
            assert!(job.scroll <= 500 - view, "after {} more: scrolled past the oldest line, {}", line + 1, job.scroll);
            assert_eq!(drawn(&window, "api "), view, "after {} more lines: empty rows", line + 1);
        }
        // api failed early, web prints last; the person reads 100 lines back in web's output. The run ends: the page
        // shows api's output, the first failure, from its newest line.
        let mut window = last(
            |repos| {
                demo::show(repos, demo::PROGRESS_HIDDEN).unwrap();
                repos.held_job_event(JobEvent::Failed(0, "the remote hung up".to_owned()));
                repos.held_job_event(JobEvent::Start(1));
                for line in 0..200 {
                    repos.held_job_event(JobEvent::Line(format!("web line {line}"), false));
                }
            },
            Session::demo,
        );
        wheel_back_output(&mut window, 100.0 * (theme::OUTPUT_LINE + theme::OUTPUT_GAP));
        let job = window.session.repos().unwrap().job.as_ref().unwrap();
        assert!(job.scroll > 50 && job.shown() == 1, "not scrolled back in web's output: {}", job.scroll);
        window.session.repos_mut().unwrap().end_held_job(Err("Updated 0, 1 failed: api".to_owned()));
        window.frame(0.01, Vec::new());
        assert_eq!(window.session.repos().unwrap().job.as_ref().unwrap().shown(), 0, "the first failure is not shown");
        for line in demo::RUN_OUTPUT {
            assert!(window.ink(line).is_some(), "api's {line:?} is not drawn: {:?}", window.inks);
        }
    }

    #[test]
    fn under_the_dialog_the_page_shows_a_full_output_and_asks_for_the_frame_that_follows_its_view() {
        use devassist_core::task::job::JobEvent;
        // api's 500 lines; its dialog (a view of seven) is scrolled back to the oldest line, over the Last update page.
        let mut window = last(
            |repos| {
                demo::show(repos, demo::PROGRESS_HIDDEN).unwrap();
                for line in 0..500 {
                    repos.held_job_event(JobEvent::Line(format!("api line {line}"), false));
                }
            },
            Session::demo,
        );
        let view = window.session.repos().unwrap().job.as_ref().unwrap().view;
        let repos = window.session.repos_mut().unwrap();
        repos.show_job();
        repos.set_job_view(theme::OUTPUT_ROWS);
        repos.scroll_job(1000);
        window.frame(0.01, Vec::new());
        window.frame(0.01, Vec::new());
        assert_eq!(dialogs::which(window.session.repos().unwrap()), Some(dialogs::Which::Progress));
        // Behind the scrim the page's taller box is full: the oldest lines it can show from, none empty.
        let page: Vec<String> = window.inks.iter().filter(|(said, ..)| said.starts_with("api line ")).map(|(said, ..)| said.clone()).collect();
        assert!(page.len() >= view, "the page behind the dialog shows {} of {view} lines", page.len());
        // The dialog closes (motion off): in the next frame the core takes the page's view, and the frame that shows it
        // is asked for then, though the overlay may still count as open in that frame.
        window.session.repos_mut().unwrap().hide_job();
        window.frame(0.01, Vec::new());
        assert_eq!(window.session.repos().unwrap().job.as_ref().unwrap().view, view);
        assert!(window.repaint, "the page told the core its view as the dialog closed and asked for no frame");
    }

    #[test]
    fn the_page_asks_for_the_frame_after_it_told_the_core_its_view_and_for_no_other() {
        // An ended run at rest on the Last update page, no dialog: nothing asks for a frame but the page itself.
        let mut window = last(demo::last_ended_well, Session::demo);
        for after in [0.5, 0.5] {
            window.frame(after, Vec::new());
        }
        let view = window.session.repos().unwrap().job.as_ref().unwrap().view;
        assert!(!window.repaint && window.delay == std::time::Duration::MAX, "the ended run's page is not at rest: {:?}", window.delay);
        // The core holds another view (as a dialog leaves it): the page tells it its own and asks for the next frame.
        window.session.repos_mut().unwrap().set_job_view(theme::OUTPUT_ROWS);
        window.frame(0.01, Vec::new());
        assert!(window.repaint, "the page told the core its view and asked for no frame");
        assert_eq!(window.session.repos().unwrap().job.as_ref().unwrap().view, view);
        // (egui runs one frame more after a frame that asked for the next.)
        for _ in 0..2 {
            window.frame(0.01, Vec::new());
        }
        assert!(!window.repaint, "the page asks again once the core has its view");
    }

    #[test]
    fn a_runs_dialog_over_the_last_update_page_lets_the_window_rest() {
        // Ended (failed, so the dialog stays) and shown over the page: no frame at all.
        let mut window = last(ended_with_a_failure, Session::demo);
        window.session.repos_mut().unwrap().show_job();
        for after in [0.01, 0.5, 0.5, 0.5] {
            window.frame(after, Vec::new());
        }
        assert_eq!(dialogs::which(window.session.repos().unwrap()), Some(dialogs::Which::Progress));
        assert!(
            !window.repaint && window.delay == std::time::Duration::MAX,
            "the ended run's dialog over the page asks for frames: {:?}",
            window.delay
        );
        // Running: no frame sooner than the loader's.
        let mut window = last(|repos| demo::show(repos, demo::PROGRESS_HIDDEN).unwrap(), Session::demo);
        window.session.repos_mut().unwrap().show_job();
        for after in [0.01, 0.5, 0.5, 0.5] {
            window.frame(after, Vec::new());
        }
        assert_eq!(dialogs::which(window.session.repos().unwrap()), Some(dialogs::Which::Progress));
        assert!(!window.repaint, "the running run's dialog over the page asks for a frame at once");
    }

    #[test]
    fn l_shows_a_hidden_run_on_every_page() {
        for page in Page::ALL {
            for how in ["l", "a click on the status bar"] {
                let mut repos = demo::repos();
                demo::show(&mut repos, "progress").unwrap();
                repos.hide_job();
                let mut window = Running::new(false, true, Session::demo(repos));
                window.pages.page = page;
                for after in [0.0, 0.1] {
                    window.frame(after, Vec::new());
                }
                assert_eq!(dialogs::which(window.session.repos().unwrap()), None, "the run is not hidden");
                if how == "l" {
                    window.frame(0.01, typed_l());
                } else {
                    window.click(window.layout().status.center(), 0.01);
                }
                window.frame(0.01, Vec::new());
                assert_eq!(dialogs::which(window.session.repos().unwrap()), Some(dialogs::Which::Progress), "{how} on {page:?} showed no run");
                assert_eq!(window.pages.page, page, "{how} on {page:?} went to another page");
            }
        }
        // Without a run, `l` shows nothing, and on every page the core says so, as on the Repositories table.
        for page in Page::ALL {
            let (mut window, _) = at_rest(false, true);
            window.pages.page = page;
            window.frame(0.01, Vec::new());
            window.frame(0.01, typed_l());
            window.frame(0.01, Vec::new());
            let repos = window.session.repos().unwrap();
            assert_eq!(dialogs::which(repos), None, "{page:?}");
            assert_eq!(repos.status, devassist_core::repos::state::NOTHING_UPDATED, "{page:?}: `l` said nothing");
        }
    }

    #[test]
    fn with_motion_off_a_page_change_draws_the_new_page_at_once() {
        let (mut window, _) = at_rest(false, true);
        for page in [Page::Queue, Page::Home, Page::LastUpdate, Page::Repositories, Page::Queue] {
            window.click(page_row(&window, page).center(), 0.01);
            window.frame(0.01, Vec::new());
            let first = (window.ink("Repository"), window.ink(queue_screen::NOTHING_QUEUED));
            assert_eq!(window.pages.page, page);
            assert!(window.pages.swap.ghost().is_none(), "{page:?}: a ghost of the page before");
            assert_eq!((first.0.is_some(), first.1.is_some()), (page == Page::Repositories, page == Page::Queue), "{page:?}: what is drawn");
            window.frame(0.5, Vec::new());
            assert_eq!((window.ink("Repository"), window.ink(queue_screen::NOTHING_QUEUED)), first, "{page:?}: not at once where it rests");
            window.frame(0.5, Vec::new());
            assert!(!window.repaint, "{page:?}: frames asked for at rest");
        }
    }

    #[test]
    fn a_page_lower_in_the_sidebar_comes_from_below_and_a_higher_one_from_above() {
        let forks = || On::Forks("api".to_owned());
        assert_eq!(way(&On::Table, &On::Queue), Some(Way::Down));
        assert_eq!(way(&On::Queue, &On::Table), Some(Way::Up));
        assert_eq!(way(&On::Home, &On::Queue), Some(Way::Down));
        assert_eq!(way(&On::LastUpdate, &On::Home), Some(Way::Up));
        assert_eq!(way(&On::Queue, &On::LastUpdate), Some(Way::Down));
        assert_eq!(way(&forks(), &On::Home), Some(Way::Up), "the forks are on the Repositories page");
        assert_eq!(way(&On::Queue, &forks()), Some(Way::Up));
        assert_eq!(way(&On::Table, &forks()), Some(Way::Deeper));
        assert_eq!(way(&forks(), &On::Table), Some(Way::Back));
        assert_eq!(way(&On::Home, &On::Home), None);
        assert_eq!(way(&forks(), &On::Forks("web".to_owned())), None);
        // Seen: the table's head and the empty queue's sentence, and a row of the sidebar, which never moves.
        let words = [queue_screen::NOTHING_QUEUED, "Repository", "Home"];
        let go = |page: Page| move |window: &mut Running| window.click(page_row(window, page).center(), 0.01);
        let mut seen = Vec::new();
        for motion in [false, true] {
            let (mut window, before) = at_rest(motion, true);
            let sidebar = window.ink("Home");
            let down = swap_frames(&mut window, go(Page::Queue), &words);
            let up = swap_frames(&mut window, go(Page::Repositories), &words);
            for (frame, look) in down.1.iter().chain(&down.2).chain(&up.1).chain(&up.2).enumerate() {
                assert_eq!(look.0[2], sidebar, "frame {frame}: the sidebar's row moved");
            }
            seen.push((down, up, crate::baker::bakes() - before));
        }
        let [(still_down, still_up, still_bakes), (moving_down, moving_up, moving_bakes)] = &seen[..] else { unreachable!() };
        assert_eq!(moving_bakes, still_bakes, "motion baked more glass");
        a_swap(still_down, moving_down, Way::Down, (0, 1));
        a_swap(still_up, moving_up, Way::Up, (1, 0));
    }

    #[test]
    fn a_window_that_opens_on_the_forks_shows_them_at_once() {
        let words = ["Fork", "Repositories"];
        let open = |motion: bool| {
            let mut repos = demo::repos();
            demo::show(&mut repos, "forks").unwrap();
            let mut window = Running::new(motion, true, Session::demo(repos));
            [0.0, 0.01, 0.05].map(|after| {
                window.frame(after, Vec::new());
                words.map(|words| window.ink(words))
            })
        };
        let (still, moving) = (open(false), open(true));
        assert!(still.iter().flatten().all(Option::is_some));
        assert_eq!(moving, still, "the forks came in the window's first frames");
    }
}
