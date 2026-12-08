//! The app's exact chase camera on the ported game code (board row E11d): replaces `race.rs`'s `ChaseCam` stand-in
//! with `cBxCamera::vf1` 0x177078, `Camera_TrackRider` 0x173270, `CamScript_CutTo` 0x174c98 / `Camera_GotoNamed`
//! 0x174888, `CamCamera_EvalPosition` 0x16e900, `Camera_CollideWorld` 0x16fe60 / `Camera_CollidePush` 0x16fb08,
//! `CamCamera_EvalLookAt` 0x1722e8, `Camera_SmoothOutput` 0x174238, and `Game_UpdateCameras` 0x17f390, driven by the
//! named camera parameter blocks read directly from `COMMONOB.CML` (and the course's `.cml`) and the 26-slot rider
//! list built from our riders.

use std::collections::HashMap;
use std::sync::Arc;

use glam::{Mat3, Quat, Vec3};

use crate::camera::{
    self, CamEnv, CamOut, CamP, CondP, CondRider, Entry, LastDir, Line, LookEnv, LookEntry, LookP, LookRider, LookView,
    RayRes, RegionEnv, RegionP, Shake, SmoothEnv, StageOut, TargetRider, TrackRider, Tracker, WorldEnv,
};
use crate::camera_ctl;
use crate::camera_update::{self, CamEntry, EntryEnv};
use crate::campath::{self, BlendCalls, BlendEnv, BlendState, CutFade, Key, KeyEnv, OrbitEnv, Owner};
use crate::camscript::{self, ActorLocal, CutEnv, RiderEnv, SceneEnv, ScenePoint, SceneRec, ScriptEnv, Step, UpdateEnv};
use crate::collide::CollisionWorld;
use crate::orient;
use crate::ps2f::F;
use crate::rider::{ground_tick, placed_heading, Rider};
use crate::worldline::WorldLine;

/// The game's 1/60 s tick (`0x3c888889`).
const TICK: f32 = f32::from_bits(0x3c88_8889);

/// The four chase modes cycled by the camera button (`Camera_ApplyModeIndex` 0x173eb8 / `Camera_CycleMode` 0x173e70):
/// `(mode_id, named camera in COMMONOB.CML)`.
pub const MODE_PRESETS: [(u32, &str); 4] = [
    (2, "chase board"),
    (4, "chase near"),
    (5, "chase far"),
    (6, "chase over"),
];

/// The camera shake table from `SLUS_203.26` at `0x337798` (`0xbd` = 189 floats; `CamCamera_EvalPosition` 0x16e900).
const SHAKE_WORDS: [u32; 189] = [
    0x3bfadf2f, 0xbcbe61d0, 0xbd3d9dbb, 0xbd5c8a7a, 0xbd29003f, 0xbcbffef4, 0xbc3becab, 0x3a480410,
    0x3ca56bca, 0x3d004fb1, 0x3ceec9e2, 0x3cdebfa9, 0x3ca9d1f6, 0x3cd10907, 0x3c8793de, 0x3c134acb,
    0x3c1e0a42, 0x3c46b053, 0x3c9c1b54, 0x3c2ba7b9, 0xbaac18f8, 0xbcc3f1c7, 0xbd09b414, 0xbd480e8d,
    0xbda5ecc4, 0xbdef9336, 0xbde88c61, 0xbd878290, 0x3a5d82fd, 0x3d126528, 0x3d93d85a, 0x3e151e32,
    0x3e452b4e, 0x3e37b80b, 0x3e0c269a, 0x3da6601c, 0x3d151505, 0xbd880f99, 0xbe3aed57, 0xbe711a97,
    0xbe6a569b, 0xbe581ba8, 0xbe37e069, 0xbe0b0ff1, 0xbd876966, 0x3c21272d, 0x3d904253, 0x3e23c31e,
    0x3e84e161, 0x3e989d6b, 0x3e94cee6, 0x3e86c82e, 0x3e703298, 0x3e57b891, 0x3e3eaee2, 0x3e228c37,
    0x3de60b2d, 0x3da25bfb, 0x3d66a012, 0x3d19a416, 0x3d026139, 0x3d131ca8, 0x3d3e7d13, 0x3d375c8e,
    0x3d387ad1, 0x3d529aa2, 0x3da41249, 0x3dad17c6, 0x3d9d29dc, 0x3d85b185, 0x3d50ebab, 0x3ca2424a,
    0x3cfa7653, 0x3d599fe4, 0x3cf82907, 0xbcb6f3b2, 0xbd40fece, 0xbd8fa051, 0xbdb5ffe7, 0xbdbd4e90,
    0xbdbcdbbe, 0xbdc25072, 0xbdda78f2, 0xbddede12, 0xbdb46f58, 0xbd51cc10, 0xbc9df97b, 0x3cdd0d8d,
    0x3d96ebd5, 0x3daca46e, 0x3dde14be, 0x3e25f17c, 0x3e65db34, 0x3e7574b4, 0x3e6a0770, 0x3e4c8084,
    0x3e402e66, 0x3e1bc409, 0x3df1c21a, 0x3dd2c1f4, 0x3dee9c45, 0x3e03532e, 0x3e027cbf, 0x3de193b4,
    0x3de6b9c3, 0x3deb19a4, 0x3da486ad, 0x3cec3761, 0xbc92fd33, 0xbd2ab042, 0xbd1097c8, 0xbcba2be0,
    0xbd263843, 0xbd91654d, 0xbdad36b5, 0xbda22dd8, 0xbdbe7afa, 0xbe28259e, 0xbe84625f, 0xbe98b5cc,
    0xbea3cbc5, 0xbebdde7a, 0xbecff66f, 0xbec95fab, 0xbeb2ef0b, 0xbe9cc533, 0xbe907fed, 0xbe759536,
    0xbe32120e, 0xbe167558, 0xbdfa27af, 0xbdb13be2, 0xbd4205ff, 0xbd27e953, 0xbdb2745c, 0xbe03e037,
    0xbdf6bdb2, 0xbded6239, 0xbe0686a5, 0xbe0bc6eb, 0xbdfcac8e, 0xbdd95140, 0xbdc35ac9, 0xbdb53587,
    0xbc76cacd, 0x3d63a29c, 0x3d6d4c34, 0x3d50fb65, 0x3d49de05, 0x3d3f572e, 0x3cda89b9, 0xbc9df97b,
    0xbd0ac083, 0xbcb4cc25, 0xbcd44dcb, 0xbd22d624, 0xbd17b95a, 0xbc9e6eeb, 0x3c58c6d6, 0x3cb9799e,
    0x3c955715, 0x3c82cd3a, 0x3c2ec4a4, 0x3bc36545, 0xbc47d5ed, 0xbcabef07, 0xba84a516, 0x3cbf1c76,
    0x3d51a544, 0x3d8a2a0b, 0x3db4013f, 0x3e010731, 0x3e12a6b1, 0x3e16e3b4, 0x3e08b828, 0x3dd7de0d,
    0x3d634656, 0xbd215875, 0xbe1b239a, 0xbe4ba9d2, 0xbe58d196, 0xbe6e54b5, 0xbe803d57, 0xbe81e96c,
    0xbe3346dc, 0xbdb2b021, 0xbd3f6c27, 0xbc925fe9, 0x3c8e086c,
];

fn shake_table() -> [f32; 189] {
    SHAKE_WORDS.map(f32::from_bits)
}

/// One named camera parameter block from a `.cml` file (`COMMONOB.CML`, `0x174` bytes): view (`CamP`, `+0x00..+0x120`),
/// lens (`LookP`, `+0x120..+0x168`), near plane (`+0x168`), and cut-latch flag (`+0x170`).
#[derive(Clone, Debug)]
pub struct CamBlock {
    pub pos: CamP,
    pub look: LookP,
    pub f168: f32,
    pub w170: u32,
    /// Raw view words (`+0x00..+0x11c`, 71 words) for `CamScript_BlendOrbit` 0x175450.
    pub view_words: [u32; 71],
    /// Raw lens words (`+0x120..+0x164`, 17 words) for `CamScript_BlendOrbit` 0x175450.
    pub lens_words: [u32; 17],
}

impl CamBlock {
    /// Parse `CamP` from its 71 raw `u32` view words (`+0x00..+0x11c`).
    pub fn parse_pos_words(w: &[u32; 71]) -> CamP {
        let u = |o: usize| w[o / 4];
        let i = |o: usize| u(o) as i32;
        let f = |o: usize| f32::from_bits(u(o));
        CamP {
            w00: i(0x00),
            w04: i(0x04),
            w10: i(0x10),
            f14: f(0x14),
            w18: i(0x18),
            w1c: u(0x1c),
            w20: i(0x20),
            w24: u(0x24),
            w28: i(0x28),
            w2c: i(0x2c),
            w30: i(0x30),
            base: [f(0x3c), f(0x68), f(0x94)],
            f_b8: f(0xb8),
            f_c4: f(0xc4),
            w_c8: i(0xc8),
            f_cc: f(0xcc),
            f_d0: f(0xd0),
            w_d4: i(0xd4),
            w_d8: i(0xd8),
            f_dc: f(0xdc),
            w_e0: i(0xe0),
            w_f8: i(0xf8),
            w_fc: i(0xfc),
            f_100: f(0x100),
            w_108: i(0x108),
            f_10c: f(0x10c),
            f_110: f(0x110),
            f_114: f(0x114),
            f_118: f(0x118),
        }
    }

    /// Parse `LookP` from its 17 raw `u32` lens words (`+0x120..+0x164`).
    pub fn parse_look_words(w: &[u32; 17]) -> LookP {
        let u = |o: usize| w[o / 4];
        let i = |o: usize| u(o) as i32;
        let f = |o: usize| f32::from_bits(u(o));
        LookP {
            w00: i(0x00),
            w04: i(0x04),
            off: [f(0x08), f(0x0c), f(0x10)],
            f14: f(0x14),
            f18: f(0x18),
            f1c: f(0x1c),
            f20: f(0x20),
            f24: f(0x24),
            f28: f(0x28),
            w2c: i(0x2c),
            w30: i(0x30),
            w34: i(0x34),
            w38: i(0x38),
            f3c: f(0x3c),
            w40: i(0x40),
        }
    }

    /// Pack a `CamP` into its 71 raw `u32` view words (`+0x00..+0x11c`).
    fn pack_pos_words(p: &CamP) -> [u32; 71] {
        let mut w = [0u32; 71];
        w[0x00 / 4] = p.w00 as u32;
        w[0x04 / 4] = p.w04 as u32;
        w[0x10 / 4] = p.w10 as u32;
        w[0x14 / 4] = p.f14.to_bits();
        w[0x18 / 4] = p.w18 as u32;
        w[0x1c / 4] = p.w1c;
        w[0x20 / 4] = p.w20 as u32;
        w[0x24 / 4] = p.w24;
        w[0x28 / 4] = p.w28 as u32;
        w[0x2c / 4] = p.w2c as u32;
        w[0x30 / 4] = p.w30 as u32;
        w[0x3c / 4] = p.base[0].to_bits();
        w[0x68 / 4] = p.base[1].to_bits();
        w[0x94 / 4] = p.base[2].to_bits();
        w[0xb8 / 4] = p.f_b8.to_bits();
        w[0xc4 / 4] = p.f_c4.to_bits();
        w[0xc8 / 4] = p.w_c8 as u32;
        w[0xcc / 4] = p.f_cc.to_bits();
        w[0xd0 / 4] = p.f_d0.to_bits();
        w[0xd4 / 4] = p.w_d4 as u32;
        w[0xd8 / 4] = p.w_d8 as u32;
        w[0xdc / 4] = p.f_dc.to_bits();
        w[0xe0 / 4] = p.w_e0 as u32;
        w[0xf8 / 4] = p.w_f8 as u32;
        w[0xfc / 4] = p.w_fc as u32;
        w[0x100 / 4] = p.f_100.to_bits();
        w[0x108 / 4] = p.w_108 as u32;
        w[0x10c / 4] = p.f_10c.to_bits();
        w[0x110 / 4] = p.f_110.to_bits();
        w[0x114 / 4] = p.f_114.to_bits();
        w[0x118 / 4] = p.f_118.to_bits();
        w
    }

    /// Pack a `LookP` into its 17 raw `u32` lens words (`+0x120..+0x164`).
    fn pack_look_words(l: &LookP) -> [u32; 17] {
        let mut w = [0u32; 17];
        w[0x00 / 4] = l.w00 as u32;
        w[0x04 / 4] = l.w04 as u32;
        w[0x08 / 4] = l.off[0].to_bits();
        w[0x0c / 4] = l.off[1].to_bits();
        w[0x10 / 4] = l.off[2].to_bits();
        w[0x14 / 4] = l.f14.to_bits();
        w[0x18 / 4] = l.f18.to_bits();
        w[0x1c / 4] = l.f1c.to_bits();
        w[0x20 / 4] = l.f20.to_bits();
        w[0x24 / 4] = l.f24.to_bits();
        w[0x28 / 4] = l.f28.to_bits();
        w[0x2c / 4] = l.w2c as u32;
        w[0x30 / 4] = l.w30 as u32;
        w[0x34 / 4] = l.w34 as u32;
        w[0x38 / 4] = l.w38 as u32;
        w[0x3c / 4] = l.f3c.to_bits();
        w[0x40 / 4] = l.w40 as u32;
        w
    }

    /// Parse a raw `0x174`-byte camera record body from `COMMONOB.CML` (or a course `.cml`).
    pub fn parse(b: &[u8]) -> Option<Self> {
        if b.len() < 0x174 {
            return None;
        }
        let u = |o: usize| u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]);
        let f = |o: usize| f32::from_bits(u(o));
        let mut view_words = [0u32; 71];
        for k in 0..71 {
            view_words[k] = u(4 * k);
        }
        let mut lens_words = [0u32; 17];
        for k in 0..17 {
            lens_words[k] = u(0x120 + 4 * k);
        }
        let pos = Self::parse_pos_words(&view_words);
        let look = Self::parse_look_words(&lens_words);
        Some(Self { pos, look, f168: f(0x168), w170: u(0x170), view_words, lens_words })
    }
}

/// STANDIN: fallback `COMMONOB.CML` chase preset blocks used only when no `.cml` file is loaded (headless unit tests
/// and level folders without `Camera/commonob.cml`); values match `DATA/CAMERA/COMMONOB.CML` verbatim.
fn fallback_presets() -> HashMap<String, CamBlock> {
    let make = |f14, w1c, w24, base_z, f_cc, f_d0, f_100, f_10c, f_110, f_114, f_118, off_z, f18, f20, f24, f28, w2c, w30, w34, f168| {
        let pos = CamP {
            w00: 1, w04: 0, w10: 1, f14, w18: 1, w1c, w20: 1, w24, w28: 0, w2c: 4, w30: 0,
            base: [0.0, 0.0, base_z], f_b8: 0.0, f_c4: 0.0,
            w_c8: 1, f_cc, f_d0, w_d4: 1, w_d8: 0, f_dc: 0.0, w_e0: 0,
            w_f8: 1, w_fc: 0, f_100, w_108: 0, f_10c, f_110, f_114, f_118,
        };
        let look = LookP {
            w00: 1, w04: 0, off: [0.0, 0.0, off_z], f14: 0.0, f18, f1c: 0.0,
            f20, f24, f28, w2c, w30, w34, w38: 0, f3c: 1000.0, w40: 0,
        };
        let view_words = CamBlock::pack_pos_words(&pos);
        let lens_words = CamBlock::pack_look_words(&look);
        CamBlock { pos, look, f168, w170: 0, view_words, lens_words }
    };
    let mut m = HashMap::new();
    let far = make(15.0, 4, 0x4100_0000, 0.0, 500.0, 0.0, -0.7, -1.35, 1.0, 2.0, 1.5, 100.0, 0.03, 1.65, 5.0, 8.0, 1, 0, 0xdead_c0ed_u32 as i32, 30.0);
    let mut rev = far.clone();
    rev.pos.f_dc = std::f32::consts::PI;
    rev.view_words[0xdc / 4] = rev.pos.f_dc.to_bits();
    m.insert("chase reverse".into(), rev);
    m.insert("chase board".into(), make(6.0, 2, 0x4000_0000, 0.0, 150.0, 0.0, -0.5, -1.1, 0.6, 1.5, 1.0, 0.0, 0.27, 1.2, 4.0, 2.0, 1, 1, 0, 10.0));
    m.insert("chase eyes".into(), make(6.0, 2, 0x4000_0000, 0.0, 150.0, 0.0, -0.5, -1.1, 0.6, 1.5, 1.0, 0.0, 0.27, 1.2, 4.0, 2.0, 1, 1, 0, 10.0));
    m.insert("chase near".into(), make(16.0, 3, 0x4040_0000, 35.0, 180.0, 30.0, -0.5, -2.1, 0.8, 2.0, 1.0, 100.0, -0.16, 1.65, 5.0, 4.0, 1, 0, 0xdead_c0ed_u32 as i32, 15.0));
    m.insert("chase far".into(), far.clone());
    m.insert("chase over".into(), make(15.0, 4, 0x4100_0000, 0.0, 1000.0, 0.0, -0.85, -1.5, 0.6, 2.0, 2.0, 100.0, 0.15, 1.65, 25.0, 4.0, 0, 0, 0xdead_c0ed_u32 as i32, 50.0));
    m.insert("replay start".into(), far.clone());
    m.insert("replay cam".into(), far);
    m
}

