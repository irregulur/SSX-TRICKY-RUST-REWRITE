//! EA `lib-snd` `SndStreamVoice`, stream-task, math, bank, and FX-send helpers (`SLUS_203.26`, row G10z1):
//! - `Snd_MemCopy` `0x2decac`
//! - `SND_AddStreamTask` `0x2dedc0`, `SND_RemoveStreamTask` `0x2dede8`, `SND_RunStreamTasks` `0x2dee88`
//! - `SndSpeaker_NextMask` `0x2def00`
//! - `Math_UMul64` `0x2defe8`, `Math_UDiv64by32` `0x2df100`
//! - `SndBank_FindFreeSlot` `0x2df158`, `SndBank_GetSound` `0x2df198`, `SndVoice_HighestChannel` `0x2df1d8`
//! - `SndStreamVoice_CalcBaseSize` `0x2df238`, `SndStreamVoice_CalcMemSize` `0x2df248`,
//!   `SndStreamVoice_Create` `0x2df278`, `SndStreamVoice_Play` `0x2df3b0`,
//!   `SndStreamVoice_AddBlock` `0x2df6f8`, `SndStreamVoice_GetFreeBlocks` `0x2df840`,
//!   `SndStreamVoice_GetQueuedBytes` `0x2df878`, `SndStreamVoice_StopUnsupported` `0x2df8c0`,
//!   `SndStreamVoice_Stop` `0x2df8c8`, `SndStreamVoice_Destroy` `0x2df978`,
//!   `SndStreamVoice_GetBuffer` `0x2df9b8`, `SndStreamVoice_Consume` `0x2dfc08`
//! - `SndStream_FindRequest` `0x2dfc70`, `SndHandle_SetFxSend` `0x2dfcf0`,
//!   `SndPlayParams_SetDefaults` `0x2dfe78`, `SndVoice_CalcFxSend` `0x2dfef0`

use crate::libsnd_dsp::{FxCall, SndMem};
use crate::libsnd_softmix::{FN_SND_LOCK, FN_SND_MEM_FREE, FN_SND_UNLOCK};

/// Global `gSnd` state block (`0x0035_0fb8`).
pub const G_SND: u32 = 0x0035_0fb8;
/// Pointer array of active `SndStreamVoice` instances (`0x360000 - 0x73c8 = 0x0035_8c38`).
pub const G_STREAM_VOICES: u32 = 0x0035_8c38;
/// Max stream-voice slot count byte (`0x0035_0ff2` = `G_SND + 0x3a`).
pub const G_MAX_STREAM_VOICES: u32 = 0x0035_0ff2;

pub const FN_SND_STREAM_GET: u32 = 0x002d_1928;
pub const FN_SND_HANDLE_STOP: u32 = 0x002d_3260;
pub const FN_SND_VOICE_ALLOC: u32 = 0x002d_4ae8;
pub const FN_SND_VOICE_RELEASE: u32 = 0x002d_4f58;
pub const FN_SND_VOICE_VALIDATE: u32 = 0x002d_50f0;
pub const FN_SND_VOICE_CALC_VOLUME: u32 = 0x002d_5148;
pub const FN_SND_VOICE_CALC_PITCH: u32 = 0x002d_5288;
pub const FN_SND_VOICE_NEXT_IN_GROUP: u32 = 0x002d_5350;
pub const FN_SND_GET_VOICE_RANGE: u32 = 0x002d_ace0;
pub const FN_SND_VOICE_UPDATE_FX_SEND: u32 = 0x002d_c6f0;
pub const FN_SV_NO_EXTRA_MEM: u32 = 0x002e_52d0;
pub const FN_SV_NO_CREATE_HOOK: u32 = 0x002e_52d8;
pub const FN_SV_NO_DESTROY_HOOK: u32 = 0x002e_52e0;
pub const FN_SOFTVOICE_START_CHANNELS: u32 = 0x002e_52e8;

const VOICE_REC_STRIDE: u32 = 0x88;

/// `Snd_MemCopy` 0x2decac
pub fn snd_mem_copy<M: SndMem>(mem: &mut M, dst: u32, src: u32, len: i32) {
    if len <= 0 {
        return;
    }
    for i in 0..(len as u32) {
        let b = mem.r8(src.wrapping_add(i));
        mem.w8(dst.wrapping_add(i), b);
    }
}

/// `SND_AddStreamTask` 0x2dedc0
pub fn snd_add_stream_task<M: SndMem>(mem: &mut M, task_fn: u32) {
    let idx = mem.r8(G_SND.wrapping_add(0x1dd)) as i8 as i32;
    mem.w32(G_SND.wrapping_add(0x204).wrapping_add((idx << 2) as u32), task_fn);
    let next = mem.r8(G_SND.wrapping_add(0x1dd)).wrapping_add(1);
    mem.w8(G_SND.wrapping_add(0x1dd), next);
}

