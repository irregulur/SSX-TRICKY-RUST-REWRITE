//! EA `lib-snd` voice allocator, playback, pan-table, handle & FX-bus functions (`SLUS_203.26`, row G10z5):
//! - `SND_SetMasterVolume` `0x2d2f90`, `SND_StopAll` `0x2d32b8`, `SndHandle_GetTimeLeft` `0x2d3358`,
//!   `SND_SetFxBus` `0x2d3548`, `SND_ApplyFxBusLevels` `0x2d35f8`,
//!   `SndHandle_AddFx` `0x2d3718`, `SndHandle_RemoveFx` `0x2d3780`
//! - `SndVoice_IsPicked` `0x2d4ab0`, `SndVoice_Alloc` `0x2d4ae8`, `SndVoice_Release` `0x2d4f58`,
//!   `SndVoice_CalcVolume` `0x2d5148`, `SndVoice_NextInGroup` `0x2d5350`,
//!   `SndVoice_NextGroupId` `0x2d5960`, `SndVoice_PlayLayer` `0x2d59d8`, `SndSound_PlayLayers` `0x2d5e18`
//! - `Snd_PanCurve` `0x2d65f0`, `SND_BuildPanTable` `0x2d6618`, `SND_GetPanLevels` `0x2d68a8`

use crate::libsnd_dsp::{FxCall, SndMem};
use crate::libsnd_iop::{
    snd_get_voice_range, snd_voice_get_position, snd_voice_start, IopCall,
};
use crate::libsnd_softmix::{FN_SND_LOCK, FN_SND_UNLOCK};
use crate::libsnd_streamvoice::{snd_speaker_next_mask, snd_voice_calc_fx_send, G_SND};
use crate::libsnd_voice::{
    snd_fxbus_configure, snd_iop_set_fx_level, snd_voice_update_volume, G_SND_FX_CFG,
};
use crate::libsnd_xfer::{snd_voice_add_fx, snd_voice_remove_fx};

pub const G_VOICE_SEQ: u32 = 0x0035_1270;
pub const G_VOICE_PICKED: u32 = 0x0035_1278;
pub const G_VOICE_GROUP_SEQ: u32 = 0x0035_1390;
pub const G_PAN_CURVE_TABLE: u32 = 0x0035_1398;

pub const FN_SNDLAYER_RUN_CALLBACKS: u32 = 0x002d_0e98;
pub const FN_SNDHANDLE_STOP: u32 = 0x002d_3260;
pub const FN_SNDHANDLE_IS_DEAD: u32 = 0x002d_3338;
pub const FN_SNDVOICE_VALIDATE: u32 = 0x002d_50f0;
pub const FN_SNDVOICE_CALC_PITCH_MULT: u32 = 0x002d_5288;
pub const FN_SND_PARSE_PT_LAYER: u32 = 0x002d_5410;
pub const FN_SND_MIDI_PAN_TO_PAN: u32 = 0x002d_6910;
pub const FN_SND_RAND: u32 = 0x002d_6928;
pub const FN_SND_RAND_RANGE: u32 = 0x002d_ff90;
pub const FN_SNDHANDLE_SET_FX_SEND: u32 = 0x002d_fcf0;

const VOICE_REC_STRIDE: u32 = 0x88;

/// Extra scratch address provider for stack-allocated structs passed to `SND_ParsePTLayer` / `SndVoice_PlayLayer`.
pub trait AllocCall<M: SndMem>: IopCall<M> {
    /// Scratch address with at least `0xc0` bytes (`0x00..0x90` layer struct, `0x90..0x94` PT cursor, `0x94..0xa0` tmp).
    fn alloc_scratch(&self) -> u32;
}

/// `SND_SetMasterVolume` 0x2d2f90
pub fn snd_set_master_volume<M: SndMem, C: FxCall<M>>(
    mem: &mut M,
    cb: &mut C,
    vol: u8,
) -> i32 {
    cb.call(mem, FN_SND_LOCK, 0, 0, 0, 0);
    mem.w8(G_SND.wrapping_add(0x1d9), vol);
    let total = mem.r16(G_SND.wrapping_add(0x1e0)) as i16 as i32;
    for i in 0..total {
        let voices = mem.r32(G_SND.wrapping_add(0x240));
        let vrec = voices.wrapping_add((i as u32).wrapping_mul(VOICE_REC_STRIDE));
        if (mem.r8(vrec.wrapping_add(0x65)) as i8) == 1 && (mem.r32(vrec) as i32) >= 0 {
            snd_voice_calc_volume(mem, i);
            snd_voice_update_volume(mem, cb, i);
        }
    }
    cb.call(mem, FN_SND_UNLOCK, 0, 0, 0, 0);
    0
}

/// `SND_StopAll` 0x2d32b8
pub fn snd_stop_all<M: SndMem, C: FxCall<M>>(mem: &mut M, cb: &mut C) {
    cb.call(mem, FN_SND_LOCK, 0, 0, 0, 0);
    let total = mem.r16(G_SND.wrapping_add(0x1e0)) as i16 as i32;
    let mut i = 0i32;
    while i < total {
        let voices = mem.r32(G_SND.wrapping_add(0x240));
        let h = mem.r32(voices.wrapping_add((i as u32).wrapping_mul(VOICE_REC_STRIDE)));
        cb.call(mem, FN_SNDHANDLE_STOP, h, 0, 0, 0);
        i += 1;
    }
    cb.call(mem, FN_SND_UNLOCK, 0, 0, 0, 0);
}

