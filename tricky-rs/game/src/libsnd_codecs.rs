//! EA `lib-snd` software codec pull/init/decode functions (`SLUS_203.26`, row G10x):
//! - MicroTalk: `SndMt_GetPosOneShot` `0x2e15f8`, `SndMt_PullOneShot` `0x2e1600`,
//!   `SndMt_InitOneShot` `0x2e1760`, `SndMt_InitStream` `0x2e1968`
//! - PCM16: `SndPcm_GetPosOneShot` `0x2e19e0`, `SndPcm_PullOneShot` `0x2e19e8`,
//!   `SndPcm_InitOneShot` `0x2e1ab0`, `SndPcm_GetPosLoop` `0x2e1ae8`, `SndPcm_PullLoop` `0x2e1af0`,
//!   `SndPcm_InitLoop` `0x2e1ba8`, `SndPcm_PullStream` `0x2e1be8`, `SndPcm_InitStream` `0x2e1d08`
//! - EA XA ADPCM: `SndXa_PullOneShot` `0x2e1d80`, `SndXa_GetPosOneShot` `0x2e1fa0`,
//!   `SndXa_InitOneShot` `0x2e1fa8`, `SndXa_DecodeToLoopEnd` `0x2e1ff0`, `SndXa_PullLoop` `0x2e2280`,
//!   `SndXa_GetPosLoop` `0x2e24b0`, `SndXa_InitLoop` `0x2e24b8`, `SndXa_PullStream` `0x2e2510`,
//!   `SndXa_InitStream` `0x2e27c0`, `SndXa_TakeBuffered` `0x2e2848`, `SndXa_DecodeFrames` `0x2e28c8`

use crate::libsnd_dsp::{self, FxCall, SndMem, FN_SND_MEM_COPY};

pub const FN_MT_GET_POS_ONESHOT: u32 = 0x002e_15f8;
pub const FN_MT_PULL_ONESHOT: u32 = 0x002e_1600;
pub const FN_MT_PULL_STREAM: u32 = 0x002e_17d0;
pub const FN_MT_PARSE_HEADER: u32 = 0x002e_3070;
pub const FN_MT_DECODE_FRAME: u32 = 0x002e_31e8;

pub const FN_PCM_GET_POS_ONESHOT: u32 = 0x002e_19e0;
pub const FN_PCM_PULL_ONESHOT: u32 = 0x002e_19e8;
pub const FN_PCM_GET_POS_LOOP: u32 = 0x002e_1ae8;
pub const FN_PCM_PULL_LOOP: u32 = 0x002e_1af0;
pub const FN_PCM_PULL_STREAM: u32 = 0x002e_1be8;

pub const FN_XA_PULL_ONESHOT: u32 = 0x002e_1d80;
pub const FN_XA_GET_POS_ONESHOT: u32 = 0x002e_1fa0;
pub const FN_XA_DECODE_TO_LOOP_END: u32 = 0x002e_1ff0;
pub const FN_XA_PULL_LOOP: u32 = 0x002e_2280;
pub const FN_XA_GET_POS_LOOP: u32 = 0x002e_24b0;
pub const FN_XA_PULL_STREAM: u32 = 0x002e_2510;
pub const FN_XA_DECODE_FRAMES: u32 = 0x002e_28c8;

pub const FN_VOICE_GET_HEAD: u32 = 0x002e_5218;
pub const FN_VOICE_GET_CHANNEL_INDEX: u32 = 0x002e_5250;
pub const FN_VOICE_FIND_STREAM_SLOT: u32 = 0x002e_5490;
pub const FN_STREAM_VOICE_GET_BUFFER: u32 = 0x002d_f9b8;
pub const FN_STREAM_VOICE_CONSUME: u32 = 0x002d_fc08;
pub const FN_MEMSET: u32 = 0x002f_b468;

/// EA XA ADPCM 2-tap predictor table at `0x35a700` (16 `i16` pairs; entries 0..4 are the 4 XA filters).
const XA_FILTER_TABLE: [(i16, i16); 16] = [
    (0, 0),
    (240, 0),
    (460, -208),
    (392, -220),
    (0, 0),
    (1, 0),
    (3, 0),
    (7, 0),
    (15, 0),
    (31, 0),
    (63, 0),
    (127, 0),
    (255, 0),
    (0, 0),
    (0, 0),
    (11446, -16513),
];

/// `SndMt_GetPosOneShot` 0x2e15f8
pub fn mt_get_pos_oneshot<M: SndMem>(mem: &M, node: u32) -> u32 {
    mem.r32(node.wrapping_add(0xd68))
}

/// `SndMt_PullOneShot` 0x2e1600
pub fn mt_pull_oneshot<M: SndMem, C: FxCall<M>>(
    mem: &mut M,
    cb: &mut C,
    node: u32,
    count: i32,
    _scratch: u32,
    mut dst: u32,
) -> i32 {
    let pos = mem.r32(node.wrapping_add(0xd68));
    let total = mem.r32(node.wrapping_add(0xd60));
    if pos >= total {
        return -1;
    }
    let mut rem = count;
    let new_pos = pos.wrapping_add(rem as u32);
    let mut pad = new_pos.wrapping_sub(total) as i32;
    mem.w32(node.wrapping_add(0xd68), new_pos);
    if pad > 0 {
        rem = rem.wrapping_sub(pad);
    } else {
        pad = 0;
    }

    let pcm_out = node.wrapping_add(0xd50);
    let avail = mem.r32(node.wrapping_add(0xd64)) as i32;
    let take = if rem < avail { rem } else { avail };
    let src_off = ((0x1b0i32.wrapping_sub(avail)) << 2).wrapping_add(0x690) as u32;
    let out_fn = mem.r32(node.wrapping_add(0xd54));
    cb.call(mem, out_fn, pcm_out, take, node.wrapping_add(src_off), dst);
    rem = rem.wrapping_sub(take);
    dst = dst.wrapping_add((take << 1) as u32);
    let left = (mem.r32(node.wrapping_add(0xd64)) as i32).wrapping_sub(take);
    mem.w32(node.wrapping_add(0xd64), left as u32);

    while rem > 0 {
        cb.call(mem, FN_MT_DECODE_FRAME, node.wrapping_add(0x10), 0, 0, 0);
        mem.w32(node.wrapping_add(0xd64), 0x1b0);
        let take = if rem < 0x1b0 { rem } else { 0x1b0 };
        let out_fn = mem.r32(node.wrapping_add(0xd54));
        cb.call(mem, out_fn, pcm_out, take, node.wrapping_add(0x690), dst);
        rem = rem.wrapping_sub(take);
        dst = dst.wrapping_add((take << 1) as u32);
        let left = (mem.r32(node.wrapping_add(0xd64)) as i32).wrapping_sub(take);
        mem.w32(node.wrapping_add(0xd64), left as u32);
    }

    while pad > 0 {
        mem.w16(dst, 0);
        dst = dst.wrapping_add(2);
        pad = pad.wrapping_sub(1);
    }
    1
}

