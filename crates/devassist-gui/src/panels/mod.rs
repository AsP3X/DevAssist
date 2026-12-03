//! The overlays that belong to the window and not to a mode of the core's `Repos`: Settings ([`settings`]), Go to a
//! tool and Help. They open also when the settings file has a mistake and nothing is loaded.
//!
//! [`Panels`] says which one is open. It is changed by the window's own presses and keys (the sidebar's foot rows,
//! `,` on every page: [`crate::shell::Command::Open`]) and by the panel itself (Esc, a click on the scrim, its close
//! button). [`sync`] is the one bridge from it to the overlay, as `dialogs::sync` is for the core's mode: in the frame
//! a panel is first asked for, it opens the overlay (`overlay::open`); once none is asked for, the panel is no longer
//! shown and the overlay closes.
//!
//! Each frame runs [`before`] (before the bake: the panel's place, so its glass is baked there) and [`after`] (after
//! the screen: the panel itself and what a person did in it), beside the dialogs' own (`dialogs::before`, `after`). A
//! panel opened after the bake (a click on the sidebar's row) has only its shield in that frame, as a dialog does, and
//! is drawn whole in the next, asked for at once. The panel is one part of the overlay ([`part_id`]): with motion on it
//! springs open as a dialog does, and its last picture fades out under what comes next.
//!
//! A panel never opens over a dialog of the core's (but for a hidden run, which is no dialog): the keys and presses that
//! would open one are not heard under a dialog, and should the core's workers open a dialog while a panel is open, the
//! panel closes and the dialog has the overlay. Under an open panel the screen hears no key, so no dialog opens under
//! it.
//!
//! Settings is drawn with its categories, Appearance ([`appearance`]), GitHub ([`github`]), Updating ([`updating`]) and
//! `DevAssist` ([`devassist`], with the version card of [`version`]). A text field of GitHub, Updating or `DevAssist`
//! that holds something not saved when Settings closes, shows another category, gives way to Go to a tool or to a
//! dialog of the core's is saved when it is right and dropped when it is not ([`after`] settles it).
//!
//! Go to a tool ([`Panel::Palette`], [`palette`]) opens with the palette key (`palette_key` in the settings; the
//! default, Ctrl-P, while the settings file has a mistake), from the sidebar's row and from Home's field; the same key
//! closes it. Opened over Settings, it takes Settings' place. Help ([`Panel::Help`], [`help`]) opens with `?` on every
//! page (not while a text field has the keyboard), from the sidebar's row and from Go to a tool; `?`, Esc, Enter and
//! its "Close" close it.
//!
//! [`Panels`] also keeps the window's updater ([`version::Version`]), not the session: "Read it again" makes a new
//! session, and a download under way must not be lost with the old one.

pub mod appearance;
pub mod devassist;
pub mod github;
pub mod help;
pub mod palette;
mod rows;
mod settings;
pub mod updating;
pub mod version;

use egui::{Context, Event, Id, LayerId, Modifiers};

pub use self::settings::{Places, places};
use crate::assets::Icon;
use crate::baker::{Drawn, Want};
use crate::dialogs;
use crate::launch::{Overrides, Shown};
use crate::overlay;
use crate::session::{Reload, Session};
use crate::shell::{Command, Page};
use crate::theme;

/// The keys the window hears on every page before the page does ([`hear`]), with their words in Help (`crate::keys`).
/// The palette key is the settings' own, listed apart (`crate::keys::PALETTE_WORDS`).
pub(crate) const KEYS: [(&str, &str); 2] = [("?", "show these keys, or close them"), (",", "settings: appearance, GitHub, updating, DevAssist")];

/// A category of Settings, in the order its column lists them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Category {
    /// The theme, the backdrop and its blur.
    #[default]
    Appearance,
    /// The accounts, the pinned repositories, how clones are fetched and the pull requests kept.
    GitHub,
    /// How often the watched repositories are pulled.
    Updating,
    /// The version, the look for a newer one, the window's title and the settings file.
    DevAssist,
}

impl Category {
    /// Every category, in the column's order.
    pub const ALL: [Category; 4] = [Category::Appearance, Category::GitHub, Category::Updating, Category::DevAssist];