/// `SndHandle_GetTimeLeft` 0x2d3358
pub fn snd_handle_get_time_left<M: SndMem, C: FxCall<M>>(
    mem: &mut M,
    cb: &mut C,
    handle: u32,
) -> i32 {
    let mut best = -7i32;
    let v0 = cb.call(mem, FN_SNDVOICE_VALIDATE, handle, 0, 0, 0);
    if v0 < 0 {
        return best;
    }
    let mut cur = -1i32;
    while snd_voice_next_in_group_val(mem, v0, &mut cur) != 0 {
        let voices = mem.r32(G_SND.wrapping_add(0x240));
        let vrec = voices.wrapping_add((cur as u32).wrapping_mul(VOICE_REC_STRIDE));
        let pos = if (mem.r32(vrec.wrapping_add(0x18)) as i32) > 0 {
            -7
        } else {
            snd_voice_get_position(mem, cb, cur) as i32
        };
        if pos < 0 {
            continue;
        }
        let rem = (mem.r32(vrec.wrapping_add(0x14)) as i32).wrapping_sub(pos);
        let rate = mem.r16(vrec.wrapping_add(0x20)) as i32;
        let ms = rem.wrapping_mul(100) / rate;
        let pitch_mult = mem.r16(vrec.wrapping_add(0x86)) as i32;
        let t = if (pitch_mult as u32) < 0x11 {
            0x7fff_ffff
        } else {
            let t1 = (ms << 12) / pitch_mult;
            let tempo = mem.r16(vrec.wrapping_add(0x66)) as i32;
            (t1 << 12) / tempo
        };
        if t > best {
            best = t;
        }
    }
    best
}

/// `SND_SetFxBus` 0x2d3548
pub fn snd_set_fx_bus<M: SndMem, C: FxCall<M>>(
    mem: &mut M,
    cb: &mut C,
    bus_flags: u32,
    level: u8,
    mode: u32,
    p8: u32,
    pc: u32,
) -> i32 {
    let bus = bus_flags & 0xffff_ff07;
    let flags = if (bus_flags & 0xf8) != 0 {
        bus_flags
    } else {
        bus_flags | 0xf8
    };
    let slot = G_SND_FX_CFG.wrapping_add(bus << 4);
    mem.w32(slot.wrapping_add(0x0c), pc);
    mem.w32(slot.wrapping_add(0x08), p8);
    mem.w32(slot, mode);
    let lvl = if mode == 0 { 0 } else { level };
    snd_fxbus_configure(mem, cb, flags);
    if (mem.r8(G_SND.wrapping_add(0x1d8)) as i8) != 0 {
        cb.call(mem, FN_SND_LOCK, 0, 0, 0, 0);
    }
    let rc = snd_apply_fx_bus_levels(mem, cb, flags, lvl);
    if (mem.r8(G_SND.wrapping_add(0x1d8)) as i8) != 0 {
        cb.call(mem, FN_SND_UNLOCK, 0, 0, 0, 0);
    }
    rc
}

/// `SND_ApplyFxBusLevels` 0x2d35f8
pub fn snd_apply_fx_bus_levels<M: SndMem, C: FxCall<M>>(
    mem: &mut M,
    cb: &mut C,
    bus_flags: u32,
    level: u8,
) -> i32 {
    let bus = bus_flags & 0xffff_ff07;
    let flags = if (bus_flags & 0xf8) != 0 {
        bus_flags
    } else {
        bus_flags | 0xf8
    };
    let base = G_SND.wrapping_add(bus << 4);
    if (flags & 0x10) != 0 {
        mem.w8(base.wrapping_add(0x24d), level);
    }
    if (flags & 0x20) != 0 {
        mem.w8(base.wrapping_add(0x24e), level);
    }
    if (flags & 0x40) != 0 {
        mem.w8(base.wrapping_add(0x24c), level);
    }
    let rc = snd_iop_set_fx_level(mem, flags as i32, level);
    if rc < 0 {
        return rc;
    }
    if (mem.r8(G_SND.wrapping_add(0x1d8)) as i8) == 0 {
        return 0;
    }
    cb.call(mem, FN_SND_LOCK, 0, 0, 0, 0);
    let total = mem.r16(G_SND.wrapping_add(0x1e0)) as i16 as i32;
    let mut i = 0i32;
    while i < total {
        let voices = mem.r32(G_SND.wrapping_add(0x240));
        let vrec = voices.wrapping_add((i as u32).wrapping_mul(VOICE_REC_STRIDE));
        let h = mem.r32(vrec);
        let send = mem.r8(vrec.wrapping_add(bus).wrapping_add(0x5d)) as i8 as i32 as u32;
        cb.call(mem, FN_SNDHANDLE_SET_FX_SEND, h, bus as i32, send, 0);
        i += 1;
    }
    cb.call(mem, FN_SND_UNLOCK, 0, 0, 0, 0);
    0
}

/// `SndHandle_AddFx` 0x2d3718
pub fn snd_handle_add_fx<M: SndMem, C: FxCall<M>>(
    mem: &mut M,
    cb: &mut C,
    handle: u32,
    fx: u32,
) -> i32 {
    let v0 = cb.call(mem, FN_SNDVOICE_VALIDATE, handle, 0, 0, 0);
    if v0 < 0 {
        return v0;
    }
    let mut cur = -1i32;
    while snd_voice_next_in_group_val(mem, v0, &mut cur) != 0 {
        snd_voice_add_fx(mem, cb, cur, fx);
    }
    v0
}

/// `SndHandle_RemoveFx` 0x2d3780
pub fn snd_handle_remove_fx<M: SndMem, C: FxCall<M>>(
    mem: &mut M,
    cb: &mut C,
    handle: u32,
    fx: u32,
) -> i32 {
    let v0 = cb.call(mem, FN_SNDVOICE_VALIDATE, handle, 0, 0, 0);
    if v0 < 0 {
        return v0;
    }
    let mut cur = -1i32;
    while snd_voice_next_in_group_val(mem, v0, &mut cur) != 0 {
        snd_voice_remove_fx(mem, cb, cur, fx as i32);
    }
    v0
}