/// Commands emitted by `CamScript_StartScene` 0x176850, `RaceScene_UpdateCastClips` 0x177020, and
/// `CamScript_ResetActorAnims` 0x176f38 for the host to apply to the race's riders (row E11m).
#[derive(Clone, Debug, PartialEq)]
pub enum SceneCmd {
    /// `Boarder_PlaceAt` 0x11cae8: place rider `rider` (index in `riders`) at game cm `pos` and `heading` (rad).
    PlaceRider { rider: usize, pos: [f32; 3], heading: f32 },
    /// `RaceScene_PlayCastClip` 0x169be8: play resolved clip key `clip_key` (from `CamAnimation` CML type 1) on `rider`.
    PlayClip { rider: usize, clip_key: i32 },
    /// `CamScript_ResetActorAnims` 0x176f38 -> `AnimCtl_BlendOutAll` 0x15ee30: reset rider `rider`'s scene animation.
    ResetRiderAnim { rider: usize },
}

/// One of the eight actor slots on `cBxCamera` (+0x220, stride 0x40; `CamScript_StartScene` 0x176850 /
/// `RaceScene_UpdateCastClips` 0x177020 / `IsRiderAnimDone` 0x16db88).
#[derive(Clone, Debug, Default)]
struct SceneActorSlot {
    /// Clip-key list from `CamAnimation_InitScoped` 0x16d9d0 / `CamAnimation` 0x16d990 (without trailing -1).
    keys: Vec<i32>,
    /// +0x08: current index into `keys`.
    clip_idx: usize,
    /// +0x0c: rider index in the race's rider slice.
    rider: usize,
    /// +0x10: active flag (mirrored in `obj[(0x230 + k * 0x40) / 4]`).
    active: bool,
    /// +0x14: hold rider at `place`/`heading` every tick (`RaceScene_UpdateCastClip` 0x16daa8).
    hold: bool,
    /// +0x20..+0x2c: game-space cm position.
    place: [f32; 3],
    /// +0x30: game-space heading (rad).
    heading: f32,
    /// Set when `PlayClip` was just emitted this tick so `UpdateCastClips` / `IsRiderAnimDone` waits one tick for
    /// the host to apply `play_clip` and reset `layer_phase(0)`.
    just_started: bool,
}

/// The exact game chase camera (`cBxCamera` 0x3368b0 + `Game_UpdateCameras` 0x17f390), replacing `race.rs`'s
/// `ChaseCam` stand-in (row E11d).
pub struct ExactCam {
    /// Last Bevy-space camera position (metres, Y up).
    pub pos: Vec3,
    /// Last Bevy-space look-at point (5 m ahead along camera forward).
    pub look: Vec3,
    /// Camera mode index `0..=3` (`chase board`, `chase near`, `chase far`, `chase over`; default `2`).
    pub mode: usize,
    /// Last camera roll (radians, from `Camera_SmoothOutput` `+0x440`).
    pub roll: f32,
    /// Last horizontal field of view (radians, from `Camera_SmoothOutput` `+0x444`).
    pub fov: f32,
    /// Last near plane distance (cm, from `CamScript_CutTo` `+0x448`).
    pub near: f32,
    /// Last 4×4 transposed view matrix built by `Game_UpdateCameras` 0x17f390 (`race +0xc0`, cm, `+X right, +Y up, +Z ahead`).
    pub view_matrix: [[f32; 4]; 4],
    /// Last camera basis in Bevy space (`(right, up, forward)`, unit vectors) derived directly from `Game_UpdateCameras`.
    pub basis: (Vec3, Vec3, Vec3),
    /// The game's `cBxCamera` object (`0xec0` bytes, `u32` words).
    obj: Vec<u32>,
    /// The 26 rider trackers (`Camera_SetFocusRider` 0x173c50 / `Camera_UpdateRiderTracks` 0x174010).
    trackers: [Tracker; 26],
    /// The trackers' marker positions (+0x14) as last frame left them (`Camera_UpdateRiderTracks`' copy to +0x828),
    /// for the region triggers.
    prev_markers: [[f32; 3]; 26],
    /// The camera regions (CML kind 4) of each loaded camera file, in load order (row E11n).
    regions: Vec<Vec<Region>>,
    /// Loaded named camera blocks from `COMMONOB.CML` (plus course `.cml` / `scripts.cml`).
    blocks: HashMap<String, CamBlock>,
    /// Optional raw `Cml` handle to look up additional named cameras on demand.
    cml: Option<Arc<tricky_data::intro::Cml>>,
    /// Course start stage area (`Mdl_StageArea_Start`, area 1) for `Cam_StageAreaToWorld` 0x1777d0.
    stage_area: Option<(Vec3, Quat)>,
    /// Course finish area (`Mdl_StageArea_Finish`, area 2) for `Cam_StageAreaToWorld` 0x1777d0.
    finish_area: Option<(Vec3, Quat)>,
    /// Linear blend endpoints (`0x3cda78` / `0x3cdad0` statics for `CamScript_BlendLinear` 0x174d28).
    blend_state: BlendState,
    /// Cut fade statics (`0x3365f4` / `0x3365f8` / `0x3365fc` for `Camera_UpdateCutFade` 0x174b38).
    cut_fade: CutFade,
    /// Queued fallback director scripts (used only when `!use_game_scenes`, popped in order).
    script_queue: Vec<String>,
    /// Eight scene actor slots (`cBxCamera + 0x220`, stride 0x40; `CamScript_StartScene` 0x176850 /
    /// `RaceScene_UpdateCastClips` 0x177020 / `IsRiderAnimDone` 0x16db88, row E11m).
    scene_actors: [SceneActorSlot; 8],
    /// Scene actor commands queued for the host (`PlaceRider`, `PlayClip`, `ResetRiderAnim`).
    scene_cmds: Vec<SceneCmd>,
    /// Last rider count seen in `update_riders` (for `CamScript_ResetActorAnims` when `start_script`/`stop_script`
    /// runs outside `step_tick`).
    last_rider_count: usize,
    /// Loaded `CamPath` records referenced by `obj[PATH + 9]` (1-based handle).
    paths: Vec<PathData>,
    /// Camera shake read indices (`0x335718` / `0x33571c`).
    shake: Shake,
    /// Last non-zero flat direction to target (`0x335724` / `0x335728`).
    last_dir: LastDir,
    /// `Camera_CollideWorld` call counter (`0x335720`).
    collide_counter: u32,
    /// Accumulated time for fixed 60 Hz camera ticks.
    acc: f32,
    /// Whether the camera has been stepped at least once since creation / reset.
    initialized: bool,
    /// Focus rider's `respawns` count as of the last tick (a change triggers `Camera_Cut`).
    seen_respawns: u32,
    /// Each rider's laps left (+0x114), in the order `update_riders` takes them, for the regions' +0x170 hold
    laps: Vec<u32>,
    /// Replay camera mode flag (`CAM_REPLAY` `0x337774`, `Camera_SetReplayMode` `0x1785c0`, row E11o).
    replay_mode: bool,
    /// Chosen replay camera preset `1..=8` (`PRESET` `0x3368a0`, `Camera_SelectPreset` `0x1786d0`, row E11o).
    preset: u32,
    /// Replay chase camera's focus rider index (`CHASE_RIDER` `0x337770`, `Camera_SetChaseParams` `0x178a28`, row E11o).
    chase_rider: u32,
}

impl Default for ExactCam {
    fn default() -> Self {
        let mut obj = vec![0u32; 0xec0 / 4];
        // `Camera_Reset` 0x173a98 initial state: mode index 2 ("chase far", mode 5), cut pending
        obj[0] = 2;
        obj[1] = 1; // +0x04 cut pending
        obj[2] = 0; // +0x08 cut2
        obj[0x10 / 4] = 500.0f32.to_bits();
        obj[0x428 / 4] = MODE_PRESETS[2].0;
        obj[0x444 / 4] = 1.65f32.to_bits();
        obj[0x448 / 4] = 30.0f32.to_bits();
        obj[0x49c / 4] = 1.65f32.to_bits();
        obj[0x4a0 / 4] = 30.0f32.to_bits();
        camscript::copy_name(&mut obj, 0x24, b"chase far");
        Self {
            pos: Vec3::ZERO,
            look: Vec3::NEG_Z * 5.0,
            mode: 2,
            roll: 0.0,
            fov: 1.65,
            near: 30.0,
            view_matrix: [
                [1.0, 0.0, 0.0, 0.0],
                [0.0, 1.0, 0.0, 0.0],
                [0.0, 0.0, 1.0, 0.0],
                [0.0, 0.0, 0.0, 1.0],
            ],
            basis: (Vec3::X, Vec3::Y, Vec3::NEG_Z),
            obj,
            trackers: std::array::from_fn(|_| Tracker::default()),
            prev_markers: [[0.0; 3]; 26],
            regions: Vec::new(),
            blocks: fallback_presets(),
            cml: None,
            stage_area: None,
            finish_area: None,
            blend_state: BlendState::default(),
            cut_fade: CutFade::default(),
            script_queue: Vec::new(),
            scene_actors: std::array::from_fn(|_| SceneActorSlot::default()),
            scene_cmds: Vec::new(),
            last_rider_count: 0,
            paths: Vec::new(),
            shake: Shake { i0: 0, i1: 0 },
            last_dir: LastDir { x: 0.0, y: 1.0 },
            collide_counter: 0,
            acc: 0.0,
            initialized: false,
            seen_respawns: 0,
            laps: Vec::new(),
            replay_mode: false,
            preset: 7,
            chase_rider: 0,
        }
    }
}

impl ExactCam {
    /// The view's position as `Game_UpdateCameras` 0x17f390 leaves it at the game object's +0xb0 (the slot's camera
    /// `Camera_GetFocusPoint` 0x173c18, +0x42c: game cm), which `Audio_GetRiderPos` 0x21c010 hands the sounds
    pub fn view_pos(&self) -> [f32; 3] {
        let w = |i: usize| self.obj.get(i / 4).map_or(0.0, |&v| f32::from_bits(v));
        [w(0x42c), w(0x430), w(0x434)]
    }

    /// Load named camera blocks from the course's / `COMMONOB.CML` / `SCRIPTS.CML` bundle (`Cml`).
    pub fn set_cml(&mut self, cml: Arc<tricky_data::intro::Cml>) {
        if self.cml.as_ref().is_some_and(|c| Arc::ptr_eq(c, &cml)) {
            return;
        }
        for name in ["chase board", "chase near", "chase far", "chase over", "chase reverse", "chase eyes", "replay cam", "replay start"] {
            if let Some(raw) = cml.raw_camera(name) {
                if let Some(blk) = CamBlock::parse(raw) {
                    self.blocks.insert(name.into(), blk);
                }
            }
        }
        self.regions = cml.raw_regions().into_iter().map(|f| f.into_iter().map(Region::parse).collect()).collect();
        self.cml = Some(cml);
    }

    /// Each rider's laps left (+0x114: 4 at Tokyo Megaplex's start, one fewer at each lap line, 0 on the other
    /// courses), in the order [`Self::update_riders`] takes the riders (row E11p)
    pub fn set_laps(&mut self, laps: Vec<u32>) {
        self.laps = laps;
    }

    /// Set the course's start stage (`Mdl_StageArea_Start`, area 1) and finish (`Mdl_StageArea_Finish`, area 2)
    /// transforms (game cm + quaternion) for `Cam_StageAreaToWorld` 0x1777d0.
    pub fn set_areas(&mut self, stage: Option<(Vec3, Quat)>, finish_area: Option<(Vec3, Quat)>) {
        self.stage_area = stage;
        self.finish_area = finish_area;
    }

    /// `CamScript_Start` 0x175de0: start a named director script on `ExactCam`'s camera object.
    pub fn start_script(&mut self, name: &str) {
        self.script_queue.clear();
        self.blend_state = BlendState::default();
        let mut env = ResetScriptEnv {
            rider_count: self.last_rider_count,
            scene_actors: &mut self.scene_actors,
            scene_cmds: &mut self.scene_cmds,
        };
        camscript::start(&mut self.obj, name.as_bytes(), true, &mut env);
    }

    /// Start a fallback queue of named director scripts (used when `!use_game_scenes`): starts the first present
    /// script via `CamScript_Start` 0x175de0 and queues the rest to run in order as each finishes.
    pub fn start_scripts(&mut self, names: &[&str]) {
        self.script_queue.clear();
        self.blend_state = BlendState::default();
        let present: Vec<&str> = names
            .iter()
            .copied()
            .filter(|n| self.cml.as_ref().is_some_and(|c| c.has(n)))
            .collect();
        let Some((&first, rest)) = present.split_first() else {
            return;
        };
        self.script_queue = rest.iter().rev().map(|s| (*s).to_string()).collect();
        let mut env = ResetScriptEnv {
            rider_count: self.last_rider_count,
            scene_actors: &mut self.scene_actors,
            scene_cmds: &mut self.scene_cmds,
        };
        camscript::start(&mut self.obj, first.as_bytes(), true, &mut env);
    }

    /// `CamScript_Stop` 0x175eb8: stop any running director script and path, clearing its scene and cutting back.
    pub fn stop_script(&mut self) {
        self.script_queue.clear();
        let mut env = ResetScriptEnv {
            rider_count: self.last_rider_count,
            scene_actors: &mut self.scene_actors,
            scene_cmds: &mut self.scene_cmds,
        };
        camscript::stop(&mut self.obj, true, &mut env);
    }

    /// `CamScript_IsRunning` 0x175e50: whether a director script is still running (false once it reaches a kind-7
    /// hold or finishes, unless more fallback scripts are queued).
    pub fn script_running(&self) -> bool {
        camscript::is_running(&self.obj) != 0 || !self.script_queue.is_empty()
    }

    /// Whether a director script or camera path currently owns the camera (including a kind-7 hold on a still shot).
    pub fn script_active(&self) -> bool {
        self.obj[0x34 / 4] != 0 || self.obj[0x1e4 / 4] != 0
    }

    /// Whether a camera scene (`cBxCamera + 0x210`, started by `CamScript_StartScene` 0x176850 and cleared by
    /// `CamScript_ResetActorAnims` 0x176f38) is currently driving the riders (row E11m).
    pub fn scene_active(&self) -> bool {
        self.obj[0x210 / 4] != 0
    }

    /// Drain queued scene actor commands (`PlaceRider`, `PlayClip`, `ResetRiderAnim`) emitted by
    /// `CamScript_StartScene` 0x176850, `RaceScene_UpdateCastClips` 0x177020, and `CamScript_ResetActorAnims` 0x176f38.
    pub fn take_scene_cmds(&mut self) -> Vec<SceneCmd> {
        std::mem::take(&mut self.scene_cmds)
    }

    /// `Cam_Shake` 0x177758 -> `Cam_SetShakeParams` 0x16e8f0: set shake duration `p3` (seconds, view `+0xb8`) and
    /// amplitude `p2 * view+0xcc` (cm, view `+0xc4`) on the currently active camera block (`obj + 0x24`, row E9s).
    pub fn set_shake(&mut self, p3: f32, p2: f32) {
        let raw = read_name_at(&self.obj, 0x24);
        let name = String::from_utf8_lossy(&raw).into_owned();
        if !self.blocks.contains_key(&name) {
            let blk = lookup_cam_block(&self.blocks, self.cml.as_deref(), &raw);
            self.blocks.insert(name.clone(), blk);
        }
        if let Some(blk) = self.blocks.get_mut(&name) {
            blk.pos.f_c4 = (F(p2) * F(blk.pos.f_cc)).0;
            blk.pos.f_b8 = p3;
        }
    }

    /// Current cut fade level (`obj + 0x44c`, from `Camera_UpdateCutFade` 0x174b38).
    pub fn cut_fade_level(&self) -> f32 {
        f32::from_bits(self.obj[0x44c / 4])
    }

    /// Whether `COMMONOB.CML` camera blocks have been loaded.
    pub fn has_cml(&self) -> bool {
        self.cml.is_some()
    }

    /// Look up a named camera block by name (from the cached `COMMONOB.CML` blocks or on-demand from `Cml`).
    pub fn block(&self, name: &str) -> Option<CamBlock> {
        if let Some(b) = self.blocks.get(name) {
            return Some(b.clone());
        }
        self.cml.as_ref()?.raw_camera(name).and_then(CamBlock::parse)
    }

    /// `Camera_CycleMode` 0x173e70 + `Camera_ApplyModeIndex` 0x173eb8: cycle `0..=3` (board, near, far, over) and cut.
    pub fn cycle(&mut self, step: i32) {
        self.mode = (self.mode as i32 + step).rem_euclid(MODE_PRESETS.len() as i32) as usize;
        self.obj[0] = self.mode as u32;
        self.obj[0x428 / 4] = MODE_PRESETS[self.mode].0;
        self.cut();
    }

    /// Set mode index `0..=3` directly (`Camera_SetModeIndex` 0x173eb0).
    pub fn set_mode_index(&mut self, idx: usize) {
        self.mode = idx.min(MODE_PRESETS.len() - 1);
        self.obj[0] = self.mode as u32;
        self.obj[0x428 / 4] = MODE_PRESETS[self.mode].0;
        self.cut();
    }

    /// `Camera_Cut` 0x177db0: snap to the wanted position/angles on the next tick.
    pub fn cut(&mut self) {
        self.obj[1] = 1;
        self.obj[2] = 0;
    }

    /// Whether the camera is in replay mode (`CAM_REPLAY` `0x337774`, row E11o).
    pub fn replay_mode(&self) -> bool {
        self.replay_mode
    }

    /// Replay chase camera focus rider index (`CHASE_RIDER` `0x337770`, row E11o).
    pub fn chase_rider(&self) -> u32 {
        self.chase_rider
    }

    /// `Camera_GetPreset` `0x1786c0`: chosen replay camera preset (`1..=8`, row E11o).
    pub fn preset(&self) -> u32 {
        self.preset
    }

    /// `Camera_SetReplayMode` `0x1785c0` (`on`, `rider`, `rider_count`): reset camera control; when `on`, focus
    /// `rider` (or `0` when past `rider_count`) and select preset `7` (row E11o).
    pub fn set_replay_mode(&mut self, on: bool, rider: u32, rider_count: usize) {
        self.replay_mode = on;
        self.stop_script();
        self.obj[0x1e4 / 4] = 0;
        self.obj[0x20 / 4] = 0;
        self.cut();
        self.chase_rider = 0;
        if !on {
            return;
        }
        let i = if (rider as usize) < rider_count { rider } else { 0 };
        self.chase_rider = i;
        self.select_preset(7);
    }

