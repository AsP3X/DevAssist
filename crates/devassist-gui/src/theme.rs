//! The window's colours, sizes and materials, from the Quill design.

use std::time::Duration;

use devassist_core::config::Theme;
use devassist_glass::material::{self, Lookup, Material, Params};
use egui::Color32;
use serde_json::{Value, json};

/// The window's size when it opens.
pub const WINDOW: [f32; 2] = [1440.0, 900.0];
/// The smallest the window can be made.
pub const MIN_WINDOW: [f32; 2] = [960.0, 600.0];
/// The gap between the window's edge and its panes, and between panes.
pub const INSET: f32 = 12.0;
/// The sidebar's width.
pub const SIDEBAR_WIDTH: f32 = 256.0;
/// The height of the bar at the top.
pub const BAR_HEIGHT: f32 = 36.0;
/// The height of the status bar.
pub const STATUS_HEIGHT: f32 = 32.0;
/// The height of a row in the sidebar's navigation.
pub const NAV_ROW: f32 = 32.0;
/// The corner radius of small things.
pub const RADIUS_SMALL: f32 = 4.0;
/// The corner radius of a row.
pub const RADIUS_ROW: f32 = 12.0;
/// The corner radius of a panel.
pub const RADIUS_PANEL: f32 = 16.0;
/// The corner radius of a pane.
pub const RADIUS_PANE: f32 = 20.0;
/// The size of body text.
pub const TEXT: f32 = 14.0;
/// The size of small text.
pub const TEXT_SMALL: f32 = 12.0;
/// The size of a title.
pub const TEXT_TITLE: f32 = 16.0;
/// The size of an icon.
pub const ICON: f32 = 16.0;
/// How far the backdrop is blurred behind the panes.
pub const BACKDROP_BLUR: f32 = 24.0;
/// How strong the quiet text colour is in the light mode, of the full text colour.
pub const QUIET_OPACITY_LIGHT: f32 = 0.74;
/// How strong the quiet text colour is in the dark mode, of the full text colour: stronger than in the light mode,
/// so that it holds its contrast on the table's fills (the user's choice of 2026-11-25).
pub const QUIET_OPACITY_DARK: f32 = 0.89;

/// How strong the quiet 12-point text of Settings' panes is in the dark mode, of the full text colour
/// (`Palette::quiet_small`): for now the quiet strength, so nothing changes. The controller's ruling of 2026-12-02 asks
/// for the smallest lighter value that holds 6.0 with one step of margin, but no lighter value does: at the bottom of the
/// pane, where it lies over the status bar at 960 by 600 (dark, glass), the path measured 4.73 at 0.89, 5.11 at 0.95 and
/// 5.46 at 1.0 (full white). Left to a new ruling.
pub const QUIET_SMALL_OPACITY_DARK: f32 = QUIET_OPACITY_DARK;

/// How strong the quiet text colour is in `mode`, of the full text colour.
#[must_use]
pub fn quiet_opacity(mode: Mode) -> f32 {
    match mode {
        Mode::Light => QUIET_OPACITY_LIGHT,
        Mode::Dark => QUIET_OPACITY_DARK,
    }
}

/// How strong the count on the chosen segment of a segmented control is in the light mode, of the full text colour:
/// above the quiet strength, the least step of 0.01 that holds 6.0 for its 12-point ink on the chosen segment's fill
/// on every backdrop (the controller's ruling of 2026-11-27: the text is nudged, never the fill). The count on a
/// segment that is not chosen stays quiet.
pub const CHOSEN_COUNT_OPACITY_LIGHT: f32 = 0.79;

/// How strong the count on the chosen segment is in `mode`, of the full text colour: in the dark mode the quiet
/// strength, which holds there.
#[must_use]
pub fn chosen_count_opacity(mode: Mode) -> f32 {
    match mode {
        Mode::Light => CHOSEN_COUNT_OPACITY_LIGHT,
        Mode::Dark => QUIET_OPACITY_DARK,
    }
}

/// How far up from the window's bottom the veil keeps its lower strength, as a share of the height; above, it
/// rises evenly to its strength at the top.
pub const VEIL_KNEE: f32 = 0.45;
/// The width of one of the window's own caption buttons.
pub const CAPTION_BUTTON: f32 = 40.0;
/// The room kept at the left of the top bar for the traffic lights on macOS.
pub const TRAFFIC_LIGHT_SPACE: f32 = 90.0;
/// How far in from the window's edge a press resizes it, where the window draws its frame itself. Quill's value.
pub const WINDOW_EDGE: f32 = 6.0;
/// How far along an edge from a corner a press resizes the window both ways. Quill's value.
pub const WINDOW_CORNER: f32 = 16.0;
/// The room between the sidebar's sides and foot and its rows.
pub const SIDEBAR_PADDING: f32 = 8.0;
/// The room between the sidebar's top and its first row.
pub const SIDEBAR_TOP: f32 = 16.0;
/// The room inside a row before its icon or text.
pub const ROW_PADDING: f32 = 8.0;
/// The gap between an icon and its text.
pub const ICON_GAP: f32 = 8.0;
/// The gap between two rows of the sidebar.
pub const ROW_GAP: f32 = 4.0;
/// The gap before each group of the sidebar's rows.
pub const GROUP_GAP: f32 = 20.0;
/// The height of a group's label in the sidebar.
pub const LABEL_ROW: f32 = 24.0;
/// The gap between a group's label and its first row.
pub const LABEL_GAP: f32 = 8.0;
/// The side of the accent square that marks the workspace at the sidebar's top.
pub const WORKSPACE_MARK: f32 = 32.0;
/// The gap between the sidebar button and the title.
pub const BAR_GAP: f32 = 12.0;
/// The room the top row keeps for the title, from its left edge; the title is shorter, and the window's own
/// buttons start further right.
pub const TITLE_ROOM: f32 = 472.0;
/// The closest any text comes to a panel's edge: the smaller of the two side paddings the design's table rows keep
/// (12 at the left, 8 at the right).
pub const PANEL_TEXT_INSET: f32 = 8.0;
/// The room at either end of the status bar before its text.
pub const STATUS_PADDING: f32 = 16.0;

/// The height of a repository row in the table.
pub const ROW_HEIGHT: f32 = 44.0;
/// The height of the table's heading row.
pub const HEAD_HEIGHT: f32 = 40.0;
/// The height of a group's heading row in the table.
pub const GROUP_HEIGHT: f32 = 36.0;
/// The room at the left of a table row before its first column.
pub const ROW_PAD_LEFT: f32 = 12.0;
/// The room at the right of a table row after its last column.
pub const ROW_PAD_RIGHT: f32 = 8.0;
/// The gap between two columns of the table.
pub const COLUMN_GAP: f32 = 12.0;
/// The width of the column with the row's checkbox.
pub const COLUMN_CHECK: f32 = 24.0;
/// The width of the column with the repository's folder.
pub const COLUMN_FOLDER: f32 = 176.0;
/// The width of the column with the checked-out branch.
pub const COLUMN_BRANCH: f32 = 136.0;
/// The width of the column that says whether the checkout has uncommitted changes.
pub const COLUMN_CHANGES: f32 = 104.0;
/// The width of the column with the ahead and behind rule and its counts.
pub const COLUMN_PULLS: f32 = 134.0;
/// The width of the column with the origin's address.
pub const COLUMN_ORIGIN: f32 = 288.0;
/// The width of the column with the row's menu button.
pub const COLUMN_ACTION: f32 = 32.0;
/// The least width the name column keeps; it takes what the other columns leave.
pub const COLUMN_NAME_LEAST: f32 = 120.0;
/// How many points one commit takes in the ahead and behind rule.
pub const RULE_UNIT: f32 = 8.0;
/// How many commits the rule shows each way from its middle; more are drawn as this many.
pub const RULE_HALF: u32 = 10;
/// The width of the rule: its commits each way, at [`RULE_UNIT`] points each, and one more point for the middle
/// line.
pub const RULE_WIDTH: f32 = rule_width();
/// The height of the rule.
pub const RULE_HEIGHT: f32 = 16.0;
/// The height of the bar that shows the commits ahead or behind.
pub const RULE_BAR: f32 = 6.0;
/// The distance from the rule's top to its bar.
pub const RULE_BAR_TOP: f32 = 2.0;
/// The height of the rule's small tick at each commit.
pub const RULE_TICK: f32 = 4.0;
/// The height of the taller tick at every fifth commit.
pub const RULE_TICK_FIFTH: f32 = 7.0;
/// The gap between the rule and the number beside it.
pub const RULE_LABEL_GAP: f32 = 12.0;
/// How strong the rule's small ticks are, of the text colour.
pub const RULE_TICK_OPACITY: f32 = 0.28;
/// How strong the rule's taller ticks are, of the text colour.
pub const RULE_FIFTH_OPACITY: f32 = 0.5;
/// The width of the forks table's column with a fork's branches.
pub const FORK_COLUMN_BRANCHES: f32 = 80.0;
/// The width of the forks table's column with a fork's pull requests.
pub const FORK_COLUMN_PULLS: f32 = 104.0;
/// The width of the forks table's column with how far a fork is ahead: its rule, [`RULE_LABEL_GAP`] and its words.
pub const FORK_COLUMN_AHEAD: f32 = 264.0;
/// The width of the forks table's column with the date of a fork's newest commit.
pub const FORK_COLUMN_NEWEST: f32 = 112.0;
/// The width of the forks table's column with a fork's state.
pub const FORK_COLUMN_STATE: f32 = 168.0;
/// The width of the forks table's column with a row's two buttons.
pub const FORK_COLUMN_ACTIONS: f32 = 72.0;
/// A fork row's round button (open its folder, open it on GitHub), as wide as high: the drawing's `rowButton`
/// (`width: 32, height: 32`); two of them stand from the left of [`FORK_COLUMN_ACTIONS`].
pub const ROW_BUTTON: f32 = 32.0;
/// The corners of a fork row's button: round (`cornerRadius: 16`).
pub const ROW_BUTTON_RADIUS: f32 = ROW_BUTTON / 2.0;
/// The room inside a segment of a segmented control (the forks' "All" and "With changes") before its words and
/// after its count, left then right: the drawing's `segments` (`padding: [0, 12]`). It is [`ACTION_HEIGHT`] high,
/// round at its ends, and the segments stand [`CAPSULE_GAP`] apart in a capsule padded by [`CAPSULE_PAD`].
pub const SEGMENT_PAD: [f32; 2] = [12.0, 12.0];
/// The gap between a segment's words and its count (`gap: 6`).
pub const SEGMENT_COUNT_GAP: f32 = 6.0;
/// The least width the forks table's fork column keeps before columns give way; it takes what the others leave.
pub const FORK_NAME_LEAST: f32 = 160.0;
/// How many commits the forks table's ahead rule has room for, from its left edge; more are drawn broken.
pub const FORK_RULE_COMMITS: u32 = 20;
/// The fewest commits the ahead rule keeps room for when a narrow table shrinks it.
pub const FORK_RULE_LEAST: u32 = 10;
/// The least room the folder in the status bar keeps, cut from its left, before it gives way.
pub const STATUS_PATH_LEAST: f32 = 120.0;
/// The room between a view capsule's edge and the controls in it.
pub const CAPSULE_PAD: f32 = 4.0;
/// The gap between two controls in a capsule.
pub const CAPSULE_GAP: f32 = 2.0;
/// The height of an action button.
pub const ACTION_HEIGHT: f32 = 28.0;
/// The room inside an action button before its first item and after its last, left then right.
pub const ACTION_PAD: [f32; 2] = [8.0, 10.0];
/// The gap between the items of an action button, and between action buttons.
pub const ACTION_GAP: f32 = 6.0;
/// The room inside the top row's main button ("Add repository") before its icon and after its words, left then
/// right (`primary`'s `padding: [0, 16, 0, 12]`); its icon and words are [`ACTION_GAP`] apart (`gap: 6`), it is
/// [`BAR_HEIGHT`] high and round at its ends (`cornerRadius: 18`), and with its icon alone it is as wide as high.
pub const MAIN_ACTION_PAD: [f32; 2] = [12.0, 16.0];
/// The width of a search field.
pub const FIELD_WIDTH: f32 = 280.0;
/// The least width the filter field narrows to, in a window too narrow for it, the view and the selection bar
/// without its words: room for its icon and its hint.
pub const FIELD_MIN_WIDTH: f32 = 200.0;
/// The width of the line between a capsule's label and its actions (the selection's `divider()`, `width: 1`).
pub const DIVIDER_WIDTH: f32 = 1.0;
/// The height of that line (`height: 16`).
pub const DIVIDER_HEIGHT: f32 = 16.0;
/// How strong that line is, of the text colour (`fill: soft(0.16)`).
pub const DIVIDER_OPACITY: f32 = 0.16;
/// The room inside a search field before its icon.
pub const FIELD_PAD: f32 = 12.0;
/// The side of a checkbox.
pub const CHECKBOX: f32 = 16.0;
/// The gap between the fold arrow, the name and the note in a group's heading row.
pub const GROUP_ROW_GAP: f32 = 8.0;
/// The gap between the controls in the bar above the table.
pub const TOOLBAR_GAP: f32 = 8.0;
/// How strong the lines of the table are, of the text colour.
pub const LINE_OPACITY: f32 = 0.10;
/// How strong the fill of the table's heading row is, of the text colour.
pub const HEAD_FILL_OPACITY: f32 = 0.06;
/// How strong the fill of a group's heading row is, of the text colour.
pub const GROUP_FILL_OPACITY: f32 = 0.03;
/// How strong the fill under the pointer is, of the text colour.
pub const HOVER_OPACITY: f32 = 0.05;
/// How strong the outline of an unchecked checkbox is, of the text colour.
pub const CHECKBOX_STROKE_OPACITY: f32 = 0.4;
/// How strong the fill of a selected row is in the light mode, of the accent colour.
pub const SELECTED_OPACITY_LIGHT: f32 = 0.14;
/// How strong the fill of a selected row is in the dark mode, of the accent colour.
pub const SELECTED_OPACITY_DARK: f32 = 0.32;

