//! 1:1 ports of the next 25 of 73 remaining `ported` `boarder` functions
//! (`0x108280..0x11c648`, `SLUS_203.26`), checked bit-for-bit against the
//! R5900 runner in `tests/boarder_x3v_tail.rs` (board row `X3v`).

use crate::libsnd_dsp::SndMem;

pub const G_APP: u32 = 0x0033_7c58;
pub const G_SFX_SYS: u32 = 0x0034_3050;
pub const G_MAT_IDENTITY: u32 = 0x0034_6440;
pub const G_AIPATH_SET: u32 = 0x0033_7fb8;
pub const G_CAREER_COURSE: u32 = 0x0032_de88; // gCareer+0x27dc+0x31c

pub const VTABLE_BASE: u32 = 0x0036_76f0;
pub const VTABLE_BOARDER: u32 = 0x0036_7640;

const PI: f32 = f32::from_bits(0x4049_0fdb);
const HALF_PI: f32 = f32::from_bits(0x3fc9_0fdb);
const NEG_HALF_PI: f32 = f32::from_bits(0xbfc9_0fdb);

#[inline]
fn r8(mem: &dyn SndMem, addr: u32) -> u8 {
    mem.r8(addr)
}
#[inline]
fn w8(mem: &mut dyn SndMem, addr: u32, v: u8) {
    mem.w8(addr, v);
}
#[inline]
fn r16(mem: &dyn SndMem, addr: u32) -> i16 {
    mem.r16(addr) as i16
}
#[inline]
fn w16(mem: &mut dyn SndMem, addr: u32, v: u16) {
    mem.w16(addr, v);
}
#[inline]
fn r32(mem: &dyn SndMem, addr: u32) -> u32 {
    mem.r32(addr)
}
#[inline]
fn w32(mem: &mut dyn SndMem, addr: u32, v: u32) {
    mem.w32(addr, v);
}
#[inline]
fn rf32(mem: &dyn SndMem, addr: u32) -> f32 {
    f32::from_bits(r32(mem, addr))
}
#[inline]
fn wf32(mem: &mut dyn SndMem, addr: u32, v: f32) {
    w32(mem, addr, v.to_bits());
}
#[inline]
fn rvec4(mem: &dyn SndMem, addr: u32) -> [f32; 4] {
    [
        rf32(mem, addr),
        rf32(mem, addr.wrapping_add(4)),
        rf32(mem, addr.wrapping_add(8)),
        rf32(mem, addr.wrapping_add(12)),
    ]
}
#[inline]
fn wvec4(mem: &mut dyn SndMem, addr: u32, v: [f32; 4]) {
    wf32(mem, addr, v[0]);
    wf32(mem, addr.wrapping_add(4), v[1]);
    wf32(mem, addr.wrapping_add(8), v[2]);
    wf32(mem, addr.wrapping_add(12), v[3]);
}
#[inline]
fn dot4(a: [f32; 4], b: [f32; 4]) -> f32 {
    ((a[0] * b[0] + a[1] * b[1]) + a[2] * b[2]) + a[3] * b[3]
}
#[inline]
fn norm4(v: [f32; 4]) -> [f32; 4] {
    let inv = 1.0f32 / dot4(v, v).sqrt();
    [v[0] * inv, v[1] * inv, v[2] * inv, v[3] * inv]
}