    /// `Camera_SelectPreset` `0x1786d0`: select preset `1..=8` (else `7`) as the main camera's mode, stop any
    /// running script, copy the preset's named camera (view + lens) into `"replay cam"`, and cut (row E11o).
    pub fn select_preset(&mut self, p: u32) {
        let p = if p.wrapping_sub(1) < 8 { p } else { 7 };
        self.preset = p;
        if p != self.obj[0x428 / 4] {
            self.obj[2] = 1;
            self.obj[1] = 1;
        }
        self.obj[0x428 / 4] = p;
        self.stop_script();
        let mut name = "replay start";
        for (id, n) in camera_ctl::PRESETS {
            if id == p {
                name = n;
            }
        }
        if let Some(blk) = self.block(name) {
            self.blocks.insert(camera_ctl::REPLAY_CAM.into(), blk);
        }
        self.cut();
    }

    /// `Camera_NextPreset` `0x178680`: cycle replay presets `1..=8`, skipping `3` (`chase eyes`, row E11o).
    pub fn next_preset(&mut self) {
        let mut p = self.preset.wrapping_add(1);
        if 8 < p as i32 {
            p = 1;
        }
        if p == 3 {
            p = 4;
        }
        self.select_preset(p);
    }

    /// `Camera_GetChaseParams` `0x178968`: read heading, pitch, distance, height ratio, and rider from `"replay cam"`
    /// (row E11o).
    pub fn chase_params(&self) -> camera_ctl::Chase {
        let b = self
            .block(camera_ctl::REPLAY_CAM)
            .unwrap_or_else(|| fallback_presets().remove(camera_ctl::REPLAY_CAM).unwrap());
        camera_ctl::Chase {
            heading: b.pos.f_dc,
            pitch: b.pos.f_100,
            distance: b.pos.f_cc,
            height: b.look.f20,
            rider: self.chase_rider,
        }
    }

    /// `Camera_SetChaseParams` `0x178a28`: clamp pitch (`±1`), distance (`200..=1200`), and height ratio
    /// (`>= 300 / dist`, `0.5..=1.9`) into `"replay cam"`, focus `c.rider`, and cut when asked (row E11o).
    pub fn set_chase_params(&mut self, c: camera_ctl::Chase, cut: bool) {
        let mut pitch = c.pitch;
        if 1.0 < pitch {
            pitch = 1.0;
        } else if pitch < -1.0 {
            pitch = -1.0;
        }
        let mut dist = c.distance;
        if dist < 200.0 {
            dist = 200.0;
        } else if 1200.0 < dist {
            dist = 1200.0;
        }
        let mut h = c.height;
        if (F(h) * F(dist)).0 < 300.0 {
            h = (F(300.0) / F(dist)).0;
        }
        if h < 0.5 {
            h = 0.5;
        } else if f32::from_bits(0x3ff3_3333) < h {
            h = f32::from_bits(0x3ff3_3333);
        }
        if !self.blocks.contains_key(camera_ctl::REPLAY_CAM) {
            let fallback = self
                .block(camera_ctl::REPLAY_CAM)
                .unwrap_or_else(|| fallback_presets().remove(camera_ctl::REPLAY_CAM).unwrap());
            self.blocks.insert(camera_ctl::REPLAY_CAM.into(), fallback);
        }
        if let Some(blk) = self.blocks.get_mut(camera_ctl::REPLAY_CAM) {
            blk.pos.f_cc = dist;
            blk.pos.f_dc = c.heading;
            blk.pos.f_100 = pitch;
            blk.look.f20 = h;
            blk.view_words[0xcc / 4] = dist.to_bits();
            blk.view_words[0xdc / 4] = c.heading.to_bits();
            blk.view_words[0x100 / 4] = pitch.to_bits();
            blk.lens_words[0x20 / 4] = h.to_bits();
        }
        self.chase_rider = c.rider;
        if cut {
            self.cut();
        }
    }

    /// `Camera_AdjustChase` `0x178be8`: adjust `"replay cam"` heading (`0/1`), pitch (`2/3`), focus rider (`4/5`),
    /// height ratio (`6/7`), or distance (`8/9`) (row E11o).
    pub fn adjust_chase(&mut self, step: f32, which: u32, rider_count: usize) {
        let s5 = F(step) * F(5.0);
        let s180 = F(step) * F(f32::from_bits(0x3bb6_0b61));
        let deg2 = F(step) * F(f32::from_bits(0x3d0e_fa35));
        let mut c = self.chase_params();
        match which {
            0 => c.heading = (F(c.heading) - deg2).0,
            1 => c.heading = (F(c.heading) + deg2).0,
            2 => c.pitch = (F(c.pitch) - deg2).0,
            3 => c.pitch = (F(c.pitch) + deg2).0,
            4 | 5 => {
                let n = rider_count.max(1) as i32;
                let mut i = c.rider as i32;
                if which == 4 {
                    i += 1;
                    if i >= n {
                        i = 0;
                    }
                } else {
                    i -= 1;
                    if i < 0 {
                        i = n - 1;
                    }
                }
                c.rider = i as u32;
                self.cut();
            }
            6 => c.height = (F(c.height) - s180).0,
            7 => c.height = (F(c.height) + s180).0,
            8 => c.distance = (F(c.distance) - s5).0,
            9 => c.distance = (F(c.distance) + s5).0,
            _ => {}
        }
        self.set_chase_params(c, false);
    }

    /// Name of the active chase camera (`COMMONOB.CML`).
    pub fn name(&self) -> &'static str {
        MODE_PRESETS[self.mode].1
    }

    /// Current Bevy camera rotation quaternion from `Game_UpdateCameras` 0x17f390 (`Mat3(right, up, -forward)`).
    pub fn rotation(&self) -> Quat {
        let (r, u, f) = self.basis;
        Quat::from_mat3(&Mat3::from_cols(r, u, -f)).normalize()
    }

    /// Update the camera following a single rider (convenience wrapper around [`ExactCam::update_riders`]).
    pub fn update(&mut self, world: &CollisionWorld, r: &Rider, dt: f32) -> (Vec3, Vec3) {
        self.update_riders(world, &[r], 0, dt)
    }

    /// Step the exact game camera for `dt` seconds with all race riders (`riders[focus]` in slot 0, others in slots
    /// `1..`, prev/next in slots `10`/`11`, by character in slots `14..26`, matching `Camera_SetFocusRider` 0x173c50).
    /// Returns `(pos, look)` in Bevy metres; `roll`, `fov`, `near`, `basis`, and `view_matrix` are updated on `self`.
    pub fn update_riders(&mut self, world: &CollisionWorld, riders: &[&Rider], focus: usize, dt: f32) -> (Vec3, Vec3) {
        let focus = if self.replay_mode {
            (self.chase_rider as usize).min(riders.len().saturating_sub(1))
        } else {
            focus
        };
        let Some(&focus_rider) = riders.get(focus) else {
            return (self.pos, self.look);
        };
        if !self.initialized || (!self.script_active() && focus_rider.respawns != self.seen_respawns) {
            self.seen_respawns = focus_rider.respawns;
            self.cut();
        }
        // Cut if focus rider jumped far away (e.g. teleport pad) while in chase cam
        if self.initialized && !self.script_active() {
            let dist = self.pos.distance(focus_rider.pos);
            if dist > 40.0 {
                self.cut();
            }
        }
        self.acc += dt;
        let mut ran = 0;
        while self.acc >= TICK * 0.999 && ran < 4 {
            self.acc -= TICK;
            self.step_tick(world, riders, focus);
            ran += 1;
        }
        if ran == 0 && (!self.initialized || self.obj[1] != 0) {
            self.step_tick(world, riders, focus);
        }
        (self.pos, self.look)
    }

    /// One 60 Hz tick of `cBxCamera::vf1` 0x177078 + `CamScript_Update` 0x175f50 / `_UpdatePath` 0x175cb0 +
    /// `Camera_ChaseIfIdle` 0x174c70 + `Game_UpdateCameras` 0x17f390.
    fn step_tick(&mut self, world: &CollisionWorld, riders: &[&Rider], focus: usize) {
        self.last_rider_count = riders.len();
        // 1. Build the 26-slot rider assignment (`Camera_SetFocusRider` 0x173c50)
        let mut slots: [Option<&Rider>; 26] = [None; 26];
        slots[0] = riders.get(focus).copied();
        let mut next = 1usize;
        for (i, &r) in riders.iter().enumerate() {
            if i != focus && next < 8 {
                slots[next] = Some(r);
                next += 1;
            }
            if i == focus {
                if i > 0 {
                    slots[10] = riders.get(i - 1).copied();
                }
                if i + 1 < riders.len() {
                    slots[11] = riders.get(i + 1).copied();
                }
            }
            // slots 14..26: by character index
            if let Some(ch) = crate::trickdata::RIDERS.iter().position(|d| std::ptr::eq(d, r.data)) {
                if ch < 12 {
                    slots[14 + ch] = Some(r);
                }
            }
        }

        // 2. `Camera_UpdateRiderTracks` 0x174010 -> `Camera_TrackRider` 0x173270 on each active rider slot (last frame's
        //    slots kept first, +0x828)
        self.prev_markers = std::array::from_fn(|i| self.trackers[i].marker);
        self.obj[0xea8 / 4] = 1;
        let cut_force = self.obj[1] as i64;
        for i in 0..riders.len().min(8) {
            let tr = slots[i].map(track_rider_of);
            camera::track_rider(&mut self.trackers[i], tr.as_ref(), cut_force);
        }
        // Slot 8 (+0x5e8): focus rider with its predicted landing point (+0x57c0)
        if let Some(r) = slots[0] {
            slots[8] = Some(r);
            self.trackers[8].marker = [r.land_point[0], r.land_point[1], r.land_point[2]];
        }
        for i in 10..26 {
            if let Some(r) = slots[i] {
                let tr = track_rider_of(r);
                self.trackers[i] = Tracker { speed: tr.f1b0, dir: [0.0; 3], marker: tr.v4ad0 };
            }
        }

        // 2b. At a cut (+0xea8 1, +0xeb0 clear) the region scan (row E11n)
        if self.obj[0xea8 / 4] == 1 && self.obj[0xeb0 / 4] == 0 {
            let now: [[f32; 3]; 26] = std::array::from_fn(|i| self.trackers[i].marker);
            let laps: [u32; 26] = std::array::from_fn(|i| {
                slots[i].and_then(|r| riders.iter().position(|x| std::ptr::eq(*x, r))).and_then(|k| self.laps.get(k).copied()).unwrap_or(0)
            });
            let started = scan_regions(&self.regions, &slots, &laps, &now, &self.prev_markers, self.stage_area, self.finish_area, &self.obj);
            for name in started {
                self.start_script(&name);
            }
        }

        // 3. `cBxCamera::vf1` 0x177078 clock (+0x10), scripted flag (+0x34), and script/path update
        let t = F(f32::from_bits(self.obj[0x10 / 4])) + F(TICK);
        let scripted = self.obj[0x34 / 4];
        self.obj[0x1c / 4] = 0;
        self.obj[0x10 / 4] = t.0.to_bits();

        // Build `Entry` and `LookEntry` arrays from the 26 slots
        let entries: Vec<Entry> = (0..26)
            .map(|i| Entry {
                rider: slots[i].map(target_rider_of),
                w4: self.trackers[i].speed,
                v8: self.trackers[i].dir,
                p14: self.trackers[i].marker,
            })
            .collect();
        let look_entries: Vec<LookEntry> = (0..26)
            .map(|i| LookEntry {
                rider: slots[i].map(look_rider_of),
                p14: self.trackers[i].marker,
            })
            .collect();
        let focus_bone = slots[0].map_or([[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]], |r| r.board_bone_frame());
        let table = shake_table();

        let mut env = HostScriptEnv {
            world,
            blocks: &mut self.blocks,
            cml: self.cml.as_deref(),
            stage_area: self.stage_area,
            finish_area: self.finish_area,
            riders,
            focus,
            entries: &entries,
            look_entries: &look_entries,
            focus_bone,
            shake: &mut self.shake,
            shake_table: &table,
            last_dir: &mut self.last_dir,
            collide_counter: &mut self.collide_counter,
            blend_state: &mut self.blend_state,
            cut_fade: &mut self.cut_fade,
            scene_actors: &mut self.scene_actors,
            scene_cmds: &mut self.scene_cmds,
            paths: &mut self.paths,
            pending_path: None,
            directors: Vec::new(),
        };
        camscript::update(&mut self.obj, &mut env);
        camscript::update_path(&mut self.obj, &mut env);
        // Fallback multi-script queue (used only when `!use_game_scenes`)
        if camscript::is_running(&self.obj) == 0 && !self.script_queue.is_empty() {
            if let Some(next_name) = self.script_queue.pop() {
                *env.blend_state = BlendState::default();
                camscript::start(&mut self.obj, next_name.as_bytes(), true, &mut env);
                camscript::update(&mut self.obj, &mut env);
                camscript::update_path(&mut self.obj, &mut env);
            }
        }
        // 3b. `RaceScene_UpdateCastClips` 0x177020 / `RaceScene_UpdateCastClip` 0x16daa8 (row E11m):
        //     sync cleared actor slots, hold placed actors at their scene spot, and advance clip lists when
        //     `AnimCtl_GetLayerPhase(0) >= 1.0`.
        if self.obj[0x210 / 4] == 0 {
            for s in env.scene_actors.iter_mut() {
                s.active = false;
                s.just_started = false;
            }
        } else {
            for k in 0..8 {
                if self.obj[(0x230 + k * 0x40) / 4] == 0 {
                    env.scene_actors[k].active = false;
                    env.scene_actors[k].just_started = false;
                    continue;
                }
                let slot = &mut env.scene_actors[k];
                if !slot.active {
                    continue;
                }
                if slot.hold {
                    env.scene_cmds.push(SceneCmd::PlaceRider {
                        rider: slot.rider,
                        pos: slot.place,
                        heading: slot.heading,
                    });
                }
                if slot.just_started {
                    slot.just_started = false;
                } else if !slot.keys.is_empty() {
                    let phase = riders
                        .get(slot.rider)
                        .and_then(|r| r.anim.as_ref())
                        .map_or(0.0, |a| a.layer_phase(0));
                    if 1.0 <= phase {
                        slot.clip_idx += 1;
                        if slot.clip_idx >= slot.keys.len() {
                            slot.clip_idx = 0;
                        }
                        self.obj[(0x220 + k * 0x40 + 0x08) / 4] = slot.clip_idx as u32;
                        let clip_key = slot.keys[slot.clip_idx];
                        slot.just_started = true;
                        env.scene_cmds.push(SceneCmd::PlayClip { rider: slot.rider, clip_key });
                    }
                }
            }
        }

        // 4. Unless a running script already wrote the camera this tick (`scripted != 0 && obj[0x1c/4] != 0`),
        //    update wipe-out blend (+0x20) and cut to the mode's chase camera if idle (`Camera_ChaseIfIdle` 0x174c70).
        if !(scripted != 0 && self.obj[0x1c / 4] != 0) {
            let mode = self.obj[0x428 / 4];
            if let Some(fr) = slots[0] {
                let motion = fr.motion;
                if mode != 1 && !self.replay_mode && fr.ctl != 0x12 {
                    let a = F(f32::from_bits(self.obj[0x20 / 4]));
                    if self.obj[0xeb4 / 4] == 0 && (motion == 5 || motion == 6) {
                        let n = a + F(f32::from_bits(0x3cee_eeef));
                        let v = if f32::from_bits(0x3f7a_e148) < n.0 { 0x3f7a_e148 } else { n.0.to_bits() };
                        self.obj[0x20 / 4] = v;
                    } else if 0.0 < a.0 {
                        let n = a - F(f32::from_bits(0x3b44_9ba6));
                        self.obj[0x20 / 4] = if n.0 < 0.0 { 0 } else { n.0.to_bits() };
                    }
                }
                if motion != 5 && motion != 6 {
                    self.obj[0xeb4 / 4] = 0;
                }
            }
            if self.obj[0x34 / 4] == 0 && self.obj[0x1e4 / 4] == 0 {
                let mut name = camera_ctl::REPLAY_CAM;
                if !self.replay_mode {
                    for (id, n) in camera_ctl::PRESETS {
                        if id == mode {
                            name = n;
                        }
                    }
                }
                let pick = match mode {
                    1..=6 => name,
                    8 => camera_ctl::REPLAY_CAM,
                    _ => "chase far",
                };
                if !self.replay_mode && matches!(mode, 2 | 4 | 5 | 6) {
                    self.mode = match mode {
                        2 => 0,
                        4 => 1,
                        5 => 2,
                        6 => 3,
                        _ => self.mode,
                    };
                    self.obj[0] = self.mode as u32;
                }
                env.cut_to_named(&mut self.obj, pick.as_bytes());
            }
        }

        // 5. `Game_UpdateCameras` 0x17f390: build exact 4×4 view matrix (+0xc0), pos (+0xb0), half-fov (+0x100)
        let entry = CamEntry {
            pos: [
                f32::from_bits(self.obj[0x42c / 4]),
                f32::from_bits(self.obj[0x430 / 4]),
                f32::from_bits(self.obj[0x434 / 4]),
            ],
            yaw: f32::from_bits(self.obj[0x438 / 4]),
            pitch: f32::from_bits(self.obj[0x43c / 4]),
            roll: f32::from_bits(self.obj[0x440 / 4]),
            fov: f32::from_bits(self.obj[0x444 / 4]),
            near: f32::from_bits(self.obj[0x448 / 4]),
            w20: 0,
        };
        let mut game_obj = [0u32; 0x2a0 / 4];
        game_obj[0x298 / 4] = 1;
        game_obj[0xa0 / 4] = 0;
        struct OneEntry(CamEntry);
        impl EntryEnv for OneEntry {
            fn entry(&mut self, _: u32) -> CamEntry {
                self.0
            }
        }
        camera_update::update_cameras(&mut game_obj, &mut OneEntry(entry));
        let mut vm = [[0.0f32; 4]; 4];
        for r in 0..4 {
            for c in 0..4 {
                vm[r][c] = f32::from_bits(game_obj[0xc0 / 4 + 4 * r + c]);
            }
        }
        self.view_matrix = vm;
        // Columns 0, 1, 2 of the transposed view matrix are game-space right (`side`), up (`back`), forward (`v`)
        let side = [vm[0][0], vm[1][0], vm[2][0]];
        let up = [vm[0][1], vm[1][1], vm[2][1]];
        let fwd = [vm[0][2], vm[1][2], vm[2][2]];
        let to_bevy = |v: [f32; 3]| Vec3::new(v[0], v[2], -v[1]);
        self.pos = to_bevy(entry.pos) * 0.01;
        let br = to_bevy(side).normalize_or(Vec3::X);
        let bu = to_bevy(up).normalize_or(Vec3::Y);
        let bf = to_bevy(fwd).normalize_or(Vec3::NEG_Z);
        self.basis = (br, bu, bf);
        self.look = self.pos + bf * 5.0;
        self.roll = entry.roll;
        self.fov = f32::from_bits(game_obj[0x100 / 4]) * 2.0;
        self.near = f32::from_bits(game_obj[0x104 / 4]);
        self.initialized = true;
    }
}

