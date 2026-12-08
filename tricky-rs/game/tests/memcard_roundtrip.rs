//! The game's memory card driver (`tricky_game::memcard`, `cPS2MemCard` 0x23d908..0x2400f8) on the virtual card
//! (`tricky_game::libmc`, board row E1k2a): a save and a load through the driver's own table (0x3a4598), the way
//! the start screen and the save screens drive it (TRICKY_ELF, the game's data; skipped without it). The card is a
//! folder in the temp directory; the frame's update (vf +0x18) runs the state machine (`MemCard_Process` 0x23e0d0)
//! between the calls.
//!
//! 1. the port (vf +0x28) and the card's info: a PS2 card, formatted;
//! 2. the save folders looked for (vf +0x30, `"BASLUS-20326-SET*"`, the start screen's pattern): none;
//! 3. a save folder made (vf +0xe0): the folder, its `icon.sys` (0x3c4 bytes, "PS2D") and its icon;
//! 4. a career block saved in it (vf +0xf0 `BeginSave`, vf +0x120 `EndSave`);
//! 5. the folders looked for again: the save is file 0;
//! 6. file 0 loaded back (vf +0xb8 `BeginLoadSlot`, the start screen's call, vf +0xd0 `EndLoad`): the same bytes.
//!
//! The icon file the driver loads (0x2c5e20 / 0x2c6108 / 0x2c6160, the game's async file loader) is answered with
//! made-up bytes, `sprintf` 0x2fca28 by a `%s` / `%d` one here.

use std::path::Path;

use tricky_game::fe3dstate::FeEnv;
use tricky_game::libmc::VirtualCard;
use tricky_game::memcard as mc;
use tricky_game::pf::Mem;

const LOAD: u32 = 0x0010_0000;
const ARENA: u32 = 0x0100_0000;
const STACK: (u32, u32) = (0x01fe_0000, 0x1_0000);
const TOP: u32 = 0x01ff_0000;
/// the driver. Nothing is picked (+0x1c -1) when the block is saved here, so the end of the save (state 0x19)
/// writes its file record at file -1, inside the driver (+0x12c..+0x178), as the original would; the save screens
/// pick a file first (not in this test). The folders looked for again (step 5) build the records anew.
const C: u32 = ARENA + 0x1000;
const STRS: u32 = ARENA + 0x2000;
const ICON: u32 = ARENA + 0x3000;
const BUF: u32 = ARENA + 0x8000;
const BUF2: u32 = ARENA + 0x10000;
const SIZE: u32 = 0x27d4;
const ICON_BYTES: u32 = 0x260;

struct Env {
    card: VirtualCard,
    loads: Vec<String>,
}

fn cstr(m: &Mem, at: u32) -> String {
    let mut s = String::new();
    let mut k = 0;
    while m.r8(at + k) != 0 {
        s.push(m.r8(at + k) as char);
        k += 1;
    }
    s
}
fn put(m: &mut Mem, at: u32, s: &str) {
    for (k, b) in s.bytes().chain([0]).enumerate() {
        m.w8(at + k as u32, b);
    }
}
fn sprintf(m: &mut Mem, out: u32, fmt: u32, args: &[u32]) -> u32 {
    let f = cstr(m, fmt);
    let (mut s, mut k, mut it) = (String::new(), 0, f.chars().peekable());
    while let Some(ch) = it.next() {
        if ch == '%' {
            match it.next() {
                Some('s') => s += &cstr(m, args[k]),
                Some('d') => s += &(args[k] as i32).to_string(),
                x => panic!("sprintf %{x:?}"),
            }
            k += 1;
        } else {
            s.push(ch);
        }
    }
    put(m, out, &s);
    s.len() as u32
}

impl FeEnv for Env {
    fn call(&mut self, m: &mut Mem, f: u32, a: &[u32]) -> u32 {
        if let Some(r) = self.card.call(m, f, a) {
            return r;
        }
        match f {
            mc::SPRINTF => sprintf(m, a[0], a[1], &a[2..]),
            mc::EA_FREE => 0,
            mc::ASCII_TO_SJIS => {
                mc::ascii_string_to_sjis(m, a[1], a[2]);
                0
            }
            mc::ASYNC_LOAD => {
                self.loads.push(cstr(m, a[0]));
                1
            }
            mc::ASYNC_IS_DONE => 1,
            mc::ASYNC_FINISH => {
                for k in 0..ICON_BYTES {
                    m.w8(ICON + k, (k * 7 + 3) as u8);
                }
                m.w32(a[1], ICON);
                m.w32(a[2], ICON_BYTES);
                0
            }
            _ => mc::call(m, self, f, a, TOP).unwrap_or_else(|| panic!("the driver calls {f:#x}")),
        }
    }
}

/// One of the driver's virtuals, through its table as the game calls them
fn vf(m: &mut Mem, e: &mut Env, off: u32, args: &[u32]) -> u32 {
    let vt = m.r32(C);
    let me = C.wrapping_add(m.r16(vt + off) as i16 as u32);
    let f = m.r32(vt + off + 4);
    let mut a = vec![me];
    a.extend_from_slice(args);
    e.call(m, f, &a)
}

