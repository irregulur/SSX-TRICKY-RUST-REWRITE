//! 1:1 port of the 17 `audio` `cMonitor`, `PathX_*`, `PathDriver_*`, and `StreamSlot_*`
//! functions (`0x222b10..0x223c40`) from `SLUS_203.26` (row X3f).

use crate::libsnd_dsp::SndMem;

pub const PATHX_SLOTS_BASE: u32 = 0x0034_3158;
pub const PATHX_SLOT_STRIDE: u32 = 0x3c;
pub const RO_FMT_8S: u32 = 0x0039_fee8; // "%-8s"
pub const RO_PATHX_FILE: u32 = 0x0039_fef0; // "libs/pathxSND.c"

/// External calls made by `cMonitor` / `PathX_*` / `StreamSlot_*`.
pub trait PathXEnv {
    fn call(&mut self, mem: &mut dyn SndMem, target: u32, args: &[u32]) -> u32;
}

/// `cMonitor::cMonitor` 0x222b10
pub fn monitor_ctor(mem: &mut dyn SndMem, env: &mut dyn PathXEnv, this: u32) -> u32 {
    env.call(mem, 0x0022_6848, &[this]);
    mem.w32(this.wrapping_add(0x80), 0);
    mem.w32(this.wrapping_add(0x84), 0);
    mem.w32(this.wrapping_add(4), 0x0039_fe68);
    mem.w32(this.wrapping_add(0x88), 0);
    let mut entry = this.wrapping_add(0x90);
    for _ in 0..48u32 {
        env.call(mem, 0x0022_2998, &[entry]);
        entry = entry.wrapping_add(0x2c);
    }
    mem.w32(0x0034_3128, this);
    env.call(mem, 0x002d_0968, &[0x0022_2ae0]);
    this
}

/// `cMonitor::~cMonitor` 0x222ba0
pub fn monitor_dtor(mem: &mut dyn SndMem, env: &mut dyn PathXEnv, this: u32, delete_flags: u32) {
    mem.w32(this.wrapping_add(4), 0x0039_fe68);
    env.call(mem, 0x002d_09a0, &[0x0022_2ae0]);
    mem.w32(0x0034_3128, 0);
    let first = this.wrapping_add(0x90);
    if first != 0 {
        let mut cur = this.wrapping_add(0x8d0);
        if first != cur {
            loop {
                cur = cur.wrapping_sub(0x2c);
                env.call(mem, 0x0022_29b0, &[cur, 0]);
                if cur == first {
                    break;
                }
            }
        }
    }
    env.call(mem, 0x0022_6cc0, &[this, delete_flags]);
}

/// `PathX_TimeMs` 0x223158
pub fn pathx_time_ms(mem: &mut dyn SndMem, env: &mut dyn PathXEnv) -> i32 {
    let ticks = env.call(mem, 0x002c_fac0, &[]) as i32;
    let freq = mem.r32(0x003b_ba9c) as i32;
    (((ticks as f32) / (freq as f32)) * 1000.0f32) as i32
}

/// `PathDriver_GetTrackBytes` 0x2231a8
pub fn path_driver_get_track_bytes(
    mem: &mut dyn SndMem,
    env: &mut dyn PathXEnv,
    a0: u32,
    a1: i32,
) -> u32 {
    if a1 <= 0 {
        0
    } else {
        env.call(mem, 0x002d_2ac0, &[a0, a1 as u32]).wrapping_add(0x0002_0000)
    }
}

