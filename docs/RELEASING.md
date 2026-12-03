# Releasing

A release is made by pushing a version tag. GitHub Actions builds everything
and publishes it; installed copies of DevAssist then find it on their own.

## Steps

1. Set the new version in `Cargo.toml`, under `[workspace.package]`, and run `cargo build` so `Cargo.lock`
   follows.
2. Add a section for the version to `CHANGELOG.md`, headed `## [1.2.3] - YYYY-MM-DD`.
   That section becomes the release notes, and it is what people see in the
   app before they install the update.
3. Commit, and push to `master`. Wait for CI to pass.
4. Go through "Before the tag" below.
5. Tag that commit and push the tag:

   ```
   git tag v1.2.3
   git push origin v1.2.3
   ```

The tag must be `v` plus the version in `Cargo.toml`. The release workflow
stops if they differ.

## What the workflow does

`.github/workflows/release.yml` runs on a tag that looks like `v1.2.3`:

1. Checks that the tag matches `Cargo.toml`.
2. Takes the release notes from `CHANGELOG.md`.
3. Runs the tests.
4. Builds both programs, the window and the terminal app, and both installers
   with `installer\build.ps1`.
5. Checks what was built with `installer\check.ps1`: exactly the five files
   below, the right checksums, both programs in both installers, and the
   Start menu entries. If anything is wrong, the workflow stops here and
   nothing is published.
6. Publishes a GitHub release for the tag with these files:

   | File | For |
   |---|---|
   | `devassist-<version>-setup.exe` | People installing with the wizard; both programs |
   | `devassist-<version>-x64.msi` | Installing for all users, deployment; both programs |
   | `devassist-<version>-x64.exe` | The plain terminal app, and its self-update |
   | `devassist-gui-<version>-win64.exe` | The plain window, and its self-update |
   | `SHA256SUMS.txt` | Checking any of the files |

Versions follow [semantic versioning](https://semver.org/). A release must not
be marked as a pre-release or left as a draft if installed copies should see
it: the app asks GitHub for the latest full release.

## How self-update works

Both programs update themselves the same way. The code is in
`crates/devassist-core/src/update.rs`. The terminal app's dialog is in
`src/shell/updater.rs`. The window's version card (in Settings, under
DevAssist) is in `crates/devassist-gui/src/panels/version.rs`.

1. **Look.** The program asks
   `https://api.github.com/repos/AsP3X/DevAssist/releases/latest`. Both
   programs do this at start-up, unless the check is switched off. The
   terminal app also does it when the user presses `v`, and the window when
   Settings opens on DevAssist. If the tag is a higher version than the
   running one, an update is available.
2. **Download.** When the user confirms, the program downloads its own file
   from the release into the folder it runs from:

   | Program | On disk | Release file |
   |---|---|---|
   | The terminal app | `devassist.exe` | `devassist-<version>-x64.exe` |
   | The window | `devassist-gui.exe` | `devassist-gui-<version>-win64.exe` |

   If the other program's file is in the same folder and the release has it,
   that file is downloaded too. Each download is saved as
   `<name>.<process id>.new`, for example `devassist.exe.1234.new`.
3. **Check.** It downloads `SHA256SUMS.txt` and compares the SHA-256 of every
   download with the listed one. On a mismatch nothing is changed and no
   `.new` file is left.
4. **Swap.** Windows does not allow overwriting a running program, but it
   allows renaming it. The running program goes first: its file is renamed to
   `devassist.exe.old` (or `devassist-gui.exe.old`), and the new file takes
   its name. Then the other program, the same way. If an old copy is still in
   use, the next name is taken: `.old1` up to `.old9`. If one file cannot be
   put in place, the ones before it are put back, so the old version still
   runs.
5. **Restart.** The program offers to restart. Leftover `.old` and `.new`
   files are deleted at the next start. The other program's `.old` files are
   only deleted while that program's own file is there.

Things that follow from this design:

- The file names matter. Each program looks for its own file by its exact
  name, and for `SHA256SUMS.txt`. Do not rename them.
- The window's file must not end in `-x64.exe`. A terminal app of 0.7.0 or
  older takes the first file whose name ends in `-x64.exe` and is not the
  setup. If the window's file ended that way, such a terminal app could
  download the window in its own place. That is why the window's file ends
  in `-win64.exe`.
- A copy that updates itself from 0.7.0 or older has only the terminal app
  beside it, so it keeps only the terminal app and its old Start menu entry.
  The window and both entries come with the setup wizard or the MSI. The
  release notes say so.
- A release must have all five files. A program whose file is missing from
  the release cannot install the update. `check.ps1` stops a release that
  misses one.
- The program must be able to write to its own folder. An install in
  `Program Files` (the MSI, or the wizard for all users) cannot update
  itself. The update stops before anything changes. It says that DevAssist
  is installed for all users and that updating needs the installer, and it
  names the release page.
- The checksum guards against a broken download. What makes the download
  trustworthy is that it comes from this repository's releases over HTTPS.
  The files are not code-signed.
- Only 64-bit Windows has a download. On other systems the app reports that
  the release has none.

## Before the tag

No test and no workflow runs an installer. Before you push the tag, build
the five files with `installer\build.ps1`, check them with
`installer\check.ps1`, and try these by hand:

- Run `devassist-<version>-setup.exe` "just for me" over an installed 0.7.0.
  Then check: "DevAssist" in the Start menu opens the window, and "DevAssist
  Terminal" opens the terminal app. The icon shows. `devassist` in a new
  terminal starts the terminal app.
- Put a few of self-update's leftovers in the install folder (for example
  `devassist.exe.old`, `devassist-gui.exe.old1`, `devassist.exe.1234.new`),
  then uninstall. The leftovers are gone, and so is the install folder.
- Start both programs, the terminal app in its full-screen mode, then run the
  wizard. It should close them, or ask you to, before it copies anything.
- Look at the icon in the window's title bar, on its taskbar button and in
  Alt+Tab. The window gives Windows the 256 pixel picture, and Windows scales
  it down. Check that it still reads well at those small sizes.
- Task Manager and the file's Properties show "DevAssist" for the window and
  "DevAssist Terminal" for the terminal app.
- The first CI run after the icon was added shows that the runner has the
  Windows SDK's `rc.exe`. If it is missing there, the build stops and says
  so.
- Run the MSI over an installed 0.7.0 MSI, on a machine or account where an
  install for all users is wanted. Check the same things as for the wizard:
  both Start menu entries, the icon, `devassist` in a new terminal, and one
  entry in Programs and Features. An update there should say that it needs
  the installer and name the release page.
- Uninstall while the window is still open. Its file and the install folder
  may stay behind until it is closed; nothing else should.
- Start the window on your real settings file and change a setting.

A real self-update of the window can first be tried with the release after
the first one that carries the window. The running version must be older
than a published release that has the window's file.

## Signing

The executables and installers are not code-signed, so Windows SmartScreen
warns on first run. Signing needs a code-signing certificate; with one, a
signing step belongs in `installer\build.ps1` before the checksums are
written.
