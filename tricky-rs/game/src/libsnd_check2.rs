//! EA `lib-snd` EE-memory ports for `X3b` (final 16 non-`SpeechLib` `ported`/unchecked `lib-snd`
//! functions checked bit-for-bit):
//! - `SndHandle_GetState` `0x2d2c10`, `SndHandle_Fade` `0x2d3048`, `SndHandle_SetVolume` `0x2d3108`,
//!   `SndHandle_SetPitch` `0x2d31b8`, `SndHandle_Stop` `0x2d3260`, `SndHandle_IsDead` `0x2d3338`,
//!   `SndHandle_SetPan` `0x2d3480`, `SndHandle_SetPitchBend` `0x2d6a18`, `SndHandle_Release` `0x2dfda0`
//! - `SndVoice_Validate` `0x2d50f0`, `SND_ParsePTLayer` `0x2d5410`, `SndSound_ParseHeader` `0x2d60b0`,
//!   `SndPT_NextTag` `0x2dffe8`
//! - `SndMt_PullStream` `0x2e17d0`, `SndFx_PcmOut_Pull` `0x2e39d0`, `Snd_FloatToPcm16` `0x2e3a5c`

use crate::libsnd_check::{
    CheckCb, FN_SND_MEM_COPY, FN_SND_STREAM_FIND_REQ, FN_SND_STREAM_GET, FN_SND_VOICE_CALC_PITCH,
    FN_SND_VOICE_CALC_VOL, FN_SND_VOICE_UPDATE_PITCH, FN_SND_VOICE_UPDATE_VOL, G_SND,
};
use crate::libsnd_dsp::SndMem;

pub const FN_SND_MEM_ALLOC: u32 = 0x002d_0b98;
pub const FN_SND_VOICE_NEXT_IN_GROUP: u32 = 0x002d_5350;
pub const FN_SND_VOICE_STOP_CH: u32 = 0x002d_c340;
pub const FN_SND_VOICE_UPDATE_PAN: u32 = 0x002d_d560;
pub const FN_SND_PLAY_PARAMS_DEFAULTS: u32 = 0x002d_fe78;
pub const FN_SND_SV_GET_PACKET: u32 = 0x002d_f9b8;
pub const FN_SND_SV_CONSUME: u32 = 0x002d_fc08;
pub const FN_MT_INIT_DECODER: u32 = 0x002e_3070;
pub const FN_MT_DECODE_FRAME: u32 = 0x002e_31e8;

#[inline]
fn ps2_load(x: f32) -> f32 {
    let b = x.to_bits();
    match (b >> 23) & 0xff {
        0 => f32::from_bits(b & 0x8000_0000),
        0xff => f32::from_bits((b & 0x8000_0000) | f32::MAX.to_bits()),
        _ => x,
    }
}

#[inline]
fn ps2_cvt_w_s(x: f32) -> i32 {
    let a = ps2_load(x) as f64;
    if a >= i32::MAX as f64 {
        i32::MAX
    } else if a <= i32::MIN as f64 {
        i32::MIN
    } else {
        a.trunc() as i32
    }
}

#[inline]
fn snd_pt_read_be<M: SndMem>(mem: &M, ptr: u32, len: u32) -> i32 {
    let mut acc = 0u32;
    for i in 0..len {
        acc = (acc << 8).wrapping_add(mem.r8(ptr.wrapping_add(i)) as u32);
    }
    let mut v = acc as i32;
    if len == 1 && v >= 0x80 {
        v -= 0x100;
    } else if len == 2 && v > 0x7fff {
        v -= 0x1_0000;
    } else if len == 3 && v > 0x7f_ffff {
        v = v.wrapping_add(0xff00_0000u32 as i32);
    }
    v
}

/// `SndVoice_Validate` 0x2d50f0
pub fn snd_voice_validate<M: SndMem>(mem: &M, handle: i32) -> i32 {
    if handle < 0 {
        return -8;
    }
    let idx = handle & 0xff;
    if idx >= (mem.r16(G_SND + 0x1e0) as i16 as i32) {
        return -8;
    }
    let vp = mem.r32(G_SND + 0x240).wrapping_add((idx as u32).wrapping_mul(0x88));
    if (mem.r8(vp + 0x65) as i8) == 0 || (mem.r32(vp) as i32) != handle {
        return -8;
    }
    idx
}