/// `SndMt_InitOneShot` 0x2e1760
pub fn mt_init_oneshot<M: SndMem, C: FxCall<M>>(
    mem: &mut M,
    cb: &mut C,
    node: u32,
    info: u32,
) {
    let hdr_ptr = mem.r32(info);
    cb.call(mem, FN_MT_PARSE_HEADER, hdr_ptr, node.wrapping_add(0x10) as i32, 0, 0);
    mem.w32(node.wrapping_add(4), FN_MT_PULL_ONESHOT);
    mem.w32(node.wrapping_add(0xd64), 0);
    let len = mem.r32(info.wrapping_add(8));
    mem.w32(node.wrapping_add(0xd60), len);
    mem.w32(node.wrapping_add(0xd68), 0);
    mem.w32(info.wrapping_add(0x20), FN_MT_GET_POS_ONESHOT);
    mem.w32(node.wrapping_add(0xd50), 0);
    libsnd_dsp::pcm_out_init(mem, node.wrapping_add(0xd50));
}

/// `SndMt_InitStream` 0x2e1968
pub fn mt_init_stream<M: SndMem, C: FxCall<M>>(
    mem: &mut M,
    cb: &mut C,
    node: u32,
    info: u32,
) {
    mem.w32(node.wrapping_add(4), FN_MT_PULL_STREAM);
    let voice = mem.r32(info.wrapping_add(0x18));
    let head = cb.call(mem, FN_VOICE_GET_HEAD, voice, 0, 0, 0) as u32;
    let slot = cb.call(mem, FN_VOICE_FIND_STREAM_SLOT, head, 0, 0, 0) as u32;
    mem.w32(node.wrapping_add(0xd68), slot);
    let voice2 = mem.r32(info.wrapping_add(0x18));
    let ch = cb.call(mem, FN_VOICE_GET_CHANNEL_INDEX, voice2, 0, 0, 0) as u8;
    mem.w32(node.wrapping_add(0xd60), 0);
    mem.w32(node.wrapping_add(0xd64), 0);
    mem.w16(node.wrapping_add(0xd70), 0);
    mem.w16(node.wrapping_add(0xd72), 0);
    mem.w32(node.wrapping_add(0xd6c), 0);
    mem.w32(node.wrapping_add(0xd50), 0);
    mem.w8(node.wrapping_add(0xd74), ch);
    libsnd_dsp::pcm_out_init(mem, node.wrapping_add(0xd50));
}

/// `SndPcm_GetPosOneShot` 0x2e19e0
pub fn pcm_get_pos_oneshot<M: SndMem>(mem: &M, node: u32) -> u32 {
    mem.r32(node.wrapping_add(0x14))
}

/// `SndPcm_PullOneShot` 0x2e19e8
pub fn pcm_pull_oneshot<M: SndMem, C: FxCall<M>>(
    mem: &mut M,
    cb: &mut C,
    node: u32,
    count: i32,
    _scratch: u32,
    dst: u32,
) -> i32 {
    let pos = mem.r32(node.wrapping_add(0x14));
    let total = mem.r32(node.wrapping_add(0x18));
    if pos >= total {
        return -1;
    }
    let next = pos.wrapping_add(count as u32);
    mem.w32(node.wrapping_add(0x14), next);
    if next < total {
        if mem.r32(node.wrapping_add(0x1c)) != 0 {
            let base = mem.r32(node.wrapping_add(0x10));
            cb.call(
                mem,
                FN_SND_MEM_COPY,
                dst,
                base.wrapping_add(pos << 1) as i32,
                (count << 1) as u32,
                0,
            );
        }
        return 1;
    }
    let avail = total.wrapping_sub(pos);
    if mem.r32(node.wrapping_add(0x1c)) != 0 {
        let base = mem.r32(node.wrapping_add(0x10));
        cb.call(
            mem,
            FN_SND_MEM_COPY,
            dst,
            base.wrapping_add(pos << 1) as i32,
            avail << 1,
            0,
        );
    }
    let pad = (count as u32).wrapping_sub(avail);
    cb.call(mem, FN_MEMSET, dst.wrapping_add(avail << 1), 0, pad << 1, 0);
    1
}

/// `SndPcm_InitOneShot` 0x2e1ab0
pub fn pcm_init_oneshot<M: SndMem>(mem: &mut M, node: u32, info: u32) {
    mem.w32(node.wrapping_add(4), FN_PCM_PULL_ONESHOT);
    mem.w32(node.wrapping_add(0x14), 0);
    mem.w32(node.wrapping_add(0x10), mem.r32(info));
    mem.w32(node.wrapping_add(0x18), mem.r32(info.wrapping_add(8)));
    mem.w32(node.wrapping_add(0x1c), mem.r32(info.wrapping_add(0x14)));
    mem.w32(info.wrapping_add(0x20), FN_PCM_GET_POS_ONESHOT);
}

