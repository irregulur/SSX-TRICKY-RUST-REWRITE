//! 1:1 ports of the final 23 remaining `ported` `boarder` functions
//! (`0x128e20..0x2575b0`, `SLUS_203.26`), checked bit-for-bit against the
//! R5900 runner in `tests/boarder_x3x_tail.rs` (board row `X3x`).

use crate::libsnd_dsp::SndMem;

pub const G_APP: u32 = 0x0033_7c58;
pub const G_RAIL_MAN: u32 = 0x0034_6488;
pub const G_CAM_GLOBAL: u32 = 0x0033_68b0;
pub const G_CAM_STATE_7770: u32 = 0x0033_7770;
pub const G_CAM_STATE_7774: u32 = 0x0033_7774;
pub const G_CAM_STATE_7778: u32 = 0x0033_7778;
pub const G_CAM_STATE_777C: u32 = 0x0033_777c;
pub const G_CAM_STATE_7780: u32 = 0x0033_7780;
pub const G_CAM_STATE_68A0: u32 = 0x0033_68a0;
pub const G_CAM_CTRL_VTABLE: u32 = 0x0038_3958;
pub const G_BDR_TBL_1318: u32 = 0x0034_1318;
pub const G_BDR_TBL_1588: u32 = 0x0034_1588;
pub const G_BDR_TBL_1998: u32 = 0x0034_1998;

const PI: f32 = f32::from_bits(0x4049_0fdb);
const TWO_PI: f32 = f32::from_bits(0x40c9_0fdb);
const NEG_HALF_PI: f32 = f32::from_bits(0xbfc9_0fdb);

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
fn copy16(mem: &mut dyn SndMem, dst: u32, src: u32) {
    for k in 0..4u32 {
        let v = r32(mem, src.wrapping_add(k * 4));
        w32(mem, dst.wrapping_add(k * 4), v);
    }
}
#[inline]
fn dot4(a: [f32; 4], b: [f32; 4]) -> f32 {
    ((a[0] * b[0] + a[1] * b[1]) + a[2] * b[2]) + a[3] * b[3]
}
#[inline]
fn scale4(v: [f32; 4], s: f32) -> [f32; 4] {
    [v[0] * s, v[1] * s, v[2] * s, v[3] * s]
}
#[inline]
fn add4(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2], a[3] + b[3]]
}
#[inline]
fn sub4(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2], a[3] - b[3]]
}
#[inline]
fn norm4(v: [f32; 4]) -> [f32; 4] {
    let inv = 1.0f32 / dot4(v, v).sqrt();
    scale4(v, inv)
}
#[inline]
fn cross3_w0(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
        0.0,
    ]
}
#[inline]
fn rand_unit(raw: u32) -> f32 {
    f32::from_bits((raw & 0x007f_ffff) | 0x3f80_0000) - 1.0
}
#[inline]
fn ps2_trunc_i32(x: f32) -> i32 {
    x as i32
}

pub trait BoarderX3xHooks {
    fn call(&mut self, mem: &mut dyn SndMem, addr: u32, a: [u32; 4], f: [f32; 4]) -> (u32, f32);
    fn call6(&mut self, mem: &mut dyn SndMem, addr: u32, a: [u32; 6], f: [f32; 4]) -> (u32, f32) {
        self.call(mem, addr, [a[0], a[1], a[2], a[3]], f)
    }
    fn vcall(&mut self, mem: &mut dyn SndMem, fn_ptr: u32, a: [u32; 4]) -> u32 {
        self.call(mem, fn_ptr, a, [0.0; 4]).0
    }
}

/// `Boarder_ResetOrientation` 0x128e20
pub fn boarder_reset_orientation(
    mem: &mut dyn SndMem,
    hooks: &mut dyn BoarderX3xHooks,
    bdr: u32,
    scratch: u32,
) {
    hooks.call(
        mem,
        0x10c120,
        [bdr.wrapping_add(0x170), 0, 0, 0],
        [1.0, 0.0, 0.0, 0.0],
    );
    w32(mem, scratch, 0);
    w32(mem, scratch.wrapping_add(4), 0);
    wf32(mem, scratch.wrapping_add(8), 1.0);
    w32(mem, scratch.wrapping_add(0xc), 0);
    hooks.call(mem, 0x128e90, [bdr, scratch, 0, 0], [NEG_HALF_PI, 0.0, 0.0, 0.0]);
}

/// `Takeoff_Setup` 0x12bee0
pub fn takeoff_setup(mem: &mut dyn SndMem, hooks: &mut dyn BoarderX3xHooks, bdr: u32) {
    if r32(mem, bdr.wrapping_add(0x428)) == 0xf {
        hooks.call(mem, 0x11f608, [bdr, 1, 0, 0], [0.0; 4]);
    }
    hooks.call(mem, 0x106dc0, [bdr, 0, 0, 0], [0.0; 4]);
    let state = r32(mem, bdr.wrapping_add(0x1dc));
    if state.wrapping_sub(3) < 2 {
        let ctrl_obj = bdr.wrapping_add(0x46c0);
        let cond = r32(mem, bdr.wrapping_add(0x420)) == 2 && {
            let prof = r32(mem, bdr.wrapping_add(0x464));
            r32(mem, prof.wrapping_add(0x40)) != 0
        };
        let ang = if cond {
            let mut f0 = ps2_trunc_i32(1.0f32) as f32;
            if 1.0f32 < f0 {
                f0 -= 1.0f32;
            }
            PI - f0 * TWO_PI
        } else {
            let mut f2 = ps2_trunc_i32(0.5f32) as f32;
            if 0.5f32 < f2 {
                f2 -= 1.0f32;
            }
            0.0f32 - f2 * TWO_PI
        };
        wf32(mem, ctrl_obj.wrapping_add(0x20), ang);
    }
}