/// `SndHandle_GetState` 0x2d2c10
pub fn snd_handle_get_state<M: SndMem, C: CheckCb<M>>(
    mem: &mut M,
    cb: &mut C,
    handle: i32,
    out_state: u32,
) -> i32 {
    mem.w32(out_state, 0);
    mem.w32(out_state + 4, 0);
    mem.w32(out_state + 8, 0);
    mem.w32(out_state + 0xc, 0);
    if handle < 0 {
        return -8;
    }
    let s = cb.call(mem, FN_SND_STREAM_GET, (handle & 0xff) as u32, 0, 0, 0, 0) as u32;
    if s == 0 {
        return -8;
    }
    let req = cb.call(mem, FN_SND_STREAM_FIND_REQ, handle as u32, 0, 0, 0, 0) as u32;
    if req == 0 {
        mem.w32(out_state, 3);
        return 0;
    }
    if (mem.r32(req + 8) as i32) < 0 {
        mem.w32(out_state, 0);
        return 0;
    }
    let rate = if mem.r32(s) == req {
        mem.w32(out_state, 2);
        mem.r16(s + 0x1c) as u32
    } else {
        mem.w32(out_state, 1);
        mem.r16(s + 0x20) as u32
    };
    let played = mem.r32(req + 0x14) as u64;
    let total = mem.r32(req + 0x18);
    let rem = total.wrapping_sub(played as u32) as u64;
    mem.w32(out_state + 4, ((played * 1000) / (rate as u64)) as u32);
    mem.w32(out_state + 8, ((rem * 1000) / (rate as u64)) as u32);
    let queued = mem.r32(req + 0x1c);
    mem.w32(out_state + 0xc, queued.wrapping_mul(1000) / rate);
    0
}

/// `SndHandle_Fade` 0x2d3048
pub fn snd_handle_fade<M: SndMem, C: CheckCb<M>>(
    mem: &mut M,
    cb: &mut C,
    handle: i32,
    ticks: i32,
    target_vol: i32,
) -> i32 {
    let vid = snd_voice_validate(mem, handle);
    if vid < 0 {
        return vid;
    }
    let eff_ticks = if ticks > 0 { ticks } else { 1 };
    let tgt = target_vol << 16;
    let iter = cb.scratch(4);
    mem.w32(iter, 0xffff_ffff);
    while cb.call(mem, FN_SND_VOICE_NEXT_IN_GROUP, vid as u32, iter, 0, 0, 0) != 0 {
        let v = mem.r32(iter);
        let vp = mem.r32(G_SND + 0x240).wrapping_add(v.wrapping_mul(0x88));
        let cur = mem.r32(vp + 0x38) as i32;
        mem.w32(vp + 0x34, tgt as u32);
        mem.w32(vp + 0x30, tgt.wrapping_sub(cur).wrapping_div(eff_ticks) as u32);
    }
    vid
}

/// `SndHandle_SetVolume` 0x2d3108
pub fn snd_handle_set_volume<M: SndMem, C: CheckCb<M>>(
    mem: &mut M,
    cb: &mut C,
    handle: i32,
    vol: i32,
) -> i32 {
    let vid = snd_voice_validate(mem, handle);
    if vid < 0 {
        return vid;
    }
    let iter = cb.scratch(4);
    mem.w32(iter, 0xffff_ffff);
    while cb.call(mem, FN_SND_VOICE_NEXT_IN_GROUP, vid as u32, iter, 0, 0, 0) != 0 {
        let v = mem.r32(iter);
        let vp = mem.r32(G_SND + 0x240).wrapping_add(v.wrapping_mul(0x88));
        let new_v = vol << 16;
        let old_v = mem.r32(vp + 0x38) as i32;
        mem.w32(vp + 0x30, 0);
        if old_v == new_v {
            return 0;
        }
        mem.w32(vp + 0x38, new_v as u32);
        cb.call(mem, FN_SND_VOICE_CALC_VOL, v, 0, 0, 0, 0);
        cb.call(mem, FN_SND_VOICE_UPDATE_VOL, mem.r32(iter), 0, 0, 0, 0);
    }
    vid
}