/// `SndPcm_GetPosLoop` 0x2e1ae8
pub fn pcm_get_pos_loop<M: SndMem>(mem: &M, node: u32) -> u32 {
    mem.r32(node.wrapping_add(0x14))
}

/// `SndPcm_PullLoop` 0x2e1af0
pub fn pcm_pull_loop<M: SndMem, C: FxCall<M>>(
    mem: &mut M,
    cb: &mut C,
    node: u32,
    mut count: i32,
    _scratch: u32,
    mut dst: u32,
) -> i32 {
    while count > 0 {
        let loop_end = mem.r32(node.wrapping_add(0x1c));
        let pos = mem.r32(node.wrapping_add(0x14));
        let mut take = loop_end.wrapping_sub(pos).wrapping_add(1) as i32;
        if count < take {
            take = count;
        }
        if mem.r32(node.wrapping_add(0x20)) != 0 {
            let base = mem.r32(node.wrapping_add(0x10));
            cb.call(
                mem,
                FN_SND_MEM_COPY,
                dst,
                base.wrapping_add(pos << 1) as i32,
                (take << 1) as u32,
                0,
            );
        }
        dst = dst.wrapping_add((take << 1) as u32);
        let new_pos = mem.r32(node.wrapping_add(0x14)).wrapping_add(take as u32);
        count = count.wrapping_sub(take);
        let end = mem.r32(node.wrapping_add(0x1c));
        if new_pos > end {
            let loop_start = mem.r32(node.wrapping_add(0x18));
            mem.w32(node.wrapping_add(0x14), loop_start);
        } else {
            mem.w32(node.wrapping_add(0x14), new_pos);
        }
    }
    1
}

/// `SndPcm_InitLoop` 0x2e1ba8
pub fn pcm_init_loop<M: SndMem>(mem: &mut M, node: u32, info: u32) {
    mem.w32(node.wrapping_add(4), FN_PCM_PULL_LOOP);
    mem.w32(node.wrapping_add(0x14), 0);
    mem.w32(node.wrapping_add(0x10), mem.r32(info));
    mem.w32(node.wrapping_add(0x18), mem.r32(info.wrapping_add(0x0c)));
    mem.w32(node.wrapping_add(0x1c), mem.r32(info.wrapping_add(0x10)));
    mem.w32(node.wrapping_add(0x20), mem.r32(info.wrapping_add(0x14)));
    mem.w32(info.wrapping_add(0x20), FN_PCM_GET_POS_LOOP);
}

/// `SndPcm_PullStream` 0x2e1be8
///
/// `out_scratch` is an 8-byte scratch address representing the stack out-params `(len, flags)`
/// passed to `SndStreamVoice_GetBuffer`.
pub fn pcm_pull_stream<M: SndMem, C: FxCall<M>>(
    mem: &mut M,
    cb: &mut C,
    node: u32,
    mut count: i32,
    _scratch: u32,
    mut dst: u32,
    out_scratch: u32,
) -> i32 {
    let consumed = mem.r32(node.wrapping_add(0x20));
    if consumed != 0 {
        let slot = mem.r32(node.wrapping_add(0x1c));
        let ch = mem.r8(node.wrapping_add(0x25)) as i32;
        cb.call(mem, FN_STREAM_VOICE_CONSUME, slot, ch, consumed, 0);
        mem.w32(node.wrapping_add(0x20), 0);
    }
    while count > 0 {
        let mut cur_pos = mem.r32(node.wrapping_add(0x18)) as i32;
        let mut cur_len = mem.r32(node.wrapping_add(0x14)) as i32;
        if cur_pos >= cur_len {
            let slot = mem.r32(node.wrapping_add(0x1c));
            let ch = mem.r8(node.wrapping_add(0x25)) as i32;
            let buf = cb.call(
                mem,
                FN_STREAM_VOICE_GET_BUFFER,
                slot,
                ch,
                out_scratch,
                out_scratch.wrapping_add(4),
            ) as u32;
            mem.w32(node.wrapping_add(0x10), buf);
            if buf == 0 {
                let got = mem.r32(node.wrapping_add(0x20)) as i32;
                if got != 0 {
                    cb.call(mem, FN_MEMSET, dst, 0, (count << 1) as u32, 0);
                }
                return mem.r32(node.wrapping_add(0x20)) as i32;
            }
            cur_len = mem.r32(out_scratch) as i32;
            cur_pos = 0;
            mem.w32(node.wrapping_add(0x18), 0);
            mem.w32(node.wrapping_add(0x14), cur_len as u32);
        }
        let mut take = cur_len.wrapping_sub(cur_pos);
        if count < take {
            take = count;
        }
        if mem.r8(node.wrapping_add(0x24)) != 0 {
            let base = mem.r32(node.wrapping_add(0x10));
            cb.call(
                mem,
                FN_SND_MEM_COPY,
                dst,
                base.wrapping_add((cur_pos << 1) as u32) as i32,
                (take << 1) as u32,
                0,
            );
        }
        dst = dst.wrapping_add((take << 1) as u32);
        let new_pos = (mem.r32(node.wrapping_add(0x18)) as i32).wrapping_add(take);
        let new_got = (mem.r32(node.wrapping_add(0x20)) as i32).wrapping_add(take);
        count = count.wrapping_sub(take);
        mem.w32(node.wrapping_add(0x18), new_pos as u32);
        mem.w32(node.wrapping_add(0x20), new_got as u32);
    }
    mem.r32(node.wrapping_add(0x20)) as i32
}

