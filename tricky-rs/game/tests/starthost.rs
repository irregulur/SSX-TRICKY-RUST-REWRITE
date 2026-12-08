//! The start screen hosted (`tricky_game::starthost`, board row E1k2b) on the game's bytes and the player's disc
//! (TRICKY_ELF and TRICKY_DISC; skipped without them), over the virtual memory card in a temp folder:
//!
//! 1. an empty card: the screen runs its card checks with no button pressed and leaves, a new career started
//!    (`Career_Start` 0x163358); every call it makes is answered;
//! 2. a card with a save (`BASLUS-20326-SET1`, the career's saved part with its CRC as `Career_SaveToCard`
//!    0x1d2078 writes it, put on the card by the game's own driver with its icon from the disc, as the memcard
//!    round trip test does): the screen reads it and the career takes it (+0x3cb0).

use std::sync::Mutex;

use tricky_data::big::Files;
use tricky_data::disc::Disc;
use tricky_data::loc::LocFile;
use tricky_game::career::Career;
use tricky_game::fe3dstate::FeEnv;
use tricky_game::libmc::VirtualCard;
use tricky_game::memcard as mc;
use tricky_game::pf::Mem;
use tricky_game::starthost::{Draw, StartHost};

type Read = Box<dyn FnMut(&str) -> Option<Vec<u8>> + Send + Sync>;

fn sources() -> Option<(Vec<u8>, Mutex<Files>)> {
    let elf = std::fs::read(std::env::var("TRICKY_ELF").ok()?).expect("TRICKY_ELF");
    let disc = Disc::open(&std::env::var("TRICKY_DISC").ok()?).expect("TRICKY_DISC");
    let mut files = Files::new(disc);
    files.mount_game_archives().expect("the game's archives");
    Some((elf, Mutex::new(files)))
}

/// The driver's calls for the save: the card, its icon from the disc, `sprintf` for `%s`
struct SaveEnv {
    card: VirtualCard,
    files: Read,
    loaded: Vec<u8>,
}

fn cstr(m: &Mem, mut a: u32) -> String {
    let mut s = String::new();
    while m.r8(a) != 0 {
        s.push(m.r8(a) as char);
        a += 1;
    }
    s
}

impl FeEnv for SaveEnv {
    fn call(&mut self, m: &mut Mem, f: u32, a: &[u32]) -> u32 {
        if let Some(r) = self.card.call(m, f, a) {
            return r;
        }
        match f {
            mc::SPRINTF => {
                let (fmt, mut k, mut out) = (cstr(m, a[1]), 2, String::new());
                let mut it = fmt.chars();
                while let Some(c) = it.next() {
                    if c != '%' {
                        out.push(c);
                        continue;
                    }
                    match it.next() {
                        Some('s') => out += &cstr(m, a[k]),
                        Some('d') => out += &(a[k] as i32).to_string(),
                        x => panic!("sprintf %{x:?}"),
                    }
                    k += 1;
                }
                for (i, b) in out.bytes().chain([0]).enumerate() {
                    m.w8(a[0] + i as u32, b);
                }
                out.len() as u32
            }
            mc::EA_FREE => 0,
            mc::ASCII_TO_SJIS => {
                mc::ascii_string_to_sjis(m, a[1], a[2]);
                0
            }
            mc::ASYNC_LOAD => {
                let p = cstr(m, a[0]);
                self.loaded = (self.files)(&p).unwrap_or_else(|| panic!("the icon on the disc: {p}"));
                1
            }
            mc::ASYNC_IS_DONE => 1,
            mc::ASYNC_FINISH => {
                for (k, b) in self.loaded.iter().enumerate() {
                    m.w8(ICON + k as u32, *b);
                }
                m.w32(a[1], ICON);
                m.w32(a[2], self.loaded.len() as u32);
                0
            }
            _ => mc::call(m, self, f, a, 0x01ff_0000).unwrap_or_else(|| panic!("the driver calls {f:#x}")),
        }
    }
}

const C: u32 = 0x0100_1000;
const NAME: u32 = 0x0100_2000;
const BUF: u32 = 0x0100_8000;
const ICON: u32 = 0x0101_0000;

/// One of the driver's virtuals through its table, then frames of its update (vf +0x18) until `until` holds
fn vf(m: &mut Mem, e: &mut SaveEnv, off: u32, args: &[u32]) -> u32 {
    let vt = m.r32(C);
    let me = C.wrapping_add(m.r16(vt + off) as i16 as u32);
    let f = m.r32(vt + off + 4);
    let mut a = vec![me];
    a.extend_from_slice(args);
    e.call(m, f, &a)
}
fn frames(m: &mut Mem, e: &mut SaveEnv, n: usize) {
    for _ in 0..n {
        vf(m, e, 0x18, &[]);
    }
}

