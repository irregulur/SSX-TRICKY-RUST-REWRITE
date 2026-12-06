//! 1:1 port of all 16 remaining `ported` `ai` functions (`0x115df0..0x1fa108`,
//! row X3p) from `SLUS_203.26`, bringing `ai` to 100% `checked`.

use crate::libsnd_dsp::SndMem;
use crate::render_x3_check::RenderX3Env;

pub const GLOBAL_AI_PMF_TABLE: u32 = 0x0031_d318; // 0x320000 - 0x2ce8
pub const GLOBAL_RIVAL_MODE_FLAG: u32 = 0x0032_de8c; // 0x330000 - 0x2174
pub const GLOBAL_TRICK_SLOT_TABLE: u32 = 0x0033_3098;
pub const GLOBAL_APP_PTR: u32 = 0x0033_7c58;
pub const GLOBAL_MEM_HEAP: u32 = 0x0034_5e48;
pub const VTABLE_SPLINE_MODEL_NODE: u32 = 0x0039_a710; // 0x3a0000 - 0x58f0
pub const RO_SPLINE_MODEL_TAG: u32 = 0x0039_a6f8; // 0x3a0000 - 0x5908

fn r_f32(mem: &dyn SndMem, addr: u32) -> f32 {
    f32::from_bits(mem.r32(addr))
}

fn w_f32(mem: &mut dyn SndMem, addr: u32, val: f32) {
    mem.w32(addr, val.to_bits());
}

fn vec4_len(mem: &dyn SndMem, addr: u32) -> f32 {
    let x = r_f32(mem, addr);
    let y = r_f32(mem, addr.wrapping_add(4));
    let z = r_f32(mem, addr.wrapping_add(8));
    let w = r_f32(mem, addr.wrapping_add(12));
    (((x * x + y * y) + z * z) + w * w).sqrt()
}

fn call_vtable(
    mem: &mut dyn SndMem,
    env: &mut dyn RenderX3Env,
    this: u32,
    vptr_off: u32,
    slot_off: u32,
    extra_args: &[u32],
) -> u32 {
    let vt = mem.r32(this.wrapping_add(vptr_off));
    let delta = mem.r16(vt.wrapping_add(slot_off)) as i16 as i32 as u32;
    let fn_ptr = mem.r32(vt.wrapping_add(slot_off.wrapping_add(4)));
    let mut args = Vec::with_capacity(1 + extra_args.len());
    args.push(this.wrapping_add(delta));
    args.extend_from_slice(extra_args);
    env.call(mem, fn_ptr, &args)
}

fn call_pmf(
    mem: &mut dyn SndMem,
    env: &mut dyn RenderX3Env,
    this: u32,
    pmf_addr: u32,
    extra_args: &[u32],
) {
    let index = mem.r16(pmf_addr.wrapping_add(2)) as i16 as i32;
    let delta = mem.r16(pmf_addr) as i16 as i32;
    let (fn_ptr, adj) = if index > 0 {
        let voff = mem.r16(pmf_addr.wrapping_add(4)) as i16 as i32 as u32;
        let vptr = mem.r32(this.wrapping_add(voff));
        let entry = vptr.wrapping_add(((index << 3) - 8) as u32);
        let vdelta = mem.r16(entry) as i16 as i32;
        let pfn = mem.r32(entry.wrapping_add(4));
        (pfn, delta.wrapping_add(vdelta))
    } else {
        let pfn = mem.r32(pmf_addr.wrapping_add(4));
        (pfn, delta)
    };
    let mut args = Vec::with_capacity(1 + extra_args.len());
    args.push(this.wrapping_add(adj as u32));
    args.extend_from_slice(extra_args);
    env.call(mem, fn_ptr, &args);
}

fn copy_pmf8(mem: &mut dyn SndMem, dst: u32, src: u32) {
    for i in 0..8u32 {
        let b = mem.r8(src.wrapping_add(i));
        mem.w8(dst.wrapping_add(i), b);
    }
}

fn wrap_angle_pi(diff: f32) -> f32 {
    let inv_2pi = f32::from_bits(0x3e22_f983);
    let two_pi = f32::from_bits(0x40c9_0fdb);
    let q = diff * inv_2pi + 0.5f32;
    let mut fl = (q as i32) as f32;
    if q < fl {
        fl -= 1.0f32;
    }
    diff - fl * two_pi
}

fn set_steer_bits(mem: &mut dyn SndMem, ctl: u32, steer: f32) {
    let mut w = mem.r32(ctl);
    w &= 0xffff_f81f;
    let v = ((steer * 31.0f32) as i32 as u32 & 0x3f) << 5;
    mem.w32(ctl, w | v);
}