fn rider_orient(r: &Rider) -> orient::Orient {
    match r.att {
        Some((o, _)) => o,
        None => orient::placed_attitude(placed_heading(r.yaw), None),
    }
}

/// A camera region (CML kind 4): the fields `cBxCamera::vf1` 0x177078's scan and `CamRegion_IsInside` 0x171610 /
/// `CamRegion_CheckCondition` 0x171500 read from its body.
#[derive(Clone, Debug, Default)]
pub struct Region {
    /// +0x120, +0x12f, +0x13e: the scripts started on entering, leaving, and while inside
    pub names: [Vec<u8>; 3],
    /// +0x15c, +0x158, +0x160: the three triggers on (entering, leaving, inside)
    pub triggers: [bool; 3],
    /// +0x164: on in play (+0x168, on in the replay's camera, is not read: the app has no replay)
    pub on: bool,
    /// +0x16c: held while the rider has not crossed the line (+0x418 negative)
    pub x16c: bool,
    /// +0x170 (halfword): held while the rider's +0x114 is zero; +0x172: held while 0x11f488 says not ready
    pub x170: bool,
    pub x172: bool,
    pub p: RegionP,
    pub cond: CondP,
}

impl Region {
    pub fn parse(b: &[u8]) -> Self {
        let w = |o: usize| u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]);
        let f = |o: usize| f32::from_bits(w(o));
        let h = |o: usize| u16::from_le_bytes([b[o], b[o + 1]]);
        let name = |o: usize| b[o..o + 15].iter().copied().take_while(|c| *c != 0).collect::<Vec<u8>>();
        Region {
            names: [name(0x120), name(0x12f), name(0x13e)],
            triggers: [w(0x15c) != 0, w(0x158) != 0, w(0x160) != 0],
            on: w(0x164) != 0,
            x16c: w(0x16c) != 0,
            x170: h(0x170) != 0,
            x172: h(0x172) != 0,
            p: RegionP {
                pos: [f(0x3c), f(0x68), f(0x94)],
                f150: f(0x150),
                w154: w(0x154) as i32,
                w174: w(0x174) as i32,
                f178: f(0x178),
                f17c: f(0x17c),
                f180: f(0x180),
                w190: w(0x190) as i32,
            },
            cond: CondP { w184: w(0x184) as i32, w18c: w(0x18c) as i32, f188: f(0x188) },
        }
    }
}

/// `CamRegion_IsInside` 0x171610's calls out: the stage areas and `CamRegion_CheckCondition` 0x171500 on the
/// region's rider and entry
struct HostRegionEnv<'a> {
    stage_area: Option<(Vec3, Quat)>,
    finish_area: Option<(Vec3, Quat)>,
    cond: &'a CondP,
    rider: Option<CondRider>,
    p14: [f32; 3],
}

impl RegionEnv for HostRegionEnv<'_> {
    fn stage_area_to_world(&mut self, area: i32, v: [f32; 4]) -> StageOut {
        stage_area_to_world(self.stage_area, self.finish_area, area, v)
    }
    fn check_condition(&mut self) -> u64 {
        camera::region_check_condition(self.cond, self.rider.as_ref(), self.p14)
    }
}

/// `Boarder_State4PastHalf` 0x11f488 (`control::x1ec_or_half`): the trick held at its marker (+0x1ec above 0), or an
/// uber (+0x1e8 = 4) past half its clip (`AnimCtl_GetLayerPhase` 0x15fe70 on layer 0 ≥ 0.5)
fn state4_past_half(r: &Rider) -> bool {
    let tc = &r.trick_ctl;
    // the layer's phase from the rider's animation (0 with none attached, as the control tick's `layer_phase`)
    crate::control::x1ec_or_half(tc.hold_ticks as i32, tc.stage as i32, &mut || r.anim.as_ref().map_or(0.0, |a| a.layer_phase(0)))
}

/// The C string at byte `at` of the camera object
fn obj_name(obj: &[u32], at: usize) -> Vec<u8> {
    (at..).map(|k| (obj[k / 4] >> (8 * (k % 4))) as u8).take_while(|c| *c != 0).take(64).collect()
}

/// The region scan of `cBxCamera::vf1` 0x177078 (`camera_ctl::frame`'s): in each camera file, the first region that
/// is on and whose rider is not held back and whose trigger fires (`CamRegion_CheckTrigger` 0x171e28 on this
/// frame's markers and last frame's) starts its script (`CamScript_Start` 0x175de0 with 1): entering the one at
/// +0x120, leaving +0x12f, inside +0x13e unless a script runs (`CamScript_IsRunning` 0x175e50) or the camera's
/// script (+0x34) is already that one (+0x50). Returns the scripts to start, in order.
pub fn scan_regions(
    files: &[Vec<Region>], slots: &[Option<&Rider>; 26], laps: &[u32; 26], now: &[[f32; 3]; 26], prev: &[[f32; 3]; 26],
    stage_area: Option<(Vec3, Quat)>, finish_area: Option<(Vec3, Quat)>, obj: &[u32],
) -> Vec<String> {
    let mut out = Vec::new();
    for file in files {
        for reg in file {
            if !reg.on || !(0..26).contains(&reg.p.w154) {
                continue;
            }
            let rider = slots[reg.p.w154 as usize];
            let mut held = false;
            if let Some(r) = rider {
                if reg.x16c {
                    held = r.sc.rider_418 < 0;
                }
                if reg.x170 && laps[reg.p.w154 as usize] == 0 {
                    held = true;
                }
                if reg.x172 && !state4_past_half(r) {
                    held = true;
                }
            }
            if held {
                continue;
            }
            let inside = |pts: &[[f32; 3]; 26]| {
                let mut env = HostRegionEnv {
                    stage_area,
                    finish_area,
                    cond: &reg.cond,
                    rider: rider.map(|r| CondRider {
                        motion: r.motion as i32,
                        f57b8: (r.land_time - r.air_time).max(0.0),
                        v57c0: [r.land_point[0], r.land_point[1], r.land_point[2]],
                    }),
                    p14: pts[reg.p.w154 as usize],
                };
                camera::region_is_inside(&reg.p, pts, &mut env) != 0
            };
            // `CamRegion_CheckTrigger` 0x171e28: 0 entering, 1 leaving, 2 inside
            let fires = |kind: usize| match kind {
                0 => inside(now) && !inside(prev),
                1 => inside(prev) && !inside(now),
                _ => inside(now),
            };
            let name = |k: usize| String::from_utf8_lossy(&reg.names[k]).into_owned();
            if reg.triggers[0] && fires(0) {
                out.push(name(0));
                break;
            }
            if reg.triggers[1] && fires(1) {
                out.push(name(1));
                break;
            }
            if reg.triggers[2] && camscript::is_running(obj) == 0 && fires(2) {
                if obj[0x34 / 4] == 0 || obj_name(obj, 0x50) != reg.names[2] {
                    out.push(name(2));
                }
                break;
            }
        }
    }
    out
}

fn track_rider_of(r: &Rider) -> TrackRider {
    let o = rider_orient(r);
    TrackRider {
        w424: r.motion as i32,
        w428: r.ctl as i32,
        v150: ground_tick::game_dir(r.vel * 100.0),
        v180: o.fwd,
        f1b0: o.yaw,
        // `rider+0x4ad0` is `Boarder_UpdatePose`'s post-pivot frame position (hips), NOT pre-pivot `f0[3]` (feet).
        v4ad0: r.pivot_frame_pos(),
    }
}

fn target_rider_of(r: &Rider) -> TargetRider {
    let bb = r.board_bone_frame();
    let bone = [bb[3][0], bb[3][1], bb[3][2]];
    let body = r.body_root_pos();
    let v2d0 = if r.rail_grid { [r.rail_hit[0], r.rail_hit[1], r.rail_hit[2]] } else { bone };
    TargetRider {
        f130: if r.speed_timer > 0.0 { 1.0 } else { r.boost_lvl },
        flag40: r.data.goofy,
        v2d0,
        v4a90: bone,
        t4498: body,
    }
}

fn look_rider_of(r: &Rider) -> LookRider {
    let bb = r.board_bone_frame();
    let bone = [bb[3][0], bb[3][1], bb[3][2]];
    let body = r.body_root_pos();
    let v2d0 = if r.rail_grid { [r.rail_hit[0], r.rail_hit[1], r.rail_hit[2]] } else { bone };
    let n = ground_tick::game_dir(r.normal);
    LookRider {
        motion: r.motion as i32,
        f57b8: (r.land_time - r.air_time).max(0.0),
        v57d0: [r.land_vel[0], r.land_vel[1], r.land_vel[2]],
        v57e0: r.land_normal,
        w290: r.surface as i32,
        v2a0: [n[0], n[1], n[2]],
        v2d0,
        f464_60: r.stats.scale,
        v4a90: bone,
        t4498: body,
    }
}

/// `WorldEnv` for `Camera_CollideWorld` 0x16fe60 and `Camera_CollidePush` 0x16fb08 on `CollisionWorld` (`CourseGround`
/// when a disc course is loaded, else `wipeout::mesh_line`).
struct CamWorld<'a> {
    world: &'a CollisionWorld,
    lines: Vec<([f32; 4], [f32; 4], i32, f32)>,
}

impl<'a> CamWorld<'a> {
    fn new(world: &'a CollisionWorld) -> Self {
        Self { world, lines: Vec::new() }
    }
    fn cast(&self, line: Line, res: &mut RayRes) -> f32 {
        let &(a, b, mode, f12) = &self.lines[line.main as usize];
        match &self.world.course {
            Some(cg) => {
                let mut q = WorldLine::new(f12, a, b, mode as u32);
                let (t, h) = cg.ray_cast(&mut q, self.world.showoff, None, &|i| self.world.course_skips(i));
                if let Some(h) = h.filter(|_| 0.0 < t) {
                    res.hit = h.pos;
                    res.normal = h.normal;
                    return t;
                }
                -1.0
            }
            None => {
                let from = ground_tick::port_dir(a) * 0.01;
                let to = ground_tick::port_dir(b) * 0.01;
                if let Some((t, hit, normal)) = self.world.raycast_hit(from, to) {
                    let h = ground_tick::game_dir(hit * 100.0);
                    let n = ground_tick::game_dir(normal);
                    res.hit = [h[0], h[1], h[2], 1.0];
                    res.normal = [n[0], n[1], n[2], 0.0];
                    return t;
                }
                -1.0
            }
        }
    }
}

impl WorldEnv for CamWorld<'_> {
    fn line(&mut self, a: [f32; 4], b: [f32; 4], mode: i32, f12: f32) -> u32 {
        let id = self.lines.len() as u32;
        self.lines.push((a, b, mode, f12));
        id
    }
    fn ray_cast(&mut self, line: Line, res: &mut RayRes) -> f32 {
        self.cast(line, res)
    }
    /// `World_IsBlocked` 0x25c690: `World_RayCast` > 0, else `World_QueryInstances` > 0 on a solid camera-blocking
    /// object (`flags & 0x80 != 0`).
    fn is_blocked(&mut self, line: Line, res: &mut RayRes) -> bool {
        if 0.0 < self.cast(line, res) {
            return true;
        }
        let Some(cg) = &self.world.course else { return false };
        let &(a, b, mode, f12) = &self.lines[line.main as usize];
        let mut q = WorldLine::new(f12, a, b, mode as u32);
        let (t, h) = cg.query_instances(&mut q, self.world.showoff, &|i| self.world.course_skips(i));
        if let Some(h) = h.filter(|_| 0.0 < t) {
            if let Some(o) = h.object {
                if cg.object_flags(o) & 0x80 != 0 {
                    res.hit = h.pos;
                    res.normal = h.normal;
                    return true;
                }
            }
        }
        false
    }
    fn push(&mut self, k: f32, pos: &mut [f32; 3], target: [f32; 3]) {
        let mut inner = CamWorld::new(self.world);
        camera::collide_push(k, pos, target, &mut inner);
    }
}

/// `Cam_StageAreaToWorld` 0x1777d0: transform `v` (with `w = 1.0`) by the start stage (area 1) or finish (area 2)
/// instance matrix and return its X-row heading angle (`atan(y / x)` adjusted by ±π / ±π/2).
fn stage_area_to_world(
    stage: Option<(Vec3, Quat)>,
    finish: Option<(Vec3, Quat)>,
    area: i32,
    v: [f32; 4],
) -> StageOut {
    let inst = match area {
        1 => stage,
        2 => finish,
        _ => None,
    };
    let Some((loc, rot)) = inst else {
        return StageOut { ret: false, v, yaw: 0.0 };
    };
    let p = loc + rot * Vec3::new(v[0], v[1], v[2]);
    let rx = rot * Vec3::X;
    let (x, y) = (F(rx.x), F(rx.y));
    let angle = if x.ee() == 0.0 {
        if y.ee() == 0.0 {
            y.0
        } else if 0.0 <= y.ee() {
            f32::from_bits(0x3fc9_0fdb)
        } else {
            f32::from_bits(0xbfc9_0fdb)
        }
    } else {
        let mut a = F((y / x).0.atan());
        if x.ee() < 0.0 {
            let pi = F(f32::from_bits(0x4049_0fdb));
            a = if 0.0 < y.ee() { a + pi } else { a - pi };
        }
        a.0
    };
    StageOut { ret: true, v: [p.x, p.y, p.z, 1.0], yaw: angle }
}

struct DirectorData {
    steps: Vec<Step>,
    count: i32,
}

#[derive(Clone, Debug)]
struct PathData {
    keys: Vec<String>,
    count: i32,
    speed: f32,
}

fn parse_cstr(b: &[u8]) -> Vec<u8> {
    if b.len() >= 4 && u32::from_le_bytes([b[0], b[1], b[2], b[3]]) == 0xDEAD_C0ED {
        return Vec::new();
    }
    let end = b.iter().position(|&c| c == 0).unwrap_or(b.len());
    b[..end].to_vec()
}

fn parse_director(b: &[u8]) -> Option<DirectorData> {
    if b.len() < 0x374 {
        return None;
    }
    let u = |o: usize| u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]);
    let f = |o: usize| f32::from_bits(u(o));
    let count = (u(0x370) as i32).clamp(0, 20);
    let mut steps = Vec::with_capacity(count as usize);
    for i in 0..count as usize {
        let e = i * 0x2c;
        steps.push(Step {
            name: parse_cstr(&b[e..e + 16]),
            kind: u(e + 0x10),
            a: u(e + 0x14),
            b: f(e + 0x18),
            c: f(e + 0x1c),
            start: f(e + 0x20),
            end: f(e + 0x24),
            w28: u(e + 0x28),
        });
    }
    Some(DirectorData { steps, count })
}

fn parse_path(b: &[u8]) -> Option<PathData> {
    if b.len() < 0x134 {
        return None;
    }
    let u = |o: usize| u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]);
    let count = (u(0x12c) as i32).clamp(0, 20);
    let speed = f32::from_bits(u(0x130));
    let mut keys = Vec::with_capacity(count as usize);
    for i in 0..count as usize {
        let e = i * 15;
        let bytes = parse_cstr(&b[e..e + 15]);
        keys.push(String::from_utf8_lossy(&bytes).into_owned());
    }
    Some(PathData { keys, count, speed })
}

fn read_name_at(obj: &[u32], byte: usize) -> Vec<u8> {
    let mut v = Vec::new();
    for k in 0..0x10 {
        let b = (obj[(byte + k) / 4] >> (8 * ((byte + k) % 4))) as u8;
        if b == 0 {
            break;
        }
        v.push(b);
    }
    v
}

/// Minimal `ScriptEnv` used when `CamScript_Start` / `CamScript_Stop` are invoked outside `step_tick`;
/// forwards `CamScript_ResetActorAnims` 0x176f38 into `scene_cmds` and clears `scene_actors`.
struct ResetScriptEnv<'a> {
    rider_count: usize,
    scene_actors: &'a mut [SceneActorSlot; 8],
    scene_cmds: &'a mut Vec<SceneCmd>,
}

impl KeyEnv for ResetScriptEnv<'_> {
    fn key(&mut self, _: i32) -> Key {
        campath::missing_key()
    }
}

