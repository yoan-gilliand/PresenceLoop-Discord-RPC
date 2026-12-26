<p align="center"><img src="docs/logo.svg" width="120" alt="PresenceLoop logo"></p>
<h1 align="center">PresenceLoop - Custom Discord Rich Presence (RPC)</h1>
<p align="center"><b>A tiny Discord RPC app for Windows and Mac.</b><br>
Profiles, rotation, live text and automatic rules. No telemetry, no Discord token, no Electron.</p>
<p align="center"><a href="README.fr.md">Lire en français</a></p>

![PresenceLoop, a custom Discord Rich Presence (RPC) manager for Windows and macOS](docs/screenshot.png)

<details><summary>macOS</summary>

![PresenceLoop on macOS](docs/screenshot-mac.png)

</details>

## Why PresenceLoop

- **Tiny and native:** about 0.5 MB on Windows and 2 MB on the Mac. It sleeps until something changes.
- **Private:** no telemetry and no account. It talks to the Discord app on your PC, and to GitHub only to look for updates, which you can turn off.
- **Up to date:** new versions are offered in the app and install in one click.
- **Rotating statuses:** take turns between profiles, with a visible countdown.
- **Automatic:** show a profile with a program, or at set hours and days.
- **Live text:** time, CPU, RAM, battery, countdowns, random phrases.
- **Complete:** images, two buttons, party size, progress bar, and Playing, Listening, Watching or Competing.
- **CustomRP presets:** import your existing `.crp` files.

## Start

1. Get it from the [latest release](https://github.com/yoan-gilliand/PresenceLoop-Discord-RPC/releases/latest):
   - **Windows 10 and 11 (64-bit):** download `PresenceLoop.exe` and run it.
   - **macOS 13 or later (Apple silicon and Intel):** download `PresenceLoop-mac.zip`, open it, and move PresenceLoop to Applications. The app isn't registered with Apple, so the first launch is blocked: go to **System Settings > Privacy & Security** and choose **Open Anyway**.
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

## Command line (Windows)

`--profile "Name"`, `--next`, `--on`, `--off`, `--toggle`, `--quit`, `--tray`. These control the copy that is already running.
`--instance Name` runs a separate copy with its own settings, to show a second status.

## What it touches

- **Discord:** the local pipe or socket `discord-ipc-N`. Discord itself loads any images you link.
- **Settings:** `%APPDATA%\PresenceLoop\PresenceLoop.ini` on Windows, `~/Library/Application Support/PresenceLoop/PresenceLoop.ini` on the Mac. On Windows, to make it portable, put a file named `PresenceLoop.ini` next to the program.
- **Start-up:** one entry under your Windows user's `Run` key, or a Mac login item, only if you turn it on.
- **Running programs:** names only, only if a profile has a program rule.
- **Updates:** while **Check for updates** is on, it reads this project's latest release on GitHub at launch and once a day. It downloads and replaces the program only when you press **Update**, after checking the file against the release's SHA-256.
- **Browser:** opens Discord's Developer Portal when you press that button.

To remove it, turn off **Start with Windows** (or **Open at login**), quit, then delete the program and its settings folder.

## Build it yourself

**Mac:** install [Rust](https://rustup.rs) and Xcode's command line tools, then run `mac/build.sh`. The app is in `target/mac/`.

**Windows:** install [Rust](https://rustup.rs) and MinGW-w64 (which provides `gcc` and `windres`), then:

    cargo test --target x86_64-pc-windows-gnu
    cargo build --release --target x86_64-pc-windows-gnu

The program is then in `target/x86_64-pc-windows-gnu/release/`. The only dependency is Microsoft's `windows-sys`, which is just declarations of Windows functions.

| File | Role |
|---|---|
| `src/ui.rs`, `src/gfx.rs` | Windows interface and drawing |
| `mac/*.swift`, `src/ffi.rs` | Mac interface and its bridge to Rust |
| `src/state.rs` | What to show and when, shared by both |
| `src/rpc.rs` | Local connection to Discord |
| `src/update.rs` | Updates from GitHub releases |
| `src/live.rs` | Live text, rules, rotation, checks |
| `src/model.rs` | Profiles, settings, CustomRP import |
| `src/json.rs`, `src/sys_*.rs`, `src/pipe_*.rs` | JSON and system helpers |

Spacing follows the Fibonacci sequence; the constants are at the top of `src/ui.rs`.

## Publish a version

Change `version` in `Cargo.toml`, run `cargo build` once so that `Cargo.lock` follows, and push. Then open **Actions > Release > Run workflow**. It builds and publishes Windows and Mac together, and every installed copy will offer the update.

## Licence

[MIT](LICENSE)

---

PresenceLoop is an independent project, not affiliated with or endorsed by Discord Inc. CustomRP is a separate project by its own author.