/// `SndVoice_IsPicked` 0x2d4ab0
pub fn snd_voice_is_picked<M: SndMem>(mem: &M, voice: i32, count: i32) -> i32 {
    for i in 0..count {
        if (mem.r16(G_VOICE_PICKED.wrapping_add((i as u32) << 1)) as i16 as i32) == voice {
            return 1;
        }
    }
    0
}

/// `SndVoice_Alloc` 0x2d4ae8
pub fn snd_voice_alloc<M: SndMem, C: FxCall<M>>(
    mem: &mut M,
    cb: &mut C,
    nch: i32,
    prio: u8,
    out_handle: u32,
    start: i32,
    end: i32,
) -> i32 {
    for i in 0..nch {
        mem.w16(G_VOICE_PICKED.wrapping_add((i as u32) << 1), 0xffff);
    }
    let next_seq = mem.r32(G_VOICE_SEQ).wrapping_add(0x100);
    mem.w32(G_VOICE_SEQ, if (next_seq as i32) < 0 { 0 } else { next_seq });

    let mut picked = 0i32;
    for _ in 0..nch {
        let mut best_tick = u32::MAX;
        let mut best_v = -1i32;
        for v in start..end {
            let voices = mem.r32(G_SND.wrapping_add(0x240));
            let vrec = voices.wrapping_add((v as u32).wrapping_mul(VOICE_REC_STRIDE));
            if (mem.r8(vrec.wrapping_add(0x65)) as i8) != 0 {
                continue;
            }
            if snd_voice_is_picked(mem, v, picked) != 0 {
                continue;
            }
            let t = mem.r32(vrec.wrapping_add(0x2c));
            if t < best_tick {
                best_tick = t;
                best_v = v;
            }
        }
        if best_v >= 0 {
            mem.w16(
                G_VOICE_PICKED.wrapping_add((picked as u32) << 1),
                best_v as u16,
            );
            picked += 1;
        }
    }

    if picked < nch {
        let mut iter = picked;
        while iter < nch {
            let mut best_tick = u32::MAX;
            let mut best_prio = 0x66i32;
            let mut best_v = -1i32;
            for v in start..end {
                if snd_voice_is_picked(mem, v, picked) != 0 {
                    continue;
                }
                let voices = mem.r32(G_SND.wrapping_add(0x240));
                let vrec = voices.wrapping_add((v as u32).wrapping_mul(VOICE_REC_STRIDE));
                let vp = mem.r8(vrec.wrapping_add(0x4c)) as i32;
                if vp > 100 {
                    continue;
                }
                if vp < best_prio {
                    best_prio = vp;
                    best_tick = mem.r32(vrec.wrapping_add(0x2c));
                    best_v = v;
                } else if vp == best_prio {
                    let t = mem.r32(vrec.wrapping_add(0x2c));
                    if t < best_tick {
                        best_tick = t;
                        best_v = v;
                    }
                }
            }
            if best_v >= 0 {
                mem.w16(
                    G_VOICE_PICKED.wrapping_add((picked as u32) << 1),
                    best_v as u16,
                );
                picked += 1;
                if picked >= nch {
                    break;
                }
            }
            iter += 1;
        }
    }

    if picked != nch {
        return -9;
    }

    // Bubble-sort picked[0..picked] ascending
    loop {
        let mut sorted = true;
        for i in 0..(picked - 1) {
            let a_addr = G_VOICE_PICKED.wrapping_add((i as u32) << 1);
            let b_addr = G_VOICE_PICKED.wrapping_add(((i + 1) as u32) << 1);
            let a = mem.r16(a_addr) as i16;
            let b = mem.r16(b_addr) as i16;
            if b < a {
                mem.w16(a_addr, b as u16);
                mem.w16(b_addr, a as u16);
                sorted = false;
            }
        }
        if sorted {
            break;
        }
    }

    let first = mem.r16(G_VOICE_PICKED) as i16 as i32;
    let handle = mem.r32(G_VOICE_SEQ) | (first as u32);
    mem.w32(out_handle, handle);

    for i in 0..picked {
        let v = mem.r16(G_VOICE_PICKED.wrapping_add((i as u32) << 1)) as i16 as i32;
        let voices = mem.r32(G_SND.wrapping_add(0x240));
        let vrec = voices.wrapping_add((v as u32).wrapping_mul(VOICE_REC_STRIDE));
        if (mem.r8(vrec.wrapping_add(0x65)) as i8) != 0 {
            let mut h = mem.r32(vrec) as i32;
            if h < 0 {
                let parent = mem.r16(vrec.wrapping_add(0x28)) as i16 as i32;
                h = mem.r32(voices.wrapping_add((parent as u32).wrapping_mul(VOICE_REC_STRIDE)))
                    as i32;
            }
            cb.call(mem, FN_SNDHANDLE_STOP, h as u32, 0, 0, 0);
        }
        mem.w8(vrec.wrapping_add(0x65), 1);
        let tick = mem.r32(G_SND.wrapping_add(0x1e4));
        mem.w32(vrec.wrapping_add(0x2c), tick);
        mem.w8(vrec.wrapping_add(0x4c), prio);
    }

    let v0 = mem.r16(G_VOICE_PICKED) as i16 as i32;
    let voices = mem.r32(G_SND.wrapping_add(0x240));
    let v0_rec = voices.wrapping_add((v0 as u32).wrapping_mul(VOICE_REC_STRIDE));
    let final_h = mem.r32(out_handle);
    mem.w32(v0_rec, final_h);
    mem.w16(v0_rec.wrapping_add(4), v0 as u16);
    mem.w16(v0_rec.wrapping_add(0x28), 0xffff);

    for i in 1..picked {
        let vk = mem.r16(G_VOICE_PICKED.wrapping_add((i as u32) << 1)) as i16 as i32;
        let voices_now = mem.r32(G_SND.wrapping_add(0x240));
        let v0_now = voices_now.wrapping_add((v0 as u32).wrapping_mul(VOICE_REC_STRIDE));
        mem.w16(v0_now.wrapping_add(4 + ((i as u32) << 1)), vk as u16);
        let vk_rec = voices_now.wrapping_add((vk as u32).wrapping_mul(VOICE_REC_STRIDE));
        mem.w32(vk_rec, u32::MAX);
        mem.w16(vk_rec.wrapping_add(0x28), v0 as u16);
    }

    first
}