/// `Fx_BrakeFan_Emit` 0x12c4d0
#[allow(clippy::too_many_arguments)]
pub fn fx_brake_fan_emit(
    mem: &mut dyn SndMem,
    hooks: &mut dyn BoarderX3xHooks,
    _this: u32,
    fan: u32,
    up_ptr: u32,
    fwd_ptr: u32,
    side_ptr: u32,
    board_dir_ptr: u32,
    speed: f32,
    spread_w: f32,
    height_scale: f32,
    up_scale: f32,
    scratch: u32,
) {
    let raw0 = hooks.call(mem, 0x23d4a8, [0; 4], [0.0; 4]).0;
    let mut jitter = 1.0f32;
    let f25 = rand_unit(raw0) * f32::from_bits(0x3edf_66f2) + f32::from_bits(0x3f06_0a92);
    let n = r32(mem, fan.wrapping_add(0x3b4)) as i32;
    if n <= 0 {
        return;
    }
    let up_v = rvec4(mem, up_ptr);
    let fwd_v = rvec4(mem, fwd_ptr);
    let side_v = rvec4(mem, side_ptr);
    let board_dir = rvec4(mem, board_dir_ptr);
    let sin_out = scratch;
    let cos_out = scratch.wrapping_add(4);
    for i in 0..n {
        let raw = hooks.call(mem, 0x23d4a8, [0; 4], [0.0; 4]).0;
        let delta = rand_unit(raw) * f32::from_bits(0x3f19_999a) + f32::from_bits(0xbe99_999a);
        jitter += delta;
        if jitter < f32::from_bits(0x3f4c_cccd) {
            jitter = f32::from_bits(0x3fcc_cccd) - jitter;
        }
        if f32::from_bits(0x3f99_999a) < jitter {
            jitter = f32::from_bits(0x4019_999a) - jitter;
        }
        let n_now = r32(mem, fan.wrapping_add(0x3b4)) as i32;
        let mut t = (i as f32) / ((n_now as f32) - 1.0f32);
        t = (t + t) - 1.0f32;
        let mut t2 = t * t;
        let angle = t * f25;
        hooks.call(mem, 0x250c10, [sin_out, cos_out, 0, 0], [angle, 0.0, 0.0, 0.0]);
        t2 = t2 * t2;
        let s = rf32(mem, sin_out);
        let c = rf32(mem, cos_out);
        let profile = 1.0f32 - t2;

        let v_fwd = scale4(fwd_v, c);
        let v_side = scale4(side_v, s);
        let horiz = add4(v_fwd, v_side);
        let mag = (jitter * speed) * profile;

        let base_off = scale4(scale4(board_dir, spread_w), t);
        let slot_off = fan.wrapping_add((i as u32) * 16);
        wvec4(mem, slot_off, base_off);

        let up_part = scale4(up_v, up_scale);
        let dir_sum = add4(horiz, up_part);
        let vel = scale4(dir_sum, mag);
        wvec4(mem, slot_off.wrapping_add(0x190), vel);

        let h = (height_scale * jitter) * profile;
        wf32(mem, fan.wrapping_add(0x340).wrapping_add((i as u32) * 4), h);
    }
}

/// `Fx_BrakeFan_Update` 0x12d108
pub fn fx_brake_fan_update(
    mem: &mut dyn SndMem,
    hooks: &mut dyn BoarderX3xHooks,
    fan: u32,
    bdr: u32,
    scratch: u32,
) {
    let decay = rf32(mem, fan.wrapping_add(0x10)) * f32::from_bits(0x3f2a_aaaa);
    wf32(mem, fan.wrapping_add(0x10), decay);

    let carve = rf32(mem, bdr.wrapping_add(0x1fc)).abs();
    let mut skip_emit = false;
    if r32(mem, bdr.wrapping_add(0x2e0)) == 2
        || !(f32::from_bits(0x3f33_3333) < carve)
        || r32(mem, bdr.wrapping_add(0x424)) != 2
    {
        w32(mem, fan.wrapping_add(0x14), 0);
        skip_emit = true;
    }

    if !skip_emit {
        let surf_idx = r32(mem, bdr.wrapping_add(0x290)).wrapping_mul(0x64);
        let app = r32(mem, G_APP);
        let race = r32(mem, app.wrapping_add(0x730));
        let surf_tbl = r32(mem, race.wrapping_add(0x24));
        let surf = surf_tbl.wrapping_add(surf_idx);
        let timer = rf32(mem, fan.wrapping_add(0x14));
        let mut do_emit = true;
        if !(timer <= 0.0f32) {
            let spray_k = rf32(mem, surf.wrapping_add(0x58));
            if !(spray_k < f32::from_bits(0x3ca3_d70a)) {
                wf32(mem, fan.wrapping_add(0x14), timer - f32::from_bits(0x3c88_8889));
                do_emit = false;
            }
        }
        if do_emit {
            let vel = rvec4(mem, bdr.wrapping_add(0x150));
            let speed = dot4(vel, vel).sqrt() * f32::from_bits(0x3f0a_27e6);
            if f32::from_bits(0x428f_e001) < speed {
                let speed = if f32::from_bits(0x4418_15ed) < speed {
                    f32::from_bits(0x4418_15ed)
                } else {
                    speed
                };
                let count = r32(mem, fan.wrapping_add(0x18)) as i32;
                if count < 5 {
                    w32(mem, fan.wrapping_add(0x18), (count + 1) as u32);
                }
                let head = ((r32(mem, fan.wrapping_add(0x1c)) as i32) + 4) % 5;
                w32(mem, fan.wrapping_add(0x1c), head as u32);

                let normal_ptr = bdr.wrapping_add(0x2a0);
                let normal = rvec4(mem, normal_ptr);
                let vn = dot4(vel, normal);
                let tan_vel = sub4(vel, scale4(normal, vn));

                let board_fwd = rvec4(mem, bdr.wrapping_add(0x4a60));
                let bn = dot4(board_fwd, normal);
                let board_tan = norm4(sub4(board_fwd, scale4(normal, bn)));
                let vel_dir = norm4(tan_vel);
                let mut side = cross3_w0(vel_dir, normal);
                if dot4(board_tan, side) < 0.0f32 {
                    side = scale4(side, -1.0f32);
                }

                let ring = fan.wrapping_add(0x20).wrapping_add((head as u32) * 0x3c0);
                wf32(mem, ring.wrapping_add(0x3b8), 0.0f32);
                w32(mem, ring.wrapping_add(0x3b4), 0xc);
                let life = (speed * f32::from_bits(0x3aac_5db5) + f32::from_bits(0x3e4c_cccd))
                    * f32::from_bits(0x3f7e_b7a0);
                wf32(mem, ring.wrapping_add(0x3bc), life);

                let render = r32(mem, bdr.wrapping_add(0x5ae0));
                copy16(mem, ring.wrapping_add(0x3a4), render.wrapping_add(0x470));
                wvec4(mem, ring.wrapping_add(0x330), tan_vel);
                copy16(mem, ring.wrapping_add(0x320), bdr.wrapping_add(0x2d0));

                let spray_k = rf32(mem, surf.wrapping_add(0x58));
                let height_scale = spray_k * f32::from_bits(0x3ecc_cccd);

                // Write temporary direction vectors into scratch for the Fx_BrakeFan_Emit call
                let fwd_s = scratch;
                let side_s = scratch.wrapping_add(0x10);
                let bdir_s = scratch.wrapping_add(0x20);
                wvec4(mem, fwd_s, vel_dir);
                wvec4(mem, side_s, side);
                wvec4(mem, bdir_s, board_tan);
                hooks.call6(
                    mem,
                    0x12c4d0,
                    [fan, ring, normal_ptr, fwd_s, side_s, bdir_s],
                    [speed, 80.0f32, height_scale, f32::from_bits(0x3ecc_cccd)],
                );

                let raw = hooks.call(mem, 0x23d4a8, [0; 4], [0.0; 4]).0;
                let r = rand_unit(raw) * f32::from_bits(0x3da3_d70a) + 0.0f32;
                let base = (1.0f32 - speed * f32::from_bits(0x3a81_4648)) * 0.25f32;
                let next_t = rf32(mem, fan.wrapping_add(0x14)) + (base + r);
                wf32(mem, fan.wrapping_add(0x14), next_t);
            }
        }
    }

    let count = r32(mem, fan.wrapping_add(0x18)) as i32;
    if count <= 0 {
        return;
    }
    let mut k = 0i32;
    loop {
        let head = r32(mem, fan.wrapping_add(0x1c)) as i32;
        let idx = (head + k) % 5;
        let ring = fan.wrapping_add(0x20).wrapping_add((idx as u32) * 0x3c0);
        let age = rf32(mem, ring.wrapping_add(0x3b8)) + f32::from_bits(0x3c88_8889);
        wf32(mem, ring.wrapping_add(0x3b8), age);
        if f32::from_bits(0x3f7e_b7a0) < age {
            w32(mem, fan.wrapping_add(0x18), k as u32);
            break;
        }
        let vel = scale4(rvec4(mem, ring.wrapping_add(0x330)), f32::from_bits(0x3f7b_62f9));
        wvec4(mem, ring.wrapping_add(0x330), vel);
        let step = scale4(vel, f32::from_bits(0x3c88_8889));
        let pos = add4(rvec4(mem, ring.wrapping_add(0x320)), step);
        wvec4(mem, ring.wrapping_add(0x320), pos);

        k += 1;
        if !(k < (r32(mem, fan.wrapping_add(0x18)) as i32)) {
            break;
        }
    }
}

