//! The static initializers that only write one header's three constant vectors (row X2a): forty of them, one per
//! source file that includes the header, each at its own place. Each is 124 bytes of `lui`/`mtc1`/`swc1`; their
//! places were read from the disassembly and the writes are checked in the runner (`tests/statics.rs`). Four more
//! (row X2b, 284 bytes) write six more words-groups before the same vectors, in one of two layouts.

use crate::pf::Mem;

/// The header's three vectors, x y z (w is not written): (1, 0.966, 0), (1, 0.474, 0), (1, 0.0757, 0.002) as the
/// game's bits, 0x10 bytes apart
pub const HEADER_VECTORS: [[u32; 3]; 3] = [
    [0x3f80_0000, 0x3f76_e979, 0],
    [0x3f80_0000, 0x3ef2_fec5, 0],
    [0x3f80_0000, 0x3d9b_3d08, 0x3b03_126f],
];

/// The forty initializers and where each writes the vectors
pub const HEADER_INITS: [(u32, u32); 40] = [
    (0x105b10, 0x3bbd30), // `StaticInit_PrewindControl`
    (0x106480, 0x3bbd60), // `StaticInit_GateLaunchControl`
    (0x106548, 0x3bbd90), // `StaticInit_LessonWaitControl`
    (0x10afe8, 0x3bbed0), // `StaticInit_GroundMotion2`
    (0x1165c8, 0x3bc070), // `StaticInit_AIWorld`
    (0x1167a8, 0x3bc0a0), // `StaticInit_AIWorld2`
    (0x126888, 0x3bc190), // `StaticInit_Boarder2`
    (0x1283f0, 0x3bc1c0), // `StaticInit_Boarder3`
    (0x12bff0, 0x3bc1f0), // `StaticInit_Takeoff`
    (0x138160, 0x3bc260), // `StaticInit_AIComputer`
    (0x13a520, 0x3bc290), // `StaticInit_Computer`
    (0x13d4b8, 0x3bc2f0), // `StaticInit_ScriptNode`
    (0x1616a0, 0x3bf150), // `StaticInit_AnimCtl`
    (0x1682e0, 0x3cbfc8), // `StaticInit_Rivals`
    (0x16d910, 0x3cd860), // `StaticInit_Circuit`
    (0x16dbe8, 0x3cd890), // `StaticInit_CamScript`
    (0x16de00, 0x3cd8c0), // `StaticInit_CamCamera`
    (0x16e630, 0x3cd8f0), // `StaticInit_Cml`
    (0x16e6f0, 0x3cd920), // `StaticInit_CamDirector`
    (0x1703c0, 0x3cd980), // `StaticInit_Camera`
    (0x171308, 0x3cd9b8), // `StaticInit_CamPath`
    (0x172168, 0x3cda18), // `StaticInit_CamScene`
    (0x1730e0, 0x3cda48), // `StaticInit_CamCamera2`
    (0x1790b8, 0x3cdbe8), // `StaticInit_OfflineObject2`
    (0x179138, 0x3cdc18), // `StaticInit_OfflineObject3`
    (0x1791b8, 0x3cdc48), // `StaticInit_OfflineObject4`
    (0x19e6a0, 0x3ce2a8), // `StaticInit_Font`
    (0x1c8cd0, 0x3d0d70), // `StaticInit_TerrainObjNode`
    (0x1d9a68, 0x3d0ec0), // `StaticInit_ParticleMan`
    (0x201018, 0x3d2110), // `StaticInit_Instance`
    (0x2023a8, 0x3d2140), // `StaticInit_AsyncBdrLoad`
    (0x221428, 0x3d2a38), // `StaticInit_CrowdSys`
    (0x222888, 0x3d2a68), // `StaticInit_MidiSys`
    (0x225d80, 0x3d2a98), // `StaticInit_Music`
    (0x228e38, 0x3d2ac8), // `StaticInit_SpeechSys`
    (0x22b240, 0x3d2b48), // `StaticInit_AudioTGroups`
    (0x22bd68, 0x3d2b78), // `StaticInit_WorldEmitter`
    (0x22e420, 0x3d2ba8), // `StaticInit_WorldTriggerMgr`
    (0x22e628, 0x3d2bd8), // `StaticInit_WorldTriggerMgr2`
    (0x251b20, 0x3d2cd8), // `StaticInit_Spline`
];

/// One of the forty initializers ([`HEADER_INITS`]): the three vectors written at `base`
pub fn init_header_vectors(m: &mut Mem, base: u32) {
    for (k, v) in HEADER_VECTORS.iter().enumerate() {
        for (j, &w) in v.iter().enumerate() {
            m.w32(base + 0x10 * k as u32 + 4 * j as u32, w);
        }
    }
}

