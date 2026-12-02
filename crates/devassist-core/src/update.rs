//! Looks for a newer release on GitHub and installs it in place, so an
//! update does not need the installer again.
//!
//! The download is the plain executable a release publishes next to the
//! installers. It is checked against the release's checksum file before
//! anything on disk changes. The running program cannot be overwritten on
//! Windows, but it can be renamed: the old file is moved aside, the new
//! one takes its name, and the old one is deleted at the next start.
//!
//! There are two programs, the terminal app and the window. One version
//! is both: an update replaces the program that runs and the other one
//! when it lies in the same folder.

mod state;

use std::ffi::OsString;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::sys::http::{self, Profile};

pub use state::{Action, Button, Mark, Msg, UpdateState, Updater, Words, megabytes};

/// The repository whose releases are the updates.
pub const REPOSITORY: &str = "AsP3X/DevAssist";
/// The version of the running program.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// The release file that lists the SHA-256 of every other file.
const SUMS_NAME: &str = "SHA256SUMS.txt";
/// Whether releases carry programs for this system. They carry them for
/// 64-bit Windows only.
pub const SYSTEM_HAS_DOWNLOADS: bool = cfg!(all(windows, target_arch = "x86_64"));

/// One of the two programs a release carries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Program {
    /// The terminal app, `devassist.exe`.
    Terminal,
    /// The window, `devassist-gui.exe`.
    Window,
}

impl Program {
    /// Both programs.
    pub const ALL: [Program; 2] = [Program::Terminal, Program::Window];

    /// The name of this program's file in a release of `version`. The
    /// window's name ends in `-win64.exe` so that no released terminal
    /// app, which takes the first file ending in `-x64.exe`, takes it.
    pub fn asset_name(self, version: &str) -> String {
        match self {
            Program::Terminal => format!("devassist-{version}-x64.exe"),
            Program::Window => format!("devassist-gui-{version}-win64.exe"),
        }
    }

    /// The name of this program's file on disk.
    pub fn file_name(self) -> &'static str {
        match (self, cfg!(windows)) {
            (Program::Terminal, true) => "devassist.exe",
            (Program::Terminal, false) => "devassist",
            (Program::Window, true) => "devassist-gui.exe",
            (Program::Window, false) => "devassist-gui",
        }
    }

    /// The other program.
    pub fn other(self) -> Program {
        match self {
            Program::Terminal => Program::Window,
            Program::Window => Program::Terminal,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    /// The version without the tag's leading `v`.
    pub version: String,
    /// What the release page says is new.
    pub notes: String,
    /// The release page, for people who want the installer.
    pub page: String,
    /// The terminal app for this system by the old rule (the first file
    /// ending in `-x64.exe` that is no setup), when the release has one.
    /// `asset_for` falls back to it for releases older than the exact
    /// names.
    pub download: Option<Asset>,
    pub sums: Option<Asset>,
    /// Every file of the release.
    pub assets: Vec<Asset>,
}

impl Release {
    /// The file of `program` in this release, by its exact name. The
    /// terminal app falls back to `download` (the old rule) when the
    /// release has no file of that name.
    pub fn asset_for(&self, program: Program) -> Option<&Asset> {
        let name = program.asset_name(&self.version);
        let exact = self.assets.iter().find(|asset| asset.name == name);
        match program {
            Program::Terminal => exact.or(self.download.as_ref()),
            Program::Window => exact,
        }
    }

    /// The file of `program` that this system can run, if there is one.
    pub fn download_for(&self, program: Program) -> Option<&Asset> {
        download_on(self, program, SYSTEM_HAS_DOWNLOADS)
    }
}

/// `asset_for`, on a system that has downloads or not.
fn download_on(release: &Release, program: Program, system: bool) -> Option<&Asset> {
    if system {
        release.asset_for(program)
    } else {
        None
    }
}

/// One program an update replaces.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Replace {
    pub program: Program,
    /// The release file to download.
    pub asset: Asset,
    /// The file on disk it takes the place of.
    pub target: PathBuf,
}

/// What an update fetches and where each file goes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    /// The version being installed.
    pub version: String,
    /// The release page, named when the folder cannot be written to.
    pub page: String,
    /// The checksum file.
    pub sums: Asset,
    /// The running program first, then the other one if it is replaced.
    pub files: Vec<Replace>,
}

/// What to fetch to update `running`, whose file lies in `folder`: the
/// running program always, the other one when its file lies in `folder`
/// too and the release carries it. An error is the sentence to show.
pub fn plan(release: &Release, running: Program, folder: &Path) -> Result<Plan, String> {
    plan_on(release, running, folder, SYSTEM_HAS_DOWNLOADS)
}

fn plan_on(
    release: &Release,
    running: Program,
    folder: &Path,
    system: bool,
) -> Result<Plan, String> {
    let mut plan = plan_alone(release, running, &folder.join(running.file_name()), system)?;
    let other = running.other();
    let beside = folder.join(other.file_name());
    crate::sys::note_read();
    if beside.is_file()
        && let Some(asset) = download_on(release, other, system)
    {
        plan.files.push(Replace {
            program: other,
            asset: asset.clone(),
            target: beside,
        });
    }
    Ok(plan)
}