/// `PathX_OpenSong` 0x2231d8
#[allow(clippy::too_many_arguments)]
pub fn pathx_open_song(
    mem: &mut dyn SndMem,
    env: &mut dyn PathXEnv,
    name: u32,
    opts: u32,
    a2: u32,
    a3: i32,
    t0: u32,
    t1: u32,
    tmp_buf: u32,
) -> i32 {
    let slot = env.call(mem, 0x0022_2fb0, &[]) as i32;
    if slot < 0 {
        return -0xd;
    }
    let off = (slot as u32).wrapping_mul(PATHX_SLOT_STRIDE);
    let base = PATHX_SLOTS_BASE.wrapping_add(off);
    let opts_dst = base.wrapping_add(0x24);
    if opts != 0 {
        for i in 0..24u32 {
            let b = mem.r8(opts.wrapping_add(i));
            mem.w8(opts_dst.wrapping_add(i), b);
        }
    } else {
        env.call(mem, 0x002d_4a60, &[opts_dst]);
    }
    env.call(mem, 0x002f_d14c, &[tmp_buf, name]);
    let len = env.call(mem, 0x002f_d260, &[tmp_buf]);
    let mut p = tmp_buf.wrapping_add(len);
    while tmp_buf < p {
        let c = mem.r8(p) as i8;
        if c == b'\\' as i8 || c == b'/' as i8 || c == b':' as i8 {
            break;
        }
        if c == b'.' as i8 {
            mem.w8(p, 0);
        }
        p = p.wrapping_sub(1);
    }
    env.call(mem, 0x002f_ca28, &[base.wrapping_add(0x17), RO_FMT_8S, p.wrapping_add(1)]);
    if a3 > 0 {
        let h = env.call(mem, 0x002d_2888, &[opts_dst, a2, a3 as u32, t0, t1]);
        mem.w32(base, h);
    } else {
        mem.w8(base.wrapping_add(0x16), 1);
        let h = env.call(mem, 0x0022_2fe8, &[slot as u32, name]);
        mem.w32(base, h);
    }
    let h = mem.r32(base) as i32;
    if h > -1 {
        slot
    } else {
        h
    }
}

/// `PathX_FreeTrack` 0x223450
pub fn pathx_free_track(mem: &mut dyn SndMem, env: &mut dyn PathXEnv, slot: u32) {
    let base = PATHX_SLOTS_BASE.wrapping_add(slot.wrapping_mul(PATHX_SLOT_STRIDE));
    if mem.r8(base.wrapping_add(0x16)) != 0 {
        let h = mem.r32(base);
        env.call(mem, 0x002d_1200, &[h]);
        let p20 = mem.r32(base.wrapping_add(0x20));
        if p20 != 0 {
            env.call(mem, 0x002c_cfc0, &[p20]);
        }
    } else {
        let h = mem.r32(base);
        env.call(mem, 0x002d_28a8, &[h]);
    }
    mem.w32(base.wrapping_add(0x20), 0);
    mem.w32(base.wrapping_add(0x10), 0xffff_ffff);
    mem.w32(base, 0xffff_ffff);
    mem.w32(base.wrapping_add(4), 0xffff_ffff);
    mem.w32(base.wrapping_add(8), 0xffff_ffff);
    mem.w32(base.wrapping_add(0x0c), 0xffff_ffff);
    mem.w8(base.wrapping_add(0x16), 0);
    mem.w8(base.wrapping_add(0x17), 0);
}

/// `StreamSlot_IsDone` 0x2234e0
pub fn stream_slot_is_done(
    mem: &mut dyn SndMem,
    env: &mut dyn PathXEnv,
    slot: u32,
    scratch: u32,
) -> i32 {
    let base = PATHX_SLOTS_BASE.wrapping_add(slot.wrapping_mul(PATHX_SLOT_STRIDE));
    if mem.r8(base.wrapping_add(0x16)) != 0 {
        return 1;
    }
    env.call(mem, 0x002d_0908, &[]);
    let h = mem.r32(base);
    let r0 = env.call(mem, 0x002d_2b08, &[h, scratch]) as i32;
    env.call(mem, 0x002d_0938, &[]);
    if r0 < 0 {
        return 1;
    }
    if (mem.r32(scratch) as i32) >= 2 {
        return 0;
    }
    env.call(mem, 0x002d_0908, &[]);
    let sub_h = mem.r32(scratch.wrapping_add(4));
    let info2 = scratch.wrapping_add(0x10);
    let r1 = env.call(mem, 0x002d_2c10, &[sub_h, info2]) as i32;
    env.call(mem, 0x002d_0938, &[]);
    let state = mem.r32(info2);
    if r1 < 0 || state == 3 {
        return 1;
    }
    if state != 2 {
        return 0;
    }
    let cur = mem.r32(scratch.wrapping_add(0x1c)) as i32;
    let total = mem.r32(scratch.wrapping_add(0x18)) as i32;
    if cur < total {
        0
    } else {
        1
    }
}

