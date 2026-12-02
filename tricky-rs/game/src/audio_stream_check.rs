//! 1:1 port of the 16 `audio` `Stream_*`, `cStreamSys`, `SndSys_OpenStream`, `StreamSys_*`,
//! and `SndHandle_IsDone` functions (`0x229268..0x22a278`) from `SLUS_203.26` (row X3e).

use crate::libsnd_dsp::SndMem;

/// External calls made by `Stream_*` / `cStreamSys` / `SndSys_OpenStream`.
pub trait StreamEnv {
    fn call(&mut self, mem: &mut dyn SndMem, target: u32, args: &[u32]) -> u32;
}

/// `Stream_Delete` 0x229268
pub fn stream_delete(
    mem: &mut dyn SndMem,
    env: &mut dyn StreamEnv,
    this: u32,
    delete_flags: u32,
) {
    if mem.r32(this) != 0 {
        let handle = mem.r32(this.wrapping_add(4));
        env.call(mem, 0x002d_28a8, &[handle]);
        let p0 = mem.r32(this);
        if p0 != 0 {
            env.call(mem, 0x0014_a040, &[p0]);
        }
    }
    let p70 = mem.r32(this.wrapping_add(0x70));
    if p70 != 0 {
        env.call(mem, 0x002c_cfc0, &[p70]);
    }
    if (delete_flags & 1) != 0 {
        env.call(mem, 0x0011_4f80, &[this]);
    }
}

/// `Stream_SetPan` 0x229348
pub fn stream_set_pan(
    mem: &mut dyn SndMem,
    env: &mut dyn StreamEnv,
    this: u32,
    pan: u32,
    ms: u32,
) {
    env.call(mem, 0x002d_0908, &[]);
    let handle = mem.r32(this.wrapping_add(4));
    env.call(mem, 0x002d_2eb8, &[handle, pan, ms]);
    env.call(mem, 0x002d_0938, &[]);
}

/// `Stream_SetVolume` 0x229398
pub fn stream_set_volume(mem: &mut dyn SndMem, this: u32, vol: u8) {
    mem.w8(this.wrapping_add(8), vol);
}

/// `Stream_SetPitch` 0x2293a0
pub fn stream_set_pitch(mem: &mut dyn SndMem, env: &mut dyn StreamEnv, this: u32, pitch: u32) {
    env.call(mem, 0x002d_0908, &[]);
    let handle = mem.r32(this.wrapping_add(4));
    env.call(mem, 0x002d_2f10, &[handle, pitch]);
    env.call(mem, 0x002d_0938, &[]);
}

/// `Stream_GetTimeLeftMs` 0x229578
pub fn stream_get_time_left_ms(
    mem: &mut dyn SndMem,
    env: &mut dyn StreamEnv,
    this: u32,
    info_buf: u32,
) -> f32 {
    env.call(mem, 0x0022_94d8, &[this, info_buf, 0]);
    if mem.r32(info_buf) == 2 {
        (mem.r32(info_buf.wrapping_add(8)) as i32) as f32
    } else {
        0.0
    }
}

/// `Stream_HasReached` 0x2295c0
pub fn stream_has_reached(
    mem: &mut dyn SndMem,
    env: &mut dyn StreamEnv,
    this: u32,
    ms: i32,
    info_buf: u32,
) -> i32 {
    env.call(mem, 0x0022_9490, &[this, info_buf]);
    let cur = mem.r32(info_buf.wrapping_add(8)) as i32;
    if cur < ms {
        0
    } else {
        1
    }
}

/// `Stream_IsPlaying` 0x229628
pub fn stream_is_playing(
    mem: &mut dyn SndMem,
    env: &mut dyn StreamEnv,
    this: u32,
    info_buf: u32,
) -> i32 {
    env.call(mem, 0x0022_94d8, &[this, info_buf, 0]);
    if mem.r32(info_buf) == 2 {
        1
    } else {
        0
    }
}

/// `Stream_GetPlayTime` 0x2296c0
pub fn stream_get_play_time(
    mem: &mut dyn SndMem,
    env: &mut dyn StreamEnv,
    this: u32,
    info_buf: u32,
) -> f32 {
    env.call(mem, 0x0022_94d8, &[this, info_buf, 0]);
    if mem.r32(info_buf) == 2 {
        let a = mem.r32(info_buf.wrapping_add(4));
        let b = mem.r32(info_buf.wrapping_add(8));
        (a.wrapping_add(b) as i32) as f32
    } else {
        0.0
    }
}

/// `Stream_Stop` 0x229868
pub fn stream_stop(mem: &mut dyn SndMem, env: &mut dyn StreamEnv, this: u32) -> u32 {
    let handle = mem.r32(this.wrapping_add(4));
    env.call(mem, 0x002d_2968, &[handle])
}

/// `Stream_GetState` 0x229870
pub fn stream_get_state(
    mem: &mut dyn SndMem,
    env: &mut dyn StreamEnv,
    this: u32,
    info_buf: u32,
) -> u32 {
    env.call(mem, 0x0022_9490, &[this, info_buf]);
    mem.r32(info_buf)
}

/// `cStreamSys::~cStreamSys` 0x229948
pub fn stream_sys_dtor(
    mem: &mut dyn SndMem,
    env: &mut dyn StreamEnv,
    this: u32,
    delete_flags: u32,
) {
    mem.w32(this.wrapping_add(4), 0x003a_0598);
    let mut count = mem.r32(this.wrapping_add(0xa4c)) as i32;
    let mut arr = mem.r32(this.wrapping_add(0xa50));
    if count > 0 {
        let mut i = 0i32;
        while i < count {
            let slot = mem.r32(arr.wrapping_add((i as u32) << 2));
            if slot != 0 {
                stream_delete(mem, env, slot, 3);
                count = mem.r32(this.wrapping_add(0xa4c)) as i32;
                arr = mem.r32(this.wrapping_add(0xa50));
            }
            i += 1;
        }
    }
    if arr != 0 {
        env.call(mem, 0x0014_a040, &[arr]);
    }
    env.call(mem, 0x0022_2100, &[this, delete_flags]);
}

