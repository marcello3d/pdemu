//! Emulates a Playdate in a browser: page.js gives it a program, and it gives back pictures, sound and how long each picture took.
mod decode; mod draw; mod inflate; mod json; mod layout; mod mp3; mod names; mod picture; mod run; mod sound; mod sprite; mod synth; mod system; mod text; mod translate;
use run::run;
static mut BOX: Vec<u8> = Vec::new();
/// Room for something from outside; the next call takes it.
#[allow(static_mut_refs)] fn boxed() -> &'static mut Vec<u8> { unsafe { &mut BOX } }
#[no_mangle] extern "C" fn room(n: usize) -> *mut u8 { let b = boxed(); b.clear(); b.resize(n, 0); b.as_mut_ptr() }
fn words(b: &[u8]) -> Vec<u32> { b.chunks_exact(4).map(|c| u32::from_le_bytes(c.try_into().unwrap())).collect() }
/// The room holds the program, unpacked, and behind it `relocs` numbers.
#[no_mangle] extern "C" fn load(len: usize, size: u32, relocs: usize, entry: u32) { std::panic::set_hook(Box::new(|i| run::stop(&i.to_string()))); let b = std::mem::take(boxed()); run().load(&b[..len], size, &words(&b[len..len + relocs * 4]), entry) }
#[no_mangle] extern "C" fn made() -> *const u8 { run().made.as_ptr() }
#[no_mangle] extern "C" fn made_len() -> usize { run().made.len() }
#[no_mangle] extern "C" fn table_len() -> u32 { run().table() }
#[no_mangle] extern "C" fn functions() -> usize { run().functions }
/// The room holds a name of `n` bytes and then the file. `own`: something the program wrote itself in an earlier life.
#[no_mangle] extern "C" fn file(n: usize, own: bool) { let b = std::mem::take(boxed()); let name = String::from_utf8_lossy(&b[..n]).into_owned(); if own { &mut run().kept } else { &mut run().given }.insert(name, b[n..].to_vec()); }
#[no_mangle] extern "C" fn begin(entry: u32) { run().made = vec![]; run().begin(entry) }
#[no_mangle] extern "C" fn picture() -> f64 { run().picture() }
#[no_mangle] extern "C" fn wait(ms: f64) { run().wait(ms) }
#[no_mangle] extern "C" fn event(entry: u32, what: u32) { run().event(entry, what) }
/// Seconds since 2000, where the player is.
#[no_mangle] extern "C" fn clock(t: f64) { run().epoch = t }
/// What the program was started with: only after it started itself anew.
#[no_mangle] extern "C" fn args() { let b = std::mem::take(boxed()); run().args = String::from_utf8_lossy(&b).into_owned() }
#[no_mangle] extern "C" fn message() { let b = std::mem::take(boxed()); run().message(&String::from_utf8_lossy(&b)) }
#[no_mangle] extern "C" fn strict() { run().strict = true }
#[no_mangle] extern "C" fn micros() -> f64 { run().micros() }
#[no_mangle] extern "C" fn cycles() -> f64 { run().cycles() }
#[no_mangle] extern "C" fn spent() -> *const f64 { run().spent.as_ptr() }
#[no_mangle] extern "C" fn frame() -> u32 { run().shown() }
#[no_mangle] extern "C" fn buttons(held: u32) { let r = run(); r.down |= held & !r.held; r.up |= r.held & !held; r.held = held; }
#[no_mangle] extern "C" fn crank(angle: f32, docked: bool) { let r = run(); r.crank = angle; r.docked = docked }
/// Hands over the sound made since the last time: pairs of numbers, left and right.
#[no_mangle] extern "C" fn sound() -> *const i16 { let r = run(); let b = boxed(); b.clear(); for v in r.sound.drain(..) { b.extend(v.to_le_bytes()) } b.as_ptr() as *const i16 }
#[no_mangle] extern "C" fn room_len() -> usize { boxed().len() }
#[no_mangle] extern "C" fn choose(k: usize, v: i32) { run().choose(k, v) }
/// For tests: a clock that stands still, in microseconds. The first time also forgets what was before.
#[no_mangle] extern "C" fn even(t: f64) { let r = run(); if r.even == 0. { r.start_over(t) } r.even = t }
fn give(v: Vec<u8>) -> *const u8 { let b = boxed(); *b = v; b.as_ptr() }
#[no_mangle] extern "C" fn menu() -> *const u8 { give(run().menu().into_bytes()) }
/// What the program has saved, if that changed since the last time; else the room is empty.
#[no_mangle] extern "C" fn saved() -> *const u8 { let r = run(); give(if std::mem::take(&mut r.changed) { r.saved() } else { vec![] }) }
/// How many pictures a second the program wants at most.
#[no_mangle] extern "C" fn rate() -> f64 { run().rate }
/// Everything takes this much longer than counted.
#[no_mangle] extern "C" fn pace(p: f64) { run().pace = p }