/// `SndPcm_InitStream` 0x2e1d08
pub fn pcm_init_stream<M: SndMem, C: FxCall<M>>(
    mem: &mut M,
    cb: &mut C,
    node: u32,
    info: u32,
) {
    mem.w32(node.wrapping_add(4), FN_PCM_PULL_STREAM);
    let voice = mem.r32(info.wrapping_add(0x18));
    let head = cb.call(mem, FN_VOICE_GET_HEAD, voice, 0, 0, 0) as u32;
    let slot = cb.call(mem, FN_VOICE_FIND_STREAM_SLOT, head, 0, 0, 0) as u32;
    mem.w32(node.wrapping_add(0x1c), slot);
    let voice2 = mem.r32(info.wrapping_add(0x18));
    let ch = cb.call(mem, FN_VOICE_GET_CHANNEL_INDEX, voice2, 0, 0, 0) as u8;
    mem.w8(node.wrapping_add(0x25), ch);
    mem.w32(node.wrapping_add(0x14), u32::MAX);
    mem.w32(node.wrapping_add(0x10), 0);
    mem.w32(node.wrapping_add(0x18), 0);
    mem.w32(node.wrapping_add(0x20), 0);
    mem.w8(node.wrapping_add(0x24), mem.r8(info.wrapping_add(0x14)));
}

/// `SndXa_TakeBuffered` 0x2e2848
pub fn xa_take_buffered<M: SndMem>(
    mem: &mut M,
    avail: i32,
    buf: u32,
    req: i32,
    out_ptr_slot: u32,
) -> i32 {
    let take = if avail < req { avail } else { req };
    let mut dst = mem.r32(out_ptr_slot);
    let mut copied = 0i32;
    if take > 0 {
        for i in 0..take {
            let h = mem.r16(buf.wrapping_add((i << 1) as u32));
            mem.w16(dst, h);
            dst = dst.wrapping_add(2);
        }
        copied = take;
    }
    if copied < avail {
        let mut src = buf.wrapping_add((copied << 1) as u32);
        let mut shift_dst = buf;
        let rem = avail.wrapping_sub(copied);
        for _ in 0..rem {
            let h = mem.r16(src);
            src = src.wrapping_add(2);
            mem.w16(shift_dst, h);
            shift_dst = shift_dst.wrapping_add(2);
        }
    }
    mem.w32(out_ptr_slot, dst);
    take
}

/// `SndXa_DecodeFrames` 0x2e28c8
pub fn xa_decode_frames<M: SndMem>(mem: &mut M, state: u32) -> i32 {
    let mut count = mem.r32(state) as i32;
    let hist_word = mem.r32(state.wrapping_add(4));
    let mut h0 = (hist_word & 0xffff) as u16 as i16;
    let mut h1 = ((hist_word >> 16) & 0xffff) as u16 as i16;
    let mut src = mem.r32(state.wrapping_add(8));
    let mut dst = mem.r32(state.wrapping_add(0x0c));

    while count > 0 {
        count = count.wrapping_sub(28);
        let hdr = mem.r8(src);
        src = src.wrapping_add(1);
        let filt = ((hdr >> 4) & 0xf) as usize;
        let shift = ((hdr & 0xf) as u32) + 8;
        let (c0, c1) = XA_FILTER_TABLE[filt];

        for _half in 0..2 {
            for b_idx in 0u32..7 {
                let byte = mem.r8(src.wrapping_add(b_idx));
                let hi_nib = (((byte >> 4) as i32) << 28) >> shift;
                let lo_nib = ((byte as i32) << 28) >> shift;

                let pred1 = (h0 as i32)
                    .wrapping_mul(c0 as i32)
                    .wrapping_add((h1 as i32).wrapping_mul(c1 as i32));
                let s1 = (hi_nib.wrapping_add(pred1) >> 8).min(0x7fff).max(-0x8000) as i16;
                mem.w16(dst.wrapping_add(b_idx * 4), s1 as u16);
                h1 = h0;
                h0 = s1;

                let pred2 = (h0 as i32)
                    .wrapping_mul(c0 as i32)
                    .wrapping_add((h1 as i32).wrapping_mul(c1 as i32));
                let s2 = (lo_nib.wrapping_add(pred2) >> 8).min(0x7fff).max(-0x8000) as i16;
                mem.w16(dst.wrapping_add(b_idx * 4 + 2), s2 as u16);
                h1 = h0;
                h0 = s2;
            }
            src = src.wrapping_add(7);
            dst = dst.wrapping_add(28);
        }
    }

    let packed_hist = (h0 as u16 as u32) | ((h1 as u16 as u32) << 16);
    mem.w32(state.wrapping_add(4), packed_hist);
    mem.w32(state.wrapping_add(0x0c), dst);
    mem.w32(state, count as u32);
    count
}