/// The width of the lines under the table's rows and of the rule's ticks (`LINE`'s `strokeWidth: { bottom: 1 }`
/// and the ticks' `size: 1` in `v5-app.mjs`).
pub const HAIRLINE: f32 = 1.0;
/// The width of the rule's zero line, between the bars behind and ahead (the origin's `width: 1` in `v5-app.mjs`).
pub const RULE_ZERO_WIDTH: f32 = 1.0;
/// The size of a small icon: the watched eye, the sort arrow and the pull request states (`icon(…, 14)` in
/// `reposTable` and `pullCell`).
pub const ICON_SMALL: f32 = 14.0;
/// The size of the mark in a ticked checkbox (`icon("check", WHITE, 12)` in `checkbox`).
pub const CHECK_MARK: f32 = 12.0;
/// The gap between a repository's name and its eye (the `Name` row's `gap: 8` in `reposTable`).
pub const NAME_ICON_GAP: f32 = 8.0;
/// The gap between an icon and its text in a cell: the branch, the sort arrow, a failure (`gap: 6` in
/// `reposTable` and `origin`).
pub const CELL_ICON_GAP: f32 = 6.0;
/// The gap between a pull request state's icon and its number (`piece`'s `gap: 4` in `pullCell`).
pub const PULL_ICON_GAP: f32 = 4.0;
/// The gap between the parts of the pull requests cell (`gap: 8` in `pullCell`).
pub const PULL_GAP: f32 = 8.0;
/// The gap between the rule's zero line and the head's words "Behind" (ending before it) and "Ahead" (starting
/// after it): the legend's `fixed("Behind", ZERO - 8, …)` and `gap: 17` (8, the line, 8) in `reposTable`.
pub const RULE_LEGEND_GAP: f32 = 8.0;
/// The gap that breaks a bar past the rule's scale, near its outer end (the fork table's "Ahead, past the
/// scale", from 141 to 147, in `forward`).
pub const RULE_BREAK_GAP: f32 = 6.0;
/// The length of a broken bar's outer piece past the gap (the fork table's 14 in `forward`).
pub const RULE_BREAK_END: f32 = 14.0;
/// The height of a progress bar; its ends are round (`bar`'s `height: 6`, `cornerRadius: 3`).
pub const PROGRESS_HEIGHT: f32 = 6.0;
/// The least length of a progress bar's filled part (`Math.max(6, …)` in `bar`).
pub const PROGRESS_LEAST: f32 = 6.0;
/// How strong a progress bar's track is, of the text colour (`fill: soft(0.12)` in `bar`).
pub const PROGRESS_TRACK_OPACITY: f32 = 0.12;

/// The height of the badge with a count at the end of a sidebar row (`navRow`'s `Count`, `height: 20`).
pub const BADGE_HEIGHT: f32 = 20.0;
/// The room inside the badge at either side of its count (`padding: [0, 6]`).
pub const BADGE_PAD: f32 = 6.0;
/// The room between the badge and its row's right edge (`navRow`'s `padding: [0, 4, …]` with a count).
pub const BADGE_INSET: f32 = 4.0;
/// The room inside a capsule's label before its words and after them, left then right (the selection's `Count`,
/// `padding: [0, 8, 0, 10]`).
pub const LABEL_PAD: [f32; 2] = [10.0, 8.0];
/// The size of an icon in the status bar (`note`'s `icon(…, QUIET, 12)`).
pub const STATUS_ICON: f32 = 12.0;
/// The gap between a status note's icon and its words (`note`'s `gap: 6`).
pub const STATUS_ICON_GAP: f32 = 6.0;
/// The gap between the parts of the status bar (`statusBar`'s `gap: 24`).
pub const STATUS_GAP: f32 = 24.0;
/// The gap between the title of an empty or broken panel and the lines under it.
pub const STATE_GAP: f32 = 8.0;
/// The gap between the two lines the forks screen's panel says instead of its rows: the core's sentence and the
/// error's own words (the plan's own: the design draws no such panel).
pub const FORKS_EMPTY_GAP: f32 = 8.0;
/// The narrowest a screen's title in the top row is cut to (with an ellipsis, whole on hover) before the top row's
/// controls give way (the plan's own: the design's titles are short).
pub const TITLE_LEAST: f32 = 120.0;
/// How long the settings warning is the status bar's text after the window opens.
pub const NOTICE_TIME: Duration = Duration::from_secs(10);
/// How many rows Page Up and Page Down move the highlight, as in the terminal app.
pub const PAGE_ROWS: isize = 10;