    /// Its name in the column.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Category::Appearance => "Appearance",
            Category::GitHub => "GitHub",
            Category::Updating => "Updating",
            Category::DevAssist => "DevAssist",
        }
    }

    /// Its icon in the column, as the drawing has it.
    #[must_use]
    pub fn icon(self) -> Icon {
        match self {
            Category::Appearance => Icon::Palette,
            Category::GitHub => Icon::GitFork,
            Category::Updating => Icon::ArrowDownToLine,
            Category::DevAssist => Icon::Wrench,
        }
    }

    /// Its place in the column, from 0.
    #[must_use]
    pub fn index(self) -> usize {
        Category::ALL.iter().position(|category| *category == self).unwrap_or_default()
    }

    /// The category `by` places below it (above, when negative): kept at the first and the last, or round from one end
    /// to the other when `round`.
    #[must_use]
    pub fn step(self, by: isize, round: bool) -> Category {
        let count = Category::ALL.len().cast_signed();
        let at = self.index().cast_signed() + by;
        let at = if round { at.rem_euclid(count) } else { at.clamp(0, count - 1) };
        Category::ALL[at.cast_unsigned()]
    }
}

/// An overlay of the window's own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Panel {
    /// Settings, on this category.
    Settings(Category),
    /// Go to a tool: a list of pages and settings that narrows as you type ([`palette`]).
    Palette,
    /// The window's keys ([`help`]).
    Help,
}

/// Which of the window's overlays is open, and what each keeps between frames; and the window's updater.
#[derive(Debug, Default)]
pub struct Panels {
    /// The panel the window shows, if any.
    open: Option<Panel>,
    /// The panel [`sync`] last saw asked for: the overlay is opened once a new one is asked for.
    synced: Option<Panel>,
    /// The category Settings showed last: Settings opens on it again.
    category: Category,
    /// Where "Read it again" reads the settings file, and which file "Open the settings file" opens.
    reload: Reload,
    /// What the last press of "Open the settings file" or of a setting could not do (the core's sentence), said under
    /// the detail until Settings closes.
    said: Option<String>,
    /// What the command line set of the look: those controls of Appearance are off.
    overrides: Overrides,
    /// How far the detail is scrolled down, in points: back at the top when the category changes or Settings closes.
    scroll: f32,
    /// GitHub's fields (accounts, pinned repositories).
    github: github::State,
    /// Updating's field of minutes.
    updating: updating::Draft,
    /// `DevAssist`'s title field and the scroll of the card's lines.
    devassist: devassist::State,
    /// The window's updater and what the card's last press could not do.
    version: version::Version,
    /// Go to a tool: what was typed and the highlighted row.
    palette: palette::State,
    /// How far Help's list is scrolled down, in points: back at the top each time Help opens.
    help: f32,
    /// Help's list as last placed: placed again only when the window, the page, the palette key or the pixels per point
    /// change. It keeps no laid-out text: that lives only as long as egui's font atlas.
    help_list: help::Kept,
}

impl Panels {
    /// No panel open; `reload` says where Settings reads the settings file again and which file it opens.
    #[must_use]
    pub fn new(reload: Reload) -> Panels {
        Panels { reload, ..Panels::default() }
    }

    /// The panels a window started with `launch` begins with: Settings open in a demo shown with `--show settings` or
    /// `--show settings-broken` (on Appearance), `--show settings-github` (on GitHub), `--show settings-updating` (on
    /// Updating), `--show settings-devassist` or one of the `--show version-…` (on `DevAssist`, its updater held in what
    /// the show says: `demo::version_shown`); Go to a tool open with `--show palette`; Help open with `--show help`;
    /// reading and opening the file `--config` names (else the usual one), nothing in a demo. The updater is held until
    /// [`Panels::start_update`].
    #[must_use]
    pub fn for_launch(launch: &crate::launch::Launch) -> Panels {
        let mut panels = Panels { overrides: launch.overrides(), ..Panels::new(Reload::of(launch)) };
        let shown = launch.show.as_deref().filter(|name| launch.demo && crate::demo::PANEL_SHOWS.contains(name));
        if shown == Some(crate::demo::PALETTE) {
            panels.ask(Panel::Palette);
        } else if shown == Some(crate::demo::HELP) {
            panels.ask(Panel::Help);
        } else if let Some(name) = shown {
            let held = crate::demo::version_shown(name);
            let category = match name {
                crate::demo::SETTINGS_GITHUB => Category::GitHub,
                crate::demo::SETTINGS_UPDATING => Category::Updating,
                _ if held.is_some() => Category::DevAssist,
                _ => Category::Appearance,
            };
            if let Some(state) = held {
                panels.hold_version(state);
            }
            panels.ask(Panel::Settings(category));
        }
        panels
    }

