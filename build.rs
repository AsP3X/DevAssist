//! Puts the `DevAssist` icon and the names Windows shows (Task Manager, the file's Properties) into the terminal app's
//! program file. Only a build on Windows for Windows does it; any other build skips it.

use std::io::Write;

/// The icon, from the package's folder.
const ICON: &str = "installer/devassist.ico";
/// The product both programs belong to.
#[cfg(windows)]
const PRODUCT: &str = "DevAssist";
/// The name Windows gives this program in the Task Manager.
#[cfg(windows)]
const DESCRIPTION: &str = "DevAssist Terminal";
/// What the build says when the resource compiler cannot be run, before the error itself.
#[cfg(windows)]
const NO_RC: &str = "Putting the icon into the program needs the Windows SDK's resource compiler rc.exe, which could not be run; \
                     install the Windows SDK with the MSVC build tools, or name rc.exe in RC_PATH";

fn main() -> std::io::Result<()> {
    let mut out = std::io::stdout().lock();
    writeln!(out, "cargo:rerun-if-changed={ICON}")?;
    writeln!(out, "cargo:rerun-if-changed=build.rs")?;
    #[cfg(windows)]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        embed()?;
    }
    Ok(())
}

/// Compiles the icon and the version information into the program with the Windows SDK's resource compiler. If that
/// cannot be run, the error says so in plain words and keeps the original error after them.
#[cfg(windows)]
fn embed() -> std::io::Result<()> {
    use std::io::{Error, ErrorKind};
    winresource::WindowsResource::new()
        .set_icon(ICON)
        .set("ProductName", PRODUCT)
        .set("FileDescription", DESCRIPTION)
        .compile()
        .map_err(|error| match error.kind() {
            ErrorKind::NotFound | ErrorKind::PermissionDenied => {
                Error::new(error.kind(), format!("{NO_RC} ({error})"))
            }
            _ => error,
        })
}