/// `Fx_BoardTrail_SetPoint` 0x1306b0
#[allow(clippy::too_many_arguments)]
pub fn fx_board_trail_set_point(
    mem: &mut dyn SndMem,
    trail: u32,
    pos_ptr: u32,
    normal_ptr: u32,
    dir_ptr: u32,
    vel_ptr: u32,
    width: f32,
    alpha: f32,
) {
    let jitter = rf32(mem, trail.wrapping_add(0x30));
    let slot_idx = r32(mem, trail.wrapping_add(0x54));
    let entry = trail.wrapping_add(0x60).wrapping_add(slot_idx.wrapping_mul(0xa0));
    let a_scale = jitter * f32::from_bits(0x3f99_999a) + 1.0f32;
    let w_scale = jitter + 1.0f32;
    w32(mem, entry.wrapping_add(0x94), 0);
    wf32(mem, entry.wrapping_add(0x80), alpha * a_scale);

    let col = entry.wrapping_add(0x80);
    let zero = rf32(mem, entry.wrapping_add(0x94));
    let w_eff = width * w_scale;

    let clamp01 = |v: f32| -> f32 {
        if v < zero {
            zero
        } else if 1.0f32 < v {
            1.0f32
        } else {
            v
        }
    };
    let c1 = clamp01(rf32(mem, col.wrapping_add(4)));
    wf32(mem, col.wrapping_add(4), c1);
    let c2 = clamp01(rf32(mem, col.wrapping_add(8)));
    wf32(mem, col.wrapping_add(8), c2);
    let c3 = clamp01(rf32(mem, col.wrapping_add(0xc)));
    wf32(mem, col.wrapping_add(0xc), c3);
    let c0 = clamp01(rf32(mem, col));
    wf32(mem, col, c0);

    let vel = rvec4(mem, vel_ptr);
    let inv_len = 100.0f32 / dot4(vel, vel).sqrt();
    let pos = rvec4(mem, pos_ptr);
    let normal = rvec4(mem, normal_ptr);
    let dir = rvec4(mem, dir_ptr);

    for k in 0..4u32 {
        let s = (k as f32) * 0.25f32 * w_eff;
        let off = scale4(dir, s);
        wvec4(mem, entry.wrapping_add(0x40).wrapping_add(k * 16), off);
        let n_off = scale4(normal, 50.0f32);
        let base = sub4(pos, n_off);
        let p = add4(base, scale4(off, inv_len));
        wvec4(mem, entry.wrapping_add(k * 16), p);
    }

    let top = add4(pos, scale4(normal, 50.0f32));
    wvec4(mem, trail.wrapping_add(0x20), top);
}

/// `Fx_BoardTrail_Push` 0x130960
pub fn fx_board_trail_push(
    mem: &mut dyn SndMem,
    hooks: &mut dyn BoarderX3xHooks,
    trail: u32,
    col_ptr: u32,
    flag: u32,
) {
    let raw = hooks.call(mem, 0x23d4a8, [0; 4], [0.0; 4]).0;
    let delta = rand_unit(raw) * f32::from_bits(0x3e88_8889) + f32::from_bits(0xbe08_8889);
    let mut j = rf32(mem, trail.wrapping_add(0x30)) + delta;
    wf32(mem, trail.wrapping_add(0x30), j);
    if f32::from_bits(0x3e99_999a) < j {
        j = f32::from_bits(0x3f19_999a) - j;
        wf32(mem, trail.wrapping_add(0x30), j);
    }
    let j = rf32(mem, trail.wrapping_add(0x30));
    if j < f32::from_bits(0xbe99_999a) {
        wf32(mem, trail.wrapping_add(0x30), f32::from_bits(0xbf19_999a) - j);
    }
    let count = r32(mem, trail.wrapping_add(0x50)) as i32;
    if count < 0x4b {
        w32(mem, trail.wrapping_add(0x50), (count + 1) as u32);
    }
    let head = ((r32(mem, trail.wrapping_add(0x54)) as i32) + 0x4a) % 0x4b;
    w32(mem, trail.wrapping_add(0x54), head as u32);
    let entry = trail.wrapping_add(0x60).wrapping_add((head as u32).wrapping_mul(0xa0));
    copy16(mem, entry.wrapping_add(0x80), col_ptr);
    w32(mem, entry.wrapping_add(0x9c), flag);

    let step = r32(mem, trail.wrapping_add(4)) as i32;
    w32(mem, trail.wrapping_add(4), (step + 1) as u32);
    let u = (step as f32) * 0.25f32;
    let wrap = (ps2_trunc_i32(u * f32::from_bits(0x3c80_0000)) as f32) * 64.0f32 + 32.0f32;
    wf32(mem, entry.wrapping_add(0x90), u - wrap);

    let r = rf32(mem, entry.wrapping_add(0x84));
    let g = rf32(mem, entry.wrapping_add(0x88));
    let b = rf32(mem, entry.wrapping_add(0x8c));
    let avg = ((r + g) + b) * f32::from_bits(0x3eaa_aaab);
    let k = f32::from_bits(0x3f4c_cccd);
    wf32(mem, entry.wrapping_add(0x84), r + (avg - r) * k);
    wf32(mem, entry.wrapping_add(0x88), g + (avg - g) * k);
    wf32(mem, entry.wrapping_add(0x8c), b + (avg - b) * k);
}