/// `SndHandle_SetPitch` 0x2d31b8
pub fn snd_handle_set_pitch<M: SndMem, C: CheckCb<M>>(
    mem: &mut M,
    cb: &mut C,
    handle: i32,
    pitch: i32,
) -> i32 {
    let vid = snd_voice_validate(mem, handle);
    if vid < 0 {
        return vid;
    }
    let iter = cb.scratch(4);
    mem.w32(iter, 0xffff_ffff);
    while cb.call(mem, FN_SND_VOICE_NEXT_IN_GROUP, vid as u32, iter, 0, 0, 0) != 0 {
        let v = mem.r32(iter);
        let vp = mem.r32(G_SND + 0x240).wrapping_add(v.wrapping_mul(0x88));
        if (mem.r16(vp + 0x84) as u32) == (pitch as u32) {
            return 0;
        }
        mem.w16(vp + 0x84, pitch as u16);
        cb.call(mem, FN_SND_VOICE_CALC_PITCH, v, 0, 0, 0, 0);
        cb.call(mem, FN_SND_VOICE_UPDATE_PITCH, mem.r32(iter), 0, 0, 0, 0);
    }
    vid
}

/// `SndHandle_Stop` 0x2d3260
pub fn snd_handle_stop<M: SndMem, C: CheckCb<M>>(mem: &mut M, cb: &mut C, handle: i32) -> i32 {
    let vid = snd_voice_validate(mem, handle);
    if vid < 0 {
        return vid;
    }
    let iter = cb.scratch(4);
    mem.w32(iter, 0xffff_ffff);
    while cb.call(mem, FN_SND_VOICE_NEXT_IN_GROUP, vid as u32, iter, 0, 0, 0) != 0 {
        cb.call(mem, FN_SND_VOICE_STOP_CH, mem.r32(iter), 0, 0, 0, 0);
    }
    vid
}

/// `SndHandle_IsDead` 0x2d3338
pub fn snd_handle_is_dead<M: SndMem>(mem: &M, handle: i32) -> i32 {
    ((snd_voice_validate(mem, handle) as u32) >> 31) as i32
}

/// `SndHandle_SetPan` 0x2d3480
pub fn snd_handle_set_pan<M: SndMem, C: CheckCb<M>>(
    mem: &mut M,
    cb: &mut C,
    handle: i32,
    angle: i32,
    dist: i32,
) -> i32 {
    let clamped = dist.clamp(-0x4000, 0x3fff);
    let vid = snd_voice_validate(mem, handle);
    if vid < 0 {
        return vid;
    }
    let iter = cb.scratch(4);
    mem.w32(iter, 0xffff_ffff);
    while cb.call(mem, FN_SND_VOICE_NEXT_IN_GROUP, vid as u32, iter, 0, 0, 0) != 0 {
        let v = mem.r32(iter);
        let vp = mem.r32(G_SND + 0x240).wrapping_add(v.wrapping_mul(0x88));
        let base_pan = mem.r16(vp + 0x4a) as u32;
        mem.w16(vp + 0x1e, clamped as u16);
        mem.w16(vp + 0x1c, base_pan.wrapping_add(angle as u32) as u16);
        cb.call(mem, FN_SND_VOICE_UPDATE_PAN, v, 0, 0, 0, 0);
    }
    vid
}

/// `SndHandle_SetPitchBend` 0x2d6a18
pub fn snd_handle_set_pitch_bend<M: SndMem, C: CheckCb<M>>(
    mem: &mut M,
    cb: &mut C,
    handle: i32,
    bend: i32,
) -> i32 {
    let vid = snd_voice_validate(mem, handle);
    if vid < 0 {
        return vid;
    }
    let iter = cb.scratch(4);
    mem.w32(iter, 0xffff_ffff);
    while cb.call(mem, FN_SND_VOICE_NEXT_IN_GROUP, vid as u32, iter, 0, 0, 0) != 0 {
        let v = mem.r32(iter);
        let vp = mem.r32(G_SND + 0x240).wrapping_add(v.wrapping_mul(0x88));
        if (mem.r8(vp + 0x2b) as i8 as i32) == bend {
            return 0;
        }
        if (mem.r16(vp + 0x7e) as i16) == 0 {
            return 0;
        }
        mem.w8(vp + 0x2b, bend as u8);
        mem.w16(vp + 0x82, 0);
        cb.call(mem, FN_SND_VOICE_CALC_PITCH, mem.r32(iter), 0, 0, 0, 0);
        cb.call(mem, FN_SND_VOICE_UPDATE_PITCH, mem.r32(iter), 0, 0, 0, 0);
    }
    vid
}