/// `SND_RemoveStreamTask` 0x2dede8
pub fn snd_remove_stream_task<M: SndMem>(mem: &mut M, task_fn: u32) {
    let count = mem.r8(G_SND.wrapping_add(0x1dd)) as i8 as i32;
    for i in 0..count {
        let slot = G_SND.wrapping_add(0x204).wrapping_add((i << 2) as u32);
        if mem.r32(slot) == task_fn {
            let new_cnt = mem.r8(G_SND.wrapping_add(0x1dd)).wrapping_sub(1);
            mem.w8(G_SND.wrapping_add(0x1dd), new_cnt);
            let mut j = i;
            while j < (mem.r8(G_SND.wrapping_add(0x1dd)) as i8 as i32) {
                let s = G_SND.wrapping_add(0x204).wrapping_add((j << 2) as u32);
                let nxt = mem.r32(s.wrapping_add(4));
                mem.w32(s, nxt);
                j += 1;
            }
            return;
        }
    }
}

/// `SND_RunStreamTasks` 0x2dee88
pub fn snd_run_stream_tasks<M: SndMem, C: FxCall<M>>(mem: &mut M, cb: &mut C) {
    if (mem.r8(G_SND.wrapping_add(0x1d8)) as i8) == 0 {
        return;
    }
    let mut i = 0i32;
    while i < (mem.r8(G_SND.wrapping_add(0x1dd)) as i8 as i32) {
        let f = mem.r32(G_SND.wrapping_add(0x204).wrapping_add((i << 2) as u32));
        i += 1;
        cb.call(mem, f, 0, 0, 0, 0);
    }
}

/// `SndSpeaker_NextMask` 0x2def00
pub fn snd_speaker_next_mask<M: SndMem>(mem: &mut M, idx_ptr: u32, req: u32) -> u32 {
    let mut idx = mem.r32(idx_ptr) as i32;
    let num = mem.r8(G_SND.wrapping_add(0x3f)) as i32;
    while idx < num {
        let req_mask = mem.r16(req.wrapping_add(0x18)) as u32;
        let spk_mask = mem.r16(G_SND.wrapping_add(0x40).wrapping_add((idx << 1) as u32)) as u32;
        let low_spk = spk_mask & 0x71c;
        let mut mask;
        if (req_mask & 0x71c) != 0 {
            mask = req_mask & low_spk;
            if mask == 0 {
                idx = (mem.r32(idx_ptr) as i32).wrapping_add(1);
                mem.w32(idx_ptr, idx as u32);
                continue;
            }
        } else {
            mask = low_spk;
        }

        let cur_idx = mem.r32(idx_ptr) as i32;
        let spk_hi =
            (mem.r16(G_SND.wrapping_add(0x40).wrapping_add((cur_idx << 1) as u32)) as u32) & 0xe0;
        if (req_mask & 0xe0) != 0 {
            let hi = (mem.r16(req.wrapping_add(0x18)) as u32) & spk_hi;
            if hi == 0 {
                idx = cur_idx.wrapping_add(1);
                mem.w32(idx_ptr, idx as u32);
                continue;
            }
            mask |= hi;
        } else {
            mask |= spk_hi;
        }

        if (mem.r8(req.wrapping_add(3)) as i8) != 1 && (mask & 0x80) != 0 {
            idx = cur_idx.wrapping_add(1);
            mem.w32(idx_ptr, idx as u32);
            continue;
        }
        if mask != 0 {
            mem.w32(idx_ptr, cur_idx.wrapping_add(1) as u32);
            return mask;
        }
        idx = cur_idx.wrapping_add(1);
        mem.w32(idx_ptr, idx as u32);
    }
    0
}

/// `Math_UMul64` 0x2defe8
pub fn math_umul64(a: u32, b: u32) -> u64 {
    (a as u64).wrapping_mul(b as u64)
}

/// `Math_UDiv64by32` 0x2df100
pub fn math_udiv64by32(num: u64, den: u32) -> u32 {
    let mut lo = num as u32;
    let mut hi = (num >> 32) as u32;
    let mut q = 0u32;
    for _ in 0..32 {
        let bit = lo >> 31;
        hi = (hi << 1).wrapping_add(bit);
        q <<= 1;
        lo <<= 1;
        if hi >= den {
            hi = hi.wrapping_sub(den);
            q = q.wrapping_add(1);
        }
    }
    q
}

/// `SndBank_FindFreeSlot` 0x2df158
pub fn snd_bank_find_free_slot<M: SndMem>(mem: &M) -> i32 {
    let max_banks = mem.r16(G_SND.wrapping_add(0x24)) as i32;
    let table = mem.r32(G_SND.wrapping_add(0x244));
    for i in 0..max_banks {
        if mem.r32(table.wrapping_add((i as u32).wrapping_mul(0x10))) == 0 {
            return i;
        }
    }
    -9
}

