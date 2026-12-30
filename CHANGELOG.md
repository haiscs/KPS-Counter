# Changelog

All notable changes to KPS Counter. Versions follow [Semantic Versioning](https://semver.org).

## [2.1.1] — 2026-12-30

### Changed

- **Arrange by dragging** works in every direction. Entries stretch from their four edges (not only
  right and bottom), can be placed left of the first column, and with *1/2* or *1/4 spacing* also
  half or a quarter of a cell higher or lower.
- While arranging, an entry in the way moves to the next row (or to the next column when
  stretching up or down) instead of blocking. If there's no room, a new one is created.
- The window and the size of the cells no longer change while you stretch an entry, only when you
  release. The new size is shown on the entry.
- Empty columns at the left of the grid (top, in *Columns*) are no longer kept: the grid starts at
  the first entry. Gaps between entries stay as they are.
- **Entries**: with many keys the menu didn't fit on the screen. It now only has *Add key…*, *Add
  mouse button*, *Add mouse wheel* and **Overall settings…**, a window with the full list of
  entries to add, change, move to another tab, remove or reset them. The same window opens from
  *Open Settings… › This profile*.

### Fixed

- **OBS output** (Browser Source): the image froze while the window was hidden or minimized. It
  now keeps updating, including decimals, graph, heatmap, GIFs and videos. With the OBS output
  off, a hidden window still draws nothing.
- OBS output: some requests were cut off without an answer, which dropped frames.
- GIFs and videos could stay paused after hiding the window and showing it again.

## [2.1.0] — 2026-12-12

### Added

- **Finer layout**: in *Layout*, choose *Full spacing* (default), *1/2 spacing* or *1/4 spacing*.
  Entries can then be placed half or a quarter of a cell apart, for example to shift a row half
  a key like on a real keyboard. Changing the spacing never moves existing entries.
- **Stretch entries**: in *Arrange by dragging*, drag an entry's right edge (width) or bottom edge
  (height) to resize it in steps of the chosen spacing (1, 1½, 1¾ cells…), up to 8 cells wide
  and 4 lines tall. It never covers another entry, letters keep their normal size, and the new
  size applies on release (Esc cancels).

### Changed

- Profiles use `schema_version` 5: `position` counts quarters of a cell, with optional `width`
  and `height`, and `layout.spacing`. Older profiles are converted when opened and look exactly
  the same; a dated copy of the original file is kept next to it.

## [2.0.0] — 2026-12-12

### Added

- **Open Settings** window with every preference, in five pages: *This profile* (window
  options, statistics, decimals, autosave, shortcut), *Features*, *Extras*, *Colors* and
  *General* (language, start with Windows, window buttons, updates, options for every profile).
  Changes apply immediately.
- Colors are edited in RGB (0–255) and HEX (`#RRGGBB` or `#RGB`) at the same time: typing in one
  updates the other and the window. **Themes** (Default, Midnight, Forest, Sunset, Monochrome,
  Light) set the three colors and the heatmap colors at once.
- **Tapping test** (*Tapping test…* in the menu): 1–300 s, a 3-second countdown, the time starts
  with the first press; average and max KPS, BPM (configurable factor and decimals), consistency
  in ms and/or osu!-style UR. Every result is saved in the profile.
- On the overlay: **live KPS graph** (10–30 s), **hold time** of the last press in each cell,
  **left/right hand balance** (with *Hand of each key…*) and a **heatmap** that colors the
  per-key numbers and/or the big number by live KPS, with 2–8 editable levels.
- **Record alert**: a flash and/or your own `.wav` or `.ogg` sound when the record is beaten.
- Optional global **shortcut to reset the session**.
- **Images and video**: background and per-key images (PNG, JPG, animated GIF, MP4), copied to
  `presets\assets-for-presets\`, plus a universal background image for every profile.
- **Automatic profile switch** by the program in the foreground, going back to the previous
  profile when leaving it.
- **OBS output**: a local Browser Source on `http://127.0.0.1:7317/` with an exact copy of the
  overlay (transparent background supported).
- **History and charts** window (record progression, presses per day, tapping tests) with **CSV
  export** of sessions, totals per key and tapping tests.
- **Rename profile…** in the menu (its images are renamed too).
- **Updates** from GitHub Releases: asked the first time; off, ask, download and ask, or always.
  The download must match the published SHA-256; the previous version is kept as
  `KPS-Counter.exe.bak` and failures are logged in `update_log\`.
- `THIRD-PARTY-NOTICES.md` with the libraries included in the `.exe` and their licenses.

### Changed

- The right-click menu keeps the most used items (profile, entries, tabs, layout, statistics,
  tapping test); the rest of the options moved to the Settings window.
- Resetting a profile's preferences now asks for confirmation.
- Profiles use schema 4 (new `configuration.features` and `memory.taps`). Schema 3 files are
  read without losses, and a copy of the original is kept before rewriting them.
- While a shortcut is being assigned, the hide/show and reset shortcuts don't act, so the new
  combination can be pressed.

## [1.1.2] — 2026-12-11

### Fixed

- Moving entries between tabs without pressing anything could leave the new tab's record out of
  the file when autosave after every press was on; it was only saved with the next press. Every
  change of tabs or entries is now saved with the state it produces.
- A new tab could get the identifier of a tab deleted earlier and show that tab's record and
  history. Identifiers of deleted tabs that still have data are no longer reused.
- In a profile whose tab identifier was the highest possible value, a new tab could get an
  invalid identifier. New identifiers are always valid and unique.

### Changed

- Profiles larger than 16 MB are not read. The largest profile the program can write (32 tabs
  with full history) takes about 6 MB. A file over the limit is handled like a damaged one: the
  backup copy is used and the file is kept aside. Preferences and old `.ini` files are limited
  to 1 MB.
- Lists inside a profile are capped before being processed (4096 elements; the latest 1000
  sessions of each history), and the notices about invalid elements show only the start of each
  one.

## [1.1.1] — 2026-12-11

### Changed

- The profile selector is more compact: 520 × 422 instead of 640 × 560 (at 100 % display
  scaling), with the same contents. It no longer shows the location of the profiles folder;
  *Open folder* opens it.
- Published executables are built with `scripts/build-release.ps1`, which keeps the paths of
  the computer that built them out of the `.exe` and checks the result. CI builds the same way.

## [1.1.0] — 2026-12-11

### Changed

- **Autosave after every press** now keeps up with any rate using constant memory. Each press
  still asks for its own write, in order; if the disk can't keep up, the presses that arrive
  during a write are grouped into the next one. Every write holds the complete totals, so
  nothing is lost and memory doesn't grow however long the burst lasts. On an SSD each press is
  written separately up to roughly 200 presses per second.
- **Per-tab statistics** are updated incrementally: the KPS, record and timestamps of every tab
  are read in constant time instead of scanning the last second of presses on every frame.
- **Profile lock fails closed**: if Windows can't guarantee that no other instance has the
  profile open, the profile isn't opened, and the error code is shown. Before, it was opened
  without that protection.
- The engine, statistics, profiles and layout logic live in their own crate, `kps-core`, with no
  Windows dependency. The Windows window code and the profile code are split into smaller
  modules by responsibility.
- The per-press autosave warning explains the grouping behaviour.

### Added

- **Save thread supervision**: an internal error while saving is reported and doesn't stop
  saving; if the save thread stops, it's restarted and the current state is written again; if it
  can't be restarted, the profile is saved directly when it closes and every 30 s, and per-press
  autosave is paused. Each case shows a notice.
- Tests for persistence failures: disk full at every step of the atomic write, disk full while
  saving in the background, damaged backups, the process dying while writing, and a model-based
  test of crashes between saving and handing the session over (no press lost or counted twice).
- Tests for per-press autosave under a slow disk, save thread failure and restart, the profile
  lock failing closed, and per-tab statistics against a full scan.
- Performance regression tests, run in release mode on every push, and a measurement of disk
  writes and per-press autosave.
- CI builds and tests the engine on Linux as well.
- Documentation: user guide in English and Spanish, architecture, performance, testing and this
  changelog (replacing the single manual).

### Fixed

- A temporary copy recovered after an interrupted save now becomes the main file when the
  profile opens, so a later failed save can't remove it.
- When the main file and the temporary copy were saved within the same second, the temporary
  copy (the newer one) is now preferred.
- A failed backup copy no longer leaves a truncated `.bak` file, and a failed write removes its
  temporary file.

## [1.0.0] — 2026-12-11

First public release.

- Total and per-entry KPS over an exact 1 s sliding window, records and totals, optional
  decimals recalculated at 1000 Hz.
- Global capture with Raw Input, with no hooks or injection; keyboard, mouse buttons MB1–MB5 and
  the wheel.
- JSON profiles with historical memory, atomic writes and recovery.
- Grid with fixed positions (drag and drop), tabs and several instances.
- Overlay: always on top, borderless, transparent, click-through; hide/show shortcut.
- Start with Windows (hidden), configurable autosave, English and Spanish.

[2.1.1]: https://github.com/haiscs/KPS-Counter/releases/tag/2.1.1
[2.1.0]: https://github.com/haiscs/KPS-Counter/releases/tag/2.1.0
[2.0.0]: https://github.com/haiscs/KPS-Counter/releases/tag/2.0.0
[1.1.2]: https://github.com/haiscs/KPS-Counter/releases/tag/1.1.2
[1.1.1]: https://github.com/haiscs/KPS-Counter/releases/tag/1.1.1
[1.1.0]: https://github.com/haiscs/KPS-Counter/releases/tag/1.1.0
[1.0.0]: https://github.com/haiscs/KPS-Counter/releases/tag/1.0.0