/// `Fx_BoardTrack_GetLight` 0x1325b8
pub fn fx_board_track_get_light(mem: &dyn SndMem, _this: u32, render: u32, normal_ptr: u32) -> f32 {
    let amb = render.wrapping_add(0x400);
    let mut sum = (rf32(mem, amb.wrapping_add(4)) + rf32(mem, amb.wrapping_add(8)))
        + rf32(mem, amb.wrapping_add(0xc));
    let n = rvec4(mem, normal_ptr);
    for k in 0..3u32 {
        let lt = render.wrapping_add(0x410).wrapping_add(k * 0x10);
        let dir = rvec4(mem, lt.wrapping_add(0x30));
        let d = dot4(n, dir);
        if 0.0f32 < d {
            let c = (rf32(mem, lt.wrapping_add(4)) + rf32(mem, lt.wrapping_add(8)))
                + rf32(mem, lt.wrapping_add(0xc));
            sum += d * c;
        }
    }
    sum
}

/// `Fx_BoardTrack_DrawStrip` 0x1333c0
pub fn fx_board_track_draw_strip(
    mem: &mut dyn SndMem,
    hooks: &mut dyn BoarderX3xHooks,
    track: u32,
    use_full: u32,
    vbuf_base: u32,
) {
    let app = r32(mem, G_APP);
    let gfx = r32(mem, app.wrapping_add(0x724));
    let vt = r32(mem, gfx.wrapping_add(0x10));
    let adj = r16(mem, vt.wrapping_add(0xf8)) as i32;
    let fn_ptr = r32(mem, vt.wrapping_add(0xfc));
    let cam_mat = hooks.vcall(mem, fn_ptr, [gfx.wrapping_add(adj as u32), 0, 0, 0]);
    let cam_z = rvec4(mem, cam_mat.wrapping_add(0x20));
    let bias = scale4(cam_z, 10.0f32);

    let scale_i: i32 = if use_full != 0 { 0x80 } else { -0x40 };
    let scale_f = scale_i as f32;

    let mut side_flag: i32 = -1;
    let mut flip_v: u32 = 0;
    let mut vcount: i32 = 0;
    let mut prev0: u32 = 0;
    let mut prev1: u32 = 0;

    let emit_vert = |mem: &mut dyn SndMem, idx: i32, u: f32, v: f32, alpha: i32, p: [f32; 4]| -> u32 {
        let dst = vbuf_base.wrapping_add((idx as u32).wrapping_mul(0x30));
        wf32(mem, dst, u);
        wf32(mem, dst.wrapping_add(4), v);
        wf32(mem, dst.wrapping_add(8), 1.0f32);
        w32(mem, dst.wrapping_add(0x10), 0x80);
        w32(mem, dst.wrapping_add(0x14), 0x80);
        w32(mem, dst.wrapping_add(0x18), 0x80);
        w32(mem, dst.wrapping_add(0x1c), alpha as u32);
        wvec4(mem, dst.wrapping_add(0x20), p);
        dst
    };

    if r32(mem, track.wrapping_add(0x1950)) != 0 {
        let mut a1 = ps2_trunc_i32(rf32(mem, track.wrapping_add(0x30)) * scale_f);
        let mut a0 = ps2_trunc_i32(rf32(mem, track.wrapping_add(0x2c)) * scale_f);
        if a1 <= -1 {
            a1 = 0;
        }
        if a0 <= -1 {
            a0 = 0;
        }
        let (u0, u1) = if a1 < a0 {
            side_flag = 0;
            (0.0f32, rf32(mem, track.wrapping_add(0x3c)))
        } else {
            side_flag = 1;
            (rf32(mem, track.wrapping_add(0x3c)), 0.0f32)
        };
        let p0 = sub4(rvec4(mem, track), bias);
        let p1 = sub4(rvec4(mem, track.wrapping_add(0x10)), bias);
        prev0 = emit_vert(mem, 0, u0, 0.0f32, a0, p0);
        prev1 = emit_vert(mem, 1, u1, 0.0f32, a1, p1);
        vcount = 2;
        flip_v = (flip_v < 1) as u32;
    }

    let mut cur = (r32(mem, track.wrapping_add(0x1940)) as i32) - 1;
    let total = (r32(mem, track.wrapping_add(0x1944)) as i32) - 1;
    if total > 0 {
        for _ in 0..total {
            if cur <= -1 {
                cur += 0x64;
            }
            let entry = track.wrapping_add((cur as u32) << 6);
            let mut a0 = ps2_trunc_i32(rf32(mem, entry.wrapping_add(0x6c)) * scale_f);
            let mut a1 = ps2_trunc_i32(rf32(mem, entry.wrapping_add(0x70)) * scale_f);
            if a0 <= -1 {
                a0 = 0;
            }
            if a1 <= -1 {
                a1 = 0;
            }
            let (u0, u1) = if a1 < a0 {
                let u1 = rf32(mem, entry.wrapping_add(0x7c));
                if side_flag != 0 {
                    if side_flag != -1 {
                        a1 = 0;
                        a0 = 0;
                        w32(mem, prev0.wrapping_add(0x1c), 0);
                        w32(mem, prev1.wrapping_add(0x1c), 0);
                    }
                    side_flag = 0;
                }
                (0.0f32, u1)
            } else {
                let u0 = rf32(mem, entry.wrapping_add(0x7c));
                if side_flag != 1 {
                    if side_flag != -1 {
                        a1 = 0;
                        a0 = 0;
                        w32(mem, prev0.wrapping_add(0x1c), 0);
                        w32(mem, prev1.wrapping_add(0x1c), 0);
                    }
                    side_flag = 1;
                }
                (u0, 0.0f32)
            };
            let v_coord = if flip_v != 0 { 1.0f32 } else { 0.0f32 };
            let p0 = sub4(rvec4(mem, entry.wrapping_add(0x40)), bias);
            prev0 = emit_vert(mem, vcount, u0, v_coord, a0, p0);
            vcount += 1;
            let p1 = sub4(rvec4(mem, entry.wrapping_add(0x50)), bias);
            prev1 = emit_vert(mem, vcount, u1, v_coord, a1, p1);
            flip_v ^= 1;
            vcount += 1;

            if r32(mem, entry.wrapping_add(0x78)) != 0 {
                if vcount >= 3 {
                    let vt = r32(mem, gfx.wrapping_add(0x10));
                    let adj = r16(mem, vt.wrapping_add(0x220)) as i32;
                    let fn_ptr = r32(mem, vt.wrapping_add(0x224));
                    hooks.vcall(mem, fn_ptr, [gfx.wrapping_add(adj as u32), vcount as u32, vbuf_base, 0]);
                }
                vcount = 0;
            }
            cur -= 1;
        }
    }

    if vcount >= 3 {
        let vt = r32(mem, gfx.wrapping_add(0x10));
        let adj = r16(mem, vt.wrapping_add(0x220)) as i32;
        let fn_ptr = r32(mem, vt.wrapping_add(0x224));
        hooks.vcall(mem, fn_ptr, [gfx.wrapping_add(adj as u32), vcount as u32, vbuf_base, 0]);
    }
}

