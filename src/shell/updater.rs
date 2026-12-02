//! Looking for a newer version of the program, installing it, and the
//! dialog that shows both. What is known and what it says are the core's
//! (`update::Updater`); the keys and the drawing are the terminal's.

use std::ops::{Deref, DerefMut};

use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEvent};
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Wrap};

use super::Act;
use super::update::{self, Action, Program};
#[cfg(test)]
use super::update::{Msg, Release};
use crate::atoms::ui::dialog::{self, centered};
use crate::atoms::ui::hits::Hits;
use crate::atoms::ui::progress;
use crate::atoms::ui::text::fit;

pub use super::update::UpdateState;

/// What a key did in the version dialog.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Stay,
    Close,
    /// Quit and start the program again.
    Restart,
}

/// The core's updater for the terminal app, with the dialog's keys and
/// drawing.
pub struct Updater {
    core: update::Updater,
}

impl Deref for Updater {
    type Target = update::Updater;

    fn deref(&self) -> &update::Updater {
        &self.core
    }
}

impl DerefMut for Updater {
    fn deref_mut(&mut self) -> &mut update::Updater {
        &mut self.core
    }
}

impl Updater {
    pub fn new(token: fn() -> Option<String>) -> Self {
        Self {
            core: update::Updater::new(Program::Terminal, token),
        }
    }

    pub fn on_key(&mut self, key: KeyEvent) -> Outcome {
        match key.code {
            KeyCode::Esc | KeyCode::Char('q') => Outcome::Close,
            KeyCode::Enter => self.enter(),
            _ => Outcome::Stay,
        }
    }

    /// Enter, or the first button: install what is available, restart
    /// into what was installed, or look again.
    pub fn enter(&mut self) -> Outcome {
        match self.core.state() {
            UpdateState::Available(_) => self.core.install(),
            UpdateState::Installed(_) => return Outcome::Restart,
            UpdateState::Current | UpdateState::Failed(_) | UpdateState::Unknown => {
                self.core.look(false);
            }
            UpdateState::Checking | UpdateState::Installing { .. } => {}
        }
        Outcome::Stay
    }

    /// What the top line says about a newer version, if there is news.
    pub fn notice(&self) -> Option<String> {
        self.core.notice().map(|news| format!("{news}, press v"))
    }