impl ScriptEnv for ResetScriptEnv<'_> {
    fn owner(&mut self, _: u32) -> Owner { Owner { count: 0, speed: 0.0 } }
    fn smooth(&mut self, _: &mut [u32]) {}
    fn cut_fade(&mut self, _: &mut [u32]) {}
    fn audio_cut(&mut self) {}
    fn find_owner(&mut self) -> u32 { 0 }
    fn first_position(&mut self, _: u32) -> [f32; 3] { [0.0; 3] }
    fn audio_stop(&mut self) {}
    fn entry_count(&mut self) -> i32 { self.rider_count as i32 }
    fn reset_rider_anim(&mut self, j: i32) {
        for s in self.scene_actors.iter_mut() {
            s.active = false;
            s.just_started = false;
        }
        if j >= 0 {
            self.scene_cmds.push(SceneCmd::ResetRiderAnim { rider: j as usize });
        }
    }
}

struct HostPosEnv<'a> {
    world: &'a CollisionWorld,
    stage_area: Option<(Vec3, Quat)>,
    finish_area: Option<(Vec3, Quat)>,
    focus_bone: [[f32; 4]; 4],
    collide_counter: &'a mut u32,
}

impl CamEnv for HostPosEnv<'_> {
    fn stage_area_to_world(&mut self, area: i32, v: [f32; 4]) -> StageOut {
        stage_area_to_world(self.stage_area, self.finish_area, area, v)
    }
    fn matrix(&mut self, _: i32) -> [[f32; 4]; 4] {
        self.focus_bone
    }
    fn collide_world(&mut self, radius: f32, pos: &mut [f32; 3], target: [f32; 3]) -> u64 {
        let mut w = CamWorld::new(self.world);
        camera::collide_world(radius, pos, target, self.collide_counter, &mut w) as u64
    }
}

struct HostLookEnv {
    focus_bone: [[f32; 4]; 4],
}

impl LookEnv for HostLookEnv {
    fn translation(&mut self, _: i32) -> [f32; 3] {
        [self.focus_bone[3][0], self.focus_bone[3][1], self.focus_bone[3][2]]
    }
}

struct HostSmoothEnv<'a> {
    world: &'a CollisionWorld,
}

impl SmoothEnv for HostSmoothEnv<'_> {
    fn collide_push(&mut self, k: f32, pos: &mut [f32; 3], target: [f32; 3]) {
        let mut w = CamWorld::new(self.world);
        camera::collide_push(k, pos, target, &mut w);
    }
}

/// Evaluate `CamCamera_EvalPosition` 0x16e900 into a 22-word wanted record (`obj + 0x484` or blend record).
#[allow(clippy::too_many_arguments)]
fn eval_pos_into_rec(
    pos_p: &mut CamP,
    rec: &mut [u32],
    flag: bool,
    world: &CollisionWorld,
    stage_area: Option<(Vec3, Quat)>,
    finish_area: Option<(Vec3, Quat)>,
    entries: &[Entry],
    focus_bone: [[f32; 4]; 4],
    shake: &mut Shake,
    shake_table: &[f32],
    collide_counter: &mut u32,
) -> (u32, f32) {
    let mut out = CamOut {
        pos: [f32::from_bits(rec[0]), f32::from_bits(rec[1]), f32::from_bits(rec[2])],
        v24: [f32::from_bits(rec[9]), f32::from_bits(rec[10]), f32::from_bits(rec[11])],
        w30: rec[12],
        w38: rec[14],
        w3c: rec[15],
        w40: rec[16],
        w44: rec[17],
        yaw: f32::from_bits(rec[19]),
        pitch: f32::from_bits(rec[20]),
    };
    let mut env = HostPosEnv { world, stage_area, finish_area, focus_bone, collide_counter };
    let res = camera::eval_position(pos_p, entries, &mut out, flag, &mut env, shake, shake_table);
    for k in 0..3 {
        rec[k] = out.pos[k].to_bits();
        rec[9 + k] = out.v24[k].to_bits();
    }
    rec[12] = out.w30;
    rec[14] = out.w38;
    rec[15] = out.w3c;
    rec[16] = out.w40;
    rec[17] = out.w44;
    rec[19] = out.yaw.to_bits();
    rec[20] = out.pitch.to_bits();
    (res.ret as u32, res.stage_yaw)
}

/// Evaluate `CamCamera_EvalLookAt` 0x1722e8 into a 22-word wanted record (`obj + 0x484` or blend record).
#[allow(clippy::too_many_arguments)]
fn eval_look_into_rec(
    look_p: &LookP,
    rec: &mut [u32],
    timer: &mut f32,
    eac: i64,
    t2: i64,
    extra: f32,
    look_entries: &[LookEntry],
    focus_bone: [[f32; 4]; 4],
    last_dir: &mut LastDir,
) {
    let mut view = LookView {
        pos: [f32::from_bits(rec[0]), f32::from_bits(rec[1]), f32::from_bits(rec[2])],
        yaw: f32::from_bits(rec[3]),
        pitch: f32::from_bits(rec[4]),
        roll: f32::from_bits(rec[5]),
        fov: f32::from_bits(rec[6]),
        f48: f32::from_bits(rec[18]),
    };
    let mut env = HostLookEnv { focus_bone };
    camera::eval_look_at(look_p, look_entries, &mut view, last_dir, timer, eac, t2, extra, &mut env);
    rec[3] = view.yaw.to_bits();
    rec[4] = view.pitch.to_bits();
    rec[5] = view.roll.to_bits();
    rec[6] = view.fov.to_bits();
    rec[18] = view.f48.to_bits();
}

fn lookup_cam_block(
    blocks: &HashMap<String, CamBlock>,
    cml: Option<&tricky_data::intro::Cml>,
    name: &[u8],
) -> CamBlock {
    let s = String::from_utf8_lossy(name);
    let key = s.trim_end_matches('\0');
    if let Some(b) = blocks.get(key) {
        return b.clone();
    }
    if let Some(b) = cml.and_then(|c| c.raw_camera(key)).and_then(CamBlock::parse) {
        return b;
    }
    blocks
        .get("chase far")
        .cloned()
        .unwrap_or_else(|| fallback_presets().remove("chase far").unwrap())
}

struct HostCutEnv<'a> {
    world: &'a CollisionWorld,
    blocks: &'a mut HashMap<String, CamBlock>,
    cml: Option<&'a tricky_data::intro::Cml>,
    stage_area: Option<(Vec3, Quat)>,
    finish_area: Option<(Vec3, Quat)>,
    entries: &'a [Entry],
    look_entries: &'a [LookEntry],
    focus_bone: [[f32; 4]; 4],
    shake: &'a mut Shake,
    shake_table: &'a [f32],
    last_dir: &'a mut LastDir,
    collide_counter: &'a mut u32,
    cut_fade: &'a mut CutFade,
    opened: Vec<Option<(String, CamBlock)>>,
    active_cls: u32,
    last_stage_yaw: f32,
}

impl KeyEnv for HostCutEnv<'_> {
    fn key(&mut self, _: i32) -> Key {
        campath::missing_key()
    }
}

impl ScriptEnv for HostCutEnv<'_> {
    fn owner(&mut self, _: u32) -> Owner { Owner { count: 0, speed: 0.0 } }
    fn smooth(&mut self, obj: &mut [u32]) {
        let mut env = HostSmoothEnv { world: self.world };
        camera::smooth_output(obj, &mut env);
    }
    fn cut_fade(&mut self, obj: &mut [u32]) {
        let level = campath::update_cut_fade(self.cut_fade);
        obj[0x44c / 4] = level.to_bits();
    }
    fn audio_cut(&mut self) {}
    fn find_owner(&mut self) -> u32 { 0 }
    fn first_position(&mut self, _: u32) -> [f32; 3] { [0.0; 3] }
    fn audio_stop(&mut self) {}
    fn entry_count(&mut self) -> i32 { 0 }
    fn reset_rider_anim(&mut self, _: i32) {}
}

impl CutEnv for HostCutEnv<'_> {
    fn class_open(&mut self, name: &[u8]) -> u32 {
        let key = String::from_utf8_lossy(name).trim_end_matches('\0').to_string();
        let blk = lookup_cam_block(self.blocks, self.cml, name);
        let id = (self.opened.len() + 1) as u32;
        self.opened.push(Some((key, blk)));
        self.active_cls = id;
        id
    }
    fn class_close(&mut self, cls: u32) {
        if let Some(slot) = self.opened.get_mut(cls.saturating_sub(1) as usize) {
            *slot = None;
        }
    }
    fn class_word_170(&mut self, cls: u32) -> u32 {
        self.opened
            .get(cls.saturating_sub(1) as usize)
            .and_then(|o| o.as_ref())
            .map_or(0, |(_, b)| b.w170)
    }
    fn class_f168(&mut self, cls: u32) -> f32 {
        self.opened
            .get(cls.saturating_sub(1) as usize)
            .and_then(|o| o.as_ref())
            .map_or(30.0, |(_, b)| b.f168)
    }

    fn eval_pos(&mut self, obj: &mut [u32], flag: u32) -> u32 {
        let Some((key, blk)) = self.opened.get_mut(self.active_cls.saturating_sub(1) as usize).and_then(|o| o.as_mut()) else {
            return 0;
        };
        let (ret, stage_yaw) = eval_pos_into_rec(
            &mut blk.pos,
            &mut obj[0x484 / 4..0x484 / 4 + 22],
            flag != 0,
            self.world,
            self.stage_area,
            self.finish_area,
            self.entries,
            self.focus_bone,
            self.shake,
            self.shake_table,
            self.collide_counter,
        );
        if let Some(live) = self.blocks.get_mut(key) {
            live.pos.f_b8 = blk.pos.f_b8;
        }
        self.last_stage_yaw = stage_yaw;
        ret
    }

    fn eval_ang(&mut self, obj: &mut [u32], _flag: u32, eac: u32, t2: u32) {
        let Some((_, blk)) = self.opened.get(self.active_cls.saturating_sub(1) as usize).and_then(|o| o.as_ref()) else {
            return;
        };
        let mut timer = f32::from_bits(obj[0x10 / 4]);
        eval_look_into_rec(
            &blk.look,
            &mut obj[0x484 / 4..0x484 / 4 + 22],
            &mut timer,
            eac as i64,
            t2 as i64,
            self.last_stage_yaw,
            self.look_entries,
            self.focus_bone,
            self.last_dir,
        );
        obj[0x10 / 4] = timer.to_bits();
    }
}

struct HostScriptEnv<'a> {
    world: &'a CollisionWorld,
    blocks: &'a mut HashMap<String, CamBlock>,
    cml: Option<&'a tricky_data::intro::Cml>,
    stage_area: Option<(Vec3, Quat)>,
    finish_area: Option<(Vec3, Quat)>,
    riders: &'a [&'a Rider],
    focus: usize,
    entries: &'a [Entry],
    look_entries: &'a [LookEntry],
    focus_bone: [[f32; 4]; 4],
    shake: &'a mut Shake,
    shake_table: &'a [f32],
    last_dir: &'a mut LastDir,
    collide_counter: &'a mut u32,
    blend_state: &'a mut BlendState,
    cut_fade: &'a mut CutFade,
    scene_actors: &'a mut [SceneActorSlot; 8],
    scene_cmds: &'a mut Vec<SceneCmd>,
    paths: &'a mut Vec<PathData>,
    pending_path: Option<PathData>,
    directors: Vec<Option<DirectorData>>,
}

impl HostScriptEnv<'_> {
    fn cut_to_named(&mut self, obj: &mut [u32], name: &[u8]) {
        let mut cut_env = HostCutEnv {
            world: self.world,
            blocks: self.blocks,
            cml: self.cml,
            stage_area: self.stage_area,
            finish_area: self.finish_area,
            entries: self.entries,
            look_entries: self.look_entries,
            focus_bone: self.focus_bone,
            shake: self.shake,
            shake_table: self.shake_table,
            last_dir: self.last_dir,
            collide_counter: self.collide_counter,
            cut_fade: self.cut_fade,
            opened: Vec::new(),
            active_cls: 0,
            last_stage_yaw: 0.0,
        };
        camscript::cut_to(obj, name, &mut cut_env);
    }

    fn eval_key_camera(&mut self, name: &str) -> Key {
        let mut blk = lookup_cam_block(self.blocks, self.cml, name.as_bytes());
        let mut rec = [0u32; 22];
        rec[6] = 1.65f32.to_bits();
        let (_, stage_yaw) = eval_pos_into_rec(
            &mut blk.pos,
            &mut rec,
            true,
            self.world,
            self.stage_area,
            self.finish_area,
            self.entries,
            self.focus_bone,
            self.shake,
            self.shake_table,
            self.collide_counter,
        );
        let mut timer = 500.0f32;
        eval_look_into_rec(
            &blk.look,
            &mut rec,
            &mut timer,
            0,
            0,
            stage_yaw,
            self.look_entries,
            self.focus_bone,
            self.last_dir,
        );
        let f = f32::from_bits;
        Key {
            pos: [f(rec[0]), f(rec[1]), f(rec[2])],
            ang: [f(rec[3]), f(rec[4]), f(rec[5])],
            w: f(rec[6]),
        }
    }
}

impl KeyEnv for HostScriptEnv<'_> {
    fn key(&mut self, i: i32) -> Key {
        let name = self
            .paths
            .last()
            .and_then(|p| p.keys.get(i as usize))
            .cloned();
        match name {
            Some(n) => self.eval_key_camera(&n),
            None => campath::missing_key(),
        }
    }
}

impl ScriptEnv for HostScriptEnv<'_> {
    fn owner(&mut self, ptr: u32) -> Owner {
        self.paths
            .get(ptr.saturating_sub(1) as usize)
            .map_or(Owner { count: 0, speed: 0.0 }, |p| Owner { count: p.count, speed: p.speed })
    }
    fn smooth(&mut self, obj: &mut [u32]) {
        let mut env = HostSmoothEnv { world: self.world };
        camera::smooth_output(obj, &mut env);
    }
    fn cut_fade(&mut self, obj: &mut [u32]) {
        let level = campath::update_cut_fade(self.cut_fade);
        obj[0x44c / 4] = level.to_bits();
    }
    fn audio_cut(&mut self) {}
    fn find_owner(&mut self) -> u32 {
        let Some(pd) = self.pending_path.take() else { return 0 };
        self.paths.push(pd);
        self.paths.len() as u32
    }
    fn first_position(&mut self, owner: u32) -> [f32; 3] {
        let name = self
            .paths
            .get(owner.saturating_sub(1) as usize)
            .and_then(|p| p.keys.first())
            .cloned();
        match name {
            Some(n) => self.eval_key_camera(&n).pos,
            None => [0.0; 3],
        }
    }
    fn audio_stop(&mut self) {}
    fn entry_count(&mut self) -> i32 { self.riders.len() as i32 }
    fn reset_rider_anim(&mut self, j: i32) {
        for s in self.scene_actors.iter_mut() {
            s.active = false;
            s.just_started = false;
        }
        if j >= 0 {
            self.scene_cmds.push(SceneCmd::ResetRiderAnim { rider: j as usize });
        }
    }
}

/// `RiderEnv` bridge for `IsRiderAnimDone` 0x16db88 on actor slot 0 (`cBxCamera + 0x220`).
struct HostRiderEnv<'a> {
    riders: &'a [&'a Rider],
    slot_active: bool,
    just_started: bool,
}

impl RiderEnv for HostRiderEnv<'_> {
    fn rider(&mut self, i: u32) -> u32 {
        if !self.slot_active || (i as usize) >= self.riders.len() {
            0
        } else {
            i + 1
        }
    }
    fn anim_progress(&mut self, rider: u32) -> f32 {
        if self.just_started {
            return 0.0;
        }
        self.riders
            .get(rider.saturating_sub(1) as usize)
            .and_then(|r| r.anim.as_ref())
            .map_or(1.0, |a| a.layer_phase(0))
    }
}

/// `SceneEnv` bridge for `CamScript_StartScene` 0x176850 (`Race_FindPlayerRiders` 0x176720,
/// `CamScene_GetActorPosition` 0x172100, `Cam_StageAreaToWorld` 0x1777d0, `RaceScene_StartCastClip` 0x16da10).
struct HostSceneEnv<'a> {
    cml: Option<&'a tricky_data::intro::Cml>,
    raw_scene: Option<&'a [u8]>,
    stage_area: Option<(Vec3, Quat)>,
    finish_area: Option<(Vec3, Quat)>,
    riders: &'a [&'a Rider],
    focus: usize,
    scene_actors: &'a mut [SceneActorSlot; 8],
    scene_cmds: &'a mut Vec<SceneCmd>,
    pending_keys: Vec<i32>,
}

impl HostSceneEnv<'_> {
    fn raw_word(&self, i: usize, off: usize) -> u32 {
        let Some(d) = self.raw_scene else { return 0xDEAD_C0ED };
        let o = i * 0x30 + off;
        d.get(o..o + 4).map_or(0xDEAD_C0ED, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn raw_anim_name(&self, i: usize) -> String {
        let Some(d) = self.raw_scene else { return String::new() };
        if self.raw_word(i, 0) == 0xDEAD_C0ED {
            return String::new();
        }
        let b = d.get(i * 0x30..i * 0x30 + 16).unwrap_or(&[]);
        let end = b.iter().position(|&c| c == 0).unwrap_or(b.len());
        String::from_utf8_lossy(&b[..end]).into_owned()
    }
}

impl KeyEnv for HostSceneEnv<'_> {
    fn key(&mut self, _: i32) -> Key { campath::missing_key() }
}

impl ScriptEnv for HostSceneEnv<'_> {
    fn owner(&mut self, _: u32) -> Owner { Owner { count: 0, speed: 0.0 } }
    fn smooth(&mut self, _: &mut [u32]) {}
    fn cut_fade(&mut self, _: &mut [u32]) {}
    fn audio_cut(&mut self) {}
    fn find_owner(&mut self) -> u32 { 0 }
    fn first_position(&mut self, _: u32) -> [f32; 3] { [0.0; 3] }
    fn audio_stop(&mut self) {}
    fn entry_count(&mut self) -> i32 { self.riders.len() as i32 }
    fn reset_rider_anim(&mut self, j: i32) {
        for s in self.scene_actors.iter_mut() {
            s.active = false;
            s.just_started = false;
        }
        if j >= 0 {
            self.scene_cmds.push(SceneCmd::ResetRiderAnim { rider: j as usize });
        }
    }
}

