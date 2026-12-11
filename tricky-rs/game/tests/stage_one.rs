//! The app's stage 1 after the start screen (`tricky_game::starthost`, board row E1k2c), on the game's bytes and the
//! player's disc (TRICKY_ELF and TRICKY_DISC; skipped without them), over an empty virtual card: the start screen
//! made at stage 0 (`cApplication` vf3 0x17bbd8) with no archive mounted, run with no button pressed until it leaves;
//! then stage 1: `App_OpenBigFiles` 0x17bdf8 mounts the game's archives and `cFE3D::cFE3D` 0x263280 makes the front
//! end with 1 (the career's first start, so the boot films play). Every call is answered.

use tricky_data::big::Files;
use tricky_data::disc::Disc;
use tricky_data::loc::LocFile;
use tricky_game::game_helpers::ARCHIVES;
use tricky_game::starthost::{StartHost, APP};

#[test]
fn stage_one_opens_the_archives_and_makes_the_front_end() {
    let (Ok(elf), Ok(disc)) = (std::env::var("TRICKY_ELF"), std::env::var("TRICKY_DISC")) else { return };
    let elf = std::fs::read(elf).expect("TRICKY_ELF");
    let mut files = Files::new(Disc::open(&disc).expect("TRICKY_DISC"));
    let loc = files.load("data/lang/american.loc").ok().flatten().map(LocFile::new);
    let card = std::env::temp_dir().join(format!("tricky-stage1-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&card);
    let mut h = StartHost::new(&elf, loc, Box::new(files), &card);
    assert_eq!(h.stage(), 1, "the start screen is stage 0's module");
    // the app's own constructor and start (`App_Run` 0x17c570): its two fonts, fades and sprite records, the strings
    for at in [0x5cu32, 0x60, 0x72c, 0x728, 0x50] {
        assert_ne!(h.m.r32(APP + at), 0, "gApp +{at:#x}");
    }
    assert_eq!(h.m.r32(APP + 0x2c), tricky_game::app::APP_VTABLE);
    // the last of the 200 sprite records as the start made it (-1, 1, 1, 0, 0, 1, 1); the first ones the start
    // screen's icons rebind
    let last = h.m.r32(APP + 0x728) + 8 + 0x1c * 199;
    assert_eq!((h.m.r32(last), h.m.r32(last + 4)), (u32::MAX, 0x3f80_0000), "the last sprite record");
    assert_eq!(h.front_end(), 0);
    let mut frames = 0;
    while !h.frame(0, 0) {
        frames += 1;
        assert!(frames < 3000, "the start screen never left (state {:#x})", h.state());
    }
    assert!(h.env.unknown.is_empty(), "calls not answered: {:x?}", h.env.unknown);
    assert_eq!(h.stage(), 3, "stage 1 done, stage 3 next");
    // the start screen destroyed: its block given back, and the heap's since taken part of it again (the career's new
    // game made the riders' relation table, 0x900 bytes, `Career_InitNewGame` 0x1617a0), so its tables are gone
    let w = h.m.r32(h.screen);
    assert!(w != tricky_game::start_screen::SCREEN_VTABLE && w != tricky_game::start_screen::SINGLE_VTABLE, "the start screen destroyed");
    assert_ne!(h.m.r32(0x3352b4), 0, "the relation table made");
    let fe = h.front_end();
    assert_ne!(fe, 0, "the front end made");
    assert_eq!(h.m.r32(APP), fe, "the app's module");
    assert_eq!(h.m.r32(fe), tricky_game::fe_manager::setup::VTABLE, "the front end's table");
    assert!(h.first_start(), "the career's first start (+0x3260 1)");
    // every archive the disc has is mounted into its word of the app, in order (handles 1, 2, ...)
    let handles: Vec<u32> = ARCHIVES.iter().map(|(_, at, _)| h.m.r32(APP + at)).collect();
    eprintln!("archives: {handles:?}");
    assert!(handles.iter().all(|&v| v != 0), "an archive not mounted: {handles:?}");
    let _ = std::fs::remove_dir_all(&card);
}