fn set_brake_max(mem: &mut dyn SndMem, ctl: u32) {
    let w = (mem.r32(ctl) & 0xff81_ffff) | 0x003e_0000;
    mem.w32(ctl, w);
}

/// `AIWorld_ClearSlots` 0x115df0
pub fn ai_world_clear_slots(mem: &mut dyn SndMem, this: u32) {
    let mut p0 = this.wrapping_add(0xc);
    let mut p1 = this.wrapping_add(0x36c);
    for _ in 0..0x6cu32 {
        mem.w32(p0, 0);
        mem.w16(p0.wrapping_add(4), 0);
        mem.w16(p0.wrapping_add(6), 0);
        mem.w32(p1, 0xffff_ffff);
        p0 = p0.wrapping_add(8);
        p1 = p1.wrapping_add(4);
    }
}

/// `AIComputer_RandomEasyTrick` 0x11d3d8
pub fn ai_computer_random_easy_trick(
    mem: &mut dyn SndMem,
    env: &mut dyn RenderX3Env,
    boarder: u32,
) -> u32 {
    let cfg = mem.r32(boarder.wrapping_add(0x464));
    let style = mem.r32(cfg.wrapping_add(0x44));
    let stance = mem.r32(cfg.wrapping_add(0x5c));
    let base = GLOBAL_TRICK_SLOT_TABLE
        .wrapping_add(style.wrapping_mul(0xf0))
        .wrapping_add(stance.wrapping_mul(0x2d0));
    let r = env.call(mem, 0x0023_d4d8, &[]) & 3;
    mem.r32(base.wrapping_add(r.wrapping_shl(4)))
}

/// `AIComputer_RideLine` 0x1375c8
pub fn ai_computer_ride_line(
    mem: &mut dyn SndMem,
    env: &mut dyn RenderX3Env,
    this: u32,
    ctl: u32,
    scratch: u32,
) {
    let bdr = mem.r32(this);
    let steer = f32::from_bits(env.call(mem, 0x0013_72f8, &[this, bdr.wrapping_add(0x360)]));
    set_steer_bits(mem, ctl, steer);

    let target_spd_ptr = this.wrapping_add(0x868);
    let hint_tuck_ptr = scratch;
    if env.call(mem, 0x0013_93e0, &[this, target_spd_ptr, hint_tuck_ptr]) != 0 {
        let target = r_f32(mem, target_spd_ptr);
        let tol = f32::from_bits(0x430a_e38e);
        let bdr2 = mem.r32(this);
        let spd = vec4_len(mem, bdr2.wrapping_add(0x150));
        if target + tol < spd {
            if mem.r32(hint_tuck_ptr) != 0 {
                set_brake_max(mem, ctl);
            }
        } else {
            let skill = r_f32(mem, this.wrapping_add(0x86c));
            let diff = target - tol;
            let thresh = if skill == 1.0f32 {
                diff
            } else {
                (skill / f32::from_bits(0x3fb4_855c)) * diff
            };
            if spd < thresh {
                if mem.r32(hint_tuck_ptr) != 0 {
                    env.call(mem, 0x0013_a028, &[this, ctl]);
                } else {
                    env.call(mem, 0x0013_9f60, &[this, ctl]);
                }
            }
        }
    } else {
        let skill = r_f32(mem, this.wrapping_add(0x86c));
        let bdr2 = mem.r32(this);
        let boost = r_f32(mem, bdr2.wrapping_add(0x1c));
        let ok = if skill == 1.0f32 {
            1.0f32 <= boost
        } else {
            1.0f32 <= boost * (skill / f32::from_bits(0x3fb4_855c))
        };
        if ok {
            let w = mem.r32(ctl) | 8;
            mem.w32(ctl, w);
        }
        env.call(mem, 0x0013_9f60, &[this, ctl]);
    }

    if env.call(
        mem,
        0x0013_92a8,
        &[
            this,
            target_spd_ptr,
            scratch.wrapping_add(4),
            scratch.wrapping_add(8),
            scratch.wrapping_add(0xc),
        ],
    ) != 0
    {
        mem.w32(this.wrapping_add(0x890), 0xffff_ffff);
        copy_pmf8(mem, this.wrapping_add(0x8a0), GLOBAL_AI_PMF_TABLE);
        mem.w16(this.wrapping_add(0x89c), 0);
    } else if env.call(mem, 0x0013_96c8, &[this, scratch.wrapping_add(0x10)]) != 0 {
        if mem.r32(scratch.wrapping_add(0x10)) != 0 {
            copy_pmf8(mem, this.wrapping_add(0x8a0), GLOBAL_AI_PMF_TABLE.wrapping_add(0x18));
            mem.w16(this.wrapping_add(0x89c), 3);
        } else {
            copy_pmf8(mem, this.wrapping_add(0x8a0), GLOBAL_AI_PMF_TABLE.wrapping_add(0x10));
            mem.w16(this.wrapping_add(0x89c), 2);
        }
    }
}

