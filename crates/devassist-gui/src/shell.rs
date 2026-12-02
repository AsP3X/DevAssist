//! The window's frame from the design: a glass sidebar, the top row with the title and the window's own
//! buttons, a screen's toolbar row, one frosted panel and the status bar. [`layout`] is the one place that gives
//! every rectangle; the glass panes are pictures the [`crate::baker`] makes from [`wants`] (to which a screen adds
//! its own before the bake); the panel is drawn from the baker's frosted sheet ([`crate::frost`]) by the screen
//! on it; [`draw`] puts the text, icons and buttons of the frame over them all.

use devassist_core::update::VERSION;
use egui::{
    Align2, Color32, FontFamily, FontId, Id, Painter, PointerButton, Pos2, Rect, Response, Role, Sense, Ui, Vec2, ViewportCommand, WidgetInfo, pos2,
    vec2,
};

use crate::assets::{self, Icon};
use crate::baker::{Sheet, Want};
use crate::frost;
use crate::motion::{self, Ease};
use crate::overlay;
use crate::panels::Panel;
use crate::repos_view::Status;
use crate::theme::{
    self, ARRIVE_SLIDE, BADGE_HEIGHT, BADGE_INSET, BADGE_PAD, BAR_GAP, BAR_HEIGHT, CAPTION_BUTTON, GROUP_GAP, HOVER_OPACITY, ICON, ICON_GAP, INSET,
    LABEL_GAP, LABEL_ROW, Mode, NAV_ROW, Palette, RADIUS_PANE, RADIUS_PANEL, RADIUS_ROW, RADIUS_SMALL, ROW_GAP, ROW_PADDING, SIDEBAR_PADDING,
    SIDEBAR_TOP, SIDEBAR_WIDTH, STATUS_GAP, STATUS_HEIGHT, STATUS_ICON, STATUS_ICON_GAP, STATUS_PADDING, STATUS_PATH_LEAST, Surface, TEXT,
    TEXT_SMALL, TEXT_TITLE, TITLE_ROOM, WORKSPACE_MARK,
};
use crate::widgets::{self, draw_icon, font};

/// The sidebar's pane.
const SIDEBAR: &str = "sidebar";
/// The round button that shows and hides the sidebar.
const SIDEBAR_TOGGLE: &str = "sidebar-toggle";
/// The round button back to the page, in the sidebar button's place.
const BACK_BUTTON: &str = "back";
/// The status bar.
const STATUS: &str = "status";

/// What the status bar says when no screen has anything to say.
fn idle_status() -> String {
    format!("DevAssist {VERSION}")
}

/// A screen the sidebar goes to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Page {
    /// The start screen.
    Home,
    /// The repositories.
    #[default]
    Repositories,
    /// The tasks that wait.
    Queue,
    /// What the last update did.
    LastUpdate,
}

impl Page {
    /// Every page, in the sidebar's order.
    pub const ALL: [Page; 4] = [Page::Home, Page::Repositories, Page::Queue, Page::LastUpdate];

    /// The page's name, in the sidebar and in the title.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Page::Home => "Home",
            Page::Repositories => "Repositories",
            Page::Queue => "Queue",
            Page::LastUpdate => "Last update",
        }
    }

    /// The page's name on the command line (`--page`): its name in lower case, words joined by a hyphen.
    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            Page::Home => "home",
            Page::Repositories => "repositories",
            Page::Queue => "queue",
            Page::LastUpdate => "last-update",
        }
    }

    /// The page whose command-line name ([`Page::key`]) is `key`, if any.
    #[must_use]
    pub fn from_key(key: &str) -> Option<Page> {
        Page::ALL.into_iter().find(|page| page.key() == key)
    }

    /// The page's icon in the sidebar (and in Go to a tool).
    #[must_use]
    pub(crate) fn icon(self) -> Icon {
        match self {
            Page::Home => Icon::House,
            Page::Repositories => Icon::FolderGit2,
            Page::Queue => Icon::ListOrdered,
            Page::LastUpdate => Icon::ScrollText,
        }
    }
}

/// What a press or a key on a page's screen asks of the window, for the screens that share it (Home, the queue and the
/// last update): the window does it ([`crate::app`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Command {
    /// Go to this page.
    Go(Page),
    /// Stop the run and drop everything that waits (the core's `cancel_work`).
    CancelAll,
    /// Show the hidden run's progress dialog again (the core's `show_job`).
    ShowRun,
    /// Show the run's progress dialog on its task at this place: the task picked first (the core's `pick_job_at`),
    /// then the dialog shown (`show_job`).
    ShowTask(usize),
    /// Show the run's task at this place, without its dialog (the core's `pick_job_at`).
    PickTask(usize),
    /// Show the task this many places below (above, when negative) the one shown (the core's `pick_job`).
    PickBy(isize),
    /// Scroll the shown task's output this many lines back (forward, when negative) (the core's `scroll_job`).
    ScrollOutput(isize),
    /// The shown task's output shows this many lines, so scrolling it back stops at its first (the core's
    /// `set_job_view`).
    OutputView(usize),
    /// Open one of the window's own overlays ([`crate::panels`]).
    Open(Panel),
    /// Close the window's open overlay (Go to a tool closes through this; Settings closes itself).
    ClosePanel,
}

/// The key every page hears for the run (Home, the queue and the last update through [`run_asked`]; Repositories and
/// the forks in their own keys), with its words in Help (`crate::keys`): the terminal help's.
pub(crate) const KEYS: [(&str, &str); 1] = [("l", "show the last update or clone")];

/// What `l` and a click on the status bar ask on a screen that has no handling of its own for them: the run's progress
/// dialog shown again ([`Command::ShowRun`]), once for a held key and once for a double click. `l` asks it also
/// without a run, as the Repositories table does: the core then says on the status bar that nothing has run. The status
/// bar is pressable only with a run (`run`). Not without `keys` (an overlay is open), nor for the rest of a double click
/// whose first click closed one. Letters are read from the typed text, as the screens read them; text typed with Ctrl,
/// Alt or Cmd held is no key here.
pub(crate) fn run_asked(ui: &Ui, status: Rect, run: bool, keys: bool) -> Vec<Command> {
    if !keys {
        return Vec::new();
    }
    let mut asked = Vec::new();
    let (mut held, mut repeated) = (egui::Modifiers::NONE, false);
    for event in ui.input(|input| input.events.clone()) {
        match event {
            egui::Event::Key { modifiers, repeat, .. } => (held, repeated) = (modifiers, repeat),
            egui::Event::Text(text) if !(repeated || held.ctrl || held.alt || held.command || held.mac_cmd) => {
                asked.extend(text.chars().filter(|typed| matches!(typed, 'l' | 'L')).map(|_| Command::ShowRun));
            }
            _ => {}
        }
    }
    if run && !overlay::stale_click(ui.ctx()) {
        let response = ui.interact(status, Id::unique("page-status-bar"), Sense::CLICK).on_hover_cursor(egui::CursorIcon::PointingHand);
        if response.clicked() && !on_news(ui.ctx()) {
            asked.push(Command::ShowRun);
        }
    }
    asked.truncate(1);
    if !asked.is_empty() {
        ui.ctx().request_repaint();
    }
    asked
}

/// Every rectangle of the window's frame. One that is not shown is an empty rectangle (no width, no height) at
/// the place it would start.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layout {
    /// The sidebar's glass pane.
    pub sidebar: Rect,
    /// The round button that shows and hides the sidebar.
    pub toggle: Rect,
    /// The room of the title in the top row: its text starts at the left edge, centred on the height.
    pub title: Rect,
    /// The room in the top row between the title and the window's own buttons, for a screen's actions.
    pub actions: Rect,
    /// The window's own three buttons, at the right end of the top row.
    pub captions: Rect,
    /// The row of a screen's controls above its panel.
    pub toolbar: Rect,
    /// The frosted panel that holds a screen; its corners are [`RADIUS_PANEL`].
    pub panel: Rect,
    /// The status bar.
    pub status: Rect,
}

/// The rectangle from `x0`, `y0` to `x1`, `y1` kept inside a window of `size` with at least a point a side,
/// however small the window.
fn kept_inside(size: Vec2, [x0, y0, x1, y1]: [f32; 4]) -> Rect {
    let (w, h) = (size.x, size.y);
    let (x0, y0) = (x0.min(w - 1.0).max(0.0), y0.min(h - 1.0).max(0.0));
    Rect::from_min_max(pos2(x0, y0), pos2(x1.min(w).max(x0 + 1.0), y1.min(h).max(y0 + 1.0)))
}

/// An empty rectangle at `x`, `y`, kept inside a window of `size`.
fn nothing_at(size: Vec2, x: f32, y: f32) -> Rect {
    Rect::from_min_size(pos2(x.clamp(0.0, size.x.max(0.0)), y.clamp(0.0, size.y.max(0.0))), Vec2::ZERO)
}

/// Where the content starts from the window's left: past the sidebar when it is shown.
fn content_left(sidebar_shown: bool) -> f32 {
    if sidebar_shown { INSET + SIDEBAR_WIDTH + INSET } else { INSET }
}