/// `SndBank_GetSound` 0x2df198
pub fn snd_bank_get_sound<M: SndMem>(mem: &M, bank: u32, idx: i32) -> u32 {
    let count = mem.r16(bank.wrapping_add(6)) as i32;
    if idx >= count {
        return 0;
    }
    let entry_off = (idx << 2) as u32;
    let rel = mem.r32(bank.wrapping_add(entry_off).wrapping_add(0x14));
    if rel == 0 {
        return 0;
    }
    bank.wrapping_add(entry_off.wrapping_add(0x14)).wrapping_add(rel)
}

/// `SndVoice_HighestChannel` 0x2df1d8
pub fn snd_voice_highest_channel<M: SndMem>(mem: &M, voice_idx: i32, num_ch: i32) -> i32 {
    let mut best_val = -1i32;
    let mut best_idx = -1i32;
    if num_ch <= 0 {
        return best_idx;
    }
    let voices = mem.r32(G_SND.wrapping_add(0x240));
    let base = voices
        .wrapping_add((voice_idx as u32).wrapping_mul(VOICE_REC_STRIDE))
        .wrapping_add(4);
    for ch in 0..num_ch {
        let v = mem.r16(base.wrapping_add((ch << 1) as u32)) as i16 as i32;
        if v > best_val {
            best_val = v;
            best_idx = ch;
        }
    }
    best_idx
}

/// `SndStreamVoice_CalcBaseSize` 0x2df238
pub fn stream_voice_calc_base_size(max_blocks: i32) -> i32 {
    (max_blocks << 5).wrapping_add(0x7c)
}

/// `SndStreamVoice_CalcMemSize` 0x2df248
pub fn stream_voice_calc_mem_size<M: SndMem, C: FxCall<M>>(
    mem: &mut M,
    cb: &mut C,
    max_blocks: i32,
) -> i32 {
    let base = stream_voice_calc_base_size(max_blocks);
    let extra = cb.call(mem, FN_SV_NO_EXTRA_MEM, 0, 0, 0, 0);
    base.wrapping_add(extra)
}

/// `SndStreamVoice_Create` 0x2df278
#[allow(clippy::too_many_arguments)]
pub fn stream_voice_create<M: SndMem, C: FxCall<M>>(
    mem: &mut M,
    cb: &mut C,
    release_cb: u32,
    consume_cb: u32,
    user_ctx: u32,
    mem_ptr: u32,
    mem_size: u32,
) -> i32 {
    cb.call(mem, FN_SND_LOCK, 0, 0, 0, 0);
    let max_slots = mem.r8(G_MAX_STREAM_VOICES) as i32;
    let mut slot = 0i32;
    let mut found = false;
    while slot < max_slots {
        if mem.r32(G_STREAM_VOICES.wrapping_add((slot << 2) as u32)) == 0 {
            found = true;
            break;
        }
        slot += 1;
    }
    if !found {
        cb.call(mem, FN_SND_UNLOCK, 0, 0, 0, 0);
        return -9;
    }
    let hook = cb.call(mem, FN_SV_NO_CREATE_HOOK, slot as u32, mem_ptr as i32, 0, 0);
    if hook < 0 {
        cb.call(mem, FN_SND_UNLOCK, 0, 0, 0, 0);
        return -6;
    }
    let extra1 = cb.call(mem, FN_SV_NO_EXTRA_MEM, 0, 0, 0, 0) as u32;
    let sv = mem_ptr.wrapping_add(extra1);
    let extra2 = cb.call(mem, FN_SV_NO_EXTRA_MEM, 0, 0, 0, 0) as u32;
    let rem_sz = mem_size.wrapping_sub(extra2);
    let max_blocks = (rem_sz.wrapping_sub(0x7c)) >> 5;
    mem.w16(sv.wrapping_add(0x20), max_blocks as u16);
    mem.w32(sv.wrapping_add(0x30), mem_ptr);
    mem.w32(sv.wrapping_add(0x34), release_cb);
    mem.w32(sv.wrapping_add(0x38), consume_cb);
    mem.w32(sv.wrapping_add(0x3c), user_ctx);
    mem.w32(sv, u32::MAX);
    mem.w32(G_STREAM_VOICES.wrapping_add((slot << 2) as u32), sv);
    cb.call(mem, FN_SND_UNLOCK, 0, 0, 0, 0);
    slot
}

