//! `BdrLoad_BuildSkin` 0x201138 (`bdrload::build_skin`) checked against the game on the start host's memory, at
//! the front end's first rider (`cFE3D` vf4 0x2637a0). Needs TRICKY_ELF, TRICKY_DISC and the function runner.

mod game_check;

/// The callees the game's side runs (all of them ported, the start host answering each)
const CALLS: &[u32] = &[
    0x102f50, 0x117170, 0x178078, 0x201118, 0x203c20, 0x203f60, 0x2043f8, 0x2044c0, 0x204588, 0x204598, 0x205080,
    0x2054f0, 0x2055c0, 0x205670, 0x206ac0, 0x206b60, 0x206b88, 0x206d68, 0x206e30, 0x206ea0, 0x206f10, 0x207198,
    0x207b58, 0x208220, 0x2082b8, 0x208328, 0x208468, 0x250c10, 0x2c2528, 0x2c2610, 0x2c2660, 0x2c266c, 0x2ce114,
    0x2fb2b4, 0x2fd008, 0x2fd398, 0x2fd478,
];

#[test]
fn the_first_riders_skin_is_built_as_the_game_builds_it() {
    game_check::check(0x201138, CALLS, &[], |m, e, a| {
        let sp = e.stack(0x100);
        tricky_game::bdrload::build_skin(m, e, a[0], a[1], sp);
    });
}