/// `n` frames of the driver's update (vf +0x18); the states it was in after each
fn frames(m: &mut Mem, e: &mut Env, n: usize) -> Vec<u32> {
    (0..n)
        .map(|_| {
            vf(m, e, 0x18, &[]);
            m.r32(C + 4)
        })
        .collect()
}

/// Frames until the state is `st` (at most 100)
fn until(m: &mut Mem, e: &mut Env, st: u32) -> Vec<u32> {
    let mut seen = Vec::new();
    while m.r32(C + 4) != st {
        assert!(seen.len() < 100, "state {st:#x} never came: {seen:x?}");
        vf(m, e, 0x18, &[]);
        seen.push(m.r32(C + 4));
    }
    seen
}

#[test]
fn a_save_goes_to_the_virtual_card_and_comes_back() {
    let Ok(elf) = std::env::var("TRICKY_ELF") else { return };
    let exe = std::fs::read(&elf).expect("TRICKY_ELF");
    // the one segment: file offset 0x1000 at 0x100000, 0x30c174 bytes in memory
    let mut image = vec![0u8; 0x30d000];
    let n = (exe.len() - 0x1000).min(0x2bbac9);
    image[..n].copy_from_slice(&exe[0x1000..0x1000 + n]);
    let mut m = Mem { regions: vec![(LOAD, image), (ARENA, vec![0; 0x20000]), (STACK.0, vec![0; STACK.1 as usize])] };
    let root = std::env::temp_dir().join(format!("tricky-card-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let mut e = Env { card: VirtualCard::new(&root), loads: Vec::new() };
    let e = &mut e;

    // 1. the port and the card's info
    mc::construct(&mut m, C);
    vf(&mut m, e, 0x80, &[SIZE]);
    vf(&mut m, e, 0x28, &[0]);
    frames(&mut m, e, 4);
    if vf(&mut m, e, 0x1a8, &[]) != 0 {
        vf(&mut m, e, 0x140, &[]);
    }
    frames(&mut m, e, 2);
    assert_eq!((m.r32(C + 0x174), m.r32(C + 0x180)), (2, 1), "port 0: a PS2 card, formatted");
    assert_eq!(vf(&mut m, e, 0x1e8, &[]), 0, "no error on the card");

    // 2. the save folders: none
    let (pat, name) = (STRS, STRS + 0x40);
    put(&mut m, pat, "BASLUS-20326-SET*");
    put(&mut m, name, "BASLUS-20326-SET1");
    vf(&mut m, e, 0x30, &[pat]);
    let seen = frames(&mut m, e, 8);
    assert_eq!(vf(&mut m, e, 0x68, &[]), 0, "no saves on an empty card: {seen:x?}");

    // 3. the save folder with its icon.sys and icon
    vf(&mut m, e, 0xe0, &[name]);
    let seen = frames(&mut m, e, 30);
    let dir = root.join("BASLUS-20326-SET1");
    let sys = std::fs::read(dir.join("icon.sys")).unwrap_or_else(|_| panic!("no icon.sys: {seen:x?}"));
    assert_eq!((sys.len(), &sys[..4]), (0x3c4, &b"PS2D"[..]));
    let icon = std::fs::read(dir.join("ssx1.ico")).expect("the icon");
    assert_eq!(icon.len(), ICON_BYTES as usize);
    assert!(!e.loads.is_empty(), "the icon was loaded");

    // 4. the block saved
    let block: Vec<u8> = (0..SIZE).map(|k| (k.wrapping_mul(31) ^ (k >> 8)) as u8).collect();
    for (k, b) in block.iter().enumerate() {
        m.w8(BUF + k as u32, *b);
    }
    vf(&mut m, e, 0xf0, &[name, BUF, SIZE]);
    until(&mut m, e, 0x34);
    assert_eq!(vf(&mut m, e, 0x118, &[]), 1, "saving");
    vf(&mut m, e, 0x120, &[]);
    let seen = frames(&mut m, e, 6);
    assert_eq!(std::fs::read(dir.join("BASLUS-20326-SET1")).ok().as_deref(), Some(&block[..]), "{seen:x?}");

    // 5. the save found
    vf(&mut m, e, 0x30, &[pat]);
    let seen = frames(&mut m, e, 12);
    assert_eq!(vf(&mut m, e, 0x68, &[]), 1, "one save: {seen:x?}");
    assert_eq!(cstr(&m, C + 0x1a8), "BASLUS-20326-SET1", "file 0's name");

    // 6. loaded back
    vf(&mut m, e, 0xb8, &[0, BUF2, SIZE]);
    let seen = until(&mut m, e, 0x35);
    assert_eq!(vf(&mut m, e, 0xc8, &[]), 1, "loading: {seen:x?}");
    vf(&mut m, e, 0xd0, &[]);
    frames(&mut m, e, 6);
    let back: Vec<u8> = (0..SIZE).map(|k| m.r8(BUF2 + k)).collect();
    assert!(back == block, "the block came back changed");
    assert_eq!(vf(&mut m, e, 0x1e8, &[]), 0, "no error after");
    let _ = std::fs::remove_dir_all(Path::new(&root));
}