/// `SndHandle_Release` 0x2dfda0
pub fn snd_handle_release<M: SndMem, C: CheckCb<M>>(mem: &mut M, cb: &mut C, handle: i32) -> i32 {
    let vid = snd_voice_validate(mem, handle);
    if vid < 0 {
        return vid;
    }
    let iter = cb.scratch(4);
    mem.w32(iter, 0xffff_ffff);
    while cb.call(mem, FN_SND_VOICE_NEXT_IN_GROUP, vid as u32, iter, 0, 0, 0) != 0 {
        let v = mem.r32(iter);
        let vp = mem.r32(G_SND + 0x240).wrapping_add(v.wrapping_mul(0x88));
        let rel_seg = mem.r8(vp + 0x4f) as i8;
        if rel_seg < 0 {
            cb.call(mem, FN_SND_VOICE_STOP_CH, v, 0, 0, 0, 0);
        } else if (mem.r8(vp + 0x4e) as i8) < rel_seg {
            mem.w8(vp + 0x4e, rel_seg as u8);
            let ent = mem.r32(vp + 0x68).wrapping_add((rel_seg as i32 as u32) << 3);
            let cur_vol = mem.r32(vp + 0x40) as i32;
            let dur = mem.r32(ent) as i32;
            mem.w32(vp + 0x44, dur as u32);
            let tgt_vol = (mem.r32(ent + 4) << 16) as i32;
            mem.w32(vp + 0x3c, tgt_vol.wrapping_sub(cur_vol).wrapping_div(dur) as u32);
        }
    }
    vid
}

/// `SndPT_NextTag` 0x2dffe8
pub fn snd_pt_next_tag<M: SndMem>(mem: &mut M, iter: u32) -> i32 {
    let mut p = mem.r32(iter);
    while mem.r8(p) == 0xfc {
        p = p.wrapping_add(1);
        mem.w32(iter, p);
    }
    let tag = mem.r8(p) as u32;
    mem.w32(iter + 4, tag);
    if tag == 0xff {
        return 0;
    }
    let next_p = p.wrapping_add(1);
    mem.w32(iter, next_p);
    if tag == 0xfd || tag == 0xfe {
        return 1;
    }
    let mut len = mem.r8(next_p) as u32;
    mem.w32(iter + 0x10, len);
    if len == 0xff {
        len = snd_pt_read_be(mem, p.wrapping_add(2), 4) as u32;
        mem.w32(iter + 0x10, len);
        mem.w32(iter, mem.r32(iter).wrapping_add(4));
    }
    let data_ptr = mem.r32(iter).wrapping_add(1);
    mem.w32(iter, data_ptr);
    mem.w32(iter + 0xc, data_ptr);
    if len < 5 {
        let val = snd_pt_read_be(mem, data_ptr, len);
        mem.w32(iter + 8, val as u32);
    }
    mem.w32(iter, mem.r32(iter).wrapping_add(mem.r32(iter + 0x10)));
    1
}

