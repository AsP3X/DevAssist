//! The `DevAssist` window: its assets, its theme, the baker that keeps its glass, and the window and shell
//! drawn with them.

pub mod app;
pub mod assets;
pub mod baker;
pub mod bench;
pub mod columns;
pub mod demo;
pub mod demo_play;
pub mod dialogs;
pub mod forks_screen;
pub mod frost;
pub mod home_screen;
pub mod keys;
pub mod last_screen;
pub mod launch;
pub mod logger;
pub mod menu;
pub mod motion;
pub mod overlay;
pub mod panels;
pub mod queue_screen;
pub mod repos_screen;
pub mod repos_view;
pub mod screenshot;
pub mod session;
pub mod shell;
pub mod swap;
pub mod table;
pub mod theme;
pub mod widgets;

#[cfg(test)]
mod contrast;
#[cfg(test)]
mod perf;
#[cfg(test)]
mod picture;