/// Callback dispatch extension for `SndStreamVoice_Play` (`SoftVoice_StartChannels` takes 8 args).
pub trait StreamPlayCall<M: SndMem>: FxCall<M> {
    #[allow(clippy::too_many_arguments)]
    fn start_channels(
        &mut self,
        mem: &mut M,
        slot: i32,
        voice_idx: i32,
        p0: u32,
        p1: u32,
        p2: u32,
        p3: u32,
        fmt: u32,
        ch_ptrs: u32,
    ) -> i32;
    fn voice_alloc(
        &mut self,
        mem: &mut M,
        num_ch: i32,
        prio: i32,
        out_handle: u32,
        lo_voice: u32,
        hi_voice: u32,
    ) -> i32;
}

/// `SndStreamVoice_Play` 0x2df3b0
///
/// `scratch` is a `0xac`-byte scratch region representing the stack locals (`req`, `lo`, `hi`, `handle`, `idx`).
#[allow(clippy::too_many_arguments)]
pub fn stream_voice_play<M: SndMem, C: StreamPlayCall<M>>(
    mem: &mut M,
    cb: &mut C,
    slot: i32,
    fmt: u32,
    params: u32,
    opts: u32,
    scratch: u32,
) -> i32 {
    let sv = mem.r32(G_STREAM_VOICES.wrapping_add((slot << 2) as u32));
    let num_ch = mem.r8(fmt.wrapping_add(2)) as i32;
    let req_mask = mem.r16(params.wrapping_add(8));
    mem.w8(scratch.wrapping_add(3), num_ch as u8);
    mem.w16(scratch.wrapping_add(0x18), req_mask);
    mem.w32(scratch.wrapping_add(0x9c), 0); // speaker search idx

    for i in 0u32..4 {
        let b = mem.r8(fmt.wrapping_add(i));
        mem.w8(sv.wrapping_add(0x40 + i), b);
    }
    mem.w32(sv.wrapping_add(4), 0);
    mem.w32(sv.wrapping_add(0x28), 0);
    mem.w32(sv.wrapping_add(0x2c), 0);
    mem.w16(sv.wrapping_add(0x26), 0);
    mem.w16(sv.wrapping_add(0x24), 0);
    mem.w8(sv.wrapping_add(0x23), 1);

    let sv_ch = mem.r8(sv.wrapping_add(0x42)) as i32;
    for ch in 0..sv_ch {
        mem.w16(sv.wrapping_add(0x14 + (ch as u32) * 2), 0);
        mem.w16(sv.wrapping_add(8 + (ch as u32) * 2), 0);
        let p = mem.r32(params.wrapping_add(0x18 + (ch as u32) * 4));
        mem.w32(sv.wrapping_add(0x44 + (ch as u32) * 4), p);
    }

    loop {
        let mask = snd_speaker_next_mask(mem, scratch.wrapping_add(0x9c), scratch);
        if mask == 0 {
            break;
        }
        cb.call(
            mem,
            FN_SND_GET_VOICE_RANGE,
            mask,
            scratch.wrapping_add(0x90) as i32,
            scratch.wrapping_add(0x94),
            0,
        );
        let lo = mem.r32(scratch.wrapping_add(0x90));
        let hi = mem.r32(scratch.wrapping_add(0x94));
        let v_idx = cb.voice_alloc(mem, num_ch, 0x65, scratch.wrapping_add(0x98), lo, hi);
        if v_idx < 0 {
            mem.w32(sv, (-9i32) as u32);
            continue;
        }
        let handle = mem.r32(scratch.wrapping_add(0x98));
        mem.w32(sv, handle);
        let highest = snd_voice_highest_channel(mem, v_idx, mem.r8(fmt.wrapping_add(2)) as i32);
        mem.w8(sv.wrapping_add(0x22), highest as u8);

        let voices = mem.r32(G_SND.wrapping_add(0x240));
        let vrec = voices.wrapping_add((v_idx as u32).wrapping_mul(VOICE_REC_STRIDE));
        mem.w16(vrec.wrapping_add(0x4a), 0);
        mem.w16(vrec.wrapping_add(0x12), 0xffff);
        mem.w16(vrec.wrapping_add(0x1c), mem.r16(opts.wrapping_add(8)));
        mem.w16(vrec.wrapping_add(0x80), mem.r16(params));
        mem.w32(vrec.wrapping_add(0x30), 0);
        mem.w16(vrec.wrapping_add(0x84), mem.r16(opts.wrapping_add(0x0c)));
        mem.w32(vrec.wrapping_add(0x44), 0x7fff_ffff);
        mem.w32(vrec.wrapping_add(0x40), 0x007f_0000);
        let vol_byte = mem.r8(opts) as i8 as i32;
        mem.w32(vrec.wrapping_add(0x38), (vol_byte << 16) as u32);
        mem.w32(vrec.wrapping_add(0x3c), 0);
        mem.w8(vrec.wrapping_add(0x48), mem.r8(params.wrapping_add(3)));
        mem.w8(vrec.wrapping_add(0x4d), 1);
        mem.w8(vrec.wrapping_add(0x2b), mem.r8(opts.wrapping_add(1)));
        mem.w8(vrec.wrapping_add(0x4e), 0);
        mem.w8(vrec.wrapping_add(0x4f), 0);
        mem.w8(vrec.wrapping_add(0x5c), mem.r8(params.wrapping_add(5)));
        mem.w8(vrec.wrapping_add(0x5d), mem.r8(opts.wrapping_add(2)));
        mem.w8(vrec.wrapping_add(0x2a), 0);
        let depth = (mem.r8(params.wrapping_add(6)) as i8 as i32).wrapping_mul(0x64);
        mem.w8(vrec.wrapping_add(0x26), 0);
        mem.w32(vrec.wrapping_add(0x68), 0);
        mem.w32(vrec.wrapping_add(0x6c), 0);
        mem.w16(vrec.wrapping_add(0x7e), depth as u16);
        mem.w32(vrec.wrapping_add(0x70), 0);
        mem.w32(vrec.wrapping_add(0x74), 0);
        mem.w32(vrec.wrapping_add(0x78), 0);

        let nch = mem.r8(fmt.wrapping_add(2)) as u32;
        for ch in 0..nch {
            let p = mem.r16(params.wrapping_add(0x0c + ch * 2));
            mem.w16(vrec.wrapping_add(0x50 + ch * 2), p);
        }
        mem.w16(vrec.wrapping_add(0x82), 0);
        cb.call(mem, FN_SND_VOICE_CALC_PITCH, v_idx as u32, 0, 0, 0);
        cb.call(mem, FN_SND_VOICE_CALC_VOLUME, v_idx as u32, 0, 0, 0);
        snd_voice_calc_fx_send(mem, 0, v_idx);

        mem.w32(vrec.wrapping_add(0x14), 0);
        mem.w32(vrec.wrapping_add(0x18), u32::MAX);
        mem.w16(vrec.wrapping_add(0x20), mem.r16(fmt));
        mem.w8(vrec.wrapping_add(0x22), mem.r8(fmt.wrapping_add(3)));
        mem.w16(vrec.wrapping_add(0x24), mask as u16);
        mem.w8(vrec.wrapping_add(0x23), mem.r8(fmt.wrapping_add(2)));

        let start_ret = cb.start_channels(
            mem,
            slot,
            v_idx,
            mem.r16(opts.wrapping_add(0x0e)) as u32,
            mem.r16(opts.wrapping_add(0x12)) as u32,
            mem.r16(opts.wrapping_add(0x14)) as u32,
            mem.r16(opts.wrapping_add(0x16)) as u32,
            fmt,
            params.wrapping_add(0x18),
        );
        if start_ret >= 0 {
            break;
        }
        for ch in 0..num_ch {
            let voices_now = mem.r32(G_SND.wrapping_add(0x240));
            let ch_v = mem.r16(
                voices_now
                    .wrapping_add((v_idx as u32).wrapping_mul(VOICE_REC_STRIDE))
                    .wrapping_add(4)
                    .wrapping_add((ch << 1) as u32),
            ) as i16 as i32;
            cb.call(mem, FN_SND_VOICE_RELEASE, ch_v as u32, 0, 0, 0);
        }
        mem.w32(sv, start_ret as u32);
    }

    mem.r32(sv) as i32
}

