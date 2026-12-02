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
//! In this step only Settings is drawn, with its categories, Appearance ([`appearance`]), GitHub ([`github`]), Updating
//! ([`updating`]) and the empty detail of `DevAssist` (a later step fills it). A text field of GitHub or Updating that
//! holds something not saved when Settings closes, shows another category, gives way to a dialog of the core's, or the
//! window loses its focus is saved when it is right and dropped when it is not ([`after`] settles it). Go to a tool and
//! Help ([`Panel::Palette`], [`Panel::Help`]) are known here but not built yet: asking for them does nothing
//! (Tasks 7 and 8 of the plan build them).

pub mod appearance;
pub mod github;
mod rows;
mod settings;
pub mod updating;

use egui::{Context, Event, Id, LayerId, Modifiers};

pub use self::settings::{Places, places};
use crate::assets::Icon;
use crate::baker::{Drawn, Want};
use crate::dialogs;
use crate::launch::{Overrides, Shown};
use crate::overlay;
use crate::session::{Reload, Session};
use crate::theme;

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
    /// Go to a tool: a list of pages and settings that narrows as you type (Task 7 builds it).
    Palette,
    /// The window's keys (Task 8 builds it).
    Help,
}

/// Which of the window's overlays is open, and what each keeps between frames.
#[derive(Clone, Debug, Default)]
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
}

impl Panels {
    /// No panel open; `reload` says where Settings reads the settings file again and which file it opens.
    #[must_use]
    pub fn new(reload: Reload) -> Panels {
        Panels { reload, ..Panels::default() }
    }