/// `SND_ParsePTLayer` 0x2d5410
pub fn snd_parse_pt_layer<M: SndMem>(mem: &mut M, cursor_ptr: u32, out: u32) -> i32 {
    let mut vals_lo = [0u32; 0x26];
    let mut ptrs_lo = [0u32; 0x26];
    let mut vals_hi = [0u32; 0x28];
    let mut ptrs_hi = [0u32; 0x28];
    let mut ch_pan = [0u32; 6];

    let start = mem.r32(cursor_ptr);
    mem.w32(out + 0x8c, start);

    vals_lo[2] = 0x7f;
    vals_lo[4] = 0x7f;
    vals_lo[7] = 0x3c;
    vals_lo[8] = 0xffff_ffff;
    vals_lo[9] = 1;
    vals_lo[12] = 0x40;
    vals_lo[14] = 0x7f;
    vals_lo[25] = 0x0035_1388;
    vals_lo[28] = 0x7f;
    vals_lo[37] = 1;
    mem.w8(out + 0x17, 0);

    vals_hi[2] = 1;
    vals_hi[4] = 0x5622;
    vals_hi[6] = 0xffff_ffff;
    vals_hi[7] = 0xffff_ffff;
    vals_hi[12] = 8;
    vals_hi[32] = 5;
    vals_hi[33] = 1;

    // Run SndPT_NextTag inline using a tiny local iterator
    let mut iter_ptr = start;
    let mut has_more = 0i32;
    loop {
        while mem.r8(iter_ptr) == 0xfc {
            iter_ptr = iter_ptr.wrapping_add(1);
        }
        let tag = mem.r8(iter_ptr) as u32;
        if tag == 0xff {
            break;
        }
        let mut p = iter_ptr.wrapping_add(1);
        let mut val = 0u32;
        let mut data_ptr = 0u32;
        let mut len = 0u32;
        if tag != 0xfd && tag != 0xfe {
            len = mem.r8(p) as u32;
            if len == 0xff {
                len = snd_pt_read_be(mem, iter_ptr.wrapping_add(2), 4) as u32;
                p = p.wrapping_add(4);
            }
            data_ptr = p.wrapping_add(1);
            if len < 5 {
                val = snd_pt_read_be(mem, data_ptr, len) as u32;
            }
            p = data_ptr.wrapping_add(len);
        }
        iter_ptr = p;

        if tag < 0x26 {
            vals_lo[tag as usize] = val;
            ptrs_lo[tag as usize] = data_ptr;
            if tag == 0x14 {
                let idx = mem.r8(out + 0x17) as i8 as i32;
                mem.w32(out + 0x34 + ((idx as u32) << 2), data_ptr);
                mem.w32(out + 0x44 + ((idx as u32) << 2), len);
                mem.w8(out + 0x17, mem.r8(out + 0x17).wrapping_add(1));
            }
        } else if (0x80..0xa8).contains(&tag) {
            let idx = (tag - 0x80) as usize;
            vals_hi[idx] = val;
            ptrs_hi[idx] = data_ptr;
        } else if tag == 0xfe {
            has_more = 1;
            break;
        }
    }

    mem.w8(out + 8, vals_lo[1] as u8);
    mem.w8(out + 9, vals_lo[2] as u8);
    mem.w8(out + 0xa, vals_lo[3] as u8);
    mem.w8(out + 0xb, vals_lo[4] as u8);
    mem.w8(out + 0xc, vals_lo[6] as u8);
    mem.w8(out + 0xd, vals_lo[7] as u8);
    mem.w8(out + 0xe, vals_lo[8] as u8);
    mem.w8(out + 0xf, vals_lo[9] as u8);
    mem.w8(out + 0x10, vals_lo[10] as u8);
    mem.w8(out + 0x11, vals_lo[12] as u8);
    mem.w8(out + 0x12, vals_lo[13] as u8);
    mem.w8(out + 0x14, vals_lo[14] as u8);
    mem.w8(out + 0x15, vals_lo[15] as u8);
    mem.w16(out + 4, vals_lo[16] as u16);
    mem.w16(out + 6, vals_lo[17] as u16);
    mem.w32(out + 0x20, ptrs_lo[18].wrapping_add(vals_lo[18]));
    mem.w8(out + 0x16, vals_lo[19] as u8);

    mem.w32(out + 0x24, ptrs_lo[23].wrapping_add(vals_lo[23]));
    mem.w32(out + 0x28, ptrs_lo[25].wrapping_add(vals_lo[25]));
    mem.w8(out + 0x1a, vals_lo[28] as u8);
    mem.w32(out + 0x2c, ptrs_lo[29].wrapping_add(vals_lo[29]));
    mem.w8(out + 0x1b, vals_lo[30] as u8);
    mem.w8(out + 0x1c, vals_lo[31] as u8);
    mem.w32(out + 0x30, ptrs_lo[32].wrapping_add(vals_lo[32]));
    mem.w8(out + 0x1d, vals_lo[33] as u8);
    mem.w16(out + 0x54, vals_lo[34] as u16);
    mem.w8(out + 0x1e, vals_lo[35] as u8);
    mem.w16(out, vals_lo[36] as u16);
    mem.w8(out + 0x1f, vals_lo[37] as u8);

    mem.w8(out + 2, vals_hi[0] as u8);
    let nch = vals_hi[2] as u8;
    mem.w8(out + 3, nch);
    mem.w8(out + 0x13, vals_hi[32] as u8);
    mem.w16(out + 0x56, vals_hi[4] as u16);
    mem.w32(out + 0x58, vals_hi[5]);
    mem.w32(out + 0x5c, vals_hi[6]);
    mem.w32(out + 0x60, vals_hi[7]);
    mem.w16(out + 0x18, vals_hi[12] as u16);
    mem.w32(out + 0x64, ptrs_hi[10]);
    mem.w32(out + 0x68, vals_hi[8]);
    mem.w32(out + 0x6c, vals_hi[9]);
    mem.w32(out + 0x70, vals_hi[20]);
    mem.w32(out + 0x74, vals_hi[21]);
    mem.w32(out + 0x78, vals_hi[34]);
    mem.w32(out + 0x7c, vals_hi[35]);

    ch_pan[0] = vals_hi[28];
    ch_pan[1] = vals_hi[29];
    ch_pan[2] = vals_hi[30];
    ch_pan[3] = vals_hi[31];
    ch_pan[4] = vals_hi[38];
    ch_pan[5] = vals_hi[39];

    let nch_i = nch as i8 as i32;
    for i in 0..nch_i {
        if mem.r8(G_SND + 0x3b) == 2 && (mem.r8(out + 3) as i8) == 2 {
            ch_pan[i as usize] = 0;
        }
        let cur_nch = mem.r8(out + 3) as i8 as i32;
        let tbl_off = ((cur_nch - 1) * 12 + i * 2) as u32;
        let base_pan = mem.r16(G_SND + 0x25c + tbl_off);
        mem.w16(out + 0x80 + ((i as u32) << 1), base_pan.wrapping_add(ch_pan[i as usize] as u16));
    }

    let t9 = vals_hi[33];
    if t9 != 1 && mem.r16(out + 0x18) == 8 {
        let mut f = if (t9 & 1) != 0 { 8u16 } else { 0u16 };
        if (t9 & 2) != 0 {
            f |= 4;
        }
        if (t9 & 0x80) != 0 {
            f |= 0x20;
        }
        if (t9 & 0x40) != 0 {
            f |= 0x40;
        }
        mem.w16(out + 0x18, f);
    }

    mem.w32(cursor_ptr, iter_ptr);
    has_more
}