/// `SndXa_PullOneShot` 0x2e1d80
pub fn xa_pull_oneshot<M: SndMem, C: FxCall<M>>(
    mem: &mut M,
    cb: &mut C,
    node: u32,
    mut count: i32,
    _scratch: u32,
    dst: u32,
) -> i32 {
    let pos = mem.r32(node.wrapping_add(0x28)) as i32;
    let total = mem.r32(node.wrapping_add(0x24)) as i32;
    if pos >= total {
        return -1;
    }
    mem.w32(node.wrapping_add(0x1c), dst);
    let buf_cnt = mem.r32(node.wrapping_add(0x2c)) as i32;
    if buf_cnt >= count {
        let mut taken = 0i32;
        if count > 0 {
            for i in 0..count {
                let h = mem.r16(node.wrapping_add(0x30).wrapping_add((i << 1) as u32));
                let p = mem.r32(node.wrapping_add(0x1c));
                mem.w16(p, h);
                mem.w32(node.wrapping_add(0x1c), p.wrapping_add(2));
            }
            taken = count;
        }
        let mut new_cnt = 0i32;
        let cur_cnt = mem.r32(node.wrapping_add(0x2c)) as i32;
        if taken < cur_cnt {
            let mut idx = taken;
            let mut dst_off = 0i32;
            while idx < (mem.r32(node.wrapping_add(0x2c)) as i32) {
                let h = mem.r16(node.wrapping_add(0x30).wrapping_add((idx << 1) as u32));
                mem.w16(node.wrapping_add(0x30).wrapping_add((dst_off << 1) as u32), h);
                idx = idx.wrapping_add(1);
                dst_off = dst_off.wrapping_add(1);
                new_cnt = new_cnt.wrapping_add(1);
            }
        }
        mem.w32(node.wrapping_add(0x2c), new_cnt as u32);
        return 1;
    }

    if buf_cnt > 0 {
        let mut idx = 0i32;
        while idx < (mem.r32(node.wrapping_add(0x2c)) as i32) {
            let h = mem.r16(node.wrapping_add(0x30).wrapping_add((idx << 1) as u32));
            let p = mem.r32(node.wrapping_add(0x1c));
            mem.w16(p, h);
            mem.w32(node.wrapping_add(0x1c), p.wrapping_add(2));
            idx = idx.wrapping_add(1);
        }
    }

    let pos = mem.r32(node.wrapping_add(0x28)) as i32;
    let total = mem.r32(node.wrapping_add(0x24)) as i32;
    let old_buf = mem.r32(node.wrapping_add(0x2c)) as i32;
    let mut avail = total.wrapping_sub(pos);
    if avail < 0 {
        avail = 0;
    }
    count = count.wrapping_sub(old_buf);
    let to_decode = if count < avail { count } else { avail };
    mem.w32(node.wrapping_add(0x10), to_decode as u32);
    let byte_off = pos.wrapping_mul(15) / 28;
    let src_addr = mem.r32(node.wrapping_add(0x20)).wrapping_add(byte_off as u32);
    mem.w32(node.wrapping_add(0x18), src_addr);
    let dec_fn = mem.r32(node.wrapping_add(0x68));
    cb.call(mem, dec_fn, node.wrapping_add(0x10), 0, 0, 0);

    let rem_dec = mem.r32(node.wrapping_add(0x10)) as i32;
    let new_pos = (mem.r32(node.wrapping_add(0x28)) as i32)
        .wrapping_add(to_decode)
        .wrapping_sub(rem_dec);
    mem.w32(node.wrapping_add(0x28), new_pos as u32);

    if avail == to_decode {
        let total_now = mem.r32(node.wrapping_add(0x24)) as i32;
        let pad = count
            .wrapping_sub(to_decode)
            .wrapping_sub(new_pos.wrapping_sub(total_now));
        let mut p_rem = pad;
        while p_rem > 0 {
            let p = mem.r32(node.wrapping_add(0x1c));
            mem.w16(p, 0);
            mem.w32(node.wrapping_add(0x1c), p.wrapping_add(2));
            p_rem = p_rem.wrapping_sub(1);
        }
        return 1;
    }

    let mut ov = rem_dec;
    let mut saved = 0i32;
    if ov < 0 {
        let mut out_off = 0i32;
        while ov < 0 {
            let p = mem.r32(node.wrapping_add(0x1c));
            let h = mem.r16(p.wrapping_add((ov << 1) as u32));
            mem.w16(node.wrapping_add(0x30).wrapping_add((out_off << 1) as u32), h);
            ov = ov.wrapping_add(1);
            out_off = out_off.wrapping_add(1);
            saved = saved.wrapping_add(1);
        }
    }
    mem.w32(node.wrapping_add(0x2c), saved as u32);
    1
}

/// `SndXa_GetPosOneShot` 0x2e1fa0
pub fn xa_get_pos_oneshot<M: SndMem>(mem: &M, node: u32) -> u32 {
    mem.r32(node.wrapping_add(0x28))
}

/// `SndXa_InitOneShot` 0x2e1fa8
pub fn xa_init_oneshot<M: SndMem>(mem: &mut M, node: u32, info: u32) {
    mem.w32(node.wrapping_add(4), FN_XA_PULL_ONESHOT);
    mem.w32(node.wrapping_add(0x20), mem.r32(info));
    mem.w32(node.wrapping_add(0x28), 0);
    mem.w32(node.wrapping_add(0x24), mem.r32(info.wrapping_add(8)));
    mem.w32(node.wrapping_add(0x2c), 0);
    mem.w16(node.wrapping_add(0x14), 0);
    mem.w16(node.wrapping_add(0x16), 0);
    mem.w32(info.wrapping_add(0x20), FN_XA_GET_POS_ONESHOT);
    mem.w32(node.wrapping_add(0x68), FN_XA_DECODE_FRAMES);
}