/// The first wide layout (`StaticInit_PostAI` 0x114948, `StaticInit_HUD` 0x1a6998): the words before the header's
/// vectors, which follow at +0x60 (offset, bits)
pub const WIDE_A: [(u32, u32); 19] = [
    (0x0, 0x0),
    (0x4, 0x0),
    (0x8, 0x3f000000),
    (0x10, 0x0),
    (0x14, 0x0),
    (0x18, 0x3f800000),
    (0x20, 0x3f000000),
    (0x24, 0x0),
    (0x28, 0x3f000000),
    (0x30, 0x3f800000),
    (0x34, 0x0),
    (0x38, 0x3f800000),
    (0x40, 0xffffffff),
    (0x44, 0x3f800000),
    (0x48, 0x3f800000),
    (0x4c, 0x0),
    (0x50, 0x0),
    (0x54, 0x3f800000),
    (0x58, 0x3f800000),
];

/// The second (`StaticInit_Boarder` 0x11f4e8, `StaticInit_Lesson` 0x14edb0)
pub const WIDE_B: [(u32, u32); 19] = [
    (0x0, 0xffffffff),
    (0x4, 0x3f800000),
    (0x8, 0x3f800000),
    (0xc, 0x0),
    (0x10, 0x0),
    (0x14, 0x3f800000),
    (0x18, 0x3f800000),
    (0x20, 0x0),
    (0x24, 0x0),
    (0x28, 0x3f000000),
    (0x30, 0x0),
    (0x34, 0x0),
    (0x38, 0x3f800000),
    (0x40, 0x3f000000),
    (0x44, 0x0),
    (0x48, 0x3f000000),
    (0x50, 0x3f800000),
    (0x54, 0x0),
    (0x58, 0x3f800000),
];

/// The four wide initializers: the function, its place and its layout
pub const WIDE_INITS: [(u32, u32, &[(u32, u32)]); 4] = [
    (0x114948, 0x3bbf70, &WIDE_A), // `StaticInit_PostAI`
    (0x11f4e8, 0x3bc0d0, &WIDE_B), // `StaticInit_Boarder`
    (0x14edb0, 0x3bc350, &WIDE_B), // `StaticInit_Lesson`
    (0x1a6998, 0x3ce2d8, &WIDE_A), // `StaticInit_HUD`
];

/// One of the four wide initializers ([`WIDE_INITS`]): its layout's words at `base`, then the header's vectors at
/// `base + 0x60`
pub fn init_wide(m: &mut Mem, base: u32, layout: &[(u32, u32)]) {
    for &(o, v) in layout {
        m.w32(base + o, v);
    }
    init_header_vectors(m, base + 0x60);
}

/// The other constant blocks the static initializers write (row E1k2g2c), as the game's bits
pub enum Part {
    /// the header's three vectors ([`HEADER_VECTORS`]) at the offset
    Header(u32),
    /// a colour record: -1, then (1, 1, 0, 0, 1, 1), 7 words
    Record(u32),
    /// the axes block of the path headers: (0, 0, 0.5) (0, 0, 1) (0.5, 0, 0.5) (1, 0, 1), x y z 0x10 apart
    Axes(u32),
    /// one word
    Word(u32, u32),
    /// the eight corners of the unit cube, (±1, ±1, ±1, 0) with x slowest, 0x10 apart
    Corners(u32),
}

const ONE: u32 = 0x3f80_0000;
const HALF: u32 = 0x3f00_0000;
pub const RECORD: [u32; 7] = [0xffff_ffff, ONE, ONE, 0, 0, ONE, ONE];
pub const AXES: [[u32; 3]; 4] = [[0, 0, HALF], [0, 0, ONE], [HALF, 0, HALF], [ONE, 0, ONE]];

use Part::{Axes as A, Corners as C, Header as H, Record as R, Word as W};
const HR: &[Part] = &[H(0), R(0x30)];
const RH: &[Part] = &[R(0), H(0x20)];
const AH: &[Part] = &[A(0), H(0x40)];
const HA: &[Part] = &[H(0), A(0x30)];

