//! The front end's start (`cFE3D` vf1 0x263b30, board row E1k2g1) in the start host (`tricky_game::starthost`), on the
//! game's bytes and the player's disc (TRICKY_ELF and TRICKY_DISC; skipped without them), over an empty virtual card:
//! the start screen run until it leaves, stage 1 (the archives, the front end made), then vf1. Steps 3 and 4 (the app's
//! +8) answered by the game's own code: the block pool, the world lists, the players, the animations' archive, the
//! renderer's texture manager, the effects' textures, the lens effects, the videos and the fonts; then the front end's
//! archive. The first calls left unanswered are what row E1k2g2 still has to host: the course's render data
//! (`Course_LoadRenderData` 0x25edf0) and the start script (`World_RunScript` 0x13bad8).

use tricky_data::big::Files;
use tricky_data::disc::Disc;
use tricky_data::loc::LocFile;
use tricky_game::starthost::{StartHost, APP};

#[test]
fn the_front_ends_start_runs_steps_three_and_four() {
    let (Ok(elf), Ok(disc)) = (std::env::var("TRICKY_ELF"), std::env::var("TRICKY_DISC")) else { return };
    let elf = std::fs::read(elf).expect("TRICKY_ELF");
    let mut files = Files::new(Disc::open(&disc).expect("TRICKY_DISC"));
    let loc = files.load("data/lang/american.loc").ok().flatten().map(LocFile::new);
    let card = std::env::temp_dir().join(format!("tricky-fe-start-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&card);
    let mut h = StartHost::new(&elf, loc, Box::new(files), &card);
    while !h.frame(0, 0) {}
    assert!(h.env.unknown.is_empty(), "calls not answered before the front end: {:x?}", h.env.unknown);
    let fe = h.front_end();
    h.env.vcall(&mut h.m, fe, 0x10);
    let m = &h.m;
    // step 3
    assert_eq!(m.r32(APP + 0x734), fe, "the app's front end");
    assert_ne!(m.r32(0x345e48), 0, "the block pool's allocation (`BlockMan_Init`)");
    for k in 0..2 {
        let p = m.r32(fe + 0x74 + 4 * k);
        assert_ne!(p, 0, "player {k}");
        assert_eq!(m.r32(p + 0x40), k, "player {k}'s number");
    }
    let r = m.r32(APP + 0x724);
    assert_ne!(m.r32(r + 0x47c), 0, "the renderer's texture manager");
    assert_ne!(m.r32(APP + 0x30), 0, "the effects loader");
    let v = m.r32(fe + 0x124);
    assert_ne!(v, 0, "the video manager");
    assert_eq!(m.r32(v + 0xc), 2, "its two streams");
    let menu = m.r32(APP + 0x60);
    assert_eq!((m.r32(menu + 0x1c), m.r32(menu + 0x18)), (0x3fb3_3333, 0x3fe6_6666), "the menu font's scales");
    // step 4: the front end's archive opened, closed and deleted
    assert_eq!(m.r32(fe + 0x1c), 0, "the front end's archive deleted");
    let unknown = &h.env.unknown;
    eprintln!("unanswered: {unknown:x?}");
    assert_eq!(&unknown[..2], &[0x25edf0, 0x13bad8], "the first calls not answered");
    let _ = std::fs::remove_dir_all(&card);
}