/// `SndVoice_Release` 0x2d4f58
pub fn snd_voice_release<M: SndMem>(mem: &mut M, voice_idx: i32) {
    let voices = mem.r32(G_SND.wrapping_add(0x240));
    let vrec = voices.wrapping_add((voice_idx as u32).wrapping_mul(VOICE_REC_STRIDE));
    let grp = mem.r8(vrec.wrapping_add(0x2a));
    if grp == 0 {
        mem.w8(vrec.wrapping_add(0x65), 0);
        mem.w8(vrec.wrapping_add(0x2a), 0);
        mem.w8(vrec.wrapping_add(0x26), 0);
        let tick = mem.r32(G_SND.wrapping_add(0x1e4));
        mem.w32(vrec.wrapping_add(0x2c), tick);
        return;
    }

    let total = mem.r16(G_SND.wrapping_add(0x1e0)) as i16 as i32;
    let mut alive = 0i32;
    let mut leader = -1i32;
    for i in 0..total {
        let vi = voices.wrapping_add((i as u32).wrapping_mul(VOICE_REC_STRIDE));
        if mem.r8(vi.wrapping_add(0x2a)) == grp
            && (mem.r32(vi) as i32) >= 0
            && (mem.r8(vi.wrapping_add(0x65)) as i8) != 0
        {
            alive += 1;
            if mem.r8(vi.wrapping_add(0x26)) != 0 {
                leader = i;
            }
        }
    }

    if alive == 1 {
        mem.w8(vrec.wrapping_add(0x65), 0);
        mem.w8(vrec.wrapping_add(0x2a), 0);
        mem.w8(vrec.wrapping_add(0x26), 0);
        let tick = mem.r32(G_SND.wrapping_add(0x1e4));
        mem.w32(vrec.wrapping_add(0x2c), tick);
        return;
    }

    let lrec = voices.wrapping_add((leader as u32).wrapping_mul(VOICE_REC_STRIDE));
    let lstate = mem.r8(lrec.wrapping_add(0x65)) as i8;
    if lstate == 2 && voice_idx != leader && alive == 2 {
        let tick = mem.r32(G_SND.wrapping_add(0x1e4));
        mem.w8(vrec.wrapping_add(0x65), 0);
        mem.w8(vrec.wrapping_add(0x2a), 0);
        mem.w8(vrec.wrapping_add(0x26), 0);
        mem.w32(vrec.wrapping_add(0x2c), tick);
        mem.w8(lrec.wrapping_add(0x65), 0);
        mem.w8(lrec.wrapping_add(0x2a), 0);
        mem.w8(lrec.wrapping_add(0x26), 0);
        mem.w32(lrec.wrapping_add(0x2c), tick);
        return;
    }

    if lstate == 1 && voice_idx == leader {
        mem.w8(lrec.wrapping_add(0x65), 2);
        return;
    }

    mem.w8(vrec.wrapping_add(0x65), 0);
    mem.w8(vrec.wrapping_add(0x2a), 0);
    mem.w8(vrec.wrapping_add(0x26), 0);
    let tick = mem.r32(G_SND.wrapping_add(0x1e4));
    mem.w32(vrec.wrapping_add(0x2c), tick);
}

/// `SndVoice_CalcVolume` 0x2d5148
pub fn snd_voice_calc_volume<M: SndMem>(mem: &mut M, voice_idx: i32) {
    let voices = mem.r32(G_SND.wrapping_add(0x240));
    let vrec = voices.wrapping_add((voice_idx as u32).wrapping_mul(VOICE_REC_STRIDE));
    let master = mem.r8(G_SND.wrapping_add(0x1d9)) as i8 as i32;
    let base = mem.r8(vrec.wrapping_add(0x48)) as i8 as i32;
    let f1 = mem.r16(vrec.wrapping_add(0x3a)) as i16 as i32;
    let f2 = mem.r16(vrec.wrapping_add(0x42)) as i16 as i32;
    let mut v = base
        .wrapping_mul(f1)
        .wrapping_mul(f2)
        .wrapping_mul(master)
        / 0x001f_417fi32;
    mem.w8(vrec.wrapping_add(0x49), v as u8);

    let lfo_tbl = mem.r32(vrec.wrapping_add(0x74));
    if lfo_tbl != 0 {
        let phase = mem.r8(vrec.wrapping_add(0x63)) as u32;
        let lfo = mem.r8(lfo_tbl.wrapping_add(phase)) as i8 as i32;
        v = ((v as i8 as i32).wrapping_mul(lfo)) / 0x7f;
        mem.w8(vrec.wrapping_add(0x49), v as u8);
    }

    let curve = mem.r32(vrec.wrapping_add(0x6c));
    if curve != 0 {
        let idx = mem.r8(vrec.wrapping_add(0x49)) as i8 as i32 as u32;
        let mapped = mem.r8(curve.wrapping_add(idx));
        mem.w8(vrec.wrapping_add(0x49), mapped);
    }
}

