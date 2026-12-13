//! 1:1 ports of the next 25 of 48 remaining `ported` `boarder` functions
//! (`0x11c6b0..0x128150`, `SLUS_203.26`), checked bit-for-bit against the
//! R5900 runner in `tests/boarder_x3w_tail.rs` (board row `X3w`).

use crate::libsnd_dsp::SndMem;

pub const G_APP: u32 = 0x0033_7c58;
pub const G_SFX_SYS: u32 = 0x0034_3050;
pub const G_CAREER_EVENT_MODE: u32 = 0x0032_de8c;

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
#[inline]
fn cross3_w0(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
        0.0f32,
    ]
}
#[inline]
fn quat_mul_inline(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    let w = ((a[0] * b[0] - a[1] * b[1]) - a[2] * b[2]) - a[3] * b[3];
    let x = ((a[0] * b[1] + a[1] * b[0]) + a[2] * b[3]) - a[3] * b[2];
    let y = ((a[0] * b[2] + a[2] * b[0]) + a[3] * b[1]) - a[1] * b[3];
    let z = ((a[0] * b[3] + a[3] * b[0]) + a[1] * b[2]) - a[2] * b[1];
    [w, x, y, z]
}
#[inline]
fn wrap_pi(a: f32) -> f32 {
    let t = a * INV_TWO_PI + 0.5f32;
    let mut f = (t as i32) as f32;
    if t < f {
        f -= 1.0;
    }
    a - f * TWO_PI
}
#[inline]
fn build_bone_mask(mem: &dyn SndMem, bdr: u32, offsets: &[u32]) -> u32 {
    let idx = r32(mem, bdr.wrapping_add(0x44d8)) as i32;
    if idx < 0 {
        return 0;
    }
    let slot = bdr
        .wrapping_add(0x79c)
        .wrapping_add((idx as u32).wrapping_mul(0x394));
    let mut mask = 0u32;
    for &off in offsets {
        let base_bit = r32(mem, slot.wrapping_add(0x3b4));
        mask |= 1u32 << (base_bit.wrapping_add(off) & 31);
    }
    mask
}