/// `SndStreamVoice_AddBlock` 0x2df6f8
pub fn stream_voice_add_block<M: SndMem>(mem: &mut M, slot: i32, req: u32) -> i32 {
    let sv = mem.r32(G_STREAM_VOICES.wrapping_add((slot << 2) as u32));
    let queued = mem.r16(sv.wrapping_add(0x14)) as i16 as i32;
    let max_b = mem.r16(sv.wrapping_add(0x20)) as i16 as i32;
    if queued >= max_b.wrapping_sub(1) {
        return -13;
    }
    let write_idx = mem.r16(sv.wrapping_add(0x26)) as i16 as i32;
    let blk = sv.wrapping_add(0x5c).wrapping_add((write_idx << 5) as u32);
    let len_flags = mem.r32(req.wrapping_add(4));
    let len_part = len_flags & 0x7fff_ffff;
    let flag_part = len_flags & 0x8000_0000;
    let old = mem.r32(blk.wrapping_add(4));
    let merged = ((old & 0x8000_0000) | len_part) & 0x7fff_ffff | flag_part;
    mem.w32(blk.wrapping_add(4), merged);

    let seq = mem.r32(sv.wrapping_add(4));
    mem.w32(blk, seq);

    let num_ch = mem.r8(sv.wrapping_add(0x42)) as i32;
    for ch in 0..num_ch {
        let p = mem.r32(req.wrapping_add(0x0c + (ch as u32) * 4));
        mem.w32(blk.wrapping_add(8 + (ch as u32) * 4), p);
        let q = mem.r16(sv.wrapping_add(0x14 + (ch as u32) * 2)).wrapping_add(1);
        mem.w16(sv.wrapping_add(0x14 + (ch as u32) * 2), q);
    }

    let add_len = mem.r32(req.wrapping_add(4)) & 0x7fff_ffff;
    let new_queued = mem.r32(sv.wrapping_add(0x28)).wrapping_add(add_len);
    mem.w32(sv.wrapping_add(0x28), new_queued);

    let ret_seq = mem.r32(sv.wrapping_add(4)) as i32;
    mem.w32(sv.wrapping_add(4), (ret_seq as u32).wrapping_add(1));

    let next_w = mem.r16(sv.wrapping_add(0x26)).wrapping_add(1);
    mem.w16(sv.wrapping_add(0x26), next_w);
    mem.w8(sv.wrapping_add(0x23), 1);

    let cur_w = mem.r16(sv.wrapping_add(0x26)) as i16 as i32;
    let cap = mem.r16(sv.wrapping_add(0x20)) as i16 as i32;
    if cur_w >= cap {
        mem.w16(sv.wrapping_add(0x26), 0);
    }
    ret_seq
}