/// The corner radius of a dialog's pane.
pub const DIALOG_RADIUS: f32 = 20.0;
/// The room between a dialog pane's edge and what is in it.
pub const DIALOG_PAD: f32 = 24.0;
/// The gap between the parts of a dialog: its title, its body and its buttons.
pub const DIALOG_GAP: f32 = 24.0;
/// The least room between a dialog or a menu and the window's edge.
pub const DIALOG_MARGIN: f32 = 24.0;
/// The size of a dialog's title, in the medium face.
pub const DIALOG_TITLE: f32 = 16.0;
/// The corner radius of a box inset in a dialog, such as its list of paths.
pub const INSET_RADIUS: f32 = 16.0;
/// The height of a dialog's button.
pub const BUTTON_HEIGHT: f32 = 36.0;
/// The corner radius of a dialog's button: half its height, so its ends are round.
pub const BUTTON_RADIUS: f32 = 18.0;
/// The room inside a dialog's button at either side of its words.
pub const BUTTON_PAD: f32 = 16.0;
/// The gap between two buttons of a dialog.
pub const BUTTON_GAP: f32 = 8.0;
/// The width of a menu.
pub const MENU_WIDTH: f32 = 256.0;
/// The corner radius of a menu's pane.
pub const MENU_RADIUS: f32 = 16.0;
/// The room between a menu pane's edge and its rows.
pub const MENU_PAD: f32 = 4.0;
/// The height of a menu's row.
pub const MENU_ROW: f32 = 32.0;
/// The corner radius of a menu row's fill.
pub const MENU_ROW_RADIUS: f32 = 12.0;
/// The height of the line between two parts of a menu, with the room above and below it.
pub const MENU_LINE: f32 = 9.0;
/// The gap between a menu and the button it opened from.
pub const MENU_GAP: f32 = 4.0;
/// The size of a key's name at the end of a menu row.
pub const KEY_TEXT: f32 = 12.0;
/// The room inside a menu's row before its icon and after its key, and at either side of the line between two
/// parts of a menu (`menuRow`'s and `menuLine`'s `padding: [0, 8]`).
pub const MENU_ROW_PAD: f32 = 8.0;
/// The gap between a menu row's icon, its words and its key (`menuRow`'s `gap: 8`).
pub const MENU_ROW_GAP: f32 = 8.0;
/// The width of the key's name at the end of a menu row; the name stands at its right (`fixed(key, 16, …)`).
pub const MENU_KEY_WIDTH: f32 = 16.0;
/// How strong the line between two parts of a menu is, of the text colour (`menuLine`'s `fill: soft(0.12)`).
pub const MENU_LINE_OPACITY: f32 = 0.12;
/// The width of the side menu a menu's line opens (the Migrate menu's `264`).
pub const SUBMENU_WIDTH: f32 = 264.0;
/// The gap between a menu and the side menu beside it (the Migrate menu ends at 892 + 264 = 1156, the actions menu
/// starts at 1164).
pub const SUBMENU_GAP: f32 = 8.0;
/// The size of the chevron at the end of a menu's line that opens a side menu (`menuRow`'s `more`:
/// `icon("chevron-right", QUIET)`, an icon's 16 points), drawn in the quiet colour.
pub const MENU_CHEVRON: f32 = 16.0;
/// The height of the fill behind a row's menu button, centred on the row; its ends are round (`Row actions`'s
/// `height: 32`, `cornerRadius: 16`).
pub const DOTS_HEIGHT: f32 = 32.0;
/// The corner radius of the fill behind a row's menu button.
pub const DOTS_RADIUS: f32 = 16.0;
/// The gap between a dialog's title and the quiet line under it (`dialogTitle`'s `gap: 4`).
pub const HEADER_GAP: f32 = 4.0;
/// The height of a line of a dialog's quiet line, of its size (`dialogTitle`'s `lineHeight: 1.45`).
pub const HEADER_LINE_HEIGHT: f32 = 1.45;
/// How many lines a dialog's quiet line takes at most; a longer one (a run's summary that names a hundred failed
/// repositories) ends with an ellipsis there, so the dialog's lists keep their room (the plan's own: the drawing's
/// lines take two).
pub const HEADER_LINES: usize = 3;
/// How strong a dialog's button is drawn while it cannot be pressed, of its full strength (not the design's: it
/// draws no such button; the plan's own).
pub const BUTTON_OFF_OPACITY: f32 = 0.5;
/// The width of the progress dialog (`dialog("Update", 640, …)`).
pub const PROGRESS_WIDTH: f32 = 640.0;
/// The height of a task's row in the progress dialog (`task`'s `height: 44`).
pub const TASK_HEIGHT: f32 = 44.0;
/// The room at either side of a task's row, and the gap between its parts (`task`'s `padding: [0, 12]`, `gap: 12`).
pub const TASK_PAD: f32 = 12.0;
/// The width of a task's name (`fixed(name, 120, …)`).
pub const TASK_NAME: f32 = 120.0;
/// The width of a task's bar (`bar(200, share)`).
pub const TASK_BAR: f32 = 200.0;
/// How many task rows the progress dialog shows before its list scrolls.
pub const TASK_ROWS: usize = 6;
/// The room inside the output's box at every side (`Output`'s `padding: 12`).
pub const OUTPUT_PAD: f32 = 12.0;
/// The gap between two lines of output (`Output`'s `gap: 8`).
pub const OUTPUT_GAP: f32 = 8.0;
/// The height of one line of output, in the 12-point monospaced face (the drawing's lines stand 22 points apart,
/// the gap being 8).
pub const OUTPUT_LINE: f32 = 14.0;
/// How many lines of output the progress dialog shows (the drawing's seven).
pub const OUTPUT_ROWS: usize = 7;
/// The size of the output's text (`mono`'s `fontSize: 12`).
pub const OUTPUT_TEXT: f32 = 12.0;
/// The width of the progress dialog while it counts a fetch of forks (`dialog("Fetch the forks", 640, …)`).
pub const FETCH_WIDTH: f32 = 640.0;
/// The room inside the count of a fetch of forks at every side (`Count`'s `padding: 12`).
pub const COUNT_PAD: f32 = 12.0;
/// The gap between the count's words, its bar and its pause (`Count`'s `gap: 12`).
pub const COUNT_GAP: f32 = 12.0;
/// The gap between the pause's icon and its words (`Pause`'s `gap: 8`).
pub const PAUSE_ICON_GAP: f32 = 8.0;
/// How many lines the line under a fetch's title takes at most: its folder is cut from the left before it takes more
/// (the drawing's takes two).
pub const INTO_LINES: usize = 2;
/// The width of the remove dialog (`dialog("Remove", 480, …)`), and of the group dialog, which the design does not
/// draw and which is built to the remove dialog's pattern.
pub const DIALOG_WIDTH: f32 = 480.0;
/// The room inside a dialog's list above its first row and below its last, then at either side of its rows
/// (`What goes`'s `padding: [4, 12]`).
pub const LIST_PAD: [f32; 2] = [4.0, 12.0];
/// The height of a row of a dialog's list (`Folder`'s `height: 36`).
pub const LIST_ROW: f32 = 36.0;
/// The gap between a path's icon, the path and its note in the remove dialog (`Folder`'s `gap: 8`).
pub const LIST_GAP: f32 = 8.0;
/// How many paths the remove dialog lists before its list scrolls.
pub const REMOVE_ROWS: usize = 8;
/// How many groups the group dialog lists before its list scrolls.
pub const GROUP_ROWS: usize = 6;
/// The height of a dialog's text field; its ends are round (`field`'s `height: 36`, `cornerRadius: 18`).
pub const DIALOG_FIELD_HEIGHT: f32 = 36.0;
/// The corner radius of a dialog's text field: half its height, so its ends are round (`field`'s `cornerRadius: 18`).
pub const DIALOG_FIELD_RADIUS: f32 = DIALOG_FIELD_HEIGHT / 2.0;
/// The height of a row of the folders a folder field suggests (the plan's own: the design draws no suggestions;
/// a menu's row, `MENU_ROW`).
pub const FOLDER_ROW: f32 = MENU_ROW;
/// How many suggested folders a folder field shows before its rows scroll.
pub const FOLDER_ROWS: usize = 6;
/// The gap between a folder field and the box of its suggestions (a menu's gap under its button, `MENU_GAP`).
pub const FOLDER_GAP: f32 = MENU_GAP;
/// The room inside the box of a folder field's suggestions above its first row and below its last (a menu's pad,
/// `MENU_PAD`).
pub const FOLDER_INSET_PAD: f32 = MENU_PAD;
/// The room between the box of a folder field's suggestions and a lit row's fill at either side, and that fill's
/// corner radius: a menu's row in its pane (`MENU_PAD`, `MENU_ROW_RADIUS`).
pub const FOLDER_PICK: [f32; 2] = [MENU_PAD, MENU_ROW_RADIUS];
/// How strong the outline of a dialog's text field is, of the text colour (`field`'s `stroke: soft(0.16)`).
pub const FIELD_EDGE_OPACITY: f32 = 0.16;
/// The gap between the group dialog's field, its note and its list of groups (not the design's: it draws no group
/// dialog; the plan's own, half a dialog's gap).
pub const GROUP_DIALOG_GAP: f32 = 12.0;
/// The room between the group list's box and a picked row's fill at either side, and that fill's corner radius:
/// a menu's row in its pane (`MENU_PAD`, `MENU_ROW_RADIUS`; not the design's: it draws no group dialog).
pub const GROUP_PICK: [f32; 2] = [4.0, 12.0];
/// The width of the Add dialog (`dialog("Add a repository", 600, …)`).
pub const ADD_WIDTH: f32 = 600.0;
/// The height of a row of the Add dialog's found repositories (`Found / …`'s `height: 52`).
pub const ADD_ROW: f32 = 52.0;
/// The room at either side of a found repository's row, and the gap between its checkbox, its words and its note
/// at the right (`Found / …`'s `padding: [0, 12]`, `gap: 12`).
pub const ADD_ROW_PAD: f32 = 12.0;
/// The gap between a found repository's name and its description (`Text`'s `gap: 2`).
pub const ADD_TEXT_GAP: f32 = 2.0;
/// How strong the checkbox of an installed row of the found repositories is drawn, which takes no click
/// (`opacity: 0.5`).
pub const ADD_INSTALLED_BOX_OPACITY: f32 = 0.5;
/// How strong the name and the "Installed" of an installed row are, of the text colour, in the light mode. The
/// design's `opacity: 0.5`, raised to the least that holds 4.5 everywhere (the controller's ruling of 2026-11-26).
pub const ADD_INSTALLED_INK_LIGHT: f32 = 0.57;
/// How strong the description of an installed row is, of the quiet colour, in the light mode.
pub const ADD_INSTALLED_QUIET_LIGHT: f32 = 0.77;
/// How strong the name and the "Installed" of an installed row are, of the text colour, in the dark mode.
pub const ADD_INSTALLED_INK_DARK: f32 = 0.86;
/// How strong the description of an installed row is, of the quiet colour, in the dark mode.
pub const ADD_INSTALLED_QUIET_DARK: f32 = 0.86;
/// The fewest rows of the found repositories the Add dialog keeps in view while its folder field shows no rows (the
/// plan's own: the design draws five).
pub const ADD_LEAST_ROWS: usize = 3;
/// The height of the line under the Add dialog's search field that says what the core is doing (the plan's own:
/// the design draws none; room for its Retry button).
pub const ADD_STATUS_ROW: f32 = 28.0;
/// The gap above and below that line (the plan's own, a sixth of a dialog's gap: with the line that names the
/// hidden ticks, three rows still fit the smallest window).
pub const ADD_STATUS_GAP: f32 = 4.0;
/// The gap between "Clone into", the folder field and the note under it (`Folder`'s `gap: 8`); also the gap
/// between the line that names the ticked repositories the search hides and the buttons.
pub const ADD_FOLDER_GAP: f32 = 8.0;
/// The room between the found repositories' box and the highlighted row's fill at either side, and that fill's
/// corner radius (the group dialog's, `GROUP_PICK`: the design draws no highlight).
pub const ADD_PICK: [f32; 2] = GROUP_PICK;
/// The width of the folder dialog (Import and Move): the Add dialog's, whose parts it is built from, and the design's
/// Move dialog's (`dialog("Move", 600, …)`; the design draws no Import dialog).
pub const FOLDER_DIALOG_WIDTH: f32 = ADD_WIDTH;
/// The most lines the folder dialog's line under its field wraps to (the core's reason, a move's hint): a long path in
/// a reason keeps its end.
pub const UNDER_LINES: usize = 3;
/// The most rows the Move dialog's "What moves" shows before it scrolls.
pub const MOVE_ROWS: usize = 6;
/// The fewest rows the Move dialog's "What moves" keeps (all, when fewer) while the window is short: the folder
/// field's rows give up their room first.
pub const MOVE_LEAST_ROWS: usize = 3;
/// How many of the forks folders that stay the Move dialog's note names one a line, each with its own reason, before it
/// counts the rest ("And 2 more."). A short window takes fewer, down to one, before the rows drop under
/// [`MOVE_LEAST_ROWS`].
pub const FORKS_NOTE_LINES: usize = 3;
/// The width the Move dialog's note on another drive wraps at (the design's `fixed(…, 420, …)`).
pub const MOVE_NOTE_WIDTH: f32 = 420.0;
/// The line height of the Move dialog's note on another drive, as a share of its size (the design's
/// `lineHeight: 1.4`).
pub const MOVE_NOTE_LINE_HEIGHT: f32 = 1.4;
/// The width of the Push dialog (`dialog("Push", 600, …)`).
pub const PUSH_DIALOG_WIDTH: f32 = 600.0;
/// The gap between "Address of the new repository", the address field and the line under it (`Address`'s `gap: 8`).
pub const PUSH_ADDRESS_GAP: f32 = 8.0;
/// The room above and below a fact's words in the Push dialog's "What happens": a fact of one line is a list row
/// tall (`Fact`'s `height: 36`), one that wraps grows by its lines.
pub const PUSH_FACT_PAD: f32 = 8.0;
/// The width of the cue in the Push dialog's facts while some of them are out of view: a bar in the box's right
/// room, in the quiet colour, as long as the share of the facts in view and placed as far down as the box is
/// scrolled. Not the design's: its window always showed every fact.
pub const PUSH_SCROLL_CUE: f32 = 4.0;
/// The least length of that cue, so it stays a bar however many facts there are.
pub const PUSH_SCROLL_CUE_LEAST: f32 = 24.0;
/// The size of the spinner on the Add dialog's status line while the core looks something up (the plan's own: a
/// small icon's, `ICON_SMALL`'s width less the arc's stroke).
pub const SPINNER: f32 = 12.0;
/// The width of the spinner's arc.
pub const SPINNER_STROKE: f32 = 1.5;
/// How much of a full turn the spinner's arc covers.
pub const SPINNER_SWEEP: f32 = 0.75;
/// How many straight pieces the spinner's arc is drawn with.
pub const SPINNER_STEPS: u16 = 24;
/// How long the spinner takes for one turn, in seconds.
pub const SPINNER_TURN: f64 = 1.0;
/// How often the spinner is drawn again while it turns.
pub const SPINNER_FRAME: Duration = Duration::from_millis(33);
/// The gap between the spinner and the status line's words.
pub const SPINNER_GAP: f32 = 8.0;
/// The width of the ring around the control of an overlay that Enter and Space act on (not the design's: it has
/// no keyboard; the accent, as egui marks its focus).
pub const FOCUS_RING: f32 = 2.0;
/// The gap between that ring and its control, so the ring shows on an accent fill too.
pub const FOCUS_GAP: f32 = 2.0;

// Home (`v5-app.mjs` 252-279).
/// The room around Home's welcome, its headline and the line under it, from the top, right, bottom and left
/// (`Welcome`'s `padding: [24, 12, 12, 12]`).
pub const HOME_WELCOME_PAD: [f32; 4] = [24.0, 12.0, 12.0, 12.0];
/// The gap between the headline and the line under it (`Welcome`'s `gap: 8`).
pub const HOME_WELCOME_GAP: f32 = 8.0;
/// The size of Home's headline (`fontSize: 24`, medium).
pub const HOME_HEADLINE: f32 = 24.0;
/// The height of the headline's line: its size and a third (the design sets no line height; the plan's own).
pub const HOME_HEADLINE_ROW: f32 = 32.0;
/// The height of the line under the headline, a [`TEXT`] line of [`HOME_LINE_HEIGHT`] (the plan's own).
pub const HOME_LINE_ROW: f32 = 20.0;
/// The height of the tool card (`Tools`' `height: 216`).
pub const HOME_CARD_HEIGHT: f32 = 216.0;
/// The gap between the tool card and "Running now" (`Main`'s `gap: 12`).
pub const HOME_GAP: f32 = 12.0;
/// The gap of the main column between the welcome (after its bottom padding) and the card (`Main`'s `gap: 12`).
pub const HOME_COLUMN_GAP: f32 = 12.0;
/// The least room between a card's about text and its foot: the card's gap on either side of the room that grows
/// between them (`gap: 16` around `growDown`).
pub const HOME_CARD_FOOT_GAP: f32 = 32.0;
/// The room inside a card (`padding: 24`).
pub const HOME_CARD_PAD: f32 = 24.0;
/// The gap between a card's head, its words and its foot (`gap: 16`).
pub const HOME_CARD_GAP: f32 = 16.0;
/// The size of a card's icon (`icon(…, 24)`).
pub const HOME_CARD_ICON: f32 = 24.0;
/// The gap between a card's icon and its name, and between its state and its button (`gap: 12`).
pub const HOME_CARD_ICON_GAP: f32 = 12.0;
/// The size of a card's name (`fontSize: 16`, medium).
pub const HOME_CARD_NAME: f32 = 16.0;
/// The line height of a card's words, as a share of their size (`lineHeight: 1.45`).
pub const HOME_LINE_HEIGHT: f32 = 1.45;
/// The height of a card's plain button (`onPane`'s `height: 36`); its ends are round (`cornerRadius: 18`).
pub const HOME_BUTTON_HEIGHT: f32 = 36.0;
/// The room at either side of a plain button's words (`padding: [0, 16]`).
pub const HOME_BUTTON_PAD: f32 = 16.0;
/// The height of the head of "Running now" (`Head`'s `height: 44`).
pub const HOME_RUNNING_HEAD: f32 = 44.0;
/// The room before "Running now" and after "Cancel all" in the head (`padding: [0, 12, 0, 16]`).
pub const HOME_RUNNING_HEAD_PAD: [f32; 2] = [16.0, 12.0];
/// The height of "Cancel all" (`height: 28`); its ends are round (`cornerRadius: 14`).
pub const HOME_CANCEL_HEIGHT: f32 = 28.0;
/// The room at either side of the words of "Cancel all" (`padding: [0, 12]`).
pub const HOME_CANCEL_PAD: f32 = 12.0;
/// The height of a row of "Running now" (`height: 48`).
pub const HOME_RUN_ROW: f32 = 48.0;
/// The room at either end of a row of "Running now" (`padding: [0, 16]`).
pub const HOME_RUN_PAD: f32 = 16.0;
/// The gap between the parts of a row of "Running now" (`gap: 12`).
pub const HOME_RUN_GAP: f32 = 12.0;
/// The width of a row's title (`fixed(…, 320)`); a longer title is cut with an ellipsis.
pub const HOME_RUN_TITLE: f32 = 320.0;
/// The width of a running row's bar (`bar(240, …)`), [`PROGRESS_HEIGHT`] high.
pub const HOME_RUN_BAR: f32 = 240.0;
/// The least width a running row's bar keeps while it gives way to the words: narrower, it is not drawn (the plan's
/// own).
pub const HOME_RUN_BAR_LEAST: f32 = 48.0;
/// The least room a running row keeps for its words before its title gives way (the plan's own).
pub const HOME_RUN_WORDS_LEAST: f32 = 120.0;
/// The most rows of what runs and waits "Running now" shows on Home; what is more is said in one line under them,
/// "and N more".
pub const HOME_RUNNING_ROWS: usize = 6;

