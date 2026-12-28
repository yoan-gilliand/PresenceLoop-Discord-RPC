#!/bin/bash
# Runs the built app against a pretend Discord and checks what it sends. Used by the automatic builds.
set -euo pipefail
cd "$(dirname "$0")/.."
work=$(mktemp -d)
cat > "$work/a.ini" <<'INI'
[settings]
rotation=1
rotate_seconds=60
show_on_launch=1
accent=8
banner=https://raw.githubusercontent.com/yoan-gilliand/PresenceLoop-Discord-RPC/redesign/tmpci/banner.jpg
language=1
theme=1
picture=https://raw.githubusercontent.com/yoan-gilliand/PresenceLoop-Discord-RPC/redesign/tmpci/ring.png
picture=https://raw.githubusercontent.com/yoan-gilliand/PresenceLoop-Discord-RPC/redesign/tmpci/eyebw.jpg
picture=https://raw.githubusercontent.com/yoan-gilliand/PresenceLoop-Discord-RPC/redesign/tmpci/blinds.jpg
picture=https://raw.githubusercontent.com/yoan-gilliand/PresenceLoop-Discord-RPC/redesign/tmpci/chrome.jpg
picture=https://raw.githubusercontent.com/yoan-gilliand/PresenceLoop-Discord-RPC/redesign/tmpci/lights.jpg
picture=https://raw.githubusercontent.com/yoan-gilliand/PresenceLoop-Discord-RPC/redesign/tmpci/rocket.jpg
picture=https://raw.githubusercontent.com/yoan-gilliand/PresenceLoop-Discord-RPC/redesign/tmpci/checker.jpg
picture=https://raw.githubusercontent.com/yoan-gilliand/PresenceLoop-Discord-RPC/redesign/tmpci/smoke.jpg
picture=https://raw.githubusercontent.com/yoan-gilliand/PresenceLoop-Discord-RPC/redesign/tmpci/cd.jpg
picture=https://raw.githubusercontent.com/yoan-gilliand/PresenceLoop-Discord-RPC/redesign/tmpci/heart.jpg

[profile]
name=⸝⸝ ✧
details=Watching a classic
state=back never
large_text=♡ ♡ ♡
large_image=https://raw.githubusercontent.com/yoan-gilliand/PresenceLoop-Discord-RPC/redesign/tmpci/eyebw.jpg
small_image=https://raw.githubusercontent.com/yoan-gilliand/PresenceLoop-Discord-RPC/redesign/tmpci/heart.jpg
type=1
time=8
elapsed=627:17:36
rotate=1

[profile]
name=with fire
details=it is going great
large_image=https://raw.githubusercontent.com/yoan-gilliand/PresenceLoop-Discord-RPC/redesign/tmpci/fire.jpg
type=0
time=3
rotate=1

[profile]
name=nothing
details=season 12
large_image=https://raw.githubusercontent.com/yoan-gilliand/PresenceLoop-Discord-RPC/redesign/tmpci/static.jpg
type=2
time=7
minutes=95
rotate=1

[profile]
name=3am again
details=on repeat
large_image=https://raw.githubusercontent.com/yoan-gilliand/PresenceLoop-Discord-RPC/redesign/tmpci/eclipse.jpg
type=1
button1_text=do not click
button1_url=example.com
INI
python3 mac/fake_discord.py "$TMPDIR/discord-ipc-0" > "$work/log" &
sleep 1
mkdir -p "${1:-$work}"
target/mac/PresenceLoop.app/Contents/MacOS/PresenceLoop --settings "$work/a.ini" --snapshot "${1:-$work}" &
app=$!
( sleep 60; kill $app 2>/dev/null ) &
wait $app
cat "$work/log"
grep -q '"details":"Watching a classic"' "$work/log"
grep -q '^op2' "$work/log" # said goodbye when quitting