    /// Starts the updater of a window started with `launch` over `session` (`version::start_for`): in a window that is
    /// looked at, the core's own, which clears away what an update left and looks quietly when the settings say so and
    /// `--no-update-check` was not given; held (as it is) in a demo, a picture and a frame log.
    pub fn start_update(&mut self, launch: &crate::launch::Launch, session: &Session) {
        if version::start_for(launch, session) != version::Start::Held {
            self.version = version::Version::start(launch, session);
        }
    }

    /// Holds the updater in `state`: it never looks or installs (a demo's version card, a picture of it).
    pub fn hold_version(&mut self, state: devassist_core::update::UpdateState) {
        self.version = version::Version::held(state);
    }

    /// The window's updater.
    #[must_use]
    pub fn version(&self) -> &version::Version {
        &self.version
    }

    /// The window's updater, for the tests.
    #[cfg(test)]
    pub(crate) fn version_mut(&mut self) -> &mut version::Version {
        &mut self.version
    }

    /// The news about a newer version for the status bar's right end, while there is one ("Version 9.0.0 is out").
    #[must_use]
    pub fn version_notice(&self) -> Option<String> {
        self.version.notice()
    }

    /// Takes in what the updater's threads sent: whether something changed, and how soon to look again
    /// (`version::Version::tick`).
    pub fn tick_version(&mut self) -> (bool, Option<std::time::Duration>) {
        self.version.tick()
    }

    /// For a window that closes: tells the updater so, so no update starts moving files from now on, then waits for a
    /// move already under way, at most a few seconds (`version::Version::wait_for_swap`). Gives whether no move is left.
    #[must_use]
    pub fn wait_for_swap(&self) -> bool {
        self.version.wait_for_swap()
    }

    /// The panel the window shows, if any.
    #[must_use]
    pub fn open(&self) -> Option<Panel> {
        self.open
    }

    /// Settings, on the category it showed last (Appearance the first time).
    #[must_use]
    pub fn settings(&self) -> Panel {
        Panel::Settings(self.category)
    }

    /// Asks for `panel`, in the place of the one open. Go to a tool opens empty, its highlight on the page the window is
    /// on; Help opens at the top of its list.
    pub fn ask(&mut self, panel: Panel) {
        match panel {
            Panel::Settings(category) => {
                if category != self.category || !matches!(self.open, Some(Panel::Settings(_))) {
                    self.scroll = 0.0;
                }
                self.category = category;
                self.open = Some(panel);
            }
            Panel::Palette => {
                if self.open != Some(Panel::Palette) {
                    self.palette = palette::State::default();
                    self.said = None;
                }
                self.open = Some(panel);
            }
            Panel::Help => {
                if self.open != Some(Panel::Help) {
                    self.help = 0.0;
                    self.said = None;
                }
                self.open = Some(panel);
            }
        }
    }

    /// How far Help's list is scrolled down, for the tests.
    #[cfg(test)]
    pub(crate) fn help_scroll(&self) -> f32 {
        self.help
    }

    /// How many times Help's list was placed, for the tests.
    #[cfg(test)]
    pub(crate) fn help_builds(&self) -> usize {
        self.help_list.builds
    }

    /// Scrolls Help's list to its end (kept to the end when it is drawn): for the pictures of its last rows.
    #[cfg(test)]
    pub(crate) fn scroll_help_to_the_end(&mut self) {
        self.help = f32::MAX;
    }

    /// Go to a tool with `text` typed, as typing leaves it (its highlight on the first match): for the pictures.
    #[cfg(test)]
    pub(crate) fn type_in_palette(&mut self, text: &str) {
        self.palette = palette::State::typed(text);
    }

    /// What Go to a tool keeps, for the tests.
    #[cfg(test)]
    pub(crate) fn palette_state(&self) -> &palette::State {
        &self.palette
    }

    /// Closes the open panel, if any.
    pub fn close(&mut self) {
        self.open = None;
        self.said = None;
        self.scroll = 0.0;
    }

    /// What the command line set of the look (`--light`, `--dark`, `--backdrop`, `--no-blur`).
    #[must_use]
    pub fn overrides(&self) -> &Overrides {
        &self.overrides
    }

    /// How far the detail is scrolled down.
    #[must_use]
    pub fn scroll(&self) -> f32 {
        self.scroll
    }

    /// Where "Read it again" reads the settings file.
    #[must_use]
    pub fn reload(&self) -> &Reload {
        &self.reload
    }