/// How far the name of an item of the run on the Queue page stands in from the run's title above it: the icon's width
/// (the plan's own: "inset by the icon's width"; the Queue page has no drawing). Its bar and its state stand under the
/// run's bar and words.
pub const QUEUE_ITEM_INSET: f32 = ICON;
/// How far Up and Down move the Queue page's list: one row of what runs and waits (the plan's own).
pub const QUEUE_KEY_STEP: f32 = HOME_RUN_ROW;

/// The Last update page's room inside its panel, all round. The page has no drawing: it is built to the progress
/// dialog's pattern (`v5-app.mjs` 431-441), with the dialog's padding.
pub const LAST_PAD: f32 = DIALOG_PAD;
/// The gap between the Last update page's header, its tasks and its output: the dialog's.
pub const LAST_GAP: f32 = DIALOG_GAP;
/// The gap between the run's time and "Show progress" in the Last update page's header: a row's gap on Home.
pub const LAST_CLOCK_GAP: f32 = HOME_RUN_GAP;
/// The step the Last update page's run time is said in: the core's `clock` says whole seconds, so while the run goes on
/// the page asks for a frame once a second. Kept here with every other duration.
pub const LAST_CLOCK_STEP: Duration = Duration::from_secs(1);
/// How high the Last update page's "Show progress" is: as Home's "Cancel all", a plain button in a header.
pub const LAST_BUTTON_HEIGHT: f32 = HOME_CANCEL_HEIGHT;
/// How far its words stand in from its ends: as "Cancel all"'s.
pub const LAST_BUTTON_PAD: f32 = HOME_CANCEL_PAD;

/// The value of [`RULE_WIDTH`].
#[expect(clippy::cast_precision_loss, reason = "RULE_HALF is a few commits, far below what an f32 holds exactly")]
const fn rule_width() -> f32 {
    (2 * RULE_HALF) as f32 * RULE_UNIT + RULE_ZERO_WIDTH
}

// Tuning, not design: how fine, how long and when the window makes and keeps its pictures. These set the work
// and memory the glass takes, not the design's look.

/// How many pixels of a blurred picture one standard deviation of its blur spans: a blurred picture holds no
/// detail finer than its blur, so it is made only this fine.
pub const COARSE_SIGMA_PX: f32 = 4.0;
/// The fewest pixels a coarse picture has along the window's shorter side.
pub const COARSE_LEAST_PIXELS: f32 = 8.0;
/// How many straight pieces a quarter of the panel's round corner is cut into where a row's fill or line is cut
/// to the panel's outline: their corners lie on the round, so the fill stays inside it.
pub const CORNER_STEPS: u16 = 8;
/// How much wider than the panel's own the round is that a row's fill or line is cut to at the panel's corners, in
/// points: egui paints the panel's round as straight pieces too and softens its edge, and the fill must not reach
/// past what it paints.
pub const CORNER_SLACK: f32 = 0.5;
/// A pane's picture that no frame has wanted for this many frames is dropped.
pub const PICTURE_KEEP_FRAMES: u64 = 120;
/// How many frames a `--screenshot` run draws before it takes the picture (fonts, layout and the glass have
/// settled by then).
pub const FRAMES_BEFORE_SHOT: u64 = 120;
/// How long the window must be left alone after a resize before its glass is redrawn at the new size.
pub const RESIZE_SETTLE: Duration = Duration::from_millis(150);
/// How long the window may sleep between two looks at the core's workers while the core is busy.
pub const TICK_BUSY: Duration = Duration::from_millis(50);
/// How long the window may sleep between two looks at the core while it is idle (the core's own timers, such as
/// the automatic pull of watched repositories, still run on these looks).
pub const TICK_IDLE: Duration = Duration::from_secs(1);
/// How long a closing window waits at most for an update that is moving files into place (the controller's ruling S3
/// of the Task 6 review: about five seconds).
pub const SWAP_WAIT_MOST: Duration = Duration::from_secs(5);
/// How often a closing window looks again whether that move is done.
pub const SWAP_WAIT_STEP: Duration = Duration::from_millis(20);
/// How long the window keeps the computer's time zone before it reads it again, while the backdrop follows the time
/// (the controller's ruling N6 of the whole-branch review: once a minute is enough). It is read again sooner when the
/// hour changes, since summer time starts and ends on the hour.
pub const TIME_ZONE_KEPT: Duration = Duration::from_secs(60);
/// How long after a live start the window clears away what an update left once more: the old program may still have
/// held its file at the start (the controller's ruling N2 of the Task 6 review: about five seconds).
pub const CLEAN_UP_AGAIN: Duration = Duration::from_secs(5);
/// How long apart the steps of a run the demo plays are (`demo_play`): a repository's fetch, each of its branches
/// and its end, so one repository takes about two seconds.
pub const PLAY_STEP: Duration = Duration::from_millis(450);
/// How long apart the bursts of a fetch of forks the demo plays are: [`PLAY_BURST_FORKS`] counted at a time, about
/// eight a second.
pub const PLAY_BURST: Duration = Duration::from_millis(500);
/// How many forks a burst of a played fetch counts.
pub const PLAY_BURST_FORKS: usize = 4;
/// A second of a played fetch's pause, counted down once a second as the core's fetch does.
pub const PLAY_SECOND: Duration = Duration::from_secs(1);

/// How long a control's tint takes to follow the pointer onto it or off it, in seconds (hover; linear).
pub const MOTION_TINT: f32 = 0.12;
/// How long a control takes to sink as it is pressed, and to come back as it is let go, in seconds.
pub const MOTION_PRESS: f32 = 0.08;
/// How long a menu or dialog takes to open, in seconds: it grows from its opening scale ([`MENU_OPEN_SCALE`],
/// [`DIALOG_OPEN_SCALE`]) past its size and springs back to it ([`OPEN_OVERSHOOT`], [`DIALOG_OVERSHOOT`]), and is
/// solid after the first [`OPEN_FADE_SHARE`] of this time.
pub const MOTION_OPEN: f32 = 0.26;
/// How long a menu or dialog takes to close, in seconds: its last picture shrinks from the scale it had towards its
/// closing scale ([`MENU_CLOSE_SCALE`], [`DIALOG_CLOSE_SCALE`]) while it fades out.
pub const MOTION_CLOSE: f32 = 0.16;
/// How long a mark that moves from one place to another (the chosen page's tint, a selection) takes to glide
/// there, in seconds.
pub const MOTION_GLIDE: f32 = 0.22;
/// How long a thing that comes into a list or a screen takes to fade in and slide [`ARRIVE_SLIDE`] into its
/// place, in seconds.
pub const MOTION_ARRIVE: f32 = 0.20;
/// How long a page takes to swap with another in its place, in seconds: the old one slides [`PAGE_SLIDE`] away over
/// the whole time (eased out) and fades out linearly over its first [`PAGE_OUT_SHARE`], as the next slides in by as
/// much from the other side over the whole time (eased out) and fades in linearly from [`PAGE_IN_FROM`] to
/// [`PAGE_IN_UNTIL`] of it.
pub const MOTION_PAGE: f32 = 0.28;
/// The share of [`MOTION_PAGE`] over which the page that goes fades out: gone before the page that comes is half
/// there, so the two never blur into one.
pub const PAGE_OUT_SHARE: f32 = 0.45;
/// The share of [`MOTION_PAGE`] at which the page that comes starts to fade in, once the page that goes is mostly
/// gone, with most of its slide still to come.
pub const PAGE_IN_FROM: f32 = 0.15;
/// The share of [`MOTION_PAGE`] by which the page that comes has faded in whole, while it still slides.
pub const PAGE_IN_UNTIL: f32 = 0.70;
/// The size, as a share of its own, a menu or a side menu opens from.
pub const MENU_OPEN_SCALE: f32 = 0.5;
/// The size, as a share of its own, a dialog opens from.
pub const DIALOG_OPEN_SCALE: f32 = 0.86;
/// The size, as a share of its own, a menu or a side menu shrinks towards as it closes.
pub const MENU_CLOSE_SCALE: f32 = 0.8;
/// The size, as a share of its own, a dialog shrinks towards as it closes.
pub const DIALOG_CLOSE_SCALE: f32 = 0.94;
/// The tension of the spring a menu or a side menu opens with (`motion::spring`, a back-out curve): its way runs
/// past its end by `4c³ / (27 (c + 1)²)` of the way, about 4% at 1.04, and settles exactly on it. A menu, which grows
/// half its size, so peaks at a scale of about 1.02.
pub const OPEN_OVERSHOOT: f32 = 1.04;
/// The tension of the spring a dialog opens with (`motion::spring`): its way runs past its end by about 14% at 2.1,
/// so a dialog, which grows only from [`DIALOG_OPEN_SCALE`], peaks at a scale of about 1.02, as a menu does.
pub const DIALOG_OVERSHOOT: f32 = 2.1;
/// The share of [`MOTION_OPEN`] over which a menu or dialog fades in (eased out): it is solid while it still grows.
pub const OPEN_FADE_SHARE: f32 = 0.5;
/// How far a thing that arrives slides into its place, in points.
pub const ARRIVE_SLIDE: f32 = 8.0;
/// How far a page slides as it leaves, and as the next comes in its place, in points ([`MOTION_PAGE`]).
pub const PAGE_SLIDE: f32 = 32.0;
/// How far from its new place a row that glides after a fold starts, at most, in points, however far it really
/// moved: a fold of many rows glides the rows below it this far, not across the table.
pub const GLIDE_REACH: f32 = 64.0;
/// How much stronger a pressed control's tint is than its hovered one: the hover tint's opacity times this.
/// 1.2, the least the plan allows: at 1.6 the quiet keys of a pressed menu line (dusk, dark) and a pressed segment's
/// quiet count (forest, light, 960 wide) fell under their bar of 6.0; at 1.2 the menu line holds it, the segment still
/// misses by a hair, so a pressed segment has no contrast shot.
pub const PRESSED_STRENGTH: f32 = 1.2;
/// How far a pressed control's content (its label and icon, not its fill) sinks while it is held, in points.
pub const PRESS_SINK: f32 = 1.0;
/// How long the pointer must rest on a menu line before its submenu opens, in seconds.
pub const SUBMENU_INTENT: f32 = 0.15;
/// How long an open submenu stays open while the pointer is on its way to it across other lines, in seconds.
pub const SUBMENU_GRACE: f32 = 0.30;
/// Two places of a movement closer than this are the same place: a target that moves by less changes nothing
/// (so a target that wobbles in its last bits asks for no frames). A ten-thousandth of a point, or of a flag's way.
pub const MOTION_SAME: f32 = 1e-4;
/// For large values, two places of a movement are also the same when closer than this share of the larger.
pub const MOTION_SAME_SHARE: f32 = 1e-6;

