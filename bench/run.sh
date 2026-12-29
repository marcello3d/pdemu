#!/bin/sh
# Puts the speed test onto the plugged-in, unlocked Playdate, starts it there and keeps what it says in real.txt. Touches nothing else there.
set -e; cd "$(dirname "$0")"; talk() { python3 talk.py "$@"; }
disk() { V=$(find /Volumes -maxdepth 1 -name 'PLAYDATE*' | head -1); [ -n "$V" ] && [ -d "$V/Games" ]; }
port() { find /dev -maxdepth 1 -name 'cu.usbmodemPDU*' | head -1; }
if ! [ -n "$AGAIN" ]; then
  if ! disk; then [ -n "$(port)" ] || { echo "No Playdate found."; exit 2; }; talk datadisk 1 > /dev/null; for i in $(seq 1 30); do disk && break; sleep 1; done; disk || { echo "It did not show up as a disk."; exit 2; }; fi
  ls "$V/Games" > games-before.txt
  rsync -r --delete --exclude .DS_Store SpeedTest.pdx/ "$V/Games/SpeedTest.pdx/"; cmp SpeedTest.pdx/pdex.bin "$V/Games/SpeedTest.pdx/pdex.bin" && echo copied
  ls "$V/Games" | diff games-before.txt - || true; rm games-before.txt
  sync; diskutil eject "$V" > /dev/null; for i in $(seq 1 30); do [ -n "$(port)" ] && break; sleep 1; done; [ -n "$(port)" ] || { echo "Copied, but the Playdate has not come back yet."; exit 2; }; sleep 1
fi
talk "run /Games/SpeedTest.pdx" 25 "all done" > real.txt; grep -c '^@ ' real.txt; tail -1 real.txt
