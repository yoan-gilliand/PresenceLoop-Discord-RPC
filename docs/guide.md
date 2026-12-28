# PresenceLoop guide

[Français](guide.fr.md) · [Back to the start](../README.md)

## Pictures

Paste a link to an image or a GIF. Pictures you have used stay in the picker. To take one out, point at it and press the cross; statuses that use it keep it.

- Discord only accepts links, so a file on your computer has to be online first.
- Links copied from a Discord chat stop working after a day.
- To use uploaded files instead, create your own application in [Discord's Developer Portal](https://discord.com/developers/applications), add them under **Rich Presence > Art Assets**, and paste its **Application ID** (never a token or secret) in **More > Discord app ID**. They then appear in the picker.
- The preview can't show every format, such as WebP on Windows. Discord may still display it.

## Your banner

Discord doesn't tell apps about your banner, so the preview shows a blur of your profile picture. Click the banner to use the real one: Discord opens in your browser and asks for your permission to read your basic profile. PresenceLoop asks one question, gives the access back and keeps only the banner's address. If you change your banner later, press the button again.

Discord offers no way to read your custom status (the text bubble) or whether you are online, so the preview can't show them.

## Several statuses

Each status has a switch in the list. For the selected one, the right side of the window offers three choices:

- **On**: it is on Discord, next to the others that are on.
- **In turn**: it shares one card with the others set to **In turn**, one after the other. Set how long each one stays with − and +, or click the time and type `45`, `1m30` or `2h` (5 seconds at least). They wait while you are changing the one that is showing.
- **Off**: it isn't on Discord.

PresenceLoop shows three cards at most: that is how many Discord applications it comes with, and Discord shows one card for each. Statuses that take turns count as one. If more are on, the first ones in the list win.

Discord also shows a single **Playing** card at a time, whatever the program. If several of your statuses are **Playing**, the first one that is on gets it, and the others say **Not showing**: give them another activity. A game that Discord detects by itself may be hidden by a **Playing** status, or hide it.

| Mouse | Keyboard | Action |
|---|---|---|
| Click | Arrows | Select, without showing it |
| Switch | Enter or Space | Turn it on or off |
| Drag | Alt+Up / Alt+Down | Reorder |
| Right-click | Menu key | All actions, such as **Show only this one** |
| | F2, Ctrl+D, Del | Rename, duplicate, delete |

The keyboard column is for Windows. **Pause** takes everything off Discord until you press **Resume**.

## When it shows

**When it shows** ties a status that is on, or in turn, to an app, hours or days. The rest of the time it stays hidden. Tick only the days you want; none ticked means any day, and a night such as 22:00-02:00 belongs to the day on which it begins.

## What Discord shows

Checked in the Discord app on a Mac in December 2026:

| | Playing | Listening | Watching | Competing |
|---|---|---|---|---|
| Lines under the title | 3 | 3 | 2 | 3 |
| Timer counting up | yes | yes | yes | yes |
| Countdown | yes | no | yes | yes |
| Progress bar | no | yes | yes | no |
| Group size | yes | no | no | no |

- Discord always shows a timer. **Stuck at 0:00** is the closest to none.
- Without a picture, it shows your Discord app's icon.
- In the member list, your custom status takes the place of the text under your name.
- Discord refuses the other types, such as Streaming.
- It shows several cards only if they come from different applications and have different names. PresenceLoop takes care of both.
- With several cards, the member list shows one and a small "+1".

## Live text

Use **Insert live text**, or type: `{time}` `{time12}` `{date}` `{weekday}` `{day}` `{month}` `{year}` `{greeting}` `{cpu}` `{ram}` `{battery}` `{uptime}` `{shown}` `{countdown:2027-12-25}` `{days:2027-12-25}` `{since:2020-01-01}` `{random:one|two|three}`

## Coming from CustomRP

Save your preset in CustomRP, then drop the `.crp` file on the window. Quit CustomRP first so you don't show two statuses.

## Nothing shows?

Turn on activity sharing in Discord's Activity Privacy settings. Discord hides your own buttons from you; your friends do see them.

## Command line (Windows)

`--profile "Name"`, `--next`, `--on`, `--off`, `--toggle`, `--quit`, `--tray`. These control the copy that is already running.
`--profile` switches the other statuses off. `--instance Name` runs a separate copy with its own settings.

## What it touches

- **Discord app:** the local pipe or socket `discord-ipc-N`. It never asks you for a token.
- **Pictures:** while the window is open, the preview loads your picture links from their sites, and your profile picture and uploaded pictures from Discord. Turn off **Load pictures** to prevent it.
- **Updates:** while **Check for updates** is on, it reads this project's latest release on GitHub at launch, every six hours, and when you open the window. When it finds a new version right after launch, the window opens to offer it. It downloads and replaces the program only when you press **Update now**, after checking the file against the release's SHA-256.
- **Settings:** `%APPDATA%\PresenceLoop\PresenceLoop.ini` on Windows, `~/Library/Application Support/PresenceLoop/PresenceLoop.ini` on the Mac. On Windows, to make it portable, put a file named `PresenceLoop.ini` next to the program.
- **Start-up:** one entry under your Windows user's `Run` key, or a Mac login item, only if you turn it on.
- **Running programs:** their names, for app rules, and window titles only to list open apps when you choose one.

To remove it, turn off **Start with the computer**, quit, then delete the program and its settings folder.

## Build it yourself

**Mac:** install [Rust](https://rustup.rs) and Xcode's command line tools, then run `mac/build.sh`. The app is in `target/mac/`.

**Windows:** install [Rust](https://rustup.rs) and MinGW-w64 (which provides `gcc` and `windres`), then:

    cargo test --target x86_64-pc-windows-gnu
    cargo build --release --target x86_64-pc-windows-gnu

The only dependency is Microsoft's `windows-sys`, which is just declarations of Windows functions.

| File | Role |
|---|---|
| `src/ui.rs`, `src/gfx.rs`, `src/img.rs` | Windows interface, drawing and pictures |
| `mac/*.swift`, `src/ffi.rs` | Mac interface and its bridge to Rust |
| `src/state.rs` | What to show and when, shared by both |
| `src/rpc.rs` | Local connections to Discord |
| `src/account.rs` | The one-time question about your banner |
| `src/live.rs` | Live text, rules, turns, checks |
| `src/model.rs` | Statuses, settings, CustomRP import |
| `src/lang.rs`, `src/lang/` | Languages, one text per line |
| `src/update.rs` | Updates from GitHub releases |

**Other Discord applications:** the three built-in IDs are in `src/state.rs`. To replace the first one in the automatic builds, set `DISCORD_APP_ID` under **Settings > Secrets and variables > Actions**, as a variable or a secret. The ID is public in any case. For the banner button, open that application's **OAuth2** page, turn on **Public Client** and add the redirect `http://127.0.0.1:47823/callback`.

## Publish a version

Change `version` in `Cargo.toml` and `res/app.rc`, run `cargo build` once so that `Cargo.lock` follows, and push. Then open **Actions > Release > Run workflow**. Every installed copy will offer the update.