    pub fn draw(
        &self,
        frame: &mut Frame,
        screen: Rect,
        tick: usize,
        mouse: Option<(u16, u16)>,
        hits: &mut Hits<Act>,
    ) {
        let popup = centered(
            screen,
            72.min(screen.width.saturating_sub(2)),
            16.min(screen.height.saturating_sub(2)),
        );
        let state = self.core.state();
        let accent = match state {
            UpdateState::Failed(_) => Color::Red,
            UpdateState::Available(_) | UpdateState::Installed(_) => Color::Green,
            _ => Color::Cyan,
        };
        let inner = dialog::window(
            frame,
            popup,
            &format!(" DevAssist {} ", update::VERSION),
            accent,
        );
        let text = Rect {
            x: inner.x + 1,
            y: inner.y,
            width: inner.width.saturating_sub(2),
            height: inner.height.saturating_sub(1),
        };
        let width = text.width as usize;
        let dim = Style::default().fg(Color::DarkGray);
        let bold = Style::default().fg(accent).add_modifier(Modifier::BOLD);
        // The terminal offers Install whatever the release carries; when
        // there is nothing to download, installing says so in the core's
        // words.
        let words = state.words(true);
        let headline = match words.mark {
            Some(mark) => format!("{} {}", mark.symbol(), words.headline),
            None => words.headline.clone(),
        };
        let first = words.lines.first().cloned().unwrap_or_default();
        let spinner = || {
            Span::styled(
                format!("{} ", progress::spinner(tick)),
                Style::default().fg(Color::Cyan),
            )
        };
        let mut lines: Vec<Line> = vec![Line::from("")];
        match state {
            UpdateState::Unknown | UpdateState::Checking => {
                lines.push(Line::from(vec![spinner(), Span::raw(headline)]));
            }
            UpdateState::Current => {
                lines.push(Line::from(Span::styled(headline, bold)));
                lines.push(Line::from(""));
                lines.push(Line::from(Span::styled("enter looks again", dim)));
            }
            UpdateState::Available(_) => {
                lines.push(Line::from(Span::styled(headline, bold)));
                lines.push(Line::from(""));
                // What is new, as far as there is room for it.
                let room = (text.height as usize).saturating_sub(lines.len() + 3);
                for line in words.lines.iter().take(room) {
                    lines.push(Line::from(Span::styled(
                        fit(line, width),
                        Style::default().fg(Color::Gray),
                    )));
                }
                if words.lines.len() > room {
                    lines.push(Line::from(Span::styled("…", dim)));
                }
                lines.push(Line::from(""));
                lines.push(Line::from(Span::styled(
                    fit("enter downloads it and replaces this program.", width),
                    dim,
                )));
            }
            UpdateState::Installing { .. } => {
                lines.push(Line::from(vec![spinner(), Span::raw(headline)]));
                lines.push(Line::from(""));
                lines.push(Line::from(progress::bar(
                    width,
                    state.fraction(),
                    Color::Cyan,
                    tick,
                )));
                lines.push(Line::from(Span::styled(first, dim)));
            }
            UpdateState::Installed(_) => {
                lines.push(Line::from(Span::styled(headline, bold)));
                lines.push(Line::from(""));
                lines.push(Line::from(format!("{first} enter restarts now.")));
            }
            UpdateState::Failed(_) => {
                lines.push(Line::from(Span::styled(headline, bold)));
                lines.push(Line::from(""));
                lines.push(Line::from(Span::styled(
                    first,
                    Style::default().fg(Color::Red),
                )));
                lines.push(Line::from(""));
                lines.push(Line::from(Span::styled("enter tries again", dim)));
            }
        }
        let buttons: Vec<(&str, Act)> = words
            .buttons
            .iter()
            .map(|button| {
                let act = match button.does {
                    Action::Close => Act::Close,
                    _ => Act::Confirm,
                };
                (button.label, act)
            })
            .collect();
        frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), text);
        let row = Rect {
            x: inner.x,
            y: inner.y + inner.height.saturating_sub(1),
            width: inner.width,
            height: 1,
        };
        dialog::buttons(frame, row, &buttons, Act::Confirm, mouse, hits);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use ratatui::crossterm::event::KeyModifiers;

    fn updater() -> Updater {
        Updater::new(|| None)
    }

    fn release(version: &str) -> Release {
        Release {
            version: version.into(),
            notes: "## What is new\n\n- Groups fold\n- Faster clones".into(),
            page: format!("https://github.com/AsP3X/DevAssist/releases/tag/v{version}"),
            download: Some(update::Asset {
                name: format!("devassist-{version}-x64.exe"),
                url: "https://api.github.com/assets/1".into(),
                size: 4_194_304,
            }),
            sums: None,
            assets: Vec::new(),
        }
    }

    fn press(updater: &mut Updater, code: KeyCode) -> Outcome {
        updater.on_key(KeyEvent::new(code, KeyModifiers::NONE))
    }

    fn render(updater: &Updater) -> String {
        let (width, height) = (120, 30);
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal
            .draw(|frame| updater.draw(frame, frame.area(), 0, None, &mut Hits::default()))
            .unwrap();
        let buffer = terminal.backend().buffer();
        let mut out = String::new();
        for y in 0..height {
            for x in 0..width {
                out.push_str(buffer.cell((x, y)).unwrap().symbol());
            }
            out.push('\n');
        }
        out
    }

    #[test]
    fn a_newer_version_is_announced_and_installing_ends_in_a_restart() {
        let mut updater = updater();
        assert_eq!(updater.state, UpdateState::Unknown);
        assert_eq!(updater.notice(), None);

        // The look at startup found one: the top line says so.
        updater.state = UpdateState::Checking;
        assert!(updater.waiting());
        updater.on_msg(Msg::Found(Ok(Some(release("9.0.0")))));
        assert_eq!(updater.state, UpdateState::Available(release("9.0.0")));
        assert_eq!(
            updater.notice().as_deref(),
            Some("version 9.0.0 is out, press v")
        );

        // While it downloads, progress arrives; then it is in place.
        updater.state = UpdateState::Installing {
            release: release("9.0.0"),
            done: 0,
            total: 4_000_000,
        };
        assert!(updater.waiting());
        updater.on_msg(Msg::Progress(1_000_000, 4_000_000));
        assert!(matches!(
            updater.state,
            UpdateState::Installing {
                done: 1_000_000,
                ..
            }
        ));
        updater.on_msg(Msg::Done(Ok(())));
        assert_eq!(updater.state, UpdateState::Installed("9.0.0".into()));
        assert_eq!(
            updater.notice().as_deref(),
            Some("version 9.0.0 runs after a restart, press v")
        );

        // Enter in the version dialog restarts into it.
        assert_eq!(press(&mut updater, KeyCode::Enter), Outcome::Restart);
    }

    #[test]
    fn a_failed_look_is_quiet_at_startup_and_said_when_asked_for() {
        let mut updater = updater();
        updater.state = UpdateState::Checking;
        updater.quiet = true;
        updater.on_msg(Msg::Found(Err("could not reach GitHub".into())));
        assert_eq!(updater.state, UpdateState::Unknown);

        updater.state = UpdateState::Checking;
        updater.quiet = false;
        updater.on_msg(Msg::Found(Err("could not reach GitHub".into())));
        assert_eq!(
            updater.state,
            UpdateState::Failed("could not reach GitHub".into())
        );

        updater.state = UpdateState::Checking;
        updater.on_msg(Msg::Found(Ok(None)));
        assert_eq!(updater.state, UpdateState::Current);

        // A failed install says why and can be tried again.
        updater.state = UpdateState::Installing {
            release: release("9.0.0"),
            done: 10,
            total: 20,
        };
        updater.on_msg(Msg::Done(Err("the download stopped".into())));
        assert_eq!(
            updater.state,
            UpdateState::Failed("the download stopped".into())
        );

        // Esc leaves the dialog without doing anything.
        assert_eq!(press(&mut updater, KeyCode::Esc), Outcome::Close);
        assert_eq!(press(&mut updater, KeyCode::Char('x')), Outcome::Stay);
    }

    #[test]
    fn the_version_dialog_walks_through_an_update() {
        let mut updater = updater();
        updater.state = UpdateState::Available(release("9.0.0"));
        let screen = render(&updater);
        assert!(screen.contains(&format!("╭ DevAssist {} ", update::VERSION)));
        assert!(screen.contains("Version 9.0.0 is available."));
        assert!(screen.contains("- Groups fold"));
        assert!(screen.contains(" Install   Later "));

        updater.state = UpdateState::Installing {
            release: release("9.0.0"),
            done: 1_048_576,
            total: 4_194_304,
        };
        let screen = render(&updater);
        assert!(screen.contains("Downloading version 9.0.0…"));
        assert!(screen.contains("1.0 MB of 4.0 MB"));

        updater.state = UpdateState::Installed("9.0.0".into());
        let screen = render(&updater);
        assert!(screen.contains("✓ Version 9.0.0 is installed."));
        assert!(screen.contains(" Restart now   Later "));

        updater.state = UpdateState::Failed("DevAssist cannot write to C:\\Program Files".into());
        let screen = render(&updater);
        assert!(screen.contains("✗ That did not work."));
        assert!(screen.contains("DevAssist cannot write to"));
        assert!(screen.contains(" Try again   Close "));

        updater.state = UpdateState::Current;
        let screen = render(&updater);
        assert!(screen.contains("✓ This is the latest version."));
    }
}
