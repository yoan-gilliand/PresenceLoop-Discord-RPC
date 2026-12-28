#!/bin/bash
# Runs the built app against a pretend Discord and checks what it sends. Used by the automatic builds.
set -euo pipefail
cd "$(dirname "$0")/.."
work=$(mktemp -d)
cat > "$work/a.ini" <<'INI'
[settings]
rotate_seconds=60
theme=1
language=1
accent=8
picture=https://raw.githubusercontent.com/yoan-gilliand/PresenceLoop-Discord-RPC/main/docs/social-preview.png
check_updates=0
[profile]
title=Film night
app_id=123456789012345678
name=Cinema
details=Watching a classic
state=With friends
party_size=2
party_max=5
large_image=https://raw.githubusercontent.com/yoan-gilliand/PresenceLoop-Discord-RPC/main/docs/social-preview.png
small_image=star
button1_text=My list
button1_url=example.com
type=2
time=7
minutes=95
show=on
[profile]
title=Coding
app_id=123456789012345678
details=Building something
programs=code.exe
show=turn
[profile]
title=Music
details=Lo-fi mix
show=turn
[profile]
title=Evening
programs=Not A Real App
show=on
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
# A second status at the same time, over a line and an application of its own.
grep -q '"details":"Lo-fi mix"' "$work/log"
[ "$(grep -c ' op0 ' "$work/log")" = 2 ]
[ "$(grep -c ' op2 ' "$work/log")" = 2 ] # both said goodbye when quitting
