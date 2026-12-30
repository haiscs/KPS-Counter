# KPS Counter — architecture

How KPS Counter is put together and why. For how to use it, see the
[user guide](USER_GUIDE.md); for numbers, [PERFORMANCE.md](PERFORMANCE.md); for tests,
[TESTING.md](TESTING.md).

## Contents

- [Overview](#overview) · [Source layout](#source-layout) · [Threads and data flow](#threads-and-data-flow)
- [Counting](#counting) · [Persistence](#persistence) · [Profile lock](#profile-lock)
- [Technical decisions](#technical-decisions) · [Use of `unsafe`](#use-of-unsafe)
- [Building](#building) · [Dependencies](#dependencies)

## Overview

The code is a Cargo workspace with two crates:

| Crate | What it holds | Depends on |
|---|---|---|
| **`kps-core`** (`kps-core/`) | Everything that doesn't need Windows: input identifiers, filtering, the KPS engine, session statistics, the grid layout, tabs, preferences, profiles (JSON, atomic writes, recovery, background saving) and the texts in both languages. | `serde_json` |
| **`kps-counter`** (root) | The Windows application: Raw Input capture, windows and GDI drawing, menus, the profile selector, the tray icon, start with Windows, the profile lock. | `kps-core`, `windows-sys` |

`kps-core` has no Windows dependency and no `unsafe`, so the logic that decides what gets
counted and what gets saved can be tested on its own (CI also builds and tests it on Linux). The
application's library re-exports the core modules under the same names (`kps_counter::engine`,
`kps_counter::preset`…), so the app code reads the same either way.

## Source layout

```
kps-core/src/
├── keys.rs          Input identifier (key / button / wheel) and RAWKEYBOARD decoding
├── mouse.rs         RAWMOUSE: buttons 1–5 and wheel notches
├── filter.rs        Monitored entries, auto-repeat, stuck-key recovery
├── engine.rs        KPS engine: exact sliding window, record, totals, per-tab groups
├── stats.rs         Session per entry and tab; atomic hand-over to the history
├── layout.rs        Grid (lines, positions in quarter cells, sizes): geometry, drop target, moves
├── tabs.rs          Tabs: entries, layout and columns of each one
├── config.rs        Profile preferences and their validation; old INI reader
├── settings.rs      Global options (language, always hide, window buttons, updates, auto
│                    switch, OBS, universal image)
├── color.rs         0xRRGGBB colors as RGB channels and HEX text
├── features.rs      2.0 options of a profile (tapping, graph, hold, hands, heatmap, alert,
│                    reset shortcut, auto switch, images), themes, heatmap colors, hand split
├── tapping.rs       Tapping test: countdown, timing from the first press, results
├── history.rs       Chart data (record progression, presses per day) and CSV files
├── assets.rs        Copied images: folder and file names, import, rename, lookup
├── png.rs           PNG encoder (stored deflate + CRC/Adler) for the OBS frames
├── update.rs        Versions, GitHub release parsing, SHA-256, update log names
├── i18n.rs, i18n_catalog.rs   Languages and texts (English and Spanish)
└── preset/          JSON profiles
    ├── mod.rs       Preset type, schema version, re-exports
    ├── parser.rs    Reading and field-by-field validation
    ├── writer.rs    Writing (JSON text)
    ├── migration.rs Schema 1, 2 and 3 files, old config.ini
    ├── storage.rs   Atomic write, loading with recovery, creating and opening profiles
    ├── memory.rs    Historical memory (totals, record, sessions, per-tab history, taps)
    ├── run.rs       ProfileRun: what the running session adds to the memory
    ├── autosave.rs  Save thread and autosave after every press
    ├── catalog.rs   Profiles in the folder, for the selector
    ├── time.rs      UTC dates (ISO-8601)
    ├── fault.rs     Disk-fault injection (tests only; plain file operations otherwise)
    └── recovery_tests.rs   Failure and recovery scenarios

src/
├── main.rs          Entry point: arguments, taskbar identity, DPI, panic hook
├── lib.rs           Re-exports kps-core; Windows-only modules
├── capture.rs       Raw Input capture thread
├── startup.rs       Start with Windows (HKCU\…\Run and StartupApproved)
├── ticker.rs        High-resolution periodic timer on its own thread
├── win.rs           Windows helpers (key names, profile lock, local dates…)
├── obs.rs           Local HTTP server for OBS (127.0.0.1, GET only, PNG frames)
├── updater.rs       WinHTTP download, SHA-256 check, replacing the .exe with a .bak, restart
├── media/           Images, video and sound, loading the system DLLs on demand
│   ├── mod.rs       Frames (32-bit DIBs), GIF timing, which decoder for each file
│   ├── gdip.rs      PNG/JPG/GIF with GDI+ (flat API)
│   ├── video.rs     MP4 with Media Foundation (Source Reader, RGB32, looping)
│   └── audio.rs     WAV/OGG for the record alert (Ogg Vorbis with lewton) via PlaySoundW
└── ui/
    ├── mod.rs       App state, window creation, message loop
    ├── window.rs    Window procedure: Windows messages, mouse, hit testing
    ├── commands.rs  Menus and commands: key assignment, colors, language, instances
    ├── arrange.rs   Arranging entries and tabs: cell geometry, drag and drop
    ├── profile.rs   Active profile: history, saving, switching and clearing
    ├── view.rs      Painting, window styles, visibility, runtime features
    ├── render.rs    GDI drawing with layers and pre-rendered digit strips
    ├── menu.rs      Building the context menus
    ├── selector.rs  Profile selector (New / Latest / Custom)
    ├── settings.rs  Open Settings window (every preference, applied immediately)
    ├── settings_fx.rs  Its Features and Extras pages and the 2.0 controls of the others
    ├── features.rs  Runtime of the 2.0 features: timers, graph, heatmap, alert, media, OBS,
    │                tapping test, automatic profile switch
    ├── entries.rs   Entries window (*Overall settings*): full list, add, change, move, remove
    ├── form.rs      Small modal form (list + controls) for entries, hands, heatmap levels, key images
    ├── history.rs   History and charts window, CSV export
    ├── updates.rs   First-run question and the check/download/apply flow
    ├── prompt.rs    Text and question dialogs
    ├── interval.rs  Autosave interval dialog
    └── tray.rs      Tray icon and application icon

build.rs             Embeds the manifest, icon and version info
examples/stress_input.rs   Input generator for load measurements
scripts/build-release.ps1  Builds the published .exe without local paths
```

## Threads and data flow

```
 Keyboard ─┐
 Mouse* ───┴► Windows (RIT) ──WM_INPUT──► Capture thread (high priority, blocking GetMessage)
                                           │ decode_raw / mouse::button_events / WheelAccumulator
                                           │   → PressFilter → SessionStats.register(t)
                                           │ (O(1) under a mutex)   └► held_mask (atomic)
                                           ├─PostMessage (coalesced)─► Interface thread
                                           │      snapshot(now) + profile memory → GDI
                                           │      changes / every 30 s / interval / exit ─┐
                                           └─latest state (per-press autosave) ──────────┐ │
                                                                                         ▼ ▼
                                                                     Save thread (kps-saver)
                                                                     └ <profile>.json (atomic)
 * only registered while the profile monitors some mouse entry
```

| Thread | Job | Never does |
|---|---|---|
| **Capture** | Receives `WM_INPUT`, timestamps and filters each event, updates the statistics. | Wait for the disk or the interface. |
| **Interface** | Windows, menus, painting, commands; composes the normal saves. | Write files itself (only if the save thread is unavailable). |
| **Save** (`kps-saver`) | Writes every save of the profile, in order. | Run two writes of the same file at once. |
| **Tickers** | High-resolution timers: decimal KPS at 1000 Hz and the autosave interval. They only post a message. | Touch the statistics. |
| **OBS** (`kps-obs` + one per connection) | Accepts local connections and answers with the page or the last PNG frame (encoded once per frame, on request). | Touch the window; frames are handed over through a mutex by the interface thread after painting (in memory, on a timer, while the window is hidden or minimized). |
| **Updates** (`kps-update`) | Checks the latest release and downloads it. | Replace the `.exe`: that happens on the interface thread, after asking if the mode says so. |
| **Auto switch** (`kps-autoswitch`) | Reads the profiles of the folder to find the one for the program in front. | Open it: it posts the result to the interface thread. |

The 2.0 overlay features (graph, heatmap transitions, hold time, flash, GIF/MP4 frames) run on
the interface thread with ordinary `WM_TIMER` timers, only while they are on and the window is
visible: with every feature off, nothing new runs.

## Counting

- **Exact 1 s window.** The KPS at instant `t` is the number of presses with a timestamp in
  `(t − 1 s, t]`. Each press is stored once in a FIFO queue and dropped when it leaves the
  window. Per-entry counters are updated incrementally, so registering and querying cost O(1)
  amortized.
- **Exact record.** The number of presses inside a 1 s window can only grow at the instant of a
  new press, so the record is checked right after each one, not on each frame.
- **Tabs (key groups).** Each group keeps its own counters plus its oldest and newest press
  inside the window. Each press stores the distance to the next press of the same group, so when
  a group's oldest press is evicted the next one is found in O(1). The KPS, record and timestamps
  of every tab (the ones the decimal estimate needs) are read without scanning the window.
- **Reordering without resetting.** If the set of entries doesn't change, the engine only
  permutes its counters (`KpsEngine::permute`); a number is never painted under another entry's
  name (`SessionStats::snapshot_for`).

## Persistence

### Session vs. history (`ProfileRun`)

The memory loaded from the file doesn't change while the profile is open. Every save writes
`loaded memory + presses already handed over + running session`. So:

- Saving several times never counts anything twice.
- Handing the session over to the history (resetting the session, switching profile) only moves
  numbers inside the run; the next save writes exactly the same totals. A crash right before or
  right after it leaves the state of the last complete save in the file, without duplicates.

The interface and the save thread compose the file with the same code (`ProfileRun::memory_with`),
so they can never count something differently.

### Atomic write

1. Write `<profile>.json.tmp` and force it to disk (`sync_all`). If this fails, the temporary
   file is removed.
2. Copy the current file to `<profile>.json.bak.tmp`, force it to disk and rename it to
   `<profile>.json.bak`. A failed copy never leaves a half-written `.bak`.
3. Rename the temporary file over the real one (`MoveFileEx` with replace, atomic on NTFS).

If any step fails, the real file and the previous backup are untouched.

### Loading and recovery

- The main file is used if it's valid; a `.tmp` copy that is valid and at least as recent wins
  (it means a save was interrupted right before the rename).
- If the main file is damaged or missing: valid `.tmp`, otherwise valid `.bak`. The damaged file
  is set aside (`.damaged-<date>`) and a recovered `.tmp` is promoted to the main file, so a
  later failed save can't remove it. A damaged `.bak` never replaces valid data.
- Field-by-field validation: an invalid value falls back to its default with a notice; the rest
  of the file, and especially the memory, is kept.
- Bounded input: a profile over 16 MB (`MAX_PRESET_BYTES`; the largest the program writes is
  about 6 MB) isn't read and is treated as damaged. Lists are capped before processing
  (`MAX_LIST_ITEMS` = 4096, the latest 1000 sessions of each history), and notices quote only
  the start of an invalid element. Preferences and old `.ini` files are limited to 1 MB.
- A file from a newer schema is never opened or overwritten.

### Save thread

All writes of a profile go through one thread, in the order they were asked for, so there are
never two simultaneous writes of the same file and an older state is never written after a newer
one. The interface and the capture thread never wait for the disk.

**Bounded memory.** Each state holds the accumulated totals, so the newest includes all the
earlier ones, and pending requests are coalesced ("latest wins"):

- Normal saves of the same file: only the latest is written.
- Autosave after every press: the capture thread leaves the newest state in a single slot and
  wakes the save thread at most once until it picks it up. If the disk keeps up, every press gets
  its own write; if not, the presses that arrive during a write are grouped into the next one.
  The queue never grows: with the slowest disk there is at most one pending state and one wake-up
  in the queue.

**Failures.**

| What fails | What happens |
|---|---|
| A write (e.g. disk full) | Reported to the interface; later writes still happen; the file and its backup stay intact. |
| An internal error (panic) while handling a request | Caught, reported; the thread keeps working. |
| The thread itself stops | Detected on the next save (`Saver::ensure_running`): it's restarted and the latest state is written again, with a notice. |
| The thread can't be restarted | Normal saves are written directly by the interface; autosave after every press is paused, with a notice. |

## Profile lock

Each open profile is locked with a named kernel mutex, `Local\KPSCounter-<id>`, where `<id>` is
an FNV-1a hash of the file's canonical path (the same file through different paths gives the same
lock). Creating the mutex is atomic across processes, and Windows releases it however the
process ends, so there are no stale lock files.

The lock **fails closed**: if the mutex already exists the profile is in use; if Windows can't
create it for any other reason (`LockError::Unavailable`), the profile isn't opened either and the
error code is shown. Opening it without the guarantee could let two instances overwrite each
other's statistics.

## Technical decisions

| Decision | Why |
|---|---|
| **Raw Input + `RIDEV_INPUTSINK`** on a message-only window | The official API for reading the keyboard in the background. A `WH_KEYBOARD_LL` hook runs *inside* the system's input chain: if it's slow, it delays every application's keyboard, and anti-cheats tend to watch it. Raw Input only gets a copy. |
| **Scan code** as key identity (`0x2C`, `0xE01C`…) | Physical position, independent of the keyboard layout; tells LShift/RShift, Enter/numpad Enter, arrows/numpad apart. Labels do use the active layout. |
| **Released→pressed transition filter** with a bit mask | Auto-repeat produces repeated press `WM_INPUT`s: only the first counts. O(1) table lookup; keys that aren't configured are dropped without being stored. |
| **Reconciliation** with `GetAsyncKeyState` every 250 ms *only while keys are held* | If a release is lost (UAC, elevated window, lock screen, unplugged keyboard) the key is released by itself. Only keys without events for ≥150 ms are checked, so a held key that is still auto-repeating is never released. |
| **Exact sliding window** `(t−1 s, t]` with a FIFO queue and incremental indexes | Exact KPS, per-entry KPS and record at O(1) amortized cost. `Instant` = QueryPerformanceCounter (<1 µs). Capacity reserved up front: no allocations on the hot path. |
| **Per-group links** in the window | Per-tab statistics in O(1) instead of scanning the window on every frame. |
| **Timestamp on the capture thread** at `HIGHEST` priority | The thread is blocked almost all the time; when an event arrives it must run right away even if the game saturates the CPU. |
| **Win32 + GDI** instead of egui/iced/Electron | No OpenGL/Direct3D context competing with the game; ~3.5 MB of private RAM; the overlay uses native styles (`WS_EX_LAYERED`, `WS_EX_TRANSPARENT`, `HWND_TOPMOST`). |
| **Event-driven repaint** + a timer at the exact instant the oldest press expires + a cap of 1 frame / 10 ms | 0 % CPU at rest; in bursts it never repaints more than the monitor can show. Counting accuracy doesn't depend on repainting. |
| **Static layer + pre-rendered digit strips** | Rasterizing text with GDI cost ~0.5 ms per frame; this way a frame is bitmap copies (~0.2 ms in total). |
| **Engine in its own crate** (`kps-core`) | The logic that decides what is counted and saved has no Windows or interface code, is tested on its own and builds on any OS. |
| **Dependencies: `windows-sys` + `serde_json`** | `windows-sys`: FFI declarations only. `serde_json` through `serde_json::Value` (no derive) to validate field by field and never lose the memory because of one invalid value. |
| **Immutable loaded memory + session** (`ProfileRun`) | Every save writes `loaded memory + running session`; saving several times never duplicates presses. Handing the session over happens under the same mutex as capture: nothing is lost or counted twice. |
| **One save thread, coalescing requests** | `sync_all` can take several ms; it never blocks the interface or capture. Since every state carries the full totals, grouping requests loses nothing and keeps memory bounded. |
| **Mouse in the same identifier as keys** (`KeyId` with ranges `0xF1NN` buttons, `0xF2NN` wheel) | Filter, engine, statistics, memory and JSON treat keys and mouse the same way. Entry limit: 32 (`u32` mask). |
| **Mouse registered on demand** | Raw Input can't ask for buttons only: with the mouse registered, every movement (up to 1000–8000/s) wakes the capture thread. It's registered only if the profile has mouse entries. |
| **Wheel by notches** (`WHEEL_DELTA` accumulator per axis) | High-resolution wheels send fractions of a notch; counting events would inflate them. |
| **Clicks on our own windows ignored** (`WindowFromPoint` + process, presses only) | Arranging the entries or using the menu must not add MB1/MB2. Releases are still processed so a button is never left "stuck". |
| **Grid with a column per entry** (`layout::fit`) | The column belongs to the entry, not its index: it survives every operation and nothing is packed. Repeated or out-of-range columns go to the first free cell, with a notice. |
| **Positions and sizes in quarter cells** (`layout::UNIT`, `Span`) | One integer unit covers whole, 1/2 and 1/4 steps with no floating point in the saved data, so moving and stretching stay exact and reversible. The spacing only rounds new moves; it never moves existing entries. Together with `Span::drop` (how far an entry starts below its line) they give each entry a rectangle (`Place`) at any quarter in both directions; `to_lines` turns the rectangles back into the saved lines and `cap_heights` repairs a hand-edited file, so a stored layout is always drawable. Schema 4 files are converted by multiplying `position` by 4. |
| **Transactional drag over fixed geometry** | The target is always computed against the original layout: the same point always gives the same target, with no jumps. `layout::move_to` and `layout::stretch` return the new places in the coordinates of the original one (what's in the way goes to the next row or column), so the preview is drawn at the same scale; the result is adopted only on release, when the grid (and, if needed, the window) is laid out again, and saved once. If the configuration changed during the drag, the result is discarded. |
| **Profile lock with a named mutex, failing closed** | Atomic across processes and released by Windows when the process ends: no stale lock files. If exclusivity can't be guaranteed, the profile isn't opened. |
| **Selector with native controls** (EDIT, BUTTON, ListView) | No framework; the embedded manifest turns on Common Controls 6 for the modern look. |

## Use of `unsafe`

Limited to the Win32 FFI calls (`capture.rs`, `startup.rs`, `ticker.rs`, `win.rs`, `updater.rs`,
`media/*`, `ui/*`). GDI+, Media Foundation, WinHTTP and `PlaySoundW` are loaded with
`LoadLibraryExW(LOAD_LIBRARY_SEARCH_SYSTEM32)` + `GetProcAddress` only when a feature needs them,
and Media Foundation's COM interfaces are called through their vtables. Each
block has a `// SAFETY:` comment with its justification. `kps-core` contains no `unsafe`. The
windows' state lives in `thread_local!` + `RefCell`; modal loops (menus, dialogs) run with no
active borrows, and a re-entrant message that finds the state borrowed is passed to
`DefWindowProcW`.

## Building

Requirements: Windows 10/11 x64, [stable Rust](https://rustup.rs) (1.77 or later) with the
`stable-x86_64-pc-windows-msvc` toolchain, and **Visual Studio Build Tools 2022** with the
*Desktop development with C++* workload (linker and Windows SDK).

```powershell
cargo build --release --target x86_64-pc-windows-msvc
```

The executable ends up in `target\x86_64-pc-windows-msvc\release\KPS-Counter.exe`.

Published executables are built with `scripts/build-release.ps1` instead. It runs the same
build with `--remap-path-prefix`, so the source paths Rust keeps for some internal messages of
the dependencies don't include the user's folder, Cargo's folder or the project's folder, and
then checks that the `.exe` contains none of them and links the CRT statically.

```powershell
powershell -ExecutionPolicy Bypass -File scripts\build-release.ps1
```

- `.cargo/config.toml` links the CRT statically (`+crt-static`), so the target machine **doesn't
  need** the Visual C++ Redistributable or Rust; it only uses system DLLs.
- `build.rs` uses no crates: it passes `/MANIFEST:EMBED` to the linker and generates a `.res`
  (icon + version info) that link.exe links directly. The `.ico` files in `icon/` (no
  subfolders) are embedded as they are; if there are none or one is damaged, the build fails with
  a clear message.
- `release` profile: `opt-level = 3`, `lto = "fat"`, `codegen-units = 1`, `strip = "symbols"`.
  `target-cpu=native` isn't used, so the binary runs on any x86-64 CPU. `panic = "unwind"` is
  kept: a failure on the capture thread shows "Capture inactive" instead of closing the app, and
  an internal error on the save thread is reported without stopping it.
- GitHub Actions (`.github/workflows/build.yml`) checks formatting and clippy, runs the whole
  workspace's tests in release mode, builds the `.exe` with `scripts/build-release.ps1` and
  publishes it as an artifact on every push; a second job builds and tests `kps-core` on Linux.

## Dependencies

- [Rust](https://www.rust-lang.org) and its standard library (The Rust Project, MIT/Apache-2.0).
- [`windows-sys`](https://crates.io/crates/windows-sys) (Microsoft, MIT/Apache-2.0): Windows API
  bindings.
- [`serde_json`](https://crates.io/crates/serde_json) (its authors, MIT/Apache-2.0): JSON.
- [`lewton`](https://crates.io/crates/lewton) (its authors, MIT/Apache-2.0), with
  [`ogg`](https://crates.io/crates/ogg) (BSD-3-Clause), [`byteorder`](https://crates.io/crates/byteorder)
  (MIT/Unlicense) and [`tinyvec`](https://crates.io/crates/tinyvec) (Zlib/Apache-2.0/MIT): Ogg
  Vorbis decoding for the record alert sound.
- The Win32 API (Raw Input, GDI, Common Controls, GDI+, Media Foundation, WinHTTP) belongs to
  Windows (Microsoft).
- Copyright lines and license texts: [THIRD-PARTY-NOTICES.md](../THIRD-PARTY-NOTICES.md).