/// A plan that replaces `running`, whose file is `exe`, and nothing else.
fn plan_alone(
    release: &Release,
    running: Program,
    exe: &Path,
    system: bool,
) -> Result<Plan, String> {
    let asset = download_on(release, running, system).ok_or_else(|| {
        format!(
            "Version {} has no download for this system. Get it from {}",
            release.version, release.page
        )
    })?;
    let sums = release.sums.as_ref().ok_or_else(|| {
        format!(
            "Version {} has no checksum file, so the download cannot be verified.",
            release.version
        )
    })?;
    Ok(Plan {
        version: release.version.clone(),
        page: release.page.clone(),
        sums: sums.clone(),
        files: vec![Replace {
            program: running,
            asset: asset.clone(),
            target: exe.to_path_buf(),
        }],
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asset {
    pub name: String,
    /// The API address of the file. It serves private repositories too.
    pub url: String,
    pub size: u64,
}

#[derive(Deserialize)]
struct ApiRelease {
    tag_name: String,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    html_url: String,
    #[serde(default)]
    assets: Vec<ApiAsset>,
}

#[derive(Deserialize)]
struct ApiAsset {
    name: String,
    url: String,
    #[serde(default)]
    size: u64,
}

/// Reads what GitHub says about a release.
pub fn parse_release(json: &str) -> Result<Release, String> {
    let api: ApiRelease = serde_json::from_str(json)
        .map_err(|err| format!("unexpected answer from GitHub: {err}"))?;
    let asset = |wanted: &dyn Fn(&str) -> bool| {
        api.assets
            .iter()
            .find(|asset| wanted(&asset.name))
            .map(|asset| Asset {
                name: asset.name.clone(),
                url: asset.url.clone(),
                size: asset.size,
            })
    };
    Ok(Release {
        version: api.tag_name.trim_start_matches(['v', 'V']).to_string(),
        notes: api.body.clone().unwrap_or_default().trim().to_string(),
        page: api.html_url.clone(),
        download: asset(&|name| is_download_for_this_system(name)),
        sums: asset(&|name| name == SUMS_NAME),
        assets: api
            .assets
            .iter()
            .map(|asset| Asset {
                name: asset.name.clone(),
                url: asset.url.clone(),
                size: asset.size,
            })
            .collect(),
    })
}

/// Releases carry the program for 64-bit Windows as `devassist-<version>-x64.exe`.
pub fn is_windows_x64_exe(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    name.ends_with("-x64.exe") && !name.contains("setup")
}

fn is_download_for_this_system(name: &str) -> bool {
    SYSTEM_HAS_DOWNLOADS && is_windows_x64_exe(name)
}

/// "1.2.3" or "v1.2.3" as numbers. What follows a `-` or `+` is ignored.
pub fn parse_version(text: &str) -> Option<[u64; 3]> {
    let text = text.trim().trim_start_matches(['v', 'V']);
    let core = text.split(['-', '+']).next()?;
    let mut parts = core.split('.');
    let mut numbers = [0u64; 3];
    for number in &mut numbers {
        *number = parts.next()?.parse().ok()?;
    }
    parts.next().is_none().then_some(numbers)
}

pub fn is_newer(candidate: &str, current: &str) -> bool {
    match (parse_version(candidate), parse_version(current)) {
        (Some(candidate), Some(current)) => candidate > current,
        _ => false,
    }
}

/// Asks GitHub for the latest release. None when the running version is
/// as new, or when nothing has been released yet.
pub fn check(token: Option<&str>) -> Result<Option<Release>, String> {
    let url = format!("https://api.github.com/repos/{REPOSITORY}/releases/latest");
    let response = get(&url, token, "application/vnd.github+json")?;
    // No release yet, or a repository this sign-in cannot see.
    if response.status().as_u16() == 404 {
        return Ok(None);
    }
    let body = succeeded(response)?
        .body_mut()
        .read_to_string()
        .map_err(|err| err.to_string())?;
    let release = parse_release(&body)?;
    Ok(is_newer(&release.version, VERSION).then_some(release))
}

/// Downloads the terminal app of the release, checks it, and puts it in
/// place of the running program, and nothing else. `on_progress` hears
/// bytes done and bytes in total.
pub fn install(
    release: &Release,
    token: Option<&str>,
    on_progress: impl FnMut(u64, u64),
) -> Result<(), String> {
    let exe = running_exe()?;
    let plan = plan_alone(release, Program::Terminal, &exe, SYSTEM_HAS_DOWNLOADS)?;
    install_plan(&plan, token, on_progress)
}

/// Updates `running` from the release: the running program's own file,
/// and the other program when it lies beside it (`plan`).
pub fn install_for(
    release: &Release,
    running: Program,
    token: Option<&str>,
    on_progress: impl FnMut(u64, u64),
) -> Result<(), String> {
    let exe = running_exe()?;
    let folder = exe.parent().unwrap_or(&exe);
    let mut plan = plan(release, running, folder)?;
    // The running program is replaced under the name it runs as.
    if let Some(first) = plan.files.first_mut() {
        first.target.clone_from(&exe);
    }
    install_plan(&plan, token, on_progress)
}

fn running_exe() -> Result<PathBuf, String> {
    std::env::current_exe().map_err(|err| format!("where is this program? {err}"))
}

/// Downloads every file of the plan, checks every one against the
/// release's checksums, then puts them in place one after another. If one
/// cannot be put in place, those before it are put back. On any failure
/// nothing on disk has changed and no `.new` file is left.
pub fn install_plan(
    plan: &Plan,
    token: Option<&str>,
    on_progress: impl FnMut(u64, u64),
) -> Result<(), String> {
    install_plan_from(plan, &mut Network { token }, on_progress)
}

/// Where the files of a release come from: GitHub, or a test's own.
trait Source {
    /// The whole file, as text.
    fn text(&mut self, asset: &Asset) -> Result<String, String>;
    /// Writes the file into `file`, telling `on_bytes` how much is done.
    fn file(
        &mut self,
        asset: &Asset,
        file: &mut fs::File,
        on_bytes: &mut dyn FnMut(u64),
    ) -> Result<(), String>;
}

/// The files of a release, from GitHub.
struct Network<'a> {
    token: Option<&'a str>,
}

impl Source for Network<'_> {
    fn text(&mut self, asset: &Asset) -> Result<String, String> {
        download_text(&asset.url, self.token)
    }

    fn file(
        &mut self,
        asset: &Asset,
        file: &mut fs::File,
        on_bytes: &mut dyn FnMut(u64),
    ) -> Result<(), String> {
        download_into(&asset.url, self.token, file, asset.size, &mut |done, _| {
            on_bytes(done);
        })
    }
}

fn install_plan_from(
    plan: &Plan,
    source: &mut dyn Source,
    mut on_progress: impl FnMut(u64, u64),
) -> Result<(), String> {
    let listed = source.text(&plan.sums)?;
    let expected = plan
        .files
        .iter()
        .map(|file| {
            checksum_for(&listed, &file.asset.name)
                .ok_or_else(|| format!("{SUMS_NAME} does not list {}.", file.asset.name))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let fresh: Vec<PathBuf> = plan
        .files
        .iter()
        .map(|file| sibling(&file.target, "new"))
        .collect();
    let total: u64 = plan.files.iter().map(|file| file.asset.size).sum();

    let mut done_before = 0u64;
    let mut fetch_and_check = || -> Result<(), String> {
        for (file, fresh) in plan.files.iter().zip(&fresh) {
            let mut out = fs::File::create(fresh)
                .map_err(|err| cannot_write(&err, fresh, &file.target, &plan.page))?;
            let mut got = 0u64;
            source.file(&file.asset, &mut out, &mut |done| {
                got = done;
                let now = done_before + done;
                on_progress(now, total.max(now));
            })?;
            drop(out);
            done_before += got;
        }
        for (fresh, expected) in fresh.iter().zip(&expected) {
            if !sha256_file(fresh)?.eq_ignore_ascii_case(expected) {
                return Err(
                    "The download does not match its checksum. Nothing was changed.".to_string(),
                );
            }
        }
        let pairs: Vec<(&Path, &Path)> = fresh
            .iter()
            .zip(&plan.files)
            .map(|(fresh, file)| (fresh.as_path(), file.target.as_path()))
            .collect();
        swap_all(&pairs)
    };
    let result = fetch_and_check();
    if result.is_err() {
        for fresh in &fresh {
            let _ = fs::remove_file(fresh);
        }
    }
    result
}

/// The sentence for a `.new` file that cannot be made beside `target`.
fn cannot_write(err: &std::io::Error, fresh: &Path, target: &Path, page: &str) -> String {
    if err.kind() == std::io::ErrorKind::PermissionDenied {
        format!(
            "DevAssist cannot write to {}. It is installed for all users, so updating needs \
             the installer from {}",
            target.parent().unwrap_or(target).display(),
            page
        )
    } else {
        format!("could not write {}: {err}", fresh.display())
    }
}

/// Puts each `(fresh, target)` in place in order. When one fails, the
/// ones before it are put back as they were, last first.
fn swap_all(pairs: &[(&Path, &Path)]) -> Result<(), String> {
    for (index, (fresh, target)) in pairs.iter().enumerate() {
        if let Err(err) = swap_in(fresh, target) {
            let mut said = err;
            for (_, done) in pairs[..index].iter().rev() {
                if let Err(back) = fs::rename(sibling(done, "old"), done) {
                    said.push_str(&format!(
                        " {} could not be put back: {back}",
                        done.display()
                    ));
                }
            }
            return Err(said);
        }
    }
    Ok(())
}

/// Removes what an earlier update left beside the program: its own
/// `.old` and `.new`, and the `.old` of the other program beside it.
pub fn clean_up() {
    if let Ok(exe) = std::env::current_exe() {
        clean_up_beside(&exe);
    }
}

fn clean_up_beside(exe: &Path) {
    let _ = fs::remove_file(sibling(exe, "old"));
    let _ = fs::remove_file(sibling(exe, "new"));
    // The other program's `.new` may be a download it is making right now.
    if let Some(folder) = exe.parent() {
        for program in Program::ALL {
            let _ = fs::remove_file(sibling(&folder.join(program.file_name()), "old"));
        }
    }
}

/// What "Restart now" starts: this program again, with the options it
/// was started with. Nothing here runs it.
pub fn restart_command() -> Result<(PathBuf, Vec<OsString>), String> {
    Ok((running_exe()?, std::env::args_os().skip(1).collect()))
}

/// `devassist.exe` gives `devassist.exe.old` for the suffix "old".
fn sibling(exe: &Path, suffix: &str) -> PathBuf {
    let mut name = exe.file_name().unwrap_or_default().to_os_string();
    name.push(".");
    name.push(suffix);
    exe.with_file_name(name)
}

/// Puts `fresh` where `exe` is. `exe` is moved aside first, and moved back
/// if the new file cannot take its place.
pub fn swap_in(fresh: &Path, exe: &Path) -> Result<(), String> {
    let old = sibling(exe, "old");
    let _ = fs::remove_file(&old);
    fs::rename(exe, &old)
        .map_err(|err| format!("could not move the running program aside: {err}"))?;
    if let Err(err) = fs::rename(fresh, exe) {
        let _ = fs::rename(&old, exe);
        return Err(format!("could not put the new version in place: {err}"));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(exe, fs::Permissions::from_mode(0o755));
    }
    Ok(())
}

/// The SHA-256 a checksum file lists for `name`. Lines read
/// `<hex>  <name>`, as `sha256sum` writes them.
pub fn checksum_for(listed: &str, name: &str) -> Option<String> {
    listed.lines().find_map(|line| {
        let (hash, file) = line.trim().split_once(char::is_whitespace)?;
        let file = file.trim().trim_start_matches('*');
        (file == name && hash.len() == 64 && hash.chars().all(|ch| ch.is_ascii_hexdigit()))
            .then(|| hash.to_ascii_lowercase())
    })
}

pub fn sha256_file(path: &Path) -> Result<String, String> {
    let mut file =
        fs::File::open(path).map_err(|err| format!("could not read {}: {err}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut chunk = [0u8; 64 * 1024];
    loop {
        let size = file.read(&mut chunk).map_err(|err| err.to_string())?;
        if size == 0 {
            break;
        }
        hasher.update(&chunk[..size]);
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

type Answer = http::Response;

/// Asks GitHub for `url`. An answer with any status comes back; an error
/// means GitHub could not be reached. The sign-in is not passed on when
/// GitHub redirects a download to its file storage.
fn get(url: &str, token: Option<&str>, accept: &str) -> Result<Answer, String> {
    http::get(
        url,
        Profile::Steady,
        &[("Accept", accept), ("X-GitHub-Api-Version", "2022-11-28")],
        token,
    )
    .map_err(|err| format!("could not reach GitHub: {err}"))
}

/// The answer, if GitHub said yes.
fn succeeded(response: Answer) -> Result<Answer, String> {
    if response.status().is_success() {
        Ok(response)
    } else {
        Err(format!("GitHub answered {}", response.status().as_u16()))
    }
}

fn download_text(url: &str, token: Option<&str>) -> Result<String, String> {
    succeeded(get(url, token, "application/octet-stream")?)?
        .body_mut()
        .read_to_string()
        .map_err(|err| err.to_string())
}

fn download_into(
    url: &str,
    token: Option<&str>,
    file: &mut fs::File,
    size: u64,
    on_progress: &mut impl FnMut(u64, u64),
) -> Result<(), String> {
    let response = succeeded(get(url, token, "application/octet-stream")?)?;
    let total = response
        .headers()
        .get("content-length")
        .and_then(|length| length.to_str().ok())
        .and_then(|length| length.parse().ok())
        .unwrap_or(size);
    let mut reader = response.into_body().into_reader();
    let mut chunk = [0u8; 64 * 1024];
    let mut done = 0u64;
    on_progress(done, total);
    loop {
        let read = reader
            .read(&mut chunk)
            .map_err(|err| format!("the download stopped: {err}"))?;
        if read == 0 {
            break;
        }
        file.write_all(&chunk[..read])
            .map_err(|err| format!("could not write the download: {err}"))?;
        done += read as u64;
        on_progress(done, total.max(done));
    }
    file.flush().map_err(|err| err.to_string())?;
    if size > 0 && done != size {
        return Err(format!(
            "the download is incomplete: {done} of {size} bytes."
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The real thing, against the latest release on GitHub. It needs the
    /// network, so it only runs when asked for:
    /// `cargo test --workspace -- --ignored live_download`
    #[test]
    #[ignore = "downloads the latest release from GitHub"]
    fn live_download_matches_its_checksum() {
        if !cfg!(all(windows, target_arch = "x86_64")) {
            return;
        }
        let token = crate::repos::github::token();
        let token = token.as_deref();
        let url = format!("https://api.github.com/repos/{REPOSITORY}/releases/latest");
        let body = succeeded(get(&url, token, "application/vnd.github+json").unwrap())
            .unwrap()
            .body_mut()
            .read_to_string()
            .unwrap();
        let release = parse_release(&body).unwrap();
        let asset = release.download.expect("the release has the program");
        let sums = release.sums.expect("the release has checksums");
        let listed = download_text(&sums.url, token).unwrap();
        let expected = checksum_for(&listed, &asset.name).expect("the program is listed");

        let path = std::env::temp_dir().join(format!("devassist-live-{}", std::process::id()));
        let mut file = fs::File::create(&path).unwrap();
        let mut seen = (0, 0);
        download_into(
            &asset.url,
            token,
            &mut file,
            asset.size,
            &mut |done, total| {
                seen = (done, total);
            },
        )
        .unwrap();
        drop(file);
        assert_eq!(seen, (asset.size, asset.size));
        assert_eq!(sha256_file(&path).unwrap(), expected);
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn versions_compare_by_number() {
        assert_eq!(parse_version("v1.2.3"), Some([1, 2, 3]));
        assert_eq!(parse_version("0.10.0-beta.1"), Some([0, 10, 0]));
        assert_eq!(parse_version("1.2"), None);
        assert_eq!(parse_version("1.2.3.4"), None);
        assert_eq!(parse_version("latest"), None);
        assert!(is_newer("0.10.0", "0.9.9"));
        assert!(is_newer("v1.0.0", "0.99.99"));
        assert!(!is_newer("0.3.0", "0.3.0"));
        assert!(!is_newer("0.2.9", "0.3.0"));
        // A tag that is not a version never counts as newer.
        assert!(!is_newer("nightly", "0.3.0"));
        assert!(parse_version(VERSION).is_some());
    }

    #[test]
    fn a_release_names_its_download_and_checksums() {
        let json = r#"{
            "tag_name": "v9.1.0",
            "html_url": "https://github.com/AsP3X/DevAssist/releases/tag/v9.1.0",
            "body": "\n- New things\n",
            "assets": [
                {"name": "devassist-9.1.0-setup.exe", "url": "https://api.github.com/a/1", "size": 10},
                {"name": "devassist-9.1.0-x64.msi", "url": "https://api.github.com/a/2", "size": 20},
                {"name": "devassist-9.1.0-x64.exe", "url": "https://api.github.com/a/3", "size": 30},
                {"name": "SHA256SUMS.txt", "url": "https://api.github.com/a/4", "size": 40}
            ]
        }"#;
        let release = parse_release(json).unwrap();
        assert_eq!(release.version, "9.1.0");
        assert_eq!(release.notes, "- New things");
        assert!(release.page.ends_with("/v9.1.0"));
        assert_eq!(
            release.sums.as_ref().unwrap().url,
            "https://api.github.com/a/4"
        );
        if cfg!(all(windows, target_arch = "x86_64")) {
            let download = release.download.unwrap();
            assert_eq!(download.name, "devassist-9.1.0-x64.exe");
            assert_eq!(download.size, 30);
        } else {
            assert!(release.download.is_none());
        }
        assert!(is_windows_x64_exe("devassist-9.1.0-x64.exe"));
        assert!(!is_windows_x64_exe("devassist-9.1.0-setup.exe"));
        assert!(!is_windows_x64_exe("devassist-9.1.0-x64.msi"));

        // A release without files or notes still reads.
        let bare = parse_release(r#"{"tag_name": "v9.2.0"}"#).unwrap();
        assert!(bare.download.is_none() && bare.sums.is_none());
        assert!(parse_release("not json").is_err());
    }

    #[test]
    fn checksums_are_found_by_file_name() {
        let hash = "a".repeat(64);
        let listed = format!(
            "{}  devassist-9.1.0-setup.exe\n{}  devassist-9.1.0-x64.exe\r\n{} *starred.bin\nshort  bad.bin\n",
            "b".repeat(64),
            hash.to_uppercase(),
            "c".repeat(64),
        );
        assert_eq!(checksum_for(&listed, "devassist-9.1.0-x64.exe"), Some(hash));
        assert_eq!(checksum_for(&listed, "starred.bin"), Some("c".repeat(64)));
        assert_eq!(checksum_for(&listed, "bad.bin"), None);
        assert_eq!(checksum_for(&listed, "missing.exe"), None);
    }

    #[test]
    fn a_new_file_takes_the_place_of_the_program() {
        let root =
            std::env::temp_dir().join(format!("devassist-selfupdate-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let exe = root.join("devassist.exe");
        let fresh = sibling(&exe, "new");
        assert_eq!(fresh, root.join("devassist.exe.new"));
        fs::write(&exe, "old program").unwrap();
        fs::write(&fresh, "new program").unwrap();
        // What an earlier update left is replaced.
        fs::write(sibling(&exe, "old"), "older still").unwrap();

        swap_in(&fresh, &exe).unwrap();
        assert_eq!(fs::read_to_string(&exe).unwrap(), "new program");
        assert_eq!(
            fs::read_to_string(sibling(&exe, "old")).unwrap(),
            "old program"
        );
        assert!(!fresh.exists());

        // Without the new file, the program is put back as it was.
        let err = swap_in(&fresh, &exe).unwrap_err();
        assert!(err.contains("could not put the new version in place"));
        assert_eq!(fs::read_to_string(&exe).unwrap(), "new program");

        // The well-known digest of "abc".
        fs::write(&fresh, "abc").unwrap();
        assert_eq!(
            sha256_file(&fresh).unwrap(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        let _ = fs::remove_dir_all(&root);
    }

    // --- The two programs, the plan, and installing it -------------------

    /// A folder of its own under the temporary folder, removed on drop.
    struct Folder(PathBuf);

    impl Folder {
        fn new() -> Self {
            use std::sync::atomic::{AtomicUsize, Ordering};
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let path = std::env::temp_dir().join(format!(
                "devassist-plan-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }

        /// The path of one of the programs in this folder.
        fn program(&self, program: Program) -> PathBuf {
            self.0.join(program.file_name())
        }

        /// The names of the files in the folder, sorted.
        fn names(&self) -> Vec<String> {
            let mut names: Vec<String> = fs::read_dir(&self.0)
                .unwrap()
                .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
                .collect();
            names.sort();
            names
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// What the made-up release carries in each of its files.
    fn content(name: &str) -> Vec<u8> {
        format!("new {name}").into_bytes()
    }

    fn hex(bytes: &[u8]) -> String {
        Sha256::digest(bytes)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect()
    }

    /// A made-up release of 9.1.0 with the files named, and checksums.
    fn made_up(names: &[&str]) -> Release {
        let asset = |name: &str| Asset {
            name: name.to_string(),
            url: format!("https://example.invalid/{name}"),
            size: content(name).len() as u64,
        };
        Release {
            version: "9.1.0".into(),
            notes: "- New things".into(),
            page: "https://github.com/AsP3X/DevAssist/releases/tag/v9.1.0".into(),
            download: names
                .iter()
                .find(|name| is_windows_x64_exe(name))
                .map(|name| asset(name)),
            sums: Some(asset(SUMS_NAME)),
            assets: names.iter().map(|name| asset(name)).collect(),
        }
    }

    const TERMINAL_FILE: &str = "devassist-9.1.0-x64.exe";
    const WINDOW_FILE: &str = "devassist-gui-9.1.0-win64.exe";

    /// Files from no network: each the release's made-up content, and a
    /// checksum file listing `listed` with the right sums.
    struct Fake {
        listed: Vec<&'static str>,
        /// A file whose download stops half way.
        stops: Option<&'static str>,
        /// A file whose content is not what its checksum says.
        wrong: Option<&'static str>,
        fetched: Vec<String>,
    }

    impl Fake {
        fn new(listed: &[&'static str]) -> Self {
            Self {
                listed: listed.to_vec(),
                stops: None,
                wrong: None,
                fetched: Vec::new(),
            }
        }
    }

    impl Source for Fake {
        fn text(&mut self, asset: &Asset) -> Result<String, String> {
            assert_eq!(asset.name, SUMS_NAME);
            Ok(self
                .listed
                .iter()
                .map(|name| format!("{}  {name}\n", hex(&content(name))))
                .collect())
        }

        fn file(
            &mut self,
            asset: &Asset,
            file: &mut fs::File,
            on_bytes: &mut dyn FnMut(u64),
        ) -> Result<(), String> {
            self.fetched.push(asset.name.clone());
            let mut bytes = content(&asset.name);
            if self.wrong == Some(asset.name.as_str()) {
                bytes.push(b'!');
            }
            if self.stops == Some(asset.name.as_str()) {
                file.write_all(&bytes[..bytes.len() / 2]).unwrap();
                return Err("the download stopped: made up".into());
            }
            on_bytes(0);
            file.write_all(&bytes).unwrap();
            on_bytes(bytes.len() as u64);
            Ok(())
        }
    }

    /// A folder with both programs in it, as they were before the update.
    fn both_programs() -> Folder {
        let folder = Folder::new();
        fs::write(folder.program(Program::Terminal), "old terminal").unwrap();
        fs::write(folder.program(Program::Window), "old window").unwrap();
        folder
    }

    /// Runs `scenario` until one run of it leaves the counts of programs
    /// made and network requests as they were. Other tests may move the
    /// counts during a run; a scenario that reached out itself would move
    /// them in every run. Without the `testing` feature it runs once.
    fn reaches_nothing(mut scenario: impl FnMut()) -> bool {
        #[cfg(feature = "testing")]
        {
            use crate::sys::{Reach, reached};
            let now = || [Reach::Program, Reach::Network].map(reached);
            (0..50).any(|_| {
                let before = now();
                scenario();
                now() == before
            })
        }
        #[cfg(not(feature = "testing"))]
        {
            scenario();
            true
        }
    }

    #[test]
    fn each_program_has_its_own_file_in_a_release() {
        assert_eq!(Program::Terminal.asset_name("9.1.0"), TERMINAL_FILE);
        assert_eq!(Program::Window.asset_name("9.1.0"), WINDOW_FILE);
        // No released terminal app takes the window's file for its own.
        assert!(!is_windows_x64_exe(WINDOW_FILE));
        assert_eq!(Program::Terminal.other(), Program::Window);
        assert_eq!(Program::Window.other(), Program::Terminal);
        if cfg!(windows) {
            assert_eq!(Program::Terminal.file_name(), "devassist.exe");
            assert_eq!(Program::Window.file_name(), "devassist-gui.exe");
        }

        let both = made_up(&[
            "devassist-9.1.0-setup.exe",
            "devassist-9.1.0-x64.msi",
            TERMINAL_FILE,
            WINDOW_FILE,
        ]);
        assert_eq!(
            both.asset_for(Program::Terminal).unwrap().name,
            TERMINAL_FILE
        );
        assert_eq!(both.asset_for(Program::Window).unwrap().name, WINDOW_FILE);

        // Today's releases carry the terminal app only.
        let terminal_only = made_up(&["devassist-9.1.0-setup.exe", TERMINAL_FILE]);
        assert_eq!(
            terminal_only.asset_for(Program::Terminal).unwrap().name,
            TERMINAL_FILE
        );
        assert_eq!(terminal_only.asset_for(Program::Window), None);

        // A name for another version is not the window's file.
        let other_version = made_up(&["devassist-gui-9.0.0-win64.exe"]);
        assert_eq!(other_version.asset_for(Program::Window), None);

        // Only a system that runs the files has a download.
        assert_eq!(
            both.download_for(Program::Window).is_some(),
            SYSTEM_HAS_DOWNLOADS
        );
        assert_eq!(download_on(&both, Program::Window, false), None);
    }

    /// A release from before the exact names, as GitHub describes one: its
    /// file is found by the old rule.
    #[test]
    fn an_old_release_still_gives_the_terminal_its_file() {
        let json = r###"{
            "url": "https://api.github.com/repos/AsP3X/DevAssist/releases/180000001",
            "html_url": "https://github.com/AsP3X/DevAssist/releases/tag/v0.4.1",
            "tag_name": "v0.4.1",
            "name": "DevAssist 0.4.1",
            "draft": false,
            "prerelease": false,
            "body": "## What is new\r\n\r\n- Groups fold",
            "assets": [
                {"name": "DevAssist-0.4.1-x64.exe", "url": "https://api.github.com/repos/AsP3X/DevAssist/releases/assets/1", "size": 7340032, "content_type": "application/x-msdownload"},
                {"name": "devassist-0.4.1-setup.exe", "url": "https://api.github.com/repos/AsP3X/DevAssist/releases/assets/2", "size": 9437184},
                {"name": "devassist-0.4.1-x64.msi", "url": "https://api.github.com/repos/AsP3X/DevAssist/releases/assets/3", "size": 9961472},
                {"name": "SHA256SUMS.txt", "url": "https://api.github.com/repos/AsP3X/DevAssist/releases/assets/4", "size": 280}
            ]
        }"###;
        let release = parse_release(json).unwrap();
        assert_eq!(release.assets.len(), 4);
        // No file has the exact name, so the old rule chooses.
        assert!(
            release
                .assets
                .iter()
                .all(|asset| asset.name != Program::Terminal.asset_name("0.4.1"))
        );
        assert_eq!(release.asset_for(Program::Window), None);
        if SYSTEM_HAS_DOWNLOADS {
            let file = release.asset_for(Program::Terminal).unwrap();
            assert_eq!(file.name, "DevAssist-0.4.1-x64.exe");
            assert_eq!(file.size, 7_340_032);
        } else {
            assert_eq!(release.asset_for(Program::Terminal), None);
        }
    }

    #[test]
    fn a_plan_replaces_the_running_program_and_the_other_beside_it() {
        let release = made_up(&[TERMINAL_FILE, WINDOW_FILE]);

        // The window alone in its folder.
        let folder = Folder::new();
        fs::write(folder.program(Program::Window), "old window").unwrap();
        let plan = plan_on(&release, Program::Window, &folder.0, true).unwrap();
        assert_eq!(plan.version, "9.1.0");
        assert_eq!(plan.sums.name, SUMS_NAME);
        assert_eq!(plan.files.len(), 1);
        assert_eq!(plan.files[0].program, Program::Window);
        assert_eq!(plan.files[0].asset.name, WINDOW_FILE);
        assert_eq!(plan.files[0].target, folder.program(Program::Window));

        // With the terminal app beside it, both, the running one first.
        fs::write(folder.program(Program::Terminal), "old terminal").unwrap();
        let plan = plan_on(&release, Program::Window, &folder.0, true).unwrap();
        let files: Vec<(Program, &str, &Path)> = plan
            .files
            .iter()
            .map(|file| {
                (
                    file.program,
                    file.asset.name.as_str(),
                    file.target.as_path(),
                )
            })
            .collect();
        assert_eq!(
            files,
            [
                (
                    Program::Window,
                    WINDOW_FILE,
                    folder.program(Program::Window).as_path()
                ),
                (
                    Program::Terminal,
                    TERMINAL_FILE,
                    folder.program(Program::Terminal).as_path()
                ),
            ]
        );

        // The terminal app with the window beside it, from a release
        // without the window's file: the terminal app alone.
        let terminal_only = made_up(&[TERMINAL_FILE]);
        let plan = plan_on(&terminal_only, Program::Terminal, &folder.0, true).unwrap();
        assert_eq!(plan.files.len(), 1);
        assert_eq!(plan.files[0].program, Program::Terminal);

        // The window from that release: nothing to install, and why.
        let err = plan_on(&terminal_only, Program::Window, &folder.0, true).unwrap_err();
        assert_eq!(
            err,
            "Version 9.1.0 has no download for this system. Get it from \
             https://github.com/AsP3X/DevAssist/releases/tag/v9.1.0"
        );
        // No checksums, no install.
        let mut unsummed = made_up(&[TERMINAL_FILE, WINDOW_FILE]);
        unsummed.sums = None;
        let err = plan_on(&unsummed, Program::Window, &folder.0, true).unwrap_err();
        assert_eq!(
            err,
            "Version 9.1.0 has no checksum file, so the download cannot be verified."
        );
        // A system without downloads plans nothing.
        assert!(plan_on(&release, Program::Window, &folder.0, false).is_err());
    }

    #[test]
    fn installing_a_plan_replaces_both_programs_and_reaches_nothing() {
        let release = made_up(&[TERMINAL_FILE, WINDOW_FILE]);
        let mut seen = Vec::new();
        let mut names = Vec::new();
        assert!(reaches_nothing(|| {
            let folder = both_programs();
            let plan = plan_on(&release, Program::Window, &folder.0, true).unwrap();
            let mut fake = Fake::new(&[TERMINAL_FILE, WINDOW_FILE]);
            seen.clear();
            install_plan_from(&plan, &mut fake, |done, total| seen.push((done, total))).unwrap();
            assert_eq!(fake.fetched, [WINDOW_FILE, TERMINAL_FILE]);
            assert_eq!(
                fs::read(folder.program(Program::Window)).unwrap(),
                content(WINDOW_FILE)
            );
            assert_eq!(
                fs::read(folder.program(Program::Terminal)).unwrap(),
                content(TERMINAL_FILE)
            );
            names = folder.names();
        }));
        // The old files wait beside the new ones until the next start; no
        // `.new` is left.
        let terminal = Program::Terminal.file_name();
        let window = Program::Window.file_name();
        let mut expected = vec![
            terminal.to_string(),
            format!("{terminal}.old"),
            window.to_string(),
            format!("{window}.old"),
        ];
        expected.sort();
        assert_eq!(names, expected);
        // Progress counts both files against their sum.
        let total = (content(WINDOW_FILE).len() + content(TERMINAL_FILE).len()) as u64;
        assert_eq!(seen.first(), Some(&(0, total)));
        assert_eq!(seen.last(), Some(&(total, total)));
        assert!(seen.windows(2).all(|pair| pair[0].0 <= pair[1].0));
    }

    #[test]
    fn when_the_second_swap_fails_the_first_is_put_back() {
        let release = made_up(&[TERMINAL_FILE, WINDOW_FILE]);
        assert!(reaches_nothing(|| {
            let folder = both_programs();
            // The terminal app cannot be moved aside: something that is no
            // file has the name it would move to.
            let blocker = sibling(&folder.program(Program::Terminal), "old");
            fs::create_dir_all(&blocker).unwrap();
            fs::write(blocker.join("inside"), "x").unwrap();

            let plan = plan_on(&release, Program::Window, &folder.0, true).unwrap();
            let mut fake = Fake::new(&[TERMINAL_FILE, WINDOW_FILE]);
            let err = install_plan_from(&plan, &mut fake, |_, _| {}).unwrap_err();
            assert!(
                err.starts_with("could not move the running program aside"),
                "{err}"
            );
            // Both programs are as they were, and only the blocker is new.
            assert_eq!(
                fs::read_to_string(folder.program(Program::Window)).unwrap(),
                "old window"
            );
            assert_eq!(
                fs::read_to_string(folder.program(Program::Terminal)).unwrap(),
                "old terminal"
            );
            let terminal = Program::Terminal.file_name();
            let mut expected = vec![
                terminal.to_string(),
                format!("{terminal}.old"),
                Program::Window.file_name().to_string(),
            ];
            expected.sort();
            assert_eq!(folder.names(), expected);
        }));
    }

    #[test]
    fn a_failed_download_or_check_changes_nothing_and_leaves_no_new_file() {
        let release = made_up(&[TERMINAL_FILE, WINDOW_FILE]);
        let untouched = |folder: &Folder| {
            assert_eq!(
                fs::read_to_string(folder.program(Program::Window)).unwrap(),
                "old window"
            );
            assert_eq!(
                fs::read_to_string(folder.program(Program::Terminal)).unwrap(),
                "old terminal"
            );
            let mut expected = vec![
                Program::Terminal.file_name().to_string(),
                Program::Window.file_name().to_string(),
            ];
            expected.sort();
            assert_eq!(folder.names(), expected);
        };
        assert!(reaches_nothing(|| {
            // The second download stops half way.
            let folder = both_programs();
            let plan = plan_on(&release, Program::Window, &folder.0, true).unwrap();
            let mut fake = Fake::new(&[TERMINAL_FILE, WINDOW_FILE]);
            fake.stops = Some(TERMINAL_FILE);
            let err = install_plan_from(&plan, &mut fake, |_, _| {}).unwrap_err();
            assert_eq!(err, "the download stopped: made up");
            untouched(&folder);

            // The second file is not what its checksum says.
            let mut fake = Fake::new(&[TERMINAL_FILE, WINDOW_FILE]);
            fake.wrong = Some(TERMINAL_FILE);
            let err = install_plan_from(&plan, &mut fake, |_, _| {}).unwrap_err();
            assert_eq!(
                err,
                "The download does not match its checksum. Nothing was changed."
            );
            untouched(&folder);

            // The checksum file does not list the second file: nothing is
            // downloaded at all.
            let mut fake = Fake::new(&[WINDOW_FILE]);
            let err = install_plan_from(&plan, &mut fake, |_, _| {}).unwrap_err();
            assert_eq!(err, format!("{SUMS_NAME} does not list {TERMINAL_FILE}."));
            assert!(fake.fetched.is_empty());
            untouched(&folder);
        }));
    }

    #[test]
    fn a_folder_that_cannot_be_written_names_the_installer() {
        let err = std::io::Error::from(std::io::ErrorKind::PermissionDenied);
        let target = Path::new("C:/Program Files/DevAssist/devassist-gui.exe");
        let said = cannot_write(
            &err,
            &sibling(target, "new"),
            target,
            "https://github.com/AsP3X/DevAssist/releases/tag/v9.1.0",
        );
        assert_eq!(
            said,
            format!(
                "DevAssist cannot write to {}. It is installed for all users, so updating \
                 needs the installer from https://github.com/AsP3X/DevAssist/releases/tag/v9.1.0",
                Path::new("C:/Program Files/DevAssist").display()
            )
        );
    }

    #[test]
    fn the_next_start_removes_what_an_update_left() {
        let folder = both_programs();
        let window = folder.program(Program::Window);
        let terminal = folder.program(Program::Terminal);
        for path in [
            sibling(&window, "old"),
            sibling(&window, "new"),
            sibling(&terminal, "old"),
            sibling(&terminal, "new"),
        ] {
            fs::write(path, "left").unwrap();
        }
        clean_up_beside(&window);
        let terminal_name = Program::Terminal.file_name();
        let mut expected = vec![
            terminal_name.to_string(),
            // The terminal app may be downloading it right now.
            format!("{terminal_name}.new"),
            Program::Window.file_name().to_string(),
        ];
        expected.sort();
        assert_eq!(folder.names(), expected);
    }

    #[test]
    fn a_restart_starts_this_program_with_its_options() {
        // Only built; nothing runs it.
        let (exe, args) = restart_command().unwrap();
        assert_eq!(exe, std::env::current_exe().unwrap());
        let given: Vec<OsString> = std::env::args_os().skip(1).collect();
        assert_eq!(args, given);
    }

    // --- The state machine and its words ---------------------------------

    fn available() -> UpdateState {
        UpdateState::Available(Release {
            notes: "## What is new\n\n- Groups fold\n- Faster clones".into(),
            version: "9.0.0".into(),
            ..made_up(&[TERMINAL_FILE])
        })
    }

    fn labels(words: &Words) -> Vec<(&'static str, Action)> {
        words
            .buttons
            .iter()
            .map(|button| (button.label, button.does))
            .collect()
    }

    /// The words are the terminal app's texts without its key hints.
    #[test]
    fn every_state_says_what_the_terminal_says() {
        let words = UpdateState::Checking.words(true);
        assert_eq!(words.mark, None);
        assert_eq!(words.headline, "Looking for a newer version…");
        assert!(words.lines.is_empty());
        assert_eq!(labels(&words), [("Close", Action::Close)]);
        assert_eq!(UpdateState::Unknown.words(true), words);

        let words = UpdateState::Current.words(true);
        assert_eq!(words.mark.map(Mark::symbol), Some("✓"));
        assert_eq!(words.headline, "This is the latest version.");
        assert_eq!(
            labels(&words),
            [("Look again", Action::Look), ("Close", Action::Close)]
        );

        let words = available().words(true);
        assert_eq!(words.mark, None);
        assert_eq!(words.headline, "Version 9.0.0 is available.");
        assert_eq!(
            words.lines,
            ["## What is new", "- Groups fold", "- Faster clones"]
        );
        assert_eq!(
            labels(&words),
            [("Install", Action::Install), ("Later", Action::Close)]
        );
        // Where it cannot be installed from here, its page can be opened.
        assert_eq!(
            labels(&available().words(false)),
            [
                ("Open the release page", Action::OpenPage),
                ("Later", Action::Close)
            ]
        );

        let installing = UpdateState::Installing {
            release: made_up(&[]),
            done: 1_048_576,
            total: 4_194_304,
        };
        let words = installing.words(true);
        assert_eq!(words.headline, "Downloading version 9.1.0…");
        assert_eq!(words.lines, ["1.0 MB of 4.0 MB"]);
        assert_eq!(labels(&words), [("Hide", Action::Close)]);
        assert_eq!(installing.fraction(), Some(0.25));
        assert_eq!(UpdateState::Current.fraction(), None);

        let words = UpdateState::Installed("9.0.0".into()).words(true);
        assert_eq!(words.mark.map(Mark::symbol), Some("✓"));
        assert_eq!(words.headline, "Version 9.0.0 is installed.");
        assert_eq!(words.lines, ["It runs the next time DevAssist starts."]);
        assert_eq!(
            labels(&words),
            [("Restart now", Action::Restart), ("Later", Action::Close)]
        );

        let words = UpdateState::Failed("could not reach GitHub".into()).words(true);
        assert_eq!(words.mark.map(Mark::symbol), Some("✗"));
        assert_eq!(words.headline, "That did not work.");
        assert_eq!(words.lines, ["could not reach GitHub"]);
        assert_eq!(
            labels(&words),
            [("Try again", Action::Look), ("Close", Action::Close)]
        );
    }

    #[test]
    fn the_updater_reports_news_and_offers_install_only_with_a_file() {
        let mut updater = Updater::new(Program::Window, || None);
        assert_eq!(updater.state(), &UpdateState::Unknown);
        assert_eq!(updater.program(), Program::Window);
        assert_eq!(updater.notice(), None);

        updater.state = UpdateState::Checking;
        assert!(updater.waiting());
        updater.on_msg(Msg::Found(Ok(Some(made_up(&[TERMINAL_FILE])))));
        assert_eq!(updater.notice().as_deref(), Some("version 9.1.0 is out"));
        // Today's releases carry no window: the page is offered instead.
        assert!(!updater.offers_install());
        assert_eq!(updater.words().buttons[0].does, Action::OpenPage);

        updater.on_msg(Msg::Found(Ok(Some(made_up(&[TERMINAL_FILE, WINDOW_FILE])))));
        assert_eq!(updater.offers_install(), SYSTEM_HAS_DOWNLOADS);

        updater.state = UpdateState::Installing {
            release: made_up(&[]),
            done: 0,
            total: 10,
        };
        updater.on_msg(Msg::Progress(4, 10));
        assert_eq!(updater.state().fraction(), Some(0.4));
        updater.on_msg(Msg::Done(Ok(())));
        assert_eq!(updater.state(), &UpdateState::Installed("9.1.0".into()));
        assert_eq!(
            updater.notice().as_deref(),
            Some("version 9.1.0 runs after a restart")
        );
        assert!(!updater.offers_install());

        // A failed look at startup is quiet; one asked for says why.
        updater.state = UpdateState::Checking;
        updater.quiet = true;
        updater.on_msg(Msg::Found(Err("could not reach GitHub".into())));
        assert_eq!(updater.state(), &UpdateState::Unknown);
        updater.state = UpdateState::Checking;
        updater.quiet = false;
        updater.on_msg(Msg::Found(Err("could not reach GitHub".into())));
        assert_eq!(
            updater.state(),
            &UpdateState::Failed("could not reach GitHub".into())
        );
    }

    #[test]
    fn a_held_updater_never_looks_or_installs() {
        assert!(reaches_nothing(|| {
            let mut updater = Updater::held(Program::Window, UpdateState::Unknown);
            updater.look(false);
            updater.opened();
            assert_eq!(updater.state(), &UpdateState::Unknown);
            assert!(!updater.waiting());

            let mut updater = Updater::held(Program::Window, available());
            updater.install();
            assert_eq!(updater.state(), &available());
            assert!(!updater.drain());

            let mut updater = Updater::held(Program::Window, UpdateState::Failed("no".into()));
            updater.opened();
            assert_eq!(updater.state(), &UpdateState::Failed("no".into()));
        }));
    }
}
