#!/bin/sh
# Puts the emulator up at marcello.cellosoft.com/projects/2026/pdemu, where everybody can use it. "deploy.sh try" does everything but the last step.
# First it looks for anything private, also inside the packed program. If it finds something, nothing goes up.
set -e; cd "$(dirname "$0")"
rm -rf target/public; mkdir -p target/public/coconut target/public/train; cp site/*.html site/*.js site/social.png site/emulator.wasm target/public/; cp site/coconut/pdex.bin site/coconut/pdxinfo site/coconut/world.bin target/public/coconut/; cp site/train/* target/public/train/
python3 check.py target/public
[ "$1" = try ] && DRY=--dry-run
WRANGLER_HIDE_BANNER=true npx --yes wrangler deploy $DRY
