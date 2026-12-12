//! The rider object's construction on the game's memory (board row E1k2g3, for the front end's characters):
//! `cBoarder::cBoarder` 0x116828 with `Boarder_InitEaseRecords` 0x122f10 and `EaseRecord_Init` 0x1230e0, and
//! `Boarder_InitSkinMem` 0x116a88. Its parts are the ports of their own systems (the collision body, the
//! broadphase box, the skin, the animation controller, the outfit's shape list, the air prediction, the score);
//! what is not ported here is called out ([`crate::textbox::TextBoxEnv`], [`crate::animseq::SeqEnv`]).

use crate::animseq::SeqEnv;
use crate::pf::Mem;
use crate::rendertail::RenderEnv;
use crate::textbox::TextBoxEnv;

/// `cBoarderCache`'s table (0x3676f0) and `cBoarder`'s (0x367640)
pub const CACHE_VTABLE: u32 = 0x3676f0;
pub const VTABLE: u32 = 0x367640;
/// The two functions' addresses
pub const CTOR: u32 = 0x116828;
pub const INIT_SKIN_MEM: u32 = 0x116a88;

/// `EaseRecord_Init` 0x1230e0(v, r): now `v`, rate 0, target `v`
pub fn ease_record_init(m: &mut Mem, v: u32, r: u32) {
    m.w32(r, v);
    m.w32(r + 4, 0);
    m.w32(r + 8, v);
}

/// `Boarder_InitEaseRecords` 0x122f10(b): the twelve ease records at +0x1e0..+0x26c, +0x274 (+0x268 skipped),
/// each 0; `b`
pub fn init_ease_records(m: &mut Mem, b: u32) -> u32 {
    for o in [
        0x1e0, 0x1ec, 0x1f8, 0x204, 0x210, 0x21c, 0x228, 0x234, 0x240, 0x24c, 0x258, 0x274,
    ] {
        ease_record_init(m, 0, b + o);
    }
    b
}

/// `cBoarder::cBoarder` 0x116828(b): `cBoarderCache`'s table, the ease records (from +0x10), `cBoarder`'s table;
/// the collision body (+0x470, `CollBody_Construct` 0x235fc8: nothing written), the broadphase box (+0x700,
/// `BroadphaseProxy_Init` 0x150670), the skin (+0x79c, `RiderSkin_Init` 0x206f80), the animation controller
/// (+0x46c0, `AnimCtl_Construct` 0x15ed68), the outfit's shape list (+0x4838, `BdrLoad_ConstructShapeList`
/// 0x203fd0); two empty loops; the air prediction (+0x57b0, `AirPredict_Init` 0x123a88) and the score (+0x5820,
/// `Score_Init` 0x1553a8); +0x140..+0x160 (0, 0, 0, 1.0, 0, 0, 0, 0), the prediction's owner (+0x5810) `b`, +0x1c8 0,
/// the body's skeleton +0x4ae0 (`CollBody_SetSkeleton` 0x236128), +0x448 1.0, +0x5ae8 and +0x38 −1, +0x3c, +0x44c,
/// +0x5ae4 and +0x5af0 0; `b`
pub fn construct<E: SeqEnv + TextBoxEnv>(m: &mut Mem, e: &mut E, b: u32) -> u32 {
    m.w32(b, CACHE_VTABLE);
    init_ease_records(m, b + 0x10);
    m.w32(b, VTABLE);
    crate::collbody::construct_bytes(b + 0x470);
    crate::broadphase::proxy_init(m, b + 0x700);
    crate::riderskin::init(m, b + 0x79c);
    crate::animctl::construct(m, e, b + 0x46c0);
    crate::bdrload::list_construct(m, e, b + 0x4838);
    crate::boardfx::air_predict_init(m, b + 0x57b0);
    crate::score::init_at(m, b + 0x5820);
    let one = 1f32.to_bits();
    for (k, v) in [0, 0, 0, one, 0, 0, 0, 0].into_iter().enumerate() {
        m.w32(b + 0x140 + 4 * k as u32, v);
    }
    m.w32(b + 0x57b0 + 0x60, b);
    m.w32(b + 0x1c8, 0);
    crate::collbody::set_skeleton(m, b + 0x470, b + 0x4ae0);
    m.w32(b + 0x448, one);
    m.w32(b + 0x5ae8, u32::MAX);
    m.w32(b + 0x38, u32::MAX);
    m.w32(b + 0x3c, 0);
    m.w32(b + 0x44c, 0);
    m.w32(b + 0x5ae4, 0);
    m.w32(b + 0x5af0, 0);
    b
}

/// `Boarder_InitSkinMem` 0x116a88(b, small): the skin's two banks (`RiderSkin_InitMem` 0x123060 on +0x79c), 330000
/// and 5000 bytes for a small rider, else 600000 and 20000
pub fn init_skin_mem(m: &mut Mem, e: &mut dyn RenderEnv, b: u32, small: u32) {
    let (a, c) = if small != 0 {
        (330_000, 5000)
    } else {
        (600_000, 20_000)
    };
    crate::rendertail::rider_skin_init_mem(m, e, b + 0x79c, a, c);
}

/// `Boarder_SetRiderInfo` 0x116a68(b, rider, info): the rider (+0x460) and its record (+0x464), the record's +0x40
/// and +0x44 into +0x1b8 and +0x420
pub fn set_rider_info(m: &mut Mem, b: u32, rider: u32, info: u32) {
    let v = m.r32(info + 0x44);
    m.w32(b + 0x1b8, m.r32(info + 0x40));
    m.w32(b + 0x460, rider);
    m.w32(b + 0x420, v);
    m.w32(b + 0x464, info);
}