impl SceneEnv for HostSceneEnv<'_> {
    fn scene_open(&mut self, _step: u32) -> [u32; 2] {
        if self.raw_scene.is_some() { [0, 1] } else { [0, 0] }
    }
    fn scene_rec(&mut self, ptr: u32, i: usize) -> SceneRec {
        if ptr == 0 || i >= 8 {
            return SceneRec::default();
        }
        let w = |off: usize| self.raw_word(i, off);
        let f = |off: usize| {
            let v = w(off);
            if v == 0xDEAD_C0ED { 0 } else { v }
        };
        let in_use_w = w(0x10);
        let in_use = u32::from(in_use_w != 0 && in_use_w != 0xDEAD_C0ED);
        SceneRec {
            in_use,
            kind: w(0x14),
            place: u32::from(w(0x18) == 1),
            from_scene: match w(0x1c) { a @ (1 | 2) => a, _ => 0 },
            pos: [f(0x20), f(0x24), f(0x28)],
            heading: f(0x2c),
        }
    }
    fn rider_count(&mut self) -> i32 { self.riders.len() as i32 }
    fn rider_slot(&mut self, j: i32) -> u32 {
        // `rider+0x38` owner slot: 0 = player 0, 1 = player 1, 0xffffffff = AI (`Race_FindPlayerRiders` 0x176720)
        if j >= 0 && (j as usize) == self.focus { 0 } else { u32::MAX }
    }
    fn rider_char(&mut self, j: i32) -> u32 {
        self.riders
            .get(j as usize)
            .and_then(|r| crate::trickdata::RIDERS.iter().position(|d| std::ptr::eq(d, r.data)))
            .map_or(0, |ch| ch as u32)
    }
    fn actor_name(&mut self, ch: u32) -> u32 {
        if (ch as usize) < crate::scenehost::SCOPE_NAMES.len() { ch + 1 } else { 0 }
    }
    fn actor_init(&mut self, name: u32, _ptr: u32, i: usize) -> ActorLocal {
        let anim_name = self.raw_anim_name(i);
        let scope = (name != 0).then(|| crate::scenehost::SCOPE_NAMES[(name - 1) as usize]);
        self.pending_keys = if anim_name.is_empty() {
            Vec::new()
        } else {
            self.cml.map_or_else(Vec::new, |c| c.anim_keys(&anim_name, scope))
        };
        ActorLocal::default()
    }
    fn actor_close(&mut self) {}
    /// `CamScene_GetActorPosition` 0x172100 -> `Cam_StageAreaToWorld` 0x1777d0
    fn scene_point(&mut self, i: i32) -> ScenePoint {
        let idx = i.max(0) as usize;
        let area = match self.raw_word(idx, 0x1c) { a @ (1 | 2) => a, _ => 0 };
        let f = |off: usize| {
            let v = self.raw_word(idx, off);
            if v == 0xDEAD_C0ED { 0.0 } else { f32::from_bits(v) }
        };
        let o = stage_area_to_world(self.stage_area, self.finish_area, area as i32, [f(0x20), f(0x24), f(0x28), 1.0]);
        if o.ret {
            ScenePoint {
                ok: true,
                vec: [o.v[0].to_bits(), o.v[1].to_bits(), o.v[2].to_bits(), 1.0f32.to_bits()],
                out: o.yaw,
            }
        } else {
            ScenePoint { ok: false, vec: [0; 4], out: 0.0 }
        }
    }
    fn place_rider(&mut self, j: i32, pos: [u32; 4], _zero: [u32; 4], heading: f32) {
        if j >= 0 {
            self.scene_cmds.push(SceneCmd::PlaceRider {
                rider: j as usize,
                pos: [f32::from_bits(pos[0]), f32::from_bits(pos[1]), f32::from_bits(pos[2])],
                heading,
            });
        }
    }
    /// `RaceScene_StartCastClip` 0x16da10 -> `RaceScene_PlayCastClip` 0x169be8
    fn start_anim(&mut self, slot: usize, j: i32, placed: u32, pos: [u32; 4], heading: f32) {
        if slot >= 8 || j < 0 {
            return;
        }
        let keys = std::mem::take(&mut self.pending_keys);
        let first_key = keys.first().copied();
        self.scene_actors[slot] = SceneActorSlot {
            keys,
            clip_idx: 0,
            rider: j as usize,
            active: true,
            hold: placed != 0,
            place: [f32::from_bits(pos[0]), f32::from_bits(pos[1]), f32::from_bits(pos[2])],
            heading,
            just_started: first_key.is_some(),
        };
        if let Some(clip_key) = first_key {
            self.scene_cmds.push(SceneCmd::PlayClip { rider: j as usize, clip_key });
        }
    }
}

struct HostLinearBlendEnv<'a> {
    world: &'a CollisionWorld,
    stage_area: Option<(Vec3, Quat)>,
    finish_area: Option<(Vec3, Quat)>,
    entries: &'a [Entry],
    look_entries: &'a [LookEntry],
    focus_bone: [[f32; 4]; 4],
    shake: &'a mut Shake,
    shake_table: &'a [f32],
    last_dir: &'a mut LastDir,
    collide_counter: &'a mut u32,
    cut_fade: &'a mut CutFade,
    cams: [CamBlock; 2],
}

impl BlendEnv for HostLinearBlendEnv<'_> {
    fn build(&mut self, _slot: u32, _arg: u32) {}
    fn eval(&mut self, slot: u32, rec: &mut [u32; 22], obj: &[u32], flag: u32, out: &mut f32) {
        let blk = &mut self.cams[slot as usize & 1];
        let (_, stage_yaw) = eval_pos_into_rec(
            &mut blk.pos,
            rec,
            flag != 0,
            self.world,
            self.stage_area,
            self.finish_area,
            self.entries,
            self.focus_bone,
            self.shake,
            self.shake_table,
            self.collide_counter,
        );
        *out = stage_yaw;
        let mode = obj[0x428 / 4] as i32;
        let t2 = (mode < 7 && mode >= 2) as i64;
        let mut timer = f32::from_bits(obj[0x10 / 4]);
        eval_look_into_rec(
            &blk.look,
            rec,
            &mut timer,
            obj[0xeac / 4] as i64,
            t2,
            stage_yaw,
            self.look_entries,
            self.focus_bone,
            self.last_dir,
        );
    }
    fn smooth(&mut self, obj: &mut [u32]) {
        let mut env = HostSmoothEnv { world: self.world };
        camera::smooth_output(obj, &mut env);
    }
    fn hand_over(&mut self, slot: u32, obj: &mut [u32]) {
        let f168 = self.cams[slot as usize & 1].f168;
        obj[0x448 / 4] = f168.to_bits();
        let level = campath::update_cut_fade(self.cut_fade);
        obj[0x44c / 4] = level.to_bits();
    }
    fn done(&mut self, _slot: u32) {}
}

struct HostOrbitBlendEnv<'a> {
    world: &'a CollisionWorld,
    stage_area: Option<(Vec3, Quat)>,
    finish_area: Option<(Vec3, Quat)>,
    entries: &'a [Entry],
    look_entries: &'a [LookEntry],
    focus_bone: [[f32; 4]; 4],
    shake: &'a mut Shake,
    shake_table: &'a [f32],
    last_dir: &'a mut LastDir,
    collide_counter: &'a mut u32,
    cut_fade: &'a mut CutFade,
    cams: [CamBlock; 2],
    stage_yaw: f32,
}

impl OrbitEnv for HostOrbitBlendEnv<'_> {
    fn build(&mut self, _slot: u32, _arg: u32) {}
    fn position(&mut self, c: &[u32; 71], rec: &mut [u32], flag: u32) {
        let mut pos_p = CamBlock::parse_pos_words(c);
        let (_, stage_yaw) = eval_pos_into_rec(
            &mut pos_p,
            rec,
            flag != 0,
            self.world,
            self.stage_area,
            self.finish_area,
            self.entries,
            self.focus_bone,
            self.shake,
            self.shake_table,
            self.collide_counter,
        );
        self.stage_yaw = stage_yaw;
    }
    fn look_at(&mut self, slot: u32, lc: &[u32; 17], rec: &mut [u32], _flag: u32, _f12: f32) {
        let look_p = if slot == 1 { self.cams[1].look.clone() } else { CamBlock::parse_look_words(lc) };
        let mut timer = 500.0f32;
        eval_look_into_rec(
            &look_p,
            rec,
            &mut timer,
            0,
            0,
            self.stage_yaw,
            self.look_entries,
            self.focus_bone,
            self.last_dir,
        );
    }
    fn smooth(&mut self, obj: &mut [u32]) {
        let mut env = HostSmoothEnv { world: self.world };
        camera::smooth_output(obj, &mut env);
    }
    fn hand_over(&mut self, slot: u32, obj: &mut [u32]) {
        let f168 = self.cams[slot as usize & 1].f168;
        obj[0x448 / 4] = f168.to_bits();
        let level = campath::update_cut_fade(self.cut_fade);
        obj[0x44c / 4] = level.to_bits();
    }
    fn done(&mut self, _slot: u32) {}
}

struct HostBlendCalls<'a, 'b> {
    env: &'a mut HostScriptEnv<'b>,
    obj: &'a mut [u32],
    from: CamBlock,
    to: CamBlock,
    to_name: Vec<u8>,
}

impl BlendCalls for HostBlendCalls<'_, '_> {
    fn linear(&mut self, t: f32) -> u64 {
        let mut b = HostLinearBlendEnv {
            world: self.env.world,
            stage_area: self.env.stage_area,
            finish_area: self.env.finish_area,
            entries: self.env.entries,
            look_entries: self.env.look_entries,
            focus_bone: self.env.focus_bone,
            shake: self.env.shake,
            shake_table: self.env.shake_table,
            last_dir: self.env.last_dir,
            collide_counter: self.env.collide_counter,
            cut_fade: self.env.cut_fade,
            cams: [self.from.clone(), self.to.clone()],
        };
        campath::blend_linear(self.env.blend_state, self.obj, t, 0, 1, &mut b) as u64
    }
    fn orbit(&mut self, t: f32, flip: u32) -> u64 {
        let mut c = [0u32; 71];
        let mut lc = [0u32; 17];
        let mut o = HostOrbitBlendEnv {
            world: self.env.world,
            stage_area: self.env.stage_area,
            finish_area: self.env.finish_area,
            entries: self.env.entries,
            look_entries: self.env.look_entries,
            focus_bone: self.env.focus_bone,
            shake: self.env.shake,
            shake_table: self.env.shake_table,
            last_dir: self.env.last_dir,
            collide_counter: self.env.collide_counter,
            cut_fade: self.env.cut_fade,
            cams: [self.from.clone(), self.to.clone()],
            stage_yaw: 0.0,
        };
        campath::blend_orbit(
            self.obj,
            t,
            flip != 0,
            &self.from.view_words,
            &self.to.view_words,
            &mut c,
            &self.from.lens_words,
            &mut lc,
            [0, 1],
            &mut o,
        ) as u64
    }
    fn copy_name(&mut self) {
        camscript::copy_name(self.obj, 0x24, &self.to_name);
    }
}

impl UpdateEnv for HostScriptEnv<'_> {
    fn director_open(&mut self, name: &[u8]) -> u32 {
        let s = String::from_utf8_lossy(name);
        let key = s.trim_end_matches('\0');
        let Some(raw) = self.cml.and_then(|c| c.raw_director(key)) else {
            return 0;
        };
        let Some(d) = parse_director(raw) else {
            return 0;
        };
        self.directors.push(Some(d));
        self.directors.len() as u32
    }
    fn director_close(&mut self, dp: u32) {
        if let Some(slot) = self.directors.get_mut(dp.saturating_sub(1) as usize) {
            *slot = None;
        }
    }
    fn step(&mut self, dp: u32, i: i32) -> Step {
        self.directors
            .get(dp.saturating_sub(1) as usize)
            .and_then(|o| o.as_ref())
            .and_then(|d| d.steps.get(i as usize))
            .cloned()
            .unwrap_or_default()
    }
    fn count(&mut self, dp: u32) -> i32 {
        self.directors
            .get(dp.saturating_sub(1) as usize)
            .and_then(|o| o.as_ref())
            .map_or(0, |d| d.count)
    }
    fn wait(&mut self) -> u32 { 1 }
    fn rand(&mut self) -> u32 { crate::rand::rand_fx() }
    fn cut_to_current(&mut self, obj: &mut [u32]) {
        let name = read_name_at(obj, 0x24);
        self.cut_to_named(obj, &name);
    }
    fn cut_to_step(&mut self, obj: &mut [u32], dp: u32, i: i32) {
        let st = self.step(dp, i);
        self.cut_to_named(obj, &st.name);
    }
    fn blend(&mut self, obj: &mut [u32], dp: u32, i: i32, mode: u32, orbit: u32, flip: u32, start: f32, now: f32, end: f32) -> u32 {
        let from_name = read_name_at(obj, 0x24);
        let to_name = self.step(dp, i).name;
        let from = lookup_cam_block(self.blocks, self.cml, &from_name);
        let to = lookup_cam_block(self.blocks, self.cml, &to_name);
        let mut calls = HostBlendCalls { env: self, obj, from, to, to_name };
        campath::script_blend(start, now, end, mode as i32, orbit != 0, flip, &mut calls) as u32
    }
    fn start_path_step(&mut self, obj: &mut [u32], dp: u32, i: i32, mode: u32, speed: f32) {
        let st = self.step(dp, i);
        let s = String::from_utf8_lossy(&st.name);
        self.pending_path = self.cml.and_then(|c| c.raw_path(s.trim_end_matches('\0'))).and_then(parse_path);
        camscript::start_path(obj, speed, mode as i32, self);
    }
    /// `Camera_SetMode` 0x1776d0
    fn set_mode(&mut self, obj: &mut [u32], mode: u32) {
        if mode != obj[0x428 / 4] {
            obj[2] = 1;
            obj[1] = 1;
        }
        obj[0x428 / 4] = mode;
    }
    /// `CamScript_StartScene` 0x176850 (row E11m)
    fn start_scene(&mut self, obj: &mut [u32], dp: u32, i: i32) {
        let st = self.step(dp, i);
        let s = String::from_utf8_lossy(&st.name);
        let raw_scene = self.cml.and_then(|c| c.raw_scene(s.trim_end_matches('\0')));
        let mut senv = HostSceneEnv {
            cml: self.cml,
            raw_scene,
            stage_area: self.stage_area,
            finish_area: self.finish_area,
            riders: self.riders,
            focus: self.focus,
            scene_actors: self.scene_actors,
            scene_cmds: self.scene_cmds,
            pending_keys: Vec::new(),
        };
        camscript::start_scene(obj, 0, &mut senv);
        // Mirror active slot metadata (+0x08..+0x30) into `obj` so `obj[(0x230 + k*0x40)/4]` and `obj[(0x22c + k*0x40)/4]`
        // match `RaceScene_StartCastClip` 0x16da10 for `CamScript_ResetActorAnims` 0x176f38 & `IsRiderAnimDone` 0x16db88.
        for k in 0..8 {
            let base = (0x220 + k * 0x40) / 4;
            let slot = &self.scene_actors[k];
            if slot.active {
                obj[base + 2] = slot.clip_idx as u32;
                obj[base + 3] = slot.rider as u32;
                obj[base + 4] = 1;
                obj[base + 5] = u32::from(slot.hold);
                obj[base + 8] = slot.place[0].to_bits();
                obj[base + 9] = slot.place[1].to_bits();
                obj[base + 10] = slot.place[2].to_bits();
                obj[base + 11] = 1.0f32.to_bits();
                obj[base + 12] = slot.heading.to_bits();
            } else {
                obj[base + 4] = 0;
            }
        }
    }
    /// `IsRiderAnimDone` 0x16db88 on actor slot 0 (`cBxCamera + 0x220`, row E11m)
    fn rider_anim_done(&mut self) -> u32 {
        let s0 = &self.scene_actors[0];
        let mut renv = HostRiderEnv {
            riders: self.riders,
            slot_active: s0.active,
            just_started: s0.just_started,
        };
        camscript::is_rider_anim_done(s0.rider as u32, &mut renv)
    }
    fn sound_a(&mut self) {}
    fn sound_b(&mut self) {}
    fn sound_busy(&mut self) -> u32 { 0 }
    fn sound_set(&mut self, _: u32) {}
    fn sound_list(&mut self, _: u32, _: u32) {}
    fn set_statics(&mut self) {
        self.cut_fade.active = 1;
        self.cut_fade.t = 0.0;
    }
    fn run_script(&mut self, _: &[u8]) {}
    fn race_flag(&mut self, _: u32) {}
    fn list_flag(&mut self, _: u32) -> u32 { 1 }
}

/// Bridge from `replaymgr::CamEnv` (`ReplayCamTrack_*` / `Replay_*CamTrack*`) to [`ExactCam`] (row E11o).
struct HostReplayCamEnv<'a> {
    cam: &'a mut ExactCam,
    rider_count: usize,
}