/// `AIComputer_RideToJump` 0x137858
pub fn ai_computer_ride_to_jump(
    mem: &mut dyn SndMem,
    env: &mut dyn RenderX3Env,
    this: u32,
    ctl: u32,
    scratch: u32,
) {
    if env.call(
        mem,
        0x0013_92a8,
        &[
            this,
            this.wrapping_add(0x868),
            scratch,
            scratch.wrapping_add(4),
            scratch.wrapping_add(8),
        ],
    ) == 0
    {
        copy_pmf8(mem, this.wrapping_add(0x8a0), GLOBAL_AI_PMF_TABLE.wrapping_add(8));
        mem.w16(this.wrapping_add(0x89c), 1);
        env.call(mem, 0x0013_75c8, &[this, ctl]);
        return;
    }

    let bdr = mem.r32(this);
    let steer = f32::from_bits(env.call(mem, 0x0013_72f8, &[this, bdr.wrapping_add(0x360)]));
    set_steer_bits(mem, ctl, steer);

    let bdr2 = mem.r32(this);
    let spd = vec4_len(mem, bdr2.wrapping_add(0x150));
    if mem.r32(scratch) != 0
        && r_f32(mem, bdr2.wrapping_add(0x348)) < f32::from_bits(0x4319_1a25)
        && steer.abs() < f32::from_bits(0x3f09_4220)
    {
        let spin = mem.r32(scratch.wrapping_add(4));
        let flip = mem.r32(scratch.wrapping_add(8));
        env.call(mem, 0x0013_9d58, &[this, spin, flip]);
        let w = mem.r32(ctl) | 2;
        mem.w32(ctl, w);
        return;
    }

    let target = r_f32(mem, this.wrapping_add(0x868));
    let tol = f32::from_bits(0x430a_e38e);
    if spd < target - tol {
        env.call(mem, 0x0013_a028, &[this, ctl]);
    } else if target + tol < spd {
        set_brake_max(mem, ctl);
    }
}