    /// Settles what the fields of GitHub, Updating and `DevAssist` hold, whatever is shown, for a window that closes (or
    /// restarts into a new version): what is right is saved in `session`, what is not is dropped. A right one the core
    /// could not write is said on the status line.
    pub fn settle_now(&mut self, session: &mut Session) {
        if let Some(repos) = session.repos_mut() {
            github::settle(&mut self.github, repos);
            updating::settle(&mut self.updating, repos);
            devassist::settle(&mut self.devassist.draft, repos);
        }
    }

    /// Puts a made-up mistake in the field of `category` (GitHub: the accounts' field open with a repository typed in
    /// it; Updating: an interval of 0), with the core's sentence for it under the field: for the pictures and the
    /// contrast of a mistake.
    #[cfg(test)]
    pub(crate) fn show_mistake(&mut self, category: Category) {
        match category {
            Category::GitHub => {
                let typed = "acme/api";
                self.github.accounts.open = true;
                self.github.accounts.text = typed.to_owned();
                self.github.accounts.error = devassist_core::config::parse_owner_list(typed).err();
            }
            Category::Updating => {
                let typed = "0";
                self.updating.text = typed.to_owned();
                self.updating.editing = true;
                self.updating.error = devassist_core::config::parse_watch_interval(typed).err();
            }
            Category::Appearance | Category::DevAssist => {}
        }
    }

    /// What `DevAssist`'s title field holds, for the tests.
    #[cfg(test)]
    pub(crate) fn title_draft(&self) -> &devassist::Draft {
        &self.devassist.draft
    }
}

/// The kind of `panel`, whatever its category: Settings on another category is still the same overlay.
fn kind(panel: Option<Panel>) -> Option<Panel> {
    panel.map(|panel| match panel {
        Panel::Settings(_) => Panel::Settings(Category::Appearance),
        other => other,
    })
}

/// The bridge from `panels` to the overlay: in the frame a panel is first asked for, opens the overlay. Settings gives
/// no control the focus (Up and Down change the category, Tab chooses a control); Go to a tool gives it to its field.
/// Once none is asked for there is nothing to open: the panel is no longer shown, and the overlay closes. Called
/// before the bake and after the screen.
pub fn sync(ctx: &Context, panels: &mut Panels) {
    if kind(panels.open) == kind(panels.synced) {
        panels.synced = panels.open;
        return;
    }
    panels.synced = panels.open;
    if panels.open.is_some() {
        overlay::open(ctx, (panels.open == Some(Panel::Palette)).then(palette::field_id));
    } else {
        panels.said = None;
    }
}

/// Whether this frame's input presses the palette key `combo` for `panels` (fresh: a held key's repeats do nothing),
/// taken from the input so nothing else hears it. It is heard on every page and over Settings, but not while a text
/// field other than the palette's has the keyboard, nor under an overlay that is not the window's own (a menu).
fn palette_key(ctx: &Context, combo: &devassist_core::keys::KeyCombo, panels: &Panels) -> bool {
    let mine = panels.open == Some(Panel::Palette);
    let other_overlay = overlay::is_open(ctx) && panels.open.is_none();
    if !mine && (other_overlay || ctx.text_edit_focused()) {
        return false;
    }
    palette::take_key(ctx, combo)
}

/// Whether this frame's input types `key` fresh (not a held key's repeat, without Ctrl, Alt or Cmd: `,` for Settings,
/// `?` for Help), while no text field has the keyboard. The character is taken from the input, so nothing else hears
/// it. Letters and signs are read from the typed text, so they follow the keyboard's layout.
pub(super) fn typed_key(ctx: &Context, key: char) -> bool {
    if ctx.text_edit_focused() {
        return false;
    }
    ctx.input_mut(|input| {
        let mut asked = false;
        let (mut held, mut repeated) = (Modifiers::NONE, false);
        for event in &mut input.events {
            match event {
                Event::Key { modifiers, repeat, .. } => (held, repeated) = (*modifiers, *repeat),
                Event::Text(text) if !(repeated || held.ctrl || held.alt || held.command || held.mac_cmd) && text.contains(key) => {
                    asked = true;
                    text.retain(|typed| typed != key);
                }
                _ => {}
            }
        }
        input.events.retain(|event| !matches!(event, Event::Text(text) if text.is_empty()));
        asked
    })
}

/// Where the open panel's parts are, decided before the bake: its pane is baked there.
#[derive(Clone, Debug)]
pub struct Plan(Of);