/// `SndStreamVoice_GetFreeBlocks` 0x2df840
pub fn stream_voice_get_free_blocks<M: SndMem>(mem: &M, slot: i32) -> i32 {
    let sv = mem.r32(G_STREAM_VOICES.wrapping_add((slot << 2) as u32));
    let cap = mem.r16(sv.wrapping_add(0x20)) as i16 as i32;
    let used = mem.r16(sv.wrapping_add(0x14)) as i16 as i32;
    cap.wrapping_sub(used).wrapping_sub(1)
}

/// `SndStreamVoice_GetQueuedBytes` 0x2df878
pub fn stream_voice_get_queued_bytes<M: SndMem>(mem: &M, slot: i32) -> u32 {
    let sv = mem.r32(G_STREAM_VOICES.wrapping_add((slot << 2) as u32));
    mem.r32(sv.wrapping_add(0x28)).wrapping_add(mem.r32(sv.wrapping_add(0x2c)))
}

/// `SndStreamVoice_StopUnsupported` 0x2df8c0
pub fn stream_voice_stop_unsupported() -> i32 {
    -15
}

/// `SndStreamVoice_Stop` 0x2df8c8
pub fn stream_voice_stop<M: SndMem, C: FxCall<M>>(mem: &mut M, cb: &mut C, slot: i32) -> i32 {
    let sv = mem.r32(G_STREAM_VOICES.wrapping_add((slot << 2) as u32));
    let handle = mem.r32(sv);
    cb.call(mem, FN_SND_HANDLE_STOP, handle, 0, 0, 0);
    let _ = stream_voice_stop_unsupported();
    mem.w32(sv, u32::MAX);
    let num_ch = mem.r8(sv.wrapping_add(0x42)) as i32;
    for ch in 0..num_ch {
        let p = mem.r32(sv.wrapping_add(0x44 + (ch as u32) * 4));
        if p != 0 {
            cb.call(mem, FN_SND_MEM_FREE, p, 0, 0, 0);
        }
    }
    0
}

/// `SndStreamVoice_Destroy` 0x2df978
pub fn stream_voice_destroy<M: SndMem, C: FxCall<M>>(mem: &mut M, cb: &mut C, slot: i32) -> i32 {
    cb.call(mem, FN_SV_NO_DESTROY_HOOK, slot as u32, 0, 0, 0);
    mem.w32(G_STREAM_VOICES.wrapping_add((slot << 2) as u32), 0);
    0
}

