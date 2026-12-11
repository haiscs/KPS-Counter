# KPS Counter

[Español](README.md) · **English**

A **keys-per-second (KPS)** counter for Windows 10/11 x64, made for osu!, osu!mania and rhythm
games. A single ~1.3 MB `KPS-Counter.exe`: portable, no installation, written in Rust on top of
the Win32 API (Raw Input + GDI).

Created by **Hailey_SS** ([@haiscs](https://github.com/haiscs)). MIT license.

## Download

Download `KPS-Counter.exe` from [Releases](https://github.com/haiscs/KPS-Counter/releases) and run
it from any folder. Profiles are saved in `presets\` next to the `.exe`. It needs no administrator
rights, no Rust and no Visual C++ Redistributable.

The program's interface is available in English (default) and Spanish: *right-click › Language /
Idioma*.

## Features

- Total and per-key KPS with an **exact 1-second sliding window**, records and totals; optional
  decimals recalculated at 1000 Hz.
- Global capture with **Raw Input** (counts while the game is in the foreground), with no hooks
  and no injection; Windows auto-repeat is ignored.
- **Keyboard and mouse**: any key, mouse buttons MB1–MB5 and the wheel.
- **JSON profiles** with their own history, atomic saving and crash recovery.
- **Fixed-position grid** (drag and drop, gaps are kept), **tabs** and **several instances** at
  once.
- Overlay: always on top, borderless, transparent background, opacity, click-through, colors and
  a global `Ctrl+Shift+K` shortcut to hide/show.
- Start with Windows (hidden), configurable autosave, English or Spanish interface.
- No network access, no telemetry: it is not a keylogger (it only counts the inputs you choose).

Usage, menus, profile format, architecture and limitations: **[full manual](docs/MANUAL.md)**
(in Spanish).

## Building

Requirements: Windows 10/11 x64, stable [Rust](https://rustup.rs) (1.77 or later) with the
`stable-x86_64-pc-windows-msvc` toolchain and **Visual Studio Build Tools 2022** with the
*Desktop development with C++* workload.

```powershell
winget install Rustlang.Rustup
```

```powershell
winget install Microsoft.VisualStudio.2022.BuildTools --override "--quiet --wait --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"
```

```powershell
cargo build --release --target x86_64-pc-windows-msvc
```

The executable is written to `target\x86_64-pc-windows-msvc\release\KPS-Counter.exe`.

Tests and checks:

```powershell
cargo test --release --target x86_64-pc-windows-msvc
```

```powershell
cargo clippy --target x86_64-pc-windows-msvc --all-targets -- -D warnings
```

```powershell
cargo fmt --check
```

The tests that use real Raw Input are marked `#[ignore]` because they inject keys (F22–F24) and
need an interactive desktop; run them by adding `-- --include-ignored`.

## Layout

```
├── Cargo.toml, Cargo.lock   Manifest and exact dependency versions
├── build.rs                 Embeds the manifest, the icon and the version information
├── .cargo/config.toml       Static CRT linking (+crt-static)
├── .github/workflows/       Continuous integration (format, clippy, tests, build)
├── res/                     Windows manifest
├── icon/                    KPS-Icon.ico (embedded) and KPS-Icon.png (512×512 original)
├── src/                     Source code (Win32-free logic + capture, window and drawing)
├── tests/                   Integration tests (pipeline, real Raw Input, multiple instances)
├── examples/                Input load generator for measurements
└── docs/MANUAL.md           Full manual (Spanish)
```

## Authorship

- **Author and creator:** Hailey_SS — [@haiscs](https://github.com/haiscs).
- **Contributor:** Claude (Anthropic's AI assistant), on implementation, testing and
  documentation under Hailey_SS's direction.

The dependencies (`windows-sys` by Microsoft and `serde_json`, both MIT OR Apache-2.0) and Rust
keep their own authorship and licenses. Project license: [MIT](LICENSE),
Copyright (c) 2026 Hailey_SS.