/// `SndSound_ParseHeader` 0x2d60b0
pub fn snd_sound_parse_header<M: SndMem, C: CheckCb<M>>(
    mem: &mut M,
    cb: &mut C,
    bank_base: u32,
    hdr_ptr: u32,
    fmt_out: u32,
    aux_out: u32,
    addrs_out: u32,
) {
    let mut ch_pan = [0u32; 6];
    for i in 0..4u32 {
        mem.w8(fmt_out + i, 0);
    }
    for i in 0..0x68u32 {
        mem.w8(aux_out + i, 0);
    }
    for i in 0..0x1cu32 {
        mem.w8(addrs_out + i, 0);
    }
    cb.call(mem, FN_SND_PLAY_PARAMS_DEFAULTS, aux_out, 0, 0, 0, 0);

    mem.w16(fmt_out, 0x5622);
    mem.w8(fmt_out + 3, 5);
    mem.w8(fmt_out + 2, 1);
    mem.w32(addrs_out, 0);

    let mut s5 = 8u32;
    let mut s6 = 1u32;
    let mut s7 = 0u32;
    let mut cb_idx = 0u32;

    let pt_iter = cb.scratch(0x18);
    mem.w32(pt_iter, hdr_ptr.wrapping_add(4));
    while snd_pt_next_tag(mem, pt_iter) != 0 {
        let tag = mem.r32(pt_iter + 4);
        let val = mem.r32(pt_iter + 8);
        let data_ptr = mem.r32(pt_iter + 0xc);
        let len = mem.r32(pt_iter + 0x10);
        match tag {
            0xa0 => mem.w8(fmt_out + 3, val as u8),
            0x9c => ch_pan[0] = val,
            0x9d => ch_pan[1] = val,
            0x9e => ch_pan[2] = val,
            0x9f => ch_pan[3] = val,
            0xa6 => ch_pan[4] = val,
            0xa7 => ch_pan[5] = val,
            0x98 | 0x99 | 0x9a | 0x9b | 0xa4 | 0xa5 => {
                let slot = match tag {
                    0x98 => 0u32,
                    0x99 => 1,
                    0x9a => 2,
                    0x9b => 3,
                    0xa4 => 4,
                    _ => 5,
                };
                let dst = cb.call(mem, FN_SND_MEM_ALLOC, len, 0, 0, 0, 0) as u32;
                mem.w32(aux_out + 0x18 + slot * 4, dst);
                cb.call(mem, FN_SND_MEM_COPY, dst, data_ptr, len, 0, 0);
                mem.w32(aux_out + 0x30 + slot * 4, len);
            }
            0x80 => mem.w8(aux_out + 7, val as u8),
            0x82 => mem.w8(fmt_out + 2, val as u8),
            0x84 => mem.w16(fmt_out, val as u16),
            0x85 => mem.w32(addrs_out, val),
            0x8a => s7 = data_ptr,
            0x13 => mem.w8(aux_out + 5, val as u8),
            0x0a => mem.w8(aux_out + 6, val as u8),
            0x06 => mem.w8(aux_out + 2, val as u8),
            0x8c => s5 = val,
            0x88 => mem.w32(addrs_out + 4, val),
            0x89 => mem.w32(addrs_out + 8, val),
            0x94 => mem.w32(addrs_out + 0xc, val),
            0x95 => mem.w32(addrs_out + 0x10, val),
            0xa2 => mem.w32(addrs_out + 0x14, val),
            0xa3 => mem.w32(addrs_out + 0x18, val),
            0xa1 => s6 = val,
            0x14 => {
                mem.w32(aux_out + 0x48 + cb_idx * 4, data_ptr);
                mem.w32(aux_out + 0x58 + cb_idx * 4, len);
                cb_idx += 1;
            }
            _ => {}
        }
    }

    if s6 != 1 && s5 == 8 {
        let mut f = if (s6 & 1) != 0 { 8u32 } else { 0u32 };
        if (s6 & 2) != 0 {
            f |= 4;
        }
        if (s6 & 0x80) != 0 {
            f |= 0x20;
        }
        f |= s6 & 0x40;
        s5 = f;
    }
    mem.w16(aux_out + 8, s5 as u16);

    let nch = mem.r8(fmt_out + 2) as i32;
    for i in (0..nch).rev() {
        if mem.r8(G_SND + 0x3b) == 2 && (mem.r8(fmt_out + 2) as i32) == 2 {
            ch_pan[i as usize] = 0;
        }
        let cur_nch = mem.r8(fmt_out + 2) as i32;
        let tbl_off = ((cur_nch - 1) * 12 + i * 2) as u32;
        let base_pan = mem.r16(G_SND + 0x25c + tbl_off);
        mem.w16(aux_out + 0xc + ((i as u32) << 1), base_pan.wrapping_add(ch_pan[i as usize] as u16));

        let flags = mem.r16(aux_out + 8);
        let ch_addr = addrs_out + 4 + ((i as u32) << 2);
        if (flags & 4) != 0 {
            mem.w32(ch_addr, bank_base.wrapping_add(mem.r32(ch_addr)));
        }
        if (mem.r16(aux_out + 8) & 0x308) != 0 && s7 != 0 {
            let s7_val = mem.r32(s7);
            if i == 0 {
                mem.w32(addrs_out + 4, s7_val);
            } else {
                let diff = mem.r32(ch_addr).wrapping_sub(mem.r32(addrs_out + 4));
                mem.w32(ch_addr, s7_val.wrapping_add(diff));
            }
        }
    }
}

