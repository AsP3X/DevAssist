# Changelog

What changed in each version of DevAssist. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow
[semantic versioning](https://semver.org/).

## [Unreleased]

### Added

- **The window can add repositories.** `a`, or **Add repository** in the top
  row, opens a dialog that searches your accounts on GitHub, lists another
  account for `owner/` or a pasted link, ticks several repositories and clones
  them into a folder. A repository that is ticked and then hidden by a changed
  search is still cloned, and the dialog names it. **Retry** asks GitHub
  again after an error.
- **The window can import clones you already have.** `i`, or **Import** in
  the top row, adds the GitHub clones in a folder, and the folder itself, to
  the list. Nothing on disk is changed.
- The folder fields of the window's dialogs show the folders that match what
  you type, under the field: `↓` and `↑` choose one, `Enter` takes it and
  `Esc` closes them. There is no `Tab` completion and no folder picker.
- **The window can move repositories to another folder.** The dialog lists
  where each one goes, says "is there already" or "cannot move there" for the
  ones that will not move, and counts only the ones that will. Cancelling
  never loses the original: it is deleted only after its copy is complete.
- **The window can push a repository to another Git service.** The dialog
  asks for the address and lists what goes over and what does not.
- **Migrate** is in the window's row menu, with **Move to another folder…**
  and **Push to another service…** in a side menu.
- `devassist-gui --demo --show` also opens `migrate`, `add`, `add-folder`,
  `import`, `move` and `push`.
- **The window shows the forks of a repository.** `f`, or **Show the forks** in
  the row's menu, opens a screen that takes the table's place, with each fork's
  branches, pull requests, commits ahead of the original, newest commit and
  state. It has a filter, the segments **All** and **With changes**, three
  sorts, buttons that open a fork's folder or its page on GitHub, and a status
  bar that sums the forks up and says when they were fetched. `Esc`,
  `Backspace` and the round back button go back; `q` and `←` do not.
- **The window fetches the forks.** **Fetch the forks** on that screen, and
  **Clone the forks** or **Update the forks** and **Update the forks of all
  repositories** in the row's menu, run a fetch whose progress dialog counts
  the forks ("24 of 38 forks, 8 at a time") and says why it pauses and for how
  long. **Update all forks** in the top row does the same as the last line.
- `devassist-gui --demo --show` also opens `forks` and `forks-fetching`.
- **The window's controls move.** A control's tint, a pressed control, the
  highlight of the table and of the forks, the chosen segment and the
  sidebar's chosen page, the ahead and behind bars, the progress bar and the
  status notice change smoothly instead of at once. Menus and dialogs spring
  open from what opened them (a dialog from the button or line you clicked)
  and shrink back as they close. The forks screen and the table swap as a
  pair: one slides out as the other slides in, the top row's actions with
  them. What a part brings fades in and slides into place: the sidebar, a
  folder field's suggestions, a fetch's pause line and the rows of an unfolded
  group, and the rows below a fold glide. The glass panes themselves never
  move, and a movement that starts in a frame that made new glass starts after
  it.
  `--no-motion` draws every change at its end at once; a `--screenshot` run
  never moves. There is no setting for it, and the system's "reduce motion"
  setting is not read.
- **A right click on a repository's row opens its menu.** It stands with its
  corner at the pointer and does what the row's "…" does, with the same rule
  for ticked rows. With a menu open, a right click on another row moves it
  there and one anywhere else closes it. A group's header, the table's head and
  the empty space open none.
- **A right click on a fork opens a small menu** with **Open the folder** (for
  a fork that has a folder) and **Open on GitHub** (for one still on GitHub).
  No key opens it, and the terminal app has none.
- **Migrate's side menu opens when the pointer rests on its line**, as well as
  on a click, `Enter` or `→`.
- **The demo plays an update and a fetch of forks.** `devassist-gui --demo`
  plays **Update**, **Update all**, **Fetch the forks**, the menu's line that
  clones or updates the forks (for one repository; with several ticked it says
  the demo's notice) and **Update all forks** as pretend runs: the progress
  dialog moves, in an update of three or more repositories of which at least
  two have something new the second of those fails with a made-up reason, the
  fetch of the forks of `api` pauses once and goes on, and
  each row's counts change as it is done. Cancel, Hide and a queued second run
  work as on a real run. Nothing is run, read or written, and no network is
  reached. With `--show` or `--screenshot` nothing plays.
- **The window has a Home page.** It says how your clones stand ("2 of your 12
  clones are behind"), when they were last fetched, and what is running and
  waiting, with a card that opens Repositories.
- **The window has a Queue page.** It lists what runs, with the running run's
  tasks under it, and what waits; a click on the run or a task opens its
  progress dialog there. **Cancel all**, on Home and on the Queue page, stops
  the running task and drops what waits, as Cancel in the progress dialog
  does.
- Work that has no progress dialog (the fetch at start, a refresh, a deletion
  from disk, the automatic pull) is listed first on Home and the Queue page,
  in the words the status line said when it began, so a task queued behind it
  is seen to wait for it and Cancel all is offered for it.
- **The window has a Last update page.** It shows the last run (the one that
  goes on, or the last that ended), its tasks and the output of the one you
  pick. It is kept in memory only.
- `devassist-gui --page NAME` opens the window on a page (`home`,
  `repositories`, `queue`, `last-update`); `--demo --show` also
  opens `running` and `progress-hidden`.
- **The window has Settings.** **Settings** at the sidebar's foot, or `,`,
  opens it, with four categories. Each change is saved at once; there is no
  Save button. **Appearance** has the theme (Light, Dark, System), six
  backdrops and the blur, and the window changes its look while it runs.
  **GitHub** shows who DevAssist is signed in to GitHub as, and through what,
  and has the accounts and pinned repositories (chips with an "x" and a "+"),
  how clones are fetched, and saving pull requests. **Updating** has the
  minutes between pulls of the watched repositories. **DevAssist** has the
  version card, the look for a newer version at start, the title, and the
  settings file. A field that holds a mistake shows why under it and saves
  nothing. With a settings file that has a mistake, Settings shows it, with
  **Open the settings file** and **Read it again**.
- **The backdrop can follow the time of day** (`backdrop = time`), by the
  computer's local hour: sunrise from 5, midday from 10, golden hour from 16,
  blue hour from 19 and night from 22. In Settings it is the switch **Change
  with the time of day**; on the command line, `--backdrop time`.
- **The title shows in the window**: in the sidebar's top row and in the
  window's title bar.
- **Go to a tool in the window.** The palette key (`Ctrl-P` unless
  `palette_key` says otherwise), **Go to a tool** at the sidebar's foot, or the
  field in Home's top row opens a list of the pages, the four categories of
  Settings, Help and Version. Typing narrows it; `Enter` goes there.
- **Help in the window.** `?`, or **Help** at the sidebar's foot, opens
  "Keys": the keys that work everywhere, then those of the page you are on,
  then the other pages'.
- **The window looks for a newer version** at start, quietly, as the terminal
  app does; `--no-update-check` skips it. A newer version shows at the right
  end of the status bar, and a click on it opens the version card. The card
  can look again, install the new version, open the release page, and
  **Restart now** into the new version once it is installed.
- `devassist-gui --demo --show` also opens `settings`, `settings-github`,
  `settings-updating`, `settings-devassist`, `settings-broken`,
  `version-available`, `version-installing`, `version-installed`,
  `version-failed`, `palette` and `help`.
- **The window is in the downloads.** The setup wizard and the MSI install
  both programs, the window and the terminal app. A release also offers the
  window on its own, as `devassist-gui-<version>-win64.exe`. A copy that
  updates itself from 0.7.0 or older keeps only the terminal app and its old
  Start menu entry. Run the setup wizard or the MSI of this version once to
  get the window and both entries.
- **DevAssist has its own icon.** The installers, both programs and the
  window's title bar show it.
- Task Manager and a file's Properties name the programs "DevAssist" (the
  window) and "DevAssist Terminal" (the terminal app), not just their file
  names.

### Changed

- The window's progress dialog opens over the page you are on; it no longer
  brings the Repositories page.
- The progress dialog says how many tasks are queued after its run ("· 3
  queued"), and a run that failed or was cancelled with tasks waiting has
  **Close and start the next**. A task that waits shows an empty track.
- The Queue's row in the sidebar counts the running task (or the work without
  a dialog) and each task that waits, not the run's own task rows.
- `l` and a click on the status bar bring a hidden run back on every page of
  the window. With no run, `l` says "Nothing has been updated or cloned yet."
  on every page, as it did on Repositories.
- Pages chosen in the sidebar slide in as a pair, from below or from above.
- In the dark theme, on the shown task's row of a run, "failed" and a finished
  task's bar are lighter, so they can be read on the selection. "failed" is
  now nearly white there.

- The window is faster. A menu or dialog opens without the short stall it
  had while its glass was made (about a tenth of the time now), the window's
  first picture comes sooner, and with many repositories (hundreds or
  thousands) the list no longer slows every frame down: a frame of 2,000
  repositories takes about a millisecond of work instead of about fifty.
- **Show the forks** is in the row's menu only when the menu is for one
  repository whose forks are cloned, in the window and the terminal app. Its
  key `f` does nothing in a menu without it; `f` on the list still says why.
- A push to another service to a local folder needs the folder's full path,
  and the folder cannot be the repository itself or inside it. This holds in
  the terminal app too.
- After a cancelled push the status line says that what was already sent stays
  on the other service and that the address was not kept.
- A move onto another drive whose old folder cannot be deleted completely no
  longer ends as "Moved": it ends with a fault that names the folder left
  behind, and its progress dialog stays open until it is closed. A partial
  copy that cannot be removed after a cancelled or failed copy is named the
  same way. The settings follow the copy, which is complete. This holds in the
  terminal app too.
- A push to another service refuses the repository itself however its folder
  is written: with `.` or `..` in it, as a `file://` address, as `\\?\C:\…`,
  or through a link or a junction. A `file://` address must name a folder that
  exists, as a path does.
- Moving and copying onto another drive keeps a symbolic link as a link on
  Linux and macOS, and refuses a pipe or a socket instead of waiting on it.
- **A move takes a repository's forks folder along.** `<name>-fork` beside the
  repository moves with it, the same way (a rename, or a copy and then a
  delete onto another drive), and its fork folders are repaired with
  `git worktree repair` so they work at the new place. Before, it stayed
  behind and the moved repository's forks read as not cloned. Only a forks
  folder DevAssist made goes along (its configuration names whose forks it
  holds); another folder of that name, or one that is a repository on the
  list, stays untouched. When its configuration cannot be read, something is
  at the new place already, another repository of the same move goes there,
  or its move fails or is cancelled, the forks folder stays where it was,
  whole, the repository's move still stands, and the run ends with a fault
  that names it. This holds in the terminal app too. The window's Move dialog
  says in its line that the forks go along, and notes a forks folder that
  cannot follow, and why.
- The forks of a repository count as cloned only when the folder beside it is
  a forks folder DevAssist made, in the menu, for `f` and for "Update the
  forks of all repositories". Before, any folder called `<name>-fork` with a
  `.git` folder counted.
- A fetch of the forks first repairs the fork folders of a forks folder that
  was moved, instead of leaving them out. A repair that fails is a line in the
  progress dialog, nothing is pruned then, and the fetch goes on.
- A read of the forks that fails takes the forks it listed before away, so
  none of them can be opened or acted on: the overview says "The forks could
  not be read. r tries again." with Git's words, in the terminal app as in the
  window, whose status bar says the error too.
- An overview of the forks that is open while its repository moves follows
  it: after the move it reads the forks at the new place, and **Read again**
  works there.
- The window's fetch dialog keeps the last count of a fetch of forks once it
  has ended, also when the dialog was hidden while it ran: shown again, it no
  longer loses the count or shows an old one.
- A right click in a text field of the window does nothing: the field keeps its
  focus, its caret and its selection. Before, it took the focus and moved the
  caret.
- While Migrate's side menu is open, the pointer moving to it over the other
  lines of the menu no longer closes it, and none of those lines is
  highlighted on the way. It closes when the pointer stops coming nearer for a
  moment or goes to another line away from it.
- The demo no longer refuses an update or a fetch of forks: it plays them (see
  Added). Everything else in it still says "This is a demo. Nothing is run or
  changed."
- On Windows, an update from the terminal app also replaces the window
  (`devassist-gui.exe`) when it lies in the same folder and the release
  carries it, and the window's update replaces the terminal app beside it the
  same way. Each file is checked against the release's checksums before any
  is put in place; if one cannot be put in place, the others are put back.
- An update moves the old program aside under the first free name (`.old`,
  `.old1`, …), so an old copy that still runs does not block it, and each
  download has a name of its own. What an update leaves behind is cleared
  away at the next start; another program's old copy only while that
  program's own file is there.
- The Title hint in the terminal app's settings dialog says "Shown in the top
  left. Empty uses DevAssist." It said that an empty title uses the folder's
  name.
- A settings file with `backdrop = time` is refused by a DevAssist older than
  this version.
- After the setup wizard or the MSI, "DevAssist" in the Start menu opens the
  window. The terminal app is "DevAssist Terminal". `devassist` in a terminal
  is still the terminal app.

### Fixed

- Output scrolled back no longer leaves empty rows: not when its box grows (a
  taller terminal), not when the task goes on printing past the 500 lines that
  are kept, and not when a run ends and shows another task (its first
  failure), which now shows from its newest line. In the window and in the
  terminal app.

## [0.7.0] - 2026-11-26

The forks of a repository can be cloned, shown and updated, a repository can
be moved to another folder or pushed to another service with its pull
requests, and the overview shows pull requests and paths.

### Added

- A window is on its way: `devassist-gui`. It shows your repositories: groups,
  branch, changes, pull requests and how far each is behind and ahead. It can
  filter, sort, fold and refresh. It can update, watch, open, group and remove
  the repositories on the list, from the keys, the row's "…" menu and the
  selection bar; Add, Import, the forks, Migrate and Settings are still in the
  terminal app. Repositories set to watch are still pulled when their
  interval is over, as in the terminal app. It is not part of the downloads.
- `devassist-gui --demo --show progress|remove|group|menu` opens a menu or a
  dialog at start. The demo holds all work: nothing is run or written.
- The settings file knows `theme`, `backdrop` and `blur`, for the coming window.
- **The forks of a repository can be cloned.** **Clone the forks** (`n`) in
  the actions menu fetches every fork of a repository on GitHub, and the forks
  of those, into a folder beside the checkout: `api-fork` for `api`. Every
  fork that has commits of its own gets a folder with its files in there,
  named after its owner, such as `api-fork\bob`. Behind them is one
  repository with each fork as a remote, so the shared history is stored
  once. Every fork comes with all its branches, as `bob/<branch>`, and its
  pull requests, as `refs/pull/bob/<number>/head`. Choosing it again brings
  in new forks and commits. When GitHub's request limit is reached or a fetch
  times out, the run pauses, counts down in the progress dialog and goes on
  by itself.
- **All cloned forks can be updated at once.** **Update all cloned forks**
  (`a`) in the actions menu brings every `-fork` folder up to date, whatever
  is selected. A fork that GitHub reports as not pushed to since it was last
  fetched is skipped, and the rest are fetched eight at a time, so an update
  of hundreds of forks takes about as long as listing them. A fork that
  GitHub lists but no longer has is left out of later updates, and what was
  fetched from it stays.
- **The forks of a repository have an overview of their own.** `f` on a
  repository, or **Show the forks** in the actions menu, lists the forks that
  were cloned: owner and name, branches, pull requests, commits ahead of the
  original, the date of the newest commit, and whether the fork has changes
  and a folder or is gone from GitHub. It sorts, filters, opens a fork's
  folder or its page on GitHub and fetches the forks. `Esc` goes back to the
  repositories.
- **The overview shows where each repository is on disk.** A `path` column
  holds the folder of the checkout, in full where the window has the room:
  the other columns are now only as wide as their longest entry. A path that
  still does not fit is shortened in the middle, keeping the drive and the
  last folders: `C:\…\work\api`.
- **A move onto another drive shows its progress.** The dialog counts the
  files and shows how many are copied, with a percentage, and says when it
  deletes the old folder.
- **A repository can be moved to another folder.** The actions menu has a
  submenu **Migrate** (`t`) with the line **Move to another folder…** (`f`).
  It moves the highlighted or ticked repositories into the folder you name,
  also onto another drive, and keeps them on the list with their group,
  automatic pull and saved pull requests.
- **A repository can be pushed to another service.** **Push to another
  service…** (`s`) in the Migrate submenu asks for the address of an empty
  repository on GitLab, Codeberg or any other Git host and pushes every
  branch and tag there, without forcing anything. The repository keeps
  GitHub as its origin, and the address is kept as a remote named after the
  host, so the copy can be brought up to date again.
- **The forks of one repository can be updated from the menu.** The line
  **Clone the forks** (`n`) reads **Update the forks** once the forks of the
  highlighted or ticked repositories are cloned. It always did that when
  chosen again, but nothing said so. **Update all cloned forks** (`a`) is now
  **Update the forks of all repositories**.
- **Pushing to another service takes every pull request and the newest
  branches along.** It fetches from GitHub first, so branches and pull
  requests that were not fetched yet are not left behind, and pushes each
  pull request as a branch `pull/<number>`. Before, only the branches and
  tags the checkout had already fetched went over, and no pull request.
- **The overview has a column for pull requests.** `pulls` shows how many
  pull requests a repository has on GitHub by state, such as `○2 ✓14 ✕3`:
  open in green, merged in purple, closed without a merge in red. The line
  under the list spells the highlighted row out. The numbers come with one
  request for all repositories at start and on `r`, and need a sign-in.
- **The column marks pull requests that wait to be fetched.** After the
  states, `+2` says two pull requests are new and `~1` that one saved pull
  request got other commits, both in yellow. Every fetch looks at the remote
  for that without downloading anything, and **Fetch the pull requests** in
  the actions menu brings them and clears the mark.
- **The pull requests of a repository can be fetched from the actions menu.**
  The menu on a repository has a line **Fetch the pull requests**, with the
  key `p`. It saves the pull requests of the highlighted or ticked
  repositories right away, new ones and ones that got more commits, and
  reports how many there were. It works whether **Pull requests** is on in
  the settings or not, and like every fetch it removes nothing.

### Changed

- The minimum Rust version to build DevAssist is now 1.99.
- Saving keeps what was changed in the settings file since DevAssist read it,
  by another DevAssist or by hand, and writes only what you changed. Options
  given at start, such as `--title` or `--repo`, are no longer written to the
  file.
- Internal: the logic is a crate of its own, `devassist-core`, as the base for
  a window.
- A settings file that is a link (to a dotfiles folder, say) stays a link
  when DevAssist saves: the file it points to is written. A link into a folder
  DevAssist may not write to now makes the save fail, where before the link
  was replaced by a file.

## [0.6.0] - 2026-11-24

Watched repositories pull themselves on a timer, and pull requests can be
saved in the clone.

### Added

- **A repository can be pulled automatically.** `w` in the overview watches
  the selection: a watched repository is updated on a timer while DevAssist
  runs, the same way `u` updates it, so your own commits are never touched.
  It runs without a dialog and reports on the status line. The interval is
  5 minutes and can be changed in the settings, or with `watch_interval` in
  the settings file.
- **Pull requests can be saved in the clone.** With **Pull requests** switched
  on in the settings, every fetch also brings the commits of all pull
  requests, open, merged and closed, as `refs/pull/<number>/head`. They stay
  apart from the branches and are never removed again, so they are still
  there when a branch, a fork or the pull request itself is gone. Off by
  default; `pull_requests = on` in the settings file.

## [0.5.2] - 2026-11-16

An update no longer leaves behind a branch the remote deleted and made again.

### Fixed

- **An update follows a branch the remote deleted and made again.** A bot's
  branch that was merged, deleted and opened again on a newer base stayed
  "ahead 1, behind 1028" for good: deleting the branch on the remote also
  removes what an update used to tell a rewritten branch from one with
  commits of your own. An update now also looks at the local branch's own
  history, and moves a branch that was only ever set from its remote. A
  branch with commits of your own is still left alone.

## [0.5.1] - 2026-11-13

An update no longer leaves a force-pushed branch behind.

### Fixed

- **An update follows a branch that was force-pushed on the remote.** A
  local branch nobody committed to stayed "ahead 1, behind 20" for good
  after a bot rebased its pull request, because an update only
  fast-forwards. It now moves such a branch to the rewritten one. A branch
  with commits of your own is still left alone.

## [0.5.0] - 2026-11-12

A welcome screen, and one way to go between tools: the palette.

### Added

- **A welcome screen.** DevAssist starts on it: the name in large letters
  and a card for every tool, with what the tool is for and how things stand.
  Arrows and `Enter`, or a click, open a tool.
- **The palette lists Home and every tool with what it is for.** Typing
  narrows it by name or by description, so "containers" finds Docker.
  Typing a letter on the welcome screen opens it.
- Two settings: `palette_key` chooses the key that opens the palette, and
  `start` makes DevAssist open a tool directly instead of the welcome
  screen.

### Changed

- **The palette is the one way to go from tool to tool.** The number keys
  `1` and `2` and the clickable list of tools in the top line are gone; the
  number keys now belong to the tool on screen.
- The top line says where you are, as `DevAssist › Docker`. A click on
  `DevAssist` goes to the welcome screen.
- DevAssist no longer starts in the repository overview. Set `start = repos`
  to have that back.

## [0.4.0] - 2026-11-12

DevAssist gets a second tool: Docker.

### Added

- **A Docker tool.** Press `2`, or click Docker in the new top line. It
  lists containers (grouped by Compose project), Compose projects, images
  and volumes on four tabs, and follows Docker by itself when something
  changes.
  - `s` starts and stops, `R` restarts, `l` opens the logs and follows
    them, `Enter` shows the actions for the selection.
  - `d` removes and `p` prunes, both behind a dialog that lists by name
    what will go. Running containers and images in use stay unless you
    press `f` or click the second button, which Enter never does; a
    volume in use always stays. Taking a Compose project down keeps its
    volumes unless you tick the box.
  - It needs the `docker` command. If Docker is missing or stopped, the
    tool says so and the rest of DevAssist works as before. Nothing runs
    `docker` until you open the tool.
- **A top line with the tools.** `1` and `2` switch between Repos and
  Docker, a click on a name does too, and `Ctrl-P` opens a list of tools
  that narrows as you type.
- `--doctor` prints a line about Docker.

### Changed

- The screen has one more line at the top, so the smallest terminal
  DevAssist draws on is now 48 by 13.
- The note about a newer version, "release to copy" and "Copied to the
  clipboard" moved from the repository overview to the right end of the
  top line, where every tool shows them.
- Help (`?`) lists the keys of the tool on screen, then the keys that work
  everywhere. Help, the version dialog (`v`) and copying text by dragging
  work the same in both tools.

## [0.3.6] - 2026-11-12

A maintenance release that finishes preparing the code for new features.

### Changed

- Reorganised the internals: the program now runs its repository overview
  as one feature inside a shell that can hold more. Nothing changes in how
  the app looks or behaves.

### Fixed

- When the app cannot start, a window opened from the Start menu or by a
  double click now stays open until you press Enter, so the error can be
  read. Before, the window closed at once.

## [0.3.5] - 2026-11-12

A maintenance release that continues preparing the code for new features.

### Changed

- In the group dialog, Ctrl-W deletes the last word, as it does in the other
  text fields. Ctrl-Shift-U and Ctrl-Shift-W now work wherever Ctrl-U and
  Ctrl-W do.
- Reorganised the internals further: text fields, lists, the actions menu
  and the folder dialog are now shared building blocks. Apart from the keys
  above, nothing changes in how the app looks or behaves.

## [0.3.4] - 2026-11-12

Fixes a settings file that stopped the app from starting, and continues
preparing the code for new features.

### Changed

- Reorganised the internals further: dialog frames, buttons, progress bars
  and text fitting are now shared building blocks. Nothing changes in how
  the app looks or behaves.

### Fixed

- Folding the repositories that are in no group no longer stops the app from
  starting. It wrote a line to the settings file that the app then refused
  to read ("collapsed needs a value"). Settings files that already have
  that line are read again.

## [0.3.3] - 2026-11-12

A maintenance release that continues preparing the code for new features.

### Changed

- Reorganised the internals further: progress tracking and background work
  are now shared building blocks that no longer assume git. Nothing changes
  in how the app looks or behaves.

## [0.3.2] - 2026-11-12

A maintenance release that prepares the code for new features.

### Changed

- Reorganised the internals: running programs, HTTP requests, the clipboard
  and path handling are now shared building blocks. Nothing changes in how
  the app looks or behaves.

## [0.3.1] - 2026-11-12

A maintenance release. It is also the first version that an installed 0.3.0
can update itself to.

### Changed

- Updated the libraries for HTTP (ureq 3), the terminal (ratatui 0.30) and
  hashing (sha2 0.11). Nothing changes in how the app looks or behaves.
- A self-update download that stops moving for 30 seconds is ended with a
  message, instead of waiting indefinitely.

## [0.3.0] - 2026-11-12

The app is now called DevAssist, and it no longer manages one folder: it keeps
a list of clones that can be anywhere on disk.

### Added

- Clones can be anywhere. Adding a repository asks for the folder to clone
  into, with Tab completion, and remembers it for next time.
- Import (`i`) adds clones you already have, from any folder.
- Groups: sort repositories into named groups that fold (`m`, `Enter`, `←` `→`).
- An actions menu on `Enter`: update, open the folder, open on GitHub, move to
  a group, copy the path, remove.
- `Space` selects several repositories, in the overview and in Add. Update,
  remove, open and move-to-group act on the selection.
- The sync column shows commits on remote branches that have no local branch,
  such as `3 new on dev`.
- Search any account or repository in Add; clones you already have stay
  visible, greyed out.
- A progress dialog for updates and clones, with a row and output per
  repository.
- A queue: actions started while another runs wait and run in order.
- Remove can forget a repository without deleting its folder.
- A first-run setup and a settings dialog (`c`) for the accounts to list.
- Self-update: DevAssist looks for a newer version at start-up and installs it
  in place (`v`).
- Installers: an MSI and a setup wizard.

### Changed

- The app was renamed from artcraft-repos to DevAssist. The command is now
  `devassist`.
- Settings moved to `%APPDATA%\DevAssist\devassist.toml`. Settings from the old
  name and location are taken over on the first start.
- Update fetches once, fast-forwards every local branch, and creates local
  branches for new remote ones, instead of pulling the checked-out branch only.
- A fresh clone gets local branches for its other remote branches.
- Clone progress covers the whole transfer, including resolving deltas.
- DevAssist fetches in the background at start-up, so the sync column is
  current without pressing `r`.
- The default heading is `DevAssist` instead of following the account name.
- `--root` is now `--import` and adds that folder's clones to the list. The
  old name still works.

### Fixed

- Local branches that were never pushed now count as ahead.

## [0.2.0] - 2026-10-21

The first version, as artcraft-repos: a terminal app that adds, updates and
removes GitHub clones in one folder.

[Unreleased]: https://github.com/AsP3X/DevAssist/compare/v0.7.0...HEAD
[0.7.0]: https://github.com/AsP3X/DevAssist/compare/v0.6.0...v0.7.0
[0.6.0]: https://github.com/AsP3X/DevAssist/compare/v0.5.2...v0.6.0
[0.5.2]: https://github.com/AsP3X/DevAssist/compare/v0.5.1...v0.5.2
[0.5.1]: https://github.com/AsP3X/DevAssist/compare/v0.5.0...v0.5.1
[0.5.0]: https://github.com/AsP3X/DevAssist/compare/v0.4.0...v0.5.0
[0.4.0]: https://github.com/AsP3X/DevAssist/compare/v0.3.6...v0.4.0
[0.3.6]: https://github.com/AsP3X/DevAssist/compare/v0.3.5...v0.3.6
[0.3.5]: https://github.com/AsP3X/DevAssist/compare/v0.3.4...v0.3.5
[0.3.4]: https://github.com/AsP3X/DevAssist/compare/v0.3.3...v0.3.4
[0.3.3]: https://github.com/AsP3X/DevAssist/compare/v0.3.2...v0.3.3
[0.3.2]: https://github.com/AsP3X/DevAssist/compare/v0.3.1...v0.3.2
[0.3.1]: https://github.com/AsP3X/DevAssist/compare/v0.3.0...v0.3.1
[0.3.0]: https://github.com/AsP3X/DevAssist/releases/tag/v0.3.0
