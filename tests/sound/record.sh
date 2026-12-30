#!/bin/sh
# Runs the sound test in Panic's Simulator and keeps what it gave in simulator.gz. The Simulator opens for a few seconds.
set -e; cd "$(dirname "$0")"; SDK=${PLAYDATE_SDK_PATH:-$HOME/Developer/PlaydateSDK}; D="$SDK/Disk/Data/net.pdemu.soundtest"; rm -f "$D/sound.bin" "$D/says.txt" "$D/done"
"$SDK/bin/Playdate Simulator.app/Contents/MacOS/Playdate Simulator" "$PWD/SoundTest.pdx" > /dev/null 2>&1 & P=$!
for i in $(seq 1 30); do sleep 1; [ -e "$D/done" ] && break; done; sleep 1; kill -9 $P
python3 - "$D" <<'P'
import gzip, struct, sys
f, s = (open(f"{sys.argv[1]}/{n}", "rb").read() for n in ("sound.bin", "says.txt")); open("simulator.gz", "wb").write(gzip.compress(struct.pack("<I", len(f)) + f + s, 9, mtime=0)); print(len(f) // 48036, "sounds")
P