fn snd_voice_next_in_group_val<M: SndMem>(mem: &M, voice_idx: i32, cur: &mut i32) -> i32 {
    let voices = mem.r32(G_SND.wrapping_add(0x240));
    let vrec = voices.wrapping_add((voice_idx as u32).wrapping_mul(VOICE_REC_STRIDE));
    let grp = mem.r8(vrec.wrapping_add(0x2a));
    if grp == 0 {
        if *cur >= 0 {
            return 0;
        }
        *cur = voice_idx;
        return 1;
    }

    *cur = cur.wrapping_add(1);
    let total = mem.r16(G_SND.wrapping_add(0x1e0)) as i16 as i32;
    while *cur < total {
        let vi = voices.wrapping_add((*cur as u32).wrapping_mul(VOICE_REC_STRIDE));
        if mem.r8(vi.wrapping_add(0x2a)) == grp
            && (mem.r8(vi.wrapping_add(0x65)) as i8) == 1
            && (mem.r32(vi) as i32) >= 0
        {
            return 1;
        }
        *cur = cur.wrapping_add(1);
    }
    0
}

/// `SndVoice_NextInGroup` 0x2d5350
pub fn snd_voice_next_in_group<M: SndMem>(mem: &mut M, voice_idx: i32, p_cur: u32) -> i32 {
    let mut cur = mem.r32(p_cur) as i32;
    let rc = snd_voice_next_in_group_val(mem, voice_idx, &mut cur);
    mem.w32(p_cur, cur as u32);
    rc
}

/// `SndVoice_NextGroupId` 0x2d5960
pub fn snd_voice_next_group_id<M: SndMem>(mem: &mut M) -> u8 {
    loop {
        let mut g = mem.r8(G_VOICE_GROUP_SEQ).wrapping_add(1);
        mem.w8(G_VOICE_GROUP_SEQ, g);
        if g == 0 {
            g = 1;
            mem.w8(G_VOICE_GROUP_SEQ, 1);
        }
        let total = mem.r16(G_SND.wrapping_add(0x1e0)) as i16 as i32;
        let voices = mem.r32(G_SND.wrapping_add(0x240));
        let mut clash = false;
        for i in 0..total {
            let vi = voices.wrapping_add((i as u32).wrapping_mul(VOICE_REC_STRIDE));
            if (mem.r8(vi.wrapping_add(0x65)) as i8) != 0 && mem.r8(vi.wrapping_add(0x2a)) == g {
                clash = true;
                break;
            }
        }
        if !clash {
            return mem.r8(G_VOICE_GROUP_SEQ);
        }
    }
}

