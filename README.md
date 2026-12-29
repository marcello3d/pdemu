# pdemu

A Playdate emulator for the browser. Drop in a game written in C or Rust: its ARM code is translated to WebAssembly once, at the start, and then runs about as fast as on a real Playdate. While it runs, you see where the time goes.

**Try it: https://marcello.cellosoft.com/scratch/pdemu/**

## How it works

- **Translation** (`src/translate.rs`): every ARM function becomes a WebAssembly function, with the registers as local variables. No instruction is decoded while the game runs.
- **Timing**: the translated code also counts cycles. It follows pairs of instructions, wrongly guessed jumps, the 4 KB caches for code and for data, and writes that wait for memory. Each picture is shown only when a Playdate would have finished it.
- **The system** (`src/run.rs`, `src/draw.rs`): the functions that games ask the Playdate for. They are written from scratch from the SDK's headers. Nothing of Panic's firmware is in here.

## How exact it is

`bench/` is a small Playdate program with about 260 speed tests. The costs come from running it on a real Playdate (rev A). `bench/real.txt` has its numbers. Whole games took 1.35 times as long as the single costs add up to, so the website multiplies by that. With it, two versions of one 3D game came out right on average, and single places in it within about 10%. No other game has been measured, and no rev B.

## What does not work

- Games in Lua, also C games that start from Lua. They need the Playdate's own system.
- Games from the Catalog that are locked to a Playdate.
- The system's bitmaps, fonts, sprites, and most of its sound. Games have to draw their own picture for now. The page lists what a game asked for and did not get.

## Building

It needs Rust with the target `wasm32-unknown-unknown`.

```sh
./build.sh
python3 -m http.server -d site
```

Checks, with node: `any.mjs GAME.pdx` runs a game for a while and says what is missing. `same.mjs` compares every picture with `reference/cpu.c`, a separate, simple emulator in C. The speed test needs the Playdate SDK: `bench/build.sh`, `bench/run.sh`.

The sample game on the website, Coconut Island, is not part of this repository.

## License

zlib, see [LICENSE](LICENSE). Not made or endorsed by Panic. Playdate is a trademark of Panic Inc.
