<p align="center">
  <img src="icon/KPS-Icon.png" width="128" alt="KPS Counter icon">
</p>

<h1 align="center">⌨️ KPS Counter</h1>

<p align="center">
  A keys-per-second counter for osu!mania and rhythm games. One small <code>.exe</code>, no setup.
</p>

<p align="center">
  <b>English</b> • <a href="README.es.md">Español</a>
</p>

<p align="center">
  <img src="docs/screenshots/main-en.png" width="620" alt="KPS Counter counting a 4K stream at 14.81 KPS">
</p>

KPS Counter shows how fast you're pressing your keys, live, while you play.

It counts every key (and mouse button) you tell it to watch, shows your current KPS, your record
and your total presses, and remembers all of it between sessions.

It's a single `KPS-Counter.exe` for Windows. You don't install anything: download it, open it,
pick your keys and play.

> [!NOTE]
> KPS Counter needs **Windows 10 or 11, 64-bit**. It doesn't run on Windows 7/8 or on 32-bit
> systems.

---

## What it does

- 🎯 counts keys per second with an **exact 1-second window**, not a rough average
- 🔢 shows your current KPS with up to 3 decimals, recalculated 1000 times per second
- 🏆 keeps your record and your total presses, overall and per key
- 🖱️ counts mouse buttons (MB1–MB5) and the scroll wheel too
- 🎮 keeps counting while the game is focused, without hooks or injecting anything into it
- 🔁 ignores Windows key auto-repeat, so holding a key counts once
- 🧩 lets you arrange the keys in a grid that looks like your actual layout
- 🗂️ supports tabs and several windows at once, each with its own profile
- 🪟 can sit on top of the game: borderless, transparent background, click-through
- 💾 saves everything in profiles next to the `.exe`, so you can take it anywhere on a USB stick
- 🥁 tapping test with average and max KPS, BPM and consistency (ms or osu!-style UR)
- 📈 live KPS graph, hold time for long notes, left/right hand balance and a heatmap
- 🖼️ background and per-key images: PNG, JPG, animated GIF or MP4
- 🔔 record alert with a flash or your own sound, and a shortcut to reset the session
- 🎥 OBS output (Browser Source) and automatic profile switch for each game
- 📊 history window with charts and CSV export
- 🌐 English and Spanish interface

---

## 🚀 Getting started

### 1. Download it