/// `SndSys_OpenStream` 0x229ae8
pub fn snd_sys_open_stream(
    mem: &mut dyn SndMem,
    env: &mut dyn StreamEnv,
    this: u32,
    a1: u32,
    a2: u32,
    a3: u32,
    t0: u32,
) {
    let depth = mem.r32(this.wrapping_add(0x20)).wrapping_add(1);
    mem.w32(this.wrapping_add(0x20), depth);
    let arr24 = mem.r32(this.wrapping_add(0x24));
    let dst = arr24.wrapping_add(depth.wrapping_mul(0x18));
    for i in 0..0x18u32 {
        let b = mem.r8(this.wrapping_add(8).wrapping_add(i));
        mem.w8(dst.wrapping_add(i), b);
    }

    let d = mem.r32(this.wrapping_add(0x20));
    mem.w32(this.wrapping_add(0x28).wrapping_add(d << 2), 0);
    let p38 = mem.r32(this.wrapping_add(0x38));
    mem.w32(p38.wrapping_add(d << 2), 0);
    let p24 = mem.r32(this.wrapping_add(0x24));
    let b0 = mem.r8(p24.wrapping_add(d.wrapping_mul(0x18))) as i8 as i32 as u32;
    let p3c = mem.r32(this.wrapping_add(0x3c));
    mem.w32(p3c.wrapping_add(d << 2), b0);
    let p40 = mem.r32(this.wrapping_add(0x40));
    mem.w32(p40.wrapping_add(d << 2), 0);

    let d2 = mem.r32(this.wrapping_add(0x20));
    env.call(mem, 0x002f_b468, &[this.wrapping_add(0x44).wrapping_add(d2 << 3), 0, 8]);

    let d3 = mem.r32(this.wrapping_add(0x20));
    let p68 = mem.r32(this.wrapping_add(0x68));
    mem.w32(p68.wrapping_add(d3 << 2), 0);
    let p6c = mem.r32(this.wrapping_add(0x6c));
    mem.w32(p6c.wrapping_add(d3 << 2), 0);
    let p74 = mem.r32(this.wrapping_add(0x74));
    let e74 = p74.wrapping_add(d3 << 4);
    mem.w32(e74.wrapping_add(4), 0);
    let p64 = mem.r32(this.wrapping_add(0x64));
    mem.w32(p64.wrapping_add(d3 << 2), 0);
    let p70 = mem.r32(this.wrapping_add(0x70));
    mem.w32(p70.wrapping_add(d3 << 2), 0);
    mem.w32(e74, 0x64);
    mem.w32(e74.wrapping_add(8), 0x5a);
    mem.w32(e74.wrapping_add(0x0c), 0x32);
    let p78 = mem.r32(this.wrapping_add(0x78));
    mem.w32(p78.wrapping_add(d3 << 2), 0);
    let p7c = mem.r32(this.wrapping_add(0x7c));
    mem.w32(p7c.wrapping_add(d3 << 2), 1);
    let p40_2 = mem.r32(this.wrapping_add(0x40));
    mem.w32(p40_2.wrapping_add(d3 << 2), a2);

    env.call(mem, 0x0022_99f8, &[this, a1, a3, t0]);

    let d4 = mem.r32(this.wrapping_add(0x20)).wrapping_sub(1);
    mem.w32(this.wrapping_add(0x20), d4);
}

/// `StreamSys_SetFile` 0x229d18
pub fn stream_sys_set_file(
    mem: &mut dyn SndMem,
    env: &mut dyn StreamEnv,
    this: u32,
    slot_idx: u32,
    file: u32,
) {
    let arr = mem.r32(this.wrapping_add(0xa50));
    let slot = mem.r32(arr.wrapping_add(slot_idx << 2));
    if slot != 0 {
        env.call(mem, 0x0022_92e8, &[slot, file]);
    }
}

/// `StreamSys_StopStream` 0x229fa0
pub fn stream_sys_stop_stream(
    mem: &mut dyn SndMem,
    env: &mut dyn StreamEnv,
    this: u32,
    slot_idx: u32,
) {
    let arr = mem.r32(this.wrapping_add(0xa50));
    let slot = mem.r32(arr.wrapping_add(slot_idx << 2));
    if slot != 0 {
        stream_stop(mem, env, slot);
    }
}

/// `SndHandle_IsDone` 0x22a0c8
pub fn snd_handle_is_done(
    mem: &mut dyn SndMem,
    env: &mut dyn StreamEnv,
    handle: u32,
    info_buf: u32,
) -> i32 {
    env.call(mem, 0x002d_0908, &[]);
    let ret = env.call(mem, 0x002d_2c10, &[handle, info_buf]) as i32;
    env.call(mem, 0x002d_0938, &[]);
    if mem.r32(info_buf) == 3 || ret < 0 {
        1
    } else {
        0
    }
}

/// `StreamSys_GetSlotHandle` 0x22a278
pub fn stream_sys_get_slot_handle(
    mem: &mut dyn SndMem,
    env: &mut dyn StreamEnv,
    this: u32,
    slot_idx: u32,
) -> i32 {
    let arr = mem.r32(this.wrapping_add(0xa50));
    let slot = mem.r32(arr.wrapping_add(slot_idx << 2));
    if slot == 0 {
        -1
    } else {
        env.call(mem, 0x0022_9680, &[slot]) as i32
    }
}