/// The frame of a window of `size` points, the sidebar shown when `sidebar_shown`, with a screen's toolbar row
/// above the panel when `toolbar` (the panel then starts [`BAR_HEIGHT`] and [`BAR_GAP`] lower). Each shown
/// rectangle is kept inside the window with at least a point a side, however small the window.
#[must_use]
pub fn layout(size: Vec2, sidebar_shown: bool, toolbar: bool) -> Layout {
    let (w, h) = (size.x, size.y);
    let rect = |x0: f32, y0: f32, x1: f32, y1: f32| kept_inside(size, [x0, y0, x1, y1]);
    let content = content_left(sidebar_shown);
    // Human: on a Mac the traffic lights sit at the window's top left, where the sidebar is when it is shown.
    let bar_left = if cfg!(target_os = "macos") && !sidebar_shown { content + theme::TRAFFIC_LIGHT_SPACE } else { content };
    let (top, bottom) = (INSET, INSET + BAR_HEIGHT);
    let status_top = h - INSET - STATUS_HEIGHT;

    let sidebar = if sidebar_shown { rect(INSET, INSET, INSET + SIDEBAR_WIDTH, h - INSET) } else { nothing_at(size, INSET, INSET) };
    let toggle = rect(bar_left, top, bar_left + BAR_HEIGHT, bottom);
    let captions = rect(w - INSET - 3.0 * CAPTION_BUTTON, top, w - INSET, bottom);
    // The title has its room unless the window's buttons come closer; the actions have what is left before them.
    let title_left = toggle.right() + BAR_GAP;
    let actions_right = (captions.left() - BAR_GAP).max(title_left);
    let title_right = (title_left + TITLE_ROOM).min(actions_right);
    let title = Rect::from_min_max(pos2(title_left, toggle.top()), pos2(title_right, toggle.bottom()));
    let actions = Rect::from_min_max(pos2(title_right, toggle.top()), pos2(actions_right, toggle.bottom()));

    let below = bottom + INSET;
    let (toolbar, panel_top) = if toolbar {
        (rect(content, below, w - INSET, below + BAR_HEIGHT), below + BAR_HEIGHT + BAR_GAP)
    } else {
        (nothing_at(size, content, below), below)
    };
    Layout {
        sidebar,
        toggle,
        title,
        actions,
        captions,
        toolbar,
        panel: rect(content, panel_top, w - INSET, status_top - INSET),
        status: rect(content, status_top, w - INSET, h - INSET),
    }
}

/// The face of the page's title in the top row.
#[must_use]
pub fn title_font() -> FontId {
    font(TEXT_TITLE, assets::medium_family())
}

/// The room in `layout`'s top row for a screen's actions when the title's words are `title_width` wide: from
/// [`BAR_GAP`] past the words to `layout.actions`' right end, before the window's own buttons. It reaches into the
/// title's room where the words leave it empty, never over the words.
#[must_use]
pub fn action_room(layout: &Layout, title_width: f32) -> Rect {
    let left = (layout.title.left() + title_width + BAR_GAP).min(layout.actions.right());
    Rect::from_min_max(pos2(left, layout.actions.top()), layout.actions.max)
}

/// The glass panes the baker makes pictures of this frame: the shell's, then what a screen adds.
#[derive(Clone, Debug, Default)]
pub struct Wants(Vec<Want>);

impl Wants {
    /// Adds a glass pane.
    pub fn add(&mut self, want: Want) {
        self.0.push(want);
    }

    /// The panes, in the order they were added.
    #[must_use]
    pub fn as_slice(&self) -> &[Want] {
        &self.0
    }
}

/// The glass panes of the shell in `layout`: the sidebar when it is shown, the sidebar button and the status bar.
/// The frosted panel is not among them: it is no picture of its own.
#[must_use]
pub fn wants(layout: &Layout) -> Wants {
    let mut wants = Wants::default();
    if layout.sidebar.is_positive() {
        wants.add(Want { id: SIDEBAR, rect: layout.sidebar, radius: RADIUS_PANE, surface: Surface::Sidebar });
    }
    wants.add(Want { id: SIDEBAR_TOGGLE, rect: layout.toggle, radius: BAR_HEIGHT / 2.0, surface: Surface::Capsule });
    wants.add(Want { id: STATUS, rect: layout.status, radius: RADIUS_PANEL, surface: Surface::StatusBar });
    wants
}

/// The rows of the sidebar's two group labels, in the sidebar pane at `sidebar`: where [`draw`] puts their text.
#[must_use]
pub fn label_rows(sidebar: Rect) -> Vec<Rect> {
    placed_rows(sidebar).into_iter().filter(|(row, _)| matches!(row, Row::Label(_))).map(|(_, rect)| rect).collect()
}

/// The row of each page in the sidebar pane at `sidebar`, in the sidebar's order.
#[must_use]
pub fn page_rows(sidebar: Rect) -> Vec<(Page, Rect)> {
    placed_rows(sidebar)
        .into_iter()
        .filter_map(|(row, rect)| match row {
            Row::Nav(page) => Some((*page, rect)),
            Row::Label(_) | Row::Gap => None,
        })
        .collect()
}

/// The count a page's row shows at its end: on the queue's row, `listed` (`Repos::running_len`: the running task or
/// the work without a job, and each task that waits; not a run's own task rows), when there are any.
#[must_use]
pub fn badge(page: Page, listed: usize) -> Option<String> {
    (page == Page::Queue && listed > 0).then(|| listed.to_string())
}

/// What the shell shows that is not its layout.
#[derive(Clone, Copy, Debug)]
pub struct Shown<'a> {
    /// Light or dark.
    pub mode: Mode,
    /// How many rows the queue lists (`Repos::running_len`): what runs, with or without a job, and what waits.
    pub listed: usize,
    /// What the status bar says; `None` for the app's name and version.
    pub status: Option<&'a Status>,
    /// The title of a screen a page went on to (the forks of a repository): the top row then has a round button back
    /// in the sidebar button's place, and this title in place of the page's name.
    pub back: Option<&'a str>,
    /// The news about a newer version ("Version 9.0.0 is out"), at the status bar's right end while there is one: a
    /// click on it opens Settings on `DevAssist` ([`Pressed::news`]).
    pub news: Option<&'a str>,
    /// The title the settings give (`Repos::title`), in the sidebar's top row in place of `DevAssist`; `None` while
    /// nothing is loaded, which shows `DevAssist`.
    pub title: Option<&'a str>,
}

/// What the round button back to the page says on hover.
const BACK: &str = "Back to the repositories";

/// What a person pressed in the shell in a frame ([`draw`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Pressed {
    /// The round button back to the page, in the sidebar button's place.
    pub back: bool,
    /// A row at the sidebar's foot.
    pub foot: Option<Foot>,
    /// The news about a newer version at the status bar's right end.
    pub news: bool,
}