/// External call hooks for `X3v` boarder functions.
pub trait BoarderX3vHooks {
    fn boarder_start_disappointed(&mut self, _mem: &mut dyn SndMem, _bdr: u32, _flag: u32) {}
    fn boarder_start_celebrate(&mut self, _mem: &mut dyn SndMem, _bdr: u32, _flag: u32, _delay: f32) {}
    fn air_predict_at_takeoff(&mut self, _mem: &mut dyn SndMem, _ap: u32) {}
    fn air_predict_init(&mut self, _mem: &mut dyn SndMem, _ap: u32) {}
    fn air_predict_reset(&mut self, _mem: &mut dyn SndMem, _ap: u32) {}
    fn sfx_on_air_enter(&mut self, _mem: &mut dyn SndMem, _sfx: u32, _bdr: u32, _is_13: u32) {}
    fn sfx_unmute_rider_loops(&mut self, _mem: &mut dyn SndMem, _sfx: u32, _bdr: u32) {}
    fn boarder_probe_ground(&mut self, _mem: &mut dyn SndMem, _bdr: u32) {}
    fn boarder_init_ease_records(&mut self, _mem: &mut dyn SndMem, _base: u32) {}
    fn coll_body_construct(&mut self, _mem: &mut dyn SndMem, _cb: u32) {}
    fn coll_body_set_skeleton(&mut self, _mem: &mut dyn SndMem, _cb: u32, _skel: u32) {}
    fn coll_body_init_rider(&mut self, _mem: &mut dyn SndMem, _cb: u32, _mass: f32) {}
    fn broadphase_proxy_init(&mut self, _mem: &mut dyn SndMem, _bp: u32) {}
    fn rider_skin_init(&mut self, _mem: &mut dyn SndMem, _skin: u32) {}
    fn rider_skin_reset(&mut self, _mem: &mut dyn SndMem, _skin: u32) {}
    fn rider_skin_init_mem(&mut self, _mem: &mut dyn SndMem, _skin: u32, _a1: u32, _a2: u32) {}
    fn anim_ctl_construct(&mut self, _mem: &mut dyn SndMem, _anim: u32) {}
    fn anim_ctl_reset(&mut self, _mem: &mut dyn SndMem, _anim: u32) {}
    fn anim_ctl_update_layers(&mut self, _mem: &mut dyn SndMem, _anim: u32, _dt: f32) {}
    fn anim_ctl_flush_ended_clips(&mut self, _mem: &mut dyn SndMem, _anim: u32) {}
    fn bdr_load_construct_shape_list(&mut self, _mem: &mut dyn SndMem, _sl: u32) {}
    fn score_init(&mut self, _mem: &mut dyn SndMem, _sc: u32) {}
    fn score_bank_points(&mut self, _mem: &mut dyn SndMem, _sc: u32) {}
    fn score_reset(&mut self, _mem: &mut dyn SndMem, _sc: u32) {}
    fn aip_get_direction_at_distance(&mut self, _mem: &mut dyn SndMem, _path: u32, _dist: f32) -> [f32; 4] {
        [0.0; 4]
    }
    fn math_atan(&mut self, _x: f32) -> f32 {
        0.0
    }
    fn boarder_start_line_offset(&mut self, _mem: &mut dyn SndMem, _bdr: u32) -> f32 {
        0.0
    }
    fn boarder_place_at(
        &mut self,
        _mem: &mut dyn SndMem,
        _bdr: u32,
        _pos: [f32; 4],
        _vel: [f32; 4],
        _a3: u32,
        _yaw: f32,
        _f13: f32,
    ) {
    }
    fn boarder_update_pose(&mut self, _mem: &mut dyn SndMem, _bdr: u32) {}
    fn boarder_set_motion(&mut self, _mem: &mut dyn SndMem, _bdr: u32, _motion: u32) {}
    fn boarder_set_state(&mut self, _mem: &mut dyn SndMem, _bdr: u32, _state: u32) {}
    fn aipath_find_event(&mut self, _mem: &mut dyn SndMem, _path: u32, _kind: u32) -> u32 {
        0
    }
    fn boarder_update_race_line_progress(&mut self, _mem: &mut dyn SndMem, _bdr: u32) {}
    fn aipath_set_get_main_path(&mut self, _mem: &mut dyn SndMem, _set: u32) -> u32 {
        0
    }
    fn rand_fx(&mut self) -> u32 {
        0
    }
    fn rand_game(&mut self) -> u32 {
        0
    }
    fn vcall_70(&mut self, _mem: &mut dyn SndMem, _fp: u32, _this: u32) -> f32 {
        0.0
    }
    fn aip_sort_lines_by_distance(
        &mut self,
        _mem: &mut dyn SndMem,
        _set: u32,
        _pos: [f32; 4],
        _max: u32,
        _t0: u32,
    ) -> Vec<u32> {
        Vec::new()
    }
    fn aip_project_onto_path(
        &mut self,
        _mem: &mut dyn SndMem,
        _line: u32,
        _pos: [f32; 4],
    ) -> (f32, [f32; 4]) {
        (0.0, [0.0; 4])
    }
    fn aip_get_path_length(&mut self, _mem: &mut dyn SndMem, _line: u32) -> f32 {
        0.0
    }
    fn aip_get_position_at_distance(
        &mut self,
        _mem: &mut dyn SndMem,
        _line: u32,
        _dist: f32,
        _a2: u32,
    ) -> [f32; 4] {
        [0.0; 4]
    }
    fn aip_project_onto_path_from(
        &mut self,
        _mem: &mut dyn SndMem,
        _line: u32,
        _pos_ptr: u32,
        _out_pt: u32,
        _out_seg: u32,
        _hint_ptr: u32,
    ) -> f32 {
        0.0
    }
    fn aip_can_reset_at(&mut self, _mem: &mut dyn SndMem, _path: u32, _dist: f32) -> u32 {
        0
    }
    fn boarder_emit_brake_spray(&mut self, _mem: &mut dyn SndMem, _render: u32) {}
    fn boarder_render_reset(&mut self, _mem: &mut dyn SndMem, _render: u32) {}
    fn boarder_place_at_start(&mut self, _mem: &mut dyn SndMem, _bdr: u32, _a1: u32) {}
    fn boarder_exit_motion_state(&mut self, _mem: &mut dyn SndMem, _ctrl_holder: u32) {}
    fn boarder_enter_motion_state(&mut self, _mem: &mut dyn SndMem, _ctrl_holder: u32, _prev: u32) {}
}

/// `WipeOutRecoverControl_Exit` 0x108280
pub fn wipeout_recover_control_exit(
    mem: &mut dyn SndMem,
    hooks: &mut dyn BoarderX3vHooks,
    ctrl: u32,
) {
    let bdr = r32(mem, ctrl);
    hooks.boarder_start_disappointed(mem, bdr, 1);
}