/// The static initializers that only store constants (read from their disassembly, checked in `tests/statics.rs`):
/// (function, base, what it writes from the base)
pub const BLOCK_INITS: [(u32, u32, &[Part]); 66] = [
    (0x102e00, 0x3bbd00, &[H(0)]), // `StaticInit_SpinControl`
    (0x106d18, 0x3bbdc0, RH),      // `StaticInit_ResetWaitControl`
    (0x108090, 0x3bbe10, &[H(0)]), // `StaticInit_RailSlideControl`
    (0x108290, 0x3bbe40, &[H(0)]), // `StaticInit_WipeOutRecoverControl`
    (0x1096a8, 0x3bbe70, &[H(0)]), // `StaticInit_AirMotion`
    (0x10c0a0, 0x3bbf10, &[H(0)]), // `StaticInit_RailSlideMotion`
    (0x1107b0, 0x3bbf40, &[H(0)]), // `StaticInit_WipeOutRecoverMotion`
    (0x115ce8, 0x3bc000, AH),      // `StaticInit_Race`
    (0x123f48, 0x3bc160, &[H(0)]), // `StaticInit_AirPredict`
    // `StaticInit_BoarderRender`: (0.8, 0.8, 0.9) then the header's vectors
    (0x136ee0, 0x3bc220, &[W(0, 0x3f4c_cccd), W(4, 0x3f4c_cccd), W(8, 0x3f66_6666), H(0x10)]),
    (0x13b578, 0x3bc2c0, &[H(0)]), // `StaticInit_CounterNode`
    (0x149198, 0x3bc320, &[H(0)]), // `StaticInit_RailManNode`
    (0x153490, 0x3bc3e0, RH),      // `StaticInit_Player`
    (0x1544c0, 0x3bc430, &[H(0)]), // `StaticInit_RigidBody`
    (0x154f98, 0x3bc460, RH),      // `StaticInit_GameTrickInfo`
    (0x157cb0, 0x3bc4b0, RH),      // `StaticInit_Score`
    (0x16e870, 0x3cd950, &[H(0)]), // `StaticInit_OfflineObject`
    (0x171ee0, 0x3cd9e8, &[H(0)]), // `StaticInit_CamRegion`
    (0x17c1d8, 0x3cdc78, HR),      // `StaticInit_Loc`
    // `StaticInit_BxList`: the list at 0x337c60 constructed (0x17d2e0: two words 0)
    (0x17dc08, 0x337c60, &[W(0, 0), W(4, 0)]),
    (0x181908, 0x3cdcc8, RH), // `StaticInit_Game`
    (0x1955e8, 0x3cde98, RH),      // `StaticInit_ReplayPlaylist`
    (0x1965e8, 0x3cdee8, RH),      // `StaticInit_TextBox`
    (0x1968c8, 0x3cdf38, &[A(0)]), // `StaticInit_AIP`
    (0x196a58, 0x3cdf78, &[A(0)]), // `StaticInit_EventPath`
    (0x196b18, 0x3cdfb8, HA),      // `StaticInit_EventPath2`
    (0x196be8, 0x3ce028, &[A(0)]), // `StaticInit_EventPath3`
    (0x196c50, 0x3ce068, &[A(0)]), // `StaticInit_EventPath4`
    (0x196cb8, 0x3ce0a8, AH),      // `StaticInit_EventPath5`
    (0x196d88, 0x3ce118, HA),      // `StaticInit_EventPath6`
    (0x196e58, 0x3ce188, HA),      // `StaticInit_EventPath7`
    (0x197c78, 0x3ce1f8, &[A(0)]), // `StaticInit_Path`
    (0x198768, 0x3ce238, &[A(0)]), // `StaticInit_AnimObjectNode`
    (0x19a998, 0x3ce278, &[H(0)]), // `StaticInit_AnimTexFlipNode`
    // `StaticInit_Font2`: the record at 0x337fe8 constructed (0x19b0d0: 1, 1, 1, 1, 0.01)
    (0x19c778, 0x337fe8, &[W(0, ONE), W(4, ONE), W(8, ONE), W(0xc, ONE), W(0x10, 0x3c23_d70a)]),
    (0x1cafd0, 0x3d0dd0, HR),      // `StaticInit_EffectsLoader`
    (0x1d39a0, 0x3d0e20, RH),      // `StaticInit_MemCardUI`
    (0x1d4f80, 0x3d0e70, RH),      // `StaticInit_MockupEditor`
    (0x1d9ba8, 0x3d0ef0, &[R(0)]), // `StaticInit_ParticleMan2`
    (0x1f04b8, 0x3d2010, RH),      // `StaticInit_ReplayOverlay`
    (0x1fa090, 0x3d2060, &[R(0)]), // `StaticInit_SplineModelNode`
    (0x1fb230, 0x3d2080, AH),      // `StaticInit_SplinePathNode`
    (0x1fec90, 0x3d20f0, &[R(0)]), // `StaticInit_HUD3`
    (0x21e598, 0x3d29b8, RH),      // `StaticInit_Audio`
    (0x21ebd8, 0x3d2a08, &[H(0)]), // `StaticInit_Controller`
    (0x22a3c8, 0x3d2af8, HR),      // `StaticInit_StreamSys`
    (0x235dc8, 0x3d2c08, RH),      // `StaticInit_Speech`
    (0x235f48, 0x3d2c58, &[H(0)]), // `StaticInit_Speech2`
    (0x23bab0, 0x3439d0, &[C(0)]), // `StaticInit_SphereTreeBufCache`: the sphere trees' corner table
    // `StaticInit_MemPool`: the pool at 0x345e48 constructed (0x23d148: four words 0)
    (0x23d448, 0x345e48, &[W(0, 0), W(4, 0), W(8, 0), W(0xc, 0)]),
    // `StaticInit_Spline2`: a 3x3 identity (rows 0x10 apart) and a 4x4 one at +0x30 (`animpose::MATRIX` 0x346440)
    (
        0x251238,
        0x346410,
        &[
            W(0, ONE), W(4, 0), W(8, 0), W(0xc, 0), W(0x10, ONE), W(0x14, 0), W(0x18, 0), W(0x1c, 0), W(0x20, ONE),
            W(0x30, ONE), W(0x34, 0), W(0x38, 0), W(0x3c, 0), W(0x40, 0), W(0x44, ONE), W(0x48, 0), W(0x4c, 0),
            W(0x50, 0), W(0x54, 0), W(0x58, ONE), W(0x5c, 0), W(0x60, 0), W(0x64, 0), W(0x68, 0), W(0x6c, ONE),
        ],
    ),
    (0x2577a0, 0x346480, &[W(0, 0)]), // `StaticInit_SurfaceTable`
    (0x267d88, 0x3d2e48, RH),         // `StaticInit_FE3DCharacter`
    (0x26c380, 0x3d2ee8, HR),         // `StaticInit_FE3DCamera`
    (0x26f1f8, 0x3d2f88, HR),         // `StaticInit_FE3DMenu`
    (0x26ffd0, 0x3d2fd8, &[R(0)]),    // `StaticInit_FE3DWorld`
    (0x271140, 0x3d2ff8, RH),         // `StaticInit_FE3DSound`
    (0x275c88, 0x3d3048, HR),         // `StaticInit_FE3DTextIcon`
    (0x28df58, 0x3d34b8, HR),         // `StaticInit_FECustomBody`
    (0x293168, 0x3d3508, RH),         // `StaticInit_FEStateMCOverlay`
    (0x29d688, 0x3d3558, HR),         // `StaticInit_FE3DStateUserName`
    (0x2aaab0, 0x3d35b0, RH),         // `StaticInit_FE3DStateOptions`
    (0x2aba78, 0x3d3600, HR),         // `StaticInit_FE3DStateVideo`
    (0x2ac4d8, 0x3d3650, HR),         // `StaticInit_FE3DGroup`
    (0x2ad728, 0x3d36a0, HR),         // `StaticInit_FE3DWidget`
    // `StaticInit_FE3DScrollingText`: (1, 1, 1, 1), (1, 0.8, 0.1, 0.1), then the header's vectors and a record
    (
        0x2b25c0,
        0x3d36f0,
        &[
            W(0, ONE), W(4, ONE), W(8, ONE), W(0xc, ONE), W(0x10, ONE), W(0x14, 0x3f4c_cccd), W(0x18, 0x3dcc_cccd),
            W(0x1c, 0x3dcc_cccd), H(0x20), R(0x50),
        ],
    ),
];

