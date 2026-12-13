//! 1:1 ports of the first 25 of 98 remaining `ported` `boarder` functions
//! (`0x1000b8..0x108110`, `SLUS_203.26`), checked bit-for-bit against the
//! R5900 runner in `tests/boarder_x3u_tail.rs` (board row `X3u`).

use crate::libsnd_dsp::SndMem;

pub const G_APP: u32 = 0x0033_7c58;
pub const STR_RACE_STARTED: u32 = 0x0036_0630;

const PI: f32 = f32::from_bits(0x4049_0fdb);
const TWO_PI: f32 = f32::from_bits(0x40c9_0fdb);
const HALF_PI: f32 = f32::from_bits(0x3fc9_0fdb);
const NEG_HALF_PI: f32 = f32::from_bits(0xbfc9_0fdb);
const INV_TWO_PI: f32 = f32::from_bits(0x3e22_f983);

#[inline]
fn r8(mem: &dyn SndMem, addr: u32) -> u8 {
    mem.r8(addr)
}
#[inline]
fn r16(mem: &dyn SndMem, addr: u32) -> i16 {
    mem.r16(addr) as i16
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
fn negf32(mem: &mut dyn SndMem, addr: u32) {
    let v = r32(mem, addr) ^ 0x8000_0000;
    w32(mem, addr, v);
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
fn dot4(a: [f32; 4], b: [f32; 4]) -> f32 {
    ((a[0] * b[0] + a[1] * b[1]) + a[2] * b[2]) + a[3] * b[3]
}
#[inline]
fn norm4(v: [f32; 4]) -> [f32; 4] {
    let inv = 1.0f32 / dot4(v, v).sqrt();
    [v[0] * inv, v[1] * inv, v[2] * inv, v[3] * inv]
}
#[inline]
fn zero_triple(mem: &mut dyn SndMem, base: u32) {
    w32(mem, base.wrapping_add(8), 0);
    w32(mem, base, 0);
    w32(mem, base.wrapping_add(4), 0);
}
#[inline]
fn wrap_const(angle: f32, x: f32) -> f32 {
    let mut f = (x as i32) as f32;
    if x < f {
        f -= 1.0;
    }
    angle - f * TWO_PI
}

/// External call hooks for `X3u` boarder control/state functions.
pub trait BoarderX3uHooks {
    fn boarder_update_boost(&mut self, _mem: &mut dyn SndMem, _bdr: u32, _a1: u32, _a2: u32) {}
    fn boarder_rotate_about_axis(&mut self, _mem: &mut dyn SndMem, _bdr: u32, _axis: u32, _angle: f32) {}
    fn boarder_set_brake_target(&mut self, _mem: &mut dyn SndMem, _bdr: u32, _target: f32) {}
    fn anim_ctl_get_clip(&mut self, _mem: &mut dyn SndMem, _anim: u32, _layer: u32) -> u32 {
        0
    }
    fn anim_ctl_play_clip(
        &mut self,
        _mem: &mut dyn SndMem,
        _anim: u32,
        _clip: u32,
        _a2: u32,
        _a3: u32,
    ) {
    }
    fn anim_ctl_blend_out_all(&mut self, _mem: &mut dyn SndMem, _anim: u32) {}
    fn anim_ctl_turn_all_layers(&mut self, _mem: &mut dyn SndMem, _anim: u32, _angle: f32) {}
    fn anim_ctl_set_all_layers_stance(&mut self, _mem: &mut dyn SndMem, _anim: u32, _stance: u32) {}
    fn score_update_spin(&mut self, _mem: &mut dyn SndMem, _score: u32, _spin: u32) {}
    fn cam_script_start(&mut self, _mem: &mut dyn SndMem, _cam: u32, _name: u32, _a2: u32) {}
    fn hud_hide_item(&mut self, _mem: &mut dyn SndMem, _hud: u32, _item: u32, _player: u32) {}
    fn vcall_98(&mut self, _mem: &mut dyn SndMem, _fp: u32, _this: u32) {}
}

/// `NaturalAirControl_Enter` 0x1000b8
pub fn natural_air_control_enter(mem: &mut dyn SndMem, ctrl: u32) {
    let bdr = r32(mem, ctrl.wrapping_add(0x0c));
    w32(mem, bdr.wrapping_add(0x200), 0x4080_0000); // 4.0f
    w32(mem, bdr.wrapping_add(0x204), 0);
    let v = r32(mem, bdr.wrapping_add(0x214));
    w32(mem, ctrl.wrapping_add(8), v);
}

/// `SpinState_PlayExitClip` 0x102800
pub fn spin_state_play_exit_clip(
    mem: &mut dyn SndMem,
    hooks: &mut dyn BoarderX3uHooks,
    state: u32,
) {
    let bdr = r32(mem, state.wrapping_add(0x70));
    let stats = r32(mem, bdr.wrapping_add(0x464));
    let anim = bdr.wrapping_add(0x46c0);
    let stat_byte = r8(mem, stats.wrapping_add(0x1a)) as u32 as f32;
    let rate = (stat_byte * f32::from_bits(0x3f2c_96f0)) * f32::from_bits(0x3b80_8081)
        + f32::from_bits(0x3f0b_7f7a);
    wf32(mem, anim.wrapping_add(0x18), rate);

    let clip = hooks.anim_ctl_get_clip(mem, anim, 0);
    let exit_clip = match clip {
        0x226 | 0x22e | 0x273 | 0x277 => Some(0x236),
        0x227 | 0x22f | 0x272 | 0x276 => Some(0x237),
        0x228 | 0x230 => Some(0x238),
        0x229 | 0x231 => Some(0x239),
        0x22a | 0x232 => Some(0x23a),
        0x22b | 0x233 => Some(0x23b),
        0x22c | 0x234 | 0x271 | 0x275 => Some(0x23c),
        0x22d | 0x235 | 0x270 | 0x274 => Some(0x23d),
        _ => None,
    };
    if let Some(c) = exit_clip {
        let bdr2 = r32(mem, state.wrapping_add(0x70));
        hooks.anim_ctl_play_clip(mem, bdr2.wrapping_add(0x46c0), c, 0, 5);
    }
    let bdr3 = r32(mem, state.wrapping_add(0x70));
    w32(mem, bdr3.wrapping_add(0x46d8), 0x3f80_0000); // 1.0f
}

/// `CruiseControl_Enter` 0x102fb0
pub fn cruise_control_enter(mem: &mut dyn SndMem, ctrl: u32) {
    let bdr = r32(mem, ctrl.wrapping_add(0x14));
    w32(mem, ctrl.wrapping_add(0x10), 0);
    w32(mem, bdr.wrapping_add(0x1dc), 0);
    w32(mem, ctrl.wrapping_add(8), 0);
    w32(mem, ctrl.wrapping_add(0x0c), 0);
}

/// `CruiseControl_Exit` 0x1033c0
pub fn cruise_control_exit(mem: &mut dyn SndMem, hooks: &mut dyn BoarderX3uHooks, ctrl: u32) {
    let bdr = r32(mem, ctrl.wrapping_add(0x14));
    hooks.boarder_update_boost(mem, bdr, 0, 0);
}

/// `ChangeFakieControl_Enter` 0x103eb8
pub fn change_fakie_control_enter(
    mem: &mut dyn SndMem,
    hooks: &mut dyn BoarderX3uHooks,
    ctrl: u32,
) {
    let bdr = r32(mem, ctrl);
    let new_stance = r32(mem, bdr.wrapping_add(0x1b4)) ^ 1;
    w32(mem, bdr.wrapping_add(0x1b4), new_stance);
    hooks.boarder_rotate_about_axis(mem, bdr, bdr.wrapping_add(0x1a0), PI);

    let bdr = r32(mem, ctrl);
    hooks.anim_ctl_turn_all_layers(mem, bdr.wrapping_add(0x46c0), PI);

    let bdr = r32(mem, ctrl);
    let stance = r32(mem, bdr.wrapping_add(0x1b4));
    let f4 = if stance != 0 { PI } else { 0.0f32 };
    let anim = bdr.wrapping_add(0x46c0);
    let x = f4 * INV_TWO_PI + 0.5f32;
    let wrapped = wrap_const(f4, x);
    wf32(mem, anim.wrapping_add(0x20), wrapped);

    negf32(mem, bdr.wrapping_add(0x214));
    negf32(mem, bdr.wrapping_add(0x244));
    w32(mem, bdr.wrapping_add(0x26c), 0x4000_0000); // 2.0f
    w32(mem, bdr.wrapping_add(0x270), 0);

    if r32(mem, bdr.wrapping_add(0x420)) == 2 {
        let stats = r32(mem, bdr.wrapping_add(0x464));
        let goofy = r32(mem, stats.wrapping_add(0x40));
        let clip = if stance == goofy { 0x1ff } else { 0x200 };
        hooks.anim_ctl_play_clip(mem, anim, clip, 0, 5);
    } else {
        w32(mem, anim.wrapping_add(0x14), stance);
        hooks.anim_ctl_play_clip(mem, anim, 0x200, 0, 5);
    }
}

/// `ChangeFakieControl_Exit` 0x104178
pub fn change_fakie_control_exit(mem: &mut dyn SndMem, ctrl: u32) {
    let bdr = r32(mem, ctrl);
    zero_triple(mem, bdr.wrapping_add(0x1fc));
}

/// `BumpControl_Enter` 0x104190
pub fn bump_control_enter(mem: &mut dyn SndMem, ctrl: u32) {
    let bdr = r32(mem, ctrl.wrapping_add(0x10));
    w32(mem, bdr.wrapping_add(0x26c), 0x4000_0000); // 2.0f
    w32(mem, bdr.wrapping_add(0x270), 0);
}

/// `BumpControl_Exit` 0x104388
pub fn bump_control_exit(mem: &mut dyn SndMem, ctrl: u32) {
    let bdr = r32(mem, ctrl.wrapping_add(0x10));
    zero_triple(mem, bdr.wrapping_add(0x208));
    zero_triple(mem, bdr.wrapping_add(0x1fc));
    w32(mem, ctrl.wrapping_add(0x0c), 0);
    w32(mem, ctrl.wrapping_add(8), 0);
}

/// `FakieCruiseControl_Exit` 0x104688
pub fn fakie_cruise_control_exit(mem: &mut dyn SndMem, ctrl: u32) {
    let bdr = r32(mem, ctrl);
    zero_triple(mem, bdr.wrapping_add(0x1fc));
    zero_triple(mem, bdr.wrapping_add(0x208));
}

/// `LandHardControl_Exit` 0x104790
pub fn land_hard_control_exit(mem: &mut dyn SndMem, hooks: &mut dyn BoarderX3uHooks, ctrl: u32) {
    let bdr = r32(mem, ctrl);
    let vt = r32(mem, bdr);
    let adj = r16(mem, vt.wrapping_add(0x98)) as i32 as u32;
    let fp = r32(mem, vt.wrapping_add(0x9c));
    hooks.vcall_98(mem, fp, bdr.wrapping_add(adj));

    let bdr = r32(mem, ctrl);
    zero_triple(mem, bdr.wrapping_add(0x208));
    zero_triple(mem, bdr.wrapping_add(0x1fc));
    zero_triple(mem, bdr.wrapping_add(0x268));
}

/// `AirMotion_SetFallScale` 0x1049a0
pub fn air_motion_set_fall_scale(mem: &mut dyn SndMem, motion: u32, fall_vel: f32) {
    let mut s = fall_vel * f32::from_bits(0xb9eb_edfb);
    if s < 0.25f32 {
        s = 0.25f32;
    } else if 1.0f32 < s {
        s = 1.0f32;
    }
    wf32(mem, motion.wrapping_add(8), s);
}

/// `LandNormalControl_Enter` 0x1049f8
pub fn land_normal_control_enter(
    mem: &mut dyn SndMem,
    hooks: &mut dyn BoarderX3uHooks,
    ctrl: u32,
) {
    if !(0.25f32 < rf32(mem, ctrl.wrapping_add(8))) {
        return;
    }
    let bdr = r32(mem, ctrl.wrapping_add(0x0c));
    let mut mask = 0u32;
    for off in [3u32, 6, 10, 12, 4, 9, 11, 5, 7, 8, 1, 2] {
        let idx = r32(mem, bdr.wrapping_add(0x44d8)) as i32;
        if idx >= 0 {
            let slot = bdr
                .wrapping_add(0x79c)
                .wrapping_add((idx as u32).wrapping_mul(0x394));
            let base_bit = r32(mem, slot.wrapping_add(0x3b4));
            mask |= 1u32 << (base_bit.wrapping_add(off) & 31);
        }
    }
    w32(mem, bdr.wrapping_add(0x46dc), mask);

    let vel = rvec4(mem, bdr.wrapping_add(0x150));
    let u = norm4(vel);
    let up = rvec4(mem, bdr.wrapping_add(0x1a0));
    let d = dot4(u, up);
    // `Vec4_Scale` 0x102f50
    let proj = [up[0] * d, up[1] * d, up[2] * d, up[3] * d];

    let bdr = r32(mem, ctrl.wrapping_add(0x0c));
    let diff = [u[0] - proj[0], u[1] - proj[1], u[2] - proj[2], u[3] - proj[3]];
    let dir = norm4(diff);

    let fwd = rvec4(mem, bdr.wrapping_add(0x180));
    let dot_fwd = dot4(fwd, dir).abs();
    let clip = if f32::from_bits(0x3f5d_b22d) < dot_fwd {
        0x20c
    } else {
        let right = rvec4(mem, bdr.wrapping_add(0x190));
        let mut dot_right = dot4(right, dir);
        if r32(mem, bdr.wrapping_add(0x1b4)) != 0 {
            dot_right = -dot_right;
        }
        if 0.0f32 < dot_right { 0x20d } else { 0x20e }
    };
    hooks.anim_ctl_play_clip(mem, bdr.wrapping_add(0x46c0), clip, 0, 5);
    let bdr = r32(mem, ctrl.wrapping_add(0x0c));
    w32(mem, bdr.wrapping_add(0x46dc), 0xffff_ffff);
}

/// `LandNormalControl_Exit` 0x104e38
pub fn land_normal_control_exit(
    mem: &mut dyn SndMem,
    hooks: &mut dyn BoarderX3uHooks,
    ctrl: u32,
) {
    let bdr = r32(mem, ctrl.wrapping_add(0x0c));
    let vt = r32(mem, bdr);
    let adj = r16(mem, vt.wrapping_add(0x98)) as i32 as u32;
    let fp = r32(mem, vt.wrapping_add(0x9c));
    hooks.vcall_98(mem, fp, bdr.wrapping_add(adj));
}

/// `PrewindControl_Enter` 0x105070
pub fn prewind_control_enter(mem: &mut dyn SndMem, hooks: &mut dyn BoarderX3uHooks, ctrl: u32) {
    let bdr = r32(mem, ctrl.wrapping_add(0x0c));
    const RATE: u32 = 0x40d5_5555;
    w32(mem, bdr.wrapping_add(0x218), RATE);
    w32(mem, bdr.wrapping_add(0x21c), 0);
    w32(mem, bdr.wrapping_add(0x26c), RATE);
    w32(mem, bdr.wrapping_add(0x270), 0);
    w32(mem, bdr.wrapping_add(0x200), RATE);
    w32(mem, bdr.wrapping_add(0x204), 0);
    hooks.anim_ctl_blend_out_all(mem, bdr.wrapping_add(0x46c0));

    let bdr = r32(mem, ctrl.wrapping_add(0x0c));
    hooks.anim_ctl_play_clip(mem, bdr.wrapping_add(0x46c0), 0x217, 0, 5);
    w32(mem, ctrl.wrapping_add(8), 0);
}

/// `PrewindControl_Exit` 0x1055a8
pub fn prewind_control_exit(mem: &mut dyn SndMem, hooks: &mut dyn BoarderX3uHooks, ctrl: u32) {
    let bdr = r32(mem, ctrl.wrapping_add(0x0c));
    hooks.boarder_update_boost(mem, bdr, 0, 0);
    let bdr = r32(mem, ctrl.wrapping_add(0x0c));
    zero_triple(mem, bdr.wrapping_add(0x1fc));
}

/// `Gate2BaseControl_Enter` 0x105d80
pub fn gate2base_control_enter(mem: &mut dyn SndMem, hooks: &mut dyn BoarderX3uHooks, ctrl: u32) {
    let bdr = r32(mem, ctrl);
    let player_idx = r32(mem, bdr.wrapping_add(0x38)) as i32;
    if player_idx >= 0 {
        let app = r32(mem, G_APP);
        let game = r32(mem, app.wrapping_add(0x730));
        let cam = r32(
            mem,
            game.wrapping_add((player_idx as u32).wrapping_shl(7))
                .wrapping_add(0xa0),
        );
        hooks.cam_script_start(mem, cam, STR_RACE_STARTED, 0);
    }
}

/// `FinishLineControl_Enter` 0x106600
pub fn finish_line_control_enter(mem: &mut dyn SndMem, ctrl: u32) {
    let bdr = r32(mem, ctrl.wrapping_add(0x10));
    let vel = rvec4(mem, bdr.wrapping_add(0x150));
    let speed = dot4(vel, vel).sqrt();
    let slow = if f32::from_bits(0x438a_e38e) < speed { 0 } else { 1 };
    w32(mem, ctrl.wrapping_add(8), slow);
    w32(mem, ctrl.wrapping_add(0x0c), 0);
}

/// `ResetWaitControl_Exit` 0x106a48
pub fn reset_wait_control_exit(mem: &mut dyn SndMem, hooks: &mut dyn BoarderX3uHooks, ctrl: u32) {
    let bdr = r32(mem, ctrl.wrapping_add(0x18));
    let player_idx = r32(mem, bdr.wrapping_add(0x38)) as i32;
    w32(mem, bdr.wrapping_add(0x448), 0x3f80_0000); // 1.0f
    w32(mem, bdr.wrapping_add(0x44c), 0);
    if player_idx >= 0 {
        let app = r32(mem, G_APP);
        let game = r32(mem, app.wrapping_add(0x730));
        let hud = r32(mem, game.wrapping_add(0x38));
        hooks.hud_hide_item(mem, hud, 0x0c, player_idx as u32);
    }
}

/// `Boarder_OnClipQueued` 0x106dc0
pub fn boarder_on_clip_queued(_mem: &mut dyn SndMem, _bdr: u32) {}

/// `RailSlideControl_SwitchStance` 0x107fc8
pub fn rail_slide_control_switch_stance(
    mem: &mut dyn SndMem,
    hooks: &mut dyn BoarderX3uHooks,
    ctrl: u32,
) {
    let bdr = r32(mem, ctrl.wrapping_add(0x14));
    let new_stance = r32(mem, bdr.wrapping_add(0x1b4)) ^ 1;
    w32(mem, bdr.wrapping_add(0x1b4), new_stance);
    hooks.boarder_rotate_about_axis(mem, bdr, bdr.wrapping_add(0x1a0), PI);

    let bdr = r32(mem, ctrl.wrapping_add(0x14));
    negf32(mem, bdr.wrapping_add(0x214));
    negf32(mem, bdr.wrapping_add(0x244));
    negf32(mem, bdr.wrapping_add(0x27c));
    negf32(mem, bdr.wrapping_add(0x280));
    let st = r32(mem, bdr.wrapping_add(0x1b4));
    w32(mem, bdr.wrapping_add(0x46d4), st);
}

#[inline]
fn is_goofy_char2(mem: &dyn SndMem, bdr: u32) -> bool {
    if r32(mem, bdr.wrapping_add(0x420)) != 2 {
        return false;
    }
    let stats = r32(mem, bdr.wrapping_add(0x464));
    r32(mem, stats.wrapping_add(0x40)) != 0
}

/// `RailSlideControl_Enter` 0x106dc8
pub fn rail_slide_control_enter(
    mem: &mut dyn SndMem,
    hooks: &mut dyn BoarderX3uHooks,
    ctrl: u32,
) {
    w32(mem, ctrl.wrapping_add(8), 0);
    w32(mem, ctrl.wrapping_add(0x0c), 0);
    let bdr = r32(mem, ctrl.wrapping_add(0x14));
    hooks.score_update_spin(mem, bdr.wrapping_add(0x5820), 0);

    let bdr = r32(mem, ctrl.wrapping_add(0x14));
    hooks.boarder_set_brake_target(mem, bdr, 0.0f32);

    let bdr = r32(mem, ctrl.wrapping_add(0x14));
    w32(mem, ctrl.wrapping_add(0x10), 0);
    w32(mem, bdr.wrapping_add(0x1f4), 0x4055_5555);
    w32(mem, bdr.wrapping_add(0x1f8), 0);
    hooks.anim_ctl_blend_out_all(mem, bdr.wrapping_add(0x46c0));

    let bdr = r32(mem, ctrl.wrapping_add(0x14));
    if is_goofy_char2(mem, bdr) {
        let mode = r32(mem, bdr.wrapping_add(0x1dc));
        if mode == 2 {
            w32(mem, bdr.wrapping_add(0x1dc), 1);
        } else if mode == 1 {
            w32(mem, bdr.wrapping_add(0x1dc), 2);
        }
    }

    let mode = r32(mem, bdr.wrapping_add(0x1dc));
    if mode == 4 {
        let (angle, wrap_x) = if r32(mem, bdr.wrapping_add(0x420)) == 2 {
            let stats = r32(mem, bdr.wrapping_add(0x464));
            if r32(mem, stats.wrapping_add(0x40)) != 0 {
                if r32(mem, bdr.wrapping_add(0x1b4)) == 0 {
                    rail_slide_control_switch_stance(mem, hooks, ctrl);
                    let b = r32(mem, ctrl.wrapping_add(0x14));
                    hooks.anim_ctl_turn_all_layers(mem, b.wrapping_add(0x46c0), PI);
                }
                let b = r32(mem, ctrl.wrapping_add(0x14));
                hooks.boarder_rotate_about_axis(mem, b, b.wrapping_add(0x1a0), NEG_HALF_PI);
                let b = r32(mem, ctrl.wrapping_add(0x14));
                hooks.anim_ctl_turn_all_layers(mem, b.wrapping_add(0x46c0), HALF_PI);
                (NEG_HALF_PI, 0.25f32)
            } else {
                if r32(mem, bdr.wrapping_add(0x1b4)) != 0 {
                    rail_slide_control_switch_stance(mem, hooks, ctrl);
                    let b = r32(mem, ctrl.wrapping_add(0x14));
                    hooks.anim_ctl_turn_all_layers(mem, b.wrapping_add(0x46c0), PI);
                }
                let b = r32(mem, ctrl.wrapping_add(0x14));
                hooks.boarder_rotate_about_axis(mem, b, b.wrapping_add(0x1a0), HALF_PI);
                let b = r32(mem, ctrl.wrapping_add(0x14));
                hooks.anim_ctl_turn_all_layers(mem, b.wrapping_add(0x46c0), HALF_PI);
                (HALF_PI, 0.75f32)
            }
        } else {
            if r32(mem, bdr.wrapping_add(0x1b4)) != 0 {
                rail_slide_control_switch_stance(mem, hooks, ctrl);
            }
            let b = r32(mem, ctrl.wrapping_add(0x14));
            hooks.boarder_rotate_about_axis(mem, b, b.wrapping_add(0x1a0), HALF_PI);
            let b = r32(mem, ctrl.wrapping_add(0x14));
            hooks.anim_ctl_turn_all_layers(mem, b.wrapping_add(0x46c0), HALF_PI);
            (HALF_PI, 0.75f32)
        };
        let b = r32(mem, ctrl.wrapping_add(0x14));
        wf32(mem, b.wrapping_add(0x46e0), wrap_const(angle, wrap_x));
        hooks.anim_ctl_play_clip(mem, b.wrapping_add(0x46c0), 0x257, 0, 5);
    } else if mode == 3 {
        let (angle, wrap_x) = if r32(mem, bdr.wrapping_add(0x420)) == 2 {
            let stats = r32(mem, bdr.wrapping_add(0x464));
            if r32(mem, stats.wrapping_add(0x40)) != 0 {
                if r32(mem, bdr.wrapping_add(0x1b4)) == 0 {
                    rail_slide_control_switch_stance(mem, hooks, ctrl);
                    let b = r32(mem, ctrl.wrapping_add(0x14));
                    hooks.anim_ctl_turn_all_layers(mem, b.wrapping_add(0x46c0), PI);
                }
                let b = r32(mem, ctrl.wrapping_add(0x14));
                hooks.boarder_rotate_about_axis(mem, b, b.wrapping_add(0x1a0), HALF_PI);
                let b = r32(mem, ctrl.wrapping_add(0x14));
                hooks.anim_ctl_turn_all_layers(mem, b.wrapping_add(0x46c0), NEG_HALF_PI);
                (HALF_PI, 0.75f32)
            } else {
                if r32(mem, bdr.wrapping_add(0x1b4)) != 0 {
                    rail_slide_control_switch_stance(mem, hooks, ctrl);
                    let b = r32(mem, ctrl.wrapping_add(0x14));
                    hooks.anim_ctl_turn_all_layers(mem, b.wrapping_add(0x46c0), PI);
                }
                let b = r32(mem, ctrl.wrapping_add(0x14));
                hooks.boarder_rotate_about_axis(mem, b, b.wrapping_add(0x1a0), NEG_HALF_PI);
                let b = r32(mem, ctrl.wrapping_add(0x14));
                hooks.anim_ctl_turn_all_layers(mem, b.wrapping_add(0x46c0), NEG_HALF_PI);
                (NEG_HALF_PI, 0.25f32)
            }
        } else {
            if r32(mem, bdr.wrapping_add(0x1b4)) != 0 {
                rail_slide_control_switch_stance(mem, hooks, ctrl);
            }
            let b = r32(mem, ctrl.wrapping_add(0x14));
            hooks.boarder_rotate_about_axis(mem, b, b.wrapping_add(0x1a0), NEG_HALF_PI);
            let b = r32(mem, ctrl.wrapping_add(0x14));
            hooks.anim_ctl_turn_all_layers(mem, b.wrapping_add(0x46c0), NEG_HALF_PI);
            (NEG_HALF_PI, 0.25f32)
        };
        let b = r32(mem, ctrl.wrapping_add(0x14));
        wf32(mem, b.wrapping_add(0x46e0), wrap_const(angle, wrap_x));
        hooks.anim_ctl_play_clip(mem, b.wrapping_add(0x46c0), 0x256, 0, 5);
    } else if mode == 2 {
        let mut anim = bdr.wrapping_add(0x46c0);
        if r32(mem, bdr.wrapping_add(0x420)) == 2 {
            let stats = r32(mem, bdr.wrapping_add(0x464));
            if r32(mem, stats.wrapping_add(0x40)) != 0 {
                if r32(mem, bdr.wrapping_add(0x1b4)) != 0 {
                    rail_slide_control_switch_stance(mem, hooks, ctrl);
                    let b = r32(mem, ctrl.wrapping_add(0x14));
                    w32(mem, b.wrapping_add(0x46d4), 1);
                    hooks.anim_ctl_turn_all_layers(mem, b.wrapping_add(0x46c0), PI);
                    let b = r32(mem, ctrl.wrapping_add(0x14));
                    anim = b.wrapping_add(0x46c0);
                    wf32(mem, anim.wrapping_add(0x20), wrap_const(0.0f32, 0.5f32));
                }
            } else if r32(mem, bdr.wrapping_add(0x1b4)) == 0 {
                rail_slide_control_switch_stance(mem, hooks, ctrl);
                let b = r32(mem, ctrl.wrapping_add(0x14));
                w32(mem, b.wrapping_add(0x46d4), 0);
                hooks.anim_ctl_turn_all_layers(mem, b.wrapping_add(0x46c0), PI);
                let b = r32(mem, ctrl.wrapping_add(0x14));
                anim = b.wrapping_add(0x46c0);
                wf32(mem, anim.wrapping_add(0x20), wrap_const(PI, 1.0f32));
            }
        } else if r32(mem, bdr.wrapping_add(0x1b4)) == 0 {
            rail_slide_control_switch_stance(mem, hooks, ctrl);
            let b = r32(mem, ctrl.wrapping_add(0x14));
            hooks.anim_ctl_turn_all_layers(mem, b.wrapping_add(0x46c0), PI);
            let b = r32(mem, ctrl.wrapping_add(0x14));
            anim = b.wrapping_add(0x46c0);
            wf32(mem, anim.wrapping_add(0x20), wrap_const(PI, 1.0f32));
        }
        hooks.anim_ctl_play_clip(mem, anim, 0x255, 0, 5);
    } else {
        let mut anim = bdr.wrapping_add(0x46c0);
        if is_goofy_char2(mem, bdr) {
            if r32(mem, bdr.wrapping_add(0x1b4)) == 0 {
                rail_slide_control_switch_stance(mem, hooks, ctrl);
                let b = r32(mem, ctrl.wrapping_add(0x14));
                hooks.anim_ctl_turn_all_layers(mem, b.wrapping_add(0x46c0), PI);
                let b = r32(mem, ctrl.wrapping_add(0x14));
                anim = b.wrapping_add(0x46c0);
                wf32(mem, anim.wrapping_add(0x20), wrap_const(PI, 1.0f32));
            }
        } else if r32(mem, bdr.wrapping_add(0x1b4)) != 0 {
            rail_slide_control_switch_stance(mem, hooks, ctrl);
            let b = r32(mem, ctrl.wrapping_add(0x14));
            hooks.anim_ctl_turn_all_layers(mem, b.wrapping_add(0x46c0), PI);
            let b = r32(mem, ctrl.wrapping_add(0x14));
            anim = b.wrapping_add(0x46c0);
            wf32(mem, anim.wrapping_add(0x20), wrap_const(0.0f32, 0.5f32));
        }
        hooks.anim_ctl_play_clip(mem, anim, 0x254, 0, 5);
    }
    let b = r32(mem, ctrl.wrapping_add(0x14));
    boarder_on_clip_queued(mem, b);
}

/// `RailSlideControl_PlayQueuedClip` 0x107628
pub fn rail_slide_control_play_queued_clip(
    mem: &mut dyn SndMem,
    hooks: &mut dyn BoarderX3uHooks,
    ctrl: u32,
) {
    let queued = r32(mem, ctrl.wrapping_add(8));
    match queued {
        1 => {
            let bdr = r32(mem, ctrl.wrapping_add(0x14));
            w32(mem, bdr.wrapping_add(0x1dc), 4);
            hooks.anim_ctl_play_clip(mem, bdr.wrapping_add(0x46c0), 0x257, 0, 5);
        }
        2 => {
            let bdr = r32(mem, ctrl.wrapping_add(0x14));
            w32(mem, bdr.wrapping_add(0x1dc), 3);
            hooks.anim_ctl_play_clip(mem, bdr.wrapping_add(0x46c0), 0x256, 0, 5);
        }
        3 => {
            let bdr = r32(mem, ctrl.wrapping_add(0x14));
            w32(mem, bdr.wrapping_add(0x1dc), 1);
            hooks.anim_ctl_play_clip(mem, bdr.wrapping_add(0x46c0), 0x254, 0, 5);
        }
        4 => {
            let bdr = r32(mem, ctrl.wrapping_add(0x14));
            if r32(mem, bdr.wrapping_add(0x420)) == 2 {
                let stats = r32(mem, bdr.wrapping_add(0x464));
                if r32(mem, stats.wrapping_add(0x40)) != 0 {
                    w32(mem, bdr.wrapping_add(0x1b4), 0);
                } else {
                    w32(mem, bdr.wrapping_add(0x1b4), 1);
                }
            } else {
                w32(mem, bdr.wrapping_add(0x46d4), 1);
                w32(mem, bdr.wrapping_add(0x1b4), 1);
            }
            w32(mem, bdr.wrapping_add(0x1dc), 2);
            hooks.anim_ctl_play_clip(mem, bdr.wrapping_add(0x46c0), 0x255, 0, 5);
        }
        _ => {}
    }
    let bdr = r32(mem, ctrl.wrapping_add(0x14));
    boarder_on_clip_queued(mem, bdr);
    w32(mem, ctrl.wrapping_add(8), 0);
}

/// `RailSlideControl_Exit` 0x1075f0
pub fn rail_slide_control_exit(mem: &mut dyn SndMem, hooks: &mut dyn BoarderX3uHooks, ctrl: u32) {
    let bdr = r32(mem, ctrl.wrapping_add(0x14));
    hooks.boarder_update_boost(mem, bdr, 0, 0);
    rail_slide_control_play_queued_clip(mem, hooks, ctrl);
}

/// `RailSlideControl_CommitQuarterTurn` 0x107730
pub fn rail_slide_control_commit_quarter_turn(
    mem: &mut dyn SndMem,
    hooks: &mut dyn BoarderX3uHooks,
    ctrl: u32,
    arg_dir: u32,
) {
    let bdr = r32(mem, ctrl.wrapping_add(0x14));
    let mut dir = arg_dir;
    if is_goofy_char2(mem, bdr) {
        dir ^= 1;
    }

    if dir != 0 {
        hooks.anim_ctl_turn_all_layers(mem, bdr.wrapping_add(0x46c0), NEG_HALF_PI);
        let spin = r32(mem, ctrl.wrapping_add(0x0c)).wrapping_sub(90);
        w32(mem, ctrl.wrapping_add(0x0c), spin);
        let b = r32(mem, ctrl.wrapping_add(0x14));
        hooks.score_update_spin(mem, b.wrapping_add(0x5820), spin);
        let b = r32(mem, ctrl.wrapping_add(0x14));
        boarder_on_clip_queued(mem, b);

        let b = r32(mem, ctrl.wrapping_add(0x14));
        let mode = r32(mem, b.wrapping_add(0x1dc));
        let next_q = match mode {
            1 => {
                let yaw = if is_goofy_char2(mem, b) {
                    wrap_const(HALF_PI, 0.75f32)
                } else {
                    wrap_const(NEG_HALF_PI, 0.25f32)
                };
                wf32(mem, b.wrapping_add(0x46e0), yaw);
                hooks.anim_ctl_play_clip(mem, b.wrapping_add(0x46c0), 0x258, 0, 5);
                2
            }
            2 => {
                let b_after = if is_goofy_char2(mem, b) {
                    w32(mem, b.wrapping_add(0x1b4), 1);
                    wf32(mem, b.wrapping_add(0x46e0), wrap_const(NEG_HALF_PI, 0.25f32));
                    b
                } else {
                    w32(mem, b.wrapping_add(0x1b4), 0);
                    let anim = b.wrapping_add(0x46c0);
                    w32(mem, anim.wrapping_add(0x14), 0);
                    hooks.anim_ctl_set_all_layers_stance(mem, anim, 0);
                    let b2 = r32(mem, ctrl.wrapping_add(0x14));
                    wf32(mem, b2.wrapping_add(0x46e0), wrap_const(HALF_PI, 0.75f32));
                    b2
                };
                hooks.anim_ctl_play_clip(mem, b_after.wrapping_add(0x46c0), 0x25b, 0, 5);
                1
            }
            3 => {
                let yaw = if is_goofy_char2(mem, b) {
                    wrap_const(0.0f32, 0.5f32)
                } else {
                    wrap_const(PI, 1.0f32)
                };
                wf32(mem, b.wrapping_add(0x46e0), yaw);
                hooks.anim_ctl_play_clip(mem, b.wrapping_add(0x46c0), 0x25d, 0, 5);
                4
            }
            4 => {
                let yaw = if is_goofy_char2(mem, b) {
                    wrap_const(PI, 1.0f32)
                } else {
                    wrap_const(0.0f32, 0.5f32)
                };
                wf32(mem, b.wrapping_add(0x46e0), yaw);
                hooks.anim_ctl_play_clip(mem, b.wrapping_add(0x46c0), 0x25e, 0, 5);
                3
            }
            _ => return,
        };
        w32(mem, ctrl.wrapping_add(8), next_q);
    } else {
        hooks.anim_ctl_turn_all_layers(mem, bdr.wrapping_add(0x46c0), HALF_PI);
        let spin = r32(mem, ctrl.wrapping_add(0x0c)).wrapping_add(90);
        w32(mem, ctrl.wrapping_add(0x0c), spin);
        let b = r32(mem, ctrl.wrapping_add(0x14));
        hooks.score_update_spin(mem, b.wrapping_add(0x5820), spin);
        let b = r32(mem, ctrl.wrapping_add(0x14));
        boarder_on_clip_queued(mem, b);

        let b = r32(mem, ctrl.wrapping_add(0x14));
        let mode = r32(mem, b.wrapping_add(0x1dc));
        let next_q = match mode {
            1 => {
                let yaw = if is_goofy_char2(mem, b) {
                    wrap_const(NEG_HALF_PI, 0.25f32)
                } else {
                    wrap_const(HALF_PI, 0.75f32)
                };
                wf32(mem, b.wrapping_add(0x46e0), yaw);
                hooks.anim_ctl_play_clip(mem, b.wrapping_add(0x46c0), 0x25a, 0, 5);
                1
            }
            2 => {
                let b_after = if is_goofy_char2(mem, b) {
                    w32(mem, b.wrapping_add(0x1b4), 1);
                    wf32(mem, b.wrapping_add(0x46e0), wrap_const(HALF_PI, 0.75f32));
                    b
                } else {
                    w32(mem, b.wrapping_add(0x1b4), 0);
                    let anim = b.wrapping_add(0x46c0);
                    w32(mem, anim.wrapping_add(0x14), 0);
                    hooks.anim_ctl_set_all_layers_stance(mem, anim, 0);
                    let b2 = r32(mem, ctrl.wrapping_add(0x14));
                    wf32(mem, b2.wrapping_add(0x46e0), wrap_const(NEG_HALF_PI, 0.25f32));
                    b2
                };
                hooks.anim_ctl_play_clip(mem, b_after.wrapping_add(0x46c0), 0x259, 0, 5);
                2
            }
            3 => {
                let yaw = if is_goofy_char2(mem, b) {
                    wrap_const(PI, 1.0f32)
                } else {
                    wrap_const(0.0f32, 0.5f32)
                };
                wf32(mem, b.wrapping_add(0x46e0), yaw);
                hooks.anim_ctl_play_clip(mem, b.wrapping_add(0x46c0), 0x25c, 0, 5);
                3
            }
            4 => {
                let yaw = if is_goofy_char2(mem, b) {
                    wrap_const(0.0f32, 0.5f32)
                } else {
                    wrap_const(PI, 1.0f32)
                };
                wf32(mem, b.wrapping_add(0x46e0), yaw);
                hooks.anim_ctl_play_clip(mem, b.wrapping_add(0x46c0), 0x25f, 0, 5);
                4
            }
            _ => return,
        };
        w32(mem, ctrl.wrapping_add(8), next_q);
    }
}

/// `WipeOutControl_Enter` 0x108110
pub fn wipeout_control_enter(mem: &mut dyn SndMem, hooks: &mut dyn BoarderX3uHooks, ctrl: u32) {
    let bdr = r32(mem, ctrl);
    let vt = r32(mem, bdr);
    let adj = r16(mem, vt.wrapping_add(0x98)) as i32 as u32;
    let fp = r32(mem, vt.wrapping_add(0x9c));
    hooks.vcall_98(mem, fp, bdr.wrapping_add(adj));
}