/// The Settings dialog's size, as the drawing has it (`settingsDialog`): smaller in a smaller window.
pub const SETTINGS_SIZE: [f32; 2] = [960.0, 576.0];
/// The height of the Settings dialog's header row.
pub const SETTINGS_HEADER: f32 = 56.0;
/// The room at the left and the right of the Settings dialog's header row, inside it.
pub const SETTINGS_HEADER_PAD: [f32; 2] = [20.0, 12.0];
/// The gap between the parts of the Settings dialog's header row (the note and the close button).
pub const SETTINGS_HEADER_GAP: f32 = 12.0;
/// The round close button of the Settings dialog, across.
pub const SETTINGS_CLOSE: f32 = 32.0;
/// The width of the Settings dialog's column of categories.
pub const SETTINGS_CATEGORIES: f32 = 200.0;
/// The room around the rows of the Settings dialog's column of categories, inside it.
pub const SETTINGS_CATEGORY_PAD: f32 = 8.0;
/// The height of a row of the Settings dialog's column of categories.
pub const SETTINGS_CATEGORY_ROW: f32 = 36.0;
/// The gap between two rows of the Settings dialog's column of categories.
pub const SETTINGS_CATEGORY_GAP: f32 = 4.0;
/// The room at either end of a row of the Settings dialog's column of categories, inside it.
pub const SETTINGS_CATEGORY_ROW_PAD: f32 = 12.0;
/// The room around the Settings dialog's detail, inside it: top, right, bottom, left.
pub const SETTINGS_DETAIL_PAD: [f32; 4] = [20.0, 24.0, 24.0, 24.0];
/// The gap between the parts of the Settings dialog's detail.
pub const SETTINGS_DETAIL_GAP: f32 = 24.0;
/// A switch (the drawing's `toggle`): its width and height.
pub const SWITCH: [f32; 2] = [32.0, 18.0];
/// The room between a switch's edge and its knob.
pub const SWITCH_PAD: f32 = 2.0;
/// The knob of a switch, across.
pub const SWITCH_KNOB: f32 = 14.0;
/// The strength of the text colour a switch that is off is filled with, in the light mode. The drawing has 0.28
/// (`toggle`); raised to the least that holds 3.0 against the dialog's glass on every backdrop (the user's decision of
/// 2026-12-02, "strengthen them"; at 0.28 it held 1.91).
pub const SWITCH_OFF_OPACITY_LIGHT: f32 = 0.45;
/// The same in the dark mode: the drawing's 0.28 held 2.34; 0.37 held 3.00 at its lowest (glass, midday), exactly
/// on the bar, so it takes the next step: 0.38 (3.10; the controller's ruling on a margin, 2026-12-02).
pub const SWITCH_OFF_OPACITY_DARK: f32 = 0.38;
/// The track of a switch that is on, in the dark mode: the accent (#2a66d6, HSL about 219 degrees, 68 percent, 50
/// percent; the drawing's `$accent`) with its lightness raised to 59 percent, hue and saturation kept. The accent held
/// 2.19 against the dialog's glass; the white knob on the lighter track still holds 3.0. The light mode keeps the accent.
pub const SWITCH_ON_DARK: Color32 = Color32::from_rgb(0x50, 0x81, 0xdd);
/// The line between the chosen tile's ring (and the theme's tick) and the picture under it: this wide, in white
/// (`on_dark_glass`), which holds 3.0 against the accent in both modes. Not in the drawing: added so the marks hold 3.0
/// on any photograph (the user's decision of 2026-12-02; the ring alone held 1.00).
pub const APPEARANCE_MARK_LINE: f32 = 1.0;
/// The 12-point danger text on a dialog's glass in the dark mode (the core's sentence under a field, or under Settings'
/// detail): the danger colour [`Palette::danger`] (#ffc8c1, HSL about 7 degrees, 100 percent, 88 percent) with its
/// lightness raised to about 95 percent, hue and saturation kept. It held 4.85 over the night; #ffe6e3 (94.5 percent)
/// held 6.0 exactly on the bar, so it takes the next step: #ffe8e5 (6.09; the controller's ruling on a margin,
/// 2026-12-02). The user's rule: a miss is settled by nudging the text colour, never a fill.
pub const DANGER_SMALL_DARK: Color32 = Color32::from_rgb(0xff, 0xe8, 0xe5);

/// The width of Go to a tool's pane (the plan's 560: the design does not draw the palette).
pub const PALETTE_WIDTH: f32 = 560.0;
/// The room inside Go to a tool's pane around its field and its rows (the plan's own, a Settings column's padding).
pub const PALETTE_PAD: f32 = 8.0;
/// The gap between Go to a tool's field and its first row (the plan's own).
pub const PALETTE_GAP: f32 = 8.0;
/// The height of a row of Go to a tool (a row of Settings' categories: 36).
pub const PALETTE_ROW: f32 = 36.0;
/// The room inside a row of Go to a tool before its icon (a row of Settings' categories: 12).
pub const PALETTE_ROW_PAD: f32 = 12.0;
/// The width of a row's name in Go to a tool: the descriptions start in one column after it (the plan's own).
pub const PALETTE_NAME: f32 = 120.0;
/// The room inside Home's "Go to a tool" field, left then right (`padding: [0, 8, 0, 12]` in `v5-app.mjs` line 263).
pub const GO_FIELD_PAD: [f32; 2] = [12.0, 8.0];
/// The gap between the parts of Home's "Go to a tool" field: the icon, the words and each key cap (`gap: 8`).
pub const GO_FIELD_GAP: f32 = 8.0;
/// A key cap's height (`kbd`'s `height: 20`).
pub const KEY_CAP_HEIGHT: f32 = 20.0;
/// The room inside a key cap at either side of its name (`kbd`'s `padding: [0, 5]`).
pub const KEY_CAP_PAD: f32 = 5.0;
/// A key cap's corner radius (`kbd`'s `cornerRadius: 10`).
pub const KEY_CAP_RADIUS: f32 = 10.0;

/// The width of Help's pane (the plan's 640: the design does not draw Help).
pub const HELP_WIDTH: f32 = 640.0;
/// The height of Help's title row ("Keys", in a dialog title's face).
pub const HELP_TITLE_ROW: f32 = 24.0;
/// The width of Help's column of keys: room for the widest key, four caps (Ctrl, Alt, Shift and an F-key).
pub const HELP_KEYS: f32 = 176.0;
/// The gap between Help's column of keys and the words.
pub const HELP_GAP: f32 = 16.0;
/// The height of a section's title row in Help.
pub const HELP_HEADING: f32 = 32.0;
/// The room between the last row of a section of Help and the next section's title.
pub const HELP_SECTION_GAP: f32 = 12.0;
/// The least height of a row of Help: a key cap (20) and 4 above and below it; Up and Down scroll the list by it.
pub const HELP_ROW: f32 = 28.0;
/// The room above and below a row's words in Help, when they take more than one line.
pub const HELP_ROW_PAD: f32 = 4.0;
/// The gap between the caps of one key in Help ("Ctrl" and "A").
pub const HELP_CAP_GAP: f32 = 4.0;
/// The gap between two keys of one row in Help ("Up" and "Down": Home's field's gap between its caps, 8).
pub const HELP_KEY_GAP: f32 = 8.0;

/// A setting's row in Settings' detail (the drawing's `line`): the room above and below its words and its control.
pub const SETTING_ROW_PAD: f32 = 12.0;
/// The gap between a setting's words and its control.
pub const SETTING_ROW_GAP: f32 = 24.0;
/// The gap between a setting's title and the quiet line under it.
pub const SETTING_TEXT_GAP: f32 = 2.0;
/// The quiet line's height, as a share of its 12 points (the drawing's `lineHeight: 1.4`).
pub const SETTING_ABOUT_LINE_HEIGHT: f32 = 1.4;
/// The share of a row's width its control may take at most: chips wrap within it. Tuning, not design.
pub const SETTING_CONTROL_SHARE: f32 = 0.5;
/// The gap between a control and the sentence under it (a mistake, how many repositories are watched).
pub const SETTING_UNDER_GAP: f32 = 4.0;
/// A text field of a setting (built to the drawing's `pick`): its width and height.
pub const SETTING_FIELD: [f32; 2] = [160.0, 32.0];
/// The sign-in panel at the top of GitHub (the drawing's "Signed in"): its round.
pub const SIGNED_IN_RADIUS: f32 = 16.0;
/// The room inside the sign-in panel, around its parts.
pub const SIGNED_IN_PAD: f32 = 16.0;
/// The gap between the sign-in panel's parts (the avatar, the words, the state).
pub const SIGNED_IN_GAP: f32 = 12.0;
/// The sign-in panel's round avatar, across.
pub const AVATAR: f32 = 40.0;
/// The gap between the sign-in panel's state icon and its word ("Working").
pub const SIGNED_IN_STATE_GAP: f32 = 6.0;
/// A chip (an account or a pinned repository, the drawing's "Chip"): its height, its ends round.
pub const CHIP_HEIGHT: f32 = 28.0;
/// The room at a chip's left (before its words) and right (after its "x").
pub const CHIP_PAD: [f32; 2] = [12.0, 6.0];
/// The gap between a chip's words and its "x", and between two chips.
pub const CHIP_GAP: f32 = 6.0;
/// The size of a chip's "x".
pub const CHIP_ICON: f32 = 14.0;
/// The field a chip row's "+" turns into: its width (not drawn; built to the chip's height). Tuning, not design.
pub const CHIP_FIELD_WIDTH: f32 = 200.0;
/// The version card at the top of `DevAssist` (not drawn; built to the sign-in panel's pattern, whose round, room and
/// gaps it takes): the most height its release notes take before they scroll inside the card. Tuning, not design.
pub const VERSION_NOTES_MOST: f32 = 120.0;
/// A choice of a few options (the drawing's `choice`): its height, its ends round.
pub const CHOICE_HEIGHT: f32 = 32.0;
/// The room around a choice's options, inside it.
pub const CHOICE_PAD: f32 = 4.0;
/// The gap between a choice's options.
pub const CHOICE_GAP: f32 = 2.0;
/// A choice's option: its height, its ends round.
pub const CHOICE_OPTION: f32 = 24.0;
/// The room at either end of a choice's option, around its words.
pub const CHOICE_OPTION_PAD: f32 = 12.0;
/// The strength of the text colour a choice is filled with (the drawing's `soft(0.08)`).
pub const CHOICE_FILL_OPACITY: f32 = 0.08;

/// The height of a heading row of Settings' detail (the drawing's `heading`: "Theme", "Backdrop").
pub const APPEARANCE_HEADING: f32 = 24.0;
/// The gap under a heading, before its tiles, and between two tiles of a row (the drawing's `gap: 12`).
pub const APPEARANCE_GAP: f32 = 12.0;
/// The height of a theme tile's picture (the drawing's `TILE_H`).
pub const APPEARANCE_THEME_HEIGHT: f32 = 136.0;
/// The height of a backdrop tile's picture (the drawing's `thumb`).
pub const APPEARANCE_BACKDROP_HEIGHT: f32 = 68.0;
/// The round of a tile's picture.
pub const APPEARANCE_TILE_RADIUS: f32 = 12.0;
/// The gap between a tile's picture and its words.
pub const APPEARANCE_TEXT_GAP: f32 = 8.0;
/// The height of a tile's first line (its name, 14 point), as the drawing lays it out (`09-settings.png`).
pub const APPEARANCE_LABEL_LINE: f32 = 17.0;
/// The gap between a tile's two lines.
pub const APPEARANCE_LINE_GAP: f32 = 2.0;
/// The height of a tile's second line (12 point, quiet), as the drawing lays it out.
pub const APPEARANCE_ABOUT_LINE: f32 = 14.0;
/// The width of the accent's ring around the chosen tile, inside its edge.
pub const APPEARANCE_RING: f32 = 2.0;
/// The chosen theme's tick: a round of the accent this wide, in its picture's top right corner.
pub const APPEARANCE_TICK: f32 = 20.0;
/// How far the tick stands in from its picture's top and right edge.
pub const APPEARANCE_TICK_INSET: f32 = 8.0;
/// The size of the check in the tick.
pub const APPEARANCE_TICK_ICON: f32 = 12.0;
/// The height of the foot row ("Blur the backdrop" and its switch).
pub const APPEARANCE_FOOT: f32 = 32.0;
/// The room beside a switch (its hit area is the switch with this much more at each side).
pub const APPEARANCE_SWITCH_ROOM: f32 = 4.0;
/// The mock window in a theme tile: how far its parts stand in from the picture's edge.
pub const MOCK_INSET: f32 = 8.0;
/// The mock window's sidebar: its width.
pub const MOCK_SIDEBAR: f32 = 48.0;
/// Where the mock window's bar and panel start, from the picture's left edge.
pub const MOCK_CONTENT_LEFT: f32 = 64.0;
/// The mock window's bar: its width and height.
pub const MOCK_BAR: [f32; 2] = [72.0, 12.0];
/// Where the mock window's panel starts, from the picture's top.
pub const MOCK_PANEL_TOP: f32 = 28.0;
/// The round of the mock window's parts.
pub const MOCK_RADIUS: f32 = 4.0;
/// The mock window's fills in the light theme (`$mock-light`, #ffffffd9).
pub const MOCK_LIGHT: Color32 = Color32::from_rgba_unmultiplied_const(0xff, 0xff, 0xff, 0xd9);
/// The mock window's fills in the dark theme (`$mock-dark`, #111a2bd9).
pub const MOCK_DARK: Color32 = Color32::from_rgba_unmultiplied_const(0x11, 0x1a, 0x2b, 0xd9);
/// What dims the picture of the dark theme (`$mock-night`, #060d1899).
pub const MOCK_NIGHT: Color32 = Color32::from_rgba_unmultiplied_const(0x06, 0x0d, 0x18, 0x99);
/// The size, in pixels, of the small picture of each backdrop the tiles show (a third of the photo's 1440 by 900):
/// sharp enough for a theme tile at twice the points. Tuning, not design.
pub const TILE_PICTURE: [u32; 2] = [480, 300];
/// How long a frame of Appearance waits before it looks again whether the tiles' pictures are made (only while the
/// thread that makes them, once, is at work). Tuning, not design.
pub const TILE_PICTURE_POLL: Duration = Duration::from_millis(100);

