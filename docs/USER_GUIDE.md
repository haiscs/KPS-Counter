# KPS Counter — user guide

**English** · [Español](USER_GUIDE.es.md)

A **keys-per-second (KPS)** counter for Windows 10/11 x64, made for osu!, osu!mania, Geometry Dash
and rhythm games. A single portable `KPS-Counter.exe` of ~2.3 MB, with nothing to install.

This guide explains how to use it. For how it works inside, see
[ARCHITECTURE.md](ARCHITECTURE.md) (design), [PERFORMANCE.md](PERFORMANCE.md) (measurements) and
[TESTING.md](TESTING.md) (tests). What changed in each version is in
[CHANGELOG.md](../CHANGELOG.md).

## Contents

- [Features](#features)
- [Using it](#using-it) · [Menu](#menu) · [Settings](#settings) · [Mouse](#mouse) · [Arranging entries](#arranging-entries-drag-and-drop)
  · [Tapping test](#tapping-test) · [On the overlay](#on-the-overlay) · [Record alert and reset shortcut](#record-alert-and-reset-shortcut)
  · [Images and video](#images-and-video) · [Automatic profile switch](#automatic-profile-switch)
  · [OBS](#obs-browser-source) · [History and charts](#history-and-charts) · [Updates](#updates)
  · [Tabs](#tabs) · [Several instances](#several-instances) · [Window](#window)
  · [Options](#options) · [Language](#language) · [Command line](#command-line)
- [Profiles and memory](#profiles-and-memory)
- [Privacy and security](#privacy-and-security) · [Known limitations](#known-limitations)

## Features

- Total and per-entry KPS over an **exact 1 s sliding window**, total presses and records;
  optional figure with 1, 2 or 3 decimals, recalculated at 1000 Hz.
- Global capture with **Raw Input** (works with the game in the foreground), with no hooks and
  no injection. Ignores Windows auto-repeat and recovers "stuck" keys after losing focus.
- **Keyboard and mouse**: any key, buttons MB1–MB5 and the wheel in its four directions.
- **JSON profiles** with their own preferences and **historical memory** (presses per entry,
  dated record, sessions, usage time), with atomic writes and recovery.
- **Grid with fixed positions**: drag and drop, gaps kept, rows or columns.
- **Tabs** with their own statistics, and **several instances** at once, each with its profile.
- Overlay: always on top, borderless, transparent background, opacity, click-through, compact
  mode, colors, adjustable size and a global shortcut to hide/show it (`Ctrl+Shift+K`).
- **Tapping test** with average and max KPS, BPM, consistency (ms or osu!-style UR) and its own
  history.
- On the overlay: **live KPS graph**, **hold time** of the last press, **left/right hand
  balance** and a **heatmap** that colors the numbers by speed.
- **Record alert** (flash and/or your own sound), optional **shortcut to reset the session**,
  **themes**.
- **Images and video**: background and per-key images (PNG, JPG, animated GIF, MP4).
- **Automatic profile switch** by the program in the foreground, **OBS output** (Browser Source),
  **history window** with charts and **CSV export**.
- Start with Windows hidden, configurable autosave, **updates from GitHub** (optional) and an
  English or Spanish interface.
- Portable: everything is saved in `presets\` next to the `.exe`.

## Using it

1. Run `KPS-Counter.exe` (no installation or administrator rights needed).
2. Choose how to start in the **profile selector** (it appears every time it starts):
   - **A · New Config**: creates a new profile with the name you type (keys Z and X, statistics
     at zero).
   - **B · Latest Config**: opens the last profile used, with its preferences and all its memory.
   - **C · Custom Config**: every profile in the folder, with a search box (partial match, not
     case-sensitive) and, for each one, all-time presses, KPS record, number of entries and date
     last used. Double-click or *Open selected* to open it. The list notices new or modified
     files on its own.
3. **Right-click** the window or the "K" icon in the tray to open the [menu](#menu).
4. Drag the window from anywhere (in *Arrange* mode, from outside the entries). When borderless,
   resize it from the edges.
5. With *Ignore mouse clicks* on, the window doesn't receive the mouse: use the tray icon to turn
   it off. In *Arrange* mode it is turned off temporarily.

### Menu

| Item | Contents |
|---|---|
| **Profile: …** · *Change profile…* · *Rename profile…* · *Open another instance* | Saves the current profile and goes back to the selector; renames the profile (its images are renamed too; the file keeps its name); opens another instance with its own selector. |
| *Hide* / *Show* | Same as the global shortcut. |
| **Entries** | *Add key…* (press the key; Esc cancels), *Add mouse button* (MB1–MB5), *Add mouse wheel* (up, down, left, right), *Overall settings…*: a window with the full list of entries (`KEY: Z`, `MOUSE: MB4`…) to add, *Change key…*, move to another tab, *Remove* or *Reset entries (Z, X)…*. It's also in *Open Settings… › This profile*. |
| **Tabs** | *New tab…*, open, *Rename…*, *Move left / right*, *Delete…*. |
| **Layout** | *Arrange by dragging*, *Full spacing* / *1/2 spacing* / *1/4 spacing*, *Rows* / *Columns*, *All on one line*, *One per line*. |
| **Statistics** | Summary of the historical memory; *History and charts…* (see [History and charts](#history-and-charts)); *Reset session* (keeps the history); *Clear historical memory…* (with confirmation and a backup copy). |
| *Tapping test…* / *Close the tapping test* | Starts a [tapping test](#tapping-test), or cancels the one in progress. |
| *Open Settings…* | Opens the [Settings](#settings) window. |
| *Exit* | Saves and closes. |

### Settings

*Menu › Open Settings…* opens a window with every preference. Changes apply immediately.

| Page | Contents |
|---|---|
| **This profile** (saved in the profile) | Window: compact, borderless, always on top, transparent background, ignore mouse clicks, opacity. Statistics: independent per tab or shared; record and total (default) or this session only; decimals (1, 2 or 3) with the measured rates. Autosave (only when closing and changing / at a fixed interval / after every press) and its interval. Hide/show shortcut (*Change…*, then press the new shortcut). Number of entries and *Overall settings…* (the entries window). *Reset this profile's preferences…* (keeps the statistics). |
| **Features** (saved in the profile) | Tapping test: BPM factor (with the 1/2 … 1/8 snaps), BPM decimals, consistency in ms, UR or both. On the overlay: live graph and its length (10–30 s), hold time, hand balance and *Hand of each key…*. Heatmap: per-key numbers, big number, transition speed (7–15 fps) and *Colors and levels…*. |
| **Extras** (saved in the profile) | Record alert (flash, sound, *Sound file…*, *Play*). Shortcut to reset the session (*Change…*, *Remove*). Program for the automatic profile switch. Background image and per-key images. |
| **Colors** (saved in the profile) | Background, text and accent, each in RGB (0–255) and HEX (`#RRGGBB` or `#RGB`); typing in one updates the other and the window at once. *Default* restores each color. *Theme* + *Apply theme* sets the three colors and the heatmap colors at once (Default, Midnight, Forest, Sunset, Monochrome, Light); everything stays editable. |
| **General** (`settings.json`, for every profile) | *Language / Idioma*, *Start with Windows (hidden)*, *Always hide*, Minimize and Close buttons (see [Window](#window) and [Options](#options)), [updates](#updates). For every profile: automatic profile switch, OBS output and its port, universal image. |

### Tapping test

*Menu › Tapping test…* asks for the length in seconds (1–300; 10 by default). Every key of the
profile counts.

1. A 3-second countdown, then **GO!**. The time starts with your **first press**, so you don't
   lose the beginning.
2. While it runs, the overlay shows the time left, the presses and the current KPS.
3. At the end it shows the **average KPS**, the **max KPS** (best 1 s window), **BPM**
   (`KPS × factor`), the presses and the **consistency**: the standard deviation of the time
   between presses in ms, and/or the *unstable rate* (that deviation × 10, as in osu!).
4. The result is **saved in the profile's history** (`memory.taps`, last 1000 tests). Click the
   result to close it.

Right-click › *Close the tapping test* cancels it at any moment (nothing is saved). The factor
(15 by default = 1/4 notes, 16th streams) and its decimals are set in *Settings › Features*.

### On the overlay

All off by default, in *Settings › Features*:

- **Live KPS graph**: a line with the total KPS of the last 10–30 s, sampled 10 times per second,
  in the header next to the big number.
- **Hold time**: each cell shows how long its last press was held (in ms or s), useful for long
  notes.
- **Hand balance**: the status bar shows `L xx % · R yy %` of the presses of the session. By
  default each row is split in two halves (left half → left hand) and mouse buttons count as the
  right hand; *Hand of each key…* sets any key to Left or Right.
- **Heatmap**: the per-key numbers and/or the big number change color with the live KPS. The
  colors blend smoothly between levels (2–8 levels, each with its KPS and its color; *Colors and
  levels…*). The transition is redrawn 7–15 times per second while the heatmap is on (a little
  extra CPU); it never paints over images: it tints the numbers.

### Record alert and reset shortcut

- **When the record is beaten** (*Settings › Extras*): a **flash** (an accent-colored frame for
  0.7 s) and/or a **sound**. The sound is always **your own file**, `.wav` or `.ogg` (Ogg Vorbis,
  decoded by KPS Counter itself; up to about a minute). *Play* tests it. It compares with the
  record the profile had when it was opened, at most once every 1.5 s; a profile with no record
  yet doesn't alert.
- **Shortcut to reset the session** (optional, none by default): a global shortcut like the
  hide/show one (with Ctrl, Alt, Shift or Win) that does *Statistics › Reset session*. It can't be
  the same as the hide/show shortcut. While you're assigning a shortcut, neither shortcut acts.

### Images and video

*Settings › Extras › Image or video*: PNG, JPG, animated GIF or MP4.

- **Background image**: fills the window behind everything. **Image of each key**: fills that
  key's cell (*Choose the image of each key…*). A pressed key is highlighted with the accent
  color; the heatmap tints the numbers on top.
- The chosen file is **copied** to `presets\assets-for-presets\<profile>-Assets\` with a fixed
  name (`preset-<profile>.<ext>` for the background, `preset-<profile>-<key>.<ext>` for keys). The
  original can be moved or deleted afterwards. Renaming the profile renames the folder and the
  files.
- **Universal image** (*General*, for every profile): `presets\assets-for-presets\_Universal-Assets\universal.<ext>`,
  used as the background of any profile that has *Background image* on but no image of its own.
- GIFs play with their own frame times. **MP4** is decoded with Windows' Media Foundation and
  loops, without sound; choosing one warns that a video is decoded continuously and uses more GPU
  and CPU (PNG is better for a still image). Images over 1920 px per side (video: 1280 px) are
  scaled down when loaded; files up to 512 MB are accepted.
- With images, *Transparent background* keeps working: the key color is only applied where
  there's no image.

### Automatic profile switch

1. In each profile, *Settings › Extras › Program for this profile*: the executable name (for
   example `osu!.exe`; a full path also works, only the name is kept).
2. Turn on *Settings › General › Switch profile automatically by the program in the
   foreground*.

Every second, KPS Counter looks at the program in the foreground. When the same program stays
in front for two checks and another profile of the folder has it, that profile opens (saving the
current one). When you leave that program, it goes back to the previous profile. Nothing changes
while a KPS Counter window or dialog is in front, while a tapping test runs, or if that profile
is open in another instance.

### OBS (Browser Source)

*Settings › General › OBS output*: KPS Counter serves an exact copy of the overlay on
`http://127.0.0.1:7317/` (port 1024–65535, 7317 by default). In OBS add a **Browser** source with
that address and the window's size. The page shows `/frame.png`, refreshed up to ~30 times per
second, with a transparent background if *Transparent background* is on.

- It only listens on `127.0.0.1` (not reachable from other computers), only answers `GET`, and
  rejects requests whose `Host` isn't local.
- It keeps updating while the window is hidden or minimized (since 2.1.1), including decimals,
  graph, heatmap, GIFs and videos.

### History and charts

*Menu › Statistics › History and charts…* opens a window with three charts:

- **Record progression (per session)**: the best record reached up to each session (last 1000
  sessions).
- **Presses per day**: bars with the presses of each day (local time).
- **Tapping tests**: average KPS (accent) and max KPS (grey) of each test.

*Export CSV* saves `Sessions…` (start, end, duration, presses, max KPS), `Totals per key…`
(entry, label, presses) or `Tapping…` (every test with its results). The files are UTF-8 with a
BOM and dates in UTC, so Excel and LibreOffice open them directly.

### Updates

The first time KPS Counter starts with a window, it asks how to get new versions. The answer can
be changed later in *Settings › General › Updates*:

| Option | Behavior |
|---|---|
| Off (never ask) | It never connects. |
| Off (ask when there is a new version) | When it starts, it checks; if there's a newer version it asks before downloading anything. |
| On (download, ask before applying) | It downloads the new version and asks before replacing the program. |
| Always (download, apply and restart) | It downloads, replaces and restarts by itself (also when it starts hidden with Windows). |

- It looks at the latest release of `haiscs/KPS-Counter` on GitHub over HTTPS. With no
  connection or no new version it says nothing.
- The download is accepted only if its **SHA-256** matches the one published with the release
  and the file is a Windows program. The current version is kept as `KPS-Counter.exe.bak` next to
  the new one; the profiles aren't touched.
- If something fails, nothing is replaced (or the previous version is put back), the program
  keeps working and the details go to `update_log\log-upd-KPS-<version>` next to the `.exe`.

### Mouse

- **Buttons**: MB1 (left), MB2 (right), MB3 (middle / wheel click), MB4 and MB5 (side). They
  are identified by the physical button (they don't change if you swap the buttons in Windows).
  Press and release counts once; holding it doesn't count more; several at once count
  separately.
- **Wheel**: SCROLL UP / DOWN / LEFT / RIGHT are discrete events. It counts **one entry per
  notch** (120 units of `WHEEL_DELTA`): a high-resolution wheel that sends 8 events of 15 units
  per notch counts 1, not 8; one event with two notches counts 2. MB3 and wheel movements are
  separate entries.
- Mouse cells have a mouse icon; in menus and in the JSON they are shown as `MOUSE: …` instead of
  `KEY: …`.
- With keyboard and mouse at once, the status bar splits the activity: "Keyboard: N KPS · Mouse:
  M CPS" (presses and clicks per second). The header (KPS, record, total) is the **combined
  activity** of every entry; *Statistics* also shows the history per device.
- **Clicks and wheel movements over KPS Counter's windows aren't counted** (they are
  interaction with the counter, e.g. while arranging the entries). With *Ignore mouse clicks* on,
  clicks go through the window and do count.
- The mouse is only registered with Raw Input while the profile monitors some mouse entry (see
  [PERFORMANCE.md](PERFORMANCE.md)).

### Arranging entries (drag and drop)

Menu › *Layout* › *Arrange by dragging*. The entries get a dotted outline and the status bar says
"Arranging: drag, or stretch by an edge · Esc: finish".

- **Grid with fixed positions**: each entry keeps its row and its **column**. Gaps are kept and
  nothing is packed to the left: Num 1 can sit in column 5 even if column 4 is empty. The grid goes
  from the first column used to the last one.
- **Spacing** (*Layout* menu): *Full spacing* (default) moves and stretches entries one whole
  cell at a time; *1/2 spacing* and *1/4 spacing* let you place them half or a quarter of a cell
  apart, for example to shift a row half a key like on a real keyboard. Changing the spacing
  moves nothing: entries stay exactly where they are.
- **Stretch** an entry by dragging any of its **four edges**: left or right (width), top or
  bottom (height); the cursor changes to ↔ or ↕ over the edge. The opposite edge stays put. It
  grows or shrinks in steps of the chosen spacing (1, 1½, 1¾ cells…), from 1 cell up to 8 wide
  and 4 tall, and the new size is shown on it (`1¾ × 1`). Letters keep the same size as in a
  normal cell.
- **Drag** an entry in any direction (after a few pixels of movement; a click moves nothing). Its
  cell becomes empty, a copy follows the cursor and an **outline** marks where it would land (with
  its size):
  - an **empty** place → the entry goes there, snapped to the chosen spacing both ways: with *1/2*
    or *1/4 spacing* it can also sit half or a quarter of a cell higher or lower than its row;
  - an **occupied** cell → the two entries **swap**;
  - **left of the first column or right of the last one** (up to one cell away) → the grid grows
    on that side;
  - near the top or bottom edge of a row (left or right edge of a column), a bar from side to
    side → a **new line**, in the same column; also above the first row and below the last one;
  - over the header of another tab → the entry moves to that tab.
- **An entry in the way** moves to the **next row**, to the closest free place (or to the **next
  column** when you stretch up or down). If there's no room in any of them, a new one is created
  at the end. While you drag you see where it would go; if you go back, it returns to its place.
  No other entry moves.
- **The window and the size of the cells don't change until you release**. A row or column that
  doesn't exist yet is shown as a bar at that edge.
- **Release** to apply the change. Only then does the layout change, and it is saved once.
  Dropping far from the entry area, pressing **Esc**, **right-clicking**, hiding the window or
  switching to another window **cancels** the drag without changing anything.
- Lines left empty disappear, and so does the empty space at any side of the grid: if you stretch
  an entry past the first column and then shrink it back, the columns that were added go away.
  Gaps between entries are kept. The grid adapts to the window size. If
  a layout leaves the cells below a readable size, the window grows just enough when you drop
  (without leaving the screen).
- **Right-click** an entry: *Start a new line here* (keeps its column), *Change key…*, *Move to
  tab*, *Remove* (its cell becomes empty), *Finish arranging*. **Right-click an empty cell**:
  *Add an input in this cell…* (press the key or button and it lands right there). *Add key…* in
  the main menu places it after the last entry of the last row. **Esc** (with no drag in
  progress) finishes.
- *All on one line* and *One per line* rearrange on purpose: they put the entries one after
  another, with no gaps.
- *Rows* stacks the lines from top to bottom; *Columns* places them from left to right.
- Rearranging resets nothing: the running KPS, the record and the totals stay with each entry.
  Capture never stops during a drag.

### Tabs

- *Menu › Tabs* (or right-click a tab): **New tab…**, **Rename…**, **Move left / right**,
  **Delete…**. Click a tab to see it.
- Each entry belongs to **only one tab** of the instance: it can't be added twice (you're told
  which tab it's in). *Entries › Add key to "tab"…* adds to the visible tab.
- **Moving entries between tabs**: drag the cell onto another tab's header (*Arrange* mode) or
  pick another *Tab* in *Entries › Overall settings…*. The entry is moved (not copied) with all its presses. In the same mode,
  dragging a header reorders the tabs.
- **Deleting a tab that has entries** asks what to do: *Yes* moves them to another tab, *No*
  stops monitoring them (their counts stay in the profile's memory and come back if they are
  added again), *Cancel* does nothing. The last tab can't be deleted.
- Every tab captures at the same time, whichever one is showing. With a single tab the tab bar
  isn't shown.
- **Independent statistics per tab** (default: KPS, record, total and history of each tab) or
  **shared** (every tab shows those of the whole profile). Each press is counted only once. When
  the second tab is created, the first one inherits the record and history the profile had until
  then.

### Several instances

- *Open another instance* (or running the `.exe` again) starts another process with the same
  selector. Each instance has its own profile, tabs, statistics and window, and they all capture
  at the same time (each one only its own entries), with or without focus. Closing one doesn't
  affect the others.
- **A profile is never open in two instances**: each instance locks it with a named kernel mutex
  (`Local\KPSCounter-<id>`, where `<id>` is an FNV-1a hash of the file's canonical path: the
  same file through different paths gives the same lock). Creating the mutex is atomic, so two
  simultaneous openings can't both win, and Windows releases it however the process ends (there
  are no lock files that could go stale). In the selector, profiles in use show *(in use —
  unavailable)*.
- If Windows can't create the lock for any other reason, the profile **isn't opened** and the
  error code is shown: without the guarantee that nobody else has it open, two instances could
  overwrite each other's statistics.
- Only one instance can hold the global shortcut (the first one that registers it); in the
  others the menu shows it as *unavailable*. Each instance has its own tray icon.

### Window

**Always hide** (on by default): the Minimize and Close buttons (and Alt+F4, *Close window* and
clicking the taskbar button) hide the window just like the `Ctrl+Shift+K` shortcut: it leaves the
screen and the taskbar, the process keeps capturing and the profile stays in use. Show it again
with the shortcut or the tray icon. To really close it: menu › *Exit*.

**Window buttons** (only used when *Always hide* is off):

| Button | Options (default in bold) |
|---|---|
| Minimize (—) | **Minimize to the taskbar** · Hide in the background · Ask each time |
| Close (X) | **Close the application** · Hide in the background · Ask each time |

- *Hide in the background* removes the window and its taskbar button; the process keeps
  capturing. *Close the application* is the same as *Exit*: it saves and releases the profile.
- *Ask each time* shows a box with both options, *Cancel* and a *Remember my choice* check box
  that saves it as the fixed option.
- *Exit* in the menu and Windows shutting down (shutdown, sign-out) always close it.

*Always hide* and the buttons are global options (`presets\settings.json`), shared by every
profile and instance.

**Overlay mode**: with *Transparent background* and *Borderless* both on, the status bar stops
showing the per-device counters and the shortcut reminder. The capture status dot and notices
stay.

**Header**: the KPS decimals are drawn at 75 % of the size of the whole part, aligned on the
baseline; "MAX." and "TOT." have their label above the value. When resizing, things are first
rearranged (the "KPS" label goes above the decimals if it doesn't fit beside them) and only then
is everything scaled down, without distortion.

**Icon**: `icon/KPS-Icon.ico` (10 sizes, from 16 to 256 px, generated from the original
512×512 drawing `icon/KPS-Icon.png`) is embedded in the `.exe`; no file needs to sit next to it.
The process declares its own taskbar identity (`SetCurrentProcessExplicitAppUserModelID`), so the
button always shows the window's icon even if older shortcuts to the same `.exe` have a cached
icon.

### Options

All off by default.

| Option | Saved in |
|---|---|
| **Start with Windows (hidden)** | The user's Windows registry (global) |
| **Autosave**: only when closing and changing / every interval / after every press | Profile (`configuration.autosave`) |
| **KPS precision**: 1, 2 or 3 decimals | Profile (`configuration.kps_display`) |

#### Start with Windows

- Writes `"<path>\KPS-Counter.exe" --autostart` to
  `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` (value `KPS-Counter`, no administrator
  rights needed). It shows up in *Task Manager › Startup apps*.
- The menu shows the real state of the registry: on, off, or "disabled in Task Manager". If it
  was disabled there, KPS Counter **never** turns it back on by itself. Turning it off removes
  only the `KPS-Counter` values.
- With `--autostart` it opens **Latest Config** without showing any window (the tray icon and the
  shortcut remain). It never creates a profile: if there is none, or it's already open, it exits
  without doing anything. If there were no presses or changes, the file stays byte-for-byte
  identical.

#### Autosave

- **Only when closing and changing**: when something changes, every 30 s if there were presses,
  and when closing.
- **Every interval**: a number + unit (ms, s, min), stored in milliseconds; from 1 ms to
  59 min 59 s 999 ms (**3,599,999 ms**). A value out of range isn't accepted (the dialog explains
  why). It only writes if something changed.
- **After every press**: each monitored press asks for a save, in order. The capture thread only
  leaves the latest state (it never waits for the disk); a single save thread does the writing,
  so there are never two simultaneous writes of the same file, and an older state is never
  written over a newer one.
  - If the disk keeps up, **every press gets its own write**. On a normal SSD a complete write
    takes about 4 ms: up to roughly 100–200 presses per second each one is written (see
    [PERFORMANCE.md](PERFORMANCE.md)).
  - If it can't keep up, the presses that arrive during a write **are grouped into the next
    one**. Each write holds the complete totals, so no press is lost and memory doesn't grow,
    however long the burst lasts.
  - Turning it on warns that it can considerably increase disk writes and CPU usage.

#### Decimal KPS

The whole-number KPS counts the presses in the window `(t−1 s, t]`; it is exact but jumps by 1.
The decimal figure is an **estimate** of the instantaneous rate based on the real timestamps
(QueryPerformanceCounter):

```
KPS(t) = (n − 1) + head + tail
  n    = presses in (t−1 s, t]; t₀ = the last one before the window, t₁ = the oldest
         inside it, tₙ = the newest
  head = (t₁ − (t−1 s)) / (t₁ − t₀)     share of the t₀→t₁ interval that falls inside (0…1)
  tail = min(1, (t − tₙ) / ĝ)           ĝ = mean interval between presses in the window
         (tail = 1 if n = 1 or ĝ = 0)
```

- At a steady rate of *f* presses/s it gives exactly *f* (e.g. 15.3 → "15.30").
- It always stays between n − 1 and n + 1. Without new presses it **never goes up**: it falls to 0.
- It only affects the main figure: per-entry KPS, the record, the totals and the saved statistics
  stay exact whole counts.
- It's recalculated at 1000 Hz with a high-resolution timer
  (`CREATE_WAITABLE_TIMER_HIGH_RESOLUTION`, no busy-waiting) and only repainted when the figure
  changes. It stops while the window is hidden, unless the OBS output is on. The submenu shows the **measured** rates:
  calculations per second, frames drawn per second and the monitor's refresh rate.

### Language

*Menu › Open Settings… › General › Language / Idioma*: **English** (default) or **Español**. The change is immediate and is
saved in `presets\settings.json`, shared by every instance. Profile and tab names aren't
translated. The texts live in `kps-core/src/i18n_catalog.rs` (one entry per message with its
text in each language; adding a language = one more column and a variant in `Lang`).

### Command line

| Option | Effect |
|---|---|
| `--presets-dir <folder>` | Uses another profiles folder. |
| `--preset <file.json>` | Opens that profile directly, without the selector. |
| `--config <file>` | A `.json` is the same as `--preset`; an old-format `.ini` is imported as a new profile (without changing it) and opened. |
| `--autostart` | Hidden start with Latest Config (used by *Start with Windows*). |
| `--wait-pid <id>` | Waits (up to 15 s) for that process to end before starting; used when restarting after an update. |

## Profiles and memory

**Folder**: `presets\config\` next to `KPS-Counter.exe` (portable mode). If it can't write there
(e.g. in *Program Files*), it uses `%APPDATA%\KPS-Counter\presets\config\`. Global options live in
`presets\settings.json`, and the copied images in `presets\assets-for-presets\`.

**Contents of each `<name>.json`** (`schema_version` 5):

```json
{
  "schema_version": 5,
  "app": "KPS Counter",
  "name": "osu!mania",
  "created_at": "2026-12-01T18:00:00Z",
  "saved_at": "2026-12-01T19:31:05Z",
  "configuration": {
    "tabs": [ { "id": 1, "name": "Tab 1" } ],
    "active_tab": 1,
    "stats_scope": "independent",
    "inputs": [
      { "id": "key:0x002C", "device": "keyboard", "label": "Z",        "tab": 1, "line": 0, "position": 0 },
      { "id": "key:0x0039", "device": "keyboard", "label": "Space",    "tab": 1, "line": 0, "position": 4,
        "width": 6, "height": 4 },
      { "id": "mouse:MB4",  "device": "mouse",    "label": "MB4",      "tab": 1, "line": 1, "position": 2 }
    ],
    "layout": { "orientation": "rows", "spacing": "full" },
    "compact": false, "borderless": false, "always_on_top": true,
    "transparent_background": false, "click_through": false, "opacity": 100,
    "background_color": "#16181D", "text_color": "#F2F4F8", "accent_color": "#FF66AA",
    "hotkey": { "vk": 75, "mods": 6 },
    "window": { "x": 200, "y": 200, "width": 420, "height": 230 },
    "show_session_stats": false,
    "autosave": { "mode": "off", "interval_ms": 1000, "unit": "s" },
    "kps_display": { "decimals_enabled": false, "decimals": 2 },
    "features": {
      "tapping": { "seconds": 10, "bpm_factor": 15.0, "bpm_decimals": 2, "consistency": "both" },
      "live_graph": { "enabled": false, "seconds": 20 },
      "hold_time": false,
      "hands": { "show": false, "marks": [ { "input": "key:0x002C", "hand": "left" } ] },
      "heatmap": { "per_key": false, "universal": false, "fps": 10,
                   "levels": [ { "kps": 0, "color": "#F2F4F8" }, { "kps": 8, "color": "#FFD166" } ] },
      "record_alert": { "flash": false, "sound": false, "sound_file": "" },
      "reset_hotkey": null,
      "auto_switch_exe": "",
      "images": { "background": false, "cells": false }
    }
  },
  "memory": {
    "total_presses": 1500, "max_kps": 23, "max_kps_at": "2026-12-01T18:05:45Z",
    "per_key": [
      { "input": "key:0x002C", "device": "keyboard", "presses": 1200 },
      { "input": "mouse:MB4",  "device": "mouse",    "presses": 300 }
    ],
    "sessions": 3, "active_seconds": 5400,
    "first_used_at": "2026-12-01T18:00:00Z", "last_used_at": "2026-12-01T19:31:05Z",
    "history": [ { "started_at": "…", "ended_at": "…", "presses": 300, "max_kps": 19 } ],
    "tabs": [ { "id": 1, "max_kps": 23, "max_kps_at": "…", "history": [] } ],
    "taps": [ { "at": "…", "seconds": 10, "presses": 120, "avg_kps": 12.0, "max_kps": 14,
                "bpm": 180.0, "interval_sd_ms": 9.5 } ]
  }
}
```

- Dates are stored in UTC (ISO-8601) and shown in local time.
- Entry identifiers: `key:0x00SS` (scan code: the physical position; `0xE0SS` for extended
  keys), `mouse:MB1`…`MB5`, `mouse:SCROLL_UP` / `SCROLL_DOWN` / `SCROLL_LEFT` /
  `SCROLL_RIGHT`. `label` is informational only and is ignored when reading.
- `tab`, `line` and `position` fix the layout: `line` is the line within its tab and `position`
  where the entry starts within its line, in **quarters of a cell** (0, 4, 8… are whole cells;
  2 is half a cell; gaps are kept). `width` and `height` are its size in quarters (only written
  when it is stretched; 4 × 4 is one cell; up to 32 × 16) and `offset` how many quarters it starts
  below its line (only written when it isn't 0). A position that would overlap another
  entry or is beyond 64 cells is moved to the first free place of its row, with a notice when
  opening. `layout.orientation` is `rows` (lines = rows) or `columns` (lines = columns);
  `layout.spacing` is `full`, `half` or `quarter`.
- Files from earlier versions (`schema_version` 1–4, where `position` counted whole cells) are
  converted when opened and look exactly the same; a dated copy of the original is kept next to
  it (`<name>.json.schema4-…`).
- `stats_scope` is `independent` or `shared`; `autosave.mode` is `off`, `interval` or
  `per_press`.
- `per_key` also keeps entries that are no longer configured. `history` keeps the last 1000
  sessions and `taps` the last 1000 tapping tests (the totals have no limit).
- `features` holds the 2.0 options (see [Settings](#settings)); a missing or invalid value takes
  its default, like any other field.
- `presets\settings.json` (global) also holds `auto_switch`, `obs` (`enabled`, `port`),
  `universal_image` and `updates` (`never`, `ask`, `download`, `always`; missing until the first
  answer).

**Session vs. history**: opening a profile starts a new session; the history (`memory`) is kept
and keeps growing. Each profile has its own memory and its own layout. Changing the list of
entries does **not** reset the statistics (they're kept per entry).

**When it saves** (on a separate thread, never on the capture or interface thread): when the
profile opens, after every change of preferences or statistics, every 30 s if there were new
presses, when changing profile, when exiting and when Windows signs out or shuts down, plus
whatever autosave asks for. An unexpected shutdown loses at most the last 30 s (with the default
autosave).

**If saving fails**:
- A write error (e.g. a full disk) is shown in a notice. The file and its backup stay intact,
  and the next save tries again with the complete state.
- If the save thread stops unexpectedly, it restarts by itself, saves the current state again
  and tells you. If it can't be restarted, the profile is saved directly when it closes and every
  30 s, and autosave after every press is paused (you're told about that too).

**Integrity**:
- Atomic write: `<profile>.json.tmp` + `sync_all` → copy of the previous version of the file to
  `<profile>.json.bak` → rename of the temporary file over the real one.
- Field-by-field validation when loading: an invalid value is replaced by its default and you're
  told, without throwing away the rest of the file or the memory.
- Recovery: if the file is damaged or missing, the `.tmp` copy is used (if it's valid and at
  least as recent) or the `.bak`. The damaged file is kept as `<profile>.json.damaged-<date>` and
  the recovered copy becomes the main file. A damaged `.bak` copy never replaces valid data.
- A profile file over 16 MB isn't read (the largest the program writes is about 6 MB): it's
  treated like a damaged file.
- A file from a newer schema is never opened or changed (the selector shows it as "ignored",
  with the reason).
- *Clear historical memory* first saves a copy `<profile>.json.cleared-<date>`.
- *Reset preferences* and *Reset session* never clear the history.
- **Old formats**: schema 1, 2 and 3 files are read without losses (schema 1 and 2: all their
  entries in one tab; schema 3: the 2.0 options start with their defaults); before rewriting them
  an exact copy of the original is kept (`.schema1-<date>` / `.schema2-<date>` /
  `.schema3-<date>`). If the profiles folder is empty, an old
  `%APPDATA%\KPS-Counter\config.ini` is imported as the profile "Previous configuration" without
  changing it.

## Privacy and security

- It's not a keylogger: keys that aren't configured are thrown away on the capture thread after
  a table lookup; no text and no press order is stored. In memory only counters and the
  timestamps of the last second are kept.
- Profiles hold only the chosen entries, visual preferences and **aggregate statistics**: totals
  per entry, record, number and length of sessions with their dates. Never what was typed or
  when each key was pressed.
- Mouse: only the button and wheel flags are read; the cursor position and movements are
  thrown away. Raw Input receives a copy of the events: the game isn't affected.
- No telemetry, no services, no drivers. The only connection to the internet is the
  [update check](#updates) to GitHub, and only if you choose it (with *Off (never ask)* it never
  connects). The [OBS output](#obs-browser-source) is a local server on `127.0.0.1`, off by
  default. It starts automatically only if you turn that on (a normal entry, visible in *Startup
  apps*).
- Always visible: a window and/or tray icon, and a normal process in Task Manager. It doesn't
  ask for administrator rights.
- Key assignment ("Add key…") captures a single press, and only after you ask for it from the
  menu.

## Known limitations

- **Needs 64-bit Windows 10 or 11** (it uses Windows 10 DPI APIs, and the current Rust standard
  library no longer supports Windows 7/8).
- **Games running as administrator**: Windows (UIPI) doesn't pass an elevated window's input to
  a non-elevated process. Run KPS Counter as administrator too, or it won't count while the game
  has focus. "Stuck" keys recover by themselves when you come back.
- **Exclusive fullscreen**: the overlay isn't drawn over games in exclusive fullscreen (there's
  no graphics injection). Use the game's *borderless window* mode (osu! has it), another monitor
  or OBS. **Counting** works anyway.
- Secure desktop (UAC, Ctrl+Alt+Del, lock screen): no input is received while it's active.
- **Mouse buttons 6 and up (MB6+)**: Windows' standard mouse stack (`mouhid`/`mouclass` → Raw
  Input `RAWMOUSE`) only carries buttons 1–5, even if the mouse declares more, and the mouse's
  HID collection is opened exclusively by Windows. Extra buttons are only visible if the
  manufacturer's software maps them to a key (then add them with *Add key…*). The menu only offers
  MB1–MB5 and says how many buttons each mouse declares.
- **Mouse cost**: with any mouse entry in the profile, moving the mouse costs ≈ 3.7 % of one core
  per 1000 movements/s. Without mouse entries the cost is 0.
- **Touchpad**: two-finger scrolling on precision touchpads doesn't arrive as a wheel in Raw
  Input and isn't counted.
- Only one instance at a time can register the global shortcut; with the window hidden and the
  shortcut held by another instance, it can only be shown from the tray icon.
- Some long key names are shortened with "…".
- At most 32 monitored entries per instance (across all tabs) and 32 tabs. **Adding or
  removing** entries resets the instantaneous KPS (1 s window); rearranging them doesn't. The
  totals are always kept.
- If the process is killed, at most the presses of the last 30 s are lost (with the default
  autosave; with *After every press*, at most those waiting for the write in progress).
- **MP4** needs Windows' Media Foundation (included in normal editions; *N* editions need the
  *Media Feature Pack*). Videos play without sound.
- `.ogg` sounds must be Ogg **Vorbis**; other codecs inside `.ogg` (e.g. Opus) only work if
  Windows has a decoder for them. A `.wav` always works.
- The automatic profile switch looks at the program in the foreground once per second, so it
  takes 1–2 s to switch.

## License

MIT — Copyright (c) 2026 Hailey_SS. See [`LICENSE`](../LICENSE).
