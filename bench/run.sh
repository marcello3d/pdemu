#!/bin/sh
# Puts the speed test onto the plugged-in, unlocked Playdate, starts it there and keeps what it says in real.txt. Touches nothing else there.
# "run.sh sound" does the same with the test of making sound. "run.sh system" does the same with the test of drawing, sprites and sound, and keeps it in system/real.txt.
set -e; cd "$(dirname "$0")"; APP=SpeedTest; TO=real.txt; [ "$1" = system ] && { APP=SystemSpeed; TO=system/real.txt; }; [ "$1" = sound ] && { APP=SoundSpeed; TO=sound/real.txt; }; talk() { python3 talk.py "$@"; }
disk() { V=$(find /Volumes -maxdepth 1 -name 'PLAYDATE*' | head -1); [ -n "$V" ] && [ -d "$V/Games" ]; }
port() { find /dev -maxdepth 1 -name 'cu.usbmodemPDU*' | head -1; }
if ! [ -n "$AGAIN" ]; then
  if ! disk; then [ -n "$(port)" ] || { echo "No Playdate found."; exit 2; }; talk datadisk 1 > /dev/null; for i in $(seq 1 50); do disk && break; sleep 1; done; disk || { echo "It did not show up as a disk."; exit 2; }; fi
  ls "$V/Games" > games-before.txt
  rsync -r --delete --exclude .DS_Store $APP.pdx/ "$V/Games/$APP.pdx/"; cmp $APP.pdx/pdex.bin "$V/Games/$APP.pdx/pdex.bin" && echo copied
  ls "$V/Games" | diff games-before.txt - || true; rm games-before.txt
  sync; diskutil eject "$V" > /dev/null; for i in $(seq 1 30); do [ -n "$(port)" ] && break; sleep 1; done; [ -n "$(port)" ] || { echo "Copied, but the Playdate has not come back yet."; exit 2; }; sleep 1
fi
talk "run /Games/$APP.pdx" 90 "all done" > $TO; grep -c '^@ ' $TO; tail -1 $TO
