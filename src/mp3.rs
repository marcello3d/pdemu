//! MP3: unpacking it as the standard (ISO 11172-3 and 13818-3, layer III) says.
use std::{f32::consts::{PI, SQRT_2}, sync::OnceLock};
/// The codes for two or four numbers, in order: the length as a letter from a on, then the numbers. Each code follows from the ones before.
const CODES: [&str; 17] = [
    "c11c01b10a00",
    "f22f02e12e21e20c11c01c10a00",
    "f22f02e12e21e20c10b11b01b00",
    "h33h23g32f31g13g03g30g22f12f21f02f20c11c01c10a00",
    "g33g03f23f32f30e13e31e22e02d12d21d20c01b11c10c00",
    "j55j45j54j53i35i44i25i52h15h51i05i34h50i43i33h24h42g14g41g40h04h23h32h03g13g31g30g22f12e21f02f20d11c01c10a00",
    "k55k54j45i53j35j44i25i52i05h15h51i34i43i50i33h24h42h14g41h04h40h23h32h13h31h03h30f22f02f20d12d21b11c01c10b00",
    "i55i45h35h53i54i05h44h25h52h15g51g34g43h50h04g24g42g33g40f14f41f23f32e13e31f03f30e22e02d12d21d20c11c01c10c00",
    "k77k67k76k57k75k66j47j74j56j65j37j73j46k55k54j63i27i72j64j07i70i62j45j35i06j53j44h17h71i36i26j25j52i15i51j34j43h16h61h60i05i50i24i42i33i04h14h41h40h23h32h03g13g31g30g22f12f21f02f20d11c01c10a00",
    "j77j67j76j75j66j47j74k57k55j56j65i37i73i46j45j54j35j53h27h72i64i07g71h17h70h36h63h60i44i25i52i05h15g62h26h06g16g61h51h34h50i43i33h24h42h14h41h04h40g23g32f13f31g03g30f22e21d12e02e20c11c01c10b00",
    "j77j67i76i57i75i66i47i74i65h56h37i73i55h27h72h46h64h17h71i07i70h36h63h45h54h44i06i05g26g62g61h16h60h35h53h25h52g15g51g34g43h50h04g24g42g14f33f41f23f32g40g03f30e13e31e22d12d21e02e20d00c11c01c10",
    "sfesfcrfdqedpffpefpdfpeepcfpdepbfpfbpcepdcqafqe9oecoddpfapcdobeoebo9fof9oeaobdodbo8fof8occpaep9eo8ep7fp7enf7ndaoadobcocbof6n6fne8n5fn9dnd9nf5ne7nacnbbn4fnf4ocaoe6nf3m3fn8dnd8m2fmf2n6en9cm0fnc9n5emabn7dnd7m4enc8nd6m3emb9n9bnaal1flf1lf0mbame5me4m8cm6dme3le2m2em0el1ele1me0m5dmd5m7cmc7m4dm8bmb8md4m9ama9m6clc6l3dmd3m7bl2dld2l1dlb7m5cmc5m99m7alc3ma7m97l4bkd1l0dld0l8ala8l4clc4l6blb6k3ck2ckc2k5blb5l89k1ckc1l98l0ckc0lb4l6ala6l79k3bkb3l88l5ak2bla5l69ka4l78l87k94l77l76jb2j1bjb1k0bkb0k96k4ak3aka3k59k95j2aja2j1aja1k0ak68ja0k86k49j93k39k58k85k67j29j92k57k75j38j83k66k47k74k56k65k73i19i91j09j90j48j84j72k46k64i28i82i18j37j27i17i71j55j07j70j36j63j45j54j26j62j35h81i08i80i16i61i06i60j53j44i25i52i05h15h51i34i43i50i24i42i33h14g41h04h40h23h32g13g31g03g30g22f12f21f02f20d11d01c10a00",
    "mffmefmfemdfleemfdmcfmfcmdemedmbflfbmcemeclddlaflfalbeleblcdldcl9flf9lealbdldbl8flf8lccl9ele9l7flf7ladldalbcl6fmaem0fkcbkf6l8ele8l5fl9dkf5k7eke7kackcakbbld9l8dk4fkf4k3fkf3kd8ke6k2fkf2l6elf0k1fkf1k9ckc9k5ekabkbake5k7dkd7k4eke4k8ckc8k3ek6dkd6ke3k9bkb9k2ekaake2k1eke1l0ele0k5dkd5k7ckc7k4dk8bjd4kb8k9aka9k6ckc6k3djd3jd2k2dk0dj1dj7bjb7jd1k5ckd0jc5j8aja8j4cjc4j6bjb6k99k0cj3cjc3j7aja7ja6kc0k0bic2j2cj5bjb5j1cj89j98jc1j4bjb4j6aj3bj79ib3j97j88j2bj5aib2ja5j1bib1jb0j69j96j4aja4j78j87j3aia3i59i95i2aia2i1aia1j0aja0i68i86i49i94i39i93j77j09i58i85i29i67i76i92h91i19i90i48i84i57i75i38i83i66i47h28h82h18h81i74i08i80i56i65i37i73i46h27h72h64h17h55h71i07i70h36h63h45h54h26h62h16i06i60h35g61h53h44g25g52g15g51h05h50g34g43g24g42g33f41g14g04f23f32g40g03f13f31f30e22e12e21e02e20c11d01d10c00",
    "kefkfekdfkfdkcfkfckbfkfbjafkfak9fkf9kf8j8fj7fjf7j6fjf6hffj5fjf5i4fif4if3if0j3fpceqecqddodeoe9peapd9neeoedoebnbencdodcodbnaenccoadodao7eoacncaoc9o7dn5embdhf2i2fi0fh1fhf1m9enbcncbn8ene8n9dne7nbbn8dnd8n6eme6m9cnabnbane5nd7m4ene4n8cmc8m3em6dnd6n9bnb9naame1md4nb8na9m7bnb7nd0le3m0eme0m5dmd5m7cmc7m4dm8bm9am6cmc6m3dm5cmc5l0dm8ama8m99m4cmb6m7al3cm5bm89l1clc0m98m79ke2l2el1eld3l2dld2ld1l3bm97m88k1dlc4l6blc3la7k2clc2lb5lc1l0cl4blb4l6ala6kb3l5ala5k2bkb2k1bkb1l0blb0l69l96l4ala4l78l87ka3l3al59k2al95l68ka1l86l77k94l49l57k67ja2j1ak0aka0k39k93k58k85j29j92k76k09j19j91k90k48k84k75k38k83k66k28j82k47k74j18j81j80k08k56j37j73k65k46j27j72k64k55j07i17i71j70j36j63j45j54j26i62i16i61j06j60i53j35j44i25i52h51i15i05i34i43i50i24i42i33h14h41i04i40h23h32g13g31h03h30g22f12f21f02f20d11d01c10a00",
    "hefhfehdfhfdhcfhfchbfhfbgfahafh9fgf9gf8h8fh7fgf7g6fgf6g5fgf5g4fgf4g3fgf3g2fgf2gf1h1fhf0i0fkeekdekedkcekeckddkbekebkcdkdckaekeakbdkdbkcck9eke9kadkdakbckcbk8eke8k9dkd9k7eke7kacdffkcakbbk8dkd8l0ele0k0dje6k6ek9cjc9j5ejbaje5kabk7djd7je4j8cjc8k4ek2ej3ej6djd6je3j9bjb9jaaje2j1eje1j5djd5j7cjc7j4dj8bjb8jd4j9aja9j6cjc6j3djd3j2djd2j1dj7bjb7jd1j5cjc5j8aja8j99j4cjc4j6bjb6kd0k0cj3cjc3j7aja7j2cjc2j5bjb5j1cj89j98jc1j4bkc0k0bj3bkb0k0aj1aib4j6aja6j79j97ka0k09j90ib3i88j2bj5aib2ja5j1bjb1j69i96ia4j4aj78i87i3aia3i59i95i2aia2ia1i68i86i77i49i94i39i93i58i85i29i67i76i92i19i91i48i84i57i75i38i83i66i28i82i18i47i74i81j08j80i56i65i17j07j70h73i37i27h72h46h64h55h71h36h63h45h54h26h62h16h61i06i60h35h53h44h25h52h15i05i50g51h34h43g24g42g33g14g41h04h40g23g32f13f31g03g30f22e12e21f02f20d11d01d10d00",
    "f0bf0ff0df0ef07f05e09e06e03e0ae0cd02d01d04d08a00",
    "d0fd0ed0dd0cd0bd0ad09d08d07d06d05d04d03d02d01d00",
];
/// Which of them goes with a number in the file. The last two are for four numbers.
const WHICH: [u8; 34] = [255, 0, 1, 2, 255, 3, 4, 5, 6, 7, 8, 9, 10, 11, 255, 12, 13, 13, 13, 13, 13, 13, 13, 13, 14, 14, 14, 14, 14, 14, 14, 14, 15, 16];
const EXTRA: [u8; 32] = [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 2, 3, 4, 6, 8, 10, 13, 4, 5, 6, 7, 8, 9, 11, 13];
/// Where the bands begin, for 22050, 24000, 16000, 44100, 48000, 32000, 11025, 12000 and 8000 samples a second.
const LONG: [[u16; 23]; 9] = [[0, 6, 12, 18, 24, 30, 36, 44, 54, 66, 80, 96, 116, 140, 168, 200, 238, 284, 336, 396, 464, 522, 576], [0, 6, 12, 18, 24, 30, 36, 44, 54, 66, 80, 96, 114, 136, 162, 194, 232, 278, 332, 394, 464, 540, 576], [0, 6, 12, 18, 24, 30, 36, 44, 54, 66, 80, 96, 116, 140, 168, 200, 238, 284, 336, 396, 464, 522, 576], [0, 4, 8, 12, 16, 20, 24, 30, 36, 44, 52, 62, 74, 90, 110, 134, 162, 196, 238, 288, 342, 418, 576], [0, 4, 8, 12, 16, 20, 24, 30, 36, 42, 50, 60, 72, 88, 106, 128, 156, 190, 230, 276, 330, 384, 576], [0, 4, 8, 12, 16, 20, 24, 30, 36, 44, 54, 66, 82, 102, 126, 156, 194, 240, 296, 364, 448, 550, 576], [0, 6, 12, 18, 24, 30, 36, 44, 54, 66, 80, 96, 116, 140, 168, 200, 238, 284, 336, 396, 464, 522, 576], [0, 6, 12, 18, 24, 30, 36, 44, 54, 66, 80, 96, 116, 140, 168, 200, 238, 284, 336, 396, 464, 522, 576], [0, 12, 24, 36, 48, 60, 72, 88, 108, 132, 160, 192, 232, 280, 336, 400, 476, 566, 568, 570, 572, 574, 576]];
const SHORT: [[u16; 14]; 9] = [[0, 4, 8, 12, 18, 24, 32, 42, 56, 74, 100, 132, 174, 192], [0, 4, 8, 12, 18, 26, 36, 48, 62, 80, 104, 136, 180, 192], [0, 4, 8, 12, 18, 26, 36, 48, 62, 80, 104, 134, 174, 192], [0, 4, 8, 12, 16, 22, 30, 40, 52, 66, 84, 106, 136, 192], [0, 4, 8, 12, 16, 22, 28, 38, 50, 64, 80, 100, 126, 192], [0, 4, 8, 12, 16, 22, 30, 42, 58, 78, 104, 138, 180, 192], [0, 4, 8, 12, 18, 26, 36, 48, 62, 80, 104, 134, 174, 192], [0, 4, 8, 12, 18, 26, 36, 48, 62, 80, 104, 134, 174, 192], [0, 8, 16, 24, 36, 52, 72, 96, 124, 160, 162, 164, 166, 192]];
/// The first half of the window. The second is the same backwards.
const WINDOW: [i32; 257] = [0, -1, -1, -1, -1, -1, -1, -2, -2, -2, -2, -3, -3, -4, -4, -5, -5, -6, -7, -7, -8, -9, -10, -11, -13, -14, -16, -17, -19, -21, -24, -26, -29, -31, -35, -38, -41, -45, -49, -53, -58, -63, -68, -73, -79, -85, -91, -97, -104, -111, -117, -125, -132, -139, -147, -154, -161, -169, -176, -183, -190, -196, -202, -208, 213, 218, 222, 225, 227, 228, 228, 227, 224, 221, 215, 208, 200, 189, 177, 163, 146, 127, 106, 83, 57, 29, -2, -36, -72, -111, -153, -197, -244, -294, -347, -401, -459, -519, -581, -645, -711, -779, -848, -919, -991, -1064, -1137, -1210, -1283, -1356, -1428, -1498, -1567, -1634, -1698, -1759, -1817, -1870, -1919, -1962, -2001, -2032, -2057, -2075, -2085, -2087, -2080, -2063, 2037, 2000, 1952, 1893, 1822, 1739, 1644, 1535, 1414, 1280, 1131, 970, 794, 605, 402, 185, -45, -288, -545, -814, -1095, -1388, -1692, -2006, -2330, -2663, -3004, -3351, -3705, -4063, -4425, -4788, -5153, -5517, -5879, -6237, -6589, -6935, -7271, -7597, -7910, -8209, -8491, -8755, -8998, -9219, -9416, -9585, -9727, -9838, -9916, -9959, -9966, -9935, -9863, -9750, -9592, -9389, -9139, -8840, -8492, -8092, -7640, -7134, 6574, 5959, 5288, 4561, 3776, 2935, 2037, 1082, 70, -998, -2122, -3300, -4533, -5818, -7154, -8540, -9975, -11455, -12980, -14548, -16155, -17799, -19478, -21189, -22929, -24694, -26482, -28289, -30112, -31947, -33791, -35640, -37489, -39336, -41176, -43006, -44821, -46617, -48390, -50137, -51853, -53534, -55178, -56778, -58333, -59838, -61289, -62684, -64019, -65290, -66494, -67629, -68692, -69679, -70590, -71420, -72169, -72835, -73415, -73908, -74313, -74630, -74856, -74992, 75038];
const PRE: [u8; 22] = [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 3, 3, 3, 2, 0];
const BITS: [[u8; 16]; 2] = [[0, 0, 0, 0, 3, 1, 1, 1, 2, 2, 2, 3, 3, 3, 4, 4], [0, 1, 2, 3, 0, 1, 2, 3, 1, 2, 3, 1, 2, 3, 2, 3]];
const COUNTS: [[[u8; 4]; 3]; 6] = [[[6, 5, 5, 5], [9, 9, 9, 9], [6, 9, 9, 9]], [[6, 5, 7, 3], [9, 9, 12, 6], [6, 9, 12, 6]], [[11, 10, 0, 0], [18, 18, 0, 0], [15, 18, 0, 0]], [[7, 7, 7, 0], [12, 12, 12, 0], [6, 15, 12, 0]], [[6, 6, 6, 3], [12, 9, 9, 6], [6, 12, 9, 6]], [[8, 8, 5, 0], [15, 12, 9, 0], [6, 18, 9, 0]]];
struct Tables { codes: Vec<Vec<(u32, u8, u8)>>, d: Vec<f32>, turn: Vec<[f32; 32]>, wide: Vec<[f32; 18]>, narrow: Vec<[f32; 6]>, shape: [[f32; 36]; 4], power: Vec<f32> }
fn tables() -> &'static Tables {
    static T: OnceLock<Tables> = OnceLock::new();
    T.get_or_init(|| {
        let hex = |b: u8| if b > b'9' { b - b'a' + 10 } else { b - b'0' };
        let codes = CODES.iter().map(|s| { let mut at = 0u64; s.as_bytes().chunks(3).map(|q| { let n = q[0] - b'`'; let c = at as u32; at += 1 << (32 - n); (c, n, hex(q[1]) << 4 | hex(q[2])) }).collect() }).collect();
        let d = (0..512usize).map(|i| { let v = if i <= 256 { WINDOW[i] } else if i & 63 != 0 { -WINDOW[512 - i] } else { WINDOW[512 - i] }; v as f32 / 65536. }).collect();
        let wave = |i: usize, k: usize, n: f32| (PI / (2. * n) * (2. * i as f32 + 1. + n / 2.) * (2. * k as f32 + 1.)).cos(); let s = |i: f32, n: f32| (PI / n * (i + 0.5)).sin();
        let mut shape = [[0.; 36]; 4]; for i in 0..36 { let f = i as f32; shape[0][i] = s(f, 36.); shape[1][i] = match i { 0..=17 => s(f, 36.), 18..=23 => 1., 24..=29 => s(f - 18., 12.), _ => 0. }; shape[3][i] = match i { 0..=5 => 0., 6..=11 => s(f - 6., 12.), 12..=17 => 1., _ => s(f, 36.) }; if i < 12 { shape[2][i] = s(f, 12.) } }
        Tables { codes, d, turn: (0..64).map(|i| std::array::from_fn(|k| (((16 + i) * (2 * k + 1)) as f64 * std::f64::consts::PI / 64.).cos() as f32)).collect(), wide: (0..36).map(|i| std::array::from_fn(|k| wave(i, k, 36.))).collect(), narrow: (0..12).map(|i| std::array::from_fn(|k| wave(i, k, 12.))).collect(), shape, power: (0..8207).map(|i| (i as f64).powf(4. / 3.) as f32).collect() }
    })
}
/// Reads bit by bit. After the end there are only zeros.
#[derive(Clone, Copy)]
struct Bit<'a> { d: &'a [u8], at: usize }
impl Bit<'_> {
    fn look(&self) -> u32 { let k = self.at / 8; let mut v = 0u64; for i in 0..5 { v = v << 8 | self.d.get(k + i).copied().unwrap_or(0) as u64 } (v >> (8 - self.at % 8)) as u32 }
    fn get(&mut self, n: u32) -> u32 { if n == 0 { return 0 } let v = self.look() >> (32 - n); self.at += n as usize; v }
    fn code(&mut self, t: &[(u32, u8, u8)]) -> u8 { let v = self.look(); let c = t[t.partition_point(|c| c.0 <= v) - 1]; self.at += c.1 as usize; c.2 }
}
#[derive(Clone, Copy)]
struct Head { much: usize, first: bool, set: usize, rate: u32, size: usize, crc: bool, two: bool, middle: bool, lean: bool }
fn head(b: &[u8]) -> Option<Head> {
    if b.len() < 4 || b[0] != 255 || b[1] >> 5 != 7 || b[1] >> 1 & 3 != 1 { return None } let v = b[1] >> 3 & 3; let (k, r) = ((b[2] >> 4) as usize, (b[2] >> 2 & 3) as usize); if v == 1 || k == 0 || k == 15 || r == 3 { return None } let first = v == 3;
    let much = if first { [0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320] } else { [0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160] }[k]; let rate = [44100, 48000, 32000][r] >> [2, 0, 1, 0][v as usize]; let mode = b[3] >> 6; let ext = if mode == 1 { b[3] >> 4 & 3 } else { 0 };
    Some(Head { much, first, set: r + match v { 3 => 3, 2 => 0, _ => 6 }, rate, size: if first { 144 } else { 72 } * much * 1000 / rate as usize + (b[2] >> 1 & 1) as usize, crc: b[1] & 1 == 0, two: mode != 3, middle: ext & 2 != 0, lean: ext & 1 != 0 })
}
/// What a file says about one part of one channel.
#[derive(Clone, Copy, Default)]
struct Part { bits: usize, big: usize, gain: i32, pack: u32, kind: usize, mixed: bool, table: [usize; 3], less: [i32; 3], edge: [usize; 2], pre: bool, coarse: bool, fours: usize }
struct Voice { over: [[f32; 18]; 32], v: [f32; 1024], from: usize, scale: [u8; 40] }
pub struct Mp3 { /* how long it is, reckoned from the first frame as the system does */ pub secs: f64, data: Vec<u8>, frames: Vec<usize>, looked: usize, set: Head, kept: Vec<u8>, voices: Vec<Voice>, next: usize }
impl Mp3 {
    pub fn new(data: Vec<u8>) -> Option<Mp3> {
        let mut at = 0; if data.starts_with(b"ID3") && data.len() > 10 { at = 10 + data[6..10].iter().fold(0, |a, b| a << 7 | *b as usize) }
        let same = |a: &Head, b: &Head| a.set == b.set && a.two == b.two; let set = loop { if at + 4 > data.len() { return None } if let Some(h) = head(&data[at..]) { if data.get(at + h.size..).is_none_or(|d| d.len() < 4) || head(&data[at + h.size..]).is_some_and(|q| same(&h, &q)) { break h } } at += 1 };
        let secs = ((data.len() - at) as f64 * 8. / set.much as f64 / 1000. * set.rate as f64).floor() / set.rate as f64; let mut m = Mp3 { secs, data, frames: vec![], looked: at, set, kept: vec![], voices: vec![], next: 0 }; m.look(); (!m.frames.is_empty()).then_some(m)
    }
    pub fn rate(&self) -> u32 { self.set.rate }
    pub fn two(&self) -> bool { self.set.two }
    pub fn per(&self) -> usize { if self.set.first { 1152 } else { 576 } }
    /// How many bytes go with each sample.
    pub fn thick(&self) -> f64 { self.set.much as f64 * 125. / self.set.rate as f64 }
    pub fn count(&self) -> usize { self.frames.len() }
    pub fn add(&mut self, d: &[u8]) { self.data.extend_from_slice(d); self.look() }
    /// Finds the frames that are there as a whole.
    fn look(&mut self) { while self.looked + 4 <= self.data.len() { match head(&self.data[self.looked..]) { Some(h) if h.set == self.set.set && h.two == self.set.two => { if self.looked + h.size > self.data.len() { break } self.frames.push(self.looked); self.looked += h.size } _ => self.looked += 1 } } }
    /// Unpacks a frame. If it is not the next one, it begins a little earlier, since each needs the ones before.
    pub fn frame(&mut self, n: usize, out: &mut Vec<(i16, i16)>) {
        if n != self.next || self.voices.is_empty() { self.kept.clear(); self.voices = (0..2).map(|_| Voice { over: [[0.; 18]; 32], v: [0.; 1024], from: 0, scale: [0; 40] }).collect(); for k in n.saturating_sub(12)..n { self.one(k, out) } }
        self.one(n, out); self.next = n + 1;
    }
    fn one(&mut self, n: usize, out: &mut Vec<(i16, i16)>) {
        let per = self.per(); out.clear(); out.resize(per, (0, 0)); let Some(&at) = self.frames.get(n) else { return }; let Some(h) = head(&self.data[at..]) else { return }; let f = &self.data[at..at + h.size]; let chans = h.two as usize + 1; let t = tables();
        let from = 4 + 2 * h.crc as usize; let mut b = Bit { d: f, at: 8 * from }; let aside = from + match (h.first, h.two) { (true, true) => 32, (true, false) | (false, true) => 17, _ => 9 }; if aside > f.len() { return }
        let back = b.get(if h.first { 9 } else { 8 }) as usize; b.get(match (h.first, h.two) { (true, true) => 3, (true, false) => 5, (false, true) => 2, _ => 1 }); let mut again = [0; 2]; if h.first { for q in &mut again[..chans] { *q = b.get(4) } }
        let parts = 1 + h.first as usize; let mut all = [[Part::default(); 2]; 2]; let (long, short) = (&LONG[h.set], &SHORT[h.set]);
        for g in all.iter_mut().take(parts) { for p in g.iter_mut().take(chans) {
            p.bits = b.get(12) as usize; p.big = 2 * b.get(9) as usize; p.gain = b.get(8) as i32; p.pack = b.get(if h.first { 4 } else { 9 });
            if b.get(1) == 1 { p.kind = b.get(2) as usize; p.mixed = b.get(1) == 1; for k in 0..2 { p.table[k] = b.get(5) as usize } for k in 0..3 { p.less[k] = 8 * b.get(3) as i32 } p.edge = [if p.kind == 2 { if h.set == 8 { 72 } else { 36 } } else { long[8] as usize }, 576]; }
            else { for k in 0..3 { p.table[k] = b.get(5) as usize } let (a, c) = (b.get(4) as usize + 1, b.get(3) as usize + 1); p.edge = [long[a] as usize, long[(a + c).min(22)] as usize] }
            if h.first { p.pre = b.get(1) == 1 } p.coarse = b.get(1) == 1; p.fours = 32 + b.get(1) as usize;
        } }
        // The numbers may begin in what the frames before left over.
        let whole = self.kept.len() >= back; let mut d = self.kept[self.kept.len().saturating_sub(back)..].to_vec(); d.extend_from_slice(&f[aside..]); self.kept.extend_from_slice(&f[aside..]); let much = self.kept.len(); if much > 2048 { self.kept.drain(..much - 2048); }
        let mut b = Bit { d: &d, at: 0 };
        for g in 0..parts {
            let mut x = [[0f32; 576]; 2]; let mut last = [0; 2]; let mut layout: [Vec<(usize, usize, usize)>; 2] = [vec![], vec![]];
            for c in 0..chans {
                let p = &all[g][c]; let end = b.at + p.bits; if !whole { b.at = end; continue } let s = &mut self.voices[c].scale; let shorts = p.kind == 2; let longs = if !shorts { 22 } else if !p.mixed { 0 } else if h.first { 8 } else { 6 };
                // Each band: where it begins, how long it is, and which of the three short windows it belongs to.
                let bands = &mut layout[c]; for k in 0..longs { bands.push((long[k] as usize, (long[k + 1] - long[k]) as usize, 3)) } if shorts { for k in if p.mixed { 3 } else { 0 }..13 { for w in 0..3 { let (a, z) = (short[k] as usize, short[k + 1] as usize); bands.push((3 * a + w * (z - a), z - a, w)) } } }
                let mut pre = p.pre;
                if h.first {
                    let n = [BITS[0][p.pack as usize] as u32, BITS[1][p.pack as usize] as u32]; let mut k = 0;
                    if shorts { let (a, z) = if p.mixed { (17, 18) } else { (18, 18) }; for _ in 0..a { s[k] = b.get(n[0]) as u8; k += 1 } for _ in 0..z { s[k] = b.get(n[1]) as u8; k += 1 } }
                    else { for (j, (to, w)) in [(6, 0), (11, 0), (16, 1), (21, 1)].into_iter().enumerate() { if g == 1 && again[c] >> (3 - j) & 1 == 1 { k = to; continue } while k < to { s[k] = b.get(n[w]) as u8; k += 1 } } } s[k..].fill(0);
                } else {
                    let q = p.pack; let leans = h.lean && c == 1; let (row, n) = if leans { let q = q >> 1; match q { 0..=179 => (3, [q / 36, q % 36 / 6, q % 6, 0]), 180..=243 => { let q = q - 180; (4, [q >> 4, q >> 2 & 3, q & 3, 0]) } _ => { let q = q - 244; (5, [q / 3, q % 3, 0, 0]) } } }
                        else { match q { 0..=399 => (0, [(q >> 4) / 5, (q >> 4) % 5, q >> 2 & 3, q & 3]), 400..=499 => { let q = q - 400; (1, [(q >> 2) / 5, (q >> 2) % 5, q & 3, 0]) } _ => { let q = q - 500; pre = true; (2, [q / 3, q % 3, 0, 0]) } } };
                    let mut k = 0; for (j, m) in COUNTS[row][if !shorts { 0 } else if p.mixed { 2 } else { 1 }].into_iter().enumerate() { for _ in 0..m { s[k] = b.get(n[j]) as u8; k += 1 } } s[k..].fill(0);
                }
                // The numbers themselves: large ones in pairs, small ones in fours, then nothing.
                let mut is = [0i32; 580]; let mut i = 0; let big = p.big.min(576);
                while i < big { let k = p.table[if i < p.edge[0] { 0 } else if i < p.edge[1] { 1 } else { 2 }]; let w = WHICH[k]; if w != 255 && b.at < end { let v = b.code(&t.codes[w as usize]); for (j, v) in [v >> 4, v & 15].into_iter().enumerate() { let mut v = v as i32; if v == 15 && EXTRA[k] > 0 { v += b.get(EXTRA[k] as u32) as i32 } if v != 0 && b.get(1) == 1 { v = -v } is[i + j] = v } } i += 2 }
                while i + 4 <= 576 && b.at < end { let v = b.code(&t.codes[WHICH[p.fours] as usize]); let was = b.at; for j in 0..4 { if v >> (3 - j) & 1 == 1 { is[i + j] = 1 - 2 * b.get(1) as i32 } } if b.at > end || was > end { is[i..i + 4].fill(0); break } i += 4 }
                b.at = end; last[c] = is.iter().rposition(|v| *v != 0).map_or(0, |k| k + 1);
                for (k, &(from, n, w)) in bands.iter().enumerate() {
                    let less = (s[k] + if pre && w == 3 { PRE[k] } else { 0 }) as f32 * if p.coarse { 1. } else { 0.5 }; let g = ((p.gain - 210 - if w < 3 { p.less[w] } else { 0 }) as f32 / 4. - less).exp2() * 32768.;
                    for i in from..from + n { let v = is[i]; if v != 0 { x[c][i] = t.power[v.unsigned_abs() as usize] * g * v.signum() as f32 } }
                }
            }
            if h.two && (h.middle || h.lean) {
                let (l, r) = x.split_at_mut(1); let (l, r) = (&mut l[0], &mut r[0]); let mut done = [false; 576];
                if h.lean && h.first { // The right side is empty from some band on: there the numbers say how much of the left one goes to each side.
                    let bands = &layout[1]; let s = &self.voices[1].scale; let mut full = [false; 4]; let mut way = [7u8; 4];
                    for (k, &(from, n, w)) in bands.iter().enumerate().rev() { full[w] |= from < last[1] && r[from..from + n].iter().any(|v| *v != 0.); if full[w] { continue } let q = if from + n * if w < 3 { 3 - w } else { 1 } >= 576 { k.checked_sub(if w < 3 { 3 } else { 1 }).map_or(7, |k| s[k]) } else { s[k] }; way[w] = q; if q >= 7 { continue } let a = (q as f32 * PI / 12.).tan(); let a = if q == 6 { 1. } else { a / (1. + a) }; for i in from..from + n { done[i] = true; let v = l[i]; l[i] = v * a; r[i] = v * (1. - a) } }
                }
                if h.middle { for i in 0..576 { if !done[i] { let (a, b) = (l[i], r[i]); l[i] = (a + b) / SQRT_2; r[i] = (a - b) / SQRT_2 } } }
            }
            for c in 0..chans {
                let p = &all[g][c]; let x = &mut x[c]; let shorts = p.kind == 2; if shorts { let old = *x; for q in layout[c].iter().filter(|q| q.2 < 3) { let base = q.0 - q.2 * q.1; for i in 0..q.1 { x[base + 3 * i + q.2] = old[q.0 + i] } } }
                for k in 1..if !shorts { 32 } else if p.mixed { 2 } else { 1 } { for (i, a) in [-0.6f32, -0.535, -0.33, -0.185, -0.095, -0.041, -0.0142, -0.0037].into_iter().enumerate() { let s = 1. / (1. + a * a).sqrt(); let a = a * s; let (u, d) = (x[18 * k - 1 - i], x[18 * k + i]); x[18 * k - 1 - i] = u * s - d * a; x[18 * k + i] = d * s + u * a } }
                let voice = &mut self.voices[c]; let mut time = [[0f32; 32]; 18];
                for k in 0..32 {
                    let q = &x[18 * k..18 * k + 18]; let mut y = [0f32; 36]; let kind = if p.mixed && k < 2 { 0 } else { p.kind };
                    if q.iter().any(|v| *v != 0.) { if kind == 2 { for w in 0..3 { for i in 0..12 { y[6 + 6 * w + i] += (0..6).map(|j| q[3 * j + w] * t.narrow[i][j]).sum::<f32>() * t.shape[2][i] } } } else { for i in 0..36 { y[i] = q.iter().zip(&t.wide[i]).map(|(a, b)| a * b).sum::<f32>() * t.shape[kind][i] } } }
                    for i in 0..18 { let v = y[i] + voice.over[k][i]; time[i][k] = if i & k & 1 == 1 { -v } else { v }; voice.over[k][i] = y[18 + i] }
                }
                for (i, s) in time.iter().enumerate() {
                    voice.from = (voice.from + 960) & 1023; let f = voice.from; for (j, w) in t.turn.iter().enumerate() { voice.v[f + j] = w.iter().zip(s).map(|(a, b)| a * b).sum() }
                    for j in 0..32 { let mut v = 0.; for k in 0..8 { v += voice.v[(f + 128 * k + j) & 1023] * t.d[64 * k + j] + voice.v[(f + 128 * k + 96 + j) & 1023] * t.d[64 * k + 32 + j] } let v = v.round().clamp(-32768., 32767.) as i16; let o = &mut out[576 * g + 32 * i + j]; if c == 0 { *o = (v, v) } else { o.1 = v } }
                }
            }
        }
    }
}