/// Draws the frame's text, icons and buttons over the pictures of [`wants`] for `layout`. A press on the sidebar
/// button flips `sidebar_shown`, a press on a page's row in the sidebar chooses `page`; the new layout is drawn from
/// the next frame on. The panel is the screen's to draw. With [`Shown::back`] the sidebar button's place holds the
/// button back instead (the sidebar keeps its state). Gives back whether that button was pressed, and the row at the
/// sidebar's foot that was ([`Foot`]), for the window to do.
pub fn draw(ui: &mut Ui, layout: &Layout, sidebar_shown: &mut bool, page: &mut Page, shown: Shown<'_>) -> Pressed {
    let palette = theme::palette(shown.mode);
    let maximized = ui.ctx().input(|i| i.viewport().maximized.unwrap_or(false));
    let (drag, captions) = top_row(ui, layout, maximized);
    // Only the primary button moves the window; a right or middle drag there does nothing.
    if drag.drag_started_by(PointerButton::Primary) {
        ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
    }
    // Under an overlay, a double click whose first click opened it (on "Update all", say) is not the top row's.
    if drag.double_clicked() && (!overlay::is_open(ui.ctx()) || overlay::fresh_click(ui, &drag)) {
        ui.ctx().send_viewport_cmd(ViewportCommand::Maximized(!maximized));
    }

    // The rest of a double click whose first click closed an overlay chooses nothing here.
    let stale = overlay::stale_click(ui.ctx());
    // Shown again, the sidebar's rows come in from the left over its glass, which is whole at once; hidden, they go.
    let ctx = ui.ctx().clone();
    let arrival = match widgets::came(&ctx, sidebar_arrival(), layout.sidebar.is_positive()) {
        Some((since, false)) if layout.sidebar.is_positive() => widgets::arrive(&ctx, sidebar_arrival().with(since), vec2(-ARRIVE_SLIDE, 0.0)),
        _ => widgets::Arrival::WHOLE,
    };
    let mut foot = None;
    if layout.sidebar.is_positive()
        && let Some(chosen) =
            widgets::arriving(&ctx, ui.layer_id(), arrival, &[], || draw_sidebar(ui, layout.sidebar, (*page, shown.listed, shown.title), palette))
        && !stale
    {
        match chosen {
            Chosen::Page(chosen) => *page = chosen,
            Chosen::Foot(row) => foot = Some(row),
        }
        ui.ctx().request_repaint();
    }

    let painter = ui.painter().clone();
    let toggle = layout.toggle;
    let mut back = false;
    // The second, third and later clicks of a quick run whose first click was on back are the rest of that press: back
    // put the sidebar's button in its place, which does not act on them. Remembered by this button alone: a quick click
    // anywhere else before it is no first click of its own, and a click it swallowed keeps the run its own.
    let after_back = Id::unique("shell-back-clicked");
    let (second, clicked_now) = ui.input(|input| {
        let clicks = &input.pointer;
        (clicks.button_double_clicked(PointerButton::Primary) || clicks.button_triple_clicked(PointerButton::Primary), clicks.any_click())
    });
    let second = second && ui.ctx().data(|data| data.get_temp::<bool>(after_back).unwrap_or(false));
    let mut clicked_back = false;
    let mut swallowed = false;
    if shown.back.is_some() {
        let response = ui.interact(toggle, ui.scope_id().with(BACK_BUTTON), Sense::CLICK).on_hover_text(BACK);
        response.widget_info(|| WidgetInfo::labeled(Role::Button, true, BACK));
        let fill = widgets::hover_fill(&response, Color32::TRANSPARENT, palette.on_glass.gamma_multiply(HOVER_OPACITY));
        if fill != Color32::TRANSPARENT {
            painter.circle_filled(toggle.center(), toggle.height() / 2.0, fill);
        }
        // Held down, its arrow sinks; its fill stays.
        let down = widgets::press_sink(&response);
        clicked_back = response.clicked();
        back = clicked_back && !stale && !second;
        if back {
            ui.ctx().request_repaint();
        }
        draw_icon(&painter, toggle.center() + down, Icon::ArrowLeft, ICON, palette.on_glass);
    } else {
        let clicked = ui.interact(toggle, ui.scope_id().with(SIDEBAR_TOGGLE), Sense::CLICK).on_hover_text("Show or hide the sidebar").clicked();
        swallowed = clicked && second;
        if clicked && !stale && !second {
            *sidebar_shown = !*sidebar_shown;
            ui.ctx().request_repaint();
        }
        draw_icon(&painter, toggle.center(), Icon::PanelLeft, ICON, palette.on_glass);
    }
    if clicked_now {
        ui.ctx().data_mut(|data| data.insert_temp(after_back, clicked_back || swallowed));
    }
    let title = layout.title;
    let words = shown.back.unwrap_or(page.name());
    painter.with_clip_rect(title).text(pos2(title.left(), title.center().y), Align2::LEFT_CENTER, words, title_font(), palette.on_glass);
    for (icon, command, rect, response) in captions {
        let (hover, hover_mark) = if icon == Icon::X { (palette.danger, palette.on_dark_glass) } else { (palette.selection, palette.on_glass) };
        let fill = widgets::hover_fill(&response, Color32::TRANSPARENT, hover);
        let mark = widgets::tint(ui.ctx(), widgets::hover_id(&response), widgets::lit(&response), palette.on_glass, hover_mark);
        ui.painter().rect_filled(rect, RADIUS_ROW, fill);
        // Held down, its mark sinks; its fill stays (the close button's opaque fill cannot be stronger: the sink is
        // its pressed look).
        draw_icon(ui.painter(), rect.center() + widgets::press_sink(&response), icon, ICON, mark);
        if response.clicked() {
            ui.ctx().send_viewport_cmd(command);
        }
    }

    let news = draw_status(ui, layout.status, (shown.status, shown.news), palette);
    // Not under an overlay, nor for the rest of a double click whose first click closed one.
    let news = news && !overlay::is_open(ui.ctx()) && !stale;
    if news {
        ui.ctx().request_repaint();
    }
    Pressed { back, foot, news }
}

/// The place of the sidebar's rows, as it notes whether they are shown ([`widgets::came`]) and names their arrival.
pub(crate) fn sidebar_arrival() -> Id {
    Id::unique("shell-sidebar-arrival")
}

/// One of the window's own buttons: its icon, what it asks of the window, where it is and what it heard.
type Caption = (Icon, ViewportCommand, Rect, Response);

/// What the top row heard: its empty part, which moves the window (and maximises it on a double click), and the
/// window's own buttons in `layout.captions`, from the right (close, maximise or restore, minimise; none on macOS,
/// where the system draws them). The buttons are placed after the empty part, so they take their own presses.
///
/// While an overlay is open they are placed on a small layer above it ([`overlay::above`]), across the row's own
/// height only: the window can be moved, minimised, maximised and closed under a dialog, and nothing else under
/// the overlay is reached (the sidebar button and the title lie in the empty part, which only moves the window).
/// They are still painted with the shell, under the scrim, so they look like the rest of the row there.
fn top_row(ui: &mut Ui, layout: &Layout, maximized: bool) -> (Response, Vec<Caption>) {
    let window = ui.ctx().content_rect();
    let above = overlay::is_open(ui.ctx());
    // Without an overlay the empty part reaches down to the panes' gap, as the title bar it replaces did.
    let bottom = if above { layout.toggle.bottom() } else { layout.toggle.bottom() + INSET };
    let bar = Rect::from_min_max(pos2(layout.toggle.left(), window.top()), pos2(window.right(), bottom));
    let buttons = if cfg!(target_os = "macos") {
        Vec::new()
    } else {
        vec![
            (Icon::X, "Close", ViewportCommand::Close),
            (Icon::Square, if maximized { "Restore" } else { "Maximise" }, ViewportCommand::Maximized(!maximized)),
            (Icon::Minus, "Minimise", ViewportCommand::Minimized(true)),
        ]
    };
    let place = |ui: &mut Ui| {
        let drag = ui.interact(bar, Id::unique("window-drag"), Sense::CLICK | Sense::DRAG);
        let mut right = layout.captions.right();
        let captions = buttons
            .into_iter()
            .map(|(icon, hint, command)| {
                let rect = Rect::from_min_max(pos2(right - CAPTION_BUTTON, layout.captions.top()), pos2(right, layout.captions.bottom()));
                right = rect.left();
                let response = ui.interact(rect, Id::unique(("window-caption", icon.name())), Sense::CLICK).on_hover_text(hint);
                (icon, command, rect, response)
            })
            .collect();
        (drag, captions)
    };
    if above { overlay::above(ui.ctx(), Id::unique("window-top-row"), bar, place) } else { place(ui) }
}

/// Paints the frosted panel at `panel` from `sheet`, when there is one: the sheet a screen is drawn on.
pub fn frosted_panel(ui: &Ui, panel: Rect, sheet: Option<&Sheet>) {
    if let Some(sheet) = sheet {
        frost::paint(ui.painter(), Rect::from_min_size(Pos2::ZERO, ui.ctx().content_rect().size()), panel, RADIUS_PANEL, sheet);
    }
}

/// The room each of the status bar's notes keeps for its words when the bar has `room` points inside its padding,
/// its message is `text` wide and kept whole, and the notes' words are `words` wide: all of them while they fit;
/// else they give way from the last, the folder's path at `path` cut to what is left as long as that is at least
/// [`STATUS_PATH_LEAST`]. `None` for a note that gave way. Each note takes its icon and [`STATUS_GAP`] before it too.
#[must_use]
pub fn notes_fit(room: f32, text: f32, words: &[f32], path: Option<usize>) -> Vec<Option<f32>> {
    let mut shown: Vec<Option<f32>> = words.iter().copied().map(Some).collect();
    let used = |shown: &[Option<f32>]| shown.iter().flatten().map(|words| STATUS_GAP + STATUS_ICON + STATUS_ICON_GAP + words).sum::<f32>();
    for at in (0..shown.len()).rev() {
        let over = text + used(&shown) - room;
        if over <= 0.0 {
            break;
        }
        let words = shown[at].unwrap_or_default();
        shown[at] = (Some(at) == path && words - over >= STATUS_PATH_LEAST).then_some(words - over);
    }
    shown
}