impl crate::replaymgr::CamEnv for HostReplayCamEnv<'_> {
    fn chase_params(&mut self) -> [u32; 5] {
        let c = self.cam.chase_params();
        [c.heading.to_bits(), c.pitch.to_bits(), c.distance.to_bits(), c.height.to_bits(), c.rider]
    }
    fn preset(&mut self) -> u32 {
        self.cam.preset()
    }
    fn select_preset(&mut self, p: u32) {
        self.cam.select_preset(p);
    }
    fn set_chase_params(&mut self, c: [u32; 5], snap: u32) {
        self.cam.set_chase_params(
            camera_ctl::Chase {
                heading: f32::from_bits(c[0]),
                pitch: f32::from_bits(c[1]),
                distance: f32::from_bits(c[2]),
                height: f32::from_bits(c[3]),
                rider: c[4],
            },
            snap != 0,
        );
    }
    fn set_replay_mode(&mut self, on: u32, rider: u32) {
        self.cam.set_replay_mode(on != 0, rider, self.rider_count);
    }
}

/// Hosted replay camera tracks (`ReplayCamTrack_*` `0x194cc0..0x1953c8` & `Replay_*CamTrack*` `0x190c28..0x190d40`)
/// backed by `pf::Mem` and driving [`ExactCam`] directly (row E11o).
pub struct ReplayCamTracks {
    mem: crate::pf::Mem,
}

impl Default for ReplayCamTracks {
    fn default() -> Self {
        Self::new()
    }
}

impl ReplayCamTracks {
    const MGR: u32 = 0x10000;

    /// Allocate the 4 rider camera tracks (`CAM_TRACKS` + `4 * CAM_TRACK_SIZE`) and `CUTS_ON` (`0x32ca4c`), zeroed.
    pub fn new() -> Self {
        let mut mem = crate::pf::Mem::default();
        let bytes = (crate::replaymgr::CAM_TRACKS + 4 * crate::replaymgr::CAM_TRACK_SIZE + 16) as usize;
        mem.regions.push((Self::MGR, vec![0u8; bytes]));
        mem.regions.push((crate::replaymgr::CUTS_ON, vec![0u8; 4]));
        for r in 0..4 {
            crate::replaymgr::cam_track_init(&mut mem, Self::MGR + crate::replaymgr::CAM_TRACKS + r * crate::replaymgr::CAM_TRACK_SIZE);
        }
        Self { mem }
    }

    /// Select which rider's camera track (`0..4`) is active (`mgr + RIDER`).
    pub fn set_rider(&mut self, rider: u32) {
        self.mem.w32(Self::MGR + crate::replaymgr::RIDER, rider.min(3));
    }

    /// Active rider camera track index (`0..4`).
    pub fn rider(&self) -> u32 {
        self.mem.r32(Self::MGR + crate::replaymgr::RIDER)
    }

    /// Enable or disable edited camera cuts (`CUTS_ON` `0x32ca4c`).
    pub fn set_cuts_on(&mut self, on: bool) {
        self.mem.w32(crate::replaymgr::CUTS_ON, on as u32);
    }

    /// Whether edited camera cuts are enabled (`CUTS_ON` `0x32ca4c`).
    pub fn cuts_on(&self) -> bool {
        self.mem.r32(crate::replaymgr::CUTS_ON) != 0
    }

    /// `Replay_GenerateCameraTracks` `0x190d40`: generate fresh camera tracks for all 4 riders from `cam`.
    pub fn generate(&mut self, cam: &mut ExactCam, rider_count: usize) {
        let mut env = HostReplayCamEnv { cam, rider_count };
        crate::replaymgr::generate_camera_tracks(&mut self.mem, &mut env, Self::MGR);
    }

    /// `ReplayCamTrack_Generate` `0x194d18`: generate a fresh camera track for one rider (`0..4`).
    pub fn generate_rider(&mut self, cam: &mut ExactCam, rider: u32, rider_count: usize) {
        let r = rider.min(3);
        let t = Self::MGR + crate::replaymgr::CAM_TRACKS + r * crate::replaymgr::CAM_TRACK_SIZE;
        let mut env = HostReplayCamEnv { cam, rider_count };
        crate::replaymgr::cam_track_generate(&mut self.mem, &mut env, t, r);
    }

    /// `ReplayCam_InsertCut` `0x190c40`: record the current camera parameters as a cut at `frame`.
    pub fn insert_cut(&mut self, cam: &mut ExactCam, rider_count: usize, frame: u32) -> bool {
        let mut env = HostReplayCamEnv { cam, rider_count };
        crate::replaymgr::insert_cut(&mut self.mem, &mut env, Self::MGR, frame)
    }

    /// `Replay_UpdateCamTrack` `0x190c70`: write the current camera parameters into the active cut at or before `frame`.
    pub fn update_cam_track(&mut self, cam: &mut ExactCam, rider_count: usize, frame: u32) {
        let mut env = HostReplayCamEnv { cam, rider_count };
        crate::replaymgr::update_cam_track(&mut self.mem, &mut env, Self::MGR, frame);
    }

    /// `ReplayCam_CanInsertCut` `0x190c88`: whether another cut fits on the active rider's track.
    pub fn can_insert_cut(&self) -> bool {
        crate::replaymgr::can_insert_cut(&self.mem, Self::MGR)
    }

    /// `Replay_ApplyCameraCut` `0x190c28`: apply the currently playing cut (or default when cuts are off) to `cam`.
    pub fn apply_cut(&self, cam: &mut ExactCam, rider_count: usize) {
        let mut env = HostReplayCamEnv { cam, rider_count };
        crate::replaymgr::apply_camera_cut(&self.mem, &mut env, Self::MGR);
    }

    /// `ReplayCamTrack_SeekFrame` `0x1952d8` + `Replay_ApplyCameraCut` `0x190c28`: seek to `frame` and apply the cut.
    pub fn seek_and_apply(&mut self, cam: &mut ExactCam, rider_count: usize, frame: u32) {
        let t = crate::replaymgr::rider_cam_track(&self.mem, Self::MGR);
        crate::replaymgr::cam_track_seek_frame(&mut self.mem, t, frame);
        self.apply_cut(cam, rider_count);
    }

    /// `ReplayCamTrack_Advance` `0x195340` + `Replay_ApplyCameraCut` `0x190c28`: advance to the next cut when
    /// `frame` reaches it and apply it to `cam`.
    pub fn advance_and_apply(&mut self, cam: &mut ExactCam, rider_count: usize, frame: u32) -> bool {
        let t = crate::replaymgr::rider_cam_track(&self.mem, Self::MGR);
        if crate::replaymgr::cam_track_advance(&mut self.mem, t, frame) {
            self.apply_cut(cam, rider_count);
            true
        } else {
            false
        }
    }

    /// `ReplayCam_NextCut` `0x190cb8`: remove the first cut at or past `frame` and advance/apply if reached.
    pub fn next_cut(&mut self, cam: &mut ExactCam, rider_count: usize, frame: u32) -> bool {
        let mut env = HostReplayCamEnv { cam, rider_count };
        crate::replaymgr::next_cut(&mut self.mem, &mut env, Self::MGR, frame)
    }

    /// Number of cuts on the active rider's track.
    pub fn cut_count(&self) -> u32 {
        let t = crate::replaymgr::rider_cam_track(&self.mem, Self::MGR);
        self.mem.r32(t)
    }

    /// Index of the currently playing cut on the active rider's track (`-1` if none).
    pub fn current_cut(&self) -> i32 {
        let t = crate::replaymgr::rider_cam_track(&self.mem, Self::MGR);
        self.mem.r32(t + 4) as i32
    }