/// `AirMotion_Enter` 0x108310
pub fn air_motion_enter(mem: &mut dyn SndMem, hooks: &mut dyn BoarderX3vHooks, motion: u32) {
    let bdr = r32(mem, motion.wrapping_add(0x20));
    hooks.air_predict_at_takeoff(mem, bdr.wrapping_add(0x57b0));
    let bdr = r32(mem, motion.wrapping_add(0x20));
    let sfx = r32(mem, G_SFX_SYS);
    let is_13 = if r32(mem, bdr.wrapping_add(0x428)) == 0x0d { 1 } else { 0 };
    w32(mem, bdr.wrapping_add(0x1e4), 0x1a);
    w32(mem, bdr.wrapping_add(0x1e8), 0);
    w32(mem, bdr.wrapping_add(0x1ec), 0);
    hooks.sfx_on_air_enter(mem, sfx, bdr, is_13);
}

/// `AirMotion_Exit` 0x108368
pub fn air_motion_exit(mem: &mut dyn SndMem, motion: u32) {
    let bdr = r32(mem, motion.wrapping_add(0x20));
    w32(mem, bdr.wrapping_add(0x138), 0);
    w32(mem, bdr.wrapping_add(0x13c), 0);
}

/// `GroundMotion_Enter` 0x109858
pub fn ground_motion_enter(mem: &mut dyn SndMem, hooks: &mut dyn BoarderX3vHooks, motion: u32) {
    let bdr = r32(mem, motion.wrapping_add(0x0c));
    let sfx = r32(mem, G_SFX_SYS);
    w32(mem, motion.wrapping_add(8), 0);
    w32(mem, bdr.wrapping_add(0x1dc), 0);
    hooks.sfx_unmute_rider_loops(mem, sfx, bdr);
}

/// `GroundMotion_Exit` 0x10aec8
pub fn ground_motion_exit(mem: &mut dyn SndMem, motion: u32) {
    let bdr = r32(mem, motion.wrapping_add(0x0c));
    w32(mem, bdr.wrapping_add(0x1cc), 0);
}

/// `RailSlideMotion_Enter` 0x10b068
pub fn rail_slide_motion_enter(mem: &mut dyn SndMem, motion: u32) {
    let bdr = r32(mem, motion.wrapping_add(0x10));
    w32(mem, motion.wrapping_add(8), 0);
    w32(mem, motion.wrapping_add(0x0c), 0);
    w32(mem, bdr.wrapping_add(0x288), 0x3fd5_5555);
    w32(mem, bdr.wrapping_add(0x28c), 0);
}

/// `RailSlideMotion_Exit` 0x10b090
pub fn rail_slide_motion_exit(mem: &mut dyn SndMem, motion: u32) {
    let bdr = r32(mem, motion.wrapping_add(0x10));
    w32(mem, bdr.wrapping_add(0x284), 0xbe80_0000); // -0.25f
    w32(mem, bdr.wrapping_add(0x288), 0x3fd5_5555);
    w32(mem, bdr.wrapping_add(0x28c), 0x3f80_0000); // 1.0f
}

/// `WipeOutRecoverMotion_Enter` 0x110260
pub fn wipeout_recover_motion_enter(
    mem: &mut dyn SndMem,
    hooks: &mut dyn BoarderX3vHooks,
    motion: u32,
) {
    let bdr = r32(mem, motion.wrapping_add(0x0c));
    hooks.boarder_probe_ground(mem, bdr);
    w32(mem, motion.wrapping_add(8), 0);
}

/// `WipeOutRecoverMotion_Exit` 0x110290
pub fn wipeout_recover_motion_exit(
    mem: &mut dyn SndMem,
    hooks: &mut dyn BoarderX3vHooks,
    motion: u32,
) {
    let bdr = r32(mem, motion.wrapping_add(0x0c));
    hooks.boarder_probe_ground(mem, bdr);
    let bdr = r32(mem, motion.wrapping_add(0x0c));
    let sfx = r32(mem, G_SFX_SYS);
    w32(mem, motion.wrapping_add(8), 0);
    hooks.sfx_unmute_rider_loops(mem, sfx, bdr);
}