/// Draws the status bar's text at `status`: the screen's message at the left (in the danger colour when it is an
/// error), what is switched on at the right, each with its icon. Unless the message is kept whole
/// ([`Status::keep_text`], where the notes give way: [`notes_fit`]), the notes are kept and the message is cut. A
/// folder's path among the notes is cut from its left, and shows all of it on hover. The news about a newer version
/// (`news`) stands at the very right end, before the notes, in the text colour with its icon; says whether it was
/// clicked.
fn draw_status(ui: &Ui, status: Rect, (shown, news): (Option<&Status>, Option<&str>), palette: Palette) -> bool {
    let painter = ui.painter().with_clip_rect(status);
    let small = font(TEXT_SMALL, FontFamily::Proportional);
    let y = status.center().y;
    let left = status.left() + STATUS_PADDING;
    // The news first, at the right end: the notes and the message keep to the room left of it.
    let mut end = status.right() - STATUS_PADDING;
    let mut clicked = false;
    let mut news_place = None;
    if let Some(news) = news {
        let drawn = painter.text(pos2(end, y), Align2::RIGHT_CENTER, news, small.clone(), palette.on_glass);
        let icon_centre = pos2(drawn.left() - STATUS_ICON_GAP - STATUS_ICON / 2.0, y);
        widgets::draw_icon(&painter, icon_centre, Icon::ArrowDownToLine, STATUS_ICON, palette.on_glass);
        let place = Rect::from_min_max(pos2(icon_centre.x - STATUS_ICON / 2.0, status.top()), pos2(drawn.right(), status.bottom())).intersect(status);
        let response = ui.interact(place, Id::unique("status-news"), Sense::CLICK).on_hover_cursor(egui::CursorIcon::PointingHand);
        response.widget_info(|| WidgetInfo::labeled(Role::Button, true, news));
        // Its own press, also while a run makes the whole bar a button (placed after this one, it would take the click):
        // a click let go on the news is the news's, and that bar's handler leaves it alone (`on_news`).
        let let_go_here = ui.input(|input| input.pointer.primary_clicked() && input.pointer.interact_pos().is_some_and(|at| place.contains(at)));
        clicked = response.clicked() || let_go_here;
        news_place = Some(place);
        end = place.left() - STATUS_GAP;
    }
    ui.ctx().data_mut(|data| data.insert_temp(news_place_id(), news_place));
    let (text, colour) = match shown {
        Some(status) => (status.text.clone(), if status.error { palette.danger } else { palette.quiet }),
        None => (idle_status(), palette.quiet),
    };
    let notes = shown.map_or(&[][..], |status| status.notes.as_slice());
    let path = shown.and_then(|status| status.path);
    let words: Vec<f32> = notes.iter().map(|(_, words)| widgets::width(&painter, words, &small)).collect();
    let room = end - left;
    let fit = if shown.is_some_and(|status| status.keep_text) {
        notes_fit(room, widgets::width(&painter, &text, &small), &words, path)
    } else {
        words.iter().copied().map(Some).collect()
    };
    let mut right = end;
    for (at, ((icon, words), fit)) in notes.iter().zip(fit).enumerate().rev() {
        let Some(fit) = fit else { continue };
        let said = if Some(at) == path { widgets::path_tail(words, &small, fit, ui) } else { words.clone() };
        let drawn = painter.text(pos2(right, y), Align2::RIGHT_CENTER, &said, small.clone(), palette.quiet);
        widgets::draw_icon(&painter, pos2(drawn.left() - STATUS_ICON_GAP - STATUS_ICON / 2.0, y), *icon, STATUS_ICON, palette.quiet);
        if Some(at) == path {
            ui.interact(drawn.intersect(status), Id::unique(("status-path", at)), Sense::hover()).on_hover_text(words);
        }
        right = drawn.left() - STATUS_ICON_GAP - STATUS_ICON - STATUS_GAP;
    }
    let said = widgets::ellipsis(&text, &small, right - left, ui);
    let (gone, shown) = notice_fade(ui.ctx(), (text, colour), (said.clone(), pos2(left, y)));
    if let Some(gone) = gone {
        // Kept to the room the message has now: the old words never lie over the notes.
        let room = Rect::from_min_max(pos2(status.left(), status.top()), pos2(right.max(status.left()), status.bottom())).intersect(status);
        let clipped = painter.with_clip_rect(room);
        clipped.text(gone.at, Align2::LEFT_CENTER, gone.painted, small.clone(), gone.colour.gamma_multiply(gone.opacity));
    }
    // At rest the words are in their own colour, untouched.
    let colour = if shown < 1.0 { colour.gamma_multiply(shown) } else { colour };
    painter.text(pos2(left, y), Align2::LEFT_CENTER, said, small, colour);
    clicked
}

/// Where this frame's status bar placed the news about a newer version, in egui's memory.
fn news_place_id() -> Id {
    Id::unique("status-news-place")
}

/// Whether this frame's pointer is on the news at the status bar's right end ([`draw`] placed it earlier in the frame):
/// a screen whose whole status bar is a button (a hidden run) leaves such a click to the news.
#[must_use]
pub(crate) fn on_news(ctx: &egui::Context) -> bool {
    let place = ctx.data(|data| data.get_temp::<Option<Rect>>(news_place_id())).flatten();
    place.is_some_and(|place| ctx.input(|input| input.pointer.interact_pos().is_some_and(|at| place.contains(at))))
}

/// The status bar's message as drawn: the words given (`text`, in `colour`), and the words painted (cut to their
/// room) at `at`.
#[derive(Clone, Debug, PartialEq)]
struct Said {
    /// The message as the screen gave it.
    text: String,
    /// Its colour.
    colour: Color32,
    /// What of it was painted.
    painted: String,
    /// Where (its left end, on the bar's centre line).
    at: Pos2,
}

/// What the status bar keeps of its message between passes.
#[derive(Clone, Debug)]
struct Notice {
    /// The message drawn in the last pass.
    now: Said,
    /// The pass it was drawn in.
    pass: u64,
    /// How many times the message changed or the bar came back: each change fades in (and the one before out) as a
    /// movement of its own.
    changes: u64,
    /// The message came by a change, and fades in; else it was the first one drawn, there at once.
    fades: bool,
    /// The opacity the message was drawn at.
    shown: f32,
    /// The message before it, kept to fade out, and the opacity it had when it was replaced (one still fading in
    /// fades out from where it had come to).
    gone: Option<(Said, f32)>,
}

/// A message that fades out, with how far: its opacity, from 1 down to 0.
struct Fading {
    /// What was painted.
    painted: String,
    /// Where.
    at: Pos2,
    /// Its colour.
    colour: Color32,
    /// Its opacity now.
    opacity: f32,
}

/// The status bar's message fading: a new message (other words or another colour than in the last pass) fades in over
/// [`theme::MOTION_TINT`], and the one it replaced fades out over the same time from a kept copy of its words where
/// they were painted (so nothing moves), from the opacity they had (a message replaced while still fading in fades out
/// from there, never back from full). The new words are there in the very frame they are given, and the old
/// words go in the frame they are dropped, as without motion; only their opacity moves. The first message drawn, and
/// one after a pass the bar was not drawn in, are there at once. Gives the message fading out, if any, and the
/// opacity of the message shown: exactly 1 at rest and with motion off.
fn notice_fade(ctx: &egui::Context, (text, colour): (String, Color32), (said, at): (String, Pos2)) -> (Option<Fading>, f32) {
    let id = Id::unique("status-notice");
    let pass = ctx.cumulative_pass_nr();
    let now = Said { text, colour, painted: said, at };
    let kept = ctx.data(|data| data.get_temp::<Notice>(id));
    let (changes, fades, gone) = match kept {
        Some(kept) if kept.pass.saturating_add(1) == pass => {
            if (kept.now.text.as_str(), kept.now.colour) == (now.text.as_str(), now.colour) {
                (kept.changes, kept.fades, kept.gone)
            } else {
                (kept.changes.wrapping_add(1), true, Some((kept.now, kept.shown)))
            }
        }
        Some(kept) => (kept.changes.wrapping_add(1), false, None),
        None => (0, false, None),
    };
    let shown = if fades { motion::flag_from(ctx, id.with(("in", changes)), true, false, theme::MOTION_TINT, Ease::Linear) } else { 1.0 };
    let fading = gone.as_ref().map(|(gone, from)| {
        (gone, *from, from * (1.0 - motion::flag_from(ctx, id.with(("out", changes)), true, false, theme::MOTION_TINT, Ease::Linear)))
    });
    let fading = fading.filter(|(.., opacity)| *opacity > 0.0);
    let out = fading.as_ref().map(|(gone, _, opacity)| Fading { painted: gone.painted.clone(), at: gone.at, colour: gone.colour, opacity: *opacity });
    let gone = fading.map(|(gone, from, _)| (gone.clone(), from));
    ctx.data_mut(|data| data.insert_temp(id, Notice { now, pass, changes, fades, shown, gone }));
    (out, shown)
}

/// A row of the sidebar.
enum Row {
    /// A page to go to.
    Nav(Page),
    /// The label over a group of rows.
    Label(&'static str),
    /// The gap before a group.
    Gap,
}

/// The rows from the sidebar's top, below the workspace.
const TOP_ROWS: [Row; 9] = [
    Row::Gap,
    Row::Nav(Page::Home),
    Row::Gap,
    Row::Label("Tools"),
    Row::Nav(Page::Repositories),
    Row::Gap,
    Row::Label("Running"),
    Row::Nav(Page::Queue),
    Row::Nav(Page::LastUpdate),
];

/// A row at the sidebar's foot: each opens one of the window's own overlays.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Foot {
    /// "Go to a tool".
    Palette,
    /// "Settings".
    Settings,
    /// "Help".
    Help,
}

impl Foot {
    /// Whether the row takes a press: each of them does, and opens its overlay.
    #[must_use]
    pub fn takes_press(self) -> bool {
        matches!(self, Foot::Palette | Foot::Settings | Foot::Help)
    }
}

/// The rows at the sidebar's foot, from the top.
const FOOT_ROWS: [(Foot, Icon, &str); 3] =
    [(Foot::Palette, Icon::Search, "Go to a tool"), (Foot::Settings, Icon::Settings, "Settings"), (Foot::Help, Icon::CircleHelp, "Help")];

/// The rows at the foot of the sidebar pane at `sidebar`, from the top, each with the rectangle it fills.
#[must_use]
pub fn foot_rows(sidebar: Rect) -> Vec<(Foot, Rect)> {
    let mut bottom = sidebar.bottom() - SIDEBAR_PADDING;
    let mut rows: Vec<(Foot, Rect)> = FOOT_ROWS
        .iter()
        .rev()
        .map(|(foot, _, _)| {
            let row = row_at(sidebar, bottom - NAV_ROW, NAV_ROW);
            bottom -= NAV_ROW + ROW_GAP;
            (*foot, row)
        })
        .collect();
    rows.reverse();
    rows
}

/// What a press in the sidebar chose: a page, or a row at its foot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Chosen {
    /// A page's row.
    Page(Page),
    /// A row at the foot.
    Foot(Foot),
}