    /// Frame number of cut `i` on the active rider's track (`0` when cuts are off).
    pub fn cut_frame(&self, i: u32) -> u32 {
        let t = crate::replaymgr::rider_cam_track(&self.mem, Self::MGR);
        crate::replaymgr::cam_track_cut_frame(&self.mem, t, i)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A region body as the camera files hold it: a cube of reach 100 at (1000, 2000, 300) on rider slot 0, with
    /// the holds +0x16c, +0x170, +0x172
    fn region_body(on: bool, triggers: [u32; 3], holds: [bool; 3]) -> Vec<u8> {
        let mut b = vec![0u8; 0x194];
        let mut put = |o: usize, v: u32| b[o..o + 4].copy_from_slice(&v.to_le_bytes());
        put(0x3c, 1000f32.to_bits());
        put(0x68, 2000f32.to_bits());
        put(0x94, 300f32.to_bits());
        put(0x150, 100f32.to_bits());
        put(0x15c, triggers[0]);
        put(0x158, triggers[1]);
        put(0x160, triggers[2]);
        put(0x164, on as u32);
        put(0x16c, holds[0] as u32);
        put(0x170, holds[1] as u32 | (holds[2] as u32) << 16);
        for (o, n) in [(0x120, &b"In"[..]), (0x12f, b"Out"), (0x13e, b"Stay")] {
            b[o..o + n.len()].copy_from_slice(n);
        }
        b
    }

    /// `cBxCamera::vf1` 0x177078's region scan (rows E11n, E11p): an entering, leaving and inside trigger on the
    /// focus slot's marker, the region off, and the holds: +0x16c a rider not over the line, +0x170 no laps left,
    /// +0x172 `Boarder_State4PastHalf` 0x11f488 false
    #[test]
    fn region_scan_starts_scripts_on_its_triggers() {
        let at = [1000.0, 2000.0, 300.0];
        let away = [5000.0, 2000.0, 300.0];
        let pts = |p: [f32; 3]| -> [[f32; 3]; 26] { std::array::from_fn(|i| if i == 0 { p } else { away }) };
        let none: [Option<&Rider>; 26] = [None; 26];
        let obj = vec![0u32; 0xec0 / 4];
        let scan = |reg: Region, slots: &[Option<&Rider>; 26], lap: u32, now, prev| {
            let laps = [lap; 26];
            scan_regions(&[vec![reg]], slots, &laps, &pts(now), &pts(prev), None, None, &obj)
        };
        let reg = |on, t, h| Region::parse(&region_body(on, t, h));
        let no = [false; 3];
        let in_ = vec!["In".to_string()];
        assert_eq!(scan(reg(true, [1, 0, 0], no), &none, 0, at, away), in_);
        assert!(scan(reg(true, [1, 0, 0], no), &none, 0, at, at).is_empty());
        assert_eq!(scan(reg(true, [0, 1, 0], no), &none, 0, away, at), vec!["Out".to_string()]);
        assert_eq!(scan(reg(true, [0, 0, 1], no), &none, 0, at, at), vec!["Stay".to_string()]);
        assert!(scan(reg(false, [1, 1, 1], no), &none, 0, at, away).is_empty());
        // a missing rider is never held
        assert_eq!(scan(reg(true, [1, 0, 0], [true; 3]), &none, 0, at, away), in_);
        let mut r = Rider::new(Vec3::ZERO, 0.0);
        r.sc.rider_418 = -1;
        let mut held: [Option<&Rider>; 26] = [None; 26];
        held[0] = Some(&r);
        assert!(scan(reg(true, [1, 0, 0], [true, false, false]), &held, 0, at, away).is_empty());
        assert_eq!(scan(reg(true, [1, 0, 0], no), &held, 0, at, away), in_);
        // +0x170: held with no laps left
        assert!(scan(reg(true, [1, 0, 0], [false, true, false]), &held, 0, at, away).is_empty());
        assert_eq!(scan(reg(true, [1, 0, 0], [false, true, false]), &held, 2, at, away), in_);
        // +0x172: held until the trick is held at its marker (+0x1ec above 0)
        assert!(scan(reg(true, [1, 0, 0], [false, false, true]), &held, 0, at, away).is_empty());
        let mut r2 = r.clone();
        r2.trick_ctl.hold_ticks = 1;
        held[0] = Some(&r2);
        assert_eq!(scan(reg(true, [1, 0, 0], [false, false, true]), &held, 0, at, away), in_);
    }

    #[test]
    fn exact_cam_orbits_behind_and_looks_at_rider_across_all_four_modes() {
        let world = CollisionWorld::default();
        let mut r = Rider::new(Vec3::new(0.0, 2.0, 0.0), 0.0);
        r.grounded = true;
        r.motion = 2;
        r.vel = Vec3::new(0.0, 0.0, -15.0); // moving along Bevy -Z (= game +Y)

        let mut cam = ExactCam::default();
        for (idx, (_, name)) in MODE_PRESETS.iter().enumerate() {
            cam.set_mode_index(idx);
            assert_eq!(cam.name(), *name);
            let (pos, look) = cam.update(&world, &r, 1.0 / 60.0);
            // Camera sits behind (+Z in Bevy) and above (+Y in Bevy) the rider moving along -Z
            assert!(pos.z > r.pos.z + 0.5, "{name}: cam should sit behind rider, pos={pos:?} rider={:?}", r.pos);
            assert!(pos.y > r.pos.y + 0.3, "{name}: cam should sit above rider, pos={pos:?} rider={:?}", r.pos);
            // Forward vector points from camera toward rider (negative Z in Bevy)
            let fwd = (look - pos).normalize();
            assert!(fwd.z < -0.5, "{name}: cam forward should look down -Z toward rider, fwd={fwd:?}");
            // Right vector points along +X, up vector points along +Y
            assert!(cam.basis.0.x > 0.9, "{name}: right should be +X, basis={:?}", cam.basis);
            assert!(cam.basis.1.y > 0.5, "{name}: up should be +Y, basis={:?}", cam.basis);
            // View matrix has orthonormal columns matching game right/up/forward
            let vm = cam.view_matrix;
            let len_r = (vm[0][0].powi(2) + vm[1][0].powi(2) + vm[2][0].powi(2)).sqrt();
            let len_u = (vm[0][1].powi(2) + vm[1][1].powi(2) + vm[2][1].powi(2)).sqrt();
            let len_f = (vm[0][2].powi(2) + vm[1][2].powi(2) + vm[2][2].powi(2)).sqrt();
            assert!((len_r - 1.0).abs() < 1e-4 && (len_u - 1.0).abs() < 1e-4 && (len_f - 1.0).abs() < 1e-4);
        }
    }

    #[test]
    fn exact_cam_loads_commonob_cml_from_disc_and_boost_pulls_near_cam_back() {
        let Ok(disc) = std::env::var("TRICKY_DISC") else { return };
        let mut files = tricky_data::big::Files::new(tricky_data::disc::Disc::open(&disc).unwrap());
        let cml = Arc::new(tricky_data::intro::Cml::from_disc(&mut files, 0).unwrap());

        let mut cam = ExactCam::default();
        cam.set_cml(cml);
        assert!(cam.has_cml());
        let near = cam.block("chase near").expect("chase near in COMMONOB.CML");
        assert_eq!(near.pos.f_cc, 180.0);
        assert_eq!(near.pos.f_d0, 30.0);
        assert_eq!(near.pos.base[2], 35.0);
        let far = cam.block("chase far").expect("chase far in COMMONOB.CML");
        assert_eq!(far.pos.f_cc, 500.0);
        assert_eq!(far.look.f20, 1.65);

        let world = CollisionWorld::default();
        let mut r = Rider::new(Vec3::new(0.0, 2.0, 0.0), 0.0);
        r.grounded = true;
        r.motion = 2;
        r.vel = Vec3::new(0.0, 0.0, -15.0);

        cam.set_mode_index(1); // chase near (180 + 30 * boost_lvl cm)
        let (p0, _) = cam.update(&world, &r, 1.0 / 60.0);
        r.boost_lvl = 1.0;
        cam.cut();
        let (p1, _) = cam.update(&world, &r, 1.0 / 60.0);
        let d0 = p0.distance(r.pos);
        let d1 = p1.distance(r.pos);
        assert!(d1 > d0 + 0.2, "boost should pull chase near camera back by ~30 cm: d0={d0:.3} d1={d1:.3}");
    }

    #[test]
    fn exact_cam_wipeout_blend_wall_collide_landing_dip_and_multi_rider_slots() {
        let mut world = CollisionWorld::default();
        world.min_y = -1e6;
        // Put a solid vertical wall at z = +2.5 m (behind rider at z = 0 looking along -Z)
        let q = |x: f32, y: f32, z: f32| Vec3::new(x, y, z);
        world.add_ex([q(-10.0, -5.0, 2.5), q(10.0, 10.0, 2.5), q(10.0, -5.0, 2.5)], None, false, 1, false);
        world.add_ex([q(-10.0, -5.0, 2.5), q(-10.0, 10.0, 2.5), q(10.0, 10.0, 2.5)], None, false, 1, false);

        let mut p = Rider::new(Vec3::new(0.0, 2.0, 0.0), 0.0);
        p.grounded = true;
        p.motion = 2;
        p.vel = Vec3::new(0.0, 0.0, -15.0);
        let mut opp = Rider::new(Vec3::new(3.0, 2.0, -4.0), 0.0);
        opp.grounded = true;
        opp.motion = 2;
        opp.vel = Vec3::new(0.0, 0.0, -14.0);
        opp.data = &crate::trickdata::RIDERS[1];

        let mut cam = ExactCam::default();
        // 1. Wall collision (`Camera_CollideWorld` 0x16fe60): "chase far" (5 m behind) is blocked by wall at z = +2.5
        let (pos, _) = cam.update_riders(&world, &[&p, &opp], 0, 1.0 / 60.0);
        assert!(pos.z < 2.5, "Camera_CollideWorld should pull camera in front of wall at z=2.5, got {pos:?}");
        assert!(cam.collide_counter > 0);
        // Multi-rider tracker slot 1 tracks opponent
        assert!(cam.trackers[1].dir[1] > 0.5, "opponent tracker slot 1 should track +Y game velocity");

        // 2. Wipe-out blend (`cBxCamera::vf1` 0x177078): ramps obj[0x20/4] up toward 0.98 in motion 5 (open world)
        let open = CollisionWorld::default();
        let mut wcam = ExactCam::default();
        wcam.update(&open, &p, 1.0 / 60.0);
        p.motion = 5;
        p.crashed = 1.0;
        for _ in 0..20 {
            wcam.update(&open, &p, 1.0 / 60.0);
        }
        let blend = f32::from_bits(wcam.obj[0x20 / 4]);
        assert!(blend > 0.5 && blend <= 0.98, "wipe-out blend should climb in motion 5: {blend}");

        // 3. Hard landing dip (`CamCamera_EvalLookAt` 0x1722e8): air (< 2 ticks to land, > 1000 cm/s into slope) resets
        //    dip timer to 0, then landing on snow (motion 2) dips pitch downward for 5 ticks.
        let mut dcam = ExactCam::default();
        let mut air = Rider::new(Vec3::new(0.0, 2.0, 0.0), 0.0);
        air.grounded = false;
        air.motion = 1;
        air.vel = Vec3::new(0.0, -25.0, -15.0);
        air.land_time = 0.5;
        air.air_time = 0.0;
        air.land_vel = [0.0, 1500.0, -2500.0, 0.0];
        air.land_normal = [0.0, 0.0, 1.0, 0.0];
        // Initialize camera on a first cut tick, then step an imminent-landing tick (< 2 ticks left).
        dcam.update(&open, &air, 1.0 / 60.0);
        air.land_time = 0.01;
        dcam.update(&open, &air, 1.0 / 60.0);
        let t_after_air = f32::from_bits(dcam.obj[0x10 / 4]);
        assert_eq!(t_after_air, 0.0, "imminent hard landing should reset dip timer to 0");
        air.grounded = true;
        air.motion = 2;
        dcam.update(&open, &air, 1.0 / 60.0);
        let pitch_dip = f32::from_bits(dcam.obj[0x494 / 4]);
        for _ in 0..10 {
            dcam.update(&open, &air, 1.0 / 60.0);
        }
        let pitch_later = f32::from_bits(dcam.obj[0x494 / 4]);
        assert!(pitch_dip < pitch_later, "landing dip should pitch look-at down during first 5 ticks: {pitch_dip} vs {pitch_later}");
    }

    #[test]
    fn exact_cam_stage_area_to_world_transforms_point_and_yaw() {
        let stage = Some((Vec3::new(1000.0, 2000.0, 300.0), Quat::from_rotation_z(std::f32::consts::FRAC_PI_2)));
        let finish = Some((Vec3::new(-500.0, 400.0, 100.0), Quat::from_rotation_z(std::f32::consts::PI)));
        // Area 0: no transform
        let o0 = stage_area_to_world(stage, finish, 0, [10.0, 20.0, 30.0, 1.0]);
        assert!(!o0.ret);
        assert_eq!(o0.v, [10.0, 20.0, 30.0, 1.0]);
        assert_eq!(o0.yaw, 0.0);
        // Area 1 (+90° around Z): (100, 0, 50) -> (0, 100, 50) + (1000, 2000, 300) = (1000, 2100, 350), yaw = +pi/2
        let o1 = stage_area_to_world(stage, finish, 1, [100.0, 0.0, 50.0, 1.0]);
        assert!(o1.ret);
        assert!((o1.v[0] - 1000.0).abs() < 1e-3 && (o1.v[1] - 2100.0).abs() < 1e-3 && (o1.v[2] - 350.0).abs() < 1e-3);
        assert!((o1.yaw - std::f32::consts::FRAC_PI_2).abs() < 1e-4, "o1.yaw={}", o1.yaw);
        // Area 2 (+180° around Z): (100, 0, 0) -> (-100, 0, 0) + (-500, 400, 100) = (-600, 400, 100), |yaw| = pi
        let o2 = stage_area_to_world(stage, finish, 2, [100.0, 0.0, 0.0, 1.0]);
        assert!(o2.ret);
        assert!((o2.v[0] - -600.0).abs() < 1e-3 && (o2.v[1] - 400.0).abs() < 1e-3 && (o2.v[2] - 100.0).abs() < 1e-3);
        assert!((o2.yaw.abs() - std::f32::consts::PI).abs() < 1e-4, "o2.yaw={}", o2.yaw);
    }

    #[test]
    fn exact_cam_runs_disc_director_scripts_flythrough_staging_gate_and_finish() {
        let Ok(disc) = std::env::var("TRICKY_DISC") else { return };
        let mut files = tricky_data::big::Files::new(tricky_data::disc::Disc::open(&disc).unwrap());
        let cml = Arc::new(tricky_data::intro::Cml::from_disc(&mut files, 0).unwrap());

        let world = CollisionWorld::default();
        let mut r = Rider::new(Vec3::new(0.0, 2.0, 0.0), 0.0);
        r.grounded = true;
        r.motion = 2;
        let mut cam = ExactCam::default();
        cam.set_cml(cml);
        let stage_loc = Vec3::new(10000.0, 20000.0, 5000.0);
        let finish_loc = Vec3::new(-15000.0, -25000.0, 1000.0);
        cam.set_areas(
            Some((stage_loc, Quat::from_rotation_z(0.5))),
            Some((finish_loc, Quat::from_rotation_z(-0.7))),
        );

        // 1. Pre-race fly-through (`RaceLoaded`): moves across the course and finishes cleanly
        cam.start_script("RaceLoaded");
        assert!(cam.script_running());
        let (p0, _) = cam.update(&world, &r, TICK);
        let mut moved = false;
        let mut ticks = 0;
        while cam.script_running() && ticks < 3600 {
            let (p, _) = cam.update(&world, &r, TICK);
            if p.distance(p0) > 5.0 {
                moved = true;
            }
            ticks += 1;
        }
        assert!(moved, "RaceLoaded fly-through should move the camera");
        assert!(!cam.script_running(), "RaceLoaded should finish or hold within 60 s (ticks={ticks})");

        // 2. Staging script (`STG_COM_1`): uses area 1 (`stage_loc`) and runs `CamScript_StartScene` 0x176850 +
        //    `RaceScene_UpdateCastClips` 0x177020 for all 6 riders
        let mut cast_riders: Vec<Rider> = (0..6)
            .map(|k| {
                let mut rr = Rider::new(Vec3::new(k as f32, 2.0, 0.0), 0.0);
                rr.slot = k as u32;
                rr.data = &crate::trickdata::RIDERS[k];
                rr.grounded = true;
                rr.motion = 2;
                rr
            })
            .collect();
        let cast_refs: Vec<&Rider> = cast_riders.iter().collect();
        cam.start_script("STG_COM_1");
        let _ = cam.take_scene_cmds();
        let mut saw_stage_scene = false;
        let mut saw_stage_reset = false;
        let mut placed_riders = [false; 6];
        let mut played_clips = [false; 6];
        let mut near_stage = false;
        let stage_bevy = Vec3::new(stage_loc.x, stage_loc.z, -stage_loc.y) * 0.01;
        for _ in 0..1800 {
            let (p, _) = cam.update_riders(&world, &cast_refs, 0, TICK);
            if cam.scene_active() {
                saw_stage_scene = true;
            }
            for cmd in cam.take_scene_cmds() {
                match cmd {
                    SceneCmd::PlaceRider { rider, .. } if rider < 6 => placed_riders[rider] = true,
                    SceneCmd::PlayClip { rider, .. } if rider < 6 => played_clips[rider] = true,
                    SceneCmd::ResetRiderAnim { rider: 0 } => saw_stage_reset = true,
                    _ => {}
                }
            }
            if p.distance(stage_bevy) < 50.0 {
                near_stage = true;
            }
            if !cam.script_running() {
                break;
            }
        }
        assert!(saw_stage_scene, "STG_COM_1 should start an S_COM scene via CamScript_StartScene");
        assert!(placed_riders.iter().all(|&b| b), "STG_COM_1 should place all 6 riders: {placed_riders:?}");
        assert!(played_clips.iter().all(|&b| b), "STG_COM_1 should start cast clips for all 6 riders: {played_clips:?}");
        assert!(near_stage, "STG_COM_1 should place camera near start stage area via Cam_StageAreaToWorld");

        // 3. Finish script (`FL_WIN_1`): uses area 2 (`finish_loc`) and starts scene `WIN_1`
        cam.start_script("FL_WIN_1");
        if cam.take_scene_cmds().iter().any(|c| matches!(c, SceneCmd::ResetRiderAnim { rider: 0 })) {
            saw_stage_reset = true;
        }
        assert!(saw_stage_reset, "finishing/replacing STG_COM_1 should reset scene actor anims via CamScript_ResetActorAnims");
        let mut saw_win_scene = false;
        let mut win_clips = 0usize;
        let mut near_finish = false;
        let finish_bevy = Vec3::new(finish_loc.x, finish_loc.z, -finish_loc.y) * 0.01;
        for _ in 0..1800 {
            let (p, _) = cam.update_riders(&world, &cast_refs, 0, TICK);
            if cam.scene_active() {
                saw_win_scene = true;
            }
            for cmd in cam.take_scene_cmds() {
                if matches!(cmd, SceneCmd::PlayClip { .. }) {
                    win_clips += 1;
                }
            }
            if p.distance(finish_bevy) < 50.0 {
                near_finish = true;
            }
            if saw_win_scene && near_finish && win_clips > 0 {
                break;
            }
            if !cam.script_running() {
                break;
            }
        }
        assert!(saw_win_scene, "FL_WIN_1 should start WIN_1 scene via CamScript_StartScene");
        assert!(win_clips > 0, "FL_WIN_1 should emit PlayClip commands for WIN_1 actors");
        assert!(near_finish, "FL_WIN_1 should place camera near finish area via Cam_StageAreaToWorld");

        // 4. Stopping the script mid-scene resets actor anims and returns cleanly to chase camera near the rider
        assert!(cam.scene_active(), "FL_WIN_1 scene should still be active before stop_script");
        cam.stop_script();
        let stop_resets = cam.take_scene_cmds();
        assert!(
            stop_resets.iter().any(|c| matches!(c, SceneCmd::ResetRiderAnim { rider: 0 })),
            "stop_script mid-scene should emit ResetRiderAnim via CamScript_ResetActorAnims"
        );
        assert!(!cam.script_running() && !cam.script_active() && !cam.scene_active());
        let (p_chase, _) = cam.update(&world, &r, TICK);
        assert!(p_chase.distance(r.pos) < 15.0, "after stop_script, chase cam should return near rider: {p_chase:?}");
        let _ = &mut cast_riders;
    }

    #[test]
    fn exact_cam_does_not_orbit_during_frontflip_or_spin_flip() {
        let world = CollisionWorld::default();
        let mut r = Rider::new(Vec3::new(0.0, 5.0, 0.0), 0.0);
        r.grounded = false;
        r.motion = 1;
        r.vel = Vec3::new(0.0, 0.0, -15.0);
        let base_v4ad0 = track_rider_of(&r).v4ad0;
        let base_t4498 = look_rider_of(&r).t4498;
        let mut cam = ExactCam::default();
        let (p0, _) = cam.update(&world, &r, TICK);

        // Rotate through a full 360° flip + 360° spin while stationary in pos:
        // `rider+0x4ad0` (hips) and `rider+0x4498` (body root) must remain stationary (< 1 mm), not orbit 1.83 m!
        for k in 1..=16 {
            let a = (k as f32) * std::f32::consts::TAU / 16.0;
            r.flip = a;
            r.spin = a;
            let tr = track_rider_of(&r);
            let lk = look_rider_of(&r);
            for i in 0..3 {
                assert!((tr.v4ad0[i] - base_v4ad0[i]).abs() < 1e-2, "v4ad0[{i}] drifted during flip: {} vs {}", tr.v4ad0[i], base_v4ad0[i]);
                assert!((lk.t4498[i] - base_t4498[i]).abs() < 1e-2, "t4498[{i}] drifted during flip: {} vs {}", lk.t4498[i], base_t4498[i]);
            }
            let (p, _) = cam.update(&world, &r, TICK);
            assert!(p.distance(p0) < 0.05, "camera orbited during flip at step {k}: p={p:?} vs p0={p0:?}");
        }
    }

    #[test]
    fn exact_cam_set_shake_perturbs_position_and_decays_to_zero() {
        let world = CollisionWorld::default();
        let mut r = Rider::new(Vec3::new(0.0, 2.0, 0.0), 0.0);
        r.grounded = true;
        r.motion = 2;
        let mut cam = ExactCam::default();
        for _ in 0..30 {
            cam.update(&world, &r, TICK);
        }
        let base = cam.pos;
        // `Cam_Shake` 0x177758 -> `Cam_SetShakeParams` 0x16e8f0: 0.2 s duration, amplitude scale 0.5
        cam.set_shake(0.2, 0.5);
        let mut max_dev = 0.0f32;
        for _ in 0..12 {
            let (p, _) = cam.update(&world, &r, TICK);
            max_dev = max_dev.max(p.distance(base));
        }
        assert!(max_dev > 0.01, "set_shake should perturb camera position via shake_table (max_dev={max_dev})");
        // After shake duration expires (+0xb8 <= 0), camera returns to rest
        for _ in 0..60 {
            cam.update(&world, &r, TICK);
        }
        assert!(cam.pos.distance(base) < 0.05, "camera should return to base after shake expires: {:?} vs {:?}", cam.pos, base);
    }

    #[test]
    fn exact_cam_replay_mode_presets_chase_params_and_tracks() {
        let world = CollisionWorld::default();
        let mut r0 = Rider::new(Vec3::new(0.0, 2.0, 0.0), 0.0);
        r0.grounded = true;
        r0.motion = 2;
        let mut r1 = Rider::new(Vec3::new(30.0, 2.0, -40.0), 0.5);
        r1.grounded = true;
        r1.motion = 5; // wipeout: replay mode must NOT ramp wipeout blend (+0x20)
        let riders = [&r0, &r1];

        let mut cam = ExactCam::default();
        if let Ok(disc_path) = std::env::var("TRICKY_DISC") {
            let mut files = tricky_data::big::Files::new(tricky_data::disc::Disc::open(&disc_path).expect("open disc"));
            let cml = Arc::new(tricky_data::intro::Cml::from_disc(&mut files, 0).expect("COMMONOB.CML"));
            cam.set_cml(cml);
        }

        // 1. `Camera_SetReplayMode` 0x1785c0: enters replay mode on rider 1, selects preset 7
        cam.set_replay_mode(true, 1, riders.len());
        assert!(cam.replay_mode());
        assert_eq!(cam.chase_rider(), 1);
        assert_eq!(cam.preset(), 7);
        assert_eq!(cam.obj[0x428 / 4], 7);

        // 2. `Camera_NextPreset` 0x178680: cycles 7 -> 8 -> 1 -> 2 -> 4 -> 5 -> 6 -> 7 (skips 3)
        let mut seq = Vec::new();
        for _ in 0..7 {
            cam.next_preset();
            seq.push(cam.preset());
        }
        assert_eq!(seq, vec![8, 1, 2, 4, 5, 6, 7]);

        // 3. `Camera_SetChaseParams` 0x178a28 clamps pitch, distance, and height (>= 300/dist, 0.5..=1.9)
        cam.select_preset(8);
        cam.set_chase_params(
            camera_ctl::Chase { heading: 0.75, pitch: 2.5, distance: 100.0, height: 0.1, rider: 1 },
            true,
        );
        let c = cam.chase_params();
        assert_eq!(c.heading, 0.75);
        assert_eq!(c.pitch, 1.0);
        assert_eq!(c.distance, 200.0);
        assert!((c.height - 1.5).abs() < 1e-6, "height >= 300/200 = 1.5, got {}", c.height);
        assert_eq!(c.rider, 1);

        // Step in replay mode on rider 1 (who is in wipeout motion 5): camera focuses r1 and does NOT ramp +0x20
        let (p_r1, _) = cam.update_riders(&world, &riders, 0, TICK);
        assert!(p_r1.distance(r1.pos) < 25.0, "replay cam should focus rider 1 (p={p_r1:?}, r1={:?})", r1.pos);
        assert_eq!(cam.obj[0x20 / 4], 0, "replay mode must not ramp wipeout blend");

        // 4. `Camera_AdjustChase` 0x178be8: distance +5, rider wrap 1 -> 0
        cam.adjust_chase(10.0, 9, riders.len());
        assert!((cam.chase_params().distance - 250.0).abs() < 1e-4);
        cam.adjust_chase(1.0, 4, riders.len());
        assert_eq!(cam.chase_rider(), 0);

        // 5. `ReplayCamTracks`: generate, insert cuts, update, seek/apply, advance, next_cut
        let mut tracks = ReplayCamTracks::new();
        tracks.generate(&mut cam, riders.len());
        assert!(!cam.replay_mode(), "ReplayCamTrack_Generate restores replay_mode=0");
        assert_eq!(tracks.cut_count(), 1);

        tracks.set_cuts_on(true);
        cam.set_replay_mode(true, 0, riders.len());
        cam.select_preset(4);
        cam.set_chase_params(
            camera_ctl::Chase { heading: 1.25, pitch: -0.25, distance: 450.0, height: 1.1, rider: 0 },
            false,
        );
        assert!(tracks.insert_cut(&mut cam, riders.len(), 120));
        assert_eq!(tracks.cut_count(), 2);
        assert_eq!(tracks.cut_frame(1), 120);

        // Update cut at frame 120 with a new distance
        cam.set_chase_params(
            camera_ctl::Chase { heading: 1.25, pitch: -0.25, distance: 600.0, height: 1.1, rider: 0 },
            false,
        );
        tracks.update_cam_track(&mut cam, riders.len(), 150);

        // Seek back to frame 0 -> preset 7; advance to frame 120 -> preset 4 with distance 600
        tracks.seek_and_apply(&mut cam, riders.len(), 0);
        assert_eq!(tracks.current_cut(), 0);
        assert_eq!(cam.preset(), 7);
        assert!(!tracks.advance_and_apply(&mut cam, riders.len(), 100));
        assert!(tracks.advance_and_apply(&mut cam, riders.len(), 120));
        assert_eq!(tracks.current_cut(), 1);
        assert_eq!(cam.preset(), 4);
        assert!((cam.chase_params().distance - 600.0).abs() < 1e-4);

        // `ReplayCam_NextCut` removes the cut at frame 120
        assert!(tracks.next_cut(&mut cam, riders.len(), 120));
        assert_eq!(tracks.cut_count(), 1);
    }
}