/// `cBoarder::cBoarder` 0x116828
pub fn boarder_construct(mem: &mut dyn SndMem, hooks: &mut dyn BoarderX3vHooks, this: u32) -> u32 {
    w32(mem, this, VTABLE_BASE);
    hooks.boarder_init_ease_records(mem, this.wrapping_add(0x10));

    w32(mem, this, VTABLE_BOARDER);
    hooks.coll_body_construct(mem, this.wrapping_add(0x470));
    hooks.broadphase_proxy_init(mem, this.wrapping_add(0x700));
    hooks.rider_skin_init(mem, this.wrapping_add(0x79c));
    hooks.anim_ctl_construct(mem, this.wrapping_add(0x46c0));
    hooks.bdr_load_construct_shape_list(mem, this.wrapping_add(0x4838));
    hooks.air_predict_init(mem, this.wrapping_add(0x57b0));
    hooks.score_init(mem, this.wrapping_add(0x5820));

    wvec4(mem, this.wrapping_add(0x140), [0.0, 0.0, 0.0, 1.0]);
    wvec4(mem, this.wrapping_add(0x150), [0.0, 0.0, 0.0, 0.0]);
    w32(mem, this.wrapping_add(0x5810), this); // (this+0x57b0)+0x60
    w32(mem, this.wrapping_add(0x1c8), 0);
    hooks.coll_body_set_skeleton(mem, this.wrapping_add(0x470), this.wrapping_add(0x4ae0));

    w32(mem, this.wrapping_add(0x448), 0x3f80_0000); // 1.0f
    w32(mem, this.wrapping_add(0x5ae8), 0xffff_ffff);
    w32(mem, this.wrapping_add(0x38), 0xffff_ffff);
    w32(mem, this.wrapping_add(0x3c), 0);
    w32(mem, this.wrapping_add(0x44c), 0);
    w32(mem, this.wrapping_add(0x5ae4), 0);
    w32(mem, this.wrapping_add(0x5af0), 0);
    this
}

/// `Boarder_ResetSkin` 0x116a18
pub fn boarder_reset_skin(
    mem: &mut dyn SndMem,
    hooks: &mut dyn BoarderX3vHooks,
    bdr: u32,
    reset_anim: u32,
) {
    hooks.rider_skin_reset(mem, bdr.wrapping_add(0x79c));
    if reset_anim != 0 {
        hooks.anim_ctl_reset(mem, bdr.wrapping_add(0x46c0));
    }
}

/// `Boarder_SetRiderInfo` 0x116a68
pub fn boarder_set_rider_info(mem: &mut dyn SndMem, bdr: u32, a1: u32, stats: u32) {
    let goofy = r32(mem, stats.wrapping_add(0x40));
    let char_type = r32(mem, stats.wrapping_add(0x44));
    w32(mem, bdr.wrapping_add(0x1b8), goofy);
    w32(mem, bdr.wrapping_add(0x460), a1);
    w32(mem, bdr.wrapping_add(0x420), char_type);
    w32(mem, bdr.wrapping_add(0x464), stats);
}

/// `Boarder_InitSkinMem` 0x116a88
pub fn boarder_init_skin_mem(
    mem: &mut dyn SndMem,
    hooks: &mut dyn BoarderX3vHooks,
    bdr: u32,
    is_small: u32,
) {
    let skin = bdr.wrapping_add(0x79c);
    if is_small != 0 {
        hooks.rider_skin_init_mem(mem, skin, 0x0005_0910, 0x1388);
    } else {
        hooks.rider_skin_init_mem(mem, skin, 0x0009_27c0, 0x4e20);
    }
}

