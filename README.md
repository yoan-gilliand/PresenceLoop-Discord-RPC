<p align="center"><img src="docs/logo.svg" width="120" alt="PresenceLoop logo"></p>
<h1 align="center">PresenceLoop</h1>
<p align="center"><b>Custom Discord Rich Presence for Windows, in one tiny app.</b><br>
Profiles, rotation, live text and automatic rules. No telemetry, no Discord token, nothing to install.</p>
<p align="center"><a href="README.fr.md">Lire en français</a></p>

![PresenceLoop, a custom Discord Rich Presence manager for Windows](docs/screenshot.png)

## Why PresenceLoop

- **Tiny:** one small file, and it sleeps in the tray until something changes.
- **Private:** no telemetry and no account. It talks to the Discord app on your PC, and to GitHub only to look for updates, which you can turn off.
- **Up to date:** new versions are offered in the app and install in one click.
- **Rotating statuses:** take turns between profiles, with a visible countdown.
- **Automatic:** show a profile with a program, or at set hours and days.
- **Live text:** time, CPU, RAM, battery, countdowns, random phrases.
- **Complete:** images, two buttons, party size, progress bar, and Playing, Listening, Watching or Competing.
- **CustomRP presets:** import your existing `.crp` files.

## Start

1. Download `PresenceLoop.exe` from the [latest release](https://github.com/yoan-gilliand/PresenceLoop/releases/latest) and run it. There is nothing to install.
2. Press **Get an Application ID**, create an application in Discord's Developer Portal, and copy its **Application ID** (never a token or secret).
3. Paste the ID, fill in what you like, and press **Save and show**. The Discord desktop app must be open.

If nothing shows, turn on activity sharing in Discord's Activity Privacy settings.

## Profiles

| Mouse | Keyboard | Action |
|---|---|---|
| Click | Up / Down | Edit |
| Double-click, or the play button | Enter | Show now |
| Arrows icon | | Add to or remove from the rotation |
| Drag | Alt+Up / Alt+Down | Reorder |
| Right-click | Menu key | All actions |
| | F2, Ctrl+D, Del | Rename, duplicate, delete |

Turn on **Rotation** under the list to take turns showing the marked profiles. In **When to show**, a profile can appear by itself with a program, or at set hours and days. Picking a profile by hand overrides its rules until the situation changes.

## Coming from CustomRP

Save your preset in CustomRP, then press **+** and choose **Import**, or drop the `.crp` file on the window. Quit CustomRP first so you don't show two statuses.

## Live text

Use **Insert live text**, or type: `{time}` `{time12}` `{date}` `{weekday}` `{day}` `{month}` `{year}` `{greeting}` `{cpu}` `{ram}` `{battery}` `{uptime}` `{shown}` `{countdown:2027-12-25}` `{days:2027-12-25}` `{since:2020-01-01}` `{random:one|two|three}`

## Command line

`--profile "Name"`, `--next`, `--on`, `--off`, `--toggle`, `--quit`, `--tray`. These control the copy that is already running.
`--instance Name` runs a separate copy with its own settings, to show a second status.

## What it touches

- **Discord:** the local pipe `\\.\pipe\discord-ipc-N`. Discord itself loads any images you link.
- **Settings:** `%APPDATA%\PresenceLoop\PresenceLoop.ini`. To make it portable, put a file named `PresenceLoop.ini` next to the program.
- **Registry:** one entry under your user's `Run` key, only while **Start with Windows** is on.
- **Running programs:** names only, only if a profile has a program rule.
- **Updates:** while **Check for updates** is on, it reads this project's latest release on GitHub at launch and once a day. It downloads and replaces the program only when you press **Update**, after checking the file against the release's SHA-256.
- **Browser:** opens Discord's Developer Portal when you press that button.

To remove it, turn off **Start with Windows**, quit, then delete the program and its settings folder.

## Build it yourself

Install [Rust](https://rustup.rs) and MinGW-w64 (which provides `gcc` and `windres`), then:

    cargo test --target x86_64-pc-windows-gnu
    cargo build --release --target x86_64-pc-windows-gnu

The program is then in `target/x86_64-pc-windows-gnu/release/`. The only dependency is Microsoft's `windows-sys`, which is just declarations of Windows functions.

| File | Role |
|---|---|
| `src/ui.rs` | Window, profile list, tray icon |
| `src/gfx.rs` | Smooth shapes and icons |
| `src/rpc.rs` | Local connection to Discord |
| `src/update.rs` | Updates from GitHub releases |
| `src/live.rs` | Live text, rules, rotation, checks |
| `src/model.rs` | Profiles, settings, CustomRP import |
| `src/json.rs`, `src/sys.rs` | JSON and Windows helpers |

Spacing follows the Fibonacci sequence; the constants are at the top of `src/ui.rs`.

## Publish a version

Change `version` in `Cargo.toml`, run `cargo build` once so that `Cargo.lock` follows, and push. Then open **Actions > Release > Run workflow**. Every installed copy will offer the update.

## Licence

[MIT](LICENSE)

---

PresenceLoop is an independent project, not affiliated with or endorsed by Discord Inc. CustomRP is a separate project by its own author.
