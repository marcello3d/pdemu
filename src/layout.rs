//! Where everything lies in the browser's memory. An address of the emulated program is the address here, so that reading needs no detour.
/// The program itself. Up to here lies the stack of the translator.
pub const AT: u32 = 0x80_0000;
/// What the program asks for while it runs. The Playdate has 16 MB for both.
pub const HEAP: u32 = 0x180_0000;
pub const HEAP_END: u32 = 0x280_0000;
/// Which lines are in the fast memory: code 64 x 2, data 32 x 4 numbers. Then a guess for every jump, and tables of costs.
pub const ITAG: u32 = HEAP_END;
pub const DTAG: u32 = ITAG + 0x400;
pub const GUESS: u32 = ITAG + 0x1000;
pub const COSTS: u32 = GUESS + 0x8_0000;
pub const COSTS_END: u32 = COSTS + 0x4_0000;
/// From here on memory is fast: the small stack, and the picture.
pub const FAST: u32 = 0x290_0000;
pub const TCM: u32 = FAST;
pub const STACK: u32 = TCM + 0x9b80;
pub const FRAME: u32 = FAST + 0x4_0000;
/// The system's functions: so many tables of 128.
pub const TABLES: u32 = 32;