/// A row of the sidebar's top part (not its gaps) with the rectangle it fills, in the pane at `sidebar`.
fn placed_rows(sidebar: Rect) -> Vec<(&'static Row, Rect)> {
    let mut placed = Vec::new();
    let mut top = sidebar.top() + SIDEBAR_TOP + WORKSPACE_MARK;
    let mut after_nav = false;
    for row in &TOP_ROWS {
        match row {
            Row::Gap => top += GROUP_GAP,
            Row::Label(_) => {
                placed.push((row, row_at(sidebar, top, LABEL_ROW)));
                top += LABEL_ROW + LABEL_GAP;
            }
            Row::Nav(..) => {
                if after_nav {
                    top += ROW_GAP;
                }
                placed.push((row, row_at(sidebar, top, NAV_ROW)));
                top += NAV_ROW;
            }
        }
        after_nav = matches!(row, Row::Nav(..));
    }
    placed
}

/// The row of `height` at `top` across the sidebar pane at `sidebar`, inside its padding.
fn row_at(sidebar: Rect, top: f32, height: f32) -> Rect {
    Rect::from_min_max(pos2(sidebar.left() + SIDEBAR_PADDING, top), pos2(sidebar.right() - SIDEBAR_PADDING, top + height))
}

/// Draws the sidebar's rows into the pane at `sidebar`, `page` chosen, `listed` rows in the queue's list and `title`
/// in its top row; gives back the row that was pressed: a page's, or one at the foot that takes a press
/// ([`Foot::takes_press`]).
fn draw_sidebar(ui: &Ui, sidebar: Rect, (page, listed, title): (Page, usize, Option<&str>), palette: Palette) -> Option<Chosen> {
    let painter = ui.painter().with_clip_rect(sidebar);
    draw_workspace(&painter, row_at(sidebar, sidebar.top() + SIDEBAR_TOP, WORKSPACE_MARK), title.unwrap_or(APP_TITLE), palette);
    let mut pressed = None;
    let rows = placed_rows(sidebar);
    let gliding = chosen_mark(ui, &painter, &rows, page, palette);
    for (row, rect) in rows {
        match *row {
            Row::Label(text) => {
                let small = font(TEXT_SMALL, FontFamily::Proportional);
                painter.text(pos2(rect.left() + ROW_PADDING, rect.center().y), Align2::LEFT_CENTER, text, small, palette.quiet);
            }
            Row::Nav(target) => {
                let response = ui.interact(rect.intersect(sidebar), ui.scope_id().with(("page", target.name())), Sense::CLICK);
                response.widget_info(|| WidgetInfo::selected(Role::Button, true, target == page, target.name()));
                let hover = widgets::hover_fill(&response, Color32::TRANSPARENT, palette.on_glass.gamma_multiply(HOVER_OPACITY));
                let fill = widgets::tint(ui.ctx(), response.id.with("chosen"), target == page, hover, palette.selection);
                let fill = match (gliding, target == page) {
                    (false, _) => fill,
                    (true, true) => Color32::TRANSPARENT,
                    (true, false) => hover,
                };
                // Held down, its icon, words and badge sink; its fill stays.
                let down = widgets::press_sink(&response);
                draw_nav(&painter, rect, target.icon(), target.name(), (fill, down), palette);
                if let Some(count) = badge(target, listed) {
                    draw_badge(&painter, rect.translate(down), count, palette);
                }
                if response.clicked() {
                    pressed = Some(Chosen::Page(target));
                }
            }
            Row::Gap => {}
        }
    }

    for ((foot, icon, text), (_, rect)) in FOOT_ROWS.into_iter().zip(foot_rows(sidebar)) {
        if !foot.takes_press() {
            draw_nav(&painter, rect, icon, text, (Color32::TRANSPARENT, Vec2::ZERO), palette);
            continue;
        }
        let response =
            ui.interact(rect.intersect(sidebar), ui.scope_id().with(("foot", text)), Sense::CLICK).on_hover_cursor(egui::CursorIcon::PointingHand);
        response.widget_info(|| WidgetInfo::labeled(Role::Button, true, text));
        let fill = widgets::hover_fill(&response, Color32::TRANSPARENT, palette.on_glass.gamma_multiply(HOVER_OPACITY));
        // Held down, its icon and words sink; its fill stays.
        draw_nav(&painter, rect, icon, text, (fill, widgets::press_sink(&response)), palette);
        if response.clicked() {
            pressed = Some(Chosen::Foot(foot));
        }
    }
    pressed
}