/// `cBoarder::vf8_116ab8` 0x116ab8
pub fn boarder_vf8_reset_for_race(
    mem: &mut dyn SndMem,
    hooks: &mut dyn BoarderX3vHooks,
    bdr: u32,
) {
    wvec4(mem, bdr.wrapping_add(0x2f0), [0.0, 0.0, 0.0, 0.0]);
    w32(mem, bdr.wrapping_add(0x448), 0x3f80_0000);
    w32(mem, bdr.wrapping_add(0x104), 0);
    w32(mem, bdr.wrapping_add(0x108), 0);
    w32(mem, bdr.wrapping_add(0x2e4), 0);
    w32(mem, bdr.wrapping_add(0x300), 0);
    w32(mem, bdr.wrapping_add(0x1d8), 0);
    w32(mem, bdr.wrapping_add(0x28c), 0x3f80_0000);
    w32(mem, bdr.wrapping_add(0x284), 0x3f80_0000);
    w32(mem, bdr.wrapping_add(0x288), 0);
    w32(mem, bdr.wrapping_add(0x304), 0);
    w32(mem, bdr.wrapping_add(0x29c), 0);
    w32(mem, bdr.wrapping_add(0x384), 0);
    w32(mem, bdr.wrapping_add(0x388), 0);

    hooks.boarder_start_celebrate(mem, bdr, 0, 0.0f32);
    hooks.boarder_start_disappointed(mem, bdr, 0);
    hooks.anim_ctl_reset(mem, bdr.wrapping_add(0x46c0));

    // Copy 50 64-byte matrices from gMat_Identity (0x346440) into bdr+0x4ae0
    let mut tmpl = [0u32; 16];
    for j in 0..16 {
        tmpl[j] = r32(mem, G_MAT_IDENTITY.wrapping_add((j as u32) * 4));
    }
    for i in 0..50u32 {
        let dst = bdr.wrapping_add(0x4ae0).wrapping_add(i * 0x40);
        for j in 0..16u32 {
            w32(mem, dst.wrapping_add(j * 4), tmpl[j as usize]);
        }
    }

    let p4494 = r32(mem, bdr.wrapping_add(0x4494));
    let skel = if p4494 != 0 { r32(mem, p4494.wrapping_add(4)) } else { 0 };
    hooks.coll_body_set_skeleton(mem, bdr.wrapping_add(0x470), skel);
    let stats = r32(mem, bdr.wrapping_add(0x464));
    let mass = rf32(mem, stats.wrapping_add(0x60));
    hooks.coll_body_init_rider(mem, bdr.wrapping_add(0x470), mass);

    w32(mem, bdr.wrapping_add(0x43c), 0);
    w32(mem, bdr.wrapping_add(0x430), 0);
    w16(mem, bdr.wrapping_add(0x434), 0);
    w16(mem, bdr.wrapping_add(0x436), 0);
    w32(mem, bdr.wrapping_add(0x438), 0);
    w32(mem, bdr.wrapping_add(0x424), 0);
    w32(mem, bdr.wrapping_add(0x428), 0);
    w16(mem, bdr.wrapping_add(0x444), 0xffff);
    w16(mem, bdr.wrapping_add(0x440), 0xffff);
    w16(mem, bdr.wrapping_add(0x442), 0xffff);

    let path = r32(mem, bdr.wrapping_add(0x57a4));
    let dir = hooks.aip_get_direction_at_distance(mem, path, 0.0f32);
    let yaw = if dir[0] == 0.0f32 {
        if dir[1] == 0.0f32 {
            dir[1]
        } else if 0.0f32 <= dir[1] {
            HALF_PI
        } else {
            NEG_HALF_PI
        }
    } else {
        let mut a = hooks.math_atan(dir[1] / dir[0]);
        if dir[0] < 0.0f32 {
            if 0.0f32 < dir[1] {
                a += PI;
            } else {
                a -= PI;
            }
        }
        a
    };

    let path = r32(mem, bdr.wrapping_add(0x57a4));
    let base_pos = [
        rf32(mem, path.wrapping_add(0x0c)),
        rf32(mem, path.wrapping_add(0x10)),
        rf32(mem, path.wrapping_add(0x14)),
        1.0f32,
    ];
    let start_off = hooks.boarder_start_line_offset(mem, bdr);
    let scaled = [
        dir[0] * start_off,
        dir[1] * start_off,
        dir[2] * start_off,
        dir[3] * start_off,
    ];
    let place_pos = [
        base_pos[0] + scaled[0],
        base_pos[1] + scaled[1],
        base_pos[2] + scaled[2],
        base_pos[3] + scaled[3],
    ];
    hooks.boarder_place_at(mem, bdr, place_pos, [0.0; 4], 0, yaw, 0.0f32);

    if r32(mem, bdr.wrapping_add(0x79c + 0x3f14)) != 0 {
        hooks.boarder_update_pose(mem, bdr);
    }
    hooks.boarder_set_motion(mem, bdr, 4);
    hooks.boarder_set_state(mem, bdr, 1);

    let app = r32(mem, G_APP);
    let game = r32(mem, app.wrapping_add(0x730));
    let race_time = r32(mem, game.wrapping_add(0x78));
    w32(mem, bdr.wrapping_add(0x1e4), 0x1a);
    w32(mem, bdr.wrapping_add(0x1e8), 0);
    w32(mem, bdr.wrapping_add(0x1ec), 0);
    w32(mem, bdr.wrapping_add(0x18), race_time);

    for i in 0..6u32 {
        let off = i * 0x20;
        w32(mem, bdr.wrapping_add(0x48 + off), 0);
        w32(mem, bdr.wrapping_add(0x40 + off), 0x5015_02f9);
        w32(mem, bdr.wrapping_add(0x4c + off), 0);
        w32(mem, bdr.wrapping_add(0x44 + off), 0);

        let st = r32(mem, bdr.wrapping_add(0x464));
        let b0 = r8(mem, st.wrapping_add(0x20 + i * 4));
        let b1 = r8(mem, st.wrapping_add(0x21 + i * 4));
        let b2 = r8(mem, st.wrapping_add(0x22 + i * 4));
        let b3 = r8(mem, st.wrapping_add(0x23 + i * 4));
        let slot = bdr.wrapping_add(0x50 + off);
        w8(mem, slot.wrapping_add(4), b0);
        w8(mem, slot, b0);
        w8(mem, slot.wrapping_add(1), b1);
        w8(mem, slot.wrapping_add(2), b2);
        w8(mem, slot.wrapping_add(3), 0);
        w8(mem, slot.wrapping_add(5), b3);
        w16(mem, slot.wrapping_add(6), 0);
        w16(mem, slot.wrapping_add(8), 0);
        w16(mem, slot.wrapping_add(10), 0);
        w32(mem, bdr.wrapping_add(0x5c + off), 0);
    }

    let pos = rvec4(mem, bdr.wrapping_add(0x140));
    let app = r32(mem, G_APP);
    let game = r32(mem, app.wrapping_add(0x730));
    let cfg = r32(mem, game.wrapping_add(0x24)).wrapping_add(0x64);
    let st = r32(mem, bdr.wrapping_add(0x464));
    let cfg1c = r32(mem, cfg.wrapping_add(0x1c));
    let cfg20 = r32(mem, cfg.wrapping_add(0x20));
    let st40 = r32(mem, st.wrapping_add(0x40));
    w32(mem, bdr.wrapping_add(0x1cc), 0);
    w32(mem, bdr.wrapping_add(0x118), 0);
    w32(mem, bdr.wrapping_add(0x294), cfg1c);
    w32(mem, bdr.wrapping_add(0x290), 1);
    wvec4(mem, bdr.wrapping_add(0x2d0), pos);
    w32(mem, bdr.wrapping_add(0x298), cfg20);
    wf32(mem, bdr.wrapping_add(0x450), pos[0]);
    wf32(mem, bdr.wrapping_add(0x454), pos[1]);
    wf32(mem, bdr.wrapping_add(0x458), pos[2]);
    w32(mem, bdr.wrapping_add(0x1b4), st40);
    w32(mem, bdr.wrapping_add(0x16c), 0xffff_ffff);
    w32(mem, bdr.wrapping_add(0x42c), 0xffff_ffff);
    w32(mem, bdr.wrapping_add(0x10c), 0xffff_ffff);
    w32(mem, bdr.wrapping_add(0x110), 0);
    w32(mem, bdr.wrapping_add(0x12c), 0x3f80_0000);
    w32(mem, bdr.wrapping_add(0x130), 0);
    w32(mem, bdr.wrapping_add(0x100), 0xffff_ffff);
    w32(mem, bdr.wrapping_add(0x134), 0);
    w32(mem, bdr.wrapping_add(0x138), 0);
    w32(mem, bdr.wrapping_add(0x13c), 0);
    w32(mem, bdr.wrapping_add(0x308), 0);
    w32(mem, bdr.wrapping_add(0x30c), 0);
    w32(mem, bdr.wrapping_add(0x164), 0);
    w32(mem, bdr.wrapping_add(0x168), 0);
    w32(mem, bdr.wrapping_add(0x418), 0xffff_ffff);

    let main_path = r32(mem, bdr.wrapping_add(0x57a0));
    let total_len = r32(mem, main_path.wrapping_add(0x38));
    w32(mem, bdr.wrapping_add(0x378), total_len);
    wvec4(mem, bdr.wrapping_add(0x350), [0.0, 0.0, 0.0, 1.0]);
    w32(mem, bdr.wrapping_add(0x374), total_len);
    wvec4(mem, bdr.wrapping_add(0x360), [0.0, 0.0, 0.0, 1.0]);
    w32(mem, bdr.wrapping_add(0x37c), 0);

    if r32(mem, G_CAREER_COURSE) == 8 {
        let mut idx = 0i32;
        loop {
            let count = r32(mem, G_AIPATH_SET.wrapping_add(8)) as i32;
            if idx >= count {
                break;
            }
            let arr = r32(mem, G_AIPATH_SET.wrapping_add(0x0c));
            let elem = arr.wrapping_add((idx as u32).wrapping_mul(0x3c));
            let ev = hooks.aipath_find_event(mem, elem, 0x0d);
            if ev != 0 {
                let d = rf32(mem, elem.wrapping_add(0x38)) - rf32(mem, ev.wrapping_add(8));
                wf32(mem, bdr.wrapping_add(0x37c), d);
                break;
            }
            idx += 1;
        }
        w32(mem, bdr.wrapping_add(0x114), 4);
    } else {
        w32(mem, bdr.wrapping_add(0x114), 0);
    }

    hooks.boarder_update_race_line_progress(mem, bdr);
    let rem = rf32(mem, bdr.wrapping_add(0x374));
    wf32(mem, bdr.wrapping_add(0x380), rem);
    if r32(mem, G_CAREER_COURSE) == 8 {
        let mp = hooks.aipath_set_get_main_path(mem, G_AIPATH_SET);
        let lap_len = rf32(mem, mp.wrapping_add(0x38));
        let cur = rf32(mem, bdr.wrapping_add(0x380));
        wf32(mem, bdr.wrapping_add(0x380), cur + lap_len * 3.0f32);
    }

    let st = r32(mem, bdr.wrapping_add(0x464));
    let st70 = r32(mem, st.wrapping_add(0x70));
    w32(mem, bdr.wrapping_add(0x20), 0);
    w32(mem, bdr.wrapping_add(0x1c), st70);
    w32(mem, bdr.wrapping_add(0x24), 0);
    let rval = hooks.rand_fx() & 3;
    w32(mem, bdr.wrapping_add(0x28), rval);

    hooks.air_predict_reset(mem, bdr.wrapping_add(0x57b0));
    hooks.score_bank_points(mem, bdr.wrapping_add(0x5820));
    hooks.score_reset(mem, bdr.wrapping_add(0x5820));
    w32(mem, bdr.wrapping_add(0x5820 + 0x24c), bdr);
    w32(mem, bdr.wrapping_add(0x1dc), 0);
}