/// `SndXa_DecodeToLoopEnd` 0x2e1ff0
///
/// `temp_frame` is a 56-byte scratch buffer matching the 28-sample stack array at `sp + 4`.
pub fn xa_decode_to_loop_end<M: SndMem, C: FxCall<M>>(
    mem: &mut M,
    cb: &mut C,
    node: u32,
    mut count: i32,
    _scratch: u32,
    dst: u32,
    temp_frame: u32,
) -> i32 {
    mem.w32(node.wrapping_add(0x1c), dst);
    while count > 0 {
        let buf_cnt = mem.r32(node.wrapping_add(0x34)) as i32;
        if buf_cnt != 0 {
            let taken = xa_take_buffered(
                mem,
                buf_cnt,
                node.wrapping_add(0x44),
                count,
                node.wrapping_add(0x1c),
            );
            count = count.wrapping_sub(taken);
            let cur = mem.r32(node.wrapping_add(0x34)) as i32;
            mem.w32(node.wrapping_add(0x34), cur.wrapping_sub(taken) as u32);
            continue;
        }
        let pos = mem.r32(node.wrapping_add(0x28)) as i32;
        let loop_end = mem.r32(node.wrapping_add(0x30)) as i32;
        if pos.wrapping_add(27) < loop_end {
            mem.w32(node.wrapping_add(0x10), 28);
            let byte_off = pos.wrapping_mul(15) / 28;
            let src = mem.r32(node.wrapping_add(0x20)).wrapping_add(byte_off as u32);
            mem.w32(node.wrapping_add(0x18), src);
            count = count.wrapping_sub(28);
            let dec_fn = mem.r32(node.wrapping_add(0x38));
            cb.call(mem, dec_fn, node.wrapping_add(0x10), 0, 0, 0);
            let p = mem.r32(node.wrapping_add(0x28)).wrapping_add(28);
            mem.w32(node.wrapping_add(0x28), p);
            continue;
        }

        // Crosses or reaches loop_end: decode 1 frame into node+0x44
        mem.w32(node.wrapping_add(0x10), 28);
        let byte_off = pos.wrapping_mul(15) / 28;
        let saved_dst = mem.r32(node.wrapping_add(0x1c));
        let src = mem.r32(node.wrapping_add(0x20)).wrapping_add(byte_off as u32);
        mem.w32(node.wrapping_add(0x1c), node.wrapping_add(0x44));
        mem.w32(node.wrapping_add(0x18), src);
        let dec_fn = mem.r32(node.wrapping_add(0x38));
        cb.call(mem, dec_fn, node.wrapping_add(0x10), 0, 0, 0);

        let loop_start = mem.r32(node.wrapping_add(0x2c)) as i32;
        let new_pos = (mem.r32(node.wrapping_add(0x28)) as i32).wrapping_add(28);
        let loop_end = mem.r32(node.wrapping_add(0x30)) as i32;
        let keep_end = 28i32.wrapping_sub(new_pos.wrapping_sub(loop_end)).wrapping_add(1);
        mem.w16(node.wrapping_add(0x14), mem.r16(node.wrapping_add(0x3c)));
        mem.w16(node.wrapping_add(0x16), mem.r16(node.wrapping_add(0x3e)));
        mem.w32(node.wrapping_add(0x34), keep_end as u32);
        mem.w32(node.wrapping_add(0x28), new_pos as u32);

        let q = loop_start / 28;
        let r = loop_start % 28;
        let aligned_start = q.wrapping_mul(28);
        mem.w32(node.wrapping_add(0x28), aligned_start as u32);

        if r != 0 {
            mem.w32(node.wrapping_add(0x10), 28);
            let byte_off2 = aligned_start.wrapping_mul(15) / 28;
            let src2 = mem.r32(node.wrapping_add(0x20)).wrapping_add(byte_off2 as u32);
            mem.w32(node.wrapping_add(0x1c), temp_frame);
            mem.w32(node.wrapping_add(0x18), src2);
            let dec_fn = mem.r32(node.wrapping_add(0x38));
            cb.call(mem, dec_fn, node.wrapping_add(0x10), 0, 0, 0);

            let after_pos = (mem.r32(node.wrapping_add(0x28)) as i32).wrapping_add(28);
            let ls = mem.r32(node.wrapping_add(0x2c)) as i32;
            let keep_start = after_pos.wrapping_sub(ls);
            mem.w32(node.wrapping_add(0x28), after_pos as u32);
            if keep_start > 0 {
                let start_idx = 28i32.wrapping_sub(keep_start);
                let mut src_p = temp_frame.wrapping_add((start_idx << 1) as u32);
                for _ in 0..keep_start {
                    let h = mem.r16(src_p);
                    src_p = src_p.wrapping_add(2);
                    let bc = mem.r32(node.wrapping_add(0x34)) as i32;
                    mem.w16(node.wrapping_add(0x44).wrapping_add((bc << 1) as u32), h);
                    mem.w32(node.wrapping_add(0x34), bc.wrapping_add(1) as u32);
                }
            }
        }
        mem.w32(node.wrapping_add(0x1c), saved_dst);
    }

    let cur_dst = mem.r32(node.wrapping_add(0x1c)).wrapping_add((count << 1) as u32);
    mem.w32(node.wrapping_add(0x1c), cur_dst);
    if count < 0 {
        let mut n = count.wrapping_neg();
        while n > 0 {
            let p = mem.r32(node.wrapping_add(0x1c));
            let bc = mem.r32(node.wrapping_add(0x34)) as i32;
            let h = mem.r16(p);
            mem.w16(node.wrapping_add(0x44).wrapping_add((bc << 1) as u32), h);
            mem.w32(node.wrapping_add(0x1c), p.wrapping_add(2));
            mem.w32(node.wrapping_add(0x34), bc.wrapping_add(1) as u32);
            n = n.wrapping_sub(1);
        }
    }
    1
}