/// The chosen page's mark among the sidebar's `rows`: while it glides from the page chosen before
/// ([`widgets::glide`]), paints it with `painter` and says so (the rows then paint no mark of their own); at rest
/// paints nothing, the chosen row's own fill being the mark.
fn chosen_mark(ui: &Ui, painter: &Painter, rows: &[(&'static Row, Rect)], page: Page, palette: Palette) -> bool {
    let place_of = |key: Id| {
        rows.iter().find_map(|(row, rect)| match row {
            Row::Nav(target) if Id::unique(target.name()) == key => Some(*rect),
            _ => None,
        })
    };
    let Some(target) = place_of(Id::unique(page.name())) else { return false };
    let mark = ui.scope_id().with("sidebar-chosen-mark");
    let drawn = widgets::glide(ui.ctx(), mark, mark, Id::unique(page.name()), target, place_of);
    let gliding = drawn != target;
    if gliding {
        painter.rect_filled(drawn, RADIUS_ROW, palette.selection);
    }
    gliding
}

/// What the sidebar's top row and the system's window title say while nothing gives another title.
pub const APP_TITLE: &str = "DevAssist";

/// Draws the workspace row: the wrench on an accent square, `title` (cut with an ellipsis to the row) and the version.
fn draw_workspace(painter: &Painter, row: Rect, title: &str, palette: Palette) {
    let mark = Rect::from_min_size(pos2(row.left() + ROW_PADDING, row.top()), Vec2::splat(WORKSPACE_MARK));
    painter.rect_filled(mark, RADIUS_SMALL, palette.accent);
    draw_icon(painter, mark.center(), Icon::Wrench, ICON, palette.on_dark_glass);
    let x = mark.right() + ICON_GAP;
    let medium = font(TEXT, assets::medium_family());
    let title = widgets::ellipsis_in(painter, title, &medium, (row.right() - ROW_PADDING - x).max(0.0));
    let name = painter.layout_no_wrap(title, medium, palette.on_glass);
    let version = painter.layout_no_wrap(format!("Version {VERSION}"), font(TEXT_SMALL, FontFamily::Proportional), palette.quiet);
    let top = mark.center().y - f32::midpoint(name.size().y, version.size().y);
    let below = top + name.size().y;
    painter.galley(pos2(x, top), name, palette.on_glass);
    painter.galley(pos2(x, below), version, palette.quiet);
}

/// Draws a row of the sidebar's navigation at `row` on `fill`, its icon and words moved by `down` (a press's sink).
fn draw_nav(painter: &Painter, row: Rect, icon: Icon, text: &str, (fill, down): (Color32, Vec2), palette: Palette) {
    painter.rect_filled(row, RADIUS_ROW, fill);
    let icon_center = pos2(row.left() + ROW_PADDING + ICON / 2.0, row.center().y) + down;
    draw_icon(painter, icon_center, icon, ICON, palette.on_glass);
    painter.text(
        pos2(icon_center.x + ICON / 2.0 + ICON_GAP, row.center().y + down.y),
        Align2::LEFT_CENTER,
        text,
        font(TEXT, assets::medium_family()),
        palette.on_glass,
    );
}

/// Draws the badge with `count` at the right end of the sidebar row at `row`.
fn draw_badge(painter: &Painter, row: Rect, count: String, palette: Palette) {
    let small = font(TEXT_SMALL, assets::medium_family());
    let galley = painter.layout_no_wrap(count, small, palette.on_glass);
    let right = row.right() - BADGE_INSET;
    let badge = Rect::from_min_max(
        pos2(right - galley.size().x - 2.0 * BADGE_PAD, row.center().y - BADGE_HEIGHT / 2.0),
        pos2(right, row.center().y + BADGE_HEIGHT / 2.0),
    );
    painter.rect_filled(badge, RADIUS_SMALL, palette.selection);
    painter.galley(badge.center() - galley.size() / 2.0, galley, palette.on_glass);
}

#[cfg(test)]
mod tests {
    use egui::{Event, Modifiers, PointerButton, RawInput};

    use super::*;
    use crate::overlay;
    use crate::theme::{MOTION_GLIDE, MOTION_TINT};
    use crate::widgets::tests::{Moving, filled, moving};

    /// What the window was asked to do over frames of the shell at 1440 by 900, under an open dialog when
    /// `dialog`; and whether the sidebar is shown and which page is chosen after them. Each frame is its time in
    /// seconds and its events.
    fn asked(dialog: bool, frames: Vec<(f64, Vec<Event>)>) -> (Vec<ViewportCommand>, bool, Page) {
        let ctx = crate::widgets::tests::context();
        let layout = layout(egui::vec2(1440.0, 900.0), true, false);
        let (mut shown, mut page) = (true, Page::Repositories);
        let mut commands = Vec::new();
        for (time, events) in frames {
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(1440.0, 900.0))),
                time: Some(time),
                events,
                ..Default::default()
            };
            let output = ctx.run_ui(input, |ui| {
                let _ = draw(
                    ui,
                    &layout,
                    &mut shown,
                    &mut page,
                    Shown { mode: Mode::Light, listed: 0, status: None, back: None, news: None, title: None },
                );
                if dialog {
                    overlay::show(ui.ctx(), |ui| {
                        let window = ui.ctx().content_rect();
                        overlay::shield(ui, window, Id::unique("test-shield"));
                        overlay::scrim(ui, window, theme::palette(Mode::Light));
                    });
                }
            });
            commands.extend(output.viewport_output.values().flat_map(|viewport| viewport.commands.iter().cloned()));
            output.drop_without_applying_deltas();
        }
        (commands, shown, page)
    }

    /// A click at `at`, starting at `time`: the pointer comes, presses and lets go.
    fn click(at: Pos2, time: f64) -> Vec<(f64, Vec<Event>)> {
        let button = |pressed| Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
        vec![(time, vec![Event::PointerMoved(at)]), (time + 0.02, vec![button(true)]), (time + 0.04, vec![button(false)])]
    }

    /// How many times [`run_asked`] asked to show the run in each of `frames` (its time, its events, and whether an
    /// overlay is shown over the screen in it), with a run, at 1440 by 900; the screen has the keyboard while no overlay
    /// is open, as the window gives it.
    fn shown_runs(frames: Vec<(f64, Vec<Event>, bool)>) -> Vec<usize> {
        let ctx = crate::widgets::tests::context();
        let size = egui::vec2(1440.0, 900.0);
        let status = layout(size, true, false).status;
        let mut asked = Vec::new();
        for (time, events, over) in frames {
            let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)), time: Some(time), events, ..Default::default() };
            let output = ctx.run_ui(input, |ui| {
                overlay::settle(ui.ctx());
                let keys = !overlay::is_open(ui.ctx());
                asked.push(run_asked(ui, status, true, keys).len());
                if over {
                    overlay::show(ui.ctx(), |ui| {
                        let window = ui.ctx().content_rect();
                        overlay::shield(ui, window, Id::unique("test-shield"));
                    });
                }
            });
            output.drop_without_applying_deltas();
        }
        asked
    }

    /// `l` pressed (a repeat when `repeat`, with `modifiers` held), and its text.
    fn l_typed(repeat: bool, modifiers: Modifiers) -> Vec<Event> {
        vec![Event::Key { key: egui::Key::L, physical_key: None, pressed: true, repeat, modifiers }, Event::Text("l".to_owned())]
    }

    #[test]
    fn l_and_the_status_bar_show_the_run_once_and_never_under_an_overlay_or_for_a_stale_click() {
        let status = layout(egui::vec2(1440.0, 900.0), true, false).status.center();
        let button = |pressed, time| {
            (time, vec![Event::PointerButton { pos: status, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE }], false)
        };
        // A held key acts once: its repeats do nothing.
        let held = shown_runs(vec![
            (0.0, Vec::new(), false),
            (0.1, l_typed(false, Modifiers::NONE), false),
            (0.2, l_typed(true, Modifiers::NONE), false),
            (0.3, l_typed(true, Modifiers::NONE), false),
        ]);
        assert_eq!(held, [0, 1, 0, 0], "a held l");
        // Typed with Ctrl, Alt or Cmd held, `l` is no key here.
        for modifiers in [Modifiers::CTRL, Modifiers::ALT, Modifiers::COMMAND, Modifiers::MAC_CMD] {
            assert_eq!(shown_runs(vec![(0.0, Vec::new(), false), (0.1, l_typed(false, modifiers), false)]), [0, 0], "l with {modifiers:?}");
        }
        // `l` and a click in the same frame: one.
        let mut both = l_typed(false, Modifiers::NONE);
        both.extend([Event::PointerMoved(status)]);
        let frames = vec![(0.0, vec![Event::PointerMoved(status)], false), button(true, 0.1), (0.2, [both, button(false, 0.2).1].concat(), false)];
        assert_eq!(shown_runs(frames), [0, 0, 1], "l and a click at once");
        // Under an overlay: neither `l` nor a click on the status bar.
        let under = vec![
            (0.0, Vec::new(), true),
            (0.1, l_typed(false, Modifiers::NONE), true),
            (0.2, vec![Event::PointerMoved(status)], true),
            (button(true, 0.3).0, button(true, 0.3).1, true),
            (button(false, 0.4).0, button(false, 0.4).1, true),
        ];
        assert_eq!(shown_runs(under), [0, 0, 0, 0, 0], "under an overlay");
        // A double click whose first click closed the overlay: its second click is no click on the status bar; a click
        // of its own later is.
        let mut frames =
            vec![(0.0, Vec::new(), true), (0.05, vec![Event::PointerMoved(status)], true), (button(true, 0.1).0, button(true, 0.1).1, true)];
        // The first click's release closes it: the overlay is not shown from that frame on.
        frames.push(button(false, 0.12));
        frames.push((0.14, Vec::new(), false));
        frames.push(button(true, 0.2));
        frames.push(button(false, 0.22));
        frames.push((0.3, Vec::new(), false));
        frames.push(button(true, 2.0));
        frames.push(button(false, 2.02));
        let asked = shown_runs(frames);
        assert_eq!(asked[..8], [0, 0, 0, 0, 0, 0, 0, 0], "the rest of the double click that closed the overlay acted: {asked:?}");
        assert_eq!(asked[9], 1, "a fresh click did nothing: {asked:?}");
    }

    #[test]
    fn the_window_is_closed_minimised_and_maximised_under_a_dialog() {
        if cfg!(target_os = "macos") {
            return; // The system draws the window's buttons there.
        }
        let captions = layout(egui::vec2(1440.0, 900.0), true, false).captions;
        let button = |index: f32| pos2(captions.right() - CAPTION_BUTTON * (index + 0.5), captions.center().y);
        for dialog in [false, true] {
            let at = |index: f32| [vec![(0.0, Vec::new())], click(button(index), 0.1)].concat();
            let (commands, ..) = asked(dialog, at(0.0));
            assert!(commands.iter().any(|command| matches!(command, ViewportCommand::Close)), "close, dialog {dialog}: {commands:?}");
            let (commands, ..) = asked(dialog, at(1.0));
            assert!(commands.iter().any(|command| matches!(command, ViewportCommand::Maximized(true))), "maximise, dialog {dialog}: {commands:?}");
            let (commands, ..) = asked(dialog, at(2.0));
            assert!(commands.iter().any(|command| matches!(command, ViewportCommand::Minimized(true))), "minimise, dialog {dialog}: {commands:?}");
        }
    }

    #[test]
    fn the_window_is_moved_and_maximised_by_its_top_row_under_a_dialog() {
        let at = pos2(700.0, 30.0);
        let button = |pressed, at| Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
        let drag = vec![
            (0.0, Vec::new()),
            (0.1, vec![Event::PointerMoved(at)]),
            (0.12, vec![button(true, at)]),
            (0.2, vec![Event::PointerMoved(at + egui::vec2(40.0, 0.0))]),
            (0.3, vec![Event::PointerMoved(at + egui::vec2(80.0, 0.0))]),
        ];
        let double = [vec![(0.0, Vec::new())], click(at, 0.1), click(at, 0.2)].concat();
        for dialog in [false, true] {
            let (commands, ..) = asked(dialog, drag.clone());
            assert!(commands.iter().any(|command| matches!(command, ViewportCommand::StartDrag)), "drag, dialog {dialog}: {commands:?}");
            let (commands, ..) = asked(dialog, double.clone());
            assert!(
                commands.iter().any(|command| matches!(command, ViewportCommand::Maximized(true))),
                "double click, dialog {dialog}: {commands:?}"
            );
        }
    }

    #[test]
    fn only_the_primary_button_moves_the_window_by_its_top_row() {
        let at = pos2(700.0, 30.0);
        for button in [PointerButton::Secondary, PointerButton::Middle] {
            let press = |pressed, at| Event::PointerButton { pos: at, button, pressed, modifiers: Modifiers::NONE };
            let drag = vec![
                (0.0, Vec::new()),
                (0.1, vec![Event::PointerMoved(at)]),
                (0.12, vec![press(true, at)]),
                (0.2, vec![Event::PointerMoved(at + egui::vec2(40.0, 0.0))]),
                (0.3, vec![Event::PointerMoved(at + egui::vec2(80.0, 0.0))]),
                (0.4, vec![press(false, at + egui::vec2(80.0, 0.0))]),
            ];
            for dialog in [false, true] {
                let (commands, ..) = asked(dialog, drag.clone());
                assert!(commands.iter().all(|command| !matches!(command, ViewportCommand::StartDrag)), "{button:?}, dialog {dialog}: {commands:?}");
            }
        }
    }

    #[test]
    fn a_double_click_whose_first_click_opened_a_dialog_does_not_maximise_the_window() {
        // A double click on "Update all" in the top row: its first click opens the progress dialog, and the second
        // lands on the top row's empty part above the dialog.
        let ctx = crate::widgets::tests::context();
        let layout = layout(egui::vec2(1440.0, 900.0), true, false);
        let at = pos2(700.0, 30.0);
        let button = |pressed| Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
        let frames = [(0.0, Vec::new()), (0.1, vec![Event::PointerMoved(at)]), (0.12, vec![button(true)]), (0.14, vec![button(false)])];
        // Frames come between the two clicks, as they do at any frame rate: the dialog is drawn whole before the second.
        let second = [(0.16, Vec::new()), (0.18, Vec::new()), (0.2, vec![button(true)]), (0.22, vec![button(false)]), (0.3, Vec::new())];
        let (mut shown, mut page) = (true, Page::Repositories);
        let mut commands = Vec::new();
        let mut opened = false;
        for (index, (time, events)) in frames.into_iter().chain(second).enumerate() {
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(1440.0, 900.0))),
                time: Some(time),
                events,
                ..Default::default()
            };
            let output = ctx.run_ui(input, |ui| {
                let _ = draw(
                    ui,
                    &layout,
                    &mut shown,
                    &mut page,
                    Shown { mode: Mode::Light, listed: 0, status: None, back: None, news: None, title: None },
                );
                // The first click's release opens the dialog, after the shell is drawn, as the screen's button does.
                if index == 3 {
                    overlay::open(ui.ctx(), None);
                    opened = true;
                }
                if opened {
                    overlay::show(ui.ctx(), |ui| {
                        let window = ui.ctx().content_rect();
                        overlay::shield(ui, window, Id::unique("test-shield"));
                    });
                }
            });
            commands.extend(output.viewport_output.values().flat_map(|viewport| viewport.commands.iter().cloned()));
            output.drop_without_applying_deltas();
        }
        assert!(commands.iter().all(|command| !matches!(command, ViewportCommand::Maximized(_))), "{commands:?}");
    }

    #[test]
    fn nothing_else_of_the_shell_is_reached_under_a_dialog() {
        let l = layout(egui::vec2(1440.0, 900.0), true, false);
        let queue = page_rows(l.sidebar).into_iter().find(|(page, _)| *page == Page::Queue).map(|(_, rect)| rect.center()).unwrap();
        let frames = [vec![(0.0, Vec::new())], click(l.toggle.center(), 0.1), click(queue, 1.0)].concat();
        let (_, shown, page) = asked(false, frames.clone());
        assert_eq!((shown, page), (false, Page::Queue), "without a dialog the clicks reach them");
        let (commands, shown, page) = asked(true, frames);
        assert_eq!((shown, page), (true, Page::Repositories), "under a dialog they do not");
        assert!(commands.iter().all(|command| !matches!(command, ViewportCommand::Maximized(_) | ViewportCommand::StartDrag)), "{commands:?}");
    }

    #[test]
    fn a_cut_folder_in_the_status_bar_shows_all_of_it_on_hover() {
        let ctx = crate::widgets::tests::context();
        let size = egui::vec2(1200.0, 700.0);
        let layout = layout(size, true, false);
        let folder = r"D:\code\a-very-long-folder-of-work\with-many-levels\and-more-levels-still\api-fork".to_owned();
        let status = Status {
            text: "13 forks. 6 have changes and a folder. 1 is gone from GitHub. 27 branches and 9 pull requests are saved.".to_owned(),
            notes: vec![(Icon::Folder, folder.clone()), (Icon::Clock, "Fetched 25 Nov 2026".to_owned())],
            keep_text: true,
            path: Some(0),
            ..Status::default()
        };
        let texts = |output: &egui::FullOutput| -> Vec<(String, Rect)> {
            output
                .shapes
                .iter()
                .filter_map(|clipped| match &clipped.shape {
                    egui::Shape::Text(text) => Some((text.galley.text().to_owned(), text.galley.rect.translate(text.pos.to_vec2()))),
                    _ => None,
                })
                .collect()
        };
        let mut cut: Option<Rect> = None;
        let mut hovered = false;
        for step in 0..40 {
            // The pointer comes once, then rests.
            let events = cut.filter(|_| step == 1).map_or_default(|rect| vec![Event::PointerMoved(rect.center())]);
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
                time: Some(f64::from(step) * 0.1),
                events,
                ..Default::default()
            };
            let output = ctx.run_ui(input, |ui| {
                let (mut shown, mut page) = (true, Page::Repositories);
                let _ = draw(
                    ui,
                    &layout,
                    &mut shown,
                    &mut page,
                    Shown { mode: Mode::Light, listed: 0, status: Some(&status), back: None, news: None, title: None },
                );
            });
            let said = texts(&output);
            output.drop_without_applying_deltas();
            assert!(said.iter().any(|(words, _)| *words == status.text), "the sentence is kept whole");
            assert!(said.iter().all(|(words, _)| !words.starts_with("Fetched")), "the fetched day gave way first");
            let shown = said.iter().find(|(words, rect)| words.ends_with("api-fork") && layout.status.contains(rect.center())).cloned();
            let (words, rect) = shown.expect("the folder is drawn, cut");
            assert!(words.starts_with('\u{2026}') && words != folder, "{words}");
            cut = Some(rect);
            hovered |= said.iter().any(|(words, rect)| *words == folder && !layout.status.contains(rect.center()));
        }
        assert!(hovered, "the full folder never showed on hover");
    }

    #[test]
    fn the_layout_is_the_designs_at_1440_by_900() {
        let l = layout(egui::vec2(1440.0, 900.0), true, true); // sidebar shown, with a toolbar
        assert_eq!(l.sidebar, egui::Rect::from_min_size(egui::pos2(12.0, 12.0), egui::vec2(256.0, 876.0)));
        assert_eq!(l.toolbar, egui::Rect::from_min_size(egui::pos2(280.0, 60.0), egui::vec2(1148.0, 36.0)));
        assert_eq!(l.panel.min, egui::pos2(280.0, 108.0));
        assert_eq!(l.panel.max, egui::pos2(1428.0, 844.0));
        assert_eq!(l.captions.max.x, 1428.0);
        assert_eq!(l.captions.width(), 3.0 * theme::CAPTION_BUTTON);
        assert!(l.actions.max.x <= l.captions.min.x - theme::BAR_GAP);
        assert!(l.title.max.x <= l.actions.min.x);
    }

    #[test]
    fn nothing_in_the_layout_overlaps_at_any_size() {
        for width in (960..=2000).step_by(40) {
            for height in (600..=1200).step_by(60) {
                #[expect(clippy::cast_precision_loss, reason = "window sizes of a few thousand points")]
                let size = egui::vec2(width as f32, height as f32);
                let window = egui::Rect::from_min_size(Pos2::ZERO, size);
                for sidebar in [true, false] {
                    for toolbar in [true, false] {
                        let l = layout(size, sidebar, toolbar);
                        let named = [
                            ("sidebar", l.sidebar),
                            ("toggle", l.toggle),
                            ("title", l.title),
                            ("actions", l.actions),
                            ("captions", l.captions),
                            ("toolbar", l.toolbar),
                            ("panel", l.panel),
                            ("status", l.status),
                        ];
                        for (name, rect) in named {
                            assert!(rect.width() >= 0.0 && rect.height() >= 0.0, "{name} {rect:?} at {size:?}");
                            assert!(window.contains_rect(rect), "{name} {rect:?} leaves the window {size:?}");
                        }
                        for (at, (a, first)) in named.iter().enumerate() {
                            for (b, second) in &named[at + 1..] {
                                assert!(!first.intersect(*second).is_positive(), "{a} {first:?} and {b} {second:?} overlap at {size:?}");
                            }
                        }
                        assert_eq!(l.sidebar.is_positive(), sidebar);
                        assert_eq!(l.toolbar.is_positive(), toolbar);
                        assert!(l.toggle.is_positive());
                    }
                }
            }
        }
    }

    #[test]
    fn the_action_room_starts_past_the_titles_words_and_ends_before_the_windows_buttons() {
        let l = layout(egui::vec2(1440.0, 900.0), true, true);
        let room = action_room(&l, 100.0);
        assert_eq!(room.left(), l.title.left() + 100.0 + BAR_GAP);
        assert_eq!((room.right(), room.top(), room.bottom()), (l.actions.right(), l.toggle.top(), l.toggle.bottom()));
        assert!(room.right() <= l.captions.left() - BAR_GAP);
        // At the least window the title's room leaves the actions almost nothing; the room past the words is there.
        let narrow = layout(egui::vec2(960.0, 600.0), true, true);
        assert!(narrow.actions.width() < 20.0);
        assert!(action_room(&narrow, 100.0).width() > 300.0);
        // Words wider than everything leave no room, and nothing leaves the row.
        assert_eq!(action_room(&narrow, 2000.0).width(), 0.0);
    }

    #[test]
    fn a_toolbar_moves_the_panel_down_by_its_row() {
        let size = egui::vec2(1440.0, 900.0);
        let (with, without) = (layout(size, true, true), layout(size, true, false));
        assert_eq!(with.panel.top() - without.panel.top(), BAR_HEIGHT + BAR_GAP);
        assert_eq!(with.panel.bottom(), without.panel.bottom());
        assert_eq!(without.panel, Rect::from_min_size(pos2(280.0, 60.0), egui::vec2(1148.0, 784.0)));
    }

    #[test]
    fn each_page_has_its_row_and_its_name() {
        let names: Vec<&str> = Page::ALL.iter().map(|page| page.name()).collect();
        assert_eq!(names, ["Home", "Repositories", "Queue", "Last update"]);
        let sidebar = layout(egui::vec2(1440.0, 900.0), true, false).sidebar;
        let rows = page_rows(sidebar);
        // The sidebar lists exactly these pages, in this order, from the top.
        assert_eq!(rows.iter().map(|(page, _)| *page).collect::<Vec<_>>(), Page::ALL);
        assert!(rows.windows(2).all(|pair| pair[0].1.bottom() <= pair[1].1.top()), "{rows:?}");
        for (page, rect) in &rows {
            assert!(sidebar.contains_rect(*rect), "{page:?}");
        }
        assert_eq!(rows.iter().find(|(page, _)| *page == Page::Repositories).map(|(_, rect)| rect.top()), Some(164.0));
    }

    #[test]
    fn the_queue_badge_is_there_only_when_something_waits() {
        assert_eq!(badge(Page::Queue, 0), None);
        assert_eq!(badge(Page::Queue, 2), Some("2".to_owned()));
        assert_eq!(badge(Page::Repositories, 2), None);
    }

    #[test]
    fn the_shell_wants_the_designs_panes() {
        let l = layout(egui::vec2(1440.0, 900.0), true, false);
        let wants = wants(&l);
        let by = |id: &str| wants.as_slice().iter().find(|w| w.id == id).unwrap();
        assert_eq!(by("sidebar").rect, egui::Rect::from_min_size(egui::pos2(12.0, 12.0), egui::vec2(256.0, 876.0)));
        assert_eq!((by("sidebar").radius, by("sidebar").surface), (20.0, Surface::Sidebar));
        assert_eq!(by("status").rect, egui::Rect::from_min_size(egui::pos2(280.0, 856.0), egui::vec2(1148.0, 32.0)));
        assert_eq!(by("sidebar-toggle").rect, egui::Rect::from_min_size(egui::pos2(280.0, 12.0), egui::vec2(36.0, 36.0)));
        assert_eq!((l.panel.min, l.panel.max), (egui::pos2(280.0, 60.0), egui::pos2(1428.0, 844.0)));
        assert_eq!((by("status").rect, by("sidebar").rect, by("sidebar-toggle").rect), (l.status, l.sidebar, l.toggle));
    }

    #[test]
    fn the_shell_wants_its_glass_panes_only() {
        for shown in [true, false] {
            let wants = wants(&layout(egui::vec2(1440.0, 900.0), shown, true));
            assert!(wants.as_slice().iter().all(|w| w.surface.is_glass()), "{wants:?}");
            assert!(wants.as_slice().iter().all(|w| w.id != "panel"));
            assert_eq!(wants.as_slice().len(), if shown { 3 } else { 2 });
        }
    }

    #[test]
    fn without_the_sidebar_the_content_takes_its_room() {
        let size = egui::vec2(1440.0, 900.0);
        let wants = wants(&layout(size, false, false));
        assert!(wants.as_slice().iter().all(|w| w.id != "sidebar"));
        assert_eq!(layout(size, false, false).panel.min.x, 12.0);
        assert_eq!(layout(size, false, true).toolbar.min.x, 12.0);
        assert_eq!(layout(size, false, false).panel.max, layout(size, true, false).panel.max);
    }

    #[test]
    fn a_tiny_window_gives_no_pane_with_negative_size() {
        for size in [egui::vec2(0.0, 0.0), egui::vec2(100.0, 40.0)] {
            for shown in [true, false] {
                for toolbar in [true, false] {
                    let l = layout(size, shown, toolbar);
                    assert!(wants(&l).as_slice().iter().all(|w| w.rect.width() > 0.0 && w.rect.height() > 0.0));
                    assert!(l.panel.width() > 0.0 && l.panel.height() > 0.0, "{:?} in {size:?}", l.panel);
                    assert!(l.title.width() >= 0.0 && l.actions.width() >= 0.0 && l.toolbar.width() >= 0.0);
                }
            }
        }
    }
    /// One frame of the shell at 1440 by 900 with motion on, `after` seconds after the last, on `page` and saying
    /// `status`: the shapes it painted.
    fn moving_shell(moving: &mut Moving, after: f64, page: Page, status: Option<&Status>) -> Vec<egui::epaint::ClippedShape> {
        let layout = layout(egui::vec2(1440.0, 900.0), true, false);
        moving
            .frame_with(after, Vec::new(), |ui| {
                let (mut shown, mut page) = (true, page);
                let _ = draw(ui, &layout, &mut shown, &mut page, Shown { mode: Mode::Light, listed: 0, status, back: None, news: None, title: None });
            })
            .1
    }

    /// The sidebar row of `page` at 1440 by 900.
    fn page_row(page: Page) -> Rect {
        let sidebar = layout(egui::vec2(1440.0, 900.0), true, false).sidebar;
        page_rows(sidebar).into_iter().find(|(at, _)| *at == page).unwrap().1
    }

    /// The colour of the text `words` among `shapes`, when it is painted.
    fn ink(shapes: &[egui::epaint::ClippedShape], words: &str) -> Option<Color32> {
        shapes.iter().find_map(|clipped| match &clipped.shape {
            egui::Shape::Text(text) if text.galley.text() == words => Some(text.fallback_color),
            _ => None,
        })
    }

    #[test]
    fn the_chosen_pages_mark_glides_to_the_page_chosen_next() {
        let selection = theme::palette(Mode::Light).selection;
        let half = f64::from(MOTION_GLIDE) / 2.0;
        let mut moving = moving();
        let (from, to) = (page_row(Page::Repositories), page_row(Page::Queue));
        let mut marks = |after: f64, page: Page| filled(&moving_shell(&mut moving, after, page, None), selection);
        marks(0.0, Page::Repositories);
        assert_eq!(marks(0.0, Page::Repositories), [from]);
        assert_eq!(marks(0.0, Page::Queue), [from], "the mark left at once");
        let midway = marks(half, Page::Queue);
        assert_eq!(midway.len(), 1, "{midway:?}");
        assert!(from.top() < midway[0].top() && midway[0].top() < to.top(), "halfway: {midway:?}");
        assert_eq!(marks(half, Page::Queue), [to], "not on the page after its time");
        marks(0.1, Page::Queue);
        assert!(!moving.repaint, "a mark at rest asks for no frame");
    }

    #[test]
    fn a_new_status_fades_in_and_the_one_it_replaced_fades_out_where_it_was() {
        let quiet = theme::palette(Mode::Light).quiet;
        let half = f64::from(MOTION_TINT) / 2.0;
        let said = |text: &str| Status { text: text.to_owned(), ..Status::default() };
        let (old, new) = (said("Sorted by name."), said("Opened the folder."));
        let mut moving = moving();
        let inks = |moving: &mut Moving, after: f64, status: &Status| {
            let shapes = moving_shell(moving, after, Page::Repositories, Some(status));
            (ink(&shapes, &old.text), ink(&shapes, &new.text))
        };
        // The first message is there at once.
        assert_eq!(inks(&mut moving, 0.0, &old), (Some(quiet), None));
        assert_eq!(inks(&mut moving, 0.0, &old), (Some(quiet), None));
        // Replaced: the new words are painted in the very frame, from clear; the old ones from a kept copy.
        let (going, coming) = inks(&mut moving, 0.0, &new);
        assert_eq!(going, Some(quiet), "the old words fade out from where they were");
        assert!(coming.is_some_and(|coming| coming.a() < quiet.a()), "the new words fade in: {coming:?}");
        let (going, coming) = inks(&mut moving, half, &new);
        let (going, coming) = (going.unwrap(), coming.unwrap());
        assert!(0 < going.a() && going.a() < quiet.a(), "halfway out: {going:?}");
        assert!(0 < coming.a() && coming.a() < quiet.a(), "halfway in: {coming:?}");
        assert_eq!(inks(&mut moving, half, &new), (None, Some(quiet)), "after its time the old words are gone and the new ones whole");
        inks(&mut moving, 0.1, &new);
        assert!(!moving.repaint, "a message at rest asks for no frame");
        // With motion off a new message is whole at once and the old one gone.
        motion::set_on(&moving.ctx, false);
        assert_eq!(inks(&mut moving, 0.01, &old), (Some(quiet), None));
    }

    #[test]
    fn a_message_replaced_while_it_fades_in_fades_out_from_where_it_was_inside_its_room() {
        let quiet = theme::palette(Mode::Light).quiet;
        let said = |text: &str| Status { text: text.to_owned(), ..Status::default() };
        let first = said("Sorted by name, and a long sentence after it so that it reaches far to the right of the bar.");
        let second = said("Opened the folder.");
        let noted = Status { notes: vec![(Icon::Folder, "C:/a/long/folder/of/forks".to_owned())], ..said("Fetching.") };
        let mut moving = moving();
        let shell = |moving: &mut Moving, after: f64, status: &Status| moving_shell(moving, after, Page::Repositories, Some(status));
        shell(&mut moving, 0.0, &first);
        shell(&mut moving, 0.0, &first);
        shell(&mut moving, 0.0, &second);
        let reached = ink(&shell(&mut moving, f64::from(MOTION_TINT) / 4.0, &second), &second.text).unwrap();
        assert!(0 < reached.a() && reached.a() < quiet.a(), "{reached:?}");
        // A third message comes before the second is whole: the second fades out from where it had come to.
        let shapes = shell(&mut moving, 0.0, &noted);
        let going = ink(&shapes, &second.text).unwrap();
        assert!(going.a() <= reached.a(), "the second went back up to {going:?} from {reached:?}");
        // The copy of the long first message, replaced by one with a note, keeps out of the note's place.
        shell(&mut moving, f64::from(MOTION_TINT), &first);
        shell(&mut moving, f64::from(MOTION_TINT), &first);
        let shapes = shell(&mut moving, 0.0, &noted);
        let note = shapes
            .iter()
            .find_map(|clipped| match &clipped.shape {
                egui::Shape::Text(text) if text.galley.text().ends_with("forks") => Some(text.pos.x),
                _ => None,
            })
            .unwrap();
        let copy = shapes
            .iter()
            .find(|clipped| matches!(&clipped.shape, egui::Shape::Text(text) if text.galley.text().starts_with("Sorted by name")))
            .unwrap();
        assert!(copy.clip_rect.right() < note, "the old words lie over the note: {:?} past {note}", copy.clip_rect);
    }
}