/// `cBoarderRender::vf7_1356f8` 0x1356f8
pub fn boarder_render_vf7(
    mem: &mut dyn SndMem,
    hooks: &mut dyn BoarderX3xHooks,
    render: u32,
    scratch: u32,
) {
    hooks.call(mem, 0x135eb8, [render, 0, 0, 0], [0.0; 4]);
    let bdr = r32(mem, render);
    let skel_ptr = r32(mem, bdr.wrapping_add(0x4494));
    let mats = if skel_ptr != 0 { r32(mem, skel_ptr.wrapping_add(4)) } else { 0 };
    w32(mem, render.wrapping_add(4), 0);

    let spin_boost = r32(mem, bdr.wrapping_add(0x13c));
    let active = r32(mem, render.wrapping_add(0x3ec));

    if spin_boost != 0 {
        if active == 0 {
            // Build emitter descriptor at scratch (0xd0 bytes)
            let desc = scratch;
            for k in 0..(0xd0 / 4) {
                w32(mem, desc.wrapping_add(k * 4), 0);
            }
            wf32(mem, desc, f32::from_bits(0x3ee4_1d84));
            w32(mem, desc.wrapping_add(0xc), 0x3c);
            wf32(mem, desc.wrapping_add(0x20), 1.0f32);
            wf32(mem, desc.wrapping_add(0x24), f32::from_bits(0x3fa8_1d88));
            wf32(mem, desc.wrapping_add(0x28), f32::from_bits(0x3fa5_031b));
            wf32(mem, desc.wrapping_add(0x2c), f32::from_bits(0x3f85_57fc));
            wf32(mem, desc.wrapping_add(0x4c), f32::from_bits(0x3f9e_b5c5));
            wf32(mem, desc.wrapping_add(0x60), f32::from_bits(0x41b3_1770));
            wf32(mem, desc.wrapping_add(0x68), f32::from_bits(0x4020_0887));
            wf32(mem, desc.wrapping_add(0x70), f32::from_bits(0x3f7d_87f5));
            let inv60 = 1.0f32 / 60.0f32;
            let grav = [0.0f32, 0.0f32, f32::from_bits(0xc251_4355) * inv60, 60.0f32 * inv60];
            wvec4(mem, desc.wrapping_add(0x80), grav);
            let app = r32(mem, G_APP);
            let tex_tbl = r32(mem, app.wrapping_add(0x30));
            let tex_id = r32(mem, tex_tbl.wrapping_add(0x50));
            w32(mem, desc.wrapping_add(0x90), tex_id);
            wf32(mem, desc.wrapping_add(0xbc), 1.0f32);
            wf32(mem, desc.wrapping_add(0xcc), 1.0f32);
            w32(mem, render.wrapping_add(0x3ec), 1);

            let tip_pos = |mem: &dyn SndMem, hand_off: u32, elbow_off: u32| -> [f32; 4] {
                let h = rvec4(mem, mats.wrapping_add(hand_off));
                let e = rvec4(mem, mats.wrapping_add(elbow_off));
                let d = [h[0] - e[0], h[1] - e[1], h[2] - e[2]];
                let len = ((d[0] * d[0] + d[1] * d[1]) + d[2] * d[2]).sqrt();
                let u = if len != 0.0f32 {
                    let inv = 1.0f32 / len;
                    [d[0] * inv, d[1] * inv, d[2] * inv]
                } else {
                    d
                };
                let reach = f32::from_bits(0x4044_5956);
                [h[0] + u[0] * reach, h[1] + u[1] * reach, h[2] + u[2] * reach, 1.0f32]
            };

            let p_l = tip_pos(mem, 0x330, 0x2f0);
            wvec4(mem, desc.wrapping_add(0xa0), p_l);
            let race = r32(mem, r32(mem, G_APP).wrapping_add(0x730));
            let pm = r32(mem, race.wrapping_add(0x80));
            let h_l = hooks.call(mem, 0x1d9060, [pm, desc, 0, 0], [0.0; 4]).0;
            w32(mem, render.wrapping_add(0x3f0), h_l);

            let p_r = tip_pos(mem, 0x230, 0x1f0);
            wvec4(mem, desc.wrapping_add(0xa0), p_r);
            let race = r32(mem, r32(mem, G_APP).wrapping_add(0x730));
            let pm = r32(mem, race.wrapping_add(0x80));
            let h_r = hooks.call(mem, 0x1d9060, [pm, desc, 0, 0], [0.0; 4]).0;
            w32(mem, render.wrapping_add(0x3f4), h_r);
        }
    } else if active != 0 {
        w32(mem, render.wrapping_add(0x3ec), 0);
        let h_l = r32(mem, render.wrapping_add(0x3f0));
        hooks.call(mem, 0x23d5d0, [0x0036_9af0, h_l, 0, 0], [0.0; 4]);
        let h_l = r32(mem, render.wrapping_add(0x3f0));
        let pm = r32(mem, r32(mem, r32(mem, G_APP).wrapping_add(0x730)).wrapping_add(0x80));
        hooks.call(mem, 0x1d9138, [pm, h_l, 0, 0], [0.0; 4]);
        w32(mem, render.wrapping_add(0x3f0), u32::MAX);

        let h_r = r32(mem, render.wrapping_add(0x3f4));
        hooks.call(mem, 0x23d5d0, [0x0036_9b08, h_r, 0, 0], [0.0; 4]);
        let h_r = r32(mem, render.wrapping_add(0x3f4));
        let pm = r32(mem, r32(mem, r32(mem, G_APP).wrapping_add(0x730)).wrapping_add(0x80));
        hooks.call(mem, 0x1d9138, [pm, h_r, 0, 0], [0.0; 4]);
        w32(mem, render.wrapping_add(0x3f4), u32::MAX);
    }

    let race = r32(mem, r32(mem, G_APP).wrapping_add(0x730));
    let paused = hooks.call(mem, 0x17f078, [race, 0, 0, 0], [0.0; 4]).0;
    if paused == 0 {
        let fx = r32(mem, render.wrapping_add(0x3e0));
        let bdr = r32(mem, render);
        hooks.call(mem, 0x1350c0, [fx, bdr, 0, 0], [0.0; 4]);
        hooks.call(mem, 0x136148, [render, 0, 0, 0], [0.0; 4]);

        if r32(mem, render.wrapping_add(0x3ec)) != 0 {
            for k in 0..2u32 {
                let h = r32(mem, render.wrapping_add(0x3f0).wrapping_add(k * 4));
                let pm = r32(mem, r32(mem, r32(mem, G_APP).wrapping_add(0x730)).wrapping_add(0x80));
                let node = hooks.call(mem, 0x1d9108, [pm, h, 0, 0], [0.0; 4]).0;
                let val = rf32(mem, render.wrapping_add(0xc));
                wf32(mem, node.wrapping_add(0xd0), val);
            }
            let pos_s = scratch.wrapping_add(0x100);
            let vel_s = scratch.wrapping_add(0x110);
            let dt = f32::from_bits(0x3c88_8889);
            let reach = f32::from_bits(0x4044_5956);

            let update_hand = |mem: &mut dyn SndMem, hooks: &mut dyn BoarderX3xHooks, hand_off: u32, elbow_off: u32, handle_off: u32| {
                let h = rvec4(mem, mats.wrapping_add(hand_off));
                let e = rvec4(mem, mats.wrapping_add(elbow_off));
                let u = norm4(sub4(h, e));
                let tip = add4(h, scale4(u, reach));
                let bdr = r32(mem, render);
                let v = scale4(rvec4(mem, bdr.wrapping_add(0x150)), dt);
                wvec4(mem, pos_s, tip);
                wvec4(mem, vel_s, v);
                let pm = r32(mem, r32(mem, r32(mem, G_APP).wrapping_add(0x730)).wrapping_add(0x80));
                let handle = r32(mem, render.wrapping_add(handle_off));
                hooks.call(mem, 0x1d9208, [pm, handle, pos_s, vel_s], [0.0; 4]);
            };
            update_hand(mem, hooks, 0x330, 0x2f0, 0x3f0);
            update_hand(mem, hooks, 0x230, 0x1f0, 0x3f4);
        }
    }

    let bdr = r32(mem, render);
    if r32(mem, bdr.wrapping_add(0x41c)) == 1 {
        let obj = r32(mem, render.wrapping_add(0x3e4));
        hooks.call(mem, 0x133940, [obj, bdr, 0, 0], [0.0; 4]);
    }
    let bdr = r32(mem, render);
    if r32(mem, bdr.wrapping_add(0x41c)) != 1 {
        let obj = r32(mem, render.wrapping_add(0x3e8));
        hooks.call(mem, 0x1343d0, [obj, bdr, 0, 0], [0.0; 4]);
    }
}