/// `AIComputer_RideAtRival` 0x137a18
pub fn ai_computer_ride_at_rival(
    mem: &mut dyn SndMem,
    env: &mut dyn RenderX3Env,
    this: u32,
    ctl: u32,
    scratch: u32,
) {
    let app = mem.r32(GLOBAL_APP_PTR);
    let rm = mem.r32(app.wrapping_add(0x730));
    let rival_idx = mem.r32(this.wrapping_add(0x890));
    let rival = env.call(mem, 0x0018_14a8, &[rm, rival_idx]);

    let bdr = mem.r32(this);
    let r_idx2 = mem.r32(this.wrapping_add(0x890));
    let yaw = r_f32(mem, bdr.wrapping_add(0x370));
    let rel_ang = r_f32(mem, bdr.wrapping_add(r_idx2.wrapping_shl(5)).wrapping_add(0x44));
    let my_spd = vec4_len(mem, bdr.wrapping_add(0x150));
    let rival_spd = vec4_len(mem, rival.wrapping_add(0x150));
    let abs_diff = wrap_angle_pi(rel_ang - yaw).abs();

    let steer: f32;
    if f32::from_bits(0x3fc9_0fdb) < abs_diff {
        steer = f32::from_bits(env.call(mem, 0x0013_72f8, &[this, bdr.wrapping_add(0x360)]));
        let bdr2 = mem.r32(this);
        let r_idx3 = mem.r32(this.wrapping_add(0x890));
        let dist = r_f32(mem, bdr2.wrapping_add(r_idx3.wrapping_shl(5)).wrapping_add(0x40));
        if 200.0f32 < dist && (rival_spd + 0.0f32) < my_spd {
            set_brake_max(mem, ctl);
        }
    } else {
        let inv_n = 1.0f32 / rival_spd;
        for c in 0..4u32 {
            let v = r_f32(mem, rival.wrapping_add(0x150 + c * 4)) * inv_n;
            w_f32(mem, scratch.wrapping_add(c * 4), v);
        }
        let scaled = scratch.wrapping_add(0x20);
        env.call_f(mem, 0x0010_2f50, &[scaled, scratch], 300.0f32);
        let target_pos = scratch.wrapping_add(0x10);
        for c in 0..4u32 {
            let p = r_f32(mem, rival.wrapping_add(0x140 + c * 4))
                + r_f32(mem, scaled.wrapping_add(c * 4));
            w_f32(mem, target_pos.wrapping_add(c * 4), p);
        }
        if abs_diff < f32::from_bits(0x3f5f_66f3) {
            if abs_diff < f32::from_bits(0x3e86_0a92) {
                env.call(mem, 0x0013_a028, &[this, ctl]);
            } else {
                env.call(mem, 0x0013_9f60, &[this, ctl]);
            }
        } else if my_spd < (rival_spd - 0.0f32) {
            env.call(mem, 0x0013_9f60, &[this, ctl]);
        } else if (rival_spd + 0.0f32) < my_spd {
            set_brake_max(mem, ctl);
        }
        steer = f32::from_bits(env.call(mem, 0x0013_72f8, &[this, target_pos]));
    }

    set_steer_bits(mem, ctl, steer);
    mem.w32(scratch.wrapping_add(0x4c), 1);

    if env.call(
        mem,
        0x0013_92a8,
        &[
            this,
            this.wrapping_add(0x868),
            scratch.wrapping_add(0x40),
            scratch.wrapping_add(0x44),
            scratch.wrapping_add(0x48),
        ],
    ) != 0
    {
        mem.w32(this.wrapping_add(0x890), 0xffff_ffff);
        copy_pmf8(mem, this.wrapping_add(0x8a0), GLOBAL_AI_PMF_TABLE);
        mem.w16(this.wrapping_add(0x89c), 0);
    } else if env.call(mem, 0x0013_96c8, &[this, scratch.wrapping_add(0x4c)]) == 0 {
        copy_pmf8(mem, this.wrapping_add(0x8a0), GLOBAL_AI_PMF_TABLE.wrapping_add(8));
        mem.w16(this.wrapping_add(0x89c), 1);
    } else if mem.r32(scratch.wrapping_add(0x4c)) == 0 {
        copy_pmf8(mem, this.wrapping_add(0x8a0), GLOBAL_AI_PMF_TABLE.wrapping_add(0x10));
        mem.w16(this.wrapping_add(0x89c), 2);
    }
}