/// `SndStreamVoice_GetBuffer` 0x2df9b8
pub fn stream_voice_get_buffer<M: SndMem, C: FxCall<M>>(
    mem: &mut M,
    cb: &mut C,
    slot: i32,
    ch: i32,
    out_len: u32,
    out_flags: u32,
) -> u32 {
    let sv = mem.r32(G_STREAM_VOICES.wrapping_add((slot << 2) as u32));
    let q_addr = sv.wrapping_add(0x14).wrapping_add((ch << 1) as u32);
    let queued = mem.r16(q_addr);
    if queued == 0 {
        let highest = mem.r8(sv.wrapping_add(0x22)) as i8 as i32;
        if ch != highest {
            return 0;
        }
        if mem.r8(sv.wrapping_add(0x23)) != 0 {
            return 0;
        }
        let read_idx = mem.r16(sv.wrapping_add(8).wrapping_add((ch << 1) as u32));
        let rel_idx = mem.r16(sv.wrapping_add(0x24));
        if read_idx == rel_idx {
            return 0;
        }
        let rel_cb = mem.r32(sv.wrapping_add(0x34));
        if rel_cb != 0 {
            let blk = sv.wrapping_add(0x5c).wrapping_add(((rel_idx as i16 as i32) << 5) as u32);
            let ptr0 = mem.r32(blk.wrapping_add(8));
            let ctx = mem.r32(sv.wrapping_add(0x3c));
            cb.call(mem, rel_cb, ptr0, ctx as i32, 0, 0);
        }
        let next_rel = mem.r16(sv.wrapping_add(0x24)).wrapping_add(1);
        mem.w16(sv.wrapping_add(0x24), next_rel);
        if (next_rel as i16) >= (mem.r16(sv.wrapping_add(0x20)) as i16) {
            mem.w16(sv.wrapping_add(0x24), 0);
        }
        return 0;
    }

    let r_addr = sv.wrapping_add(8).wrapping_add((ch << 1) as u32);
    let r_idx = mem.r16(r_addr) as i16 as i32;
    let blk = sv.wrapping_add(0x5c).wrapping_add((r_idx << 5) as u32);
    let lf = mem.r32(blk.wrapping_add(4)) as i32;
    mem.w32(out_len, ((lf << 1) >> 1) as u32);
    mem.w32(out_flags, (lf >> 31) as u32);

    let highest = mem.r8(sv.wrapping_add(0x22)) as i8 as i32;
    if ch == highest {
        let cur_r = mem.r16(r_addr);
        let cur_rel = mem.r16(sv.wrapping_add(0x24));
        if cur_r != cur_rel {
            let rel_cb = mem.r32(sv.wrapping_add(0x34));
            if rel_cb != 0 {
                let rel_blk = sv
                    .wrapping_add(0x5c)
                    .wrapping_add(((cur_rel as i16 as i32) << 5) as u32);
                let ptr0 = mem.r32(rel_blk.wrapping_add(8));
                let ctx = mem.r32(sv.wrapping_add(0x3c));
                cb.call(mem, rel_cb, ptr0, ctx as i32, 0, 0);
            }
            let next_rel = mem.r16(sv.wrapping_add(0x24)).wrapping_add(1);
            mem.w16(sv.wrapping_add(0x24), next_rel);
            if (next_rel as i16) >= (mem.r16(sv.wrapping_add(0x20)) as i16) {
                mem.w16(sv.wrapping_add(0x24), 0);
            }
        }
        let len_s = ((mem.r32(blk.wrapping_add(4)) as i32) << 1) >> 1;
        let q_bytes = mem.r32(sv.wrapping_add(0x28)).wrapping_sub(len_s as u32);
        mem.w32(sv.wrapping_add(0x28), q_bytes);
        let len_s2 = ((mem.r32(blk.wrapping_add(4)) as i32) << 1) >> 1;
        let active_bytes = mem.r32(sv.wrapping_add(0x2c)).wrapping_add(len_s2 as u32);
        mem.w32(sv.wrapping_add(0x2c), active_bytes);
    }

    let next_r = mem.r16(r_addr).wrapping_add(1);
    mem.w16(r_addr, next_r);
    if (next_r as i16) >= (mem.r16(sv.wrapping_add(0x20)) as i16) {
        mem.w16(r_addr, 0);
    }
    let next_q = mem.r16(q_addr).wrapping_sub(1);
    mem.w16(q_addr, next_q);
    if next_q == 0 {
        let highest = mem.r8(sv.wrapping_add(0x22)) as i8 as i32;
        if ch == highest {
            mem.w8(sv.wrapping_add(0x23), 0);
        }
    }

    let ch_ptr = mem.r32(blk.wrapping_add(8).wrapping_add((ch << 2) as u32));
    if ch_ptr == 0 { u32::MAX } else { ch_ptr }
}

/// `SndStreamVoice_Consume` 0x2dfc08
pub fn stream_voice_consume<M: SndMem, C: FxCall<M>>(
    mem: &mut M,
    cb: &mut C,
    slot: i32,
    ch: i32,
    consumed: u32,
) {
    let sv = mem.r32(G_STREAM_VOICES.wrapping_add((slot << 2) as u32));
    let highest = mem.r8(sv.wrapping_add(0x22)) as i8 as i32;
    if ch != highest {
        return;
    }
    let cur = mem.r32(sv.wrapping_add(0x2c)).wrapping_sub(consumed);
    mem.w32(sv.wrapping_add(0x2c), cur);
    let consume_cb = mem.r32(sv.wrapping_add(0x38));
    if consume_cb != 0 {
        let ctx = mem.r32(sv.wrapping_add(0x3c));
        cb.call(mem, consume_cb, slot as u32, consumed as i32, ctx, 0);
    }
}