/// The words that report a failure on a selected task's row (the progress dialog's and the Last update page's) in the
/// dark mode: the danger colour [`Palette::danger`] (#ffc8c1, HSL about 7 degrees, 100 percent, 88 percent) with its
/// lightness raised to about 99 percent, hue and saturation kept: the least step that holds 4.5 on the selection's
/// fill on every backdrop (lowest 4.54, the cancelled run's dialog over dusk; it was 3.19, and 3.81 on the Last update
/// page). The user's rule: a miss is settled by nudging the text colour, never a fill.
pub const DANGER_SELECTED_DARK: Color32 = Color32::from_rgb(0xff, 0xfa, 0xf9);
/// The fill of a finished task's bar on a selected task's row in the dark mode: [`Palette::progress`] (#c7d7f4, HSL
/// about 219 degrees, 67 percent, 87 percent) with its lightness raised to 90 percent, hue and saturation kept: the
/// least step that holds 3.10 (3.0 with the focus ring's margin) against its track on the selection's fill on every
/// backdrop (it was 2.83 over dusk). The user's decision of 2026-11-30 (the plan's decision 2).
pub const PROGRESS_SELECTED_DARK: Color32 = Color32::from_rgb(0xd4, 0xe1, 0xf7);

/// Whether the window is drawn light or dark.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Mode {
    /// Dark text on light glass.
    Light,
    /// Light text on dark glass.
    Dark,
}

impl Mode {
    /// The mode the theme setting comes to, `system_dark` being what the system asks for.
    #[must_use]
    pub fn of(theme: Theme, system_dark: bool) -> Mode {
        match theme {
            Theme::Dark => Mode::Dark,
            Theme::System if system_dark => Mode::Dark,
            Theme::Light | Theme::System => Mode::Light,
        }
    }
}

/// The window's colours in one mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Palette {
    /// Text and lines on glass.
    pub on_glass: Color32,
    /// Text on glass that is dark in both modes.
    pub on_dark_glass: Color32,
    /// Secondary text on glass: `on_glass` at [`quiet_opacity`].
    pub quiet: Color32,
    /// Secondary 12-point text on a pane of Settings: `quiet` in the light mode, `on_glass` at
    /// [`QUIET_SMALL_OPACITY_DARK`] in the dark one.
    pub quiet_small: Color32,
    /// The count on the chosen segment of a segmented control: `on_glass` at [`chosen_count_opacity`].
    pub chosen_count: Color32,
    /// The fill of a selected row.
    pub selection: Color32,
    /// The accent colour.
    pub accent: Color32,
    /// The filled part of a progress bar, on its track: the accent in the light mode; in the dark mode a lighter blue
    /// of the accent's hue, the least step that holds 3.0 against the track on every backdrop, also where the
    /// track lies on a selected row's fill (the user's choice of 2026-11-26), but for a finished task's there
    /// (`progress_selected`).
    pub progress: Color32,
    /// The ring around the control with the keyboard's focus: the accent in the light mode; in the dark mode a
    /// lighter blue of the accent's hue, the least step that holds 3.10 against a dialog's glass on every backdrop
    /// (3.0 with a margin: the fetch dialog with a task list puts Hide's ring lower, over a darker part of a backdrop).
    pub focus: Color32,
    /// The fill of an input field.
    pub field: Color32,
    /// What is laid over the window behind a dialog.
    pub scrim: Color32,
    /// Text that warns.
    pub warning: Color32,
    /// Text that reports a failure.
    pub danger: Color32,
    /// Text that reports a failure on a selected task's row: `danger` in the light mode, [`DANGER_SELECTED_DARK`] in
    /// the dark one.
    pub danger_selected: Color32,
    /// The fill of a finished task's bar on a selected task's row: `progress` in the light mode,
    /// [`PROGRESS_SELECTED_DARK`] in the dark one.
    pub progress_selected: Color32,
    /// The fill behind a failure.
    pub danger_tint: Color32,
    /// 12-point text that reports a failure on a dialog's glass: `danger` in the light mode, [`DANGER_SMALL_DARK`] in
    /// the dark one.
    pub danger_small: Color32,
    /// The track of a switch that is off: the text colour at [`SWITCH_OFF_OPACITY_LIGHT`] or
    /// [`SWITCH_OFF_OPACITY_DARK`].
    pub switch_off: Color32,
    /// The track of a switch that is on: the accent in the light mode, [`SWITCH_ON_DARK`] in the dark one.
    pub switch_on: Color32,
    /// Text that reports success.
    pub ok: Color32,
    /// The colour of the veil laid over the backdrop.
    pub veil: Color32,
    /// The name and the "Installed" of an installed row of the Add dialog: set back, still readable.
    pub installed: Color32,
    /// The description of an installed row of the Add dialog.
    pub installed_quiet: Color32,
}

/// The window's colours in `mode`.
#[must_use]
pub fn palette(mode: Mode) -> Palette {
    let rgb = Color32::from_rgb;
    let rgba = Color32::from_rgba_unmultiplied;
    match mode {
        Mode::Light => Palette {
            on_glass: rgb(0x00, 0x00, 0x00),
            on_dark_glass: Color32::WHITE,
            quiet: rgb(0x00, 0x00, 0x00).gamma_multiply(quiet_opacity(mode)),
            quiet_small: rgb(0x00, 0x00, 0x00).gamma_multiply(quiet_opacity(mode)),
            chosen_count: rgb(0x00, 0x00, 0x00).gamma_multiply(chosen_count_opacity(mode)),
            selection: rgba(0, 0, 0, 0x1f),
            accent: rgb(0x0a, 0x47, 0xa3),
            progress: rgb(0x0a, 0x47, 0xa3),
            focus: rgb(0x0a, 0x47, 0xa3),
            field: rgba(255, 255, 255, 0x99),
            scrim: rgba(0, 0, 0, 0x33),
            warning: rgb(0x6e, 0x3a, 0x00),
            // Darkened from #a0221b, hue kept, the least that holds 4.5 everywhere it is used (the user's choice of
            // 2026-11-26).
            danger: rgb(0x83, 0x1c, 0x16),
            danger_selected: rgb(0x83, 0x1c, 0x16),
            progress_selected: rgb(0x0a, 0x47, 0xa3),
            danger_tint: rgba(0xb3, 0x26, 0x1e, 0x1a),
            danger_small: rgb(0x83, 0x1c, 0x16),
            switch_off: rgb(0x00, 0x00, 0x00).gamma_multiply(SWITCH_OFF_OPACITY_LIGHT),
            switch_on: rgb(0x0a, 0x47, 0xa3),
            ok: rgb(0x1c, 0x6b, 0x3a),
            veil: rgb(0xff, 0xff, 0xff),
            installed: rgb(0x00, 0x00, 0x00).gamma_multiply(ADD_INSTALLED_INK_LIGHT),
            installed_quiet: rgb(0x00, 0x00, 0x00).gamma_multiply(quiet_opacity(mode) * ADD_INSTALLED_QUIET_LIGHT),
        },
        Mode::Dark => Palette {
            on_glass: rgb(0xff, 0xff, 0xff),
            on_dark_glass: Color32::WHITE,
            quiet: rgb(0xff, 0xff, 0xff).gamma_multiply(quiet_opacity(mode)),
            quiet_small: rgb(0xff, 0xff, 0xff).gamma_multiply(QUIET_SMALL_OPACITY_DARK),
            chosen_count: rgb(0xff, 0xff, 0xff).gamma_multiply(chosen_count_opacity(mode)),
            selection: rgba(255, 255, 255, 0x24),
            accent: rgb(0x2a, 0x66, 0xd6),
            progress: rgb(0xc7, 0xd7, 0xf4),
            // The user's decision, 2026-11-27: lightened from #487cdc so the ring holds 3.0 on the fetch dialog over the
            // lake backdrop (was 2.92). #5281de keeps the hue and saturation of the accent #2a66d6 (in HSL about 220
            // and 68 percent against its 219 and 68) with the lightness raised from 50 to 60 percent.
            focus: rgb(0x52, 0x81, 0xde),
            field: rgba(255, 255, 255, 0x1a),
            scrim: rgba(0, 0, 0, 0x73),
            warning: rgb(0xfa, 0xe1, 0xb0),
            danger: rgb(0xff, 0xc8, 0xc1),
            danger_selected: DANGER_SELECTED_DARK,
            progress_selected: PROGRESS_SELECTED_DARK,
            danger_tint: rgba(0x6b, 0x1d, 0x18, 0xcc),
            danger_small: DANGER_SMALL_DARK,
            switch_off: rgb(0xff, 0xff, 0xff).gamma_multiply(SWITCH_OFF_OPACITY_DARK),
            switch_on: SWITCH_ON_DARK,
            ok: rgb(0x77, 0xdb, 0xa0),
            veil: rgb(0x06, 0x0d, 0x18),
            installed: rgb(0xff, 0xff, 0xff).gamma_multiply(ADD_INSTALLED_INK_DARK),
            installed_quiet: rgb(0xff, 0xff, 0xff).gamma_multiply(quiet_opacity(mode) * ADD_INSTALLED_QUIET_DARK),
        },
    }
}

/// A button-like control's fill while it is pressed, made from `hover`, its fill under the pointer: the same colour
/// [`PRESSED_STRENGTH`] times as strong (its opacity times that), never stronger than the colour at its full
/// strength (opaque). Every pressed control's fill is made here, so each gets it the same way: the hover's fill
/// (the text colour at [`HOVER_OPACITY`]) pressed is the text colour at `HOVER_OPACITY` times `PRESSED_STRENGTH`; a
/// fill that is the selection's grows from the selection's opacity.
#[must_use]
#[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a channel times a factor that keeps it within 0..=255 rounds to a u8")]
pub fn pressed(hover: Color32) -> Color32 {
    if hover.a() == 0 {
        return hover;
    }
    // Premultiplied, every channel is at most the opacity: scaling them all by one factor keeps the colour and
    // makes it that much stronger, and a factor that takes the opacity no further than 255 keeps every channel in.
    let factor = PRESSED_STRENGTH.min(255.0 / f32::from(hover.a()));
    let scaled = |channel: u8| (f32::from(channel) * factor).round().min(255.0) as u8;
    Color32::from_rgba_premultiplied(scaled(hover.r()), scaled(hover.g()), scaled(hover.b()), scaled(hover.a()))
}

/// The fill of a selected row in `mode`: the accent colour at [`SELECTED_OPACITY_LIGHT`] or
/// [`SELECTED_OPACITY_DARK`].
#[must_use]
#[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "an opacity between 0 and 1 times 255 rounds to 0..=255")]
pub fn selected_fill(mode: Mode) -> Color32 {
    let opacity = match mode {
        Mode::Light => SELECTED_OPACITY_LIGHT,
        Mode::Dark => SELECTED_OPACITY_DARK,
    };
    let accent = palette(mode).accent;
    Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), (255.0 * opacity).round() as u8)
}

/// The veil's two strengths over the backdrop `backdrop`: the first in the lower part of the window (its bottom
/// [`VEIL_KNEE`] of the height), the second at the very top; between them it rises evenly ([`veil_at`]). A key
/// that names no backdrop gets the values of `"lake"`.
#[must_use]
pub fn veil(backdrop: &str, mode: Mode) -> [f32; 2] {
    match (backdrop, mode) {
        ("midday", Mode::Dark) => [0.45, 0.72],
        ("dusk", Mode::Light) => [0.2, 0.62],
        ("dusk", Mode::Dark) => [0.2, 0.5],
        ("night", Mode::Dark) => [0.1, 0.35],
        // The lake, the forest and the golden hour in the dark mode, and the night in the light one.
        ("night", Mode::Light) | (_, Mode::Dark) => [0.5, 0.82],
        (_, Mode::Light) => [0.0, 0.0],
    }
}

/// The veil's strength `down` the window (0 at the top, 1 at the bottom) when its two numbers are `strengths`
/// (the strength in the lower part, the strength at the top): the lower one from the bottom up to
/// [`VEIL_KNEE`] of the height, rising evenly from there to the higher one at the very top.
#[must_use]
pub fn veil_at(strengths: [f32; 2], down: f32) -> f32 {
    let rise = ((1.0 - down - VEIL_KNEE) / (1.0 - VEIL_KNEE)).clamp(0.0, 1.0);
    (strengths[0] + (strengths[1] - strengths[0]) * rise).clamp(0.0, 1.0)
}

/// The veil's strength over the backdrop `backdrop` in `mode`, `down` the window (0 at the top, 1 at the bottom).
#[must_use]
pub fn veil_strength(backdrop: &str, mode: Mode, down: f32) -> f32 {
    veil_at(veil(backdrop, mode), down)
}

