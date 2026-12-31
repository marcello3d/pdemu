# pdemu

A Playdate emulator for the browser. Drop in a game written in C or Rust: its ARM code is translated to WebAssembly once, at the start, and then runs about as fast as on a real Playdate. While it runs, you see where the time goes.

**Try it: https://marcello.cellosoft.com/projects/2026/pdemu/**

## How it works

- **Translation** (`src/translate.rs`): every ARM function becomes a WebAssembly function, with the registers as local variables. No instruction is decoded while the game runs.
- **Timing**: the translated code also counts cycles. It follows pairs of instructions, wrongly guessed jumps, the 4 KB caches for code and for data, and writes that wait for memory. Each picture is shown only when a Playdate would have finished it.
- **The system** (`src/run.rs`, `src/draw.rs`, `src/picture.rs`, `src/text.rs`, `src/sprite.rs`, `src/sound.rs`): the functions that games ask the Playdate for. They are written from scratch from the SDK's headers. Nothing of Panic's firmware is in here, only one font.

## How exact it is

`bench/` is a small Playdate program with about 260 speed tests. The costs come from running it on a real Playdate (rev A). `bench/real.txt` has its numbers. Whole games took 1.35 times as long as the single costs add up to, so the website multiplies by that. With it, two versions of one 3D game came out right on average, and single places in it within about 10%. No other game has been measured, and no rev B. `bench/system` does the same for the system's drawing, text, sprites and sound, with about 700 tests; these times are not multiplied. `bench/sound` does it for making sound: the costs were fitted to its 55 tests, and half of them come out within 3%, nine in ten within 11%. An MP3 in stereo takes about half of a real Playdate's time. A real Playdate differs from itself by 3 to 14% from one run to the next. Half of the tests come out within 9%, three in four within 22%. Five pictures drawn the way games draw them were kept out of the fitting: four are within 6%, the one with sprites is 18% too fast. Text gets slower on a real Playdate once a program has asked for the bitmaps of its letters; the emulator leaves that out. Reading files is a rough guess, apart from opening them, and no whole game that draws with the system has been compared.

## What does not work

- Games in Lua, also C games that start from Lua. They need the Playdate's own system.
- Games from the Catalog that are locked to a Playdate.
- Video streams, the microphone, scoreboards and the network. Sprites, polygons, tile maps, videos, sound files, MP3 music, synthesizers, sequences and effects do work. MP3s with intensity stereo, a rare kind, are untested. The page lists what a game asked for and did not get.

## Building

It needs Rust with the target `wasm32-unknown-unknown`.

```sh
./build.sh
python3 -m http.server -d site
```

Checks, with node: `tests/draw/compare.mjs` draws bitmaps, text, shapes and sprites and compares them with what Panic's Simulator drew (`tests/draw/build.sh` builds it and needs the SDK, `record.sh` asks the Simulator again). `tests/draw/sound.mjs` compares sounds with what was packed. `tests/sound/compare.mjs` compares synthesizers, sequences, effects and MP3s with the Simulator (`tests/sound/mp3/make.sh` made the MP3s, with ffmpeg); what still differs, and why, is in its `known.json`. `any.mjs GAME.pdx` runs a game for a while and says what is missing. `same.mjs` compares every picture with `reference/cpu.c`, a separate, simple emulator in C. The speed tests need the Playdate SDK: `bench/build.sh`, then `bench/run.sh`, `bench/run.sh system` or `bench/run.sh sound` with a Playdate plugged in, and `bench/emulate.mjs` for the emulator's side. `bench/system/score.py` and `bench/sound/score.py` say how far apart the two are.

The sample game on the website, Coconut Island, is not part of this repository. The other, [Train to Ciampino](https://github.com/pomettini/ggj-2024) (`site/train`), is by Giorgio Pomettini, under the [MIT license](site/train/LICENSE).

## License

zlib, see [LICENSE](LICENSE). The font Asheville Sans 14 Light (`src/Asheville-Sans-14-Light.pft`) is by Panic, under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/), packed with their `pdc`. Not made or endorsed by Panic. Playdate is a trademark of Panic Inc.