/// `SndStream_FindRequest` 0x2dfc70
pub fn snd_stream_find_request<M: SndMem, C: FxCall<M>>(
    mem: &mut M,
    cb: &mut C,
    req_handle: i32,
) -> u32 {
    if req_handle < 0 {
        return 0;
    }
    let stream = cb.call(mem, FN_SND_STREAM_GET, (req_handle & 0xff) as u32, 0, 0, 0) as u32;
    if stream == 0 {
        return 0;
    }
    let count = mem.r8(stream.wrapping_add(0x16)) as i8 as i32;
    let mut entry = mem.r32(stream);
    for _ in 0..count {
        if (mem.r32(entry.wrapping_add(4)) as i32) == req_handle {
            return entry;
        }
        entry = entry.wrapping_add(0x2c);
    }
    0
}

/// `SndHandle_SetFxSend` 0x2dfcf0
///
/// `iter_scratch` is a 4-byte scratch address matching the `$sp` iterator slot passed to `SndVoice_NextInGroup`.
pub fn snd_handle_set_fx_send<M: SndMem, C: FxCall<M>>(
    mem: &mut M,
    cb: &mut C,
    handle: i32,
    bus: i32,
    level: u8,
    iter_scratch: u32,
) -> i32 {
    let group = cb.call(mem, FN_SND_VOICE_VALIDATE, handle as u32, 0, 0, 0);
    if group < 0 {
        return group;
    }
    mem.w32(iter_scratch, u32::MAX);
    while cb.call(mem, FN_SND_VOICE_NEXT_IN_GROUP, group as u32, iter_scratch as i32, 0, 0) != 0 {
        let v_idx = mem.r32(iter_scratch) as i32;
        let voices = mem.r32(G_SND.wrapping_add(0x240));
        let v_addr = voices
            .wrapping_add((v_idx as u32).wrapping_mul(VOICE_REC_STRIDE))
            .wrapping_add(bus as u32);
        mem.w8(v_addr.wrapping_add(0x5d), level);
        let v_idx2 = mem.r32(iter_scratch) as i32;
        snd_voice_calc_fx_send(mem, bus, v_idx2);
        let v_idx3 = mem.r32(iter_scratch) as u32;
        cb.call(mem, FN_SND_VOICE_UPDATE_FX_SEND, v_idx3, bus, 0, 0);
    }
    group
}

/// `SndPlayParams_SetDefaults` 0x2dfe78
pub fn snd_play_params_set_defaults<M: SndMem>(mem: &mut M, params: u32) -> i32 {
    mem.w8(params.wrapping_add(3), 0x7f);
    mem.w8(params.wrapping_add(4), 0x40);
    mem.w16(params.wrapping_add(8), 8);
    mem.w8(params.wrapping_add(2), 0);
    mem.w16(params, 0);
    mem.w8(params.wrapping_add(5), 0);
    mem.w8(params.wrapping_add(6), 0);
    mem.w8(params.wrapping_add(7), 0);
    for i in 0u32..4 {
        mem.w32(params.wrapping_add(0x48 + i * 4), 0);
        mem.w32(params.wrapping_add(0x58 + i * 4), 0);
    }
    for i in 0u32..6 {
        mem.w16(params.wrapping_add(0x0c + i * 2), 0);
        mem.w32(params.wrapping_add(0x18 + i * 4), 0);
    }
    0
}

/// `SndVoice_CalcFxSend` 0x2dfef0
pub fn snd_voice_calc_fx_send<M: SndMem>(mem: &mut M, bus: i32, voice_idx: i32) {
    let voices = mem.r32(G_SND.wrapping_add(0x240));
    let v_base = voices.wrapping_add((voice_idx as u32).wrapping_mul(VOICE_REC_STRIDE));
    let v_bus = v_base.wrapping_add(bus as u32);
    let fx_bus = G_SND.wrapping_add((bus as u32) << 4);

    let s0 = mem.r8(v_bus.wrapping_add(0x5c)) as i8 as i32;
    let s1 = mem.r8(v_bus.wrapping_add(0x5d)) as i8 as i32;
    let prod = s0.wrapping_mul(s1);

    let lvl_a = mem.r8(fx_bus.wrapping_add(0x24c)) as i8 as i32;
    mem.w8(v_bus.wrapping_add(0x5e), (prod.wrapping_mul(lvl_a) >> 14) as u8);

    let lvl_b = if mem.r8(G_SND.wrapping_add(0x37)) != 0 {
        mem.r8(fx_bus.wrapping_add(0x24e))
    } else {
        mem.r8(fx_bus.wrapping_add(0x24d))
    } as i8 as i32;
    mem.w8(v_bus.wrapping_add(0x5f), (prod.wrapping_mul(lvl_b) >> 14) as u8);

    let lvl_c = mem.r8(fx_bus.wrapping_add(0x24e)) as i8 as i32;
    mem.w8(v_bus.wrapping_add(0x60), (prod.wrapping_mul(lvl_c) >> 14) as u8);
}