/// `Boarder_EmitBrakeSpray` 0x136e70
pub fn boarder_emit_brake_spray(
    mem: &mut dyn SndMem,
    hooks: &mut dyn BoarderX3xHooks,
    render: u32,
    a1: u32,
    a2: u32,
    a3: u32,
) {
    let fx = r32(mem, render.wrapping_add(0x3e0));
    let bdr = r32(mem, render);
    hooks.call6(mem, 0x135258, [fx, bdr, a1, a2, a3, 0], [0.0; 4]);
}

/// `Boarder_SpawnLandingPuffs` 0x136e90
pub fn boarder_spawn_landing_puffs(
    mem: &mut dyn SndMem,
    hooks: &mut dyn BoarderX3xHooks,
    render: u32,
) {
    let fx = r32(mem, render.wrapping_add(0x3e0));
    let bdr = r32(mem, render);
    hooks.call(mem, 0x135268, [fx, bdr, 0, 0], [0.0; 4]);
}

/// `RailNode_Enable` 0x1403c0
pub fn rail_node_enable(mem: &mut dyn SndMem, hooks: &mut dyn BoarderX3xHooks, node: u32) {
    let idx = r32(mem, node.wrapping_add(0x34));
    if idx == u32::MAX {
        return;
    }
    let rail = hooks.call(mem, 0x2609b0, [G_RAIL_MAN, idx, 0, 0], [0.0; 4]).0;
    let flags = r32(mem, rail.wrapping_add(0x18)) | 1;
    w32(mem, rail.wrapping_add(0x18), flags);
}

/// `RailNode_Disable` 0x140400
pub fn rail_node_disable(mem: &mut dyn SndMem, hooks: &mut dyn BoarderX3xHooks, node: u32) {
    let idx = r32(mem, node.wrapping_add(0x34));
    if idx == u32::MAX {
        return;
    }
    let rail = hooks.call(mem, 0x2609b0, [G_RAIL_MAN, idx, 0, 0], [0.0; 4]).0;
    let flags = r32(mem, rail.wrapping_add(0x18)) & !1;
    w32(mem, rail.wrapping_add(0x18), flags);
}

/// `RailMan_ApplyRailState` 0x148ed8
pub fn rail_man_apply_rail_state(
    mem: &mut dyn SndMem,
    hooks: &mut dyn BoarderX3xHooks,
    man: u32,
    index: u32,
) {
    let entry = man.wrapping_add(0x28).wrapping_add(index << 2);
    let spline = r16(mem, entry) as i32 as u32;
    hooks.call(mem, 0x2609b0, [G_RAIL_MAN, spline, 0, 0], [0.0; 4]);
    let on = r16(mem, entry.wrapping_add(2));
    let spline2 = r16(mem, entry) as i32 as u32;
    let rail = hooks.call(mem, 0x2609b0, [G_RAIL_MAN, spline2, 0, 0], [0.0; 4]).0;
    let flags = if on != 0 {
        r32(mem, rail.wrapping_add(0x18)) | 1
    } else {
        r32(mem, rail.wrapping_add(0x18)) & !1
    };
    w32(mem, rail.wrapping_add(0x18), flags);
}

/// `Vibration_Construct` 0x150a70
pub fn vibration_construct(mem: &mut dyn SndMem, vib: u32, pad: u32) -> u32 {
    w32(mem, vib, pad);
    w32(mem, vib.wrapping_add(4), 0);
    vib
}

/// `Rumble_Impact` 0x150a80
pub fn rumble_impact(
    mem: &mut dyn SndMem,
    hooks: &mut dyn BoarderX3xHooks,
    vib: u32,
    vel_ptr: u32,
    normal_ptr: u32,
) {
    let d = dot4(rvec4(mem, vel_ptr), rvec4(mem, normal_ptr));
    let scaled = d * f32::from_bits(0xbfb1_c71c);
    let level = if scaled < 0.0f32 {
        0.0f32
    } else if 2.0f32 < scaled {
        2.0f32
    } else {
        scaled
    };
    if f32::from_bits(0x3e99_999a) < level {
        let app = r32(mem, G_APP);
        let race = r32(mem, app.wrapping_add(0x730));
        let lesson = r32(mem, race.wrapping_add(0x40));
        let blocked = if lesson == 0 {
            false
        } else {
            let step = r32(mem, lesson.wrapping_add(0x20)) as i32;
            step != 0 && step < 0xa
        };
        if !blocked {
            let raw = level * f32::from_bits(0x3fd5_5555);
            let dur = if raw < f32::from_bits(0x3ca3_d70a) {
                f32::from_bits(0x3ca3_d70a)
            } else if f32::from_bits(0x3dcc_cccd) < raw {
                f32::from_bits(0x3dcc_cccd)
            } else {
                raw
            };
            let ticks = ps2_trunc_i32(dur * 60.0f32) as u32;
            let pad = r32(mem, vib);
            let vt = r32(mem, pad.wrapping_add(0x38));
            let adj = r16(mem, vt.wrapping_add(0x20)) as i32;
            let fn_ptr = r32(mem, vt.wrapping_add(0x24));
            hooks.vcall(mem, fn_ptr, [pad.wrapping_add(adj as u32), 1, ticks, 0]);
        }
    }
    if rf32(mem, vib.wrapping_add(4)) < level {
        wf32(mem, vib.wrapping_add(4), level);
    }
}