/// `Boarder_ResetAnim` 0x117170
pub fn boarder_reset_anim(mem: &mut dyn SndMem, hooks: &mut dyn BoarderX3vHooks, bdr: u32) {
    w32(mem, bdr.wrapping_add(0x46e4), bdr);
    hooks.anim_ctl_reset(mem, bdr.wrapping_add(0x46c0));
}

/// `Boarder_UpdateAnimLayers` 0x117180
pub fn boarder_update_anim_layers(mem: &mut dyn SndMem, hooks: &mut dyn BoarderX3vHooks, bdr: u32) {
    hooks.anim_ctl_update_layers(mem, bdr.wrapping_add(0x46c0), 1.0f32);
}

/// `Boarder_FlushEndedClips` 0x117190
pub fn boarder_flush_ended_clips(mem: &mut dyn SndMem, hooks: &mut dyn BoarderX3vHooks, bdr: u32) {
    hooks.anim_ctl_flush_ended_clips(mem, bdr.wrapping_add(0x46c0));
}

/// `Boarder_SetRestartPoint` 0x118068
pub fn boarder_set_restart_point(mem: &mut dyn SndMem, bdr: u32, main_path: u32, cur_path: u32) {
    w32(mem, bdr.wrapping_add(0x57a0), main_path);
    w32(mem, bdr.wrapping_add(0x3c4), 0xffff_ffff);
    w32(mem, bdr.wrapping_add(0x57a4), cur_path);
    w32(mem, bdr.wrapping_add(0x344), 0);
    w32(mem, bdr.wrapping_add(0x340), 0);
    w32(mem, bdr.wrapping_add(0x348), 0);
    w32(mem, bdr.wrapping_add(0x3a4), 0xffff_ffff);
}

