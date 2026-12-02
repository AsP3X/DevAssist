//! Hand a web page or a folder to the desktop.

use std::path::Path;
use std::process::{Command, Stdio};

/// Opens a web page in the default browser.
pub fn url(url: &str) -> Result<(), String> {
    if !url.starts_with("https://") {
        return Err(format!("{url} is not a web address"));
    }
    let mut cmd = command(Path::new(url));
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    cmd.spawn()
        .map_err(|err| format!("could not open {url}: {err}"))?;
    Ok(())
}

/// Opens a folder in the file manager.
pub fn folder(path: &Path) -> Result<(), String> {
    if !path.is_dir() {
        return Err(format!("{} is not a folder", path.display()));
    }
    let mut cmd = command(path);
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    cmd.spawn()
        .map_err(|err| format!("could not open {}: {err}", path.display()))?;
    Ok(())
}

/// Opens a file with the program the system keeps for its kind, as
/// [`folder`] opens a folder.
pub fn file(path: &Path) -> Result<(), String> {
    if !path.is_file() {
        return Err(format!("{} is not a file", path.display()));
    }
    let mut cmd = file_command(path)?;
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    cmd.spawn()
        .map_err(|err| format!("could not open {}: {err}", path.display()))?;
    Ok(())
}

/// The command that opens the file at `path`, not run. The path is made
/// absolute first, so a relative one does not depend on the folder the
/// opening program runs in. On Windows it is passed as one quoted
/// argument: explorer splits an argument at a comma, and a path holds no
/// quote mark.
fn file_command(path: &Path) -> Result<Command, String> {
    let absolute = std::path::absolute(path)
        .map_err(|err| format!("could not open {}: {err}", path.display()))?;
    let mut cmd = program();
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.raw_arg(format!("\"{}\"", absolute.display()));
    }
    #[cfg(not(windows))]
    cmd.arg(&absolute);
    Ok(cmd)
}

fn command(target: &Path) -> Command {
    let mut cmd = program();
    cmd.arg(target);
    cmd
}

/// The system's program that opens a page, a folder or a file.
fn program() -> Command {
    #[cfg(feature = "testing")]
    super::note(super::Reach::Program);
    #[cfg(windows)]
    let name = "explorer";
    #[cfg(target_os = "macos")]
    let name = "open";
    #[cfg(all(not(windows), not(target_os = "macos")))]
    let name = "xdg-open";
    Command::new(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn url_refuses_anything_but_https() {
        let err = url("http://example.com").unwrap_err();
        assert_eq!(err, "http://example.com is not a web address");
        assert!(url("file:///etc/passwd").is_err());
    }

    #[test]
    fn folder_refuses_what_is_not_a_folder() {
        let missing = std::env::temp_dir().join("devassist-no-such-folder");
        let err = folder(&missing).unwrap_err();
        assert_eq!(err, format!("{} is not a folder", missing.display()));
    }

    #[test]
    fn a_file_is_opened_by_its_absolute_path_in_one_argument() {
        // Built, never run.
        let relative = Path::new("a,b folder").join("devassist.toml");
        let cmd = file_command(&relative).unwrap();
        let absolute = std::path::absolute(&relative).unwrap();
        assert!(absolute.is_absolute());
        let args: Vec<String> = cmd
            .get_args()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        if cfg!(windows) {
            assert_eq!(cmd.get_program(), "explorer");
            assert_eq!(args, [format!("\"{}\"", absolute.display())]);
        } else {
            assert_eq!(args, [absolute.display().to_string()]);
        }
    }

    #[test]
    fn file_refuses_what_is_not_a_file() {
        let missing = std::env::temp_dir().join("devassist-no-such-file.toml");
        assert_eq!(
            file(&missing).unwrap_err(),
            format!("{} is not a file", missing.display())
        );
        // A folder is no file.
        let folder = std::env::temp_dir();
        assert_eq!(
            file(&folder).unwrap_err(),
            format!("{} is not a file", folder.display())
        );
    }
}