/// `Boarder_UpdateSlopeTimeScale` 0x153130
pub fn boarder_update_slope_time_scale(
    mem: &mut dyn SndMem,
    hooks: &mut dyn BoarderX3xHooks,
    player: u32,
) {
    let mut scale = 1.0f32;
    let bdr = r32(mem, player);
    let idx = r32(mem, bdr.wrapping_add(0x100)) as i32;
    if idx >= 0 {
        let rec = bdr.wrapping_add(0x40).wrapping_add((idx as u32) << 5);
        let arg = (rf32(mem, rec.wrapping_add(4)) - rf32(mem, bdr.wrapping_add(0x370))) + PI;
        let c = hooks.call(mem, 0x250e98, [0; 4], [arg, 0.0, 0.0, 0.0]).1;
        let bdr = r32(mem, player);
        let proj = rf32(mem, rec) * c;
        let thresh = rf32(mem, bdr.wrapping_add(0x104));
        if proj < thresh {
            scale = ((proj - thresh) / thresh + scale) * f32::from_bits(0x3f8c_09ec);
        }
    }
    let clamped = if scale < 1.0f32 {
        1.0f32
    } else if f32::from_bits(0x3f95_364b) < scale {
        f32::from_bits(0x3f95_364b)
    } else {
        scale
    };
    let bdr = r32(mem, player);
    hooks.call(mem, 0x11cff0, [bdr, 0, 0, 0], [clamped, 0.0, 0.0, 0.0]);
}

/// `cPlayer::vf7_153390` 0x153390
pub fn player_vf7(mem: &mut dyn SndMem, hooks: &mut dyn BoarderX3xHooks, player: u32) {
    let bdr = r32(mem, player);
    hooks.call(mem, 0x117198, [bdr, 0, 0, 0], [0.0; 4]);
    let app = r32(mem, G_APP);
    let race = r32(mem, app.wrapping_add(0x730));
    let lesson = r32(mem, race.wrapping_add(0x40));
    if lesson != 0 {
        let step = r32(mem, lesson.wrapping_add(0x20)) as i32;
        if step != 0 && step < 0xa {
            return;
        }
    }
    let vib = r32(mem, player.wrapping_add(0x874));
    hooks.call(mem, 0x150d18, [vib, 0, 0, 0], [0.0; 4]);
}

/// `cCamControl::cCamControl` 0x1781c0
pub fn cam_control_construct(
    mem: &mut dyn SndMem,
    hooks: &mut dyn BoarderX3xHooks,
    ctrl: u32,
) -> u32 {
    hooks.call(mem, 0x17cf50, [ctrl, 0, 0, 0], [0.0; 4]);
    w32(mem, ctrl.wrapping_add(8), G_CAM_CTRL_VTABLE);
    hooks.call(mem, 0x173a88, [G_CAM_GLOBAL, 0, 0, 0], [0.0; 4]);
    w32(mem, G_CAM_STATE_777C, 1);
    w32(mem, G_CAM_STATE_7778, 1);
    w32(mem, G_CAM_STATE_7780, 0);
    hooks.call(mem, 0x1782d0, [0; 4], [0.0; 4]);
    w32(mem, G_CAM_STATE_68A0, 7);
    w32(mem, G_CAM_STATE_7774, 0);
    w32(mem, G_CAM_STATE_7770, 0);
    ctrl
}

/// `BdrLoad_LoadRider` 0x2010c8
pub fn bdr_load_load_rider(
    mem: &mut dyn SndMem,
    hooks: &mut dyn BoarderX3xHooks,
    _loader: u32,
    bdr: u32,
    with_render: u32,
) {
    hooks.call(mem, 0x204068, [bdr.wrapping_add(0x4838), 0, 0, 0], [0.0; 4]);
    if with_render != 0 {
        let render = r32(mem, bdr.wrapping_add(0x5ae0));
        let target = r32(mem, render.wrapping_add(8));
        hooks.call(mem, 0x1c8c70, [target, 0, 0, 0], [0.0; 4]);
    }
}