/// The plan of the panel that is open.
#[derive(Clone, Debug)]
enum Of {
    /// Settings (boxed: its plan is much larger than the palette's).
    Settings(Box<settings::Plan>),
    /// Go to a tool.
    Palette(palette::Places),
    /// Help, its list as [`Panels`] keeps it (shared: it is not placed again each frame).
    Help(std::sync::Arc<help::Places>),
}

impl Plan {
    /// The panel's glass pane, to add to the panes baked this frame.
    #[must_use]
    pub fn wants(&self) -> Vec<Want> {
        let pane = match &self.0 {
            Of::Settings(plan) => plan.places.pane,
            Of::Palette(places) => places.pane,
            Of::Help(places) => places.pane,
        };
        vec![overlay::want_dialog(pane)]
    }

    /// Where Settings' parts are, when Settings is the panel.
    #[must_use]
    pub fn places(&self) -> Option<&Places> {
        match &self.0 {
            Of::Settings(plan) => Some(&plan.places),
            Of::Palette(_) | Of::Help(_) => None,
        }
    }
}

/// The palette key of `session`: the settings' `palette_key`, the default (Ctrl-P) while nothing is loaded.
fn palette_combo(session: &Session) -> devassist_core::keys::KeyCombo {
    session.repos().map_or_else(devassist_core::keys::KeyCombo::default, |repos| *repos.palette_key())
}

/// The window's own keys in this frame, before any page hears them, as they change `panels`: closes the panel when a
/// dialog of the core's has the overlay; else opens or closes Go to a tool on the palette key ([`palette_combo`]), or,
/// while no overlay is open, opens Settings on a `,` or Help on a `?`. What it heard is taken from the input.
pub(crate) fn hear(ctx: &Context, session: &Session, panels: &mut Panels) {
    if session.repos().and_then(dialogs::which).is_some() {
        panels.close();
    } else if palette_key(ctx, &palette_combo(session), panels) {
        if panels.open == Some(Panel::Palette) {
            panels.close();
        } else {
            panels.ask(Panel::Palette);
        }
    } else if !overlay::is_open(ctx) && typed_key(ctx, ',') {
        panels.ask(panels.settings());
    } else if !overlay::is_open(ctx) && typed_key(ctx, '?') {
        panels.ask(Panel::Help);
    }
}

/// Before the bake, after `dialogs::before` (which keeps what is left of the press that closed an overlay from the
/// window): hears the window's own keys ([`hear`]); brings the overlay in line with `panels` ([`sync`]); and gives the
/// open panel's place in the window on `page`, whose glass is then baked with the other panes ([`Plan::wants`]).
pub fn before(ctx: &Context, session: &Session, panels: &mut Panels, page: Page) -> Option<Plan> {
    hear(ctx, session, panels);
    sync(ctx, panels);
    plan(&ctx.layer_painter(LayerId::background()), ctx.content_rect(), (session, page), panels)
}

/// Where the open panel stands in `window` for `session` on `page` (Help lists what the window shows first: the forks'
/// keys while they are shown in the table's place), its words laid out with `painter`'s faces; Help's list is placed
/// again only when what it was placed for changed (`help::Kept`). `None` when no panel is open.
#[must_use]
pub fn plan(painter: &egui::Painter, window: egui::Rect, (session, page): (&Session, Page), panels: &mut Panels) -> Option<Plan> {
    match panels.open? {
        Panel::Settings(category) => Some(Plan(Of::Settings(Box::new(settings::plan(painter, window, session, category))))),
        Panel::Palette => Some(Plan(Of::Palette(palette::places(window)))),
        Panel::Help => {
            let forks = page == Page::Repositories && session.repos().is_some_and(|repos| repos.forks.is_some());
            let wanted = help::For { window, page, forks, palette_key: palette_combo(session), pixels_per_point: painter.ctx().pixels_per_point() };
            Some(Plan(Of::Help(panels.help_list.places(painter, wanted))))
        }
    }
}