/// A kind of pane, each with its own material.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Surface {
    /// The sidebar: glass.
    Sidebar,
    /// A capsule floating over the content: glass.
    Capsule,
    /// The status bar: thin glass.
    StatusBar,
    /// A panel holding content: frosted, not glass.
    Panel,
    /// A dialog over the window: glass, the sidebar's.
    Dialog,
    /// A menu over the window: glass, the sidebar's.
    Menu,
}

impl Surface {
    /// Every surface.
    pub const ALL: [Surface; 6] = [Surface::Sidebar, Surface::Capsule, Surface::StatusBar, Surface::Panel, Surface::Dialog, Surface::Menu];

    /// Whether the surface is glass, whose panes are baked into pictures of their own; a frosted one is drawn
    /// from the baker's sheet instead ([`crate::frost`]).
    #[must_use]
    pub fn is_glass(self) -> bool {
        match self {
            Surface::Sidebar | Surface::Capsule | Surface::StatusBar | Surface::Dialog | Surface::Menu => true,
            Surface::Panel => false,
        }
    }
}

/// The material of `surface` in `mode`, as the design document writes it.
fn material_value(surface: Surface, mode: Mode) -> Value {
    let appearance = match mode {
        Mode::Light => "light",
        Mode::Dark => "dark",
    };
    match surface {
        // The design draws its dialogs and menus with the capsules' liquid glass at the depth "panel": the sidebar's.
        Surface::Sidebar | Surface::Dialog | Surface::Menu => json!({ "type": "liquid_glass", "depth": "panel", "appearance": appearance }),
        Surface::Capsule => json!({ "type": "liquid_glass", "appearance": appearance }),
        Surface::StatusBar => json!({ "type": "liquid_glass", "depth": "bar", "appearance": appearance }),
        Surface::Panel => json!({ "type": "frosted", "thickness": "thick", "appearance": appearance }),
    }
}

/// The numbers to draw `surface` with in `mode`, as a pane of `size`.
#[must_use]
pub fn params(surface: Surface, mode: Mode, size: (f32, f32)) -> Params {
    // A constant that fails to read is a programming error (a test covers them); draw frosted rather than panic.
    let material = Material::read(&material_value(surface, mode)).or_else(|| Material::read(&material::fresh(false))).unwrap_or_else(|| Material {
        kind: material::Kind::Frosted(material::Thickness::Regular),
        appearance: material::Appearance::Auto,
        tint: None,
        depth: None,
        advanced: serde_json::Map::new(),
    });
    let no_number = |_: &str| None;
    let no_colour = |_: &str| None;
    material.resolve(size, mode == Mode::Dark, &Lookup { number: &no_number, color: &no_colour })
}

