# Building

## What you need

- [Rust](https://rustup.rs/) 1.99 or newer (stable)
- [Git](https://git-scm.com/) on your `PATH`. The app runs `git`, and so do
  the tests.

Everything else comes from crates.io, apart from the window's forks (below).
On Windows, the MSVC build tools the Rust toolchain needs must include a
Windows SDK (their installer picks one by default). `ring` (for TLS) compiles
C code with them. The build scripts put the icon into each `.exe` with the
SDK's resource compiler `rc.exe`. The build finds it through the registry, or
you can name it in `RC_PATH`. If it cannot be run, the build stops and says
so.

## Build and run

```
cargo run
cargo build --release
```

The release executable is `target\release\devassist.exe`. It is a single file
and can be copied anywhere.

To try the app without touching your real settings, give it a settings file of
its own:

```
cargo run -- --config scratch.toml
```

## The window

`devassist-gui` is a second program, a window in a "liquid glass" design. It
shows your repositories and acts on them: update, watch, open, group and
remove, and it adds, imports, moves and pushes them, and shows and updates
their forks. It has its own Settings, Go to a tool and Help, and it can look
for a newer version and install it. What the program does by itself it also
does here: it fetches every repository when it starts, and it pulls the
repositories you watch when their interval is over, as the terminal app does
(see the window in [USAGE.md](USAGE.md)). The installers carry it beside the
terminal app, and a release offers it as a plain download of its own.

```
cargo run -p devassist-gui
```

The first build fetches the window's dependencies. They include two fork
repositories from GitHub, a fork of egui (eight crates) and a fork of winit,
pinned by commit in the `[patch.crates-io]` table of the root `Cargo.toml`.
The window also depends on the `time` crate (with its `local-offset`
feature) for one thing: the computer's local hour, which the backdrop that
follows the time of day needs. Where `time` cannot read the local offset (on
Unix in a program with several threads), the hour is UTC's.
The window draws through wgpu and needs a wgpu adapter to open at all.
When the glass shader cannot run on it, the window draws its glass panes
frosted instead.

| Option | What it does |
|---|---|
| `--config PATH` | Reads the settings from this file |
| `--screenshot OUT.png` | Saves a picture of the window and exits. It only reads your repositories: it fetches nothing, pulls nothing and writes no settings |
| `--light`, `--dark` | Light or dark, whatever the settings say |
| `--backdrop KEY` | The backdrop: `lake`, `midday`, `golden`, `dusk`, `night` or `forest`, or `time` to follow the time of day |
| `--no-blur` | Does not blur the backdrop |
| `--no-sidebar` | Opens with the sidebar hidden |
| `--no-motion` | Nothing in the window moves: every change is drawn at its end at once (see "Motion" below) |
| `--no-update-check` | Does not look for a newer version at this start, whatever the settings say, as the terminal app's option of that name |
| `--demo` | Shows twelve made-up repositories instead of yours. It reads no folder (a folder typed into a dialog is checked by its text alone), no settings file (so it opens in the default look, unless `--light`, `--dark` or `--backdrop` say otherwise) and asks no network, so it suits screenshots. All work is held, and with `--demo` alone an update and a fetch of forks are played (see below). |
| `--page NAME` | Opens the window on this page instead of Repositories: `home`, `repositories`, `queue` or `last-update`, with or without `--demo`. An unknown name is refused with the list of names; `--page` with `--bench` is refused (the frame log's script starts on Repositories), as is `--no-sidebar` with `--bench` (the script clicks the sidebar's rows) |
| `--show NAME` | With `--demo` only: opens one menu or dialog at start, so a picture can show it. The names are `progress`, `progress-hidden` (the same run with its dialog hidden, for the Last update page), `running` (Home as the design draws it: one update under way, one waiting), `remove`, `group`, `menu`, `migrate` (the menu with its side menu), `add`, `add-folder` (Add with the folder field's suggestions showing), `import`, `move`, `push`, `forks` (the forks screen, with the forks of the demo's `api`) and `forks-fetching` (the same, with a fetch of those forks held in the progress dialog, 24 of 38 done and paused). The window's own dialogs: `settings` (Settings on Appearance), `settings-github`, `settings-updating`, `settings-devassist` (Settings on that category; on DevAssist the version card says this is the latest version), `settings-broken` (Settings over a settings file with a made-up mistake), `version-available`, `version-installing`, `version-installed`, `version-failed` (DevAssist with the version card in that state, for a made-up newer version), `palette` (Go to a tool) and `help`. These, and `progress`, `progress-hidden` and `running`, show on the page `--page` names; every other name opens on Repositories whatever `--page` says |

The window reads `theme`, `backdrop` and `blur` from the settings file, and
its Settings change them while it runs. It works out its look again in every
frame (`app::look_now`): from the settings, the command line's options over
them, the computer's light or dark mode as it is now, and the hour; a change
shows in the next frame, through one bake. A settings file with a mistake
makes the window print one line on standard error and open with the default
look. A
wrong option prints the usage line. Warnings and errors, such as the glass
falling back to frost or a `--screenshot` that could not be written, go to
standard error. Set `DEVASSIST_LOG=info` to see the info lines too, such as
how long each bake of the glass took. A release build on Windows has no
console, so there the settings warning is also said in the status bar for its
first seconds.

The demo holds its work: the core's `Repos::hold_work` makes every action
stop at its start. Every menu and dialog opens, but nothing runs git, opens a
folder or a browser, writes the clipboard, reaches the network or writes
settings, and the status line says "This is a demo. Nothing is run or
changed." The core's `testing` feature counts the processes started and the
side effects made; the tests of the demo use it to prove that none were.

A demo started with `--demo` alone, without `--show` and without
`--screenshot`, also plays an update and a fetch of forks instead of refusing
them. `Session::start` gives it a player (`Held::playing`), which tells the
core that it listens (`Repos::held_player`). What the core would have started
it hands over instead (`Repos::take_held_wish`, and `Repos::take_held_cancel`
for a Cancel). `demo_play.rs` turns that into a script of the core's own job
messages (`Repos::hold_job`, `Repos::hold_forks_job`,
`Repos::held_job_event`, `Repos::end_held_job`), each step due on a clock the
session passes in, and changes the made-up rows in memory as each repository is
done (`demo::updated`, `Repos::hold_forks`). The run's titles and its ending
sentences are the core's own functions; the script's timing is in `theme.rs`
(`PLAY_STEP`, `PLAY_BURST`, `PLAY_BURST_FORKS`, `PLAY_SECOND`). Nothing in it
starts a process, reads a folder or reaches the network. Whether a demo plays
does not depend on `--no-motion`.

Glass panes and frosted panes are made differently. A glass pane is baked: it
is drawn once into a picture and kept until something it depends on changes.
A frosted pane has no picture of its own. For each wallpaper the baker draws
one sheet, the whole window blurred and tinted, and a frosted pane shows the
part of the sheet under it. That is why the table's panel can scroll without a
bake.

To make a picture of the window, give it a file name. This opens the window
off screen for a moment and then ends:

```
cargo run -p devassist-gui -- --screenshot window.png --dark --backdrop night
```

A picture run reads your repositories as they are on disk: it does not fetch
them, does not pull the watched ones and writes no settings, so the picture
shows what the last fetch found. Add `--demo` for a picture that does not
depend on your repositories at all.

A release build on Windows has no console, so the shell does not wait for it
to end. To take a picture with the release executable and wait for it, start
it with `Start-Process -Wait` in PowerShell:

```
Start-Process -Wait target\release\devassist-gui.exe -ArgumentList '--demo','--screenshot','window.png'
```

### Motion

Every movement of the window goes through `crates/devassist-gui/src/motion.rs`
(`flag`, `flag_from`, `value`, `value_from`), which reads one switch,
`motion::on`. `App::new` sets it from `Launch::motion()`: off with
`--no-motion` and in every `--screenshot` run. With it off, a movement is at its
end in its first frame and asks for no frame; with it on it asks for the next
frame only until it has arrived, so an idle window asks for none. There is no
setting and the system's "reduce motion" is not read.

The times and sizes are constants in `theme.rs`:

| Constant | What it is |
|---|---|
| `MOTION_TINT` | A control's tint following the pointer (hover, chosen, ticked) |
| `MOTION_PRESS` | A control sinking when pressed and coming back |
| `MOTION_OPEN`, `MENU_OPEN_SCALE`, `DIALOG_OPEN_SCALE` | A menu or dialog springing open from this share of its size |
| `OPEN_OVERSHOOT`, `DIALOG_OVERSHOOT` | The tension of a menu's and of a dialog's spring (`motion::spring`): both peak at a scale of about 1.02 |
| `OPEN_FADE_SHARE` | The share of `MOTION_OPEN` after which the pane is solid; a menu's lines take the whole time |
| `MOTION_CLOSE`, `MENU_CLOSE_SCALE`, `DIALOG_CLOSE_SCALE` | A menu or dialog shrinking towards this share of its size as it fades out |
| `MOTION_PAGE`, `PAGE_SLIDE` | Two pages swapping (the forks and the table sideways, the sidebar's pages up and down): each slides this far over the whole time, eased out |
| `PAGE_OUT_SHARE`, `PAGE_IN_FROM`, `PAGE_IN_UNTIL` | The share of `MOTION_PAGE` over which the page that goes fades out, and the shares between which the page that comes fades in (both fades linear), so each is seen sliding most of its way |
| `MOTION_GLIDE`, `GLIDE_REACH` | A mark gliding to another place, and how far from its place a row that glides after a fold starts, at most |
| `MOTION_ARRIVE`, `ARRIVE_SLIDE` | What a part brings fading in and sliding this far |
| `PRESSED_STRENGTH`, `PRESS_SINK` | How much stronger a pressed tint is, and how far the content sinks |
| `SUBMENU_INTENT`, `SUBMENU_GRACE` | The rest that opens the side menu, and how long it stays open while the pointer goes to it |

The side menu's rest and aim are behaviour, not motion: they work with motion
off too (`menu::steer`, `overlay::aiming`).

One rule for whoever changes the window: a glass pane's baked rect never
changes for an animation. It is the final one from the first frame; a menu or a
dialog that opens is painted from that bake with an opacity and a scale, and
every hit rect is the final one. Hiding the sidebar, a dialog
growing or the forks screen replacing the table change their glass in one step,
and only what is drawn on it fades in or slides. The tests count the bakes with
motion on and off and require the same number.

How the overlay moves (`overlay.rs`): each menu, side menu and dialog is a
`Part`, drawn at its final places and then faded and scaled as its `Shown` says
(`Shown::at`: the spring, about the part's anchor). The anchor is
`menu_origin` for a menu, `side_origin` for a side menu, and `dialog_origin`
for a dialog: the press of the primary button that opened it, in its pass or
the one before (`opened_by`), or its middle. A part that is no longer drawn
leaves its last picture as a `Ghost` (`fade_out`): paint only, on its own layer,
shrinking about the same anchor (`Shown::closing`). How the pages swap
(`swap.rs`): with motion on, `Pages::draw` keeps the page's last picture
(`widgets::arriving_in`, no pane in it); when the table and the forks change
places, that picture becomes the page's ghost, paint only, cut to the page's
area (the top row's actions, the toolbar and the panel), sliding away
(`swap::leaving`) while the new page comes (`swap::coming`). The pages of the
sidebar swap the same way, up and down (`Way::Down`, `Way::Up`): which way
follows the order of `Page::ALL`, which a test ties to the sidebar's rows.

At rest the window asks for no frame, with five exceptions that are timed:
Home asks for one frame when "Fetched N minutes ago." next says something
else (once a minute, once an hour after the first hour; none before any
fetch); a page that shows a run's loader (Home, the Queue page) asks for the
loader's frames (`SPINNER_FRAME`) while something runs; the Last update page
asks for one frame a second (`LAST_CLOCK_STEP`) while its run goes on, for the
run's time; a backdrop that follows the time of day asks for one frame when
the hour changes; and a download of a newer version asks for frames
(`TICK_BUSY`) while its numbers change. Settings, Go to a tool and Help ask
for none while they are open and nothing changes; the text caret does not
blink, so a field that has the keyboard asks for none either.

A frame that bakes glass is slow, so the time of what starts in it starts in
the next frame (`baker::baked_now`): a part's opening (`opening_time`), a ghost
left behind in that frame, and a swap. Each waits for that one frame at most,
so a window that bakes again and again still moves.

In tests motion is off. Every test context is made by `widgets::tests::context()`
or `widgets::tests::bare()`, which turn it off (a test checks that no other
`Context::default()` is made), and the drivers' `restart` keeps the switch as
the test set it. A test of a movement asks for `widgets::tests::moving()`: a
context with motion on, run frame by frame on a clock the test moves by hand.

## Checks

These are what CI runs. All three must pass before a pull request is merged.

```
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

About the tests:

- They are unit tests inside the source files (`#[cfg(test)] mod tests`).
- Several build throwaway repositories with real `git` under the system's
  temporary folder and remove them again.
- Screen tests draw the interface into an in-memory terminal and check the
  text, so no real terminal is needed.
- No test starts the window on your real settings. The window's tests use the
  demo, or the core's `testing` helpers on temporary folders, and a picture of
  the window is taken with `--demo`.
- No test talks to GitHub, opens a browser or touches the clipboard. The one
  exception is marked `#[ignore]` and only runs when asked for: it downloads
  the latest release and checks it against its checksum.

  ```
  cargo test --workspace -- --ignored live_download
  ```

The glass has tests of its own:

- The shader's tests need a GPU adapter. Without one they skip themselves.
  Set `DEVASSIST_REQUIRE_GPU=1` to make a missing adapter a failure instead.
- The glass compares its pictures with the ones kept in
  `crates/devassist-glass/golden/`. After a change that should alter them,
  run the tests once with `DEVASSIST_BLESS=1` to keep the new pictures, and
  look at what changed before you commit.
- The kept glass pictures were drawn on a real GPU. On a software adapter,
  which is what wgpu takes on a machine without a GPU (WARP on the Windows
  runners of CI), the glass pictures are still drawn and checked for their
  size and for not being frosted, but not compared with the kept ones; the
  test says so on its output. The frosted pictures are always compared.
- The contrast tests of `devassist-gui` measure the window's text over the
  frosted panes everywhere, and over the glass only on a real GPU. On a
  software adapter they skip the glass and say so on their output, because a
  pane can take longer there than the shader waits. With
  `DEVASSIST_REQUIRE_GPU=1` they measure the glass on a software adapter too.
  The dialogs' sweep draws 117 shots, each on its page (Home, the Queue page
  and the Last update page among them, and Settings, Go to a tool and Help).
  Thirteen ignored tests measure one part's shots alone, through the sweep's
  own code, and print each place's lowest contrast, 5th percentile and median:
  `the_home_shots…`, `the_queue_shots…`, `the_last_update_shots…`,
  `the_played_progress_shots…`, `the_progress_shots…` (every shot of the
  progress dialog), `the_settings_frame…`, `the_appearance_shots…`,
  `the_github_shots…`, `the_updating_shots…`, `the_devassist_shots…` (with
  the news of a newer version in the status bar),
  `the_palette_and_homes_field…` and `the_help…`. Run one after a change to
  that part:

  ```
  cargo test -p devassist-gui --release -- --ignored --nocapture the_home_shots
  ```

  The loader and the bars of Home and the Queue page are not measured: the
  module has no probe for a page's graphics.
- One test in `devassist-gui` measures how long a bake of the glass takes. It
  is marked `#[ignore]`, so it only runs when asked for:

  ```
  cargo test -p devassist-gui --release -- --ignored --nocapture measure_a_glass_bake
  ```

## Measuring the window

Two tools measure how long the window takes to draw a frame. Neither runs in
CI.

The headless benchmark is a set of ignored tests named `perf_…` in
`crates/devassist-gui/src/perf.rs`. They draw the window's pages and dialogs
as the app does, with motion on and on a clock moved by hand, through scenarios
such as the table at rest, hovered, scrolled, sorted, folded and filtered, a
menu or a dialog opening and closing, the swap to the forks and back, and a
played update, each with the demo's 12 repositories and with 200 and 2,000
made-up ones. `perf_home`, `perf_queue` and `perf_last_update` draw the three
newer pages at rest, with a run, with 200 tasks waiting, and scrolled.
`perf_settings_appearance` draws Settings on Appearance at rest and with the
pointer over its tiles, and times one change of the theme, of the backdrop
(also the first change to a backdrop the window has not shown yet) and of the
blur: the frames of the click, the frame that bakes the new look, and the
frames after it. `perf_palette` draws Go to a tool at rest, with a row
hovered, while you type in it and with the arrows; `perf_help` draws Help at
rest, with its Close hovered and its list scrolled by a key. Neither of the
last two should ever bake. Each scenario prints a row: how many frames, and the median,
95th percentile and worst of their CPU work in microseconds (the session's
tick, the egui pass with any bake, and the tessellation), and the bakes apart.
`perf_bake` times the window's first frame and one pane's bake by size,
`perf_parts` the table's list alone, and `perf_stores` prints what the window
keeps as it is used. Run them in release, one at a time:

```
cargo test --release -p devassist-gui perf_ -- --ignored --nocapture --test-threads 1
```

They install a GPU device of their own, so the glass is baked by its shader
as in the window; without an adapter it is drawn frosted, and the head of
each table says which.

The frame log measures the real window. `--bench FILE` is a hidden option,
taken only with `--demo` alone (not with `--show` or `--screenshot`). The demo
then plays a fixed script of made-up input: the pointer over rows, the row's
menu by a right click, the Remove dialog, the forks and back, the wheel, a
filter typed and cleared, a played update until it ends, and then Home, the
Queue page and back to Repositories by their rows in the sidebar, so the page
swaps are measured too (so `--bench` with `--no-sidebar` is refused). It
writes a
summary (median, 95th percentile and worst of each frame's update, of
eframe's own measure of the whole frame, and of the time between frames;
frames over 8.3 ms and 16.7 ms; the bakes; the time from the process's start
to the end of the first frame) and one line a frame to `FILE`, then closes.

```
cargo build --release -p devassist-gui
target\release\devassist-gui.exe --demo --bench frames.txt
```

On Windows a release build has no console; start it with
`Start-Process -Wait` to wait for it (see "To take a picture" above).

## Installers

`installer\build.ps1` builds both programs, the window and the terminal app,
with

```
cargo build --release --locked -p devassist -p devassist-gui
```

and then both installers. It writes these five files to `target\installer`:

| File | Made with |
|---|---|
| `devassist-<version>-x64.msi` | [WiX Toolset](https://wixtoolset.org/) 4 or 5, from `installer\devassist.wxs`; both programs |
| `devassist-<version>-setup.exe` | [Inno Setup](https://jrsoftware.org/isinfo.php) 6.3 or newer, from `installer\devassist.iss`; both programs |
| `devassist-<version>-x64.exe` | A copy of `target\release\devassist.exe`, the terminal app; its self-update downloads this |
| `devassist-gui-<version>-win64.exe` | A copy of `target\release\devassist-gui.exe`, the window; its self-update downloads this |
| `SHA256SUMS.txt` | The SHA-256 of the files above |

```
dotnet tool install --global wix --version 5.0.2
winget install JRSoftware.InnoSetup
powershell -ExecutionPolicy Bypass -File installer\build.ps1
```

The version comes from `Cargo.toml`. With `-SkipBuild` the script uses the two
executables already in `target\release`. It stops if either one is missing.
An installer whose tool is missing is skipped, and the script says how to get
the tool and exits with 1.

`installer\check.ps1` checks what `build.ps1` wrote. The release workflow runs
it before it publishes anything. It only reads: it never runs an installer or
a program. It exits with 0 when all is well. Otherwise it prints one
`check: ...` line for each problem and exits with 1. It checks that:

- the folder holds exactly the five files, none empty;
- `SHA256SUMS.txt` has LF line endings and the right hash for each of the
  other four files;
- the two plain programs are byte for byte the files in `target\release`;
- the MSI installs both programs, its shortcut "DevAssist" opens the window
  and "DevAssist Terminal" the terminal app, its `UpgradeCode` and version
  are right, and its `Environment` table has exactly one row: the install
  folder added to the end of the system PATH (`=-*PATH` =
  `[~];[INSTALLFOLDER]`), taken off again on uninstall;
- the MSI's `RemoveFile` table deletes exactly self-update's leftovers (below)
  from the install folder on uninstall, and nothing else;
- `devassist.iss` has the fixed `AppId`, both programs, the same two Start
  menu entries, `CloseApplications=yes`, an `[UninstallDelete]` for exactly
  self-update's leftovers in `{app}` and nothing else, and the icon.

Self-update's leftovers are six name patterns:

- `devassist.exe.old*` and `devassist-gui.exe.old*`: a replaced program
  (`.old` to `.old9`) that was still running;
- `devassist.exe.*.new` and `devassist-gui.exe.*.new`: an unfinished download
  (`<exe>.<pid>.new`);
- `devassist.exe.new` and `devassist-gui.exe.new`: the same from older
  versions.

They go with the uninstall, or the install folder would stay behind. Nothing
wider is deleted, because the wizard lets the user pick a folder that may
hold other files.

```
powershell -ExecutionPolicy Bypass -File installer\check.ps1
```

Its parameters are all optional:

| Parameter | Default |
|---|---|
| `-Version` | The version in `Cargo.toml` |
| `-Folder` | `target\installer` |
| `-Release` | `target\release`, where the plain programs are compared from |
| `-Script` | `installer\devassist.iss` |

WiX 5.0.2 is named on purpose: from version 6 on, the WiX project asks
organisations for a maintenance fee.

Two identifiers in the installer files must never change, because they are how
Windows recognises a newer version of the same program: the `UpgradeCode` in
`devassist.wxs` and the `AppId` in `devassist.iss`.

### The icon

DevAssist's icon was drawn in Quill (`docs/design/devassist-gui.quill`, board
"App icon", frame "icon-final"). Its files are in the repository:

| File | What it is |
|---|---|
| `installer/icon/devassist-<size>.png` | The icon at 16, 24, 32, 48, 64, 128, 256 and 1024 pixels, each drawn for its size |
| `installer/devassist.ico` | The Windows icon file, with the sizes 16, 24, 32, 48, 64 and 256 |
| `installer/icon/make-ico.py` | Packs the PNGs into the `.ico`, without scaling them. Python standard library only |

After changing a picture, make the `.ico` again:

```
python installer/icon/make-ico.py installer/devassist.ico installer/icon/devassist-16.png installer/icon/devassist-24.png installer/icon/devassist-32.png installer/icon/devassist-48.png installer/icon/devassist-64.png installer/icon/devassist-256.png
```

The setup wizard's own `.exe` and the MSI's entry in Programs and Features
use the `.ico`. The wizard's entry in Programs and Features shows the icon
inside `devassist-gui.exe`.

Each program carries the icon inside its `.exe`. A build script puts it
there: `build.rs` in the root package and in `crates/devassist-gui`. It uses
the build dependency `winresource` (`=0.1.34`, without its default features,
under `[target.'cfg(windows)'.build-dependencies]`). Only a build on Windows
for Windows runs it. A build for another system, or a Windows `.exe` built on
another system, has no icon in the file.

The build script also writes the names Windows shows in the Task Manager and
in the file's Properties:

| | ProductName | FileDescription |
|---|---|---|
| `devassist-gui.exe` (the window) | DevAssist | DevAssist |
| `devassist.exe` (the terminal app) | DevAssist | DevAssist Terminal |

The file version is the version in `Cargo.toml`. The script runs the Windows
SDK's `rc.exe`. If that fails, the build fails.

The window also shows the 256 pixel picture
(`installer/icon/devassist-256.png`, built into the program) in its title bar,
on its taskbar button and in Alt+Tab. Windows scales it down there.

## Project layout

The repository is a Cargo workspace of four packages. The root package is the
terminal app: keys and drawing. `crates/devassist-core` holds the logic that
does not depend on the terminal, so that another interface can use it too. It
must not depend on `ratatui` or `crossterm`; CI checks this. The other two
packages make the window: `crates/devassist-glass` is the glass material and
`crates/devassist-gui` is the window itself.

### The terminal app (`src/`)

| File | What is in it |
|---|---|
| `src/main.rs` | Start-up: the command line, then the shell |
| `src/shell/mod.rs` | The main loop, the `Feature` trait every tool implements, what is on screen (home or a tool), and which keys and clicks are the shell's |
| `src/shell/home.rs` | The welcome screen: the logo and a card for every tool |
| `src/shell/tools.rs` | The palette: Home and every tool in a searchable list |
| `src/shell/keys.rs` | Matching a key press against a key name such as `ctrl-p` from the settings |
| `src/shell/chrome.rs` | The top line: where you are and a note |
| `src/shell/select.rs` | Selecting text with the mouse and copying it |
| `src/shell/help.rs` | The help dialog |
| `src/shell/updater.rs` | The version dialog: its keys and drawing, on top of the core's `update::Updater` |
| `src/shell/terminal.rs` | Putting the terminal into full-screen mode and back |
| `src/features/repos/app.rs` | The repository overview: the keys, around the state in the core |
| `src/features/repos/ui.rs` | Drawing: the overview and every dialog |
| `src/features/repos/settings.rs` | The settings dialog's keys |
| `src/features/repos/mod.rs` | The tool's link to the shell, its help text, and `--doctor` |
| `src/features/docker/state.rs` | The Docker tool's keys, around the state in the core |
| `src/features/docker/view.rs` | Drawing: the four lists and the dialogs |
| `src/features/docker/mod.rs` | The tool's link to the shell, its help text, and its `--doctor` line |
| `src/atoms/ui/` | Building blocks for the screen: text fields, lists, menus, tabs, dialogs, the log view, the folder prompt, text selection |

The terminal app reaches the core through re-exports, so `crate::atoms::sys`,
`crate::features::repos::gitops` and `crate::shell::config` still work.

### The core (`crates/devassist-core/src/`)

| File | What is in it |
|---|---|
| `config.rs` | The settings file and the command line |
| `update.rs` | Looking for a newer release and installing it: which file of a release each program takes (`devassist-<version>-x64.exe` for the terminal app, `devassist-gui-<version>-win64.exe` for the window), the plan that replaces the running program and the other one beside it, the swap, and the clean-up of what an update left |
| `update/state.rs` | What is known about a newer version (`UpdateState`), the work that looks and installs on threads (`Updater`), and what each state says; both programs draw it |
| `places.rs` | How the palette narrows its list as you type (names first, then the words), for both programs |
| `keys.rs` | Reading a key name such as `ctrl-p` from the settings |
| `edit.rs` | Editing one line of text |
| `list.rs` | Moving through a list and keeping the chosen row on screen |
| `prompt.rs` | The folder prompt's text and its Tab completion |
| `sys/` | The system: running programs and streaming their output, HTTP, clipboard, paths |
| `task/` | Background work: the job model, worker threads |
| `repos/state.rs` | The repository overview's state and everything it does |
| `repos/form.rs` | The settings dialog's form and what it turns into |
| `repos/gitops.rs` | Everything that runs `git`: status, fetch, update, clone, remove |
| `repos/forks.rs` | What the overview of forks says: the states, the dates, the counts and the sentence that sums them up, and the lines of a fork's menu |
| `repos/forklines.rs` | The lines a fetch of forks writes about how far it is, and the facts read back out of them |
| `repos/github.rs` | The GitHub API: listing repositories, the sign-in token |
| `repos/gitprogress.rs` | Reading git's progress output |
| `docker/state.rs` | The Docker tool's state and everything it does |
| `docker/model.rs` | Containers, projects, images and volumes, read from Docker's JSON |
| `docker/cli.rs` | Every `docker` command the tool runs |
| `docker/actions.rs` | What each action runs, and what a confirmation lists |
| `docker/logbuf.rs` | A log's lines and the reader's place in them |
| `tests/` | Tests that drive each tool's state without a terminal |

The core has a Cargo feature, `testing`, for helpers that other crates' tests
use. The root package turns it on as a dev-dependency.

What the window's Home, Queue and Last update pages say is the core's, in
`repos/state.rs`, and the window writes none of `Repos`'s fields:
`tool_summary`, `home_words` (the headline, the Repositories card's state and
`fetched_words`), `fetched_words_change` (when those words next change),
`running_at` and `running_len` (what runs and what waits: the run, or the work
without a job as `RunState::Working`, then the waiting tasks), `waiting_count`,
`with_queued` ("· 3 queued"), and the sentences `NOTHING_UPDATED`, `WAITS` and
`NOTHING_RUNS`. `running`, `home_headline` and `home_state` are the whole of
`running_at` and parts of `home_words`, kept as named functions for the tests.
`hold_fetched` and `hold_waiting` give a held session (the demo) a fetch time
and a waiting task; a live session ignores them.

### The glass (`crates/devassist-glass/`)

| File | What is in it |
|---|---|
| `SOURCE.md` | Which files are copied from Quill, another project of the same author, and what was changed in them |
| `src/material.rs`, `raster.rs`, `shader.rs`, `gpu.rs`, `glass.frag` | The glass material, its shader and the GPU device, copied from Quill |
| `src/color.rs`, `sync.rs` | The two small pieces of Quill's code the others need |
| `src/pane.rs` | Draws one rounded pane over a backdrop, as glass or frosted |
| `golden/` | The kept pictures the tests compare with |

### The window (`crates/devassist-gui/`)

| File | What is in it |
|---|---|
| `src/main.rs` | Start-up: the command line, the settings, then the window |
| `src/launch.rs` | The command line, the look the window opens in, and whether things move |
| `src/theme.rs` | Every colour, radius, size and duration. The pages' sizes are the design's numbers, as `HOME_*`, `QUEUE_*` and `LAST_*`. Two colours are for the shown task's row of a run in the dark theme only, on the selection's fill: `DANGER_SELECTED_DARK` ("failed", so it holds its contrast) and `PROGRESS_SELECTED_DARK` (a finished task's bar) |
| `src/motion.rs` | How things move: the one switch and the movements that read it |
| `src/assets.rs` | The built-in fonts, icon font and backdrops, and the window's icon (`window_icon`, from `installer/icon/devassist-256.png`) |
| `src/baker.rs` | Makes the glass panes as pictures and keeps them |
| `src/shell.rs` | The frame: sidebar (with the settings' title in its top row, and Go to a tool, Settings and Help at its foot), panel and status bar (with the news of a newer version at its right end). `shell::layout` is the one place that gives every rectangle. While a screen of a page is open (the forks), the sidebar button's place holds the round button back, and `shell::draw` says when it was pressed. Also what the newer pages share: `Command` (what a page's presses ask, done by `app::apply`), `run_asked` (`l` and a click on the status bar), `frosted_panel`, the Queue's badge, and `Page::key` (the names `--page` takes) |
| `src/home_screen.rs` | Home: the welcome, the two tool cards, "Running now", and the "Go to a tool" field in its top row |
| `src/queue_screen.rs` | The Queue page: what runs and what waits, the run's tasks under it, scrolled by the wheel and the keys; also the head ("Running now", "Cancel all") and the rows Home draws |
| `src/last_screen.rs` | The Last update page: the last run, its tasks and the picked task's output |
| `src/frost.rs` | Draws a frosted pane from the baker's sheet |
| `src/session.rs` | What the window has loaded: the repositories, a settings file that could not be read, or the demo's |
| `src/demo.rs` | The twelve repositories of `--demo` |
| `src/demo_play.rs` | What the demo plays: an update and a fetch of forks, as scripts of the core's own job messages |
| `src/repos_view.rs` | What each row of the table says, decided from the core's state |
| `src/columns.rs` | Where the table's columns sit for a row of any width |
| `src/table.rs` | Draws the table and says what was clicked |
| `src/widgets.rs` | The small pieces the screens are drawn with: checkbox, cut-off text, capsule of actions, text field, the folder field with its suggestions (`folder_field`), the plain button (`plain`, `plain_off`), the loader (`spinner`), and what Settings is drawn with: the switch (`switch`), the chip with its "x" (`chip`), the choice of segments (`choice`) and the round button (`round_button`) |
| `src/repos_screen.rs` | The Repositories screen: its toolbar, its keys and what it shows when there is no table |
| `src/forks_screen.rs` | The forks of one repository, a screen of the Repositories page that takes the table's place while the core has an overview of forks open: its top row, toolbar, columns, keys and status bar |
| `src/overlay.rs` | What every menu and dialog shares: the shield, the scrim, the pane's glass, the buttons and how Tab walks them, and how they spring open and shrink shut |
| `src/swap.rs` | How two pages swap as a pair (the table and the forks sideways, the sidebar's pages up and down, `Way::Down`, `Way::Up`): the ghost of the page that goes, and how each page is painted during the swap |
| `src/menu.rs` | The row's menu: its lines, in the core's words and keys, the side menu of Migrate (its pane is placed by `overlay.rs`) and when it opens and closes, and the small menu of a fork |
| `src/dialogs/mod.rs` | The bridge from the core's mode to the overlay, and the parts the dialogs share |
| `src/dialogs/progress.rs` | The progress of a run, and the count and pause of a fetch of forks; also the parts the Last update and Queue pages draw with: `tasks`, `task_row`, `output`, `header_line`, and `ListIds` (the names one list keeps its state under, so a page and the dialog over it keep theirs apart) |
| `src/dialogs/remove.rs` | The question before repositories are forgotten or deleted |
| `src/dialogs/group.rs` | Moving repositories into a group, and renaming a group |
| `src/dialogs/add.rs` | Add: the search, the found repositories, the folder to clone into |
| `src/dialogs/folder.rs` | The folder question: Import, and Move with its rows of what moves |
| `src/dialogs/push.rs` | Push to another service: the address and what a push does |
| `src/dialogs/testing.rs` | A test-only module: the dialogs' tests share its window, held run and temporary checkouts |
| `src/panels/mod.rs` | The window's own dialogs, which open also when the settings file has a mistake: which one is open, the keys that open them (`,`, `?`, the palette key), and the bridge to the overlay, beside the dialogs' own. It also keeps the window's updater |
| `src/panels/settings.rs` | Settings: its frame, the column of categories, "Open the settings file", and the mistake of a broken settings file with "Read it again" |
| `src/panels/rows.rs` | What the categories share: a setting's row (its title, its words and its control), the sentence under a control, and how a category scrolls when it does not fit |
| `src/panels/appearance.rs` | Settings, Appearance: the theme and backdrop tiles, the time of day, the blur |
| `src/panels/github.rs` | Settings, GitHub: who is signed in, the accounts and pinned repositories as chips, how clones are fetched, the pull requests |
| `src/panels/updating.rs` | Settings, Updating: the minutes between pulls of the watched repositories |
| `src/panels/devassist.rs` | Settings, DevAssist: the version card, the look for a newer version at start, the title, the settings file |
| `src/panels/version.rs` | The version card, and the window's updater: when it looks, what its buttons do, the restart into a new version |
| `src/panels/palette.rs` | Go to a tool: the places, the field, the rows, and the palette key |
| `src/panels/help.rs` | Help: the dialog that lists the window's keys |
| `src/panels/tests.rs`, `help_tests.rs`, `palette_tests.rs` | The tests of the window's own dialogs |
| `src/keys.rs` | Help's lists of keys, gathered from the screens: each screen keeps its own list (`KEYS`) beside the code that handles those keys, and the tests in `src/keys/tests.rs` check the two match |
| `src/app.rs` | The window and its drawing loop |
| `src/screenshot.rs` | `--screenshot`: saves a picture of the window |
| `src/contrast.rs` | A test-only module that checks every text's contrast on all six backdrops |
| `src/picture.rs` | A test-only module that paints what egui draws into a picture on the CPU, for `contrast.rs` and the table's tests |
| `assets/` | The shipped fonts, icon font and backdrops, with a `README.md` on where each comes from |

An overlay is opened only through `overlay::open`, which keeps the key or click
that opened it from acting in it. A control on an overlay asks
`overlay::fresh_click`, never `clicked` alone. The dialogs follow the core's
mode through the bridge in `dialogs/mod.rs`: the core decides when one is open,
and the window opens and closes the overlay to match. The window's own dialogs
(Settings, Go to a tool, Help) follow `panels::Panels` through the bridge in
`panels/mod.rs` the same way. Settings changes a setting only through one of
the core's setters on `Repos` (such as `set_theme` or `add_owner`), each of
which writes that one setting through the same merge as every save; the
window never writes the settings file itself.

### Elsewhere

| File | What is in it |
|---|---|
| `installer/build.ps1` | Builds both programs and the five release files |
| `installer/check.ps1` | Checks the five files before they are published |
| `installer/devassist.wxs`, `devassist.iss` | The MSI and the setup wizard |
| `installer/devassist.ico`, `installer/icon/` | DevAssist's icon, and the PNGs and `make-ico.py` it is made from |
| `build.rs`, `crates/devassist-gui/build.rs` | Put the icon into each program's `.exe` (Windows only) |
| `.github/workflows/` | CI and the release build |

A tool is a feature in the code. It is built from atoms and never imports
another feature. Its state lives in the core; the feature in `src/` adds the
keys and the drawing. An atom names no feature type. The shell knows the tools
only through the `Feature` trait; `main.rs` hands them to it. The designs
are in `docs/superpowers/specs/`.

### Adding a tool

1. Put the tool's state in `crates/devassist-core/src/<name>/`.
2. Make `src/features/<name>/` with a struct that implements
   `shell::Feature`, wrapping that state.
3. Add it to the list in `main.rs`.

That is the whole registration. From the trait the shell makes the tool's
card on the welcome screen (`name`, `about`, `status`), its line in the
palette, its place in the top line and its page in the help dialog
(`help`). The shell also gives every tool text selection and the version
dialog. The tool draws into the area it is given, below the top line, and
reports `modal()` while a text field or one of its dialogs has the
keyboard, so the palette key and `?` stay out of its way.

The Docker tool has one test that talks to a real engine. It only touches
containers, an image tag and a volume it creates, named `devassist-test-*`:

```
cargo test --workspace -- --ignored live_docker
```

## Other systems

The code has branches for Linux and macOS (opening folders, file permissions,
the settings location), and nothing in it is Windows-only by design. But
releases, CI and day-to-day use are on Windows, so treat other systems as
untested. Reports and fixes are welcome.