⬇️ **[Download the latest KPS-Counter.exe](https://github.com/haiscs/KPS-Counter/releases/latest)**

No Rust, no Visual C++ Redistributable, no administrator rights.

### 2. Put it somewhere

Make a folder for it and put the `.exe` inside. Your profiles will be saved in a `presets`
folder right next to it.

### 3. Open it

Double-click `KPS-Counter.exe`.

The `.exe` isn't signed, so Windows SmartScreen may warn you the first time. Click
**More info** and then **Run anyway**.

### 4. Pick a profile

Every time it starts you get to choose: make a new profile, reopen the last one, or pick any
profile from the list.

<p align="center">
  <img src="docs/screenshots/selector-en.png" width="520" alt="Profile selector">
</p>

### 5. Add your keys

Right-click the window → **Entries** → **Add key…** and press the key you play with. Repeat for
each key. Mouse buttons and the scroll wheel are in the same menu.

**Entries** → **Overall settings…** opens a window with the full list, to add, change, move or
remove any of them.

<p align="center">
  <img src="docs/screenshots/entries-en.png" width="460" alt="Entries window with the list of keys">
</p>

That's it. Start playing and watch the number go up.

---

## 🧩 Your layout, your way

<p align="center">
  <img src="docs/screenshots/grid-tabs-en.png" width="620" alt="7K layout with a gap, number pad keys and tabs">
</p>

Right-click → **Layout** → **Arrange by dragging**, then drag the keys wherever you want them.

- every key keeps its own row and column, and **gaps stay where you leave them**
- dropping a key on another one swaps them; nothing else moves
- place keys **half or a quarter of a cell** apart (*Full* / *1/2* / *1/4 spacing*) and
  **stretch** them by dragging any of their four edges (1, 1½, 1¾ keys…)
- a key in the way moves to the next row or column, and you see where before letting go

<p align="center">
  <img src="docs/screenshots/arrange-en.png" width="620" alt="Stretching E to the left: W, in the way, moves to a free place below">
</p>

<p align="center">
  <img src="docs/screenshots/layout-en.png" width="620" alt="Keys placed half a cell apart, with stretched Shift and Space keys">
</p>
- while arranging, right-click an empty cell to add a key exactly there
- use rows or columns, and split your keys across **tabs** (for example *Keys* and *Mouse*)

---

## 📊 Stats and profiles

Each profile remembers its own history: total presses per key, your KPS record (with date),
sessions and time played. You can show the **record and total** or just the **current session**.

Profiles are plain JSON files in `presets\config\`. They're saved safely (a temporary file and a
backup first), so a crash or a power cut won't wipe your stats.

You can run **several instances** at once, each with its own profile, and they all count at the
same time.

Open **Statistics › History and charts…** to watch your record go up session after session, see
your presses per day and your tapping tests, and export everything to CSV.

<p align="center">
  <img src="docs/screenshots/history-en.png" width="560" alt="History window: record progression from 6 to 17 KPS">
</p>

---

## 📈 More than a number

Turn on what you need in **Open Settings › Features**:

- a **live KPS graph** of the last 10–30 seconds
- the **hold time** of your last press on each key, great for long notes
- your **left/right hand balance**
- a **heatmap** that heats up the numbers as you speed up, with your own colors and levels

<p align="center">
  <img src="docs/screenshots/features-en.png" width="620" alt="Live graph, heatmap, hold time and hand balance while streaming at 12 KPS">
</p>

---

## 🥁 Tapping test

Right-click › **Tapping test…**, pick how long (1–300 s) and go: a 3-second countdown, and the
clock starts with your first press. You get your average and max KPS, BPM and consistency (in ms
and/or osu!-style UR). Every result is saved, so you can see yourself improve.

<p align="center">
  <img src="docs/screenshots/tapping-en.png" width="620" alt="Tapping test result: 10.20 KPS average, 153 BPM, UR 96">
</p>

---

## 🪟 Overlay options

- always on top, borderless, transparent background, opacity and your own colors
- click-through, so the window never steals your clicks
- global shortcut **`Ctrl+Shift+K`** to hide or show it
- start with Windows hidden in the tray, ready when you open the game
- **Always hide** (on by default): the minimize and close buttons just hide the window, so you
  don't close it by accident; use **Exit** in the menu to really close it

<p align="center">
  <img src="docs/screenshots/menu-en.png" width="230" alt="Right-click menu">
</p>

---

## ⚙️ Settings

Everything is in one window, **Open Settings…**, with five pages: *This profile*, *Features*,
*Extras* (images and video, record alert, reset shortcut), *Colors* (with themes) and *General*
(language, updates, OBS output, automatic profile switch). Changes apply right away, no *OK*
button needed.

<p align="center">
  <img src="docs/screenshots/settings-en.png" width="520" alt="Settings window, Features page">
</p>

---

## 🔒 Is it a keylogger?

No.

- It only counts the keys you add. Every other key is thrown away immediately and never stored.
- It never saves what you typed or in which order, only **counts**: totals per key, records and
  session times.
- From the mouse it only reads the buttons and the wheel, never where the cursor is.
- No telemetry, no services, no drivers. The only connection to the internet is the optional
  update check on GitHub (you choose it the first time; *Off (never ask)* never connects). The
  OBS output is a local server on `127.0.0.1`, off by default. It always shows a window or a tray
  icon, and it's a normal process in Task Manager.

---

## ⚠️ Things to know

- **Games running as administrator:** Windows doesn't pass their input to normal programs. Run
  KPS Counter as administrator too, or it won't count while that game is focused.
- **Exclusive fullscreen:** the window can't be drawn on top of a game in exclusive fullscreen
  (it still counts). Use borderless/windowed mode (osu! has it), a second monitor or OBS.
- **Mouse buttons 6 and up:** Windows only reports buttons 1–5. Extra buttons work if your mouse
  software maps them to a key.

---

## 📚 Documentation

- **[User guide](docs/USER_GUIDE.md)** ([en español](docs/USER_GUIDE.es.md)): every menu option,
  tabs, instances, autosave, the profile format and the known limitations.
- **[Architecture](docs/ARCHITECTURE.md)**: how it's built and why.
- **[Performance](docs/PERFORMANCE.md)**: CPU, memory and disk measurements.
- **[Testing](docs/TESTING.md)**: what the automated tests cover and how to run them.
- **[Changelog](CHANGELOG.md)**: what changed in each version.

---

## 🧑‍💻 Building from source

You need Windows 10/11 x64, [Rust](https://rustup.rs) (stable, 1.77 or later) and
**Visual Studio Build Tools 2022** with the *Desktop development with C++* workload.

```powershell
winget install Rustlang.Rustup
```

```powershell
winget install Microsoft.VisualStudio.2022.BuildTools --override "--quiet --wait --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"
```

```powershell
git clone https://github.com/haiscs/KPS-Counter.git
cd KPS-Counter
cargo build --release --target x86_64-pc-windows-msvc
```

The `.exe` ends up in `target\x86_64-pc-windows-msvc\release\KPS-Counter.exe`.

To run the tests (the engine lives in the `kps-core` crate of the same workspace):

```powershell
cargo test --workspace --release --target x86_64-pc-windows-msvc
```

---

## 📜 License

KPS Counter is released under the [MIT License](LICENSE). The libraries included in the `.exe`
and their licenses are listed in [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).

Made by **Hailey_SS** ([@haiscs](https://github.com/haiscs)), with Claude (Anthropic's AI
assistant) helping on the code, tests and docs.