/// After the screen, before `dialogs::after` (whose end fades out what went from the overlay): brings the overlay in
/// line with what the screen asked ([`sync`]), then draws the open panel over everything, in the frame's look `shown`,
/// with `drawn` (the baker's pictures of this frame) for its glass, and does what a person did in it. `planned` is what
/// [`before`] gave; `page` is the page the window is on (Go to a tool highlights it as it opens). A panel the screen
/// opened in this frame has no glass baked yet: this frame has its shield only, painting nothing, and the next frame,
/// asked for now, draws it whole. Gives what Go to a tool asks of the window (a page to go to, a panel to open or
/// close), for the window to do.
pub(crate) fn after(
    ctx: &Context,
    planned: Option<Plan>,
    session: &mut Session,
    (drawn, shown): (&[Drawn], &Shown),
    panels: &mut Panels,
    page: Page,
) -> Vec<Command> {
    sync(ctx, panels);
    // A field of a category no longer shown (Settings closed by a dialog of the core's, or given way to Go to a tool)
    // is settled first.
    settle(ctx, session, panels);
    // DevAssist, while something is loaded: in the frame it comes, the updater looks (a held one does not).
    panels.version.showing(panels.open == Some(Panel::Settings(Category::DevAssist)) && session.repos().is_some());
    let Some(open) = panels.open else { return Vec::new() };
    let window = ctx.content_rect();
    match (planned, open) {
        // Settings' places do not depend on its category: one changed since the plan is drawn on the planned places.
        (Some(Plan(Of::Settings(mut plan))), Panel::Settings(category)) => {
            plan.category = category;
            settings_after(ctx, &plan, session, (drawn, shown), panels);
            Vec::new()
        }
        (Some(Plan(Of::Palette(places))), Panel::Palette) => palette_after(ctx, &places, (drawn, shown), panels, page),
        (Some(Plan(Of::Help(places))), Panel::Help) => help_after(ctx, &places, (drawn, shown), panels),
        _ => {
            // Opened after the bake: the shield alone keeps it open, with its focus, and paints nothing.
            overlay::show(ctx, |ui| overlay::shield(ui, window, shield_id()));
            ctx.request_repaint();
            Vec::new()
        }
    }
}

/// Draws Go to a tool at `places` over everything, in the frame's look `shown`, with `drawn` for its glass; `page` is
/// the page the window is on. Gives what it asks of the window.
fn palette_after(ctx: &Context, places: &palette::Places, (drawn, shown): (&[Drawn], &Shown), panels: &mut Panels, page: Page) -> Vec<Command> {
    let window = ctx.content_rect();
    let colours = theme::palette(shown.mode);
    let mut asked = Vec::new();
    overlay::show(ctx, |ui| {
        let scrim = overlay::shield(ui, window, shield_id());
        let anchor = overlay::dialog_origin(places.pane, overlay::opened_from(ui.ctx()));
        let part = overlay::Part { id: part_id(), morph: overlay::Morph::Dialog, anchor, scrim: Some(colours.scrim), side: false };
        overlay::part(ui, part, |ui| {
            overlay::glass(ui, drawn);
            overlay::pane(ui, places.pane, Id::unique("panel-pane"));
            ui.set_clip_rect(places.pane);
            asked = palette::show(ui, places, colours, &mut panels.palette, page, scrim);
        });
    });
    asked
}

/// Draws Help at `places` over everything, in the frame's look `shown`, with `drawn` for its glass. Gives what it asks of
/// the window: to close it, or nothing.
fn help_after(ctx: &Context, places: &help::Places, (drawn, shown): (&[Drawn], &Shown), panels: &mut Panels) -> Vec<Command> {
    let window = ctx.content_rect();
    let colours = theme::palette(shown.mode);
    let mut asked = Vec::new();
    overlay::show(ctx, |ui| {
        let scrim = overlay::shield(ui, window, shield_id());
        let anchor = overlay::dialog_origin(places.pane, overlay::opened_from(ui.ctx()));
        let part = overlay::Part { id: part_id(), morph: overlay::Morph::Dialog, anchor, scrim: Some(colours.scrim), side: false };
        overlay::part(ui, part, |ui| {
            overlay::glass(ui, drawn);
            overlay::pane(ui, places.pane, Id::unique("panel-pane"));
            ui.set_clip_rect(places.pane);
            asked = help::show(ui, places, colours, &mut panels.help, scrim);
        });
    });
    asked
}