/// `Boarder_ChoosePathAhead` 0x118830
pub fn boarder_choose_path_ahead(
    mem: &mut dyn SndMem,
    hooks: &mut dyn BoarderX3vHooks,
    bdr: u32,
    force_switch: u32,
) {
    let vel = rvec4(mem, bdr.wrapping_add(0x150));
    let u = norm4(vel);
    let scaled = [u[0] * 800.0f32, u[1] * 800.0f32, u[2] * 800.0f32, u[3] * 800.0f32];
    let pos = rvec4(mem, bdr.wrapping_add(0x140));
    let ahead = [
        pos[0] + scaled[0],
        pos[1] + scaled[1],
        pos[2] + scaled[2],
        pos[3] + scaled[3],
    ];

    let mut best_dist = f32::from_bits(0x7cf0_bdc2);
    let mut best_line = 0u32;
    let mut pref = 50i32;

    if r32(mem, bdr.wrapping_add(0x41c)) == 0 {
        let ct = r32(mem, bdr.wrapping_add(0x420));
        if ct == 2 {
            if r32(mem, bdr.wrapping_add(0x110)) == 0 {
                pref = 0;
            } else if rf32(mem, bdr.wrapping_add(0x1c)) < 0.0f32 {
                pref = 100;
            }
        } else if ct == 0 {
            if rf32(mem, bdr.wrapping_add(0x1c)) < f32::from_bits(0x3dd3_b6e3) {
                pref = 100;
            } else if r32(mem, bdr.wrapping_add(0x110)).wrapping_sub(2) <= 1 {
                pref = 0;
            }
        } else if rf32(mem, bdr.wrapping_add(0x1c)) < f32::from_bits(0x3e9f_ad4c) {
            pref = 100;
        } else if r32(mem, bdr.wrapping_add(0x110)).wrapping_sub(3) <= 1 {
            pref = 0;
        }

        let vt = r32(mem, bdr);
        let adj = r16(mem, vt.wrapping_add(0x70)) as i32 as u32;
        let fp = r32(mem, vt.wrapping_add(0x74));
        let skill = hooks.vcall_70(mem, fp, bdr.wrapping_add(adj));
        let rnd = hooks.rand_game() % 100;
        let thresh = (skill * 100.0f32) as u32;
        if thresh < rnd {
            pref = 50;
        }
    }

    let lines = hooks.aip_sort_lines_by_distance(mem, G_AIPATH_SET, ahead, 6, 0);
    for line in lines {
        if line == r32(mem, bdr.wrapping_add(0x57a4)) && force_switch != 0 {
            continue;
        }
        let (dist, proj) = hooks.aip_project_onto_path(mem, line, ahead);
        let len = hooks.aip_get_path_length(mem, line);
        if len - 200.0f32 < dist {
            continue;
        }
        let pos_ahead = hooks.aip_get_position_at_distance(mem, line, dist + 800.0f32, 0);
        let d_ahead = [
            ahead[0] - pos_ahead[0],
            ahead[1] - pos_ahead[1],
            ahead[2] - pos_ahead[2],
            ahead[3] - pos_ahead[3],
        ];
        let p_now = rvec4(mem, bdr.wrapping_add(0x140));
        let d_proj = [
            p_now[0] - proj[0],
            p_now[1] - proj[1],
            p_now[2] - proj[2],
            p_now[3] - proj[3],
        ];
        let mut score = dot4(d_proj, d_proj) + dot4(d_ahead, d_ahead);
        if r32(mem, bdr.wrapping_add(0x41c)) == 0 {
            let line_pref = r32(mem, line.wrapping_add(0x38)) as i32;
            let diff = line_pref.wrapping_sub(pref).abs();
            let bonus = (100i32.wrapping_sub(diff) as f32) * f32::from_bits(0x46b5_26b7);
            score -= bonus;
        }
        if score < best_dist {
            best_dist = score;
            best_line = if line == r32(mem, bdr.wrapping_add(0x57a4)) {
                0
            } else {
                line
            };
        }
    }

    if best_line != 0 {
        w32(mem, bdr.wrapping_add(0x57a4), best_line);
        w32(mem, bdr.wrapping_add(0x3a4), 0xffff_ffff);
        let d = hooks.aip_project_onto_path_from(
            mem,
            best_line,
            bdr.wrapping_add(0x140),
            bdr.wrapping_add(0x350),
            bdr.wrapping_add(0x348),
            bdr.wrapping_add(0x390),
        );
        wf32(mem, bdr.wrapping_add(0x344), d);
        let cur_line = r32(mem, bdr.wrapping_add(0x57a4));
        let p_far = hooks.aip_get_position_at_distance(mem, cur_line, d + 800.0f32, 0);
        wvec4(mem, bdr.wrapping_add(0x360), p_far);
        let d_saved = rf32(mem, bdr.wrapping_add(0x344));
        wf32(mem, bdr.wrapping_add(0x340), d_saved);
    }
}