/// `AIComputer_RideNearRider` 0x137dc0
pub fn ai_computer_ride_near_rider(
    mem: &mut dyn SndMem,
    env: &mut dyn RenderX3Env,
    this: u32,
    ctl: u32,
    scratch: u32,
) {
    let app = mem.r32(GLOBAL_APP_PTR);
    let rm = mem.r32(app.wrapping_add(0x730));
    let other_idx = mem.r32(this.wrapping_add(0x890));
    let other = env.call(mem, 0x0018_14a8, &[rm, other_idx]);

    let bdr = mem.r32(this);
    let idx2 = mem.r32(this.wrapping_add(0x890));
    let yaw = r_f32(mem, bdr.wrapping_add(0x370));
    let pair = bdr.wrapping_add(idx2.wrapping_shl(5));
    let rel_ang = r_f32(mem, pair.wrapping_add(0x44));
    let other_spd = vec4_len(mem, other.wrapping_add(0x150));
    let my_spd = vec4_len(mem, bdr.wrapping_add(0x150));
    let diff = wrap_angle_pi(rel_ang - yaw);
    let abs_diff = diff.abs();

    let half_pi = f32::from_bits(0x3fc9_0fdb);
    let steer: f32;
    if half_pi < abs_diff {
        steer = f32::from_bits(env.call(mem, 0x0013_72f8, &[this, bdr.wrapping_add(0x360)]));
        if my_spd < other_spd {
            env.call(mem, 0x0013_a028, &[this, ctl]);
        } else {
            env.call(mem, 0x0013_9f60, &[this, ctl]);
        }
    } else {
        let dist = r_f32(mem, pair.wrapping_add(0x40));
        let mut avoid_ang = half_pi;
        if dist != 0.0f32 {
            let a = f32::from_bits(env.call_f(mem, 0x0025_10f8, &[], 150.0f32 / dist));
            avoid_ang = if dist < 0.0f32 {
                a + f32::from_bits(0x4049_0fdb)
            } else {
                a
            };
        }
        if avoid_ang < abs_diff || my_spd <= other_spd {
            let bdr2 = mem.r32(this);
            steer = f32::from_bits(env.call(mem, 0x0013_72f8, &[this, bdr2.wrapping_add(0x360)]));
            env.call(mem, 0x0013_9f60, &[this, ctl]);
        } else {
            let rot = if 0.0f32 < diff {
                diff - avoid_ang
            } else {
                avoid_ang - diff
            };
            let sin_ptr = scratch.wrapping_add(0x10);
            let cos_ptr = scratch.wrapping_add(0x14);
            env.call_f(mem, 0x0025_0c10, &[sin_ptr, cos_ptr], rot);
            let bdr2 = mem.r32(this);
            let s = r_f32(mem, sin_ptr);
            let c = r_f32(mem, cos_ptr);
            let px = r_f32(mem, bdr2.wrapping_add(0x140));
            let py = r_f32(mem, bdr2.wrapping_add(0x144));
            let dx = r_f32(mem, bdr2.wrapping_add(0x360)) - px;
            let dy = r_f32(mem, bdr2.wrapping_add(0x364)) - py;
            let tz = r_f32(mem, bdr2.wrapping_add(0x368));
            w_f32(mem, scratch, (px + dx * c) - dy * s);
            w_f32(mem, scratch.wrapping_add(4), (py + dx * s) + dy * c);
            w_f32(mem, scratch.wrapping_add(8), tz);
            w_f32(mem, scratch.wrapping_add(12), 1.0f32);
            steer = f32::from_bits(env.call(mem, 0x0013_72f8, &[this, scratch]));
            env.call(mem, 0x0013_a028, &[this, ctl]);
        }
    }

    set_steer_bits(mem, ctl, steer);
    mem.w32(scratch.wrapping_add(0x24), 0);

    if env.call(
        mem,
        0x0013_92a8,
        &[
            this,
            this.wrapping_add(0x868),
            scratch.wrapping_add(0x18),
            scratch.wrapping_add(0x1c),
            scratch.wrapping_add(0x20),
        ],
    ) != 0
    {
        mem.w32(this.wrapping_add(0x890), 0xffff_ffff);
        copy_pmf8(mem, this.wrapping_add(0x8a0), GLOBAL_AI_PMF_TABLE);
        mem.w16(this.wrapping_add(0x89c), 0);
    } else if env.call(mem, 0x0013_96c8, &[this, scratch.wrapping_add(0x24)]) == 0 {
        copy_pmf8(mem, this.wrapping_add(0x8a0), GLOBAL_AI_PMF_TABLE.wrapping_add(8));
        mem.w16(this.wrapping_add(0x89c), 1);
    } else if mem.r32(scratch.wrapping_add(0x24)) != 0 {
        copy_pmf8(mem, this.wrapping_add(0x8a0), GLOBAL_AI_PMF_TABLE.wrapping_add(0x18));
        mem.w16(this.wrapping_add(0x89c), 3);
    }
}

/// `AIComputer_ControlsDispatch` 0x1389c8
pub fn ai_computer_controls_dispatch(
    mem: &mut dyn SndMem,
    env: &mut dyn RenderX3Env,
    this: u32,
    ctl: u32,
    scratch: u32,
) {
    let shove = env.call(mem, 0x0013_9ab8, &[this]) & 1;
    let w = (mem.r32(ctl) & 0xffff_fffe) | shove;
    mem.w32(ctl, w);

    if env.call(mem, 0x0013_94e0, &[this, scratch]) != 0 {
        let dir = if mem.r32(scratch) != 0 { 0x0180_0000 } else { 0x0080_0000 };
        let w2 = (mem.r32(ctl) & 0xfe7f_ffff) | dir;
        mem.w32(ctl, w2);
    }

    call_pmf(mem, env, this, this.wrapping_add(0x8a0), &[ctl]);
}