/// `SndMt_PullStream` 0x2e17d0
pub fn snd_mt_pull_stream<M: SndMem, C: CheckCb<M>>(
    mem: &mut M,
    cb: &mut C,
    ctx: u32,
    mut want: i32,
    _unused: u32,
    mut dst: u32,
) -> i32 {
    let prev = mem.r32(ctx + 0xd6c);
    if prev != 0 {
        cb.call(mem, FN_SND_SV_CONSUME, mem.r32(ctx + 0xd68), mem.r8(ctx + 0xd74) as u32, prev, 0, 0);
        mem.w32(ctx + 0xd6c, 0);
    }
    if want <= 0 {
        return mem.r32(ctx + 0xd6c) as i32;
    }

    let pkt_flags_sp = cb.scratch(4);
    while want > 0 {
        if (mem.r16(ctx + 0xd70) as i32) >= (mem.r32(ctx + 0xd64) as i32) {
            let pkt = cb.call(
                mem,
                FN_SND_SV_GET_PACKET,
                mem.r32(ctx + 0xd68),
                mem.r8(ctx + 0xd74) as u32,
                ctx + 0xd64,
                pkt_flags_sp,
                0,
            ) as u32;
            mem.w16(ctx + 0xd70, 0);
            mem.w32(ctx + 0xd60, pkt);
            if pkt == 0 {
                if mem.r32(ctx + 0xd6c) != 0 {
                    for i in 0..((want as u32) << 1) {
                        mem.w8(dst + i, 0);
                    }
                }
                mem.w32(ctx + 0xd64, 0);
                return mem.r32(ctx + 0xd6c) as i32;
            }
            if mem.r8(pkt) != 0 {
                mem.w16(ctx + 0xd72, 0);
                cb.call(mem, FN_MT_INIT_DECODER, pkt.wrapping_add(1), ctx + 0x10, 0, 0, 0);
            } else {
                mem.w32(ctx + 0x18, 8);
                mem.w32(ctx + 0x10, pkt.wrapping_add(2));
                mem.w32(ctx + 0x14, mem.r8(pkt.wrapping_add(1)) as u32);
            }
        }

        if mem.r16(ctx + 0xd72) == 0 {
            cb.call(mem, FN_MT_DECODE_FRAME, ctx + 0x10, 0, 0, 0, 0);
            mem.w16(ctx + 0xd72, 0x1b0);
        }

        let avail_pkt = (mem.r32(ctx + 0xd64) as i32) - (mem.r16(ctx + 0xd70) as i32);
        let avail_frame = mem.r16(ctx + 0xd72) as i32;
        let take = avail_pkt.min(want).min(avail_frame);
        let src_off = ((0x1b0 - avail_frame) as u32) << 2;
        let src = ctx.wrapping_add(0x690).wrapping_add(src_off);
        let pull_fn = mem.r32(ctx + 0xd54);
        cb.call(mem, pull_fn, ctx + 0xd50, take as u32, src, dst, 0);

        want -= take;
        dst = dst.wrapping_add((take as u32) << 1);
        mem.w16(ctx + 0xd70, mem.r16(ctx + 0xd70).wrapping_add(take as u16));
        mem.w16(ctx + 0xd72, mem.r16(ctx + 0xd72).wrapping_sub(take as u16));
        mem.w32(ctx + 0xd6c, mem.r32(ctx + 0xd6c).wrapping_add(take as u32));
    }

    mem.r32(ctx + 0xd6c) as i32
}