/// `Boarder_StartReset` 0x119be0
pub fn boarder_start_reset(
    mem: &mut dyn SndMem,
    hooks: &mut dyn BoarderX3vHooks,
    bdr: u32,
    mut delay: f32,
    fade_time: f32,
) {
    if (r32(mem, bdr.wrapping_add(0x418)) as i32) >= 0 {
        return;
    }
    let path = r32(mem, bdr.wrapping_add(0x57a4));
    let dist = rf32(mem, bdr.wrapping_add(0x344));
    if hooks.aip_can_reset_at(mem, path, dist) == 0 {
        return;
    }
    if delay < 0.0f32 {
        delay = 0.0f32;
    }
    let render = r32(mem, bdr.wrapping_add(0x5ae0));
    wf32(mem, render.wrapping_add(0x81c), fade_time);
    wf32(mem, render.wrapping_add(0x820), delay);
    w32(mem, render.wrapping_add(0x824), 0xffff_ffff);
    hooks.boarder_set_motion(mem, bdr, 4);
    hooks.boarder_set_state(mem, bdr, 0x16);
}

/// `cBoarder::EmitBrakeSpray` 0x11a798
pub fn boarder_emit_brake_spray(mem: &mut dyn SndMem, hooks: &mut dyn BoarderX3vHooks, bdr: u32) {
    let render = r32(mem, bdr.wrapping_add(0x5ae0));
    hooks.boarder_emit_brake_spray(mem, render);
}

/// `Boarder_ResetRender` 0x11a7a8
pub fn boarder_reset_render(mem: &mut dyn SndMem, hooks: &mut dyn BoarderX3vHooks, bdr: u32) {
    let render = r32(mem, bdr.wrapping_add(0x5ae0));
    hooks.boarder_render_reset(mem, render);
}

/// `Boarder_Freeze` 0x11afa8
pub fn boarder_freeze(mem: &mut dyn SndMem, hooks: &mut dyn BoarderX3vHooks, bdr: u32) {
    hooks.anim_ctl_reset(mem, bdr.wrapping_add(0x46c0));
    hooks.boarder_set_state(mem, bdr, 1);
    hooks.boarder_set_motion(mem, bdr, 4);
}

/// `Boarder_StartLessonWait` 0x11afe8
pub fn boarder_start_lesson_wait(mem: &mut dyn SndMem, hooks: &mut dyn BoarderX3vHooks, bdr: u32) {
    hooks.boarder_set_state(mem, bdr, 0x15);
    hooks.boarder_place_at_start(mem, bdr, 0);
}

/// `Boarder_ChangeMotionState` 0x11c648
pub fn boarder_change_motion_state(
    mem: &mut dyn SndMem,
    hooks: &mut dyn BoarderX3vHooks,
    ctrl_holder: u32,
    new_motion: u32,
) {
    let bdr = r32(mem, ctrl_holder);
    let cur = r32(mem, bdr.wrapping_add(0x424));
    if new_motion == cur {
        return;
    }
    hooks.boarder_exit_motion_state(mem, ctrl_holder);
    let bdr = r32(mem, ctrl_holder);
    let prev = r32(mem, bdr.wrapping_add(0x424));
    w32(mem, bdr.wrapping_add(0x424), new_motion);
    hooks.boarder_enter_motion_state(mem, ctrl_holder, prev);
}