/// `block` saved as `BASLUS-20326-SET1` on the card at `root` by the game's driver: the folder (vf +0xe0, with its
/// `icon.sys` and icon), then the block (vf +0xf0, +0x120)
fn save_with_the_driver(elf: &[u8], files: Read, root: &std::path::Path, block: &[u8]) {
    let mut image = vec![0u8; 0x30d000];
    let n = (elf.len() - 0x1000).min(0x2bbac9);
    image[..n].copy_from_slice(&elf[0x1000..0x1000 + n]);
    let mut m = Mem { regions: vec![(0x0010_0000, image), (0x0100_0000, vec![0; 0x4_0000]), (0x01fe_0000, vec![0; 0x1_0000])] };
    let e = &mut SaveEnv { card: VirtualCard::new(root), files, loaded: Vec::new() };
    let size = block.len() as u32;
    mc::construct(&mut m, C);
    vf(&mut m, e, 0x80, &[size]);
    vf(&mut m, e, 0x28, &[0]);
    frames(&mut m, e, 4);
    if vf(&mut m, e, 0x1a8, &[]) != 0 {
        vf(&mut m, e, 0x140, &[]);
    }
    frames(&mut m, e, 2);
    // the icon's folder, as the settings save gives it (`cPS2MemCard::vf32` 0x23fea8, `"data/icon/settings"` 0x391f20)
    mc::set_name(&mut m, C, 0x391f20, 0);
    for (k, b) in b"BASLUS-20326-SET1\0".iter().enumerate() {
        m.w8(NAME + k as u32, *b);
    }
    vf(&mut m, e, 0xe0, &[NAME]);
    frames(&mut m, e, 30);
    for (k, b) in block.iter().enumerate() {
        m.w8(BUF + k as u32, *b);
    }
    vf(&mut m, e, 0xf0, &[NAME, BUF, size]);
    for _ in 0..100 {
        if m.r32(C + 4) == 0x34 {
            break;
        }
        vf(&mut m, e, 0x18, &[]);
    }
    vf(&mut m, e, 0x120, &[]);
    frames(&mut m, e, 6);
    assert_eq!(vf(&mut m, e, 0x1e8, &[]), 0, "the save failed");
}

fn host(card: &std::path::Path) -> Option<StartHost> {
    let (elf, files) = sources()?;
    let loc = files.lock().unwrap().load("data/lang/american.loc").ok().flatten().map(LocFile::new);
    let read = Box::new(move |p: &str| files.lock().unwrap().load(p).ok().flatten());
    Some(StartHost::new(&elf, loc, read, card))
}

/// Frames with no button until the screen leaves (at most `n`): the states it went through, and whether it left
fn run(h: &mut StartHost, n: usize) -> (Vec<u32>, bool) {
    let mut states = vec![h.state()];
    for _ in 0..n {
        if h.frame(0, 0) {
            return (states, true);
        }
        if states.last() != Some(&h.state()) {
            states.push(h.state());
            let texts: Vec<_> = h.draws().iter().filter_map(|d| if let Draw::Text { text, .. } = d { Some(text.as_str()) } else { None }).collect();
            eprintln!("state {:#x}: {} draws, texts {texts:?}, textures {:?}", h.state(), h.draws().len(), h.textures());
        }
    }
    (states, false)
}

fn card_dir(tag: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("tricky-start-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

#[test]
fn an_empty_card_starts_a_new_career() {
    let dir = card_dir("empty");
    let Some(mut h) = host(&dir) else { return };
    let (states, left) = run(&mut h, 3000);
    let texts: Vec<_> = h.draws().iter().filter_map(|d| if let Draw::Text { text, .. } = d { Some(text.clone()) } else { None }).collect();
    assert!(left, "the screen never left: states {states:x?}, last texts {texts:?}");
    assert!(h.loaded_career().is_none(), "no career on an empty card");
    assert!(h.env.unknown.is_empty(), "calls not answered: {:x?}", h.env.unknown);
    eprintln!("states {states:x?}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_saved_career_is_loaded() {
    let dir = card_dir("save");
    let mut career = Career::default();
    for k in 8..0x200 {
        career.bytes[k] = (k * 13) as u8;
    }
    // the option the screen checks before it takes a block (career +0x16a4, block +0x169c; 1 from
    // `Profile_ResetNewGame` 0x161b40)
    career.w32(0x16a4, 1);
    let image = career.save_image(None);
    let Some((elf, files)) = sources() else { return };
    save_with_the_driver(&elf, Box::new(move |p: &str| files.lock().unwrap().load(p).ok().flatten()), &dir, &image);
    let mut h = host(&dir).unwrap();
    let (states, left) = run(&mut h, 3000);
    assert!(left, "the screen never left: states {states:x?}");
    let got = h.loaded_career().unwrap_or_else(|| panic!("the save was not loaded: states {states:x?}"));
    let mut want = image.clone();
    want[0x27cc..0x27d0].fill(0);
    assert!(got[..0x27cc] == want[..0x27cc], "the career came back changed");
    assert!(h.env.unknown.is_empty(), "calls not answered: {:x?}", h.env.unknown);
    let _ = std::fs::remove_dir_all(&dir);
}
