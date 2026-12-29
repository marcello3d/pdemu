#!/bin/sh
# Builds the emulator: site/emulator.wasm
set -e; cd "$(dirname "$0")"; mkdir -p site
RUSTFLAGS="-C target-feature=+simd128 -C link-arg=--global-base=44040192 -C link-arg=-zstack-size=8323072 -C link-arg=--growable-table --remap-path-prefix=$PWD=emulator --remap-path-prefix=$HOME=home" $GENTLY cargo build --release --offline --target wasm32-unknown-unknown
cp target/wasm32-unknown-unknown/release/pd_emulator.wasm site/emulator.wasm; ls -l site/emulator.wasm
