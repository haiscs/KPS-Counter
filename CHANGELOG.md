# Changelog

All notable changes to KPS Counter. Versions follow [Semantic Versioning](https://semver.org).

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

[1.1.1]: https://github.com/haiscs/KPS-Counter/releases/tag/1.1.1
[1.1.0]: https://github.com/haiscs/KPS-Counter/releases/tag/1.1.0
[1.0.0]: https://github.com/haiscs/KPS-Counter/releases/tag/1.0.0