/// `AIComputer_FindJumpMarker` 0x1392a8
pub fn ai_computer_find_jump_marker(
    mem: &mut dyn SndMem,
    env: &mut dyn RenderX3Env,
    this: u32,
    out_spd: u32,
    out_in_zone: u32,
    out_spin: u32,
    out_flip: u32,
    scratch: u32,
) -> u32 {
    let bdr = mem.r32(this);
    let path = mem.r32(bdr.wrapping_add(0x57a4));
    let f12 = r_f32(mem, bdr.wrapping_add(0x340));
    let f13 = r_f32(mem, bdr.wrapping_add(0x344)) + 300.0f32;
    mem.w32(scratch.wrapping_add(4), 0);

    let vt = mem.r32(path.wrapping_add(0x34));
    let delta = mem.r16(vt.wrapping_add(8)) as i16 as i32 as u32;
    let fn_ptr = mem.r32(vt.wrapping_add(0xc));
    let count = env.call(
        mem,
        fn_ptr,
        &[
            path.wrapping_add(delta),
            scratch,
            scratch.wrapping_add(4),
            0,
            f12.to_bits(),
            f13.to_bits(),
        ],
    ) as i32;

    let list = mem.r32(scratch);
    for i in 0..count {
        let m = mem.r32(list.wrapping_add((i as u32).wrapping_mul(4)));
        if mem.r32(m) == 0x19 {
            let packed = mem.r32(m.wrapping_add(4)) as i32;
            let spd = ((packed >> 2) as f32) * f32::from_bits(0x41de_38e3);
            mem.w32(out_spin, ((packed >> 1) & 1) as u32);
            mem.w32(out_flip, (packed & 1) as u32);
            w_f32(mem, out_spd, spd);
            let bdr2 = mem.r32(this);
            let in_zone = u32::from(r_f32(mem, m.wrapping_add(8)) <= r_f32(mem, bdr2.wrapping_add(0x344)));
            mem.w32(out_in_zone, in_zone);
            return 1;
        }
    }
    0
}

/// `AIComputer_FindSpeedHint` 0x1393e0
pub fn ai_computer_find_speed_hint(
    mem: &mut dyn SndMem,
    env: &mut dyn RenderX3Env,
    this: u32,
    out_spd: u32,
    out_in_zone: u32,
    scratch: u32,
) -> u32 {
    let bdr = mem.r32(this);
    let path = mem.r32(bdr.wrapping_add(0x57a4));
    let f12 = r_f32(mem, bdr.wrapping_add(0x340));
    let f13 = r_f32(mem, bdr.wrapping_add(0x344)) + 600.0f32;
    mem.w32(scratch.wrapping_add(4), 0);

    let vt = mem.r32(path.wrapping_add(0x34));
    let delta = mem.r16(vt.wrapping_add(8)) as i16 as i32 as u32;
    let fn_ptr = mem.r32(vt.wrapping_add(0xc));
    let count = env.call(
        mem,
        fn_ptr,
        &[
            path.wrapping_add(delta),
            scratch,
            scratch.wrapping_add(4),
            0,
            f12.to_bits(),
            f13.to_bits(),
        ],
    ) as i32;

    let list = mem.r32(scratch);
    for i in 0..count {
        let m = mem.r32(list.wrapping_add((i as u32).wrapping_mul(4)));
        if mem.r32(m) == 0x1a {
            let spd = (mem.r32(m.wrapping_add(4)) as i32 as f32) * f32::from_bits(0x41de_38e3);
            w_f32(mem, out_spd, spd);
            let bdr2 = mem.r32(this);
            let in_zone = u32::from(r_f32(mem, m.wrapping_add(8)) <= r_f32(mem, bdr2.wrapping_add(0x344)));
            mem.w32(out_in_zone, in_zone);
            return 1;
        }
    }
    0
}

/// `AIComputer_IsRivalTarget` 0x139928
pub fn ai_computer_is_rival_target(mem: &dyn SndMem, this: u32, target_id: u32) -> u32 {
    if mem.r32(GLOBAL_RIVAL_MODE_FLAG) == 0 {
        return 1;
    }
    let bdr = mem.r32(this);
    if mem.r32(bdr.wrapping_add(0x118)) == 0 {
        return 0;
    }
    if mem.r32(bdr.wrapping_add(0x120)) != target_id {
        return 0;
    }
    match mem.r32(bdr.wrapping_add(0x124)) {
        1 => u32::from(mem.r32(bdr.wrapping_add(0x128)) == 0),
        2 => 1,
        _ => 0,
    }
}