/// Draws Settings as `plan` places it over everything, in the frame's look `shown`, with `drawn` for its glass, and does
/// what a person did in it.
fn settings_after(ctx: &Context, plan: &settings::Plan, session: &mut Session, (drawn, shown): (&[Drawn], &Shown), panels: &mut Panels) {
    let Some(open) = panels.open else { return };
    let window = ctx.content_rect();
    let category = plan.category;
    let palette = theme::palette(shown.mode);
    let pane = plan.places.pane;
    // Appearance, while something is loaded: the settings' look as the core has it, and the look the window shows.
    let state = session.repos().filter(|_| category == Category::Appearance).map(|repos| appearance::State {
        look: repos.look().clone(),
        shown: shown.clone(),
        overrides: panels.overrides.clone(),
    });
    let textures = state.as_ref().and_then(|_| crate::baker::tile_textures(ctx));
    // GitHub, while something is loaded: who is signed in is asked once a run, the first time it is shown (a held
    // core asks nobody and answers what a demo set).
    let github_view = session.repos_mut().filter(|_| category == Category::GitHub).map(|repos| {
        repos.ask_who_is_signed_in();
        github::View::of(repos)
    });
    let updating_view = session.repos().filter(|_| category == Category::Updating).map(updating::View::of);
    let devassist_view = session.repos().filter(|_| category == Category::DevAssist).map(|repos| devassist::View::of(repos, &panels.version));
    let mut asked = Vec::new();
    overlay::show(ctx, |ui| {
        let scrim = overlay::shield(ui, window, shield_id());
        let anchor = overlay::dialog_origin(pane, overlay::opened_from(ui.ctx()));
        let part = overlay::Part { id: part_id(), morph: overlay::Morph::Dialog, anchor, scrim: Some(palette.scrim), side: false };
        overlay::part(ui, part, |ui| {
            overlay::glass(ui, drawn);
            overlay::pane(ui, pane, Id::unique("panel-pane"));
            ui.set_clip_rect(pane);
            let detail = match (&state, &github_view, updating_view, &devassist_view) {
                (Some(state), ..) => settings::Detail::Appearance(settings::Appearance { state, textures: textures.as_deref().map(Vec::as_slice) }),
                (None, Some(view), ..) => settings::Detail::GitHub(view, &mut panels.github),
                (None, None, Some(view), _) => settings::Detail::Updating(view, &mut panels.updating),
                (None, None, None, Some(view)) => settings::Detail::DevAssist(view, &mut panels.devassist),
                (None, None, None, None) => settings::Detail::Empty,
            };
            asked = settings::show(ui, plan, palette, (panels.said.as_deref(), scrim), detail, &mut panels.scroll);
        });
    });
    let set = asked.iter().any(|did| {
        matches!(did, settings::Asked::Set(_) | settings::Asked::GitHub(_) | settings::Asked::Updating(_) | settings::Asked::DevAssist(_))
    });
    for did in asked {
        do_asked(ctx, did, session, panels);
    }
    // Closed, or on another category now: what a field holds is settled in this frame.
    settle(ctx, session, panels);
    if set {
        // The look changed: the next frame, at once, is the new look whole, through one bake.
        ctx.request_repaint();
    }
    if panels.open != Some(open) {
        // It went, or shows another category: the next frame comes at once.
        ctx.request_repaint();
    }
}

/// Does what a press or a key in Settings asked: closes it, shows another category, opens the settings file with the
/// system's own program (nothing while the core holds its work, as in a demo), reads the file again, calls a setter, or
/// does what a button of the version card asked.
fn do_asked(ctx: &Context, did: settings::Asked, session: &mut Session, panels: &mut Panels) {
    match did {
        settings::Asked::Close => panels.close(),
        settings::Asked::Show(category) => panels.ask(Panel::Settings(category)),
        settings::Asked::OpenFile | settings::Asked::DevAssist(devassist::Asked::OpenFile) => open_file(session, panels),
        settings::Asked::DevAssist(devassist::Asked::Card(asked)) => card_asked(ctx, asked, session, panels),
        settings::Asked::DevAssist(asked) => {
            if let Some(repos) = session.repos_mut() {
                panels.said = devassist::apply(&asked, repos, &mut panels.devassist.draft).err();
            }
        }
        settings::Asked::ReadAgain => {
            session.read_again(&panels.reload);
            // Made live in a window that has not looked yet: the quiet look of the start happens now.
            panels.version.read_again(session);
        }
        settings::Asked::Set(setting) => {
            if let Some(repos) = session.repos_mut() {
                panels.said = set(repos, setting).err();
            }
        }
        settings::Asked::GitHub(asked) => {
            if let Some(repos) = session.repos_mut() {
                panels.said = github::apply(asked, repos, &mut panels.github).err();
            }
        }
        settings::Asked::Updating(asked) => {
            if let Some(repos) = session.repos_mut() {
                updating::apply(asked, repos, &mut panels.updating);
            }
        }
    }
}