    /// The panels a window started with `launch` begins with: Settings open in a demo shown with `--show settings` or
    /// `--show settings-broken` (on Appearance), `--show settings-github` (on GitHub) or `--show settings-updating` (on
    /// Updating); reading and opening the file `--config` names (else the usual one), nothing in a demo.
    #[must_use]
    pub fn for_launch(launch: &crate::launch::Launch) -> Panels {
        let mut panels = Panels { overrides: launch.overrides(), ..Panels::new(Reload::of(launch)) };
        let shown = launch.show.as_deref().filter(|name| launch.demo && crate::demo::PANEL_SHOWS.contains(name));
        if let Some(name) = shown {
            let category = match name {
                crate::demo::SETTINGS_GITHUB => Category::GitHub,
                crate::demo::SETTINGS_UPDATING => Category::Updating,
                _ => Category::Appearance,
            };
            panels.ask(Panel::Settings(category));
        }
        panels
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

    /// Asks for `panel`. Go to a tool and Help are not built yet (Tasks 7 and 8): asking for them does nothing.
    pub fn ask(&mut self, panel: Panel) {
        match panel {
            Panel::Settings(category) => {
                if category != self.category || self.open.is_none() {
                    self.scroll = 0.0;
                }
                self.category = category;
                self.open = Some(panel);
            }
            Panel::Palette | Panel::Help => {}
        }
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

    /// Settles what the fields of GitHub and Updating hold, whatever is shown, for a window that closes: what is right
    /// is saved in `session`, what is not is dropped. A right one the core could not write is said on the status line.
    pub fn settle_now(&mut self, session: &mut Session) {
        if let Some(repos) = session.repos_mut() {
            github::settle(&mut self.github, repos);
            updating::settle(&mut self.updating, repos);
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
}

/// The kind of `panel`, whatever its category: Settings on another category is still the same overlay.
fn kind(panel: Option<Panel>) -> Option<Panel> {
    panel.map(|panel| match panel {
        Panel::Settings(_) => Panel::Settings(Category::Appearance),
        other => other,
    })
}

/// The bridge from `panels` to the overlay: in the frame a panel is first asked for, opens the overlay with no control
/// given the focus (Up and Down change the category, Tab chooses a control). Once none is asked for there is nothing
/// to open: the panel is no longer shown, and the overlay closes. Called before the bake and after the screen.
pub fn sync(ctx: &Context, panels: &mut Panels) {
    if kind(panels.open) == kind(panels.synced) {
        panels.synced = panels.open;
        return;
    }
    panels.synced = panels.open;
    if panels.open.is_some() {
        overlay::open(ctx, None);
    } else {
        panels.said = None;
    }
}

/// Whether this frame's input asks for Settings: a fresh `,` (not a held key's repeat, without Ctrl, Alt or Cmd), while
/// no text field has the keyboard. The `,` is taken from the input, so nothing else hears it.
fn settings_key(ctx: &Context) -> bool {
    if ctx.text_edit_focused() {
        return false;
    }
    ctx.input_mut(|input| {
        let mut asked = false;
        let (mut held, mut repeated) = (Modifiers::NONE, false);
        for event in &mut input.events {
            match event {
                Event::Key { modifiers, repeat, .. } => (held, repeated) = (*modifiers, *repeat),
                Event::Text(text) if !(repeated || held.ctrl || held.alt || held.command || held.mac_cmd) && text.contains(',') => {
                    asked = true;
                    text.retain(|typed| typed != ',');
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
pub struct Plan(settings::Plan);

impl Plan {
    /// The panel's glass pane, to add to the panes baked this frame.
    #[must_use]
    pub fn wants(&self) -> Vec<Want> {
        vec![overlay::want_dialog(self.0.places.pane)]
    }

    /// Where Settings' parts are.
    #[must_use]
    pub fn places(&self) -> &Places {
        &self.0.places
    }
}

/// Before the bake, after `dialogs::before` (which keeps what is left of the press that closed an overlay from the
/// window): closes the panel when a dialog of the core's has the overlay; else opens Settings on a `,` while no overlay
/// is open; brings the overlay in line with `panels` ([`sync`]); and gives the open panel's place, whose glass is then
/// baked with the other panes ([`Plan::wants`]).
pub fn before(ctx: &Context, session: &Session, panels: &mut Panels) -> Option<Plan> {
    if session.repos().and_then(dialogs::which).is_some() {
        panels.close();
    } else if !overlay::is_open(ctx) && settings_key(ctx) {
        panels.ask(panels.settings());
    }
    sync(ctx, panels);
    plan(&ctx.layer_painter(LayerId::background()), ctx.content_rect(), session, panels)
}

/// Where the open panel stands in `window` for `session`, its words laid out with `painter`'s faces. `None` when no
/// panel is open.
#[must_use]
pub fn plan(painter: &egui::Painter, window: egui::Rect, session: &Session, panels: &Panels) -> Option<Plan> {
    match panels.open? {
        Panel::Settings(category) => Some(Plan(settings::plan(painter, window, session, category))),
        Panel::Palette | Panel::Help => None,
    }
}

/// After the screen, before `dialogs::after` (whose end fades out what went from the overlay): brings the overlay in
/// line with what the screen asked ([`sync`]), then draws the open panel over everything, in the frame's look `shown`,
/// with `drawn` (the baker's pictures of this frame) for its glass, and does what a person did in it. `planned` is what [`before`] gave. A panel
/// the screen opened in this frame has no glass baked yet: this frame has its shield only, painting nothing, and the
/// next frame, asked for now, draws it whole.
pub fn after(ctx: &Context, planned: Option<Plan>, session: &mut Session, drawn: &[Drawn], shown: &Shown, panels: &mut Panels) {
    sync(ctx, panels);
    // A field of a category no longer shown (Settings closed by a dialog of the core's, say) is settled first.
    settle(ctx, session, panels);
    let Some(open) = panels.open else { return };
    let window = ctx.content_rect();
    // Settings' places do not depend on its category: one changed since the plan is drawn on the planned places.
    let (Some(Plan(mut plan)), Panel::Settings(category)) = (planned, open) else {
        // Opened after the bake: the shield alone keeps it open, with its focus, and paints nothing.
        overlay::show(ctx, |ui| overlay::shield(ui, window, shield_id()));
        ctx.request_repaint();
        return;
    };
    plan.category = category;
    let plan = Plan(plan);
    let palette = theme::palette(shown.mode);
    let pane = plan.0.places.pane;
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
    let mut asked = Vec::new();
    overlay::show(ctx, |ui| {
        let scrim = overlay::shield(ui, window, shield_id());
        let anchor = overlay::dialog_origin(pane, overlay::opened_from(ui.ctx()));
        let part = overlay::Part { id: part_id(), morph: overlay::Morph::Dialog, anchor, scrim: Some(palette.scrim), side: false };
        overlay::part(ui, part, |ui| {
            overlay::glass(ui, drawn);
            overlay::pane(ui, pane, Id::unique("panel-pane"));
            ui.set_clip_rect(pane);
            let detail = match (&state, &github_view, updating_view) {
                (Some(state), ..) => settings::Detail::Appearance(settings::Appearance { state, textures: textures.as_deref().map(Vec::as_slice) }),
                (None, Some(view), _) => settings::Detail::GitHub(view, &mut panels.github),
                (None, None, Some(view)) => settings::Detail::Updating(view, &mut panels.updating),
                (None, None, None) => settings::Detail::Empty,
            };
            asked = settings::show(ui, &plan.0, palette, (panels.said.as_deref(), scrim), detail, &mut panels.scroll);
        });
    });
    let set = asked.iter().any(|did| matches!(did, settings::Asked::Set(_) | settings::Asked::GitHub(_) | settings::Asked::Updating(_)));
    for did in asked {
        do_asked(did, session, panels);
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
/// system's own program (nothing while the core holds its work, as in a demo), or reads the file again.
fn do_asked(did: settings::Asked, session: &mut Session, panels: &mut Panels) {
    match did {
        settings::Asked::Close => panels.close(),
        settings::Asked::Show(category) => panels.ask(Panel::Settings(category)),
        settings::Asked::OpenFile => {
            if let Some(path) = settings_file(session, &panels.reload) {
                panels.said = devassist_core::sys::open::file(&path).err();
            }
        }
        settings::Asked::ReadAgain => session.read_again(&panels.reload),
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

/// Settles what the fields of GitHub and Updating hold when their category is not shown (Settings closed, another
/// category, a dialog of the core's took the overlay): what is right is saved, what is not is dropped. With nothing
/// loaded there is nothing to save: they are emptied. When the window loses its focus (no decision of the person's),
/// a field shown keeps its text and its mistake and saves nothing: it only gives up the keyboard.
fn settle(ctx: &Context, session: &mut Session, panels: &mut Panels) {
    let away = ctx.input(|input| !input.focused || input.events.iter().any(|event| matches!(event, Event::WindowFocused(false))));
    let shown = |category| panels.open == Some(Panel::Settings(category));
    let (github_shown, updating_shown) = (shown(Category::GitHub), shown(Category::Updating));
    if let Some(repos) = session.repos_mut() {
        if !github_shown {
            github::settle(&mut panels.github, repos);
        }
        if !updating_shown {
            updating::settle(&mut panels.updating, repos);
        }
    } else {
        panels.github = github::State::default();
        panels.updating = updating::Draft::default();
    }
    if away {
        github::window_left(&mut panels.github);
        updating::window_left(&mut panels.updating);
        let fields = [github::field_id(github::List::Accounts), github::field_id(github::List::Pinned), updating::field_id()];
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
mod tests;