/// `PathX_GetPositionMs` 0x2235a0
pub fn pathx_get_position_ms(
    mem: &mut dyn SndMem,
    env: &mut dyn PathXEnv,
    slot: u32,
    scratch: u32,
) -> i32 {
    let base = PATHX_SLOTS_BASE.wrapping_add(slot.wrapping_mul(PATHX_SLOT_STRIDE));
    let pos = if mem.r8(base.wrapping_add(0x16)) != 0 {
        env.call(mem, 0x002d_0908, &[]);
        let h4 = mem.r32(base.wrapping_add(4));
        let v = env.call(mem, 0x002d_3358, &[h4]) as i32;
        env.call(mem, 0x002d_0938, &[]);
        v.wrapping_mul(10)
    } else {
        env.call(mem, 0x002d_0908, &[]);
        let h0 = mem.r32(base);
        env.call(mem, 0x002d_2b08, &[h0, scratch]);
        env.call(mem, 0x002d_0938, &[]);
        mem.r32(scratch.wrapping_add(8)) as i32
    };
    if pos > -1 {
        pos
    } else {
        0
    }
}

/// `PathX_Init` 0x223648
pub fn pathx_init(mem: &mut dyn SndMem, env: &mut dyn PathXEnv, a0: u32, a1: u32, a2: u32) {
    for i in 0..24u32 {
        let base = PATHX_SLOTS_BASE.wrapping_add(i.wrapping_mul(PATHX_SLOT_STRIDE));
        mem.w32(base, 0xffff_ffff);
        mem.w32(base.wrapping_add(4), 0xffff_ffff);
        mem.w32(base.wrapping_add(8), 0xffff_ffff);
        mem.w32(base.wrapping_add(0x0c), 0xffff_ffff);
        mem.w32(base.wrapping_add(0x10), 0xffff_ffff);
        mem.w8(base.wrapping_add(0x16), 0);
        mem.w8(base.wrapping_add(0x17), 0);
        mem.w32(base.wrapping_add(0x20), 0);
    }
    mem.w32(0x0034_313c, a0);
    mem.w32(0x0034_3144, a2);
    mem.w32(0x0034_3140, a1);
    env.call(mem, 0x002d_0968, &[a1]);
    env.call(mem, 0x002c_ebe8, &[0x0022_3128, 5, 0x64]);
    let v = mem.r32(0x003b_baac);
    mem.w32(0x003b_b9b4, RO_PATHX_FILE);
    mem.w32(0x003b_b9b8, 0x17d);
    mem.w32(0x0034_3130, v);
    mem.w32(0x0034_3134, 0x002f_b578);
}

/// `PathX_StopDriver` 0x223710
pub fn pathx_stop_driver(mem: &mut dyn SndMem, env: &mut dyn PathXEnv) {
    if mem.r32(0x0034_313c) == 0 {
        return;
    }
    let cb40 = mem.r32(0x0034_3140);
    env.call(mem, 0x002d_09a0, &[cb40]);
    env.call(mem, 0x002c_ec98, &[0x0022_3128]);
    let cb44 = mem.r32(0x0034_3144);
    mem.w32(0x0034_313c, 0);
    if cb44 != 0 {
        env.call(mem, cb44, &[]);
    }
    mem.w32(0x0034_3144, 0);
    mem.w32(0x0034_3140, 0);
}