/// One of [`BLOCK_INITS`]: its parts written from `base`
pub fn init_blocks(m: &mut Mem, base: u32, parts: &[Part]) {
    for p in parts {
        match *p {
            Part::Header(o) => init_header_vectors(m, base + o),
            Part::Record(o) => {
                for (k, &w) in RECORD.iter().enumerate() {
                    m.w32(base + o + 4 * k as u32, w);
                }
            }
            Part::Axes(o) => {
                for (k, v) in AXES.iter().enumerate() {
                    for (j, &w) in v.iter().enumerate() {
                        m.w32(base + o + 0x10 * k as u32 + 4 * j as u32, w);
                    }
                }
            }
            Part::Word(o, w) => m.w32(base + o, w),
            Part::Corners(o) => {
                const M1: u32 = 0xbf80_0000;
                for k in 0..8u32 {
                    let c = |bit: u32| if k & bit != 0 { ONE } else { M1 };
                    let at = base + o + 0x10 * k;
                    m.w32(at, c(4));
                    m.w32(at + 4, c(2));
                    m.w32(at + 8, c(1));
                    m.w32(at + 0xc, 0);
                }
            }
        }
    }
}

/// `StaticInit_GroundMotion` 0x10af18: the header's vectors at 0x3bbea0, and the surface table's load factor
/// 0x31d308 = 0x31d304 / 30 (`ground_motion`'s `LOAD_SCALE`)
pub fn static_init_ground_motion(m: &mut Mem) {
    let q = crate::ps2f::F(f32::from_bits(m.r32(0x31d304))) / crate::ps2f::F(30.0);
    init_header_vectors(m, 0x3bbea0);
    m.w32(0x31d308, q.0.to_bits());
}