/// `SndVoice_PlayLayer` 0x2d59d8
#[allow(clippy::too_many_arguments)]
pub fn snd_voice_play_layer<M: SndMem, C: AllocCall<M>>(
    mem: &mut M,
    cb: &mut C,
    bank_idx: i32,
    snd_idx: i32,
    sample_base: u32,
    params: u32,
    layer: u32,
    key: i32,
    vel: i32,
    detune: i32,
) -> i32 {
    let p_vol = mem.r8(params) as i8 as i32;
    let p_bend_r = mem.r8(params.wrapping_add(1)) as i8 as i32;
    let p_fx = mem.r8(params.wrapping_add(2)) as i8 as i32;

    let scratch = cb.alloc_scratch();
    let p_start = scratch.wrapping_add(0x98);
    let p_end = scratch.wrapping_add(0x9c);
    let p_handle = scratch.wrapping_add(0xa0);
    let p_mask_idx = scratch.wrapping_add(0xa4);

    mem.w32(p_handle, (-9i32) as u32);
    mem.w32(p_mask_idx, 0);

    loop {
        let mask = snd_speaker_next_mask(mem, p_mask_idx, layer);
        if mask == 0 {
            return mem.r32(p_handle) as i32;
        }
        snd_get_voice_range(mem, mask, p_start, p_end);
        let start = mem.r32(p_start) as i32;
        let end = mem.r32(p_end) as i32;
        let nch = mem.r8(layer.wrapping_add(3)) as i8 as i32;
        let prio = mem.r8(layer.wrapping_add(0x0c));
        let vidx = snd_voice_alloc(mem, cb, nch, prio, p_handle, start, end);
        if vidx < 0 {
            continue;
        }

        let voices = mem.r32(G_SND.wrapping_add(0x240));
        let vrec = voices.wrapping_add((vidx as u32).wrapping_mul(VOICE_REC_STRIDE));

        let mut pan_midi = mem.r8(layer.wrapping_add(0x11)) as i8 as i32;
        let pan_rand = mem.r8(layer.wrapping_add(0x12)) as i8 as i32;
        if pan_rand != 0 {
            let r = cb.call(mem, FN_SND_RAND_RANGE, pan_rand as u32, 0, 0, 0);
            pan_midi = pan_midi.wrapping_add(r).clamp(0, 0x7f);
        }
        let pan16 = cb.call(mem, FN_SND_MIDI_PAN_TO_PAN, pan_midi as u32, 0, 0, 0) as u16;
        mem.w16(vrec.wrapping_add(0x4a), pan16);

        let mut cents = (mem.r16(layer.wrapping_add(4)) as i32)
            .wrapping_sub(((mem.r8(layer.wrapping_add(0x0d)) as i8 as i32).wrapping_sub(key)).wrapping_mul(100));
        if detune != 0 {
            cents = cents.wrapping_add(detune);
        }
        mem.w16(vrec.wrapping_add(0x80), cents as u16);
        let pitch_rand = mem.r16(layer.wrapping_add(6)) as i16 as i32;
        if pitch_rand != 0 {
            let r = cb.call(mem, FN_SND_RAND_RANGE, pitch_rand as u32, 0, 0, 0);
            let cur = mem.r16(vrec.wrapping_add(0x80)) as u32;
            mem.w16(vrec.wrapping_add(0x80), cur.wrapping_add(r as u32) as u16);
        }

        mem.w32(vrec.wrapping_add(0x6c), mem.r32(layer.wrapping_add(0x20)));
        mem.w32(vrec.wrapping_add(0x38), (p_vol << 16) as u32);
        mem.w32(vrec.wrapping_add(0x70), mem.r32(layer.wrapping_add(0x24)));
        mem.w32(vrec.wrapping_add(0x30), 0);

        let mut lvol = mem.r8(layer.wrapping_add(0x14)) as i8 as i32;
        let lvol_rand = mem.r8(layer.wrapping_add(0x15)) as i8 as i32;
        if lvol_rand != 0 {
            let r = cb.call(mem, FN_SND_RAND_RANGE, lvol_rand as u32, 0, 0, 0);
            lvol = lvol.wrapping_add(r);
        }
        lvol = lvol.clamp(0, 0x7f);
        mem.w8(vrec.wrapping_add(0x48), ((lvol.wrapping_mul(vel)) / 0x7f) as u8);

        mem.w8(vrec.wrapping_add(0x2b), p_bend_r as u8);
        mem.w16(
            vrec.wrapping_add(0x7e),
            ((mem.r8(layer.wrapping_add(0x10)) as i8 as i32).wrapping_mul(100)) as u16,
        );

        let env_ptr = mem.r32(layer.wrapping_add(0x28));
        mem.w32(vrec.wrapping_add(0x68), env_ptr);
        mem.w8(vrec.wrapping_add(0x4e), 0);
        let env_start = ((mem.r8(layer.wrapping_add(0x1a)) as i8 as i32) << 16) as u32;
        mem.w32(vrec.wrapping_add(0x40), env_start);
        mem.w8(vrec.wrapping_add(0x4d), mem.r8(layer.wrapping_add(0x0f)));
        mem.w8(vrec.wrapping_add(0x4f), mem.r8(layer.wrapping_add(0x0e)));

        let mut env_dur = mem.r32(env_ptr) as i32;
        if env_dur < 0 {
            env_dur = 0x7fff_ffff;
        }
        mem.w32(vrec.wrapping_add(0x44), env_dur as u32);
        let env_target = (mem.r32(env_ptr.wrapping_add(4)) as i32) << 16;
        let env_step = env_target.wrapping_sub(env_start as i32) / env_dur;
        mem.w32(vrec.wrapping_add(0x3c), env_step as u32);

        mem.w32(vrec.wrapping_add(0x74), mem.r32(layer.wrapping_add(0x2c)));
        mem.w32(vrec.wrapping_add(0x78), mem.r32(layer.wrapping_add(0x30)));
        mem.w8(vrec.wrapping_add(0x61), mem.r8(layer.wrapping_add(0x1b)));
        mem.w8(vrec.wrapping_add(0x62), mem.r8(layer.wrapping_add(0x1d)));
        mem.w16(vrec.wrapping_add(0x7c), mem.r16(layer.wrapping_add(0x54)));

        if (mem.r8(layer.wrapping_add(0x1c)) as i8) == 0 {
            mem.w8(vrec.wrapping_add(0x63), 0);
        } else {
            let rv = cb.call(mem, FN_SND_RAND, 0, 0, 0, 0) as u32;
            let div = mem.r8(layer.wrapping_add(0x1c)) as i8 as i32 as u32;
            mem.w8(vrec.wrapping_add(0x63), (rv % div) as u8);
        }

        if mem.r8(layer.wrapping_add(0x1e)) == 0 {
            mem.w8(vrec.wrapping_add(0x64), 0);
        } else {
            let rv = cb.call(mem, FN_SND_RAND, 0, 0, 0, 0) as u32;
            let div = mem.r8(layer.wrapping_add(0x1d)) as u32;
            mem.w8(vrec.wrapping_add(0x64), (rv % div) as u8);
        }

        mem.w16(vrec.wrapping_add(0x66), mem.r16(params.wrapping_add(0x0e)));
        mem.w16(vrec.wrapping_add(0x82), 0);
        mem.w16(vrec.wrapping_add(0x84), mem.r16(params.wrapping_add(0x0c)));
        cb.call(mem, FN_SNDVOICE_CALC_PITCH_MULT, vidx as u32, 0, 0, 0);

        mem.w8(vrec.wrapping_add(0x5d), p_fx as u8);
        mem.w8(vrec.wrapping_add(0x5c), mem.r8(layer.wrapping_add(0x16)));
        snd_voice_calc_fx_send(mem, 0, vidx);
        snd_voice_calc_volume(mem, vidx);

        mem.w16(vrec.wrapping_add(0x12), bank_idx as u16);
        mem.w16(vrec.wrapping_add(0x10), snd_idx as u16);
        let pan_sum = mem
            .r16(vrec.wrapping_add(0x4a))
            .wrapping_add(mem.r16(params.wrapping_add(8)));
        mem.w16(vrec.wrapping_add(0x1c), pan_sum);
        mem.w16(vrec.wrapping_add(0x1e), mem.r16(params.wrapping_add(0x0a)));
        mem.w32(vrec.wrapping_add(0x18), mem.r32(layer.wrapping_add(0x60)));
        mem.w32(vrec.wrapping_add(0x14), mem.r32(layer.wrapping_add(0x58)));
        mem.w16(vrec.wrapping_add(0x20), mem.r16(layer.wrapping_add(0x56)));
        mem.w8(vrec.wrapping_add(0x22), mem.r8(layer.wrapping_add(0x13)));
        mem.w16(vrec.wrapping_add(0x24), mask as u16);
        let nch_b = mem.r8(layer.wrapping_add(3));
        mem.w8(vrec.wrapping_add(0x23), nch_b);

        for c in 0..(nch_b as i8 as i32) {
            let v = mem.r16(layer.wrapping_add(0x80 + ((c as u32) << 1)));
            mem.w16(vrec.wrapping_add(0x50 + ((c as u32) << 1)), v);
        }

        let fx_a = mem.r16(params.wrapping_add(0x0e)) as i32;
        let distort = mem.r16(params.wrapping_add(0x12)) as i32;
        let lp_hz = mem.r16(params.wrapping_add(0x14)) as i32;
        let fir_hz = mem.r16(params.wrapping_add(0x16)) as i32;
        let rc = snd_voice_start(
            mem,
            cb,
            layer,
            sample_base,
            vidx,
            fx_a,
            distort,
            lp_hz,
            fir_hz,
        );
        if rc >= 0 {
            return mem.r32(p_handle) as i32;
        }

        let nch_rel = mem.r8(layer.wrapping_add(3)) as i8 as i32;
        for c in 0..nch_rel {
            let voices_now = mem.r32(G_SND.wrapping_add(0x240));
            let vrec_now = voices_now.wrapping_add((vidx as u32).wrapping_mul(VOICE_REC_STRIDE));
            let hw = mem.r16(vrec_now.wrapping_add(4 + ((c as u32) << 1))) as i16 as i32;
            snd_voice_release(mem, hw);
        }
        mem.w32(p_handle, (-9i32) as u32);
    }
}

