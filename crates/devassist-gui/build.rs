//! Puts the `DevAssist` icon and the names Windows shows (Task Manager, the file's Properties) into the window's program
//! file. Only for a Windows target; a build for any other system skips it (the window still shows the icon, from
//! `assets::window_icon`).

use std::io::Write;

/// The icon, from this crate's folder.
const ICON: &str = "../../installer/devassist.ico";
/// The product both programs belong to.
const PRODUCT: &str = "DevAssist";
/// The name Windows gives this program in the Task Manager.
const DESCRIPTION: &str = "DevAssist";

fn main() -> std::io::Result<()> {
    let mut out = std::io::stdout().lock();
    writeln!(out, "cargo:rerun-if-changed={ICON}")?;
    writeln!(out, "cargo:rerun-if-changed=build.rs")?;
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        embed()?;
    }
    Ok(())
}

/// Compiles the icon and the version information into the program with the Windows SDK's resource compiler.
#[cfg(windows)]
fn embed() -> std::io::Result<()> {
    winresource::WindowsResource::new().set_icon(ICON).set("ProductName", PRODUCT).set("FileDescription", DESCRIPTION).compile()
}

/// A build on another system has no resource compiler here, so the file goes without the icon.
#[cfg(not(windows))]
fn embed() -> std::io::Result<()> {
    let _ = (ICON, PRODUCT, DESCRIPTION);
    Ok(())
}
