//! vf1's steps 8 to 10 (board row E1k2g4a) against the game on the start host's memory (`game_check`): the scene's
//! sound (`cFE3DSound::cFE3DSound` 0x2702e0, `fe_sound::ctor`), the title screen (`cFE3DStateTitle::cFE3DStateTitle`
//! 0x293390, `fe_title::construct`) and its build (vf11 0x293528, `fe_title::build`), each by the game in the
//! function runner and by our ports, every byte compared.

mod game_check;
use game_check::check;

/// What the title screen's constructor calls: the state group, the lists, the heap
const TITLE_CALLS: [u32; 9] = [0x2715c8, 0x2abfb0, 0x2ac140, 0x2ac160, 0x2cc808, 0x2cc9a0, 0x2cca00, 0x2ccf70, 0x2cd168];
/// What its build calls: the menu, texts, help bar, layout, the widgets' and lists' virtuals, the strings, the heap
const BUILD_CALLS: [u32; 66] = [0x19cc10, 0x19dc78, 0x1f9e50, 0x2693b8, 0x2699e8, 0x26d3b8, 0x26d658, 0x26d660, 0x26d8c8, 0x26efd8, 0x26f2a0, 0x26f4c0, 0x26f4d0, 0x26f5c0, 0x271848, 0x2718f0, 0x2719c0, 0x274108, 0x2742e8, 0x2747b0, 0x275468, 0x2758c0, 0x2763f0, 0x2abf10, 0x2abf80, 0x2abfb0, 0x2ac018, 0x2ac048, 0x2ac0c0, 0x2ac160, 0x2ac220, 0x2ac348, 0x2ac3b0, 0x2ac4b0, 0x2acaf8, 0x2acb20, 0x2acc80, 0x2accf0, 0x2accf8, 0x2ad2c0, 0x2ad380, 0x2ad7d0, 0x2ad828, 0x2ad838, 0x2ad988, 0x2ada28, 0x2ada30, 0x2addb0, 0x2ae230, 0x2af0b8, 0x2af360, 0x2af8c0, 0x2afb30, 0x2afe48, 0x2b1138, 0x2b1340, 0x2b14e0, 0x2b15e8, 0x2b5ef0, 0x2b6720, 0x2c5160, 0x2cc808, 0x2cc9a0, 0x2cca00, 0x2ccf70, 0x2cd168];
/// The sound system's calls the start host leaves to its stand-in (row E1k2g3b)
const SOUND_QUIET: [u32; 2] = [0x20f160, 0x20f430];

#[test]
fn the_scenes_sound_matches_the_original() {
    check(0x2702e0, &[], &SOUND_QUIET, |m, e, a| {
        tricky_game::fe_sound::ctor(m, e, a[0], a[1]);
    });
}

#[test]
fn the_title_screen_matches_the_original() {
    check(0x293390, &TITLE_CALLS, &[], |m, e, a| {
        tricky_game::fe_title::construct(m, e, a[0]);
    });
}

#[test]
fn the_title_screens_build_matches_the_original() {
    check(0x293528, &BUILD_CALLS, &SOUND_QUIET, |m, e, a| {
        let buf = game_check::SP - 0x100;
        tricky_game::fe_title::build(m, e, a[0], buf);
    });
}

/// `Loc_GetString` 0x2c5160 (with `Loc_MapId` 0x2c50b0) against `game_helpers::loc_get_string` on the app's strings
/// (gApp+0x50) as the start host loaded them: ids 0..0x1200 and a few past every end, each answer compared
#[test]
fn the_strings_match_the_original() {
    use r5900::Runner;
    use tricky_data::big::Files;
    use tricky_data::disc::Disc;
    let Some(mut r) = Runner::from_env() else {
        return;
    };
    let (Ok(elf), Ok(disc)) = (std::env::var("TRICKY_ELF"), std::env::var("TRICKY_DISC")) else {
        return;
    };
    let elf = std::fs::read(elf).expect("TRICKY_ELF");
    let files = Files::new(Disc::open(&disc).expect("TRICKY_DISC"));
    let card = std::env::temp_dir().join(format!("tricky-strings-{}", std::process::id()));
    let mut h = tricky_game::starthost::StartHost::new(&elf, None, Box::new(files), &card);
    while !h.frame(0, 0) {}
    let _ = std::fs::remove_dir_all(&card);
    let strings = h.m.r32(h.m.r32(tricky_game::fe3dstate::GAPP) + 0x50);
    assert_ne!(strings, 0, "the strings loaded");
    r.mem.write(0, &h.m.regions[0].1[..game_check::SP as usize]).unwrap();
    r.allow(0x2c50b0);
    r.allow(0x2fa258);
    let mut found = 0;
    for id in (0..0x1200u32).chain([0xffff, 0x1_0000, 0x8000_0000, u32::MAX]) {
        r.cpu.set_gpr(4, strings as u64);
        r.cpu.set_gpr(5, id as u64);
        r.call(0x2c5160).unwrap();
        let theirs = r.cpu.gpr(2) as u32;
        assert_eq!(tricky_game::game_helpers::loc_get_string(&h.m, strings, id), theirs, "id {id:#x}");
        found += (theirs != 0) as u32;
    }
    assert!(found > 100, "strings found: {found}");
}