/// `BdrLoad_BuildSkin` 0x201138
pub fn bdr_load_build_skin(
    mem: &mut dyn SndMem,
    hooks: &mut dyn BoarderX3xHooks,
    loader: u32,
    req: u32,
    scratch: u32,
) {
    while r32(mem, loader) != 0 {
        let app = r32(mem, G_APP);
        let gfx = r32(mem, app.wrapping_add(0x724));
        let vt = r32(mem, gfx.wrapping_add(0x10));
        let adj = r16(mem, vt.wrapping_add(0x78)) as i32;
        let fn_ptr = r32(mem, vt.wrapping_add(0x7c));
        if hooks.vcall(mem, fn_ptr, [gfx.wrapping_add(adj as u32), 0, 0, 0]) != 0 {
            break;
        }
    }

    let bdr = r32(mem, req.wrapping_add(4));
    let flags = r32(mem, req.wrapping_add(0xc));
    let prof = r32(mem, bdr.wrapping_add(0x464));
    let anim = bdr.wrapping_add(0x4838);
    let skin = bdr.wrapping_add(0x79c);

    let s_sp0 = scratch;
    let s_sp10 = scratch.wrapping_add(0x10);
    let s_sp20 = scratch.wrapping_add(0x20);

    if (flags >> 8) & 1 != 0 {
        hooks.call(mem, 0x117170, [bdr, 0, 0, 0], [0.0; 4]);
        let r20 = r32(mem, req.wrapping_add(0x20));
        let r1c = r32(mem, req.wrapping_add(0x1c));
        let r24 = r32(mem, req.wrapping_add(0x24));
        hooks.call(mem, 0x208468, [s_sp20, r20, 0, 0], [0.0; 4]);
        hooks.call(mem, 0x208468, [s_sp0, r1c, 0, 0], [0.0; 4]);
        hooks.call(mem, 0x208468, [s_sp10, r24, 0, 0], [0.0; 4]);

        let mask = r8(mem, req.wrapping_add(0xc)) as u32;
        let mut lods = [0u32; 4];
        let mut nlods = 0usize;
        for bit in 0..4u32 {
            if ((mask >> bit) & 1) != 0 {
                lods[nlods] = bit;
                nlods += 1;
            }
        }
        hooks.call(mem, 0x207b58, [skin, nlods as u32, 0, 0], [0.0; 4]);

        for (i, &lod) in lods.iter().take(nlods).enumerate() {
            let char_idx = r32(mem, prof.wrapping_add(0x40));
            let outfit = r32(mem, prof.wrapping_add(0x44));
            let body_idx = r32(mem, prof.wrapping_add(0x58));
            let head_idx = r32(mem, prof.wrapping_add(0x50));

            let board_off = char_idx.wrapping_mul(0xc).wrapping_add(outfit << 2);
            let board_off = if lod == 3 { board_off.wrapping_add(0x18) } else { board_off };
            let board_id = r32(mem, G_BDR_TBL_1998.wrapping_add(board_off));

            let mut part_count = u32::from(board_id != 0);
            let body_base = G_BDR_TBL_1588
                .wrapping_add(body_idx.wrapping_mul(0x50))
                .wrapping_add(lod.wrapping_mul(0x14));
            for k in 0..5u32 {
                if r32(mem, body_base.wrapping_add(k * 4)) != 0 {
                    part_count += 1;
                }
            }
            let head_base = G_BDR_TBL_1318
                .wrapping_add(head_idx.wrapping_mul(0x30))
                .wrapping_add(lod.wrapping_mul(0xc));
            for k in 0..3u32 {
                if r32(mem, head_base.wrapping_add(k * 4)) != 0 {
                    part_count += 1;
                }
            }

            let slot = r32(mem, skin.wrapping_add(0x3f18)).wrapping_add((i as u32).wrapping_mul(0x5900));
            hooks.call(mem, 0x206d68, [slot, part_count, 0, 0], [0.0; 4]);
            if lod == 3 {
                w32(mem, skin.wrapping_add(0x3f20), slot);
            }

            let head_row = |mem: &dyn SndMem, off: u32| -> u32 {
                let h = r32(mem, prof.wrapping_add(0x50));
                r32(
                    mem,
                    G_BDR_TBL_1318
                        .wrapping_add(h.wrapping_mul(0x30))
                        .wrapping_add(lod.wrapping_mul(0xc))
                        .wrapping_add(off),
                )
            };
            let body_row = |mem: &dyn SndMem, off: u32| -> u32 {
                let b = r32(mem, prof.wrapping_add(0x58));
                r32(
                    mem,
                    G_BDR_TBL_1588
                        .wrapping_add(b.wrapping_mul(0x50))
                        .wrapping_add(lod.wrapping_mul(0x14))
                        .wrapping_add(off),
                )
            };

            let id = head_row(mem, 0);
            hooks.call(mem, 0x201118, [loader, id, slot, s_sp0], [0.0; 4]);
            hooks.call(mem, 0x201118, [loader, board_id, slot, s_sp10], [0.0; 4]);
            let id = body_row(mem, 8);
            hooks.call(mem, 0x201118, [loader, id, slot, s_sp20], [0.0; 4]);
            let id = head_row(mem, 8);
            hooks.call(mem, 0x201118, [loader, id, slot, s_sp0], [0.0; 4]);
            let id = body_row(mem, 0xc);
            hooks.call(mem, 0x201118, [loader, id, slot, s_sp20], [0.0; 4]);
            let id = body_row(mem, 0x10);
            hooks.call(mem, 0x201118, [loader, id, slot, s_sp20], [0.0; 4]);
            let id = body_row(mem, 0);
            hooks.call(mem, 0x201118, [loader, id, slot, s_sp20], [0.0; 4]);
            let id = body_row(mem, 4);
            hooks.call(mem, 0x201118, [loader, id, slot, s_sp20], [0.0; 4]);
            let id = head_row(mem, 4);
            hooks.call(mem, 0x201118, [loader, id, slot, s_sp0], [0.0; 4]);
        }
    } else if (flags >> 9) & 1 != 0 {
        let r24 = r32(mem, req.wrapping_add(0x24));
        hooks.call(mem, 0x208468, [s_sp0, r24, 0, 0], [0.0; 4]);
        let mask = r8(mem, req.wrapping_add(0xc)) as u32;
        let mut lods = [0u32; 4];
        let mut nlods = 0usize;
        for bit in 0..4u32 {
            if ((mask >> bit) & 1) != 0 {
                lods[nlods] = bit;
                nlods += 1;
            }
        }
        for (i, &lod) in lods.iter().take(nlods).enumerate() {
            let char_idx = r32(mem, prof.wrapping_add(0x40));
            let outfit = r32(mem, prof.wrapping_add(0x44));
            let board_off = char_idx.wrapping_mul(0xc).wrapping_add(outfit << 2);
            let board_off = if lod == 3 { board_off.wrapping_add(0x18) } else { board_off };
            let board_id = r32(mem, G_BDR_TBL_1998.wrapping_add(board_off));
            let slot = r32(mem, skin.wrapping_add(0x3f18)).wrapping_add((i as u32).wrapping_mul(0x5900));
            hooks.call(mem, 0x201118, [loader, board_id, slot, s_sp0], [0.0; 4]);
        }
    }

    let flags = r32(mem, req.wrapping_add(0xc));
    if ((flags >> 0xb) & 1) != 0 || ((flags >> 8) & 1) != 0 || ((flags >> 9) & 1) != 0 {
        hooks.call(mem, 0x2082b8, [skin, anim, 0, 0], [0.0; 4]);
        let mode = r32(mem, req.wrapping_add(8));
        if mode == 0 {
            for k in 0..5u32 {
                let p = r32(mem, req.wrapping_add(0x3c).wrapping_add(k * 4));
                if p != 0 {
                    hooks.call(mem, 0x2042e8, [anim, p, 0, 0], [0.0; 4]);
                }
            }
            if (r8(mem, req.wrapping_add(0xc)) & 8) != 0 {
                let render = r32(mem, bdr.wrapping_add(0x5ae0));
                let target = r32(mem, render.wrapping_add(8));
                hooks.call(mem, 0x1c8c70, [target, 0, 0, 0], [0.0; 4]);
            }
        } else {
            for k in 0..5u32 {
                let p = r32(mem, req.wrapping_add(0x3c).wrapping_add(k * 4));
                if p != 0 {
                    hooks.call(mem, 0x2043f8, [anim, p, 0, 0], [0.0; 4]);
                }
            }
        }
        let flags = r32(mem, req.wrapping_add(0xc));
        if ((flags >> 8) & 1) != 0 || ((flags >> 9) & 1) != 0 {
            hooks.call(mem, 0x208328, [skin, anim, 0, 0], [0.0; 4]);
        }
    }

    let flags = r32(mem, req.wrapping_add(0xc));
    if ((flags >> 8) & 1) != 0 || ((flags >> 9) & 1) != 0 {
        let scale = rf32(mem, prof.wrapping_add(0x60));
        hooks.call(mem, 0x207198, [skin, bdr.wrapping_add(0x4ae0), 0, 0], [scale, 0.0, 0.0, 0.0]);
    }
    let flags = r32(mem, req.wrapping_add(0xc));
    if ((flags >> 8) & 1) != 0 || ((flags >> 9) & 1) != 0 {
        let scale = rf32(mem, prof.wrapping_add(0x60));
        hooks.call(mem, 0x208220, [skin, 0, 0, 0], [scale, 0.0, 0.0, 0.0]);
    }
    w32(mem, skin.wrapping_add(0x3f14), 1);
}

/// `Spline_GetLength` 0x251968
pub fn spline_get_length(mem: &dyn SndMem, spline: u32) -> f32 {
    let inner = r32(mem, spline.wrapping_add(0xc));
    let list = r32(mem, inner.wrapping_add(0x58));
    let n = r32(mem, list.wrapping_add(0x1c)) as i32;
    let mut sum = 0.0f32;
    if n > 0 {
        let mut node = r32(mem, list.wrapping_add(0x20));
        for _ in 0..n {
            sum += rf32(mem, node.wrapping_add(0x74));
            node = r32(mem, node.wrapping_add(0x54));
        }
    }
    sum
}

/// `SurfaceTable_Destruct` 0x2575b0
pub fn surface_table_destruct() {}