/// `SndXa_PullLoop` 0x2e2280
pub fn xa_pull_loop<M: SndMem, C: FxCall<M>>(
    mem: &mut M,
    cb: &mut C,
    node: u32,
    mut count: i32,
    scratch: u32,
    dst: u32,
    temp_frame: u32,
) -> i32 {
    mem.w32(node.wrapping_add(0x1c), dst);
    let buf_cnt = mem.r32(node.wrapping_add(0x34)) as i32;
    if buf_cnt >= count {
        let mut taken = 0i32;
        if count > 0 {
            for i in 0..count {
                let h = mem.r16(node.wrapping_add(0x44).wrapping_add((i << 1) as u32));
                let p = mem.r32(node.wrapping_add(0x1c));
                mem.w16(p, h);
                mem.w32(node.wrapping_add(0x1c), p.wrapping_add(2));
            }
            taken = count;
        }
        let mut new_cnt = 0i32;
        if taken < (mem.r32(node.wrapping_add(0x34)) as i32) {
            let mut idx = taken;
            let mut dst_off = 0i32;
            while idx < (mem.r32(node.wrapping_add(0x34)) as i32) {
                let h = mem.r16(node.wrapping_add(0x44).wrapping_add((idx << 1) as u32));
                mem.w16(node.wrapping_add(0x44).wrapping_add((dst_off << 1) as u32), h);
                idx = idx.wrapping_add(1);
                dst_off = dst_off.wrapping_add(1);
                new_cnt = new_cnt.wrapping_add(1);
            }
        }
        mem.w32(node.wrapping_add(0x34), new_cnt as u32);
        return 1;
    }

    if buf_cnt > 0 {
        let mut idx = 0i32;
        while idx < (mem.r32(node.wrapping_add(0x34)) as i32) {
            let h = mem.r16(node.wrapping_add(0x44).wrapping_add((idx << 1) as u32));
            let p = mem.r32(node.wrapping_add(0x1c));
            mem.w16(p, h);
            mem.w32(node.wrapping_add(0x1c), p.wrapping_add(2));
            idx = idx.wrapping_add(1);
        }
    }

    let pos = mem.r32(node.wrapping_add(0x28)) as i32;
    let loop_start = mem.r32(node.wrapping_add(0x2c)) as i32;
    let old_buf = mem.r32(node.wrapping_add(0x34)) as i32;
    count = count.wrapping_sub(old_buf);
    let max_pre = loop_start.wrapping_sub(pos).wrapping_sub(27);
    let mut to_decode = if count < max_pre { count } else { max_pre };
    if to_decode < 0 {
        to_decode = 0;
    }
    mem.w32(node.wrapping_add(0x10), to_decode as u32);
    let byte_off = pos.wrapping_mul(15) / 28;
    let src = mem.r32(node.wrapping_add(0x20)).wrapping_add(byte_off as u32);
    mem.w32(node.wrapping_add(0x18), src);
    let dec_fn = mem.r32(node.wrapping_add(0x38));
    cb.call(mem, dec_fn, node.wrapping_add(0x10), 0, 0, 0);

    let rem_dec = mem.r32(node.wrapping_add(0x10)) as i32;
    let new_pos = (mem.r32(node.wrapping_add(0x28)) as i32)
        .wrapping_add(to_decode)
        .wrapping_sub(rem_dec);
    mem.w32(node.wrapping_add(0x28), new_pos as u32);

    let mut ov = rem_dec;
    let mut saved = 0i32;
    if ov < 0 {
        let mut out_off = 0i32;
        while ov < 0 {
            let p = mem.r32(node.wrapping_add(0x1c));
            let h = mem.r16(p.wrapping_add((ov << 1) as u32));
            mem.w16(node.wrapping_add(0x44).wrapping_add((out_off << 1) as u32), h);
            ov = ov.wrapping_add(1);
            out_off = out_off.wrapping_add(1);
            saved = saved.wrapping_add(1);
        }
    }

    let cur_dst = mem.r32(node.wrapping_add(0x1c));
    let rewound = cur_dst.wrapping_sub((saved << 1) as u32);
    count = count.wrapping_sub(to_decode);
    mem.w32(node.wrapping_add(0x34), saved as u32);
    mem.w32(node.wrapping_add(0x1c), rewound);

    let dist_to_loop = (mem.r32(node.wrapping_add(0x2c)) as i32)
        .wrapping_sub(mem.r32(node.wrapping_add(0x28)) as i32);
    if dist_to_loop < 28 {
        mem.w16(node.wrapping_add(0x3c), mem.r16(node.wrapping_add(0x14)));
        mem.w16(node.wrapping_add(0x3e), mem.r16(node.wrapping_add(0x16)));
        mem.w32(node.wrapping_add(4), FN_XA_DECODE_TO_LOOP_END);
        if count > 0 {
            xa_decode_to_loop_end(mem, cb, node, count, scratch, rewound, temp_frame);
        }
    }
    1
}

/// `SndXa_GetPosLoop` 0x2e24b0
pub fn xa_get_pos_loop<M: SndMem>(mem: &M, node: u32) -> u32 {
    mem.r32(node.wrapping_add(0x28))
}

/// `SndXa_InitLoop` 0x2e24b8
pub fn xa_init_loop<M: SndMem>(mem: &mut M, node: u32, info: u32) {
    mem.w32(node.wrapping_add(4), FN_XA_PULL_LOOP);
    mem.w32(node.wrapping_add(0x20), mem.r32(info));
    mem.w32(node.wrapping_add(0x28), 0);
    mem.w32(node.wrapping_add(0x24), mem.r32(info.wrapping_add(8)));
    mem.w32(node.wrapping_add(0x2c), mem.r32(info.wrapping_add(0x0c)));
    mem.w32(node.wrapping_add(0x38), FN_XA_DECODE_FRAMES);
    mem.w32(node.wrapping_add(0x30), mem.r32(info.wrapping_add(0x10)));
    mem.w32(node.wrapping_add(0x34), 0);
    mem.w16(node.wrapping_add(0x14), 0);
    mem.w16(node.wrapping_add(0x16), 0);
    mem.w32(info.wrapping_add(0x20), FN_XA_GET_POS_LOOP);
}