/// `SndSound_PlayLayers` 0x2d5e18
pub fn snd_sound_play_layers<M: SndMem, C: AllocCall<M>>(
    mem: &mut M,
    cb: &mut C,
    mut sample_base: u32,
    bank_snd: u32,
    bank_idx: i32,
    snd_idx: i32,
    params: u32,
) -> i32 {
    if bank_snd == 0 {
        return -8;
    }
    if sample_base == 0 {
        sample_base = bank_snd;
    }
    let key = mem.r8(params.wrapping_add(3)) as i8 as i32;
    let vel = mem.r8(params.wrapping_add(4)) as i8 as i32;
    let grp_id = snd_voice_next_group_id(mem);

    let scratch = cb.alloc_scratch();
    let layer_buf = scratch;
    let pt_cur = scratch.wrapping_add(0x90);
    mem.w32(pt_cur, bank_snd.wrapping_add(4));

    let mut handles = Vec::new();
    let mut last_res = -9i32;
    let mut did_detune = false;
    let mut detune = 0i32;

    loop {
        let more = cb.call(mem, FN_SND_PARSE_PT_LAYER, pt_cur, layer_buf as i32, 0, 0);
        if !did_detune {
            let dr = mem.r16(layer_buf) as i16 as i32;
            if dr != 0 {
                detune = cb.call(mem, FN_SND_RAND_RANGE, dr as u32, 0, 0, 0);
            }
            did_detune = true;
        }
        let vel_lo = mem.r8(layer_buf.wrapping_add(8)) as i8 as i32;
        let vel_hi = mem.r8(layer_buf.wrapping_add(9)) as i8 as i32;
        let key_lo = mem.r8(layer_buf.wrapping_add(10)) as i8 as i32;
        let key_hi = mem.r8(layer_buf.wrapping_add(11)) as i8 as i32;
        if vel >= vel_lo && vel <= vel_hi && key >= key_lo && key <= key_hi {
            last_res = snd_voice_play_layer(
                mem,
                cb,
                bank_idx,
                snd_idx,
                sample_base,
                params,
                layer_buf,
                key,
                vel,
                detune,
            );
            if last_res < 0 {
                for &h in &handles {
                    cb.call(mem, FN_SNDHANDLE_STOP, h as u32, 0, 0, 0);
                }
                return last_res;
            }
            handles.push(last_res);
            cb.call(mem, FN_SNDLAYER_RUN_CALLBACKS, layer_buf, 1, 0, 0);
        }
        if more == 0 {
            break;
        }
    }

    let mut alive = Vec::new();
    for &h in &handles {
        if cb.call(mem, FN_SNDHANDLE_IS_DEAD, h as u32, 0, 0, 0) == 0 {
            alive.push(h);
        }
    }

    if alive.is_empty() {
        return last_res;
    }

    if alive.len() == 1 {
        let v = cb.call(mem, FN_SNDVOICE_VALIDATE, alive[0] as u32, 0, 0, 0);
        if v >= 0 {
            let voices = mem.r32(G_SND.wrapping_add(0x240));
            let vrec = voices.wrapping_add((v as u32).wrapping_mul(VOICE_REC_STRIDE));
            mem.w8(vrec.wrapping_add(0x26), 0);
            mem.w8(vrec.wrapping_add(0x2a), 0);
        }
        return last_res;
    }

    let mut last_vrec = 0u32;
    for &h in &alive {
        let v = cb.call(mem, FN_SNDVOICE_VALIDATE, h as u32, 0, 0, 0);
        if v >= 0 {
            let voices = mem.r32(G_SND.wrapping_add(0x240));
            let vrec = voices.wrapping_add((v as u32).wrapping_mul(VOICE_REC_STRIDE));
            mem.w8(vrec.wrapping_add(0x26), 0);
            mem.w8(vrec.wrapping_add(0x2a), grp_id);
            last_vrec = vrec;
        }
    }
    mem.w8(last_vrec.wrapping_add(0x26), 1);
    last_res
}

/// `Snd_PanCurve` 0x2d65f0
pub fn snd_pan_curve(x: i32) -> i32 {
    x.wrapping_add(x.wrapping_sub(x.wrapping_mul(x) / 0x7f))
}