/// Opens the settings file with the system's own program, through the card's way out (`version::Version::open_file`,
/// which opens nothing in a test build): nothing while the core holds its work (a demo, a picture). When there is no
/// file yet (nothing was ever changed), says so in its own sentence ([`devassist::NO_FILE_YET`]).
fn open_file(session: &Session, panels: &mut Panels) {
    if let Some(path) = settings_file(session, &panels.reload) {
        panels.said = if path.exists() { panels.version.open_file(&path).err() } else { Some(devassist::NO_FILE_YET.to_owned()) };
    }
}

/// Does what a button of the version card asked: looks, installs or opens the release page (`version::Version::apply`);
/// "Restart now" only while no work runs or waits and the updater is the core's own and has installed a version: then
/// the fields are settled and the new version starts with this one's options (`update::restart_command`); only once it
/// started does the session close, as on a normal close, and this window with it. A start that failed changes nothing
/// else: the card says why, and the window and its session go on.
fn card_asked(ctx: &Context, asked: version::Asked, session: &mut Session, panels: &mut Panels) {
    if asked != version::Asked::Restart {
        panels.version.apply(asked);
        return;
    }
    #[cfg(test)]
    panels.version.done.push(asked);
    let working = session.repos().is_some_and(|repos| repos.running_len() > 0);
    if working || !panels.version.may_restart() {
        return;
    }
    panels.settle_now(session);
    if panels.version.restart(devassist_core::update::restart_command()).is_ok() {
        session.close();
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }
}

/// Settles what the fields of GitHub, Updating and `DevAssist` hold when their category is not shown (Settings closed, another
/// category, a dialog of the core's took the overlay): what is right is saved, what is not is dropped. With nothing
/// loaded there is nothing to save: they are emptied. When the window loses its focus (no decision of the person's),
/// a field shown keeps its text and its mistake and saves nothing: it only gives up the keyboard.
fn settle(ctx: &Context, session: &mut Session, panels: &mut Panels) {
    let away = ctx.input(|input| !input.focused || input.events.iter().any(|event| matches!(event, Event::WindowFocused(false))));
    let shown = |category| panels.open == Some(Panel::Settings(category));
    let (github_shown, updating_shown, devassist_shown) = (shown(Category::GitHub), shown(Category::Updating), shown(Category::DevAssist));
    if let Some(repos) = session.repos_mut() {
        if !github_shown {
            github::settle(&mut panels.github, repos);
        }
        if !updating_shown {
            updating::settle(&mut panels.updating, repos);
        }
        if !devassist_shown {
            devassist::settle(&mut panels.devassist.draft, repos);
        }
    } else {
        panels.github = github::State::default();
        panels.updating = updating::Draft::default();
        panels.devassist = devassist::State::default();
    }
    if away {
        github::window_left(&mut panels.github);
        updating::window_left(&mut panels.updating);
        devassist::window_left(&mut panels.devassist.draft);
        let fields = [github::field_id(github::List::Accounts), github::field_id(github::List::Pinned), updating::field_id(), devassist::field_id()];
        ctx.memory_mut(|memory| {
            for field in fields {
                memory.surrender_focus(field);
            }
        });
    }
}

/// Calls the core's setter `setting` asks for, once: in a demo (the core holds its work) it changes the look in memory
/// only and writes nothing.
///
/// # Errors
/// The core's sentence when the setting could not be saved; the core then still has the old value.
fn set(repos: &mut devassist_core::repos::state::Repos, setting: appearance::Asked) -> Result<(), String> {
    match setting {
        appearance::Asked::Theme(theme) => repos.set_theme(theme),
        appearance::Asked::Backdrop(name) => repos.set_backdrop(name),
        appearance::Asked::Blur(blur) => repos.set_blur(blur),
    }
}

/// The settings file "Open the settings file" opens for `session`: the one its core reads, else (nothing loaded) the
/// one `reload` reads. `None` while the core holds its work (a demo, a picture run) or when there is no file to read.
#[must_use]
pub fn settings_file(session: &Session, reload: &Reload) -> Option<std::path::PathBuf> {
    match session.repos() {
        Some(repos) if repos.work_held() => None,
        Some(repos) => Some(repos.config_path.clone()),
        None => reload.path(),
    }
}

/// The name of the window's panel as a part of the overlay (`overlay::Part`): one for every panel, so Settings on
/// another category is still the same part.
#[must_use]
pub fn part_id() -> Id {
    Id::unique("overlay-part-panel")
}

/// The id of the shield under every panel.
fn shield_id() -> Id {
    Id::unique("panel-shield")
}

#[cfg(test)]
mod help_tests;
#[cfg(test)]
mod palette_tests;
#[cfg(test)]
mod tests;