/// `SndFx_PcmOut_Pull` 0x2e39d0
pub fn snd_fx_pcm_out_pull<M: SndMem, C: CheckCb<M>>(
    mem: &mut M,
    cb: &mut C,
    fx: u32,
    count: i32,
    src_floats: u32,
    dst_pcm: u32,
) -> i32 {
    let prev = mem.r32(fx);
    if prev != 0 {
        let param = mem.r16(fx + 0xe) as i16 as i32 as u32;
        let prev_fn = mem.r32(prev + 4);
        let got = cb.call(mem, prev_fn, prev, count as u32, dst_pcm, src_floats, param);
        if got <= 0 {
            return got;
        }
    }
    snd_float_to_pcm16(mem, count, src_floats, dst_pcm);
    count
}

/// `Snd_FloatToPcm16` 0x2e3a5c
pub fn snd_float_to_pcm16<M: SndMem>(
    mem: &mut M,
    mut count: i32,
    mut src: u32,
    mut dst: u32,
) {
    let clamp_one = |v: f32| -> i16 {
        let x = ps2_load(v);
        let c = x.max(-32768.0f32).min(32767.0f32);
        ps2_cvt_w_s(c) as i16
    };

    let mut rem = count & 3;
    while rem > 0 {
        let v = f32::from_bits(mem.r32(src));
        mem.w16(dst, clamp_one(v) as u16);
        count -= 1;
        src = src.wrapping_add(4);
        dst = dst.wrapping_add(2);
        rem -= 1;
    }

    loop {
        for i in 0..4u32 {
            let v = f32::from_bits(mem.r32(src.wrapping_add(i << 2)));
            mem.w16(dst.wrapping_add(i << 1), clamp_one(v) as u16);
        }
        count -= 4;
        src = src.wrapping_add(0x10);
        dst = dst.wrapping_add(8);
        if count <= 0 {
            break;
        }
    }
}