/// `SND_BuildPanTable` 0x2d6618
pub fn snd_build_pan_table<M: SndMem>(mem: &mut M) {
    for idx in 0..256i32 {
        let ch_mode = mem.r8(G_SND.wrapping_add(0x3b)) as i32;
        let row = G_PAN_CURVE_TABLE.wrapping_add((idx.wrapping_mul(6)) as u32);
        if ch_mode == 1 {
            mem.w8(row, 0x7f);
            continue;
        }
        for k in 0..ch_mode {
            mem.w8(row.wrapping_add(k as u32), 0);
        }
        let ang = idx << 8;
        let ch_now = mem.r8(G_SND.wrapping_add(0x3b)) as i32;
        let spk_base = G_SND.wrapping_add(0x54).wrapping_add((ch_now.wrapping_mul(0x0c)) as u32);
        let first_ang = mem.r16(spk_base) as i32;
        let last_ang = mem.r16(spk_base.wrapping_add(((ch_now - 1) << 1) as u32)) as i32;

        if ang <= first_ang {
            let d1 = first_ang.wrapping_sub(ang);
            let d2 = ang.wrapping_add(0x10000).wrapping_sub(last_ang);
            let sum = d1.wrapping_add(d2);
            let c0 = snd_pan_curve(d2.wrapping_mul(0x7f) / sum);
            mem.w8(row, c0 as u8);
            let cl = snd_pan_curve(d1.wrapping_mul(0x7f) / sum);
            mem.w8(row.wrapping_add((ch_now - 1) as u32), cl as u8);
        } else if ang >= last_ang {
            let d2 = ang.wrapping_sub(last_ang);
            let d1 = first_ang.wrapping_add(0x10000).wrapping_sub(ang);
            let sum = d1.wrapping_add(d2);
            let c0 = snd_pan_curve(d2.wrapping_mul(0x7f) / sum);
            mem.w8(row, c0 as u8);
            let cl = snd_pan_curve(d1.wrapping_mul(0x7f) / sum);
            mem.w8(row.wrapping_add((ch_now - 1) as u32), cl as u8);
        } else {
            for k in 0..ch_now {
                let a0 = mem.r16(spk_base.wrapping_add((k << 1) as u32)) as i32;
                if ang < a0 {
                    continue;
                }
                let a1 = mem.r16(spk_base.wrapping_add(((k + 1) << 1) as u32)) as i32;
                if ang > a1 {
                    continue;
                }
                let d0 = ang.wrapping_sub(a0);
                let d1 = a1.wrapping_sub(ang);
                let sum = d0.wrapping_add(d1);
                let c0 = snd_pan_curve(d1.wrapping_mul(0x7f) / sum);
                mem.w8(row.wrapping_add(k as u32), c0 as u8);
                let c1 = snd_pan_curve(d0.wrapping_mul(0x7f) / sum);
                mem.w8(row.wrapping_add((k + 1) as u32), c1 as u8);
            }
        }
    }
}

/// `SND_GetPanLevels` 0x2d68a8
pub fn snd_get_pan_levels<M: SndMem>(mem: &mut M, angle: u32, dst: u32) {
    let idx = ((angle & 0xffff) >> 8) as i32;
    let ch_mode = mem.r8(G_SND.wrapping_add(0x3b)) as i32;
    let row = G_PAN_CURVE_TABLE.wrapping_add((idx.wrapping_mul(6)) as u32);
    for k in 0..ch_mode {
        let b = mem.r8(row.wrapping_add(k as u32)) as i8 as i32;
        mem.w16(dst.wrapping_add((k << 1) as u32), (b.wrapping_mul(0x102)) as u16);
    }
}

/// The two levels a one-channel voice panned to `angle` (0x10000 to a turn) gets with the library's default stereo
/// speakers: `SND_SetDefaultConfig` 0x2dad58 (speaker mode 2, the speakers at 0x4000 and 0xc000), `SND_BuildPanTable`
/// 0x2d6618, then `SndVoice_UpdatePan` 0x2dd560's one-channel case: `SND_GetPanLevels` 0x2d68a8 of the voice's
/// angle (+0x1c, `SndHandle_SetPan` 0x2d3480's program pan + angle). Channel 0 first (the speaker at 0x4000), each
/// the table's byte × 0x102 (0x7f · 0x102 at most; 95 · 0x102 for both at angle 0).
pub fn stereo_pan_levels(angle: u32) -> [i16; 2] {
    static TABLE: std::sync::OnceLock<Vec<[i16; 2]>> = std::sync::OnceLock::new();
    let t = TABLE.get_or_init(|| {
        struct Flat(std::collections::HashMap<u32, u8>);
        impl SndMem for Flat {
            fn r8(&self, a: u32) -> u8 { self.0.get(&a).copied().unwrap_or(0) }
            fn w8(&mut self, a: u32, v: u8) { self.0.insert(a, v); }
        }
        let mut m = Flat(Default::default());
        crate::libsnd_iop::snd_set_default_config(&mut m);
        snd_build_pan_table(&mut m);
        const DST: u32 = 0x0010_0000;
        (0..256u32)
            .map(|i| {
                snd_get_pan_levels(&mut m, i << 8, DST);
                [m.r16(DST) as i16, m.r16(DST + 2) as i16]
            })
            .collect()
    });
    t[((angle & 0xffff) >> 8) as usize]
}

#[cfg(test)]
mod pan_tests {
    use super::*;

    #[test]
    fn stereo_pan_levels_follow_the_two_speakers() {
        // ahead: both from the curve of half way (63 → 95)
        assert_eq!(stereo_pan_levels(0), [95 * 0x102, 95 * 0x102]);
        // on a speaker: all of it there
        assert_eq!(stereo_pan_levels(0x4000), [0x7f * 0x102, 0]);
        assert_eq!(stereo_pan_levels(0xc000), [0, 0x7f * 0x102]);
        // only the high byte of the angle counts
        assert_eq!(stereo_pan_levels(0x40ff), stereo_pan_levels(0x4000));
        assert_eq!(snd_pan_curve(63), 95);
    }
}