/// `AIComputer_PlanJumpTrick` 0x139d58
pub fn ai_computer_plan_jump_trick(
    mem: &mut dyn SndMem,
    env: &mut dyn RenderX3Env,
    this: u32,
    allow_spin: u32,
    allow_flip: u32,
) {
    mem.w32(this.wrapping_add(0x878), 0x1a);
    let do_rot = if allow_spin != 0 || allow_flip != 0 {
        let bdr = mem.r32(this);
        let cfg = mem.r32(bdr.wrapping_add(0x464));
        let stat = mem.r8(cfg.wrapping_add(0x1d)) as i32;
        let r = (env.call(mem, 0x0023_d4d8, &[]) % 100) as i32;
        u32::from(r.wrapping_sub(0x10) < stat)
    } else {
        0
    };
    mem.w32(this.wrapping_add(0x87c), do_rot);

    let r_late = env.call(mem, 0x0023_d4d8, &[]) % 100;
    let r_late_f = r_late as f32;
    let skill = r_f32(mem, this.wrapping_add(0x86c));
    let factor = if skill == 1.0f32 {
        0.0f32
    } else {
        1.0f32 - skill / f32::from_bits(0x4167_43a5)
    };
    let is_late = u32::from(20.0f32 < r_late_f * factor);
    mem.w32(this.wrapping_add(0x880), is_late);
    mem.w32(this.wrapping_add(0x884), 0);

    let bdr = mem.r32(this);
    let cfg = mem.r32(bdr.wrapping_add(0x464));
    let stat = mem.r8(cfg.wrapping_add(0x1d)) as i32;
    let r_grab = (env.call(mem, 0x0023_d4d8, &[]) % 100) as i32;
    let grab = if r_grab.wrapping_sub(0x10) < stat {
        let bdr2 = mem.r32(this);
        env.call(mem, 0x0011_d368, &[bdr2])
    } else {
        0x1a
    };
    mem.w32(this.wrapping_add(0x878), grab);

    if mem.r32(this.wrapping_add(0x87c)) != 0 {
        w_f32(mem, this.wrapping_add(0x888), if allow_spin != 0 { 1.0f32 } else { 0.0f32 });
        w_f32(mem, this.wrapping_add(0x88c), if allow_flip != 0 { 1.0f32 } else { 0.0f32 });
        if (env.call(mem, 0x0023_d4d8, &[]) & 1) != 0 {
            let v = -r_f32(mem, this.wrapping_add(0x888));
            w_f32(mem, this.wrapping_add(0x888), v);
        }
        if (env.call(mem, 0x0023_d4d8, &[]) & 1) != 0 {
            let v = -r_f32(mem, this.wrapping_add(0x88c));
            w_f32(mem, this.wrapping_add(0x88c), v);
        }
    }
}

/// `AIComputer_SetThrottle` 0x139f60
pub fn ai_computer_set_throttle(mem: &mut dyn SndMem, this: u32, ctl: u32) {
    let skill = r_f32(mem, this.wrapping_add(0x86c));
    let mut thr = if skill == 1.0f32 {
        1.0f32
    } else {
        skill / f32::from_bits(0x400d_8c7a)
    };
    let bdr = mem.r32(this);
    let spd = vec4_len(mem, bdr.wrapping_add(0x150));
    if spd < f32::from_bits(0x4450_5555) {
        thr = 1.0f32;
    }
    let q = ((thr * 31.0f32) as i32 as u32 & 0x3f) << 11;
    let w = (mem.r32(ctl) & 0xfffe_07ff) | q;
    mem.w32(ctl, w);
}

/// `AIComputer_SetTuck` 0x13a028
pub fn ai_computer_set_tuck(mem: &mut dyn SndMem, this: u32, ctl: u32) {
    ai_computer_set_throttle(mem, this, ctl);
    let w = mem.r32(ctl) | 8;
    mem.w32(ctl, w);
}

/// `RelTable_GetAttitude` 0x167da0
pub fn rel_table_get_attitude(mem: &dyn SndMem, table: u32, a: u32, b: u32) -> u32 {
    mem.r32(table.wrapping_add(a.wrapping_mul(0xc0)).wrapping_add(b.wrapping_shl(4)).wrapping_add(4))
}

/// `RelTable_GetRelation` 0x167e00
pub fn rel_table_get_relation(mem: &dyn SndMem, table: u32, a: u32, b: u32) -> u32 {
    mem.r32(table.wrapping_add(a.wrapping_mul(0xc0)).wrapping_add(b.wrapping_shl(4)).wrapping_add(0xc))
}

