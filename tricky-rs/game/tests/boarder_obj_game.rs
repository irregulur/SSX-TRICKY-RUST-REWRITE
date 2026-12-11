//! `cBoarder::cBoarder` 0x116828 (board row E1k2g3) against the game: the start host (TRICKY_ELF and TRICKY_DISC,
//! skipped without them) run to the front end's first rider made; the game's memory then run by the game in the
//! function runner and by `boarder_obj::construct` on a copy: every byte compared but the runner's stack. The same
//! for its skin memory (`Boarder_InitSkinMem` 0x116a88, `boarder_obj::init_skin_mem`).

use r5900::Runner;
use tricky_data::big::Files;
use tricky_data::disc::Disc;
use tricky_data::loc::LocFile;
use tricky_game::boarder_obj;
use tricky_game::starthost::StartHost;

/// What the constructor calls: the ease records, the animation controller, the skin bank, the score
const CTOR_CALLS: [u32; 23] = [
    0x236128, 0x157008, 0x155440, 0x155aa8, 0x2cc808, 0x155a20, 0x1553a8, 0x123ab8, 0x123a88,
    0x204048, 0x203fd0, 0x203c20, 0x15ee30, 0x15aec0, 0x203b48, 0x203cf8, 0x15ed68, 0x203e88,
    0x206f80, 0x150670, 0x235fc8, 0x1230e0, 0x122f10,
];
const SP: u32 = 0x01ff_0000; // the runner's stack top (r5900 `STACK_TOP`), set by `call`

/// The start host run to the first call of `f`; then `f` by the game (callees `allow`) and by `ours` on its memory
fn check(
    f: u32,
    allow: &[u32],
    ours: impl FnOnce(&mut tricky_game::pf::Mem, &mut tricky_game::starthost::Env, &[u32]),
) {
    let Some(mut r) = Runner::from_env() else {
        return;
    };
    let (Ok(elf), Ok(disc)) = (std::env::var("TRICKY_ELF"), std::env::var("TRICKY_DISC")) else {
        return;
    };
    let elf = std::fs::read(elf).expect("TRICKY_ELF");
    let mut files = Files::new(Disc::open(&disc).expect("TRICKY_DISC"));
    let loc = files
        .load("data/lang/american.loc")
        .ok()
        .flatten()
        .map(LocFile::new);
    let card = std::env::temp_dir().join(format!("tricky-boarder-obj-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&card);
    let mut h = StartHost::new(&elf, loc, Box::new(files), &card);
    h.env.trap = f;
    while !h.frame(0, 0) {}
    let fe = h.front_end();
    h.env.vcall(&mut h.m, fe, 0x10);
    let _ = std::fs::remove_dir_all(&card);
    let (mut m, args) = h.env.trapped.take().expect("the call made");

    let mut ram = vec![0u8; SP as usize];
    ram.copy_from_slice(&m.regions[0].1[..SP as usize]);
    r.mem.write(0, &ram).unwrap();
    r.step_limit = 50_000_000;
    r.allow(f);
    for &a in allow {
        r.allow(a);
    }
    for (k, &a) in args.iter().enumerate().take(4) {
        r.cpu.set_gpr(4 + k, a as u64);
    }
    r.call(f).unwrap_or_else(|e| panic!("the game's: {e}"));
    let mut theirs = vec![0u8; SP as usize];
    r.mem.read(0, &mut theirs).unwrap();

    ours(&mut m, &mut h.env, &args);
    let ours = &m.regions[0].1;
    let diffs: Vec<usize> = (0..(SP - 0x1_0000) as usize)
        .step_by(4)
        .filter(|&o| theirs[o..o + 4] != ours[o..o + 4])
        .collect();
    let w = |v: &[u8], o: usize| u32::from_le_bytes(v[o..o + 4].try_into().unwrap());
    for &o in diffs.iter().take(20) {
        eprintln!(
            "{o:#x}: ours {:#x}, the game's {:#x}",
            w(ours, o),
            w(&theirs, o)
        );
    }
    assert!(diffs.is_empty(), "{} words differ", diffs.len());
}

#[test]
fn the_boarder_constructor_matches_the_original() {
    check(boarder_obj::CTOR, &CTOR_CALLS, |m, e, a| {
        boarder_obj::construct(m, e, a[0]);
    });
}

#[test]
fn the_boarder_skin_memory_matches_the_original() {
    check(
        boarder_obj::INIT_SKIN_MEM,
        &[0x2cc808, 0x2cd168, 0x2cc9a0, 0x2cca00, 0x2ccf70, 0x203e98],
        |m, e, a| boarder_obj::init_skin_mem(m, e, a[0], a[1]),
    );
}
