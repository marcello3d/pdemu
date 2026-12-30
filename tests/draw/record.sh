#!/bin/sh
# Runs the drawing test in Panic's Simulator and keeps what it gave in simulator.gz. The Simulator opens for a few seconds.
set -e; cd "$(dirname "$0")"; SDK=${PLAYDATE_SDK_PATH:-$HOME/Developer/PlaydateSDK}; D="$SDK/Disk/Data/pdemu.drawtest"; rm -f "$D/frames.bin" "$D/says.txt" "$D/done"
"$SDK/bin/Playdate Simulator.app/Contents/MacOS/Playdate Simulator" "$PWD/DrawTest.pdx" > /dev/null 2>&1 & P=$!
for i in $(seq 1 40); do sleep 1; [ -e "$D/done" ] && break; done; sleep 1; kill -9 $P # it does not listen to a plain kill
python3 - "$D" <<'P'
import gzip, struct, sys
f, s = (open(f"{sys.argv[1]}/{n}", "rb").read() for n in ("frames.bin", "says.txt")); open("simulator.gz", "wb").write(gzip.compress(struct.pack("<I", len(f)) + f + s, 9, mtime=0)); print(len(f) // 12480, "screens")
P