/// `StreamSlot_GetPosition` 0x223780
pub fn stream_slot_get_position(
    mem: &mut dyn SndMem,
    env: &mut dyn PathXEnv,
    slot: u32,
    out_a: u32,
    out_b: u32,
    scratch: u32,
) -> i32 {
    let base = PATHX_SLOTS_BASE.wrapping_add(slot.wrapping_mul(PATHX_SLOT_STRIDE));
    mem.w32(out_a, 0xffff_ffff);
    mem.w32(out_b, 0xffff_ffff);
    let h0 = mem.r32(base) as i32;
    if h0 < 0 {
        return -8;
    }
    if mem.r8(base.wrapping_add(0x16)) != 0 {
        let idx = mem.r32(base.wrapping_add(0x0c)) as i32;
        if idx < 0 {
            return -8;
        }
        let rc = env.call(
            mem,
            0x002d_1570,
            &[
                h0 as u32,
                idx as u32,
                scratch.wrapping_add(0x20),
                scratch.wrapping_add(0x30),
                scratch.wrapping_add(0xa0),
            ],
        ) as i32;
        if rc < 0 {
            return rc;
        }
        env.call(mem, 0x002d_0908, &[]);
        let h4 = mem.r32(base.wrapping_add(4));
        let pos = env.call(mem, 0x002d_3358, &[h4]) as i32;
        env.call(mem, 0x002d_0938, &[]);
        mem.w32(out_b, pos as u32);
        if pos < 0 {
            return pos;
        }
        let pos_ms = pos.wrapping_mul(10);
        mem.w32(out_b, pos_ms as u32);
        let samples = mem.r32(scratch.wrapping_add(0xa0));
        let samples_f = if (samples as i32) >= 0 {
            (samples as i32) as f32
        } else {
            let half = ((samples >> 1) | (samples & 1)) as i32 as f32;
            half + half
        };
        let rate = mem.r16(scratch.wrapping_add(0x20)) as u32 as f32;
        let total_ms = ((samples_f / rate) * 1000.0f32) as i32;
        mem.w32(out_a, total_ms.wrapping_sub(mem.r32(out_b) as i32) as u32);
        mem.r32(base.wrapping_add(4)) as i32
    } else {
        env.call(mem, 0x002d_0908, &[]);
        let mut rc = env.call(mem, 0x002d_2b08, &[h0 as u32, scratch]) as i32;
        if rc >= 0 {
            let sub_h = mem.r32(scratch.wrapping_add(4));
            rc = env.call(mem, 0x002d_2c10, &[sub_h, scratch.wrapping_add(0x10)]) as i32;
        }
        env.call(mem, 0x002d_0938, &[]);
        if rc < 0 {
            return rc;
        }
        let a = mem.r32(scratch.wrapping_add(0x14));
        let b = mem.r32(scratch.wrapping_add(0x18));
        mem.w32(out_a, a);
        mem.w32(out_b, b);
        mem.r32(scratch.wrapping_add(4)) as i32
    }
}

/// `StreamSlot_SetVolume` 0x223b70
pub fn stream_slot_set_volume() -> i32 {
    0
}

/// `StreamSlot_Play` 0x223950
#[allow(clippy::too_many_arguments)]
pub fn stream_slot_play(
    mem: &mut dyn SndMem,
    env: &mut dyn PathXEnv,
    slot: u32,
    a1: u32,
    a2: u32,
    a3: u32,
    t0: i8,
    t1: i8,
    t2: i8,
) -> u32 {
    let base = PATHX_SLOTS_BASE.wrapping_add(slot.wrapping_mul(PATHX_SLOT_STRIDE));
    if t0 >= 0 {
        mem.w8(base.wrapping_add(0x24), t0 as u8);
        let _ = stream_slot_set_volume();
    }
    if mem.r8(base.wrapping_add(0x16)) != 0 {
        let idx = a3.wrapping_add(t1 as i32 as u32).wrapping_sub(1);
        mem.w32(base.wrapping_add(0x0c), idx);
        env.call(mem, 0x002d_0908, &[]);
        let h0 = mem.r32(base);
        let h = env.call(mem, 0x002d_1718, &[h0, idx, base.wrapping_add(0x24)]);
        env.call(mem, 0x002d_0938, &[]);
        mem.w32(base.wrapping_add(4), h);
        h
    } else {
        if t2 != 0 {
            let h0 = mem.r32(base);
            env.call(mem, 0x002d_2968, &[h0]);
        }
        let h0 = mem.r32(base);
        let h = env.call(mem, 0x002d_2948, &[h0, a1, a2, a3 << 2]);
        mem.w32(base.wrapping_add(8), h);
        h
    }
}