/// The frame log (`--demo --bench`, `crate::bench`): a frame slower than this misses a display at 120 frames a second.
pub const BENCH_FAST: Duration = Duration::from_micros(8_333);
/// The frame log: a frame slower than this misses a display at 60 frames a second.
pub const BENCH_SLOW: Duration = Duration::from_micros(16_667);
/// The frame log: the longest its script waits for the played update to end, in seconds.
pub const BENCH_MOST_WAIT: f64 = 90.0;
/// The frame log: how long after the played update ended it goes on, in seconds (the dialog's last frames, then Esc).
pub const BENCH_AFTER_RUN: f64 = 1.5;
/// The frame log: the time between two steps of the pointer over the rows, in seconds.
pub const BENCH_HOVER_STEP: f64 = 0.06;
/// The frame log: the time between a press and its letting go, in seconds.
pub const BENCH_HOLD: f64 = 0.06;
/// The frame log: when its script starts, in seconds after the first frame.
pub const BENCH_START: f64 = 1.0;
/// The frame log: a short wait between two steps, in seconds.
pub const BENCH_SHORT: f64 = 0.5;
/// The frame log: the usual wait between two steps, in seconds (a menu or dialog is open this long).
pub const BENCH_GAP: f64 = 1.0;
/// The frame log: how long the forks are shown before the way back, in seconds.
pub const BENCH_FORKS_STAY: f64 = 1.5;
/// The frame log: how many turns of the wheel, half down and half up, one a sixtieth of a second.
pub const BENCH_WHEEL_TURNS: u8 = 60;
/// The frame log: how far one turn of the wheel moves, in points.
pub const BENCH_WHEEL: f32 = 20.0;
/// The frame log: the time between two letters typed into the filter, in seconds.
pub const BENCH_TYPING: f64 = 0.2;
/// The frame log: how long it goes on after its last step, in seconds.
pub const BENCH_END: f64 = 1.0;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pressed_fill_is_the_hovers_colour_stronger_by_the_pressed_strength_and_never_past_full() {
        for mode in [Mode::Light, Mode::Dark] {
            let palette = palette(mode);
            let hover = palette.on_glass.gamma_multiply(HOVER_OPACITY);
            let pressed = pressed(hover);
            // The text colour at the hover's opacity times the strength, to a step of its 255.
            let expected = palette.on_glass.gamma_multiply(HOVER_OPACITY * PRESSED_STRENGTH);
            for (got, want) in pressed.to_array().into_iter().zip(expected.to_array()) {
                assert!(got.abs_diff(want) <= 1, "{mode:?}: {pressed:?} is not {expected:?}");
            }
            assert!(pressed.a() > hover.a(), "{mode:?}: pressed is no stronger");
            // The selection grows from its own opacity, keeping its colour.
            let selection = super::pressed(palette.selection);
            let grown = f32::from(palette.selection.a()) * PRESSED_STRENGTH;
            assert!((f32::from(selection.a()) - grown).abs() <= 0.5, "{mode:?}: {selection:?}");
            assert_eq!(selection.to_opaque(), palette.selection.to_opaque(), "{mode:?}: the selection changed its colour");
            // A fill near full strength stops at opaque; nothing stays nothing.
            let danger = f32::from(super::pressed(palette.danger_tint).a());
            let capped = (f32::from(palette.danger_tint.a()) * PRESSED_STRENGTH).min(255.0);
            assert!((danger - capped).abs() <= 0.5, "{mode:?}: the danger tint pressed is {danger}, not {capped}");
            assert_eq!(super::pressed(palette.accent), palette.accent);
            assert_eq!(super::pressed(Color32::TRANSPARENT), Color32::TRANSPARENT);
        }
    }

    #[test]
    fn the_colours_are_the_quill_documents() {
        let (light, dark) = (palette(Mode::Light), palette(Mode::Dark));
        assert_eq!(light.on_glass, Color32::from_rgb(0x00, 0x00, 0x00));
        assert_eq!(dark.on_glass, Color32::from_rgb(0xff, 0xff, 0xff));
        assert_eq!(light.accent, Color32::from_rgb(0x0a, 0x47, 0xa3));
        assert_eq!(dark.accent, Color32::from_rgb(0x2a, 0x66, 0xd6));
        assert_eq!(light.warning, Color32::from_rgb(0x6e, 0x3a, 0x00));
        assert_eq!(dark.warning, Color32::from_rgb(0xfa, 0xe1, 0xb0));
        assert_eq!(light.danger, Color32::from_rgb(0x83, 0x1c, 0x16));
        assert_eq!((light.progress, light.focus), (light.accent, light.accent));
        assert_eq!(dark.progress, Color32::from_rgb(0xc7, 0xd7, 0xf4));
        assert_eq!(dark.focus, Color32::from_rgb(0x52, 0x81, 0xde));
        assert_eq!(dark.danger, Color32::from_rgb(0xff, 0xc8, 0xc1));
        // On a selected task's row: the light mode's own colours, the dark mode's lightened (Task 6).
        assert_eq!((light.danger_selected, light.progress_selected), (light.danger, light.progress));
        assert_eq!(dark.danger_selected, Color32::from_rgb(0xff, 0xfa, 0xf9));
        assert_eq!(dark.progress_selected, Color32::from_rgb(0xd4, 0xe1, 0xf7));
        // The marks strengthened on 2026-12-02 (the user's decision): the switch's tracks, the small danger text.
        assert_eq!((light.danger_small, dark.danger_small), (light.danger, Color32::from_rgb(0xff, 0xe8, 0xe5)));
        assert_eq!((light.switch_on, dark.switch_on), (light.accent, Color32::from_rgb(0x50, 0x81, 0xdd)));
        assert_eq!(light.switch_off, Color32::from_rgb(0, 0, 0).gamma_multiply(SWITCH_OFF_OPACITY_LIGHT));
        assert_eq!(dark.switch_off, Color32::from_rgb(0xff, 0xff, 0xff).gamma_multiply(SWITCH_OFF_OPACITY_DARK));
        assert!((SWITCH_OFF_OPACITY_DARK - 0.38).abs() < f32::EPSILON, "the margin's step (ruling of 2026-12-02)");
        assert_eq!(light.ok, Color32::from_rgb(0x1c, 0x6b, 0x3a));
        assert_eq!(dark.ok, Color32::from_rgb(0x77, 0xdb, 0xa0));
        assert_eq!(light.veil, Color32::from_rgb(0xff, 0xff, 0xff));
        assert_eq!(dark.veil, Color32::from_rgb(0x06, 0x0d, 0x18));
        assert_eq!(light.selection, Color32::from_rgba_unmultiplied(0, 0, 0, 0x1f));
        assert_eq!(dark.selection, Color32::from_rgba_unmultiplied(255, 255, 255, 0x24));
        assert_eq!(light.field, Color32::from_rgba_unmultiplied(255, 255, 255, 0x99));
        assert_eq!(dark.field, Color32::from_rgba_unmultiplied(255, 255, 255, 0x1a));
        assert_eq!(light.scrim, Color32::from_rgba_unmultiplied(0, 0, 0, 0x33));
        assert_eq!(dark.scrim, Color32::from_rgba_unmultiplied(0, 0, 0, 0x73));
        assert_eq!(light.danger_tint, Color32::from_rgba_unmultiplied(0xb3, 0x26, 0x1e, 0x1a));
        assert_eq!(dark.danger_tint, Color32::from_rgba_unmultiplied(0x6b, 0x1d, 0x18, 0xcc));
        assert_eq!(light.on_dark_glass, Color32::WHITE);
        assert_eq!(light.quiet, Color32::from_rgba_unmultiplied(0, 0, 0, 189));
        assert_eq!(dark.quiet, Color32::from_rgba_unmultiplied(255, 255, 255, 227));
    }

    #[test]
    fn every_backdrop_has_its_veil_in_both_themes() {
        let want = [
            ("lake", [0.0, 0.0], [0.5, 0.82]),
            ("golden", [0.0, 0.0], [0.5, 0.82]),
            ("midday", [0.0, 0.0], [0.45, 0.72]),
            ("forest", [0.0, 0.0], [0.5, 0.82]),
            ("dusk", [0.2, 0.62], [0.2, 0.5]),
            ("night", [0.5, 0.82], [0.1, 0.35]),
        ];
        for (key, light, dark) in want {
            assert_eq!(veil(key, Mode::Light), light, "{key}");
            assert_eq!(veil(key, Mode::Dark), dark, "{key}");
        }
        assert_eq!(veil("moon", Mode::Light), veil("lake", Mode::Light));
        assert_eq!(veil("moon", Mode::Dark), veil("lake", Mode::Dark)); // an unknown key is the default backdrop
    }

    #[test]
    fn the_surfaces_are_the_designs_materials() {
        let size = (256.0, 876.0);
        assert!(params(Surface::Sidebar, Mode::Light, size).glass);
        assert!(params(Surface::Capsule, Mode::Dark, (120.0, 36.0)).glass);
        assert!(params(Surface::StatusBar, Mode::Light, (1148.0, 32.0)).glass);
        assert!(!params(Surface::Panel, Mode::Light, (1148.0, 600.0)).glass);
        assert!(params(Surface::Sidebar, Mode::Dark, size).dark);
        assert!(!params(Surface::Sidebar, Mode::Light, size).dark);
        for surface in Surface::ALL {
            for mode in [Mode::Light, Mode::Dark] {
                assert!(Material::read(&material_value(surface, mode)).is_some(), "{surface:?} {mode:?}");
            }
        }
    }

    #[test]
    fn a_surface_is_baked_exactly_when_its_material_is_glass() {
        for surface in Surface::ALL {
            for mode in [Mode::Light, Mode::Dark] {
                assert_eq!(surface.is_glass(), params(surface, mode, (300.0, 200.0)).glass, "{surface:?} {mode:?}");
            }
        }
        assert!(!Surface::Panel.is_glass());
    }

    #[test]
    fn each_surface_names_its_material_words_exactly() {
        use material::{Appearance, Depth, Kind, Thickness, Variant};
        let glass = Kind::Glass(Variant::Regular);
        let want = [
            (Surface::Sidebar, glass, Some(Depth::Panel)),
            (Surface::Capsule, glass, None),
            (Surface::StatusBar, glass, Some(Depth::Bar)),
            (Surface::Panel, Kind::Frosted(Thickness::Thick), None),
            (Surface::Dialog, glass, Some(Depth::Panel)),
            (Surface::Menu, glass, Some(Depth::Panel)),
        ];
        for (surface, kind, depth) in want {
            for (mode, appearance) in [(Mode::Light, Appearance::Light), (Mode::Dark, Appearance::Dark)] {
                let Some(read) = Material::read(&material_value(surface, mode)) else {
                    panic!("{surface:?} {mode:?} does not read");
                };
                assert_eq!(read.kind, kind, "{surface:?} {mode:?}");
                assert_eq!(read.depth, depth, "{surface:?} {mode:?}");
                assert_eq!(read.appearance, appearance, "{surface:?} {mode:?}");
            }
        }
    }

    #[test]
    fn the_mode_follows_the_theme_setting_or_the_system() {
        assert_eq!(Mode::of(Theme::Light, true), Mode::Light);
        assert_eq!(Mode::of(Theme::Dark, false), Mode::Dark);
        assert_eq!(Mode::of(Theme::System, true), Mode::Dark);
        assert_eq!(Mode::of(Theme::System, false), Mode::Light);
    }

    #[test]
    fn the_table_is_the_designs() {
        let want = [
            ("ROW_HEIGHT", ROW_HEIGHT, 44.0),
            ("HEAD_HEIGHT", HEAD_HEIGHT, 40.0),
            ("GROUP_HEIGHT", GROUP_HEIGHT, 36.0),
            ("ROW_PAD_LEFT", ROW_PAD_LEFT, 12.0),
            ("ROW_PAD_RIGHT", ROW_PAD_RIGHT, 8.0),
            ("COLUMN_GAP", COLUMN_GAP, 12.0),
            ("COLUMN_CHECK", COLUMN_CHECK, 24.0),
            ("COLUMN_FOLDER", COLUMN_FOLDER, 176.0),
            ("COLUMN_BRANCH", COLUMN_BRANCH, 136.0),
            ("COLUMN_CHANGES", COLUMN_CHANGES, 104.0),
            ("COLUMN_PULLS", COLUMN_PULLS, 134.0),
            ("COLUMN_ORIGIN", COLUMN_ORIGIN, 288.0),
            ("COLUMN_ACTION", COLUMN_ACTION, 32.0),
            ("COLUMN_NAME_LEAST", COLUMN_NAME_LEAST, 120.0),
            ("RULE_UNIT", RULE_UNIT, 8.0),
            ("RULE_HEIGHT", RULE_HEIGHT, 16.0),
            ("RULE_BAR", RULE_BAR, 6.0),
            ("RULE_BAR_TOP", RULE_BAR_TOP, 2.0),
            ("RULE_TICK", RULE_TICK, 4.0),
            ("RULE_TICK_FIFTH", RULE_TICK_FIFTH, 7.0),
            ("RULE_LABEL_GAP", RULE_LABEL_GAP, 12.0),
            ("RULE_TICK_OPACITY", RULE_TICK_OPACITY, 0.28),
            ("RULE_FIFTH_OPACITY", RULE_FIFTH_OPACITY, 0.5),
            ("CAPSULE_PAD", CAPSULE_PAD, 4.0),
            ("CAPSULE_GAP", CAPSULE_GAP, 2.0),
            ("ACTION_HEIGHT", ACTION_HEIGHT, 28.0),
            ("ACTION_GAP", ACTION_GAP, 6.0),
            ("FIELD_WIDTH", FIELD_WIDTH, 280.0),
            ("FIELD_PAD", FIELD_PAD, 12.0),
            ("CHECKBOX", CHECKBOX, 16.0),
            ("TOOLBAR_GAP", TOOLBAR_GAP, 8.0),
            ("LINE_OPACITY", LINE_OPACITY, 0.10),
            ("HEAD_FILL_OPACITY", HEAD_FILL_OPACITY, 0.06),
            ("GROUP_FILL_OPACITY", GROUP_FILL_OPACITY, 0.03),
            ("HOVER_OPACITY", HOVER_OPACITY, 0.05),
            ("CHECKBOX_STROKE_OPACITY", CHECKBOX_STROKE_OPACITY, 0.4),
            ("SELECTED_OPACITY_LIGHT", SELECTED_OPACITY_LIGHT, 0.14),
            ("SELECTED_OPACITY_DARK", SELECTED_OPACITY_DARK, 0.32),
            ("GROUP_ROW_GAP", GROUP_ROW_GAP, 8.0),
            ("HAIRLINE", HAIRLINE, 1.0),
            ("RULE_ZERO_WIDTH", RULE_ZERO_WIDTH, 1.0),
            ("ICON_SMALL", ICON_SMALL, 14.0),
            ("CHECK_MARK", CHECK_MARK, 12.0),
            ("NAME_ICON_GAP", NAME_ICON_GAP, 8.0),
            ("CELL_ICON_GAP", CELL_ICON_GAP, 6.0),
            ("PULL_ICON_GAP", PULL_ICON_GAP, 4.0),
            ("PULL_GAP", PULL_GAP, 8.0),
            ("RULE_LEGEND_GAP", RULE_LEGEND_GAP, 8.0),
            ("RULE_BREAK_GAP", RULE_BREAK_GAP, 6.0),
            ("RULE_BREAK_END", RULE_BREAK_END, 14.0),
            ("PROGRESS_HEIGHT", PROGRESS_HEIGHT, 6.0),
            ("PROGRESS_LEAST", PROGRESS_LEAST, 6.0),
            ("PROGRESS_TRACK_OPACITY", PROGRESS_TRACK_OPACITY, 0.12),
        ];
        for (constant, got, expected) in want {
            assert!((got - expected).abs() < f32::EPSILON, "{constant} is {got}, the design has {expected}");
        }
        assert_eq!(RULE_HALF, 10);
        assert_eq!(ACTION_PAD, [8.0, 10.0]);
        assert_eq!(LABEL_PAD, [10.0, 8.0]);
        for (constant, got, expected) in [
            ("BADGE_HEIGHT", BADGE_HEIGHT, 20.0),
            ("BADGE_PAD", BADGE_PAD, 6.0),
            ("BADGE_INSET", BADGE_INSET, 4.0),
            ("STATUS_ICON", STATUS_ICON, 12.0),
            ("STATUS_ICON_GAP", STATUS_ICON_GAP, 6.0),
            ("STATUS_GAP", STATUS_GAP, 24.0),
            ("FORKS_EMPTY_GAP", FORKS_EMPTY_GAP, 8.0),
            ("TITLE_LEAST", TITLE_LEAST, 120.0),
        ] {
            assert!((got - expected).abs() < f32::EPSILON, "{constant} is {got}, the design has {expected}");
        }
    }

    #[test]
    fn the_overlays_are_the_designs() {
        let want = [
            ("DIALOG_RADIUS", DIALOG_RADIUS, 20.0),
            ("DIALOG_PAD", DIALOG_PAD, 24.0),
            ("DIALOG_GAP", DIALOG_GAP, 24.0),
            ("DIALOG_MARGIN", DIALOG_MARGIN, 24.0),
            ("DIALOG_TITLE", DIALOG_TITLE, 16.0),
            ("INSET_RADIUS", INSET_RADIUS, 16.0),
            ("BUTTON_HEIGHT", BUTTON_HEIGHT, 36.0),
            ("BUTTON_RADIUS", BUTTON_RADIUS, 18.0),
            ("BUTTON_PAD", BUTTON_PAD, 16.0),
            ("BUTTON_GAP", BUTTON_GAP, 8.0),
            ("MENU_WIDTH", MENU_WIDTH, 256.0),
            ("MENU_RADIUS", MENU_RADIUS, 16.0),
            ("MENU_PAD", MENU_PAD, 4.0),
            ("MENU_ROW", MENU_ROW, 32.0),
            ("MENU_ROW_RADIUS", MENU_ROW_RADIUS, 12.0),
            ("MENU_LINE", MENU_LINE, 9.0),
            ("MENU_GAP", MENU_GAP, 4.0),
            ("KEY_TEXT", KEY_TEXT, 12.0),
            ("MENU_ROW_PAD", MENU_ROW_PAD, 8.0),
            ("MENU_ROW_GAP", MENU_ROW_GAP, 8.0),
            ("MENU_KEY_WIDTH", MENU_KEY_WIDTH, 16.0),
            ("MENU_LINE_OPACITY", MENU_LINE_OPACITY, 0.12),
            ("SUBMENU_WIDTH", SUBMENU_WIDTH, 264.0),
            ("SUBMENU_GAP", SUBMENU_GAP, 8.0),
            ("MENU_CHEVRON", MENU_CHEVRON, 16.0),
            ("DOTS_HEIGHT", DOTS_HEIGHT, 32.0),
            ("DOTS_RADIUS", DOTS_RADIUS, 16.0),
            ("HEADER_GAP", HEADER_GAP, 4.0),
            ("HEADER_LINE_HEIGHT", HEADER_LINE_HEIGHT, 1.45),
            ("PROGRESS_WIDTH", PROGRESS_WIDTH, 640.0),
            ("TASK_HEIGHT", TASK_HEIGHT, 44.0),
            ("TASK_PAD", TASK_PAD, 12.0),
            ("TASK_NAME", TASK_NAME, 120.0),
            ("TASK_BAR", TASK_BAR, 200.0),
            ("OUTPUT_PAD", OUTPUT_PAD, 12.0),
            ("OUTPUT_GAP", OUTPUT_GAP, 8.0),
            ("OUTPUT_LINE", OUTPUT_LINE, 14.0),
            ("OUTPUT_TEXT", OUTPUT_TEXT, 12.0),
            ("FETCH_WIDTH", FETCH_WIDTH, 640.0),
            ("COUNT_PAD", COUNT_PAD, 12.0),
            ("COUNT_GAP", COUNT_GAP, 12.0),
            ("PAUSE_ICON_GAP", PAUSE_ICON_GAP, 8.0),
            ("DIALOG_WIDTH", DIALOG_WIDTH, 480.0),
            ("LIST_ROW", LIST_ROW, 36.0),
            ("LIST_GAP", LIST_GAP, 8.0),
            ("DIALOG_FIELD_HEIGHT", DIALOG_FIELD_HEIGHT, 36.0),
            ("DIALOG_FIELD_RADIUS", DIALOG_FIELD_RADIUS, 18.0),
            ("FIELD_EDGE_OPACITY", FIELD_EDGE_OPACITY, 0.16),
            ("FOLDER_ROW", FOLDER_ROW, 32.0),
        ];
        assert_eq!(FOLDER_ROWS, 6);
        assert_eq!(INTO_LINES, 2);
        assert_eq!(FORKS_NOTE_LINES, 3);
        assert_eq!(LIST_PAD, [4.0, 12.0]);
        for (constant, got, expected) in want {
            assert!((got - expected).abs() < f32::EPSILON, "{constant} is {got}, the design has {expected}");
        }
        assert!((BUTTON_RADIUS * 2.0 - BUTTON_HEIGHT).abs() < f32::EPSILON, "a button's ends are round");
    }

    #[test]
    fn dialogs_and_menus_are_the_sidebars_glass() {
        for surface in [Surface::Dialog, Surface::Menu] {
            assert!(surface.is_glass());
            for mode in [Mode::Light, Mode::Dark] {
                assert_eq!(material_value(surface, mode), material_value(Surface::Sidebar, mode), "{surface:?} {mode:?}");
            }
        }
    }

    #[test]
    fn the_rule_is_twice_its_half_in_commits_and_the_middle_line() {
        let commits = f32::from(u16::try_from(2 * RULE_HALF).unwrap());
        assert!((RULE_WIDTH - (commits * RULE_UNIT + 1.0)).abs() < f32::EPSILON);
        assert!((RULE_WIDTH - 161.0).abs() < f32::EPSILON);
    }

    #[test]
    fn the_columns_fit_the_design_width() {
        let panel = 1148.0;
        let fixed = COLUMN_CHECK + COLUMN_FOLDER + COLUMN_BRANCH + COLUMN_CHANGES + COLUMN_PULLS + COLUMN_ORIGIN + COLUMN_ACTION;
        let columns = 8.0; // the seven fixed ones and the name
        let name = panel - fixed - (columns - 1.0) * COLUMN_GAP - ROW_PAD_LEFT - ROW_PAD_RIGHT;
        assert!(name >= COLUMN_NAME_LEAST, "the name gets {name} of the {panel} points, it needs {COLUMN_NAME_LEAST}");
    }

    #[test]
    fn the_selected_fill_is_the_accent_at_its_two_opacities() {
        for (mode, alpha) in [(Mode::Light, 36), (Mode::Dark, 82)] {
            let a = palette(mode).accent;
            assert_eq!(selected_fill(mode), Color32::from_rgba_unmultiplied(a.r(), a.g(), a.b(), alpha), "{mode:?}");
        }
    }
}