/// `SndXa_PullStream` 0x2e2510
///
/// `out_flags` is a 4-byte scratch address matching `$sp` passed to `SndStreamVoice_GetBuffer`.
pub fn xa_pull_stream<M: SndMem, C: FxCall<M>>(
    mem: &mut M,
    cb: &mut C,
    node: u32,
    mut count: i32,
    _scratch: u32,
    dst: u32,
    out_flags: u32,
) -> i32 {
    mem.w32(node.wrapping_add(0x1c), dst);
    let consumed = mem.r32(node.wrapping_add(0x30));
    if consumed != 0 {
        let slot = mem.r32(node.wrapping_add(0x2c));
        let ch = mem.r8(node.wrapping_add(0x39)) as i32;
        cb.call(mem, FN_STREAM_VOICE_CONSUME, slot, ch, consumed, 0);
        mem.w32(node.wrapping_add(0x30), 0);
    }

    while count > 0 {
        let buf_cnt = mem.r8(node.wrapping_add(0x38)) as i8 as i32;
        if buf_cnt != 0 {
            let taken = xa_take_buffered(
                mem,
                buf_cnt,
                node.wrapping_add(0x3c),
                count,
                node.wrapping_add(0x1c),
            );
            count = count.wrapping_sub(taken);
            let b = mem.r8(node.wrapping_add(0x38)).wrapping_sub(taken as u8);
            let got = (mem.r32(node.wrapping_add(0x30)) as i32).wrapping_add(taken);
            mem.w8(node.wrapping_add(0x38), b);
            mem.w32(node.wrapping_add(0x30), got as u32);
            continue;
        }

        let pos = mem.r32(node.wrapping_add(0x28)) as i32;
        let len = mem.r32(node.wrapping_add(0x24)) as i32;
        if pos.wrapping_add(27) < len {
            let mut n = (len.wrapping_sub(pos) / 28).wrapping_mul(28);
            if count < n {
                n = (count.wrapping_add(27) / 28).wrapping_mul(28);
            }
            mem.w32(node.wrapping_add(0x10), n as u32);
            let byte_off = pos.wrapping_mul(15) / 28;
            let src = mem.r32(node.wrapping_add(0x20)).wrapping_add(byte_off as u32);
            mem.w32(node.wrapping_add(0x18), src);
            count = count.wrapping_sub(n);
            let dec_fn = mem.r32(node.wrapping_add(0x34));
            cb.call(mem, dec_fn, node.wrapping_add(0x10), 0, 0, 0);
            let p = (mem.r32(node.wrapping_add(0x28)) as i32).wrapping_add(n);
            let got = (mem.r32(node.wrapping_add(0x30)) as i32).wrapping_add(n);
            mem.w32(node.wrapping_add(0x28), p as u32);
            mem.w32(node.wrapping_add(0x30), got as u32);
            continue;
        }

        if pos < len {
            mem.w32(node.wrapping_add(0x10), 28);
            let byte_off = pos.wrapping_mul(15) / 28;
            let src = mem.r32(node.wrapping_add(0x20)).wrapping_add(byte_off as u32);
            mem.w32(node.wrapping_add(0x18), src);
            let dec_fn = mem.r32(node.wrapping_add(0x34));
            cb.call(mem, dec_fn, node.wrapping_add(0x10), 0, 0, 0);

            let new_pos = (mem.r32(node.wrapping_add(0x28)) as i32).wrapping_add(28);
            let cur_len = mem.r32(node.wrapping_add(0x24)) as i32;
            let over = new_pos.wrapping_sub(cur_len);
            let p = mem.r32(node.wrapping_add(0x1c)).wrapping_sub((over << 1) as u32);
            let got = (mem.r32(node.wrapping_add(0x30)) as i32)
                .wrapping_add(28)
                .wrapping_sub(over);
            mem.w32(node.wrapping_add(0x1c), p);
            count = count.wrapping_sub(28).wrapping_add(over);
            mem.w32(node.wrapping_add(0x30), got as u32);
            mem.w32(node.wrapping_add(0x28), new_pos as u32);
        }

        let slot = mem.r32(node.wrapping_add(0x2c));
        let ch = mem.r8(node.wrapping_add(0x39)) as i32;
        let ptr = cb.call(
            mem,
            FN_STREAM_VOICE_GET_BUFFER,
            slot,
            ch,
            node.wrapping_add(0x24),
            out_flags,
        ) as u32;
        mem.w32(node.wrapping_add(0x20), ptr);
        if ptr != 0 {
            let h0 = mem.r16(ptr);
            let h1 = mem.r16(ptr.wrapping_add(2));
            mem.w16(node.wrapping_add(0x14), h0);
            mem.w16(node.wrapping_add(0x16), h1);
            mem.w32(node.wrapping_add(0x20), ptr.wrapping_add(4));
            mem.w32(node.wrapping_add(0x28), 0);
        } else {
            if count > 0 {
                let bytes = (count << 1) as u32;
                if mem.r32(node.wrapping_add(0x30)) != 0 {
                    let p = mem.r32(node.wrapping_add(0x1c));
                    cb.call(mem, FN_MEMSET, p, 0, bytes, 0);
                }
                let p = mem.r32(node.wrapping_add(0x1c)).wrapping_add(bytes);
                mem.w32(node.wrapping_add(0x1c), p);
                count = 0;
            }
            break;
        }
    }

    let cur_dst = mem.r32(node.wrapping_add(0x1c)).wrapping_add((count << 1) as u32);
    mem.w32(node.wrapping_add(0x1c), cur_dst);
    if count < 0 {
        let over = count.wrapping_neg();
        let buf_off = (mem.r8(node.wrapping_add(0x38)) as i8 as i32) << 1;
        cb.call(
            mem,
            FN_SND_MEM_COPY,
            node.wrapping_add(0x3c).wrapping_add(buf_off as u32),
            cur_dst as i32,
            (over << 1) as u32,
            0,
        );
        let b = mem.r8(node.wrapping_add(0x38)).wrapping_add(over as u8);
        let got = (mem.r32(node.wrapping_add(0x30)) as i32).wrapping_sub(over);
        mem.w8(node.wrapping_add(0x38), b);
        mem.w32(node.wrapping_add(0x30), got as u32);
    }
    mem.r32(node.wrapping_add(0x30)) as i32
}

/// `SndXa_InitStream` 0x2e27c0
pub fn xa_init_stream<M: SndMem, C: FxCall<M>>(
    mem: &mut M,
    cb: &mut C,
    node: u32,
    info: u32,
) {
    mem.w32(node.wrapping_add(4), FN_XA_PULL_STREAM);
    let voice = mem.r32(info.wrapping_add(0x18));
    let head = cb.call(mem, FN_VOICE_GET_HEAD, voice, 0, 0, 0) as u32;
    let slot = cb.call(mem, FN_VOICE_FIND_STREAM_SLOT, head, 0, 0, 0) as u32;
    mem.w32(node.wrapping_add(0x2c), slot);
    let voice2 = mem.r32(info.wrapping_add(0x18));
    let ch = cb.call(mem, FN_VOICE_GET_CHANNEL_INDEX, voice2, 0, 0, 0) as u8;
    mem.w8(node.wrapping_add(0x39), ch);
    mem.w32(node.wrapping_add(0x20), 0);
    mem.w32(node.wrapping_add(0x34), FN_XA_DECODE_FRAMES);
    mem.w32(node.wrapping_add(0x24), mem.r32(info.wrapping_add(8)));
    mem.w32(node.wrapping_add(0x28), 0);
    mem.w8(node.wrapping_add(0x38), 0);
    mem.w32(node.wrapping_add(0x30), 0);
    mem.w16(node.wrapping_add(0x14), 0);
    mem.w16(node.wrapping_add(0x16), 0);
}
