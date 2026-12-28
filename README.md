<p align="center"><img src="docs/logo.svg" width="110" alt="PresenceLoop logo"></p>
<h1 align="center">PresenceLoop - Custom Discord Rich Presence (RPC)</h1>
<p align="center">Show anything you want on your Discord profile: your own text, pictures, GIFs, timers and buttons.<br>
Free and open source, for Windows and Mac. No developer account needed.</p>
<p align="center">
<a href="https://github.com/yoan-gilliand/PresenceLoop-Discord-RPC/releases/latest"><img src="https://img.shields.io/github/v/release/yoan-gilliand/PresenceLoop-Discord-RPC?label=download&color=6FC795&labelColor=161616&style=for-the-badge" alt="Download the latest version"></a></p>
<p align="center"><a href="docs/guide.md">Guide</a> · <a href="#questions">Questions</a> · <a href="README.fr.md">Français</a></p>

![PresenceLoop, a custom Discord Rich Presence app: four statuses with switches, the Discord card in the middle, everything you can set on the right](docs/screenshot.png)

## Get started

| | Download from the [latest release](https://github.com/yoan-gilliand/PresenceLoop-Discord-RPC/releases/latest) | Then |
|---|---|---|
| **Windows** 10, 11 | `PresenceLoop.exe` | Run it. There is nothing to install. |
| **Mac** macOS 13 or later | `PresenceLoop-mac.zip` | Open it and move the app to Applications. The first launch is blocked: allow it in **System Settings > Privacy & Security > Open Anyway**. |

1. Open Discord on the same computer.
2. Click your card and type.
3. Your friends see it right away, on their computer or phone.

## What you can do

- **Several statuses at once.** Each one has a switch. Turn on up to three, and all three show on your profile. Discord allows one **Playing** among them.
- **Or one after the other.** Set some to **In turn** and they share one card, from every 5 seconds to every day.
- **Pictures and GIFs** from any link, with a second small one on top.
- **Playing, Listening, Watching or Competing**, with your own title.
- **Any timer**: a countdown, a progress bar, or a number like 627:17:36.
- **Two buttons** that open your links.
- **Live text**: the time, a countdown to a date, your battery, a random line...
- **Only at the right moment**: with an app, at certain hours, on certain days.
- **9 languages**, dark and light.

![Pick a picture, type on the card, choose a timer, decide when it shows](docs/how.png)

<details><summary><b>See it on a Mac</b></summary>

![PresenceLoop on macOS](docs/screenshot-mac.png)

</details>

## Questions

**Do I need to create a Discord application?**
No. It works as soon as you open it. You can still use your own application ID if you have one.

**Is it safe?**
It never asks for your Discord token or password. It talks to the Discord app on your computer the way games do, has no telemetry, and all of its code is here. [Everything it connects to](docs/guide.md#what-it-touches)

**Is it heavy?**
No. It is a small native app, without a browser inside. It sleeps when there is nothing to change.

**Why can't I see my own buttons?**
Discord hides them from you. Your friends do see them.

**Nothing shows on my profile?**
Turn on activity sharing in Discord's **Activity Privacy** settings, and check that the Discord app is open on the same computer. The website is not enough.

**I come from CustomRP. Can I keep my presets?**
Yes, drop the `.crp` file on the window.

More in the [guide](docs/guide.md): live text, rules, shortcuts, command line, building it yourself.

## Help out

Found a bug or missing something? [Open an issue](https://github.com/yoan-gilliand/PresenceLoop-Discord-RPC/issues/new/choose). If you like PresenceLoop, a star helps others find it.

## Licence

[MIT](LICENSE). Independent project, not affiliated with or endorsed by Discord Inc.