/// `SplineModelNode_Create` 0x1fa108
pub fn spline_model_node_create(
    mem: &mut dyn SndMem,
    env: &mut dyn RenderX3Env,
    this: u32,
    parent: u32,
    model: u32,
    desc: u32,
) -> u32 {
    env.call(mem, 0x0017_d0e0, &[this, parent, 0x3ea]);
    let count = mem.r32(desc.wrapping_add(0x18));
    let alloc_bytes = count.wrapping_shl(5);
    mem.w32(this.wrapping_add(0x30), count);
    mem.w32(this.wrapping_add(8), VTABLE_SPLINE_MODEL_NODE);
    mem.w32(this.wrapping_add(0x78), model);
    mem.w32(this.wrapping_add(0x34), mem.r32(desc.wrapping_add(0x10)));
    mem.w32(this.wrapping_add(0x64 + 0xc), 0);
    let f44 = r_f32(mem, desc.wrapping_add(0x20));
    w_f32(mem, this.wrapping_add(0x44), f44);
    mem.w32(this.wrapping_add(0x38), mem.r32(desc.wrapping_add(0x14)));
    mem.w32(this.wrapping_add(0x3c), u32::from(mem.r32(desc.wrapping_add(0x24)) != 0));

    let buf = env.call(
        mem,
        0x0023_d3b0,
        &[GLOBAL_MEM_HEAP, alloc_bytes, 0x4000_0000, RO_SPLINE_MODEL_TAG, 0, 0],
    );
    if buf != 0 {
        env.call(mem, 0x002c_c808, &[buf, 0xdead_c0ed, alloc_bytes]);
    }
    mem.w32(this.wrapping_add(0x7c), buf);

    let spline_id = mem.r32(desc.wrapping_add(0xc));
    env.call(mem, 0x0025_14c0, &[this.wrapping_add(0x64), spline_id]);

    let spd = (r_f32(mem, desc.wrapping_add(0x1c)) * 100.0f32) / 60.0f32;
    let cnt_f = (mem.r32(this.wrapping_add(0x30)) as i32) as f32;
    let total_len = r_f32(mem, this.wrapping_add(0x64 + 0x10));
    mem.w32(this.wrapping_add(0x40), 0);
    w_f32(mem, this.wrapping_add(0x4c), spd);
    mem.w32(this.wrapping_add(0x50), 0);
    w_f32(mem, this.wrapping_add(0x48), total_len / cnt_f);

    for i in 0..4u32 {
        let v = mem.r32(desc.wrapping_add(0x28 + i * 4));
        mem.w32(this.wrapping_add(0x54 + i * 4), v);
    }

    let n = mem.r32(this.wrapping_add(0x30)) as i32;
    for i in 0..n {
        let base = mem.r32(this.wrapping_add(0x7c)).wrapping_add((i as u32).wrapping_shl(5));
        mem.w32(base, 0);
        mem.w32(base.wrapping_add(4), 0);
        mem.w32(base.wrapping_add(8), 0);
        w_f32(mem, base.wrapping_add(12), 1.0f32);
        mem.w32(base.wrapping_add(16), 0);
        mem.w32(base.wrapping_add(20), 0);
        mem.w32(base.wrapping_add(24), 0);
    }

    let m = mem.r32(this.wrapping_add(0x78));
    let mut bmin = [0.0f32; 4];
    let mut bmax = [0.0f32; 4];
    for c in 0..3 {
        let org = r_f32(mem, m.wrapping_add(0x30 + (c as u32) * 4));
        bmin[c] = r_f32(mem, m.wrapping_add(0xcc + (c as u32) * 4)) - org;
        bmax[c] = r_f32(mem, m.wrapping_add(0xd8 + (c as u32) * 4)) - org;
    }
    bmin[3] = 1.0f32 - r_f32(mem, m.wrapping_add(0x3c));
    bmax[3] = 1.0f32 - r_f32(mem, m.wrapping_add(0x3c));

    let mut mn = bmin[0];
    if bmin[1] < mn {
        mn = bmin[1];
    }
    if bmin[2] < mn {
        mn = bmin[2];
    }
    let mut mx = bmax[0];
    if mx < bmax[1] {
        mx = bmax[1];
    }
    if mx < bmax[2] {
        mx = bmax[2];
    }
    for c in 0..3u32 {
        w_f32(mem, this.wrapping_add(0x80 + c * 4), mn);
        w_f32(mem, this.wrapping_add(0x90 + c * 4), mx);
    }
    w_f32(mem, this.wrapping_add(0x8c), bmin[3]);
    w_f32(mem, this.wrapping_add(0x9c), bmax[3]);

    let final_cnt = mem.r32(this.wrapping_add(0x30));
    if final_cnt == 1 {
        let sub = mem.r32(m.wrapping_add(0xe4));
        if sub != 0 && (mem.r32(m.wrapping_add(0xe8)) & 0x80) != 0 {
            call_vtable(mem, env, sub, 8, 0xa8, &[]);
        }
    }
    let m2 = mem.r32(this.wrapping_add(0x78));
    let flags = mem.r32(m2.wrapping_add(0xe8)) & 0xffff_fff9;
    mem.w32(m2.wrapping_add(0xe8), flags);
    this
}