/// The six static initializers that also construct objects: each writes its constants as [`BLOCK_INITS`] does
/// (read from their disassembly), then builds its object on the game's memory.
pub const OBJECT_INITS: [u32; 6] = [0x26d260, 0x178e40, 0x177c60, 0x169d58, 0x167180, 0x15a990];

/// `StaticInit_CheatCodes` 0x26d260: the header's vectors and a record at 0x3d2f38, and the widgets' event record
/// (`fe_widget::EVENT` 0x347e10) constructed: +0 0, +0x3c 1, the byte +0x34 0, +0x38 1, +0x40 / +0x48 / +0x4c 0,
/// then not picked (`FE3DPlayer_ClearPick` 0x265bb8: the byte +0x44 -1)
pub fn static_init_cheat_codes(m: &mut Mem) {
    init_blocks(m, 0x3d2f38, HR);
    let e = crate::fe_widget::EVENT;
    m.w32(e, 0);
    m.w32(e + 0x3c, 1);
    m.w8(e + 0x34, 0);
    m.w32(e + 0x38, 1);
    m.w32(e + 0x40, 0);
    m.w32(e + 0x48, 0);
    m.w32(e + 0x4c, 0);
    crate::fe_manager::player_reset(m, e);
}

/// `StaticInit_Camera2` 0x178e40: a record and the header's vectors at 0x3cdb98, the eight camera animations at
/// 0x3366a0 (0x40 apart) given their table (`CamAnimation` 0x37ee70), then the second camera (0x3368b0) built
/// (`BxCamera_Init` 0x173820)
pub fn static_init_camera2(m: &mut Mem, env: &mut dyn crate::camera_ctl::CamCtlEnv) {
    init_blocks(m, 0x3cdb98, RH);
    for k in 0..8 {
        m.w32(0x3366a0 + 0x40 * k, crate::camera_ctl::VT_CAM_ANIMATION);
    }
    crate::camera_ctl::bx_camera_init(m, env, 0x3368b0);
}

/// `StaticInit_Cam` 0x177c60: the axes and the header's vectors at 0x3cdb28, then the main camera (0x335730) built
/// (`BxCamera_Init` 0x173820)
pub fn static_init_cam(m: &mut Mem, env: &mut dyn crate::camera_ctl::CamCtlEnv) {
    init_blocks(m, 0x3cdb28, AH);
    crate::camera_ctl::bx_camera_init(m, env, 0x335730);
}

/// `StaticInit_RaceScene` 0x169d58: the header's vectors at 0x3cbff8, the pre-race selection (0x32ecf0) cleared and
/// the scene index built (`PreRaceSel_BuildSceneIndex` 0x168360), the race scene (0x32edc0) constructed
/// (`RaceScene_Construct` 0x169640)
pub fn static_init_race_scene(m: &mut Mem) {
    init_blocks(m, 0x3cbff8, &[H(0)]);
    crate::roster::build_scene_index(m, 0x32ecf0);
    crate::scene::construct_mem(m, 0x32edc0);
}

/// `StaticInit_Career` 0x167180: the header's vectors at 0x3cbf98, the career (0x32b390) constructed
/// (`Career_Construct` 0x161730)
pub fn static_init_career(m: &mut Mem) {
    init_blocks(m, 0x3cbf98, &[H(0)]);
    crate::career::construct(m, 0x32b390);
}

/// `StaticInit_AnimLayer` 0x15a990: the header's vectors at 0x3bc500, the animation bank (`animdata::BANK` 0x3211a8)
/// constructed (`AnimData_Construct` 0x158c38, which makes its archive with `cAsyncBigFile::cAsyncBigFile` 0x23bd10)
pub fn static_init_anim_layer(m: &mut Mem, env: &mut dyn crate::animseq::SeqEnv) {
    init_blocks(m, 0x3bc500, &[H(0)]);
    crate::animdata::construct(m, env, crate::animdata::BANK);
}
