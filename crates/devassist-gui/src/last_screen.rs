//! The Last update page: the last run and its output (filled in by the next steps). For now its frosted panel
//! alone, and `l` or a click on the status bar showing a hidden run.
//!
//! As the other screens: a [`Plan`] made before the bake ([`plan`]), then [`show`], which draws it and gives back what
//! its keys and presses asked ([`Command`]), for the window to do.

use egui::{Rect, Ui};

use crate::baker::Sheet;
use crate::session::Session;
use crate::shell::{self, Command, Layout};
use crate::theme::Mode;

/// Everything the screen draws, decided before it is drawn (and its glass baked).
#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    /// The panel.
    panel: Rect,
}

/// What the Last update page draws in `layout` for `_session` (the same shape as Home's [`crate::home_screen::plan`]).
#[must_use]
pub fn plan(layout: &Layout, _session: &Session) -> Plan {
    Plan { panel: layout.panel }
}

/// Draws the screen in `layout` from `plan` (from [`plan`] this frame) for `session` in `_mode`, on `sheet`, the panel's
/// frosted sheet, and gives back what its keys and presses asked, in order: with a run, `l` or a click on the status
/// bar shows it again. Without `keys` (an overlay is open over the screen) it hears no key and takes no press.
pub(crate) fn show(ui: &mut Ui, layout: &Layout, plan: &Plan, session: &Session, sheet: Option<&Sheet>, _mode: Mode, keys: bool) -> Vec<Command> {
    let run = session.repos().is_some_and(|repos| repos.job.is_some());
    let asked = shell::run_asked(ui, layout.status, run, keys);
    shell::frosted_panel(ui, plan.panel, sheet);
    asked
}