/// External call hooks for `X3w` boarder functions.
pub trait BoarderX3wHooks {
    fn dispatch_state_fn(&mut self, _mem: &mut dyn SndMem, _target: u32, _arg: u32) {}
    fn boarder_exit_control_state(&mut self, _mem: &mut dyn SndMem, _ctrl_holder: u32) {}
    fn boarder_enter_control_state(&mut self, _mem: &mut dyn SndMem, _ctrl_holder: u32, _prev: u32) {}
    fn boarder_change_control_state(&mut self, _mem: &mut dyn SndMem, _ctrl_holder: u32, _state: u32) {}
    fn boarder_change_motion_state(&mut self, _mem: &mut dyn SndMem, _ctrl_holder: u32, _motion: u32) {}
    fn score_get_multiplier(&mut self, _mem: &mut dyn SndMem, _sc: u32) -> f32 {
        0.0
    }
    fn boarder_is_tricky(&mut self, _mem: &mut dyn SndMem, _bdr: u32) -> u32 {
        0
    }
    fn sfx_on_wipeout(&mut self, _mem: &mut dyn SndMem, _sfx: u32, _bdr: u32, _mult: f32) {}
    fn boarder_set_state(&mut self, _mem: &mut dyn SndMem, _bdr: u32, _state: u32) {}
    fn boarder_set_motion(&mut self, _mem: &mut dyn SndMem, _bdr: u32, _motion: u32) {}
    fn vcall_78(&mut self, _mem: &mut dyn SndMem, _fp: u32, _this: u32, _a1: u32) {}
    fn vcall_88(&mut self, _mem: &mut dyn SndMem, _fp: u32, _this: u32, _f12: f32) {}
    fn finish_line_control_is_done(&mut self, _mem: &mut dyn SndMem, _ctrl: u32) -> u32 {
        0
    }
    fn hud_show_item(&mut self, _mem: &mut dyn SndMem, _hud: u32, _item: u32, _player: u32) {}
    fn quat_rotate_vec_to_vec(&mut self, _q: &mut [f32; 4], _from: [f32; 4], _to: [f32; 4]) {}
    fn quat_multiply(&mut self, _a: [f32; 4], _b: [f32; 4]) -> [f32; 4] {
        quat_mul_inline(_a, _b)
    }
    fn math_asin(&mut self, x: f32) -> f32 {
        x.asin()
    }
    fn math_sin(&mut self, x: f32) -> f32 {
        x.sin()
    }
    fn math_sincos(&mut self, x: f32) -> (f32, f32) {
        (x.sin(), x.cos())
    }
    fn math_atan(&mut self, x: f32) -> f32 {
        x.atan()
    }
    fn score_crash(&mut self, _mem: &mut dyn SndMem, _sc: u32, _is_race: u32) {}
    fn scoring_msg_knockdown(&mut self, _mem: &mut dyn SndMem, _sc: u32) {}
    fn boarder_add_meter(&mut self, _mem: &mut dyn SndMem, _bdr: u32, _amt: f32) {}
    fn coll_body_update_from_bones(&mut self, _mem: &mut dyn SndMem, _cb: u32) {}
    fn coll_body_get_sphere_bounds(&mut self, _mem: &mut dyn SndMem, _cb: u32, _out_box: u32) {}
    fn coll_body_translate(&mut self, _mem: &mut dyn SndMem, _cb: u32, _delta_ptr: u32) {}
    fn broadphase_move_box(&mut self, _mem: &mut dyn SndMem, _bp: u32, _proxy: u32) {}
    fn anim_ctl_get_clip(&mut self, _mem: &mut dyn SndMem, _anim: u32, _layer: u32) -> u32 {
        0
    }
    fn anim_ctl_get_clip_type(&mut self, _mem: &mut dyn SndMem, _anim: u32, _layer: u32) -> u32 {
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
    fn speech_disappointed(&mut self, _mem: &mut dyn SndMem, _sfx: u32, _bdr: u32) {}
    fn speech_celebrate(&mut self, _mem: &mut dyn SndMem, _sfx: u32, _bdr: u32, _val: f32) {}
}

/// `Boarder_ExitMotionState` 0x11c6b0
pub fn boarder_exit_motion_state(
    mem: &mut dyn SndMem,
    hooks: &mut dyn BoarderX3wHooks,
    holder: u32,
) {
    let bdr = r32(mem, holder);
    let m = r32(mem, bdr.wrapping_add(0x424));
    match m {
        1 => hooks.dispatch_state_fn(mem, 0x108368, holder.wrapping_add(0x480)),
        2 => hooks.dispatch_state_fn(mem, 0x10aec8, holder.wrapping_add(0x4b0)),
        3 => hooks.dispatch_state_fn(mem, 0x10b090, holder.wrapping_add(0x4c0)),
        5 => hooks.dispatch_state_fn(mem, 0x10d680, holder.wrapping_add(0x4f0)),
        6 => hooks.dispatch_state_fn(mem, 0x110290, holder.wrapping_add(0x5f0)),
        _ => {}
    }
}

/// `Boarder_EnterMotionState` 0x11c710
pub fn boarder_enter_motion_state(
    mem: &mut dyn SndMem,
    hooks: &mut dyn BoarderX3wHooks,
    holder: u32,
) {
    let bdr = r32(mem, holder);
    let m = r32(mem, bdr.wrapping_add(0x424));
    match m {
        1 => hooks.dispatch_state_fn(mem, 0x108310, holder.wrapping_add(0x480)),
        2 => hooks.dispatch_state_fn(mem, 0x109858, holder.wrapping_add(0x4b0)),
        3 => hooks.dispatch_state_fn(mem, 0x10b068, holder.wrapping_add(0x4c0)),
        5 => hooks.dispatch_state_fn(mem, 0x10c198, holder.wrapping_add(0x4f0)),
        6 => hooks.dispatch_state_fn(mem, 0x110260, holder.wrapping_add(0x5f0)),
        _ => {}
    }
}

/// `Boarder_ChangeControlState` 0x11c7d8
pub fn boarder_change_control_state(
    mem: &mut dyn SndMem,
    hooks: &mut dyn BoarderX3wHooks,
    holder: u32,
    new_state: u32,
) {
    let bdr = r32(mem, holder);
    if new_state == r32(mem, bdr.wrapping_add(0x428)) {
        return;
    }
    hooks.boarder_exit_control_state(mem, holder);
    let bdr = r32(mem, holder);
    let prev = r32(mem, bdr.wrapping_add(0x428));
    w32(mem, bdr.wrapping_add(0x428), new_state);
    hooks.boarder_enter_control_state(mem, holder, prev);
}

/// `Boarder_ExitControlState` 0x11c840
pub fn boarder_exit_control_state(
    mem: &mut dyn SndMem,
    hooks: &mut dyn BoarderX3wHooks,
    holder: u32,
) {
    let bdr = r32(mem, holder);
    let st = r32(mem, bdr.wrapping_add(0x428));
    match st {
        0x02 => hooks.dispatch_state_fn(mem, 0x104388, holder.wrapping_add(0x610)),
        0x03 => hooks.dispatch_state_fn(mem, 0x1033c0, holder.wrapping_add(0x630)),
        0x04 => hooks.dispatch_state_fn(mem, 0x104178, holder.wrapping_add(0x650)),
        0x05 => hooks.dispatch_state_fn(mem, 0x104688, holder.wrapping_add(0x660)),
        0x08 => hooks.dispatch_state_fn(mem, 0x106140, holder.wrapping_add(0x6a0)),
        0x0a => hooks.dispatch_state_fn(mem, 0x104780, holder.wrapping_add(0x6d0)),
        0x0b => hooks.dispatch_state_fn(mem, 0x104790, holder.wrapping_add(0x6e0)),
        0x0c => hooks.dispatch_state_fn(mem, 0x104e38, holder.wrapping_add(0x6f0)),
        0x0e => hooks.dispatch_state_fn(mem, 0x1055a8, holder.wrapping_add(0x710)),
        0x0f => hooks.dispatch_state_fn(mem, 0x1075f0, holder.wrapping_add(0x720)),
        0x10 => hooks.dispatch_state_fn(mem, 0x1029d0, holder.wrapping_add(0x740)),
        0x13 => hooks.dispatch_state_fn(mem, 0x108190, holder.wrapping_add(0x7e0)),
        0x14 => hooks.dispatch_state_fn(mem, 0x108280, holder.wrapping_add(0x7f0)),
        0x16 => hooks.dispatch_state_fn(mem, 0x106a48, holder.wrapping_add(0x810)),
        _ => {}
    }
}

/// `Boarder_EnterControlState` 0x11c8e8
pub fn boarder_enter_control_state(
    mem: &mut dyn SndMem,
    hooks: &mut dyn BoarderX3wHooks,
    holder: u32,
) {
    let bdr = r32(mem, holder);
    let st = r32(mem, bdr.wrapping_add(0x428));
    match st {
        0x02 => hooks.dispatch_state_fn(mem, 0x104190, holder.wrapping_add(0x610)),
        0x03 => hooks.dispatch_state_fn(mem, 0x102fb0, holder.wrapping_add(0x630)),
        0x04 => hooks.dispatch_state_fn(mem, 0x103eb8, holder.wrapping_add(0x650)),
        0x06 => hooks.dispatch_state_fn(mem, 0x106600, holder.wrapping_add(0x670)),
        0x07 => hooks.dispatch_state_fn(mem, 0x105d80, holder.wrapping_add(0x690)),
        0x08 => hooks.dispatch_state_fn(mem, 0x105f48, holder.wrapping_add(0x6a0)),
        0x09 => hooks.dispatch_state_fn(mem, 0x106228, holder.wrapping_add(0x6c0)),
        0x0b => hooks.dispatch_state_fn(mem, 0x104788, holder.wrapping_add(0x6e0)),
        0x0c => hooks.dispatch_state_fn(mem, 0x1049f8, holder.wrapping_add(0x6f0)),
        0x0d => hooks.dispatch_state_fn(mem, 0x1000b8, holder.wrapping_add(0x700)),
        0x0e => hooks.dispatch_state_fn(mem, 0x105070, holder.wrapping_add(0x710)),
        0x0f => hooks.dispatch_state_fn(mem, 0x106dc8, holder.wrapping_add(0x720)),
        0x10 => hooks.dispatch_state_fn(mem, 0x100598, holder.wrapping_add(0x740)),
        0x13 => hooks.dispatch_state_fn(mem, 0x108110, holder.wrapping_add(0x7e0)),
        0x15 => hooks.dispatch_state_fn(mem, 0x106500, holder.wrapping_add(0x800)),
        0x16 => hooks.dispatch_state_fn(mem, 0x106a88, holder.wrapping_add(0x810)),
        _ => {}
    }
}

/// `Boarder_GetSpeedStat` 0x11d7b0
pub fn boarder_get_speed_stat(mem: &dyn SndMem, bdr: u32) -> f32 {
    let stats = r32(mem, bdr.wrapping_add(0x464));
    let b12 = r8(mem, stats.wrapping_add(0x12)) as u32 as f32;
    let b1e = r8(mem, stats.wrapping_add(0x1e)) as u32 as f32;
    let boost = rf32(mem, bdr.wrapping_add(0x130));
    let f1 = (b12 * f32::from_bits(0x4009_5471)) * f32::from_bits(0x3b80_8081)
        + f32::from_bits(0x3f4b_c600);
    let f2 = b1e * f1;
    let f0 = (boost * f32::from_bits(0x40ff_fff6)) * f2;
    f0 + f2
}

/// `Boarder_Wipeout` 0x11d830
pub fn boarder_wipeout(
    mem: &mut dyn SndMem,
    hooks: &mut dyn BoarderX3wHooks,
    bdr: u32,
    hit_info: u32,
) {
    let mult = hooks.score_get_multiplier(mem, bdr.wrapping_add(0x5820));
    if 0.0f32 < mult && 0.0f32 < rf32(mem, bdr.wrapping_add(0x24)) {
        if hooks.boarder_is_tricky(mem, bdr) == 0 {
            let cap = f32::from_bits(0x3f2a_7e78);
            let cur = rf32(mem, bdr.wrapping_add(0x1c));
            wf32(mem, bdr.wrapping_add(0x1c), if cur < cap { cur } else { cap });
            w32(mem, bdr.wrapping_add(0x24), 0);
        }
    }
    let sfx = r32(mem, G_SFX_SYS);
    hooks.sfx_on_wipeout(mem, sfx, bdr, mult);

    let render = r32(mem, bdr.wrapping_add(0x5ae0));
    for off in (0..0x34u32).step_by(4) {
        let v = r32(mem, hit_info.wrapping_add(off));
        w32(mem, render.wrapping_add(0x510 + off), v);
    }
    hooks.boarder_set_state(mem, bdr, 0x13);
    hooks.boarder_set_motion(mem, bdr, 5);

    let vt = r32(mem, bdr);
    let adj = r16(mem, vt.wrapping_add(0x78)) as i32 as u32;
    let fp = r32(mem, vt.wrapping_add(0x7c));
    hooks.vcall_78(mem, fp, bdr.wrapping_add(adj), 2);

    let vt = r32(mem, bdr);
    let imp = rvec4(mem, hit_info.wrapping_add(0x20));
    let mag = dot4(imp, imp).sqrt();
    let adj2 = r16(mem, vt.wrapping_add(0x88)) as i32 as u32;
    let fp2 = r32(mem, vt.wrapping_add(0x8c));
    hooks.vcall_88(mem, fp2, bdr.wrapping_add(adj2), mag);

    w32(mem, bdr.wrapping_add(0x5820 + 0x44), 0xffff_ffff);
}

/// `Boarder_IsFinishedAndStopped` 0x11d998
pub fn boarder_is_finished_and_stopped(
    mem: &mut dyn SndMem,
    hooks: &mut dyn BoarderX3wHooks,
    bdr: u32,
) -> u32 {
    if (r32(mem, bdr.wrapping_add(0x418)) as i32) < 0 {
        return 0;
    }
    if r32(mem, bdr.wrapping_add(0x428)) != 6 {
        return 0;
    }
    let render = r32(mem, bdr.wrapping_add(0x5ae0));
    if hooks.finish_line_control_is_done(mem, render.wrapping_add(0x670)) != 0 {
        1
    } else {
        0
    }
}

/// `Boarder_Finish` 0x11da40
pub fn boarder_finish(mem: &mut dyn SndMem, hooks: &mut dyn BoarderX3wHooks, bdr: u32) {
    if (r32(mem, bdr.wrapping_add(0x418)) as i32) >= 0 {
        return;
    }
    let app = r32(mem, G_APP);
    let mode = r32(mem, G_CAREER_EVENT_MODE);
    let game = r32(mem, app.wrapping_add(0x730));
    let timer_obj = r32(mem, game.wrapping_add(0x1c));
    let time_cs = (rf32(mem, timer_obj.wrapping_add(0x14)) * 100.0f32) as i32 as u32;
    w32(mem, bdr.wrapping_add(0x418), time_cs);

    if (mode == 3 || mode == 5) && time_cs == 0 {
        w32(mem, bdr.wrapping_add(0x582c), 1);
    }

    let pidx = r32(mem, bdr.wrapping_add(0x38)) as i32;
    if pidx < 0 {
        return;
    }
    let app = r32(mem, G_APP);
    let game = r32(mem, app.wrapping_add(0x730));
    if r32(mem, game.wrapping_add(0x34)) != 0 {
        return;
    }
    let lesson = r32(mem, game.wrapping_add(0x40));
    if lesson != 0 {
        let lstate = r32(mem, lesson.wrapping_add(0x20)) as i32;
        if lstate != 0 && lstate < 10 {
            return;
        }
    }
    let app = r32(mem, G_APP);
    let game = r32(mem, app.wrapping_add(0x730));
    let hud = r32(mem, game.wrapping_add(0x38));
    hooks.hud_show_item(mem, hud, 7, pidx as u32);
}

fn quat_to_axis_angle(
    hooks: &mut dyn BoarderX3wHooks,
    q: [f32; 4],
) -> (f32, [f32; 4]) {
    let (ang, sin_arg) = if 0.0f32 < q[0] {
        let w = if 1.0f32 < q[0] { 1.0f32 } else { q[0] };
        let half = HALF_PI - hooks.math_asin(w);
        let a = half + half;
        (a, a * 0.5f32)
    } else {
        let w = if q[0] < -1.0f32 { 1.0f32 } else { -q[0] };
        let half = HALF_PI - hooks.math_asin(w);
        let a = half + half;
        (a, a * -0.5f32)
    };
    let inv_s = 1.0f32 / hooks.math_sin(sin_arg);
    let axis = [q[1] * inv_s, q[2] * inv_s, q[3] * inv_s, 0.0f32 * inv_s];
    (ang, axis)
}

/// `SpinControl_CalcLandingAlign` 0x11db00
pub fn spin_control_calc_landing_align(
    mem: &mut dyn SndMem,
    hooks: &mut dyn BoarderX3wHooks,
    bdr: u32,
    out_axis: u32,
    out_angle: u32,
) {
    let surf_type = r32(mem, bdr.wrapping_add(0x57f0));
    if surf_type == 6 || surf_type == 10 {
        w32(mem, out_angle, 0);
        return;
    }

    let raw_n = rvec4(mem, bdr.wrapping_add(0x57e0));
    let biased = [raw_n[0], raw_n[1], raw_n[2] + raw_n[2] * 0.5f32, raw_n[3]];
    let n = norm4(biased);

    let mut q1 = [1.0f32, 0.0, 0.0, 0.0];
    hooks.quat_rotate_vec_to_vec(&mut q1, [0.0, 0.0, 1.0, 0.0], n);

    // Rotate [0, 1, 0] by q1
    let (qw, qx, qy, qz) = (q1[0], q1[1], q1[2], q1[3]);
    let t = [
        qy * 0.0f32 - qz * 1.0f32,
        qz * 0.0f32 - qx * 0.0f32,
        qx * 1.0f32 - qy * 0.0f32,
    ];
    let u = [
        qy * t[2] - qz * t[1],
        qz * t[0] - qx * t[2],
        qx * t[1] - qy * t[0],
    ];
    let qw2 = qw + qw;
    let rot_y = [
        (0.0f32 + t[0] * qw2) + u[0] * 2.0f32,
        (1.0f32 + t[1] * qw2) + u[1] * 2.0f32,
        (0.0f32 + t[2] * qw2) + u[2] * 2.0f32,
        0.0f32,
    ];
    let mut q2 = q1;

    let fwd = rvec4(mem, bdr.wrapping_add(0x180));
    let d_fn = dot4(fwd, n);
    let fwd_p = norm4([
        fwd[0] - n[0] * d_fn,
        fwd[1] - n[1] * d_fn,
        fwd[2] - n[2] * d_fn,
        fwd[3] - n[3] * d_fn,
    ]);

    let mut c = cross3_w0(rot_y, fwd_p);
    let mut sin_a = dot4(c, c).sqrt();
    let mut angle = 0.0f32;
    let eps = f32::from_bits(0x38d1_b717);

    if eps < sin_a {
        let inv = 1.0f32 / sin_a;
        c = [c[0] * inv, c[1] * inv, c[2] * inv, c[3] * inv];
        let max_s = f32::from_bits(0x3f7f_ff58);
        if max_s < sin_a {
            sin_a = max_s;
        }
        angle = if dot4(rot_y, fwd_p) < 0.0f32 {
            PI - hooks.math_asin(sin_a)
        } else {
            hooks.math_asin(sin_a)
        };
        let (s, cs) = hooks.math_sincos(angle * 0.5f32);
        let dq = [cs, s * c[0], s * c[1], s * c[2]];
        q1 = hooks.quat_multiply(dq, q1);
    } else if dot4(rot_y, fwd_p) < 0.0f32 {
        let (s, cs) = hooks.math_sincos(HALF_PI);
        let dq = [cs, s * n[0], s * n[1], s * n[2]];
        q1 = hooks.quat_multiply(dq, q1);
    }

    let bq = rvec4(mem, bdr.wrapping_add(0x170));
    let bq_conj = [bq[0], -bq[1], -bq[2], -bq[3]];
    let rel1 = quat_mul_inline(bq_conj, q1);
    let (ang1, axis1) = quat_to_axis_angle(hooks, rel1);
    wf32(mem, out_angle, ang1);
    wvec4(mem, out_axis, axis1);

    if r32(mem, bdr.wrapping_add(0x420)) == 2 {
        return;
    }

    if eps < sin_a {
        let angle2 = angle - PI;
        let (s, cs) = hooks.math_sincos(angle2 * 0.5f32);
        let dq = [cs, s * c[0], s * c[1], s * c[2]];
        q2 = hooks.quat_multiply(dq, q2);
    } else if 0.0f32 < dot4(rot_y, fwd_p) {
        let (s, cs) = hooks.math_sincos(HALF_PI);
        let dq = [cs, s * n[0], s * n[1], s * n[2]];
        q2 = hooks.quat_multiply(dq, q2);
    }

    let bq2 = rvec4(mem, bdr.wrapping_add(0x170));
    let bq2_conj = [bq2[0], -bq2[1], -bq2[2], -bq2[3]];
    let rel2 = quat_mul_inline(bq2_conj, q2);
    let (ang2, axis2) = quat_to_axis_angle(hooks, rel2);

    let saved_ang1 = rf32(mem, out_angle);
    if wrap_pi(ang2).abs() < wrap_pi(saved_ang1).abs() {
        wf32(mem, out_angle, ang2);
        wvec4(mem, out_axis, axis2);
    }
}

/// `Boarder_ScoreCrash` 0x11e988
pub fn boarder_score_crash(mem: &mut dyn SndMem, hooks: &mut dyn BoarderX3wHooks, bdr: u32) {
    let is_race = if r32(mem, G_CAREER_EVENT_MODE) == 0 { 1 } else { 0 };
    hooks.score_crash(mem, bdr.wrapping_add(0x5820), is_race);
}

/// `Boarder_ScoreKnockdown` 0x11e9a0
pub fn boarder_score_knockdown(mem: &mut dyn SndMem, hooks: &mut dyn BoarderX3wHooks, bdr: u32) {
    hooks.scoring_msg_knockdown(mem, bdr.wrapping_add(0x5820));
    hooks.boarder_add_meter(mem, bdr, 1.0f32);
}

/// `Boarder_SetState` 0x11f608
pub fn boarder_set_state(
    mem: &mut dyn SndMem,
    hooks: &mut dyn BoarderX3wHooks,
    bdr: u32,
    state: u32,
) {
    let holder = r32(mem, bdr.wrapping_add(0x5ae0));
    hooks.boarder_change_control_state(mem, holder, state);
}

/// `Boarder_SetMotion` 0x11f610
pub fn boarder_set_motion(
    mem: &mut dyn SndMem,
    hooks: &mut dyn BoarderX3wHooks,
    bdr: u32,
    motion: u32,
) {
    let holder = r32(mem, bdr.wrapping_add(0x5ae0));
    hooks.boarder_change_motion_state(mem, holder, motion);
}

/// `EaseRecord_Init` 0x1230e0
pub fn ease_record_init(mem: &mut dyn SndMem, rec: u32, val: f32) {
    wf32(mem, rec, val);
    w32(mem, rec.wrapping_add(4), 0);
    wf32(mem, rec.wrapping_add(8), val);
}

/// `AirPredict_ClearLandTime` 0x123f00
pub fn air_predict_clear_land_time(mem: &mut dyn SndMem, ap: u32) {
    w32(mem, ap.wrapping_add(0x44), 0);
}

/// `Boarder_AccumulateImpact` 0x125c48
pub fn boarder_accumulate_impact(mem: &mut dyn SndMem, bdr: u32, normal_ptr: u32) {
    let n = rvec4(mem, normal_ptr);
    let prev = rvec4(mem, bdr.wrapping_add(0x2f0));
    let d = dot4(n, prev);
    let cur = rf32(mem, bdr.wrapping_add(0x2e4));
    let inc = if 0.0f32 < d { 1.0f32 - d } else { 1.0f32 };
    wf32(mem, bdr.wrapping_add(0x2e4), cur + inc);
    wvec4(mem, bdr.wrapping_add(0x2f0), n);
}

/// `Boarder_UpdateBroadphase` 0x126748
pub fn boarder_update_broadphase(mem: &mut dyn SndMem, hooks: &mut dyn BoarderX3wHooks, bdr: u32) {
    let cb = bdr.wrapping_add(0x470);
    hooks.coll_body_update_from_bones(mem, cb);
    hooks.coll_body_get_sphere_bounds(mem, cb, bdr.wrapping_add(0x6e0));
    let app = r32(mem, G_APP);
    let game = r32(mem, app.wrapping_add(0x730));
    let bp = r32(mem, game.wrapping_add(0x30));
    hooks.broadphase_move_box(mem, bp, bdr.wrapping_add(0x700));
}

/// `Boarder_Translate` 0x1267a0
pub fn boarder_translate(
    mem: &mut dyn SndMem,
    hooks: &mut dyn BoarderX3wHooks,
    bdr: u32,
    delta_ptr: u32,
) {
    // Note: in SLUS_203.26, the ground-normal projection at 0x1267c0..0x126828 computes into a stack
    // temporary and then still passes the original `delta_ptr` ($s1) to CollBody_Translate and box adds.
    let delta = rvec4(mem, delta_ptr);
    hooks.coll_body_translate(mem, bdr.wrapping_add(0x470), delta_ptr);
    let bmin = rvec4(mem, bdr.wrapping_add(0x6e0));
    wvec4(
        mem,
        bdr.wrapping_add(0x6e0),
        [bmin[0] + delta[0], bmin[1] + delta[1], bmin[2] + delta[2], bmin[3] + delta[3]],
    );
    let bmax = rvec4(mem, bdr.wrapping_add(0x6f0));
    wvec4(
        mem,
        bdr.wrapping_add(0x6f0),
        [bmax[0] + delta[0], bmax[1] + delta[1], bmax[2] + delta[2], bmax[3] + delta[3]],
    );
    let app = r32(mem, G_APP);
    let game = r32(mem, app.wrapping_add(0x730));
    let bp = r32(mem, game.wrapping_add(0x30));
    hooks.broadphase_move_box(mem, bp, bdr.wrapping_add(0x700));
}

/// `Takeoff_PlayLaunchClip` 0x126fc0
pub fn takeoff_play_launch_clip(mem: &mut dyn SndMem, hooks: &mut dyn BoarderX3wHooks, bdr: u32) {
    let anim = bdr.wrapping_add(0x46c0);
    let clip = hooks.anim_ctl_get_clip(mem, anim, 0);
    let out = match clip {
        0x219 | 0x265 => Some(0x226),
        0x21a | 0x264 => Some(0x227),
        0x21b => Some(0x228),
        0x21c => Some(0x229),
        0x21d => Some(0x22a),
        0x21e => Some(0x22b),
        0x21f | 0x263 => Some(0x22c),
        0x220 | 0x262 => Some(0x22d),
        0x266 => Some(0x272),
        0x267 => Some(0x273),
        0x268 => Some(0x270),
        0x269 => Some(0x271),
        0x26a => Some(0x276),
        0x26b => Some(0x277),
        0x26c => Some(0x274),
        0x26d => Some(0x275),
        _ => None,
    };
    if let Some(c) = out {
        hooks.anim_ctl_play_clip(mem, anim, c, 0, 5);
    }
}

/// `Boarder_PlayTakeoffClip` 0x127298
pub fn boarder_play_takeoff_clip(mem: &mut dyn SndMem, hooks: &mut dyn BoarderX3wHooks, bdr: u32) {
    let clip = match r32(mem, bdr.wrapping_add(0x1dc)) {
        3 => 0x26e,
        4 => 0x26f,
        _ => 0x223,
    };
    hooks.anim_ctl_play_clip(mem, bdr.wrapping_add(0x46c0), clip, 0, 5);
}

/// `Boarder_UpdateLeanAnim` 0x127918
pub fn boarder_update_lean_anim(
    mem: &mut dyn SndMem,
    hooks: &mut dyn BoarderX3wHooks,
    bdr: u32,
    side: f32,
    fwd: f32,
) {
    if side == 0.0f32 && fwd == 0.0f32 {
        return;
    }
    let anim = bdr.wrapping_add(0x46c0);
    if hooks.anim_ctl_get_clip_type(mem, anim, 1) == 0x15 {
        return;
    }
    let mask = build_bone_mask(mem, bdr, &[3, 6, 10, 12, 4, 9, 11, 5, 7, 8, 1, 2]);
    w32(mem, anim.wrapping_add(0x1c), mask);

    let heading = if fwd == 0.0f32 {
        if side == 0.0f32 {
            side
        } else if 0.0f32 <= side {
            HALF_PI
        } else {
            NEG_HALF_PI
        }
    } else {
        let mut a = hooks.math_atan(side / fwd);
        if fwd < 0.0f32 {
            if 0.0f32 < side {
                a += PI;
            } else {
                a -= PI;
            }
        }
        a
    };
    wf32(mem, bdr.wrapping_add(0x1e0), heading);

    let ah = heading.abs();
    let clip = if ah < f32::from_bits(0x3f06_0a92) {
        0x207
    } else if f32::from_bits(0x4027_8d36) < ah {
        0x208
    } else if 0.0f32 < heading {
        if r32(mem, bdr.wrapping_add(0x1b4)) != 0 { 0x205 } else { 0x206 }
    } else if r32(mem, bdr.wrapping_add(0x1b4)) != 0 {
        0x206
    } else {
        0x205
    };
    hooks.anim_ctl_play_clip(mem, anim, clip, 0, 5);
    w32(mem, anim.wrapping_add(0x1c), 0xffff_ffff);
}

/// `Boarder_PlayWindUpMasked` 0x127d08
pub fn boarder_play_wind_up_masked(
    mem: &mut dyn SndMem,
    hooks: &mut dyn BoarderX3wHooks,
    bdr: u32,
) {
    let mask = build_bone_mask(mem, bdr, &[10, 8, 6, 12, 11, 7]);
    let anim = bdr.wrapping_add(0x46c0);
    if hooks.anim_ctl_get_clip_type(mem, anim, 1) != 8 {
        return;
    }
    w32(mem, anim.wrapping_add(0x1c), mask);
    hooks.anim_ctl_play_clip(mem, anim, 0x216, 0, 5);
    w32(mem, anim.wrapping_add(0x1c), 0xffff_ffff);
}

/// `Boarder_PlayDisappointed` 0x127e80
pub fn boarder_play_disappointed(mem: &mut dyn SndMem, hooks: &mut dyn BoarderX3wHooks, bdr: u32) {
    let start_tick = r32(mem, bdr.wrapping_add(0x30)) as i32;
    if start_tick < 0 {
        return;
    }
    let anim = bdr.wrapping_add(0x46c0);
    if hooks.anim_ctl_get_clip_type(mem, anim, 1) != 8 {
        return;
    }
    if hooks.anim_ctl_get_clip(mem, anim, 0) != 0x1ff
        && hooks.anim_ctl_get_clip(mem, anim, 0) != 0x2ef
    {
        return;
    }
    let app = r32(mem, G_APP);
    let game = r32(mem, app.wrapping_add(0x730));
    let timer = r32(mem, game.wrapping_add(0x1c));
    let now = r32(mem, timer.wrapping_add(0x18));
    let elapsed = now.wrapping_sub(start_tick as u32) as i32;
    if elapsed < 0x168 {
        let mask = build_bone_mask(mem, bdr, &[3, 6, 10, 12, 4, 9, 11, 5, 7, 8, 2]);
        w32(mem, anim.wrapping_add(0x1c), mask);
        hooks.anim_ctl_play_clip(mem, anim, 0x215, 0, 5);
        w32(mem, anim.wrapping_add(0x1c), 0xffff_ffff);
    }
    if r32(mem, bdr.wrapping_add(0x428)) != 6 {
        let sfx = r32(mem, G_SFX_SYS);
        hooks.speech_disappointed(mem, sfx, bdr);
    }
    w32(mem, bdr.wrapping_add(0x30), 0xffff_ffff);
}

/// `Boarder_PlayCelebrate` 0x128150
pub fn boarder_play_celebrate(mem: &mut dyn SndMem, hooks: &mut dyn BoarderX3wHooks, bdr: u32) {
    let start_tick = r32(mem, bdr.wrapping_add(0x2c)) as i32;
    if start_tick < 0 {
        return;
    }
    let anim = bdr.wrapping_add(0x46c0);
    if hooks.anim_ctl_get_clip_type(mem, anim, 1) != 8 {
        return;
    }
    let app = r32(mem, G_APP);
    let game = r32(mem, app.wrapping_add(0x730));
    let timer = r32(mem, game.wrapping_add(0x1c));
    let now = r32(mem, timer.wrapping_add(0x18));
    let elapsed = now.wrapping_sub(start_tick as u32) as i32;
    if elapsed < 0x168 {
        let mask = build_bone_mask(mem, bdr, &[3, 6, 10, 12, 4, 9, 11, 5, 7, 8, 2]);
        w32(mem, anim.wrapping_add(0x1c), mask);
        hooks.anim_ctl_play_clip(mem, anim, 0x214, 0, 5);
        w32(mem, anim.wrapping_add(0x1c), 0xffff_ffff);
        let sfx = r32(mem, G_SFX_SYS);
        let val = rf32(mem, bdr.wrapping_add(0x34));
        hooks.speech_celebrate(mem, sfx, bdr, val);
    }
    w32(mem, bdr.wrapping_add(0x2c), 0xffff_ffff);
}
