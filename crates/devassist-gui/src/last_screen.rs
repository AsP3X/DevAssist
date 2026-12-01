//! The Last update page: the last run and its output (filled in by the next steps). For now its frosted panel
//! alone, and `l` or a click on the status bar showing a hidden run.
//!
//! As the other screens: a [`Plan`] made before the bake ([`plan`]), then [`show`], which draws it and gives back what
//! its keys and presses asked ([`Command`]), for the window to do.

use egui::{Rect, Ui};

use crate::baker::Sheet;
use crate::shell::{self, Command, Layout};

/// Everything the screen draws, decided before it is drawn (and its glass baked).
#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    /// The panel.
    panel: Rect,
}

/// What the Last update page draws in `layout`.
#[must_use]
pub fn plan(layout: &Layout) -> Plan {
    Plan { panel: layout.panel }
}

/// Draws the screen in `layout` from `plan` (from [`plan`] this frame), on `sheet`, the panel's frosted sheet, and
/// gives back what its keys and presses asked, in order: with a run (`run`), `l` or a click on the status bar shows
/// it again. Without `keys` (an overlay is open over the screen) it hears no key and takes no press.
pub(crate) fn show(ui: &mut Ui, layout: &Layout, plan: &Plan, sheet: Option<&Sheet>, run: bool, keys: bool) -> Vec<Command> {
    let asked = shell::run_asked(ui, layout.status, run, keys);
    shell::frosted_panel(ui, plan.panel, sheet);
    asked
}