/// `PathX_SetTrackPrebuffer` 0x223a90
pub fn pathx_set_track_prebuffer(mem: &mut dyn SndMem, env: &mut dyn PathXEnv, slot: u32) {
    let base = PATHX_SLOTS_BASE.wrapping_add(slot.wrapping_mul(PATHX_SLOT_STRIDE));
    if mem.r8(base.wrapping_add(0x16)) == 0 {
        let h8 = mem.r32(base.wrapping_add(8));
        env.call(mem, 0x002d_2d50, &[h8]);
    }
}

/// `StreamSlot_Fade` 0x223ac0
pub fn stream_slot_fade(
    mem: &mut dyn SndMem,
    env: &mut dyn PathXEnv,
    slot: u32,
    vol: u32,
    ms: i32,
) -> u32 {
    env.call(mem, 0x002d_0908, &[]);
    let base = PATHX_SLOTS_BASE.wrapping_add(slot.wrapping_mul(PATHX_SLOT_STRIDE));
    mem.w32(base.wrapping_add(0x10), vol);
    let rc = if mem.r8(base.wrapping_add(0x16)) != 0 {
        let h4 = mem.r32(base.wrapping_add(4));
        env.call(mem, 0x002d_3048, &[h4, (ms / 10) as u32, vol])
    } else {
        let h0 = mem.r32(base);
        env.call(mem, 0x002d_2e50, &[h0, ms as u32, vol])
    };
    env.call(mem, 0x002d_0938, &[]);
    rc
}

/// `StreamSlot_SetPitch` 0x223b78
pub fn stream_slot_set_pitch(mem: &mut dyn SndMem, env: &mut dyn PathXEnv, slot: u32, flag: u8) -> i32 {
    let base = PATHX_SLOTS_BASE.wrapping_add(slot.wrapping_mul(PATHX_SLOT_STRIDE));
    let pitch = if flag != 0 {
        let p = mem.r16(base.wrapping_add(0x30));
        mem.w16(base.wrapping_add(0x14), p);
        0u32
    } else {
        mem.r16(base.wrapping_add(0x14)) as u32
    };
    env.call(mem, 0x002d_0908, &[]);
    if mem.r8(base.wrapping_add(0x16)) != 0 {
        let h4 = mem.r32(base.wrapping_add(4));
        env.call(mem, 0x002d_31b8, &[h4, pitch]);
    } else {
        let h0 = mem.r32(base);
        env.call(mem, 0x002d_2f10, &[h0, pitch]);
    }
    env.call(mem, 0x002d_0938, &[]);
    0
}

/// `StreamSlot_Stop` 0x223c40
pub fn stream_slot_stop(mem: &mut dyn SndMem, env: &mut dyn PathXEnv, slot: u32) -> i32 {
    env.call(mem, 0x002d_0908, &[]);
    let base = PATHX_SLOTS_BASE.wrapping_add(slot.wrapping_mul(PATHX_SLOT_STRIDE));
    if mem.r8(base.wrapping_add(0x16)) != 0 {
        let h4 = mem.r32(base.wrapping_add(4));
        env.call(mem, 0x002d_3260, &[h4]);
    } else {
        let h0 = mem.r32(base);
        env.call(mem, 0x002d_2968, &[h0]);
    }
    env.call(mem, 0x002d_0938, &[]);
    0
}
